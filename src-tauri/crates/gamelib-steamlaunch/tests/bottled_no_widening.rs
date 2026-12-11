//! The widening gate (96.3-03, D-04, STM-04, T-96.3-06): bottled Steam is not entered by any route that was not
//! already there, and its launch has one caller.
//!
//! **Why this exists.** Bottled Steam (the Windows Steam client in the shared `GameLibSteam` CrossOver bottle) is a
//! narrow fallback whose goal is elimination: only Steam DRM (CEG) justifies it, and every other title should run
//! through the bridge or natively. Porting its launch, install and uninstall to Rust (96.3) must not widen who gets
//! there. Today four reasons answer `Route::Bottle` (`FailedThisSession`, `UserForcedBottle`, `KnownBad`,
//! `Win64NoShim`) plus the WR-08 keep-bottled assignment for a title that already has bits in the bottle. That set is
//! pinned here. Narrowing the two non-DRM reasons is the human-ready todo 96.3-19 files, not this plan's work, so a
//! change that removes a site is a deliberate edit of this gate, never a silent one.
//!
//! **Two checks.**
//! 1. [`check`]: `route.rs` (comments and its test module removed) holds exactly the five `Route::Bottle` sites above,
//!    one `LaunchRoute::BottledSteam`, one `InstallRoute::Bottle {` and one `UninstallRoute::Bottle`; every other
//!    source of this crate and of `gamelib-steambridge` holds none of them as an answer.
//! 2. [`check_callers`]: the reasons above decide which answers are bottled, and this pins the one call site that turns
//!    a `BottledSteam` answer into a bottled launch, over every non-test source of `src-tauri/src` and
//!    `src-tauri/crates/*/src` ([`ENTRY_POINTS`]). A new Rust or shell caller (and through the shell, any TS channel)
//!    cannot reach the bottled launch without failing here. 96.3-17 adds the bottled uninstall and install entries to
//!    the same table once both exist (96.3-11, 96.3-13).
//!
//! `route.rs` and every file under `tests/fixtures/golden/route` are also byte-identical to the plan-time HEAD, which
//! the plan's verify block proves with `git diff`; this file proves the shape, that proves the bytes.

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

/// The reasons that may answer `Route::Bottle` through `to(...)` (D-04).
const BOTTLE_REASONS: [&str; 4] = [
    "FailedThisSession",
    "UserForcedBottle",
    "KnownBad",
    "Win64NoShim",
];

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
/// 96.3-17 adds the bottled install and uninstall entries here once both exist (96.3-11, 96.3-13).
const ENTRY_POINTS: &[(&str, &[(&str, usize)])] = &[
    // The bottled launch, which a `BottledSteam` route answer turns into (`RustTerminals::bottled_steam`).
    (
        "launch::play",
        &[("crates/gamelib-steamlaunch/src/play.rs", 1)],
    ),
    // 96.3-04 splits the launch into `dispatch`; only `play` calls it, from inside `bottled/launch.rs`, by its bare name.
    ("launch::dispatch", &[]),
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
fn route_rs_answers_bottled_steam_for_exactly_the_four_reasons_and_wr_08() {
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
fn the_bottled_launch_entry_has_the_one_caller_across_every_source() {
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

// ---------------------------------------------------------------------------------------------
// Self-tests: the checks fail on what they are for
// ---------------------------------------------------------------------------------------------

/// A `route.rs` of the pinned shape.
const GOOD_ROUTE: &str = r#"
fn bridge(input: &Input) -> Verdict {
    // Route::Bottle in a comment is not a site.
    if a {
        return to(
            Route::Bottle,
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
        return to(Route::Bottle, RouteReason::Win64NoShim, k, m, false);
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

/// The tree the caller self-tests plant into: the one allowed caller.
const PLAY_RS: &str = "fn bottled_steam(id: &str) -> Result<bool, String> {\n    gamelib_steambridge::bottled::launch::play(id)\n}\n";

fn with_planted(path: &'static str, text: &'static str) -> Result<(), String> {
    check_callers(&[
        ("crates/gamelib-steamlaunch/src/play.rs", PLAY_RS),
        (path, text),
    ])
}

#[test]
fn the_caller_check_passes_the_one_allowed_caller() {
    check_callers(&[("crates/gamelib-steamlaunch/src/play.rs", PLAY_RS)])
        .expect("the one caller passes");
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
