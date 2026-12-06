// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-05        *
// ***************************************************
//! Longitude Système II de la Grande Tache rouge, service JGRS de l'IMCCE.
//!
//! Un appel par jour civil UTC. La rotation dans la journée reste locale.
//! Sans réseau : le jour déjà enregistré, sinon le jour le plus proche
//! entraîné par la dérive, sinon la droite de secours 2024–2026.

use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Deserialize;

const URL_PREFIX: &str = "https://ssp.imcce.fr/webservices/vo-tools/jgrs/ephemeris/";
/// JD UTC de 2024-06-01 04:46:02, longitude mesurée 56,1581°.
const ANCHOR_JD: f64 = 2_460_462.698_634_259_4;
const ANCHOR_LON_DEG: f64 = 56.1581;
/// Dérive de la tache en Système II, degrés par jour, entre les ancres 2024 et 2026.
const DRIFT_DEG_PER_DAY: f64 = 0.052_503_864;
const MAX_ENTRIES: usize = 48;
const MAX_BYTES: u64 = 256 * 1024;

static GENERATION: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
thread_local! {
    static OVERRIDE: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

#[derive(Debug, Deserialize)]
struct JgrsResponse {
    data: Vec<JgrsRow>,
}

#[derive(Debug, Deserialize)]
struct JgrsRow {
    #[serde(rename = "GRS long")]
    grs_long: f64,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct DiskEntry {
    day: i32,
    lon: f64,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct DiskFile {
    entries: Vec<DiskEntry>,
}

struct State {
    entries: Vec<DiskEntry>,
    inflight: Option<i32>,
    failed: Option<i32>,
}

impl State {
    fn load() -> Self {
        let entries = std::fs::read(cache_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<DiskFile>(&bytes).ok())
            .map(|file| file.entries)
            .unwrap_or_default();
        Self {
            entries,
            inflight: None,
            failed: None,
        }
    }

    fn save(&self) {
        let path = cache_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let file = DiskFile {
            entries: self.entries.clone(),
        };
        if let Ok(text) = serde_json::to_vec(&file) {
            let _ = std::fs::write(path, text);
        }
    }
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(State::load()))
}

fn lock() -> std::sync::MutexGuard<'static, State> {
    state().lock().unwrap_or_else(|err| err.into_inner())
}

fn cache_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("dubPlanetar").join("jgrs.json")
}

/// Jour civil UTC, compté depuis 1970-01-01.
fn utc_day(jd: f64) -> i32 {
    (jd - 2_440_587.5).floor() as i32
}

fn noon_jd(day: i32) -> f64 {
    2_440_587.5 + f64::from(day) + 0.5
}

fn wrap_deg(deg: f64) -> f64 {
    deg.rem_euclid(360.0)
}

/// Droite de secours, sans cache et sans réseau.
pub(crate) fn fallback_longitude_deg(jd: f64) -> f64 {
    wrap_deg(ANCHOR_LON_DEG + DRIFT_DEG_PER_DAY * (jd - ANCHOR_JD))
}

/// Incrémenté à chaque longitude reçue. Les vues s'en servent pour redessiner.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

/// Longitude ouest Système II de la tache à l'instant `jd` (UTC, ou déjà retardé).
pub fn longitude_deg(jd: f64) -> f64 {
    #[cfg(test)]
    if let Some(lon) = OVERRIDE.with(std::cell::Cell::get) {
        return lon;
    }
    let day = utc_day(jd);
    let state = lock();
    let entry = state
        .entries
        .iter()
        .find(|entry| entry.day == day)
        .or_else(|| {
            state
                .entries
                .iter()
                .min_by_key(|entry| (i64::from(entry.day) - i64::from(day)).unsigned_abs())
        });
    match entry {
        Some(entry) => wrap_deg(entry.lon + DRIFT_DEG_PER_DAY * (jd - noon_jd(entry.day))),
        None => fallback_longitude_deg(jd),
    }
}

/// Lance le téléchargement du jour s'il manque. `true` tant que le fil travaille.
pub fn prime(jd: f64) -> bool {
    let day = utc_day(jd);
    let mut state = lock();
    if state.entries.iter().any(|entry| entry.day == day) {
        return false;
    }
    if state.inflight == Some(day) {
        return true;
    }
    if state.failed == Some(day) {
        return false;
    }
    let Some(iso) = iso_noon(day) else {
        return false;
    };
    state.inflight = Some(day);
    drop(state);
    std::thread::spawn(move || {
        let fetched = fetch_day(&iso);
        let mut state = lock();
        if state.inflight == Some(day) {
            state.inflight = None;
        }
        match fetched {
            Ok(lon) => {
                state.entries.retain(|entry| entry.day != day);
                state.entries.push(DiskEntry { day, lon });
                state.entries.sort_by_key(|entry| entry.day);
                if state.entries.len() > MAX_ENTRIES {
                    let drop_n = state.entries.len() - MAX_ENTRIES;
                    state.entries.drain(0..drop_n);
                }
                state.failed = None;
                state.save();
                GENERATION.fetch_add(1, Ordering::Release);
            }
            Err(_) => state.failed = Some(day),
        }
    });
    true
}

/// Longitude imposée le temps du calcul. Les tests ne touchent pas au réseau.
#[cfg(test)]
pub(crate) fn with_longitude<T>(lon: f64, body: impl FnOnce() -> T) -> T {
    OVERRIDE.with(|slot| {
        let previous = slot.replace(Some(lon));
        let value = body();
        slot.set(previous);
        value
    })
}

pub(crate) fn parse_grs_long(text: &str) -> Result<f64, String> {
    let parsed: JgrsResponse = serde_json::from_str(text).map_err(|err| err.to_string())?;
    let lon = parsed
        .data
        .first()
        .map(|row| row.grs_long)
        .ok_or_else(|| "réponse JGRS sans longitude".to_string())?;
    if lon.is_finite() {
        Ok(wrap_deg(lon))
    } else {
        Err("longitude JGRS non finie".into())
    }
}

fn iso_noon(day: i32) -> Option<String> {
    let dt = DateTime::<Utc>::from_timestamp(i64::from(day) * 86_400 + 12 * 3_600, 0)?;
    Some(dt.format("%Y-%m-%dT12:00:00").to_string())
}

fn fetch_day(iso: &str) -> Result<f64, String> {
    let url = format!("{URL_PREFIX}{iso}");
    let response = ureq::get(&url)
        .timeout(Duration::from_secs(12))
        .set("User-Agent", "dubPlanetar (Jupiter GRS)")
        .set("Accept", "application/json")
        .call()
        .map_err(|err| err.to_string())?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    let text = String::from_utf8(bytes).map_err(|err| err.to_string())?;
    parse_grs_long(&text)
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;
    use crate::ephemeris::julian_day_utc;

    #[test]
    fn parses_grs_longitude_from_ephemeris_json() {
        let text = r#"{
            "data": [{
                "Date": "2024-06-01T12:00:00.000",
                "GRS long": 56.163708007005965,
                "SEP long": 318.35776290548375
            }]
        }"#;
        let lon = parse_grs_long(text).expect("json");
        assert!((lon - 56.163_708).abs() < 1e-6, "{lon}");
    }

    #[test]
    fn fallback_reaches_the_2026_anchor() {
        let jd = julian_day_utc(Utc.with_ymd_and_hms(2026, 12, 4, 4, 47, 42).unwrap());
        let lon = fallback_longitude_deg(jd);
        assert!(
            (lon - 104.2517).abs() < 0.01,
            "secours {lon:.4}°, attendu 104,25°"
        );
    }
}
