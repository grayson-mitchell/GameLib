/**
 * The native helper's wire codec oracle (Phase 96-01, D-05, D-02): the `helper_protocol` golden family
 * the Rust `helper/protocol.rs` owner is held to, byte for byte (record before port, 95.3 Pitfall 1).
 *
 * Drives the real `bridge/protocol.ts` (the encoders, the decoders, every constant and every decode
 * error) and records one step per call. Each step's `input` holds the call's arguments and its `result`
 * the answer; every byte buffer is a lowercase hex string, never a `Buffer` object, and a call that
 * throws is recorded as `{ threw: '<ErrorClassName>', message }`. The case runs no process and no
 * socket, and the vectors are synthetic (a fixed `'a'` x 64 secret, fixed ids), so nothing of the
 * operator's machine can be captured (T-96-01).
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from
 * Rust); the default run recomputes and compares byte for byte.
 */
import {
  decodeRequest,
  encodeControl
} from 'backend/storeManagers/steam/bridge/protocol'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GoldenStep
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'helper_protocol'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const HELPER_PROTOCOL_FLOOR = 1

const hex = (buffer: Buffer): string => buffer.toString('hex')

/** What a call answered, or `{ threw, message }` when it threw. */
function attempt(fn: () => unknown): unknown {
  try {
    return fn()
  } catch (error) {
    const e = error as Error
    return { threw: e.name, message: e.message }
  }
}

/** One recorded call: the function name, its arguments (buffers as hex) and the call. */
interface Call {
  op: string
  input: unknown
  run: () => unknown
}

interface ProtocolCase {
  id: string
  calls: Call[]
}

const CASES: ProtocolCase[] = [
  {
    id: 'helper_protocol--control-health-frame',
    calls: [
      {
        op: 'encodeControl',
        input: { requestId: 1, slot: 'health' },
        run: () => ({ frame: hex(encodeControl(1, 'health')) })
      },
      {
        op: 'decodeRequest',
        input: { frame: hex(encodeControl(1, 'health')) },
        run: () => {
          const decoded = decodeRequest(encodeControl(1, 'health'))
          return {
            requestId: decoded.requestId,
            ordinal: decoded.ordinal,
            slot: decoded.slot,
            argBlob: hex(decoded.argBlob)
          }
        }
      }
    ]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

async function runCase(def: ProtocolCase): Promise<void> {
  await withSteamBridgeOracleProfile((p) => {
    const steps: GoldenStep[] = def.calls.map((call) =>
      recordStep(p, call.op, call.input, attempt(call.run))
    )
    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, { family: FAMILY, case: def.id, tag: 'none', steps }),
      MODE
    )
  })
}

describe('steam bridge oracle: helper_protocol', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, HELPER_PROTOCOL_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, HELPER_PROTOCOL_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, HELPER_PROTOCOL_FLOOR)
  })
})
