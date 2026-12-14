//! File > Studio Settings (Alt+S): Studio's native Qt settings dialog
//! (RobloxSettingsDialog) and the values behind settings().
//!
//! Studio 0.747 (Vinegar, checks/studio-settings/inventory.md) shows a
//! search box, a page list (Studio, Selection, Script Editor, Diagnostics,
//! Network, Physics, Rendering), each page a property grid of settings()
//! members grouped by category, and Reset all settings / Close. The pages,
//! labels, order and defaults are generated into studio_settings_schema.rs.
//!
//! One store for the process: the dialog edits it, settings().Studio and
//! friends read and write it from Luau (crates/rustudio-engine/src/domains/services.rs), and the
//! editor reads the wired ones where it used fixed numbers before (camera
//! speeds, selection / hover outline, script editor and Output fonts and
//! colours, script timeout, soft snap margin, physics sleep, main volume…).
//!
//! Kept in `$XDG_CONFIG_HOME/rustudio/studio-settings.json` (only values
//! that differ from the defaults), for runs a person drives
//! (`layout_store::enabled`); tests and harness runs use the defaults and
//! never write. `RUSTUDIO_STUDIO_SETTINGS=<file>` picks the file for any
//! run (the persistence test uses it).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::SystemTime;
use rustudio_core::time::Instant;

use egui::{Color32, FontId, Pos2, Rect, Sense, Vec2};

#[path = "studio_settings_schema.rs"]
mod schema;
pub use schema::DEFS;

/// A row's value type, as the dialog edits it.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Bool,
    Int,
    Float,
    /// Enum name and its items (name, value, as the dialog spells it).
    Enum(&'static str, &'static [(&'static str, u32, &'static str)]),
    Color,
    Str,
    /// QFont: family and point size.
    Font,
    /// QDir: a folder.
    Dir,
    /// Shown greyed (Diagnostics' counts and version).
    ReadOnly,
}

/// A row's default.
#[derive(Clone, Copy, Debug)]
pub enum Dflt {
    B(bool),
    N(f64),
    E(u32),
    C(f64, f64, f64),
    S(&'static str),
    F(&'static str, f64),
    /// A folder under rustudio's data directory (Studio: %LOCALAPPDATA%\Roblox\<name>).
    Dir(&'static str),
    Live,
}

/// The settings rustudio acts on (camera, selection, Output, script editor,
/// plugins, audio, physics sleep, script timeout…). Every other row is
/// greyed out in the dialog. Read-only Diagnostics rows always count.
const HAS_EFFECT: &[(&str, &str)] = &[
    ("Studio", "Camera Speed"),
    ("Studio", "Camera Pan Speed"),
    ("Studio", "Camera Shift Speed"),
    ("Studio", "Camera Mouse Wheel Speed"),
    ("Studio", "Camera Zoom to Mouse Position"),
    ("Studio", "PluginsDir"),
    ("Studio", "ReloadLocalPluginsOnChange"),
    ("Studio", "Theme"),
    ("Studio", "Auto-Recovery Enabled"),
    ("Studio", "Auto-Recovery Interval (Minutes)"),
    ("Studio", "Clear Output On Start"),
    ("Studio", "Output Font"),
    ("Studio", "Maximum Output Lines"),
    ("Studio", "Output Layout Mode"),
    ("Studio", "Auto Closing Brackets"),
    ("Studio", "Auto Closing Quotes"),
    ("Studio", "Auto Delete Closing Brackets and Quotes"),
    ("Studio", "Skip Closing Brackets and Quotes"),
    ("Studio", "Enable Autocomplete"),
    ("Studio", "EnableOnTypeAutocomplete"),
    ("Studio", "LargeFileLineCountThreshold"),
    ("Studio", "LargeFileThreshold"),
    ("Studio", "DraggerMaxSoftSnaps"),
    ("Studio", "DraggerSummonMarginFactor"),
    ("Studio", "Rulers"),
    ("Studio", "ScriptEditorShouldShowPluginMethods"),
    ("Studio", "Enable Script Analysis"),
    ("Studio", "Enable Type Hover"),
    ("Studio", "Enable Autocomplete Doc View"),
    ("Studio", "Highlight Current Line"),
    ("Studio", "EnableIndentationRulers"),
    ("Studio", "Enable Scrollbar Markers"),
    ("Studio", "Highlight Occurances"),
    ("Studio", "EnableCodeAssist"),
    ("Studio", "Automatically trigger AI Code Completion"),
    ("Studio", "Enable Signature Help"),
    ("Studio", "EnableSelectionTooltips"),
    ("Studio", "Show plus button on hover in Explorer"),
    ("Studio", "AutocompleteAcceptanceBehavior"),
    ("Studio", "Menu Item Background Color"),
    ("Studio", "Selected Menu Item Background Color"),
    ("Studio", "CommandBarFont"),
    ("Studio", "CommandBarEnterExec"),
    ("Studio", "CommandBarHistoryLen"),
    ("Studio", "Primary Text Color"),
    ("Studio", "Secondary Text Color"),
    ("Studio", "Selected Text Color"),
    ("Studio", "ScriptTimeoutLength"),
    ("Studio", "Main Volume"),
    ("Studio", "Show Hidden Objects in Explorer"),
    ("Studio", "Show Core GUI in Explorer while Playing"),
    ("Studio", "Show Plugin GUI Service in Explorer"),
    ("Studio", "Show Light Guides"),
    ("Studio", "Select/Hover Color"),
    ("Studio", "Line Thickness"),
    ("Studio", "DraggerSoftSnapMarginFactor"),
    ("Studio", "Use Bounding Box Move Handles"),
    ("Studio", "DraggerShowTargetSnap"),
    ("Studio", "DraggerShowMeasurement"),
    ("Studio", "GizmoSizePercent"),
    ("Studio", "GizmoThicknessPercent"),
    ("Studio", "GizmoXColor"),
    ("Studio", "GizmoYColor"),
    ("Studio", "GizmoZColor"),
    ("Studio", "DraggerActiveColor"),
    ("Studio", "DraggerPassiveColor"),
    ("Studio", "Pivot Snap To Geometry Color"),
    ("Studio", "Show Hover Over"),
    ("Studio", "Select Color"),
    ("Studio", "Hover Over Color"),
    ("Studio", "Active Color"),
    ("Studio", "Selection Line Thickness"),
    ("Studio", "Hover Line Thickness"),
    ("Studio", "Font"),
    ("Studio", "Text Wrapping"),
    ("Studio", "Text Color"),
    ("Studio", "Background Color"),
    ("Studio", "Keyword Color"),
    ("Studio", "Built-in Function Color"),
    ("Studio", "String Color"),
    ("Studio", "Number Color"),
    ("Studio", "Comment Color"),
    ("Studio", "Operator Color"),
    // Auto-indent (script_editor/indent.rs).
    ("Studio", "Tab Width"),
    ("Studio", "Indent Using Spaces"),
    ("Studio", "Auto Indent Rule"),
    ("Studio", "Format On Type"),
    ("Studio", "Auto Clean Empty Line"),
    ("NetworkSettings", "IncomingReplicationLag"),
    ("NetworkSettings", "InboundNetworkMinDelayMs"),
    ("NetworkSettings", "OutboundNetworkMinDelayMs"),
    ("PhysicsSettings", "AllowSleep"),
    ("PhysicsSettings", "AreAnchorsShown"),
    ("RenderSettings", "ShowBoundingBoxes"),
    ("RenderSettings", "EditQualityLevel"),
    ("RenderSettings", "MeshPartDetailLevel"),
    ("RenderSettings", "RenderCSGTrianglesDebug"),
    ("RenderSettings", "AutoFRMLevel"),
    ("RenderSettings", "ReloadAssets"),
    ("RenderSettings", "MeshCacheSize"),
    ("RenderSettings", "GraphicsMode"),
    ("RenderSettings", "ExportMergeByMaterial"),
];

pub fn has_effect(d: &Def) -> bool {
    matches!(d.kind, Kind::ReadOnly) || HAS_EFFECT.contains(&(d.class, d.prop))
}

pub struct Def {
    pub page: &'static str,
    pub cat: &'static str,
    pub label: &'static str,
    /// The settings() item's class and the member's name.
    pub class: &'static str,
    pub prop: &'static str,
    pub kind: Kind,
    pub dflt: Dflt,
}

/// The dialog's pages in order.
pub const PAGES: &[&str] = &["Studio", "Selection", "Script Editor", "Diagnostics", "Network", "Physics", "Rendering"];

/// Only expose settings whose behavior Rustudio can actually emulate. The
/// Rendering page keeps its real Debug, General and Cache controls, while the
/// unsupported FRM mode switch and headset-only VR mode stay out of the UI.
fn grid_visible(d: &Def, page: &str) -> bool {
    d.page == page
        && (page != "Rendering"
            || (d.class == "RenderSettings"
                && d.prop != "FrameRateManager"
                && d.prop != "Enable VR Mode"))
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ContentStamp {
    modified: Option<SystemTime>,
    bytes: u64,
}

#[cfg(not(target_arch = "wasm32"))]
struct ContentWatch {
    root: PathBuf,
    seen: BTreeMap<PathBuf, ContentStamp>,
    pending: BTreeMap<PathBuf, ContentStamp>,
    last_scan: Instant,
}

#[cfg(not(target_arch = "wasm32"))]
static CONTENT_WATCH: OnceLock<Mutex<Option<ContentWatch>>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
fn scan_content_files(root: &Path) -> BTreeMap<PathBuf, ContentStamp> {
    let mut files = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                dirs.push(path);
            } else if kind.is_file() {
                let Ok(meta) = entry.metadata() else { continue };
                files.insert(path, ContentStamp {
                    modified: meta.modified().ok(),
                    bytes: meta.len(),
                });
            }
        }
    }
    files
}

/// Starts with a baseline when enabled, then reports only files that have
/// settled after a write. Deleted files are invalidated immediately.
#[cfg(not(target_arch = "wasm32"))]
fn changed_content_files(root: &Path) -> Vec<PathBuf> {
    let watch = CONTENT_WATCH.get_or_init(|| Mutex::new(None));
    let Ok(mut slot) = watch.lock() else { return Vec::new() };
    if slot.as_ref().is_none_or(|w| w.root != root) {
        *slot = Some(ContentWatch {
            root: root.to_path_buf(),
            seen: scan_content_files(root),
            pending: BTreeMap::new(),
            last_scan: Instant::now(),
        });
        return Vec::new();
    }
    let Some(w) = slot.as_mut() else { return Vec::new() };
    if w.last_scan.elapsed().as_secs_f32() < 1.0 { return Vec::new(); }
    w.last_scan = Instant::now();
    let now = scan_content_files(root);
    let mut changed = Vec::new();
    let removed: Vec<PathBuf> = w.seen.keys().filter(|p| !now.contains_key(*p)).cloned().collect();
    for path in removed {
        w.pending.remove(&path);
        changed.push(path);
    }
    for (path, stamp) in &now {
        if w.seen.get(path) == Some(stamp) {
            if w.pending.get(path) == Some(stamp) {
                w.pending.remove(path);
                changed.push(path.clone());
            }
        } else {
            w.pending.insert(path.clone(), *stamp);
        }
    }
    w.seen = now;
    changed
}

/// Implements RenderSettings.ReloadAssets: watch Studio's local content folder
/// and invalidate only the cached mesh/texture data backed by each changed file.
#[cfg(not(target_arch = "wasm32"))]
pub fn tick_reload_assets(game: &mut rustudio_player::game::Game) {
    if !flag("RenderSettings", "ReloadAssets", false) {
        if let Some(watch) = CONTENT_WATCH.get() {
            if let Ok(mut slot) = watch.lock() { *slot = None; }
        }
        return;
    }
    let root = rustudio_core::assets::content_dir();
    for path in changed_content_files(&root) {
        let changed = game.meshes.forget_content_path(&path)
            | game.textures.forget_content_path(&path)
            | rustudio_core::assets::forget_mesh_triangles_for_content_path(&path)
            | rustudio_core::mesh_bvh::forget_content_path(&path);
        if changed {
            game.asset_gen = game.asset_gen.wrapping_add(1);
            log::info!("ReloadAssets: refreshed cached content file {}", path.display());
        }
    }
}

/// Applies the rendering-related options that remain in rustudio's shared performance store.
pub fn apply_performance_settings() {
    use rustudio_core::rustudio_settings::performance_value as value;
    let detail = match value("detail") {
        "low" => 0,
        "medium" => 1,
        _ => 2,
    };
    let ssao = value("ssao") != "off";
    let shadows = match value("shadows") {
        "off" => 0,
        "reduced" => 2,
        _ => 1,
    };
    let grass = match value("grass") {
        "off" => 2,
        "reduced" => 1,
        _ => 0,
    };
    let bloom = value("bloom") != "off";
    rustudio_render::quality::set_performance_overrides(detail, ssao, shadows, grass, bloom);
}


fn page_name(i: usize) -> &'static str {
    PAGES.get(i).copied().unwrap_or("Rendering")
}


#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Bool(bool),
    Num(f64),
    Enum(u32),
    Color([f32; 3]),
    Str(String),
    Font(String, f64),
}

impl Def {
    pub fn default_val(&self) -> Val {
        match self.dflt {
            Dflt::B(b) => Val::Bool(b),
            Dflt::N(n) => Val::Num(n),
            Dflt::E(e) => Val::Enum(e),
            Dflt::C(r, g, b) => Val::Color([r as f32, g as f32, b as f32]),
            Dflt::S(s) => Val::Str(s.to_string()),
            Dflt::F(f, pt) => Val::Font(f.to_string(), pt),
            Dflt::Dir(d) => Val::Str(default_dir(d)),
            Dflt::Live => Val::Str(String::new()),
        }
    }

    fn key(&self) -> String {
        format!("{}.{}", self.class, self.prop)
    }
}

fn default_dir(name: &str) -> String {
    rustudio_core::paths::data().join("rustudio").join(name).display().to_string()
}

/// Index of (class, member) in DEFS.
pub fn index(class: &str, prop: &str) -> Option<usize> {
    static IDX: OnceLock<HashMap<(&'static str, &'static str), usize>> = OnceLock::new();
    IDX.get_or_init(|| DEFS.iter().enumerate().map(|(i, d)| ((d.class, d.prop), i)).collect())
        .get(&(class, prop))
        .copied()
}

// ------------------------------------------------------------------ store

struct Store {
    vals: Vec<Val>,
    file: Option<PathBuf>,
    /// Changed since the last write, and when.
    dirty: Option<Instant>,
}

fn store() -> &'static RwLock<Store> {
    static S: OnceLock<RwLock<Store>> = OnceLock::new();
    S.get_or_init(|| {
        let file = std::env::var_os("RUSTUDIO_STUDIO_SETTINGS").map(PathBuf::from);
        let mut s = Store { vals: DEFS.iter().map(Def::default_val).collect(), file: None, dirty: None };
        if let Some(f) = file {
            load_into(&mut s, &f);
            s.file = Some(f);
        }
        RwLock::new(s)
    })
}

fn default_file() -> PathBuf {
    rustudio_core::paths::config().join("rustudio").join("studio-settings.json")
}

/// Startup: a run a person drives reads and keeps the user's settings
/// (RUSTUDIO_STUDIO_SETTINGS already chose a file otherwise).
pub fn init(persist: bool) {
    install_hooks();
    let mut s = store().write().unwrap();
    if s.file.is_none() && persist {
        let f = default_file();
        load_into(&mut s, &f);
        s.file = Some(f);
    }
    if let Some(i) = index("RenderSettings", "GraphicsMode") {
        let mode = match s.vals.get(i) {
            Some(Val::Enum(mode)) => *mode,
            _ => 1,
        };
        let normalized = crate::offscreen::validated_graphics_mode(mode);
        if normalized != mode {
            s.vals[i] = Val::Enum(normalized);
            s.dirty = Some(Instant::now());
        }
    }
    drop(s);
    apply_all();
}

/// The hooks the code below studio reads this store through, installed once:
/// the engine's settings() store and ScriptTimeoutLength
/// (crates/rustudio-engine/src/domains/settings_host.rs) and the flag reader physics and Play use
/// (`rustudio_settings::studio_flag`). Every start-up path that builds a
/// runtime calls this (through `init`; `#[cfg(test)]` code that builds one
/// without the app's start-up calls it too).
pub fn install_hooks() {
    // The engine's view of the store (settings() items and the runtime's
    // ScriptTimeoutLength, crates/rustudio-engine/src/domains/settings_host.rs): this is that hook.
    rustudio_engine::runtime::domains::settings_host::install(&HOST);
    // Physics and Play read Studio Settings from below the engine crate
    // through rustudio_settings (core): this is that reader.
    rustudio_core::rustudio_settings::install_studio_flag(|class, prop| match get(class, prop) {
        Some(Val::Bool(b)) => Some(b),
        _ => None,
    });
}

#[cfg(target_arch = "wasm32")]
const WEB_STORAGE_KEY: &str = "rustudio_studio_settings_v1";

fn load_into(s: &mut Store, f: &std::path::Path) {
    #[cfg(target_arch = "wasm32")]
    let text = {
        let _ = f;
        let Some(t) = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|st| st.get_item(WEB_STORAGE_KEY).ok().flatten())
        else {
            return;
        };
        t
    };
    #[cfg(not(target_arch = "wasm32"))]
    let Ok(text) = std::fs::read_to_string(f) else { return };
    let map: serde_json::Map<String, serde_json::Value> = match serde_json::from_str(&text) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("rustudio: ignoring {}: {e}", f.display());
            return;
        }
    };
    for (i, d) in DEFS.iter().enumerate() {
        if let Some(v) = map.get(&d.key()).and_then(|j| from_json(d, j)) {
            s.vals[i] = v;
        }
    }
}

fn to_json(d: &Def, v: &Val) -> serde_json::Value {
    use serde_json::json;
    match (v, d.kind) {
        (Val::Bool(b), _) => json!(b),
        (Val::Num(n), _) => json!(n),
        (Val::Enum(e), Kind::Enum(_, items)) => {
            json!(items.iter().find(|x| x.1 == *e).map(|x| x.0.to_string()).unwrap_or_else(|| e.to_string()))
        }
        (Val::Enum(e), _) => json!(e),
        (Val::Color(c), _) => json!(c),
        (Val::Str(s), _) => json!(s),
        (Val::Font(f, pt), _) => json!({ "family": f, "size": pt }),
    }
}

fn from_json(d: &Def, j: &serde_json::Value) -> Option<Val> {
    Some(match d.kind {
        Kind::Bool => Val::Bool(j.as_bool()?),
        Kind::Int | Kind::Float => Val::Num(j.as_f64().filter(|n| n.is_finite())?),
        Kind::Enum(_, items) => Val::Enum(items.iter().find(|x| Some(x.0) == j.as_str())?.1),
        Kind::Color => {
            let a = j.as_array()?;
            let c = |i: usize| a.get(i).and_then(|x| x.as_f64()).map(|x| x as f32);
            Val::Color([c(0)?, c(1)?, c(2)?])
        }
        Kind::Str | Kind::Dir => Val::Str(j.as_str()?.to_string()),
        Kind::Font => Val::Font(j.get("family")?.as_str()?.to_string(), j.get("size")?.as_f64()?),
        Kind::ReadOnly => return None,
    })
}

fn file_text(s: &Store) -> String {
    let mut map = serde_json::Map::new();
    for (i, d) in DEFS.iter().enumerate() {
        if s.vals[i] != d.default_val() {
            map.insert(d.key(), to_json(d, &s.vals[i]));
        }
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(map)).unwrap_or_default()
}

/// Writes pending changes now (the dialog closing, the app quitting).
pub fn flush() {
    let (file, text) = {
        let mut s = store().write().unwrap();
        if s.dirty.take().is_none() {
            return;
        }
        let Some(f) = s.file.clone() else { return };
        (f, file_text(&s))
    };
    #[cfg(target_arch = "wasm32")]
    {
        let _ = file;
        if let Some(st) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = st.set_item(WEB_STORAGE_KEY, &text);
        }
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Written beside it, then renamed: a crash mid-write keeps the old.
        let tmp = file.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    }
}

/// Each frame: writes changes half a second after the last one (a dragged
/// value doesn't rewrite the file every frame).
pub fn tick() {
    let due = store().read().unwrap().dirty.is_some_and(|t| t.elapsed().as_secs_f32() > 0.5);
    if due {
        flush();
    }
}

pub fn get(class: &str, prop: &str) -> Option<Val> {
    let i = index(class, prop)?;
    Some(store().read().unwrap().vals[i].clone())
}

/// Sets a value (the dialog, settings() from Luau). Returns whether it changed.
pub fn set(class: &str, prop: &str, v: Val) -> bool {
    let Some(i) = index(class, prop) else { return false };
    if class == "RenderSettings" && prop == "GraphicsMode" {
        let Val::Enum(mode) = &v else { return false };
        if !crate::offscreen::graphics_mode_supported(*mode) {
            return false;
        }
    }
    {
        let mut s = store().write().unwrap();
        if s.vals[i] == v {
            return false;
        }
        s.vals[i] = v;
        s.dirty = Some(Instant::now());
    }
    apply(i);
    true
}

/// Every setting back to its default (Reset all settings).
pub fn reset_all() {
    {
        let mut s = store().write().unwrap();
        s.vals = DEFS.iter().map(Def::default_val).collect();
        s.dirty = Some(Instant::now());
    }
    apply_all();
}

/// Pushes a value into the engine parts that keep their own copy.
fn apply(i: usize) {
    let d = &DEFS[i];
    if (d.class, d.prop) == ("Studio", "Main Volume") {
        rustudio_engine::audio::set_studio_main(num("Studio", "Main Volume", 1.0) as f32);
    }
    if d.class == "RenderSettings" {
        match d.prop {
            "EditQualityLevel" => {
                let level = match get(d.class, d.prop) {
                    Some(Val::Enum(level)) => level.min(21) as u8,
                    _ => 21,
                };
                let saved_level = rustudio_render::quality::saved_quality_setting_for_level(level);
                let mut share = rustudio_engine::gui::share();
                share.editor_quality = Some(level);
                share.saved_quality = Some(saved_level);
            }
            "MeshPartDetailLevel" => {
                let level = match get(d.class, d.prop) {
                    Some(Val::Enum(level)) => level.min(10) as u8,
                    _ => 0,
                };
                rustudio_render::quality::set_mesh_part_detail_level(level);
            }
            "AutoFRMLevel" => {
                let level = num(d.class, d.prop, 21.0).round().clamp(1.0, 21.0) as u8;
                rustudio_render::quality::set_auto_frm_level(level);
            }
            "MeshCacheSize" => {
                let bytes = num(d.class, d.prop, 33_554_432.0).round().clamp(0.0, 1_073_741_824.0) as u64;
                rustudio_render::render::set_mesh_cache_size(bytes);
            }
            // ReloadAssets is a persistent watcher toggle. The frame loop
            // observes it and watches the content directory for file changes.
            "ReloadAssets" => {}
            _ => {}
        }
    }
}

fn apply_all() {
    for i in 0..DEFS.len() {
        apply(i);
    }
}

// ------------------------------------------------------------------ typed reads (the wired settings)

pub(crate) const GIZMO_PERCENT: std::ops::RangeInclusive<i32> = 50..=200;

pub(crate) fn gizmo_factor(prop: &str) -> f32 {
    let pct = num("Studio", prop, 100.0) as i32;
    pct.clamp(*GIZMO_PERCENT.start(), *GIZMO_PERCENT.end()) as f32 / 100.0
}

pub fn num(class: &str, prop: &str, or: f64) -> f64 {
    match get(class, prop) {
        Some(Val::Num(n)) if n.is_finite() => n,
        _ => or,
    }
}

pub fn flag(class: &str, prop: &str, or: bool) -> bool {
    match get(class, prop) {
        Some(Val::Bool(b)) => b,
        _ => or,
    }
}

pub fn color(class: &str, prop: &str, or: Color32) -> Color32 {
    match get(class, prop) {
        Some(Val::Color(c)) => color32(c),
        _ => or,
    }
}

/// A QFont setting's size in egui points (Studio's 10 pt = rustudio's
/// 13 px text, the size the editor used before the setting existed).
pub fn font_px(class: &str, prop: &str) -> f32 {
    match get(class, prop) {
        Some(Val::Font(_, pt)) if pt.is_finite() && pt > 0.0 => (pt as f32 * 1.3).clamp(6.0, 72.0),
        _ => 13.0,
    }
}

/// Adjusts the Script Editor font point size (`Studio` / `Font`) by `delta_pt`,
/// clamped to `6..=48` pt, preserving the configured font family name.
pub fn adjust_script_font_pt(delta_pt: f64) {
    let (fam, cur) = match get("Studio", "Font") {
        Some(Val::Font(f, pt)) if pt.is_finite() && pt > 0.0 => (f, pt),
        _ => ("Fira Mono".to_string(), 10.0),
    };
    let next = (cur + delta_pt).round().clamp(6.0, 48.0);
    if (next - cur).abs() > 1e-6 {
        set("Studio", "Font", Val::Font(fam, next));
        flush();
    }
}

/// Resets the Script Editor font point size back to the default `10 pt`.
pub fn reset_script_font_pt() {
    let fam = match get("Studio", "Font") {
        Some(Val::Font(f, _)) => f,
        _ => "Fira Mono".to_string(),
    };
    set("Studio", "Font", Val::Font(fam, 10.0));
    flush();
}

pub fn studio(prop: &str, or: f64) -> f64 {
    num("Studio", prop, or)
}

/// Studio Settings > Auto-Recovery > Auto-Recovery Enabled.
pub fn auto_recovery_enabled() -> bool {
    flag("Studio", "Auto-Recovery Enabled", true)
}

/// Studio Settings > Auto-Recovery > Auto-Recovery Interval (Minutes),
/// clamped to 1..=1440 minutes (default 5).
pub fn auto_recovery_interval_minutes() -> u32 {
    studio("Auto-Recovery Interval (Minutes)", 5.0)
        .round()
        .clamp(1.0, 1440.0) as u32
}

/// Studio Settings > Camera > Camera Speed: fly studs/s (mech::FLY_SPEED at 1.5).
pub fn fly_speed() -> f32 {
    rustudio_core::mech::FLY_BASE_STEP * studio("Camera Speed", rustudio_core::mech::CAMERA_SPEED as f64) as f32 * rustudio_core::mech::FLY_TICK_HZ
}

/// Camera > Shift Speed: the wheel's studs per notch with Shift, and the
/// fly speed factor with Shift.
pub fn camera_shift_speed() -> f32 {
    studio("Camera Shift Speed", rustudio_core::mech::FLY_SHIFT_FACTOR as f64) as f32
}

/// Camera > Scroll Speed: studs per wheel notch.
pub fn camera_scroll_speed() -> f32 {
    studio("Camera Mouse Wheel Speed", rustudio_core::mech::WHEEL_STEP as f64) as f32
}

/// Camera > Scroll Towards Cursor Position.
pub fn camera_zoom_to_mouse() -> bool {
    flag("Studio", "Camera Zoom to Mouse Position", rustudio_core::mech::WHEEL_ZOOM_TO_MOUSE)
}

/// Camera > Pan Speed (a factor, default 1).
pub fn camera_pan_speed() -> f32 {
    studio("Camera Pan Speed", 1.0).max(0.0) as f32
}

/// The Camera page as the camera reads it (camera.rs takes a CameraPrefs:
/// the store is not reachable from the renderer).
pub fn camera_prefs() -> rustudio_render::camera::CameraPrefs {
    rustudio_render::camera::CameraPrefs {
        fly_speed: fly_speed(),
        shift_speed: camera_shift_speed(),
        scroll_speed: camera_scroll_speed(),
        zoom_to_mouse: camera_zoom_to_mouse(),
        pan_speed: camera_pan_speed(),
        look_sensitivity: rustudio_core::rustudio_settings::camera_sensitivity(),
        invert_y: rustudio_core::rustudio_settings::camera_invert_y(),
    }
}

/// Script Editor > Theme: the colours the editor's highlighter uses.
pub struct ScriptColors {
    pub text: Color32,
    pub background: Color32,
    pub keyword: Color32,
    pub builtin: Color32,
    pub string: Color32,
    pub number: Color32,
    pub comment: Color32,
    pub operator: Color32,
}

pub fn script_colors() -> ScriptColors {
    let s = store().read().unwrap();
    let c = |prop: &str| match index("Studio", prop).map(|i| &s.vals[i]) {
        Some(Val::Color(c)) => color32(*c),
        _ => Color32::GRAY,
    };
    ScriptColors {
        text: c("Text Color"),
        background: c("Background Color"),
        keyword: c("Keyword Color"),
        builtin: c("Built-in Function Color"),
        string: c("String Color"),
        number: c("Number Color"),
        comment: c("Comment Color"),
        operator: c("Operator Color"),
    }
}

/// Selection > Selection Line Thickness (2 = mech::SELECTION_OUTLINE_PX).
pub fn selection_outline_px() -> f32 {
    (rustudio_core::mech::SELECTION_OUTLINE_PX * studio("Selection Line Thickness", 2.0) as f32 / 2.0).clamp(0.0, 32.0)
}

/// Selection > Hover Line Thickness (4 = mech::HOVER_OUTLINE_PX).
pub fn hover_outline_px() -> f32 {
    (rustudio_core::mech::HOVER_OUTLINE_PX * studio("Hover Line Thickness", 4.0) as f32 / 4.0).clamp(0.0, 32.0)
}

/// Studio shows Color3 as floor(c × 255).
fn byte(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0 + 1e-4).floor() as u8
}

fn color32(c: [f32; 3]) -> Color32 {
    Color32::from_rgb(byte(c[0]), byte(c[1]), byte(c[2]))
}

// ------------------------------------------------------------------ live values (Diagnostics)

/// Diagnostics' read-only rows: InstanceCount, PlayerCount, DataModel, JobCount.
static LIVE: RwLock<[i64; 4]> = RwLock::new([0, 0, 1, 0]);

pub fn set_live(v: [i64; 4]) {
    *LIVE.write().unwrap() = v;
}

pub fn live(prop: &str) -> Option<i64> {
    let l = *LIVE.read().unwrap();
    Some(match prop {
        "InstanceCount" => l[0],
        "PlayerCount" => l[1],
        "DataModel" => l[2],
        "JobCount" => l[3],
        _ => return None,
    })
}

pub fn version() -> String {
    format!("{} (rustudio)", env!("CARGO_PKG_VERSION"))
}

/// What a row shows in its value column.
pub fn shown(d: &Def, v: &Val) -> String {
    match (v, d.kind) {
        (_, Kind::ReadOnly) => match d.prop {
            "RobloxVersion" => version(),
            p => live(p).unwrap_or(0).to_string(),
        },
        (Val::Bool(b), _) => b.to_string(),
        (Val::Num(n), Kind::Int) => format!("{}", n.round() as i64),
        (Val::Num(n), _) => fmt_num(*n),
        (Val::Enum(e), Kind::Enum(_, items)) => {
            items.iter().find(|x| x.1 == *e).map(|x| x.2.to_string()).unwrap_or_else(|| e.to_string())
        }
        (Val::Enum(e), _) => e.to_string(),
        (Val::Color(c), _) => format!("[{}, {}, {}]", byte(c[0]), byte(c[1]), byte(c[2])),
        (Val::Str(s), _) => s.clone(),
        (Val::Font(f, pt), _) => format!("{f} : {}pt, Normal", fmt_num(*pt)),
    }
}

/// Qt's %g-like number: 1.5, 0.2, 15, 0.04.
fn fmt_num(n: f64) -> String {
    let s = format!("{:.6}", n);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// Parses what was typed into a row (None: keep the old value).
pub fn parse(d: &Def, text: &str) -> Option<Val> {
    let t = text.trim();
    Some(match d.kind {
        Kind::Int => Val::Num(t.parse::<f64>().ok().filter(|n| n.is_finite())?.round()),
        Kind::Float => Val::Num(t.parse::<f64>().ok().filter(|n| n.is_finite())?),
        Kind::Color => {
            let n: Vec<f32> = t
                .trim_matches(|c| c == '[' || c == ']')
                .split(',')
                .filter_map(|x| x.trim().parse::<f32>().ok())
                .collect();
            if n.len() != 3 {
                return None;
            }
            Val::Color([n[0] / 255.0, n[1] / 255.0, n[2] / 255.0].map(|x| x.clamp(0.0, 1.0)))
        }
        Kind::Str | Kind::Dir => Val::Str(text.to_string()),
        Kind::Font => {
            // "Family : 12pt, Normal" or just a size.
            let (fam, rest) = t.split_once(':').unwrap_or(("", t));
            let pt: f64 = rest.trim().trim_end_matches(", Normal").trim_end_matches("pt").trim().parse().ok()?;
            let fam = if fam.trim().is_empty() { "Fira Mono" } else { fam.trim() };
            Val::Font(fam.to_string(), pt.clamp(1.0, 96.0))
        }
        _ => return None,
    })
}

// ------------------------------------------------------------------ the dialog

/// Dynamic theme-aware colors for the Studio Settings dialog.
mod c {
    use egui::Color32;
    use rustudio_engine::theme;
    #[inline] pub fn bg() -> Color32 { theme::panel() }
    #[inline] pub fn list() -> Color32 { theme::menu_bar() }
    #[inline] pub fn list_sel() -> Color32 {
        if theme::is_dark() && theme::panel() == theme::defaults::PANEL {
            Color32::from_rgb(19, 35, 93)
        } else {
            theme::select_bg()
        }
    }
    #[inline] pub fn list_hover() -> Color32 { theme::hover_bg() }
    #[inline] pub fn search() -> Color32 { theme::panel_alt() }
    #[inline] pub fn row() -> Color32 { theme::panel_dark() }
    #[inline] pub fn row_hover() -> Color32 { theme::hover_bg() }
    #[inline] pub fn row_disabled() -> Color32 {
        if theme::is_dark() {
            theme::panel().lerp_to_gamma(theme::panel_dark(), 0.35)
        } else {
            theme::faint_bg()
        }
    }
    #[inline] pub fn row_disabled_hover() -> Color32 {
        if theme::is_dark() {
            theme::panel().lerp_to_gamma(theme::panel_dark(), 0.55)
        } else {
            theme::bg()
        }
    }
    #[inline] pub fn col_divider() -> Color32 {
        if theme::is_dark() { theme::panel() } else { theme::divider() }
    }
    #[inline] pub fn divider() -> Color32 { theme::divider() }
    #[inline] pub fn button() -> Color32 { theme::panel_alt() }
    #[inline] pub fn button_hover() -> Color32 { theme::active_tab() }
    #[inline] pub fn text() -> Color32 { theme::text() }
    #[inline] pub fn text_dim() -> Color32 { theme::text_dim() }
    #[inline] pub fn check_on() -> Color32 {
        if theme::is_dark() { theme::text() } else { theme::accent() }
    }
    #[inline] pub fn check_off() -> Color32 {
        if theme::is_dark() { theme::panel_alt() } else { theme::panel() }
    }
    #[inline] pub fn check_mark() -> Color32 {
        if theme::is_dark() { theme::panel_dark() } else { theme::selection_text() }
    }
    #[inline] pub fn warn() -> Color32 { theme::warn() }
    #[cfg(target_arch = "wasm32")]
    #[inline] pub fn select() -> Color32 { theme::select() }
    #[cfg(target_arch = "wasm32")]
    #[inline] pub fn success() -> Color32 { theme::success() }
}

const ROW_H: f32 = 22.0;
const LIST_ROW_H: f32 = 30.0;
const FONT: f32 = 12.0;

#[derive(Default)]
pub struct Dialog {
    pub open: bool,
    pub page: usize,
    pub search: String,
    /// Collapsed categories (page, category).
    collapsed: std::collections::HashSet<(usize, &'static str)>,
    /// The row being typed into and its text.
    editing: Option<(usize, String)>,
    confirm_reset: bool,
    /// Fill the window (the comparison captures, sized like Vinegar's).
    pub fill: bool,
    /// The dialog's rect last frame (captures, tests).
    pub rect: Option<Rect>,
    /// Scroll the grid here once (captures: "Script Editor/700").
    scroll_to: Option<f32>,
    /// What was clickable last frame and where (the self-test clicks these).
    pub hits: Vec<(Hit, Rect)>,
    /// Scroll this row (DEFS index) into view once, as a person scrolls to
    /// it (the self-test, when the window is too short for the page).
    pub reveal: Option<usize>,
    /// Set by the Diagnostics section's "Send Debug Report…" button.
    pub open_debug_report_requested: bool,
    /// Set by the Addons section's "Manage Addons…" button.
    pub open_manage_addons_requested: bool,
    /// Set by the Addons section's "Customize Theme…" button.
    pub open_theme_customizer_requested: bool,
    #[cfg(target_arch = "wasm32")]
    web_debug_tag: Option<String>,
    #[cfg(target_arch = "wasm32")]
    web_debug_feedback: Option<(String, Instant)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Page(usize),
    /// A row's value cell (DEFS index).
    Value(usize),
    /// A rustudio option's value cell (rustudio_settings::OPTS index).
    Opt(usize),
    Close,
}

impl Dialog {
    /// Where `h` was drawn last frame.
    pub fn hit(&self, h: Hit) -> Option<Rect> {
        self.hits.iter().find(|(x, _)| *x == h).map(|(_, r)| *r)
    }
}

impl Dialog {
    /// Opens on `page` ("Physics"; "Studio/600": scrolled 600 px down;
    /// "Studio?speed": searching for "speed").
    pub fn open_at(&mut self, page: &str, fill: bool) {
        self.open = true;
        self.fill = fill;
        let (page, query) = page.split_once('?').unwrap_or((page, ""));
        self.search = query.to_string();
        let (page, scroll) = page.split_once('/').unwrap_or((page, ""));
        self.scroll_to = scroll.parse().ok();
        if let Some(i) = PAGES.iter().position(|p| p.eq_ignore_ascii_case(page)) {
            self.page = i;
        }
    }

    fn matches(&self, d: &Def) -> bool {
        let q = self.search.trim().to_lowercase();
        q.is_empty() || d.label.to_lowercase().contains(&q)
    }


    pub fn ui(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let screen = crate::android_bridge::safe_rect_for(ctx);
        let mut open = true;
        let mut win = egui::Window::new("Studio Settings")
            .id(egui::Id::new("studio_settings_dialog"))
            .collapsible(false)
            .constrain_to(screen)
            .frame(egui::Frame::window(&ctx.global_style()).fill(c::bg()).inner_margin(egui::Margin::same(0)).corner_radius(0));
        if self.fill {
            win = win.title_bar(false).fixed_rect(screen);
        } else {
            win = win
                .open(&mut open)
                .resizable(true)
                .default_size(Vec2::new(900.0, 620.0).min(screen.size() - Vec2::splat(40.0)))
                .default_pos(screen.center() - Vec2::new(450.0, 310.0).min(screen.size() * 0.5 - Vec2::splat(20.0)));
        }
        let mut close = false;
        let resp = win.show(ctx, |ui| close = self.body(ui));
        self.rect = resp.map(|r| r.response.rect);
        if !open || close {
            self.open = false;
            self.editing = None;
            flush();
            rustudio_core::rustudio_settings::flush();
        }
    }

    /// The search bar, page list, grid and buttons; true when Close was pressed.
    fn body(&mut self, ui: &mut egui::Ui) -> bool {
        self.hits.clear();
        let full = ui.available_rect_before_wrap();
        let full = if full.height() < 200.0 { Rect::from_min_size(full.min, Vec2::new(full.width(), 560.0)) } else { full };
        ui.allocate_rect(full, Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, c::bg());

        // Search bar (Studio: 26 px, the magnifier, "Search...").
        let sr = Rect::from_min_size(full.min + Vec2::new(0.0, 10.0), Vec2::new(full.width(), 26.0));
        p.rect_filled(sr, 0.0, c::search());
        rustudio_engine::ti::paint(&p, Rect::from_center_size(Pos2::new(sr.min.x + 15.0, sr.center().y), Vec2::splat(16.0)), "search", c::text_dim());
        let te = Rect::from_min_max(Pos2::new(sr.min.x + 28.0, sr.min.y + 3.0), Pos2::new(sr.max.x - 26.0, sr.max.y - 3.0));
        let mut search = self.search.clone();
        ui.put(
            te,
            egui::TextEdit::singleline(&mut search)
                .id(egui::Id::new("studio_settings_search"))
                .hint_text(egui::RichText::new("Search...").color(c::text_dim()))
                .frame(egui::Frame::NONE)
                .font(FontId::proportional(FONT))
                .text_color(c::text()),
        );
        if !search.is_empty() {
            let xr = Rect::from_center_size(Pos2::new(sr.max.x - 14.0, sr.center().y), Vec2::splat(14.0));
            let x = ui.interact(xr, egui::Id::new("studio_settings_search_x"), Sense::click());
            rustudio_engine::ti::paint(&p, xr, "x", if x.hovered() { c::text() } else { c::text_dim() });
            if x.clicked() {
                search.clear();
            }
        }
        if search != self.search {
            self.search = search;
            self.editing = None;
        }

        // Pages that have a matching row; the shown page stays one of them.
        let mut visible: Vec<usize> = (0..PAGES.len())
            .filter(|&i| {
                DEFS.iter().any(|d| d.page == PAGES[i] && self.matches(d))
            })
            .collect();
        if !visible.contains(&self.page) {
            if let Some(&f) = visible.first() {
                self.page = f;
            }
        }

        let top = sr.max.y + 6.0;
        let bottom = full.max.y - 44.0;
        let list_w = (full.width() / 3.0).round();
        let list = Rect::from_min_max(Pos2::new(full.min.x, top), Pos2::new(full.min.x + list_w, bottom));
        p.rect_filled(list, 0.0, c::list());
        for (n, &i) in visible.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(list.min.x, list.min.y + n as f32 * LIST_ROW_H), Vec2::new(list_w, LIST_ROW_H));
            let resp = ui.interact(r, egui::Id::new(("studio_settings_page", i)), Sense::click());
            self.hits.push((Hit::Page(i), r));
            if i == self.page {
                p.rect_filled(r, 0.0, c::list_sel());
            } else if resp.hovered() {
                p.rect_filled(r, 0.0, c::list_hover());
            }
            p.text(Pos2::new(r.min.x + 4.0, r.center().y), egui::Align2::LEFT_CENTER, page_name(i), FontId::proportional(FONT), c::text());
            if resp.clicked() && i != self.page {
                self.page = i;
                self.editing = None;
            }
        }

        let grid = Rect::from_min_max(Pos2::new(list.max.x + 5.0, top), Pos2::new(full.max.x - 2.0, bottom));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(grid).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(grid);
        let mut area = egui::ScrollArea::vertical()
            .id_salt(("studio_settings_grid", self.page, self.search.clone()))
            .auto_shrink([false, false]);
        if let Some(y) = self.scroll_to.take() {
            area = area.vertical_scroll_offset(y);
        }
        area.show(&mut child, |ui| self.grid(ui));

        // Buttons.
        let mut close = false;
        let font = FontId::proportional(FONT);
        let button = |ui: &mut egui::Ui, r: Rect, id: &str, text: &str| {
            let resp = ui.interact(r, egui::Id::new(id), Sense::click());
            let fill = if resp.hovered() { c::button_hover() } else { c::button() };
            ui.painter().rect(
                r,
                2.0,
                fill,
                egui::Stroke::new(1.0, c::divider()),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, font.clone(), c::text());
            resp.clicked()
        };
        let by = full.max.y - 22.0;
        let rw = ui.fonts_mut(|f| f.layout_no_wrap("Reset all settings".into(), font.clone(), c::text()).size().x) + 10.0;
        if button(ui, Rect::from_center_size(Pos2::new(full.min.x + 4.0 + rw / 2.0, by), Vec2::new(rw, 24.0)), "studio_settings_reset", "Reset all settings") {
            self.confirm_reset = true;
        }
        let close_r = Rect::from_center_size(Pos2::new(full.max.x - 4.0 - 37.0, by), Vec2::new(74.0, 24.0));
        self.hits.push((Hit::Close, close_r));
        if button(ui, close_r, "studio_settings_close", "Close") {
            close = true;
        }
        if self.confirm_reset {
            self.reset_confirm(ui.ctx());
        }
        close
    }

    fn reset_confirm(&mut self, ctx: &egui::Context) {
        egui::Modal::new(egui::Id::new("studio_settings_reset_confirm")).show(ctx, |ui| {
            ui.set_width(320.0);
            ui.label(egui::RichText::new("Reset Settings").strong());
            ui.add_space(6.0);
            ui.label("Reset every Studio setting to its default?");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Reset All Settings").clicked() {
                    reset_all();
                    self.editing = None;
                    self.confirm_reset = false;
                }
                if ui.button("Cancel").clicked() {
                    self.confirm_reset = false;
                }
            });
        });
    }

    fn grid(&mut self, ui: &mut egui::Ui) {
        let page = PAGES[self.page];
        let rows: Vec<usize> = (0..DEFS.len())
            .filter(|&i| {
                grid_visible(&DEFS[i], page) && self.matches(&DEFS[i])
            })
            .collect();
        let w = ui.available_width();
        let font = FontId::proportional(FONT);
        // The value column starts after the page's widest label (Qt sizes
        // the first column to its contents).
        let label_w = rows
            .iter()
            .map(|&i| ui.fonts_mut(|f| f.layout_no_wrap(DEFS[i].label.to_string(), font.clone(), c::text()).size().x))
            .fold(0.0f32, f32::max);
        let col = (22.0 + label_w + 8.0).min((w * 0.55).max(120.0));
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let mut cat = "";
        for &i in &rows {
            let d = &DEFS[i];
            if d.cat != cat {
                cat = d.cat;
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, ROW_H), Sense::click());
                let open = !self.collapsed.contains(&(self.page, cat));
                paint_category(ui, r, cat, open);
                if resp.clicked() {
                    if open {
                        self.collapsed.insert((self.page, cat));
                    } else {
                        self.collapsed.remove(&(self.page, cat));
                    }
                }
            }
            if self.collapsed.contains(&(self.page, d.cat)) {
                continue;
            }
            self.row(ui, i, w, col);
        }
    }

    fn row(&mut self, ui: &mut egui::Ui, i: usize, w: f32, col: f32) {
        self.row_inner(ui, i, w, col);
    }

    fn row_inner(&mut self, ui: &mut egui::Ui, i: usize, w: f32, col: f32) {
        const NO_EFFECT_TIP: &str = "No effect in rustudio yet (scripts can still read it through settings())";
        let d = &DEFS[i];
        let stored_only = !has_effect(d) && !(d.class == "RenderSettings" && d.prop == "Enable VR Mode") && !matches!(d.kind, Kind::ReadOnly);
        let no_effect = d.class == "RenderSettings" && d.prop == "Enable VR Mode";
        let no_effect_tip = match (d.class, d.prop) {
            ("RenderSettings", "Enable VR Mode") => "VR input, stereo rendering and headset presentation are not supported by the current renderer.",
            _ => NO_EFFECT_TIP,
        };
        let status_tip = if stored_only {
            "This value is editable, saved and available through settings(), but Rustudio does not yet emulate its native Studio behavior."
        } else {
            no_effect_tip
        };
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, ROW_H), Sense::click());
        let inner = Rect::from_min_max(r.min, Pos2::new(r.max.x, r.max.y - 1.0));
        let p = ui.painter().clone();
        let row_bg = if no_effect {
            if resp.hovered() { c::row_disabled_hover() } else { c::row_disabled() }
        } else if resp.hovered() {
            c::row_hover()
        } else {
            c::row()
        };
        p.rect_filled(inner, 0.0, row_bg);
        if !rustudio_engine::theme::is_dark() {
            p.hline(inner.x_range(), inner.max.y, egui::Stroke::new(1.0, c::col_divider().gamma_multiply(0.55)));
        }
        // The column divider.
        p.vline(r.min.x + col - 4.0, inner.y_range(), egui::Stroke::new(1.0, c::col_divider()));
        let ro = matches!(d.kind, Kind::ReadOnly);
        let dim = ro || no_effect || stored_only;
        let tc = if dim { c::text_dim() } else { c::text() };
        let font = FontId::proportional(FONT);
        let label_rect = Rect::from_min_max(
            Pos2::new(r.min.x + 22.0, inner.min.y),
            Pos2::new((r.min.x + col - 6.0).max(r.min.x + 22.0), inner.max.y),
        );
        let label_elided = paint_elided_text(ui, &p, label_rect, d.label, &font, tc);
        if label_elided && (no_effect || stored_only) {
            resp.on_hover_text(format!("{}\n\n{status_tip}", d.label));
        } else if label_elided {
            resp.on_hover_text(d.label);
        } else if no_effect || stored_only {
            resp.on_hover_text(status_tip);
        }
        let v = store().read().unwrap().vals[i].clone();
        let vx = r.min.x + col;
        let vr = Rect::from_min_max(Pos2::new(vx, inner.min.y), inner.max);
        let vresp = ui.interact(vr, egui::Id::new(("studio_settings_value", i)), Sense::click());
        if self.reveal == Some(i) {
            // (the grid's scroll offset next frame: the row a third down)
            self.reveal = None;
            let in_content = r.min.y - ui.min_rect().min.y;
            self.scroll_to = Some((in_content - ui.clip_rect().height() / 3.0).max(0.0));
        }
        if ui.clip_rect().intersects(vr) {
            self.hits.push((Hit::Value(i), vr.intersect(ui.clip_rect())));
        }
        if d.cat == "Transform Gizmos" {
            let mut child = ui.new_child(
                egui::UiBuilder::new().id_salt(("gizmo", i))
                    .max_rect(vr.shrink2(Vec2::new(4.0, 1.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.spacing_mut().item_spacing.x = 5.0;
            match v {
                Val::Num(n) => {
                    let mut percent = n as i32;
                    child.spacing_mut().slider_width = (child.available_width() - 110.0).clamp(32.0, 180.0);
                    if child.add(egui::Slider::new(&mut percent, GIZMO_PERCENT).suffix("%")).changed() {
                        set(d.class, d.prop, Val::Num(percent as f64));
                    }
                }
                Val::Color(rgb) => {
                    let mut bytes = rgb.map(byte);
                    if egui::color_picker::color_edit_button_srgb(&mut child, &mut bytes).changed() {
                        set(d.class, d.prop, Val::Color(bytes.map(|x| x as f32 / 255.0)));
                    }
                    child.label(shown(d, &v));
                }
                _ => unreachable!(),
            }
            if v != d.default_val() && child.small_button("Reset").clicked() {
                set(d.class, d.prop, d.default_val());
            }
            return;
        }
        let mut value_tip: Option<String> = None;
        match (d.kind, &v) {
            (Kind::Bool, Val::Bool(b)) => {
                let br = Rect::from_center_size(Pos2::new(vx + 10.0, r.center().y), Vec2::splat(15.0));
                if *b {
                    let on_fill = if dim { c::text_dim() } else { c::check_on() };
                    p.rect_filled(br, 2.0, on_fill);
                    rustudio_engine::ti::paint(&p, br.shrink(1.0), "check", c::check_mark());
                } else {
                    p.rect(br, 2.0, c::check_off(), egui::Stroke::new(1.0, c::divider()), egui::StrokeKind::Inside);
                }
                if vresp.clicked() && !no_effect {
                    set(d.class, d.prop, Val::Bool(!b));
                }
            }
            (Kind::Enum(_, items), Val::Enum(e)) => {
                let full_val = shown(d, &v);
                let text_rect = Rect::from_min_max(Pos2::new(vx + 3.0, inner.min.y), Pos2::new(inner.max.x - 2.0, inner.max.y));
                if paint_elided_text(ui, &p, text_rect, &full_val, &font, tc) {
                    value_tip = Some(full_val.clone());
                }
                let id = egui::Id::new(("studio_settings_enum", i));
                if vresp.clicked() && !no_effect {
                    egui::Popup::open_id(ui.ctx(), id);
                }
                let width = vr.width().clamp(140.0, 320.0);
                let graphics_mode = d.class == "RenderSettings" && d.prop == "GraphicsMode";
                if graphics_mode {
                    value_tip = Some(if crate::offscreen::graphics_mode_overridden_by_environment() {
                        format!("{full_val} — overridden by WGPU_BACKEND")
                    } else {
                        format!("{full_val} — restart required")
                    });
                }
                let mut picked = None;
                egui::Popup::new(id, ui.ctx().clone(), egui::PopupAnchor::Position(vr.left_bottom()), ui.layer_id())
                    .kind(egui::PopupKind::Menu)
                    .open_memory(None)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                    .width(width)
                    .frame(egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(2)).corner_radius(0))
                    .show(|ui| {
                        ui.set_width(width - 4.0);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        egui::ScrollArea::vertical().max_height(19.0 * 12.0).auto_shrink([false, true]).show(ui, |ui| {
                            for (_, n, s) in items.iter() {
                                let supported = !graphics_mode || crate::offscreen::graphics_mode_supported(*n);
                                let env_override = graphics_mode
                                    && crate::offscreen::graphics_mode_overridden_by_environment();
                                let selectable = supported && !env_override;
                                let (ir, iresp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 19.0), Sense::click());
                                if *n == *e || (selectable && iresp.hovered()) {
                                    ui.painter().rect_filled(ir, 0.0, if *n == *e { c::list_sel() } else { c::list_hover() });
                                }
                                ui.painter().text(
                                    Pos2::new(ir.min.x + 6.0, ir.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    *s,
                                    FontId::proportional(FONT),
                                    if selectable { c::text() } else { c::text_dim() },
                                );
                                if !supported {
                                    iresp.on_hover_text(crate::offscreen::graphics_mode_unsupported_reason(*n));
                                } else if env_override {
                                    iresp.on_hover_text("WGPU_BACKEND is set, so it overrides this setting.");
                                } else if iresp.clicked() {
                                    picked = Some(*n);
                                }
                            }
                        });
                    });
                if let Some(n) = picked {
                    set(d.class, d.prop, Val::Enum(n));
                }
            }
            (Kind::ReadOnly, _) => {
                let full_val = shown(d, &v);
                let text_rect = Rect::from_min_max(Pos2::new(vx + 3.0, inner.min.y), Pos2::new(inner.max.x - 2.0, inner.max.y));
                if paint_elided_text(ui, &p, text_rect, &full_val, &font, c::text_dim()) {
                    value_tip = Some(full_val);
                }
            }
            _ => {
                // Typed values: the text, or a line edit while editing.
                let mut tx = vx + 3.0;
                if let Val::Color(cv) = &v {
                    let sw = Rect::from_center_size(Pos2::new(vx + 8.0, r.center().y), Vec2::splat(10.0));
                    p.rect(sw, 1.0, color32(*cv), egui::Stroke::new(1.0, c::divider()), egui::StrokeKind::Outside);
                    tx = vx + 19.0;
                }
                let editing = self.editing.as_ref().is_some_and(|(e, _)| *e == i);
                if editing {
                    let er = Rect::from_min_max(Pos2::new(tx - 2.0, inner.min.y + 1.0), Pos2::new(inner.max.x - 2.0, inner.max.y - 1.0));
                    let mut text = self.editing.as_ref().map(|(_, t)| t.clone()).unwrap_or_default();
                    let id = egui::Id::new(("studio_settings_edit", i));
                    let te = ui.put(
                        er,
                        egui::TextEdit::singleline(&mut text).id(id).font(font.clone()).margin(egui::Margin::symmetric(2, 1)),
                    );
                    if !te.has_focus() && !te.lost_focus() {
                        te.request_focus();
                    }
                    let enter = ui.input(|inp| inp.key_pressed(egui::Key::Enter));
                    let esc = ui.input(|inp| inp.key_pressed(egui::Key::Escape));
                    if esc {
                        self.editing = None;
                    } else if te.lost_focus() || enter {
                        if let Some(nv) = parse(d, &text) {
                            set(d.class, d.prop, nv);
                        }
                        self.editing = None;
                    } else {
                        self.editing = Some((i, text));
                    }
                } else {
                    let full_val = shown(d, &v);
                    let text_rect = Rect::from_min_max(Pos2::new(tx, inner.min.y), Pos2::new(inner.max.x - 2.0, inner.max.y));
                    let elided = paint_elided_text(ui, &p, text_rect, &full_val, &font, tc);
                    if elided || matches!(d.kind, Kind::Dir) {
                        value_tip = Some(full_val);
                    }
                    if vresp.clicked() && !no_effect {
                        let start = match &v {
                            Val::Num(_) | Val::Color(_) | Val::Font(..) => shown(d, &v),
                            Val::Str(s) => s.clone(),
                            _ => String::new(),
                        };
                        self.editing = Some((i, start));
                    }
                }
            }
        }
        match (value_tip, no_effect || stored_only) {
            (Some(val), true) if !val.is_empty() => {
                vresp.on_hover_text(format!("{val}\n\n{status_tip}"));
            }
            (Some(val), false) if !val.is_empty() => {
                let tip = if d.class == "RenderSettings" && d.prop == "GraphicsMode" {
                    format!("{val}\nChanges take effect after restarting Rustudio.")
                } else {
                    val
                };
                vresp.on_hover_text(tip);
            }
            (_, true) => {
                vresp.on_hover_text(status_tip);
            }
            _ => {
                if d.class == "RenderSettings" && d.prop == "GraphicsMode" {
                    vresp.on_hover_text("Graphics backend changes take effect after restarting Rustudio.");
                }
            }
        }
    }
}

// ------------------------------------------------------------------ the rustudio page

const DESC_FONT: f32 = 11.0;

impl Dialog {
    /// rustudio's own options (crates/rustudio-core/src/rustudio_settings.rs): the grid's look,
    /// each row followed by its description; a row an environment variable
    /// overrides shows that and can't be changed.
    fn addons_extras(&mut self, ui: &mut egui::Ui, w: f32) {
        let frame = egui::Frame::new()
            .fill(c::row())
            .corner_radius(0)
            .inner_margin(egui::Margin { left: 22, right: 10, top: 6, bottom: 8 });
        frame.show(ui, |ui| {
            ui.set_width((w - 32.0).max(160.0));
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            ui.horizontal(|ui| {
                if ui.small_button("Customize Theme…").clicked() {
                    self.open_theme_customizer_requested = true;
                }
                if ui.small_button("Manage Addons…").clicked() {
                    self.open_manage_addons_requested = true;
                }
                ui.label(
                    egui::RichText::new("Tweak colors live, or browse and manage theme addons")
                        .size(DESC_FONT)
                        .color(c::text_dim()),
                );
            });
        });
    }

    fn debug_logging_extras(&mut self, ui: &mut egui::Ui, w: f32) {
        let frame = egui::Frame::new()
            .fill(c::row())
            .corner_radius(0)
            .inner_margin(egui::Margin { left: 22, right: 10, top: 6, bottom: 8 });
        #[cfg(target_arch = "wasm32")]
        {
            if let Some((_, at)) = &self.web_debug_feedback {
                if at.elapsed().as_secs_f32() > 3.5 {
                    self.web_debug_feedback = None;
                }
            }
            let enabled = crate::debug_report::web_is_enabled();
            let tag = self
                .web_debug_tag
                .get_or_insert_with(crate::debug_report::web_get_tag);
            let mut tag_buf = tag.clone();
            let mut copy_id: Option<String> = None;
            let mut copy_logs = false;
            let mut flush_now = false;
            let mut tag_changed = false;
            let mut open_modal = false;

            frame.show(ui, |ui| {
                ui.set_width((w - 32.0).max(160.0));
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Tag / Username:").size(FONT).color(c::text()));
                    let te = ui.add(
                        egui::TextEdit::singleline(&mut tag_buf)
                            .desired_width(150.0)
                            .font(FontId::proportional(FONT))
                            .hint_text("optional (e.g. discord)"),
                    );
                    if te.changed() {
                        let clean = rustudio_core::log::sanitize_tag(&tag_buf);
                        tag_buf = clean;
                        tag_changed = true;
                    }
                });
                let sid = crate::debug_report::web_get_sid();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Session ID:").size(FONT).color(c::text()));
                    if enabled && !sid.is_empty() {
                        ui.label(
                            egui::RichText::new(&sid)
                                .monospace()
                                .size(FONT)
                                .color(c::select()),
                        );
                        if ui.small_button("Copy ID").clicked() {
                            copy_id = Some(sid.clone());
                        }
                    } else {
                        ui.label(
                            egui::RichText::new("(enable Debug logging above)")
                                .size(DESC_FONT)
                                .color(c::text_dim()),
                        );
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Copy Debug Logs").clicked() {
                        copy_logs = true;
                    }
                    if ui
                        .add_enabled(enabled, egui::Button::new("Send Snapshot / Flush").small())
                        .clicked()
                    {
                        flush_now = true;
                    }
                    if ui.small_button("Open Debug Report…").clicked() {
                        open_modal = true;
                    }
                });
                if let Some((msg, _)) = &self.web_debug_feedback {
                    ui.label(
                        egui::RichText::new(msg)
                            .size(DESC_FONT)
                            .color(c::success()),
                    );
                }
            });

            if tag_changed {
                self.web_debug_tag = Some(tag_buf.clone());
                crate::debug_report::web_set_config(enabled, &tag_buf);
            }
            if let Some(id) = copy_id {
                ui.ctx().copy_text(id.clone());
                crate::android_bridge::clipboard_set(&id);
                self.web_debug_feedback = Some((format!("Copied ID: {id}"), Instant::now()));
            }
            if copy_logs {
                let ok = crate::debug_report::web_copy_logs();
                self.web_debug_feedback = Some((
                    if ok { "Copied debug logs" } else { "No logs copied" }.to_string(),
                    Instant::now(),
                ));
            }
            if flush_now {
                let ok = crate::debug_report::web_flush_now();
                self.web_debug_feedback = Some((
                    if ok { "Snapshot flushed" } else { "Could not flush snapshot" }.to_string(),
                    Instant::now(),
                ));
            }
            if open_modal {
                self.open_debug_report_requested = true;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            frame.show(ui, |ui| {
                ui.set_width((w - 32.0).max(160.0));
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                ui.horizontal(|ui| {
                    if ui.small_button("Send Debug Report…").clicked() {
                        self.open_debug_report_requested = true;
                    }
                    ui.label(
                        egui::RichText::new("Preview, copy, save, or send a scrubbed report")
                            .size(DESC_FONT)
                            .color(c::text_dim()),
                    );
                });
            });
        }
    }
}

/// Truncates `text` with a trailing `…` so its rendered width fits within `max_w`.
/// Returns `(display_text, was_elided)`.
fn elide_text(ui: &egui::Ui, text: &str, font: &FontId, color: Color32, max_w: f32) -> (String, bool) {
    if text.is_empty() || max_w <= 0.0 {
        return (String::new(), !text.is_empty());
    }
    let full_w = ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), font.clone(), color).size().x);
    if full_w <= max_w {
        return (text.to_string(), false);
    }
    let ellipsis = "…";
    let ell_w = ui.fonts_mut(|f| f.layout_no_wrap(ellipsis.to_string(), font.clone(), color).size().x);
    if ell_w >= max_w {
        return (ellipsis.to_string(), true);
    }
    let boundaries: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let (mut lo, mut hi) = (0usize, boundaries.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let end = if mid == boundaries.len() { text.len() } else { boundaries[mid] };
        let candidate = format!("{}{ellipsis}", &text[..end]);
        let w = ui.fonts_mut(|f| f.layout_no_wrap(candidate, font.clone(), color).size().x);
        if w <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let end = if lo == boundaries.len() { text.len() } else { boundaries[lo] };
    (format!("{}{ellipsis}", text[..end].trim_end()), true)
}

/// Paints `text` left-aligned inside `rect`, eliding with `…` and clipping to `rect`.
/// Returns `true` when the text had to be elided.
fn paint_elided_text(
    ui: &egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    text: &str,
    font: &FontId,
    color: Color32,
) -> bool {
    let max_w = (rect.width() - 4.0).max(0.0);
    let (shown_text, elided) = elide_text(ui, text, font, color, max_w);
    let clipped = p.with_clip_rect(rect.intersect(p.clip_rect()));
    clipped.text(
        Pos2::new(rect.min.x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        shown_text,
        font.clone(),
        color,
    );
    elided
}

/// A grid category header: the caret and the spaced bold name.
fn paint_category(ui: &egui::Ui, r: Rect, cat: &str, open: bool) {
    let p = ui.painter();
    let tri = Rect::from_center_size(Pos2::new(r.min.x + 9.0, r.center().y), Vec2::splat(12.0));
    rustudio_engine::ti::paint(p, tri, if open { "caret-down-filled" } else { "caret-right-filled" }, c::text());
    let mut job = egui::text::LayoutJob::default();
    job.append(
        cat,
        0.0,
        egui::TextFormat {
            font_id: FontId::new(FONT, egui::FontFamily::Name("bold".into())),
            color: c::text(),
            extra_letter_spacing: 1.5,
            ..Default::default()
        },
    );
    let g = ui.fonts_mut(|f| f.layout_job(job));
    p.galley(Pos2::new(r.min.x + 22.0, r.center().y - g.size().y / 2.0), g, c::text());
}

// ------------------------------------------------------------------ Luau (settings())

/// Reads settings().<item>.<member> for a row in the store: None for
/// members the dialog doesn't have (the generic path answers those).
pub fn lua_get(lua: &mlua::Lua, class: &str, key: &str) -> mlua::Result<Option<mlua::Value>> {
    use mlua::Value;
    let Some(i) = index(class, key) else { return Ok(None) };
    let d = &DEFS[i];
    let v = store().read().unwrap().vals[i].clone();
    let rt_err = |m: String| mlua::Error::RuntimeError(m);
    Ok(Some(match (d.kind, v) {
        (Kind::ReadOnly, _) => match key {
            "RobloxVersion" => Value::String(lua.create_string(version())?),
            k => rustudio_engine::lua_int(live(k).unwrap_or(0)),
        },
        // Qt types have no Luau form (Studio: "Unable to get property Font, type QFont").
        (Kind::Font, _) => return Err(rt_err(format!("Unable to get property {key}, type QFont"))),
        (Kind::Dir, _) => return Err(rt_err(format!("Unable to get property {key}, type QDir"))),
        (Kind::Bool, Val::Bool(b)) => Value::Boolean(b),
        (Kind::Int, Val::Num(n)) => rustudio_engine::lua_int(n.round() as i64),
        (Kind::Float, Val::Num(n)) => Value::Number(n),
        // Theme is a StudioTheme object and DisplayLanguage a string in
        // Studio; rustudio has neither object, so they're left unanswered.
        (Kind::Enum(en, _), Val::Enum(_)) if en == "StudioTheme" || en == "Language" => return Ok(None),
        (Kind::Enum(en, _), Val::Enum(e)) => match rustudio_engine::ltypes::LEnumItem::from_value(en, e) {
            Some(item) => rustudio_engine::ltypes::enum_value(lua, item)?,
            None => return Ok(None),
        },
        (Kind::Color, Val::Color(c)) => Value::UserData(lua.create_userdata(rustudio_engine::ltypes::LColor3(c))?),
        (Kind::Str, Val::Str(s)) => Value::String(lua.create_string(s)?),
        _ => return Ok(None),
    }))
}

/// settings().<item>.<member> = value: Ok(Some(changed)) when the store took
/// it (changed: the stored value differs), None for a member without a row.
pub fn lua_set(class: &str, key: &str, value: &mlua::Value) -> mlua::Result<Option<bool>> {
    use mlua::Value;
    let Some(i) = index(class, key) else { return Ok(None) };
    let d = &DEFS[i];
    let bad = |want: &str| {
        mlua::Error::RuntimeError(format!("Unable to assign property {key}. {want} expected, got {}", value.type_name()))
    };
    let num = |v: &Value| -> Option<f64> {
        match v {
            Value::Integer(n) => Some(*n as f64),
            Value::Number(n) => Some(*n),
            // Studio converts a string; one that isn't a number reads as 0.
            Value::String(s) => Some(s.to_str().ok()?.trim().parse::<f64>().unwrap_or(0.0)),
            _ => None,
        }
    };
    let nv = match d.kind {
        Kind::ReadOnly => {
            return Err(mlua::Error::RuntimeError(format!("Unable to assign property {key}. Property is read only")));
        }
        Kind::Font | Kind::Dir => return Ok(None),
        // Studio takes any value for a bool setting (truthiness) and reads
        // anything that isn't a number or a numeric string as 0 for a number
        // one (api-walk: write-table ok's bool rule).
        Kind::Bool => Val::Bool(!matches!(value, Value::Nil | Value::Boolean(false))),
        Kind::Int => Val::Num(num(value).unwrap_or(0.0).trunc()),
        Kind::Float => Val::Num(num(value).unwrap_or(0.0)),
        Kind::Str => match value {
            Value::String(s) => Val::Str(s.to_str()?.to_string()),
            Value::Integer(_) | Value::Number(_) => Val::Str(num(value).map(|n| n.to_string()).unwrap_or_default()),
            _ => return Err(bad("string")),
        },
        Kind::Enum(en, items) => {
            if en == "StudioTheme" || en == "Language" {
                return Ok(None);
            }
            let e = enum_from_lua(value, en, items).ok_or_else(|| match value {
                Value::UserData(_) | Value::Integer(_) | Value::Number(_) | Value::String(_) => bad(&format!("Enum.{en}")),
                _ => bad("EnumItem, number, or string"),
            })?;
            if !items.iter().any(|x| x.1 == e) {
                return Err(bad(&format!("Enum.{en}")));
            }
            if d.class == "RenderSettings" && d.prop == "GraphicsMode"
                && !crate::offscreen::graphics_mode_supported(e)
            {
                return Err(mlua::Error::RuntimeError(format!(
                    "Unable to assign property {key}. {}",
                    crate::offscreen::graphics_mode_unsupported_reason(e)
                )));
            }
            Val::Enum(e)
        }
        Kind::Color => match value {
            Value::UserData(u) if u.borrow::<rustudio_engine::ltypes::LColor3>().is_ok() => Val::Color(u.borrow::<rustudio_engine::ltypes::LColor3>()?.0),
            _ => return Err(bad("Color3")),
        },
    };
    let changed = set(class, key, nv);
    Ok(Some(changed))
}

/// The store as the engine sees it (crates/rustudio-engine/src/domains/settings_host.rs): the hook
/// `init` installs, for the settings() items the `services` domain answers
/// and the runtime's ScriptTimeoutLength. One for the process.
struct Host;

static HOST: Host = Host;

impl rustudio_engine::runtime::domains::settings_host::StudioSettingsHost for Host {
    fn lua_get(&self, lua: &mlua::Lua, class: &str, key: &str) -> mlua::Result<Option<mlua::Value>> {
        lua_get(lua, class, key)
    }

    fn lua_set(&self, class: &str, key: &str, value: &mlua::Value) -> mlua::Result<Option<bool>> {
        lua_set(class, key, value)
    }

    fn num(&self, class: &str, prop: &str, or: f64) -> f64 {
        num(class, prop, or)
    }

    fn set_editor_quality_level(&self, level: u8) {
        set("RenderSettings", "EditQualityLevel", Val::Enum(u32::from(level.min(21))));
    }
}

/// An EnumItem of `en`, its number, or an item's name.
fn enum_from_lua(v: &mlua::Value, en: &str, items: &[(&str, u32, &str)]) -> Option<u32> {
    match v {
        mlua::Value::UserData(u) => {
            let e = u.borrow::<rustudio_engine::ltypes::LEnumItem>().ok()?;
            (e.enum_type == en).then_some(e.value)
        }
        mlua::Value::Integer(n) => u32::try_from(*n).ok(),
        mlua::Value::Number(n) if n.fract() == 0.0 && *n >= 0.0 => Some(*n as u32),
        mlua::Value::String(s) => {
            let s = s.to_str().ok()?;
            items.iter().find(|x| x.0 == &*s).map(|x| x.1)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn has_effect_names_exist() {
        for (c, p) in super::HAS_EFFECT {
            assert!(super::index(c, p).is_some(), "{c}.{p}");
        }
    }

    use super::*;

    #[test]
    fn schema_is_consistent() {
        // One row per member; every page listed; the dialog's counts.
        let mut seen = std::collections::HashSet::new();
        for d in DEFS {
            assert!(seen.insert((d.class, d.prop)), "{}.{} twice", d.class, d.prop);
            assert!(PAGES.contains(&d.page), "{}", d.page);
            assert!(rustudio_engine::runtime::domains::settings_host::is_item_class(d.class), "{}", d.class);
        }
        let count = |p: &str| DEFS.iter().filter(|d| d.page == p).count();
        assert_eq!(count("Selection"), 30);
        assert_eq!(count("Diagnostics"), 8);
        assert_eq!(count("Network"), 13);
        assert_eq!(count("Rendering"), 11);
        // Studio's defaults as Vinegar answered them.
        assert_eq!(DEFS[index("Studio", "Camera Speed").unwrap()].default_val(), Val::Num(1.5));
        assert_eq!(shown(&DEFS[index("Studio", "Select Color").unwrap()], &DEFS[index("Studio", "Select Color").unwrap()].default_val()), "[25, 153, 255]");
        assert_eq!(shown(&DEFS[index("Studio", "Hover Over Color").unwrap()], &DEFS[index("Studio", "Hover Over Color").unwrap()].default_val()), "[178, 229, 255]");
        let d = &DEFS[index("Studio", "Output Font").unwrap()];
        assert_eq!(shown(d, &d.default_val()), "Fira Mono : 10pt, Normal");
        let d = &DEFS[index("RenderSettings", "EditQualityLevel").unwrap()];
        assert_eq!(shown(d, &d.default_val()), "Level 21");
        let d = &DEFS[index("PhysicsSettings", "PhysicsEnvironmentalThrottle").unwrap()];
        assert_eq!(shown(d, &d.default_val()), "Default Auto");
        let d = &DEFS[index("Studio", "Line Thickness").unwrap()];
        assert_eq!(shown(d, &d.default_val()), "0.04");
    }

    #[test]
    fn editor_quality_level_is_active_and_drives_renderer_and_play_bar() {
        let i = index("RenderSettings", "EditQualityLevel").unwrap();
        let d = &DEFS[i];
        assert!(has_effect(d), "Editor Quality Level must not be disabled");

        let previous_value = get("RenderSettings", "EditQualityLevel").unwrap();
        let previous_share = {
            let share = rustudio_engine::gui::share();
            (share.editor_quality, share.saved_quality)
        };
        set("RenderSettings", "EditQualityLevel", Val::Enum(15));
        {
            let share = rustudio_engine::gui::share();
            assert_eq!(share.editor_quality, Some(15));
            assert_eq!(share.saved_quality, Some(8));
        }
        set("RenderSettings", "EditQualityLevel", Val::Enum(21));
        {
            let share = rustudio_engine::gui::share();
            assert_eq!(share.editor_quality, Some(21));
            assert_eq!(share.saved_quality, Some(10));
        }
        set("RenderSettings", "EditQualityLevel", previous_value);
        let mut share = rustudio_engine::gui::share();
        share.editor_quality = previous_share.0;
        share.saved_quality = previous_share.1;
    }

    #[test]
    fn editor_and_play_quality_stay_synchronized_live() {
        use rustudio_core::doc::Document;
        use rustudio_engine::runtime::{security::{with_main_identity, COMMAND, CORE}, RunMode, Side, World};

        crate::studio_hooks::install();
        let previous_value = get("RenderSettings", "EditQualityLevel").unwrap();
        let previous_share = {
            let share = rustudio_engine::gui::share();
            (share.editor_quality, share.saved_quality)
        };

        set("RenderSettings", "EditQualityLevel", Val::Enum(15));
        let rt = crate::studio_hooks::new_runtime().unwrap();
        let mut world = World::new(Document::new_place(), RunMode::Play);
        world.side = Side::Client;
        rt.enter(world);
        rt.bind_globals().unwrap();

        let assert_luau = |identity: u8, code: &str| {
            with_main_identity(&rt.lua, identity, || rt.lua.load(code).set_name("=quality-sync-test").exec())
                .unwrap();
        };

        assert_luau(
            COMMAND,
            r#"
            assert(
                UserSettings():GetService("UserGameSettings").SavedQualityLevel
                    == Enum.SavedQualitySetting.QualityLevel8,
                "Studio Level 15 should initialize the in-game slider at bar 8"
            )
            "#,
        );

        // Changing Studio while Play is active is applied to the live UGS
        // object on its next service step, including its property signals.
        set("RenderSettings", "EditQualityLevel", Val::Enum(21));
        rustudio_engine::runtime::domains::services::step(&rt.lua, 1.0 / 60.0).unwrap();
        assert_luau(
            COMMAND,
            r#"
            assert(
                UserSettings():GetService("UserGameSettings").SavedQualityLevel
                    == Enum.SavedQualitySetting.QualityLevel10,
                "Studio Level 21 should update the live in-game slider to bar 10"
            )
            "#,
        );

        // The reverse path updates the Studio settings store immediately.
        assert_luau(
            CORE,
            r#"
            UserSettings():GetService("UserGameSettings").SavedQualityLevel =
                Enum.SavedQualitySetting.QualityLevel7
            "#,
        );
        assert_eq!(get("RenderSettings", "EditQualityLevel"), Some(Val::Enum(14)));
        {
            let share = rustudio_engine::gui::share();
            assert_eq!(share.editor_quality, Some(14));
            assert_eq!(share.saved_quality, Some(7));
        }

        // Automatic is bidirectional too, not silently converted to Level 1.
        assert_luau(
            CORE,
            r#"
            UserSettings():GetService("UserGameSettings").SavedQualityLevel =
                Enum.SavedQualitySetting.Automatic
            "#,
        );
        assert_eq!(get("RenderSettings", "EditQualityLevel"), Some(Val::Enum(0)));

        rt.leave();
        set("RenderSettings", "EditQualityLevel", previous_value);
        let mut share = rustudio_engine::gui::share();
        share.editor_quality = previous_share.0;
        share.saved_quality = previous_share.1;
    }

    #[test]
    fn json_round_trip() {
        for d in DEFS {
            if matches!(d.kind, Kind::ReadOnly) {
                continue;
            }
            let v = d.default_val();
            assert_eq!(from_json(d, &to_json(d, &v)).as_ref(), Some(&v), "{}", d.label);
        }
    }

    #[test]
    fn explicit_allow_sleep_false_keeps_dynamic_body_awake() {
        use rustudio_core::doc::Document;
        use rustudio_physics::physics::Physics;

        // The overrides are process-global. Run each case in a fresh store.
        if let Ok(expected) = std::env::var("RUSTUDIO_TEST_EXPECT_AWAKE") {
            crate::studio_hooks::install();
            let mut doc = Document::new_place();
            let ws = doc.workspace().unwrap();
            doc.set_prop_live(ws, rbx_dom_weak::ustr("Gravity"), rbx_dom_weak::types::Variant::Float32(0.0));
            doc.dom.insert(ws, rbx_dom_weak::InstanceBuilder::new("Part")
                .with_property("Anchored", false)
                .with_property("CFrame", rbx_dom_weak::types::CFrame::new(
                    rbx_dom_weak::types::Vector3::new(0.0, 20.0, 0.0),
                    rbx_dom_weak::types::Matrix3::identity(),
                )));
            let mut physics = Physics::new(&mut doc);
            assert_eq!(physics.awake(), 1);
            for _ in 0..720 {
                physics.step(&mut doc, 1.0 / 240.0);
            }
            assert_eq!(physics.awake(), expected.parse::<usize>().unwrap());
            return;
        }

        let path = std::env::temp_dir().join(format!("rustudio-sleep-{}.json", std::process::id()));
        for (allow_sleep, awake) in [(false, "1"), (true, "0")] {
            std::fs::write(&path, format!(r#"{{"PhysicsSettings.AllowSleep":{allow_sleep}}}"#)).unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "studio_settings::tests::explicit_allow_sleep_false_keeps_dynamic_body_awake"])
                .env("RUSTUDIO_STUDIO_SETTINGS", &path)
                .env("RUSTUDIO_SOLVER", "rapier")
                .env("RUSTUDIO_TEST_EXPECT_AWAKE", awake)
                .output().unwrap();
            let _ = std::fs::remove_file(&path);
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
            assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        }
    }

    /// settings() as Studio has it (Vinegar 0.747, checks/studio-settings/
    /// inventory.md): Instances, PluginSecurity members readable from the
    /// command bar, RobloxScript ones refused, writes reaching the store and
    /// firing Changed, read-only and QFont members refused, game scripts
    /// kept out of settings() altogether.
    #[test]
    fn luau_settings_reads_and_writes_the_store() {
        use rustudio_engine::runtime::security::{with_main_identity, COMMAND, GAME};
        let rt = crate::studio_hooks::new_runtime().unwrap();
        let mut w = rustudio_engine::runtime::World::new(rustudio_core::doc::Document::new_place(), rustudio_engine::runtime::RunMode::Run);
        w.side = rustudio_engine::runtime::Side::Server;
        rt.enter(w);
        rt.bind_globals().unwrap();
        let run = |id: u8, code: &str| -> String {
            with_main_identity(&rt.lua, id, || rt.lua.load(code).set_name("=harness").eval::<String>())
                .unwrap_or_else(|e| format!("ERR {e}"))
        };
        let out = run(
            COMMAND,
            r#"local s = settings()
            local kids = {}
            for _, c in s:GetChildren() do table.insert(kids, c.ClassName .. "=" .. c.Name) end
            return table.concat({s.Name, s.ClassName, s.Studio.ClassName, s:GetService("PhysicsSettings").Name,
                table.concat(kids, ","), tostring(s.Studio["Camera Speed"]), tostring(s.Studio["Select Color"]),
                tostring(s.Rendering.EditQualityLevel), tostring(s.Physics.AllowSleep),
                select(2, pcall(function() return s.Studio["Camera Pan Speed"] end)),
                select(2, pcall(function() return s.Studio.Font end)),
                select(2, pcall(function() s.Diagnostics.InstanceCount = 3 end))}, " | ")"#,
        );
        let parts: Vec<&str> = out.split(" | ").collect();
        assert_eq!(parts.len(), 12, "{out}");
        assert_eq!(&parts[..4], ["Global Settings", "GlobalSettings", "Studio", "Physics"], "{out}");
        assert_eq!(
            parts[4],
            "GameSettings=Game Options,LuaSettings=Lua,DebugSettings=Diagnostics,PhysicsSettings=Physics,\
             Studio=Studio,NetworkSettings=Network,RenderSettings=Rendering,TaskScheduler=Task Scheduler"
        );
        assert_eq!(parts[5], "1.5", "{out}");
        assert!(parts[6].starts_with("0.1, 0.6"), "{out}");
        assert_eq!(parts[7], "Enum.QualityLevel.Level21", "{out}");
        assert_eq!(parts[8], "true", "{out}");
        assert!(parts[9].contains("lacking capability RobloxScript"), "{out}");
        assert!(parts[10].contains("Unable to get property Font, type QFont"), "{out}");
        assert!(parts[11].contains("read only"), "{out}");

        // Writes reach the store (rows nothing else in the tests reads) and
        // fire Changed; the store's value comes back.
        let out = run(
            COMMAND,
            r#"local st = settings().Studio
            SEEN = {}
            st.Changed:Connect(function(p) table.insert(SEEN, p) end)
            st["Tab Width"] = 2
            st["Show Whitespace"] = true
            st["Whitespace Color"] = Color3.fromRGB(255, 0, 0)
            st["Auto Indent Rule"] = Enum.AutoIndentRule.Relative
            local bad = select(2, pcall(function() st["Auto Indent Rule"] = Enum.QualityLevel.Level01 end))
            return table.concat({st["Tab Width"], tostring(st["Show Whitespace"]), tostring(st["Whitespace Color"]),
                tostring(st["Auto Indent Rule"]), tostring(bad)}, " | ")"#,
        );
        assert_eq!(get("Studio", "Tab Width"), Some(Val::Num(2.0)), "{out}");
        assert_eq!(get("Studio", "Show Whitespace"), Some(Val::Bool(true)), "{out}");
        assert_eq!(get("Studio", "Whitespace Color"), Some(Val::Color([1.0, 0.0, 0.0])), "{out}");
        assert_eq!(get("Studio", "Auto Indent Rule"), Some(Val::Enum(2)), "{out}");
        assert!(out.starts_with("2 | true | 1, 0, 0 | Enum.AutoIndentRule.Relative | "), "{out}");
        for _ in 0..3 {
            rt.step(1.0 / 60.0);
        }
        let seen = run(COMMAND, "return table.concat(SEEN, \",\")");
        assert_eq!(seen, "Tab Width,Show Whitespace,Whitespace Color,Auto Indent Rule");
        for (p, d) in [("Tab Width", Val::Num(4.0)), ("Show Whitespace", Val::Bool(false)), ("Auto Indent Rule", Val::Enum(1))] {
            set("Studio", p, d);
        }
        let i = index("Studio", "Whitespace Color").unwrap();
        set("Studio", "Whitespace Color", DEFS[i].default_val());

        // Game scripts can't reach settings() at all.
        let out = run(GAME, "return tostring(select(2, pcall(settings)))");
        assert!(out.contains("lacking capability Plugin"), "{out}");
    }

    #[test]
    fn unsupported_graphics_mode_cannot_be_saved() {
        let before = get("RenderSettings", "GraphicsMode").unwrap();
        assert!(!set("RenderSettings", "GraphicsMode", Val::Enum(2)));
        assert_eq!(get("RenderSettings", "GraphicsMode"), Some(before));
    }

    #[test]
    fn luau_cannot_assign_an_unsupported_graphics_mode() {
        let value = mlua::Value::Integer(2);
        let result = lua_set("RenderSettings", "GraphicsMode", &value);
        assert!(result.is_err());
    }

    #[test]
    fn parses_typed_values() {
        let d = &DEFS[index("Studio", "Select Color").unwrap()];
        assert_eq!(parse(d, "[255, 0, 51]"), Some(Val::Color([1.0, 0.0, 0.2])));
        assert_eq!(parse(d, "nope"), None);
        let d = &DEFS[index("Studio", "Font").unwrap()];
        assert_eq!(parse(d, "Fira Mono : 14pt, Normal"), Some(Val::Font("Fira Mono".into(), 14.0)));
        let d = &DEFS[index("Studio", "Tab Width").unwrap()];
        assert_eq!(parse(d, " 2 "), Some(Val::Num(2.0)));
    }

    #[test]
    fn rendering_page_contains_only_schema_settings_and_editor_quality_is_present() {
        let quality = index("RenderSettings", "EditQualityLevel").unwrap();
        assert_eq!(DEFS[quality].page, "Rendering");
        assert_eq!(DEFS[quality].label, "Editor Quality Level");
        assert!(DEFS.iter().filter(|d| d.page == "Rendering").all(|d| d.class == "RenderSettings"));
        assert_eq!(DEFS.iter().filter(|d| d.page == "Rendering").count(), 11);
        let visible: Vec<_> = DEFS.iter().filter(|d| grid_visible(d, "Rendering")).collect();
        let props: std::collections::HashSet<_> = visible.iter().map(|d| d.prop).collect();
        assert_eq!(visible.len(), 9);
        for prop in ["EditQualityLevel", "MeshPartDetailLevel", "RenderCSGTrianglesDebug", "ShowBoundingBoxes", "AutoFRMLevel", "ReloadAssets", "GraphicsMode", "ExportMergeByMaterial", "MeshCacheSize"] {
            assert!(props.contains(prop), "missing Rendering setting {prop}");
        }
        assert!(!props.contains("FrameRateManager"));
        assert!(!props.contains("Enable VR Mode"));
        let categories: std::collections::HashSet<_> = visible.iter().map(|d| d.cat).collect();
        assert_eq!(categories, ["Performance", "Debug", "General", "Cache"].into_iter().collect());
    }

    #[test]
    fn elide_text_truncates_long_paths_to_fit() {
        let ctx = egui::Context::default();
        let long_path = "/home/user/.local/share/rustudio/CustomIconDirectory/extra/nested/folder";
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = FontId::proportional(FONT);
            let (short, short_elided) = elide_text(ui, "Default", &font, Color32::WHITE, 200.0);
            assert_eq!(short, "Default");
            assert!(!short_elided);

            let (elided, was_elided) = elide_text(ui, long_path, &font, Color32::WHITE, 120.0);
            assert!(was_elided);
            assert!(elided.ends_with('…'), "expected trailing ellipsis: {elided:?}");
            let rendered_w = ui.fonts_mut(|f| f.layout_no_wrap(elided.clone(), font, Color32::WHITE).size().x);
            assert!(rendered_w <= 120.5, "elided text width {rendered_w} exceeded 120.0: {elided:?}");
        });
        out.textures_delta.clear();
    }
}
