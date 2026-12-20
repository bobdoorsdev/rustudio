
struct Params { view_proj: mat4x4<f32>, fill: vec4<f32>, outline: vec4<f32>, mode: vec4<f32>, cam_pos: vec4<f32> };
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var mask: texture_2d<f32>;
@group(0) @binding(2) var mask_h: texture_2d<f32>;

struct In {
    @location(0) pos: vec3<f32>,
    @location(2) r0: vec4<f32>,
    @location(3) r1: vec4<f32>,
    @location(4) r2: vec4<f32>,
    @location(5) size: vec4<f32>,
};

struct MaskOut {
    // Match `PartOut.clip` (`@invariant`) so the depth-tested visible mask
    // pass computes identical clip positions to the main scene depth pass.
    @builtin(position) @invariant clip: vec4<f32>,
};

@vertex
fn vs_mask(v: In) -> MaskOut {
    // (as the part shader: camera-relative position, so the adornee's own
    // surfaces pass the GreaterEqual depth test against the scene)
    let l = v.pos * v.size.xyz;
    let origin = vec3<f32>(v.r0.w, v.r1.w, v.r2.w);
    let rel = (origin - p.cam_pos.xyz) + (v.r0.xyz * l.x + v.r1.xyz * l.y + v.r2.xyz * l.z);
    return MaskOut(p.view_proj * vec4<f32>(rel, 1.0));
}

@fragment
fn fs_mask() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0);
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn mask_cov(q: vec2<i32>, dims: vec2<i32>, clamp_edge: bool) -> f32 {
    if (clamp_edge) {
        let cq = clamp(q, vec2<i32>(0), dims - vec2<i32>(1));
        let m = textureLoad(mask, cq, 0);
        return select(m.g, m.r, p.mode.x > 0.5);
    }
    if (q.x < 0 || q.y < 0 || q.x >= dims.x || q.y >= dims.y) { return 0.0; }
    let m = textureLoad(mask, q, 0);
    return select(m.g, m.r, p.mode.x > 0.5);
}

fn inside(q: vec2<i32>, dims: vec2<i32>) -> bool {
    return mask_cov(q, dims, false) > 0.5;
}

// Separable Pass 1 (horizontal): for each pixel, store exact horizontal distance
// (0..lim, 255 = none) to the nearest outside pixel (R) and nearest inside pixel (G).
@fragment
fn fs_dist_h(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(mask));
    let q = vec2<i32>(pos.xy);
    let r = clamp(p.mode.y * 0.5, 0.5, 32.0);
    let lim = i32(ceil(r + 1.0));
    var d_out = 255;
    var d_in = 255;
    let c0 = mask_cov(q, dims, true) > 0.5;
    if (c0) { d_in = 0; } else { d_out = 0; }
    for (var dx = 1; dx <= lim; dx++) {
        let l = mask_cov(q - vec2<i32>(dx, 0), dims, true) > 0.5;
        let ri = mask_cov(q + vec2<i32>(dx, 0), dims, true) > 0.5;
        if (d_out == 255 && (!l || !ri)) { d_out = dx; }
        if (d_in == 255 && (l || ri)) { d_in = dx; }
        if (d_out != 255 && d_in != 255) { break; }
    }
    return vec4<f32>(f32(d_out) * (1.0 / 255.0), f32(d_in) * (1.0 / 255.0), 0.0, 1.0);
}

// Separable Pass 2 (vertical) + composite: combines vertical offset dy with the
// precomputed horizontal distance dx from mask_h for exact Euclidean distance in O(R).
@fragment
fn fs_comp(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(mask));
    let q = vec2<i32>(pos.xy);
    let me = inside(q, dims);
    let af = select(0.0, p.fill.a, me);
    var ao = 0.0;
    if (p.mode.y <= 0.0) {
        // Roblox Highlight default: exact 2 px 4-neighbor silhouette edge.
        let edge = inside(q + vec2<i32>(1, 0), dims) != me || inside(q - vec2<i32>(1, 0), dims) != me
            || inside(q + vec2<i32>(0, 1), dims) != me || inside(q - vec2<i32>(0, 1), dims) != me;
        ao = select(0.0, p.outline.a, edge);
    } else if (p.outline.a > 0.0) {
        let r = clamp(p.mode.y * 0.5, 0.5, 32.0);
        let lim = i32(ceil(r + 1.0));
        var min_d2 = 1e9;
        let h0 = textureLoad(mask_h, q, 0);
        let dx0 = round(select(h0.g, h0.r, me) * 255.0);
        if (dx0 < 254.5) { min_d2 = dx0 * dx0; }
        let full_d2 = r * r;
        if (min_d2 > full_d2) {
            for (var dy = 1; dy <= lim; dy++) {
                let dyf = f32(dy);
                let dy2 = dyf * dyf;
                if (dy2 >= min_d2) { break; }
                let y_lo = clamp(q.y - dy, 0, dims.y - 1);
                let y_hi = clamp(q.y + dy, 0, dims.y - 1);
                let h_lo = textureLoad(mask_h, vec2<i32>(q.x, y_lo), 0);
                let h_hi = textureLoad(mask_h, vec2<i32>(q.x, y_hi), 0);
                let dx_lo = round(select(h_lo.g, h_lo.r, me) * 255.0);
                let dx_hi = round(select(h_hi.g, h_hi.r, me) * 255.0);
                let dx = min(dx_lo, dx_hi);
                if (dx < 254.5) {
                    min_d2 = min(min_d2, dx * dx + dy2);
                    if (min_d2 <= full_d2) { break; }
                }
            }
        }
        ao = clamp(r + 1.0 - sqrt(min_d2), 0.0, 1.0) * p.outline.a;
    }
    if (af <= 0.0 && ao <= 0.0) { discard; }
    // fill over the image, then the outline over that (premultiplied)
    let rgb = p.fill.rgb * af * (1.0 - ao) + p.outline.rgb * ao;
    let a = 1.0 - (1.0 - af) * (1.0 - ao);
    return vec4<f32>(rgb, a);
}
