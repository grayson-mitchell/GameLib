//! The one-shot parsers over every real gogdl transcript (92-05 and 92-07 captured them; the `--linux` and `--win32`
//! twins are the synthetic rewrites of the same output).
//!
//! Each `auth`, `import`, `info`, `save-sync` and `launch` transcript needs a [`ROWS`] entry: the outcome the TypeScript
//! had for that output and the TS line that decides it, derived by reading the TS and never by running the Rust. The
//! test runs the parser the TS ran at that line over the transcript's stdout (the TS read `res.stdout`, which is the
//! stdout pipe alone) and compares the outcome's name. A transcript with no row fails, so a capture added later cannot
//! go unread; a row for a transcript that is gone fails too.
//!
//! `launch_command` has no TS line (the TS never read gogdl's `Launch command:` line): it must hit once in each
//! `launch-*` transcript and in no other transcript, stdout or stderr.
//!
//! Every transcript's `parserMatchCounts` is checked against the progress patterns in `golden_parsers.rs`.

use gamelib_gog::parse::output::{
    credentials, import_data, install_info, launch_command, login, stored_timestamp, InstallInfo,
    JsonFailure, Login,
};
use gamelib_gog::testing::{list_transcript_ids, load_transcript_named, Pipe};
use std::collections::BTreeSet;

/// One transcript family: the directory name without its `--linux` or `--win32` twin suffix.
struct Row {
    base: &'static str,
    /// The outcome name the Rust parsers must produce (the vocabulary of [`observe`]).
    outcome: &'static str,
    /// The TS line that decides it, and why the outcome follows from the recorded output.
    reason: &'static str,
}

const ROWS: &[Row] = &[
    Row {
        base: "auth-cached",
        outcome: "credentials truthy; login accepted",
        reason: "user.ts:374 `JSON.parse(stdout)` is a token object, `if (credentials)` (375) is true so it is cached; \
                 user.ts:182-183 `data?.error` of the same object is undefined",
    },
    Row {
        base: "auth-refresh",
        outcome: "credentials truthy; login accepted",
        reason: "as auth-cached: a refreshed session prints the same token object",
    },
    Row {
        base: "auth-expired",
        outcome: "credentials falsy; login accepted",
        reason: "user.ts:374 `JSON.parse('null\\n')` is null, `if (credentials)` (375) is false so nothing is cached; \
                 user.ts:183 `null?.error` is undefined, so a login of that text would count as accepted",
    },
    Row {
        base: "auth-network-down",
        outcome: "credentials falsy; login accepted",
        reason: "as auth-expired: gogdl prints `null` after `Failed to refresh credentials` on stderr",
    },
    Row {
        base: "import-scratch-copy",
        outcome: "import build-id 56333733286993264 app-name 1769415595",
        reason: "library.ts:176 and games.ts:294 `JSON.parse(res.stdout)` is the info-file object; library.ts:182 \
                 searches the builds for its truthy `buildId` and games.ts:301 compares `String(data.appName)`",
    },
    Row {
        base: "import-empty-folder",
        outcome: "import unparsed 0",
        reason: "library.ts:176 and games.ts:294: gogdl crashed with a traceback (exit 1), stdout is empty, \
                 `JSON.parse('')` throws and the catch (library.ts:223, games.ts:295) takes it",
    },
    Row {
        base: "info-1542190742-windows",
        outcome: "info parsed",
        reason: "library.ts:902 passes (stdout non-empty) and library.ts:945 `JSON.parse(res.stdout)` reads the object",
    },
    Row {
        base: "info-1769415595-osx",
        outcome: "info parsed",
        reason: "as info-1542190742-windows",
    },
    Row {
        base: "info-capture-title",
        outcome: "info parsed",
        reason: "as info-1542190742-windows",
    },
    Row {
        base: "info-unknown-app",
        outcome: "info no-output",
        reason: "library.ts:902 `!res.stdout`: gogdl exits 1 with only the content-system error on stderr",
    },
    Row {
        base: "save-sync-download",
        outcome: "stored 1767225600.000000",
        reason: "games.ts:1176-1178 `if (res.stdout) syncStore.set(key, res.stdout.trim())`: the timestamp line",
    },
    Row {
        base: "save-sync-upload",
        outcome: "stored 1767225600.000000",
        reason: "as save-sync-download",
    },
    Row {
        base: "launch-capture-title",
        outcome: "launch line",
        reason: "no TS line reads it; the stdout is gogdl's `Launch command: [...]` line (the run exits 241 under the \
                 capture's sandbox)",
    },
];

const TWIN_SUFFIXES: [&str; 3] = ["", "--linux", "--win32"];
const PREFIXES: [&str; 5] = ["auth-", "import-", "info-", "save-sync-", "launch-"];

fn stdout_of(id: &str) -> String {
    load_transcript_named(id).pipe_text(Pipe::Stdout)
}

fn failure_len(failure: JsonFailure) -> usize {
    failure.utf16_len
}

/// The outcome name the Rust parsers produce for `stdout`, by the transcript family.
fn observe(base: &str, stdout: &str) -> String {
    if base.starts_with("auth-") {
        let credentials = match credentials(stdout) {
            Ok(c) if c.is_truthy() => "truthy".to_string(),
            Ok(_) => "falsy".to_string(),
            Err(f) => format!("unparsed {}", failure_len(f)),
        };
        let login = match login(stdout) {
            Login::Accepted(_) => "accepted".to_string(),
            Login::GogdlError => "gogdl-error".to_string(),
            Login::Unparsed(f) => format!("unparsed {}", failure_len(f)),
        };
        format!("credentials {credentials}; login {login}")
    } else if base.starts_with("import-") {
        match import_data(stdout) {
            Ok(data) => {
                let build = data.build_id().expect("not null").map_or_else(
                    || "none".to_string(),
                    |v| match v.to_value() {
                        serde_json::Value::String(text) => text,
                        other => other.to_string(),
                    },
                );
                let name = data.app_name_text().expect("not null");
                format!("import build-id {build} app-name {name}")
            }
            Err(f) => format!("import unparsed {}", failure_len(f)),
        }
    } else if base.starts_with("info-") {
        match install_info(stdout) {
            InstallInfo::NoOutput => "info no-output".to_string(),
            InstallInfo::Parsed(_) => "info parsed".to_string(),
            InstallInfo::Unparsed(f) => format!("info unparsed {}", failure_len(f)),
        }
    } else if base.starts_with("save-sync-") {
        match stored_timestamp(stdout) {
            Some(ts) => format!("stored {ts}"),
            None => "nothing stored".to_string(),
        }
    } else if base.starts_with("launch-") {
        match launch_command(stdout) {
            Some(_) => "launch line".to_string(),
            None => "no launch line".to_string(),
        }
    } else {
        panic!("{base} is in no family")
    }
}

fn base_of(id: &str) -> &str {
    id.strip_suffix("--linux")
        .or_else(|| id.strip_suffix("--win32"))
        .unwrap_or(id)
}

fn read_ids() -> Vec<String> {
    list_transcript_ids()
        .into_iter()
        .filter(|id| PREFIXES.iter().any(|p| id.starts_with(p)))
        .collect()
}

#[test]
fn every_row_names_its_transcripts_and_every_transcript_has_a_row() {
    let ids: BTreeSet<String> = read_ids().into_iter().collect();
    let mut wanted = BTreeSet::new();
    for row in ROWS {
        for suffix in TWIN_SUFFIXES {
            wanted.insert(format!("{}{suffix}", row.base));
        }
        assert!(row.reason.len() > 20, "{} has no reason", row.base);
    }
    assert_eq!(
        wanted, ids,
        "ROWS and the transcript directories name the same transcripts (missing rows on the right)"
    );
}

#[test]
fn each_transcript_gives_the_ts_outcome_through_its_parser() {
    let mut compared = 0;
    for id in read_ids() {
        let base = base_of(&id);
        let row = ROWS
            .iter()
            .find(|row| row.base == base)
            .unwrap_or_else(|| panic!("{id} has no ROWS entry"));
        let got = observe(base, &stdout_of(&id));
        assert_eq!(got, row.outcome, "{id} ({})", row.reason);
        compared += 1;
    }
    assert_eq!(compared, ROWS.len() * TWIN_SUFFIXES.len());
    println!("one-shot parsers compared {compared} transcripts");
}

/// A comparison able to fail: the row of a falsy answer is not the row of a truthy one.
#[test]
fn a_wrong_outcome_is_caught() {
    assert_ne!(
        observe("auth-expired", &stdout_of("auth-expired")),
        observe("auth-cached", &stdout_of("auth-cached"))
    );
    assert_ne!(
        observe("info-unknown-app", &stdout_of("info-unknown-app")),
        observe("info-capture-title", &stdout_of("info-capture-title"))
    );
}

/// The `Launch command:` line is the rest of the line, in the three launch transcripts and nowhere else.
#[test]
fn launch_command_hits_once_per_launch_transcript_and_nowhere_else() {
    let mut hits = Vec::new();
    for id in list_transcript_ids() {
        let transcript = load_transcript_named(&id);
        // Any pipe: the line is looked for in the whole transcript's text.
        let all = transcript.text();
        let stdout = transcript.pipe_text(Pipe::Stdout);
        let stderr = transcript.pipe_text(Pipe::Stderr);
        let found = launch_command(&all);
        assert_eq!(
            found.is_some(),
            launch_command(&stdout).is_some() || launch_command(&stderr).is_some(),
            "{id}: the line is on one pipe"
        );
        if let Some(rest) = found {
            // The independent reading: the text between the prefix and the first line end.
            let at = all.find("Launch command: ").expect("the prefix is there");
            let line = all[at + "Launch command: ".len()..]
                .split(['\n', '\r'])
                .next()
                .expect("a line");
            assert_eq!(rest, line, "{id}");
            assert!(
                rest.starts_with("['") && rest.ends_with("']"),
                "{id}: {rest}"
            );
            hits.push(id);
        }
    }
    assert_eq!(
        hits,
        [
            "launch-capture-title",
            "launch-capture-title--linux",
            "launch-capture-title--win32"
        ]
    );
}
