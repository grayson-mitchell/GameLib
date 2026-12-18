//! The renderer's shortcut channels answered by the shell (98.1-15, ROADMAP 98.1 SC3): what the TypeScript
//! resolvers assembled before they called Rust (the game, the shortcut settings and the two GOG lookups),
//! assembled here, then the `shortcuts_*` op body called in process.
//!
//! Every read and every op goes through [`ShortcutReads`], so the golden replay (98.1-03) scripts the ops the
//! TypeScript oracle scripted and runs the real settings merge and file checks over a temp profile.
//! [`ProdShortcutReads`] reads the runners' Rust libraries and the installed engine context. The op bodies and
//! the GOG lookups drive their crates' own runtimes, so each runs on a plain thread holding a `Shutdown`
//! registrant for as long as it is in flight.
//!
//! The input is built from the stored library entry; the renderer supplies the app name and the runner and
//! nothing else (T-98.1-35). Nothing here formats an app name, a title or a path into a log line or an error
//! (T-98.1-37).

use super::*;

use std::future::Future;
use std::path::Path;
use std::pin::Pin;

use gamelib_app::game::HostOs;
use gamelib_shortcuts::game::{ShortcutGame, ShortcutSettings};
use serde_json::{Map, Value};

/// What a read or an op resolves, over a `'static` future.
pub(crate) type ReadFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// The logged line of a GOG executable lookup that failed.
const EXECUTABLE_LOOKUP_FAILED: &str = "shortcuts: the GOG executable lookup failed";

/// The logged line of a GOG product icon lookup that failed.
const ICON_LOOKUP_FAILED: &str = "shortcuts: the GOG product icon lookup failed";

/// Which op the inputs are for: what it needs decides whether a GOG icon or store executable is looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum ShortcutOp {
    Add,
    Remove,
    SteamAdd,
    SteamCheck,
}

/// The `shortcuts_*` op a channel ends in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrateOp {
    Add,
}

impl CrateOp {
    /// The op's wire name, which the goldens record.
    #[cfg(test)]
    pub(crate) fn name(self) -> &'static str {
        match self {
            CrateOp::Add => "shortcuts_add",
        }
    }
}

/// What the shortcut channels reach outside their own arguments.
pub(crate) trait ShortcutReads: Send + Sync {
    /// The host the inputs are gathered for.
    fn host_os(&self) -> HostOs;
    /// The runner's library entry for the title, `None` for one it lacks.
    fn library_entry(
        &self,
        runner: &'static str,
        app_name: &str,
    ) -> ReadFuture<Result<Option<Value>, String>>;
    /// The global settings over the factory defaults.
    fn global_settings(&self) -> ReadFuture<Result<Map<String, Value>, String>>;
    /// Whether a file of the install exists.
    fn file_exists(&self, path: &Path) -> bool;
    /// GOG only: the `gog_executable` op, the primary play task's path.
    fn gog_executable(&self, app_name: &str) -> ReadFuture<Result<Value, String>>;
    /// GOG only: the `gog_product_api` op's `{ status, data }`, or `null` for a title GOG has nothing for.
    fn gog_product_api(&self, app_name: &str) -> ReadFuture<Result<Value, String>>;
    /// One shortcut op over its one object argument.
    fn call(&self, op: CrateOp, request: Value) -> ReadFuture<Result<Value, String>>;
    /// Writes one fixed line to the log.
    fn log(&self, line: &'static str);
}

/// The inputs of one op for one title.
pub(crate) async fn shortcut_inputs(
    _reads: &dyn ShortcutReads,
    _runner: &'static str,
    _app_name: &str,
    _op: ShortcutOp,
) -> Result<(ShortcutGame, ShortcutSettings), String> {
    Err("shortcuts: not implemented".to_string())
}

/// `addShortcut` over its reads.
async fn add_shortcut_with(_reads: &dyn ShortcutReads, _args: &[Value]) -> Result<Value, String> {
    Err("shortcuts: not implemented".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::config::{global_settings_merged, SettingsFacts};
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::Mutex;

    // ── The golden loader ────────────────────────────────────────────────────────────────────────────

    fn family_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/shortcuts")
    }

    fn read_json(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn manifest() -> Value {
        read_json(&family_dir().join("MANIFEST.json"))
    }

    /// Every golden of `channel` as `(id, json)`, exactly as many as the manifest records.
    fn goldens(channel: &str) -> Vec<(String, Value)> {
        let mut cases: Vec<(String, Value)> = std::fs::read_dir(family_dir().join(channel))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .map(|path| {
                let id = path.file_stem().unwrap().to_string_lossy().into_owned();
                (id, read_json(&path))
            })
            .collect();
        cases.sort_by(|a, b| a.0.cmp(&b.0));
        let recorded = manifest()["channels"][channel].as_u64().unwrap();
        assert!(recorded > 0, "{channel}: no golden recorded");
        assert_eq!(cases.len() as u64, recorded, "{channel}: golden count");
        cases
    }

    /// `value` with every string (and key) rewritten.
    fn map_strings(value: &Value, map: &dyn Fn(&str) -> String) -> Value {
        match value {
            Value::String(text) => Value::String(map(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| map_strings(v, map)).collect())
            }
            Value::Object(object) => Value::Object(
                object
                    .iter()
                    .map(|(k, v)| (map(k), map_strings(v, map)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    // ── The scripted world ───────────────────────────────────────────────────────────────────────────

    /// One golden's profile on disk and its scripted ops, over the real settings merge and file checks.
    struct World {
        home: FakeHome,
        scenario: Value,
        engine: EngineCtx,
        facts: SettingsFacts,
        host: HostOs,
        calls: Mutex<Vec<Value>>,
        logs: Mutex<Vec<&'static str>>,
    }

    impl World {
        fn new(golden: &Value) -> World {
            let manifest = manifest();
            let home = FakeHome::new("gamelib-shortcuts-native-");
            let root = home.root().to_string_lossy().into_owned();
            let with_root = |text: &str| text.replace("{root}", &root);
            let scenario = map_strings(&golden["scenario"], &with_root);

            let app_folder = home.root().join("appData").join("GameLib");
            std::fs::create_dir_all(&app_folder).unwrap();
            let mut global = map_strings(&manifest["baseGlobal"], &with_root)
                .as_object()
                .unwrap()
                .clone();
            for (key, value) in scenario["global"].as_object().into_iter().flatten() {
                // A `null` removes the base key.
                if value.is_null() {
                    global.remove(key);
                } else {
                    global.insert(key.clone(), value.clone());
                }
            }
            std::fs::write(
                app_folder.join("config.json"),
                json!({ "defaultSettings": global, "version": "v0" }).to_string(),
            )
            .unwrap();
            for entry in scenario["tree"].as_array().into_iter().flatten() {
                let path = PathBuf::from(entry["path"].as_str().unwrap());
                if entry["type"] == "dir" {
                    std::fs::create_dir_all(path).unwrap();
                } else {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(path, "x").unwrap();
                }
            }

            let host = HostOs::from_word(golden["host"].as_str().unwrap()).unwrap();
            let platform = match host {
                HostOs::Mac => Platform::Mac,
                HostOs::Linux => Platform::Linux,
                HostOs::Windows => Platform::Windows,
            };
            let engine = EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(gamelib_core::clock::SystemClock),
                platform,
                EnginePaths {
                    app_folder: app_folder.clone(),
                    user_data: app_folder.clone(),
                    tools_path: app_folder.join("tools"),
                    user_home: home.root().join("home"),
                    temp: home.root().join("temp"),
                },
                Shutdown::new(),
            );
            let facts = SettingsFacts {
                is_flatpak: false,
                steam_root_default: Some(with_root("{root}/steam-root")),
                program_files_x86: None,
            };
            World {
                home,
                scenario,
                engine,
                facts,
                host,
                calls: Mutex::new(Vec::new()),
                logs: Mutex::new(Vec::new()),
            }
        }

        /// The golden's scripted answer for `op`, recorded as an effect.
        fn scripted(&self, op: &str, args: Value) -> ReadFuture<Result<Value, String>> {
            self.calls
                .lock()
                .unwrap()
                .push(json!({ "rust": op, "args": args }));
            let script = &self.scenario["rust"][op];
            let answer = match script["error"].as_str() {
                Some(error) => Err(error.to_string()),
                None => Ok(script
                    .as_object()
                    .and_then(|script| script.get("answer"))
                    .unwrap_or_else(|| panic!("unscripted op {op}"))
                    .clone()),
            };
            Box::pin(async move { answer })
        }

        /// The recorded calls with the temp root back as `{root}`, forward slashes.
        fn effects(&self) -> Vec<Value> {
            let root = self.home.root().to_string_lossy().into_owned();
            let token = |text: &str| {
                let out = text.replace(&root, "{root}");
                if out == text {
                    out
                } else {
                    out.replace('\\', "/")
                }
            };
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|call| map_strings(call, &token))
                .collect()
        }
    }

    impl ShortcutReads for World {
        fn host_os(&self) -> HostOs {
            self.host
        }

        fn library_entry(
            &self,
            runner: &'static str,
            app_name: &str,
        ) -> ReadFuture<Result<Option<Value>, String>> {
            let library = if runner == "steam" {
                &self.scenario["steam"]["library"]
            } else {
                &self.scenario[runner]
            };
            let entry = library
                .as_array()
                .into_iter()
                .flatten()
                .find(|entry| entry["app_name"] == app_name)
                .cloned();
            Box::pin(async move { Ok(entry) })
        }

        fn global_settings(&self) -> ReadFuture<Result<Map<String, Value>, String>> {
            let merged = global_settings_merged(&self.engine, &self.facts);
            Box::pin(async move { Ok(merged) })
        }

        fn file_exists(&self, path: &Path) -> bool {
            path.exists()
        }

        fn gog_executable(&self, app_name: &str) -> ReadFuture<Result<Value, String>> {
            self.scripted("gog_executable", json!([app_name]))
        }

        fn gog_product_api(&self, app_name: &str) -> ReadFuture<Result<Value, String>> {
            self.scripted("gog_product_api", json!([app_name, []]))
        }

        fn call(&self, op: CrateOp, request: Value) -> ReadFuture<Result<Value, String>> {
            self.scripted(op.name(), json!([request]))
        }

        fn log(&self, line: &'static str) {
            self.logs.lock().unwrap().push(line);
        }
    }

    // ── The replay ───────────────────────────────────────────────────────────────────────────────────

    /// The one deliberate difference from the recordings (98.1-03, `deferred-items.md`). For a title no library holds, the
    /// TypeScript described the game from its `getGameInfo` sentinel (`appName: ''`, or no `appName` and no `runner` at all),
    /// which the op refused as bad args. Rust builds it from the renderer's app name and runner: the two are filled in,
    /// `canAddSteamShortcut` follows the runner, the sentinel's empty art is absent, and the GOG lookups name the title.
    fn built_from_the_renderer(effects: &mut [Value], app_name: &str, runner: &str) {
        for effect in effects {
            let lookup = effect["rust"] == "gog_executable" || effect["rust"] == "gog_product_api";
            let exists = effect["rust"] == "shortcuts_exist";
            if lookup {
                assert_eq!(effect["args"][0], "", "the sentinel names no title");
                effect["args"][0] = json!(app_name);
            } else if !exists {
                let game = effect["args"][0]["game"].as_object_mut().unwrap();
                assert!(
                    game.get("appName")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .is_empty(),
                    "the sentinel names no title"
                );
                game.insert("appName".to_string(), json!(app_name));
                game.insert("runner".to_string(), json!(runner));
                game.insert("canAddSteamShortcut".to_string(), json!(runner != "steam"));
                for art in ["artSquare", "artCover"] {
                    if game.get(art) == Some(&json!("")) {
                        game.remove(art);
                    }
                }
            }
        }
    }

    /// The fixed lines the golden's GOG warnings map to.
    fn expected_lines(golden: &Value) -> Vec<&'static str> {
        golden["logs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|line| match line["category"].as_str().unwrap() {
                "gog-executable-lookup-failed" => Some(EXECUTABLE_LOOKUP_FAILED),
                "gog-product-icon-lookup-failed" => Some(ICON_LOOKUP_FAILED),
                _ => None,
            })
            .collect()
    }

    fn reply_of(golden: &Value) -> Result<Value, String> {
        let reply = golden["reply"].as_object().unwrap();
        if let Some(message) = reply.get("threw") {
            return Err(message.as_str().unwrap().to_string());
        }
        Ok(reply.get("value").cloned().unwrap_or(Value::Null))
    }

    /// Replays every golden of `channel` through `serve`, holding each to its reply, its Rust calls and its log lines.
    fn replay<F>(channel: &str, serve: F)
    where
        F: for<'a> Fn(
            &'a World,
            &'a [Value],
        ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + 'a>>,
    {
        for (id, golden) in goldens(channel) {
            let world = World::new(&golden);
            let args = golden["args"].as_array().unwrap().clone();
            let reply = tauri::async_runtime::block_on(serve(&world, &args));

            let mut expected = golden["effects"].as_array().unwrap().clone();
            if id.ends_with("-absent") {
                built_from_the_renderer(
                    &mut expected,
                    args[0].as_str().unwrap(),
                    args[1].as_str().unwrap(),
                );
            }
            assert_eq!(world.effects(), expected, "{channel}/{id}");
            assert_eq!(reply, reply_of(&golden), "{channel}/{id}");
            assert_eq!(
                *world.logs.lock().unwrap(),
                expected_lines(&golden),
                "{channel}/{id}"
            );
        }
    }

    #[test]
    fn every_add_shortcut_golden_replays() {
        replay("addShortcut", |world, args| {
            Box::pin(add_shortcut_with(world, args))
        });
    }

    /// The two lines name no title: a lookup failure is logged without the app name (T-98.1-37).
    #[test]
    fn a_failed_gog_lookup_is_logged_as_a_fixed_line_and_the_add_goes_without_the_field() {
        let (_, golden) = goldens("addShortcut")
            .into_iter()
            .find(|(id, _)| id == "gog-win32-both-lookups-fail")
            .unwrap();
        let world = World::new(&golden);
        let args = golden["args"].as_array().unwrap().clone();
        let reply = tauri::async_runtime::block_on(add_shortcut_with(&world, &args));
        assert_eq!(reply, Ok(json!(true)));
        let effects = world.effects();
        let game = &effects.last().unwrap()["args"][0]["game"];
        assert!(game.get("gogExecutable").is_none() && game.get("gogProductIcon").is_none());
        let lines = world.logs.lock().unwrap();
        assert_eq!(*lines, [EXECUTABLE_LOOKUP_FAILED, ICON_LOOKUP_FAILED]);
        assert!(lines.iter().all(|line| !line.contains("1207658930")));
    }
}
