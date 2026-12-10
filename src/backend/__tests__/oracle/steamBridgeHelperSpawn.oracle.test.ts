/**
 * The native helper's spawn, line handling, relay and registry oracle (Phase 96-03, D-02, SC2): the
 * `helper_spawn` golden family the Rust `helper/spawn.rs`, `helper/lines.rs` and `helper/registry.rs`
 * owners are held to (record before port, 95.3 Pitfall 1).
 *
 * RETIRED (96-21): `helperSpawn.ts`, `helperRegistry.ts` and `helperProcess.ts` are deleted (D-02: the spawn, the line relay and the registry are Rust's), so there is no TS left to record, and the TS run of every case is retired through
 * `retiredCases`. The committed goldens and the MANIFEST stay: `golden_helper_spawn.rs` replays them against the Rust
 * spawn, line and registry owners, and this test keeps the manifest, the floor and the folder in step with the case list. The case table,
 * the scripted long-lived runner and the chunk timelines that produced the goldens are not kept: to re-record, restore this file from the commit before 96-21.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamBridgeGoldenMode,
  syncManifest
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'helper_spawn'
const MODE = steamBridgeGoldenMode()

/** The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. */
const HELPER_SPAWN_FLOOR = 35

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'helper_spawn--classify-init-flat-error-vectors',
  'helper_spawn--empty-pin-string-is-unpinned',
  'helper_spawn--exit-logs-and-leaves-the-map',
  'helper_spawn--exit-of-a-replaced-child-keeps-the-new-entry',
  'helper_spawn--exit-with-no-listen-settles-port-null-and-init-false',
  'helper_spawn--full-pinned',
  'helper_spawn--full-unpinned-listen-ready-relay',
  'helper_spawn--get-connection-only-with-port-and-secret',
  'helper_spawn--identity-only',
  'helper_spawn--init-failed-not-signed-in-text',
  'helper_spawn--init-failed-other-text',
  'helper_spawn--init-failed-steam-not-running-text',
  'helper_spawn--init-failed-trailing-line-flushed-after-exit',
  'helper_spawn--init-failed-wrong-appid-ignored',
  'helper_spawn--listen-port-1023-ignored',
  'helper_spawn--listen-port-65536-ignored',
  'helper_spawn--listen-split-across-chunks',
  'helper_spawn--listen-then-second-listen',
  'helper_spawn--listen-wrong-appid-ignored',
  'helper_spawn--live-entry-reused',
  'helper_spawn--ready-before-listen',
  'helper_spawn--ready-dylib-missing',
  'helper_spawn--ready-failed',
  'helper_spawn--ready-one-space-ignored',
  'helper_spawn--ready-wrong-appid-ignored',
  'helper_spawn--relay-crlf-trimmed',
  'helper_spawn--relay-empty-and-whitespace-lines-skipped',
  'helper_spawn--relay-interleaved-stdout-stderr',
  'helper_spawn--relay-multi-line-chunk-one-log-per-line',
  'helper_spawn--relay-stdout-info-stderr-warn',
  'helper_spawn--relay-unterminated-stdout-flushed-on-close',
  'helper_spawn--shutdown-all-stops-every-helper',
  'helper_spawn--stop-kills-and-logs',
  'helper_spawn--stop-unknown-appid-is-a-no-op',
  'helper_spawn--two-appids-two-entries'
]

describe('steam bridge oracle: helper_spawn', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(HELPER_SPAWN_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, HELPER_SPAWN_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, HELPER_SPAWN_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, HELPER_SPAWN_FLOOR)
  })
})
