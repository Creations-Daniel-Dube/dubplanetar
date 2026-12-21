// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-21        *
// ***************************************************
//! Disque vu de l'observateur : projection orthographique, phase solaire, anneaux.
//!
//! Le côté nuit reste sombre et opaque : le corps cache les étoiles derrière lui.
//! Une lumière cendrée peut encore éclairer cette face.

use image::{Rgba, RgbaImage};
use rayon::prelude::*;

use crate::bodies::{self, AXIS_REACH, Body, CANVAS_MARGIN, HeightMap, RingZone};
use crate::ephemeris::{self, Orientation, Vec3};

const AXIS_RGBA: [u8; 4] = [70, 150, 255, 255];
/// Hauteur (fraction du rayon, 1 = toute l'échelle de la carte) convertie en pente.
const BUMP_STRENGTH: f64 = 0.02;
/// Au-delà, la pente est rabotée pour ne pas retourner la normale.
const BUMP_MAX_GRAD: f64 = 48.0;
const RING_RGB: [u8; 3] = [230, 206, 150];

pub struct DiskInput<'a> {
    pub orientation: &'a Orientation,
    pub flattening: f64,
    pub albedo: [u8; 3],
    pub texture: Option<&'a RgbaImage>,
    /// Tours ajoutés à la longitude. 0,5 place le méridien 0° au centre de la carte.
    pub lon_offset_turns: f64,
    pub bump: Option<&'a HeightMap>,
    pub rings: &'a [RingZone],
    pub draw_axis: bool,
    pub look: DiskLook,
}

/// Réglage de lumière d'un disque. Les tests gardent [`DiskLook::plain`].
#[derive(Clone, Copy, Debug)]
pub struct DiskLook {
    /// 0 : limbe aussi clair que le centre. Plus haut : limbe plus sombre.
    pub limb_darkening: f64,
    /// Lumière sur le côté nuit, fraction de l'albédo. 0 : aucune.
    pub night_light: f64,
    /// Liséré du limbe sombre. 0 hors Vénus.
    pub night_rim: f64,
    /// Allongement des cornes, multiplié par la phase en croissant.
    pub cusp_extend: f64,
    /// 0 disque plein, 1 nuit totale.
    pub crescent: f64,
    /// Côté nuit transparent, pour les tests du raster. Les vues de corps le
    /// laissent opaque, afin que les étoiles derrière le disque restent cachées.
    pub hide_night: bool,
    /// Jour presque uniforme : le terminateur reste, le limbe ne s'assombrit pas.
    pub flat_lit: bool,
}

impl DiskLook {
    pub const fn plain() -> Self {
        Self {
            limb_darkening: 0.0,
            night_light: 0.0,
            night_rim: 0.0,
            cusp_extend: 0.0,
            crescent: 0.0,
            hide_night: false,
            flat_lit: false,
        }
    }
}

/// Lumière du disque à l'instant `jd`. `illuminated` vient de l'apparence.
pub fn look_for(body: Body, jd: f64, illuminated: f64) -> DiskLook {
    let moon_lit = ephemeris::appearance(Body::Moon, jd).illuminated;
    let (limb, rim, cusp, night) = match body {
        Body::Mercury => (0.58, 0.0, 0.0, 0.0),
        Body::Venus => (0.16, 0.0, 0.18, 0.0),
        Body::Mars => (0.34, 0.0, 0.0, 0.0),
        Body::Jupiter => (0.30, 0.0, 0.0, 0.0),
        Body::Saturn => (0.32, 0.0, 0.0, 0.0),
        Body::Uranus | Body::Neptune => (0.22, 0.0, 0.0, 0.0),
        // La Lune éclaire le côté nuit de la Terre. Pleine Lune : lumière cendrée maximale.
        Body::Earth => (0.26, 0.0, 0.0, (moon_lit * 0.075).clamp(0.012, 0.075)),
        // La Terre éclaire le côté nuit de la Lune. Nouvelle Lune : lumière cendrée maximale.
        Body::Moon => (0.60, 0.0, 0.0, ((1.0 - moon_lit) * 0.10).clamp(0.0, 0.10)),
    };
    DiskLook {
        limb_darkening: limb,
        night_light: night,
        night_rim: rim,
        cusp_extend: cusp,
        crescent: (1.0 - illuminated).clamp(0.0, 1.0),
        hide_night: false,
        flat_lit: false,
    }
}

/// Oculaire : la surface éclairée d'une planète reste aussi claire au limbe qu'au centre.
/// La phase garde le terminateur. La Lune de l'oculaire reprend [`look_for`].
pub fn look_for_telescope(body: Body, jd: f64, illuminated: f64) -> DiskLook {
    let mut look = look_for(body, jd, illuminated);
    if body != Body::Moon {
        look.limb_darkening = 0.0;
        look.flat_lit = true;
    }
    look
}

/// Satellite : surface sans air, côté nuit opaque pour cacher la planète derrière.
pub fn look_airless() -> DiskLook {
    DiskLook {
        limb_darkening: 0.52,
        ..DiskLook::plain()
    }
}

pub fn render_disk(input: &DiskInput<'_>, eq_radius_px: f64, max_side: i32) -> RgbaImage {
    render_layer(
        input,
        eq_radius_px,
        max_side,
        bodies::outer_radius(input.rings),
        true,
        true,
    )
}

/// Globe seul, sur le canevas des anneaux, pour flouter la planète sans les anneaux.
pub fn render_globe_beside_rings(
    input: &DiskInput<'_>,
    eq_radius_px: f64,
    max_side: i32,
) -> RgbaImage {
    render_layer(
        input,
        eq_radius_px,
        max_side,
        bodies::outer_radius(input.rings),
        true,
        false,
    )
}

/// Anneaux seuls, même canevas que [`render_globe_beside_rings`].
pub fn render_rings_only(input: &DiskInput<'_>, eq_radius_px: f64, max_side: i32) -> RgbaImage {
    render_layer(
        input,
        eq_radius_px,
        max_side,
        bodies::outer_radius(input.rings),
        false,
        true,
    )
}

/// Rayon équatorial réellement rasterisé, après le plafond `max_side`.
pub fn fitted_radius(eq_radius_px: f64, outer: f64, max_side: i32) -> f32 {
    fitted_layout(eq_radius_px, outer, max_side).0 as f32
}

fn fitted_layout(mut eq_radius_px: f64, outer: f64, max_side: i32) -> (f64, i32, i32) {
    eq_radius_px = eq_radius_px.max(0.75);
    let extent = outer.max(1.0) * CANVAS_MARGIN;
    let mut half = (eq_radius_px * extent).ceil() as i32 + 1;
    let mut size = half * 2 + 1;
    let cap = max_side.max(8);
    if size > cap {
        eq_radius_px *= f64::from(cap) / f64::from(size);
        half = (eq_radius_px * extent).ceil() as i32 + 1;
        size = half * 2 + 1;
    }
    (eq_radius_px, half, size)
}

fn render_layer(
    input: &DiskInput<'_>,
    eq_radius_px: f64,
    max_side: i32,
    outer: f64,
    draw_globe: bool,
    draw_rings: bool,
) -> RgbaImage {
    let (eq_radius_px, half, size) = fitted_layout(eq_radius_px, outer, max_side);
    let size_u = size as u32;
    let center = f64::from(half);

    let polar = (1.0 - input.flattening).clamp(0.05, 1.0);
    let cam = camera(input.orientation.to_observer);
    let los_b = to_body(input.orientation, cam.los);
    let sun_b = to_body(input.orientation, input.orientation.to_sun);
    let observer_b = to_body(input.orientation, input.orientation.to_observer);

    let mut raw = vec![0u8; (size_u as usize) * (size_u as usize) * 4];
    let row_bytes = (size_u as usize) * 4;
    raw.par_chunks_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            let y = y as u32;
            for x in 0..size_u {
                let dx = (f64::from(x) - center) / eq_radius_px;
                let dy = (center - f64::from(y)) / eq_radius_px;
                let sky = cam.right * dx + cam.up * dy;
                let sky_b = to_body(input.orientation, sky);
                let rgba = pixel_color(
                    input,
                    sky_b,
                    los_b,
                    sun_b,
                    observer_b,
                    polar,
                    eq_radius_px,
                    draw_globe,
                    draw_rings,
                );
                if let Some(rgba) = rgba {
                    let i = (x as usize) * 4;
                    row[i] = rgba[0];
                    row[i + 1] = rgba[1];
                    row[i + 2] = rgba[2];
                    row[i + 3] = rgba[3];
                }
            }
        });

    let mut img = RgbaImage::from_raw(size_u, size_u, raw).expect("buffer sized for RgbaImage");

    if input.draw_axis && draw_globe {
        draw_axis(
            &mut img,
            input.orientation,
            &cam,
            center,
            outer,
            eq_radius_px,
        );
    }
    img
}

fn pixel_color(
    input: &DiskInput<'_>,
    sky_b: Vec3,
    los_b: Vec3,
    sun_b: Vec3,
    observer_b: Vec3,
    polar: f64,
    eq_radius_px: f64,
    draw_globe: bool,
    draw_rings: bool,
) -> Option<[u8; 4]> {
    // Le globe sert aussi à cacher les anneaux passés derrière, même si on ne le dessine pas.
    let globe = if draw_globe || draw_rings {
        globe_hit(input, sky_b, los_b, sun_b, observer_b, polar)
    } else {
        None
    };
    let ring = if draw_rings {
        ring_hit(
            input.rings,
            input.look,
            sky_b,
            los_b,
            sun_b,
            observer_b,
            polar,
            eq_radius_px,
        )
    } else {
        None
    };
    if !draw_globe {
        return match (globe, ring) {
            (Some(globe), Some(ring)) if ring.lambda < globe.lambda => Some(ring.rgba),
            (Some(_), Some(_)) => None,
            (None, Some(ring)) => Some(ring.rgba),
            _ => None,
        };
    }
    match (globe, ring) {
        (Some(globe), Some(ring)) if ring.lambda < globe.lambda => {
            Some(over_rgba(ring.rgba, ring.cover, globe.rgba))
        }
        // Anneau derrière le globe : le corps le cache.
        (Some(globe), Some(_)) => opaque_or_clear(globe.rgba),
        (Some(globe), None) => opaque_or_clear(globe.rgba),
        (None, Some(ring)) => Some(ring.rgba),
        (None, None) => None,
    }
}

fn opaque_or_clear(rgba: [u8; 4]) -> Option<[u8; 4]> {
    if rgba[3] == 0 { None } else { Some(rgba) }
}

struct SurfaceHit {
    lambda: f64,
    rgba: [u8; 4],
    /// 1 cache l'arrière-plan. Les anneaux ténus ne font que le voiler.
    cover: f64,
}

fn globe_hit(
    input: &DiskInput<'_>,
    sky_b: Vec3,
    los_b: Vec3,
    sun_b: Vec3,
    observer_b: Vec3,
    polar: f64,
) -> Option<SurfaceHit> {
    let (lambda, point) = spheroid_front(sky_b, los_b, polar)?;
    let geometric = Vec3::new(point.x, point.y, point.z / (polar * polar)).normalized();
    // Une pente du côté nuit ne doit pas rallumer un cratère que le Soleil
    // n'atteint pas. Le terminateur, lui, garde le relief.
    let normal_b = if geometric.dot(sun_b) < -0.055 {
        geometric
    } else {
        bumped_normal(point, geometric, input.bump, input.lon_offset_turns)
    };
    let facing = normal_b.dot(observer_b).clamp(0.0, 1.0);
    let mu = normal_b.dot(sun_b);
    let albedo = match input.texture {
        Some(tex) => sample_texture(tex, point.x, point.y, point.z, input.lon_offset_turns),
        None => input.albedo,
    };
    Some(SurfaceHit {
        lambda,
        rgba: shade_surface(albedo, mu, facing, input.look),
        cover: 1.0,
    })
}

/// Jour solaire, limbe, cornes, puis côté nuit.
fn shade_surface(albedo: [u8; 3], mu: f64, facing: f64, look: DiskLook) -> [u8; 4] {
    let day = day_factor(mu, facing, look);
    if day >= 0.018 {
        let rgb = shade(albedo, day);
        return [rgb[0], rgb[1], rgb[2], 255];
    }
    let limb = limb_factor(facing, look.limb_darkening);
    let rim = night_rim(facing, look);
    let ash = look.night_light * limb;
    let glow = rim.max(ash);
    if glow >= 0.012 {
        let rgb = shade(albedo, glow.min(1.0));
        return [rgb[0], rgb[1], rgb[2], 255];
    }
    if look.hide_night {
        [0, 0, 0, 0]
    } else {
        [0, 0, 0, 255]
    }
}

fn day_factor(mu: f64, facing: f64, look: DiskLook) -> f64 {
    let soft = 0.055;
    let extend = look.cusp_extend * (1.0 - facing).powi(2) * look.crescent;
    let mu_s = mu + extend;
    let lit = if mu_s <= -soft {
        0.0
    } else if mu_s >= soft {
        if look.flat_lit {
            1.0
        } else {
            mu_s.clamp(0.0, 1.0)
        }
    } else {
        let t = ((mu_s + soft) / (2.0 * soft)).clamp(0.0, 1.0);
        let s = t * t * (3.0 - 2.0 * t);
        if look.flat_lit { s } else { s * mu_s.max(0.0) }
    };
    if look.flat_lit {
        lit
    } else {
        (lit * limb_factor(facing, look.limb_darkening)).clamp(0.0, 1.0)
    }
}

fn limb_factor(facing: f64, darkening: f64) -> f64 {
    let u = darkening.clamp(0.0, 0.85);
    (1.0 - u * (1.0 - facing.clamp(0.0, 1.0))).clamp(0.15, 1.0)
}

fn night_rim(facing: f64, look: DiskLook) -> f64 {
    if look.night_rim <= 0.0 || facing >= 0.28 {
        return 0.0;
    }
    let edge = smooth_edge(0.28, 0.015, facing);
    look.night_rim * edge * (0.28 + 0.72 * look.crescent)
}

fn smooth_edge(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn ring_hit(
    zones: &[RingZone],
    look: DiskLook,
    sky_b: Vec3,
    los_b: Vec3,
    sun_b: Vec3,
    observer_b: Vec3,
    polar: f64,
    eq_radius_px: f64,
) -> Option<SurfaceHit> {
    if zones.is_empty() {
        return None;
    }
    let outer = bodies::outer_radius(zones);
    let minor_px = outer * los_b.z.abs() * eq_radius_px;
    let (lambda, point) = if minor_px < 1.5 {
        let perp_px = sky_b.z.abs() * eq_radius_px;
        if perp_px > 0.75 {
            return None;
        }
        let rho = sky_b.x.hypot(sky_b.y);
        (0.0, Vec3::new(sky_b.x, sky_b.y, 0.0).normalized() * rho)
    } else {
        let lambda = -sky_b.z / los_b.z;
        let point = sky_b + los_b * lambda;
        (lambda, point)
    };
    let rho = point.x.hypot(point.y);
    let zone = zones
        .iter()
        .find(|z| z.brightness > 0.0 && rho >= z.inner && rho < z.outer)?;
    let face = observer_b.z.signum();
    let sun_side = face * sun_b.z;
    let light = if in_shadow(point, sun_b, polar) {
        0.08
    } else if look.flat_lit {
        // Même idée que la surface : la face tournée vers le Soleil est pleinement
        // éclairée. La face opposée reste sombre. Pas de halo autour des anneaux.
        let lit = ((sun_side + 0.03) / 0.08).clamp(0.0, 1.0);
        0.10 + 0.90 * lit
    } else {
        sun_side.max(0.0).max(0.05)
    };
    let rgb = shade(RING_RGB, zone.brightness * light);
    Some(SurfaceHit {
        lambda,
        rgba: [rgb[0], rgb[1], rgb[2], 255],
        cover: ring_cover(zone.brightness),
    })
}

/// Saturne (éclat ≥ 0,4) cache le globe. Uranus et Neptune ne font que le voiler,
/// sinon un anneau peu lumineux deviendrait un masque noir.
fn ring_cover(brightness: f64) -> f64 {
    if brightness >= 0.40 {
        1.0
    } else {
        brightness.clamp(0.0, 1.0)
    }
}

fn over_rgba(front: [u8; 4], cover: f64, back: [u8; 4]) -> [u8; 4] {
    let c = cover.clamp(0.0, 1.0);
    if back[3] == 0 {
        let alpha = (f64::from(front[3]) * c).round().clamp(0.0, 255.0) as u8;
        return [front[0], front[1], front[2], alpha];
    }
    if c >= 0.999 {
        return front;
    }
    let mix = |a: u8, b: u8| (f64::from(a) * c + f64::from(b) * (1.0 - c)).round() as u8;
    [
        mix(front[0], back[0]),
        mix(front[1], back[1]),
        mix(front[2], back[2]),
        255,
    ]
}

/// Première intersection (côté observateur) d'un rayon orthographique avec le sphéroïde.
fn spheroid_front(sky_b: Vec3, los_b: Vec3, polar: f64) -> Option<(f64, Vec3)> {
    let c2 = polar * polar;
    let a = los_b.x * los_b.x + los_b.y * los_b.y + los_b.z * los_b.z / c2;
    let b = 2.0 * (sky_b.x * los_b.x + sky_b.y * los_b.y + sky_b.z * los_b.z / c2);
    let c = sky_b.x * sky_b.x + sky_b.y * sky_b.y + sky_b.z * sky_b.z / c2 - 1.0;
    if a.abs() < 1e-14 {
        return None;
    }
    let mut disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        if disc > -1e-8 {
            disc = 0.0;
        } else {
            return None;
        }
    }
    let lambda = (-b - disc.sqrt()) / (2.0 * a);
    Some((lambda, sky_b + los_b * lambda))
}

fn in_shadow(point: Vec3, sun_b: Vec3, polar: f64) -> bool {
    let c2 = polar * polar;
    let a = sun_b.x * sun_b.x + sun_b.y * sun_b.y + sun_b.z * sun_b.z / c2;
    let b = 2.0 * (point.x * sun_b.x + point.y * sun_b.y + point.z * sun_b.z / c2);
    let c = point.x * point.x + point.y * point.y + point.z * point.z / c2 - 1.0;
    if a.abs() < 1e-14 {
        return false;
    }
    let disc = b * b - 4.0 * a * c;
    if disc <= 0.0 {
        return false;
    }
    let t_far = (-b + disc.sqrt()) / (2.0 * a);
    t_far > 1e-3
}

fn shade(albedo: [u8; 3], factor: f64) -> [u8; 3] {
    let f = factor.clamp(0.0, 1.0);
    [
        (f64::from(albedo[0]) * f).round() as u8,
        (f64::from(albedo[1]) * f).round() as u8,
        (f64::from(albedo[2]) * f).round() as u8,
    ]
}

/// Normale locale. La pente est mesurée sur la sphère, dans le même cadrage que la photo.
fn bumped_normal(
    point: Vec3,
    geometric: Vec3,
    bump: Option<&HeightMap>,
    lon_offset_turns: f64,
) -> Vec3 {
    let Some(bump) = bump else {
        return geometric;
    };
    if bump.width() < 2 || bump.height() < 2 {
        return geometric;
    }
    let lon = point.y.atan2(point.x);
    let lat = point.z.atan2(point.x.hypot(point.y));
    let u = (lon / std::f64::consts::TAU + lon_offset_turns).rem_euclid(1.0);
    let v = (std::f64::consts::FRAC_PI_2 - lat) / std::f64::consts::PI;
    let du = 1.0 / f64::from(bump.width());
    let dv = 1.0 / f64::from(bump.height());
    let dh_east = (bump.sample(u + du, v) - bump.sample(u - du, v))
        / ((2.0 * du) * std::f64::consts::TAU * lat.cos().abs().max(0.15));
    let dh_north =
        (bump.sample(u, v - dv) - bump.sample(u, v + dv)) / ((2.0 * dv) * std::f64::consts::PI);
    let east = Vec3::new(-point.y, point.x, 0.0);
    let elen = east.length();
    if elen < 1e-6 {
        return geometric;
    }
    let east = east * (1.0 / elen);
    let north = point.cross(east).normalized();
    let mut slope = east * dh_east + north * dh_north;
    let grad = slope.length();
    if grad > BUMP_MAX_GRAD {
        slope = slope * (BUMP_MAX_GRAD / grad);
    }
    (geometric - slope * BUMP_STRENGTH).normalized()
}

fn sample_texture(tex: &RgbaImage, bx: f64, by: f64, bz: f64, lon_offset_turns: f64) -> [u8; 3] {
    let lon = by.atan2(bx);
    let lat = bz.atan2(bx.hypot(by));
    let u = (lon / std::f64::consts::TAU + lon_offset_turns).rem_euclid(1.0);
    let v = (std::f64::consts::FRAC_PI_2 - lat) / std::f64::consts::PI;
    bilinear(tex, u, v)
}

fn bilinear(tex: &RgbaImage, u: f64, v: f64) -> [u8; 3] {
    let w = tex.width() as f64;
    let h = tex.height() as f64;
    if w < 1.0 || h < 1.0 {
        return [0, 0, 0];
    }
    let x = u.rem_euclid(1.0) * w - 0.5;
    let y = v.clamp(0.0, 1.0) * h - 0.5;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let tx = (x - f64::from(x0)).clamp(0.0, 1.0);
    let ty = (y - f64::from(y0)).clamp(0.0, 1.0);
    let c00 = texel(tex, x0, y0);
    let c10 = texel(tex, x0 + 1, y0);
    let c01 = texel(tex, x0, y0 + 1);
    let c11 = texel(tex, x0 + 1, y0 + 1);
    mix_rgb(mix_rgb(c00, c10, tx), mix_rgb(c01, c11, tx), ty)
}

fn texel(tex: &RgbaImage, x: i32, y: i32) -> [u8; 3] {
    let w = tex.width() as i32;
    let h = tex.height() as i32;
    let xx = x.rem_euclid(w.max(1)) as u32;
    let yy = y.clamp(0, h - 1) as u32;
    let p = tex.get_pixel(xx, yy);
    [p[0], p[1], p[2]]
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    [
        mix_u8(a[0], b[0], t),
        mix_u8(a[1], b[1], t),
        mix_u8(a[2], b[2], t),
    ]
}

fn mix_u8(a: u8, b: u8, t: f64) -> u8 {
    (f64::from(a) * (1.0 - t) + f64::from(b) * t).round() as u8
}

fn draw_axis(
    img: &mut RgbaImage,
    orientation: &Orientation,
    cam: &Camera,
    center: f64,
    outer: f64,
    eq_radius_px: f64,
) {
    let pole_sky = orientation.z_axis - cam.los * orientation.z_axis.dot(cam.los);
    let rx = pole_sky.dot(cam.right);
    let uy = pole_sky.dot(cam.up);
    let len = rx.hypot(uy);
    if len < 1e-6 {
        return;
    }
    let reach = outer * AXIS_REACH * eq_radius_px;
    let ux = rx / len;
    let uy = uy / len;
    let rad = if eq_radius_px >= 80.0 { 1 } else { 0 };
    draw_line(
        img,
        (center + ux * reach).round() as i32,
        (center - uy * reach).round() as i32,
        (center - ux * reach).round() as i32,
        (center + uy * reach).round() as i32,
        AXIS_RGBA,
        rad,
    );
}

struct Camera {
    los: Vec3,
    right: Vec3,
    up: Vec3,
}

/// Nord céleste en haut, est à gauche : le +x de l'image est l'ouest.
fn camera(to_observer: Vec3) -> Camera {
    let los = -to_observer;
    let icrf_north = Vec3::new(0.0, 0.0, 1.0);
    let mut up = icrf_north - los * icrf_north.dot(los);
    if up.length() < 1e-8 {
        let fallback = Vec3::new(1.0, 0.0, 0.0);
        up = fallback - los * fallback.dot(los);
    }
    up = up.normalized();
    let east = up.cross(los).normalized();
    Camera {
        los,
        right: -east,
        up,
    }
}

fn to_body(o: &Orientation, v: Vec3) -> Vec3 {
    Vec3::new(v.dot(o.x_axis), v.dot(o.y_axis), v.dot(o.z_axis))
}

fn draw_line(
    img: &mut RgbaImage,
    mut x0: i32,
    mut y0: i32,
    x1: i32,
    y1: i32,
    color: [u8; 4],
    rad: i32,
) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        stamp(img, x0, y0, color, rad);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

fn stamp(img: &mut RgbaImage, x: i32, y: i32, color: [u8; 4], rad: i32) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    for dy in -rad..=rad {
        for dx in -rad..=rad {
            if dx * dx + dy * dy > rad * rad {
                continue;
            }
            let px = x + dx;
            let py = y + dy;
            if px >= 0 && py >= 0 && px < w && py < h {
                img.put_pixel(px as u32, py as u32, Rgba(color));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bodies::{Body, HeightMap};
    use crate::ephemeris::{self, Orientation, Vec3};
    use chrono::TimeZone;
    use image::Rgba;

    fn equator_view(to_sun: Vec3) -> Orientation {
        Orientation {
            x_axis: Vec3::new(1.0, 0.0, 0.0),
            y_axis: Vec3::new(0.0, 1.0, 0.0),
            z_axis: Vec3::new(0.0, 0.0, 1.0),
            to_observer: Vec3::new(1.0, 0.0, 0.0),
            to_sun,
        }
    }

    fn render_plain(to_sun: Vec3, albedo: [u8; 3], texture: Option<&RgbaImage>) -> RgbaImage {
        render_disk(
            &DiskInput {
                orientation: &equator_view(to_sun),
                flattening: 0.0,
                albedo,
                texture,
                lon_offset_turns: 0.0,
                bump: None,
                rings: &[],
                draw_axis: false,
                look: DiskLook::plain(),
            },
            100.0,
            1000,
        )
    }

    fn luma(p: &Rgba<u8>) -> i32 {
        (i32::from(p[0]) + i32::from(p[1]) + i32::from(p[2])) / 3
    }

    #[test]
    fn full_phase_lights_the_center_and_both_sides() {
        let img = render_plain(Vec3::new(1.0, 0.0, 0.0), [255, 255, 255], None);
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let center = img.get_pixel(cx, cy);
        let left = img.get_pixel(cx - 45, cy);
        let right = img.get_pixel(cx + 45, cy);
        assert!(luma(center) > 240, "centre {center:?}");
        assert!(luma(left) > 150, "gauche {left:?}");
        assert!(luma(right) > 150, "droite {right:?}");
        assert_eq!(img.get_pixel(0, 0)[3], 0);
    }

    #[test]
    fn quarter_phase_splits_the_disk() {
        // Soleil vers +Y : à droite de l'image quand la Terre est en +X.
        let img = render_plain(Vec3::new(0.0, 1.0, 0.0), [255, 255, 255], None);
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let lit = img.get_pixel(cx + 45, cy);
        let dark = img.get_pixel(cx - 45, cy);
        assert!(luma(lit) > 70, "côté éclairé {lit:?}");
        assert!(luma(dark) < 25, "côté nuit {dark:?}");
        assert_eq!(dark[3], 255);
        assert_eq!(lit[3], 255);
    }

    #[test]
    fn missing_texture_keeps_the_solid_color() {
        let img = render_plain(Vec3::new(1.0, 0.0, 0.0), [20, 180, 30], None);
        let p = img.get_pixel(img.width() / 2, img.height() / 2);
        assert!(p[1] > 150 && p[0] < 40, "couleur unie {p:?}");
    }

    #[test]
    fn texture_replaces_the_lit_albedo() {
        let tex = RgbaImage::from_pixel(8, 4, Rgba([220, 10, 10, 255]));
        let img = render_plain(Vec3::new(1.0, 0.0, 0.0), [20, 180, 30], Some(&tex));
        let p = img.get_pixel(img.width() / 2, img.height() / 2);
        assert!(p[0] > 180 && p[1] < 40, "photo {p:?}");
    }

    #[test]
    fn north_pole_axis_extends_past_the_limb() {
        let orientation = equator_view(Vec3::new(1.0, 0.0, 0.0));
        let img = render_disk(
            &DiskInput {
                orientation: &orientation,
                flattening: 0.0,
                albedo: [255, 255, 255],
                texture: None,
                lon_offset_turns: 0.0,
                bump: None,
                rings: &[],
                draw_axis: true,
                look: DiskLook::plain(),
            },
            100.0,
            1000,
        );
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let y = cy - 105;
        let p = img.get_pixel(cx, y);
        assert_eq!(p.0, AXIS_RGBA, "axe {p:?} à ({cx}, {y})");
    }

    #[test]
    fn saturn_rings_extend_beyond_the_globe() {
        let dt = chrono::Utc.with_ymd_and_hms(2012, 4, 15, 0, 0, 0).unwrap();
        let app = ephemeris::appearance(Body::Saturn, ephemeris::julian_day_utc(dt));
        let radius = 48.0;
        let img = render_disk(
            &DiskInput {
                orientation: &app.orientation,
                flattening: app.flattening,
                albedo: Body::Saturn.albedo(),
                texture: None,
                lon_offset_turns: 0.0,
                bump: None,
                rings: Body::Saturn.ring_zones(),
                draw_axis: false,
                look: DiskLook::plain(),
            },
            radius,
            1000,
        );
        let cx = img.width() as f64 / 2.0;
        let cy = img.height() as f64 / 2.0;
        let found = (0..img.width()).any(|x| {
            (0..img.height()).any(|y| {
                let p = img.get_pixel(x, y);
                if p[3] == 0 {
                    return false;
                }
                let dx = f64::from(x) - cx;
                let dy = f64::from(y) - cy;
                dx.hypot(dy) > 1.25 * radius
            })
        });
        assert!(found, "les anneaux doivent dépasser le limbe du globe");
    }

    /// Pôle vers l'observateur et vers le Soleil : anneaux de face, pleinement éclairés.
    fn face_on() -> Orientation {
        Orientation {
            x_axis: Vec3::new(1.0, 0.0, 0.0),
            y_axis: Vec3::new(0.0, 1.0, 0.0),
            z_axis: Vec3::new(0.0, 0.0, 1.0),
            to_observer: Vec3::new(0.0, 0.0, 1.0),
            to_sun: Vec3::new(0.0, 0.0, 1.0),
        }
    }

    fn render_face_on(rings: &'static [crate::bodies::RingZone]) -> RgbaImage {
        let orientation = face_on();
        render_disk(
            &DiskInput {
                orientation: &orientation,
                flattening: 0.0,
                albedo: [220, 210, 180],
                texture: None,
                lon_offset_turns: 0.0,
                bump: None,
                rings,
                draw_axis: false,
                look: DiskLook::plain(),
            },
            80.0,
            1000,
        )
    }

    #[test]
    fn jupiter_has_no_rings() {
        assert!(Body::Jupiter.ring_zones().is_empty());
    }

    #[test]
    fn split_saturn_keeps_the_ring_canvas_and_hides_the_far_ring() {
        let orientation = face_on();
        let input = DiskInput {
            orientation: &orientation,
            flattening: 0.0,
            albedo: [220, 210, 180],
            texture: None,
            lon_offset_turns: 0.0,
            bump: None,
            rings: Body::Saturn.ring_zones(),
            draw_axis: false,
            look: DiskLook::plain(),
        };
        let globe = render_globe_beside_rings(&input, 80.0, 1000);
        let rings = render_rings_only(&input, 80.0, 1000);
        let full = render_disk(&input, 80.0, 1000);
        assert_eq!(globe.dimensions(), full.dimensions());
        assert_eq!(rings.dimensions(), full.dimensions());
        let ring = ring_luma(&rings, 1.70);
        assert!(ring > 120, "anneau seul trop faible : {ring}");
        let center = globe.width() / 2;
        let mid = globe.get_pixel(center, center);
        assert!(mid[3] > 200, "le globe seul doit rester opaque");
        let ring_center = rings.get_pixel(center, center);
        assert_eq!(
            ring_center[3], 0,
            "l'anneau derrière le globe ne doit pas être dans la couche des anneaux"
        );
    }

    #[test]
    fn saturn_b_ring_is_bright_face_on() {
        let saturn = render_face_on(Body::Saturn.ring_zones());
        let s = ring_luma(&saturn, 1.70);
        assert!(s > 120, "l'anneau B de Saturne, luma {s}");
    }

    #[test]
    fn telescope_saturn_rings_follow_the_sunlit_face() {
        let lit = render_rings(
            Orientation {
                to_sun: Vec3::new(0.0, 0.0, 1.0),
                ..face_on()
            },
            DiskLook {
                flat_lit: true,
                hide_night: true,
                ..DiskLook::plain()
            },
        );
        let dark = render_rings(
            Orientation {
                to_sun: Vec3::new(0.0, 0.0, -1.0),
                ..face_on()
            },
            DiskLook {
                flat_lit: true,
                hide_night: true,
                ..DiskLook::plain()
            },
        );
        let lit_luma = ring_luma(&lit, 1.70);
        let dark_luma = ring_luma(&dark, 1.70);
        assert!(lit_luma > 180, "anneau éclairé trop sombre : {lit_luma}");
        assert!(
            dark_luma * 3 < lit_luma,
            "face nuit {dark_luma} contre face jour {lit_luma}"
        );
    }

    fn render_rings(orientation: Orientation, look: DiskLook) -> RgbaImage {
        render_disk(
            &DiskInput {
                orientation: &orientation,
                flattening: 0.0,
                albedo: [220, 210, 180],
                texture: None,
                lon_offset_turns: 0.0,
                bump: None,
                rings: Body::Saturn.ring_zones(),
                draw_axis: false,
                look,
            },
            80.0,
            1000,
        )
    }

    #[test]
    fn faint_ring_veils_the_globe_instead_of_masking_it() {
        let globe = [210, 200, 170];
        let ring = shade(RING_RGB, 0.07);
        let mixed = over_rgba(
            [ring[0], ring[1], ring[2], 255],
            ring_cover(0.07),
            [globe[0], globe[1], globe[2], 255],
        );
        let mixed = [mixed[0], mixed[1], mixed[2]];
        assert_eq!(ring_cover(1.0), 1.0);
        assert_eq!(ring_cover(0.42), 1.0);
        assert!(luma(&Rgba([ring[0], ring[1], ring[2], 255])) < 30);
        assert!(
            luma(&Rgba([mixed[0], mixed[1], mixed[2], 255])) > 160,
            "le globe doit rester visible sous un anneau ténu {mixed:?}"
        );
    }

    fn ring_luma(img: &RgbaImage, rho: f64) -> i32 {
        let cx = img.width() as f64 / 2.0;
        let cy = img.height() as f64 / 2.0;
        let radius = 80.0;
        let x = (cx + rho * radius).round() as u32;
        let y = cy.round() as u32;
        luma(img.get_pixel(x, y))
    }

    #[test]
    fn moon_longitude_offset_reads_the_center_of_the_map() {
        // Bord gauche bleu, centre rouge. La Terre est dans l'axe +X : longitude 0°.
        let mut tex = RgbaImage::from_pixel(8, 4, Rgba([10, 20, 220, 255]));
        for y in 0..4 {
            for x in 3..5 {
                tex.put_pixel(x, y, Rgba([220, 15, 10, 255]));
            }
        }
        let orientation = equator_view(Vec3::new(1.0, 0.0, 0.0));
        let img = render_disk(
            &DiskInput {
                orientation: &orientation,
                flattening: 0.0,
                albedo: [0, 0, 0],
                texture: Some(&tex),
                lon_offset_turns: 0.5,
                bump: None,
                rings: &[],
                draw_axis: false,
                look: DiskLook::plain(),
            },
            40.0,
            1000,
        );
        let p = img.get_pixel(img.width() / 2, img.height() / 2);
        assert!(p[0] > 180 && p[2] < 40, "centre de la carte {p:?}");
    }

    fn render_bump(to_sun: Vec3, bump: Option<&HeightMap>) -> RgbaImage {
        render_disk(
            &DiskInput {
                orientation: &equator_view(to_sun),
                flattening: 0.0,
                albedo: [255, 255, 255],
                texture: None,
                lon_offset_turns: 0.5,
                bump,
                rings: &[],
                draw_axis: false,
                look: DiskLook::plain(),
            },
            40.0,
            1000,
        )
    }

    fn center_luma(img: &RgbaImage) -> i32 {
        luma(img.get_pixel(img.width() / 2, img.height() / 2))
    }

    /// Marche vers l'est : bas à gauche de la carte, haut à droite.
    fn eastward_step() -> HeightMap {
        let width = 64;
        let height = 16;
        let mut samples = Vec::with_capacity((width * height) as usize);
        for _y in 0..height {
            for x in 0..width {
                samples.push(if x < width / 2 { 0 } else { u16::MAX });
            }
        }
        HeightMap::from_samples(width, height, samples)
    }

    #[test]
    fn flat_bump_matches_the_smooth_disk() {
        let flat = HeightMap::from_samples(8, 4, vec![u16::MAX / 2; 32]);
        let sun = Vec3::new(1.0, 0.4, 0.1).normalized();
        let plain = center_luma(&render_bump(sun, None));
        let bumped = center_luma(&render_bump(sun, Some(&flat)));
        assert_eq!(plain, bumped, "plate {bumped}, lisse {plain}");
    }

    #[test]
    fn ramp_faces_the_low_side() {
        // La marche monte vers l'est. La pente regarde le côté bas, à l'ouest.
        // Le Soleil du côté haut éclaire moins le centre que celui du côté bas.
        let bump = eastward_step();
        let uphill = Vec3::new(1.0, 1.0, 0.0).normalized();
        let downhill = Vec3::new(1.0, -1.0, 0.0).normalized();
        let from_high = center_luma(&render_bump(uphill, Some(&bump)));
        let from_low = center_luma(&render_bump(downhill, Some(&bump)));
        let smooth = center_luma(&render_bump(uphill, None));
        assert!(
            from_high < from_low,
            "côté haut {from_high}, côté bas {from_low}"
        );
        assert!(from_high < smooth, "relief {from_high}, lisse {smooth}");
    }

    fn render_look(to_sun: Vec3, look: DiskLook) -> RgbaImage {
        let orientation = equator_view(to_sun);
        render_disk(
            &DiskInput {
                orientation: &orientation,
                flattening: 0.0,
                albedo: [220, 210, 190],
                texture: None,
                lon_offset_turns: 0.0,
                bump: None,
                rings: &[],
                draw_axis: false,
                look,
            },
            80.0,
            400,
        )
    }

    #[test]
    fn hidden_night_side_is_transparent() {
        let look = DiskLook {
            hide_night: true,
            ..DiskLook::plain()
        };
        let img = render_look(Vec3::new(0.0, 1.0, 0.0), look);
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let lit = img.get_pixel(cx + 40, cy);
        let night = img.get_pixel(cx - 40, cy);
        assert_eq!(lit[3], 255, "jour {lit:?}");
        assert_eq!(night[3], 0, "nuit {night:?}");
    }

    #[test]
    fn earthshine_keeps_the_night_side_faint_and_opaque() {
        let look = DiskLook {
            night_light: 0.07,
            hide_night: true,
            ..DiskLook::plain()
        };
        let img = render_look(Vec3::new(0.0, 1.0, 0.0), look);
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let day = luma(img.get_pixel(cx + 40, cy));
        let night = img.get_pixel(cx - 40, cy);
        assert_eq!(night[3], 255, "nuit cendrée {night:?}");
        assert!(luma(night) > 8, "nuit trop noire {night:?}");
        assert!(luma(night) + 40 < day, "nuit {night:?} jour {day}");
    }

    #[test]
    fn moon_night_side_keeps_unlit_craters_dark() {
        let Some(tex) = crate::bodies::load_texture(Body::Moon) else {
            return;
        };
        let bump = crate::bodies::bump_file(Body::Moon)
            .and_then(|path| crate::bodies::load_bump_file(&path));
        let utc = chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2026, 12, 20, 2, 8, 0).unwrap();
        let jd = crate::ephemeris::julian_day_utc(utc);
        let app = crate::ephemeris::appearance(Body::Moon, jd);
        let look = look_for_telescope(Body::Moon, jd, app.illuminated);
        let img = render_disk(
            &DiskInput {
                orientation: &app.orientation,
                flattening: app.flattening,
                albedo: Body::Moon.albedo(),
                texture: Some(&tex),
                lon_offset_turns: Body::Moon.texture_lon_offset(),
                bump: bump.as_ref(),
                rings: &[],
                draw_axis: false,
                look,
            },
            120.0,
            400,
        );
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let mut night_peak = 0;
        for dy in -40..=40 {
            let px = img.get_pixel(cx - 100, (cy as i32 + dy) as u32);
            if px[3] == 255 {
                night_peak = night_peak.max(luma(px));
            }
        }
        let day = luma(img.get_pixel(cx + 40, cy));
        assert!(
            night_peak < 16,
            "cratère encore éclairé sur la nuit : {night_peak}"
        );
        assert!(day > 40, "côté jour trop sombre : {day}");
    }

    #[test]
    fn venus_night_limb_stays_clear() {
        let look = look_for(Body::Venus, 0.0, 0.38);
        assert_eq!(look.night_rim, 0.0);
        assert!(!look.hide_night);
        let img = render_look(Vec3::new(0.0, 1.0, 0.0), look);
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let center_night = img.get_pixel(cx - 28, cy);
        let limb = img.get_pixel(cx - 78, cy);
        assert_eq!(center_night[3], 255, "centre nuit {center_night:?}");
        assert_eq!(limb[3], 255, "limbe nuit {limb:?}");
        assert!(
            luma(center_night) < 8,
            "centre nuit trop clair {center_night:?}"
        );
        assert!(luma(limb) < 8, "limbe nuit trop clair {limb:?}");
    }

    #[test]
    fn planet_night_side_occults_the_sky() {
        for body in [
            Body::Mercury,
            Body::Venus,
            Body::Mars,
            Body::Jupiter,
            Body::Saturn,
            Body::Uranus,
            Body::Neptune,
            Body::Earth,
            Body::Moon,
        ] {
            let look = look_for(body, 0.0, 0.38);
            assert!(!look.hide_night, "{} doit occulter le fond", body.name_fr());
        }
        let look = look_for_telescope(Body::Venus, 0.0, 0.38);
        assert!(!look.hide_night);
        let img = render_look(Vec3::new(0.0, 1.0, 0.0), look);
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let night = img.get_pixel(cx - 40, cy);
        assert_eq!(night[3], 255, "nuit Vénus {night:?}");
    }

    #[test]
    fn limb_darkening_dims_the_edge_at_full_phase() {
        let flat = render_look(Vec3::new(1.0, 0.0, 0.0), DiskLook::plain());
        let dark = render_look(
            Vec3::new(1.0, 0.0, 0.0),
            DiskLook {
                limb_darkening: 0.55,
                ..DiskLook::plain()
            },
        );
        let cx = flat.width() / 2;
        let cy = flat.height() / 2;
        let edge_flat = luma(flat.get_pixel(cx + 62, cy));
        let edge_dark = luma(dark.get_pixel(cx + 62, cy));
        let center = luma(dark.get_pixel(cx, cy));
        assert!(
            edge_dark + 20 < edge_flat,
            "limbe {edge_dark} contre {edge_flat}"
        );
        assert!(center > edge_dark + 20, "centre {center} limbe {edge_dark}");
    }

    #[test]
    fn flat_lit_keeps_the_limb_as_bright_as_the_center() {
        let img = render_look(
            Vec3::new(1.0, 0.0, 0.0),
            DiskLook {
                flat_lit: true,
                hide_night: true,
                ..DiskLook::plain()
            },
        );
        let cx = img.width() / 2;
        let cy = img.height() / 2;
        let center = luma(img.get_pixel(cx, cy));
        let limb = luma(img.get_pixel(cx + 62, cy));
        assert!(
            (center as i32 - limb as i32).abs() <= 8,
            "centre {center} limbe {limb}"
        );
        let quarter = render_look(
            Vec3::new(0.0, 1.0, 0.0),
            DiskLook {
                flat_lit: true,
                hide_night: true,
                ..DiskLook::plain()
            },
        );
        let lit = quarter.get_pixel(cx + 40, cy);
        let night = quarter.get_pixel(cx - 40, cy);
        assert_eq!(lit[3], 255, "jour {lit:?}");
        assert_eq!(night[3], 0, "nuit {night:?}");
    }
}
