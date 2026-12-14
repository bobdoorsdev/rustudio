//! Play and Stop reset process-wide graphics settings. Run this lifecycle
//! in its own test binary so parallel player tests cannot reset them mid-play.

use rustudio_engine::runtime::{RunMode, Side};
use rustudio_player::game::Game;

#[test]
fn first_play_hydrates_persisted_saved_quality_level() {
    use rustudio_engine::runtime::domains::services;

    struct Guard {
        path: std::path::PathBuf,
        editor_quality: Option<u8>,
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            services::set_test_ugs_settings_file(None);
            let _ = std::fs::remove_file(&self.path);
            let _ = std::fs::remove_file(self.path.with_extension("json.tmp"));
            let mut share = rustudio_engine::gui::share();
            share.editor_quality = self.editor_quality;
            share.saved_quality = None;
        }
    }

    let path = std::env::temp_dir().join(format!(
        "rustudio-test-ugs-quality-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::write(
        &path,
        r#"{"SavedQualityLevel":{"enum":"SavedQualitySetting","value":10}}"#,
    )
    .unwrap();
    let previous_editor_quality = {
        let mut share = rustudio_engine::gui::share();
        let previous = share.editor_quality;
        share.editor_quality = Some(21);
        previous
    };
    let _guard = Guard { path: path.clone(), editor_quality: previous_editor_quality };
    services::set_test_ugs_settings_file(Some(path.clone()));
    // Simulate a fresh Rustudio launch where KEEP_UGS_PERSIST starts false.
    services::set_keep_game_settings(false);

    let mut game = Game::new(None);
    game.keep_game_settings = true;
    game.start_play(RunMode::Play, &mut (), false, None);

    assert_eq!(
        game.run_luau(
            Side::Client,
            r#"
            local ugs = UserSettings():GetService("UserGameSettings")
            assert(
                ugs.SavedQualityLevel == Enum.SavedQualitySetting.QualityLevel10,
                "expected QualityLevel10 on first Play, got " .. tostring(ugs.SavedQualityLevel)
            )
            "#,
        ),
        None
    );
    assert_eq!(rustudio_engine::gui::share().saved_quality, Some(10));
    assert_eq!(
        game.run_luau(
            Side::Client,
            r#"
            assert(
                UserSettings():GetService("UserGameSettings").SavedQualityLevel
                    == Enum.SavedQualitySetting.QualityLevel10,
                "Editor Quality Level 21 should map to the top in-game quality bar"
            )
            "#,
        ),
        None
    );

    // Updating SavedQualityLevel persists to disk and survives the next Play.
    assert_eq!(
        game.run_luau_as(
            Side::Client,
            r#"
            UserSettings():GetService("UserGameSettings").SavedQualityLevel =
                Enum.SavedQualitySetting.QualityLevel7
            "#,
            rustudio_engine::runtime::security::CORE,
        ),
        None
    );
    game.stop_play(&mut ());
    services::set_keep_game_settings(false);
    // The in-game slider is now the active source, rather than the editor
    // preference, so its persisted Level 7 survives the next Play session.
    rustudio_engine::gui::share().editor_quality = None;

    game.start_play(RunMode::Play, &mut (), false, None);
    assert_eq!(
        game.run_luau(
            Side::Client,
            r#"
            local ugs = UserSettings():GetService("UserGameSettings")
            assert(
                ugs.SavedQualityLevel == Enum.SavedQualitySetting.QualityLevel7,
                "expected QualityLevel7 on next Play, got " .. tostring(ugs.SavedQualityLevel)
            )
            "#,
        ),
        None
    );
    assert_eq!(rustudio_engine::gui::share().saved_quality, Some(7));
    game.stop_play(&mut ());
}
