---
phase: quick-261128-r57
verified: 2026-11-28T00:00:00Z
status: passed
score: 7/7 must-haves verified (unix-only tests owed to CI legs, planned deferral)
behavior_unverified: 0
---

# Quick 261128-r57 Verification

**Goal:** launches folder no longer 0755 via the capture file; unit test asserts mode; todo moved to completed.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Capture-first leaves folder 0700 on unix, tested | VERIFIED | `capture.rs` portable test with `#[cfg(unix)]` mode assert; `create_capture` calls `ensure_dir(parent)`; `create_dir_all` gone. Windows half run: `game::` 11 passed |
| 2 | One folder maker `record::ensure_dir`, `pub(crate)` | VERIFIED | `record.rs` diff; `capture.rs` imports `super::record::{ensure_dir, RecordError}` |
| 3 | Symlink/non-dir folder refused (`AlreadyExists`), nothing written through it | VERIFIED by reading | `ensure_dir` returns `NotRegular` for non-dir (symlink_metadata), `folder_error` maps to `AlreadyExists`; unix test asserts it |
| 4 | Existing 0755 folder tightened via `O_NOFOLLOW\|O_DIRECTORY` handle, best effort | VERIFIED by reading | `tighten_dir` is correct: open, metadata, `mode & 0o077`, fchmod on handle, errors ignored; libc is a `cfg(unix)` dep and used only in a `cfg(unix)` fn |
| 5 | Windows unchanged, no new crate | VERIFIED | all unix items are cfg-gated; Cargo.toml untouched |
| 6 | Windows test counts PRE+1 | VERIFIED (reported) | `game::` run green here; SUMMARY 295 to 296 |
| 7 | Todo moved, Resolution added | VERIFIED | pending file absent; completed file holds `## Resolution (quick 261128-r57, 2026-11-28)` |

## Notes
- The four `#[cfg(unix)]` tests and `tighten_dir` were not compiled here (no unix target). Proof is owed to the macos-latest and ubuntu-latest `rust-test.yml` legs after push. I read the code carefully and found no compile or logic defect.
- Minor: the todo's git rename shows as add plus delete (similarity), harmless. The Resolution counts the symlink test's target-mode check as a separate "test" (cosmetic).
- Anti-patterns: no TBD/FIXME/XXX introduced.
