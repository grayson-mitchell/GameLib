//! The engine and Wine facts the Wine tool channels act on (98.1-12, ROADMAP 98.1 SC2): what the TypeScript
//! resolvers assembled before they called Rust, assembled here.
//!
//! Every read and every op goes through [`WineFactReads`], so the golden replay (98.1-02) scripts the ops the
//! TypeScript oracle scripted and runs the real reads over a temp profile. [`ProdWineFactReads`] reads the
//! installed engine context and calls the `rpc_*` bodies in process. Those bodies drive their crate with
//! `dispatch_sync`, so everything here is synchronous and runs on a plain thread.

use super::*;

use gamelib_engine::config::SettingsFacts;
use gamelib_engine::ctx::EngineCtx;
use serde_json::{Map, Value};

/// The Rust wine ops the channels end in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WineOp {
    DxvkInstallRemove,
}

impl WineOp {
    /// The op's wire name, which the goldens record.
    pub(crate) fn name(self) -> &'static str {
        match self {
            WineOp::DxvkInstallRemove => "wine_dxvk_install_remove",
        }
    }
}

/// What the Wine tool channels reach outside their own arguments.
pub(crate) trait WineFactReads {
    /// The game's settings over the global defaults it inherits (`gameConfigs.get(app).getSettings()`).
    fn game_settings(&self, app_name: &str) -> Result<Map<String, Value>, String>;
    /// One wine op.
    fn wine_op(&self, op: WineOp, args: &[Value]) -> Result<Value, String>;
}

/// The real reaches: the engine context's settings and the shell's wine op bodies.
pub(crate) struct ProdWineFactReads {
    engine: Arc<EngineCtx>,
    facts: SettingsFacts,
}

impl ProdWineFactReads {
    /// Over the installed engine context; `<channel>:not-ready` before it.
    pub(crate) fn new(channel: &str) -> Result<ProdWineFactReads, String> {
        let engine = engine_dispatch::engine_ctx()
            .cloned()
            .ok_or_else(|| format!("{channel}:not-ready"))?;
        Ok(ProdWineFactReads {
            engine,
            facts: settings_native::boot_facts(),
        })
    }
}

impl WineFactReads for ProdWineFactReads {
    fn game_settings(&self, app_name: &str) -> Result<Map<String, Value>, String> {
        Ok(gamelib_engine::config::game_settings(
            &self.engine,
            &self.facts,
            app_name,
        ))
    }

    fn wine_op(&self, op: WineOp, args: &[Value]) -> Result<Value, String> {
        match op {
            WineOp::DxvkInstallRemove => wine_dispatch::rpc_wine_dxvk_install_remove(args),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EnginePaths, Platform, WineInstallationView};
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    // ── The golden loader ────────────────────────────────────────────────────────────────────────────

    fn family_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/wine_facts")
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
                (format!("{channel}/{id}"), read_json(&path))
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

    /// One golden's profile on disk and its scripted ops, over the production reads.
    struct World {
        home: FakeHome,
        scenario: Value,
        prod: ProdWineFactReads,
        calls: Mutex<Vec<Value>>,
    }

    impl World {
        fn new(golden: &Value) -> World {
            let manifest = manifest();
            let home = FakeHome::new("gamelib-wine-facts-");
            let root = home.root().to_string_lossy().into_owned();
            let with_root = |text: &str| text.replace("{root}", &root);
            let scenario = map_strings(&golden["scenario"], &with_root);

            let app_folder = home.root().join("appData").join("GameLib");
            let games = app_folder.join("GamesConfig");
            std::fs::create_dir_all(&games).unwrap();
            let mut global = manifest["baseGlobal"].as_object().unwrap().clone();
            if let Some(over) = scenario["global"].as_object() {
                global.extend(over.clone());
            }
            write(
                &app_folder.join("config.json"),
                &json!({ "defaultSettings": global, "version": "v0" }).to_string(),
            );
            if let Some(entries) = scenario["games"].as_object() {
                for (app, entry) in entries {
                    write(
                        &games.join(format!("{app}.json")),
                        &json!({ app: entry, "version": "v0", "explicit": true }).to_string(),
                    );
                }
            }
            for entry in scenario["tree"].as_array().into_iter().flatten() {
                let path = PathBuf::from(entry["path"].as_str().unwrap());
                if entry["type"] == "dir" {
                    std::fs::create_dir_all(path).unwrap();
                } else {
                    write(&path, entry["text"].as_str().unwrap_or("x"));
                }
            }

            let platform = match golden["host"].as_str().unwrap() {
                "darwin" => Platform::Mac,
                "linux" => Platform::Linux,
                "win32" => Platform::Windows,
                other => panic!("unknown host {other}"),
            };
            let default_wine: WineInstallationView =
                serde_json::from_value(manifest["defaultWine"].clone()).unwrap();
            let engine = EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                platform,
                EnginePaths {
                    app_folder: app_folder.clone(),
                    user_data: app_folder.clone(),
                    tools_path: app_folder.join("tools"),
                    user_home: home.root().join("home"),
                    temp: home.root().join("temp"),
                },
                Shutdown::new(),
            )
            .with_default_wine(Arc::new(move || Some(default_wine.clone())));
            let prod = ProdWineFactReads {
                engine: Arc::new(engine),
                facts: SettingsFacts {
                    is_flatpak: false,
                    steam_root_default: Some(with_root("{root}/steam-root")),
                    program_files_x86: None,
                },
            };
            World {
                home,
                scenario,
                prod,
                calls: Mutex::new(Vec::new()),
            }
        }

        /// The golden's scripted answer for `op`, recorded as an effect.
        fn scripted(&self, op: &str, args: &[Value]) -> Result<Value, String> {
            self.calls
                .lock()
                .unwrap()
                .push(json!({ "rust": op, "args": args }));
            let script = &self.scenario["rust"][op];
            if let Some(error) = script["error"].as_str() {
                return Err(error.to_string());
            }
            script
                .as_object()
                .and_then(|script| script.get("answer"))
                .cloned()
                .ok_or_else(|| format!("unscripted rustInvoke: {op}"))
        }

        /// The op calls and the reply, with the temp root back to `{root}` as the recorder wrote it.
        fn outcome(&self, reply: Result<Value, String>) -> (Value, Value) {
            let root = self.home.root().to_string_lossy().into_owned();
            let tokenise = |text: &str| {
                let out = text.replace(&root, "{root}");
                if out == text {
                    out
                } else {
                    out.replace('\\', "/")
                }
            };
            let calls = Value::Array(self.calls.lock().unwrap().clone());
            let reply = match reply {
                Ok(value) => json!({ "value": value }),
                Err(message) => json!({ "threw": message }),
            };
            (
                map_strings(&calls, &tokenise),
                map_strings(&reply, &tokenise),
            )
        }
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    impl WineFactReads for World {
        fn game_settings(&self, app_name: &str) -> Result<Map<String, Value>, String> {
            self.prod.game_settings(app_name)
        }

        fn wine_op(&self, op: WineOp, args: &[Value]) -> Result<Value, String> {
            self.scripted(op.name(), args)
        }
    }

    fn assert_replays(id: &str, golden: &Value, world: &World, reply: Result<Value, String>) {
        let (calls, reply) = world.outcome(reply);
        assert_eq!(calls, golden["effects"], "{id}: the Rust op calls");
        assert_eq!(reply, golden["reply"], "{id}: the reply");
    }

    // ── The replays ──────────────────────────────────────────────────────────────────────────────────

    fn replay_toggle(channel: &str, tool: &'static str) {
        for (id, golden) in &goldens(channel) {
            let world = World::new(golden);
            let args = golden["args"].as_array().unwrap();
            let (app_name, action) = wine_dispatch::parse_toggle(args).expect(id);
            let reply = wine_dispatch::toggle_reply(&world, tool, &app_name, action);
            assert_replays(id, golden, &world, reply);
        }
    }

    #[test]
    fn every_toggle_dxvk_golden_replays() {
        replay_toggle("toggleDXVK", "dxvk");
    }

    #[test]
    fn a_toggle_refuses_a_missing_app_name_an_unknown_action_and_an_extra_member() {
        let refused = |arg: Value| wine_dispatch::parse_toggle(&[arg]).unwrap_err();
        assert_eq!(
            refused(json!({ "action": "backup" })),
            ("0.appName", "invalid_type")
        );
        assert_eq!(
            refused(json!({ "appName": "", "action": "backup" })),
            ("0.appName", "too_small")
        );
        assert_eq!(
            refused(json!({ "appName": "a", "action": "install" })),
            ("0.action", "invalid_value")
        );
        assert_eq!(
            refused(json!({ "appName": "a", "action": "backup", "tool": "vkd3d" })),
            ("0", "unrecognized_keys")
        );
        assert!(wine_dispatch::parse_toggle(&[]).is_err());
        assert!(wine_dispatch::parse_toggle(&[json!("a")]).is_err());
    }
}
