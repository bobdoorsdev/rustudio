
@group(0) @binding(0) var src: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

struct AxisTaps { idx: vec3<i32>, w: vec3<f32>, count: i32 }

fn axis_taps(dst_i: i32, src_len: i32, dst_len: i32) -> AxisTaps {
    if src_len <= 1 {
        return AxisTaps(vec3<i32>(0, 0, 0), vec3<f32>(1.0, 0.0, 0.0), 1);
    }
    if (src_len & 1) == 0 {
        return AxisTaps(vec3<i32>(dst_i * 2, dst_i * 2 + 1, 0), vec3<f32>(0.5, 0.5, 0.0), 2);
    }
    let n = f32(dst_len);
    let s = f32(src_len);
    let fi = f32(dst_i);
    return AxisTaps(
        vec3<i32>(dst_i * 2, dst_i * 2 + 1, dst_i * 2 + 2),
        vec3<f32>((n - fi) / s, n / s, (fi + 1.0) / s),
        3,
    );
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let s = max(c, vec3<f32>(0.0));
    let lo = s / 12.92;
    let hi = pow((s + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, s <= vec3<f32>(0.04045));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let l = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = l * 12.92;
    let hi = 1.055 * pow(l, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, l <= vec3<f32>(0.0031308));
}

@fragment
fn fs_copy(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let src_size = vec2<i32>(textureDimensions(src, 0));
    let p = clamp(vec2<i32>(pos.xy), vec2<i32>(0), src_size - vec2<i32>(1));
    return textureLoad(src, p, 0);
}

@fragment
fn fs_down(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let src_size = vec2<i32>(textureDimensions(src, 0));
    let dst_size = max(src_size / 2, vec2<i32>(1));
    let dst = vec2<i32>(pos.xy);
    let tx = axis_taps(dst.x, src_size.x, dst_size.x);
    let ty = axis_taps(dst.y, src_size.y, dst_size.y);
    var a_sum = 0.0;
    var rgb_lin_sum = vec3<f32>(0.0);
    for (var j = 0; j < ty.count; j++) {
        let wy = ty.w[j];
        let sy = ty.idx[j];
        for (var i = 0; i < tx.count; i++) {
            let w = tx.w[i] * wy;
            let c = textureLoad(src, vec2<i32>(tx.idx[i], sy), 0);
            let straight = select(vec3<f32>(0.0), clamp(c.rgb / max(c.a, 1e-6), vec3<f32>(0.0), vec3<f32>(1.0)), c.a > 1e-6);
            let lin = srgb_to_linear(straight);
            let wa = w * c.a;
            a_sum += wa;
            rgb_lin_sum += lin * wa;
        }
    }
    let out_lin = select(vec3<f32>(0.0), rgb_lin_sum / max(a_sum, 1e-6), a_sum > 1e-6);
    return vec4<f32>(linear_to_srgb(out_lin) * a_sum, a_sum);
}
