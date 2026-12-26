//! The program `gogdl launch` starts on Windows, read ahead of the run (quick 261227-czv): it decides whether the launch
//! keeps its console window (`gamelib_launch`'s `needs_console`).

use std::path::{Path, PathBuf};

use gamelib_store::json::{self, Json};

use crate::command::LaunchArgv;

/// The file `gogdl launch` runs for `launch`, found as gogdl finds it: `--override-exe`, else the play task `--prefer-task`
/// names in `goggame-<id>.info`, else the primary one. Logs nothing: `None` (no file, no such task, a macOS or Linux
/// install) is an answer.
pub(crate) fn launch_program(launch: &LaunchArgv) -> Option<PathBuf> {
    let folder = Path::new(&launch.install_path);
    if let Some(exe) = launch.override_exe.as_deref().filter(|e| !e.is_empty()) {
        return Some(folder.join(exe));
    }
    let bytes = std::fs::read(folder.join(format!("goggame-{}.info", launch.app_id))).ok()?;
    let info = json::parse(&bytes).ok()?;
    let tasks = info.get("playTasks")?.as_array()?;
    let task = preferred_task(launch)
        .and_then(|index| tasks.get(index))
        .or_else(|| {
            tasks
                .iter()
                .find(|task| matches!(task.get("isPrimary"), Some(Json::Bool(true))))
        })?;
    Some(folder.join(task.get("path")?.as_str()?))
}

/// The `--prefer-task` index: the modded Cyberpunk launch's, or the one a launch option carries (`launch_options`).
fn preferred_task(launch: &LaunchArgv) -> Option<usize> {
    if launch.prefer_task {
        return Some(0);
    }
    let mut words = launch.launch_options.split_whitespace();
    words.find(|word| *word == "--prefer-task")?;
    words.next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_the_override_then_the_preferred_task_then_the_primary_one() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("goggame-7.info"),
            r#"{"playTasks":[{"path":"setup.exe"},{"path":"bin/game.exe","isPrimary":true},{"type":"URLTask"}]}"#,
        )
        .unwrap();
        let mut launch = LaunchArgv {
            install_path: dir.path().to_string_lossy().into_owned(),
            override_exe: None,
            app_id: "7".into(),
            wine_flags: Vec::new(),
            platform: "windows".into(),
            launch_options: String::new(),
            known_fix_args: Vec::new(),
            launcher_args: String::new(),
            caller_args: Vec::new(),
            prefer_task: false,
        };
        let file = |name: &str| Some(dir.path().join(name));
        assert_eq!(launch_program(&launch), file("bin/game.exe"));
        launch.launch_options = "--prefer-task 0".into();
        assert_eq!(launch_program(&launch), file("setup.exe"));
        launch.launch_options = "--prefer-task 9".into();
        assert_eq!(launch_program(&launch), file("bin/game.exe"));
        launch.launch_options = "--prefer-task 2".into();
        assert_eq!(launch_program(&launch), None);
        launch.override_exe = Some("other.exe".into());
        assert_eq!(launch_program(&launch), file("other.exe"));
        launch.override_exe = None;
        launch.app_id = "8".into();
        assert_eq!(launch_program(&launch), None);
    }
}
