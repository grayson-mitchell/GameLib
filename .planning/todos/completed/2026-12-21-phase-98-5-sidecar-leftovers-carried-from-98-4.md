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

Checked against the tree at 98.5-11 (2026-12-22):

- [x] `createRustQueueClient` (`downloads/queueClient.ts`), the `getQueueClient` member and `testServices.ts`: deleted in
  98.5-09; the TS side of `RUST_DOWNLOADS_ENQUEUE` / `RUST_DOWNLOADS_INFO` in 98.5-10; the Rust dispatch arms and wrapper
  table in 98.5-02 (`rpc_downloads_enqueue` / `rpc_downloads_info` stay, they have native callers).
- [x] `session/authTriggerShim.ts`, `noteSteamAuthTrigger` and the steamUser `isLoggedIn` member: deleted in 98.5-09; the
  `RUST_STEAMSVC_NOTE_AUTH_TRIGGER` constant in 98.5-10; the Rust dispatch arm in 98.5-02
  (`rpc_steamsvc_note_auth_trigger` stays, `game_native.rs` calls it).
- [x] The `commandRunner` service and `sidecar/bootstrap.ts`, which built it: deleted in 98.5-09.
- [x] Engine wine schedule rows (`utils/compatibility_layers.ts` twin, `runnerKill`, `wineCommandRun`, `spawnAsyncRun`):
  subjects and schedule deleted in 98.5-09.
- [x] Launch port-complete rows (`createRunnerAdapter`, `settleWineCommandResult`, `createRunnerStreams`,
  `createSpawnAsync`): subjects deleted in 98.5-09, the rows in 98.5-09 / 98.5-11.
- [x] Steam services schedule rows (`createSteamSessionShim`, `SteamSessionShim`, `steamsvcNoteAuthTrigger`,
  `createAuthTriggerShim`, `noteSteamAuthTrigger`): subjects deleted in 98.5-09, the schedule's last test in 98.5-11.
- [x] Store-mirror schedule rows (`configStore`, `steam_metadata`, `settings/global`, `GamesConfig/*`): the TS mirrors were
  deleted in 98.5-09 and `storeMirrorSchedule.test.ts` in 98.5-11. `82-STATE-OWNERSHIP.md` stays as the record.
- [x] `sidecar/rendererPathGuard.ts`, `sidecar/openPolicy.ts` and the oracle `testUtils/filesOracle/harness.ts`: deleted in
  98.5-09 (the twin did not stay as an oracle; the Rust policy and its goldens remain).

## Also waiting for 98.5

The 98.4 live checks are `98.4-UAT.md` (21 items, all `[pending]`), run at the 98.5 gate with the 98.0 to 98.3 ones (D-11).
`sidecar_absent_proof.rs` holds the sidecar-absent claim for links, quit, sign-in capture and boot until then.

## Closed

Closed 2026-12-22 by 98.5-12. Resolved by 98.5-02 (Rust dispatch arms), 98.5-09 (TS subjects, mirrors and sidecar boot),
98.5-10 (the `RUST_` contract) and 98.5-11 (schedule tests and ratchets). The 98.4 live checks are not closed by this:
they stay in `98.4-UAT.md` for the 98.5 gate.
