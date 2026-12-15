//! The gogdl argument builders: each command's argv, built the way the TypeScript call sites build their
//! `commandParts` arrays (Phase 92, D-13, T-92-60/61). The TS had no builder class: `library.ts`, `games.ts`,
//! `user.ts`, `redist.ts` and `helperBinaries` each wrote the array inline, so a [`GogdlCommand`] variant is one call
//! site and [`GogdlCommand::to_argv`] reproduces its array word for word. `golden/runner` (33 cases) and every other
//! golden family pin the non-launch words (`tests/golden_argv.rs`).
//!
//! `to_argv` is the argv after the two words the runner prepends, `--auth-config-path <auth.json>`
//! (`runRunnerCommand`, library.ts 1736-1756; 92-14's `run_gogdl`). Nothing here goes near a shell: a space or a
//! quote in a value is one argument.
//!
//! - **Order.** Each variant writes its words in the order of its TS array. `download` puts the DLC switch before
//!   `--lang`, then build, branch and workers; `update` puts the switch and `--lang` before the DLC list, workers,
//!   build and branch; `repair` ends in the one-word `-b=<build>`. `--password <text>` is last in every command that
//!   takes one.
//! - **Truthiness.** The TS tested `maxWorkers ? [...] : []`, `build ? [...] : []`, `branch ? [...] : []` and
//!   `privateBranchPassword.length`: a zero or NaN worker count, an empty build or branch and an empty password put
//!   no words in the argv, and the types here keep that rule in [`GogdlCommand::to_argv`] rather than at each call
//!   site. A value is otherwise written as given, `String(undefined)` included: a caller that hands over the text
//!   `undefined` gets `undefined` in the argv, as the TS did (recorded in the 92-13 SUMMARY quirk table).
//! - **Secrets.** The auth code and the branch password are [`Secret`]s: `Debug` prints `<redacted>`, and each sits
//!   directly after a word of `SENSITIVE_FLAGS` (`--code`, `--password`), which is the word the runner's redaction
//!   keys on (`gamelib_launch::runner::redact`). A test pins both.
//! - **Launch.** The launch options and the launcher arguments are raw texts split with the npm-faithful lexer
//!   (`gamelib_launch::builders::wrappers::split`, never the `shlex` crate: Pitfall 12). A quote left open or a
//!   trailing backslash is a refusal ([`ArgvRefusal`]) that names the setting and never the text; no GOG golden
//!   records the TS throw (npm shlex's own `Got EOF while in a quoted string` escaped after the user pressed Play).
//!   Resolving what goes into [`LaunchArgv`] (the executable precedence, the `--` drop, the REDmod swap) is 92-24's.
//! - **Save sync.** The direction word is a closed set ([`SaveSyncFlag`]): the four words gogdl reads. The TS passed
//!   any string (`sync--darwin--any-arg` in `golden/saves`), which the argv here cannot express; 92-22 fixes it at
//!   the op boundary.
//!
//! Every word is a vector element and the lexing is not a regular expression, so the pattern scan has nothing to read
//! here, but `golden_parsers.rs` still reads this file for a class shorthand.

use gamelib_launch::builders::wrappers::{split, ShlexError};
use gamelib_launch::hooks::SyncDirection;

use crate::parse::js;

/// Which setting a launch text came from, for the refusal's message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgvSetting {
    /// The launch option (`launchArguments.parameters`) the player picked.
    LaunchOptions,
    /// The game's `launcherArgs` setting.
    LauncherArgs,
}

impl ArgvSetting {
    /// The setting as a noun phrase, lower case: it follows "the" in a message and a log line.
    fn noun(self) -> &'static str {
        match self {
            ArgvSetting::LaunchOptions => "launch options",
            ArgvSetting::LauncherArgs => "launcher arguments",
        }
    }
}

/// Why the builder will not make an argv: a launch text does not split into words (T-92-61). The TS let npm shlex's
/// `Got EOF while in a quoted string` escape after the user confirmed the launch; Rust answers a fixed refusal that
/// says what is wrong and which setting it is about, and never echoes the text the user typed. Follows legendary's
/// 91.1-13 refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgvRefusal {
    pub setting: ArgvSetting,
    pub cause: ShlexError,
}

impl ArgvRefusal {
    /// The fixed answer text (a launch failure's message, a run error's text).
    pub fn message(self) -> String {
        let noun = self.setting.noun();
        let mut message = format!("The {noun} {}", self.cause.problem());
        // `The launch options ...`: capitalised once, the rest stays as the fixed literals wrote it.
        if let Some(first) = message.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        message
    }

    /// The fixed line the refusal is logged as.
    pub fn log_line(self) -> String {
        format!(
            "Not running gogdl: the {} {}",
            self.setting.noun(),
            self.cause.problem()
        )
    }
}

impl From<(ArgvSetting, ShlexError)> for ArgvRefusal {
    fn from((setting, cause): (ArgvSetting, ShlexError)) -> ArgvRefusal {
        ArgvRefusal { setting, cause }
    }
}

/// Text that must never be printed: the auth code and the private branch password. `Debug` is `<redacted>`; the one
/// way to the text is [`Secret::expose`], which [`GogdlCommand::to_argv`] calls to put it in the argv.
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

    /// The TS tested `.length`: an empty secret is no secret.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

/// The DLC choice of an install: `--skip-dlcs`, or `--with-dlcs --dlcs <ids joined by a comma>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dlcs {
    Skip,
    With(Vec<String>),
}

impl Dlcs {
    /// `installDlcs?.length ? With : Skip`: no ids is the skip switch.
    pub fn from_ids(ids: Vec<String>) -> Dlcs {
        if ids.is_empty() {
            Dlcs::Skip
        } else {
            Dlcs::With(ids)
        }
    }
}

/// `maxWorkers ? ['--max-workers', `${maxWorkers}`] : []`: a zero, NaN or absent count adds nothing.
fn push_workers(argv: &mut Vec<String>, max_workers: Option<f64>) {
    if let Some(workers) = max_workers.filter(|n| *n != 0.0 && !n.is_nan()) {
        argv.push("--max-workers".to_string());
        argv.push(js::number_text(workers));
    }
}

/// `x ? ['--flag', x] : []` over a text.
fn push_text(argv: &mut Vec<String>, flag: &str, value: Option<&str>) {
    if let Some(value) = value.filter(|v| !v.is_empty()) {
        argv.push(flag.to_string());
        argv.push(value.to_string());
    }
}

/// `if (privateBranchPassword.length) push('--password', password)`.
fn push_password(argv: &mut Vec<String>, password: Option<&Secret>) {
    if let Some(password) = password.filter(|p| !p.is_empty()) {
        argv.push("--password".to_string());
        argv.push(password.expose().to_string());
    }
}

/// `gogdl download` (games.ts 429-487): a first install.
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadArgs {
    pub app: String,
    /// `osx`, `windows` or `linux`, as the TS computed it.
    pub platform: String,
    pub path: String,
    pub support: String,
    pub dlcs: Dlcs,
    /// `String(installLanguage)`.
    pub lang: String,
    pub build: Option<String>,
    pub branch: Option<String>,
    pub max_workers: Option<f64>,
    pub password: Option<Secret>,
}

/// `gogdl repair` (games.ts 1070-1100): the data gogdl discards and re-reads from the manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct RepairArgs {
    pub app: String,
    pub platform: String,
    pub path: String,
    pub support: String,
    /// `--with-dlcs` or `--skip-dlcs` (`getCommandParameters().withDlcs`): no list.
    pub with_dlcs: bool,
    pub lang: String,
    /// `'-b=' + buildId`: the text after `-b=`.
    pub build_id: String,
    pub max_workers: Option<f64>,
    pub password: Option<Secret>,
}

/// `gogdl update` (games.ts 1520-1560). The DLC switch and the DLC list are separate: the TS emitted the switch from
/// one source and the list from another, so `--skip-dlcs ... --dlcs 111` is a recorded argv.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateArgs {
    pub app: String,
    pub platform: String,
    pub path: String,
    pub support: String,
    pub with_dlcs: bool,
    pub lang: String,
    /// `--dlcs <ids>` when there are any.
    pub dlcs: Vec<String>,
    pub max_workers: Option<f64>,
    pub build: Option<String>,
    pub branch: Option<String>,
    pub password: Option<Secret>,
}

/// `gogdl info` (library.ts 880-900).
#[derive(Debug, Clone, PartialEq)]
pub struct InfoArgs {
    pub app: String,
    pub os: String,
    /// The TS wrote `'null'` for "no branch"; the caller maps that to `None`.
    pub branch: Option<String>,
    pub build: Option<String>,
    pub password: Option<Secret>,
}

/// `gogdl redist` (redist.ts 200-212).
#[derive(Debug, Clone, PartialEq)]
pub struct RedistArgs {
    pub ids: Vec<String>,
    pub path: String,
    pub max_workers: Option<f64>,
}

/// The direction word of a `save-sync` (`syncSaves(arg, ...)`): the four gogdl reads, a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveSyncFlag {
    SkipUpload,
    SkipDownload,
    ForceUpload,
    ForceDownload,
}

impl SaveSyncFlag {
    /// Every word, in a fixed order.
    pub const ALL: [SaveSyncFlag; 4] = [
        SaveSyncFlag::SkipUpload,
        SaveSyncFlag::SkipDownload,
        SaveSyncFlag::ForceUpload,
        SaveSyncFlag::ForceDownload,
    ];

    /// The argv word.
    pub fn flag(self) -> &'static str {
        match self {
            SaveSyncFlag::SkipUpload => "--skip-upload",
            SaveSyncFlag::SkipDownload => "--skip-download",
            SaveSyncFlag::ForceUpload => "--force-upload",
            SaveSyncFlag::ForceDownload => "--force-download",
        }
    }

    /// The reverse of [`SaveSyncFlag::flag`]; `None` for any other text.
    pub fn from_word(word: &str) -> Option<SaveSyncFlag> {
        SaveSyncFlag::ALL.into_iter().find(|f| f.flag() == word)
    }
}

impl From<SyncDirection> for SaveSyncFlag {
    fn from(direction: SyncDirection) -> SaveSyncFlag {
        match direction {
            SyncDirection::SkipUpload => SaveSyncFlag::SkipUpload,
            SyncDirection::SkipDownload => SaveSyncFlag::SkipDownload,
        }
    }
}

/// `gogdl save-sync` (games.ts 1139-1156), one per save location.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveSyncArgs {
    pub location: String,
    pub app: String,
    pub os: String,
    /// `syncStore.get('<app>.<name>', '0')`: gogdl's last timestamp, passed back as text.
    pub ts: String,
    pub name: String,
    /// `None` is the empty word the TS pushed, which the runner drops (`sync--darwin--empty-arg`).
    pub flag: Option<SaveSyncFlag>,
}

/// What goes into a `gogdl launch` (games.ts 833-848, 926); building it from a game is 92-24's.
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchArgv {
    /// The resolved install path.
    pub install_path: String,
    /// `--override-exe <path>`, already resolved (alt exe, then the user's target, then a known fix).
    pub override_exe: Option<String>,
    /// The id of the game to run (the Cyberpunk mods swap is already done).
    pub app_id: String,
    /// `--wrapper ...` or the wine flags, already built.
    pub wine_flags: Vec<String>,
    /// `install.platform`; written lower-cased (`toLowerCase`).
    pub platform: String,
    /// The launch option's parameters text, raw: split with the npm lexer.
    pub launch_options: String,
    /// The known fix's launch arguments.
    pub known_fix_args: Vec<String>,
    /// The `launcherArgs` setting, raw: split with the npm lexer.
    pub launcher_args: String,
    /// The arguments the caller passed, verbatim.
    pub caller_args: Vec<String>,
    /// `--prefer-task 0`: the modded Cyberpunk launch.
    pub prefer_task: bool,
}

/// One gogdl invocation, before it becomes words.
#[derive(Debug, Clone, PartialEq)]
pub enum GogdlCommand {
    /// `--version`.
    Version,
    /// `auth`: print (and refresh) the stored credentials.
    Auth,
    /// `auth --code <code>`: the token exchange of a sign-in.
    AuthCode {
        code: Secret,
    },
    Info(InfoArgs),
    /// `import <folder>`.
    Import {
        folder: String,
    },
    Download(DownloadArgs),
    Repair(RepairArgs),
    Update(UpdateArgs),
    SaveSync(SaveSyncArgs),
    Redist(RedistArgs),
    Launch(LaunchArgv),
}

impl GogdlCommand {
    /// The first word of the argv: the gogdl subcommand (`--version` for [`GogdlCommand::Version`], which has none).
    pub fn subcommand(&self) -> &'static str {
        match self {
            GogdlCommand::Version => "--version",
            GogdlCommand::Auth | GogdlCommand::AuthCode { .. } => "auth",
            GogdlCommand::Info(_) => "info",
            GogdlCommand::Import { .. } => "import",
            GogdlCommand::Download(_) => "download",
            GogdlCommand::Repair(_) => "repair",
            GogdlCommand::Update(_) => "update",
            GogdlCommand::SaveSync(_) => "save-sync",
            GogdlCommand::Redist(_) => "redist",
            GogdlCommand::Launch(_) => "launch",
        }
    }

    /// The words after `--auth-config-path <auth.json>`. `Err` is the refusal for a launch text with an open quote or
    /// a trailing backslash.
    pub fn to_argv(&self) -> Result<Vec<String>, ArgvRefusal> {
        let mut argv = vec![self.subcommand().to_string()];
        match self {
            GogdlCommand::Version | GogdlCommand::Auth => {}
            GogdlCommand::AuthCode { code } => {
                argv.push("--code".to_string());
                argv.push(code.expose().to_string());
            }
            GogdlCommand::Info(a) => {
                argv.extend([a.app.clone(), "--os".to_string(), a.os.clone()]);
                push_text(&mut argv, "--branch", a.branch.as_deref());
                push_text(&mut argv, "--build", a.build.as_deref());
                push_password(&mut argv, a.password.as_ref());
            }
            GogdlCommand::Import { folder } => argv.push(folder.clone()),
            GogdlCommand::Download(a) => {
                argv.extend([
                    a.app.clone(),
                    "--platform".to_string(),
                    a.platform.clone(),
                    "--path".to_string(),
                    a.path.clone(),
                    "--support".to_string(),
                    a.support.clone(),
                ]);
                match &a.dlcs {
                    Dlcs::With(ids) if !ids.is_empty() => {
                        argv.extend([
                            "--with-dlcs".to_string(),
                            "--dlcs".to_string(),
                            ids.join(","),
                        ]);
                    }
                    _ => argv.push("--skip-dlcs".to_string()),
                }
                argv.extend(["--lang".to_string(), a.lang.clone()]);
                push_text(&mut argv, "--build", a.build.as_deref());
                push_text(&mut argv, "--branch", a.branch.as_deref());
                push_workers(&mut argv, a.max_workers);
                push_password(&mut argv, a.password.as_ref());
            }
            GogdlCommand::Repair(a) => {
                argv.extend([
                    a.app.clone(),
                    "--platform".to_string(),
                    a.platform.clone(),
                    "--path".to_string(),
                    a.path.clone(),
                    "--support".to_string(),
                    a.support.clone(),
                    dlc_switch(a.with_dlcs).to_string(),
                    "--lang".to_string(),
                    a.lang.clone(),
                    format!("-b={}", a.build_id),
                ]);
                push_workers(&mut argv, a.max_workers);
                push_password(&mut argv, a.password.as_ref());
            }
            GogdlCommand::Update(a) => {
                argv.extend([
                    a.app.clone(),
                    "--platform".to_string(),
                    a.platform.clone(),
                    "--path".to_string(),
                    a.path.clone(),
                    "--support".to_string(),
                    a.support.clone(),
                    dlc_switch(a.with_dlcs).to_string(),
                    "--lang".to_string(),
                    a.lang.clone(),
                ]);
                if !a.dlcs.is_empty() {
                    argv.extend(["--dlcs".to_string(), a.dlcs.join(",")]);
                }
                push_workers(&mut argv, a.max_workers);
                push_text(&mut argv, "--build", a.build.as_deref());
                push_text(&mut argv, "--branch", a.branch.as_deref());
                push_password(&mut argv, a.password.as_ref());
            }
            GogdlCommand::SaveSync(a) => {
                argv.extend([
                    a.location.clone(),
                    a.app.clone(),
                    "--os".to_string(),
                    a.os.clone(),
                    "--ts".to_string(),
                    a.ts.clone(),
                    "--name".to_string(),
                    a.name.clone(),
                ]);
                if let Some(flag) = a.flag {
                    argv.push(flag.flag().to_string());
                }
            }
            GogdlCommand::Redist(a) => {
                argv.extend([
                    "--ids".to_string(),
                    a.ids.join(","),
                    "--path".to_string(),
                    a.path.clone(),
                ]);
                push_workers(&mut argv, a.max_workers);
            }
            GogdlCommand::Launch(a) => {
                argv.push(a.install_path.clone());
                if let Some(exe) = &a.override_exe {
                    argv.extend(["--override-exe".to_string(), exe.clone()]);
                }
                argv.push(a.app_id.clone());
                argv.extend(a.wine_flags.iter().cloned());
                argv.extend(["--platform".to_string(), a.platform.to_lowercase()]);
                argv.extend(
                    split(&a.launch_options)
                        .map_err(|e| ArgvRefusal::from((ArgvSetting::LaunchOptions, e)))?,
                );
                argv.extend(a.known_fix_args.iter().cloned());
                argv.extend(
                    split(&a.launcher_args)
                        .map_err(|e| ArgvRefusal::from((ArgvSetting::LauncherArgs, e)))?,
                );
                argv.extend(a.caller_args.iter().cloned());
                if a.prefer_task {
                    argv.extend(["--prefer-task".to_string(), "0".to_string()]);
                }
            }
        }
        Ok(argv)
    }
}

fn dlc_switch(with_dlcs: bool) -> &'static str {
    if with_dlcs {
        "--with-dlcs"
    } else {
        "--skip-dlcs"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_launch::runner::redact::SENSITIVE_FLAGS;

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    fn download() -> DownloadArgs {
        DownloadArgs {
            app: "1".into(),
            platform: "osx".into(),
            path: "/g".into(),
            support: "/s/1".into(),
            dlcs: Dlcs::Skip,
            lang: "en-US".into(),
            build: None,
            branch: None,
            max_workers: None,
            password: None,
        }
    }

    #[test]
    fn download_skips_or_lists_dlcs_and_orders_build_branch_workers_password() {
        let skip = GogdlCommand::Download(download()).to_argv().unwrap();
        assert_eq!(
            skip,
            strings(&[
                "download",
                "1",
                "--platform",
                "osx",
                "--path",
                "/g",
                "--support",
                "/s/1",
                "--skip-dlcs",
                "--lang",
                "en-US"
            ])
        );
        let with = GogdlCommand::Download(DownloadArgs {
            dlcs: Dlcs::from_ids(strings(&["111", "222"])),
            build: Some("99".into()),
            branch: Some("b".into()),
            max_workers: Some(4.0),
            password: Some(Secret::new("pw")),
            ..download()
        })
        .to_argv()
        .unwrap();
        assert_eq!(
            with[8..],
            strings(&[
                "--with-dlcs",
                "--dlcs",
                "111,222",
                "--lang",
                "en-US",
                "--build",
                "99",
                "--branch",
                "b",
                "--max-workers",
                "4",
                "--password",
                "pw"
            ])
        );
    }

    #[test]
    fn only_a_truthy_worker_count_build_branch_and_password_make_words() {
        let argv = GogdlCommand::Download(DownloadArgs {
            build: Some(String::new()),
            branch: Some(String::new()),
            max_workers: Some(0.0),
            password: Some(Secret::new("")),
            ..download()
        })
        .to_argv()
        .unwrap();
        assert_eq!(argv.last().map(String::as_str), Some("en-US"));
        for n in [f64::NAN, 0.0, -0.0] {
            let mut words = Vec::new();
            push_workers(&mut words, Some(n));
            assert!(words.is_empty(), "{n}");
        }
        let mut words = Vec::new();
        push_workers(&mut words, Some(2.5));
        assert_eq!(words, strings(&["--max-workers", "2.5"]));
        // An empty DLC list is the skip switch.
        assert_eq!(Dlcs::from_ids(Vec::new()), Dlcs::Skip);
        let argv = GogdlCommand::Download(DownloadArgs {
            dlcs: Dlcs::With(Vec::new()),
            ..download()
        })
        .to_argv()
        .unwrap();
        assert!(argv.contains(&"--skip-dlcs".to_string()));
    }

    #[test]
    fn update_keeps_the_switch_and_the_list_apart() {
        let argv = GogdlCommand::Update(UpdateArgs {
            app: "1".into(),
            platform: "osx".into(),
            path: "/g".into(),
            support: "/s/1".into(),
            with_dlcs: false,
            lang: "en-US".into(),
            dlcs: strings(&["111"]),
            max_workers: Some(2.0),
            build: Some("77".into()),
            branch: Some("beta".into()),
            password: None,
        })
        .to_argv()
        .unwrap();
        assert_eq!(
            argv[8..],
            strings(&[
                "--skip-dlcs",
                "--lang",
                "en-US",
                "--dlcs",
                "111",
                "--max-workers",
                "2",
                "--build",
                "77",
                "--branch",
                "beta"
            ])
        );
    }

    #[test]
    fn repair_writes_the_build_as_one_word() {
        let argv = GogdlCommand::Repair(RepairArgs {
            app: "1".into(),
            platform: "linux".into(),
            path: "/g".into(),
            support: "/s/1".into(),
            with_dlcs: true,
            lang: "en-US".into(),
            build_id: "1000".into(),
            max_workers: None,
            password: Some(Secret::new("pw")),
        })
        .to_argv()
        .unwrap();
        assert_eq!(
            argv[8..],
            strings(&[
                "--with-dlcs",
                "--lang",
                "en-US",
                "-b=1000",
                "--password",
                "pw"
            ])
        );
    }

    #[test]
    fn info_save_sync_redist_import_auth_and_version_words() {
        let info = GogdlCommand::Info(InfoArgs {
            app: "1".into(),
            os: "windows".into(),
            branch: Some("beta".into()),
            build: Some("4242".into()),
            password: None,
        });
        assert_eq!(
            info.to_argv().unwrap(),
            strings(&["info", "1", "--os", "windows", "--branch", "beta", "--build", "4242"])
        );
        let sync = GogdlCommand::SaveSync(SaveSyncArgs {
            location: "/saves".into(),
            app: "1".into(),
            os: "osx".into(),
            ts: "0".into(),
            name: "saves".into(),
            flag: Some(SaveSyncFlag::SkipUpload),
        });
        assert_eq!(
            sync.to_argv().unwrap(),
            strings(&[
                "save-sync",
                "/saves",
                "1",
                "--os",
                "osx",
                "--ts",
                "0",
                "--name",
                "saves",
                "--skip-upload"
            ])
        );
        let redist = GogdlCommand::Redist(RedistArgs {
            ids: strings(&["ISI", "MSVC2017"]),
            path: "/r".into(),
            max_workers: Some(3.0),
        });
        assert_eq!(
            redist.to_argv().unwrap(),
            strings(&[
                "redist",
                "--ids",
                "ISI,MSVC2017",
                "--path",
                "/r",
                "--max-workers",
                "3"
            ])
        );
        assert_eq!(
            GogdlCommand::Import {
                folder: "/f".into()
            }
            .to_argv()
            .unwrap(),
            strings(&["import", "/f"])
        );
        assert_eq!(GogdlCommand::Auth.to_argv().unwrap(), strings(&["auth"]));
        assert_eq!(
            GogdlCommand::Version.to_argv().unwrap(),
            strings(&["--version"])
        );
    }

    #[test]
    fn a_secret_follows_a_sensitive_flag_and_never_prints() {
        let commands = [
            (
                GogdlCommand::AuthCode {
                    code: Secret::new("the-code"),
                },
                "the-code",
            ),
            (
                GogdlCommand::Info(InfoArgs {
                    app: "1".into(),
                    os: "osx".into(),
                    branch: None,
                    build: None,
                    password: Some(Secret::new("the-pass")),
                }),
                "the-pass",
            ),
            (
                GogdlCommand::Download(DownloadArgs {
                    password: Some(Secret::new("the-pass")),
                    ..download()
                }),
                "the-pass",
            ),
            (
                GogdlCommand::Update(UpdateArgs {
                    app: "1".into(),
                    platform: "osx".into(),
                    path: "/g".into(),
                    support: "/s".into(),
                    with_dlcs: false,
                    lang: "en-US".into(),
                    dlcs: Vec::new(),
                    max_workers: None,
                    build: None,
                    branch: None,
                    password: Some(Secret::new("the-pass")),
                }),
                "the-pass",
            ),
            (
                GogdlCommand::Repair(RepairArgs {
                    app: "1".into(),
                    platform: "osx".into(),
                    path: "/g".into(),
                    support: "/s".into(),
                    with_dlcs: false,
                    lang: "en-US".into(),
                    build_id: "1".into(),
                    max_workers: None,
                    password: Some(Secret::new("the-pass")),
                }),
                "the-pass",
            ),
        ];
        for (command, secret) in commands {
            let argv = command.to_argv().unwrap();
            let at = argv
                .iter()
                .position(|w| w == secret)
                .unwrap_or_else(|| panic!("{} has no secret word", command.subcommand()));
            assert_eq!(argv.iter().filter(|w| *w == secret).count(), 1);
            assert!(
                SENSITIVE_FLAGS.contains(&argv[at - 1].as_str()),
                "{}: the word before the secret is {}",
                command.subcommand(),
                argv[at - 1]
            );
            assert!(!format!("{command:?}").contains(secret));
            assert!(format!("{command:?}").contains("<redacted>"));
        }
        assert_eq!(format!("{:?}", Secret::new("x")), "<redacted>");
    }

    fn launch() -> LaunchArgv {
        LaunchArgv {
            install_path: "/g/Quest".into(),
            override_exe: None,
            app_id: "1000000001".into(),
            wine_flags: Vec::new(),
            platform: "OSX".into(),
            launch_options: String::new(),
            known_fix_args: Vec::new(),
            launcher_args: String::new(),
            caller_args: Vec::new(),
            prefer_task: false,
        }
    }

    #[test]
    fn launch_lexes_the_texts_and_orders_the_words() {
        let argv = GogdlCommand::Launch(LaunchArgv {
            override_exe: Some("bin/alt.exe".into()),
            wine_flags: strings(&["--wine", "/w/wine"]),
            launch_options: "--a \"b c\" 'd e'".into(),
            known_fix_args: strings(&["--fix"]),
            launcher_args: "--l \"m n\" o\\ p".into(),
            caller_args: strings(&["--from-caller", "k l"]),
            prefer_task: true,
            ..launch()
        })
        .to_argv()
        .unwrap();
        assert_eq!(
            argv,
            strings(&[
                "launch",
                "/g/Quest",
                "--override-exe",
                "bin/alt.exe",
                "1000000001",
                "--wine",
                "/w/wine",
                "--platform",
                "osx",
                "--a",
                "b c",
                "d e",
                "--fix",
                "--l",
                "m n",
                "o p",
                "--from-caller",
                "k l",
                "--prefer-task",
                "0"
            ])
        );
    }

    #[test]
    fn an_open_quote_or_a_lone_backslash_refuses_naming_only_the_setting() {
        let quote = GogdlCommand::Launch(LaunchArgv {
            launch_options: "--a \"secret b".into(),
            ..launch()
        })
        .to_argv()
        .unwrap_err();
        assert_eq!(quote.setting, ArgvSetting::LaunchOptions);
        assert_eq!(quote.cause, ShlexError::QuotedEof);
        assert_eq!(
            quote.message(),
            "The launch options have an unterminated quote"
        );
        let backslash = GogdlCommand::Launch(LaunchArgv {
            launcher_args: "--a secret\\".into(),
            ..launch()
        })
        .to_argv()
        .unwrap_err();
        assert_eq!(backslash.setting, ArgvSetting::LauncherArgs);
        assert_eq!(
            backslash.message(),
            "The launcher arguments end in a lone backslash"
        );
        assert_eq!(
            backslash.log_line(),
            "Not running gogdl: the launcher arguments end in a lone backslash"
        );
        for refusal in [quote, backslash] {
            assert!(!refusal.message().contains("secret"));
            assert!(!refusal.log_line().contains("secret"));
            assert!(!format!("{refusal:?}").contains("secret"));
        }
    }

    #[test]
    fn the_save_sync_words_are_the_closed_set_and_match_the_hook_directions() {
        for flag in SaveSyncFlag::ALL {
            assert_eq!(SaveSyncFlag::from_word(flag.flag()), Some(flag));
        }
        assert_eq!(
            SaveSyncFlag::from_word("--skip-upload --anything-at-all"),
            None
        );
        assert_eq!(SaveSyncFlag::from_word(""), None);
        for direction in [SyncDirection::SkipUpload, SyncDirection::SkipDownload] {
            assert_eq!(SaveSyncFlag::from(direction).flag(), direction.flag());
        }
    }

    #[test]
    fn a_recorded_literal_undefined_is_reproduced_when_passed() {
        let argv = GogdlCommand::Download(DownloadArgs {
            lang: "undefined".into(),
            ..download()
        })
        .to_argv()
        .unwrap();
        assert_eq!(argv.last().map(String::as_str), Some("undefined"));
    }

    #[test]
    fn the_platform_is_lower_cased_like_javascript() {
        let argv = GogdlCommand::Launch(LaunchArgv {
            platform: "Windows".into(),
            ..launch()
        })
        .to_argv()
        .unwrap();
        assert_eq!(argv[argv.len() - 1], "windows");
    }
}
