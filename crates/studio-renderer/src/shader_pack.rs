//! Renderer-specific shader packs containing WGSL assets and backend compiler output.
//!
//! Runtime shader requests are resolved from the selected pack. Static modules
//! use the precompiled SPIR-V payload on Vulkan; dynamic/feature-specialized
//! sources remain WGSL and are compiled by wgpu after runtime transformations.

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

use egui_wgpu::wgpu;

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

const DEFAULT_BACKEND: u8 = VULKAN;

static ACTIVE_BACKEND: AtomicU8 = AtomicU8::new(DEFAULT_BACKEND);
static GLES3_SHADERS: OnceLock<HashMap<&'static str, ShaderAsset>> = OnceLock::new();
static VULKAN_SHADERS: OnceLock<HashMap<&'static str, ShaderAsset>> = OnceLock::new();
static METAL_SHADERS: OnceLock<HashMap<&'static str, ShaderAsset>> = OnceLock::new();
static DX12_SHADERS: OnceLock<HashMap<&'static str, ShaderAsset>> = OnceLock::new();
static WEBGPU_SHADERS: OnceLock<HashMap<&'static str, ShaderAsset>> = OnceLock::new();

struct ShaderAsset {
    source: &'static str,
    compiled: &'static [u8],
}

/// Select the pack matching the adapter actually chosen by wgpu.
pub(crate) fn select_backend(backend: wgpu::Backend) {
    let selected = match backend {
        wgpu::Backend::Gl => GLES3,
        wgpu::Backend::Vulkan => VULKAN,
        wgpu::Backend::Metal => METAL,
        wgpu::Backend::Dx12 => DX12,
        wgpu::Backend::BrowserWebGpu => WEBGPU,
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

fn decode(bytes: &'static [u8], expected_backend: &str) -> HashMap<&'static str, ShaderAsset> {
    assert!(bytes.starts_with(MAGIC), "invalid shader pack magic");
    let mut cursor = MAGIC.len();
    let version = read_u16(bytes, &mut cursor);
    assert_eq!(version, 2, "unsupported shader pack version {version}");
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
        let compiled_len = read_u32(bytes, &mut cursor) as usize;
        let name_end = cursor.checked_add(name_len).expect("shader pack offset overflow");
        let name = std::str::from_utf8(bytes.get(cursor..name_end).expect("truncated shader pack name"))
            .expect("shader pack name is not UTF-8");
        cursor = name_end;
        let source_end = cursor.checked_add(source_len).expect("shader pack offset overflow");
        let source = std::str::from_utf8(bytes.get(cursor..source_end).expect("truncated shader pack source"))
            .expect("shader pack source is not UTF-8");
        cursor = source_end;
        let compiled_end = cursor.checked_add(compiled_len).expect("shader pack offset overflow");
        let compiled = bytes.get(cursor..compiled_end).expect("truncated compiled shader payload");
        cursor = compiled_end;
        assert!(
            shaders.insert(name, ShaderAsset { source, compiled }).is_none(),
            "duplicate shader asset {name}"
        );
    }
    assert_eq!(cursor, bytes.len(), "unexpected trailing bytes in shader pack");
    shaders
}

fn active_pack() -> (&'static HashMap<&'static str, ShaderAsset>, u8) {
    match ACTIVE_BACKEND.load(Ordering::Acquire) {
        GLES3 => (GLES3_SHADERS.get_or_init(|| decode(PACK_GLES3, "gles3")), GLES3),
        VULKAN => (VULKAN_SHADERS.get_or_init(|| decode(PACK_VULKAN, "vulkan")), VULKAN),
        METAL => (METAL_SHADERS.get_or_init(|| decode(PACK_METAL, "metal")), METAL),
        DX12 => (DX12_SHADERS.get_or_init(|| decode(PACK_DX12, "dx12")), DX12),
        WEBGPU => (WEBGPU_SHADERS.get_or_init(|| decode(PACK_WEBGPU, "webgpu")), WEBGPU),
        _ => unreachable!("unknown shader backend"),
    }
}

/// Returns WGSL source from the active backend pack.
pub(crate) fn source(name: &str) -> &'static str {
    let (pack, _) = active_pack();
    pack.get(name).unwrap_or_else(|| panic!("shader {name:?} is missing from the active renderer pack")).source
}

/// Create a shader module from the active pack.
///
/// Vulkan uses the build-time SPIR-V payload for static WGSL modules. Other
/// backends and dynamically-composed shaders use the packed WGSL source.
pub(crate) fn module(device: &wgpu::Device, label: &'static str, name: &str) -> wgpu::ShaderModule {
    let (pack, backend) = active_pack();
    let asset = pack.get(name).unwrap_or_else(|| panic!("shader {name:?} is missing from the active renderer pack"));
    let source = if backend == VULKAN && asset.compiled.len() >= 4 && asset.compiled.len() % 4 == 0 {
        let words: Vec<u32> = asset.compiled.chunks_exact(4)
            .map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
            .collect();
        wgpu::ShaderSource::SpirV(Cow::Owned(words))
    } else if backend == GLES3 {
        // The GLES pack stores the full pipeline variant; apply the same
        // depth-texture / sampler lowering the live GL adapter requires.
        let source = crate::gpu_caps::shader_for(device, asset.source);
        wgpu::ShaderSource::Wgsl(Cow::Owned(source))
    } else {
        wgpu::ShaderSource::Wgsl(Cow::Borrowed(asset.source))
    };
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_renderer_pack_contains_core_sources_and_compiler_output() {
        for (bytes, backend) in [
            (PACK_GLES3, "gles3"),
            (PACK_VULKAN, "vulkan"),
            (PACK_METAL, "metal"),
            (PACK_DX12, "dx12"),
            (PACK_WEBGPU, "webgpu"),
        ] {
            let pack = decode(bytes, backend);
            for required in [
                "shader.wgsl",
                "postfx.wgsl",
                "ui_blur.wgsl",
                "compiled/forcefield_single.wgsl",
                "compiled/forcefield_msaa.wgsl",
                "compiled/postfx_depth_single.wgsl",
                "compiled/postfx_depth_msaa.wgsl",
                "compiled/world_gui_single_storage.wgsl",
                "compiled/world_gui_msaa_storage.wgsl",
                "compiled/world_gui_single_uniform.wgsl",
                "compiled/world_gui_msaa_uniform.wgsl",
                "compiled/sun_shadow_blur.wgsl",
                "compiled/lshadow_blur.wgsl",
                "compiled/viewport_vulkan.wgsl",
                "compiled/viewport_gles3.wgsl",
                "compiled/viewport_gles3_tight.wgsl",
                "compiled/clouds_vulkan.wgsl",
                "compiled/clouds_gles3.wgsl",
                "compiled/clouds_gles3_tight.wgsl",
            ] {
                let asset = pack.get(required).unwrap_or_else(|| panic!("{backend} pack is missing {required}"));
                assert!(
                    !asset.compiled.is_empty(),
                    "{backend} pack has no compiled payload for {required}"
                );
            }
        }
    }

    #[test]
    fn selected_pack_supplies_wgsl_source() {
        assert!(source("shader.wgsl").contains("@vertex"));
    }
}
