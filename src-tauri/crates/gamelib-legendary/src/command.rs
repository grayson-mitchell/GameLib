//! The legendary argument builder: `LegendaryLibraryManager.commandToArgsArray` (library.ts 925-983) in Rust
//! (Phase 91, D-13, T-91-25). Every Rust flow builds its argv here, and `golden/argv` (93 cases recorded from the
//! TypeScript) pins it.
//!
//! A [`LegendaryCommand`] is the subcommand, the positional words the subcommand's `switch` pushes in order, and
//! the ordered parameter list (every `-`-prefixed key of the TS object, in insertion order; a key that does not
//! start with `-` is not a parameter). [`LegendaryCommand::to_argv`] reproduces the builder:
//!
//! - the subcommand, then its positional words (the constructors fix the order the TS `switch` uses);
//! - `install`: when an SDL list is present and not empty, a bare `--install-tag=` and then one
//!   `--install-tag <tag>` per tag;
//! - `launch`: the launch options (`extra_arguments`) split with the npm-faithful lexer
//!   (`gamelib_launch::builders::wrappers::split`, never the `shlex` crate: Pitfall 12), a quote left open being
//!   a refusal (see [`ArgvRefusal`]);
//! - each parameter: `true` is the bare flag and `false` is skipped; a text (the empty one too) and a number
//!   (zero too) follow their key as the text itself or JS number text, one argv element each; NaN is no number
//!   and is skipped;
//! - `launch` with game arguments: `--` and then every game argument verbatim, so legendary never reads one as
//!   an option of its own.
//!
//! The argv is a vector and nothing here goes near a shell, so a space or quote in a value is one argument.
//!
//! Quirks fixed in Rust (91.1-13), each named in `golden/argv/deltas.json` and replayed in `golden_argv.rs`:
//! - `legendary-argv-unterminated-quote-in-launch-options-throws`: launch options with an open quote or a trailing
//!   backslash are refused with a fixed text ([`ArgvRefusal`]), which `call_args` logs and answers as
//!   [`crate::runner::RunError::Argv`], where the TS threw npm shlex's own message after the user pressed Play.
//!
//! - `legendary-argv-download-subcommand-has-no-positional`: `download` takes the app name like `install`
//!   ([`LegendaryCommand::download`]); the TS `switch` had no `case` for it (no call site uses it).
//!
//! - `legendary-argv-empty-sdl-list-emits-a-bare-install-tag`: an empty SDL list is treated as absent, so no
//!   bare `--install-tag=` (the TS `if (command.sdlList)` is true for `[]`; `install()` never passed one).
//!
//! - `legendary-argv-falsy-parameter-values-are-dropped`: the TS `if (!value) continue` lost `''` and `0` (a zero
//!   `--max-workers`); only `false` is skipped now, and the types of the flows decide which values are allowed.
//!   Each Rust call site that relied on the dropping guards the value itself (install's `--base-path`, the
//!   alternative executable of a launch).

use gamelib_launch::builders::wrappers::{split, ShlexError};

use crate::parse::js;

/// Why the builder will not make an argv: the launch options do not split into words (T-91.1-29). The TS let
/// npm shlex's `Got EOF while in a quoted string` escape after the user confirmed the launch; Rust answers a fixed
/// refusal that says what is wrong and which setting it is about, and never echoes the text the user typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgvRefusal {
    /// A quote in the launch options is never closed.
    UnterminatedQuote,
    /// The launch options end in a lone backslash.
    LoneBackslash,
}

impl ArgvRefusal {
    /// The fixed answer text (a launch failure's message, a run error's text).
    pub fn message(self) -> &'static str {
        match self {
            ArgvRefusal::UnterminatedQuote => "The launch options have an unterminated quote",
            ArgvRefusal::LoneBackslash => "The launch options end in a lone backslash",
        }
    }

    /// The fixed line the refusal is logged as.
    pub fn log_line(self) -> &'static str {
        match self {
            ArgvRefusal::UnterminatedQuote => {
                "Not running legendary: the launch options have an unterminated quote"
            }
            ArgvRefusal::LoneBackslash => {
                "Not running legendary: the launch options end in a lone backslash"
            }
        }
    }
}

impl From<ShlexError> for ArgvRefusal {
    fn from(error: ShlexError) -> ArgvRefusal {
        match error {
            ShlexError::QuotedEof => ArgvRefusal::UnterminatedQuote,
            ShlexError::EscapeEof => ArgvRefusal::LoneBackslash,
        }
    }
}

/// The value of a `-`-prefixed parameter.
#[derive(Debug, Clone, PartialEq)]
pub enum ParamValue {
    /// A boolean parameter: the bare flag for `true`, nothing for `false`.
    Flag(bool),
    /// A number, stringified as JS does (`16`, `0.5`, `0`); NaN is no number and is skipped.
    Number(f64),
    /// A text value, the empty one included.
    Text(String),
}

/// One legendary invocation, before it becomes words.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendaryCommand {
    pub subcommand: Option<String>,
    /// The words after the subcommand the TS `switch` pushes (app name, new base path, action, directory).
    pub positional: Vec<String>,
    /// Every `-`-prefixed parameter in the order the TS object held them; the base flags (`-y`, `-A`, ...) are
    /// parameters like any other and keep their place.
    pub params: Vec<(String, ParamValue)>,
    /// `launch` only: the user's launch options, split into words when truthy (non-empty).
    pub extra_arguments: Option<String>,
    /// `launch` only: the game's own arguments, put after `--`.
    pub game_arguments: Vec<String>,
    /// `install` only: the SDL tags; a non-empty list puts `--install-tag=` in the argv, an empty one is absent.
    pub sdl_list: Option<Vec<String>>,
}

impl LegendaryCommand {
    fn with(subcommand: Option<&str>, positional: Vec<String>) -> LegendaryCommand {
        LegendaryCommand {
            subcommand: subcommand.map(str::to_string),
            positional,
            params: Vec::new(),
            extra_arguments: None,
            game_arguments: Vec::new(),
            sdl_list: None,
        }
    }

    /// A command with no subcommand (only parameters, like `legendary -V`).
    pub fn without_subcommand() -> LegendaryCommand {
        LegendaryCommand::with(None, Vec::new())
    }

    /// A subcommand the builder gives no positional word: `list`, `status`, `cleanup`, `auth` and `egl-sync`.
    /// (`download` is not one: it takes the app name, [`LegendaryCommand::download`].)
    pub fn plain(subcommand: &str) -> LegendaryCommand {
        LegendaryCommand::with(Some(subcommand), Vec::new())
    }

    fn with_app(subcommand: &str, app_name: &str) -> LegendaryCommand {
        LegendaryCommand::with(Some(subcommand), vec![app_name.to_string()])
    }

    pub fn install(app_name: &str) -> LegendaryCommand {
        LegendaryCommand::with_app("install", app_name)
    }

    /// `download <app>`. The TS `commandToArgsArray` had no `case` for it and pushed no app name
    /// (`['download', '-y']`, delta `legendary-argv-download-subcommand-has-no-positional`); no call site uses it.
    pub fn download(app_name: &str) -> LegendaryCommand {
        LegendaryCommand::with_app("download", app_name)
    }

    pub fn launch(app_name: &str) -> LegendaryCommand {
        LegendaryCommand::with_app("launch", app_name)
    }

    pub fn update(app_name: &str) -> LegendaryCommand {
        LegendaryCommand::with_app("update", app_name)
    }

    pub fn info(app_name: &str) -> LegendaryCommand {
        LegendaryCommand::with_app("info", app_name)
    }

    pub fn sync_saves(app_name: &str) -> LegendaryCommand {
        LegendaryCommand::with_app("sync-saves", app_name)
    }

    pub fn uninstall(app_name: &str) -> LegendaryCommand {
        LegendaryCommand::with_app("uninstall", app_name)
    }

    pub fn repair(app_name: &str) -> LegendaryCommand {
        LegendaryCommand::with_app("repair", app_name)
    }

    /// `move <app> <new base path>`.
    pub fn move_game(app_name: &str, new_base_path: &str) -> LegendaryCommand {
        LegendaryCommand::with(
            Some("move"),
            vec![app_name.to_string(), new_base_path.to_string()],
        )
    }

    /// `eos-overlay <action>` (`install`, `update`, `remove`, `enable`, `disable`, `info`).
    pub fn eos_overlay(action: &str) -> LegendaryCommand {
        LegendaryCommand::with(Some("eos-overlay"), vec![action.to_string()])
    }

    /// `import <app> <installation directory>`.
    pub fn import(app_name: &str, installation_directory: &str) -> LegendaryCommand {
        LegendaryCommand::with(
            Some("import"),
            vec![app_name.to_string(), installation_directory.to_string()],
        )
    }

    /// Adds a parameter after the ones already set.
    pub fn param(mut self, key: &str, value: ParamValue) -> LegendaryCommand {
        self.params.push((key.to_string(), value));
        self
    }

    /// A boolean parameter set to `true`: the bare flag.
    pub fn flag(self, key: &str) -> LegendaryCommand {
        self.param(key, ParamValue::Flag(true))
    }

    pub fn text(self, key: &str, value: &str) -> LegendaryCommand {
        self.param(key, ParamValue::Text(value.to_string()))
    }

    pub fn number(self, key: &str, value: f64) -> LegendaryCommand {
        self.param(key, ParamValue::Number(value))
    }

    pub fn with_sdl_list(mut self, tags: Vec<String>) -> LegendaryCommand {
        self.sdl_list = Some(tags);
        self
    }

    pub fn with_extra_arguments(mut self, extra: &str) -> LegendaryCommand {
        self.extra_arguments = Some(extra.to_string());
        self
    }

    pub fn with_game_arguments(mut self, args: Vec<String>) -> LegendaryCommand {
        self.game_arguments = args;
        self
    }

    /// `commandToArgsArray`. `Err` is the refusal for launch options with an open quote or a trailing backslash
    /// (the TS threw npm shlex's `Error: <message>`).
    pub fn to_argv(&self) -> Result<Vec<String>, ArgvRefusal> {
        let subcommand = self.subcommand.as_deref().filter(|s| !s.is_empty());
        let mut argv: Vec<String> = Vec::new();
        if let Some(subcommand) = subcommand {
            argv.push(subcommand.to_string());
            argv.extend(self.positional.iter().cloned());
        }
        match subcommand {
            Some("install") => {
                if let Some(tags) = self.sdl_list.as_ref().filter(|tags| !tags.is_empty()) {
                    argv.push("--install-tag=".to_string());
                    for tag in tags {
                        argv.push("--install-tag".to_string());
                        argv.push(tag.clone());
                    }
                }
            }
            Some("launch") => {
                if let Some(extra) = self.extra_arguments.as_deref().filter(|e| !e.is_empty()) {
                    argv.extend(split(extra).map_err(ArgvRefusal::from)?);
                }
            }
            _ => {}
        }

        // Parameters: anything starting with `-`, unless it is `false` (or NaN, which is no number).
        for (key, value) in &self.params {
            if !key.starts_with('-') {
                continue;
            }
            match value {
                ParamValue::Flag(true) => argv.push(key.clone()),
                ParamValue::Flag(false) => {}
                ParamValue::Text(text) => {
                    argv.push(key.clone());
                    argv.push(text.clone());
                }
                ParamValue::Number(n) if n.is_nan() => {}
                ParamValue::Number(n) => {
                    argv.push(key.clone());
                    argv.push(js::number_text(*n));
                }
            }
        }

        // Passthrough game args go last, behind `--`.
        if subcommand == Some("launch") && !self.game_arguments.is_empty() {
            argv.push("--".to_string());
            argv.extend(self.game_arguments.iter().cloned());
        }
        Ok(argv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn install_puts_the_sdl_tags_before_the_parameters() {
        let command = LegendaryCommand::install("Fortnite")
            .with_sdl_list(strings(&["hd", "en"]))
            .text("--platform", "Windows")
            .flag("-y");
        assert_eq!(
            command.to_argv().unwrap(),
            strings(&[
                "install",
                "Fortnite",
                "--install-tag=",
                "--install-tag",
                "hd",
                "--install-tag",
                "en",
                "--platform",
                "Windows",
                "-y"
            ])
        );
    }

    #[test]
    fn an_empty_sdl_list_is_absent() {
        let command = LegendaryCommand::install("Fortnite")
            .with_sdl_list(Vec::new())
            .flag("-y");
        assert_eq!(
            command.to_argv().unwrap(),
            strings(&["install", "Fortnite", "-y"])
        );
    }

    #[test]
    fn download_takes_the_app_name_like_install() {
        let command = LegendaryCommand::download("Fortnite").flag("-y");
        assert_eq!(
            command.to_argv().unwrap(),
            strings(&["download", "Fortnite", "-y"])
        );
    }

    #[test]
    fn only_false_and_nan_are_dropped_and_numbers_print_as_js() {
        let command = LegendaryCommand::plain("list")
            .param("--a", ParamValue::Flag(false))
            .text("--b", "")
            .number("--c", 0.0)
            .number("--d", 16.0)
            .number("--e", 0.5)
            .number("--f", f64::NAN)
            .text("not-a-parameter", "x");
        assert_eq!(
            command.to_argv().unwrap(),
            strings(&["list", "--b", "", "--c", "0", "--d", "16", "--e", "0.5"])
        );
    }

    #[test]
    fn launch_splits_the_options_with_the_npm_lexer_and_puts_game_arguments_after_dashes() {
        let command = LegendaryCommand::launch("App")
            .with_extra_arguments("-a #-b 'c d'")
            .flag("--offline")
            .with_game_arguments(strings(&["", "it's"]));
        assert_eq!(
            command.to_argv().unwrap(),
            strings(&[
                "launch",
                "App",
                "-a",
                "#-b",
                "c d",
                "--offline",
                "--",
                "",
                "it's"
            ])
        );
    }

    #[test]
    fn an_open_quote_or_a_lone_backslash_is_a_fixed_refusal_that_echoes_nothing() {
        let quote = LegendaryCommand::launch("App")
            .with_extra_arguments("-a \"secret c")
            .to_argv()
            .unwrap_err();
        assert_eq!(quote, ArgvRefusal::UnterminatedQuote);
        assert_eq!(
            quote.message(),
            "The launch options have an unterminated quote"
        );
        let backslash = LegendaryCommand::launch("App")
            .with_extra_arguments("-a secret\\")
            .to_argv()
            .unwrap_err();
        assert_eq!(backslash, ArgvRefusal::LoneBackslash);
        for refusal in [quote, backslash] {
            assert!(!refusal.message().contains("secret"));
            assert!(!refusal.log_line().contains("secret"));
        }
    }

    #[test]
    fn the_options_and_sdl_list_only_count_for_their_own_subcommand() {
        let command = LegendaryCommand::plain("status")
            .with_extra_arguments("ignored")
            .with_sdl_list(strings(&["x"]))
            .with_game_arguments(strings(&["y"]));
        assert_eq!(command.to_argv().unwrap(), strings(&["status"]));
    }
}
