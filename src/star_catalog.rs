// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-09        *
// ***************************************************
//! Catalogues d'étoiles embarqués : HYG (mag ≤ 8) et couche faible (8 < mag ≤ 12).

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::ephemeris::Vec3;

const ARCSEC_PER_RAD: f64 = 206_264.806_247_096_36;
const MAG_LIMIT_DEFAULT: f32 = 8.0;
const MAG_LIMIT_FAINT: f32 = 12.0;
/// Gain relatif de luminosité des étoiles de champ (1 = formule de base).
const STAR_BRIGHTNESS: f32 = 1.5;
const FAINT_MAGIC: &[u8; 4] = b"FG12";
const FAINT_VERSION: u32 = 1;
const FAINT_STAR_LEN: usize = 18;
static CATALOG: LazyLock<Vec<Star>> = LazyLock::new(load_embedded);
static FAINT: LazyLock<FaintCatalog> = LazyLock::new(load_faint);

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
    let _ = FAINT.stars.len();
}

struct FaintStar {
    ra: f64,
    dec: f64,
    mag: f32,
}

struct FaintCatalog {
    stars: Vec<FaintStar>,
    /// `(début, nombre)` par case déclinaison × ascension droite.
    cells: Vec<(u32, u32)>,
    n_dec: usize,
    n_ra: usize,
}

fn load_faint() -> FaintCatalog {
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/faint_mag12.bin"));
    parse_faint(bytes).unwrap_or_else(|e| panic!("catalogue d'étoiles faibles invalide: {e}"))
}

fn parse_faint(bytes: &[u8]) -> Result<FaintCatalog, String> {
    if bytes.len() < 16 {
        return Err("en-tête trop court".into());
    }
    if &bytes[0..4] != FAINT_MAGIC {
        return Err("signature FG12 absente".into());
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version != FAINT_VERSION {
        return Err(format!("version {version} inattendue"));
    }
    let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let n_dec = u16::from_le_bytes(bytes[12..14].try_into().unwrap()) as usize;
    let n_ra = u16::from_le_bytes(bytes[14..16].try_into().unwrap()) as usize;
    if n_dec == 0 || n_ra == 0 {
        return Err("index spatial vide".into());
    }
    let index_len = n_dec
        .checked_mul(n_ra)
        .and_then(|n| n.checked_mul(8))
        .ok_or_else(|| "index trop grand".to_string())?;
    let stars_off = 16 + index_len;
    let stars_len = count
        .checked_mul(FAINT_STAR_LEN)
        .ok_or_else(|| "catalogue trop grand".to_string())?;
    if bytes.len() < stars_off + stars_len {
        return Err("fichier tronqué".into());
    }
    let mut cells = Vec::with_capacity(n_dec * n_ra);
    for i in 0..(n_dec * n_ra) {
        let off = 16 + i * 8;
        let start = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
        let n = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
        cells.push((start, n));
    }
    let mut stars = Vec::with_capacity(count);
    for i in 0..count {
        let off = stars_off + i * FAINT_STAR_LEN;
        let ra = f32::from_le_bytes(bytes[off + 6..off + 10].try_into().unwrap()) as f64;
        let dec = f32::from_le_bytes(bytes[off + 10..off + 14].try_into().unwrap()) as f64;
        let mag = f32::from_le_bytes(bytes[off + 14..off + 18].try_into().unwrap());
        stars.push(FaintStar { ra, dec, mag });
    }
    Ok(FaintCatalog {
        stars,
        cells,
        n_dec,
        n_ra,
    })
}

pub fn stars() -> &'static [Star] {
    &CATALOG
}

/// Étoiles du catalogue embarqué jusqu'à `mag_limit` inclus (ex. occultations mag ≤ 4).
pub fn stars_brighter_than(mag_limit: f32) -> impl Iterator<Item = &'static Star> {
    stars().iter().filter(move |s| s.mag <= mag_limit)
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
pub fn stars_in_fov(los: Vec3, half_field_arcsec: f64, mag_limit: f32) -> Vec<ProjectedStar> {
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

/// HYG mag ≤ 8, plus la couche faible 8 < mag ≤ 12 si `faint` est vrai.
pub fn stars_in_fov_view(los: Vec3, half_field_arcsec: f64, faint: bool) -> Vec<ProjectedStar> {
    let mut out = stars_in_fov_default(los, half_field_arcsec);
    if faint {
        append_faint_in_fov(&mut out, los, half_field_arcsec);
    }
    out
}

fn append_faint_in_fov(out: &mut Vec<ProjectedStar>, los: Vec3, half_field_arcsec: f64) {
    let catalog = &*FAINT;
    if catalog.stars.is_empty() {
        return;
    }
    let los = los.normalized();
    let half = half_field_arcsec.max(1.0);
    let cos_lim = (half / ARCSEC_PER_RAD).cos();
    let (east, north) = celestial_axes(los);
    let (ra0, dec0) = dir_to_ra_dec(los);
    let half_rad = half / ARCSEC_PER_RAD;
    let dec_pad = half_rad + 1.0_f64.to_radians();
    let dec_min = (dec0 - dec_pad).clamp(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
    let dec_max = (dec0 + dec_pad).clamp(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
    let d0 = dec_band(dec_min, catalog.n_dec);
    let d1 = dec_band(dec_max, catalog.n_dec);
    let near_pole = dec0.abs() > 1.2 || half_rad > 0.6;
    let ra_half = if near_pole {
        std::f64::consts::PI
    } else {
        (half_rad / dec0.cos().abs().max(0.15)) + 1.0_f64.to_radians()
    };
    for d in d0..=d1 {
        let (r0, r1, wrap) = ra_span(ra0, ra_half, catalog.n_ra);
        if wrap {
            push_faint_cells(out, catalog, d, 0, r1, los, cos_lim, half, east, north);
            push_faint_cells(
                out,
                catalog,
                d,
                r0,
                catalog.n_ra - 1,
                los,
                cos_lim,
                half,
                east,
                north,
            );
        } else {
            push_faint_cells(out, catalog, d, r0, r1, los, cos_lim, half, east, north);
        }
    }
}

fn push_faint_cells(
    out: &mut Vec<ProjectedStar>,
    catalog: &FaintCatalog,
    dec_band: usize,
    ra0: usize,
    ra1: usize,
    los: Vec3,
    cos_lim: f64,
    half: f64,
    east: Vec3,
    north: Vec3,
) {
    if ra0 > ra1 {
        return;
    }
    for r in ra0..=ra1 {
        let (start, count) = catalog.cells[dec_band * catalog.n_ra + r];
        let start = start as usize;
        let end = start + count as usize;
        if end > catalog.stars.len() {
            continue;
        }
        for star in &catalog.stars[start..end] {
            if star.mag <= MAG_LIMIT_DEFAULT || star.mag > MAG_LIMIT_FAINT {
                continue;
            }
            let dir = ra_dec_unit(star.ra, star.dec);
            if dir.dot(los) < cos_lim {
                continue;
            }
            let delta = dir - los;
            let east_as = delta.dot(east) * ARCSEC_PER_RAD;
            let north_as = delta.dot(north) * ARCSEC_PER_RAD;
            if east_as.hypot(north_as) > half {
                continue;
            }
            out.push(ProjectedStar {
                east_arcsec: east_as,
                north_arcsec: north_as,
                mag: star.mag,
                bv: None,
            });
        }
    }
}

fn dir_to_ra_dec(dir: Vec3) -> (f64, f64) {
    let dec = dir.z.clamp(-1.0, 1.0).asin();
    let mut ra = dir.y.atan2(dir.x);
    if ra < 0.0 {
        ra += std::f64::consts::TAU;
    }
    (ra, dec)
}

fn dec_band(dec: f64, n_dec: usize) -> usize {
    let deg = dec.to_degrees() + 90.0;
    let band = deg.floor() as isize;
    band.clamp(0, n_dec as isize - 1) as usize
}

fn ra_span(ra: f64, half: f64, n_ra: usize) -> (usize, usize, bool) {
    if half >= std::f64::consts::PI {
        return (0, n_ra - 1, false);
    }
    let ra_deg = ra.to_degrees().rem_euclid(360.0);
    let half_deg = half.to_degrees();
    let start = (ra_deg - half_deg).rem_euclid(360.0);
    let end = (ra_deg + half_deg).rem_euclid(360.0);
    let r0 = (start.floor() as usize) % n_ra;
    let r1 = (end.floor() as usize) % n_ra;
    (r0, r1, start > end)
}

/// Projection plan tangent (″ est / nord) d'une étoile autour de `los`, ou `None` si derrière.
pub fn project_star(los: Vec3, ra: f64, dec: f64) -> Option<(f64, f64)> {
    let los = los.normalized();
    let dir = ra_dec_unit(ra, dec);
    if dir.dot(los) <= 0.0 {
        return None;
    }
    let (east, north) = celestial_axes(los);
    let d = dir - los;
    Some((d.dot(east) * ARCSEC_PER_RAD, d.dot(north) * ARCSEC_PER_RAD))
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
        ((180.0 + 55.0 * u) as u8, (200.0 + 40.0 * u) as u8, 255u8)
    } else if t < 0.8 {
        let u = t / 0.8;
        (
            (235.0 + 20.0 * u) as u8,
            (235.0 - 40.0 * u) as u8,
            (245.0 - 120.0 * u) as u8,
        )
    } else {
        let u = ((t - 0.8) / 1.2).clamp(0.0, 1.0);
        (255u8, (195.0 - 80.0 * u) as u8, (125.0 - 90.0 * u) as u8)
    };
    egui::Color32::from_rgb(r, g, b)
}

/// Rayon et alpha selon la magnitude (points discrets egui), × `STAR_BRIGHTNESS`.
/// Jusqu'à mag 8 : formule d'origine. Au-delà, la couche faible reste plus discrète.
pub fn style_for_mag(mag: f32) -> (f32, u8) {
    if mag <= MAG_LIMIT_DEFAULT {
        let m = mag.clamp(-1.5, MAG_LIMIT_DEFAULT);
        let bright = ((MAG_LIMIT_DEFAULT - m) / 9.5).clamp(0.0, 1.0);
        let radius = (0.45 + bright * bright * 2.2) * STAR_BRIGHTNESS.sqrt();
        let alpha = ((70.0 + bright * 185.0) * STAR_BRIGHTNESS).clamp(0.0, 255.0) as u8;
        return (radius, alpha);
    }
    let m = mag.clamp(MAG_LIMIT_DEFAULT, MAG_LIMIT_FAINT);
    let t = ((MAG_LIMIT_FAINT - m) / (MAG_LIMIT_FAINT - MAG_LIMIT_DEFAULT)).clamp(0.0, 1.0);
    let radius = (0.32 + t * 0.13) * STAR_BRIGHTNESS.sqrt();
    let alpha = ((45.0 + t * 25.0) * STAR_BRIGHTNESS).clamp(0.0, 255.0) as u8;
    (radius, alpha)
}

/// Dessine les étoiles projetées (derrière les disques).
///
/// `east_sign` / `north_sign` : même convention que la vue hôte
/// (satellites / pair : `sign` pour les deux ; éclipse solaire : +1 / −1).
/// `size_scale` : grossissement des points (1 = style catalogue).
pub fn paint_stars(
    painter: &egui::Painter,
    center: egui::Pos2,
    east_sign: f32,
    north_sign: f32,
    px_per_arcsec: f64,
    stars: &[ProjectedStar],
    size_scale: f32,
) {
    if px_per_arcsec <= 0.0 || stars.is_empty() {
        return;
    }
    let scale = px_per_arcsec as f32;
    let size_scale = size_scale.max(0.25);
    for star in stars {
        let (radius, alpha) = style_for_mag(star.mag);
        let radius = (radius * size_scale).max(0.6);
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
/// Projection perspective depuis l'intérieur de la sphère céleste.
///
/// Retourne `(x/z, y/z)` dans le plan image (tan d'angle), ou `None` derrière la caméra.
/// `right` / `up` / `look` orthonormés, même référentiel que `dir` (équatorial J2000).
pub fn project_sky_dir(dir: Vec3, right: Vec3, up: Vec3, look: Vec3) -> Option<(f64, f64)> {
    let depth = dir.dot(look);
    if depth <= 1e-9 {
        return None;
    }
    Some((dir.dot(right) / depth, dir.dot(up) / depth))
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
    fn faint_catalog_loads_stars() {
        let n = FAINT.stars.len();
        assert!(n > 100_000, "trop peu d'étoiles faibles: {n}");
        assert!(
            FAINT.stars.iter().all(|s| s.mag > 8.0 && s.mag <= 12.0),
            "magnitude faible hors 8 < V ≤ 12"
        );
    }

    #[test]
    fn faint_not_near_hyg() {
        let hyg_index = hyg_match_index();
        for star in &FAINT.stars {
            assert!(
                !near_hyg(&hyg_index, star.ra, star.dec),
                "étoile faible trop proche d'une étoile HYG"
            );
        }
    }

    #[test]
    fn faint_checkbox_adds_layer() {
        preload();
        let vega = stars()
            .iter()
            .find(|s| s.hip == Some(91_262))
            .expect("Véga absente");
        let los = ra_dec_unit(vega.ra, vega.dec);
        let hyg_only = stars_in_fov_view(los, 600.0, false);
        let with_faint = stars_in_fov_view(los, 600.0, true);
        assert!(
            hyg_only.iter().all(|s| s.mag <= 8.0),
            "HYG seul a laissé passer une étoile faible"
        );
        assert!(
            with_faint.len() > hyg_only.len(),
            "la couche faible n'ajoute aucune étoile autour de Véga"
        );
        assert!(with_faint.iter().any(|s| s.mag > 8.0 && s.mag <= 12.0));
    }

    fn hyg_match_index() -> Vec<Vec<(f64, f64)>> {
        let n_dec = FAINT.n_dec;
        let n_ra = FAINT.n_ra;
        let mut cells = vec![Vec::new(); n_dec * n_ra];
        for star in stars() {
            let d = dec_band(star.dec, n_dec);
            let r =
                ((star.ra.to_degrees().rem_euclid(360.0).floor() as usize) % n_ra).min(n_ra - 1);
            cells[d * n_ra + r].push((star.ra, star.dec));
        }
        cells
    }

    fn near_hyg(index: &[Vec<(f64, f64)>], ra: f64, dec: f64) -> bool {
        let n_dec = FAINT.n_dec;
        let n_ra = FAINT.n_ra;
        let d0 = dec_band(dec, n_dec);
        let r0 = (ra.to_degrees().rem_euclid(360.0).floor() as usize) % n_ra;
        let limit = 15.0 / ARCSEC_PER_RAD;
        for dd in -1isize..=1 {
            let d = d0 as isize + dd;
            if d < 0 || d >= n_dec as isize {
                continue;
            }
            for dr in -1isize..=1 {
                let r = (r0 as isize + dr).rem_euclid(n_ra as isize) as usize;
                for &(hra, hdec) in &index[d as usize * n_ra + r] {
                    if angsep(ra, dec, hra, hdec) <= limit {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn angsep(ra1: f64, dec1: f64, ra2: f64, dec2: f64) -> f64 {
        let sd = (0.5 * (dec2 - dec1)).sin();
        let sr = (0.5 * (ra2 - ra1)).sin();
        let a = sd * sd + dec1.cos() * dec2.cos() * sr * sr;
        2.0 * a.max(0.0).sqrt().min(1.0).asin()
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
            hit.iter()
                .all(|p| (p.mag - vega.mag).abs() > 1e-6
                    || p.east_arcsec.hypot(p.north_arcsec) > 1.0),
            "Véga projetée dans le FOV antipode"
        );
        let near_vega = stars_in_fov(los, 120.0, 8.0);
        assert!(
            near_vega
                .iter()
                .any(|p| p.east_arcsec.hypot(p.north_arcsec) < 1.0),
            "aucune étoile au centre du FOV Véga"
        );
    }

    #[test]
    fn sky_sphere_look_dir_at_center_antipode_excluded() {
        // Axes identité : look = +Z. Projection perspective (x/z, y/z).
        let right = Vec3::new(1.0, 0.0, 0.0);
        let up = Vec3::new(0.0, 1.0, 0.0);
        let look = Vec3::new(0.0, 0.0, 1.0);
        let along = project_sky_dir(look, right, up, look).expect("look visible");
        assert!(along.0.abs() < 1e-12 && along.1.abs() < 1e-12, "{along:?}");
        let antipode = Vec3::new(0.0, 0.0, -1.0);
        assert!(project_sky_dir(antipode, right, up, look).is_none());
        let eastish = Vec3::new(0.8, 0.0, 0.6).normalized();
        let east = project_sky_dir(eastish, right, up, look).expect("est");
        assert!((east.0 - 0.8 / 0.6).abs() < 1e-12 && east.1.abs() < 1e-12);
        let northish = Vec3::new(0.0, 0.8, 0.6).normalized();
        let north = project_sky_dir(northish, right, up, look).expect("nord");
        assert!(north.0.abs() < 1e-12 && (north.1 - 0.8 / 0.6).abs() < 1e-12);
    }
}
