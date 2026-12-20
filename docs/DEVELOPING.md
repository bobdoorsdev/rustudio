# Developing studio

## Viewport Fullscreen (desktop)

The maximize icon next to Device Simulator in the Test toolbar, or View >
Viewport Fullscreen (F11), opens an immersive borderless viewport on the
current monitor. Edit mode previews the scene; Client Play keeps the game
and its input running. The device simulator is bypassed while keeping the
user's saved Performance 3D resolution setting. F11 always exits; Escape
exits in Edit mode (while in Play mode Escape goes to the game so the
in-game menu stays reachable). Shift+F5 stops Play and restores the editor.
The entry and Escape bindings are listed in Customize Shortcuts.
The dock tree and saved preferences are not replaced or reset. Detached
panels reopen using their last reported geometry (positioning depends on the
window manager). Exclusive fullscreen and monitor selection are not included.

Validation on a real desktop (not the offscreen runner):

```sh
cargo check -p studio -j 4
cargo test -p studio --lib viewport_fullscreen -j 4
# Replace the path with a local test place. Capture before, during and after.
studio /path/to/place.rbxl --play --key F11@2 --key F11@6 \
  --shots 1,4,8 --screenshot fullscreen.png
```

Compare the window and `.view.png` captures: during fullscreen the viewport
must fill the monitor's physical pixel dimensions; afterward the dock splits
and active tabs must match the first capture. Repeat with a second monitor,
a HiDPI display, a detached panel, the Device Simulator and a saved 50%
3D resolution setting. Manually test alt-tab, game keyboard/mouse, Escape
with and without a game TextBox/capture, Shift+F5, and closing/reopening while
fullscreen. Check that saved layout and resolution preferences are unchanged.

## Command-line options

Use `--play-host IP:PORT --play-invite NEW_FILE` with a place to start a
native network playtest. Join from a second process with
`--play-connect IP:PORT --play-invite FILE`. The invitation grants
access to the running session. See [Networked Play](../checks/parity/network-play.md)
for a local example, test commands and limits.

Mostly for automated testing and benchmarking.

```sh
studio --screenshot out.png # draw ~120 frames, save the window, exit
studio --self-test out.json # drive the editor with scripted input, exit
studio place.rbxl --bench out.json [--play] [--seconds 10] # frame times (avg, 1% low, slowest frames)
studio --stats place.rbxl # what's in a place (counts by class)
studio --camera X,Y,Z,YAW,PITCH ... # start the camera somewhere (degrees)
# Play a place and look at it like Studio's 863×675 view: click at 40 s, run
# Luau on the client at 45 s, screenshot (plus FILE.view.png) and Output at 50 s
studio place.rbxl --play --window 1148x1072 --click 110,143@40 \
  --luau client probe.luau@45 --screenshot shot.png --shot-after 50 --log out.txt
# Several shots timed from the start of Play: shot-2s.png, shot-10s.png, ...
# (each with .view.png, the viewport alone) and shot.frames.json (frame times)
studio place.rbxl --play --from-play --shots 2,5,10,20,40 --screenshot shot.png
# A fractional time keeps its decimals (--shots 2.5 -> shot-2.5s.png, 6 or 6.0
# -> shot-6s.png); every file written is printed as "[shot] /abs/path.png" on
# stdout and at the end of the --log file.
# Click a TextBox, type into it, press Enter; turn the wheel at a view position
# (over a ScrollingFrame) instead of the centre:
studio place.rbxl --play --from-play --shots 5 --screenshot t.png \
  --click 120,95@2 --type "hello"@2.5 --key Enter@3 --wheel -3@4:400,250
# The Device Simulator on one of Studio's devices (ids in
# crates/studio-server/src/devices.rs), upright; with a device, --click and
# --ldrag positions are the device screen's points; --action switches it
# mid-run (device:ID, device:none, device_rotate, device_simulator,
# device_form:mobile|desktop|console|headset, device_scaling:fit|actual|physical,
# device_popup:devices|scaling|lan|quality|touch, device_calibrate, device_manage,
# device_back, device_controller: the virtual controller, keys as a gamepad,
# device_pad_layout:generic|xbox); on a phone or tablet the left button is a finger, and
# --ldrag alt+X1,Y1>X2,Y2@S / alt+shift+… pinches / pans with two fingers:
studio place.rbxl --play-only --window 1914x718 --device iphone_14 --portrait \
  --action device:xbox@8 --screenshot d.png --shot-after 10
# A Roblox client at a device pixel scale (a HiDPI display, headless only):
# the GUI lays out in the 1200x900 logical view (--click positions too) and
# draws 1.5 device px per px, so the shots are 1800x1350. Text sizes, line
# heights and TextBounds follow the device px as Roblox's do.
studio place.rbxl --headless --play-only --window 1200x900 --device-scale 1.5 \
  --screenshot hidpi.png --shot-after 2
studio --write-corpus tools/fidelity/corpus # regenerate the demo / control places
cargo test --workspace # unit tests (undo/redo, files, Luau runtime, physics, meshes, FBX, GUI, PKCE)
```
`STUDIO_DETERMINISTIC=1` makes a run reproducible, for comparing with REE:
the Play VM's random seed is fixed, objects get ids in creation order, and
neither the settings file nor the game-settings file is read or written.
Off by default; only the value `1` enables it. Any other value no longer
skips loading the settings file, as it did before.
`STUDIO_GUI_DEBUG=1` logs GUI clicks and remote calls to Output;
`STUDIO_NO_GUI=1` hides every GUI (to tell GUI from 3D in a picture).
`STUDIO_TEXT_SUBPIXEL` sets how GUI text advances from glyph to glyph.
Unset or `off`, the default, gives whole-pixel text: each glyph's exact
advance is rounded to a whole device pixel on its own. `on` (or `true`,
`1`) gives quarter-pixel text: one pen runs through the whole text and only
its position is rounded, so "11111" in Montserrat Bold at 18 px is 31 px
where whole pixels give 30. Whole pixels are the default because the Roblox
client captures studio is checked against were taken that way: RUR's
text and layout datasets and REE's text probes (text_fit is 232 of 238 lines
with whole pixels, 120 with the pen). The value is read once at startup.
`STUDIO_HEADLESS_HZ=144` paces a headless run (and a `--bench` with it,
which is otherwise unpaced) at that display rate instead of 60 Hz, to see
how Play behaves on a faster monitor.
`STUDIO_MOTION_TRACE=FILE` writes how the player's character moves from
one displayed frame to the next, for finding stutter: a line for each
displayed frame, gameplay step and worker step
(crates/studio-server/src/motion_trace.rs).
`STUDIO_PRESENT_TRACE=FILE` writes the window's frame timeline, for
finding missed refreshes: per frame, when its redraw came, the UI pass,
the swapchain acquire, submit and present, when the GPU finished it and,
on Wayland, when and on which vblank the compositor showed it
(`wp_presentation`), all in CLOCK_MONOTONIC µs (src/present_trace.rs).
On Wayland the window paces its frames to that presentation clock: one
frame starts each refresh, timed to be ready mid-refresh, while the frame
before it may still be on its way to the screen (src/present_pacing.rs;
without the protocol, winit's frame-callback pacing).
`WGPU_ADAPTER_NAME=NAME` (wgpu's own variable) runs studio, windowed or
`--headless`, on the GPU whose name contains NAME in any case, e.g. `7700S`
or `780M` on a hybrid laptop; `vulkaninfo --summary` lists the names.
Without it studio takes a discrete GPU before an integrated one, as
Studio runs on the high-performance GPU of a hybrid laptop (observed: it
uses the discrete GPU by default). A software rasterizer (llvmpipe, WARP)
is taken only when no real GPU can draw, even if named;
`WGPU_FORCE_FALLBACK_ADAPTER=1` picks it
(crates/studio-renderer/src/gpu_caps.rs). The diagnostic log's
`GPU:` line names the GPU in use.

The `--bench` report (round 20) has, besides avg / 1%-low fps and the
section timers per frame (`play_tick`, `p6b_lua`, `gui_walk`, `gui_mesh`,
`ray_parts`, … and `between_frames`, the time outside the frame's own work),
`lua`: the slowest Lua by connection ("Chunk:line Event"), by resumed
thread ("(resume) Chunk:line" where it waits) and by script start, and
`api`: the slowest engine members called from Lua ("call
FindPartOnRayWithIgnoreList", "index Position") with their call counts.
`STUDIO_HITCH=1` prints every Lua resume over 10 ms (with the engine
calls inside one over 300 ms) and every engine call over 5 ms, to find
hitches.
`STUDIO_BENCH_SLOW=MS` prints `BENCH_SLOW <end> <ms> <work ms>` for each
measured frame of MS or more, `<end>` in CLOCK_MONOTONIC seconds, so samples
from `perf record -k CLOCK_MONOTONIC` can be matched to the slow frames.
The cost of script execution per operation (pure Luau, property reads and
writes, methods, datatypes, event handlers, task.spawn / defer / wait) is
measured offline by an ignored engine test, in ns and user-space
instructions per op (crates/studio-engine/src/luau_bench.rs; `_FILTER`,
`_OUT=file.json` and `_MS` settings there):
`cargo test --profile agent -p studio-engine --lib luau_bench -- --ignored --nocapture`.
`STUDIO_SAVE_PLACE=FILE.rbxl` writes the Workspace and Lighting as
drawn at the first `--shots` / `--screenshot` shot (a played map, for
offline repros; PackageLinks left out). `STUDIO_CULL_OFF=LIST` switches
culling stages off (`occlusion`, `frustum`, `lod`, `distance` or `all`),
and `STUDIO_CULL_OFF_FILE=PATH` reads the same list from PATH every
frame while it exists, to compare one view with and without a stage.

On macOS there is no gamescope: `--screenshot`, `--self-test` and `--bench`
open a normal window (keep it in front; macOS slows down hidden windows).
On Linux, `--screenshot`, `--self-test` and `--bench` run inside a headless gamescope,
so they never open a window on your screen (`STUDIO_VISIBLE_TESTS=1` shows
them). gamescope's own lines (and its Xwayland's and Vulkan WSI layer's) stay
out of the console: studio's stdout / stderr come through, gamescope's are
shown only when the run fails. The self-test's last step opens your place
(set `STUDIO_PERF_PLACE` to a local place file) read-only,
plays it for 5 s and records the average and 1%-low frame times.

## Which crate do I edit?

| Package | Edit here for |
|---|---|
| `studio` (root) | Studio UI, editing tools, plugins, and project workflows |
| `studio-server` | Documents, undo, file I/O, math, assets, meshes, and terrain data |
| `studio-physics` | Rigid bodies, collisions, queries, and humanoid physics |
| `studio-renderer` | Rendering, shaders, lighting, skinning, and world-space GUIs |
| `studio-engine` | Luau APIs, simulation, replication, GUIs, avatar, and audio |
| `studio-player` | Play and Run, game input, the game menu, and the standalone window |
| `studio-network` | Team Create connections and live synchronization |
| `studio-account` | Sign-in, avatars, asset access, and publishing |

Build the standalone player with `cargo build -p studio-player`.
Use `cargo check --workspace --all-targets` and `cargo test --workspace` to check the full workspace.

## Source paths

| Path | What it does |
|---|---|
| `crates/studio-server/src/doc.rs` | the document: DOM, undo/redo, copy/paste, group, file I/O |
| `crates/studio-renderer/src/render.rs`, `crates/studio-renderer/src/shader.wgsl` | wgpu renderer (offscreen MSAA texture shown in egui) |
| `crates/studio-renderer/src/scene.rs` | turns parts and Lighting into draw data |
| `src/viewport.rs` | camera input, picking, selection boxes, gizmos |
| `src/explorer.rs`, `src/properties.rs` | the Explorer and Properties panels |
| `src/app.rs` | menus, toolbar, shortcuts, docking, screenshot harness |
| `src/account_ui.rs` | the account window (background threads) |
| `src/selftest.rs` | `--self-test` scripted input driver |
| `crates/studio-engine/src/runtime.rs`, `crates/studio-engine/src/ltypes.rs` | Luau runtime: Instance API, signals, scheduler; Roblox datatypes |
| `crates/studio-player/src/play.rs`, `crates/studio-physics/src/physics.rs` | Play / Run / Stop, character, physics; `physics::move_humanoid` is the Humanoid controller (floor rays, hip spring, body box) |
| `src/script_editor.rs` | script tabs: highlighting, line numbers, syntax check |
| `crates/studio-engine/src/replicate.rs` | server → client copy and per-frame replication |
| `crates/studio-engine/src/rig.rs`, `crates/studio-engine/src/avatar.rs` | R15 / R6 rigs, posing from Motor6D.Transform, states; avatar loading and dressing |
| `crates/studio-server/src/authority.rs` | Workspace.AuthorityMode: the five settings Server needs, set together in Properties and forced on in Play |
| `crates/studio-server/src/fixed_sim.rs`, `crates/studio-player/src/play_fixed_sim.rs` | the fixed simulation: the 60 Hz clock, and Play's frame of simulation frames (BindToAnimation / BindToSimulation, the Humanoids, four world ticks each) |
| `crates/studio-engine/src/sim_access.rs` | what a simulation callback may touch: the API dump's SimulationAccess / ThreadSafety and Studio's two messages |
| `crates/studio-engine/src/input_stream.rs`, `crates/studio-engine/src/prediction.rs` | Server Authority: the client's inputs, ControlStates and camera reaching the server each simulation frame; GetPredictionStatus / SetPredictionMode |
| `crates/studio-engine/src/stitch.rs` | Server Authority: keys for instances made in simulation callbacks; replicate.rs `stitch_arrive` makes the client's one the server's copy |
| `crates/studio-server/src/default_scripts.rs` | Roblox's default player / character scripts, read from the Studio install at Play |
| `crates/studio-server/src/mesh.rs`, `crates/studio-server/src/texture.rs`, `crates/studio-server/src/assets.rs` | mesh parsing (Roblox mesh 1–7, OBJ), PNG/JPEG/DDS, asset download and cache, clothing |
| `crates/studio-engine/src/runtime_ext.rs`, `crates/studio-engine/src/library.luau` | engine members beyond the core API (ClickDetector, Sound, Mouse, tags, raycasts…) and services written in Luau (TweenService, Debris, DataStores…) |
| `crates/studio-player/src/play_game.rs` | in-game interaction in Play: clicks, chat, tools and hotbar, explosions, sounds, NPC MoveTo |
| `crates/studio-server/src/terrain.rs`, `crates/studio-engine/src/audio.rs` | voxel terrain (SmoothGrid) decoding and meshing; sound playback (rodio) |
| `crates/studio-server/src/bench.rs` | frame-time measurement and the section timers |
| `crates/studio-engine/src/gui.rs`, `crates/studio-engine/src/gui_walk.rs`, `crates/studio-engine/src/gui_input.rs` | GUIs: fonts, images, rich text; layout and drawing of one GUI; placing GUIs on screen / surfaces / billboards and the mouse and keyboard |
| `crates/studio-server/src/fbx.rs` | binary FBX reader and the Roblox-style import for `LoadAsset` |
| `crates/studio-server/src/devices.rs`, `crates/studio-player/src/device_view.rs`, `crates/studio-player/src/touch.rs`, `crates/studio-player/src/virtual_pad.rs`, `src/device_sim/` | the Device Simulator: Studio's devices and their input, where the device screen sits in the view, the mouse as a finger, the virtual controller's key map, the editor's simulator state and panels |
| `crates/studio-account` | the Roblox session (cookie, keyring, CSRF), profile and avatar, experiences, downloads, publishing |

