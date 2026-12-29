// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-23        *
// ***************************************************
//! Sprites d'étoiles découpés dans la charte de magnitude.

use crate::parametres_visuels::{
    self, FACTEUR_SATURATION_HALO_ETOILES, FACTEUR_TAILLE_COEUR_ETOILES,
};
use crate::telescope_optics::{self, OpticsResult};

const SPRITE_BYTES: [&[u8]; 12] = [
    include_bytes!("../assets/star_sprites/mag_m1.png"),
    include_bytes!("../assets/star_sprites/mag_0.png"),
    include_bytes!("../assets/star_sprites/mag_1.png"),
    include_bytes!("../assets/star_sprites/mag_2.png"),
    include_bytes!("../assets/star_sprites/mag_3.png"),
    include_bytes!("../assets/star_sprites/mag_4.png"),
    include_bytes!("../assets/star_sprites/mag_5.png"),
    include_bytes!("../assets/star_sprites/mag_6.png"),
    include_bytes!("../assets/star_sprites/mag_7.png"),
    include_bytes!("../assets/star_sprites/mag_8.png"),
    include_bytes!("../assets/star_sprites/mag_9.png"),
    include_bytes!("../assets/star_sprites/mag_10.png"),
];

/// Textures des douze portraits, de la magnitude −1 à la case 10–12.
pub struct StarSprites {
    textures: Vec<egui::TextureHandle>,
}

impl StarSprites {
    pub fn new() -> Self {
        Self {
            textures: Vec::new(),
        }
    }

    pub fn ensure(&mut self, ctx: &egui::Context) {
        if self.textures.len() == SPRITE_BYTES.len() {
            return;
        }
        self.textures.clear();
        for (index, bytes) in SPRITE_BYTES.iter().enumerate() {
            let image = decode_sprite(bytes);
            let name = format!("star-sprite-{index}");
            self.textures
                .push(ctx.load_texture(name, image, egui::TextureOptions::LINEAR));
        }
    }

    /// Sprite teinté, puis cœur blanc. Le diamètre du cœur suit la magnitude.
    pub fn paint(
        &self,
        painter: &egui::Painter,
        pos: egui::Pos2,
        mag: f32,
        color: egui::Color32,
        optics: OpticsResult,
        brightness: f32,
        opacity: f32,
    ) {
        if self.textures.len() != SPRITE_BYTES.len() || opacity <= 0.01 {
            return;
        }
        let Some(halo) =
            telescope_optics::sprite_alpha(mag, optics.light_gain, optics.limiting_mag, brightness)
        else {
            return;
        };
        let Some(core) =
            telescope_optics::core_alpha(mag, optics.light_gain, optics.limiting_mag, brightness)
        else {
            return;
        };
        let opacity = opacity.max(0.0);
        let halo = ((f32::from(halo) * opacity).round().clamp(0.0, 255.0) as u8).max(1);
        let core = ((f32::from(core) * opacity).round().clamp(0.0, 255.0) as u8).max(1);
        let pixel = 1.0 / painter.ctx().pixels_per_point().max(0.5);
        let radius =
            telescope_optics::core_diameter_pts(mag, pixel) * 0.5 * FACTEUR_TAILLE_COEUR_ETOILES;
        if mag < 12.0 {
            // Halo = lueur du sprite coloré. La couleur B−V se lit dans le sprite seulement.
            let tint_rgb = saturate_halo_rgb(color);
            let side = parametres_visuels::cote_halo_etoile(telescope_optics::sprite_side_pts(mag));
            let (lo, hi, t) = sprite_pair(mag);
            let tint =
                egui::Color32::from_rgba_unmultiplied(tint_rgb[0], tint_rgb[1], tint_rgb[2], halo);
            self.paint_one(painter, pos, lo, side, tint, 1.0 - t);
            if t > 0.01 && hi != lo {
                self.paint_one(painter, pos, hi, side, tint, t);
            }
            Self::paint_spikes(painter, pos, mag, optics.light_gain, halo);
        }
        painter.circle_filled(
            pos,
            radius,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, core),
        );
    }

    fn paint_spikes(
        painter: &egui::Painter,
        pos: egui::Pos2,
        mag: f32,
        light_gain: f64,
        alpha: u8,
    ) {
        let length =
            telescope_optics::spike_length_pts(mag) * telescope_optics::spike_gain(light_gain);
        if length < 3.0 {
            return;
        }
        let steps = 7;
        for step in 0..steps {
            let t0 = step as f32 / steps as f32;
            let t1 = (step + 1) as f32 / steps as f32;
            let fade = (1.0 - t0).powf(1.35);
            let a = ((f32::from(alpha) * fade).round() as u8).max(1);
            let width = (1.35 - 0.7 * t0).max(0.6);
            let stroke = egui::Stroke::new(
                width,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, a),
            );
            let arms = [
                egui::vec2(length, 0.0),
                egui::vec2(-length, 0.0),
                egui::vec2(0.0, length),
                egui::vec2(0.0, -length),
            ];
            for arm in arms {
                painter.line_segment([pos + arm * t0, pos + arm * t1], stroke);
            }
        }
    }

    fn paint_one(
        &self,
        painter: &egui::Painter,
        pos: egui::Pos2,
        index: usize,
        side: f32,
        tint: egui::Color32,
        weight: f32,
    ) {
        if weight <= 0.01 {
            return;
        }
        let alpha = ((f32::from(tint.a()) * weight).round() as u8).max(1);
        let tint = egui::Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), alpha);
        let rect = egui::Rect::from_center_size(pos, egui::vec2(side, side));
        painter.image(
            self.textures[index].id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            tint,
        );
    }
}

/// Étoiles projetées, avec le portrait commun : cœur blanc, sprite coloré, branches.
pub fn paint_projected(
    sprites: &StarSprites,
    painter: &egui::Painter,
    center: egui::Pos2,
    east_sign: f32,
    north_sign: f32,
    px_per_arcsec: f64,
    stars: &[crate::star_catalog::ProjectedStar],
    catalog_limit: f64,
) {
    if px_per_arcsec <= 0.0 || stars.is_empty() {
        return;
    }
    let optics = telescope_optics::naked_eye(catalog_limit);
    let scale = px_per_arcsec as f32;
    let mut order: Vec<usize> = (0..stars.len()).collect();
    order.sort_by(|&a, &b| stars[b].mag.total_cmp(&stars[a].mag));
    for index in order {
        let star = &stars[index];
        let pos = center
            + egui::vec2(
                east_sign * star.east_arcsec as f32 * scale,
                north_sign * star.north_arcsec as f32 * scale,
            );
        sprites.paint(
            painter,
            pos,
            star.mag,
            crate::star_catalog::color_for_bv(star.bv),
            optics,
            telescope_optics::STAR_LIGHT_DEFAULT,
            1.0,
        );
    }
}

/// Planète ou satellite encore trop petit pour un disque : même portrait qu'une étoile.
/// `opacity` multiplie l'éclat du portrait (1 = éclat actuel). Au-delà de 1, l'alpha plafonne à 255.
pub fn paint_point(
    sprites: &StarSprites,
    painter: &egui::Painter,
    pos: egui::Pos2,
    mag: f32,
    color: egui::Color32,
    catalog_limit: f64,
    opacity: f32,
) {
    sprites.paint(
        painter,
        pos,
        mag,
        color,
        telescope_optics::naked_eye(catalog_limit),
        telescope_optics::STAR_LIGHT_DEFAULT,
        opacity,
    );
}

/// Limite du catalogue d'étoiles : 8, ou 12 si les étoiles faibles sont affichées.
pub fn catalog_limit(faint: bool) -> f64 {
    if faint { 12.0 } else { 8.0 }
}

/// Éloigne la teinte B−V du gris : halo et pastille d'info, pas le cœur blanc.
pub(crate) fn saturate_halo_rgb(color: egui::Color32) -> [u8; 3] {
    let r = f32::from(color.r());
    let g = f32::from(color.g());
    let b = f32::from(color.b());
    let gray = (r + g + b) / 3.0;
    let sat = 1.80 * FACTEUR_SATURATION_HALO_ETOILES;
    let push = |c: f32| (gray + (c - gray) * sat).round().clamp(0.0, 255.0) as u8;
    [push(r), push(g), push(b)]
}

/// Portraits décodés, de la magnitude −1 à la case 10–12.
pub(crate) fn sprite_rgba() -> Vec<image::RgbaImage> {
    SPRITE_BYTES
        .iter()
        .map(|bytes| {
            image::load_from_memory(bytes)
                .expect("sprite d'étoile illisible")
                .to_rgba8()
        })
        .collect()
}

pub(crate) fn sprite_pair(mag: f32) -> (usize, usize, f32) {
    if mag <= -1.0 {
        return (0, 0, 0.0);
    }
    if mag >= 10.0 {
        return (11, 11, 0.0);
    }
    let x = mag + 1.0;
    let lo = x.floor() as usize;
    let hi = (lo + 1).min(11);
    (lo, hi, x - lo as f32)
}

fn decode_sprite(bytes: &[u8]) -> egui::ColorImage {
    let rgba = image::load_from_memory(bytes)
        .expect("sprite d'étoile illisible")
        .to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halo_tint_pushes_away_from_gray() {
        let blue = saturate_halo_rgb(egui::Color32::from_rgb(180, 200, 255));
        assert!(blue[2] > blue[0], "le bleu doit rester plus bleu");
        assert!(blue[2] >= 255 || blue[2] > 200);

        let orange = saturate_halo_rgb(egui::Color32::from_rgb(255, 180, 80));
        assert!(orange[0] > orange[2], "l'orange doit rester plus rouge");
        assert!(orange[2] < 80, "le bleu de l'orange doit baisser");

        let cool = crate::star_catalog::color_for_bv(Some(1.24));
        let cool_tint = saturate_halo_rgb(cool);
        assert!(
            cool_tint[0] > cool_tint[2],
            "B−V 1.24 saturé doit rester R > B, obtenu {:?}",
            cool_tint
        );

        let gray = saturate_halo_rgb(egui::Color32::from_rgb(200, 200, 200));
        assert_eq!(gray, [200, 200, 200]);
    }

    #[test]
    fn halo_tint_keeps_a_type_blue_white() {
        let base = crate::star_catalog::color_for_bv(Some(0.20));
        let tint = saturate_halo_rgb(base);
        assert!(
            tint[2] > tint[0],
            "B−V 0.20 saturé doit rester B > R, obtenu {:?}",
            tint
        );
    }

    #[test]
    fn sprite_cores_are_centered_on_the_canvas() {
        for (index, bytes) in SPRITE_BYTES.iter().enumerate() {
            let image = decode_sprite(bytes);
            let width = image.size[0];
            let height = image.size[1];
            let peak = image
                .pixels
                .iter()
                .map(|pixel| pixel.a())
                .max()
                .expect("sprite vide");
            let threshold = (f32::from(peak) * 0.85).round() as u8;
            let mut sx = 0.0;
            let mut sy = 0.0;
            let mut sw = 0.0;
            for y in 0..height {
                for x in 0..width {
                    let alpha = image.pixels[y * width + x].a();
                    if alpha >= threshold {
                        let weight = f32::from(alpha);
                        sx += x as f32 * weight;
                        sy += y as f32 * weight;
                        sw += weight;
                    }
                }
            }
            let cx = sx / sw;
            let cy = sy / sw;
            let gx = (width as f32 - 1.0) * 0.5;
            let gy = (height as f32 - 1.0) * 0.5;
            assert!(
                (cx - gx).abs() <= 0.75 && (cy - gy).abs() <= 0.75,
                "sprite {index} cœur décalé : ({cx:.2}, {cy:.2}) contre centre ({gx:.2}, {gy:.2})"
            );
        }
    }
}
