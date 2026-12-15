//! The guided Steam client install: readiness, then the download with progress and the per-OS launch
//! through [`crate::ports::SpawnPort`] (Phase 90, D-06, P-07). The Rust port of `clientSetup.ts`.
//!
//! Three questions are answered here, each exactly as the TypeScript answered it (replayed against
//! `golden/client_setup`):
//!
//! - [`ClientSetup::is_steam_client_installed`]: win32 probes `<defaultSteamPath>/steam.exe` (a blank
//!   path is "not installed" and probes nothing); darwin and linux probe the fixed install paths.
//! - [`ClientSetup::ensure_steam_client_ready`]: `ready`, `needs-install` (emits
//!   `steamClientSetupRequired` `{appName, reason:'install'}`) or `needs-launch` (reason `launch-once`,
//!   Steam installed but no `steamapps/libraryfolders.vdf` yet). A non-numeric appId answers
//!   `invalid-app-id` (quick 261204-vzf; the TypeScript answered `needs-install`, kept as a documented
//!   golden delta) with the TS error text, emits nothing and probes nothing (T-21-05).
//! - [`ClientSetup::start_guided_client_install`]: linux links out to the Steam download page; darwin
//!   downloads the official dmg and `open`s it; win32 downloads `SteamSetup.exe` and runs it through
//!   PowerShell `Start-Process -Verb RunAs`, non-silently (D-10). It launches only an installer this
//!   process downloaded whole (quick 261203-7fy): a file that merely sits at the payload path may be what
//!   a killed or older GameLib left half written, so it is downloaded again first.
//!
//! The installer download reports `steamSetupDownloadProgress` `{kind:'steam-client', state, bytes,
//! percent}` and nothing else: the URL and the destination path are never emitted. Every launch goes
//! through [`SpawnPort::spawn_helper`], which the shell implements over `gamelib-proc`
//! (`SpawnClass::Helper`, D-19), so this module starts no process and holds no handle of its own. The
//! installer is fetched over HTTPS only: a URL that is not `https://` is refused before any request
//! (T-90-25, T-21-20).
//!
//! Secret hygiene: nothing here handles a token. The appId is the one untrusted input; it is checked
//! numeric before it reaches a path, an emit or a log line, and it never reaches an argv.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use serde_json::json;

use crate::ports::{Emitter, SpawnPort};

/// The Steam download page the Linux guided install links out to (`STEAM_DOWNLOAD_URL`).
pub const STEAM_DOWNLOAD_URL: &str = "https://store.steampowered.com/about/";
/// The official macOS installer (`STEAM_MAC_INSTALLER_URL`).
pub const STEAM_MAC_INSTALLER_URL: &str =
    "https://cdn.cloudflare.steamstatic.com/client/installer/steam.dmg";
/// The official Windows installer (`STEAM_SETUP_EXE_URL`, the same Valve CDN path the bottle uses).
pub const STEAM_SETUP_EXE_URL: &str =
    "https://cdn.cloudflare.steamstatic.com/client/installer/SteamSetup.exe";

/// Shown after the renderer's "Steam setup could not start: " prefix; the exit code goes to the log.
const WINDOWS_LAUNCH_FAILED: &str =
    "The Steam installer did not open (administrator permission was declined or the launch failed)";
const MAC_LAUNCH_FAILED: &str = "The Steam installer disk image did not open";

/// The operating system the setup behaves as. Injectable so a test replays all three on every host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientPlatform {
    Darwin,
    Linux,
    Win32,
}

impl ClientPlatform {
    /// The platform this binary runs on (any unix that is not macOS behaves as Linux, as the TS did).
    pub fn host() -> ClientPlatform {
        if cfg!(target_os = "macos") {
            ClientPlatform::Darwin
        } else if cfg!(windows) {
            ClientPlatform::Win32
        } else {
            ClientPlatform::Linux
        }
    }

    /// The platform word of a golden case (`darwin`, `linux`, `win32`).
    pub fn from_word(word: &str) -> Option<ClientPlatform> {
        match word {
            "darwin" => Some(ClientPlatform::Darwin),
            "linux" => Some(ClientPlatform::Linux),
            "win32" => Some(ClientPlatform::Win32),
            _ => None,
        }
    }
}

/// `STEAM_INSTALL_PATHS` of `constants.ts`: where a native Steam client lives on darwin and linux. A
/// leading `~/` is the home directory. win32 has no entry: it probes the configured Steam path.
pub const STEAM_INSTALL_PATHS: &[(ClientPlatform, &[&str])] = &[
    (ClientPlatform::Linux, &["/usr/bin/steam", "~/.steam/steam"]),
    (ClientPlatform::Darwin, &["/Applications/Steam.app"]),
];

/// The install-probe paths of `platform`, `~` expanded against `home`.
pub fn install_paths(platform: ClientPlatform, home: &Path) -> Vec<PathBuf> {
    STEAM_INSTALL_PATHS
        .iter()
        .filter(|(p, _)| *p == platform)
        .flat_map(|(_, paths)| paths.iter())
        .map(|path| match path.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(path),
        })
        .collect()
}

/// `ensureSteamClientReady`'s answer. `ready` mirrors `status == "ready"` (the install seam checks it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnsureReply {
    /// `ready`, `needs-install`, `needs-launch` or `invalid-app-id`.
    pub status: &'static str,
    pub ready: bool,
    pub error: Option<String>,
}

impl EnsureReply {
    fn of(status: &'static str) -> EnsureReply {
        EnsureReply {
            status,
            ready: status == "ready",
            error: None,
        }
    }

    /// The wire object: `error` is absent unless there is one, as in the TS reply.
    pub fn to_wire(&self) -> serde_json::Value {
        let mut wire = json!({ "status": self.status, "ready": self.ready });
        if let Some(error) = &self.error {
            wire["error"] = json!(error);
        }
        wire
    }
}

/// `startGuidedClientInstall`'s answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidedReply {
    /// `started`, `link-opened` or `error`.
    pub status: &'static str,
    pub error: Option<String>,
}

impl GuidedReply {
    fn of(status: &'static str) -> GuidedReply {
        GuidedReply {
            status,
            error: None,
        }
    }

    fn failed(error: impl Into<String>) -> GuidedReply {
        GuidedReply {
            status: "error",
            error: Some(error.into()),
        }
    }

    /// The wire object: `error` is absent unless there is one.
    pub fn to_wire(&self) -> serde_json::Value {
        let mut wire = json!({ "status": self.status });
        if let Some(error) = &self.error {
            wire["error"] = json!(error);
        }
        wire
    }
}

/// `defaultSteamPath`, read fresh on each question (the shell supplies it from `config.json`).
pub type SteamPathSetting = Arc<dyn Fn() -> Option<String> + Send + Sync>;
/// Whether a path exists. The default is the file system; a test answers for the fixed install paths so
/// the host's own Steam never decides a replay.
pub type ExistsProbe = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

/// The Steam client setup of one profile.
pub struct ClientSetup {
    platform: ClientPlatform,
    home: PathBuf,
    /// The Steam support directory (`steam_store`); the installer lands under `<it>/redist`.
    support_dir: PathBuf,
    default_steam_path: SteamPathSetting,
    spawn: Arc<dyn SpawnPort>,
    emitter: Arc<dyn Emitter>,
    exists: ExistsProbe,
    /// The guided install's installer fetch (kind `steam-client`), with its own whole-download memory.
    fetcher: PayloadFetcher,
}

/// The `kind` word of the guided Steam client install's progress frames.
pub const STEAM_CLIENT_KIND: &str = "steam-client";
/// The `kind` word of the bottled-Steam setup's progress frames (`downloadSetupPayload(deps, 'steam-bottle', ...)`).
pub const STEAM_BOTTLE_KIND: &str = "steam-bottle";

/// The one installer fetch of `setupDownloads.ts` (`downloadSetupPayload` and the `SetupPayloadMemory`), parameterized
/// by the frames' `kind`: the guided native client install uses [`STEAM_CLIENT_KIND`] and the bottled-Steam setup
/// [`STEAM_BOTTLE_KIND`] (96.3-08). Each fetcher has its own whole-download memory, so one kind's finished download
/// never stands for the other's. It is HTTPS only and downloads through the port's `.part`-then-rename.
pub struct PayloadFetcher {
    /// The frames' `kind` word.
    kind: &'static str,
    spawn: Arc<dyn SpawnPort>,
    emitter: Arc<dyn Emitter>,
    /// The size of the installer this fetcher downloaded whole, `None` until then. It is memory and not a
    /// marker file on purpose: a file found at the payload path may be what a killed or older GameLib
    /// left, and only a download this process finished is known to be whole. The lock is held for the
    /// whole download, so two starts never write the payload at once.
    downloaded: tokio::sync::Mutex<Option<u64>>,
}

impl PayloadFetcher {
    /// A fetcher whose progress frames carry `kind`, downloading through `spawn` and sending its frames through
    /// `emitter`.
    pub fn new(
        kind: &'static str,
        spawn: Arc<dyn SpawnPort>,
        emitter: Arc<dyn Emitter>,
    ) -> PayloadFetcher {
        PayloadFetcher {
            kind,
            spawn,
            emitter,
            downloaded: tokio::sync::Mutex::new(None),
        }
    }

    fn progress(&self, state: &str, bytes: u64, percent: u64) {
        self.emitter.emit(
            "steamSetupDownloadProgress",
            vec![json!({
                "kind": self.kind,
                "state": state,
                "bytes": bytes,
                "percent": percent,
            })],
        );
    }

    /// Downloads `url` to `dest` with the running / error / done progress frames of `setupDownloads.ts`.
    /// A URL that is not `https://` is refused before the first frame and before any request. The error
    /// frame carries the bytes and the percent of the last running frame (quick 261203-qas; 0 and 0 when
    /// no progress came), so it repeats what was last on the wire.
    async fn download_payload(&self, url: &str, dest: &Path) -> Result<(), String> {
        require_https(url)?;
        let last_bytes = AtomicU64::new(0);
        let last_percent = AtomicU64::new(0);
        self.progress("running", 0, 0);
        let on_progress = |received: u64, total: Option<u64>| {
            let percent = percent_of(received, total);
            last_bytes.store(received, Ordering::SeqCst);
            last_percent.store(percent, Ordering::SeqCst);
            self.progress("running", received, percent);
        };
        match self.spawn.download(url, dest, &on_progress).await {
            Ok(()) => {
                self.progress("done", last_bytes.load(Ordering::SeqCst), 100);
                Ok(())
            }
            Err(error) => {
                self.progress(
                    "error",
                    last_bytes.load(Ordering::SeqCst),
                    last_percent.load(Ordering::SeqCst),
                );
                Err(error)
            }
        }
    }

    /// Makes sure `dest` holds an installer this fetcher downloaded whole. The one that was finished here
    /// is kept while the file still has the size it had then (the installer may still be running on
    /// Windows, where a running exe cannot be replaced); anything else at `dest` is downloaded again. The
    /// lock is held to the end, so an overlapping start waits and then finds the finished file.
    pub async fn fetch(&self, url: &str, dest: &Path) -> Result<(), String> {
        let mut finished = self.downloaded.lock().await;
        if let Some(size) = *finished {
            if std::fs::metadata(dest).is_ok_and(|m| m.is_file() && m.len() == size) {
                return Ok(());
            }
        }
        // From here until the download is done nothing is remembered, so an abandoned call leaves none.
        *finished = None;
        self.download_payload(url, dest).await?;
        // `None` when the port left no file (nothing to compare with next time: download again).
        *finished = std::fs::metadata(dest)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len());
        Ok(())
    }
}

impl ClientSetup {
    pub fn new(
        platform: ClientPlatform,
        home: PathBuf,
        support_dir: PathBuf,
        default_steam_path: SteamPathSetting,
        spawn: Arc<dyn SpawnPort>,
        emitter: Arc<dyn Emitter>,
    ) -> ClientSetup {
        ClientSetup {
            platform,
            home,
            support_dir,
            default_steam_path,
            fetcher: PayloadFetcher::new(STEAM_CLIENT_KIND, spawn.clone(), emitter.clone()),
            spawn,
            emitter,
            exists: Arc::new(|path: &Path| path.exists()),
        }
    }

    /// Replaces the existence probe (tests).
    pub fn with_exists_probe(mut self, exists: ExistsProbe) -> ClientSetup {
        self.exists = exists;
        self
    }

    /// `defaultSteamPath` with every `'` removed, as both TS readers did; blank when unset.
    fn steam_root(&self) -> String {
        (self.default_steam_path)()
            .unwrap_or_default()
            .replace('\'', "")
    }

    /// Whether a Steam client is installed (`SteamUser.isSteamClientInstalled`).
    pub fn is_steam_client_installed(&self) -> bool {
        if self.platform == ClientPlatform::Win32 {
            let root = self.steam_root();
            // `Path::join("")` would probe a steam.exe relative to the working directory.
            if root.trim().is_empty() {
                return false;
            }
            return (self.exists)(&Path::new(&root).join("steam.exe"));
        }
        install_paths(self.platform, &self.home)
            .iter()
            .any(|path| (self.exists)(path))
    }

    /// True only when `steamapps/libraryfolders.vdf` exists under the configured Steam path. A read-only
    /// probe: the file is never created or written (T-21-21).
    fn has_library_folders_vdf(&self) -> bool {
        let vdf = Path::new(&self.steam_root())
            .join("steamapps")
            .join("libraryfolders.vdf");
        (self.exists)(&vdf)
    }

    /// Whether the Steam client this appId's native depot download needs is ready to adopt the manifest:
    /// installed and launched at least once.
    pub fn ensure_steam_client_ready(&self, app_id: &str) -> EnsureReply {
        // The same `^\d+$` rule as the steam:// URL builder (T-21-05, T-90-26).
        if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
            // Debug-formatted: a hostile id cannot forge a second log line.
            log::warn!("ensureSteamClientReady: rejected non-numeric appId {app_id:?} (T-21-05)");
            return EnsureReply {
                status: "invalid-app-id",
                ready: false,
                error: Some(format!("Invalid appId: \"{app_id}\"")),
            };
        }

        if !self.is_steam_client_installed() {
            log::info!(
                "ensureSteamClientReady: Steam client not installed — requesting guided install for appId {app_id} (D-10)"
            );
            self.emitter.emit(
                "steamClientSetupRequired",
                vec![json!({ "appName": app_id, "reason": "install" })],
            );
            return EnsureReply::of("needs-install");
        }

        if !self.has_library_folders_vdf() {
            log::info!(
                "ensureSteamClientReady: Steam installed but never launched (no libraryfolders.vdf) — requesting launch-once prompt for appId {app_id} (D-11)"
            );
            self.emitter.emit(
                "steamClientSetupRequired",
                vec![json!({ "appName": app_id, "reason": "launch-once" })],
            );
            return EnsureReply::of("needs-launch");
        }

        EnsureReply::of("ready")
    }

    /// On the user's consent, downloads the official native Steam installer and starts it non-silently.
    /// On win32 and macOS this answers for the launcher, never for the installer's lifetime.
    pub async fn start_guided_client_install(&self) -> GuidedReply {
        if self.platform == ClientPlatform::Linux {
            return match self.spawn.open_url(STEAM_DOWNLOAD_URL) {
                Ok(()) => GuidedReply::of("link-opened"),
                Err(error) => {
                    log::error!(
                        "startGuidedClientInstall: failed to open the Steam download page: {error}"
                    );
                    GuidedReply::failed(format!("Failed to open {STEAM_DOWNLOAD_URL}"))
                }
            };
        }

        let mac = self.platform == ClientPlatform::Darwin;
        let url = if mac {
            STEAM_MAC_INSTALLER_URL
        } else {
            STEAM_SETUP_EXE_URL
        };
        let dest_dir = self.support_dir.join("redist");
        let dest = dest_dir.join(if mac { "steam.dmg" } else { "SteamSetup.exe" });

        // Only an installer this process downloaded whole is launched; a file already at the path from an
        // earlier run or version is downloaded again first (quick 261203-7fy; the TS launched any file).
        let fetched = match std::fs::create_dir_all(&dest_dir) {
            Err(error) => Err(error.to_string()),
            Ok(()) => self.fetcher.fetch(url, &dest).await,
        };
        if let Err(error) = fetched {
            log::error!(
                "startGuidedClientInstall: failed to download the native Steam installer: {error}"
            );
            // `Error: ` is the JavaScript `String(error)` prefix the renderer has always shown.
            return GuidedReply::failed(format!(
                "Failed to download the Steam installer: Error: {error}"
            ));
        }

        // NON-SILENT (T-21-20): macOS opens the dmg (mount + Finder, the user drags it across); Windows
        // raises UAC through `Start-Process -Verb RunAs` (a direct spawn of the exe fails with EACCES,
        // D-UAT-17). No -Wait, no -ArgumentList and no silent flag: the call is bounded by the user's UAC
        // answer, not by the installer.
        let (launcher, argv, launch_failed) = if mac {
            (
                "open",
                vec![dest.to_string_lossy().into_owned()],
                MAC_LAUNCH_FAILED,
            )
        } else {
            ("powershell", powershell_argv(&dest), WINDOWS_LAUNCH_FAILED)
        };
        match self.spawn.spawn_helper(launcher, &argv).await {
            Ok(exit) if exit.code == Some(0) => {}
            Ok(exit) => {
                log::error!(
                    "startGuidedClientInstall: {launcher} exited with code {:?}",
                    exit.code
                );
                return GuidedReply::failed(launch_failed);
            }
            Err(error) => {
                log::error!(
                    "startGuidedClientInstall: failed to launch the native Steam installer through {launcher}: {error}"
                );
                return GuidedReply::failed(launch_failed);
            }
        }

        log::info!("startGuidedClientInstall: launched the native Steam installer non-silently");
        GuidedReply::of("started")
    }
}

/// Refuses anything that is not an `https://` URL, before a request is made (T-90-25).
fn require_https(url: &str) -> Result<(), String> {
    if url.starts_with("https://") {
        Ok(())
    } else {
        Err("refused: the installer URL is not https".to_string())
    }
}

/// `clampPercent`: rounded and clamped to 0..=100, and 0 when there is no usable total (the TS answered 0
/// for a non-finite percentage).
fn percent_of(received: u64, total: Option<u64>) -> u64 {
    match total {
        Some(total) if total > 0 => {
            let percent = received as f64 / total as f64 * 100.0;
            if percent.is_finite() {
                percent.round().clamp(0.0, 100.0) as u64
            } else {
                0
            }
        }
        _ => 0,
    }
}

/// A PowerShell single-quoted literal: nothing inside is expanded and every quote character is doubled.
/// Windows PowerShell 5.1 ends a single-quoted string at U+2018..U+201B as well as at `'`, so all five are
/// doubled and a value can neither close the literal early nor run as code. Twin of `toPowerShellLiteral`
/// (`src/backend/utils/powershellLiteral.ts`) and `POWERSHELL_SINGLE_QUOTES` in `gamelib-launch`.
fn to_powershell_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for c in value.chars() {
        out.push(c);
        if c == '\'' || ('\u{2018}'..='\u{201B}').contains(&c) {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// The argv of the Windows launch, byte for byte what `startGuidedClientInstall` passed to `powershell`.
fn powershell_argv(installer: &Path) -> Vec<String> {
    [
        "-NoProfile",
        "-NonInteractive",
        "Start-Process",
        "-FilePath",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain([to_powershell_literal(&installer.to_string_lossy())])
    .chain(
        ["-Verb", "RunAs", "-ErrorAction", "Stop"]
            .iter()
            .map(|s| s.to_string()),
    )
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{HelperExit, PortFuture};
    use std::collections::VecDeque;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;

    #[test]
    fn a_powershell_literal_doubles_all_five_quote_characters() {
        assert_eq!(
            to_powershell_literal("C:\\Users\\a b\\x.exe"),
            "'C:\\Users\\a b\\x.exe'"
        );
        assert_eq!(to_powershell_literal("it's"), "'it''s'");
        for c in ['\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'] {
            let value = format!("a{c}b");
            assert_eq!(to_powershell_literal(&value), format!("'a{c}{c}b'"));
        }
        // U+201C is not special inside a single-quoted string.
        assert_eq!(to_powershell_literal("a\u{201C}b"), "'a\u{201C}b'");
        // A value cannot close the literal and run code: every quote stays doubled.
        assert_eq!(to_powershell_literal("x'; calc; '"), "'x''; calc; '''");
    }

    #[test]
    fn the_windows_argv_is_runas_with_no_wait_and_no_silent_flag() {
        let argv = powershell_argv(Path::new("C:/s/SteamSetup.exe"));
        assert_eq!(
            argv,
            [
                "-NoProfile",
                "-NonInteractive",
                "Start-Process",
                "-FilePath",
                "'C:/s/SteamSetup.exe'",
                "-Verb",
                "RunAs",
                "-ErrorAction",
                "Stop"
            ]
        );
        assert!(!argv.iter().any(|a| a == "-Wait" || a == "-ArgumentList"));
    }

    #[test]
    fn only_an_https_url_passes() {
        assert!(require_https("https://cdn.cloudflare.steamstatic.com/x").is_ok());
        for url in [
            "http://example.com/x",
            "HTTPS://x",
            "ftp://x",
            "",
            "file:///x",
        ] {
            assert!(require_https(url).is_err(), "{url}");
        }
        for url in [
            STEAM_DOWNLOAD_URL,
            STEAM_MAC_INSTALLER_URL,
            STEAM_SETUP_EXE_URL,
        ] {
            assert!(require_https(url).is_ok());
        }
    }

    #[test]
    fn the_percent_is_rounded_clamped_and_zero_without_a_total() {
        assert_eq!(percent_of(1, Some(8)), 13); // 12.5 rounds up, as Math.round does
        assert_eq!(percent_of(2000, Some(1000)), 100);
        assert_eq!(percent_of(5, Some(0)), 0);
        assert_eq!(percent_of(5, None), 0);
        assert_eq!(percent_of(0, Some(10)), 0);
        assert_eq!(percent_of(10, Some(10)), 100);
    }

    #[test]
    fn install_paths_expand_the_home_and_win32_has_none() {
        let home = Path::new("/h");
        assert_eq!(
            install_paths(ClientPlatform::Linux, home),
            [PathBuf::from("/usr/bin/steam"), home.join(".steam/steam")]
        );
        assert_eq!(
            install_paths(ClientPlatform::Darwin, home),
            [PathBuf::from("/Applications/Steam.app")]
        );
        assert!(install_paths(ClientPlatform::Win32, home).is_empty());
    }

    /// A port that counts every call and fails the test's expectations by being counted.
    #[derive(Default)]
    struct CountingSpawn {
        downloads: AtomicUsize,
        spawns: AtomicUsize,
        opens: AtomicUsize,
    }

    impl SpawnPort for CountingSpawn {
        fn open_url(&self, _url: &str) -> Result<(), String> {
            self.opens.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn spawn_helper<'a>(
            &'a self,
            _program: &'a str,
            _argv: &'a [String],
        ) -> PortFuture<'a, Result<HelperExit, String>> {
            self.spawns.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(HelperExit { code: Some(0) }) })
        }
        fn download<'a>(
            &'a self,
            _url: &'a str,
            _dest: &'a Path,
            _progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
        ) -> PortFuture<'a, Result<(), String>> {
            self.downloads.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(()) })
        }
    }

    #[derive(Default)]
    struct CountingEmitter(AtomicUsize);

    impl Emitter for CountingEmitter {
        fn emit(&self, _channel: &str, _args: Vec<serde_json::Value>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[tokio::test]
    async fn an_http_url_is_refused_before_any_download_call_or_progress_frame() {
        let spawn = Arc::new(CountingSpawn::default());
        let emitter = Arc::new(CountingEmitter::default());
        for kind in [STEAM_CLIENT_KIND, STEAM_BOTTLE_KIND] {
            let fetcher = PayloadFetcher::new(kind, spawn.clone(), emitter.clone());
            let result = fetcher
                .fetch(
                    "http://cdn.example/steam.dmg",
                    Path::new("/s/redist/steam.dmg"),
                )
                .await;
            assert!(result.is_err(), "{kind}");
        }
        assert_eq!(spawn.downloads.load(Ordering::SeqCst), 0);
        assert_eq!(emitter.0.load(Ordering::SeqCst), 0);
        assert_eq!(spawn.spawns.load(Ordering::SeqCst), 0);
    }

    /// An emitter that keeps every frame it was sent.
    #[derive(Default)]
    struct Frames(Mutex<Vec<serde_json::Value>>);

    impl Emitter for Frames {
        fn emit(&self, channel: &str, args: Vec<serde_json::Value>) {
            assert_eq!(channel, "steamSetupDownloadProgress");
            self.0.lock().unwrap().extend(args);
        }
    }

    #[tokio::test]
    async fn a_fetcher_sends_frames_of_its_own_kind_and_remembers_its_own_download() {
        let home = tempfile::tempdir().unwrap();
        let dest = home.path().join("redist").join("SteamSetup.exe");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        for kind in [STEAM_CLIENT_KIND, STEAM_BOTTLE_KIND] {
            let port = FilePort::new(
                dest.clone(),
                vec![Dl::Whole(WHOLE), Dl::Whole(WHOLE)],
                Vec::new(),
            );
            let frames = Arc::new(Frames::default());
            let first = PayloadFetcher::new(kind, port.clone(), frames.clone());
            first
                .fetch(STEAM_SETUP_EXE_URL, &dest)
                .await
                .expect("downloads");
            // The same fetcher asked again finds the whole file it downloaded and downloads nothing.
            first
                .fetch(STEAM_SETUP_EXE_URL, &dest)
                .await
                .expect("reuses");
            assert_eq!(port.downloads(), 1, "{kind}: one download for two fetches");
            let sent = frames.0.lock().unwrap().clone();
            assert!(!sent.is_empty(), "{kind}");
            assert!(sent.iter().all(|f| f["kind"] == kind), "{kind}: {sent:?}");
            assert_eq!(
                sent.first()
                    .map(|f| (f["state"].clone(), f["bytes"].clone())),
                Some((json!("running"), json!(0))),
                "{kind}"
            );
            assert_eq!(sent.last().map(|f| f["state"].clone()), Some(json!("done")));

            // Another fetcher has its own memory: the file at the path is not one it downloaded, so it downloads.
            let second = PayloadFetcher::new(kind, port.clone(), frames.clone());
            second
                .fetch(STEAM_SETUP_EXE_URL, &dest)
                .await
                .expect("downloads again");
            assert_eq!(
                port.downloads(),
                2,
                "{kind}: a second instance remembers nothing"
            );
        }
    }

    #[tokio::test]
    async fn a_failed_bottle_download_sends_an_error_frame_of_its_kind() {
        let home = tempfile::tempdir().unwrap();
        let dest = home.path().join("SteamSetup.exe");
        let port = FilePort::new(dest.clone(), vec![Dl::Fails], Vec::new());
        let frames = Arc::new(Frames::default());
        let fetcher = PayloadFetcher::new(STEAM_BOTTLE_KIND, port, frames.clone());
        assert_eq!(
            fetcher.fetch(STEAM_SETUP_EXE_URL, &dest).await,
            Err("boom".to_string())
        );
        let sent = frames.0.lock().unwrap().clone();
        let states: Vec<_> = sent.iter().map(|f| f["state"].clone()).collect();
        assert_eq!(states, [json!("running"), json!("error")]);
        assert!(sent.iter().all(|f| f["kind"] == "steam-bottle"));
    }

    #[test]
    fn a_non_numeric_app_id_never_reaches_a_probe_or_an_emit() {
        let spawn = Arc::new(CountingSpawn::default());
        let emitter = Arc::new(CountingEmitter::default());
        let probed = Arc::new(AtomicUsize::new(0));
        let counter = probed.clone();
        let setup = ClientSetup::new(
            ClientPlatform::Darwin,
            PathBuf::from("/h"),
            PathBuf::from("/s"),
            Arc::new(|| None),
            spawn,
            emitter.clone(),
        )
        .with_exists_probe(Arc::new(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
            false
        }));
        for id in ["", "abc", "220; rm -rf", "../220", "-1", "22\n0", "２２０"] {
            let reply = setup.ensure_steam_client_ready(id);
            assert_eq!(reply.status, "invalid-app-id", "{id:?}");
            assert!(!reply.ready);
            assert_eq!(reply.error, Some(format!("Invalid appId: \"{id}\"")));
        }
        assert_eq!(probed.load(Ordering::SeqCst), 0);
        assert_eq!(emitter.0.load(Ordering::SeqCst), 0);
    }

    // 261203-7fy: only an installer this process downloaded whole is launched.

    /// One scripted download of [`FilePort`].
    #[derive(Clone, Copy)]
    enum Dl {
        /// Writes the whole file at once.
        Whole(&'static [u8]),
        /// Writes the first half, yields, then writes the rest: a download that is in flight for a while.
        Yielding(&'static [u8]),
        /// Fails and leaves `dest` as it was.
        Fails,
    }

    /// A port that really writes the payload and, when launched, reads what it would have launched.
    struct FilePort {
        payload: PathBuf,
        downloads: Mutex<VecDeque<Dl>>,
        exits: Mutex<VecDeque<i32>>,
        started: AtomicUsize,
        in_flight: AtomicUsize,
        most_in_flight: AtomicUsize,
        /// The payload's bytes at each launcher call (`None`: no file there).
        launched: Mutex<Vec<Option<Vec<u8>>>>,
        order: Mutex<Vec<&'static str>>,
    }

    impl FilePort {
        fn new(payload: PathBuf, downloads: Vec<Dl>, exits: Vec<i32>) -> Arc<FilePort> {
            Arc::new(FilePort {
                payload,
                downloads: Mutex::new(downloads.into()),
                exits: Mutex::new(exits.into()),
                started: AtomicUsize::new(0),
                in_flight: AtomicUsize::new(0),
                most_in_flight: AtomicUsize::new(0),
                launched: Mutex::new(Vec::new()),
                order: Mutex::new(Vec::new()),
            })
        }

        fn downloads(&self) -> usize {
            self.started.load(Ordering::SeqCst)
        }

        fn launches(&self) -> Vec<Option<Vec<u8>>> {
            self.launched.lock().unwrap().clone()
        }

        fn order(&self) -> Vec<&'static str> {
            self.order.lock().unwrap().clone()
        }
    }

    impl SpawnPort for FilePort {
        fn open_url(&self, _url: &str) -> Result<(), String> {
            Ok(())
        }
        fn spawn_helper<'a>(
            &'a self,
            _program: &'a str,
            _argv: &'a [String],
        ) -> PortFuture<'a, Result<HelperExit, String>> {
            self.order.lock().unwrap().push("launch");
            self.launched
                .lock()
                .unwrap()
                .push(std::fs::read(&self.payload).ok());
            let code = self.exits.lock().unwrap().pop_front().unwrap_or(0);
            Box::pin(async move { Ok(HelperExit { code: Some(code) }) })
        }
        fn download<'a>(
            &'a self,
            _url: &'a str,
            dest: &'a Path,
            _progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
        ) -> PortFuture<'a, Result<(), String>> {
            self.started.fetch_add(1, Ordering::SeqCst);
            self.order.lock().unwrap().push("download");
            let step = self
                .downloads
                .lock()
                .unwrap()
                .pop_front()
                .expect("a download the test did not script");
            Box::pin(async move {
                let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                self.most_in_flight.fetch_max(now, Ordering::SeqCst);
                let answer = match step {
                    Dl::Whole(bytes) => std::fs::write(dest, bytes).map_err(|e| e.to_string()),
                    Dl::Yielding(bytes) => {
                        let written = std::fs::write(dest, &bytes[..bytes.len() / 2]);
                        tokio::task::yield_now().await;
                        written
                            .and_then(|()| std::fs::write(dest, bytes))
                            .map_err(|e| e.to_string())
                    }
                    Dl::Fails => Err("boom".to_string()),
                };
                self.in_flight.fetch_sub(1, Ordering::SeqCst);
                answer
            })
        }
    }

    const WHOLE: &[u8] = b"a whole installer, every byte of it";
    const CUT: &[u8] = b"a cut inst";

    fn payload_of(platform: ClientPlatform, home: &Path) -> PathBuf {
        let name = if platform == ClientPlatform::Darwin {
            "steam.dmg"
        } else {
            "SteamSetup.exe"
        };
        home.join("steam_store").join("redist").join(name)
    }

    fn seed(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn guided_setup(platform: ClientPlatform, home: &Path, port: &Arc<FilePort>) -> ClientSetup {
        ClientSetup::new(
            platform,
            home.to_path_buf(),
            home.join("steam_store"),
            Arc::new(|| None),
            port.clone(),
            Arc::new(CountingEmitter::default()),
        )
    }

    const GUIDED_PLATFORMS: [ClientPlatform; 2] = [ClientPlatform::Darwin, ClientPlatform::Win32];

    #[tokio::test]
    async fn a_truncated_file_already_at_the_path_is_downloaded_again_before_the_launch() {
        for platform in GUIDED_PLATFORMS {
            let home = tempfile::tempdir().unwrap();
            let payload = payload_of(platform, home.path());
            seed(&payload, CUT);
            let port = FilePort::new(payload.clone(), vec![Dl::Whole(WHOLE)], vec![0]);
            let reply = guided_setup(platform, home.path(), &port)
                .start_guided_client_install()
                .await;
            assert_eq!(reply, GuidedReply::of("started"), "{platform:?}");
            assert_eq!(port.order(), ["download", "launch"], "{platform:?}");
            assert_eq!(port.launches(), [Some(WHOLE.to_vec())], "{platform:?}");
            assert_eq!(std::fs::read(&payload).unwrap(), WHOLE, "{platform:?}");
        }
    }

    #[tokio::test]
    async fn a_failed_download_launches_nothing_whatever_is_at_the_path() {
        for platform in GUIDED_PLATFORMS {
            let home = tempfile::tempdir().unwrap();
            let payload = payload_of(platform, home.path());
            seed(&payload, CUT);
            let port = FilePort::new(payload.clone(), vec![Dl::Fails, Dl::Whole(WHOLE)], vec![0]);
            let setup = guided_setup(platform, home.path(), &port);

            let reply = setup.start_guided_client_install().await;
            assert_eq!(
                reply,
                GuidedReply::failed("Failed to download the Steam installer: Error: boom"),
                "{platform:?}"
            );
            assert!(port.launches().is_empty(), "{platform:?}: nothing launched");

            // The next start downloads again, and only then launches.
            let reply = setup.start_guided_client_install().await;
            assert_eq!(reply, GuidedReply::of("started"), "{platform:?}");
            assert_eq!(port.order(), ["download", "download", "launch"]);
            assert_eq!(port.launches(), [Some(WHOLE.to_vec())], "{platform:?}");
        }
    }

    #[tokio::test]
    async fn a_second_start_launches_what_this_run_downloaded_unless_the_file_changed() {
        for platform in GUIDED_PLATFORMS {
            let home = tempfile::tempdir().unwrap();
            let payload = payload_of(platform, home.path());
            // The first launch is declined (a refused UAC prompt), the rest succeed.
            let port = FilePort::new(
                payload.clone(),
                vec![Dl::Whole(WHOLE), Dl::Whole(WHOLE), Dl::Whole(WHOLE)],
                vec![1, 0, 0, 0],
            );
            let setup = guided_setup(platform, home.path(), &port);

            assert_eq!(setup.start_guided_client_install().await.status, "error");
            assert_eq!(
                setup.start_guided_client_install().await,
                GuidedReply::of("started"),
                "{platform:?}"
            );
            assert_eq!(port.downloads(), 1, "{platform:?}: no second download");
            assert_eq!(port.launches().len(), 2, "{platform:?}");

            // The file was cut after it was finished: it is downloaded again.
            std::fs::write(&payload, CUT).unwrap();
            setup.start_guided_client_install().await;
            assert_eq!(port.downloads(), 2, "{platform:?}: a cut file");
            assert_eq!(port.launches()[2], Some(WHOLE.to_vec()), "{platform:?}");

            // The file was removed: it is downloaded again.
            std::fs::remove_file(&payload).unwrap();
            setup.start_guided_client_install().await;
            assert_eq!(port.downloads(), 3, "{platform:?}: a removed file");
            assert_eq!(port.launches()[3], Some(WHOLE.to_vec()), "{platform:?}");
        }
    }

    #[tokio::test]
    async fn two_overlapping_starts_share_one_download() {
        for platform in GUIDED_PLATFORMS {
            let home = tempfile::tempdir().unwrap();
            let payload = payload_of(platform, home.path());
            let port = FilePort::new(
                payload,
                vec![Dl::Yielding(WHOLE), Dl::Yielding(WHOLE)],
                vec![0, 0],
            );
            let setup = guided_setup(platform, home.path(), &port);

            let (first, second) = tokio::join!(
                setup.start_guided_client_install(),
                setup.start_guided_client_install()
            );
            assert_eq!(first, GuidedReply::of("started"), "{platform:?}");
            assert_eq!(second, GuidedReply::of("started"), "{platform:?}");
            assert_eq!(port.downloads(), 1, "{platform:?}: one download");
            assert_eq!(
                port.most_in_flight.load(Ordering::SeqCst),
                1,
                "{platform:?}: never two at once"
            );
            assert_eq!(
                port.launches(),
                [Some(WHOLE.to_vec()), Some(WHOLE.to_vec())],
                "{platform:?}: both launches see the whole file"
            );
        }
    }
}
