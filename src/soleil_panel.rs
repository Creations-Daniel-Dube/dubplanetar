// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-05        *
// ***************************************************
//! Le Soleil à l'heure de l'ordinateur, disque plein, taille selon la distance.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use chrono::{Local, Utc};
use image::{Rgba, RgbaImage};

use crate::bodies::{self, Body};
use crate::ephemeris::{self, SunApparent};
use crate::panel::Panel;
use crate::state::{self, Observation, Viewpoint};
use crate::sun_image::{self, Acquired, SunFilter};
use crate::view_keys;
use crate::vision;

const HEADER_H: f32 = 118.0;
const LABEL_H: f32 = 58.0;
const SKY_GREEN: egui::Color32 = egui::Color32::from_rgb(40, 220, 80);
const LABEL: egui::Color32 = egui::Color32::from_rgb(235, 235, 240);
const DIM: egui::Color32 = egui::Color32::from_rgb(180, 190, 205);
/// `1` est la taille à l'ouverture. On ne descend pas en dessous.
const ZOOM_MIN: f64 = 1.0;
/// Même gros plan que la Lune, et au moins de quoi remplir le cadre.
const ZOOM_AT_LEAST: f64 = 8.0;
const ZOOM_CAP: f64 = 32.0;
const RESET_ZOOM: &str = "Grossissement par défaut";
/// Texture Vision réelle : le bloom remplit ce carré ; le noyau en occupe une fraction.
const SUN_FIELD_TEX: usize = 768;
/// Champ horizontal paysage (œil confortable) en Vision réelle Soleil.
const LANDSCAPE_FOV_DEG: f64 = 55.0;
/// Élévation du centre du Soleil au-dessus de l'horizon (Vision réelle).
const SUN_ELEVATION_DEG: f64 = 15.0;
/// Fraction de la hauteur du cadre occupée par la bande sol / horizon.
const HORIZON_FRAC: f32 = 0.34;
/// Côté du bloom affiché / diamètre du disque (Vision réelle paysage).
const LANDSCAPE_BLOOM_SPAN: f32 = 16.0;
/// Texture du halo atmosphérique (Terre / Mars).
const ATMOS_HAZE_TEX: usize = 384;

pub struct SoleilPanel {
    zoom: f64,
    pan: egui::Vec2,
    filter: SunFilter,
    load_generation: u64,
    outgoing: Sender<(u64, Acquired)>,
    incoming: Receiver<(u64, Acquired)>,
    photo: Option<RgbaImage>,
    status: Status,
    texture: Option<egui::TextureHandle>,
    horizon: Option<egui::TextureHandle>,
    horizon_body: Option<Body>,
    /// Halo doux teinté (Terre / Mars), régénéré si le corps change.
    atmosphere_haze: Option<egui::TextureHandle>,
    atmosphere_body: Option<Body>,
    shown_north_down: bool,
    shown_real: bool,
    /// Distance quantifiée (×1000 UA) du dernier fini Vision réelle.
    shown_distance_q: i32,
    /// Diamètre du noyau en pixels dans la dernière texture Vision réelle.
    shown_core_px: i32,
    /// Soleil adapté au ciel diurne (Terre / Mars) : teinte packée, −1 sinon.
    shown_day_sky_key: i32,
}

enum Status {
    Loading,
    Live,
    Cached,
    Failed(String),
}

impl Default for SoleilPanel {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let filter = SunFilter::VisibleLight;
        let load_generation = 1;
        let tx_thread = tx.clone();
        std::thread::spawn(move || {
            let _ = tx_thread.send((load_generation, sun_image::acquire(filter)));
        });
        Self {
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            filter,
            load_generation,
            outgoing: tx,
            incoming: rx,
            photo: None,
            status: Status::Loading,
            texture: None,
            horizon: None,
            horizon_body: None,
            atmosphere_haze: None,
            atmosphere_body: None,
            shown_north_down: false,
            shown_real: false,
            shown_distance_q: -1,
            shown_core_px: -1,
            shown_day_sky_key: -1,
        }
    }
}

impl Panel for SoleilPanel {
    fn id(&self) -> &'static str {
        "soleil"
    }

    fn label(&self) -> &'static str {
        "Soleil"
    }

    fn locks_shared_view(&self) -> bool {
        self.filter != SunFilter::VisibleLight
    }

    fn ui(&mut self, ui: &mut egui::Ui, observation: &mut Observation) {
        let full = ui.available_rect_before_wrap();
        if full.width() < 200.0 || full.height() < 240.0 {
            return;
        }
        ui.allocate_rect(full, egui::Sense::hover());
        self.poll();
        if self.locks_shared_view() {
            lock_filtered_view(observation);
        }

        let now = Local::now();
        let jd = ephemeris::julian_day_utc(now.with_timezone(&Utc));
        let mut sun = ephemeris::sun_apparent_from(jd, observation.viewpoint);
        let painter = ui.painter().clone();

        let room = image_room(full);
        let mercury = ephemeris::sun_apparent_from(jd, Viewpoint::Mercury);
        let real = observation.real_vision;
        let zoom_max = if real {
            landscape_zoom_limit(sun.eq_diameter_arcsec)
        } else {
            let opening = sun_diameter_points(
                room.width().min(room.height()),
                sun.eq_diameter_arcsec,
                mercury.eq_diameter_arcsec,
            );
            sun_zoom_limit(room.width().min(room.height()), opening)
        };
        self.zoom = self.zoom.clamp(ZOOM_MIN, zoom_max);
        let hover = ui.interact(
            room,
            ui.scope_id().with("sun-zoom"),
            egui::Sense::click_and_drag(),
        );
        magnify(ui, hover.hovered(), &mut self.zoom, zoom_max);
        if hover.dragged_by(egui::PointerButton::Primary) {
            self.pan += hover.drag_delta();
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if hover.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let keys = view_keys::read(ui);
        if keys.any() {
            view_keys::apply_zoom(keys, &mut self.zoom, ZOOM_MIN, zoom_max);
            self.pan += keys.pan_px_at(self.zoom);
        }

        let cb = egui::Rect::from_min_size(
            egui::pos2(full.left() + 16.0, full.top() + 86.0),
            egui::vec2(168.0, 22.0),
        );
        ui.put(
            cb,
            egui::Checkbox::new(&mut observation.north_down, "Nord vers le bas"),
        );
        let reset = reset_zoom_rect(ui, full);
        place_reset_button(ui, reset, &mut self.zoom, &mut self.pan);
        let filter_right = full.left() + 400.0;
        if filter_picker(
            ui,
            &mut self.filter,
            full.left() + 188.0,
            full.top() + 84.0,
            filter_right.min(reset.left() - 12.0),
        ) {
            if self.locks_shared_view() {
                lock_filtered_view(observation);
            }
            self.request_image();
        }
        if self.locks_shared_view() {
            lock_filtered_view(observation);
            sun = ephemeris::sun_apparent_from(jd, observation.viewpoint);
        }
        viewpoint_picker(
            ui,
            observation,
            filter_right.min(reset.left() - 12.0) + 8.0,
            full.top() + 84.0,
            reset.left() - 12.0,
            !self.locks_shared_view(),
        );
        paint_header(
            &painter,
            full,
            now,
            observation.north_down,
            observation.viewpoint,
            observation.real_vision,
            self.filter,
            &self.status,
        );

        let tip = if observation.real_vision {
            self.draw_landscape_sun(ui, room, &sun, observation.viewpoint)
        } else {
            self.draw_detailed_sun(ui, room, &sun, &mercury, observation.north_down)
        };
        if let Some(text) = tip {
            hover.on_hover_text(text);
        }
        paint_labels(&painter, full, &sun, observation.real_vision);

        let wait = if matches!(self.status, Status::Loading) {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(1)
        };
        ui.ctx().request_repaint_after(wait);
    }
}

impl SoleilPanel {
    fn draw_detailed_sun(
        &mut self,
        ui: &mut egui::Ui,
        room: egui::Rect,
        sun: &SunApparent,
        mercury: &SunApparent,
        north_down: bool,
    ) -> Option<String> {
        let room_side = room.width().min(room.height());
        let disk = shown_sun_diameter(
            room_side,
            sun.eq_diameter_arcsec,
            mercury.eq_diameter_arcsec,
            self.zoom,
        );
        self.sync_texture(ui.ctx(), north_down, false, sun.distance_au, 0, None);
        if let Some(texture) = self.texture.as_ref() {
            let display = egui::vec2(disk, disk);
            self.pan = clamp_pan(room, display, self.pan);
            let image_rect = egui::Rect::from_center_size(room.center() + self.pan, display);
            ui.painter().with_clip_rect(room).image(
                texture.id(),
                image_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            if ui
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|pos| image_rect.contains(pos))
            {
                return Some(tooltip(sun, false));
            }
        } else if matches!(self.status, Status::Loading) {
            paint_notice(
                ui.painter(),
                room,
                &format!("Téléchargement de l'image SDO ({})…", self.filter.label()),
            );
        }
        None
    }

    fn draw_landscape_sun(
        &mut self,
        ui: &mut egui::Ui,
        room: egui::Rect,
        sun: &SunApparent,
        viewpoint: Viewpoint,
    ) -> Option<String> {
        let body = viewpoint.as_body();
        let day_sky = atmosphere_tint(body);
        let disk = landscape_disk_points(room.width(), sun.eq_diameter_arcsec, self.zoom);
        let field_pts = landscape_field_points(room, disk, sun.distance_au);
        let core_px = sun_core_px(field_pts, disk.max(0.5));
        self.sync_texture(ui.ctx(), false, true, sun.distance_au, core_px, day_sky);
        self.sync_horizon(ui.ctx(), body);
        self.sync_atmosphere_haze(ui.ctx(), body);

        let display = egui::vec2(field_pts, field_pts);
        // Pan borné pour garder le disque (noyau) un peu dans le cadre.
        self.pan = clamp_landscape_pan(room, disk, self.pan);
        // Zoom ancré sur le Soleil : sa position écran reste celle de l'ouverture ;
        // l'horizon descend quand le FOV se resserre (sinon le Soleil sort du cadre).
        let center = landscape_sun_center(room, self.pan);
        let hy = landscape_horizon_y(room, self.zoom, center);
        let image_rect = egui::Rect::from_center_size(center, display);

        let clip = ui.painter().with_clip_rect(room);
        // Ciel d'abord, puis glow clair (n'assombrit jamais le ciel), puis noyau.
        if let Some(tint) = day_sky {
            paint_atmosphere_sky(&clip, room, hy, tint, body);
        }
        paint_horizon_band(&clip, room, hy, self.pan.x, self.horizon.as_ref(), body);
        if let Some(haze) = self.atmosphere_haze.as_ref() {
            let haze_side = field_pts * 1.55;
            let haze_rect = egui::Rect::from_center_size(center, egui::vec2(haze_side, haze_side));
            clip.image(
                haze.id(),
                haze_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        if let Some(texture) = self.texture.as_ref() {
            clip.image(
                texture.id(),
                image_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        ui.input(|i| i.pointer.hover_pos())
            .filter(|pos| room.contains(*pos))
            .map(|_| tooltip(sun, true))
    }

    fn request_image(&mut self) {
        self.load_generation = self.load_generation.wrapping_add(1);
        let generation = self.load_generation;
        let filter = self.filter;
        let tx = self.outgoing.clone();
        self.status = Status::Loading;
        self.photo = None;
        self.texture = None;
        std::thread::spawn(move || {
            let _ = tx.send((generation, sun_image::acquire(filter)));
        });
    }

    fn poll(&mut self) {
        while let Ok((generation, result)) = self.incoming.try_recv() {
            if generation != self.load_generation {
                continue;
            }
            match result {
                Acquired::Live(image) => {
                    self.status = Status::Live;
                    self.photo = Some(image);
                }
                Acquired::Cached(image) => {
                    self.status = Status::Cached;
                    self.photo = Some(image);
                }
                Acquired::Missing(err) => {
                    self.status = Status::Failed(err);
                    self.photo = Some(plain_disk(512));
                }
            }
            self.texture = None;
        }
    }

    fn sync_texture(
        &mut self,
        ctx: &egui::Context,
        north_down: bool,
        real: bool,
        distance_au: f64,
        core_px: usize,
        day_sky: Option<[u8; 3]>,
    ) {
        if !real && self.photo.is_none() {
            return;
        }
        let distance_q = (distance_au * 1000.0).round() as i32;
        let core_q = core_px as i32;
        let day_key = day_sky_key(day_sky);
        let stale = self.shown_north_down != north_down
            || self.shown_real != real
            || self.shown_day_sky_key != day_key
            || (real && (self.shown_distance_q != distance_q || self.shown_core_px != core_q));
        if self.texture.is_some() && !stale {
            return;
        }
        let color = present_sun(
            self.photo.as_ref(),
            north_down,
            real,
            distance_au,
            core_px,
            day_sky,
        );
        if let Some(texture) = &mut self.texture {
            texture.set(color, egui::TextureOptions::LINEAR);
        } else {
            self.texture = Some(ctx.load_texture("sun-disk", color, egui::TextureOptions::LINEAR));
        }
        self.shown_north_down = north_down;
        self.shown_real = real;
        self.shown_distance_q = distance_q;
        self.shown_core_px = core_q;
        self.shown_day_sky_key = day_key;
    }

    fn sync_horizon(&mut self, ctx: &egui::Context, body: Body) {
        if self.horizon_body == Some(body) && self.horizon.is_some() {
            return;
        }
        let color = horizon_color_image(body);
        if let Some(texture) = &mut self.horizon {
            texture.set(color, egui::TextureOptions::LINEAR);
        } else {
            self.horizon =
                Some(ctx.load_texture("sun-horizon", color, egui::TextureOptions::LINEAR));
        }
        self.horizon_body = Some(body);
    }

    fn sync_atmosphere_haze(&mut self, ctx: &egui::Context, body: Body) {
        let Some(tint) = atmosphere_tint(body) else {
            self.atmosphere_haze = None;
            self.atmosphere_body = None;
            return;
        };
        if self.atmosphere_body == Some(body) && self.atmosphere_haze.is_some() {
            return;
        }
        let color = atmosphere_haze_image(tint);
        if let Some(texture) = &mut self.atmosphere_haze {
            texture.set(color, egui::TextureOptions::LINEAR);
        } else {
            self.atmosphere_haze =
                Some(ctx.load_texture("sun-atmosphere-haze", color, egui::TextureOptions::LINEAR));
        }
        self.atmosphere_body = Some(body);
    }
}

/// Diamètre du noyau en pixels pour que, affiché dans le champ, il fasse `disk_pts`.
///
/// Pas de plancher à 3 % : sinon Saturne / Uranus / Neptune collent au même diamètre.
fn sun_core_px(field_pts: f32, disk_pts: f32) -> usize {
    let frac = (disk_pts / field_pts.max(1.0)).clamp(0.004, 0.92);
    let px = (SUN_FIELD_TEX as f32 * frac)
        .round()
        .clamp(4.0, (SUN_FIELD_TEX - 16) as f32) as usize;
    // Quantification douce : pas de 2 px sous 48 px (géantes), pas de 8 au-delà.
    if px < 48 {
        ((px + 1) / 2 * 2).max(4)
    } else {
        ((px + 4) / 8 * 8).max(8)
    }
}

fn present_sun(
    north_up: Option<&RgbaImage>,
    north_down: bool,
    real: bool,
    distance_au: f64,
    core_px: usize,
    day_sky: Option<[u8; 3]>,
) -> egui::ColorImage {
    if real {
        let mut star = vision::sun_star(SUN_FIELD_TEX, core_px.max(4), distance_au);
        // Sur ciel clair, les pixels sombres du bloom assombrissent le fond :
        // on les convertit en glow additif (RGB clair, alpha = énergie).
        if let Some(tint) = day_sky {
            adapt_sun_glow_for_day_sky(&mut star, tint);
        }
        return star;
    }
    let photo = north_up.expect("photo SDO requise hors Vision réelle");
    color_image(photo, north_down)
}

fn day_sky_key(day_sky: Option<[u8; 3]>) -> i32 {
    match day_sky {
        None => -1,
        Some([r, g, b]) => i32::from(r) << 16 | i32::from(g) << 8 | i32::from(b),
    }
}

/// Transforme le bloom « fond noir » en sprite de glow pour ciel diurne.
///
/// Sur noir, RGB sombre × alpha marche. Sur bleu ciel, ça fait un disque gris.
/// Ici RGB reste clair (teinte atmosphère) et seule l'alpha porte l'intensité.
///
/// `egui::Color32` est pré-multiplié : `max(R,G,B)` ≈ l'énergie vue sur fond noir.
fn adapt_sun_glow_for_day_sky(image: &mut egui::ColorImage, tint: [u8; 3]) {
    for px in &mut image.pixels {
        if px.a() == 0 {
            continue;
        }
        let energy = f32::from(u8::max(px.r(), u8::max(px.g(), px.b()))) / 255.0;
        if energy < 0.003 {
            *px = egui::Color32::TRANSPARENT;
            continue;
        }
        // Noyau → blanc ; ailes → teinte atmosphère, toujours lumineux.
        let core = smoothstep_atm(0.35, 0.95, energy);
        let r = (255.0 * core + f32::from(tint[0]) * (1.0 - core)).round() as u8;
        let g = (255.0 * core + f32::from(tint[1]) * (1.0 - core)).round() as u8;
        let b = (255.0 * core + f32::from(tint[2]) * (1.0 - core)).round() as u8;
        let a = (energy.powf(0.62) * 255.0).round().clamp(0.0, 255.0) as u8;
        *px = egui::Color32::from_rgba_unmultiplied(r, g, b, a.max(1));
    }
}

fn horizon_color_image(body: Body) -> egui::ColorImage {
    if let Some(image) = bodies::load_horizon(body) {
        return egui::ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        );
    }
    let [r, g, b] = body.albedo();
    let dark = egui::Color32::from_rgb(
        (u16::from(r) * 2 / 5) as u8,
        (u16::from(g) * 2 / 5) as u8,
        (u16::from(b) * 2 / 5) as u8,
    );
    egui::ColorImage::filled([8, 8], dark)
}

/// Teinte près du Soleil / horizon (Vision réelle paysage).
fn atmosphere_tint(body: Body) -> Option<[u8; 3]> {
    match body {
        Body::Earth => Some([0xFA, 0xFB, 0xF3]),
        Body::Mars => Some([0xFC, 0xE7, 0xE4]),
        _ => None,
    }
}

/// Couleur du zénith (dégradé de ciel) — plus « vrai » que l'aplat unique.
fn atmosphere_zenith(body: Body) -> [u8; 3] {
    match body {
        Body::Earth => [0x8E, 0xC0, 0xE8], // bleu jour
        Body::Mars => [0xD4, 0x9A, 0x78],  // ocre / beurre
        _ => [0x20, 0x20, 0x28],
    }
}

fn paint_atmosphere_sky(
    painter: &egui::Painter,
    room: egui::Rect,
    horizon_screen_y: f32,
    near: [u8; 3],
    body: Body,
) {
    let hy = horizon_screen_y.clamp(room.top(), room.bottom());
    if hy <= room.top() + 1.0 {
        return;
    }
    let sky_h = hy - room.top();
    let zenith = atmosphere_zenith(body);
    const BANDS: i32 = 48;
    for i in 0..BANDS {
        let t0 = i as f32 / BANDS as f32;
        let t1 = (i + 1) as f32 / BANDS as f32;
        // t = 0 en haut (zénith), t = 1 à l'horizon.
        let y0 = room.top() + sky_h * t0;
        let y1 = room.top() + sky_h * t1;
        let t = (t0 + t1) * 0.5;
        // Plus de teinte « près Soleil » bas vers l'horizon ; bleu/ocre en haut.
        let w = t.powf(1.35);
        let r = (zenith[0] as f32 * (1.0 - w) + near[0] as f32 * w).round() as u8;
        let g = (zenith[1] as f32 * (1.0 - w) + near[1] as f32 * w).round() as u8;
        let b = (zenith[2] as f32 * (1.0 - w) + near[2] as f32 * w).round() as u8;
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(room.left(), y0),
                egui::pos2(room.right(), y1.max(y0 + 0.5)),
            ),
            0.0,
            egui::Color32::from_rgb(r, g, b),
        );
    }
}

/// Halo radial lisse : RGB toujours clair (n'assombrit pas le ciel).
fn atmosphere_haze_image(rgb: [u8; 3]) -> egui::ColorImage {
    let side = ATMOS_HAZE_TEX;
    let mut image = egui::ColorImage::filled([side, side], egui::Color32::TRANSPARENT);
    let cx = (side as f32 - 1.0) * 0.5;
    let r_max = cx;
    for y in 0..side {
        for x in 0..side {
            let dx = x as f32 - cx;
            let dy = y as f32 - cx;
            let t = ((dx * dx + dy * dy).sqrt() / r_max).clamp(0.0, 1.0);
            let fall = (1.0 - smoothstep_atm(0.10, 0.98, t)).powf(1.85);
            let a = (fall * 110.0).round().clamp(0.0, 255.0) as u8;
            if a < 2 {
                continue;
            }
            // Mélanger vers le blanc pour rester additif sur ciel bleu / rose.
            let r = ((rgb[0] as u16 + 255) / 2) as u8;
            let g = ((rgb[1] as u16 + 255) / 2) as u8;
            let b = ((rgb[2] as u16 + 255) / 2) as u8;
            image.pixels[y * side + x] = egui::Color32::from_rgba_unmultiplied(r, g, b, a);
        }
    }
    image
}

fn smoothstep_atm(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn paint_horizon_band(
    painter: &egui::Painter,
    room: egui::Rect,
    horizon_screen_y: f32,
    pan_x: f32,
    horizon: Option<&egui::TextureHandle>,
    body: Body,
) {
    let hy = horizon_screen_y;
    // Si l'horizon est sous le cadre (zoom fort), plus de bande sol visible.
    if hy >= room.bottom() {
        return;
    }
    let band_h = (room.bottom() - hy).max(room.height() * HORIZON_FRAC);
    // Largeur généreuse pour couvrir le cadre pendant un pan horizontal.
    let band = egui::Rect::from_center_size(
        egui::pos2(room.center().x + pan_x, hy + band_h * 0.5),
        egui::vec2(room.width() * 2.5, band_h),
    );
    if let Some(texture) = horizon {
        painter.image(
            texture.id(),
            band,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else {
        let [r, g, b] = body.albedo();
        painter.rect_filled(
            band,
            0.0,
            egui::Color32::from_rgb(
                (u16::from(r) * 2 / 5) as u8,
                (u16::from(g) * 2 / 5) as u8,
                (u16::from(b) * 2 / 5) as u8,
            ),
        );
    }
}

/// Le Soleil vu de Mercure remplit le cadre. Les autres disques suivent le même rapport.
fn sun_diameter_points(room_side_points: f32, diameter_arcsec: f64, mercury_arcsec: f64) -> f32 {
    let span = (diameter_arcsec / mercury_arcsec.max(1.0)).clamp(0.0, 1.0);
    room_side_points * span as f32
}

/// Diamètre affiché. `zoom = 1` est l'ouverture ; un zoom plus petit y est ramené.
fn shown_sun_diameter(room_side: f32, diameter_arcsec: f64, mercury_arcsec: f64, zoom: f64) -> f32 {
    let opening = sun_diameter_points(room_side, diameter_arcsec, mercury_arcsec);
    let limit = sun_zoom_limit(room_side, opening);
    opening * zoom.clamp(ZOOM_MIN, limit) as f32
}

fn sun_zoom_limit(room_side: f32, opening_diameter: f32) -> f64 {
    let fill = if opening_diameter > 1.0 {
        f64::from(room_side / opening_diameter)
    } else {
        ZOOM_CAP
    };
    fill.max(ZOOM_AT_LEAST).min(ZOOM_CAP)
}

fn landscape_fov_deg(zoom: f64) -> f64 {
    LANDSCAPE_FOV_DEG / zoom.clamp(ZOOM_MIN, ZOOM_CAP)
}

/// Diamètre écran du disque : `largeur × (θ / FOV_effectif)`.
fn landscape_disk_points(room_width: f32, diameter_arcsec: f64, zoom: f64) -> f32 {
    let fov = landscape_fov_deg(zoom).max(1e-6);
    let theta_deg = diameter_arcsec / 3600.0;
    room_width * (theta_deg / fov) as f32
}

fn landscape_zoom_limit(diameter_arcsec: f64) -> f64 {
    let theta_deg = (diameter_arcsec / 3600.0).max(1e-9);
    let fill = LANDSCAPE_FOV_DEG / theta_deg;
    fill.max(ZOOM_AT_LEAST).min(ZOOM_CAP)
}

fn landscape_field_points(room: egui::Rect, disk_pts: f32, distance_au: f64) -> f32 {
    let room_span = room.width().max(room.height());
    let glare = vision::sun_glare_scale(vision::sun_magnitude(distance_au));
    // Depuis Saturne le disque fait ~1 pt : sans plancher, le Soleil disparaît
    // alors qu'il reste une étoile aveuglante (≫ Sirius). Halo = fraction du cadre.
    let min_star = room_span * (0.22 + 0.28 * glare);
    let from_disk = (disk_pts * LANDSCAPE_BLOOM_SPAN).max(disk_pts.max(8.0));
    from_disk.max(min_star).min(room_span * 1.40)
}

fn landscape_vertical_fov_deg(room: egui::Rect, zoom: f64) -> f64 {
    let aspect = f64::from(room.height() / room.width().max(1.0));
    landscape_fov_deg(zoom) * aspect
}

fn horizon_y(room: egui::Rect) -> f32 {
    room.bottom() - room.height() * HORIZON_FRAC
}

/// Centre du Soleil à l'ouverture (FOV paysage) + pan utilisateur.
///
/// Le zoom ne déplace pas ce point : on vise le Soleil, l'horizon s'éloigne.
fn landscape_sun_center(room: egui::Rect, pan: egui::Vec2) -> egui::Pos2 {
    let v_fov = landscape_vertical_fov_deg(room, ZOOM_MIN).max(1e-6);
    let elev_frac = (SUN_ELEVATION_DEG / v_fov) as f32;
    let hy = horizon_y(room);
    egui::pos2(
        room.center().x + pan.x,
        hy - elev_frac * room.height() + pan.y,
    )
}

/// Y écran de l'horizon pour le zoom courant : `SUN_ELEVATION_DEG` sous le Soleil.
fn landscape_horizon_y(room: egui::Rect, zoom: f64, sun_center: egui::Pos2) -> f32 {
    let v_fov = landscape_vertical_fov_deg(room, zoom).max(1e-6);
    let elev_frac = (SUN_ELEVATION_DEG / v_fov) as f32;
    sun_center.y + elev_frac * room.height()
}

/// Élévation du limbe inférieur (degrés) : centre − demi-diamètre.
#[cfg(test)]
fn sun_limb_elevation_deg(diameter_arcsec: f64) -> f64 {
    SUN_ELEVATION_DEG - diameter_arcsec / 3600.0 * 0.5
}

fn clamp_landscape_pan(room: egui::Rect, disk_pts: f32, pan: egui::Vec2) -> egui::Vec2 {
    let margin = disk_pts.max(24.0) * 0.5;
    let max_x = (room.width() * 0.45).max(margin);
    let max_y = (room.height() * 0.45).max(margin);
    egui::vec2(pan.x.clamp(-max_x, max_x), pan.y.clamp(-max_y, max_y))
}

fn magnify(ui: &egui::Ui, hovered: bool, zoom: &mut f64, zoom_max: f64) {
    if !hovered {
        return;
    }
    let wheel = ui.input(|i| i.zoom_delta());
    if (wheel - 1.0).abs() > 0.001 {
        *zoom = (*zoom * f64::from(wheel)).clamp(ZOOM_MIN, zoom_max);
    }
    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
    if scroll.abs() > 0.0 {
        let factor = (1.0 + f64::from(scroll) * 0.001_2).clamp(0.75, 1.3);
        *zoom = (*zoom * factor).clamp(ZOOM_MIN, zoom_max);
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

fn place_reset_button(ui: &mut egui::Ui, rect: egui::Rect, zoom: &mut f64, pan: &mut egui::Vec2) {
    let enabled = (*zoom - 1.0).abs() > 1.0e-3 || pan.length_sq() > 1.0e-6;
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            if ui
                .add_sized(rect.size(), egui::Button::new(RESET_ZOOM))
                .clicked()
            {
                *zoom = 1.0;
                *pan = egui::Vec2::ZERO;
            }
        });
    });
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

fn filter_picker(ui: &mut egui::Ui, filter: &mut SunFilter, x: f32, y: f32, right: f32) -> bool {
    let width = (right - x).max(140.0);
    let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, 26.0));
    let mut changed = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.horizontal(|ui| {
            ui.label("Filtre");
            let combo = (ui.available_width() - 4.0).clamp(120.0, 200.0);
            let before = *filter;
            egui::ComboBox::from_id_salt("sun-filter")
                .selected_text(filter.label())
                .width(combo)
                .show_ui(ui, |ui| {
                    for choice in SunFilter::ALL {
                        ui.selectable_value(filter, choice, choice.label());
                    }
                });
            changed = *filter != before;
        });
    });
    changed
}

fn lock_filtered_view(observation: &mut Observation) {
    observation.real_vision = false;
    observation.viewpoint = Viewpoint::Earth;
}

fn viewpoint_picker(
    ui: &mut egui::Ui,
    observation: &mut Observation,
    x: f32,
    y: f32,
    right: f32,
    enabled: bool,
) {
    let width = (right - x).max(120.0);
    let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, 26.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                ui.label("Vu depuis");
                let combo = (ui.available_width() - 4.0).clamp(72.0, 150.0);
                egui::ComboBox::from_id_salt("sun-viewpoint")
                    .selected_text(observation.viewpoint.label())
                    .width(combo)
                    .show_ui(ui, |ui| {
                        for choice in Viewpoint::ALL {
                            ui.selectable_value(&mut observation.viewpoint, choice, choice.label());
                        }
                    });
            });
        });
    });
}

fn paint_header(
    painter: &egui::Painter,
    full: egui::Rect,
    now: chrono::DateTime<Local>,
    north_down: bool,
    viewpoint: Viewpoint,
    real: bool,
    filter: SunFilter,
    status: &Status,
) {
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 12.0),
        egui::Align2::LEFT_TOP,
        "Le Soleil",
        egui::FontId::proportional(22.0),
        SKY_GREEN,
    );
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 42.0),
        egui::Align2::LEFT_TOP,
        format!(
            "{}  ·  heure de l'ordinateur  ·  vu depuis {}",
            state::format_local(now),
            viewpoint.depuis()
        ),
        egui::FontId::proportional(16.0),
        LABEL,
    );
    let orientation = if north_down {
        "Nord vers le bas."
    } else {
        "Nord vers le haut."
    };
    let source = if real {
        format!(
            "Vision réelle : ciel paysage (~{:.0}°) · Soleil à {:.0}° au-dessus de l'horizon.",
            LANDSCAPE_FOV_DEG, SUN_ELEVATION_DEG
        )
    } else {
        match status {
            Status::Loading => format!("Téléchargement de l'image SDO ({})…", filter.label()),
            Status::Live => filter.status_live().to_owned(),
            Status::Cached => filter.status_cached().to_owned(),
            Status::Failed(err) => clip_line(&format!("Image SDO indisponible : {err}")),
        }
    };
    painter.text(
        egui::pos2(full.left() + 16.0, full.top() + 64.0),
        egui::Align2::LEFT_TOP,
        format!("{orientation}  {source}  Molette ou W/S pour zoomer, glisser ou A/D pour déplacer."),
        egui::FontId::proportional(14.0),
        DIM,
    );
}

fn paint_labels(painter: &egui::Painter, full: egui::Rect, sun: &SunApparent, real: bool) {
    let x = full.center().x;
    let y = full.bottom() - LABEL_H;
    let arcmin = sun.eq_diameter_arcsec / 60.0;
    painter.text(
        egui::pos2(x, y),
        egui::Align2::CENTER_TOP,
        "Soleil",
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
    let detail = if real {
        let mag = vision::sun_magnitude(sun.distance_au);
        format!(
            "mag {}  ·  {} UA",
            fr_num(mag, 1),
            fr_num(sun.distance_au, 4)
        )
    } else {
        format!("{} UA", fr_num(sun.distance_au, 4))
    };
    painter.text(
        egui::pos2(x, y + 36.0),
        egui::Align2::CENTER_TOP,
        detail,
        egui::FontId::proportional(13.0),
        DIM,
    );
}

fn tooltip(sun: &SunApparent, real: bool) -> String {
    let mut text = format!(
        "Distance : {} UA\nDiamètre : {}′\nDisque entier, sans phase",
        fr_num(sun.distance_au, 4),
        fr_num(sun.eq_diameter_arcsec / 60.0, 1),
    );
    if real {
        let mag = vision::sun_magnitude(sun.distance_au);
        text.push_str(&format!(
            "\nMagnitude : {}\nChamp paysage : ~{:.0}°\nÉlévation : {:.0}°",
            fr_num(mag, 1),
            LANDSCAPE_FOV_DEG,
            SUN_ELEVATION_DEG
        ));
    }
    text
}

fn fr_num(value: f64, digits: usize) -> String {
    format!("{:.*}", digits, value).replace('.', ",")
}

fn clip_line(text: &str) -> String {
    let count = text.chars().count();
    if count <= 96 {
        return text.to_owned();
    }
    let mut clipped: String = text.chars().take(95).collect();
    clipped.push('…');
    clipped
}

fn color_image(north_up: &RgbaImage, north_down: bool) -> egui::ColorImage {
    let owned;
    let image = if north_down {
        owned = flip_180(north_up);
        &owned
    } else {
        north_up
    };
    egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    )
}

fn flip_180(src: &RgbaImage) -> RgbaImage {
    let (w, h) = src.dimensions();
    let mut dst = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            dst.put_pixel(w - 1 - x, h - 1 - y, *src.get_pixel(x, y));
        }
    }
    dst
}

fn plain_disk(side: u32) -> RgbaImage {
    let mut image = RgbaImage::new(side, side);
    let radius = f64::from(side) / 2.0;
    let center = radius - 0.5;
    let r2 = radius * radius;
    for y in 0..side {
        for x in 0..side {
            let dx = f64::from(x) - center;
            let dy = f64::from(y) - center;
            if dx * dx + dy * dy <= r2 {
                image.put_pixel(x, y, Rgba([255, 244, 214, 255]));
            }
        }
    }
    image
}

fn paint_notice(painter: &egui::Painter, area: egui::Rect, message: &str) {
    let galley = painter.layout(
        message.to_owned(),
        egui::FontId::proportional(20.0),
        egui::Color32::from_rgb(235, 240, 245),
        800.0,
    );
    let pad = egui::vec2(18.0, 10.0);
    let rect = egui::Rect::from_center_size(area.center(), galley.size() + pad * 2.0);
    painter.rect(
        rect,
        8.0,
        egui::Color32::from_rgba_unmultiplied(4, 10, 28, 230),
        egui::Stroke::new(1.0, egui::Color32::from_rgb(30, 150, 60)),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        egui::Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diameter_follows_angular_size() {
        let room = 800.0;
        let mercury = 6_000.0;
        let near = sun_diameter_points(room, 1_952.0, mercury);
        let far = sun_diameter_points(room, 1_888.0, mercury);
        assert!(near > far);
        let ratio = f64::from(near) / f64::from(far);
        assert!((ratio - 1_952.0 / 1_888.0).abs() < 1e-4);
        assert!(near < room && far < room);
    }

    #[test]
    fn mercury_fills_the_frame_and_sets_the_scale() {
        let room = 800.0;
        let mercury = 5_000.0;
        let full = sun_diameter_points(room, mercury, mercury);
        assert!((f64::from(full) - f64::from(room)).abs() < 0.1);
        let half = sun_diameter_points(room, mercury * 0.5, mercury);
        assert!((f64::from(half) - f64::from(room) * 0.5).abs() < 0.1);
    }

    #[test]
    fn default_zoom_is_the_opening_diameter() {
        let room = 800.0;
        let mercury = 5_000.0;
        let earth = 1_952.0;
        let opening = sun_diameter_points(room, earth, mercury);
        assert!((shown_sun_diameter(room, earth, mercury, 1.0) - opening).abs() < 0.1);
        assert!((shown_sun_diameter(room, earth, mercury, 0.25) - opening).abs() < 0.1);
        assert!(shown_sun_diameter(room, earth, mercury, 5.5) > opening * 2.0);
        let zoom = 1.0;
        assert!((shown_sun_diameter(room, earth, mercury, zoom) - opening).abs() < 0.1);
    }

    #[test]
    fn sun_zoom_fills_a_distant_disk_and_stops_at_32() {
        let room = 800.0;
        let mercury = 5_000.0;
        let tiny = sun_diameter_points(room, 40.0, mercury);
        assert!((sun_zoom_limit(room, tiny) - 32.0).abs() < 1e-9);
        let earth = sun_diameter_points(room, 1_952.0, mercury);
        assert!((sun_zoom_limit(room, earth) - 8.0).abs() < 1e-9);
        let full = sun_diameter_points(room, mercury, mercury);
        assert!((sun_zoom_limit(room, full) - 8.0).abs() < 1e-9);
    }

    #[test]
    fn clamp_pan_zero_when_image_fits_and_limits_when_larger() {
        let room = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 300.0));
        let fits = clamp_pan(room, egui::vec2(200.0, 200.0), egui::vec2(50.0, 40.0));
        assert_eq!(fits, egui::Vec2::ZERO);
        let limited = clamp_pan(room, egui::vec2(600.0, 500.0), egui::vec2(200.0, -180.0));
        assert_eq!(limited, egui::vec2(100.0, -100.0));
    }

    #[test]
    fn sun_core_px_keeps_disk_fraction_of_the_field() {
        let field = 800.0;
        let disk = 100.0;
        let core = sun_core_px(field, disk);
        let shown = field * core as f32 / SUN_FIELD_TEX as f32;
        assert!(
            (shown - disk).abs() < 20.0,
            "disque affiché {shown} vs {disk}"
        );
        assert!(core < SUN_FIELD_TEX / 2);
    }

    #[test]
    fn outer_planets_keep_distinct_sun_core_sizes() {
        let field = 800.0;
        // Diamètres relatifs ≈ 1/r (Mercure fixe l'échelle du cadre).
        let saturn = sun_core_px(field, field * (1.0 / 9.5) * (1_920.0 / 5_000.0));
        let uranus = sun_core_px(field, field * (1.0 / 19.2) * (1_920.0 / 5_000.0));
        let neptune = sun_core_px(field, field * (1.0 / 30.0) * (1_920.0 / 5_000.0));
        assert!(saturn > uranus, "Saturne {saturn} Uranus {uranus}");
        assert!(uranus > neptune, "Uranus {uranus} Neptune {neptune}");
        assert!(neptune >= 4, "Neptune trop petit {neptune}");
    }

    #[test]
    fn landscape_disk_scales_with_angular_diameter_and_fov() {
        let width = 800.0;
        // Mercure ~83′, Terre ~32′.
        let mercury = landscape_disk_points(width, 83.0 * 60.0, 1.0);
        let earth = landscape_disk_points(width, 32.0 * 60.0, 1.0);
        let ratio = f64::from(mercury / earth);
        assert!(
            (ratio - 83.0 / 32.0).abs() < 1e-4,
            "ratio Mercure/Terre {ratio}"
        );
        let expected_earth = width * ((32.0 / 60.0) / LANDSCAPE_FOV_DEG) as f32;
        assert!((earth - expected_earth).abs() < 0.05);
        assert!(mercury < width * 0.05, "Mercure trop gros pour un FOV 55°");
    }

    #[test]
    fn landscape_field_keeps_outer_sun_as_a_blinding_star() {
        let room = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 600.0));
        // Diamètre ~3,4′ depuis Saturne → disque ≪ 2 pts, mais halo large.
        let saturn_disk = landscape_disk_points(room.width(), 202.0, 1.0);
        let saturn_field = landscape_field_points(room, saturn_disk, 9.5);
        assert!(saturn_disk < 3.0, "disque Saturne trop gros {saturn_disk}");
        assert!(
            saturn_field > room.width() * 0.30,
            "halo Saturne trop petit {saturn_field}"
        );
        let neptune_disk = landscape_disk_points(room.width(), 64.0, 1.0);
        let neptune_field = landscape_field_points(room, neptune_disk, 30.0);
        assert!(
            neptune_field > room.width() * 0.28,
            "halo Neptune trop petit {neptune_field}"
        );
        assert!(saturn_field >= neptune_field * 0.95);
    }

    #[test]
    fn landscape_zoom_narrows_fov_and_grows_the_disk() {
        let width = 800.0;
        let arcsec = 1_920.0;
        let open = landscape_disk_points(width, arcsec, 1.0);
        let zoomed = landscape_disk_points(width, arcsec, 4.0);
        assert!((zoomed / open - 4.0).abs() < 1e-3);
        assert!((landscape_zoom_limit(40.0) - ZOOM_CAP).abs() < 1e-9);
    }

    #[test]
    fn atmosphere_tint_only_for_earth_and_mars() {
        assert_eq!(atmosphere_tint(Body::Earth), Some([0xFA, 0xFB, 0xF3]));
        assert_eq!(atmosphere_tint(Body::Mars), Some([0xFC, 0xE7, 0xE4]));
        assert!(atmosphere_tint(Body::Mercury).is_none());
        assert!(atmosphere_tint(Body::Venus).is_none());
        assert!(atmosphere_tint(Body::Jupiter).is_none());
    }

    #[test]
    fn day_sky_sun_glow_stays_bright_not_grey() {
        let mut img = egui::ColorImage::filled([4, 4], egui::Color32::TRANSPARENT);
        // Pixel sombre semi-transparent = ce qui grise le ciel bleu.
        img.pixels[5] = egui::Color32::from_rgba_unmultiplied(40, 36, 30, 120);
        adapt_sun_glow_for_day_sky(&mut img, [0xFA, 0xFB, 0xF3]);
        let px = img.pixels[5];
        assert!(px.a() > 0, "énergie perdue");
        // Color32 est pré-multiplié : retrouver le RGB source.
        let a = u16::from(px.a()).max(1);
        let r = (u16::from(px.r()) * 255 / a) as u8;
        let g = (u16::from(px.g()) * 255 / a) as u8;
        let b = (u16::from(px.b()) * 255 / a) as u8;
        assert!(
            r > 200 && g > 200 && b > 180,
            "encore sombre rgb=({r},{g},{b}) a={}",
            px.a()
        );
    }

    #[test]
    fn mercury_sun_limb_stays_above_the_horizon() {
        // Diamètre max plausible à Mercure (~1,5°).
        let mercury_arcsec = 1.5 * 3600.0;
        let limb = sun_limb_elevation_deg(mercury_arcsec);
        assert!(
            limb > 1.0,
            "limbe Mercure trop bas : {limb}° (élévation {SUN_ELEVATION_DEG}°)"
        );
        let room = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 600.0));
        let disk = landscape_disk_points(room.width(), mercury_arcsec, 1.0);
        let center = landscape_sun_center(room, egui::Vec2::ZERO);
        let limb_y = center.y + disk * 0.5;
        let hy = landscape_horizon_y(room, 1.0, center);
        assert!(
            limb_y < hy - 1.0,
            "limbe écran {limb_y} vs horizon {hy} (disque {disk})"
        );
    }

    #[test]
    fn landscape_zoom_keeps_the_sun_and_drops_the_horizon() {
        let room = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 600.0));
        let sun = landscape_sun_center(room, egui::Vec2::ZERO);
        let hy_open = landscape_horizon_y(room, 1.0, sun);
        let hy_zoomed = landscape_horizon_y(room, 4.0, sun);
        assert!(
            (hy_open - horizon_y(room)).abs() < 0.5,
            "à l'ouverture l'horizon reste à sa bande sol"
        );
        assert!(
            hy_zoomed > hy_open + 50.0,
            "en zoomant l'horizon descend (open {hy_open}, zoom {hy_zoomed})"
        );
        // Le Soleil reste dans le cadre ; avant le correctif, elev_frac × zoom le faisait sortir.
        assert!(
            sun.y > room.top() + 20.0 && sun.y < room.bottom(),
            "Soleil hors cadre à y={}",
            sun.y
        );
        let above_open = hy_open - sun.y;
        let above_zoomed = hy_zoomed - sun.y;
        assert!(
            (above_zoomed / above_open - 4.0).abs() < 1e-3,
            "écart Soleil–horizon doit suivre le zoom (×4)"
        );
    }
}
