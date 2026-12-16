//! The Rust replay of nile's parsers over the goldens recorded from the TypeScript (92.2-04 recorded `golden/parsers`
//! and `golden/install` over the real 92.2-03 transcripts): the line, progress and JSON readers must answer what the
//! TypeScript answered, under every cut of the output.
//!
//! - `golden/parsers`: 96 cases, 8 real transcripts x 3 platforms x 4 cuts (`recorded`, `line`, `whole`,
//!   `split-mid-line`; the win32 twins are fed with CRLF). Each case is cut again here ([`fragment`]) and the pieces must
//!   equal the ones the recording delivered, then the parser of its entry reads them: the version text, the
//!   `list-updates` ids, the install info and the login data. The 24 `library sync` cases and the probe verdict of the
//!   `list-updates` cases belong to the classifiers (`golden_classify.rs`), and [`CLASSIFIER_ENTRIES`] names them so no
//!   case goes unread.
//! - `golden/install`: 75 cases; each case's observed install and update calls are fed to one [`ProgressParser`] and
//!   the updates it answers must equal the case's `progress`, field for field, and its logged line.
//! - the transcripts: every transcript's recorded `parserMatchCounts` must equal what the Rust patterns count.
//!
//! Each comparison is proved able to fail, and each family prints `compared N floor N`.

use gamelib_nile::parse::json::{parse_install_info, parse_list_updates, parse_login_data};
use gamelib_nile::parse::lines::{has_error_line, import_error, version_text};
use gamelib_nile::parse::progress::{Action, Progress, ProgressParser};
use gamelib_nile::parse::{js, match_counts};
use gamelib_nile::testing::{
    assert_floor, fragment, golden_cases, golden_dir, list_transcript_ids, load_transcript_named,
    manifest_of, Chunk, Fragmentation, Pipe,
};
use serde_json::Value;

/// The entries `golden_classify.rs` replays (their verdicts are the classifiers' answer, not the parsers').
const CLASSIFIER_ENTRIES: &[&str] = &["NileLibraryManager.refresh"];

/// The cases of each family of `golden/parsers`, measured.
const VERSION_FLOOR: usize = 12;
const LIST_UPDATES_FLOOR: usize = 36;
const INSTALL_INFO_FLOOR: usize = 12;
const LOGIN_DATA_FLOOR: usize = 12;
const CLASSIFIER_FLOOR: usize = 24;
/// The cases of `golden/install` (the MANIFEST floor).
const INSTALL_FLOOR: usize = 75;
/// The real transcripts (16) and their two synthetic twins each.
const TRANSCRIPT_FLOOR: usize = 48;

fn pieces_of(value: &Value) -> Vec<Chunk> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("a delivered list is not an array"))
        .iter()
        .map(|piece| Chunk {
            pipe: match piece["pipe"].as_str() {
                Some("stdout") => Pipe::Stdout,
                Some("stderr") => Pipe::Stderr,
                other => panic!("a delivered piece's pipe is {other:?}"),
            },
            text: piece["text"].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

fn pipe_text(pieces: &[Chunk], pipe: Pipe) -> String {
    pieces
        .iter()
        .filter(|p| p.pipe == pipe)
        .map(|p| p.text.as_str())
        .collect()
}

/// The pieces a parsers case delivers: the case's transcript cut by its mode and CRLF flag. Every non-empty entry of
/// the recording's `delivered` must equal them, so the cut here is the cut there.
fn parsers_pieces(name: &str, case: &Value) -> Result<Vec<Chunk>, String> {
    let input = &case["input"];
    let transcript = input["transcript"]
        .as_str()
        .ok_or_else(|| format!("{name}: no transcript"))?;
    let mode = input["mode"]
        .as_str()
        .and_then(Fragmentation::from_name)
        .ok_or_else(|| format!("{name}: unknown mode {:?}", input["mode"]))?;
    let crlf = input["crlf"].as_bool().unwrap_or(false);
    let pieces = fragment(&load_transcript_named(transcript).chunks, mode, crlf);
    let delivered = case["delivered"]
        .as_array()
        .ok_or_else(|| format!("{name}: no delivered"))?;
    for (at, entry) in delivered.iter().enumerate() {
        if entry.as_array().is_some_and(|list| !list.is_empty()) && pieces_of(entry) != pieces {
            return Err(format!(
                "{name}: delivered[{at}] is not the cut {mode:?} of {transcript}"
            ));
        }
    }
    Ok(pieces)
}

/// `result.returned[<key>].returned`.
fn returned<'a>(name: &str, case: &'a Value, key: &str) -> Result<&'a Value, String> {
    case["result"]["returned"][key]
        .get("returned")
        .ok_or_else(|| format!("{name}: result.returned has no `{key}` return"))
}

/// One `golden/parsers` case of a parser family: the parser's answer must equal the recorded one.
fn replay_parsers_case(name: &str, case: &Value) -> Result<Option<&'static str>, String> {
    let entry = case["entry"].as_str().unwrap_or("");
    if CLASSIFIER_ENTRIES.contains(&entry) {
        return Ok(None);
    }
    let pieces = parsers_pieces(name, case)?;
    let stdout = pipe_text(&pieces, Pipe::Stdout);
    let stderr = pipe_text(&pieces, Pipe::Stderr);
    match entry {
        "getNileVersion" => {
            let expected = returned(name, case, "getNileVersion")?;
            let actual = Value::from(version_text(&stdout));
            if *expected != actual {
                return Err(format!("{name}: version {actual:?}, recorded {expected:?}"));
            }
            Ok(Some("version"))
        }
        "NileLibraryManager.listUpdateableGames + probeNileSession" => {
            let expected = returned(name, case, "NileLibraryManager.listUpdateableGames")?;
            let ids = parse_list_updates(&stdout)
                .map_err(|e| format!("{name}: list-updates did not parse: {e}"))?;
            let actual = serde_json::to_value(&ids).map_err(|e| e.to_string())?;
            if *expected != actual {
                return Err(format!("{name}: ids {actual:?}, recorded {expected:?}"));
            }
            // The zero-installed run prints an ERROR line and still exits 0 with `[]`: the line is seen, the ids stay empty.
            let none_installed = name.starts_with("list-updates-none-installed");
            if none_installed != has_error_line(&stderr) && !name.starts_with("auth-expired") {
                return Err(format!(
                    "{name}: error line seen {}, expected {none_installed}",
                    has_error_line(&stderr)
                ));
            }
            Ok(Some("list-updates"))
        }
        "NileLibraryManager.getInstallInfo" => {
            let expected = returned(name, case, "NileLibraryManager.getInstallInfo")?;
            let info =
                parse_install_info(&stdout).map_err(|e| format!("{name}: install info: {e}"))?;
            let size = js::json_number(info.download_size);
            let manifest = &expected["manifest"];
            if manifest["download_size"] != size || manifest["disk_size"] != size {
                return Err(format!("{name}: size {size}, recorded manifest {manifest}"));
            }
            Ok(Some("install-info"))
        }
        "NileUser.getLoginData" => {
            let expected = returned(name, case, "NileUser.getLoginData")?;
            let data = parse_login_data(&stdout).map_err(|e| format!("{name}: login data: {e}"))?;
            let actual = serde_json::to_value(&data).map_err(|e| e.to_string())?;
            if *expected != actual {
                return Err(format!(
                    "{name}: login data differs from the recorded return"
                ));
            }
            Ok(Some("login-data"))
        }
        other => Err(format!("{name}: no parser family for entry `{other}`")),
    }
}

#[test]
fn every_golden_parsers_case_is_read_by_its_parser() {
    let cases = golden_cases("parsers");
    let (count, floor) = manifest_of(&golden_dir("parsers"));
    assert_eq!(cases.len(), count, "MANIFEST count is not the case count");
    let mut tally = std::collections::BTreeMap::<&str, usize>::new();
    let mut classifier = 0;
    for (name, case) in &cases {
        match replay_parsers_case(name, case).unwrap_or_else(|e| panic!("{e}")) {
            Some(family) => *tally.entry(family).or_default() += 1,
            None => classifier += 1,
        }
    }
    let of = |family: &str| tally.get(family).copied().unwrap_or(0);
    assert_floor("parsers version", of("version"), VERSION_FLOOR);
    assert_floor(
        "parsers list-updates",
        of("list-updates"),
        LIST_UPDATES_FLOOR,
    );
    assert_floor(
        "parsers install-info",
        of("install-info"),
        INSTALL_INFO_FLOOR,
    );
    assert_floor("parsers login-data", of("login-data"), LOGIN_DATA_FLOOR);
    assert_floor("parsers classifier-owned", classifier, CLASSIFIER_FLOOR);
    // Every case is claimed by exactly one family, so the sum is the whole directory.
    assert_floor(
        "parsers total",
        of("version") + of("list-updates") + of("install-info") + of("login-data") + classifier,
        floor,
    );
}

#[test]
fn a_parsers_case_with_a_different_answer_or_a_different_cut_is_refused() {
    let cases = golden_cases("parsers");
    let pick = |id: &str| {
        cases
            .iter()
            .find(|(n, _)| n == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    let (name, case) = pick("install-info--recorded");
    let mut broken = case.clone();
    broken["result"]["returned"]["NileLibraryManager.getInstallInfo"]["returned"]["manifest"]
        ["download_size"] = Value::from(1);
    assert!(replay_parsers_case(name, &broken)
        .unwrap_err()
        .contains("size"));

    let (name, case) = pick("version--whole");
    let mut broken = case.clone();
    broken["result"]["returned"]["getNileVersion"]["returned"] = Value::from("9.9.9");
    assert!(replay_parsers_case(name, &broken)
        .unwrap_err()
        .contains("version"));

    let (name, case) = pick("auth-expired--recorded");
    let mut broken = case.clone();
    broken["input"]["mode"] = Value::from("split-mid-line");
    assert!(replay_parsers_case(name, &broken)
        .unwrap_err()
        .contains("is not the cut"));
}

// ---------------------------------------------------------------------------------------------------------------
// golden/install: the progress updates

/// The title of `app` in the case's seeded library (`library.json`), for the logged line.
fn title_of(case: &Value, app: &str) -> Option<String> {
    case["input"]["seed"]["warm"]["config"]["library.json"]
        .as_array()?
        .iter()
        .find(|game| game["id"] == app)
        .and_then(|game| game["product"]["title"].as_str())
        .map(str::to_string)
}

/// The updates the parser answers over a case's observed install and update calls, in order; one parser for the case,
/// as the TypeScript game object was one. Each is `(status, progress object, logged line)`.
fn updates_of(
    name: &str,
    case: &Value,
    title: &str,
) -> Result<Vec<(String, Value, String)>, String> {
    let calls = case["runnerCalls"]
        .as_array()
        .ok_or_else(|| format!("{name}: no runnerCalls"))?;
    let delivered = case["delivered"]
        .as_array()
        .ok_or_else(|| format!("{name}: no delivered"))?;
    let mut parser = ProgressParser::new();
    let mut updates = Vec::new();
    for (at, call) in calls.iter().enumerate() {
        let action = match call["commandParts"][0].as_str() {
            Some("install") if call["observe"] == true => Action::Installing,
            Some("update") if call["observe"] == true => Action::Updating,
            _ => continue,
        };
        let pieces = pieces_of(
            delivered
                .get(at)
                .ok_or_else(|| format!("{name}: call {at} has no delivered list"))?,
        );
        for piece in &pieces {
            if let Some(update) = parser.on_chunk(&piece.text) {
                updates.push((
                    action.as_str().to_string(),
                    update.to_value(),
                    format!("INFO Nile: {}", update.log_line(title)),
                ));
            }
        }
    }
    Ok(updates)
}

/// One `golden/install` case: the updates must equal the recorded `progress`, and the logged lines the recorded `log`.
fn replay_install_case(name: &str, case: &Value) -> Result<usize, String> {
    let expected = case["progress"]
        .as_array()
        .ok_or_else(|| format!("{name}: no progress"))?;
    let title = expected
        .first()
        .and_then(|first| first["appName"].as_str())
        .and_then(|app| title_of(case, app))
        .unwrap_or_default();
    let updates = updates_of(name, case, &title)?;
    if updates.len() != expected.len() {
        return Err(format!(
            "{name}: {} updates, recorded {}",
            updates.len(),
            expected.len()
        ));
    }
    for (at, (update, recorded)) in updates.iter().zip(expected).enumerate() {
        if recorded["runner"] != "nile" || recorded["status"] != update.0.as_str() {
            return Err(format!(
                "{name}: update {at}: status {}, recorded {}",
                update.0, recorded["status"]
            ));
        }
        if recorded["progress"] != update.1 {
            return Err(format!(
                "{name}: update {at}: {}, recorded {}",
                update.1, recorded["progress"]
            ));
        }
    }
    let logged: Vec<&str> = case["log"]
        .as_array()
        .map(|lines| {
            lines
                .iter()
                .filter_map(Value::as_str)
                .filter(|line| line.starts_with("INFO Nile: Progress for "))
                .collect()
        })
        .unwrap_or_default();
    let ours: Vec<&str> = updates.iter().map(|u| u.2.as_str()).collect();
    if logged != ours {
        return Err(format!("{name}: the logged progress lines differ"));
    }
    Ok(updates.len())
}

#[test]
fn every_golden_install_case_gets_the_updates_the_typescript_sent() {
    let cases = golden_cases("install");
    let (count, floor) = manifest_of(&golden_dir("install"));
    assert_eq!(cases.len(), count, "MANIFEST count is not the case count");
    let mut compared = 0;
    let mut updates = 0;
    for (name, case) in &cases {
        updates += replay_install_case(name, case).unwrap_or_else(|e| panic!("{e}"));
        compared += 1;
    }
    assert_floor("install progress", compared, floor.max(INSTALL_FLOOR));
    // The real capture is in there: at least the 166 + 166 + 1 + 19 + 8 + 142 updates, on three platforms.
    assert!(
        updates >= 3 * (166 + 166 + 1 + 19 + 8 + 142),
        "{updates} updates"
    );
}

#[test]
fn an_install_case_with_a_changed_update_or_count_is_refused() {
    let cases = golden_cases("install");
    let (name, case) = cases
        .iter()
        .find(|(n, _)| n == "install-real--darwin")
        .expect("install-real--darwin");
    let mut broken = case.clone();
    broken["progress"][3]["progress"]["percent"] = Value::from(99.5);
    assert!(replay_install_case(name, &broken)
        .unwrap_err()
        .contains("update 3"));
    let mut broken = case.clone();
    broken["progress"].as_array_mut().expect("progress").pop();
    assert!(replay_install_case(name, &broken)
        .unwrap_err()
        .contains("updates, recorded"));
}

// ---------------------------------------------------------------------------------------------------------------
// the real install capture, under each cut

fn updates_under(transcript: &str, mode: Fragmentation, crlf: bool) -> Vec<Progress> {
    let pieces = fragment(&load_transcript_named(transcript).chunks, mode, crlf);
    let mut parser = ProgressParser::new();
    pieces
        .iter()
        .filter_map(|p| parser.on_chunk(&p.text))
        .collect()
}

#[test]
fn the_progress_parser_depends_on_how_the_output_is_cut_as_the_typescript_did() {
    // The 92.2-09 finding: on the real 298-piece install capture the recorded and per-line cuts give 166 updates, one
    // whole piece gives 1, and a cut in the middle of every line gives none. Parity, not a fix.
    for crlf in [false, true] {
        assert_eq!(
            updates_under("install", Fragmentation::Recorded, crlf).len(),
            166
        );
        assert_eq!(
            updates_under("install", Fragmentation::Line, crlf).len(),
            166
        );
        assert_eq!(
            updates_under("install", Fragmentation::Whole, crlf).len(),
            1
        );
        assert_eq!(
            updates_under("install", Fragmentation::SplitMidLine, crlf).len(),
            0
        );
    }
    // The first update mixes fields from different lines: percent 0.43 with bytes 0.00MB.
    let first = &updates_under("install", Fragmentation::Recorded, false)[0];
    assert_eq!(first.percent, 0.43);
    assert_eq!(first.bytes, "0.00MB");
}

// ---------------------------------------------------------------------------------------------------------------
// import: the one error line the TypeScript read

#[test]
fn the_import_error_line_is_read_from_the_stderr_of_a_run_that_exits_zero() {
    for (name, case) in golden_cases("install")
        .iter()
        .filter(|(n, _)| n.starts_with("import-error-line--"))
    {
        let recorded = case["result"]["returned"]["error"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: no recorded error"));
        let stderr = case["result"]["returned"]["stderr"].as_str().unwrap_or("");
        assert_eq!(import_error(stderr).as_deref(), Some(recorded), "{name}");
    }
    // The install case with an `[DOWNLOAD]` ERROR line is not an import error: install() never read it.
    for (name, case) in golden_cases("install")
        .iter()
        .filter(|(n, _)| n.starts_with("install-error-line--"))
    {
        let stderr: String = case["delivered"][0]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|p| p["text"].as_str())
                    .collect::<String>()
            })
            .unwrap_or_default();
        assert!(has_error_line(&stderr), "{name}");
        assert_eq!(import_error(&stderr), None, "{name}");
    }
}

// ---------------------------------------------------------------------------------------------------------------
// the transcripts: the recorded pattern counts

#[test]
fn every_transcript_counts_the_patterns_the_recorder_counted() {
    let mut compared = 0;
    for id in list_transcript_ids() {
        let transcript = load_transcript_named(&id);
        let recorded = &transcript.meta["parserMatchCounts"];
        for (pipe, label) in [(Pipe::Stdout, "stdout"), (Pipe::Stderr, "stderr")] {
            for (field, count) in match_counts(&transcript.pipe_text(pipe)) {
                let key = format!("{label}.{field}");
                assert_eq!(
                    recorded[&key].as_u64(),
                    Some(count as u64),
                    "{id}: {key}, recorded {}",
                    recorded[&key]
                );
            }
        }
        compared += 1;
    }
    assert_floor("transcript match counts", compared, TRANSCRIPT_FLOOR);
}
