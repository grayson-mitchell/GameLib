//! The nile argument builders: each command's argv, built the way the TypeScript call sites build their
//! `commandParts` arrays (Phase 92.2-13, D-13). The TS had no builder class: `library.ts`, `games.ts` and `user.ts`
//! each wrote the array inline, so a [`NileCommand`] variant is one call site and [`NileCommand::argv`] reproduces
//! its array word for word. `golden/runner` (42 cases, 14 commands on three platforms) pins every word
//! (`tests/golden_argv.rs`).
//!
//! `argv` is the argument list after the nile binary. The runner adds `NILE_CONFIG_PATH` to the environment
//! (`runRunnerCommand`, library.ts 598-622), which is the caller's, not the command's. Nothing here goes near a
//! shell: a space or a quote in a value is one argument.
//!
//! - **Order.** Each variant writes its words in the order of its TS array: `install` is `install --base-path <path>
//!   [--max-workers <n>] <app>`, `update` is `update [--max-workers <n>] <app>`, `import` and `verify` are
//!   `<verb> --path <path> <app>`.
//! - **Truthiness.** The TS tested `maxWorkers ? [...] : []`, so a zero worker count (like an absent one) puts no
//!   words in the argv; [`NileCommand::argv`] keeps that rule here rather than at each call site.
//! - **Secrets.** The four `register` values are [`Secret`]s: `Debug` prints `<redacted>`. Each sits directly after
//!   its flag, which is the word the runner's redaction keys on.
//! - **Launch.** `nile launch` has its own builder (`nileLaunchCommandParts`, [`crate::launch::argv`]): the words depend on
//!   the wine flags, the wrappers and the known fix, so [`NileCommand::Launch`] carries the finished argv and the title
//!   `Launching <title>` names. It is the one command that starts the user's game, so it is the one `SpawnClass::Game` run
//!   ([`crate::runner::spawn_class_for`], D-17).

use gamelib_launch::runner::sanitize::LogSanitizer;

/// Text that must never be printed: the PKCE code, its verifier, the device serial and the client id.
/// `Debug` is `<redacted>`; the one way to the text is [`Secret::expose`], which [`NileCommand::argv`] calls.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: impl Into<String>) -> Secret {
        Secret(text.into())
    }

    /// The text, for the argv. Never log what this returns.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

/// One nile invocation, as the TypeScript sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NileCommand {
    /// `--version` (the version probe).
    Version,
    /// `library sync`.
    LibrarySync,
    /// `list-updates --json`.
    ListUpdates,
    /// `list-updates --json` as the sign-in probe runs it (`probeNileSession`, `runnerProbes.ts`): the same argv under
    /// its own abort id, the `Sign-in probe` log prefix, an observed stream and the error handler skipped.
    SignInProbe,
    /// `install --info --json <app>`.
    InstallInfo { app: String },
    /// `install --base-path <path> [--max-workers <n>] <app>`.
    Install {
        base_path: String,
        max_workers: Option<u32>,
        app: String,
    },
    /// `import --path <path> <app>`.
    Import { path: String, app: String },
    /// `verify --path <path> <app>`.
    Verify { path: String, app: String },
    /// `uninstall <app>`.
    Uninstall { app: String },
    /// `update --path <path> [--max-workers <n>] <app>`.
    Update {
        path: String,
        max_workers: Option<u32>,
        app: String,
    },
    /// `auth --login --non-interactive`: prints the PKCE login data.
    LoginData,
    /// `register --code .. --code-verifier .. --serial .. --client-id ..`.
    Register {
        code: Secret,
        code_verifier: Secret,
        serial: Secret,
        client_id: Secret,
    },
    /// `auth --logout`.
    Logout,
    /// `launch ...`: the argv `nileLaunchCommandParts` built (`launch/argv.rs`), the game it starts and its title (for the
    /// `Launching <title>` log prefix). The game outlives GameLib's helpers, so this run is `SpawnClass::Game`.
    Launch {
        argv: Vec<String>,
        app: String,
        title: String,
    },
}

/// The `--max-workers <n>` words: `maxWorkers ? [...] : []`, so zero is no words.
fn workers(max_workers: Option<u32>) -> Vec<String> {
    match max_workers {
        Some(n) if n != 0 => vec!["--max-workers".to_string(), n.to_string()],
        _ => Vec::new(),
    }
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_string()).collect()
}

/// The fixed ids [`NileCommand::abort_id`] gives the runs that belong to no game. They share the abort table with the app
/// names, so no app may be named one of them (92.2 review IN-05).
pub const FIXED_ABORT_IDS: [&str; 7] = [
    "nile-version",
    "nile-refresh",
    "nile-list-updates",
    "signin-probe-nile",
    "nile-auth",
    "nile-login",
    "nile-logout",
];

impl NileCommand {
    /// The argument list after the nile binary, word for word as the TS array.
    pub fn argv(&self) -> Vec<String> {
        match self {
            NileCommand::Version => words(&["--version"]),
            NileCommand::LibrarySync => words(&["library", "sync"]),
            NileCommand::ListUpdates | NileCommand::SignInProbe => {
                words(&["list-updates", "--json"])
            }
            NileCommand::InstallInfo { app } => {
                let mut argv = words(&["install", "--info", "--json"]);
                argv.push(app.clone());
                argv
            }
            NileCommand::Install {
                base_path,
                max_workers,
                app,
            } => {
                let mut argv = words(&["install", "--base-path"]);
                argv.push(base_path.clone());
                argv.extend(workers(*max_workers));
                argv.push(app.clone());
                argv
            }
            NileCommand::Import { path, app } => {
                let mut argv = words(&["import", "--path"]);
                argv.push(path.clone());
                argv.push(app.clone());
                argv
            }
            NileCommand::Verify { path, app } => {
                let mut argv = words(&["verify", "--path"]);
                argv.push(path.clone());
                argv.push(app.clone());
                argv
            }
            NileCommand::Uninstall { app } => vec!["uninstall".to_string(), app.clone()],
            // The TS named no folder. nile looks the installed one up by another id than it records it under, finds none and
            // updates its default folder.
            NileCommand::Update {
                path,
                max_workers,
                app,
            } => {
                let mut argv = words(&["update", "--path"]);
                argv.push(path.clone());
                argv.extend(workers(*max_workers));
                argv.push(app.clone());
                argv
            }
            NileCommand::LoginData => words(&["auth", "--login", "--non-interactive"]),
            NileCommand::Register {
                code,
                code_verifier,
                serial,
                client_id,
            } => vec![
                "register".to_string(),
                "--code".to_string(),
                code.expose().to_string(),
                "--code-verifier".to_string(),
                code_verifier.expose().to_string(),
                "--serial".to_string(),
                serial.expose().to_string(),
                "--client-id".to_string(),
                client_id.expose().to_string(),
            ],
            NileCommand::Logout => words(&["auth", "--logout"]),
            NileCommand::Launch { argv, .. } => argv.clone(),
        }
    }

    /// The id the abort table knows the run by (`abortId`): a fixed name for the account commands, the game id for
    /// the per-game ones. The details read has an id of its own beside the game's: the game page starts it, and under the
    /// game id it would have every op on the game refused as already running (delta `nile-install-info-has-its-own-abort-id`).
    /// No app name holds a `/`.
    pub fn abort_id(&self) -> String {
        match self {
            NileCommand::Version => "nile-version".to_string(),
            NileCommand::LibrarySync => "nile-refresh".to_string(),
            NileCommand::ListUpdates => "nile-list-updates".to_string(),
            NileCommand::SignInProbe => "signin-probe-nile".to_string(),
            NileCommand::LoginData => "nile-auth".to_string(),
            NileCommand::Register { .. } => "nile-login".to_string(),
            NileCommand::Logout => "nile-logout".to_string(),
            NileCommand::InstallInfo { app } => format!("{app}/install-info"),
            NileCommand::Install { app, .. }
            | NileCommand::Import { app, .. }
            | NileCommand::Verify { app, .. }
            | NileCommand::Uninstall { app }
            | NileCommand::Launch { app, .. }
            | NileCommand::Update { app, .. } => app.clone(),
        }
    }

    /// The `logMessagePrefix` the TS passes: a verb and the game id for the commands the player starts, none for the
    /// rest.
    pub fn log_prefix(&self) -> Option<String> {
        let (verb, app) = match self {
            NileCommand::Install { app, .. } => ("Installing", app),
            NileCommand::Import { app, .. } => ("Importing", app),
            NileCommand::Verify { app, .. } => ("Repairing", app),
            NileCommand::Uninstall { app } => ("Uninstalling", app),
            NileCommand::Update { app, .. } => ("Updating", app),
            NileCommand::SignInProbe => return Some("Sign-in probe".to_string()),
            NileCommand::Launch { title, .. } => return Some(format!("Launching {title}")),
            _ => return None,
        };
        Some(format!("{verb} {app}"))
    }

    /// The log sanitizer the TS names (`logSanitizer: 'nileAuth'`): the login-data call, whose stdout is the PKCE
    /// payload. The register argv is covered by the runner's flag redaction, and the TS named no sanitizer for it.
    pub fn sanitizer(&self) -> Option<LogSanitizer> {
        match self {
            NileCommand::LoginData => Some(LogSanitizer::NileAuth),
            _ => None,
        }
    }

    /// Whether the TS observes the run's output as it streams (`observe` with a stream id): the three commands whose
    /// output carries progress or a sync verdict.
    pub fn observes(&self) -> bool {
        matches!(
            self,
            NileCommand::Install { .. }
                | NileCommand::Update { .. }
                | NileCommand::LibrarySync
                | NileCommand::SignInProbe
        )
    }

    /// Whether the TS passes `skipErrorHandler: true`: only the sign-in probe, whose failures are its answer and not a
    /// dialog.
    pub fn skips_error_handler(&self) -> bool {
        matches!(self, NileCommand::SignInProbe)
    }
}
