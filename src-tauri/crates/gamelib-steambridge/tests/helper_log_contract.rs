//! The census relay contract (96-06, SC2, D-02): each helper line becomes one `gamelib.log` line that
//! `pnpm bridge-census` (`meta/bridgeCensus.ts`) attributes to its appId, and a relayed `HELLO  shim attached
//! appid=<id>` line still verifies. The patterns are read from the census source, so the Rust relay and the
//! census cannot drift apart: change either and this test names what no longer matches.
//!
//! Also the helper log hygiene (T-28-04, T-96-12): no line GameLib itself writes for the helper (spawn, stop, exit)
//! carries the secret, the helper path or the pinned dylib path. The relay passes the helper's own lines
//! verbatim, so those are not GameLib's own.
//!
//! One test in this binary logs (the logger is process-wide); the others call pure functions.

mod helper_ports;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use gamelib_core::process::Pipe;
use gamelib_log::format::format_line;
use gamelib_log::{Level, Prefix};
use gamelib_steambridge::helper::lines::{relay_line, LineRelay, RelayLevel};
use gamelib_steambridge::helper::ports::HelperExit;
use gamelib_steambridge::helper::spawn::ensure_spawned;
use helper_ports::{helper_ctx, ScriptedSpawner};
use regex::Regex;

/// A fixed instant and zone: the header is `(HH:MM:SS) [`, whatever they are.
const TS_MS: u64 = 1_795_133_109_000;
const TZ_MIN: i32 = 780;

const APP_ID: &str = "206060";

// ---------------------------------------------------------------------------------------------
// The census patterns, read from its source
// ---------------------------------------------------------------------------------------------

fn census_source() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../meta/bridgeCensus.ts");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("meta/bridgeCensus.ts is not readable at {path:?}: {e}"))
}

/// The source of the regex literal `const <name> = /.../`, between its slashes. An absent declaration fails
/// naming it (the census moved or renamed it: this test must follow).
fn regex_literal(source: &str, name: &str) -> Result<String, String> {
    let marker = format!("const {name} = /");
    let start = source
        .find(&marker)
        .ok_or_else(|| format!("{name} is not declared in meta/bridgeCensus.ts"))?
        + marker.len();
    let line = source[start..]
        .lines()
        .next()
        .ok_or_else(|| format!("{name} has no body"))?;
    let end = line
        .rfind('/')
        .ok_or_else(|| format!("{name} is not a one-line regex literal"))?;
    Ok(line[..end].to_string())
}

/// The template string of `helloRegex`'s `new RegExp(...)`, with the TS string escapes (`\\`) undone, still
/// holding `${appid}`.
fn hello_template(source: &str) -> Result<String, String> {
    let at = source
        .find("function helloRegex(")
        .ok_or("helloRegex is not declared in meta/bridgeCensus.ts")?;
    let body = &source[at..];
    let open = body
        .find('`')
        .ok_or("helloRegex holds no template literal")?
        + 1;
    let len = body[open..]
        .find('`')
        .ok_or("helloRegex's template literal is not closed")?;
    Ok(body[open..open + len].replace("\\\\", "\\"))
}

/// The JS `\s` set (WhiteSpace and LineTerminator), spelled out: the `regex` crate here is built without its
/// Unicode-perl tables, so it has no `\s` (or `\d`) of its own.
const JS_SPACE: &str = "[\\t\\n\\x0B\\x0C\\r \\x{A0}\\x{1680}\\x{2000}-\\x{200A}\\x{2028}\\x{2029}\\x{202F}\\x{205F}\\x{3000}\\x{FEFF}]";

/// The one JS-to-Rust regex translation: `\d` is ASCII-only in JS and becomes `[0-9]`; `\s` becomes the JS set
/// ([`JS_SPACE`]). The census patterns use both outside any character class and nothing else that differs
/// between the two engines.
fn js_to_rust(js: &str) -> String {
    js.replace("\\d", "[0-9]").replace("\\s", JS_SPACE)
}

/// The JS lookahead the HELLO pattern ends in. The `regex` crate has no lookahead, so [`Census::hello`] removes
/// it and checks the character after the match itself.
const NOT_DIGIT_LOOKAHEAD: &str = "(?![0-9])";

struct Census {
    helper_prefix: Regex,
    logger_header: Regex,
    hello_template: String,
}

impl Census {
    fn read() -> Result<Census, String> {
        let source = census_source();
        let compile = |name: &str| -> Result<Regex, String> {
            let js = regex_literal(&source, name)?;
            Regex::new(&js_to_rust(&js)).map_err(|e| format!("{name} does not translate: {e}"))
        };
        let template = hello_template(&source)?;
        if !template.ends_with(NOT_DIGIT_LOOKAHEAD) || !template.contains("${appid}") {
            return Err(format!(
                "the HELLO pattern is no longer `...${{appid}}{NOT_DIGIT_LOOKAHEAD}`: {template}"
            ));
        }
        Ok(Census {
            helper_prefix: compile("HELPER_PREFIX")?,
            logger_header: compile("LOGGER_HEADER")?,
            hello_template: template,
        })
    }

    /// `attributeHelperLines(appid, text)` of the census, over the same two regexes.
    fn attribute(&self, app_id: &str, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut current: Option<String> = None;
        for line in text.split('\n') {
            if let Some(m) = self.helper_prefix.captures(line) {
                let whole = m.get(0).expect("whole match");
                current = Some(m[1].to_string());
                if current.as_deref() == Some(app_id) {
                    out.push(line[whole.end()..].to_string());
                }
                continue;
            }
            if self.logger_header.is_match(line) {
                current = None;
                continue;
            }
            if current.as_deref() == Some(app_id) && !line.trim().is_empty() {
                out.push(line.to_string());
            }
        }
        out
    }

    /// The census's anchored HELLO matcher for `app_id`, applied to an attributed payload.
    fn hello(&self, app_id: &str, payload: &str) -> bool {
        if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let pattern = self
            .hello_template
            .trim_end_matches(NOT_DIGIT_LOOKAHEAD)
            .replace("${appid}", app_id);
        let re = Regex::new(&js_to_rust(&pattern)).expect("the HELLO pattern translates");
        re.find(payload).is_some_and(|m| {
            !payload[m.end()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        })
    }
}

// ---------------------------------------------------------------------------------------------
// The relayed line, as gamelib.log writes it
// ---------------------------------------------------------------------------------------------

/// The line `gamelib-log` writes for one relayed helper line, under the bridge crate's `[Steam]` prefix.
fn gamelib_log_line(app_id: &str, pipe: Pipe, helper_line: &str) -> Option<String> {
    let (level, body) = relay_line(app_id, pipe, helper_line)?;
    let level = match level {
        RelayLevel::Info => Level::Info,
        RelayLevel::Warn => Level::Warning,
    };
    format_line(TS_MS, TZ_MIN, level, Prefix::Steam, &body)
}

const LISTEN: &str = "[2026-10-17T00:00:00Z] LISTEN 127.0.0.1:64321 appid=206060 mode=full";
const READY: &str = "[2026-10-17T00:00:00Z] READY  init=ok appid=206060";
const HELLO: &str = "[2026-10-17T00:00:01Z] HELLO  shim attached appid=206060";
const CALL: &str = "[2026-10-17T00:00:02Z] CALL   ISteamUser::BLoggedOn ok";
const INIT_FAILED: &str = "[2026-10-17T00:00:03Z] INIT   InitFlat failed r=1 err=ConnectToGlobalUser failed appid=206060 (is Steam running + signed in?) -- serving ...";

#[test]
fn every_relayed_helper_line_is_attributed_by_the_census_patterns() {
    let census = Census::read().expect("the census patterns are read from its source");
    for line in [LISTEN, READY, HELLO, CALL, INIT_FAILED] {
        let formatted = gamelib_log_line(APP_ID, Pipe::Stderr, line).expect("a non-empty line");
        assert!(
            census.logger_header.is_match(&formatted),
            "no logger header on `{formatted}`"
        );
        assert!(
            formatted.contains("[Steam]"),
            "the relayed line reads under [Steam]: `{formatted}`"
        );
        let caps = census
            .helper_prefix
            .captures(&formatted)
            .unwrap_or_else(|| panic!("HELPER_PREFIX does not match `{formatted}`"));
        assert_eq!(&caps[1], APP_ID);
        assert_eq!(
            census.attribute(APP_ID, &formatted),
            [line.to_string()],
            "the attributed payload is the helper line, verbatim"
        );
        assert_eq!(
            census.attribute("206061", &formatted),
            Vec::<String>::new(),
            "another appId attributes nothing"
        );
    }
}

/// The prefix the formatted lines above carry is the one `gamelib-log` really gives this crate's targets: if the
/// target map stops mapping `gamelib_steambridge` to `[Steam]`, the relayed lines would read `[Backend]` (and its
/// INFO lines would be dropped) while the rest of this file stayed green.
#[test]
fn the_log_bridge_maps_this_crate_to_the_steam_prefix() {
    for target in [
        "gamelib_steambridge",
        "gamelib_steambridge::helper::spawn",
        "gamelib_steambridge::helper::registry",
    ] {
        assert_eq!(gamelib_log::bridge::target_prefix(target), Prefix::Steam);
    }
}

#[test]
fn a_relayed_hello_still_verifies_for_its_own_appid_only() {
    let census = Census::read().expect("the census patterns");
    let formatted = gamelib_log_line(APP_ID, Pipe::Stderr, HELLO).expect("a line");
    let payloads = census.attribute(APP_ID, &formatted);
    assert_eq!(payloads.len(), 1);
    assert!(census.hello("206060", &payloads[0]), "HELLO for 206060");
    assert!(!census.hello("206061", &payloads[0]), "not for 206061");
    // The lookahead the regex crate lacks: a longer appId is another app.
    let longer = "[2026-10-17T00:00:01Z] HELLO  shim attached appid=2060601";
    assert!(
        !census.hello("206060", longer),
        "appid=2060601 is not 206060"
    );
    assert!(census.hello("2060601", longer));
    // A non-digit appId never matches.
    assert!(!census.hello("20606x", &payloads[0]));
}

#[test]
fn a_three_line_chunk_is_three_formatted_lines_in_order() {
    let census = Census::read().expect("the census patterns");
    let chunk = format!("{LISTEN}\n{READY}\n{HELLO}\n");
    let mut relay = LineRelay::new();
    let formatted: Vec<String> = relay
        .push(&chunk)
        .iter()
        .filter_map(|line| gamelib_log_line(APP_ID, Pipe::Stderr, line))
        .collect();
    assert_eq!(formatted.len(), 3);
    for line in &formatted {
        assert!(!line.contains('\n'), "one helper line is one log line");
    }
    // Interleave another appId's line and a plain GameLib line, as gamelib.log would hold them.
    let other = gamelib_log_line("1245620", Pipe::Stderr, LISTEN).expect("a line");
    let plain = format_line(
        TS_MS,
        TZ_MIN,
        Level::Info,
        Prefix::Backend,
        "some other line",
    )
    .expect("a line");
    let log = [
        formatted[0].clone(),
        other,
        formatted[1].clone(),
        plain,
        formatted[2].clone(),
    ]
    .join("\n");
    assert_eq!(
        census.attribute(APP_ID, &log),
        [LISTEN, READY, HELLO].map(str::to_string),
        "the three lines, no more, in order"
    );
}

#[test]
fn a_planted_dropped_prefix_or_lowercased_hello_fails() {
    let census = Census::read().expect("the census patterns");
    let formatted = gamelib_log_line(APP_ID, Pipe::Stderr, HELLO).expect("a line");

    // A line relayed without the `bridge helper [<appId>]: ` prefix attributes nothing.
    let dropped = formatted.replace(&format!("bridge helper [{APP_ID}]: "), "");
    assert_ne!(dropped, formatted, "the plant removed the prefix");
    assert!(!census.helper_prefix.is_match(&dropped));
    assert!(census.attribute(APP_ID, &dropped).is_empty());

    // A re-prefixed line (a different noun) attributes nothing either.
    let renamed = formatted.replace("bridge helper", "bridge helpers");
    assert!(census.attribute(APP_ID, &renamed).is_empty());

    // A lowercased HELLO does not verify.
    let lowered = HELLO.replace("HELLO", "hello");
    let line = gamelib_log_line(APP_ID, Pipe::Stderr, &lowered).expect("a line");
    let payloads = census.attribute(APP_ID, &line);
    assert_eq!(payloads.len(), 1, "it is still attributed");
    assert!(!census.hello(APP_ID, &payloads[0]), "but it is not a HELLO");

    // The census's `\s+` accepts one space or two between HELLO and shim: the contract is the word and the appid.
    let spaced = HELLO.replace("HELLO  shim", "HELLO shim");
    assert!(census.hello(APP_ID, &spaced));
}

#[test]
fn a_missing_census_literal_fails_naming_it() {
    let err = regex_literal("const OTHER = /x/\n", "HELPER_PREFIX").expect_err("absent");
    assert!(err.contains("HELPER_PREFIX"), "{err}");
    let err = hello_template("function other() {}").expect_err("absent");
    assert!(err.contains("helloRegex"), "{err}");
}

// ---------------------------------------------------------------------------------------------
// The helper log hygiene
// ---------------------------------------------------------------------------------------------

struct Capture;
static CAPTURE: Capture = Capture;
static CAPTURED: Mutex<Vec<(String, log::Level, String)>> = Mutex::new(Vec::new());

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        locked(&CAPTURED).push((
            record.target().to_string(),
            record.level(),
            record.args().to_string(),
        ));
    }

    fn flush(&self) {}
}

#[test]
fn no_line_gamelib_writes_for_the_helper_holds_the_secret_or_a_path() {
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(log::LevelFilter::Trace);

    let root = tempfile::tempdir().expect("temp state root");
    let spawner = ScriptedSpawner::new();
    let mut ctx = helper_ctx(spawner.clone(), root.path());
    let helper_path = "/fixed/bin/steam-bridge-helper";
    ctx.helper_path = Some(PathBuf::from(helper_path));
    let pin = "/planted/pin/libsteam_api.dylib";

    let entry = ensure_spawned(&ctx, APP_ID, false, Some(Path::new(pin))).expect("spawns");
    let secret = entry.secret().to_string();
    assert_eq!(secret.len(), 64, "a real per-spawn secret");
    // The helper's own lines are relayed verbatim; then it exits, and a second helper is stopped.
    spawner.deliver(0, Pipe::Stderr, &format!("{LISTEN}\n{READY}\n"));
    spawner.deliver(0, Pipe::Stdout, "serving requests\n");
    spawner.exit(
        0,
        HelperExit {
            code: Some(1),
            signal: None,
        },
    );
    let second = ensure_spawned(&ctx, "1245620", false, Some(Path::new(pin))).expect("spawns");
    let second_secret = second.secret().to_string();
    ctx.registry.stop("1245620");
    let third = ensure_spawned(&ctx, "480", true, None).expect("spawns");
    let third_secret = third.secret().to_string();
    ctx.registry.stop("480");

    let own: Vec<String> = locked(&CAPTURED)
        .iter()
        .filter(|(target, _, _)| target.starts_with("gamelib_steambridge"))
        .filter(|(_, _, line)| !line.starts_with("bridge helper [") || line.contains(" exited "))
        .map(|(_, _, line)| line.clone())
        .collect();
    assert!(
        own.len() >= 6,
        "the capture holds the spawn, exit and stop lines (a logger that captured nothing passes nothing): {own:?}"
    );
    assert!(own.iter().any(|l| l.contains("spawning a bridge helper")));
    assert!(own.iter().any(|l| l.contains("exited (code=1")));
    assert!(own.iter().any(|l| l.contains("stopBridgeHelper")));

    for (target, _, line) in locked(&CAPTURED).iter() {
        for needle in [
            secret.as_str(),
            second_secret.as_str(),
            third_secret.as_str(),
            helper_path,
            pin,
            "planted/pin",
        ] {
            assert!(
                !line.contains(needle),
                "a `{target}` line holds `{needle}`: {line}"
            );
        }
    }
}
