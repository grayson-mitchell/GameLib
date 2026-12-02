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
//!   `needs-install` with the TS error text, emits nothing and probes nothing (T-21-05).
//! - [`ClientSetup::start_guided_client_install`]: linux links out to the Steam download page; darwin
//!   downloads the official dmg and `open`s it; win32 downloads `SteamSetup.exe` and runs it through
//!   PowerShell `Start-Process -Verb RunAs`, non-silently (D-10).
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

#![allow(dead_code)] // the guided half arrives with Task 2

use std::path::{Path, PathBuf};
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
    /// `ready`, `needs-install` or `needs-launch`.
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
                status: "needs-install",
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{HelperExit, PortFuture};
    use std::sync::atomic::{AtomicUsize, Ordering};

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
            assert_eq!(reply.status, "needs-install", "{id:?}");
            assert!(!reply.ready);
            assert_eq!(reply.error, Some(format!("Invalid appId: \"{id}\"")));
        }
        assert_eq!(probed.load(Ordering::SeqCst), 0);
        assert_eq!(emitter.0.load(Ordering::SeqCst), 0);
    }
}
