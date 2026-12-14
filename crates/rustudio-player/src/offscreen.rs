//! `--headless` / `--no-render`: run the app with no window, no compositor
//! and no display server (no gamescope or Xvfb wrapper).
//!
//! `--headless` makes a wgpu device without a surface and paints each egui
//! frame into an offscreen Rgba8Unorm texture the size of `--window WxH`;
//! `ViewportCommand::Screenshot` reads that texture back and answers with an
//! `Event::Screenshot` the next frame, as eframe does for a window, so the
//! harness (--shots, --screenshot) is the same code. `--no-render` makes no
//! device at all: simulation, scripts, physics and audio state run, egui
//! lays the frame out, nothing is drawn, and screenshots come back empty
//! (the harness writes no picture, only the log and frame times).
//!
//! Frames are paced at 60 Hz (a display's vsync, which a windowed test run
//! gets from gamescope), or at `RUSTUDIO_HEADLESS_HZ`, except under --bench
//! without it, which measures unpaced.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_wgpu::wgpu;

pub struct Options {
    pub size: [u32; 2],
    pub render: bool,
    pub paced: bool,
}

/// The wgpu device as eframe would make it (rustudio's limits and
/// features: main.rs), without a surface.
fn render_state(config: &egui_wgpu::WgpuConfiguration) -> Result<egui_wgpu::RenderState, String> {
    pollster::block_on(async {
        let instance = config.wgpu_setup.new_instance().await;
        egui_wgpu::RenderState::create(config, &instance, None, egui_wgpu::RendererOptions::default())
            .await
            .map_err(|e| e.to_string())
    })
}

struct Target {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

fn target(rs: &egui_wgpu::RenderState, size: [u32; 2]) -> Target {
    let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen frame"),
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: rs.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    Target { texture, view }
}

/// The frame's pixels (the same conversion as egui_wgpu's window capture).
fn read_back(rs: &egui_wgpu::RenderState, t: &Target, size: [u32; 2]) -> egui::ColorImage {
    let [w, h] = size;
    let row = (w * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = rs.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("offscreen readback"),
        size: (row * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = rs.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        t.texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    rs.queue.submit([enc.finish()]);
    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = rs.device.poll(wgpu::PollType::wait_indefinitely());
    if !matches!(rx.recv(), Ok(Ok(()))) {
        return egui::ColorImage::new([0, 0], Vec::new());
    }
    let order = match rs.target_format {
        wgpu::TextureFormat::Bgra8Unorm => [2, 1, 0, 3],
        _ => [0, 1, 2, 3],
    };
    let Ok(data) = slice.get_mapped_range() else {
        return egui::ColorImage::new([0, 0], Vec::new());
    };
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h as usize {
        let r = &data[y * row as usize..][..w as usize * 4];
        for p in r.chunks_exact(4) {
            pixels.push(egui::Color32::from_rgba_premultiplied(p[order[0]], p[order[1]], p[order[2]], p[order[3]]));
        }
    }
    drop(data);
    buffer.unmap();
    egui::ColorImage::new([w as usize, h as usize], pixels)
}

/// Runs the app until it asks to close; returns the exit code.
pub fn run<A: eframe::App>(
    config: egui_wgpu::WgpuConfiguration,
    opts: Options,
    make: impl FnOnce(&egui::Context, Option<egui_wgpu::RenderState>) -> A,
    mut draw: impl FnMut(&mut A, &mut egui::Ui),
) -> i32 {
    let ctx = egui::Context::default();
    let rs = if opts.render {
        match render_state(&config) {
            Ok(rs) => Some(rs),
            Err(e) => {
                eprintln!("--headless: no GPU device without a window: {e}");
                return 1;
            }
        }
    } else {
        None
    };
    let atlas_device_limit = rs.as_ref().map(|rs| rs.device.limits().max_texture_dimension_2d as usize);
    let mut font_limit = None;
    let size = [opts.size[0].max(1), opts.size[1].max(1)];
    let frame = rs.as_ref().map(|rs| target(rs, size));
    let mut app = make(&ctx, rs.clone());
    let start = Instant::now();
    // RUSTUDIO_HEADLESS_HZ: another display rate (a 144 Hz monitor's vsync).
    let hz = std::env::var("RUSTUDIO_HEADLESS_HZ")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|hz| hz.is_finite() && *hz > 1e-6)
        .unwrap_or(60.0);
    let period = Duration::from_secs_f64(1.0 / hz);
    let mut next = Instant::now();
    let mut events: Vec<egui::Event> = vec![egui::Event::WindowFocused(true)];
    loop {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(size[0] as f32, size[1] as f32),
            )),
            time: Some(start.elapsed().as_secs_f64()),
            predicted_dt: period.as_secs_f32(),
            max_texture_side: font_limit,
            focused: true,
            events: std::mem::take(&mut events),
            ..Default::default()
        };
        {
            let v = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
            v.native_pixels_per_point = Some(1.0);
            v.focused = Some(true);
            v.inner_rect = raw.screen_rect;
            v.outer_rect = raw.screen_rect;
            v.monitor_size = Some(egui::vec2(size[0] as f32, size[1] as f32));
        }
        app.raw_input_hook(&ctx, &mut raw);
        let mut out = ctx.run_ui(raw, |ui| {
            draw(&mut app, ui);
            // RawInput defaults to a 2048 atlas offscreen. Keep its packing
            // for small scenes, but grow to the device limit when epaint
            // would otherwise discard the full atlas and start over.
            if font_limit.is_none() {
                if let Some(limit) = atlas_device_limit {
                    if ctx.fonts(|fonts| {
                        fonts.options().max_texture_side < limit && fonts.font_atlas_fill_ratio() > 0.8
                    }) {
                        font_limit = Some(limit);
                    }
                }
            }
        });
        // (epaint's debug builds assert that a TexturesDelta was handled
        // before it is dropped: applied below where there is a GPU, and
        // there is nothing to apply it to without one)
        let mut textures_delta = std::mem::take(&mut out.textures_delta);
        let mut close = false;
        let mut shots = Vec::new();
        for (_, v) in out.viewport_output.iter() {
            for c in &v.commands {
                match c {
                    egui::ViewportCommand::Close => close = true,
                    egui::ViewportCommand::Screenshot(data) => shots.push(data.clone()),
                    _ => {}
                }
            }
        }
        let ppp = out.pixels_per_point;
        if let (Some(rs), Some(t)) = (rs.as_ref(), frame.as_ref()) {
            let jobs = ctx.tessellate(out.shapes, ppp);
            let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size, pixels_per_point: ppp };
            // (egui shows the viewport texture the frame drew: its commands
            // are submitted first)
            rustudio_render::render_thread::wait();
            let encode = rustudio_core::bench::scope("offscreen_egui_encode");
            let mut renderer = rs.renderer.write();
            for (id, deltas) in &textures_delta.set {
                for delta in deltas {
                    renderer.update_texture(&rs.device, &rs.queue, *id, delta);
                }
            }
            let mut enc = rs.device.create_command_encoder(&Default::default());
            let extra = renderer.update_buffers(&rs.device, &rs.queue, &mut enc, &jobs, &screen);
            {
                let pass = wgpu::RenderPassDescriptor {
                    label: Some("offscreen egui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &t.view,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                };
                renderer.render_to_texture(&rs.device, &mut enc, &t.texture, pass, &jobs, &screen);
            }
            let commands = enc.finish();
            drop(encode);
            {
                let _submit = rustudio_core::bench::scope("offscreen_egui_submit");
                rustudio_render::gpu_timing::submit_finished(&rs.device, &rs.queue, "gpu: egui (offscreen)", extra.into_iter().chain([commands]));
            }
            for id in &textures_delta.free {
                renderer.free_texture(id);
            }
            drop(renderer);
            if !shots.is_empty() {
                let image = Arc::new(read_back(rs, t, size));
                for user_data in shots {
                    events.push(egui::Event::Screenshot {
                        viewport_id: egui::ViewportId::ROOT,
                        user_data,
                        image: image.clone(),
                    });
                }
            } else {
                // Wall time waiting for this submission, including driver
                // callbacks and queue contention. GPU timestamps measure a
                // different interval and must not be added to this one.
                let _wait = rustudio_core::bench::scope("offscreen_gpu_wait");
                let _ = rs.device.poll(wgpu::PollType::wait_indefinitely());
            }
        } else {
            // No GPU: the harness gets an empty picture (it writes none).
            for user_data in shots {
                events.push(egui::Event::Screenshot {
                    viewport_id: egui::ViewportId::ROOT,
                    user_data,
                    image: Arc::new(egui::ColorImage::new([0, 0], Vec::new())),
                });
            }
        }
        textures_delta.clear();
        if close {
            app.on_exit();
            return 0;
        }
        if opts.paced {
            // RunService:setThrottleFramerateEnabled(true): at most APP_THROTTLE_FPS.
            let step = if rustudio_engine::runtime::THROTTLE_FRAMERATE.load(std::sync::atomic::Ordering::Relaxed) {
                period.max(Duration::from_secs_f32(1.0 / rustudio_core::mech::APP_THROTTLE_FPS))
            } else {
                period
            };
            next += step;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else if now - next > step * 4 {
                // (fell behind: don't run a burst of catch-up frames)
                next = now;
            }
        }
    }
}

/// The interactive window presents in mailbox mode (Settings > Rendering >
/// Performance > Presentation, `RUSTUDIO_PERF_PRESENT=fifo` forces Fifo).
pub fn interactive_mailbox() -> bool {
    rustudio_core::rustudio_settings::performance_value("present") != "fifo"
}

pub fn wgpu_options(bench_mode: bool) -> egui_wgpu::WgpuConfiguration {
    wgpu_options_for_graphics_mode(bench_mode, 1)
}

/// Whether this target can initialize the requested WGPU backend.
/// 1 = platform Automatic; 4 = OpenGL; 5 = Metal; 6 = Vulkan.
pub fn graphics_mode_supported(mode: u32) -> bool {
    match mode {
        1 => true,
        2 | 9 => false,
        4 => !cfg!(target_os = "ios"),
        5 => cfg!(any(target_os = "macos", target_os = "ios")),
        6 => !cfg!(any(target_os = "ios", target_arch = "wasm32")),
        _ => false,
    }
}

/// Explains why an enum value is not selectable on this target.
pub fn graphics_mode_unsupported_reason(mode: u32) -> &'static str {
    match mode {
        2 => "Direct3D 11 is not implemented by Rustudio's WGPU renderer.",
        4 if cfg!(target_os = "ios") => "OpenGL is not enabled in the current iOS surface build.",
        5 if !cfg!(any(target_os = "macos", target_os = "ios")) => "Metal is only available on Apple platforms.",
        6 if cfg!(any(target_os = "ios", target_arch = "wasm32")) => "Vulkan is not available in iOS or browser builds.",
        9 => "NoGraphics is not a viewport rendering backend.",
        _ => "This graphics mode is not supported by the current build.",
    }
}

/// True when WGPU_BACKEND overrides RenderSettings.GraphicsMode.
pub fn graphics_mode_overridden_by_environment() -> bool {
    egui_wgpu::wgpu::Backends::from_env().is_some()
}

/// Normalizes unsupported or unknown persisted enum values to Automatic.
pub fn validated_graphics_mode(mode: u32) -> u32 {
    if graphics_mode_supported(mode) { mode } else { 1 }
}

/// Creates the renderer configuration for RenderSettings.GraphicsMode.
/// 1 = Automatic, 4 = OpenGL, 5 = Metal, 6 = Vulkan. Unsupported enum values
/// deliberately retain the safe platform default rather than forcing an API
/// the current build cannot create (Direct3D 11 and NoGraphics).
pub fn wgpu_options_for_graphics_mode(bench_mode: bool, graphics_mode: u32) -> egui_wgpu::WgpuConfiguration {
    let graphics_mode = validated_graphics_mode(graphics_mode);
    egui_wgpu::WgpuConfiguration {
        wgpu_setup: {
            let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
            // wgpu's build-config flags turn the Khronos validation layer on
            // in every debug-assertions build (the dev profile): it checked
            // every GPU call on the render thread and tore the device down
            // under it at exit (a SIGSEGV in libVkLayer_khronos_validation
            // while the render thread freed a buffer).
            // WGPU_VALIDATION=1 / WGPU_DEBUG=1 still turn them on.
            setup.instance_descriptor.flags = egui_wgpu::wgpu::InstanceFlags::empty().with_env();
            if egui_wgpu::wgpu::Backends::from_env().is_none() {
                let requested = match graphics_mode {
                    4 => Some(egui_wgpu::wgpu::Backends::GL),
                    5 if cfg!(any(target_os = "macos", target_os = "ios")) => Some(egui_wgpu::wgpu::Backends::METAL),
                    6 => Some(egui_wgpu::wgpu::Backends::VULKAN),
                    _ => None,
                };
                if let Some(backends) = requested {
                    setup.instance_descriptor.backends = backends;
                }
            }
            #[cfg(target_os = "android")]
            if matches!(graphics_mode, 1 | 6) && egui_wgpu::wgpu::Backends::from_env().is_none() {
                // Start with a Vulkan-only instance on Android so `create_surface`
                // never registers both Vulkan (`vkCreateAndroidSurfaceKHR`) and
                // EGL (`ANativeWindow_setBuffersGeometry`) on the same
                // `ANativeWindow` (which makes `eglCreateWindowSurface` fail with
                // `BadAlloc`/`BadSurface` if GLES is chosen). `egui_wgpu::winit`
                // cleanly drops the Vulkan surface and falls back to a GL-only
                // instance if Vulkan cannot initialize on a device.
                setup.instance_descriptor.backends = egui_wgpu::wgpu::Backends::VULKAN;
            }
            #[cfg(target_os = "windows")]
            if graphics_mode == 1 && egui_wgpu::wgpu::Backends::from_env().is_none() {
                // Start with a DX12-only instance on Windows so `wgpu::Instance::new()`
                // never eagerly initializes OpenGL/WGL (whose `wgpu-hal WGL Instance
                // Thread` uses a 256 KiB stack that overflows on Windows 11 with modern
                // OpenGL ICDs / overlay hooks) or broken third-party implicit Vulkan
                // layers. `egui_wgpu::winit` lazily falls back to Vulkan, OpenGL, and
                // finally DX12 WARP when DX12 has no usable hardware GPU.
                setup.instance_descriptor.backends = egui_wgpu::wgpu::Backends::DX12;
            }
            let descriptor = setup.device_descriptor.clone();
            // A real GPU before a software one, a native API before
            // OpenGL (gpu_caps::rank_adapters): on Windows an HD 4600's GL
            // driver before WARP, its only DX12 adapter. The vendored
            // egui-wgpu tries the next one when a device can't be made.
            #[cfg(target_os = "android")]
            let android_vulkan_backend = graphics_mode != 4;
            setup.native_adapter_selector = Some(std::sync::Arc::new(move |adapters, surface| {
                let ranked = rustudio_render::gpu_caps::rank_adapters(adapters, surface);
                #[cfg(target_os = "android")]
                if android_vulkan_backend && egui_wgpu::wgpu::Backends::from_env().is_none() {
                    let mut skipped: Option<(String, &'static str)> = None;
                    for adapter in ranked {
                        let info = adapter.get_info();
                        if let Some(reason) = rustudio_render::gpu_caps::android_vulkan_blocklist_reason(&info) {
                            skipped.get_or_insert((info.name, reason));
                            continue;
                        }
                        return Ok(adapter);
                    }
                    if let Some((name, reason)) = skipped {
                        return Err(format!("skipping Vulkan on {name}: {reason}"));
                    }
                    return Err(format!(
                        "no graphics adapter can draw to this window ({} found)",
                        adapters.len()
                    ));
                }
                ranked
                    .into_iter()
                    .next()
                    .ok_or_else(|| format!("no graphics adapter can draw to this window ({} found)", adapters.len()))
            }));
            setup.device_descriptor = std::sync::Arc::new(move |adapter| {
                let mut d = descriptor(adapter);
                // Only what the adapter offers (gpu_caps.rs): unchanged on a
                // capable GPU; OpenGL's 16 texture units, WARP's limits and
                // the like get the renderer's reduced binding set.
                d.required_limits = rustudio_render::gpu_caps::required_limits(&adapter.limits());
                // Studio HBAO writes its full-resolution R8 visibility UAV.
                d.required_features |= adapter.features() & egui_wgpu::wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES;
                // Hardware per-fragment depth clamping for sun shadow cascades
                // (prevents giant parts like Baseplate from clipping out of cascade 0).
                d.required_features |= adapter.features() & egui_wgpu::wgpu::Features::DEPTH_CLIP_CONTROL;
                // RUSTUDIO_GPU_TIMING: timestamp queries (gpu_timing.rs).
                d.required_features |= rustudio_render::gpu_timing::features(adapter.features());
                // The driver's pipeline cache, kept between runs (Vulkan;
                // pipeline_cache.rs): a second start skips the shader compiles
                // of its first. Skipped on PowerVR / low-limit Android Vulkan
                // drivers whose pipeline-cache IO crashes on launch.
                if !rustudio_render::gpu_caps::skip_pipeline_cache(&adapter.get_info(), &adapter.limits()) {
                    d.required_features |= adapter.features() & egui_wgpu::wgpu::Features::PIPELINE_CACHE;
                }
                // GPU memory in blocks sized for memory use (8-64 MB), not
                // wgpu's default 128-256 MB device blocks: the allocator keeps
                // its last empty block, so a 1440 island settled 2.18-2.19 GB
                // with them and 1.79-1.81 GB with these, with the same frame
                // instructions, GPU time and texture load time (RX 9070,
                // Vulkan; Windows RTX 3070: 1.83-2.09 -> 1.58-1.61 GB).
                // RUSTUDIO_GPU_MEMORY=performance: wgpu's default blocks.
                if std::env::var("RUSTUDIO_GPU_MEMORY").ok().as_deref() != Some("performance") {
                    d.memory_hints = egui_wgpu::wgpu::MemoryHints::MemoryUsage;
                }
                d
            });
            egui_wgpu::WgpuSetup::CreateNew(setup)
        },
        surface: egui_wgpu::SurfaceConfig {
            // No vsync when measuring or driven for captures: a shot waits
            // for a few frames after each camera move.
            present_mode: if bench_mode || std::env::var_os("RUSTUDIO_CONTROL").is_some() {
                egui_wgpu::wgpu::PresentMode::AutoNoVsync
            } else if interactive_mailbox() {
                // Studio presents without waiting for the refresh (its
                // D3D11 frames run past the display rate with a higher
                // TaskSchedulerTargetFps) and paces them with its own
                // frame cap; composited, so nothing tears. Mailbox is the
                // tear-free equivalent; the vendored egui-wgpu falls back
                // to Fifo on a surface without it, and native_loop.rs
                // paces redraws. FIFO blocked a low-end laptop's main thread on
                // the GPU (a test place 24.6 -> 30.5 fps with mailbox).
                egui_wgpu::wgpu::PresentMode::Mailbox
            } else {
                egui_wgpu::wgpu::PresentMode::AutoVsync
            },
            ..egui_wgpu::SurfaceConfig::LOW_LATENCY
        },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn graphics_mode_validation_matches_platform_backend_support() {
        assert!(super::graphics_mode_supported(1));
        assert!(!super::graphics_mode_supported(2));
        assert_eq!(
            super::graphics_mode_unsupported_reason(2),
            "Direct3D 11 is not implemented by Rustudio's WGPU renderer."
        );
        assert_eq!(
            super::graphics_mode_supported(4),
            !cfg!(target_os = "ios")
        );
        assert_eq!(
            super::graphics_mode_supported(5),
            cfg!(any(target_os = "macos", target_os = "ios"))
        );
        assert_eq!(
            super::graphics_mode_supported(6),
            !cfg!(any(target_os = "ios", target_arch = "wasm32"))
        );
        assert_eq!(super::validated_graphics_mode(1), 1);
        assert_eq!(super::validated_graphics_mode(2), 1);
        assert_eq!(super::validated_graphics_mode(9), 1);
        assert!(!super::graphics_mode_supported(9));
        assert!(!super::graphics_mode_supported(u32::MAX));
    }

    #[test]
    fn unsupported_graphics_modes_use_automatic_backend_configuration() {
        if egui_wgpu::wgpu::Backends::from_env().is_some() {
            return;
        }
        let automatic = super::wgpu_options_for_graphics_mode(false, 1);
        let unsupported = super::wgpu_options_for_graphics_mode(false, 2);
        let open_gl = super::wgpu_options_for_graphics_mode(false, 4);
        let egui_wgpu::WgpuSetup::CreateNew(automatic) = automatic.wgpu_setup else {
            panic!("the player creates its own GPU instance");
        };
        let egui_wgpu::WgpuSetup::CreateNew(unsupported) = unsupported.wgpu_setup else {
            panic!("the player creates its own GPU instance");
        };
        let egui_wgpu::WgpuSetup::CreateNew(open_gl) = open_gl.wgpu_setup else {
            panic!("the player creates its own GPU instance");
        };
        assert_eq!(open_gl.instance_descriptor.backends, egui_wgpu::wgpu::Backends::GL);
        assert_eq!(
            unsupported.instance_descriptor.backends,
            automatic.instance_descriptor.backends
        );
    }

    /// A debug-assertions build (the dev profile, these tests) creates its
    /// GPU instance without the validation layer and debug labels; only
    /// WGPU_VALIDATION / WGPU_DEBUG turn them on.
    #[test]
    fn dev_builds_create_the_gpu_without_validation() {
        if std::env::var_os("WGPU_VALIDATION").is_some() || std::env::var_os("WGPU_DEBUG").is_some() {
            return;
        }
        let egui_wgpu::WgpuSetup::CreateNew(setup) = super::wgpu_options(false).wgpu_setup else {
            panic!("the player creates its own GPU instance");
        };
        let checks = egui_wgpu::wgpu::InstanceFlags::VALIDATION | egui_wgpu::wgpu::InstanceFlags::DEBUG;
        assert!(!setup.instance_descriptor.flags.intersects(checks), "{:?}", setup.instance_descriptor.flags);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_defaults_to_dx12_without_eager_gl() {
        if egui_wgpu::wgpu::Backends::from_env().is_some() {
            return;
        }
        let egui_wgpu::WgpuSetup::CreateNew(setup) = super::wgpu_options(false).wgpu_setup else {
            panic!("the player creates its own GPU instance");
        };
        assert_eq!(setup.instance_descriptor.backends, egui_wgpu::wgpu::Backends::DX12);
    }
}
