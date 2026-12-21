---
created: 2026-12-21T00:00:00.000Z
title: Phase 98.5 carries the sidecar leftovers 98.4 could not delete
area: shell-cutover
files:
  - src/backend/downloads/queueClient.ts
  - src/backend/session/authTriggerShim.ts
  - src/backend/sidecar/bootstrap.ts
  - src/backend/sidecar/rendererPathGuard.ts
  - src/backend/sidecar/openPolicy.ts
severity: minor
platform: any
ready: code
---

## What this is

98.4 (plan 12) retired every `rustInvoke` wire its cutovers orphaned and re-dated every schedule row it could not delete
to 98.5, because a live production caller (`src/backend/sidecar/bootstrap.ts`) still builds the subject. 98.5 removes the
sidecar boot, so these go with it. Nothing here is a defect today; losing the list is the risk.

## Delete together with the sidecar boot (98.5)

- `src/backend/downloads/queueClient.ts` (`createRustQueueClient`). Unreferenced in production, but it is the only TS sender of
  `RUST_DOWNLOADS_ENQUEUE` and `RUST_DOWNLOADS_INFO`, so deleting it orphans both wires and turns
  `rustInvokeOrphanCensus.test.ts` red until both wires go too (TS constant, zod entry, channel-list entry, Rust contract
  entry, dispatch arm, `rpc_` wrapper). Also drop the `getQueueClient` member in `src/backend/services/types.ts` and
  `src/backend/testUtils/testServices.ts`.
- `src/backend/session/authTriggerShim.ts`, `steamsvcNoteAuthTrigger` and `RUST_STEAMSVC_NOTE_AUTH_TRIGGER`, the
  `noteSteamAuthTrigger` service member and the steamUser `isLoggedIn` member. Nothing in production reads them; `bootstrap.ts`
  builds each.
- The `commandRunner` service (built by `bootstrap.ts`, read by nothing in production).
- The rows 98.4-12 re-dated to 98.5, each now pointing at its surviving caller: the `utils/compatibility_layers.ts` twin,
  `runnerKill`, `wineCommandRun`, `spawnAsyncRun` (engine wine schedule); `createRunnerAdapter`, `settleWineCommandResult`,
  `createRunnerStreams`, `createSpawnAsync` (launch port-complete); `createSteamSessionShim`, `SteamSessionShim`,
  `steamsvcNoteAuthTrigger`, `createAuthTriggerShim`, `noteSteamAuthTrigger` (steam services schedule); `configStore`,
  `steam_metadata`, `settings/global`, `GamesConfig/*` (store-mirror schedule, with `82-STATE-OWNERSHIP.md`).
- `src/backend/sidecar/rendererPathGuard.ts` is imported by `sidecar/openPolicy.ts`, which has no production caller (it is the
  parity twin of Rust's policy, read by `testUtils/filesOracle/harness.ts` and its tests). Decide at 98.5 whether the twin
  stays as an oracle; it is not a 98.4 row.

## Also waiting for 98.5

The 98.4 live checks are `98.4-UAT.md` (18 items, all `[pending]`), run at the 98.5 gate with the 98.0 to 98.3 ones (D-11).
`sidecar_absent_proof.rs` holds the sidecar-absent claim for links, quit, sign-in capture and boot until then.
