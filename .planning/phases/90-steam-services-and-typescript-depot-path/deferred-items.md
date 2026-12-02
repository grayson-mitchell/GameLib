# Phase 90 deferred items

Out-of-scope discoveries logged by executors (scope boundary: not fixed where found).

## Found by 90-14

- `src/backend/__tests__/steamLibPortComplete.test.ts` ("D-30: each of the four poll controls is a survivor whose schedule row is deleted by
  Phase 90") fails: the census expects `deletedBy: 90` for `startInstallPolling` and the schedule row now says `90.2`. Introduced when
  90-03 (`35945ad43`) re-scheduled the 89 survivor rows to the phase of each last TS caller; not touched by 90-14. Owner: whoever next
  edits the D-25 census (90.2 or the Phase 90 close-out).
- `src/backend/__tests__/humbleFixtureRedaction.test.ts` fails on the untracked `src-tauri/crates/gamelib-humble/tests/fixtures/recorded/real/`
  capture (Linux home paths, a Bearer token and gamekeys in recorded bodies). Pre-existing dirty tree from the Humble lane (Phase 94), not
  from Phase 90.
- `cargo clippy --bin gamelib-shell -- -D warnings` reports 12 errors in untouched files, and `cargo fmt --check` flags `src/ipc_contract.rs`
  (generated, not rustfmt-formatted). Both pre-date Phase 90.

## Interim state owed to 90-15

- `src/backend/sidecar/__tests__/ipcSchemaCoverage.test.ts` ("every channelSchemas key is registered or declared") is red from 90-14 until
  90-15: 90-14 adds the shell-only `steamSignInChanged` send channel to `sidecarInternal.ts` (its schema and caller, as its plan requires),
  and the sidecar listener that registers it (`registerSteamSignInChangedListener`) is 90-15's. No frame is sent before a TS caller reaches a
  `steamsvc_*` channel, so nothing misbehaves; 90-15's verify runs this test and turns it green.
