//! Rendu des comètes : marqueur pour les faibles ; billboard texturé (coma + queues) pour les brillantes.
//!
//! Objectif visuel : noyau ponctuel, coma douce, queue ionique cyan filamenteuse, et surtout une
//! queue de gaz/poussière en « fumée » volumineuse (voile + streamers) dont largeur, densité et
//! longueur suivent la magnitude estimée.

use crate::ephemeris::Vec3;

/// Référence « spectacle » : magnitude ≈ −4 (coma + longues queues).
const MAG_SPECTACULAR: f64 = -4.0;
/// Au-delà : plus de queue, mais le marqueur reste au plancher visible.
const MAG_NO_TAIL: f64 = 12.0;
/// Taille mini du point sur la carte (px) — toujours repérable (zoom ≈ 1).
const MIN_MARKER_PX: f32 = 5.0;
/// Taille de référence à zoom≈1 pour une comète type mag −4 (tête / marqueur).
const REF_MARKER_PX: f32 = 18.0;
/// Même plage de zoom que la carte Système Solaire (`size_scale`).
const SIZE_SCALE_MIN: f64 = 0.7;
const SIZE_SCALE_MAX: f64 = 28.0;
/// Plafond tête comète au zoom max (px) — suit le zoom, sans manger tout l'écran.
const HEAD_DIAM_CAP_PX: f32 = 220.0;
/// Fraction de la hauteur atlas occupée par le diamètre du halo (2 × dust_r / H).
const HEAD_TEX_FRAC: f32 = 0.30;

/// Atlas carte : très allongé — tête compacte à gauche, queues longues.
pub const ATLAS_W: usize = 512;
pub const ATLAS_H: usize = 128;
/// Doit rester égal à `ATLAS_W / ATLAS_H` : sinon la coma ronde devient un ovale à l'écran.
const ATLAS_ASPECT: f32 = ATLAS_W as f32 / ATLAS_H as f32;
/// Position U du noyau (plus à gauche → plus de place pour les queues).
const NUCLEUS_U: f32 = 0.14;
pub const N_TIERS: usize = 3;
pub const N_VARIANTS: usize = 3;

/// Intensité de queue cuite dans chaque palier d'atlas (faible → spectacle).
/// Écarts marqués : la fumée (largeur / densité) doit se lire clairement avec la magnitude.
const TIER_TAIL: [f32; N_TIERS] = [0.32, 0.62, 0.98];

/// Style dérivé de la magnitude estimée (carte Système Solaire).
#[derive(Clone, Copy, Debug)]
pub struct MagStyle {
    /// Rayon / échelle du symbole (px).
    pub size_px: f32,
    /// Opacité de base 0…1 (lié à `glow`).
    pub alpha: f32,
    /// Luminosité perçue 0…1 (mag −4 → ~1, mag 30 → ~0.1) — sans grossir le sprite.
    pub glow: f32,
    /// 0 = pas de queue ; 1 = queues type mag −4.
    pub tail: f32,
    pub show_label: bool,
    /// Rayon de hit-test (reste cliquable même si presque invisible).
    pub hit_radius: f32,
}

/// Atlas de billboards pré-générés : `[tier][variant]`.
pub struct CometSpriteAtlas {
    textures: [[egui::TextureHandle; N_VARIANTS]; N_TIERS],
}

impl CometSpriteAtlas {
    pub fn build(ctx: &egui::Context) -> Self {
        let mut textures: [[Option<egui::TextureHandle>; N_VARIANTS]; N_TIERS] =
            std::array::from_fn(|_| std::array::from_fn(|_| None));
        for tier in 0..N_TIERS {
            for variant in 0..N_VARIANTS {
                let image = billboard_image(
                    ATLAS_W,
                    ATLAS_H,
                    BillboardParams {
                        tail: TIER_TAIL[tier],
                        variant: variant as u8,
                        alpha: 1.0,
                    },
                );
                let name = format!("comet-billboard-t{tier}-v{variant}");
                textures[tier][variant] = Some(ctx.load_texture(
                    name,
                    image,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        Self {
            textures: textures.map(|row| row.map(|t| t.expect("atlas texture"))),
        }
    }

    pub fn pick(&self, style: MagStyle, designation: &str) -> Option<&egui::TextureHandle> {
        let tier = sprite_tier(style)?;
        let variant = variant_for(designation);
        Some(&self.textures[tier][variant])
    }
}

/// Poids de taille 1 à mag −4 → ~0 à mag ≥ 30.
pub fn brightness_weight(mag: f64) -> f64 {
    let m = mag.clamp(MAG_SPECTACULAR, 30.0);
    let t = (30.0 - m) / (30.0 - MAG_SPECTACULAR);
    t.powf(2.2)
}

/// Luminosité **affichée** (indépendante de la taille) :
/// mag −4 → 1, mag −1 → ~0.85, mag 12 → ~0.40, mag 30 → ~0.10, mag 60 → plancher.
pub fn display_luminance(mag: f64) -> f32 {
    let m = mag.clamp(MAG_SPECTACULAR, 60.0);
    let t = ((m - MAG_SPECTACULAR) / (60.0 - MAG_SPECTACULAR)).clamp(0.0, 1.0);
    let lum = (1.0 - t).powf(3.1);
    (lum as f32).clamp(0.08, 1.0)
}

pub fn style_from_magnitude(mag: Option<f64>, size_scale: f64) -> MagStyle {
    let mag = mag.unwrap_or(12.0);
    let w = brightness_weight(mag);
    let glow = display_luminance(mag);
    // Suit le zoom de la carte (comme les planètes), pas un plafond à 2.5.
    let scale = size_scale.clamp(SIZE_SCALE_MIN, SIZE_SCALE_MAX) as f32;
    // Base à zoom≈1 selon la magnitude, puis × scale.
    let base_px = MIN_MARKER_PX + (REF_MARKER_PX - MIN_MARKER_PX) * w as f32;
    let size_px = (base_px * scale).max(MIN_MARKER_PX);
    let alpha = glow;
    // Queue : courbe un peu plus douce que la taille, pour qu'une mag ~1–4
    // (NEOWISE…) ait déjà une fumée bien lisible, pas seulement un trait.
    let tail = if mag >= MAG_NO_TAIL {
        0.0
    } else {
        let tw = ((MAG_NO_TAIL - mag) / (MAG_NO_TAIL - MAG_SPECTACULAR)).clamp(0.0, 1.0);
        (tw.powf(1.15) * w.powf(0.35)) as f32
    };
    let tail = tail.clamp(0.0, 1.0);
    let head_diam = head_diameter_px(size_px, tail);
    MagStyle {
        size_px,
        alpha,
        glow,
        tail,
        show_label: true,
        hit_radius: if tail >= 0.05 {
            head_diam * 0.65 + 6.0
        } else {
            (size_px * 0.35).clamp(6.0, 80.0)
        },
    }
}

/// Diamètre de tête (coma+halo) à l'écran — proportionnel au zoom via `size_px`.
fn head_diameter_px(size_px: f32, tail: f32) -> f32 {
    let diam = size_px * (0.42 + 0.28 * tail);
    diam.clamp(MIN_MARKER_PX * 0.85, HEAD_DIAM_CAP_PX)
}

fn sprite_tier(style: MagStyle) -> Option<usize> {
    if style.tail < 0.05 {
        None
    } else if style.tail < 0.35 {
        Some(0)
    } else if style.tail < 0.65 {
        Some(1)
    } else {
        Some(2)
    }
}

pub fn variant_for(designation: &str) -> usize {
    let mut h = 2166136261_u32;
    for b in designation.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(16777619);
    }
    (h as usize) % N_VARIANTS
}

/// Direction anti-Soleil dans le plan caméra (Y vers le haut).
pub fn anti_sun_cam(pos_ecl: Vec3, cam_right: Vec3, cam_up: Vec3) -> Option<(f32, f32)> {
    let anti = pos_ecl.normalized();
    let sx = anti.dot(cam_right) as f32;
    let sy = anti.dot(cam_up) as f32;
    let len = (sx * sx + sy * sy).sqrt();
    if len < 1.0e-4 {
        None
    } else {
        Some((sx / len, sy / len))
    }
}

/// Paramètres d'un billboard procédural.
#[derive(Clone, Copy, Debug)]
pub struct BillboardParams {
    pub tail: f32,
    pub variant: u8,
    pub alpha: f32,
}

/// Peint une comète à l'écran selon la magnitude estimée.
pub fn paint_comet(
    painter: &egui::Painter,
    nucleus: egui::Pos2,
    dir_cam: Option<(f32, f32)>,
    style: MagStyle,
    sprite: Option<&egui::TextureHandle>,
) {
    let Some(tex) = sprite.filter(|_| style.tail >= 0.05) else {
        paint_faint_marker(painter, nucleus, style);
        return;
    };
    let Some((sx, sy)) = dir_cam else {
        paint_faint_marker(painter, nucleus, style);
        return;
    };
    // Espace écran egui : Y vers le bas → inverser la composante caméra Y.
    let tx = sx;
    let ty = -sy;

    // Tête compacte à zoom 1 ; grossit avec `size_px` (zoom carte).
    let head_diam = head_diameter_px(style.size_px, style.tail);
    let height = head_diam / HEAD_TEX_FRAC;
    // Longueur affichée : suit aussi la magnitude (tail) — comète brillante = queue plus longue.
    let length_k = 0.78 + 0.55 * style.tail;
    let width = height * ATLAS_ASPECT * length_k;
    let glow = style.glow;
    // Brillant → tint presque opaque ; faible → sprite plus transparent (sans grossir).
    // Légère boost d'alpha avec `tail` pour densifier la fumée des objets actifs.
    let tint_a = (65.0 + 160.0 * glow + 45.0 * style.tail).clamp(65.0, 255.0) as u8;
    let tint = egui::Color32::from_rgba_unmultiplied(255, 255, 255, tint_a);
    paint_billboard(painter, tex.id(), nucleus, tx, ty, width, height, tint);

    // Poinçon de luminosité sur les très brillantes (Hale-Bopp…) : plus « allumé »
    // sans changer la silhouette globale.
    if glow > 0.72 {
        let punch = ((glow - 0.72) / 0.28).clamp(0.0, 1.0);
        let core_r = (head_diam * (0.12 + 0.10 * punch)).clamp(1.2, head_diam * 0.35);
        painter.circle_filled(
            nucleus,
            core_r * 1.8,
            egui::Color32::from_rgba_unmultiplied(255, 250, 235, (55.0 + 70.0 * punch) as u8),
        );
        painter.circle_filled(
            nucleus,
            core_r * 0.55,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, (160.0 + 95.0 * punch) as u8),
        );
    }
}

fn paint_faint_marker(painter: &egui::Painter, nucleus: egui::Pos2, style: MagStyle) {
    let glow = style.glow;
    // Suit le zoom ; reste plus discret qu'une comète brillante.
    let r = (style.size_px * (0.22 + 0.18 * glow)).clamp(2.2, 90.0);
    let halo_a = (18.0 + 50.0 * glow).clamp(12.0, 70.0) as u8;
    let core_a = (40.0 + 130.0 * glow).clamp(28.0, 175.0) as u8;
    painter.circle_filled(
        nucleus,
        r * 1.25,
        egui::Color32::from_rgba_unmultiplied(100, 150, 190, halo_a),
    );
    painter.circle_filled(
        nucleus,
        r * 0.45,
        egui::Color32::from_rgba_unmultiplied(200, 220, 240, core_a),
    );
}

fn paint_billboard(
    painter: &egui::Painter,
    texture_id: egui::TextureId,
    nucleus: egui::Pos2,
    tx: f32,
    ty: f32,
    width: f32,
    height: f32,
    tint: egui::Color32,
) {
    let len = (tx * tx + ty * ty).sqrt().max(1.0e-4);
    let tx = tx / len;
    let ty = ty / len;
    // Base locale : +X = queues, +Y = « haut » texture (égui Y down → -perp for visual up).
    let px = -ty;
    let py = tx;

    let left = -NUCLEUS_U * width;
    let right = (1.0 - NUCLEUS_U) * width;
    let top = -0.5 * height;
    let bottom = 0.5 * height;

    let corner = |lx: f32, ly: f32| {
        egui::pos2(
            nucleus.x + tx * lx + px * ly,
            nucleus.y + ty * lx + py * ly,
        )
    };
    // TL, TR, BR, BL (UV standard).
    let corners = [
        corner(left, top),
        corner(right, top),
        corner(right, bottom),
        corner(left, bottom),
    ];
    let uvs = [
        egui::pos2(0.0, 0.0),
        egui::pos2(1.0, 0.0),
        egui::pos2(1.0, 1.0),
        egui::pos2(0.0, 1.0),
    ];

    let mut mesh = egui::Mesh::with_texture(texture_id);
    let i0 = mesh.vertices.len() as u32;
    for i in 0..4 {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: corners[i],
            uv: uvs[i],
            color: tint,
        });
    }
    mesh.add_triangle(i0, i0 + 1, i0 + 2);
    mesh.add_triangle(i0, i0 + 2, i0 + 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Bruit 2D déterministe (filaments / grain de poussière).
fn hash2(ix: i32, iy: i32) -> f32 {
    let mut n = ix.wrapping_mul(374761393) ^ iy.wrapping_mul(668265263);
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    (n & 0xffff) as f32 / 65535.0
}

fn value_noise(x: f32, y: f32) -> f32 {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let n00 = hash2(x0, y0);
    let n10 = hash2(x0 + 1, y0);
    let n01 = hash2(x0, y0 + 1);
    let n11 = hash2(x0 + 1, y0 + 1);
    let nx0 = n00 + (n10 - n00) * sx;
    let nx1 = n01 + (n11 - n01) * sx;
    nx0 + (nx1 - nx0) * sy
}

/// FBM léger : volume « fumée » (gaz + poussière) plutôt qu'un trait de points.
fn fbm2(x: f32, y: f32, octaves: u32) -> f32 {
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut sum = 0.0;
    let mut norm = 0.0;
    for _ in 0..octaves {
        sum += amp * value_noise(x * freq, y * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.05;
    }
    if norm > 1.0e-4 {
        sum / norm
    } else {
        0.0
    }
}

/// Texture détail / atlas : queues vers **+X**, noyau à `NUCLEUS_U`.
///
/// Largeur ≫ hauteur pour une silhouette de comète (pas un disque flou).
pub fn billboard_image(width: usize, height: usize, params: BillboardParams) -> egui::ColorImage {
    let width = width.clamp(64, 768);
    let height = height.clamp(32, 384);
    let w = width as f32;
    let h = height as f32;
    let mut image = egui::ColorImage::filled([width, height], egui::Color32::TRANSPARENT);
    let tail = params.tail.clamp(0.0, 1.0);
    let alpha = params.alpha.clamp(0.05, 1.0);
    let variant = params.variant % N_VARIANTS as u8;
    let seed = f32::from(variant) * 97.0 + 11.0;

    // Courbure / éventail / longueur selon la variante.
    // `dust_fan` modéré : trop large → silhouette rectangulaire (atlas rempli en Y).
    let (dust_curve, dust_fan, ion_slim, ion_len_k, dust_len_k, dust_bias) = match variant {
        0 => (0.16_f32, 0.92_f32, 0.88_f32, 1.06_f32, 0.94_f32, 0.05_f32),
        1 => (0.26, 1.08, 0.74, 0.94, 1.06, 0.12),
        _ => (0.11, 0.85, 0.96, 1.14, 0.86, -0.07),
    };

    let cx = (w - 1.0) * NUCLEUS_U;
    let cy = (h - 1.0) * 0.5;
    // Activité : mag brillante → fumée un peu plus dense, pas un mur de poussière.
    let act = (0.28 + 0.72 * tail).clamp(0.22, 1.0);
    let smoke_w = 0.42 + 0.38 * tail; // largeur du panache (serrée)
    let smoke_d = 0.35 + 0.95 * tail; // densité / opacité du gaz

    // Tête compacte : noyau + coma cyan (réf. photo).
    // `2 * dust_r ≈ HEAD_TEX_FRAC * h` pour caler le diamètre écran.
    let core_r = h * (0.022 + 0.018 * act);
    let coma_r = h * (0.055 + 0.040 * act);
    let gas_r = h * (0.100 + 0.040 * act);
    let dust_r = h * (0.13 + 0.025 * act);

    let reach = (1.0 - NUCLEUS_U) * w;
    let ion_len = if tail < 0.04 {
        0.0
    } else {
        reach * (0.62 + 0.36 * tail) * ion_len_k
    };
    let dust_len = if tail < 0.04 {
        0.0
    } else {
        reach * (0.58 + 0.40 * tail) * dust_len_k
    };

    for y in 0..height {
        for x in 0..width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let along = dx;
            let across = dy;
            let mut rgb = [0.0_f32; 3];
            let mut a = 0.0_f32;

            let rn = (dx * dx + dy * dy).sqrt();
            if rn < dust_r * 2.8 {
                let core = (-(rn / core_r.max(0.4)).powi(2)).exp();
                let coma = (-(rn / coma_r.max(0.8)).powi(2)).exp();
                let gas_fall = (-(rn / gas_r.max(1.0)).powi(2)).exp();
                let gas_ring = {
                    let u = (rn / gas_r.max(1.0) - 0.55).abs();
                    (-(u * 2.8).powi(2)).exp() * 0.55 + gas_fall * 0.35
                };
                let dust_veil = (-(rn / dust_r.max(1.0)).powi(2)).exp();

                let g_core = core * 2.15 * alpha;
                let g_coma = coma * 0.78 * alpha;
                let g_gas = gas_ring * 0.52 * alpha * (0.50 + 0.50 * act);
                let g_dust = dust_veil * 0.26 * alpha * (0.35 + 0.65 * tail);

                // Noyau blanc chaud + coma teintée cyan-vert (réf.).
                rgb[0] += g_core + g_coma * 0.72;
                rgb[1] += g_core * 0.98 + g_coma * 1.05;
                rgb[2] += g_core * 0.95 + g_coma * 1.12;
                rgb[0] += g_gas * 0.38;
                rgb[1] += g_gas * 0.92;
                rgb[2] += g_gas * 1.40;
                rgb[0] += g_dust * 1.00;
                rgb[1] += g_dust * 0.88;
                rgb[2] += g_dust * 0.55;

                let glow_a = (g_core * 255.0)
                    .max(g_coma * 210.0)
                    .max(g_gas * 150.0)
                    .max(g_dust * 95.0);
                a = a.max(glow_a.min(255.0));
            }

            // --- Queue ionique : cyan fine, streamers droits ---
            if ion_len > 1.0 && along > -core_r * 0.35 && along < ion_len {
                let t = (along / ion_len).clamp(0.0, 1.0);
                let half = h
                    * (0.038 + 0.085 * t)
                    * ion_slim
                    * (0.55 + 0.55 * act)
                    * smoke_w.sqrt();
                let n1 = value_noise(along * 0.075 + seed, across * 0.11);
                let n2 = value_noise(along * 0.20 + 40.0, across * 0.32 + seed * 0.3);
                let wobble = (n1 - 0.5) * half * 0.65;
                let ac = across - wobble;
                let profile = (-(ac / half.max(0.55)).powi(2)).exp();
                let filament = 0.45 + 0.55 * (0.5 + 0.5 * (n2 * 6.283).sin()).powf(2.2);
                let fade = (1.0 - t).powf(0.48) * smoke_d * alpha;
                let ion = profile * fade * filament * (1.25 - 0.40 * t);
                rgb[0] += ion * 0.18;
                rgb[1] += ion * 0.82;
                rgb[2] += ion * 1.55;
                a = a.max((ion * 210.0).min(255.0));
            }

            // --- Fumée / gaz + poussière : panache étroit, bords plumeux ---
            if dust_len > 1.0 && along > -core_r * 0.25 && along < dust_len {
                let t = (along / dust_len).clamp(0.0, 1.0);
                let curve = dust_curve * t * t;
                let center = curve * h * 0.45 + dust_bias * along * 0.7;
                let ac = across - center;

                // Éventail doux : reste nettement plus étroit que la hauteur atlas
                // (sinon → bande brune rectangulaire sur les comètes brillantes).
                let half = h
                    * (0.055 + 0.18 * t.sqrt() * dust_fan)
                    * smoke_w
                    * (0.75 + 0.30 * act);
                let u = ac / half.max(0.8);

                // Enveloppe serrée, bords qui fondent vite.
                let envelope = if u.abs() < 1.25 {
                    let ww = (1.0 - (u / 1.25).abs()).max(0.0);
                    ww * ww * (-(u * u * 2.4)).exp()
                } else {
                    0.0
                };

                // FBM : turbulence de fumée (échelle large + fine).
                let smoke_n = fbm2(
                    along * 0.028 + seed * 0.17,
                    across * 0.08 + 3.1,
                    4,
                );
                let wisps = fbm2(
                    along * 0.085 + seed * 0.41,
                    (across - center) * 0.20 + 19.0,
                    3,
                );
                // Streamers longitudinaux (filaments de gaz).
                let stream = {
                    let s = value_noise(along * 0.055 + seed, across * 0.28);
                    0.40 + 0.60 * (0.5 + 0.5 * ((s * 5.2 + along * 0.01) * 6.283).sin()).powf(1.6)
                };
                // Densité : plus épaisse près du noyau, clairsemée au loin.
                let density = (0.55 + 0.55 * smoke_n)
                    * (0.50 + 0.50 * wisps)
                    * stream
                    * (1.05 - 0.55 * t);

                let fade = (1.0 - t).powf(0.72) * smoke_d * alpha;
                let smoke = envelope * fade * density;

                // Couleur : cyan-gris près de la tête → bleu-gris poussiéreux au loin.
                let warm = (1.0 - t).powf(1.4);
                let cool = t;
                rgb[0] += smoke * (0.55 * warm + 0.42 * cool);
                rgb[1] += smoke * (0.78 * warm + 0.62 * cool);
                rgb[2] += smoke * (1.05 * warm + 0.78 * cool);
                a = a.max((smoke * 195.0).min(255.0));

                // Couche poussière plus chaude / courbée — plus étroite que le voile.
                let dust_half = half * (0.70 + 0.12 * dust_fan);
                let ac_d = across - center * 1.10 - 0.015 * along;
                let u_d = ac_d / dust_half.max(0.8);
                let dust_lobe = if u_d.abs() < 1.05 {
                    let ww = (1.0 - (u_d / 1.05).powi(2)).max(0.0);
                    ww * ww
                } else {
                    0.0
                };
                let grain = 0.55 + 0.45 * fbm2(along * 0.09 + seed * 1.3, across * 0.22, 3);
                let dust_fade = (1.0 - t).powf(1.05) * smoke_d * alpha * 0.70;
                let dust = dust_lobe * dust_fade * grain * (0.95 - 0.35 * t);
                rgb[0] += dust * 1.05;
                rgb[1] += dust * 0.78;
                rgb[2] += dust * 0.40;
                a = a.max((dust * 140.0).min(255.0));

                // Second lobe asymétrique discret (variantes 0/1).
                if variant != 2 {
                    let ac2 = across + center * 0.28 + 0.03 * along;
                    let u2 = ac2 / (half * 1.05).max(0.8);
                    let lobe2 = if u2.abs() < 1.0 {
                        let ww = (1.0 - u2.abs()).max(0.0);
                        ww * ww * 0.18
                    } else {
                        0.0
                    };
                    let d2 = lobe2 * fade * (0.70 + 0.30 * wisps);
                    rgb[0] += d2 * 0.65;
                    rgb[1] += d2 * 0.70;
                    rgb[2] += d2 * 0.80;
                    a = a.max((d2 * 110.0).min(255.0));
                }
            }

            if a < 1.5 {
                continue;
            }
            let peak = rgb[0].max(rgb[1]).max(rgb[2]).max(1.0e-4);
            let scale = if peak > 1.0 {
                (1.0 + 0.22 * (peak - 1.0)).recip()
            } else {
                1.0
            };
            let tone = |v: f32| (v * scale).clamp(0.0, 1.0);
            image.pixels[y * width + x] = egui::Color32::from_rgba_unmultiplied(
                (tone(rgb[0]) * 255.0).round() as u8,
                (tone(rgb[1]) * 255.0).round() as u8,
                (tone(rgb[2]) * 255.0).round() as u8,
                a.round().clamp(0.0, 255.0) as u8,
            );
        }
    }
    image
}

/// Texture pour la fenêtre détail (même générateur, orientation +X).
pub fn sprite_image(side: usize, mag: Option<f64>) -> egui::ColorImage {
    let style = style_from_magnitude(mag, 1.0);
    let width = side.clamp(96, 512);
    let height = ((width as f32) / ATLAS_ASPECT).round() as usize;
    billboard_image(
        width,
        height.max(48),
        BillboardParams {
            tail: style.tail.max(0.18),
            variant: 0,
            alpha: style.alpha,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faint_comets_stay_visible_without_huge_tails() {
        let bright = style_from_magnitude(Some(-4.0), 1.0);
        let mid = style_from_magnitude(Some(6.0), 1.0);
        let faint = style_from_magnitude(Some(15.0), 1.0);
        let ghost = style_from_magnitude(Some(20.0), 1.0);
        assert!(bright.size_px > 14.0);
        assert!((bright.size_px - REF_MARKER_PX).abs() < 0.5);
        assert!(bright.tail > 0.7);
        assert!(bright.show_label);
        assert!(mid.size_px < bright.size_px);
        assert!(faint.size_px >= MIN_MARKER_PX);
        assert!(faint.tail < 0.05);
        assert!(faint.show_label);
        assert!(ghost.size_px >= MIN_MARKER_PX);
        assert!(ghost.glow >= 0.08);
        assert!(ghost.glow < bright.glow);
        assert!(mid.glow < bright.glow);
        assert!(faint.glow < mid.glow);
        assert!(bright.glow > 0.8);
        assert!(ghost.show_label);
        let zoomed = style_from_magnitude(Some(-0.9), 16.0);
        assert!(
            zoomed.size_px > bright.size_px * 4.0,
            "les comètes doivent grossir avec le zoom"
        );
    }

    #[test]
    fn luminance_orders_bright_above_faint() {
        let hale = display_luminance(-0.9);
        let m12 = display_luminance(12.0);
        let m20 = display_luminance(20.0);
        let m30 = display_luminance(30.0);
        assert!(hale > m12);
        assert!(m12 > m20);
        assert!(m20 > m30);
        assert!(m30 >= 0.08);
    }

    #[test]
    fn billboard_has_visible_pixels() {
        let img = billboard_image(
            128,
            56,
            BillboardParams {
                tail: 0.9,
                variant: 1,
                alpha: 1.0,
            },
        );
        let lit = img.pixels.iter().filter(|p| p.a() > 10).count();
        assert!(lit > 80, "lit={lit}");
        assert_eq!(sprite_tier(style_from_magnitude(Some(-4.0), 1.0)), Some(2));
        assert_eq!(sprite_tier(style_from_magnitude(Some(15.0), 1.0)), None);
        assert_ne!(variant_for("C/2024 M1"), variant_for("0012P"));
    }

    #[test]
    fn billboard_is_elongated_not_blob() {
        let img = billboard_image(
            192,
            72,
            BillboardParams {
                tail: 0.95,
                variant: 0,
                alpha: 1.0,
            },
        );
        let w = img.width();
        let h = img.height();
        // Plus de pixels lités à droite du noyau (queues) qu'à gauche.
        let cx = ((w as f32 - 1.0) * NUCLEUS_U) as usize;
        let mut left = 0usize;
        let mut right = 0usize;
        for y in 0..h {
            for x in 0..w {
                if img.pixels[y * w + x].a() <= 12 {
                    continue;
                }
                if x < cx {
                    left += 1;
                } else {
                    right += 1;
                }
            }
        }
        assert!(
            right > left * 2,
            "queues attendues à droite : left={left} right={right}"
        );
    }

    #[test]
    fn brighter_tail_makes_wider_smoke() {
        let faint = billboard_image(
            256,
            64,
            BillboardParams {
                tail: 0.32,
                variant: 0,
                alpha: 1.0,
            },
        );
        let bright = billboard_image(
            256,
            64,
            BillboardParams {
                tail: 0.98,
                variant: 0,
                alpha: 1.0,
            },
        );
        let lit = |img: &egui::ColorImage| img.pixels.iter().filter(|p| p.a() > 18).count();
        let lf = lit(&faint);
        let lb = lit(&bright);
        assert!(
            lb > lf + lf / 4,
            "fumée plus étendue pour queue forte : faint={lf} bright={lb}"
        );
        // NEOWISE-like (~mag 1) doit déjà avoir une queue visible.
        let neo = style_from_magnitude(Some(1.0), 1.0);
        assert!(neo.tail > 0.40, "tail={}", neo.tail);
        assert_eq!(sprite_tier(neo), Some(1));
    }

}
