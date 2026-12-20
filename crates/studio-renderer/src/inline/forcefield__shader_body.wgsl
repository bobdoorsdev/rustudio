
struct Params {
    view_proj: mat4x4<f32>,
    cam_time: vec4<f32>,
    cam_right_near: vec4<f32>,
    cam_up: vec4<f32>,
};
@group(0) @binding(0) var<uniform> p: Params;

// Reverse-Z soft intersection fade against opaque scene depth (near / z_ndc).
// Returns 0 when occluded behind opaque geometry, smoothly fading from 0 to 1
// over `fade_studs` in front of scene surfaces.
fn scene_depth_fade(clip: vec4<f32>, fade_studs: f32) -> f32 {
    let px = vec2<i32>(clip.xy);
    let scene_d = sample_depth(px);
    if clip.z < scene_d {
        return 0.0;
    }
    if scene_d <= 1e-6 {
        return 1.0;
    }
    let near = max(p.cam_right_near.w, 1e-4);
    let z_frag = near / max(clip.z, 1e-6);
    let z_scene = near / scene_d;
    return clamp((z_scene - z_frag) / max(fade_studs, 1e-3), 0.0, 1.0);
}

fn ff_enc(c: vec3<f32>) -> vec3<f32> {
    let k = max(p.cam_up.w, 1e-4);
    return sqrt(clamp(max(c, vec3<f32>(0.0)) * k, vec3<f32>(0.0), vec3<f32>(1.0)));
}

// ------------------------------------------------ Layer 1: Fresnel energy shell

struct ShellVIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) center_radius: vec4<f32>,
    @location(3) phase_pad: vec4<f32>,
};

struct ShellVOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) local: vec3<f32>,
    @location(3) phase: f32,
};

@vertex
fn vs_shell(v: ShellVIn) -> ShellVOut {
    let t = p.cam_time.w;
    let phase = v.phase_pad.x;
    let breathe = 1.0 + 0.02 * sin(t * 2.6 + phase);
    let rel = (v.center_radius.xyz - p.cam_time.xyz) + v.pos * (v.center_radius.w * breathe);
    var out: ShellVOut;
    out.clip = p.view_proj * vec4<f32>(rel, 1.0);
    out.world = rel;
    out.normal = v.normal;
    out.local = v.pos;
    out.phase = phase;
    return out;
}

@fragment
fn fs_shell(in: ShellVOut) -> @location(0) vec4<f32> {
    let depth_fade = scene_depth_fade(in.clip, 0.95);
    if depth_fade <= 0.001 {
        discard;
    }
    let t = p.cam_time.w;
    let n = normalize(in.normal);
    let view_dir = normalize(-in.world);
    let ndv = clamp(dot(n, view_dir), 0.0, 1.0);

    // Smooth outer silhouette feather so the shell has a soft airy halo rim
    // rather than a hard geometric edge.
    let outer_fade = smoothstep(0.0, 0.38, ndv);
    let fresnel = pow(1.0 - ndv, 2.2) * outer_fade;
    let body = 0.08 * outer_fade;

    // Subtle animated energy ripples travelling over the bubble surface.
    let az = atan2(in.local.z, in.local.x);
    let wave_a = 0.5 + 0.5 * sin(in.local.y * 9.0 - t * 3.2 + in.phase);
    let wave_b = 0.5 + 0.5 * sin(az * 3.0 + in.local.y * 5.0 + t * 2.1 - in.phase);
    let pulse = 0.88 + 0.12 * sin(t * 3.1 + in.phase);
    let energy = (fresnel * 1.05 + body) * (0.88 + 0.16 * wave_a * wave_b) * pulse;

    // Calibrated linear HDR sky-cyan / electric-blue palette with faint rim lift.
    let deep_blue = vec3<f32>(0.018, 0.14, 0.62);
    let rim_cyan = vec3<f32>(0.18, 0.60, 1.08);
    let accent = vec3<f32>(0.22, 0.08, 0.28) * (wave_a * wave_b * fresnel * 0.22);
    let rgb = mix(deep_blue, rim_cyan, clamp(fresnel * 1.5, 0.0, 1.0)) * energy + accent;
    // Low alpha keeps premultiplied blending mostly additive over bright skies
    // while giving a rich translucent blue dome against dark backdrops.
    let alpha = clamp(energy * 0.28, 0.0, 0.32) * depth_fade;
    return vec4<f32>(ff_enc(rgb) * depth_fade, alpha);
}

// -------------------------------------------- Layer 2: Swirling vortex rings

struct VortexVIn {
    @location(0) pos: vec3<f32>,
    @location(1) ring: vec3<f32>,
    @location(2) center_radius: vec4<f32>,
    @location(3) phase_pad: vec4<f32>,
};

struct VortexVOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ring: vec3<f32>,
    @location(1) phase: f32,
};

@vertex
fn vs_vortex(v: VortexVIn) -> VortexVOut {
    let t = p.cam_time.w;
    let phase = v.phase_pad.x;
    let speed = 1.15 + v.ring.y * 0.35;
    let ang = t * speed + phase + v.ring.y * 2.094;
    let c = cos(ang);
    let s = sin(ang);
    let rot_pos = vec3<f32>(
        v.pos.x * c - v.pos.z * s,
        v.pos.y,
        v.pos.x * s + v.pos.z * c,
    );
    let rel = (v.center_radius.xyz - p.cam_time.xyz) + rot_pos * v.center_radius.w;
    var out: VortexVOut;
    out.clip = p.view_proj * vec4<f32>(rel, 1.0);
    out.ring = v.ring;
    out.phase = phase;
    return out;
}

@fragment
fn fs_vortex(in: VortexVOut) -> @location(0) vec4<f32> {
    let depth_fade = scene_depth_fade(in.clip, 0.45);
    if depth_fade <= 0.001 {
        discard;
    }
    let t = p.cam_time.w;
    let u_rad = in.ring.x;
    let ring_idx = in.ring.y;
    let phi = in.ring.z;

    // Soft radial envelope peaking in the middle of each ribbon.
    let rad_env = sin(clamp(u_rad, 0.0, 1.0) * 3.14159265);
    let rad_soft = rad_env * rad_env;

    // Fine concentric filaments + multi-arm spiral streaks orbiting around the center.
    let filaments = 0.35 + 0.65 * pow(0.5 + 0.5 * sin(u_rad * 18.849556 - t * 2.2 + ring_idx * 1.3), 2.5);
    let spiral_a = sin(phi * 3.0 + u_rad * 8.5 - t * 2.4 + ring_idx * 1.7 + in.phase);
    let spiral_b = sin(phi * 5.0 - u_rad * 6.5 - t * 3.8 + ring_idx * 2.9);
    let ribbon = pow(clamp(0.5 + 0.5 * spiral_a, 0.0, 1.0), 3.5) * filaments;
    let knot = pow(clamp(0.5 + 0.5 * (spiral_a * 0.6 + spiral_b * 0.4), 0.0, 1.0), 7.5) * filaments;

    let cyan_glow = vec3<f32>(0.16, 0.54, 0.96) * (rad_soft * (0.08 + 0.38 * ribbon));
    let bright_knot = vec3<f32>(0.92, 0.88, 1.08) * (rad_soft * knot * 0.68);
    let warm_glint = vec3<f32>(0.85, 0.32, 0.58) * (rad_soft * pow(clamp(0.5 - 0.5 * spiral_b, 0.0, 1.0), 6.0) * filaments * 0.28);

    let rgb = cyan_glow + bright_knot + warm_glint;
    let alpha = clamp((0.04 + 0.11 * ribbon) * rad_soft * depth_fade, 0.0, 0.18);
    return vec4<f32>(ff_enc(rgb) * depth_fade, alpha);
}

// ----------------------------------------- Layer 3: Rising 4-point star sparkles

struct SparkleVIn {
    @location(2) center_radius: vec4<f32>,
    @location(3) phase_pad: vec4<f32>,
};

struct SparkleVOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) fade_tint: vec2<f32>,
};

fn hash11(x: f32) -> f32 {
    return fract(sin(x * 127.1 + 311.7) * 43758.5453);
}

@vertex
fn vs_sparkle(
    @builtin(vertex_index) vid: u32,
    v: SparkleVIn,
) -> SparkleVOut {
    let star_idx = vid / 6u;
    let corner_idx = vid % 6u;
    var quad = vec2<f32>(-1.0, -1.0);
    if corner_idx == 1u { quad = vec2<f32>(1.0, -1.0); }
    else if corner_idx == 2u { quad = vec2<f32>(1.0, 1.0); }
    else if corner_idx == 3u { quad = vec2<f32>(-1.0, -1.0); }
    else if corner_idx == 4u { quad = vec2<f32>(1.0, 1.0); }
    else if corner_idx == 5u { quad = vec2<f32>(-1.0, 1.0); }

    let t = p.cam_time.w;
    let phase = v.phase_pad.x;
    let fi = f32(star_idx) + phase * 3.17;
    let h0 = hash11(fi + 1.0);
    let h1 = hash11(fi + 19.3);
    let h2 = hash11(fi + 47.7);
    let h3 = hash11(fi + 83.1);

    // Repeating rising lifecycle: drifts up from waist to crown and fades softly.
    let speed = 0.22 + 0.20 * h0;
    let life = fract(t * speed + h1);
    let life_fade = sin(life * 3.14159265);
    let twinkle = 0.65 + 0.35 * sin(t * (5.0 + 4.0 * h2) + fi * 6.28);

    let orbit_r = (0.28 + 0.56 * sqrt(h2)) * v.center_radius.w * (1.0 - 0.22 * life);
    let orbit_ang = h3 * 6.2831853 + t * (0.45 + 0.55 * h0);
    let y_local = mix(-0.42, 1.02, life) * v.center_radius.w;

    let star_rel = (v.center_radius.xyz - p.cam_time.xyz) + vec3<f32>(
        cos(orbit_ang) * orbit_r,
        y_local,
        sin(orbit_ang) * orbit_r,
    );
    let half_size = (0.14 + 0.14 * h3) * (v.center_radius.w / 4.2) * (0.65 + 0.35 * life_fade);
    let rel = star_rel
        + p.cam_right_near.xyz * (quad.x * half_size)
        + p.cam_up.xyz * (quad.y * half_size);

    var out: SparkleVOut;
    out.clip = p.view_proj * vec4<f32>(rel, 1.0);
    out.uv = quad;
    out.fade_tint = vec2<f32>(life_fade * twinkle, h0);
    return out;
}

@fragment
fn fs_sparkle(in: SparkleVOut) -> @location(0) vec4<f32> {
    let depth_fade = scene_depth_fade(in.clip, 0.25);
    if depth_fade <= 0.001 {
        discard;
    }
    let ax = abs(in.uv.x);
    let ay = abs(in.uv.y);
    let r = length(in.uv);
    // Crisp 4-point starburst SDF + bright circular core.
    let spike_h = exp(-ay * 9.5 - ax * 2.2);
    let spike_v = exp(-ax * 9.5 - ay * 2.2);
    let core = exp(-r * r * 14.0);
    let star = (core * 1.35 + (spike_h + spike_v) * 0.55) * smoothstep(1.0, 0.55, r);
    let intensity = star * in.fade_tint.x * depth_fade;
    if intensity <= 0.004 {
        discard;
    }
    // Pure white core with subtle cool-cyan or soft-pink outer tint.
    let tint = mix(vec3<f32>(0.78, 0.90, 1.15), vec3<f32>(1.15, 0.72, 0.88), in.fade_tint.y);
    let col = mix(tint, vec3<f32>(1.35, 1.35, 1.40), clamp(core, 0.0, 1.0));
    // Purely additive premultiplied output (alpha = 0).
    return vec4<f32>(ff_enc(col) * intensity, 0.0);
}
