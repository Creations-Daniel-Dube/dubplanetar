// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-05        *
// ***************************************************
//! Images SDO (filtres) : téléchargement, disque seul, cache local.
//!
//! Le JPEG quick-look place le Soleil au centre et une légende dans la marge
//! noire. En lumière visible et magnétosphère, on ne garde que le disque :
//! le rayon est la dernière distance où la médiane angulaire reste claire.
//! En hydrogène alpha, le cadre SDO entier est conservé. Corona Hole vient de
//! GOES/SUVI 195, dont le champ englobe la couronne que le capteur AIA coupe.
//! Seule la légende grise du bas est effacée.

use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use image::{Rgba, RgbaImage};

const VISIBLE_URLS: [&str; 2] = [
    "https://sdo.gsfc.nasa.gov/assets/img/latest/latest_2048_HMIIC.jpg",
    "https://sdo.gsfc.nasa.gov/assets/img/latest/latest_1024_HMIIC.jpg",
];
const HYDROGEN_ALPHA_URLS: [&str; 1] =
    ["https://sdo.gsfc.nasa.gov/assets/img/latest/latest_1024_0304.jpg"];
const CORONA_HOLE_URLS: [&str; 2] = [
    // SUVI voit plus large que le capteur AIA : la couronne gauche n'est plus coupée.
    "https://services.swpc.noaa.gov/images/animations/suvi/primary/195/latest.png",
    "https://sdo.gsfc.nasa.gov/assets/img/latest/latest_1024_0193.jpg",
];
const MAGNETOSPHERE_URLS: [&str; 1] =
    ["https://sdo.gsfc.nasa.gov/assets/img/latest/latest_1024_HMIBC.jpg"];
/// Médiane du canal le plus fort, sous ce seuil le fond est considéré noir.
const LIMB_THRESHOLD: u8 = 18;
const RAYS: usize = 48;
const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// Filtre d'image SDO affiché dans la fenêtre Soleil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SunFilter {
    VisibleLight,
    HydrogenAlpha,
    CoronaHole,
    Magnetosphere,
}

impl SunFilter {
    pub const ALL: [Self; 4] = [
        Self::VisibleLight,
        Self::HydrogenAlpha,
        Self::CoronaHole,
        Self::Magnetosphere,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::VisibleLight => "Lumière visible",
            Self::HydrogenAlpha => "Type Hydrogène Alpha",
            Self::CoronaHole => "Corona Hole",
            Self::Magnetosphere => "Magnétosphère",
        }
    }

    pub fn status_live(self) -> &'static str {
        match self {
            Self::VisibleLight => "Image SDO/HMI continuum.",
            Self::HydrogenAlpha => "Image SDO AIA 304 (Hydrogène Alpha).",
            Self::CoronaHole => "Image GOES/SUVI 195 (Corona Hole).",
            Self::Magnetosphere => "Image SDO/HMI magnétogramme (HMIBC).",
        }
    }

    pub fn status_cached(self) -> &'static str {
        match self {
            Self::VisibleLight => "Dernière image SDO continuum enregistrée.",
            Self::HydrogenAlpha => "Dernière image SDO AIA 304 enregistrée.",
            Self::CoronaHole => "Dernière image SUVI 195 enregistrée.",
            Self::Magnetosphere => "Dernière image SDO HMIBC enregistrée.",
        }
    }

    fn urls(self) -> &'static [&'static str] {
        match self {
            Self::VisibleLight => &VISIBLE_URLS,
            Self::HydrogenAlpha => &HYDROGEN_ALPHA_URLS,
            Self::CoronaHole => &CORONA_HOLE_URLS,
            Self::Magnetosphere => &MAGNETOSPHERE_URLS,
        }
    }

    /// Hydrogène alpha et Corona Hole gardent la couronne hors du limbe.
    fn keeps_corona(self) -> bool {
        matches!(self, Self::HydrogenAlpha | Self::CoronaHole)
    }

    fn cache_file(self) -> &'static str {
        match self {
            // Conserve le nom historique pour réutiliser le cache déjà présent.
            Self::VisibleLight => "sun_hmi.png",
            Self::HydrogenAlpha => "sun_0304.png",
            Self::CoronaHole => "sun_0193.png",
            Self::Magnetosphere => "sun_hmibc.png",
        }
    }
}

pub enum Acquired {
    Live(RgbaImage),
    Cached(RgbaImage),
    Missing(String),
}

/// Télécharge la dernière image du filtre. Sans réseau, relit le cache local.
pub fn acquire(filter: SunFilter) -> Acquired {
    match fetch_latest(filter) {
        Ok(image) => {
            let _ = save_cache(filter, &image);
            Acquired::Live(image)
        }
        Err(err) => load_cache(filter)
            .map(Acquired::Cached)
            .unwrap_or(Acquired::Missing(err)),
    }
}

fn fetch_latest(filter: SunFilter) -> Result<RgbaImage, String> {
    let mut last_err = String::from("téléchargement impossible");
    for url in filter.urls() {
        match download(url) {
            Ok(bytes) => match decode_and_isolate(&bytes, filter) {
                Some(image) => return Ok(image),
                None => last_err = format!("disque introuvable ({url})"),
            },
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let response = ureq::get(url)
        .timeout(Duration::from_secs(20))
        .set("User-Agent", "dubPlanetar (affichage du Soleil)")
        .call()
        .map_err(|err| format!("{url} : {err}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("{url} : {err}"))?;
    if bytes.is_empty() {
        return Err(format!("{url} : réponse vide"));
    }
    Ok(bytes)
}

fn decode_and_isolate(bytes: &[u8], filter: SunFilter) -> Option<RgbaImage> {
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    if filter.keeps_corona() {
        Some(erase_caption(image))
    } else {
        isolate_disk(&image)
    }
}

/// Cadre entier : la couronne et les protubérances restent, seule la légende part.
fn erase_caption(mut image: RgbaImage) -> RgbaImage {
    let height = image.height();
    for y in 0..height {
        for x in 0..image.width() {
            let px = image.get_pixel_mut(x, y);
            if is_neutral_caption(px, y, height) {
                *px = Rgba([0, 0, 0, 255]);
            }
        }
    }
    image
}

pub fn cache_path(filter: SunFilter) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("dubPlanetar").join(filter.cache_file())
}

fn save_cache(filter: SunFilter, image: &RgbaImage) -> Result<(), String> {
    let path = cache_path(filter);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
    }
    image.save(&path).map_err(|err| err.to_string())
}

fn load_cache(filter: SunFilter) -> Option<RgbaImage> {
    image::open(cache_path(filter))
        .ok()
        .map(|img| img.to_rgba8())
}

/// Carré du disque solaire. L'alpha vaut 0 en dehors du cercle.
pub fn isolate_disk(source: &RgbaImage) -> Option<RgbaImage> {
    let (w, h) = source.dimensions();
    if w < 32 || h < 32 {
        return None;
    }
    let center_x = (f64::from(w) - 1.0) / 2.0;
    let center_y = (f64::from(h) - 1.0) / 2.0;
    let radius = disk_radius(source, center_x, center_y)?;
    let side = (radius * 2.0).round().max(1.0) as u32;
    let mut out = RgbaImage::new(side, side);
    let r2 = radius * radius;
    for y in 0..side {
        for x in 0..side {
            let src_x = center_x + (f64::from(x) + 0.5 - radius);
            let src_y = center_y + (f64::from(y) + 0.5 - radius);
            let dx = src_x - center_x;
            let dy = src_y - center_y;
            if dx * dx + dy * dy > r2 {
                continue;
            }
            let ix = src_x.floor() as i32;
            let iy = src_y.floor() as i32;
            if ix < 0 || iy < 0 || ix >= w as i32 || iy >= h as i32 {
                continue;
            }
            let mut px = *source.get_pixel(ix as u32, iy as u32);
            if is_caption(&px, iy as u32, h) {
                continue;
            }
            px.0[3] = 255;
            out.put_pixel(x, y, px);
        }
    }
    Some(out)
}

/// Dernier rayon où la médiane sur `RAYS` directions reste au-dessus du fond.
///
/// Les quick-look SDO sont centrés. Une médiane angulaire ignore un trou
/// coronal, un filament, ou la légende, qui ne couvrent qu'une fraction des rayons.
fn disk_radius(source: &RgbaImage, center_x: f64, center_y: f64) -> Option<f64> {
    let (w, h) = source.dimensions();
    let max_r = center_x
        .min(center_y)
        .min(f64::from(w - 1) - center_x)
        .min(f64::from(h - 1) - center_y);
    if max_r < 16.0 {
        return None;
    }
    let mut last = None;
    let mut r = 0.0;
    while r <= max_r {
        let mut samples = [0u8; RAYS];
        for i in 0..RAYS {
            let angle = (i as f64) * std::f64::consts::TAU / (RAYS as f64);
            let x = (center_x + r * angle.cos()).round();
            let y = (center_y + r * angle.sin()).round();
            if x >= 0.0 && y >= 0.0 && x < f64::from(w) && y < f64::from(h) {
                samples[i] = signal(source.get_pixel(x as u32, y as u32));
            }
        }
        samples.sort_unstable();
        if samples[RAYS / 2] >= LIMB_THRESHOLD {
            last = Some(r);
        }
        r += 1.0;
    }
    let radius = last?;
    if radius < 16.0 { None } else { Some(radius) }
}

/// Canal le plus fort : l'hydrogène alpha est rouge, une luma verte le sous-estime.
fn signal(pixel: &Rgba<u8>) -> u8 {
    let [r, g, b, _] = pixel.0;
    r.max(g).max(b)
}

/// Légende grise ou blanche en bas du cadre, y compris le halo pâle du texte.
///
/// La couronne est colorée : un écart entre canaux la laisse en place.
fn is_neutral_caption(pixel: &Rgba<u8>, y: u32, height: u32) -> bool {
    let margin = (height / 12).max(36);
    if y + margin < height {
        return false;
    }
    let [r, g, b, _] = pixel.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    max >= 8 && u16::from(max - min) <= 12
}

/// Légende SDO : blanc quasi pur dans la marge basse, absent du disque lui-même.
fn is_caption(pixel: &Rgba<u8>, y: u32, height: u32) -> bool {
    let margin = (height / 20).max(8);
    if y + margin < height {
        return false;
    }
    let [r, g, b, _] = pixel.0;
    r >= 200 && g >= 200 && b >= 200
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_below_the_disk_is_removed() {
        let mut source = RgbaImage::new(240, 240);
        let center = 120.0;
        let radius = 80.0;
        for y in 0..240 {
            for x in 0..240 {
                let dx = f64::from(x) - center;
                let dy = f64::from(y) - center;
                if dx * dx + dy * dy <= radius * radius {
                    source.put_pixel(x, y, Rgba([180, 180, 180, 255]));
                }
            }
        }
        for x in 8..100 {
            source.put_pixel(x, 220, Rgba([255, 255, 255, 255]));
        }
        source.put_pixel(120, 220, Rgba([255, 255, 255, 255]));

        let disk = isolate_disk(&source).expect("disque");
        assert_eq!(disk.width(), disk.height());
        assert!((158..=162).contains(&disk.width()), "côté {}", disk.width());
        assert_eq!(disk.get_pixel(0, 0).0[3], 0, "coin transparent");
        let mid = disk.width() / 2;
        let center_px = disk.get_pixel(mid, mid).0;
        assert_eq!(center_px[3], 255);
        assert_eq!(center_px[0], 180);
        assert!(
            disk.pixels().all(|px| px.0[0] != 255),
            "la légende blanche est encore dans le disque"
        );
    }

    #[test]
    fn a_dark_lane_across_the_disk_does_not_shift_or_shrink_it() {
        let mut source = RgbaImage::new(240, 240);
        let center = 119.5;
        let radius = 90.0;
        for y in 0..240 {
            for x in 0..240 {
                let dx = f64::from(x) - center;
                let dy = f64::from(y) - center;
                if dx * dx + dy * dy <= radius * radius {
                    let dark = (108..132).contains(&y) || (40..70).contains(&x);
                    let px = if dark {
                        Rgba([4, 4, 4, 255])
                    } else {
                        Rgba([40, 20, 180, 255])
                    };
                    source.put_pixel(x, y, px);
                }
            }
        }
        for x in 8..80 {
            source.put_pixel(x, 230, Rgba([255, 255, 255, 255]));
        }

        let disk = isolate_disk(&source).expect("disque");
        assert!(
            (176..=184).contains(&disk.width()),
            "côté {} au lieu du disque entier",
            disk.width()
        );
        let mid = disk.width() / 2;
        assert_eq!(disk.get_pixel(mid, mid).0[3], 255, "centre conservé");
        assert_eq!(disk.get_pixel(8, mid).0[3], 255, "bord gauche conservé");
        assert!(
            disk.pixels().all(|px| px.0 != [255, 255, 255, 255]),
            "la légende basse est encore dans le disque"
        );
    }

    #[test]
    fn corona_filters_keep_the_off_limb_and_erase_the_caption() {
        let mut source = RgbaImage::new(200, 200);
        let center = 100.0;
        let radius = 60.0;
        for y in 0..200 {
            for x in 0..200 {
                let dx = f64::from(x) - center;
                let dy = f64::from(y) - center;
                if dx * dx + dy * dy <= radius * radius {
                    source.put_pixel(x, y, Rgba([180, 40, 10, 255]));
                }
            }
        }
        source.put_pixel(8, 100, Rgba([220, 30, 0, 255]));
        for x in 4..70 {
            source.put_pixel(x, 190, Rgba([250, 250, 250, 255]));
        }
        source.put_pixel(40, 188, Rgba([40, 40, 40, 255]));

        let image = erase_caption(source);
        assert_eq!(image.dimensions(), (200, 200));
        assert_eq!(image.get_pixel(8, 100).0, [220, 30, 0, 255]);
        assert_eq!(image.get_pixel(20, 190).0, [0, 0, 0, 255]);
        assert_eq!(image.get_pixel(40, 188).0, [0, 0, 0, 255]);
        assert_eq!(image.get_pixel(100, 100).0[0], 180);
    }
}
