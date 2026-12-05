//! The Shaders effect's program model (`ShaderProgram` / `ShaderPass`, JSON compatible with the
//! C++ plugin) and the rendering service the plugin provides (GPU code lives outside this
//! crate).

use crate::palette::Rgba;
use serde_json::{Value, json};

/// `ShaderPass::Type`, same numbering (saved as the `type` number).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassKind {
    /// An image file as texture
    Texture = 0,
    /// The audio spectrum as a 512 x 2 texture
    Audio = 1,
    /// A `mainImage` shader rendered to a texture
    Buffer = 2,
}

impl PassKind {
    /// From the saved number (unknown numbers are buffers, the C++ default case draws
    /// nothing; buffers are the only kind that does draw).
    #[must_use]
    pub fn from_index(i: i64) -> Self {
        match i {
            0 => Self::Texture,
            1 => Self::Audio,
            _ => Self::Buffer,
        }
    }

    /// The saved number.
    #[must_use]
    pub fn index(self) -> i64 {
        self as i64
    }
}

/// Default source of a new buffer pass (`ShaderPass::ShaderPass(BUFFER)`).
pub const DEFAULT_BUFFER_SOURCE: &str = "void mainImage( out vec4 fragColor, in vec2 fragCoord )\n{\n  fragColor = vec4(1.0,0.0,0.0,1.0);\n}\n";

/// One pass (`ShaderPass` with its `ShaderPassData`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderPass {
    /// Kind
    pub kind: PassKind,
    /// GLSL `mainImage` source (buffers)
    pub fragment_shader: String,
    /// Image file (textures)
    pub texture_path: String,
}

impl ShaderPass {
    /// A new pass of `kind` (buffers get the red default shader).
    #[must_use]
    pub fn new(kind: PassKind) -> Self {
        Self {
            kind,
            fragment_shader: if kind == PassKind::Buffer {
                DEFAULT_BUFFER_SOURCE.to_owned()
            } else {
                String::new()
            },
            texture_path: String::new(),
        }
    }

    /// `ShaderPass::ToJSON`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "type": self.kind.index(),
            "fragment_shader": self.fragment_shader,
            "texture_path": self.texture_path,
        })
    }

    /// `ShaderPass::FromJSON` (missing fields stay empty).
    #[must_use]
    pub fn from_json(j: &Value) -> Self {
        let text = |k: &str| {
            j.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Self {
            kind: PassKind::from_index(j.get("type").and_then(Value::as_i64).unwrap_or(2)),
            fragment_shader: text("fragment_shader"),
            texture_path: text("texture_path"),
        }
    }
}

/// A program: up to four input passes (`iChannel0..3`) and the main pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderProgram {
    /// The main image pass
    pub main_pass: ShaderPass,
    /// Input passes, bound to `iChannel0..` in order
    pub passes: Vec<ShaderPass>,
    /// `#version` text of the editor (saved; the GPU path always compiles GLSL 450)
    pub version: String,
    /// Render width
    pub width: u32,
    /// Render height
    pub height: u32,
}

impl Default for ShaderProgram {
    fn default() -> Self {
        Self {
            main_pass: ShaderPass::new(PassKind::Buffer),
            passes: Vec::new(),
            version: "110".into(),
            width: 128,
            height: 128,
        }
    }
}

impl ShaderProgram {
    /// A program running `source` as its main pass.
    #[must_use]
    pub fn with_main(source: &str) -> Self {
        let mut p = Self::default();
        source.clone_into(&mut p.main_pass.fragment_shader);
        p
    }

    /// `ShaderProgram::ToJSON`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "main_pass": self.main_pass.to_json(),
            "version": self.version,
            "width": self.width,
            "height": self.height,
            "passes": self.passes.iter().map(ShaderPass::to_json).collect::<Vec<_>>(),
        })
    }

    /// `ShaderProgram::FromJSON` (missing fields keep the defaults).
    #[must_use]
    pub fn from_json(j: &Value) -> Self {
        let d = Self::default();
        let size = |k: &str, dflt: u32| {
            j.get(k)
                .and_then(Value::as_i64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(dflt)
        };
        Self {
            main_pass: j
                .get("main_pass")
                .map_or(d.main_pass, ShaderPass::from_json),
            passes: j
                .get("passes")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(ShaderPass::from_json).collect())
                .unwrap_or_default(),
            version: j
                .get("version")
                .and_then(Value::as_str)
                .map_or(d.version, str::to_owned),
            width: size("width", d.width),
            height: size("height", d.height),
        }
    }
}

/// Per-frame inputs (`Uniforms`).
#[derive(Debug, Clone, Copy)]
pub struct ShaderFrame<'a> {
    /// `iTime`
    pub time: f32,
    /// `iAudio` (the processor's `fft_fltr`)
    pub audio: &'a [f32; 256],
}

/// A compiled program on the GPU (`ShaderRenderer` + its `ShaderProgram`).
pub trait ShaderRenderer: Send {
    /// The compile log (`ShaderProgram::Compile`: main pass first, then the passes; empty
    /// when everything compiled).
    fn log(&self) -> String;
    /// Renders one frame; the image is top row first, like `QOpenGLFramebufferObject::toImage`.
    fn render(&mut self, frame: &ShaderFrame<'_>) -> Option<Rgba>;
}

/// Compiles programs for the GPU.
pub trait ShaderService: Send + Sync {
    /// Compiles `program`. Passes that fail to compile render black and report in the log;
    /// `Err` means no GPU renderer is available at all.
    ///
    /// # Errors
    /// When no GPU adapter or device can be created.
    fn create(&self, program: &ShaderProgram) -> Result<Box<dyn ShaderRenderer>, String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_json_round_trips_with_the_cpp_keys() {
        let mut p =
            ShaderProgram::with_main("void mainImage(out vec4 c, in vec2 f) { c = vec4(1); }");
        p.passes.push(ShaderPass::new(PassKind::Audio));
        p.passes.push(ShaderPass {
            texture_path: "C:/a.png".into(),
            ..ShaderPass::new(PassKind::Texture)
        });
        let j = p.to_json();
        assert_eq!(j["main_pass"]["type"], 2);
        assert_eq!(j["passes"][1]["type"], 0);
        assert_eq!(j["version"], "110");
        assert_eq!(ShaderProgram::from_json(&j), p);
    }
}
