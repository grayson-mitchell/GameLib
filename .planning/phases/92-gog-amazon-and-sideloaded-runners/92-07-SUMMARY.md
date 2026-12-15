---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 07
subsystem: testing
tags: [capture-tool, lifecycle, gogdl, comet, fixtures, transcripts, leak-gate, replay, twins]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-05 (captureGogTranscripts.ts session, finishCase, twinFor, the leak gate, captures.rs replay); 92-03 (gamelib-gog-stub with recorded exit.signal)"
provides:
  - "pnpm capture:gog -- --lifecycle --title <id> [--backup-title] [--saves-title <id>|none] [--launch] [--steps]: the D-05/D-03 state-changing arm, one fresh fake-HOME profile per invocation"
  - "assertInsideProfile, pickOlderBuild, pickSaveLocation, parseLifecycleArgs (exported, unit-tested)"
  - "transcripts/: info-capture-title, install-capture-title (older build), update-capture-title, repair-capture-title, launch-capture-title, comet-session, install-interrupted, install-resumed, save-sync-download, save-sync-upload, each with --win32 and --linux twins, plus CAPTURE_TITLE.json"
  - "recorded/real/builds-capture-title/ and layouts/uninstall-capture-title.json"
  - "captures.rs floors: transcripts 60, twins 40, recorded 2, layouts 1; FILES_FLOOR 401"
affects: [92-11, 92-12, 92-13, 92-21, 92-23, 92-25, 92.1, 92.2]

actuals:
  tokens: 57600   # chars/4 over the added lines of the two task commits (230228 chars), fixtures included
  tasks: 3
  # MEASURED: `git rev-list --count plan_head_before..HEAD` reads 3 because another session's commit 1118e64e9e
  # (fix(library): ...) landed on main between; the commits that are this plan's are 329bb9feca and db1f6b10fa.
  commits: 2
plan_head_before: ca7b7ea15e4d25c17301fdcc0c703d1c30df90a4
plan_head_after: db1f6b10fa6814dd0fad9dad0b0e2b90da9b2d65

tech-stack:
  added: []
  patterns:
    - "One fresh createFakeHomeProfile() per lifecycle invocation; assertInsideProfile (real-path, boundary-safe) on every absolute argv path and before the one rmSync/chmodSync; a source scan pins a single rmSync behind it"
    - "Children spawn detached; kill and timeout signal the group (SIGTERM, SIGKILL 10 s later); pgrep -f <profile root> must be empty after each step and before dispose()"
    - "A launch is ended by terminating the game (gentleStop), not gogdl: gogdl buffers its stdout, so `Launch command:` only appears once the game ends"

key-files:
  created:
    - meta/__tests__/captureGogLifecycle.test.ts
    - src-tauri/crates/gamelib-gog/tests/fixtures/transcripts/CAPTURE_TITLE.json
    - src-tauri/crates/gamelib-gog/tests/fixtures/layouts/uninstall-capture-title.json
    - src-tauri/crates/gamelib-gog/tests/fixtures/recorded/real/builds-capture-title/
  modified:
    - meta/captureGogTranscripts.ts
    - src/backend/__tests__/gogFixtureRedaction.test.ts
    - src-tauri/crates/gamelib-gog/tests/captures.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/transcripts/ (30 new case directories, MANIFEST.json)

key-decisions:
  - "The launch ends by SIGTERM to the game process after 15 s, not to the gogdl group: gogdl buffers stdout, so killing it first lost the `Launch command:` line (first live run). Terminating the game makes gogdl print it and exit 241, the way it ends when a user quits"
  - "Before the launch the capture makes the title's Contents/MacOS binary executable (inside the profile), because a gogdl update had stripped the bit; the count is recorded in the meta (`macosBinariesWithoutExecBit`, `macosBinariesMadeExecutable`)"
  - "Layouts collapse to depth-2 folders when a root has more than 500 files (none did here: before 33 entries, after 0)"
  - "The twin test in captures.rs now accepts a base case that is synthetic when it is owed live and names a `basis`"

patterns-established:
  - "A synthetic base case (not only a twin) carries source synthetic, owedLive true and a basis naming the TypeScript lines and the reason"

requirements-completed: [STO-02]

duration: ~3h
completed: 2026-12-12
---

# Phase 92 Plan 07: D-05/D-03 gogdl lifecycle capture arm Summary

**`pnpm capture:gog -- --lifecycle` records a real gogdl install (older build), update, repair, interrupted install and resume, a real comet session and game launch, and the uninstall file layout, all in one throwaway profile; the save-sync pair is synthetic and owed live.**

## Operator inputs

- Capture title: `1313144493`, native on the Mac (`osx` build; `info --os osx` had a non-empty `folder_name`). The operator named it; resolved from the read-only library cache.
- Backup title: `1829678475`. The operator named none, so I picked it (a small owned native title, Endless Sky) as the `--backup-title` fallback. It was not needed: the capture title passed the pre-check.
- Saves title: `none`. The operator named a title for cloud saves; it is not in the owned library (the library cache, refreshed the same morning, lists nine GOG titles and none of that name), so per the plan the save-sync cases are synthetic. No GOG cloud was written to.
- Launch: yes. Real (the title is native).
- Flags used: `--lifecycle --title 1313144493 --backup-title 1829678475 --saves-title none --launch`.

## Cases

| id | source | exit | updateKind |
| -- | ------ | ---- | ---------- |
| `info-capture-title` | real | 0 | |
| `install-capture-title` (older build) | real | 0 | |
| `update-capture-title` | real | 0 | `older-to-current` |
| `repair-capture-title` | real | 0 | |
| `launch-capture-title` | real | 241 (game terminated) | |
| `comet-session` | real | SIGTERM | |
| `install-interrupted` | real | 241 (stopped at 21% by SIGTERM) | |
| `install-resumed` | real | 0 (prints `Attempting to continue the download`) | |
| `save-sync-download` | synthetic, owed live | 0 | |
| `save-sync-upload` | synthetic, owed live | 0 | |

Every case has `--win32` and `--linux` twins (synthetic, owed live on that OS). Also: `recorded/real/builds-capture-title` (one GET, four builds, an older one found) and `layouts/uninstall-capture-title.json` (real, no `unins000.exe`; 33 entries before, none after).

Findings recorded in the metas (real gogdl behaviour a port must reproduce):

- `gogdl update` left the title's macOS binary without its execute bit (`macosBinariesWithoutExecBit` is 0 after the install, 1 after the update and after the repair). A launch before the fix died with a `PermissionError` traceback and exit 1; the final launch was recorded with the bit set.
- gogdl handles SIGTERM mid-download and exits 241, not by signal.
- comet 0.2.0 logs `Listening on port 9977` and downloads the desktop-galaxy-peer components into its HOME.

## Real store untouched

`real store mtimes unchanged: yes` from the tool on the tracer run, the full lifecycle run and `--check-real-token`, and a before/after `stat` of every `gog_store` file by hand matches too. Every write, install, download, game run and comet run lived in `gamelib-gog-capture-*` profiles. After the final run no such profile is left in `$TMPDIR` and `pgrep -f gamelib-gog-capture` is empty.

Caveat: the operator's GameLib.app was running throughout (the plan wants it stopped, and `pgrep -f gamelib` is never empty here). I did not stop it. Neither the app nor the tool changed the real store during these runs; the app's own earlier refresh of `auth.json` predates my first snapshot.

## Token check

`pnpm capture:gog -- --check-real-token` printed `real token: survived`. GameLib should not ask for a GOG sign-in. A grep of the fixtures for the account name, the OS user name and both ids finds nothing, `clientSecret` appears in no fixture, and `comet-session` argv holds exactly two `<TOKEN>` items.

## Deviations from Plan

**1. [Rule 1 - Bug] The launch is stopped through the game, not the gogdl group.** The plan's trigger (SIGTERM the gogdl group 15 s after `Launch command:` appears) cannot work: gogdl buffers stdout, so the line only appears once the game exits, and killing gogdl lost it (first run waited the full timeout). `RunOptions.gentleStop` terminates the game's own processes after 15 s; gogdl then prints the line and exits. The group kill remains the fallback 10 s later.
- **Files:** `meta/captureGogTranscripts.ts`. **Commit:** `db1f6b10fa`.

**2. [Rule 3 - Blocking] Execute bit made before the launch.** See Findings. The capture applies `chmod 755` to `Contents/MacOS` files lacking the bit, inside the profile, and records the count.
- **Commit:** `db1f6b10fa`.

**3. [Rule 1 - Test] Twin test widened.** `every_twin_is_labelled_synthetic_and_names_its_real_case` asserted every unsuffixed case is real; a synthetic base case (save-sync) now passes when it is owed live and names a basis.
- **File:** `captures.rs`. **Commit:** `db1f6b10fa`.

**4. [Scope] Saves title.** The plan's fallback (`--saves-title none`) was taken because the named title is not owned; the real save-sync path (client id from the manifest or inflated build meta, remote-config GET, download then one upload) is implemented but was never exercised live. 92.2 gate item 4 owns it.

**5. [Interleaving] `FILES_FLOOR`.** The tree held 336 files at the start (92-06, 92-08 .. 92-10 goldens), not the floor's 101; it is now 401, the measured count.

## Auth gates

None. Task 1 (the three capture inputs) was answered by the operator before dispatch.

## Known Stubs

`save-sync-download` and `save-sync-upload` (and their twins) are synthetic by design: their stderr line is invented from `games.ts` :1145-1190, and each carries `basis` and `owedLive`. Resolution: 92.2 gate item 4.

## Threat Flags

None. The tool adds no endpoint beyond the GETs the plan names (content-system builds; remote-config and build-meta GETs only on the saves path).

## Owed forward

- 92-11, 92-12 and 92-13 … 92-24: replay every lifecycle transcript; 92-21 replays `info-capture-title` and `install-capture-title`; 92-23 uses `layouts/uninstall-capture-title.json`; 92-25 keeps the leak-test floor.
- 92.2: a synthetic launch, comet or save-sync case here stays owed live (gate items 2 and 4; comet by goldens, D-07).

Of those, launch and comet are real here (the operator allowed it and the title is native); only save-sync is synthetic.

## Self-Check: PASSED

- Commits `329bb9feca` and `db1f6b10fa` are ancestors of HEAD.
- The tool, its test, `captures.rs`, `CAPTURE_TITLE.json`, `layouts/uninstall-capture-title.json`, `recorded/real/builds-capture-title/exchanges.json` and all 30 case directories exist.
- jest (74 tests over the lifecycle, redaction, leak gate and fake-home gates), `cargo test -p gamelib-gog --test captures` (`transcripts compared 60 floor 60`, `twins compared 40 floor 40`, `recorded compared 2 floor 2`, `layouts compared 1 floor 1`), `cargo fmt --check`, `pnpm codecheck` and `prettier --check` over the three TS files all pass.
