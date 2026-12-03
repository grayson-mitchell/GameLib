---
created: 2026-11-29T18:00:00.000Z
title: "An install event for an app with no library entry changes nothing and still answers that a Mach-O check is needed"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/sink.rs
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
found_by: '89-01 recorded it (`poll_events--installed-native-no-entry`); 89-21 filed it.'
---

## Problem

`installed` for a native app the library does not hold writes nothing but the ack still carries `macArchCheck: true`, so the poll may run a Mach-O probe for an app the owner cannot record a verdict on.

## Copied, not fixed (D-20)

`impl StateSink for Owner` computes `mac_arch_check` from `mac_arch_check_needed` after the install op, whether or not the entry exists.

## Fix

Answer `false` when the install op found no entry. Record a golden case first.

## Resolution (2026-12-04)

Closed by quick 261204-5kw (commits 6ab5c46e1 for the RED golden expectation and 5c3fd7978 for the fix).

- The fix. `sink.rs` `apply_event`'s `installed` arm keeps the `OpReply` that `install_set` returns and sets
  `mac_arch_check` only when `reply.entry.is_some()` and `mac_arch_check_needed` is true, entry check first. The
  install op's reply is its own view under its own lock, so there is no second `get`. An install event for an app the
  library does not hold now answers false, so `wants_mac_arch_probe` (`install_once.rs`) starts no probe and no
  `macArchVerdict` follows.
- `mac_arch_check_needed` is unchanged, as is `mac_arch.rs`. It is a pure metadata gate whose other callers start from
  held entries: the shell's `verify_flipped_native` iterates `owner.snapshot().games`, and the TS
  `verifyMacArchGroundTruth` (via the `steamlib_mac_arch` check op) runs only for an app with an install path in the
  library. golden/mac_arch replays it as is (5 passed, unchanged).
- The golden. `poll_events--installed-native-no-entry` is untouched, as are the other 61 recordings, `cases.json` and
  `MANIFEST.json` (62, floor 62). Its changed expectation is the named reply delta in
  `golden/poll_events/deltas.json`, recorded and committed RED before the fix: the replay expects `macArchCheck` false
  for every applied `installed` step whose recorded `entryAfter` is null, derived from the recording, and asserts that
  a case's expected reply differs from its recording exactly when it is in `REPLY_DELTAS`. A guard test pins
  `deltas.json` to `TRUNCATION_DELTAS` plus `REPLY_DELTAS`, and a direct pin
  (`an_installed_event_for_an_app_the_library_does_not_hold_asks_for_no_mac_arch_check`) checks the absent app
  answers false and writes, pushes and sends nothing, with a held-entry control that still answers true.
- RED at HEAD: `poll_events--installed-native-no-entry: step 0: reply macArchCheck` (`left: true`, `right: false`),
  and the direct pin at `no Mach-O check for an app the library does not hold`. Both green after the fix; the 19 other
  applied `installed` steps still match their recorded answer.
- No TS twin. 89-15 and 89-19 deleted the `steamPollStateEvent` handler and its `macArchCheckNeeded` gate, and
  `steamLibPortComplete.test.ts` forbids both identifiers in `src/`, so the path is Rust only and no TS file changed.
- What remains. `2026-11-29-mac-arch-32-verdict-prompts-i386-recovery-for-an-app-with-no-library-entry`
  (`ready: blocked`) is narrowed, NOT unblocked: the poll no longer starts a probe for an app it found without an
  entry, but a verdict can still reach an absent entry when a Refresh or an uninstall drops it during the probe, and
  `apply_mac_arch_verdict` still sends the known-fix `add` and the `steamMacArchVerdict` frame for it. That todo is
  unchanged.
