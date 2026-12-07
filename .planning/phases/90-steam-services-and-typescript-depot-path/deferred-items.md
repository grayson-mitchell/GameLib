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
  RESOLVED by 90-15 (`7432f0088`): the listener exists and the test is green.

## Found by 90-15

- `pnpm find-deadcode` (knip ratchet) reports three findings in files 90-15 did not touch: `GOLDEN_ROOT` and `RustScript` exported from
  `src/backend/testUtils/steamServicesOracle/harness.ts` (no importer), and `RustSteamSvcChannel` in `src/common/types/sidecarTransport.ts`
  (added by 90-14, no importer yet). Each is a later plan's consumer or a harness export to tag `@public` or delete; none was introduced by
  a 90-15 change (no 90-15 edit removed an importer of any of them).
- Unrelated `jest src/backend` failures on this machine, none touching a file 90-15 changed: `valveClient.test.ts` ("rejects a symlink
  entry"), `iconGeometry.oracle.test.ts` (darwin `sips` probes), `humble/__tests__/oracle/realCapture.oracle.test.ts` (the untracked Humble
  `recorded/real` capture, same cause as `humbleFixtureRedaction`), plus the two already listed above.
- `steamSvcRedeem.oracle.test.ts` no longer carries its TypeScript runner (the handler and `validateInbound` entry it drove are gone);
  to re-record the redeem goldens, restore the runner from the 90-04 commit.

## Found by 90-17

- `meta/__tests__/rustTestWorkflow.test.ts` ("anti-vacuity: the predicates reject mutated workflows > rejects a workflow whose step is conditional")
  fails in `jest meta`. It reads the `.github` Rust workflows, which 90-17 does not touch (no `.github` or `src-tauri` change). Owner: whoever next
  edits the Rust test workflow gate.
  **Correction (phase close):** this was not pre-existing. Phase 90's own 90-02 (`85a122496`) added `gamelib-steamsvc` to the multi-crate step name in
  `rust-test.yml`, leaving the test's literal stale. Fixed at phase close by adding `gamelib-steamsvc, ` to both literals.
- Known leftovers for 90-19 to remove by name: `SidecarKeyringTokenStore` (`sidecar/keyringTokenStore.ts`) and the dev vault's Steam `tokenStore`
  member (`sidecar/devSecretVault.ts`) have no production reader after the `secret-stores` edit (only tests build them).
