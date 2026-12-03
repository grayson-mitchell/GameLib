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
  prescreenBridgeDepots,
  throwIfAborted
} from 'backend/storeManagers/steam/depot/plan'
import { getContentServerHosts } from 'backend/storeManagers/steam/depot/contentServers'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
  seedFiles,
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
  eresultFailure,
  gid,
  HANG,
  NETWORK,
  plainHosts,
  plainRefs,
  scriptCm,
  STEAMAPPS,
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
export const PLAN_BUILD_FLOOR = 27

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

/** Two Windows depots (101, 102), both owned, with whatever first replies `extra` scripts. */
const TWO_DEPOT_SPEC = (extra: Partial<CmSpec> = {}): CmSpec => ({
  apps: {
    [APP_ID]: {
      appinfo: {
        common: { name: 'Oracle Game' },
        depots: {
          '101': depot(gid(101), 1010, { config: { oslist: 'windows' } }),
          '102': depot(gid(102), 1020, { config: { oslist: 'windows' } }),
          branches: { public: { buildid: '9001' } }
        }
      },
      depotOrder: ['101', '102']
    }
  },
  packages: { '1000': { appids: [100], depotids: [101, 102] } },
  ...extra
})

/** The single-depot spec with `extra` first replies merged in. */
const SINGLE = (extra: Partial<CmSpec> = {}): CmSpec => ({
  ...SINGLE_DEPOT_SPEC(),
  ...extra
})

/**
 * Depots 7, 45 and 123: a JS object enumerates them 7, 45, 123 (numeric), a string sort gives 123,
 * 45, 7, and the raw VDF order the steamcm result carries is 123, 7, 45 (Headline 8). Selection
 * follows the object order; `appinfoRank` follows the raw order.
 */
const RANK_SPEC = (): CmSpec => ({
  apps: {
    [APP_ID]: {
      appinfo: {
        common: { name: 'Oracle Game' },
        depots: {
          '123': depot(gid(123), 1230),
          '7': depot(gid(7), 70),
          '45': depot(gid(45), 450),
          branches: { public: { buildid: '9001' } }
        }
      },
      depotOrder: ['123', '7', '45']
    }
  },
  packages: { '1000': { appids: [100], depotids: [7, 45, 123] } }
})

/**
 * Base 100 lists DLC 500 (an opt-in soundtrack whose depot 501 the base app declares with
 * `optionaldlc`) beside an ordinary depot 502; the DLC app's own appinfo is a third PICS read.
 */
const OPT_IN_SPEC = (): CmSpec => ({
  apps: {
    [APP_ID]: {
      appinfo: {
        common: { name: 'Oracle Game' },
        extended: { listofdlc: '500' },
        depots: {
          '501': depot(gid(501), 5010, { config: { optionaldlc: '500' } }),
          '502': depot(gid(502), 5020),
          branches: { public: { buildid: '9001' } }
        }
      },
      depotOrder: ['501', '502']
    },
    '500': {
      appinfo: {
        common: { name: 'Soundtrack' },
        extended: { optionaldlc: '1' },
        depots: {}
      },
      depotOrder: []
    }
  },
  packages: { '1000': { appids: [100, 500], depotids: [501, 502] } }
})

/** A public build 9001 and a `beta` branch at build 9002 whose depot 101 has its own manifest. */
const BETA_SPEC = (): CmSpec => ({
  apps: {
    [APP_ID]: {
      appinfo: {
        common: { name: 'Oracle Game' },
        depots: {
          '101': {
            manifests: {
              public: { gid: gid(101), size: 1010 },
              beta: { gid: gid(1011), size: 1011 }
            }
          },
          branches: {
            public: { buildid: '9001' },
            beta: { buildid: '9002' }
          }
        }
      },
      depotOrder: ['101']
    }
  },
  packages: { '1000': { appids: [100], depotids: [101] } }
})

/** An installed ACF for app 100 whose UserConfig carries `BetaKey`, as Steam writes it. */
const acfWithBetaKey = (betaKey: string): string =>
  [
    '"AppState"',
    '{',
    '\t"appid"\t\t"100"',
    '\t"name"\t\t"Oracle Game"',
    '\t"StateFlags"\t\t"4"',
    '\t"installdir"\t\t"Oracle Game"',
    '\t"buildid"\t\t"9001"',
    '\t"UserConfig"',
    '\t{',
    '\t\t"language"\t\t"english"',
    `\t\t"BetaKey"\t\t"${betaKey}"`,
    '\t}',
    '}',
    ''
  ].join('\n')

/** The windows/english options most cases plan with. */
const WIN: DepotOptsInput = { os: 'windows', language: 'english' }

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

/**
 * `prescreenBridgeDepots` itself: its own `prescreen` lease, a Windows plan, content servers, and one
 * `depot_manifest_summary` answered by `summary` (a function of the request). Never throws.
 */
async function stepPrescreen(
  p: SteamInstallOracleProfile,
  spec: CmSpec,
  input: PlanInput,
  summary: (req: { depots: Array<{ depotId: string }> }) => unknown
): Promise<GoldenStep> {
  scriptCm(p, spec)
  p.scriptRust('depot_manifest_summary', (args: unknown[]) =>
    summary(args[0] as { depots: Array<{ depotId: string }> })
  )
  const world = depotWorld(p)
  const opts = depotOptions(p, world, input.opts)
  const result = await withPlanTimers(p, {}, () =>
    prescreenBridgeDepots(input.appId, opts)
  )
  return recordStep(p, 'prescreen', input, result)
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
  },

  // --- withPlanBuildRetry: three attempts, the 500 ms pause, a plan-retry lease between attempts

  {
    // Attempt 1 fails (a transient CM failure), attempt 2 succeeds: one plan-retry lease, one pause.
    id: 'plan_build--retry-attempt-1-fails',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, SINGLE({ appInfoReplies: [NETWORK] }), {
        appId: APP_ID,
        opts: WIN
      })
  },
  {
    // Attempts 1 and 2 fail, attempt 3 succeeds: two plan-retry leases, two pauses (atMs 1000).
    id: 'plan_build--retry-attempt-2-fails',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, SINGLE({ appInfoReplies: [NETWORK, NETWORK] }), {
        appId: APP_ID,
        opts: WIN
      })
  },
  {
    // All three attempts fail: exactly three appinfo reads, two pauses, then the last error throws.
    id: 'plan_build--retry-all-three-fail',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, SINGLE({ appInfoReplies: [NETWORK, NETWORK, NETWORK] }), {
        appId: APP_ID,
        opts: WIN
      })
  },
  {
    // The ownership read (the package PICS fetch) is retried as its own step.
    id: 'plan_build--retry-owned-sets-fails-once',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, SINGLE({ ownedReplies: [NETWORK] }), {
        appId: APP_ID,
        opts: WIN
      })
  },
  {
    // One depot's key read is retried as its own step; the next depot is not touched until it lands.
    id: 'plan_build--retry-depot-key-fails-once',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, TWO_DEPOT_SPEC({ keyReplies: { '101': [NETWORK] } }), {
        appId: APP_ID,
        opts: WIN
      })
  },
  {
    // A non-retryable EResult (15, AccessDenied) fails fast: one appinfo read, no retry lease.
    id: 'plan_build--fail-fast-non-retryable-eresult',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, SINGLE({ appInfoReplies: [eresultFailure(15)] }), {
        appId: APP_ID,
        opts: WIN
      })
  },
  {
    // A hung appinfo read times out at the 25 s PICS bound (atMs 25000) and fails fast: no retry.
    id: 'plan_build--fail-fast-timeout',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(
        p,
        SINGLE({ appInfoReplies: [HANG] }),
        { appId: APP_ID, opts: WIN },
        { timers: () => ({ fireBounds: true }) }
      )
  },

  // --- abort points (D-UAT-05): no CM call after the abort, only the lease release

  {
    // An abort that lands while the lease is being taken stops the plan before any appinfo read.
    id: 'plan_build--abort-before-product-info',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(
        p,
        SINGLE(),
        { appId: APP_ID, opts: WIN },
        { hooks: (c) => ({ onAcquire: () => c.abort() }) }
      )
  },
  {
    // An abort during depot 101's key read stops the loop before depot 102's key is asked for.
    id: 'plan_build--abort-between-depot-keys',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(
        p,
        TWO_DEPOT_SPEC(),
        { appId: APP_ID, opts: WIN },
        {
          hooks: (c) => ({
            onDepotKey: (depotId) => {
              if (depotId === '101') c.abort()
            }
          })
        }
      )
  },
  {
    // An abort during the retry pause ends the pause early (no clock advance) and no second
    // appinfo read is sent.
    id: 'plan_build--abort-during-backoff',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(
        p,
        SINGLE({ appInfoReplies: [NETWORK] }),
        { appId: APP_ID, opts: WIN },
        { timers: (c) => ({ onBackoff: () => c.abort() }) }
      )
  },

  // --- the blocked-depot skip (Pitfall 7): the literal EResult 40 only

  {
    // Depot 102's key is refused with EResult 40: it is skipped (no retry) and the plan keeps 101.
    id: 'plan_build--depot-key-blocked-40-skipped',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(
        p,
        TWO_DEPOT_SPEC({ keyReplies: { '102': [eresultFailure(40)] } }),
        { appId: APP_ID, opts: WIN }
      )
  },
  {
    // Another non-retryable EResult (15) on a depot key is not skipped: the plan fails fast with it.
    id: 'plan_build--depot-key-eresult-15-not-skipped',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(
        p,
        TWO_DEPOT_SPEC({ keyReplies: { '102': [eresultFailure(15)] } }),
        { appId: APP_ID, opts: WIN }
      )
  },
  {
    // Every selected depot refused with 40: the plan throws with eresult 40 (the depotBlocked copy)
    // and no content servers are asked for.
    id: 'plan_build--all-depots-blocked-throws-40',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(
        p,
        TWO_DEPOT_SPEC({
          keyReplies: {
            '101': [eresultFailure(40)],
            '102': [eresultFailure(40)]
          }
        }),
        { appId: APP_ID, opts: WIN }
      )
  },

  // --- ownership, selection order and opt-in retirement

  {
    // A lease with no readable licence list fails the ownership step (C1/WR-05), retried to the bound.
    id: 'plan_build--licences-unreadable',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, SINGLE({ licenses: null }), { appId: APP_ID, opts: WIN })
  },
  {
    // Owning the app but none of its depots: an empty plan, no key read and no content servers.
    id: 'plan_build--no-owned-depots',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(
        p,
        SINGLE({ packages: { '1000': { appids: [100], depotids: [] } } }),
        { appId: APP_ID, opts: WIN }
      )
  },
  {
    // Key reads follow the object order 7, 45, 123; appinfoRank follows the raw order 123, 7, 45.
    id: 'plan_build--appinfo-rank-7-45-123',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, RANK_SPEC(), {
        appId: APP_ID,
        opts: { os: 'windows', language: 'english' }
      })
  },
  {
    // The installed opt-in DLC 500 is switched off by the chosen set: its depot 501 is listed in
    // optInRetiredDepots and left out of the selection; 502 is planned.
    id: 'plan_build--opt-in-retired-depots',
    tag: 'update-badge',
    run: (p) =>
      planCase(p, OPT_IN_SPEC(), {
        appId: APP_ID,
        opts: {
          os: 'windows',
          language: 'english',
          oldGidByDepot: [
            ['501', gid(501)],
            ['502', gid(502)]
          ],
          chosenOptInDlc: []
        }
      })
  },
  {
    // The installed opt-in DLC stays enabled with no chosen set: 501 is planned beside 502.
    id: 'plan_build--opt-in-installed-kept',
    tag: 'update-badge',
    run: (p) =>
      planCase(p, OPT_IN_SPEC(), {
        appId: APP_ID,
        opts: {
          os: 'windows',
          language: 'english',
          oldGidByDepot: [
            ['501', gid(501)],
            ['502', gid(502)]
          ]
        }
      })
  },

  // --- branch, buildid and content servers

  {
    // An explicit `beta` branch: its manifest and its buildid 9002.
    id: 'plan_build--explicit-beta-branch',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, BETA_SPEC(), {
        appId: APP_ID,
        opts: { os: 'windows', language: 'english', branch: 'beta' }
      })
  },
  {
    // No explicit branch: the installed ACF's BetaKey picks `beta` (read through steamfiles, so not
    // in `rust`).
    id: 'plan_build--acf-beta-key-branch',
    tag: 'update-badge',
    run: async (p) => {
      const files = seedFiles(p, {
        [`${STEAMAPPS}/appmanifest_100.acf`]: acfWithBetaKey('beta')
      })
      const spec = BETA_SPEC()
      const step = await stepPlanBuild(p, spec, { appId: APP_ID, opts: WIN })
      return { seed: { stores: { cm: spec }, files }, steps: [step] }
    }
  },
  {
    // An empty content-server directory fails after the plan: "no content servers available".
    id: 'plan_build--content-servers-empty',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(p, SINGLE({ servers: [] }), { appId: APP_ID, opts: WIN })
  },

  // --- guards before any CM call

  {
    // assertNumericAppId rejects a non-numeric appId before any lease or CM call.
    id: 'plan_build--non-numeric-app-id-rejected',
    tag: 'refresh-during-install',
    run: (p) => planCase(p, SINGLE(), { appId: '100a', opts: WIN })
  },
  {
    // A refused lease throws the "no authenticated Steam CM connection" error; no CM call follows.
    id: 'plan_build--lease-refused',
    tag: 'refresh-during-install',
    run: (p) =>
      planCase(
        p,
        SINGLE({ acquireReplies: [{ ok: false, refusal: 'not-signed-in' }] }),
        { appId: APP_ID, opts: WIN }
      )
  },

  // --- prescreenBridgeDepots (D-51-06): never throws

  {
    // A Windows plan, then a manifest summary matching steam_api64.dll: 'x64'.
    id: 'plan_build--prescreen-ok-x64',
    tag: 'refresh-during-install',
    run: async (p) => {
      const spec = TWO_DEPOT_SPEC()
      const step = await stepPrescreen(
        p,
        spec,
        { appId: APP_ID, opts: { os: 'macos', language: 'english' } },
        (req) => ({
          depots: req.depots.map((d) => ({
            depotId: d.depotId,
            fileCount: 3,
            totalBytes: 30,
            matches: d.depotId === '101' ? ['bin\\steam_api64.dll'] : [],
            installscripts: []
          })),
          skippedDepots: []
        })
      )
      return { seed: { stores: { cm: spec } }, steps: [step] }
    }
  },
  {
    // The prescreen lease is refused: 'unknown', and no CM call or summary is sent.
    id: 'plan_build--prescreen-lease-refused',
    tag: 'refresh-during-install',
    run: async (p) => {
      const spec = SINGLE({
        acquireReplies: [{ ok: false, refusal: 'not-signed-in' }]
      })
      const step = await stepPrescreen(
        p,
        spec,
        { appId: APP_ID, opts: { os: 'macos', language: 'english' } },
        () => ({ depots: [], skippedDepots: [] })
      )
      return { seed: { stores: { cm: spec } }, steps: [step] }
    }
  },
  {
    // The manifest summary fails (every manifest refused): 'unknown'.
    id: 'plan_build--prescreen-summary-error',
    tag: 'refresh-during-install',
    run: async (p) => {
      const spec = SINGLE()
      const step = await stepPrescreen(
        p,
        spec,
        { appId: APP_ID, opts: { os: 'macos', language: 'english' } },
        () => ({
          error: {
            file: null,
            kind: 'manifest_unavailable',
            message: 'manifest refused',
            code: null,
            eresult: 40,
            httpStatus: null,
            scope: null,
            msSinceProgress: null
          }
        })
      )
      return { seed: { stores: { cm: spec } }, steps: [step] }
    }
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
