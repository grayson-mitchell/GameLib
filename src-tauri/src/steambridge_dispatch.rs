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

/// Runs `channel`'s crate op over the installed context. Logs the channel and one outcome word.
fn run_op(channel: &str, args: &[Value]) -> Result<Value, String> {
    let ctx = gamelib_steambridge::current();
    let out = gamelib_steambridge::ops::dispatch(channel, ctx.as_deref(), args);
    shell_eprintln!(
        "[shell] {channel}: {}",
        if out.is_ok() { "answered" } else { "refused" }
    );
    out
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

    fn scripted_ctx(home: &Path, record: Value) -> BridgeCtx {
        BridgeCtx {
            store: Arc::new(Scripted(record)),
            paths: BridgePaths {
                user_home: home.to_path_buf(),
                built_shim86: home.join("steam_api.dll"),
                built_shim64: home.join("steam_api64.dll"),
            },
            scans: Arc::new(InProcessScans),
            cm: Arc::new(ServicesInstallCm),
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
