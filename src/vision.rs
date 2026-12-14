// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-13        *
// ***************************************************
//! Luminosité d'un télescope de 305 mm pour les disques à l'écran.
//!
//! L'ouverture collecte environ 1 800 fois plus de lumière qu'une pupille de 7 mm.
//! Mercure et Vénus saturent : disque blanc, limbe fondu. Jupiter, Saturne et la Lune
//! restent très clairs, avec assez de contraste pour les bandes et les mers. Uranus
//! reste un disque vert, Neptune un disque bleu plus sombre.

use image::{RgbaImage, imageops::rotate180};
use rayon::prelude::*;

use crate::bodies::Body;
use crate::ephemeris::{self, Appearance};

/// Brillance de surface de référence, en mag/″², voisine du disque de Neptune.
const SB_REF: f64 = 9.5;
/// Gain d'écran à cette référence. 0,22 laissait Uranus et Neptune trop petits et noirs.
const GAIN_AT_REF: f64 = 1.50;
/// Au-dessus de 1, les objets brillants montent plus vite que le flux.
/// Le contraste d'albédo est rendu plus bas, dans la courbe, pas ici.
const GAIN_GAMMA: f64 = 1.40;
/// Distance moyenne de la Lune, en UA.
const MEAN_MOON_AU: f64 = 384_400.0 / 149_597_870.7;
/// Au-delà, un point de satellite disparaît, comme à l'oculaire.
const POINT_MAG_LIMIT: f64 = 16.0;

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

/// Magnitude du disque à l'instant `jd`. La distance au Soleil est l'héliocentrique du moment.
pub fn magnitude_of(body: Body, app: &Appearance, jd: f64) -> f64 {
    let r_au = if body == Body::Moon {
        1.0
    } else {
        ephemeris::heliocentric(body, jd).length().max(1e-9)
    };
    visual_magnitude(
        body,
        r_au,
        app.distance_au,
        app.phase_angle_rad.to_degrees(),
        app.sub_observer_lat_rad.to_degrees(),
    )
}

/// Brillance moyenne de la partie éclairée, en mag/″².
pub fn surface_brightness(magnitude: f64, diameter_arcsec: f64, illuminated: f64) -> f64 {
    let radius = (diameter_arcsec * 0.5).max(1e-4);
    let area = illuminated.clamp(1e-4, 1.0) * std::f64::consts::PI * radius * radius;
    magnitude + 2.5 * area.max(1e-12).log10()
}

/// Multiplicateur appliqué au pixel linéaire (0–1) avant l'épaule.
pub fn disk_gain(surface_brightness: f64) -> f64 {
    let ratio = 10_f64.powf(-0.4 * (surface_brightness - SB_REF));
    GAIN_AT_REF * ratio.powf(GAIN_GAMMA)
}

/// Gain du disque pour le mode réel.
pub fn gain_for(body: Body, app: &Appearance, jd: f64) -> f64 {
    let mag = magnitude_of(body, app, jd);
    disk_gain(surface_brightness(
        mag,
        app.eq_diameter_arcsec,
        app.illuminated,
    ))
}

/// Éclat d'un point (satellite) sur la même exposition que les disques.
/// 0,35 à la magnitude 8. Au-delà de 16, rien.
pub fn real_point_gain(magnitude: f64) -> f64 {
    if magnitude > POINT_MAG_LIMIT {
        return 0.0;
    }
    let ratio = 10_f64.powf(-0.4 * (magnitude - 8.0));
    0.35 * ratio.powf(GAIN_GAMMA)
}

pub fn quantize_gain(gain: f64) -> i32 {
    (gain * 100.0).round().clamp(0.0, 100_000.0) as i32
}

/// Teinte ajoutée en vision réelle. Le neutre garde la photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cast {
    Neutral,
    /// Mars : un peu de rose, sans effacer les zones sombres.
    Pink,
    /// Uranus.
    Green,
    /// Neptune.
    Blue,
}

pub fn cast_of(body: Body) -> Cast {
    match body {
        Body::Mars => Cast::Pink,
        Body::Uranus => Cast::Green,
        Body::Neptune => Cast::Blue,
        _ => Cast::Neutral,
    }
}

/// Halo autour du disque. `Wash` est le reflet aveuglant de Mercure et Vénus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glare {
    None,
    /// Grand halo et limbe fondu dans le ciel.
    Wash,
}

/// Mode normal : les disques planétaires sont un peu plus clairs.
pub const NORMAL_PLANET_LIGHT: f32 = 1.32;
/// Mode normal : la Lune est nettement plus claire.
pub const NORMAL_MOON_LIGHT: f32 = 1.48;
/// Vision réelle : disques des planètes retenus, après le halo.
pub const REAL_PLANET_DISK: f32 = 0.74;
/// Vision réelle : halo des planètes nettement retenu.
pub const REAL_PLANET_HALO: f32 = 0.48;

/// Multiplie la lumière des pixels visibles. L'alpha reste.
pub fn scale_disk(image: &mut egui::ColorImage, factor: f32) {
    scale_disk_from(image, factor, 1);
}

/// Même réglage, seulement sur le disque opaque. Le halo déjà posé reste.
pub fn scale_disk_solid(image: &mut egui::ColorImage, factor: f32) {
    scale_disk_from(image, factor, 250);
}

fn scale_disk_from(image: &mut egui::ColorImage, factor: f32, min_alpha: u8) {
    if (factor - 1.0).abs() < 1e-4 {
        return;
    }
    for px in &mut image.pixels {
        if px.a() < min_alpha {
            continue;
        }
        let (r, g, b) = unmultiplied_rgb(*px);
        *px = egui::Color32::from_rgba_unmultiplied(
            (r * factor * 255.0).round().clamp(0.0, 255.0) as u8,
            (g * factor * 255.0).round().clamp(0.0, 255.0) as u8,
            (b * factor * 255.0).round().clamp(0.0, 255.0) as u8,
            px.a(),
        );
    }
}

/// `None` : pixels d'origine. Sinon courbe réelle, teinte, puis frange de limbe.
pub fn present_disk(
    north_up: &RgbaImage,
    north_down: bool,
    gain: Option<f64>,
    cast: Cast,
    glare: Glare,
) -> egui::ColorImage {
    let owned;
    let image = if north_down {
        owned = rotate180(north_up);
        &owned
    } else {
        north_up
    };
    let size = [image.width() as usize, image.height() as usize];
    let Some(gain) = gain else {
        return egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    };
    let mut pixels = image.as_raw().clone();
    for px in pixels.chunks_exact_mut(4) {
        if px[3] == 0 {
            continue;
        }
        let graded = grade_color([px[0], px[1], px[2]], gain, cast);
        px[0] = graded[0];
        px[1] = graded[1];
        px[2] = graded[2];
    }
    limb_bloom(&mut pixels, size[0], size[1], glare);
    egui::ColorImage::from_rgba_unmultiplied(size, &pixels)
}

/// Blanc d'entrée Affinity. Un canal à 68 % devient blanc.
const EYEPIECE_WHITE: f64 = 0.68;
/// Gamma Affinity. Sous 1, les tons montent : `sortie = t ^ gamma`.
const EYEPIECE_GAMMA: f64 = 0.602;
/// Écart-type du flou, en pixels de la texture.
const EYEPIECE_SIGMA: f32 = 0.9;
/// Demi-largeur du noyau. Au-delà de 2 px le poids est négligeable.
const EYEPIECE_RADIUS: i32 = 2;
/// Flou du limbe Soleil (Vision réelle) : anti-alias + lissage doux.
const SUN_SOFT_SIGMA: f32 = 1.2;
/// Demi-largeur du noyau Soleil.
const SUN_SOFT_RADIUS: i32 = 3;

/// Noir d'entrée Affinity (Lune). Sous 5 %, le canal tombe à noir.
const MOON_BLACK: f64 = 0.05;
/// Blanc d'entrée Affinity (Lune). Un canal à 45 % devient blanc.
const MOON_WHITE: f64 = 0.45;
/// Flou de base Affinity, en pixels de la texture.
const MOON_SOFT_SIGMA: f32 = 0.2;
/// Demi-largeur du noyau de base. Au-delà de 1 px le poids est négligeable.
const MOON_SOFT_RADIUS: i32 = 1;
/// Opacité du calque Screen de glow Affinity (Lune et Soleil).
const GLOW_OPACITY: f32 = 0.63;
/// Rayon max du flou de glow Affinity (Lune), en pixels.
const GLOW_RADIUS_PX: f32 = 100.0;
/// Plancher du rayon de glow sur petits disques.
const GLOW_RADIUS_MIN: f32 = 24.0;

/// Magnitude visuelle du Soleil à 1 UA.
const SUN_MAG_EARTH: f64 = -26.74;
/// Centre brûlé (blanc).
const SUN_CORE: [f32; 3] = [1.0, 1.0, 0.99];
/// Ailes du halo (crème très légère).
const SUN_WING: [f32; 3] = [1.0, 0.95, 0.88];

/// Fini oculaire sur le disque déjà gradué.
///
/// Flou gaussien de 0,9 px, puis niveaux Affinity sur chaque canal affiché.
/// Un pixel transparent compte comme du noir pour le flou et n'est pas réécrit.
pub fn eyepiece(image: &mut egui::ColorImage) {
    let [width, height] = image.size;
    if width == 0 || height == 0 {
        return;
    }
    let mut src = vec![0.0_f32; width * height * 3];
    let mut cover = vec![0.0_f32; width * height * 3];
    for (i, px) in image.pixels.iter().enumerate() {
        if px.a() == 0 {
            continue;
        }
        let base = i * 3;
        let (r, g, b) = unmultiplied_rgb(*px);
        src[base] = r;
        src[base + 1] = g;
        src[base + 2] = b;
        cover[base] = 1.0;
        cover[base + 1] = 1.0;
        cover[base + 2] = 1.0;
    }
    let blurred = gaussian_rgb(&src, width, height, EYEPIECE_SIGMA, EYEPIECE_RADIUS);
    let blurred_cover = gaussian_rgb(&cover, width, height, EYEPIECE_SIGMA, EYEPIECE_RADIUS);
    for (i, px) in image.pixels.iter_mut().enumerate() {
        let alpha = px.a();
        if alpha == 0 {
            continue;
        }
        let base = i * 3;
        // Le ciel transparent ne doit pas noircir le limbe : sinon un cercle vide apparaît.
        let weight = blurred_cover[base].max(1e-4);
        *px = egui::Color32::from_rgba_unmultiplied(
            level_byte(blurred[base] / weight),
            level_byte(blurred[base + 1] / weight),
            level_byte(blurred[base + 2] / weight),
            alpha,
        );
    }
}

/// Fini Affinity de la Lune : niveaux 5 % / 45 %, flou 0,2 px, glow Screen 63 %.
///
/// À appliquer sur le disque brut (sans courbe photométrique) : c'est le point
/// de départ des réglages Affinity. Le raster disque n'a qu'une mince marge
/// (`CANVAS_MARGIN`) : on agrandit d'abord l'image pour que le glow
/// s'éteigne avant le bord, sinon il se coupe en carré.
pub fn moon_eyepiece(image: &mut egui::ColorImage) {
    let [width, height] = image.size;
    if width == 0 || height == 0 {
        return;
    }
    let disk_side = width.min(height);
    let glow_r = moon_glow_radius(disk_side);
    let pad = glow_pad(disk_side);
    if pad > 0 {
        *image = pad_color_image(image, pad);
    }
    let [width, height] = image.size;
    let mut src = vec![0.0_f32; width * height * 3];
    for (i, px) in image.pixels.iter().enumerate() {
        if px.a() == 0 {
            continue;
        }
        let base = i * 3;
        src[base] = f32::from(px.r()) / 255.0;
        src[base + 1] = f32::from(px.g()) / 255.0;
        src[base + 2] = f32::from(px.b()) / 255.0;
    }
    let soft = gaussian_rgb(&src, width, height, MOON_SOFT_SIGMA, MOON_SOFT_RADIUS);
    let mut leveled = vec![0.0_f32; soft.len()];
    for (dst, &channel) in leveled.iter_mut().zip(soft.iter()) {
        *dst = moon_level(f64::from(channel)) as f32;
    }
    let glow = glow_rgb(&leveled, width, height, glow_r);
    write_screen_layers(image, &leveled, &glow, GLOW_OPACITY);
}

/// Magnitude visuelle du Soleil à la distance `r` : `V = −26,74 + 5 log₁₀(r)`.
pub fn sun_magnitude(distance_au: f64) -> f64 {
    SUN_MAG_EARTH + 5.0 * distance_au.max(1e-6).log10()
}

/// Intensité des filtres aveuglants. Terre ≈ 1 ; Mercure un peu plus ; Neptune ≳ 0,45.
///
/// Même depuis Neptune (~−19), le Soleil écrase Sirius (~−1,5) : le plancher
/// reste haut. Au-delà de la Terre la courbe s'aplatit pour ne pas noyer le
/// limbe quand le disque remplit le cadre (Mercure).
pub fn sun_glare_scale(magnitude: f64) -> f32 {
    // Plancher de la rampe encore bien plus brillant que Sirius.
    const DIM: f64 = -14.0;
    const FLOOR: f64 = 0.45;
    let span = (DIM - SUN_MAG_EARTH).max(1e-6);
    let raw = (DIM - magnitude) / span;
    let t = if raw <= 1.0 {
        raw.clamp(FLOOR, 1.0)
    } else {
        // Soft knee : Mercure ~1,12 plutôt que 1,45.
        1.0 + (raw - 1.0) / (1.0 + 1.8 * (raw - 1.0))
    };
    (t as f32).powf(1.05)
}

/// Facteur de phase des planètes : un croissant garde un halo plus court.
pub fn planet_phase_glare(illuminated: f64) -> f32 {
    illuminated.clamp(0.05, 1.0).powf(0.42) as f32
}

/// Halo Vision réelle d'une planète : magnitude, puis fraction éclairée.
pub fn planet_hdr_glare(magnitude: f64, illuminated: f64) -> f32 {
    (body_glare_scale(magnitude) * planet_phase_glare(illuminated)).clamp(0.08, 1.2)
}

/// Intensité HDR pour Lune / planètes (magnitudes ~−13 … +8).
///
/// Lune ≈ 1,1 ; Vénus ≈ 0,85 (genre Soleil depuis Saturne) ; Uranus/Neptune ≈ 0,15–0,25.
pub fn body_glare_scale(magnitude: f64) -> f32 {
    const BRIGHT: f64 = -13.0;
    const VENUS: f64 = -4.4;
    const DIM: f64 = 8.5;
    let m = magnitude.clamp(BRIGHT, DIM);
    let glare = if m <= VENUS {
        // Lune → Vénus : 1,15 → 0,86
        let t = (VENUS - m) / (VENUS - BRIGHT);
        0.86 + 0.29 * t
    } else {
        // Vénus → géantes de glace : 0,86 → ~0,15
        let t = ((DIM - m) / (DIM - VENUS)).clamp(0.0, 1.0);
        0.15 + 0.71 * t.powf(1.35)
    };
    (glare as f32).clamp(0.14, 1.2)
}

/// Marge de bloom autour d'un disque déjà rasterisé.
///
/// Dimensionnée pour contenir un halo **circulaire** + une couronne
/// transparente : le carré de texture ne doit jamais se lire à l'écran.
pub fn disk_glare_pad(disk_side: usize, glare: f32) -> usize {
    let g = glare.clamp(0.0, 1.5);
    let core_r = (disk_side as f32 * 0.5).max(1.0);
    let glow_extra = core_r * (0.40 + 0.70 * g);
    let clear = (core_r * 0.18).max(8.0);
    (glow_extra + clear)
        .ceil()
        .clamp(16.0, (disk_side as f32 * 1.15).max(16.0)) as usize
}

/// Facteur de phase pour la Lune : croissant mince → halo réduit.
pub fn moon_phase_glare(illuminated: f64) -> f32 {
    illuminated.clamp(0.02, 1.0).powf(0.42) as f32
}

/// Intensité HDR Lune : plus douce que les planètes (garde mers / relief).
pub fn moon_hdr_glare(magnitude: f64, illuminated: f64) -> f32 {
    let raw = body_glare_scale(magnitude) * moon_phase_glare(illuminated);
    (raw * 0.42).clamp(0.08, 0.58)
}

/// Bloom HDR d'un disque texturé (Vision réelle).
///
/// La source est la partie éclairée : un croissant donne un halo en croissant.
/// L'énergie tombe avant le bord du carré. `pad_override` force la marge (Lune).
/// `disk_side` : diamètre du disque avant glow ; défaut = côté image courant.
pub fn apply_disk_glare(
    image: &mut egui::ColorImage,
    glare: f32,
    pad_override: Option<usize>,
    disk_side: Option<usize>,
) {
    let glare = glare.clamp(0.0, 1.5);
    if glare < 0.08 {
        return;
    }
    let [w0, h0] = image.size;
    if w0 == 0 || h0 == 0 {
        return;
    }
    let core_side = disk_side.unwrap_or(w0.min(h0)).clamp(1, w0.min(h0));
    let pad = pad_override.unwrap_or_else(|| disk_glare_pad(core_side, glare));
    if pad > 0 {
        *image = pad_color_image(image, pad);
    }
    let [width, height] = image.size;
    let core_r = (core_side as f32 * 0.5 - 0.5).max(1.0);
    let field_r = (width.min(height) as f32 * 0.5 - 0.5).max(core_r);
    let cx = (width as f32 - 1.0) * 0.5;
    let cy = (height as f32 - 1.0) * 0.5;
    let clear = (field_r * 0.14).max(6.0);
    let glow_r = (field_r - clear).max(core_r * 1.08);

    let mut src = vec![0.0_f32; width * height * 3];
    let mut tint = [0.0_f32; 3];
    let mut tint_w = 0.0_f32;
    for (i, px) in image.pixels.iter().enumerate() {
        if px.a() < 12 {
            continue;
        }
        let (r, g, b) = unmultiplied_rgb(*px);
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        if luma < 0.06 {
            continue;
        }
        let w = f32::from(px.a()) / 255.0 * luma;
        let o = i * 3;
        src[o] = r * w;
        src[o + 1] = g * w;
        src[o + 2] = b * w;
        if px.a() >= 180 {
            tint[0] += r * w;
            tint[1] += g * w;
            tint[2] += b * w;
            tint_w += w;
        }
    }
    if tint_w > 1e-3 {
        tint[0] /= tint_w;
        tint[1] /= tint_w;
        tint[2] /= tint_w;
    } else {
        tint = SUN_CORE;
    }
    let wing = [
        (tint[0] * 0.62 + SUN_WING[0] * 0.38).min(1.0),
        (tint[1] * 0.62 + SUN_WING[1] * 0.38).min(1.0),
        (tint[2] * 0.62 + SUN_WING[2] * 0.38).min(1.0),
    ];

    let sigma = (core_r * (0.18 + 0.16 * glare)).clamp(4.0, 56.0);
    let radius = (sigma * 2.8).round().clamp(4.0, 72.0) as i32;
    let blurred = gaussian_rgb(&src, width, height, sigma, radius);
    let gain = (1.7 + 1.5 * glare).clamp(1.2, 3.6);

    image
        .pixels
        .par_chunks_mut(width)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, px) in row.iter_mut().enumerate() {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let r = (dx * dx + dy * dy).sqrt();
                if r >= glow_r {
                    continue;
                }
                let radial = 1.0 - smoothstep_f(glow_r * 0.72, glow_r, r);
                if radial < 1e-4 {
                    continue;
                }
                let o = (y * width + x) * 3;
                let bloom = (blurred[o] + blurred[o + 1] + blurred[o + 2]) / 3.0 * gain * radial;
                if bloom < 1.5e-4 {
                    continue;
                }
                // Courbe ouverte : le halo reste lisible loin du limbe.
                let lum = (1.0 - (-1.0 * bloom).exp()).clamp(0.0, 1.0);
                if lum < 1.2e-4 {
                    continue;
                }
                let hr = wing[0] * lum;
                let hg = wing[1] * lum;
                let hb = wing[2] * lum;
                let a_hdr = (lum * 255.0).round().clamp(0.0, 255.0) as u8;
                if a_hdr < 2 {
                    continue;
                }

                if px.a() > 0 {
                    let (r0, g0, b0) = unmultiplied_rgb(*px);
                    let luma0 = 0.2126 * r0 + 0.7152 * g0 + 0.0722 * b0;
                    let on_disk = px.a() >= 250;
                    let strength = if on_disk {
                        let lit = smoothstep_f(0.04, 0.22, luma0);
                        (0.04 + 0.18 * lit).clamp(0.0, 0.28) * lit
                    } else {
                        1.0
                    };
                    if strength < 1e-4 && on_disk {
                        continue;
                    }
                    let a = if on_disk {
                        px.a()
                    } else {
                        u8::max(px.a(), a_hdr)
                    };
                    *px = egui::Color32::from_rgba_unmultiplied(
                        ((r0 + hr * (1.0 - r0) * strength).min(1.0) * 255.0).round() as u8,
                        ((g0 + hg * (1.0 - g0) * strength).min(1.0) * 255.0).round() as u8,
                        ((b0 + hb * (1.0 - b0) * strength).min(1.0) * 255.0).round() as u8,
                        a,
                    );
                    continue;
                }

                *px = egui::Color32::from_rgba_unmultiplied(
                    (hr * 255.0).round().clamp(0.0, 255.0) as u8,
                    (hg * 255.0).round().clamp(0.0, 255.0) as u8,
                    (hb * 255.0).round().clamp(0.0, 255.0) as u8,
                    a_hdr,
                );
            }
        });
}

/// Étoile dans un champ carré : le noyau garde `core_side`, le bloom remplit `field_side`.
///
/// `core_side` ≤ `field_side`. Affiché à la taille du viewport, le diamètre
/// angulaire du disque reste `core_side/field_side` du carré.
///
/// Quand le disque occupe déjà une grande fraction du champ (Terre → Mercure),
/// le bloom est ramené et le limbe un peu nettoyé pour garder le même look
/// qu'à Jupiter : disque lisible, halo autour, sans boule blanche.
pub fn sun_star(field_side: usize, core_side: usize, distance_au: f64) -> egui::ColorImage {
    let field_side = field_side.max(16);
    let core_side = core_side.clamp(4, field_side.saturating_sub(2).max(4));
    let mut image = egui::ColorImage::filled([field_side, field_side], egui::Color32::TRANSPARENT);
    let mag = sun_magnitude(distance_au);
    let glare = sun_glare_scale(mag);
    let core_r = (core_side as f32 * 0.5 - 0.5).max(1.0);
    let field_r = (field_side as f32 * 0.5 - 0.5).max(core_r);
    let cx = (field_side as f32 - 1.0) * 0.5;
    let cy = cx;
    let fill = (core_r / field_r).clamp(0.004, 1.0);
    // Petit disque (géantes) → look « étoile aveuglante » ; gros disque → limbe lisible.
    let starness = (1.0 - fill).powf(1.35);
    // Fraction occupée → bloom moins agressif (Mercure remplit le cadre).
    let bloom_glare =
        (glare * (1.0 - 0.55 * fill.powf(1.35)) + 0.18 * starness * glare).clamp(0.40, 1.35);
    // Streaks : plus marqués quand le Soleil est un point (Saturne / Neptune).
    let streak_gain =
        (glare * (1.0 - 0.38 * fill.powf(1.2)) + 0.35 * starness * glare).clamp(0.45, 1.55);

    // Noyau toujours franc ; le glare joue surtout sur halo / streaks.
    let w_core = (1.02 + 0.22 * glare + 0.12 * starness).clamp(0.90, 1.45);
    let w_near = (1.08 * bloom_glare).clamp(0.50, 1.35);
    let w_far = (0.86 * bloom_glare + 0.12 * starness).clamp(0.35, 1.15);
    // Voile lointain généreux sur petit disque (Soleil = étoile depuis Saturne).
    let w_wing = (0.58 * bloom_glare + 0.28 * starness).clamp(0.28, 1.05);
    let w_streak = (0.26 * streak_gain + 0.22 * starness * glare).clamp(0.12, 0.55);
    let w_streak_fine = (0.12 * streak_gain + 0.10 * starness * glare).clamp(0.05, 0.28);
    let w_cross =
        (0.036 * glare * (1.0 - 0.30 * fill) + 0.04 * starness * glare).clamp(0.018, 0.12);
    // Limbe un peu plus large : anti-alias avant le flou gaussien.
    let limb_in = 0.80 + 0.06 * fill;
    let limb_out = 1.22 - 0.06 * fill;
    // Flare long mais coupé avant le bord (évite le carré visible).
    let streak_len = field_r * 0.82;
    let streak_th = (core_r * (0.15 + 0.055 * glare) * (1.0 - 0.28 * fill)
        + field_r * (0.028 + 0.022 * starness))
        .max(field_r * 0.028);
    let streak_fine_th = streak_th * 0.36;
    let cross_len = field_r * (0.72 + 0.08 * starness);
    let wing_len = 0.42 + 0.18 * starness + 0.06 * bloom_glare;

    image
        .pixels
        .par_chunks_mut(field_side)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, px) in row.iter_mut().enumerate() {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let r = (dx * dx + dy * dy).sqrt();
                let u = r / core_r;
                let t = r / field_r;
                // Enveloppe circulaire : tôt si étoile (petit disque), tard si Mercure remplit.
                let (r_lo, r_hi) = if fill > 0.55 {
                    (0.88, 0.985)
                } else {
                    (0.55, 0.90)
                };
                let radial = (1.0 - smoothstep_f(r_lo, r_hi, t)).powi(2);
                if radial < 1e-4 {
                    continue;
                }

                let core = w_core * (1.0 - smoothstep_f(limb_in, limb_out, u));
                let bloom = w_near / (1.0 + u * u)
                    + w_far / (1.0 + (u * 0.48).powi(2)).powf(1.28)
                    + w_wing * (-t / wing_len).exp();

                let ang = dy.atan2(dx);
                let cross =
                    soft_cross(ang, r, cross_len, (core_r * 0.11).max(field_r * 0.022)) * w_cross;
                let streak = soft_streak(dx, dy, streak_len, streak_th) * w_streak
                    + soft_streak(dx, dy, streak_len * 0.90, streak_fine_th) * w_streak_fine;

                // Sur le disque, le halo ne doit pas saturer le limbe en blanc.
                let haze = (bloom + cross + streak) * (1.0 - 0.50 * core.min(1.0)) * radial;
                let energy = core * radial.max(0.85) + haze;
                let lum = (energy / (1.0 + 0.42 * energy)).clamp(0.0, 1.0);
                if lum < 1.5e-4 {
                    continue;
                }

                let wing = (haze / (core + haze + 1e-4)).clamp(0.0, 1.0);
                let wing = wing * wing;
                let mut rgb = [
                    SUN_CORE[0] * (1.0 - wing) + SUN_WING[0] * wing,
                    SUN_CORE[1] * (1.0 - wing) + SUN_WING[1] * wing,
                    SUN_CORE[2] * (1.0 - wing) + SUN_WING[2] * wing,
                ];
                for c in &mut rgb {
                    *c = (*c * lum * radial).min(1.0);
                }
                let peak = rgb[0].max(rgb[1]).max(rgb[2]);
                // Couverture du disque = même softstep que le noyau (pas de seuil dur).
                let disk = (1.0 - smoothstep_f(limb_in, limb_out, u)).clamp(0.0, 1.0) * radial;
                let alpha_f = disk.max(peak);
                let a = (alpha_f * 255.0).round().clamp(0.0, 255.0) as u8;
                if a == 0 {
                    continue;
                }
                *px = egui::Color32::from_rgba_unmultiplied(
                    (rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8,
                    (rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8,
                    (rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8,
                    a,
                );
            }
        });
    soften_sun_disk(&mut image);
    // Le flou peut remonter un peu d'alpha au bord : coupe circulaire dure.
    circular_sun_field_fade(&mut image, fill);
    image
}

/// Léger flou gaussien pré-multiplié : limbe lisse sans pixellisation.
fn soften_sun_disk(image: &mut egui::ColorImage) {
    let [width, height] = image.size;
    if width < 8 || height < 8 {
        return;
    }
    let n = width * height;
    let mut premul = vec![0.0_f32; n * 3];
    let mut alpha = vec![0.0_f32; n * 3];
    for (i, px) in image.pixels.iter().enumerate() {
        let a = f32::from(px.a()) / 255.0;
        let o = i * 3;
        premul[o] = f32::from(px.r()) / 255.0 * a;
        premul[o + 1] = f32::from(px.g()) / 255.0 * a;
        premul[o + 2] = f32::from(px.b()) / 255.0 * a;
        alpha[o] = a;
        alpha[o + 1] = a;
        alpha[o + 2] = a;
    }
    let soft_rgb = gaussian_rgb(&premul, width, height, SUN_SOFT_SIGMA, SUN_SOFT_RADIUS);
    let soft_a = gaussian_rgb(&alpha, width, height, SUN_SOFT_SIGMA, SUN_SOFT_RADIUS);
    for (i, px) in image.pixels.iter_mut().enumerate() {
        let o = i * 3;
        let a = soft_a[o].clamp(0.0, 1.0);
        if a < 1.0 / 255.0 {
            *px = egui::Color32::TRANSPARENT;
            continue;
        }
        let inv = 1.0 / a;
        *px = egui::Color32::from_rgba_unmultiplied(
            (soft_rgb[o] * inv * 255.0).round().clamp(0.0, 255.0) as u8,
            (soft_rgb[o + 1] * inv * 255.0).round().clamp(0.0, 255.0) as u8,
            (soft_rgb[o + 2] * inv * 255.0).round().clamp(0.0, 255.0) as u8,
            (a * 255.0).round().clamp(0.0, 255.0) as u8,
        );
    }
}

/// Croix de diffraction (4 bras) fine — contribution mineure au halo.
fn soft_cross(angle: f32, r: f32, length: f32, half_width: f32) -> f32 {
    if r < 1.0 || r > length {
        return 0.0;
    }
    // Distance angulaire au plus proche axe horizontal/vertical.
    let a = angle.rem_euclid(std::f32::consts::FRAC_PI_2);
    let d = a.min(std::f32::consts::FRAC_PI_2 - a) * r;
    let fall = (1.0 - r / length).clamp(0.0, 1.0);
    let along = fall.powf(1.55) * (0.55 + 0.45 * fall);
    let across = (-0.5 * (d / half_width.max(0.5)).powi(2)).exp();
    along * across
}

/// Streak horizontal : noyau fin + ailes larges (flare d'objectif).
fn soft_streak(dx: f32, dy: f32, length: f32, thickness: f32) -> f32 {
    if length <= 1.0 {
        return 0.0;
    }
    let along = (1.0 - dx.abs() / length).clamp(0.0, 1.0);
    // Plus présent près du disque, chute progressive vers les bouts.
    let along = along.powf(0.92) * (0.38 + 0.62 * along.sqrt());
    let th = thickness.max(0.5);
    let core = (-0.5 * (dy / (th * 0.36)).powi(2)).exp();
    let wing = (-0.5 * (dy / (th * 1.22)).powi(2)).exp();
    let across = 0.62 * core + 0.38 * wing;
    along * across
}

/// Coupe le halo en disque et force la transparence totale avant le bord
/// du canvas (évite le rectangle gris sur fond noir).
///
/// `fill` = rayon noyau / rayon champ : un gros disque (Mercure) garde le
/// fondu près du bord ; une étoile (Saturne) coupe plus tôt.
fn circular_sun_field_fade(image: &mut egui::ColorImage, fill: f32) {
    let [w, h] = image.size;
    if w == 0 || h == 0 {
        return;
    }
    let cx = (w as f32 - 1.0) * 0.5;
    let cy = (h as f32 - 1.0) * 0.5;
    let r_max = cx.min(cy);
    let fill = fill.clamp(0.0, 1.0);
    let r0 = r_max * (0.50 + 0.40 * fill);
    let r1 = r_max * (0.92 + 0.06 * fill).min(0.988);
    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let r = (dx * dx + dy * dy).sqrt();
            let fade = if r >= r1 {
                0.0
            } else if r <= r0 {
                1.0
            } else {
                let t = ((r - r0) / (r1 - r0)).clamp(0.0, 1.0);
                let s = t * t * (3.0 - 2.0 * t);
                (1.0 - s).powi(2)
            };
            let i = y * w + x;
            if fade <= 1.0e-4 {
                image.pixels[i] = egui::Color32::TRANSPARENT;
                continue;
            }
            let px = image.pixels[i];
            if px.a() == 0 {
                continue;
            }
            let a = (f32::from(px.a()) * fade).round().clamp(0.0, 255.0) as u8;
            if a == 0 {
                image.pixels[i] = egui::Color32::TRANSPARENT;
            } else {
                image.pixels[i] = egui::Color32::from_rgba_unmultiplied(
                    (f32::from(px.r()) * fade).round().clamp(0.0, 255.0) as u8,
                    (f32::from(px.g()) * fade).round().clamp(0.0, 255.0) as u8,
                    (f32::from(px.b()) * fade).round().clamp(0.0, 255.0) as u8,
                    a,
                );
            }
        }
    }
}

/// Rayon de glow Affinity selon le côté du disque (plafond 100 px).
pub fn moon_glow_radius(disk_side: usize) -> f32 {
    ((disk_side as f32) * 0.12).clamp(GLOW_RADIUS_MIN, GLOW_RADIUS_PX)
}

/// Marge transparente pour que le glow ne touche pas le bord (Lune).
pub fn glow_pad(disk_side: usize) -> usize {
    (moon_glow_radius(disk_side) * 2.0).ceil() as usize
}

fn write_screen_layers(
    image: &mut egui::ColorImage,
    base_layer: &[f32],
    glow: &[f32],
    opacity: f32,
) {
    for (i, px) in image.pixels.iter_mut().enumerate() {
        let alpha = px.a();
        let o = i * 3;
        // Face sombre opaque : pas de Screen glow (sinon gris plat).
        // Le halo Affinity reste dans la marge (α == 0 → ci-dessous).
        let glow_gain = if alpha >= 250 {
            let base_peak = base_layer[o].max(base_layer[o + 1]).max(base_layer[o + 2]);
            smoothstep_f(0.03, 0.18, base_peak)
        } else {
            1.0
        };
        let out = [
            screen_mix(base_layer[o], glow[o], opacity * glow_gain),
            screen_mix(base_layer[o + 1], glow[o + 1], opacity * glow_gain),
            screen_mix(base_layer[o + 2], glow[o + 2], opacity * glow_gain),
        ];
        if alpha == 0 {
            let peak = out.into_iter().fold(0.0_f32, f32::max);
            let a = (peak * 255.0).round().clamp(0.0, 255.0) as u8;
            if a == 0 {
                continue;
            }
            *px = egui::Color32::from_rgba_unmultiplied(
                (out[0] * 255.0).round().clamp(0.0, 255.0) as u8,
                (out[1] * 255.0).round().clamp(0.0, 255.0) as u8,
                (out[2] * 255.0).round().clamp(0.0, 255.0) as u8,
                a,
            );
            continue;
        }
        *px = egui::Color32::from_rgba_unmultiplied(
            (out[0] * 255.0).round().clamp(0.0, 255.0) as u8,
            (out[1] * 255.0).round().clamp(0.0, 255.0) as u8,
            (out[2] * 255.0).round().clamp(0.0, 255.0) as u8,
            alpha,
        );
    }
}

fn pad_color_image(image: &egui::ColorImage, pad: usize) -> egui::ColorImage {
    let [width, height] = image.size;
    let new_w = width + 2 * pad;
    let new_h = height + 2 * pad;
    let mut out = egui::ColorImage::filled([new_w, new_h], egui::Color32::TRANSPARENT);
    for y in 0..height {
        let src = y * width;
        let dst = (y + pad) * new_w + pad;
        out.pixels[dst..dst + width].copy_from_slice(&image.pixels[src..src + width]);
    }
    out
}

fn level_byte(channel: f32) -> u8 {
    let y = ocular_level(f64::from(channel));
    (y * 255.0).round().clamp(0.0, 255.0) as u8
}

/// `sortie = clamp(entrée / 0,68, 0, 1) ^ 0,602`, sur un canal déjà affiché (0–1).
fn ocular_level(channel: f64) -> f64 {
    let t = (channel / EYEPIECE_WHITE).clamp(0.0, 1.0);
    t.powf(EYEPIECE_GAMMA)
}

/// `sortie = clamp((entrée − 0,05) / 0,40, 0, 1)`, gamma Affinity = 1.
fn moon_level(channel: f64) -> f64 {
    ((channel - MOON_BLACK) / (MOON_WHITE - MOON_BLACK)).clamp(0.0, 1.0)
}

/// Screen avec opacité : `base + glow × (1 − base) × opacity`.
fn screen_mix(base: f32, glow: f32, opacity: f32) -> f32 {
    (base + glow * (1.0 - base) * opacity).clamp(0.0, 1.0)
}

/// Glow Affinity : flou large via sous-échantillon + trois box blur.
fn glow_rgb(src: &[f32], width: usize, height: usize, radius_px: f32) -> Vec<f32> {
    if width < 4 || height < 4 {
        return src.to_vec();
    }
    let dw = ((width as f32) * 10.0 / radius_px)
        .round()
        .clamp(16.0, 256.0) as usize;
    let dh = (height * dw / width).clamp(8, 256);
    let mut small = vec![0.0_f32; dw * dh * 3];
    let mut weight = vec![0.0_f32; dw * dh];
    for y in 0..height {
        let sy = y * dh / height;
        for x in 0..width {
            let i = (y * width + x) * 3;
            let peak = src[i].max(src[i + 1]).max(src[i + 2]);
            if peak <= 0.0 {
                continue;
            }
            let sx = x * dw / width;
            let k = sy * dw + sx;
            let o = k * 3;
            small[o] += src[i];
            small[o + 1] += src[i + 1];
            small[o + 2] += src[i + 2];
            weight[k] += 1.0;
        }
    }
    for k in 0..weight.len() {
        let w = weight[k];
        if w <= 0.0 {
            continue;
        }
        let o = k * 3;
        small[o] /= w;
        small[o + 1] /= w;
        small[o + 2] /= w;
    }
    let radius = (radius_px * dw as f32 / width as f32)
        .round()
        .clamp(1.0, 48.0) as i32;
    for channel in 0..3 {
        let mut plane = vec![0.0_f32; dw * dh];
        for k in 0..plane.len() {
            plane[k] = small[k * 3 + channel];
        }
        box_blur(&mut plane, dw, dh, radius);
        box_blur(&mut plane, dw, dh, radius);
        box_blur(&mut plane, dw, dh, radius);
        for k in 0..plane.len() {
            small[k * 3 + channel] = plane[k];
        }
    }
    let mut out = vec![0.0_f32; width * height * 3];
    for y in 0..height {
        let fy = (y as f32 + 0.5) * dh as f32 / height as f32 - 0.5;
        for x in 0..width {
            let fx = (x as f32 + 0.5) * dw as f32 / width as f32 - 0.5;
            let o = (y * width + x) * 3;
            for channel in 0..3 {
                out[o + channel] = sample_blur_channel(&small, dw, dh, fx, fy, channel);
            }
        }
    }
    out
}

fn sample_blur_channel(buf: &[f32], w: usize, h: usize, x: f32, y: f32, channel: usize) -> f32 {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let at = |xx: usize, yy: usize| buf[(yy * w + xx) * 3 + channel];
    let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
    let bottom = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
    top * (1.0 - ty) + bottom * ty
}

fn gaussian_rgb(src: &[f32], width: usize, height: usize, sigma: f32, radius: i32) -> Vec<f32> {
    let long = width.max(height);
    if long > 960 {
        let step = long.div_ceil(960).max(2);
        return gaussian_rgb_reduced(src, width, height, sigma, radius, step);
    }
    gaussian_rgb_exact(src, width, height, sigma, radius)
}

fn gaussian_rgb_exact(src: &[f32], width: usize, height: usize, sigma: f32, radius: i32) -> Vec<f32> {
    let kernel = gaussian_kernel(sigma, radius);
    let mut horizontal = vec![0.0_f32; src.len()];
    blur_rgb_axis(src, &mut horizontal, width, height, &kernel, radius, true);
    let mut out = vec![0.0_f32; src.len()];
    blur_rgb_axis(&horizontal, &mut out, width, height, &kernel, radius, false);
    out
}

/// Halo large : le flou se fait sur une image réduite, puis on remonte.
fn gaussian_rgb_reduced(
    src: &[f32],
    width: usize,
    height: usize,
    sigma: f32,
    radius: i32,
    step: usize,
) -> Vec<f32> {
    let sw = width.div_ceil(step).max(1);
    let sh = height.div_ceil(step).max(1);
    let mut small = vec![0.0_f32; sw * sh * 3];
    let mut count = vec![0.0_f32; sw * sh];
    for y in 0..height {
        let sy = y / step;
        for x in 0..width {
            let sx = x / step;
            let src_i = (y * width + x) * 3;
            let dst = sy * sw + sx;
            let o = dst * 3;
            small[o] += src[src_i];
            small[o + 1] += src[src_i + 1];
            small[o + 2] += src[src_i + 2];
            count[dst] += 1.0;
        }
    }
    for (dst, n) in count.iter().enumerate() {
        if *n <= 0.0 {
            continue;
        }
        let o = dst * 3;
        small[o] /= n;
        small[o + 1] /= n;
        small[o + 2] /= n;
    }
    let small_sigma = (sigma / step as f32).max(0.8);
    let small_radius = ((radius as f32 / step as f32).round() as i32).max(2);
    let blurred = gaussian_rgb_exact(&small, sw, sh, small_sigma, small_radius);
    let mut out = vec![0.0_f32; width * height * 3];
    out.par_chunks_mut(width * 3)
        .enumerate()
        .for_each(|(y, row)| {
            let fy = (y as f32 + 0.5) / step as f32 - 0.5;
            for x in 0..width {
                let fx = (x as f32 + 0.5) / step as f32 - 0.5;
                let o = x * 3;
                for channel in 0..3 {
                    row[o + channel] = sample_blur_channel(&blurred, sw, sh, fx, fy, channel);
                }
            }
        });
    out
}

fn gaussian_kernel(sigma: f32, radius: i32) -> Vec<f32> {
    let mut weights = vec![0.0_f32; (2 * radius + 1) as usize];
    let mut sum = 0.0;
    for offset in -radius..=radius {
        let x = offset as f32 / sigma;
        let weight = (-0.5 * x * x).exp();
        weights[(offset + radius) as usize] = weight;
        sum += weight;
    }
    for weight in &mut weights {
        *weight /= sum;
    }
    weights
}

fn blur_rgb_axis(
    src: &[f32],
    dst: &mut [f32],
    width: usize,
    height: usize,
    kernel: &[f32],
    radius: i32,
    horizontal: bool,
) {
    let extent = if horizontal { width } else { height };
    dst.par_chunks_mut(width * 3)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..width {
                let mut acc = [0.0_f32; 3];
                for (k, weight) in kernel.iter().enumerate() {
                    let sample = if horizontal { x } else { y } as i32 + k as i32 - radius;
                    if sample < 0 || sample >= extent as i32 {
                        continue;
                    }
                    let (sx, sy) = if horizontal {
                        (sample as usize, y)
                    } else {
                        (x, sample as usize)
                    };
                    let i = (sy * width + sx) * 3;
                    for channel in 0..3 {
                        acc[channel] += src[i + channel] * weight;
                    }
                }
                let o = x * 3;
                row[o] = acc[0];
                row[o + 1] = acc[1];
                row[o + 2] = acc[2];
            }
        });
}

#[cfg(test)]
pub fn tone_channel(channel: u8, gain: f64) -> u8 {
    let y = tone_luma(f64::from(channel) / 255.0, gain, 0.0);
    (y * 255.0).round().clamp(0.0, 255.0) as u8
}

pub fn tone_rgb(color: [u8; 3], gain: f64) -> egui::Color32 {
    let graded = grade_color(color, gain, Cast::Neutral);
    egui::Color32::from_rgb(graded[0], graded[1], graded[2])
}

/// Canal gris, ou couleur graduée. Sert aux tests et aux points de satellites.
pub fn grade_color(color: [u8; 3], gain: f64, cast: Cast) -> [u8; 3] {
    let lin = [
        f64::from(color[0]) / 255.0,
        f64::from(color[1]) / 255.0,
        f64::from(color[2]) / 255.0,
    ];
    let luma = rec709(lin);
    if luma < 1e-8 || gain <= 0.0 {
        return [0, 0, 0];
    }
    let spec = cast_spec(cast);
    let max_channel = lin.iter().copied().fold(0.0_f64, f64::max);
    let signal = luma * (1.0 - spec.max_blend) + max_channel * spec.max_blend;
    let ratios = if let Some(toward) = spec.toward {
        let target = rec709(toward);
        let mut mixed = [0.0; 3];
        for i in 0..3 {
            let current = lin[i] / luma;
            let goal = toward[i] / target;
            mixed[i] = current * (1.0 - spec.mix) + goal * spec.mix;
        }
        mixed
    } else {
        [lin[0] / luma, lin[1] / luma, lin[2] / luma]
    };
    let used_gain = gain * spec.gain_mul;
    let mut sat = spec.sat;
    if cast == Cast::Neutral {
        let preview = tone_luma(signal, used_gain, 0.0);
        let fade = ((preview - 0.80) / 0.20).clamp(0.0, 1.0);
        sat = (0.40 - 0.22 * fade).max(0.18);
    }
    let new_luma = tone_luma(signal, used_gain, spec.extra_room);
    let mut raw = [0.0; 3];
    for i in 0..3 {
        raw[i] = new_luma * (1.0 + (ratios[i] - 1.0) * sat);
    }
    let peak = raw.into_iter().fold(0.0_f64, f64::max);
    if peak > 1.0 && new_luma < 0.999 {
        let fit = (1.0 - new_luma) / (peak - new_luma).max(1e-6);
        let fit = fit.min(1.0);
        for channel in &mut raw {
            *channel = new_luma + (*channel - new_luma) * fit;
        }
    }
    raw.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
}

struct CastSpec {
    toward: Option<[f64; 3]>,
    mix: f64,
    sat: f64,
    gain_mul: f64,
    max_blend: f64,
    extra_room: f64,
}

fn cast_spec(cast: Cast) -> CastSpec {
    match cast {
        Cast::Neutral => CastSpec {
            toward: None,
            mix: 0.0,
            sat: 0.38,
            gain_mul: 1.0,
            max_blend: 0.0,
            extra_room: 0.0,
        },
        Cast::Pink => CastSpec {
            toward: Some([1.0, 0.68, 0.60]),
            mix: 0.30,
            sat: 0.58,
            gain_mul: 1.0,
            max_blend: 0.62,
            extra_room: 0.14,
        },
        Cast::Green => CastSpec {
            toward: Some([0.40, 1.0, 0.55]),
            mix: 0.60,
            sat: 0.90,
            gain_mul: 1.55,
            max_blend: 0.0,
            extra_room: 0.0,
        },
        Cast::Blue => CastSpec {
            toward: Some([0.26, 0.48, 1.0]),
            mix: 0.66,
            sat: 1.0,
            gain_mul: 3.6,
            max_blend: 0.22,
            extra_room: 0.0,
        },
    }
}

/// Niveau d'un albédo. Le pic suit le gain ; au blanc, une fenêtre reste ouverte
/// pour les bandes, les mers et les taches.
fn tone_luma(x: f64, gain: f64, extra_room: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0 || gain <= 0.0 {
        return 0.0;
    }
    let peak = peak_of(gain);
    let hot = ((peak - 0.73) / 0.26).clamp(0.0, 1.0);
    let room = (peak * (1.0 - hot) + (0.44 + extra_room) * hot).min(peak);
    let floor = (peak - room).max(0.0);
    let gamma = 1.0 + 0.72 * hot;
    let gate = smoothstep(0.012, 0.10, x);
    ((floor + room * x.powf(gamma)) * gate).clamp(0.0, 1.0)
}

fn peak_of(gain: f64) -> f64 {
    if gain <= 0.0 {
        return 0.0;
    }
    let slow = 0.54 + 0.098 * gain.max(0.05).ln();
    let t = ((gain - 7.0) / 22.0).clamp(0.0, 1.0);
    let w = t * t * (3.0 - 2.0 * t);
    (slow * (1.0 - w) + 0.992 * w).clamp(0.0, 0.992)
}

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn rec709(rgb: [f64; 3]) -> f64 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// Frange claire dans la marge transparente. `Wash` voile aussi la face éclairée.
fn limb_bloom(pixels: &mut [u8], width: usize, height: usize, glare: Glare) {
    let (frac, outside, onto) = match glare {
        Glare::None => return,
        // Assez court pour s'éteindre dans la marge du carré (1,22 rayon).
        Glare::Wash => (0.036_f32, 1.10_f32, 0.40_f32),
    };
    if width < 4 || height < 4 {
        return;
    }
    let dw = width.min(128);
    let dh = (height * dw / width).clamp(4, 160);
    let mut small = vec![0.0_f32; dw * dh];
    for y in 0..height {
        let sy = y * dh / height;
        let row = y * width;
        for x in 0..width {
            let i = (row + x) * 4;
            if pixels[i + 3] == 0 {
                continue;
            }
            let lum = (0.2126 * f32::from(pixels[i])
                + 0.7152 * f32::from(pixels[i + 1])
                + 0.0722 * f32::from(pixels[i + 2]))
                / 255.0;
            let sx = x * dw / width;
            let k = sy * dw + sx;
            if lum > small[k] {
                small[k] = lum;
            }
        }
    }
    let radius = (frac * dw as f32).round().clamp(1.0, 26.0) as i32;
    box_blur(&mut small, dw, dh, radius);
    box_blur(&mut small, dw, dh, radius);

    for y in 0..height {
        let fy = (y as f32 + 0.5) * dh as f32 / height as f32 - 0.5;
        for x in 0..width {
            let fx = (x as f32 + 0.5) * dw as f32 / width as f32 - 0.5;
            let b = sample_blur(&small, dw, dh, fx, fy);
            if b < 0.02 {
                continue;
            }
            let i = (y * width + x) * 4;
            if pixels[i + 3] == 0 {
                let dither = f32::from(BAYER[(y & 7) * 8 + (x & 7)]) / 64.0 - 0.5;
                let mask = if glare == Glare::Wash {
                    let u = ((x as f32 + 0.5) / width as f32 * 2.0 - 1.0)
                        .hypot((y as f32 + 0.5) / height as f32 * 2.0 - 1.0);
                    1.0 - smoothstep_f(0.90, 1.0, u)
                } else {
                    1.0
                };
                let alpha = (b * outside * mask * 255.0 + dither)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                if alpha == 0 {
                    continue;
                }
                pixels[i] = 255;
                pixels[i + 1] = 250;
                pixels[i + 2] = 236;
                pixels[i + 3] = alpha;
            } else if onto > 0.0 {
                let lum = 0.2126 * f32::from(pixels[i])
                    + 0.7152 * f32::from(pixels[i + 1])
                    + 0.0722 * f32::from(pixels[i + 2]);
                if lum < 12.0 {
                    continue;
                }
                let add = (b * onto).clamp(0.0, 1.0);
                for c in 0..3 {
                    let s = f32::from(pixels[i + c]) / 255.0;
                    let out = s + (1.0 - s) * add;
                    pixels[i + c] = (out * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

fn box_blur(buf: &mut [f32], w: usize, h: usize, radius: i32) {
    blur_axis(buf, w, h, radius, true);
    blur_axis(buf, w, h, radius, false);
}

fn blur_axis(buf: &mut [f32], w: usize, h: usize, radius: i32, horizontal: bool) {
    let n = if horizontal { w } else { h };
    let lines = if horizontal { h } else { w };
    let mut prefix = vec![0.0_f32; n + 1];
    let mut tmp = vec![0.0_f32; n];
    for line in 0..lines {
        prefix[0] = 0.0;
        for i in 0..n {
            let (x, y) = if horizontal { (i, line) } else { (line, i) };
            prefix[i + 1] = prefix[i] + buf[y * w + x];
        }
        for i in 0..n {
            let a = (i as i32 - radius).max(0) as usize;
            let b = (i as i32 + radius + 1).min(n as i32) as usize;
            tmp[i] = (prefix[b] - prefix[a]) / (b - a) as f32;
        }
        for i in 0..n {
            let (x, y) = if horizontal { (i, line) } else { (line, i) };
            buf[y * w + x] = tmp[i];
        }
    }
}

fn sample_blur(buf: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let at = |xx: usize, yy: usize| buf[yy * w + xx];
    let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
    let bottom = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
    top * (1.0 - ty) + bottom * ty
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

fn smoothstep_f(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Trame 8×8, 0…63, pour casser les paliers quand la texture est étirée.
const BAYER: [u8; 64] = [
    0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60,
    28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15,
    47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(color: egui::Color32) -> f64 {
        0.2126 * f64::from(color.r())
            + 0.7152 * f64::from(color.g())
            + 0.0722 * f64::from(color.b())
    }

    fn luma_rgb(color: [u8; 3]) -> f64 {
        luma(egui::Color32::from_rgb(color[0], color[1], color[2]))
    }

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
        let venus_gain = disk_gain(surface_brightness(venus, 25.0, 0.85));
        let neptune_gain = disk_gain(surface_brightness(neptune, 2.3, 1.0));
        assert!(
            venus_gain > neptune_gain * 8.0,
            "gains {venus_gain} et {neptune_gain}"
        );
    }

    #[test]
    fn uranus_stays_brighter_than_neptune() {
        let uranus = visual_magnitude(Body::Uranus, 19.2, 18.2, 0.0, 0.0);
        let neptune = visual_magnitude(Body::Neptune, 30.0, 29.0, 0.0, 0.0);
        let uranus_gain = disk_gain(surface_brightness(uranus, 3.7, 1.0));
        let neptune_gain = disk_gain(surface_brightness(neptune, 2.3, 1.0));
        assert!(uranus < neptune);
        assert!(uranus_gain > neptune_gain);
    }

    #[test]
    fn full_moon_gain_exceeds_a_dim_planet() {
        let moon = visual_magnitude(Body::Moon, 1.0, MEAN_MOON_AU, 0.0, 0.0);
        assert!(moon < -12.0, "{moon}");
        let moon_gain = disk_gain(surface_brightness(moon, 1_800.0, 1.0));
        let neptune = disk_gain(surface_brightness(7.8, 2.3, 1.0));
        assert!(moon_gain > neptune * 4.0, "{moon_gain} {neptune}");
    }

    #[test]
    fn jupiter_stays_bright_and_keeps_band_contrast() {
        let jupiter = disk_gain(5.4);
        let zone = tone_channel(220, jupiter);
        let band = tone_channel(130, jupiter);
        assert!(zone > 215, "zone {zone} gain {jupiter}");
        assert!(band > 155, "bande {band}");
        assert!(zone - band > 28, "contraste {zone} contre {band}");
        let neptune = disk_gain(9.4);
        let neptune_px = grade_color([70, 110, 230], neptune, Cast::Blue);
        let neptune_l = luma(egui::Color32::from_rgb(
            neptune_px[0],
            neptune_px[1],
            neptune_px[2],
        ));
        assert!(zone as f64 > neptune_l + 80.0, "{zone} vs {neptune_l}");
    }

    #[test]
    fn moon_keeps_maria_darker_than_the_highlands() {
        let moon = disk_gain(3.3);
        let high = tone_channel(220, moon);
        let mare = tone_channel(110, moon);
        assert!(high > 220, "hautes terres {high}");
        assert!((160..215).contains(&mare), "mer {mare}");
        assert!(high - mare > 30, "{high} contre {mare}");
    }

    #[test]
    fn mars_stays_pink_with_darker_patches() {
        let mars = disk_gain(4.6);
        let bright = grade_color([188, 72, 38], mars, Cast::Pink);
        let dark = grade_color([85, 34, 18], mars, Cast::Pink);
        assert!(bright[0] > bright[1] + 25, "rose {bright:?}");
        assert!(bright[1] > bright[2], "rose {bright:?}");
        assert!(bright[0] > 220, "rose {bright:?}");
        assert!(
            luma_rgb(bright) > luma_rgb(dark) + 30.0,
            "{bright:?} {dark:?}"
        );
    }

    #[test]
    fn uranus_is_green_and_neptune_is_a_dimmer_blue() {
        let uranus = grade_color([170, 220, 214], disk_gain(8.1), Cast::Green);
        let neptune = grade_color([70, 110, 230], disk_gain(9.4), Cast::Blue);
        assert!(uranus[1] > uranus[0] + 20, "vert {uranus:?}");
        assert!(uranus[1] > uranus[2], "vert {uranus:?}");
        assert!(neptune[2] > neptune[1] + 40, "bleu {neptune:?}");
        assert!(neptune[2] > 160, "bleu {neptune:?}");
        let uranus_l = luma_rgb(uranus);
        let neptune_l = luma_rgb(neptune);
        assert!(
            (90.0..170.0).contains(&neptune_l),
            "Neptune {neptune_l} {neptune:?}"
        );
        assert!(
            uranus_l > neptune_l + 30.0,
            "Uranus {uranus_l} Neptune {neptune_l}"
        );
    }

    #[test]
    fn wash_feathers_the_lit_limb_and_leaves_the_night_dark() {
        let side = 48u32;
        let mut image = RgbaImage::new(side, side);
        let center = f64::from(side) / 2.0;
        let radius = 14.0;
        for y in 0..side {
            for x in 0..side {
                let dx = f64::from(x) - center;
                let dy = f64::from(y) - center;
                if dx * dx + dy * dy <= radius * radius {
                    let rgb = if dx > 1.0 { [230, 220, 200] } else { [0, 0, 0] };
                    image.put_pixel(x, y, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
                }
            }
        }
        let out = present_disk(&image, false, Some(80.0), Cast::Neutral, Glare::Wash);
        let at = |x: i32, y: i32| out.pixels[(y as usize) * side as usize + x as usize];
        let outside = at(40, 24);
        assert!(outside.a() > 15, "frange alpha {}", outside.a());
        let night = at(14, 24);
        assert!(luma(night) < 50.0, "nuit {}", luma(night));
    }

    #[test]
    fn wash_bloom_clears_the_canvas_and_stays_round() {
        let side = 122u32;
        let mut image = RgbaImage::new(side, side);
        let center = f64::from(side) / 2.0;
        let radius = center / 1.22;
        for y in 0..side {
            for x in 0..side {
                let dx = f64::from(x) - center;
                let dy = f64::from(y) - center;
                if dx * dx + dy * dy <= radius * radius {
                    image.put_pixel(x, y, image::Rgba([230, 220, 200, 255]));
                }
            }
        }
        let out = present_disk(&image, false, Some(40.0), Cast::Neutral, Glare::Wash);
        let at = |x: i32, y: i32| out.pixels[(y as usize) * side as usize + x as usize];
        let mid = side as i32 / 2;
        assert_eq!(at(0, mid).a(), 0, "bord du carré");
        assert_eq!(at(mid, 0).a(), 0, "bord haut");
        assert_eq!(at(0, 0).a(), 0, "coin");
        let axis = at(mid + radius as i32 + 4, mid);
        let step = ((radius + 4.0) / std::f64::consts::SQRT_2) as i32;
        let diag = at(mid + step, mid + step);
        assert!(axis.a() > 15, "frange axe {}", axis.a());
        assert!(diag.a() > 15, "frange diagonale {}", diag.a());
        let gap = (i32::from(axis.a()) - i32::from(diag.a())).abs();
        assert!(gap < 50, "carré {} contre {}", axis.a(), diag.a());
    }

    #[test]
    fn tone_curve_lifts_a_bright_disk_and_keeps_a_dim_one() {
        let bright = tone_channel(220, 12.0);
        let dim = tone_channel(220, 0.22);
        assert!(bright > 165, "{bright}");
        assert!(dim < 130, "{dim}");
        assert!(bright > dim + 80, "{bright} {dim}");
        assert_eq!(tone_channel(0, 80.0), 0);
    }

    fn level_u8(channel: u8) -> u8 {
        (ocular_level(f64::from(channel) / 255.0) * 255.0).round() as u8
    }

    #[test]
    fn ocular_levels_lift_gray_toward_white_and_keep_black() {
        assert_eq!(level_u8(160), 243);
        assert_eq!(ocular_level(0.0), 0.0);
        assert_eq!(level_u8(0), 0);
    }

    #[test]
    fn ocular_levels_wash_mars_red_toward_pink() {
        assert_eq!(level_u8(231), 255, "le rouge colle au blanc");
        let green = level_u8(154);
        let blue = level_u8(132);
        assert!(green > 154, "vert {green}");
        assert!(blue > 132, "bleu {blue}");
        assert_eq!((green, blue), (237, 216));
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
    fn eyepiece_leaves_transparent_pixels_clear() {
        let mut image = egui::ColorImage::filled([3, 1], egui::Color32::TRANSPARENT);
        image.pixels[1] = egui::Color32::from_rgb(160, 160, 160);
        eyepiece(&mut image);
        assert_eq!(image.pixels[0], egui::Color32::TRANSPARENT);
        assert_eq!(image.pixels[2], egui::Color32::TRANSPARENT);
        assert_eq!(image.pixels[1].a(), 255);
    }

    #[test]
    fn eyepiece_does_not_draw_a_dark_limb_ring() {
        let side = 48;
        let mut image = egui::ColorImage::filled([side, side], egui::Color32::TRANSPARENT);
        let mid = side as i32 / 2;
        let radius = 16i32;
        for y in 0..side as i32 {
            for x in 0..side as i32 {
                if (x - mid).pow(2) + (y - mid).pow(2) <= radius * radius {
                    image.pixels[(y as usize) * side + x as usize] =
                        egui::Color32::from_rgb(180, 180, 180);
                }
            }
        }
        eyepiece(&mut image);
        let center = image.pixels[(mid as usize) * side + mid as usize];
        let limb = image.pixels[(mid as usize) * side + (mid + radius - 1) as usize];
        assert!(
            i32::from(limb.r()) + 8 >= i32::from(center.r()),
            "limbe {} centre {}",
            limb.r(),
            center.r()
        );
    }

    fn moon_level_u8(channel: u8) -> u8 {
        (moon_level(f64::from(channel) / 255.0) * 255.0).round() as u8
    }

    #[test]
    fn moon_levels_crush_shadows_and_lift_midtones_to_white() {
        assert_eq!(moon_level(0.0), 0.0);
        assert_eq!(moon_level(MOON_BLACK), 0.0);
        assert_eq!(moon_level(MOON_WHITE), 1.0);
        assert_eq!(moon_level(1.0), 1.0);
        assert_eq!(moon_level_u8(0), 0);
        let mid = moon_level_u8(64);
        assert!(mid > 64, "midtone {mid}");
        assert_eq!(moon_level_u8(115), 255, "45 % colle au blanc");
    }

    #[test]
    fn moon_eyepiece_keeps_disk_opaque_and_adds_glow_in_the_margin() {
        let side = 64;
        let mut image = egui::ColorImage::filled([side, side], egui::Color32::TRANSPARENT);
        let mid = side as i32 / 2;
        let radius = 12i32;
        for y in 0..side as i32 {
            for x in 0..side as i32 {
                if (x - mid).pow(2) + (y - mid).pow(2) <= radius * radius {
                    image.pixels[(y as usize) * side + x as usize] =
                        egui::Color32::from_rgb(140, 140, 136);
                }
            }
        }
        moon_eyepiece(&mut image);
        let pad = glow_pad(side);
        assert_eq!(image.size, [side + 2 * pad, side + 2 * pad]);
        let mid = mid as usize + pad;
        let center = image.pixels[mid * image.size[0] + mid];
        assert_eq!(center.a(), 255);
        assert!(center.r() > 140, "niveaux + screen {}", center.r());
        let fringe = image.pixels[mid * image.size[0] + mid + radius as usize + 6];
        assert!(fringe.a() > 0, "glow hors disque {}", fringe.a());
        let corner = image.pixels[0];
        assert!(
            corner.a() < 8,
            "le glow doit s'éteindre avant le bord {}",
            corner.a()
        );
    }

    #[test]
    fn moon_glow_scales_with_disk_and_caps() {
        assert!((moon_glow_radius(64) - GLOW_RADIUS_MIN).abs() < 1e-3);
        assert!(moon_glow_radius(400) < GLOW_RADIUS_PX);
        assert!((moon_glow_radius(2_000) - GLOW_RADIUS_PX).abs() < 1e-3);
        assert_eq!(glow_pad(2_000), (GLOW_RADIUS_PX * 2.0).ceil() as usize);
        assert!(glow_pad(200) < glow_pad(2_000));
    }

    #[test]
    fn sun_magnitude_matches_earth_and_outer_planets() {
        assert!((sun_magnitude(1.0) - SUN_MAG_EARTH).abs() < 1e-9);
        let neptune = sun_magnitude(30.0);
        assert!((-20.0..-18.5).contains(&neptune), "Neptune {neptune}");
        assert!(sun_magnitude(0.387) < SUN_MAG_EARTH);
    }

    #[test]
    fn sun_glare_scale_separates_mercury_from_neptune() {
        let earth = sun_glare_scale(sun_magnitude(1.0));
        let mercury = sun_glare_scale(sun_magnitude(0.387));
        let saturn = sun_glare_scale(sun_magnitude(9.5));
        let neptune = sun_glare_scale(sun_magnitude(30.0));
        assert!((earth - 1.0).abs() < 0.05, "Terre {earth}");
        assert!(mercury > earth * 1.05, "Mercure {mercury}");
        // Soleil depuis Saturne / Neptune : encore une étoile écrasante (≫ Sirius).
        assert!(saturn >= 0.50, "Saturne trop faible {saturn}");
        assert!(neptune >= 0.42, "Neptune trop faible {neptune}");
        assert!(
            neptune < earth * 0.75,
            "Neptune trop proche de Terre {neptune}"
        );
        assert!(saturn > neptune, "Saturne {saturn} vs Neptune {neptune}");
    }

    #[test]
    fn body_glare_scale_ranks_moon_venus_above_ice_giants() {
        let moon = body_glare_scale(-12.7);
        let venus = body_glare_scale(-4.4);
        let jupiter = body_glare_scale(-2.5);
        let uranus = body_glare_scale(5.7);
        let neptune = body_glare_scale(7.8);
        assert!(moon > venus && venus > jupiter, "{moon} {venus} {jupiter}");
        assert!(
            jupiter > uranus && uranus >= neptune * 0.9,
            "{uranus} {neptune}"
        );
        assert!(venus > 0.7, "Vénus trop faible {venus}");
        assert!(neptune < 0.3, "Neptune trop fort {neptune}");
        assert!(moon > 1.0, "Lune trop faible {moon}");
    }

    #[test]
    fn planet_phase_glare_shrinks_a_crescent() {
        let full = planet_phase_glare(1.0);
        let crescent = planet_phase_glare(0.12);
        assert!((full - 1.0).abs() < 1e-3, "{full}");
        assert!(crescent < full * 0.55, "{crescent}");
        let venus_full = planet_hdr_glare(-4.4, 1.0);
        let venus_cresc = planet_hdr_glare(-4.4, 0.12);
        assert!(venus_full > venus_cresc * 1.5, "{venus_full} {venus_cresc}");
    }

    #[test]
    fn full_disk_keeps_a_visible_halo() {
        let side = 180;
        let mut image = egui::ColorImage::filled([side, side], egui::Color32::TRANSPARENT);
        let mid = side as i32 / 2;
        let radius = 70i32;
        for y in 0..side as i32 {
            for x in 0..side as i32 {
                if (x - mid).pow(2) + (y - mid).pow(2) <= radius * radius {
                    image.pixels[(y as usize) * side + x as usize] =
                        egui::Color32::from_rgb(230, 220, 200);
                }
            }
        }
        apply_disk_glare(&mut image, planet_hdr_glare(-2.5, 0.99), None, None);
        let field = image.size[0];
        let mid = field / 2;
        let near = image.pixels[mid * field + mid + radius as usize + 4];
        let far = image.pixels[mid * field + mid + radius as usize + 28];
        let near_luma = shown_luma(near);
        let far_luma = shown_luma(far);
        assert!(near.a() > 70, "halo trop transparent {}", near.a());
        assert!(near_luma > 80.0, "halo trop sombre {near_luma}");
        assert!(far_luma > 18.0, "halo trop court {far_luma}");
        assert!(near_luma > far_luma + 20.0, "halo plat {near_luma} {far_luma}");
    }

    fn shown_luma(px: egui::Color32) -> f64 {
        let (r, g, b) = unmultiplied_rgb(px);
        let alpha = f64::from(px.a()) / 255.0;
        (0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b)) * alpha * 255.0
    }

    #[test]
    fn crescent_glare_follows_the_lit_side() {
        let side = 72;
        let mut image = egui::ColorImage::filled([side, side], egui::Color32::TRANSPARENT);
        let mid = side as i32 / 2;
        let radius = 20i32;
        for y in 0..side as i32 {
            for x in 0..side as i32 {
                if (x - mid).pow(2) + (y - mid).pow(2) <= radius * radius && x >= mid {
                    image.pixels[(y as usize) * side + x as usize] =
                        egui::Color32::from_rgb(220, 210, 190);
                }
            }
        }
        apply_disk_glare(&mut image, 0.9, None, Some(side));
        let field = image.size[0];
        let mid = field / 2;
        let lit = image.pixels[mid * field + mid + radius as usize + 8];
        let night = image.pixels[mid * field + mid - radius as usize - 8];
        assert!(lit.a() > night.a() + 8, "jour {} nuit {}", lit.a(), night.a());
        assert_eq!(image.pixels[0].a(), 0, "coin");
    }

    #[test]
    fn moon_phase_glare_shrinks_crescent_halo() {
        let full = moon_phase_glare(1.0);
        let quarter = moon_phase_glare(0.5);
        let crescent = moon_phase_glare(0.12);
        assert!((full - 1.0).abs() < 1e-3, "{full}");
        assert!(quarter < full * 0.85, "{quarter}");
        assert!(crescent < quarter * 0.75, "{crescent} {quarter}");
        let full_g = moon_hdr_glare(-12.7, 1.0);
        let cresc_g = moon_hdr_glare(-7.5, 0.12);
        assert!(full_g > cresc_g * 1.6, "plein {full_g} croissant {cresc_g}");
        assert!(full_g <= 0.58, "Lune trop forte {full_g}");
    }

    #[test]
    fn apply_disk_glare_keeps_center_and_adds_margin_glow() {
        let side = 64;
        let mut image = egui::ColorImage::filled([side, side], egui::Color32::TRANSPARENT);
        let mid = side as i32 / 2;
        let radius = 18i32;
        for y in 0..side as i32 {
            for x in 0..side as i32 {
                if (x - mid).pow(2) + (y - mid).pow(2) <= radius * radius {
                    let lit = x >= mid;
                    image.pixels[(y as usize) * side + x as usize] = if lit {
                        egui::Color32::from_rgb(200, 180, 160)
                    } else {
                        egui::Color32::from_rgb(8, 6, 5)
                    };
                }
            }
        }
        let glare = body_glare_scale(-4.4);
        apply_disk_glare(&mut image, glare, None, None);
        let field = image.size[0];
        assert!(field > side);
        let mid = field / 2;
        let dark = image.pixels[mid * field + mid - 10];
        assert_eq!(dark.a(), 255);
        // Face sombre opaque : pas de wash gris HDR.
        assert!(dark.r() < 40, "face sombre grisée {}", dark.r());
        let lit = image.pixels[mid * field + mid + 8];
        assert!(lit.r() > 150, "face claire {}", lit.r());
        let fringe = image.pixels[mid * field + mid + radius as usize + 10];
        assert!(fringe.a() > 4, "glow {}", fringe.a());
        assert_eq!(image.pixels[0].a(), 0, "coin");
        assert_eq!(image.pixels[mid * field].a(), 0, "bord gauche");
        assert_eq!(image.pixels[mid].a(), 0, "bord haut");
        let near_edge = image.pixels[mid * field + field - 3];
        assert_eq!(near_edge.a(), 0, "près bord droit");
    }

    #[test]
    fn apply_disk_glare_lifts_low_alpha_affinity_shell() {
        // Repro Lune : coquille Affinity α faible autour du disque → sans
        // remontée d'alpha, le HDR y est invisible (anneau noir).
        let side = 96;
        let mut image = egui::ColorImage::filled([side, side], egui::Color32::TRANSPARENT);
        let mid = side as i32 / 2;
        let disk_r = 20i32;
        let shell_r = 36i32;
        for y in 0..side as i32 {
            for x in 0..side as i32 {
                let d2 = (x - mid).pow(2) + (y - mid).pow(2);
                let i = (y as usize) * side + x as usize;
                if d2 <= disk_r * disk_r {
                    image.pixels[i] = egui::Color32::from_rgb(210, 190, 170);
                } else if d2 <= shell_r * shell_r {
                    image.pixels[i] = egui::Color32::from_rgba_unmultiplied(40, 36, 30, 18);
                }
            }
        }
        let disk_side = side;
        apply_disk_glare(&mut image, 0.9, Some(40), Some(disk_side));
        let field = image.size[0];
        let mid = field / 2;
        let shell = image.pixels[mid * field + mid + disk_r as usize + 8];
        assert!(
            shell.a() > 18,
            "coquille toujours transparente {}",
            shell.a()
        );
        assert!(
            shell.a() < 230,
            "coquille devenue un second disque {}",
            shell.a()
        );
        assert!(
            shown_luma(shell) > 24.0,
            "coquille trop sombre {}",
            shown_luma(shell)
        );
    }

    #[test]
    fn sun_star_fills_field_and_mercury_outglows_neptune() {
        let core = 64;
        let pad = ((core as f32) * 1.25).ceil() as usize;
        let field = core + 2 * pad;
        let mercury = sun_star(field, core, 0.387);
        let neptune = sun_star(field, core, 30.0);
        assert_eq!(mercury.size, [field, field]);
        let mid = field / 2;
        let m = mercury.pixels[mid * field + mid];
        let n = neptune.pixels[mid * field + mid];
        assert_eq!(m.a(), 255);
        assert_eq!(n.a(), 255);
        assert!(m.r() > 240, "Mercure noyau {}", m.r());
        assert!(n.r() > 200, "Neptune doit rester clair {}", n.r());
        let glow_mass = |img: &egui::ColorImage| -> u32 {
            img.pixels
                .iter()
                .filter(|px| px.a() > 0 && px.a() < 255)
                .map(|px| u32::from(px.a()))
                .sum()
        };
        let mass_m = glow_mass(&mercury);
        let mass_n = glow_mass(&neptune);
        assert!(mass_m > mass_n, "halo Mercure {mass_m} vs Neptune {mass_n}");
        assert!(mass_n > 0, "halo Neptune encore là");
        // Bloom atteint le milieu de la marge (vers le bord du champ).
        let far = mercury.pixels[mid * field + mid + core / 2 + pad / 3];
        assert!(far.a() > 10, "bloom trop court {}", far.a());
        let rim = mercury.pixels[mid * field + mid + core / 2 + 4];
        let diag = {
            let o = ((core / 2 + 4) as f32 * std::f32::consts::FRAC_1_SQRT_2) as usize;
            mercury.pixels[(mid + o) * field + (mid + o)]
        };
        let rim_a = u32::from(rim.a()).max(1);
        let diag_a = u32::from(diag.a()).max(1);
        let ratio = rim_a.max(diag_a) as f32 / rim_a.min(diag_a) as f32;
        assert!(ratio < 2.2, "halo non circulaire {ratio}");
        let corner = mercury.pixels[0];
        assert_eq!(corner.a(), 0, "coin encore opaque {}", corner.a());
        // Milieu des bords du carré : transparence (pas de rectangle visible).
        let mid_left = mercury.pixels[mid * field];
        let mid_top = mercury.pixels[mid];
        assert_eq!(mid_left.a(), 0, "bord gauche {}", mid_left.a());
        assert_eq!(mid_top.a(), 0, "bord haut {}", mid_top.a());
    }

    #[test]
    fn sun_star_has_no_visible_square_rim() {
        let field = 256;
        let core = 24;
        let sun = sun_star(field, core, 1.0);
        let mid = field / 2;
        // Anneau extérieur du canvas (dernier 6 %) entièrement transparent.
        let margin = (field as f32 * 0.06).ceil() as usize;
        for y in 0..field {
            for x in 0..field {
                let on_rim = x < margin || y < margin || x + margin >= field || y + margin >= field;
                if !on_rim {
                    continue;
                }
                let a = sun.pixels[y * field + x].a();
                assert_eq!(a, 0, "rim opaque à ({x},{y}) a={a}");
            }
        }
        // Le flare reste visible plus près du centre.
        let reach = core / 2 + 40;
        let horiz = sun.pixels[mid * field + mid + reach];
        assert!(
            horiz.a() > 8,
            "flare trop court après coupe circulaire {}",
            horiz.a()
        );
    }

    #[test]
    fn sun_star_keeps_readable_disk_when_close_and_large() {
        // Mercure : disque qui remplit ~90 % du champ — le limbe doit rester net.
        let field = 256;
        let core = 230;
        let mercury = sun_star(field, core, 0.387);
        let earth = sun_star(field, (field as f32 * 0.35) as usize, 1.0);
        let jupiter = sun_star(field, (field as f32 * 0.08) as usize, 5.2);
        let mid = field / 2;
        let disk = |img: &egui::ColorImage, ox: usize| img.pixels[mid * field + mid + ox];
        assert_eq!(disk(&mercury, 0).a(), 255, "noyau Mercure");
        assert_eq!(disk(&earth, 0).a(), 255, "noyau Terre");
        // Juste hors du noyau : halo plus faible que le centre (pas une boule blanche).
        let merc_out = disk(&mercury, core / 2 + 2);
        let merc_in = disk(&mercury, core / 4);
        assert!(merc_in.a() == 255, "intérieur disque {}", merc_in.a());
        assert!(u32::from(merc_out.a()) < 200, "limbe noyé {}", merc_out.a());
        assert!(merc_out.a() > 8, "halo encore present {}", merc_out.a());
        // Plus proche → halo un peu plus massif à même fraction (Jupiter petit).
        let glow = |img: &egui::ColorImage| -> u32 {
            img.pixels
                .iter()
                .filter(|px| px.a() > 0 && px.a() < 255)
                .map(|px| u32::from(px.a()))
                .sum()
        };
        assert!(
            glow(&earth) > glow(&jupiter) / 4,
            "Terre devrait garder un halo visible"
        );
    }

    #[test]
    fn sun_star_limb_is_soft_not_staircased() {
        let field = 256;
        let core = 96;
        let sun = sun_star(field, core, 1.0);
        let mid = field / 2;
        // Sur un rayon, l'alpha ne doit pas passer de 255 à ~0 en un seul pixel.
        let mut last = 255u8;
        let mut biggest_drop = 0u8;
        for ox in 0..(core / 2 + 20) {
            let a = sun.pixels[mid * field + mid + ox].a();
            let drop = last.saturating_sub(a);
            biggest_drop = biggest_drop.max(drop);
            last = a;
        }
        assert!(biggest_drop < 90, "limbe trop abrupt (drop {biggest_drop})");
    }

    #[test]
    fn sun_star_horizontal_streak_outruns_vertical_glow() {
        let field = 192;
        let core = 28;
        let sun = sun_star(field, core, 5.2);
        let mid = field / 2;
        // Assez loin du limbe, encore dans le disque de fondu circulaire.
        let reach = core / 2 + 36;
        let horiz = sun.pixels[mid * field + mid + reach];
        let vert = sun.pixels[(mid + reach) * field + mid];
        assert!(horiz.a() > 10, "streak horizontal trop court {}", horiz.a());
        // Flare discret : un peu plus fort sur l'axe H que sur V, sans barre dure.
        assert!(
            u32::from(horiz.a()) > u32::from(vert.a()) + 5,
            "flare H {} vs V {}",
            horiz.a(),
            vert.a()
        );
    }
}
