// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-09        *
// ***************************************************
//! La Lune seule, aussi grande que le cadre, à l'instant partagé.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::RgbaImage;

use crate::animation;
use crate::bodies::{self, Body, HeightMap};
use crate::ephemerides_gen;
use crate::ephemeris::{self, Appearance, Vec3};
use crate::geolocation::{GeoStatus, GeoStore};
use crate::panel::Panel;
use crate::parametres_visuels;
use crate::raster_pump::{self, DiskJob, RasterPump};
use crate::star_catalog;
use crate::star_draw::{self, StarSprites};
use crate::state::{self, LabeledStar, Observation};
use crate::telescope_optics;
use crate::view_keys;
use crate::vision;

const HEADER_H: f32 = 118.0;
const LABEL_H: f32 = 58.0;
/// Côté maximum du raster (zoom interactif).
const MAX_SIDE: i32 = 1400;
const SKY_GREEN: egui::Color32 = egui::Color32::from_rgb(40, 220, 80);
const LABEL: egui::Color32 = egui::Color32::from_rgb(235, 235, 240);
const DIM: egui::Color32 = egui::Color32::from_rgb(180, 190, 205);
/// Diamètre angulaire qui remplit le cadre : 35′.
const FRAME_ARCSEC: f64 = 35.0 * 60.0;
/// `1` est la taille à l'ouverture. Au-delà, le disque est déjà cadré : on grossit dedans.
const ZOOM_MIN: f64 = 1.0;
const ZOOM_MAX: f64 = 8.0;
const RADIUS_STEP: f64 = 32.0;
/// Attente après le dernier cran de zoom avant un nouveau DiskJob.
const ZOOM_RASTER_DEBOUNCE: Duration = Duration::from_millis(180);
/// La molette est encore « en train » tant qu'un cran arrive dans ce délai.
const WHEEL_SETTLE: Duration = Duration::from_millis(280);
const RESET_ZOOM: &str = "Grossissement par défaut";

pub struct MoonPanel {
    geo: GeoStore,
    /// Cible de la molette. L'image n'y passe qu'une fois le raster prêt.
    zoom: f64,
    /// Grossissement réellement affiché (texture inchangée pendant la molette).
    shown_zoom: f64,
    /// Dernier cran de molette. `None` : pas d'aperçu en cours.
    wheel_at: Option<Instant>,
    pan: egui::Vec2,
    map_stamp: Option<(u64, u64)>,
    map_loaded: bool,
    map: Option<Arc<RgbaImage>>,
    bump_stamp: Option<(u64, u64)>,
    bump_loaded: bool,
    bump: Option<Arc<HeightMap>>,
    raster: Option<Cached>,
    pump: RasterPump,
    requested: Option<(u64, RasterKey)>,
    /// Dernier `radius_px` pour lequel un job a été armé / envoyé.
    pending_radius: Option<i32>,
    /// Instant du dernier changement de rayon cible (debounce).
    zoom_dirty_at: Option<Instant>,
    sprites: StarSprites,
    sky_planets: SkyDisks,
}

const SKY_PLANETS: [Body; 7] = [
    Body::Mercury,
    Body::Venus,
    Body::Mars,
    Body::Jupiter,
    Body::Saturn,
    Body::Uranus,
    Body::Neptune,
];

struct SkyPlanet {
    body: Body,
    east_arcsec: f64,
    north_arcsec: f64,
    diameter_arcsec: f64,
    distance_au: f64,
    magnitude: f64,
}

struct SkyDisks {
    pump: RasterPump,
    maps: HashMap<Body, (Option<(u64, u64)>, Option<Arc<RgbaImage>>)>,
    cache: HashMap<Body, SkyCached>,
    requested: Option<(u64, HashMap<Body, SkyKey>)>,
}

#[derive(Clone, PartialEq, Eq)]
struct SkyKey {
    minute: i64,
    radius_px: i32,
    stamp: Option<(u64, u64)>,
    north_down: bool,
}

struct SkyCached {
    key: SkyKey,
    texture: egui::TextureHandle,
}

impl SkyDisks {
    fn new() -> Self {
        Self {
            pump: RasterPump::new(),
            maps: HashMap::new(),
            cache: HashMap::new(),
            requested: None,
        }
    }
}

impl MoonPanel {
    pub fn new(geo: GeoStore) -> Self {
        Self {
            geo,
            zoom: 1.0,
            shown_zoom: 1.0,
            wheel_at: None,
            pan: egui::Vec2::ZERO,
            map_stamp: None,
            map_loaded: false,
            map: None,
            bump_stamp: None,
            bump_loaded: false,
            bump: None,
            raster: None,
            pump: RasterPump::new(),
            requested: None,
            pending_radius: None,
            zoom_dirty_at: None,
            sprites: StarSprites::new(),
            sky_planets: SkyDisks::new(),
        }
    }
}

struct Cached {
    key: RasterKey,
    north_down: bool,
    north_up: RgbaImage,
    texture: egui::TextureHandle,
}

#[derive(Clone, PartialEq, Eq)]
struct RasterKey {
    minute: i64,
    radius_px: i32,
    stamp: Option<(u64, u64)>,
    bump: Option<(u64, u64)>,
    /// Trait bleu de l'axe du pôle.
    axis: bool,
}

impl Panel for MoonPanel {
    fn id(&self) -> &'static str {
        "moon"
    }

    fn label(&self) -> &'static str {
        "Lune"
    }

    fn ui(&mut self, ui: &mut egui::Ui, observation: &mut Observation) {
        let full = ui.available_rect_before_wrap();
        if full.width() < 200.0 || full.height() < 240.0 {
            return;
        }
        ui.allocate_rect(full, egui::Sense::hover());

        let content = animation::content_rect(full);
        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&chrono::Utc));
        let app = ephemeris::appearance(Body::Moon, jd);
        let painter = ui.painter().clone();
        paint_header(&painter, full, observation);

        let room = image_room(content);
        let hover = ui.interact(
            room,
            ui.scope_id().with("moon-zoom"),
            egui::Sense::click_and_drag(),
        );
        let wheeled = magnify(ui, hover.hovered(), &mut self.zoom, ZOOM_MAX);
        if wheeled {
            self.wheel_at = Some(Instant::now());
        }
        if hover.dragged_by(egui::PointerButton::Primary) {
            self.pan += hover.drag_delta();
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if hover.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let keys = view_keys::read(ui);
        if keys.any() {
            if view_keys::apply_zoom(keys, &mut self.zoom, ZOOM_MIN, ZOOM_MAX) {
                self.wheel_at = Some(Instant::now());
            }
            self.pan += keys.pan_px_at(self.zoom);
        }

        ui.put(
            egui::Rect::from_min_size(
                egui::pos2(full.left() + 16.0, full.top() + 86.0),
                egui::vec2(168.0, 22.0),
            ),
            egui::Checkbox::new(&mut observation.north_down, "Nord vers le bas"),
        );
        ui.put(
            egui::Rect::from_min_size(
                egui::pos2(full.left() + 188.0, full.top() + 86.0),
                egui::vec2(140.0, 22.0),
            ),
            egui::Checkbox::new(&mut observation.show_pole_axis, "Axe du pôle"),
        );
        ui.put(
            egui::Rect::from_min_size(
                egui::pos2(full.left() + 340.0, full.top() + 86.0),
                egui::vec2(150.0, 22.0),
            ),
            egui::Checkbox::new(&mut observation.show_faint_stars, "Étoiles faibles"),
        );
        if place_reset_button(ui, reset_zoom_rect(ui, full), &mut self.zoom, &mut self.pan) {
            self.shown_zoom = self.zoom;
            self.wheel_at = None;
        }

        let gesturing = wheel_gesture_active(self.wheel_at, Instant::now());
        if gesturing {
            ui.ctx().request_repaint_after(WHEEL_SETTLE);
        } else {
            self.wheel_at = None;
        }
        // Tant que la molette tourne, le raster reste sur l'image affichée.
        let raster_zoom = if gesturing {
            self.shown_zoom
        } else {
            self.zoom
        };

        let ppp = f64::from(ui.ctx().pixels_per_point());
        let ppp_f = ui.ctx().pixels_per_point();
        let side_px = f64::from(room.width().min(room.height())) * ppp;
        let base_radius = moon_radius_px(side_px, app.eq_diameter_arcsec);
        let radius_px = zoomed_radius_px(side_px, app.eq_diameter_arcsec, raster_zoom);
        let minute = (jd * 1440.0).round() as i64;
        let busy = self.sync(
            ui.ctx(),
            &app,
            minute,
            radius_px,
            observation.north_down,
            observation.show_pole_axis,
        );
        if busy {
            observation.waiting_for_image = true;
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
        // L'image ne change de taille qu'avec le raster de la cible, pas pendant la molette.
        if !gesturing {
            let want = zoomed_radius_px(side_px, app.eq_diameter_arcsec, self.zoom);
            if self
                .raster
                .as_ref()
                .is_some_and(|cached| cached.key.radius_px == want)
            {
                self.shown_zoom = self.zoom;
            }
        }
        let desired = f64::from(base_radius) * self.shown_zoom;
        let limb_pts = disk_radius_pts(base_radius, self.shown_zoom, ppp);
        let px_per_as = 2.0 * f64::from(limb_pts) / app.eq_diameter_arcsec.max(0.01);
        let display = self.raster.as_ref().map(|cached| {
            let [w, h] = cached.texture.size();
            let cached_radius = f64::from(cached.key.radius_px).max(1.0);
            let factor = (desired / cached_radius) as f32;
            egui::vec2(w as f32 / ppp_f * factor, h as f32 / ppp_f * factor)
        });
        if let Some(size) = display {
            self.pan = clamp_pan(room, size, self.pan);
        }
        let moon_center = room.center() + self.pan;
        // Occultations = topocentrique : aligner le fond d'étoiles sur la Lune vue du site.
        let site = self.geo.lock().ok().and_then(|g| match &*g {
            GeoStatus::Ready(site) => Some(site.clone()),
            _ => None,
        });
        let stars_los = site
            .as_ref()
            .and_then(|s| ephemerides_gen::topocentric_moon_dir(jd, s))
            .unwrap_or_else(|| -app.orientation.to_observer);
        self.sprites.ensure(ui.ctx());
        let field_stars = paint_moon_stars(
            ui.painter(),
            &self.sprites,
            room,
            moon_center,
            stars_los,
            px_per_as,
            observation.north_down,
            self.pan,
            observation.show_faint_stars,
            self.zoom,
        );
        let star_sign: f32 = if observation.north_down { 1.0 } else { -1.0 };
        let star_fov = star_draw::fov_for_magnification(self.zoom as f32);
        let sky = planets_near_moon(jd, stars_los, site.as_ref(), px_per_as, room, self.pan);
        let planets_busy = self.sky_planets.sync(
            ui.ctx(),
            &sky,
            jd,
            minute,
            px_per_as,
            ppp,
            observation.north_down,
        );
        if planets_busy {
            observation.waiting_for_image = true;
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
        paint_sky_planets(
            ui.painter(),
            &self.sprites,
            &self.sky_planets,
            room,
            moon_center,
            observation.north_down,
            px_per_as,
            &sky,
            app.distance_au,
            true,
            self.zoom,
        );
        // Marqueur derrière la Lune (occultation) ; le nom est redessiné après le disque.
        let labeled = observation.labeled_star.clone();
        if let Some(star) = labeled.as_ref() {
            paint_labeled_star_marker(
                ui.painter(),
                &self.sprites,
                room,
                moon_center,
                stars_los,
                px_per_as,
                observation.north_down,
                star,
                self.zoom,
            );
        }

        let image_rect = display.map(|size| egui::Rect::from_center_size(moon_center, size));
        if let (Some(cached), Some(image_rect)) = (self.raster.as_ref(), image_rect) {
            ui.painter().with_clip_rect(room).image(
                cached.texture.id(),
                image_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        paint_sky_planets(
            ui.painter(),
            &self.sprites,
            &self.sky_planets,
            room,
            moon_center,
            observation.north_down,
            px_per_as,
            &sky,
            app.distance_au,
            false,
            self.zoom,
        );
        if let Some(star) = labeled.as_ref() {
            paint_labeled_star_name(
                ui.painter(),
                room,
                moon_center,
                stars_los,
                px_per_as,
                observation.north_down,
                star,
                self.zoom,
            );
        }
        if (self.zoom - self.shown_zoom).abs() > 1.0e-3 {
            let radius = disk_radius_pts(base_radius, self.zoom, ppp);
            paint_zoom_ring(ui.painter(), room, room.center() + self.pan, radius);
        }
        paint_labels(&painter, content, &app);
        // Pas de pastille pendant l'animation / les pas : on garde l'image précédente.
        if busy && self.raster.is_none() {
            raster_pump::paint_busy(ui.painter(), content);
        }
        if let Some(pointer) = crate::star_info::hover_pointer(&hover) {
            if let Some(bubble) = moon_hover_info(
                pointer,
                image_rect,
                &sky,
                moon_center,
                observation.north_down,
                px_per_as,
                app.distance_au,
                jd,
                &app,
                &field_stars,
                star_sign,
                star_fov,
                site.as_ref(),
            ) {
                crate::star_info::show_hover(ui, &bubble);
            }
        }
        animation::bar(ui, observation, full);
    }
}

impl MoonPanel {
    fn sync(
        &mut self,
        ctx: &egui::Context,
        app: &Appearance,
        minute: i64,
        radius_px: i32,
        north_down: bool,
        show_axis: bool,
    ) -> bool {
        for done in self.pump.poll() {
            let Some((token, key)) = self.requested.clone() else {
                continue;
            };
            if done.token == token && key.axis == show_axis {
                self.map = done.loaded_texture.clone();
                self.map_stamp = key.stamp;
                self.map_loaded = true;
                self.bump = done.loaded_bump.clone();
                self.bump_stamp = key.bump;
                self.bump_loaded = true;
                self.install(ctx, key, north_down, done.image);
            }
        }

        let stamp = bodies::texture_stamp(Body::Moon);
        let bump_stamp = bodies::bump_stamp(Body::Moon);
        let key = RasterKey {
            minute,
            radius_px,
            stamp,
            bump: bump_stamp,
            axis: show_axis,
        };
        if let Some(cached) = &mut self.raster {
            if cached.key == key {
                self.zoom_dirty_at = None;
                self.pending_radius = None;
                if cached.north_down != north_down {
                    let color = finish_moon(&cached.north_up, north_down);
                    cached.texture.set(color, egui::TextureOptions::LINEAR);
                    cached.north_down = north_down;
                }
                return false;
            }
        }

        // Debounce uniquement si seul le rayon change (molette) et qu'un
        // raster existe déjà : le scale affiche tout de suite.
        let zoom_only = self.raster.as_ref().is_some_and(|c| {
            c.key.minute == key.minute
                && c.key.stamp == key.stamp
                && c.key.bump == key.bump
                && c.key.axis == key.axis
                && c.key.radius_px != key.radius_px
        });
        if zoom_only {
            if self.pending_radius != Some(radius_px) {
                self.zoom_dirty_at = Some(Instant::now());
                self.pending_radius = Some(radius_px);
            }
            let settle = self
                .zoom_dirty_at
                .is_none_or(|t| t.elapsed() >= ZOOM_RASTER_DEBOUNCE);
            if !settle {
                ctx.request_repaint_after(ZOOM_RASTER_DEBOUNCE);
                return self.requested.is_some();
            }
        } else {
            self.zoom_dirty_at = None;
            self.pending_radius = None;
        }

        let already = self
            .requested
            .as_ref()
            .is_some_and(|(_, requested)| requested == &key);
        if !already {
            let token = self.pump.bump_token();
            let texture_ready = self.map_loaded && self.map_stamp == stamp;
            let bump_ready = self.bump_loaded && self.bump_stamp == bump_stamp;
            let texture = if texture_ready {
                self.map.clone()
            } else {
                None
            };
            let bump = if bump_ready { self.bump.clone() } else { None };
            let texture_path = if texture_ready {
                None
            } else {
                bodies::texture_file(Body::Moon)
            };
            let bump_path = if bump_ready {
                None
            } else {
                bodies::bump_file(Body::Moon)
            };
            self.pump.submit(DiskJob {
                token,
                id: 0,
                orientation: app.orientation,
                flattening: app.flattening,
                albedo: Body::Moon.albedo(),
                texture,
                texture_path,
                lon_offset_turns: Body::Moon.texture_lon_offset(),
                bump,
                bump_path,
                rings: &[],
                draw_axis: show_axis,
                look: crate::disk::look_for(Body::Moon, minute as f64 / 1440.0, app.illuminated),
                radius_px: f64::from(radius_px),
                max_side: MAX_SIDE,
                split_rings: false,
            });
            self.requested = Some((token, key));
            self.zoom_dirty_at = None;
        }
        true
    }

    fn install(
        &mut self,
        ctx: &egui::Context,
        key: RasterKey,
        north_down: bool,
        north_up: RgbaImage,
    ) {
        let color = finish_moon(&north_up, north_down);
        if let Some(cached) = &mut self.raster {
            cached.texture.set(color, egui::TextureOptions::LINEAR);
            cached.key = key;
            cached.north_down = north_down;
            cached.north_up = north_up;
        } else {
            let texture = ctx.load_texture("moon-disk", color, egui::TextureOptions::LINEAR);
            self.raster = Some(Cached {
                key,
                north_down,
                north_up,
                texture,
            });
        }
    }
}

impl SkyDisks {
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
        planets: &[SkyPlanet],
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
            let Some((body, key)) = keys.iter().find(|(body, _)| sky_body_id(**body) == done.id)
            else {
                continue;
            };
            let mut color = vision::present_disk(&done.image, north_down);
            vision::scale_disk(
                &mut color,
                parametres_visuels::lumiere_planete(vision::NORMAL_PLANET_LIGHT),
            );
            if let Some(cached) = self.cache.get_mut(body) {
                cached.texture.set(color, egui::TextureOptions::LINEAR);
                cached.key = key.clone();
            } else {
                let texture = ctx.load_texture(
                    format!("moon-sky-{}", body.file_stem()),
                    color,
                    egui::TextureOptions::LINEAR,
                );
                self.cache.insert(
                    *body,
                    SkyCached {
                        key: key.clone(),
                        texture,
                    },
                );
            }
        }

        let mut missing = Vec::new();
        for planet in planets {
            let diam_pts = (planet.diameter_arcsec * px_per_arcsec) as f32;
            if diam_pts < telescope_optics::DISK_VISIBLE_PTS {
                continue;
            }
            let radius_px = ((f64::from(diam_pts) * 0.5 * ppp).round() as i32).clamp(4, 240);
            let key = SkyKey {
                minute,
                radius_px,
                stamp: bodies::texture_stamp(planet.body),
                north_down,
            };
            if self
                .cache
                .get(&planet.body)
                .is_some_and(|cached| cached.key == key)
            {
                continue;
            }
            missing.push((planet.body, key));
        }
        if missing.is_empty() {
            return false;
        }
        let already = self.requested.as_ref().is_some_and(|(_, keys)| {
            missing
                .iter()
                .all(|(body, key)| keys.get(body) == Some(key))
        });
        if !already {
            let token = self.pump.bump_token();
            let mut keys = HashMap::new();
            for (body, key) in &missing {
                let app = ephemeris::appearance(*body, jd);
                let texture = self.map_for(*body, key.stamp);
                keys.insert(*body, key.clone());
                self.pump.submit(DiskJob {
                    token,
                    id: sky_body_id(*body),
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
                    look: crate::disk::look_for(*body, jd, app.illuminated),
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

fn sky_body_id(body: Body) -> u64 {
    match body {
        Body::Mercury => 0,
        Body::Venus => 1,
        Body::Mars => 2,
        Body::Jupiter => 3,
        Body::Saturn => 4,
        Body::Uranus => 5,
        Body::Neptune => 6,
        Body::Earth => 8,
        Body::Moon => 7,
    }
}

fn finish_moon(north_up: &RgbaImage, north_down: bool) -> egui::ColorImage {
    let mut color = vision::present_disk(north_up, north_down);
    vision::scale_disk(&mut color, vision::NORMAL_MOON_LIGHT);
    color
}

fn moon_radius_px(room_side_px: f64, diameter_arcsec: f64) -> i32 {
    let span = (diameter_arcsec / FRAME_ARCSEC).clamp(0.05, 1.0);
    (room_side_px * 0.5 / Body::Moon.canvas_extent() * span)
        .round()
        .max(1.0) as i32
}

/// Rayon demandé au raster. À `zoom = 1` c'est le rayon d'ouverture, sans quantification,
/// pour que le premier dessin reste celui d'aujourd'hui. Au-delà, pas de 32 px, plafonné
/// au côté `MAX_SIDE`.
fn zoomed_radius_px(room_side_px: f64, diameter_arcsec: f64, zoom: f64) -> i32 {
    let base = moon_radius_px(room_side_px, diameter_arcsec);
    let zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
    if zoom <= 1.0 + 1e-9 {
        return base;
    }
    quantize_radius(f64::from(base) * zoom).min(max_disk_radius())
}

fn quantize_radius(radius_px: f64) -> i32 {
    ((radius_px / RADIUS_STEP).round().max(1.0) as i32) * RADIUS_STEP as i32
}

fn max_disk_radius() -> i32 {
    let mut lo = 1;
    let mut hi = MAX_SIDE;
    let mut best = 1;
    while lo <= hi {
        let mid = (lo + hi) / 2;
        if disk_fits(mid) {
            best = mid;
            lo = mid + 1;
        } else {
            hi = mid - 1;
        }
    }
    best
}

fn disk_fits(radius_px: i32) -> bool {
    let extent = Body::Moon.canvas_extent();
    let eq = f64::from(radius_px).max(0.75);
    let half = (eq * extent).ceil() as i32 + 1;
    half * 2 + 1 <= MAX_SIDE
}

fn magnify(ui: &egui::Ui, hovered: bool, zoom: &mut f64, zoom_max: f64) -> bool {
    if !hovered {
        return false;
    }
    let before = *zoom;
    let wheel = ui.input(|i| i.zoom_delta());
    if (wheel - 1.0).abs() > 0.001 {
        *zoom = (*zoom * f64::from(wheel)).clamp(ZOOM_MIN, zoom_max);
    }
    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
    if scroll.abs() > 0.0 {
        let factor = (1.0 + f64::from(scroll) * 0.001_2).clamp(0.75, 1.3);
        *zoom = (*zoom * factor).clamp(ZOOM_MIN, zoom_max);
    }
    (*zoom - before).abs() > 1.0e-6
}

fn wheel_gesture_active(last_wheel: Option<Instant>, now: Instant) -> bool {
    last_wheel.is_some_and(|t| now.saturating_duration_since(t) < WHEEL_SETTLE)
}

/// Rayon du limbe à l'écran, en points, pour le zoom `zoom`.
fn disk_radius_pts(base_radius_px: i32, zoom: f64, pixels_per_point: f64) -> f32 {
    (f64::from(base_radius_px).max(1.0) * zoom / pixels_per_point.max(0.25)) as f32
}

fn paint_zoom_ring(painter: &egui::Painter, room: egui::Rect, center: egui::Pos2, radius: f32) {
    if radius < 1.0 {
        return;
    }
    let paint = painter.with_clip_rect(room);
    paint.circle_stroke(
        center,
        radius,
        egui::Stroke::new(4.0, egui::Color32::from_black_alpha(170)),
    );
    paint.circle_stroke(center, radius, egui::Stroke::new(2.0, SKY_GREEN));
}

fn reset_zoom_rect(ui: &egui::Ui, full: egui::Rect) -> egui::Rect {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(RESET_ZOOM.to_owned(), font, egui::Color32::WHITE);
    let pad = ui.spacing().button_padding;
    let size = galley.size() + pad * 2.0;
    egui::Rect::from_min_size(
        egui::pos2(full.right() - 16.0 - size.x, full.top() + 86.0),
        egui::vec2(size.x, size.y.max(22.0)),
    )
}

fn place_reset_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    zoom: &mut f64,
    pan: &mut egui::Vec2,
) -> bool {
    let mut clicked = false;
    let enabled = (*zoom - 1.0).abs() > 1.0e-3 || pan.length_sq() > 1.0e-6;
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            if ui
                .add_sized(rect.size(), egui::Button::new(RESET_ZOOM))
                .clicked()
            {
                *zoom = 1.0;
                *pan = egui::Vec2::ZERO;
                clicked = true;
            }
        });
    });
    clicked
}

/// Borne le pan pour qu'une partie du disque reste visible dans `room`.
fn clamp_pan(room: egui::Rect, display: egui::Vec2, pan: egui::Vec2) -> egui::Vec2 {
    let max_x = ((display.x - room.width()) * 0.5).max(0.0);
    let max_y = ((display.y - room.height()) * 0.5).max(0.0);
    egui::vec2(pan.x.clamp(-max_x, max_x), pan.y.clamp(-max_y, max_y))
}

fn image_room(full: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(full.left() + 12.0, full.top() + HEADER_H),
        egui::pos2(full.right() - 12.0, full.bottom() - LABEL_H - 8.0),
    )
}

/// Fond d'étoiles derrière la Lune, à l'échelle angulaire du limbe affiché.
fn paint_moon_stars(
    painter: &egui::Painter,
    sprites: &StarSprites,
    room: egui::Rect,
    center: egui::Pos2,
    los: Vec3,
    px_per_arcsec: f64,
    north_down: bool,
    pan: egui::Vec2,
    faint: bool,
    zoom: f64,
) -> Vec<star_catalog::ProjectedStar> {
    if room.width() < 8.0 || room.height() < 8.0 || px_per_arcsec <= 0.0 {
        return Vec::new();
    }
    let clip = painter.with_clip_rect(room);
    clip.rect_filled(room, 0.0, egui::Color32::BLACK);
    let sign: f32 = if north_down { 1.0 } else { -1.0 };
    let pan_east = f64::from(pan.x.abs()) / px_per_arcsec;
    let pan_north = f64::from(pan.y.abs()) / px_per_arcsec;
    let half_field = star_catalog::half_field_from_rect(room, px_per_arcsec, pan_east, pan_north);
    let field_stars = star_catalog::stars_in_fov_view(los, half_field, faint);
    star_draw::paint_projected(
        sprites,
        &clip,
        center,
        sign,
        sign,
        px_per_arcsec,
        &field_stars,
        star_draw::catalog_limit(faint),
        star_draw::fov_for_magnification(zoom as f32),
    );
    field_stars
}

fn planets_near_moon(
    jd: f64,
    los: Vec3,
    site: Option<&crate::geolocation::ObserverSite>,
    px_per_arcsec: f64,
    room: egui::Rect,
    pan: egui::Vec2,
) -> Vec<SkyPlanet> {
    if px_per_arcsec <= 0.0 {
        return Vec::new();
    }
    let pan_east = f64::from(pan.x.abs()) / px_per_arcsec;
    let pan_north = f64::from(pan.y.abs()) / px_per_arcsec;
    let half_field = star_catalog::half_field_from_rect(room, px_per_arcsec, pan_east, pan_north);
    let mut out = Vec::new();
    for body in SKY_PLANETS {
        let app = ephemeris::appearance(body, jd);
        let (east, north, diameter) = if let Some(site) = site {
            let Some(view) = ephemerides_gen::pair_sky_view(jd, site, Body::Moon, body) else {
                continue;
            };
            (view.east_arcsec, view.north_arcsec, view.diam_b_arcsec)
        } else {
            let Some((east, north)) = sky_offset(los, -app.orientation.to_observer) else {
                continue;
            };
            (east, north, app.eq_diameter_arcsec)
        };
        let reach = half_field + diameter;
        if east.hypot(north) > reach {
            continue;
        }
        out.push(SkyPlanet {
            body,
            east_arcsec: east,
            north_arcsec: north,
            diameter_arcsec: diameter,
            distance_au: app.distance_au,
            magnitude: vision::body_magnitude(body, jd, &app),
        });
    }
    out
}

fn sky_offset(los: Vec3, dir: Vec3) -> Option<(f64, f64)> {
    let dir = dir.normalized();
    let ra = dir.y.atan2(dir.x);
    let dec = dir.z.clamp(-1.0, 1.0).asin();
    star_catalog::project_star(los, ra, dec)
}

fn paint_sky_planets(
    painter: &egui::Painter,
    sprites: &StarSprites,
    disks: &SkyDisks,
    room: egui::Rect,
    center: egui::Pos2,
    north_down: bool,
    px_per_arcsec: f64,
    planets: &[SkyPlanet],
    moon_distance_au: f64,
    behind_moon: bool,
    zoom: f64,
) {
    let clip = painter.with_clip_rect(room);
    let sign: f32 = if north_down { 1.0 } else { -1.0 };
    for planet in planets {
        let farther = planet.distance_au >= moon_distance_au;
        if farther != behind_moon {
            continue;
        }
        let at = center
            + egui::vec2(
                sign * planet.east_arcsec as f32 * px_per_arcsec as f32,
                sign * planet.north_arcsec as f32 * px_per_arcsec as f32,
            );
        let diam_pts = (planet.diameter_arcsec * px_per_arcsec) as f32;
        if diam_pts >= telescope_optics::DISK_VISIBLE_PTS {
            if let Some(cached) = disks.cache.get(&planet.body) {
                let [w, h] = cached.texture.size();
                let radius_px = cached.key.radius_px.max(1) as f32;
                let radius_pts = diam_pts * 0.5;
                let display = egui::vec2(
                    w as f32 * radius_pts / radius_px,
                    h as f32 * radius_pts / radius_px,
                );
                clip.image(
                    cached.texture.id(),
                    egui::Rect::from_center_size(at, display),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                continue;
            }
        }
        let [r, g, b] = planet.body.albedo();
        star_draw::paint_point(
            sprites,
            &clip,
            at,
            planet.magnitude as f32,
            egui::Color32::from_rgb(r, g, b),
            12.0,
            star_draw::fov_for_magnification(zoom as f32),
            parametres_visuels::FACTEUR_LUMINOSITE_PLANETES,
        );
    }
}

fn labeled_star_screen_pos(
    center: egui::Pos2,
    los: Vec3,
    px_per_arcsec: f64,
    north_down: bool,
    star: &LabeledStar,
    zoom: f64,
) -> Option<(egui::Pos2, f32)> {
    if px_per_arcsec <= 0.0 {
        return None;
    }
    let (east_as, north_as) = star_catalog::project_star(los, star.ra, star.dec)?;
    let sign: f32 = if north_down { 1.0 } else { -1.0 };
    let scale = px_per_arcsec as f32;
    let pos = center
        + egui::vec2(
            sign * east_as as f32 * scale,
            sign * north_as as f32 * scale,
        );
    let fov = star_draw::fov_for_magnification(zoom as f32);
    let radius = star_draw::display_radius(star.mag, fov).max(3.5);
    Some((pos, radius))
}

/// Point / halo derrière le disque lunaire.
fn paint_labeled_star_marker(
    painter: &egui::Painter,
    sprites: &StarSprites,
    room: egui::Rect,
    center: egui::Pos2,
    los: Vec3,
    px_per_arcsec: f64,
    north_down: bool,
    star: &LabeledStar,
    zoom: f64,
) {
    let Some((pos, radius)) =
        labeled_star_screen_pos(center, los, px_per_arcsec, north_down, star, zoom)
    else {
        return;
    };
    let clip = painter.with_clip_rect(room);
    clip.circle_filled(
        pos,
        radius * 2.4,
        egui::Color32::from_rgba_unmultiplied(40, 220, 80, 70),
    );
    star_draw::paint_point(
        sprites,
        &clip,
        pos,
        star.mag,
        star_catalog::color_for_bv(star.bv),
        12.0,
        star_draw::fov_for_magnification(zoom as f32),
        1.0,
    );
    clip.circle_stroke(pos, radius + 1.5, egui::Stroke::new(1.5, SKY_GREEN));
}

/// Nom au-dessus de l'étoile, redessiné après la Lune pour rester lisible.
fn paint_labeled_star_name(
    painter: &egui::Painter,
    room: egui::Rect,
    center: egui::Pos2,
    los: Vec3,
    px_per_arcsec: f64,
    north_down: bool,
    star: &LabeledStar,
    zoom: f64,
) {
    let Some((pos, radius)) =
        labeled_star_screen_pos(center, los, px_per_arcsec, north_down, star, zoom)
    else {
        return;
    };
    let clip = painter.with_clip_rect(room);
    let label_pos = egui::pos2(pos.x, pos.y - radius - 8.0);
    clip.text(
        label_pos + egui::vec2(1.0, 1.0),
        egui::Align2::CENTER_BOTTOM,
        &star.label,
        egui::FontId::proportional(15.0),
        egui::Color32::from_black_alpha(180),
    );
    clip.text(
        label_pos,
        egui::Align2::CENTER_BOTTOM,
        &star.label,
        egui::FontId::proportional(15.0),
        SKY_GREEN,
    );
}

fn paint_header(painter: &egui::Painter, full: egui::Rect, observation: &Observation) {
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 12.0),
        egui::Align2::LEFT_TOP,
        "La Lune",
        egui::FontId::proportional(22.0),
        SKY_GREEN,
    );
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 42.0),
        egui::Align2::LEFT_TOP,
        format!("{}  ·  heure locale", state::format_local(observation.when)),
        egui::FontId::proportional(16.0),
        LABEL,
    );
    let subtitle = if observation.north_down {
        "Telle que vue dans un télescope, le Nord vers le bas. Cercle vert à la molette ou W/S, image à l'arrêt. A/D déplacent."
    } else {
        "Telle que vue avec le Nord vers le haut. Cercle vert à la molette ou W/S, image à l'arrêt. A/D déplacent."
    };
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 64.0),
        egui::Align2::LEFT_TOP,
        subtitle,
        egui::FontId::proportional(14.0),
        DIM,
    );
}

fn paint_labels(painter: &egui::Painter, full: egui::Rect, app: &Appearance) {
    let x = full.center().x;
    let y = full.bottom() - LABEL_H;
    let arcmin = app.eq_diameter_arcsec / 60.0;
    painter.text(
        egui::pos2(x, y),
        egui::Align2::CENTER_TOP,
        "Lune",
        egui::FontId::proportional(16.0),
        LABEL,
    );
    painter.text(
        egui::pos2(x, y + 18.0),
        egui::Align2::CENTER_TOP,
        format!("{}′", fr_num(arcmin, 1)),
        egui::FontId::proportional(14.0),
        LABEL,
    );
    let percent = (app.illuminated * 100.0).round() as i32;
    painter.text(
        egui::pos2(x, y + 36.0),
        egui::Align2::CENTER_TOP,
        format!("{percent} %"),
        egui::FontId::proportional(13.0),
        DIM,
    );
}

fn moon_hover_info(
    pointer: egui::Pos2,
    image_rect: Option<egui::Rect>,
    planets: &[SkyPlanet],
    moon_center: egui::Pos2,
    north_down: bool,
    px_per_as: f64,
    moon_distance_au: f64,
    jd: f64,
    app: &Appearance,
    stars: &[star_catalog::ProjectedStar],
    star_sign: f32,
    star_fov: f32,
    site: Option<&crate::geolocation::ObserverSite>,
) -> Option<crate::star_info::InfoBubble> {
    let sign: f32 = if north_down { 1.0 } else { -1.0 };
    let mut best_front: Option<(f32, crate::star_info::InfoBubble)> = None;
    for planet in planets {
        if planet.distance_au >= moon_distance_au {
            continue;
        }
        let at = moon_center
            + egui::vec2(
                sign * planet.east_arcsec as f32 * px_per_as as f32,
                sign * planet.north_arcsec as f32 * px_per_as as f32,
            );
        let radius = ((planet.diameter_arcsec * px_per_as) as f32 * 0.5).max(9.0);
        let dist = pointer.distance(at);
        if dist <= radius {
            let bubble = crate::star_info::from_body(
                planet.body,
                jd,
                crate::state::Viewpoint::Earth,
                at,
                false,
            );
            if best_front.as_ref().is_none_or(|(d, _)| dist < *d) {
                best_front = Some((dist, bubble));
            }
        }
    }
    if let Some((_, bubble)) = best_front {
        return Some(bubble);
    }
    if image_rect.is_some_and(|rect| rect.contains(pointer)) {
        let mut bubble = crate::star_info::from_appearance(Body::Moon, jd, app, pointer, false);
        if let Some(site) = site {
            if let Some((ra, dec, _)) = ephemerides_gen::body_topocentric(jd, site, Body::Moon) {
                let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
                bubble = crate::star_info::with_horizontal(bubble, az, alt);
            }
        }
        return Some(bubble);
    }
    for planet in planets {
        if planet.distance_au < moon_distance_au {
            continue;
        }
        let at = moon_center
            + egui::vec2(
                sign * planet.east_arcsec as f32 * px_per_as as f32,
                sign * planet.north_arcsec as f32 * px_per_as as f32,
            );
        let radius = ((planet.diameter_arcsec * px_per_as) as f32 * 0.5).max(9.0);
        if pointer.distance(at) <= radius {
            return Some(crate::star_info::from_body(
                planet.body,
                jd,
                crate::state::Viewpoint::Earth,
                at,
                false,
            ));
        }
    }
    crate::star_info::hover_star(
        pointer, stars, moon_center, star_sign, star_sign, px_per_as, star_fov,
    )
}

fn fr_num(value: f64, digits: usize) -> String {
    format!("{:.*}", digits, value).replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_35_arcmin_moon_fills_the_frame() {
        let room = 1_220.0;
        let full = (room * 0.5 / Body::Moon.canvas_extent()).round() as i32;
        assert_eq!(moon_radius_px(room, FRAME_ARCSEC), full);
    }

    #[test]
    fn radius_follows_the_angular_diameter() {
        let room = 1_220.0;
        let full = moon_radius_px(room, FRAME_ARCSEC) as f64;
        let near = moon_radius_px(room, 1_980.0);
        let far = moon_radius_px(room, 1_740.0);
        assert!(near > far);
        assert_eq!(near, (full * 1_980.0 / FRAME_ARCSEC).round() as i32);
        assert_eq!(far, (full * 1_740.0 / FRAME_ARCSEC).round() as i32);
    }

    #[test]
    fn zoom_one_is_the_opening_radius_and_two_doubles_it_until_the_cap() {
        let room = 480.0;
        let base = moon_radius_px(room, FRAME_ARCSEC);
        assert_eq!(zoomed_radius_px(room, FRAME_ARCSEC, 1.0), base);
        assert_eq!(zoomed_radius_px(room, FRAME_ARCSEC, 0.25), base);
        let doubled = zoomed_radius_px(room, FRAME_ARCSEC, 2.0);
        assert!((f64::from(doubled) - f64::from(base) * 2.0).abs() <= RADIUS_STEP);
        assert!(doubled <= max_disk_radius());

        let wide = 4_000.0;
        let capped = zoomed_radius_px(wide, FRAME_ARCSEC, 8.0);
        assert_eq!(capped, max_disk_radius());
        assert!(disk_fits(capped));
        assert!(!disk_fits(capped + 1));
        assert!(
            (f64::from(capped) * Body::Moon.canvas_extent() * 2.0 + 2.0)
                <= f64::from(MAX_SIDE) + 1.0,
            "plafond {capped} vs MAX_SIDE {MAX_SIDE}"
        );
    }

    #[test]
    fn wheel_gesture_stays_active_until_the_settle_delay() {
        let now = Instant::now();
        assert!(!wheel_gesture_active(None, now));
        assert!(wheel_gesture_active(Some(now), now));
        let recent = now.checked_sub(Duration::from_millis(200)).unwrap();
        assert!(wheel_gesture_active(Some(recent), now));
        let idle = now.checked_sub(Duration::from_millis(400)).unwrap();
        assert!(!wheel_gesture_active(Some(idle), now));
    }

    #[test]
    fn preview_ring_tracks_the_target_zoom() {
        assert!((disk_radius_pts(100, 1.0, 1.0) - 100.0).abs() < 1e-3);
        assert!((disk_radius_pts(100, 2.5, 1.0) - 250.0).abs() < 1e-3);
        assert!((disk_radius_pts(100, 2.0, 2.0) - 100.0).abs() < 1e-3);
    }

    #[test]
    fn clamp_pan_zero_when_image_fits_and_limits_when_larger() {
        let room = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 300.0));
        let fits = clamp_pan(room, egui::vec2(200.0, 200.0), egui::vec2(50.0, 40.0));
        assert_eq!(fits, egui::Vec2::ZERO);
        let limited = clamp_pan(room, egui::vec2(600.0, 500.0), egui::vec2(200.0, -180.0));
        assert_eq!(limited, egui::vec2(100.0, -100.0));
    }
}
