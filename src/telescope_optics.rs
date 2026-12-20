// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-19        *
// ***************************************************
//! Réglages d'un télescope visuel et grandeurs d'oculaire.

use crate::bodies::Body;

/// Pupille moyenne de l'œil nu, en millimètres.
pub const EYE_PUPIL_MM: f64 = 7.0;
/// Limite de Dawes, en secondes d'arc pour une ouverture de 1 mm.
pub const DAWES_ARCSEC_MM: f64 = 116.0;
/// Magnitude limite à l'œil nu, ciel noir, pupille de 7 mm.
pub const NAKED_EYE_LIMIT: f64 = 6.5;

pub const APERTURES_MM: [u32; 9] = [50, 75, 100, 127, 150, 200, 254, 305, 400];
pub const FOCALS_MM: [u32; 14] = [
    400, 500, 650, 750, 900, 1000, 1200, 1250, 1500, 1800, 2032, 2350, 2800, 3910,
];
pub const EYEPIECES_MM: [u32; 10] = [4, 6, 8, 10, 12, 15, 20, 25, 32, 40];
pub const AFOV_DEG: [u32; 8] = [40, 50, 52, 60, 68, 70, 82, 100];

pub const DEFAULT_APERTURE_MM: u32 = 254;
pub const DEFAULT_FOCAL_MM: u32 = 1250;
pub const DEFAULT_EYEPIECE_MM: u32 = 15;
pub const DEFAULT_AFOV_DEG: u32 = 52;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barlow {
    None,
    X2,
    X3,
    X5,
}

impl Barlow {
    pub const ALL: [Barlow; 4] = [Barlow::None, Barlow::X2, Barlow::X3, Barlow::X5];

    pub fn factor(self) -> f64 {
        match self {
            Barlow::None => 1.0,
            Barlow::X2 => 2.0,
            Barlow::X3 => 3.0,
            Barlow::X5 => 5.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Barlow::None => "Aucun",
            Barlow::X2 => "Barlow 2x",
            Barlow::X3 => "Barlow 3x",
            Barlow::X5 => "Barlow 5x",
        }
    }
}

/// Cibles de l'oculaire : planètes vues de la Terre, et la Lune.
pub const TARGETS: [Body; 8] = [
    Body::Mercury,
    Body::Venus,
    Body::Mars,
    Body::Jupiter,
    Body::Saturn,
    Body::Uranus,
    Body::Neptune,
    Body::Moon,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Optics {
    pub aperture_mm: u32,
    pub focal_mm: u32,
    pub eyepiece_mm: u32,
    pub afov_deg: u32,
    pub barlow: Barlow,
}

impl Default for Optics {
    fn default() -> Self {
        Self {
            aperture_mm: DEFAULT_APERTURE_MM,
            focal_mm: DEFAULT_FOCAL_MM,
            eyepiece_mm: DEFAULT_EYEPIECE_MM,
            afov_deg: DEFAULT_AFOV_DEG,
            barlow: Barlow::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpticsResult {
    pub f_ratio: f64,
    pub dawes_arcsec: f64,
    pub light_gain: f64,
    pub magnification: f64,
    pub true_fov_deg: f64,
    /// Magnitude limite visuelle pour cette ouverture.
    pub limiting_mag: f64,
}

impl Optics {
    pub fn compute(self) -> OpticsResult {
        let aperture = f64::from(self.aperture_mm).max(1.0);
        let focal = f64::from(self.focal_mm).max(1.0);
        let eyepiece = f64::from(self.eyepiece_mm).max(0.1);
        let magnification = focal / eyepiece * self.barlow.factor();
        let afov = f64::from(self.afov_deg);
        let light_gain = (aperture / EYE_PUPIL_MM).powi(2);
        OpticsResult {
            f_ratio: focal / aperture,
            dawes_arcsec: DAWES_ARCSEC_MM / aperture,
            light_gain,
            magnification,
            true_fov_deg: afov / magnification.max(1e-9),
            limiting_mag: limiting_magnitude(aperture),
        }
    }
}

impl OpticsResult {
    pub fn true_fov_arcsec(self) -> f64 {
        self.true_fov_deg * 3600.0
    }

    pub fn true_fov_arcmin(self) -> f64 {
        self.true_fov_deg * 60.0
    }
}

/// Magnitude limite : l'œil nu gagne 5 magnitudes quand la surface collectrice
/// est multipliée par 100. `m = 6,5 + 5 log10(D / 7 mm)`.
pub fn limiting_magnitude(aperture_mm: f64) -> f64 {
    let aperture = aperture_mm.max(1.0);
    NAKED_EYE_LIMIT + 5.0 * (aperture / EYE_PUPIL_MM).log10()
}

/// Rayon et opacité d'une étoile à l'oculaire.
///
/// Le flux reçu suit la magnitude et la lumière captée. L'écart d'éclat entre
/// deux étoiles reste celui de leurs magnitudes ; une plus grande ouverture
/// éclaircit tout le champ. Au-delà de la limite, l'étoile n'est pas dessinée.
pub fn star_style(mag: f32, light_gain: f64, limiting_mag: f64) -> Option<(f32, u8)> {
    let mag = f64::from(mag);
    if mag > limiting_mag {
        return None;
    }
    // Flux relatif à une étoile de magnitude 0 vue à l'œil nu.
    let flux = light_gain.max(1e-6) * 10_f64.powf(-0.4 * mag);
    // Compression douce : 5 magnitudes restent visibles sans saturer tout de suite.
    let compressed = flux.powf(0.25);
    let alpha = (36.0 + 48.0 * compressed).clamp(36.0, 255.0) as u8;
    let radius = (0.45 + 0.22 * compressed.sqrt()).clamp(0.45, 3.4) as f32;
    Some((radius, alpha))
}

/// Points d'écran par seconde d'arc : le champ réel remplit le diamètre du cercle.
pub fn px_per_arcsec(circle_diameter_pts: f64, true_fov_arcsec: f64) -> f64 {
    if true_fov_arcsec <= 1e-9 {
        return 0.0;
    }
    circle_diameter_pts / true_fov_arcsec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_opening_setup() {
        let optics = Optics::default();
        assert_eq!(optics.aperture_mm, 254);
        assert_eq!(optics.focal_mm, 1250);
        assert_eq!(optics.eyepiece_mm, 15);
        assert_eq!(optics.afov_deg, 52);
        assert_eq!(optics.barlow, Barlow::None);
        assert!(APERTURES_MM.contains(&DEFAULT_APERTURE_MM));
        assert!(FOCALS_MM.contains(&DEFAULT_FOCAL_MM));
        assert!(EYEPIECES_MM.contains(&DEFAULT_EYEPIECE_MM));
        assert!(AFOV_DEG.contains(&DEFAULT_AFOV_DEG));
    }

    #[test]
    fn opening_setup_magnifies_about_83x() {
        let result = Optics::default().compute();
        assert!((result.f_ratio - 1250.0 / 254.0).abs() < 1e-9);
        assert!((result.dawes_arcsec - 116.0 / 254.0).abs() < 1e-9);
        assert!((result.light_gain - (254.0_f64 / 7.0).powi(2)).abs() < 1e-9);
        assert!((result.magnification - 1250.0 / 15.0).abs() < 1e-9);
        assert!((result.true_fov_deg - 52.0 / (1250.0 / 15.0)).abs() < 1e-9);
        let expected_limit = 6.5 + 5.0 * (254.0_f64 / 7.0).log10();
        assert!((result.limiting_mag - expected_limit).abs() < 1e-9);
        // Environ 0,62°, assez pour une Lune de 30′.
        assert!(result.true_fov_arcmin() > 37.0 && result.true_fov_arcmin() < 38.0);
    }

    #[test]
    fn barlow_multiplies_magnification_and_shrinks_the_field() {
        let mut optics = Optics::default();
        let plain = optics.compute();
        optics.barlow = Barlow::X2;
        let doubled = optics.compute();
        assert!((doubled.magnification - plain.magnification * 2.0).abs() < 1e-9);
        assert!((doubled.true_fov_deg - plain.true_fov_deg / 2.0).abs() < 1e-9);
        optics.barlow = Barlow::X5;
        let five = optics.compute();
        assert!((five.magnification - plain.magnification * 5.0).abs() < 1e-9);
    }

    #[test]
    fn larger_aperture_sees_fainter_stars() {
        let small = limiting_magnitude(50.0);
        let large = limiting_magnitude(254.0);
        assert!(small > 10.0 && small < 11.5);
        assert!(large > small);
        assert!(star_style(11.2, (50.0_f64 / 7.0).powi(2), small).is_none());
        assert!(star_style(11.2, (254.0_f64 / 7.0).powi(2), large).is_some());
    }

    #[test]
    fn a_satellite_follows_the_same_limit_and_light_as_a_star() {
        // Triton, vers la magnitude 13,5 : hors de portée à 50 mm, visible à 254 mm.
        let small = limiting_magnitude(50.0);
        let large = limiting_magnitude(254.0);
        let gain_small = (50.0_f64 / 7.0).powi(2);
        let gain_large = (254.0_f64 / 7.0).powi(2);
        assert!(star_style(13.5, gain_small, small).is_none());
        assert!(star_style(13.5, gain_large, large).is_some());
        let titan_small = star_style(8.4, gain_small, small).unwrap();
        let titan_large = star_style(8.4, gain_large, large).unwrap();
        assert!(titan_large.1 > titan_small.1);
        assert!(titan_large.0 >= titan_small.0);
    }

    #[test]
    fn brighter_stars_and_larger_apertures_look_brighter() {
        let gain_small = (50.0_f64 / 7.0).powi(2);
        let gain_large = (254.0_f64 / 7.0).powi(2);
        let limit_small = limiting_magnitude(50.0);
        let limit_large = limiting_magnitude(254.0);
        let bright = star_style(2.0, gain_large, limit_large).unwrap();
        let faint = star_style(8.0, gain_large, limit_large).unwrap();
        assert!(bright.1 > faint.1);
        assert!(bright.0 > faint.0);
        let same_small = star_style(4.0, gain_small, limit_small).unwrap();
        let same_large = star_style(4.0, gain_large, limit_large).unwrap();
        assert!(same_large.1 >= same_small.1);
        assert!(same_large.0 >= same_small.0);
    }

    #[test]
    fn true_field_fills_the_circle() {
        let fov = 36.0 * 60.0;
        let scale = px_per_arcsec(480.0, fov);
        assert!((scale * fov - 480.0).abs() < 1e-9);
        // Une Lune de 30′ occupe 30/36 du diamètre.
        let moon_radius = 30.0 * 60.0 * 0.5 * scale;
        assert!((moon_radius * 2.0 - 400.0).abs() < 1e-6);
    }
}
