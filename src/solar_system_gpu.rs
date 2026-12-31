// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-22        *
// ***************************************************
//! Scène GPU du Système Solaire : ciel, orbites, Soleil lumineux, planètes, Lune, comètes.

use bytemuck::{Pod, Zeroable};
use image::RgbaImage;
use wgpu::util::DeviceExt;

use crate::bodies::{self, Body};
use crate::comet_render::{self, N_TIERS, N_VARIANTS};
use crate::ephemeris::{Orientation, Vec3};
use crate::gpu::{self, COLOR_FORMAT, DEPTH_FORMAT, Offscreen};
use crate::star_catalog;
use crate::star_draw;

const SPHERE_SLICES: u32 = 48;
const SPHERE_STACKS: u32 = 24;
const RING_SLICES: u32 = 96;
const DEPTH_AU: f32 = 400.0;
const PLANETS: [Body; 8] = [
    Body::Mercury,
    Body::Venus,
    Body::Earth,
    Body::Mars,
    Body::Jupiter,
    Body::Saturn,
    Body::Uranus,
    Body::Neptune,
];
/// Globes texturés : les planètes, plus la Lune.
const GLOBES: [Body; 9] = [
    Body::Mercury,
    Body::Venus,
    Body::Earth,
    Body::Mars,
    Body::Jupiter,
    Body::Saturn,
    Body::Uranus,
    Body::Neptune,
    Body::Moon,
];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameUniform {
    view_proj: [[f32; 4]; 4],
    viewport: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SkyUniform {
    right: [f32; 4],
    up: [f32; 4],
    look: [f32; 4],
    lens: [f32; 4],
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
struct SunUniform {
    center_radius: [f32; 4],
    halo: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RingUniform {
    center: [f32; 4],
    axis_x: [f32; 4],
    axis_y: [f32; 4],
    axis_z: [f32; 4],
    to_sun: [f32; 4],
    zone: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Corner {
    corner: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct StarInstance {
    pub dir: [f32; 3],
    pub size_px: f32,
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LineVertex {
    pos: [f32; 3],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct CometInstance {
    pub pos: [f32; 3],
    pub tail: [f32; 2],
    pub size: [f32; 2],
    pub layer_alpha: [f32; 2],
    pub sun_dir: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MarkerInstance {
    pos: [f32; 3],
    size_px: f32,
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RingVertex {
    polar: [f32; 2],
}

pub struct GlobeDraw {
    pub body: Body,
    pub center: Vec3,
    pub radius_au: f32,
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
    pub sky_right: Vec3,
    pub sky_up: Vec3,
    pub sky_look: Vec3,
    pub focal_px: f32,
    pub sun_center: Vec3,
    pub sun_radius_au: f32,
    pub sun_halo_px: f32,
    pub sun_brightness: f32,
    /// 1 = Soleil lointain dessiné comme une étoile (noyau, halo, branches).
    pub sun_star: f32,
    pub to_camera: Vec3,
    pub globes: Vec<GlobeDraw>,
    pub lines: Vec<LineStrip>,
    /// Change quand les orbites sont reconstruites. La rotation garde la même valeur.
    pub lines_gen: u64,
    pub comets: Vec<CometInstance>,
    pub markers: Vec<(Vec3, f32, [f32; 4])>,
}

struct GlobeGpu {
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    has_texture: bool,
    stamp: Option<(u64, u64)>,
}

struct RingGpu {
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

pub struct SolarSystemGpu {
    render_state: egui_wgpu::RenderState,
    frame_uniform: wgpu::Buffer,
    frame_bind: wgpu::BindGroup,
    sky_uniform: wgpu::Buffer,
    sky_bind: wgpu::BindGroup,
    sun_halo_uniform: wgpu::Buffer,
    sun_halo_bind: wgpu::BindGroup,
    sun_core_uniform: wgpu::Buffer,
    sun_core_bind: wgpu::BindGroup,
    globes: Vec<(Body, GlobeGpu)>,
    rings: Vec<RingGpu>,
    globe_pipeline: wgpu::RenderPipeline,
    ring_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    star_pipeline: wgpu::RenderPipeline,
    sun_core_pipeline: wgpu::RenderPipeline,
    sun_halo_pipeline: wgpu::RenderPipeline,
    comet_pipeline: wgpu::RenderPipeline,
    marker_pipeline: wgpu::RenderPipeline,
    sphere_vb: wgpu::Buffer,
    sphere_ib: wgpu::Buffer,
    sphere_index_count: u32,
    ring_vb: wgpu::Buffer,
    ring_ib: wgpu::Buffer,
    ring_index_count: u32,
    corners: wgpu::Buffer,
    indices: wgpu::Buffer,
    stars: wgpu::Buffer,
    star_count: u32,
    line_vb: wgpu::Buffer,
    line_capacity: u32,
    line_gen: u64,
    line_count: u32,
    comet_vb: wgpu::Buffer,
    comet_capacity: u32,
    marker_vb: wgpu::Buffer,
    marker_capacity: u32,
    comet_bind: wgpu::BindGroup,
    target: Option<Offscreen>,
    globe_layout: wgpu::BindGroupLayout,
    map_sampler: wgpu::Sampler,
}

impl SolarSystemGpu {
    pub fn new(render_state: egui_wgpu::RenderState) -> Result<Self, String> {
        let device = &render_state.device;
        let queue = &render_state.queue;

        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("solar-frame-layout"),
            entries: &[gpu::uniform_entry(0)],
        });
        let sky_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("solar-sky-layout"),
            entries: &[
                gpu::uniform_entry(0),
                gpu::texture_entry(1),
                gpu::sampler_entry(2),
            ],
        });
        let globe_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("solar-globe-layout"),
            entries: &[
                gpu::uniform_entry(0),
                gpu::texture_entry(1),
                gpu::sampler_entry(2),
            ],
        });
        let sun_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("solar-sun-layout"),
            entries: &[gpu::uniform_entry(0)],
        });
        let ring_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("solar-ring-layout"),
            entries: &[gpu::uniform_entry(0)],
        });
        let comet_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("solar-comet-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                gpu::sampler_entry(1),
            ],
        });

        let frame_uniform =
            uniform_buffer(device, "solar-frame", std::mem::size_of::<FrameUniform>());
        let frame_bind = bind_uniform(device, &frame_layout, &frame_uniform, "solar-frame-bind");
        let sky_uniform = uniform_buffer(device, "solar-sky", std::mem::size_of::<SkyUniform>());
        let star_sampler = gpu::clamp_sampler(device, "solar-star-samp");
        let star_halo = gpu::upload_rgba(device, queue, star_draw::halo_rgba(), "solar-star-halo");
        let sky_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("solar-sky-bind"),
            layout: &sky_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: sky_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&star_halo),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&star_sampler),
                },
            ],
        });
        let sun_halo_uniform =
            uniform_buffer(device, "solar-sun-halo", std::mem::size_of::<SunUniform>());
        let sun_halo_bind = bind_uniform(
            device,
            &sun_layout,
            &sun_halo_uniform,
            "solar-sun-halo-bind",
        );
        let sun_core_uniform =
            uniform_buffer(device, "solar-sun-core", std::mem::size_of::<SunUniform>());
        let sun_core_bind = bind_uniform(
            device,
            &sun_layout,
            &sun_core_uniform,
            "solar-sun-core-bind",
        );

        let map_sampler = gpu::linear_sampler(device, "solar-map");
        let comet_sampler = gpu::clamp_sampler(device, "solar-comet");
        let max_dim = device.limits().max_texture_dimension_2d;
        let mut globes = Vec::new();
        for body in GLOBES {
            let map = gpu::prepare_map(bodies::load_texture(body), max_dim);
            let stamp = bodies::texture_stamp(body);
            globes.push((
                body,
                make_globe(
                    device,
                    queue,
                    &globe_layout,
                    &map_sampler,
                    map.as_ref(),
                    body,
                    stamp,
                ),
            ));
        }

        let mut atlas = Vec::with_capacity(N_TIERS * N_VARIANTS);
        for tier in 0..N_TIERS {
            for variant in 0..N_VARIANTS {
                atlas.push(color_to_rgba(&comet_render::atlas_image(tier, variant)));
            }
        }
        let atlas_view = gpu::upload_rgba_array(device, queue, &atlas, "solar-comet-atlas");
        let comet_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("solar-comet-bind"),
            layout: &comet_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&comet_sampler),
                },
            ],
        });

        let globe_shader = shader(
            device,
            "solar-globe",
            include_str!("shaders/earth_moon_globe.wgsl"),
        );
        let line_shader = shader(
            device,
            "solar-line",
            include_str!("shaders/earth_moon_line.wgsl"),
        );
        let star_shader = shader(
            device,
            "solar-star",
            include_str!("shaders/solar_star.wgsl"),
        );
        let sun_shader = shader(device, "solar-sun", include_str!("shaders/solar_sun.wgsl"));
        let ring_shader = shader(
            device,
            "solar-ring",
            include_str!("shaders/solar_ring.wgsl"),
        );
        let comet_shader = shader(
            device,
            "solar-comet",
            include_str!("shaders/solar_comet.wgsl"),
        );
        let marker_shader = shader(
            device,
            "solar-marker",
            include_str!("shaders/earth_moon_sat.wgsl"),
        );

        let globe_pipe_layout = pipeline_layout(device, &[&frame_layout, &globe_layout]);
        let simple_layout = pipeline_layout(device, &[&frame_layout]);
        let sky_pipe_layout = pipeline_layout(device, &[&frame_layout, &sky_layout]);
        let sun_pipe_layout = pipeline_layout(device, &[&frame_layout, &sun_layout]);
        let ring_pipe_layout = pipeline_layout(device, &[&frame_layout, &ring_layout]);
        let comet_pipe_layout = pipeline_layout(device, &[&frame_layout, &comet_layout]);

        let globe_pipeline = triangle_pipeline(
            device,
            "solar-globe-pipe",
            &globe_pipe_layout,
            &globe_shader,
            "vs_main",
            "fs_main",
            &[wgpu::VertexBufferLayout {
                array_stride: 12,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3],
            }],
            Some(wgpu::Face::Back),
            true,
            wgpu::CompareFunction::Less,
        );
        let ring_pipeline = triangle_pipeline(
            device,
            "solar-ring-pipe",
            &ring_pipe_layout,
            &ring_shader,
            "vs_main",
            "fs_main",
            &[wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2],
            }],
            None,
            true,
            wgpu::CompareFunction::LessEqual,
        );
        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("solar-line-pipe"),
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
                ..Default::default()
            },
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::LessEqual)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(color_fragment(&line_shader, "fs_main")),
            multiview_mask: None,
            cache: None,
        });
        let star_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("solar-star-pipe"),
            layout: Some(&sky_pipe_layout),
            vertex: wgpu::VertexState {
                module: &star_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: 8,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<StarInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![1 => Float32x3, 2 => Float32, 3 => Float32x4],
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::Always)),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &star_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sun_core_pipeline = triangle_pipeline(
            device,
            "solar-sun-core-pipe",
            &sun_pipe_layout,
            &sun_shader,
            "vs_core",
            "fs_core",
            &[wgpu::VertexBufferLayout {
                array_stride: 12,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3],
            }],
            Some(wgpu::Face::Back),
            true,
            wgpu::CompareFunction::Less,
        );
        let sun_halo_pipeline = triangle_pipeline(
            device,
            "solar-sun-halo-pipe",
            &sun_pipe_layout,
            &sun_shader,
            "vs_halo",
            "fs_halo",
            &[wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2],
            }],
            None,
            false,
            wgpu::CompareFunction::LessEqual,
        );
        let comet_pipeline = triangle_pipeline(
            device,
            "solar-comet-pipe",
            &comet_pipe_layout,
            &comet_shader,
            "vs_main",
            "fs_main",
            &[
                wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                },
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<CometInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        1 => Float32x3,
                        2 => Float32x2,
                        3 => Float32x2,
                        4 => Float32x2,
                        5 => Float32x2
                    ],
                },
            ],
            None,
            false,
            wgpu::CompareFunction::LessEqual,
        );
        let marker_pipeline = triangle_pipeline(
            device,
            "solar-marker-pipe",
            &simple_layout,
            &marker_shader,
            "vs_main",
            "fs_main",
            &[
                wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                },
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<MarkerInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![1 => Float32x3, 2 => Float32, 3 => Float32x4],
                },
            ],
            None,
            true,
            wgpu::CompareFunction::LessEqual,
        );

        let (sphere_pos, sphere_idx) = gpu::uv_sphere(SPHERE_SLICES, SPHERE_STACKS);
        let sphere_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("solar-sphere-vb"),
            contents: bytemuck::cast_slice(&sphere_pos),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let sphere_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("solar-sphere-ib"),
            contents: bytemuck::cast_slice(&sphere_idx),
            usage: wgpu::BufferUsages::INDEX,
        });
        let (ring_verts, ring_idx) = annulus(RING_SLICES);
        let ring_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("solar-ring-vb"),
            contents: bytemuck::cast_slice(&ring_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ring_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("solar-ring-ib"),
            contents: bytemuck::cast_slice(&ring_idx),
            usage: wgpu::BufferUsages::INDEX,
        });
        let corners = [
            Corner {
                corner: [-1.0, -1.0],
            },
            Corner {
                corner: [1.0, -1.0],
            },
            Corner { corner: [1.0, 1.0] },
            Corner {
                corner: [-1.0, 1.0],
            },
        ];
        let idx: [u16; 6] = [0, 1, 2, 0, 2, 3];
        let corners_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("solar-corners"),
            contents: bytemuck::cast_slice(&corners),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("solar-idx"),
            contents: bytemuck::cast_slice(&idx),
            usage: wgpu::BufferUsages::INDEX,
        });

        let star_instances = build_stars();
        let stars = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("solar-stars"),
            contents: bytemuck::cast_slice(&star_instances),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let ring_slots = PLANETS
            .iter()
            .map(|body| body.ring_zones().len())
            .sum::<usize>()
            .max(1);
        let mut rings = Vec::with_capacity(ring_slots);
        for i in 0..ring_slots {
            let uniform = uniform_buffer(
                device,
                &format!("solar-ring-{i}"),
                std::mem::size_of::<RingUniform>(),
            );
            let bind = bind_uniform(
                device,
                &ring_layout,
                &uniform,
                &format!("solar-ring-bind-{i}"),
            );
            rings.push(RingGpu { uniform, bind });
        }

        let line_vb = growable(
            device,
            "solar-lines",
            8192,
            std::mem::size_of::<LineVertex>(),
        );
        let comet_vb = growable(
            device,
            "solar-comets",
            256,
            std::mem::size_of::<CometInstance>(),
        );
        let marker_vb = growable(
            device,
            "solar-markers",
            256,
            std::mem::size_of::<MarkerInstance>(),
        );

        Ok(Self {
            render_state,
            frame_uniform,
            frame_bind,
            sky_uniform,
            sky_bind,
            sun_halo_uniform,
            sun_halo_bind,
            sun_core_uniform,
            sun_core_bind,
            globes,
            rings,
            globe_pipeline,
            ring_pipeline,
            line_pipeline,
            star_pipeline,
            sun_core_pipeline,
            sun_halo_pipeline,
            comet_pipeline,
            marker_pipeline,
            sphere_vb,
            sphere_ib,
            sphere_index_count: sphere_idx.len() as u32,
            ring_vb,
            ring_ib,
            ring_index_count: ring_idx.len() as u32,
            corners: corners_buf,
            indices,
            stars,
            star_count: star_instances.len() as u32,
            line_vb,
            line_capacity: 8192,
            line_gen: u64::MAX,
            line_count: 0,
            comet_vb,
            comet_capacity: 256,
            marker_vb,
            marker_capacity: 256,
            comet_bind,
            target: None,
            globe_layout,
            map_sampler,
        })
    }

    pub fn sync_maps(&mut self) {
        let max_dim = self.render_state.device.limits().max_texture_dimension_2d;
        for (body, globe) in &mut self.globes {
            let stamp = bodies::texture_stamp(*body);
            if globe.stamp == stamp {
                continue;
            }
            let map = gpu::prepare_map(bodies::load_texture(*body), max_dim);
            *globe = make_globe(
                &self.render_state.device,
                &self.render_state.queue,
                &self.globe_layout,
                &self.map_sampler,
                map.as_ref(),
                *body,
                stamp,
            );
        }
    }

    pub fn render(&mut self, scene: &SceneFrame) -> Result<egui::TextureId, String> {
        self.sync_maps();
        let width = scene.width_px.max(1);
        let height = scene.height_px.max(1);
        Offscreen::ensure(&mut self.target, &self.render_state, width, height, "solar")?;

        let frame = FrameUniform {
            view_proj: scene.view_proj,
            viewport: [width as f32, height as f32],
            _pad: [0.0, 0.0],
        };
        self.render_state
            .queue
            .write_buffer(&self.frame_uniform, 0, bytemuck::bytes_of(&frame));
        let sky = SkyUniform {
            right: vec4(scene.sky_right),
            up: vec4(scene.sky_up),
            look: vec4(scene.sky_look),
            lens: [scene.focal_px, width as f32 * 0.5, height as f32 * 0.5, 0.0],
        };
        self.render_state
            .queue
            .write_buffer(&self.sky_uniform, 0, bytemuck::bytes_of(&sky));
        let sun_center = [
            scene.sun_center.x as f32,
            scene.sun_center.y as f32,
            scene.sun_center.z as f32,
            scene.sun_radius_au,
        ];
        let sun_halo = SunUniform {
            center_radius: sun_center,
            halo: [scene.sun_halo_px, scene.sun_brightness, scene.sun_star, 0.0],
        };
        let sun_core = SunUniform {
            center_radius: sun_center,
            halo: [
                scene.sun_halo_px,
                scene.to_camera.x as f32,
                scene.to_camera.y as f32,
                scene.to_camera.z as f32,
            ],
        };
        self.render_state.queue.write_buffer(
            &self.sun_halo_uniform,
            0,
            bytemuck::bytes_of(&sun_halo),
        );
        self.render_state.queue.write_buffer(
            &self.sun_core_uniform,
            0,
            bytemuck::bytes_of(&sun_core),
        );

        for globe in &scene.globes {
            if let Some((_, gpu_globe)) = self.globes.iter().find(|(body, _)| *body == globe.body) {
                write_globe(
                    &self.render_state.queue,
                    &gpu_globe.uniform,
                    globe,
                    gpu_globe.has_texture,
                );
            }
        }

        let mut order: Vec<usize> = (0..scene.globes.len()).collect();
        order.sort_by(|&a, &b| {
            let da = -scene.globes[a].center.dot(scene.to_camera);
            let db = -scene.globes[b].center.dot(scene.to_camera);
            db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut ring_i = 0usize;
        for &gi in &order {
            let globe = &scene.globes[gi];
            for zone in globe.body.ring_zones() {
                if zone.brightness <= 0.0 {
                    continue;
                }
                if ring_i < self.rings.len() {
                    write_ring(
                        &self.render_state.queue,
                        &self.rings[ring_i].uniform,
                        globe,
                        zone,
                    );
                }
                ring_i += 1;
            }
        }

        if self.line_gen != scene.lines_gen {
            let line_verts = build_lines(&scene.lines);
            self.ensure_line_capacity(line_verts.len() as u32);
            if !line_verts.is_empty() {
                self.render_state.queue.write_buffer(
                    &self.line_vb,
                    0,
                    bytemuck::cast_slice(&line_verts),
                );
            }
            self.line_count = line_verts.len() as u32;
            self.line_gen = scene.lines_gen;
        }
        self.ensure_comet_capacity(scene.comets.len() as u32);
        if !scene.comets.is_empty() {
            self.render_state.queue.write_buffer(
                &self.comet_vb,
                0,
                bytemuck::cast_slice(&scene.comets),
            );
        }
        let markers: Vec<MarkerInstance> = scene
            .markers
            .iter()
            .map(|(pos, size, color)| MarkerInstance {
                pos: [pos.x as f32, pos.y as f32, pos.z as f32],
                size_px: *size,
                color: *color,
            })
            .collect();
        self.ensure_marker_capacity(markers.len() as u32);
        if !markers.is_empty() {
            self.render_state.queue.write_buffer(
                &self.marker_vb,
                0,
                bytemuck::cast_slice(&markers),
            );
        }

        let target = self.target.as_ref().expect("cible GPU");
        let mut encoder =
            self.render_state
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("solar-encoder"),
                });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("solar-pass"),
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
            if self.star_count > 0 {
                pass.set_pipeline(&self.star_pipeline);
                pass.set_bind_group(1, &self.sky_bind, &[]);
                pass.set_vertex_buffer(0, self.corners.slice(..));
                pass.set_vertex_buffer(1, self.stars.slice(..));
                pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..6, 0, 0..self.star_count);
            }

            pass.set_pipeline(&self.sun_halo_pipeline);
            pass.set_bind_group(1, &self.sun_halo_bind, &[]);
            pass.set_vertex_buffer(0, self.corners.slice(..));
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..6, 0, 0..1);

            if self.line_count > 0 {
                pass.set_pipeline(&self.line_pipeline);
                pass.set_vertex_buffer(0, self.line_vb.slice(..));
                pass.draw(0..self.line_count, 0..1);
            }

            pass.set_pipeline(&self.globe_pipeline);
            pass.set_vertex_buffer(0, self.sphere_vb.slice(..));
            pass.set_index_buffer(self.sphere_ib.slice(..), wgpu::IndexFormat::Uint32);
            let mut ring_i = 0usize;
            for &gi in &order {
                let globe = &scene.globes[gi];
                if let Some((_, gpu_globe)) =
                    self.globes.iter().find(|(body, _)| *body == globe.body)
                {
                    pass.set_bind_group(1, &gpu_globe.bind, &[]);
                    pass.draw_indexed(0..self.sphere_index_count, 0, 0..1);
                }
                let zones = globe.body.ring_zones();
                if !zones.is_empty() {
                    pass.set_pipeline(&self.ring_pipeline);
                    pass.set_vertex_buffer(0, self.ring_vb.slice(..));
                    pass.set_index_buffer(self.ring_ib.slice(..), wgpu::IndexFormat::Uint32);
                    for zone in zones {
                        if zone.brightness <= 0.0 {
                            continue;
                        }
                        if ring_i < self.rings.len() {
                            pass.set_bind_group(1, &self.rings[ring_i].bind, &[]);
                            pass.draw_indexed(0..self.ring_index_count, 0, 0..1);
                        }
                        ring_i += 1;
                    }
                    pass.set_pipeline(&self.globe_pipeline);
                    pass.set_vertex_buffer(0, self.sphere_vb.slice(..));
                    pass.set_index_buffer(self.sphere_ib.slice(..), wgpu::IndexFormat::Uint32);
                }
            }

            pass.set_pipeline(&self.sun_core_pipeline);
            pass.set_bind_group(1, &self.sun_core_bind, &[]);
            pass.set_vertex_buffer(0, self.sphere_vb.slice(..));
            pass.set_index_buffer(self.sphere_ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.sphere_index_count, 0, 0..1);

            if !scene.comets.is_empty() {
                pass.set_pipeline(&self.comet_pipeline);
                pass.set_bind_group(1, &self.comet_bind, &[]);
                pass.set_vertex_buffer(0, self.corners.slice(..));
                pass.set_vertex_buffer(1, self.comet_vb.slice(..));
                pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..6, 0, 0..scene.comets.len() as u32);
            }
            if !markers.is_empty() {
                pass.set_pipeline(&self.marker_pipeline);
                pass.set_vertex_buffer(0, self.corners.slice(..));
                pass.set_vertex_buffer(1, self.marker_vb.slice(..));
                pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..6, 0, 0..markers.len() as u32);
            }
        }
        self.render_state.queue.submit(Some(encoder.finish()));
        Ok(target.texture_id)
    }

    fn ensure_line_capacity(&mut self, needed: u32) {
        if needed <= self.line_capacity {
            return;
        }
        self.line_capacity = needed.next_power_of_two().max(256);
        self.line_vb = growable(
            &self.render_state.device,
            "solar-lines",
            self.line_capacity,
            std::mem::size_of::<LineVertex>(),
        );
    }

    fn ensure_comet_capacity(&mut self, needed: u32) {
        if needed <= self.comet_capacity {
            return;
        }
        self.comet_capacity = needed.next_power_of_two().max(64);
        self.comet_vb = growable(
            &self.render_state.device,
            "solar-comets",
            self.comet_capacity,
            std::mem::size_of::<CometInstance>(),
        );
    }

    fn ensure_marker_capacity(&mut self, needed: u32) {
        if needed <= self.marker_capacity {
            return;
        }
        self.marker_capacity = needed.next_power_of_two().max(64);
        self.marker_vb = growable(
            &self.render_state.device,
            "solar-markers",
            self.marker_capacity,
            std::mem::size_of::<MarkerInstance>(),
        );
    }
}

pub fn ortho_view_proj(
    right: Vec3,
    up: Vec3,
    look: Vec3,
    pan_x: f64,
    pan_y: f64,
    px_per_au_points: f64,
    room_w: f32,
    room_h: f32,
    pixels_per_point: f32,
) -> [[f32; 4]; 4] {
    let width_px = (room_w * pixels_per_point).max(1.0);
    let height_px = (room_h * pixels_per_point).max(1.0);
    let px_per_au = px_per_au_points * f64::from(pixels_per_point);
    let sx = (2.0 * px_per_au / f64::from(width_px)) as f32;
    let sy = (2.0 * px_per_au / f64::from(height_px)) as f32;
    let sz = 1.0 / (2.0 * DEPTH_AU);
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

pub fn ecliptic_orientation(orientation: Orientation) -> Orientation {
    Orientation {
        x_axis: ephemeris_ecl(orientation.x_axis),
        y_axis: ephemeris_ecl(orientation.y_axis),
        z_axis: ephemeris_ecl(orientation.z_axis),
        to_observer: ephemeris_ecl(orientation.to_observer),
        to_sun: ephemeris_ecl(orientation.to_sun),
    }
}

fn ephemeris_ecl(v: Vec3) -> Vec3 {
    crate::ephemeris::equatorial_to_ecliptic(v)
}

fn vec4(v: Vec3) -> [f32; 4] {
    [v.x as f32, v.y as f32, v.z as f32, 0.0]
}

fn color_to_rgba(image: &egui::ColorImage) -> RgbaImage {
    let w = image.size[0] as u32;
    let h = image.size[1] as u32;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for px in &image.pixels {
        rgba.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
    }
    RgbaImage::from_raw(w, h, rgba).expect("atlas")
}

fn build_stars() -> Vec<StarInstance> {
    let mut out = Vec::new();
    // Fond fixe : le zoom de la carte ne change ni la taille ni la luminance.
    let fov = star_draw::fov_for_magnification(1.0);
    for star in star_catalog::stars() {
        if star.mag > 8.0 {
            continue;
        }
        let dir = star_catalog::ra_dec_unit(star.ra, star.dec);
        let Some(rc) = star_draw::compute_rc_mag(star.mag, fov) else {
            continue;
        };
        let rgb = star_catalog::color_for_bv(star.bv);
        let color = [
            f32::from(rgb.r()) / 255.0,
            f32::from(rgb.g()) / 255.0,
            f32::from(rgb.b()) / 255.0,
            rc.luminance,
        ];
        out.push(StarInstance {
            dir: [dir.x as f32, dir.y as f32, dir.z as f32],
            size_px: rc.radius.max(0.6),
            color,
        });
    }
    out
}

fn annulus(slices: u32) -> (Vec<RingVertex>, Vec<u32>) {
    let mut verts = Vec::new();
    for i in 0..=slices {
        let a = i as f32 / slices as f32;
        verts.push(RingVertex { polar: [0.0, a] });
        verts.push(RingVertex { polar: [1.0, a] });
    }
    let mut idx = Vec::new();
    for i in 0..slices {
        let i0 = i * 2;
        idx.extend_from_slice(&[i0, i0 + 1, i0 + 2, i0 + 1, i0 + 3, i0 + 2]);
    }
    (verts, idx)
}

fn make_globe(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    map: Option<&RgbaImage>,
    body: Body,
    stamp: Option<(u64, u64)>,
) -> GlobeGpu {
    let uniform = uniform_buffer(
        device,
        &format!("solar-{}-uniform", body.file_stem()),
        std::mem::size_of::<GlobeUniform>(),
    );
    let (view, has_texture) = match map {
        Some(image) => (
            gpu::upload_rgba(
                device,
                queue,
                image,
                &format!("solar-{}-map", body.file_stem()),
            ),
            true,
        ),
        None => (
            gpu::upload_rgba(
                device,
                queue,
                &gpu::solid_pixel(),
                &format!("solar-{}-map", body.file_stem()),
            ),
            false,
        ),
    };
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(&format!("solar-{}-bind", body.file_stem())),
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
        stamp,
    }
}

fn write_globe(queue: &wgpu::Queue, buffer: &wgpu::Buffer, draw: &GlobeDraw, has_texture: bool) {
    let uniform = GlobeUniform {
        center_radius: [
            draw.center.x as f32,
            draw.center.y as f32,
            draw.center.z as f32,
            draw.radius_au,
        ],
        axis_x: vec4(draw.orientation.x_axis),
        axis_y: vec4(draw.orientation.y_axis),
        axis_z: vec4(draw.orientation.z_axis),
        to_sun: vec4(draw.to_sun),
        to_observer: vec4(draw.orientation.to_observer),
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

fn write_ring(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    globe: &GlobeDraw,
    zone: &bodies::RingZone,
) {
    let uniform = RingUniform {
        center: vec4(globe.center),
        axis_x: vec4(globe.orientation.x_axis),
        axis_y: vec4(globe.orientation.y_axis),
        axis_z: vec4(globe.orientation.z_axis),
        to_sun: vec4(globe.to_sun),
        zone: [
            globe.radius_au,
            zone.inner as f32,
            zone.outer as f32,
            zone.brightness as f32,
        ],
    };
    queue.write_buffer(buffer, 0, bytemuck::bytes_of(&uniform));
}

fn build_lines(strips: &[LineStrip]) -> Vec<LineVertex> {
    let mut out = Vec::new();
    for strip in strips {
        if strip.points.len() < 2 {
            continue;
        }
        for pair in strip.points.windows(2) {
            out.push(LineVertex {
                pos: [pair[0].x as f32, pair[0].y as f32, pair[0].z as f32],
                color: strip.color,
            });
            out.push(LineVertex {
                pos: [pair[1].x as f32, pair[1].y as f32, pair[1].z as f32],
                color: strip.color,
            });
        }
        if strip.close {
            let first = strip.points[0];
            let last = *strip.points.last().unwrap();
            out.push(LineVertex {
                pos: [last.x as f32, last.y as f32, last.z as f32],
                color: strip.color,
            });
            out.push(LineVertex {
                pos: [first.x as f32, first.y as f32, first.z as f32],
                color: strip.color,
            });
        }
    }
    out
}

fn uniform_buffer(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn bind_uniform(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
    label: &str,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    })
}

fn growable(device: &wgpu::Device, label: &str, count: u32, stride: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (count as u64) * stride as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn shader(device: &wgpu::Device, label: &str, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn pipeline_layout(
    device: &wgpu::Device,
    layouts: &[&wgpu::BindGroupLayout],
) -> wgpu::PipelineLayout {
    let refs: Vec<Option<&wgpu::BindGroupLayout>> = layouts.iter().copied().map(Some).collect();
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &refs,
        immediate_size: 0,
    })
}

fn depth_state(write: bool, compare: wgpu::CompareFunction) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

fn color_fragment<'a>(module: &'a wgpu::ShaderModule, entry: &'a str) -> wgpu::FragmentState<'a> {
    wgpu::FragmentState {
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        targets: &[Some(wgpu::ColorTargetState {
            format: COLOR_FORMAT,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })],
    }
}

fn triangle_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    vs: &str,
    fs: &str,
    buffers: &[wgpu::VertexBufferLayout<'_>],
    cull: Option<wgpu::Face>,
    depth_write: bool,
    compare: wgpu::CompareFunction,
) -> wgpu::RenderPipeline {
    let owned: Vec<Option<wgpu::VertexBufferLayout<'_>>> =
        buffers.iter().cloned().map(Some).collect();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: &owned,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: cull,
            ..Default::default()
        },
        depth_stencil: Some(depth_state(depth_write, compare)),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(color_fragment(module, fs)),
        multiview_mask: None,
        cache: None,
    })
}
