// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-21        *
// ***************************************************
//! Vue à l'oculaire : champ réel, disque à l'échelle angulaire, cercle WASD, glisser du ciel.
//! Les étoiles gardent la taille de leur magnitude ; l'ouverture change leur éclat.
//! Le champ montre aussi les autres planètes et la Lune qui s'y trouvent.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use image::RgbaImage;

use crate::animation;
use crate::bodies::{self, Body, HeightMap};
use crate::ephemerides_gen;
use crate::ephemeris::{self, Appearance, Vec3};
use crate::geolocation::{GeoStatus, GeoStore};
use crate::halo;
use crate::moon_paint::{MoonPainter, TelescopeSight};
use crate::panel::Panel;
use crate::parametres_visuels;
use crate::raster_pump::{self, DiskJob, RasterPump};
use crate::satellites::{self, MoonSystem};
use crate::star_catalog;
use crate::star_draw::{self, StarSprites};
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
/// Vitesse de pointage à 50×, en points par seconde.
const PAN_PX_PER_SEC: f32 = 150.0;
const PAN_REF_MAG: f64 = 50.0;
/// Au-delà de 50×, la vitesse baisse moins vite que le grossissement.
/// Plancher : à fort grossissement, le pointage reste assez rapide pour parcourir le disque.
const PAN_FACTOR_MIN: f64 = 0.62;
const PAN_FACTOR_MAX: f64 = 3.0;

pub struct TelescopePanel {
    geo: GeoStore,
    optics: Optics,
    target: Body,
    pan_east_arcsec: f64,
    pan_north_arcsec: f64,
    /// Décalage du cercle à l'écran, en points. Positif : droite et bas.
    circle_offset: egui::Vec2,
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
    sprites: StarSprites,
    guests: GuestDisks,
    /// Masque opaque hors du cercle, recalculé quand le rayon en pixels change.
    mask: Option<(i32, egui::TextureHandle)>,
}

impl TelescopePanel {
    pub fn new(geo: GeoStore) -> Self {
        Self {
            geo,
            optics: Optics::default(),
            target: Body::Moon,
            pan_east_arcsec: 0.0,
            pan_north_arcsec: 0.0,
            circle_offset: egui::Vec2::ZERO,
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
            sprites: StarSprites::new(),
            guests: GuestDisks::new(),
            mask: None,
        }
    }
}

const SKY_BODIES: [Body; 8] = [
    Body::Mercury,
    Body::Venus,
    Body::Mars,
    Body::Jupiter,
    Body::Saturn,
    Body::Uranus,
    Body::Neptune,
    Body::Moon,
];

#[derive(Clone, Copy)]
struct GuestBody {
    body: Body,
    east_arcsec: f64,
    north_arcsec: f64,
    diameter_arcsec: f64,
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
}

struct GuestCached {
    key: GuestKey,
    north_up: RgbaImage,
    rings_up: Option<RgbaImage>,
    north_down: bool,
    light_q: i32,
    texture: egui::TextureHandle,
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

    fn guest_light(guest: &GuestBody, exit_pupil_mm: f64) -> f32 {
        if guest.body == Body::Moon {
            parametres_visuels::lumiere_lune_hors_ecran_lune(telescope_optics::moon_disk_light(
                exit_pupil_mm,
                vision::NORMAL_MOON_LIGHT,
            ))
        } else {
            parametres_visuels::lumiere_planete(telescope_optics::planet_layer_gain(
                guest.magnitude,
                exit_pupil_mm,
            ))
        }
    }

    fn sync(
        &mut self,
        ctx: &egui::Context,
        guests: &[GuestBody],
        jd: f64,
        minute: i64,
        scale: f64,
        ppp: f64,
        north_down: bool,
        exit_pupil_mm: f64,
    ) -> bool {
        for done in self.pump.poll() {
            let Some((token, keys)) = self.requested.clone() else {
                continue;
            };
            if done.token != token {
                continue;
            }
            let Some((body, key)) = keys
                .iter()
                .find(|(body, _)| guest_body_id(**body) == done.id)
            else {
                continue;
            };
            let guest = guests.iter().find(|guest| guest.body == *body);
            let light = guest
                .map(|guest| Self::guest_light(guest, exit_pupil_mm))
                .unwrap_or(vision::NORMAL_PLANET_LIGHT);
            let color = compose_disk(
                *body,
                &done.image,
                done.rings.as_ref(),
                north_down,
                light,
                key.radius_px,
            );
            let light_q = light_quant(light);
            if let Some(cached) = self.cache.get_mut(body) {
                cached.texture.set(color, egui::TextureOptions::LINEAR);
                cached.key = key.clone();
                cached.north_up = done.image;
                cached.rings_up = done.rings;
                cached.north_down = north_down;
                cached.light_q = light_q;
            } else {
                let texture = ctx.load_texture(
                    format!("telescope-guest-{}", body.file_stem()),
                    color,
                    egui::TextureOptions::LINEAR,
                );
                self.cache.insert(
                    *body,
                    GuestCached {
                        key: key.clone(),
                        north_up: done.image,
                        rings_up: done.rings,
                        north_down,
                        light_q,
                        texture,
                    },
                );
            }
        }

        for guest in guests {
            let light = Self::guest_light(guest, exit_pupil_mm);
            let light_q = light_quant(light);
            if let Some(cached) = self.cache.get_mut(&guest.body) {
                if cached.north_down != north_down || cached.light_q != light_q {
                    let color = compose_disk(
                        guest.body,
                        &cached.north_up,
                        cached.rings_up.as_ref(),
                        north_down,
                        light,
                        cached.key.radius_px,
                    );
                    cached.texture.set(color, egui::TextureOptions::LINEAR);
                    cached.north_down = north_down;
                    cached.light_q = light_q;
                }
            }
        }

        let mut missing = Vec::new();
        for guest in guests {
            let diam_pts = (guest.diameter_arcsec * scale) as f32;
            if diam_pts < telescope_optics::DISK_VISIBLE_PTS {
                continue;
            }
            let max_side = if guest.body == Body::Moon {
                MOON_MAX_SIDE
            } else {
                PLANET_MAX_SIDE
            };
            let want = guest.diameter_arcsec * 0.5 * scale * ppp;
            let radius_px = capped_radius(guest.body, want, max_side);
            let key = GuestKey {
                minute,
                radius_px,
                stamp: bodies::texture_stamp(guest.body),
            };
            if self
                .cache
                .get(&guest.body)
                .is_some_and(|cached| cached.key == key)
            {
                continue;
            }
            missing.push((guest.body, key));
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
                let texture_path = if texture.is_some() {
                    None
                } else {
                    bodies::texture_file(*body)
                };
                keys.insert(*body, key.clone());
                self.pump.submit(DiskJob {
                    token,
                    id: guest_body_id(*body),
                    orientation: app.orientation,
                    flattening: app.flattening,
                    albedo: body.albedo(),
                    texture,
                    texture_path,
                    lon_offset_turns: body.texture_lon_offset(),
                    bump: None,
                    bump_path: if *body == Body::Moon {
                        bodies::bump_file(Body::Moon)
                    } else {
                        None
                    },
                    rings: telescope_rings(*body),
                    draw_axis: false,
                    look: if *body == Body::Moon {
                        crate::disk::look_for(*body, jd, app.illuminated)
                    } else {
                        crate::disk::look_for_telescope(*body, jd, app.illuminated)
                    },
                    radius_px: f64::from(key.radius_px),
                    max_side: if *body == Body::Moon {
                        MOON_MAX_SIDE
                    } else {
                        PLANET_MAX_SIDE
                    },
                    split_rings: *body == Body::Saturn,
                });
            }
            self.requested = Some((token, keys));
        }
        true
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

fn guests_in_field(
    target: Body,
    los: Vec3,
    jd: f64,
    site: Option<&crate::geolocation::ObserverSite>,
    half_field_arcsec: f64,
) -> Vec<GuestBody> {
    let mut out = Vec::new();
    for body in SKY_BODIES {
        if body == target {
            continue;
        }
        let app = ephemeris::appearance(body, jd);
        let dir = guest_direction(body, jd, site, &app);
        let Some((east, north)) = project_dir(los, dir) else {
            continue;
        };
        let reach = half_field_arcsec + app.eq_diameter_arcsec;
        if east.hypot(north) > reach {
            continue;
        }
        out.push(GuestBody {
            body,
            east_arcsec: east,
            north_arcsec: north,
            diameter_arcsec: app.eq_diameter_arcsec,
            distance_au: app.distance_au,
            magnitude: target_magnitude(body, jd, &app),
        });
    }
    out
}

fn guest_direction(
    body: Body,
    jd: f64,
    site: Option<&crate::geolocation::ObserverSite>,
    app: &Appearance,
) -> Vec3 {
    if body == Body::Moon {
        if let Some(site) = site {
            if let Some(dir) = ephemerides_gen::topocentric_moon_dir(jd, site) {
                return dir;
            }
        }
    }
    -app.orientation.to_observer
}

fn project_dir(los: Vec3, dir: Vec3) -> Option<(f64, f64)> {
    let dir = dir.normalized();
    let ra = dir.y.atan2(dir.x);
    let dec = dir.z.clamp(-1.0, 1.0).asin();
    star_catalog::project_star(los, ra, dec)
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
    rings_up: Option<RgbaImage>,
    north_down: bool,
    light_q: i32,
    texture: egui::TextureHandle,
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
            self.circle_offset = egui::Vec2::ZERO;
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
        self.circle_offset = clamp_circle_offset(room, radius, self.circle_offset);
        let mut circle = ocular_circle(room, radius, self.circle_offset);
        let visible = circle.square.intersect(room);
        let hover = ui.interact(
            visible,
            ui.scope_id().with("telescope-slide"),
            egui::Sense::click_and_drag(),
        );

        let fov_arcsec = result.true_fov_arcsec().max(1.0);
        let scale = telescope_optics::px_per_arcsec_for_width(
            f64::from(room.width()),
            result.magnification,
        );
        let sign: f32 = if observation.north_down { 1.0 } else { -1.0 };
        let sign_f = f64::from(sign);
        if hover.dragged_by(egui::PointerButton::Primary) && scale > 0.0 {
            self.pan_by_screen(hover.drag_delta(), sign_f, scale);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if hover.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        let keys = view_keys::read(ui);
        if keys.any() {
            self.circle_offset = clamp_circle_offset(
                room,
                radius,
                self.circle_offset + pan_keys(keys, result.magnification),
            );
            circle = ocular_circle(room, radius, self.circle_offset);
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
        let los = self.star_los(jd, &app);
        let half_field = star_catalog::half_field_from_rect(
            circle.square,
            scale,
            self.pan_east_arcsec,
            self.pan_north_arcsec,
        );
        let site = self.observer_site();
        let guests = guests_in_field(self.target, los, jd, site.as_ref(), half_field);
        let guests_busy = self.guests.sync(
            ui.ctx(),
            &guests,
            jd,
            minute,
            scale,
            ppp,
            observation.north_down,
            result.exit_pupil_mm,
        );
        if guests_busy {
            observation.waiting_for_image = true;
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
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
            magnitude,
            observation,
            system.as_ref(),
            &hover,
            los,
            &guests,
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

    /// Déplace le ciel dans le sens du geste, en points d'écran.
    fn pan_by_screen(&mut self, delta: egui::Vec2, sign: f64, scale: f64) {
        if scale <= 0.0 {
            return;
        }
        self.pan_east_arcsec += f64::from(delta.x) / (sign * scale);
        self.pan_north_arcsec += f64::from(delta.y) / (sign * scale);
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
                    self.install(ctx, key, north_down, light, done.image, done.rings);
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
                    let color = compose_disk(
                        self.target,
                        &cached.north_up,
                        cached.rings_up.as_ref(),
                        north_down,
                        light,
                        cached.key.radius_px,
                    );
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
                look: if self.target == Body::Moon {
                    crate::disk::look_for(self.target, jd, app.illuminated)
                } else {
                    crate::disk::look_for_telescope(self.target, jd, app.illuminated)
                },
                radius_px: f64::from(radius_px),
                max_side,
                split_rings: self.target == Body::Saturn,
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
        rings_up: Option<RgbaImage>,
    ) {
        let color = compose_disk(
            key.body,
            &north_up,
            rings_up.as_ref(),
            north_down,
            light,
            key.radius_px,
        );
        let light_q = light_quant(light);
        if let Some(cached) = &mut self.cache {
            cached.texture.set(color, egui::TextureOptions::LINEAR);
            cached.key = key;
            cached.north_up = north_up;
            cached.rings_up = rings_up;
            cached.north_down = north_down;
            cached.light_q = light_q;
        } else {
            let texture = ctx.load_texture("telescope-disk", color, egui::TextureOptions::LINEAR);
            self.cache = Some(Cached {
                key,
                north_up,
                rings_up,
                north_down,
                light_q,
                texture,
            });
        }
    }

    fn disk_light(&self, magnitude: f64) -> f32 {
        let result = self.optics.compute();
        if self.target == Body::Moon {
            parametres_visuels::lumiere_lune_hors_ecran_lune(telescope_optics::moon_disk_light(
                result.exit_pupil_mm,
                vision::NORMAL_MOON_LIGHT,
            ))
        } else {
            parametres_visuels::lumiere_planete(telescope_optics::planet_layer_gain(
                magnitude,
                result.exit_pupil_mm,
            ))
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
        magnitude: f64,
        observation: &mut Observation,
        system: Option<&MoonSystem>,
        field_response: &egui::Response,
        los: Vec3,
        guests: &[GuestBody],
    ) {
        ui.painter()
            .with_clip_rect(room)
            .rect_filled(room, 0.0, egui::Color32::BLACK);
        let visible = circle.square.intersect(room);
        let painter = ui.painter().with_clip_rect(visible);
        painter.rect_filled(visible, 0.0, egui::Color32::BLACK);
        self.sprites.ensure(ui.ctx());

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
        let star_fov = star_draw::telescope_fov_for_stars(optics.magnification as f32);
        paint_telescope_stars(
            &painter,
            &self.sprites,
            object_center,
            sign,
            scale,
            &stars,
            optics.limiting_mag,
            star_fov,
            self.optics.aperture_mm as f32,
        );
        let sight = TelescopeSight {
            limiting_mag: optics.limiting_mag,
            light_gain: optics.light_gain,
            brightness: STAR_LIGHT_DEFAULT,
            exit_pupil_mm: optics.exit_pupil_mm,
        };
        let mut ordered: Vec<&GuestBody> = guests.iter().collect();
        ordered.sort_by(|a, b| b.distance_au.total_cmp(&a.distance_au));
        for guest in ordered.iter().copied().filter(|guest| guest.distance_au >= app.distance_au) {
            self.paint_guest(
                ui,
                &painter,
                object_center,
                sign,
                scale,
                ppp,
                minute,
                jd,
                guest,
                &optics,
                star_fov,
                sight,
            );
        }

        let disk_diam_pts = (app.eq_diameter_arcsec * scale) as f32;
        let point_weight = if self.target == Body::Moon {
            0.0
        } else {
            telescope_optics::point_source_weight(
                disk_diam_pts,
                star_draw::display_radius(magnitude as f32, star_fov) * 2.0,
            )
        };

        let cached_disk = self
            .cache
            .as_ref()
            .filter(|cached| cached.key.body == self.target);
        let show_disk = point_weight < 0.5 && cached_disk.is_some();
        if show_disk {
            if let Some(cached) = cached_disk {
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
        }

        if !show_disk && magnitude <= optics.limiting_mag && self.target != Body::Moon {
            let [r, g, b] = self.target.albedo();
            star_draw::paint_point_eyepiece(
                &self.sprites,
                &painter,
                object_center,
                magnitude as f32,
                egui::Color32::from_rgb(r, g, b),
                optics.limiting_mag,
                star_fov,
                parametres_visuels::FACTEUR_LUMINOSITE_PLANETES,
                self.optics.aperture_mm as f32,
            );
        }

        if let Some(system) = system {
            paint_system_moons(
                &mut self.moons,
                ui,
                &painter,
                object_center,
                sign,
                scale,
                ppp,
                minute,
                system,
                sight,
                &self.sprites,
                star_fov,
            );
        }

        for guest in ordered.iter().copied().filter(|guest| guest.distance_au < app.distance_au) {
            self.paint_guest(
                ui,
                &painter,
                object_center,
                sign,
                scale,
                ppp,
                minute,
                jd,
                guest,
                &optics,
                star_fov,
                sight,
            );
        }

        paint_circle_mask(ui.painter(), ui.ctx(), room, circle, &mut self.mask);

        if let Some(pointer) = crate::star_info::hover_pointer(field_response) {
            if visible.contains(pointer) {
                if let Some(bubble) = telescope_hover_info(
                    pointer,
                    self.target,
                    jd,
                    app,
                    magnitude,
                    system,
                    guests,
                    &stars,
                    object_center,
                    sign,
                    scale,
                    star_fov,
                    optics.limiting_mag,
                ) {
                    crate::star_info::show_hover(ui, &bubble);
                }
            }
        }
    }

    fn paint_guest(
        &mut self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        object_center: egui::Pos2,
        sign: f32,
        scale: f64,
        ppp: f64,
        minute: i64,
        jd: f64,
        guest: &GuestBody,
        optics: &telescope_optics::OpticsResult,
        star_fov: f32,
        sight: TelescopeSight,
    ) {
        if guest.magnitude > optics.limiting_mag {
            return;
        }
        let at = object_center
            + egui::vec2(
                sign * guest.east_arcsec as f32 * scale as f32,
                sign * guest.north_arcsec as f32 * scale as f32,
            );
        let diam_pts = (guest.diameter_arcsec * scale) as f32;
        let show_disk = diam_pts >= telescope_optics::DISK_VISIBLE_PTS
            && self.guests.cache.get(&guest.body).is_some_and(|cached| {
                cached.texture.size()[0] > 0
            });
        if show_disk {
            if let Some(cached) = self.guests.cache.get(&guest.body) {
                let [w, h] = cached.texture.size();
                let cached_radius = f64::from(cached.key.radius_px).max(1.0);
                let want = guest.diameter_arcsec * 0.5 * scale * ppp;
                let factor = (want / cached_radius) as f32;
                let ppp_f = ui.ctx().pixels_per_point();
                let display = egui::vec2(w as f32 / ppp_f * factor, h as f32 / ppp_f * factor);
                painter.image(
                    cached.texture.id(),
                    egui::Rect::from_center_size(at, display),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
        } else if guest.body != Body::Moon {
            let [r, g, b] = guest.body.albedo();
            star_draw::paint_point_eyepiece(
                &self.sprites,
                painter,
                at,
                guest.magnitude as f32,
                egui::Color32::from_rgb(r, g, b),
                optics.limiting_mag,
                star_fov,
                parametres_visuels::FACTEUR_LUMINOSITE_PLANETES,
                self.optics.aperture_mm as f32,
            );
        } else {
            star_draw::paint_point_eyepiece(
                &self.sprites,
                painter,
                at,
                guest.magnitude as f32,
                egui::Color32::from_rgb(220, 220, 210),
                optics.limiting_mag,
                star_fov,
                1.0,
                self.optics.aperture_mm as f32,
            );
        }
        if let Some(system) = satellites::system(guest.body, jd) {
            paint_system_moons(
                &mut self.moons,
                ui,
                painter,
                at,
                sign,
                scale,
                ppp,
                minute,
                &system,
                sight,
                &self.sprites,
                star_fov,
            );
        }
    }

    fn star_los(&self, jd: f64, app: &Appearance) -> Vec3 {
        if self.target != Body::Moon {
            return -app.orientation.to_observer;
        }
        self.observer_site()
            .as_ref()
            .and_then(|site| ephemerides_gen::topocentric_moon_dir(jd, site))
            .unwrap_or_else(|| -app.orientation.to_observer)
    }

    fn observer_site(&self) -> Option<crate::geolocation::ObserverSite> {
        self.geo.lock().ok().and_then(|geo| match &*geo {
            GeoStatus::Ready(site) => Some(site.clone()),
            _ => None,
        })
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

/// Borne le cercle : entier dans la zone s'il y tient, sinon déplaçable jusqu'à ses bords.
fn clamp_circle_offset(room: egui::Rect, radius: f32, offset: egui::Vec2) -> egui::Vec2 {
    let limit_x = (radius - room.width() * 0.5).abs();
    let limit_y = (radius - room.height() * 0.5).abs();
    egui::vec2(
        offset.x.clamp(-limit_x, limit_x),
        offset.y.clamp(-limit_y, limit_y),
    )
}

fn ocular_circle(room: egui::Rect, radius: f32, offset: egui::Vec2) -> Ocular {
    let center = room.center() + offset;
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
        parametres_visuels::lumiere_lune_hors_ecran_lune(light)
    } else {
        light
    };
    vision::scale_disk(&mut color, gain);
    color
}

/// La Lune : même carte que l'écran Lune, sans halo. L'éclat suit la pupille de sortie.
/// Les planètes : disque net, halo flouté, puis anneaux de Saturne par-dessus.
fn compose_disk(
    body: Body,
    north_up: &RgbaImage,
    rings_up: Option<&RgbaImage>,
    north_down: bool,
    light: f32,
    radius_px: i32,
) -> egui::ColorImage {
    let globe = finish_disk(body, north_up, north_down, light);
    if body == Body::Moon {
        return globe;
    }
    let outer = bodies::outer_radius(telescope_rings(body));
    let radius = crate::disk::fitted_radius(f64::from(radius_px), outer, PLANET_MAX_SIDE);
    let mut image = if matches!(body, Body::Uranus | Body::Neptune) {
        halo::pad_like(&globe, radius)
    } else {
        halo::apply(&globe, radius)
    };
    if let Some(rings_up) = rings_up {
        let rings = finish_disk(body, rings_up, north_down, light);
        let padded = halo::pad_like(&rings, radius);
        image = halo::over(&image, &padded);
    }
    image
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

/// Déplacement du cercle : W le monte, S le descend, A à gauche, D à droite.
fn pan_factor(magnification: f64) -> f32 {
    let mag = magnification.max(1.0);
    let linear = PAN_REF_MAG / mag;
    let eased = if mag <= PAN_REF_MAG {
        linear
    } else {
        linear.sqrt()
    };
    eased.clamp(PAN_FACTOR_MIN, PAN_FACTOR_MAX) as f32
}

fn pan_keys(keys: view_keys::ViewKeys, magnification: f64) -> egui::Vec2 {
    let step = PAN_PX_PER_SEC * keys.dt * pan_factor(magnification);
    let mut delta = egui::Vec2::ZERO;
    if keys.zoom_in {
        delta.y -= step;
    }
    if keys.zoom_out {
        delta.y += step;
    }
    if keys.left {
        delta.x -= step;
    }
    if keys.right {
        delta.x += step;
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
        format!("Vue depuis la Terre, {north}. W/S/A/D déplacent le cercle. Le glisser déplace la vue dans le cercle."),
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

fn telescope_hover_info(
    pointer: egui::Pos2,
    target: Body,
    jd: f64,
    app: &Appearance,
    magnitude: f64,
    system: Option<&MoonSystem>,
    guests: &[GuestBody],
    stars: &[star_catalog::ProjectedStar],
    object_center: egui::Pos2,
    sign: f32,
    scale: f64,
    star_fov: f32,
    limiting_mag: f64,
) -> Option<crate::star_info::InfoBubble> {
    let sky_pos = |east: f64, north: f64| {
        object_center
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
    let viewpoint = crate::state::Viewpoint::Earth;
    for guest in guests.iter().filter(|g| g.distance_au < app.distance_au) {
        if guest.magnitude > limiting_mag {
            continue;
        }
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
    if let Some(system) = system {
        for moon in system.moons.iter().filter(|m| !m.hidden) {
            if moon.magnitude > limiting_mag {
                continue;
            }
            let at = sky_pos(moon.east_arcsec, moon.north_arcsec);
            let radius = ((moon.diameter_arcsec * scale) as f32 * 0.5).max(8.0);
            consider(
                &mut best,
                2,
                at,
                radius,
                crate::star_info::from_natural_moon(moon, target, at),
            );
        }
    }
    let disk_r = ((app.eq_diameter_arcsec * scale) as f32 * 0.5).max(9.0);
    let target_bubble = if target == Body::Moon {
        crate::star_info::from_appearance(Body::Moon, jd, app, object_center, false)
    } else {
        crate::star_info::from_appearance(target, jd, app, object_center, false)
    };
    let _ = magnitude;
    consider(&mut best, 2, object_center, disk_r, target_bubble);
    for guest in guests.iter().filter(|g| g.distance_au >= app.distance_au) {
        if guest.magnitude > limiting_mag {
            continue;
        }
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
    if let Some((_, _, bubble)) = best {
        return Some(bubble);
    }
    crate::star_info::hover_star(
        pointer,
        stars,
        object_center,
        sign,
        sign,
        scale,
        star_fov,
    )
}

fn paint_system_moons(
    moons: &mut MoonPainter,
    ui: &egui::Ui,
    painter: &egui::Painter,
    center: egui::Pos2,
    sign: f32,
    scale: f64,
    ppp: f64,
    minute: i64,
    system: &MoonSystem,
    sight: TelescopeSight,
    sprites: &StarSprites,
    star_fov: f32,
) {
    for moon in &system.moons {
        if moon.magnitude > sight.limiting_mag {
            continue;
        }
        if let Some(shadow) = moon.shadow {
            MoonPainter::paint_shadow(painter, center, sign, scale, &shadow);
        }
    }
    for moon in &system.moons {
        moons.paint_moon(
            painter,
            ui.ctx(),
            center,
            sign,
            scale,
            ppp,
            minute,
            moon,
            false,
            LABEL,
            Some(sight),
            Some(sprites),
            star_fov,
            false,
        );
    }
}

fn paint_telescope_stars(
    painter: &egui::Painter,
    sprites: &StarSprites,
    center: egui::Pos2,
    sign: f32,
    scale: f64,
    stars: &[star_catalog::ProjectedStar],
    limiting_mag: f64,
    fov_deg: f32,
    aperture_mm: f32,
) {
    if scale <= 0.0 || stars.is_empty() {
        return;
    }
    let scale = scale as f32;
    for star in stars {
        let color = star_catalog::color_for_bv(star.bv);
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
            color,
            limiting_mag,
            fov_deg,
            1.0,
            aperture_mm,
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
        assert!(slow.y < 0.0);
        assert!(fast.y < slow.y);
        assert_eq!(slow.x, 0.0);
    }

    #[test]
    fn high_magnification_keeps_a_usable_pan_speed() {
        let keys = view_keys::ViewKeys {
            dt: 1.0,
            zoom_in: true,
            ..view_keys::ViewKeys::default()
        };
        let opening = pan_keys(keys, 50.0);
        let high = pan_keys(keys, 400.0);
        let extreme = pan_keys(keys, 1200.0);
        assert!(
            high.y.abs() > opening.y.abs() * 0.55,
            "à 400× le pointage reste trop lent : {} contre {}",
            high.y,
            opening.y
        );
        assert!(
            (high.y - extreme.y).abs() < 0.01,
            "le plancher doit tenir au-delà de 400× : {} contre {}",
            high.y,
            extreme.y
        );
        assert!(
            high.y.abs() > 80.0,
            "vitesse à 400× trop basse : {}",
            high.y
        );
    }

    #[test]
    fn wasd_moves_the_circle_with_the_keys() {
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
        assert!(up.y < 0.0);
        assert!(left.x < 0.0);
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
        let circle = ocular_circle(room, radius_100, egui::Vec2::ZERO);
        assert!((circle.center.x - 450.0).abs() < 0.1);
        assert!((circle.center.y - 250.0).abs() < 0.1);
    }

    #[test]
    fn mars_jupiter_conjunction_puts_jupiter_in_the_mars_field() {
        let when = chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2027, 3, 31, 8, 8, 0)
            .single()
            .expect("date");
        let jd = ephemeris::julian_day_utc(when);
        let mars = ephemeris::appearance(Body::Mars, jd);
        let los = -mars.orientation.to_observer;
        let guests = guests_in_field(Body::Mars, los, jd, None, 5.0 * 3600.0);
        let jupiter = guests
            .iter()
            .find(|guest| guest.body == Body::Jupiter)
            .expect("Jupiter dans un champ de 10° autour de Mars");
        let sep = jupiter.east_arcsec.hypot(jupiter.north_arcsec);
        assert!(
            sep < 5.0 * 3600.0,
            "séparation Mars-Jupiter {sep}″ hors du champ"
        );
        assert!(
            guests.iter().all(|guest| guest.body != Body::Mars),
            "la cible ne doit pas être redessinée comme invitée"
        );
    }

    #[test]
    fn moon_compose_keeps_the_disk_without_a_halo() {
        let side = 48_u32;
        let mut north_up = RgbaImage::new(side, side);
        for y in 0..side {
            for x in 0..side {
                let dx = x as i32 - 24;
                let dy = y as i32 - 24;
                if dx * dx + dy * dy <= 18 * 18 {
                    let night = x < 20;
                    north_up.put_pixel(
                        x,
                        y,
                        image::Rgba(if night {
                            [28, 28, 26, 255]
                        } else {
                            [190, 190, 184, 255]
                        }),
                    );
                }
            }
        }
        let image = compose_disk(
            Body::Moon,
            &north_up,
            None,
            false,
            vision::NORMAL_MOON_LIGHT,
            18,
        );
        assert_eq!(image.size, [side as usize, side as usize]);
        let night = image.pixels[24 * image.size[0] + 10];
        let day = image.pixels[24 * image.size[0] + 32];
        assert!(night.a() == 255, "le côté nuit doit rester opaque");
        assert!(
            night.r() > 8,
            "la lumière cendrée de l'écran Lune a disparu : {}",
            night.r()
        );
        assert!(
            day.r() > night.r() + 40,
            "le côté jour a perdu son contraste"
        );
        let beside = 24 * image.size[0] + 2;
        assert_eq!(
            image.pixels[beside].a(),
            0,
            "un halo est encore dessiné autour de la Lune"
        );
    }

    #[test]
    fn moon_disk_follows_the_exit_pupil() {
        let side = 48_u32;
        let mut north_up = RgbaImage::new(side, side);
        for y in 0..side {
            for x in 0..side {
                let dx = x as i32 - 24;
                let dy = y as i32 - 24;
                if dx * dx + dy * dy <= 18 * 18 {
                    north_up.put_pixel(x, y, image::Rgba([170, 170, 164, 255]));
                }
            }
        }
        let light_50 = telescope_optics::moon_disk_light(50.0 / 20.0, vision::NORMAL_MOON_LIGHT);
        let light_400 = telescope_optics::moon_disk_light(400.0 / 20.0, vision::NORMAL_MOON_LIGHT);
        let dim = compose_disk(Body::Moon, &north_up, None, false, light_50, 18);
        let bright = compose_disk(Body::Moon, &north_up, None, false, light_400, 18);
        let day = 24 * dim.size[0] + 32;
        assert!(
            bright.pixels[day].r() > dim.pixels[day].r() + 30,
            "Lune 50 mm {} 400 mm {}",
            dim.pixels[day].r(),
            bright.pixels[day].r()
        );
        assert!(dim.pixels[day].r() > 40, "Lune trop sombre à 50 mm");
    }

    #[test]
    fn planet_disk_gain_separates_fifty_and_four_hundred() {
        let mag = 1000.0 / 50.0;
        let gain_50 = telescope_optics::planet_layer_gain(-2.4, 50.0 / mag);
        let gain_400 = telescope_optics::planet_layer_gain(-2.4, 400.0 / mag);
        assert!(
            gain_400 > gain_50 + 0.45,
            "Jupiter 50 mm {gain_50} 400 mm {gain_400}"
        );
        // Un albédo de 180 ne doit pas saturer des deux côtés.
        let pixel_50 = (180.0 * gain_50).min(255.0);
        let pixel_400 = (180.0 * gain_400).min(255.0);
        assert!(
            pixel_400 > pixel_50 + 25.0,
            "pixel 50 mm {pixel_50} 400 mm {pixel_400}"
        );
    }

    #[test]
    fn circle_stays_reachable_when_moved() {
        let room = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 500.0));
        let small = ocular_radius(room, 50);
        let moved = clamp_circle_offset(room, small, egui::vec2(80.0, 80.0));
        let placed = ocular_circle(room, small, moved);
        assert!(placed.square.right() <= room.right() + 0.1);
        assert!(placed.square.bottom() <= room.bottom() + 0.1);
        assert!(moved.x > 0.0 && moved.y > 0.0);

        let large = ocular_radius(room, 100);
        let max_offset = large - room.height() * 0.5;
        let down = clamp_circle_offset(room, large, egui::vec2(10_000.0, 10_000.0));
        let up = clamp_circle_offset(room, large, egui::vec2(-10_000.0, -10_000.0));
        assert!((down.y - max_offset).abs() < 0.1);
        assert!((up.y + max_offset).abs() < 0.1);
        assert_eq!(down.x, 0.0);
        let top = ocular_circle(room, large, down);
        assert!((top.square.top() - room.top()).abs() < 0.1);
        let bottom = ocular_circle(room, large, up);
        assert!((bottom.square.bottom() - room.bottom()).abs() < 0.1);
    }
}
