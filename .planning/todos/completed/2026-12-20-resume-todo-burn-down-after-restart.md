---
created: 2026-12-20T00:00:00.000Z
title: Pick up the todo burn-down after restarting VS Code
area: planning
files:
  - .planning/quick-batches/261220-kcj/BATCH.json
  - .planning/STATE.md
severity: minor
platform: any
ready: code
---

## Where it stopped (2026-12-20)

Three quick batches are merged into local `main`, todos closed, nothing pushed:
`261220-gsk` (GOG/Legendary, 10), `261220-gsv` (frontend, 6), `261220-kcj` (Steam launch, 3).
GSD worktrees are now on (`workflow.use_worktrees: true`, `worktree.baseRef: head`) and worked on the
third batch. Phase 98 is separate, in `.claude/worktrees/phase-98`.

## Do first

1. Checks on merged `main`, not run after the `261220-kcj` merge: `pnpm codecheck`, `pnpm jest`,
   `pnpm planning-gates`, `cargo test --workspace` in `src-tauri/`. Known flakes with their own todos:
   depot long-outage fetch, steambridge quit-wineserver, Steam login jest suite (probably).
2. `graphify update .`
3. Delete the leftover `.claude/worktrees/agent-a8e133defbafe88da` (21 MB, its commits are in `main`),
   then `git worktree prune`.
4. Push `main`, then watch Windows CI: the new EA/Ubisoft signature check has never run.

## Then, in order

1. One decimal phase for the remaining Steam launch and install quirks (about 30 todos), plans split by
   source file. "Verify reads running game before appId" belongs to Phase 101; "cancel lost before the
   op registers" to 98.3.
2. `/gsd-debug` each: Amazon sign-in dead end; library empty after sign-in (needs a signed build).
3. Red and flaky tests: merge the four duplicate delete-route todos first. Shell tests wait for 98.
4. Sidecar, shell wiring and move-code todos: fold into 98.3 to 98.5.
5. Live checks: one or two sittings at the 98.5 gate. Blocked todos: leave.

## Also open

- Three `ready: human` todos need a user decision (one is game version choice behind Size > Modify).
- GOG also logs "Failed to import" twice (not filed).
- Merging 98: regenerate IPC contract and i18n baseline; for Epic `importGame` take 98's side.
- `fix/move-onto-itself` and `fix/uninstall-keeps-data-on-failure` showed unmerged into `main`; check
  whether their changes landed another way.
- `../GameLib-gate-target` is 281 GB or more; clear it once phase 98 no longer uses it.

## Resolution (2026-12-23)

Superseded by the 2026-12-23 triage of all pending todos. This was a hand-off note, not a defect. Its merge checks were overtaken by
Phase 99's Round 1 (`99-CI-LOG.md`), which also pushed `main`; the leftover worktree is gone. Not checked here: the size of
`../GameLib-gate-target`, and the unfiled GOG "Failed to import" double log.
