//! Le Soleil à l'heure de l'ordinateur, disque plein, taille selon la distance.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use chrono::{Local, Utc};
use image::{Rgba, RgbaImage};

use crate::ephemeris::{self, SunApparent};
use crate::panel::Panel;
use crate::state::{self, Observation, Viewpoint};
use crate::sun_image::{self, Acquired, SunFilter};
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
    shown_north_down: bool,
    shown_real: bool,
    /// Distance quantifiée (×1000 UA) du dernier fini Vision réelle.
    shown_distance_q: i32,
    /// Diamètre du noyau en pixels dans la dernière texture Vision réelle.
    shown_core_px: i32,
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
            shown_north_down: false,
            shown_real: false,
            shown_distance_q: -1,
            shown_core_px: -1,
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
        let opening = sun_diameter_points(
            room.width().min(room.height()),
            sun.eq_diameter_arcsec,
            mercury.eq_diameter_arcsec,
        );
        let zoom_max = sun_zoom_limit(room.width().min(room.height()), opening);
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

        let room_side = room.width().min(room.height());
        let disk = shown_sun_diameter(
            room_side,
            sun.eq_diameter_arcsec,
            mercury.eq_diameter_arcsec,
            self.zoom,
        );
        // Carré qui couvre toute la zone de dessin : le bloom atteint les bords.
        let field_pts = room.width().max(room.height());
        let core_px = if observation.real_vision {
            sun_core_px(field_pts, disk)
        } else {
            0
        };
        self.sync_texture(
            ui.ctx(),
            observation.north_down,
            observation.real_vision,
            sun.distance_au,
            core_px,
        );
        if let Some(texture) = self.texture.as_ref() {
            let display = if observation.real_vision {
                egui::vec2(field_pts, field_pts)
            } else {
                egui::vec2(disk, disk)
            };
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
                hover.on_hover_text(tooltip(&sun, observation.real_vision));
            }
        } else if !observation.real_vision && matches!(self.status, Status::Loading) {
            paint_notice(
                ui.painter(),
                room,
                &format!("Téléchargement de l'image SDO ({})…", self.filter.label()),
            );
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
    ) {
        if !real && self.photo.is_none() {
            return;
        }
        let distance_q = (distance_au * 1000.0).round() as i32;
        let core_q = core_px as i32;
        let stale = self.shown_north_down != north_down
            || self.shown_real != real
            || (real && (self.shown_distance_q != distance_q || self.shown_core_px != core_q));
        if self.texture.is_some() && !stale {
            return;
        }
        let color = present_sun(self.photo.as_ref(), north_down, real, distance_au, core_px);
        if let Some(texture) = &mut self.texture {
            texture.set(color, egui::TextureOptions::LINEAR);
        } else {
            self.texture = Some(ctx.load_texture(
                "sun-disk",
                color,
                egui::TextureOptions::LINEAR,
            ));
        }
        self.shown_north_down = north_down;
        self.shown_real = real;
        self.shown_distance_q = distance_q;
        self.shown_core_px = core_q;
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
) -> egui::ColorImage {
    if real {
        return vision::sun_star(SUN_FIELD_TEX, core_px.max(4), distance_au);
    }
    let photo = north_up.expect("photo SDO requise hors Vision réelle");
    color_image(photo, north_down)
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
        "Vision réelle : disque aveuglant selon la magnitude.".to_owned()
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
        format!("{orientation}  {source}  Molette pour zoomer, glisser pour déplacer."),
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
        text.push_str(&format!("\nMagnitude : {}", fr_num(mag, 1)));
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
        assert!((shown - disk).abs() < 20.0, "disque affiché {shown} vs {disk}");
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
}
