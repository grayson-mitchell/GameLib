//! The files family's renderer channels, answered by the Rust native router (Phase 98, 98-08): open or reveal a folder, reveal a game's
//! config file, reveal an item, check disk space and test a path's existence.
//!
//! The decisions are `gamelib_app::files` (pure, pinned to goldens recorded from the TypeScript); these handlers are the courier the
//! Node sidecar's `shellFilesFlowRegistration.ts` used to be: validate the renderer's positional args, call the pure function, and act
//! on the answer through the host.
//!
//! D-07: the Rust positional args type is the schema authority for a native channel. Its shape is described, and its accept/reject
//! vectors are pinned, in `src/common/types/ipc/nativeChannels.json`.
//!
//! T-98-21/T-98-22: a renderer-supplied path or name is never echoed. A refusal is a fixed line naming the channel and the category.

use crate::native_router::{invalid_args, AppOp, NativeCtx, NativeFuture, SendPayload};
use gamelib_app::files::{
    classify_folder_target, contained_path, disk_space_reply, first_existing_ancestor,
    flatpak_accessible, has_root, is_writable, parse_df, parse_logical_disk, DiskFigures, Flavour,
    FolderMode, FolderProbe,
};
use gamelib_core::paths::{join, Platform};
use gamelib_core::process::ProcessRunner;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// The longest path or name argument, in UTF-16 code units (the sidecar's zod `nonEmptyString()` default).
const ARG_MAX_UTF16: usize = 4096;

/// The send a renderer fired on one of the files family's reveal or open channels, validated and ready for its slice worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FilesSend {
    /// `openFolder`: an absolute path to open (a real directory) or reveal (anything else).
    OpenFolder(String),
    /// `showConfigFileInFolder`: `"default"` or a game's app name.
    ShowConfigFile(String),
    /// `showItemInFolder`: an absolute path to reveal when it exists.
    ShowItem(String),
}

/// The flavour of path rules a platform uses.
fn flavour_of(platform: Platform) -> Flavour {
    match platform {
        Platform::Win32 => Flavour::Win32,
        Platform::Darwin | Platform::Linux => Flavour::Posix,
    }
}

/// The one string argument of a files send: a non-empty string of at most 4096 UTF-16 units. The `Err` is a fixed category literal and
/// never the text.
fn one_string(args: &[Value]) -> Result<String, &'static str> {
    let [Value::String(text)] = args else {
        return Err("bad-args");
    };
    let units = text.encode_utf16().count();
    if units == 0 {
        return Err("too-short");
    }
    if units > ARG_MAX_UTF16 {
        return Err("too-long");
    }
    Ok(text.clone())
}

/// Validate the args of an `openFolder` send: one non-empty string.
pub(crate) fn parse_open_folder(args: &[Value]) -> Result<SendPayload, &'static str> {
    one_string(args).map(|path| SendPayload::Files(FilesSend::OpenFolder(path)))
}

/// Validate the args of a `showItemInFolder` send: one non-empty string.
pub(crate) fn parse_show_item(args: &[Value]) -> Result<SendPayload, &'static str> {
    one_string(args).map(|path| SendPayload::Files(FilesSend::ShowItem(path)))
}

/// Validate the args of a `showConfigFileInFolder` send: one non-empty string.
pub(crate) fn parse_show_config_file(args: &[Value]) -> Result<SendPayload, &'static str> {
    one_string(args).map(|name| SendPayload::Files(FilesSend::ShowConfigFile(name)))
}

/// `showConfigFileInFolder` (send job, slice `app-shell`): reveals `config.json` for `"default"` and `<userData>/GamesConfig/<name>.json`
/// otherwise, never opening it. A name that resolves outside `GamesConfig` reveals nothing: one fixed line from the worker names the
/// channel and the category, never the name.
fn show_config_file(ctx: &NativeCtx, name: &str) -> Result<(), String> {
    let Some(paths) = ctx.log_paths.as_ref() else {
        return Err("showConfigFileInFolder: the user-data folder is unknown".to_string());
    };
    let target = if name == "default" {
        join(paths.platform, &paths.user_data, &["config.json"])
    } else {
        let root = join(paths.platform, &paths.user_data, &["GamesConfig"]);
        contained_path(&root, &format!("{name}.json"), flavour_of(paths.platform))
            .map_err(|refusal| format!("showConfigFileInFolder: refused ({})", refusal.kind()))?
    };
    ctx.host.reveal_path(target);
    Ok(())
}

/// The path rules of the running shell: the platform the log paths were resolved for, else the build's own.
fn host_flavour(ctx: &NativeCtx) -> Flavour {
    match &ctx.log_paths {
        Some(paths) => flavour_of(paths.platform),
        None if cfg!(windows) => Flavour::Win32,
        None => Flavour::Posix,
    }
}

/// The real filesystem, as `classifyFolderTarget` read it: the real path (symlinks resolved), then whether that is a directory.
struct RealProbe;

impl FolderProbe for RealProbe {
    fn resolve_dir(&self, path: &str) -> Option<(String, bool)> {
        let real = std::fs::canonicalize(path).ok()?;
        let is_dir = std::fs::metadata(&real).ok()?.is_dir();
        Some((real.to_string_lossy().into_owned(), is_dir))
    }
}

/// `openFolder` (send job, slice `app-shell`): opens an existing directory that is not a launchable bundle and reveals anything else
/// that exists. A malformed, URL-shaped, UNC or missing path is refused with one fixed line naming the category, never the path.
fn open_folder(ctx: &NativeCtx, path: &str) -> Result<(), String> {
    match classify_folder_target(path, host_flavour(ctx), &RealProbe) {
        Ok(FolderMode::Open) => ctx
            .host
            .app_call(AppOp::OpenPath, vec![Value::String(path.to_string())])
            .map(|_| ())
            // The opener's own error text can carry the path.
            .map_err(|_| "openFolder: the open failed".to_string()),
        Ok(FolderMode::Reveal) => {
            ctx.host.reveal_path(path.to_string());
            Ok(())
        }
        Err(refusal) => Err(format!("openFolder: refused ({})", refusal.kind())),
    }
}

/// `showItemInFolder` (send job, slice `app-shell`): reveals the path only when it exists, as `utils.ts` did.
fn show_item(ctx: &NativeCtx, path: &str) -> Result<(), String> {
    if Path::new(path).exists() {
        ctx.host.reveal_path(path.to_string());
    }
    Ok(())
}

/// Runs one validated files send on its slice worker.
pub(crate) fn run_send(ctx: &Arc<NativeCtx>, send: FilesSend) -> Result<(), String> {
    match send {
        FilesSend::OpenFolder(path) => open_folder(ctx, &path),
        FilesSend::ShowConfigFile(name) => show_config_file(ctx, &name),
        FilesSend::ShowItem(path) => show_item(ctx, &path),
    }
}

/// The one string argument of an invoke: a string of at most 4096 UTF-16 units (the empty string is valid). A refusal names the
/// argument's path and the zod code, never the value.
fn path_arg(channel: &str, args: &[Value]) -> Result<String, String> {
    match args {
        [Value::String(text)] if text.encode_utf16().count() <= ARG_MAX_UTF16 => Ok(text.clone()),
        [Value::String(_)] => Err(invalid_args(channel, &["0"], &["too_big"])),
        [_] => Err(invalid_args(channel, &["0"], &["invalid_type"])),
        [] => Err(invalid_args(channel, &["0"], &["invalid_type"])),
        _ => Err(invalid_args(channel, &["(args)"], &["too_big"])),
    }
}

/// `pathExists` (invoke, slice `app-shell`): whether the path exists. The empty string and a path no filesystem can name answer
/// `false`; the check runs on the blocking pool.
pub(crate) fn path_exists(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let path = path_arg("pathExists", &args)?;
        let exists = tauri::async_runtime::spawn_blocking(move || Path::new(&path).exists())
            .await
            .map_err(|e| e.to_string())?;
        Ok(Value::Bool(exists))
    })
}

/// How long the disk probe (`df` or PowerShell) may run: the sidecar's 30 s.
const DISK_PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// The argv the Windows probe passes PowerShell, verbatim from the TypeScript: the pipes are separate arguments PowerShell joins into one
/// command line.
const POWERSHELL_DISK_ARGV: [&str; 11] = [
    "Get-CimInstance",
    "-Class",
    "Win32_LogicalDisk",
    "-Property",
    "Caption,FreeSpace,Size",
    "|",
    "Select-Object",
    "Caption,FreeSpace,Size",
    "|",
    "ConvertTo-Json",
    "-Compress",
];

/// The disk `path` is on, measured by a short synchronous-style probe through `runner` (a `gamelib-proc` helper in the shell): `df -P -k`
/// over the nearest existing ancestor on unix, `Win32_LogicalDisk` on Windows. A probe that cannot run (spawn failure or timeout), or a
/// `df` listing with no data line, measures nothing: the zero figures, not a rejected invoke (a deliberate change, `deltas.json`).
async fn disk_figures(
    runner: &dyn ProcessRunner,
    platform: Platform,
    path: &str,
    exists: impl Fn(&str) -> bool,
) -> DiskFigures {
    if platform == Platform::Win32 {
        let argv = POWERSHELL_DISK_ARGV.iter().map(|a| a.to_string()).collect();
        let output = runner.run("powershell", argv, DISK_PROBE_TIMEOUT).await;
        return parse_logical_disk(&output.stdout, path);
    }
    let target = first_existing_ancestor(path, &exists);
    let argv = vec!["-P".to_string(), "-k".to_string(), target];
    let output = runner.run("df", argv, DISK_PROBE_TIMEOUT).await;
    if output.code.is_none() {
        return DiskFigures::ZERO;
    }
    parse_df(&output.stdout).unwrap_or(DiskFigures::ZERO)
}

/// The `checkDiskSpace` reply for `path`: the figures, whether the path can be written, whether a Flatpak sandbox can reach it, and the
/// message the dialog prints. The writability test and the existence walk are filesystem calls, so they run on the blocking pool.
async fn check_disk_space_with(
    runner: Arc<dyn ProcessRunner>,
    platform: Platform,
    path: String,
    flatpak: Option<(bool, Option<String>)>,
) -> Result<Value, String> {
    // The existence walk is a handful of `stat`s; only the child runs long, and that is awaited.
    let figures = disk_figures(&*runner, platform, &path, |p| Path::new(p).exists()).await;
    let probe_path = path.clone();
    let writable = tauri::async_runtime::spawn_blocking(move || is_writable(&probe_path))
        .await
        .map_err(|e| e.to_string())?;
    let (is_flatpak, runtime_dir) = flatpak.unwrap_or((false, None));
    let accessible = flatpak_accessible(is_flatpak, runtime_dir.as_deref(), &path);
    Ok(disk_space_reply(figures, writable, accessible))
}

/// `checkDiskSpace` (invoke, slice `app-shell`): free and total bytes of the disk the path is on, whether the path can be written and
/// whether a Flatpak sandbox can reach it. A path the platform cannot root (`path.parse(path).root` empty) is refused as the zod `Path`
/// schema refused it (T-34.3-01, the ASVS V5 control for this channel).
pub(crate) fn check_disk_space(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let path = path_arg("checkDiskSpace", &args)?;
        let platform = Platform::current();
        if !has_root(&path, flavour_of(platform)) {
            return Err(invalid_args("checkDiskSpace", &["0"], &["custom"]));
        }
        let runner: Arc<dyn ProcessRunner> =
            Arc::new(gamelib_proc::runner::ProcRunner::helper("check-disk-space"));
        let flatpak = std::env::var("FLATPAK_ID").ok().filter(|id| !id.is_empty());
        let flatpak = Some((flatpak.is_some(), std::env::var("XDG_RUNTIME_DIR").ok()));
        check_disk_space_with(runner, platform, path, flatpak).await
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_router::{LogPaths, NativeHost};
    use serde_json::json;
    use std::sync::Mutex;

    /// A host that records each reveal and each app call, and answers a scripted app-call outcome.
    struct FakeHost {
        revealed: Mutex<Vec<String>>,
        app_calls: Mutex<Vec<(AppOp, Vec<Value>)>>,
        open_outcome: Result<Value, String>,
    }

    impl FakeHost {
        fn new() -> Arc<FakeHost> {
            Arc::new(FakeHost {
                revealed: Mutex::new(Vec::new()),
                app_calls: Mutex::new(Vec::new()),
                open_outcome: Ok(Value::Null),
            })
        }
    }

    impl NativeHost for FakeHost {
        fn open_url(&self, _url: String) {}

        fn reveal_path(&self, path: String) {
            self.revealed.lock().unwrap().push(path);
        }

        fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
            self.app_calls.lock().unwrap().push((op, args));
            self.open_outcome.clone()
        }
    }

    /// A temporary directory removed on drop.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(label: &str) -> TempDir {
            let dir = std::env::temp_dir().join(format!(
                "gamelib-files-native-{}-{label}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }

        fn path(&self, name: &str) -> String {
            self.0.join(name).to_string_lossy().into_owned()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn ctx_over(platform: Platform, user_data: &str) -> (Arc<NativeCtx>, Arc<FakeHost>) {
        let host = FakeHost::new();
        let dyn_host: Arc<dyn NativeHost> = host.clone();
        let ctx = NativeCtx::for_tests(
            dyn_host,
            Some(LogPaths {
                platform,
                log_dir: "/logs".to_string(),
                user_data: user_data.to_string(),
            }),
        );
        (Arc::new(ctx), host)
    }

    fn revealed(host: &FakeHost) -> Vec<String> {
        host.revealed.lock().unwrap().clone()
    }

    #[test]
    fn the_default_config_reveals_config_json_under_the_user_data_folder() {
        let (ctx, host) = ctx_over(Platform::Linux, "/home/u/.config/GameLib");
        let sent = parse_show_config_file(&[json!("default")]).unwrap();
        let SendPayload::Files(send) = sent else {
            panic!("a files send")
        };
        assert_eq!(run_send(&ctx, send), Ok(()));
        assert_eq!(revealed(&host), ["/home/u/.config/GameLib/config.json"]);
    }

    #[test]
    fn a_game_reveals_its_document_under_games_config() {
        let (ctx, host) = ctx_over(Platform::Linux, "/home/u/.config/GameLib");
        assert_eq!(
            run_send(&ctx, FilesSend::ShowConfigFile("Game".to_string())),
            Ok(())
        );
        assert_eq!(
            revealed(&host),
            ["/home/u/.config/GameLib/GamesConfig/Game.json"]
        );
    }

    #[test]
    fn a_windows_game_reveals_with_backslashes() {
        let (ctx, host) = ctx_over(Platform::Win32, "C:\\Users\\u\\AppData\\Roaming\\GameLib");
        assert_eq!(
            run_send(&ctx, FilesSend::ShowConfigFile("Game".to_string())),
            Ok(())
        );
        assert_eq!(
            revealed(&host),
            ["C:\\Users\\u\\AppData\\Roaming\\GameLib\\GamesConfig\\Game.json"]
        );
    }

    #[test]
    fn a_name_that_escapes_games_config_reveals_nothing_and_logs_one_fixed_line_without_the_name() {
        let (ctx, host) = ctx_over(Platform::Linux, "/home/u/.config/GameLib");
        let refused = run_send(&ctx, FilesSend::ShowConfigFile("../x".to_string()))
            .expect_err("a traversal name is refused");
        assert_eq!(refused, "showConfigFileInFolder: refused (escapes)");
        assert!(!refused.contains("../x"));
        assert!(revealed(&host).is_empty());
    }

    #[test]
    fn a_shell_with_no_user_data_folder_reveals_nothing() {
        let host = FakeHost::new();
        let dyn_host: Arc<dyn NativeHost> = host.clone();
        let ctx = Arc::new(NativeCtx::for_tests(dyn_host, None));
        assert!(run_send(&ctx, FilesSend::ShowConfigFile("default".to_string())).is_err());
        assert!(revealed(&host).is_empty());
    }

    #[test]
    fn the_validator_takes_exactly_one_non_empty_string() {
        assert!(parse_show_config_file(&[json!("default")]).is_ok());
        assert!(parse_show_config_file(&[json!("../x")]).is_ok());
        assert!(parse_show_config_file(&[]).is_err());
        assert!(parse_show_config_file(&[json!("")]).is_err());
        assert!(parse_show_config_file(&[json!(42)]).is_err());
        assert!(parse_show_config_file(&[json!("a"), json!("b")]).is_err());
        assert!(parse_show_config_file(&[json!("x".repeat(4097))]).is_err());
        assert!(parse_show_config_file(&[json!("x".repeat(4096))]).is_ok());
    }

    fn app_calls(host: &FakeHost) -> Vec<(AppOp, Vec<Value>)> {
        host.app_calls.lock().unwrap().clone()
    }

    #[test]
    fn open_folder_on_a_directory_asks_the_host_to_open_it() {
        let tree = TempDir::new("open-dir");
        std::fs::create_dir_all(tree.path("plain")).unwrap();
        let (ctx, host) = ctx_over(Platform::current(), "/home/u/.config/GameLib");
        assert_eq!(
            run_send(&ctx, FilesSend::OpenFolder(tree.path("plain"))),
            Ok(())
        );
        assert_eq!(
            app_calls(&host),
            [(AppOp::OpenPath, vec![json!(tree.path("plain"))])]
        );
        assert!(revealed(&host).is_empty());
    }

    #[test]
    fn open_folder_on_a_file_or_a_bundle_reveals_it_and_opens_nothing() {
        let tree = TempDir::new("open-reveal");
        std::fs::write(tree.path("a.txt"), "x").unwrap();
        std::fs::create_dir_all(tree.path("Game.app")).unwrap();
        let (ctx, host) = ctx_over(Platform::current(), "/home/u/.config/GameLib");
        for name in ["a.txt", "Game.app"] {
            assert_eq!(
                run_send(&ctx, FilesSend::OpenFolder(tree.path(name))),
                Ok(())
            );
        }
        assert_eq!(revealed(&host), [tree.path("a.txt"), tree.path("Game.app")]);
        assert!(app_calls(&host).is_empty());
    }

    #[test]
    fn open_folder_refuses_a_bad_path_with_a_fixed_line_and_touches_nothing() {
        let tree = TempDir::new("open-refused");
        let (ctx, host) = ctx_over(Platform::current(), "/home/u/.config/GameLib");
        for (path, line) in [
            ("relative/dir".to_string(), "openFolder: refused (shape)"),
            ("file:///etc".to_string(), "openFolder: refused (shape)"),
            ("//server/share".to_string(), "openFolder: refused (shape)"),
            (tree.path("missing"), "openFolder: refused (missing)"),
        ] {
            let refused = run_send(&ctx, FilesSend::OpenFolder(path.clone()))
                .expect_err("a bad path is refused");
            assert_eq!(refused, line);
            assert!(!refused.contains(&path), "the refusal echoes the path");
        }
        assert!(revealed(&host).is_empty());
        assert!(app_calls(&host).is_empty());
    }

    #[test]
    fn open_folder_whose_open_fails_logs_a_fixed_line_without_the_openers_text() {
        let tree = TempDir::new("open-fails");
        std::fs::create_dir_all(tree.path("plain")).unwrap();
        let host = Arc::new(FakeHost {
            revealed: Mutex::new(Vec::new()),
            app_calls: Mutex::new(Vec::new()),
            open_outcome: Err(format!("opener failed on {}", tree.path("plain"))),
        });
        let dyn_host: Arc<dyn NativeHost> = host.clone();
        let ctx = Arc::new(NativeCtx::for_tests(dyn_host, None));
        let failed =
            run_send(&ctx, FilesSend::OpenFolder(tree.path("plain"))).expect_err("the open failed");
        assert_eq!(failed, "openFolder: the open failed");
    }

    #[test]
    fn show_item_reveals_only_a_path_that_exists() {
        let tree = TempDir::new("show-item");
        std::fs::write(tree.path("a.txt"), "x").unwrap();
        let (ctx, host) = ctx_over(Platform::current(), "/home/u/.config/GameLib");
        assert_eq!(
            run_send(&ctx, FilesSend::ShowItem(tree.path("a.txt"))),
            Ok(())
        );
        assert_eq!(
            run_send(&ctx, FilesSend::ShowItem(tree.path("nope"))),
            Ok(())
        );
        assert_eq!(revealed(&host), [tree.path("a.txt")]);
    }

    #[test]
    fn path_exists_answers_a_boolean_and_refuses_a_bad_shape() {
        let tree = TempDir::new("path-exists");
        std::fs::write(tree.path("a.txt"), "x").unwrap();
        let (ctx, _host) = ctx_over(Platform::current(), "/home/u/.config/GameLib");
        let ask = |args: Vec<Value>| tauri::async_runtime::block_on(path_exists(ctx.clone(), args));
        assert_eq!(ask(vec![json!(tree.path("a.txt"))]), Ok(json!(true)));
        assert_eq!(ask(vec![json!(tree.path("nope"))]), Ok(json!(false)));
        assert_eq!(ask(vec![json!("")]), Ok(json!(false)));
        assert_eq!(ask(vec![json!("a\u{0}b")]), Ok(json!(false)));
        for bad in [
            vec![],
            vec![json!(1)],
            vec![json!(null)],
            vec![json!("a"), json!("b")],
            vec![json!("x".repeat(4097))],
        ] {
            let refused = ask(bad).expect_err("a bad shape is refused");
            assert!(refused.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER));
        }
    }

    #[test]
    fn the_bundle_list_is_the_one_the_shells_open_policy_holds() {
        assert_eq!(
            crate::shell_open::OPEN_PATH_BUNDLE_EXTENSIONS,
            gamelib_app::files::BUNDLE_EXTENSIONS
        );
    }

    #[test]
    fn classify_refuses_every_folder_shape_the_open_policy_fixture_rejects() {
        const FIXTURE: &str = include_str!("../../src/common/__fixtures__/openPolicyCases.json");
        let fixture: Value = serde_json::from_str(FIXTURE).expect("the fixture parses");
        let cases = fixture["folderShapeCases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let input = case["input"].as_str().unwrap();
            assert!(
                classify_folder_target(input, Flavour::Posix, &RealProbe).is_err(),
                "a folder-shape case was classified: {input:?}"
            );
        }
    }

    /// A runner that records each call and answers one scripted output.
    struct FakeRunner {
        calls: Mutex<Vec<(String, Vec<String>, Duration)>>,
        output: gamelib_core::process::RunOutput,
    }

    impl FakeRunner {
        fn answering(code: Option<i32>, stdout: &str) -> Arc<FakeRunner> {
            Arc::new(FakeRunner {
                calls: Mutex::new(Vec::new()),
                output: gamelib_core::process::RunOutput {
                    code,
                    stdout: stdout.to_string(),
                    stderr: String::new(),
                },
            })
        }
    }

    impl ProcessRunner for FakeRunner {
        fn run(
            &self,
            program: &str,
            argv: Vec<String>,
            timeout: Duration,
        ) -> gamelib_core::process::BoxFuture<gamelib_core::process::RunOutput> {
            self.calls
                .lock()
                .unwrap()
                .push((program.to_string(), argv, timeout));
            let output = self.output.clone();
            Box::pin(async move { output })
        }

        fn spawn_streaming(
            &self,
            _program: &str,
            _argv: Vec<String>,
        ) -> std::io::Result<gamelib_core::process::StreamingChild> {
            Err(std::io::Error::other("not scripted"))
        }
    }

    const DF_LISTING: &str =
        "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/x 2097152 1048576 1048576 50% /";

    fn disk_reply(
        runner: &Arc<FakeRunner>,
        platform: Platform,
        path: &str,
        flatpak: Option<(bool, Option<String>)>,
    ) -> Value {
        tauri::async_runtime::block_on(check_disk_space_with(
            runner.clone(),
            platform,
            path.to_string(),
            flatpak,
        ))
        .expect("the reply is built")
    }

    #[cfg(unix)]
    #[test]
    fn check_disk_space_asks_df_about_the_nearest_existing_ancestor() {
        let tree = TempDir::new("disk-unix");
        let missing = format!("{}/not/yet/here", tree.path(""));
        let runner = FakeRunner::answering(Some(0), DF_LISTING);
        let reply = disk_reply(&runner, Platform::Linux, &missing, None);
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "df");
        assert_eq!(calls[0].1[..2], ["-P", "-k"]);
        assert!(Path::new(&calls[0].1[2]).exists());
        assert_eq!(calls[0].2, Duration::from_secs(30));
        assert_eq!(reply["free"], json!(1073741824_u64));
        assert_eq!(reply["diskSize"], json!(2147483648_u64));
        assert_eq!(reply["message"], json!("1 GiB / 2 GiB"));
        // The path does not exist, so it cannot be written; no Flatpak facts means the sandbox rule passes.
        assert_eq!(reply["validPath"], json!(false));
        assert_eq!(reply["validFlatpakPath"], json!(true));
    }

    #[cfg(unix)]
    #[test]
    fn check_disk_space_reports_an_existing_directory_as_writable() {
        let tree = TempDir::new("disk-writable");
        let runner = FakeRunner::answering(Some(0), DF_LISTING);
        let reply = disk_reply(&runner, Platform::Linux, &tree.path(""), None);
        assert_eq!(reply["validPath"], json!(true));
    }

    #[test]
    fn check_disk_space_answers_zero_figures_when_the_probe_cannot_measure() {
        // A spawn failure or a timeout (no exit code), and a listing with no data line.
        for runner in [
            FakeRunner::answering(None, ""),
            FakeRunner::answering(
                Some(0),
                "Filesystem 1024-blocks Used Available Capacity Mounted on",
            ),
            FakeRunner::answering(Some(1), ""),
        ] {
            let reply = disk_reply(&runner, Platform::Linux, "/", None);
            assert_eq!(reply["free"], json!(0));
            assert_eq!(reply["diskSize"], json!(0));
            assert_eq!(reply["message"], json!("0 B / 0 B"));
        }
    }

    #[test]
    fn check_disk_space_asks_powershell_with_the_argv_the_sidecar_used() {
        let listing = r#"[{"Caption":"C:","FreeSpace":10,"Size":100}]"#;
        let runner = FakeRunner::answering(Some(0), listing);
        let reply = disk_reply(&runner, Platform::Win32, "C:\\Games", None);
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls[0].0, "powershell");
        assert_eq!(
            calls[0].1.join(" "),
            "Get-CimInstance -Class Win32_LogicalDisk -Property Caption,FreeSpace,Size | Select-Object Caption,FreeSpace,Size | ConvertTo-Json -Compress"
        );
        assert_eq!(reply["free"], json!(10));
        assert_eq!(reply["diskSize"], json!(100));
    }

    #[test]
    fn check_disk_space_keeps_the_runtime_directory_out_of_a_flatpak_sandbox() {
        let runner = FakeRunner::answering(Some(0), DF_LISTING);
        let inside = Some((true, Some("/run/user/1000".to_string())));
        let reply = disk_reply(
            &runner,
            Platform::Linux,
            "/run/user/1000/doc",
            inside.clone(),
        );
        assert_eq!(reply["validFlatpakPath"], json!(false));
        let reply = disk_reply(&runner, Platform::Linux, "/home/u/Games", inside);
        assert_eq!(reply["validFlatpakPath"], json!(true));
    }

    #[test]
    fn check_disk_space_refuses_a_bad_shape_and_a_path_with_no_root() {
        let (ctx, _host) = ctx_over(Platform::current(), "/home/u/.config/GameLib");
        let ask =
            |args: Vec<Value>| tauri::async_runtime::block_on(check_disk_space(ctx.clone(), args));
        for bad in [
            vec![],
            vec![json!(1)],
            vec![json!(null)],
            vec![json!("/a"), json!("/b")],
            vec![json!("x".repeat(4097))],
            vec![json!("")],
            vec![json!("relative/dir")],
        ] {
            let refused = ask(bad).expect_err("a bad argument is refused");
            assert!(refused.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER));
            assert!(
                !refused.contains("relative/dir"),
                "the path is never echoed"
            );
        }
    }
}
