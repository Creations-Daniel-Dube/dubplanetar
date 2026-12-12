// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-12        *
// ***************************************************
//! Terre, Lune et satellites artificiels, en vue géocentrique.
//!
//! Le catalogue entier reste en cache. Le curseur fixe combien d'objets sont
//! propagés et dessinés, dans un seul maillage de points.

use std::f64::consts::FRAC_PI_2;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{Datelike, Utc};
use image::RgbaImage;
use rayon::prelude::*;

use crate::animation;
use crate::bodies::{self, Body};
use crate::ephemeris::{self, Orientation, Vec3};
use crate::panel::Panel;
use crate::sat_catalog::{self, Constellation, GpGroup, SatStore, Snapshot, ViewMode};
use crate::sat_propagate::{self, OrbitBand, SatFix};
use crate::state::{self, Observation};

const HEADER_H: f32 = 156.0;
const FIELD_KM: f64 = 1_000_000.0;
const ZOOM_MIN: f64 = 0.35;
const ZOOM_MAX: f64 = 200.0;
const COUNT_DEFAULT: u32 = 2_000;
const COUNT_MIN: usize = 50;
const LABEL_CAP: u32 = 80;
const ORBIT_CAP: u32 = 250;
const PROP_SYNC_MAX: usize = 8_000;
const RESET_ZOOM: &str = "Grossissement par défaut";

const LABEL: egui::Color32 = egui::Color32::from_rgb(235, 235, 240);
const DIM: egui::Color32 = egui::Color32::from_rgb(180, 190, 205);
const SKY_GREEN: egui::Color32 = egui::Color32::from_rgb(40, 220, 80);
const WARN: egui::Color32 = egui::Color32::from_rgb(255, 196, 64);
const MOON_ORBIT: egui::Color32 = egui::Color32::from_rgba_unmultiplied_const(120, 150, 190, 160);
const BULK_ORBIT: egui::Color32 = egui::Color32::from_rgba_unmultiplied_const(90, 120, 150, 70);
const SELECT_ORBIT: egui::Color32 = egui::Color32::from_rgb(140, 220, 255);
const BANNER: egui::Color32 = egui::Color32::from_rgb(255, 220, 40);
const BANNER_TEXT: egui::Color32 = egui::Color32::from_rgb(20, 20, 10);

pub struct EarthMoonPanel {
    store: SatStore,
    mode: ViewMode,
    constellation: Constellation,
    /// Choix de l'utilisateur, même si le filtre courant est plus petit.
    preferred_count: u32,
    show_orbits: bool,
    show_labels: bool,
    query: String,
    selected: Option<u64>,
    pending_center: Option<u64>,
    force_analyst: bool,
    yaw: f64,
    pitch: f64,
    zoom: f64,
    pan_x_km: f64,
    pan_y_km: f64,
    maps_loaded: bool,
    earth_map: Option<Arc<RgbaImage>>,
    moon_map: Option<Arc<RgbaImage>>,
    earth_disc: Option<DiscCache>,
    moon_disc: Option<DiscCache>,
    fixes: Vec<SatFix>,
    fixes_key: Option<PropKey>,
    inflight: Option<PropInflight>,
    moon_orbit: Vec<Vec3>,
    moon_orbit_day: Option<i64>,
    selected_orbit: Vec<Vec3>,
    selected_orbit_key: Option<(u64, i64)>,
    bulk_orbits: Vec<Vec<Vec3>>,
    bulk_key: Option<u64>,
}

impl EarthMoonPanel {
    pub fn new() -> Self {
        Self {
            store: SatStore::new(),
            mode: ViewMode::Active,
            constellation: Constellation::Starlink,
            preferred_count: COUNT_DEFAULT,
            show_orbits: false,
            show_labels: false,
            query: String::new(),
            selected: None,
            pending_center: None,
            force_analyst: false,
            yaw: 0.0,
            pitch: -FRAC_PI_2,
            zoom: 1.0,
            pan_x_km: 0.0,
            pan_y_km: 0.0,
            maps_loaded: false,
            earth_map: None,
            moon_map: None,
            earth_disc: None,
            moon_disc: None,
            fixes: Vec::new(),
            fixes_key: None,
            inflight: None,
            moon_orbit: Vec::new(),
            moon_orbit_day: None,
            selected_orbit: Vec::new(),
            selected_orbit_key: None,
            bulk_orbits: Vec::new(),
            bulk_key: None,
        }
    }
}

impl Panel for EarthMoonPanel {
    fn id(&self) -> &'static str {
        "earth-moon"
    }

    fn label(&self) -> &'static str {
        "Système Terre-Lune"
    }

    fn ui(&mut self, ui: &mut egui::Ui, observation: &mut Observation) {
        let full = ui.available_rect_before_wrap();
        if full.width() < 200.0 || full.height() < 280.0 {
            return;
        }
        ui.allocate_rect(full, egui::Sense::hover());
        let content = animation::content_rect(full);
        let when = observation.when.with_timezone(&Utc);
        let jd = ephemeris::julian_day_utc(when);

        self.store.ensure(GpGroup::Active, false);
        if self.force_analyst {
            let snap = self.store.snapshot();
            if !snap.loading_active {
                self.store.ensure(GpGroup::Analyst, true);
                self.force_analyst = false;
            }
        }
        if matches!(self.mode, ViewMode::Full) {
            self.store.ensure(GpGroup::Analyst, false);
        }

        paint_header(&ui.painter().clone(), full, observation, jd);
        let search_anchor = self.controls(ui, full);
        let snap = self.store.snapshot();
        self.search_popup(ui.ctx(), &snap, search_anchor);

        let room = map_room(content);
        if room.height() < 40.0 || room.width() < 40.0 {
            animation::bar_with_seconds(ui, observation, full);
            return;
        }
        let response = ui.interact(
            room,
            ui.scope_id().with("earth-moon-map"),
            egui::Sense::click_and_drag(),
        );
        magnify(ui, response.hovered(), &mut self.zoom);
        if response.hovered() && ui.input(|i| i.pointer.button_down(egui::PointerButton::Secondary))
        {
            let delta = ui.input(|i| i.pointer.delta());
            self.yaw += f64::from(delta.x) * 0.008;
            self.pitch = (self.pitch - f64::from(delta.y) * 0.008).clamp(-FRAC_PI_2, FRAC_PI_2);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.dragged_by(egui::PointerButton::Primary) {
            let side = f64::from(room.width().min(room.height()));
            let px_per_km = (side / FIELD_KM) * self.zoom;
            if px_per_km > 0.0 {
                let delta = response.drag_delta();
                self.pan_x_km -= f64::from(delta.x) / px_per_km;
                self.pan_y_km += f64::from(delta.y) / px_per_km;
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        let shown = shown_count(self.preferred_count, &snap, self.mode);
        let mut forced = Vec::with_capacity(2);
        if let Some(id) = self.selected {
            forced.push(id);
        }
        forced.push(sat_catalog::ISS_NORAD);
        let selection = sat_catalog::select_refs(
            &snap.active,
            &snap.analyst,
            self.mode,
            shown as usize,
            &forced,
        );
        self.sync_fixes(ui.ctx(), &snap, &selection.refs, jd, when);

        if let Some(id) = self.pending_center {
            if let Some(fix) = self.fixes.iter().find(|fix| fix.norad_id == id) {
                let cam = Camera::from_angles(self.yaw, self.pitch);
                let (x, y, _) = cam.project(fix.pos_km);
                self.pan_x_km = x;
                self.pan_y_km = y;
                self.pending_center = None;
            } else if !snap.loading_active && !snap.loading_analyst && self.inflight.is_none() {
                let present = selection.refs.iter().any(|refer| {
                    sat_catalog::record(&snap.active, &snap.analyst, *refer)
                        .is_some_and(|rec| rec.norad_id() == id)
                });
                if !present {
                    self.pending_center = None;
                }
            }
        }

        let day = jd.floor() as i64;
        if self.moon_orbit_day != Some(day) {
            self.moon_orbit = sat_propagate::moon_orbit_km(jd);
            self.moon_orbit_day = Some(day);
        }
        self.sync_orbits(&snap, &selection.refs, jd, when, day, shown);

        let cam = Camera::from_angles(self.yaw, self.pitch);
        let side = f64::from(room.width().min(room.height()));
        let px_per_km = (side / FIELD_KM) * self.zoom;
        let pan_x = self.pan_x_km;
        let pan_y = self.pan_y_km;
        let view = room.center();
        let to_screen = |x_cam: f64, y_cam: f64| -> egui::Pos2 {
            egui::pos2(
                view.x + ((x_cam - pan_x) * px_per_km) as f32,
                view.y - ((y_cam - pan_y) * px_per_km) as f32,
            )
        };

        let earth_km = bodies::Body::Earth.radii_km().0;
        let moon_radius_km = bodies::Body::Moon.radii_km().0;
        let moon_km = ephemeris::moon_geocentric_j2000(jd) * ephemeris::AU_KM;
        let earth_r_px = (earth_km * px_per_km) as f32;
        let moon_r_px = (moon_radius_km * px_per_km) as f32;

        let mut dots = Vec::with_capacity(self.fixes.len());
        let margin = room.expand(12.0);
        for fix in &self.fixes {
            let (x, y, z) = cam.project(fix.pos_km);
            let screen = to_screen(x, y);
            if !margin.contains(screen) {
                continue;
            }
            dots.push(Dot {
                norad: fix.norad_id,
                screen,
                z,
                color: dot_color(fix),
                px: fix.point_px,
            });
        }

        if response.clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = response.interact_pointer_pos() {
                self.selected = hit_dot(pos, &dots);
            }
        }
        let hover = response.hover_pos().and_then(|pos| hit_dot(pos, &dots));

        let painter = ui.painter().clone();
        let clip = painter.with_clip_rect(room);
        clip.rect_filled(room, 0.0, egui::Color32::BLACK);
        paint_polyline(
            &clip,
            &self.moon_orbit,
            &cam,
            &to_screen,
            earth_km,
            MOON_ORBIT,
            1.2,
            true,
        );
        if self.show_orbits && shown <= ORBIT_CAP {
            for pts in &self.bulk_orbits {
                paint_polyline(&clip, pts, &cam, &to_screen, earth_km, BULK_ORBIT, 1.0, true);
            }
        }
        if let Some(id) = self.selected {
            if self.selected_orbit_key.is_some_and(|(norad, _)| norad == id) {
                paint_polyline(
                    &clip,
                    &self.selected_orbit,
                    &cam,
                    &to_screen,
                    earth_km,
                    SELECT_ORBIT,
                    1.6,
                    true,
                );
            }
        }

        let moon_z = cam.project(moon_km).2;
        let (far, mid, near) = split_dots(&dots, moon_z);
        let show_names = self.show_labels && shown <= LABEL_CAP;
        let selected = self.selected;
        self.ensure_maps();
        let sun_km = ephemeris::ecliptic_to_equatorial(ephemeris::heliocentric_ecliptic(
            Body::Earth,
            jd,
        ) * -1.0)
            * ephemeris::AU_KM;
        let to_observer = (-cam.look).normalized();
        let to_sun_earth = sun_km.normalized();
        let to_sun_moon = (sun_km - moon_km).normalized();

        if moon_z >= 0.0 {
            paint_layer(&clip, &far, &self.fixes, selected, hover, show_names);
            self.paint_body(
                &clip,
                ui.ctx(),
                Body::Moon,
                jd,
                &cam,
                to_observer,
                to_sun_moon,
                to_screen(cam.project(moon_km).0, cam.project(moon_km).1),
                moon_r_px,
                "Lune",
            );
            paint_layer(&clip, &mid, &self.fixes, selected, hover, show_names);
            self.paint_body(
                &clip,
                ui.ctx(),
                Body::Earth,
                jd,
                &cam,
                to_observer,
                to_sun_earth,
                to_screen(0.0, 0.0),
                earth_r_px,
                "Terre",
            );
            paint_layer(&clip, &near, &self.fixes, selected, hover, show_names);
        } else {
            paint_layer(&clip, &far, &self.fixes, selected, hover, show_names);
            self.paint_body(
                &clip,
                ui.ctx(),
                Body::Earth,
                jd,
                &cam,
                to_observer,
                to_sun_earth,
                to_screen(0.0, 0.0),
                earth_r_px,
                "Terre",
            );
            paint_layer(&clip, &mid, &self.fixes, selected, hover, show_names);
            self.paint_body(
                &clip,
                ui.ctx(),
                Body::Moon,
                jd,
                &cam,
                to_observer,
                to_sun_moon,
                to_screen(cam.project(moon_km).0, cam.project(moon_km).1),
                moon_r_px,
                "Lune",
            );
            paint_layer(&clip, &near, &self.fixes, selected, hover, show_names);
        }

        if let Some(id) = hover.or(self.selected) {
            if let Some(fix) = self.fixes.iter().find(|fix| fix.norad_id == id) {
                paint_card(&clip, room, fix, when);
            }
        }
        paint_banner(&painter, full, &snap, self.mode);
        paint_scale(&clip, room, px_per_km);
        if snap.loading_active
            || snap.loading_analyst
            || self.inflight.is_some()
            || self.force_analyst
        {
            ui.ctx()
                .request_repaint_after(Duration::from_millis(120));
        }
        animation::bar_with_seconds(ui, observation, full);
    }
}

#[derive(Clone, PartialEq)]
struct PropKey {
    time_ms: i64,
    mode: ViewMode,
    count: u32,
    selected: Option<u64>,
    fingerprint: u64,
}

struct PropInflight {
    key: PropKey,
    done: Arc<Mutex<Option<Vec<SatFix>>>>,
}

struct DiscCache {
    look_q: [i16; 3],
    light_q: [i16; 3],
    minute: i64,
    side: u16,
    texture: egui::TextureHandle,
}

struct Dot {
    norad: u64,
    screen: egui::Pos2,
    z: f64,
    color: egui::Color32,
    px: f32,
}

#[derive(Clone, Copy)]
struct Camera {
    right: Vec3,
    up: Vec3,
    look: Vec3,
}

impl Camera {
    fn from_angles(yaw: f64, pitch: f64) -> Self {
        let c = yaw.cos();
        let s = yaw.sin();
        let angle = pitch + FRAC_PI_2;
        let cp = angle.cos();
        let sp = angle.sin();
        let right = Vec3::new(c, s, 0.0);
        let look = Vec3::new(-s * sp, c * sp, -cp);
        let up = Vec3::new(-s * cp, c * cp, sp);
        Self { right, up, look }
    }

    fn project(&self, p: Vec3) -> (f64, f64, f64) {
        (p.dot(self.right), p.dot(self.up), p.dot(self.look))
    }
}

impl EarthMoonPanel {
    fn controls(&mut self, ui: &mut egui::Ui, full: egui::Rect) -> Option<egui::Pos2> {
        let row1 = egui::Rect::from_min_size(
            egui::pos2(full.left() + 16.0, full.top() + 84.0),
            egui::vec2((full.width() - 250.0).max(200.0), 26.0),
        );
        let mut search_anchor = None;
        let mut refresh = false;
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(row1)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let mut kind = match self.mode {
                    ViewMode::Active => 0u8,
                    ViewMode::Constellation(_) => 1,
                    ViewMode::Full => 2,
                };
                egui::ComboBox::from_id_salt("earth-moon-mode")
                    .selected_text(match kind {
                        0 => "Actifs",
                        1 => "Constellation",
                        _ => "Catalogue",
                    })
                    .width(148.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut kind, 0, "Actifs");
                        ui.selectable_value(&mut kind, 1, "Constellation");
                        ui.selectable_value(&mut kind, 2, "Catalogue");
                    });
                self.mode = match kind {
                    0 => ViewMode::Active,
                    1 => ViewMode::Constellation(self.constellation),
                    _ => ViewMode::Full,
                };
                if kind == 1 {
                    let mut which = self.constellation;
                    egui::ComboBox::from_id_salt("earth-moon-constellation")
                        .selected_text(which.label())
                        .width(130.0)
                        .show_ui(ui, |ui| {
                            for item in Constellation::ALL {
                                ui.selectable_value(&mut which, item, item.label());
                            }
                        });
                    self.constellation = which;
                    self.mode = ViewMode::Constellation(which);
                }
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Nom ou NORAD")
                        .desired_width(210.0),
                );
                search_anchor = Some(search.rect.left_bottom());
                if ui.button("Actualiser").clicked() {
                    refresh = true;
                }
            },
        );
        if refresh {
            self.store.ensure(GpGroup::Active, true);
            self.force_analyst = matches!(self.mode, ViewMode::Full);
        }

        let reset = egui::Rect::from_min_size(
            egui::pos2(full.right() - 216.0, full.top() + 84.0),
            egui::vec2(200.0, 24.0),
        );
        if ui.put(reset, egui::Button::new(RESET_ZOOM)).clicked() {
            self.zoom = 1.0;
            self.pan_x_km = 0.0;
            self.pan_y_km = 0.0;
            self.yaw = 0.0;
            self.pitch = -FRAC_PI_2;
        }

        let snap = self.store.snapshot();
        let matched = sat_catalog::select_refs(&snap.active, &snap.analyst, self.mode, 1, &[]).matched;
        let row2 = egui::Rect::from_min_size(
            egui::pos2(full.left() + 16.0, full.top() + 116.0),
            egui::vec2(full.width() - 32.0, 28.0),
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(row2)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if matched > 1 {
                    let max_count = matched;
                    let min_count = COUNT_MIN.min(max_count);
                    let mut shown =
                        (self.preferred_count as usize).clamp(min_count, max_count) as u32;
                    if min_count < max_count {
                        let response = ui.add(
                            egui::Slider::new(&mut shown, min_count as u32..=max_count as u32)
                                .logarithmic(true)
                                .text("Nombre d'objets"),
                        );
                        if response.changed() {
                            self.preferred_count = shown;
                        }
                    } else {
                        ui.label(egui::RichText::new("Nombre d'objets").color(DIM));
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {}",
                            sat_catalog::format_count(shown as usize),
                            sat_catalog::format_count(matched)
                        ))
                        .color(LABEL),
                    );
                } else {
                    ui.label(egui::RichText::new("Nombre d'objets").color(DIM));
                }
                let limit_now = if matched == 0 {
                    self.preferred_count
                } else {
                    let max_count = matched;
                    let min_count = COUNT_MIN.min(max_count);
                    (self.preferred_count as usize).clamp(min_count, max_count) as u32
                };
                let orbits_ok = limit_now <= ORBIT_CAP;
                ui.add_enabled_ui(orbits_ok, |ui| {
                    ui.checkbox(&mut self.show_orbits, "Orbites");
                });
                if !orbits_ok {
                    ui.label(egui::RichText::new("nuage : 250 max").size(12.0).color(DIM));
                }
                let labels_ok = limit_now <= LABEL_CAP;
                ui.add_enabled_ui(labels_ok, |ui| {
                    ui.checkbox(&mut self.show_labels, "Étiquettes");
                });
                if let Some(at) = snap.active_at {
                    let mut cache = format!("cache {}", sat_catalog::format_cache_age(at));
                    if matches!(self.mode, ViewMode::Full) {
                        if let Some(debris_at) = snap.analyst_at {
                            cache.push_str(&format!(
                                " · débris {}",
                                sat_catalog::format_cache_age(debris_at)
                            ));
                        }
                    }
                    ui.label(egui::RichText::new(cache).color(DIM));
                }
                if snap.active_stale_epoch || (matches!(self.mode, ViewMode::Full) && snap.analyst_stale_epoch)
                {
                    ui.label(
                        egui::RichText::new("époque > 7 jours")
                            .color(WARN)
                            .size(12.0),
                    );
                }
            },
        );
        search_anchor
    }

    fn search_popup(&mut self, ctx: &egui::Context, snap: &Snapshot, anchor: Option<egui::Pos2>) {
        let Some(anchor) = anchor else {
            return;
        };
        if self.query.trim().is_empty() {
            return;
        }
        let hits = search_hits(&snap.active, &snap.analyst, self.mode, &self.query);
        if hits.is_empty() {
            return;
        }
        let mut picked = None;
        egui::Area::new(egui::Id::unique("earth-moon-search"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor + egui::vec2(0.0, 4.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(10, 14, 24))
                    .stroke(egui::Stroke::new(1.0, SKY_GREEN))
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.set_min_width(240.0);
                        for (id, label) in &hits {
                            if ui.button(label).clicked() {
                                picked = Some(*id);
                            }
                        }
                    });
            });
        if let Some(id) = picked {
            self.selected = Some(id);
            self.pending_center = Some(id);
            self.query.clear();
        }
    }

    fn sync_fixes(
        &mut self,
        ctx: &egui::Context,
        snap: &Snapshot,
        refs: &[sat_catalog::SatRef],
        jd: f64,
        when: chrono::DateTime<Utc>,
    ) {
        let key = PropKey {
            time_ms: when.timestamp_millis(),
            mode: self.mode,
            count: self.preferred_count,
            selected: self.selected,
            fingerprint: fingerprint(snap, refs),
        };
        if self.fixes_key.as_ref() == Some(&key) {
            return;
        }
        if refs.is_empty() {
            self.fixes.clear();
            self.fixes_key = Some(key);
            self.inflight = None;
            return;
        }
        if refs.len() <= PROP_SYNC_MAX {
            self.fixes = sat_propagate::propagate_refs(&snap.active, &snap.analyst, refs, jd, when);
            self.fixes_key = Some(key);
            self.inflight = None;
            return;
        }
        if let Some(job) = &self.inflight {
            if job.key == key {
                if let Some(fixes) = job.done.lock().ok().and_then(|mut guard| guard.take()) {
                    self.fixes = fixes;
                    self.fixes_key = Some(key);
                    self.inflight = None;
                }
                return;
            }
        }
        let done = Arc::new(Mutex::new(None));
        let done_thread = Arc::clone(&done);
        let active = Arc::clone(&snap.active);
        let analyst = Arc::clone(&snap.analyst);
        let refs = refs.to_vec();
        std::thread::spawn(move || {
            let fixes = sat_propagate::propagate_refs(&active, &analyst, &refs, jd, when);
            if let Ok(mut guard) = done_thread.lock() {
                *guard = Some(fixes);
            }
        });
        self.inflight = Some(PropInflight { key, done });
        ctx.request_repaint_after(Duration::from_millis(40));
    }

    fn sync_orbits(
        &mut self,
        snap: &Snapshot,
        refs: &[sat_catalog::SatRef],
        jd: f64,
        when: chrono::DateTime<Utc>,
        day: i64,
        shown: u32,
    ) {
        let minute = (jd * 1_440.0).round() as i64;
        if let Some(id) = self.selected {
            let key = (id, minute);
            if self.selected_orbit_key != Some(key) {
                self.selected_orbit = find_record(snap, id)
                    .map(|rec| sat_propagate::sample_rev(rec, jd, when))
                    .unwrap_or_default();
                self.selected_orbit_key = Some(key);
            }
        } else {
            self.selected_orbit.clear();
            self.selected_orbit_key = None;
        }
        if !(self.show_orbits && shown <= ORBIT_CAP) {
            return;
        }
        let key = fingerprint(snap, refs) ^ (day as u64).wrapping_mul(0x9E37);
        if self.bulk_key == Some(key) {
            return;
        }
        self.bulk_orbits = refs
            .iter()
            .filter_map(|refer| sat_catalog::record(&snap.active, &snap.analyst, *refer))
            .map(|rec| sat_propagate::sample_rev(rec, jd, when))
            .collect();
        self.bulk_key = Some(key);
    }

    fn ensure_maps(&mut self) {
        if self.maps_loaded {
            return;
        }
        self.maps_loaded = true;
        self.earth_map = bodies::load_texture(Body::Earth).map(Arc::new);
        self.moon_map = bodies::load_texture(Body::Moon).map(Arc::new);
    }

    fn paint_body(
        &mut self,
        painter: &egui::Painter,
        ctx: &egui::Context,
        body: Body,
        jd: f64,
        cam: &Camera,
        to_observer: Vec3,
        to_sun: Vec3,
        screen: egui::Pos2,
        radius_px: f32,
        name: &str,
    ) {
        let radius_px = radius_px.max(1.5);
        let diam = radius_px * 2.0;
        let tex = self.disc_texture(ctx, body, jd, cam, to_observer, to_sun, diam);
        let rect = egui::Rect::from_center_size(screen, egui::vec2(diam, diam));
        painter.image(
            tex.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 1.0), egui::pos2(1.0, 0.0)),
            egui::Color32::WHITE,
        );
        if radius_px > 5.0 {
            painter.text(
                screen + egui::vec2(radius_px + 4.0, -radius_px * 0.15),
                egui::Align2::LEFT_CENTER,
                name,
                egui::FontId::proportional(13.0),
                LABEL,
            );
        }
    }

    fn disc_texture(
        &mut self,
        ctx: &egui::Context,
        body: Body,
        jd: f64,
        cam: &Camera,
        to_observer: Vec3,
        to_sun: Vec3,
        diam_px: f32,
    ) -> egui::TextureHandle {
        let light = light_cam(to_sun, cam);
        let look_q = quantize_dir(cam.look);
        let light_q = quantize_dir(light);
        let minute = (jd * 1_440.0).round() as i64;
        let side = quantize_side(diam_px);
        let map = match body {
            Body::Moon => self.moon_map.clone(),
            _ => self.earth_map.clone(),
        };
        let cache = match body {
            Body::Moon => &mut self.moon_disc,
            _ => &mut self.earth_disc,
        };
        let fresh = cache.as_ref().is_some_and(|disc| {
            disc.look_q == look_q
                && disc.light_q == light_q
                && disc.minute == minute
                && disc.side == side
        });
        if !fresh {
            let orientation = ephemeris::globe_orientation(body, jd, to_observer, to_sun);
            let image = render_globe(body, cam, &orientation, map.as_deref(), light, side as usize);
            let name = format!("earth-moon-{}", body.file_stem());
            if let Some(disc) = cache.as_mut() {
                disc.texture.set(image, egui::TextureOptions::LINEAR);
                disc.look_q = look_q;
                disc.light_q = light_q;
                disc.minute = minute;
                disc.side = side;
            } else {
                let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
                *cache = Some(DiscCache {
                    look_q,
                    light_q,
                    minute,
                    side,
                    texture,
                });
            }
        }
        cache.as_ref().expect("disque").texture.clone()
    }
}

fn shown_count(preferred: u32, snap: &Snapshot, mode: ViewMode) -> u32 {
    let matched = sat_catalog::select_refs(&snap.active, &snap.analyst, mode, 1, &[]).matched;
    if matched == 0 {
        return preferred;
    }
    let max_count = matched;
    let min_count = COUNT_MIN.min(max_count);
    (preferred as usize).clamp(min_count, max_count) as u32
}

fn fingerprint(snap: &Snapshot, refs: &[sat_catalog::SatRef]) -> u64 {
    let mut hash = refs.len() as u64;
    hash ^= (Arc::as_ptr(&snap.active) as u64).wrapping_mul(0x9E37);
    hash ^= (Arc::as_ptr(&snap.analyst) as u64).wrapping_mul(0x85EB);
    for (i, refer) in refs.iter().enumerate().step_by(17) {
        let id = sat_catalog::record(&snap.active, &snap.analyst, *refer)
            .map(|rec| rec.norad_id())
            .unwrap_or(0);
        hash = hash
            .wrapping_mul(0x9E3779B97F4A7C15)
            .wrapping_add(id)
            ^ (i as u64);
    }
    hash
}

fn find_record<'a>(snap: &'a Snapshot, norad: u64) -> Option<&'a sat_catalog::SatRecord> {
    snap.active
        .iter()
        .chain(snap.analyst.iter())
        .find(|rec| rec.norad_id() == norad)
}

fn search_hits(
    active: &[sat_catalog::SatRecord],
    analyst: &[sat_catalog::SatRecord],
    mode: ViewMode,
    query: &str,
) -> Vec<(u64, String)> {
    let needle = query.trim().to_ascii_uppercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut push = |rec: &sat_catalog::SatRecord| {
        if out.len() >= 12 || !sat_catalog::accepts(rec, mode) {
            return;
        }
        if out.iter().any(|(id, _)| *id == rec.norad_id()) {
            return;
        }
        let name = rec.name().to_ascii_uppercase();
        let id = rec.norad_id().to_string();
        if name.contains(&needle) || id.starts_with(&needle) {
            out.push((
                rec.norad_id(),
                format!("{} · {}", rec.name(), sat_catalog::format_count(rec.norad_id() as usize)),
            ));
        }
    };
    for rec in active {
        push(rec);
    }
    if matches!(mode, ViewMode::Full) {
        for rec in analyst {
            push(rec);
        }
    }
    out
}

fn map_room(content: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(content.left() + 12.0, content.top() + HEADER_H),
        egui::pos2(content.right() - 12.0, content.bottom() - 8.0),
    )
}

fn paint_header(painter: &egui::Painter, full: egui::Rect, observation: &Observation, jd: f64) {
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 8.0),
        egui::Align2::LEFT_TOP,
        "Système Terre-Lune",
        egui::FontId::proportional(22.0),
        SKY_GREEN,
    );
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 36.0),
        egui::Align2::LEFT_TOP,
        format!(
            "{}  ·  heure locale  ·  {}",
            state::format_local(observation.when),
            format_gmst(jd)
        ),
        egui::FontId::proportional(16.0),
        LABEL,
    );
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 60.0),
        egui::Align2::LEFT_TOP,
        "Molette = zoom · Droit = rotation · Gauche = pan · Clic = nom, type, NORAD.",
        egui::FontId::proportional(14.0),
        DIM,
    );
}

fn format_gmst(jd: f64) -> String {
    let hours = sat_propagate::gmst_rad(jd).to_degrees() / 15.0;
    let hours = hours.rem_euclid(24.0);
    let h = hours.floor() as u32;
    let m = ((hours - f64::from(h)) * 60.0).floor() as u32;
    format!("TS {h} h {m:02}")
}

fn magnify(ui: &egui::Ui, hovered: bool, zoom: &mut f64) {
    if !hovered {
        return;
    }
    let wheel = ui.input(|i| i.zoom_delta());
    if (wheel - 1.0).abs() > 0.001 {
        *zoom = (*zoom * f64::from(wheel)).clamp(ZOOM_MIN, ZOOM_MAX);
    }
    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
    if scroll.abs() > 0.0 {
        let factor = (1.0 + f64::from(scroll) * 0.001_2).clamp(0.75, 1.3);
        *zoom = (*zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
    }
}

fn dot_color(fix: &SatFix) -> egui::Color32 {
    let (r, g, b) = match fix.band {
        OrbitBand::Leo => (232, 238, 246),
        OrbitBand::Meo => (255, 210, 64),
        OrbitBand::Geo => (255, 64, 48),
        OrbitBand::Heo => (255, 148, 40),
    };
    if fix.debris {
        egui::Color32::from_rgb(
            (f32::from(r) * 0.62) as u8,
            (f32::from(g) * 0.62) as u8,
            (f32::from(b) * 0.62) as u8,
        )
    } else {
        egui::Color32::from_rgb(r, g, b)
    }
}

fn split_dots<'a>(dots: &'a [Dot], moon_z: f64) -> (Vec<&'a Dot>, Vec<&'a Dot>, Vec<&'a Dot>) {
    let mut far = Vec::new();
    let mut mid = Vec::new();
    let mut near = Vec::new();
    for dot in dots {
        if moon_z >= 0.0 {
            if dot.z > moon_z {
                far.push(dot);
            } else if dot.z > 0.0 {
                mid.push(dot);
            } else {
                near.push(dot);
            }
        } else if dot.z > 0.0 {
            far.push(dot);
        } else if dot.z > moon_z {
            mid.push(dot);
        } else {
            near.push(dot);
        }
    }
    (far, mid, near)
}

fn paint_layer(
    painter: &egui::Painter,
    layer: &[&Dot],
    fixes: &[SatFix],
    selected: Option<u64>,
    hover: Option<u64>,
    show_names: bool,
) {
    paint_dots(painter, layer);
    for dot in layer {
        if selected == Some(dot.norad) {
            painter.circle_stroke(
                dot.screen,
                dot.px + 3.5,
                egui::Stroke::new(1.4, egui::Color32::WHITE),
            );
        }
        let named = show_names || selected == Some(dot.norad) || hover == Some(dot.norad);
        if !named {
            continue;
        }
        if let Some(fix) = fixes.iter().find(|fix| fix.norad_id == dot.norad) {
            painter.text(
                dot.screen + egui::vec2(dot.px + 4.0, -4.0),
                egui::Align2::LEFT_CENTER,
                &fix.name,
                egui::FontId::proportional(11.0),
                LABEL,
            );
        }
    }
}

fn paint_dots(painter: &egui::Painter, dots: &[&Dot]) {
    if dots.is_empty() {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(dots.len() * 4);
    for dot in dots {
        let r = dot.px.max(0.8);
        let i = mesh.vertices.len() as u32;
        for pos in [
            dot.screen + egui::vec2(-r, -r),
            dot.screen + egui::vec2(r, -r),
            dot.screen + egui::vec2(r, r),
            dot.screen + egui::vec2(-r, r),
        ] {
            mesh.vertices
                .push(egui::epaint::Vertex::untextured(pos, dot.color));
        }
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    }
    painter.add(mesh);
}

fn hit_dot(pos: egui::Pos2, dots: &[Dot]) -> Option<u64> {
    let mut best: Option<(f32, u64)> = None;
    for dot in dots {
        let dist = pos.distance(dot.screen);
        let limit = (dot.px + 6.0).max(8.0);
        if dist <= limit && best.is_none_or(|(best_dist, _)| dist < best_dist) {
            best = Some((dist, dot.norad));
        }
    }
    best.map(|(_, id)| id)
}

fn paint_polyline(
    painter: &egui::Painter,
    pts: &[Vec3],
    cam: &Camera,
    to_screen: &impl Fn(f64, f64) -> egui::Pos2,
    earth_km: f64,
    color: egui::Color32,
    width: f32,
    close: bool,
) {
    if pts.len() < 2 {
        return;
    }
    let stroke = egui::Stroke::new(width, color);
    let hidden = |p: Vec3| {
        let (x, y, z) = cam.project(p);
        z > 0.0 && (x * x + y * y).sqrt() < earth_km
    };
    let draw = |a: Vec3, b: Vec3| {
        if hidden(a) || hidden(b) {
            return;
        }
        let (ax, ay, _) = cam.project(a);
        let (bx, by, _) = cam.project(b);
        painter.line_segment([to_screen(ax, ay), to_screen(bx, by)], stroke);
    };
    for pair in pts.windows(2) {
        draw(pair[0], pair[1]);
    }
    if close {
        let gap = (pts[0] - *pts.last().unwrap()).length();
        if gap < pts[0].length().max(1.0) * 0.2 {
            draw(*pts.last().unwrap(), pts[0]);
        }
    }
}

fn paint_card(painter: &egui::Painter, room: egui::Rect, fix: &SatFix, when: chrono::DateTime<Utc>) {
    let age = sat_propagate::epoch_age_days(fix.epoch, when);
    let lines = [
        fix.name.clone(),
        format!("{} · NORAD {}", fix.kind, fix.norad_id),
        format!(
            "altitude {:.0} km · i {:.1}°",
            fix.alt_km, fix.inclination_deg
        ),
        format!(
            "époque {:04}-{:02}-{:02} · âge {:.1} j",
            fix.epoch.year(),
            fix.epoch.month(),
            fix.epoch.day(),
            age
        ),
    ];
    let width = 280.0;
    let height = 18.0 * lines.len() as f32 + 14.0;
    let rect = egui::Rect::from_min_size(
        egui::pos2(room.right() - width - 12.0, room.bottom() - height - 28.0),
        egui::vec2(width, height),
    );
    painter.rect_filled(rect, 6.0, egui::Color32::from_rgba_unmultiplied(8, 12, 22, 210));
    painter.rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(1.0, egui::Color32::from_rgb(40, 120, 70)),
        egui::StrokeKind::Inside,
    );
    for (i, line) in lines.iter().enumerate() {
        painter.text(
            rect.left_top() + egui::vec2(10.0, 8.0 + 18.0 * i as f32),
            egui::Align2::LEFT_TOP,
            line,
            egui::FontId::proportional(13.0),
            if i == 0 { LABEL } else { DIM },
        );
    }
}

fn paint_banner(painter: &egui::Painter, full: egui::Rect, snap: &Snapshot, mode: ViewMode) {
    let text = if snap.active.is_empty() && snap.loading_active {
        Some("Téléchargement des éléments orbitaux...".to_owned())
    } else if snap.active.is_empty() {
        snap.active_error.as_ref().map(|err| {
            format!(
                "Éléments orbitaux indisponibles : {}",
                short_err(err)
            )
        })
    } else if matches!(mode, ViewMode::Full) && snap.analyst.is_empty() && snap.loading_analyst {
        Some("Téléchargement des débris...".to_owned())
    } else if matches!(mode, ViewMode::Full) && snap.analyst.is_empty() {
        snap.analyst_error
            .as_ref()
            .map(|err| format!("Débris indisponibles : {}", short_err(err)))
    } else {
        None
    };
    let Some(text) = text else {
        return;
    };
    let width = (text.chars().count() as f32 * 8.2).clamp(280.0, 640.0);
    let rect = egui::Rect::from_center_size(
        egui::pos2(full.center().x, full.top() + HEADER_H + 28.0),
        egui::vec2(width, 28.0),
    );
    painter.rect_filled(rect, 6.0, BANNER);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(14.0),
        BANNER_TEXT,
    );
}

fn short_err(err: &str) -> String {
    let cut: String = err.chars().take(48).collect();
    if err.chars().count() > 48 {
        format!("{cut}…")
    } else {
        cut
    }
}

fn paint_scale(painter: &egui::Painter, room: egui::Rect, px_per_km: f64) {
    if px_per_km <= 0.0 {
        return;
    }
    let candidates = [
        200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0, 20_000.0, 50_000.0, 100_000.0,
        200_000.0, 500_000.0,
    ];
    let mut best = 1_000.0;
    let mut best_err = f64::MAX;
    for &km in &candidates {
        let err = (km * px_per_km - 110.0).abs();
        if err < best_err {
            best_err = err;
            best = km;
        }
    }
    let len = (best * px_per_km) as f32;
    let y = room.bottom() - 16.0;
    let x0 = room.left() + 16.0;
    let stroke = egui::Stroke::new(1.5, DIM);
    painter.line_segment([egui::pos2(x0, y), egui::pos2(x0 + len, y)], stroke);
    painter.line_segment(
        [egui::pos2(x0, y - 4.0), egui::pos2(x0, y + 4.0)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(x0 + len, y - 4.0), egui::pos2(x0 + len, y + 4.0)],
        stroke,
    );
    painter.text(
        egui::pos2(x0 + len + 8.0, y),
        egui::Align2::LEFT_CENTER,
        format!("{} km", sat_catalog::format_count(best as usize)),
        egui::FontId::proportional(12.0),
        DIM,
    );
}

fn light_cam(to_sun: Vec3, cam: &Camera) -> Vec3 {
    Vec3::new(
        to_sun.dot(cam.right),
        -to_sun.dot(cam.up),
        -to_sun.dot(cam.look),
    )
    .normalized()
}

fn quantize_dir(v: Vec3) -> [i16; 3] {
    [
        (v.x * 32.0).round() as i16,
        (v.y * 32.0).round() as i16,
        (v.z * 32.0).round() as i16,
    ]
}

fn quantize_side(display_diam_px: f32) -> u16 {
    let needed = display_diam_px.ceil().max(48.0) as u16;
    const STEPS: [u16; 9] = [48, 64, 96, 128, 192, 256, 384, 512, 768];
    for step in STEPS {
        if step >= needed {
            return step;
        }
    }
    768
}

fn render_globe(
    body: Body,
    cam: &Camera,
    orientation: &Orientation,
    map: Option<&RgbaImage>,
    light: Vec3,
    side: usize,
) -> egui::ColorImage {
    let side = side.clamp(32, 768);
    let mut rgba = vec![0u8; side * side * 4];
    let r_px = side as f32 * 0.5 - 0.5;
    let albedo = body.albedo();
    let lon_off = body.texture_lon_offset();
    let lx = light.x as f32;
    let ly = light.y as f32;
    let lz = light.z as f32;
    let toward = Vec3::new(-cam.look.x, -cam.look.y, -cam.look.z);
    rgba.par_chunks_mut(side * 4).enumerate().for_each(|(y, row)| {
        for x in 0..side {
            let dx = x as f32 - r_px;
            let dy = y as f32 - r_px;
            let sx = dx / r_px;
            let sy = -dy / r_px;
            let s2 = sx * sx + sy * sy;
            if s2 > 1.0 {
                continue;
            }
            let sz = (1.0 - s2).sqrt();
            let ndotl = (sx * lx + sy * ly + sz * lz).clamp(-1.0, 1.0);
            let lit = 0.08 + 0.92 * ndotl.max(0.0);
            let n_eq = cam.right * f64::from(sx) + cam.up * f64::from(-sy) + toward * f64::from(sz);
            let [ar, ag, ab] = match map {
                Some(tex) => sample_equatorial(tex, orientation, n_eq, lon_off),
                None => [
                    f32::from(albedo[0]) / 255.0,
                    f32::from(albedo[1]) / 255.0,
                    f32::from(albedo[2]) / 255.0,
                ],
            };
            let edge = sz.clamp(0.0, 1.0);
            let t = (edge / 0.18).clamp(0.0, 1.0);
            let alpha = t * t * (3.0 - 2.0 * t);
            let i = x * 4;
            row[i] = (ar * lit * 255.0).round().clamp(0.0, 255.0) as u8;
            row[i + 1] = (ag * lit * 255.0).round().clamp(0.0, 255.0) as u8;
            row[i + 2] = (ab * lit * 255.0).round().clamp(0.0, 255.0) as u8;
            row[i + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    });
    egui::ColorImage::from_rgba_unmultiplied([side, side], &rgba)
}

fn sample_equatorial(
    tex: &RgbaImage,
    orientation: &Orientation,
    n_eq: Vec3,
    lon_offset_turns: f64,
) -> [f32; 3] {
    let n = n_eq.normalized();
    let bx = n.dot(orientation.x_axis);
    let by = n.dot(orientation.y_axis);
    let bz = n.dot(orientation.z_axis);
    let lon = by.atan2(bx);
    let lat = bz.atan2(bx.hypot(by));
    let u = (lon / std::f64::consts::TAU + lon_offset_turns).rem_euclid(1.0);
    let v = (std::f64::consts::FRAC_PI_2 - lat) / std::f64::consts::PI;
    let [r, g, b] = bilinear_rgb(tex, u, v);
    [r / 255.0, g / 255.0, b / 255.0]
}

fn bilinear_rgb(tex: &RgbaImage, u: f64, v: f64) -> [f32; 3] {
    let w = tex.width() as f64;
    let h = tex.height() as f64;
    if w < 1.0 || h < 1.0 {
        return [0.0, 0.0, 0.0];
    }
    let x = u.rem_euclid(1.0) * w - 0.5;
    let y = v.clamp(0.0, 1.0) * h - 0.5;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let tx = (x - f64::from(x0)).clamp(0.0, 1.0) as f32;
    let ty = (y - f64::from(y0)).clamp(0.0, 1.0) as f32;
    let c00 = texel_rgb(tex, x0, y0);
    let c10 = texel_rgb(tex, x0 + 1, y0);
    let c01 = texel_rgb(tex, x0, y0 + 1);
    let c11 = texel_rgb(tex, x0 + 1, y0 + 1);
    let top = [
        c00[0] + (c10[0] - c00[0]) * tx,
        c00[1] + (c10[1] - c00[1]) * tx,
        c00[2] + (c10[2] - c00[2]) * tx,
    ];
    let bot = [
        c01[0] + (c11[0] - c01[0]) * tx,
        c01[1] + (c11[1] - c01[1]) * tx,
        c01[2] + (c11[2] - c01[2]) * tx,
    ];
    [
        top[0] + (bot[0] - top[0]) * ty,
        top[1] + (bot[1] - top[1]) * ty,
        top[2] + (bot[2] - top[2]) * ty,
    ]
}

fn texel_rgb(tex: &RgbaImage, x: i32, y: i32) -> [f32; 3] {
    let w = tex.width() as i32;
    let h = tex.height() as i32;
    if w <= 0 || h <= 0 {
        return [0.0, 0.0, 0.0];
    }
    let xx = x.rem_euclid(w) as u32;
    let yy = y.clamp(0, h - 1) as u32;
    let p = tex.get_pixel(xx, yy).0;
    [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]
}
