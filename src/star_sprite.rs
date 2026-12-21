// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-21        *
// ***************************************************
//! Sprites d'étoiles découpés dans la charte de magnitude, pour l'oculaire.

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

    /// Halo coloré, puis cœur blanc. Le diamètre du cœur suit la magnitude.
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
        let opacity = opacity.clamp(0.0, 1.0);
        let halo = ((f32::from(halo) * opacity).round() as u8).max(1);
        let core = ((f32::from(core) * opacity).round() as u8).max(1);
        let pixel = 1.0 / painter.ctx().pixels_per_point().max(0.5);
        let radius = telescope_optics::core_diameter_pts(mag, pixel) * 0.5;
        if mag < 12.0 {
            let halo_r = (radius * 1.35).max(radius + pixel);
            let halo_a = ((f32::from(halo) * 0.38).round() as u8).max(1);
            painter.circle_filled(
                pos,
                halo_r,
                egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), halo_a),
            );
            let side = telescope_optics::sprite_side_pts(mag);
            let (lo, hi, t) = sprite_pair(mag);
            let tint = egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), halo);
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
        let length = telescope_optics::spike_length_pts(mag)
            * telescope_optics::spike_gain(light_gain);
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

fn sprite_pair(mag: f32) -> (usize, usize, f32) {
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
