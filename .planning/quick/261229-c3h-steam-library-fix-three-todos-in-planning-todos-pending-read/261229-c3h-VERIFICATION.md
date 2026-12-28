---
phase: quick-261229-c3h
verified: 2026-12-28T21:43:29Z
status: human_needed
score: 8/8 must-haves verified
covered_files:
  - ".planning/quick/261229-c3h-steam-library-fix-three-todos-in-planning-todos-pending-read/261229-c3h-PLAN.md"
  - ".planning/quick/261229-c3h-steam-library-fix-three-todos-in-planning-todos-pending-read/261229-c3h-SUMMARY.md"
  - "src-tauri/crates/gamelib-app/src/install_follow_up.rs"
  - "src-tauri/crates/gamelib-app/src/lib.rs"
  - "src-tauri/crates/gamelib-steamcm/src/macowned.rs"
  - "src-tauri/crates/gamelib-steamcm/src/refresh/mod.rs"
  - "src-tauri/crates/gamelib-steamcm/src/refresh/owned_demos.rs"
  - "src-tauri/crates/gamelib-steamlib/src/mac_arch.rs"
  - "src-tauri/crates/gamelib-steamlib/src/reconcile.rs"
  - "src-tauri/crates/gamelib-steamlib/src/refresh.rs"
  - "src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/mac_arch/deltas.json"
  - "src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json"
  - "src-tauri/crates/gamelib-steamlib/tests/focus_diff.rs"
  - "src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs"
  - "src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs"
  - "src-tauri/crates/gamelib-steamlib/tests/refresh_removed.rs"
  - "src-tauri/crates/gamelib-steamsvc/src/refresh.rs"
  - "src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs"
  - "src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs"
  - "src-tauri/crates/gamelib-steamsvc/tests/refresh_inputs.rs"
  - "src-tauri/src/mac32_offers.rs"
  - "src-tauri/src/steam_reconcile.rs"
  - "src-tauri/src/steamsvc_dispatch.rs"
  - "src/frontend/state/__tests__/libraryStoreFollowers.test.ts"
covered_digest: "v4:sha256:06aa212b19273df285457bfab98c36802b70b7e5a441c9040802e42e78207752"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "macOS: uninstall a multi-GB Steam game in Steam, click into GameLib once while it is still removing, then do not touch the window."
    expected: "The installed badge goes by itself at one of the 5, 15, 30 or 60 s checks. Note whether a 'focus reconcile' line in gamelib.log names the appId after 'uninstalling:'."
    why_human: "Needs the real Steam client. Whether Steam writes the uninstalling flag to disk is not proven."
  - test: "macOS: install a 32-bit Mac game."
    expected: "The Windows version is offered once."
    why_human: "The gate depends on the entry reading as installed when the real probe answers; no live run."
  - test: "macOS: after the account loses a game, Refresh with Mac Steam running."
    expected: "The tile and its steam_metadata entry go; an entry with a chosen Windows version or route stays."
    why_human: "Needs a real subscribed list from Mac Steam."
  - test: "Windows: uninstall from GameLib and accept Steam's window at once; repeat accepting after three minutes, then click back into GameLib; uninstall a very large game."
    expected: "The badge goes within seconds, then within a minute; no false 'did not start' notice."
    why_human: "Needs the real Steam client."
  - test: "Linux: the same three uninstall steps as Windows."
    expected: "Same as Windows."
    why_human: "Needs the real Steam client."
  - test: "Windows and Linux: sign in with a real account, Refresh after losing a game, and look in the log for 'Steam licence packages without contents'."
    expected: "No such line, and the lost game's steam_metadata entry is gone. A count above zero means nothing is ever dropped on this path (see W1)."
    why_human: "Depends on what real PICS answers for every licence package of a real account."
---

# Quick 261229-c3h Verification Report

**Goal:** close three Steam library todos: the install badge that waits for a second focus, the 32-bit offer for a game
that is not there, and the metadata a Refresh leaves behind.
**Status:** human_needed. **Re-verification:** no.
**Diff checked:** `7127e32932..38e4a5747d`, at HEAD `7fe4aacd21`.

## Observable Truths

| # | Truth | Status | Evidence |
| - | ----- | ------ | -------- |
| 1 | A removal ending 6 s after the focus pass loses the badge without a second focus, with or without the flag | VERIFIED | `install_follow_up.rs` fixed offsets 5/15/30/60 s; `steam_reconcile.rs` `on_window_focused` calls `run_focus`; `a_removal_after_the_focus_pass_is_seen_by_a_follow_up` runs a real owner over a real manifest |
| 2 | The passes end by themselves, a newer focus takes over, quit ends the wait with no registrant held | VERIFIED | `Seen::next` returns `None` after 60 s, or 180 s while flagged; `take_over` uses a child of the shutdown token; tests for both cancellations and for no registrant during a wait |
| 3 | A pass does not overwrite what a poll, Move or Refresh wrote while it read | VERIFIED | `reconcile.rs:510-555`: entries are listed before `read_maps`, and `is_installed` and `install` are compared inside the edit closure, under the owner's edit; two overtaken-pass tests |
| 4 | No 32 frame and no add report for an absent or not installed entry | VERIFIED | `mac_arch.rs:191-206` requires `is_installed == true` on the entry `edit_existing` answers; golden replays with documented deltas |
| 5 | A queued Steam offer is dropped when the game is no longer installed | VERIFIED | `mac32_offers.rs` `offer_to_show`, called by `run_in_app` with a record read at show time; GOG and Epic unchanged |
| 6 | A proven-gone app loses its `steam_metadata`, unless installed, being installed or holding a user choice | VERIFIED | `refresh.rs` `apply_result`: `removed` intersected with `goneAppIds`; `keep` = in flight plus `removed_in_use`; `forget_removed_metadata` is a compare-and-delete |
| 7 | An app still subscribed or licensed keeps its metadata | VERIFIED | Mac set is every id the helper reported; CM set is owned rows plus package grants; tests for both sources |
| 8 | A failed, demos-failed, unanswered-package or empty Refresh drops nothing | VERIFIED | `held` is `None` in each CM case; `gone_app_ids` refuses an empty set; a Mac that uses Mac Steam ignores a CM answer |

**Score:** 8/8.

## Points looked at hardest

- **Metadata of a held game.** No path found that names a held app as gone, given complete Steam answers. The Mac helper
  refuses a logged-off client and another account. A CM licence list that is non-empty but stale is trusted; an app it
  lacks would also have to be missing from the owned rows and already in the library.
- **User choices.** The members written into `steam_metadata` were listed from the writers. `forcedWindowsViaBottle`,
  `bridge.userRoute`, `bridge.noticeAcknowledgedFor` and `bridge.limitedNoticeShown` are kept; the rest is derived again.
  A choice written during a Refresh wins through the compare-and-delete.
- **A stored 32 verdict with no offer.** The verdict stays in `steam_metadata`, and `route.rs:267` makes such an app
  bottle eligible, so a later install is not left on the 32-bit Mac build by this gate. That add report is never sent.
- **Unbounded follow-ups.** None found.

## Warnings (not gaps)

- **W1. The drop may never happen on Windows and Linux.** `owned_demos.rs:209` asks for packages with
  `pics::product_info`, without the licence access tokens. `pics.rs:277` says of `product_info_licensed` that without
  them packages come back empty on a real account. `granted_app_ids` then returns `None` if even one package has no
  `appids`, and nothing is dropped. Phase 79's parity record (`79-PARITY.md`, lines 107 and 133) measured 485 packages
  with no missing token on the tokens-first request, so this is unproven either way. It fails safe: it keeps metadata.
  The test fake always answers what it is scripted with, so no test can settle it. Human check 6.
- **W2. Entries already orphaned stay for good.** Only an app removed by this Refresh is considered. One removed while
  the proof was missing (including every one removed before this change) is never cleaned. The summary says so.

## Tests run (CARGO_TARGET_DIR=/private/tmp/b2-target-verify)

| Command | Result |
| ------- | ------ |
| `cargo test` for gamelib-app, -steamlib, -steamcm, -steamsvc | 990 passed, 0 failed, 4 ignored |
| `cargo test --bin gamelib-shell` with filters `steam_reconcile mac32_offers steamlib_dispatch steamsvc_dispatch steam_refresh_facts` | 86 passed, 0 failed |
| `jest libraryStoreFollowers.test.ts` | 20 passed |

No debt marker was looked for beyond reading the diff; none appeared in it.

## Left for the coordinator

The three source todos are still in `.planning/todos/pending/`.

## Not checked

- Nothing live: the app was not started and no Steam client or account was used.
- The full shell suite, the full jest suite, clippy, `cargo fmt`, prettier and the Windows cross-build.
- The "seen failing first" claims: no code was mutated.
- The Mac helper's own source (what its subscribed list holds, family sharing included).
- A Steam offer whose game is removed while its dialog is already open.

---

_Verifier: Claude (gsd-verifier)_
