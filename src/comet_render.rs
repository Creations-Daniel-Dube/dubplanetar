//! Rendu procédural d'une comète (noyau + queues), échelle visuelle par magnitude.

use crate::ephemeris::Vec3;

/// Référence « spectacle » : magnitude ≈ −4 (coma + longues queues).
const MAG_SPECTACULAR: f64 = -4.0;
/// Au-delà : plus de queue, mais le marqueur reste au plancher visible.
const MAG_NO_TAIL: f64 = 12.0;
/// Taille mini du point sur la carte (px) — toujours repérable.
const MIN_MARKER_PX: f32 = 5.0;
/// Taille maxi (px) pour une comète type mag −4.
const MAX_MARKER_PX: f32 = 34.0;

/// Style dérivé de la magnitude estimée (carte Système Solaire).
#[derive(Clone, Copy, Debug)]
pub struct MagStyle {
    /// Rayon / échelle du symbole (px).
    pub size_px: f32,
    /// Opacité globale 0…1.
    pub alpha: f32,
    /// 0 = pas de queue ; 1 = queues type mag −4.
    pub tail: f32,
    pub show_label: bool,
    /// Rayon de hit-test (reste cliquable même si presque invisible).
    pub hit_radius: f32,
}

/// Poids 1 à mag −4 → ~0 à mag ≥ 16 (pour queues / coma, pas pour le plancher).
pub fn brightness_weight(mag: f64) -> f64 {
    let m = mag.clamp(MAG_SPECTACULAR, 16.0);
    let t = (16.0 - m) / (16.0 - MAG_SPECTACULAR);
    t.powf(2.0)
}

pub fn style_from_magnitude(mag: Option<f64>, size_scale: f64) -> MagStyle {
    let mag = mag.unwrap_or(12.0);
    let w = brightness_weight(mag);
    let scale = size_scale.clamp(0.7, 2.5) as f32;
    // Toujours ≥ MIN_MARKER_PX : les mag 15–20 restent des points lisibles.
    let size_px = (MIN_MARKER_PX + (MAX_MARKER_PX - MIN_MARKER_PX) * w as f32) * scale;
    let size_px = size_px.max(MIN_MARKER_PX);
    // Alpha plancher pour ne pas disparaître sur fond noir.
    let alpha = (0.55 + 0.45 * w as f32).clamp(0.55, 1.0);
    let tail = if mag >= MAG_NO_TAIL {
        0.0
    } else {
        let tw = ((MAG_NO_TAIL - mag) / (MAG_NO_TAIL - MAG_SPECTACULAR)).clamp(0.0, 1.0);
        (tw.powf(1.35) * w.sqrt()) as f32
    };
    MagStyle {
        size_px,
        alpha,
        tail: tail.clamp(0.0, 1.0),
        show_label: true,
        hit_radius: size_px.max(10.0) * 0.55 + 5.0,
    }
}

/// Direction anti-Soleil dans le plan caméra (Y vers le haut).
pub fn anti_sun_cam(pos_ecl: Vec3, cam_right: Vec3, cam_up: Vec3) -> Option<(f32, f32)> {
    let anti = pos_ecl.normalized();
    let sx = anti.dot(cam_right) as f32;
    let sy = anti.dot(cam_up) as f32;
    let len = (sx * sx + sy * sy).sqrt();
    if len < 1.0e-4 {
        None
    } else {
        Some((sx / len, sy / len))
    }
}

/// Peint une comète à l'écran selon la magnitude estimée.
pub fn paint_comet(
    painter: &egui::Painter,
    nucleus: egui::Pos2,
    dir_cam: Option<(f32, f32)>,
    style: MagStyle,
) {
    let a = style.alpha;
    let size_px = style.size_px;

    // Marqueur minimum : toujours un disque cyan lisible + halo léger.
    if style.tail < 0.05 {
        let r = size_px.clamp(MIN_MARKER_PX, 10.0);
        painter.circle_filled(
            nucleus,
            r * 1.35,
            egui::Color32::from_rgba_unmultiplied(120, 180, 220, (a * 70.0) as u8),
        );
        painter.circle_filled(
            nucleus,
            r * 0.55,
            egui::Color32::from_rgba_unmultiplied(230, 245, 255, (a * 220.0) as u8),
        );
        return;
    }

    let core_r = (size_px * 0.32).clamp(0.9, 10.0);
    let coma_r = (size_px * 0.85).clamp(1.5, 22.0);
    let coma_a = (a * (22.0 + 40.0 * style.tail)).clamp(8.0, 90.0) as u8;
    let mid_a = (a * (70.0 + 50.0 * style.tail)).clamp(20.0, 160.0) as u8;
    let core_a = (a * 230.0).clamp(40.0, 255.0) as u8;

    painter.circle_filled(
        nucleus,
        coma_r,
        egui::Color32::from_rgba_unmultiplied(255, 245, 220, coma_a),
    );
    painter.circle_filled(
        nucleus,
        core_r * 1.5,
        egui::Color32::from_rgba_unmultiplied(255, 250, 235, mid_a),
    );
    painter.circle_filled(
        nucleus,
        core_r * 0.5,
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, core_a),
    );

    if style.tail < 0.04 {
        return;
    }
    let Some((sx, sy)) = dir_cam else {
        return;
    };
    let tx = sx;
    let ty = -sy;
    let ion_len = size_px * (1.2 + 4.0 * style.tail);
    let dust_len = ion_len * 0.78;
    let nx = -ty;
    let ny = tx;

    let ion_tip = egui::pos2(nucleus.x + tx * ion_len, nucleus.y + ty * ion_len);
    let ion_w0 = (size_px * 0.10 * style.tail).clamp(0.6, 3.5);
    let ion_w1 = (size_px * 0.03 * style.tail).clamp(0.3, 1.5);
    let ion_a0 = (a * style.tail * 140.0).clamp(10.0, 160.0) as u8;
    paint_taper(
        painter,
        nucleus,
        ion_tip,
        nx,
        ny,
        ion_w0,
        ion_w1,
        [
            egui::Color32::from_rgba_unmultiplied(140, 200, 255, ion_a0),
            egui::Color32::from_rgba_unmultiplied(80, 160, 255, 0),
        ],
    );
    painter.line_segment(
        [nucleus, ion_tip],
        egui::Stroke::new(
            (0.6 + style.tail).clamp(0.5, 1.4),
            egui::Color32::from_rgba_unmultiplied(
                160,
                210,
                255,
                (a * style.tail * 160.0).clamp(15.0, 180.0) as u8,
            ),
        ),
    );

    let dust_steps = (3.0 + 5.0 * style.tail).round() as i32;
    for i in 0..dust_steps {
        let t = (i as f32 + 0.5) / dust_steps as f32;
        let spread = (t - 0.5) * (0.25 + 0.25 * style.tail);
        let dx = tx + nx * spread;
        let dy = ty + ny * spread + 0.06 * t;
        let len = (dx * dx + dy * dy).sqrt().max(1e-4);
        let dx = dx / len;
        let dy = dy / len;
        let tip = egui::pos2(
            nucleus.x + dx * dust_len * (0.85 + 0.15 * (1.0 - (t - 0.5).abs() * 2.0)),
            nucleus.y + dy * dust_len * (0.85 + 0.15 * (1.0 - (t - 0.5).abs() * 2.0)),
        );
        let alpha = a * style.tail * (35.0 + 50.0 * style.tail) * (1.0 - (t - 0.5).abs());
        painter.line_segment(
            [nucleus, tip],
            egui::Stroke::new(
                (size_px * 0.06 * style.tail).clamp(0.5, 2.2),
                egui::Color32::from_rgba_unmultiplied(
                    255,
                    220,
                    150,
                    alpha.clamp(0.0, 110.0) as u8,
                ),
            ),
        );
    }
}

fn paint_taper(
    painter: &egui::Painter,
    a: egui::Pos2,
    b: egui::Pos2,
    nx: f32,
    ny: f32,
    w0: f32,
    w1: f32,
    colors: [egui::Color32; 2],
) {
    let mut mesh = egui::Mesh::default();
    let p0 = egui::pos2(a.x + nx * w0, a.y + ny * w0);
    let p1 = egui::pos2(a.x - nx * w0, a.y - ny * w0);
    let p2 = egui::pos2(b.x - nx * w1, b.y - ny * w1);
    let p3 = egui::pos2(b.x + nx * w1, b.y + ny * w1);
    let i0 = mesh.vertices.len() as u32;
    for (p, c) in [(p0, colors[0]), (p1, colors[0]), (p2, colors[1]), (p3, colors[1])] {
        mesh.colored_vertex(p, c);
    }
    mesh.add_triangle(i0, i0 + 1, i0 + 2);
    mesh.add_triangle(i0, i0 + 2, i0 + 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Texture pour la fenêtre détail (queues vers −X), modulée par magnitude.
pub fn sprite_image(side: usize, mag: Option<f64>) -> egui::ColorImage {
    let side = side.clamp(32, 256);
    let mut image = egui::ColorImage::filled([side, side], egui::Color32::TRANSPARENT);
    let style = style_from_magnitude(mag, 1.0);
    let w = brightness_weight(mag.unwrap_or(12.0)) as f32;
    let act = (0.15 + 1.85 * w).clamp(0.08, 2.0);
    let cx = (side as f32 - 1.0) * 0.5;
    let cy = cx;
    let ion_len = if style.tail < 0.05 {
        0.0
    } else {
        (side as f32 * 0.42 * (0.25 + 0.75 * style.tail)).clamp(8.0, side as f32 * 0.48)
    };
    let dust_len = ion_len * 0.78;
    let dust_spread = 0.15 + 0.15 * style.tail;

    for y in 0..side {
        for x in 0..side {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let along = -dx;
            let across = dy;
            let mut rgb = [0.0_f32; 3];
            let mut a = 0.0_f32;

            let rn = (dx * dx + dy * dy).sqrt();
            let core_r = 1.0 + 1.4 * act;
            let coma_r = 3.0 + 7.0 * act;
            if rn < coma_r * 2.5 {
                let core = (-(rn / core_r).powi(2)).exp();
                let coma = 0.55 * (-(rn / coma_r).powi(2)).exp();
                let glow = (core * 1.35 + coma) * (0.35 + 0.65 * act) * style.alpha;
                rgb[0] += glow;
                rgb[1] += glow * 0.96;
                rgb[2] += glow * 0.88;
                a = a.max((glow * 255.0).min(255.0));
            }

            if ion_len > 1.0 && along > 0.5 && along < ion_len {
                let t = along / ion_len;
                let half = 1.1 + 2.2 * t;
                let profile = (-(across / half).powi(2)).exp();
                let fade = (1.0 - t).powf(0.85) * style.tail * style.alpha;
                let ion = profile * fade;
                rgb[0] += ion * 0.35;
                rgb[1] += ion * 0.75;
                rgb[2] += ion * 1.15;
                a = a.max((ion * 220.0).min(255.0));
            }

            if dust_len > 1.0 && along > 0.8 && along < dust_len {
                let t = along / dust_len;
                let curve = 0.08 * along * along / dust_len;
                let ac = across - curve;
                let half = (1.8 + dust_spread * along) * (0.7 + 0.6 * t);
                let profile = (-(ac / half).powi(2)).exp();
                let fade = (1.0 - t).powf(1.1) * style.tail * style.alpha;
                let dust = profile * fade;
                rgb[0] += dust * 1.05;
                rgb[1] += dust * 0.88;
                rgb[2] += dust * 0.45;
                a = a.max((dust * 200.0).min(255.0));
            }

            if a < 1.0 {
                continue;
            }
            let peak = rgb[0].max(rgb[1]).max(rgb[2]).max(1.0e-4);
            let scale = peak.max(1.0).recip().min(1.0);
            let tone = |v: f32| (v * scale / (1.0 + 0.25 * v * scale)).clamp(0.0, 1.0);
            image.pixels[y * side + x] = egui::Color32::from_rgba_unmultiplied(
                (tone(rgb[0]) * 255.0).round() as u8,
                (tone(rgb[1]) * 255.0).round() as u8,
                (tone(rgb[2]) * 255.0).round() as u8,
                a.round().clamp(0.0, 255.0) as u8,
            );
        }
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faint_comets_stay_visible_without_huge_tails() {
        let bright = style_from_magnitude(Some(-4.0), 1.0);
        let mid = style_from_magnitude(Some(6.0), 1.0);
        let faint = style_from_magnitude(Some(15.0), 1.0);
        let ghost = style_from_magnitude(Some(20.0), 1.0);
        assert!(bright.size_px > 25.0);
        assert!(bright.tail > 0.7);
        assert!(bright.show_label);
        assert!(mid.size_px < bright.size_px);
        assert!(faint.size_px >= MIN_MARKER_PX);
        assert!(faint.tail < 0.05);
        assert!(faint.show_label);
        assert!(ghost.size_px >= MIN_MARKER_PX);
        assert!(ghost.alpha >= 0.55);
        assert!(ghost.show_label);
    }
}
