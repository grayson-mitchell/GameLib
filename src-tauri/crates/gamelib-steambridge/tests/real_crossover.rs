//! The real-CrossOver arm of the bridge's clone core (97.1-01): the Rust ntdll patch over this Mac's installed CrossOver.
//!
//! **The named, read-only real-profile arm of the two-profile rule** (`Skill("gamelib-conventions")`, "Fake-HOME
//! isolation"). Every other test of the clone core runs over a recording or a synthetic image; this file is the one place
//! that reads the operator's installed `CrossOver.app`, because the defect it guards (a pinned row that no longer matches
//! the vendor's real file, or a patch that does not reproduce the pinned hash over it) can only show against the real
//! file. From later 97.1 plans it also reads the operator's app data for the same reason. It is declared here so nobody
//! tidies it into an isolated profile: an isolated run would be permanently green against a changed CrossOver.
//!
//! **Read-only (D-07, T-97.1-02).** Every input is opened for reading only (`fs::metadata`, `fs::read`). Nothing is
//! written, re-signed or patched inside `CrossOver.app`, and nothing is written at all today; a later test that needs a
//! scratch file puts it inside a `tempfile` directory and never beside an input. The skip line below names an input by
//! word, never a path (T-28-04).
//!
//! **`GAMELIB_REQUIRE_REAL_CROSSOVER=1`** turns a missing input (the installed CrossOver's ntdll, or the shipped detour
//! payload) into a failing test instead of a skip. Without it a missing input skips with one `eprintln!` line, so CI and
//! a machine without CrossOver stay green and a developer's Mac can demand the proof. Only the exact value `1` requires:
//! `0`, an empty value and `true` do not, so a stray export cannot turn a skip into a failure by accident.
//!
//! The detour payload is `build/steamclient-layer/steamclient-layer-cx<build>/detour-cx<build>.bin` under the repo root.
//! `/build` is gitignored, so a fresh worktree links `build/steamclient-layer` to the main checkout's copy.

use std::fs;
use std::path::{Path, PathBuf};

use gamelib_steambridge::clone::ntdll_patch::{apply_ntdll_patch, sha256_hex, NtdllPatchResult};
use gamelib_steambridge::clone::patch_table::{find_ntdll_patch_row, NtdllPatchRow};

/// The environment variable that turns a missing real-CrossOver input into a failure.
const REQUIRE_VAR: &str = "GAMELIB_REQUIRE_REAL_CROSSOVER";

/// The pinned build this arm proves (`NTDLL_PATCH_ROWS`' one row).
const BUILD: &str = "26.3.0.39832";

/// The installed CrossOver's root (`runnerCrossover.ts`: `/Applications/CrossOver.app` + `SharedSupport/CrossOver`).
const CROSSOVER_ROOT: &str = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver";

/// `NTDLL_REL` of `runnerCrossover.ts`, inside [`CROSSOVER_ROOT`].
const NTDLL_REL: &str = "lib/wine/x86_64-windows/ntdll.dll";

/// `MAX_NTDLL_BYTES` of `runnerCrossover.ts`: a file past it is not the ntdll this patch was measured against.
const MAX_NTDLL_BYTES: u64 = 16 * 1024 * 1024;

/// A detour payload is a few kilobytes; one past this is not the shipped payload.
const MAX_PAYLOAD_BYTES: u64 = 1024 * 1024;

/// Whether a missing real-CrossOver input is a failure: only `GAMELIB_REQUIRE_REAL_CROSSOVER=1` makes it one.
fn required_by(value: Option<&str>) -> bool {
    value == Some("1")
}

/// Whether this run requires the real inputs (`GAMELIB_REQUIRE_REAL_CROSSOVER=1`).
fn require_real_crossover() -> bool {
    required_by(std::env::var(REQUIRE_VAR).ok().as_deref())
}

/// What a missing input comes to: a failure message when required, otherwise the one skip line (never a path).
fn missing_outcome(required: bool, input: &str) -> Result<String, String> {
    if required {
        Err(format!(
            "{REQUIRE_VAR}=1 but the real-CrossOver input `{input}` is missing"
        ))
    } else {
        Ok(format!(
            "skipped: the real-CrossOver input `{input}` is missing (set {REQUIRE_VAR}=1 to fail instead)"
        ))
    }
}

/// The installed CrossOver's ntdll.
fn installed_ntdll_path() -> PathBuf {
    Path::new(CROSSOVER_ROOT).join(NTDLL_REL)
}

/// The shipped detour payload, under the repo root (this crate is `src-tauri/crates/gamelib-steambridge`).
fn detour_payload_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("build/steamclient-layer")
        .join(format!("steamclient-layer-cx{BUILD}"))
        .join(format!("detour-cx{BUILD}.bin"))
}

/// Reads `path` (read-only) when it is a regular file within `max` bytes. A missing input is a skip, or a failure when
/// [`require_real_crossover`]; a file that exists but is not the expected kind is always a failure.
fn read_input(input: &str, path: &Path, max: u64) -> Option<Vec<u8>> {
    let Ok(meta) = fs::metadata(path) else {
        match missing_outcome(require_real_crossover(), input) {
            Ok(line) => eprintln!("{line}"),
            Err(failure) => panic!("{failure}"),
        }
        return None;
    };
    assert!(
        meta.is_file(),
        "the real-CrossOver input `{input}` is not a file"
    );
    assert!(
        meta.len() <= max,
        "the real-CrossOver input `{input}` is larger than {max} bytes"
    );
    Some(
        fs::read(path)
            .unwrap_or_else(|e| panic!("cannot read the real-CrossOver input `{input}`: {e}")),
    )
}

fn installed_ntdll() -> Option<Vec<u8>> {
    read_input("installed ntdll", &installed_ntdll_path(), MAX_NTDLL_BYTES)
}

fn detour_payload() -> Option<Vec<u8>> {
    read_input("detour payload", &detour_payload_path(), MAX_PAYLOAD_BYTES)
}

/// The pinned row for [`BUILD`], found by its own clean hash (so the lookup is held to the table, not to a copy of it).
fn pinned_row(clean_sha256: &str) -> Option<&'static NtdllPatchRow<'static>> {
    find_ntdll_patch_row(BUILD, clean_sha256)
}

#[test]
fn ntdll_real_installed_file_is_the_pinned_clean_ntdll() {
    let Some(ntdll) = installed_ntdll() else {
        return;
    };
    let sha = sha256_hex(&ntdll);
    let row = pinned_row(&sha).unwrap_or_else(|| {
        panic!("the installed ntdll hashes to {sha}, which is no pinned row for {BUILD}")
    });
    assert_eq!(ntdll.len(), row.clean_size, "the installed ntdll's size");
    assert_eq!(sha, row.clean_sha256, "the installed ntdll's clean sha256");
}

#[test]
fn ntdll_real_allowlist_accepts_only_the_installed_hash() {
    let Some(ntdll) = installed_ntdll() else {
        return;
    };
    let sha = sha256_hex(&ntdll);
    assert!(
        find_ntdll_patch_row(BUILD, &sha).is_some(),
        "the allowlist must accept the installed ntdll"
    );
    // D-08: the same hash under any other build, and this build under any other hash, patches nothing.
    assert!(find_ntdll_patch_row("26.3.0.1", &sha).is_none());
    assert!(find_ntdll_patch_row(BUILD, &"0".repeat(64)).is_none());
}

#[test]
fn ntdll_real_patch_reproduces_the_pinned_patched_hash() {
    let (Some(ntdll), Some(payload)) = (installed_ntdll(), detour_payload()) else {
        return;
    };
    let row = pinned_row(&sha256_hex(&ntdll)).expect("the installed ntdll is the pinned clean one");
    match apply_ntdll_patch(&ntdll, &payload, row) {
        NtdllPatchResult::Patched { bytes, sha256 } => {
            assert_eq!(sha256, row.patched_sha256, "the patched ntdll's sha256");
            assert_eq!(sha256_hex(&bytes), row.patched_sha256);
            assert_ne!(bytes.len(), ntdll.len(), "the patch adds a section");
        }
        NtdllPatchResult::Refused(reason) => panic!("the real ntdll was refused: {reason}"),
    }
}

#[test]
fn ntdll_real_a_changed_installed_file_would_be_refused_not_patched() {
    let (Some(ntdll), Some(payload)) = (installed_ntdll(), detour_payload()) else {
        return;
    };
    let row = pinned_row(&sha256_hex(&ntdll)).expect("the installed ntdll is the pinned clean one");
    // An in-memory copy with one byte changed: the clean hash no longer matches, so nothing is patched.
    let mut changed = ntdll.clone();
    let last = changed.len() - 1;
    changed[last] ^= 0xff;
    assert_eq!(
        apply_ntdll_patch(&changed, &payload, row),
        NtdllPatchResult::Refused("clean sha256 differs from pinned value")
    );
}

// The guard on the guard: the variable parses as documented, and a missing input is a failure only when required.

#[test]
fn only_the_exact_value_one_requires_the_real_inputs() {
    assert!(required_by(Some("1")));
    for not in [
        None,
        Some("0"),
        Some(""),
        Some("true"),
        Some("yes"),
        Some(" 1"),
    ] {
        assert!(!required_by(not), "{not:?} must not require");
    }
}

#[test]
fn a_missing_input_fails_when_required_and_skips_otherwise() {
    let skip = missing_outcome(false, "installed ntdll").expect("a skip, not a failure");
    assert!(skip.contains("installed ntdll") && skip.contains(REQUIRE_VAR));
    assert!(!skip.contains('/'), "the skip line names no path: {skip}");
    let failure = missing_outcome(true, "detour payload").expect_err("required means a failure");
    assert!(failure.contains("detour payload") && !failure.contains('/'));
}
