
struct Params {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    cam_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    ambient: vec4<f32>,
    lamp0: vec4<f32>,
    lamp1: vec4<f32>,
    fog: vec4<f32>,
    fog_color: vec4<f32>,
};
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var sky_tex: texture_cube<f32>;
@group(0) @binding(2) var sky_sampler: sampler;

fn adorn_tonemap(x: vec3<f32>) -> vec3<f32> {
    let y = max(x, vec3<f32>(0.0));
    if p.sun_dir.w >= 0.5 {
        return sqrt(clamp(y, vec3<f32>(0.0), vec3<f32>(1.0)));
    }
    let mapped = y * (0.3 * y + vec3<f32>(0.4)) / (y * (0.3 * y + vec3<f32>(0.38)) + vec3<f32>(0.12));
    return clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn adorn_fog(c_lin: vec3<f32>, rel_pos: vec3<f32>) -> vec3<f32> {
    if p.fog.z <= 0.5 {
        return c_lin;
    }
    let d = length(rel_pos);
    var vis: f32;
    if p.fog.z > 2.5 {
        vis = clamp(exp2(min(p.fog.x - p.fog.y * d, 8.0)), 0.0, 1.0);
    } else if p.fog.z > 1.5 {
        vis = clamp(exp2(min(p.fog.x - p.fog.y * d, 8.0)) - 1.0, 0.0, 1.0);
    } else {
        vis = clamp(exp2(min((p.fog.y - d) / max(p.fog.y - p.fog.x, 1e-3), 8.0)) - 1.0, 0.0, 1.0);
    }
    var fog_c = p.fog_color.rgb;
    if p.fog.z > 2.5 && p.fog_color.w > 0.5 {
        let lod = min(p.lamp0.w + max(p.fog.w, vis) * 5.0, p.ambient.w);
        let t = textureSampleLevel(sky_tex, sky_sampler, normalize(rel_pos), lod).rgb;
        fog_c = 4.0 * t * t;
    }
    return fog_c + (c_lin - fog_c) * vis;
}

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) r0: vec4<f32>,
    @location(3) r1: vec4<f32>,
    @location(4) r2: vec4<f32>,
    @location(5) scale: vec4<f32>,
    @location(6) color: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) rel_pos: vec3<f32>,
    @location(3) shading: f32,
};

@vertex
fn vs_main(v: VIn) -> VOut {
    let l = v.pos * v.scale.xyz;
    let origin = vec3<f32>(v.r0.w, v.r1.w, v.r2.w);
    let rel = (origin - p.cam_pos.xyz) + (v.r0.xyz * l.x + v.r1.xyz * l.y + v.r2.xyz * l.z);
    let inv_s = vec3<f32>(1.0 / max(v.scale.x, 1e-5), 1.0 / max(v.scale.y, 1e-5), 1.0 / max(v.scale.z, 1e-5));
    let ln = v.normal * inv_s;
    let wn = normalize(v.r0.xyz * ln.x + v.r1.xyz * ln.y + v.r2.xyz * ln.z);
    var out: VOut;
    out.clip = p.view_proj * vec4<f32>(rel, 1.0);
    out.normal = wn;
    out.color = v.color;
    out.rel_pos = rel;
    // scale.w stores shading mode: 0 = gizmo, 1 = scene-lit, 2 = unlit.
    out.shading = v.scale.w;
    return out;
}

@fragment
fn fs_scene(in: VOut) -> @location(0) vec4<f32> {
    var lit: vec3<f32>;
    if in.shading >= 1.5 {
        lit = in.color.rgb;
    } else if in.shading >= 0.5 {
        let n = normalize(in.normal);
        let ndl = dot(n, p.sun_dir.xyz);
        lit = in.color.rgb * (
            p.ambient.xyz
            + p.lamp0.xyz * max(ndl, 0.0)
            + p.lamp1.xyz * max(-ndl, 0.0)
        );
    } else {
        let n = normalize(in.normal);
        let ndl = max(dot(n, p.light_dir.xyz), 0.0);
        lit = in.color.rgb * (0.55 + 0.45 * ndl);
    }
    let c_lin = adorn_fog(lit * lit, in.rel_pos);
    let k = 0.25 * max(p.cam_pos.w, 1e-4);
    let enc = sqrt(clamp(max(c_lin, vec3<f32>(0.0)) * k, vec3<f32>(0.0), vec3<f32>(1.0)));
    return vec4<f32>(enc, in.color.a);
}

@fragment
fn fs_overlay(in: VOut) -> @location(0) vec4<f32> {
    if in.shading >= 1.5 {
        return vec4<f32>(adorn_tonemap(in.color.rgb * in.color.rgb * p.cam_pos.w), in.color.a);
    }
    let n = normalize(in.normal);
    if in.shading >= 0.5 {
        let ndl = dot(n, p.sun_dir.xyz);
        let lit = in.color.rgb * (
            p.ambient.xyz
            + p.lamp0.xyz * max(ndl, 0.0)
            + p.lamp1.xyz * max(-ndl, 0.0)
        );
        return vec4<f32>(adorn_tonemap(lit * lit * p.cam_pos.w), in.color.a);
    }
    let ndl = max(dot(n, p.light_dir.xyz), 0.0);
    let shade = 0.55 + 0.45 * ndl;
    return vec4<f32>(in.color.rgb * shade, in.color.a);
}

struct OutlineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel_pos: vec3<f32>,
    @location(1) rel_center: vec4<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_outline(v: VIn) -> OutlineOut {
    // Inflate the proxy sphere slightly so oblique facets and the 1px outer AA fringe stay unclipped.
    let l = v.pos * (v.scale.xyz * 1.04);
    let origin = vec3<f32>(v.r0.w, v.r1.w, v.r2.w);
    let rel_center = origin - p.cam_pos.xyz;
    let rel = rel_center + (v.r0.xyz * l.x + v.r1.xyz * l.y + v.r2.xyz * l.z);
    var out: OutlineOut;
    out.clip = p.view_proj * vec4<f32>(rel, 1.0);
    out.rel_pos = rel;
    out.rel_center = vec4<f32>(rel_center, v.scale.x);
    out.color = v.color;
    return out;
}

fn outline_shell_coverage(in: OutlineOut) -> f32 {
    let r_out = in.rel_center.w;
    let r_in = max(0.0, r_out - 1.0);
    let oc = in.rel_pos - in.rel_center.xyz;
    let rd = normalize(in.rel_pos);
    let proj = dot(oc, rd);
    let d = sqrt(max(dot(oc, oc) - proj * proj, 0.0));
    let w = max(fwidth(d), 1e-4);
    let cov_out = clamp((r_out - d) / w + 0.5, 0.0, 1.0);
    let cov_in = select(1.0, clamp((d - r_in) / w + 0.5, 0.0, 1.0), r_in > 0.0);
    return cov_out * cov_in;
}

@fragment
fn fs_outline_scene(in: OutlineOut) -> @location(0) vec4<f32> {
    let cov = outline_shell_coverage(in);
    if cov <= 0.001 {
        discard;
    }
    // Outline spheres write unencoded color directly into the sqrt-encoded scene buffer.
    return vec4<f32>(in.color.rgb, in.color.a * cov);
}

@fragment
fn fs_outline_overlay(in: OutlineOut) -> @location(0) vec4<f32> {
    let cov = outline_shell_coverage(in);
    if cov <= 0.001 {
        discard;
    }
    let inv_exp = 1.0 / max(p.cam_pos.w, 1e-4);
    return vec4<f32>(adorn_tonemap(4.0 * in.color.rgb * in.color.rgb * inv_exp), in.color.a * cov);
}
