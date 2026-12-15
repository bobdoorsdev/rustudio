//! Roblox's served client fast flags, for the CoreScripts (core_scripts.rs).
//!
//! The CoreScripts choose their UI by fast flags (DataModel:GetFastFlag /
//! DefineFastFlag, settings():GetFFlag): the top bar, the in-game menu and
//! the chat each have older and newer variants. A Roblox client reads them
//! from Roblox's public client settings. PCDesktopClient supplies the shared
//! baseline; AndroidApp, iOSApp and MacDesktopClient are platform overrides
//! merged on top of it (no sign-in; `{"applicationSettings": {name: value}}`):
//! `FFlag` / `DFFlag` "True" / "False", `FInt` / `DFInt`, `FString` /
//! `DFString`, `FLog` / `DFLog`, and `<name>_PlaceFilter` entries
//! "value;placeId;placeId…" that apply only in the listed places.
//!
//! Web Play uses the CoreScripts' own defaults. On native platforms, the
//! flags are fetched only when Roblox's CoreScripts are on, kept in
//! `<data>/rustudio/client-flags/<Application>-merged.json` and fetched again
//! once it is older than [`MAX_AGE`]; offline, the kept copy is used, and
//! with none the CoreScripts' own defaults stand. Rollout flags (per-mille
//! numbers such as `…RolloutPermille`) are read as the plain numbers they
//! are; where the engine itself buckets a user against one, rustudio treats
//! the user as in (estimate). Engine features (DataModel:GetEngineFeature)
//! are not in this document: they are built into each client.
//!
//! For tests, `<config>/rustudio/client-flags-override.json` ({name: value},
//! full names with their prefix, values as in the document) wins over the
//! fetched values.

use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use crate::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use crate::time::SystemTime;

pub const APPLICATION: &str = if cfg!(target_os = "android") {
    "AndroidApp"
} else if cfg!(target_os = "ios") {
    "iOSApp"
} else if cfg!(target_os = "macos") {
    "MacDesktopClient"
} else {
    "PCDesktopClient"
};
pub const BASE_URL: &str = "https://clientsettingscdn.roblox.com/v2/settings/application/PCDesktopClient";
pub const URL: &str = if cfg!(target_os = "android") {
    "https://clientsettingscdn.roblox.com/v2/settings/application/AndroidApp"
} else if cfg!(target_os = "ios") {
    "https://clientsettingscdn.roblox.com/v2/settings/application/iOSApp"
} else if cfg!(target_os = "macos") {
    "https://clientsettingscdn.roblox.com/v2/settings/application/MacDesktopClient"
} else {
    "https://clientsettingscdn.roblox.com/v2/settings/application/PCDesktopClient"
};
/// How old the kept copy may get before Play fetches it again (Roblox's
/// clients ask at every launch; a day keeps rustudio from asking on every
/// Play while staying on the day's rollout).
pub const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// The flag kinds a lookup asks for: each has a plain and a D-prefixed name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Flag,
    Int,
    Str,
}

impl Kind {
    fn prefixes(self) -> [&'static str; 2] {
        match self {
            Kind::Flag => ["FFlag", "DFFlag"],
            Kind::Int => ["FInt", "DFInt"],
            Kind::Str => ["FString", "DFString"],
        }
    }
}

/// The settings document, by full name.
#[derive(Default, Debug, Clone)]
pub struct Flags(HashMap<String, String>);

impl Flags {
    /// Reads `{"applicationSettings": {...}}` (or a bare `{name: value}`
    /// object, the override file's form).
    pub fn parse(bytes: &[u8]) -> Option<Flags> {
        let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        Self::from_object(v.get("applicationSettings").unwrap_or(&v))
    }

    fn from_object(value: &serde_json::Value) -> Option<Flags> {
        let obj = value.as_object()?;
        Some(Flags(
            obj.iter()
                .filter_map(|(k, v)| {
                    let s = match v {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Bool(b) => if *b { "True".into() } else { "False".into() },
                        serde_json::Value::Number(n) => n.to_string(),
                        _ => return None,
                    };
                    Some((k.clone(), s))
                })
                .collect(),
        ))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The raw value of flag `name` (without its prefix) of `kind` in place
    /// `place_id`: a `_PlaceFilter` entry naming the place first, then the
    /// plain entry; the plain prefix before the D one.
    pub fn raw(&self, kind: Kind, name: &str, place_id: i64) -> Option<&str> {
        for prefix in kind.prefixes() {
            if let Some(f) = self.0.get(&format!("{prefix}{name}_PlaceFilter")) {
                let mut parts = f.split(';');
                let value = parts.next().unwrap_or("");
                if parts.any(|p| p.trim().parse::<i64>().ok() == Some(place_id)) {
                    return Some(value);
                }
            }
        }
        kind.prefixes().iter().find_map(|p| self.0.get(&format!("{p}{name}")).map(String::as_str))
    }

    pub fn flag(&self, name: &str, place_id: i64) -> Option<bool> {
        match self.raw(Kind::Flag, name, place_id)?.trim().to_ascii_lowercase().as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    pub fn int(&self, name: &str, place_id: i64) -> Option<i64> {
        self.raw(Kind::Int, name, place_id)?.trim().parse().ok()
    }

    pub fn string(&self, name: &str, place_id: i64) -> Option<String> {
        self.raw(Kind::Str, name, place_id).map(str::to_string)
    }

    #[cfg(any(test, not(target_arch = "wasm32")))]
    fn merge(&mut self, other: Flags) {
        self.0.extend(other.0);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(PartialEq, Eq)]
struct FileStamp {
    path: PathBuf,
    modified: SystemTime,
    len: u64,
}

#[cfg(not(target_arch = "wasm32"))]
fn stamp(path: &Path) -> Option<FileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(FileStamp {
        path: path.to_owned(),
        modified: meta.modified().ok()?,
        len: meta.len(),
    })
}

/// Cache the merged flags so a repeated Play only checks the two files' metadata.
/// A change to either file rebuilds the snapshot, including removal of overrides.
#[derive(Default)]
struct Loaded {
    #[cfg(not(target_arch = "wasm32"))]
    source: Option<FileStamp>,
    #[cfg(not(target_arch = "wasm32"))]
    overrides: Option<FileStamp>,
    #[cfg(not(target_arch = "wasm32"))]
    overridden: Option<usize>,
    flags: Arc<Flags>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Loaded {
    fn new(mut flags: Flags, source: Option<FileStamp>, override_path: &Path) -> Self {
        let overrides = stamp(override_path);
        let overridden = std::fs::read(override_path).ok().and_then(|b| Flags::parse(&b)).map(|o| {
            let count = o.len();
            flags.merge(o);
            count
        });
        Self { source, overrides, overridden, flags: Arc::new(flags) }
    }
}

static CURRENT: RwLock<Option<Loaded>> = RwLock::new(None);

/// The flags loaded for this Play (none before `load`).
pub fn current() -> Option<Arc<Flags>> {
    Some(CURRENT.read().ok()?.as_ref()?.flags.clone())
}

#[cfg(not(target_arch = "wasm32"))]
fn cache_file() -> PathBuf {
    crate::paths::data().join(format!("rustudio/client-flags/{APPLICATION}-merged.json"))
}

#[cfg(not(target_arch = "wasm32"))]
fn override_file() -> PathBuf {
    crate::paths::config().join("rustudio/client-flags-override.json")
}

/// Browsers have no on-disk flag cache to age or refresh. Publish an empty
/// snapshot so lookups fall back to the defaults supplied by CoreScripts.
#[cfg(target_arch = "wasm32")]
pub fn load() -> String {
    CURRENT.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Loaded::default);
    "Roblox client flags: 0 (CoreScripts defaults)".into()
}

/// Loads the flags for a Play with Roblox's CoreScripts without blocking the
/// calling thread on network I/O: uses the kept copy immediately (even if
/// stale) and refreshes in the background when missing or older than [`MAX_AGE`];
/// then merges the override file. Returns a line for Output.
#[cfg(not(target_arch = "wasm32"))]
pub fn load() -> String {
    let file = cache_file();
    let cold_start = !file.is_file();
    let (message, refresh) = {
        let mut current = CURRENT.write().unwrap_or_else(|e| e.into_inner());
        load_from(&mut current, &file, &override_file(), SystemTime::now())
    };
    if refresh {
        // CoreScripts read rollout flags while they initialize. On the first
        // Play, wait briefly for the initial snapshot so current UI variants
        // (including the developer console) are selected in this session.
        // Warm/stale caches never block Play; those refresh in the background.
        if cold_start {
            if let Ok(bytes) = fetch_with_timeout(Duration::from_secs(4)) {
                apply_refresh(&CURRENT, &file, &override_file(), &bytes);
                let (fresh_message, still_needs_refresh) = {
                    let mut current = CURRENT.write().unwrap_or_else(|e| e.into_inner());
                    load_from(&mut current, &file, &override_file(), SystemTime::now())
                };
                if !still_needs_refresh {
                    return fresh_message;
                }
            }
        }
        spawn_background_refresh(file);
    }
    message
}

#[cfg(not(target_arch = "wasm32"))]
fn load_from(slot: &mut Option<Loaded>, file: &Path, overrides: &Path, now: SystemTime) -> (String, bool) {
    let source = stamp(file);
    let hit = source.is_some() && slot.as_ref().is_some_and(|c| {
        c.source == source && c.overrides == stamp(overrides)
    });
    if !hit {
        let parsed = std::fs::read(file).ok().and_then(|b| Flags::parse(&b));
        // Never mark an unreadable copy as fresh, even if written recently.
        *slot = Some(match parsed {
            Some(flags) => Loaded::new(flags, source, overrides),
            None => Loaded::new(Flags::default(), None, overrides),
        });
    }
    let loaded = slot.as_ref().expect("loaded above");
    // Check age even on a memory hit so a long-running editor still refreshes.
    let age = loaded.source.as_ref().and_then(|s| now.duration_since(s.modified).ok());
    let mut note = match age {
        Some(a) if a < MAX_AGE => format!("kept copy, {} min old", a.as_secs() / 60),
        Some(a) => format!("kept copy, {} h old; refreshing in background", a.as_secs() / 3600),
        None if loaded.source.is_some() => "kept copy; refreshing in background".to_string(),
        None => "CoreScripts defaults; fetching in background".to_string(),
    };
    if hit {
        note.push_str(", in memory");
    }
    if let Some(n) = loaded.overridden {
        note.push_str(&format!(", {n} overridden"));
    }
    let n = loaded.flags.len();
    (format!("Roblox client flags: {n} ({note})"), age.is_none_or(|a| a >= MAX_AGE))
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_background_refresh(file: PathBuf) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static IN_FLIGHT: AtomicBool = AtomicBool::new(false);
    if IN_FLIGHT.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("client-flags-fetch".into())
        .spawn(move || {
            if let Ok(bytes) = fetch() {
                apply_refresh(&CURRENT, &file, &override_file(), &bytes);
            }
            IN_FLIGHT.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        IN_FLIGHT.store(false, Ordering::Release);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_refresh(current: &RwLock<Option<Loaded>>, file: &Path, overrides: &Path, bytes: &[u8]) {
    // Validate before replacing the offline copy or publishing to readers.
    let Ok(response) = serde_json::from_slice::<serde_json::Value>(bytes) else { return };
    let Some(flags) = response.get("applicationSettings").and_then(Flags::from_object) else { return };
    if flags.is_empty() {
        return;
    }
    drop(response);
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = file.with_extension(format!("tmp{}", std::process::id()));
    let written = std::fs::write(&tmp, bytes);
    // Serialize the replacement and publication with Play's metadata checks.
    let mut slot = current.write().unwrap_or_else(|e| e.into_inner());
    let source = if written.and_then(|_| std::fs::rename(&tmp, file)).is_ok() {
        stamp(file)
    } else {
        let _ = std::fs::remove_file(&tmp);
        None
    };
    *slot = Some(Loaded::new(flags, source, overrides));
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch() -> Result<Vec<u8>, String> {
    fetch_with_timeout(Duration::from_secs(10))
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch_with_timeout(timeout: Duration) -> Result<Vec<u8>, String> {
    let started = std::time::Instant::now();
    let baseline = fetch_url(BASE_URL, timeout)?;
    if APPLICATION == "PCDesktopClient" {
        return Ok(baseline);
    }
    let remaining = timeout
        .checked_sub(started.elapsed())
        .filter(|remaining| !remaining.is_zero())
        .ok_or_else(|| "timed out fetching the shared client-settings baseline".to_string())?;
    let platform = fetch_url(URL, remaining)?;
    merge_platform_settings(&baseline, &platform)
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch_url(url: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent(concat!("rustudio/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    crate::studio_content::get(&agent, url, None)
}

#[cfg(not(target_arch = "wasm32"))]
fn merge_platform_settings(baseline: &[u8], platform: &[u8]) -> Result<Vec<u8>, String> {
    let mut baseline: serde_json::Value = serde_json::from_slice(baseline)
        .map_err(|e| format!("invalid PCDesktopClient settings: {e}"))?;
    let platform: serde_json::Value = serde_json::from_slice(platform)
        .map_err(|e| format!("invalid {APPLICATION} settings: {e}"))?;
    let base_settings = baseline
        .get_mut("applicationSettings")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or_else(|| "PCDesktopClient settings has no applicationSettings object".to_string())?;
    let platform_settings = platform
        .get("applicationSettings")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| format!("{APPLICATION} settings has no applicationSettings object"))?;
    for (name, value) in platform_settings {
        base_settings.insert(name.clone(), value.clone());
    }
    serde_json::to_vec(&baseline).map_err(|e| format!("could not merge client settings: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{"applicationSettings": {
        "FFlagTopBarUseNewBadge": "True",
        "DFFlagOnlyDynamic": "False",
        "FFlagFiltered": "False",
        "FFlagFiltered_PlaceFilter": "True;111;222",
        "DFIntSomeRolloutPermille": "250",
        "FStringGreeting": "hello;world",
        "FIntNotANumber": "x"
    }}"#;

    #[cfg(target_arch = "wasm32")]
    #[test]
    fn web_play_uses_core_script_defaults_without_a_disk_cache() {
        for _ in 0..2 {
            assert!(load().contains("CoreScripts defaults"));
            assert!(current().unwrap().is_empty());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn repeated_play_reuses_flags_but_checks_age_and_both_files() {
        let dir = std::env::temp_dir().join(format!("rs-flags-{}", rbx_dom_weak::types::Ref::new()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("flags.json");
        let overrides = dir.join("override.json");
        let mut slot = None;
        assert!(load_from(&mut slot, &file, &overrides, SystemTime::now()).1);
        std::fs::write(&file, FIXTURE).unwrap();
        let saved = stamp(&file).unwrap().modified;
        assert!(!load_from(&mut slot, &file, &overrides, saved).1);
        let first = slot.as_ref().unwrap().flags.clone();
        let (message, refresh) = load_from(&mut slot, &file, &overrides, saved + MAX_AGE - Duration::from_secs(1));
        assert!(!refresh && message.contains("in memory"));
        assert!(Arc::ptr_eq(&first, &slot.as_ref().unwrap().flags));
        assert!(load_from(&mut slot, &file, &overrides, saved + MAX_AGE).1);
        assert!(Arc::ptr_eq(&first, &slot.as_ref().unwrap().flags));

        std::fs::write(&overrides, br#"{"FIntValue":1}"#).unwrap();
        load_from(&mut slot, &file, &overrides, saved);
        let merged = slot.as_ref().unwrap().flags.clone();
        assert_eq!(merged.int("Value", 1), Some(1));
        load_from(&mut slot, &file, &overrides, saved);
        assert!(Arc::ptr_eq(&merged, &slot.as_ref().unwrap().flags));
        std::fs::write(&overrides, br#"{"FIntValue":22}"#).unwrap();
        load_from(&mut slot, &file, &overrides, saved);
        assert_eq!(slot.as_ref().unwrap().flags.int("Value", 1), Some(22));
        std::fs::remove_file(&overrides).unwrap();
        load_from(&mut slot, &file, &overrides, saved);
        assert_eq!(slot.as_ref().unwrap().flags.int("Value", 1), None);

        std::fs::write(&file, br#"{"applicationSettings":{"FIntValue":3}}"#).unwrap();
        load_from(&mut slot, &file, &overrides, SystemTime::now());
        assert_eq!(slot.as_ref().unwrap().flags.int("Value", 1), Some(3));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn refresh_publishes_once_and_rejects_invalid_responses() {
        let dir = std::env::temp_dir().join(format!("rs-flags-{}", rbx_dom_weak::types::Ref::new()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("flags.json");
        let overrides = dir.join("override.json");
        std::fs::write(&overrides, br#"{"FStringGreeting":"updated"}"#).unwrap();
        let mut current = RwLock::new(None);
        apply_refresh(&current, &file, &overrides, FIXTURE.as_bytes());
        let first = current.read().unwrap().as_ref().unwrap().flags.clone();
        assert_eq!(first.raw(Kind::Str, "Greeting", 1), Some("updated"));
        for bad in ["invalid", r#"{"error":"unavailable"}"#, r#"{"applicationSettings":{}}"#] {
            apply_refresh(&current, &file, &overrides, bad.as_bytes());
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), FIXTURE);
        let slot = current.get_mut().unwrap();
        assert!(!load_from(slot, &file, &overrides, SystemTime::now()).1);
        assert!(Arc::ptr_eq(&first, &slot.as_ref().unwrap().flags));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn platform_settings_override_the_pc_baseline_without_dropping_shared_flags() {
        let baseline = br#"{"applicationSettings":{"FFlagSlimDevConsole2":true,"FFlagShared":true,"FIntShared":3}}"#;
        let android = br#"{"applicationSettings":{"FFlagAndroidOnly":true,"FFlagShared":false}}"#;
        let merged = merge_platform_settings(baseline, android).unwrap();
        let doc: serde_json::Value = serde_json::from_slice(&merged).unwrap();
        let flags = doc.get("applicationSettings").unwrap();
        assert_eq!(flags["FFlagSlimDevConsole2"], true);
        assert_eq!(flags["FFlagAndroidOnly"], true);
        assert_eq!(flags["FFlagShared"], false);
        assert_eq!(flags["FIntShared"], 3);
    }

    #[test]
    fn settings_document_matches_the_native_client_platform() {
        let (application, url) = if cfg!(target_os = "android") {
            ("AndroidApp", "https://clientsettingscdn.roblox.com/v2/settings/application/AndroidApp")
        } else if cfg!(target_os = "ios") {
            ("iOSApp", "https://clientsettingscdn.roblox.com/v2/settings/application/iOSApp")
        } else if cfg!(target_os = "macos") {
            ("MacDesktopClient", "https://clientsettingscdn.roblox.com/v2/settings/application/MacDesktopClient")
        } else {
            ("PCDesktopClient", "https://clientsettingscdn.roblox.com/v2/settings/application/PCDesktopClient")
        };
        assert_eq!(APPLICATION, application);
        assert_eq!(URL, url);
    }

    #[test]
    fn reads_plain_dynamic_and_place_filtered_flags() {
        let f = Flags::parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(f.flag("TopBarUseNewBadge", 1), Some(true));
        // The D-prefixed name answers when the plain one is missing.
        assert_eq!(f.flag("OnlyDynamic", 1), Some(false));
        // A place filter applies only in its places.
        assert_eq!(f.flag("Filtered", 111), Some(true));
        assert_eq!(f.flag("Filtered", 222), Some(true));
        assert_eq!(f.flag("Filtered", 1), Some(false));
        assert_eq!(f.int("SomeRolloutPermille", 1), Some(250));
        // (a string keeps its semicolons: only _PlaceFilter entries split)
        assert_eq!(f.string("Greeting", 1).as_deref(), Some("hello;world"));
        assert_eq!(f.int("NotANumber", 1), None);
        assert_eq!(f.flag("Missing", 1), None);
    }

    #[test]
    fn the_override_form_is_a_bare_object_and_wins() {
        let mut f = Flags::parse(FIXTURE.as_bytes()).unwrap();
        f.merge(Flags::parse(br#"{"FFlagTopBarUseNewBadge": false, "FIntExtra": 3}"#).unwrap());
        assert_eq!(f.flag("TopBarUseNewBadge", 1), Some(false));
        assert_eq!(f.int("Extra", 1), Some(3));
    }
}
