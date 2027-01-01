// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-31        *
// ***************************************************
//! Popup d'un événement d'éphémérides : rendu + animation Heures/Minutes.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use image::RgbaImage;

use crate::animation;
use crate::bodies::{self, Body, HeightMap};
use crate::comet_catalog::{CometElements, CometStore};
use crate::comet_view_window::CometViewWindow;
use crate::ephemerides_gen::{
    self, BrightCometEvent, ConjunctionEvent, JupiterShadowEvent, LunarEclipseEvent,
    OccultationEvent, SolarEclipseEvent,
};
use crate::ephemeris;
use crate::geolocation::ObserverSite;
use crate::moon_paint::MoonPainter;
use crate::parametres_visuels;
use crate::raster_pump::{self, DiskJob, RasterPump};
use crate::satellite_window::SatelliteWindow;
use crate::satellites;
use crate::star_catalog;
use crate::star_draw::{self, StarSprites};
use crate::state::{self, Observation, Playback, StepUnit, Viewpoint};
use crate::telescope_optics;
use crate::view_keys;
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
        // Résolution raster plafonnée ; l'affichage force le limbe à moon_r_pts.
        let radius_px = (f64::from(moon_r_pts) * ppp).round().clamp(24.0, 480.0) as i32;
        let minute = (jd * 1440.0).round() as i64;
        let north_down = observation.north_down;
        let busy = self.sync(ui.ctx(), &app, minute, radius_px, north_down);
        let fallback = egui::vec2(
            moon_r_pts * 2.0 * Body::Moon.canvas_extent() as f32,
            moon_r_pts * 2.0 * Body::Moon.canvas_extent() as f32,
        );
        if busy {
            observation.waiting_for_image = true;
            ui.ctx().request_repaint_after(Duration::from_millis(40));
            // Pas de pastille pendant l'animation / les pas : on garde l'image précédente.
            if self.cache.is_none() {
                raster_pump::paint_busy(
                    ui.painter(),
                    egui::Rect::from_center_size(moon_c, fallback),
                );
            }
        }
        if let Some(cached) = &self.cache {
            let [w, h] = cached.texture.size();
            let rp = cached.key.radius_px.max(1) as f32;
            // w px de canvas pour un limbe de radius_px → étirer pour limbe = moon_r_pts.
            let display = egui::vec2(w as f32 * moon_r_pts / rp, h as f32 * moon_r_pts / rp);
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
            let mut color = vision::present_disk(&done.image, north_down);
            vision::scale_disk(
                &mut color,
                parametres_visuels::lumiere_lune_hors_ecran_lune(vision::NORMAL_MOON_LIGHT),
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
        let texture = if map_ready { self.map.clone() } else { None };
        let texture_path = if map_ready {
            None
        } else {
            bodies::texture_file(Body::Moon)
        };

        let bump_ready = self.bump_loaded && self.bump_stamp == bump_stamp;
        let bump = if bump_ready { self.bump.clone() } else { None };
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
            look: crate::disk::look_for(Body::Moon, minute as f64 / 1440.0, app.illuminated),
            radius_px: f64::from(radius_px),
            max_side: 1000,
            split_rings: false,
        });
        self.pending = Some(key);
        true
    }
}

/// Disque planète texturé (phase + carte) pour la vue conjonction / occultation.
struct PairPlanetRaster {
    tex_name: &'static str,
    pump: RasterPump,
    token: u64,
    pending: Option<PairPlanetKey>,
    cache: Option<PairPlanetCached>,
    map_body: Option<Body>,
    map_stamp: Option<(u64, u64)>,
    map: Option<Arc<RgbaImage>>,
}

#[derive(Clone, PartialEq, Eq)]
struct PairPlanetKey {
    body: Body,
    minute: i64,
    radius_px: i32,
    stamp: Option<(u64, u64)>,
    north_down: bool,
    grs_gen: u64,
}

struct PairPlanetCached {
    key: PairPlanetKey,
    texture: egui::TextureHandle,
}

impl PairPlanetRaster {
    fn new(tex_name: &'static str) -> Self {
        Self {
            tex_name,
            pump: RasterPump::new(),
            token: 0,
            pending: None,
            cache: None,
            map_body: None,
            map_stamp: None,
            map: None,
        }
    }

    fn clear(&mut self) {
        self.pending = None;
        self.cache = None;
        self.token = self.pump.bump_token();
    }

    fn paint_at(
        &mut self,
        ui: &mut egui::Ui,
        observation: &mut Observation,
        body: Body,
        center: egui::Pos2,
        radius_pts: f32,
    ) -> bool {
        if body == Body::Moon || body == Body::Earth {
            return false;
        }
        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&Utc));
        let app = ephemeris::appearance(body, jd);
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let radius_px = (f64::from(radius_pts) * ppp).round().clamp(8.0, 480.0) as i32;
        let minute = (jd * 1440.0).round() as i64;
        let busy = self.sync(
            ui.ctx(),
            body,
            &app,
            minute,
            radius_px,
            observation.north_down,
        );
        let fallback = egui::vec2(
            radius_pts * 2.0 * body.canvas_extent() as f32,
            radius_pts * 2.0 * body.canvas_extent() as f32,
        );
        if busy {
            observation.waiting_for_image = true;
            ui.ctx().request_repaint_after(Duration::from_millis(40));
            // Pas de pastille pendant l'animation / les pas : on garde l'image précédente.
            if self.cache.as_ref().is_none_or(|c| c.key.body != body) {
                raster_pump::paint_busy(
                    ui.painter(),
                    egui::Rect::from_center_size(center, fallback),
                );
            }
        }
        if let Some(cached) = &self.cache {
            if cached.key.body == body {
                let [w, h] = cached.texture.size();
                let rp = cached.key.radius_px.max(1) as f32;
                let display = egui::vec2(w as f32 * radius_pts / rp, h as f32 * radius_pts / rp);
                let rect = egui::Rect::from_center_size(center, display);
                ui.painter().image(
                    cached.texture.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                return busy;
            }
        }
        // Fallback tant que le raster n'est pas prêt.
        let r = radius_pts.max(2.0);
        let c = body_disc_color(body);
        let painter = ui.painter();
        painter.circle_filled(
            center,
            r * 1.8,
            egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 50),
        );
        painter.circle_filled(center, r, c);
        busy
    }

    fn sync(
        &mut self,
        ctx: &egui::Context,
        body: Body,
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
            if body_id(body) != done.id && pending.body != body {
                continue;
            }
            if let Some(loaded) = done.loaded_texture {
                self.map = Some(loaded);
                self.map_body = Some(pending.body);
                self.map_stamp = pending.stamp;
            }
            let mut color = vision::present_disk(&done.image, north_down);
            vision::scale_disk(
                &mut color,
                parametres_visuels::lumiere_planete(vision::NORMAL_PLANET_LIGHT),
            );
            if let Some(cached) = &mut self.cache {
                cached.texture.set(color, egui::TextureOptions::LINEAR);
                cached.key = pending;
            } else {
                let texture = ctx.load_texture(self.tex_name, color, egui::TextureOptions::LINEAR);
                self.cache = Some(PairPlanetCached {
                    key: pending,
                    texture,
                });
            }
            self.pending = None;
        }

        let stamp = bodies::texture_stamp(body);
        let key = PairPlanetKey {
            body,
            minute,
            radius_px,
            stamp,
            north_down,
            grs_gen: if body == Body::Jupiter {
                crate::jgrs::generation()
            } else {
                0
            },
        };
        if let Some(cached) = &self.cache {
            if cached.key == key {
                return false;
            }
            if cached.key.body == body
                && cached.key.minute == minute
                && cached.key.radius_px == radius_px
                && cached.key.stamp == stamp
                && cached.key.grs_gen == key.grs_gen
                && cached.key.north_down != north_down
            {
                // north_down seul a changé : on laisse le cache et on re-soumet.
            }
        }
        if self.pending.as_ref() == Some(&key) {
            return true;
        }

        let texture = self.map_for(body, stamp);
        self.token = self.pump.bump_token();
        self.pump.submit(DiskJob {
            token: self.token,
            id: body_id(body),
            orientation: app.orientation,
            flattening: app.flattening,
            albedo: body.albedo(),
            texture,
            texture_path: None,
            lon_offset_turns: body.texture_lon_offset(),
            bump: None,
            bump_path: None,
            rings: body.ring_zones(),
            draw_axis: false,
            look: crate::disk::look_for(body, minute as f64 / 1440.0, app.illuminated),
            radius_px: f64::from(radius_px),
            max_side: 1000,
            split_rings: false,
        });
        self.pending = Some(key);
        true
    }

    fn map_for(&mut self, body: Body, stamp: Option<(u64, u64)>) -> Option<Arc<RgbaImage>> {
        if self.map_body == Some(body) && self.map_stamp == stamp {
            return self.map.clone();
        }
        let image = stamp.and_then(|_| bodies::load_texture(body)).map(Arc::new);
        self.map_body = Some(body);
        self.map_stamp = stamp;
        self.map = image.clone();
        image
    }
}

fn body_id(body: Body) -> u64 {
    match body {
        Body::Mercury => 0,
        Body::Venus => 1,
        Body::Mars => 2,
        Body::Jupiter => 3,
        Body::Saturn => 4,
        Body::Uranus => 5,
        Body::Neptune => 6,
        Body::Moon => 7,
        Body::Earth => 8,
    }
}

pub struct EphemeridesEventWindow {
    event: Option<SelectedEvent>,
    lunar_moon: LunarMoonRaster,
    /// Disques texturés pour les planètes de la vue conjonction / occultation.
    pair_planet_a: PairPlanetRaster,
    pair_planet_b: PairPlanetRaster,
    /// Zoom de la vue éclipse lunaire (molette). 1 = cadrage d'ouverture.
    lunar_zoom: f64,
    /// Zoom de la vue éclipse solaire.
    solar_zoom: f64,
    /// Zoom de la vue conjonction / occultation.
    pair_zoom: f64,
    /// Demi-champ figé à l'ouverture (″) — ne suit plus la séparation au fil du temps.
    pair_field_arcsec: Option<f64>,
    /// Pan du champ (″) — vue conjonction / occultation.
    pair_pan_east_arcsec: f64,
    pair_pan_north_arcsec: f64,
    /// Repositionner / redimensionner les fenêtres SIM au prochain dessin (à l'ouverture).
    place_windows: bool,
    /// Incrémenté à chaque ouverture pour forcer une taille/position neuves (egui mémorise sinon).
    layout_gen: u64,
    sat_view: SatelliteWindow,
    sprites: StarSprites,
    moons: MoonPainter,
    comet_view: CometViewWindow,
    jupiter_body: Option<Body>,
    comet_sel: Option<CometElements>,
    close_request: bool,
    saved_unit: Option<(StepUnit, i32)>,
}

impl EphemeridesEventWindow {
    pub fn new(comets: CometStore) -> Self {
        Self {
            event: None,
            lunar_moon: LunarMoonRaster::new(),
            pair_planet_a: PairPlanetRaster::new("eph-pair-a"),
            pair_planet_b: PairPlanetRaster::new("eph-pair-b"),
            lunar_zoom: 1.0,
            solar_zoom: 1.0,
            pair_zoom: 1.0,
            pair_field_arcsec: None,
            pair_pan_east_arcsec: 0.0,
            pair_pan_north_arcsec: 0.0,
            place_windows: false,
            layout_gen: 0,
            sat_view: SatelliteWindow::new(comets),
            sprites: StarSprites::new(),
            moons: MoonPainter::new(),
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
        self.pair_planet_a.clear();
        self.pair_planet_b.clear();
        self.lunar_zoom = 1.0;
        self.solar_zoom = 1.0;
        self.pair_zoom = 1.0;
        self.pair_field_arcsec = None;
        self.pair_pan_east_arcsec = 0.0;
        self.pair_pan_north_arcsec = 0.0;
        self.place_windows = true;
        self.layout_gen = self.layout_gen.wrapping_add(1);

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
        let layout = sim_layout(ctx);
        let layout_token = self.layout_gen;

        // Vue SIM d'abord (au-dessus), puis bandeau d'animation en dessous.
        match &event {
            SelectedEvent::Lunar(_) => {
                let mut lunar_open = true;
                let view = egui::Window::new("Éclipse lunaire — ombre de la Terre")
                    .id(egui::Id::unique(("ephemerides-lunar-view", layout_token)))
                    .open(&mut lunar_open);
                let view = apply_sim_window_frame(
                    view,
                    place,
                    layout.view_pos,
                    layout.view_size,
                    [420.0, 420.0],
                );
                view.show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut observation.north_down, "Nord vers le bas");
                        ui.label(
                            egui::RichText::new("Molette ou W/S : zoom")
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
                let view = egui::Window::new("Éclipse solaire — vue synthétique")
                    .id(egui::Id::unique(("ephemerides-solar-view", layout_token)))
                    .open(&mut solar_open);
                let view = apply_sim_window_frame(
                    view,
                    place,
                    layout.view_pos,
                    layout.view_size,
                    [360.0, 360.0],
                );
                view.show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new("Molette ou W/S : zoom · position topocentrique")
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
                if place {
                    self.sat_view.request_sim_layout(
                        layout.view_pos,
                        layout.view_size,
                        layout_token,
                    );
                }
                self.sat_view.ui(ctx, observation, &mut self.jupiter_body);
                if self.jupiter_body.is_none() {
                    self.close_request = true;
                }
            }
            SelectedEvent::Comet(_) => {
                if place {
                    self.comet_view.request_sim_layout(
                        layout.view_pos,
                        layout.view_size,
                        layout_token,
                    );
                }
                self.comet_view.ui(ctx, observation, &mut self.comet_sel);
                if self.comet_sel.is_none() {
                    self.close_request = true;
                }
            }
            SelectedEvent::Conjunction(ev) => {
                self.show_pair_sky_window(
                    ctx,
                    observation,
                    site,
                    place,
                    &layout,
                    layout_token,
                    format!(
                        "Conjonction {} – {}",
                        ev.body_a.name_fr(),
                        ev.body_b.name_fr()
                    ),
                    ev.body_a,
                    ev.body_b,
                );
            }
            SelectedEvent::Occultation(ev) => {
                self.show_pair_sky_window(
                    ctx,
                    observation,
                    site,
                    place,
                    &layout,
                    layout_token,
                    format!(
                        "Occultation {} – {}",
                        ev.body_a.name_fr(),
                        ev.body_b.name_fr()
                    ),
                    ev.body_a,
                    ev.body_b,
                );
            }
        }

        let mut open = true;
        let controls = egui::Window::new(event_title(&event))
            .id(egui::Id::unique((
                "ephemerides-event-controls",
                layout_token,
            )))
            .open(&mut open);
        let controls = apply_sim_window_frame(
            controls,
            place,
            layout.ctrl_pos,
            layout.ctrl_size,
            [420.0, 120.0],
        );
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
                egui::RichText::new("Échap ferme la fenêtre. L'horloge globale est synchronisée.")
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
        apply_key_zoom(ui, &mut self.lunar_zoom);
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
        let px_per_km =
            f64::from(rect.height().min(rect.width()) * 0.42) * self.lunar_zoom / field_km.max(1.0);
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
        if let Some(pointer) = response.hover_pos() {
            if crate::star_info::hit_circle(pointer, moon_c, moon_r.max(10.0)) {
                let app = ephemeris::appearance(Body::Moon, jd);
                let bubble =
                    crate::star_info::from_appearance(Body::Moon, jd, &app, pointer, false);
                crate::star_info::show_hover(ui, &bubble);
            }
        }
    }

    fn paint_solar_eclipse(
        &mut self,
        ui: &mut egui::Ui,
        observation: &mut Observation,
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
        let response = ui.allocate_rect(rect, egui::Sense::click());
        if response.hovered() {
            apply_wheel_zoom(ui, &mut self.solar_zoom);
        }
        apply_key_zoom(ui, &mut self.solar_zoom);
        self.sprites.ensure(ui.ctx());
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

        let half_field = star_catalog::half_field_from_rect(rect, px_per_as, 0.0, 0.0);
        let field_stars = star_catalog::stars_in_fov_default(view.los, half_field);
        // Convention de cette vue : est à droite, nord en haut.
        star_draw::paint_projected(
            &self.sprites,
            &painter,
            center,
            1.0,
            -1.0,
            px_per_as,
            &field_stars,
            star_draw::catalog_limit(false),
            star_draw::fov_for_magnification(self.solar_zoom as f32),
        );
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
        if let Some(pointer) = response.hover_pos() {
            let bubble = if crate::star_info::hit_circle(pointer, moon_c, moon_r.max(10.0)) {
                let app = ephemeris::appearance(Body::Moon, jd);
                Some(crate::star_info::from_appearance(
                    Body::Moon, jd, &app, pointer, false,
                ))
            } else if crate::star_info::hit_circle(pointer, center, sun_r.max(10.0)) {
                let sun = ephemeris::sun_apparent_from(jd, Viewpoint::Earth);
                Some(crate::star_info::from_sun(&sun, None, pointer))
            } else {
                crate::star_info::hover_star(
                    pointer,
                    &field_stars,
                    center,
                    1.0,
                    -1.0,
                    px_per_as,
                    star_draw::fov_for_magnification(self.solar_zoom as f32),
                )
            };
            if let Some(bubble) = bubble {
                crate::star_info::show_hover(ui, &bubble);
            }
        }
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
        self.pair_planet_a.clear();
        self.pair_planet_b.clear();
        self.lunar_zoom = 1.0;
        self.solar_zoom = 1.0;
        self.pair_zoom = 1.0;
        self.pair_field_arcsec = None;
        self.pair_pan_east_arcsec = 0.0;
        self.pair_pan_north_arcsec = 0.0;
    }

    fn show_pair_sky_window(
        &mut self,
        ctx: &egui::Context,
        observation: &mut Observation,
        site: Option<&ObserverSite>,
        place: bool,
        layout: &SimLayout,
        layout_token: u64,
        title: String,
        body_a: Body,
        body_b: Body,
    ) {
        let mut pair_open = true;
        let view = egui::Window::new(title)
            .id(egui::Id::unique(("ephemerides-pair-view", layout_token)))
            .open(&mut pair_open);
        let view = apply_sim_window_frame(
            view,
            place,
            layout.view_pos,
            layout.view_size,
            [360.0, 360.0],
        );
        view.show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut observation.north_down, "Nord vers le bas");
                ui.checkbox(&mut observation.show_faint_stars, "Étoiles faibles");
                ui.label(
                    egui::RichText::new(
                        "Molette ou W/S : zoom · glisser ou A/D : déplacer · position topocentrique",
                    )
                    .color(DIM)
                    .size(12.0),
                );
            });
            self.paint_pair_sky(ui, observation, site, body_a, body_b);
        });
        if !pair_open {
            self.close_request = true;
        }
    }

    fn paint_pair_sky(
        &mut self,
        ui: &mut egui::Ui,
        observation: &mut Observation,
        site: Option<&ObserverSite>,
        body_a: Body,
        body_b: Body,
    ) {
        ui.label(
            egui::RichText::new(
                "Disques texturés à l'échelle angulaire · satellites (Jupiter / Saturne).",
            )
            .color(DIM)
            .size(13.0),
        );
        let rect = ui.available_rect_before_wrap();
        if rect.width() < 40.0 || rect.height() < 40.0 {
            return;
        }
        let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        if response.hovered() {
            apply_wheel_zoom(ui, &mut self.pair_zoom);
        }
        apply_key_zoom(ui, &mut self.pair_zoom);
        self.sprites.ensure(ui.ctx());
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
        let Some(view) = ephemerides_gen::pair_sky_view(jd, site, body_a, body_b) else {
            return;
        };

        let sep = view.east_arcsec.hypot(view.north_arcsec);
        let r_a = view.diam_a_arcsec * 0.5;
        let r_b = view.diam_b_arcsec * 0.5;
        // Échelle figée à l'ouverture (comme l'éclipse solaire) : les corps s'écartent
        // dans le champ au lieu d'élargir le FOV jusqu'au fisheye.
        let field = *self.pair_field_arcsec.get_or_insert_with(|| {
            pair_field_needed_arcsec(
                sep,
                view.diam_a_arcsec,
                view.diam_b_arcsec,
                body_a,
                body_b,
                jd,
                view.east_arcsec,
                view.north_arcsec,
            )
        });

        let px_per_as = f64::from(rect.height().min(rect.width()) * 0.42) * self.pair_zoom / field;
        // Convention céleste (comme SatelliteWindow) : nord en haut → est à gauche.
        let sign: f64 = if observation.north_down { 1.0 } else { -1.0 };

        let pan_limit = field * 0.75;
        if response.dragged_by(egui::PointerButton::Primary) && px_per_as > 0.0 {
            let delta = response.drag_delta();
            self.pair_pan_east_arcsec += f64::from(delta.x) / (sign * px_per_as);
            self.pair_pan_north_arcsec += f64::from(delta.y) / (sign * px_per_as);
        }
        self.pair_pan_east_arcsec = self.pair_pan_east_arcsec.clamp(-pan_limit, pan_limit);
        self.pair_pan_north_arcsec = self.pair_pan_north_arcsec.clamp(-pan_limit, pan_limit);
        let keys = view_keys::read(ui);
        if keys.any() {
            let px_per_as =
                f64::from(rect.height().min(rect.width()) * 0.42) * self.pair_zoom / field;
            if px_per_as > 0.0 {
                let delta = keys.pan_px_at(self.pair_zoom);
                self.pair_pan_east_arcsec += f64::from(delta.x) / (sign * px_per_as);
                self.pair_pan_north_arcsec += f64::from(delta.y) / (sign * px_per_as);
            }
            self.pair_pan_east_arcsec = self.pair_pan_east_arcsec.clamp(-pan_limit, pan_limit);
            self.pair_pan_north_arcsec = self.pair_pan_north_arcsec.clamp(-pan_limit, pan_limit);
        }
        if response.dragged_by(egui::PointerButton::Primary) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        let center_a = rect.center()
            + egui::vec2(
                (sign * self.pair_pan_east_arcsec * px_per_as) as f32,
                (sign * self.pair_pan_north_arcsec * px_per_as) as f32,
            );
        let a_diam = (view.diam_a_arcsec * px_per_as) as f32;
        let b_diam = (view.diam_b_arcsec * px_per_as) as f32;
        let a_r = (r_a * px_per_as).max(2.0) as f32;
        let b_r = (r_b * px_per_as).max(2.0) as f32;
        let center_b = egui::pos2(
            center_a.x + (sign * view.east_arcsec * px_per_as) as f32,
            center_a.y + (sign * view.north_arcsec * px_per_as) as f32,
        );

        let half_field = star_catalog::half_field_from_rect(
            rect,
            px_per_as,
            self.pair_pan_east_arcsec,
            self.pair_pan_north_arcsec,
        );
        let field_stars =
            star_catalog::stars_in_fov_view(view.los, half_field, observation.show_faint_stars);
        let sign_f = sign as f32;
        star_draw::paint_projected(
            &self.sprites,
            &painter,
            center_a,
            sign_f,
            sign_f,
            px_per_as,
            &field_stars,
            star_draw::catalog_limit(observation.show_faint_stars),
            star_draw::fov_for_magnification(self.pair_zoom as f32),
        );
        let dist_a = ephemeris::appearance(body_a, jd).distance_au;
        let dist_b = ephemeris::appearance(body_b, jd).distance_au;

        // Corps le plus loin d'abord (occultation : Lune devant la planète).
        if dist_a >= dist_b {
            let fov = star_draw::fov_for_magnification(self.pair_zoom as f32);
            self.paint_pair_body(ui, observation, body_a, center_a, a_r, a_diam, true, fov);
            self.paint_pair_moons(ui, body_a, center_a, sign, px_per_as, jd, fov);
            self.paint_pair_body(ui, observation, body_b, center_b, b_r, b_diam, false, fov);
            self.paint_pair_moons(ui, body_b, center_b, sign, px_per_as, jd, fov);
        } else {
            let fov = star_draw::fov_for_magnification(self.pair_zoom as f32);
            self.paint_pair_body(ui, observation, body_b, center_b, b_r, b_diam, false, fov);
            self.paint_pair_moons(ui, body_b, center_b, sign, px_per_as, jd, fov);
            self.paint_pair_body(ui, observation, body_a, center_a, a_r, a_diam, true, fov);
            self.paint_pair_moons(ui, body_a, center_a, sign, px_per_as, jd, fov);
        }

        let painter = ui.painter().with_clip_rect(rect);
        painter.text(
            egui::pos2(center_a.x, center_a.y + a_r + 14.0),
            egui::Align2::CENTER_TOP,
            body_a.name_fr(),
            egui::FontId::proportional(13.0),
            LABEL,
        );
        painter.text(
            egui::pos2(center_b.x, center_b.y + b_r + 14.0),
            egui::Align2::CENTER_TOP,
            body_b.name_fr(),
            egui::FontId::proportional(13.0),
            LABEL,
        );

        let sep_label = if sep < 60.0 {
            format!("{sep:.1}\"")
        } else {
            format!("{:.2}°", sep / 3600.0)
        };
        painter.text(
            egui::pos2(rect.left() + 12.0, rect.bottom() - 28.0),
            egui::Align2::LEFT_BOTTOM,
            format!(
                "{} {:.0}\" · {} {:.1}\" · sep. {} · alt. {:.0}° / {:.0}° · zoom {:.1}x · {}",
                body_a.name_fr(),
                view.diam_a_arcsec,
                body_b.name_fr(),
                view.diam_b_arcsec,
                sep_label,
                view.alt_a_deg,
                view.alt_b_deg,
                self.pair_zoom,
                state::format_local_hms(observation.when)
            ),
            egui::FontId::proportional(12.0),
            LABEL,
        );
        if let Some(pointer) = crate::star_info::hover_pointer(&response) {
            if let Some(bubble) = pair_hover_info(
                pointer,
                body_a,
                body_b,
                jd,
                center_a,
                center_b,
                a_r,
                b_r,
                dist_a,
                dist_b,
                sign_f,
                px_per_as,
                &field_stars,
                star_draw::fov_for_magnification(self.pair_zoom as f32),
            ) {
                crate::star_info::show_hover(ui, &bubble);
            }
        }
    }

    fn paint_pair_body(
        &mut self,
        ui: &mut egui::Ui,
        observation: &mut Observation,
        body: Body,
        center: egui::Pos2,
        radius_pts: f32,
        diam_pts: f32,
        is_a: bool,
        fov_deg: f32,
    ) {
        if body == Body::Moon {
            self.lunar_moon
                .paint_centered(ui, observation, center, radius_pts);
            return;
        }
        if body != Body::Earth && diam_pts < telescope_optics::DISK_VISIBLE_PTS {
            let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&Utc));
            let app = ephemeris::appearance(body, jd);
            let [r, g, b] = body.albedo();
            star_draw::paint_point(
                &self.sprites,
                ui.painter(),
                center,
                vision::body_magnitude(body, jd, &app) as f32,
                egui::Color32::from_rgb(r, g, b),
                12.0,
                fov_deg,
                parametres_visuels::FACTEUR_LUMINOSITE_PLANETES,
            );
            return;
        }
        if is_a {
            self.pair_planet_a
                .paint_at(ui, observation, body, center, radius_pts);
        } else {
            self.pair_planet_b
                .paint_at(ui, observation, body, center, radius_pts);
        }
    }

    fn paint_pair_moons(
        &mut self,
        ui: &mut egui::Ui,
        body: Body,
        planet_c: egui::Pos2,
        sign: f64,
        px_per_as: f64,
        jd: f64,
        fov_deg: f32,
    ) {
        let Some(system) = satellites::system(body, jd) else {
            return;
        };
        let painter = ui.painter();
        let sign_f = sign as f32;
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let minute = (jd * 1440.0).round() as i64;
        let sprites = &self.sprites;
        let moon_painter = &mut self.moons;
        for moon in &system.moons {
            let show_name = moon.diameter_arcsec * px_per_as >= 5.0;
            moon_painter.paint_moon(
                &painter,
                ui.ctx(),
                planet_c,
                sign_f,
                px_per_as,
                ppp,
                minute,
                moon,
                show_name,
                DIM,
                None,
                Some(sprites),
                fov_deg,
                false,
            );
        }
        for moon in &system.moons {
            let Some(shadow) = &moon.shadow else {
                continue;
            };
            let at = egui::pos2(
                planet_c.x + (sign * shadow.east_arcsec * px_per_as) as f32,
                planet_c.y + (sign * shadow.north_arcsec * px_per_as) as f32,
            );
            let r = ((shadow.diameter_arcsec * 0.5 * px_per_as) as f32).max(1.2);
            painter.circle_filled(at, r, egui::Color32::from_black_alpha(170));
        }
    }
}

fn pair_field_needed_arcsec(
    sep: f64,
    diam_a_arcsec: f64,
    diam_b_arcsec: f64,
    body_a: Body,
    body_b: Body,
    jd: f64,
    east_arcsec: f64,
    north_arcsec: f64,
) -> f64 {
    let r_a = diam_a_arcsec * 0.5;
    let r_b = diam_b_arcsec * 0.5;
    (sep + r_a + r_b)
        .max(diam_a_arcsec.max(diam_b_arcsec) * 1.4)
        .max(30.0)
        .max(satellite_field_arcsec(body_a, jd, 0.0, 0.0))
        .max(satellite_field_arcsec(
            body_b,
            jd,
            east_arcsec,
            north_arcsec,
        ))
}

fn satellite_field_arcsec(body: Body, jd: f64, origin_east: f64, origin_north: f64) -> f64 {
    let Some(system) = satellites::system(body, jd) else {
        return 0.0;
    };
    let mut max_r = 0.0_f64;
    for moon in &system.moons {
        let e = origin_east + moon.east_arcsec;
        let n = origin_north + moon.north_arcsec;
        max_r = max_r.max(e.hypot(n) + moon.diameter_arcsec);
    }
    max_r * 1.15
}

fn body_disc_color(body: Body) -> egui::Color32 {
    match body {
        Body::Moon => egui::Color32::from_rgb(210, 210, 200),
        Body::Mercury => egui::Color32::from_rgb(160, 150, 140),
        Body::Venus => egui::Color32::from_rgb(230, 210, 150),
        Body::Mars => egui::Color32::from_rgb(200, 100, 70),
        Body::Jupiter => egui::Color32::from_rgb(210, 180, 130),
        Body::Saturn => egui::Color32::from_rgb(220, 200, 140),
        Body::Uranus => egui::Color32::from_rgb(140, 200, 210),
        Body::Neptune => egui::Color32::from_rgb(90, 130, 220),
        Body::Earth => egui::Color32::from_rgb(80, 140, 200),
    }
}

/// Disposition d'ouverture des fenêtres SIM (vue + bandeau animation).
struct SimLayout {
    view_pos: egui::Pos2,
    view_size: egui::Vec2,
    ctrl_pos: egui::Pos2,
    ctrl_size: egui::Vec2,
}

/// Grande vue centrée + contrôles dessous (zone centrale hors menu ~248 px).
fn sim_layout(ctx: &egui::Context) -> SimLayout {
    let screen = ctx.content_rect();
    let menu_w = 248.0_f32;
    let left = screen.left() + menu_w;
    let avail_w = (screen.width() - menu_w).max(480.0);
    let avail_h = screen.height().max(480.0);
    let center_x = left + avail_w * 0.5;

    let top_pad = 36.0_f32;
    let bottom_pad = 12.0_f32;
    let gap = 8.0_f32;
    let ctrl_h = 150.0_f32;
    let view_h = (avail_h - top_pad - bottom_pad - gap - ctrl_h)
        .clamp(420.0, avail_h - top_pad - bottom_pad);
    let view_w = (avail_w * 0.88).clamp(640.0, avail_w - 24.0);
    let ctrl_w = view_w.min(760.0).max(520.0);

    let view_pos = egui::pos2(center_x, screen.top() + top_pad);
    let ctrl_pos = egui::pos2(center_x, view_pos.y + view_h + gap);
    SimLayout {
        view_pos,
        view_size: egui::vec2(view_w, view_h),
        ctrl_pos,
        ctrl_size: egui::vec2(ctrl_w, ctrl_h),
    }
}

fn apply_sim_window_frame(
    mut window: egui::Window<'_>,
    place: bool,
    pos: egui::Pos2,
    size: egui::Vec2,
    min_size: [f32; 2],
) -> egui::Window<'_> {
    window = window
        .pivot(egui::Align2::CENTER_TOP)
        .default_size(size)
        .min_size(min_size)
        .resizable(true)
        .collapsible(false);
    if place {
        window = window.current_pos(pos).default_size(size);
    } else {
        window = window.default_pos(pos);
    }
    window
}

fn apply_key_zoom(ui: &egui::Ui, zoom: &mut f64) {
    let keys = view_keys::read(ui);
    view_keys::apply_zoom(keys, zoom, 0.35, 8.0);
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

fn pair_hover_info(
    pointer: egui::Pos2,
    body_a: Body,
    body_b: Body,
    jd: f64,
    center_a: egui::Pos2,
    center_b: egui::Pos2,
    a_r: f32,
    b_r: f32,
    dist_a: f64,
    dist_b: f64,
    sign: f32,
    px_per_as: f64,
    stars: &[star_catalog::ProjectedStar],
    fov_deg: f32,
) -> Option<crate::star_info::InfoBubble> {
    let mut best: Option<(u8, f32, crate::star_info::InfoBubble)> = None;
    let consider = |best: &mut Option<(u8, f32, crate::star_info::InfoBubble)>,
                    layer: u8,
                    at: egui::Pos2,
                    radius: f32,
                    bubble: crate::star_info::InfoBubble| {
        let dist = pointer.distance(at);
        if dist > radius.max(8.0) {
            return;
        }
        match best {
            None => *best = Some((layer, dist, bubble)),
            Some((bl, bd, _)) => {
                if layer > *bl || (layer == *bl && dist < *bd) {
                    *best = Some((layer, dist, bubble));
                }
            }
        }
    };
    let front_is_a = dist_a <= dist_b;
    let bodies = [
        (body_a, center_a, a_r, if front_is_a { 3 } else { 1 }),
        (body_b, center_b, b_r, if front_is_a { 1 } else { 3 }),
    ];
    for (body, center, radius, layer) in bodies {
        consider(
            &mut best,
            layer,
            center,
            radius.max(9.0),
            crate::star_info::from_body(body, jd, Viewpoint::Earth, center, false),
        );
        if let Some(system) = satellites::system(body, jd) {
            for moon in system.moons.iter().filter(|m| !m.hidden) {
                let at = center
                    + egui::vec2(
                        sign * moon.east_arcsec as f32 * px_per_as as f32,
                        sign * moon.north_arcsec as f32 * px_per_as as f32,
                    );
                let moon_r = ((moon.diameter_arcsec * px_per_as) as f32 * 0.5).max(8.0);
                consider(
                    &mut best,
                    layer,
                    at,
                    moon_r,
                    crate::star_info::from_natural_moon(moon, body, at),
                );
            }
        }
    }
    if let Some((_, _, bubble)) = best {
        return Some(bubble);
    }
    crate::star_info::hover_star(pointer, stars, center_a, sign, sign, px_per_as, fov_deg)
}
