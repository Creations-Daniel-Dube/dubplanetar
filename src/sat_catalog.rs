// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-12        *
// ***************************************************
//! Catalogue CelesTrak (OMM JSON) : cache local, rang visuel, sous-ensemble.
//!
//! Le fichier entier reste en mémoire. Le curseur de quantité n'en propage
//! qu'une tranche répartie sur les plans orbitaux.

use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use chrono::Utc;
use serde::Deserialize;

/// Identifiant NORAD de l'ISS (Zarya). Toujours gardée si elle passe le filtre.
pub const ISS_NORAD: u64 = 25_544;

const MAX_AGE: Duration = Duration::from_secs(12 * 3600);
const EPOCH_STALE: Duration = Duration::from_secs(7 * 24 * 3600);
/// Au-delà, la réponse est refusée (JSON tronqué).
const MAX_BYTES: u64 = 80 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
const MU_KM3_S2: f64 = 398_600.4418;
const EARTH_RADIUS_KM: f64 = 6_378.137;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectClass {
    Payload,
    RocketBody,
    Debris,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RcsSize {
    Large,
    Medium,
    Small,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constellation {
    Starlink,
    OneWeb,
    Gps,
    Glonass,
    Galileo,
    Beidou,
    Stations,
}

impl Constellation {
    pub fn label(self) -> &'static str {
        match self {
            Constellation::Starlink => "Starlink",
            Constellation::OneWeb => "OneWeb",
            Constellation::Gps => "GPS",
            Constellation::Glonass => "GLONASS",
            Constellation::Galileo => "Galileo",
            Constellation::Beidou => "BeiDou",
            Constellation::Stations => "Stations",
        }
    }

    pub const ALL: [Constellation; 7] = [
        Constellation::Starlink,
        Constellation::OneWeb,
        Constellation::Gps,
        Constellation::Glonass,
        Constellation::Galileo,
        Constellation::Beidou,
        Constellation::Stations,
    ];
}

/// Actifs, une constellation (sous-ensemble des actifs), ou actifs + analyste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Active,
    Constellation(Constellation),
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpGroup {
    Active,
    Analyst,
}

impl GpGroup {
    fn query(self) -> &'static str {
        match self {
            GpGroup::Active => "active",
            GpGroup::Analyst => "analyst",
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            GpGroup::Active => "active.json",
            GpGroup::Analyst => "analyst.json",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SatRecord {
    pub elements: sgp4::Elements,
    pub constants: sgp4::Constants,
    pub class: ObjectClass,
    pub rcs: RcsSize,
    pub station: bool,
    pub constellation: Option<Constellation>,
    pub peri_km: f64,
    pub apo_km: f64,
    pub rank: u8,
}

impl SatRecord {
    pub fn norad_id(&self) -> u64 {
        self.elements.norad_id
    }

    pub fn name(&self) -> &str {
        self.elements
            .object_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("objet")
    }

    pub fn kind_label(&self) -> &'static str {
        if self.station {
            "Station"
        } else {
            match self.class {
                ObjectClass::Payload => "Charge utile",
                ObjectClass::RocketBody => "Étage",
                ObjectClass::Debris => "Débris",
                ObjectClass::Unknown => "Objet",
            }
        }
    }
}

/// Rang visuel : 0 = le plus « brillant » (affiché en premier quand on densifie).
pub fn visual_rank(station: bool, class: ObjectClass, rcs: RcsSize) -> u8 {
    if station {
        return 0;
    }
    match (class, rcs) {
        (ObjectClass::Payload, RcsSize::Large) => 1,
        (ObjectClass::Payload, RcsSize::Medium) => 2,
        (ObjectClass::Payload, RcsSize::Small) => 3,
        (ObjectClass::Payload, RcsSize::Unknown) => 4,
        (ObjectClass::RocketBody, _) => 5,
        (ObjectClass::Debris, RcsSize::Large) => 6,
        (ObjectClass::Debris, RcsSize::Medium) => 7,
        (ObjectClass::Debris, RcsSize::Small) | (ObjectClass::Debris, RcsSize::Unknown) => 8,
        _ => 9,
    }
}

fn sort_key(rec: &SatRecord) -> (u8, u32, u64) {
    let raan = (rec.elements.right_ascension.rem_euclid(360.0) * 1_000.0).round() as u32;
    (rec.rank, raan, rec.norad_id())
}

#[derive(Clone, Copy, Debug)]
pub struct SatRef {
    pub analyst: bool,
    pub index: u32,
}

pub fn record<'a>(
    active: &'a [SatRecord],
    analyst: &'a [SatRecord],
    refer: SatRef,
) -> Option<&'a SatRecord> {
    if refer.analyst {
        analyst.get(refer.index as usize)
    } else {
        active.get(refer.index as usize)
    }
}

pub fn accepts(rec: &SatRecord, mode: ViewMode) -> bool {
    match mode {
        ViewMode::Active | ViewMode::Full => true,
        ViewMode::Constellation(kind) => rec.constellation == Some(kind),
    }
}

pub struct Selection {
    pub refs: Vec<SatRef>,
    /// Taille du filtre avant le curseur.
    pub matched: usize,
}

/// Indices répartis. `limit >= len` renvoie tout le catalogue filtré.
pub fn even_stride(len: usize, limit: usize) -> Vec<usize> {
    if len == 0 || limit == 0 {
        return Vec::new();
    }
    if limit >= len {
        return (0..len).collect();
    }
    (0..limit).map(|i| (i * len) / limit).collect()
}

/// Comme [`even_stride`], en forçant des indices (ISS, objet cliqué) à rester.
pub fn stride_with_forced(len: usize, limit: usize, forced: &[usize]) -> Vec<usize> {
    if len == 0 || limit == 0 {
        return Vec::new();
    }
    let limit = limit.min(len);
    let mut picked = even_stride(len, limit);
    let mut need: Vec<usize> = forced.iter().copied().filter(|i| *i < len).collect();
    need.sort_unstable();
    need.dedup();
    for forced_index in need {
        if picked.contains(&forced_index) {
            continue;
        }
        if picked.len() < limit {
            picked.push(forced_index);
            continue;
        }
        if let Some(pos) = picked.iter().rposition(|i| !forced.contains(i)) {
            picked[pos] = forced_index;
        }
    }
    picked
}

pub fn select_refs(
    active: &[SatRecord],
    analyst: &[SatRecord],
    mode: ViewMode,
    limit: usize,
    forced_norad: &[u64],
) -> Selection {
    let matched = match mode {
        ViewMode::Full => match_full(active, analyst),
        ViewMode::Active => match_active_all(active),
        ViewMode::Constellation(_) => match_filtered(active, mode),
    };
    let forced_pos: Vec<usize> = forced_norad
        .iter()
        .filter_map(|id| {
            matched.iter().position(|refer| {
                record(active, analyst, *refer).is_some_and(|rec| rec.norad_id() == *id)
            })
        })
        .collect();
    let idxs = stride_with_forced(matched.len(), limit, &forced_pos);
    let refs = idxs.into_iter().map(|i| matched[i]).collect();
    Selection {
        refs,
        matched: matched.len(),
    }
}

fn match_active_all(active: &[SatRecord]) -> Vec<SatRef> {
    (0..active.len())
        .map(|index| SatRef {
            analyst: false,
            index: index as u32,
        })
        .collect()
}

fn match_filtered(active: &[SatRecord], mode: ViewMode) -> Vec<SatRef> {
    active
        .iter()
        .enumerate()
        .filter(|(_, rec)| accepts(rec, mode))
        .map(|(index, _)| SatRef {
            analyst: false,
            index: index as u32,
        })
        .collect()
}

fn match_full(active: &[SatRecord], analyst: &[SatRecord]) -> Vec<SatRef> {
    let have: HashSet<u64> = active.iter().map(SatRecord::norad_id).collect();
    let mut out = Vec::with_capacity(active.len() + analyst.len());
    let mut i = 0;
    let mut j = 0;
    while i < active.len() || j < analyst.len() {
        let take_active = if i >= active.len() {
            false
        } else if j >= analyst.len() {
            true
        } else {
            sort_key(&active[i]) <= sort_key(&analyst[j])
        };
        if take_active {
            out.push(SatRef {
                analyst: false,
                index: i as u32,
            });
            i += 1;
        } else {
            if !have.contains(&analyst[j].norad_id()) {
                out.push(SatRef {
                    analyst: true,
                    index: j as u32,
                });
            }
            j += 1;
        }
    }
    out
}

#[derive(Clone)]
struct GroupData {
    records: Arc<Vec<SatRecord>>,
    fetched_at: SystemTime,
    stale_epoch: bool,
}

enum Slot {
    Empty,
    Ready(GroupData),
    Failed {
        message: String,
        stale: Option<GroupData>,
    },
}

struct StoreInner {
    active: Slot,
    analyst: Slot,
    inflight: Option<GpGroup>,
}

impl StoreInner {
    fn slot(&self, group: GpGroup) -> &Slot {
        match group {
            GpGroup::Active => &self.active,
            GpGroup::Analyst => &self.analyst,
        }
    }

    fn slot_mut(&mut self, group: GpGroup) -> &mut Slot {
        match group {
            GpGroup::Active => &mut self.active,
            GpGroup::Analyst => &mut self.analyst,
        }
    }
}

#[derive(Clone)]
pub struct SatStore {
    inner: Arc<Mutex<StoreInner>>,
}

pub struct Snapshot {
    pub active: Arc<Vec<SatRecord>>,
    pub analyst: Arc<Vec<SatRecord>>,
    pub loading_active: bool,
    pub loading_analyst: bool,
    pub active_error: Option<String>,
    pub analyst_error: Option<String>,
    pub active_at: Option<SystemTime>,
    pub analyst_at: Option<SystemTime>,
    pub active_stale_epoch: bool,
    pub analyst_stale_epoch: bool,
}

impl SatStore {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(StoreInner {
                active: Slot::Empty,
                analyst: Slot::Empty,
                inflight: None,
            })),
        }
    }

    /// Un seul groupe à la fois. `force` ignore les 12 h de cache.
    pub fn ensure(&self, group: GpGroup, force: bool) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if guard.inflight.is_some() {
            return;
        }
        let should = if force {
            true
        } else {
            match guard.slot(group) {
                Slot::Empty => true,
                Slot::Ready(data) => file_age(data.fetched_at) > MAX_AGE,
                Slot::Failed { .. } => false,
            }
        };
        if !should {
            return;
        }
        guard.inflight = Some(group);
        drop(guard);
        let store = self.clone();
        std::thread::spawn(move || {
            let result = load_group(group, force);
            store.finish(group, result);
        });
    }

    pub fn snapshot(&self) -> Snapshot {
        let guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let (active, active_error, active_at, active_stale) = slot_view(&guard.active);
        let (analyst, analyst_error, analyst_at, analyst_stale) = slot_view(&guard.analyst);
        Snapshot {
            active,
            analyst,
            loading_active: guard.inflight == Some(GpGroup::Active),
            loading_analyst: guard.inflight == Some(GpGroup::Analyst),
            active_error,
            analyst_error,
            active_at,
            analyst_at,
            active_stale_epoch: active_stale,
            analyst_stale_epoch: analyst_stale,
        }
    }

    fn finish(&self, group: GpGroup, result: Result<GroupData, String>) {
        let mut guard = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if guard.inflight == Some(group) {
            guard.inflight = None;
        }
        let slot = guard.slot_mut(group);
        match result {
            Ok(data) => *slot = Slot::Ready(data),
            Err(message) => {
                let stale = match slot {
                    Slot::Ready(data) => Some(data.clone()),
                    Slot::Failed { stale, .. } => stale.clone(),
                    Slot::Empty => None,
                };
                *slot = Slot::Failed { message, stale };
            }
        }
    }
}

fn slot_view(slot: &Slot) -> (Arc<Vec<SatRecord>>, Option<String>, Option<SystemTime>, bool) {
    match slot {
        Slot::Empty => (Arc::new(Vec::new()), None, None, false),
        Slot::Ready(data) => (
            Arc::clone(&data.records),
            None,
            Some(data.fetched_at),
            data.stale_epoch,
        ),
        Slot::Failed { message, stale } => {
            if let Some(data) = stale {
                (
                    Arc::clone(&data.records),
                    Some(message.clone()),
                    Some(data.fetched_at),
                    data.stale_epoch,
                )
            } else {
                (Arc::new(Vec::new()), Some(message.clone()), None, false)
            }
        }
    }
}

fn file_age(at: SystemTime) -> Duration {
    SystemTime::now().duration_since(at).unwrap_or(Duration::ZERO)
}

pub fn format_count(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn format_cache_age(at: SystemTime) -> String {
    let secs = file_age(at).as_secs();
    if secs < 90 {
        "à l'instant".to_owned()
    } else if secs < 3_600 {
        format!("{} min", secs / 60)
    } else if secs < 48 * 3_600 {
        format!("{} h", secs / 3_600)
    } else {
        format!("{} j", secs / 86_400)
    }
}

fn cache_path(group: GpGroup) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("dubPlanetar")
        .join("celestrak")
        .join(group.file_name())
}

fn file_is_fresh(path: &std::path::Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    file_age(modified) <= MAX_AGE
}

fn load_group(group: GpGroup, force: bool) -> Result<GroupData, String> {
    let path = cache_path(group);
    let cached = std::fs::read(&path).ok();
    let fresh = !force && file_is_fresh(&path);
    let bytes = if fresh {
        cached.ok_or_else(|| "fichier introuvable".to_owned())?
    } else {
        match download_group(group) {
            Ok(bytes) => {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(&path, &bytes);
                bytes
            }
            Err(err) => cached.ok_or(err)?,
        }
    };
    let records = parse_omm_json(&bytes)?;
    let fetched_at = std::fs::metadata(&path)
        .and_then(|meta| meta.modified())
        .unwrap_or_else(|_| SystemTime::now());
    let stale_epoch = epoch_is_stale(&records);
    Ok(GroupData {
        records: Arc::new(records),
        fetched_at,
        stale_epoch,
    })
}

fn download_group(group: GpGroup) -> Result<Vec<u8>, String> {
    let response = ureq::get("https://celestrak.org/NORAD/elements/gp.php")
        .timeout(DOWNLOAD_TIMEOUT)
        .set(
            "User-Agent",
            "dubPlanetar/1.5 (Earth-Moon GP elements; cache 12h)",
        )
        .query("GROUP", group.query())
        .query("FORMAT", "json")
        .call()
        .map_err(simplify_ureq_err)?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("lecture : {err}"))?;
    if bytes.is_empty() {
        return Err("réponse vide".into());
    }
    if bytes.len() as u64 >= MAX_BYTES {
        return Err("réponse trop volumineuse".into());
    }
    if !bytes
        .iter()
        .find(|b| !b.is_ascii_whitespace())
        .is_some_and(|b| *b == b'[')
    {
        return Err("contenu invalide".into());
    }
    Ok(bytes)
}

fn simplify_ureq_err(err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, _) => format!("HTTP {code}"),
        other => {
            let text = other.to_string();
            if text.contains("timed out") || text.contains("Timeout") {
                "délai dépassé".into()
            } else {
                text
            }
        }
    }
}

fn epoch_is_stale(records: &[SatRecord]) -> bool {
    let Some(newest) = records.iter().map(|rec| rec.elements.datetime).max() else {
        return false;
    };
    Utc::now()
        .signed_duration_since(newest.and_utc())
        .to_std()
        .map(|age| age > EPOCH_STALE)
        .unwrap_or(false)
}

#[derive(Deserialize)]
struct GpRow {
    #[serde(flatten)]
    elements: sgp4::Elements,
    #[serde(default, rename = "OBJECT_TYPE")]
    object_type: Option<String>,
    #[serde(default, rename = "RCS_SIZE")]
    rcs_size: Option<String>,
    #[serde(default, rename = "PERIAPSIS")]
    periapsis: Option<f64>,
    #[serde(default, rename = "APOAPSIS")]
    apoapsis: Option<f64>,
}

pub fn parse_omm_json(bytes: &[u8]) -> Result<Vec<SatRecord>, String> {
    let rows: Vec<GpRow> =
        serde_json::from_slice(bytes).map_err(|err| format!("JSON : {err}"))?;
    if rows.is_empty() {
        return Err("catalogue vide".into());
    }
    let mut records = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(record) = record_from_row(row) else {
            continue;
        };
        records.push(record);
    }
    if records.is_empty() {
        return Err("aucun élément orbital utilisable".into());
    }
    records.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
    Ok(records)
}

fn record_from_row(row: GpRow) -> Option<SatRecord> {
    let constants = sgp4::Constants::from_elements(&row.elements).ok()?;
    if !row.elements.mean_motion.is_finite() || row.elements.mean_motion <= 0.0 {
        return None;
    }
    let name = row.elements.object_name.as_deref().unwrap_or("");
    let class = parse_class(row.object_type.as_deref().unwrap_or(""));
    let rcs = parse_rcs(row.rcs_size.as_deref().unwrap_or(""));
    let station = is_station_name(name);
    let constellation = constellation_of(name, station);
    let (peri_km, apo_km) = peri_apo(&row.elements, row.periapsis, row.apoapsis);
    let rank = visual_rank(station, class, rcs);
    Some(SatRecord {
        elements: row.elements,
        constants,
        class,
        rcs,
        station,
        constellation,
        peri_km,
        apo_km,
        rank,
    })
}

fn parse_class(raw: &str) -> ObjectClass {
    match raw.trim().to_ascii_uppercase().as_str() {
        "PAY" => ObjectClass::Payload,
        "R/B" => ObjectClass::RocketBody,
        "DEB" => ObjectClass::Debris,
        _ => ObjectClass::Unknown,
    }
}

fn parse_rcs(raw: &str) -> RcsSize {
    match raw.trim().to_ascii_uppercase().as_str() {
        "LARGE" => RcsSize::Large,
        "MEDIUM" => RcsSize::Medium,
        "SMALL" => RcsSize::Small,
        _ => RcsSize::Unknown,
    }
}

fn is_station_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.contains("ISS")
        || upper.contains("ZARYA")
        || upper.contains("TIANGONG")
        || upper.contains("TIANHE")
        || upper.contains("WENTIAN")
        || upper.contains("MENGTIAN")
}

fn constellation_of(name: &str, station: bool) -> Option<Constellation> {
    if station {
        return Some(Constellation::Stations);
    }
    let upper = name.to_ascii_uppercase();
    if upper.starts_with("STARLINK") {
        Some(Constellation::Starlink)
    } else if upper.starts_with("ONEWEB") {
        Some(Constellation::OneWeb)
    } else if upper.starts_with("GPS") || upper.contains("NAVSTAR") {
        Some(Constellation::Gps)
    } else if upper.contains("GLONASS") {
        Some(Constellation::Glonass)
    } else if upper.contains("GALILEO") {
        Some(Constellation::Galileo)
    } else if upper.starts_with("BEIDOU") {
        Some(Constellation::Beidou)
    } else {
        None
    }
}

fn peri_apo(elements: &sgp4::Elements, peri: Option<f64>, apo: Option<f64>) -> (f64, f64) {
    if let (Some(peri), Some(apo)) = (peri, apo) {
        if peri.is_finite() && apo.is_finite() {
            return (peri, apo);
        }
    }
    let n = elements.mean_motion * std::f64::consts::TAU / 86_400.0;
    if n <= 0.0 {
        return (0.0, 0.0);
    }
    let axis = (MU_KM3_S2 / (n * n)).cbrt();
    let ecc = elements.eccentricity.clamp(0.0, 0.99);
    (
        axis * (1.0 - ecc) - EARTH_RADIUS_KM,
        axis * (1.0 + ecc) - EARTH_RADIUS_KM,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn omm(name: &str, norad: u64, raan: f64, kind: &str, rcs: &str) -> String {
        format!(
            r#"{{
                "OBJECT_NAME": "{name}",
                "OBJECT_ID": "1998-067A",
                "EPOCH": "2020-07-12T01:19:07.402656",
                "MEAN_MOTION": 15.49560532,
                "ECCENTRICITY": 0.0001771,
                "INCLINATION": 51.6435,
                "RA_OF_ASC_NODE": {raan},
                "ARG_OF_PERICENTER": 44.9625,
                "MEAN_ANOMALY": 5.1087,
                "EPHEMERIS_TYPE": 0,
                "CLASSIFICATION_TYPE": "U",
                "NORAD_CAT_ID": {norad},
                "ELEMENT_SET_NO": 999,
                "REV_AT_EPOCH": 23587,
                "BSTAR": 0.0049645,
                "MEAN_MOTION_DOT": 0.00289036,
                "MEAN_MOTION_DDOT": 0,
                "OBJECT_TYPE": "{kind}",
                "RCS_SIZE": "{rcs}"
            }}"#
        )
    }

    #[test]
    fn rank_orders_station_before_debris_despite_raan() {
        let json = format!(
            "[{},{},{}]",
            omm("DEB SMALL", 100_255, 1.0, "DEB", "SMALL"),
            omm("FREGAT R/B", 40_000, 2.0, "R/B", "MEDIUM"),
            omm("ISS (ZARYA)", 25_544, 300.0, "PAY", "LARGE"),
        );
        let records = parse_omm_json(json.as_bytes()).expect("parse");
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].norad_id(), 25_544);
        assert!(records[0].station);
        assert_eq!(records[0].rank, 0);
        assert_eq!(records[1].class, ObjectClass::RocketBody);
        assert_eq!(records[2].norad_id(), 100_255);
        assert_eq!(records[2].class, ObjectClass::Debris);
        assert!(records[2].rank > records[1].rank);
    }

    #[test]
    fn norad_above_five_digits_parses() {
        let json = format!("[{}]", omm("OBJECT 100255", 100_255, 10.0, "DEB", "SMALL"));
        let records = parse_omm_json(json.as_bytes()).expect("parse");
        assert_eq!(records[0].norad_id(), 100_255);
    }

    #[test]
    fn stride_spreads_across_the_list() {
        let picked = even_stride(100, 4);
        assert_eq!(picked, vec![0, 25, 50, 75]);
        assert!(*picked.last().unwrap() > 50);
        assert_eq!(even_stride(5, 8), vec![0, 1, 2, 3, 4]);
        assert!(even_stride(0, 4).is_empty());
    }

    #[test]
    fn forced_index_replaces_a_stride_slot() {
        let picked = stride_with_forced(10, 4, &[9]);
        assert_eq!(picked.len(), 4);
        assert!(picked.contains(&9));
        assert_eq!(even_stride(10, 4), vec![0, 2, 5, 7]);
    }

    #[test]
    fn constellation_names() {
        let json = format!(
            "[{},{},{}]",
            omm("STARLINK-1008", 44_735, 12.0, "PAY", "SMALL"),
            omm("NAVSTAR 81 (USA 319)", 48_852, 40.0, "PAY", "LARGE"),
            omm("ISS (ZARYA)", 25_544, 80.0, "PAY", "LARGE"),
        );
        let records = parse_omm_json(json.as_bytes()).expect("parse");
        let starlink = records
            .iter()
            .find(|rec| rec.norad_id() == 44_735)
            .unwrap();
        assert_eq!(starlink.constellation, Some(Constellation::Starlink));
        let gps = records
            .iter()
            .find(|rec| rec.norad_id() == 48_852)
            .unwrap();
        assert_eq!(gps.constellation, Some(Constellation::Gps));
        let mode = ViewMode::Constellation(Constellation::Starlink);
        let selection = select_refs(&records, &[], mode, 10, &[]);
        assert_eq!(selection.matched, 1);
        assert_eq!(selection.refs.len(), 1);
    }
}
