---
created: 2026-12-02T04:20:00.000Z
title: "The install's MemoryError retry never runs when legendary fails with a MemoryError, because the runner replaces stderr with the exit text"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:643-657 (res.stderr.includes('MemoryError:'))
  - src-tauri/crates/gamelib-legendary/src/game/install.rs (install, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/flows--install--memory-error-on-a-non-zero-exit-never-retries.json
severity: medium
platform: any
ready: code
---

## Problem

Recorded by the 91-09 flows golden (D-20 candidate 1), copied by 91-14. The install reads `res.stderr.includes('MemoryError:')` to run once more with `--max-shared-memory 5000`. When legendary really dies of a MemoryError it exits non-zero, and the runner then answers `stderr: 'Process exited with code 1'`, so the check is false and the install fails with that text after one run (`flows--install--memory-error-on-a-non-zero-exit-never-retries`). The retry only runs for a run that printed the traceback and still exited 0 (`flows--install--memory-error-retries-with-max-shared-memory`, a synthetic exit-0 copy). The feature is dead code for the failure it was written for.

## Solution

Not part of the port. Decide whether the retry should read the captured output of the failed run instead of the result's `stderr`; if so, change it in one deliberate step that updates the two goldens and records the new rule as a delta.

## Resolution 2026-12-10

Fixed in cc6fe43ef5 (91.2-19, D-48 B): the install watches the stderr the child prints and retries once with `--max-shared-memory 5000` whatever the exit (an abort is never retried; a second MemoryError is the final answer); delta key legendary-install-memory-error-retry-reads-the-run-output (the replay scripts the non-zero case twice; the goldens are not edited). A live MemoryError install is not exercised by the gate.
