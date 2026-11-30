---
phase: quick-261128-r51
verified: 2026-11-28T00:00:00Z
status: passed
score: 7/7 must-haves verified
behavior_unverified: 0
gaps: []
warnings:
  - "7ccf85861 (RED) commits a failing test to main on its own (bisect hazard)"
---

# Quick 261128-r51 Verification Report

**Goal:** Fix the Linux `.desktop` `Exec=` so appName/runner with space, `&` or `%` no longer break the launch; follow the todo's Direction; move the todo to completed/.
**Status:** passed (one WARNING, no gaps)

## Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Written `Exec=` parses under the Desktop Entry spec to `xdg-open` + one URL that decodes to the inputs (46 pairs) | VERIFIED | `desktop_exec_quoting` 3 passed on HEAD; `exec_launch_arg` in `linux.rs` is `launch_url(.., true).replace('%', "%%")` wrapped in `"` |
| 2 | New and legacy entries still proven GameLib's; remove works | VERIFIED | `proof.rs` has both prefixes; `remove` 13 passed |
| 3 | No golden re-recorded; 65 linux deltas, both replays apply them | VERIFIED | `git diff 60fbb2e19` over fixtures and add.rs touches only `deltas.json`; `golden_text` 9 and `golden_add` 35 passed |
| 4 | Name= escape (D-2), 4 cases carry the Name= reason | VERIFIED | `name_value` in `linux.rs`; round-trip test passes |
| 5 | `encode_uri_component` / `launch_url` code unchanged; `add.rs` untouched | VERIFIED | `launch_url.rs` diff vs `60fbb2e19` has 0 non-`//!` changed lines |
| 6 | Todo moved to `completed/` with `## Resolution`; pending copy gone | VERIFIED | `completed/` holds it; `pending/` has only the unrelated 2026-11-24 todo |
| 7 | `cargo test -p gamelib-shortcuts` green; fmt clean | VERIFIED | Run by me: 113+3+35+5+4+17+9+8+13(+1 ign)+13+1 = 221 passed, 0 failed. `cargo fmt --check` exit 0 |

## Requested checks

1. **RED commit alone (WARNING).** `7ccf85861` adds only `tests/desktop_exec_quoting.rs`. Its own message says 46 name pairs fail, and the parent has the unquoted writer. So `main` carries a red commit, and a bisect landing on it sees a failure. This is a bisect hazard, not a gap: `31b8f9a03` follows immediately and the end state is green.
2. **`2ea261655` revertible alone: YES.** In a throwaway worktree off HEAD, `git revert --no-commit 2ea261655` applied cleanly (it auto-merged `linux.rs` past the later docs commit). `cargo test -p gamelib-shortcuts` on that tree: 112 lib, 2 `desktop_exec_quoting`, 35, 9, 13 and the rest passed, 0 failed. The worktree and its target dir were removed.
3. **Handler decodes back to the originals: YES.** `src/backend/protocol.ts` does `new URL(urlStr)` (line 35), then `url.searchParams.get('appName')` and `get('runner')` (lines 172-173), which form-decode `%XX`. The `url::Url::query_pairs()` round trip in the test uses the same WHATWG decoding. The shell's `protocol_url_arg` (`single_instance.rs`) forwards the original string byte for byte and only rejects ASCII control characters and URLs over 2048 bytes. Encoded names hold no control character, so the newline and tab names that were dropped before now pass. The old-style pathname branch (`url.pathname`) is not hit, because the encoded values stay in the query.

## Anti-patterns

No TODO/FIXME/XXX/TBD in the touched Rust files. The 2048-byte URL cap now applies to the encoded URL (a very long name could exceed it). That is pre-existing behaviour on the Windows `.lnk` arm too. Not a gap.

## Human verification

None required. A real launcher (GLib, KDE) was not run on Linux. The plan's spec-conforming in-test parser stands in for it, so this is a residual, not a blocker.

_Verifier: Claude (gsd-verifier)_
