---
phase: quick-261231-dm2
plan: 01
subsystem: game-page
tags: [install-info, legendary, gogdl, nile, certificate, i18n]
requires: []
provides:
  - 'getInstallInfo reply { failure: "certificate" } for a refused store certificate'
  - 'readInstallInfo and isInstallInfoFailure in frontend/helpers'
  - 'installInfoFailureText, the one place that picks the failure sentence'
affects: []
key-files:
  created:
    - src/frontend/screens/Game/GamePage/components/InstallTab/installInfoFailureText.ts
  modified:
    - src-tauri/crates/gamelib-core/src/helper_output.rs
    - src-tauri/crates/gamelib-nile/src/library/install_info.rs
    - src-tauri/crates/gamelib-gog/src/library/install_info.rs
    - src-tauri/crates/gamelib-legendary/src/library.rs
    - src-tauri/crates/gamelib-app/src/game.rs
    - src/frontend/screens/Game/GamePage/index.tsx
    - src/frontend/screens/Game/ModifyInstallModal/index.tsx
    - src/frontend/screens/Game/ModifyInstallModal/GOG/GameVersionModal.tsx
    - public/locales/en/gamelib.json
decisions:
  - 'Only a boolean leaves the helper output watch; errors, log lines and replies are fixed words'
metrics:
  duration: 'about 30 minutes (21:16Z to 21:46Z; start time was not recorded before the first install)'
  completed: 2026-12-31
status: complete
actuals:
  tokens: 28589
  tasks: 3
  commits: 3
commits: 3
plan_head_before: ef16e37fcc9b62dc66e12d15cbbf7822a85e1765
plan_head_after: ca7830749f9ad213dbe3b88649db1854ec6faf46
---

# Quick 261231-dm2: Name a certificate cause when the install details fail to load

A store helper that gives up because a server's certificate was refused now makes the game page, the Modify dialog
and the GOG version dialog say so, with the computer's date and time as the thing to check. It covers Epic, GOG and
Amazon. Every other failure shows the old sentence.

## Commits

| Task | Commit     | What                                                  |
| ---- | ---------- | ----------------------------------------------------- |
| 1    | b315372870 | Amazon end to end, types, renderer helper, game page  |
| 2    | 6ae1e349b5 | GOG and Epic give the same answer                     |
| 3    | ca7830749f | Modify dialog and GOG version dialog                  |

33 files changed. The only locale file touched is the English one; no golden fixture changed; nothing was deleted;
every file is in the plan's `files_modified`. `gen:ipc-contract` did not need to run.

## Known gaps

- **GOG:** gogdl swallows errors while fetching manifests from its CDN and prints no certificate text there. A
  refusal at `content-system.gog.com`, which it asks first, is covered.
- **Epic:** when the Epic status page cannot be reached either, GameLib runs legendary with `--offline`, which prints
  no certificate text. The failure stays generic.
- **Amazon and GOG:** a read that joined an identical one already in flight hears nothing and gets the generic text.
  Retry names the cause.
- Each of the three falls back to today's text.
- **One edge that is not a fallback** (read from the code, not reproduced): if legendary's "Unable to download
  manifest" warning names a certificate, the next address works or fails for another reason, and the run still ends
  with no readable answer, it is named as a certificate failure. A certificate was refused in that run, but it may
  not be what ended it. That manifest line itself comes from legendary's source and was not seen live.

## Possible follow-up (out of scope)

gog's branch for titles with no content-system API tests `ran.stderr`. A run that exits non-zero answers
`stderr: "Process exited with code N"`, so that test looks unreachable for such a run. Read from the code, not
reproduced. It was left as it is.

## Checks and results

Tests were written first and seen to fail in each task (core: missing items; nile, gog, legendary: wrong answer;
renderer: 5 failures in Task 1, 4 in Task 3).

| Check                                                                 | Result                                    |
| --------------------------------------------------------------------- | ----------------------------------------- |
| `cargo test -p gamelib-core helper_output`                            | 13 passed                                 |
| `cargo test -p gamelib-nile --test runner_stub --test golden_library` | pass (5 and 10 tests)                     |
| `cargo test -p gamelib-app install_info`                              | 6 passed                                  |
| `cargo test -p gamelib-shell --bin gamelib-shell game_native`         | 48 passed (re-run on final HEAD)          |
| gog `runner_stub`, `golden_library`, `golden_library_reads`           | pass                                      |
| legendary `runner_stub`, `golden_library`, `golden_library_runner`, `golden_launch` | pass                        |
| `cargo clippy` (core, nile, gog, legendary, app, all targets)         | one pre-existing warning, `third_party.rs` |
| `cargo fmt -- --check` (six crates)                                   | clean                                     |
| jest, Task 1 files                                                    | pass after commit (see note below)        |
| jest, Task 3 five files                                               | 94 passed                                 |
| `hardcodedStringGate` "scans the whole committed scope"               | pass                                      |
| `lintTranslations`, `i18n-churn-guard`, `check:ipc-contract`          | pass                                      |
| `codecheck`, `find-deadcode`                                          | pass                                      |
| `prettier --check` on the written paths                               | pass; `en/gamelib.json` is ignored, so not checked |
| ESLint on changed TS files                                            | 0 errors; 24 warnings, same as base per file and rule |
| Old failure sentence as a `t` default outside tests                   | one file                                  |
| `graphify update .` (in the worktree only)                            | done                                      |

Note: the A-17 check in `genI18nGateScope.test.ts` derives from git history, so it failed while the new file was
uncommitted and passed after the Task 1 commit.

## Deviations

1. **[Rule 3] Log line shape on the game page.** A separate `ending` string was flagged by the hardcoded-string gate,
   because the gate cannot follow it into `logError`. The log line is now one of two whole template literals. The
   text written is what the plan asked for.
2. **Extra tests:** one in `versionChoice.test.tsx` for the `SizeRow` pass-through of the page's cause, and log-line
   assertions in the legendary stub test (T-dm2-01).
3. **One commit per task,** as instructed, so there are no separate RED commits.

## Environment set-up in the worktree (all gitignored output)

`pnpm install --frozen-lockfile`, then, because the shell crate's build script checks its resource paths,
`pnpm download-helper-binaries` and `pnpm exec vite build`, as CI does.

## Not run

- The whole jest suite and the whole cargo workspace.
- `pnpm lint` over the whole repo and the clippy ratchet script.
- The app itself. The optional human check (set the clock years ahead, open an Amazon or GOG page) is still open.
- The real helpers against a refused certificate. The tests use stub binaries that replay the lines the plan
  recorded.
- Linux and macOS.
- `graphify update .` in the main checkout: run it there after the merge.

## Known stubs

None.

## Threat flags

None beyond the plan's threat model.

## Self-Check: PASSED

- FOUND: `installInfoFailureText.ts`
- FOUND: b315372870, 6ae1e349b5, ca7830749f (all on HEAD)

## After the merge (orchestrator, 2026-12-31)

`main` had moved by about 40 commits, so it was merged into the branch first (269dd793b1) and the result retested. The one conflict,
`meta/i18nCatalogPresenceBaseline.json`, was regenerated: 31536 to 31584 pairs, 48 more, one per locale.

On that merged tree, all green: every test of the core, nile, gog, legendary and app crates, shell `game_native` (48), the seven jest files,
the hardcoded-string scan, `codecheck`, `check:ipc-contract`, `i18n-churn-guard`, `find-deadcode`, prettier and `cargo fmt`. Landed as ab236506ce.

The live check is row I11 of `.planning/LIVE-CHECKS.md`.
