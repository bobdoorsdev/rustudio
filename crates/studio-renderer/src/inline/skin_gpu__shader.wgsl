
struct Params {
    to_part: vec4<f32>,
    from_part: vec4<f32>,
    extent: vec4<f32>,
    // x: corners, y: bones
    counts: vec4<u32>,
    // the world origin in part space (studs)
    origin: vec4<f32>,
};
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> src: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> palette: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> dst: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= params.counts.x) {
        return;
    }
    let pp = src[i * 4u].xyz * params.to_part.xyz;
    let n_raw = src[i * 4u + 1u].xyz * params.from_part.xyz;
    let n = select(vec3<f32>(0.0), normalize(n_raw), dot(n_raw, n_raw) > 0.0);
    let w = src[i * 4u + 2u];
    let ids = bitcast<vec4<u32>>(src[i * 4u + 3u]);
    var q = vec3<f32>(0.0);
    var m = vec3<f32>(0.0);
    var total = 0.0;
    for (var k = 0u; k < 4u; k = k + 1u) {
        let wk = w[k];
        let b = ids[k];
        if (wk > 0.0 && b < params.counts.y) {
            let r0 = palette[b * 3u];
            let r1 = palette[b * 3u + 1u];
            let r2 = palette[b * 3u + 2u];
            q = q + vec3<f32>(dot(r0.xyz, pp) + r0.w, dot(r1.xyz, pp) + r1.w, dot(r2.xyz, pp) + r2.w) * wk;
            m = m + vec3<f32>(dot(r0.xyz, n), dot(r1.xyz, n), dot(r2.xyz, n)) * wk;
            total = total + wk;
        }
    }
    // Weight short of 1 pulls toward the world origin (Studio blends in world space).
    // (u8 weights: a real shortfall is ≥ 1/255; below 1e-4 it is rounding.)
    let short = 1.0 - total;
    if (abs(short) > 1e-4) {
        q = q + params.origin.xyz * short;
    }
    let p = q * params.from_part.xyz;
    var nn = vec3<f32>(0.0);
    if (dot(m, m) > 0.0) {
        nn = normalize(m) * params.to_part.xyz;
    }
    let o = i * 16u;
    dst[o] = p.x;
    dst[o + 1u] = p.y;
    dst[o + 2u] = p.z;
    dst[o + 3u] = nn.x;
    dst[o + 4u] = nn.y;
    dst[o + 5u] = nn.z;
}
