struct Frame {
    viewport: vec2<f32>,
    _pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var sprite_tex: texture_2d<f32>;
@group(1) @binding(1) var sprite_samp: sampler;

struct VsIn {
    @location(0) corner: vec2<f32>,
    @location(1) center: vec2<f32>,
    @location(2) half_size: vec2<f32>,
    @location(3) angle_mode: vec2<f32>,
    @location(4) tint: vec4<f32>,
    @location(5) extra: vec4<f32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec4<f32>,
    @location(2) mode: f32,
    @location(3) local: vec2<f32>,
    @location(4) extra: vec4<f32>,
    @location(5) half_size: vec2<f32>,
}

@vertex
fn vs_main(input: VsIn) -> VsOut {
    let c = cos(input.angle_mode.x);
    let s = sin(input.angle_mode.x);
    let local = vec2<f32>(input.corner.x * input.half_size.x, input.corner.y * input.half_size.y);
    let rotated = vec2<f32>(c * local.x - s * local.y, s * local.x + c * local.y);
    let px = input.center + rotated;
    let ndc = vec2<f32>(px.x / frame.viewport.x * 2.0 - 1.0, 1.0 - px.y / frame.viewport.y * 2.0);
    var out: VsOut;
    out.clip = vec4<f32>(ndc, 0.2, 1.0);
    out.uv = input.corner * 0.5 + vec2<f32>(0.5);
    out.tint = input.tint;
    out.mode = input.angle_mode.y;
    out.local = local;
    out.extra = input.extra;
    out.half_size = input.half_size;
    return out;
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let mode = i32(input.mode + 0.5);
    if mode == 0 {
        let sample = textureSample(sprite_tex, sprite_samp, input.uv);
        if sample.a < 0.01 {
            discard;
        }
        return vec4<f32>(sample.rgb, sample.a * input.tint.a);
    }
    if mode == 1 {
        let d = length(input.local);
        let radius = input.extra.x;
        let glow = radius * 8.5;
        if d > glow {
            discard;
        }
        if input.extra.w > 0.5 {
            let md = length(input.local - input.extra.yz);
            if md <= input.extra.w {
                discard;
            }
            if d <= radius {
                discard;
            }
        }
        if d <= radius {
            let limb = clamp(d / max(radius, 1.0), 0.0, 1.0);
            let shade = 1.0 - 0.10 * limb * limb;
            return vec4<f32>(1.0, 252.0 / 255.0 * shade, 214.0 / 255.0 * shade, 1.0);
        }
        let t = 1.0 - (d - radius) / max(glow - radius, 1.0);
        let core = t * t * 230.0;
        let halo = pow(t, 1.35) * 150.0;
        let a = max(core, halo) / 255.0;
        return vec4<f32>(1.0, 236.0 / 255.0, 170.0 / 255.0, a);
    }
    if mode == 2 {
        let d = length(input.local);
        let core = input.extra.x;
        let halo = input.extra.y;
        if d > halo {
            discard;
        }
        if d <= core {
            return input.tint;
        }
        let t = 1.0 - (d - core) / max(halo - core, 0.2);
        let a = input.tint.a * t * t * 0.55;
        if a < 0.01 {
            discard;
        }
        return vec4<f32>(input.tint.rgb, a);
    }
    let d = length(input.local);
    if d > input.half_size.x {
        discard;
    }
    return input.tint;
}
