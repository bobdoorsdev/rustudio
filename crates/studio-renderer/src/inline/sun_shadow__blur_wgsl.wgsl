
struct SunPass {
    vp: mat4x4<f32>,
    rect: vec4<f32>,            // x tile texels, zw the tile's corner in the atlas
    hw: array<vec4<f32>, 3>,    // across: centre weight, then one per texel out
    vw: array<vec4<f32>, 2>,    // down: centre weight, then one per tap pair
    vo: vec4<f32>,              // down: the tap pairs' texel offsets
    centre: vec4<f32>,          // the cascade's sphere centre (grass sink)
};
@group(0) @binding(0) var<uniform> u: SunPass;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(1) @binding(0) var moments_tex: texture_2d<f32>;
@group(1) @binding(1) var moments_sampler: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0);
}

fn moments(px: vec2<i32>) -> vec4<f32> {
    let hi = i32(u.rect.x) - 1;
    let z = 2.0 * textureLoad(depth_tex, clamp(px, vec2<i32>(0), vec2<i32>(hi)), 0) - 1.0;
    let ep = exp(EVSM_POS_EXP * z);
    let en = -exp(-EVSM_NEG_EXP * z);
    return vec4<f32>(ep, ep * ep, en, en * en);
}

// ShadowEvsmHBlurDFS_N: depth to moments, blurred across.
@fragment
fn fs_h(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(floor(p.xy));
    var sum = moments(px) * u.hw[0].x;
    for (var i = 1; i < 9; i++) {
        let w = u.hw[i / 4][i % 4];
        if (w <= 0.0) { break; }
        sum += (moments(px + vec2<i32>(i, 0)) + moments(px - vec2<i32>(i, 0))) * w;
    }
    return sum;
}

// ShadowEvsmVBlurLFS_N: blurred down with bilinear tap pairs, into the atlas.
@fragment
fn fs_v(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(moments_tex));
    let at = p.xy - u.rect.zw;
    let lo = 0.5;
    let hi = u.rect.x - 0.5;
    var sum = textureSampleLevel(moments_tex, moments_sampler, at / size, 0.0) * u.vw[0].x;
    for (var i = 1; i < 5; i++) {
        let w = u.vw[i / 4][i % 4];
        if (w <= 0.0) { break; }
        let o = u.vo[i - 1];
        let a = vec2<f32>(at.x, clamp(at.y + o, lo, hi)) / size;
        let b = vec2<f32>(at.x, clamp(at.y - o, lo, hi)) / size;
        sum += (textureSampleLevel(moments_tex, moments_sampler, a, 0.0) + textureSampleLevel(moments_tex, moments_sampler, b, 0.0)) * w;
    }
    return sum;
}
