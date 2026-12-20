//! Handlers the Rust native router serves (Phase 83, D-01). One pure function per channel; the
//! router in `native_router.rs` is glue only.
//!
//! D-07: the Rust positional args type is the schema authority for a native channel. Its shape is
//! described, and its accept/reject vectors are pinned, in
//! `src/common/types/ipc/nativeChannels.json`.

use crate::downloads_host::resolve_cancel_folder;
use crate::gog_native::{check_save_locations, check_text, SaveLocationPaths};
use crate::launch_dispatch::{launch_ctx, runner_host};
use crate::legendary_dispatch::{legendary_ctx, wait_for_mirror_frames};
use crate::native_router::{invalid_args, NativeCtx, NativeFuture, NativeHost, SendPayload};
use crate::relay_commands::open_external_scheme_check;
use crate::{gog_dispatch, shortcuts_dispatch};
use gamelib_launch::move_install::{walk_size, TREE_SIZE_ENTRY_CAP};
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

/// The app version the shell was built as. The shell, `package.json` and `tauri.conf.json` agree
/// on it (plan 83-05 adds the parity gate), so this is what the renderer's About screen shows.
pub(crate) fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Positional args of `getHeroicVersion`: none. A zero-field tuple struct reads only the empty
/// array, so any extra element is rejected by length before the handler body runs.
#[derive(serde::Deserialize)]
struct GetHeroicVersionArgs();

/// `getHeroicVersion` (invoke): answers the app version from the compiled-in crate version.
pub(crate) fn get_heroic_version(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(std::future::ready(get_heroic_version_now(&args)))
}

/// The synchronous body of `getHeroicVersion`: nothing in it waits.
fn get_heroic_version_now(args: &[Value]) -> Result<Value, String> {
    serde_json::from_value::<GetHeroicVersionArgs>(Value::Array(args.to_vec()))
        .map_err(|_| invalid_args("getHeroicVersion", &["(args)"], &["too_big"]))?;
    Ok(Value::String(app_version().to_string()))
}

/// The longest `openExternalUrl` argument, in UTF-16 code units. The sidecar's zod `.max(8192)`
/// counted string length, which is UTF-16 code units, so the cap is measured the same way here:
/// a character outside the BMP counts twice.
pub(crate) const OPEN_EXTERNAL_URL_MAX_UTF16: usize = 8192;

/// Positional args of `openExternalUrl`: exactly one string. A one-element tuple reads only a
/// one-element array, so a missing or extra element, and a non-string, are rejected by serde. It
/// is a real tuple and not a one-field tuple struct: serde treats that as a newtype struct and
/// would hand it the whole array.
type OpenExternalUrlArgs = (String,);

/// Validate the args of an `openExternalUrl` send (the Phase 72 trust boundary, now in Rust).
///
/// The URL is renderer-controlled, so it must pass all of: the one-string shape, the 8192
/// UTF-16 cap, `url::Url::parse` (WHATWG `URL.canParse` parity, D-18) and the scheme allow-list in
/// [`open_external_scheme_check`]. The `Err` is a fixed category literal and never the URL: this
/// string can reach a log a user attaches to a public bug report (T-83-19).
pub(crate) fn parse_open_external_url(args: &[Value]) -> Result<SendPayload, &'static str> {
    let (url,) = serde_json::from_value::<OpenExternalUrlArgs>(Value::Array(args.to_vec()))
        .map_err(|_| "bad-args")?;
    if url.encode_utf16().count() > OPEN_EXTERNAL_URL_MAX_UTF16 {
        return Err("too-long");
    }
    if url::Url::parse(&url).is_err() {
        return Err("unparseable");
    }
    if open_external_scheme_check(&url).is_err() {
        return Err("scheme");
    }
    Ok(SendPayload::Url(url))
}

/// `openExternalUrl` (send): hand a validated URL to the host's opener on a short-lived thread and
/// return at once. On Windows `open_url` blocks while the OS shows a dialog (D-UAT-19), so calling
/// it on the slice worker would stall every later send behind it (Pitfall 3).
pub(crate) fn open_external_url(host: &Arc<dyn NativeHost>, url: String) -> Result<(), String> {
    let host = Arc::clone(host);
    thread::Builder::new()
        .name("native-open-url".to_string())
        .spawn(move || host.open_url(url))
        .map(|_| ())
        .map_err(|_| "could not start the opener thread".to_string())
}

/// The once-per-boot line (D-53) the first `getDefaultSavePath` answer logs: the channel name and nothing the answer holds (T-92.3-34).
const GET_DEFAULT_SAVE_PATH_NOTE: &str = "getDefaultSavePath answered on the native path";

/// Whether `getDefaultSavePath` has logged its [`GET_DEFAULT_SAVE_PATH_NOTE`] line in this process.
static GET_DEFAULT_SAVE_PATH_NOTED: AtomicBool = AtomicBool::new(false);

/// The longest app name a `getDefaultSavePath` call may carry, in UTF-16 units (the renderer's `nonEmptyString()`).
const SAVE_PATH_TEXT_MAX_UTF16: usize = 4096;

/// What `getDefaultSavePath` answers a runner with no save-path question: the empty text, as the sidecar answered.
const NO_DEFAULT_SAVE_PATH: &str = "";

/// The runners a `getDefaultSavePath` call may name (the renderer's `runnerArg()`).
const SAVE_PATH_RUNNERS: [&str; 5] = ["legendary", "gog", "sideload", "nile", "steam"];

/// `getDefaultSavePath`'s third argument is the list of locations the game already has, the fourth path of a rejection.
const DEFAULT_SAVE_PATH_LOCATIONS: SaveLocationPaths = SaveLocationPaths {
    list: "2",
    location: "2",
    name: "2.name",
    path: "2.location",
};

/// What a `getDefaultSavePath` call asks for, after validation.
struct DefaultSavePathRequest {
    app_name: String,
    runner: &'static str,
    already_defined: Vec<Value>,
}

/// The arguments of `getDefaultSavePath`, `[appName, runner, alreadyDefined]`, as `z.tuple([nonEmptyString(), runnerArg(), gogSaveLocations])`
/// checked them: a non-empty name of at most 4096 UTF-16 units, one of the five runners, and a list of at most 1024 strict
/// `{ name, location }` objects. A rejection is the fixed invalid-args marker naming the argument's path and the zod code, never the value.
fn parse_default_save_path(args: &[Value]) -> Result<DefaultSavePathRequest, String> {
    let channel = "getDefaultSavePath";
    let [app_name, runner, already_defined] = args else {
        return Err(if args.len() > 3 {
            invalid_args(channel, &["(args)"], &["too_big"])
        } else {
            invalid_args(channel, &["(args)"], &["invalid_type"])
        });
    };
    let app_name = check_text(channel, "0", app_name, 1, SAVE_PATH_TEXT_MAX_UTF16)?;
    let Value::String(runner) = runner else {
        return Err(invalid_args(channel, &["1"], &["invalid_type"]));
    };
    let Some(runner) = SAVE_PATH_RUNNERS
        .iter()
        .copied()
        .find(|known| known == runner)
    else {
        return Err(invalid_args(channel, &["1"], &["invalid_value"]));
    };
    let already_defined =
        check_save_locations(channel, already_defined, &DEFAULT_SAVE_PATH_LOCATIONS)?;
    Ok(DefaultSavePathRequest {
        app_name: app_name.to_string(),
        runner,
        already_defined: already_defined.to_vec(),
    })
}

/// The Documents folder on a unix host, as the TS `resolveKnownFolder('documents')` resolved it: macOS `<home>/Documents`; Linux the
/// exported `XDG_DOCUMENTS_DIR`, else the one `user-dirs.dirs` names (under `XDG_CONFIG_HOME` or `<home>/.config`, read only when the
/// variable is unset), else `<home>/Documents`.
fn unix_documents_dir(
    linux: bool,
    home: &Path,
    exported: Option<String>,
    config_home: Option<String>,
    read_file: impl Fn(&Path) -> Option<String>,
) -> PathBuf {
    let fallback = home.join("Documents");
    if !linux {
        return fallback;
    }
    if exported.as_deref().is_some_and(|dir| !dir.is_empty()) {
        return gamelib_shortcuts::paths::linux_documents_dir(exported.as_deref(), None, home)
            .unwrap_or(fallback);
    }
    let config_home = match config_home.filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => home.join(".config"),
    };
    let content = read_file(&config_home.join("user-dirs.dirs"));
    gamelib_shortcuts::paths::linux_documents_dir(None, content.as_deref(), home)
        .unwrap_or(fallback)
}

/// The user's real Documents folder, read by the shell and never taken from the renderer (T-92.3-33): `None` when it cannot be read, in
/// which case the GOG op leaves out the locations that need it (T-92.1-35). Windows reads the `User Shell Folders` registry key (`Personal`,
/// often redirected to OneDrive) and guesses nothing; elsewhere it is [`unix_documents_dir`].
#[cfg(not(windows))]
async fn documents_folder() -> Option<String> {
    let home = shortcuts_dispatch::user_home()?;
    let dir = unix_documents_dir(
        cfg!(target_os = "linux"),
        &home,
        std::env::var("XDG_DOCUMENTS_DIR").ok(),
        std::env::var("XDG_CONFIG_HOME").ok(),
        |path| std::fs::read_to_string(path).ok(),
    );
    Some(dir.to_string_lossy().into_owned())
}

/// [`documents_folder`] on Windows: the registry's `Personal` value, `%VAR%` expanded only for a `REG_EXPAND_SZ` value, no guess.
#[cfg(windows)]
async fn documents_folder() -> Option<String> {
    use gamelib_shortcuts::registry::{
        read_windows_shell_folder_from, Win32ShellFolders, WindowsShellFolder,
    };
    let env: Vec<(String, String)> = std::env::vars_os()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .collect();
    read_windows_shell_folder_from(
        Some(&Win32ShellFolders),
        None,
        WindowsShellFolder::Personal,
        &env,
    )
    .await
    .ok()
    .map(|dir| dir.to_string_lossy().into_owned())
}

/// The legendary answer of `getDefaultSavePath`: the crate's `legendary_default_save_path` for the title, the runner host appended by the
/// shell. The op changes the library (it refreshes the installed set), so the reply waits, bounded, for the mirror writer to hand its
/// frames over, as the `rustInvoke` arm did. `<op>:not-ready` before the context is installed.
fn legendary_default_save_path(app_name: String) -> NativeFuture {
    Box::pin(async move {
        let op = "legendary_default_save_path";
        let ctx = legendary_ctx()
            .cloned()
            .ok_or_else(|| [op, ":not-ready"].concat())?;
        let answer =
            gamelib_legendary::dispatch(op, &[json!({ "appName": app_name }), runner_host()], &ctx)
                .await;
        let waiting = Arc::clone(&ctx);
        // The wait blocks on a condition variable: never on the async runtime.
        drop(
            tauri::async_runtime::spawn_blocking(move || wait_for_mirror_frames(&waiting, op))
                .await,
        );
        answer
    })
}

/// The GOG answer of `getDefaultSavePath`: the crate's `gog_default_save_paths` over `[{ appName, alreadyDefined, documents }, host]`.
/// `<op>:not-ready` before the context is installed.
fn gog_default_save_paths(call: Value) -> NativeFuture {
    Box::pin(async move {
        let op = "gog_default_save_paths";
        let ctx = gog_dispatch::gog_ctx()
            .cloned()
            .ok_or_else(|| [op, ":not-ready"].concat())?;
        gamelib_gog::dispatch(op, &[call, runner_host()], &ctx).await
    })
}

/// The body of the native `getDefaultSavePath` handler: legendary answers the save path the crate computes (a reply that is not text is the
/// fixed `legendary_default_save_path:bad-reply`), GOG answers the crate's locations over the Documents folder the shell reads itself, and
/// every other runner answers `''`. The arguments are validated first, so a bad call is rejected the same way whatever is installed.
/// `legendary`, `gog` and `documents` are the three things the answer reaches, injected so a test can hand stubs; `noted` and `note` are the
/// D-53 once-per-boot line, written only for a successful answer.
async fn default_save_path_over<L, G, GF, D, DF>(
    legendary: L,
    gog: G,
    documents: D,
    noted: &AtomicBool,
    note: impl FnOnce(),
    args: Vec<Value>,
) -> Result<Value, String>
where
    L: FnOnce(String) -> NativeFuture,
    G: FnOnce(Value) -> GF,
    GF: Future<Output = Result<Value, String>>,
    D: FnOnce() -> DF,
    DF: Future<Output = Option<String>>,
{
    let request = parse_default_save_path(&args)?;
    let answer = match request.runner {
        "legendary" => match legendary(request.app_name).await? {
            reply @ Value::String(_) => reply,
            _ => return Err("legendary_default_save_path:bad-reply".to_string()),
        },
        "gog" => {
            let documents = documents().await;
            gog(json!({
                "appName": request.app_name,
                "alreadyDefined": request.already_defined,
                "documents": documents,
            }))
            .await?
        }
        _ => Value::String(NO_DEFAULT_SAVE_PATH.to_string()),
    };
    if !noted.swap(true, Ordering::SeqCst) {
        note();
    }
    Ok(answer)
}

/// The native `getDefaultSavePath` handler (slice `app-shell`, 92.3-11): the save-sync dialog's default save location for a title.
pub(crate) fn get_default_save_path(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        default_save_path_over(
            legendary_default_save_path,
            gog_default_save_paths,
            documents_folder,
            &GET_DEFAULT_SAVE_PATH_NOTED,
            || {
                if let Some(launch) = launch_ctx() {
                    launch.log_sink.general(
                        Prefix::General,
                        Level::Info,
                        GET_DEFAULT_SAVE_PATH_NOTE,
                    );
                }
            },
            args,
        )
        .await
    })
}

/// The longest `getInstallFolderSize` argument, in UTF-16 code units.
const INSTALL_FOLDER_TEXT_MAX_UTF16: usize = 4096;

/// The arguments of `getInstallFolderSize`, `[installPath, folderName]`: two non-empty strings of at most
/// [`INSTALL_FOLDER_TEXT_MAX_UTF16`] units. A rejection is the fixed invalid-args marker, never the value.
fn parse_install_folder_size(args: &[Value]) -> Result<(String, String), String> {
    let channel = "getInstallFolderSize";
    let [install_path, folder_name] = args else {
        return Err(if args.len() > 2 {
            invalid_args(channel, &["(args)"], &["too_big"])
        } else {
            invalid_args(channel, &["(args)"], &["invalid_type"])
        });
    };
    let max = INSTALL_FOLDER_TEXT_MAX_UTF16;
    let install_path = check_text(channel, "0", install_path, 1, max)?;
    let folder_name = check_text(channel, "1", folder_name, 1, max)?;
    Ok((install_path.to_string(), folder_name.to_string()))
}

/// Stops the folder walk when the invoke future that started it is dropped.
struct CancelWalkOnDrop(Arc<AtomicBool>);

impl Drop for CancelWalkOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// The native `getInstallFolderSize` handler (slice `app-shell`): the install dialog's "Installed" figure, the bytes in the
/// folder the cancel dialog's "Delete Files" removes. Null for a refused path, a folder that is missing or is not a real
/// directory (a symlinked one is not followed), or one that cannot be walked; a refusal is not logged, as the warning names
/// the path. The walk is read-only, bounded and nothing waits on it at exit, so it takes no shutdown `Registrant`.
pub(crate) fn get_install_folder_size(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (install_path, folder_name) = parse_install_folder_size(&args)?;
        // An empty default install path makes the literal `default` refuse: the dialog sends a real path.
        let Ok(target) = resolve_cancel_folder(&install_path, &folder_name, "") else {
            return Ok(Value::Null);
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let _stop = CancelWalkOnDrop(Arc::clone(&cancel));
        let bytes = tauri::async_runtime::spawn_blocking(move || {
            let root = std::fs::symlink_metadata(&target.folder).ok()?;
            if !root.is_dir() {
                return None;
            }
            walk_size(&target.folder, TREE_SIZE_ENTRY_CAP, &cancel)
        })
        .await
        .ok()
        .flatten();
        Ok(bytes.map_or(Value::Null, |bytes| json!(bytes)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_testutil::FakeHome;
    use serde_json::json;

    /// The cases the sidecar's `assertOpenableExternalUrl` test also reads.
    const POLICY_CASES: &str = include_str!("../../src/common/__fixtures__/openPolicyCases.json");

    fn parse(url: &str) -> Result<String, &'static str> {
        match parse_open_external_url(&[json!(url)])? {
            SendPayload::Url(url) => Ok(url),
            other => panic!("openExternalUrl produced {other:?}"),
        }
    }

    /// `https://example.com/` plus `a`s up to `units` UTF-16 code units.
    fn url_of_units(units: usize) -> String {
        let base = "https://example.com/";
        format!("{base}{}", "a".repeat(units - base.len()))
    }

    #[test]
    fn every_open_policy_url_case_gets_the_sidecars_verdict() {
        let cases: Value = serde_json::from_str(POLICY_CASES).expect("cases parse");
        let cases = cases["urlCases"].as_array().expect("urlCases array");
        assert!(
            cases.len() >= 10,
            "the shared cases were read: {}",
            cases.len()
        );
        for case in cases {
            let input = case["input"].as_str().expect("input is a string");
            match case["expect"].as_str().expect("expect is a string") {
                "allow" => assert!(parse(input).is_ok(), "{input} must be allowed"),
                "reject" => assert!(parse(input).is_err(), "{input} must be rejected"),
                other => panic!("unknown expectation {other}"),
            }
        }
    }

    #[test]
    fn an_https_url_of_exactly_8192_utf16_units_passes_and_8193_fails() {
        assert_eq!(parse(&url_of_units(8192)).map(|u| u.len()), Ok(8192));
        assert_eq!(parse(&url_of_units(8193)), Err("too-long"));
    }

    #[test]
    fn the_cap_counts_utf16_units_not_bytes_or_chars() {
        // 5000 two-byte, one-unit characters: 10_020 bytes but 5_020 units, so it passes.
        let two_byte = format!("https://example.com/{}", "\u{e9}".repeat(5000));
        assert!(two_byte.len() > OPEN_EXTERNAL_URL_MAX_UTF16);
        assert!(parse(&two_byte).is_ok());
        // An astral character is one `char` but two units: 4086 of them plus the 20-unit base is
        // exactly 8192 units and passes; one more is 8194 and fails.
        let astral = |n: usize| format!("https://example.com/{}", "\u{1f600}".repeat(n));
        assert!(parse(&astral(4086)).is_ok());
        assert_eq!(parse(&astral(4087)), Err("too-long"));
    }

    #[test]
    fn a_surrogate_pair_spanning_units_8192_and_8193_is_rejected() {
        // 8191 ASCII units, then one astral character: its two units are 8192 and 8193.
        let url = format!("{}\u{1f600}", url_of_units(8191));
        assert_eq!(url.encode_utf16().count(), 8193);
        assert_eq!(parse(&url), Err("too-long"));
    }

    #[test]
    fn shapes_that_url_can_parse_rejects_are_unparseable() {
        // Recorded against `URL.canParse` (Node 24): `https://` false, `http://exa mple.com` false,
        // `https:` false. A divergence in the url crate shows up here.
        assert_eq!(parse("https://"), Err("unparseable"));
        assert_eq!(parse("http://exa mple.com"), Err("unparseable"));
        assert_eq!(parse("https:"), Err("unparseable"));
    }

    #[test]
    fn shapes_that_url_can_parse_accepts_are_accepted() {
        // `URL.canParse` true for each: opaque-path and single-slash forms.
        assert_eq!(parse("mailto:").as_deref(), Ok("mailto:"));
        assert_eq!(parse("tel:+15551234").as_deref(), Ok("tel:+15551234"));
        assert_eq!(parse("https:/x").as_deref(), Ok("https:/x"));
    }

    #[test]
    fn empty_and_non_string_and_wrong_arity_args_are_bad_args_or_unparseable() {
        assert_eq!(parse_open_external_url(&[]), Err("bad-args"));
        assert_eq!(parse_open_external_url(&[Value::Null]), Err("bad-args"));
        assert_eq!(parse_open_external_url(&[json!(7)]), Err("bad-args"));
        assert_eq!(
            parse_open_external_url(&[json!("https://a"), json!("extra")]),
            Err("bad-args")
        );
        assert!(parse("").is_err());
    }

    #[test]
    fn the_error_is_a_fixed_category_and_never_the_url() {
        let secret = "https://SENTINEL-token-9f3a@exa mple.com/?k=SENTINEL-token-9f3a";
        let err = parse(secret).unwrap_err();
        assert!(!err.contains("SENTINEL"), "url leaked into {err}");
        assert!(["bad-args", "too-long", "unparseable", "scheme"].contains(&err));
    }

    // ---- getDefaultSavePath (92.3-11) ---------------------------------------------------------------------------

    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;

    use crate::ipc_contract::IPC_INVALID_ARGS_MARKER;

    /// What a `getDefaultSavePath` test run reached: the legendary app names, the GOG calls and how many times each seam ran.
    #[derive(Default)]
    struct Reached {
        legendary: Mutex<Vec<String>>,
        gog: Mutex<Vec<Value>>,
        documents_reads: AtomicUsize,
        notes: AtomicUsize,
    }

    /// Drives [`default_save_path_over`] over stubs: `legendary` and `gog` answer what they are given, `documents` answers the
    /// given folder, and every seam the call reaches is recorded in `reached`.
    fn save_path_run(
        reached: &Arc<Reached>,
        noted: &AtomicBool,
        legendary_reply: Result<Value, String>,
        gog_reply: Result<Value, String>,
        documents: Option<&str>,
        args: Vec<Value>,
    ) -> Result<Value, String> {
        let documents = documents.map(str::to_string);
        let on_legendary = Arc::clone(reached);
        let on_gog = Arc::clone(reached);
        let on_documents = Arc::clone(reached);
        let on_note = Arc::clone(reached);
        tauri::async_runtime::block_on(default_save_path_over(
            move |app: String| -> NativeFuture {
                on_legendary.legendary.lock().unwrap().push(app);
                Box::pin(std::future::ready(legendary_reply))
            },
            move |call: Value| {
                on_gog.gog.lock().unwrap().push(call);
                std::future::ready(gog_reply)
            },
            move || {
                on_documents.documents_reads.fetch_add(1, Ordering::SeqCst);
                std::future::ready(documents)
            },
            noted,
            move || {
                on_note.notes.fetch_add(1, Ordering::SeqCst);
            },
            args,
        ))
    }

    fn save_path_ok(
        reached: &Arc<Reached>,
        noted: &AtomicBool,
        runner: &str,
        already: Value,
    ) -> Result<Value, String> {
        save_path_run(
            reached,
            noted,
            Ok(json!("/saves/epic")),
            Ok(json!([{ "name": "Saves", "location": "/g/saves" }])),
            Some("/docs"),
            vec![json!("1207658924"), json!(runner), already],
        )
    }

    #[test]
    fn native_save_path_answers_the_empty_text_for_nile_sideload_and_steam_and_reaches_nothing() {
        let reached = Arc::new(Reached::default());
        let noted = AtomicBool::new(false);
        for runner in ["nile", "sideload", "steam"] {
            assert_eq!(
                save_path_ok(&reached, &noted, runner, json!([])),
                Ok(json!("")),
                "{runner}"
            );
        }
        assert!(reached.legendary.lock().unwrap().is_empty());
        assert!(reached.gog.lock().unwrap().is_empty());
        assert_eq!(reached.documents_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn native_save_path_legendary_answers_the_ops_text_and_a_reply_that_is_not_text_is_the_fixed_bad_reply(
    ) {
        let reached = Arc::new(Reached::default());
        let noted = AtomicBool::new(false);
        assert_eq!(
            save_path_ok(&reached, &noted, "legendary", json!([])),
            Ok(json!("/saves/epic"))
        );
        assert_eq!(*reached.legendary.lock().unwrap(), ["1207658924"]);
        // The GOG op and the Documents folder are not touched for an Epic title.
        assert!(reached.gog.lock().unwrap().is_empty());
        assert_eq!(reached.documents_reads.load(Ordering::SeqCst), 0);
        for reply in [json!(null), json!(["x"]), json!({ "a": 1 }), json!(7)] {
            let other = AtomicBool::new(false);
            let err = save_path_run(
                &reached,
                &other,
                Ok(reply),
                Ok(json!([])),
                None,
                vec![json!("a"), json!("legendary"), json!([])],
            )
            .unwrap_err();
            assert_eq!(err, "legendary_default_save_path:bad-reply");
            assert!(
                !other.load(Ordering::SeqCst),
                "a failed answer is not noted"
            );
        }
    }

    #[test]
    fn native_save_path_gog_sends_the_name_the_defined_locations_and_the_documents_folder_the_shell_read(
    ) {
        let reached = Arc::new(Reached::default());
        let noted = AtomicBool::new(false);
        let defined = json!([{ "name": "Already", "location": "/g/already" }]);
        assert_eq!(
            save_path_ok(&reached, &noted, "gog", defined.clone()),
            Ok(json!([{ "name": "Saves", "location": "/g/saves" }]))
        );
        assert_eq!(
            *reached.gog.lock().unwrap(),
            [json!({
                "appName": "1207658924",
                "alreadyDefined": defined,
                "documents": "/docs",
            })]
        );
        assert_eq!(reached.documents_reads.load(Ordering::SeqCst), 1);
        assert!(reached.legendary.lock().unwrap().is_empty());
        // A Documents folder the shell could not read goes down as `null`, so the crate leaves out the locations that need it.
        let unread = save_path_run(
            &reached,
            &AtomicBool::new(false),
            Ok(json!("")),
            Ok(json!([])),
            None,
            vec![json!("a"), json!("gog"), json!([])],
        );
        assert_eq!(unread, Ok(json!([])));
        assert_eq!(reached.gog.lock().unwrap()[1]["documents"], Value::Null);
        // A failure the op reports is the caller's rejection, and is not noted.
        let failed = AtomicBool::new(false);
        let err = save_path_run(
            &reached,
            &failed,
            Ok(json!("")),
            Err("gog_default_save_paths:not-ready".to_string()),
            None,
            vec![json!("a"), json!("gog"), json!([])],
        )
        .unwrap_err();
        assert_eq!(err, "gog_default_save_paths:not-ready");
        assert!(!failed.load(Ordering::SeqCst));
    }

    #[test]
    fn native_save_path_logs_the_native_path_line_once_per_boot() {
        let reached = Arc::new(Reached::default());
        let noted = AtomicBool::new(false);
        for runner in ["steam", "legendary", "gog", "nile"] {
            save_path_ok(&reached, &noted, runner, json!([])).unwrap();
        }
        assert_eq!(reached.notes.load(Ordering::SeqCst), 1);
        assert!(GET_DEFAULT_SAVE_PATH_NOTE.ends_with("answered on the native path"));
        assert!(!GET_DEFAULT_SAVE_PATH_NOTE.contains("1207658924"));
    }

    #[test]
    fn native_save_path_validates_first_reaches_nothing_and_never_echoes_a_value() {
        let secret = "SENTINEL-save-secret-7c1d";
        let location = |name: &str, location: &str| json!([{ "name": name, "location": location }]);
        let cases: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!("a")],
            vec![json!("a"), json!("gog")],
            vec![json!(secret), json!("gog"), json!([]), json!("extra")],
            vec![json!(""), json!("gog"), json!([])],
            vec![json!(1), json!("gog"), json!([])],
            vec![json!("x".repeat(4097)), json!("gog"), json!([])],
            vec![json!(secret), json!("epic"), json!([])],
            vec![json!(secret), json!(1), json!([])],
            vec![json!("a"), json!("gog"), json!(secret)],
            vec![json!("a"), json!("gog"), Value::Null],
            vec![json!("a"), json!("gog"), json!([secret])],
            vec![json!("a"), json!("gog"), json!([{ "name": secret }])],
            vec![json!("a"), json!("gog"), json!([{ "location": secret }])],
            vec![
                json!("a"),
                json!("gog"),
                location(secret, &"p".repeat(4097)),
            ],
            vec![
                json!("a"),
                json!("gog"),
                location("n", &format!("/p\0{secret}")),
            ],
            vec![
                json!("a"),
                json!("gog"),
                json!([{ "name": "n", "location": "/p", "extra": secret }]),
            ],
            vec![
                json!("a"),
                json!("gog"),
                json!(vec![json!({ "name": "n", "location": "/p" }); 1025]),
            ],
        ];
        for args in cases {
            let reached = Arc::new(Reached::default());
            let noted = AtomicBool::new(false);
            let err = save_path_run(
                &reached,
                &noted,
                Ok(json!("")),
                Ok(json!([])),
                Some("/docs"),
                args.clone(),
            )
            .unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{args:?}: {err}");
            assert!(!err.contains(secret), "a value leaked into {err}");
            assert!(reached.legendary.lock().unwrap().is_empty(), "{args:?}");
            assert!(reached.gog.lock().unwrap().is_empty(), "{args:?}");
            assert_eq!(
                reached.documents_reads.load(Ordering::SeqCst),
                0,
                "{args:?}"
            );
            assert!(!noted.load(Ordering::SeqCst));
        }
        // The argument paths an Epic-style caller sees are the third argument's own.
        let err = parse_default_save_path(&[
            json!("a"),
            json!("gog"),
            json!([{ "name": "n", "location": 1 }]),
        ])
        .err()
        .unwrap();
        assert!(err.contains("2.location"), "{err}");
    }

    #[test]
    fn native_save_path_accepts_the_longest_name_and_the_most_locations() {
        let name = "x".repeat(4096);
        let many = json!(vec![json!({ "name": "n", "location": "/p" }); 1024]);
        let request = parse_default_save_path(&[json!(name), json!("gog"), many]).unwrap();
        assert_eq!(request.runner, "gog");
        assert_eq!(request.app_name.len(), 4096);
        assert_eq!(request.already_defined.len(), 1024);
    }

    #[test]
    fn native_documents_folder_follows_the_known_folder_rules_of_each_unix_platform() {
        let home = Path::new("/home/u");
        let no_file = |_: &Path| None;
        // macOS: `<home>/Documents`, whatever the environment says.
        assert_eq!(
            unix_documents_dir(false, home, Some("/x".to_string()), None, no_file),
            PathBuf::from("/home/u/Documents")
        );
        // Linux: the exported variable wins and the file is not read.
        let never_read = |_: &Path| -> Option<String> { panic!("user-dirs.dirs read") };
        assert_eq!(
            unix_documents_dir(true, home, Some("/exported".to_string()), None, never_read),
            PathBuf::from("/exported")
        );
        // Linux: an empty variable counts as unset; `user-dirs.dirs` under `XDG_CONFIG_HOME` names the folder.
        let read = |path: &Path| {
            assert_eq!(path, Path::new("/cfg/user-dirs.dirs"));
            Some("XDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\n".to_string())
        };
        assert_eq!(
            unix_documents_dir(
                true,
                home,
                Some(String::new()),
                Some("/cfg".to_string()),
                read
            ),
            PathBuf::from("/home/u/Dokumente")
        );
        // Linux: `<home>/.config` when `XDG_CONFIG_HOME` is unset, and `<home>/Documents` when nothing names the folder.
        let read = |path: &Path| {
            assert_eq!(path, Path::new("/home/u/.config/user-dirs.dirs"));
            Some("XDG_DESKTOP_DIR=\"$HOME/Bureau\"\n".to_string())
        };
        assert_eq!(
            unix_documents_dir(true, home, None, None, read),
            PathBuf::from("/home/u/Documents")
        );
        assert_eq!(
            unix_documents_dir(true, home, None, None, no_file),
            PathBuf::from("/home/u/Documents")
        );
    }

    /// Drive `getInstallFolderSize` over a host that does nothing.
    fn install_size(args: &[Value]) -> Result<Value, String> {
        struct NoHost;
        impl NativeHost for NoHost {
            fn open_url(&self, _url: String) {}
            fn reveal_path(&self, _path: String) {}
        }
        let ctx = Arc::new(NativeCtx::for_tests(Arc::new(NoHost), None));
        tauri::async_runtime::block_on(get_install_folder_size(ctx, args.to_vec()))
    }

    /// `<root>/Game` holding 1000 bytes at the top and 234 in a nested folder.
    fn installed_game(root: &Path) {
        let nested = root.join("Game").join("data");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(root.join("Game").join("a.bin"), vec![0u8; 1000]).unwrap();
        std::fs::write(nested.join("b.bin"), vec![0u8; 234]).unwrap();
    }

    #[test]
    fn install_folder_size_rejects_bad_args_without_echoing_them() {
        let secret = "SENTINEL-path-9f3a";
        let long = format!("/{}", "a".repeat(4096));
        let cases: [(Vec<Value>, &str, &str); 8] = [
            (vec![], "(args)", "invalid_type"),
            (vec![json!(secret)], "(args)", "invalid_type"),
            (
                vec![json!(secret), json!("Game"), json!(secret)],
                "(args)",
                "too_big",
            ),
            (vec![json!(7), json!("Game")], "0", "invalid_type"),
            (vec![json!(secret), Value::Null], "1", "invalid_type"),
            (vec![json!(""), json!("Game")], "0", "too_small"),
            (vec![json!(secret), json!("")], "1", "too_small"),
            (vec![json!(long), json!("Game")], "0", "too_big"),
        ];
        for (args, path, code) in cases {
            let err = install_size(&args).unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
            assert!(err.contains("getInstallFolderSize"), "{err}");
            assert!(err.contains(&format!("\"{path}\"")), "{path}: {err}");
            assert!(err.contains(code), "{code}: {err}");
            assert!(!err.contains(secret), "a value leaked into {err}");
        }
        // The second argument is capped the same way, and 4096 units are still accepted.
        let err = install_size(&[json!("/x"), json!("a".repeat(4097))]).unwrap_err();
        assert!(err.contains("too_big"), "{err}");
        let longest = format!("/{}", "a".repeat(4095));
        assert_eq!(
            install_size(&[json!(longest), json!("Game")]),
            Ok(Value::Null)
        );
    }

    #[test]
    fn install_folder_size_sums_the_files_of_the_game_folder_and_its_subfolders() {
        let home = FakeHome::new("installsize");
        installed_game(home.root());
        // A sibling of the game folder is not counted.
        std::fs::write(home.root().join("other.bin"), vec![0u8; 50]).unwrap();
        assert_eq!(
            install_size(&[json!(home.root()), json!("Game")]),
            Ok(json!(1234))
        );
    }

    #[test]
    fn install_folder_size_is_zero_for_an_empty_folder() {
        let home = FakeHome::new("installsize");
        std::fs::create_dir(home.root().join("Game")).unwrap();
        assert_eq!(
            install_size(&[json!(home.root()), json!("Game")]),
            Ok(json!(0))
        );
    }

    #[test]
    fn install_folder_size_is_null_for_a_missing_folder_or_a_plain_file() {
        let home = FakeHome::new("installsize");
        assert_eq!(
            install_size(&[json!(home.root()), json!("Game")]),
            Ok(Value::Null)
        );
        std::fs::write(home.root().join("Game"), b"not a folder").unwrap();
        assert_eq!(
            install_size(&[json!(home.root()), json!("Game")]),
            Ok(Value::Null)
        );
    }

    #[test]
    fn install_folder_size_is_null_for_a_refused_path() {
        let home = FakeHome::new("installsize");
        // Real files sit where each refused spelling would lead, so null means it was refused.
        installed_game(home.root());
        let sub = home.root().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let root = home.root().to_str().unwrap();
        let sub = sub.to_str().unwrap();
        let game = home.root().join("Game");
        let refused: [(String, String); 6] = [
            ("relative/path".into(), "Game".into()),
            ("default".into(), "Game".into()),
            (sub.into(), "../Game".into()),
            (sub.into(), game.to_str().unwrap().into()),
            (format!("{root}\0"), "Game".into()),
            (root.into(), "Game\0".into()),
        ];
        for (path, name) in refused {
            assert_eq!(
                install_size(&[json!(path), json!(name)]),
                Ok(Value::Null),
                "{path:?} {name:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn install_folder_size_does_not_follow_a_symlinked_game_folder() {
        let home = FakeHome::new("installsize");
        installed_game(home.root());
        let linked = home.root().join("linked");
        std::fs::create_dir(&linked).unwrap();
        std::os::unix::fs::symlink(home.root().join("Game"), linked.join("Game")).unwrap();
        assert_eq!(
            install_size(&[json!(linked), json!("Game")]),
            Ok(Value::Null)
        );
    }
}
