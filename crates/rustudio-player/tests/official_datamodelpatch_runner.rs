use std::path::PathBuf;

use rustudio_core::log::Level;
use rustudio_player::game::Game;

#[test]
fn downloaded_official_datamodelpatch_runs_through_real_play_runner() {
    let requested = PathBuf::from(
        std::env::var_os("RUSTUDIO_DATAMODELPATCH_FILE")
            .expect("CI must provide the freshly downloaded official DataModelPatch"),
    );
    let resolved = rustudio_core::core_scripts::patch_path()
        .expect("the actual Play runner must resolve a DataModelPatch");
    assert_eq!(
        resolved, requested,
        "Play must use the exact downloaded RBXM path, not a bundled or external Studio copy"
    );

    // This is the same Play startup path used by the editor. A local client
    // avoids account/avatar network requests while still starting StarterScript.
    std::env::set_var("RUSTUDIO_CORE_SCRIPTS", "1");
    let mut game = Game::new(None);
    game.start_play_multi_joined(1);

    let output = game
        .log
        .iter()
        .map(|line| format!("{:?}: {}", line.level, line.text))
        .collect::<Vec<_>>();
    for line in &output {
        eprintln!("{line}");
    }

    let loaded_from_download = output.iter().any(|line| {
        line.contains("CoreScripts:")
            && line.contains("modules and")
            && line.contains(&requested.display().to_string())
    });
    assert!(
        loaded_from_download,
        "the Play runner did not report loading the downloaded patch: {output:#?}"
    );

    assert!(
        output.iter().any(|line| line.contains("CoreScripts: StarterScript started")),
        "the official patch's compiled StarterScript did not start: {output:#?}"
    );

    let core_errors: Vec<_> = game
        .log
        .iter()
        .filter(|line| {
            line.level == Level::Error
                && (line.text.contains("CoreScripts:") || line.text.contains("StarterScript"))
        })
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        core_errors.is_empty(),
        "the official CoreScript runner reported startup errors: {core_errors:#?}"
    );
}
