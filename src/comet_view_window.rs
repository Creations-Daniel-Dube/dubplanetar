// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-05        *
// ***************************************************
//! Fenêtre de détail d'une comète, ouverte depuis le Système Solaire.

use chrono::{Datelike, Utc};

use crate::comet_catalog::CometElements;
use crate::comet_ephemeris;
use crate::comet_render;
use crate::ephemeris;
use crate::state::{self, Observation};

const LABEL: egui::Color32 = egui::Color32::from_rgb(235, 235, 240);
const DIM: egui::Color32 = egui::Color32::from_rgb(180, 190, 205);
const ACCENT: egui::Color32 = egui::Color32::from_rgb(120, 200, 255);

pub struct CometViewWindow {
    close_request: bool,
    texture: Option<(String, i64, egui::TextureHandle)>,
    /// Disposition forcée (éphémérides SIM).
    sim_place_pos: Option<egui::Pos2>,
    sim_size: Option<egui::Vec2>,
    sim_gen: Option<u64>,
}

impl CometViewWindow {
    pub fn new() -> Self {
        Self {
            close_request: false,
            texture: None,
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
        observation: &Observation,
        selected: &mut Option<CometElements>,
    ) {
        let Some(comet) = selected.clone() else {
            return;
        };

        let mut open = true;
        let title = format!("{} — détail", comet.label());
        let jd = ephemeris::julian_day_utc(observation.when.with_timezone(&Utc));
        let r_au = comet_ephemeris::heliocentric_distance(&comet, jd);
        let delta_au = comet_ephemeris::geocentric_distance(&comet, jd);
        let mag = comet_ephemeris::predicted_magnitude(&comet, jd);
        let pos = comet_ephemeris::heliocentric_ecliptic(&comet, jd);

        let win_id = match self.sim_gen {
            Some(layout_token) => egui::Id::unique(("comet-view-window", layout_token)),
            None => egui::Id::unique("comet-view-window"),
        };
        let default_size = self.sim_size.unwrap_or(egui::vec2(480.0, 560.0));
        let place_pos = self.sim_place_pos.take();
        let mut window = egui::Window::new(title)
            .id(win_id)
            .open(&mut open)
            .pivot(egui::Align2::CENTER_TOP)
            .default_size(default_size)
            .min_size([340.0, 400.0])
            .resizable(true)
            .collapsible(false);
        if let Some(p) = place_pos {
            window = window.current_pos(p);
        }
        window.show(ctx, |ui| {
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.close_request = true;
                }
                ui.label(
                    egui::RichText::new(format!(
                        "{}   ·   heure locale",
                        state::format_local(observation.when)
                    ))
                    .color(LABEL)
                    .size(15.0),
                );
                ui.label(
                    egui::RichText::new("Échap ferme la fenêtre.")
                        .color(DIM)
                        .size(13.0),
                );
                ui.add_space(6.0);

                ui.label(
                    egui::RichText::new(format!("Désignation : {}", comet.designation))
                        .color(DIM)
                        .size(13.0),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Périhélie q = {:.4} UA   ·   e = {:.5}",
                        comet.q_au, comet.e
                    ))
                    .color(LABEL)
                    .size(14.0),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "i = {:.2}°   ·   Ω = {:.2}°   ·   ω = {:.2}°",
                        comet.incl_deg, comet.node_deg, comet.peri_deg
                    ))
                    .color(DIM)
                    .size(13.0),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Passage au périhélie : {}",
                        format_jd_date(comet.tp_jd)
                    ))
                    .color(ACCENT)
                    .size(13.0),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "r = {:.3} UA (Soleil)   ·   Δ = {:.3} UA (Terre)   ·   H = {:.1}, n = {:.1}",
                        r_au, delta_au, comet.h_mag, comet.slope
                    ))
                    .color(LABEL)
                    .size(13.0),
                );
                ui.label(
                    egui::RichText::new(match mag {
                        Some(m) => format!(
                            "Magnitude estimée : {m:.1}   ·   m ≈ H + 5 log Δ + 2.5 n log r"
                        ),
                        None => "Magnitude estimée : indisponible".to_owned(),
                    })
                    .color(ACCENT)
                    .size(14.0),
                );
                ui.label(
                    egui::RichText::new(
                        "Prévision indicative : l'éclat réel d'une comète varie fortement.",
                    )
                    .color(DIM)
                    .size(12.0),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Position écliptique J2000 : ({:.3}, {:.3}, {:.3}) UA",
                        pos.x, pos.y, pos.z
                    ))
                    .color(DIM)
                    .size(12.0),
                );
                ui.add_space(8.0);

                let sky = ui.available_rect_before_wrap();
                if sky.width() < 40.0 || sky.height() < 40.0 {
                    return;
                }
                ui.allocate_rect(sky, egui::Sense::hover());
                let painter = ui.painter().with_clip_rect(sky);
                painter.rect_filled(sky, 0.0, egui::Color32::BLACK);

                let minute = (jd * 1440.0).round() as i64;
                // Texture large (silhouette de comète), calée sur la largeur dispo.
                let tex_w = (sky.width() * 0.92).round().clamp(160.0, 520.0) as usize;
                let need_new = match &self.texture {
                    Some((id, m, tex)) => {
                        id != &comet.designation || *m != minute || tex.size()[0] != tex_w
                    }
                    None => true,
                };
                if need_new {
                    let image = comet_render::sprite_image(tex_w, &comet.designation, mag, r_au);
                    let tex = ctx.load_texture(
                        format!("comet-detail-{}", comet.designation),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.texture = Some((comet.designation.clone(), minute, tex));
                }
                if let Some((_, _, tex)) = &self.texture {
                    let [w, h] = tex.size();
                    let aspect = (w as f32 / h as f32).max(1.0);
                    let max_w = sky.width() * 0.92;
                    let max_h = sky.height() * 0.72;
                    let (dw, dh) = if max_w / aspect <= max_h {
                        (max_w, max_w / aspect)
                    } else {
                        (max_h * aspect, max_h)
                    };
                    let rect = egui::Rect::from_center_size(sky.center(), egui::vec2(dw, dh));
                    painter.image(
                        tex.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }
            });

        if !open || self.close_request {
            *selected = None;
            self.close_request = false;
            self.texture = None;
            self.sim_place_pos = None;
            self.sim_size = None;
            self.sim_gen = None;
        }
    }
}

fn format_jd_date(jd: f64) -> String {
    let secs = (jd - 2_440_587.5) * 86_400.0;
    let frac_day = (secs - secs.floor()) / 86_400.0;
    match ephemeris::datetime_utc_from_jd(jd) {
        Some(dt) => {
            let day = dt.day() as f64 + frac_day;
            format!("{}-{:02}-{:05.2} (TT≈UTC)", dt.year(), dt.month(), day)
        }
        None => format!("JD {jd:.4}"),
    }
}
