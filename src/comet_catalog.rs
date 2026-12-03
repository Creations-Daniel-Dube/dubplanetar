//! Catalogue MPC CometEls.txt : cache local, téléchargement et filtrage.

use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use chrono::{TimeZone, Utc};

use crate::ephemeris;

/// Rafraîchir le fichier s'il est plus vieux que ceci.
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const MAX_BYTES: u64 = 8 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60);

/// Miroirs ASCII uniquement (en-têtes HTTP). Le portail data.minorplanetcenter.net
/// n'expose pas CometEls en URL directe (404).
const URLS: [&str; 2] = [
    "https://www.minorplanetcenter.net/iau/MPCORB/CometEls.txt",
    "https://minorplanetcenter.net/iau/MPCORB/CometEls.txt",
];

/// Périhélie dans [−3 mois, +12 mois] autour de la date de référence.
/// (−3 mois : moins de coupures nettes juste après le périhélie en animation.)
pub(crate) const DAYS_BEFORE: f64 = 90.0;
pub(crate) const DAYS_AFTER: f64 = 365.0;
/// Distance de périhélie max pour le sous-ensemble « potentiellement visibles ».
pub(crate) const MAX_Q_AU: f64 = 2.0;

#[derive(Clone, Debug)]
pub struct CometElements {
    pub designation: String,
    pub name: String,
    pub q_au: f64,
    pub e: f64,
    pub peri_deg: f64,
    pub node_deg: f64,
    pub incl_deg: f64,
    pub tp_jd: f64,
    pub h_mag: f64,
    pub slope: f64,
}

impl CometElements {
    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            &self.designation
        } else {
            &self.name
        }
    }

    /// Périodique au sens MPC : préfixe `P`/`D`, numérotée (`1P`, `12P`…), ou nom `P/`/`nP/`.
    pub fn is_periodic(&self) -> bool {
        let d = self.designation.trim();
        if let Some(c) = d.chars().next() {
            if c == 'P' || c == 'D' || c.is_ascii_digit() {
                return true;
            }
        }
        let name = self.name.trim();
        if name.starts_with("P/") || name.starts_with("D/") {
            return true;
        }
        // Ex. "12P/Pons-Brooks", "2P/Encke"
        if let Some(head) = name.split('/').next() {
            if let Some(rest) = head.strip_suffix('P') {
                if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Clone, Debug)]
pub enum CatalogStatus {
    Loading,
    Ready(Vec<CometElements>),
    Failed(String),
}

pub type CometStore = Arc<Mutex<CatalogStatus>>;

pub fn new_store() -> CometStore {
    Arc::new(Mutex::new(CatalogStatus::Loading))
}

/// Lance le chargement / rafraîchissement en arrière-plan.
pub fn start_background_load(store: CometStore) {
    std::thread::spawn(move || {
        let result = load_catalog();
        if let Ok(mut guard) = store.lock() {
            *guard = result;
        }
    });
}

fn load_catalog() -> CatalogStatus {
    match ensure_text() {
        Ok(text) => match parse_cometels(&text) {
            Ok(comets) if !comets.is_empty() => CatalogStatus::Ready(comets),
            Ok(_) => CatalogStatus::Failed("catalogue comètes vide".into()),
            Err(err) => CatalogStatus::Failed(err),
        },
        Err(err) => CatalogStatus::Failed(err),
    }
}

fn cache_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("dubPlanetar").join("CometEls.txt")
}

fn file_is_fresh(path: &std::path::Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age <= MAX_AGE)
        .unwrap_or(false)
}

fn ensure_text() -> Result<String, String> {
    let path = cache_path();
    let cached = std::fs::read_to_string(&path).ok();
    let needs_download = cached.is_none() || !file_is_fresh(&path);

    if needs_download {
        match download_text() {
            Ok(text) => {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(err) = std::fs::write(&path, &text) {
                    // Fichier en mémoire quand même utilisable.
                    let _ = err;
                }
                return Ok(text);
            }
            Err(err) => {
                if let Some(text) = cached {
                    return Ok(text);
                }
                return Err(err);
            }
        }
    }

    cached.ok_or_else(|| "fichier comètes introuvable".into())
}

fn download_text() -> Result<String, String> {
    let mut errors = Vec::new();
    for url in URLS {
        match download_url(url) {
            Ok(text) if looks_like_cometels(&text) => return Ok(text),
            Ok(_) => errors.push("contenu invalide (page d'erreur ou fichier vide)".into()),
            Err(err) => errors.push(err),
        }
    }
    Err(format!(
        "téléchargement MPC échoué ({})",
        errors.last().cloned().unwrap_or_else(|| "inconnu".into())
    ))
}

fn download_url(url: &str) -> Result<String, String> {
    // En-têtes HTTP = ASCII strict (ureq refuse autrement).
    let response = ureq::get(url)
        .timeout(DOWNLOAD_TIMEOUT)
        .set("User-Agent", "dubPlanetar/1.0 (comet catalog; MPC CometEls)")
        .call()
        .map_err(|err| simplify_ureq_err(err))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("lecture : {err}"))?;
    if bytes.is_empty() {
        return Err("réponse vide (limite MPC : 1 téléchargement / 12 h par IP)".into());
    }
    String::from_utf8(bytes).map_err(|err| format!("UTF-8 : {err}"))
}

fn simplify_ureq_err(err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, _) => format!("HTTP {code}"),
        other => {
            let s = other.to_string();
            if s.contains("Bad Header") {
                "en-tête HTTP invalide".into()
            } else if s.contains("timed out") || s.contains("Timeout") {
                "délai dépassé".into()
            } else {
                s
            }
        }
    }
}

fn looks_like_cometels(text: &str) -> bool {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .take(5)
        .any(|line| parse_line(line).is_some())
}

pub fn parse_cometels(text: &str) -> Result<Vec<CometElements>, String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(c) = parse_line(line) {
            out.push(c);
        }
    }
    if out.is_empty() {
        Err("aucune comète lisible dans CometEls.txt".into())
    } else {
        Ok(out)
    }
}

fn parse_line(line: &str) -> Option<CometElements> {
    let line = line.trim_end();
    if line.len() < 40 {
        return None;
    }
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 12 {
        return None;
    }

    let designation = parts[0].to_owned();
    let year: i32 = parts[1].parse().ok()?;
    let month: u32 = parts[2].parse().ok()?;
    let day: f64 = parts[3].parse().ok()?;
    let q_au: f64 = parts[4].parse().ok()?;
    let e: f64 = parts[5].parse().ok()?;
    let peri_deg: f64 = parts[6].parse().ok()?;
    let node_deg: f64 = parts[7].parse().ok()?;
    let incl_deg: f64 = parts[8].parse().ok()?;
    // parts[9] = époque YYYYMMDD (ignorée pour la propagation T-périhélie)
    let h_mag: f64 = parts[10].parse().ok()?;
    let slope: f64 = parts[11].parse().ok()?;

    if !(0.0..100.0).contains(&q_au) || !(0.0..10.0).contains(&e) {
        return None;
    }

    let tp_jd = jd_from_calendar(year, month, day)?;
    let name = format_name(&parts[12..]);

    Some(CometElements {
        designation,
        name,
        q_au,
        e,
        peri_deg,
        node_deg,
        incl_deg,
        tp_jd,
        h_mag,
        slope,
    })
}

fn format_name(tokens: &[&str]) -> String {
    if tokens.is_empty() {
        return String::new();
    }
    // Retirer la référence MPC / MPEC en fin de ligne.
    let mut end = tokens.len();
    if end >= 2 {
        let a = tokens[end - 2];
        let b = tokens[end - 1];
        if a.starts_with("MPC") || a.starts_with("MPEC") || a.starts_with("NK") {
            end -= 2;
        } else if b.starts_with("MPC") || b.starts_with("MPEC") {
            end -= 1;
        }
    }
    tokens[..end].join(" ")
}

fn jd_from_calendar(year: i32, month: u32, day: f64) -> Option<f64> {
    let day_floor = day.floor();
    if day_floor < 1.0 || day_floor > 31.0 {
        return None;
    }
    let day_int = day_floor as u32;
    let frac = day - day_floor;
    let date = chrono::NaiveDate::from_ymd_opt(year, month, day_int)?;
    let midnight = date.and_hms_opt(0, 0, 0)?;
    let dt = Utc.from_utc_datetime(&midnight);
    Some(ephemeris::julian_day_utc(dt) + frac)
}

/// `true` si le périhélie tombe dans la fenêtre [−3 mois, +12 mois] autour de `jd_ref`.
pub fn in_perihelion_window(c: &CometElements, jd_ref: f64) -> bool {
    let lo = jd_ref - DAYS_BEFORE;
    let hi = jd_ref + DAYS_AFTER;
    c.tp_jd >= lo && c.tp_jd <= hi
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_sample_line() {
        let line = "CJ42E00A 2028 09 13.9125 1.278605 0.934987 335.5241 172.3281 37.8873 20260602 13.5 4.0 C/1942 EA (Vaisala) MPEC 2026-K60";
        let c = parse_line(line).expect("parse");
        assert_eq!(c.designation, "CJ42E00A");
        assert!((c.q_au - 1.278605).abs() < 1e-6);
        assert!((c.e - 0.934987).abs() < 1e-6);
        assert!(c.name.contains("Vaisala"));
        assert!(!c.name.contains("MPEC"));
    }

    #[test]
    fn periodic_from_designation_and_name() {
        let p = CometElements {
            designation: "PJ96R020".into(),
            name: "P/1996 R2 (Lagerkvist)".into(),
            q_au: 1.0,
            e: 0.5,
            peri_deg: 0.0,
            node_deg: 0.0,
            incl_deg: 0.0,
            tp_jd: 0.0,
            h_mag: 10.0,
            slope: 4.0,
        };
        assert!(p.is_periodic());
        let numbered = CometElements {
            designation: "0012P".into(),
            name: "12P/Pons-Brooks".into(),
            ..p.clone()
        };
        // designation may vary; name 12P/ is enough
        let named = CometElements {
            designation: "XXXX".into(),
            name: "12P/Pons-Brooks".into(),
            ..p.clone()
        };
        assert!(named.is_periodic());
        let _ = numbered;
        let long = CometElements {
            designation: "CJ42E00A".into(),
            name: "C/1942 EA (Vaisala)".into(),
            ..p
        };
        assert!(!long.is_periodic());
    }

    #[test]
    fn perihelion_window_bounds() {
        let c = CometElements {
            designation: "A".into(),
            name: "Near".into(),
            q_au: 1.2,
            e: 0.9,
            peri_deg: 0.0,
            node_deg: 0.0,
            incl_deg: 10.0,
            tp_jd: 2_460_000.0,
            h_mag: 10.0,
            slope: 4.0,
        };
        assert!(in_perihelion_window(&c, 2_460_000.0));
        assert!(in_perihelion_window(&c, 2_460_000.0 + 60.0)); // encore dans −90 j
        assert!(!in_perihelion_window(&c, 2_460_000.0 + 100.0)); // > 90 j après T
    }
}
