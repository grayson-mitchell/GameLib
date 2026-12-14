/**
 * The pure overlay vectors oracle (Phase 97.2-01, D-13): the `overlay_pure` golden family the Rust `overlay::{policy,
 * paths, notice, tokens, input_fix}` modules are held to (record before port, 95 D-03). It drives the real
 * `overlayPolicy.ts` exports. Pure values in, values out: no rig, no spawn, no wine, no CrossOver and no file.
 *
 * A step records `{ op, input, result }`:
 * - `resolve_overlay_enabled`: `input` is `{ platform, userOverride, knownFixOff }` (`userOverride` is dropped from the
 *   record when it is `undefined`), `result` is `{ enabled, source }`.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import { resolveOverlayEnabled } from 'backend/storeManagers/steam/bridge/overlay/overlayPolicy'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'overlay_pure'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const OVERLAY_PURE_FLOOR = 1

const ID = (name: string): string => `${FAMILY}--${name}`

interface Ctx {
  resolve(a: {
    platform: NodeJS.Platform
    userOverride: unknown
    knownFixOff: boolean
  }): void
}

interface PureCase {
  id: string
  run(ctx: Ctx): void
}

const CASES: PureCase[] = [
  {
    id: ID('policy-darwin-default-on'),
    run: (c) => {
      c.resolve({
        platform: 'darwin',
        userOverride: undefined,
        knownFixOff: false
      })
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

function runCase(p: SteamBridgeOracleProfile, def: PureCase): GoldenStep[] {
  const steps: GoldenStep[] = []
  const rec = (op: string, input: unknown, result: unknown): void => {
    steps.push(recordStep(p, op, input, result))
  }
  def.run({
    resolve: (a) => {
      rec('resolve_overlay_enabled', a, resolveOverlayEnabled(a))
    }
  })
  return steps
}

const TAG: GateTag = 'none'

describe('steam bridge oracle: overlay_pure', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile((p) => {
      const steps = runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, { family: FAMILY, case: def.id, tag: TAG, steps }),
        MODE
      )
      return Promise.resolve()
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, OVERLAY_PURE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, OVERLAY_PURE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, OVERLAY_PURE_FLOOR)
  })
})
