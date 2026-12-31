// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-31        *
// ***************************************************
//! Propagation képlérienne des comètes (éléments MPC q, e, i, Ω, ω, T).

use crate::bodies::Body;
use crate::comet_catalog::{self, CometElements};
use crate::ephemeris::{self, Vec3};

/// Garder la comète à l'écran tant que r ≤ ceci, même si T est hors fenêtre.
/// 8 UA (pas 5) : évite les « sauteuses » qui clignotent quand r ≈ 4,99 ↔ 5,01.
const KEEP_NEAR_SUN_AU: f64 = 8.0;
/// Plancher de r dans la formule de magnitude : près du Soleil (SOHO, q≪0,2),
/// `2.5 n log r` explose et invente des mag −15 « monstres ».
const R_MAG_FLOOR_AU: f64 = 0.25;
/// Plus brillant que ça = hors modèle (aligné sur `comet_render::MAG_SPECTACULAR`).
const MAG_BRIGHT_CLAMP: f64 = -4.0;

/// Constante gravitationnelle de Gauss (rad / jour), UA-soleil.
const K_GAUSS: f64 = 0.017_202_098_95;
const PARABOLA_EPS: f64 = 1.0e-8;

/// Position héliocentrique écliptique J2000 (UA) à l'instant `jd`.
pub fn heliocentric_ecliptic(c: &CometElements, jd: f64) -> Vec3 {
    let (r_peri, true_anom) = radial_true_anomaly(c, jd);
    peri_to_ecliptic(r_peri, true_anom, c.peri_deg, c.node_deg, c.incl_deg)
}

/// Distance héliocentrique (UA).
pub fn heliocentric_distance(c: &CometElements, jd: f64) -> f64 {
    heliocentric_ecliptic(c, jd).length()
}

/// Distance géocentrique Δ (UA) : Terre → comète.
pub fn geocentric_distance(c: &CometElements, jd: f64) -> f64 {
    let comet = heliocentric_ecliptic(c, jd);
    let earth = ephemeris::heliocentric_ecliptic(Body::Earth, jd);
    (comet - earth).length()
}

/// Sélection carte : hors SOHO, et (fenêtre de périhélie **ou** `r ≤ 8 UA` à `jd_ref`).
///
/// Le second critère évite qu'une comète disparaisse en animation juste après
/// être sortie de la fenêtre [−3 mois, +12 mois] alors qu'elle est encore près du Soleil.
pub fn filter_visible(catalog: &[CometElements], jd_ref: f64) -> Vec<CometElements> {
    catalog
        .iter()
        .filter(|c| {
            if comet_catalog::is_soho_catalog_object(c) {
                return false;
            }
            if comet_catalog::in_perihelion_window(c, jd_ref) {
                return true;
            }
            heliocentric_distance(c, jd_ref) <= KEEP_NEAR_SUN_AU
        })
        .cloned()
        .collect()
}

/// Distance de la comète à `observer`, en UA.
pub fn distance_from(c: &CometElements, jd: f64, observer: Body) -> f64 {
    let comet = heliocentric_ecliptic(c, jd);
    let site = ephemeris::heliocentric_ecliptic(observer, jd);
    (comet - site).length()
}

/// Magnitude totale estimée (formule MPC / planetarium) :
/// `m ≈ H + 5 log₁₀(Δ) + 2.5 n log₁₀(r)`.
///
/// H et n viennent du catalogue ; r = distance héliocentrique, Δ = géocentrique.
/// Approximation grossière : l'activité réelle d'une comète varie beaucoup.
/// `r` est plafonné inférieurement à `R_MAG_FLOOR_AU` pour le terme `log r`.
pub fn predicted_magnitude(c: &CometElements, jd: f64) -> Option<f64> {
    predicted_magnitude_from(c, jd, Body::Earth)
}

/// Même formule, avec Δ mesuré depuis `observer`.
pub fn predicted_magnitude_from(c: &CometElements, jd: f64, observer: Body) -> Option<f64> {
    let r = heliocentric_distance(c, jd);
    let delta = distance_from(c, jd, observer);
    if r <= 1.0e-8 || delta <= 1.0e-8 || !r.is_finite() || !delta.is_finite() {
        return None;
    }
    let n = if c.slope.is_finite() { c.slope } else { 4.0 };
    let h = c.h_mag;
    if !h.is_finite() {
        return None;
    }
    let r_mag = r.max(R_MAG_FLOOR_AU);
    let m = (h + 5.0 * delta.log10() + 2.5 * n * r_mag.log10()).max(MAG_BRIGHT_CLAMP);
    m.is_finite().then_some(m)
}

fn radial_true_anomaly(c: &CometElements, jd: f64) -> (f64, f64) {
    let dt = jd - c.tp_jd;
    let q = c.q_au.max(1.0e-8);
    let e = c.e;

    if (e - 1.0).abs() < PARABOLA_EPS {
        // Parabole : équation de Barker.
        let w = 0.75 * K_GAUSS * dt / (q.sqrt() * q);
        let y = (w + (w * w + 1.0).sqrt()).cbrt();
        let tan_half = y - 1.0 / y;
        let nu = 2.0 * tan_half.atan();
        let r = q * (1.0 + tan_half * tan_half);
        (r, nu)
    } else if e < 1.0 {
        let a = q / (1.0 - e);
        let n = K_GAUSS / a.powf(1.5);
        let mut m = (n * dt).rem_euclid(std::f64::consts::TAU);
        if m > std::f64::consts::PI {
            m -= std::f64::consts::TAU;
        }
        let ecc = solve_kepler_elliptic(m, e);
        let cos_e = ecc.cos();
        let sin_e = ecc.sin();
        let r = a * (1.0 - e * cos_e);
        let nu = ((1.0 - e * e).sqrt() * sin_e).atan2(cos_e - e);
        (r, nu)
    } else {
        let a = q / (e - 1.0);
        let n = K_GAUSS / a.powf(1.5);
        let m = n * dt;
        let f = solve_kepler_hyperbolic(m, e);
        let cosh_f = f.cosh();
        let sinh_f = f.sinh();
        let r = a * (e * cosh_f - 1.0);
        let nu = ((e * e - 1.0).sqrt() * sinh_f).atan2(e - cosh_f);
        (r, nu)
    }
}

/// Équation de Kepler elliptique (Halley). Le Newton naïf diverge pour e → 1
/// (ex. Hale-Bopp) et plaçait à tort la comète près du Soleil des décennies après T.
fn solve_kepler_elliptic(m: f64, e: f64) -> f64 {
    // m déjà ramené dans (−π, π].
    let mut e_anom = if e < 0.8 {
        m
    } else {
        // Départ amélioré : évite l'explosion pour e ≈ 0,99.
        m + e * m.sin() * (1.0 + e * m.cos())
    };
    for _ in 0..40 {
        let (se, ce) = e_anom.sin_cos();
        let f = e_anom - e * se - m;
        let fp = 1.0 - e * ce;
        let fpp = e * se;
        let den = fp - f * fpp / (2.0 * fp);
        if den.abs() < 1.0e-18 {
            break;
        }
        let de = f / den;
        e_anom -= de;
        if de.abs() < 1.0e-14 {
            break;
        }
    }
    e_anom
}

fn solve_kepler_hyperbolic(m: f64, e: f64) -> f64 {
    let mut f = m.signum() * (m.abs() / e + 1.0).ln().max(0.1);
    for _ in 0..20 {
        let ff = e * f.sinh() - f - m;
        let fp = e * f.cosh() - 1.0;
        let df = ff / fp;
        f -= df;
        if df.abs() < 1.0e-12 {
            break;
        }
    }
    f
}

fn peri_to_ecliptic(r: f64, nu: f64, peri_deg: f64, node_deg: f64, incl_deg: f64) -> Vec3 {
    let w = peri_deg.to_radians();
    let node = node_deg.to_radians();
    let i = incl_deg.to_radians();
    let (sn, cn) = node.sin_cos();
    let (si, ci) = i.sin_cos();
    let (sw, cw) = (w + nu).sin_cos();

    // Position dans le plan orbital → écliptique J2000.
    Vec3::new(
        r * (cn * cw - sn * sw * ci),
        r * (sn * cw + cn * sw * ci),
        r * (sw * si),
    )
}

/// Distance Soleil–comète (UA) à l'anomalie vraie `nu` (radians).
fn radius_at_true_anomaly(q: f64, e: f64, nu: f64) -> f64 {
    let denom = (1.0 + e * nu.cos()).max(1.0e-12);
    q * (1.0 + e) / denom
}

/// Demi-plage d'anomalie vraie pour le tracé (jusqu'à ~`r_max` UA, ou ellipse complète).
fn true_anomaly_half_range(c: &CometElements, r_max: f64) -> f64 {
    let e = c.e.max(1.0e-8);
    if e < 1.0 - PARABOLA_EPS {
        let a = c.q_au / (1.0 - e);
        let aphelion = a * (1.0 + e);
        if aphelion <= r_max {
            return std::f64::consts::PI;
        }
    }
    // r = q(1+e)/(1+e cos ν) ≤ r_max  ⇒  cos ν ≥ (q(1+e)/r_max − 1)/e
    let cos_lim = ((c.q_au * (1.0 + e) / r_max.max(c.q_au + 1.0)) - 1.0) / e;
    let cos_lim = cos_lim.clamp(-1.0, 1.0);
    let mut nu = cos_lim.acos();
    if e > 1.0 {
        // Ne pas dépasser l'asymptote hyperbolique.
        let asymp = (-1.0 / e).acos() * 0.98;
        nu = nu.min(asymp);
    }
    nu.clamp(0.35, std::f64::consts::PI)
}

fn position_at_true_anomaly(c: &CometElements, nu: f64) -> Vec3 {
    let r = radius_at_true_anomaly(c.q_au, c.e, nu);
    peri_to_ecliptic(r, nu, c.peri_deg, c.node_deg, c.incl_deg)
}

/// Échantillonne l'orbite en **anomalie vraie** (pas en temps), puis raffine
/// les segments trop longs en espace — évite les « droites » sur e ≈ 1.
pub fn sample_orbit(c: &CometElements, samples: usize) -> Vec<[f64; 3]> {
    let samples = samples.max(64);
    let nu_max = true_anomaly_half_range(c, 90.0);
    let mut nus: Vec<f64> = (0..=samples)
        .map(|i| -nu_max + (2.0 * nu_max) * (i as f64) / (samples as f64))
        .collect();

    // Subdivision : corde max ~0.6 UA (lisse à l'échelle du Système Solaire).
    const MAX_STEP_AU: f64 = 0.6;
    const MAX_POINTS: usize = 5_000;
    for _ in 0..10 {
        if nus.len() >= MAX_POINTS {
            break;
        }
        let mut next = Vec::with_capacity(nus.len() * 2);
        let mut split = false;
        next.push(nus[0]);
        for w in nus.windows(2) {
            let p0 = position_at_true_anomaly(c, w[0]);
            let p1 = position_at_true_anomaly(c, w[1]);
            if (p1 - p0).length() > MAX_STEP_AU {
                next.push(0.5 * (w[0] + w[1]));
                split = true;
            }
            next.push(w[1]);
        }
        nus = next;
        if !split {
            break;
        }
    }

    nus.iter()
        .map(|&nu| {
            let p = position_at_true_anomaly(c, nu);
            [p.x, p.y, p.z]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_comet(e: f64, q: f64) -> CometElements {
        CometElements {
            designation: "TEST".into(),
            name: "Test".into(),
            q_au: q,
            e,
            peri_deg: 0.0,
            node_deg: 0.0,
            incl_deg: 0.0,
            tp_jd: 2_460_000.0,
            h_mag: 10.0,
            slope: 4.0,
        }
    }

    #[test]
    fn perihelion_at_q() {
        let c = sample_comet(0.5, 1.0);
        let p = heliocentric_ecliptic(&c, c.tp_jd);
        assert!((p.length() - 1.0).abs() < 1e-6, "r={}", p.length());
        // ω=Ω=i=0, ν=0 → sur +X.
        assert!((p.x - 1.0).abs() < 1e-6);
        assert!(p.y.abs() < 1e-6);
        assert!(p.z.abs() < 1e-6);
    }

    #[test]
    fn hale_bopp_like_not_near_sun_30y_later() {
        // C/1995 O1 : e ≈ 0,995 — l'ancien solveur Newton renvoyait r ≈ 1 UA en 2027.
        let mut c = sample_comet(0.994_891, 0.927_674);
        c.tp_jd = 2_450_536.5; // ~1997-03-29
        let jd_2027 = c.tp_jd + 30.0 * 365.25;
        let r = heliocentric_distance(&c, jd_2027);
        assert!(
            r > 20.0,
            "Hale-Bopp 30 ans après T doit être loin (r={r} UA)"
        );
        assert!(
            filter_visible(std::slice::from_ref(&c), jd_2027).is_empty(),
            "ne doit pas apparaître sur la carte en 2027"
        );
    }

    #[test]
    fn hyperbolic_finite() {
        let c = sample_comet(1.2, 0.8);
        let p = heliocentric_ecliptic(&c, c.tp_jd + 30.0);
        assert!(p.length().is_finite());
        assert!(p.length() > 0.8);
    }

    #[test]
    fn magnitude_finite_near_perihelion() {
        let mut c = sample_comet(0.95, 0.7);
        c.h_mag = 10.0;
        c.slope = 4.0;
        let m = predicted_magnitude(&c, c.tp_jd).expect("mag");
        assert!(m.is_finite());
        // Près du Soleil et pas trop loin de la Terre : plus brillant que H seul.
        assert!(m < 20.0);
        assert_eq!(
            predicted_magnitude(&c, c.tp_jd),
            predicted_magnitude_from(&c, c.tp_jd, Body::Earth)
        );
    }

    #[test]
    fn magnitude_clamp_blocks_soho_style_monsters() {
        // Comme C/2020 P4-C : H négatif, n élevé, q ≪ 0,25 → sans garde-fou, m ≈ −15.
        let mut c = sample_comet(1.01, 0.09);
        c.h_mag = -1.6;
        c.slope = 6.0;
        let m = predicted_magnitude(&c, c.tp_jd).expect("mag");
        assert!(m.is_finite());
        assert!(
            (m - MAG_BRIGHT_CLAMP).abs() < 1e-9,
            "doit être clampé à {MAG_BRIGHT_CLAMP}, got {m}"
        );
    }

    #[test]
    fn soho_excluded_from_visible_set() {
        let soho = CometElements {
            designation: "CK20P04b".into(),
            name: "C/2020 P4-B (SOHO)".into(),
            q_au: 0.10,
            e: 1.000_551,
            peri_deg: 173.0,
            node_deg: 171.0,
            incl_deg: 26.0,
            tp_jd: 2_459_068.5, // ~2020-08-07
            h_mag: 0.0,
            slope: 6.0,
        };
        let jd = 2_459_045.5; // ~2020-07-15
        assert!(filter_visible(std::slice::from_ref(&soho), jd).is_empty());
    }

    #[test]
    fn neowise_visible_mid_july_2020() {
        let neowise = CometElements {
            designation: "CK20F030".into(),
            name: "C/2020 F3 (NEOWISE)".into(),
            q_au: 0.294_650_6,
            e: 0.999_180_5,
            peri_deg: 37.278_73,
            node_deg: 61.010_47,
            incl_deg: 128.937_46,
            tp_jd: 2_459_034.178_96,
            h_mag: 7.5,
            slope: 4.0,
        };
        let jd = 2_459_045.5; // ~2020-07-15
        assert_eq!(filter_visible(std::slice::from_ref(&neowise), jd).len(), 1);
        let m = predicted_magnitude(&neowise, jd).expect("mag");
        assert!(m.is_finite());
        assert!(m < 10.0, "NEOWISE devrait être bien visible (m={m})");
        assert!(m > -2.0, "NEOWISE ne doit pas être un monstre (m={m})");
    }

    #[test]
    fn keep_near_sun_outside_perihelion_window() {
        // 120 j après T → hors fenêtre (−90 j), mais encore près du Soleil.
        let mut c = sample_comet(0.5, 1.0);
        c.tp_jd = 2_460_000.0;
        let jd = c.tp_jd + 120.0;
        assert!(!comet_catalog::in_perihelion_window(&c, jd));
        let r = heliocentric_distance(&c, jd);
        assert!(r <= KEEP_NEAR_SUN_AU, "r={r}");
        assert_eq!(filter_visible(std::slice::from_ref(&c), jd).len(), 1);

        // Forte excentricité : loin du Soleil bien après le périhélie → retirée.
        let mut far = sample_comet(0.99, 1.0);
        far.tp_jd = 2_460_000.0;
        let mut jd_far = far.tp_jd + 200.0;
        while heliocentric_distance(&far, jd_far) < KEEP_NEAR_SUN_AU && jd_far < far.tp_jd + 8_000.0
        {
            jd_far += 100.0;
        }
        assert!(
            heliocentric_distance(&far, jd_far) >= KEEP_NEAR_SUN_AU,
            "setup r={}",
            heliocentric_distance(&far, jd_far)
        );
        assert!(!comet_catalog::in_perihelion_window(&far, jd_far));
        assert!(
            filter_visible(std::slice::from_ref(&far), jd_far).is_empty(),
            "should drop when far from Sun"
        );
    }

    #[test]
    fn near_parabolic_orbit_samples_are_spatially_dense() {
        let c = sample_comet(0.99979, 1.05);
        let pts = sample_orbit(&c, 360);
        assert!(pts.len() > 100);
        // Pas de grand saut spatial près du périhélie (les 20 premiers/derniers pas).
        let mut max_step = 0.0_f64;
        for w in pts.windows(2) {
            let dx = w[1][0] - w[0][0];
            let dy = w[1][1] - w[0][1];
            let dz = w[1][2] - w[0][2];
            max_step = max_step.max((dx * dx + dy * dy + dz * dz).sqrt());
        }
        assert!(max_step < 0.65, "max step {max_step} UA");
    }
}
