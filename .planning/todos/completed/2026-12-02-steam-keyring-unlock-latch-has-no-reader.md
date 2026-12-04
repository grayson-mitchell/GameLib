---
created: 2026-12-02T05:10:00.000Z
title: "Steam auth trigger: the keyring unlock latch (is_unlocked / isSteamAuthUnlocked) has no production reader"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/trigger.rs (AuthTriggerState::is_unlocked, the latch in note and reset)
  - src/backend/storeManagers/steam/authTrigger.ts (isSteamAuthUnlocked: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

`AuthTriggerState::is_unlocked` (TS `isSteamAuthUnlocked`) and the sticky latch behind it have no production
reader. Phase 54 stopped the latch deciding whether an automatic refresh may log on (only the one-shot grant does),
and nothing else asks it. The boot probe still notes `boot-probe` and unlocks it, and `reset` still relocks it, but
the answer reaches no decision. It is ported to Rust for parity per D-18 (RESEARCH Headline 9), pinned by
`golden/trigger` (`trigger--boot-probe-unlocks-and-stays-unlocked`, `trigger--reset-relocks-latch` and the
`note-*-unlocks` cases).

A second oddity rides with it: `current_label()` follows the most recent note, so after an unlock it can read
`startup` or a later trigger, while the type doc says it returns the trigger that unlocked the gate. Only a log
label is affected (`trigger--grant-survives-a-later-startup-note`).

## Why it is parked

Nothing reads it, so nothing is wrong at runtime, and the goldens pin the latch and the label as recorded.
Removing the latch changes the `unlocked` member of every recorded trigger and probe result (102 in golden/trigger).

## If it ever matters

Either delete the latch (and the `unlocked` field in the trigger and probe goldens, re-recorded from the TS first),
or give it a reader again. If the label is meant to say what unlocked the gate, store that trigger separately from
the most recent one.

## Resolution (quick 261205-2aj, 2026-12-05)

**Decision.** Delete the latch (option A). `AuthTriggerState` now holds two pieces of state, the label and the
one-shot grant; the latch field, `is_unlocked` and the private `is_deliberate` helper are gone, and no `is_unlocked`
is left anywhere in `src-tauri`. Grant, allowlist, runner-gate and `boot-probe`-refusal behaviour is unchanged:
`consume_grant`, both origin maps and `note_refresh_trigger`'s runner match were not edited, and every trigger
golden's `consume` result replays unchanged.

**`note()` returns nothing.** No production caller read the bool (the boot probe, the services and
`note_refresh_trigger` all dropped it), and without the latch it would mean nothing. The `noteSteamAuthTrigger`
steps now record `returned: null`, as `reset` and `noteRefreshTrigger` already did.

**The label.** `current_label` keeps "most recent trigger noted", `startup` included. Its doc and the trigger.rs
module doc now say so, and say it does not name the first deliberate trigger. The label oddity is resolved by
documenting it, not by new state.

**Goldens.** The TS original (`steam/authTrigger.ts`) was deleted in 90-18, so re-recording was impossible. The
goldens were edited in place by a round-trip-guarded script (it refused to write unless every file matched the
oracle serialiser and the totals held): 127 `unlocked` members from 55 files (40 trigger, 9 probe, 6 signout), and
20 `noteSteamAuthTrigger` returned flags nulled (10 were true, 10 false). A semantic diff against 21c6e82d7 showed
nothing else moved. The three MANIFEST.json files and `signout/deltas.json` are byte-identical.

**Renames.** The 12 trigger cases named for the latch were renamed (file, `case` member, the oracle's CASE_IDS and
the lib.rs gate table); the family stays at count 40, floor 40:

- `trigger--boot-probe-unlocks-and-stays-unlocked` -> `trigger--startup-note-after-boot-probe-takes-the-label`
- `trigger--latch-unlock-does-not-grant-logon` -> `trigger--boot-probe-note-does-not-grant-logon`
- `trigger--note-boot-probe-unlocks` -> `trigger--note-boot-probe-sets-label`
- `trigger--note-game-page-unlocks` -> `trigger--note-game-page-sets-label`
- `trigger--note-login-unlocks` -> `trigger--note-login-sets-label`
- `trigger--note-user-install-unlocks` -> `trigger--note-user-install-sets-label`
- `trigger--note-user-play-unlocks` -> `trigger--note-user-play-sets-label`
- `trigger--note-user-refresh-unlocks` -> `trigger--note-user-refresh-sets-label`
- `trigger--reset-clears-grant-label-and-latch` -> `trigger--reset-clears-grant-and-label`
- `trigger--reset-relocks-latch` -> `trigger--reset-drops-a-noted-label`
- `trigger--second-deliberate-note-returns-false` -> `trigger--a-later-deliberate-note-takes-the-label`
- `trigger--startup-note-never-unlocks` -> `trigger--startup-note-labels-startup`

**TS side.** The seven TS comments that said a note unlocks a keyring gate (games, gameInstall, gameLaunch,
library/index, steamsvcShims, authTriggerShim, steamFlowRegistration) were corrected; no code line changed.

**Verified.** On the Windows host: `cargo test -p gamelib-steamsvc` 173 passed, 0 failed (173 before);
`steamsvc_dispatch::` 49 passed; clippy `-D warnings` and `cargo fmt --check` / `rustfmt --check` clean; the trigger
oracle jest suite 3 passed. Commits `b248fcb30` (latch deletion), `6851f187f` (renames), `75cdb9076` (TS comments).
