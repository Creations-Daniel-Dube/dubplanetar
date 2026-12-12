struct Frame {
    view_proj: mat4x4<f32>,
    viewport: vec2<f32>,
    _pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;

struct VsIn {
    @location(0) corner: vec2<f32>,
    @location(1) pos: vec3<f32>,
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
    var clip = frame.view_proj * vec4<f32>(input.pos, 1.0);
    let ndc_per_px = vec2<f32>(2.0 / frame.viewport.x, 2.0 / frame.viewport.y);
    clip.x += input.corner.x * input.size_px * ndc_per_px.x * clip.w;
    clip.y += input.corner.y * input.size_px * ndc_per_px.y * clip.w;
    var out: VsOut;
    out.clip = clip;
    out.color = input.color;
    out.corner = input.corner;
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    if dot(input.corner, input.corner) > 1.0 {
        discard;
    }
    return input.color;
}
