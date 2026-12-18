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

use crate::launch_dispatch::launch_ctx;
use crate::native_router::{invalid_args, AppOp, NativeCtx, NativeFuture, NativeHost};
use gamelib_log::{Level, Prefix};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// D-53: the line logged, once per boot, the first time a channel answers on the native path, so the app log shows the answer came
/// from Rust and not the sidecar. The text is fixed: the channel name and nothing the answer holds.
const CLIPBOARD_READ_TEXT_NOTE: &str = "clipboardReadText answered on the native path";

/// Whether the channel has logged its note line in this process.
static CLIPBOARD_READ_TEXT_NOTED: AtomicBool = AtomicBool::new(false);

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
}
