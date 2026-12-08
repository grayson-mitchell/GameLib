//! The Steam bridge install path in the shell (Phase 95, 95-01): the production ports under
//! `gamelib-steambridge` and the `steambridge_*` rustInvoke channels.
//!
//! [`install_steambridge`] builds the one [`BridgeCtx`] at boot over the production ports and installs it
//! (`gamelib_steambridge::install`). Boot does no I/O: the user home and the two built shim paths are plain
//! facts, and the `.bridge` store reads the 89 owner on first use. A channel before the boot answers
//! `steambridge:not-ready`, never a TS path.
//!
//! Each handler runs on the rustInvoke worker thread (a plain thread, never a tokio one). A handler decodes
//! the generated Args first, then the crate decodes again, strictly (`gamelib_steambridge::ops`).
//!
//! The crate never calls TS (D-03): there is no reverse channel from here into the sidecar for bridge work.
//!
//! T-28-04: no handler logs an argument, a path or a record. A handler logs its channel and its outcome word
//! only.

use super::*;
use gamelib_core::shutdown::global;
use gamelib_steambridge::ports::{BridgeCtx, BridgePaths};
use gamelib_steambridge::prod::{InProcessScans, OwnerBridgeStore};
use gamelib_steaminstall::prod::ServicesInstallCm;
use std::path::{Path, PathBuf};

/// The `arch` directory the built shims sit under: the TS `process.arch`.
fn bridge_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86_64") {
        "x64"
    } else {
        std::env::consts::ARCH
    }
}

/// A built bridge shim (`builtBridgeShimPath` / `builtBridgeShim64Path`:
/// `<public>/bin/<arch>/darwin/<file>`). No file is touched.
fn built_bridge_shim(app: &AppHandle, file: &str) -> PathBuf {
    let (app_root, asset_dir) = app_root_and_asset_dir(app);
    app_root
        .join(asset_dir)
        .join("bin")
        .join(bridge_arch())
        .join("darwin")
        .join(file)
}

/// The context over `home` and the two built shim paths. Pure: no file is touched and nothing is read.
fn bridge_ctx(home: &Path, built_shim86: PathBuf, built_shim64: PathBuf) -> BridgeCtx {
    BridgeCtx {
        store: Arc::new(OwnerBridgeStore),
        paths: BridgePaths {
            user_home: home.to_path_buf(),
            built_shim86,
            built_shim64,
        },
        // 95-07: the PE scans run in process (D-17), and the CM is the install crate's services port: both are
        // plain handles, nothing is opened or read until an op uses them, and no op opens a new logon.
        scans: Arc::new(InProcessScans),
        cm: Arc::new(ServicesInstallCm),
        // G-95-2: every op registers `steambridge` with the app-wide shutdown, so an exit drain waits for it.
        shutdown: global().clone(),
    }
}

/// Boot (95-01): builds the one bridge context over the production ports and installs it. Bounded: no file
/// is read or written, no process starts and nothing waits. Call once, beside `install_steamlaunch`. `false`
/// when it could not be built (the channels then answer `steambridge:not-ready`) or was already installed.
pub(crate) fn install_steambridge(app: &AppHandle) -> bool {
    let Some(home) = std::env::var("HOME")
        .ok()
        .or_else(|| std::env::var("USERPROFILE").ok())
        .filter(|h| !h.is_empty())
    else {
        shell_eprintln!("[shell] steambridge not installed: no home directory");
        return false;
    };
    let ctx = bridge_ctx(
        Path::new(&home),
        built_bridge_shim(app, "steam_api.dll"),
        built_bridge_shim(app, "steam_api64.dll"),
    );
    let installed = gamelib_steambridge::install(Arc::new(ctx));
    shell_eprintln!(
        "[shell] steambridge: {}",
        if installed {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    installed
}

/// Runs `channel`'s crate op over the installed context. Logs the channel and one outcome word. The crate op
/// holds the `steambridge` shutdown registrant for its duration (G-95-2); `run_op` adds none of its own.
fn run_op(channel: &str, args: &[Value]) -> Result<Value, String> {
    let ctx = gamelib_steambridge::current();
    let out = gamelib_steambridge::ops::dispatch(channel, ctx.as_deref(), args);
    shell_eprintln!(
        "[shell] {channel}: {}",
        if out.is_ok() { "answered" } else { "refused" }
    );
    out
}

/// `steambridge_place_shim`: places GameLib's `steam_api(64).dll` shim next to a bridge game's exe inside its
/// bridge bottle and answers the `PlaceShimResult` object (95-10). The generated decode runs first (the shape zod
/// sent); the crate decodes strictly again. The built shim paths are this shell's `BridgePaths` (set at boot), never
/// an argument (T-95-28).
pub(crate) fn rpc_steambridge_place_shim(args: &[Value]) -> Result<Value, String> {
    SteambridgePlaceShimArgs::from_args(args)?;
    run_op("steambridge_place_shim", args)
}

/// `steambridge_resolve_launch_exe`: a bridge title's Windows launch executable, from its stored
/// `.bridge.launchTarget` under the title's bridge bottle. Answers `{ exe: string | null }`.
pub(crate) fn rpc_steambridge_resolve_launch_exe(args: &[Value]) -> Result<Value, String> {
    SteambridgeResolveLaunchExeArgs::from_args(args)?;
    run_op("steambridge_resolve_launch_exe", args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_steambridge::ports::BridgeStore;
    use serde_json::json;
    use std::sync::Mutex;

    /// G-95-2: the boot context carries the app-wide shutdown, so an exit drain sees every bridge op.
    #[test]
    fn the_boot_context_uses_the_app_wide_shutdown() {
        let src = include_str!("steambridge_dispatch.rs");
        let from = src.find("fn bridge_ctx(").expect("bridge_ctx");
        let body = &src[from..];
        let body = &body[..body.find("\n}\n").expect("its closing brace")];
        assert!(body.contains("shutdown: global().clone()"), "{body}");
    }

    /// The bridge context is process-wide: tests that touch it take turns, and each starts with none.
    static SLOT: Mutex<()> = Mutex::new(());

    fn turn() -> std::sync::MutexGuard<'static, ()> {
        let turn = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        gamelib_steambridge::reset_for_test();
        turn
    }

    /// A store answering one scripted record for every app.
    struct Scripted(Value);

    impl BridgeStore for Scripted {
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            Some(self.0.clone())
        }
        fn replace_bridge_record(&self, _a: &str, _r: Option<Value>) -> Result<bool, String> {
            Err("read-only".to_string())
        }
    }

    /// A CM that answers every read as down and holds no session: a test of this file must never reach the
    /// real Steam services (the anonymous PICS arm of `resolve_launch_exe` would otherwise answer from the
    /// network).
    struct DownCm;

    impl gamelib_steaminstall::ports::InstallCm for DownCm {
        fn acquire(&self, _: &str, _: Option<&str>) -> gamelib_steaminstall::ports::Acquired {
            gamelib_steaminstall::ports::Acquired::Refused {
                refusal: "not-signed-in".to_string(),
            }
        }
        fn acquire_open(&self, _: &str) -> Option<u32> {
            None
        }
        fn release(&self, _: u32) {}
        fn licenses(&self, _: u32) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn product_info(
            &self,
            _: u32,
            _: Vec<u32>,
            _: Vec<u32>,
            _: bool,
            _: Option<std::time::Duration>,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn depot_key(&self, _: u32, _: u32, _: u32) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn manifest_request_code(
            &self,
            _: u32,
            _: u32,
            _: u32,
            _: String,
            _: String,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn content_servers(&self, _: u32, _: Option<u32>) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn anon_product_info(
            &self,
            _: Vec<u32>,
            _: Vec<u32>,
            _: bool,
            _: Option<std::time::Duration>,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn ensure_client_ready(&self, _: &str) -> Value {
            json!({ "status": "needs-install", "ready": false })
        }
        fn persisted_steam_id64(&self) -> Option<String> {
            None
        }
    }

    fn scripted_ctx(home: &Path, record: Value) -> BridgeCtx {
        BridgeCtx {
            store: Arc::new(Scripted(record)),
            paths: BridgePaths {
                user_home: home.to_path_buf(),
                built_shim86: home.join("steam_api.dll"),
                built_shim64: home.join("steam_api64.dll"),
            },
            scans: Arc::new(InProcessScans),
            cm: Arc::new(DownCm),
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        }
    }

    /// A home that does not exist: the stored-target arm only probes it, so no test touches the disk.
    fn fictional_home() -> PathBuf {
        PathBuf::from("/gamelib-steambridge-test-home")
    }

    fn call() -> Vec<Value> {
        vec![json!({ "appId": "70", "offline": true })]
    }

    #[test]
    fn steambridge_dispatch_ops_equal_the_generated_and_the_ts_channels() {
        let mut generated: Vec<&str> = RustInvokeChannel::ALL
            .iter()
            .map(|c| c.as_str())
            .filter(|name| name.starts_with("steambridge_"))
            .collect();
        generated.sort_unstable();
        assert_eq!(generated, gamelib_steambridge::ops::OPS);
        // The TS constants, read from the source.
        let ts = include_str!("../../src/common/types/sidecarTransport.ts");
        let mut declared: Vec<&str> = ts
            .split('\'')
            .filter(|word| {
                word.starts_with("steambridge_")
                    && word.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            })
            .collect();
        declared.sort_unstable();
        declared.dedup();
        assert_eq!(declared, gamelib_steambridge::ops::OPS);
    }

    #[test]
    fn steambridge_dispatch_answers_not_ready_before_the_boot() {
        let _turn = turn();
        assert_eq!(
            rpc_steambridge_resolve_launch_exe(&call()),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
    }

    #[test]
    fn steambridge_dispatch_decodes_twice_before_it_answers() {
        let _turn = turn();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let bad = "steambridge_resolve_launch_exe:bad-args".to_string();
        // The generated decode refuses a missing member and a wrong type...
        assert_eq!(rpc_steambridge_resolve_launch_exe(&[]), Err(bad.clone()));
        assert_eq!(
            rpc_steambridge_resolve_launch_exe(&[json!({ "appId": "70" })]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_resolve_launch_exe(&[json!({ "appId": 70, "offline": true })]),
            Err(bad.clone())
        );
        // ...and the crate's own strict decode refuses an unknown member the generated one tolerates.
        assert_eq!(
            rpc_steambridge_resolve_launch_exe(&[json!({
                "appId": "70", "offline": true, "extra": 1
            })]),
            Err(bad)
        );
    }

    #[test]
    fn steambridge_dispatch_answers_the_stored_launch_target() {
        let _turn = turn();
        let home = fictional_home();
        let record = json!({
            "launchTarget": { "executable": "Binaries\\Win32\\Game.exe", "installdir": "Game" }
        });
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), record)));
        let out = rpc_steambridge_resolve_launch_exe(&call()).expect("answered");
        let exe = PathBuf::from(out["exe"].as_str().expect("a string exe"));
        assert!(exe.starts_with(home.as_path().join("Library")));
        assert!(exe.ends_with(
            Path::new("steamapps")
                .join("common")
                .join("Game")
                .join("Binaries")
                .join("Win32")
                .join("Game.exe")
        ));
    }

    #[test]
    fn steambridge_dispatch_answers_a_null_exe_without_a_stored_target() {
        let _turn = turn();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            home.as_path(),
            json!({ "steamApi": "x86" }),
        )));
        assert_eq!(
            rpc_steambridge_resolve_launch_exe(&call()),
            Ok(json!({ "exe": null }))
        );
    }

    /// A scan port answering a plain x86 importer: the exe imports `SteamAPI_Init`, contained, not wrapped.
    struct X86Importer;

    impl gamelib_steambridge::ports::PeScans for X86Importer {
        fn steam_api_imports(&self, _: &Path, _: &str) -> Result<Value, String> {
            Ok(json!({
                "status": "ok", "arch": "x86", "dll": "steam_api.dll", "symbols": ["SteamAPI_Init"]
            }))
        }
        fn pe_imported_dlls(&self, _: &Path) -> Result<Value, String> {
            Err("unscripted".to_string())
        }
        fn contained_real(&self, path: &Path, _: &Path) -> Result<Value, String> {
            Ok(json!({ "real": path, "reason": null }))
        }
        fn steam_drm(&self, _: &Path) -> Result<Value, String> {
            Ok(
                json!({ "parsed": true, "cegMarkers": [], "hasBindSection": false, "readError": null }),
            )
        }
        fn steamstub_section(&self, _: &Path) -> Result<Value, String> {
            Ok(json!({ "drmWrapper": "none", "readError": null }))
        }
    }

    fn place_call(exe: &Path) -> Vec<Value> {
        vec![json!({ "appId": "1000000", "gameExePath": exe })]
    }

    #[test]
    fn steambridge_place_shim_answers_not_ready_before_the_boot() {
        let _turn = turn();
        assert_eq!(
            rpc_steambridge_place_shim(&place_call(Path::new("/b/g.exe"))),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
    }

    #[test]
    fn steambridge_place_shim_decodes_twice_before_it_answers() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        let bad = "steambridge_place_shim:bad-args".to_string();
        // The generated decode refuses a missing member and a wrong type...
        assert_eq!(rpc_steambridge_place_shim(&[]), Err(bad.clone()));
        assert_eq!(
            rpc_steambridge_place_shim(&[json!({ "appId": "1" })]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_place_shim(&[json!({ "appId": 1, "gameExePath": "/b/g.exe" })]),
            Err(bad.clone())
        );
        // ...and the crate's strict decode refuses what the generated one tolerates: an unknown member (the
        // built shim paths are never an argument) and a persisted map of the wrong shape.
        assert_eq!(
            rpc_steambridge_place_shim(&[json!({
                "appId": "1", "gameExePath": "/b/g.exe", "shimSourcePath": "/tmp/evil.dll"
            })]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_place_shim(&[json!({
                "appId": "1", "gameExePath": "/b/g.exe", "persistedInterfaceVersions": { "a": 1 }
            })]),
            Err(bad)
        );
    }

    #[test]
    fn steambridge_place_shim_refuses_an_exe_outside_the_bottle_as_a_typed_result() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        let out = rpc_steambridge_place_shim(&place_call(Path::new("/elsewhere/g.exe")))
            .expect("answered");
        assert_eq!(out["status"], "error");
        assert!(out["error"]
            .as_str()
            .unwrap_or_default()
            .contains("outside the bridge bottle"));
    }

    #[test]
    fn steambridge_place_shim_places_the_built_shim_from_the_shells_paths() {
        let _turn = turn();
        let home = gamelib_testutil::FakeHome::new("steambridge-place-");
        let game = home
            .root()
            .join("Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-1000000")
            .join("drive_c/Program Files (x86)/Steam/steamapps/common/G");
        std::fs::create_dir_all(&game).expect("create the game folder");
        let exe = game.join("Game.exe");
        std::fs::write(&exe, b"MZ").expect("write the exe");
        std::fs::write(game.join("steam_api.dll"), b"game original SteamUser023")
            .expect("write the original");
        let built = home.root().join("built");
        std::fs::create_dir_all(&built).expect("create the built folder");
        std::fs::write(
            built.join("steam_api.dll"),
            b"MZ GameLibSteamBridgeShim/2 x86",
        )
        .expect("write the built shim");
        let ctx = BridgeCtx {
            store: Arc::new(Scripted(json!({}))),
            paths: BridgePaths {
                user_home: home.root().to_path_buf(),
                built_shim86: built.join("steam_api.dll"),
                built_shim64: built.join("steam_api64.dll"),
            },
            scans: Arc::new(X86Importer),
            cm: Arc::new(DownCm),
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        };
        gamelib_steambridge::install_for_test(Arc::new(ctx));
        let out = rpc_steambridge_place_shim(&place_call(&exe)).expect("answered");
        assert_eq!(out["status"], "placed", "{out}");
        assert_eq!(out["verdict"]["status"], "clean");
        assert_eq!(out["verdict"]["arch"], "x86");
        assert_eq!(out["exeArch"], Value::Null);
        // The shim is the shell's built shim, the original is kept beside it.
        assert_eq!(
            std::fs::read(game.join("steam_api.dll")).expect("read the placed shim"),
            b"MZ GameLibSteamBridgeShim/2 x86"
        );
        assert_eq!(
            std::fs::read(game.join("steam_api.dll.gamelib-orig")).expect("read the backup"),
            b"game original SteamUser023"
        );
    }

    #[test]
    fn the_production_context_names_the_home_and_the_built_shims() {
        let ctx = bridge_ctx(
            Path::new("/home/u"),
            PathBuf::from("/app/bin/arm64/darwin/steam_api.dll"),
            PathBuf::from("/app/bin/arm64/darwin/steam_api64.dll"),
        );
        assert_eq!(ctx.paths.user_home, PathBuf::from("/home/u"));
        assert!(ctx.paths.built_shim86.ends_with("steam_api.dll"));
        assert!(ctx.paths.built_shim64.ends_with("steam_api64.dll"));
    }

    #[test]
    fn the_production_context_scans_in_process_and_opens_nothing_at_build() {
        // Building the context reads nothing: the home here does not exist, and the scans answer from
        // `gamelib-scan` in this process (a missing exe is a read error inside the answer, not a hop).
        let ctx = bridge_ctx(
            Path::new("/gamelib-steambridge-test-home"),
            PathBuf::from("/app/bin/arm64/darwin/steam_api.dll"),
            PathBuf::from("/app/bin/arm64/darwin/steam_api64.dll"),
        );
        let answer = ctx
            .scans
            .steamstub_section(Path::new("/gamelib-steambridge-test-home/none.exe"))
            .expect("the scan answers in process");
        assert!(answer.get("drmWrapper").is_some(), "{answer}");
    }
}
