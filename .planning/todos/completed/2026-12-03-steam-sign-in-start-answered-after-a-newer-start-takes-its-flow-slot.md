---
created: 2026-12-03T00:00:00.000Z
title: "Steam sign-in: a start that succeeds after a newer start was made installs its flow over the newer attempt's slot"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (SignIn::start_qr, SignIn::start_credentials)
  - src-tauri/crates/gamelib-steamcm/src/webauth/mod.rs (Flows::replace_live)
severity: medium
platform: any
ready: code
---

## Problem

A start that succeeds after a newer start has already got its flow installs its own slot over the newer one, without a
check and without cancelling it. The newer attempt's polls and guard code then go to the older flow.

It takes a start that is in flight while another is made, for example the QR start the window makes on opening and a
credential submit, within the 15 s call timeout. Quick 261203-a4k fixed the failing half of this (a late failure no
longer writes over a newer attempt) and left the succeeding half.

## If it ever matters

`State.attempt` (quick 261203-a4k) already says whether the start is still the newest: when it is not, cancel the flow the
start brought and answer `error`. For two starts of one kind that is not enough, because the CM drops the live flow of
that kind when the later reply arrives (`Flows::replace_live`), so the newer flow is already gone there and the window's
attempt would be told `unknownFlow`. Fixing it needs the CM side too.

## Resolution (2026-12-03)

Fixed in quick 261203-nwv, in both halves the notes above name: the steamsvc fix commit is `0919c0fa4` (`signin.rs`) and
the CM fix commit is `5ee4cace4` (`webauth/mod.rs`, `webauth/credentials.rs`).

steamsvc: `SignIn::install_if_newest` compares the start's attempt number with `State.attempt` and installs the slot in
the same hold of the state lock. `start_qr` and `start_credentials` call it once their reply names a usable flow. When a
newer start (of either kind) or a sign-out has moved the number, the start installs nothing, cancels the flow its reply
named by that flow id, and answers `error`. A refused credential start never reaches the guard answer or the settle wait.

CM: a start takes the ids of the live flows of its kind (`Flows::live_ids`) before its first Web API call, and at its
insert `Flows::replace_live` removes only those. A flow inserted while the start was in flight came from a start made
later, so it survives an older reply that lands late. Two starts one after the other still replace, and an unread `done`
is still kept.

Evidence (run on Windows). Before the steamsvc fix, every row of the new `signin_superseded_poll` table failed: the late
start answered `done` with a challenge or `guard_required`, the live slot named its flow instead of the newer one, the
scripted cancel of its flow was never made, and the newer attempt's poll read the older flow. The row whose late start
enters the settle wait also wrote `error` into the newer attempt's credential state. The late start after a sign-out
installed its slot over the reset. Before the CM fix, the newer flow read `unknownFlow` after the older QR or credentials
reply landed, and its guard submit answered `Ok(UnknownFlow)`. After both fixes, `gamelib-steamsvc` is 168 passed, 0
failed (166 before, plus the 2 new tests), and `gamelib-steamcm` is 309 passed, 0 failed, 4 ignored (307 before, plus
the 2 new tests). The sign-in and sign-out goldens are unchanged, and pinned clippy (1.99.1) is 0 warnings in both crates,
as before.

Left open: a newer start whose whole HTTPS round trip finishes before the older start's CM task is first polled. The
older start then takes its snapshot after the newer flow is in, and replaces it, as before this fix. That needs a
runtime that stays starved for a full Web API round trip, so nothing was built for it. A start-sequence number compared
in the CM would not close it either: each start is spawned onto a multi-thread runtime, so two close starts can be
numbered in reverse. The lock-hold atomicity of `install_if_newest` has no test of its own.
