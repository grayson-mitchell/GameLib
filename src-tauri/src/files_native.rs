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

use crate::native_router::{NativeCtx, SendPayload};
use gamelib_app::files::{contained_path, Flavour};
use gamelib_core::paths::{join, Platform};
use serde_json::Value;
use std::sync::Arc;

/// The longest path or name argument, in UTF-16 code units (the sidecar's zod `nonEmptyString()` default).
const ARG_MAX_UTF16: usize = 4096;

/// The send a renderer fired on one of the files family's reveal or open channels, validated and ready for its slice worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FilesSend {
    /// `showConfigFileInFolder`: `"default"` or a game's app name.
    ShowConfigFile(String),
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

/// Runs one validated files send on its slice worker.
pub(crate) fn run_send(ctx: &Arc<NativeCtx>, send: FilesSend) -> Result<(), String> {
    match send {
        FilesSend::ShowConfigFile(name) => show_config_file(ctx, &name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_router::{LogPaths, NativeHost};
    use serde_json::json;
    use std::sync::Mutex;

    /// A host that records each reveal.
    struct FakeHost {
        revealed: Mutex<Vec<String>>,
    }

    impl NativeHost for FakeHost {
        fn open_url(&self, _url: String) {}

        fn reveal_path(&self, path: String) {
            self.revealed.lock().unwrap().push(path);
        }
    }

    fn ctx_over(platform: Platform, user_data: &str) -> (Arc<NativeCtx>, Arc<FakeHost>) {
        let host = Arc::new(FakeHost {
            revealed: Mutex::new(Vec::new()),
        });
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
        let host = Arc::new(FakeHost {
            revealed: Mutex::new(Vec::new()),
        });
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
}
