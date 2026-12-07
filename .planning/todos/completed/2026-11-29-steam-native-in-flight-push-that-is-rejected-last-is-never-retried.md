---
created: 2026-11-29T18:00:00.000Z
title: "A native in-flight push that is rejected last leaves Rust holding the app in flight"
area: steam-library
severity: medium
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/gameSessionState.ts
  - src-tauri/crates/gamelib-steamlib/src/session.rs
found_by: '89-06 recorded it (`session--native-push-rejected-last-leaves-rust-in-flight`); 89-21 filed it.'
---

## Problem

`TokenedInFlightMap` sends `steamlib_session_native` fire and forget and logs a rejected call once. When the `End` that clears an app is the one rejected, Rust keeps the app in flight (and the install poll's native-in-flight arm) until the next push for that app, while the TS table says it is not.

## Copied, not fixed (D-20)

The three max registers make delivery order irrelevant (D-26), but a message that never arrives is still lost, as the golden records.

## Fix

Retry an `End` once on rejection, or have the owner time a flag out when the run's token has no poll behind it. Record a golden case first.

## Resolution (2026-12-03)

Closed by quick 261203-chz (commits 5293f8d97 RED, 26908ea31 fix, 0d75a6353 goldens).

Direction chosen: the sender resends an End once. `TokenedInFlightMap` now sends a rejected End a second time with the
same push object, so the second End carries the token of the run it closes and never the token of a newer run of that
app. The one rejection that can lose only the End is the transport's 60 s timeout (a frame the shell could not parse, a
worker panic, or a lost answer), and the pipe and the owner are still alive then. The other refusals (`no-owner`,
`bad-args`) also refuse the Begin, so Rust holds no flag. The resend has no timer and is bounded at two sends.

The owner does not time a flag out. A native download has no install poll behind it (the poll starts after the depot
download has finished) and a run token is linked to no poll run (D-29), so nothing tells a lost End from a long
download. Clearing a live flag would let the grace window stop a poll while the download still runs.

Correction to the Problem section: the flag stays until the End of a LATER run of that app, not "until the next push".
A later Begin raises `begun` and leaves the app in flight.

`session.rs` changed in documentation only: the max registers already make a late or repeated End harmless, and
`a_lost_end_that_is_sent_again_never_ends_a_newer_run` in `golden_session` now pins it in every delivery order. The
golden case `session--native-push-rejected-last-leaves-rust-in-flight` is untouched (its oracle was deleted in 89-18 and
it cannot be re-recorded). Its changed expectation is one named entry in `golden/session/deltas.json`.

What remains: an End that is lost twice is logged (once per boot) and still leaves the flag until a later run of that
app ends, or until GameLib restarts. A lost Begin or Aborted is still not resent.
