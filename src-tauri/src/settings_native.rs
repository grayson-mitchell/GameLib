//! The boot's settings writes (98.1-04), run once from `run_setup` before the sidecar is spawned: the
//! first `config.json` of a fresh profile, then the `store/config.json` `settings` mirror brought in line
//! with the global settings.
//!
//! Local document writes only: no process, no network, no thread, and nothing is held past return
//! (T-98.1-08). A failure is one fixed log line and boot goes on.

use std::sync::Arc;

use gamelib_engine::config::SettingsFacts;
use gamelib_engine::ctx::EngineCtx;
use gamelib_engine::settings_write::{resync_settings_mirror, write_fresh_profile, WriteRefusal};

use crate::{engine_dispatch, legendary_dispatch, shell_log};

/// The boot step. Before `engine_dispatch::install` there is no context to write with.
pub(crate) fn boot_settings() {
    boot_settings_with(
        engine_dispatch::engine_ctx().map(Arc::as_ref),
        &boot_facts,
        &shell_log,
    );
}

/// The facts the factory defaults are built from: the process environment's, and the Steam root the
/// shell discovers. The sidecar is handed that root as `GAMELIB_STEAM_ROOT_DEFAULT`, so it is what the
/// TypeScript wrote into `defaultSteamPath` and what it still reads.
fn boot_facts() -> SettingsFacts {
    SettingsFacts {
        steam_root_default: Some(gamelib_steamfiles::discover::discover_default().path),
        ..legendary_dispatch::settings_facts(&|key| std::env::var(key).ok())
    }
}

fn boot_settings_with(
    ctx: Option<&EngineCtx>,
    facts: &dyn Fn() -> SettingsFacts,
    log: &dyn Fn(&str),
) {
    let Some(ctx) = ctx else {
        log("settings boot: engine context not ready");
        return;
    };
    let facts = facts();
    report(log, "fresh profile", write_fresh_profile(ctx, &facts));
    // After the fresh profile, so a new install's mirror holds the defaults just written.
    report(log, "mirror resync", resync_settings_mirror(ctx, &facts));
}

/// One fixed line per step. Fixed words only: a setting's value can be a secret, and a path names the
/// operator.
fn report(log: &dyn Fn(&str), step: &str, outcome: Result<bool, WriteRefusal>) {
    let word = match outcome {
        Ok(true) => "written",
        Ok(false) => "unchanged",
        Err(_) => "failed",
    };
    log(&format!("settings boot: {step} {word}"));
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::SystemTime;

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::config::SettingsFacts;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use serde_json::{json, Value};

    use super::{boot_facts, boot_settings_with};

    /// A fake profile with a context over it; the settings documents live under its root.
    struct Fake {
        home: FakeHome,
    }

    impl Fake {
        fn new() -> Fake {
            Fake {
                home: FakeHome::new("shell-settings-boot-"),
            }
        }

        /// A context as one process builds it: its own store host.
        fn context(root: &Path) -> EngineCtx {
            EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                Platform::Mac,
                EnginePaths {
                    app_folder: root.join("app"),
                    user_data: root.join("app"),
                    tools_path: root.join("app").join("tools"),
                    user_home: root.to_path_buf(),
                    temp: root.join("tmp"),
                },
                Shutdown::new(),
            )
        }

        /// One boot over this profile; the lines it logged.
        fn boot(&self) -> Vec<String> {
            boot(Some(&Fake::context(self.home.root())))
        }

        fn config(&self) -> PathBuf {
            self.home.root().join("app").join("config.json")
        }

        fn mirror(&self) -> PathBuf {
            self.home
                .root()
                .join("app")
                .join("store")
                .join("config.json")
        }
    }

    fn boot(ctx: Option<&EngineCtx>) -> Vec<String> {
        let lines = Mutex::new(Vec::new());
        boot_settings_with(ctx, &SettingsFacts::default, &|line| {
            lines.lock().unwrap().push(line.to_string())
        });
        lines.into_inner().unwrap()
    }

    fn parsed(path: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// The bytes and modification time of every file under `dir`, by path.
    fn tree(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
        let mut out = BTreeMap::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(tree(&path));
            } else {
                let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
                out.insert(path.clone(), (std::fs::read(&path).unwrap(), modified));
            }
        }
        out
    }

    #[test]
    fn a_boot_on_a_fresh_profile_writes_both_documents_and_says_so() {
        let fake = Fake::new();
        let lines = fake.boot();
        let config = parsed(&fake.config());
        assert_eq!(config["version"], json!("v2"));
        assert_eq!(
            parsed(&fake.mirror())["settings"],
            config["defaultSettings"]
        );
        assert_eq!(
            lines,
            [
                "settings boot: fresh profile written",
                "settings boot: mirror resync written"
            ]
        );
    }

    #[test]
    fn an_unreadable_mirror_says_failed_keeps_its_bytes_and_returns() {
        let fake = Fake::new();
        std::fs::create_dir_all(fake.mirror().parent().unwrap()).unwrap();
        // A store a newer GameLib wrote opens read-only.
        let newer = r#"{"settings":{},"__internal__":{"gamelib":{"schemaVersion":99}}}"#;
        std::fs::write(fake.mirror(), newer).unwrap();
        let lines = fake.boot();
        assert!(lines.contains(&"settings boot: mirror resync failed".to_string()));
        assert_eq!(std::fs::read_to_string(fake.mirror()).unwrap(), newer);
    }

    #[test]
    fn a_boot_over_an_existing_config_leaves_it_and_says_unchanged() {
        let fake = Fake::new();
        std::fs::create_dir_all(fake.config().parent().unwrap()).unwrap();
        let held = r#"{"defaultSettings":{"language":"fr"},"version":"v2"}"#;
        std::fs::write(fake.config(), held).unwrap();
        let lines = fake.boot();
        assert_eq!(std::fs::read_to_string(fake.config()).unwrap(), held);
        assert!(lines.contains(&"settings boot: fresh profile unchanged".to_string()));
    }

    #[test]
    fn a_boot_that_cannot_write_says_failed_and_returns() {
        let fake = Fake::new();
        // A file where the app folder should be: nothing under it can be written.
        std::fs::write(fake.home.root().join("app"), "").unwrap();
        let lines = fake.boot();
        assert_eq!(
            lines,
            [
                "settings boot: fresh profile failed",
                "settings boot: mirror resync failed"
            ]
        );
    }

    #[test]
    fn idempotency_a_second_boot_writes_nothing() {
        let fake = Fake::new();
        fake.boot();
        let before = tree(fake.home.root());
        assert!(!before.is_empty());
        let lines = fake.boot();
        assert_eq!(tree(fake.home.root()), before);
        assert_eq!(
            lines,
            [
                "settings boot: fresh profile unchanged",
                "settings boot: mirror resync unchanged"
            ]
        );
    }

    #[test]
    fn a_boot_without_an_engine_context_skips_with_one_line() {
        assert_eq!(boot(None), ["settings boot: engine context not ready"]);
    }

    #[test]
    fn the_boot_facts_carry_the_steam_root_the_sidecar_is_handed() {
        let found = gamelib_steamfiles::discover::discover_default().path;
        assert_eq!(boot_facts().steam_root_default, Some(found));
    }

    #[test]
    fn run_setup_runs_the_step_after_the_engine_context_and_before_the_sidecar() {
        let main = include_str!("main.rs");
        let body = &main[main.find("\nfn run_setup(").unwrap()..];
        let at = |needle: &str| body.find(needle).unwrap_or_else(|| panic!("{needle}"));
        let step = at("settings_native::boot_settings();");
        assert!(at("engine_dispatch::install(") < step);
        assert!(step < at("legendary_dispatch::install("));
        assert!(step < at("NativeRouter::new("));
        assert!(step < at("spawn_sidecar_state(app"));
    }
}
