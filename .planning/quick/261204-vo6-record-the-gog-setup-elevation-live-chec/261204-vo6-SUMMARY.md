---
phase: quick-261204-vo6
plan: 01
subsystem: planning/todos
tags: [gog, windows, uac, live-check, stall-watchdog, todos]
status: complete
requires: []
provides:
  - closed GOG setup elevation live check with 2026-12-04 results
  - three triaged follow-up todos (stall watchdog, setup notice timing, uninstall notice)
affects:
  - .planning/todos/
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - .planning/todos/completed/2026-11-29-gog-declined-setup-retry-live-check.md
    - .planning/todos/pending/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md
    - .planning/todos/pending/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md
    - .planning/todos/pending/2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md
  modified: []
  deleted:
    - .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md
decisions:
  - "Stall-watchdog defect triaged medium / windows / code; both notice todos minor / windows / code"
  - "Fix directions are recorded as options only; none decided"
metrics:
  duration: ~15 min
  completed: 2026-12-04
estimate:
  tokens: 40000
  tasks: 3
actuals:
  tokens: 9500
  tasks: 3
  commits: 3
plan_head_before: fbef6d02588af1c5f3338916a82c171ce8e6f1d9
plan_head_after: db173d1555af83aa8e404bf199e398f745f4e667
---

# Quick 261204-vo6 Plan 01: Record the GOG setup elevation live check Summary

This task records the 2026-12-04 Windows live check of GOG setup elevation and closes its todo. Items 1-4 passed, 5 was
skipped, and 6 (the notice was not seen before the prompt) and 7 (the uninstall prompt names Windows PowerShell)
became todos. The check also found a defect outside its items: the 8-minute install stall watchdog fails a GOG install
while the `Setup didn't finish` dialog waits for the user. That defect is filed as a `ready: code` todo with the log
evidence, code pointers and a finding from reading the code: Nile's retry dialog runs inside the same watchdog, and
the update path does not.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 | Close the live-check todo, record all seven results, list the follow-ups | 7d8accbed | pending/ -> completed/ `2026-11-29-gog-declined-setup-retry-live-check.md` |
| 2 | File the stall-watchdog defect todo | 9f6e3fe73 | `2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md` |
| 3 | File the setup-notice timing and uninstall-notice todos | db173d155 | `2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md`, `2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice.md` |

## Verification

- `pnpm planning-gates`: 12/12 passed after each task.
- `git diff --name-only fbef6d025 HEAD | grep -v '^\.planning/todos/'` prints nothing.
- The three commits each carry the Co-Authored-By trailer.
- All new todos carry `severity:` / `platform:` / `ready:` bare and consecutive; `grep -l 'ready: code'` lists all three.
- Formatter: every path written is under `.planning/`. `npx prettier --file-info` reported `"ignored": true` for each,
  so `--check` was omitted, as the plan says.
- Before committing, the code pointers were checked against the current tree: utils.ts L262 is the only non-test
  `withStallTimeout` call site, `.update(` is at L517, `INSTALL_NO_PROGRESS_TIMEOUT_MS` is at installStallWatchdog.ts:44,
  the watchdog re-arms on `percent`/`bytes` advance, `askNileSetupRetry` is passed at nile/setup.ts L248-252, GOG
  `setup()` is called at games.ts L583, `announceSetupElevation` is called at setup.ts L285 before L287, and
  `runElevatedSteps` is at games.ts L1324 and L1471.

## Deviations from Plan

- **Co-Authored-By trailer:** the plan's commit commands named `Claude Opus 5.5`. The orchestrator's constraints
  require `Claude Sonnet 5.5`, so every commit uses that.
- **Rename record:** `git mv` was used, but the body grew from 42 to 92 lines, so git's rename detection shows a delete
  in pending/ plus an add in completed/ under the same file name. The plan's verification accepts either form.

Otherwise the plan was executed as written.

## Known Stubs

None. The changes are documentation only.

## Self-Check: PASSED

- FOUND: .planning/todos/completed/2026-11-29-gog-declined-setup-retry-live-check.md
- FOUND: the three 2026-12-04 pending todos
- MISSING (expected): .planning/todos/pending/2026-11-29-gog-declined-setup-retry-live-check.md
- FOUND commits: 7d8accbed, 9f6e3fe73, db173d155
