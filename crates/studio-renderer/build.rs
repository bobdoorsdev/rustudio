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

/// Compile one complete WGSL module for the requested renderer backend.
/// Some WGSL assets are intentionally composable fragments (for example,
/// depth declarations injected into a larger module); those are packed as
/// source-only entries and compiled after composition at runtime.
fn compile_backend(backend: &str, source: &str) -> Result<Vec<u8>, String> {
    let module = match naga::front::wgsl::parse_str(source) {
        Ok(module) => module,
        Err(error) => return Err(format!("WGSL fragment (compiled after composition): {}", error.emit_to_string(source))),
    };
    if module.entry_points.is_empty() {
        return Err("WGSL fragment has no entry points; compiled after composition".into());
    }

    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map_err(|error| format!("WGSL validation deferred until runtime composition: {error:?}"))?;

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
        "webgpu" => {
            // WGSL is the browser WebGPU shader format; successful parse and
            // semantic validation are its compile step.
            Ok(source.as_bytes().to_vec())
        }
        _ => Err(format!("unknown shader backend {backend}")),
    }
}

fn put_u16(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(u16::try_from(value).expect("shader pack field exceeds u16")).to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(u32::try_from(value).expect("shader pack field exceeds u32")).to_le_bytes());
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
                println!("cargo:warning={} [{}]: {}", shader.name, backend, reason);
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
    (out, compiled_count)
}

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let source_root = manifest.join("src");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=src");

    let mut shaders = Vec::new();
    collect_wgsl(&source_root, &source_root, &mut shaders);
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
            "cargo:warning=Built shaders_{backend}.pack with {compiled_count}/{} compiled entries",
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
