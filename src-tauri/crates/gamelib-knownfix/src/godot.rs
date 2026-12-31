//! The Godot default: `nvapi64` disabled for a Godot game's own exe under CrossOver.
//!
//! Godot 4's OpenGL startup writes an NVIDIA driver profile whenever `nvapi64.dll` loads, and calls the functions it
//! looks up without a NULL check. CrossOver's nvapi64 answers the init call and not the rest, so the game jumps to
//! address 0 before its window opens (measured on Overlooting 3410180, 53-19, and Our Free World Demo, 2026-12-30:
//! `.planning/debug/resolved/our-free-world-demo-crashes.md`). With the DLL disabled Godot skips that step.
//!
//! The renderer cannot be read from outside the game, so every Godot exe gets the override; a Vulkan or D3D12 one does
//! not run the code that needs the DLL. CrossOver only: no other engine was measured.
//!
//! The override is a default, so anything already said about nvapi64 wins: a value in the bottle's `user.reg` (the
//! player's, or the one an earlier launch wrote) and the game's own tier-2 profile. A bottle that has the value is
//! never scanned again, and the answer for a game that is not Godot is kept while the app runs.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::SystemTime;

use memchr::memmem;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::ctx::KnownFixCtx;
use crate::jsvalue::JsValue;
use crate::reader;
use crate::registry::{self, RegistryRun, LAUNCHER_RUN_OPTIONS};
use crate::types::{KnownFixProfile, Runner};

/// The DLL the default disables.
pub const NVAPI_DLL: &str = "nvapi64";

/// The strings a Godot exe that can crash holds. Both are asked: of 887 Windows programs on the operator's Mac only the
/// Godot game held both, while ten others (four Unreal games among them) held the second alone (2026-12-30).
const SIGNALS: [&[u8]; 2] = [b"Godot Engine", b"nvapi_QueryInterface"];

/// How much of the exe is read. The engine's strings are in its own sections, ahead of the game data an exe can carry
/// after them, so a larger file is read up to here and not skipped.
const MAX_SCAN_BYTES: u64 = 512 * 1024 * 1024;

const SCAN_CHUNK: usize = 1024 * 1024;

/// The name the scan holds shutdown under.
const SCAN_REGISTRANT: &str = "knownfix-godot-scan";

/// An exe as it was when it was scanned: a changed file is scanned again.
type ExeStamp = (PathBuf, u64, Option<SystemTime>);

/// The answers of this run of the app.
fn scanned() -> MutexGuard<'static, HashMap<ExeStamp, bool>> {
    static SCANNED: OnceLock<Mutex<HashMap<ExeStamp, bool>>> = OnceLock::new();
    SCANNED
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Whether the first `limit` bytes of `path` hold every signal. `None` when `stop` fired before there was an answer.
fn holds_signals(
    path: &Path,
    limit: u64,
    stop: &CancellationToken,
) -> std::io::Result<Option<bool>> {
    let finders = SIGNALS.map(memmem::Finder::new);
    let mut found = [false; SIGNALS.len()];
    // The end of each chunk is carried over, so a signal that straddles two reads is still found.
    let keep = SIGNALS.iter().map(|s| s.len()).max().unwrap_or(1) - 1;
    let mut file = File::open(path)?.take(limit);
    let mut window: Vec<u8> = Vec::with_capacity(SCAN_CHUNK + keep);
    let mut chunk = vec![0u8; SCAN_CHUNK];
    loop {
        if stop.is_cancelled() {
            return Ok(None);
        }
        let read = file.read(&mut chunk)?;
        if read == 0 {
            return Ok(Some(false));
        }
        window.extend_from_slice(&chunk[..read]);
        for (finder, found) in finders.iter().zip(&mut found) {
            *found = *found || finder.find(&window).is_some();
        }
        if found.iter().all(|f| *f) {
            return Ok(Some(true));
        }
        window.drain(..window.len().saturating_sub(keep));
    }
}

/// Whether `exe` is a Godot game that can crash, scanned on the blocking pool under a shutdown registrant. A quit and a
/// dropped caller both stop the scan. A file that cannot be read is no Godot game, with one warning unless it is absent.
async fn is_godot(ctx: &KnownFixCtx, label: &str, exe: &Path) -> bool {
    let warn = |error: &std::io::Error| {
        if error.kind() != std::io::ErrorKind::NotFound {
            ctx.log_warn(&format!(
                "{label}: Godot detection could not read the exe: {}",
                error.kind()
            ));
        }
    };
    let stamp: ExeStamp = match std::fs::metadata(exe) {
        Ok(meta) if meta.is_file() => (exe.to_path_buf(), meta.len(), meta.modified().ok()),
        Ok(_) => return false,
        Err(error) => {
            warn(&error);
            return false;
        }
    };
    let known = scanned().get(&stamp).copied();
    if let Some(answer) = known {
        return answer;
    }
    let stop = ctx.engine.shutdown.token().child_token();
    let _stops_the_scan = stop.clone().drop_guard();
    let held = ctx.engine.shutdown.register(SCAN_REGISTRANT);
    let path = exe.to_path_buf();
    let scan = tokio::task::spawn_blocking(move || {
        let _held = held;
        holds_signals(&path, MAX_SCAN_BYTES, &stop)
    })
    .await
    .unwrap_or_else(|_| Err(std::io::Error::other("the scan task was lost")));
    match scan {
        Ok(Some(answer)) => {
            scanned().insert(stamp, answer);
            answer
        }
        Ok(None) => false,
        Err(error) => {
            warn(&error);
            false
        }
    }
}

/// Whether the bottle's `user.reg` text already says something about nvapi64, for this exe or for every program. Any
/// value counts, and so does the `*nvapi64` spelling Wine also reads.
fn bottle_decides(user_reg: &str, exe_name: &str) -> bool {
    let sections = [
        "[software\\\\wine\\\\dlloverrides]".to_string(),
        format!(
            "[software\\\\wine\\\\appdefaults\\\\{}\\\\dlloverrides]",
            exe_name.to_lowercase()
        ),
    ];
    let names = [format!("\"{NVAPI_DLL}\"="), format!("\"*{NVAPI_DLL}\"=")];
    let mut inside = false;
    for line in user_reg.lines() {
        let line = line.to_lowercase();
        if line.starts_with('[') {
            inside = sections.iter().any(|s| line.starts_with(s.as_str()));
        } else if inside && names.iter().any(|n| line.starts_with(n.as_str())) {
            return true;
        }
    }
    false
}

/// Whether the game's own profile already names nvapi64 for this exe.
fn profile_decides(profile: Option<&KnownFixProfile>, exe_name: &str) -> bool {
    profile
        .and_then(|p| p.dll_overrides.as_ref())
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|entry| {
            entry["exe"]
                .as_str()
                .is_some_and(|exe| exe.eq_ignore_ascii_case(exe_name))
                && entry["dlls"]
                    .as_object()
                    .is_some_and(|dlls| dlls.keys().any(|dll| dll.eq_ignore_ascii_case(NVAPI_DLL)))
        })
}

/// The file name of `exe` when its launch should have nvapi64 disabled: a Windows program that is a Godot game, in a
/// bottle (`bottle_dir`) and with a profile that say nothing about the DLL yet. The caller has checked that the launch
/// is CrossOver's. Never fails: a doubt about the exe answers `None` and the launch goes on as it was.
pub async fn exe_to_override(
    ctx: &KnownFixCtx,
    label: &str,
    exe: &Path,
    bottle_dir: &Path,
    profile: Option<&KnownFixProfile>,
) -> Option<String> {
    let name = exe.file_name()?.to_str()?;
    if !exe
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        || profile_decides(profile, name)
    {
        return None;
    }
    // A bottle with no readable `user.reg` has decided nothing.
    if let Ok(bytes) = std::fs::read(bottle_dir.join("user.reg")) {
        if bottle_decides(&String::from_utf8_lossy(&bytes), name) {
            return None;
        }
    }
    if !is_godot(ctx, label, exe).await {
        return None;
    }
    ctx.log_info(&format!(
        "{label}: Godot game under CrossOver, disabling {NVAPI_DLL} for its exe"
    ));
    Some(name.to_string())
}

/// The non-Steam launch hook, called when the runner knows the program it is about to start: writes the default into the
/// game's own bottle. `game_settings` are the settings the launch runs with. Does nothing for any engine but CrossOver.
pub async fn apply_launch_default(
    ctx: &KnownFixCtx,
    app_name: &str,
    runner: Runner,
    game_settings: &Value,
    program: Option<&Path>,
) {
    let Some(run) = registry::wine_run(ctx, game_settings, LAUNCHER_RUN_OPTIONS) else {
        return;
    };
    apply_launch_default_with(ctx, app_name, runner, game_settings, program, &run).await;
}

/// [`apply_launch_default`] over a given run.
pub async fn apply_launch_default_with(
    ctx: &KnownFixCtx,
    app_name: &str,
    runner: Runner,
    game_settings: &Value,
    program: Option<&Path>,
    run: &dyn RegistryRun,
) {
    if game_settings["wineVersion"]["type"] != "crossover" {
        return;
    }
    let bottle = registry::prefix_dir(&ctx.engine.paths.user_home, game_settings);
    let (Some(program), Some(bottle)) = (program, bottle) else {
        return;
    };
    let label = format!("{} {app_name}", runner.as_str());
    let profile = reader::read_known_fix_profile(ctx, app_name, runner);
    let Some(exe) = exe_to_override(ctx, &label, program, &bottle, profile.as_ref()).await else {
        return;
    };
    let overrides = JsValue::from_value(&json!([
        { "exe": exe, "dlls": { NVAPI_DLL: "disabled" } }
    ]));
    let raw = registry::profile_registry_fixes_js(ctx, None, Some(&overrides), &label);
    registry::apply_registry_fixes(ctx, raw.as_ref(), &label, run, Some(&bottle)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(bytes: &[u8], limit: u64) -> Option<bool> {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("game.exe");
        std::fs::write(&exe, bytes).unwrap();
        holds_signals(&exe, limit, &CancellationToken::new()).unwrap()
    }

    #[test]
    fn both_signals_are_needed_and_one_that_straddles_two_reads_is_found() {
        let mut both = vec![0u8; SCAN_CHUNK * 2 + 100];
        both[10..22].copy_from_slice(SIGNALS[0]);
        let at = SCAN_CHUNK - 7;
        both[at..at + SIGNALS[1].len()].copy_from_slice(SIGNALS[1]);
        assert_eq!(scan(&both, MAX_SCAN_BYTES), Some(true));
        // The scan ends at the limit, and one signal alone is another engine.
        assert_eq!(scan(&both, 1000), Some(false));
        assert_eq!(scan(SIGNALS[0], MAX_SCAN_BYTES), Some(false));
        assert_eq!(scan(SIGNALS[1], MAX_SCAN_BYTES), Some(false));
        assert_eq!(scan(b"", MAX_SCAN_BYTES), Some(false));
    }

    #[test]
    fn a_stopped_scan_has_no_answer() {
        let stop = CancellationToken::new();
        stop.cancel();
        let file = tempfile::NamedTempFile::new().unwrap();
        assert_eq!(holds_signals(file.path(), 10, &stop).unwrap(), None);
    }

    #[test]
    fn any_value_for_the_exe_or_for_every_program_decides() {
        let reg = |section: &str, value: &str| {
            format!("WINE REGISTRY Version 2\n\n[{section}] 1798619273\n#time=1\n{value}\n")
        };
        let own = "Software\\\\Wine\\\\AppDefaults\\\\My Game.exe\\\\DllOverrides";
        let all = "Software\\\\Wine\\\\DllOverrides";
        for (section, value) in [
            (own, "\"nvapi64\"=\"\""),
            (own, "\"nvapi64\"=\"builtin\""),
            (all, "\"*nvapi64\"=\"native,builtin\""),
        ] {
            assert!(bottle_decides(&reg(section, value), "my game.EXE"));
        }
        assert!(!bottle_decides(&reg(own, "\"nvapi64\"=\"\""), "Other.exe"));
        assert!(!bottle_decides(&reg(own, "\"nvapi\"=\"\""), "My Game.exe"));
        assert!(!bottle_decides(
            &reg("Software\\\\Other", "\"nvapi64\"=\"\""),
            "My Game.exe"
        ));
        assert!(!bottle_decides("", "My Game.exe"));
    }
}
