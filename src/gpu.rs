// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-29        *
// ***************************************************
//! Noyau GPU commun : cible hors écran, upload de cartes, sphère UV.

use image::{RgbaImage, imageops::FilterType};

pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

pub struct Offscreen {
    pub width: u32,
    pub height: u32,
    pub color: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    pub depth_view: wgpu::TextureView,
    pub texture_id: egui::TextureId,
    readable: bool,
}

impl Offscreen {
    pub fn ensure(
        slot: &mut Option<Self>,
        render_state: &egui_wgpu::RenderState,
        width: u32,
        height: u32,
        label: &str,
    ) -> Result<(), String> {
        Self::ensure_with(slot, render_state, width, height, label, false)
    }

    /// Cible lisible : photo et vidéo relisent les pixels après le dessin.
    pub fn ensure_readable(
        slot: &mut Option<Self>,
        render_state: &egui_wgpu::RenderState,
        width: u32,
        height: u32,
        label: &str,
    ) -> Result<(), String> {
        Self::ensure_with(slot, render_state, width, height, label, true)
    }

    fn ensure_with(
        slot: &mut Option<Self>,
        render_state: &egui_wgpu::RenderState,
        width: u32,
        height: u32,
        label: &str,
        readable: bool,
    ) -> Result<(), String> {
        let width = width.max(1);
        let height = height.max(1);
        if slot.as_ref().is_some_and(|target| {
            target.width == width && target.height == height && target.readable == readable
        }) {
            return Ok(());
        }
        let device = &render_state.device;
        let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        if readable {
            usage |= wgpu::TextureUsages::COPY_SRC;
        }
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("{label}-color")),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage,
            view_formats: &[],
        });
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("{label}-depth")),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let texture_id = {
            let mut renderer = render_state.renderer.write();
            if let Some(existing) = slot.as_ref().map(|t| t.texture_id) {
                renderer.update_egui_texture_from_wgpu_texture(
                    device,
                    &color_view,
                    wgpu::FilterMode::Linear,
                    existing,
                );
                existing
            } else {
                renderer.register_native_texture(device, &color_view, wgpu::FilterMode::Linear)
            }
        };
        *slot = Some(Self {
            width,
            height,
            color,
            color_view,
            depth_view,
            texture_id,
            readable,
        });
        Ok(())
    }
}

/// Relit une cible `Rgba8Unorm` déjà dessinée. La largeur de ligne GPU est alignée.
pub fn read_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<RgbaImage, String> {
    let width = width.max(1);
    let height = height.max(1);
    let unpadded = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu-readback"),
        size: u64::from(padded) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("gpu-readback-encoder"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| format!("Lecture GPU : {e}"))?;
    rx.recv()
        .map_err(|_| "Lecture GPU interrompue.".to_string())?
        .map_err(|e| format!("Lecture GPU : {e}"))?;
    let mapped = slice
        .get_mapped_range()
        .map_err(|e| format!("Lecture GPU : {e}"))?;
    let mut pixels = vec![0u8; (unpadded * height) as usize];
    for y in 0..height {
        let src = (y * padded) as usize;
        let dst = (y * unpadded) as usize;
        pixels[dst..dst + unpadded as usize].copy_from_slice(&mapped[src..src + unpadded as usize]);
    }
    drop(mapped);
    buffer.unmap();
    RgbaImage::from_raw(width, height, pixels).ok_or_else(|| "Image GPU illisible.".to_string())
}

pub fn color32_rgba(color: egui::Color32) -> [f32; 4] {
    [
        f32::from(color.r()) / 255.0,
        f32::from(color.g()) / 255.0,
        f32::from(color.b()) / 255.0,
        f32::from(color.a()) / 255.0,
    ]
}

pub fn prepare_map(image: Option<RgbaImage>, max_dim: u32) -> Option<RgbaImage> {
    let image = image?;
    let w = image.width();
    let h = image.height();
    if w <= max_dim && h <= max_dim {
        return Some(image);
    }
    let scale = (max_dim as f32 / w as f32).min(max_dim as f32 / h as f32);
    let nw = ((w as f32) * scale).round().max(1.0) as u32;
    let nh = ((h as f32) * scale).round().max(1.0) as u32;
    Some(image::imageops::resize(
        &image,
        nw,
        nh,
        FilterType::Triangle,
    ))
}

pub fn solid_pixel() -> RgbaImage {
    RgbaImage::from_pixel(1, 1, image::Rgba([255, 255, 255, 255]))
}

pub fn upload_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    image: &RgbaImage,
    label: &str,
) -> wgpu::TextureView {
    let width = image.width().max(1);
    let height = image.height().max(1);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    write_rgba(queue, &texture, image);
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

pub fn upload_rgba_array(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layers: &[RgbaImage],
    label: &str,
) -> wgpu::TextureView {
    let width = layers.first().map(|img| img.width()).unwrap_or(1).max(1);
    let height = layers.first().map(|img| img.height()).unwrap_or(1).max(1);
    let count = layers.len().max(1) as u32;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: count,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (i, image) in layers.iter().enumerate() {
        write_rgba_layer(queue, &texture, image, i as u32);
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

fn write_rgba_layer(queue: &wgpu::Queue, texture: &wgpu::Texture, image: &RgbaImage, layer: u32) {
    let width = image.width().max(1);
    let height = image.height().max(1);
    let unpadded = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let mut bytes = vec![0u8; (padded * height) as usize];
    for y in 0..height {
        let src = (y * unpadded) as usize;
        let dst = (y * padded) as usize;
        bytes[dst..dst + unpadded as usize]
            .copy_from_slice(&image.as_raw()[src..src + unpadded as usize]);
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: 0,
                y: 0,
                z: layer,
            },
            aspect: wgpu::TextureAspect::All,
        },
        &bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(padded),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

fn write_rgba(queue: &wgpu::Queue, texture: &wgpu::Texture, image: &RgbaImage) {
    let width = image.width().max(1);
    let height = image.height().max(1);
    let unpadded = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let mut bytes = vec![0u8; (padded * height) as usize];
    for y in 0..height {
        let src = (y * unpadded) as usize;
        let dst = (y * padded) as usize;
        bytes[dst..dst + unpadded as usize]
            .copy_from_slice(&image.as_raw()[src..src + unpadded as usize]);
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(padded),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

pub fn uv_sphere(slices: u32, stacks: u32) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut verts = Vec::new();
    for stack in 0..=stacks {
        let v = stack as f32 / stacks as f32;
        let phi = v * std::f32::consts::PI;
        let y = phi.cos();
        let r = phi.sin();
        for slice in 0..=slices {
            let u = slice as f32 / slices as f32;
            let theta = u * std::f32::consts::TAU;
            verts.push([r * theta.cos(), y, r * theta.sin()]);
        }
    }
    let stride = slices + 1;
    let mut idx = Vec::new();
    for stack in 0..stacks {
        for slice in 0..slices {
            let i0 = stack * stride + slice;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            idx.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
        }
    }
    (verts, idx)
}

pub fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

pub fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

pub fn linear_sampler(device: &wgpu::Device, label: &str) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

pub fn clamp_sampler(device: &wgpu::Device, label: &str) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}
