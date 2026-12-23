//! The widening gate (96.3-03, D-04, STM-04, T-96.3-06): bottled Steam is not entered by any route that was not
//! already there, and its launch, uninstall and install each have one caller.
//!
//! **Why this exists.** Bottled Steam (the Windows Steam client in the shared `GameLibSteam` CrossOver bottle) is a
//! narrow fallback whose goal is elimination: only Steam DRM (CEG) justifies it, and every other title should run
//! through the bridge or natively. Porting its launch, install and uninstall to Rust (96.3) must not widen who gets
//! there. D-12 (97-04) narrowed the two non-DRM reasons: a title that failed this session now retries the bridge
//! (`FailedThisSession` answers `Route::Bridge`), and a 64-bit title without the 64-bit shim goes to the bridge too
//! (`Win64NoShim`). What still answers `Route::Bottle` is `UserForcedBottle` (the player's choice), `KnownBad` (CEG, the
//! one reason that justifies bottled Steam) and the WR-08 keep-bottled assignment for a title that already has bits in
//! the bottle. That set is pinned here, so a change that adds or removes a site is a deliberate edit of this gate,
//! never a silent one.
//!
//! **Four checks.**
//! 1. [`check`]: `route.rs` (comments and its test module removed) holds exactly the `Route::Bottle` sites above,
//!    one `LaunchRoute::BottledSteam`, one `InstallRoute::Bottle {` and one `UninstallRoute::Bottle`; every other
//!    source of this crate and of `gamelib-steambridge` holds none of them as an answer.
//! 2. [`check_callers`]: the reasons above decide which answers are bottled, and this pins the one call site that turns
//!    a `BottledSteam` answer into a bottled launch, over every non-test source of `src-tauri/src` and
//!    `src-tauri/crates/*/src` ([`ENTRY_POINTS`]). A new Rust or shell caller (and through the shell, any TS channel)
//!    cannot reach the bottled launch without failing here. 96.3-17 adds the other two entries that turn a bottle
//!    answer into bottled work, each to the one caller 96.3 gave it: the uninstall (`uninstall_bottle_directly`, from
//!    the `UninstallMode::Bottle` arm of `uninstall_native` in steaminstall's `uninstall.rs`, which
//!    `UninstallRoute::Bottle` in `uninstall_route.rs` reaches in process) and the install (`install_bottle`, the
//!    `InstallRoute::Bottle` arm in `install_route.rs`, which sends `"pollerSource": "bottle"` to the install crate's
//!    own decode, `PollerSource::Bottle` in steaminstall's `install.rs`).
//! 3. [`check_bottle_mode`]: the literal `"bottle"` sits inside the argument list of an `uninstall_native(` call exactly
//!    once, in `uninstall_route.rs`, so no other call site passes the bottle mode.
//! 4. [`check_decoders`]: a TS channel reaches Rust only through the shell, which check 2 scans, and no strict decoder a TS
//!    channel runs first holds the bottle word (PD-05, D-17). Both decoders left the generated `ipc_contract.rs` with their
//!    channels (`SteaminstallInstallArgsPollerSource` in 96.4-06, `SteaminstallUninstallNativeArgsMode` in 98.3-15); each is
//!    checked only if it returns. The
//!    in-process route path never runs those decoders (it decodes with the crate's own `UninstallMode` and
//!    `PollerSource`), so narrowing them does not touch it. A new `bottle` word in either enum fails here.
//!
//! The recordings under `tests/fixtures/golden/route` stay byte-identical to what the TypeScript recorded: every case
//! 97-04 changed is a documented delta (`route/deltas.json`), derived from its recording by the replay, never
//! re-recorded.

use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------------------------
// Reading a source the way the gate counts it
// ---------------------------------------------------------------------------------------------

/// `text` as the gate counts it: `//` comment lines removed, and everything from the first `#[cfg(test)]` line cut when
/// `cut_at_test_mod` says where the test code starts.
fn code_of(text: &str, cut: Cut) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut end = lines.len();
    for (index, line) in lines.iter().enumerate() {
        if line.trim() != "#[cfg(test)]" {
            continue;
        }
        let is_cut = match cut {
            // `route.rs`: its one `#[cfg(test)]` opens its test module.
            Cut::FirstCfgTest => true,
            // A source whose first `#[cfg(test)]` a `mod ` line follows (a test module, not a gated item).
            Cut::TestMod => lines
                .get(index + 1)
                .is_some_and(|next| next.trim_start().starts_with("mod ")),
        };
        if is_cut {
            end = index;
            break;
        }
    }
    lines[..end]
        .iter()
        .filter(|line| !line.trim_start().starts_with("//"))
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Clone, Copy)]
enum Cut {
    FirstCfgTest,
    TestMod,
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The byte offsets of `token` in `text` as a word: the characters either side are not identifier characters, so
/// `Route::Bottle` is not `LaunchRoute::Bottle` and not `Route::BottledSteam`, and `launch::play` is not
/// `gamelib_launch::play` or `launch::play_with`.
fn word_hits(text: &str, token: &str) -> Vec<usize> {
    text.match_indices(token)
        .filter(|(at, _)| {
            let before = text[..*at].chars().next_back();
            let after = text[*at + token.len()..].chars().next();
            !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
        })
        .map(|(at, _)| at)
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The widening check
// ---------------------------------------------------------------------------------------------

/// The reasons that may answer `Route::Bottle` through `to(...)` (D-04, narrowed by D-12 in 97-04).
const BOTTLE_REASONS: [&str; 2] = ["UserForcedBottle", "KnownBad"];

/// The pinned shape of `route.rs`'s non-test code. `Err` names what differs.
fn check(route_source: &str) -> Result<(), String> {
    let text = code_of(route_source, Cut::FirstCfgTest);
    let mut reasons: Vec<String> = Vec::new();
    let mut keep_bottled = 0usize;
    for at in word_hits(&text, "Route::Bottle") {
        let before = text[..at].trim_end();
        let after = text[at + "Route::Bottle".len()..].trim_start();
        if before.ends_with("to(") {
            // `to(Route::Bottle, RouteReason::<Reason>, ...)`.
            let rest = after.strip_prefix(',').map(str::trim_start).unwrap_or("");
            let reason: String = rest
                .strip_prefix("RouteReason::")
                .map(|r| r.chars().take_while(|c| is_ident(*c)).collect())
                .unwrap_or_default();
            reasons.push(reason);
        } else if before.ends_with("verdict.route =") && after.starts_with(';') {
            keep_bottled += 1;
        } else {
            let line = text[..at].lines().count();
            return Err(format!(
                "a `Route::Bottle` that is neither a `to(...)` answer nor the WR-08 keep-bottled assignment (line {line} of the code)"
            ));
        }
    }
    let mut wanted: Vec<String> = BOTTLE_REASONS.iter().map(|r| (*r).to_string()).collect();
    wanted.sort();
    let mut got = reasons.clone();
    got.sort();
    if got != wanted {
        return Err(format!(
            "the reasons that answer `Route::Bottle` are {reasons:?}, not exactly {BOTTLE_REASONS:?} (D-04: the route is not widened)"
        ));
    }
    if keep_bottled != 1 {
        return Err(format!(
            "{keep_bottled} WR-08 `verdict.route = Route::Bottle;` sites, not exactly 1"
        ));
    }
    for (token, what) in [
        ("LaunchRoute::BottledSteam", "LaunchRoute::BottledSteam"),
        ("InstallRoute::Bottle", "InstallRoute::Bottle {"),
        ("UninstallRoute::Bottle", "UninstallRoute::Bottle"),
    ] {
        let count = word_hits(&text, token).len();
        if count != 1 {
            return Err(format!("{count} constructors of `{what}`, not exactly 1"));
        }
    }
    Ok(())
}

/// A source other than `route.rs` constructs a bottled answer: `= Route::Bottle` or `Ok(LaunchRoute::BottledSteam)`.
fn check_elsewhere(path: &str, source: &str) -> Result<(), String> {
    let text = code_of(source, Cut::TestMod);
    let assigns = word_hits(&text, "Route::Bottle")
        .into_iter()
        .filter(|at| text[..*at].trim_end().ends_with('='))
        .count();
    if assigns != 0 {
        return Err(format!("{path} assigns `Route::Bottle`"));
    }
    if text.contains("Ok(LaunchRoute::BottledSteam)") {
        return Err(format!("{path} answers `Ok(LaunchRoute::BottledSteam)`"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The caller check
// ---------------------------------------------------------------------------------------------

/// The bottled entry points and where each may be named: `(token, [(file relative to src-tauri, exact count)])`. A file
/// absent from a row's counts must hold none; a counted file must hold exactly its count.
///
/// The counts are what 96.3-11 and 96.3-13 built, measured over the non-test code of each file (comment lines removed,
/// each file cut at its test module): a count includes the function's own definition and a `use` of it, so a second
/// call, a second `use` or a second definition each fail.
const ENTRY_POINTS: &[(&str, &[(&str, usize)])] = &[
    // The bottled launch, which a `BottledSteam` route answer turns into (`RustTerminals::bottled_steam`).
    (
        "launch::play",
        &[("crates/gamelib-steamlaunch/src/play.rs", 1)],
    ),
    // The bare `dispatch` was deleted (96.3 review IN-01); `dispatch_with` is what `play` and the golden replay call, so no
    // file may name `launch::dispatch`.
    ("launch::dispatch", &[]),
    // The bottled uninstall (96.3-11): the definition in `bottle_delete.rs`, and in `uninstall.rs` the `use`, the early
    // answer for a `Bottle` mode and the total-match arm. No other file names it.
    (
        "uninstall_bottle_directly",
        &[
            ("crates/gamelib-steaminstall/src/bottle_delete.rs", 1),
            ("crates/gamelib-steaminstall/src/uninstall.rs", 3),
        ],
    ),
    // The mode that selects it: the early `if` and the match arm, both in `uninstall.rs`. (`uninstall_route.rs` passes
    // the word `bottle`, which `check_bottle_mode` pins, not this constructor.)
    (
        "UninstallMode::Bottle",
        &[("crates/gamelib-steaminstall/src/uninstall.rs", 2)],
    ),
    // The bottled install (96.3-13): the `InstallRoute::Bottle` arm's function, its definition and its one call.
    (
        "install_bottle",
        &[("crates/gamelib-steamlaunch/src/install_route.rs", 2)],
    ),
    // The word that arm sends to the install crate, and the crate's own decode of it.
    (
        "\"pollerSource\": \"bottle\"",
        &[("crates/gamelib-steamlaunch/src/install_route.rs", 1)],
    ),
    (
        "PollerSource::Bottle",
        &[("crates/gamelib-steaminstall/src/install.rs", 1)],
    ),
];

/// The mode word `uninstall_native(` takes for the bottled uninstall, and the one file that passes it.
const BOTTLE_MODE_WORD: &str = "\"bottle\"";
const BOTTLE_MODE_CALLER: &str = "crates/gamelib-steamlaunch/src/uninstall_route.rs";

/// The two generated decoders a TS channel runs first, and the file that holds them.
const GENERATED_CONTRACT: &str = "src/ipc_contract.rs";
/// No strict decoder a TS channel runs first is left (98.3-15 retired the last, `steaminstall_uninstall_native`, and its enum
/// left the generated contract with it).
const REQUIRED_DECODER_ENUMS: [&str; 0] = [];
/// 96.4-06 retired the `steaminstall_install` channel, and its decoder with it; 98.3-15 retired `steaminstall_uninstall_native`
/// and its decoder. A channel that came back would bring its enum back, so each is checked when present and its absence is
/// the expected state.
const OPTIONAL_DECODER_ENUMS: [&str; 2] = [
    "SteaminstallInstallArgsPollerSource",
    "SteaminstallUninstallNativeArgsMode",
];
/// Both names, for the planted-variant self-test.
#[cfg(test)]
const STRICT_DECODER_ENUMS: [&str; 2] = [
    "SteaminstallInstallArgsPollerSource",
    "SteaminstallUninstallNativeArgsMode",
];

/// A `use` group or glob from the bottled launch module that would hide an entry's path token: `bottled::launch::{...}`
/// naming an entry's function (or a glob), `bottled::{... launch ...}`, an alias `bottled::launch as x`, and, inside
/// `bottled/`, `launch::{...}` or `launch::*`.
fn hidden_import(path: &str, text: &str) -> Option<String> {
    let entry_functions = ["play", "dispatch"];
    let group_after = |marker: &str| -> Vec<String> {
        text.match_indices(marker)
            .map(|(at, _)| {
                let rest = &text[at + marker.len()..];
                rest.split_once('}')
                    .map_or(rest, |(inside, _)| inside)
                    .to_string()
            })
            .collect()
    };
    let names_entry = |group: &str| {
        entry_functions
            .iter()
            .any(|f| !word_hits(group, f).is_empty())
    };
    for group in group_after("bottled::launch::{") {
        if names_entry(&group) {
            return Some(format!(
                "{path}: a `use` group from `bottled::launch` names an entry"
            ));
        }
    }
    if text.contains("bottled::launch::*") {
        return Some(format!("{path}: a glob import from `bottled::launch`"));
    }
    if text.contains("bottled::launch as ") {
        return Some(format!("{path}: an alias of `bottled::launch`"));
    }
    for group in group_after("bottled::{") {
        if !word_hits(&group, "launch").is_empty() {
            return Some(format!(
                "{path}: a `use` group from `bottled` names `launch`"
            ));
        }
    }
    if path.contains("/bottled/") {
        for group in group_after("launch::{") {
            if names_entry(&group) {
                return Some(format!(
                    "{path}: a `use` group from `launch` names an entry"
                ));
            }
        }
        if text.contains("launch::*") {
            return Some(format!("{path}: a glob import from `launch`"));
        }
    }
    None
}

/// Every entry's callers across `files` (`(path relative to src-tauri, source)`): each file holds exactly its row's
/// count, no `use` hides the path token.
fn check_callers(files: &[(&str, &str)]) -> Result<(), String> {
    for (path, source) in files {
        let text = code_of(source, Cut::TestMod);
        if let Some(problem) = hidden_import(path, &text) {
            return Err(problem);
        }
        for (token, counts) in ENTRY_POINTS {
            let want = counts
                .iter()
                .find(|(file, _)| file == path)
                .map_or(0, |(_, n)| *n);
            let got = word_hits(&text, token).len();
            if got != want {
                return Err(format!(
                    "{path} names `{token}` {got} time(s), exactly {want} allowed: a new caller of a bottled entry point (D-04)"
                ));
            }
        }
    }
    for (token, counts) in ENTRY_POINTS {
        for (file, n) in *counts {
            if *n > 0 && !files.iter().any(|(path, _)| path == file) {
                return Err(format!(
                    "{file} is not among the sources walked, but `{token}` is expected there"
                ));
            }
        }
    }
    Ok(())
}

/// The text of every `uninstall_native(` call's argument list in `text`, read through the matching `)` across lines:
/// parentheses nest, and a string literal (with its escapes) and a char literal are skipped whole.
fn uninstall_native_argument_lists(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut lists = Vec::new();
    for at in word_hits(text, "uninstall_native") {
        let mut i = at + "uninstall_native".len();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if bytes.get(i) != Some(&b'(') {
            continue;
        }
        let start = i + 1;
        let mut depth = 1usize;
        i = start;
        while i < bytes.len() && depth > 0 {
            match bytes[i] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'"' => {
                    i += 1;
                    while i < bytes.len() && bytes[i] != b'"' {
                        if bytes[i] == b'\\' {
                            i += 1;
                        }
                        i += 1;
                    }
                }
                b'\'' => {
                    // A char literal (`'('`, `'\\n'`), not a lifetime: skip to its closing quote when one is near.
                    let close = if bytes.get(i + 1) == Some(&b'\\') {
                        i + 3
                    } else {
                        i + 2
                    };
                    if bytes.get(close) == Some(&b'\'') {
                        i = close;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        lists.push(text[start..i.saturating_sub(1).max(start)].to_string());
    }
    lists
}

/// How many `uninstall_native(` calls in `text` pass the literal `"bottle"` among their arguments.
fn bottle_mode_calls(text: &str) -> usize {
    uninstall_native_argument_lists(text)
        .iter()
        .filter(|args| !word_hits(args, BOTTLE_MODE_WORD).is_empty())
        .count()
}

/// The bottle mode word is passed to `uninstall_native(` exactly once across `files` (`(path relative to src-tauri,
/// source)`), by `uninstall_route.rs`: any other call that names it is a second way into the bottled uninstall.
fn check_bottle_mode(files: &[(&str, &str)]) -> Result<(), String> {
    let mut seen_caller = false;
    for (path, source) in files {
        let calls = bottle_mode_calls(&code_of(source, Cut::TestMod));
        if *path == BOTTLE_MODE_CALLER {
            seen_caller = true;
            if calls != 1 {
                return Err(format!(
                    "{path} passes the bottle mode to `uninstall_native(` {calls} time(s), exactly 1 allowed (D-04)"
                ));
            }
        } else if calls != 0 {
            return Err(format!(
                "{path} passes the bottle mode to `uninstall_native(`: only {BOTTLE_MODE_CALLER} may (D-04: the route is not widened)"
            ));
        }
    }
    if !seen_caller {
        return Err(format!(
            "{BOTTLE_MODE_CALLER} is not among the sources walked, but it is the one caller of the bottle mode"
        ));
    }
    Ok(())
}

/// The body of `enum name { ... }` in the generated contract: from the enum line to the first line that is a bare `}`.
fn enum_body<'a>(contract: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!("enum {name} ");
    let start = contract.find(&marker)?;
    let rest = &contract[start..];
    let end = rest.find("\n}")?;
    Some(&rest[..end])
}

/// No strict decoder a TS channel runs first holds `"bottle"` (PD-05, D-17). Neither enum is in the contract now: the install's
/// left with its channel (96.4-06), the uninstall's with its channel (98.3-15); if either is back it is checked.
fn check_decoders(contract: &str) -> Result<(), String> {
    let optional_present = OPTIONAL_DECODER_ENUMS
        .iter()
        .filter(|name| enum_body(contract, name).is_some());
    for name in REQUIRED_DECODER_ENUMS.iter().chain(optional_present) {
        let Some(body) = enum_body(contract, name) else {
            return Err(format!(
                "`enum {name}` is not in the generated contract: the decoder check reads nothing"
            ));
        };
        if body.contains(BOTTLE_MODE_WORD) {
            return Err(format!(
                "`enum {name}` holds the word \"bottle\": a TS channel could name the bottled install or uninstall (D-04, PD-05)"
            ));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The real tree
// ---------------------------------------------------------------------------------------------

fn src_tauri() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("src-tauri exists two levels above the crate")
}

/// Every `.rs` under `dir`, recursively.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// The non-test sources of `src-tauri/src` and of every `src-tauri/crates/*/src`, as `(relative path, text)`.
fn walked_sources() -> Vec<(String, String)> {
    let root = src_tauri();
    let mut roots = vec![root.join("src")];
    if let Ok(crates) = fs::read_dir(root.join("crates")) {
        let mut crates: Vec<PathBuf> = crates.flatten().map(|e| e.path()).collect();
        crates.sort();
        roots.extend(crates.into_iter().map(|c| c.join("src")));
    }
    let mut files = Vec::new();
    for dir in roots {
        rust_files(&dir, &mut files);
    }
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(&root)
                .expect("under src-tauri")
                .to_string_lossy()
                .replace('\\', "/");
            let text =
                fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {relative}: {e}"));
            (relative, text)
        })
        .collect()
}

#[test]
fn route_rs_answers_bottled_steam_for_exactly_the_narrowed_reasons_and_wr_08() {
    let route = src_tauri().join("crates/gamelib-steamlaunch/src/route.rs");
    let source = fs::read_to_string(&route).expect("route.rs");
    check(&source).unwrap_or_else(|problem| panic!("{problem}"));
}

#[test]
fn no_other_source_of_the_launch_or_bridge_crates_constructs_a_bottled_answer() {
    let sources = walked_sources();
    let mut checked = 0;
    for (path, text) in &sources {
        let in_crates = path.starts_with("crates/gamelib-steamlaunch/src/")
            || path.starts_with("crates/gamelib-steambridge/src/");
        if !in_crates || path == "crates/gamelib-steamlaunch/src/route.rs" {
            continue;
        }
        check_elsewhere(path, text).unwrap_or_else(|problem| panic!("{problem}"));
        checked += 1;
    }
    assert!(
        checked > 20,
        "only {checked} sources checked: the walk is broken"
    );
}

#[test]
fn the_bottled_entries_have_their_one_caller_across_every_source() {
    let sources = walked_sources();
    assert!(
        sources.len() > 100,
        "only {} sources walked: the walk is broken",
        sources.len()
    );
    assert!(
        sources.iter().any(|(path, _)| path.starts_with("src/")),
        "the shell's sources are not walked"
    );
    let files: Vec<(&str, &str)> = sources
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    check_callers(&files).unwrap_or_else(|problem| panic!("{problem}"));
}

#[test]
fn the_bottle_mode_is_passed_to_uninstall_native_only_by_the_uninstall_route() {
    let sources = walked_sources();
    let files: Vec<(&str, &str)> = sources
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    check_bottle_mode(&files).unwrap_or_else(|problem| panic!("{problem}"));
}

#[test]
fn no_strict_decoder_a_ts_channel_runs_holds_the_bottle_word() {
    let sources = walked_sources();
    let contract = sources
        .iter()
        .find(|(path, _)| path == GENERATED_CONTRACT)
        .map(|(_, text)| text.as_str())
        .expect("the generated contract is among the shell's sources");
    check_decoders(contract).unwrap_or_else(|problem| panic!("{problem}"));
}

// ---------------------------------------------------------------------------------------------
// Self-tests: the checks fail on what they are for
// ---------------------------------------------------------------------------------------------

/// A `route.rs` of the pinned shape.
const GOOD_ROUTE: &str = r#"
fn bridge(input: &Input) -> Verdict {
    // Route::Bottle in a comment is not a site.
    if a {
        return to(
            Route::Bridge,
            RouteReason::FailedThisSession,
            None,
            Vec::new(),
            false,
        );
    }
    if b {
        return to(Route::Bottle, RouteReason::UserForcedBottle, None, Vec::new(), false);
    }
    if c {
        return to(Route::Bottle, RouteReason::KnownBad, k, Vec::new(), false);
    }
    if d {
        return to(Route::Bridge, RouteReason::Win64NoShim, k, m, false);
    }
    to(Route::Bridge, RouteReason::Clean, None, Vec::new(), false)
}
fn keep(verdict: &mut Verdict) {
    if x {
        verdict.route = Route::Bottle;
    }
}
fn install() -> InstallRoute {
    InstallRoute::Bottle {
        a: 1,
    }
}
fn uninstall() -> UninstallRoute {
    UninstallRoute::Bottle
}
fn other() -> UninstallRoute {
    UninstallRoute::BottleSetupRequired
}
fn launch() -> Result<LaunchRoute, String> {
    Ok(LaunchRoute::BottledSteam)
}
#[cfg(test)]
mod tests {
    fn planted() { to(Route::Bottle, RouteReason::Anything, None, Vec::new(), false); }
}
"#;

#[test]
fn the_widening_check_passes_the_pinned_shape() {
    check(GOOD_ROUTE).expect("the pinned shape passes");
}

#[test]
fn a_planted_fifth_reason_site_fails_the_widening_check() {
    let planted = GOOD_ROUTE.replace(
        "    to(Route::Bridge, RouteReason::Clean, None, Vec::new(), false)",
        "    if e { return to(Route::Bottle, RouteReason::SomethingNew, None, Vec::new(), false); }\n    to(Route::Bridge, RouteReason::Clean, None, Vec::new(), false)",
    );
    assert_ne!(planted, GOOD_ROUTE);
    let problem = check(&planted).expect_err("a fifth reason widens the route");
    assert!(problem.contains("SomethingNew"), "{problem}");
}

#[test]
fn a_planted_bottle_answer_for_a_user_forced_bridge_fails_the_widening_check() {
    let planted = GOOD_ROUTE.replace(
        "    to(Route::Bridge, RouteReason::Clean, None, Vec::new(), false)",
        "    if e { return to(Route::Bottle, RouteReason::UserForcedBridge, None, Vec::new(), false); }\n    to(Route::Bridge, RouteReason::Clean, None, Vec::new(), false)",
    );
    check(&planted).expect_err("UserForcedBridge must never answer Route::Bottle");
}

#[test]
fn a_planted_second_bottled_steam_answer_fails_the_widening_check() {
    let planted = GOOD_ROUTE.replace(
        "fn other() -> UninstallRoute {",
        "fn more() -> LaunchRoute {\n    LaunchRoute::BottledSteam\n}\nfn other() -> UninstallRoute {",
    );
    let problem = check(&planted).expect_err("a second constructor widens the route");
    assert!(problem.contains("LaunchRoute::BottledSteam"), "{problem}");
}

#[test]
fn a_planted_second_install_or_uninstall_bottle_fails_the_widening_check() {
    let install = GOOD_ROUTE.replace(
        "fn other() -> UninstallRoute {",
        "fn more() -> InstallRoute {\n    InstallRoute::Bottle { a: 2 }\n}\nfn other() -> UninstallRoute {",
    );
    check(&install).expect_err("a second InstallRoute::Bottle");
    let uninstall = GOOD_ROUTE.replace(
        "fn other() -> UninstallRoute {",
        "fn more() -> UninstallRoute {\n    UninstallRoute::Bottle\n}\nfn other() -> UninstallRoute {",
    );
    check(&uninstall).expect_err("a second UninstallRoute::Bottle");
}

#[test]
fn a_planted_bare_bottle_assignment_fails_the_widening_check() {
    let planted = GOOD_ROUTE.replace(
        "fn other() -> UninstallRoute {",
        "fn more(v: &mut Verdict) {\n    v.route = Route::Bottle;\n}\nfn other() -> UninstallRoute {",
    );
    check(&planted).expect_err("a second assignment is not the WR-08 site");
}

#[test]
fn another_source_that_answers_bottled_steam_fails_the_elsewhere_check() {
    check_elsewhere("a.rs", "fn f() { x.route = Route::Bottle; }").expect_err("an assignment");
    check_elsewhere("a.rs", "fn f() -> R { Ok(LaunchRoute::BottledSteam) }")
        .expect_err("an answer");
    check_elsewhere(
        "a.rs",
        "fn f(r: LaunchRoute) { match r { LaunchRoute::BottledSteam => {} _ => {} } }",
    )
    .expect("matching an answer is not constructing one");
    check_elsewhere(
        "a.rs",
        "fn f() {}\n#[cfg(test)]\nmod tests { fn g() { x.route = Route::Bottle; } }",
    )
    .expect("a test module is not counted");
}

/// The tree the caller self-tests plant into: each entry's allowed callers, with the counts `ENTRY_POINTS` pins.
const PLAY_RS: &str = "fn bottled_steam(id: &str) -> Result<bool, String> {\n    gamelib_steambridge::bottled::launch::play(id)\n}\n";
const BOTTLE_DELETE_RS: &str =
    "pub fn uninstall_bottle_directly(ctx: &InstallCtx, app_id: &str) -> Value { Value::Null }\n";
const UNINSTALL_RS: &str = "use crate::bottle_delete::uninstall_bottle_directly;\nfn a(args: Args) -> Value {\n    if args.mode == UninstallMode::Bottle {\n        return uninstall_bottle_directly(ctx, app_id);\n    }\n    match args.mode {\n        UninstallMode::Bottle => uninstall_bottle_directly(ctx, app_id),\n        _ => Value::Null,\n    }\n}\n";
const INSTALL_ROUTE_RS: &str = "fn install_bottle(ctx: &Ctx) -> Value {\n    json!({\n        \"pollerSource\": \"bottle\",\n    })\n}\nfn go(ctx: &Ctx) -> Value {\n    install_bottle(ctx)\n}\n";
const INSTALL_RS: &str = "fn word(p: PollerSource) -> &'static str {\n    match p {\n        PollerSource::Bottle => \"bottle\",\n        _ => \"bridge\",\n    }\n}\n";

/// The allowed tree, each file under the path its row names.
fn allowed_tree() -> Vec<(&'static str, &'static str)> {
    vec![
        ("crates/gamelib-steamlaunch/src/play.rs", PLAY_RS),
        (
            "crates/gamelib-steaminstall/src/bottle_delete.rs",
            BOTTLE_DELETE_RS,
        ),
        ("crates/gamelib-steaminstall/src/uninstall.rs", UNINSTALL_RS),
        (
            "crates/gamelib-steamlaunch/src/install_route.rs",
            INSTALL_ROUTE_RS,
        ),
        ("crates/gamelib-steaminstall/src/install.rs", INSTALL_RS),
    ]
}

fn with_planted(path: &'static str, text: &'static str) -> Result<(), String> {
    let mut files = allowed_tree();
    files.push((path, text));
    check_callers(&files)
}

#[test]
fn the_caller_check_passes_the_allowed_callers() {
    check_callers(&allowed_tree()).expect("the allowed callers pass");
}

#[test]
fn a_planted_second_call_in_a_shell_file_fails_the_caller_check() {
    let problem = with_planted(
        "src/planted.rs",
        "fn go() { let _ = gamelib_steambridge::bottled::launch::play(\"1\"); }",
    )
    .expect_err("a second caller");
    assert!(problem.contains("src/planted.rs"), "{problem}");
}

#[test]
fn a_planted_dispatch_call_fails_the_caller_check() {
    with_planted(
        "crates/gamelib-steambridge/src/planted.rs",
        "fn go() { let _ = bottled::launch::dispatch(); }",
    )
    .expect_err("dispatch has no caller outside its own module");
}

#[test]
fn a_planted_group_import_fails_the_caller_check() {
    with_planted(
        "src/planted.rs",
        "use gamelib_steambridge::bottled::launch::{dispatch, play};\nfn go() { play(\"1\"); }",
    )
    .expect_err("a group import hides the path token");
    with_planted(
        "src/planted.rs",
        "use gamelib_steambridge::bottled::launch::*;\nfn go() { play(\"1\"); }",
    )
    .expect_err("a glob import hides the path token");
    with_planted(
        "src/planted.rs",
        "use gamelib_steambridge::bottled::{launch, facts};\nfn go() { launch::play(\"1\"); }",
    )
    .expect_err("a group over `bottled` hides the path token");
    with_planted(
        "src/planted.rs",
        "use gamelib_steambridge::bottled::launch as bl;\nfn go() { bl::play(\"1\"); }",
    )
    .expect_err("an alias hides the path token");
    with_planted(
        "crates/gamelib-steambridge/src/bottled/planted.rs",
        "use super::launch::{play, play_with};\nfn go() { play(\"1\"); }",
    )
    .expect_err("a sibling's group import hides the path token");
}

#[test]
fn a_group_import_of_the_launch_modules_constants_is_not_an_entry() {
    with_planted(
        "src/planted.rs",
        "use gamelib_steambridge::bottled::launch::{CROSSOVER_REQUIRED_KIND, REASON_BROKEN_KEY};",
    )
    .expect("a constant is not an entry point");
}

#[test]
fn a_call_in_a_test_module_and_a_gamelib_launch_dispatch_are_not_counted() {
    with_planted(
        "src/planted.rs",
        "fn go() { gamelib_launch::dispatch(); gamelib_launch::play(); }\n#[cfg(test)]\nmod tests {\n    fn t() { gamelib_steambridge::bottled::launch::play(\"1\"); bottled::launch::dispatch(); }\n}\n",
    )
    .expect("a test module and another crate's `launch` are not callers");
}

#[test]
fn the_play_file_dropping_its_caller_fails_the_caller_check() {
    check_callers(&[("crates/gamelib-steamlaunch/src/play.rs", "fn nothing() {}")])
        .expect_err("the one caller must stay named");
    check_callers(&[]).expect_err("an empty walk is not a pass");
}

#[test]
fn a_planted_second_install_bottle_call_fails_the_caller_check() {
    let problem = with_planted(
        "crates/gamelib-steamlaunch/src/planted.rs",
        "fn go(ctx: &Ctx) { let _ = install_bottle(ctx); }",
    )
    .expect_err("a second caller of the bottled install");
    assert!(problem.contains("install_bottle"), "{problem}");
}

#[test]
fn a_planted_second_bottle_poller_source_fails_the_caller_check() {
    with_planted(
        "src/planted.rs",
        "fn go() -> Value { json!({ \"pollerSource\": \"bottle\" }) }",
    )
    .expect_err("a second sender of the bottle poller source");
    with_planted(
        "crates/gamelib-steaminstall/src/planted.rs",
        "fn go() -> PollerSource { PollerSource::Bottle }",
    )
    .expect_err("a second constructor of the bottle poller source");
}

#[test]
fn a_planted_uninstall_bottle_caller_or_mode_fails_the_caller_check() {
    with_planted(
        "src/planted.rs",
        "fn go() { gamelib_steaminstall::bottle_delete::uninstall_bottle_directly(ctx, id, inputs); }",
    )
    .expect_err("a second caller of the bottled uninstall");
    with_planted(
        "src/planted.rs",
        "fn go() -> UninstallMode { gamelib_steaminstall::uninstall::UninstallMode::Bottle }",
    )
    .expect_err("a shell file naming the bottle mode");
}

#[test]
fn the_uninstall_entry_never_counts_as_the_install_entry() {
    // `uninstall_bottle_directly` holds the letters of `install_bottle`, but not as a word.
    assert!(word_hits("uninstall_bottle_directly(ctx)", "install_bottle").is_empty());
    assert_eq!(word_hits("install_bottle(ctx)", "install_bottle").len(), 1);
}

#[test]
fn the_bottle_mode_check_passes_the_one_caller() {
    check_bottle_mode(&[
        (BOTTLE_MODE_CALLER, ROUTE_CALL_RS),
        ("src/other.rs", "fn a() {}"),
    ])
    .expect("the one caller passes");
}

/// The shape `uninstall_route.rs` has: the call spans lines and the mode word is a string literal among its arguments.
const ROUTE_CALL_RS: &str = "fn uninstall() -> Answer {\n    match r {\n        UninstallRoute::Bottle => Answer::Done(adoption::uninstall_native(\n            ctx,\n            &host.adoption,\n            app_id,\n            \"bottle\",\n            facts.to_inputs(),\n        )),\n        _ => Answer::Done(uninstall_native(ctx, host, app_id, gamelib_delete, facts)),\n    }\n}\n";

#[test]
fn a_planted_bottle_mode_call_outside_the_uninstall_route_fails_the_mode_check() {
    let problem = check_bottle_mode(&[
        (BOTTLE_MODE_CALLER, ROUTE_CALL_RS),
        (
            "src/planted.rs",
            "fn go() { uninstall_native(ctx, &host.adoption, app_id, \"bottle\", inputs) }",
        ),
    ])
    .expect_err("a second way to pass the bottle mode");
    assert!(problem.contains("src/planted.rs"), "{problem}");
    check_bottle_mode(&[
        (BOTTLE_MODE_CALLER, ROUTE_CALL_RS),
        (
            "crates/gamelib-steaminstall/src/planted.rs",
            "fn go() { uninstall_native(\n    ctx,\n    app_id,\n    \"bottle\",\n    inputs,\n) }",
        ),
    ])
    .expect_err("a call spread over lines");
}

#[test]
fn a_second_bottle_mode_call_in_the_uninstall_route_or_none_fails_the_mode_check() {
    let twice =
        format!("{ROUTE_CALL_RS}fn again() {{ uninstall_native(ctx, h, id, \"bottle\", f) }}\n");
    check_bottle_mode(&[(BOTTLE_MODE_CALLER, &twice)]).expect_err("two calls in the one file");
    check_bottle_mode(&[(BOTTLE_MODE_CALLER, "fn nothing() {}")])
        .expect_err("the one caller must keep passing it");
    check_bottle_mode(&[("src/other.rs", "fn a() {}")]).expect_err("the caller must be walked");
}

#[test]
fn the_bottle_word_elsewhere_is_not_a_mode_call() {
    check_bottle_mode(&[
        (BOTTLE_MODE_CALLER, ROUTE_CALL_RS),
        (
            "src/planted.rs",
            "fn go() { log(\"bottle\"); uninstall_native(ctx, h, id, mode, f); }",
        ),
    ])
    .expect("a `bottle` literal outside an `uninstall_native(` call is not a mode call");
}

/// A generated contract of the pinned shape: both strict decoders, neither holding `bottle`.
const GOOD_CONTRACT: &str = "#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]\npub(crate) enum SteaminstallInstallArgsPollerSource {\n    #[serde(rename = \"bridge\")]\n    Bridge,\n}\n\n#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]\npub(crate) enum SteaminstallUninstallNativeArgsMode {\n    #[serde(rename = \"delegate\")]\n    Delegate,\n    #[serde(rename = \"direct\")]\n    Direct,\n    #[serde(rename = \"gamelib\")]\n    Gamelib,\n}\n\npub(crate) enum SomethingElse {\n    #[serde(rename = \"bottle\")]\n    Bottle,\n}\n";

#[test]
fn the_decoder_check_passes_the_pinned_shape() {
    check_decoders(GOOD_CONTRACT).expect("neither strict decoder holds the bottle word");
}

#[test]
fn a_planted_bottle_variant_in_either_strict_decoder_fails_the_decoder_check() {
    for name in STRICT_DECODER_ENUMS {
        let planted = GOOD_CONTRACT.replace(
            &format!("pub(crate) enum {name} {{\n"),
            &format!("pub(crate) enum {name} {{\n    #[serde(rename = \"bottle\")]\n    Bottle,\n"),
        );
        assert_ne!(planted, GOOD_CONTRACT);
        let problem = check_decoders(&planted).expect_err("a bottle variant widens the channel");
        assert!(problem.contains(name), "{problem}");
    }
}

#[test]
fn a_contract_without_a_strict_decoder_passes_the_decoder_check() {
    // 98.3-15: no strict decoder a TS channel runs is left, so a contract with none is the expected state, and a decoder that
    // came back is still read (the planted-variant test above).
    check_decoders("pub(crate) enum Other {\n    A,\n}\n").expect("no TS channel runs a decoder");
}
