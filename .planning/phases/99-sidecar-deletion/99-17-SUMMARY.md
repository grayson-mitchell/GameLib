---
phase: 99-sidecar-deletion
plan: 17
subsystem: documentation
tags: [conventions, shutdown-contract, gamelib-proc, jest-gate, readme, privacy, ipc]

requires:
  - phase: 99-15
    provides: Node and the sidecar removed, meta/__tests__/nodeRetired.test.ts, README build steps
provides:
  - CLAUDE.md and the gamelib-conventions skill hold five rules, with the Rust shutdown contract and no sidecar rule
  - a Meta jest case that fails if the retired convention returns
  - public documents that describe the Rust program
affects: [99-23 todo sweep, 99-21 README signing sentence]

actuals:
  tokens: 37900
  tasks: 3
  commits: 3
plan_head_before: ea3131f6e62eb391f45bbfb65dcbe117f0365610
plan_head_after: 08c35457c06d5add6a9fc61ba09a07fe1f1ab0d9

tech-stack:
  added: []
  patterns: [documentation gate as pure detector functions with planted self-tests]

key-files:
  created: []
  modified:
    - CLAUDE.md
    - .claude/skills/gamelib-conventions/SKILL.md
    - meta/__tests__/nodeRetired.test.ts
    - README.md
    - PRIVACY.md
    - .github/copilot-instructions.md
    - doc/ipc.md
    - src-tauri/crates/README.md
    - .planning/todos/pending/2026-11-21-ts-launched-games-die-on-gamelib-sigkill-unix.md

key-decisions:
  - "The crates README keeps its section numbers (5 is gone) because code and a test cite them"
  - "The SIGKILL todo stays pending, narrowed to the bridged game and its wineserver, platform macos, ready human"

requirements-completed: [RET-03]

coverage:
  - id: D1
    description: "Conventions region and skill hold five rules, the Rust shutdown contract and no sidecar rule"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "meta/__tests__/nodeRetired.test.ts#the conventions hold the Rust shutdown contract and no sidecar rule"
        status: pass
    human_judgment: false
  - id: D2
    description: "README, PRIVACY, Copilot instructions and doc/ipc.md describe the program that ships"
    requirement: RET-03
    verification:
      - kind: other
        ref: "Task 2 verify, with the three wire names stripped (see Deviations)"
        status: pass
    human_judgment: true
    rationale: "The checks cover retired words, paths and script names. Whether the prose is true was read against the code, not tested."
  - id: D3
    description: "Crates README is a guide and the SIGKILL todo covers bridged games only"
    requirement: RET-03
    verification:
      - kind: other
        ref: "Task 3 verify (grep, pnpm planning-gates 12/12, prettier)"
        status: pass
    human_judgment: false

duration: 13min
completed: 2026-12-24
status: complete
---

# Phase 99 Plan 17: Conventions and public documents after the sidecar Summary

**The sidecar exit rule is gone from CLAUDE.md and the conventions skill, the Rust shutdown contract stands alone and is gated, and the public documents describe the Rust program.**

## Performance

- **Duration:** about 13 min
- **Started:** 2026-12-24T01:45:11Z
- **Tasks:** 3 of 3, plus the orchestrator's fake-HOME path item
- **Files modified:** 9

## Task Commits

1. **Task 1 (tracer): replace the sidecar convention with the Rust shutdown contract** - `3e9c754bde` (docs)
2. **Task 2: describe the program that ships in the public documents** - `66e6c7d500` (docs)
3. **Task 3: make the crates guide start from Rust and narrow the SIGKILL todo** - `08c35457c0` (docs)

STATE.md and ROADMAP.md were not touched. REQUIREMENTS.md was not touched either: marking RET-03 is left to the orchestrator.

## Accomplishments

- CLAUDE.md: the conventions region says five, the sidecar row is deleted, and the one Project Skills bullet is updated. No other line changed.
- Skill: the exit-contract section is deleted. Its two lessons (unref was the wrong tool for in-flight boot work; a smoke gate allowing 30 s against cold boots of 27 to 39 s) moved into the Rust section. The fake-HOME section now names `meta/testUtils/fakeHomeProfile.ts` and `meta/__tests__/fakeHomeIsolation.test.ts`.
- README, PRIVACY, Copilot instructions (30 lines) and doc/ipc.md (44 lines) describe the shipped program.
- Crates README: 704 lines to about 322, no line containing "sidecar".

## Rust shutdown contract: statements checked against code

| Statement | File |
| --- | --- |
| One budget, 5 s total, 1.5 s child grace, drains, then children, then finish | `src-tauri/crates/gamelib-core/src/shutdown.rs` |
| Exit runs once per process; the nine drains; only helper children are terminated; reaper disarmed at the start of finish | `src-tauri/src/main.rs` (`handle_exit`) |
| The quit question holds no registrant; update path ends the same work | `src-tauri/src/quit_native.rs` |
| Helpers are reaped on a hard kill; process group kill refuses pgid <= 1; `run_exit_helpers` | `src-tauri/crates/gamelib-proc/src/` |
| A game GameLib spawns itself goes through `spawn_game_tracked` | `src-tauri/crates/gamelib-launch/src/game/spawn.rs` |

## Verify results (re-run on `08c35457c0`)

- **Task 1:** exit 0. nodeRetired 22/22; no "sidecar" in the conventions region; "Five conventions" present; prettier clean. eslint and tsc showed nothing for the test file.
- **Task 1 red proof:** with HEAD's old CLAUDE.md and skill restored temporarily, 1 failed and 21 passed, reporting `row names a sidecar`.
- **Task 2 as written:** exit 1, on three wire-name lines in doc/ipc.md (`sidecarTransport.ts`, `sidecar_invoke`, `sidecar_send`).
- **Task 2 narrowed:** exit 0 with those three names stripped before the first grep. readmeDisclosure 2/2; prettier clean.
- **Task 3:** exit 0. No "exit contract", "sidecar EOF" or "src/backend/" in the crates README; planning gates 12/12; prettier clean.

## Acceptance criteria

- Skill has five `###` headings.
- CLAUDE.md hunks are only in the conventions region and the one Project Skills bullet.
- Every gate and helper path the skill names exists. The one missing path, `.planning/uat-visibility-gate.py`, is named by the skill as retired.
- Copilot instructions 30 lines (limit 40), doc/ipc.md 44 (limit 50). Every backticked path and `pnpm` script in both exists.
- Crates README lines containing "sidecar": 0.
- The todo exists in `pending/` only.

## Following the README on a clean checkout

- Run: `pnpm install --frozen-lockfile` (passed) and `pnpm exec vite build` (passed). Every bundle resource path in the four Tauri configs exists afterwards.
- Checked by name only: every `pnpm` command in the README is a script in `package.json`.
- **Not run:** `pnpm download-helper-binaries`, `pnpm build-steam-bridge`, `tauri build`, `pnpm tauri:dev`, `cargo test`.
- `public/bin/` and `build/bin/` were copied from the main checkout, so this does not show that the download and bridge steps supply them. No Rust was built and no cargo target directory was created.

## Deviations from Plan

**1. [Rule 1 - Bug] PRIVACY.md said no code requests the update feed**
- The update check added in 99-06 does request it. Rewritten from `src-tauri/src/app_update_native.rs` and `src-tauri/crates/gamelib-app/src/app_update.rs`: at most once per start, setting on by default, Linux only as AppImage, not on a `gamelib://` link start.
- Commit `66e6c7d500`.

**2. Task 2 verify narrowed for wire names**
- The three names are real identifiers, and the acceptance criterion allows this.

**3. README Nix sentence reworded**
- "pnpm in an FHS environment" made the script check report a script called `in`.

**4. Copilot instructions list four source trees, not three**
- `src/preload` exists as well.

**5. SIGKILL todo: `platform` any to macos, `ready` blocked to human**
- The keys and their order are unchanged. The Rust launch phases it waited on have landed, the remaining case is the macOS bridge, and what is left is an operator decision. Read from code; not re-observed on a running app.

**6. Crates README: more than wording changed**
- Three "nothing depends on it but the shell" sentences (steamlib, steamsvc, steaminstall) were false by `Cargo.toml` and are corrected.
- Sections 9 to 16 are condensed to the rules that still hold. The port decision tables and deletion gates are removed.

**7. Skill formatter section**
- A mention of a deleted TypeScript backend file was also replaced.

No permission check refused any edit. No package was installed beyond the lockfile. No WINDOWS.md entry was added.

## Proposal for 99-23: pending todos matching `src/backend|sidecar`

None has the deleted sidecar or backend as its only subject, so none should be closed as moot. None was moved.

| Todo | Proposal |
| --- | --- |
| `2026-09-14-windows-releases-ship-unsigned` | keep; refresh stale `src/backend` references |
| `2026-09-17-packaged-app-renders-blank` | keep; the file says it stays open for a release-build log at 99-20 |
| `2026-10-25-x86-shim-modern-sdk` | keep; `files:` lists a deleted path |
| `2026-10-29-winebus-iohid` | keep; `files:` lists a deleted path |
| `2026-11-22-rust-wiki-title-comes-from-renderer-arg` | keep |
| `2026-11-29-steam-refresh-removes-an-entry-but-leaves-its-metadata` | keep |
| `2026-12-04-linux-notification-body-markup` | keep |
| `2026-12-05-gog-setup-permission-notice-lead-live-check` | keep |
| `2026-12-12-gog-v1-setup-passes-the-language-as-productid` | keep |
| `2026-12-13-gog-change-install-path-has-no-rust-op` | keep; still true in `gamelib-app/src/game.rs`; refresh references |
| `2026-12-20-quit-during-a-move-or-uninstall-does-not-ask` | keep |
| `2026-12-22-install-badge-only-reconciles-on-window-focus` | keep; matched only on a phase folder path |
| `2026-12-22-two-display-sleep-assertions` | keep; matched only on a phase folder path |

## Observed, not changed

Outside this plan's files. No `deferred-items.md` was created, to avoid a merge conflict with the two parallel plans.

- README says GameLib publishes no prebuilt binaries and no signed macOS release. `gh release list` (read only) shows v0.8.0 published as a prerelease with installers. Whether its dmg is signed is unconfirmed. For 99-21.
- `meta/testUtils/fakeHomeProfile.ts`: the doc comment still names the deleted `meta/sidecarStartupSmoke.cjs` as exempt (99-27 owns meta wording).
- `src-tauri/src/wake_lock/linux.rs` starts `systemd-inhibit` with a bare `Command::spawn`, against rule 1 of the Rust contract. Its stdin pipe appears to release it if GameLib dies; not tested.
- Comments in `src-tauri/` still say "sidecar session" (99-27 owns them).
- `gamelib-steamcm` `golden.rs` names a deleted `steamcmGolden.test.ts`.
- The CI text in crates README section 8 was checked only for the `-p` crate list.

## Known Stubs

None.

## Next Phase Readiness

Nothing blocks. The items above are for 99-21, 99-23 and 99-27.

## Self-Check: PASSED

The SUMMARY file and all nine modified paths exist; the three task commits are ancestors of HEAD.
