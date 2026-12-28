---
phase: quick-261229-c3g
verified: 2026-12-28T21:28:04Z
status: human_needed
score: 7/7 must-haves verified
behavior_unverified: 0
overrides_applied: 0
covered_files:
  - .planning/quick/261229-c3g-quit-and-sleep-fix-four-todos-in-planning-todos-pending-read/261229-c3g-PLAN.md
  - .planning/quick/261229-c3g-quit-and-sleep-fix-four-todos-in-planning-todos-pending-read/261229-c3g-SUMMARY.md
  - meta/i18nCatalogPresenceBaseline.json
  - public/locales/en/gamelib.json
  - src-tauri/crates/gamelib-app/src/links.rs
  - src-tauri/crates/gamelib-app/src/quit.rs
  - src-tauri/crates/gamelib-app/tests/fixtures/golden/quit/deltas.json
  - src-tauri/crates/gamelib-app/tests/golden_links.rs
  - src-tauri/crates/gamelib-app/tests/golden_quit.rs
  - src-tauri/src/app_shell_native.rs
  - src-tauri/src/launch_dispatch.rs
  - src-tauri/src/launch_native.rs
  - src-tauri/src/links_native.rs
  - src-tauri/src/quit_native.rs
  - src-tauri/src/uninstall_native.rs
  - src-tauri/src/wake_lock.rs
covered_digest: "v4:sha256:f311fabe14fc6d522f257c381b35cdf80383a20270042f8a0aeab58bdc01fb2a"
human_verification:
  - test: "Move a large game, press Cmd+Q, answer Yes (repeat on Windows and Linux)"
    expected: "No 'move failed' notification or error box before GameLib exits; exit finishes below 5000 ms; the same move run again completes"
    why_human: "Code suggests a flash is likely: the Yes runs kill_tracked, which cancels the move's rsync while the app is still live"
  - test: "macOS live checks 1 to 6 in the SUMMARY (move, uninstall, Steam delegated uninstall, link launch quit, bridge plus download, pmset)"
    expected: "As written in the SUMMARY"
    why_human: "Native boxes, OS assertions and real processes"
  - test: "Windows live checks in the SUMMARY (powercfg /requests, tray and close-button quit)"
    expected: "As written in the SUMMARY"
    why_human: "Needs a Windows machine"
  - test: "Linux live checks in the SUMMARY (systemd-inhibit --list) and a green Linux CI build"
    expected: "One inhibitor per kind; CI compiles and lints the Linux arm"
    why_human: "Needs Linux; no command here builds the Linux target"
---

# Quick 261229-c3g Verification: quit and sleep fixes

**Status:** human_needed. No gap found in code; only live checks remain.

## Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A quit during a move or uninstall asks, in one box, saying which | VERIFIED | quit_native.rs long_work and QuitShell::long_work; quit.rs message; tests pass; one QuitFlight |
| 2 | No leaves it running; Yes takes the usual steps and exit | VERIFIED | quit_native tests a_quit_asks_about_a_move_and_an_uninstall |
| 3 | The box covers every store's uninstall | VERIFIED | uninstall_native.rs:582 registrant held for all stores; Steam route test |
| 4 | An update asks with the same words, and still about other work | VERIFIED | an_update_asks_about_a_move_an_uninstall_and_other_work |
| 5 | Bridged game beside a download: both named in one box | VERIFIED | quit.rs test and deltas.json bridge-beside-a-download-says-both |
| 6 | No failed-launch box for a link launch the exit ended; real failures still show it | VERIFIED | links.rs exiting() gate; tests both ways. A killed or stopped game answers abort, so launched stays true and no earlier error answer precedes the token cancel |
| 7 | One display assertion while any game runs, until the last asker ends | VERIFIED | wake_lock.rs hold_with/release_with; registry and app_shell_native tests; see limitation 1 |

All PLAN artifacts and key links are present and wired. Plan-check addition 1 (live check added) and addition 2
(reload finding recorded in the SUMMARY) are met.

## Specific hunts

- Leak or double release: renderer lock is guarded by its slot, unlock takes the ids, an unknown id is an error. No
  ordinary funnel path leaks.
- Linux arm: type-checked in a scratch crate (cfg forced on, gamelib_core::child_env and shell_eprintln stubbed, deny
  warnings, dead_code allowed). It compiled. This is not a Linux target build or clippy run.
- Two boxes: none; quit and update share one flight.
- macOS logout: terminate_veto.rs returns NSTerminateNow on power-off, so the quit decision does not run.
- Box text: every combination ends with exactly one question; the bridge sentence is last.
- Hidden genuine failure: only when the shutdown token is already cancelled.

## Tests run here

- cargo test --locked -p gamelib-app: all result lines ok, no failure.
- cargo test --locked -p gamelib-shell --bin gamelib-shell (quit_native links_native wake_lock uninstall_native
  app_shell_native launch_native): 174 passed, 0 failed.
- lint-translations:gamelib 0 hard failures; prettier clean on the baseline; locale text matches the Rust defaults.
- Not rerun: the full shell suite, clippy, Meta jest.

## Notes (not gaps)

1. After a page reload with two funnel games, ending the first can let the display sleep while the second runs; a
   Steam game has no hold until its next status change. The plan said not to widen for this.
2. funnel/run.rs:861 returns early on a clear_presence error, before release_display_sleep at :864. The funnel now
   always holds an id, so this path would leak; GOG's clear_presence fails only on shutdown or panic.
3. funnel/run.rs:502-510 checks then sets the shared slot, so two truly simultaneous launches could orphan an id.
   This race existed before.
4. A failed bridge read with no download states that a bridged game runs, now also beside a move (same rule as the
   bridge alone before).

_Verifier: Claude (gsd-verifier)_
