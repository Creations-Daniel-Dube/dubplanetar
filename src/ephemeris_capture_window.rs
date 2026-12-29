// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-29        *
// ***************************************************
//! Fenêtre secondaire d'enregistrement photo / vidéo des éphémérides.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use chrono::{DateTime, Datelike, Duration as ChronoDuration, Local, Timelike, Utc};
use image::RgbaImage;

use crate::bodies::Body;
use crate::capture_gpu::CaptureGpu;
use crate::capture_sky::{
    fov_deg, pick_star, project_star, safe_zoom, SkyCamera, SkyComposer, SkyHit, SkyTarget,
    ZOOM_BASE,
};
use crate::capture_video::Mp4Recorder;
use crate::comet_catalog::{CometElements, CometStore};
use crate::ephemerides_event_window::SelectedEvent;
use crate::ephemerides_gen::{self, LunarStarOccultationEvent};
use crate::ephemeris;
use crate::geolocation::ObserverSite;
use crate::state::{self, StepUnit};

const CONTROLS_H: f32 = 124.0;
const FPS: f64 = 24.0;
const LABEL: egui::Color32 = egui::Color32::from_rgb(220, 228, 236);
const DIM: egui::Color32 = egui::Color32::from_rgb(150, 160, 175);
const TITLE: egui::Color32 = egui::Color32::from_rgb(40, 220, 80);

static PENDING: Mutex<Option<CaptureLaunch>> = Mutex::new(None);

#[derive(Clone, Debug)]
pub enum CaptureAim {
    Sun,
    Moon,
    Body(Body),
    Pair(Body, Body),
    Comet(CometElements),
}

#[derive(Clone, Debug)]
pub struct CaptureLaunch {
    pub event_name: String,
    pub event_when: DateTime<Local>,
    pub aim: CaptureAim,
}

impl CaptureLaunch {
    pub fn start_when(&self) -> DateTime<Local> {
        open_when(self.event_when)
    }
}

pub fn request_launch(launch: CaptureLaunch) {
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(launch);
    }
}

pub fn take_launch() -> Option<CaptureLaunch> {
    PENDING.lock().ok().and_then(|mut slot| slot.take())
}

pub fn launch_from_event(event: &SelectedEvent) -> CaptureLaunch {
    match event {
        SelectedEvent::Lunar(ev) => CaptureLaunch {
            event_name: format!("Eclipse_lunaire_{}", ev.kind),
            event_when: ev.max_local,
            aim: CaptureAim::Moon,
        },
        SelectedEvent::Solar(ev) => CaptureLaunch {
            event_name: format!("Eclipse_solaire_{}", ev.kind),
            event_when: ev.max_local,
            aim: CaptureAim::Sun,
        },
        SelectedEvent::Jupiter(ev) => launch_jupiter(ev.moon_name, ev.start_local),
        SelectedEvent::Comet(ev) => CaptureLaunch {
            event_name: format!("Comete_{}", ev.comet.label()),
            event_when: ev.perihelion_local,
            aim: CaptureAim::Comet(ev.comet.clone()),
        },
        SelectedEvent::Conjunction(ev) => CaptureLaunch {
            event_name: format!(
                "Conjonction_{}_{}",
                ev.body_a.name_fr(),
                ev.body_b.name_fr()
            ),
            event_when: ev.max_local,
            aim: CaptureAim::Pair(ev.body_a, ev.body_b),
        },
        SelectedEvent::Occultation(ev) => CaptureLaunch {
            event_name: format!(
                "Occultation_{}_{}",
                ev.body_a.name_fr(),
                ev.body_b.name_fr()
            ),
            event_when: ev.max_local,
            aim: CaptureAim::Pair(ev.body_a, ev.body_b),
        },
    }
}

pub fn launch_from_lunar_star(ev: &LunarStarOccultationEvent, star_name: &str) -> CaptureLaunch {
    CaptureLaunch {
        event_name: format!("Occultation_Lune_{star_name}"),
        event_when: ev.immersion_local,
        aim: CaptureAim::Moon,
    }
}

pub fn launch_jupiter(moon_name: &str, when: DateTime<Local>) -> CaptureLaunch {
    CaptureLaunch {
        event_name: format!("Ombre_{moon_name}_Jupiter"),
        event_when: when,
        aim: CaptureAim::Body(Body::Jupiter),
    }
}

/// Instant d'ouverture : une minute avant l'heure de l'événement.
pub fn open_when(event_when: DateTime<Local>) -> DateTime<Local> {
    event_when - ChronoDuration::minutes(1)
}

pub fn sanitize_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_alphanumeric() || ch == '-' {
            out.push(ch);
        } else if ch.is_whitespace() || ch == '_' || ch == '/' || ch == '–' {
            if !out.ends_with('_') {
                out.push('_');
            }
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "Evenement".into()
    } else {
        trimmed.to_string()
    }
}

pub fn next_capture_path(dir: &Path, when: DateTime<Local>, event_name: &str, ext: &str) -> PathBuf {
    let stamp = format!(
        "{:04}-{:02}-{:02}_{:02}{:02}{:02}",
        when.year(),
        when.month(),
        when.day(),
        when.hour(),
        when.minute(),
        when.second()
    );
    let stem = sanitize_name(event_name);
    let mut seq = 1_u32;
    loop {
        let path = dir.join(format!("{stamp}_{stem}_{seq}.{ext}"));
        if !path.exists() {
            return path;
        }
        seq += 1;
    }
}

fn captures_dir() -> PathBuf {
    let mut dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    dir.push("captures");
    dir
}

fn sky_when_for_frame(start: DateTime<Local>, frame: u64) -> DateTime<Local> {
    let nanos = (frame as i64).saturating_mul(1_000_000_000) / 24;
    start
        .checked_add_signed(ChronoDuration::nanoseconds(nanos))
        .unwrap_or(start)
}

pub struct CaptureWindow {
    open: bool,
    launch: Option<CaptureLaunch>,
    when: DateTime<Local>,
    step_unit: StepUnit,
    step_amount: i32,
    camera: SkyCamera,
    composer: SkyComposer,
    render_state: Option<egui_wgpu::RenderState>,
    gpu: Option<CaptureGpu>,
    gpu_error: Option<String>,
    gpu_preview: Option<egui::TextureId>,
    preview: Option<egui::TextureHandle>,
    preview_key: Option<(i64, u32, u32, i32, i32, i32)>,
    hits: Vec<SkyHit>,
    hit_size: (u32, u32),
    status: String,
    recording: bool,
    recorder: Option<Mp4Recorder>,
    record_start: Option<DateTime<Local>>,
    record_wall: Option<Instant>,
    frames_written: u64,
    last_video: Option<RgbaImage>,
    aimed: bool,
    track: Option<SkyTarget>,
    info: Option<SkyInfo>,
    selected: Option<SkyTarget>,
}

#[derive(Clone)]
struct SkyInfo {
    title: String,
    lines: Vec<String>,
    anchor: egui::Pos2,
    bv: Option<f32>,
}

impl CaptureWindow {
    pub fn new(render_state: Option<egui_wgpu::RenderState>) -> Self {
        Self {
            open: false,
            launch: None,
            when: Local::now(),
            step_unit: StepUnit::Seconds,
            step_amount: 1,
            camera: SkyCamera {
                look_az_deg: 180.0,
                look_alt_deg: 30.0,
                zoom: 1.0,
            },
            composer: SkyComposer::new(),
            render_state,
            gpu: None,
            gpu_error: None,
            gpu_preview: None,
            preview: None,
            preview_key: None,
            hits: Vec::new(),
            hit_size: (0, 0),
            status: String::new(),
            recording: false,
            recorder: None,
            record_start: None,
            record_wall: None,
            frames_written: 0,
            last_video: None,
            aimed: false,
            track: None,
            info: None,
            selected: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, launch: CaptureLaunch, site: Option<&ObserverSite>) {
        self.when = launch.start_when();
        self.step_unit = StepUnit::Seconds;
        self.step_amount = 1;
        self.camera.zoom = ZOOM_BASE;
        self.preview = None;
        self.preview_key = None;
        self.hits.clear();
        self.status.clear();
        self.stop_recording();
        self.aimed = false;
        self.track = Some(target_from_aim(&launch.aim));
        self.info = None;
        self.selected = None;
        if let Some(site) = site {
            self.aim_at(&launch.aim, site);
            self.aimed = true;
        } else {
            self.status = "Position observateur indisponible.".into();
        }
        self.launch = Some(launch);
        self.open = true;
    }

    fn aim_at(&mut self, aim: &CaptureAim, site: &ObserverSite) {
        let jd = ephemeris::julian_day_utc(self.when.with_timezone(&Utc));
        if let Some((az, alt)) = aim_horizontal(aim, jd, site) {
            self.camera.look_az_deg = az;
            self.camera.look_alt_deg = alt.clamp(-8.0, 89.0);
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, site: Option<&ObserverSite>, comets: &CometStore) {
        if !self.open {
            return;
        }
        let title = self
            .launch
            .as_ref()
            .map(|l| {
                format!(
                    "Enr. vidéo / photo — {}",
                    l.event_name.replace('_', " ")
                )
            })
            .unwrap_or_else(|| "Enr. vidéo / photo".into());
        let viewport_id = egui::ViewportId::from_hash_of("ephemerides-capture");
        let builder = egui::ViewportBuilder::default()
            .with_title(title)
            .with_maximized(true)
            .with_min_inner_size([960.0, 640.0]);

        let mut close = false;
        ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
            if ui.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            self.ui(ui, site, comets);
        });
        if close {
            self.close();
        }
        if self.recording {
            ctx.request_repaint();
        }
    }

    fn close(&mut self) {
        self.stop_recording();
        self.open = false;
        self.launch = None;
        self.preview = None;
        self.gpu_preview = None;
        self.last_video = None;
    }

    fn ensure_gpu(&mut self) {
        if self.gpu.is_some() || self.gpu_error.is_some() {
            return;
        }
        let Some(state) = self.render_state.clone() else {
            self.gpu_error = Some("Rendu GPU indisponible.".into());
            return;
        };
        match CaptureGpu::new(state) {
            Ok(gpu) => self.gpu = Some(gpu),
            Err(err) => self.gpu_error = Some(err),
        }
    }

    fn render_gpu(
        &mut self,
        width: u32,
        height: u32,
        jd: f64,
        site: &ObserverSite,
        comets: &CometStore,
        readable: bool,
    ) -> Result<egui::TextureId, String> {
        self.ensure_gpu();
        let gpu = self
            .gpu
            .as_mut()
            .ok_or_else(|| self.gpu_error.clone().unwrap_or_else(|| "Rendu GPU indisponible.".into()))?;
        let (id, scene) = gpu.render(
            &mut self.composer,
            width,
            height,
            jd,
            site,
            self.camera,
            comets,
            readable,
        )?;
        self.hits = scene.hits;
        self.hit_size = (width, height);
        if let Some(SkyTarget::Star { ra, dec }) = self.selected.clone() {
            if let Some(hit) = project_star(self.camera, width, height, ra, dec, jd, site) {
                self.hits.push(hit);
            }
        }
        Ok(id)
    }

    fn ui(&mut self, ui: &mut egui::Ui, site: Option<&ObserverSite>, comets: &CometStore) {
        if !self.aimed {
            if let (Some(site), Some(launch)) = (site, self.launch.as_ref()) {
                let aim = launch.aim.clone();
                self.track = Some(target_from_aim(&aim));
                self.aim_at(&aim, site);
                self.aimed = true;
                self.preview_key = None;
                if self.status == "Position observateur indisponible." {
                    self.status.clear();
                }
            }
        } else if let Some(site) = site {
            self.follow_track(site, comets);
        }
        if self.recording {
            self.pump_record(site, comets);
        }
        let full = ui.max_rect();
        let sky_rect = egui::Rect::from_min_max(
            full.min,
            egui::pos2(full.max.x, (full.max.y - CONTROLS_H).max(full.min.y + 40.0)),
        );
        let controls = egui::Rect::from_min_max(egui::pos2(full.min.x, sky_rect.max.y), full.max);

        ui.scope_builder(egui::UiBuilder::new().max_rect(sky_rect), |ui| {
            self.paint_sky(ui, site, comets);
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(controls), |ui| {
            ui.painter()
                .rect_filled(controls, 0.0, egui::Color32::from_rgb(8, 12, 22));
            self.paint_controls(ui, site, comets, sky_rect);
        });
    }

    fn paint_sky(&mut self, ui: &mut egui::Ui, site: Option<&ObserverSite>, comets: &CometStore) {
        let rect = ui.max_rect();
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                let factor = (1.0 + f64::from(scroll) * 0.0015).clamp(0.85, 1.18);
                self.camera.zoom = safe_zoom(self.camera.zoom * factor);
                self.preview_key = None;
            }
        }
        if response.dragged() {
            let delta = response.drag_delta();
            if delta != egui::Vec2::ZERO {
                let deg_per_px = fov_deg(self.camera.zoom) / f64::from(rect.width().max(1.0));
                self.camera.look_az_deg =
                    (self.camera.look_az_deg - f64::from(delta.x) * deg_per_px).rem_euclid(360.0);
                self.camera.look_alt_deg = (self.camera.look_alt_deg + f64::from(delta.y) * deg_per_px)
                    .clamp(-89.0, 89.0);
                // Le pan libère le suivi : sinon la visée reviendrait sur l'objet.
                self.track = None;
                self.preview_key = None;
            }
        }

        let Some(site) = site else {
            ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Position observateur indisponible.",
                egui::FontId::proportional(18.0),
                DIM,
            );
            return;
        };

        let ppp = ui.ctx().pixels_per_point();
        let width = (rect.width() * ppp).round().max(2.0) as u32;
        let height = (rect.height() * ppp).round().max(2.0) as u32;

        if self.recording {
            if self.gpu_preview.is_none() {
                if let Some(image) = self.last_video.clone() {
                    self.upload_preview(ui, &image);
                }
            }
        } else {
            self.follow_track(site, comets);
            let jd = ephemeris::julian_day_utc(self.when.with_timezone(&Utc));
            let key = (
                self.when.timestamp_millis(),
                width,
                height,
                (self.camera.zoom * 100.0) as i32,
                (self.camera.look_az_deg * 100.0) as i32,
                (self.camera.look_alt_deg * 100.0) as i32,
            );
            if self.preview_key != Some(key) || (self.preview.is_none() && self.gpu_preview.is_none())
            {
                match self.render_gpu(width, height, jd, site, comets, false) {
                    Ok(id) => {
                        self.gpu_preview = Some(id);
                        self.preview = None;
                    }
                    Err(_) => {
                        let (image, hits) = self
                            .composer
                            .render(width, height, jd, site, self.camera, comets);
                        self.hits = hits;
                        self.hit_size = (width, height);
                        self.upload_preview(ui, &image);
                        self.gpu_preview = None;
                        if self.status.is_empty() {
                            if let Some(err) = &self.gpu_error {
                                self.status = format!("{err} Compositeur processeur.");
                            }
                        }
                    }
                }
                self.preview_key = Some(key);
            }
        }

        if response.double_clicked() {
            if let Some(hit) = self.hit_or_star(&response, rect, site) {
                self.track = Some(hit.target.clone());
                self.camera.look_az_deg = hit.az_deg;
                self.camera.look_alt_deg = hit.alt_deg.clamp(-8.0, 89.0);
                self.preview_key = None;
                self.follow_track(site, comets);
            }
        } else if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                if let Some(hit) = self.hit_or_star(&response, rect, site) {
                    self.selected = Some(hit.target.clone());
                    let jd = ephemeris::julian_day_utc(self.when.with_timezone(&Utc));
                    self.info = Some(SkyInfo::from_hit(&hit, pos, jd));
                } else {
                    self.info = None;
                    self.selected = None;
                }
            }
        }

        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.info = None;
            self.selected = None;
        }

        if let Some(id) = self.gpu_preview {
            ui.painter().image(
                id,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else if let Some(tex) = &self.preview {
            ui.painter().image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        self.refresh_info();
        self.paint_selection(ui, rect);
        self.show_info(ui);
    }

    fn refresh_info(&mut self) {
        let Some(selected) = self.selected.clone() else {
            return;
        };
        let Some(anchor) = self.info.as_ref().map(|info| info.anchor) else {
            return;
        };
        let jd = ephemeris::julian_day_utc(self.when.with_timezone(&Utc));
        if let Some(hit) = self.hits.iter().find(|hit| hit.target == selected) {
            self.info = Some(SkyInfo::from_hit(hit, anchor, jd));
        }
    }

    fn paint_selection(&self, ui: &egui::Ui, rect: egui::Rect) {
        let Some(selected) = &self.selected else {
            return;
        };
        let (hw, hh) = self.hit_size;
        if hw == 0 || hh == 0 {
            return;
        }
        let Some(hit) = self.hits.iter().find(|hit| hit.target == *selected) else {
            return;
        };
        let sx = rect.left() + hit.x * rect.width() / hw as f32;
        let sy = rect.top() + hit.y * rect.height() / hh as f32;
        let scale = rect.width() / hw as f32;
        let radius = (hit.radius_px * scale).max(11.0) + 5.0;
        ui.painter().circle_stroke(
            egui::pos2(sx, sy),
            radius,
            egui::Stroke::new(2.0, egui::Color32::from_rgb(230, 40, 40)),
        );
    }

    fn hit_at(&self, response: &egui::Response, rect: egui::Rect) -> Option<&SkyHit> {
        let pos = response.interact_pointer_pos()?;
        let (hw, hh) = self.hit_size;
        if hw == 0 || hh == 0 {
            return None;
        }
        let px = (pos.x - rect.left()) * (hw as f32 / rect.width().max(1.0));
        let py = (pos.y - rect.top()) * (hh as f32 / rect.height().max(1.0));
        nearest_hit(&self.hits, px, py)
    }

    fn hit_or_star(
        &mut self,
        response: &egui::Response,
        rect: egui::Rect,
        site: &ObserverSite,
    ) -> Option<SkyHit> {
        if let Some(hit) = self.hit_at(response, rect).cloned() {
            return Some(hit);
        }
        if self.gpu.is_none() {
            return None;
        }
        let pos = response.interact_pointer_pos()?;
        let (hw, hh) = self.hit_size;
        if hw == 0 || hh == 0 {
            return None;
        }
        let px = (pos.x - rect.left()) * (hw as f32 / rect.width().max(1.0));
        let py = (pos.y - rect.top()) * (hh as f32 / rect.height().max(1.0));
        let jd = ephemeris::julian_day_utc(self.when.with_timezone(&Utc));
        let hit = pick_star(self.camera, hw, hh, px, py, jd, site, 14.0)?;
        self.hits.push(hit.clone());
        Some(hit)
    }

    fn follow_track(&mut self, site: &ObserverSite, comets: &CometStore) {
        let Some(target) = self.track.clone() else {
            return;
        };
        let jd = ephemeris::julian_day_utc(self.when.with_timezone(&Utc));
        if let Some((az, alt)) = crate::capture_sky::target_horizontal(&target, jd, site, comets) {
            let alt = alt.clamp(-8.0, 89.0);
            if (self.camera.look_az_deg - az).abs() > 1e-6
                || (self.camera.look_alt_deg - alt).abs() > 1e-6
            {
                self.camera.look_az_deg = az;
                self.camera.look_alt_deg = alt;
                self.preview_key = None;
            }
        }
    }

    fn show_info(&mut self, ui: &mut egui::Ui) {
        let Some(info) = self.info.clone() else {
            return;
        };
        let mut close = false;
        egui::Area::new(ui.make_persistent_id("capture-sky-info"))
            .order(egui::Order::Foreground)
            .fixed_pos(info.anchor + egui::vec2(12.0, -8.0))
            .pivot(egui::Align2::LEFT_BOTTOM)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(egui::Color32::from_rgb(18, 22, 32))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(70, 190, 110)))
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_min_width(160.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(&info.title)
                                    .size(15.0)
                                    .color(LABEL)
                                    .strong(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(egui::RichText::new("×").color(DIM))
                                            .frame(false),
                                    )
                                    .clicked()
                                {
                                    close = true;
                                }
                            });
                        });
                        for line in &info.lines {
                            ui.label(egui::RichText::new(line).size(13.0).color(LABEL));
                        }
                        if info.lines.iter().any(|l| l.starts_with("Magnitude")) && info.bv.is_some()
                        {
                            let bv = info.bv.unwrap();
                            ui.label(
                                egui::RichText::new(format!("B−V = {bv:.2}"))
                                    .size(13.0)
                                    .color(DIM),
                            );
                        }
                    });
            });
        if close {
            self.info = None;
            self.selected = None;
        }
    }

    fn upload_preview(&mut self, ui: &egui::Ui, image: &RgbaImage) {
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        );
        match &mut self.preview {
            Some(tex) => tex.set(color, egui::TextureOptions::LINEAR),
            None => {
                self.preview = Some(ui.ctx().load_texture(
                    "capture-sky",
                    color,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
    }

    fn paint_controls(
        &mut self,
        ui: &mut egui::Ui,
        site: Option<&ObserverSite>,
        comets: &CometStore,
        sky_rect: egui::Rect,
    ) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Temps").color(TITLE).size(15.0));
            if ui
                .add_enabled(!self.recording, egui::Button::new("−"))
                .clicked()
            {
                self.step_when(true);
            }
            if ui
                .add_enabled(!self.recording, egui::Button::new("+"))
                .clicked()
            {
                self.step_when(false);
            }
            let mut unit = self.step_unit;
            ui.add_enabled_ui(!self.recording, |ui| {
                egui::ComboBox::from_id_salt("capture-step-unit")
                    .selected_text(match unit {
                        StepUnit::Seconds => "Secondes",
                        StepUnit::Minutes => "Minutes",
                        StepUnit::Hours => "Heures",
                        other => other.label(),
                    })
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut unit, StepUnit::Seconds, "Secondes");
                        ui.selectable_value(&mut unit, StepUnit::Minutes, "Minutes");
                        ui.selectable_value(&mut unit, StepUnit::Hours, "Heures");
                    });
            });
            self.step_unit = unit;
            ui.add_enabled(
                !self.recording,
                egui::DragValue::new(&mut self.step_amount).range(1..=self.step_unit.max_amount()),
            );
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(state::format_local_hms(self.when))
                    .color(LABEL)
                    .size(14.0),
            );
            ui.label(
                egui::RichText::new(format!("  {:.2}×", self.camera.zoom))
                    .color(DIM)
                    .size(13.0),
            );
            if ui.button("Grossissement de base").clicked() {
                self.camera.zoom = ZOOM_BASE;
                self.preview_key = None;
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            let can_export = site.is_some();
            if ui
                .add_enabled(can_export && !self.recording, egui::Button::new("Lancer"))
                .clicked()
            {
                self.start_recording();
            }
            if ui
                .add_enabled(self.recording, egui::Button::new("Arrêter"))
                .clicked()
            {
                self.stop_recording();
            }
            if ui
                .add_enabled(can_export && !self.recording, egui::Button::new("Photo"))
                .clicked()
            {
                self.save_photo(ui, site, comets, sky_rect);
            }
            if self.recording {
                ui.label(
                    egui::RichText::new(format!("Enregistrement… {} images", self.frames_written))
                        .color(TITLE),
                );
            }
        });
        if !self.status.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(&self.status).color(DIM).size(12.0));
            });
        }
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(
                    "Clic : infos. Double-clic : centrer et suivre. Glisser : déplacer la vue. Molette : zoom. Grossissement de base revient à 1×.",
                )
                .color(DIM)
                .size(12.0),
            );
        });
    }

    fn step_when(&mut self, backward: bool) {
        if self.recording {
            return;
        }
        if let Some(next) =
            crate::animation::step_time(self.when, self.step_amount, self.step_unit, backward)
        {
            self.when = next;
            self.preview_key = None;
        }
    }

    fn save_photo(
        &mut self,
        ui: &egui::Ui,
        site: Option<&ObserverSite>,
        comets: &CometStore,
        sky_rect: egui::Rect,
    ) {
        let Some(site) = site else {
            self.status = "Position observateur indisponible.".into();
            return;
        };
        let Some(launch) = self.launch.clone() else {
            return;
        };
        let ppp = ui.ctx().pixels_per_point();
        let mut width = (sky_rect.width() * ppp).round().max(2.0) as u32;
        let mut height = (sky_rect.height() * ppp).round().max(2.0) as u32;
        if width > 2048 {
            let scale = 2048.0 / width as f32;
            width = 2048;
            height = ((height as f32) * scale).round().max(2.0) as u32;
        }
        let jd = ephemeris::julian_day_utc(self.when.with_timezone(&Utc));
        let image = match self.render_gpu(width, height, jd, site, comets, true) {
            Ok(_) => match self.gpu.as_ref().map(|gpu| gpu.read_pixels()) {
                Some(Ok(image)) => image,
                Some(Err(err)) => {
                    self.status = err;
                    return;
                }
                None => {
                    self.status = "Rendu GPU indisponible.".into();
                    return;
                }
            },
            Err(_) => {
                let (image, _) = self
                    .composer
                    .render(width, height, jd, site, self.camera, comets);
                image
            }
        };
        self.preview_key = None;
        let dir = captures_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = format!("Dossier captures : {e}");
            return;
        }
        let path = next_capture_path(&dir, self.when, &launch.event_name, "png");
        match image.save(&path) {
            Ok(()) => self.status = format!("Photo : {}", path.display()),
            Err(e) => self.status = format!("Photo impossible : {e}"),
        }
    }

    fn start_recording(&mut self) {
        let Some(launch) = self.launch.clone() else {
            return;
        };
        let dir = captures_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = format!("Dossier captures : {e}");
            return;
        }
        let path = next_capture_path(&dir, self.when, &launch.event_name, "mp4");
        let (w, h) = SkyComposer::video_size();
        match Mp4Recorder::create(&path, w, h) {
            Ok(rec) => {
                self.recorder = Some(rec);
                self.recording = true;
                self.record_start = Some(self.when);
                self.record_wall = Some(Instant::now());
                self.frames_written = 0;
                self.last_video = None;
                self.gpu_preview = None;
                self.preview_key = None;
                self.status = format!("Vidéo : {}", path.display());
            }
            Err(e) => self.status = e,
        }
    }

    fn pump_record(&mut self, site: Option<&ObserverSite>, comets: &CometStore) {
        let Some(site) = site else {
            return;
        };
        let Some(wall) = self.record_wall else {
            return;
        };
        let Some(start) = self.record_start else {
            return;
        };
        let target = (wall.elapsed().as_secs_f64() * FPS).floor() as u64;
        let tick = Instant::now();
        while self.frames_written <= target {
            self.when = sky_when_for_frame(start, self.frames_written);
            self.follow_track(site, comets);
            let jd = ephemeris::julian_day_utc(self.when.with_timezone(&Utc));
            let (w, h) = SkyComposer::video_size();
            let image = match self.render_gpu(w, h, jd, site, comets, true) {
                Ok(id) => {
                    self.gpu_preview = Some(id);
                    match self.gpu.as_ref().map(|gpu| gpu.read_pixels()) {
                        Some(Ok(image)) => image,
                        Some(Err(err)) => {
                            self.status = err;
                            self.stop_recording();
                            break;
                        }
                        None => {
                            self.status = "Rendu GPU indisponible.".into();
                            self.stop_recording();
                            break;
                        }
                    }
                }
                Err(_) => {
                    let (image, hits) = self.composer.render(w, h, jd, site, self.camera, comets);
                    self.hits = hits;
                    self.hit_size = (w, h);
                    self.gpu_preview = None;
                    image
                }
            };
            let Some(rec) = self.recorder.as_mut() else {
                break;
            };
            if let Err(e) = rec.push(&image) {
                self.status = e;
                self.stop_recording();
                break;
            }
            self.frames_written += 1;
            self.last_video = Some(image);
            self.preview = None;
            if tick.elapsed().as_millis() > 40 && self.frames_written <= target {
                break;
            }
        }
    }

    fn stop_recording(&mut self) {
        self.recording = false;
        if let Some(rec) = self.recorder.take() {
            match rec.finish() {
                Ok(n) => {
                    if !self.status.is_empty() {
                        self.status = format!("{}  ·  {n} images", self.status);
                    } else {
                        self.status = format!("{n} images");
                    }
                }
                Err(e) => self.status = e,
            }
        }
        self.record_start = None;
        self.record_wall = None;
        self.preview_key = None;
    }
}

impl SkyInfo {
    fn from_hit(hit: &SkyHit, anchor: egui::Pos2, jd: f64) -> Self {
        let mut lines = vec![format!("Magnitude  {:.1}", hit.mag)];
        if matches!(hit.target, SkyTarget::Star { .. }) && hit.bv.is_none() {
            lines.push("B−V = —".into());
        }
        if matches!(hit.target, SkyTarget::Body(Body::Moon)) {
            let (phase, illuminated) = crate::capture_sky::moon_phase_label(jd);
            lines.push(format!("Phase  {phase}"));
            lines.push(format!("Éclairée  {:.0} %", illuminated * 100.0));
        }
        Self {
            title: hit.name.clone(),
            lines,
            anchor,
            bv: hit.bv,
        }
    }
}

fn target_from_aim(aim: &CaptureAim) -> SkyTarget {
    match aim {
        CaptureAim::Sun => SkyTarget::Sun,
        CaptureAim::Moon => SkyTarget::Body(Body::Moon),
        CaptureAim::Body(body) => SkyTarget::Body(*body),
        CaptureAim::Pair(a, b) => SkyTarget::Pair(*a, *b),
        CaptureAim::Comet(comet) => SkyTarget::Comet {
            designation: comet.designation.clone(),
        },
    }
}

fn nearest_hit(hits: &[SkyHit], px: f32, py: f32) -> Option<&SkyHit> {
    let mut best: Option<(f32, &SkyHit)> = None;
    for hit in hits {
        let d = (hit.x - px).hypot(hit.y - py);
        let reach = hit.radius_px.max(14.0);
        if d <= reach && best.is_none_or(|(best_d, _)| d < best_d) {
            best = Some((d, hit));
        }
    }
    best.map(|(_, hit)| hit)
}

fn aim_horizontal(aim: &CaptureAim, jd: f64, site: &ObserverSite) -> Option<(f64, f64)> {
    match aim {
        CaptureAim::Sun => {
            let (ra, dec, _) = ephemerides_gen::sun_equatorial_at(jd);
            Some(ephemerides_gen::horizontal_coords(ra, dec, jd, site))
        }
        CaptureAim::Moon => body_horizontal(jd, site, Body::Moon),
        CaptureAim::Body(body) => body_horizontal(jd, site, *body),
        CaptureAim::Pair(a, b) => {
            let (ra_a, dec_a) = body_radec(jd, site, *a)?;
            let (ra_b, dec_b) = body_radec(jd, site, *b)?;
            let va = radec_vec(ra_a, dec_a);
            let vb = radec_vec(ra_b, dec_b);
            let mid = (va + vb).normalized();
            let ra = mid.y.atan2(mid.x);
            let dec = mid.z.atan2(mid.x.hypot(mid.y));
            Some(ephemerides_gen::horizontal_coords(ra, dec, jd, site))
        }
        CaptureAim::Comet(comet) => {
            let geo = crate::comet_ephemeris::heliocentric_ecliptic(comet, jd)
                - ephemeris::heliocentric_ecliptic(Body::Earth, jd);
            let eq = ephemeris::ecliptic_to_equatorial(geo);
            let ra = eq.y.atan2(eq.x);
            let dec = eq.z.atan2(eq.x.hypot(eq.y));
            Some(ephemerides_gen::horizontal_coords(ra, dec, jd, site))
        }
    }
}

fn body_horizontal(jd: f64, site: &ObserverSite, body: Body) -> Option<(f64, f64)> {
    let (ra, dec) = body_radec(jd, site, body)?;
    Some(ephemerides_gen::horizontal_coords(ra, dec, jd, site))
}

fn body_radec(jd: f64, site: &ObserverSite, body: Body) -> Option<(f64, f64)> {
    let (ra, dec, _) = ephemerides_gen::body_topocentric(jd, site, body)?;
    Some((ra, dec))
}

fn radec_vec(ra: f64, dec: f64) -> ephemeris::Vec3 {
    ephemeris::Vec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn open_time_is_one_minute_before_event() {
        let event = Local
            .with_ymd_and_hms(2026, 3, 3, 22, 15, 0)
            .single()
            .unwrap();
        let open = open_when(event);
        assert_eq!(open.minute(), 14);
        assert_eq!(open.hour(), 22);
    }

    #[test]
    fn sequence_increments_when_file_exists() {
        let dir = std::env::temp_dir().join("dubplanetar-capture-seq-test");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let when = Local
            .with_ymd_and_hms(2026, 3, 3, 22, 14, 0)
            .single()
            .unwrap();
        let first = next_capture_path(&dir, when, "Eclipse lunaire", "png");
        std::fs::write(&first, b"x").unwrap();
        let second = next_capture_path(&dir, when, "Eclipse lunaire", "png");
        assert_ne!(first, second);
        assert!(
            second
                .file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with("_2.png")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn video_frame_advances_one_twenty_fourth() {
        let start = Local
            .with_ymd_and_hms(2026, 3, 3, 22, 14, 0)
            .single()
            .unwrap();
        let later = sky_when_for_frame(start, 24);
        assert_eq!((later - start).num_seconds(), 1);
    }
}
