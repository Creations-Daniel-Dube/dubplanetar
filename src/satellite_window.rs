// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-31        *
// ***************************************************
//! Fenêtre des satellites, ouverte par un double-clic depuis la Terre.

use std::collections::HashMap;
use std::sync::Arc;

use image::RgbaImage;

use crate::bodies::{self, Body};
use crate::comet_catalog::{CatalogStatus, CometStore};
use crate::comet_ephemeris;
use crate::comet_render;
use crate::ephemeris::{self, Appearance, Vec3};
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
const SKY_GUESTS: [Body; 9] = [
    Body::Mercury,
    Body::Venus,
    Body::Mars,
    Body::Jupiter,
    Body::Saturn,
    Body::Uranus,
    Body::Neptune,
    Body::Earth,
    Body::Moon,
];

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
    guests: GuestDisks,
    moons: MoonPainter,
    sprites: StarSprites,
    comets: CometStore,
    comet_textures: HashMap<(u8, u8), egui::TextureHandle>,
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
    /// Éclat du disque, quantifié.
    light_q: i32,
}

struct Cached {
    key: DiskKey,
    north_up: RgbaImage,
    rings_up: Option<RgbaImage>,
    north_down: bool,
    texture: egui::TextureHandle,
}

#[derive(Clone, Copy)]
struct GuestBody {
    body: Body,
    east_arcsec: f64,
    north_arcsec: f64,
    diameter_arcsec: f64,
    distance_au: f64,
    magnitude: f64,
    appearance: Appearance,
}

struct FieldComet {
    name: String,
    designation: String,
    east_arcsec: f64,
    north_arcsec: f64,
    distance_au: f64,
    magnitude: f64,
}

struct GuestDisks {
    pump: RasterPump,
    maps: HashMap<Body, (Option<(u64, u64)>, Option<Arc<RgbaImage>>)>,
    cache: HashMap<Body, GuestCached>,
    requested: Option<(u64, HashMap<Body, GuestKey>)>,
}

#[derive(Clone, PartialEq, Eq)]
struct GuestKey {
    minute: i64,
    radius_px: i32,
    stamp: Option<(u64, u64)>,
    viewpoint: Viewpoint,
    light_q: i32,
}

struct GuestCached {
    key: GuestKey,
    north_up: RgbaImage,
    north_down: bool,
    texture: egui::TextureHandle,
}

impl SatelliteWindow {
    pub fn new(comets: CometStore) -> Self {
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
            guests: GuestDisks::new(),
            moons: MoonPainter::new(),
            sprites: StarSprites::new(),
            comets,
            comet_textures: HashMap::new(),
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
            system.planet_magnitude,
        );
        let star_fov = star_fov_for_field(field_fov_deg(sky.height(), scale));
        let los = -app.orientation.to_observer;
        let half_field = star_catalog::half_field_from_rect(
            sky,
            scale,
            self.pan_east_arcsec,
            self.pan_north_arcsec,
        );
        let guests = guests_in_field(planet, viewpoint, los, jd, half_field);
        let comets = self.comets_in_field(
            viewpoint,
            los,
            jd,
            half_field,
            observation.show_faint_stars,
        );
        let guests_busy = self.guests.sync(
            ui.ctx(),
            &guests,
            viewpoint,
            jd,
            minute,
            scale,
            ppp,
            observation.north_down,
        );
        if busy || guests_busy {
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
        let field_stars =
            star_catalog::stars_in_fov_view(los, half_field, observation.show_faint_stars);
        let mag_limit = star_draw::catalog_limit(observation.show_faint_stars);
        paint_field_stars(
            &self.sprites,
            &painter,
            center,
            sign,
            scale,
            &field_stars,
            mag_limit,
            star_fov,
        );
        let label_color = LABEL;
        paint_guests(
            &self.sprites,
            &self.guests,
            &painter,
            center,
            sign,
            scale,
            &guests,
            app.distance_au,
            true,
            star_fov,
            mag_limit,
        );
        self.paint_comets(
            ui.ctx(),
            &painter,
            center,
            sign,
            scale,
            &comets,
            app.distance_au,
            true,
            star_fov,
            mag_limit,
        );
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
            star_draw::paint_point_eyepiece(
                &self.sprites,
                &painter,
                center,
                system.planet_magnitude as f32,
                egui::Color32::from_rgb(r, g, b),
                mag_limit.max(12.0),
                star_fov,
                parametres_visuels::FACTEUR_LUMINOSITE_PLANETES,
                telescope_optics::DEFAULT_APERTURE_MM as f32,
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
                star_fov,
                true,
            );
        }
        paint_guests(
            &self.sprites,
            &self.guests,
            &painter,
            center,
            sign,
            scale,
            &guests,
            app.distance_au,
            false,
            star_fov,
            mag_limit,
        );
        self.paint_comets(
            ui.ctx(),
            &painter,
            center,
            sign,
            scale,
            &comets,
            app.distance_au,
            false,
            star_fov,
            mag_limit,
        );
        paint_scale(&painter, sky, scale, label_color);
        if let Some(pointer) = crate::star_info::hover_pointer(&response) {
            if let Some(bubble) = satellite_hover_info(
                pointer,
                planet,
                viewpoint,
                jd,
                app,
                system,
                &guests,
                &comets,
                &field_stars,
                center,
                sign,
                scale,
                star_fov,
                &self.comets,
            ) {
                crate::star_info::show_hover(ui, &bubble);
            }
        }
    }

    fn comets_in_field(
        &self,
        viewpoint: Viewpoint,
        los: Vec3,
        jd: f64,
        half_field: f64,
        faint: bool,
    ) -> Vec<FieldComet> {
        let Ok(guard) = self.comets.lock() else {
            return Vec::new();
        };
        let CatalogStatus::Ready(list) = &*guard else {
            return Vec::new();
        };
        let mag_limit = star_draw::catalog_limit(faint);
        let observer = viewpoint.as_body();
        let site = ephemeris::heliocentric_ecliptic(observer, jd);
        let mut out = Vec::new();
        for comet in comet_ephemeris::filter_visible(list, jd) {
            let Some(magnitude) = comet_ephemeris::predicted_magnitude_from(&comet, jd, observer)
            else {
                continue;
            };
            if magnitude > mag_limit {
                continue;
            }
            let geo = comet_ephemeris::heliocentric_ecliptic(&comet, jd) - site;
            let eq = ephemeris::ecliptic_to_equatorial(geo);
            let dir = eq.normalized();
            let ra = dir.y.atan2(dir.x);
            let dec = dir.z.clamp(-1.0, 1.0).asin();
            let Some((east, north)) = star_catalog::project_star(los, ra, dec) else {
                continue;
            };
            if east.hypot(north) > half_field {
                continue;
            }
            out.push(FieldComet {
                name: comet.label().to_string(),
                designation: comet.designation.clone(),
                east_arcsec: east,
                north_arcsec: north,
                distance_au: geo.length(),
                magnitude,
            });
        }
        out
    }

    fn paint_comets(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        center: egui::Pos2,
        sign: f32,
        scale: f64,
        comets: &[FieldComet],
        planet_distance_au: f64,
        behind: bool,
        star_fov: f32,
        mag_limit: f64,
    ) {
        for comet in comets {
            let farther = comet.distance_au >= planet_distance_au;
            if farther != behind {
                continue;
            }
            let at = center
                + egui::vec2(
                    sign * comet.east_arcsec as f32 * scale as f32,
                    sign * comet.north_arcsec as f32 * scale as f32,
                );
            let style = comet_render::style_from_magnitude(Some(comet.magnitude), 1.0);
            if let Some(tier) = comet_render::sprite_tier_of(style) {
                let variant = comet_render::variant_for(&comet.designation);
                let key = (tier as u8, variant as u8);
                if !self.comet_textures.contains_key(&key) {
                    let image = comet_render::atlas_image(tier, variant);
                    let texture = ctx.load_texture(
                        format!("sat-comet-{tier}-{variant}"),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.comet_textures.insert(key, texture);
                }
                if let Some(texture) = self.comet_textures.get(&key) {
                    let (width, height) = comet_render::billboard_size_px(style);
                    let cap = 72.0;
                    let factor = (cap / height.max(1.0)).min(1.0);
                    let size = egui::vec2(width * factor, height * factor);
                    let rect = egui::Rect::from_center_size(at, size);
                    let tint = (star_draw::chart_luminance(comet.magnitude as f32) * 255.0)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    painter.image(
                        texture.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::from_rgb(tint, tint, tint),
                    );
                }
            } else {
                star_draw::paint_point_eyepiece(
                    &self.sprites,
                    painter,
                    at,
                    comet.magnitude as f32,
                    egui::Color32::from_rgb(180, 220, 255),
                    mag_limit,
                    star_fov,
                    1.0,
                    telescope_optics::DEFAULT_APERTURE_MM as f32,
                );
            }
            if style.show_label {
                painter.text(
                    egui::pos2(at.x, at.y + 10.0),
                    egui::Align2::CENTER_TOP,
                    &comet.name,
                    egui::FontId::proportional(12.0),
                    LABEL,
                );
            }
        }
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
        magnitude: f64,
    ) -> bool {
        for done in self.pump.poll() {
            if self.token == done.token {
                if let Some(key) = self.pending.clone() {
                    if key.axis == show_axis {
                        self.install(ctx, key, north_down, magnitude, done.image, done.rings);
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
            light_q: light_quant(planet_disk_light(magnitude)),
        };
        if let Some(cached) = &mut self.cache {
            if cached.key == key {
                if cached.north_down != north_down {
                    let color = finish_planet(
                        planet,
                        &cached.north_up,
                        cached.rings_up.as_ref(),
                        north_down,
                        magnitude,
                        cached.key.radius_px,
                    );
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
                split_rings: planet == Body::Saturn,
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
        magnitude: f64,
        north_up: RgbaImage,
        rings_up: Option<RgbaImage>,
    ) {
        let color = finish_planet(
            key.body,
            &north_up,
            rings_up.as_ref(),
            north_down,
            magnitude,
            key.radius_px,
        );
        if let Some(cached) = &mut self.cache {
            cached.texture.set(color, egui::TextureOptions::LINEAR);
            cached.key = key;
            cached.north_up = north_up;
            cached.rings_up = rings_up;
            cached.north_down = north_down;
        } else {
            let texture = ctx.load_texture("satellite-planet", color, egui::TextureOptions::LINEAR);
            self.cache = Some(Cached {
                key,
                north_up,
                rings_up,
                north_down,
                texture,
            });
        }
    }
}

impl GuestDisks {
    fn new() -> Self {
        Self {
            pump: RasterPump::new(),
            maps: HashMap::new(),
            cache: HashMap::new(),
            requested: None,
        }
    }

    fn map_for(&mut self, body: Body, stamp: Option<(u64, u64)>) -> Option<Arc<RgbaImage>> {
        if let Some((stored, image)) = self.maps.get(&body) {
            if *stored == stamp {
                return image.clone();
            }
        }
        let image = stamp.and_then(|_| bodies::load_texture(body)).map(Arc::new);
        self.maps.insert(body, (stamp, image.clone()));
        image
    }

    fn sync(
        &mut self,
        ctx: &egui::Context,
        guests: &[GuestBody],
        viewpoint: Viewpoint,
        jd: f64,
        minute: i64,
        px_per_arcsec: f64,
        ppp: f64,
        north_down: bool,
    ) -> bool {
        for done in self.pump.poll() {
            let Some((token, keys)) = self.requested.clone() else {
                continue;
            };
            if done.token != token {
                continue;
            }
            let Some((body, key)) = keys.iter().find(|(body, _)| guest_body_id(**body) == done.id)
            else {
                continue;
            };
            let color = finish_guest(*body, &done.image, north_down, key.light_q, key.radius_px);
            if let Some(cached) = self.cache.get_mut(body) {
                cached.texture.set(color, egui::TextureOptions::LINEAR);
                cached.key = key.clone();
                cached.north_up = done.image;
                cached.north_down = north_down;
            } else {
                let texture = ctx.load_texture(
                    format!("sat-guest-{}", body.file_stem()),
                    color,
                    egui::TextureOptions::LINEAR,
                );
                self.cache.insert(
                    *body,
                    GuestCached {
                        key: key.clone(),
                        north_up: done.image,
                        north_down,
                        texture,
                    },
                );
            }
        }

        let mut missing = Vec::new();
        for guest in guests {
            let diam_pts = (guest.diameter_arcsec * px_per_arcsec) as f32;
            if diam_pts < telescope_optics::DISK_VISIBLE_PTS {
                continue;
            }
            let radius_px = ((f64::from(diam_pts) * 0.5 * ppp).round() as i32).clamp(4, 240);
            let light_q = light_quant(guest_disk_light(guest.body, guest.magnitude));
            let key = GuestKey {
                minute,
                radius_px,
                stamp: bodies::texture_stamp(guest.body),
                viewpoint,
                light_q,
            };
            if let Some(cached) = self.cache.get_mut(&guest.body) {
                if cached.key == key {
                    if cached.north_down != north_down {
                        let color =
                            finish_guest(
                                guest.body,
                                &cached.north_up,
                                north_down,
                                key.light_q,
                                key.radius_px,
                            );
                        cached.texture.set(color, egui::TextureOptions::LINEAR);
                        cached.north_down = north_down;
                    }
                    continue;
                }
            }
            missing.push((guest.body, key, guest.appearance));
        }
        if missing.is_empty() {
            return false;
        }
        let already = self.requested.as_ref().is_some_and(|(_, keys)| {
            missing
                .iter()
                .all(|(body, key, _)| keys.get(body) == Some(key))
        });
        if !already {
            let token = self.pump.bump_token();
            let mut keys = HashMap::new();
            for (body, key, appearance) in &missing {
                let texture = self.map_for(*body, key.stamp);
                keys.insert(*body, key.clone());
                self.pump.submit(DiskJob {
                    token,
                    id: guest_body_id(*body),
                    orientation: appearance.orientation,
                    flattening: appearance.flattening,
                    albedo: body.albedo(),
                    texture,
                    texture_path: None,
                    lon_offset_turns: body.texture_lon_offset(),
                    bump: None,
                    bump_path: None,
                    rings: body.ring_zones(),
                    draw_axis: false,
                    look: crate::disk::look_for(*body, jd, appearance.illuminated),
                    radius_px: f64::from(key.radius_px),
                    max_side: 480,
                    split_rings: false,
                });
            }
            self.requested = Some((token, keys));
        }
        true
    }
}

fn guest_appearance(body: Body, viewpoint: Viewpoint, jd: f64) -> Appearance {
    if body == Body::Moon {
        ephemeris::moon_appearance_from(viewpoint, jd)
    } else {
        ephemeris::appearance_from(body, viewpoint, jd)
    }
}

fn guests_in_field(
    planet: Body,
    viewpoint: Viewpoint,
    los: Vec3,
    jd: f64,
    half_field: f64,
) -> Vec<GuestBody> {
    let observer = viewpoint.as_body();
    let mut out = Vec::new();
    for body in SKY_GUESTS {
        if body == planet || body == observer {
            continue;
        }
        if planet == Body::Earth && body == Body::Moon {
            continue;
        }
        let appearance = guest_appearance(body, viewpoint, jd);
        let dir = -appearance.orientation.to_observer;
        let Some((east, north)) = sky_offset(los, dir) else {
            continue;
        };
        let reach = half_field + appearance.eq_diameter_arcsec;
        if east.hypot(north) > reach {
            continue;
        }
        out.push(GuestBody {
            body,
            east_arcsec: east,
            north_arcsec: north,
            diameter_arcsec: appearance.eq_diameter_arcsec,
            distance_au: appearance.distance_au,
            magnitude: vision::body_magnitude(body, jd, &appearance),
            appearance,
        });
    }
    out
}

fn satellite_hover_info(
    pointer: egui::Pos2,
    planet: Body,
    viewpoint: Viewpoint,
    jd: f64,
    app: &Appearance,
    system: &MoonSystem,
    guests: &[GuestBody],
    comets: &[FieldComet],
    stars: &[star_catalog::ProjectedStar],
    center: egui::Pos2,
    sign: f32,
    scale: f64,
    star_fov: f32,
    store: &CometStore,
) -> Option<crate::star_info::InfoBubble> {
    let sky_pos = |east: f64, north: f64| {
        center
            + egui::vec2(
                sign * east as f32 * scale as f32,
                sign * north as f32 * scale as f32,
            )
    };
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

    for guest in guests.iter().filter(|g| g.distance_au < app.distance_au) {
        let at = sky_pos(guest.east_arcsec, guest.north_arcsec);
        let radius = ((guest.diameter_arcsec * scale) as f32 * 0.5).max(9.0);
        consider(
            &mut best,
            3,
            at,
            radius,
            crate::star_info::from_body(guest.body, jd, viewpoint, at, false),
        );
    }
    for comet in comets.iter().filter(|c| c.distance_au < app.distance_au) {
        let at = sky_pos(comet.east_arcsec, comet.north_arcsec);
        consider(
            &mut best,
            3,
            at,
            12.0,
            comet_bubble(store, comet, jd, viewpoint.as_body(), at),
        );
    }
    for moon in system.moons.iter().filter(|m| !m.hidden) {
        let at = sky_pos(moon.east_arcsec, moon.north_arcsec);
        let radius = ((moon.diameter_arcsec * scale) as f32 * 0.5).max(8.0);
        consider(
            &mut best,
            2,
            at,
            radius,
            crate::star_info::from_natural_moon(moon, planet, at),
        );
    }
    let disk_r = ((app.eq_diameter_arcsec * scale) as f32 * 0.5).max(9.0);
    consider(
        &mut best,
        2,
        center,
        disk_r,
        crate::star_info::from_appearance(planet, jd, app, center, false),
    );
    for guest in guests.iter().filter(|g| g.distance_au >= app.distance_au) {
        let at = sky_pos(guest.east_arcsec, guest.north_arcsec);
        let radius = ((guest.diameter_arcsec * scale) as f32 * 0.5).max(9.0);
        consider(
            &mut best,
            1,
            at,
            radius,
            crate::star_info::from_body(guest.body, jd, viewpoint, at, false),
        );
    }
    for comet in comets.iter().filter(|c| c.distance_au >= app.distance_au) {
        let at = sky_pos(comet.east_arcsec, comet.north_arcsec);
        consider(
            &mut best,
            1,
            at,
            12.0,
            comet_bubble(store, comet, jd, viewpoint.as_body(), at),
        );
    }
    if let Some((_, _, bubble)) = best {
        return Some(bubble);
    }
    crate::star_info::hover_star(pointer, stars, center, sign, sign, scale, star_fov)
}

fn comet_bubble(
    store: &CometStore,
    comet: &FieldComet,
    jd: f64,
    observer: Body,
    at: egui::Pos2,
) -> crate::star_info::InfoBubble {
    if let Ok(guard) = store.lock() {
        if let CatalogStatus::Ready(list) = &*guard {
            if let Some(full) = list.iter().find(|c| c.designation == comet.designation) {
                return crate::star_info::from_comet(full, jd, observer, at);
            }
        }
    }
    let _ = jd;
    crate::star_info::InfoBubble {
        title: comet.name.clone(),
        lines: vec![
            format!("Désignation  {}", comet.designation),
            format!(
                "Magnitude estimée  {}",
                crate::star_info::fr_num(comet.magnitude, 1)
            ),
            format!("Δ  {} UA", crate::star_info::fr_num(comet.distance_au, 3)),
        ],
        swatch: Some(egui::Color32::from_rgb(180, 220, 255)),
        swatch_note: None,
        anchor: at,
    }
}

fn sky_offset(los: Vec3, dir: Vec3) -> Option<(f64, f64)> {
    let dir = dir.normalized();
    let ra = dir.y.atan2(dir.x);
    let dec = dir.z.clamp(-1.0, 1.0).asin();
    star_catalog::project_star(los, ra, dec)
}

fn paint_guests(
    sprites: &StarSprites,
    disks: &GuestDisks,
    painter: &egui::Painter,
    center: egui::Pos2,
    sign: f32,
    scale: f64,
    guests: &[GuestBody],
    planet_distance_au: f64,
    behind: bool,
    star_fov: f32,
    mag_limit: f64,
) {
    for guest in guests {
        let farther = guest.distance_au >= planet_distance_au;
        if farther != behind {
            continue;
        }
        let at = center
            + egui::vec2(
                sign * guest.east_arcsec as f32 * scale as f32,
                sign * guest.north_arcsec as f32 * scale as f32,
            );
        let diam_pts = (guest.diameter_arcsec * scale) as f32;
        if diam_pts >= telescope_optics::DISK_VISIBLE_PTS {
            if let Some(cached) = disks.cache.get(&guest.body) {
                let [w, h] = cached.texture.size();
                let radius_px = cached.key.radius_px.max(1) as f32;
                let radius_pts = diam_pts * 0.5;
                let display = egui::vec2(
                    w as f32 * radius_pts / radius_px,
                    h as f32 * radius_pts / radius_px,
                );
                painter.image(
                    cached.texture.id(),
                    egui::Rect::from_center_size(at, display),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                continue;
            }
        }
        let [r, g, b] = guest.body.albedo();
        star_draw::paint_point_eyepiece(
            sprites,
            painter,
            at,
            guest.magnitude as f32,
            egui::Color32::from_rgb(r, g, b),
            mag_limit.max(16.0),
            star_fov,
            if guest.body == Body::Moon {
                parametres_visuels::FACTEUR_LUMINOSITE_LUNE_HORS_ECRAN_LUNE
            } else {
                parametres_visuels::FACTEUR_LUMINOSITE_PLANETES
            },
            telescope_optics::DEFAULT_APERTURE_MM as f32,
        );
    }
}

fn guest_body_id(body: Body) -> u64 {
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

fn planet_disk_light(magnitude: f64) -> f32 {
    parametres_visuels::lumiere_planete(telescope_optics::planet_layer_gain(
        magnitude,
        telescope_optics::EYE_PUPIL_MM,
    ))
}

fn guest_disk_light(body: Body, magnitude: f64) -> f32 {
    if body == Body::Moon {
        parametres_visuels::lumiere_lune_hors_ecran_lune(
            telescope_optics::planet_layer_gain(magnitude, telescope_optics::EYE_PUPIL_MM)
                .max(vision::NORMAL_MOON_LIGHT),
        )
    } else {
        planet_disk_light(magnitude)
    }
}

fn light_quant(light: f32) -> i32 {
    (light * 200.0).round() as i32
}

fn finish_planet(
    body: Body,
    north_up: &RgbaImage,
    rings_up: Option<&RgbaImage>,
    north_down: bool,
    magnitude: f64,
    radius_px: i32,
) -> egui::ColorImage {
    let mut color = vision::present_disk(north_up, north_down);
    vision::scale_disk(&mut color, planet_disk_light(magnitude));
    let radius = crate::disk::fitted_radius(
        f64::from(radius_px),
        bodies::outer_radius(body.ring_zones()),
        1000,
    );
    let mut image = if matches!(body, Body::Uranus | Body::Neptune) {
        crate::halo::pad_like(&color, radius)
    } else {
        crate::halo::apply(&color, radius)
    };
    if let Some(rings_up) = rings_up {
        let mut rings = vision::present_disk(rings_up, north_down);
        vision::scale_disk(&mut rings, planet_disk_light(magnitude));
        let padded = crate::halo::pad_like(&rings, radius);
        image = crate::halo::over(&image, &padded);
    }
    image
}

fn finish_guest(
    body: Body,
    north_up: &RgbaImage,
    north_down: bool,
    light_q: i32,
    radius_px: i32,
) -> egui::ColorImage {
    let light = light_q as f32 / 200.0;
    let mut color = vision::present_disk(north_up, north_down);
    vision::scale_disk(&mut color, light);
    if body == Body::Moon || !body.ring_zones().is_empty() {
        return color;
    }
    let radius = crate::disk::fitted_radius(
        f64::from(radius_px),
        bodies::outer_radius(body.ring_zones()),
        480,
    );
    crate::halo::apply(&color, radius)
}

/// Étoiles du champ, même portrait qu'à l'oculaire.
fn paint_field_stars(
    sprites: &StarSprites,
    painter: &egui::Painter,
    center: egui::Pos2,
    sign: f32,
    scale: f64,
    stars: &[star_catalog::ProjectedStar],
    mag_limit: f64,
    star_fov: f32,
) {
    if scale <= 0.0 || stars.is_empty() {
        return;
    }
    let scale = scale as f32;
    let mut order: Vec<usize> = (0..stars.len()).collect();
    order.sort_by(|&a, &b| stars[b].mag.total_cmp(&stars[a].mag));
    for index in order {
        let star = &stars[index];
        if f64::from(star.mag) > mag_limit {
            continue;
        }
        let pos = center
            + egui::vec2(
                sign * star.east_arcsec as f32 * scale,
                sign * star.north_arcsec as f32 * scale,
            );
        star_draw::paint_point_eyepiece(
            sprites,
            painter,
            pos,
            star.mag,
            star_catalog::color_for_bv(star.bv),
            mag_limit,
            star_fov,
            1.0,
            telescope_optics::DEFAULT_APERTURE_MM as f32,
        );
    }
}

/// Champ d'adaptation des étoiles : le champ réel donne le grossissement,
/// puis le même portrait que **Vues Télescopes**.
fn star_fov_for_field(field_deg: f32) -> f32 {
    let magnification =
        (star_draw::STAR_NAKED_FOV_DEG / field_deg.max(star_draw::MIN_ADAPT_FOV_DEG)).max(1.0);
    star_draw::telescope_fov_for_stars(magnification)
}

/// Champ vertical réel de la zone visible, en degrés.
fn field_fov_deg(sky_height: f32, px_per_arcsec: f64) -> f32 {
    if px_per_arcsec <= 1.0e-9 {
        return star_draw::MIN_ADAPT_FOV_DEG;
    }
    ((f64::from(sky_height) / px_per_arcsec) / 3_600.0) as f32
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jupiter_window_field_draws_a_magnitude_twelve_star() {
        // Callisto vers 600″, champ d'ouverture ≈ 0,4°.
        let field = field_fov_deg(700.0, 700.0 / 1_425.0);
        assert!((0.3..0.5).contains(&field), "champ {field}");
        let star_fov = star_fov_for_field(field);
        assert!(
            star_fov > 3.0 && star_fov < 8.0,
            "champ d'étoiles {star_fov}"
        );
        let ganymede = star_draw::compute_rc_mag(4.6, star_fov).expect("Ganymède");
        assert!(
            ganymede.radius > 6.0,
            "Ganymède trop petit : {}",
            ganymede.radius
        );
        let faint = star_draw::compute_rc_mag(12.0, star_fov).expect("magnitude 12");
        assert!(
            faint.radius < ganymede.radius,
            "magnitude 12 rayon {}",
            faint.radius
        );
        let jupiter = planet_disk_light(-2.4);
        let ganymede_disk = telescope_optics::disk_layer_gain(
            false,
            telescope_optics::disk_display_light(4.6, telescope_optics::EYE_PUPIL_MM),
        );
        assert!(
            jupiter > ganymede_disk + 0.8,
            "Jupiter {jupiter} Ganymède {ganymede_disk}"
        );
    }

    #[test]
    fn titan_is_drawn_in_the_saturn_window_field() {
        let star_fov = star_fov_for_field(0.4);
        assert!(star_draw::compute_rc_mag(8.4, star_fov).is_some());
        assert!(star_draw::compute_rc_mag(12.0, star_fov).is_some());
    }
}
