struct Frame {
    view_proj: mat4x4<f32>,
    viewport: vec2<f32>,
    _pad: vec2<f32>,
}

struct Sky {
    right: vec4<f32>,
    up: vec4<f32>,
    look: vec4<f32>,
    /// x = focale en pixels, y = demi-largeur px, z = demi-hauteur px.
    lens: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> sky: Sky;

struct VsIn {
    @location(0) corner: vec2<f32>,
    @location(1) dir: vec3<f32>,
    @location(2) size_px: f32,
    @location(3) color: vec4<f32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) corner: vec2<f32>,
}

@vertex
fn vs_main(input: VsIn) -> VsOut {
    let depth = dot(input.dir, sky.look.xyz);
    var out: VsOut;
    out.color = input.color;
    out.corner = input.corner;
    if depth <= 1.0e-5 {
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    let x = dot(input.dir, sky.right.xyz) / depth;
    let y = dot(input.dir, sky.up.xyz) / depth;
    let px = x * sky.lens.x;
    let py = y * sky.lens.x;
    if abs(px) > sky.lens.y + 8.0 || abs(py) > sky.lens.z + 8.0 {
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    let ndc = vec2<f32>(px / sky.lens.y, py / sky.lens.z);
    var clip = vec4<f32>(ndc, 0.999, 1.0);
    let ndc_per_px = vec2<f32>(2.0 / frame.viewport.x, 2.0 / frame.viewport.y);
    clip.x += input.corner.x * input.size_px * ndc_per_px.x;
    clip.y += input.corner.y * input.size_px * ndc_per_px.y;
    out.clip = clip;
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    if dot(input.corner, input.corner) > 1.0 {
        discard;
    }
    return input.color;
}
