//! The 32-bit macOS recovery offer (98.3-11): a game whose native Mac build proved 32-bit, which this macOS cannot run, is
//! offered a reinstall as the Windows version. What `offerWindowsReinstall` did for GOG and Legendary and what the
//! `steamMacArchVerdict` listener did for Steam, over ports. Pinned to `tests/fixtures/golden/mac32_offer/`, recorded
//! from the real TypeScript.
//!
//! Consent is the safety property. Nothing is uninstalled or cleared unless the dialog answered its first button: a
//! dismissal, Escape, a dialog that could not be shown and every other button are No.
//!
//! This module touches nothing itself and shows nothing itself: every effect is a request to a port, and the caller owns
//! the thread that waits on them.

use std::path::Path;

use serde_json::{json, Value};

use crate::uninstall::{Runner, UninstallRequest};

/// The dialog's first button, the only answer that reinstalls.
const CONFIRM: u8 = 0;

/// The platform of the queued install. GOG lowercases it itself, so one spelling serves every runner.
const WINDOWS: &str = "Windows";

/// One game to offer the Windows version of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub runner: Runner,
    pub app_name: String,
    /// The title the verdict's sender read; for Steam, the library entry's.
    pub title: Option<String>,
}

/// A text the caller translates: its i18n key and the English default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    pub key: &'static str,
    pub default: &'static str,
}

const fn text(key: &'static str, default: &'static str) -> Text {
    Text { key, default }
}

/// The confirm dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub title: Text,
    pub message: Text,
    /// The game's title, under the message. Steam's wording carries none.
    pub detail: Option<String>,
    pub buttons: [Text; 2],
    /// The button a dismissal stands for.
    pub cancel_id: u8,
}

/// How loud a log line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
    Error,
}

/// What the offer asks of the outside. Each call may block: the caller runs an offer on a thread of its own.
pub trait Mac32Ports {
    /// The store's install info for the Windows version (GOG and Legendary); `null` when it has none.
    fn windows_install_info(&self) -> Result<Value, String>;

    /// Shows `prompt` and answers the pressed button; `None` when none was pressed or none could be shown.
    fn choose(&self, prompt: &Prompt) -> Option<u8>;

    /// The store's record of the game (GOG and Legendary); `refreshed` re-reads it after the uninstall.
    fn game_info(&self, refreshed: bool) -> Result<Option<Value>, String>;

    /// The app's own uninstall.
    fn uninstall(&self, request: &UninstallRequest) -> Result<(), String>;

    /// The queue element's `addToQueueTime`.
    fn now_ms(&self) -> u64;

    /// Hands one install element to the download queue.
    fn enqueue(&self, element: &Value) -> Result<(), String>;

    /// Clears the Steam library's install record.
    fn steam_clear(&self) -> Result<(), String>;

    /// Installs the Steam game again, through the install route that now sends it to the bottle.
    fn steam_install(&self) -> Result<(), String>;

    /// One log line, under the runner's prefix.
    fn log(&self, level: Level, runner: Runner, message: &str);
}

/// Offers one game the Windows version and, on consent, reinstalls it. Never fails: what goes wrong is logged.
pub fn offer<P: Mac32Ports + ?Sized>(offer: &Offer, ports: &P) {
    match offer.runner {
        Runner::Steam => steam(offer, ports),
        _ => store(offer, ports),
    }
}

/// The line that asks for a known-fix entry of a Steam game proven 32-bit, ready to paste.
pub fn known_fix_entry(app_id: &str, title: Option<&str>) -> String {
    let title = Value::from(title.unwrap_or(app_id));
    format!(
        "Steam: Mach-O ground truth says appId {app_id} is 32-bit. Add to {app_id}-steam.json in the \
grayson-mitchell/known-fixes repo: {{\"title\":{title},\"macArch\":\"32\"}}"
    )
}

fn title_text(key: &'static str) -> Text {
    text(key, "32-bit macOS build detected")
}

const CANCEL: Text = text("gamelib:box.cancel", "Cancel");

/// Steam's own wording.
fn steam_prompt() -> Prompt {
    Prompt {
        title: title_text("gamelib:box.steam.mac32Detected.title"),
        message: text(
            "gamelib:box.steam.mac32Detected.message",
            "This game's macOS build is 32-bit only and cannot run on this version of macOS. GameLib can reinstall it \
through CrossOver instead, which will redownload the Windows version.",
        ),
        detail: None,
        buttons: [
            text(
                "gamelib:box.steam.mac32Detected.confirm",
                "Reinstall via CrossOver",
            ),
            CANCEL,
        ],
        cancel_id: 1,
    }
}

/// The wording of every other store, with the game's title under it.
fn store_prompt(title: Option<&str>) -> Prompt {
    Prompt {
        title: title_text("gamelib:box.mac32Detected.title"),
        message: text(
            "gamelib:box.mac32Detected.message",
            "This game's macOS build is 32-bit only and cannot run on this version of macOS. GameLib can remove it and \
install the Windows version instead, which runs through your Wine or CrossOver setup.",
        ),
        detail: title.filter(|title| !title.is_empty()).map(str::to_string),
        buttons: [
            text(
                "gamelib:box.mac32Detected.confirm",
                "Install Windows version",
            ),
            CANCEL,
        ],
        cancel_id: 1,
    }
}

fn store<P: Mac32Ports + ?Sized>(offer: &Offer, ports: &P) {
    let app = &offer.app_name;
    let log = |level, message: String| ports.log(level, offer.runner, &message);

    let available = ports
        .windows_install_info()
        .is_ok_and(|info| !info.is_null() && info != Value::Bool(false));
    if !available {
        return log(
            Level::Info,
            format!("macArch: no Windows build available for {app}; native 32-bit install kept"),
        );
    }
    if ports.choose(&store_prompt(offer.title.as_deref())) != Some(CONFIRM) {
        return log(
            Level::Info,
            format!("macArch: user declined; native install kept (32-bit, unrunnable) for {app}"),
        );
    }
    if let Err(error) = reinstall(offer, ports) {
        log(
            Level::Error,
            format!("macArch: Windows reinstall failed for {app}: {error}"),
        );
    }
}

/// A string member that holds something.
fn filled<'a>(info: &'a Value, pointer: &str) -> Option<&'a str> {
    info.pointer(pointer)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

/// The consented reinstall: uninstall, check that it went, queue the Windows install beside where the game was. The
/// prefix and the settings stay: the Windows install reuses them.
fn reinstall<P: Mac32Ports + ?Sized>(offer: &Offer, ports: &P) -> Result<(), String> {
    let app = &offer.app_name;
    let log = |level, message: String| ports.log(level, offer.runner, &message);

    let before = ports.game_info(false)?.unwrap_or(Value::Null);
    let Some(old_path) = filled(&before, "/install/install_path") else {
        log(
            Level::Error,
            format!("macArch: no install_path for {app}; cannot reinstall"),
        );
        return Ok(());
    };

    // The user accepted the reinstall offer's own question, which says that the copy is removed.
    ports.uninstall(&UninstallRequest {
        app_name: app.clone(),
        runner: offer.runner,
        should_remove_prefix: false,
        should_remove_setting: false,
        confirmed: true,
        // No box showed the bottle. A native 32-bit Mac copy is what is reinstalled here.
        bottle: None,
    })?;

    let after = ports.game_info(true)?.unwrap_or(Value::Null);
    if after.get("is_installed") == Some(&Value::Bool(true)) {
        log(
            Level::Error,
            format!(
                "macArch: {app} is still installed after uninstall; Windows install not queued"
            ),
        );
        return Ok(());
    }

    let parent = Path::new(old_path)
        .parent()
        .and_then(Path::to_str)
        .filter(|parent| !parent.is_empty())
        .unwrap_or(".");
    let game_info = if filled(&after, "/title").is_some() {
        &after
    } else {
        &before
    };
    let mut params = json!({
        "appName": app,
        "runner": offer.runner.as_str(),
        "gameInfo": game_info,
        "path": parent,
        "platformToInstall": WINDOWS,
    });
    let gog = before.get("runner").and_then(Value::as_str) == Some(Runner::Gog.as_str());
    for (key, pointer, carried) in [
        ("installLanguage", "/install/language", true),
        ("installDlcs", "/install/installedDLCs", gog),
    ] {
        if let Some(value) = before.pointer(pointer).filter(|v| carried && !v.is_null()) {
            params[key] = value.clone();
        }
    }
    ports.enqueue(&json!({
        "type": "install",
        "addToQueueTime": ports.now_ms(),
        "startTime": 0,
        "endTime": 0,
        "params": params,
    }))?;
    log(
        Level::Info,
        format!("macArch: queued Windows install of {app}"),
    );
    Ok(())
}

fn steam<P: Mac32Ports + ?Sized>(offer: &Offer, ports: &P) {
    let app = &offer.app_name;
    let log = |level, message: String| ports.log(level, Runner::Steam, &message);

    log(Level::Info, known_fix_entry(app, offer.title.as_deref()));
    if ports.choose(&steam_prompt()) != Some(CONFIRM) {
        return log(
            Level::Info,
            format!(
                "Steam: user declined i386 recovery for appId {app} \u{2014} native install left in place (unrunnable)"
            ),
        );
    }
    log(
        Level::Info,
        format!(
            "Steam: user confirmed i386 recovery for appId {app} \u{2014} force-uninstalling the native copy and \
reinstalling via the bottle"
        ),
    );
    let done = ports.steam_clear().and_then(|()| {
        log(
            Level::Info,
            format!(
                "SteamGame: force-uninstalled appId {app} \u{2014} kept in-memory library entry marked not-installed"
            ),
        );
        ports.steam_install()
    });
    if let Err(word) = done {
        log(
            Level::Warning,
            format!("steamMacArchVerdict: i386 recovery failed for app {app} ({word})"),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Answers a chosen button and records what was asked to change anything.
    #[derive(Default)]
    struct Fake {
        button: Option<u8>,
        changes: RefCell<Vec<&'static str>>,
    }

    impl Fake {
        fn change(&self, what: &'static str) -> Result<(), String> {
            self.changes.borrow_mut().push(what);
            Ok(())
        }
    }

    impl Mac32Ports for Fake {
        fn windows_install_info(&self) -> Result<Value, String> {
            Ok(json!({}))
        }
        fn choose(&self, _prompt: &Prompt) -> Option<u8> {
            self.button
        }
        fn game_info(&self, refreshed: bool) -> Result<Option<Value>, String> {
            Ok((!refreshed).then(|| json!({ "install": { "install_path": "/games/g" } })))
        }
        fn uninstall(&self, _request: &UninstallRequest) -> Result<(), String> {
            self.change("uninstall")
        }
        fn now_ms(&self) -> u64 {
            0
        }
        fn enqueue(&self, _element: &Value) -> Result<(), String> {
            self.change("enqueue")
        }
        fn steam_clear(&self) -> Result<(), String> {
            self.change("clear")
        }
        fn steam_install(&self) -> Result<(), String> {
            self.change("install")
        }
        fn log(&self, _level: Level, _runner: Runner, _message: &str) {}
    }

    fn changes_for(runner: Runner, button: Option<u8>) -> Vec<&'static str> {
        let fake = Fake {
            button,
            ..Fake::default()
        };
        let request = Offer {
            runner,
            app_name: "a".to_string(),
            title: None,
        };
        offer(&request, &fake);
        fake.changes.into_inner()
    }

    #[test]
    fn only_the_first_button_changes_anything() {
        for runner in [Runner::Gog, Runner::Legendary, Runner::Steam] {
            for button in [None, Some(1), Some(2), Some(u8::MAX)] {
                assert!(
                    changes_for(runner, button).is_empty(),
                    "{runner:?} {button:?}"
                );
            }
        }
        assert_eq!(changes_for(Runner::Gog, Some(0)), ["uninstall", "enqueue"]);
        assert_eq!(changes_for(Runner::Steam, Some(0)), ["clear", "install"]);
    }

    #[test]
    fn the_known_fix_entry_escapes_the_title_and_falls_back_to_the_app_id() {
        assert!(known_fix_entry("7", Some("A \"B\""))
            .ends_with(r#"{"title":"A \"B\"","macArch":"32"}"#));
        assert!(known_fix_entry("7", None).ends_with(r#"{"title":"7","macArch":"32"}"#));
    }
}
