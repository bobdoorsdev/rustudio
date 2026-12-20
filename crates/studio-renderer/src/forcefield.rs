//! `ForceField` instance visual (animated spawn-protection energy bubble).
//!
//! Draws a layered translucent energy shield around each visible `ForceField`
//! instance inside `Workspace`:
//! - Outer spherical Fresnel shell: soft glowing cyan-blue rim with gentle
//!   breathing oscillation, animated energy ripples, and smooth depth fade
//!   where the sphere meets scene geometry.
//! - Inner swirling horizontal energy vortex rings: rotating translucent bands
//!   with luminous cyan-white streaks and subtle warm-magenta highlights.
//! - Rising 4-point star sparkles: camera-aligned glowing starbursts drifting
//!   upward around the shielded object.
//!
//! Distinct from `Enum.Material.ForceField` on a `BasePart`: this pass renders
//! `ForceField` class instances (`Visible` defaults to `true`; when `Visible`
//! is `false`, nothing draws).

use std::sync::atomic::{AtomicU8, Ordering};

use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use glam::{Mat4, Vec3};
use rbx_dom_weak::types::{Ref, Variant};
use studio_server::doc::{self, Document};

use crate::scene::{vec3_of, xform_of};

/// Selects which visual renderer draws visible `ForceField` instances.
///
/// - [`ForceFieldStyle::Studio`] (default): authentic Roblox Studio particle-emitter
///   `ForceField` (`effects.rs` using `forcefield_glow_main.dds` and `forcefield_vortex_main.dds`).
/// - [`ForceFieldStyle::Enhanced`]: opt-in procedural Fresnel glass bubble + vortex
///   ribbons + star sparkles (`ForceFieldPass`), enabled by the optional
///   "Enhanced ForceField" addon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum ForceFieldStyle {
    #[default]
    Studio = 0,
    Enhanced = 1,
}

static FORCEFIELD_STYLE: AtomicU8 = AtomicU8::new(ForceFieldStyle::Studio as u8);

/// Returns the active `ForceField` visual style (lock-free, Desktop + Web).
#[inline]
pub fn style() -> ForceFieldStyle {
    match FORCEFIELD_STYLE.load(Ordering::Relaxed) {
        1 => ForceFieldStyle::Enhanced,
        _ => ForceFieldStyle::Studio,
    }
}

/// Switches the active `ForceField` visual style immediately.
#[inline]
pub fn set_style(s: ForceFieldStyle) {
    FORCEFIELD_STYLE.store(s as u8, Ordering::Relaxed);
}

/// Default shield radius in studs for a standard R6/R15 character rig,
/// measured from the visible bubble silhouette around a 5-stud character.
pub const DEFAULT_CHARACTER_RADIUS: f32 = 4.2;

/// Minimum shield radius in studs for a standalone `BasePart`.
pub const MIN_PART_RADIUS: f32 = 2.2;

/// Minimum shield radius in studs for a generic (non-character) `Model`.
pub const MIN_MODEL_RADIUS: f32 = 2.5;

/// Padding added outside a bounding sphere so the energy shell wraps cleanly.
pub const BOUNDS_PADDING: f32 = 0.85;

/// Maximum simultaneous `ForceField` bubbles drawn in a single frame.
pub const MAX_FORCEFIELDS: usize = 64;

/// Sphere mesh tessellation for the outer translucent shell.
const SHELL_LON_SEGS: u32 = 36;
const SHELL_LAT_SEGS: u32 = 20;

/// Annular ribbon tessellation for the inner swirling vortex rings.
const VORTEX_RADIAL_SEGS: u32 = 48;

/// Number of rising 4-point star sparkles per `ForceField` bubble.
const SPARKLES_PER_FIELD: u32 = 18;

/// One visible `ForceField` instance resolved to world-space sphere bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForceFieldDraw {
    pub center: Vec3,
    pub radius: f32,
    /// Per-instance animation phase offset (radians) so multiple bubbles do not
    /// pulse in lockstep.
    pub phase: f32,
}

/// Computes the world-space `(center, radius)` of a `ForceField` parented to
/// `parent` (`Model` or `BasePart`), or `None` when the parent has no drawable
/// geometry.
pub fn forcefield_bounds(d: &Document, parent: Ref) -> Option<(Vec3, f32)> {
    let class = d.class_of(parent)?;
    if doc::is_a(&class, "BasePart") {
        let xf = xform_of(d, parent)?;
        let size = vec3_of(d.prop(parent, "Size")).unwrap_or(Vec3::ONE).abs();
        let radius = (size.length() * 0.5 + BOUNDS_PADDING).max(MIN_PART_RADIUS);
        return Some((xf.pos, radius));
    }
    if class != "Model" {
        return None;
    }

    // Character models anchor the bubble on Torso (R6), then UpperTorso (R15),
    // then HumanoidRootPart. Check direct BasePart children in priority order.
    let children = d.dom.get_by_ref(parent)?.children();
    let find_anchor = |target: &str| -> Option<Vec3> {
        for &c in children {
            let inst = d.dom.get_by_ref(c)?;
            if inst.name == target && doc::is_a(&inst.class, "BasePart") {
                if let Some(xf) = xform_of(d, c) {
                    return Some(xf.pos);
                }
            }
        }
        None
    };
    let char_anchor = find_anchor("Torso")
        .or_else(|| find_anchor("UpperTorso"))
        .or_else(|| find_anchor("HumanoidRootPart"));

    // Compute world-space AABB across descendant BaseParts to size the bubble.
    let mut min_pt = Vec3::splat(f32::INFINITY);
    let mut max_pt = Vec3::splat(f32::NEG_INFINITY);
    let mut any_part = false;
    for desc in d.dom.descendants_of(parent) {
        if !doc::is_a(&desc.class, "BasePart") {
            continue;
        }
        let Some(xf) = xform_of(d, desc.referent()) else { continue };
        let half = vec3_of(d.prop(desc.referent(), "Size")).unwrap_or(Vec3::ONE).abs() * 0.5;
        let rx = xf.rot.x_axis.abs();
        let ry = xf.rot.y_axis.abs();
        let rz = xf.rot.z_axis.abs();
        let world_half = Vec3::new(
            rx.x * half.x + ry.x * half.y + rz.x * half.z,
            rx.y * half.x + ry.y * half.y + rz.y * half.z,
            rx.z * half.x + ry.z * half.y + rz.z * half.z,
        );
        min_pt = min_pt.min(xf.pos - world_half);
        max_pt = max_pt.max(xf.pos + world_half);
        any_part = true;
    }

    if let Some(anchor) = char_anchor {
        let radius = if any_part {
            let extent = (max_pt - min_pt).max(Vec3::ZERO);
            let max_axis = extent.max_element();
            if max_axis <= 7.0 {
                DEFAULT_CHARACTER_RADIUS
            } else {
                // Scale smoothly for oversized rigs while preserving standard size.
                DEFAULT_CHARACTER_RADIUS.max(extent.length() * 0.5 + BOUNDS_PADDING)
            }
        } else {
            DEFAULT_CHARACTER_RADIUS
        };
        return Some((anchor, radius));
    }

    if !any_part {
        return None;
    }
    let center = (min_pt + max_pt) * 0.5;
    let half_diag = (max_pt - min_pt).length() * 0.5;
    let radius = (half_diag + BOUNDS_PADDING).max(MIN_MODEL_RADIUS);
    Some((center, radius))
}

/// Deterministic phase angle in `[0, TAU)` derived from an instance `Ref`.
fn phase_for(r: Ref) -> f32 {
    use std::hash::{Hash, Hasher};
    let mut h = rustc_hash::FxHasher::default();
    r.hash(&mut h);
    let bits = h.finish();
    ((bits & 0xFFFF) as f32 / 65536.0) * std::f32::consts::TAU
}

/// Collects all visible `ForceField` draws from `refs` inside `Workspace`.
///
/// - `ForceField.Visible` defaults to `true`; `Visible = false` suppresses drawing.
/// - Instances outside `Workspace` or parented to non-drawable parents are skipped.
pub fn collect_forcefields(d: &Document, refs: &[Ref]) -> Vec<ForceFieldDraw> {
    let Some(ws) = d.workspace() else { return Vec::new() };
    let mut out = Vec::new();
    for &ff in refs {
        if !d.exists(ff) {
            continue;
        }
        if d.class_of(ff).as_deref() != Some("ForceField") {
            continue;
        }
        if !d.is_ancestor(ws, ff) {
            continue;
        }
        if matches!(d.prop(ff, "Visible"), Some(Variant::Bool(false))) {
            continue;
        }
        let Some(parent) = d.dom.get_by_ref(ff).map(|i| i.parent()) else {
            continue;
        };
        if parent.is_none() || parent == ws {
            continue;
        }
        let Some((center, radius)) = forcefield_bounds(d, parent) else {
            continue;
        };
        if !center.is_finite() || !radius.is_finite() || radius <= 0.0 {
            continue;
        }
        out.push(ForceFieldDraw { center, radius, phase: phase_for(ff) });
        if out.len() >= MAX_FORCEFIELDS {
            break;
        }
    }
    out
}

// ----------------------------------------------------------------- GPU pass

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShellVertex {
    pos: [f32; 3],
    normal: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct VortexVertex {
    pos: [f32; 3],
    /// x: radial fraction 0..1 (inner to outer), y: ring index 0..2, z: azimuth radians.
    ring: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ForceFieldInst {
    /// xyz: world center, w: radius (studs).
    center_radius: [f32; 4],
    /// x: per-instance phase (radians), yzw: reserved.
    phase_pad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    view_proj: [[f32; 4]; 4],
    /// xyz: camera world position, w: animation time (seconds).
    cam_time: [f32; 4],
    /// xyz: camera right unit vector, w: near clip distance (studs).
    cam_right_near: [f32; 4],
    /// xyz: camera up unit vector, w: reserved.
    cam_up: [f32; 4],
}

struct GpuMesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    indices: u32,
}

fn build_shell_mesh() -> (Vec<ShellVertex>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    for lat in 0..=SHELL_LAT_SEGS {
        let theta = (lat as f32 / SHELL_LAT_SEGS as f32) * std::f32::consts::PI;
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        for lon in 0..=SHELL_LON_SEGS {
            let phi = (lon as f32 / SHELL_LON_SEGS as f32) * std::f32::consts::TAU;
            let n = [sin_t * phi.cos(), cos_t, sin_t * phi.sin()];
            verts.push(ShellVertex { pos: n, normal: n });
        }
    }
    let stride = SHELL_LON_SEGS + 1;
    for lat in 0..SHELL_LAT_SEGS {
        for lon in 0..SHELL_LON_SEGS {
            let a = lat * stride + lon;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            idxs.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    (verts, idxs)
}

/// Three slightly tilted concentric annular ribbons inside the sphere for the
/// swirling energy vortex bands.
fn build_vortex_mesh() -> (Vec<VortexVertex>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    // (y_offset, inner_r, outer_r, tilt_x_rad, tilt_z_rad)
    let rings: [(f32, f32, f32, f32, f32); 3] = [
        (-0.24, 0.36, 0.84, 0.08, -0.06),
        (-0.04, 0.42, 0.88, -0.07, 0.09),
        (0.16, 0.34, 0.78, 0.06, 0.07),
    ];
    for (ring_i, &(y_off, r_in, r_out, tx, tz)) in rings.iter().enumerate() {
        let base = verts.len() as u32;
        let rot = glam::Mat3::from_euler(glam::EulerRot::XYZ, tx, 0.0, tz);
        for seg in 0..=VORTEX_RADIAL_SEGS {
            let phi = (seg as f32 / VORTEX_RADIAL_SEGS as f32) * std::f32::consts::TAU;
            let (s, c) = phi.sin_cos();
            let p_in = rot * Vec3::new(c * r_in, 0.0, s * r_in) + Vec3::Y * y_off;
            let p_out = rot * Vec3::new(c * r_out, 0.0, s * r_out) + Vec3::Y * y_off;
            verts.push(VortexVertex { pos: p_in.to_array(), ring: [0.0, ring_i as f32, phi] });
            verts.push(VortexVertex { pos: p_out.to_array(), ring: [1.0, ring_i as f32, phi] });
        }
        for seg in 0..VORTEX_RADIAL_SEGS {
            let i = base + seg * 2;
            idxs.extend_from_slice(&[i, i + 1, i + 2, i + 1, i + 3, i + 2]);
        }
    }
    (verts, idxs)
}

fn upload_mesh<V: Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    verts: &[V],
    idxs: &[u32],
) -> GpuMesh {
    let vb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: std::mem::size_of_val(verts) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&vb, 0, bytemuck::cast_slice(verts));
    let ib = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: std::mem::size_of_val(idxs) as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&ib, 0, bytemuck::cast_slice(idxs));
    GpuMesh { vb, ib, indices: idxs.len() as u32 }
}

fn forcefield_depth_msaa_source() -> &'static str { crate::shader_pack::source("inline/forcefield__depth_msaa.wgsl") }

fn forcefield_depth_single_source() -> &'static str { crate::shader_pack::source("inline/forcefield__depth_single.wgsl") }

fn forcefield_shader_body_source() -> &'static str { crate::shader_pack::source("inline/forcefield__shader_body.wgsl") }

/// Full WGSL shader source for `samples` (`> 1` uses multisampled depth).
pub fn shader_source(samples: u32) -> String {
    format!("{}{}", if samples > 1 { forcefield_depth_msaa_source() } else { forcefield_depth_single_source() }, forcefield_shader_body_source())
}

/// GPU render pass drawing `ForceField` instances into the scene HDR target.
pub struct ForceFieldPass {
    shell_pipe: wgpu::RenderPipeline,
    vortex_pipe: wgpu::RenderPipeline,
    sparkle_pipe: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    insts: wgpu::Buffer,
    inst_cap: usize,
    shell: GpuMesh,
    vortex: GpuMesh,
}

impl ForceFieldPass {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        hdr_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let src = crate::gpu_caps::shader_for(device, &shader_source(samples));
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("forcefield"),
            source: wgpu::ShaderSource::Wgsl(src.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("forcefield"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<Params>() as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: crate::gpu_caps::depth_sample_type(device),
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: samples > 1,
                    },
                    count: None,
                },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("forcefield"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });

        let inst_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ForceFieldInst>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4],
        };
        let premul_target = [Some(wgpu::ColorTargetState {
            format: hdr_format,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];

        let shell_vbuf = [
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<ShellVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
            }),
            Some(inst_layout.clone()),
        ];
        let shell_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("forcefield shell"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_shell"),
                compilation_options: Default::default(),
                buffers: &shell_vbuf,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_shell"),
                compilation_options: Default::default(),
                targets: &premul_target,
            }),
            multiview_mask: None,
            cache: crate::pipeline_cache::current(),
        });

        let vortex_vbuf = [
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<VortexVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
            }),
            Some(inst_layout.clone()),
        ];
        let vortex_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("forcefield vortex"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_vortex"),
                compilation_options: Default::default(),
                buffers: &vortex_vbuf,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_vortex"),
                compilation_options: Default::default(),
                targets: &premul_target,
            }),
            multiview_mask: None,
            cache: crate::pipeline_cache::current(),
        });

        let sparkle_vbuf = [Some(inst_layout)];
        let sparkle_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("forcefield sparkle"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_sparkle"),
                compilation_options: Default::default(),
                buffers: &sparkle_vbuf,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_sparkle"),
                compilation_options: Default::default(),
                targets: &premul_target,
            }),
            multiview_mask: None,
            cache: crate::pipeline_cache::current(),
        });

        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forcefield params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inst_cap = 16;
        let insts = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forcefield insts"),
            size: (inst_cap * std::mem::size_of::<ForceFieldInst>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (sv, si) = build_shell_mesh();
        let (vv, vi) = build_vortex_mesh();
        Self {
            shell_pipe,
            vortex_pipe,
            sparkle_pipe,
            layout,
            params,
            insts,
            inst_cap,
            shell: upload_mesh(device, queue, "forcefield shell", &sv, &si),
            vortex: upload_mesh(device, queue, "forcefield vortex", &vv, &vi),
        }
    }

    /// Encodes all visible `ForceField` bubbles into `hdr` on `encoder`,
    /// sorted far-to-near relative to `cam_pos`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        depth: &wgpu::TextureView,
        hdr: &wgpu::TextureView,
        view_proj: Mat4,
        cam_pos: Vec3,
        cam_right: Vec3,
        cam_up: Vec3,
        near: f32,
        time: f32,
        exposure: f32,
        list: &[ForceFieldDraw],
    ) {
        if list.is_empty() {
            return;
        }
        let mut sorted: Vec<ForceFieldDraw> = list.iter().copied().take(MAX_FORCEFIELDS).collect();
        // Far-to-near transparency sorting.
        sorted.sort_by(|a, b| {
            let da = (a.center - cam_pos).length_squared();
            let db = (b.center - cam_pos).length_squared();
            db.total_cmp(&da)
        });
        let inst_data: Vec<ForceFieldInst> = sorted
            .iter()
            .map(|f| ForceFieldInst {
                center_radius: [f.center.x, f.center.y, f.center.z, f.radius],
                phase_pad: [f.phase, 0.0, 0.0, 0.0],
            })
            .collect();

        if inst_data.len() > self.inst_cap {
            self.inst_cap = inst_data.len().next_power_of_two();
            self.insts = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("forcefield insts"),
                size: (self.inst_cap * std::mem::size_of::<ForceFieldInst>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        queue.write_buffer(&self.insts, 0, bytemuck::cast_slice(&inst_data));

        let params = Params {
            view_proj: view_proj.to_cols_array_2d(),
            cam_time: [cam_pos.x, cam_pos.y, cam_pos.z, time],
            cam_right_near: [cam_right.x, cam_right.y, cam_right.z, near],
            cam_up: [cam_up.x, cam_up.y, cam_up.z, 0.25 * exposure.max(1e-4)],
        };
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));

        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("forcefield"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) },
            ],
        });

        let count = inst_data.len() as u32;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forcefield"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &bg, &[]);

        // 1. Swirling inner vortex rings
        pass.set_pipeline(&self.vortex_pipe);
        pass.set_vertex_buffer(0, self.vortex.vb.slice(..));
        pass.set_vertex_buffer(1, self.insts.slice(..));
        pass.set_index_buffer(self.vortex.ib.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.vortex.indices, 0, 0..count);

        // 2. Outer translucent Fresnel bubble
        pass.set_pipeline(&self.shell_pipe);
        pass.set_vertex_buffer(0, self.shell.vb.slice(..));
        pass.set_vertex_buffer(1, self.insts.slice(..));
        pass.set_index_buffer(self.shell.ib.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.shell.indices, 0, 0..count);

        // 3. Rising 4-point star sparkles
        pass.set_pipeline(&self.sparkle_pipe);
        pass.set_vertex_buffer(0, self.insts.slice(..));
        pass.draw(0..(SPARKLES_PER_FIELD * 6), 0..count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbx_dom_weak::types::{CFrame, Matrix3, Vector3};
    use rbx_dom_weak::InstanceBuilder;

    fn cf(x: f32, y: f32, z: f32) -> Variant {
        Variant::CFrame(CFrame::new(Vector3::new(x, y, z), Matrix3::identity()))
    }

    fn v3(x: f32, y: f32, z: f32) -> Variant {
        Variant::Vector3(Vector3::new(x, y, z))
    }

    #[test]
    fn collect_forcefields_visibility_and_workspace_filtering() {
        let mut doc = Document::new_place();
        let ws = doc.workspace().unwrap();
        let rs = doc.find_child(doc.dom.root_ref(), "ReplicatedStorage").unwrap();

        // Visible by default (property omitted)
        let part_default = doc.dom.insert(
            ws,
            InstanceBuilder::new("Part")
                .with_name("PartDefault")
                .with_property("CFrame", cf(10.0, 4.0, 0.0))
                .with_property("Size", v3(2.0, 2.0, 2.0)),
        );
        let ff_default = doc.dom.insert(part_default, InstanceBuilder::new("ForceField"));

        // Explicitly Visible = false -> suppressed
        let part_hidden = doc.dom.insert(
            ws,
            InstanceBuilder::new("Part")
                .with_name("PartHidden")
                .with_property("CFrame", cf(20.0, 4.0, 0.0))
                .with_property("Size", v3(2.0, 2.0, 2.0)),
        );
        let ff_hidden = doc.dom.insert(
            part_hidden,
            InstanceBuilder::new("ForceField").with_property("Visible", false),
        );

        // Outside Workspace (in ReplicatedStorage) -> suppressed
        let part_rs = doc.dom.insert(
            rs,
            InstanceBuilder::new("Part")
                .with_name("PartRS")
                .with_property("CFrame", cf(30.0, 4.0, 0.0))
                .with_property("Size", v3(2.0, 2.0, 2.0)),
        );
        let ff_rs = doc.dom.insert(part_rs, InstanceBuilder::new("ForceField"));

        // Directly under Workspace -> suppressed
        let ff_ws = doc.dom.insert(ws, InstanceBuilder::new("ForceField"));

        let draws = collect_forcefields(&doc, &[ff_default, ff_hidden, ff_rs, ff_ws]);
        assert_eq!(draws.len(), 1);
        assert_eq!(draws[0].center, Vec3::new(10.0, 4.0, 0.0));

        // Toggling Visible from false -> true enables it live.
        doc.dom
            .get_by_ref_mut(ff_hidden)
            .unwrap()
            .properties
            .insert(rbx_dom_weak::ustr("Visible"), Variant::Bool(true));
        let draws2 = collect_forcefields(&doc, &[ff_default, ff_hidden, ff_rs, ff_ws]);
        assert_eq!(draws2.len(), 2);
    }

    #[test]
    fn bounding_sphere_sizing_for_model_vs_basepart() {
        let mut doc = Document::new_place();
        let ws = doc.workspace().unwrap();

        // 1. Standalone small vs tall BasePart
        let small = doc.dom.insert(
            ws,
            InstanceBuilder::new("Part")
                .with_property("CFrame", cf(0.0, 2.0, 0.0))
                .with_property("Size", v3(2.0, 2.0, 2.0)),
        );
        let tall = doc.dom.insert(
            ws,
            InstanceBuilder::new("Part")
                .with_property("CFrame", cf(0.0, 6.0, 0.0))
                .with_property("Size", v3(4.0, 10.0, 2.0)),
        );
        let (sc, sr) = forcefield_bounds(&doc, small).unwrap();
        let (tc, tr) = forcefield_bounds(&doc, tall).unwrap();
        assert_eq!(sc, Vec3::new(0.0, 2.0, 0.0));
        assert_eq!(tc, Vec3::new(0.0, 6.0, 0.0));
        assert!(sr >= MIN_PART_RADIUS);
        assert!(tr > sr, "taller BasePart must produce a larger bounding sphere ({tr} vs {sr})");

        // 2. R6 character Model: Torso takes anchor priority over HumanoidRootPart,
        //    and standard 5-stud character uses DEFAULT_CHARACTER_RADIUS.
        let r6 = doc.dom.insert(ws, InstanceBuilder::new("Model").with_name("R6"));
        doc.dom.insert(
            r6,
            InstanceBuilder::new("Part")
                .with_name("HumanoidRootPart")
                .with_property("CFrame", cf(-5.0, 3.0, 0.0))
                .with_property("Size", v3(2.0, 2.0, 1.0)),
        );
        doc.dom.insert(
            r6,
            InstanceBuilder::new("Part")
                .with_name("Torso")
                .with_property("CFrame", cf(5.0, 3.0, 0.0))
                .with_property("Size", v3(2.0, 2.0, 1.0)),
        );
        let (rc, rr) = forcefield_bounds(&doc, r6).unwrap();
        assert_eq!(rc, Vec3::new(5.0, 3.0, 0.0), "Torso takes priority over HumanoidRootPart");
        assert!(rr >= DEFAULT_CHARACTER_RADIUS);

        // 3. R15 character Model (UpperTorso, no Torso)
        let r15 = doc.dom.insert(ws, InstanceBuilder::new("Model").with_name("R15"));
        doc.dom.insert(
            r15,
            InstanceBuilder::new("Part")
                .with_name("UpperTorso")
                .with_property("CFrame", cf(12.0, 3.5, 0.0))
                .with_property("Size", v3(2.0, 1.6, 1.0)),
        );
        doc.dom.insert(
            r15,
            InstanceBuilder::new("Part")
                .with_name("Head")
                .with_property("CFrame", cf(12.0, 5.0, 0.0))
                .with_property("Size", v3(1.2, 1.2, 1.2)),
        );
        let (c15, r15_rad) = forcefield_bounds(&doc, r15).unwrap();
        assert_eq!(c15, Vec3::new(12.0, 3.5, 0.0));
        assert!((r15_rad - DEFAULT_CHARACTER_RADIUS).abs() < 1e-4);

        // 4. Generic Model (no Torso/UpperTorso/HRP) wraps its descendant AABB.
        let generic = doc.dom.insert(ws, InstanceBuilder::new("Model").with_name("Crate"));
        doc.dom.insert(
            generic,
            InstanceBuilder::new("Part")
                .with_property("CFrame", cf(-10.0, 2.0, 0.0))
                .with_property("Size", v3(4.0, 4.0, 4.0)),
        );
        doc.dom.insert(
            generic,
            InstanceBuilder::new("Part")
                .with_property("CFrame", cf(-2.0, 2.0, 0.0))
                .with_property("Size", v3(4.0, 4.0, 4.0)),
        );
        let (gc, gr) = forcefield_bounds(&doc, generic).unwrap();
        assert_eq!(gc, Vec3::new(-6.0, 2.0, 0.0));
        assert!(gr > 6.0, "multi-part Model sphere must enclose both parts (got {gr})");

        // 5. Empty Model returns None.
        let empty = doc.dom.insert(ws, InstanceBuilder::new("Model").with_name("Empty"));
        assert!(forcefield_bounds(&doc, empty).is_none());
    }

    #[test]
    fn shader_validates_for_vulkan_dx12_and_opengl() {
        // Validate both single-sample and MSAA WGSL variants, plus the OpenGL
        // float-depth rewrite (`gpu_caps::gl_shader`), through naga's validator
        // and SPIR-V (Vulkan), HLSL (DX12), and GLSL (OpenGL) backends.
        let variants = [
            ("single", shader_source(1), false),
            ("msaa4", shader_source(4), false),
            ("gl", crate::gpu_caps::gl_shader(&shader_source(1)), true),
        ];
        for (label, src, is_gl) in variants {
            if is_gl {
                assert!(!src.contains("texture_depth_"), "gl_shader left depth texture in {label}");
            }
            let module = wgpu::naga::front::wgsl::parse_str(&src)
                .unwrap_or_else(|e| panic!("WGSL parse failed for {label}: {}", e.emit_to_string(&src)));
            let info = wgpu::naga::valid::Validator::new(
                wgpu::naga::valid::ValidationFlags::all(),
                wgpu::naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("WGSL validation failed for {label}: {e:?}"));
            let _ = &info;

            // wgpu only enables naga's SPIR-V / HLSL / GLSL backends on
            // Linux and Windows (macOS compiles only the Metal backend).
            #[cfg(any(windows, target_os = "linux"))]
            {
                // Vulkan (SPIR-V)
                if !is_gl {
                    wgpu::naga::back::spv::write_vec(
                        &module,
                        &info,
                        &wgpu::naga::back::spv::Options::default(),
                        None,
                    )
                    .unwrap_or_else(|e| panic!("SPIR-V codegen failed for {label}: {e:?}"));

                    // DX12 (HLSL)
                    let mut hlsl = String::new();
                    wgpu::naga::back::hlsl::Writer::new(
                        &mut hlsl,
                        &wgpu::naga::back::hlsl::Options::default(),
                        &wgpu::naga::back::hlsl::PipelineOptions::default(),
                    )
                    .write(&module, &info, None)
                    .unwrap_or_else(|e| panic!("HLSL codegen failed for {label}: {e:?}"));
                    assert!(!hlsl.is_empty());
                }

                // OpenGL (GLSL ES 3.00 / desktop GL) for all 6 entry points
                if is_gl {
                    for (stage, ep) in [
                        (wgpu::naga::ShaderStage::Vertex, "vs_shell"),
                        (wgpu::naga::ShaderStage::Fragment, "fs_shell"),
                        (wgpu::naga::ShaderStage::Vertex, "vs_vortex"),
                        (wgpu::naga::ShaderStage::Fragment, "fs_vortex"),
                        (wgpu::naga::ShaderStage::Vertex, "vs_sparkle"),
                        (wgpu::naga::ShaderStage::Fragment, "fs_sparkle"),
                    ] {
                        let mut glsl = String::new();
                        let opts = wgpu::naga::back::glsl::Options {
                            version: wgpu::naga::back::glsl::Version::new_gles(300),
                            ..Default::default()
                        };
                        let pipe = wgpu::naga::back::glsl::PipelineOptions {
                            shader_stage: stage,
                            entry_point: ep.to_string(),
                            multiview: None,
                        };
                        let mut writer = wgpu::naga::back::glsl::Writer::new(
                            &mut glsl,
                            &module,
                            &info,
                            &opts,
                            &pipe,
                            wgpu::naga::proc::BoundsCheckPolicies::default(),
                        )
                        .unwrap_or_else(|e| {
                            panic!("GLSL writer init failed for {label}/{ep}: {e:?}")
                        });
                        writer.write().unwrap_or_else(|e| {
                            panic!("GLSL codegen failed for {label}/{ep}: {e:?}")
                        });
                        assert!(!glsl.is_empty());
                    }
                }
            }
        }
    }
}
