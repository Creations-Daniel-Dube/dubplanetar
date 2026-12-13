struct Frame {
    view_proj: mat4x4<f32>,
    viewport: vec2<f32>,
    _pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var comet_tex: texture_2d_array<f32>;
@group(1) @binding(1) var comet_samp: sampler;

struct VsIn {
    @location(0) corner: vec2<f32>,
    @location(1) pos: vec3<f32>,
    @location(2) tail: vec2<f32>,
    @location(3) size: vec2<f32>,
    @location(4) layer_alpha: vec2<f32>,
    @location(5) sun_dir: vec2<f32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) layer: f32,
    @location(2) alpha: f32,
    @location(3) local: vec2<f32>,
    @location(4) sun_dir: vec2<f32>,
}

@vertex
fn vs_main(input: VsIn) -> VsOut {
    var clip = frame.view_proj * vec4<f32>(input.pos, 1.0);
    let tx = normalize(input.tail);
    let px = vec2<f32>(-tx.y, tx.x);
    let left = -0.14 * input.size.x;
    let right = 0.86 * input.size.x;
    let lx = mix(left, right, input.corner.x * 0.5 + 0.5);
    let ly = input.corner.y * input.size.y * 0.5;
    let offset = tx * lx + px * ly;
    let ndc_per_px = vec2<f32>(2.0 / frame.viewport.x, 2.0 / frame.viewport.y);
    clip.x += offset.x * ndc_per_px.x * clip.w;
    clip.y += offset.y * ndc_per_px.y * clip.w;
    var out: VsOut;
    out.clip = clip;
    out.uv = vec2<f32>(input.corner.x * 0.5 + 0.5, 0.5 - input.corner.y * 0.5);
    out.layer = input.layer_alpha.x;
    out.alpha = input.layer_alpha.y;
    out.local = input.corner;
    out.sun_dir = input.sun_dir;
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let sample = textureSample(comet_tex, comet_samp, input.uv, i32(input.layer));
    if sample.a < 0.02 {
        discard;
    }
    let sun = normalize(input.sun_dir + vec2<f32>(1.0e-4, 0.0));
    let facing = clamp(dot(normalize(input.local + vec2<f32>(1.0e-4, 0.0)), sun) * 0.5 + 0.5, 0.0, 1.0);
    let lit = 0.62 + 0.38 * facing;
    let rgb = sample.rgb * lit;
    return vec4<f32>(rgb, sample.a * input.alpha);
}
