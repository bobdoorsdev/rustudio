
struct LBlurPass {
    tile_rect: vec4<f32>,
    atlas_rect: vec4<f32>,
    hw: vec4<f32>,
    vw: vec4<f32>,
    vo: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: LBlurPass;
@group(0) @binding(1) var lin_tex: texture_2d<f32>;
@group(1) @binding(0) var moments_tex: texture_2d<f32>;
@group(1) @binding(1) var moments_sampler: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0);
}

fn lmoments(px: vec2<i32>, lo: vec2<i32>, hi: vec2<i32>) -> vec4<f32> {
    let lin = textureLoad(lin_tex, clamp(px, lo, hi), 0).r;
    let z = 2.0 * clamp(lin, 0.0, 1.0) - 1.0;
    let ep = exp(EVSM_POS_EXP * z);
    let en = -exp(-EVSM_NEG_EXP * z);
    return vec4<f32>(ep, ep * ep, en, en * en);
}

// Depth-to-EVSM horizontal blur across integer linear-depth taps (Studio ShadowEvsmHBlurDFS).
@fragment
fn fs_h(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let lo = vec2<i32>(i32(u.tile_rect.x), i32(u.tile_rect.y));
    let hi = lo + vec2<i32>(i32(u.tile_rect.z) - 1);
    let px = vec2<i32>(floor(p.xy));
    var sum = lmoments(px, lo, hi) * u.hw.x;
    if (u.hw.y > 0.0) {
        sum += (lmoments(px + vec2<i32>(1, 0), lo, hi) + lmoments(px - vec2<i32>(1, 0), lo, hi)) * u.hw.y;
    }
    if (u.hw.z > 0.0) {
        sum += (lmoments(px + vec2<i32>(2, 0), lo, hi) + lmoments(px - vec2<i32>(2, 0), lo, hi)) * u.hw.z;
    }
    if (u.hw.w > 0.0) {
        sum += (lmoments(px + vec2<i32>(3, 0), lo, hi) + lmoments(px - vec2<i32>(3, 0), lo, hi)) * u.hw.w;
    }
    return sum;
}

// Vertical EVSM blur with bilinear tap pairs into the final atlas (Studio ShadowEvsmVBlurLFS).
@fragment
fn fs_v(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let inv_size = 1.0 / vec2<f32>(textureDimensions(moments_tex));
    let local = p.xy - u.atlas_rect.xy;
    let lo = vec2<f32>(0.5);
    let hi = vec2<f32>(u.tile_rect.z - 0.5);
    var sum = textureSampleLevel(moments_tex, moments_sampler, (u.tile_rect.xy + clamp(local, lo, hi)) * inv_size, 0.0) * u.vw.x;
    if (u.vw.y > 0.0) {
        let d = vec2<f32>(0.0, u.vo.x);
        let a = (u.tile_rect.xy + clamp(local + d, lo, hi)) * inv_size;
        let b = (u.tile_rect.xy + clamp(local - d, lo, hi)) * inv_size;
        sum += (textureSampleLevel(moments_tex, moments_sampler, a, 0.0) + textureSampleLevel(moments_tex, moments_sampler, b, 0.0)) * u.vw.y;
    }
    if (u.vw.z > 0.0) {
        let d = vec2<f32>(0.0, u.vo.y);
        let a = (u.tile_rect.xy + clamp(local + d, lo, hi)) * inv_size;
        let b = (u.tile_rect.xy + clamp(local - d, lo, hi)) * inv_size;
        sum += (textureSampleLevel(moments_tex, moments_sampler, a, 0.0) + textureSampleLevel(moments_tex, moments_sampler, b, 0.0)) * u.vw.z;
    }
    if (u.vw.w > 0.0) {
        let d = vec2<f32>(0.0, u.vo.z);
        let a = (u.tile_rect.xy + clamp(local + d, lo, hi)) * inv_size;
        let b = (u.tile_rect.xy + clamp(local - d, lo, hi)) * inv_size;
        sum += (textureSampleLevel(moments_tex, moments_sampler, a, 0.0) + textureSampleLevel(moments_tex, moments_sampler, b, 0.0)) * u.vw.w;
    }
    return sum;
}
