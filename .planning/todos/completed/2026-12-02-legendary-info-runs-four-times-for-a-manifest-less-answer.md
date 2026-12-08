---
created: 2026-12-02T03:30:00.000Z
title: "getInstallInfo runs `legendary info` four times for a manifest-less answer, not three, and wraps the error once per run"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts (getInstallInfo, retries)
  - src-tauri/crates/gamelib-legendary/src/library.rs (get_install_info, copied as recorded)
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-19, corrected by 91.1-20: `library::get_install_info` keeps the count (the initial run and three retries, four `legendary info` runs for an answer with no manifest, as recorded) and words the error once: `Failed to parse install info for <app> with: Error: Install info for <app> does not include manifest data after 3 retries.`, no longer wrapped at every level. The retries are a loop, not a recursion. 91.1-19 first made it one run (following its plan and threat T-91.1-60 over this Solution); the orchestrator reversed that, and the retry-then-a-manifest-succeeds case replays as recorded again. Named delta: `info-runs-four-times-for-a-manifest-less-answer` in golden/library_runner/deltas.json, now the error wording of the retries-then-throws case only."
resolves_phase: "91.1"
---

## Problem

Found by 91-08 (recorded) and copied by 91-13. `getInstallInfo` starts with `retries` undefined, takes `nextRetry = 3`,
and recurses with `retries: nextRetry`, so it counts down 3, 2, 1 and stops at 0: the initial run plus three retries,
four `legendary info` runs for an answer that never has a manifest (`golden/library_runner` pins `infoRunnerCalls: 4`).
The message says "after 3 retries", which is true, but a reader of "retries 3" expects three runs in all. Every level
also catches the error of the level below and wraps it in `Failed to parse install info for <app> with: Error: ...`,
so the thrown text names the same app four times.

## Solution

Not part of the port. Keep the count (the recorded behaviour) unless a unit says otherwise; rethrow the inner error
untouched instead of wrapping it at every level, so the message names the app once.
