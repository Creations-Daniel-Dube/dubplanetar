// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-29        *
// ***************************************************
//! Compositeur hors écran du ciel d'enregistrement : couleur, objets, sol.

use std::collections::HashMap;
use std::sync::Arc;

use image::{Rgba, RgbaImage};

use crate::bodies::{self, Body, HeightMap};
use crate::comet_catalog::{CatalogStatus, CometStore};
use crate::comet_ephemeris;
use crate::comet_render;
use crate::disk::{self, DiskInput};
use crate::ephemerides_gen::{self, HORIZON_DEG};
use crate::ephemeris::{self, Vec3};
use crate::geolocation::ObserverSite;
use crate::parametres_visuels::{self, FACTEUR_TAILLE_COEUR_ETOILES};
use crate::satellites::{self, Satellite};
use crate::star_catalog;
use crate::star_sprite;
use crate::telescope_optics::{self, OpticsResult};
use crate::vision;

/// Champ horizontal à 1×, comme l'ancien paysage œil nu.
pub const FOV_1X_DEG: f64 = 55.0;
pub const ZOOM_BASE: f64 = 1.0;
pub const MAG_NAKED: f32 = 6.0;
pub const MAG_ZOOM_FULL: f64 = 80.0;
pub const MAG_CATALOG: f32 = 12.0;
/// Au-delà, la projection gnomonique ne tient plus : le champ s'arrête avant l'hémisphère.
const FOV_MAX_DEG: f64 = 160.0;
const VIDEO_W: u32 = 1920;
const VIDEO_H: u32 = 1080;

/// Zoom utilisable par la projection. Pas de plafond vers le haut.
pub fn safe_zoom(zoom: f64) -> f64 {
    zoom.max(FOV_1X_DEG / FOV_MAX_DEG)
}

pub fn fov_deg(zoom: f64) -> f64 {
    FOV_1X_DEG / safe_zoom(zoom)
}

/// Limite de magnitude : 6 sous 1×, linéaire jusqu'à 12 à 80×, puis 12.
pub fn mag_limit_for_zoom(zoom: f64) -> f32 {
    let z = zoom.max(ZOOM_BASE);
    if z >= MAG_ZOOM_FULL {
        return MAG_CATALOG;
    }
    let t = ((z - ZOOM_BASE) / (MAG_ZOOM_FULL - ZOOM_BASE)) as f32;
    MAG_NAKED + (MAG_CATALOG - MAG_NAKED) * t
}

#[derive(Clone, Copy)]
pub struct SkyCamera {
    pub look_az_deg: f64,
    pub look_alt_deg: f64,
    pub zoom: f64,
}

#[derive(Clone)]
pub struct SkyHit {
    pub x: f32,
    pub y: f32,
    pub az_deg: f64,
    pub alt_deg: f64,
    pub radius_px: f32,
    pub target: SkyTarget,
    pub name: String,
    pub mag: f32,
    pub bv: Option<f32>,
}

/// Objet que la visée peut garder au centre quand l'heure change.
#[derive(Clone, Debug, PartialEq)]
pub enum SkyTarget {
    Star { ra: f64, dec: f64 },
    Sun,
    Body(Body),
    MoonOf { planet: Body, name: String },
    Comet { designation: String },
    Pair(Body, Body),
}

struct DiskCache {
    key: DiskKey,
    image: RgbaImage,
}

#[derive(Clone, PartialEq, Eq)]
struct DiskKey {
    body: u8,
    minute: i64,
    radius: i32,
}

pub struct SkyComposer {
    sprites: Vec<RgbaImage>,
    maps: HashMap<Body, Option<Arc<RgbaImage>>>,
    moon_maps: HashMap<String, Option<Arc<RgbaImage>>>,
    moon_bump: Option<Arc<HeightMap>>,
    moon_bump_loaded: bool,
    disks: Vec<DiskCache>,
}

/// Disque ou sprite à poser sur le ciel GPU. L'image CPU n'est fournie que si la clé change.
#[derive(Clone)]
pub struct GpuBillboard {
    pub key: String,
    pub image: Option<RgbaImage>,
    pub x: f32,
    pub y: f32,
    pub half_w: f32,
    pub half_h: f32,
    pub angle: f32,
}

#[derive(Clone, Copy)]
pub struct GpuSun {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub moon: Option<(f32, f32, f32)>,
}

#[derive(Clone, Copy)]
pub struct GpuPoint {
    pub x: f32,
    pub y: f32,
    pub mag: f32,
    pub color: [u8; 3],
    pub opacity: f32,
}

#[derive(Clone, Copy)]
pub struct GpuFill {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub color: [u8; 4],
}

#[derive(Clone)]
pub struct GpuStarLike {
    pub x: f32,
    pub y: f32,
    pub mag: f32,
    pub color: [u8; 3],
    pub opacity: f32,
}

/// Objets hors catalogue d'étoiles, déjà projetés pour une image.
pub struct GpuSkyScene {
    pub sun_az: f64,
    pub sun_alt: f64,
    pub mag_limit: f32,
    pub hits: Vec<SkyHit>,
    pub disks: Vec<GpuBillboard>,
    pub comets: Vec<GpuBillboard>,
    pub sun: Option<GpuSun>,
    pub points: Vec<GpuPoint>,
    pub fills: Vec<GpuFill>,
    pub star_likes: Vec<GpuStarLike>,
}

impl SkyComposer {
    pub fn new() -> Self {
        Self {
            sprites: star_sprite::sprite_rgba(),
            maps: HashMap::new(),
            moon_maps: HashMap::new(),
            moon_bump: None,
            moon_bump_loaded: false,
            disks: Vec::new(),
        }
    }

    pub fn video_size() -> (u32, u32) {
        (VIDEO_W, VIDEO_H)
    }

    pub fn render(
        &mut self,
        width: u32,
        height: u32,
        jd: f64,
        site: &ObserverSite,
        camera: SkyCamera,
        comets: &CometStore,
    ) -> (RgbaImage, Vec<SkyHit>) {
        self.ensure_assets();
        let mut image = RgbaImage::new(width.max(2), height.max(2));
        let (sun_ra, sun_dec, _) = ephemerides_gen::sun_equatorial_at(jd);
        let (sun_az, sun_alt) = ephemerides_gen::horizontal_coords(sun_ra, sun_dec, jd, site);
        paint_sky(&mut image, camera, sun_alt);

        let mut hits = Vec::new();
        let mag_limit = mag_limit_for_zoom(camera.zoom);
        let optics = telescope_optics::naked_eye(f64::from(mag_limit));

        star_catalog::visit_named_stars(mag_limit, |ra, dec, mag, bv, name| {
            let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
            if alt < HORIZON_DEG {
                return;
            }
            let Some((x, y)) = project(camera, width, height, az, alt) else {
                return;
            };
            if !on_canvas(width, height, x, y, 40.0) {
                return;
            }
            let fade = sky_object_opacity(mag, sun_alt, mag_limit);
            if fade < 0.12 {
                return;
            }
            self.paint_star(&mut image, x, y, mag, star_catalog::color_for_bv(bv), optics, fade);
            hits.push(SkyHit {
                x,
                y,
                az_deg: az,
                alt_deg: alt,
                radius_px: 10.0,
                target: SkyTarget::Star { ra, dec },
                name,
                mag,
                bv,
            });
        });

        self.paint_solar_system(
            &mut image,
            &mut hits,
            jd,
            site,
            camera,
            sun_alt,
            optics,
            comets,
        );
        paint_ground(&mut image, camera, sun_az, sun_alt);
        (image, hits)
    }

    /// Prépare disques, points et hits d'objets, sans peindre le ciel ni les étoiles.
    pub fn collect_gpu_scene(
        &mut self,
        width: u32,
        height: u32,
        jd: f64,
        site: &ObserverSite,
        camera: SkyCamera,
        comets: &CometStore,
        uploaded: &std::collections::HashSet<String>,
    ) -> GpuSkyScene {
        self.ensure_assets();
        let (sun_ra, sun_dec, _) = ephemerides_gen::sun_equatorial_at(jd);
        let (sun_az, sun_alt) = ephemerides_gen::horizontal_coords(sun_ra, sun_dec, jd, site);
        let mag_limit = mag_limit_for_zoom(camera.zoom);
        let mut scene = GpuSkyScene {
            sun_az,
            sun_alt,
            mag_limit,
            hits: Vec::new(),
            disks: Vec::new(),
            comets: Vec::new(),
            sun: None,
            points: Vec::new(),
            fills: Vec::new(),
            star_likes: Vec::new(),
        };
        self.collect_solar_system(
            &mut scene,
            width,
            height,
            jd,
            site,
            camera,
            sun_alt,
            comets,
            uploaded,
        );
        scene
    }

    fn ensure_assets(&mut self) {
        if !self.moon_bump_loaded {
            self.moon_bump = bodies::bump_file(Body::Moon)
                .and_then(|p| bodies::load_bump_file(&p))
                .map(Arc::new);
            self.moon_bump_loaded = true;
        }
    }

    fn map_for(&mut self, body: Body) -> Option<Arc<RgbaImage>> {
        if let Some(cached) = self.maps.get(&body) {
            return cached.clone();
        }
        let loaded = bodies::load_texture(body).map(Arc::new);
        self.maps.insert(body, loaded.clone());
        loaded
    }

    fn disk_image(&mut self, body: Body, jd: f64, radius_px: i32) -> RgbaImage {
        let minute = (jd * 1440.0).round() as i64;
        let radius = radius_px.max(2);
        if let Some(hit) = self
            .disks
            .iter()
            .find(|d| d.key.body == body_id(body) && d.key.minute == minute && d.key.radius == radius)
        {
            return hit.image.clone();
        }
        let app = ephemeris::appearance(body, jd);
        let texture = self.map_for(body);
        let bump = if body == Body::Moon {
            self.moon_bump.clone()
        } else {
            None
        };
        let input = DiskInput {
            orientation: &app.orientation,
            flattening: app.flattening,
            albedo: body.albedo(),
            texture: texture.as_deref(),
            lon_offset_turns: body.texture_lon_offset(),
            bump: bump.as_deref(),
            rings: body.ring_zones(),
            draw_axis: false,
            look: disk::look_for(body, jd, app.illuminated),
        };
        let image = disk::render_disk(&input, f64::from(radius), 1400);
        let light = if body == Body::Moon {
            vision::NORMAL_MOON_LIGHT
        } else {
            vision::NORMAL_PLANET_LIGHT
        };
        let mut image = image;
        scale_rgba(&mut image, light * parametres_visuels::lumiere_planete(1.0));
        if self.disks.len() > 24 {
            self.disks.remove(0);
        }
        self.disks.push(DiskCache {
            key: DiskKey {
                body: body_id(body),
                minute,
                radius,
            },
            image: image.clone(),
        });
        image
    }

    fn paint_solar_system(
        &mut self,
        image: &mut RgbaImage,
        hits: &mut Vec<SkyHit>,
        jd: f64,
        site: &ObserverSite,
        camera: SkyCamera,
        sun_alt: f64,
        optics: OpticsResult,
        comets: &CometStore,
    ) {
        let width = image.width();
        let height = image.height();
        let px_per_deg = f64::from(width) / fov_deg(camera.zoom);

        // Soleil
        let (sun_ra, sun_dec, _sun_dist) = ephemerides_gen::sun_equatorial_at(jd);
        let (sun_az, sun_alt_pos) = ephemerides_gen::horizontal_coords(sun_ra, sun_dec, jd, site);
        let sun_diam = ephemeris::sun_apparent_from(jd, crate::state::Viewpoint::Earth).eq_diameter_arcsec;
        if sun_alt_pos >= HORIZON_DEG {
            if let Some((x, y)) = project(camera, width, height, sun_az, sun_alt_pos) {
                let diam = (sun_diam / 3600.0 * px_per_deg) as f32;
                if diam >= telescope_optics::DISK_VISIBLE_PTS {
                    paint_sun(image, x, y, diam * 0.5);
                } else {
                    self.paint_star(
                        image,
                        x,
                        y,
                        -26.7,
                        egui_rgb(255, 236, 170),
                        optics,
                        1.0,
                    );
                }
                hits.push(SkyHit {
                    x,
                    y,
                    az_deg: sun_az,
                    alt_deg: sun_alt_pos,
                    radius_px: (diam * 0.5).max(12.0),
                    target: SkyTarget::Sun,
                    name: "Soleil".into(),
                    mag: -26.7,
                    bv: None,
                });
            }
        }

        // Planètes, plus lointaines d'abord.
        let mut planets: Vec<(Body, f64, f64, f64, f64, f64)> = Vec::new();
        for body in [
            Body::Mercury,
            Body::Venus,
            Body::Mars,
            Body::Jupiter,
            Body::Saturn,
            Body::Uranus,
            Body::Neptune,
        ] {
            let Some((ra, dec, dist_km)) = ephemerides_gen::body_topocentric(jd, site, body) else {
                continue;
            };
            let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
            if alt < HORIZON_DEG {
                continue;
            }
            let app = ephemeris::appearance(body, jd);
            planets.push((body, az, alt, dist_km, app.eq_diameter_arcsec, ra));
            let _ = dec;
        }
        planets.sort_by(|a, b| b.3.total_cmp(&a.3));

        for (body, az, alt, dist_km, diam_as, ra) in &planets {
            let Some((x, y)) = project(camera, width, height, *az, *alt) else {
                continue;
            };
            let diam = (*diam_as / 3600.0 * px_per_deg) as f32;
            let app = ephemeris::appearance(*body, jd);
            let mag = vision::body_magnitude(*body, jd, &app) as f32;
            let fade = sky_object_opacity(mag, sun_alt, mag_limit_for_zoom(camera.zoom));
            if fade < 0.12 {
                continue;
            }
            if diam >= telescope_optics::DISK_VISIBLE_PTS {
                let radius = (diam * 0.5).round().max(2.0) as i32;
                let disk_img = self.disk_image(*body, jd, radius);
                let north = north_screen_angle(camera, width, height, *ra, app_dec(jd, site, *body), jd, site);
                blit_rotated(image, &disk_img, x, y, north);
                if matches!(body, Body::Jupiter | Body::Saturn | Body::Mars | Body::Uranus | Body::Neptune)
                {
                    self.paint_moons(image, hits, jd, site, camera, *body, *az, *alt, px_per_deg, optics);
                }
            } else {
                let [r, g, b] = body.albedo();
                paint_planet_point(image, x, y, mag, [r, g, b], fade);
            }
            hits.push(SkyHit {
                x,
                y,
                az_deg: *az,
                alt_deg: *alt,
                radius_px: (diam * 0.5).max(10.0),
                target: SkyTarget::Body(*body),
                name: body.name_fr().into(),
                mag,
                bv: None,
            });
            let _ = dist_km;
        }

        // Lune, devant les planètes si plus proche — on la peint après, sauf occultation déjà gérée par l'ordre.
        if let Some((ra, dec, dist_km)) = ephemerides_gen::body_topocentric(jd, site, Body::Moon) {
            let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
            if alt >= HORIZON_DEG {
                if let Some((x, y)) = project(camera, width, height, az, alt) {
                    let diam_as = 2.0 * 1737.4 / dist_km * 206_264.806;
                    let diam = (diam_as / 3600.0 * px_per_deg) as f32;
                    if diam >= telescope_optics::DISK_VISIBLE_PTS {
                        let radius = (diam * 0.5).round().max(2.0) as i32;
                        let mut moon = self.disk_image(Body::Moon, jd, radius);
                        if let Some(shadow) = ephemerides_gen::lunar_shadow_at(jd) {
                            paint_lunar_shadow(&mut moon, &shadow, radius);
                        }
                        let north = north_screen_angle(camera, width, height, ra, dec, jd, site);
                        blit_rotated(image, &moon, x, y, north);
                    } else {
                        self.paint_star(
                            image,
                            x,
                            y,
                            -12.0,
                            egui_rgb(230, 230, 220),
                            optics,
                            1.0,
                        );
                    }
                    let moon_app = ephemeris::appearance(Body::Moon, jd);
                    hits.push(SkyHit {
                        x,
                        y,
                        az_deg: az,
                        alt_deg: alt,
                        radius_px: (diam * 0.5).max(12.0),
                        target: SkyTarget::Body(Body::Moon),
                        name: "Lune".into(),
                        mag: vision::body_magnitude(Body::Moon, jd, &moon_app) as f32,
                        bv: None,
                    });
                }
            }
        }

        // Occultation solaire : la Lune repasse devant le Soleil.
        if sun_alt_pos >= HORIZON_DEG {
            if let (Some((mra, mdec, mdist)), Some((sx, sy))) = (
                ephemerides_gen::body_topocentric(jd, site, Body::Moon),
                project(camera, width, height, sun_az, sun_alt_pos),
            ) {
                let (maz, malt) = ephemerides_gen::horizontal_coords(mra, mdec, jd, site);
                if let Some((mx, my)) = project(camera, width, height, maz, malt) {
                    let sep = ((mx - sx).hypot(my - sy)) as f64;
                    let sun_r = sun_diam / 3600.0 * px_per_deg * 0.5;
                    let moon_r = (1737.4 / mdist * 206_264.806) / 3600.0 * px_per_deg;
                    if sep < sun_r + moon_r + 2.0 {
                        let radius = moon_r.round().max(2.0) as i32;
                        let moon = self.disk_image(Body::Moon, jd, radius);
                        let north = north_screen_angle(camera, width, height, mra, mdec, jd, site);
                        blit_rotated(image, &moon, mx, my, north);
                        // La Lune couvre le disque, mais le Soleil continue d'émettre autour.
                        paint_sun_corona(image, sx, sy, sun_r as f32, mx, my, moon_r as f32);
                    }
                }
            }
        }

        self.paint_comets(image, hits, jd, site, camera, optics, sun_alt, comets);
    }

    fn collect_solar_system(
        &mut self,
        scene: &mut GpuSkyScene,
        width: u32,
        height: u32,
        jd: f64,
        site: &ObserverSite,
        camera: SkyCamera,
        sun_alt: f64,
        comets: &CometStore,
        uploaded: &std::collections::HashSet<String>,
    ) {
        let px_per_deg = f64::from(width) / fov_deg(camera.zoom);
        let minute = (jd * 1440.0).round() as i64;
        let (sun_ra, sun_dec, _) = ephemerides_gen::sun_equatorial_at(jd);
        let (sun_az, sun_alt_pos) = ephemerides_gen::horizontal_coords(sun_ra, sun_dec, jd, site);
        let sun_diam =
            ephemeris::sun_apparent_from(jd, crate::state::Viewpoint::Earth).eq_diameter_arcsec;
        if sun_alt_pos >= HORIZON_DEG {
            if let Some((x, y)) = project(camera, width, height, sun_az, sun_alt_pos) {
                let diam = (sun_diam / 3600.0 * px_per_deg) as f32;
                if diam >= telescope_optics::DISK_VISIBLE_PTS {
                    scene.sun = Some(GpuSun {
                        x,
                        y,
                        radius: diam * 0.5,
                        moon: None,
                    });
                } else {
                    scene.star_likes.push(GpuStarLike {
                        x,
                        y,
                        mag: -26.7,
                        color: [255, 236, 170],
                        opacity: 1.0,
                    });
                }
                scene.hits.push(SkyHit {
                    x,
                    y,
                    az_deg: sun_az,
                    alt_deg: sun_alt_pos,
                    radius_px: (diam * 0.5).max(12.0),
                    target: SkyTarget::Sun,
                    name: "Soleil".into(),
                    mag: -26.7,
                    bv: None,
                });
            }
        }

        let mut planets: Vec<(Body, f64, f64, f64, f64, f64)> = Vec::new();
        for body in [
            Body::Mercury,
            Body::Venus,
            Body::Mars,
            Body::Jupiter,
            Body::Saturn,
            Body::Uranus,
            Body::Neptune,
        ] {
            let Some((ra, dec, dist_km)) = ephemerides_gen::body_topocentric(jd, site, body) else {
                continue;
            };
            let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
            if alt < HORIZON_DEG {
                continue;
            }
            let app = ephemeris::appearance(body, jd);
            planets.push((body, az, alt, dist_km, app.eq_diameter_arcsec, ra));
            let _ = dec;
        }
        planets.sort_by(|a, b| b.3.total_cmp(&a.3));

        for (body, az, alt, dist_km, diam_as, ra) in &planets {
            let Some((x, y)) = project(camera, width, height, *az, *alt) else {
                continue;
            };
            let diam = (*diam_as / 3600.0 * px_per_deg) as f32;
            let app = ephemeris::appearance(*body, jd);
            let mag = vision::body_magnitude(*body, jd, &app) as f32;
            let fade = sky_object_opacity(mag, sun_alt, mag_limit_for_zoom(camera.zoom));
            if fade < 0.12 {
                continue;
            }
            if diam >= telescope_optics::DISK_VISIBLE_PTS {
                let radius = (diam * 0.5).round().max(2.0) as i32;
                let key = format!("disk:{}:{minute}:{radius}", body_id(*body));
                let image = if uploaded.contains(&key) {
                    None
                } else {
                    Some(self.disk_image(*body, jd, radius))
                };
                let disk_img = image.clone().unwrap_or_else(|| RgbaImage::new(1, 1));
                let (half_w, half_h) = if image.is_some() {
                    (
                        disk_img.width() as f32 * 0.5,
                        disk_img.height() as f32 * 0.5,
                    )
                } else {
                    (radius as f32, radius as f32)
                };
                let north = north_screen_angle(
                    camera,
                    width,
                    height,
                    *ra,
                    app_dec(jd, site, *body),
                    jd,
                    site,
                );
                scene.disks.push(GpuBillboard {
                    key,
                    image,
                    x,
                    y,
                    half_w,
                    half_h,
                    angle: north,
                });
                if matches!(
                    body,
                    Body::Jupiter | Body::Saturn | Body::Mars | Body::Uranus | Body::Neptune
                ) {
                    self.collect_moons(
                        scene, width, height, jd, site, camera, *body, *az, *alt, px_per_deg,
                        uploaded, minute,
                    );
                }
            } else {
                let [r, g, b] = body.albedo();
                scene.points.push(GpuPoint {
                    x,
                    y,
                    mag,
                    color: [r, g, b],
                    opacity: fade,
                });
            }
            scene.hits.push(SkyHit {
                x,
                y,
                az_deg: *az,
                alt_deg: *alt,
                radius_px: (diam * 0.5).max(10.0),
                target: SkyTarget::Body(*body),
                name: body.name_fr().into(),
                mag,
                bv: None,
            });
            let _ = dist_km;
        }

        if let Some((ra, dec, dist_km)) = ephemerides_gen::body_topocentric(jd, site, Body::Moon) {
            let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
            if alt >= HORIZON_DEG {
                if let Some((x, y)) = project(camera, width, height, az, alt) {
                    let diam_as = 2.0 * 1737.4 / dist_km * 206_264.806;
                    let diam = (diam_as / 3600.0 * px_per_deg) as f32;
                    if diam >= telescope_optics::DISK_VISIBLE_PTS {
                        let radius = (diam * 0.5).round().max(2.0) as i32;
                        let key = format!("disk:{}:{minute}:{radius}", body_id(Body::Moon));
                        let image = if uploaded.contains(&key) {
                            None
                        } else {
                            let mut moon = self.disk_image(Body::Moon, jd, radius);
                            if let Some(shadow) = ephemerides_gen::lunar_shadow_at(jd) {
                                paint_lunar_shadow(&mut moon, &shadow, radius);
                            }
                            Some(moon)
                        };
                        let (half_w, half_h) = image
                            .as_ref()
                            .map(|img| (img.width() as f32 * 0.5, img.height() as f32 * 0.5))
                            .unwrap_or((radius as f32, radius as f32));
                        let north = north_screen_angle(camera, width, height, ra, dec, jd, site);
                        scene.disks.push(GpuBillboard {
                            key,
                            image,
                            x,
                            y,
                            half_w,
                            half_h,
                            angle: north,
                        });
                    } else {
                        scene.star_likes.push(GpuStarLike {
                            x,
                            y,
                            mag: -12.0,
                            color: [230, 230, 220],
                            opacity: 1.0,
                        });
                    }
                    let moon_app = ephemeris::appearance(Body::Moon, jd);
                    scene.hits.push(SkyHit {
                        x,
                        y,
                        az_deg: az,
                        alt_deg: alt,
                        radius_px: (diam * 0.5).max(12.0),
                        target: SkyTarget::Body(Body::Moon),
                        name: "Lune".into(),
                        mag: vision::body_magnitude(Body::Moon, jd, &moon_app) as f32,
                        bv: None,
                    });
                }
            }
        }

        if sun_alt_pos >= HORIZON_DEG {
            if let (Some((mra, mdec, mdist)), Some((sx, sy))) = (
                ephemerides_gen::body_topocentric(jd, site, Body::Moon),
                project(camera, width, height, sun_az, sun_alt_pos),
            ) {
                let (maz, malt) = ephemerides_gen::horizontal_coords(mra, mdec, jd, site);
                if let Some((mx, my)) = project(camera, width, height, maz, malt) {
                    let sep = (mx - sx).hypot(my - sy) as f64;
                    let sun_r = sun_diam / 3600.0 * px_per_deg * 0.5;
                    let moon_r = (1737.4 / mdist * 206_264.806) / 3600.0 * px_per_deg;
                    if sep < sun_r + moon_r + 2.0 {
                        let radius = moon_r.round().max(2.0) as i32;
                        let key = format!("disk:moon-occult:{minute}:{radius}");
                        let image = if uploaded.contains(&key) {
                            None
                        } else {
                            Some(self.disk_image(Body::Moon, jd, radius))
                        };
                        let (half_w, half_h) = image
                            .as_ref()
                            .map(|img| (img.width() as f32 * 0.5, img.height() as f32 * 0.5))
                            .unwrap_or((radius as f32, radius as f32));
                        let north = north_screen_angle(camera, width, height, mra, mdec, jd, site);
                        scene.disks.push(GpuBillboard {
                            key,
                            image,
                            x: mx,
                            y: my,
                            half_w,
                            half_h,
                            angle: north,
                        });
                        scene.sun = Some(GpuSun {
                            x: sx,
                            y: sy,
                            radius: sun_r as f32,
                            moon: Some((mx, my, moon_r as f32)),
                        });
                    }
                }
            }
        }

        self.collect_comets(scene, width, height, jd, site, camera, sun_alt, comets);
    }

    fn collect_moons(
        &mut self,
        scene: &mut GpuSkyScene,
        width: u32,
        height: u32,
        jd: f64,
        site: &ObserverSite,
        camera: SkyCamera,
        body: Body,
        az: f64,
        alt: f64,
        px_per_deg: f64,
        uploaded: &std::collections::HashSet<String>,
        minute: i64,
    ) {
        let Some(system) = satellites::system(body, jd) else {
            return;
        };
        let Some((pra, pdec, _)) = ephemerides_gen::body_topocentric(jd, site, body) else {
            return;
        };
        let Some((cx, cy)) = project(camera, width, height, az, alt) else {
            return;
        };
        let north = north_basis(camera, width, height, pra, pdec, jd, site);
        let disk_angle = north_screen_angle(camera, width, height, pra, pdec, jd, site);
        for moon in &system.moons {
            if moon.hidden {
                continue;
            }
            let (nx, ny, ex, ey) = north;
            let scale = (px_per_deg / 3600.0) as f32;
            let x = cx + (moon.east_arcsec as f32) * scale * ex + (moon.north_arcsec as f32) * scale * nx;
            let y = cy + (moon.east_arcsec as f32) * scale * ey + (moon.north_arcsec as f32) * scale * ny;
            let diam = (moon.diameter_arcsec * px_per_deg / 3600.0) as f32;
            if diam >= telescope_optics::DISK_VISIBLE_PTS {
                if let Some(stem) = moon.texture_stem {
                    if let Some(map) = self.moon_map_for(stem) {
                        let radius = (diam * 0.5).round().max(2.0) as i32;
                        let key = format!("moon:{}:{}:{minute}:{radius}", body_id(body), moon.name);
                        let image = if uploaded.contains(&key) {
                            None
                        } else {
                            let input = DiskInput {
                                orientation: &moon.orientation,
                                flattening: 0.0,
                                albedo: moon.color,
                                texture: Some(map.as_ref()),
                                lon_offset_turns: 0.5,
                                bump: None,
                                rings: &[],
                                draw_axis: false,
                                look: disk::look_airless(),
                            };
                            Some(disk::render_disk(&input, f64::from(radius), 512))
                        };
                        let (half_w, half_h) = image
                            .as_ref()
                            .map(|img| (img.width() as f32 * 0.5, img.height() as f32 * 0.5))
                            .unwrap_or((radius as f32, radius as f32));
                        scene.disks.push(GpuBillboard {
                            key,
                            image,
                            x,
                            y,
                            half_w,
                            half_h,
                            angle: disk_angle,
                        });
                    }
                } else {
                    scene.fills.push(GpuFill {
                        x,
                        y,
                        radius: (diam * 0.5).max(1.5),
                        color: [moon.color[0], moon.color[1], moon.color[2], 255],
                    });
                }
            } else {
                scene.star_likes.push(GpuStarLike {
                    x,
                    y,
                    mag: moon.magnitude as f32,
                    color: moon.color,
                    opacity: 1.0,
                });
            }
            if let Some(shadow) = moon.shadow {
                let sx = cx
                    + shadow.east_arcsec as f32 * scale * ex
                    + shadow.north_arcsec as f32 * scale * nx;
                let sy = cy
                    + shadow.east_arcsec as f32 * scale * ey
                    + shadow.north_arcsec as f32 * scale * ny;
                let r = (shadow.diameter_arcsec * px_per_deg / 3600.0 * 0.5) as f32;
                scene.fills.push(GpuFill {
                    x: sx,
                    y: sy,
                    radius: r.max(1.0),
                    color: [0, 0, 0, 170],
                });
            }
            let (az_deg, alt_deg) = unproject(camera, width, height, x, y).unwrap_or((0.0, 0.0));
            scene.hits.push(SkyHit {
                x,
                y,
                az_deg,
                alt_deg,
                radius_px: diam.max(8.0),
                target: SkyTarget::MoonOf {
                    planet: body,
                    name: moon.name.to_string(),
                },
                name: format!("{} ({})", moon.name, body.name_fr()),
                mag: moon.magnitude as f32,
                bv: None,
            });
        }
    }

    fn collect_comets(
        &mut self,
        scene: &mut GpuSkyScene,
        width: u32,
        height: u32,
        jd: f64,
        site: &ObserverSite,
        camera: SkyCamera,
        sun_alt: f64,
        store: &CometStore,
    ) {
        let Ok(guard) = store.lock() else {
            return;
        };
        let CatalogStatus::Ready(list) = &*guard else {
            return;
        };
        for comet in list {
            let Some(mag) = comet_ephemeris::predicted_magnitude(comet, jd) else {
                continue;
            };
            if mag > 8.0 {
                continue;
            }
            let fade = sky_object_opacity(mag as f32, sun_alt, mag_limit_for_zoom(camera.zoom));
            if fade < 0.12 {
                continue;
            }
            let geo = comet_ephemeris::heliocentric_ecliptic(comet, jd)
                - ephemeris::heliocentric_ecliptic(Body::Earth, jd);
            let eq = ephemeris::ecliptic_to_equatorial(geo);
            let ra = eq.y.atan2(eq.x);
            let dec = eq.z.atan2(eq.x.hypot(eq.y));
            let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
            if alt < HORIZON_DEG {
                continue;
            }
            let Some((x, y)) = project(camera, width, height, az, alt) else {
                continue;
            };
            let style = comet_render::style_from_magnitude(Some(mag), 1.0);
            if let Some(tier) = comet_render::sprite_tier_of(style) {
                let variant = comet_render::variant_for(&comet.designation);
                let side = style.size_px.max(8.0);
                scene.comets.push(GpuBillboard {
                    key: format!("comet:{tier}:{variant}"),
                    image: None,
                    x,
                    y,
                    half_w: side * 0.5,
                    half_h: side * 0.5,
                    angle: 0.0,
                });
            } else {
                scene.star_likes.push(GpuStarLike {
                    x,
                    y,
                    mag: mag as f32,
                    color: [180, 220, 255],
                    opacity: fade,
                });
            }
            scene.hits.push(SkyHit {
                x,
                y,
                az_deg: az,
                alt_deg: alt,
                radius_px: 12.0,
                target: SkyTarget::Comet {
                    designation: comet.designation.clone(),
                },
                name: comet.label().to_string(),
                mag: mag as f32,
                bv: None,
            });
        }
    }

    fn moon_map_for(&mut self, stem: &str) -> Option<Arc<RgbaImage>> {
        if let Some(cached) = self.moon_maps.get(stem) {
            return cached.clone();
        }
        let loaded = bodies::load_texture_stem(stem).map(Arc::new);
        self.moon_maps.insert(stem.to_string(), loaded.clone());
        loaded
    }

    fn paint_moons(
        &mut self,
        image: &mut RgbaImage,
        hits: &mut Vec<SkyHit>,
        jd: f64,
        site: &ObserverSite,
        camera: SkyCamera,
        body: Body,
        az: f64,
        alt: f64,
        px_per_deg: f64,
        optics: OpticsResult,
    ) {
        let Some(system) = satellites::system(body, jd) else {
            return;
        };
        let Some((pra, pdec, _)) = ephemerides_gen::body_topocentric(jd, site, body) else {
            return;
        };
        let width = image.width();
        let height = image.height();
        let Some((cx, cy)) = project(camera, width, height, az, alt) else {
            return;
        };
        let north = north_basis(camera, width, height, pra, pdec, jd, site);
        let disk_angle = north_screen_angle(camera, width, height, pra, pdec, jd, site);
        for moon in &system.moons {
            paint_one_moon(
                self,
                image,
                hits,
                moon,
                cx,
                cy,
                north,
                px_per_deg,
                optics,
                camera,
                width,
                height,
                disk_angle,
                body,
            );
        }
    }

    fn paint_comets(
        &mut self,
        image: &mut RgbaImage,
        hits: &mut Vec<SkyHit>,
        jd: f64,
        site: &ObserverSite,
        camera: SkyCamera,
        optics: OpticsResult,
        sun_alt: f64,
        store: &CometStore,
    ) {
        let Ok(guard) = store.lock() else {
            return;
        };
        let CatalogStatus::Ready(list) = &*guard else {
            return;
        };
        let width = image.width();
        let height = image.height();
        for comet in list {
            let Some(mag) = comet_ephemeris::predicted_magnitude(comet, jd) else {
                continue;
            };
            if mag > 8.0 {
                continue;
            }
            let fade = sky_object_opacity(mag as f32, sun_alt, mag_limit_for_zoom(camera.zoom));
            if fade < 0.12 {
                continue;
            }
            let geo = comet_ephemeris::heliocentric_ecliptic(comet, jd)
                - ephemeris::heliocentric_ecliptic(Body::Earth, jd);
            let eq = ephemeris::ecliptic_to_equatorial(geo);
            let ra = eq.y.atan2(eq.x);
            let dec = eq.z.atan2(eq.x.hypot(eq.y));
            let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
            if alt < HORIZON_DEG {
                continue;
            }
            let Some((x, y)) = project(camera, width, height, az, alt) else {
                continue;
            };
            let style = comet_render::style_from_magnitude(Some(mag), 1.0);
            if let Some(tier) = comet_render::sprite_tier_of(style) {
                let variant = comet_render::variant_for(&comet.designation);
                let atlas = comet_render::atlas_image(tier, variant);
                blit_color_image(image, &atlas, x, y, style.size_px.max(8.0));
            } else {
                self.paint_star(
                    image,
                    x,
                    y,
                    mag as f32,
                    egui_rgb(180, 220, 255),
                    optics,
                    fade,
                );
            }
            hits.push(SkyHit {
                x,
                y,
                az_deg: az,
                alt_deg: alt,
                radius_px: 12.0,
                target: SkyTarget::Comet {
                    designation: comet.designation.clone(),
                },
                name: comet.label().to_string(),
                mag: mag as f32,
                bv: None,
            });
        }
    }

    fn paint_star(
        &self,
        image: &mut RgbaImage,
        x: f32,
        y: f32,
        mag: f32,
        color: egui::Color32,
        optics: OpticsResult,
        opacity: f32,
    ) {
        if opacity <= 0.01 {
            return;
        }
        let Some(halo) =
            telescope_optics::sprite_alpha(mag, optics.light_gain, optics.limiting_mag, 1.0)
        else {
            return;
        };
        let Some(core) =
            telescope_optics::core_alpha(mag, optics.light_gain, optics.limiting_mag, 1.0)
        else {
            return;
        };
        let halo = ((f32::from(halo) * opacity).round().clamp(0.0, 255.0) as u8).max(1);
        let core = ((f32::from(core) * opacity).round().clamp(0.0, 255.0) as u8).max(1);
        let radius = telescope_optics::core_diameter_pts(mag, 1.0) * 0.5 * FACTEUR_TAILLE_COEUR_ETOILES;
        if mag < 12.0 {
            let tint = star_sprite::saturate_halo_rgb(color);
            let side = parametres_visuels::cote_halo_etoile(telescope_optics::sprite_side_pts(mag));
            let (lo, hi, t) = star_sprite::sprite_pair(mag);
            blit_sprite(image, &self.sprites[lo], x, y, side, tint, halo, 1.0 - t);
            if t > 0.01 && hi != lo {
                blit_sprite(image, &self.sprites[hi], x, y, side, tint, halo, t);
            }
            paint_spikes(image, x, y, mag, optics.light_gain, halo);
        }
        fill_circle(image, x, y, radius.max(0.6), [255, 255, 255, core]);
    }
}

fn paint_one_moon(
    composer: &mut SkyComposer,
    image: &mut RgbaImage,
    hits: &mut Vec<SkyHit>,
    moon: &Satellite,
    cx: f32,
    cy: f32,
    north: (f32, f32, f32, f32),
    px_per_deg: f64,
    optics: OpticsResult,
    camera: SkyCamera,
    width: u32,
    height: u32,
    disk_angle: f32,
    planet: Body,
) {
    if moon.hidden {
        return;
    }
    let (nx, ny, ex, ey) = north;
    let scale = (px_per_deg / 3600.0) as f32;
    let x = cx + (moon.east_arcsec as f32) * scale * ex + (moon.north_arcsec as f32) * scale * nx;
    let y = cy + (moon.east_arcsec as f32) * scale * ey + (moon.north_arcsec as f32) * scale * ny;
    let diam = (moon.diameter_arcsec * px_per_deg / 3600.0) as f32;
    if diam >= telescope_optics::DISK_VISIBLE_PTS {
        if let Some(stem) = moon.texture_stem {
            if let Some(map) = bodies::load_texture_stem(stem) {
                let radius = (diam * 0.5).round().max(2.0) as i32;
                let input = DiskInput {
                    orientation: &moon.orientation,
                    flattening: 0.0,
                    albedo: moon.color,
                    texture: Some(&map),
                    lon_offset_turns: 0.5,
                    bump: None,
                    rings: &[],
                    draw_axis: false,
                    look: disk::look_airless(),
                };
                let disk_img = disk::render_disk(&input, f64::from(radius), 512);
                blit_rotated(image, &disk_img, x, y, disk_angle);
            }
        } else {
            fill_circle(
                image,
                x,
                y,
                (diam * 0.5).max(1.5),
                [moon.color[0], moon.color[1], moon.color[2], 255],
            );
        }
    } else {
        composer.paint_star(
            image,
            x,
            y,
            moon.magnitude as f32,
            egui_rgb(moon.color[0], moon.color[1], moon.color[2]),
            optics,
            1.0,
        );
    }
    if let Some(shadow) = moon.shadow {
        let sx = cx + shadow.east_arcsec as f32 * scale * ex + shadow.north_arcsec as f32 * scale * nx;
        let sy = cy + shadow.east_arcsec as f32 * scale * ey + shadow.north_arcsec as f32 * scale * ny;
        let r = (shadow.diameter_arcsec * px_per_deg / 3600.0 * 0.5) as f32;
        fill_circle(image, sx, sy, r.max(1.0), [0, 0, 0, 170]);
    }
    let (az_deg, alt_deg) = unproject(camera, width, height, x, y).unwrap_or((0.0, 0.0));
    hits.push(SkyHit {
        x,
        y,
        az_deg,
        alt_deg,
        radius_px: diam.max(8.0),
        target: SkyTarget::MoonOf {
            planet,
            name: moon.name.to_string(),
        },
        name: format!("{} ({})", moon.name, planet.name_fr()),
        mag: moon.magnitude as f32,
        bv: None,
    });
}

fn app_dec(jd: f64, site: &ObserverSite, body: Body) -> f64 {
    ephemerides_gen::body_topocentric(jd, site, body)
        .map(|(_, dec, _)| dec)
        .unwrap_or(0.0)
}

fn body_id(body: Body) -> u8 {
    match body {
        Body::Mercury => 0,
        Body::Venus => 1,
        Body::Mars => 2,
        Body::Jupiter => 3,
        Body::Saturn => 4,
        Body::Uranus => 5,
        Body::Neptune => 6,
        Body::Earth => 7,
        Body::Moon => 8,
    }
}

/// Direction locale (est, nord, haut) d'un azimut / hauteur.
fn altaz_vec(az_deg: f64, alt_deg: f64) -> Vec3 {
    let az = az_deg.to_radians();
    let alt = alt_deg.to_radians();
    Vec3::new(alt.cos() * az.sin(), alt.cos() * az.cos(), alt.sin())
}

pub fn camera_basis(camera: SkyCamera) -> (Vec3, Vec3, Vec3) {
    let look = altaz_vec(camera.look_az_deg, camera.look_alt_deg).normalized();
    let world_up = Vec3::new(0.0, 0.0, 1.0);
    let mut right = look.cross(world_up);
    if right.length() < 1e-8 {
        right = Vec3::new(1.0, 0.0, 0.0);
    }
    let right = right.normalized();
    let up = right.cross(look).normalized();
    (look, right, up)
}

pub fn project(
    camera: SkyCamera,
    width: u32,
    height: u32,
    az_deg: f64,
    alt_deg: f64,
) -> Option<(f32, f32)> {
    let (look, right, up) = camera_basis(camera);
    let v = altaz_vec(az_deg, alt_deg);
    let z = v.dot(look);
    if z <= 0.02 {
        return None;
    }
    let fov = fov_deg(camera.zoom).to_radians();
    let focal = (f64::from(width) * 0.5) / (fov * 0.5).tan();
    let x = f64::from(width) * 0.5 + v.dot(right) / z * focal;
    let y = f64::from(height) * 0.5 - v.dot(up) / z * focal;
    Some((x as f32, y as f32))
}

/// Azimut et hauteur actuels d'un objet suivi.
pub fn target_horizontal(
    target: &SkyTarget,
    jd: f64,
    site: &ObserverSite,
    comets: &CometStore,
) -> Option<(f64, f64)> {
    match target {
        SkyTarget::Star { ra, dec } => {
            Some(ephemerides_gen::horizontal_coords(*ra, *dec, jd, site))
        }
        SkyTarget::Sun => {
            let (ra, dec, _) = ephemerides_gen::sun_equatorial_at(jd);
            Some(ephemerides_gen::horizontal_coords(ra, dec, jd, site))
        }
        SkyTarget::Body(body) => {
            let (ra, dec, _) = ephemerides_gen::body_topocentric(jd, site, *body)?;
            Some(ephemerides_gen::horizontal_coords(ra, dec, jd, site))
        }
        SkyTarget::Pair(a, b) => {
            let (ra_a, dec_a, _) = ephemerides_gen::body_topocentric(jd, site, *a)?;
            let (ra_b, dec_b, _) = ephemerides_gen::body_topocentric(jd, site, *b)?;
            let va = radec_unit(ra_a, dec_a);
            let vb = radec_unit(ra_b, dec_b);
            let mid = (va + vb).normalized();
            let ra = mid.y.atan2(mid.x);
            let dec = mid.z.atan2(mid.x.hypot(mid.y));
            Some(ephemerides_gen::horizontal_coords(ra, dec, jd, site))
        }
        SkyTarget::MoonOf { planet, name } => {
            let (pra, pdec, _) = ephemerides_gen::body_topocentric(jd, site, *planet)?;
            let system = satellites::system(*planet, jd)?;
            let moon = system.moons.iter().find(|m| m.name == name)?;
            let east = moon.east_arcsec / 206_264.806;
            let north = moon.north_arcsec / 206_264.806;
            let dec = (pdec + north).clamp(-1.55, 1.55);
            let ra = pra + east / pdec.cos().max(1e-6);
            Some(ephemerides_gen::horizontal_coords(ra, dec, jd, site))
        }
        SkyTarget::Comet { designation } => {
            let guard = comets.lock().ok()?;
            let CatalogStatus::Ready(list) = &*guard else {
                return None;
            };
            let comet = list.iter().find(|c| c.designation == *designation)?;
            let geo = comet_ephemeris::heliocentric_ecliptic(comet, jd)
                - ephemeris::heliocentric_ecliptic(Body::Earth, jd);
            let eq = ephemeris::ecliptic_to_equatorial(geo);
            let ra = eq.y.atan2(eq.x);
            let dec = eq.z.atan2(eq.x.hypot(eq.y));
            Some(ephemerides_gen::horizontal_coords(ra, dec, jd, site))
        }
    }
}

fn radec_unit(ra: f64, dec: f64) -> Vec3 {
    Vec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin())
}

/// Azimut et hauteur du point d'écran `(x, y)`.
pub fn unproject(camera: SkyCamera, width: u32, height: u32, x: f32, y: f32) -> Option<(f64, f64)> {
    let (look, right, up) = camera_basis(camera);
    let fov = fov_deg(camera.zoom).to_radians();
    let focal = (f64::from(width) * 0.5) / (fov * 0.5).tan();
    if focal.abs() < 1e-6 {
        return None;
    }
    let dx = (f64::from(x) - f64::from(width) * 0.5) / focal;
    let dy = -(f64::from(y) - f64::from(height) * 0.5) / focal;
    let v = (look + right * dx + up * dy).normalized();
    let alt = v.z.clamp(-1.0, 1.0).asin().to_degrees();
    let az = v.x.atan2(v.y).to_degrees().rem_euclid(360.0);
    Some((az, alt))
}

fn north_screen_angle(
    camera: SkyCamera,
    width: u32,
    height: u32,
    ra: f64,
    dec: f64,
    jd: f64,
    site: &ObserverSite,
) -> f32 {
    let (nx, ny, _, _) = north_basis(camera, width, height, ra, dec, jd, site);
    disk_rotation(nx, ny)
}

/// Angle à passer à `blit_rotated`. À 0, le nord de l'image reste en haut.
/// `atan2(ny, nx)` vaut −π/2 quand le nord écran est vers le haut.
fn disk_rotation(nx: f32, ny: f32) -> f32 {
    ny.atan2(nx) + std::f32::consts::FRAC_PI_2
}

fn north_basis(
    camera: SkyCamera,
    width: u32,
    height: u32,
    ra: f64,
    dec: f64,
    jd: f64,
    site: &ObserverSite,
) -> (f32, f32, f32, f32) {
    let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
    let (az_n, alt_n) = ephemerides_gen::horizontal_coords(ra, (dec + 0.002).min(1.55), jd, site);
    let Some((x0, y0)) = project(camera, width, height, az, alt) else {
        return (0.0, -1.0, -1.0, 0.0);
    };
    let Some((xn, yn)) = project(camera, width, height, az_n, alt_n) else {
        return (0.0, -1.0, -1.0, 0.0);
    };
    let mut nx = xn - x0;
    let mut ny = yn - y0;
    let len = (nx * nx + ny * ny).sqrt().max(1e-4);
    nx /= len;
    ny /= len;
    // Nord en haut : l'est céleste est à gauche.
    let ex = ny;
    let ey = -nx;
    (nx, ny, ex, ey)
}

fn paint_sky(image: &mut RgbaImage, camera: SkyCamera, sun_alt: f64) {
    let w = image.width();
    let h = image.height();
    let day = day_amount(sun_alt);
    let twilight = twilight_amount(sun_alt);
    for y in 0..h {
        // Hauteur approximative de la rangée : haut = plus haut dans le ciel.
        let t = y as f32 / h.max(1) as f32;
        let zenith_w = (1.0 - t).powf(1.35);
        let day_rgb = mix_rgb([0x8E, 0xC0, 0xE8], [0xFA, 0xFB, 0xF3], 1.0 - zenith_w);
        let night_rgb = [0, 0, 0];
        let tw_horizon = if sun_alt >= 0.0 {
            [255, 170, 90]
        } else {
            [255, 120, 70]
        };
        let tw_rgb = mix_rgb([18, 22, 48], tw_horizon, 1.0 - zenith_w);
        let mut rgb = mix_rgb(night_rgb, day_rgb, day);
        rgb = mix_rgb(rgb, tw_rgb, twilight * (1.0 - day * 0.35));
        for x in 0..w {
            image.put_pixel(x, y, Rgba([rgb[0], rgb[1], rgb[2], 255]));
        }
    }
    let _ = camera;
}

fn day_amount(sun_alt: f64) -> f32 {
    (((sun_alt + 6.0) / 12.0).clamp(0.0, 1.0)) as f32
}

fn twilight_amount(sun_alt: f64) -> f32 {
    if sun_alt <= -18.0 || sun_alt >= 8.0 {
        0.0
    } else if sun_alt < -6.0 {
        ((sun_alt + 18.0) / 12.0) as f32
    } else if sun_alt < 0.0 {
        1.0
    } else {
        ((8.0 - sun_alt) / 8.0) as f32
    }
}

/// Hauteur de l'œil au-dessus du sol, en mètres.
const EYE_HEIGHT_M: f64 = 1.7;

/// Sol en perspective dans la même caméra que le ciel.
/// PNG `terre_jour` / `terre_nuit` : conservés, non dessinés pour l'instant.
fn paint_ground(image: &mut RgbaImage, camera: SkyCamera, sun_az: f64, sun_alt: f64) {
    let width = image.width();
    let height = image.height();
    let (look, right, up) = camera_basis(camera);
    let fov = fov_deg(camera.zoom).to_radians();
    let focal = (f64::from(width) * 0.5) / (fov * 0.5).tan();
    if !focal.is_finite() || focal.abs() < 1e-6 {
        return;
    }
    let sun_dir = altaz_vec(sun_az, sun_alt);
    let half_w = f64::from(width) * 0.5;
    let half_h = f64::from(height) * 0.5;
    for y in 0..height {
        let dy = -(f64::from(y) + 0.5 - half_h) / focal;
        for x in 0..width {
            let dx = (f64::from(x) + 0.5 - half_w) / focal;
            let dir = (look + right * dx + up * dy).normalized();
            // Sous l'horizon géométrique : le rayon touche le sol.
            if dir.z >= -1e-5 {
                continue;
            }
            let rgb = shade_ground_pixel(dir, sun_dir, sun_alt);
            image.put_pixel(x, y, Rgba([rgb[0], rgb[1], rgb[2], 255]));
        }
    }
}

fn shade_ground_pixel(dir: Vec3, sun_dir: Vec3, sun_alt: f64) -> [u8; 3] {
    let (east, north, dist) = ground_hit(dir);
    let normal = ground_normal(east, north, dist);
    let day = day_amount(sun_alt);
    let twilight = twilight_amount(sun_alt);
    let sun_up = (((sun_alt + 1.5) / 6.0).clamp(0.0, 1.0)) as f32;
    let ndotl = normal.dot(sun_dir).max(0.0) as f32;

    let ambient = 0.04 + 0.28 * day + 0.16 * twilight * (1.0 - 0.55 * day);
    let diffuse = ndotl * sun_up * (0.38 + 0.42 * day);
    let mut light = (ambient + diffuse).clamp(0.0, 1.2);
    if sun_alt <= -12.0 {
        // Nuit astronomique : le sol reste presque noir.
        let deep = ((-12.0 - sun_alt) / 6.0).clamp(0.0, 1.0) as f32;
        light *= 1.0 - 0.92 * deep;
    }

    let day_albedo = [46.0, 104.0, 48.0];
    let night_albedo = [5.0, 7.0, 5.0];
    let tw_albedo = [58.0, 62.0, 34.0];
    let mut albedo = [
        night_albedo[0] + (day_albedo[0] - night_albedo[0]) * day,
        night_albedo[1] + (day_albedo[1] - night_albedo[1]) * day,
        night_albedo[2] + (day_albedo[2] - night_albedo[2]) * day,
    ];
    let tw_mix = twilight * (1.0 - day);
    albedo = [
        albedo[0] + (tw_albedo[0] - albedo[0]) * tw_mix,
        albedo[1] + (tw_albedo[1] - albedo[1]) * tw_mix,
        albedo[2] + (tw_albedo[2] - albedo[2]) * tw_mix,
    ];

    let warm = twilight * sun_up;
    let tint = [1.0 + 0.22 * warm, 1.0 - 0.02 * warm, 1.0 - 0.28 * warm];
    let mut rgb = [
        albedo[0] * light * tint[0],
        albedo[1] * light * tint[1],
        albedo[2] * light * tint[2],
    ];

    let haze = (1.0 - (-dist / 1100.0).exp()) as f32;
    let haze_rgb = if sun_alt >= 6.0 {
        [142.0, 168.0, 158.0]
    } else if sun_alt >= -6.0 {
        [96.0, 62.0, 44.0]
    } else {
        [3.0, 4.0, 5.0]
    };
    let haze_w = haze * (0.18 + 0.42 * day + 0.22 * twilight);
    for i in 0..3 {
        rgb[i] = rgb[i] + (haze_rgb[i] - rgb[i]) * haze_w;
    }
    [
        rgb[0].round().clamp(0.0, 255.0) as u8,
        rgb[1].round().clamp(0.0, 255.0) as u8,
        rgb[2].round().clamp(0.0, 255.0) as u8,
    ]
}

fn ground_hit(dir: Vec3) -> (f64, f64, f64) {
    let mut t = EYE_HEIGHT_M / -dir.z;
    let mut east = dir.x * t;
    let mut north = dir.y * t;
    let relief = ground_height(east, north);
    let t_relief = (EYE_HEIGHT_M - relief) / -dir.z;
    if t_relief > 0.05 {
        t = t_relief;
        east = dir.x * t;
        north = dir.y * t;
    }
    let dist = (east * east + north * north).sqrt();
    (east, north, dist)
}

fn ground_height(east: f64, north: f64) -> f64 {
    let dist = (east * east + north * north).sqrt();
    let near = 1.0 / (1.0 + dist / 280.0);
    let hills = 7.0 * (east * 0.016).sin() * (north * 0.013).cos()
        + 3.2 * ((east * 0.7 + north) * 0.038).sin()
        + 1.4 * ((north * 0.8 - east) * 0.07).cos();
    hills * (0.22 + 0.78 * near)
}

fn ground_normal(east: f64, north: f64, dist: f64) -> Vec3 {
    let step = (0.8 + dist * 0.01).clamp(0.8, 12.0);
    let h = ground_height(east, north);
    let hx = ground_height(east + step, north);
    let hy = ground_height(east, north + step);
    Vec3::new(-(hx - h) / step, -(hy - h) / step, 1.0).normalized()
}

/// Magnitude limite imposée par la luminosité du ciel.
/// La nuit, c'est la limite du zoom. Le jour, vers −3,6 : Vénus reste visible, pas les étoiles faibles à l'œil nu.
pub fn sky_limiting_magnitude(sun_alt: f64, night_limit: f32) -> f32 {
    let day_limit = -3.6;
    let t = ((sun_alt + 18.0) / 26.0).clamp(0.0, 1.0) as f32;
    let smooth = t * t * (3.0 - 2.0 * t);
    night_limit + (day_limit - night_limit) * smooth
}

/// Opacité d'un astre selon sa magnitude et la luminosité du ciel.
/// De jour, un astre plus faible que la limite n'est pas dessiné.
pub fn sky_object_opacity(mag: f32, sun_alt: f64, night_limit: f32) -> f32 {
    let sky_limit = sky_limiting_magnitude(sun_alt, night_limit);
    let over = mag - sky_limit;
    // Plus faible que la limite du ciel : invisible. Un peu plus brillant : encore plein.
    if over >= 0.0 {
        0.0
    } else if over <= -0.30 {
        1.0
    } else {
        (-over / 0.30).clamp(0.0, 1.0)
    }
}

/// Planète trop petite pour un disque : point d'œil nu, sans le portrait d'étoile brillante.
fn paint_planet_point(
    image: &mut RgbaImage,
    x: f32,
    y: f32,
    mag: f32,
    color: [u8; 3],
    opacity: f32,
) {
    if opacity < 0.12 {
        return;
    }
    let bright = ((1.0 - mag) / 6.0).clamp(0.18, 1.0);
    let core = (1.35 + 1.35 * bright).max(1.8);
    let halo = core * 2.4;
    let alpha = (opacity * 255.0).round().clamp(0.0, 255.0) as u8;
    let x0 = (x - halo - 1.0).floor() as i32;
    let y0 = (y - halo - 1.0).floor() as i32;
    let x1 = (x + halo + 1.0).ceil() as i32;
    let y1 = (y + halo + 1.0).ceil() as i32;
    for py in y0..=y1 {
        for px in x0..=x1 {
            let d = (px as f32 + 0.5 - x).hypot(py as f32 + 0.5 - y);
            if d > halo {
                continue;
            }
            if d <= core {
                blend(
                    image,
                    px,
                    py,
                    [
                        color[0].max(220),
                        color[1].max(220),
                        color[2].max(210),
                        alpha,
                    ],
                );
            } else {
                let t = 1.0 - (d - core) / (halo - core).max(0.2);
                let a = (f32::from(alpha) * t * t * 0.55).round() as u8;
                if a > 2 {
                    blend(image, px, py, [color[0], color[1], color[2], a]);
                }
            }
        }
    }
}

/// Nom de phase et fraction éclairée de la Lune.
pub fn moon_phase_label(jd: f64) -> (&'static str, f64) {
    let illuminated = ephemeris::appearance(Body::Moon, jd).illuminated;
    let waxing = moon_is_waxing(jd);
    let name = if illuminated < 0.03 {
        "Nouvelle Lune"
    } else if illuminated > 0.97 {
        "Pleine Lune"
    } else if (illuminated - 0.5).abs() <= 0.06 {
        if waxing {
            "Premier quartier"
        } else {
            "Dernier quartier"
        }
    } else if illuminated < 0.5 {
        if waxing {
            "Premier croissant"
        } else {
            "Dernier croissant"
        }
    } else if waxing {
        "Gibbeuse croissante"
    } else {
        "Gibbeuse décroissante"
    };
    (name, illuminated)
}

fn moon_is_waxing(jd: f64) -> bool {
    let moon = ephemeris::moon_geocentric_j2000(jd);
    let earth = ephemeris::heliocentric(Body::Earth, jd);
    let moon_ra = moon.y.atan2(moon.x);
    let sun_ra = (-earth.y).atan2(-earth.x);
    (moon_ra - sun_ra).rem_euclid(std::f64::consts::TAU) < std::f64::consts::PI
}

#[cfg(test)]
pub fn sky_sample(sun_alt: f64) -> [u8; 3] {
    let day = day_amount(sun_alt);
    mix_rgb([0, 0, 0], [0x8E, 0xC0, 0xE8], day)
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (f32::from(a[0]) * (1.0 - t) + f32::from(b[0]) * t).round() as u8,
        (f32::from(a[1]) * (1.0 - t) + f32::from(b[1]) * t).round() as u8,
        (f32::from(a[2]) * (1.0 - t) + f32::from(b[2]) * t).round() as u8,
    ]
}

fn egui_rgb(r: u8, g: u8, b: u8) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

fn on_canvas(width: u32, height: u32, x: f32, y: f32, pad: f32) -> bool {
    x >= -pad && y >= -pad && x <= width as f32 + pad && y <= height as f32 + pad
}

/// Étoile la plus proche du pixel, pour le clic GPU. Le nom n'est lu qu'ici.
pub fn pick_star(
    camera: SkyCamera,
    width: u32,
    height: u32,
    px: f32,
    py: f32,
    jd: f64,
    site: &ObserverSite,
    reach_px: f32,
) -> Option<SkyHit> {
    let mag_limit = mag_limit_for_zoom(camera.zoom);
    let (sun_ra, sun_dec, _) = ephemerides_gen::sun_equatorial_at(jd);
    let (_, sun_alt) = ephemerides_gen::horizontal_coords(sun_ra, sun_dec, jd, site);
    let mut best: Option<(f32, SkyHit)> = None;
    let mut consider = |ra: f64, dec: f64, mag: f32, bv: Option<f32>| {
        if mag > mag_limit {
            return;
        }
        let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
        if alt < HORIZON_DEG {
            return;
        }
        let Some((x, y)) = project(camera, width, height, az, alt) else {
            return;
        };
        let fade = sky_object_opacity(mag, sun_alt, mag_limit);
        if fade < 0.12 {
            return;
        }
        let d = (x - px).hypot(y - py);
        if d <= reach_px && best.as_ref().is_none_or(|(best_d, _)| d < *best_d) {
            best = Some((
                d,
                SkyHit {
                    x,
                    y,
                    az_deg: az,
                    alt_deg: alt,
                    radius_px: 10.0,
                    target: SkyTarget::Star { ra, dec },
                    name: String::new(),
                    mag,
                    bv,
                },
            ));
        }
    };
    star_catalog::visit_hyg(|ra, dec, mag, bv| consider(ra, dec, mag, bv));
    if mag_limit > 8.0 {
        star_catalog::visit_faint(|ra, dec, mag, bv| consider(ra, dec, mag, bv));
    }
    best.map(|(_, mut hit)| {
        if let SkyTarget::Star { ra, dec } = hit.target {
            hit.name = star_catalog::name_at(ra, dec);
        }
        hit
    })
}

/// Reprojette une étoile déjà sélectionnée, pour le cercle rouge pendant le pan.
pub fn project_star(
    camera: SkyCamera,
    width: u32,
    height: u32,
    ra: f64,
    dec: f64,
    jd: f64,
    site: &ObserverSite,
) -> Option<SkyHit> {
    let (az, alt) = ephemerides_gen::horizontal_coords(ra, dec, jd, site);
    let (x, y) = project(camera, width, height, az, alt)?;
    let (mag, bv) = star_catalog::props_at(ra, dec).unwrap_or((0.0, None));
    Some(SkyHit {
        x,
        y,
        az_deg: az,
        alt_deg: alt,
        radius_px: 10.0,
        target: SkyTarget::Star { ra, dec },
        name: star_catalog::name_at(ra, dec),
        mag,
        bv,
    })
}

fn paint_sun(image: &mut RgbaImage, cx: f32, cy: f32, radius: f32) {
    paint_sun_disk(image, cx, cy, radius, None);
}

/// Couronne hors du disque lunaire, pour que le Soleil reste une source de lumière pendant l'occultation.
fn paint_sun_corona(
    image: &mut RgbaImage,
    cx: f32,
    cy: f32,
    radius: f32,
    moon_x: f32,
    moon_y: f32,
    moon_r: f32,
) {
    paint_sun_disk(
        image,
        cx,
        cy,
        radius,
        Some((moon_x, moon_y, moon_r.max(1.0))),
    );
}

fn paint_sun_disk(
    image: &mut RgbaImage,
    cx: f32,
    cy: f32,
    radius: f32,
    hide_inside: Option<(f32, f32, f32)>,
) {
    let r = radius.max(2.0);
    let glow = r * 8.5;
    let x0 = (cx - glow).floor() as i32;
    let y0 = (cy - glow).floor() as i32;
    let x1 = (cx + glow).ceil() as i32;
    let y1 = (cy + glow).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            if d > glow {
                continue;
            }
            if let Some((mx, my, mr)) = hide_inside {
                let md = (x as f32 + 0.5 - mx).hypot(y as f32 + 0.5 - my);
                if md <= mr {
                    continue;
                }
                if d <= r {
                    continue;
                }
            }
            if d <= r {
                let limb = (d / r).clamp(0.0, 1.0);
                let shade = 1.0 - 0.10 * limb * limb;
                blend(
                    image,
                    x,
                    y,
                    [
                        255,
                        (252.0 * shade) as u8,
                        (214.0 * shade) as u8,
                        255,
                    ],
                );
            } else {
                let t = 1.0 - (d - r) / (glow - r);
                let core = (t * t * 230.0) as u8;
                let halo = (t.powf(1.35) * 150.0) as u8;
                let a = core.max(halo);
                blend(image, x, y, [255, 236, 170, a]);
            }
        }
    }
}

fn paint_lunar_shadow(moon: &mut RgbaImage, shadow: &ephemerides_gen::LunarShadowView, radius: i32) {
    let w = moon.width() as f32;
    let h = moon.height() as f32;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let km_per_px = shadow.moon_radius_km / f64::from(radius.max(1));
    let sx = cx + (shadow.shadow_east_km / km_per_px) as f32;
    let sy = cy - (shadow.shadow_north_km / km_per_px) as f32;
    let umbra = (shadow.umbra_radius_km / km_per_px) as f32;
    let penumbra = (shadow.penumbra_radius_km / km_per_px) as f32;
    for y in 0..moon.height() {
        for x in 0..moon.width() {
            let px = moon.get_pixel_mut(x, y);
            if px.0[3] < 8 {
                continue;
            }
            let d = ((x as f32 + 0.5 - sx).hypot(y as f32 + 0.5 - sy)).max(0.0);
            if d <= umbra {
                px.0[0] = (f32::from(px.0[0]) * 0.18) as u8;
                px.0[1] = (f32::from(px.0[1]) * 0.12) as u8;
                px.0[2] = (f32::from(px.0[2]) * 0.10) as u8;
            } else if d <= penumbra {
                let t = ((d - umbra) / (penumbra - umbra).max(1.0)).clamp(0.0, 1.0);
                let k = 0.35 + 0.65 * t;
                px.0[0] = (f32::from(px.0[0]) * k) as u8;
                px.0[1] = (f32::from(px.0[1]) * k) as u8;
                px.0[2] = (f32::from(px.0[2]) * (k + 0.05).min(1.0)) as u8;
            }
        }
    }
}

fn scale_rgba(image: &mut RgbaImage, factor: f32) {
    if (factor - 1.0).abs() < 1e-3 {
        return;
    }
    for px in image.pixels_mut() {
        if px.0[3] == 0 {
            continue;
        }
        px.0[0] = (f32::from(px.0[0]) * factor).round().clamp(0.0, 255.0) as u8;
        px.0[1] = (f32::from(px.0[1]) * factor).round().clamp(0.0, 255.0) as u8;
        px.0[2] = (f32::from(px.0[2]) * factor).round().clamp(0.0, 255.0) as u8;
    }
}

fn blit_rotated(dst: &mut RgbaImage, src: &RgbaImage, cx: f32, cy: f32, angle: f32) {
    let sw = src.width() as f32;
    let sh = src.height() as f32;
    let rad = angle;
    let cos = rad.cos();
    let sin = rad.sin();
    let reach = (sw.hypot(sh)) * 0.5 + 2.0;
    let x0 = (cx - reach).floor() as i32;
    let y0 = (cy - reach).floor() as i32;
    let x1 = (cx + reach).ceil() as i32;
    let y1 = (cy + reach).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            // Image source nord en haut : on tourne pour aligner le nord céleste.
            let sx = cos * dx + sin * dy + sw * 0.5;
            let sy = -sin * dx + cos * dy + sh * 0.5;
            let sample = sample_rgba(src, sx, sy);
            if sample[3] < 2 {
                continue;
            }
            blend(dst, x, y, sample);
        }
    }
}

fn blit_sprite(
    dst: &mut RgbaImage,
    src: &RgbaImage,
    cx: f32,
    cy: f32,
    side: f32,
    tint: [u8; 3],
    alpha: u8,
    weight: f32,
) {
    if weight <= 0.01 || side < 0.5 {
        return;
    }
    let half = side * 0.5;
    let x0 = (cx - half).floor() as i32;
    let y0 = (cy - half).floor() as i32;
    let x1 = (cx + half).ceil() as i32;
    let y1 = (cy + half).ceil() as i32;
    let a_scale = f32::from(alpha) / 255.0 * weight;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let u = (x as f32 + 0.5 - (cx - half)) / side * src.width() as f32;
            let v = (y as f32 + 0.5 - (cy - half)) / side * src.height() as f32;
            let s = sample_rgba(src, u, v);
            let a = (f32::from(s[3]) * a_scale).round().clamp(0.0, 255.0) as u8;
            if a < 2 {
                continue;
            }
            blend(
                dst,
                x,
                y,
                [
                    ((u16::from(s[0]) * u16::from(tint[0])) / 255) as u8,
                    ((u16::from(s[1]) * u16::from(tint[1])) / 255) as u8,
                    ((u16::from(s[2]) * u16::from(tint[2])) / 255) as u8,
                    a,
                ],
            );
        }
    }
}

fn blit_color_image(dst: &mut RgbaImage, src: &egui::ColorImage, cx: f32, cy: f32, side: f32) {
    let half = side * 0.5;
    let x0 = (cx - half).floor() as i32;
    let y0 = (cy - half).floor() as i32;
    let x1 = (cx + half).ceil() as i32;
    let y1 = (cy + half).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let u = ((x as f32 + 0.5 - (cx - half)) / side).clamp(0.0, 0.999);
            let v = ((y as f32 + 0.5 - (cy - half)) / side).clamp(0.0, 0.999);
            let ix = (u * src.size[0] as f32) as usize;
            let iy = (v * src.size[1] as f32) as usize;
            let px = src.pixels[iy * src.size[0] + ix];
            if px.a() < 2 {
                continue;
            }
            blend(dst, x, y, [px.r(), px.g(), px.b(), px.a()]);
        }
    }
}

fn paint_spikes(image: &mut RgbaImage, cx: f32, cy: f32, mag: f32, light_gain: f64, alpha: u8) {
    let length = telescope_optics::spike_length_pts(mag) * telescope_optics::spike_gain(light_gain);
    if length < 3.0 {
        return;
    }
    let steps = 18;
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        let fade = (1.0 - t).powf(1.35);
        let a = ((f32::from(alpha) * fade).round() as u8).max(1);
        let d = length * t;
        for (dx, dy) in [(d, 0.0), (-d, 0.0), (0.0, d), (0.0, -d)] {
            blend(image, (cx + dx) as i32, (cy + dy) as i32, [255, 255, 255, a]);
        }
    }
}

fn fill_circle(image: &mut RgbaImage, cx: f32, cy: f32, radius: f32, color: [u8; 4]) {
    let r = radius.max(0.5);
    let x0 = (cx - r - 1.0).floor() as i32;
    let y0 = (cy - r - 1.0).floor() as i32;
    let x1 = (cx + r + 1.0).ceil() as i32;
    let y1 = (cy + r + 1.0).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
            if d <= r {
                blend(image, x, y, color);
            }
        }
    }
}

fn sample_rgba(image: &RgbaImage, x: f32, y: f32) -> [u8; 4] {
    if x < 0.0 || y < 0.0 || x >= image.width() as f32 || y >= image.height() as f32 {
        return [0, 0, 0, 0];
    }
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(image.width() - 1);
    let y1 = (y0 + 1).min(image.height() - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let p00 = image.get_pixel(x0, y0).0;
    let p10 = image.get_pixel(x1, y0).0;
    let p01 = image.get_pixel(x0, y1).0;
    let p11 = image.get_pixel(x1, y1).0;
    let mut out = [0_u8; 4];
    for i in 0..4 {
        let top = f32::from(p00[i]) * (1.0 - tx) + f32::from(p10[i]) * tx;
        let bot = f32::from(p01[i]) * (1.0 - tx) + f32::from(p11[i]) * tx;
        out[i] = (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn blend(image: &mut RgbaImage, x: i32, y: i32, src: [u8; 4]) {
    if x < 0 || y < 0 || x >= image.width() as i32 || y >= image.height() as i32 {
        return;
    }
    let dst = image.get_pixel_mut(x as u32, y as u32);
    let sa = f32::from(src[3]) / 255.0;
    if sa <= 0.0 {
        return;
    }
    let da = f32::from(dst.0[3]) / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return;
    }
    for i in 0..3 {
        let s = f32::from(src[i]) / 255.0;
        let d = f32::from(dst.0[i]) / 255.0;
        dst.0[i] = (((s * sa + d * da * (1.0 - sa)) / out_a) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    dst.0[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnitude_limit_is_linear_until_eighty() {
        assert!((mag_limit_for_zoom(0.5) - 6.0).abs() < 1e-4);
        assert!((mag_limit_for_zoom(1.0) - 6.0).abs() < 1e-4);
        assert!((mag_limit_for_zoom(80.0) - 12.0).abs() < 1e-4);
        assert!((mag_limit_for_zoom(3000.0) - 12.0).abs() < 1e-4);
        let mid = mag_limit_for_zoom(40.5);
        assert!(mid > 8.5 && mid < 9.5, "milieu {mid}");
    }

    #[test]
    fn night_sky_is_black_and_day_sky_is_blue() {
        let night = sky_sample(-20.0);
        assert_eq!(night, [0, 0, 0]);
        let day = sky_sample(20.0);
        assert!(day[2] > day[0], "ciel de jour bleu, obtenu {day:?}");
    }

    #[test]
    fn ground_is_green_by_day_and_dark_by_night() {
        let camera = SkyCamera {
            look_az_deg: 180.0,
            look_alt_deg: 0.0,
            zoom: 1.0,
        };
        let sky = Rgba([20, 40, 180, 255]);
        let mut day = RgbaImage::from_pixel(160, 90, sky);
        paint_ground(&mut day, camera, 180.0, 40.0);
        let day_px = day.get_pixel(80, 82).0;
        assert!(
            day_px[1] > day_px[0] && day_px[1] > day_px[2] && day_px[1] > 40,
            "sol de jour vert, obtenu {day_px:?}"
        );

        let mut night = RgbaImage::from_pixel(160, 90, sky);
        paint_ground(&mut night, camera, 180.0, -25.0);
        let night_px = night.get_pixel(80, 82).0;
        assert!(
            night_px[0] < 16 && night_px[1] < 16 && night_px[2] < 16,
            "sol de nuit sombre, obtenu {night_px:?}"
        );
    }

    #[test]
    fn ground_horizon_follows_unproject() {
        let camera = SkyCamera {
            look_az_deg: 40.0,
            look_alt_deg: 12.0,
            zoom: 1.0,
        };
        let sky = Rgba([10, 20, 200, 255]);
        let mut image = RgbaImage::from_pixel(200, 120, sky);
        paint_ground(&mut image, camera, 90.0, 30.0);
        let mut saw_ground = false;
        let mut saw_sky = false;
        for y in 0..image.height() {
            for x in 0..image.width() {
                let Some((_, alt)) = unproject(
                    camera,
                    image.width(),
                    image.height(),
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                ) else {
                    continue;
                };
                let px = image.get_pixel(x, y).0;
                if alt > 0.6 {
                    assert_eq!(px, sky.0, "au-dessus de l'horizon, pixel ({x},{y}) alt {alt}");
                    saw_sky = true;
                } else if alt < -0.6 {
                    assert_ne!(px, sky.0, "sous l'horizon, pixel ({x},{y}) alt {alt}");
                    saw_ground = true;
                }
            }
        }
        assert!(saw_sky && saw_ground, "la vue doit montrer ciel et sol");

        let high = SkyCamera {
            look_az_deg: 40.0,
            look_alt_deg: 42.0,
            zoom: 1.0,
        };
        let mut up = RgbaImage::from_pixel(200, 120, sky);
        paint_ground(&mut up, high, 90.0, 30.0);
        let bottom = up.get_pixel(100, 119).0;
        let (_, bottom_alt) = unproject(high, 200, 120, 100.5, 119.5).unwrap();
        assert!(
            bottom_alt > 0.6,
            "en visant haut, le bas de l'image reste au-dessus de l'horizon, alt {bottom_alt}"
        );
        assert_eq!(bottom, sky.0, "pas de sol collé en bas quand on vise le ciel");
    }

    #[test]
    fn daytime_hides_faint_stars_and_keeps_venus() {
        let night_limit = mag_limit_for_zoom(1.0);
        let star = sky_object_opacity(4.5, 40.0, night_limit);
        assert!(
            star < 0.01,
            "de jour, une étoile de magnitude 4,5 doit disparaître, opacité {star}"
        );
        let jupiter = sky_object_opacity(-2.4, 40.0, night_limit);
        assert!(
            jupiter < 0.12,
            "de jour, Jupiter vers −2,4 doit disparaître, opacité {jupiter}"
        );
        let venus = sky_object_opacity(-4.2, 40.0, night_limit);
        assert!(
            (venus - 1.0).abs() < 1e-4,
            "Vénus reste pleine de jour, opacité {venus}"
        );
        let night = sky_object_opacity(4.5, -20.0, night_limit);
        assert!(night > 0.9, "la nuit, l'étoile revient, opacité {night}");
        let twilight_faint = sky_object_opacity(4.5, -8.0, night_limit);
        let twilight_bright = sky_object_opacity(0.2, -8.0, night_limit);
        assert!(
            twilight_bright > twilight_faint,
            "au crépuscule, l'étoile brillante {twilight_bright} dépasse la faible {twilight_faint}"
        );
        assert!(sky_limiting_magnitude(-20.0, night_limit) > 4.5);
        assert!(sky_limiting_magnitude(30.0, night_limit) < -3.0);
    }

    #[test]
    fn full_moon_phase_label_and_disk() {
        let dt = chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2012, 5, 6, 3, 35, 0).unwrap();
        let jd = ephemeris::julian_day_utc(dt);
        let (phase, illuminated) = moon_phase_label(jd);
        assert_eq!(phase, "Pleine Lune");
        assert!(illuminated > 0.97, "fraction {illuminated}");
        let mut composer = SkyComposer::new();
        let img = composer.disk_image(Body::Moon, jd, 36);
        let mut max = 0_u8;
        for px in img.pixels() {
            if px.0[3] < 200 {
                continue;
            }
            max = max.max(px.0[0]).max(px.0[1]).max(px.0[2]);
        }
        assert!(max > 180, "pleine lune trop sombre, max {max}");
    }

    #[test]
    fn moon_night_side_stays_dark() {
        let dt = chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2012, 5, 13, 4, 0, 0).unwrap();
        let jd = ephemeris::julian_day_utc(dt);
        let illuminated = ephemeris::appearance(Body::Moon, jd).illuminated;
        assert!(
            illuminated < 0.75,
            "cette date doit montrer un côté nuit, éclairée {illuminated}"
        );
        let mut composer = SkyComposer::new();
        let img = composer.disk_image(Body::Moon, jd, 36);
        let mut darkest = 255_u8;
        let mut bright = 0_u8;
        for px in img.pixels() {
            if px.0[3] < 200 {
                continue;
            }
            let peak = px.0[0].max(px.0[1]).max(px.0[2]);
            darkest = darkest.min(peak);
            bright = bright.max(peak);
        }
        assert!(bright > 120, "le côté jour reste clair, max {bright}");
        assert!(
            darkest < 28,
            "le côté nuit doit rester sombre, min {darkest}"
        );
    }

    #[test]
    fn sun_disk_is_brighter_than_a_planet_disk_sample() {
        let mut image = RgbaImage::from_pixel(80, 80, Rgba([90, 140, 200, 255]));
        paint_sun(&mut image, 40.0, 40.0, 8.0);
        let core = image.get_pixel(40, 40).0;
        let glow = image.get_pixel(58, 40).0;
        assert!(
            core[0] > 240 && core[1] > 230,
            "cœur solaire trop terne {core:?}"
        );
        assert!(
            glow[0] > 140 && glow[0] > glow[2],
            "le Soleil doit éclairer autour du disque, obtenu {glow:?}"
        );
    }

    #[test]
    fn disk_north_up_needs_no_extra_turn() {
        let up = disk_rotation(0.0, -1.0);
        assert!(up.abs() < 1e-5, "nord en haut, angle {up}");
        let right = disk_rotation(1.0, 0.0);
        assert!(
            (right - std::f32::consts::FRAC_PI_2).abs() < 1e-5,
            "nord à droite, angle {right}"
        );
    }

    #[test]
    fn uranus_stays_visible_at_night_and_zoom_one() {
        let dt = chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2027, 10, 19, 2, 3, 0).unwrap();
        let jd = ephemeris::julian_day_utc(dt);
        let app = ephemeris::appearance(Body::Uranus, jd);
        let mag = vision::body_magnitude(Body::Uranus, jd, &app) as f32;
        assert!(
            mag < mag_limit_for_zoom(1.0),
            "Uranus {mag} doit tenir dans la limite de nuit à 1×"
        );
        let night = sky_object_opacity(mag, -20.0, mag_limit_for_zoom(1.0));
        assert!(
            night > 0.9,
            "Uranus magnitude {mag} doit rester visible la nuit à 1×, opacité {night}"
        );
        let day = sky_object_opacity(mag, 40.0, mag_limit_for_zoom(1.0));
        assert!(day < 0.01, "Uranus doit disparaître de jour, opacité {day}");
    }

    #[test]
    fn tracked_star_moves_with_time() {
        let site = ObserverSite {
            lat_deg: 46.8,
            lon_deg: -71.2,
            city: String::new(),
            country: String::new(),
            source: String::new(),
        };
        let target = SkyTarget::Star {
            ra: 1.2,
            dec: 0.4,
        };
        let store = crate::comet_catalog::new_store();
        let a = target_horizontal(&target, 2_460_000.5, &site, &store).unwrap();
        let b = target_horizontal(&target, 2_460_000.5 + 1.0 / 24.0, &site, &store).unwrap();
        let moved = (a.0 - b.0).abs() + (a.1 - b.1).abs();
        assert!(moved > 1.0, "une étoile doit changer d'azimut ou de hauteur, écart {moved}");
    }

    #[test]
    fn rotated_disk_puts_image_north_along_sky_north() {
        let mut src = RgbaImage::new(21, 21);
        // Marqueur au nord de l'image, nord en haut.
        src.put_pixel(10, 2, Rgba([255, 0, 0, 255]));
        let mut dst = RgbaImage::new(41, 41);
        // Nord du ciel vers la droite de l'écran.
        blit_rotated(&mut dst, &src, 20.0, 20.0, disk_rotation(1.0, 0.0));
        let mut best = (0_u32, 0_u32, 0_u8);
        for y in 0..dst.height() {
            for x in 0..dst.width() {
                let r = dst.get_pixel(x, y).0[0];
                if r > best.2 {
                    best = (x, y, r);
                }
            }
        }
        assert!(best.2 > 200, "marqueur nord introuvable");
        assert!(
            best.0 > 24 && best.1.abs_diff(20) <= 2,
            "le nord de l'image doit suivre le nord du ciel, obtenu ({}, {})",
            best.0,
            best.1
        );
    }
}
