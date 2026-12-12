// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-12        *
// ***************************************************
//! Rendu 3D wgpu du système Terre-Lune : globes, satellites, orbites.

use bytemuck::{Pod, Zeroable};
use image::{RgbaImage, imageops::FilterType};
use wgpu::util::DeviceExt;

use crate::bodies::{self, Body};
use crate::ephemeris::{Orientation, Vec3};

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SPHERE_SLICES: u32 = 64;
const SPHERE_STACKS: u32 = 32;
const DEPTH_KM: f32 = 8_000_000.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameUniform {
    view_proj: [[f32; 4]; 4],
    viewport: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlobeUniform {
    center_radius: [f32; 4],
    axis_x: [f32; 4],
    axis_y: [f32; 4],
    axis_z: [f32; 4],
    to_sun: [f32; 4],
    to_observer: [f32; 4],
    albedo_lon: [f32; 4],
    flags: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlobeVertex {
    pos: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SatCorner {
    corner: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SatInstance {
    pub pos: [f32; 3],
    pub size_px: f32,
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LineVertex {
    pos: [f32; 3],
    color: [f32; 4],
}

pub struct GlobeDraw {
    pub center_km: Vec3,
    pub radius_km: f32,
    pub orientation: Orientation,
    pub to_sun: Vec3,
    pub lon_offset: f32,
    pub albedo: [f32; 3],
}

pub struct LineStrip {
    pub points: Vec<Vec3>,
    pub color: [f32; 4],
    pub close: bool,
}

pub struct SceneFrame {
    pub width_px: u32,
    pub height_px: u32,
    pub view_proj: [[f32; 4]; 4],
    pub earth: GlobeDraw,
    pub moon: GlobeDraw,
    pub moon_farther: bool,
    pub sats: Vec<SatInstance>,
    pub lines: Vec<LineStrip>,
}

struct Offscreen {
    width: u32,
    height: u32,
    color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    texture_id: egui::TextureId,
}

struct GlobeGpu {
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    has_texture: bool,
}

pub struct EarthMoonGpu {
    render_state: egui_wgpu::RenderState,
    frame_uniform: wgpu::Buffer,
    frame_bind: wgpu::BindGroup,
    earth: GlobeGpu,
    moon: GlobeGpu,
    globe_pipeline: wgpu::RenderPipeline,
    sat_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    sphere_vb: wgpu::Buffer,
    sphere_ib: wgpu::Buffer,
    sphere_index_count: u32,
    sat_corners: wgpu::Buffer,
    sat_indices: wgpu::Buffer,
    sat_instances: wgpu::Buffer,
    sat_capacity: u32,
    line_vb: wgpu::Buffer,
    line_capacity: u32,
    target: Option<Offscreen>,
}

impl EarthMoonGpu {
    pub fn new(render_state: egui_wgpu::RenderState) -> Result<Self, String> {
        let device = &render_state.device;
        let queue = &render_state.queue;

        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("earth-moon-frame-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let globe_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("earth-moon-globe-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let frame_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("earth-moon-frame"),
            size: std::mem::size_of::<FrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("earth-moon-frame-bind"),
            layout: &frame_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_uniform.as_entire_binding(),
            }],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("earth-moon-map"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let max_dim = device.limits().max_texture_dimension_2d;
        let earth_map = prepare_map(bodies::load_texture(Body::Earth), max_dim);
        let moon_map = prepare_map(bodies::load_texture(Body::Moon), max_dim);
        let earth = make_globe(device, queue, &globe_layout, &sampler, earth_map.as_ref(), "earth");
        let moon = make_globe(device, queue, &globe_layout, &sampler, moon_map.as_ref(), "moon");

        let globe_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("earth-moon-globe"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/earth_moon_globe.wgsl").into()),
        });
        let sat_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("earth-moon-sat"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/earth_moon_sat.wgsl").into()),
        });
        let line_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("earth-moon-line"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/earth_moon_line.wgsl").into()),
        });

        let globe_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("earth-moon-globe-pipe-layout"),
            bind_group_layouts: &[Some(&frame_layout), Some(&globe_layout)],
            immediate_size: 0,
        });
        let simple_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("earth-moon-simple-pipe-layout"),
            bind_group_layouts: &[Some(&frame_layout)],
            immediate_size: 0,
        });

        let globe_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("earth-moon-globe-pipe"),
            layout: Some(&globe_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &globe_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<GlobeVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &globe_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let sat_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("earth-moon-sat-pipe"),
            layout: Some(&simple_layout),
            vertex: wgpu::VertexState {
                module: &sat_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<SatCorner>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<SatInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![1 => Float32x3, 2 => Float32, 3 => Float32x4],
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &sat_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("earth-moon-line-pipe"),
            layout: Some(&simple_layout),
            vertex: wgpu::VertexState {
                module: &line_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<LineVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &line_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let (sphere_verts, sphere_idx) = uv_sphere(SPHERE_SLICES, SPHERE_STACKS);
        let sphere_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("earth-moon-sphere-vb"),
            contents: bytemuck::cast_slice(&sphere_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let sphere_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("earth-moon-sphere-ib"),
            contents: bytemuck::cast_slice(&sphere_idx),
            usage: wgpu::BufferUsages::INDEX,
        });

        let corners = [
            SatCorner { corner: [-1.0, -1.0] },
            SatCorner { corner: [1.0, -1.0] },
            SatCorner { corner: [1.0, 1.0] },
            SatCorner { corner: [-1.0, 1.0] },
        ];
        let sat_idx: [u16; 6] = [0, 1, 2, 0, 2, 3];
        let sat_corners = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("earth-moon-sat-corners"),
            contents: bytemuck::cast_slice(&corners),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let sat_indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("earth-moon-sat-idx"),
            contents: bytemuck::cast_slice(&sat_idx),
            usage: wgpu::BufferUsages::INDEX,
        });

        let sat_capacity = 2048;
        let sat_instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("earth-moon-sat-inst"),
            size: (sat_capacity as u64) * std::mem::size_of::<SatInstance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let line_capacity = 4096;
        let line_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("earth-moon-line-vb"),
            size: (line_capacity as u64) * std::mem::size_of::<LineVertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Ok(Self {
            render_state,
            frame_uniform,
            frame_bind,
            earth,
            moon,
            globe_pipeline,
            sat_pipeline,
            line_pipeline,
            sphere_vb,
            sphere_ib,
            sphere_index_count: sphere_idx.len() as u32,
            sat_corners,
            sat_indices,
            sat_instances,
            sat_capacity,
            line_vb,
            line_capacity,
            target: None,
        })
    }

    pub fn render(&mut self, scene: &SceneFrame) -> Result<egui::TextureId, String> {
        let width = scene.width_px.max(1);
        let height = scene.height_px.max(1);
        self.ensure_target(width, height)?;

        let frame = FrameUniform {
            view_proj: scene.view_proj,
            viewport: [width as f32, height as f32],
            _pad: [0.0, 0.0],
        };
        self.render_state
            .queue
            .write_buffer(&self.frame_uniform, 0, bytemuck::bytes_of(&frame));

        write_globe(
            &self.render_state.queue,
            &self.earth.uniform,
            &scene.earth,
            self.earth.has_texture,
        );
        write_globe(
            &self.render_state.queue,
            &self.moon.uniform,
            &scene.moon,
            self.moon.has_texture,
        );

        self.ensure_sat_capacity(scene.sats.len() as u32);
        if !scene.sats.is_empty() {
            self.render_state.queue.write_buffer(
                &self.sat_instances,
                0,
                bytemuck::cast_slice(&scene.sats),
            );
        }

        let line_verts = build_lines(&scene.lines);
        self.ensure_line_capacity(line_verts.len() as u32);
        if !line_verts.is_empty() {
            self.render_state
                .queue
                .write_buffer(&self.line_vb, 0, bytemuck::cast_slice(&line_verts));
        }

        let target = self.target.as_ref().expect("cible GPU");
        let mut encoder = self
            .render_state
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("earth-moon-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("earth-moon-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.frame_bind, &[]);
            pass.set_pipeline(&self.globe_pipeline);
            pass.set_vertex_buffer(0, self.sphere_vb.slice(..));
            pass.set_index_buffer(self.sphere_ib.slice(..), wgpu::IndexFormat::Uint32);
            let (first, second) = if scene.moon_farther {
                (&self.moon, &self.earth)
            } else {
                (&self.earth, &self.moon)
            };
            pass.set_bind_group(1, &first.bind, &[]);
            pass.draw_indexed(0..self.sphere_index_count, 0, 0..1);
            pass.set_bind_group(1, &second.bind, &[]);
            pass.draw_indexed(0..self.sphere_index_count, 0, 0..1);

            if !line_verts.is_empty() {
                pass.set_pipeline(&self.line_pipeline);
                pass.set_vertex_buffer(0, self.line_vb.slice(..));
                pass.draw(0..line_verts.len() as u32, 0..1);
            }
            if !scene.sats.is_empty() {
                pass.set_pipeline(&self.sat_pipeline);
                pass.set_vertex_buffer(0, self.sat_corners.slice(..));
                pass.set_vertex_buffer(1, self.sat_instances.slice(..));
                pass.set_index_buffer(self.sat_indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..6, 0, 0..scene.sats.len() as u32);
            }
        }
        self.render_state.queue.submit(Some(encoder.finish()));
        Ok(target.texture_id)
    }

    fn ensure_target(&mut self, width: u32, height: u32) -> Result<(), String> {
        if self
            .target
            .as_ref()
            .is_some_and(|target| target.width == width && target.height == height)
        {
            return Ok(());
        }
        let device = &self.render_state.device;
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("earth-moon-color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("earth-moon-depth"),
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
            let mut renderer = self.render_state.renderer.write();
            if let Some(existing) = self.target.as_ref().map(|t| t.texture_id) {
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
        self.target = Some(Offscreen {
            width,
            height,
            color_view,
            depth_view,
            texture_id,
        });
        Ok(())
    }

    fn ensure_sat_capacity(&mut self, needed: u32) {
        if needed <= self.sat_capacity {
            return;
        }
        let cap = needed.next_power_of_two().max(64);
        self.sat_instances = self.render_state.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("earth-moon-sat-inst"),
            size: (cap as u64) * std::mem::size_of::<SatInstance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.sat_capacity = cap;
    }

    fn ensure_line_capacity(&mut self, needed: u32) {
        if needed <= self.line_capacity {
            return;
        }
        let cap = needed.next_power_of_two().max(256);
        self.line_vb = self.render_state.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("earth-moon-line-vb"),
            size: (cap as u64) * std::mem::size_of::<LineVertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.line_capacity = cap;
    }
}

pub fn ortho_view_proj(
    right: Vec3,
    up: Vec3,
    look: Vec3,
    pan_x: f64,
    pan_y: f64,
    px_per_km_points: f64,
    room_w: f32,
    room_h: f32,
    pixels_per_point: f32,
) -> [[f32; 4]; 4] {
    let width_px = (room_w * pixels_per_point).max(1.0);
    let height_px = (room_h * pixels_per_point).max(1.0);
    let px_per_km = px_per_km_points * f64::from(pixels_per_point);
    let sx = (2.0 * px_per_km / f64::from(width_px)) as f32;
    let sy = (2.0 * px_per_km / f64::from(height_px)) as f32;
    let sz = 1.0 / (2.0 * DEPTH_KM);
    let tz = 0.5;
    let tx = -(pan_x as f32) * sx;
    let ty = -(pan_y as f32) * sy;
    [
        [
            sx * right.x as f32,
            sy * up.x as f32,
            sz * look.x as f32,
            0.0,
        ],
        [
            sx * right.y as f32,
            sy * up.y as f32,
            sz * look.y as f32,
            0.0,
        ],
        [
            sx * right.z as f32,
            sy * up.z as f32,
            sz * look.z as f32,
            0.0,
        ],
        [tx, ty, tz, 1.0],
    ]
}

pub fn color32_rgba(color: egui::Color32) -> [f32; 4] {
    [
        f32::from(color.r()) / 255.0,
        f32::from(color.g()) / 255.0,
        f32::from(color.b()) / 255.0,
        f32::from(color.a()) / 255.0,
    ]
}

fn prepare_map(image: Option<RgbaImage>, max_dim: u32) -> Option<RgbaImage> {
    let image = image?;
    let w = image.width();
    let h = image.height();
    if w <= max_dim && h <= max_dim {
        return Some(image);
    }
    let scale = (max_dim as f32 / w as f32).min(max_dim as f32 / h as f32);
    let nw = ((w as f32) * scale).round().max(1.0) as u32;
    let nh = ((h as f32) * scale).round().max(1.0) as u32;
    Some(image::imageops::resize(&image, nw, nh, FilterType::Triangle))
}

fn make_globe(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    map: Option<&RgbaImage>,
    label: &str,
) -> GlobeGpu {
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(&format!("earth-moon-{label}-uniform")),
        size: std::mem::size_of::<GlobeUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let (view, has_texture) = match map {
        Some(image) => (upload_map(device, queue, image, label), true),
        None => (upload_map(device, queue, &solid_pixel(), label), false),
    };
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(&format!("earth-moon-{label}-bind")),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    GlobeGpu {
        uniform,
        bind,
        has_texture,
    }
}

fn solid_pixel() -> RgbaImage {
    RgbaImage::from_pixel(1, 1, image::Rgba([255, 255, 255, 255]))
}

fn upload_map(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    image: &RgbaImage,
    label: &str,
) -> wgpu::TextureView {
    let width = image.width().max(1);
    let height = image.height().max(1);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(&format!("earth-moon-{label}-map")),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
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
            texture: &texture,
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
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn write_globe(queue: &wgpu::Queue, buffer: &wgpu::Buffer, draw: &GlobeDraw, has_texture: bool) {
    let uniform = GlobeUniform {
        center_radius: [
            draw.center_km.x as f32,
            draw.center_km.y as f32,
            draw.center_km.z as f32,
            draw.radius_km,
        ],
        axis_x: [
            draw.orientation.x_axis.x as f32,
            draw.orientation.x_axis.y as f32,
            draw.orientation.x_axis.z as f32,
            0.0,
        ],
        axis_y: [
            draw.orientation.y_axis.x as f32,
            draw.orientation.y_axis.y as f32,
            draw.orientation.y_axis.z as f32,
            0.0,
        ],
        axis_z: [
            draw.orientation.z_axis.x as f32,
            draw.orientation.z_axis.y as f32,
            draw.orientation.z_axis.z as f32,
            0.0,
        ],
        to_sun: [
            draw.to_sun.x as f32,
            draw.to_sun.y as f32,
            draw.to_sun.z as f32,
            0.0,
        ],
        to_observer: [
            draw.orientation.to_observer.x as f32,
            draw.orientation.to_observer.y as f32,
            draw.orientation.to_observer.z as f32,
            0.0,
        ],
        albedo_lon: [
            draw.albedo[0],
            draw.albedo[1],
            draw.albedo[2],
            draw.lon_offset,
        ],
        flags: [if has_texture { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
    };
    queue.write_buffer(buffer, 0, bytemuck::bytes_of(&uniform));
}

fn uv_sphere(slices: u32, stacks: u32) -> (Vec<GlobeVertex>, Vec<u32>) {
    let mut verts = Vec::new();
    for stack in 0..=stacks {
        let v = stack as f32 / stacks as f32;
        let phi = v * std::f32::consts::PI;
        let y = phi.cos();
        let r = phi.sin();
        for slice in 0..=slices {
            let u = slice as f32 / slices as f32;
            let theta = u * std::f32::consts::TAU;
            verts.push(GlobeVertex {
                pos: [r * theta.cos(), y, r * theta.sin()],
            });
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
            // Enroulement antihoraire vu de l'extérieur : le cull Back garde l'hémisphère face caméra.
            idx.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
        }
    }
    (verts, idx)
}

fn build_lines(strips: &[LineStrip]) -> Vec<LineVertex> {
    let mut out = Vec::new();
    for strip in strips {
        if strip.points.len() < 2 {
            continue;
        }
        let push = |out: &mut Vec<LineVertex>, a: Vec3, b: Vec3| {
            out.push(LineVertex {
                pos: [a.x as f32, a.y as f32, a.z as f32],
                color: strip.color,
            });
            out.push(LineVertex {
                pos: [b.x as f32, b.y as f32, b.z as f32],
                color: strip.color,
            });
        };
        for pair in strip.points.windows(2) {
            push(&mut out, pair[0], pair[1]);
        }
        if strip.close {
            let first = strip.points[0];
            let last = *strip.points.last().unwrap();
            let gap = (first - last).length();
            if gap < first.length().max(1.0) * 0.2 {
                push(&mut out, last, first);
            }
        }
    }
    out
}
