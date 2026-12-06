// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-05        *
// ***************************************************
//! Catalogue MPC AllCometEls.txt : historique complet, cache local et filtrage.
//!
//! `CometEls.txt` ne garde que les comètes « courantes » (le MPC retire les
//! long-période une fois trop loin). Pour revisiter NEOWISE, Hale-Bopp, etc.,
//! on utilise le fichier historique `AllCometEls.txt` (même format d'export).

use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use chrono::{TimeZone, Utc};

use crate::ephemeris;

/// Rafraîchir le fichier s'il est plus vieux que ceci.
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
/// AllCometEls ≈ 0,8 Mo aujourd'hui ; marge pour la croissance du catalogue.
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(90);

/// Miroirs ASCII uniquement (en-têtes HTTP).
const URLS: [&str; 2] = [
    "https://www.minorplanetcenter.net/iau/MPCORB/AllCometEls.txt",
    "https://minorplanetcenter.net/iau/MPCORB/AllCometEls.txt",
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
            Ok(comets) if !comets.is_empty() => CatalogStatus::Ready(apply_orbit_overrides(comets)),
            Ok(_) => CatalogStatus::Failed("catalogue comètes vide".into()),
            Err(err) => CatalogStatus::Failed(err),
        },
        Err(err) => CatalogStatus::Failed(err),
    }
}

/// Orbites JPL / SAO plus fiables pour quelques apparitions célèbres dont
/// `AllCometEls` a des T / angles faux ou H vides (West, Grande comète 1882…).
fn orbit_overrides() -> Vec<CometElements> {
    // Grande comète de septembre 1882 : AllCometEls met T≈janv. 1883 et des
    // ω/Ω incohérents (surtout B) → fragments sur des orbites « différentes ».
    // JPL/SAO : même périhélie 1882-09-17.724, q≈0.00775 UA, i≈142°, Ω≈347.65°.
    let great_1882_tp = 2_408_706.224_1;
    let great_1882_h = 1.0_f64;
    let great_1882_n = 4.0_f64;
    // Ikeya-Seki : AllCometEls met T≈nov. 1965 ; SAO/JPL = 1965-10-21.184.
    let ikeya_h = 1.0_f64;
    let ikeya_n = 4.0_f64;
    vec![
        // C/-43 K1 (César) — éléments AllCometEls (lacunaires) + H diurne.
        CometElements {
            designation: "C/56K010".into(),
            name: "C/-43 K1 (Caesar)".into(),
            q_au: 0.22,
            e: 1.00,
            peri_deg: 17.0,
            node_deg: 170.0,
            incl_deg: 110.0,
            tp_jd: jd_from_calendar(-43, 5, 24.0).expect("Caesar T"),
            h_mag: 1.0,
            slope: 4.0,
        },
        // C/1743 X1 (de Chéseaux) — T AllCometEls OK ; H pour jour.
        CometElements {
            designation: "CH43X010".into(),
            name: "C/1743 X1 (de Cheseaux)".into(),
            q_au: 0.222_209,
            e: 1.000_000,
            peri_deg: 151.485_5,
            node_deg: 49.296_6,
            incl_deg: 47.141_7,
            tp_jd: jd_from_calendar(1744, 3, 1.839_7).expect("Cheseaux T"),
            h_mag: 0.5,
            slope: 4.0,
        },
        // C/1843 D1 (Grande comète de mars) — T AllCometEls OK.
        CometElements {
            designation: "CI43D010".into(),
            name: "C/1843 D1 (Great March comet)".into(),
            q_au: 0.005_527,
            e: 0.999_914,
            peri_deg: 82.639_0,
            node_deg: 3.527_2,
            incl_deg: 144.354_8,
            tp_jd: jd_from_calendar(1843, 2, 27.910_9).expect("1843 T"),
            h_mag: 0.5,
            slope: 4.0,
        },
        // C/1910 A1 — JPL#4 ; AllCometEls a T≈1909-10-18 (faux).
        CometElements {
            designation: "CJ10A010".into(),
            name: "C/1910 A1 (Great January comet)".into(),
            q_au: 0.128_958_48,
            e: 0.999_780_10,
            peri_deg: 320.891_76,
            node_deg: 90.029_43,
            incl_deg: 138.778_02,
            tp_jd: 2_418_689.087_39, // 1910-01-17.587
            h_mag: 1.0,
            slope: 4.0,
        },
        // C/1965 S1-A (Ikeya-Seki) — SAO_2008 / JPL.
        CometElements {
            designation: "CJ65S01a".into(),
            name: "C/1965 S1-A (Ikeya-Seki)".into(),
            q_au: 0.007_786,
            e: 0.999_915,
            peri_deg: 69.048_6,
            node_deg: 346.994_7,
            incl_deg: 141.864_2,
            tp_jd: 2_439_054.683_7, // 1965-10-21.184
            h_mag: ikeya_h,
            slope: ikeya_n,
        },
        // C/1965 S1-B (Ikeya-Seki) — SAO_2008.
        CometElements {
            designation: "CJ65S01b".into(),
            name: "C/1965 S1-B (Ikeya-Seki)".into(),
            q_au: 0.007_778,
            e: 0.999_925,
            peri_deg: 69.034_3,
            node_deg: 346.981_1,
            incl_deg: 141.861_0,
            tp_jd: 2_439_054.682_9,
            h_mag: ikeya_h,
            slope: ikeya_n,
        },
        // C/1975 V1 (West) — JPL SBDB solution 2 ; M1=4.4, K1=8.25 → n=K1/2.5.
        CometElements {
            designation: "CJ75V01a".into(),
            name: "C/1975 V1 (West)".into(),
            q_au: 0.196_594_97,
            e: 1.000_016_09,
            peri_deg: 358.431_72,
            node_deg: 118.917_53,
            incl_deg: 43.074_04,
            tp_jd: 2_442_833.721_98, // 1976-02-25.222
            h_mag: 4.4,
            slope: 8.25 / 2.5,
        },
        // C/1882 R1-A — SAO_2008 / JPL.
        CometElements {
            designation: "CI82R01a".into(),
            name: "C/1882 R1-A (Great September)".into(),
            q_au: 0.007_750,
            e: 0.999_899,
            peri_deg: 69.584_3,
            node_deg: 347.656_3,
            incl_deg: 142.011_2,
            tp_jd: great_1882_tp,
            h_mag: great_1882_h,
            slope: great_1882_n,
        },
        // C/1882 R1-B — JPL solution 5.
        CometElements {
            designation: "CI82R01b".into(),
            name: "C/1882 R1-B (Great September)".into(),
            q_au: 0.007_752_63,
            e: 0.999_907_00,
            peri_deg: 69.609_13,
            node_deg: 347.685_86,
            incl_deg: 142.020_70,
            tp_jd: 2_408_706.223_99,
            h_mag: great_1882_h,
            slope: great_1882_n,
        },
        // C/1882 R1-C — SAO_2008 / JPL.
        CometElements {
            designation: "CI82R01c".into(),
            name: "C/1882 R1-C (Great September)".into(),
            q_au: 0.007_751,
            e: 0.999_915,
            peri_deg: 69.584_0,
            node_deg: 347.654_5,
            incl_deg: 142.010_5,
            tp_jd: great_1882_tp,
            h_mag: great_1882_h,
            slope: great_1882_n,
        },
        // C/1882 R1-D — SAO_2008 / JPL.
        CometElements {
            designation: "CI82R01d".into(),
            name: "C/1882 R1-D (Great September)".into(),
            q_au: 0.007_749,
            e: 0.999_920,
            peri_deg: 69.580_8,
            node_deg: 347.651_0,
            incl_deg: 142.009_3,
            tp_jd: great_1882_tp,
            h_mag: great_1882_h,
            slope: great_1882_n,
        },
    ]
}

fn apply_orbit_overrides(mut comets: Vec<CometElements>) -> Vec<CometElements> {
    for ovr in orbit_overrides() {
        if let Some(existing) = comets.iter_mut().find(|c| matches_override(c, &ovr)) {
            *existing = ovr;
        } else {
            comets.push(ovr);
        }
    }
    comets
}

fn matches_override(c: &CometElements, ovr: &CometElements) -> bool {
    if c.designation.eq_ignore_ascii_case(&ovr.designation) {
        return true;
    }
    let name = c.name.to_ascii_uppercase();
    let key = ovr.name.to_ascii_uppercase();
    // « C/1975 V1-A (West) » ↔ « C/1975 V1 (West) »
    if name.contains("C/1975 V1") && key.contains("C/1975 V1") {
        return true;
    }
    if name.contains("C/1910 A1") && key.contains("C/1910 A1") {
        return true;
    }
    if name.contains("C/1965 S1") && key.contains("C/1965 S1") {
        // A/B : matcher le même fragment via la désignation déjà testée ;
        // ici seulement si les libellés coïncident sans lettre de fragment.
        let name_frag = name.contains("-A") || name.contains("-B");
        let key_frag = key.contains("-A") || key.contains("-B");
        if !name_frag && !key_frag {
            return true;
        }
    }
    if (name.contains("C/-43") || name.contains("C/- 43")) && key.contains("C/-43") {
        return true;
    }
    if name.contains("C/1743 X1") && key.contains("C/1743 X1") {
        return true;
    }
    if name.contains("C/1843 D1") && key.contains("C/1843 D1") {
        return true;
    }
    name == key
}

/// Fragments / Kreutz SOHO : H et n du catalogue donnent des m absurdes près du Soleil
/// (jamais « visibles » à l'œil comme NEOWISE). Exclus de la carte.
pub fn is_soho_catalog_object(c: &CometElements) -> bool {
    let name = c.name.to_ascii_uppercase();
    name.contains("SOHO") || name.contains("(SOHO)")
}

fn cache_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("dubPlanetar").join("AllCometEls.txt")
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
        .set(
            "User-Agent",
            "dubPlanetar/1.0 (comet catalog; MPC AllCometEls)",
        )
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
    // AllCometEls commence par ~295 orbites antiques lacunaires (pas d'époque H/n) :
    // il faut scanner assez loin pour trouver la première ligne moderne.
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .take(500)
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
        Err("aucune comète lisible dans AllCometEls.txt".into())
    } else {
        Ok(out)
    }
}

fn looks_like_epoch_token(s: &str) -> bool {
    // YYYYMMDD (éventuellement préfixe 0 pour années < 1000).
    s.len() == 8 && s.chars().all(|c| c.is_ascii_digit())
}

fn parse_line(line: &str) -> Option<CometElements> {
    let line = line.trim_end();
    if line.len() < 40 {
        return None;
    }
    let parts: Vec<&str> = line.split_whitespace().collect();
    // desig + T(y,m,d) + q,e,ω,Ω,i  → 9 champs mini.
    if parts.len() < 9 {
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

    if !(0.0..100.0).contains(&q_au) || !(0.0..10.0).contains(&e) {
        return None;
    }

    // AllCometEls : époque et/ou H,n souvent absents sur les orbites historiques.
    // On accepte dès qu'il reste un libellé (sinon H=10, n=4 par défaut).
    let rest = &parts[9..];
    let has_epoch = rest.first().is_some_and(|t| looks_like_epoch_token(t));
    let (h_mag, slope, name_tokens) = if has_epoch {
        let after_ep = &rest[1..];
        match after_ep {
            [h, n, name @ ..] => match (h.parse::<f64>(), n.parse::<f64>()) {
                (Ok(h), Ok(n)) => (h, n, name),
                _ => (10.0, 4.0, after_ep), // H/n vides → nom juste après l'époque
            },
            _ => (10.0, 4.0, after_ep),
        }
    } else {
        match rest {
            [h, n, name @ ..] => match (h.parse::<f64>(), n.parse::<f64>()) {
                (Ok(h), Ok(n)) => (h, n, name), // époque absente, H/n présents
                // Grandes comètes historiques : éléments OK, H/n souvent absents.
                _ if !rest.is_empty() => (10.0, 4.0, rest),
                _ => return None,
            },
            name if !name.is_empty() => (10.0, 4.0, name),
            _ => return None,
        }
    };

    let tp_jd = jd_from_calendar(year, month, day)?;
    let name = format_name(name_tokens);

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
    // Retirer la référence MPC / MPEC / « 83, 64 » (CCO) en fin de ligne.
    let mut end = tokens.len();
    if end >= 2 {
        let a = tokens[end - 2];
        let b = tokens[end - 1];
        if a.starts_with("MPC") || a.starts_with("MPEC") || a.starts_with("NK") {
            end -= 2;
        } else if b.starts_with("MPC") || b.starts_with("MPEC") {
            end -= 1;
        } else if a.ends_with(',') && a[..a.len() - 1].chars().all(|c| c.is_ascii_digit()) {
            // Ex. « 83, 64 » (Catalogue of Cometary Orbits).
            if b.chars().all(|c| c.is_ascii_digit()) {
                end -= 2;
            }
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

    #[test]
    fn soho_fragments_detected_by_name() {
        let soho = CometElements {
            designation: "CK20P04b".into(),
            name: "C/2020 P4-B (SOHO)".into(),
            q_au: 0.1,
            e: 1.0,
            peri_deg: 0.0,
            node_deg: 0.0,
            incl_deg: 0.0,
            tp_jd: 2_459_000.0,
            h_mag: 0.0,
            slope: 6.0,
        };
        assert!(is_soho_catalog_object(&soho));
        let neowise = CometElements {
            designation: "CK20F030".into(),
            name: "C/2020 F3 (NEOWISE)".into(),
            ..soho.clone()
        };
        assert!(!is_soho_catalog_object(&neowise));
    }

    #[test]
    fn parse_neowise_from_allcometels_line() {
        // Ligne réelle AllCometEls.txt (époque actuelle, éléments proches 2020).
        let line = " CK20F030 2020 07 5.1107 0.293448 0.999285 37.3150 61.0673 129.1048 20251121 7.5 5.2 C/2020 F3 (NEOWISE) MPC194166";
        let c = parse_line(line).expect("NEOWISE");
        assert_eq!(c.designation, "CK20F030");
        assert!(c.name.contains("C/2020 F3"));
        assert!(c.name.contains("NEOWISE"));
        assert!((c.q_au - 0.293448).abs() < 1e-6);
        assert!((c.h_mag - 7.5).abs() < 1e-6);
        assert!(!c.name.contains("MPC"));
    }

    #[test]
    fn parse_allcometels_keeps_ancient_named_orbits() {
        let ancient = "C.53P010 -146 06 28 0.43 1.00 261 330 71 C/-146 P1 31, 257";
        let c = parse_line(ancient).expect("orbite antique nommée");
        assert!(c.name.contains("C/-146"));
        assert!((c.h_mag - 10.0).abs() < 1e-6);
        let sample = "\
 CK20F030 2020 07 5.1107 0.293448 0.999285 37.3150 61.0673 129.1048 20251121 7.5 5.2 C/2020 F3 (NEOWISE) MPC194166
C.53P010 -146 06 28 0.43 1.00 261 330 71 C/-146 P1 31, 257
0417P 2027 05 20.2465 1.566150 0.537325 142.1307 95.2746 11.3572 20251121 16.5 4.0 417P/NEOWISE MPC191632
";
        let parsed = parse_cometels(sample).expect("parse");
        assert_eq!(parsed.len(), 3);
        assert!(parsed.iter().any(|c| c.designation == "CK20F030"));
        assert!(parsed.iter().any(|c| c.designation == "0417P"));
        assert!(parsed.iter().any(|c| c.designation == "C.53P010"));
    }

    #[test]
    fn great_historical_comets_are_in_catalog_and_visible_at_peak() {
        // Lignes AllCometEls (H/n souvent absents ; T parfois faux → overrides).
        let sample = "\
    C/56K010   -43 05 24       0.22      1.00       17       170       110                            C/- 43 K1
    CH43X010  1744 03  1.8397  0.222209  1.000000  151.4855   49.2966   47.1417                       C/1743 X1                                                 34,   85
    CI43D010  1843 02 27.9109  0.005527  0.999914   82.6390    3.5272  144.3548                       C/1843 D1 (Great March comet)                            1 (1)  29
    CI82R01a  1883 01 13.8889  0.010192  0.999859   17.7557   94.1172  144.9314  20220809             C/1882 R1-A (Great September comet)                        6,   41
    CJ10A010  1909 10 18.4370  0.099368  0.999924  319.1862   89.1205  138.4022  20230225             C/1910 A1 (Great January comet)                          192,  379
    CJ65S01a  1965 11 23.8117  0.010155  0.999883    7.5258   85.8201  147.4343  20230225             C/1965 S1-A (Ikeya-Seki)                                  72, 1170
    CJ65S01b  1965 11 20.4995  0.009002  0.999908    7.2465   85.4801  144.9353  20220809             C/1965 S1-B (Ikeya-Seki)                                  72, 1170
";
        let parsed = parse_cometels(sample).expect("parse");
        assert_eq!(
            parsed.len(),
            7,
            "toutes les lignes historiques doivent parser"
        );
        let cat = apply_orbit_overrides(parsed);

        let cases: [(&str, i32, u32, f64, &str); 6] = [
            ("Caesar", -43, 5, 24.0, "C/-43"),
            ("Cheseaux", 1744, 3, 1.8, "C/1743 X1"),
            ("Great March 1843", 1843, 2, 27.9, "C/1843 D1"),
            ("Great September 1882", 1882, 9, 17.7, "C/1882 R1"),
            ("Great January 1910", 1910, 1, 17.5, "C/1910 A1"),
            ("Ikeya-Seki", 1965, 10, 21.2, "C/1965 S1"),
        ];
        for (label, y, m, d, needle) in cases {
            let jd = jd_from_calendar(y, m, d).unwrap_or_else(|| panic!("{label}: JD"));
            let hits: Vec<_> = cat
                .iter()
                .filter(|c| {
                    c.name
                        .to_ascii_uppercase()
                        .contains(&needle.to_ascii_uppercase())
                })
                .collect();
            assert!(
                !hits.is_empty(),
                "{label} absente du catalogue (needle={needle})"
            );
            let vis = crate::comet_ephemeris::filter_visible(
                &hits.iter().map(|c| (*c).clone()).collect::<Vec<_>>(),
                jd,
            );
            assert!(
                !vis.is_empty(),
                "{label} doit être visible à son pic (jd={jd}, T={:?})",
                hits.iter().map(|c| c.tp_jd).collect::<Vec<_>>()
            );
            assert!(
                vis.iter().any(|c| in_perihelion_window(c, jd)),
                "{label}: périhélie hors fenêtre après override"
            );
        }
    }

    #[test]
    fn looks_like_accepts_file_with_leading_ancient_orbits() {
        // Simule AllCometEls : beaucoup de lignes antiques avant la 1ʳᵉ moderne (~l.296).
        let mut text = String::new();
        for _ in 0..300 {
            text.push_str("C.53P010 -146 06 28 0.43 1.00 261 330 71 C/-146 P1 31, 257\n");
        }
        text.push_str(
            " DI84O010 1884 08 16.643 1.27959 0.98395 314.852 256.898 5.471 20251121 9.0 4.0 D/1884 O1 (Barnard) MPC194071\n",
        );
        assert!(looks_like_cometels(&text));
        assert!(!looks_like_cometels("not a catalog\n<html>error</html>\n"));
    }

    #[test]
    fn parse_west_line_missing_hn() {
        let line = "    CJ75V01a  1976 01 18.0585  0.198669  0.999969  358.2406  119.2099   41.8899  20230225             C/1975 V1-A (West)                                        83,   64";
        let c = parse_line(line).expect("West sans H/n");
        assert_eq!(c.designation, "CJ75V01a");
        assert!(c.name.contains("C/1975 V1"), "name={}", c.name);
        assert!(c.name.contains("West"));
        assert!(!c.name.contains("83"));
        assert!((c.h_mag - 10.0).abs() < 1e-6);
        assert!((c.slope - 4.0).abs() < 1e-6);
    }

    #[test]
    fn override_replaces_west_with_jpl_elements() {
        let line = "    CJ75V01a  1976 01 18.0585  0.198669  0.999969  358.2406  119.2099   41.8899  20230225             C/1975 V1-A (West)                                        83,   64";
        let parsed = parse_cometels(line).expect("parse");
        let merged = apply_orbit_overrides(parsed);
        let west = merged
            .iter()
            .find(|c| c.designation == "CJ75V01a")
            .expect("West");
        assert_eq!(west.name, "C/1975 V1 (West)");
        // Périhélie JPL ≈ 1976-02-25, pas le T AllCometEls (18 jan).
        assert!(
            (west.tp_jd - 2_442_833.72).abs() < 0.05,
            "tp_jd={}",
            west.tp_jd
        );
        assert!((west.h_mag - 4.4).abs() < 1e-6);
    }

    #[test]
    fn override_fixes_great_september_1882_fragments() {
        // Lignes AllCometEls (T janv. 1883 + angles faux, surtout B).
        let sample = "\
    CI82R01a  1883 01 13.8889  0.010192  0.999859   17.7557   94.1172  144.9314  20220809             C/1882 R1-A (Great September comet)                        6,   41
    CI82R01b  1883 01 23.6894  0.012272  0.999844   96.7716   20.1955  148.4568  20230225             C/1882 R1-B (Great September comet)                      209,   20
    CI82R01c  1883 01  9.8150  0.010348  0.999879   18.8924   95.0653  144.9044  20220809             C/1882 R1-C (Great September comet)                        6,   37
    CI82R01d  1883 01  8.7359  0.010390  0.999885   19.2033   95.3240  144.8953  20220809             C/1882 R1-D (Great September comet)                        6,   40
";
        let parsed = parse_cometels(sample).expect("parse");
        assert_eq!(parsed.len(), 4);
        let merged = apply_orbit_overrides(parsed);
        let frags: Vec<_> = merged
            .iter()
            .filter(|c| c.designation.to_ascii_lowercase().starts_with("ci82r01"))
            .collect();
        assert_eq!(frags.len(), 4);
        for f in &frags {
            // Périhélie commun ≈ 17 sept. 1882, pas janvier 1883.
            assert!(
                (f.tp_jd - 2_408_706.224).abs() < 0.02,
                "{} tp={}",
                f.designation,
                f.tp_jd
            );
            assert!(f.q_au < 0.01, "{} q={}", f.designation, f.q_au);
            assert!(
                (f.node_deg - 347.65).abs() < 0.1,
                "{} Ω={}",
                f.designation,
                f.node_deg
            );
            assert!(
                (f.incl_deg - 142.01).abs() < 0.05,
                "{} i={}",
                f.designation,
                f.incl_deg
            );
        }
        // Les fragments restent proches (pas des orbites disjointes).
        let nodes: Vec<f64> = frags.iter().map(|c| c.node_deg).collect();
        let n_min = nodes.iter().cloned().fold(f64::INFINITY, f64::min);
        let n_max = nodes.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        assert!(n_max - n_min < 0.1, "Ω span={}", n_max - n_min);
    }
}
