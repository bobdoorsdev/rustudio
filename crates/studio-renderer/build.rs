use std::{
    env, fs,
    path::{Path, PathBuf},
};

const BACKENDS: &[&str] = &["gles3", "vulkan", "metal", "dx12", "webgpu"];

fn collect_wgsl(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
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
            let bytes = fs::read(&path)
                .unwrap_or_else(|e| panic!("read shader {}: {e}", path.display()));
            let source = std::str::from_utf8(&bytes)
                .unwrap_or_else(|e| panic!("shader {} is not UTF-8: {e}", path.display()));

            // Parse every source at build time. Full semantic validation happens
            // when wgpu creates a module from the selected pack at runtime,
            // after renderer-specific constants and feature rewrites are applied.
            naga::front::wgsl::parse_str(source)
                .unwrap_or_else(|e| panic!("WGSL parse failed for {}: {}", path.display(), e.emit_to_string(source)));

            println!("cargo:rerun-if-changed={}", path.display());
            out.push((name, bytes));
        }
    }
}

fn put_u16(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(u16::try_from(value).expect("shader pack field exceeds u16")).to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(u32::try_from(value).expect("shader pack field exceeds u32")).to_le_bytes());
}

fn make_pack(backend: &str, shaders: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"STSHDR01");
    out.extend_from_slice(&1u16.to_le_bytes());
    let backend_bytes = backend.as_bytes();
    out.push(u8::try_from(backend_bytes.len()).expect("backend name too long"));
    put_u32(&mut out, shaders.len());
    out.extend_from_slice(backend_bytes);

    for (name, source) in shaders {
        put_u16(&mut out, name.len());
        put_u32(&mut out, source.len());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(source);
    }
    out
}

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let source_root = manifest.join("src");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=src");

    let mut shaders = Vec::new();
    collect_wgsl(&source_root, &source_root, &mut shaders);
    shaders.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(!shaders.is_empty(), "no WGSL shaders found under {}", source_root.display());

    for backend in BACKENDS {
        let path = out_dir.join(format!("shaders_{backend}.pack"));
        fs::write(&path, make_pack(backend, &shaders))
            .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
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
