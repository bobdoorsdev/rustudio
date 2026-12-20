#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[global_allocator]
static ALLOC: studio_server::profiler::alloc::CountingAlloc = studio_server::profiler::alloc::CountingAlloc;

fn main() -> eframe::Result<()> {
    studio_server::profiler::alloc::CountingAlloc::mark_installed();
    studio_player::player_app::run()
}
