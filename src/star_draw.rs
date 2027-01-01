// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-31        *
// ***************************************************
//! Portrait d'étoile façon Stellarium : halo généré, rayon et luminance selon la magnitude et le champ.

use std::sync::LazyLock;

use image::{Rgba, RgbaImage};

use crate::parametres_visuels::{ECHELLE_ABSOLUE_ETOILES, ECHELLE_RELATIVE_ETOILES};
use crate::star_catalog::{self, ProjectedStar};

/// Champ maximal pris en compte pour l'adaptation, comme Stellarium.
pub const MAX_ADAPT_FOV_DEG: f32 = 70.0;
/// Champ minimal pris en compte pour l'adaptation.
pub const MIN_ADAPT_FOV_DEG: f32 = 0.1;
/// Champ de référence à grossissement 1, comme l'enregistrement du ciel.
pub const STAR_NAKED_FOV_DEG: f32 = 55.0;
/// Au-delà, Stellarium compresse le rayon.
pub const MAX_LINEAR_RADIUS: f32 = 8.0;
/// Seuil du grand halo des sources très brillantes.
pub const BIG_HALO_RADIUS: f32 = MAX_LINEAR_RADIUS + 5.0;
const EYE_RESOLUTION: f32 = 0.25;
const HALO_SIZE: u32 = 128;
/// Adaptation d'œil de nuit. À 55°, la limite tombe vers la magnitude 7 :
/// un champ large ou un faible grossissement efface les étoiles faibles.
const NIGHT_WORLD_LUMINANCE: f32 = 4.0;
const DISPLAY_ADAPTATION: f32 = 50.0;
const MAX_DISPLAY_LUMINANCE: f32 = 100.0;
/// Échelle d'entrée Stellarium sans atmosphère.
const NIGHT_INPUT_SCALE: f32 = 2.45;

static HALO: LazyLock<RgbaImage> = LazyLock::new(generate_star_halo);
static BIG_HALO: LazyLock<RgbaImage> = LazyLock::new(generate_big_halo);
static CORE: LazyLock<RgbaImage> = LazyLock::new(generate_star_core);

/// Intensités de `star16x16.png` de Stellarium. Le halo visible occupe presque tout le sprite.
const STAR_HALO_16: [[u8; 16]; 16] = [
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 4, 12, 21, 31, 31, 21, 12, 4, 0, 0, 0, 0],
    [0, 0, 0, 8, 27, 44, 56, 61, 61, 56, 44, 27, 8, 0, 0, 0],
    [0, 0, 8, 35, 59, 78, 97, 108, 108, 97, 78, 59, 35, 8, 0, 0],
    [0, 4, 27, 59, 91, 133, 172, 189, 191, 172, 133, 91, 59, 27, 4, 0],
    [0, 12, 44, 77, 132, 200, 238, 248, 248, 238, 200, 130, 77, 44, 12, 0],
    [0, 21, 55, 97, 172, 238, 253, 255, 255, 253, 238, 172, 97, 55, 21, 0],
    [0, 31, 60, 108, 191, 248, 255, 255, 255, 255, 248, 189, 108, 61, 31, 0],
    [0, 31, 61, 108, 191, 248, 255, 255, 255, 255, 248, 191, 108, 61, 31, 0],
    [0, 21, 55, 97, 172, 238, 253, 255, 255, 253, 238, 172, 97, 55, 21, 0],
    [0, 12, 44, 77, 132, 200, 238, 248, 248, 238, 200, 132, 77, 44, 12, 0],
    [0, 4, 27, 57, 91, 133, 172, 191, 191, 172, 133, 91, 59, 27, 4, 0],
    [0, 0, 8, 35, 59, 78, 97, 108, 108, 97, 78, 59, 35, 8, 0, 0],
    [0, 0, 0, 8, 27, 44, 55, 61, 60, 56, 44, 27, 8, 0, 0, 0],
    [0, 0, 0, 0, 4, 12, 21, 31, 31, 21, 12, 4, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
];

/// Profil radial de `haloLune.png` de Stellarium, du centre au bord.
const BIG_HALO_PROFILE: [u8; 33] = [
    71, 71, 71, 71, 70, 68, 67, 65, 63, 61, 58, 54, 51, 47, 43, 40, 36, 32, 29, 26, 22, 19, 17, 14,
    13, 11, 9, 7, 6, 5, 4, 2, 2,
];

/// Rayon d'écran et luminance d'une source ponctuelle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RcMag {
    pub radius: f32,
    pub luminance: f32,
}

/// Textures egui du halo, chargées une fois.
pub struct StarSprites {
    halo: Option<egui::TextureHandle>,
    big_halo: Option<egui::TextureHandle>,
    core: Option<egui::TextureHandle>,
}

impl StarSprites {
    pub fn new() -> Self {
        Self {
            halo: None,
            big_halo: None,
            core: None,
        }
    }

    pub fn ensure(&mut self, ctx: &egui::Context) {
        if self.halo.is_some() && self.big_halo.is_some() && self.core.is_some() {
            return;
        }
        self.halo = Some(ctx.load_texture(
            "star-halo",
            rgba_to_color_image(halo_rgba()),
            egui::TextureOptions::LINEAR,
        ));
        self.big_halo = Some(ctx.load_texture(
            "star-big-halo",
            rgba_to_color_image(big_halo_rgba()),
            egui::TextureOptions::LINEAR,
        ));
        self.core = Some(ctx.load_texture(
            "star-core",
            rgba_to_color_image(core_rgba()),
            egui::TextureOptions::LINEAR,
        ));
    }

    /// Halo coloré : côté `2 × radius`, teinte × luminance.
    pub fn paint(
        &self,
        painter: &egui::Painter,
        pos: egui::Pos2,
        mag: f32,
        color: egui::Color32,
        fov_deg: f32,
        opacity: f32,
    ) {
        if opacity <= 0.01 {
            return;
        }
        let Some(halo) = self.halo.as_ref() else {
            return;
        };
        let Some(rc) = compute_rc_mag(mag, fov_deg) else {
            return;
        };
        let luminance = (rc.luminance * opacity).clamp(0.0, 1.0);
        if luminance <= 0.01 {
            return;
        }
        if rc.radius > BIG_HALO_RADIUS {
            if let Some(big) = self.big_halo.as_ref() {
                let big_luma =
                    luminance.min(((rc.radius - BIG_HALO_RADIUS) / 30.0).clamp(0.0, 1.0));
                paint_texture(painter, pos, 150.0, color, big_luma, big.id());
            }
        }
        paint_texture(painter, pos, rc.radius, color, luminance, halo.id());
    }

    /// Même diamètre de halo, éclat du centre selon l'ouverture.
    pub fn paint_eyepiece(
        &self,
        painter: &egui::Painter,
        pos: egui::Pos2,
        mag: f32,
        color: egui::Color32,
        fov_deg: f32,
        opacity: f32,
        aperture_mm: f32,
    ) {
        if opacity <= 0.01 {
            return;
        }
        let Some(halo) = self.halo.as_ref() else {
            return;
        };
        let Some(rc) = compute_rc_mag(mag, fov_deg) else {
            return;
        };
        let base = (rc.luminance * opacity).clamp(0.0, 1.0);
        let halo_luma = telescope_halo_luminance(base, aperture_mm);
        if halo_luma <= 0.01 {
            return;
        }
        if rc.radius > BIG_HALO_RADIUS {
            if let Some(big) = self.big_halo.as_ref() {
                let big_luma =
                    halo_luma.min(((rc.radius - BIG_HALO_RADIUS) / 30.0).clamp(0.0, 1.0));
                paint_texture(painter, pos, 150.0, color, big_luma, big.id());
            }
        }
        paint_texture(painter, pos, rc.radius, color, halo_luma, halo.id());
        let Some(core) = self.core.as_ref() else {
            return;
        };
        let core_luma = telescope_core_luminance(base, aperture_mm);
        if core_luma <= 0.01 {
            return;
        }
        paint_texture(
            painter,
            pos,
            telescope_core_radius(rc.radius),
            color,
            core_luma,
            core.id(),
        );
    }
}

/// Champ d'adaptation des étoiles : 55° à grossissement 1, plus étroit ensuite.
pub fn fov_for_magnification(magnification: f32) -> f32 {
    (STAR_NAKED_FOV_DEG / magnification.max(1.0)).clamp(MIN_ADAPT_FOV_DEG, MAX_ADAPT_FOV_DEG)
}

/// Au télescope, le grossissement optique agit moins vite que le zoom d'écran :
/// à 22× les magnitudes faibles restent discrètes, un fort grossissement les révèle.
pub fn telescope_fov_for_stars(optical_magnification: f32) -> f32 {
    fov_for_magnification(optical_magnification.max(1.0).sqrt())
}

/// 0 pour 30 mm, 1 pour 400 mm. L'échelle est logarithmique, comme le gain de lumière.
pub fn aperture_unit(aperture_mm: f32) -> f32 {
    const MIN_MM: f32 = 30.0;
    const MAX_MM: f32 = 400.0;
    let aperture = aperture_mm.clamp(MIN_MM, MAX_MM);
    ((aperture / MIN_MM).ln() / (MAX_MM / MIN_MM).ln()).clamp(0.0, 1.0)
}

/// Éclat d'une source ponctuelle à l'oculaire. 400 mm garde l'aspect de référence.
/// Une ouverture plus petite assombrit le halo et le cœur, sans changer le diamètre.
pub fn telescope_aperture_gain(aperture_mm: f32) -> f32 {
    let aperture = aperture_mm.clamp(30.0, 400.0);
    (aperture / 400.0).powf(0.50).clamp(0.22, 1.0)
}

/// Halo de l'étoile à l'oculaire. 400 mm reste à l'éclat de référence.
pub fn telescope_halo_luminance(base: f32, aperture_mm: f32) -> f32 {
    let scale = 0.82 * telescope_aperture_gain(aperture_mm);
    (base.clamp(0.0, 1.0) * scale).clamp(0.0, 1.0)
}

/// Éclat du cœur à l'oculaire. 50 mm reste discret, 400 mm concentre la lumière au centre.
pub fn telescope_core_luminance(base: f32, aperture_mm: f32) -> f32 {
    let punch = telescope_aperture_gain(aperture_mm);
    (base.clamp(0.0, 1.0) * punch).clamp(0.0, 1.0)
}

/// Le cœur reste plus serré que le halo : l'ouverture n'agrandit pas l'étoile.
pub fn telescope_core_radius(halo_radius: f32) -> f32 {
    (halo_radius * 0.30).max(0.8)
}

/// Champ vertical de l'enregistrement : le FOV donné est horizontal.
pub fn capture_fov_deg(horizontal_fov_deg: f64, width: u32, height: u32) -> f32 {
    if width == 0 {
        return horizontal_fov_deg as f32;
    }
    (horizontal_fov_deg * f64::from(height) / f64::from(width)) as f32
}

/// Magnitude → rayon et luminance, d'après `StelSkyDrawer::computeRCMag`.
///
/// Adaptation de nuit fixe, sans extinction ni pollution lumineuse.
pub fn compute_rc_mag(mag: f32, fov_deg: f32) -> Option<RcMag> {
    let fov = fov_deg.clamp(MIN_ADAPT_FOV_DEG, MAX_ADAPT_FOV_DEG);
    let relative = ECHELLE_RELATIVE_ETOILES.max(0.05);
    let absolute = ECHELLE_ABSOLUE_ETOILES.max(0.05);
    let pow_factor = (60.0 / fov.max(0.7)).powf(0.8);
    let input_scale = NIGHT_INPUT_SCALE * pow_factor;
    let ln_fov = (1.0 / 50.0 * 2_025_000.0 * 60.0 * 60.0
        / (fov * fov)
        / (EYE_RESOLUTION * EYE_RESOLUTION)
        / pow_factor
        / 1.4)
        .ln();
    let ln_lum = -0.92103 * (mag + 12.12331) + ln_fov;
    let p_fact = relative * 1.40 * 0.5;
    let mut radius = adapt_luminance_scaled_ln(ln_lum, p_fact, input_scale);
    let linear = (35.0 * 2.0 * absolute).powf(1.40 * 0.5 * relative);
    radius *= linear;
    if radius < 0.3 {
        return None;
    }
    let luminance;
    if radius < 1.2 {
        luminance = radius * radius * radius / 1.728;
        if luminance < 0.05 {
            return None;
        }
        radius = 1.2;
    } else {
        luminance = 1.0;
        if radius > MAX_LINEAR_RADIUS {
            radius = MAX_LINEAR_RADIUS + (1.0 + radius - MAX_LINEAR_RADIUS).sqrt() - 1.0;
        }
    }
    Some(RcMag { radius, luminance })
}

/// Étoiles projetées, halo coloré B−V.
pub fn paint_projected(
    sprites: &StarSprites,
    painter: &egui::Painter,
    center: egui::Pos2,
    east_sign: f32,
    north_sign: f32,
    px_per_arcsec: f64,
    stars: &[ProjectedStar],
    catalog_limit: f64,
    fov_deg: f32,
) {
    if px_per_arcsec <= 0.0 || stars.is_empty() {
        return;
    }
    let scale = px_per_arcsec as f32;
    let mut order: Vec<usize> = (0..stars.len()).collect();
    order.sort_by(|&a, &b| stars[b].mag.total_cmp(&stars[a].mag));
    for index in order {
        let star = &stars[index];
        if f64::from(star.mag) > catalog_limit {
            continue;
        }
        let pos = center
            + egui::vec2(
                east_sign * star.east_arcsec as f32 * scale,
                north_sign * star.north_arcsec as f32 * scale,
            );
        sprites.paint(
            painter,
            pos,
            star.mag,
            star_catalog::color_for_bv(star.bv),
            fov_deg,
            1.0,
        );
    }
}

/// Luminance d'une comète encore dessinée en vignette dans la fenêtre satellites.
pub fn chart_luminance(mag: f32) -> f32 {
    let t = ((mag + 2.5) / 14.5).clamp(0.0, 1.0);
    (1.0 - 0.78 * t).clamp(0.22, 1.0)
}

/// Planète ou satellite encore trop petit pour un disque : même halo qu'une étoile.
pub fn paint_point(
    sprites: &StarSprites,
    painter: &egui::Painter,
    pos: egui::Pos2,
    mag: f32,
    color: egui::Color32,
    mag_limit: f64,
    fov_deg: f32,
    opacity: f32,
) {
    if f64::from(mag) > mag_limit {
        return;
    }
    sprites.paint(painter, pos, mag, color, fov_deg, opacity);
}

/// Étoile ou source non résolue à l'oculaire : même taille, cœur selon l'ouverture.
pub fn paint_point_eyepiece(
    sprites: &StarSprites,
    painter: &egui::Painter,
    pos: egui::Pos2,
    mag: f32,
    color: egui::Color32,
    mag_limit: f64,
    fov_deg: f32,
    opacity: f32,
    aperture_mm: f32,
) {
    if f64::from(mag) > mag_limit {
        return;
    }
    sprites.paint_eyepiece(
        painter,
        pos,
        mag,
        color,
        fov_deg,
        opacity,
        aperture_mm,
    );
}

/// Limite du catalogue d'étoiles : 8, ou 12 si les étoiles faibles sont affichées.
pub fn catalog_limit(faint: bool) -> f64 {
    if faint { 12.0 } else { 8.0 }
}

/// Rayon d'affichage, ou 0 si la source n'est pas tracée.
pub fn display_radius(mag: f32, fov_deg: f32) -> f32 {
    compute_rc_mag(mag, fov_deg)
        .map(|rc| rc.radius)
        .unwrap_or(0.0)
}

pub(crate) fn halo_rgba() -> &'static RgbaImage {
    &HALO
}

pub(crate) fn big_halo_rgba() -> &'static RgbaImage {
    &BIG_HALO
}

pub(crate) fn core_rgba() -> &'static RgbaImage {
    &CORE
}

/// Pose le halo sur une image CPU. `opacity` multiplie la luminance.
pub(crate) fn blit_star(
    image: &mut RgbaImage,
    x: f32,
    y: f32,
    mag: f32,
    color: egui::Color32,
    fov_deg: f32,
    opacity: f32,
) {
    if opacity <= 0.01 {
        return;
    }
    let Some(rc) = compute_rc_mag(mag, fov_deg) else {
        return;
    };
    let luminance = (rc.luminance * opacity).clamp(0.0, 1.0);
    if luminance <= 0.01 {
        return;
    }
    if rc.radius > BIG_HALO_RADIUS {
        let big_luma = luminance.min(((rc.radius - BIG_HALO_RADIUS) / 30.0).clamp(0.0, 1.0));
        blit_halo(image, x, y, 150.0, color, big_luma, big_halo_rgba());
    }
    blit_halo(image, x, y, rc.radius, color, luminance, halo_rgba());
}

/// Halo d'oculaire, puis cœur selon l'ouverture.
#[cfg(test)]
pub(crate) fn blit_star_eyepiece(
    image: &mut RgbaImage,
    x: f32,
    y: f32,
    mag: f32,
    color: egui::Color32,
    fov_deg: f32,
    opacity: f32,
    aperture_mm: f32,
) {
    if opacity <= 0.01 {
        return;
    }
    let Some(rc) = compute_rc_mag(mag, fov_deg) else {
        return;
    };
    let base = (rc.luminance * opacity).clamp(0.0, 1.0);
    let halo_luma = telescope_halo_luminance(base, aperture_mm);
    if halo_luma <= 0.01 {
        return;
    }
    if rc.radius > BIG_HALO_RADIUS {
        let big_luma = halo_luma.min(((rc.radius - BIG_HALO_RADIUS) / 30.0).clamp(0.0, 1.0));
        blit_halo(image, x, y, 150.0, color, big_luma, big_halo_rgba());
    }
    blit_halo(image, x, y, rc.radius, color, halo_luma, halo_rgba());
    let core_luma = telescope_core_luminance(base, aperture_mm);
    if core_luma <= 0.01 {
        return;
    }
    blit_halo(
        image,
        x,
        y,
        telescope_core_radius(rc.radius),
        color,
        core_luma,
        core_rgba(),
    );
}

fn paint_texture(
    painter: &egui::Painter,
    pos: egui::Pos2,
    radius: f32,
    color: egui::Color32,
    luminance: f32,
    texture: egui::TextureId,
) {
    let alpha = (luminance * 255.0).round().clamp(0.0, 255.0) as u8;
    if alpha == 0 {
        return;
    }
    let tint = egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
    let side = (radius * 2.0).max(1.0);
    let rect = egui::Rect::from_center_size(pos, egui::vec2(side, side));
    painter.image(
        texture,
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        tint,
    );
}

fn adapt_luminance_scaled_ln(ln_world: f32, p_fact: f32, input_scale: f32) -> f32 {
    let lwa = NIGHT_WORLD_LUMINANCE;
    let lda = DISPLAY_ADAPTATION;
    let log10_lwa = lwa.log10();
    let log10_lda = lda.log10();
    let alpha_wa = 0.4 * log10_lwa + 1.619;
    let beta_wa = -0.4 * log10_lwa * log10_lwa + 0.218 * log10_lwa + 6.1642;
    let alpha_da = 0.4 * log10_lda + 1.619;
    let beta_da = -0.4 * log10_lda * log10_lda + 0.218 * log10_lda + 6.1642;
    let alpha_ratio = alpha_wa / alpha_da;
    let term2 = 10f32.powf((beta_wa - beta_da) / alpha_da) / (std::f32::consts::PI * 0.0001);
    let ln_term2 = term2.ln();
    let ln_one_over_max = (1.0 / MAX_DISPLAY_LUMINANCE).ln();
    let ln_pix = (std::f32::consts::PI * 1e-4).ln();
    ((input_scale.ln() + ln_world + ln_pix) * alpha_ratio + ln_term2 + ln_one_over_max)
        .mul_add(p_fact, 0.0)
        .exp()
}

fn generate_star_halo() -> RgbaImage {
    let size = HALO_SIZE;
    let mut image = RgbaImage::new(size, size);
    let src_max = 15.0;
    let dst_max = (size - 1) as f32;
    for y in 0..size {
        for x in 0..size {
            let sx = x as f32 / dst_max * src_max;
            let sy = y as f32 / dst_max * src_max;
            let alpha = bilinear_star_halo(sx, sy);
            image.put_pixel(x, y, Rgba([255, 255, 255, alpha]));
        }
    }
    image
}

fn bilinear_star_halo(x: f32, y: f32) -> u8 {
    let x0 = x.floor().clamp(0.0, 15.0) as usize;
    let y0 = y.floor().clamp(0.0, 15.0) as usize;
    let x1 = (x0 + 1).min(15);
    let y1 = (y0 + 1).min(15);
    let tx = (x - x0 as f32).clamp(0.0, 1.0);
    let ty = (y - y0 as f32).clamp(0.0, 1.0);
    let a00 = f32::from(STAR_HALO_16[y0][x0]);
    let a10 = f32::from(STAR_HALO_16[y0][x1]);
    let a01 = f32::from(STAR_HALO_16[y1][x0]);
    let a11 = f32::from(STAR_HALO_16[y1][x1]);
    let a0 = a00 + (a10 - a00) * tx;
    let a1 = a01 + (a11 - a01) * tx;
    (a0 + (a1 - a0) * ty).round().clamp(0.0, 255.0) as u8
}

fn generate_star_core() -> RgbaImage {
    let size = HALO_SIZE;
    let mut image = RgbaImage::new(size, size);
    let mid = (size as f32 - 1.0) * 0.5;
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 - mid) / mid;
            let dy = (y as f32 - mid) / mid;
            let r2 = dx * dx + dy * dy;
            let alpha = if r2 >= 1.0 {
                0
            } else {
                (255.0 * (-r2 / 0.085).exp()).round().clamp(0.0, 255.0) as u8
            };
            image.put_pixel(x, y, Rgba([255, 255, 255, alpha]));
        }
    }
    image
}

fn generate_big_halo() -> RgbaImage {
    let size = HALO_SIZE;
    let mut image = RgbaImage::new(size, size);
    let mid = (size as f32 - 1.0) * 0.5;
    let last = (BIG_HALO_PROFILE.len() - 1) as f32;
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 - mid) / mid;
            let dy = (y as f32 - mid) / mid;
            let r = (dx * dx + dy * dy).sqrt();
            let alpha = if r >= 1.0 {
                0
            } else {
                let pos = r * last;
                let i0 = pos.floor() as usize;
                let i1 = (i0 + 1).min(BIG_HALO_PROFILE.len() - 1);
                let t = pos - i0 as f32;
                let a0 = f32::from(BIG_HALO_PROFILE[i0]);
                let a1 = f32::from(BIG_HALO_PROFILE[i1]);
                (a0 + (a1 - a0) * t).round().clamp(0.0, 255.0) as u8
            };
            image.put_pixel(x, y, Rgba([255, 255, 255, alpha]));
        }
    }
    image
}

fn rgba_to_color_image(image: &RgbaImage) -> egui::ColorImage {
    let size = [image.width() as usize, image.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

fn blit_halo(
    image: &mut RgbaImage,
    cx: f32,
    cy: f32,
    radius: f32,
    color: egui::Color32,
    luminance: f32,
    halo: &RgbaImage,
) {
    let radius = radius.max(0.6);
    let x0 = (cx - radius - 1.0).floor() as i32;
    let y0 = (cy - radius - 1.0).floor() as i32;
    let x1 = (cx + radius + 1.0).ceil() as i32;
    let y1 = (cy + radius + 1.0).ceil() as i32;
    let w = image.width() as i32;
    let h = image.height() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            let u = ((x as f32 + 0.5 - (cx - radius)) / (radius * 2.0)).clamp(0.0, 0.999);
            let v = ((y as f32 + 0.5 - (cy - radius)) / (radius * 2.0)).clamp(0.0, 0.999);
            let sample = sample_halo(halo, u, v);
            let a = (f32::from(sample) / 255.0) * luminance;
            if a < 0.004 {
                continue;
            }
            add_pixel(
                image,
                x as u32,
                y as u32,
                color.r(),
                color.g(),
                color.b(),
                a,
            );
        }
    }
}

fn sample_halo(halo: &RgbaImage, u: f32, v: f32) -> u8 {
    let w = halo.width().max(1) as f32;
    let h = halo.height().max(1) as f32;
    let x = (u * (w - 1.0)).clamp(0.0, w - 1.0);
    let y = (v * (h - 1.0)).clamp(0.0, h - 1.0);
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(halo.width() - 1);
    let y1 = (y0 + 1).min(halo.height() - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let a00 = f32::from(halo.get_pixel(x0, y0).0[3]);
    let a10 = f32::from(halo.get_pixel(x1, y0).0[3]);
    let a01 = f32::from(halo.get_pixel(x0, y1).0[3]);
    let a11 = f32::from(halo.get_pixel(x1, y1).0[3]);
    let a0 = a00 + (a10 - a00) * tx;
    let a1 = a01 + (a11 - a01) * tx;
    (a0 + (a1 - a0) * ty).round().clamp(0.0, 255.0) as u8
}

fn add_pixel(image: &mut RgbaImage, x: u32, y: u32, r: u8, g: u8, b: u8, alpha: f32) {
    let dst = image.get_pixel_mut(x, y);
    let add = |channel: u8, src: u8| {
        (f32::from(channel) + f32::from(src) * alpha)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    dst.0[0] = add(dst.0[0], r);
    dst.0[1] = add(dst.0[1], g);
    dst.0[2] = add(dst.0[2], b);
    dst.0[3] = 255;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brighter_stars_have_a_larger_radius() {
        let bright = compute_rc_mag(0.0, 55.0).expect("mag 0");
        let mid = compute_rc_mag(4.0, 55.0).expect("mag 4");
        let faint = compute_rc_mag(6.0, 55.0).expect("mag 6");
        assert!(bright.radius > mid.radius);
        assert!(mid.radius >= faint.radius);
        assert!(bright.luminance >= mid.luminance);
        assert!(mid.luminance > faint.luminance);
    }

    #[test]
    fn narrower_fov_enlarges_stars() {
        let wide = compute_rc_mag(2.0, 55.0).expect("champ large");
        let narrow = compute_rc_mag(2.0, 8.0).expect("champ étroit");
        assert!(
            narrow.radius > wide.radius,
            "FOV 8° {} FOV 55° {}",
            narrow.radius,
            wide.radius
        );
    }

    #[test]
    fn too_faint_stars_are_not_drawn() {
        assert!(compute_rc_mag(30.0, 55.0).is_none());
    }

    #[test]
    fn catalog_limit_twelve_can_still_draw_when_fov_allows() {
        assert!(compute_rc_mag(8.0, 55.0).is_none());
        assert!(compute_rc_mag(11.0, 55.0).is_none());
        assert!(compute_rc_mag(12.0, fov_for_magnification(80.0)).is_some());
        assert!(compute_rc_mag(11.4, telescope_fov_for_stars(22.0)).is_none());
        assert!(compute_rc_mag(11.4, telescope_fov_for_stars(150.0)).is_some());
    }

    #[test]
    fn wide_field_hides_faint_stars_and_zoom_reveals_them() {
        let naked = fov_for_magnification(1.0);
        let moon_zoom = fov_for_magnification(8.0);
        assert!(compute_rc_mag(11.3, naked).is_none());
        assert!(compute_rc_mag(8.0, moon_zoom).is_some());
        let moon_faint = compute_rc_mag(11.9, moon_zoom).expect("mag 11,9 au zoom Lune");
        assert!(moon_faint.luminance < 0.2);
        let wide = compute_rc_mag(4.0, naked).expect("mag 4");
        let faint = compute_rc_mag(6.0, naked).expect("mag 6");
        assert!(wide.radius > faint.radius);
        assert!(faint.luminance < 1.0);
    }

    #[test]
    fn generated_halo_is_centered_and_fades_out() {
        let halo = halo_rgba();
        let mid = halo.width() / 2;
        let center = halo.get_pixel(mid, mid).0[3];
        let half = halo.get_pixel(mid + halo.width() / 4, mid).0[3];
        let edge = halo.get_pixel(0, 0).0[3];
        assert!(center > 200, "centre {center}");
        assert!(half > 150, "halo trop serré à mi-rayon {half}");
        assert_eq!(edge, 0);
    }

    #[test]
    fn magnitude_changes_the_visible_star_size() {
        let fov = telescope_fov_for_stars(150.0);
        let bright = lit_span(3.6, fov);
        let faint = lit_span(11.4, fov);
        assert!(
            bright > faint + 4,
            "mag 3,6 largeur {bright}, mag 11,4 largeur {faint}"
        );
    }

    fn lit_span(mag: f32, fov_deg: f32) -> u32 {
        let mut image = RgbaImage::new(64, 64);
        for pixel in image.pixels_mut() {
            *pixel = Rgba([0, 0, 0, 255]);
        }
        blit_star(
            &mut image,
            32.0,
            32.0,
            mag,
            egui::Color32::WHITE,
            fov_deg,
            1.0,
        );
        let mut left = 32u32;
        let mut right = 32u32;
        while left > 0 && image.get_pixel(left - 1, 32).0[0] > 40 {
            left -= 1;
        }
        while right + 1 < 64 && image.get_pixel(right + 1, 32).0[0] > 40 {
            right += 1;
        }
        right - left + 1
    }

    #[test]
    fn larger_aperture_brightens_the_star_center() {
        assert!(telescope_core_luminance(1.0, 400.0) > telescope_core_luminance(1.0, 50.0) + 0.4);
        let fov = telescope_fov_for_stars(32.0);
        let small = eyepiece_center(3.6, fov, 50.0);
        let large = eyepiece_center(3.6, fov, 400.0);
        assert!(
            large > small + 20,
            "centre 50 mm {small}, centre 400 mm {large}"
        );
        let radius = display_radius(3.6, fov);
        assert!(radius > 1.0, "rayon d'étoile {radius}");
        assert!((aperture_unit(30.0) - 0.0).abs() < 1e-5);
        assert!((aperture_unit(400.0) - 1.0).abs() < 1e-5);
        let small_sum = eyepiece_sum(3.6, fov, 50.0);
        let large_sum = eyepiece_sum(3.6, fov, 400.0);
        assert!(
            large_sum > small_sum + small_sum / 2,
            "somme 50 mm {small_sum}, somme 400 mm {large_sum}"
        );
        assert!(telescope_halo_luminance(1.0, 50.0) < telescope_halo_luminance(1.0, 400.0) * 0.55);
        assert!((telescope_halo_luminance(1.0, 400.0) - 0.82).abs() < 1e-5);
    }

    fn eyepiece_sum(mag: f32, fov_deg: f32, aperture_mm: f32) -> u32 {
        let mut image = RgbaImage::new(64, 64);
        for pixel in image.pixels_mut() {
            *pixel = Rgba([0, 0, 0, 255]);
        }
        blit_star_eyepiece(
            &mut image,
            32.0,
            32.0,
            mag,
            egui::Color32::WHITE,
            fov_deg,
            1.0,
            aperture_mm,
        );
        image.pixels().map(|pixel| u32::from(pixel.0[0])).sum()
    }

    fn eyepiece_center(mag: f32, fov_deg: f32, aperture_mm: f32) -> u8 {
        let mut image = RgbaImage::new(64, 64);
        for pixel in image.pixels_mut() {
            *pixel = Rgba([0, 0, 0, 255]);
        }
        blit_star_eyepiece(
            &mut image,
            32.0,
            32.0,
            mag,
            egui::Color32::WHITE,
            fov_deg,
            1.0,
            aperture_mm,
        );
        image.get_pixel(32, 32).0[0]
    }
}
