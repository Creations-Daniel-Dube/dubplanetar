// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-07        *
// ***************************************************
//! Coordonnées de l'observateur via géolocalisation IP (cache local).

use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde::Deserialize;

const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(20);
const URL: &str = "http://ip-api.com/json/?fields=status,message,lat,lon,city,country,query";

#[derive(Clone, Debug)]
pub struct ObserverSite {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub city: String,
    pub country: String,
    pub source: String,
}

#[derive(Clone, Debug)]
pub enum GeoStatus {
    Loading,
    Ready(ObserverSite),
    Failed(String),
}

pub type GeoStore = Arc<Mutex<GeoStatus>>;

pub fn new_store() -> GeoStore {
    Arc::new(Mutex::new(GeoStatus::Loading))
}

pub fn start_background_lookup(store: GeoStore) {
    std::thread::spawn(move || {
        let result = lookup(true);
        if let Ok(mut guard) = store.lock() {
            *guard = result;
        }
    });
}

/// Relance une géolocalisation IP (ignore le cache) et remet le store en `Loading`.
pub fn refresh_ip_lookup(store: &GeoStore) {
    if let Ok(mut guard) = store.lock() {
        *guard = GeoStatus::Loading;
    }
    let store = Arc::clone(store);
    std::thread::spawn(move || {
        let result = lookup(false);
        if let Ok(mut guard) = store.lock() {
            *guard = result;
        }
    });
}

/// Géoloc IP fraîche (API seule), sans toucher au store ni au cache observateur.
/// Pour les écrans qui doivent ignorer une position manuelle.
pub fn lookup_ip_fresh() -> GeoStatus {
    match fetch_ip_api() {
        Ok(site) => GeoStatus::Ready(site),
        Err(err) => GeoStatus::Failed(err),
    }
}

/// Vrai si le site courant du store est une géoloc IP (pas manuelle).
pub fn ready_ip_site(store: &GeoStore) -> Option<ObserverSite> {
    let Ok(guard) = store.lock() else {
        return None;
    };
    match &*guard {
        GeoStatus::Ready(site) if site.source != "manuel" => Some(site.clone()),
        _ => None,
    }
}

/// Position choisie à la main : met à jour le store et le cache disque.
pub fn set_manual_site(store: &GeoStore, lat_deg: f64, lon_deg: f64) -> Result<(), String> {
    if !(-90.0..=90.0).contains(&lat_deg) || !(-180.0..=180.0).contains(&lon_deg) {
        return Err("coordonnées hors plage".into());
    }
    let site = ObserverSite {
        lat_deg,
        lon_deg,
        city: "Position manuelle".into(),
        country: String::new(),
        source: "manuel".into(),
    };
    save_cache(&site)?;
    if let Ok(mut guard) = store.lock() {
        *guard = GeoStatus::Ready(site);
    }
    Ok(())
}

fn lookup(use_cache: bool) -> GeoStatus {
    if use_cache {
        if let Some(site) = load_cache() {
            return GeoStatus::Ready(site);
        }
    }
    match fetch_ip_api() {
        Ok(site) => {
            let _ = save_cache(&site);
            GeoStatus::Ready(site)
        }
        Err(err) => GeoStatus::Failed(err),
    }
}

#[derive(Deserialize)]
struct IpApiResponse {
    status: String,
    message: Option<String>,
    lat: Option<f64>,
    lon: Option<f64>,
    city: Option<String>,
    country: Option<String>,
    query: Option<String>,
}

fn fetch_ip_api() -> Result<ObserverSite, String> {
    let response = ureq::get(URL)
        .timeout(DOWNLOAD_TIMEOUT)
        .call()
        .map_err(|err| format!("réseau : {err}"))?;
    let mut body = String::new();
    response
        .into_reader()
        .take(64 * 1024)
        .read_to_string(&mut body)
        .map_err(|err| format!("lecture : {err}"))?;
    let parsed: IpApiResponse =
        serde_json::from_str(&body).map_err(|err| format!("JSON : {err}"))?;
    if parsed.status != "success" {
        return Err(parsed
            .message
            .unwrap_or_else(|| "géolocalisation refusée".into()));
    }
    let lat = parsed.lat.ok_or_else(|| "latitude absente".to_string())?;
    let lon = parsed.lon.ok_or_else(|| "longitude absente".to_string())?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return Err("coordonnées hors plage".into());
    }
    Ok(ObserverSite {
        lat_deg: lat,
        lon_deg: lon,
        city: parsed.city.unwrap_or_default(),
        country: parsed.country.unwrap_or_default(),
        source: parsed.query.unwrap_or_else(|| "IP".into()),
    })
}

fn cache_path() -> PathBuf {
    let mut base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.push("dubPlanetar");
    base.push("observer_site.json");
    base
}

#[derive(serde::Serialize, Deserialize)]
struct CachedSite {
    lat_deg: f64,
    lon_deg: f64,
    city: String,
    country: String,
    source: String,
}

fn load_cache() -> Option<ObserverSite> {
    let path = cache_path();
    let meta = std::fs::metadata(&path).ok()?;
    let modified = meta.modified().ok()?;
    if SystemTime::now().duration_since(modified).ok()? > MAX_AGE {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let cached: CachedSite = serde_json::from_str(&text).ok()?;
    Some(ObserverSite {
        lat_deg: cached.lat_deg,
        lon_deg: cached.lon_deg,
        city: cached.city,
        country: cached.country,
        source: cached.source,
    })
}

pub fn save_cache(site: &ObserverSite) -> Result<(), String> {
    let path = cache_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let cached = CachedSite {
        lat_deg: site.lat_deg,
        lon_deg: site.lon_deg,
        city: site.city.clone(),
        country: site.country.clone(),
        source: site.source.clone(),
    };
    let text = serde_json::to_string_pretty(&cached).map_err(|err| err.to_string())?;
    std::fs::write(path, text).map_err(|err| err.to_string())
}
