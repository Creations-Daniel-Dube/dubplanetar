// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-28        *
// ***************************************************
//! Compositeur hors écran du ciel d'enregistrement : couleur, objets, paysage.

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
pub const MAG_NAKED: f32 = 5.0;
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

/// Limite de magnitude : 5 sous 1×, linéaire jusqu'à 12 à 80×, puis 12.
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

struct Decor {
    image: RgbaImage,
    skyline_y: f32,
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
    moon_bump: Option<Arc<HeightMap>>,
    moon_bump_loaded: bool,
    disks: Vec<DiskCache>,
    decor_day: Option<Decor>,
    decor_night: Option<Decor>,
    decor_loaded: bool,
}

impl SkyComposer {
    pub fn new() -> Self {
        Self {
            sprites: star_sprite::sprite_rgba(),
            maps: HashMap::new(),
            moon_bump: None,
            moon_bump_loaded: false,
            disks: Vec::new(),
            decor_day: None,
            decor_night: None,
            decor_loaded: false,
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
        let (_, sun_alt) = ephemerides_gen::horizontal_coords(sun_ra, sun_dec, jd, site);
        paint_sky(&mut image, camera, sun_alt);

        let mut hits = Vec::new();
        let mag_limit = mag_limit_for_zoom(camera.zoom);
        let star_fade = star_visibility(sun_alt);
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
            let fade = if mag > 1.5 { star_fade } else { 1.0 };
            if fade < 0.04 {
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
        self.paint_decor(&mut image, camera, sun_alt);
        (image, hits)
    }

    fn ensure_assets(&mut self) {
        if !self.decor_loaded {
            self.decor_day = load_decor("terre_jour");
            self.decor_night = load_decor("terre_nuit");
            self.decor_loaded = true;
        }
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
                let fade = if mag > 2.0 {
                    star_visibility(sun_alt).max(0.35)
                } else {
                    1.0
                };
                let [r, g, b] = body.albedo();
                self.paint_star(image, x, y, mag, egui_rgb(r, g, b), optics, fade);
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
                    }
                }
            }
        }

        self.paint_comets(image, hits, jd, site, camera, optics, comets);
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
                    1.0,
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

    fn paint_decor(&self, image: &mut RgbaImage, camera: SkyCamera, sun_alt: f64) {
        let width = image.width();
        let height = image.height();
        let horizon_y = match project(camera, width, height, camera.look_az_deg, 0.0) {
            Some((_, y)) => y,
            None if camera.look_alt_deg >= 0.0 => height as f32 + 8.0,
            None => -8.0,
        };
        let day_w = decor_day_weight(sun_alt);
        let night_w = 1.0 - day_w;
        let scale = camera.zoom as f32;
        if let Some(decor) = &self.decor_day {
            if day_w > 0.02 {
                blit_decor(image, decor, horizon_y, scale, day_w);
            }
        }
        if let Some(decor) = &self.decor_night {
            if night_w > 0.02 {
                blit_decor(image, decor, horizon_y, scale, night_w);
            }
        }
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

fn load_decor(stem: &str) -> Option<Decor> {
    let image = bodies::load_texture_stem(stem)?;
    let skyline_y = skyline_row(&image);
    Some(Decor { image, skyline_y })
}

fn skyline_row(image: &RgbaImage) -> f32 {
    let w = image.width();
    let h = image.height();
    let mut rows = Vec::new();
    for x in (0..w).step_by(8) {
        for y in 0..h {
            if image.get_pixel(x, y).0[3] > 40 {
                rows.push(y as f32);
                break;
            }
        }
    }
    if rows.is_empty() {
        return h as f32 * 0.66;
    }
    rows.sort_by(|a, b| a.total_cmp(b));
    rows[rows.len() / 2]
}

/// Direction locale (est, nord, haut) d'un azimut / hauteur.
fn altaz_vec(az_deg: f64, alt_deg: f64) -> Vec3 {
    let az = az_deg.to_radians();
    let alt = alt_deg.to_radians();
    Vec3::new(alt.cos() * az.sin(), alt.cos() * az.cos(), alt.sin())
}

fn camera_basis(camera: SkyCamera) -> (Vec3, Vec3, Vec3) {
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

fn decor_day_weight(sun_alt: f64) -> f32 {
    (((sun_alt + 4.0) / 8.0).clamp(0.0, 1.0)) as f32
}

fn star_visibility(sun_alt: f64) -> f32 {
    (1.0 - day_amount(sun_alt) * 0.96).clamp(0.0, 1.0)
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

fn paint_sun(image: &mut RgbaImage, cx: f32, cy: f32, radius: f32) {
    let r = radius.max(2.0);
    let glow = r * 3.2;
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
            if d <= r {
                let limb = (d / r).clamp(0.0, 1.0);
                let shade = 1.0 - 0.28 * limb * limb;
                blend(
                    image,
                    x,
                    y,
                    [
                        (255.0 * shade) as u8,
                        (236.0 * shade) as u8,
                        (170.0 * shade) as u8,
                        255,
                    ],
                );
            } else {
                let t = 1.0 - (d - r) / (glow - r);
                let a = (t * t * 140.0) as u8;
                blend(image, x, y, [255, 220, 140, a]);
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

fn blit_decor(dst: &mut RgbaImage, decor: &Decor, horizon_y: f32, zoom: f32, weight: f32) {
    let dw = dst.width() as f32;
    let dh = dst.height() as f32;
    let src_w = decor.image.width() as f32;
    let src_h = decor.image.height() as f32;
    // À 1×, le PNG couvre la largeur. Le zoom agrandit autour du centre.
    let scale = (dw / src_w) * zoom;
    let draw_w = src_w * scale;
    let draw_h = src_h * scale;
    let left = (dw - draw_w) * 0.5;
    let top = horizon_y - decor.skyline_y * scale;
    let x0 = left.floor().max(0.0) as u32;
    let y0 = top.floor().max(0.0) as u32;
    let x1 = (left + draw_w).ceil().min(dw) as u32;
    let y1 = (top + draw_h).ceil().min(dh) as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let u = (x as f32 + 0.5 - left) / scale;
            let v = (y as f32 + 0.5 - top) / scale;
            let sample = sample_rgba(&decor.image, u, v);
            if sample[3] < 2 {
                continue;
            }
            let a = (f32::from(sample[3]) * weight).round().clamp(0.0, 255.0) as u8;
            blend(dst, x as i32, y as i32, [sample[0], sample[1], sample[2], a]);
        }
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
        assert!((mag_limit_for_zoom(0.5) - 5.0).abs() < 1e-4);
        assert!((mag_limit_for_zoom(1.0) - 5.0).abs() < 1e-4);
        assert!((mag_limit_for_zoom(80.0) - 12.0).abs() < 1e-4);
        assert!((mag_limit_for_zoom(3000.0) - 12.0).abs() < 1e-4);
        let mid = mag_limit_for_zoom(40.5);
        assert!(mid > 8.0 && mid < 9.0, "milieu {mid}");
    }

    #[test]
    fn night_sky_is_black_and_day_sky_is_blue() {
        let night = sky_sample(-20.0);
        assert_eq!(night, [0, 0, 0]);
        let day = sky_sample(20.0);
        assert!(day[2] > day[0], "ciel de jour bleu, obtenu {day:?}");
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
