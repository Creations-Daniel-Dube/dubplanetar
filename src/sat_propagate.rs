// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-12        *
// ***************************************************
//! SGP4 vers le repère géocentrique équatorial J2000, commun avec la Lune.
//!
//! SGP4 sort en TEME (km). La précession IAU 1976 ramène ce vecteur vers J2000.
//! Le temps sidéral n'est pas réappliqué au vecteur : le méridien terrestre est
//! déjà l'angle W des éléments IAU, sinon la rotation serait comptée deux fois.

use chrono::{DateTime, NaiveDateTime, Utc};

use crate::ephemeris::{self, Vec3};
use crate::sat_catalog::{self, SatRecord, SatRef};

const EARTH_RADIUS_KM: f64 = 6_378.137;
const ORBIT_SAMPLES: usize = 120;
/// Au-delà, on ne trace qu'un arc de deux jours (orbites très lentes).
const ORBIT_SPAN_MIN: f64 = 2_880.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrbitBand {
    Leo,
    Meo,
    Geo,
    Heo,
}

pub struct SatFix {
    pub norad_id: u64,
    pub name: String,
    pub kind: &'static str,
    pub pos_km: Vec3,
    pub alt_km: f64,
    pub inclination_deg: f64,
    pub epoch: NaiveDateTime,
    pub band: OrbitBand,
    pub point_px: f32,
    pub debris: bool,
}

/// Temps sidéral moyen de Greenwich, en radians, formule en degrés de Meeus.
///
/// `jd_ut` est le jour julien UT (UTC suffit pour l'affichage).
pub fn gmst_rad(jd_ut: f64) -> f64 {
    let d = jd_ut - 2_451_545.0;
    let t = d / 36_525.0;
    let deg = 280.460_618_37
        + 360.985_647_366_29 * d
        + 0.000_387_933 * t * t
        - t * t * t / 38_710_000.0;
    deg.rem_euclid(360.0).to_radians()
}

pub fn orbit_band(peri_km: f64, apo_km: f64, eccentricity: f64) -> OrbitBand {
    if eccentricity >= 0.25 && apo_km >= 20_000.0 {
        OrbitBand::Heo
    } else if peri_km >= 33_000.0 && apo_km <= 39_000.0 {
        OrbitBand::Geo
    } else if apo_km < 2_000.0 {
        OrbitBand::Leo
    } else {
        OrbitBand::Meo
    }
}

pub fn point_px(rec: &SatRecord) -> f32 {
    if rec.station {
        return 4.5;
    }
    match (rec.class, rec.rcs) {
        (sat_catalog::ObjectClass::Debris, _) => 1.5,
        (_, sat_catalog::RcsSize::Large) => 3.2,
        (_, sat_catalog::RcsSize::Medium) => 2.6,
        (_, sat_catalog::RcsSize::Small) => 2.0,
        _ => 2.2,
    }
}

pub fn propagate_refs(
    active: &[SatRecord],
    analyst: &[SatRecord],
    refs: &[SatRef],
    jd: f64,
    when: DateTime<Utc>,
) -> Vec<SatFix> {
    let mut out = Vec::with_capacity(refs.len());
    for refer in refs {
        let Some(rec) = sat_catalog::record(active, analyst, *refer) else {
            continue;
        };
        let Some(pos_km) = propagate_record(rec, jd, when) else {
            continue;
        };
        let alt_km = (pos_km.length() - EARTH_RADIUS_KM).max(0.0);
        out.push(SatFix {
            norad_id: rec.norad_id(),
            name: rec.name().to_owned(),
            kind: rec.kind_label(),
            pos_km,
            alt_km,
            inclination_deg: rec.elements.inclination,
            epoch: rec.elements.datetime,
            band: orbit_band(rec.peri_km, rec.apo_km, rec.elements.eccentricity),
            point_px: point_px(rec),
            debris: rec.class == sat_catalog::ObjectClass::Debris,
        });
    }
    out
}

pub fn propagate_record(rec: &SatRecord, jd: f64, when: DateTime<Utc>) -> Option<Vec3> {
    let minutes = minutes_since_epoch(&rec.elements, when)?;
    let prediction = rec
        .constants
        .propagate(sgp4::MinutesSinceEpoch(minutes))
        .ok()?;
    let teme = Vec3::new(
        prediction.position[0],
        prediction.position[1],
        prediction.position[2],
    );
    if !teme.x.is_finite() || !teme.y.is_finite() || !teme.z.is_finite() {
        return None;
    }
    Some(ephemeris::precess_of_date_to_j2000(teme, jd))
}

/// Un tour (ou un arc de deux jours), à partir de l'instant courant.
pub fn sample_rev(rec: &SatRecord, jd: f64, when: DateTime<Utc>) -> Vec<Vec3> {
    let start = match minutes_since_epoch(&rec.elements, when) {
        Some(minutes) => minutes,
        None => return Vec::new(),
    };
    let period = (1_440.0 / rec.elements.mean_motion).clamp(10.0, ORBIT_SPAN_MIN);
    let mut pts = Vec::with_capacity(ORBIT_SAMPLES);
    for i in 0..ORBIT_SAMPLES {
        let minutes = start + period * (i as f64) / (ORBIT_SAMPLES as f64);
        let Ok(prediction) = rec.constants.propagate(sgp4::MinutesSinceEpoch(minutes)) else {
            continue;
        };
        let teme = Vec3::new(
            prediction.position[0],
            prediction.position[1],
            prediction.position[2],
        );
        if teme.x.is_finite() {
            // L'arc est court : la précession de l'instant courant suffit.
            pts.push(ephemeris::precess_of_date_to_j2000(teme, jd));
        }
    }
    pts
}

pub fn moon_orbit_km(jd: f64) -> Vec<Vec3> {
    const SAMPLES: usize = 180;
    const HALF_DAYS: f64 = 13.65;
    (0..SAMPLES)
        .map(|i| {
            let t = jd - HALF_DAYS + (2.0 * HALF_DAYS) * (i as f64) / (SAMPLES as f64);
            ephemeris::moon_geocentric_j2000(t) * ephemeris::AU_KM
        })
        .collect()
}

pub fn epoch_age_days(epoch: NaiveDateTime, when: DateTime<Utc>) -> f64 {
    when.signed_duration_since(epoch.and_utc()).num_seconds() as f64 / 86_400.0
}

fn minutes_since_epoch(elements: &sgp4::Elements, when: DateTime<Utc>) -> Option<f64> {
    let epoch = elements.datetime.and_utc();
    let ms = when.signed_duration_since(epoch).num_milliseconds();
    let minutes = ms as f64 / 60_000.0;
    minutes.is_finite().then_some(minutes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    const ISS_OMM: &str = r#"{
        "OBJECT_NAME": "ISS (ZARYA)",
        "OBJECT_ID": "1998-067A",
        "EPOCH": "2020-07-12T01:19:07.402656",
        "MEAN_MOTION": 15.49560532,
        "ECCENTRICITY": 0.0001771,
        "INCLINATION": 51.6435,
        "RA_OF_ASC_NODE": 225.4004,
        "ARG_OF_PERICENTER": 44.9625,
        "MEAN_ANOMALY": 5.1087,
        "EPHEMERIS_TYPE": 0,
        "CLASSIFICATION_TYPE": "U",
        "NORAD_CAT_ID": 25544,
        "ELEMENT_SET_NO": 999,
        "REV_AT_EPOCH": 23587,
        "BSTAR": 0.0049645,
        "MEAN_MOTION_DOT": 0.00289036,
        "MEAN_MOTION_DDOT": 0,
        "OBJECT_TYPE": "PAY",
        "RCS_SIZE": "LARGE",
        "PERIAPSIS": 418.0,
        "APOAPSIS": 421.0
    }"#;

    #[test]
    fn gmst_j2000_and_meeus_1987() {
        let j2000 = gmst_rad(2_451_545.0).to_degrees();
        assert!(
            (j2000 - 280.460_618_37).abs() < 1e-6,
            "J2000 {j2000}"
        );
        // Meeus, exemple 12.a : 1987 avril 10, 0 h UT → 13 h 10 m 46,3668 s.
        let jd = ephemeris::julian_day_utc(Utc.with_ymd_and_hms(1987, 4, 10, 0, 0, 0).unwrap());
        let hours = gmst_rad(jd).to_degrees() / 15.0;
        let seconds = hours * 3_600.0;
        let expected = (13.0 * 3600.0) + (10.0 * 60.0) + 46.3668;
        assert!(
            (seconds - expected).abs() < 0.05,
            "GMST {hours} h (jd {jd})"
        );
    }

    #[test]
    fn iss_at_epoch_is_near_earth() {
        let records = sat_catalog::parse_omm_json(format!("[{ISS_OMM}]").as_bytes()).expect("omm");
        let rec = &records[0];
        let when = rec.elements.datetime.and_utc();
        let jd = ephemeris::julian_day_utc(when);
        let pos = propagate_record(rec, jd, when).expect("propagate");
        let radius = pos.length();
        assert!(
            (6_600.0..7_200.0).contains(&radius),
            "rayon ISS {radius} km"
        );
        let wrapped = format!(
            "[{}]",
            ISS_OMM
                .replacen("25544", "100255", 1)
                .replacen("ISS (ZARYA)", "OBJECT 100255", 1)
        );
        let wide = sat_catalog::parse_omm_json(wrapped.as_bytes()).expect("id large");
        assert_eq!(wide[0].norad_id(), 100_255);
        let pos = propagate_record(&wide[0], jd, when).expect("propagate");
        assert!(pos.length().is_finite());
        assert!(pos.length() > 6_500.0);
    }
}
