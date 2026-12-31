// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-23        *
// ***************************************************
//! Fenêtre des satellites, ouverte par un double-clic depuis la Terre.

use std::sync::Arc;

use image::RgbaImage;

use crate::bodies::{self, Body};
use crate::ephemeris::{self, Appearance};
use crate::moon_paint::MoonPainter;
use crate::parametres_visuels;
use crate::raster_pump::{DiskJob, RasterPump};
use crate::satellites::{self, MoonSystem, Satellite};
use crate::star_catalog;
use crate::star_draw::{self, StarSprites};
use crate::state::{self, Observation, Viewpoint};
use crate::telescope_optics;
use crate::view_keys;
use crate::vision;

const LABEL: egui::Color32 = egui::Color32::from_rgb(235, 235, 240);
const DIM: egui::Color32 = egui::Color32::from_rgb(180, 190, 205);

pub struct SatelliteWindow {
    zoom: f64,
    pan_east_arcsec: f64,
    pan_north_arcsec: f64,
    shown: Option<Body>,
    shown_viewpoint: Option<Viewpoint>,
    /// Afficher les noms sous les lunes.
    show_moon_names: bool,
    pump: RasterPump,
    token: u64,
    pending: Option<DiskKey>,
    cache: Option<Cached>,
    map_body: Option<Body>,
    map_stamp: Option<(u64, u64)>,
    map: Option<Arc<RgbaImage>>,
    moons: MoonPainter,
    sprites: StarSprites,
    close_request: bool,
    /// Disposition forcée (éphémérides SIM) : pos une fois, taille/id tant que ouvert.
    sim_place_pos: Option<egui::Pos2>,
    sim_size: Option<egui::Vec2>,
    sim_gen: Option<u64>,
}

#[derive(Clone, PartialEq)]
struct DiskKey {
    body: Body,
    viewpoint: Viewpoint,
    minute: i64,
    radius_px: i32,
    stamp: Option<(u64, u64)>,
    axis: bool,
    /// Longitude JGRS reçue. 0 hors Jupiter.
    grs_gen: u64,
}

struct Cached {
    key: DiskKey,
    north_up: RgbaImage,
    north_down: bool,
    texture: egui::TextureHandle,
}

impl SatelliteWindow {
    pub fn new() -> Self {
        Self {
            zoom: 1.0,
            pan_east_arcsec: 0.0,
            pan_north_arcsec: 0.0,
            shown: None,
            shown_viewpoint: None,
            show_moon_names: true,
            pump: RasterPump::new(),
            token: 0,
            pending: None,
            cache: None,
            map_body: None,
            map_stamp: None,
            map: None,
            moons: MoonPainter::new(),
            sprites: StarSprites::new(),
            close_request: false,
            sim_place_pos: None,
            sim_size: None,
            sim_gen: None,
        }
    }

    /// Position / taille SIM à appliquer à l'ouverture (éphémérides).
    pub fn request_sim_layout(&mut self, pos: egui::Pos2, size: egui::Vec2, layout_token: u64) {
        self.sim_place_pos = Some(pos);
        self.sim_size = Some(size);
        self.sim_gen = Some(layout_token);
    }

    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        observation: &mut Observation,
        body: &mut Option<Body>,
    ) {
        // Les ombres de Jupiter (éphémérides) restent vues de la Terre.
        let viewpoint = if self.sim_gen.is_some() {
            Viewpoint::Earth
        } else {
            observation.viewpoint
        };
        if let Some(planet) = *body {
            let allowed = match viewpoint {
                Viewpoint::Earth => planet != Body::Earth && planet != Body::Moon,
                _ => planet == Body::Earth,
            };
            if !allowed || self.shown_viewpoint.is_some_and(|seen| seen != viewpoint) {
                *body = None;
            }
        }
        if *body != self.shown {
            crate::star_info::dismiss(observation);
        }
        let Some(planet) = *body else {
            self.shown = None;
            self.shown_viewpoint = None;
            return;
        };
        if self.shown != Some(planet) || self.shown_viewpoint != Some(viewpoint) {
            self.shown = Some(planet);
            self.shown_viewpoint = Some(viewpoint);
            self.zoom = 1.0;
            self.pan_east_arcsec = 0.0;
            self.pan_north_arcsec = 0.0;
        }
        let mut open = true;
        let title = format!("{} et ses satellites", planet.name_fr());
        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&chrono::Utc));
        let app = ephemeris::appearance_from(planet, viewpoint, jd);
        let system = satellites::system_from(planet, viewpoint, jd);
        let win_id = match self.sim_gen {
            Some(layout_token) => egui::Id::unique(("satellite-window", layout_token)),
            None => egui::Id::unique("satellite-window"),
        };
        let default_size = self.sim_size.unwrap_or(egui::vec2(780.0, 700.0));
        let place_pos = self.sim_place_pos.take();
        let mut window = egui::Window::new(title)
            .id(win_id)
            .open(&mut open)
            .pivot(egui::Align2::CENTER_TOP)
            .default_size(default_size)
            .min_size([480.0, 420.0])
            .resizable(true)
            .collapsible(false);
        if let Some(pos) = place_pos {
            window = window.current_pos(pos);
        }
        window.show(ctx, |ui| {
            self.contents(
                ui,
                observation,
                viewpoint,
                planet,
                jd,
                &app,
                system.as_ref(),
            );
        });
        if !open || self.close_request {
            *body = None;
            self.shown = None;
            self.shown_viewpoint = None;
            crate::star_info::dismiss(observation);
            self.close_request = false;
            self.sim_place_pos = None;
            self.sim_size = None;
            self.sim_gen = None;
        }
    }

    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        observation: &mut Observation,
        viewpoint: Viewpoint,
        planet: Body,
        jd: f64,
        app: &Appearance,
        system: Option<&MoonSystem>,
    ) {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_request = true;
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut observation.show_pole_axis, "Axe du pôle");
            ui.checkbox(&mut self.show_moon_names, "Noms des satellites");
            ui.checkbox(&mut observation.show_faint_stars, "Étoiles faibles");
        });
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!(
                "{}   ·   heure locale",
                state::format_local(observation.when)
            ))
            .color(LABEL)
            .size(15.0),
        );
        let north = if observation.north_down {
            "Nord vers le bas"
        } else {
            "Nord vers le haut"
        };
        ui.label(
            egui::RichText::new(format!(
                "{north}. Molette ou W/S pour zoomer, glisser ou A/D pour déplacer. La croix ou Échap ferment la fenêtre."
            ))
            .color(DIM)
            .size(13.0),
        );
        let sky = ui.available_rect_before_wrap();
        if sky.width() < 40.0 || sky.height() < 40.0 {
            return;
        }
        let response = ui.allocate_rect(sky, egui::Sense::click_and_drag());
        let Some(system) = system else {
            return;
        };
        let field = (system.outer_arcsec * 2.0 * 1.18).max(app.eq_diameter_arcsec * 4.0);
        let side = f64::from(sky.width().min(sky.height()));
        let base = side / field;
        let zoom_max = (0.82 * field / app.eq_diameter_arcsec.max(0.2)).max(1.0);
        if response.hovered() {
            let wheel = ui.input(|i| i.zoom_delta());
            if (wheel - 1.0).abs() > 0.001 {
                self.zoom = (self.zoom * f64::from(wheel)).clamp(1.0, zoom_max);
            }
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.0 {
                let factor = (1.0 + f64::from(scroll) * 0.001_2).clamp(0.75, 1.3);
                self.zoom = (self.zoom * factor).clamp(1.0, zoom_max);
            }
        }
        let scale = base * self.zoom;
        let sign: f32 = if observation.north_down { 1.0 } else { -1.0 };
        let sign_f = f64::from(sign);
        let pan_limit = field * 0.5;
        if response.dragged_by(egui::PointerButton::Primary) && scale > 0.0 {
            let delta = response.drag_delta();
            self.pan_east_arcsec += f64::from(delta.x) / (sign_f * scale);
            self.pan_north_arcsec += f64::from(delta.y) / (sign_f * scale);
        }
        self.pan_east_arcsec = self.pan_east_arcsec.clamp(-pan_limit, pan_limit);
        self.pan_north_arcsec = self.pan_north_arcsec.clamp(-pan_limit, pan_limit);
        let keys = view_keys::read(ui);
        if keys.any() {
            view_keys::apply_zoom(keys, &mut self.zoom, 1.0, zoom_max);
            let scale = base * self.zoom;
            if scale > 0.0 {
                let delta = keys.pan_px_at(self.zoom);
                self.pan_east_arcsec += f64::from(delta.x) / (sign_f * scale);
                self.pan_north_arcsec += f64::from(delta.y) / (sign_f * scale);
            }
            self.pan_east_arcsec = self.pan_east_arcsec.clamp(-pan_limit, pan_limit);
            self.pan_north_arcsec = self.pan_north_arcsec.clamp(-pan_limit, pan_limit);
        }
        let scale = base * self.zoom;
        if response.dragged_by(egui::PointerButton::Primary) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let radius_px = quantize_radius(app.eq_diameter_arcsec * 0.5 * scale * ppp);
        let show_axis = observation.show_pole_axis;
        let minute = (jd * 1_440.0).round() as i64;
        let busy = self.sync(
            ui.ctx(),
            planet,
            viewpoint,
            app,
            minute,
            radius_px,
            observation.north_down,
            show_axis,
        );
        if busy {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(40));
        }
        self.sprites.ensure(ui.ctx());
        let painter = ui.painter().with_clip_rect(sky);
        let center = sky.center()
            + egui::vec2(
                (sign_f * self.pan_east_arcsec * scale) as f32,
                (sign_f * self.pan_north_arcsec * scale) as f32,
            );
        painter.rect_filled(sky, 0.0, egui::Color32::BLACK);
        let half_field = star_catalog::half_field_from_rect(
            sky,
            scale,
            self.pan_east_arcsec,
            self.pan_north_arcsec,
        );
        let los = -app.orientation.to_observer;
        let field_stars =
            star_catalog::stars_in_fov_view(los, half_field, observation.show_faint_stars);
        star_draw::paint_projected(
            &self.sprites,
            &painter,
            center,
            sign,
            sign,
            scale,
            &field_stars,
            star_draw::catalog_limit(observation.show_faint_stars),
            star_draw::fov_for_magnification(self.zoom as f32),
        );
        crate::star_info::handle_field_click(
            observation,
            &response,
            &field_stars,
            center,
            sign,
            sign,
            scale,
            star_draw::fov_for_magnification(self.zoom as f32),
        );
        let label_color = LABEL;
        let disk_pts = (app.eq_diameter_arcsec * scale) as f32;
        if disk_pts >= telescope_optics::DISK_VISIBLE_PTS {
            if let Some(cached) = &self.cache {
                let [w, h] = cached.texture.size();
                let display = egui::vec2(w as f32 / ppp as f32, h as f32 / ppp as f32);
                let rect = egui::Rect::from_center_size(center, display);
                painter.image(
                    cached.texture.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
        } else {
            let [r, g, b] = planet.albedo();
            star_draw::paint_point(
                &self.sprites,
                &painter,
                center,
                system.planet_magnitude as f32,
                egui::Color32::from_rgb(r, g, b),
                12.0,
                star_draw::fov_for_magnification(self.zoom as f32),
                parametres_visuels::FACTEUR_LUMINOSITE_PLANETES,
            );
        }
        for moon in &system.moons {
            if let Some(shadow) = moon.shadow {
                MoonPainter::paint_shadow(&painter, center, sign, scale, &shadow);
            }
        }
        let moons: Vec<Satellite> = system.moons.clone();
        let show_names = self.show_moon_names;
        let sprites = &self.sprites;
        let moon_painter = &mut self.moons;
        for moon in &moons {
            moon_painter.paint_moon(
                &painter,
                ui.ctx(),
                center,
                sign,
                scale,
                ppp,
                minute,
                moon,
                show_names,
                label_color,
                None,
                Some(sprites),
                star_draw::fov_for_magnification(self.zoom as f32),
            );
        }
        paint_scale(&painter, sky, scale, label_color);
        crate::star_info::show_bubble(ui, observation);
    }

    fn sync(
        &mut self,
        ctx: &egui::Context,
        planet: Body,
        viewpoint: Viewpoint,
        app: &Appearance,
        minute: i64,
        radius_px: i32,
        north_down: bool,
        show_axis: bool,
    ) -> bool {
        for done in self.pump.poll() {
            if self.token == done.token {
                if let Some(key) = self.pending.clone() {
                    if key.axis == show_axis {
                        self.install(ctx, key, north_down, done.image);
                    }
                }
            }
        }
        let stamp = bodies::texture_stamp(planet);
        let key = DiskKey {
            body: planet,
            viewpoint,
            minute,
            radius_px,
            stamp,
            axis: show_axis,
            grs_gen: if planet == Body::Jupiter {
                crate::jgrs::generation()
            } else {
                0
            },
        };
        if let Some(cached) = &mut self.cache {
            if cached.key == key {
                if cached.north_down != north_down {
                    let color = finish_planet(&cached.north_up, north_down);
                    cached.texture.set(color, egui::TextureOptions::LINEAR);
                    cached.north_down = north_down;
                }
                return false;
            }
        }
        let same = self.pending.as_ref() == Some(&key);
        if !same {
            self.token = self.pump.bump_token();
            let texture = self.map_for(planet, stamp);
            self.pump.submit(DiskJob {
                token: self.token,
                id: 1,
                orientation: app.orientation,
                flattening: app.flattening,
                albedo: planet.albedo(),
                texture,
                texture_path: None,
                lon_offset_turns: planet.texture_lon_offset(),
                bump: None,
                bump_path: None,
                rings: planet.ring_zones(),
                draw_axis: show_axis,
                look: crate::disk::look_for(planet, minute as f64 / 1_440.0, app.illuminated),
                radius_px: f64::from(radius_px),
                max_side: 1000,
                split_rings: false,
            });
            self.pending = Some(key);
        }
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

    fn install(
        &mut self,
        ctx: &egui::Context,
        key: DiskKey,
        north_down: bool,
        north_up: RgbaImage,
    ) {
        let color = finish_planet(&north_up, north_down);
        if let Some(cached) = &mut self.cache {
            cached.texture.set(color, egui::TextureOptions::LINEAR);
            cached.key = key;
            cached.north_up = north_up;
            cached.north_down = north_down;
        } else {
            let texture = ctx.load_texture("satellite-planet", color, egui::TextureOptions::LINEAR);
            self.cache = Some(Cached {
                key,
                north_up,
                north_down,
                texture,
            });
        }
    }
}

fn finish_planet(north_up: &RgbaImage, north_down: bool) -> egui::ColorImage {
    let mut color = vision::present_disk(north_up, north_down);
    vision::scale_disk(
        &mut color,
        parametres_visuels::lumiere_planete(vision::NORMAL_PLANET_LIGHT),
    );
    color
}

fn quantize_radius(radius_px: f64) -> i32 {
    let step = 2.0_f64;
    (radius_px / step).round().max(1.0) as i32 * step as i32
}

fn paint_scale(painter: &egui::Painter, sky: egui::Rect, px_per_arcsec: f64, color: egui::Color32) {
    let spans = [10.0, 20.0, 30.0, 60.0, 120.0, 300.0, 600.0];
    let max_w = f64::from(sky.width()) * 0.42;
    let mut span = 10.0;
    for candidate in spans {
        if candidate * px_per_arcsec <= max_w {
            span = candidate;
        }
    }
    let bar = (span * px_per_arcsec) as f32;
    let x1 = sky.right() - 16.0;
    let x0 = x1 - bar;
    let y = sky.bottom() - 22.0;
    let stroke = egui::Stroke::new(1.5, color);
    painter.line_segment([egui::pos2(x0, y), egui::pos2(x1, y)], stroke);
    painter.line_segment([egui::pos2(x0, y - 4.0), egui::pos2(x0, y + 4.0)], stroke);
    painter.line_segment([egui::pos2(x1, y - 4.0), egui::pos2(x1, y + 4.0)], stroke);
    painter.text(
        egui::pos2((x0 + x1) * 0.5, y - 6.0),
        egui::Align2::CENTER_BOTTOM,
        format!("{}″", fr_num(span, 0)),
        egui::FontId::proportional(12.0),
        color,
    );
}

fn fr_num(value: f64, digits: usize) -> String {
    format!("{:.*}", digits, value).replace('.', ",")
}
