// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-29        *
// ***************************************************
//! Ciel d'enregistrement sur GPU : fond, sol, étoiles, disques, Soleil, comètes.

use std::collections::{HashMap, HashSet};

use bytemuck::{Pod, Zeroable};
use image::RgbaImage;
use wgpu::util::DeviceExt;

use crate::capture_sky::{camera_basis, fov_deg, GpuSkyScene, SkyCamera, SkyComposer};
use crate::comet_catalog::CometStore;
use crate::comet_render::{self, N_TIERS, N_VARIANTS};
use crate::ephemerides_gen;
use crate::ephemeris;
use crate::geolocation::ObserverSite;
use crate::gpu::{self, COLOR_FORMAT, DEPTH_FORMAT, Offscreen};
use crate::parametres_visuels::{self, FACTEUR_TAILLE_COEUR_ETOILES};
use crate::star_catalog;
use crate::star_sprite;

const SPRITE_PAD: u32 = 256;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SkyUniform {
    look: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    lens: [f32; 4],
    sun: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StarUniform {
    look: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    lens: [f32; 4],
    site: [f32; 4],
    optics: [f32; 4],
    sprite_size: [[f32; 4]; 12],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SpriteFrame {
    viewport: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Corner {
    corner: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StarInstance {
    ra: f32,
    dec: f32,
    mag: f32,
    bv: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PlacedStar {
    center: [f32; 2],
    mag: f32,
    fade: f32,
    tint: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SpriteInstance {
    center: [f32; 2],
    half_size: [f32; 2],
    angle_mode: [f32; 2],
    tint: [f32; 4],
    extra: [f32; 4],
}

enum SpriteBind {
    White,
    Disk(String),
    Comet(String),
}

struct CachedTex {
    bind: wgpu::BindGroup,
    half_w: f32,
    half_h: f32,
}

pub struct CaptureGpu {
    render_state: egui_wgpu::RenderState,
    sky_uniform: wgpu::Buffer,
    sky_bind: wgpu::BindGroup,
    star_uniform: wgpu::Buffer,
    star_bind: wgpu::BindGroup,
    sprite_frame: wgpu::Buffer,
    sprite_frame_bind: wgpu::BindGroup,
    sky_pipeline: wgpu::RenderPipeline,
    ground_pipeline: wgpu::RenderPipeline,
    star_pipeline: wgpu::RenderPipeline,
    placed_pipeline: wgpu::RenderPipeline,
    sprite_pipeline: wgpu::RenderPipeline,
    sprite_layout: wgpu::BindGroupLayout,
    sprite_sampler: wgpu::Sampler,
    corners: wgpu::Buffer,
    indices: wgpu::Buffer,
    stars: wgpu::Buffer,
    star_count: u32,
    placed: wgpu::Buffer,
    placed_capacity: u32,
    sprites: wgpu::Buffer,
    sprite_capacity: u32,
    white: wgpu::BindGroup,
    disks: HashMap<String, CachedTex>,
    comets: HashMap<String, CachedTex>,
    target: Option<Offscreen>,
    uploaded: HashSet<String>,
    sprite_size: [[f32; 4]; 12],
}

impl CaptureGpu {
    pub fn new(render_state: egui_wgpu::RenderState) -> Result<Self, String> {
        let device = &render_state.device;
        let queue = &render_state.queue;

        let sky_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("capture-sky-layout"),
            entries: &[gpu::uniform_entry(0)],
        });
        let star_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("capture-star-layout"),
            entries: &[
                gpu::uniform_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                gpu::sampler_entry(2),
            ],
        });
        let sprite_frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("capture-sprite-frame-layout"),
            entries: &[gpu::uniform_entry(0)],
        });
        let sprite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("capture-sprite-layout"),
            entries: &[gpu::texture_entry(0), gpu::sampler_entry(1)],
        });

        let sky_uniform = uniform_buffer(device, "capture-sky", std::mem::size_of::<SkyUniform>());
        let sky_bind = bind_uniform(device, &sky_layout, &sky_uniform, "capture-sky-bind");
        let star_uniform = uniform_buffer(device, "capture-star", std::mem::size_of::<StarUniform>());
        let sprite_frame =
            uniform_buffer(device, "capture-sprite-frame", std::mem::size_of::<SpriteFrame>());
        let sprite_frame_bind = bind_uniform(
            device,
            &sprite_frame_layout,
            &sprite_frame,
            "capture-sprite-frame-bind",
        );

        let sky_shader = shader(device, "capture-sky", include_str!("shaders/capture_sky.wgsl"));
        let star_shader = shader(device, "capture-star", include_str!("shaders/capture_star.wgsl"));
        let sprite_shader =
            shader(device, "capture-sprite", include_str!("shaders/capture_sprite.wgsl"));

        let sky_pipe_layout = pipeline_layout(device, &[&sky_layout]);
        let star_pipe_layout = pipeline_layout(device, &[&star_layout]);
        let sprite_pipe_layout = pipeline_layout(device, &[&sprite_frame_layout, &sprite_layout]);

        let sky_pipeline = fullscreen_pipeline(
            device,
            "capture-sky-pipe",
            &sky_pipe_layout,
            &sky_shader,
            "fs_sky",
            false,
        );
        let ground_pipeline = fullscreen_pipeline(
            device,
            "capture-ground-pipe",
            &sky_pipe_layout,
            &sky_shader,
            "fs_ground",
            true,
        );
        let star_pipeline = sprite_pipeline(
            device,
            "capture-star-pipe",
            &star_pipe_layout,
            &star_shader,
            "vs_main",
            &[
                wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                },
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<StarInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        1 => Float32,
                        2 => Float32,
                        3 => Float32,
                        4 => Float32
                    ],
                },
            ],
        );
        let placed_pipeline = sprite_pipeline(
            device,
            "capture-placed-pipe",
            &star_pipe_layout,
            &star_shader,
            "vs_placed",
            &[
                wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                },
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<PlacedStar>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        1 => Float32x2,
                        2 => Float32,
                        3 => Float32,
                        4 => Float32x4
                    ],
                },
            ],
        );
        let sprite_pipeline = sprite_pipeline(
            device,
            "capture-sprite-pipe",
            &sprite_pipe_layout,
            &sprite_shader,
            "vs_main",
            &[
                wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                },
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<SpriteInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        1 => Float32x2,
                        2 => Float32x2,
                        3 => Float32x2,
                        4 => Float32x4,
                        5 => Float32x4
                    ],
                },
            ],
        );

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
            label: Some("capture-corners"),
            contents: bytemuck::cast_slice(&corners),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("capture-idx"),
            contents: bytemuck::cast_slice(&idx),
            usage: wgpu::BufferUsages::INDEX,
        });

        let star_instances = build_stars();
        let stars = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("capture-stars"),
            contents: bytemuck::cast_slice(&star_instances),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let placed = growable(device, "capture-placed", 64, std::mem::size_of::<PlacedStar>());
        let sprites = growable(
            device,
            "capture-sprites",
            256,
            std::mem::size_of::<SpriteInstance>(),
        );

        let sampler = gpu::clamp_sampler(device, "capture-star-samp");
        let (atlas, sprite_size) = star_atlas();
        let atlas_view = gpu::upload_rgba_array(device, queue, &atlas, "capture-star-atlas");
        let star_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("capture-star-bind"),
            layout: &star_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: star_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let sprite_sampler = gpu::clamp_sampler(device, "capture-sprite-samp");
        let white_view = gpu::upload_rgba(device, queue, &gpu::solid_pixel(), "capture-white");
        let white = tex_bind(
            device,
            &sprite_layout,
            &white_view,
            &sprite_sampler,
            "capture-white",
        );

        let mut comets = HashMap::new();
        for tier in 0..N_TIERS {
            for variant in 0..N_VARIANTS {
                let atlas_img = color_to_rgba(&comet_render::atlas_image(tier, variant));
                let view = gpu::upload_rgba(
                    device,
                    queue,
                    &atlas_img,
                    &format!("capture-comet-{tier}-{variant}"),
                );
                let bind = tex_bind(
                    device,
                    &sprite_layout,
                    &view,
                    &sprite_sampler,
                    &format!("capture-comet-bind-{tier}-{variant}"),
                );
                comets.insert(
                    format!("comet:{tier}:{variant}"),
                    CachedTex {
                        bind,
                        half_w: 1.0,
                        half_h: 1.0,
                    },
                );
            }
        }

        Ok(Self {
            render_state,
            sky_uniform,
            sky_bind,
            star_uniform,
            star_bind,
            sprite_frame,
            sprite_frame_bind,
            sky_pipeline,
            ground_pipeline,
            star_pipeline,
            placed_pipeline,
            sprite_pipeline,
            sprite_layout,
            sprite_sampler,
            corners: corners_buf,
            indices,
            stars,
            star_count: star_instances.len() as u32,
            placed,
            placed_capacity: 64,
            sprites,
            sprite_capacity: 256,
            white,
            disks: HashMap::new(),
            comets,
            target: None,
            uploaded: HashSet::new(),
            sprite_size,
        })
    }

    pub fn render(
        &mut self,
        composer: &mut SkyComposer,
        width: u32,
        height: u32,
        jd: f64,
        site: &ObserverSite,
        camera: SkyCamera,
        comets: &CometStore,
        readable: bool,
    ) -> Result<(egui::TextureId, GpuSkyScene), String> {
        let width = width.max(2);
        let height = height.max(2);
        if readable {
            Offscreen::ensure_readable(
                &mut self.target,
                &self.render_state,
                width,
                height,
                "capture",
            )?;
        } else {
            Offscreen::ensure(&mut self.target, &self.render_state, width, height, "capture")?;
        }

        let scene = composer.collect_gpu_scene(
            width,
            height,
            jd,
            site,
            camera,
            comets,
            &self.uploaded,
        );
        self.sync_disks(&scene.disks);

        let (look, right, up) = camera_basis(camera);
        let fov = fov_deg(camera.zoom).to_radians();
        let focal = (f64::from(width) * 0.5) / (fov * 0.5).tan();
        let az = scene.sun_az.to_radians();
        let alt = scene.sun_alt.to_radians();
        let sky = SkyUniform {
            look: vec4(look),
            right: vec4(right),
            up: vec4(up),
            lens: [
                focal as f32,
                width as f32,
                height as f32,
                scene.sun_alt as f32,
            ],
            sun: [
                (alt.cos() * az.sin()) as f32,
                (alt.cos() * az.cos()) as f32,
                alt.sin() as f32,
                scene.sun_az as f32,
            ],
        };
        self.render_state
            .queue
            .write_buffer(&self.sky_uniform, 0, bytemuck::bytes_of(&sky));

        let star_u = StarUniform {
            look: vec4(look),
            right: vec4(right),
            up: vec4(up),
            lens: [
                focal as f32,
                width as f32,
                height as f32,
                scene.mag_limit,
            ],
            site: [
                ephemerides_gen::local_sidereal_rad(jd, site.lon_deg) as f32,
                site.lat_deg.to_radians() as f32,
                scene.sun_alt as f32,
                parametres_visuels::FACTEUR_TAILLE_HALO_ETOILES,
            ],
            optics: [FACTEUR_TAILLE_COEUR_ETOILES, 0.0, 0.0, 0.0],
            sprite_size: self.sprite_size,
        };
        self.render_state
            .queue
            .write_buffer(&self.star_uniform, 0, bytemuck::bytes_of(&star_u));
        let frame = SpriteFrame {
            viewport: [width as f32, height as f32],
            _pad: [0.0, 0.0],
        };
        self.render_state
            .queue
            .write_buffer(&self.sprite_frame, 0, bytemuck::bytes_of(&frame));

        let placed: Vec<PlacedStar> = scene
            .star_likes
            .iter()
            .map(|star| PlacedStar {
                center: [star.x, star.y],
                mag: star.mag,
                fade: star.opacity,
                tint: [
                    star.color[0] as f32 / 255.0,
                    star.color[1] as f32 / 255.0,
                    star.color[2] as f32 / 255.0,
                    1.0,
                ],
            })
            .collect();
        self.ensure_placed_capacity(placed.len() as u32);
        if !placed.is_empty() {
            self.render_state
                .queue
                .write_buffer(&self.placed, 0, bytemuck::cast_slice(&placed));
        }

        let (draws, binds) = self.build_sprites(&scene);
        self.ensure_sprite_capacity(draws.len() as u32);
        if !draws.is_empty() {
            self.render_state
                .queue
                .write_buffer(&self.sprites, 0, bytemuck::cast_slice(&draws));
        }

        let target = self.target.as_ref().expect("cible capture");
        let mut encoder =
            self.render_state
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("capture-encoder"),
                });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("capture-pass"),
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
            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(0, &self.sky_bind, &[]);
            pass.draw(0..3, 0..1);

            if self.star_count > 0 {
                pass.set_pipeline(&self.star_pipeline);
                pass.set_bind_group(0, &self.star_bind, &[]);
                pass.set_vertex_buffer(0, self.corners.slice(..));
                pass.set_vertex_buffer(1, self.stars.slice(..));
                pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..6, 0, 0..self.star_count);
            }
            if !placed.is_empty() {
                pass.set_pipeline(&self.placed_pipeline);
                pass.set_bind_group(0, &self.star_bind, &[]);
                pass.set_vertex_buffer(0, self.corners.slice(..));
                pass.set_vertex_buffer(1, self.placed.slice(..));
                pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..6, 0, 0..placed.len() as u32);
            }

            pass.set_pipeline(&self.sprite_pipeline);
            pass.set_bind_group(0, &self.sprite_frame_bind, &[]);
            pass.set_vertex_buffer(0, self.corners.slice(..));
            pass.set_vertex_buffer(1, self.sprites.slice(..));
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
            for (i, bind) in binds.iter().enumerate() {
                pass.set_bind_group(1, self.resolve_bind(bind), &[]);
                pass.draw_indexed(0..6, 0, i as u32..i as u32 + 1);
            }

            pass.set_pipeline(&self.ground_pipeline);
            pass.set_bind_group(0, &self.sky_bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.render_state.queue.submit(Some(encoder.finish()));
        let id = self.target.as_ref().expect("cible capture").texture_id;
        Ok((id, scene))
    }

    pub fn read_pixels(&self) -> Result<RgbaImage, String> {
        let target = self
            .target
            .as_ref()
            .ok_or_else(|| "Cible GPU absente.".to_string())?;
        gpu::read_rgba(
            &self.render_state.device,
            &self.render_state.queue,
            &target.color,
            target.width,
            target.height,
        )
    }

    fn resolve_bind(&self, bind: &SpriteBind) -> &wgpu::BindGroup {
        match bind {
            SpriteBind::White => &self.white,
            SpriteBind::Disk(key) => self
                .disks
                .get(key)
                .map(|cached| &cached.bind)
                .unwrap_or(&self.white),
            SpriteBind::Comet(key) => self
                .comets
                .get(key)
                .map(|cached| &cached.bind)
                .unwrap_or(&self.white),
        }
    }

    fn sync_disks(&mut self, disks: &[crate::capture_sky::GpuBillboard]) {
        for disk in disks {
            if let Some(image) = &disk.image {
                let view = gpu::upload_rgba(
                    &self.render_state.device,
                    &self.render_state.queue,
                    image,
                    &disk.key,
                );
                let bind = tex_bind(
                    &self.render_state.device,
                    &self.sprite_layout,
                    &view,
                    &self.sprite_sampler,
                    &disk.key,
                );
                self.disks.insert(
                    disk.key.clone(),
                    CachedTex {
                        bind,
                        half_w: image.width() as f32 * 0.5,
                        half_h: image.height() as f32 * 0.5,
                    },
                );
                self.uploaded.insert(disk.key.clone());
            }
        }
        if self.disks.len() > 48 {
            let keep: HashSet<_> = disks.iter().map(|d| d.key.clone()).collect();
            self.disks.retain(|key, _| keep.contains(key));
            self.uploaded.retain(|key| keep.contains(key));
        }
    }

    fn build_sprites(&self, scene: &GpuSkyScene) -> (Vec<SpriteInstance>, Vec<SpriteBind>) {
        let mut draws = Vec::new();
        let mut binds = Vec::new();
        if let Some(sun) = scene.sun {
            let glow = sun.radius.max(2.0) * 8.5;
            let moon = sun.moon.unwrap_or((0.0, 0.0, 0.0));
            draws.push(SpriteInstance {
                center: [sun.x, sun.y],
                half_size: [glow, glow],
                angle_mode: [0.0, 1.0],
                tint: [1.0, 1.0, 1.0, 1.0],
                extra: [
                    sun.radius.max(2.0),
                    moon.0 - sun.x,
                    moon.1 - sun.y,
                    if sun.moon.is_some() { moon.2 } else { 0.0 },
                ],
            });
            binds.push(SpriteBind::White);
        }
        for point in &scene.points {
            let bright = ((1.0 - point.mag) / 6.0).clamp(0.18, 1.0);
            let core = (1.35 + 1.35 * bright).max(1.8);
            let halo = core * 2.4;
            draws.push(SpriteInstance {
                center: [point.x, point.y],
                half_size: [halo + 1.0, halo + 1.0],
                angle_mode: [0.0, 2.0],
                tint: [
                    point.color[0].max(220) as f32 / 255.0,
                    point.color[1].max(220) as f32 / 255.0,
                    point.color[2].max(210) as f32 / 255.0,
                    point.opacity,
                ],
                extra: [core, halo, 0.0, 0.0],
            });
            binds.push(SpriteBind::White);
        }
        for disk in &scene.disks {
            let (half_w, half_h) = self
                .disks
                .get(&disk.key)
                .map(|c| (c.half_w, c.half_h))
                .unwrap_or((disk.half_w, disk.half_h));
            draws.push(SpriteInstance {
                center: [disk.x, disk.y],
                half_size: [half_w, half_h],
                angle_mode: [disk.angle, 0.0],
                tint: [1.0, 1.0, 1.0, 1.0],
                extra: [0.0; 4],
            });
            binds.push(SpriteBind::Disk(disk.key.clone()));
        }
        for fill in &scene.fills {
            draws.push(SpriteInstance {
                center: [fill.x, fill.y],
                half_size: [fill.radius, fill.radius],
                angle_mode: [0.0, 3.0],
                tint: [
                    fill.color[0] as f32 / 255.0,
                    fill.color[1] as f32 / 255.0,
                    fill.color[2] as f32 / 255.0,
                    fill.color[3] as f32 / 255.0,
                ],
                extra: [0.0; 4],
            });
            binds.push(SpriteBind::White);
        }
        for comet in &scene.comets {
            draws.push(SpriteInstance {
                center: [comet.x, comet.y],
                half_size: [comet.half_w, comet.half_h],
                angle_mode: [0.0, 0.0],
                tint: [1.0, 1.0, 1.0, 1.0],
                extra: [0.0; 4],
            });
            binds.push(SpriteBind::Comet(comet.key.clone()));
        }
        (draws, binds)
    }

    fn ensure_sprite_capacity(&mut self, needed: u32) {
        if needed <= self.sprite_capacity {
            return;
        }
        self.sprite_capacity = needed.next_power_of_two().max(64);
        self.sprites = growable(
            &self.render_state.device,
            "capture-sprites",
            self.sprite_capacity,
            std::mem::size_of::<SpriteInstance>(),
        );
    }

    fn ensure_placed_capacity(&mut self, needed: u32) {
        if needed <= self.placed_capacity {
            return;
        }
        self.placed_capacity = needed.next_power_of_two().max(16);
        self.placed = growable(
            &self.render_state.device,
            "capture-placed",
            self.placed_capacity,
            std::mem::size_of::<PlacedStar>(),
        );
    }
}

fn build_stars() -> Vec<StarInstance> {
    let mut out = Vec::new();
    star_catalog::visit_hyg(|ra, dec, mag, bv| {
        out.push(StarInstance {
            ra: ra as f32,
            dec: dec as f32,
            mag,
            bv: bv.unwrap_or(99.0),
        });
    });
    star_catalog::visit_faint(|ra, dec, mag, bv| {
        out.push(StarInstance {
            ra: ra as f32,
            dec: dec as f32,
            mag,
            bv: bv.unwrap_or(99.0),
        });
    });
    out
}

fn star_atlas() -> (Vec<RgbaImage>, [[f32; 4]; 12]) {
    let sprites = star_sprite::sprite_rgba();
    let mut layers = Vec::with_capacity(12);
    let mut sizes = [[0.0; 4]; 12];
    for (i, sprite) in sprites.iter().enumerate().take(12) {
        let mut layer = RgbaImage::from_pixel(SPRITE_PAD, SPRITE_PAD, image::Rgba([0, 0, 0, 0]));
        let w = sprite.width().min(SPRITE_PAD);
        let h = sprite.height().min(SPRITE_PAD);
        for y in 0..h {
            for x in 0..w {
                layer.put_pixel(x, y, *sprite.get_pixel(x, y));
            }
        }
        sizes[i] = [w as f32, h as f32, SPRITE_PAD as f32, 0.0];
        layers.push(layer);
    }
    while layers.len() < 12 {
        layers.push(RgbaImage::from_pixel(
            SPRITE_PAD,
            SPRITE_PAD,
            image::Rgba([0, 0, 0, 0]),
        ));
    }
    (layers, sizes)
}

fn color_to_rgba(image: &egui::ColorImage) -> RgbaImage {
    let w = image.size[0] as u32;
    let h = image.size[1] as u32;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for px in &image.pixels {
        rgba.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
    }
    RgbaImage::from_raw(w, h, rgba).expect("atlas comète")
}

fn vec4(v: ephemeris::Vec3) -> [f32; 4] {
    [v.x as f32, v.y as f32, v.z as f32, 0.0]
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

fn tex_bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    label: &str,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn growable(device: &wgpu::Device, label: &str, count: u32, stride: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (count.max(1) as u64) * stride as u64,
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

fn fullscreen_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    fs: &str,
    blend: bool,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend: if blend {
                    Some(wgpu::BlendState::ALPHA_BLENDING)
                } else {
                    None
                },
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn sprite_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    vs: &str,
    buffers: &[wgpu::VertexBufferLayout<'_>],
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
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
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
    })
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    fn block_on<F: Future>(future: F) -> F::Output {
        fn clone(ptr: *const ()) -> RawWaker {
            RawWaker::new(ptr, &VTABLE)
        }
        fn wake(_: *const ()) {}
        fn wake_by_ref(_: *const ()) {}
        fn drop(_: *const ()) {}
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, wake, wake_by_ref, drop);
        let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
        let mut cx = Context::from_waker(&waker);
        let mut future = pin!(future);
        loop {
            if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
                return value;
            }
            std::thread::yield_now();
        }
    }

    #[test]
    fn capture_gpu_pipelines_compile() {
        let instance = wgpu::Instance::default();
        let adapter = match block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })) {
            Ok(adapter) => adapter,
            Err(_) => return,
        };
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("capture-test"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        }))
        .expect("device GPU");
        let renderer = egui_wgpu::Renderer::new(
            &device,
            crate::gpu::COLOR_FORMAT,
            egui_wgpu::RendererOptions::default(),
        );
        let state = egui_wgpu::RenderState {
            adapter: adapter.clone(),
            available_adapters: vec![adapter],
            instance,
            device,
            queue,
            target_format: crate::gpu::COLOR_FORMAT,
            renderer: std::sync::Arc::new(egui::mutex::RwLock::new(renderer)),
        };
        crate::capture_gpu::CaptureGpu::new(state).expect("pipelines capture");
    }
}
