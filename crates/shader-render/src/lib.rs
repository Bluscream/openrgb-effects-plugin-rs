//! GPU renderer of the Shaders effect: Shadertoy-style GLSL through naga's GLSL frontend,
//! rendered offscreen with wgpu (`ShaderRenderer` / `ShaderPass` of the C++ plugin).

pub mod gpu;
pub mod renderer;
pub mod wrap;

use effects_core::shader::{ShaderProgram, ShaderRenderer, ShaderService};

/// The [`ShaderService`] on the shared wgpu device (created on first use).
#[derive(Debug, Default, Clone, Copy)]
pub struct GpuShaders;

impl ShaderService for GpuShaders {
    fn create(&self, program: &ShaderProgram) -> Result<Box<dyn ShaderRenderer>, String> {
        let gpu = gpu::get()?;
        Ok(Box::new(renderer::GpuRenderer::new(gpu, program)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use effects_core::shader::{PassKind, ShaderFrame, ShaderPass};

    fn pixel(img: &effects_core::palette::Rgba, x: usize, y: usize) -> [u8; 4] {
        let o = (y * img.width + x) * 4;
        [
            img.data[o],
            img.data[o + 1],
            img.data[o + 2],
            img.data[o + 3],
        ]
    }

    /// Renders on this machine's GPU; skipped (with a note) where there is none.
    #[test]
    fn renders_passes_with_opengl_orientation() {
        if let Err(e) = gpu::get() {
            println!("skipping GPU render test: {e}");
            return;
        }
        // iChannel0: red on the bottom half (OpenGL y < half), green on top.
        let mut program = ShaderProgram::with_main(
            "void mainImage(out vec4 c, in vec2 f) {\n  vec2 uv = f / iResolution.xy;\n  c = texture(iChannel0, uv) + vec4(0.0, 0.0, uv.x > 0.5 ? 1.0 : 0.0, 1.0);\n}\n",
        );
        program.width = 8;
        program.height = 4;
        program.passes.push(ShaderPass {
            fragment_shader: "void mainImage(out vec4 c, in vec2 f) {\n  c = f.y < iResolution.y * 0.5 ? vec4(1,0,0,1) : vec4(0,1,0,1);\n}\n".into(),
            ..ShaderPass::new(PassKind::Buffer)
        });
        let mut r = GpuShaders.create(&program).unwrap();
        assert_eq!(r.log(), "");
        let img = r
            .render(&ShaderFrame {
                time: 0.0,
                audio: &[0.0; 256],
            })
            .unwrap();
        assert_eq!((img.width, img.height), (8, 4));
        // Top row of the image is OpenGL's top: green; bottom row red; right half has blue.
        assert_eq!(pixel(&img, 0, 0), [0, 255, 0, 255]);
        assert_eq!(pixel(&img, 0, 3), [255, 0, 0, 255]);
        assert_eq!(pixel(&img, 7, 3), [255, 0, 255, 255]);
    }

    #[test]
    fn compile_errors_render_black_and_are_logged() {
        if gpu::get().is_err() {
            println!("skipping GPU render test: no adapter");
            return;
        }
        let program =
            ShaderProgram::with_main("void mainImage(out vec4 c, in vec2 f) { c = oops; }");
        let mut r = GpuShaders.create(&program).unwrap();
        assert!(r.log().contains("ERROR"), "{}", r.log());
        let img = r
            .render(&ShaderFrame {
                time: 1.0,
                audio: &[0.0; 256],
            })
            .unwrap();
        assert!(img.data.chunks(4).all(|p| p[..3] == [0, 0, 0]));
    }
}
