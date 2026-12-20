//! Renderer-specific compiled shader asset packs.
//!
//! The build script parses every WGSL asset and writes a versioned pack for
//! each renderer backend. The selected pack is read here and its WGSL source
//! is passed to wgpu, which performs native backend code generation for the
//! active adapter. Runtime source lookups therefore never bypass the pack.

use std::{
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

const MAGIC: &[u8; 8] = b"STSHDR01";
const PACK_GLES3: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shaders_gles3.pack"));
const PACK_VULKAN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shaders_vulkan.pack"));
const PACK_METAL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shaders_metal.pack"));
const PACK_DX12: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shaders_dx12.pack"));
const PACK_WEBGPU: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shaders_webgpu.pack"));

const GLES3: u8 = 1;
const VULKAN: u8 = 2;
const METAL: u8 = 3;
const DX12: u8 = 4;
const WEBGPU: u8 = 5;

const DEFAULT_BACKEND: u8 = match env!("STUDIO_SHADER_DEFAULT_BACKEND") {
    "gles3" => GLES3,
    "vulkan" => VULKAN,
    "metal" => METAL,
    "dx12" => DX12,
    "webgpu" => WEBGPU,
    _ => VULKAN,
};

static ACTIVE_BACKEND: AtomicU8 = AtomicU8::new(DEFAULT_BACKEND);
static GLES3_SHADERS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
static VULKAN_SHADERS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
static METAL_SHADERS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
static DX12_SHADERS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
static WEBGPU_SHADERS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();

/// Select the pack matching the adapter actually chosen by wgpu.
pub(crate) fn select_backend(backend: egui_wgpu::wgpu::Backend) {
    let selected = match backend {
        egui_wgpu::wgpu::Backend::Gl => GLES3,
        egui_wgpu::wgpu::Backend::Vulkan => VULKAN,
        egui_wgpu::wgpu::Backend::Metal => METAL,
        egui_wgpu::wgpu::Backend::Dx12 => DX12,
        egui_wgpu::wgpu::Backend::BrowserWebGpu => WEBGPU,
        _ => DEFAULT_BACKEND,
    };
    ACTIVE_BACKEND.store(selected, Ordering::Release);
}

fn read_u16(bytes: &[u8], cursor: &mut usize) -> u16 {
    let end = cursor.checked_add(2).expect("shader pack offset overflow");
    let raw: [u8; 2] = bytes.get(*cursor..end).expect("truncated shader pack u16").try_into().unwrap();
    *cursor = end;
    u16::from_le_bytes(raw)
}

fn read_u32(bytes: &[u8], cursor: &mut usize) -> u32 {
    let end = cursor.checked_add(4).expect("shader pack offset overflow");
    let raw: [u8; 4] = bytes.get(*cursor..end).expect("truncated shader pack u32").try_into().unwrap();
    *cursor = end;
    u32::from_le_bytes(raw)
}

fn decode(bytes: &'static [u8], expected_backend: &str) -> HashMap<&'static str, &'static str> {
    assert!(bytes.starts_with(MAGIC), "invalid shader pack magic");
    let mut cursor = MAGIC.len();
    let version = read_u16(bytes, &mut cursor);
    assert_eq!(version, 1, "unsupported shader pack version {version}");
    let backend_len = *bytes.get(cursor).expect("truncated shader pack backend length") as usize;
    cursor += 1;
    let count = read_u32(bytes, &mut cursor) as usize;
    let backend_end = cursor.checked_add(backend_len).expect("shader pack offset overflow");
    let backend = std::str::from_utf8(bytes.get(cursor..backend_end).expect("truncated shader pack backend"))
        .expect("shader pack backend is not UTF-8");
    cursor = backend_end;
    assert_eq!(backend, expected_backend, "selected shader pack backend mismatch");

    let mut shaders = HashMap::with_capacity(count);
    for _ in 0..count {
        let name_len = read_u16(bytes, &mut cursor) as usize;
        let source_len = read_u32(bytes, &mut cursor) as usize;
        let name_end = cursor.checked_add(name_len).expect("shader pack offset overflow");
        let name = std::str::from_utf8(bytes.get(cursor..name_end).expect("truncated shader pack name"))
            .expect("shader pack name is not UTF-8");
        cursor = name_end;
        let source_end = cursor.checked_add(source_len).expect("shader pack offset overflow");
        let source = std::str::from_utf8(bytes.get(cursor..source_end).expect("truncated shader pack source"))
            .expect("shader pack source is not UTF-8");
        cursor = source_end;
        assert!(shaders.insert(name, source).is_none(), "duplicate shader asset {name}");
    }
    assert_eq!(cursor, bytes.len(), "unexpected trailing bytes in shader pack");
    shaders
}

/// Returns a WGSL asset from the active renderer pack.
///
/// wgpu consumes this packed source and generates the native SPIR-V, GLSL,
/// MSL, HLSL or WebGPU representation for the selected adapter.
pub(crate) fn source(name: &str) -> &'static str {
    let shaders = match ACTIVE_BACKEND.load(Ordering::Acquire) {
        GLES3 => GLES3_SHADERS.get_or_init(|| decode(PACK_GLES3, "gles3")),
        VULKAN => VULKAN_SHADERS.get_or_init(|| decode(PACK_VULKAN, "vulkan")),
        METAL => METAL_SHADERS.get_or_init(|| decode(PACK_METAL, "metal")),
        DX12 => DX12_SHADERS.get_or_init(|| decode(PACK_DX12, "dx12")),
        WEBGPU => WEBGPU_SHADERS.get_or_init(|| decode(PACK_WEBGPU, "webgpu")),
        _ => unreachable!("unknown shader backend"),
    };
    shaders.get(name).copied().unwrap_or_else(|| panic!("shader {name:?} is missing from the active renderer pack"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_renderer_pack_contains_core_shaders() {
        for (bytes, backend) in [
            (PACK_GLES3, "gles3"),
            (PACK_VULKAN, "vulkan"),
            (PACK_METAL, "metal"),
            (PACK_DX12, "dx12"),
            (PACK_WEBGPU, "webgpu"),
        ] {
            let pack = decode(bytes, backend);
            for required in ["shader.wgsl", "postfx.wgsl", "ui_blur.wgsl"] {
                assert!(pack.contains_key(required), "{backend} pack is missing {required}");
            }
        }
    }

    #[test]
    fn selected_pack_supplies_wgsl_source() {
        assert!(source("shader.wgsl").contains("@vertex"));
    }
}
