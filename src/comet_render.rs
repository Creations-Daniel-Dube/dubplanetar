// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-05        *
// ***************************************************
//! Rendu des comètes : marqueur pour les faibles ; billboard texturé (coma + queues) pour les brillantes.
//!
//! Générateur procédural **seedé** (Mulberry32) : morphologie, ratio poussière/ion, intensité
//! de coma C₂/CN et antitail dérivés de la désignation. Palette (vert C₂, chaleur poussière,
//! bleu ion) via taxonomie embarquée ou fallback seedé. L'activité suit aussi la distance
//! héliocentrique `r`. Pas de géométrie 3D — couches 2D dans l'atlas / la fenêtre détail.

use crate::comet_taxonomy::{CompositionClass, designation_looks_periodic, resolve_composition};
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
/// Diamètre du noyau hyper-blanc à l'écran quand la tête est au plafond de zoom.
const NUCLEUS_DIAM_AT_MAX_ZOOM_PX: f32 = 10.0;
/// Fraction de la hauteur atlas occupée par le diamètre du halo (2 × dust_r / H).
const HEAD_TEX_FRAC: f32 = 0.30;

/// Atlas carte : très allongé — tête compacte à gauche, queues longues.
pub const ATLAS_W: usize = 512;
pub const ATLAS_H: usize = 128;
/// Doit rester égal à `ATLAS_W / ATLAS_H` : sinon la coma ronde devient un ovale à l'écran.
const ATLAS_ASPECT: f32 = ATLAS_W as f32 / ATLAS_H as f32;
/// Position U du noyau (plus à gauche → plus de place pour les queues).
const NUCLEUS_U: f32 = 0.14;
pub const N_TIERS: usize = 4;
/// Morphologie × palette (4 classes couleur × 4 morphologies).
pub const N_VARIANTS: usize = 16;

/// Intensité de queue cuite dans chaque palier d'atlas (faible → spectacle).
const TIER_TAIL: [f32; N_TIERS] = [0.28, 0.48, 0.70, 0.95];
/// Coma identique sur tous les paliers d'atlas (évite un saut de taille quand la mag change).
const ATLAS_COMA: f32 = 0.72;

// --- Couleurs de référence (brief procédural) ---------------------------------

const COMA_EMERALD: [f32; 3] = [
    0x2e as f32 / 255.0,
    0xe8 as f32 / 255.0,
    0x9e as f32 / 255.0,
];
const COMA_CYAN: [f32; 3] = [
    0x4f as f32 / 255.0,
    0xd8 as f32 / 255.0,
    0xeb as f32 / 255.0,
];
/// Couche coma « ellipse Affinity » : #7EA59A @ 50 %, flou 0.9 px.
const COMA_DISK: [f32; 3] = [
    0x7e as f32 / 255.0,
    0xa5 as f32 / 255.0,
    0x9a as f32 / 255.0,
];
const COMA_DISK_ALPHA: f32 = 0.50;
const COMA_DISK_BLUR_PX: f32 = 0.9;
const ION_BLUE: [f32; 3] = [
    0x2a as f32 / 255.0,
    0x7f as f32 / 255.0,
    0xff as f32 / 255.0,
];
const ION_CYAN: [f32; 3] = [
    0x66 as f32 / 255.0,
    0xc2 as f32 / 255.0,
    0xff as f32 / 255.0,
];
const DUST_CREAM: [f32; 3] = [1.0, 0xf7 as f32 / 255.0, 0xe6 as f32 / 255.0];
const DUST_AMBER: [f32; 3] = [
    0xf5 as f32 / 255.0,
    0xd0 as f32 / 255.0,
    0x8a as f32 / 255.0,
];
const NUCLEUS_DARK: [f32; 3] = [
    0x1a as f32 / 255.0,
    0x1a as f32 / 255.0,
    0x1d as f32 / 255.0,
];
const NUCLEUS_LIT: [f32; 3] = [
    0x2e as f32 / 255.0,
    0x2c as f32 / 255.0,
    0x2a as f32 / 255.0,
];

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

/// Forme du noyau (silhouette 2D).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NucleusType {
    SingleElongated,
    Bilobed,
    Fragmented,
}

/// Traits morphologiques déterministes (seed → Mulberry32).
#[derive(Clone, Copy, Debug)]
pub struct CometTraits {
    pub nucleus_type: NucleusType,
    /// 0.2…2.5 — >1 poussière dominante, <1 ion/gaz dominant.
    pub dust_to_ion_ratio: f32,
    /// 0…1 — force de l'émission émeraude/cyan (C₂/CN).
    pub coma_gas_intensity: f32,
    /// 0…1 — fraction C₂ (0 = depleted / pas de vert, 1 = coma émeraude forte).
    pub c2_green: f32,
    /// 0…1 — teinte CN / violet-cyan du gaz (indépendant du vert).
    pub cn_violet: f32,
    /// 0…1 — chaleur de la poussière (crème → ambre/roux).
    pub dust_warmth: f32,
    /// 0…1 — profondeur bleue de la queue d'ions (0 = cyan, 1 = bleu CO⁺).
    pub ion_blue: f32,
    /// 0.5…2.0 — échelle d'outgassing intrinsèque.
    pub activity_scale: f32,
    pub antitail: bool,
    pub dust_curve: f32,
    pub dust_fan: f32,
    pub ion_slim: f32,
    pub ion_len_k: f32,
    pub dust_len_k: f32,
    pub dust_bias: f32,
    /// Offset de bruit morphologique (stable pour un seed).
    pub morph_seed: f32,
}

/// Réglages de rendu ajustables (couleurs / opacités / longueurs).
#[derive(Clone, Copy, Debug)]
pub struct CometRenderConfig {
    pub ion_opacity: f32,
    pub dust_opacity: f32,
    pub coma_opacity: f32,
    pub nucleus_opacity: f32,
    #[allow(dead_code)]
    pub antitail_opacity: f32, // réservé (anti-queue désactivée à l'affichage)
    pub max_ion_reach: f32,
    pub max_dust_reach: f32,
}

impl Default for CometRenderConfig {
    fn default() -> Self {
        Self {
            ion_opacity: 1.0,
            dust_opacity: 1.0,
            coma_opacity: 1.0,
            nucleus_opacity: 1.0,
            antitail_opacity: 0.55,
            max_ion_reach: 1.0,
            max_dust_reach: 1.0,
        }
    }
}

impl CometRenderConfig {
    pub fn for_preset(name: &str) -> Self {
        match name {
            "Hale-Bopp" => Self {
                ion_opacity: 1.15,
                dust_opacity: 1.25,
                coma_opacity: 1.2,
                max_ion_reach: 1.12,
                max_dust_reach: 1.18,
                ..Self::default()
            },
            "NEOWISE" => Self {
                dust_opacity: 1.35,
                ion_opacity: 0.85,
                max_dust_reach: 1.1,
                ..Self::default()
            },
            "67P" => Self {
                ion_opacity: 0.7,
                dust_opacity: 0.95,
                coma_opacity: 0.75,
                nucleus_opacity: 1.35,
                max_ion_reach: 0.72,
                max_dust_reach: 0.78,
                ..Self::default()
            },
            "Halley" => Self {
                ion_opacity: 1.05,
                dust_opacity: 1.05,
                coma_opacity: 1.0,
                ..Self::default()
            },
            _ => Self::default(),
        }
    }
}

/// PRNG Mulberry32 — même seed ⇒ même séquence.
#[derive(Clone, Copy, Debug)]
pub struct Mulberry32 {
    state: u32,
}

impl Mulberry32 {
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub fn next_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_add(0x6d2b79f5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        t ^ (t >> 14)
    }

    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    pub fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

/// Hash FNV-1a 32-bit d'une désignation.
pub fn seed_from_designation(designation: &str) -> u32 {
    let mut h = 2166136261_u32;
    for b in designation.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(16777619);
    }
    h
}

pub fn traits_from_seed(seed: u32) -> CometTraits {
    let mut rng = Mulberry32::new(seed ^ 0xC0_A1_7E_77);
    let nucleus_type = match (rng.next_u32() % 100) as u8 {
        0..=54 => NucleusType::SingleElongated,
        55..=84 => NucleusType::Bilobed,
        _ => NucleusType::Fragmented,
    };
    CometTraits {
        nucleus_type,
        dust_to_ion_ratio: rng.range_f32(0.2, 2.5),
        coma_gas_intensity: rng.range_f32(0.0, 1.0),
        // Distribution biaisée vers un peu de C₂, avec une queue depleted réelle.
        c2_green: {
            let u = rng.next_f32();
            if u < 0.18 {
                rng.range_f32(0.0, 0.22)
            } else if u < 0.55 {
                rng.range_f32(0.35, 0.70)
            } else {
                rng.range_f32(0.70, 1.0)
            }
        },
        cn_violet: rng.range_f32(0.15, 0.85),
        dust_warmth: rng.range_f32(0.20, 0.90),
        ion_blue: rng.range_f32(0.25, 0.95),
        activity_scale: rng.range_f32(0.5, 2.0),
        // Pas d'anti-queue procédurale : un spike soleilward est lu comme un artefact.
        antitail: false,
        dust_curve: rng.range_f32(0.08, 0.34),
        dust_fan: rng.range_f32(0.78, 1.18),
        ion_slim: rng.range_f32(0.70, 1.05),
        ion_len_k: rng.range_f32(0.88, 1.18),
        dust_len_k: rng.range_f32(0.82, 1.14),
        dust_bias: rng.range_f32(-0.12, 0.14),
        morph_seed: rng.range_f32(3.0, 97.0),
    }
}

/// Applique une classe taxonomique aux axes couleur / ratios (morphologie conservée).
pub fn apply_composition_class(traits: &mut CometTraits, class: CompositionClass) {
    match class {
        CompositionClass::Typical => {
            traits.c2_green = 0.72;
            traits.cn_violet = 0.38;
            traits.dust_warmth = 0.42;
            traits.ion_blue = 0.62;
            traits.coma_gas_intensity = traits.coma_gas_intensity.max(0.55);
        }
        CompositionClass::CarbonChainDepleted => {
            traits.c2_green = 0.10;
            traits.cn_violet = 0.55;
            traits.dust_warmth = 0.48;
            traits.ion_blue = 0.58;
            traits.coma_gas_intensity = (traits.coma_gas_intensity * 0.45).min(0.40);
        }
        CompositionClass::Dusty => {
            traits.c2_green = 0.32;
            traits.cn_violet = 0.28;
            traits.dust_warmth = 0.82;
            traits.ion_blue = 0.45;
            traits.dust_to_ion_ratio = traits.dust_to_ion_ratio.max(1.55);
            traits.coma_gas_intensity = (traits.coma_gas_intensity * 0.7).clamp(0.25, 0.60);
        }
        CompositionClass::GasRich => {
            traits.c2_green = 0.92;
            traits.cn_violet = 0.42;
            traits.dust_warmth = 0.35;
            traits.ion_blue = 0.78;
            traits.dust_to_ion_ratio = traits.dust_to_ion_ratio.min(1.05);
            traits.coma_gas_intensity = traits.coma_gas_intensity.max(0.78);
        }
    }
}

/// Biais JFC : les périodiques sont plus souvent carbon-chain depleted.
fn apply_periodic_color_bias(traits: &mut CometTraits) {
    traits.c2_green = (traits.c2_green * 0.62).clamp(0.0, 0.58);
    traits.coma_gas_intensity = (traits.coma_gas_intensity * 0.85).clamp(0.0, 0.75);
}

/// Presets nommés (morphologie typique).
pub fn preset_traits(name: &str) -> Option<CometTraits> {
    let base = |seed: u32, edit: fn(&mut CometTraits)| {
        let mut t = traits_from_seed(seed);
        edit(&mut t);
        t
    };
    match name {
        "Hale-Bopp" => Some(base(0xA7EB_0BB1, |t| {
            t.dust_to_ion_ratio = 1.15;
            t.coma_gas_intensity = 0.92;
            t.c2_green = 0.90;
            t.cn_violet = 0.40;
            t.dust_warmth = 0.38;
            t.ion_blue = 0.80;
            t.activity_scale = 1.85;
            t.antitail = false;
            t.dust_curve = 0.14;
            t.dust_fan = 1.05;
            t.ion_slim = 0.82;
            t.ion_len_k = 1.15;
            t.dust_len_k = 1.12;
            t.nucleus_type = NucleusType::SingleElongated;
        })),
        "NEOWISE" => Some(base(0x4E45_5757, |t| {
            t.dust_to_ion_ratio = 2.05;
            t.coma_gas_intensity = 0.55;
            t.c2_green = 0.34;
            t.cn_violet = 0.30;
            t.dust_warmth = 0.85;
            t.ion_blue = 0.48;
            t.activity_scale = 1.55;
            t.antitail = false;
            t.dust_curve = 0.28;
            t.dust_fan = 1.12;
            t.ion_slim = 0.95;
            t.ion_len_k = 0.92;
            t.dust_len_k = 1.10;
            t.nucleus_type = NucleusType::SingleElongated;
        })),
        "67P" => Some(base(0x0067_C067, |t| {
            t.dust_to_ion_ratio = 1.4;
            t.coma_gas_intensity = 0.35;
            t.c2_green = 0.55;
            t.cn_violet = 0.36;
            t.dust_warmth = 0.50;
            t.ion_blue = 0.55;
            t.activity_scale = 0.85;
            t.antitail = false;
            t.dust_curve = 0.18;
            t.dust_fan = 0.88;
            t.ion_slim = 0.90;
            t.ion_len_k = 0.75;
            t.dust_len_k = 0.80;
            t.nucleus_type = NucleusType::Bilobed;
        })),
        "Halley" => Some(base(0xA477_E700, |t| {
            t.dust_to_ion_ratio = 0.95;
            t.coma_gas_intensity = 0.72;
            t.c2_green = 0.74;
            t.cn_violet = 0.40;
            t.dust_warmth = 0.44;
            t.ion_blue = 0.70;
            t.activity_scale = 1.35;
            t.antitail = false;
            t.dust_curve = 0.22;
            t.dust_fan = 1.00;
            t.ion_slim = 0.78;
            t.ion_len_k = 1.08;
            t.dust_len_k = 1.00;
            t.nucleus_type = NucleusType::SingleElongated;
        })),
        _ => None,
    }
}

/// Preset si la désignation / le libellé matche, sinon traits seedés + taxonomie.
pub fn resolve_traits(designation: &str) -> CometTraits {
    let lower = designation.to_ascii_lowercase();
    let mut traits = if lower.contains("hale-bopp")
        || lower.contains("hale bopp")
        || lower.contains("c/1995 o1")
    {
        preset_traits("Hale-Bopp").expect("preset")
    } else if lower.contains("neowise") || lower.contains("c/2020 f3") {
        preset_traits("NEOWISE").expect("preset")
    } else if lower.contains("67p") || lower.contains("churyumov") {
        preset_traits("67P").expect("preset")
    } else if lower.contains("halley") || lower.contains("1p/") || lower.starts_with("1p ") {
        preset_traits("Halley").expect("preset")
    } else {
        let mut t = traits_from_seed(seed_from_designation(designation));
        if let Some(class) = resolve_composition(designation) {
            apply_composition_class(&mut t, class);
        } else if designation_looks_periodic(designation) {
            apply_periodic_color_bias(&mut t);
        }
        return t;
    };
    // Presets morphologiques : ré-applique la classe couleur si connue (cohérence table).
    if let Some(class) = resolve_composition(designation) {
        apply_composition_class(&mut traits, class);
    }
    traits
}

/// Config associée à une désignation (preset ou défaut).
pub fn resolve_config(designation: &str) -> CometRenderConfig {
    let lower = designation.to_ascii_lowercase();
    if lower.contains("hale-bopp") || lower.contains("hale bopp") || lower.contains("c/1995 o1") {
        CometRenderConfig::for_preset("Hale-Bopp")
    } else if lower.contains("neowise") || lower.contains("c/2020 f3") {
        CometRenderConfig::for_preset("NEOWISE")
    } else if lower.contains("67p") || lower.contains("churyumov") {
        CometRenderConfig::for_preset("67P")
    } else if lower.contains("halley") || lower.contains("1p/") || lower.starts_with("1p ") {
        CometRenderConfig::for_preset("Halley")
    } else {
        CometRenderConfig::default()
    }
}

/// Activité visuelle vs distance Soleil–comète (UA).
/// `r > 4` → quasi nulle ; ramp dès `r < 2.5` ; pic près du Soleil.
pub fn activity_from_r(r_au: f64) -> f32 {
    let r = r_au.max(0.05);
    if r >= 4.0 {
        (((5.5 - r) / 1.5).clamp(0.0, 1.0) * 0.06) as f32
    } else if r >= 2.5 {
        let t = ((4.0 - r) / 1.5).clamp(0.0, 1.0);
        (0.06 + 0.34 * t) as f32
    } else {
        let t = (1.0 - r / 2.5).clamp(0.0, 1.0);
        (0.40 + 0.60 * t.powf(0.85)) as f32
    }
}

/// Slot couleur atlas aligné sur `atlas_traits` (`variant % 4`).
fn palette_slot(traits: &CometTraits) -> usize {
    if traits.c2_green >= 0.85 {
        0 // GasRich
    } else if traits.c2_green <= 0.22 {
        1 // CarbonChainDepleted
    } else if traits.dust_warmth >= 0.70 && traits.dust_to_ion_ratio >= 1.35 {
        2 // Dusty
    } else {
        3 // Typical
    }
}

fn traits_variant_index(traits: &CometTraits) -> usize {
    let mut h = 0x811c_9dc5_u32;
    let mix = |h: &mut u32, v: u32| {
        *h ^= v;
        *h = h.wrapping_mul(16777619);
    };
    mix(
        &mut h,
        match traits.nucleus_type {
            NucleusType::SingleElongated => 1,
            NucleusType::Bilobed => 2,
            NucleusType::Fragmented => 3,
        },
    );
    mix(&mut h, (traits.dust_to_ion_ratio * 1000.0) as u32);
    mix(&mut h, (traits.coma_gas_intensity * 1000.0) as u32);
    mix(&mut h, (traits.cn_violet * 1000.0) as u32);
    mix(&mut h, (traits.dust_curve * 1000.0) as u32);
    mix(&mut h, (traits.morph_seed * 100.0) as u32);
    let morph = (h as usize) % 4;
    morph * 4 + palette_slot(traits)
}

fn atlas_cell_seed(variant: usize) -> u32 {
    // Indépendant du palier : même morphologie / coma pour une variante à toute magnitude.
    0xA71A_55ED_u32 ^ (variant as u32).wrapping_mul(1009)
}

/// Traits d'une case d'atlas : morphologie seedée + palette forcée (4 classes × 4 morph).
fn atlas_traits(variant: usize) -> CometTraits {
    let mut traits = traits_from_seed(atlas_cell_seed(variant));
    let color_slot = variant % 4;
    match color_slot {
        0 => apply_composition_class(&mut traits, CompositionClass::GasRich),
        1 => apply_composition_class(&mut traits, CompositionClass::CarbonChainDepleted),
        2 => apply_composition_class(&mut traits, CompositionClass::Dusty),
        _ => apply_composition_class(&mut traits, CompositionClass::Typical),
    }
    traits
}

/// Index de variante d'atlas pour une désignation.
pub fn variant_for(designation: &str) -> usize {
    traits_variant_index(&resolve_traits(designation))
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
                let traits = atlas_traits(variant);
                let image = billboard_image(
                    ATLAS_W,
                    ATLAS_H,
                    BillboardParams {
                        tail: TIER_TAIL[tier],
                        coma: ATLAS_COMA,
                        alpha: 1.0,
                        traits,
                        activity: 1.0, // r réel géré à l'écran via glow / head_diam
                        config: CometRenderConfig::default(),
                    },
                );
                let name = format!("comet-billboard-t{tier}-v{variant}");
                textures[tier][variant] =
                    Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR));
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

/// Palier d'atlas (0..N_TIERS) si la comète a une queue visible.
pub fn sprite_tier_of(style: MagStyle) -> Option<usize> {
    sprite_tier(style)
}

/// Billboard d'atlas pour le rendu GPU (même générateur que l'atlas egui).
pub fn atlas_image(tier: usize, variant: usize) -> egui::ColorImage {
    let traits = atlas_traits(variant.min(N_VARIANTS - 1));
    let tail = TIER_TAIL[tier.min(N_TIERS - 1)];
    billboard_image(
        ATLAS_W,
        ATLAS_H,
        BillboardParams {
            tail,
            coma: ATLAS_COMA,
            alpha: 1.0,
            traits,
            activity: 1.0,
            config: CometRenderConfig::default(),
        },
    )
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
    let scale = size_scale.clamp(SIZE_SCALE_MIN, SIZE_SCALE_MAX) as f32;
    let base_px = MIN_MARKER_PX + (REF_MARKER_PX - MIN_MARKER_PX) * w as f32;
    let size_px = (base_px * scale).max(MIN_MARKER_PX);
    let alpha = glow;
    let tail = if mag >= MAG_NO_TAIL {
        0.0
    } else {
        let tw = ((MAG_NO_TAIL - mag) / (MAG_NO_TAIL - MAG_SPECTACULAR)).clamp(0.0, 1.0);
        (tw.powf(1.15) * w.powf(0.35)) as f32
    };
    let tail = tail.clamp(0.0, 1.0);
    // Coma suit la luminosité (glow), pas le palier de queue — monotone si mag ↑.
    let head_diam = head_diameter_px(size_px, glow);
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

/// Taille du billboard carte : largeur, hauteur, en pixels.
pub fn billboard_size_px(style: MagStyle) -> (f32, f32) {
    let head_diam = head_diameter_px(style.size_px, style.glow);
    let height = head_diam / HEAD_TEX_FRAC;
    let length_k = 0.78 + 0.55 * style.tail;
    let width = height * ATLAS_ASPECT * length_k;
    (width, height)
}

/// Diamètre de tête (coma+halo) à l'écran — suit zoom + glow (monotone avec mag).
fn head_diameter_px(size_px: f32, glow: f32) -> f32 {
    let g = glow.clamp(0.08, 1.0);
    let diam = size_px * (0.46 + 0.24 * g);
    diam.clamp(MIN_MARKER_PX * 0.85, HEAD_DIAM_CAP_PX)
}

fn sprite_tier(style: MagStyle) -> Option<usize> {
    if style.tail < 0.05 {
        None
    } else if style.tail < 0.30 {
        Some(0)
    } else if style.tail < 0.50 {
        Some(1)
    } else if style.tail < 0.75 {
        Some(2)
    } else {
        Some(3)
    }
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
    /// Intensité / longueur des queues (paliers atlas OK).
    pub tail: f32,
    /// Intensité de la coma (continue, indépendante du palier de queue).
    pub coma: f32,
    pub alpha: f32,
    pub traits: CometTraits,
    /// `activity_scale * activity_from_r(r)` — influence surtout les queues.
    pub activity: f32,
    pub config: CometRenderConfig,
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
    let tx = sx;
    let ty = -sy;

    let head_diam = head_diameter_px(style.size_px, style.glow);
    let height = head_diam / HEAD_TEX_FRAC;
    let length_k = 0.78 + 0.55 * style.tail;
    let width = height * ATLAS_ASPECT * length_k;
    let glow = style.glow;
    // Teinte portée par glow (continue) — pas de saut quand le palier de queue change.
    let tint_a = (70.0 + 185.0 * glow).clamp(70.0, 255.0) as u8;
    let tint = egui::Color32::from_rgba_unmultiplied(255, 255, 255, tint_a);
    paint_billboard(painter, tex.id(), nucleus, tx, ty, width, height, tint);
}

fn paint_faint_marker(painter: &egui::Painter, nucleus: egui::Pos2, style: MagStyle) {
    let glow = style.glow;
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
    let px = -ty;
    let py = tx;

    let left = -NUCLEUS_U * width;
    let right = (1.0 - NUCLEUS_U) * width;
    let top = -0.5 * height;
    let bottom = 0.5 * height;

    let corner =
        |lx: f32, ly: f32| egui::pos2(nucleus.x + tx * lx + px * ly, nucleus.y + ty * lx + py * ly);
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
    if norm > 1.0e-4 { sum / norm } else { 0.0 }
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Compose `src` (premultiplié RGBA) **par-dessus** `dst`.
fn premul_over(dst: &mut [f32; 4], src: [f32; 4]) {
    let sa = src[3].clamp(0.0, 1.0);
    let inv = 1.0 - sa;
    dst[0] = src[0] + dst[0] * inv;
    dst[1] = src[1] + dst[1] * inv;
    dst[2] = src[2] + dst[2] * inv;
    dst[3] = sa + dst[3] * inv;
}

fn premul_add(dst: &mut [f32; 4], rgb: [f32; 3], a: f32) {
    let a = a.clamp(0.0, 1.0);
    dst[0] += rgb[0] * a;
    dst[1] += rgb[1] * a;
    dst[2] += rgb[2] * a;
    dst[3] = (dst[3] + a).min(1.0);
}

/// Noyau de Gauss 1D normalisé (rayon = ceil(3σ)).
fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let sigma = sigma.max(0.35);
    let radius = (sigma * 3.0).ceil() as usize;
    let radius = radius.clamp(1, 12);
    let mut k = Vec::with_capacity(radius * 2 + 1);
    let s2 = 2.0 * sigma * sigma;
    let mut sum = 0.0_f32;
    for i in -(radius as i32)..=(radius as i32) {
        let x = i as f32;
        let w = (-x * x / s2).exp();
        k.push(w);
        sum += w;
    }
    for w in &mut k {
        *w /= sum;
    }
    k
}

/// Flou gaussien séparable sur buffer prémultiplié RGBA (`[r,g,b,a, …]`).
fn gaussian_blur_premul(buf: &mut [f32], width: usize, height: usize, sigma: f32) {
    if width < 2 || height < 2 || buf.len() < width * height * 4 {
        return;
    }
    let kernel = gaussian_kernel(sigma);
    let radius = kernel.len() / 2;
    let mut tmp = vec![0.0_f32; buf.len()];

    // Horizontal.
    for y in 0..height {
        for x in 0..width {
            let mut acc = [0.0_f32; 4];
            for (ki, &kw) in kernel.iter().enumerate() {
                let sx = (x as i32 + ki as i32 - radius as i32).clamp(0, width as i32 - 1) as usize;
                let i = (y * width + sx) * 4;
                acc[0] += buf[i] * kw;
                acc[1] += buf[i + 1] * kw;
                acc[2] += buf[i + 2] * kw;
                acc[3] += buf[i + 3] * kw;
            }
            let o = (y * width + x) * 4;
            tmp[o..o + 4].copy_from_slice(&acc);
        }
    }
    // Vertical.
    for y in 0..height {
        for x in 0..width {
            let mut acc = [0.0_f32; 4];
            for (ki, &kw) in kernel.iter().enumerate() {
                let sy =
                    (y as i32 + ki as i32 - radius as i32).clamp(0, height as i32 - 1) as usize;
                let i = (sy * width + x) * 4;
                acc[0] += tmp[i] * kw;
                acc[1] += tmp[i + 1] * kw;
                acc[2] += tmp[i + 2] * kw;
                acc[3] += tmp[i + 3] * kw;
            }
            let o = (y * width + x) * 4;
            buf[o..o + 4].copy_from_slice(&acc);
        }
    }
}

/// Léger adoucissement directionnel le long de +X (anti-Soleil seulement).
///
/// Conserve les filaments : rayon faible, kernel **unilatéral** (échantillonne
/// seulement vers la tête), puis coupe tout pixel côté Soleil (−X du noyau).
fn soften_tail_streaks_x(
    buf: &mut [f32],
    width: usize,
    height: usize,
    radius_px: f32,
    nucleus_x: usize,
) {
    if width < 4 || height < 2 || buf.len() < width * height * 4 {
        return;
    }
    let radius = radius_px.round().clamp(2.0, (width as f32) * 0.08) as usize;
    // Kernel unilatéral : i ∈ [-radius, 0] — ne projette rien derrière la tête.
    let mut kernel = Vec::with_capacity(radius + 1);
    let mut sum = 0.0_f32;
    for i in -(radius as i32)..=0 {
        let t = (-i) as f32 / radius.max(1) as f32;
        let w = (-(t * t) * 3.5).exp();
        kernel.push((i, w));
        sum += w;
    }
    for (_, w) in &mut kernel {
        *w /= sum;
    }

    let mut tmp = vec![0.0_f32; buf.len()];
    for y in 0..height {
        for x in 0..width {
            let mut acc = [0.0_f32; 4];
            for &(di, kw) in &kernel {
                let sx = (x as i32 + di).clamp(0, width as i32 - 1) as usize;
                let i = (y * width + sx) * 4;
                acc[0] += buf[i] * kw;
                acc[1] += buf[i + 1] * kw;
                acc[2] += buf[i + 2] * kw;
                acc[3] += buf[i + 3] * kw;
            }
            let o = (y * width + x) * 4;
            tmp[o..o + 4].copy_from_slice(&acc);
        }
    }
    // Coupe stricte : rien à gauche du noyau (côté Soleil dans l'atlas).
    let cut = nucleus_x;
    for y in 0..height {
        for x in 0..cut {
            let o = (y * width + x) * 4;
            tmp[o..o + 4].fill(0.0);
        }
    }
    // Léger flou across — très faible pour garder les streamers.
    let across_sigma = (height as f32 * 0.018).clamp(0.45, 1.4);
    let k_y = gaussian_kernel(across_sigma);
    let ry = k_y.len() / 2;
    for y in 0..height {
        for x in cut..width {
            let mut acc = [0.0_f32; 4];
            for (ki, &kw) in k_y.iter().enumerate() {
                let sy = (y as i32 + ki as i32 - ry as i32).clamp(0, height as i32 - 1) as usize;
                let i = (sy * width + x) * 4;
                acc[0] += tmp[i] * kw;
                acc[1] += tmp[i + 1] * kw;
                acc[2] += tmp[i + 2] * kw;
                acc[3] += tmp[i + 3] * kw;
            }
            let o = (y * width + x) * 4;
            buf[o..o + 4].copy_from_slice(&acc);
        }
        for x in 0..cut {
            let o = (y * width + x) * 4;
            buf[o..o + 4].fill(0.0);
        }
    }
}

/// Fondu terminal : alpha → 0 et largeur → pointe avant le bord droit de l'atlas.
fn fade_tail_tip_pointed(buf: &mut [f32], width: usize, height: usize, nucleus_x: usize) {
    if width < 8 || height < 2 || nucleus_x >= width {
        return;
    }
    let span = (width - nucleus_x) as f32;
    if span < 4.0 {
        return;
    }
    // Derniers ~28 % de la queue : taper fort pour éviter un bout rectangulaire.
    let tip_start = nucleus_x as f32 + span * 0.72;
    let cy = (height as f32 - 1.0) * 0.5;
    for y in 0..height {
        let across = y as f32 - cy;
        for x in 0..width {
            if (x as f32) < tip_start {
                continue;
            }
            let o = (y * width + x) * 4;
            if buf[o + 3] < 1e-6 {
                continue;
            }
            let u = ((x as f32 - tip_start) / (width as f32 - 1.0 - tip_start).max(1.0))
                .clamp(0.0, 1.0);
            // Alpha : extinction douce ; largeur max autorisée → 0 au bord.
            let alpha_fade = (1.0 - u).powf(1.85);
            let half_max = (height as f32) * 0.22 * (1.0 - u).powf(1.15);
            let width_gate = if half_max < 0.35 {
                0.0
            } else {
                (-(across / half_max).powi(2)).exp()
            };
            let k = (alpha_fade * width_gate).clamp(0.0, 1.0);
            buf[o] *= k;
            buf[o + 1] *= k;
            buf[o + 2] *= k;
            buf[o + 3] *= k;
        }
    }
}

fn write_premul_pixel(image: &mut egui::ColorImage, idx: usize, premul: [f32; 4]) {
    let a = premul[3].clamp(0.0, 1.0);
    if a < 1.0e-4 {
        return;
    }
    let inv = 1.0 / a;
    let tone = |v: f32| (v * inv).clamp(0.0, 1.0);
    let peak = tone(premul[0]).max(tone(premul[1])).max(tone(premul[2]));
    let scale = if peak > 1.0 {
        (1.0 + 0.18 * (peak - 1.0)).recip()
    } else {
        1.0
    };
    image.pixels[idx] = egui::Color32::from_rgba_unmultiplied(
        (tone(premul[0]) * scale * 255.0).round() as u8,
        (tone(premul[1]) * scale * 255.0).round() as u8,
        (tone(premul[2]) * scale * 255.0).round() as u8,
        (a * 255.0).round().clamp(0.0, 255.0) as u8,
    );
}

/// Occupation du noyau sombre (1 = intérieur) selon le type.
fn nucleus_occupancy(nx: f32, ny: f32, scale: f32, traits: &CometTraits) -> f32 {
    let s = scale.max(0.5);
    let seed = traits.morph_seed;
    match traits.nucleus_type {
        NucleusType::SingleElongated => {
            let ang = seed * 0.07;
            let (ca, sa) = (ang.cos(), ang.sin());
            let lx = (nx * ca + ny * sa) / (s * 1.55);
            let ly = (-nx * sa + ny * ca) / (s * 0.85);
            let n = fbm2(lx * 2.4 + seed, ly * 2.4 + seed * 0.3, 3);
            let r = (lx * lx + ly * ly).sqrt() - 0.12 * (n - 0.5);
            (1.0 - r).clamp(0.0, 1.0).powf(1.4)
        }
        NucleusType::Bilobed => {
            let sep = s * 0.95;
            let r0 = s * 0.72;
            let r1 = s * 0.68;
            let d0 = ((nx + sep * 0.55).powi(2) + (ny * 1.05).powi(2)).sqrt() / r0;
            let d1 = ((nx - sep * 0.55).powi(2) + ((ny + s * 0.08) * 1.05).powi(2)).sqrt() / r1;
            let lobe = (1.0 - d0.min(d1)).clamp(0.0, 1.0);
            let neck = {
                let u = (nx / (sep * 0.35)).abs();
                let v = (ny / (s * 0.45)).abs();
                ((1.0 - u).max(0.0) * (1.0 - v).max(0.0)).powf(1.2) * 0.55
            };
            (lobe + neck).clamp(0.0, 1.0)
        }
        NucleusType::Fragmented => {
            let mut best = 0.0_f32;
            for i in 0..4 {
                let fi = i as f32;
                let ox = (value_noise(seed + fi * 3.1, 1.7) - 0.5) * s * 2.2;
                let oy = (value_noise(2.3, seed * 0.2 + fi * 5.0) - 0.5) * s * 1.6;
                let rr = s * (0.28 + 0.18 * value_noise(fi + seed * 0.1, 8.0));
                let d = ((nx - ox).powi(2) + (ny - oy).powi(2)).sqrt() / rr.max(0.2);
                best = best.max((1.0 - d).clamp(0.0, 1.0));
            }
            best.powf(1.15)
        }
    }
}

/// Texture détail / atlas : queues vers **+X**, noyau à `NUCLEUS_U`.
///
/// Tête : chaque couche (poussière, cœur, halo C₂/CN) est floutée **séparément**,
/// puis composée poussière → cœur → halo (par-dessus).
pub fn billboard_image(width: usize, height: usize, params: BillboardParams) -> egui::ColorImage {
    let width = width.clamp(64, 768);
    let height = height.clamp(32, 384);
    let w = width as f32;
    let h = height as f32;
    let mut image = egui::ColorImage::filled([width, height], egui::Color32::TRANSPARENT);
    // Noyau ; queues (flou mouvement) ; 3 couches de tête floutées séparément.
    let mut base = vec![0.0_f32; width * height * 4];
    let mut layer_tail = vec![0.0_f32; width * height * 4];
    let mut layer_dust = vec![0.0_f32; width * height * 4];
    let mut layer_core = vec![0.0_f32; width * height * 4];
    let mut layer_gas = vec![0.0_f32; width * height * 4];
    let mut layer_coma_disk = vec![0.0_f32; width * height * 4];

    let tail = params.tail.clamp(0.0, 1.0);
    let coma = params.coma.clamp(0.05, 1.0);
    let alpha = params.alpha.clamp(0.05, 1.0);
    let traits = params.traits;
    let cfg = params.config;
    let seed = traits.morph_seed;
    let activity = params.activity.clamp(0.0, 2.5);
    // `act` : queues seulement. `coma_k` : tête / coma (indépendant du palier atlas).
    let act = (0.18 + 0.55 * tail + 0.45 * activity.min(1.4)).clamp(0.12, 1.55);
    let coma_k = (0.35 + 0.65 * coma).clamp(0.35, 1.0);
    let dust_w = (traits.dust_to_ion_ratio / 1.15).clamp(0.22, 2.4);
    let ion_w = (1.15 / traits.dust_to_ion_ratio).clamp(0.22, 2.4);
    let gas_i = traits.coma_gas_intensity.clamp(0.0, 1.0);
    let c2 = traits.c2_green.clamp(0.0, 1.0);
    let cn_v = traits.cn_violet.clamp(0.0, 1.0);
    let dust_warm = traits.dust_warmth.clamp(0.0, 1.0);
    let ion_b = traits.ion_blue.clamp(0.0, 1.0);
    // Palette dérivée : ions (cyan ↔ bleu CO⁺), poussière (crème ↔ ambre/roux).
    let ion_lo = lerp3(ION_CYAN, ION_BLUE, ion_b);
    let ion_hi = lerp3([0.55, 0.85, 1.0], [0.18, 0.45, 0.95], ion_b);
    let dust_lo = lerp3(DUST_CREAM, [1.0, 0.92, 0.78], dust_warm * 0.45);
    let dust_hi = lerp3(DUST_AMBER, [0.95, 0.55, 0.32], dust_warm);
    let coma_disk_col = lerp3(
        lerp3(
            [
                0x9a as f32 / 255.0,
                0x90 as f32 / 255.0,
                0x82 as f32 / 255.0,
            ],
            dust_lo,
            0.55,
        ),
        COMA_DISK,
        c2,
    );
    let gas_cyan = lerp3(
        COMA_CYAN,
        [
            0x6a as f32 / 255.0,
            0x5c as f32 / 255.0,
            0xe8 as f32 / 255.0,
        ],
        cn_v,
    );
    let gas_emerald = lerp3(gas_cyan, COMA_EMERALD, 0.55 + 0.45 * c2);

    let dust_curve = traits.dust_curve;
    let dust_fan = traits.dust_fan;
    let ion_slim = traits.ion_slim;
    let ion_len_k = traits.ion_len_k * cfg.max_ion_reach;
    let dust_len_k = traits.dust_len_k * cfg.max_dust_reach;
    let dust_bias = traits.dust_bias;

    let cx = (w - 1.0) * NUCLEUS_U;
    let cy = (h - 1.0) * 0.5;
    let smoke_w = 0.38 + 0.40 * tail * act.sqrt();
    let smoke_d = 0.22 + 0.95 * tail * (0.45 + 0.55 * activity.min(1.2));

    // Rayons tête : pilotés par `coma` (fixe dans l'atlas) — pas par le palier de queue.
    let core_r = h * (0.008 + 0.006 * coma_k);
    let gas_r = h * (0.110 + 0.055 * coma_k * (0.45 + 0.55 * gas_i));
    let dust_r = h * (0.085 + 0.030 * coma_k);
    let coma_disk_r = h * (0.058 + 0.022 * coma_k);
    let nuc_scale = h * (0.028 + 0.012 * coma_k);

    let reach = (1.0 - NUCLEUS_U) * w;
    let tail_gate = if activity < 0.12 && tail < 0.55 {
        (activity / 0.12).clamp(0.0, 1.0) * (0.35 + 0.65 * tail)
    } else {
        1.0
    };
    // Ne jamais coller au bord droit de l'atlas → évite un bout « rectangulaire ».
    let reach_cap = reach * 0.90;
    let ion_len = if tail < 0.04 || tail_gate < 0.08 {
        0.0
    } else {
        (reach * (0.52 + 0.36 * tail) * ion_len_k * act.sqrt() * tail_gate).min(reach_cap)
    };
    let dust_len = if tail < 0.04 || tail_gate < 0.08 {
        0.0
    } else {
        (reach * (0.50 + 0.38 * tail) * dust_len_k * act.sqrt() * tail_gate).min(reach_cap)
    };
    // Anti-queue désactivée : un spike vers le Soleil est indésirable (atlas / jours).
    let anti_len = 0.0_f32;
    let _ = traits.antitail;

    for y in 0..height {
        for x in 0..width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let along = dx;
            let across = dy;
            let idx = (y * width + x) * 4;

            let bow = if along < 0.0 { 1.18 } else { 0.88 };
            let rn = ((dx * bow).powi(2) + dy * dy).sqrt();

            // --- Noyau / antitail dans `base` ; ion+poussière dans `layer_tail` ---
            let nuc = nucleus_occupancy(dx, dy, nuc_scale, &traits);
            let mut base_px = [0.0_f32; 4];
            let mut tail_px = [0.0_f32; 4];

            if nuc > 0.05 {
                let shade = 0.55 + 0.45 * fbm2(dx * 0.35 + seed, dy * 0.35, 2);
                let ncol = lerp3(NUCLEUS_DARK, NUCLEUS_LIT, shade);
                let mut px = [0.0_f32; 4];
                premul_add(
                    &mut px,
                    ncol,
                    (nuc * 0.55 * alpha * cfg.nucleus_opacity).clamp(0.0, 0.55),
                );
                premul_over(&mut base_px, px);
            }

            // Queues anti-Soleil seulement (along ≥ 0) — zéro matière côté Soleil.
            // Largeur : s'évase puis **s'affine en pointe** (tip → 0), jamais un bout plat.
            if ion_len > 1.0 && along >= 0.0 && along < ion_len {
                let t = (along / ion_len).clamp(0.0, 1.0);
                let tip = (1.0 - t).clamp(0.0, 1.0);
                let taper = tip.powf(0.55);
                let half = h
                    * (0.032 + 0.070 * (4.0 * t * tip).sqrt())
                    * taper
                    * ion_slim
                    * (0.50 + 0.55 * act)
                    * smoke_w.sqrt();
                let n1 = value_noise(along * 0.075 + seed, across * 0.11);
                let n2 = value_noise(along * 0.20 + 40.0, across * 0.32 + seed * 0.3);
                let kink = (value_noise(along * 0.04 + seed * 0.5, 9.0) - 0.5) * half * 0.65;
                let wobble = (n1 - 0.5) * half * 0.65 + kink;
                let ac = across - wobble;
                let profile = (-(ac / half.max(0.35)).powi(2)).exp();
                let filament = 0.40 + 0.60 * (0.5 + 0.5 * (n2 * 6.283).sin()).powf(2.2);
                let fade = tip.powf(1.05) * smoke_d * alpha * ion_w * cfg.ion_opacity;
                let ion = profile * fade * filament * (1.15 - 0.25 * t);
                let icol = lerp3(ion_lo, ion_hi, t * 0.65);
                premul_add(&mut tail_px, icol, (ion * 0.95).clamp(0.0, 1.0));
            }

            if dust_len > 1.0 && along >= 0.0 && along < dust_len {
                let t = (along / dust_len).clamp(0.0, 1.0);
                let tip = (1.0 - t).clamp(0.0, 1.0);
                let taper = tip.powf(0.60);
                let curve = dust_curve * t * t * tip;
                let center = curve * h * 0.50 + dust_bias * along * 0.7 * tip;
                let ac = across - center;
                let half = h
                    * (0.050 + 0.14 * (4.0 * t * tip).sqrt() * dust_fan)
                    * taper
                    * smoke_w
                    * (0.72 + 0.32 * act);
                let u = ac / half.max(0.35);
                let envelope = if u.abs() < 1.25 {
                    let ww = (1.0 - (u / 1.25).abs()).max(0.0);
                    ww * ww * (-(u * u * 2.4)).exp()
                } else {
                    0.0
                };
                let smoke_n = fbm2(along * 0.028 + seed * 0.17, across * 0.08 + 3.1, 4);
                let wisps = fbm2(
                    along * 0.085 + seed * 0.41,
                    (across - center) * 0.20 + 19.0,
                    3,
                );
                let stream = {
                    let s = value_noise(along * 0.055 + seed, across * 0.28);
                    0.40 + 0.60 * (0.5 + 0.5 * ((s * 5.2 + along * 0.01) * 6.283).sin()).powf(1.6)
                };
                let density =
                    (0.55 + 0.55 * smoke_n) * (0.50 + 0.50 * wisps) * stream * (0.55 + 0.50 * tip);
                let fade = tip.powf(1.25) * smoke_d * alpha * dust_w * cfg.dust_opacity;
                let smoke = envelope * fade * density;
                let dcol = lerp3(dust_lo, dust_hi, t.powf(0.85) * (0.45 + 0.55 * dust_warm));
                premul_add(&mut tail_px, dcol, (smoke * 0.85).clamp(0.0, 1.0));

                let dust_half = half * (0.70 + 0.12 * dust_fan);
                let ac_d = across - center * 1.10 - 0.015 * along;
                let u_d = ac_d / dust_half.max(0.35);
                let dust_lobe = if u_d.abs() < 1.05 {
                    let ww = (1.0 - (u_d / 1.05).powi(2)).max(0.0);
                    ww * ww
                } else {
                    0.0
                };
                let grain = 0.55 + 0.45 * fbm2(along * 0.09 + seed * 1.3, across * 0.22, 3);
                let dust_fade = tip.powf(1.35) * smoke_d * alpha * 0.75 * dust_w * cfg.dust_opacity;
                let dust = dust_lobe * dust_fade * grain * (0.70 + 0.30 * tip);
                premul_add(&mut tail_px, dust_hi, (dust * 0.70).clamp(0.0, 1.0));

                if dust_w > 0.55 {
                    let ac2 = across + center * 0.28 + 0.03 * along;
                    let u2 = ac2 / (half * 1.05).max(0.35);
                    let lobe2 = if u2.abs() < 1.0 {
                        let ww = (1.0 - u2.abs()).max(0.0);
                        ww * ww * 0.18
                    } else {
                        0.0
                    };
                    let d2 = lobe2 * fade * (0.70 + 0.30 * wisps);
                    let side = lerp3([0.85, 0.75, 0.55], dust_hi, 0.55);
                    premul_add(&mut tail_px, side, (d2 * 0.55).clamp(0.0, 1.0));
                }
            }

            let _ = anti_len;

            base[idx..idx + 4].copy_from_slice(&base_px);
            layer_tail[idx..idx + 4].copy_from_slice(&tail_px);

            // --- 3 couches de tête (séparées ; flou puis composition après la boucle) ---
            if rn < gas_r * 2.6 {
                // 1) Voile poussière.
                let dust_veil = (-(rn / dust_r.max(1.0)).powi(2)).exp();
                let a_dust = (dust_veil
                    * 0.38
                    * alpha
                    * (0.35 + 0.65 * coma_k)
                    * dust_w.min(1.35)
                    * cfg.coma_opacity)
                    .clamp(0.0, 0.55);
                if a_dust > 1e-4 {
                    let near_dust = lerp3(dust_lo, dust_hi, 0.40);
                    layer_dust[idx] = near_dust[0] * a_dust;
                    layer_dust[idx + 1] = near_dust[1] * a_dust;
                    layer_dust[idx + 2] = near_dust[2] * a_dust * 0.88;
                    layer_dust[idx + 3] = a_dust;
                }

                // 2) Glow intérieur de coma (doux) — pas le noyau (celui-ci est peint à l'écran).
                let core = (-(rn / core_r.max(0.35)).powi(2)).exp();
                let a_core = (core * 0.45 * alpha * cfg.coma_opacity).clamp(0.0, 0.55);
                if a_core > 1e-4 {
                    layer_core[idx] = 1.0 * a_core;
                    layer_core[idx + 1] = 0.98 * a_core;
                    layer_core[idx + 2] = 0.92 * a_core;
                    layer_core[idx + 3] = a_core;
                }

                // 3) Halo C₂/CN — alpha × c2_green (0 ⇒ pas de vert).
                let t = (rn / gas_r.max(1.0)).clamp(0.0, 3.0);
                let gas_fall =
                    (-(t * t * 1.15)).exp() * (1.0 - (t / 2.4).clamp(0.0, 1.0)).powf(1.35);
                let a_gas =
                    (gas_fall * (0.42 + 0.70 * gas_i) * c2 * alpha * coma_k * cfg.coma_opacity)
                        .clamp(0.0, 0.72);
                if a_gas > 1e-4 {
                    let gas_col = lerp3(gas_cyan, gas_emerald, 0.35 + 0.65 * c2);
                    layer_gas[idx] = gas_col[0] * a_gas;
                    layer_gas[idx + 1] = gas_col[1] * a_gas;
                    layer_gas[idx + 2] = gas_col[2] * a_gas;
                    layer_gas[idx + 3] = a_gas;
                }
            }

            // Couche ellipse coma — teinte poussière si peu de C₂, sage/vert sinon.
            let rd = (dx * dx + dy * dy).sqrt();
            if rd <= coma_disk_r {
                let a = COMA_DISK_ALPHA * alpha * cfg.coma_opacity * (0.55 + 0.45 * c2.max(0.25));
                layer_coma_disk[idx] = coma_disk_col[0] * a;
                layer_coma_disk[idx + 1] = coma_disk_col[1] * a;
                layer_coma_disk[idx + 2] = coma_disk_col[2] * a;
                layer_coma_disk[idx + 3] = a;
            }
        }
    }

    // Adoucissement léger anti-Soleil seulement — garde les filaments / streamers.
    let nucleus_x = ((w - 1.0) * NUCLEUS_U).round() as usize;
    let soften_r = (w * (0.022 + 0.028 * tail)).clamp(4.0, w * 0.07);
    soften_tail_streaks_x(&mut layer_tail, width, height, soften_r, nucleus_x);
    // Filet de sécurité : fondu + rétrécissement au bout (tous paliers de luminosité).
    fade_tail_tip_pointed(&mut layer_tail, width, height, nucleus_x);

    // Flou gaussien **par couche** de tête, puis composition.
    let blur_dust = (h * 0.055).clamp(1.4, 6.0);
    let blur_core = (h * 0.028).clamp(0.9, 3.2);
    let blur_gas = (h * 0.070).clamp(1.8, 7.5);
    gaussian_blur_premul(&mut layer_dust, width, height, blur_dust);
    gaussian_blur_premul(&mut layer_core, width, height, blur_core);
    gaussian_blur_premul(&mut layer_gas, width, height, blur_gas);
    // Ellipse Affinity : σ = 0.9 px.
    gaussian_blur_premul(&mut layer_coma_disk, width, height, COMA_DISK_BLUR_PX);

    for i in 0..width * height {
        let o = i * 4;
        let mut dst = [base[o], base[o + 1], base[o + 2], base[o + 3]];
        let tail_px = [
            layer_tail[o],
            layer_tail[o + 1],
            layer_tail[o + 2],
            layer_tail[o + 3],
        ];
        let dust = [
            layer_dust[o],
            layer_dust[o + 1],
            layer_dust[o + 2],
            layer_dust[o + 3],
        ];
        let core = [
            layer_core[o],
            layer_core[o + 1],
            layer_core[o + 2],
            layer_core[o + 3],
        ];
        let gas = [
            layer_gas[o],
            layer_gas[o + 1],
            layer_gas[o + 2],
            layer_gas[o + 3],
        ];
        let coma_disk = [
            layer_coma_disk[o],
            layer_coma_disk[o + 1],
            layer_coma_disk[o + 2],
            layer_coma_disk[o + 3],
        ];
        // Queue sous la tête ; ellipse coma juste sous le noyau blanc.
        if tail_px[3] > 1e-5 {
            premul_over(&mut dst, tail_px);
        }
        if dust[3] > 1e-5 {
            premul_over(&mut dst, dust);
        }
        if core[3] > 1e-5 {
            premul_over(&mut dst, core);
        }
        if gas[3] > 1e-5 {
            premul_over(&mut dst, gas);
        }
        if coma_disk[3] > 1e-5 {
            premul_over(&mut dst, coma_disk);
        }
        write_premul_pixel(&mut image, i, dst);
    }

    // Noyau hyper-blanc **net** (non flouté), **par-dessus** l'ellipse coma.
    // Calé pour ≈ 10 px de diamètre à l'écran quand head_diam = HEAD_DIAM_CAP_PX.
    let nuc_diam_tex = (NUCLEUS_DIAM_AT_MAX_ZOOM_PX / HEAD_DIAM_CAP_PX) * HEAD_TEX_FRAC * h;
    let nuc_r = (nuc_diam_tex * 0.5).max(0.75);
    let ncx = cx.round() as i32;
    let ncy = cy.round() as i32;
    let r_i = nuc_r.ceil() as i32 + 1;
    for dy in -r_i..=r_i {
        for dx in -r_i..=r_i {
            let px = ncx + dx;
            let py = ncy + dy;
            if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                continue;
            }
            let d = ((dx as f32).powi(2) + (dy as f32).powi(2)).sqrt();
            if d > nuc_r {
                continue;
            }
            // Disque plein opaque — pas de soft edge (le flou de coma reste autour).
            let i = py as usize * width + px as usize;
            image.pixels[i] = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 255);
        }
    }
    image
}

/// Texture pour la fenêtre détail (traits seedés + activité selon `r`).
pub fn sprite_image(
    side: usize,
    designation: &str,
    mag: Option<f64>,
    r_au: f64,
) -> egui::ColorImage {
    let style = style_from_magnitude(mag, 1.0);
    let traits = resolve_traits(designation);
    let config = resolve_config(designation);
    let activity = (traits.activity_scale * activity_from_r(r_au)).clamp(0.05, 2.5);
    let width = side.clamp(96, 512);
    let height = ((width as f32) / ATLAS_ASPECT).round() as usize;
    billboard_image(
        width,
        height.max(48),
        BillboardParams {
            tail: style.tail.max(0.18),
            coma: style.glow,
            alpha: style.alpha,
            traits,
            activity,
            config,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params_with(traits: CometTraits, tail: f32, activity: f32) -> BillboardParams {
        BillboardParams {
            tail,
            coma: 0.72,
            alpha: 1.0,
            traits,
            activity,
            config: CometRenderConfig::default(),
        }
    }

    #[test]
    fn coma_size_and_glow_shrink_as_magnitude_fades() {
        let scale = 4.0;
        let mut prev_glow = f32::MAX;
        let mut prev_head = f32::MAX;
        // Autour de mag ~3 (zone du bug signalé) et au-delà.
        for mag in [-2.0, 0.0, 1.0, 2.0, 3.0, 4.0, 6.0, 9.0] {
            let s = style_from_magnitude(Some(mag), scale);
            let head = head_diameter_px(s.size_px, s.glow);
            assert!(
                s.glow <= prev_glow + 1e-4,
                "glow doit décroître si mag ↑ : mag={mag} glow={} prev={prev_glow}",
                s.glow
            );
            assert!(
                head <= prev_head + 1e-3,
                "coma (head_diam) doit décroître si mag ↑ : mag={mag} head={head} prev={prev_head}"
            );
            prev_glow = s.glow;
            prev_head = head;
        }
    }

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
    fn same_seed_yields_identical_traits() {
        let a = traits_from_seed(42);
        let b = traits_from_seed(42);
        assert_eq!(a.nucleus_type, b.nucleus_type);
        assert!((a.dust_to_ion_ratio - b.dust_to_ion_ratio).abs() < 1e-6);
        assert!((a.coma_gas_intensity - b.coma_gas_intensity).abs() < 1e-6);
        assert!((a.c2_green - b.c2_green).abs() < 1e-6);
        assert!((a.dust_warmth - b.dust_warmth).abs() < 1e-6);
        assert_eq!(a.antitail, b.antitail);
    }

    #[test]
    fn different_seeds_diverge() {
        let a = traits_from_seed(1);
        let b = traits_from_seed(2);
        let same = (a.dust_to_ion_ratio - b.dust_to_ion_ratio).abs() < 1e-4
            && (a.coma_gas_intensity - b.coma_gas_intensity).abs() < 1e-4
            && (a.c2_green - b.c2_green).abs() < 1e-4
            && a.nucleus_type == b.nucleus_type
            && a.antitail == b.antitail;
        assert!(!same, "seeds distincts doivent diverger");
    }

    #[test]
    fn taxonomy_colors_green_vs_depleted() {
        let ztf = resolve_traits("C/2022 E3 (ZTF)");
        let gz = resolve_traits("21P/Giacobini-Zinner");
        assert!(ztf.c2_green > 0.85, "ZTF gas-rich c2={}", ztf.c2_green);
        assert!(gz.c2_green < 0.25, "21P depleted c2={}", gz.c2_green);
        let neo = resolve_traits("C/2020 F3 (NEOWISE)");
        assert!(
            neo.dust_warmth > 0.70,
            "NEOWISE dusty warmth={}",
            neo.dust_warmth
        );
        assert_eq!(palette_slot(&ztf) % 4, 0);
        assert_eq!(palette_slot(&gz) % 4, 1);
    }

    #[test]
    fn activity_from_r_suppresses_far_comets() {
        assert!(activity_from_r(5.0) < 0.12);
        assert!(activity_from_r(1.0) > 0.7);
        assert!(activity_from_r(1.0) > activity_from_r(3.0));
        assert!(activity_from_r(3.0) > activity_from_r(4.5));
    }

    #[test]
    fn named_presets_exist() {
        for name in ["Hale-Bopp", "NEOWISE", "67P", "Halley"] {
            assert!(preset_traits(name).is_some(), "{name}");
        }
        assert_eq!(
            resolve_traits("C/2020 F3 (NEOWISE)").dust_to_ion_ratio,
            preset_traits("NEOWISE").unwrap().dust_to_ion_ratio
        );
        assert_eq!(
            resolve_traits("67P/Churyumov-Gerasimenko").nucleus_type,
            NucleusType::Bilobed
        );
    }

    #[test]
    fn billboard_has_visible_pixels() {
        let traits = traits_from_seed(7);
        let img = billboard_image(128, 56, params_with(traits, 0.9, 1.2));
        let lit = img.pixels.iter().filter(|p| p.a() > 10).count();
        assert!(lit > 80, "lit={lit}");
        assert_eq!(sprite_tier(style_from_magnitude(Some(-4.0), 1.0)), Some(3));
        assert_eq!(sprite_tier(style_from_magnitude(Some(15.0), 1.0)), None);
        assert_ne!(variant_for("C/2024 M1"), variant_for("0012P"));
    }

    #[test]
    fn billboard_is_elongated_not_blob() {
        let traits = traits_from_seed(11);
        let img = billboard_image(192, 72, params_with(traits, 0.95, 1.3));
        let w = img.width();
        let h = img.height();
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
        let traits = traits_from_seed(0);
        let faint = billboard_image(256, 64, params_with(traits, 0.28, 1.0));
        let bright = billboard_image(256, 64, params_with(traits, 0.95, 1.0));
        let lit = |img: &egui::ColorImage| img.pixels.iter().filter(|p| p.a() > 18).count();
        let lf = lit(&faint);
        let lb = lit(&bright);
        assert!(
            lb > lf + lf / 4,
            "fumée plus étendue pour queue forte : faint={lf} bright={lb}"
        );
        let neo = style_from_magnitude(Some(1.0), 1.0);
        assert!(neo.tail > 0.40, "tail={}", neo.tail);
        assert_eq!(sprite_tier(neo), Some(2));
    }

    #[test]
    fn ion_dominated_shows_more_blue_than_dust_dominated() {
        let mut ion = traits_from_seed(99);
        ion.dust_to_ion_ratio = 0.25;
        ion.antitail = false;
        let mut dust = traits_from_seed(99);
        dust.dust_to_ion_ratio = 2.4;
        dust.antitail = false;

        let ion_img = billboard_image(256, 64, params_with(ion, 0.9, 1.2));
        let dust_img = billboard_image(256, 64, params_with(dust, 0.9, 1.2));

        let score = |img: &egui::ColorImage| {
            let mut blue = 0.0_f64;
            let mut warm = 0.0_f64;
            for p in &img.pixels {
                if p.a() < 20 {
                    continue;
                }
                let r = f64::from(p.r());
                let g = f64::from(p.g());
                let b = f64::from(p.b());
                blue += (b - r).max(0.0);
                warm += (r - b).max(0.0) + (r - g).max(0.0) * 0.5;
            }
            (blue, warm)
        };
        let (ib, _) = score(&ion_img);
        let (_, dw) = score(&dust_img);
        let (db, _) = score(&dust_img);
        let (_, iw) = score(&ion_img);
        assert!(ib > db * 1.05, "ion blue={ib} dust blue={db}");
        assert!(dw > iw * 1.05, "dust warm={dw} ion warm={iw}");
    }

    #[test]
    fn head_outer_ring_favors_cyan_emerald_over_white() {
        let mut traits = traits_from_seed(3);
        traits.coma_gas_intensity = 1.0;
        traits.c2_green = 1.0;
        traits.cn_violet = 0.35;
        traits.dust_to_ion_ratio = 0.8;
        traits.antitail = false;
        let img = billboard_image(192, 72, params_with(traits, 0.9, 1.3));
        let w = img.width();
        let h = img.height();
        let cx = ((w as f32 - 1.0) * NUCLEUS_U) as isize;
        let cy = (h as isize) / 2;
        let mut cyanish = 0i64;
        let mut whitish = 0i64;
        for y in 0..h {
            for x in 0..w {
                let p = img.pixels[y * w + x];
                if p.a() < 30 {
                    continue;
                }
                let dx = x as isize - cx;
                let dy = y as isize - cy;
                let r2 = dx * dx + dy * dy;
                // Anneau externe de la tête (pas le cœur, pas la queue lointaine).
                if !(90..520).contains(&r2) {
                    continue;
                }
                let r = p.r() as i32;
                let g = p.g() as i32;
                let b = p.b() as i32;
                if g + b > r * 2 + 20 {
                    cyanish += 1;
                }
                if r > 200 && g > 200 && b > 180 && (r - b).abs() < 40 {
                    whitish += 1;
                }
            }
        }
        assert!(
            cyanish > whitish,
            "halo C₂/CN doit dominer l'anneau : cyan={cyanish} white={whitish}"
        );
    }

    #[test]
    fn tail_tip_is_pointed_not_rectangular() {
        for (tail, activity) in [(0.28, 0.8), (0.70, 1.1), (0.95, 1.4)] {
            let img = billboard_image(256, 64, params_with(traits_from_seed(3), tail, activity));
            let w = img.width();
            let h = img.height();
            let cx = ((w as f32 - 1.0) * NUCLEUS_U) as usize;
            let lit_col = |x: usize| (0..h).filter(|&y| img.pixels[y * w + x].a() > 20).count();
            // Colonne la plus remplie à droite du noyau (= corps de queue).
            let (mid_x, lm) = (cx + 2..w)
                .map(|x| (x, lit_col(x)))
                .max_by_key(|&(_, n)| n)
                .unwrap_or((cx, 0));
            let tip_zone = ((mid_x + w) / 2).max(w.saturating_sub(10))..w;
            let lt = tip_zone.clone().map(lit_col).max().unwrap_or(0);
            assert!(lm > 0, "queue vide (tail={tail})");
            assert!(
                lt * 2 < lm || lt <= 3,
                "bout trop large/rectangulaire : mid={lm}@{mid_x} tip={lt} tail={tail}"
            );
            assert!(
                lit_col(w - 1) <= 1,
                "queue collée au bord droit : lit={}",
                lit_col(w - 1)
            );
        }
    }

    #[test]
    fn no_sunward_tail_spike() {
        let mut traits = traits_from_seed(5);
        traits.antitail = true; // même forcé : ne doit plus peindre d'anti-queue
        let img = billboard_image(192, 64, params_with(traits, 0.85, 1.1));
        let w = img.width();
        let h = img.height();
        let cx = ((w as f32 - 1.0) * NUCLEUS_U) as usize;
        let cy = h / 2;
        // Spike = pixels loin à gauche du noyau, dans une bande Y étroite (pas le halo rond).
        let mut spike = 0usize;
        for y in cy.saturating_sub(2)..=(cy + 2).min(h - 1) {
            for x in 0..cx.saturating_sub(10) {
                if img.pixels[y * w + x].a() > 30 {
                    spike += 1;
                }
            }
        }
        assert!(
            spike < 8,
            "pas de spike anti-Soleil allongé attendu : lit={spike}"
        );
    }

    #[test]
    fn depleted_coma_is_not_emerald() {
        let mut green = traits_from_seed(3);
        green.c2_green = 1.0;
        green.coma_gas_intensity = 1.0;
        green.dust_to_ion_ratio = 0.9;
        let mut depleted = green;
        depleted.c2_green = 0.0;
        depleted.coma_gas_intensity = 0.3;

        let score_green = |img: &egui::ColorImage| {
            let w = img.width();
            let h = img.height();
            let cx = ((w as f32 - 1.0) * NUCLEUS_U) as isize;
            let cy = (h as isize) / 2;
            let mut g = 0.0_f64;
            for y in 0..h {
                for x in 0..w {
                    let p = img.pixels[y * w + x];
                    if p.a() < 25 {
                        continue;
                    }
                    let dx = x as isize - cx;
                    let dy = y as isize - cy;
                    let r2 = dx * dx + dy * dy;
                    if !(80..480).contains(&r2) {
                        continue;
                    }
                    let r = f64::from(p.r());
                    let gg = f64::from(p.g());
                    let b = f64::from(p.b());
                    g += (gg - r).max(0.0) + (gg - b).max(0.0) * 0.35;
                }
            }
            g
        };
        let g_img = billboard_image(192, 72, params_with(green, 0.85, 1.2));
        let d_img = billboard_image(192, 72, params_with(depleted, 0.85, 1.2));
        let sg = score_green(&g_img);
        let sd = score_green(&d_img);
        assert!(
            sg > sd * 1.35 + 50.0,
            "coma C₂ doit être nettement plus verte : green={sg} depleted={sd}"
        );
    }

    #[test]
    fn atlas_has_sixteen_color_morph_slots() {
        assert_eq!(N_VARIANTS, 16);
        let gas = atlas_traits(0);
        let dep = atlas_traits(1);
        let dust = atlas_traits(2);
        let typ = atlas_traits(3);
        assert!(gas.c2_green > 0.85);
        assert!(dep.c2_green < 0.25);
        assert!(dust.dust_warmth > 0.70);
        assert!(typ.c2_green > 0.55 && typ.c2_green < 0.85);
        assert_eq!(palette_slot(&gas), 0);
        assert_eq!(traits_variant_index(&gas) % 4, 0);
        assert_eq!(traits_variant_index(&dep) % 4, 1);
    }
}
