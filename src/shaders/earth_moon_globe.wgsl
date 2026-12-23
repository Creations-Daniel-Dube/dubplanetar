struct Frame {
    view_proj: mat4x4<f32>,
    viewport: vec2<f32>,
    _pad: vec2<f32>,
}

struct Globe {
    center_radius: vec4<f32>,
    axis_x: vec4<f32>,
    axis_y: vec4<f32>,
    axis_z: vec4<f32>,
    to_sun: vec4<f32>,
    to_observer: vec4<f32>,
    albedo_lon: vec4<f32>,
    flags: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> globe: Globe;
@group(1) @binding(1) var globe_tex: texture_2d<f32>;
@group(1) @binding(2) var globe_samp: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
}

@vertex
fn vs_main(input: VsIn) -> VsOut {
    let n = normalize(input.pos);
    let world = globe.center_radius.xyz + n * globe.center_radius.w;
    var out: VsOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.normal = n;
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(input.normal);
    let ndotl = clamp(dot(n, globe.to_sun.xyz), -1.0, 1.0);
    let lit = 0.08 + 0.92 * max(ndotl, 0.0);
    var rgb = globe.albedo_lon.xyz;
    if globe.flags.x > 0.5 {
        let bx = dot(n, globe.axis_x.xyz);
        let by = dot(n, globe.axis_y.xyz);
        let bz = dot(n, globe.axis_z.xyz);
        let lon = atan2(by, bx);
        let lat = atan2(bz, length(vec2<f32>(bx, by)));
        let u = fract(lon / 6.28318530718 + globe.albedo_lon.w);
        let v = clamp((1.57079632679 - lat) / 3.14159265359, 0.0, 1.0);
        rgb = textureSample(globe_tex, globe_samp, vec2<f32>(u, v)).rgb;
    }
    let facing = clamp(dot(n, normalize(globe.to_observer.xyz)), 0.0, 1.0);
    let t = clamp(facing / 0.18, 0.0, 1.0);
    let alpha = t * t * (3.0 - 2.0 * t);
    if alpha < 0.04 {
        discard;
    }
    let light = select(1.0, globe.flags.y, globe.flags.y > 0.0);
    return vec4<f32>(clamp(rgb * lit * light, vec3<f32>(0.0), vec3<f32>(1.0)), alpha);
}
