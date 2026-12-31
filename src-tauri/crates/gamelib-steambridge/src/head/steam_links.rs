//! The `steam://` protocol handler of a bridge bottle (quick 261230-tzd).
//!
//! A game that opens a `steam://` link itself (`ShellExecute`, Unity's `OpenURL`) needs a handler in its bottle. A new
//! bottle registers `http` and `https` with `winebrowser.exe` and nothing for `steam`, which the Windows Steam client
//! registers when it is installed; a bridge bottle has no Steam client. [`register_steam_links`] writes the same handler
//! for `steam`, so `winebrowser.exe` hands the link to macOS and Mac Steam opens it (measured on CrossOver and on
//! Wine-Staging 11.20).
//!
//! It runs on every bridge launch, so it covers bottles made before it existed. A bottle that already has an open
//! command for `steam` is left alone: the check reads `system.reg` and starts no wine session.
//!
//! The handler takes every `steam://` action, as the one on Windows does; a protocol key cannot name the allowed ones.
//!
//! Secret hygiene (T-28-04): a line names an app id and an exit code, never a path or wine's stderr.

use std::path::Path;

use gamelib_engine::bottles::paths::bottle_dir;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_wine::wine_cmd::env::GameSettingsView;

use super::known_fixes::settings_value;
use super::ports::KnownFixPorts;

const STEAM_CLASS_KEY: &str = "HKEY_LOCAL_MACHINE\\Software\\Classes\\steam";
const STEAM_COMMAND_KEY: &str =
    "HKEY_LOCAL_MACHINE\\Software\\Classes\\steam\\shell\\open\\command";
/// The open command a new bottle gives `http` and `https`.
const OPEN_COMMAND: &str = "\"C:\\windows\\system32\\winebrowser.exe\" \"%1\"";
/// [`STEAM_COMMAND_KEY`] as a section header of wine's `system.reg`, in lower case.
const COMMAND_SECTION: &str = "[software\\\\classes\\\\steam\\\\shell\\\\open\\\\command]";

/// Whether a wine `system.reg` body holds a default value under the `steam` open command, whatever it is.
fn has_steam_handler(system_reg: &str) -> bool {
    system_reg
        .lines()
        .skip_while(|line| !line.to_ascii_lowercase().starts_with(COMMAND_SECTION))
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .any(|line| line.starts_with("@="))
}

/// The two `reg add` argument lists. The open command is last: it is what [`has_steam_handler`] looks for, so a pair that
/// was cut short is written again at the next launch.
fn commands() -> [Vec<String>; 2] {
    [
        vec![
            "reg",
            "add",
            STEAM_CLASS_KEY,
            "/v",
            "URL Protocol",
            "/t",
            "REG_SZ",
            "/d",
            "",
            "/f",
        ],
        vec![
            "reg",
            "add",
            STEAM_COMMAND_KEY,
            "/ve",
            "/t",
            "REG_SZ",
            "/d",
            OPEN_COMMAND,
            "/f",
        ],
    ]
    .map(|parts| parts.into_iter().map(str::to_string).collect())
}

/// Gives the bottle `settings` name a `steam://` handler when it has none. Never fails: a write that does not exit with
/// code 0 logs one warning, the rest is skipped and the launch continues. Settings that name no bottle, and a bottle
/// whose `system.reg` cannot be read, are left alone.
pub async fn register_steam_links(
    ports: &dyn KnownFixPorts,
    fix: &KnownFixCtx,
    app_id: &str,
    settings: &GameSettingsView,
) {
    let bottle = &settings.wine_crossover_bottle;
    if bottle.is_empty() {
        return;
    }
    let system_reg = Path::new(&bottle_dir(&fix.engine.paths.user_home, bottle)).join("system.reg");
    let Ok(bytes) = std::fs::read(system_reg) else {
        return;
    };
    if has_steam_handler(&String::from_utf8_lossy(&bytes)) {
        return;
    }
    let log = fix.engine.log.as_ref();
    let value = settings_value(settings);
    for parts in commands() {
        let code = match ports.reg_add(value.clone(), parts).await {
            Ok(run) if run.code == Some(0) => continue,
            Ok(run) => run
                .code
                .map_or_else(|| "null".to_string(), |c| c.to_string()),
            Err(word) => word,
        };
        if let Some(log) = log {
            log.warn(&format!(
                "Steam {app_id}: could not register the steam link handler (code={code})"
            ));
        }
        return;
    }
    if let Some(log) = log {
        log.info(&format!(
            "Steam {app_id}: registered the steam link handler in the bridge bottle"
        ));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use gamelib_core::clock::SystemClock;
    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
    use gamelib_engine::sinks::EngineLog;
    use gamelib_store::host::StoreHost;
    use serde_json::{json, Value};

    use super::*;
    use crate::head::ports::WineRun;

    const HTTP_ONLY: &str = "WINE REGISTRY Version 2\n\n[Software\\\\Classes\\\\http\\\\shell\\\\open\\\\command] 1793988522\n#time=1dd6e19db43f098\n@=\"\\\"C:\\\\windows\\\\system32\\\\winebrowser.exe\\\" \\\"%1\\\"\"\n\n";
    /// As wine wrote it in the measurement.
    const STEAM: &str = "[Software\\\\Classes\\\\steam] 1798619620\n#time=1dd983878c6bdd0\n\"URL Protocol\"=\"\"\n\n[Software\\\\Classes\\\\steam\\\\shell\\\\open\\\\command] 1798619620\n#time=1dd983878c6c19a\n@=\"\\\"C:\\\\windows\\\\system32\\\\winebrowser.exe\\\" \\\"%1\\\"\"\n\n";

    /// Answers each `reg add` with the next scripted code (0 when none is left) and keeps its parts.
    #[derive(Default)]
    struct Regs {
        codes: Mutex<Vec<Option<i32>>>,
        ran: Mutex<Vec<Vec<String>>>,
    }

    impl KnownFixPorts for Regs {
        fn run_wine(
            &self,
            _: Value,
            _: Vec<String>,
            _: bool,
        ) -> BoxFuture<Result<WineRun, String>> {
            unreachable!("the handler is written through reg_add only")
        }
        fn reg_add(&self, _: Value, parts: Vec<String>) -> BoxFuture<Result<WineRun, String>> {
            self.ran.lock().unwrap().push(parts);
            let mut codes = self.codes.lock().unwrap();
            let code = if codes.is_empty() {
                Some(0)
            } else {
                codes.remove(0)
            };
            Box::pin(async move {
                Ok(WineRun {
                    code,
                    stderr: "/Users/someone/Bottle".to_string(),
                })
            })
        }
        fn winetricks_install(
            &self,
            _: Value,
            _: String,
            _: Vec<String>,
        ) -> BoxFuture<Result<Vec<String>, String>> {
            unreachable!()
        }
        fn apply_registry(
            &self,
            _: String,
            _: String,
            _: Value,
            _: Option<PathBuf>,
        ) -> BoxFuture<Result<(), String>> {
            unreachable!()
        }
        fn resolve_overlay_env(
            &self,
            _: String,
            _: String,
            _: Option<String>,
            _: BTreeMap<String, String>,
        ) -> BoxFuture<Result<Value, String>> {
            unreachable!()
        }
        fn pe_imported_dlls(&self, _: PathBuf) -> BoxFuture<Result<Value, String>> {
            unreachable!()
        }
        fn send_status(&self, _: Value) {}
        fn process_env(&self, _: &str) -> Option<String> {
            None
        }
    }

    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl EngineLog for Lines {
        fn info(&self, line: &str) {
            self.0.lock().unwrap().push(format!("info {line}"));
        }
        fn warn(&self, line: &str) {
            self.0.lock().unwrap().push(format!("warn {line}"));
        }
        fn error(&self, line: &str) {
            self.0.lock().unwrap().push(format!("error {line}"));
        }
    }

    /// One launch against a bottle whose `system.reg` is `system_reg`: the writes asked for and the lines logged.
    fn launch(
        system_reg: Option<&str>,
        codes: Vec<Option<i32>>,
    ) -> (Vec<Vec<String>>, Vec<String>) {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().to_path_buf();
        let bottle = PathBuf::from(bottle_dir(&root, "GameLibSteamBridge-7"));
        std::fs::create_dir_all(&bottle).unwrap();
        if let Some(text) = system_reg {
            std::fs::write(bottle.join("system.reg"), text).unwrap();
        }
        let lines = Arc::new(Lines::default());
        let engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                tools_path: root.join("tools"),
                user_data: root.join("app"),
                app_folder: root.join("app"),
                user_home: root.clone(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        )
        .with_log(lines.clone());
        let fix = KnownFixCtx::new(Arc::new(engine), None, "https://relay.test", "0.0.0");
        let settings: GameSettingsView = serde_json::from_value(json!({
            "wineVersion": { "bin": "/cx/wine", "name": "CrossOver", "type": "crossover" },
            "wineCrossoverBottle": "GameLibSteamBridge-7",
        }))
        .unwrap();
        let ports = Regs {
            codes: Mutex::new(codes),
            ..Regs::default()
        };
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(register_steam_links(&ports, &fix, "7", &settings));
        let logged = lines.0.lock().unwrap().clone();
        (ports.ran.into_inner().unwrap(), logged)
    }

    #[test]
    fn a_bottle_without_a_handler_gets_the_protocol_and_then_its_open_command() {
        let (ran, lines) = launch(Some(HTTP_ONLY), vec![]);
        assert_eq!(ran, commands());
        assert_eq!(ran[0][3..5], ["/v", "URL Protocol"]);
        assert_eq!(ran[1][2], STEAM_COMMAND_KEY);
        assert_eq!(ran[1][7], r#""C:\windows\system32\winebrowser.exe" "%1""#);
        assert_eq!(
            lines,
            ["info Steam 7: registered the steam link handler in the bridge bottle"]
        );
    }

    #[test]
    fn a_bottle_with_any_handler_is_left_alone_in_silence() {
        let own = STEAM.replace("winebrowser.exe", "other.exe");
        for text in [format!("{HTTP_ONLY}{STEAM}"), own, STEAM.to_uppercase()] {
            assert_eq!(launch(Some(&text), vec![]), (vec![], vec![]), "{text}");
        }
    }

    #[test]
    fn the_protocol_key_without_its_open_command_is_written_again() {
        let cut = STEAM.split("\n\n").next().unwrap();
        assert_eq!(launch(Some(cut), vec![]).0.len(), 2);
        // A value of the next section is not the command's.
        let empty = "[Software\\\\Classes\\\\steam\\\\shell\\\\open\\\\command] 1\n\n[Software\\\\Classes\\\\x] 1\n@=\"y\"\n";
        assert_eq!(launch(Some(empty), vec![]).0.len(), 2);
    }

    #[test]
    fn a_failed_write_stops_the_pair_and_logs_its_code_and_no_stderr() {
        for (code, word) in [(Some(1), "1"), (None, "null")] {
            let (ran, lines) = launch(Some(HTTP_ONLY), vec![code]);
            assert_eq!(ran.len(), 1);
            assert_eq!(
                lines,
                [format!(
                    "warn Steam 7: could not register the steam link handler (code={word})"
                )]
            );
        }
    }

    #[test]
    fn a_bottle_with_no_readable_registry_is_left_alone() {
        assert_eq!(launch(None, vec![]), (vec![], vec![]));
    }
}
