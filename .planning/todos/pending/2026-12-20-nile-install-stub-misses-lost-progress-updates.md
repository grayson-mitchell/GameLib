---
created: 2026-12-20
title: nile install_stub no longer detects lost or wrong progress updates
area: testing
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-nile/tests/install_stub.rs:293
---

## Problem

Source: 92.2 code review WR-32. Since 92.2-37 the real-child test checks that the runner
delivered all output, but not that the progress updates match it. A sink chain that dropped or
garbled updates would pass. `golden_install.rs` still covers the sink under scripted delivery.

## Solution

Replay the pieces `DrainProbe` recorded through a new `ProgressParser` and require the result to
equal the updates sent. This holds however the pipe cuts the output.
