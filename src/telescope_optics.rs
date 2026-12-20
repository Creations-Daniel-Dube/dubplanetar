// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-20        *
// ***************************************************
//! Réglages d'un télescope visuel et grandeurs d'oculaire.

use crate::bodies::Body;

/// Pupille moyenne de l'œil nu, en millimètres.
pub const EYE_PUPIL_MM: f64 = 7.0;
/// Limite de Dawes, en secondes d'arc pour une ouverture de 1 mm.
pub const DAWES_ARCSEC_MM: f64 = 116.0;
/// Magnitude limite à l'œil nu, ciel noir, pupille de 7 mm.
pub const NAKED_EYE_LIMIT: f64 = 6.5;
/// Facteur d'affichage retenu pour l'oculaire.
pub const STAR_LIGHT_DEFAULT: f32 = 6.0;
pub const STAR_LIGHT_MIN: f32 = 0.25;
pub const STAR_LIGHT_MAX: f32 = 16.0;
/// Facteur fixe de l'image des planètes, à l'oculaire.
pub const PLANET_LIGHT: f32 = 1.20;
/// En deçà, l'étoile ou le satellite reçoit un halo : il doit se détacher du champ.
/// Les lunes de Jupiter, vers la magnitude 5, restent des points lumineux.
pub const STAR_HALO_MAG: f32 = 6.0;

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
    /// Pupille de sortie : ouverture / grossissement, en millimètres.
    pub exit_pupil_mm: f64,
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
            exit_pupil_mm: aperture / magnification.max(1e-9),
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

/// Rayon et opacité d'une étoile ou d'un satellite à l'oculaire.
///
/// Une source ponctuelle gagne de la lumière avec la surface collectrice.
/// Les lunes de Jupiter, déjà lumineuses dans des jumelles 12×60, restent
/// franches dans un 200 mm ou un 400 mm. L'écart de magnitude reste visible :
/// une étoile brillante est plus large et plus claire qu'une étoile faible.
/// `brightness` décale l'ensemble. Au-delà de la limite, rien n'est dessiné.
pub fn star_style(
    mag: f32,
    light_gain: f64,
    limiting_mag: f64,
    brightness: f32,
) -> Option<(f32, u8)> {
    let mag = f64::from(mag);
    if mag > limiting_mag {
        return None;
    }
    let brightness = f64::from(brightness.clamp(STAR_LIGHT_MIN, STAR_LIGHT_MAX));
    let gain_mag = 2.5 * light_gain.max(1.0).log10();
    let mag_adj = mag - 2.5 * brightness.log10();
    let mag_vis = mag_adj - gain_mag * 0.42;
    let bright_end = -6.0;
    let faint_end = limiting_mag - 2.5 * brightness.log10() - gain_mag * 0.42 + 1.2;
    let u = ((faint_end - mag_vis) / (faint_end - bright_end).max(1.0)).clamp(0.0, 1.0);
    let aperture = EYE_PUPIL_MM * light_gain.max(1.0).sqrt();
    let tone = (aperture / 180.0).powf(0.22).clamp(0.50, 1.0);
    let radius = (0.90 + 5.1 * u.powf(1.18)) * (0.84 + 0.16 * tone);
    let alpha = (138.0 + 117.0 * u.powf(0.88)) * (0.72 + 0.28 * tone);
    Some((radius as f32, alpha.round().clamp(0.0, 255.0) as u8))
}

/// Place la pupille de sortie sur une échelle logarithmique, de 0,008 mm à 7 mm.
fn pupil_unit(exit_pupil_mm: f64) -> f64 {
    let pupil = exit_pupil_mm.clamp(0.008, EYE_PUPIL_MM);
    ((pupil / 0.008).ln() / (EYE_PUPIL_MM / 0.008).ln()).clamp(0.0, 1.0)
}

/// Facteur d'affichage du disque à l'oculaire.
///
/// La magnitude fixe l'éclat de base : la Lune reste plus claire que Vénus, et
/// Jupiter, vers −2, reste bien plus clair que ses satellites, vers +5. La
/// pupille de sortie porte ensuite la luminosité de surface. À même
/// grossissement, 400 mm reste nettement plus clair que 50 mm.
pub fn disk_display_light(magnitude: f64, exit_pupil_mm: f64) -> f32 {
    let flux = 10_f64.powf(-0.4 * magnitude);
    let mag_tone = flux.powf(0.11).clamp(0.34, 2.55);
    let reach = pupil_unit(exit_pupil_mm).powf(1.05);
    (0.20 + 1.18 * mag_tone * reach) as f32
}

/// Gain appliqué à l'image du disque.
///
/// La Lune garde ses mers et son relief : son gain reste dans une plage où la
/// carte ne part pas au blanc. Les satellites résolus des planètes suivent
/// l'éclat calculé, sans le curseur réservé au disque de la planète.
pub fn disk_layer_gain(moon: bool, light: f32) -> f32 {
    if moon {
        (0.46 + 0.28 * light).clamp(0.42, 1.32)
    } else {
        light.clamp(0.18, 1.38)
    }
}

/// Gain de l'image d'une planète à l'oculaire.
///
/// Le plafond précédent laissait le disque presque aussi sage qu'en vue
/// normale. Ici la magnitude et la pupille de sortie montent l'éclat : à même
/// grossissement, un 400 mm est nettement plus clair qu'un 50 mm. Le facteur
/// retenu, ×1,20, s'applique ensuite à tout le disque.
pub fn planet_layer_gain(magnitude: f64, exit_pupil_mm: f64) -> f32 {
    let flux = 10_f64.powf(-0.4 * magnitude);
    let tone = flux.powf(0.10).clamp(0.32, 2.2);
    let surface = pupil_unit(exit_pupil_mm).powf(1.15);
    let gain = (0.58 + 1.42 * tone * surface) * f64::from(PLANET_LIGHT);
    gain.clamp(0.16, 4.6) as f32
}

/// Force du halo de la Lune, de 0 à 1.
///
/// Elle suit la magnitude du moment : un croissant reste presque sans halo,
/// la pleine Lune en a un large. La pupille de sortie module encore l'éclat.
pub fn moon_halo_strength(magnitude: f64, exit_pupil_mm: f64) -> f32 {
    let flux = 10_f64.powf(-0.4 * (magnitude + 12.7)).clamp(0.0, 1.35);
    let glare = flux.powf(0.62);
    let pupil = (exit_pupil_mm / EYE_PUPIL_MM).clamp(0.04, 1.0).powf(0.35);
    (glare * (0.42 + 0.58 * pupil)).clamp(0.0, 1.0) as f32
}

/// Magnitude de Vénus près de son plus grand éclat : haut de l'échelle des planètes.
const VENUS_HALO_MAG: f64 = -4.6;

/// Force du halo d'une planète. Vénus peut dépasser 1 pour rester bien visible.
///
/// Même dessin que la Lune. L'intensité suit la magnitude : Vénus a le halo
/// le plus net, Jupiter et Mars à l'opposition un halo plus court, Saturne
/// un halo plus faible. Uranus et Neptune restent sous le seuil d'affichage.
/// La compression est un peu plus douce que pour la Lune, pour que les
/// planètes moins brillantes conservent un halo visible.
pub fn planet_halo_strength(magnitude: f64, exit_pupil_mm: f64) -> f32 {
    let flux = 10_f64
        .powf(-0.4 * (magnitude - VENUS_HALO_MAG))
        .clamp(0.0, 1.20);
    let glare = flux.powf(0.42);
    let pupil = (exit_pupil_mm / EYE_PUPIL_MM).clamp(0.04, 1.0).powf(0.35);
    (glare * (0.42 + 0.58 * pupil) * 1.64).clamp(0.0, 2.0) as f32
}

/// Champ apparent de référence : son cercle occupe toute la largeur de la zone.
pub const AFOV_REF_DEG: f64 = 100.0;

/// Points d'écran par seconde d'arc.
///
/// Le champ réel d'un oculaire de 100° remplit la largeur. L'échelle suit
/// le grossissement et cette largeur, sans dépendre du champ apparent choisi.
pub fn px_per_arcsec_for_width(room_width_pts: f64, magnification: f64) -> f64 {
    let mag = magnification.max(1e-9);
    let true_fov_arcsec = (AFOV_REF_DEG / mag) * 3600.0;
    if room_width_pts <= 0.0 || true_fov_arcsec <= 1e-9 {
        return 0.0;
    }
    room_width_pts / true_fov_arcsec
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
        assert!((result.exit_pupil_mm - 254.0 / (1250.0 / 15.0)).abs() < 1e-9);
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
        assert!(star_style(11.2, (50.0_f64 / 7.0).powi(2), small, STAR_LIGHT_DEFAULT).is_none());
        assert!(star_style(11.2, (254.0_f64 / 7.0).powi(2), large, STAR_LIGHT_DEFAULT).is_some());
    }

    #[test]
    fn a_satellite_follows_the_same_limit_and_light_as_a_star() {
        // Triton, vers la magnitude 13,5 : hors de portée à 50 mm, visible à 254 mm.
        let small = limiting_magnitude(50.0);
        let large = limiting_magnitude(254.0);
        let gain_small = (50.0_f64 / 7.0).powi(2);
        let gain_large = (254.0_f64 / 7.0).powi(2);
        assert!(star_style(13.5, gain_small, small, STAR_LIGHT_DEFAULT).is_none());
        assert!(star_style(13.5, gain_large, large, STAR_LIGHT_DEFAULT).is_some());
        let titan_small = star_style(8.4, gain_small, small, STAR_LIGHT_DEFAULT).unwrap();
        let titan_large = star_style(8.4, gain_large, large, STAR_LIGHT_DEFAULT).unwrap();
        assert!(titan_large.1 > titan_small.1);
        assert!(titan_large.0 >= titan_small.0);
    }

    #[test]
    fn brighter_stars_and_larger_apertures_look_brighter() {
        let gain_small = (50.0_f64 / 7.0).powi(2);
        let gain_large = (254.0_f64 / 7.0).powi(2);
        let limit_small = limiting_magnitude(50.0);
        let limit_large = limiting_magnitude(254.0);
        let bright = star_style(2.0, gain_large, limit_large, STAR_LIGHT_DEFAULT).unwrap();
        let faint = star_style(8.0, gain_large, limit_large, STAR_LIGHT_DEFAULT).unwrap();
        assert!(bright.1 > faint.1);
        assert!(bright.0 > faint.0 * 1.55);
        let same_small = star_style(4.0, gain_small, limit_small, STAR_LIGHT_DEFAULT).unwrap();
        let same_large = star_style(4.0, gain_large, limit_large, STAR_LIGHT_DEFAULT).unwrap();
        assert!(
            same_large.1 > same_small.1 + 20,
            "50 mm {} 254 mm {}",
            same_small.1,
            same_large.1
        );
        assert!(same_large.0 > same_small.0);
        let bright_50 = star_style(2.0, gain_small, limit_small, STAR_LIGHT_DEFAULT).unwrap();
        let bright_400 = star_style(
            2.0,
            (400.0_f64 / 7.0).powi(2),
            limiting_magnitude(400.0),
            STAR_LIGHT_DEFAULT,
        )
        .unwrap();
        assert!(
            bright_400.1 > bright_50.1 + 25,
            "étoile mag 2 : 50 mm {} 400 mm {}",
            bright_50.1,
            bright_400.1
        );
    }

    #[test]
    fn default_brightness_keeps_magnitude_twelve_apart_from_brighter_stars() {
        let gain = (400.0_f64 / 7.0).powi(2);
        let limit = limiting_magnitude(400.0);
        let faint = star_style(12.0, gain, limit, STAR_LIGHT_DEFAULT).unwrap();
        let mid = star_style(8.0, gain, limit, STAR_LIGHT_DEFAULT).unwrap();
        let bright = star_style(4.0, gain, limit, STAR_LIGHT_DEFAULT).unwrap();
        assert!(
            faint.1 >= 70,
            "magnitude 12 trop faible à 400 mm : {}",
            faint.1
        );
        assert!(mid.1 > faint.1 + 20, "mag 8 {} mag 12 {}", mid.1, faint.1);
        assert!(bright.1 > mid.1 + 20, "mag 4 {} mag 8 {}", bright.1, mid.1);
        assert!(bright.0 > mid.0 * 1.35 && mid.0 > faint.0);
        let dimmer = star_style(12.0, gain, limit, 1.0).unwrap();
        assert!(faint.1 > dimmer.1);
        assert!(faint.0 > dimmer.0);
    }

    #[test]
    fn regulus_stands_out_from_the_surrounding_field() {
        let gain = (75.0_f64 / 7.0).powi(2);
        let limit = limiting_magnitude(75.0);
        let regulus = star_style(1.35, gain, limit, STAR_LIGHT_DEFAULT).unwrap();
        let field = star_style(8.0, gain, limit, STAR_LIGHT_DEFAULT).unwrap();
        let faint = star_style(11.0, gain, limit, STAR_LIGHT_DEFAULT).unwrap();
        assert!(
            regulus.0 > field.0 * 1.7,
            "Régulus {} champ {}",
            regulus.0,
            field.0
        );
        assert!(regulus.1 > field.1 + 35);
        assert!(field.0 > faint.0);
        assert!(1.35 <= STAR_HALO_MAG);
        assert!(5.0 <= STAR_HALO_MAG);
    }

    #[test]
    fn disk_light_follows_exit_pupil_and_blinds_the_moon_at_400_mm() {
        let mag = 1250.0 / 15.0;
        let small = disk_display_light(-12.7, 50.0 / mag);
        let large = disk_display_light(-12.7, 400.0 / mag);
        let low_power = disk_display_light(-12.7, 400.0 / 10.0);
        let high_power = disk_display_light(-12.7, 400.0 / 312.5);
        assert!(large > small * 1.35, "50 mm {small} 400 mm {large}");
        assert!(low_power > high_power);
        assert!(
            low_power >= 2.2,
            "Lune trop sage à 400 mm et 10× : {low_power}"
        );
        assert!(disk_display_light(-12.7, 40.0) <= 3.4);
        assert!(disk_display_light(-2.4, 400.0 / mag) < disk_display_light(-12.7, 400.0 / mag));
        assert!(disk_display_light(-4.5, 400.0 / mag) > disk_display_light(-2.4, 400.0 / mag));
        assert!(
            (disk_display_light(-12.7, 40.0) - disk_display_light(-12.7, EYE_PUPIL_MM)).abs()
                < 1e-5
        );
        assert!(
            (planet_layer_gain(-4.5, 40.0) - planet_layer_gain(-4.5, EYE_PUPIL_MM)).abs() < 1e-5
        );
        // Même grossissement extrême que les vues de Vénus : 3500×.
        let venus_50 = disk_display_light(-4.5, 50.0 / 3500.0);
        let venus_400 = disk_display_light(-4.5, 400.0 / 3500.0);
        assert!(
            venus_400 > venus_50 * 2.0,
            "Vénus 3500× : 50 mm {venus_50} 400 mm {venus_400}"
        );
        assert!(
            venus_50 < 0.55,
            "Vénus trop claire à 50 mm et 3500× : {venus_50}"
        );
        assert!(
            venus_400 > 0.75,
            "Vénus trop sombre à 400 mm et 3500× : {venus_400}"
        );
        let moon_50 = disk_display_light(-11.9, 50.0 / (3910.0 / 40.0));
        let moon_400 = disk_display_light(-11.9, 400.0 / (3910.0 / 40.0));
        let gain_50 = disk_layer_gain(true, moon_50);
        let gain_400 = disk_layer_gain(true, moon_400);
        assert!(gain_50 <= 1.32 && gain_400 <= 1.32);
        assert!(
            gain_400 > gain_50 + 0.15,
            "Lune 50 mm {gain_50} 400 mm {gain_400}"
        );
        let full = moon_halo_strength(-12.6, 5.1);
        let crescent = moon_halo_strength(-7.2, 5.1);
        let full_small = moon_halo_strength(-12.6, 0.6);
        assert!(full > crescent * 8.0, "pleine {full} croissant {crescent}");
        assert!(crescent < 0.08, "croissant trop lumineux : {crescent}");
        assert!(full > 0.70 && full < 0.98, "pleine Lune {full}");
        assert!(full > full_small, "400 mm {full} 50 mm {full_small}");
        let pupil = 254.0 / mag;
        let venus_halo = planet_halo_strength(-4.5, pupil);
        let jupiter_halo = planet_halo_strength(-2.4, pupil);
        let saturn_halo = planet_halo_strength(0.4, pupil);
        let uranus_halo = planet_halo_strength(5.7, pupil);
        let neptune_halo = planet_halo_strength(7.8, pupil);
        let venus_small = planet_halo_strength(-4.5, 50.0 / mag);
        assert!(
            venus_halo > jupiter_halo && jupiter_halo > saturn_halo,
            "Vénus {venus_halo} Jupiter {jupiter_halo} Saturne {saturn_halo}"
        );
        assert!(
            saturn_halo > 0.12,
            "Saturne doit garder un halo visible : {saturn_halo}"
        );
        assert!(
            uranus_halo < 0.040,
            "Uranus trop éblouissante : {uranus_halo}"
        );
        assert!(
            neptune_halo < 0.025,
            "Neptune doit rester sans halo : {neptune_halo}"
        );
        assert!(
            neptune_halo < uranus_halo,
            "Neptune {neptune_halo} Uranus {uranus_halo}"
        );
        assert!(
            venus_halo > 1.20,
            "halo de Vénus trop faible : {venus_halo}"
        );
        assert!(
            venus_halo > moon_halo_strength(-12.6, pupil),
            "Vénus {venus_halo} doit rester bien visible face à la Lune"
        );
        assert!(
            venus_halo > venus_small,
            "254 mm {venus_halo} 50 mm {venus_small}"
        );
        let jupiter_50 = planet_layer_gain(-2.4, 50.0 / mag);
        let jupiter_400 = planet_layer_gain(-2.4, 400.0 / mag);
        let jupiter_low = planet_layer_gain(-2.4, 400.0 / 40.0);
        let jupiter_high = planet_layer_gain(-2.4, 400.0 / 280.0);
        let neptune = planet_layer_gain(7.8, 400.0 / mag);
        assert!((PLANET_LIGHT - 1.20).abs() < 1e-4);
        assert!(
            jupiter_400 > 2.20,
            "Jupiter trop sombre à 400 mm : {jupiter_400}"
        );
        assert!(
            jupiter_400 > jupiter_50 * 1.25,
            "Jupiter 50 mm {jupiter_50} 400 mm {jupiter_400}"
        );
        assert!(
            jupiter_low > jupiter_high,
            "faible {jupiter_low} fort {jupiter_high}"
        );
        assert!(
            jupiter_400 > neptune + 0.45,
            "Jupiter {jupiter_400} Neptune {neptune}"
        );
        assert!(planet_layer_gain(-4.5, 400.0 / mag) > jupiter_400);
    }

    #[test]
    fn jupiter_stays_brighter_than_its_moons_at_small_exit_pupil() {
        // 50 mm, 150× : pupille 0,33 mm. Jupiter vers −2,4, Io vers +5.
        let pupil = 50.0 / 150.0;
        let jupiter = disk_display_light(-2.4, pupil);
        let neptune = disk_display_light(7.8, pupil);
        assert!(jupiter >= 0.85, "Jupiter trop sombre : {jupiter}");
        assert!(
            jupiter > neptune + 0.4,
            "Jupiter {jupiter} Neptune {neptune}"
        );
        let io_50 =
            star_style(5.0, (50.0_f64 / 7.0).powi(2), limiting_magnitude(50.0), 6.0).unwrap();
        let io_200 = star_style(
            5.0,
            (200.0_f64 / 7.0).powi(2),
            limiting_magnitude(200.0),
            6.0,
        )
        .unwrap();
        let io_400 = star_style(
            5.0,
            (400.0_f64 / 7.0).powi(2),
            limiting_magnitude(400.0),
            6.0,
        )
        .unwrap();
        assert!(io_50.1 >= 170, "Io trop faible à 50 mm : {}", io_50.1);
        assert!(io_200.1 >= 200, "Io trop faible à 200 mm : {}", io_200.1);
        assert!(io_400.1 >= 210, "Io trop faible à 400 mm : {}", io_400.1);
        assert!(io_200.0 >= 3.4, "Io trop petit à 200 mm : {}", io_200.0);
        assert!(io_400.1 > io_50.1);
    }

    #[test]
    fn hundred_degree_field_fills_the_width() {
        let width = 800.0;
        let mag = 1250.0 / 15.0;
        let scale = px_per_arcsec_for_width(width, mag);
        let true_fov_100 = 100.0 / mag * 3600.0;
        assert!((scale * true_fov_100 - width).abs() < 1e-6);
        // Un champ de 50° a un diamètre moitié, et un champ réel moitié.
        let true_fov_50 = 50.0 / mag * 3600.0;
        assert!((scale * true_fov_50 - width * 0.5).abs() < 1e-6);
    }

    #[test]
    fn apparent_field_keeps_the_same_object_scale() {
        let width = 900.0;
        let mag = 1250.0 / 4.0;
        let scale = px_per_arcsec_for_width(width, mag);
        let moon_diameter = 30.0 * 60.0 * scale;
        // Même oculaire : 50° ou 100° ne changent pas la taille de la Lune.
        assert!(moon_diameter > 0.0);
        let twice = px_per_arcsec_for_width(width, mag * 2.0);
        assert!((twice - scale * 2.0).abs() < 1e-9);
        assert!((moon_diameter * 2.0 - 30.0 * 60.0 * twice).abs() < 1e-6);
    }
}
