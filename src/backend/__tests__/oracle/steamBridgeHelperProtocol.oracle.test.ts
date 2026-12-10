/**
 * The native helper's wire codec oracle (Phase 96-01, D-05, D-02): the `helper_protocol` golden family
 * the Rust `helper/protocol.rs` owner is held to, byte for byte (record before port, 95.3 Pitfall 1).
 *
 * RETIRED (96-21): `bridge/protocol.ts` is deleted (D-02: production speaks the wire in Rust, and the C helper's tests use the test-only codec `testUtils/steamBridgeHelperWire.ts`, which `steamBridgeHelperWire.test.ts` holds to these same goldens), so there is no TS left to record, and the TS run of every case is retired through
 * `retiredCases`. The committed goldens and the MANIFEST stay: `golden_helper_protocol.rs` replays them against the Rust
 * wire codec (`helper/protocol.rs`), and this test keeps the manifest, the floor and the folder in step with the case list. The case table,
 * the vector builders and the encode/decode drivers that produced the goldens are not kept: to re-record, restore this file from the commit before 96-21.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamBridgeGoldenMode,
  syncManifest
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'helper_protocol'
const MODE = steamBridgeGoldenMode()

/** The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. */
const HELPER_PROTOCOL_FLOOR = 19

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'helper_protocol--constants',
  'helper_protocol--control-health-frame',
  'helper_protocol--decode-declared-length-at-max-frame',
  'helper_protocol--decode-declared-length-below-the-header',
  'helper_protocol--decode-declared-length-over-max-frame-reads-no-body',
  'helper_protocol--decode-header-announces-more-than-the-buffer-holds',
  'helper_protocol--decode-shorter-than-the-length-field',
  'helper_protocol--decode-two-concatenated-frames',
  'helper_protocol--encode-control-every-slot',
  'helper_protocol--encode-frame-cap',
  'helper_protocol--hello-refuses-a-malformed-secret',
  'helper_protocol--hello-secret-with-and-without-probe',
  'helper_protocol--range-guards',
  'helper_protocol--request-round-trip-arg-blobs',
  'helper_protocol--request-round-trip-every-ordinal',
  'helper_protocol--request-round-trip-id-bounds',
  'helper_protocol--response-round-trip-empty-ret-blob',
  'helper_protocol--response-round-trip-ok-steamid',
  'helper_protocol--response-round-trip-whoami-err-reasons'
]

describe('steam bridge oracle: helper_protocol', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(HELPER_PROTOCOL_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, HELPER_PROTOCOL_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, HELPER_PROTOCOL_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, HELPER_PROTOCOL_FLOOR)
  })
})
