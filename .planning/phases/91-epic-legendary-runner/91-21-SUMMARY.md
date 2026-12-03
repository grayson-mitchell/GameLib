---
phase: 91-epic-legendary-runner
plan: 21
subsystem: testing
tags: [knip, find-deadcode, gap-closure, legendary, oracle-golden, todo, d-15]
status: complete

requires:
  - phase: 91-20
    provides: the phase branch at the state 91-VERIFICATION.md measured
provides:
  - "pnpm find-deadcode green on the phase branch with meta/knip-baseline.txt byte-identical to HEAD (the six Phase 91 findings fixed at their source)"
  - "no line in the phase's source trees matches the verifier's debt-marker regex"
  - "the D-15 todo for the blank bytes and ETA in Windows move progress"
affects: [91-22, phase-91-verification]

actuals:
  tokens: 9000
  tasks: 2
  commits: 2
plan_head_before: 710a12b9e2c036c2c0c98618de2ca2657f563dc9
plan_head_after: 7f9e527e26ed4c9015924954ec2b92c3bd0c6441

tech-stack:
  added: []
  patterns:
    - "a node meta/runTs.cjs tool that knip's script parser cannot see is registered as a knip entry, not baselined and not tagged @public"

key-files:
  created:
    - .planning/todos/pending/2026-12-03-move-install-robocopy-progress-has-no-bytes-or-eta.md
  modified:
    - knip.jsonc
    - meta/legendaryRedact.ts
    - src/common/types/ipc/sidecarInternal.ts
    - src-tauri/crates/gamelib-launch/src/move_install.rs
    - src-tauri/crates/gamelib-legendary/src/eos.rs
    - src/backend/storeManagers/legendary/__tests__/oracle/eos.oracle.test.ts
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--enable--linux-invalid-prefix-answers-not-enabled.json

key-decisions:
  - "The capture tool is a knip entry; knip then follows its imports, so joinPipe, redactText and ReplaceCounts count as used. No baseline line, no @public tag."
  - "PlaceholderName is module-private (only used inside meta/legendaryRedact.ts); the unused z.infer alias over the legendaryProgress frame is deleted while the schema, send-args tuple, owner row and the progressFrames.ts listener stay."

requirements-completed: [STO-01]

duration: 12 min
completed: 2026-12-03
---

# Phase 91 Plan 21: Gap closure, the dead-code ratchet and the debt-marker gate Summary

**Knip ratchet green again by fixing six findings at the source (one knip entry, one keyword, one deleted alias) with an unchanged baseline, and the five debt-marker matches in the phase's trees reworded, with the robocopy bytes/ETA limitation filed as a todo.**

## Accomplishments

- Task 1 (tracer): `knip.jsonc` gained `meta/captureLegendaryTranscripts.ts` as an entry, which cleared four findings (the file and the three redaction exports it imports). `PlaceholderName` lost its `export`, and the unused `LegendaryProgressFrame` alias was removed. `pnpm find-deadcode` prints `PASS (308 baselined knip findings ...)`, and `git diff meta/knip-baseline.txt` is empty. `pnpm codecheck`, `pnpm check:ipc-contract` (both artifacts up to date), the three jest suites (195 tests) and prettier are green.
- Task 2: the debt-marker word and the hack tag were reworded to plain comments in `move_install.rs` (naming the new todo) and `eos.rs` (naming the existing declined-prefix todo). The eos oracle note was reworded and its one golden re-recorded from the TS in write mode, then replayed in compare mode. `git status` over the fixtures listed exactly the one invalid-prefix golden. The new todo carries `severity: minor`, `platform: windows`, `ready: live-gate`.

## Verification results

- `pnpm find-deadcode`: PASS, baseline unchanged.
- `git grep` of the three marker patterns over the eight paths: no match (exit 1); the hack-tag count in eos.rs is 0.
- eos oracle (56 tests, compare mode), `golden_eos` and `golden_move` (`--features harness`), `move_install_real` (5 tests): ok.
- `pnpm planning-gates`: 12/12 passed. `cargo fmt --check -p gamelib-legendary -p gamelib-launch`: exit 0. Prettier over the written TS and JSONC paths: clean.
- Rust diff is comment lines only (checked against the `git diff -U0` filter).

## Task Commits

1. Task 1: `c98f2fd8d` fix(91-21): make find-deadcode green at the source, no baseline change
2. Task 2: `7f9e527e2` docs(91-21): reword the debt-marker comments, re-record one golden note, file the robocopy bytes/eta todo

## Deviations from Plan

One cosmetic adjustment: the reworded oracle note was re-split across the two string literals so the first line stays within 120 columns. The concatenated text is exactly the one the plan specifies. Otherwise none - plan executed exactly as written.

## Known Stubs

None.

## Threat Flags

None. No new network, auth or file-access surface; no package added.

## Issues Encountered

None. Three-OS CI for the phase is still owed (D-32b) and can now be pushed past the pre-push hook.

## Self-Check: PASSED

All files exist and both commits are ancestors of HEAD (`c98f2fd8d`, `7f9e527e2`).
