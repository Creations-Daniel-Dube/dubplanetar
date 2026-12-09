// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-09        *
// ***************************************************
//! Catalogue d'étoiles HYG (mag ≤ 8) embarqué, projection plan tangent est/nord.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::ephemeris::Vec3;

const ARCSEC_PER_RAD: f64 = 206_264.806_247_096_36;
const MAG_LIMIT_DEFAULT: f32 = 8.0;
/// Gain relatif de luminosité des étoiles de champ (1 = formule de base).
const STAR_BRIGHTNESS: f32 = 1.5;

static CATALOG: LazyLock<Vec<Star>> = LazyLock::new(load_embedded);

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Star {
    pub hip: Option<u32>,
    /// Ascension droite J2000 (radians).
    pub ra: f64,
    /// Déclinaison J2000 (radians).
    pub dec: f64,
    pub mag: f32,
    /// Indice de couleur B−V, s'il est connu.
    pub bv: Option<f32>,
}

/// Étoile projetée dans le plan tangent (secondes d'arc).
#[derive(Clone, Copy, Debug)]
pub struct ProjectedStar {
    pub east_arcsec: f64,
    pub north_arcsec: f64,
    pub mag: f32,
    pub bv: Option<f32>,
}

fn load_embedded() -> Vec<Star> {
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/stars_mag8.bin"));
    postcard::from_bytes(bytes).unwrap_or_else(|e| {
        panic!("catalogue d'étoiles invalide: {e}");
    })
}

/// Force le chargement (évite un hic au premier paint SIM).
pub fn preload() {
    let _ = stars().len();
}

pub fn stars() -> &'static [Star] {
    &CATALOG
}

pub fn ra_dec_unit(ra: f64, dec: f64) -> Vec3 {
    Vec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin())
}

fn celestial_axes(los: Vec3) -> (Vec3, Vec3) {
    let los = los.normalized();
    let mut north = Vec3::new(0.0, 0.0, 1.0);
    north = north - los * north.dot(los);
    if north.length() < 1e-8 {
        north = Vec3::new(0.0, 1.0, 0.0);
        north = north - los * north.dot(los);
    }
    let north = north.normalized();
    let east = north.cross(los).normalized();
    (east, north)
}

/// Étoiles dans le disque de demi-champ `half_field_arcsec` autour de `los`.
pub fn stars_in_fov(
    los: Vec3,
    half_field_arcsec: f64,
    mag_limit: f32,
) -> Vec<ProjectedStar> {
    let los = los.normalized();
    let half = half_field_arcsec.max(1.0);
    let cos_lim = (half / ARCSEC_PER_RAD).cos();
    let (east, north) = celestial_axes(los);
    let mut out = Vec::new();
    for star in stars() {
        if star.mag > mag_limit {
            continue;
        }
        let dir = ra_dec_unit(star.ra, star.dec);
        if dir.dot(los) < cos_lim {
            continue;
        }
        let d = dir - los;
        let east_as = d.dot(east) * ARCSEC_PER_RAD;
        let north_as = d.dot(north) * ARCSEC_PER_RAD;
        if east_as.hypot(north_as) > half {
            continue;
        }
        out.push(ProjectedStar {
            east_arcsec: east_as,
            north_arcsec: north_as,
            mag: star.mag,
            bv: star.bv,
        });
    }
    out
}

pub fn stars_in_fov_default(los: Vec3, half_field_arcsec: f64) -> Vec<ProjectedStar> {
    stars_in_fov(los, half_field_arcsec, MAG_LIMIT_DEFAULT)
}

/// Teinte approximative B−V → RVB (blanc si inconnu).
pub fn color_for_bv(bv: Option<f32>) -> egui::Color32 {
    let Some(bv) = bv else {
        return egui::Color32::from_rgb(235, 235, 245);
    };
    // Courbe simple type blackbody amateur.
    let t = bv.clamp(-0.4, 2.0);
    let (r, g, b) = if t < 0.0 {
        let u = (t + 0.4) / 0.4;
        (
            (180.0 + 55.0 * u) as u8,
            (200.0 + 40.0 * u) as u8,
            255u8,
        )
    } else if t < 0.8 {
        let u = t / 0.8;
        (
            (235.0 + 20.0 * u) as u8,
            (235.0 - 40.0 * u) as u8,
            (245.0 - 120.0 * u) as u8,
        )
    } else {
        let u = ((t - 0.8) / 1.2).clamp(0.0, 1.0);
        (
            255u8,
            (195.0 - 80.0 * u) as u8,
            (125.0 - 90.0 * u) as u8,
        )
    };
    egui::Color32::from_rgb(r, g, b)
}

/// Rayon et alpha selon la magnitude (points discrets egui), × `STAR_BRIGHTNESS`.
pub fn style_for_mag(mag: f32) -> (f32, u8) {
    let m = mag.clamp(-1.5, 8.0);
    let bright = ((8.0 - m) / 9.5).clamp(0.0, 1.0);
    let radius = (0.45 + bright * bright * 2.2) * STAR_BRIGHTNESS.sqrt();
    let alpha = ((70.0 + bright * 185.0) * STAR_BRIGHTNESS).clamp(0.0, 255.0) as u8;
    (radius, alpha)
}

/// Dessine les étoiles projetées (derrière les disques).
///
/// `east_sign` / `north_sign` : même convention que la vue hôte
/// (satellites / pair : `sign` pour les deux ; éclipse solaire : +1 / −1).
pub fn paint_stars(
    painter: &egui::Painter,
    center: egui::Pos2,
    east_sign: f32,
    north_sign: f32,
    px_per_arcsec: f64,
    stars: &[ProjectedStar],
) {
    if px_per_arcsec <= 0.0 || stars.is_empty() {
        return;
    }
    let scale = px_per_arcsec as f32;
    for star in stars {
        let (radius, alpha) = style_for_mag(star.mag);
        let mut color = color_for_bv(star.bv);
        color = egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
        let pos = center
            + egui::vec2(
                east_sign * star.east_arcsec as f32 * scale,
                north_sign * star.north_arcsec as f32 * scale,
            );
        painter.circle_filled(pos, radius, color);
    }
}

/// Demi-diagonale du rectangle visible, en secondes d'arc (+ marge de pan).
pub fn half_field_from_rect(
    rect: egui::Rect,
    px_per_arcsec: f64,
    pan_east_arcsec: f64,
    pan_north_arcsec: f64,
) -> f64 {
    if px_per_arcsec <= 1e-9 {
        return 1.0;
    }
    let half_w = f64::from(rect.width()) * 0.5 / px_per_arcsec;
    let half_h = f64::from(rect.height()) * 0.5 / px_per_arcsec;
    half_w.hypot(half_h) + pan_east_arcsec.hypot(pan_north_arcsec) + 30.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_loads_thousands() {
        let n = stars().len();
        assert!(n > 30_000, "trop peu d'étoiles: {n}");
        assert!(n < 60_000, "trop d'étoiles: {n}");
    }

    #[test]
    fn vega_centered_near_origin() {
        // HIP 91262 Véga
        let vega = stars()
            .iter()
            .find(|s| s.hip == Some(91_262))
            .expect("Véga absente");
        let los = ra_dec_unit(vega.ra, vega.dec);
        let hit = stars_in_fov(los, 60.0, 8.0);
        let me = hit
            .iter()
            .find(|p| p.mag == vega.mag)
            .expect("Véga hors FOV");
        assert!(me.east_arcsec.abs() < 0.5, "est {}", me.east_arcsec);
        assert!(me.north_arcsec.abs() < 0.5, "nord {}", me.north_arcsec);
    }

    #[test]
    fn cull_excludes_center_star_from_antipode() {
        let vega = stars()
            .iter()
            .find(|s| s.hip == Some(91_262))
            .expect("Véga absente");
        let los = ra_dec_unit(vega.ra, vega.dec);
        let opposite = Vec3::new(-los.x, -los.y, -los.z);
        // Petit FOV autour de l'antipode : Véga ne doit pas y apparaître.
        let hit = stars_in_fov(opposite, 120.0, 8.0);
        assert!(
            hit.iter().all(|p| (p.mag - vega.mag).abs() > 1e-6 || p.east_arcsec.hypot(p.north_arcsec) > 1.0),
            "Véga projetée dans le FOV antipode"
        );
        let near_vega = stars_in_fov(los, 120.0, 8.0);
        assert!(
            near_vega.iter().any(|p| p.east_arcsec.hypot(p.north_arcsec) < 1.0),
            "aucune étoile au centre du FOV Véga"
        );
    }
}
