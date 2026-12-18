//! The app-shell pass-through channels the Rust native router answers itself (Phase 98, 98-01, D-01):
//! the clipboard read and write, the CPU count and the macOS App Management status and settings link.
//!
//! One pure function per channel; the router in `native_router.rs` is glue only. A handler that needs
//! the app (the clipboard plugin) reaches it only through [`NativeHost::app_call`] with a closed
//! [`AppOp`] (T-98-01), so the tests here run against a recording fake and need no `AppHandle`.
//!
//! D-07: the Rust positional args type is the schema authority for a native channel. Its shape is
//! described, and its accept/reject vectors are pinned, in
//! `src/common/types/ipc/nativeChannels.json`.
//!
//! Logging (T-98-03): the fixed channel-name line only. No clipboard text, path or renderer value is
//! ever logged.

use crate::engine_dispatch;
use crate::launch_dispatch::launch_ctx;
use crate::native_handlers::open_external_url;
use crate::native_router::{
    invalid_args, on_plain_thread, AppOp, NativeCtx, NativeFuture, NativeHost, SendPayload,
};
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// D-53: the line logged, once per boot, the first time a channel answers on the native path, so the app log shows the answer came
/// from Rust and not the sidecar. The text is fixed: the channel name and nothing the answer holds.
const CLIPBOARD_READ_TEXT_NOTE: &str = "clipboardReadText answered on the native path";

const GET_MAX_CPUS_NOTE: &str = "getMaxCpus answered on the native path";
const GET_APP_MANAGEMENT_STATUS_NOTE: &str = "getAppManagementStatus answered on the native path";

const OPEN_KOFI_PAGE_NOTE: &str = "openKofiPage answered on the native path";

/// Whether each channel has logged its note line in this process.
static CLIPBOARD_READ_TEXT_NOTED: AtomicBool = AtomicBool::new(false);
static OPEN_KOFI_PAGE_NOTED: AtomicBool = AtomicBool::new(false);
static GET_MAX_CPUS_NOTED: AtomicBool = AtomicBool::new(false);
static GET_APP_MANAGEMENT_STATUS_NOTED: AtomicBool = AtomicBool::new(false);

/// The longest `clipboardWriteText` argument, in UTF-16 code units. The sidecar's zod `.max(1_000_000)` counted string length,
/// which is UTF-16 code units, so the cap is measured the same way here (a DoS bound; an empty string is a valid write).
pub(crate) const CLIPBOARD_WRITE_TEXT_MAX_UTF16: usize = 1_000_000;

/// The one URL `openAppManagementSettings` ever opens (quick 261026-b9r, T-b9r-02): the macOS System Settings pane for App
/// Management. It is also on the exact-URL allow-list in `relay_commands.rs`. The renderer supplies no part of it.
pub(crate) const APP_MANAGEMENT_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles";

/// The Ko-fi page `openKofiPage` opens (`constants/urls.ts` `kofiPage`, deleted with the TS handler in 98-05). The renderer supplies no
/// part of it.
pub(crate) const KOFI_PAGE_URL: &str = "https://ko-fi.com/gamelib";

/// The file the App Management probe writes and removes, directly inside the CrossOver bundle's `Contents` directory.
const APP_MANAGEMENT_PROBE_NAME: &str = ".gamelib-appmgmt-probe";

/// The OS error code of `EPERM` on macOS and Linux (the only platforms the probe runs on): macOS's App Management gate
/// answers it. `io::ErrorKind::PermissionDenied` cannot tell it from `EACCES` (POSIX ownership, for example a root-owned
/// bundle), which is `unknown`, never `denied`.
const EPERM: i32 = 1;

/// Logs `line` at Info under the general prefix the first time `noted` is claimed. A shell with no
/// installed launch path logs nothing and leaves `noted` unclaimed.
fn note_first_answer(noted: &AtomicBool, line: &str) {
    if let Some(launch) = launch_ctx() {
        if !noted.swap(true, Ordering::SeqCst) {
            launch.log_sink.general(Prefix::General, Level::Info, line);
        }
    }
}

/// A channel that takes no argument.
fn parse_no_args(channel: &'static str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(invalid_args(channel, &["(args)"], &["too_big"]))
    }
}

/// Logs one fixed line under the backend prefix through the installed launch path; a shell with none logs nothing.
fn log_backend(level: Level, line: &str) {
    if let Some(launch) = launch_ctx() {
        launch.log_sink.general(Prefix::Backend, level, line);
    }
}

/// What `clipboardReadText` answers for the host's reply: the text, or `""` for a read that failed
/// and for any answer that is not a string. The renderer consumes the value directly (the sign-in
/// dialog's paste), so a failure must never reject.
fn clipboard_text_of(read: Result<Result<Value, String>, String>) -> String {
    match read {
        Ok(Ok(Value::String(text))) => text,
        _ => String::new(),
    }
}

/// The body of `clipboardReadText` over a given host: no argument, then the host's clipboard read on
/// the blocking pool (the plugin's `read_text` must not run on the main thread). Never rejects once
/// the args are valid.
async fn clipboard_read_over(host: Arc<dyn NativeHost>, args: Vec<Value>) -> Result<Value, String> {
    parse_no_args("clipboardReadText", &args)?;
    let read = tauri::async_runtime::spawn_blocking(move || {
        host.app_call(AppOp::ClipboardRead, Vec::new())
    })
    .await
    .map_err(|e| e.to_string());
    Ok(Value::String(clipboard_text_of(read)))
}

/// `clipboardReadText` (invoke, slice `app-shell`): the OS clipboard's text, `""` when it cannot be read.
pub(crate) fn clipboard_read_text(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    let host = Arc::clone(&ctx.host);
    Box::pin(async move {
        let answer = clipboard_read_over(host, args).await;
        if answer.is_ok() {
            note_first_answer(&CLIPBOARD_READ_TEXT_NOTED, CLIPBOARD_READ_TEXT_NOTE);
        }
        answer
    })
}

/// Positional args of `clipboardWriteText`: exactly one string. A one-element tuple reads only a one-element array, so a missing or
/// extra element, and a non-string, are rejected by serde.
type ClipboardWriteTextArgs = (String,);

/// Validate the args of a `clipboardWriteText` send: one string of at most 1,000,000 UTF-16 units (the empty string is valid). The
/// `Err` is a fixed category literal and never the text.
pub(crate) fn parse_clipboard_write_text(args: &[Value]) -> Result<SendPayload, &'static str> {
    let (text,) = serde_json::from_value::<ClipboardWriteTextArgs>(Value::Array(args.to_vec()))
        .map_err(|_| "bad-args")?;
    if text.encode_utf16().count() > CLIPBOARD_WRITE_TEXT_MAX_UTF16 {
        return Err("too-long");
    }
    Ok(SendPayload::ClipboardWrite(text))
}

/// `clipboardWriteText` (send job, slice `app-shell`): the host's clipboard write, on the slice worker (never the main thread). A
/// failure is one fixed line from the worker: the plugin's error text is dropped, so the clipboard text can never reach a log.
pub(crate) fn run_clipboard_write_text(
    host: &Arc<dyn NativeHost>,
    text: String,
) -> Result<(), String> {
    host.app_call(AppOp::ClipboardWrite, vec![Value::String(text)])
        .map(|_| ())
        .map_err(|_| "clipboardWriteText: the write failed".to_string())
}

/// Validate the args of an `openAppManagementSettings` send: none.
pub(crate) fn parse_open_app_management_settings(
    args: &[Value],
) -> Result<SendPayload, &'static str> {
    if args.is_empty() {
        Ok(SendPayload::OpenAppManagementSettings)
    } else {
        Err("too_big")
    }
}

/// The fixed pages the renderer opens by name (98-05): each channel takes no argument, so no URL ever comes from the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FixedPage {
    /// `openKofiPage`.
    Kofi,
}

impl FixedPage {
    fn url(self) -> &'static str {
        match self {
            FixedPage::Kofi => KOFI_PAGE_URL,
        }
    }

    fn note(self) -> (&'static AtomicBool, &'static str) {
        match self {
            FixedPage::Kofi => (&OPEN_KOFI_PAGE_NOTED, OPEN_KOFI_PAGE_NOTE),
        }
    }
}

/// Validate the args of an `openKofiPage` send: none.
pub(crate) fn parse_open_kofi_page(args: &[Value]) -> Result<SendPayload, &'static str> {
    if args.is_empty() {
        Ok(SendPayload::OpenFixedPage(FixedPage::Kofi))
    } else {
        Err("too_big")
    }
}

/// A fixed-page send (send job, slice `app-shell`): hands the page's URL to the host's opener on its own short-lived thread, as
/// `openExternalUrl` does, and logs the native-path line once per boot. The URL is a constant of this file.
pub(crate) fn run_open_fixed_page(
    host: &Arc<dyn NativeHost>,
    page: FixedPage,
) -> Result<(), String> {
    let (noted, line) = page.note();
    note_first_answer(noted, line);
    open_external_url(host, page.url().to_string())
}

/// `openAppManagementSettings` (send job): on macOS hands exactly [`APP_MANAGEMENT_SETTINGS_URL`] to the host's opener (on its own
/// short-lived thread, as `openExternalUrl` does); elsewhere nothing is opened and one fixed line says so.
pub(crate) fn run_open_app_management_settings(host: &Arc<dyn NativeHost>) -> Result<(), String> {
    open_app_management_settings_for(host, cfg!(target_os = "macos"))
}

fn open_app_management_settings_for(
    host: &Arc<dyn NativeHost>,
    is_macos: bool,
) -> Result<(), String> {
    if !is_macos {
        log_backend(
            Level::Info,
            "openAppManagementSettings ignored: App Management exists only on macOS",
        );
        return Ok(());
    }
    open_external_url(host, APP_MANAGEMENT_SETTINGS_URL.to_string())
}

/// What the logical CPU count is, as `os.cpus().length` was: the parallelism the OS reports, or 1 when it cannot say.
fn max_cpus_of(parallelism: io::Result<std::num::NonZeroUsize>) -> usize {
    parallelism.map(|n| n.get()).unwrap_or(1)
}

/// The synchronous body of `getMaxCpus`: nothing in it waits.
fn get_max_cpus_now(args: &[Value]) -> Result<Value, String> {
    parse_no_args("getMaxCpus", args)?;
    Ok(json!(max_cpus_of(std::thread::available_parallelism())))
}

/// `getMaxCpus` (invoke, slice `app-shell`): a positive integer, the CPU count the Settings screen offers as the ceiling.
pub(crate) fn get_max_cpus(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let answer = get_max_cpus_now(&args);
        if answer.is_ok() {
            note_first_answer(&GET_MAX_CPUS_NOTED, GET_MAX_CPUS_NOTE);
        }
        answer
    })
}

/// What `getAppManagementStatus` answers (`AppManagementStatus` in `common/types.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppManagementStatus {
    Granted,
    Denied,
    Unknown,
    NotNeeded,
}

impl AppManagementStatus {
    fn word(self) -> &'static str {
        match self {
            AppManagementStatus::Granted => "granted",
            AppManagementStatus::Denied => "denied",
            AppManagementStatus::Unknown => "unknown",
            AppManagementStatus::NotNeeded => "not-needed",
        }
    }
}

/// `denied` for `EPERM` (the App Management gate), `unknown` for any other write error.
fn classify_probe_error(error: &io::Error) -> AppManagementStatus {
    if error.raw_os_error() == Some(EPERM) {
        AppManagementStatus::Denied
    } else {
        AppManagementStatus::Unknown
    }
}

/// The word a log line carries for an error: the POSIX code name, never the message (which can hold the path).
fn error_code_word(error: &io::Error) -> &'static str {
    match error.raw_os_error() {
        Some(1) => "EPERM",
        Some(2) => "ENOENT",
        Some(13) => "EACCES",
        Some(30) => "EROFS",
        Some(_) => "other",
        None => "none",
    }
}

/// The directory the probe file lives in: the CrossOver `bin` directory's grandparent's parent (`bin` -> `CrossOver` ->
/// `SharedSupport` -> `Contents`), which stops at the root as `path.resolve` does.
fn probe_directory(bin_dir: &str) -> PathBuf {
    let mut dir = PathBuf::from(bin_dir);
    for _ in 0..3 {
        if !dir.pop() {
            break;
        }
    }
    dir
}

/// The App Management probe (quick 261026-b9r), generic over what touches the machine so a test needs no CrossOver. Off macOS, or
/// with no CrossOver, the answer is `not-needed` and nothing is written. Otherwise it writes the probe file inside the bundle's
/// `Contents`: `EPERM` is `denied`, any other error `unknown`, and a write that succeeds is `granted` (a probe file that cannot be
/// removed afterwards is warned about and still `granted`). Log lines carry the error code word only, never a path.
///
/// An `EPERM` probe deliberately makes macOS list GameLib (toggled off) under System Settings > Privacy & Security > App
/// Management, so the user only has to flip the switch.
fn app_management_status_over<R, W, U, L>(
    is_macos: bool,
    resolve_bin_dir: R,
    write: W,
    unlink: U,
    mut log: L,
) -> AppManagementStatus
where
    R: FnOnce() -> Option<String>,
    W: FnOnce(&Path) -> io::Result<()>,
    U: FnOnce(&Path) -> io::Result<()>,
    L: FnMut(Level, &str),
{
    if !is_macos {
        return AppManagementStatus::NotNeeded;
    }
    let Some(bin_dir) = resolve_bin_dir() else {
        return AppManagementStatus::NotNeeded;
    };
    let probe = probe_directory(&bin_dir).join(APP_MANAGEMENT_PROBE_NAME);
    if let Err(error) = write(&probe) {
        let status = classify_probe_error(&error);
        log(
            Level::Info,
            &format!(
                "App Management probe failed (code {}) -> {}",
                error_code_word(&error),
                status.word()
            ),
        );
        return status;
    }
    if let Err(error) = unlink(&probe) {
        log(
            Level::Warning,
            &format!(
                "App Management probe file could not be removed (code {}); access itself is granted",
                error_code_word(&error)
            ),
        );
    }
    AppManagementStatus::Granted
}

/// Where CrossOver's `bin` directory is, from the engine crate's lookup the sidecar reached over `rustInvoke` (no hints: the
/// persisted wine installation is a value the shell cannot read itself, and the probe never passed one). A failed lookup is "no
/// CrossOver". The op drives its own runtime, so it must run on a plain thread.
fn production_bin_dir() -> Option<String> {
    match engine_dispatch::rpc_cx_resolve_bin_dir(&[json!({ "hintWineBins": [] })]) {
        Ok(Value::String(dir)) if !dir.is_empty() => Some(dir),
        _ => None,
    }
}

/// The probe over the real machine.
fn production_app_management_status() -> AppManagementStatus {
    app_management_status_over(
        cfg!(target_os = "macos"),
        production_bin_dir,
        |path: &Path| std::fs::write(path, ""),
        |path: &Path| std::fs::remove_file(path),
        |level, line: &str| log_backend(level, line),
    )
}

/// `getAppManagementStatus` (invoke, slice `app-shell`): the probe, run only when asked (never at boot). A probe thread that cannot
/// answer is `unknown`, so the renderer never sees a rejection for it.
pub(crate) fn get_app_management_status(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        parse_no_args("getAppManagementStatus", &args)?;
        let status = on_plain_thread("native-app-management", production_app_management_status)
            .await
            .unwrap_or(AppManagementStatus::Unknown);
        note_first_answer(
            &GET_APP_MANAGEMENT_STATUS_NOTED,
            GET_APP_MANAGEMENT_STATUS_NOTE,
        );
        Ok(Value::String(status.word().to_string()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc_contract::IPC_INVALID_ARGS_MARKER;
    use serde_json::json;
    use std::sync::Mutex;

    /// A host whose `app_call` records what it was asked and answers a fixed reply.
    struct FakeApp {
        reply: Result<Value, String>,
        calls: Mutex<Vec<(AppOp, Vec<Value>)>>,
    }

    impl FakeApp {
        fn answering(reply: Result<Value, String>) -> Arc<FakeApp> {
            Arc::new(FakeApp {
                reply,
                calls: Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<(AppOp, Vec<Value>)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl NativeHost for FakeApp {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
        fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
            self.calls.lock().unwrap().push((op, args));
            self.reply.clone()
        }
    }

    fn read_with(host: &Arc<FakeApp>, args: Vec<Value>) -> Result<Value, String> {
        let host: Arc<dyn NativeHost> = host.clone();
        tauri::async_runtime::block_on(clipboard_read_over(host, args))
    }

    #[test]
    fn clipboard_read_text_answers_the_hosts_text() {
        let host = FakeApp::answering(Ok(json!("abc")));
        assert_eq!(read_with(&host, vec![]), Ok(json!("abc")));
        assert_eq!(host.calls(), vec![(AppOp::ClipboardRead, vec![])]);
    }

    #[test]
    fn clipboard_read_text_keeps_an_empty_clipboard_as_the_empty_text() {
        let host = FakeApp::answering(Ok(json!("")));
        assert_eq!(read_with(&host, vec![]), Ok(json!("")));
    }

    #[test]
    fn clipboard_read_text_answers_the_empty_text_when_the_host_fails() {
        let host = FakeApp::answering(Err("boom".to_string()));
        assert_eq!(read_with(&host, vec![]), Ok(json!("")));
    }

    #[test]
    fn clipboard_read_text_answers_the_empty_text_for_a_non_string_answer() {
        for reply in [Value::Null, json!(7), json!(["a"]), json!({ "a": 1 })] {
            let host = FakeApp::answering(Ok(reply.clone()));
            assert_eq!(read_with(&host, vec![]), Ok(json!("")), "{reply}");
        }
    }

    #[test]
    fn clipboard_read_text_answers_the_empty_text_when_the_host_is_not_ready() {
        // The default `app_call` of a host that cannot reach the app.
        struct NoApp;
        impl NativeHost for NoApp {
            fn open_url(&self, _url: String) {}
            fn reveal_path(&self, _path: String) {}
        }
        let host: Arc<dyn NativeHost> = Arc::new(NoApp);
        assert_eq!(
            tauri::async_runtime::block_on(clipboard_read_over(host, vec![])),
            Ok(json!(""))
        );
    }

    #[test]
    fn clipboard_read_text_refuses_any_argument_without_asking_the_host() {
        for args in [
            vec![json!("extra")],
            vec![Value::Null],
            vec![json!(1), json!(2)],
        ] {
            let host = FakeApp::answering(Ok(json!("secret")));
            let err = read_with(&host, args).unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
            assert!(host.calls().is_empty());
        }
    }

    // ---- clipboardWriteText ----

    #[test]
    fn clipboard_write_text_accepts_one_string_and_nothing_else() {
        for text in ["", "hi", "ünï ☃ 😀", "ABCDE-FGHIJ-KLMNO"] {
            assert_eq!(
                parse_clipboard_write_text(&[json!(text)]),
                Ok(SendPayload::ClipboardWrite(text.to_string())),
                "{text}"
            );
        }
        for args in [
            vec![],
            vec![Value::Null],
            vec![json!(1)],
            vec![json!(true)],
            vec![json!(["a"])],
            vec![json!("a"), json!("b")],
        ] {
            assert!(parse_clipboard_write_text(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn clipboard_write_text_is_capped_at_a_million_utf16_units() {
        let at_cap = "a".repeat(CLIPBOARD_WRITE_TEXT_MAX_UTF16);
        assert!(parse_clipboard_write_text(&[json!(at_cap)]).is_ok());
        let over = "a".repeat(CLIPBOARD_WRITE_TEXT_MAX_UTF16 + 1);
        assert_eq!(parse_clipboard_write_text(&[json!(over)]), Err("too-long"));
        // A character outside the BMP counts twice, as the zod length did.
        let wide = "😀".repeat(CLIPBOARD_WRITE_TEXT_MAX_UTF16 / 2 + 1);
        assert_eq!(parse_clipboard_write_text(&[json!(wide)]), Err("too-long"));
    }

    #[test]
    fn a_valid_clipboard_write_reaches_the_host_as_clipboard_write() {
        let host = FakeApp::answering(Ok(Value::Null));
        let dyn_host: Arc<dyn NativeHost> = host.clone();
        assert_eq!(
            run_clipboard_write_text(&dyn_host, "pasted".to_string()),
            Ok(())
        );
        assert_eq!(
            host.calls(),
            vec![(AppOp::ClipboardWrite, vec![json!("pasted")])]
        );
    }

    #[test]
    fn a_failed_clipboard_write_is_one_fixed_error_that_never_holds_the_text() {
        let secret = "SENTINEL-clipboard-text-4c1d";
        let host = FakeApp::answering(Err(format!("plugin failed on {secret}")));
        let dyn_host: Arc<dyn NativeHost> = host;
        let err = run_clipboard_write_text(&dyn_host, secret.to_string()).unwrap_err();
        assert_eq!(err, "clipboardWriteText: the write failed");
        assert!(!err.contains(secret));
    }

    // ---- getMaxCpus ----

    #[test]
    fn get_max_cpus_answers_a_positive_integer() {
        let answer = get_max_cpus_now(&[]).unwrap();
        assert!(answer.as_u64().is_some_and(|n| n >= 1), "{answer}");
    }

    #[test]
    fn get_max_cpus_falls_back_to_one_when_the_os_cannot_say() {
        assert_eq!(max_cpus_of(Err(io::Error::other("no"))), 1);
        assert_eq!(max_cpus_of(Ok(std::num::NonZeroUsize::new(8).unwrap())), 8);
    }

    #[test]
    fn get_max_cpus_refuses_any_argument() {
        let err = get_max_cpus_now(&[json!(1)]).unwrap_err();
        assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
    }

    // ---- getAppManagementStatus: one test per appManagement.test.ts case ----

    const BIN: &str = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin";
    const PROBE: &str = "/Applications/CrossOver.app/Contents/.gamelib-appmgmt-probe";

    /// What the probe was asked to touch, and what it logged.
    #[derive(Default)]
    struct Touched {
        written: Mutex<Vec<String>>,
        unlinked: Mutex<Vec<String>>,
        logs: Mutex<Vec<(Level, String)>>,
    }

    fn probe(
        is_macos: bool,
        bin_dir: Option<&str>,
        write: io::Result<()>,
        unlink: io::Result<()>,
    ) -> (AppManagementStatus, Touched) {
        let touched = Touched::default();
        let status = app_management_status_over(
            is_macos,
            || bin_dir.map(str::to_string),
            |path| {
                touched
                    .written
                    .lock()
                    .unwrap()
                    .push(path.to_string_lossy().into_owned());
                write
            },
            |path| {
                touched
                    .unlinked
                    .lock()
                    .unwrap()
                    .push(path.to_string_lossy().into_owned());
                unlink
            },
            |level, line| touched.logs.lock().unwrap().push((level, line.to_string())),
        );
        (status, touched)
    }

    fn os_error(code: i32) -> io::Error {
        io::Error::from_raw_os_error(code)
    }

    #[test]
    fn app_management_status_is_not_needed_off_macos_with_no_write() {
        let (status, touched) = probe(false, Some(BIN), Ok(()), Ok(()));
        assert_eq!(status, AppManagementStatus::NotNeeded);
        assert!(touched.written.lock().unwrap().is_empty());
    }

    #[test]
    fn app_management_status_does_not_look_for_crossover_off_macos() {
        let looked = AtomicBool::new(false);
        let status = app_management_status_over(
            false,
            || {
                looked.store(true, Ordering::SeqCst);
                Some(BIN.to_string())
            },
            |_| Ok(()),
            |_| Ok(()),
            |_, _| {},
        );
        assert_eq!(status, AppManagementStatus::NotNeeded);
        assert!(!looked.load(Ordering::SeqCst));
    }

    #[test]
    fn app_management_status_is_not_needed_on_macos_without_crossover() {
        let (status, touched) = probe(true, None, Ok(()), Ok(()));
        assert_eq!(status, AppManagementStatus::NotNeeded);
        assert!(touched.written.lock().unwrap().is_empty());
    }

    #[test]
    fn app_management_status_is_granted_at_the_exact_probe_path() {
        let (status, touched) = probe(true, Some(BIN), Ok(()), Ok(()));
        assert_eq!(status, AppManagementStatus::Granted);
        assert_eq!(*touched.written.lock().unwrap(), vec![PROBE.to_string()]);
        assert_eq!(*touched.unlinked.lock().unwrap(), vec![PROBE.to_string()]);
    }

    #[test]
    fn app_management_status_is_denied_for_an_eperm_write_and_never_unlinks() {
        let (status, touched) = probe(true, Some(BIN), Err(os_error(1)), Ok(()));
        assert_eq!(status, AppManagementStatus::Denied);
        assert!(touched.unlinked.lock().unwrap().is_empty());
    }

    #[test]
    fn app_management_status_is_unknown_for_any_other_write_error_and_never_unlinks() {
        // EACCES is POSIX ownership (a root-owned bundle), not the App Management gate.
        for code in [13, 2, 30, 5] {
            let (status, touched) = probe(true, Some(BIN), Err(os_error(code)), Ok(()));
            assert_eq!(status, AppManagementStatus::Unknown, "code {code}");
            assert!(touched.unlinked.lock().unwrap().is_empty());
        }
        let no_code = io::Error::other("no code");
        let (status, _) = probe(true, Some(BIN), Err(no_code), Ok(()));
        assert_eq!(status, AppManagementStatus::Unknown);
    }

    #[test]
    fn app_management_status_is_still_granted_when_the_probe_cannot_be_removed() {
        let (status, touched) = probe(true, Some(BIN), Ok(()), Err(os_error(1)));
        assert_eq!(status, AppManagementStatus::Granted);
        let logs = touched.logs.lock().unwrap();
        assert!(
            logs.iter().any(|(level, _)| *level == Level::Warning),
            "{logs:?}"
        );
    }

    #[test]
    fn app_management_logs_carry_the_error_code_word_and_never_a_path() {
        let (_, denied) = probe(true, Some(BIN), Err(os_error(1)), Ok(()));
        let (_, failed_unlink) = probe(true, Some(BIN), Ok(()), Err(os_error(13)));
        let lines: Vec<String> = denied
            .logs
            .lock()
            .unwrap()
            .iter()
            .chain(failed_unlink.logs.lock().unwrap().iter())
            .map(|(_, line)| line.clone())
            .collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("code EPERM") && lines[0].contains("denied"));
        assert!(lines[1].contains("code EACCES"));
        for line in &lines {
            assert!(
                !line.contains("CrossOver") && !line.contains(".gamelib"),
                "{line}"
            );
        }
    }

    #[test]
    fn the_probe_directory_is_the_bundles_contents_and_stops_at_the_root() {
        assert_eq!(
            probe_directory(BIN),
            PathBuf::from("/Applications/CrossOver.app/Contents")
        );
        assert_eq!(probe_directory("/a"), PathBuf::from("/"));
    }

    // ---- openAppManagementSettings ----

    /// A host that reports every URL it is asked to open.
    struct OpenerHost(std::sync::mpsc::Sender<String>);

    impl NativeHost for OpenerHost {
        fn open_url(&self, url: String) {
            let _ = self.0.send(url);
        }
        fn reveal_path(&self, _path: String) {}
    }

    #[test]
    fn open_app_management_settings_hands_exactly_the_fixed_url_to_the_host_on_macos() {
        let (tx, rx) = std::sync::mpsc::channel();
        let host: Arc<dyn NativeHost> = Arc::new(OpenerHost(tx));
        assert_eq!(open_app_management_settings_for(&host, true), Ok(()));
        let url = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(
            url,
            "x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles"
        );
        assert_eq!(url, APP_MANAGEMENT_SETTINGS_URL);
    }

    #[test]
    fn open_app_management_settings_records_nothing_off_macos() {
        let (tx, rx) = std::sync::mpsc::channel();
        let host: Arc<dyn NativeHost> = Arc::new(OpenerHost(tx));
        assert_eq!(open_app_management_settings_for(&host, false), Ok(()));
        assert!(rx
            .recv_timeout(std::time::Duration::from_millis(150))
            .is_err());
    }

    #[test]
    fn open_app_management_settings_takes_no_argument() {
        assert_eq!(
            parse_open_app_management_settings(&[]),
            Ok(SendPayload::OpenAppManagementSettings)
        );
        for args in [
            vec![json!("x")],
            vec![Value::Null],
            vec![json!(1), json!(2)],
        ] {
            assert!(
                parse_open_app_management_settings(&args).is_err(),
                "{args:?}"
            );
        }
    }

    // ---- the fixed pages ----

    #[test]
    fn the_kofi_page_is_the_exact_url_the_ts_constant_named() {
        assert_eq!(KOFI_PAGE_URL, "https://ko-fi.com/gamelib");
        assert_eq!(FixedPage::Kofi.url(), KOFI_PAGE_URL);
    }

    #[test]
    fn open_kofi_page_hands_exactly_its_url_to_the_host() {
        let (tx, rx) = std::sync::mpsc::channel();
        let host: Arc<dyn NativeHost> = Arc::new(OpenerHost(tx));
        assert_eq!(run_open_fixed_page(&host, FixedPage::Kofi), Ok(()));
        let url = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(url, "https://ko-fi.com/gamelib");
    }

    #[test]
    fn open_kofi_page_takes_no_argument() {
        assert_eq!(
            parse_open_kofi_page(&[]),
            Ok(SendPayload::OpenFixedPage(FixedPage::Kofi))
        );
        for args in [
            vec![json!("https://evil.example")],
            vec![Value::Null],
            vec![json!(1), json!(2)],
        ] {
            assert!(parse_open_kofi_page(&args).is_err(), "{args:?}");
        }
    }
}
