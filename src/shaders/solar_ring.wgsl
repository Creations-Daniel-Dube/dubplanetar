struct Frame {
    view_proj: mat4x4<f32>,
    viewport: vec2<f32>,
    _pad: vec2<f32>,
}

struct Ring {
    center: vec4<f32>,
    axis_x: vec4<f32>,
    axis_y: vec4<f32>,
    axis_z: vec4<f32>,
    to_sun: vec4<f32>,
    /// x = rayon planète, y = inner, z = outer, w = brightness.
    zone: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> ring: Ring;

struct VsIn {
    @location(0) polar: vec2<f32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec3<f32>,
}

@vertex
fn vs_main(input: VsIn) -> VsOut {
    let rho = mix(ring.zone.y, ring.zone.z, input.polar.x);
    let ang = input.polar.y * 6.28318530718;
    let local = (ring.axis_x.xyz * cos(ang) + ring.axis_y.xyz * sin(ang)) * rho * ring.zone.x;
    let world = ring.center.xyz + local;
    var out: VsOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.local = local / max(ring.zone.x, 1.0e-6);
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let p = input.local;
    let l = normalize(ring.to_sun.xyz);
    let facing = abs(dot(normalize(ring.axis_z.xyz), l));
    var lit = 0.08 + 0.92 * facing;
    // Ombre cylindrique de la planète le long du rayon vers le Soleil.
    let t = -dot(p, l);
    if t > 0.0 {
        let closest = p + l * t;
        if dot(closest, closest) < 1.0 {
            lit = 0.08;
        }
    }
    let b = ring.zone.w;
    let rgb = vec3<f32>(0.902, 0.808, 0.588) * lit * b;
    let alpha = 0.92 * (0.55 + 0.45 * b);
    return vec4<f32>(rgb, alpha);
}
