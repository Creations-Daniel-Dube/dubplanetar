struct Frame {
    look: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    /// x = focale px, y = largeur, z = hauteur, w = limite de magnitude.
    lens: vec4<f32>,
    /// x = temps sidéral local (rad), y = latitude (rad), z = hauteur du Soleil, w = facteur halo.
    site: vec4<f32>,
    /// x = facteur cœur, y = facteur de saturation, z = gain des croix, w = inutilisé.
    optics: vec4<f32>,
    sprite_size: array<vec4<f32>, 12>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var star_atlas: texture_2d_array<f32>;
@group(0) @binding(2) var star_samp: sampler;

struct VsIn {
    @location(0) corner: vec2<f32>,
    @location(1) ra: f32,
    @location(2) dec: f32,
    @location(3) mag: f32,
    @location(4) bv: f32,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) mag: f32,
    @location(3) fade: f32,
    @location(4) local: vec2<f32>,
    @location(5) half_side: f32,
    @location(6) spikes: f32,
}

fn horizontal(ra: f32, dec: f32) -> vec2<f32> {
    let lst = frame.site.x;
    let lat = frame.site.y;
    let ha = lst - ra;
    let sin_alt = sin(lat) * sin(dec) + cos(lat) * cos(dec) * cos(ha);
    let alt = asin(clamp(sin_alt, -1.0, 1.0));
    let cos_alt = max(cos(alt), 1.0e-12);
    let sin_az = -cos(dec) * sin(ha) / cos_alt;
    let cos_az = (sin(dec) - sin_alt * sin(lat)) / (cos_alt * max(cos(lat), 1.0e-12));
    return vec2<f32>(atan2(sin_az, cos_az), alt);
}

fn altaz_dir(az: f32, alt: f32) -> vec3<f32> {
    return vec3<f32>(cos(alt) * sin(az), cos(alt) * cos(az), sin(alt));
}

fn sky_limit(sun_alt: f32, night_limit: f32) -> f32 {
    let t = clamp((sun_alt + 18.0) / 26.0, 0.0, 1.0);
    let fade = t * t * (3.0 - 2.0 * t);
    return night_limit + (-3.6 - night_limit) * fade;
}

fn object_opacity(mag: f32, sun_alt: f32, night_limit: f32) -> f32 {
    let over = mag - sky_limit(sun_alt, night_limit);
    if over >= 0.0 {
        return 0.0;
    }
    if over <= -0.30 {
        return 1.0;
    }
    return clamp(-over / 0.30, 0.0, 1.0);
}

fn geometric_star_size(mag: f32, anchor: f32, faint_ratio: f32, bright_ratio: f32) -> f32 {
    if mag >= 5.0 {
        return anchor * pow(faint_ratio, 5.0 - mag);
    }
    return anchor * pow(bright_ratio, 5.0 - mag);
}

fn sprite_side(mag: f32) -> f32 {
    let m = select(max(mag, -5.0), 12.0, mag >= 12.0);
    return geometric_star_size(m, 11.0, 1.16, 1.18);
}

fn sprite_pair(mag: f32) -> vec3<f32> {
    if mag <= -1.0 {
        return vec3<f32>(0.0, 0.0, 0.0);
    }
    if mag >= 10.0 {
        return vec3<f32>(11.0, 11.0, 0.0);
    }
    let x = mag + 1.0;
    let lo = floor(x);
    return vec3<f32>(lo, min(lo + 1.0, 11.0), x - lo);
}

fn color_for_bv(bv: f32) -> vec3<f32> {
    if bv > 90.0 {
        return vec3<f32>(235.0, 235.0, 245.0) / 255.0;
    }
    let knots_t = array<f32, 6>(-0.40, 0.00, 0.30, 0.65, 1.20, 1.70);
    let knots_c = array<vec3<f32>, 6>(
        vec3<f32>(140.0, 180.0, 255.0),
        vec3<f32>(210.0, 225.0, 255.0),
        vec3<f32>(245.0, 248.0, 255.0),
        vec3<f32>(255.0, 244.0, 214.0),
        vec3<f32>(255.0, 190.0, 110.0),
        vec3<f32>(255.0, 130.0, 60.0),
    );
    let t = clamp(bv, knots_t[0], knots_t[5]);
    var i = 0;
    loop {
        if i >= 4 || t <= knots_t[i + 1] {
            break;
        }
        i = i + 1;
    }
    let u = select(0.0, (t - knots_t[i]) / (knots_t[i + 1] - knots_t[i]), abs(knots_t[i + 1] - knots_t[i]) > 1.0e-6);
    return mix(knots_c[i], knots_c[i + 1], clamp(u, 0.0, 1.0)) / 255.0;
}

fn saturate_halo(color: vec3<f32>) -> vec3<f32> {
    let gray = (color.r + color.g + color.b) / 3.0;
    let sat = 1.80 * frame.optics.y;
    return clamp(vec3<f32>(gray) + (color - vec3<f32>(gray)) * sat, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn spike_length(mag: f32) -> f32 {
    if mag >= 7.0 {
        return 0.0;
    }
    let reach = clamp((7.0 - mag) / 8.0, 0.0, 1.35);
    return sprite_side(mag) * (0.28 + 0.22 * reach) * frame.optics.z;
}

fn halo_alpha(mag: f32) -> f32 {
    let fade_mag = select(1.0, clamp(1.0 - 0.62 * clamp((mag - 6.0) / 6.0, 0.0, 1.0), 0.32, 1.0), mag > 6.0);
    let bright = clamp(sqrt(1.0 / 6.0), 0.35, 1.35);
    return clamp(150.0 * 0.737 * fade_mag * bright, 18.0, 255.0);
}

struct PlacedIn {
    @location(0) corner: vec2<f32>,
    @location(1) center: vec2<f32>,
    @location(2) mag: f32,
    @location(3) fade: f32,
    @location(4) tint: vec4<f32>,
    @location(5) spikes: f32,
}

@vertex
fn vs_placed(input: PlacedIn) -> VsOut {
    var out: VsOut;
    out.uv = input.corner * 0.5 + vec2<f32>(0.5);
    out.local = input.corner;
    out.mag = input.mag;
    out.color = vec4<f32>(saturate_halo(input.tint.rgb), 1.0);
    out.fade = input.fade;
    out.spikes = input.spikes;
    let side = sprite_side(input.mag) * frame.site.w;
    let half_side = max(side, 2.0) * 0.5;
    out.half_side = half_side;
    let px = input.center + input.corner * half_side;
    let ndc = vec2<f32>(px.x / frame.lens.y * 2.0 - 1.0, 1.0 - px.y / frame.lens.z * 2.0);
    out.clip = vec4<f32>(ndc, 0.35, 1.0);
    return out;
}

@vertex
fn vs_main(input: VsIn) -> VsOut {
    var out: VsOut;
    out.uv = input.corner * 0.5 + vec2<f32>(0.5);
    out.local = input.corner;
    out.mag = input.mag;
    out.color = vec4<f32>(saturate_halo(color_for_bv(input.bv)), 1.0);
    out.fade = 0.0;
    out.spikes = 1.0;
    out.half_side = 1.0;
    out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);

    if input.mag > frame.lens.w {
        return out;
    }
    let fade = object_opacity(input.mag, frame.site.z, frame.lens.w);
    if fade < 0.12 {
        return out;
    }
    let horiz = horizontal(input.ra, input.dec);
    if degrees(horiz.y) < -0.5667 {
        return out;
    }
    let dir = altaz_dir(horiz.x, horiz.y);
    let depth = dot(dir, frame.look.xyz);
    if depth <= 0.02 {
        return out;
    }
    let px = dot(dir, frame.right.xyz) / depth * frame.lens.x;
    let py = dot(dir, frame.up.xyz) / depth * frame.lens.x;
    let half_w = frame.lens.y * 0.5;
    let half_h = frame.lens.z * 0.5;
    let side = sprite_side(input.mag) * frame.site.w;
    let reach = max(side, 28.0);
    if abs(px) > half_w + reach || abs(py) > half_h + reach {
        return out;
    }
    let ndc = vec2<f32>(px / half_w, py / half_h);
    var clip = vec4<f32>(ndc, 0.4, 1.0);
    let ndc_per_px = vec2<f32>(2.0 / frame.lens.y, 2.0 / frame.lens.z);
    let half_side = max(side, 2.0) * 0.5;
    clip.x += input.corner.x * half_side * ndc_per_px.x;
    clip.y += input.corner.y * half_side * ndc_per_px.y;
    out.clip = clip;
    out.fade = fade;
    out.half_side = half_side;
    return out;
}

fn sample_sprite(layer: i32, uv: vec2<f32>) -> vec4<f32> {
    let size = frame.sprite_size[layer].xy;
    let padded = max(frame.sprite_size[layer].z, 1.0);
    let atlas_uv = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * size / padded;
    return textureSample(star_atlas, star_samp, atlas_uv, layer);
}

fn geometric_core(mag: f32) -> f32 {
    if mag >= 12.0 {
        return 0.5;
    }
    let diam = geometric_star_size(max(mag, -5.0), 2.40, 1.12, 1.22);
    return max(diam, 1.04) * 0.5 * frame.optics.x;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    if input.fade < 0.12 {
        discard;
    }
    let mag = input.mag;
    var premul = vec3<f32>(0.0);
    var alpha = 0.0;
    if mag < 12.0 {
        if input.spikes < 0.5 {
            let halo_r = max(input.half_side, 1.0);
            let halo_dist = length(input.local) * input.half_side;
            if halo_dist <= halo_r {
                let t = 1.0 - halo_dist / halo_r;
                let halo_a = t * t * (halo_alpha(mag) * input.fade / 255.0);
                premul = input.color.rgb * halo_a;
                alpha = halo_a;
            }
        } else {
            let pair = sprite_pair(mag);
            let lo = i32(pair.x);
            let hi = i32(pair.y);
            var sample = sample_sprite(lo, input.uv);
            if pair.z > 0.01 && hi != lo {
                sample = mix(sample, sample_sprite(hi, input.uv), pair.z);
            }
            let sprite_a = sample.a * (halo_alpha(mag) * input.fade / 255.0);
            premul = input.color.rgb * sprite_a;
            alpha = sprite_a;
        }
    }
    let dist = length(input.local) * input.half_side;
    let core_r = max(geometric_core(mag), 0.6);
    if dist <= core_r {
        let core_a = input.fade;
        premul = mix(premul, vec3<f32>(core_a), core_a);
        alpha = max(alpha, core_a);
    }
    if mag < 7.0 && input.spikes >= 0.5 {
        let length_px = spike_length(mag);
        let ax = abs(input.local.x) * input.half_side;
        let ay = abs(input.local.y) * input.half_side;
        if length_px >= 3.0 && ((ay < 1.1 && ax <= length_px) || (ax < 1.1 && ay <= length_px)) {
            let along = max(ax, ay) / max(length_px, 1.0);
            let spike_a = pow(1.0 - along, 1.35) * input.fade;
            premul = mix(premul, vec3<f32>(spike_a), spike_a);
            alpha = max(alpha, spike_a);
        }
    }
    if alpha < 0.01 {
        discard;
    }
    return vec4<f32>(premul / max(alpha, 1.0e-4), alpha);
}
