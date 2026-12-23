// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-23        *
// ***************************************************
//! Bulle d'info au clic sur une étoile de champ.

use crate::star_catalog::{self, ProjectedStar};
use crate::state::Observation;

const HIT_RADIUS_PX: f32 = 10.0;
const FILL: egui::Color32 = egui::Color32::from_rgb(18, 22, 32);
const EDGE: egui::Color32 = egui::Color32::from_rgb(70, 190, 110);
const LABEL: egui::Color32 = egui::Color32::from_rgb(220, 228, 236);
const MUTED: egui::Color32 = egui::Color32::from_rgb(160, 170, 185);

/// Infos d'une étoile sélectionnée pour la bulle.
#[derive(Clone, Debug)]
pub struct StarInfoBubble {
    pub name: String,
    pub mag: f32,
    pub bv: Option<f32>,
    pub anchor: egui::Pos2,
}

impl StarInfoBubble {
    pub fn from_projected(star: &ProjectedStar, screen: egui::Pos2) -> Self {
        Self {
            name: star.name.clone(),
            mag: star.mag,
            bv: star.bv,
            anchor: screen,
        }
    }
}

/// Position écran d'une étoile projetée.
pub fn star_screen_pos(
    star: &ProjectedStar,
    center: egui::Pos2,
    east_sign: f32,
    north_sign: f32,
    px_per_arcsec: f64,
) -> egui::Pos2 {
    let scale = px_per_arcsec as f32;
    center
        + egui::vec2(
            east_sign * star.east_arcsec as f32 * scale,
            north_sign * star.north_arcsec as f32 * scale,
        )
}

/// Étoile la plus proche du pointeur (à égalité : la plus brillante).
pub fn pick_star(
    pointer: egui::Pos2,
    stars: &[ProjectedStar],
    center: egui::Pos2,
    east_sign: f32,
    north_sign: f32,
    px_per_arcsec: f64,
    hit_radius_px: f32,
) -> Option<(usize, egui::Pos2)> {
    if px_per_arcsec <= 0.0 || stars.is_empty() {
        return None;
    }
    let mut best: Option<(usize, f32, f32, egui::Pos2)> = None;
    let hit2 = hit_radius_px * hit_radius_px;
    for (i, star) in stars.iter().enumerate() {
        let pos = star_screen_pos(star, center, east_sign, north_sign, px_per_arcsec);
        let d2 = pointer.distance_sq(pos);
        if d2 > hit2 {
            continue;
        }
        match best {
            None => best = Some((i, d2, star.mag, pos)),
            Some((_, bd2, bmag, _)) => {
                if d2 < bd2 - 1e-6 || ((d2 - bd2).abs() <= 1e-6 && star.mag < bmag) {
                    best = Some((i, d2, star.mag, pos));
                }
            }
        }
    }
    best.map(|(i, _, _, pos)| (i, pos))
}

/// Traite un clic dans le champ : ouvre / remplace / ferme la bulle.
/// Retourne `true` si une étoile a été touchée.
pub fn handle_field_click(
    observation: &mut Observation,
    response: &egui::Response,
    stars: &[ProjectedStar],
    center: egui::Pos2,
    east_sign: f32,
    north_sign: f32,
    px_per_arcsec: f64,
) -> bool {
    if !response.clicked() {
        return false;
    }
    let Some(pointer) = response.interact_pointer_pos() else {
        observation.star_info = None;
        return false;
    };
    if let Some((idx, pos)) = pick_star(
        pointer,
        stars,
        center,
        east_sign,
        north_sign,
        px_per_arcsec,
        HIT_RADIUS_PX,
    ) {
        observation.star_info = Some(StarInfoBubble::from_projected(&stars[idx], pos));
        true
    } else {
        observation.star_info = None;
        false
    }
}

/// Ferme la bulle d'info, par exemple en changeant d'écran.
pub fn dismiss(observation: &mut Observation) {
    observation.star_info = None;
}

/// Affiche la bulle si une étoile est sélectionnée.
pub fn show_bubble(ui: &mut egui::Ui, observation: &mut Observation) {
    let Some(info) = observation.star_info.clone() else {
        return;
    };

    let popup_id = ui.make_persistent_id("star-info-bubble");
    let mut close = false;

    egui::Area::new(popup_id)
        .order(egui::Order::Foreground)
        .fixed_pos(info.anchor + egui::vec2(12.0, -8.0))
        .pivot(egui::Align2::LEFT_BOTTOM)
        .constrain(true)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style())
                .fill(FILL)
                .stroke(egui::Stroke::new(1.0, EDGE))
                .corner_radius(8.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_min_width(160.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(&info.name)
                                .size(15.0)
                                .color(LABEL)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(egui::RichText::new("×").color(MUTED))
                                        .frame(false),
                                )
                                .clicked()
                            {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!("Magnitude  {:.1}", info.mag))
                            .size(13.0)
                            .color(LABEL),
                    );
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Couleur").size(13.0).color(LABEL));
                        let tint = crate::star_sprite::saturate_halo_rgb(
                            star_catalog::color_for_bv(info.bv),
                        );
                        let color = egui::Color32::from_rgb(tint[0], tint[1], tint[2]);
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 3.0, color);
                        ui.painter().rect_stroke(
                            rect,
                            3.0,
                            egui::Stroke::new(1.0, MUTED),
                            egui::StrokeKind::Outside,
                        );
                        let bv_text = match info.bv {
                            Some(bv) => format!("B−V = {bv:.2}"),
                            None => "B−V = —".to_string(),
                        };
                        ui.label(egui::RichText::new(bv_text).size(13.0).color(MUTED));
                    });
                });
        });

    // Clic hors de la bulle (sauf sur le champ qui gère déjà) : Escape ferme.
    if close || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        observation.star_info = None;
    }
}
