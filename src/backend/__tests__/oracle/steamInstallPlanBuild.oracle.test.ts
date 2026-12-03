/**
 * The Steam install plan-build oracle (Phase 90.1, D-14): the golden/plan_build family.
 *
 * Drives the real TypeScript CM half of a depot plan over a scripted Steam CM (`steamInstallCm.ts`)
 * and records every rustInvoke call it makes, in order, as a golden the Rust plan builder (90.1-12,
 * `plan.rs`) replays. The `planBuild` step is the CM half of `downloadSteamDepotsRust`
 * (`depotRust/install.ts`) up to the job, driven through the same exported pieces in the same order:
 * `assertNumericAppId`, the abort check, the `user-install` lease (`steamsvc_session_acquire`, whose
 * reply carries the licence list), the abort check, `buildDepotRefs` (`depot/plan.ts`: appinfo,
 * ownership, DLC appinfo, selection, one key per depot, all through `withPlanBuildRetry`), then
 * `getContentServerHosts` (`depot/contentServers.ts`) when a depot was kept, the abort check, and the
 * lease release. The `prescreen` step is `prescreenBridgeDepots` itself.
 *
 * Pinned here (90.1-RESEARCH Pattern 3, Pitfall 7, Headline 8): `PLAN_BUILD_MAX_ATTEMPTS` 3, the
 * 500 ms pause (recorded as the clock advance in `atMs`), fail-fast on a non-retryable EResult or a
 * timeout, the `plan-retry` lease taken and released between attempts, abort at each step and
 * during the pause, the literal EResult 40 depot skip and the all-skipped throw with eresult 40, and
 * `appinfoRank` from the raw `depotOrder`.
 *
 * Every case runs in a fresh fake HOME (D-20). Keys are synthetic. `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1`
 * records, the default compares.
 */
import {
  assertNumericAppId,
  buildDepotRefs,
  getDepotClient,
  throwIfAborted
} from 'backend/storeManagers/steam/depot/plan'
import { getContentServerHosts } from 'backend/storeManagers/steam/depot/contentServers'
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
  createUuidNamer,
  depot,
  depotOptions,
  depotWorld,
  gid,
  plainHosts,
  plainRefs,
  scriptCm,
  thrown,
  withPlanTimers,
  type CmHooks,
  type CmSpec,
  type DepotOptsInput,
  type PlanTimerOptions
} from './steamInstallCm'

const FAMILY = 'plan_build'
const MODE = steamInstallGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const PLAN_BUILD_FLOOR = 1

const APP_ID = '100'

// ---------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------

/** One Windows depot (101) on a public branch at build 9001. */
const SINGLE_DEPOT_SPEC = (): CmSpec => ({
  apps: {
    [APP_ID]: {
      appinfo: {
        common: { name: 'Oracle Game' },
        depots: {
          '101': depot(gid(101), 1010, { config: { oslist: 'windows' } }),
          branches: { public: { buildid: '9001' } }
        }
      },
      depotOrder: ['101']
    }
  },
  packages: { '1000': { appids: [100], depotids: [101] } }
})

// ---------------------------------------------------------------------------------------------
// Steps
// ---------------------------------------------------------------------------------------------

interface PlanInput {
  appId: string
  opts: DepotOptsInput
}

interface PlanRun {
  hooks?: (controller: AbortController) => CmHooks
  timers?: (controller: AbortController) => PlanTimerOptions
}

/** The CM half of `downloadSteamDepotsRust` up to the job (see the file header). */
async function stepPlanBuild(
  p: SteamInstallOracleProfile,
  spec: CmSpec,
  input: PlanInput,
  run: PlanRun = {}
): Promise<GoldenStep> {
  const controller = new AbortController()
  scriptCm(p, spec, run.hooks?.(controller))
  const world = depotWorld(p)
  const opts = depotOptions(p, world, input.opts, controller.signal)
  const result = await withPlanTimers(
    p,
    run.timers?.(controller) ?? {},
    async () => {
      let lease: Awaited<
        ReturnType<typeof world.steamUser.acquireAuthenticated>
      > | null = null
      try {
        assertNumericAppId(input.appId)
        throwIfAborted(opts.signal)
        lease = await world.steamUser.acquireAuthenticated({
          reason: opts.sessionReason ?? 'user-install',
          appName: input.appId
        })
        throwIfAborted(opts.signal)
        if (!lease.ok) {
          throw new Error(
            `downloadSteamDepots: no authenticated Steam CM connection available for appId ${input.appId} (${lease.reason})`
          )
        }
        const refs = await buildDepotRefs(input.appId, opts)
        if (!refs.depots.length) return { refs: plainRefs(refs), hosts: null }
        const hosts = await getContentServerHosts(
          getDepotClient(world.steamUser),
          Number(input.appId)
        )
        throwIfAborted(opts.signal)
        return { refs: plainRefs(refs), hosts: plainHosts(hosts) }
      } catch (err) {
        return thrown(err)
      } finally {
        if (lease?.ok) lease.release()
      }
    }
  )
  return recordStep(p, 'planBuild', input, result)
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface CaseRun {
  seed?: Partial<GoldenSeed>
  steps: GoldenStep[]
}

interface OracleCase {
  id: string
  tag: GateTag
  run(p: SteamInstallOracleProfile): Promise<CaseRun>
}

/** A case whose seed is the CM spec it ran against (`seed.stores.cm`). */
async function planCase(
  p: SteamInstallOracleProfile,
  spec: CmSpec,
  input: PlanInput,
  run?: PlanRun
): Promise<CaseRun> {
  const step = await stepPlanBuild(p, spec, input, run)
  return { seed: { stores: { cm: spec } }, steps: [step] }
}

const CASES: OracleCase[] = [
  {
    id: 'plan_build--single-depot-ok',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, SINGLE_DEPOT_SPEC(), {
        appId: APP_ID,
        opts: { os: 'windows', language: 'english' }
      })
  }
]

const CASE_IDS = CASES.map((c) => c.id)

describe('steam install oracle: plan_build', () => {
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(async (p) => {
        const name = createUuidNamer()
        const { seed, steps } = await c.run(p)
        writeOrCompareGolden(
          FAMILY,
          c.id,
          name(
            goldenCase(p, {
              family: FAMILY,
              case: c.id,
              tag: c.tag,
              seed,
              steps
            })
          ),
          MODE
        )
      })
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, PLAN_BUILD_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, PLAN_BUILD_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, PLAN_BUILD_FLOOR)
  })
})
