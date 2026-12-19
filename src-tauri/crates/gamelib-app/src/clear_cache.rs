//! Clear Cache (98.2-23): the order of the `clearCache` channel's work over ports, ported from the TypeScript listener and
//! `utils.ts` `clearCache` and held to their goldens (`tests/golden_clear_cache.rs`).
//!
//! The store caches go one after another, each failure only logged, then the legendary cleanup is started (not waited
//! for), then the library is told to refresh. A clear the user asked for runs at once; the clear the renderer sends on a
//! version change waits for a connection, because the refresh that refills the caches needs one. The dialog never waits
//! for that connection.

use std::sync::Arc;

/// The renderer channel that makes the library refresh.
pub const REFRESH_CHANNEL: &str = "refreshLibrary";

/// One translated text: the catalogue key and what it reads without a translation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    pub key: &'static str,
    pub default: &'static str,
}

/// The dialog a user's own clear ends with: its texts, its type and its one button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dialog {
    pub title: Text,
    pub message: Text,
    pub kind: &'static str,
    pub button: Text,
}

pub const DIALOG: Dialog = Dialog {
    title: Text {
        key: "box.cache-cleared.title",
        default: "Cache Cleared",
    },
    message: Text {
        key: "box.cache-cleared.message",
        default: "GameLib Cache Was Cleared!",
    },
    kind: "MESSAGE",
    button: Text {
        key: "box.ok",
        default: "OK",
    },
};

/// One warning: the fixed message and the error's own text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub message: &'static str,
    pub error: String,
}

fn failed(message: &'static str, error: String) -> Line {
    Line { message, error }
}

/// The warning for a legendary cleanup that did not run. The port that starts it logs this, since nothing waits for it.
pub fn cleanup_failed(error: String) -> Line {
    failed("Could not run legendary cleanup:", error)
}

/// Work handed to [`ClearCachePorts::wait_online`].
pub type Deferred = Box<dyn FnOnce() + Send>;

/// What a clear calls in the rest of the shell.
pub trait ClearCachePorts: Send + Sync + 'static {
    /// The wiki game info cache.
    fn clear_wiki(&self) -> Result<(), String>;
    /// GOG's caches; `keep_installed` writes the installed games' library entries back.
    fn clear_gog(&self, keep_installed: bool) -> Result<(), String>;
    /// All of Epic's caches.
    fn clear_epic(&self) -> Result<(), String>;
    /// Both Amazon stores; `keep_installed` as for GOG.
    fn clear_amazon(&self, keep_installed: bool) -> Result<(), String>;
    /// Starts `legendary cleanup` and returns without waiting for it.
    fn start_cleanup(&self);
    /// Runs `work` once the app is online, at once when it already is. A wait that ends first drops the work.
    fn wait_online(&self, work: Deferred);
    /// Pushes `channel` to the renderer, with no argument.
    fn push(&self, channel: &'static str);
    /// Shows [`DIALOG`].
    fn show_dialog(&self);
    /// Writes one warning.
    fn log(&self, line: &Line);
}

/// The clears and the cleanup start. None of them keeps an installed game's entry: that is the sign-outs' rule.
fn clear_stores(ports: &impl ClearCachePorts) {
    let note = |message: &'static str, result: Result<(), String>| {
        if let Err(error) = result {
            ports.log(&failed(message, error));
        }
    };
    note(
        "Could not clear the wiki game info cache:",
        ports.clear_wiki(),
    );
    note("Could not clear the GOG caches:", ports.clear_gog(false));
    note("Could not clear the Epic caches:", ports.clear_epic());
    note(
        "Could not clear the Amazon caches:",
        ports.clear_amazon(false),
    );
    ports.start_cleanup();
}

/// The whole of one `clearCache`. `from_version_change` defers the clears and the refresh push until the app is online.
pub fn clear_cache<P: ClearCachePorts>(
    ports: &Arc<P>,
    show_dialog: bool,
    from_version_change: bool,
) {
    if from_version_change {
        let deferred = Arc::clone(ports);
        ports.wait_online(Box::new(move || {
            clear_stores(deferred.as_ref());
            deferred.push(REFRESH_CHANNEL);
        }));
        if show_dialog {
            ports.show_dialog();
        }
        return;
    }
    clear_stores(ports.as_ref());
    if show_dialog {
        ports.show_dialog();
    }
    ports.push(REFRESH_CHANNEL);
}
