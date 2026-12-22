//! The app shell's boot work and replies (98.4-04, D-08): what the sidecar's `frontendReady` handler, `getLoginBackground`,
//! `getCurrentChangelog` and `getLatestReleases` did, as pure logic over ports. Pinned to `tests/fixtures/golden/app_shell/`, recorded
//! from the real TypeScript, plus the named differences in `app_shell/deltas.json`.
//!
//! - [`frontend_ready`]: the sequence run each time the renderer reports it is listening: the log lines, the ready mark, the readopted
//!   games announce (every call), the Snap warning (every call, unless suppressed), the early return under `--no-gui`, and the
//!   one-shot boot work (the Windows VC runtime check and the read-only stores notice).
//! - [`vc_redist_outcome`]: what the VC runtime probe's answer means: a log line, or the three-button dialog.
//! - [`login_background`]: the Manage Accounts background as a `data:` URL, or the empty string.
//! - [`changelog`] and [`latest_releases`]: the changelog read and the releases reply (an empty list: the update notice stays off, D-08).
//!
//! Nothing here reads a clock or the machine: the shell measures every fact, answers each port and shows each dialog.

use std::path::Path;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;

use crate::links::Text;
use crate::{LogLevel, Platform};

/// The VC runtime probe's program and arguments: the `Get-ItemProperty` tail is byte for byte what the TypeScript ran, and
/// `-NoProfile -NonInteractive` keep a user's PowerShell profile out of the bound.
pub const VC_PROBE_PROGRAM: &str = "powershell.exe";
pub const VC_PROBE_ARGS: [&str; 11] = [
    "-NoProfile",
    "-NonInteractive",
    "Get-ItemProperty",
    "HKLM:\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*,",
    "HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*",
    "|",
    "Select-Object",
    "DisplayName",
    "|",
    "Format-Table",
    "-AutoSize",
];
/// The bound on the probe, so a hung PowerShell cannot hold the app open (the Rust shutdown contract's bounded boot work).
pub const VC_PROBE_TIMEOUT_MS: u64 = 15_000;
/// Both the "Minimal" and the "Additional" runtime of both the x86 and the x64 installer count: four installations in all.
const VC_INSTALLED_MINIMUM: usize = 4;
const VC_PRODUCT: &str = "Microsoft Visual C++ 2022";

/// The facts one `frontendReady` run is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrontendReadyFacts {
    /// Whether this is the first `frontendReady` of the process. A renderer reload delivers it again, and the boot work must run once.
    pub first: bool,
    pub is_snap: bool,
    /// Whether the app runs with `--no-gui`: nothing but the Snap warning follows the ready mark.
    pub cli_no_gui: bool,
    pub platform: Platform,
}

/// One button of an in-app dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogButton {
    pub text: Text,
    /// The renderer action the button runs, when it runs one.
    pub action: Option<&'static str>,
}

/// An in-app message dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InAppDialog {
    pub title: Text,
    pub message: Text,
    pub buttons: Vec<DialogButton>,
}

/// What the VC probe's process answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VcProbe {
    /// The exit code; `None` when the process was killed.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    /// How long the probe took, measured by the shell.
    pub elapsed_ms: u64,
}

/// What `frontendReady` asks of the outside.
pub trait FrontendReadyPorts {
    fn log(&self, level: LogLevel, message: &str);

    /// A warning line that no failure may turn into more than a line.
    fn warn(&self, parts: &[&str]);

    /// Marks the renderer as listening, so a link that arrives later is warm, not cold.
    fn mark_frontend_ready(&self);

    /// Tells the games layer the renderer listens, so it re-sends `Playing` for each game it re-adopted at boot. `Err` is the failure.
    fn announce_readopted_games(&self) -> Result<(), String>;

    /// The `showSnapWarning` setting (default true).
    fn show_snap_warning(&self) -> bool;

    /// Brings the main window forward and shows the dialog in the app; a renderer that cannot take it gets a native message box.
    fn show_dialog(&self, dialog: &InAppDialog);

    /// The `skipVcRuntime` setting (default false).
    fn skip_vc_runtime(&self) -> bool;

    /// Starts the VC probe's process (`program`, `args`, bounded by `timeout_ms`) and answers at once, so the notice below does not
    /// wait for it.
    fn start_vc_probe(&self, program: &str, args: &[&str], timeout_ms: u64);

    /// Waits for the probe started above. `Err` is the failure to run it, rendered for a log line.
    fn wait_vc_probe(&self) -> Result<VcProbe, String>;

    /// Raises the read-only stores notice (the games layer reports its own read-only stores; the shell reports none). `Err` is the failure.
    fn read_only_notice(&self) -> Result<(), String>;
}

fn snap_dialog() -> InAppDialog {
    InAppDialog {
        title: Text::plain("box.warning.snap.title", "GameLib is running as a Snap"),
        message: Text {
            key: "box.warning.snap.message",
            default: "Some features are not available in the Snap version of the app for now and we are trying to fix it.{{newLine}}Current limitations are: {{newLine}}GameLib will not be able to find Proton from Steam or Wine from Lutris.{{newLine}}{{newLine}}Gamescope, GameMode and MangoHud will also not work since GameLib cannot have access to them.{{newLine}}{{newLine}}To have access to this feature please install GameLib as a Flatpak, DEB or from the AppImage.",
            params: vec![("newLine", "\n".to_string())],
        },
        buttons: vec![
            DialogButton {
                text: Text::plain("box.ok", "OK"),
                action: None,
            },
            DialogButton {
                text: Text::plain(
                    "box.warning.snap.checkbox",
                    "Do not show this message again",
                ),
                action: Some("snapWarningSuppress"),
            },
        ],
    }
}

fn vc_dialog() -> InAppDialog {
    InAppDialog {
        title: Text::plain("box.vcruntime.notfound.title", "VCRuntime not installed"),
        message: Text::plain(
            "box.vcruntime.notfound.message",
            "The Microsoft Visual C++ Runtimes are not installed, which are required by some games",
        ),
        buttons: vec![
            DialogButton {
                text: Text::plain("box.downloadNow", "Download now"),
                action: Some("vcRuntimeDownload"),
            },
            DialogButton {
                text: Text::plain("box.ok", "OK"),
                action: None,
            },
            DialogButton {
                text: Text::plain("box.dontShowAgain", "Don't show again"),
                action: Some("vcRuntimeSkip"),
            },
        ],
    }
}

/// What a VC probe answer asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VcOutcome {
    /// A line to log and nothing more.
    Log(LogLevel, String),
    /// The runtimes are missing: offer them.
    Dialog(InAppDialog),
}

/// What a probe answer means. A timeout is a warning and never a dialog (a kill leaves no exit code, and "fewer than four entries" would
/// be a false nag); a non-zero exit is an error line carrying the probe's stderr; fewer than four `Microsoft Visual C++ 2022` lines
/// open the three-button dialog; four or more log the count and the probe time only, never a product name.
pub fn vc_redist_outcome(probe: &Result<VcProbe, String>) -> VcOutcome {
    let probe = match probe {
        Ok(probe) => probe,
        Err(error) => {
            return VcOutcome::Log(
                LogLevel::Error,
                format!("Check of VCRuntime crashed with: {error}"),
            )
        }
    };
    if probe.timed_out {
        return VcOutcome::Log(
            LogLevel::Warning,
            format!(
                "VCRuntime check killed after exceeding VC_REDIST_PROBE_TIMEOUT_MS ({VC_PROBE_TIMEOUT_MS}ms)"
            ),
        );
    }
    if probe.code.is_some_and(|code| code != 0) {
        return VcOutcome::Log(
            LogLevel::Error,
            format!(
                "Failed to check for VCRuntime installations\n{}",
                probe.stderr
            ),
        );
    }
    let found = probe
        .stdout
        .split('\n')
        .filter(|line| line.contains(VC_PRODUCT))
        .count();
    if found < VC_INSTALLED_MINIMUM {
        return VcOutcome::Dialog(vc_dialog());
    }
    VcOutcome::Log(
        LogLevel::Info,
        format!(
            "VCRuntime is installed ({found} matching entries, probe {} ms)",
            probe.elapsed_ms
        ),
    )
}

/// The Windows VC runtime check, which starts its probe first so the caller can raise the notice while it runs: `Ok(true)` when a probe was
/// started (answer it with [`finish_vc_check`]), `Ok(false)` when there is none to wait for.
fn start_vc_check(platform: Platform, ports: &dyn FrontendReadyPorts) -> bool {
    if platform != Platform::Windows {
        return false;
    }
    if ports.skip_vc_runtime() {
        ports.log(
            LogLevel::Info,
            "VCRuntime check skipped (skipVcRuntime is set)",
        );
        return false;
    }
    ports.start_vc_probe(VC_PROBE_PROGRAM, &VC_PROBE_ARGS, VC_PROBE_TIMEOUT_MS);
    true
}

fn finish_vc_check(ports: &dyn FrontendReadyPorts) {
    match vc_redist_outcome(&ports.wait_vc_probe()) {
        VcOutcome::Log(level, message) => ports.log(level, &message),
        VcOutcome::Dialog(dialog) => ports.show_dialog(&dialog),
    }
}

/// Runs `frontendReady`. Every failure is a line, never a stop: the announce, the notice and the VC probe each fail on their own and
/// leave the others to run. The announce's failure line is written last, after everything else in the run.
pub fn frontend_ready(facts: FrontendReadyFacts, ports: &dyn FrontendReadyPorts) {
    ports.log(
        LogLevel::Info,
        "[GAMELIB_SIDECAR_SEND_HANDLER] frontendReady",
    );
    ports.log(LogLevel::Info, "Frontend Ready");
    ports.mark_frontend_ready();

    // Outside the one-shot work: a renderer reload delivers `frontendReady` again and its status listeners start empty.
    let announce = ports.announce_readopted_games();

    if facts.is_snap && ports.show_snap_warning() {
        ports.show_dialog(&snap_dialog());
    }

    if !facts.cli_no_gui && facts.first {
        // The probe starts first and is waited on last: the notice must not wait for up to fifteen seconds of PowerShell.
        let probing = start_vc_check(facts.platform, ports);
        if let Err(error) = ports.read_only_notice() {
            ports.warn(&[
                "[appShellFlowRegistration] frontendReady -> readOnlyStoresNotice failed:",
                &error,
            ]);
        }
        if probing {
            finish_vc_check(ports);
        }
    }

    if announce.is_err() {
        ports.warn(&["[appShellFlowRegistration] frontendReady -> announceReadoptedGames failed"]);
    }
}

/// What the shell reads from the disk for the login background.
pub trait LoginBackgroundFiles {
    fn exists(&self, path: &str) -> bool;
    fn read(&self, path: &str) -> Result<Vec<u8>, String>;
}

/// The MIME type of an image extension (lower case, with its dot), for the formats the background accepts.
fn mime_of(extension: &str) -> Option<&'static str> {
    match extension {
        ".avif" => Some("image/avif"),
        ".gif" => Some("image/gif"),
        ".jpeg" | ".jpg" => Some("image/jpeg"),
        ".png" => Some("image/png"),
        ".webp" => Some("image/webp"),
        _ => None,
    }
}

/// The extension of a path's last segment as Node reports it: from the last dot, and none for a name that is only a dot-led word.
fn extension_of(path: &str) -> String {
    let name = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    match name.rfind('.') {
        Some(at) if at > 0 => name[at..].to_string(),
        _ => String::new(),
    }
}

/// The Manage Accounts (Login) screen background as a `data:` URL, or the empty string when none is set, the file is missing, its
/// extension is not a known image type or it cannot be read. The empty string is "use the bundled artwork".
pub fn login_background(setting: Option<&str>, files: &dyn LoginBackgroundFiles) -> String {
    let Some(path) = setting.filter(|path| !path.is_empty()) else {
        return String::new();
    };
    if !files.exists(path) {
        return String::new();
    }
    let Some(mime) = mime_of(&extension_of(path).to_lowercase()) else {
        return String::new();
    };
    match files.read(path) {
        Ok(bytes) => format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
        Err(_) => String::new(),
    }
}

/// Why the changelog file could not be read, as the log line names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogReadFailure {
    /// The system error code (for example `ENOENT`).
    pub code: String,
}

/// The changelog reply: the parsed entry (or null) and the one error line a failed read or parse writes.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangelogReply {
    pub entry: Value,
    pub log: Option<String>,
}

/// Parses the changelog text the shell read. A missing, unreadable or malformed file answers null with an error line naming the failure
/// class and never the path or the text.
pub fn changelog(read: Result<String, ChangelogReadFailure>) -> ChangelogReply {
    let failed = |class: &str| ChangelogReply {
        entry: Value::Null,
        log: Some(format!(
            "Error reading local GameLib changelog: Error: {class}"
        )),
    };
    match read {
        Err(failure) => failed(&format!("Error {}", failure.code)),
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(entry) => ChangelogReply { entry, log: None },
            Err(_) => failed("SyntaxError"),
        },
    }
}

/// The releases reply: an empty list whatever the startup-check setting says. The update notice is suppressed until GameLib's own
/// release pipeline can answer it (D-08 unchanged).
pub fn latest_releases() -> Vec<Value> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct Fake {
        calls: RefCell<Vec<String>>,
        probe: Result<VcProbe, String>,
        announce_fails: bool,
    }

    impl Fake {
        fn new(probe: Result<VcProbe, String>) -> Fake {
            Fake {
                calls: RefCell::new(Vec::new()),
                probe,
                announce_fails: false,
            }
        }

        fn note(&self, call: &str) {
            self.calls.borrow_mut().push(call.to_string());
        }
    }

    impl FrontendReadyPorts for Fake {
        fn log(&self, _level: LogLevel, message: &str) {
            self.note(&format!("log {message}"));
        }
        fn warn(&self, parts: &[&str]) {
            self.note(&format!("warn {}", parts.join(" ")));
        }
        fn mark_frontend_ready(&self) {
            self.note("ready");
        }
        fn announce_readopted_games(&self) -> Result<(), String> {
            self.note("announce");
            if self.announce_fails {
                Err("x".to_string())
            } else {
                Ok(())
            }
        }
        fn show_snap_warning(&self) -> bool {
            true
        }
        fn show_dialog(&self, dialog: &InAppDialog) {
            self.note(&format!("dialog {}", dialog.title.key));
        }
        fn skip_vc_runtime(&self) -> bool {
            false
        }
        fn start_vc_probe(&self, program: &str, _args: &[&str], timeout_ms: u64) {
            self.note(&format!("probe {program} {timeout_ms}"));
        }
        fn wait_vc_probe(&self) -> Result<VcProbe, String> {
            self.note("wait");
            self.probe.clone()
        }
        fn read_only_notice(&self) -> Result<(), String> {
            self.note("notice");
            Ok(())
        }
    }

    fn probe(stdout: &str) -> Result<VcProbe, String> {
        Ok(VcProbe {
            code: Some(0),
            stdout: stdout.to_string(),
            stderr: String::new(),
            timed_out: false,
            elapsed_ms: 12,
        })
    }

    fn facts(first: bool, platform: Platform) -> FrontendReadyFacts {
        FrontendReadyFacts {
            first,
            is_snap: false,
            cli_no_gui: false,
            platform,
        }
    }

    #[test]
    fn the_probe_is_bounded_and_started_before_the_notice_and_waited_on_after() {
        let fake = Fake::new(probe(""));
        frontend_ready(facts(true, Platform::Windows), &fake);
        let calls = fake.calls.borrow().join("|");
        assert!(
            calls.contains(
                "probe powershell.exe 15000|notice|wait|dialog box.vcruntime.notfound.title"
            ),
            "{calls}"
        );
    }

    #[test]
    fn a_repeated_call_runs_no_boot_work() {
        let fake = Fake::new(probe(""));
        frontend_ready(facts(false, Platform::Windows), &fake);
        let calls = fake.calls.borrow().join("|");
        assert!(
            !calls.contains("notice") && !calls.contains("probe"),
            "{calls}"
        );
        assert!(calls.contains("announce"));
    }

    #[test]
    fn the_announce_failure_line_is_last() {
        let mut fake = Fake::new(probe(""));
        fake.announce_fails = true;
        frontend_ready(facts(true, Platform::Linux), &fake);
        assert!(fake
            .calls
            .borrow()
            .last()
            .unwrap()
            .contains("announceReadoptedGames failed"));
    }

    #[test]
    fn only_the_2022_lines_count_and_a_timeout_never_opens_the_dialog() {
        let three = "Microsoft Visual C++ 2022 X64\nMicrosoft Visual C++ 2022 X86\nMicrosoft Visual C++ 2022 A\nMicrosoft Visual C++ 2019 B\n";
        assert!(matches!(
            vc_redist_outcome(&probe(three)),
            VcOutcome::Dialog(_)
        ));
        let killed = Ok(VcProbe {
            code: None,
            stdout: String::new(),
            stderr: String::new(),
            timed_out: true,
            elapsed_ms: 15_000,
        });
        assert!(matches!(
            vc_redist_outcome(&killed),
            VcOutcome::Log(LogLevel::Warning, _)
        ));
    }

    struct Files(Option<Vec<u8>>);

    impl LoginBackgroundFiles for Files {
        fn exists(&self, _path: &str) -> bool {
            true
        }
        fn read(&self, _path: &str) -> Result<Vec<u8>, String> {
            self.0.clone().ok_or_else(|| "unreadable".to_string())
        }
    }

    #[test]
    fn the_login_background_is_a_data_url_for_a_known_extension_only() {
        let files = Files(Some(vec![1, 2, 3]));
        assert_eq!(
            login_background(Some("a/b.JpG"), &files),
            "data:image/jpeg;base64,AQID"
        );
        assert_eq!(login_background(Some("a/b.txt"), &files), "");
        assert_eq!(login_background(Some("a/.png"), &files), "");
        assert_eq!(login_background(Some(""), &files), "");
        assert_eq!(login_background(None, &files), "");
        assert_eq!(login_background(Some("a.png"), &Files(None)), "");
    }

    #[test]
    fn a_changelog_failure_names_the_class_and_never_the_text() {
        let broken = changelog(Ok("{not json SECRET".to_string()));
        assert!(broken.entry.is_null());
        assert!(!broken.log.unwrap().contains("SECRET"));
        assert!(changelog(Ok("null".to_string())).log.is_none());
    }

    #[test]
    fn the_releases_reply_is_empty() {
        assert!(latest_releases().is_empty());
    }
}
