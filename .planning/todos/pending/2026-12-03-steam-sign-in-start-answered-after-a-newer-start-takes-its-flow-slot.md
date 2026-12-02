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
