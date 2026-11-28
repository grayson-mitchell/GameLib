---
phase: quick-261128-dth
verified: 2026-11-28T00:00:00Z
status: passed
score: 7/7 must-haves verified
behavior_unverified: 0
overrides_applied: 0
---

# Quick 261128-dth Verification Report

**Goal:** A quit-killed launch with no after script must not keep its record or be logged as owing a script. Move the todo to completed/.
**Status:** passed (fingerprint fields not written: `gsd-tools` is not on PATH in this shell)

## Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Re-adopted game, no after script, quit-killed: record removed, play time once, one short line, next start reads 0/0/0/0 | VERIFIED | `quit_killed_record` returns `OwesNothing` and takes the record; `mark_quit_killed` calls `remove_record`. `readopt.rs` tail logs the short line unless `owes_after_script()`. Test `the_quit_kill_of_an_adopted_game_with_no_after_script_removes_its_record` passes. |
| 2 | Funnel launch, no after script, quit-killed: no record, short line `(stubapp) was ended by the quit` | VERIFIED | `run.rs` lead tail uses the same `owes_after_script()` choice. Test `quit_kill_through_the_funnel_of_a_game_with_no_after_script_removes_its_record` passes. |
| 3 | Launch that owes a script is unchanged (D-31): record rewritten as `quitKilled` with `killed_at_ms`, script owed at next start, owed line exactly once | VERIFIED | The `Owed` arm sets `RecordState::QuitKilled` and `killed_at_ms` and `write_atomic`s as before. Existing tests (readopt.rs:954 `assert_eq!(kept.state, RecordState::QuitKilled)`, stub_game.rs:1214) are kept and now pin the exact owed line. `a_quit_killed_record_runs_its_after_script_at_boot_then_is_removed` passes. |
| 4 | Removal adds no spawn, timer or task inside the 5 s budget | VERIFIED | The diff in `record.rs` and `session.rs` is one synchronous `remove_record` call (`symlink_metadata` plus `remove_file`) in the existing QuitHook, replacing the former `write_atomic`. No `spawn`, `tokio`, timer or `Registrant` is added. A failed removal is one fixed warning, `Launch record not removed ({word})`, with no path. |
| 5 | An earlier build's `quitKilled` record with no script is still removed by the next start | VERIFIED | The `owed_script` `None` arm is unchanged in behaviour (comment only) and still calls `remove_record`. |
| 6 | No golden fixture changed; test counts PRE/PRE+1 | VERIFIED | The commits touch only the 4 src files and 2 test files. Run totals are readopt 18 and stub_game 16, which matches the SUMMARY's PRE+1 claim. funnel, single_flight and `--lib funnel::` were not re-counted against PRE here; they pass. |
| 7 | Todo moved to completed/ with a Resolution section | VERIFIED | `.planning/todos/completed/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md` exists and has `## Resolution (quick 261128-dth, 2026-11-28)` at line 41. Nothing is left in pending/. |

## Full-crate run

`cargo test -p gamelib-launch` (from `src-tauri/`): exit 0, **292 passed, 0 failed** across all targets. Items dt7 to dth do not break each other.

## Anti-patterns

None found in the modified code. No TODO, FIXME or XXX added.

## Notes

- Subtle logic is correct. `owes_after_script` is false after the record is taken, and true while an `Owed` record stays. It gives the same answer before and after the hook, so the tails need no ordering.
- The shutdown-stopped after-script path (`readopt.rs:478`) calls `mark_quit_killed` only when `record.after_script` is `Some`, so it still resolves to `Owed`.
- The one deviation is `Box<LaunchRecord>` in the `Owed` variant (clippy `large_enum_variant`), which is harmless.
- Gaps: none.
