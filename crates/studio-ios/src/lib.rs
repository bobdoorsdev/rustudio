//! Static library entry point for the iOS `.ipa` bundle (`tools/ios/`).
//!
//! `tools/ios/Sources/main.m` calls `studio_ios_main()` directly before
//! `UIApplicationMain`; `winit 0.30` then invokes `UIApplicationMain` inside
//! `EventLoop::run_app`.

#![cfg(target_os = "ios")]

use std::ffi::c_int;

#[global_allocator]
static ALLOC: studio_core::profiler::alloc::CountingAlloc =
    studio_core::profiler::alloc::CountingAlloc;

#[no_mangle]
pub extern "C" fn studio_ios_main() -> c_int {
    studio_core::profiler::alloc::CountingAlloc::mark_installed();
    studio_core::profiler::set_build(option_env!("STUDIO_GIT_SHA").unwrap_or(""));
    studio_core::diagnostics::init();
    studio_core::android_telemetry::init(
        env!("CARGO_PKG_VERSION"),
        option_env!("STUDIO_GIT_SHA").or(option_env!("STUDIO_GIT")),
    );
    log::info!(
        target: "studio::ios",
        "Starting Studio iOS (sid={})",
        studio_core::android_telemetry::session_id(),
    );
    match studio::run() {
        Ok(()) => {
            log::info!(target: "studio::ios", "Studio iOS exited cleanly");
            studio_core::android_telemetry::flush_now();
            0
        }
        Err(error) => {
            log::error!(target: "studio::ios", "Studio iOS startup or event loop failed: {error}");
            studio_core::android_telemetry::flush_now();
            let mut body = format!("Studio could not start:\n\n{error}");
            if let Some(log_path) = studio_core::diagnostics::path() {
                body.push_str(&format!("\n\nDiagnostic log:\n{}", log_path.display()));
            }
            studio_core::ios_ffi::alert("Studio failed to start", &body);
            1
        }
    }
}
