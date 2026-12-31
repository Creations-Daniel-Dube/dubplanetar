struct Frame {
    look: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    /// x = focale px, y = largeur, z = hauteur, w = limite de magnitude.
    lens: vec4<f32>,
    /// x = temps sidéral local (rad), y = latitude (rad), z = hauteur du Soleil, w = champ vertical (°).
    site: vec4<f32>,
    /// x = échelle absolue, y = échelle relative, z = inutilisé, w = inutilisé.
    scale: vec4<f32>,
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
    @location(2) fade: f32,
    @location(3) local: vec2<f32>,
    @location(4) radius: f32,
    @location(5) half_side: f32,
    @location(6) luminance: f32,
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

fn log10(x: f32) -> f32 {
    return log(x) / log(10.0);
}

fn adapt_luminance_scaled_ln(ln_world: f32, p_fact: f32, input_scale: f32) -> f32 {
    let lwa = 4.0;
    let lda = 50.0;
    let max_display = 100.0;
    let log10_lwa = log10(lwa);
    let log10_lda = log10(lda);
    let alpha_wa = 0.4 * log10_lwa + 1.619;
    let beta_wa = -0.4 * log10_lwa * log10_lwa + 0.218 * log10_lwa + 6.1642;
    let alpha_da = 0.4 * log10_lda + 1.619;
    let beta_da = -0.4 * log10_lda * log10_lda + 0.218 * log10_lda + 6.1642;
    let alpha_ratio = alpha_wa / alpha_da;
    let term2 = pow(10.0, (beta_wa - beta_da) / alpha_da) / (3.14159265 * 0.0001);
    let ln_term2 = log(term2);
    let ln_one_over_max = log(1.0 / max_display);
    let ln_pix = log(3.14159265 * 1.0e-4);
    return exp(((log(input_scale) + ln_world + ln_pix) * alpha_ratio + ln_term2 + ln_one_over_max) * p_fact);
}

fn compute_rc_mag(mag: f32, fov_deg: f32) -> vec2<f32> {
    let fov = clamp(fov_deg, 0.1, 70.0);
    let relative = max(frame.scale.y, 0.05);
    let absolute = max(frame.scale.x, 0.05);
    let pow_factor = pow(60.0 / max(fov, 0.7), 0.8);
    let input_scale = 2.45 * pow_factor;
    let ln_fov = log(1.0 / 50.0 * 2025000.0 * 60.0 * 60.0 / (fov * fov) / (0.25 * 0.25) / pow_factor / 1.4);
    let ln_lum = -0.92103 * (mag + 12.12331) + ln_fov;
    let p_fact = relative * 1.40 * 0.5;
    var radius = adapt_luminance_scaled_ln(ln_lum, p_fact, input_scale);
    let linear = pow(35.0 * 2.0 * absolute, 1.40 * 0.5 * relative);
    radius *= linear;
    if radius < 0.3 {
        return vec2<f32>(0.0, 0.0);
    }
    var luminance = 1.0;
    if radius < 1.2 {
        luminance = radius * radius * radius / 1.728;
        if luminance < 0.05 {
            return vec2<f32>(0.0, 0.0);
        }
        radius = 1.2;
    } else if radius > 8.0 {
        radius = 8.0 + sqrt(1.0 + radius - 8.0) - 1.0;
    }
    return vec2<f32>(radius, luminance);
}

fn quad_half_side(radius: f32) -> f32 {
    if radius > 13.0 {
        return 150.0;
    }
    return max(radius, 0.6);
}

struct PlacedIn {
    @location(0) corner: vec2<f32>,
    @location(1) center: vec2<f32>,
    @location(2) mag: f32,
    @location(3) fade: f32,
    @location(4) tint: vec4<f32>,
}

@vertex
fn vs_placed(input: PlacedIn) -> VsOut {
    var out: VsOut;
    out.uv = input.corner * 0.5 + vec2<f32>(0.5);
    out.local = input.corner;
    out.fade = 0.0;
    out.radius = 1.0;
    out.half_side = 1.0;
    out.luminance = 0.0;
    out.color = input.tint;
    out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);

    let rc = compute_rc_mag(input.mag, frame.site.w);
    if rc.x <= 0.0 || input.fade < 0.12 {
        return out;
    }
    let half_side = quad_half_side(rc.x);
    let px = input.center + input.corner * half_side;
    let ndc = vec2<f32>(px.x / frame.lens.y * 2.0 - 1.0, 1.0 - px.y / frame.lens.z * 2.0);
    out.clip = vec4<f32>(ndc, 0.35, 1.0);
    out.fade = input.fade;
    out.radius = rc.x;
    out.half_side = half_side;
    out.luminance = rc.y;
    return out;
}

@vertex
fn vs_main(input: VsIn) -> VsOut {
    var out: VsOut;
    out.uv = input.corner * 0.5 + vec2<f32>(0.5);
    out.local = input.corner;
    out.color = vec4<f32>(color_for_bv(input.bv), 1.0);
    out.fade = 0.0;
    out.radius = 1.0;
    out.half_side = 1.0;
    out.luminance = 0.0;
    out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);

    if input.mag > frame.lens.w {
        return out;
    }
    let fade = object_opacity(input.mag, frame.site.z, frame.lens.w);
    if fade < 0.12 {
        return out;
    }
    let rc = compute_rc_mag(input.mag, frame.site.w);
    if rc.x <= 0.0 {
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
    let half_side = quad_half_side(rc.x);
    if abs(px) > half_w + half_side || abs(py) > half_h + half_side {
        return out;
    }
    let ndc = vec2<f32>(px / half_w, py / half_h);
    var clip = vec4<f32>(ndc, 0.4, 1.0);
    let ndc_per_px = vec2<f32>(2.0 / frame.lens.y, 2.0 / frame.lens.z);
    clip.x += input.corner.x * half_side * ndc_per_px.x;
    clip.y += input.corner.y * half_side * ndc_per_px.y;
    out.clip = clip;
    out.fade = fade;
    out.radius = rc.x;
    out.half_side = half_side;
    out.luminance = rc.y;
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    if input.fade < 0.12 {
        discard;
    }
    let dist = length(input.local) * input.half_side;
    var alpha = 0.0;
    if dist <= input.radius {
        let halo_uv = input.local * (input.half_side / max(input.radius, 0.6)) * 0.5 + vec2<f32>(0.5);
        let sample = textureSample(star_atlas, star_samp, halo_uv, 0);
        alpha = sample.a * input.luminance * input.fade;
    }
    if input.radius > 13.0 {
        let big_luma = min(input.luminance * input.fade, clamp((input.radius - 13.0) / 30.0, 0.0, 1.0));
        let big_uv = input.local * (input.half_side / 150.0) * 0.5 + vec2<f32>(0.5);
        let big = textureSample(star_atlas, star_samp, big_uv, 1);
        alpha += big.a * big_luma;
    }
    if alpha < 0.01 {
        discard;
    }
    return vec4<f32>(input.color.rgb * alpha, alpha);
}
