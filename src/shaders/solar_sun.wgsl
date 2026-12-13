struct Frame {
    view_proj: mat4x4<f32>,
    viewport: vec2<f32>,
    _pad: vec2<f32>,
}

struct Sun {
    center_radius: vec4<f32>,
    /// x = rayon halo px, y = luminosité, z = 1 étoile … 0 disque.
    halo: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> sun: Sun;

struct VsIn {
    @location(0) pos: vec3<f32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
}

@vertex
fn vs_core(input: VsIn) -> VsOut {
    let n = normalize(input.pos);
    let world = sun.center_radius.xyz + n * sun.center_radius.w;
    var out: VsOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.normal = n;
    return out;
}

@fragment
fn fs_core(input: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(input.normal);
    let facing = clamp(dot(n, normalize(sun.halo.yzw + vec3<f32>(0.0, 0.0, 1.0e-4))), 0.0, 1.0);
    let glow = 0.88 + 0.12 * facing;
    return vec4<f32>(vec3<f32>(1.0, 0.97, 0.88) * glow, 1.0);
}

struct HaloIn {
    @location(0) corner: vec2<f32>,
}

struct HaloOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) corner: vec2<f32>,
}

@vertex
fn vs_halo(input: HaloIn) -> HaloOut {
    var clip = frame.view_proj * vec4<f32>(sun.center_radius.xyz, 1.0);
    let ndc_per_px = vec2<f32>(2.0 / frame.viewport.x, 2.0 / frame.viewport.y);
    let radius = sun.halo.x;
    clip.x += input.corner.x * radius * ndc_per_px.x * clip.w;
    clip.y += input.corner.y * radius * ndc_per_px.y * clip.w;
    var out: HaloOut;
    out.clip = clip;
    out.corner = input.corner;
    return out;
}

fn diffraction_arm(along: f32, across: f32, length: f32, thickness: f32) -> f32 {
    let reach = clamp(1.0 - abs(along) / length, 0.0, 1.0);
    let width = exp(-(across * across) / (thickness * thickness));
    return reach * reach * width;
}

@fragment
fn fs_halo(input: HaloOut) -> @location(0) vec4<f32> {
    let r = length(input.corner);
    if r > 1.0 {
        discard;
    }
    let bright = clamp(sun.halo.y, 0.2, 8.0);
    let star = clamp(sun.halo.z, 0.0, 1.0);

    let glow = r / mix(1.0, 0.42, star);
    let star_core = exp(-glow * glow / 0.010);
    let star_bloom = 0.62 * exp(-glow * glow / 0.16) + 0.22 * exp(-glow / 0.55);
    let arms = diffraction_arm(input.corner.x, input.corner.y, 0.98, 0.028)
        + diffraction_arm(input.corner.y, input.corner.x, 0.98, 0.028);
    let fine = diffraction_arm(input.corner.x, input.corner.y, 0.72, 0.012)
        + diffraction_arm(input.corner.y, input.corner.x, 0.72, 0.012);
    let star_energy = (star_core * 1.9 + star_bloom + arms * 0.95 + fine * 0.45) * (0.85 + 0.12 * bright);
    let star_lum = star_energy / (1.0 + 0.28 * star_energy);
    let star_rgb = mix(vec3<f32>(1.0, 0.99, 0.94), vec3<f32>(0.82, 0.90, 1.0), clamp(arms, 0.0, 1.0) * 0.35);
    let star_alpha = clamp(star_lum * (1.0 - smoothstep(0.86, 1.0, r)), 0.0, 1.0);

    let disk_core = 1.0 - smoothstep(0.06, 0.26, r);
    let bloom = 0.85 / (1.0 + (r * 3.4) * (r * 3.4))
        + 0.45 / (1.0 + (r * 1.6) * (r * 1.6))
        + 0.22 * exp(-r / (0.42 + 0.04 * bright));
    let disk_energy = (disk_core * 1.15 + bloom) * (0.55 + 0.18 * bright);
    let disk_lum = disk_energy / (1.0 + 0.35 * disk_energy);
    let wing = clamp(bloom / (disk_core + bloom + 1.0e-4), 0.0, 1.0);
    let disk_rgb = mix(vec3<f32>(1.0, 0.98, 0.92), vec3<f32>(1.0, 0.90, 0.72), wing * wing);
    let disk_alpha = clamp(disk_lum * (1.0 - smoothstep(0.72, 1.0, r)), 0.0, 1.0);

    let lum = mix(disk_lum, star_lum, star);
    let alpha = mix(disk_alpha, star_alpha, star);
    if lum < 0.012 && alpha < 0.012 {
        discard;
    }
    let rgb = mix(disk_rgb, star_rgb, star);
    return vec4<f32>(rgb * lum, alpha);
}
