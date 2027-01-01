// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-31        *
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
pub const APERTURES_MM: [u32; 14] = [
    30, 50, 70, 75, 80, 90, 100, 115, 127, 150, 200, 254, 305, 400,
];
pub const FOCALS_MM: [u32; 23] = [
    14, 20, 28, 35, 50, 70, 100, 200, 300, 400, 500, 650, 750, 900, 1000, 1200, 1250, 1500, 1800,
    2032, 2350, 2800, 3910,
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

/// Vue à l'œil nu : gain 1, pupille de 7 mm.
/// `catalog_limit` reste la limite du catalogue affiché, pas 6,5.
#[cfg(test)]
pub fn naked_eye(catalog_limit: f64) -> OpticsResult {
    OpticsResult {
        f_ratio: 0.0,
        dawes_arcsec: DAWES_ARCSEC_MM / EYE_PUPIL_MM,
        light_gain: 1.0,
        magnification: 1.0,
        true_fov_deg: 0.0,
        limiting_mag: catalog_limit,
        exit_pupil_mm: EYE_PUPIL_MM,
    }
}

/// Magnitude limite : l'œil nu gagne 5 magnitudes quand la surface collectrice
/// est multipliée par 100. `m = 6,5 + 5 log10(D / 7 mm)`.
pub fn limiting_magnitude(aperture_mm: f64) -> f64 {
    let aperture = aperture_mm.max(1.0);
    NAKED_EYE_LIMIT + 5.0 * (aperture / EYE_PUPIL_MM).log10()
}

/// Éclat d'un satellite déjà résolu en disque. Indépendant du halo des étoiles.
pub fn resolved_moon_alpha(
    mag: f32,
    light_gain: f64,
    limiting_mag: f64,
    brightness: f32,
) -> Option<u8> {
    if f64::from(mag) > limiting_mag {
        return None;
    }
    let brightness = brightness.clamp(STAR_LIGHT_MIN, STAR_LIGHT_MAX) / STAR_LIGHT_DEFAULT;
    let aperture = EYE_PUPIL_MM * light_gain.max(1.0).sqrt();
    let tone = (aperture / 400.0).powf(0.45).clamp(0.28, 1.0);
    let fade = if mag <= 6.0 {
        1.0
    } else {
        (1.0 - 0.62 * ((mag - 6.0) / 6.0).clamp(0.0, 1.0)).clamp(0.32, 1.0)
    };
    let alpha =
        255.0 * f64::from(tone) * f64::from(fade) * f64::from(brightness.sqrt().clamp(0.35, 1.35));
    Some(alpha.round().clamp(18.0, 255.0) as u8)
}

/// Diamètre à partir duquel le disque remplace l'étoile, en points.
/// En dessous, Vénus à faible grossissement reste une étoile. Au-dessus, le disque est visible.
pub const DISK_VISIBLE_PTS: f32 = 7.0;

/// 1 tant que le disque est trop petit pour être vu, 0 dès que le disque est visible.
/// Il n'y a pas de mélange : le halo de l'étoile disparaît avec le disque.
pub fn point_source_weight(disk_diam_pts: f32, _star_side: f32) -> f32 {
    if disk_diam_pts >= DISK_VISIBLE_PTS {
        0.0
    } else {
        1.0
    }
}

/// Place la pupille de sortie sur une échelle logarithmique, de 0,008 mm à 7 mm.
fn pupil_unit(exit_pupil_mm: f64) -> f64 {
    let pupil = exit_pupil_mm.clamp(0.008, EYE_PUPIL_MM);
    ((pupil / 0.008).ln() / (EYE_PUPIL_MM / 0.008).ln()).clamp(0.0, 1.0)
}

/// 1 dès que la pupille de sortie atteint 7 mm. En dessous, la luminosité de
/// surface baisse, sans éteindre le disque. Au-delà, l'œil ne recueille pas plus.
pub fn exit_pupil_tone(exit_pupil_mm: f64) -> f32 {
    let pupil = exit_pupil_mm.clamp(0.04, EYE_PUPIL_MM);
    ((pupil / EYE_PUPIL_MM) as f32).powf(0.90).clamp(0.20, 1.0)
}

/// Éclat du disque lunaire à l'oculaire. À 7 mm de pupille, l'éclat reste celui
/// de l'écran Lune hors de cet écran. Une pupille plus petite assombrit la carte.
pub fn moon_disk_light(exit_pupil_mm: f64, full_light: f32) -> f32 {
    (full_light * exit_pupil_tone(exit_pupil_mm)).max(0.22)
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

/// Gain de l'image d'une planète à pupille pleine, 7 mm.
fn planet_gain_at_full_pupil(magnitude: f64) -> f32 {
    let flux = 10_f64.powf(-0.4 * magnitude);
    let tone = flux.powf(0.10).clamp(0.32, 2.2);
    let gain = (0.58 + 1.42 * tone) * f64::from(PLANET_LIGHT);
    gain.clamp(0.16, 4.6) as f32
}

/// Gain de l'image d'une planète à l'oculaire.
///
/// À 7 mm de pupille, l'éclat reste celui d'une pupille pleine. En dessous,
/// la luminosité de surface suit la pupille : à même grossissement, un 50 mm
/// reste nettement plus sombre qu'un 400 mm, sans saturer au même blanc.
/// Le facteur retenu, ×1,20, est déjà compris dans le gain à pupille pleine.
pub fn planet_layer_gain(magnitude: f64, exit_pupil_mm: f64) -> f32 {
    let full = planet_gain_at_full_pupil(magnitude);
    (full * exit_pupil_tone(exit_pupil_mm)).clamp(0.16, 4.6)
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
        for aperture in [30, 70, 80, 90, 115] {
            assert!(APERTURES_MM.contains(&aperture), "ouverture {aperture}");
        }
        for focal in [14, 20, 28, 35, 50, 70, 100, 200, 300] {
            assert!(FOCALS_MM.contains(&focal), "focale {focal}");
        }
        assert!(APERTURES_MM.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(FOCALS_MM.windows(2).all(|pair| pair[0] < pair[1]));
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
        assert!(11.2 > small);
        assert!(11.2 <= large);
    }

    #[test]
    fn a_satellite_follows_the_same_limit_and_light_as_a_star() {
        // Triton, vers la magnitude 13,5 : hors de portée à 50 mm, visible à 254 mm.
        let small = limiting_magnitude(50.0);
        let large = limiting_magnitude(254.0);
        let gain_small = (50.0_f64 / 7.0).powi(2);
        let gain_large = (254.0_f64 / 7.0).powi(2);
        assert!(13.5 > small);
        assert!(13.5 <= large);
        let titan_small = resolved_moon_alpha(8.4, gain_small, small, STAR_LIGHT_DEFAULT).unwrap();
        let titan_large = resolved_moon_alpha(8.4, gain_large, large, STAR_LIGHT_DEFAULT).unwrap();
        assert!(titan_large > titan_small);
    }

    #[test]
    fn naked_eye_keeps_the_catalog_limit() {
        let eye = naked_eye(12.0);
        assert_eq!(eye.light_gain, 1.0);
        assert_eq!(eye.exit_pupil_mm, EYE_PUPIL_MM);
        assert_eq!(eye.limiting_mag, 12.0);
        assert!(12.0 <= eye.limiting_mag);
        assert!(12.1 > eye.limiting_mag);
        assert!(naked_eye(8.0).limiting_mag < 12.0);
    }

    #[test]
    fn venus_stays_a_point_source_with_a_40_mm_eyepiece() {
        // 400 mm, 1250 mm, oculaire 40 mm : environ 31×. Vénus vers 28″.
        let magnification = 1250.0 / 40.0;
        let scale = px_per_arcsec_for_width(900.0, magnification);
        let disk = (28.3 * scale) as f32;
        let star_side = crate::star_draw::display_radius(-4.5, (52.0 / magnification) as f32) * 2.0;
        assert!(disk < 4.0, "disque de Vénus trop grand : {disk}");
        assert!(star_side > disk * 2.0, "halo {star_side} disque {disk}");
        assert_eq!(point_source_weight(disk, star_side), 1.0);
        assert_eq!(point_source_weight(DISK_VISIBLE_PTS - 0.1, star_side), 1.0);
        assert_eq!(point_source_weight(DISK_VISIBLE_PTS, star_side), 0.0);
        assert_eq!(point_source_weight(star_side * 1.2, star_side), 0.0);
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
        let jupiter_50 = planet_layer_gain(-2.4, 50.0 / mag);
        let jupiter_400 = planet_layer_gain(-2.4, 400.0 / mag);
        let jupiter_low = planet_layer_gain(-2.4, 400.0 / 40.0);
        let jupiter_high = planet_layer_gain(-2.4, 400.0 / 280.0);
        let neptune = planet_layer_gain(7.8, 400.0 / mag);
        assert!((PLANET_LIGHT - 1.20).abs() < 1e-4);
        assert!(
            jupiter_400 > 1.60,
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
        // Captures à 20× : pupille 2,5 mm contre pupille plafonnée à 7 mm.
        let moon_shot_50 = moon_disk_light(50.0 / 20.0, 1.48);
        let moon_shot_400 = moon_disk_light(400.0 / 20.0, 1.48);
        assert!(
            moon_shot_400 > moon_shot_50 + 0.35,
            "Lune 20× : 50 mm {moon_shot_50} 400 mm {moon_shot_400}"
        );
        assert!((moon_disk_light(7.0, 1.48) - 1.48).abs() < 1e-5);
        assert!((moon_disk_light(20.0, 1.48) - 1.48).abs() < 1e-5);
        assert!(moon_shot_50 > 0.45, "Lune trop sombre à 50 mm : {moon_shot_50}");
    }

    #[test]
    fn short_focal_below_one_power_keeps_a_finite_field() {
        let optics = Optics {
            aperture_mm: 30,
            focal_mm: 14,
            eyepiece_mm: 15,
            afov_deg: 52,
            barlow: Barlow::None,
        };
        let result = optics.compute();
        assert!(result.magnification < 1.0);
        assert!(result.true_fov_deg.is_finite() && result.true_fov_deg > 52.0);
        assert!(result.exit_pupil_mm > EYE_PUPIL_MM);
        assert!(px_per_arcsec_for_width(900.0, result.magnification) > 0.0);
        assert!((planet_layer_gain(-2.4, result.exit_pupil_mm) - planet_layer_gain(-2.4, EYE_PUPIL_MM)).abs() < 1e-5);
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
        assert!(5.0 <= limiting_magnitude(50.0));
        assert!(5.0 <= limiting_magnitude(200.0));
        assert!(5.0 <= limiting_magnitude(400.0));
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
