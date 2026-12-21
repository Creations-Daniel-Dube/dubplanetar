// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-21        *
// ***************************************************
//! Halo d'un disque : copie éclaircie, flou gaussien, composition Lighten.

use egui::ColorImage;

/// Rayon du flou, en fraction du diamètre du disque. Calé sur la capture Affinity.
const BLUR_OF_DIAMETER: f32 = 0.25;
/// En dessous, le disque est trop sombre pour laisser un halo visible.
const DARK_PEAK: u8 = 46;
/// À partir de cette fraction éclairée, le côté nuit est noirci avant le halo.
const MOON_NIGHT_FROM: f64 = 0.48;

/// Disque net, halo en dégradé autour de la zone éclairée.
pub fn apply(disk: &ColorImage, globe_radius_px: f32) -> ColorImage {
    halo(disk, globe_radius_px, None)
}

/// Halo de la Lune. Sur la copie, le côté nuit est noir et le halo vient
/// de la partie éclairée. Le disque affiché n'est pas modifié ici.
/// `sun_x`, `sun_y` : direction du limbe éclairé dans l'image, y vers le bas.
pub fn apply_moon(
    disk: &ColorImage,
    globe_radius_px: f32,
    illuminated: f64,
    sun_x: f32,
    sun_y: f32,
) -> ColorImage {
    halo(
        disk,
        globe_radius_px,
        Some(MoonLight {
            illuminated,
            sun_x,
            sun_y,
        }),
    )
}

/// Direction du limbe éclairé dans l'image nord en haut, y vers le bas.
/// `north_down` retourne l'image de 180°.
pub fn moon_sun_image(bright_limb_pa_rad: f64, north_down: bool) -> (f32, f32) {
    let mut sun_x = -bright_limb_pa_rad.sin() as f32;
    let mut sun_y = -bright_limb_pa_rad.cos() as f32;
    if north_down {
        sun_x = -sun_x;
        sun_y = -sun_y;
    }
    (sun_x, sun_y)
}

/// À partir de 48 % éclairé, le côté nuit devient noir et son limbe
/// s'éteint dans le ciel. Le terminateur reste celui de la phase.
/// En dessous, le disque garde la lumière cendrée et son détail.
pub fn shade_moon_night(
    disk: &mut ColorImage,
    globe_radius_px: f32,
    illuminated: f64,
    sun_x: f32,
    sun_y: f32,
) {
    if illuminated < MOON_NIGHT_FROM {
        return;
    }
    let width = disk.size[0];
    let height = disk.size[1];
    let radius = globe_radius_px.max(1.0);
    let cx = (width as f32 - 1.0) * 0.5;
    let cy = (height as f32 - 1.0) * 0.5;
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let px = disk.pixels[i];
            if px.a() == 0 {
                continue;
            }
            let fade = moon_night_fade(x, y, cx, cy, radius, illuminated, sun_x, sun_y);
            if fade <= 0.001 {
                disk.pixels[i] = egui::Color32::from_rgba_unmultiplied(0, 0, 0, px.a());
            } else if fade < 0.999 {
                let (r, g, b) = straight(px);
                disk.pixels[i] = egui::Color32::from_rgba_unmultiplied(
                    (f32::from(r) * fade).round() as u8,
                    (f32::from(g) * fade).round() as u8,
                    (f32::from(b) * fade).round() as u8,
                    px.a(),
                );
            }
        }
    }
}

#[derive(Clone, Copy)]
struct MoonLight {
    illuminated: f64,
    sun_x: f32,
    sun_y: f32,
}

fn halo(disk: &ColorImage, globe_radius_px: f32, moon: Option<MoonLight>) -> ColorImage {
    let radius = globe_radius_px.max(1.0);
    let sigma = (radius * 2.0 * BLUR_OF_DIAMETER).max(0.8);
    let pad = (sigma * 3.0).ceil() as usize + 2;
    let width = disk.size[0];
    let height = disk.size[1];
    let out_w = width + pad * 2;
    let out_h = height + pad * 2;
    let mut sharp = vec![0.0_f32; out_w * out_h * 4];
    let mut source = vec![0.0_f32; out_w * out_h * 4];
    let mut peak = 0_u8;
    for y in 0..height {
        for x in 0..width {
            let px = disk.pixels[y * width + x];
            if px.a() == 0 {
                continue;
            }
            let (r, g, b) = straight(px);
            peak = peak.max(r).max(g).max(b);
        }
    }
    if peak < DARK_PEAK {
        return pad_image(disk, pad);
    }
    let glow_disk = if let Some(light) = moon {
        black_geometric_night(disk, radius, light)
    } else {
        disk.clone()
    };
    for y in 0..height {
        for x in 0..width {
            let px = disk.pixels[y * width + x];
            let alpha = px.a();
            if alpha == 0 {
                continue;
            }
            let (r, g, b) = straight(px);
            let o = ((y + pad) * out_w + (x + pad)) * 4;
            let cover = f32::from(alpha) / 255.0;
            sharp[o] = f32::from(r) / 255.0 * cover;
            sharp[o + 1] = f32::from(g) / 255.0 * cover;
            sharp[o + 2] = f32::from(b) / 255.0 * cover;
            sharp[o + 3] = cover;
            let glow_px = glow_disk.pixels[y * width + x];
            let (gr, gg, gb) = straight(glow_px);
            source[o] = lift(gr) * cover;
            source[o + 1] = lift(gg) * cover;
            source[o + 2] = lift(gb) * cover;
            source[o + 3] = cover;
        }
    }
    blur_premul(&mut source, out_w, out_h, sigma);
    let mut pixels = Vec::with_capacity(out_w * out_h);
    for i in 0..out_w * out_h {
        let o = i * 4;
        // Lighten sur le fond noir : on compare la lumière visible, pas la
        // couleur renormalisée. Sinon le flou reste clair jusqu'au bord carré
        // de la texture, et le disque perd ses détails.
        let sharp_a = sharp[o + 3];
        let lit = sharp[o].max(sharp[o + 1]).max(sharp[o + 2]);
        // La surface éclairée reste nette. Le Lighten ne sert qu'au ciel et
        // au côté nuit, là où le flou peut dépasser le noir.
        // Sur la Lune, tout le disque reste celui de la vue sans halo :
        // le Lighten sur le terminateur sombre y peignait une bande grise.
        let keep_disk = sharp_a >= 0.999 && (moon.is_some() || lit > 0.05);
        if keep_disk {
            pixels.push(egui::Color32::from_rgb(
                to_u8(sharp[o]),
                to_u8(sharp[o + 1]),
                to_u8(sharp[o + 2]),
            ));
            continue;
        }
        // Le limbe anti-aliasé du côté nuit ne doit pas reprendre le halo :
        // sinon le disque noir se redessine sur le ciel.
        // Seulement le limbe anti-aliasé du disque. Hors du disque, sharp_a
        // est nul : y recopier le noir ouvrait une coquille vide jusqu'à
        // r = sqrt(1,08), et cette coquille se lisait comme deux rectangles
        // en haut et en bas, qui se rejoignent près de la pleine Lune.
        if let Some(light) = moon
            && light.illuminated >= MOON_NIGHT_FROM
            && sharp_a > 0.001
            && moon_limb_night(i, out_w, pad, width, height, radius, light)
        {
            pixels.push(egui::Color32::from_rgb(
                to_u8(sharp[o]),
                to_u8(sharp[o + 1]),
                to_u8(sharp[o + 2]),
            ));
            continue;
        }
        let mut r = sharp[o].max(source[o]);
        let mut g = sharp[o + 1].max(source[o + 1]);
        let mut b = sharp[o + 2].max(source[o + 2]);
        if let Some(light) = moon {
            let fade = night_limb_halo(i, out_w, pad, width, height, radius, light);
            r *= fade;
            g *= fade;
            b *= fade;
        }
        let glow = r.max(g).max(b);
        let alpha = sharp_a.max(glow);
        if alpha <= 0.002 {
            pixels.push(egui::Color32::TRANSPARENT);
        } else {
            pixels.push(egui::Color32::from_rgba_unmultiplied(
                to_u8((r / alpha).min(1.0)),
                to_u8((g / alpha).min(1.0)),
                to_u8((b / alpha).min(1.0)),
                to_u8(alpha),
            ));
        }
    }
    ColorImage::new([out_w, out_h], pixels)
}

/// Agrandit une image du même padding que [`apply`], sans halo.
pub fn pad_like(disk: &ColorImage, globe_radius_px: f32) -> ColorImage {
    let radius = globe_radius_px.max(1.0);
    let sigma = (radius * 2.0 * BLUR_OF_DIAMETER).max(0.8);
    let pad = (sigma * 3.0).ceil() as usize + 2;
    pad_image(disk, pad)
}

/// Pose les anneaux nets par-dessus le globe déjà haloé.
pub fn over(base: &ColorImage, rings: &ColorImage) -> ColorImage {
    let mut out = base.clone();
    let width = base.size[0].min(rings.size[0]);
    let height = base.size[1].min(rings.size[1]);
    for y in 0..height {
        for x in 0..width {
            let ring = rings.pixels[y * rings.size[0] + x];
            if ring.a() == 0 {
                continue;
            }
            let i = y * base.size[0] + x;
            out.pixels[i] = ring;
        }
    }
    out
}

fn pad_image(disk: &ColorImage, pad: usize) -> ColorImage {
    let width = disk.size[0];
    let height = disk.size[1];
    let out_w = width + pad * 2;
    let out_h = height + pad * 2;
    let mut pixels = vec![egui::Color32::TRANSPARENT; out_w * out_h];
    for y in 0..height {
        for x in 0..width {
            pixels[(y + pad) * out_w + (x + pad)] = disk.pixels[y * width + x];
        }
    }
    ColorImage::new([out_w, out_h], pixels)
}

fn moon_incidence(
    x: usize,
    y: usize,
    cx: f32,
    cy: f32,
    radius: f32,
    illuminated: f64,
    sun_x: f32,
    sun_y: f32,
) -> f32 {
    let nx = (x as f32 + 0.5 - cx) / radius;
    let ny = (y as f32 + 0.5 - cy) / radius;
    let r2 = nx * nx + ny * ny;
    if r2 > 1.08 {
        return 1.0;
    }
    let nz = (1.0 - r2.min(1.0)).sqrt();
    let sun_z = (2.0 * illuminated - 1.0) as f32;
    let sky = (1.0 - sun_z * sun_z).max(0.0).sqrt();
    nx * sun_x * sky + ny * sun_y * sky + nz * sun_z
}

fn moon_night_at(
    x: usize,
    y: usize,
    cx: f32,
    cy: f32,
    radius: f32,
    illuminated: f64,
    sun_x: f32,
    sun_y: f32,
) -> bool {
    moon_incidence(x, y, cx, cy, radius, illuminated, sun_x, sun_y) < 0.12
}

/// 1 = côté jour intact. 0 = nuit noire, fondue sur le terminateur.
fn moon_night_fade(
    x: usize,
    y: usize,
    cx: f32,
    cy: f32,
    radius: f32,
    illuminated: f64,
    sun_x: f32,
    sun_y: f32,
) -> f32 {
    let mu = moon_incidence(x, y, cx, cy, radius, illuminated, sun_x, sun_y);
    if mu >= 0.02 {
        return 1.0;
    }
    if mu <= -0.06 {
        return 0.0;
    }
    let t = ((mu + 0.06) / 0.08).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Copie du disque où le côté nuit est noir, pour que le halo ne suive que le jour.
fn black_geometric_night(disk: &ColorImage, radius: f32, light: MoonLight) -> ColorImage {
    let width = disk.size[0];
    let height = disk.size[1];
    let cx = (width as f32 - 1.0) * 0.5;
    let cy = (height as f32 - 1.0) * 0.5;
    let mut pixels = disk.pixels.clone();
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let px = pixels[i];
            if px.a() == 0 {
                continue;
            }
            let night = if light.illuminated >= MOON_NIGHT_FROM {
                moon_night_fade(
                    x,
                    y,
                    cx,
                    cy,
                    radius,
                    light.illuminated,
                    light.sun_x,
                    light.sun_y,
                ) < 0.55
            } else {
                moon_night_at(
                    x,
                    y,
                    cx,
                    cy,
                    radius,
                    light.illuminated,
                    light.sun_x,
                    light.sun_y,
                )
            };
            if night {
                pixels[i] = egui::Color32::from_rgba_unmultiplied(0, 0, 0, px.a());
            } else {
                // Copie contrastée : la zone éclairée part au clair du disque.
                // Le détail reste sur l'image nette, pas dans le flou.
                pixels[i] = egui::Color32::from_rgba_unmultiplied(255, 255, 255, px.a());
            }
        }
    }
    ColorImage::new(disk.size, pixels)
}

/// Bord anti-aliasé du côté nuit, déjà noir sur le disque.
/// Hors du disque, l'appelant ne doit pas s'en servir pour effacer le halo.
fn moon_limb_night(
    index: usize,
    out_w: usize,
    pad: usize,
    width: usize,
    height: usize,
    radius: f32,
    light: MoonLight,
) -> bool {
    let x = index % out_w;
    let y = index / out_w;
    if x < pad || y < pad || x >= pad + width || y >= pad + height {
        return false;
    }
    moon_night_fade(
        x - pad,
        y - pad,
        (width as f32 - 1.0) * 0.5,
        (height as f32 - 1.0) * 0.5,
        radius,
        light.illuminated,
        light.sun_x,
        light.sun_y,
    ) < 0.35
}

/// Hors du disque, retire le halo sur le limbe nuit pour que ce bord se fonde dans le ciel.
fn night_limb_halo(
    index: usize,
    out_w: usize,
    pad: usize,
    width: usize,
    height: usize,
    radius: f32,
    light: MoonLight,
) -> f32 {
    let x = index % out_w;
    let y = index / out_w;
    let cx = pad as f32 + (width as f32 - 1.0) * 0.5;
    let cy = pad as f32 + (height as f32 - 1.0) * 0.5;
    let dx = x as f32 + 0.5 - cx;
    let dy = y as f32 + 0.5 - cy;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist <= radius - 1.5 {
        return 1.0;
    }
    let side = (dx * light.sun_x + dy * light.sun_y) / dist.max(1.0);
    if side >= 0.02 {
        return 1.0;
    }
    // À partir de 48 %, la nuit affichée est noire : un reste de halo
    // redessinerait le limbe. Près de la pleine Lune, le limbe reste éclairé.
    let t = ((0.02 - side) / 0.22).clamp(0.0, 1.0);
    if light.illuminated >= MOON_NIGHT_FROM {
        let hide = ((0.985 - light.illuminated) / 0.06).clamp(0.0, 1.0) as f32;
        1.0 - hide * t
    } else {
        1.0 - 0.90 * t
    }
}

/// Courbe : les tons moyens montent, le haut sature, le noir reste noir.
fn lift(channel: u8) -> f32 {
    let x = f32::from(channel) / 255.0;
    (x.powf(0.62) * 1.08).min(1.0)
}

fn straight(px: egui::Color32) -> (u8, u8, u8) {
    let alpha = px.a();
    if alpha == 0 {
        return (0, 0, 0);
    }
    if alpha == 255 {
        return (px.r(), px.g(), px.b());
    }
    let scale = 255.0 / f32::from(alpha);
    (
        (f32::from(px.r()) * scale).round().clamp(0.0, 255.0) as u8,
        (f32::from(px.g()) * scale).round().clamp(0.0, 255.0) as u8,
        (f32::from(px.b()) * scale).round().clamp(0.0, 255.0) as u8,
    )
}

fn to_u8(value: f32) -> u8 {
    (value * 255.0).round().clamp(0.0, 255.0) as u8
}

fn blur_premul(buf: &mut [f32], width: usize, height: usize, sigma: f32) {
    if width < 2 || height < 2 {
        return;
    }
    let factor = if sigma > 8.0 && width.min(height) > 160 {
        (sigma / 6.0).floor().max(1.0) as usize
    } else {
        1
    };
    if factor == 1 {
        gaussian(buf, width, height, sigma);
        return;
    }
    let (mut small, sw, sh) = downsample(buf, width, height, factor);
    gaussian(&mut small, sw, sh, sigma / factor as f32);
    let up = upsample(&small, sw, sh, width, height);
    buf.copy_from_slice(&up);
}

fn gaussian(buf: &mut [f32], width: usize, height: usize, sigma: f32) {
    let kernel = kernel(sigma);
    let radius = (kernel.len() / 2) as i32;
    let mut tmp = vec![0.0_f32; buf.len()];
    for y in 0..height {
        for x in 0..width {
            let mut acc = [0.0_f32; 4];
            for (k, weight) in kernel.iter().enumerate() {
                let sx = (x as i32 + k as i32 - radius).clamp(0, width as i32 - 1) as usize;
                let i = (y * width + sx) * 4;
                acc[0] += buf[i] * weight;
                acc[1] += buf[i + 1] * weight;
                acc[2] += buf[i + 2] * weight;
                acc[3] += buf[i + 3] * weight;
            }
            let o = (y * width + x) * 4;
            tmp[o..o + 4].copy_from_slice(&acc);
        }
    }
    for y in 0..height {
        for x in 0..width {
            let mut acc = [0.0_f32; 4];
            for (k, weight) in kernel.iter().enumerate() {
                let sy = (y as i32 + k as i32 - radius).clamp(0, height as i32 - 1) as usize;
                let i = (sy * width + x) * 4;
                acc[0] += tmp[i] * weight;
                acc[1] += tmp[i + 1] * weight;
                acc[2] += tmp[i + 2] * weight;
                acc[3] += tmp[i + 3] * weight;
            }
            let o = (y * width + x) * 4;
            buf[o..o + 4].copy_from_slice(&acc);
        }
    }
}

fn kernel(sigma: f32) -> Vec<f32> {
    let sigma = sigma.max(0.35);
    let radius = (sigma * 3.0).ceil() as i32;
    let mut weights = Vec::with_capacity((radius * 2 + 1) as usize);
    let s2 = 2.0 * sigma * sigma;
    let mut sum = 0.0;
    for i in -radius..=radius {
        let w = (-(i * i) as f32 / s2).exp();
        weights.push(w);
        sum += w;
    }
    for w in &mut weights {
        *w /= sum;
    }
    weights
}

fn downsample(buf: &[f32], width: usize, height: usize, factor: usize) -> (Vec<f32>, usize, usize) {
    let sw = width.div_ceil(factor).max(1);
    let sh = height.div_ceil(factor).max(1);
    let mut out = vec![0.0_f32; sw * sh * 4];
    for y in 0..sh {
        for x in 0..sw {
            let mut acc = [0.0_f32; 4];
            let mut count = 0.0;
            for oy in 0..factor {
                let sy = y * factor + oy;
                if sy >= height {
                    break;
                }
                for ox in 0..factor {
                    let sx = x * factor + ox;
                    if sx >= width {
                        break;
                    }
                    let i = (sy * width + sx) * 4;
                    acc[0] += buf[i];
                    acc[1] += buf[i + 1];
                    acc[2] += buf[i + 2];
                    acc[3] += buf[i + 3];
                    count += 1.0;
                }
            }
            let o = (y * sw + x) * 4;
            out[o] = acc[0] / count;
            out[o + 1] = acc[1] / count;
            out[o + 2] = acc[2] / count;
            out[o + 3] = acc[3] / count;
        }
    }
    (out, sw, sh)
}

fn upsample(buf: &[f32], sw: usize, sh: usize, width: usize, height: usize) -> Vec<f32> {
    let mut out = vec![0.0_f32; width * height * 4];
    let sx = sw as f32 / width as f32;
    let sy = sh as f32 / height as f32;
    for y in 0..height {
        let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (sh - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let ty = fy - y0 as f32;
        for x in 0..width {
            let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (sw - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let tx = fx - x0 as f32;
            let o = (y * width + x) * 4;
            for c in 0..4 {
                let p00 = buf[(y0 * sw + x0) * 4 + c];
                let p10 = buf[(y0 * sw + x1) * 4 + c];
                let p01 = buf[(y1 * sw + x0) * 4 + c];
                let p11 = buf[(y1 * sw + x1) * 4 + c];
                let top = p00 + (p10 - p00) * tx;
                let bot = p01 + (p11 - p01) * tx;
                out[o + c] = top + (bot - top) * ty;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crescent() -> (ColorImage, f32) {
        let side = 96;
        let radius = 28.0;
        let center = (side as f32 - 1.0) * 0.5;
        let mut pixels = vec![egui::Color32::TRANSPARENT; side * side];
        for y in 0..side {
            for x in 0..side {
                let dx = x as f32 + 0.5 - center;
                let dy = y as f32 + 0.5 - center;
                let rr = dx * dx + dy * dy;
                if rr > radius * radius {
                    continue;
                }
                // Croissant éclairé à gauche, comme Vénus sur la capture.
                let z = (radius * radius - rr).max(0.0).sqrt();
                let lit = -dx * 0.92 + z * 0.18 > 0.08 * radius;
                pixels[y * side + x] = if lit {
                    egui::Color32::from_rgb(255, 255, 255)
                } else {
                    egui::Color32::from_rgb(0, 0, 0)
                };
            }
        }
        (ColorImage::new([side, side], pixels), radius)
    }

    fn full_disk() -> (ColorImage, f32) {
        let side = 80;
        let radius = 22.0;
        let center = (side as f32 - 1.0) * 0.5;
        let mut pixels = vec![egui::Color32::TRANSPARENT; side * side];
        for y in 0..side {
            for x in 0..side {
                let dx = x as f32 + 0.5 - center;
                let dy = y as f32 + 0.5 - center;
                if dx * dx + dy * dy <= radius * radius {
                    pixels[y * side + x] = egui::Color32::from_rgb(240, 240, 236);
                }
            }
        }
        (ColorImage::new([side, side], pixels), radius)
    }

    fn luma(px: egui::Color32) -> u8 {
        px.r().max(px.g()).max(px.b())
    }

    #[test]
    fn crescent_halo_shows_on_both_sides_and_keeps_the_shape() {
        let (disk, radius) = crescent();
        let halo = apply(&disk, radius);
        let pad = (halo.size[0] - disk.size[0]) / 2;
        let center = pad + disk.size[0] / 2;
        let outer =
            halo.pixels[center * halo.size[0] + (center as f32 - radius - 4.0).round() as usize];
        let inner = halo.pixels[center * halo.size[0] + (center as f32 + 6.0).round() as usize];
        let dark_limb =
            halo.pixels[center * halo.size[0] + (center as f32 + radius + 4.0).round() as usize];
        assert!(
            luma(outer) > 18,
            "limbe extérieur du croissant trop faible : {}",
            luma(outer)
        );
        assert!(
            luma(inner) > 18,
            "terminateur du croissant trop faible : {}",
            luma(inner)
        );
        assert!(
            luma(dark_limb) * 3 < luma(outer),
            "le halo du croissant ne doit pas remplir le disque : {} contre {}",
            luma(dark_limb),
            luma(outer)
        );
    }

    #[test]
    fn full_disk_halo_is_round_and_fades() {
        let (disk, radius) = full_disk();
        let halo = apply(&disk, radius);
        let pad = (halo.size[0] - disk.size[0]) / 2;
        let center = pad + disk.size[0] / 2;
        let sample = |dx: f32| {
            let x = (center as f32 + dx).round() as usize;
            luma(halo.pixels[center * halo.size[0] + x])
        };
        let left = sample(-(radius + 4.0));
        let right = sample(radius + 4.0);
        let far = sample(radius + radius * 1.6);
        let core = sample(0.0);
        assert!(left > 16 && right > 16, "halo plein {left} {right}");
        assert!(
            (i16::from(left) - i16::from(right)).unsigned_abs() < 24,
            "halo plein dissymétrique : {left} {right}"
        );
        assert!(
            far * 3 < left,
            "le halo ne s'éteint pas : {far} contre {left}"
        );
        assert!(core >= 230, "le disque net doit rester clair : {core}");
    }

    #[test]
    fn saturn_ring_stays_sharp_over_the_halo() {
        let (disk, radius) = full_disk();
        let mut rings = ColorImage::filled(disk.size, egui::Color32::TRANSPARENT);
        let ring_x = disk.size[0] / 2 + radius as usize + 2;
        let ring_y = disk.size[1] / 2;
        rings.pixels[ring_y * rings.size[0] + ring_x] = egui::Color32::from_rgb(230, 206, 150);
        let haloed = apply(&disk, radius);
        let padded = pad_like(&rings, radius);
        let composed = over(&haloed, &padded);
        let pad = (composed.size[0] - rings.size[0]) / 2;
        let px = composed.pixels[(ring_y + pad) * composed.size[0] + ring_x + pad];
        assert_eq!(px, egui::Color32::from_rgb(230, 206, 150));
        let near = haloed.pixels[(ring_y + pad) * haloed.size[0] + ring_x + pad];
        assert_ne!(
            near,
            egui::Color32::from_rgb(230, 206, 150),
            "sans la couche nette, ce pixel serait le halo du globe"
        );
    }

    #[test]
    fn halo_texture_corners_stay_transparent() {
        let (disk, radius) = full_disk();
        let halo = apply(&disk, radius);
        let side = halo.size[0];
        let corner = halo.pixels[0];
        let edge = halo.pixels[side / 2];
        assert_eq!(luma(corner), 0, "coin de texture encore visible");
        assert!(
            luma(edge) < 4,
            "le halo n'atteint pas le bord en fondu : {}",
            luma(edge)
        );
        let center = side / 2;
        let axis_at = (center as f32 + radius + 4.0).round() as usize;
        let axis = luma(halo.pixels[center * side + axis_at]);
        let far = (radius * 1.35).round() as usize;
        let diagonal = luma(halo.pixels[(center - far) * side + (center + far)]);
        assert!(axis > 12, "halo axial trop faible : {axis}");
        assert!(
            diagonal * 2 < axis,
            "le halo reste trop fort vers le coin : diagonale {diagonal} contre axe {axis}"
        );
    }

    #[test]
    fn moon_detail_survives_the_lighten() {
        let side = 64;
        let radius = 20.0;
        let center = (side as f32 - 1.0) * 0.5;
        let mut pixels = vec![egui::Color32::TRANSPARENT; side * side];
        for y in 0..side {
            for x in 0..side {
                let dx = x as f32 + 0.5 - center;
                let dy = y as f32 + 0.5 - center;
                if dx * dx + dy * dy <= radius * radius {
                    let dark = dx.abs() < 4.0 && dy.abs() < 4.0;
                    pixels[y * side + x] = if dark {
                        egui::Color32::from_rgb(70, 70, 68)
                    } else {
                        egui::Color32::from_rgb(210, 210, 204)
                    };
                }
            }
        }
        let disk = ColorImage::new([side, side], pixels);
        let halo = apply(&disk, radius);
        let pad = (halo.size[0] - side) / 2;
        let mid = pad + side / 2;
        let maria = halo.pixels[mid * halo.size[0] + mid];
        let highland = halo.pixels[mid * halo.size[0] + mid + 10];
        assert!(
            luma(maria) < 110,
            "la mer lunaire est lavée : {}",
            luma(maria)
        );
        assert!(
            luma(highland) > luma(maria) + 40,
            "le contraste lunaire a disparu : {} contre {}",
            luma(highland),
            luma(maria)
        );
    }

    fn moon_crescent() -> (ColorImage, f32) {
        let side = 96;
        let radius = 28.0;
        let center = (side as f32 - 1.0) * 0.5;
        let mut pixels = vec![egui::Color32::TRANSPARENT; side * side];
        for y in 0..side {
            for x in 0..side {
                let dx = x as f32 + 0.5 - center;
                let dy = y as f32 + 0.5 - center;
                let rr = dx * dx + dy * dy;
                if rr > radius * radius {
                    continue;
                }
                // Croissant éclairé à droite, nuit cendrée à gauche, mer sombre sur le jour.
                let z = (radius * radius - rr).max(0.0).sqrt();
                let lit = dx * 0.92 + z * 0.18 > 0.08 * radius;
                let maria = lit && dx > 8.0 && dx < 16.0 && dy.abs() < 5.0;
                pixels[y * side + x] = if maria {
                    egui::Color32::from_rgb(62, 62, 60)
                } else if lit {
                    egui::Color32::from_rgb(210, 210, 204)
                } else {
                    egui::Color32::from_rgb(16, 16, 15)
                };
            }
        }
        (ColorImage::new([side, side], pixels), radius)
    }

    #[test]
    fn moon_halo_follows_the_lit_crescent_not_the_earthshine() {
        let (disk, radius) = moon_crescent();
        let halo = apply_moon(&disk, radius, 0.40, 1.0, 0.0);
        let pad = (halo.size[0] - disk.size[0]) / 2;
        let center = pad + disk.size[0] / 2;
        let lit_limb =
            halo.pixels[center * halo.size[0] + (center as f32 + radius + 4.0).round() as usize];
        let night_limb =
            halo.pixels[center * halo.size[0] + (center as f32 - radius - 4.0).round() as usize];
        let terminator = halo.pixels
            [center * halo.size[0] + (center as f32 - radius * 0.55).round() as usize];
        assert!(
            luma(lit_limb) > 18,
            "limbe éclairé trop faible : {}",
            luma(lit_limb)
        );
        assert!(
            luma(night_limb) * 3 < luma(lit_limb),
            "le halo lunaire suit encore tout le disque : nuit {} contre jour {}",
            luma(night_limb),
            luma(lit_limb)
        );
        assert_eq!(
            terminator,
            egui::Color32::from_rgb(16, 16, 15),
            "le terminateur lunaire doit rester celui du disque, sans bande grise"
        );
        let maria = halo.pixels[center * halo.size[0] + (center as f32 + 12.0).round() as usize];
        assert!(
            luma(maria) < 100,
            "la mer lunaire est lavée : {}",
            luma(maria)
        );
        // Le chemin des planètes reste celui d'avant : la nuit cendrée y nourrit encore le halo.
        let planet = apply(&disk, radius);
        let planet_night =
            planet.pixels[center * planet.size[0] + (center as f32 - radius - 4.0).round() as usize];
        assert!(
            luma(planet_night) > luma(night_limb),
            "le halo des planètes ne doit pas reprendre le masque lunaire"
        );
    }

    #[test]
    fn moon_full_disk_halo_stays_round() {
        let side = 80;
        let radius = 22.0;
        let center = (side as f32 - 1.0) * 0.5;
        let mut pixels = vec![egui::Color32::TRANSPARENT; side * side];
        for y in 0..side {
            for x in 0..side {
                let dx = x as f32 + 0.5 - center;
                let dy = y as f32 + 0.5 - center;
                if dx * dx + dy * dy <= radius * radius {
                    let dark = dx.abs() < 4.0 && dy.abs() < 4.0;
                    pixels[y * side + x] = if dark {
                        egui::Color32::from_rgb(70, 70, 68)
                    } else {
                        egui::Color32::from_rgb(210, 210, 204)
                    };
                }
            }
        }
        let disk = ColorImage::new([side, side], pixels);
        let halo = apply_moon(&disk, radius, 0.98, 1.0, 0.0);
        let pad = (halo.size[0] - side) / 2;
        let mid = pad + side / 2;
        let sample = |dx: f32| {
            let x = (mid as f32 + dx).round() as usize;
            luma(halo.pixels[mid * halo.size[0] + x])
        };
        let left = sample(-(radius + 4.0));
        let right = sample(radius + 4.0);
        let maria = halo.pixels[mid * halo.size[0] + mid];
        assert!(left > 16 && right > 16, "halo lunaire plein {left} {right}");
        assert!(
            (i16::from(left) - i16::from(right)).unsigned_abs() < 24,
            "halo lunaire plein dissymétrique : {left} {right}"
        );
        assert!(
            luma(maria) < 110,
            "la mer du disque plein est lavée : {}",
            luma(maria)
        );
    }

    #[test]
    fn moon_gibbous_halo_uses_the_lit_side_after_black_night() {
        let side = 96;
        let radius = 28.0;
        let center = (side as f32 - 1.0) * 0.5;
        let mut pixels = vec![egui::Color32::TRANSPARENT; side * side];
        for y in 0..side {
            for x in 0..side {
                let dx = x as f32 + 0.5 - center;
                let dy = y as f32 + 0.5 - center;
                let rr = dx * dx + dy * dy;
                if rr > radius * radius {
                    continue;
                }
                // Gibbeuse éclairée à droite, nuit sombre à gauche.
                let z = (radius * radius - rr).max(0.0).sqrt();
                let lit = dx * 0.72 + z * 0.22 > -0.18 * radius;
                pixels[y * side + x] = if lit {
                    egui::Color32::from_rgb(210, 210, 204)
                } else {
                    egui::Color32::from_rgb(12, 12, 11)
                };
            }
        }
        let disk = ColorImage::new([side, side], pixels);
        let halo = apply_moon(&disk, radius, 0.78, 1.0, 0.0);
        let pad = (halo.size[0] - disk.size[0]) / 2;
        let mid = pad + disk.size[0] / 2;
        let lit_limb =
            halo.pixels[mid * halo.size[0] + (mid as f32 + radius + 4.0).round() as usize];
        let night_limb =
            halo.pixels[mid * halo.size[0] + (mid as f32 - radius - 4.0).round() as usize];
        let night_disk =
            halo.pixels[mid * halo.size[0] + (mid as f32 - radius * 0.72).round() as usize];
        assert!(
            luma(lit_limb) > 18,
            "limbe éclairé trop faible : {}",
            luma(lit_limb)
        );
        assert!(
            luma(night_limb) * 2 < luma(lit_limb),
            "le halo gibbeux suit encore le côté nuit : nuit {} contre jour {}",
            luma(night_limb),
            luma(lit_limb)
        );
        assert_eq!(
            night_disk,
            egui::Color32::from_rgb(12, 12, 11),
            "le disque lunaire doit rester celui de la vue, sans noircir la nuit affichée"
        );
    }

    #[test]
    fn moon_halo_does_not_cut_the_limb_with_a_black_shell() {
        let side = 220;
        let radius = 80.0;
        let center = (side as f32 - 1.0) * 0.5;
        let mut pixels = vec![egui::Color32::TRANSPARENT; side * side];
        for y in 0..side {
            for x in 0..side {
                let dx = x as f32 + 0.5 - center;
                let dy = y as f32 + 0.5 - center;
                if dx * dx + dy * dy <= radius * radius {
                    pixels[y * side + x] = egui::Color32::from_rgb(210, 210, 204);
                }
            }
        }
        let disk = ColorImage::new([side, side], pixels);
        // Soleil un peu vers le bas, comme la Lune gibbeuse du 21 décembre.
        let halo = apply_moon(&disk, radius, 0.90, 0.99, 0.14);
        let pad = (halo.size[0] - side) / 2;
        let mid = pad + side / 2;
        let sample = |dx: f32, dy: f32| {
            let x = (mid as f32 + dx).round() as usize;
            let y = (mid as f32 + dy).round() as usize;
            luma(halo.pixels[y * halo.size[0] + x])
        };
        // Dans l'ancienne coquille, juste hors du limbe. Le halo y était effacé
        // jusqu'à r = sqrt(1,08), ce qui découpait un rectangle en haut et en bas.
        let top = sample(0.0, -(radius + 2.0));
        let bottom = sample(0.0, radius + 2.0);
        let lit = sample(radius + 4.0, 0.0);
        assert!(lit > 18, "limbe éclairé trop faible : {lit}");
        assert!(
            top > 6,
            "le halo est encore coupé au-dessus du limbe : {top}"
        );
        assert!(
            bottom > 6,
            "le halo est encore coupé sous le limbe : {bottom}"
        );
        let core = sample(0.0, 0.0);
        assert!(core > 180, "le disque a perdu son éclat : {core}");
    }

    #[test]
    fn moon_night_shade_follows_the_terminator() {
        let side = 64;
        let radius = 22.0;
        let center = (side as f32 - 1.0) * 0.5;
        let mut pixels = vec![egui::Color32::TRANSPARENT; side * side];
        for y in 0..side {
            for x in 0..side {
                let dx = x as f32 + 0.5 - center;
                let dy = y as f32 + 0.5 - center;
                if dx * dx + dy * dy <= radius * radius {
                    pixels[y * side + x] = egui::Color32::from_rgb(180, 180, 176);
                }
            }
        }
        let mut gibbous = ColorImage::new([side, side], pixels.clone());
        shade_moon_night(&mut gibbous, radius, 0.63, 1.0, 0.0);
        let mid = side / 2;
        let lit = gibbous.pixels[mid * side + mid + 8];
        let night = gibbous.pixels[mid * side + mid - 12];
        assert!(luma(lit) > 160, "le côté jour a été noirci : {}", luma(lit));
        assert_eq!(luma(night), 0, "le côté nuit reste visible : {}", luma(night));

        let mut high = ColorImage::new([side, side], pixels.clone());
        shade_moon_night(&mut high, radius, 0.90, 1.0, 0.0);
        let inner = high.pixels[mid * side + mid - 6];
        assert!(
            luma(inner) > 160,
            "à 90 % le disque éclairé a été mangé : {}",
            luma(inner)
        );

        let mut crescent = ColorImage::new([side, side], pixels);
        shade_moon_night(&mut crescent, radius, 0.24, 1.0, 0.0);
        let earth = crescent.pixels[mid * side + mid - 12];
        assert!(
            luma(earth) > 160,
            "sous 48 % la nuit cendrée a été noircie : {}",
            luma(earth)
        );
    }

    #[test]
    fn dark_disk_stays_without_halo() {
        let side = 40;
        let mut pixels = vec![egui::Color32::TRANSPARENT; side * side];
        pixels[20 * side + 20] = egui::Color32::from_rgb(28, 30, 34);
        let disk = ColorImage::new([side, side], pixels);
        let halo = apply(&disk, 8.0);
        let pad = (halo.size[0] - side) / 2;
        let beside = halo.pixels[(20 + pad) * halo.size[0] + (28 + pad)];
        assert_eq!(luma(beside), 0);
    }
}
