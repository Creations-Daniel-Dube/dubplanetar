// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-23        *
// ***************************************************
//! Fenêtre d'une planète vue depuis la Terre, ouverte depuis le Système Solaire.

use std::sync::Arc;
use std::time::Duration;

use image::RgbaImage;

use crate::bodies::{self, Body};
use crate::ephemeris::{self, Appearance};
use crate::parametres_visuels;
use crate::raster_pump::{self, DiskJob, RasterPump};
use crate::star_catalog;
use crate::star_draw::{self, StarSprites};
use crate::state::{self, Observation, Viewpoint};
use crate::vision;

const LABEL: egui::Color32 = egui::Color32::from_rgb(235, 235, 240);
const DIM: egui::Color32 = egui::Color32::from_rgb(180, 190, 205);

pub struct PlanetViewWindow {
    pump: RasterPump,
    token: u64,
    pending: Option<RasterKey>,
    cache: Option<Cached>,
    map: Option<StoredMap>,
    close_request: bool,
    shown: Option<Body>,
    sprites: StarSprites,
}

struct StoredMap {
    body: Body,
    stamp: Option<(u64, u64)>,
    image: Option<Arc<RgbaImage>>,
}

#[derive(Clone, PartialEq, Eq)]
struct RasterKey {
    body: Body,
    minute: i64,
    radius_px: i32,
    stamp: Option<(u64, u64)>,
    axis: bool,
    /// Longitude JGRS reçue. 0 hors Jupiter.
    grs_gen: u64,
}

struct Cached {
    key: RasterKey,
    north_down: bool,
    north_up: RgbaImage,
    texture: egui::TextureHandle,
}

impl PlanetViewWindow {
    pub fn new() -> Self {
        Self {
            pump: RasterPump::new(),
            token: 0,
            pending: None,
            cache: None,
            map: None,
            close_request: false,
            shown: None,
            sprites: StarSprites::new(),
        }
    }

    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        observation: &mut Observation,
        body: &mut Option<Body>,
    ) {
        if *body != self.shown {
            self.shown = *body;
        }
        let Some(planet) = *body else {
            return;
        };
        if planet == Body::Earth {
            *body = None;
            self.shown = None;
            return;
        }

        let mut open = true;
        let title = format!("{} vue depuis la Terre", planet.name_fr());
        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&chrono::Utc));
        let app = ephemeris::appearance_from(planet, Viewpoint::Earth, jd);
        egui::Window::new(title)
            .id(egui::Id::unique("planet-view-window"))
            .open(&mut open)
            .default_size([520.0, 580.0])
            .min_size([360.0, 400.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                self.contents(ui, observation, planet, jd, &app);
            });
        if !open || self.close_request {
            *body = None;
            self.shown = None;
            self.close_request = false;
            self.pending = None;
            self.cache = None;
        }
    }

    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        observation: &mut Observation,
        planet: Body,
        jd: f64,
        app: &Appearance,
    ) {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_request = true;
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut observation.north_down, "Nord vers le bas");
            ui.checkbox(&mut observation.show_pole_axis, "Axe du pôle");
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
        ui.label(
            egui::RichText::new(format!(
                "Distance {:.3} UA · diamètre {:.2}\" · phase {:.0} %  ·  Échap ferme la fenêtre.",
                app.distance_au,
                app.eq_diameter_arcsec,
                app.illuminated * 100.0
            ))
            .color(DIM)
            .size(13.0),
        );
        ui.add_space(6.0);

        let sky = ui.available_rect_before_wrap();
        if sky.width() < 40.0 || sky.height() < 40.0 {
            return;
        }
        let response = ui.allocate_rect(sky, egui::Sense::click());

        let ppp = f64::from(ui.ctx().pixels_per_point());
        let side = f64::from(sky.width().min(sky.height())) * 0.88;
        let radius_px = (side * 0.5 * ppp).round().clamp(24.0, 480.0) as i32;
        let minute = (jd * 1440.0).round() as i64;
        let busy = self.sync(
            ui.ctx(),
            planet,
            app,
            minute,
            jd,
            radius_px,
            observation.north_down,
            observation.show_pole_axis,
        );
        if busy {
            observation.waiting_for_image = true;
            ui.ctx().request_repaint_after(Duration::from_millis(40));
            // Pas de pastille pendant l'animation / les pas : on garde l'image précédente.
            if self.cache.is_none() {
                raster_pump::paint_busy(ui.painter(), sky);
            }
        }
        let painter = ui.painter().with_clip_rect(sky);
        painter.rect_filled(sky, 0.0, egui::Color32::BLACK);
        let center = sky.center();
        let px_per_as = (side * 0.5) / app.eq_diameter_arcsec.max(0.01);
        let sign: f32 = if observation.north_down { 1.0 } else { -1.0 };
        let half_field = star_catalog::half_field_from_rect(sky, px_per_as, 0.0, 0.0);
        let los = -app.orientation.to_observer;
        let field_stars =
            star_catalog::stars_in_fov_view(los, half_field, observation.show_faint_stars);
        self.sprites.ensure(ui.ctx());
        let fov = star_draw::fov_for_magnification(1.0);
        star_draw::paint_projected(
            &self.sprites,
            &painter,
            center,
            sign,
            sign,
            px_per_as,
            &field_stars,
            star_draw::catalog_limit(observation.show_faint_stars),
            fov,
        );
        let disk_rect = self.cache.as_ref().map(|cached| {
            let [w, h] = cached.texture.size();
            let ppp_f = ui.ctx().pixels_per_point();
            let display = egui::vec2(w as f32 / ppp_f, h as f32 / ppp_f);
            egui::Rect::from_center_size(center, display)
        });
        if let (Some(cached), Some(rect)) = (&self.cache, disk_rect) {
            painter.image(
                cached.texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        if let Some(pointer) = crate::star_info::hover_pointer(&response) {
            let bubble = if disk_rect.is_some_and(|rect| rect.contains(pointer))
                || crate::star_info::hit_circle(pointer, center, 10.0)
            {
                Some(crate::star_info::from_body(
                    planet,
                    jd,
                    Viewpoint::Earth,
                    pointer,
                    false,
                ))
            } else {
                crate::star_info::hover_star(
                    pointer,
                    &field_stars,
                    center,
                    sign,
                    sign,
                    px_per_as,
                    fov,
                )
            };
            if let Some(bubble) = bubble {
                crate::star_info::show_hover(ui, &bubble);
            }
        }
    }

    fn sync(
        &mut self,
        ctx: &egui::Context,
        body: Body,
        app: &Appearance,
        minute: i64,
        jd: f64,
        radius_px: i32,
        north_down: bool,
        show_axis: bool,
    ) -> bool {
        for done in self.pump.poll() {
            if done.token != self.token {
                continue;
            }
            let Some(pending) = self.pending.clone() else {
                continue;
            };
            if body_id(body) != done.id {
                continue;
            }
            self.install(ctx, pending, north_down, done.image);
            self.pending = None;
        }

        let stamp = bodies::texture_stamp(body);
        let key = RasterKey {
            body,
            minute,
            radius_px,
            stamp,
            axis: show_axis,
            grs_gen: if body == Body::Jupiter {
                crate::jgrs::generation()
            } else {
                0
            },
        };
        if let Some(cached) = &mut self.cache {
            if cached.key == key {
                if cached.north_down != north_down {
                    let color = finish_planet(cached.key.body, &cached.north_up, north_down);
                    cached.texture.set(color, egui::TextureOptions::LINEAR);
                    cached.north_down = north_down;
                }
                return false;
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
            draw_axis: show_axis,
            look: crate::disk::look_for(body, jd, app.illuminated),
            radius_px: f64::from(radius_px),
            max_side: 1000,
            split_rings: false,
        });
        self.pending = Some(key);
        true
    }

    fn map_for(&mut self, body: Body, stamp: Option<(u64, u64)>) -> Option<Arc<RgbaImage>> {
        if let Some(stored) = &self.map {
            if stored.body == body && stored.stamp == stamp {
                return stored.image.clone();
            }
        }
        let image = stamp.and_then(|_| bodies::load_texture(body)).map(Arc::new);
        self.map = Some(StoredMap {
            body,
            stamp,
            image: image.clone(),
        });
        image
    }

    fn install(
        &mut self,
        ctx: &egui::Context,
        key: RasterKey,
        north_down: bool,
        north_up: RgbaImage,
    ) {
        let body = key.body;
        let color = finish_planet(body, &north_up, north_down);
        if let Some(cached) = &mut self.cache {
            cached.texture.set(color, egui::TextureOptions::LINEAR);
            cached.key = key;
            cached.north_down = north_down;
            cached.north_up = north_up;
        } else {
            let texture = ctx.load_texture(
                format!("planet-view-{}", body.file_stem()),
                color,
                egui::TextureOptions::LINEAR,
            );
            self.cache = Some(Cached {
                key,
                north_down,
                north_up,
                texture,
            });
        }
    }
}

fn finish_planet(body: Body, north_up: &RgbaImage, north_down: bool) -> egui::ColorImage {
    let mut color = vision::present_disk(north_up, north_down);
    // La fenêtre de détail éclaire déjà la Lune comme une planète (×1,32).
    // Le facteur 1 doit conserver cet éclat.
    let light = if body == Body::Moon {
        parametres_visuels::lumiere_lune_hors_ecran_lune(vision::NORMAL_PLANET_LIGHT)
    } else {
        parametres_visuels::lumiere_planete(vision::NORMAL_PLANET_LIGHT)
    };
    vision::scale_disk(&mut color, light);
    color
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
        Body::Earth => 8,
        Body::Moon => 7,
    }
}
