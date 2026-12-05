//! Turns a Shadertoy-style `mainImage` source into a GLSL 450 fragment module for naga, the
//! way `ShaderPass::MakeFragmentShader` wraps it for OpenGL: the same uniforms, `iChannel0..3`
//! samplers, the `HSVToRGB` include and a `main` that calls `mainImage(color, gl_FragCoord.xy)`
//! and writes an opaque colour.
//!
//! Differences forced by Vulkan-style GLSL: the `#version` line is always 450 (the user's
//! version is kept in the settings), uniforms live in one block, and each `iChannelN` is a
//! texture/sampler pair combined by a `#define` (so `texture(iChannel0, uv)` and `texture2D`
//! work, but passing `iChannelN` to a user function taking `sampler2D` does not).

use naga::front::glsl::{Frontend, Options};
use naga::{Module, ShaderStage};

/// The header before the user's code; every line counted in [`HEADER_LINES`].
const HEADER: &str = "#version 450
#define HW_PERFORMANCE 1
layout(set = 0, binding = 0) uniform ShaderUniforms {
    vec3 iResolution;
    float iTime;
    vec4 iMouse;
    float iAudio[256];
};
layout(set = 0, binding = 1) uniform texture2D t_iChannel0;
layout(set = 0, binding = 2) uniform texture2D t_iChannel1;
layout(set = 0, binding = 3) uniform texture2D t_iChannel2;
layout(set = 0, binding = 4) uniform texture2D t_iChannel3;
layout(set = 0, binding = 5) uniform sampler s_iChannel0;
layout(set = 0, binding = 6) uniform sampler s_iChannel1;
layout(set = 0, binding = 7) uniform sampler s_iChannel2;
layout(set = 0, binding = 8) uniform sampler s_iChannel3;
#define iChannel0 sampler2D(t_iChannel0, s_iChannel0)
#define iChannel1 sampler2D(t_iChannel1, s_iChannel1)
#define iChannel2 sampler2D(t_iChannel2, s_iChannel2)
#define iChannel3 sampler2D(t_iChannel3, s_iChannel3)
#define texture2D texture
layout(location = 0) out vec4 orgb_frag_color;

vec3 HSVToRGB(vec3 c)
{
return mix(vec3(1.),clamp((abs(fract(c.x+vec3(3,2,1)/3.)*6.-3.)-1.),0.,1.),c.y)*c.z;
}
";

/// Lines before the first line of user code.
#[must_use]
pub fn header_lines() -> usize {
    HEADER.lines().count()
}

const FOOTER: &str = "
void main( void )
{
vec4 color = vec4(0.0,0.0,0.0,1.0);
mainImage(color, gl_FragCoord.xy);
orgb_frag_color = vec4(color.xyz,1.0);
}
";

/// The full-screen triangle every pass draws.
pub const VERTEX: &str = "#version 450
void main() {
    vec2 p = vec2(float((gl_VertexIndex << 1) & 2), float(gl_VertexIndex & 2));
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
";

/// Strips the user's own `#version` line (the wrapper sets one) and keeps the line count, so
/// error lines still match the editor.
fn user_code(source: &str) -> String {
    source
        .lines()
        .map(|l| {
            if l.trim_start().starts_with("#version") {
                ""
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The wrapped fragment source.
#[must_use]
pub fn fragment_source(source: &str) -> String {
    format!("{HEADER}{}\n{FOOTER}", user_code(source))
}

/// Parses GLSL of `stage` into a naga module; errors as text with 1-based line numbers counted
/// from the user's first line (`line_offset` header lines are subtracted).
///
/// # Errors
/// The parse errors, one per line.
pub fn parse(stage: ShaderStage, source: &str, line_offset: usize) -> Result<Module, String> {
    let mut frontend = Frontend::default();
    frontend.parse(&Options::from(stage), source).map_err(|e| {
        e.errors
            .iter()
            .map(|err| {
                let line = err.meta.location(source).line_number as usize;
                let user = line.saturating_sub(line_offset);
                if line > line_offset {
                    format!("ERROR: line {user}: {}", err.kind)
                } else {
                    format!("ERROR: (header) {}", err.kind)
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// Parses and validates the wrapped fragment shader.
///
/// # Errors
/// Parse or validation errors as text.
pub fn fragment_module(source: &str) -> Result<Module, String> {
    let module = parse(
        ShaderStage::Fragment,
        &fragment_source(source),
        header_lines(),
    )?;
    validate(&module)?;
    Ok(module)
}

/// The vertex module.
///
/// # Errors
/// Never in practice (the source is fixed).
pub fn vertex_module() -> Result<Module, String> {
    let module = parse(ShaderStage::Vertex, VERTEX, 0)?;
    validate(&module)?;
    Ok(module)
}

fn validate(module: &Module) -> Result<(), String> {
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default(),
    )
    .validate(module)
    .map(|_| ())
    .map_err(|e| format!("ERROR: {}", e.into_inner()))
}

/// Offsets in the uniform block: (`iResolution`, `iTime`, `iMouse`, `iAudio`, `iAudio` stride,
/// block size), read from naga's layout.
#[must_use]
pub fn uniform_layout(module: &Module) -> Option<UniformLayout> {
    let var = module
        .global_variables
        .iter()
        .find(|(_, v)| {
            v.binding
                .as_ref()
                .is_some_and(|b| b.group == 0 && b.binding == 0)
        })?
        .1;
    let naga::TypeInner::Struct { members, span } = &module.types[var.ty].inner else {
        return None;
    };
    let offset = |name: &str| {
        members
            .iter()
            .find(|m| m.name.as_deref() == Some(name))
            .map(|m| m.offset)
    };
    let audio = members
        .iter()
        .find(|m| m.name.as_deref() == Some("iAudio"))?;
    let naga::TypeInner::Array { stride, .. } = module.types[audio.ty].inner else {
        return None;
    };
    Some(UniformLayout {
        resolution: offset("iResolution")?,
        time: offset("iTime")?,
        mouse: offset("iMouse")?,
        audio: audio.offset,
        audio_stride: stride,
        size: *span,
    })
}

/// Byte offsets of the uniform block members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UniformLayout {
    /// `vec3 iResolution`
    pub resolution: u32,
    /// `float iTime`
    pub time: u32,
    /// `vec4 iMouse`
    pub mouse: u32,
    /// `float iAudio[256]`
    pub audio: u32,
    /// Stride of `iAudio` elements
    pub audio_stride: u32,
    /// Block size
    pub size: u32,
}

impl UniformLayout {
    /// The block's bytes for one frame.
    #[must_use]
    pub fn bytes(&self, resolution: [f32; 3], time: f32, audio: &[f32; 256]) -> Vec<u8> {
        let mut out = vec![0u8; self.size as usize];
        let mut put = |offset: u32, v: f32| {
            let o = offset as usize;
            out[o..o + 4].copy_from_slice(&v.to_le_bytes());
        };
        for (i, r) in (0u32..).zip(resolution) {
            put(self.resolution + 4 * i, r);
        }
        put(self.time, time);
        for i in 0..4 {
            put(self.mouse + 4 * i, 0.0);
        }
        for (i, a) in (0u32..).zip(audio) {
            put(self.audio + self.audio_stride * i, *a);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use effects_core::effects::EMBEDDED_SHADERS;

    #[test]
    fn the_default_buffer_compiles_and_has_the_expected_layout() {
        let m = fragment_module(effects_core::shader::DEFAULT_BUFFER_SOURCE).unwrap();
        let l = uniform_layout(&m).unwrap();
        assert_eq!(
            (l.resolution, l.time, l.mouse, l.audio, l.audio_stride),
            (0, 12, 16, 32, 16)
        );
        assert!(vertex_module().is_ok());
    }

    #[test]
    fn errors_report_user_lines() {
        let err = fragment_module("void mainImage(out vec4 c, in vec2 f)\n{\n  c = nope;\n}\n")
            .unwrap_err();
        assert!(err.contains("line 3"), "{err}");
    }

    #[test]
    fn every_bundled_shader_compiles() {
        let failures: Vec<String> = EMBEDDED_SHADERS
            .iter()
            .filter_map(|(name, src)| fragment_module(src).err().map(|e| format!("{name}: {e}")))
            .collect();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
