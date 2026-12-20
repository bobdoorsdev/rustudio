#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[global_allocator]
static ALLOC: studio_core::profiler::alloc::CountingAlloc = studio_core::profiler::alloc::CountingAlloc;

fn main() -> eframe::Result<()> {
    studio_core::profiler::alloc::CountingAlloc::mark_installed();
    studio_player::player_app::run()
}
