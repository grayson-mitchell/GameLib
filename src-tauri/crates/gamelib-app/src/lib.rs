//! The shell's pure app logic (Phase 98): the decisions the Node sidecar made, ported as pure functions and state
//! machines, each pinned to goldens recorded from the real TypeScript under `tests/fixtures/golden/<family>/`.
//!
//! A Tauri-free leaf crate: serde and serde_json only. Nothing here reads a clock, opens a socket, spawns a process or
//! starts a task, so the shell's shutdown contract (`gamelib_core::shutdown`, `gamelib-proc`) has nothing to hold in this
//! crate; the shell owns every timer and spawn and feeds the results back in as events.
//!
//! - [`app_update`]: the launch update's ask, download, end work, install, restart order over ports (99-03).
//! - [`clear_cache`]: Clear Cache's order of work over ports (98.2-23); the shell adapts it in `clear_cache_native.rs`.
//! - [`connectivity`]: the online monitor's state machine (98-04), wired into the shell by 98-09.
//! - [`store_embed`]: the in-app store embed's arg repacking and reply shaping (98-07), called by the shell's native handlers.
//! - [`exe_path`]: the `PATH` lookup behind `hasExecutable` (98.1-17), called by the shell's native handler.
//! - [`launch`]: Play's guard, arm choice, hide decision and reply settling (98.2-05), called by the shell's shared launch body.
//! - [`files`]: path containment, the folder-open classification and the disk-space reply (98-08), called by the shell's native handlers.
//! - [`game`]: the game page's `getGameInfo` reply shaping (98-10), called by the shell's native handlers; 98-11 and 98-12 add the other game channels.
//! - [`install_reconcile`]: the focus reconcile and its macOS 32-bit check over ports (98.2-17); the shell adapts it in
//!   `steam_reconcile.rs`.
//! - [`install_follow_up`]: the bounded passes that follow a focus reconcile, over a port; the shell adapts it in
//!   `steam_reconcile.rs`.
//! - [`import`]: the import orchestration over ports (98.2-12); the shell adapts it in `import_native.rs`.
//! - [`kill`]: Stop for every store over ports (98.3-09), and the Steam cascade the download queue shares.
//! - [`links`]: the `gamelib://` link decisions over ports (98.4-03); the shell adapts it in 98.4-07.
//! - [`mac32`]: the 32-bit macOS recovery offer over ports (98.3-11); the shell adapts it in `mac32_offers.rs`.
//! - [`oauth_capture`]: the sign-in capture's validation, redirect matcher, user agents and port-driven poll run (98.4-04); the
//!   shell adapts it in 98.4-10.
//! - [`app_shell`]: `frontendReady`'s boot work, the login background, the changelog and the releases reply over ports (98.4-04).
//! - [`boot_jobs`]: the boot sequence's releases fetch, anticheat, reconcile, Rosetta and boot-fact decisions (98.4-04).
//! - [`quit`]: the quit decision over ports (98.4-03): the fail-closed reads, the prompt and the teardown order.
//! - [`move_game`]: the move orchestration over ports (98.2-18, 98.2-19): the handler and every runner's move; the shell
//!   adapts it in `move_native.rs`.
//! - [`refresh`]: the library refresh orchestration over a per-runner port (98.2-15); the shell adapts it in `refresh_native.rs`.
//! - [`repair`]: Verify for every store over ports (98.3-08); the shell adapts it in `game_control_native.rs`.
//! - [`steam_actions`]: the appId guard and reply shaping of the game page's three Steam actions (98.2-04), called by the shell's native handlers.
//! - [`uninstall`]: the uninstall orchestration over ports and its guard order (98.2-08); the shell adapts it in 98.2-10.
//! - [`updates`]: the update check and auto-update orchestration over ports (98.2-21); the shell adapts it in
//!   `updates_native.rs`.

pub mod app_shell;
pub mod app_update;
pub mod boot_jobs;
pub mod clear_cache;
pub mod connectivity;
pub mod exe_path;
pub mod files;
pub mod game;
pub mod import;
pub mod install_follow_up;
pub mod install_reconcile;
pub mod kill;
pub mod launch;
pub mod links;
pub mod mac32;
pub mod move_game;
pub mod oauth_capture;
pub mod quit;
pub mod refresh;
pub mod repair;
pub mod steam_actions;
pub mod store_embed;
pub mod uninstall;
pub mod updates;

/// The operating system the shell runs on, for the decisions that differ by platform. The shell measures it; nothing here reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

impl Platform {
    /// The platform a golden names with Node's `process.platform` word (`darwin`, `win32`, `linux`); any other word is Linux, as
    /// every non-Mac non-Windows branch of the TypeScript was.
    pub fn from_node_name(name: &str) -> Platform {
        match name {
            "darwin" => Platform::Mac,
            "win32" => Platform::Windows,
            _ => Platform::Linux,
        }
    }
}

/// The level of a log line a pure module asks its ports to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Debug,
    Info,
    Warning,
    Error,
}
