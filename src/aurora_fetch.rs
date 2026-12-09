// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-07        *
// ***************************************************
//! Données aurores : NOAA SWPC + GFZ Hp30 (threads + cache local).

use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, TimeZone, Utc};
use serde::Deserialize;

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_BYTES: u64 = 8 * 1024 * 1024;
const HISTORY_SECS: i64 = 3 * 24 * 3600;
const DOWNSAMPLE_SECS: i64 = 10 * 60;
const REFRESH_TTL: Duration = Duration::from_secs(180);
const USER_AGENT: &str = "dubPlanetar/1.0 (astronomy; aurora)";

const URL_MAG: &str = "https://services.swpc.noaa.gov/json/rtsw/rtsw_mag_1m.json";
const URL_WIND: &str = "https://services.swpc.noaa.gov/json/rtsw/rtsw_wind_1m.json";
const URL_OVATION: &str = "https://services.swpc.noaa.gov/json/ovation_aurora_latest.json";
const URL_KP_3H: &str = "https://services.swpc.noaa.gov/products/noaa-planetary-k-index.json";
const URL_KP_FORECAST: &str =
    "https://services.swpc.noaa.gov/products/noaa-planetary-k-index-forecast.json";
const URL_KP_1M: &str = "https://services.swpc.noaa.gov/json/planetary_k_index_1m.json";

#[derive(Clone, Debug, Default)]
pub struct SeriesPoint {
    /// Secondes Unix UTC.
    pub t: f64,
    pub v: f64,
}

#[derive(Clone, Debug, Default)]
pub struct NowSnapshot {
    pub speed: Option<f64>,
    pub density: Option<f64>,
    pub temperature: Option<f64>,
    pub bz: Option<f64>,
    pub bt: Option<f64>,
    pub kp_now: Option<f64>,
    pub kp_in_1h: Option<f64>,
    pub overhead_pct: Option<f64>,
    pub horizon_pct: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForecastKind {
    Observed,
    Estimated,
    Predicted,
}

#[derive(Clone, Debug)]
pub struct KpForecastPoint {
    pub t: f64,
    pub kp: f64,
    pub kind: ForecastKind,
}

#[derive(Clone, Debug, Default)]
pub struct AuroraData {
    pub fetched_unix: f64,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub now: NowSnapshot,
    pub bz: Vec<SeriesPoint>,
    pub bt: Vec<SeriesPoint>,
    pub speed: Vec<SeriesPoint>,
    pub density: Vec<SeriesPoint>,
    pub temperature: Vec<SeriesPoint>,
    pub kp: Vec<SeriesPoint>,
    pub hp30: Vec<SeriesPoint>,
    pub kp_forecast: Vec<KpForecastPoint>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum AuroraStatus {
    Idle,
    Loading {
        previous: Option<AuroraData>,
    },
    Ready(AuroraData),
    Failed {
        message: String,
        previous: Option<AuroraData>,
    },
}

pub type AuroraStore = Arc<Mutex<AuroraStatus>>;

pub fn new_store() -> AuroraStore {
    Arc::new(Mutex::new(AuroraStatus::Idle))
}

/// Démarre un refresh si Idle / données trop vieilles / site changé.
pub fn ensure_fresh(store: &AuroraStore, lat_deg: f64, lon_deg: f64) {
    let should = {
        let Ok(guard) = store.lock() else {
            return;
        };
        match &*guard {
            AuroraStatus::Idle => true,
            AuroraStatus::Loading { .. } => false,
            AuroraStatus::Ready(data) => {
                site_changed(data, lat_deg, lon_deg) || age_secs(data.fetched_unix) > REFRESH_TTL
            }
            AuroraStatus::Failed { previous, .. } => match previous {
                Some(data) => {
                    site_changed(data, lat_deg, lon_deg)
                        || age_secs(data.fetched_unix) > REFRESH_TTL
                }
                None => true,
            },
        }
    };
    if should {
        start_refresh(store, lat_deg, lon_deg);
    }
}

pub fn start_refresh(store: &AuroraStore, lat_deg: f64, lon_deg: f64) {
    let previous = {
        let Ok(mut guard) = store.lock() else {
            return;
        };
        let previous = match &*guard {
            AuroraStatus::Ready(data) => Some(data.clone()),
            AuroraStatus::Failed { previous, .. } => previous.clone(),
            AuroraStatus::Loading { previous } => previous.clone(),
            AuroraStatus::Idle => None,
        };
        *guard = AuroraStatus::Loading {
            previous: previous.clone(),
        };
        previous
    };

    let store = Arc::clone(store);
    std::thread::spawn(move || {
        let result = fetch_all(lat_deg, lon_deg);
        if let Ok(mut guard) = store.lock() {
            *guard = match result {
                Ok(data) => AuroraStatus::Ready(data),
                Err(message) => AuroraStatus::Failed { message, previous },
            };
        }
    });
}

fn site_changed(data: &AuroraData, lat_deg: f64, lon_deg: f64) -> bool {
    (data.lat_deg - lat_deg).abs() > 1e-3 || (data.lon_deg - lon_deg).abs() > 1e-3
}

fn age_secs(fetched_unix: f64) -> Duration {
    let now = now_unix();
    Duration::from_secs_f64((now - fetched_unix).max(0.0))
}

fn now_unix() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn fetch_all(lat_deg: f64, lon_deg: f64) -> Result<AuroraData, String> {
    let cutoff = now_unix() - HISTORY_SECS as f64;
    let mut warnings = Vec::new();
    let mut data = AuroraData {
        fetched_unix: now_unix(),
        lat_deg,
        lon_deg,
        ..AuroraData::default()
    };

    match fetch_mag(cutoff) {
        Ok((bz, bt, now_bz, now_bt)) => {
            data.bz = bz;
            data.bt = bt;
            data.now.bz = now_bz;
            data.now.bt = now_bt;
        }
        Err(err) => warnings.push(format!("RTSW mag : {err}")),
    }

    match fetch_wind(cutoff) {
        Ok((speed, density, temperature, now_s, now_d, now_t)) => {
            data.speed = speed;
            data.density = density;
            data.temperature = temperature;
            data.now.speed = now_s;
            data.now.density = now_d;
            data.now.temperature = now_t;
        }
        Err(err) => warnings.push(format!("RTSW plasma : {err}")),
    }

    match fetch_ovation(lat_deg, lon_deg) {
        Ok((overhead, horizon)) => {
            data.now.overhead_pct = Some(overhead);
            data.now.horizon_pct = Some(horizon);
        }
        Err(err) => warnings.push(format!("OVATION : {err}")),
    }

    match fetch_kp_series(cutoff) {
        Ok(kp) => {
            data.now.kp_now = kp.last().map(|p| p.v);
            data.kp = kp;
        }
        Err(err) => warnings.push(format!("Kp observé : {err}")),
    }

    match fetch_kp_forecast() {
        Ok(forecast) => {
            data.now.kp_in_1h = kp_near(&forecast, now_unix() + 3600.0);
            data.kp_forecast = forecast;
        }
        Err(err) => warnings.push(format!("Kp prévision : {err}")),
    }

    match fetch_hp30(cutoff) {
        Ok(hp) => data.hp30 = hp,
        Err(err) => warnings.push(format!("Hp30 GFZ : {err}")),
    }

    data.warnings = warnings;
    if data.bz.is_empty()
        && data.speed.is_empty()
        && data.kp.is_empty()
        && data.kp_forecast.is_empty()
        && data.now.overhead_pct.is_none()
    {
        return Err("aucune source NOAA/GFZ disponible".into());
    }
    let _ = save_snapshot(&data);
    Ok(data)
}

fn kp_near(forecast: &[KpForecastPoint], target: f64) -> Option<f64> {
    forecast
        .iter()
        .min_by(|a, b| {
            (a.t - target)
                .abs()
                .partial_cmp(&(b.t - target).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|p| p.kp)
}

fn http_get(url: &str) -> Result<String, String> {
    let response = ureq::get(url)
        .set("User-Agent", USER_AGENT)
        .timeout(DOWNLOAD_TIMEOUT)
        .call()
        .map_err(|err| format!("réseau : {err}"))?;
    let mut body = String::new();
    response
        .into_reader()
        .take(MAX_BYTES)
        .read_to_string(&mut body)
        .map_err(|err| format!("lecture : {err}"))?;
    Ok(body)
}

fn parse_time_tag(tag: &str) -> Option<f64> {
    let cleaned = tag.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(cleaned) {
        return Some(dt.timestamp() as f64);
    }
    let naive_s = cleaned.trim_end_matches('Z');
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(naive_s, "%Y-%m-%dT%H:%M:%S") {
        return Some(Utc.from_utc_datetime(&naive).timestamp() as f64);
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(naive_s, "%Y-%m-%d %H:%M:%S") {
        return Some(Utc.from_utc_datetime(&naive).timestamp() as f64);
    }
    None
}

fn downsample(mut points: Vec<SeriesPoint>, bin_secs: i64) -> Vec<SeriesPoint> {
    if points.is_empty() {
        return points;
    }
    points.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    let bin = bin_secs as f64;
    let mut out = Vec::new();
    let mut bucket_start = (points[0].t / bin).floor() * bin;
    let mut sum = 0.0;
    let mut n = 0usize;
    for p in points {
        let b = (p.t / bin).floor() * bin;
        if (b - bucket_start).abs() > f64::EPSILON && n > 0 {
            out.push(SeriesPoint {
                t: bucket_start + bin * 0.5,
                v: sum / n as f64,
            });
            sum = 0.0;
            n = 0;
        }
        sum += p.v;
        n += 1;
        bucket_start = b;
    }
    if n > 0 {
        out.push(SeriesPoint {
            t: bucket_start + bin * 0.5,
            v: sum / n as f64,
        });
    }
    out
}

#[derive(Deserialize)]
struct MagRow {
    time_tag: String,
    active: Option<bool>,
    bt: Option<f64>,
    bz_gsm: Option<f64>,
}

fn fetch_mag(
    cutoff: f64,
) -> Result<(Vec<SeriesPoint>, Vec<SeriesPoint>, Option<f64>, Option<f64>), String> {
    let body = http_get(URL_MAG)?;
    let rows: Vec<MagRow> = serde_json::from_str(&body).map_err(|e| format!("JSON : {e}"))?;
    let mut bz = Vec::new();
    let mut bt = Vec::new();
    for row in rows {
        if row.active != Some(true) {
            continue;
        }
        let Some(t) = parse_time_tag(&row.time_tag) else {
            continue;
        };
        if t < cutoff {
            continue;
        }
        if let Some(v) = row.bz_gsm {
            bz.push(SeriesPoint { t, v });
        }
        if let Some(v) = row.bt {
            bt.push(SeriesPoint { t, v });
        }
    }
    let now_bz = bz.last().map(|p| p.v);
    let now_bt = bt.last().map(|p| p.v);
    // Les flux RTSW ne sont pas toujours chronologiques.
    bz.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    bt.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    let now_bz = bz.last().map(|p| p.v).or(now_bz);
    let now_bt = bt.last().map(|p| p.v).or(now_bt);
    Ok((
        downsample(bz, DOWNSAMPLE_SECS),
        downsample(bt, DOWNSAMPLE_SECS),
        now_bz,
        now_bt,
    ))
}

#[derive(Deserialize)]
struct WindRow {
    time_tag: String,
    active: Option<bool>,
    proton_speed: Option<f64>,
    proton_density: Option<f64>,
    proton_temperature: Option<f64>,
}

fn fetch_wind(
    cutoff: f64,
) -> Result<
    (
        Vec<SeriesPoint>,
        Vec<SeriesPoint>,
        Vec<SeriesPoint>,
        Option<f64>,
        Option<f64>,
        Option<f64>,
    ),
    String,
> {
    let body = http_get(URL_WIND)?;
    let rows: Vec<WindRow> = serde_json::from_str(&body).map_err(|e| format!("JSON : {e}"))?;
    let mut speed = Vec::new();
    let mut density = Vec::new();
    let mut temperature = Vec::new();
    for row in rows {
        if row.active != Some(true) {
            continue;
        }
        let Some(t) = parse_time_tag(&row.time_tag) else {
            continue;
        };
        if t < cutoff {
            continue;
        }
        if let Some(v) = row.proton_speed {
            speed.push(SeriesPoint { t, v });
        }
        if let Some(v) = row.proton_density {
            density.push(SeriesPoint { t, v });
        }
        if let Some(v) = row.proton_temperature {
            temperature.push(SeriesPoint { t, v });
        }
    }
    for series in [&mut speed, &mut density, &mut temperature] {
        series.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    }
    let now_s = speed.last().map(|p| p.v);
    let now_d = density.last().map(|p| p.v);
    let now_t = temperature.last().map(|p| p.v);
    Ok((
        downsample(speed, DOWNSAMPLE_SECS),
        downsample(density, DOWNSAMPLE_SECS),
        downsample(temperature, DOWNSAMPLE_SECS),
        now_s,
        now_d,
        now_t,
    ))
}

#[derive(Deserialize)]
struct OvationRoot {
    coordinates: Vec<[f64; 3]>,
}

fn lon_ovation(lon_deg: f64) -> f64 {
    let mut lon = lon_deg;
    if lon < 0.0 {
        lon += 360.0;
    }
    lon.rem_euclid(360.0)
}

fn fetch_ovation(lat_deg: f64, lon_deg: f64) -> Result<(f64, f64), String> {
    let body = http_get(URL_OVATION)?;
    let root: OvationRoot = serde_json::from_str(&body).map_err(|e| format!("JSON : {e}"))?;
    if root.coordinates.is_empty() {
        return Err("grille vide".into());
    }

    // Index rapide lon→lat→aurora (lon entier 0..359, lat entier -90..90).
    let mut grid = vec![0.0_f64; 360 * 181];
    let mut filled = vec![false; 360 * 181];
    for c in &root.coordinates {
        let lon = c[0].round() as i32;
        let lat = c[1].round() as i32;
        if !(0..=359).contains(&lon) || !(-90..=90).contains(&lat) {
            continue;
        }
        let idx = (lon * 181 + (lat + 90)) as usize;
        grid[idx] = c[2];
        filled[idx] = true;
    }

    let sample = |lon: i32, lat: i32| -> Option<f64> {
        if !(0..=359).contains(&lon) || !(-90..=90).contains(&lat) {
            return None;
        }
        let idx = (lon * 181 + (lat + 90)) as usize;
        if filled[idx] {
            Some(grid[idx])
        } else {
            None
        }
    };

    let lon_i = lon_ovation(lon_deg).round() as i32 % 360;
    let lat_i = lat_deg.round().clamp(-90.0, 90.0) as i32;
    let overhead = sample(lon_i, lat_i).unwrap_or(0.0);

    // Horizon : max dans une bande vers l'ovale (nord si NH, sud si SH).
    let toward_pole: i32 = if lat_deg >= 0.0 { 1 } else { -1 };
    let mut horizon = overhead;
    for dlat in 5..=15 {
        let lat = (lat_i + toward_pole * dlat).clamp(-90, 90);
        for dlon in -2..=2 {
            let lon = (lon_i + dlon).rem_euclid(360);
            if let Some(v) = sample(lon, lat) {
                horizon = horizon.max(v);
            }
        }
    }

    Ok((overhead, horizon))
}

#[derive(Deserialize)]
struct Kp3hRow {
    time_tag: String,
    #[serde(alias = "kp", alias = "Kp")]
    kp: f64,
}

#[derive(Deserialize)]
struct Kp1mRow {
    time_tag: String,
    estimated_kp: Option<f64>,
    kp_index: Option<f64>,
}

fn fetch_kp_series(cutoff: f64) -> Result<Vec<SeriesPoint>, String> {
    // Préférer la série 3 h (historique multi-jours) ; compléter le « maintenant » via 1m.
    let mut series = Vec::new();
    match http_get(URL_KP_3H) {
        Ok(body) => {
            if let Ok(rows) = serde_json::from_str::<Vec<Kp3hRow>>(&body) {
                for row in rows {
                    if let Some(t) = parse_time_tag(&row.time_tag) {
                        if t >= cutoff {
                            series.push(SeriesPoint { t, v: row.kp });
                        }
                    }
                }
            } else {
                // Ancien format tableau de tableaux avec en-tête.
                let raw: Vec<Vec<serde_json::Value>> =
                    serde_json::from_str(&body).map_err(|e| format!("JSON Kp 3h : {e}"))?;
                for row in raw.iter().skip(1) {
                    if row.len() < 2 {
                        continue;
                    }
                    let tag = row[0].as_str().unwrap_or("");
                    let kp = row[1]
                        .as_f64()
                        .or_else(|| row[1].as_str().and_then(|s| s.parse().ok()));
                    if let (Some(t), Some(v)) = (parse_time_tag(tag), kp) {
                        if t >= cutoff {
                            series.push(SeriesPoint { t, v });
                        }
                    }
                }
            }
        }
        Err(err) => return Err(err),
    }

    if let Ok(body) = http_get(URL_KP_1M) {
        if let Ok(rows) = serde_json::from_str::<Vec<Kp1mRow>>(&body) {
            for row in rows {
                let Some(t) = parse_time_tag(&row.time_tag) else {
                    continue;
                };
                if t < cutoff {
                    continue;
                }
                if let Some(v) = row.estimated_kp.or(row.kp_index) {
                    series.push(SeriesPoint { t, v });
                }
            }
        }
    }

    series.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    Ok(downsample(series, 30 * 60))
}

#[derive(Deserialize)]
struct KpForecastRow {
    time_tag: String,
    kp: f64,
    observed: Option<String>,
}

fn fetch_kp_forecast() -> Result<Vec<KpForecastPoint>, String> {
    let body = http_get(URL_KP_FORECAST)?;
    let rows: Vec<KpForecastRow> =
        serde_json::from_str(&body).map_err(|e| format!("JSON : {e}"))?;
    let mut out = Vec::new();
    for row in rows {
        let Some(t) = parse_time_tag(&row.time_tag) else {
            continue;
        };
        let kind = match row.observed.as_deref() {
            Some("predicted") => ForecastKind::Predicted,
            Some("estimated") => ForecastKind::Estimated,
            _ => ForecastKind::Observed,
        };
        out.push(KpForecastPoint {
            t,
            kp: row.kp,
            kind,
        });
    }
    out.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    Ok(out)
}

#[derive(Deserialize)]
struct GfzHp {
    datetime: Vec<String>,
    #[serde(rename = "Hp30")]
    hp30: Vec<f64>,
}

fn fetch_hp30(cutoff: f64) -> Result<Vec<SeriesPoint>, String> {
    let end = Utc::now();
    let start = end - chrono::Duration::days(3);
    let url = format!(
        "https://kp.gfz.de/app/json/?start={}&end={}&index=Hp30",
        start.format("%Y-%m-%dT%H:%M:%SZ"),
        end.format("%Y-%m-%dT%H:%M:%SZ")
    );
    let body = http_get(&url)?;
    let parsed: GfzHp = serde_json::from_str(&body).map_err(|e| format!("JSON : {e}"))?;
    if parsed.datetime.len() != parsed.hp30.len() {
        return Err("longueurs datetime/Hp30 incohérentes".into());
    }
    let mut series = Vec::new();
    for (tag, v) in parsed.datetime.iter().zip(parsed.hp30.iter()) {
        if let Some(t) = parse_time_tag(tag) {
            if t >= cutoff {
                series.push(SeriesPoint { t, v: *v });
            }
        }
    }
    series.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    Ok(series)
}

fn cache_path() -> PathBuf {
    let mut base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.push("dubPlanetar");
    base.push("aurora_snapshot.json");
    base
}

#[derive(serde::Serialize, Deserialize)]
struct DiskSnap {
    fetched_unix: f64,
    lat_deg: f64,
    lon_deg: f64,
    warnings: Vec<String>,
}

fn save_snapshot(data: &AuroraData) -> Result<(), String> {
    let path = cache_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // Métadonnées légères seulement (les séries se rechargent depuis NOAA).
    let snap = DiskSnap {
        fetched_unix: data.fetched_unix,
        lat_deg: data.lat_deg,
        lon_deg: data.lon_deg,
        warnings: data.warnings.clone(),
    };
    let text = serde_json::to_string_pretty(&snap).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// Helper UI : âge depuis le dernier fetch réussi.
pub fn data_age_label(data: &AuroraData) -> String {
    let secs = (now_unix() - data.fetched_unix).max(0.0) as u64;
    if secs < 60 {
        format!("il y a {secs} s")
    } else if secs < 3600 {
        format!("il y a {} min", secs / 60)
    } else {
        format!("il y a {} h", secs / 3600)
    }
}

/// Instant de début de mesure (pour logs / debug).
#[allow(dead_code)]
pub fn fetch_started_at() -> Instant {
    Instant::now()
}
