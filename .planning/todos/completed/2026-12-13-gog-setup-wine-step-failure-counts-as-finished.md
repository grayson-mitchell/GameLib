---
created: 2026-12-13T12:00:00.000Z
title: "A failing Wine setup step counts as a finished GOG setup"
area: gog
files:
  - src-tauri/crates/gamelib-gog/src/setup.rs:376-378 (run_wine_command's WineCommandResult is discarded)
  - src-tauri/crates/gamelib-gog/tests/golden_setup.rs (the setup goldens the fix needs a delta over)
  - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json
severity: medium
platform: any
ready: code
---

## Problem

IN-03 of `92-REVIEW.md`. In `setup.rs:376-378`, `run_wine_command(&self.ctx.launch.wine, args, &self.wine_host).await;`
discards the `WineCommandResult` (`code`, `ran`). On macOS and Linux a refused or failing redistributable or
script-interpreter run therefore returns `Ok(())`, the setup logs `Setup: Finished`, and `failed_elevated_steps` stays 0, so
the install is left marked installed even though a setup step did not run. The comment in the code records this as the TS
behaviour. The project's decision on parity quirks is to fix them as you go.

## Solution

The review's fix: treat `ran == false` or a non-zero `code` as `StepFailed`, or at least log a fixed warning line with the exit
code (no path, no command text), and record a delta in `golden/install/deltas.json` over the setup goldens (a key such as
`gog-setup-wine-step-failure-is-a-failed-step`). The first real Mac `gog_setup` run is the live check for it.

From 92-REVIEW.md, deferred by 92-35.
