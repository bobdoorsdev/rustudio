//! Frame-time driven viewport quality: Studio's automatic graphics level as
//! observed on Windows, mapped to this renderer's passes.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

const MAX_LEVEL: u8 = 21;

static AUTO_FRM_START_LEVEL: AtomicU8 = AtomicU8::new(21);
static MESH_PART_DETAIL_LEVEL: AtomicU8 = AtomicU8::new(0);
static PERFORMANCE_DETAIL: AtomicU8 = AtomicU8::new(2);
static PERFORMANCE_SSAO: AtomicBool = AtomicBool::new(true);
static PERFORMANCE_SHADOWS: AtomicU8 = AtomicU8::new(1);
static PERFORMANCE_GRASS: AtomicU8 = AtomicU8::new(0);
static PERFORMANCE_BLOOM: AtomicBool = AtomicBool::new(true);

/// Sets the starting quality level used when the frame-rate manager begins.
pub fn set_auto_frm_level(level: u8) {
    AUTO_FRM_START_LEVEL.store(level.clamp(1, MAX_LEVEL), Ordering::Relaxed);
}

/// Current mesh LOD selector: 0 is distance-based, 1..=10 selects Level00..Level09.
pub fn set_mesh_part_detail_level(level: u8) {
    MESH_PART_DETAIL_LEVEL.store(level.min(10), Ordering::Relaxed);
}

pub fn mesh_part_detail_level() -> u8 {
    MESH_PART_DETAIL_LEVEL.load(Ordering::Relaxed)
}

/// Updates the five rendering-performance overrides from the settings UI.
/// detail: 0 low / 1 medium / 2 high; shadows: 0 off / 1 full / 2 reduced;
/// grass: 0 full / 1 reduced / 2 off.
pub fn set_performance_overrides(detail: u8, ssao: bool, shadows: u8, grass: u8, bloom: bool) {
    PERFORMANCE_DETAIL.store(detail.min(2), Ordering::Relaxed);
    PERFORMANCE_SSAO.store(ssao, Ordering::Relaxed);
    PERFORMANCE_SHADOWS.store(shadows.min(2), Ordering::Relaxed);
    PERFORMANCE_GRASS.store(grass.min(2), Ordering::Relaxed);
    PERFORMANCE_BLOOM.store(bloom, Ordering::Relaxed);
}

/// The in-game graphics slider has ten manual steps. Its top step is the
/// renderer's Level 21; the earlier steps cover the even-numbered levels.
const SAVED_QUALITY_PROFILE_LEVELS: [u8; 10] = [2, 4, 6, 8, 10, 12, 14, 16, 18, 21];

/// Convert the in-game SavedQualitySetting (0 = Automatic, 1..=10 = bars)
/// into the renderer's 1..=21 quality level. Automatic stays zero.
pub fn profile_level_for_saved_quality(level: u8) -> u8 {
    if level == 0 {
        0
    } else {
        SAVED_QUALITY_PROFILE_LEVELS[usize::from(level.min(10) - 1)]
    }
}

/// Convert an Editor Quality Level into the nearest of the in-game slider's
/// ten steps. Ties choose the higher step; Level 21 maps to the top bar.
pub fn saved_quality_setting_for_level(level: u8) -> u8 {
    if level == 0 {
        return 0;
    }
    let level = level.min(MAX_LEVEL);
    let mut best_bar = 1u8;
    let mut best_distance = u8::MAX;
    for (i, profile_level) in SAVED_QUALITY_PROFILE_LEVELS.iter().copied().enumerate() {
        let distance = level.abs_diff(profile_level);
        if distance <= best_distance {
            best_distance = distance;
            best_bar = i as u8 + 1;
        }
    }
    best_bar
}
const HISTORY: usize = 32;

// Studio 0.748's internal quality-level boundaries for the desktop renderer.
const BLOOM_START_LEVEL: u8 = 6;
const POST_FX_TIER_1_START: u8 = 8;
const POST_FX_TIER_2_START: u8 = 12;
const POST_FX_TIER_3_START: u8 = 16;
const MSAA_2X_START_LEVEL: u8 = 17;
const MSAA_4X_START_LEVEL: u8 = 18;
const SSAO_START_LEVEL: u8 = 20;

// The Windows stepped profile is 34 ms through level 13, then
// ramps to the 19 ms endpoint at level 16.
const TARGET_MS: [f32; 21] = [
    34., 34., 34., 34., 34., 34., 34., 34., 34., 34., 34., 34., 34., 29., 24., 19., 19., 19., 19.,
    19., 19.,
];
const DRAW_DISTANCE: [f32; 21] = [
    500., 800., 1200., 1600., 1600., 1600., 1600., 1600., 1600., 1600., 1600., 1600., 2200., 3000.,
    4000., 6000., 10000., 100000., 100000., 100000., 100000.,
];
const SPRITE_QUALITY: [u8; 21] = [
    0, 0, 0, 0, 0, 0, 1, 2, 3, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17,
];

#[derive(Clone, Copy, Debug)]
pub struct Profile(u8);

impl Profile {
    /// The profile of quality level `level` (1..=21).
    pub fn at(level: u8) -> Self {
        Self(level.clamp(1, MAX_LEVEL))
    }
    pub fn level(self) -> u8 {
        self.0
    }
    pub fn distance(self) -> f32 {
        DRAW_DISTANCE[usize::from(self.0 - 1)]
    }
    /// Small-part screen-size cull radius in viewport pixels.
    /// Studio 0.748: `max(0.05, low + (high - low) * min(level / 21, 1)) / 1080`
    /// where `0.05` is the floor clamp, `1.0` is the
    /// high-level pixel cutoff, and `low = 8.0` is the desktop profile override
    /// (`4.0` built-in default).
    pub fn lod_radius_pixels(self, height: u32) -> f32 {
        let cutoff = (8.0 + (1.0 - 8.0) * f32::from(self.0) / f32::from(MAX_LEVEL)).max(0.05);
        0.5 * cutoff * height as f32 / 1080.0
    }
    /// Small-caster cull radius in shadow-map texels: a caster whose
    /// bounding radius covers fewer texels of a sun cascade's tile is not
    /// drawn into it. [verified: Studio 0.748
    /// `FrameRateManager::getCullPixelsOverTargetHeightShadowMap(chart)` =
    /// `max(0.05, 8 + (2 - 8) * level / 21) / chart`, built-in
    /// CullPixelsShadowMapLow 8 and High 2, called with the cascade's
    /// atlas chart size by `ShadowCascadeDispatchView::reset`]; halved
    /// into a radius as lod_radius_pixels does (an estimate, as there).
    pub fn shadow_cull_texels(self) -> f32 {
        0.5 * (8.0 + (2.0 - 8.0) * f32::from(self.0) / f32::from(MAX_LEVEL)).max(0.05)
    }
    pub fn detail(self) -> f32 {
        PERFORMANCE_DETAIL.load(Ordering::Relaxed) as f32
    }
    pub fn samples(self) -> u32 {
        if self.0 >= MSAA_4X_START_LEVEL {
            4
        } else if self.0 >= MSAA_2X_START_LEVEL {
            2
        } else {
            1
        }
    }
    pub fn ssao(self) -> bool {
        PERFORMANCE_SSAO.load(Ordering::Relaxed)
    }
    pub fn shadow_tile_divisor(self) -> u32 {
        match PERFORMANCE_SHADOWS.load(Ordering::Relaxed) {
            0 => 0,
            1 => 1,
            _ => 2,
        }
    }
    pub fn grass(self) -> usize {
        PERFORMANCE_GRASS.load(Ordering::Relaxed) as usize
    }
    pub fn bloom(self) -> bool {
        PERFORMANCE_BLOOM.load(Ordering::Relaxed)
    }
    /// Studio post-FX quality tier:
    /// L1..7 = 0, L8..11 = 1, L12..15 = 2, L16..21 = 3.
    pub fn post_fx_tier(self) -> u8 {
        if self.0 >= POST_FX_TIER_3_START {
            3
        } else if self.0 >= POST_FX_TIER_2_START {
            2
        } else if self.0 >= POST_FX_TIER_1_START {
            1
        } else {
            0
        }
    }
    /// Volumetric Terrain.Clouds render at every graphics level; their own
    /// ray-march and render-target quality scales independently through L7.
    /// Keeping visibility separate from cloud fidelity prevents the L1 profile
    /// from suppressing clouds entirely on lower-end devices.
    pub fn clouds(self) -> bool {
        self.0 >= 1
    }

    fn clouds_at_level(level: u8, _mobile_native: bool) -> bool {
        level >= 1
    }
    pub fn depth_of_field(self) -> bool {
        self.0 >= POST_FX_TIER_3_START
    }
    pub fn sun_rays(self) -> bool {
        self.0 >= POST_FX_TIER_3_START
    }
    pub fn particle_budget(self) -> usize {
        let sprite = usize::from(SPRITE_QUALITY[usize::from(self.0 - 1)]);
        rustudio_core::mech::FX_PARTICLES_MAX * (sprite + 3) / 20
    }
    /// Maximum summed viewport-clipped particle quad area per frame (`1.0` =
    /// one full screen of blended fragment overdraw). Prevents fill-rate
    /// collapse when the camera moves inside or very close to dense particle
    /// clouds (e.g. stacked `Fire` or high-rate `ParticleEmitter` balls)
    /// while leaving normal scenes untouched.
    pub fn particle_overdraw_budget(self) -> f32 {
        let t = f32::from(SPRITE_QUALITY[usize::from(self.0 - 1)]) / 17.0;
        if cfg!(any(target_os = "ios", target_os = "android"))
            || (cfg!(target_arch = "wasm32") && rustudio_core::rustudio_settings::mobile_ui())
        {
            20.0 + 60.0 * t
        } else if rustudio_core::rustudio_settings::weak_gpu() {
            20.0 + 60.0 * t
        } else {
            20.0 + 100.0 * t
        }
    }
}

/// Particle screen-area overdraw budget when manual quality mode is active
/// (`FrameIn::quality == None`).
pub fn default_particle_overdraw_budget() -> f32 {
    if cfg!(any(target_os = "ios", target_os = "android"))
        || (cfg!(target_arch = "wasm32") && rustudio_core::rustudio_settings::mobile_ui())
    {
        96.0
    } else if rustudio_core::rustudio_settings::weak_gpu() {
        96.0
    } else {
        128.0
    }
}

struct History {
    data: [f32; HISTORY],
    count: usize,
    next: usize,
}

impl Default for History {
    fn default() -> Self {
        Self {
            data: [0.0; HISTORY],
            count: 0,
            next: 0,
        }
    }
}

impl History {
    fn push(&mut self, value: f32) {
        self.data[self.next] = value;
        self.next = (self.next + 1) % HISTORY;
        self.count = (self.count + 1).min(HISTORY);
    }

    fn mean(&self) -> f32 {
        self.data[..self.count].iter().sum::<f32>() / self.count as f32
    }

    fn variance(&self) -> f32 {
        let average = self.mean();
        self.data[..self.count]
            .iter()
            .map(|value| (value - average).powi(2))
            .sum::<f32>()
            / self.count.saturating_sub(1).max(1) as f32
    }
}

pub struct Automatic {
    level: u8,
    times: History,
    averages: History,
    render_times: History,
    up_delay: u16,
    down_delay: u16,
    over_budget: u8,
    backoff: u16,
    last_up: bool,
    step_hill: [f32; 21],
    gpu_key: Option<String>,
    configured_start_level: u8,
}

const AUTO_QUALITY_KEY: &str = "auto_quality_level";

/// Native automatic quality can use the renderer's full 1..=21 ladder.
/// Wasm keeps its smaller platform-specific ceiling.
fn max_auto_level() -> u8 {
    if cfg!(target_arch = "wasm32") {
        if rustudio_core::rustudio_settings::mobile_ui() { 3 } else { 13 }
    } else {
        MAX_LEVEL
    }
}

impl Default for Automatic {
    fn default() -> Self {
        let starting_level = AUTO_FRM_START_LEVEL.load(Ordering::Relaxed).clamp(1, max_auto_level());
        Self {
            level: starting_level,
            times: History::default(),
            averages: History::default(),
            render_times: History::default(),
            up_delay: 100,
            down_delay: 100,
            over_budget: 0,
            backoff: 1,
            last_up: false,
            step_hill: [1.0; 21],
            gpu_key: None,
            configured_start_level: starting_level,
        }
    }
}

impl Automatic {
    /// Creates an automatic quality ladder keyed to `gpu_name`, restoring the
    /// last settled level for that GPU if saved in `rustudio_settings`.
    pub fn for_gpu(gpu_name: &str) -> Self {
        let mut me = Self::default();
        if gpu_name.is_empty() {
            return me;
        }
        let max_level = max_auto_level();
        if let Some(saved) = rustudio_core::rustudio_settings::saved_value(AUTO_QUALITY_KEY) {
            let saved_gpu = saved.get("gpu").and_then(|v| v.as_str());
            let saved_level = saved.get("level").and_then(|v| v.as_u64()).and_then(|v| u8::try_from(v).ok());
            if saved_gpu == Some(gpu_name) {
                if let Some(level) = saved_level.filter(|l| (1..=MAX_LEVEL).contains(l)) {
                    me.level = level.clamp(1, max_level);
                }
            }
        }
        me.gpu_key = Some(gpu_name.to_owned());
        me
    }

    pub fn profile(&self) -> Profile {
        static FIXED: std::sync::OnceLock<Option<u8>> = std::sync::OnceLock::new();
        let fixed = FIXED.get_or_init(|| {
            std::env::var("RUSTUDIO_AUTO_QUALITY_LEVEL")
                .ok()?
                .parse::<u8>()
                .ok()
                .filter(|level| (1..=MAX_LEVEL).contains(level))
        });
        Profile::at(fixed.unwrap_or(self.level))
    }

    /// Applies a new AutoFRMLevel as the starting level when the setting changes.
    fn sync_start_level(&mut self) {
        let start = AUTO_FRM_START_LEVEL.load(Ordering::Relaxed).clamp(1, max_auto_level());
        if start == self.configured_start_level { return; }
        self.configured_start_level = start;
        self.level = start;
        self.times = History::default();
        self.averages = History::default();
        self.render_times = History::default();
        self.over_budget = 0;
        self.up_delay = 100;
        self.down_delay = 100;
    }

    /// Feed the interval between consecutive rendered frames in milliseconds.
    /// An edit viewport can sleep until input arrives, so idle gaps must not
    /// become render-pressure samples.
    pub fn observe(&mut self, ms: f32, render_ms: Option<f32>) {
        self.sync_start_level();
        if !ms.is_finite() || !(0.1..=500.0).contains(&ms) {
            self.times = History::default();
            self.averages = History::default();
            self.render_times = History::default();
            self.over_budget = 0;
            return;
        }
        self.times.push(ms);
        self.render_times.push(render_ms.unwrap_or(ms));
        self.up_delay = self.up_delay.saturating_sub(1);
        self.down_delay = self.down_delay.saturating_sub(1);

        let average = self.times.mean();
        self.averages.push(average);
        let row = usize::from(self.level - 1);
        let render_average = self.render_times.mean();
        let render_bound = render_average > average * 0.625;
        let fast_drop_ms = if cfg!(any(target_os = "ios", target_os = "android")) { 38.0 } else { 60.0 };
        if self.level > 1 && average > fast_drop_ms && render_bound {
            self.over_budget = self.over_budget.saturating_add(1);
            if self.over_budget == 5 {
                self.step(false, true);
                return;
            }
        } else {
            self.over_budget = 0;
        }
        if self.times.count < HISTORY
            || (self.down_delay != 0 && self.up_delay != 0)
            || self.averages.variance() > 5.0
        {
            return;
        }
        let max_level = max_auto_level();
        let target_ms = if cfg!(any(target_os = "ios", target_os = "android")) {
            TARGET_MS[row].min(20.0)
        } else {
            TARGET_MS[row]
        };
        let next_target_ms = if cfg!(any(target_os = "ios", target_os = "android")) {
            TARGET_MS[(row + 1).min(MAX_LEVEL as usize - 1)].min(20.0)
        } else {
            TARGET_MS[(row + 1).min(MAX_LEVEL as usize - 1)]
        };
        if self.down_delay == 0
            && self.level > 1
            && average > target_ms + 2.0
            && render_bound
        {
            self.step(false, false);
        } else if self.up_delay == 0
            && self.level < max_level
            && render_average < (next_target_ms * 0.8 - self.step_hill[row + 1]).max(if cfg!(any(target_os = "ios", target_os = "android")) { 14.5 } else { 17.5 })
        {
            self.step(true, false);
        }
    }

    fn step(&mut self, up: bool, fast: bool) {
        let previous = self.level;
        if std::env::var_os("RUSTUDIO_QUALITY_TRACE").is_some() {
            let next = if up { self.level + 1 } else { self.level - 1 };
            eprintln!(
                "render quality {} -> {next} (frame {:.2} ms, render {:.2} ms, fast={fast})",
                self.level, self.times.mean(), self.render_times.mean(),
            );
        }
        self.level = if up { self.level + 1 } else { self.level - 1 };
        self.times = History::default();
        self.averages = History::default();
        self.render_times = History::default();
        self.over_budget = 0;
        self.down_delay = if cfg!(any(target_os = "ios", target_os = "android")) { 30 } else { 100 };
        self.up_delay = if up { 150 } else { 150 * self.backoff };
        if self.level > 1 {
            if up == self.last_up || self.backoff >= 10 {
                self.backoff = self.backoff.saturating_sub(1).max(1);
            } else {
                if !up {
                    let hill = &mut self.step_hill[usize::from(previous - 1)];
                    *hill = (*hill + if fast { 0.5 } else { 1.0 }).min(8.0);
                }
                self.backoff += 1;
            }
        }
        self.last_up = up;
        if self.level != previous {
            if let Some(gpu) = self.gpu_key.as_deref() {
                rustudio_core::rustudio_settings::set(
                    AUTO_QUALITY_KEY,
                    Some(serde_json::json!({ "gpu": gpu, "level": self.level })),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_quality_maps_to_the_ten_ingame_quality_bars() {
        assert_eq!(profile_level_for_saved_quality(0), 0);
        assert_eq!(profile_level_for_saved_quality(1), 2);
        assert_eq!(profile_level_for_saved_quality(9), 18);
        assert_eq!(profile_level_for_saved_quality(10), 21);
        assert_eq!(saved_quality_setting_for_level(0), 0);
        assert_eq!(saved_quality_setting_for_level(1), 1);
        assert_eq!(saved_quality_setting_for_level(13), 7);
        assert_eq!(saved_quality_setting_for_level(21), 10);
        for bar in 1..=10 {
            assert_eq!(
                saved_quality_setting_for_level(profile_level_for_saved_quality(bar)),
                bar
            );
        }
    }

    #[test]
    fn fast_backoff_and_slow_recovery() {
        let start_level = AUTO_FRM_START_LEVEL.load(Ordering::Relaxed);
        let mut automatic = Automatic::default();
        assert_eq!(automatic.level, start_level);
        for _ in 0..5 {
            automatic.observe(80.0, None);
        }
        assert_eq!(automatic.level, start_level - 1);
        for _ in 0..149 {
            automatic.observe(16.0, None);
        }
        assert_eq!(automatic.level, start_level - 1);
        automatic.observe(16.0, None);
        assert_eq!(automatic.level, start_level);
    }

    #[test]
    fn non_render_work_does_not_trigger_a_normal_downshift() {
        let start_level = AUTO_FRM_START_LEVEL.load(Ordering::Relaxed);
        let mut automatic = Automatic::default();
        for _ in 0..100 {
            automatic.observe(50.0, Some(12.0));
        }
        assert_ne!(automatic.level, start_level - 1);
    }

    #[test]
    fn sustained_non_render_work_does_not_trigger_fast_backoff() {
        let start_level = AUTO_FRM_START_LEVEL.load(Ordering::Relaxed);
        let mut automatic = Automatic::default();
        for _ in 0..32 {
            automatic.observe(90.0, Some(14.0));
        }
        assert_eq!(automatic.level, start_level);
    }

    #[test]
    fn a_long_idle_gap_does_not_lower_quality() {
        let start_level = AUTO_FRM_START_LEVEL.load(Ordering::Relaxed);
        let mut automatic = Automatic::default();
        for _ in 0..200 {
            automatic.observe(1000.0, None);
        }
        assert_eq!(automatic.level, start_level);
    }

    #[test]
    fn lower_levels_reduce_draw_distance_and_optional_passes() {
        assert_eq!(Profile(1).distance(), 500.0);
        assert!(!Profile(1).ssao());
        assert!(Profile(1).clouds());
        assert!(Profile::clouds_at_level(1, false));
        assert!(Profile::clouds_at_level(1, true));
        assert!(Profile::clouds_at_level(7, false));
        assert!(Profile::clouds_at_level(7, true));
        assert!(!Profile::clouds_at_level(0, false));
        assert_eq!(Profile(21).distance(), 100000.0);
        assert!(Profile(21).ssao());
        assert_eq!(
            Profile(21).particle_budget(),
            rustudio_core::mech::FX_PARTICLES_MAX
        );
    }

    #[test]
    fn rendering_feature_boundaries_match_studio_profile() {
        assert!(!Profile::at(5).bloom());
        assert!(Profile::at(6).bloom());
        assert_eq!(Profile::at(7).post_fx_tier(), 0);
        assert_eq!(Profile::at(8).post_fx_tier(), 1);
        assert_eq!(Profile::at(11).post_fx_tier(), 1);
        assert_eq!(Profile::at(12).post_fx_tier(), 2);
        assert_eq!(Profile::at(15).post_fx_tier(), 2);
        assert_eq!(Profile::at(16).post_fx_tier(), 3);
        assert_eq!(Profile::at(16).samples(), 1);
        assert_eq!(Profile::at(17).samples(), 2);
        assert_eq!(Profile::at(18).samples(), 4);
        assert!(!Profile::at(19).ssao());
        assert!(Profile::at(20).ssao());
        assert!(!Profile::at(15).depth_of_field());
        assert!(Profile::at(16).depth_of_field());
        assert!(!Profile::at(15).sun_rays());
        assert!(Profile::at(16).sun_rays());
    }

    #[test]
    fn native_automatic_quality_can_reach_full_profile() {
        if !cfg!(target_arch = "wasm32") {
            assert_eq!(max_auto_level(), MAX_LEVEL);
            let max = Profile::at(max_auto_level());
            assert!(max.clouds());
            assert!(max.sun_rays());
            assert!(max.depth_of_field());
        }
    }

    #[test]
    fn maximum_profile_is_level_21_with_highest_optional_features() {
        let max = Profile::at(u8::MAX);
        assert_eq!(max.level(), MAX_LEVEL);
        assert!(max.bloom());
        assert!(max.clouds());
        assert!(max.depth_of_field());
        assert!(max.sun_rays());
        assert!(max.ssao());
        assert_eq!(max.samples(), 4);
    }

    #[test]
    fn small_part_cull_cutoff_matches_studio_endpoints() {
        // At 1080p, diameter cutoff interpolates linearly from 8.0 px (L0) to
        // 1.0 px (L21), with radius = half diameter.
        assert!((Profile::at(21).lod_radius_pixels(1080) - 0.5).abs() < 1e-5);
        assert!((Profile::at(8).lod_radius_pixels(1080) - (0.5 * (8.0 - 7.0 * 8.0 / 21.0))).abs() < 1e-5);
        assert!((Profile::at(1).lod_radius_pixels(1080) - (0.5 * (8.0 - 7.0 / 21.0))).abs() < 1e-5);
    }

    #[test]
    fn post_fx_tier_and_cutoffs_match_studio() {
        assert_eq!(Profile::at(1).post_fx_tier(), 0);
        assert_eq!(Profile::at(7).post_fx_tier(), 0);
        assert_eq!(Profile::at(8).post_fx_tier(), 1);
        assert_eq!(Profile::at(11).post_fx_tier(), 1);
        assert_eq!(Profile::at(12).post_fx_tier(), 2);
        assert_eq!(Profile::at(15).post_fx_tier(), 2);
        assert_eq!(Profile::at(16).post_fx_tier(), 3);
        assert_eq!(Profile::at(21).post_fx_tier(), 3);
        assert!(!Profile::at(5).bloom());
        assert!(Profile::at(6).bloom());
        assert!(!Profile::at(15).depth_of_field());
        assert!(Profile::at(16).depth_of_field());
        assert!(!Profile::at(15).sun_rays());
        assert!(Profile::at(16).sun_rays());
    }

    #[test]
    fn particle_overdraw_budget_scales_monotonically_with_quality() {
        let mut prev = Profile::at(1).particle_overdraw_budget();
        assert!(prev >= 16.0 && prev <= 40.0, "L1 overdraw budget out of range: {prev}");
        for lvl in 2..=21 {
            let cur = Profile::at(lvl).particle_overdraw_budget();
            assert!(cur >= prev, "L{lvl} overdraw budget {cur} < L{} {prev}", lvl - 1);
            prev = cur;
        }
        assert!(prev <= 160.0, "L21 overdraw budget should stay bounded: {prev}");
        assert!(default_particle_overdraw_budget() >= Profile::at(1).particle_overdraw_budget());
    }

    #[test]
    fn automatic_persists_and_restores_learned_level_per_gpu() {
        rustudio_core::rustudio_settings::set(AUTO_QUALITY_KEY, None);
        let start_level = AUTO_FRM_START_LEVEL.load(Ordering::Relaxed);
        let mut first = Automatic::for_gpu("TestGPU-Alpha");
        assert_eq!(first.level, start_level);
        // Trigger a fast downshift so the ladder learns the previous level.
        for _ in 0..5 {
            first.observe(80.0, None);
        }
        assert_eq!(first.level, start_level - 1);

        // Next session on the same GPU starts at the learned level.
        let restored = Automatic::for_gpu("TestGPU-Alpha");
        assert_eq!(restored.level, start_level - 1);

        // A different GPU ignores the saved level and starts at the default.
        let other = Automatic::for_gpu("TestGPU-Beta");
        assert_eq!(other.level, start_level);

        // Clean up global in-memory setting.
        rustudio_core::rustudio_settings::set(AUTO_QUALITY_KEY, None);
    }
}
