//! The shared wgpu device and the resources every renderer uses.

use std::sync::{Arc, OnceLock};

/// Device, queue and the fixed pipeline pieces.
pub struct Gpu {
    /// Device
    pub device: wgpu::Device,
    /// Queue
    pub queue: wgpu::Queue,
    /// Full-screen triangle
    pub vertex: wgpu::ShaderModule,
    /// Uniforms, four textures, four samplers
    pub bind_layout: wgpu::BindGroupLayout,
    /// The pipeline layout of every buffer pass
    pub pipeline_layout: wgpu::PipelineLayout,
    /// `QOpenGLFramebufferObject` textures: nearest, clamped
    pub nearest_clamp: wgpu::Sampler,
    /// `QOpenGLTexture` defaults: nearest, repeated
    pub nearest_repeat: wgpu::Sampler,
    /// The audio texture: linear, repeated
    pub linear_repeat: wgpu::Sampler,
    /// Opaque black 1 x 1 (unbound texture units)
    pub black: wgpu::TextureView,
}

/// The render target format (`GL_RGBA8` framebuffer objects).
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

static GPU: OnceLock<Result<Arc<Gpu>, String>> = OnceLock::new();

/// The shared GPU, created on first use.
///
/// # Errors
/// When no adapter or device is available (the error is cached).
pub fn get() -> Result<Arc<Gpu>, String> {
    GPU.get_or_init(|| create().map(Arc::new)).clone()
}

fn sampler(
    device: &wgpu::Device,
    filter: wgpu::FilterMode,
    address: wgpu::AddressMode,
) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("shaders"),
        address_mode_u: address,
        address_mode_v: address,
        address_mode_w: address,
        mag_filter: filter,
        min_filter: filter,
        ..Default::default()
    })
}

fn layout_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = vec![wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }];
    for i in 0..4 {
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 1 + i,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 5 + i,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        });
    }
    entries
}

/// A texture with `data` (RGBA, row 0 first) of `width` x `height`.
#[must_use]
pub fn texture(
    gpu_device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    data: &[u8],
) -> wgpu::Texture {
    let tex = gpu_device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shaders texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    write(queue, &tex, width, height, data);
    tex
}

/// Uploads `data` (RGBA rows) into `tex`.
pub fn write(queue: &wgpu::Queue, tex: &wgpu::Texture, width: u32, height: u32, data: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

fn create() -> Result<Gpu, String> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    }))
    .map_err(|e| format!("No GPU adapter for shaders: {e}"))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("openrgb-effects shaders"),
        ..Default::default()
    }))
    .map_err(|e| format!("No GPU device for shaders: {e}"))?;
    let vertex_module = crate::wrap::vertex_module()?;
    let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shaders vertex"),
        source: wgpu::ShaderSource::Naga(std::borrow::Cow::Owned(vertex_module)),
    });
    let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("shaders bindings"),
        entries: &layout_entries(),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shaders pipeline"),
        bind_group_layouts: &[Some(&bind_layout)],
        ..Default::default()
    });
    let black_tex = texture(&device, &queue, 1, 1, &[0, 0, 0, 255]);
    Ok(Gpu {
        nearest_clamp: sampler(
            &device,
            wgpu::FilterMode::Nearest,
            wgpu::AddressMode::ClampToEdge,
        ),
        nearest_repeat: sampler(
            &device,
            wgpu::FilterMode::Nearest,
            wgpu::AddressMode::Repeat,
        ),
        linear_repeat: sampler(&device, wgpu::FilterMode::Linear, wgpu::AddressMode::Repeat),
        black: black_tex.create_view(&wgpu::TextureViewDescriptor::default()),
        device,
        queue,
        vertex,
        bind_layout,
        pipeline_layout,
    })
}
