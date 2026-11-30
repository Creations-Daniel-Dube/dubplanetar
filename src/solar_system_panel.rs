//! Système solaire vu du pôle Nord écliptique, à la date partagée.
//! Soleil à l'échelle UA de la carte ; planètes en proportions réelles entre elles.
//! Chaque planète est une projection polaire IAU.

use std::collections::HashMap;
use std::sync::Arc;

use image::RgbaImage;

use crate::animation;
use crate::bodies::{self, Body};
use crate::disk::{self, DiskInput};
use crate::ephemeris;
use crate::panel::Panel;
use crate::state::{self, Observation};

const HEADER_H: f32 = 118.0;
const LABEL: egui::Color32 = egui::Color32::from_rgb(235, 235, 240);
const DIM: egui::Color32 = egui::Color32::from_rgb(180, 190, 205);
const SKY_GREEN: egui::Color32 = egui::Color32::from_rgb(40, 220, 80);
const ORBIT: egui::Color32 = egui::Color32::from_rgb(70, 85, 110);
const RESET_ZOOM: &str = "Grossissement par défaut";

/// Champ en UA à zoom = 1 (Neptune ~30 UA + marge).
const FIELD_AU: f64 = 70.0;
const ZOOM_MIN: f64 = 0.5;
/// Assez pour grossir le Soleil (échelle UA) jusqu'à le voir clairement.
const ZOOM_MAX: f64 = 8_000.0;
const ORBIT_SAMPLES: usize = 288;
const DAYS_PER_YEAR: f64 = 365.25;
/// Rayon équatorial du raster polaire (qualité d'icône).
const POLAR_RADIUS_PX: f64 = 96.0;
const POLAR_MAX_SIDE: i32 = 512;
/// Rayon du globe de Jupiter à zoom = 1 (référence des proportions).
const JUPITER_GLOBE_R: f64 = 20.0;
const JUPITER_EQ_KM: f64 = 71_492.0;

const PLANETS: [Body; 8] = [
    Body::Mercury,
    Body::Venus,
    Body::Earth,
    Body::Mars,
    Body::Jupiter,
    Body::Saturn,
    Body::Uranus,
    Body::Neptune,
];

pub struct SolarSystemPanel {
    zoom: f64,
    pan_x_au: f64,
    pan_y_au: f64,
    show_orbits: bool,
    sun: Option<CachedTex>,
    maps: HashMap<Body, StoredMap>,
    planets: HashMap<Body, CachedPlanet>,
    orbits: HashMap<Body, Vec<[f64; 2]>>,
    orbits_day: Option<i64>,
}

impl Default for SolarSystemPanel {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan_x_au: 0.0,
            pan_y_au: 0.0,
            show_orbits: true,
            sun: None,
            maps: HashMap::new(),
            planets: HashMap::new(),
            orbits: HashMap::new(),
            orbits_day: None,
        }
    }
}

struct CachedTex {
    stamp: Option<(u64, u64)>,
    texture: egui::TextureHandle,
}

struct StoredMap {
    stamp: Option<(u64, u64)>,
    image: Option<Arc<RgbaImage>>,
}

struct CachedPlanet {
    day: i64,
    stamp: Option<(u64, u64)>,
    texture: egui::TextureHandle,
}

impl Panel for SolarSystemPanel {
    fn id(&self) -> &'static str {
        "solar-system"
    }

    fn label(&self) -> &'static str {
        "Système Solaire"
    }

    fn ui(&mut self, ui: &mut egui::Ui, observation: &mut Observation) {
        let full = ui.available_rect_before_wrap();
        if full.width() < 200.0 || full.height() < 240.0 {
            return;
        }
        ui.allocate_rect(full, egui::Sense::hover());

        let content = animation::content_rect(full);
        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&chrono::Utc));
        let day = jd.floor() as i64;
        let painter = ui.painter().clone();
        paint_header(&painter, full, observation);

        let room = map_room(content);
        let response = ui.interact(
            room,
            ui.scope_id().with("solar-system-map"),
            egui::Sense::click_and_drag(),
        );

        magnify(ui, response.hovered(), &mut self.zoom);
        let side = f64::from(room.width().min(room.height()));
        let px_per_au = (side / FIELD_AU) * self.zoom;

        if response.dragged_by(egui::PointerButton::Primary) && px_per_au > 0.0 {
            let delta = response.drag_delta();
            self.pan_x_au -= f64::from(delta.x) / px_per_au;
            self.pan_y_au += f64::from(delta.y) / px_per_au;
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        ui.put(
            egui::Rect::from_min_size(
                egui::pos2(full.left() + 16.0, full.top() + 86.0),
                egui::vec2(168.0, 22.0),
            ),
            egui::Checkbox::new(&mut self.show_orbits, "Afficher les orbites"),
        );
        place_reset_button(
            ui,
            reset_zoom_rect(ui, full),
            &mut self.zoom,
            &mut self.pan_x_au,
            &mut self.pan_y_au,
        );

        self.ensure_sun(ui.ctx());
        self.ensure_maps();
        self.ensure_polar_disks(ui.ctx(), jd, day);
        self.ensure_orbits(jd, day);

        let clip = painter.with_clip_rect(room);
        clip.rect_filled(room, 0.0, egui::Color32::BLACK);

        let view = room.center();
        let to_screen = |x_au: f64, y_au: f64| -> egui::Pos2 {
            egui::pos2(
                view.x + ((x_au - self.pan_x_au) * px_per_au) as f32,
                view.y - ((y_au - self.pan_y_au) * px_per_au) as f32,
            )
        };

        if self.show_orbits {
            for body in PLANETS {
                if let Some(pts) = self.orbits.get(&body) {
                    paint_orbit(&clip, pts, to_screen);
                }
            }
        }

        let size_scale = self.zoom.sqrt();
        let sun_pos = to_screen(0.0, 0.0);
        // Soleil à l'échelle des distances (UA) : minuscule en vue d'ensemble.
        let sun_r = (ephemeris::solar_radius_au() * px_per_au) as f32;
        if sun_r >= 0.75 {
            if let Some(sun) = &self.sun {
                let rect =
                    egui::Rect::from_center_size(sun_pos, egui::vec2(sun_r * 2.0, sun_r * 2.0));
                clip.image(
                    sun.texture.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else {
                clip.circle_filled(sun_pos, sun_r, egui::Color32::from_rgb(255, 200, 60));
            }
        } else {
            clip.circle_filled(sun_pos, 1.5, egui::Color32::from_rgb(255, 220, 80));
        }
        clip.text(
            sun_pos + egui::vec2(sun_r.max(1.5) + 4.0, -6.0),
            egui::Align2::LEFT_CENTER,
            "Soleil",
            egui::FontId::proportional(13.0),
            LABEL,
        );

        for body in PLANETS {
            let pos = ephemeris::heliocentric_ecliptic(body, jd);
            let screen = to_screen(pos.x, pos.y);
            let extent = body.canvas_extent() as f32;
            let globe_r = planet_globe_radius_px(body, size_scale);
            let diam = globe_r * 2.0 * extent;
            if let Some(tex) = self.planets.get(&body) {
                let rect = egui::Rect::from_center_size(screen, egui::vec2(diam, diam));
                clip.image(
                    tex.texture.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else {
                let [cr, cg, cb] = body.albedo();
                clip.circle_filled(screen, globe_r, egui::Color32::from_rgb(cr, cg, cb));
            }
            clip.text(
                screen + egui::vec2(diam * 0.5 + 4.0, -4.0),
                egui::Align2::LEFT_CENTER,
                body.name_fr(),
                egui::FontId::proportional(12.0),
                LABEL,
            );
        }

        paint_scale(&clip, room, px_per_au);
        animation::bar(ui, observation, full);
    }
}

impl SolarSystemPanel {
    fn ensure_sun(&mut self, ctx: &egui::Context) {
        let sun_stamp = bodies::texture_stamp_stem("sun");
        let need = match &self.sun {
            None => true,
            Some(c) => c.stamp != sun_stamp,
        };
        if !need {
            return;
        }
        if let Some(img) = bodies::load_texture_stem("sun") {
            let color = circular_color_image(&img);
            let texture = ctx.load_texture("solar-sun", color, egui::TextureOptions::LINEAR);
            self.sun = Some(CachedTex {
                stamp: sun_stamp,
                texture,
            });
        } else {
            self.sun = None;
        }
    }

    fn ensure_maps(&mut self) {
        for body in PLANETS {
            let stamp = bodies::texture_stamp(body);
            let need = match self.maps.get(&body) {
                None => true,
                Some(m) => m.stamp != stamp,
            };
            if !need {
                continue;
            }
            let image = stamp.and_then(|_| bodies::load_texture(body)).map(Arc::new);
            self.maps.insert(body, StoredMap { stamp, image });
        }
    }

    fn ensure_polar_disks(&mut self, ctx: &egui::Context, jd: f64, day: i64) {
        for body in PLANETS {
            let stamp = self.maps.get(&body).and_then(|m| m.stamp);
            let need = match self.planets.get(&body) {
                None => true,
                Some(c) => c.day != day || c.stamp != stamp,
            };
            if !need {
                continue;
            }
            let texture_ref = self
                .maps
                .get(&body)
                .and_then(|m| m.image.as_ref())
                .map(|a| a.as_ref());
            let orientation = ephemeris::polar_orientation(body, jd);
            let img = disk::render_disk(
                &DiskInput {
                    orientation: &orientation,
                    flattening: body.flattening(),
                    albedo: body.albedo(),
                    texture: texture_ref,
                    lon_offset_turns: body.texture_lon_offset(),
                    bump: None,
                    rings: body.ring_zones(),
                    draw_axis: false,
                },
                POLAR_RADIUS_PX,
                POLAR_MAX_SIDE,
            );
            let color = rgba_to_color_image(&img);
            let name = format!("solar-polar-{}", body.file_stem());
            if let Some(cached) = self.planets.get_mut(&body) {
                cached.texture.set(color, egui::TextureOptions::LINEAR);
                cached.day = day;
                cached.stamp = stamp;
            } else {
                let texture = ctx.load_texture(name, color, egui::TextureOptions::LINEAR);
                self.planets.insert(
                    body,
                    CachedPlanet {
                        day,
                        stamp,
                        texture,
                    },
                );
            }
        }
    }

    fn ensure_orbits(&mut self, jd: f64, day: i64) {
        if self.orbits_day == Some(day) && self.orbits.len() == PLANETS.len() {
            return;
        }
        self.orbits.clear();
        for body in PLANETS {
            self.orbits.insert(body, sample_orbit(body, jd));
        }
        self.orbits_day = Some(day);
    }
}

fn sample_orbit(body: Body, jd: f64) -> Vec<[f64; 2]> {
    let period_days = sidereal_period_years(body) * DAYS_PER_YEAR;
    let half = period_days * 0.5;
    let mut pts = Vec::with_capacity(ORBIT_SAMPLES + 1);
    for i in 0..=ORBIT_SAMPLES {
        let t = jd - half + period_days * (i as f64) / (ORBIT_SAMPLES as f64);
        let p = ephemeris::heliocentric_ecliptic(body, t);
        pts.push([p.x, p.y]);
    }
    pts
}

fn sidereal_period_years(body: Body) -> f64 {
    match body {
        Body::Mercury => 0.240_846_7,
        Body::Venus => 0.615_197_26,
        Body::Earth => 1.000_017_4,
        Body::Mars => 1.880_847_6,
        Body::Jupiter => 11.862_615,
        Body::Saturn => 29.447_498,
        Body::Uranus => 84.016_846,
        Body::Neptune => 164.791_32,
        Body::Moon => 0.074_8,
    }
}

fn paint_orbit(
    painter: &egui::Painter,
    pts: &[[f64; 2]],
    to_screen: impl Fn(f64, f64) -> egui::Pos2,
) {
    if pts.len() < 2 {
        return;
    }
    let stroke = egui::Stroke::new(1.0, ORBIT);
    for window in pts.windows(2) {
        let a = to_screen(window[0][0], window[0][1]);
        let b = to_screen(window[1][0], window[1][1]);
        painter.line_segment([a, b], stroke);
    }
}

/// Rayon du globe (sans anneaux), proportions réelles par rapport à Jupiter.
fn planet_globe_radius_px(body: Body, size_scale: f64) -> f32 {
    let (eq, _) = body.radii_km();
    let rel = eq / JUPITER_EQ_KM;
    ((JUPITER_GLOBE_R * rel * size_scale) as f32).clamp(3.0, 48.0)
}

fn circular_color_image(img: &RgbaImage) -> egui::ColorImage {
    let w = img.width().min(256).max(1);
    let h = img.height().min(256).max(1);
    let side = w.min(h);
    let resized =
        image::imageops::resize(img, side, side, image::imageops::FilterType::Triangle);
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    let cx = (side as f32 - 1.0) * 0.5;
    let cy = (side as f32 - 1.0) * 0.5;
    let r2 = (side as f32 * 0.5).powi(2);
    for y in 0..side {
        for x in 0..side {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let p = resized.get_pixel(x, y).0;
            if dx * dx + dy * dy <= r2 {
                pixels.extend_from_slice(&p);
            } else {
                pixels.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([side as usize, side as usize], &pixels)
}

fn rgba_to_color_image(img: &RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    )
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
    pan_x: &mut f64,
    pan_y: &mut f64,
) {
    let enabled = (*zoom - 1.0).abs() > 1.0e-3 || pan_x.abs() > 1.0e-6 || pan_y.abs() > 1.0e-6;
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            if ui
                .add_sized(rect.size(), egui::Button::new(RESET_ZOOM))
                .clicked()
            {
                *zoom = 1.0;
                *pan_x = 0.0;
                *pan_y = 0.0;
            }
        });
    });
}

fn map_room(full: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(full.left() + 12.0, full.top() + HEADER_H),
        egui::pos2(full.right() - 12.0, full.bottom() - 8.0),
    )
}

fn paint_header(painter: &egui::Painter, full: egui::Rect, observation: &Observation) {
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 12.0),
        egui::Align2::LEFT_TOP,
        "Système Solaire",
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
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 64.0),
        egui::Align2::LEFT_TOP,
        "Vue Nord. Soleil à l'échelle UA ; planètes en proportions. Molette + glisser.",
        egui::FontId::proportional(14.0),
        DIM,
    );
}

fn paint_scale(painter: &egui::Painter, room: egui::Rect, px_per_au: f64) {
    if px_per_au <= 0.0 {
        return;
    }
    let candidates = [0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0];
    let target = 80.0;
    let mut best = 1.0;
    let mut best_err = f64::MAX;
    for &au in &candidates {
        let px = au * px_per_au;
        let err = (px - target).abs();
        if err < best_err {
            best_err = err;
            best = au;
        }
    }
    let len = (best * px_per_au) as f32;
    let y = room.bottom() - 18.0;
    let x0 = room.left() + 16.0;
    let x1 = x0 + len;
    let stroke = egui::Stroke::new(1.5, DIM);
    painter.line_segment([egui::pos2(x0, y), egui::pos2(x1, y)], stroke);
    painter.line_segment(
        [egui::pos2(x0, y - 4.0), egui::pos2(x0, y + 4.0)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(x1, y - 4.0), egui::pos2(x1, y + 4.0)],
        stroke,
    );
    let label = if best >= 1.0 {
        format!("{best:.0} UA")
    } else {
        format!("{best} UA")
    };
    painter.text(
        egui::pos2((x0 + x1) * 0.5, y - 8.0),
        egui::Align2::CENTER_BOTTOM,
        label,
        egui::FontId::proportional(12.0),
        DIM,
    );
}
