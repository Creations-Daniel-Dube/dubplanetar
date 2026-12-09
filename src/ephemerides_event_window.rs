// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-09        *
// ***************************************************
//! Popup d'un événement d'éphémérides : rendu + animation Heures/Minutes.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use image::RgbaImage;

use crate::animation;
use crate::bodies::{self, Body, HeightMap};
use crate::comet_catalog::CometElements;
use crate::comet_view_window::CometViewWindow;
use crate::ephemerides_gen::{
    self, BrightCometEvent, ConjunctionEvent, JupiterShadowEvent, LunarEclipseEvent,
    OccultationEvent, SolarEclipseEvent,
};
use crate::ephemeris;
use crate::geolocation::ObserverSite;
use crate::raster_pump::{self, DiskJob, RasterPump};
use crate::satellite_window::SatelliteWindow;
use crate::state::{self, Observation, Playback, StepUnit, Viewpoint};
use crate::vision;

const LABEL: egui::Color32 = egui::Color32::from_rgb(235, 235, 240);
const DIM: egui::Color32 = egui::Color32::from_rgb(180, 190, 205);
const SUN: egui::Color32 = egui::Color32::from_rgb(255, 220, 80);
const PENUMBRA_EDGE: egui::Color32 = egui::Color32::from_rgb(120, 130, 180);
const UMBRA_EDGE: egui::Color32 = egui::Color32::from_rgb(200, 80, 40);
const MOON_ID: u64 = 7;

#[derive(Clone, Debug)]
pub enum SelectedEvent {
    Lunar(LunarEclipseEvent),
    Solar(SolarEclipseEvent),
    Jupiter(JupiterShadowEvent),
    Comet(BrightCometEvent),
    Conjunction(ConjunctionEvent),
    Occultation(OccultationEvent),
}

struct LunarMoonRaster {
    pump: RasterPump,
    token: u64,
    pending: Option<LunarKey>,
    cache: Option<LunarCached>,
    map: Option<Arc<RgbaImage>>,
    map_stamp: Option<(u64, u64)>,
    bump: Option<Arc<HeightMap>>,
    bump_stamp: Option<(u64, u64)>,
    bump_loaded: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct LunarKey {
    minute: i64,
    radius_px: i32,
    stamp: Option<(u64, u64)>,
    bump: Option<(u64, u64)>,
    north_down: bool,
}

struct LunarCached {
    key: LunarKey,
    texture: egui::TextureHandle,
}

impl LunarMoonRaster {
    fn new() -> Self {
        Self {
            pump: RasterPump::new(),
            token: 0,
            pending: None,
            cache: None,
            map: None,
            map_stamp: None,
            bump: None,
            bump_stamp: None,
            bump_loaded: false,
        }
    }

    fn clear(&mut self) {
        self.pending = None;
        self.cache = None;
        self.token = self.pump.bump_token();
    }

    /// Dessine la Lune texturée centrée ; `true` si un raster est encore en cours.
    fn paint_centered(
        &mut self,
        ui: &mut egui::Ui,
        observation: &mut Observation,
        moon_c: egui::Pos2,
        moon_r_pts: f32,
    ) -> bool {
        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&Utc));
        let app = ephemeris::appearance(Body::Moon, jd);
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let radius_px = (f64::from(moon_r_pts) * ppp).round().clamp(24.0, 480.0) as i32;
        let minute = (jd * 1440.0).round() as i64;
        let north_down = observation.north_down;
        let busy = self.sync(ui.ctx(), &app, minute, radius_px, north_down);
        if busy {
            observation.waiting_for_image = true;
            ui.ctx().request_repaint_after(Duration::from_millis(40));
            raster_pump::paint_busy(ui.painter(), egui::Rect::from_center_size(
                moon_c,
                egui::vec2(moon_r_pts * 2.0, moon_r_pts * 2.0),
            ));
        }
        if let Some(cached) = &self.cache {
            let [w, h] = cached.texture.size();
            let display = egui::vec2(w as f32 / ppp as f32, h as f32 / ppp as f32);
            let rect = egui::Rect::from_center_size(moon_c, display);
            ui.painter().image(
                cached.texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        busy
    }

    fn sync(
        &mut self,
        ctx: &egui::Context,
        app: &ephemeris::Appearance,
        minute: i64,
        radius_px: i32,
        north_down: bool,
    ) -> bool {
        for done in self.pump.poll() {
            if done.token != self.token {
                continue;
            }
            let Some(pending) = self.pending.clone() else {
                continue;
            };
            if done.id != MOON_ID {
                continue;
            }
            if let Some(loaded) = done.loaded_texture {
                self.map = Some(loaded);
                self.map_stamp = pending.stamp;
            }
            if let Some(loaded) = done.loaded_bump {
                self.bump = Some(loaded);
                self.bump_stamp = pending.bump;
                self.bump_loaded = true;
            }
            let color = vision::present_disk(
                &done.image,
                north_down,
                None,
                vision::cast_of(Body::Moon),
                vision::Glare::None,
            );
            if let Some(cached) = &mut self.cache {
                cached.texture.set(color, egui::TextureOptions::LINEAR);
                cached.key = pending;
            } else {
                let texture =
                    ctx.load_texture("eph-lunar-moon", color, egui::TextureOptions::LINEAR);
                self.cache = Some(LunarCached {
                    key: pending,
                    texture,
                });
            }
            self.pending = None;
        }

        let stamp = bodies::texture_stamp(Body::Moon);
        let bump_stamp = bodies::bump_stamp(Body::Moon);
        let key = LunarKey {
            minute,
            radius_px,
            stamp,
            bump: bump_stamp,
            north_down,
        };

        if let Some(cached) = &self.cache {
            if cached.key == key {
                return false;
            }
            // Même carte / minute : seul north_down a changé → retourner rapidement.
            if cached.key.minute == key.minute
                && cached.key.radius_px == key.radius_px
                && cached.key.stamp == key.stamp
                && cached.key.bump == key.bump
                && cached.key.north_down != north_down
            {
                // Forcer un nouveau job pour flip nord (present_disk).
            }
        }

        if self.pending.as_ref() == Some(&key) {
            return true;
        }

        let map_ready = self.map.is_some() && self.map_stamp == stamp;
        let texture = if map_ready {
            self.map.clone()
        } else {
            None
        };
        let texture_path = if map_ready {
            None
        } else {
            bodies::texture_file(Body::Moon)
        };

        let bump_ready = self.bump_loaded && self.bump_stamp == bump_stamp;
        let bump = if bump_ready {
            self.bump.clone()
        } else {
            None
        };
        let bump_path = if bump_ready {
            None
        } else {
            bodies::bump_file(Body::Moon)
        };

        self.token = self.pump.bump_token();
        self.pump.submit(DiskJob {
            token: self.token,
            id: MOON_ID,
            orientation: app.orientation,
            flattening: app.flattening,
            albedo: Body::Moon.albedo(),
            texture,
            texture_path,
            lon_offset_turns: Body::Moon.texture_lon_offset(),
            bump,
            bump_path,
            rings: Body::Moon.ring_zones(),
            draw_axis: false,
            radius_px: f64::from(radius_px),
            max_side: 1000,
        });
        self.pending = Some(key);
        true
    }
}

pub struct EphemeridesEventWindow {
    event: Option<SelectedEvent>,
    lunar_moon: LunarMoonRaster,
    /// Zoom de la vue éclipse lunaire (molette). 1 = cadrage d'ouverture.
    lunar_zoom: f64,
    /// Zoom de la vue éclipse solaire.
    solar_zoom: f64,
    /// Repositionner les fenêtres SIM au prochain dessin (à l'ouverture).
    place_windows: bool,
    sat_view: SatelliteWindow,
    comet_view: CometViewWindow,
    jupiter_body: Option<Body>,
    comet_sel: Option<CometElements>,
    close_request: bool,
    saved_unit: Option<(StepUnit, i32)>,
}

impl EphemeridesEventWindow {
    pub fn new() -> Self {
        Self {
            event: None,
            lunar_moon: LunarMoonRaster::new(),
            lunar_zoom: 1.0,
            solar_zoom: 1.0,
            place_windows: false,
            sat_view: SatelliteWindow::new(),
            comet_view: CometViewWindow::new(),
            jupiter_body: None,
            comet_sel: None,
            close_request: false,
            saved_unit: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.event.is_some()
    }

    pub fn open(&mut self, observation: &mut Observation, event: SelectedEvent) {
        observation.playback = Playback::Stopped;
        observation.next_step = None;
        if self.saved_unit.is_none() {
            self.saved_unit = Some((observation.step_unit, observation.step_amount));
        }
        observation.viewpoint = Viewpoint::Earth;

        self.jupiter_body = None;
        self.comet_sel = None;
        self.close_request = false;
        self.lunar_moon.clear();
        self.lunar_zoom = 1.0;
        self.solar_zoom = 1.0;
        self.place_windows = true;

        match &event {
            SelectedEvent::Lunar(ev) => {
                observation.step_unit = StepUnit::Minutes;
                observation.step_amount = 1;
                observation.when = state::truncate_minute(ev.max_local);
            }
            SelectedEvent::Solar(ev) => {
                // Totality ~2–3 min : pas en secondes pour ne pas la sauter.
                observation.step_unit = StepUnit::Seconds;
                observation.step_amount = 10;
                observation.when = state::truncate_second(ev.max_local);
            }
            SelectedEvent::Jupiter(ev) => {
                observation.step_unit = StepUnit::Minutes;
                observation.step_amount = 1;
                observation.when = state::truncate_minute(ev.start_local);
                self.jupiter_body = Some(Body::Jupiter);
            }
            SelectedEvent::Comet(ev) => {
                observation.step_unit = StepUnit::Minutes;
                observation.step_amount = 1;
                observation.when = state::truncate_minute(ev.perihelion_local);
                self.comet_sel = Some(ev.comet.clone());
            }
            SelectedEvent::Conjunction(ev) => {
                observation.step_unit = StepUnit::Minutes;
                observation.step_amount = 1;
                observation.when = state::truncate_minute(ev.max_local);
            }
            SelectedEvent::Occultation(ev) => {
                observation.step_unit = StepUnit::Seconds;
                observation.step_amount = 30;
                observation.when = state::truncate_second(ev.max_local);
            }
        }
        self.event = Some(event);
    }

    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        observation: &mut Observation,
        site: Option<&ObserverSite>,
    ) {
        let Some(event) = self.event.clone() else {
            return;
        };

        let place = self.place_windows;
        self.place_windows = false;
        let (view_pos, ctrl_pos) = sim_window_positions(ctx);

        // Vue SIM d'abord (au-dessus), puis bandeau d'animation en dessous.
        match &event {
            SelectedEvent::Lunar(_) => {
                let mut lunar_open = true;
                let mut view = egui::Window::new("Éclipse lunaire — ombre de la Terre")
                    .id(egui::Id::unique("ephemerides-lunar-view"))
                    .open(&mut lunar_open)
                    .pivot(egui::Align2::CENTER_TOP)
                    .default_size([640.0, 560.0])
                    .min_size([420.0, 420.0])
                    .resizable(true)
                    .collapsible(false);
                if place {
                    view = view.current_pos(view_pos);
                } else {
                    view = view.default_pos(view_pos);
                }
                view.show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut observation.north_down, "Nord vers le bas");
                        ui.label(
                            egui::RichText::new("Molette : zoom")
                                .color(DIM)
                                .size(12.0),
                        );
                    });
                    self.paint_lunar_eclipse(ui, observation);
                });
                if !lunar_open {
                    self.close_request = true;
                }
            }
            SelectedEvent::Solar(_) => {
                let mut solar_open = true;
                let mut view = egui::Window::new("Éclipse solaire — vue synthétique")
                    .id(egui::Id::unique("ephemerides-solar-view"))
                    .open(&mut solar_open)
                    .pivot(egui::Align2::CENTER_TOP)
                    .default_size([640.0, 560.0])
                    .min_size([360.0, 360.0])
                    .resizable(true)
                    .collapsible(false);
                if place {
                    view = view.current_pos(view_pos);
                } else {
                    view = view.default_pos(view_pos);
                }
                view.show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new("Molette : zoom · position topocentrique")
                            .color(DIM)
                            .size(12.0),
                    );
                    self.paint_solar_eclipse(ui, observation, site);
                });
                if !solar_open {
                    self.close_request = true;
                }
            }
            SelectedEvent::Jupiter(_) => {
                self.sat_view.ui(ctx, observation, &mut self.jupiter_body);
                if self.jupiter_body.is_none() {
                    self.close_request = true;
                }
            }
            SelectedEvent::Comet(_) => {
                self.comet_view.ui(ctx, observation, &mut self.comet_sel);
                if self.comet_sel.is_none() {
                    self.close_request = true;
                }
            }
            SelectedEvent::Conjunction(_) | SelectedEvent::Occultation(_) => {
                // Pas de vue dédiée : bandeau d'animation uniquement.
            }
        }

        let mut open = true;
        let mut controls = egui::Window::new(event_title(&event))
            .id(egui::Id::unique("ephemerides-event-controls"))
            .open(&mut open)
            .pivot(egui::Align2::CENTER_TOP)
            .default_size([640.0, 150.0])
            .min_size([420.0, 120.0])
            .resizable(true)
            .collapsible(false);
        if place {
            controls = controls.current_pos(ctrl_pos);
        } else {
            controls = controls.default_pos(ctrl_pos);
        }
        controls.show(ctx, |ui| {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.close_request = true;
            }
            animation::event_bar(ui, observation);
            ui.separator();
            ui.label(
                egui::RichText::new(event_summary(&event))
                    .color(DIM)
                    .size(13.0),
            );
            ui.label(
                egui::RichText::new(
                    "Échap ferme la fenêtre. L'horloge globale est synchronisée.",
                )
                .color(DIM)
                .size(12.0),
            );
        });

        if !open || self.close_request {
            self.close(observation);
        }
    }

    fn paint_lunar_eclipse(&mut self, ui: &mut egui::Ui, observation: &mut Observation) {
        ui.label(
            egui::RichText::new(
                "Lune texturée · pénombre (gris-bleu) · ombre (cuivre). Animez en minutes.",
            )
            .color(DIM)
            .size(13.0),
        );
        let rect = ui.available_rect_before_wrap();
        if rect.width() < 40.0 || rect.height() < 40.0 {
            return;
        }
        let response = ui.allocate_rect(rect, egui::Sense::hover());
        if response.hovered() {
            apply_wheel_zoom(ui, &mut self.lunar_zoom);
        }
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 0.0, egui::Color32::BLACK);

        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&Utc));
        let Some(shadow) = ephemerides_gen::lunar_shadow_at(jd) else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Hors géométrie d'ombre (pas de pleine lune proche).",
                egui::FontId::proportional(14.0),
                DIM,
            );
            return;
        };

        let field_km = shadow
            .penumbra_radius_km
            .max(shadow.moon_radius_km * 2.2)
            .max(
                (shadow.shadow_east_km.hypot(shadow.shadow_north_km) + shadow.penumbra_radius_km)
                    * 1.15,
            );
        let px_per_km = f64::from(rect.height().min(rect.width()) * 0.42) * self.lunar_zoom
            / field_km.max(1.0);
        let moon_c = rect.center();
        let moon_r = (shadow.moon_radius_km * px_per_km) as f32;
        let pen_r = (shadow.penumbra_radius_km * px_per_km) as f32;
        let umb_r = (shadow.umbra_radius_km * px_per_km) as f32;
        let shadow_c = egui::pos2(
            moon_c.x + (shadow.shadow_east_km * px_per_km) as f32,
            moon_c.y - (shadow.shadow_north_km * px_per_km) as f32,
        );

        self.lunar_moon
            .paint_centered(ui, observation, moon_c, moon_r);

        let painter = ui.painter().with_clip_rect(rect);
        let penumbra = egui::Color32::from_rgba_unmultiplied(55, 55, 90, 110);
        let umbra = egui::Color32::from_rgba_unmultiplied(90, 18, 8, 175);
        painter.circle_filled(shadow_c, pen_r, penumbra);
        painter.circle_stroke(shadow_c, pen_r, egui::Stroke::new(1.5, PENUMBRA_EDGE));
        painter.circle_filled(shadow_c, umb_r, umbra);
        painter.circle_stroke(shadow_c, umb_r, egui::Stroke::new(1.5, UMBRA_EDGE));

        painter.text(
            egui::pos2(rect.left() + 12.0, rect.top() + 10.0),
            egui::Align2::LEFT_TOP,
            "Pénombre",
            egui::FontId::proportional(12.0),
            PENUMBRA_EDGE,
        );
        painter.text(
            egui::pos2(rect.left() + 12.0, rect.top() + 28.0),
            egui::Align2::LEFT_TOP,
            "Ombre (umbra)",
            egui::FontId::proportional(12.0),
            UMBRA_EDGE,
        );
        painter.text(
            egui::pos2(rect.left() + 12.0, rect.bottom() - 28.0),
            egui::Align2::LEFT_BOTTOM,
            format!(
                "mag. ombre {:.2} · mag. pénombre {:.2} · zoom {:.1}x · {}",
                shadow.umbral_mag,
                shadow.penumbral_mag,
                self.lunar_zoom,
                state::format_local(observation.when)
            ),
            egui::FontId::proportional(13.0),
            LABEL,
        );
    }

    fn paint_solar_eclipse(
        &mut self,
        ui: &mut egui::Ui,
        observation: &Observation,
        site: Option<&ObserverSite>,
    ) {
        ui.label(
            egui::RichText::new("Disques à l'échelle angulaire réelle (nord en haut).")
                .color(DIM)
                .size(13.0),
        );
        let rect = ui.available_rect_before_wrap();
        if rect.width() < 40.0 || rect.height() < 40.0 {
            return;
        }
        let response = ui.allocate_rect(rect, egui::Sense::hover());
        if response.hovered() {
            apply_wheel_zoom(ui, &mut self.solar_zoom);
        }
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 0.0, egui::Color32::BLACK);

        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&Utc));
        let Some(site) = site else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Coordonnées observateur indisponibles",
                egui::FontId::proportional(14.0),
                DIM,
            );
            return;
        };
        let Some(view) = ephemerides_gen::solar_disc_view(jd, site) else {
            return;
        };

        let px_per_as = f64::from(rect.height().min(rect.width()) * 0.42) * self.solar_zoom
            / view.sun_diameter_arcsec.max(1.0);
        let center = rect.center();
        let sun_r = (view.sun_diameter_arcsec * 0.5 * px_per_as) as f32;
        let moon_r = (view.moon_diameter_arcsec * 0.5 * px_per_as) as f32;
        let moon_c = egui::pos2(
            center.x + (view.east_arcsec * px_per_as) as f32,
            center.y - (view.north_arcsec * px_per_as) as f32,
        );
        let sep = view.east_arcsec.hypot(view.north_arcsec);

        painter.circle_filled(center, sun_r, SUN);
        painter.circle_filled(moon_c, moon_r, egui::Color32::from_rgb(28, 28, 36));
        painter.text(
            egui::pos2(rect.left() + 12.0, rect.bottom() - 28.0),
            egui::Align2::LEFT_BOTTOM,
            format!(
                "Soleil {:.0}\" · Lune {:.0}\" · sep. {:.0}\" · zoom {:.1}x · {}",
                view.sun_diameter_arcsec,
                view.moon_diameter_arcsec,
                sep,
                self.solar_zoom,
                state::format_local_hms(observation.when)
            ),
            egui::FontId::proportional(13.0),
            LABEL,
        );
    }

    fn close(&mut self, observation: &mut Observation) {
        observation.playback = Playback::Stopped;
        observation.next_step = None;
        if let Some((unit, amount)) = self.saved_unit.take() {
            observation.step_unit = unit;
            observation.step_amount = amount;
        }
        self.event = None;
        self.jupiter_body = None;
        self.comet_sel = None;
        self.close_request = false;
        self.lunar_moon.clear();
        self.lunar_zoom = 1.0;
        self.solar_zoom = 1.0;
    }
}

/// Positions (pivot = centre haut) : centrage horizontal réel de la fenêtre egui.
fn sim_window_positions(ctx: &egui::Context) -> (egui::Pos2, egui::Pos2) {
    let screen = ctx.content_rect();
    // Centre de la zone centrale (hors menu gauche 248 px).
    let menu_w = 248.0_f32;
    let center_x = screen.left() + menu_w + (screen.width() - menu_w) * 0.5;
    let view_h = 560.0_f32;
    let gap = 10.0_f32;
    let top_pad = 48.0_f32;
    let view_pos = egui::pos2(center_x, screen.top() + top_pad);
    let ctrl_pos = egui::pos2(center_x, view_pos.y + view_h + gap);
    (view_pos, ctrl_pos)
}

fn apply_wheel_zoom(ui: &mut egui::Ui, zoom: &mut f64) {
    let wheel = ui.input(|i| i.zoom_delta());
    if (wheel - 1.0).abs() > 0.001 {
        *zoom = (*zoom * f64::from(wheel)).clamp(0.35, 8.0);
    }
    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
    if scroll.abs() > 0.0 {
        let factor = (1.0 + f64::from(scroll) * 0.001_2).clamp(0.75, 1.3);
        *zoom = (*zoom * factor).clamp(0.35, 8.0);
    }
}

fn event_title(event: &SelectedEvent) -> String {
    match event {
        SelectedEvent::Lunar(ev) => format!("Éclipse lunaire — {}", ev.kind),
        SelectedEvent::Solar(ev) => format!("Éclipse solaire — {}", ev.kind),
        SelectedEvent::Jupiter(ev) => format!("Ombre de {} sur Jupiter", ev.moon_name),
        SelectedEvent::Comet(ev) => format!("Comète {}", ev.comet.label()),
        SelectedEvent::Conjunction(ev) => format!(
            "Conjonction {} – {}",
            ev.body_a.name_fr(),
            ev.body_b.name_fr()
        ),
        SelectedEvent::Occultation(ev) => format!(
            "Occultation {} – {}",
            ev.body_a.name_fr(),
            ev.body_b.name_fr()
        ),
    }
}

fn event_summary(event: &SelectedEvent) -> String {
    match event {
        SelectedEvent::Lunar(ev) => format!(
            "Maximum {} · magnitude {:.2} · {}",
            state::format_local(ev.max_local),
            ev.magnitude,
            ev.notes
        ),
        SelectedEvent::Solar(ev) => format!(
            "Maximum {} · Soleil couvert {:.0} % · {}",
            state::format_local(ev.max_local),
            ev.obscuration_pct,
            ev.notes
        ),
        SelectedEvent::Jupiter(ev) => format!(
            "{} → {} · ombre de {}",
            state::format_local(ev.start_local),
            state::format_local(ev.end_local),
            ev.moon_name
        ),
        SelectedEvent::Comet(ev) => format!(
            "Périhélie {} · mag. max {:.1} · {}",
            state::format_local(ev.perihelion_local),
            ev.max_mag,
            ev.sky
        ),
        SelectedEvent::Conjunction(ev) => format!(
            "{} · séparation {:.2}° · alt. {:.0}° / {:.0}°",
            state::format_local(ev.max_local),
            ev.sep_deg,
            ev.alt_a_deg,
            ev.alt_b_deg
        ),
        SelectedEvent::Occultation(ev) => format!(
            "{} · {} · séparation {:.1}\" · alt. {:.0}° / {:.0}°",
            state::format_local(ev.max_local),
            ev.kind,
            ev.sep_arcsec,
            ev.alt_a_deg,
            ev.alt_b_deg
        ),
    }
}

