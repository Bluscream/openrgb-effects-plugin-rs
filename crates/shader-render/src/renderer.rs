//! One compiled program (`ShaderProgram::Compile` / `Draw` / `Image`).
//!
//! Orientation: render targets store OpenGL rows bottom first (`fragCoord` is the raw
//! `gl_FragCoord`, which wgpu counts from the target's first row), so sampling a pass output
//! with `fragCoord / iResolution` matches OpenGL; texture files are flipped on upload like
//! `img.mirrored(false, true)`; the final image is flipped back, like `fbo->toImage()`.
//!
//! Channel wiring as in `ShaderProgram::Draw`: input pass `i` is texture unit `i`; a buffer
//! pass reads the outputs already drawn this frame and the previous frame's for the others
//! (including its own), the main pass reads every input of this frame.

use crate::gpu::{self, FORMAT, Gpu};
use crate::wrap::{self, UniformLayout};
use effects_core::palette::Rgba;
use effects_core::shader::{PassKind, ShaderFrame, ShaderPass, ShaderProgram, ShaderRenderer};
use std::sync::Arc;

/// A buffer pass on the GPU: pipeline (None when it failed to compile) and two targets.
struct BufferGpu {
    pipeline: Option<wgpu::RenderPipeline>,
    layout: Option<UniformLayout>,
    uniforms: wgpu::Buffer,
    targets: [wgpu::Texture; 2],
    front: usize,
}

enum PassGpu {
    Buffer(BufferGpu),
    Texture(Option<wgpu::Texture>),
    Audio(wgpu::Texture),
}

/// The renderer of one program.
pub struct GpuRenderer {
    gpu: Arc<Gpu>,
    width: u32,
    height: u32,
    inputs: Vec<PassGpu>,
    main: BufferGpu,
    log: String,
}

fn target(gpu: &Gpu, width: u32, height: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shaders target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Compiles a buffer pass; the log gets the errors.
fn buffer(gpu: &Gpu, source: &str, width: u32, height: u32, log: &mut String) -> BufferGpu {
    let (pipeline, layout) = match wrap::fragment_module(source) {
        Ok(module) => {
            let layout = wrap::uniform_layout(&module);
            let fragment = gpu
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("shaders fragment"),
                    source: wgpu::ShaderSource::Naga(std::borrow::Cow::Owned(module)),
                });
            let pipeline = gpu
                .device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("shaders pass"),
                    layout: Some(&gpu.pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &gpu.vertex,
                        entry_point: Some("main"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers: &[],
                    },
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &fragment,
                        entry_point: Some("main"),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: FORMAT,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                });
            (Some(pipeline), layout)
        }
        Err(e) => {
            log.push_str(&e);
            log.push('\n');
            (None, None)
        }
    };
    let size = layout.map_or(16, |l| u64::from(l.size));
    BufferGpu {
        pipeline,
        layout,
        uniforms: gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shaders uniforms"),
            size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
        targets: [target(gpu, width, height), target(gpu, width, height)],
        front: 0,
    }
}

/// The image file, flipped so row 0 is its bottom row; `None` when it cannot be read.
fn texture_file(gpu: &Gpu, path: &str) -> Option<wgpu::Texture> {
    if path.is_empty() {
        return None;
    }
    let img = image::open(path).ok()?.flipv().to_rgba8();
    let (w, h) = img.dimensions();
    Some(gpu::texture(&gpu.device, &gpu.queue, w, h, img.as_raw()))
}

/// `ShaderPass::Draw(AUDIO)`: the 512 x 2 texture, red channel only (`R32F` upload).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ conversions
fn audio_texels(audio: &[f32; 256]) -> Vec<u8> {
    // ToRGBColor(a, a, a) read back as a QRgb red channel, without masking (values above
    // 255 spill into the neighbouring bytes like the C++ macro).
    let red = |a: u32| -> u8 {
        let c = a | a.wrapping_shl(8) | a.wrapping_shl(16);
        (c >> 16) as u8
    };
    let mut data = vec![0u8; 512 * 2 * 4];
    for (i, v) in audio.iter().enumerate() {
        let spectrum = red((v * 255.0) as i32 as u32);
        // (int)(iAudio[i] + 1.0) * 127: the cast binds before the multiplication.
        let wave = red((((f64::from(*v) + 1.0) as i32).wrapping_mul(127)) as u32);
        for (row, value) in [(0, spectrum), (1, wave)] {
            for x in [2 * i, 2 * i + 1] {
                let o = (row * 512 + x) * 4;
                data[o] = value;
                data[o + 3] = 255;
            }
        }
    }
    data
}

impl GpuRenderer {
    /// Compiles `program` (`Init` + `Compile`): the main pass first, then the inputs.
    #[must_use]
    pub fn new(gpu: Arc<Gpu>, program: &ShaderProgram) -> Self {
        let (width, height) = (program.width.max(1), program.height.max(1));
        let mut log = String::new();
        let main = buffer(
            &gpu,
            &program.main_pass.fragment_shader,
            width,
            height,
            &mut log,
        );
        let inputs = program
            .passes
            .iter()
            .take(4)
            .map(|p| Self::input(&gpu, p, width, height, &mut log))
            .collect();
        Self {
            gpu,
            width,
            height,
            inputs,
            main,
            log,
        }
    }

    fn input(gpu: &Gpu, pass: &ShaderPass, width: u32, height: u32, log: &mut String) -> PassGpu {
        match pass.kind {
            PassKind::Buffer => {
                PassGpu::Buffer(buffer(gpu, &pass.fragment_shader, width, height, log))
            }
            PassKind::Texture => PassGpu::Texture(texture_file(gpu, &pass.texture_path)),
            PassKind::Audio => PassGpu::Audio(gpu::texture(
                &gpu.device,
                &gpu.queue,
                512,
                2,
                &audio_texels(&[0.0; 256]),
            )),
        }
    }

    /// The view and sampler bound to channel `i`.
    fn channel(&self, i: usize) -> (wgpu::TextureView, &wgpu::Sampler) {
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        match self.inputs.get(i) {
            Some(PassGpu::Buffer(b)) => (view(&b.targets[b.front]), &self.gpu.nearest_clamp),
            Some(PassGpu::Texture(Some(t))) => (view(t), &self.gpu.nearest_repeat),
            Some(PassGpu::Audio(t)) => (view(t), &self.gpu.linear_repeat),
            _ => (self.gpu.black.clone(), &self.gpu.nearest_clamp),
        }
    }

    /// Draws one buffer pass into its back target and makes it the front.
    fn draw(
        &self,
        pass: &BufferGpu,
        frame: &ShaderFrame<'_>,
        encoder: &mut wgpu::CommandEncoder,
    ) -> usize {
        let back = 1 - pass.front;
        let view = pass.targets[back].create_view(&wgpu::TextureViewDescriptor::default());
        #[allow(clippy::cast_precision_loss)] // render sizes are at most 512
        let resolution = [self.width as f32, self.height as f32, 1.0];
        let bind = pass.pipeline.as_ref().zip(pass.layout).map(|(_, layout)| {
            self.gpu.queue.write_buffer(
                &pass.uniforms,
                0,
                &layout.bytes(resolution, frame.time, frame.audio),
            );
            let channels: Vec<_> = (0..4).map(|i| self.channel(i)).collect();
            let mut entries = vec![wgpu::BindGroupEntry {
                binding: 0,
                resource: pass.uniforms.as_entire_binding(),
            }];
            for (i, (v, s)) in channels.iter().enumerate() {
                let i = u32::try_from(i).unwrap_or(0);
                entries.push(wgpu::BindGroupEntry {
                    binding: 1 + i,
                    resource: wgpu::BindingResource::TextureView(v),
                });
                entries.push(wgpu::BindGroupEntry {
                    binding: 5 + i,
                    resource: wgpu::BindingResource::Sampler(s),
                });
            }
            self.gpu
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("shaders channels"),
                    layout: &self.gpu.bind_layout,
                    entries: &entries,
                })
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shaders pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                // glClear with the default clear colour.
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if let (Some(pipeline), Some(bind)) = (&pass.pipeline, &bind) {
            rp.set_pipeline(pipeline);
            rp.set_bind_group(0, bind, &[]);
            rp.draw(0..3, 0..1);
        }
        back
    }

    /// Copies the main pass's front target to the CPU, top row first.
    fn read_back(&self) -> Option<Rgba> {
        let (w, h) = (self.width, self.height);
        let padded = (w * 4).div_ceil(256) * 256;
        let buffer = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shaders readback"),
            size: u64::from(padded * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.main.targets[self.main.front],
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.gpu.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.gpu
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .ok()?;
        let mapped = slice.get_mapped_range().ok()?;
        let (wu, hu, pu) = (w as usize, h as usize, padded as usize);
        let mut data = Vec::with_capacity(wu * hu * 4);
        for row in (0..hu).rev() {
            data.extend_from_slice(&mapped[row * pu..row * pu + wu * 4]);
        }
        drop(mapped);
        buffer.unmap();
        Some(Rgba {
            width: wu,
            height: hu,
            data,
        })
    }
}

impl ShaderRenderer for GpuRenderer {
    fn log(&self) -> String {
        self.log.clone()
    }

    fn render(&mut self, frame: &ShaderFrame<'_>) -> Option<Rgba> {
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for i in 0..self.inputs.len() {
            match &self.inputs[i] {
                PassGpu::Buffer(b) => {
                    let front = self.draw(b, frame, &mut encoder);
                    if let PassGpu::Buffer(b) = &mut self.inputs[i] {
                        b.front = front;
                    }
                }
                PassGpu::Audio(t) => {
                    gpu::write(&self.gpu.queue, t, 512, 2, &audio_texels(frame.audio));
                }
                PassGpu::Texture(_) => {}
            }
        }
        self.main.front = self.draw(&self.main, frame, &mut encoder);
        self.gpu.queue.submit([encoder.finish()]);
        self.read_back()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_texture_reproduces_the_cpp_rows() {
        let mut a = [0.0f32; 256];
        a[0] = 0.5;
        a[1] = 1.5;
        let t = audio_texels(&a);
        assert_eq!((t[0], t[4]), (127, 127), "0.5 * 255 truncates to 127");
        // 1.5 * 255 = 382 = 0x17E: ToRGBColor spills, 0x17E | 0x17E00 | 0x17E0000 = 0x17F7F7E,
        // whose QRgb red byte is 0x7F.
        assert_eq!(t[8], 0x7F);
        // Second row: (int)(0.5 + 1.0) * 127 = 127, (int)(1.5 + 1.0) * 127 = 254.
        assert_eq!((t[512 * 4], t[512 * 4 + 8]), (127, 254));
    }
}
