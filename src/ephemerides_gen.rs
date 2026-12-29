// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-29        *
// ***************************************************
//! Génération des tables d'éphémérides (365 jours) hors fil UI.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Local, Utc};
use rayon::prelude::*;

use crate::bodies::Body;
use crate::comet_catalog::{self, CatalogStatus, CometElements, CometStore};
use crate::comet_ephemeris;
use crate::ephemeris::{self, Vec3};
use crate::geolocation::ObserverSite;
use crate::satellites;
use crate::star_catalog::{self, Star};

const EARTH_RADIUS_KM: f64 = 6_378.1;
const MOON_RADIUS_KM: f64 = 1_737.4;
pub(crate) const HORIZON_DEG: f64 = -0.5667;
/// Temps de lumière (jours) par UA — aligné sur `ephemeris`.
const LIGHT_DAYS_PER_AU: f64 = 499.004_783_836 / 86_400.0;
/// Séparation max stockée pour filtrage UI (préréglés + valeur libre).
pub const CONJ_SEP_STORE_MAX_DEG: f64 = 15.0;
const PLANETS: [Body; 7] = [
    Body::Mercury,
    Body::Venus,
    Body::Mars,
    Body::Jupiter,
    Body::Saturn,
    Body::Uranus,
    Body::Neptune,
];

#[derive(Clone, Debug)]
pub struct LunarEclipseEvent {
    pub max_local: DateTime<Local>,
    pub kind: &'static str,
    pub magnitude: f64,
    pub penumbral_mag: f64,
    pub notes: String,
}

#[derive(Clone, Debug)]
pub struct SolarEclipseEvent {
    pub max_local: DateTime<Local>,
    pub kind: &'static str,
    pub obscuration_pct: f64,
    pub sun_alt_deg: f64,
    pub notes: String,
}

#[derive(Clone, Debug)]
pub struct JupiterShadowEvent {
    pub moon_name: &'static str,
    pub start_local: DateTime<Local>,
    pub end_local: DateTime<Local>,
}

#[derive(Clone, Debug)]
pub struct BrightCometEvent {
    pub comet: CometElements,
    pub perihelion_local: DateTime<Local>,
    pub max_mag: f64,
    pub sky: &'static str,
}

#[derive(Clone, Debug)]
pub struct ConjunctionEvent {
    pub max_local: DateTime<Local>,
    pub body_a: Body,
    pub body_b: Body,
    pub sep_deg: f64,
    pub alt_a_deg: f64,
    pub alt_b_deg: f64,
}

#[derive(Clone, Debug)]
pub struct OccultationEvent {
    pub max_local: DateTime<Local>,
    pub body_a: Body,
    pub body_b: Body,
    /// Séparation angulaire au plus près (″).
    pub sep_arcsec: f64,
    pub kind: &'static str,
    pub alt_a_deg: f64,
    pub alt_b_deg: f64,
}

#[derive(Clone, Debug)]
pub struct LunarStarOccultationEvent {
    /// Immersion (limbe) — début de l'occultation.
    pub immersion_local: DateTime<Local>,
    pub star_hip: Option<u32>,
    pub star_mag: f32,
    pub star_ra: f64,
    pub star_dec: f64,
    pub star_bv: Option<f32>,
    /// Séparation angulaire au plus près (″).
    pub sep_arcsec: f64,
    /// Rayon apparent de la Lune à l'immersion (″).
    #[allow(dead_code)]
    pub moon_radius_arcsec: f64,
    pub alt_moon_deg: f64,
    pub alt_star_deg: f64,
}

#[derive(Clone, Debug, Default)]
pub struct EphemeridesTables {
    pub lunar: Vec<LunarEclipseEvent>,
    pub solar: Vec<SolarEclipseEvent>,
    pub jupiter: Vec<JupiterShadowEvent>,
    pub comets: Vec<BrightCometEvent>,
    pub moon_conjunctions: Vec<ConjunctionEvent>,
    pub planet_conjunctions: Vec<ConjunctionEvent>,
    pub occultations: Vec<OccultationEvent>,
    pub lunar_star_occultations: Vec<LunarStarOccultationEvent>,
}

#[derive(Clone, Debug)]
pub enum GenStatus {
    WaitingCoords,
    Loading(&'static str),
    Ready(EphemeridesTables),
    #[allow(dead_code)]
    Failed(String),
}

pub type GenStore = Arc<Mutex<GenStatus>>;

pub fn new_store() -> GenStore {
    Arc::new(Mutex::new(GenStatus::WaitingCoords))
}

/// Lance le calcul complet une fois le site connu. Le catalogue comètes peut encore charger.
/// `from` = instant d'horloge partagée : début de la fenêtre de 365 jours.
pub fn start_generation(
    store: GenStore,
    site: ObserverSite,
    comet_store: CometStore,
    from: DateTime<Local>,
) {
    std::thread::spawn(move || {
        set_status(&store, GenStatus::Loading("éclipses lunaires…"));
        let jd0 = ephemeris::julian_day_utc(from.with_timezone(&Utc));
        let jd1 = jd0 + 365.0;

        let lunar = lunar_eclipses(jd0, jd1, &site);

        set_status(&store, GenStatus::Loading("éclipses solaires…"));
        let solar = solar_eclipses(jd0, jd1, &site);

        set_status(&store, GenStatus::Loading("ombres de Jupiter…"));
        let jupiter = jupiter_shadows(jd0, jd1);

        set_status(&store, GenStatus::Loading("conjonctions Lune–planète…"));
        let moon_conjunctions = moon_planet_conjunctions(jd0, jd1, &site);

        set_status(&store, GenStatus::Loading("conjonctions planète–planète…"));
        let planet_conjunctions = planet_planet_conjunctions(jd0, jd1, &site);

        set_status(&store, GenStatus::Loading("occultations…"));
        let occultations = occultations_from_conjunctions(&moon_conjunctions, &planet_conjunctions);

        set_status(&store, GenStatus::Loading("occultations Lune–étoiles…"));
        let lunar_star_occultations = lunar_star_occultations(jd0, jd1, &site);

        set_status(&store, GenStatus::Loading("comètes…"));
        let comets = wait_bright_comets(&comet_store, jd0, jd1, &site);

        set_status(
            &store,
            GenStatus::Ready(EphemeridesTables {
                lunar,
                solar,
                jupiter,
                comets,
                moon_conjunctions,
                planet_conjunctions,
                occultations,
                lunar_star_occultations,
            }),
        );
    });
}

fn set_status(store: &GenStore, status: GenStatus) {
    if let Ok(mut guard) = store.lock() {
        *guard = status;
    }
}

fn wait_bright_comets(
    comet_store: &CometStore,
    jd0: f64,
    jd1: f64,
    site: &ObserverSite,
) -> Vec<BrightCometEvent> {
    for _ in 0..600 {
        let status = comet_store.lock().ok().map(|g| g.clone());
        match status {
            Some(CatalogStatus::Ready(catalog)) => {
                return bright_comets(&catalog, jd0, jd1, site);
            }
            Some(CatalogStatus::Failed(_)) => return Vec::new(),
            _ => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
    Vec::new()
}

fn jd_to_local(jd: f64) -> Option<DateTime<Local>> {
    let utc = ephemeris::datetime_utc_from_jd(jd)?;
    Some(utc.with_timezone(&Local))
}

// ── Éclipses lunaires ──────────────────────────────────────────────────────

const SYNODIC_DAYS: f64 = 29.530_589;

fn lunar_eclipses(jd0: f64, jd1: f64, site: &ObserverSite) -> Vec<LunarEclipseEvent> {
    let mut events = Vec::new();
    let mut cursor = jd0;
    while cursor < jd1 {
        let Some(full) = next_syzygy(cursor, jd1 + 2.0, true) else {
            break;
        };
        if full > jd1 {
            break;
        }
        if full >= jd0 {
            if let Some(ev) = classify_lunar(full, site) {
                if events.last().is_none_or(|prev: &LunarEclipseEvent| {
                    (full - local_to_jd(prev.max_local)).abs() > 10.0
                }) {
                    events.push(ev);
                }
            }
        }
        cursor = full + SYNODIC_DAYS - 2.0;
    }
    events
}

fn local_to_jd(when: DateTime<Local>) -> f64 {
    ephemeris::julian_day_utc(when.with_timezone(&Utc))
}

/// Prochaine pleine lune (`want_full`) ou nouvelle lune après `jd_start`.
///
/// On minimise l'écart de **longitudes écliptiques** (0° = nouvelle, 180° = pleine).
/// L'élongation 3D ne suffit pas : avec une latitude lunaire de ~5°, elle plafonne
/// vers ~175° et un seuil trop serré sur 180° rate toutes les syzygies.
fn next_syzygy(jd_start: f64, jd_limit: f64, want_full: bool) -> Option<f64> {
    let search_end = jd_limit.min(jd_start + SYNODIC_DAYS + 5.0);
    let score = |jd: f64| -> f64 {
        let sep = moon_sun_lon_sep_deg(jd);
        if want_full {
            (sep - 180.0).abs()
        } else {
            sep.min(360.0 - sep)
        }
    };

    // 1) Pas journalier.
    let mut best_t = jd_start;
    let mut best = score(jd_start);
    let mut t = jd_start;
    while t <= search_end {
        let s = score(t);
        if s < best {
            best = s;
            best_t = t;
        }
        t += 1.0;
    }

    // 2) Raffiner ±36 h à l'heure.
    let mut hour_t = best_t;
    let mut hour_best = best;
    for i in -36..=36 {
        let cand = best_t + f64::from(i) / 24.0;
        if cand < jd_start - 1.0 || cand > search_end + 1.0 {
            continue;
        }
        let s = score(cand);
        if s < hour_best {
            hour_best = s;
            hour_t = cand;
        }
    }

    // 3) Raffiner ±90 min à la minute.
    let mut final_t = hour_t;
    let mut final_best = hour_best;
    for i in -90..=90 {
        let cand = hour_t + f64::from(i) / 1440.0;
        let s = score(cand);
        if s < final_best {
            final_best = s;
            final_t = cand;
        }
    }

    // Tolérance large : la géométrie d'éclipse décide ensuite.
    (final_best < 8.0).then_some(final_t)
}

/// Écart de longitudes écliptiques Lune − Soleil, en degrés dans [0, 360).
fn moon_sun_lon_sep_deg(jd: f64) -> f64 {
    let earth = ephemeris::heliocentric_ecliptic(Body::Earth, jd);
    let sun = -earth;
    let sun_lon = sun.y.atan2(sun.x);
    let moon_eq = ephemeris::moon_geocentric_j2000(jd);
    let moon_ecl = ephemeris::equatorial_to_ecliptic(moon_eq);
    let moon_lon = moon_ecl.y.atan2(moon_ecl.x);
    (moon_lon - sun_lon).to_degrees().rem_euclid(360.0)
}

#[cfg(test)]
fn elongation_deg(jd: f64) -> f64 {
    let earth = ephemeris::heliocentric(Body::Earth, jd);
    let sun = -earth;
    let moon = ephemeris::moon_geocentric_j2000(jd);
    let cos = sun.normalized().dot(moon.normalized()).clamp(-1.0, 1.0);
    cos.acos().to_degrees()
}

/// Géométrie ombre / pénombre pour la vue synthétique d'éclipse lunaire.
#[derive(Clone, Copy, Debug)]
pub struct LunarShadowView {
    pub moon_radius_km: f64,
    pub umbra_radius_km: f64,
    pub penumbra_radius_km: f64,
    /// Décalage du centre d'ombre par rapport au centre lunaire, km (est / nord ciel).
    pub shadow_east_km: f64,
    pub shadow_north_km: f64,
    pub umbral_mag: f64,
    pub penumbral_mag: f64,
}

/// Ombre de la Terre à l'instant `jd` (vue géocentrique). `None` si hors cône utile.
pub fn lunar_shadow_at(jd: f64) -> Option<LunarShadowView> {
    let earth = ephemeris::heliocentric(Body::Earth, jd);
    let to_sun = (-earth).normalized();
    let anti = -to_sun;
    let moon = ephemeris::moon_geocentric_j2000(jd) * ephemeris::AU_KM;
    let along = moon.dot(anti);
    if along < 50_000.0 {
        return None;
    }
    let perp_vec = moon - anti * along;
    let perp = perp_vec.length();
    let sun_dist = earth.length() * ephemeris::AU_KM;
    let umbra_len =
        EARTH_RADIUS_KM * sun_dist / (ephemeris::SOLAR_RADIUS_KM - EARTH_RADIUS_KM).max(1.0);
    let penumbra_len =
        EARTH_RADIUS_KM * sun_dist / (ephemeris::SOLAR_RADIUS_KM + EARTH_RADIUS_KM).max(1.0);
    if along >= umbra_len {
        return None;
    }
    let umbra_r = EARTH_RADIUS_KM * (umbra_len - along) / umbra_len;
    let penumbra_r = EARTH_RADIUS_KM * (along + penumbra_len) / penumbra_len;

    // Plan du ciel : on regarde la Lune depuis la Terre.
    let los = moon.normalized();
    let mut north = Vec3::new(0.0, 0.0, 1.0);
    north = north - los * north.dot(los);
    if north.length() < 1e-8 {
        north = Vec3::new(0.0, 1.0, 0.0);
        north = north - los * north.dot(los);
    }
    let north = north.normalized();
    let east = north.cross(los).normalized();
    // Centre d'ombre par rapport au centre lunaire : vers l'axe (−perp).
    let toward_axis = -perp_vec;

    Some(LunarShadowView {
        moon_radius_km: MOON_RADIUS_KM,
        umbra_radius_km: umbra_r,
        penumbra_radius_km: penumbra_r,
        shadow_east_km: toward_axis.dot(east),
        shadow_north_km: toward_axis.dot(north),
        umbral_mag: (umbra_r - (perp - MOON_RADIUS_KM)) / (2.0 * MOON_RADIUS_KM),
        penumbral_mag: (penumbra_r - (perp - MOON_RADIUS_KM)) / (2.0 * MOON_RADIUS_KM),
    })
}

fn classify_lunar(jd: f64, site: &ObserverSite) -> Option<LunarEclipseEvent> {
    let shadow = lunar_shadow_at(jd)?;
    if shadow.penumbral_mag < 0.0 {
        return None;
    }

    let (kind, magnitude) = if shadow.umbral_mag >= 1.0 {
        ("Totale", shadow.umbral_mag)
    } else if shadow.umbral_mag > 0.0 {
        ("Partielle", shadow.umbral_mag)
    } else {
        ("Pénombre", shadow.penumbral_mag)
    };

    let alt = moon_altitude_deg(jd, site);
    if alt < HORIZON_DEG {
        return None;
    }

    let max_local = jd_to_local(jd)?;
    let notes = format!(
        "Altitude Lune {:.0}° · mag. ombre {:.2} · mag. pénombre {:.2}",
        alt,
        shadow.umbral_mag.max(0.0),
        shadow.penumbral_mag
    );
    Some(LunarEclipseEvent {
        max_local,
        kind,
        magnitude: magnitude.max(0.0),
        penumbral_mag: shadow.penumbral_mag,
        notes,
    })
}

// ── Éclipses solaires ──────────────────────────────────────────────────────

fn solar_eclipses(jd0: f64, jd1: f64, site: &ObserverSite) -> Vec<SolarEclipseEvent> {
    let mut events = Vec::new();
    let mut cursor = jd0;
    while cursor < jd1 {
        let Some(new_moon) = next_syzygy(cursor, jd1 + 2.0, false) else {
            break;
        };
        if new_moon > jd1 {
            break;
        }
        if new_moon >= jd0 {
            // Maximum local ≠ nouvelle Lune géocentrique : la parallaxe
            // décale le minimum de séparation topocentrique (souvent ~1–2 h).
            let jd_max = refine_solar_maximum(new_moon, site);
            if let Some(ev) = classify_solar(jd_max, site) {
                if events.last().is_none_or(|prev: &SolarEclipseEvent| {
                    (jd_max - local_to_jd(prev.max_local)).abs() > 10.0
                }) {
                    events.push(ev);
                }
            }
        }
        cursor = new_moon + SYNODIC_DAYS - 2.0;
    }
    events
}

/// Instant du minimum de séparation angulaire Soleil–Lune topocentrique
/// autour d'une nouvelle Lune géocentrique (±3 h).
fn refine_solar_maximum(jd_new_moon: f64, site: &ObserverSite) -> f64 {
    let sep = |jd: f64| -> f64 {
        sun_moon_sep_arcsec(jd, site)
            .map(|(s, _, _)| s)
            .unwrap_or(f64::MAX)
    };

    let mut best_t = jd_new_moon;
    let mut best = sep(jd_new_moon);

    // ±3 h, pas de 5 min.
    for i in -36..=36 {
        let cand = jd_new_moon + f64::from(i) * 5.0 / 1440.0;
        let s = sep(cand);
        if s < best {
            best = s;
            best_t = cand;
        }
    }

    // ±10 min, pas de 30 s.
    for i in -20..=20 {
        let cand = best_t + f64::from(i) * 0.5 / 1440.0;
        let s = sep(cand);
        if s < best {
            best = s;
            best_t = cand;
        }
    }

    best_t
}

fn classify_solar(jd: f64, site: &ObserverSite) -> Option<SolarEclipseEvent> {
    let (sep_arcsec, sun_r, moon_r) = sun_moon_sep_arcsec(jd, site)?;
    let sum = sun_r + moon_r;
    let diff = (sun_r - moon_r).abs();
    if sep_arcsec > sum {
        return None;
    }
    let sun_alt = sun_altitude_deg(jd, site);
    if sun_alt < HORIZON_DEG {
        return None;
    }

    let kind = if sep_arcsec + moon_r <= sun_r {
        if moon_r >= sun_r {
            "Totale"
        } else {
            "Annulaire"
        }
    } else if sep_arcsec < diff {
        if moon_r >= sun_r {
            "Totale"
        } else {
            "Annulaire"
        }
    } else {
        "Partielle"
    };

    // Fraction de diamètre solaire couvert (approximation linéaire).
    let cover = ((sum - sep_arcsec) / (2.0 * sun_r)).clamp(0.0, 1.0);
    let obscuration_pct = if kind == "Totale" {
        100.0
    } else {
        // Aire approximative du croissant.
        let obsc = cover * cover * (3.0 - 2.0 * cover) * 100.0;
        obsc.clamp(0.0, 100.0)
    };

    if obscuration_pct < 0.5 {
        return None;
    }

    let max_local = jd_to_local(jd)?;
    let notes = format!(
        "Altitude Soleil {:.0}° · séparation {:.0}\" · Rs {:.0}\" · Rl {:.0}\"",
        sun_alt, sep_arcsec, sun_r, moon_r
    );
    Some(SolarEclipseEvent {
        max_local,
        kind,
        obscuration_pct,
        sun_alt_deg: sun_alt,
        notes,
    })
}

fn sun_moon_sep_arcsec(jd: f64, site: &ObserverSite) -> Option<(f64, f64, f64)> {
    let view = solar_disc_view(jd, site)?;
    let sep = (view.east_arcsec.hypot(view.north_arcsec)).abs();
    Some((
        sep,
        view.sun_diameter_arcsec * 0.5,
        view.moon_diameter_arcsec * 0.5,
    ))
}

/// Géométrie Soleil / Lune topocentrique pour la vue synthétique (nord / est en ″).
#[derive(Clone, Copy, Debug)]
pub struct SolarDiscView {
    pub east_arcsec: f64,
    pub north_arcsec: f64,
    pub sun_diameter_arcsec: f64,
    pub moon_diameter_arcsec: f64,
    /// Direction Soleil (équatorial J2000 unitaire) — centre du champ.
    pub los: Vec3,
}

pub fn solar_disc_view(jd: f64, site: &ObserverSite) -> Option<SolarDiscView> {
    let (sun_ra, sun_dec, sun_dist_au) = sun_equatorial(jd);
    let moon = ephemeris::moon_geocentric_j2000(jd);
    let (moon_ra, moon_dec) = ra_dec(moon);
    let moon_dist_km = moon.length() * ephemeris::AU_KM;
    let (m_ra, m_dec) = topocentric_moon(moon_ra, moon_dec, moon_dist_km, jd, site);

    let sun_dir = ra_dec_unit(sun_ra, sun_dec);
    let moon_dir = ra_dec_unit(m_ra, m_dec);
    let los = sun_dir;
    let mut north = Vec3::new(0.0, 0.0, 1.0);
    north = north - los * north.dot(los);
    if north.length() < 1e-8 {
        north = Vec3::new(0.0, 1.0, 0.0);
        north = north - los * north.dot(los);
    }
    let north = north.normalized();
    let east = north.cross(los).normalized();
    // Petite séparation : projection du vecteur (moon − sun) sur le plan tangent.
    let d = moon_dir - sun_dir;
    let east_as = d.dot(east) * 206_264.806;
    let north_as = d.dot(north) * 206_264.806;

    let sun_r = ephemeris::SOLAR_RADIUS_KM / (sun_dist_au * ephemeris::AU_KM) * 206_264.806;
    let moon_r = MOON_RADIUS_KM / moon_dist_km * 206_264.806;
    Some(SolarDiscView {
        east_arcsec: east_as,
        north_arcsec: north_as,
        sun_diameter_arcsec: sun_r * 2.0,
        moon_diameter_arcsec: moon_r * 2.0,
        los: sun_dir,
    })
}

/// Géométrie topocentrique de deux corps pour la vue conjonction / occultation.
#[derive(Clone, Copy, Debug)]
pub struct PairSkyView {
    /// Offset est de B par rapport à A (″).
    pub east_arcsec: f64,
    /// Offset nord de B par rapport à A (″).
    pub north_arcsec: f64,
    pub diam_a_arcsec: f64,
    pub diam_b_arcsec: f64,
    pub alt_a_deg: f64,
    pub alt_b_deg: f64,
    /// Direction du corps A (équatorial J2000 unitaire) — centre du champ.
    pub los: Vec3,
}

/// Plan ciel tangent en A : nord / est en ″, diamètres apparents, altitudes.
pub fn pair_sky_view(
    jd: f64,
    site: &ObserverSite,
    body_a: Body,
    body_b: Body,
) -> Option<PairSkyView> {
    let (ra_a, dec_a, _) = topocentric_body(jd, site, body_a)?;
    let (ra_b, dec_b, _) = topocentric_body(jd, site, body_b)?;
    let (r_a, r_b) = apparent_radii_arcsec(jd, body_a, body_b)?;

    let dir_a = ra_dec_unit(ra_a, dec_a);
    let dir_b = ra_dec_unit(ra_b, dec_b);
    let los = dir_a;
    let mut north = Vec3::new(0.0, 0.0, 1.0);
    north = north - los * north.dot(los);
    if north.length() < 1e-8 {
        north = Vec3::new(0.0, 1.0, 0.0);
        north = north - los * north.dot(los);
    }
    let north = north.normalized();
    let east = north.cross(los).normalized();
    let d = dir_b - dir_a;
    let east_as = d.dot(east) * 206_264.806;
    let north_as = d.dot(north) * 206_264.806;

    Some(PairSkyView {
        east_arcsec: east_as,
        north_arcsec: north_as,
        diam_a_arcsec: r_a * 2.0,
        diam_b_arcsec: r_b * 2.0,
        alt_a_deg: altitude_deg(ra_a, dec_a, jd, site),
        alt_b_deg: altitude_deg(ra_b, dec_b, jd, site),
        los: dir_a,
    })
}

fn ra_dec_unit(ra: f64, dec: f64) -> Vec3 {
    Vec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin())
}

// ── Ombres galiléennes ─────────────────────────────────────────────────────

fn jupiter_shadows(jd0: f64, jd1: f64) -> Vec<JupiterShadowEvent> {
    // Pas de 30 min, échantillonnage parallèle ; bords ≈ milieu de l'intervalle (±15 min).
    let coarse = 30.0 / 1440.0;
    let names = ["Io", "Europe", "Ganymède", "Callisto"];
    let n = ((jd1 - jd0) / coarse).ceil() as usize;
    let samples: Vec<(f64, [bool; 4])> = (0..=n)
        .into_par_iter()
        .map(|i| {
            let jd = (jd0 + i as f64 * coarse).min(jd1);
            (jd, shadow_flags(jd))
        })
        .collect();

    let mut active: [Option<f64>; 4] = [None; 4];
    if let Some(&(first_jd, first_flags)) = samples.first() {
        for i in 0..4 {
            if first_flags[i] {
                active[i] = Some(first_jd);
            }
        }
    }
    let mut events = Vec::new();
    for w in samples.windows(2) {
        let (prev_jd, prev) = w[0];
        let (jd, flags) = w[1];
        let mid = 0.5 * (prev_jd + jd);
        for i in 0..4 {
            if !prev[i] && flags[i] {
                active[i] = Some(mid);
            } else if prev[i] && !flags[i] {
                if let Some(start) = active[i].take() {
                    if let (Some(s), Some(e)) = (jd_to_local(start), jd_to_local(mid)) {
                        if e > s {
                            events.push(JupiterShadowEvent {
                                moon_name: names[i],
                                start_local: s,
                                end_local: e,
                            });
                        }
                    }
                }
            }
        }
    }
    if let Some(&(last_jd, _)) = samples.last() {
        for i in 0..4 {
            if let Some(start) = active[i] {
                if let (Some(s), Some(e)) = (jd_to_local(start), jd_to_local(last_jd)) {
                    events.push(JupiterShadowEvent {
                        moon_name: names[i],
                        start_local: s,
                        end_local: e,
                    });
                }
            }
        }
    }
    events
}

fn shadow_flags(jd: f64) -> [bool; 4] {
    let mut out = [false; 4];
    let Some(system) = satellites::system(Body::Jupiter, jd) else {
        return out;
    };
    for moon in &system.moons {
        let idx = match moon.name {
            "Io" => 0,
            "Europe" => 1,
            "Ganymède" => 2,
            "Callisto" => 3,
            _ => continue,
        };
        out[idx] = moon.shadow.is_some();
    }
    out
}

// ── Comètes brillantes ─────────────────────────────────────────────────────

fn bright_comets(
    catalog: &[CometElements],
    jd0: f64,
    jd1: f64,
    site: &ObserverSite,
) -> Vec<BrightCometEvent> {
    let mut events = Vec::new();
    for c in catalog {
        if comet_catalog::is_soho_catalog_object(c) {
            continue;
        }
        if c.tp_jd < jd0 || c.tp_jd > jd1 {
            continue;
        }
        // Magnitude max estimée près du périhélie (±14 j).
        let mut best_mag = f64::INFINITY;
        let mut best_jd = c.tp_jd;
        for day in -14..=14 {
            let jd = c.tp_jd + f64::from(day);
            if let Some(m) = comet_ephemeris::predicted_magnitude(c, jd) {
                if m < best_mag {
                    best_mag = m;
                    best_jd = jd;
                }
            }
        }
        if !best_mag.is_finite() || best_mag > 5.0 {
            continue;
        }
        let sky = comet_sky_side(c, best_jd, site);
        let Some(perihelion_local) = jd_to_local(c.tp_jd) else {
            continue;
        };
        events.push(BrightCometEvent {
            comet: c.clone(),
            perihelion_local,
            max_mag: best_mag,
            sky,
        });
    }
    events.sort_by(|a, b| {
        a.perihelion_local
            .partial_cmp(&b.perihelion_local)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    events
}

fn comet_sky_side(c: &CometElements, jd: f64, _site: &ObserverSite) -> &'static str {
    let comet = comet_ephemeris::heliocentric_ecliptic(c, jd);
    let earth = ephemeris::heliocentric_ecliptic(Body::Earth, jd);
    let sun = -earth;
    let geo = comet - earth;
    // Produit mixte / elongation est-ouest via produit vectoriel Z.
    let cross_z = sun.x * geo.y - sun.y * geo.x;
    if cross_z >= 0.0 { "Soir" } else { "Matin" }
}

// ── Conjonctions / occultations ────────────────────────────────────────────

fn moon_planet_conjunctions(jd0: f64, jd1: f64, site: &ObserverSite) -> Vec<ConjunctionEvent> {
    let step = 2.0 / 24.0; // 2 h — Lune ~13°/j
    let mut events = Vec::new();
    for &planet in &PLANETS {
        events.extend(pair_conjunctions(
            jd0,
            jd1,
            step,
            site,
            Body::Moon,
            planet,
            CONJ_SEP_STORE_MAX_DEG,
        ));
    }
    events.sort_by(|a, b| {
        a.max_local
            .partial_cmp(&b.max_local)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    events
}

fn planet_planet_conjunctions(jd0: f64, jd1: f64, site: &ObserverSite) -> Vec<ConjunctionEvent> {
    let step = 6.0 / 24.0; // 6 h
    let mut events = Vec::new();
    for i in 0..PLANETS.len() {
        for j in (i + 1)..PLANETS.len() {
            events.extend(pair_conjunctions(
                jd0,
                jd1,
                step,
                site,
                PLANETS[i],
                PLANETS[j],
                CONJ_SEP_STORE_MAX_DEG,
            ));
        }
    }
    events.sort_by(|a, b| {
        a.max_local
            .partial_cmp(&b.max_local)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    events
}

/// Occultation = minimum de séparation déjà trouvé, disques qui se chevauchent.
fn occultations_from_conjunctions(
    moon: &[ConjunctionEvent],
    planets: &[ConjunctionEvent],
) -> Vec<OccultationEvent> {
    let mut events = Vec::new();
    for ev in moon {
        if let Some(occ) = conjunction_as_occultation(ev, "Lune–Planète") {
            events.push(occ);
        }
    }
    for ev in planets {
        if let Some(occ) = conjunction_as_occultation(ev, "Planète–Planète") {
            events.push(occ);
        }
    }
    events.sort_by(|a, b| {
        a.max_local
            .partial_cmp(&b.max_local)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    events
}

fn conjunction_as_occultation(
    ev: &ConjunctionEvent,
    kind: &'static str,
) -> Option<OccultationEvent> {
    let jd = local_to_jd(ev.max_local);
    let (r_a, r_b) = apparent_radii_arcsec(jd, ev.body_a, ev.body_b)?;
    let sep_arcsec = ev.sep_deg * 3600.0;
    if sep_arcsec >= r_a + r_b {
        return None;
    }
    Some(OccultationEvent {
        max_local: ev.max_local,
        body_a: ev.body_a,
        body_b: ev.body_b,
        sep_arcsec,
        kind,
        alt_a_deg: ev.alt_a_deg,
        alt_b_deg: ev.alt_b_deg,
    })
}

// ── Occultations Lune – étoiles (mag ≤ 4) ───────────────────────────────────

const STAR_OCC_MAG_LIMIT: f32 = 4.0;
/// Marge autour du limbe pour détecter un minimum candidat (°).
const STAR_OCC_CANDIDATE_DEG: f64 = 0.6;

#[derive(Clone, Copy)]
struct MoonSample {
    jd: f64,
    ra: f64,
    dec: f64,
}

fn lunar_star_occultations(
    jd0: f64,
    jd1: f64,
    site: &ObserverSite,
) -> Vec<LunarStarOccultationEvent> {
    let step = 2.0 / 24.0; // 2 h — Lune ~13°/j
    let moon_track = sample_moon_track(jd0, jd1, step, site);
    if moon_track.len() < 3 {
        return Vec::new();
    }

    let stars: Vec<&Star> = star_catalog::stars_brighter_than(STAR_OCC_MAG_LIMIT).collect();
    let mut events: Vec<LunarStarOccultationEvent> = stars
        .into_par_iter()
        .flat_map(|star| occultations_for_star(jd0, jd1, &moon_track, step, site, star))
        .collect();

    events.sort_by(|a, b| {
        a.immersion_local
            .partial_cmp(&b.immersion_local)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    events
}

fn sample_moon_track(jd0: f64, jd1: f64, step: f64, site: &ObserverSite) -> Vec<MoonSample> {
    let n = ((jd1 - jd0) / step).ceil() as usize;
    let mut track: Vec<MoonSample> = (0..=n)
        .into_par_iter()
        .filter_map(|i| {
            let jd = (jd0 + i as f64 * step).min(jd1);
            let (ra, dec, _) = topocentric_body(jd, site, Body::Moon)?;
            Some(MoonSample { jd, ra, dec })
        })
        .collect();
    track.sort_by(|a, b| a.jd.partial_cmp(&b.jd).unwrap_or(std::cmp::Ordering::Equal));
    track
}

fn occultations_for_star(
    jd0: f64,
    jd1: f64,
    moon_track: &[MoonSample],
    coarse_step: f64,
    site: &ObserverSite,
    star: &Star,
) -> Vec<LunarStarOccultationEvent> {
    let samples: Vec<(f64, f64)> = moon_track
        .iter()
        .map(|m| {
            let sep = angular_sep_deg(m.ra, m.dec, star.ra, star.dec);
            (m.jd, sep)
        })
        .collect();

    let mut events = Vec::new();
    for jd_coarse in local_minima_jd(&samples) {
        let Some(moon_at) = moon_track.iter().min_by(|a, b| {
            (a.jd - jd_coarse)
                .abs()
                .partial_cmp(&(b.jd - jd_coarse).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        }) else {
            continue;
        };
        // Hors limbe même avec marge : pas d'occultation.
        let sep_coarse = angular_sep_deg(moon_at.ra, moon_at.dec, star.ra, star.dec);
        if sep_coarse > STAR_OCC_CANDIDATE_DEG {
            continue;
        }

        let (jd_min, sep_deg) = refine_moon_star_minimum(jd_coarse, coarse_step, site, star);
        if jd_min < jd0 || jd_min > jd1 {
            continue;
        }
        let moon_r = ephemeris::appearance(Body::Moon, jd_min).eq_diameter_arcsec * 0.5;
        let sep_arcsec = sep_deg * 3600.0;
        if sep_arcsec >= moon_r {
            continue;
        }

        let Some(jd_imm) = find_immersion(jd_min, moon_r, site, star, coarse_step) else {
            continue;
        };
        if jd_imm < jd0 || jd_imm > jd1 {
            continue;
        }
        // Immersion au-dessus de l'horizon.
        let Some((ra_i, dec_i, _)) = topocentric_body(jd_imm, site, Body::Moon) else {
            continue;
        };
        let alt_moon_i = altitude_deg(ra_i, dec_i, jd_imm, site);
        let alt_star_i = altitude_deg(star.ra, star.dec, jd_imm, site);
        if alt_moon_i < HORIZON_DEG || alt_star_i < HORIZON_DEG {
            continue;
        }

        let Some(immersion_local) = jd_to_local(jd_imm) else {
            continue;
        };
        if events
            .last()
            .is_some_and(|prev: &LunarStarOccultationEvent| {
                (jd_imm - local_to_jd(prev.immersion_local)).abs() < 0.4
                    && prev.star_hip == star.hip
            })
        {
            continue;
        }

        events.push(LunarStarOccultationEvent {
            immersion_local,
            star_hip: star.hip,
            star_mag: star.mag,
            star_ra: star.ra,
            star_dec: star.dec,
            star_bv: star.bv,
            sep_arcsec,
            moon_radius_arcsec: moon_r,
            alt_moon_deg: alt_moon_i,
            alt_star_deg: alt_star_i,
        });
    }
    events
}

fn refine_moon_star_minimum(
    jd_coarse: f64,
    coarse_step: f64,
    site: &ObserverSite,
    star: &Star,
) -> (f64, f64) {
    let sep = |jd: f64| -> f64 {
        topocentric_body(jd, site, Body::Moon)
            .map(|(ra, dec, _)| angular_sep_deg(ra, dec, star.ra, star.dec))
            .unwrap_or(f64::MAX)
    };
    let half = coarse_step * 0.55;
    let mut best_t = jd_coarse;
    let mut best = sep(jd_coarse);

    let fine = 5.0 / 1440.0;
    let n = (half / fine).ceil() as i32;
    for i in -n..=n {
        let cand = jd_coarse + f64::from(i) * fine;
        let s = sep(cand);
        if s < best {
            best = s;
            best_t = cand;
        }
    }
    for i in -10..=10 {
        let cand = best_t + f64::from(i) * 0.5 / 1440.0;
        let s = sep(cand);
        if s < best {
            best = s;
            best_t = cand;
        }
    }
    (best_t, best)
}

/// Premier instant avant le minimum où la séparation ≈ rayon lunaire (limbe).
fn find_immersion(
    jd_min: f64,
    moon_r_arcsec: f64,
    site: &ObserverSite,
    star: &Star,
    coarse_step: f64,
) -> Option<f64> {
    let target = moon_r_arcsec / 3600.0;
    let sep = |jd: f64| -> f64 {
        topocentric_body(jd, site, Body::Moon)
            .map(|(ra, dec, _)| angular_sep_deg(ra, dec, star.ra, star.dec))
            .unwrap_or(f64::MAX)
    };

    // Remonter jusqu'à un point hors du disque (sep ≥ rayon).
    let probe = 2.0 / 1440.0;
    let mut outside = None;
    let mut t = jd_min - probe;
    while t >= jd_min - coarse_step {
        if sep(t) >= target {
            outside = Some(t);
            break;
        }
        t -= probe;
    }
    let mut lo = outside?;
    let mut hi = (lo + probe).min(jd_min);
    // S'assurer que hi est bien à l'intérieur.
    if sep(hi) >= target {
        hi = jd_min;
        if sep(hi) >= target {
            return None;
        }
    }

    // Dichotomie jusqu'à ~1 s : lo hors limbe, hi dedans.
    for _ in 0..24 {
        let mid = 0.5 * (lo + hi);
        if sep(mid) >= target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(0.5 * (lo + hi))
}

fn pair_conjunctions(
    jd0: f64,
    jd1: f64,
    step: f64,
    site: &ObserverSite,
    body_a: Body,
    body_b: Body,
    max_sep_deg: f64,
) -> Vec<ConjunctionEvent> {
    let samples = sample_sep(jd0, jd1, step, site, body_a, body_b);
    let mut events = Vec::new();
    for jd_coarse in local_minima_jd(&samples) {
        let (jd, sep) = refine_sep_minimum(jd_coarse, step, site, body_a, body_b);
        if jd < jd0 || jd > jd1 || sep > max_sep_deg {
            continue;
        }
        let Some((alt_a, alt_b)) = topo_alts(jd, site, body_a, body_b) else {
            continue;
        };
        if alt_a < HORIZON_DEG || alt_b < HORIZON_DEG {
            continue;
        }
        let Some(max_local) = jd_to_local(jd) else {
            continue;
        };
        if events.last().is_some_and(|prev: &ConjunctionEvent| {
            (jd - local_to_jd(prev.max_local)).abs() < 0.4
                && prev.body_a == body_a
                && prev.body_b == body_b
        }) {
            continue;
        }
        events.push(ConjunctionEvent {
            max_local,
            body_a,
            body_b,
            sep_deg: sep,
            alt_a_deg: alt_a,
            alt_b_deg: alt_b,
        });
    }
    events
}

fn sample_sep(
    jd0: f64,
    jd1: f64,
    step: f64,
    site: &ObserverSite,
    body_a: Body,
    body_b: Body,
) -> Vec<(f64, f64)> {
    let n = ((jd1 - jd0) / step).ceil() as usize;
    (0..=n)
        .into_par_iter()
        .map(|i| {
            let jd = (jd0 + i as f64 * step).min(jd1);
            let sep = topo_sep_deg(jd, site, body_a, body_b).unwrap_or(f64::MAX);
            (jd, sep)
        })
        .collect()
}

fn local_minima_jd(samples: &[(f64, f64)]) -> Vec<f64> {
    let mut out = Vec::new();
    if samples.len() < 3 {
        return out;
    }
    for w in samples.windows(3) {
        let (_, s0) = w[0];
        let (jd1, s1) = w[1];
        let (_, s2) = w[2];
        if s1 <= s0 && s1 < s2 && s1.is_finite() {
            out.push(jd1);
        }
    }
    out
}

fn refine_sep_minimum(
    jd_coarse: f64,
    coarse_step: f64,
    site: &ObserverSite,
    body_a: Body,
    body_b: Body,
) -> (f64, f64) {
    let sep = |jd: f64| topo_sep_deg(jd, site, body_a, body_b).unwrap_or(f64::MAX);
    let half = coarse_step * 0.55;
    let mut best_t = jd_coarse;
    let mut best = sep(jd_coarse);

    // Pas de 5 min sur ± fenêtre grossière.
    let fine = 5.0 / 1440.0;
    let n = (half / fine).ceil() as i32;
    for i in -n..=n {
        let cand = jd_coarse + f64::from(i) * fine;
        let s = sep(cand);
        if s < best {
            best = s;
            best_t = cand;
        }
    }
    // Pas de 30 s autour du minimum.
    for i in -10..=10 {
        let cand = best_t + f64::from(i) * 0.5 / 1440.0;
        let s = sep(cand);
        if s < best {
            best = s;
            best_t = cand;
        }
    }
    (best_t, best)
}

fn topo_sep_deg(jd: f64, site: &ObserverSite, body_a: Body, body_b: Body) -> Option<f64> {
    let (ra_a, dec_a, _) = topocentric_body(jd, site, body_a)?;
    let (ra_b, dec_b, _) = topocentric_body(jd, site, body_b)?;
    Some(angular_sep_deg(ra_a, dec_a, ra_b, dec_b))
}

fn topo_alts(jd: f64, site: &ObserverSite, body_a: Body, body_b: Body) -> Option<(f64, f64)> {
    let (ra_a, dec_a, _) = topocentric_body(jd, site, body_a)?;
    let (ra_b, dec_b, _) = topocentric_body(jd, site, body_b)?;
    Some((
        altitude_deg(ra_a, dec_a, jd, site),
        altitude_deg(ra_b, dec_b, jd, site),
    ))
}

fn apparent_radii_arcsec(jd: f64, body_a: Body, body_b: Body) -> Option<(f64, f64)> {
    let r = |body: Body| -> Option<f64> {
        if body == Body::Moon {
            let app = ephemeris::appearance(Body::Moon, jd);
            return Some(app.eq_diameter_arcsec * 0.5);
        }
        let app = ephemeris::appearance(body, jd);
        Some(app.eq_diameter_arcsec * 0.5)
    };
    Some((r(body_a)?, r(body_b)?))
}

/// Direction topocentrique de la Lune (équatorial J2000 unitaire) — fond d'étoiles page Lune.
pub fn topocentric_moon_dir(jd: f64, site: &ObserverSite) -> Option<Vec3> {
    let (ra, dec, _) = topocentric_body(jd, site, Body::Moon)?;
    Some(ra_dec_unit(ra, dec))
}

/// RA/Dec topocentriques et distance (km) d'un corps vu du site.
pub fn body_topocentric(jd: f64, site: &ObserverSite, body: Body) -> Option<(f64, f64, f64)> {
    topocentric_body(jd, site, body)
}

/// RA/Dec géocentriques du Soleil et distance Terre–Soleil (UA).
pub fn sun_equatorial_at(jd: f64) -> (f64, f64, f64) {
    sun_equatorial(jd)
}

/// Azimut (0° nord, 90° est) et hauteur, en degrés.
pub fn horizontal_coords(ra: f64, dec: f64, jd: f64, site: &ObserverSite) -> (f64, f64) {
    let lst = local_sidereal_rad(jd, site.lon_deg);
    let ha = lst - ra;
    let lat = site.lat_deg.to_radians();
    let sin_alt = lat.sin() * dec.sin() + lat.cos() * dec.cos() * ha.cos();
    let alt = sin_alt.clamp(-1.0, 1.0).asin();
    let cos_alt = alt.cos().max(1e-12);
    let sin_az = -dec.cos() * ha.sin() / cos_alt;
    let cos_az = (dec.sin() - sin_alt * lat.sin()) / (cos_alt * lat.cos().max(1e-12));
    let az = sin_az.atan2(cos_az).to_degrees().rem_euclid(360.0);
    (az, alt.to_degrees())
}

/// RA/Dec topocentriques J2000 et distance (km).
fn topocentric_body(jd: f64, site: &ObserverSite, body: Body) -> Option<(f64, f64, f64)> {
    let (ra, dec, dist_km) = geocentric_equatorial(jd, body)?;
    let (tra, tdec) = apply_parallax(ra, dec, dist_km, jd, site);
    Some((tra, tdec, dist_km))
}

fn geocentric_equatorial(jd: f64, body: Body) -> Option<(f64, f64, f64)> {
    match body {
        Body::Moon => {
            let mut geo = ephemeris::moon_geocentric_j2000(jd);
            let light_days = geo.length() * LIGHT_DAYS_PER_AU;
            geo = ephemeris::moon_geocentric_j2000(jd - light_days);
            let dist_km = geo.length() * ephemeris::AU_KM;
            let (ra, dec) = ra_dec(geo);
            Some((ra, dec, dist_km))
        }
        Body::Earth => None,
        planet => {
            let earth = ephemeris::heliocentric(Body::Earth, jd);
            let mut target = ephemeris::heliocentric(planet, jd);
            let light_days = (target - earth).length() * LIGHT_DAYS_PER_AU;
            target = ephemeris::heliocentric(planet, jd - light_days);
            let geo = target - earth;
            let dist_km = geo.length() * ephemeris::AU_KM;
            let (ra, dec) = ra_dec(geo);
            Some((ra, dec, dist_km))
        }
    }
}

fn angular_sep_deg(ra1: f64, dec1: f64, ra2: f64, dec2: f64) -> f64 {
    let u1 = ra_dec_unit(ra1, dec1);
    let u2 = ra_dec_unit(ra2, dec2);
    u1.dot(u2).clamp(-1.0, 1.0).acos().to_degrees()
}

// ── Altitudes / coordonnées ────────────────────────────────────────────────

fn sun_equatorial(jd: f64) -> (f64, f64, f64) {
    let earth = ephemeris::heliocentric(Body::Earth, jd);
    let sun = -earth;
    let (ra, dec) = ra_dec(sun);
    (ra, dec, earth.length())
}

fn ra_dec(v: Vec3) -> (f64, f64) {
    let ra = v.y.atan2(v.x);
    let dec = v.z.atan2(v.x.hypot(v.y));
    (ra, dec)
}

fn moon_altitude_deg(jd: f64, site: &ObserverSite) -> f64 {
    let moon = ephemeris::moon_geocentric_j2000(jd);
    let (ra, dec) = ra_dec(moon);
    altitude_deg(ra, dec, jd, site)
}

fn sun_altitude_deg(jd: f64, site: &ObserverSite) -> f64 {
    let (ra, dec, _) = sun_equatorial(jd);
    altitude_deg(ra, dec, jd, site)
}

fn altitude_deg(ra: f64, dec: f64, jd: f64, site: &ObserverSite) -> f64 {
    let lst = local_sidereal_rad(jd, site.lon_deg);
    let ha = lst - ra;
    let lat = site.lat_deg.to_radians();
    let sin_alt = lat.sin() * dec.sin() + lat.cos() * dec.cos() * ha.cos();
    sin_alt.clamp(-1.0, 1.0).asin().to_degrees()
}

pub fn local_sidereal_rad(jd: f64, lon_deg: f64) -> f64 {
    let t = (jd - 2_451_545.0) / 36_525.0;
    let gmst = 280.460_618_37 + 360.985_647_366_29 * (jd - 2_451_545.0) + 0.000_387_933 * t * t
        - t * t * t / 38_710_000.0;
    (gmst + lon_deg)
        .to_radians()
        .rem_euclid(std::f64::consts::TAU)
}

fn apply_parallax(ra: f64, dec: f64, dist_km: f64, jd: f64, site: &ObserverSite) -> (f64, f64) {
    if dist_km < EARTH_RADIUS_KM * 2.0 {
        return (ra, dec);
    }
    let lat = site.lat_deg.to_radians();
    let lst = local_sidereal_rad(jd, site.lon_deg);
    let ha = lst - ra;
    let parallax = (EARTH_RADIUS_KM / dist_km).asin();
    let cos_dec = dec.cos().max(1e-12);
    let d_ra = -parallax * lat.cos() * ha.sin() / cos_dec;
    let d_dec = -parallax * (lat.sin() * cos_dec - lat.cos() * dec.sin() * ha.cos());
    (ra + d_ra, dec + d_dec)
}

fn topocentric_moon(ra: f64, dec: f64, dist_km: f64, jd: f64, site: &ObserverSite) -> (f64, f64) {
    apply_parallax(ra, dec, dist_km, jd, site)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    use std::time::Instant;

    #[test]
    fn full_moon_near_known_opposition() {
        // 2022-05-16 ~04:14 UTC — pleine lune / éclipse totale.
        let jd = ephemeris::julian_day_utc(
            chrono::NaiveDate::from_ymd_opt(2022, 5, 15)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
                .and_utc(),
        );
        let full = next_syzygy(jd, jd + 5.0, true).expect("pleine lune");
        let elong = elongation_deg(full);
        assert!(
            (elong - 180.0).abs() < 0.5,
            "élongation {elong:.3}° à JD {full}"
        );
        let utc = ephemeris::datetime_utc_from_jd(full).unwrap();
        assert_eq!(utc.date_naive().year(), 2022);
        assert_eq!(utc.date_naive().month(), 5);
        assert!(utc.date_naive().day() == 15 || utc.date_naive().day() == 16);
    }

    #[test]
    fn lunar_year_scan_finishes_quickly() {
        let site = ObserverSite {
            lat_deg: 45.5,
            lon_deg: -73.6,
            city: "test".into(),
            country: "CA".into(),
            source: "test".into(),
        };
        let jd0 = 2_460_500.5; // ~2024-06
        let start = Instant::now();
        let _ = lunar_eclipses(jd0, jd0 + 365.0, &site);
        assert!(
            start.elapsed().as_secs_f64() < 8.0,
            "trop lent : {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn moon_conjunctions_year_finds_events() {
        let site = ObserverSite {
            lat_deg: 45.5,
            lon_deg: -73.6,
            city: "test".into(),
            country: "CA".into(),
            source: "test".into(),
        };
        let jd0 = 2_460_500.5;
        let start = Instant::now();
        let events = moon_planet_conjunctions(jd0, jd0 + 365.0, &site);
        assert!(
            start.elapsed().as_secs_f64() < 45.0,
            "trop lent : {:?}",
            start.elapsed()
        );
        assert!(
            !events.is_empty(),
            "attendu des conjonctions Lune–planète visibles"
        );
        assert!(
            events
                .iter()
                .all(|e| e.sep_deg <= CONJ_SEP_STORE_MAX_DEG + 1e-6)
        );
        assert!(
            events
                .iter()
                .all(|e| e.alt_a_deg >= HORIZON_DEG && e.alt_b_deg >= HORIZON_DEG)
        );
    }

    #[test]
    fn topo_sep_moon_planet_is_finite() {
        let site = ObserverSite {
            lat_deg: 45.5,
            lon_deg: -73.6,
            city: "test".into(),
            country: "CA".into(),
            source: "test".into(),
        };
        let sep = topo_sep_deg(2_460_500.5, &site, Body::Moon, Body::Jupiter).expect("séparation");
        assert!(sep.is_finite() && sep >= 0.0 && sep <= 180.0, "sep={sep}");
    }

    #[test]
    fn conjunction_occultation_suite_finishes() {
        let site = ObserverSite {
            lat_deg: 45.5,
            lon_deg: -73.6,
            city: "test".into(),
            country: "CA".into(),
            source: "test".into(),
        };
        let jd0 = 2_460_500.5;
        let jd1 = jd0 + 365.0;
        let start = Instant::now();
        let moon = moon_planet_conjunctions(jd0, jd1, &site);
        let planets = planet_planet_conjunctions(jd0, jd1, &site);
        let occ = occultations_from_conjunctions(&moon, &planets);
        let elapsed = start.elapsed().as_secs_f64();
        assert!(
            elapsed < 60.0,
            "trop lent : {elapsed:.1}s (moon={}, planet={}, occ={})",
            moon.len(),
            planets.len(),
            occ.len()
        );
        eprintln!(
            "conjonctions Lune={} planète={} occultations={} en {elapsed:.1}s",
            moon.len(),
            planets.len(),
            occ.len()
        );
    }

    #[test]
    fn jupiter_shadows_year_finishes_quickly() {
        let jd0 = 2_460_500.5;
        let start = Instant::now();
        let events = jupiter_shadows(jd0, jd0 + 365.0);
        assert!(
            start.elapsed().as_secs_f64() < 12.0,
            "trop lent : {:?} ({} événements)",
            start.elapsed(),
            events.len()
        );
        assert!(!events.is_empty(), "attendu des ombres galiléennes");
    }

    #[test]
    fn quebec_sees_penumbral_lunar_20_feb_2027() {
        use chrono::{TimeZone, Utc};

        let site = ObserverSite {
            lat_deg: 48.1037,
            lon_deg: -77.7830,
            city: "Val-d'Or".into(),
            country: "CA".into(),
            source: "test".into(),
        };
        let jd0 = ephemeris::julian_day_utc(
            Utc.with_ymd_and_hms(2026, 12, 6, 12, 0, 0)
                .single()
                .unwrap(),
        );
        let events = lunar_eclipses(jd0, jd0 + 365.0, &site);
        assert!(
            events
                .iter()
                .any(|e| e.max_local.year() == 2027 && e.max_local.month() == 2),
            "attendu éclipse lunaire pénombrale fév 2027, obtenu: {:?}",
            events
                .iter()
                .map(|e| (e.max_local, e.kind))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn montreal_sees_partial_solar_12_aug_2026() {
        use chrono::{TimeZone, Utc};

        // Tableau Montréal : 2026-08-12 partielle, obsc. 18,3 %, MAX ~13:45 heure locale.
        let site = ObserverSite {
            lat_deg: 45.5017,
            lon_deg: -73.5673,
            city: "Montréal".into(),
            country: "CA".into(),
            source: "test".into(),
        };
        let jd0 =
            ephemeris::julian_day_utc(Utc.with_ymd_and_hms(2026, 8, 1, 0, 0, 0).single().unwrap());
        let events = solar_eclipses(jd0, jd0 + 40.0, &site);
        let aug = events.iter().find(|e| {
            e.max_local.year() == 2026 && e.max_local.month() == 8 && e.max_local.day() == 12
        });
        assert!(
            aug.is_some(),
            "attendu éclipse solaire 12 août 2026 à Montréal, obtenu: {:?}",
            events
                .iter()
                .map(|e| (e.max_local, e.kind, e.obscuration_pct))
                .collect::<Vec<_>>()
        );
        let aug = aug.unwrap();
        assert!(
            aug.obscuration_pct > 5.0 && aug.obscuration_pct < 40.0,
            "obscuration {:.1}% hors plage attendue (~18%)",
            aug.obscuration_pct
        );
    }

    #[test]
    fn quebec_sees_total_solar_8_apr_2024() {
        use chrono::{TimeZone, Timelike, Utc};

        // Bande de totalité près de Cowansville / Sutton (QC), max local ~15:30 EDT.
        let site = ObserverSite {
            lat_deg: 45.2703,
            lon_deg: -72.8306,
            city: "Test".into(),
            country: "CA".into(),
            source: "test".into(),
        };
        let jd0 =
            ephemeris::julian_day_utc(Utc.with_ymd_and_hms(2024, 4, 1, 0, 0, 0).single().unwrap());
        let events = solar_eclipses(jd0, jd0 + 20.0, &site);
        let apr = events.iter().find(|e| {
            e.max_local.year() == 2024 && e.max_local.month() == 4 && e.max_local.day() == 8
        });
        assert!(
            apr.is_some(),
            "attendu éclipse solaire 8 avril 2024, obtenu: {:?}",
            events
                .iter()
                .map(|e| (e.max_local, e.kind, e.obscuration_pct))
                .collect::<Vec<_>>()
        );
        let apr = apr.unwrap();
        assert_eq!(apr.kind, "Totale", "kind={}, notes={}", apr.kind, apr.notes);
        assert!(
            apr.obscuration_pct >= 99.0,
            "obscuration {:.1}% (attendu ~100%)",
            apr.obscuration_pct
        );
        assert!(
            apr.max_local.hour() >= 14 && apr.max_local.hour() <= 16,
            "heure locale inattendue: {}",
            apr.max_local
        );

        let jd = local_to_jd(apr.max_local);
        let view = solar_disc_view(jd, &site).expect("vue disques");
        let sep = view.east_arcsec.hypot(view.north_arcsec);
        assert!(
            sep < 60.0,
            "séparation topocentrique vue synthétique trop grande: {sep:.1}\""
        );
        let sun_r = view.sun_diameter_arcsec * 0.5;
        let moon_r = view.moon_diameter_arcsec * 0.5;
        assert!(
            sep + sun_r <= moon_r + 5.0,
            "disques non couvrants: sép={sep:.1}\" Rsol={sun_r:.1}\" Rlune={moon_r:.1}\""
        );

        // Durée de totalité modèle : sep + Rsol <= Rlune.
        let umbral = moon_r - sun_r;
        let mut first = None;
        let mut last = None;
        for i in -240..=240 {
            let cand = jd + f64::from(i) / 86_400.0;
            let Some(v) = solar_disc_view(cand, &site) else {
                continue;
            };
            let s = v.east_arcsec.hypot(v.north_arcsec);
            let lim = v.moon_diameter_arcsec * 0.5 - v.sun_diameter_arcsec * 0.5;
            if s <= lim {
                first.get_or_insert(i);
                last = Some(i);
            }
        }
        let (first, last) = (first.expect("début totalité"), last.expect("fin totalité"));
        let dur_s = last - first;
        eprintln!("totalité modèle: {dur_s}s (limite {umbral:.1}\", sép min {sep:.1}\")");
        assert!(
            dur_s >= 90,
            "durée totalité trop courte: {dur_s}s (attendu ~2–3 min)"
        );
    }

    #[test]
    fn lunar_star_occultations_year_finishes() {
        let site = ObserverSite {
            lat_deg: 45.5,
            lon_deg: -73.6,
            city: "test".into(),
            country: "CA".into(),
            source: "test".into(),
        };
        let jd0 = 2_460_500.5;
        let start = Instant::now();
        let events = lunar_star_occultations(jd0, jd0 + 365.0, &site);
        let elapsed = start.elapsed().as_secs_f64();
        assert!(
            elapsed < 90.0,
            "trop lent : {elapsed:.1}s ({} événements)",
            events.len()
        );
        eprintln!(
            "occultations Lune–étoiles={} en {elapsed:.1}s",
            events.len()
        );
        assert!(events.iter().all(|e| e.star_mag <= STAR_OCC_MAG_LIMIT));
        assert!(events.iter().all(|e| e.sep_arcsec < e.moon_radius_arcsec));
        assert!(
            events
                .iter()
                .all(|e| e.alt_moon_deg >= HORIZON_DEG && e.alt_star_deg >= HORIZON_DEG)
        );
    }

    #[test]
    fn montreal_lunar_table_2027_visibility() {
        use chrono::{TimeZone, Utc};

        // Extrait du tableau « Éclipses lunaires à Montréal ».
        let site = ObserverSite {
            lat_deg: 45.5017,
            lon_deg: -73.5673,
            city: "Montréal".into(),
            country: "CA".into(),
            source: "test".into(),
        };
        // Après le 28 août 2026 (déjà passé si on part de déc. 2026).
        let jd0 = ephemeris::julian_day_utc(
            Utc.with_ymd_and_hms(2026, 12, 6, 12, 0, 0)
                .single()
                .unwrap(),
        );
        let events = lunar_eclipses(jd0, jd0 + 365.0, &site);
        let has = |y: i32, m: u32, d: u32| {
            events.iter().any(|e| {
                e.max_local.year() == y && e.max_local.month() == m && e.max_local.day() == d
            })
        };
        assert!(has(2027, 2, 20), "2027-02-20 Visible — events={events:?}");
        assert!(has(2027, 8, 17), "2027-08-17 Visible — events={events:?}");
        assert!(
            !has(2027, 7, 18),
            "2027-07-18 Non visible à Montréal — ne doit pas apparaître"
        );
    }
}
