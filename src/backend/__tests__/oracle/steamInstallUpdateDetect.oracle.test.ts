/**
 * The Steam update-detection oracle (Phase 90.1, D-14): the golden/update_detect family.
 *
 * Drives the real TypeScript update detection (`updateDetection.ts`: `detectSteamUpdates`,
 * `invalidateSteamUpdateState`, `recordSteamUpdateEstimate`) over a fake HOME seeded with native and
 * bridge appmanifests, and records its I/O: the ACF reads, the owner's `steamlib_update_*` calls with
 * their replies, the one batched anonymous PICS read and the Steam-process probe answer. The decision
 * is already Rust (`gamelib-steamlib` `updates.rs`, 89); the owner here is scripted with its semantics
 * (`steamInstallUpdateWorld.ts`).
 *
 * Every case is tagged `update-badge` (D-12 item 2). `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records,
 * the default compares.
 */
import {
  detectSteamUpdates,
  getLastKnownSteamUpdateState,
  type SteamUpdateDeps
} from 'backend/storeManagers/steam/updateDetection'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest,
  withSteamInstallOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'
import {
  nativeAcf,
  picsBranches,
  updateWorld,
  type UpdateWorld,
  type UpdateWorldOpts
} from './steamInstallUpdateWorld'

const FAMILY = 'update_detect'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
export const UPDATE_DETECT_FLOOR = 1

type CaseResult = { seed?: Partial<GoldenSeed>; steps: GoldenStep[] }

interface OracleCase {
  id: string
  tag: GateTag
  run(p: SteamInstallOracleProfile): Promise<CaseResult>
}

/** The input of a detection step: the pass options and the probe answer the host gave. */
interface DetectInput {
  appIds?: string[]
  force?: boolean
  timeoutMs?: number
}

/** One `detectSteamUpdates` pass, with what the mirror holds for each app afterwards. */
async function stepDetect(
  p: SteamInstallOracleProfile,
  w: UpdateWorld,
  steamPids: number[] | null,
  input: DetectInput = {}
): Promise<GoldenStep> {
  const deps = w.deps as unknown as SteamUpdateDeps
  const states = await detectSteamUpdates(deps, input)
  const mirror = Object.fromEntries(
    [...w.libraryState.library.keys()].map((id) => [
      id,
      getLastKnownSteamUpdateState(deps, id) ?? null
    ])
  )
  return recordStep(
    p,
    'detectSteamUpdates',
    { ...input, steamPids },
    { states, mirror }
  )
}

/** A detection case: one world, then one pass per entry of `passes`. */
function detectCase(
  id: string,
  opts: UpdateWorldOpts & {
    passes: Array<DetectInput & { advanceMs?: number }>
  }
): OracleCase {
  return {
    id,
    tag: 'update-badge',
    run: async (p) => {
      const w = updateWorld(p, opts)
      const pids = opts.steamPids === undefined ? [4242] : opts.steamPids
      const steps: GoldenStep[] = []
      for (const { advanceMs, ...input } of opts.passes) {
        if (advanceMs) p.advance(advanceMs)
        steps.push(await stepDetect(p, w, pids, input))
      }
      return { seed: w.seed, steps }
    }
  }
}

const REG = '730'

const CASES: readonly OracleCase[] = [
  // The tracer: one registered install with Steam closed, so PICS is asked and answers a newer build.
  detectCase('update_detect--registered-stale', {
    library: [REG],
    files: nativeAcf({ appId: REG, buildid: '100' }),
    steamPids: [],
    anonPics: picsBranches({ [REG]: { public: { buildid: '200' } } }),
    passes: [{}]
  })
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam install oracle: ${FAMILY}`, () => {
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(async (p) => {
        const { seed, steps } = await c.run(p)
        writeOrCompareGolden(
          FAMILY,
          c.id,
          goldenCase(p, {
            family: FAMILY,
            case: c.id,
            tag: c.tag,
            seed,
            steps
          }),
          MODE
        )
        if (c.id === 'update_detect--registered-stale') {
          const channels = steps[0]!.rust.map((r) => r.channel)
          const needs = channels.indexOf('steamlib_update_needs_pics')
          const pics = channels.indexOf('steamcm_anon_product_info')
          const observe = channels.indexOf('steamlib_update_observe')
          expect(needs).toBeGreaterThanOrEqual(0)
          expect(pics).toBeGreaterThan(needs)
          expect(observe).toBeGreaterThan(pics)
        }
      })
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UPDATE_DETECT_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UPDATE_DETECT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UPDATE_DETECT_FLOOR)
  })
})
