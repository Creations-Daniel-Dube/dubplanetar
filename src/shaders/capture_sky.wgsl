struct Sky {
    look: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    /// x = focale px, y = largeur, z = hauteur, w = hauteur du Soleil en degrés.
    lens: vec4<f32>,
    /// xyz = direction du Soleil (est, nord, haut), w = azimut du Soleil en degrés.
    sun: vec4<f32>,
}

@group(0) @binding(0) var<uniform> sky: Sky;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: VsOut;
    out.clip = vec4<f32>(pos[index], 0.0, 1.0);
    return out;
}

fn mix_rgb(a: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
    return mix(a, b, clamp(t, 0.0, 1.0));
}

fn day_amount(sun_alt: f32) -> f32 {
    return clamp((sun_alt + 6.0) / 12.0, 0.0, 1.0);
}

fn twilight_amount(sun_alt: f32) -> f32 {
    if sun_alt <= -18.0 || sun_alt >= 8.0 {
        return 0.0;
    }
    if sun_alt < -6.0 {
        return (sun_alt + 18.0) / 12.0;
    }
    if sun_alt < 0.0 {
        return 1.0;
    }
    return (8.0 - sun_alt) / 8.0;
}

fn sky_rgb(y: f32, height: f32, sun_alt: f32) -> vec3<f32> {
    let t = y / max(height, 1.0);
    let zenith_w = pow(1.0 - t, 1.35);
    let day = day_amount(sun_alt);
    let twilight = twilight_amount(sun_alt);
    let day_rgb = mix_rgb(vec3<f32>(142.0, 192.0, 232.0), vec3<f32>(250.0, 251.0, 243.0), 1.0 - zenith_w);
    let tw_horizon = select(vec3<f32>(255.0, 120.0, 70.0), vec3<f32>(255.0, 170.0, 90.0), sun_alt >= 0.0);
    let tw_rgb = mix_rgb(vec3<f32>(18.0, 22.0, 48.0), tw_horizon, 1.0 - zenith_w);
    var rgb = mix_rgb(vec3<f32>(0.0), day_rgb, day);
    rgb = mix_rgb(rgb, tw_rgb, twilight * (1.0 - day * 0.35));
    return rgb / 255.0;
}

fn ground_height(east: f32, north: f32) -> f32 {
    let dist = length(vec2<f32>(east, north));
    let near = 1.0 / (1.0 + dist / 280.0);
    let hills = 7.0 * sin(east * 0.016) * cos(north * 0.013)
        + 3.2 * sin((east * 0.7 + north) * 0.038)
        + 1.4 * cos((north * 0.8 - east) * 0.07);
    return hills * (0.22 + 0.78 * near);
}

fn ground_hit(dir: vec3<f32>) -> vec3<f32> {
    var t = 1.7 / -dir.z;
    var east = dir.x * t;
    var north = dir.y * t;
    let relief = ground_height(east, north);
    let t_relief = (1.7 - relief) / -dir.z;
    if t_relief > 0.05 {
        t = t_relief;
        east = dir.x * t;
        north = dir.y * t;
    }
    let dist = length(vec2<f32>(east, north));
    return vec3<f32>(east, north, dist);
}

fn ground_normal(east: f32, north: f32, dist: f32) -> vec3<f32> {
    let step = clamp(0.8 + dist * 0.01, 0.8, 12.0);
    let h = ground_height(east, north);
    let hx = ground_height(east + step, north);
    let hy = ground_height(east, north + step);
    return normalize(vec3<f32>(-(hx - h) / step, -(hy - h) / step, 1.0));
}

fn shade_ground(dir: vec3<f32>, sun_dir: vec3<f32>, sun_alt: f32) -> vec3<f32> {
    let hit = ground_hit(dir);
    let normal = ground_normal(hit.x, hit.y, hit.z);
    let day = day_amount(sun_alt);
    let twilight = twilight_amount(sun_alt);
    let sun_up = clamp((sun_alt + 1.5) / 6.0, 0.0, 1.0);
    let ndotl = max(dot(normal, sun_dir), 0.0);
    var light = clamp(0.04 + 0.28 * day + 0.16 * twilight * (1.0 - 0.55 * day) + ndotl * sun_up * (0.38 + 0.42 * day), 0.0, 1.2);
    if sun_alt <= -12.0 {
        let deep = clamp((-12.0 - sun_alt) / 6.0, 0.0, 1.0);
        light *= 1.0 - 0.92 * deep;
    }
    var albedo = mix(vec3<f32>(5.0, 7.0, 5.0), vec3<f32>(46.0, 104.0, 48.0), day);
    let tw_mix = twilight * (1.0 - day);
    albedo = mix(albedo, vec3<f32>(58.0, 62.0, 34.0), tw_mix);
    let warm = twilight * sun_up;
    let tint = vec3<f32>(1.0 + 0.22 * warm, 1.0 - 0.02 * warm, 1.0 - 0.28 * warm);
    var rgb = albedo * light * tint;
    let haze = 1.0 - exp(-hit.z / 1100.0);
    var haze_rgb = vec3<f32>(3.0, 4.0, 5.0);
    if sun_alt >= 6.0 {
        haze_rgb = vec3<f32>(142.0, 168.0, 158.0);
    } else if sun_alt >= -6.0 {
        haze_rgb = vec3<f32>(96.0, 62.0, 44.0);
    }
    let haze_w = haze * (0.18 + 0.42 * day + 0.22 * twilight);
    rgb = rgb + (haze_rgb - rgb) * haze_w;
    return clamp(rgb, vec3<f32>(0.0), vec3<f32>(255.0)) / 255.0;
}

@fragment
fn fs_sky(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let rgb = sky_rgb(floor(pos.y), sky.lens.z, sky.lens.w);
    return vec4<f32>(rgb, 1.0);
}

@fragment
fn fs_ground(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let width = sky.lens.y;
    let height = sky.lens.z;
    let focal = sky.lens.x;
    if abs(focal) < 1.0e-6 {
        discard;
    }
    let dx = (pos.x - width * 0.5) / focal;
    let dy = -(pos.y - height * 0.5) / focal;
    let dir = normalize(sky.look.xyz + sky.right.xyz * dx + sky.up.xyz * dy);
    if dir.z >= -1.0e-5 {
        discard;
    }
    let rgb = shade_ground(dir, sky.sun.xyz, sky.lens.w);
    return vec4<f32>(rgb, 1.0);
}
