use std::{
    env, fs,
    path::{Path, PathBuf},
};

const BACKENDS: &[&str] = &["gles3", "vulkan", "metal", "dx12", "webgpu"];

#[derive(Clone)]
struct ShaderAsset {
    name: String,
    source: Vec<u8>,
}

fn read_shader(root: &Path, name: &str) -> String {
    let path = root.join(name);
    println!("cargo:rerun-if-changed={}", path.display());
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read shader {}: {e}", path.display()))
}

fn asset(name: impl Into<String>, source: String) -> ShaderAsset {
    ShaderAsset {
        name: name.into(),
        source: source.into_bytes(),
    }
}

fn collect_wgsl(root: &Path, dir: &Path, out: &mut Vec<ShaderAsset>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read shader directory {}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_wgsl(root, &path, out);
        } else if path.extension().is_some_and(|ext| ext == "wgsl") {
            let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            let source = fs::read(&path)
                .unwrap_or_else(|e| panic!("read shader {}: {e}", path.display()));
            println!("cargo:rerun-if-changed={}", path.display());
            out.push(ShaderAsset { name, source });
        }
    }
}

fn evsm_constants() -> String {
    use studio_server::mech as m;
    format!(
        "const EVSM_POS_EXP: f32 = {:?};\nconst EVSM_NEG_EXP: f32 = {:?};\nconst EVSM_SHADOW_BIAS: f32 = {:?};\nconst EVSM_BLEED_CUT: f32 = {:?};\n",
        m::EVSM_POS_EXP, m::EVSM_NEG_EXP, m::EVSM_SHADOW_BIAS, m::EVSM_BLEED_CUT
    )
}

fn fx_constants() -> String {
    let white = egui::epaint::WHITE_UV;
    format!(
        "const FX_VOXEL: f32 = {:?};\nconst FX_GRID_BORDER: f32 = {:?};\nconst FX_LOCAL_REACH: f32 = {:?};\nconst FX_LOCAL_SLOPE: f32 = {:?};\nconst FX_LIGHT_INTENSITY: f32 = {:?};\nconst FX_LIGHT_CAP: f32 = {:?};\nconst FX_LIGHT_TOWARD_CAMERA: f32 = {:?};\nconst FX_WHITE_UV = vec2<f32>({:?}, {:?});\n",
        studio_server::terrain::VOXEL,
        studio_server::mech::LIGHTGRID_BORDER,
        studio_server::mech::FX_LOCAL_REACH,
        studio_server::mech::FX_LOCAL_SLOPE,
        studio_server::mech::LIGHT_INTENSITY,
        studio_server::mech::FX_LIGHT_CAP,
        studio_server::mech::FX_LIGHT_TOWARD_CAMERA,
        white.x,
        white.y,
    )
}

fn viewport_shader_all(root: &Path) -> String {
    use studio_server::mech as m;
    let source = read_shader(root, "shader.wgsl");
    let grass = format!(
        "const GRASS_RADIUS: f32 = {:?};\nconst GRASS_FADE_LEN: f32 = {:?};\nconst GRASS_NEAR_RADIUS: f32 = {:?};\nconst GRASS_NEAR_FADE_LEN: f32 = {:?};\n",
        m::GRASS_RADIUS,
        m::GRASS_FADE_LEN,
        m::GRASS_NEAR_RADIUS,
        m::GRASS_NEAR_FADE_LEN
    );
    let [a, b, c, d, e] = m::TONE_CURVE;
    format!(
        "const SUN_DIST: f32 = {:?};\nconst HYBRID_LERP_SLOPE: f32 = {:?};\nconst TONE_A: f32 = {a:?};\nconst TONE_B: f32 = {b:?};\nconst TONE_C: f32 = {c:?};\nconst TONE_D: f32 = {d:?};\nconst TONE_E: f32 = {e:?};\nconst BLOOM_SIGMA_NARROW: f32 = {:?};\nconst BLOOM_SIGMA_WIDE: f32 = {:?};\nconst BLOOM_WIDE_SHARE: f32 = {:?};\nconst BLOOM_GAIN: f32 = {:?};\nconst BLOOM_MAX_RADIUS: i32 = {};\nconst ATMOS_BAND_DEG: f32 = {:?};\nconst ATMOS_BAND_POW: f32 = {:?};\nconst ATMOS_BAND_FLOOR: f32 = {:?};\nconst ENV_SPEC_LOD_SPAN: f32 = {:?};\nconst LIGHTGRID_BORDER: f32 = {:?};\nconst LIGHTOCC_DENSITY: f32 = {:?};\nconst LIGHTOCC_START_VOXELS: f32 = {:?};\nconst LIGHTOCC_LIGHT_SKIP_VOXELS: f32 = {:?};\nconst LIGHTOCC_MAX_STEPS: f32 = {:?};\nconst ATMOS_T_EPS: f32 = {:?};\nconst ATMOS_FOG_MIP: f32 = {:?};\nconst ATMOS_ENV_CUBE_LEVELS: f32 = {:?};\nconst ENV_SPEC_FADE: f32 = {:?};\nconst ENV_ROUGH_BASE: f32 = {:?};\nconst ENV_ROUGH_SCALE: f32 = {:?};\nconst ENV_SPEC_MIP_PER_ROUGHNESS: f32 = {:?};\nconst ENV_REFLECT_UP_GAIN: f32 = {:?};\nconst SSAO_DEPTH_SCALE: f32 = {:?};\nconst SSAO_DEPTH_MAX: f32 = {:?};\nconst SSAO_RADIUS_K: f32 = {:?};\nconst SSAO_RADIUS_MIN_TEXELS: f32 = {:?};\nconst SSAO_RADIUS_MAX_TEXELS: f32 = {:?};\nconst SSAO_SAMPLES: u32 = {}u;\nconst SSAO_DEPTH_GAIN: f32 = {:?};\nconst SSAO_BLUR_K: f32 = {:?};\nconst SSAO_BLUR_DEPTH: f32 = {:?};\nconst SSAO_BLUR_DEPTH_MIN: f32 = {:?};\nconst SSAO_BLUR_DEPTH_MAX: f32 = {:?};\nconst SSAO_UPSAMPLE_DEPTH: f32 = {:?};\nconst EVSM_POS_EXP: f32 = {:?};\nconst EVSM_NEG_EXP: f32 = {:?};\nconst EVSM_SHADOW_BIAS: f32 = {:?};\nconst EVSM_BLEED_CUT: f32 = {:?};\n{}",
        m::SUN_DIST,
        m::HYBRID_LERP_SLOPE,
        m::BLOOM_SIGMAS_PX[0],
        m::BLOOM_SIGMAS_PX[1],
        m::BLOOM_WIDE_SHARE,
        m::BLOOM_GAIN,
        m::BLOOM_MAX_RADIUS,
        m::ATMOS_BAND_DEG,
        m::ATMOS_BAND_POW,
        m::ATMOS_BAND_FLOOR,
        m::ENV_SPEC_LOD_SPAN,
        m::LIGHTGRID_BORDER,
        m::LIGHTOCC_DENSITY,
        m::LIGHTOCC_START_VOXELS,
        m::LIGHTOCC_LIGHT_SKIP_VOXELS,
        m::LIGHTOCC_MAX_STEPS,
        m::ATMOS_T_EPS,
        m::ATMOS_FOG_MIP,
        m::ATMOS_ENV_CUBE_LEVELS,
        m::ENV_SPEC_FADE,
        m::ENV_ROUGH_BASE,
        m::ENV_ROUGH_SCALE,
        m::ENV_SPEC_MIP_PER_ROUGHNESS,
        m::ENV_REFLECT_UP_GAIN,
        m::SSAO_DEPTH_SCALE,
        m::SSAO_DEPTH_MAX,
        m::SSAO_RADIUS_K,
        m::SSAO_RADIUS_MIN_TEXELS,
        m::SSAO_RADIUS_MAX_TEXELS,
        m::SSAO_SAMPLES,
        m::SSAO_DEPTH_GAIN,
        m::SSAO_BLUR_K,
        m::SSAO_BLUR_DEPTH,
        m::SSAO_BLUR_DEPTH_MIN,
        m::SSAO_BLUR_DEPTH_MAX,
        m::SSAO_UPSAMPLE_DEPTH,
        m::EVSM_POS_EXP,
        m::EVSM_NEG_EXP,
        m::EVSM_SHADOW_BIAS,
        m::EVSM_BLEED_CUT,
        format!(
            "const TERRAIN_CAPTURE_ID: bool = {};\nconst TERRAIN_CAPTURE_NO_AO: bool = {};\nconst DETILE_LEVELS: f32 = {:?};\nconst WANG_CELLS: f32 = {:?};\nconst MATERIAL_DIFFUSE_FADE_DEPTH: f32 = {:?};\nconst MATERIAL_LQ_DIFFUSE_CUTOFF: f32 = {:?};\nconst SHADOW_CASTER_MIN_ALPHA: f32 = {:?};\n{}",
            env::var_os("STUDIO_TERRAIN_CAPTURE_ID").is_some(),
            env::var_os("STUDIO_TERRAIN_CAPTURE_NO_AO").is_some(),
            m::DETILE_LEVELS,
            m::WANG_CELLS,
            m::MATERIAL_DIFFUSE_FADE_DEPTH,
            m::MATERIAL_LQ_DIFFUSE_CUTOFF,
            m::SHADOW_CASTER_MIN_ALPHA,
            format!("{grass}{source}")
        )
    )
}

/// Resolve shader.wgsl's compile-time binding selectors exactly as the runtime
/// does. The resulting WGSL is a real pipeline variant, not a source fragment.
fn select_bindings(
    src: &str,
    reduced: bool,
    tight: bool,
    storage_lights: bool,
    full_mat: bool,
    pixel_probe: bool,
) -> String {
    let mut out = String::with_capacity(src.len());
    let mut branch: Option<(bool, bool)> = None;
    for line in src.split_inclusive('\n') {
        match line.trim() {
            "//#if FULL_BINDINGS" => {
                assert!(branch.is_none(), "nested //#if");
                branch = Some((!reduced && !tight, true));
                continue;
            }
            "//#if STANDARD_BINDINGS" => {
                assert!(branch.is_none(), "nested //#if");
                branch = Some((!tight, true));
                continue;
            }
            "//#if STORAGE_LIGHTS" => {
                assert!(branch.is_none(), "nested //#if");
                branch = Some((storage_lights, true));
                continue;
            }
            "//#if FULL_MAT_PARAMS" => {
                assert!(branch.is_none(), "nested //#if");
                branch = Some((full_mat, true));
                continue;
            }
            "//#if PIXEL_PROBE" => {
                assert!(branch.is_none(), "nested //#if");
                branch = Some((pixel_probe, true));
                continue;
            }
            "//#else" => {
                let (flag, in_then) = branch.expect("//#else without //#if");
                assert!(in_then, "duplicate //#else");
                branch = Some((flag, false));
                continue;
            }
            "//#endif" => {
                assert!(branch.is_some(), "//#endif without //#if");
                branch = None;
                continue;
            }
            _ => {}
        }
        if branch.is_none_or(|(flag, in_then)| flag == in_then) {
            out.push_str(line);
        }
    }
    assert!(branch.is_none(), "unterminated //#if");
    out
}

fn add_runtime_variants(root: &Path, shaders: &mut Vec<ShaderAsset>) {
    let forcefield_depth_msaa = read_shader(root, "inline/forcefield__depth_msaa.wgsl");
    let forcefield_depth_single = read_shader(root, "inline/forcefield__depth_single.wgsl");
    let forcefield_body = read_shader(root, "inline/forcefield__shader_body.wgsl");
    shaders.push(asset(
        "compiled/forcefield_msaa.wgsl",
        format!("{forcefield_depth_msaa}\n{forcefield_body}"),
    ));
    shaders.push(asset(
        "compiled/forcefield_single.wgsl",
        format!("{forcefield_depth_single}\n{forcefield_body}"),
    ));

    let postfx = read_shader(root, "postfx.wgsl");
    let postfx_depth = read_shader(root, "postfx_depth.wgsl");
    shaders.push(asset(
        "compiled/postfx_depth_msaa.wgsl",
        format!("{postfx}\n{postfx_depth}"),
    ));
    shaders.push(asset(
        "compiled/postfx_depth_single.wgsl",
        format!("{postfx}\n{}", postfx_depth.replace("texture_depth_multisampled_2d", "texture_depth_2d")),
    ));

    let evsm = evsm_constants();
    shaders.push(asset(
        "compiled/sun_shadow_blur.wgsl",
        format!("{evsm}{}", read_shader(root, "inline/sun_shadow__blur_wgsl.wgsl")),
    ));
    shaders.push(asset(
        "compiled/lshadow_blur.wgsl",
        format!("{evsm}{}", read_shader(root, "inline/render__lshadow_blur_wgsl.wgsl")),
    ));

    let world_gui = read_shader(root, "inline/world_gui__shader.wgsl");
    let constants = format!("{evsm}{}", fx_constants());
    for (samples, storage) in [(1u32, true), (4, true), (1, false), (4, false)] {
        let mut source = world_gui.clone();
        if samples == 1 {
            source = source.replace("texture_depth_multisampled_2d", "texture_depth_2d");
        }
        if !storage {
            source = source
                .replace(
                    "@group(0) @binding(5) var<storage, read> lights: array<Light>;",
                    "@group(0) @binding(5) var<uniform> lights: array<Light, 64>;",
                )
                .replace(
                    "@group(0) @binding(6) var<storage, read> glass: array<Glass>;",
                    "@group(0) @binding(6) var<uniform> glass: array<Glass, 64>;",
                )
                .replace(
                    "@group(0) @binding(7) var<storage, read> glass_idx: array<u32>;",
                    "@group(0) @binding(7) var<uniform> glass_idx: array<vec4<u32>, 64>;",
                )
                .replace(
                    "@group(0) @binding(8) var<storage, read> places: array<Place>;",
                    "@group(0) @binding(8) var<uniform> places: array<Place, 128>;",
                )
                .replace("let n = u32(tone.amb.w);", "let n = min(u32(tone.amb.w), 64u);")
                .replace(
                    "let g = glass[glass_idx[list.x + i]];",
                    "let slot = list.x + i; if (slot >= 256u) { break; } let gi = glass_idx[slot >> 2u][slot & 3u]; if (gi >= 64u) { continue; } let g = glass[gi];",
                );
        }
        let name = format!(
            "compiled/world_gui_{}_{}.wgsl",
            if samples == 1 { "single" } else { "msaa" },
            if storage { "storage" } else { "uniform" }
        );
        shaders.push(asset(name, format!("{constants}{source}")));
    }

    let viewport_all = viewport_shader_all(root);
    let viewport_vulkan = select_bindings(&viewport_all, false, false, true, true, false);
    let viewport_webgpu = viewport_vulkan.clone();
    let viewport_gles3 = select_bindings(&viewport_all, true, false, false, false, false);
    let viewport_gles3_tight = select_bindings(&viewport_all, true, true, false, false, false);
    shaders.push(asset("compiled/viewport_vulkan.wgsl", viewport_vulkan.clone()));
    shaders.push(asset("compiled/viewport_webgpu.wgsl", viewport_webgpu));
    shaders.push(asset("compiled/viewport_gles3.wgsl", viewport_gles3.clone()));
    shaders.push(asset("compiled/viewport_gles3_tight.wgsl", viewport_gles3_tight.clone()));

    let clouds = read_shader(root, "clouds.wgsl");
    let cloud_depth = studio_server::mech::CLOUD_COMPOSITE_DEPTH;
    shaders.push(asset(
        "compiled/clouds_vulkan.wgsl",
        format!("{viewport_vulkan}\nconst CLOUD_COMPOSITE_DEPTH: f32 = {cloud_depth:?};\n{clouds}"),
    ));
    shaders.push(asset(
        "compiled/clouds_gles3.wgsl",
        format!("{viewport_gles3}\nconst CLOUD_COMPOSITE_DEPTH: f32 = {cloud_depth:?};\n{clouds}"),
    ));
    shaders.push(asset(
        "compiled/clouds_gles3_tight.wgsl",
        format!("{viewport_gles3_tight}\nconst CLOUD_COMPOSITE_DEPTH: f32 = {cloud_depth:?};\n{clouds}"),
    ));
}

/// Build-time equivalent of gpu_caps::depth_as_float: GLES has no WGSL depth
/// textureLoad lowering in Naga's GLSL writer, so represent depth as float and
/// extract the red/depth component from each load.
fn depth_as_float(source: &str) -> String {
    let mut names = Vec::<String>::new();
    for line in source.lines() {
        let line = line.trim_start();
        if !(line.contains(": texture_depth_2d")
            || line.contains(": texture_depth_multisampled_2d"))
        {
            continue;
        }
        let Some(var) = line.find("var") else { continue };
        let rest = &line[var + 3..];
        let rest = match rest.strip_prefix('<') {
            Some(r) => &r[r.find('>').map_or(0, |i| i + 1)..],
            None => rest,
        };
        let name = rest.trim_start()
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .next()
            .unwrap_or("");
        if !name.is_empty() {
            names.push(name.to_owned());
        }
    }
    let mut out = source
        .replace("texture_depth_multisampled_2d", "texture_multisampled_2d<f32>")
        .replace("texture_depth_2d", "texture_2d<f32>");
    for name in &names {
        let mut at = 0usize;
        while let Some(found) = out[at..].find("textureLoad(") {
            let open = at + found + "textureLoad(".len();
            let arg = out[open..].trim_start();
            let end = arg.find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(arg.len());
            if &arg[..end] != name {
                at = open;
                continue;
            }
            let mut nesting = 1usize;
            let mut close = None;
            for (offset, ch) in out[open..].char_indices() {
                match ch {
                    '(' => nesting += 1,
                    ')' => {
                        nesting -= 1;
                        if nesting == 0 {
                            close = Some(open + offset);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(close) = close else {
                panic!("unbalanced textureLoad for depth texture {name}");
            };
            if !out[close + 1..].starts_with(".x") {
                out.insert_str(close + 1, ".x");
            }
            at = close + 3;
        }
    }
    out
}

fn rewrite_texture_num_levels(source: String) -> String {
    source
        .replace(
            "f32(textureNumLevels(sky_tex))",
            "(floor(log2(max(f32(textureDimensions(sky_tex).x), 1.0))) + 1.0)",
        )
        .replace(
            "f32(textureNumLevels(indoor_tex))",
            "(floor(log2(max(f32(textureDimensions(indoor_tex).x), 1.0))) + 1.0)",
        )
}

fn gles3_shader(source: &str) -> String {
    rewrite_texture_num_levels(
        depth_as_float(source)
            // GLES shader modules use the runtime's default override values
            // when emitted as GLSL. Low-terrain pipeline variants stay in the
            // original WGSL and are specialized by wgpu at pipeline creation.
            .replace("override TERRAIN_LOW: bool = false;", "const TERRAIN_LOW: bool = false;")
            // GLES never advertises DEPTH_CLIP_CONTROL.
            .replace("override SHADOW_DEPTH_CLAMP: bool = false;", "const SHADOW_DEPTH_CLAMP: bool = false;")
            .replace("@invariant ", "")
            .replace(" @invariant", "")
            .replace("@invariant", "")
            .replace(", low_material_sampler,", ", studs_sampler,")
            .replace("texture_multisampled_2d<f32>", "texture_2d<f32>")
            .replace(", @builtin(sample_index) s: u32", "")
            .replace("vec2<i32>(p.xy), i32(s)", "vec2<i32>(p.xy), 0")
            .replace("textureLoad(ssao_depth_ms, pixel, i)", "textureLoad(ssao_depth_ms, pixel, 0)")
            .replace("textureLoad(ssao_depth_ms, p, sample)", "textureLoad(ssao_depth_ms, p, 0)"),
    )
}

/// Compile one complete WGSL module for the requested renderer backend.
/// Runtime-composed fragments are also emitted above as complete pipeline
/// variants, while the original fragments remain in the pack for diagnostics.
fn compile_backend(backend: &str, source: &str) -> Result<Vec<u8>, String> {
    // Naga's MSL writer currently rejects WGSL's invariant position marker.
    // Metal doesn't expose a matching MSL attribute; preserve the original
    // WGSL in the pack, but strip it from the MSL translation input only.
    let backend_source = match backend {
        "gles3" => gles3_shader(source),
        "metal" => source.replace("@invariant ", "").replace(" @invariant", "").replace("@invariant", ""),
        _ => source.to_owned(),
    };
    let parse_source = backend_source.as_str();
    let module = match naga::front::wgsl::parse_str(parse_source) {
        Ok(module) => module,
        Err(error) => return Err(format!("WGSL is a source fragment or invalid variant: {}", error.emit_to_string(parse_source))),
    };
    if module.entry_points.is_empty() {
        return Err("WGSL fragment has no entry points; see a compiled/* pipeline variant".into());
    }

    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map_err(|error| format!("WGSL validation failed: {error:?}"))?;

    // Offline backend writers need concrete values for WGSL pipeline overrides.
    // These are the shader's declared defaults; runtime pipelines that use
    // TERRAIN_LOW=true continue to specialize the packed WGSL through wgpu.
    let mut pipeline_constants = hashbrown::HashMap::new();
    for (name, value) in [
        ("TERRAIN_LOW", 0.0f64),
        ("SHADOW_DEPTH_CLAMP", 0.0f64),
    ] {
        // Each WGSL module has only the overrides it declares. Passing a
        // pipeline constant absent from that module is a Naga NotFound error.
        if parse_source.contains(&format!("override {name}")) {
            pipeline_constants.insert(name.to_owned(), value);
        }
    }
    let (module, info) = if pipeline_constants.is_empty() {
        (
            std::borrow::Cow::Borrowed(&module),
            std::borrow::Cow::Borrowed(&info),
        )
    } else {
        naga::back::pipeline_constants::process_overrides(
            &module,
            &info,
            None,
            &pipeline_constants,
        )
        .map_err(|error| format!("WGSL override specialization failed: {error:?}"))?
    };
    let module = module.as_ref();
    let info = info.as_ref();

    match backend {
        "vulkan" => {
            let words = naga::back::spv::write_vec(
                &module,
                &info,
                &naga::back::spv::Options::default(),
                None,
            )
            .map_err(|error| format!("SPIR-V compilation failed: {error:?}"))?;
            let mut bytes = Vec::with_capacity(words.len() * 4);
            for word in words {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            Ok(bytes)
        }
        "gles3" => {
            let options = naga::back::glsl::Options {
                version: naga::back::glsl::Version::new_gles(310),
                ..Default::default()
            };
            let mut bundle = String::new();
            for entry in &module.entry_points {
                let pipeline = naga::back::glsl::PipelineOptions {
                    shader_stage: entry.stage,
                    entry_point: entry.name.clone(),
                    multiview: None,
                };
                let mut output = String::new();
                let mut writer = naga::back::glsl::Writer::new(
                    &mut output,
                    &module,
                    &info,
                    &options,
                    &pipeline,
                    naga::proc::BoundsCheckPolicies::default(),
                )
                .map_err(|error| format!("GLSL ES 3.10 writer setup failed for {}: {error:?}", entry.name))?;
                writer.write()
                    .map_err(|error| format!("GLSL ES 3.10 compilation failed for {}: {error:?}", entry.name))?;
                bundle.push_str(&format!("// entry: {} {:?}\n", entry.name, entry.stage));
                bundle.push_str(&output);
                bundle.push('\n');
            }
            Ok(bundle.into_bytes())
        }
        "metal" => {
            let (output, _) = naga::back::msl::write_string(
                &module,
                &info,
                &naga::back::msl::Options::default(),
                &naga::back::msl::PipelineOptions::default(),
            )
            .map_err(|error| format!("Metal shader compilation failed: {error:?}"))?;
            Ok(output.into_bytes())
        }
        "dx12" => {
            let options = naga::back::hlsl::Options::default();
            let pipeline = naga::back::hlsl::PipelineOptions::default();
            let mut output = String::new();
            let mut writer = naga::back::hlsl::Writer::new(&mut output, &options, &pipeline);
            writer.write(&module, &info, None)
                .map_err(|error| format!("HLSL shader compilation failed: {error:?}"))?;
            Ok(output.into_bytes())
        }
        "webgpu" => Ok(source.as_bytes().to_vec()),
        _ => Err(format!("unknown shader backend {backend}")),
    }
}

fn put_u16(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(u16::try_from(value).expect("shader pack field exceeds u16")).to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(u32::try_from(value).expect("shader pack field exceeds u32")).to_le_bytes());
}

fn is_expected_fragment(name: &str) -> bool {
    matches!(
        name,
        "clouds.wgsl"
            | "shader.wgsl"
            | "postfx_depth.wgsl"
            | "inline/forcefield__depth_msaa.wgsl"
            | "inline/forcefield__depth_single.wgsl"
            | "inline/forcefield__shader_body.wgsl"
            | "inline/render__lshadow_blur_wgsl.wgsl"
            | "inline/sun_shadow__blur_wgsl.wgsl"
            | "inline/world_gui__shader.wgsl"
    )
}

fn make_pack(backend: &str, shaders: &[ShaderAsset]) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    out.extend_from_slice(b"STSHDR01");
    out.extend_from_slice(&2u16.to_le_bytes());
    let backend_bytes = backend.as_bytes();
    out.push(u8::try_from(backend_bytes.len()).expect("backend name too long"));
    put_u32(&mut out, shaders.len());
    out.extend_from_slice(backend_bytes);

    let mut compiled_count = 0;
    let mut missing = Vec::new();
    for shader in shaders {
        let source = std::str::from_utf8(&shader.source)
            .expect("collected WGSL source must be UTF-8");
        let compiled = match compile_backend(backend, source) {
            Ok(bytes) => {
                if !bytes.is_empty() {
                    compiled_count += 1;
                }
                bytes
            }
            Err(reason) => {
                if !is_expected_fragment(&shader.name) {
                    println!("cargo:warning={} [{}]: {}", shader.name, backend, reason);
                    missing.push(shader.name.clone());
                }
                Vec::new()
            }
        };
        put_u16(&mut out, shader.name.len());
        put_u32(&mut out, shader.source.len());
        put_u32(&mut out, compiled.len());
        out.extend_from_slice(shader.name.as_bytes());
        out.extend_from_slice(&shader.source);
        out.extend_from_slice(&compiled);
    }
    assert!(
        missing.is_empty(),
        "{backend} shader pack has uncompiled complete assets: {}",
        missing.join(", ")
    );
    (out, compiled_count)
}

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let source_root = manifest.join("src");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-env-changed=STUDIO_TERRAIN_CAPTURE_ID");
    println!("cargo:rerun-if-env-changed=STUDIO_TERRAIN_CAPTURE_NO_AO");

    let mut shaders = Vec::new();
    collect_wgsl(&source_root, &source_root, &mut shaders);
    add_runtime_variants(&source_root, &mut shaders);
    shaders.sort_by(|a, b| a.name.cmp(&b.name));
    assert!(!shaders.is_empty(), "no WGSL shaders found under {}", source_root.display());

    for backend in BACKENDS {
        let path = out_dir.join(format!("shaders_{backend}.pack"));
        let (pack, compiled_count) = make_pack(backend, &shaders);
        assert!(
            compiled_count > 0,
            "shader pack {backend} did not compile any complete WGSL modules"
        );
        fs::write(&path, pack)
            .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
        println!(
            "cargo:warning=Built shaders_{backend}.pack with {compiled_count}/{} compiled entries (including composed pipeline variants)",
            shaders.len()
        );
    }

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let default_backend = match (target_arch.as_str(), target_os.as_str()) {
        ("wasm32", _) => "webgpu",
        (_, "android") => "gles3",
        (_, "windows") => "dx12",
        (_, "macos" | "ios") => "metal",
        _ => "vulkan",
    };
    println!("cargo:rustc-env=STUDIO_SHADER_DEFAULT_BACKEND={default_backend}");
}
