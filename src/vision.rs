// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-20        *
// ***************************************************
//! Présentation des disques à l'écran et magnitudes visuelles.

use image::{RgbaImage, imageops::rotate180};

use crate::bodies::Body;

/// Magnitude visuelle. `r_au` est la distance au Soleil, `delta_au` celle à l'observateur.
///
/// Mars à Neptune : Meeus. Mercure, Vénus et la Terre : Mallama. Lune : Allen,
/// plus le terme de distance. `r_au` n'entre pas dans la formule de la Lune.
pub fn visual_magnitude(body: Body, r_au: f64, delta_au: f64, phase_deg: f64, lat_deg: f64) -> f64 {
    let base = 5.0 * (r_au * delta_au).max(1e-12).log10();
    match body {
        Body::Mercury => base + phase_poly(phase_deg, &MERCURY_PHASE),
        Body::Venus => {
            if phase_deg < 163.6 {
                base + phase_poly(phase_deg, &VENUS_PHASE)
            } else {
                base + phase_poly(phase_deg, &VENUS_CRESCENT)
            }
        }
        Body::Earth => base + phase_poly(phase_deg, &EARTH_PHASE),
        Body::Moon => {
            let alpha = phase_deg.abs();
            -12.73
                + 0.026 * alpha
                + 4.0e-9 * alpha.powi(4)
                + 5.0 * (delta_au / MEAN_MOON_AU).max(1e-12).log10()
        }
        Body::Mars => -1.52 + base + 0.016 * phase_deg,
        Body::Jupiter => -9.40 + base + 0.005 * phase_deg,
        Body::Saturn => {
            let b = lat_deg.to_radians().sin().abs();
            -8.88 + base + 0.044 * phase_deg - 2.60 * b + 1.25 * b * b
        }
        Body::Uranus => -7.19 + base,
        Body::Neptune => -6.87 + base,
    }
}

/// Distance moyenne de la Lune, en UA.
const MEAN_MOON_AU: f64 = 384_400.0 / 149_597_870.7;

/// Mallama : termes du polynôme de phase, de la constante jusqu'à la plus haute puissance.
const MERCURY_PHASE: [f64; 7] = [
    -0.613,
    6.3280e-2,
    -1.6336e-3,
    3.3644e-5,
    -3.4265e-7,
    1.6893e-9,
    -3.0334e-12,
];
const VENUS_PHASE: [f64; 5] = [-4.384, 1.044e-3, 3.687e-4, -2.814e-6, 8.938e-9];
const VENUS_CRESCENT: [f64; 3] = [236.05828, -2.81914, 8.39034e-3];
const EARTH_PHASE: [f64; 3] = [-3.99, -1.060e-3, 2.054e-4];

fn phase_poly(alpha: f64, terms: &[f64]) -> f64 {
    let mut acc = 0.0;
    let mut power = 1.0;
    for term in terms {
        acc += term * power;
        power *= alpha;
    }
    acc
}

/// Mode normal : les disques planétaires sont un peu plus clairs.
pub const NORMAL_PLANET_LIGHT: f32 = 1.32;
/// Mode normal : la Lune est nettement plus claire.
pub const NORMAL_MOON_LIGHT: f32 = 1.48;

/// Multiplie la lumière des pixels visibles. L'alpha reste.
pub fn scale_disk(image: &mut egui::ColorImage, factor: f32) {
    paint_disk_light(image, factor, false);
}

/// Oculaire : sous 1 le disque s'assombrit ; au-delà, il monte vers le blanc
/// sans que deux facteurs voisins finissent tous deux saturés.
pub fn scale_disk_eyepiece(image: &mut egui::ColorImage, factor: f32) {
    paint_disk_light(image, factor, true);
}

fn paint_disk_light(image: &mut egui::ColorImage, factor: f32, eyepiece: bool) {
    if (factor - 1.0).abs() < 1e-4 {
        return;
    }
    for px in &mut image.pixels {
        if px.a() < 1 {
            continue;
        }
        let (r, g, b) = unmultiplied_rgb(*px);
        *px = egui::Color32::from_rgba_unmultiplied(
            channel_light(r, factor, eyepiece),
            channel_light(g, factor, eyepiece),
            channel_light(b, factor, eyepiece),
            px.a(),
        );
    }
}

fn channel_light(channel: f32, factor: f32, eyepiece: bool) -> u8 {
    let lit = if eyepiece && factor > 1.0 {
        let lift = 1.0 - (-0.95 * (factor - 1.0)).exp();
        channel + (1.0 - channel) * lift
    } else {
        channel * factor
    };
    (lit * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Copie le raster, avec rotation de 180° si le Nord est vers le bas.
pub fn present_disk(north_up: &RgbaImage, north_down: bool) -> egui::ColorImage {
    let owned;
    let image = if north_down {
        owned = rotate180(north_up);
        &owned
    } else {
        north_up
    };
    let size = [image.width() as usize, image.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

/// `Color32` est prémultiplié : un pixel à alpha faible a des canaux déjà assombris.
fn unmultiplied_rgb(px: egui::Color32) -> (f32, f32, f32) {
    let alpha = px.a();
    if alpha == 0 {
        return (0.0, 0.0, 0.0);
    }
    if alpha == 255 {
        return (
            f32::from(px.r()) / 255.0,
            f32::from(px.g()) / 255.0,
            f32::from(px.b()) / 255.0,
        );
    }
    let scale = 255.0 / f32::from(alpha);
    (
        (f32::from(px.r()) * scale / 255.0).min(1.0),
        (f32::from(px.g()) * scale / 255.0).min(1.0),
        (f32::from(px.b()) * scale / 255.0).min(1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn venus_is_near_minus_four_and_far_brighter_than_neptune() {
        let venus = visual_magnitude(Body::Venus, 0.723, 1.0, 40.0, 0.0);
        let neptune = visual_magnitude(Body::Neptune, 30.0, 29.0, 0.0, 0.0);
        assert!(
            (-5.2..-3.5).contains(&venus),
            "Vénus {venus}, attendu près de −4"
        );
        assert!(
            (7.5..8.3).contains(&neptune),
            "Neptune {neptune}, attendu près de +8"
        );
        assert!(
            venus < neptune - 10.0,
            "Vénus {venus} Neptune {neptune}"
        );
    }

    #[test]
    fn uranus_stays_brighter_than_neptune() {
        let uranus = visual_magnitude(Body::Uranus, 19.2, 18.2, 0.0, 0.0);
        let neptune = visual_magnitude(Body::Neptune, 30.0, 29.0, 0.0, 0.0);
        assert!(uranus < neptune);
    }

    #[test]
    fn full_moon_is_very_bright() {
        let moon = visual_magnitude(Body::Moon, 1.0, MEAN_MOON_AU, 0.0, 0.0);
        assert!(moon < -12.0, "{moon}");
    }

    #[test]
    fn scale_disk_lifts_visible_pixels_and_keeps_alpha() {
        let mut image = egui::ColorImage::filled([2, 1], egui::Color32::TRANSPARENT);
        image.pixels[1] = egui::Color32::from_rgb(100, 80, 40);
        scale_disk(&mut image, NORMAL_PLANET_LIGHT);
        assert_eq!(image.pixels[0], egui::Color32::TRANSPARENT);
        assert_eq!(image.pixels[1].a(), 255);
        assert_eq!(image.pixels[1].r(), 132);
        assert_eq!(image.pixels[1].g(), 106);
        assert_eq!(image.pixels[1].b(), 53);
    }

    #[test]
    fn eyepiece_scale_dims_a_small_factor_and_lifts_a_large_one() {
        let mut dim = egui::ColorImage::filled([1, 1], egui::Color32::from_rgb(180, 180, 180));
        let mut bright = dim.clone();
        scale_disk_eyepiece(&mut dim, 0.40);
        scale_disk_eyepiece(&mut bright, 2.40);
        assert!(dim.pixels[0].r() < 90, "petit facteur {}", dim.pixels[0].r());
        assert!(bright.pixels[0].r() > 220, "grand facteur {}", bright.pixels[0].r());
        assert!(bright.pixels[0].r() > dim.pixels[0].r() + 80);
    }

    #[test]
    fn present_disk_rotates_when_north_is_down() {
        let mut image = RgbaImage::new(2, 1);
        image.put_pixel(0, 0, image::Rgba([10, 20, 30, 255]));
        image.put_pixel(1, 0, image::Rgba([40, 50, 60, 255]));
        let up = present_disk(&image, false);
        let down = present_disk(&image, true);
        assert_eq!(up.pixels[0].r(), 10);
        assert_eq!(down.pixels[0].r(), 40);
    }
}
