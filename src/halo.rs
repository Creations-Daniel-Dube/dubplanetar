// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-20        *
// ***************************************************
//! Halo d'un disque : copie éclaircie, flou gaussien, composition Lighten.

use egui::ColorImage;

/// Rayon du flou, en fraction du diamètre du disque. Calé sur la capture Affinity.
const BLUR_OF_DIAMETER: f32 = 0.25;
/// En dessous, le disque est trop sombre pour laisser un halo visible.
const DARK_PEAK: u8 = 46;

/// Disque net, halo en dégradé autour de la zone éclairée.
pub fn apply(disk: &ColorImage, globe_radius_px: f32) -> ColorImage {
    halo(disk, globe_radius_px, false)
}

/// Halo de la Lune : copie très contrastée, presque noire et blanche, puis flou.
/// La lumière cendrée ne doit pas élargir le halo à tout le disque.
pub fn apply_moon(disk: &ColorImage, globe_radius_px: f32) -> ColorImage {
    halo(disk, globe_radius_px, true)
}

fn halo(disk: &ColorImage, globe_radius_px: f32, moon: bool) -> ColorImage {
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
    let moon_cut = moon.then(|| moon_contrast(disk, radius, peak));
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
            if let Some(cut) = moon_cut {
                let glow = moon_mask(f32::from(r.max(g).max(b)), cut) * cut.level * cover;
                source[o] = glow;
                source[o + 1] = glow;
                source[o + 2] = glow;
            } else {
                source[o] = lift(r) * cover;
                source[o + 1] = lift(g) * cover;
                source[o + 2] = lift(b) * cover;
            }
            source[o + 3] = cover;
        }
    }
    if let Some(cut) = moon_cut {
        // Les cratères sombres ne doivent pas trouer le masque : le halo
        // suit la zone éclairée, pas le relief.
        fill_moon_glow(&mut source, out_w, out_h, radius, cut.level);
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
        let keep_disk = sharp_a >= 0.999 && (moon || lit > 0.05);
        if keep_disk {
            pixels.push(egui::Color32::from_rgb(
                to_u8(sharp[o]),
                to_u8(sharp[o + 1]),
                to_u8(sharp[o + 2]),
            ));
            continue;
        }
        let r = sharp[o].max(source[o]);
        let g = sharp[o + 1].max(source[o + 1]);
        let b = sharp[o + 2].max(source[o + 2]);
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

#[derive(Clone, Copy)]
struct MoonCut {
    black: f32,
    white: f32,
    level: f32,
}

/// Seuil de la copie lunaire : la nuit cendrée tombe sous le noir, la surface éclairée monte.
fn moon_contrast(disk: &ColorImage, radius: f32, peak: u8) -> MoonCut {
    let width = disk.size[0];
    let height = disk.size[1];
    let peak_f = f32::from(peak);
    let cx = (width as f32 - 1.0) * 0.5;
    let cy = (height as f32 - 1.0) * 0.5;
    let mut definite = vec![false; width * height];
    let mut lit_floor = peak_f * 0.28;
    let mark = |floor: f32, definite: &mut [bool]| {
        let mut count = 0_usize;
        for y in 0..height {
            for x in 0..width {
                let px = disk.pixels[y * width + x];
                if px.a() == 0 {
                    definite[y * width + x] = false;
                    continue;
                }
                let (r, g, b) = straight(px);
                let on = f32::from(r.max(g).max(b)) >= floor;
                definite[y * width + x] = on;
                count += usize::from(on);
            }
        }
        count
    };
    if mark(lit_floor, &mut definite) < 12 {
        lit_floor = peak_f * 0.18;
        mark(lit_floor, &mut definite);
    }
    let dist = chamfer(&definite, width, height);
    let far_limit = (radius * 0.22).max(3.0);
    let disk_r = radius + 1.5;
    let mut far = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let px = disk.pixels[y * width + x];
            if px.a() == 0 {
                continue;
            }
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            if dx * dx + dy * dy > disk_r * disk_r {
                continue;
            }
            if dist[y * width + x] <= far_limit {
                continue;
            }
            let (r, g, b) = straight(px);
            far.push(f32::from(r.max(g).max(b)));
        }
    }
    let black = if far.len() < 20 || median(&far) > peak_f * 0.22 {
        // Disque presque plein : pas de nappe cendrée à retrancher.
        2.0
    } else {
        (percentile(&far, 0.99) + 2.0).min(peak_f * 0.45)
    };
    let white = (black + ((peak_f - black) * 0.07).max(4.0)).min(peak_f.max(black + 1.0));
    MoonCut {
        black,
        white,
        level: lift(peak),
    }
}

/// Bouche les trous de cratères dans la copie contrastée, sans élargir le terminateur.
fn fill_moon_glow(buf: &mut [f32], width: usize, height: usize, radius: f32, level: f32) {
    let reach = (radius * 0.055).round().clamp(2.0, 28.0) as usize;
    let mut mask = vec![false; width * height];
    let floor = (level * 0.35).max(0.02);
    for (i, slot) in mask.iter_mut().enumerate() {
        *slot = buf[i * 4] >= floor;
    }
    let closed = erode(&dilate(&mask, width, height, reach), width, height, reach);
    for (i, on) in closed.iter().enumerate() {
        let o = i * 4;
        if *on {
            buf[o] = level;
            buf[o + 1] = level;
            buf[o + 2] = level;
            buf[o + 3] = 1.0;
        } else {
            buf[o] = 0.0;
            buf[o + 1] = 0.0;
            buf[o + 2] = 0.0;
            buf[o + 3] = 0.0;
        }
    }
}

fn dilate(mask: &[bool], width: usize, height: usize, radius: usize) -> Vec<bool> {
    morph(mask, width, height, radius, true)
}

fn erode(mask: &[bool], width: usize, height: usize, radius: usize) -> Vec<bool> {
    morph(mask, width, height, radius, false)
}

fn morph(mask: &[bool], width: usize, height: usize, radius: usize, dilate: bool) -> Vec<bool> {
    let mut tmp = vec![false; mask.len()];
    for y in 0..height {
        for x in 0..width {
            let x0 = x.saturating_sub(radius);
            let x1 = (x + radius).min(width - 1);
            let mut hit = !dilate;
            for sx in x0..=x1 {
                let on = mask[y * width + sx];
                if dilate {
                    hit |= on;
                } else {
                    hit &= on;
                }
            }
            tmp[y * width + x] = hit;
        }
    }
    let mut out = vec![false; mask.len()];
    for y in 0..height {
        for x in 0..width {
            let y0 = y.saturating_sub(radius);
            let y1 = (y + radius).min(height - 1);
            let mut hit = !dilate;
            for sy in y0..=y1 {
                let on = tmp[sy * width + x];
                if dilate {
                    hit |= on;
                } else {
                    hit &= on;
                }
            }
            out[y * width + x] = hit;
        }
    }
    out
}

fn moon_mask(luma: f32, cut: MoonCut) -> f32 {
    let span = (cut.white - cut.black).max(1.0);
    let t = ((luma - cut.black) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn chamfer(seed: &[bool], width: usize, height: usize) -> Vec<f32> {
    let mut dist = vec![1.0e6_f32; seed.len()];
    for (slot, on) in dist.iter_mut().zip(seed) {
        if *on {
            *slot = 0.0;
        }
    }
    let diag = std::f32::consts::SQRT_2;
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let mut best = dist[i];
            if x > 0 {
                best = best.min(dist[i - 1] + 1.0);
            }
            if y > 0 {
                best = best.min(dist[i - width] + 1.0);
                if x > 0 {
                    best = best.min(dist[i - width - 1] + diag);
                }
                if x + 1 < width {
                    best = best.min(dist[i - width + 1] + diag);
                }
            }
            dist[i] = best;
        }
    }
    for y in (0..height).rev() {
        for x in (0..width).rev() {
            let i = y * width + x;
            let mut best = dist[i];
            if x + 1 < width {
                best = best.min(dist[i + 1] + 1.0);
            }
            if y + 1 < height {
                best = best.min(dist[i + width] + 1.0);
                if x + 1 < width {
                    best = best.min(dist[i + width + 1] + diag);
                }
                if x > 0 {
                    best = best.min(dist[i + width - 1] + diag);
                }
            }
            dist[i] = best;
        }
    }
    dist
}

fn median(values: &[f32]) -> f32 {
    percentile(values, 0.5)
}

fn percentile(values: &[f32], p: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let i = ((sorted.len() - 1) as f32 * p.clamp(0.0, 1.0)).round() as usize;
    sorted[i]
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
        let halo = apply_moon(&disk, radius);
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
        let halo = apply_moon(&disk, radius);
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
