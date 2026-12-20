// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-20        *
// ***************************************************
//! Vue à l'oculaire : champ réel, disque à l'échelle angulaire, pointage WASD.

use std::sync::Arc;
use std::time::Duration;

use image::RgbaImage;

use crate::animation;
use crate::bodies::{self, Body, HeightMap};
use crate::ephemerides_gen;
use crate::ephemeris::{self, Appearance, Vec3};
use crate::geolocation::{GeoStatus, GeoStore};
use crate::moon_paint::{MoonPainter, TelescopeSight};
use crate::panel::Panel;
use crate::raster_pump::{self, DiskJob, RasterPump};
use crate::satellites::{self, MoonSystem};
use crate::star_catalog;
use crate::state::{self, Observation};
use crate::telescope_optics::{
    self, AFOV_DEG, APERTURES_MM, Barlow, EYEPIECES_MM, FOCALS_MM, Optics, STAR_LIGHT_DEFAULT,
    TARGETS,
};
use crate::view_keys;
use crate::vision;

const HEADER_H: f32 = 168.0;
const LABEL_H: f32 = 78.0;
const SKY_GREEN: egui::Color32 = egui::Color32::from_rgb(40, 220, 80);
const LABEL: egui::Color32 = egui::Color32::from_rgb(235, 235, 240);
const DIM: egui::Color32 = egui::Color32::from_rgb(180, 190, 205);
/// Contour opaque de la fenêtre de vision.
const RIM: egui::Color32 = egui::Color32::from_rgb(72, 8, 8);
const RIM_WIDTH: f32 = 5.0;
const MOON_MAX_SIDE: i32 = 1400;
const PLANET_MAX_SIDE: i32 = 1000;
/// Vitesse de pointage à 50×, en points par seconde. Plus lent ensuite.
const PAN_PX_PER_SEC: f32 = 150.0;
const PAN_REF_MAG: f64 = 50.0;

pub struct TelescopePanel {
    geo: GeoStore,
    optics: Optics,
    target: Body,
    pan_east_arcsec: f64,
    pan_north_arcsec: f64,
    /// Décalage vertical du cercle, en points. Positif : le cercle descend.
    circle_offset_y: f32,
    pump: RasterPump,
    token: u64,
    pending: Option<DiskKey>,
    cache: Option<Cached>,
    map_body: Option<Body>,
    map_stamp: Option<(u64, u64)>,
    map: Option<Arc<RgbaImage>>,
    bump_stamp: Option<(u64, u64)>,
    bump: Option<Arc<HeightMap>>,
    moons: MoonPainter,
    /// Masque opaque hors du cercle, recalculé quand le rayon en pixels change.
    mask: Option<(i32, egui::TextureHandle)>,
    /// Halo gaussien par-dessus la Lune ou la planète.
    halo: Option<(HaloKey, egui::TextureHandle)>,
}

impl TelescopePanel {
    pub fn new(geo: GeoStore) -> Self {
        Self {
            geo,
            optics: Optics::default(),
            target: Body::Moon,
            pan_east_arcsec: 0.0,
            pan_north_arcsec: 0.0,
            circle_offset_y: 0.0,
            pump: RasterPump::new(),
            token: 0,
            pending: None,
            cache: None,
            map_body: None,
            map_stamp: None,
            map: None,
            bump_stamp: None,
            bump: None,
            moons: MoonPainter::new(),
            mask: None,
            halo: None,
        }
    }
}

#[derive(Clone, PartialEq)]
struct DiskKey {
    body: Body,
    minute: i64,
    radius_px: i32,
    stamp: Option<(u64, u64)>,
    bump: Option<(u64, u64)>,
    grs_gen: u64,
}

struct Cached {
    key: DiskKey,
    north_up: RgbaImage,
    north_down: bool,
    light_q: i32,
    texture: egui::TextureHandle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct HaloKey {
    strength_q: i32,
    phase_q: i32,
    limb_x_q: i32,
    limb_y_q: i32,
}

impl Panel for TelescopePanel {
    fn id(&self) -> &'static str {
        "telescope-views"
    }

    fn label(&self) -> &'static str {
        "Vues Télescopes"
    }

    fn ui(&mut self, ui: &mut egui::Ui, observation: &mut Observation) {
        let full = ui.available_rect_before_wrap();
        if full.width() < 200.0 || full.height() < 240.0 {
            return;
        }
        ui.allocate_rect(full, egui::Sense::hover());

        let content = animation::content_rect(full);
        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&chrono::Utc));
        let app = ephemeris::appearance(self.target, jd);
        let result = self.optics.compute();
        let painter = ui.painter().clone();
        paint_header(&painter, full, observation);

        let afov_before = self.optics.afov_deg;
        self.pickers(ui, full);
        if self.optics.afov_deg != afov_before {
            self.circle_offset_y = 0.0;
        }
        ui.put(
            egui::Rect::from_min_size(
                egui::pos2(full.left() + 16.0, full.top() + 136.0),
                egui::vec2(168.0, 22.0),
            ),
            egui::Checkbox::new(&mut observation.north_down, "Nord vers le bas"),
        );
        ui.put(
            egui::Rect::from_min_size(
                egui::pos2(full.left() + 196.0, full.top() + 136.0),
                egui::vec2(150.0, 22.0),
            ),
            egui::Checkbox::new(&mut observation.show_faint_stars, "Étoiles faibles"),
        );
        let room = image_room(content);
        let radius = ocular_radius(room, self.optics.afov_deg);
        self.circle_offset_y = clamp_circle_offset(room, radius, self.circle_offset_y);
        let mut circle = ocular_circle(room, radius, self.circle_offset_y);
        let visible = circle.square.intersect(room);
        let hover = ui.interact(
            visible,
            ui.scope_id().with("telescope-slide"),
            egui::Sense::click_and_drag(),
        );

        let fov_arcsec = result.true_fov_arcsec().max(1.0);
        let scale =
            telescope_optics::px_per_arcsec_for_width(f64::from(room.width()), result.magnification);
        let sign: f32 = if observation.north_down { 1.0 } else { -1.0 };
        let sign_f = f64::from(sign);
        let can_slide = circle_can_slide(room, radius);

        if can_slide && hover.dragged_by(egui::PointerButton::Primary) {
            self.circle_offset_y =
                clamp_circle_offset(room, radius, self.circle_offset_y + hover.drag_delta().y);
            circle = ocular_circle(room, radius, self.circle_offset_y);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if can_slide && hover.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        let keys = view_keys::read(ui);
        if keys.any() && scale > 0.0 {
            let delta = pan_keys(keys, result.magnification);
            self.pan_east_arcsec += f64::from(delta.x) / (sign_f * scale);
            self.pan_north_arcsec += f64::from(delta.y) / (sign_f * scale);
        }
        let pan_limit = fov_arcsec * 2.0;
        self.pan_east_arcsec = self.pan_east_arcsec.clamp(-pan_limit, pan_limit);
        self.pan_north_arcsec = self.pan_north_arcsec.clamp(-pan_limit, pan_limit);

        let ppp = f64::from(ui.ctx().pixels_per_point());
        let want_radius = app.eq_diameter_arcsec * 0.5 * scale * ppp;
        let max_side = if self.target == Body::Moon {
            MOON_MAX_SIDE
        } else {
            PLANET_MAX_SIDE
        };
        let radius_px = capped_radius(self.target, want_radius, max_side);
        let minute = (jd * 1440.0).round() as i64;
        let magnitude = target_magnitude(self.target, jd, &app);
        let light = self.disk_light(magnitude);
        let busy = self.sync(
            ui.ctx(),
            &app,
            minute,
            jd,
            radius_px,
            observation.north_down,
            light,
        );
        if busy {
            observation.waiting_for_image = true;
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }

        let object_center = circle.center
            + egui::vec2(
                (sign_f * self.pan_east_arcsec * scale) as f32,
                (sign_f * self.pan_north_arcsec * scale) as f32,
            );
        let system = satellites::system(self.target, jd);
        self.paint_ocular(
            ui,
            room,
            circle,
            object_center,
            &app,
            jd,
            scale,
            sign,
            ppp,
            minute,
            observation,
            system.as_ref(),
            magnitude,
        );
        paint_labels(&painter, content, self.target, &app, &result, magnitude);
        if busy && self.cache.is_none() {
            raster_pump::paint_busy(ui.painter(), content);
        }
        animation::bar(ui, observation, full);
    }
}

impl TelescopePanel {
    fn pickers(&mut self, ui: &mut egui::Ui, full: egui::Rect) {
        let y = full.top() + 86.0;
        let mut x = full.left() + 16.0;
        x = combo_u32(
            ui,
            "tele-aperture",
            "Ouverture",
            x,
            y,
            118.0,
            &mut self.optics.aperture_mm,
            &APERTURES_MM,
            |v| format!("{v} mm"),
        );
        x = combo_u32(
            ui,
            "tele-focal",
            "Focale",
            x,
            y,
            118.0,
            &mut self.optics.focal_mm,
            &FOCALS_MM,
            |v| format!("{v} mm"),
        );
        x = combo_u32(
            ui,
            "tele-eyepiece",
            "Oculaire",
            x,
            y,
            100.0,
            &mut self.optics.eyepiece_mm,
            &EYEPIECES_MM,
            |v| format!("{v} mm"),
        );
        x = combo_u32(
            ui,
            "tele-afov",
            "Champ",
            x,
            y,
            88.0,
            &mut self.optics.afov_deg,
            &AFOV_DEG,
            |v| format!("{v}°"),
        );
        x = combo_barlow(ui, x, y, &mut self.optics.barlow);
        let before = self.target;
        combo_target(ui, x, y, &mut self.target);
        if self.target != before {
            self.pan_east_arcsec = 0.0;
            self.pan_north_arcsec = 0.0;
        }
    }

    fn sync(
        &mut self,
        ctx: &egui::Context,
        app: &Appearance,
        minute: i64,
        jd: f64,
        radius_px: i32,
        north_down: bool,
        light: f32,
    ) -> bool {
        for done in self.pump.poll() {
            if self.token == done.token {
                if let Some(key) = self.pending.clone() {
                    self.map = done.loaded_texture.clone().or_else(|| self.map.clone());
                    self.map_stamp = key.stamp;
                    self.bump = done.loaded_bump.clone().or_else(|| self.bump.clone());
                    self.bump_stamp = key.bump;
                    self.install(ctx, key, north_down, light, done.image);
                }
            }
        }
        let stamp = bodies::texture_stamp(self.target);
        let bump = if self.target == Body::Moon {
            bodies::bump_stamp(Body::Moon)
        } else {
            None
        };
        let key = DiskKey {
            body: self.target,
            minute,
            radius_px,
            stamp,
            bump,
            grs_gen: if self.target == Body::Jupiter {
                crate::jgrs::generation()
            } else {
                0
            },
        };
        let light_q = light_quant(light);
        if let Some(cached) = &mut self.cache {
            if cached.key == key {
                if cached.north_down != north_down || cached.light_q != light_q {
                    let color = finish_disk(self.target, &cached.north_up, north_down, light);
                    cached.texture.set(color, egui::TextureOptions::LINEAR);
                    cached.north_down = north_down;
                    cached.light_q = light_q;
                }
                return false;
            }
        }
        let same = self.pending.as_ref() == Some(&key);
        if !same {
            self.token = self.pump.bump_token();
            let texture_ready = self.map_body == Some(self.target) && self.map_stamp == stamp;
            let texture = if texture_ready {
                self.map.clone()
            } else {
                None
            };
            let texture_path = if texture_ready {
                None
            } else {
                bodies::texture_file(self.target)
            };
            let bump_ready = self.target == Body::Moon && self.bump_stamp == bump && bump.is_some();
            let bump_image = if bump_ready { self.bump.clone() } else { None };
            let bump_path = if self.target == Body::Moon && !bump_ready {
                bodies::bump_file(Body::Moon)
            } else {
                None
            };
            let max_side = if self.target == Body::Moon {
                MOON_MAX_SIDE
            } else {
                PLANET_MAX_SIDE
            };
            self.pump.submit(DiskJob {
                token: self.token,
                id: 1,
                orientation: app.orientation,
                flattening: app.flattening,
                albedo: self.target.albedo(),
                texture,
                texture_path,
                lon_offset_turns: self.target.texture_lon_offset(),
                bump: bump_image,
                bump_path,
                rings: telescope_rings(self.target),
                draw_axis: false,
                look: crate::disk::look_for_telescope(self.target, jd, app.illuminated),
                radius_px: f64::from(radius_px),
                max_side,
            });
            self.map_body = Some(self.target);
            self.pending = Some(key);
        }
        true
    }

    fn install(
        &mut self,
        ctx: &egui::Context,
        key: DiskKey,
        north_down: bool,
        light: f32,
        north_up: RgbaImage,
    ) {
        let color = finish_disk(key.body, &north_up, north_down, light);
        let light_q = light_quant(light);
        if let Some(cached) = &mut self.cache {
            cached.texture.set(color, egui::TextureOptions::LINEAR);
            cached.key = key;
            cached.north_up = north_up;
            cached.north_down = north_down;
            cached.light_q = light_q;
        } else {
            let texture = ctx.load_texture("telescope-disk", color, egui::TextureOptions::LINEAR);
            self.cache = Some(Cached {
                key,
                north_up,
                north_down,
                light_q,
                texture,
            });
        }
    }

    fn disk_light(&self, magnitude: f64) -> f32 {
        let result = self.optics.compute();
        if self.target == Body::Moon {
            telescope_optics::disk_display_light(magnitude, result.exit_pupil_mm)
        } else {
            telescope_optics::planet_layer_gain(magnitude, result.exit_pupil_mm)
        }
    }

    fn paint_ocular(
        &mut self,
        ui: &mut egui::Ui,
        room: egui::Rect,
        circle: Ocular,
        object_center: egui::Pos2,
        app: &Appearance,
        jd: f64,
        scale: f64,
        sign: f32,
        ppp: f64,
        minute: i64,
        observation: &Observation,
        system: Option<&MoonSystem>,
        magnitude: f64,
    ) {
        ui.painter()
            .with_clip_rect(room)
            .rect_filled(room, 0.0, egui::Color32::BLACK);
        let visible = circle.square.intersect(room);
        let painter = ui.painter().with_clip_rect(visible);
        painter.rect_filled(visible, 0.0, egui::Color32::BLACK);

        let los = self.star_los(jd, app);
        let half_field = star_catalog::half_field_from_rect(
            circle.square,
            scale,
            self.pan_east_arcsec,
            self.pan_north_arcsec,
        );
        let mut stars =
            star_catalog::stars_in_fov_view(los, half_field, observation.show_faint_stars);
        let optics = self.optics.compute();
        stars.retain(|star| f64::from(star.mag) <= optics.limiting_mag);
        stars.sort_by(|a, b| b.mag.total_cmp(&a.mag));
        let star_size = if self.target == Body::Moon { 2.2 } else { 1.35 };
        paint_telescope_stars(
            &painter,
            object_center,
            sign,
            scale,
            &stars,
            star_size,
            optics,
            STAR_LIGHT_DEFAULT,
        );

        if let Some(cached) = self
            .cache
            .as_ref()
            .filter(|cached| cached.key.body == self.target)
        {
            let [w, h] = cached.texture.size();
            let cached_radius = f64::from(cached.key.radius_px).max(1.0);
            let want = app.eq_diameter_arcsec * 0.5 * scale * ppp;
            let factor = (want / cached_radius) as f32;
            let ppp_f = ui.ctx().pixels_per_point();
            let display = egui::vec2(w as f32 / ppp_f * factor, h as f32 / ppp_f * factor);
            painter.image(
                cached.texture.id(),
                egui::Rect::from_center_size(object_center, display),
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }

        let disk_radius = (app.eq_diameter_arcsec * 0.5 * scale) as f32;
        let limb = bright_limb_screen(app.bright_limb_pa_rad, sign);
        let strength = if self.target == Body::Moon {
            telescope_optics::moon_halo_strength(magnitude, optics.exit_pupil_mm)
        } else {
            telescope_optics::planet_halo_strength(magnitude, optics.exit_pupil_mm)
        };
        self.paint_gaussian_halo(
            ui.ctx(),
            &painter,
            object_center,
            disk_radius,
            strength,
            app.phase_angle_rad as f32,
            limb,
        );

        if let Some(system) = system {
            let sight = TelescopeSight {
                limiting_mag: optics.limiting_mag,
                light_gain: optics.light_gain,
                brightness: STAR_LIGHT_DEFAULT,
                exit_pupil_mm: optics.exit_pupil_mm,
            };
            for moon in &system.moons {
                if moon.magnitude > optics.limiting_mag {
                    continue;
                }
                if let Some(shadow) = moon.shadow {
                    MoonPainter::paint_shadow(&painter, object_center, sign, scale, &shadow);
                }
            }
            let moons = system.moons.clone();
            for moon in &moons {
                self.moons.paint_moon(
                    &painter,
                    ui.ctx(),
                    object_center,
                    sign,
                    scale,
                    ppp,
                    minute,
                    moon,
                    false,
                    LABEL,
                    Some(sight),
                );
            }
        }

        paint_circle_mask(ui.painter(), ui.ctx(), room, circle, &mut self.mask);
    }

    fn star_los(&self, jd: f64, app: &Appearance) -> Vec3 {
        if self.target != Body::Moon {
            return -app.orientation.to_observer;
        }
        let site = self.geo.lock().ok().and_then(|geo| match &*geo {
            GeoStatus::Ready(site) => Some(site.clone()),
            _ => None,
        });
        site.as_ref()
            .and_then(|site| ephemerides_gen::topocentric_moon_dir(jd, site))
            .unwrap_or_else(|| -app.orientation.to_observer)
    }
}

#[derive(Clone, Copy)]
struct Ocular {
    center: egui::Pos2,
    radius: f32,
    square: egui::Rect,
}

fn image_room(content: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(content.left() + 12.0, content.top() + HEADER_H),
        egui::pos2(content.right() - 12.0, content.bottom() - LABEL_H - 8.0),
    )
}

fn ocular_radius(room: egui::Rect, afov_deg: u32) -> f32 {
    (room.width() * (afov_deg as f32) / (telescope_optics::AFOV_REF_DEG as f32) * 0.5).max(8.0)
}

fn circle_can_slide(room: egui::Rect, radius: f32) -> bool {
    radius * 2.0 > room.height() + 0.5
}

/// Borne le décalage pour amener le haut, puis le bas, du cercle dans la zone.
fn clamp_circle_offset(room: egui::Rect, radius: f32, offset_y: f32) -> f32 {
    if !circle_can_slide(room, radius) {
        return 0.0;
    }
    let max_offset = radius - room.height() * 0.5;
    offset_y.clamp(-max_offset, max_offset)
}

fn ocular_circle(room: egui::Rect, radius: f32, offset_y: f32) -> Ocular {
    let center = egui::pos2(room.center().x, room.center().y + offset_y);
    Ocular {
        center,
        radius,
        square: egui::Rect::from_center_size(center, egui::vec2(radius * 2.0, radius * 2.0)),
    }
}

fn paint_circle_mask(
    painter: &egui::Painter,
    ctx: &egui::Context,
    room: egui::Rect,
    circle: Ocular,
    mask: &mut Option<(i32, egui::TextureHandle)>,
) {
    let ppp = ctx.pixels_per_point().max(0.5);
    let radius_px = (circle.radius * ppp).round().max(1.0) as i32;
    let stale = mask.as_ref().is_none_or(|(cached, _)| *cached != radius_px);
    if stale {
        let image = circle_mask_image(radius_px);
        match mask {
            Some((_, texture)) => texture.set(image, egui::TextureOptions::NEAREST),
            None => {
                let texture =
                    ctx.load_texture("telescope-mask", image, egui::TextureOptions::NEAREST);
                *mask = Some((radius_px, texture));
            }
        }
        if let Some(entry) = mask.as_mut() {
            entry.0 = radius_px;
        }
    }
    let clip = painter.with_clip_rect(room);
    if let Some((_, texture)) = mask.as_ref() {
        let side_px = texture.size()[0] as f32;
        let side = side_px / ppp;
        let rect = egui::Rect::from_center_size(circle.center, egui::vec2(side, side));
        clip.image(
            texture.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        if rect.left() > room.left() {
            clip.rect_filled(
                egui::Rect::from_min_max(room.left_top(), egui::pos2(rect.left(), room.bottom())),
                0.0,
                egui::Color32::BLACK,
            );
        }
        if rect.right() < room.right() {
            clip.rect_filled(
                egui::Rect::from_min_max(egui::pos2(rect.right(), room.top()), room.right_bottom()),
                0.0,
                egui::Color32::BLACK,
            );
        }
        if rect.top() > room.top() {
            clip.rect_filled(
                egui::Rect::from_min_max(room.left_top(), egui::pos2(room.right(), rect.top())),
                0.0,
                egui::Color32::BLACK,
            );
        }
        if rect.bottom() < room.bottom() {
            clip.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(room.left(), rect.bottom()),
                    room.right_bottom(),
                ),
                0.0,
                egui::Color32::BLACK,
            );
        }
    }
    clip.circle_stroke(
        circle.center,
        circle.radius,
        egui::Stroke::new(RIM_WIDTH, RIM),
    );
}

/// Carré noir opaque, trou transparent au rayon demandé. Le bord dépasse le cercle
/// pour que le contour rouge recouvre la couture.
fn circle_mask_image(radius_px: i32) -> egui::ColorImage {
    let pad = 3_i32;
    let side = (radius_px * 2 + pad * 2).max(8) as usize;
    let mut pixels = vec![0_u8; side * side * 4];
    let center = side as f32 * 0.5;
    let radius = radius_px as f32;
    let radius_sq = radius * radius;
    for y in 0..side {
        for x in 0..side {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let i = (y * side + x) * 4;
            if dx * dx + dy * dy >= radius_sq {
                pixels[i + 3] = 255;
            }
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([side, side], &pixels)
}

fn finish_disk(body: Body, north_up: &RgbaImage, north_down: bool, light: f32) -> egui::ColorImage {
    let mut color = vision::present_disk(north_up, north_down);
    let gain = if body == Body::Moon {
        telescope_optics::disk_layer_gain(true, light)
    } else {
        light
    };
    vision::scale_disk(&mut color, gain);
    color
}

/// Le halo déborde le rayon du disque de ce facteur, pour laisser le dégradé s'éteindre.
const HALO_SPREAD: f32 = 2.60;

impl TelescopePanel {
    /// Halo gaussien par-dessus le disque. Le bord suit la zone éclairée.
    fn paint_gaussian_halo(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        center: egui::Pos2,
        radius: f32,
        strength: f32,
        phase: f32,
        limb: (f32, f32),
    ) {
        if strength < 0.025 || radius < 1.0 {
            return;
        }
        let key = HaloKey {
            strength_q: (strength * 100.0).round() as i32,
            phase_q: (phase.clamp(0.0, std::f32::consts::PI) * 180.0).round() as i32,
            limb_x_q: (limb.0 * 100.0).round() as i32,
            limb_y_q: (limb.1 * 100.0).round() as i32,
        };
        let stale = self.halo.as_ref().is_none_or(|(cached, _)| *cached != key);
        if stale {
            let image = halo_image(strength, phase, limb);
            match &mut self.halo {
                Some((cached, texture)) => {
                    texture.set(image, egui::TextureOptions::LINEAR);
                    *cached = key;
                }
                None => {
                    let texture =
                        ctx.load_texture("telescope-halo", image, egui::TextureOptions::LINEAR);
                    self.halo = Some((key, texture));
                }
            }
        }
        let Some((_, texture)) = self.halo.as_ref() else {
            return;
        };
        let side = radius * HALO_SPREAD * 2.0;
        painter.image(
            texture.id(),
            egui::Rect::from_center_size(center, egui::vec2(side, side)),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

/// Direction écran du limbe éclairé. Nord en haut : l'est est à gauche.
fn bright_limb_screen(pa_rad: f64, sign: f32) -> (f32, f32) {
    let east = pa_rad.sin() as f32;
    let north = pa_rad.cos() as f32;
    (sign * east, sign * north)
}

/// Vrai si le point du disque, en rayons lunaires, est du côté éclairé.
fn lit_disk_point(along: f32, perp: f32, phase: f32) -> bool {
    let rr = along * along + perp * perp;
    if rr > 1.0 {
        return false;
    }
    let z = (1.0 - rr).max(0.0).sqrt();
    along * phase.sin() + z * phase.cos() > 0.02
}

/// Halo gaussien dont le bord suit la zone éclairée.
///
/// Le calque passe par-dessus le disque : un liseré suit le limbe éclairé et le
/// terminateur, puis le dégradé s'éloigne dans le ciel. Le centre de la zone
/// éclairée et le côté nuit restent lisibles.
fn halo_image(strength: f32, phase: f32, limb: (f32, f32)) -> egui::ColorImage {
    let side = 320_usize;
    let center = (side as f32 - 1.0) * 0.5;
    let moon_r = center / HALO_SPREAD;
    let strength = strength.clamp(0.0, 2.0);
    let sigma_out = moon_r * (0.10 + 0.36 * strength);
    let sigma_in = moon_r * (0.030 + 0.055 * strength);
    let sigma_night = moon_r * 0.040;
    let peak = 104.0 * strength;
    let limb_len = (limb.0 * limb.0 + limb.1 * limb.1).sqrt().max(1e-4);
    let limb = (limb.0 / limb_len, limb.1 / limb_len);
    let mut lit = vec![false; side * side];
    let mut moon = vec![false; side * side];
    for y in 0..side {
        for x in 0..side {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let along = (dx * limb.0 + dy * limb.1) / moon_r;
            let perp = (-dx * limb.1 + dy * limb.0) / moon_r;
            let i = y * side + x;
            moon[i] = along * along + perp * perp <= 1.0;
            lit[i] = lit_disk_point(along, perp, phase);
        }
    }
    let mut to_lit = vec![1.0e6_f32; side * side];
    let mut to_dark = vec![1.0e6_f32; side * side];
    for i in 0..side * side {
        if lit[i] {
            to_lit[i] = 0.0;
        } else {
            to_dark[i] = 0.0;
        }
    }
    chamfer_distance(&mut to_lit, side);
    chamfer_distance(&mut to_dark, side);
    let mut pixels = vec![0_u8; side * side * 4];
    for y in 0..side {
        for x in 0..side {
            let i = y * side + x;
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let along = (dx * limb.0 + dy * limb.1) / moon_r;
            let perp = (-dx * limb.1 + dy * limb.0) / moon_r;
            let alpha = if lit[i] {
                let d = to_dark[i] / sigma_in.max(0.5);
                peak * 0.48 * (-0.5 * d * d).exp()
            } else if moon[i] {
                let d = to_lit[i] / sigma_night.max(0.5);
                peak * 0.16 * (-0.5 * d * d).exp()
            } else {
                let d = to_lit[i] / sigma_out.max(0.5);
                let weight = lit_limb_weight(along, perp, phase);
                peak * weight * (-0.5 * d * d).exp()
            };
            let alpha = alpha.round().clamp(0.0, 255.0) as u8;
            if alpha == 0 {
                continue;
            }
            let p = i * 4;
            pixels[p] = 255;
            pixels[p + 1] = 248;
            pixels[p + 2] = 236;
            pixels[p + 3] = alpha;
        }
    }
    blur_halo_alpha(&mut pixels, side);
    egui::ColorImage::from_rgba_unmultiplied([side, side], &pixels)
}

/// Adoucit le liseré pour que le bord du halo reste un dégradé, sans couture.
fn blur_halo_alpha(pixels: &mut [u8], side: usize) {
    let kernel = [1.0_f32, 4.0, 6.0, 4.0, 1.0];
    let norm = 16.0;
    let mut alpha = vec![0.0_f32; side * side];
    for i in 0..side * side {
        alpha[i] = f32::from(pixels[i * 4 + 3]);
    }
    let mut tmp = vec![0.0_f32; side * side];
    for y in 0..side {
        for x in 0..side {
            let mut sum = 0.0;
            for (k, weight) in kernel.iter().enumerate() {
                let sx = (x as isize + k as isize - 2).clamp(0, side as isize - 1) as usize;
                sum += alpha[y * side + sx] * weight;
            }
            tmp[y * side + x] = sum / norm;
        }
    }
    for y in 0..side {
        for x in 0..side {
            let mut sum = 0.0;
            for (k, weight) in kernel.iter().enumerate() {
                let sy = (y as isize + k as isize - 2).clamp(0, side as isize - 1) as usize;
                sum += tmp[sy * side + x] * weight;
            }
            let value = sum / norm;
            let i = (y * side + x) * 4;
            let alpha = value.round().clamp(0.0, 255.0) as u8;
            if alpha == 0 {
                pixels[i] = 0;
                pixels[i + 1] = 0;
                pixels[i + 2] = 0;
                pixels[i + 3] = 0;
            } else {
                pixels[i] = 255;
                pixels[i + 1] = 248;
                pixels[i + 2] = 236;
                pixels[i + 3] = alpha;
            }
        }
    }
}

/// Hors du disque, le halo ne sort que du limbe encore éclairé.
/// Un point un peu en retrait du bord reste allumé à la pleine Lune.
fn lit_limb_weight(along: f32, perp: f32, phase: f32) -> f32 {
    let radius = (along * along + perp * perp).sqrt();
    if radius < 1.0e-4 {
        return 1.0;
    }
    let inset = 0.90;
    let sample_along = along / radius * inset;
    let z = (1.0 - inset * inset).max(0.0).sqrt();
    let mu = sample_along * phase.sin() + z * phase.cos();
    ((mu + 0.06) / 0.18).clamp(0.0, 1.0)
}

fn chamfer_distance(dist: &mut [f32], side: usize) {
    let step = |dist: &mut [f32], x: usize, y: usize, ox: isize, oy: isize, cost: f32| {
        let nx = x as isize + ox;
        let ny = y as isize + oy;
        if nx < 0 || ny < 0 || nx >= side as isize || ny >= side as isize {
            return;
        }
        let src = dist[ny as usize * side + nx as usize] + cost;
        let dst = &mut dist[y * side + x];
        if src < *dst {
            *dst = src;
        }
    };
    for y in 0..side {
        for x in 0..side {
            step(dist, x, y, -1, 0, 1.0);
            step(dist, x, y, 0, -1, 1.0);
            step(dist, x, y, -1, -1, 1.414);
            step(dist, x, y, 1, -1, 1.414);
        }
    }
    for y in (0..side).rev() {
        for x in (0..side).rev() {
            step(dist, x, y, 1, 0, 1.0);
            step(dist, x, y, 0, 1, 1.0);
            step(dist, x, y, 1, 1, 1.414);
            step(dist, x, y, -1, 1, 1.414);
        }
    }
}

fn light_quant(light: f32) -> i32 {
    (light * 200.0).round() as i32
}

fn capped_radius(body: Body, want_px: f64, max_side: i32) -> i32 {
    let want = want_px.round().max(1.0) as i32;
    let cap = max_radius_for(body, max_side);
    want.min(cap).max(1)
}

/// Anneaux dessinés à l'oculaire. Ceux d'Uranus et de Neptune restent invisibles au télescope.
fn telescope_rings(body: Body) -> &'static [bodies::RingZone] {
    if matches!(body, Body::Uranus | Body::Neptune) {
        &[]
    } else {
        body.ring_zones()
    }
}

fn max_radius_for(body: Body, max_side: i32) -> i32 {
    let extent = bodies::outer_radius(telescope_rings(body)) * bodies::CANVAS_MARGIN;
    let mut radius = 1;
    while radius < max_side {
        let next = radius + 1;
        let half = (f64::from(next) * extent).ceil() as i32 + 1;
        if half * 2 + 1 > max_side {
            break;
        }
        radius = next;
    }
    radius
}

/// Déplacement écran : W monte le pointage, le ciel glisse dans l'autre sens.
fn pan_keys(keys: view_keys::ViewKeys, magnification: f64) -> egui::Vec2 {
    let factor = (PAN_REF_MAG / magnification.max(1.0)).clamp(0.08, 3.0) as f32;
    let step = PAN_PX_PER_SEC * keys.dt * factor;
    let mut delta = egui::Vec2::ZERO;
    if keys.zoom_in {
        delta.y += step;
    }
    if keys.zoom_out {
        delta.y -= step;
    }
    if keys.left {
        delta.x += step;
    }
    if keys.right {
        delta.x -= step;
    }
    delta
}

fn paint_header(painter: &egui::Painter, full: egui::Rect, observation: &Observation) {
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 8.0),
        egui::Align2::LEFT_TOP,
        "Vues Télescopes",
        egui::FontId::proportional(22.0),
        SKY_GREEN,
    );
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 36.0),
        egui::Align2::LEFT_TOP,
        format!("{}  ·  heure locale", state::format_local(observation.when)),
        egui::FontId::proportional(16.0),
        LABEL,
    );
    let north = if observation.north_down {
        "Nord vers le bas"
    } else {
        "Nord vers le haut"
    };
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 58.0),
        egui::Align2::LEFT_TOP,
        format!("Vue depuis la Terre, {north}. W/S/A/D déplacent le télescope. Glisser monte ou descend le cercle."),
        egui::FontId::proportional(14.0),
        DIM,
    );
}

fn paint_labels(
    painter: &egui::Painter,
    content: egui::Rect,
    target: Body,
    app: &Appearance,
    result: &telescope_optics::OpticsResult,
    magnitude: f64,
) {
    let x = content.center().x;
    let y = content.bottom() - LABEL_H;
    let optics = format!(
        "f/{}    ·    résolution {}″    ·    lumière ×{}    ·    {}×    ·    pupille {} mm    ·    champ {}′",
        fr_num(result.f_ratio, 1),
        fr_num(result.dawes_arcsec, 2),
        fr_num(result.light_gain, 0),
        fr_num(result.magnification, 0),
        fr_num(
            result.exit_pupil_mm,
            if result.exit_pupil_mm < 1.0 { 2 } else { 1 },
        ),
        fr_num(result.true_fov_arcmin(), 1),
    );
    painter.text(
        egui::pos2(x, y),
        egui::Align2::CENTER_TOP,
        optics,
        egui::FontId::proportional(14.0),
        LABEL,
    );
    let diameter = if target == Body::Moon {
        format!("{}′", fr_num(app.eq_diameter_arcsec / 60.0, 1))
    } else {
        format!("{}″", fr_num(app.eq_diameter_arcsec, 1))
    };
    let percent = (app.illuminated * 100.0).round() as i32;
    painter.text(
        egui::pos2(x, y + 22.0),
        egui::Align2::CENTER_TOP,
        format!(
            "{}    ·    {}    ·    {} %    ·    mag {}",
            target.name_fr(),
            diameter,
            percent,
            fr_num(magnitude, 1)
        ),
        egui::FontId::proportional(15.0),
        LABEL,
    );
    painter.text(
        egui::pos2(x, y + 44.0),
        egui::Align2::CENTER_TOP,
        format!(
            "Champ réel {}°    ·    limite mag {}",
            fr_num(result.true_fov_deg, 3),
            fr_num(result.limiting_mag, 1),
        ),
        egui::FontId::proportional(13.0),
        DIM,
    );
}

fn combo_u32(
    ui: &mut egui::Ui,
    salt: &str,
    caption: &str,
    x: f32,
    y: f32,
    width: f32,
    value: &mut u32,
    choices: &[u32],
    label: impl Fn(u32) -> String,
) -> f32 {
    let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, 42.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.label(egui::RichText::new(caption).color(DIM).size(12.0));
        egui::ComboBox::from_id_salt(salt)
            .selected_text(label(*value))
            .width(width)
            .show_ui(ui, |ui| {
                for choice in choices {
                    ui.selectable_value(value, *choice, label(*choice));
                }
            });
    });
    x + width + 10.0
}

fn combo_barlow(ui: &mut egui::Ui, x: f32, y: f32, value: &mut Barlow) -> f32 {
    let width = 118.0;
    let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, 42.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.label(egui::RichText::new("Option").color(DIM).size(12.0));
        egui::ComboBox::from_id_salt("tele-barlow")
            .selected_text(value.label())
            .width(width)
            .show_ui(ui, |ui| {
                for choice in Barlow::ALL {
                    ui.selectable_value(value, choice, choice.label());
                }
            });
    });
    x + width + 10.0
}

fn combo_target(ui: &mut egui::Ui, x: f32, y: f32, value: &mut Body) {
    let width = 120.0;
    let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, 42.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.label(egui::RichText::new("Objet").color(DIM).size(12.0));
        egui::ComboBox::from_id_salt("tele-target")
            .selected_text(value.name_fr())
            .width(width)
            .show_ui(ui, |ui| {
                for choice in TARGETS {
                    ui.selectable_value(value, choice, choice.name_fr());
                }
            });
    });
}

fn paint_telescope_stars(
    painter: &egui::Painter,
    center: egui::Pos2,
    sign: f32,
    scale: f64,
    stars: &[star_catalog::ProjectedStar],
    size_scale: f32,
    optics: telescope_optics::OpticsResult,
    star_light: f32,
) {
    if scale <= 0.0 || stars.is_empty() {
        return;
    }
    let scale = scale as f32;
    let size_scale = size_scale.max(0.25);
    for star in stars {
        let Some((radius, alpha)) = telescope_optics::star_style(
            star.mag,
            optics.light_gain,
            optics.limiting_mag,
            star_light,
        ) else {
            continue;
        };
        let radius = (radius * size_scale).max(0.45);
        let color = star_catalog::color_for_bv(star.bv);
        let pos = center
            + egui::vec2(
                sign * star.east_arcsec as f32 * scale,
                sign * star.north_arcsec as f32 * scale,
            );
        if star.mag <= telescope_optics::STAR_HALO_MAG {
            let halo_alpha = ((f32::from(alpha) * 0.30).round() as u8).max(24);
            painter.circle_filled(
                pos,
                radius * 2.35,
                egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), halo_alpha),
            );
        }
        painter.circle_filled(
            pos,
            radius,
            egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        );
    }
}

fn target_magnitude(body: Body, jd: f64, app: &Appearance) -> f64 {
    let r_au = if body == Body::Moon {
        1.0
    } else {
        ephemeris::heliocentric(body, jd).length()
    };
    crate::vision::visual_magnitude(
        body,
        r_au,
        app.distance_au,
        app.phase_angle_rad.to_degrees(),
        app.sub_observer_lat_rad.to_degrees(),
    )
}

fn fr_num(value: f64, digits: usize) -> String {
    format!("{:.*}", digits, value).replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_magnification_pans_slower_than_low_magnification() {
        let keys = view_keys::ViewKeys {
            dt: 0.05,
            zoom_in: true,
            ..view_keys::ViewKeys::default()
        };
        let slow = pan_keys(keys, 200.0);
        let fast = pan_keys(keys, 40.0);
        assert!(slow.y > 0.0);
        assert!(fast.y > slow.y);
        assert_eq!(slow.x, 0.0);
    }

    #[test]
    fn wasd_moves_the_sky_opposite_the_pointing() {
        let up = pan_keys(
            view_keys::ViewKeys {
                dt: 0.05,
                zoom_in: true,
                ..view_keys::ViewKeys::default()
            },
            50.0,
        );
        let left = pan_keys(
            view_keys::ViewKeys {
                dt: 0.05,
                left: true,
                ..view_keys::ViewKeys::default()
            },
            50.0,
        );
        assert!(up.y > 0.0);
        assert!(left.x > 0.0);
    }

    #[test]
    fn halo_gaussian_reste_hors_du_disque_et_s_eteint() {
        let image = halo_image(0.40, 0.05, (1.0, 0.0));
        let side = image.size[0];
        let center = side / 2;
        let moon_r = ((side as f32 - 1.0) * 0.5) / HALO_SPREAD;
        let inside = image.pixels[center * side + center];
        let near = ((center as f32 + moon_r + 5.0).round() as usize).min(side - 1);
        let far = side - 2;
        let near_px = image.pixels[center * side + near];
        let far_px = image.pixels[center * side + far];
        assert!(
            inside.a() < 8,
            "le halo ne doit pas voiler le centre : {}",
            inside.a()
        );
        assert!(
            near_px.a() > 20,
            "halo trop faible au limbe : {}",
            near_px.a()
        );
        assert!(far_px.a() < near_px.a() / 3, "le dégradé ne s'éteint pas");
        let rim = ((center as f32 + moon_r - 2.0).round() as usize).min(side - 1);
        let rim_px = image.pixels[center * side + rim];
        assert!(
            rim_px.a() > 16,
            "le halo doit reposer sur le limbe de la Lune : {}",
            rim_px.a()
        );
    }

    #[test]
    fn halo_suit_le_limbe_eclaire() {
        // Gibbeuse, Soleil à droite : halo au limbe droit, presque rien au limbe gauche.
        let phase = (2.0_f32 * 0.84 - 1.0).acos();
        let image = halo_image(0.40, phase, (1.0, 0.0));
        let side = image.size[0];
        let center = side / 2;
        let moon_r = ((side as f32 - 1.0) * 0.5) / HALO_SPREAD;
        let right = ((center as f32 + moon_r + 5.0).round() as usize).min(side - 1);
        let left = ((center as f32 - moon_r - 5.0).round() as usize).min(side - 1);
        let right_a = image.pixels[center * side + right].a();
        let left_a = image.pixels[center * side + left].a();
        assert!(right_a > 18, "limbe éclairé trop faible : {right_a}");
        assert!(
            left_a * 3 < right_a,
            "le limbe sombre porte trop de halo : {left_a} contre {right_a}"
        );
        let night = ((center as f32 - moon_r * 0.90).round() as usize).min(side - 1);
        let night_a = image.pixels[center * side + night].a();
        assert!(
            night_a * 2 < right_a,
            "la zone sombre doit rester lisible : {night_a} contre {right_a}"
        );
    }

    #[test]
    fn mask_hides_the_square_outside_the_circle() {
        let image = circle_mask_image(20);
        let side = image.size[0];
        let center = side / 2;
        assert_eq!(image.pixels[center * side + center].a(), 0);
        assert_eq!(image.pixels[0].a(), 255);
        assert_eq!(image.pixels[center * side + side - 1].a(), 255);
        assert_eq!(image.pixels[center].a(), 255);
    }

    #[test]
    fn telescope_hides_uranus_and_neptune_rings() {
        assert!(telescope_rings(Body::Uranus).is_empty());
        assert!(telescope_rings(Body::Neptune).is_empty());
        assert!(!telescope_rings(Body::Saturn).is_empty());
        assert!(!Body::Uranus.ring_zones().is_empty());
        assert!(!Body::Neptune.ring_zones().is_empty());
    }

    #[test]
    fn hundred_degree_circle_uses_the_room_width() {
        let room = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 500.0));
        let radius_100 = ocular_radius(room, 100);
        let radius_50 = ocular_radius(room, 50);
        assert!((radius_100 * 2.0 - 900.0).abs() < 0.1);
        assert!((radius_50 * 2.0 - 450.0).abs() < 0.1);
        let circle = ocular_circle(room, radius_100, 0.0);
        assert!((circle.center.x - 450.0).abs() < 0.1);
        assert!((circle.center.y - 250.0).abs() < 0.1);
    }

    #[test]
    fn small_circle_stays_centered_and_large_circle_clamps() {
        let room = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 500.0));
        let small = ocular_radius(room, 50);
        assert!(!circle_can_slide(room, small));
        assert_eq!(clamp_circle_offset(room, small, 80.0), 0.0);
        let centered = ocular_circle(room, small, clamp_circle_offset(room, small, 80.0));
        assert!((centered.center.y - 250.0).abs() < 0.1);

        let large = ocular_radius(room, 100);
        assert!(circle_can_slide(room, large));
        let max_offset = large - room.height() * 0.5;
        assert!((clamp_circle_offset(room, large, 10_000.0) - max_offset).abs() < 0.1);
        assert!((clamp_circle_offset(room, large, -10_000.0) + max_offset).abs() < 0.1);
        let top = ocular_circle(room, large, clamp_circle_offset(room, large, 10_000.0));
        assert!((top.square.top() - room.top()).abs() < 0.1);
        let bottom = ocular_circle(room, large, clamp_circle_offset(room, large, -10_000.0));
        assert!((bottom.square.bottom() - room.bottom()).abs() < 0.1);
    }
}
