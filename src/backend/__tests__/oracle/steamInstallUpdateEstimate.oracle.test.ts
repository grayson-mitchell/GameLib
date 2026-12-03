/**
 * The Steam update-estimate oracle (Phase 90.1, D-14): the golden/update_estimate family.
 *
 * Drives the real TypeScript reads behind the update badge's size and the install dialog's opt-in
 * DLC rows over a fake HOME seeded with a bridge install (a per-game bottle and its appmanifest):
 *
 * - `resolveBridgeUpdateContext` and `estimateBridgeUpdate` (`depotRust/updateEstimate.ts`): the
 *   lease, the plan build's CM reads, the content servers and one `depot_manifest_summary`, then
 *   the estimate recorded on the owner (`steamlib_update_set_estimate`). The 60 s bound
 *   (`ESTIMATE_TIMEOUT_MS`) is driven from the fake clock.
 * - `getSteamOptInDlc` (`optInDlc.ts`): the anonymous read first, a session that is already open
 *   second (`steamsvc_session_acquire_open`, which never logs on), ownership `null` without one.
 * - `getSteamUpdateInfo` (`updateInfo.ts`): the cached state, a registered ACF unchanged versus
 *   re-detected, the estimate on a click (`computeSize`) and the free bytes beside it.
 *
 * Every key is synthetic and every job id `<UUID-n>`. Every case is tagged `update-badge` (D-12
 * item 2; the bridge half is ported in 95). `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default
 * compares.
 */
import SteamGame from 'backend/storeManagers/steam/games'
import type { ManagerDeps } from 'backend/services/types'
import {
  ESTIMATE_TIMEOUT_MS,
  estimateBridgeUpdate,
  resolveBridgeUpdateContext
} from 'backend/storeManagers/steam/depotRust/updateEstimate'
import { getSteamOptInDlc } from 'backend/storeManagers/steam/optInDlc'
import { getSteamUpdateInfo } from 'backend/storeManagers/steam/updateInfo'
import { STEAM_UPDATE_REFRESH_TIMEOUT_MS } from 'backend/storeManagers/steam/updateDetection'
import type { SteamUpdateState } from 'backend/storeManagers/steam/mirror/updateTypes'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  PINNED_NOW_MS,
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
  gid,
  scriptCm,
  STEAM_ID64,
  type CmSpec
} from './steamInstallCm'
import {
  bridgeInstall,
  bridgeSteamapps,
  hang,
  libraryEntry,
  nativeAcf,
  picsBranches,
  updateWorld,
  withBounds,
  type OwnerPrior,
  type UpdateWorld,
  type UpdateWorldOpts
} from './steamInstallUpdateWorld'

const FAMILY = 'update_estimate'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
export const UPDATE_ESTIMATE_FLOOR = 22

const BRIDGE = '440'
const REG = '730'
const DLC = '4401'

type CaseResult = { seed?: Partial<GoldenSeed>; steps: GoldenStep[] }

interface OracleCase {
  id: string
  tag: GateTag
  run(p: SteamInstallOracleProfile): Promise<CaseResult>
}

// ---------------------------------------------------------------------------------------------
// The bridge install and the CM
// ---------------------------------------------------------------------------------------------

/** The installed manifest gids, as the ACF holds them (exact strings above 2^53). */
const OLD_441 = '7234567890123456789'
const OLD_442 = '7234567890123456790'
const OLD_DLC = '7234567890123456791'

/** The bridge install at build 100 with depots 441 and 442 (and the opt-in DLC depot when asked). */
const bridgeFiles = (withDlc = false, extra: Record<string, unknown> = {}) =>
  bridgeInstall({
    appId: BRIDGE,
    buildid: '100',
    installdir: 'Oracle Bridge Game',
    depots: [
      { id: '441', manifest: OLD_441, size: '1048576' },
      { id: '442', manifest: OLD_442, size: '2097152' },
      ...(withDlc ? [{ id: '4411', manifest: OLD_DLC, size: '1000' }] : [])
    ],
    ...extra
  })

/** The base app's appinfo: two Windows depots, one opt-in DLC depot, build 200 on public. */
const baseAppinfo = (newDepot = false): Record<string, unknown> => ({
  common: { name: 'Oracle Bridge Game' },
  config: { installdir: 'Oracle Bridge Game' },
  extended: { listofdlc: DLC },
  depots: {
    '441': depot(gid(441), 1048576, { config: { oslist: 'windows' } }),
    '442': depot(gid(442), 2097152, { config: { oslist: 'windows' } }),
    ...(newDepot
      ? { '443': depot(gid(443), 4096, { config: { oslist: 'windows' } }) }
      : {}),
    '4411': depot(gid(4411), 1000, {
      dlcappid: DLC,
      config: { oslist: 'windows', optionaldlc: DLC }
    }),
    branches: { public: { buildid: '200' } }
  }
})

const dlcAppinfo = (): Record<string, unknown> => ({
  common: { name: 'Oracle Soundtrack' },
  extended: { optionaldlc: '1' }
})

/** What the signed-in CM knows: the base app, its DLC and the package that grants them. */
const cmSpec = (newDepot = false, extra: Partial<CmSpec> = {}): CmSpec => ({
  apps: {
    [BRIDGE]: { appinfo: baseAppinfo(newDepot) },
    [DLC]: { appinfo: dlcAppinfo() }
  },
  packages: {
    '1000': {
      appids: [440, 4401],
      depotids: [441, 442, 443, 4411]
    }
  },
  ...extra
})

/** The anonymous PICS answer for the asked ids (the base app may come back public-only). */
const anonApps =
  (base: 'full' | 'public-only' | 'none') =>
  (args: unknown[]): unknown => {
    const { apps } = args[0] as { apps: number[] }
    const out: Record<string, unknown> = {}
    for (const id of apps) {
      if (String(id) === BRIDGE) {
        if (base === 'full') out[BRIDGE] = { appinfo: baseAppinfo() }
        if (base === 'public-only') {
          out[BRIDGE] = { appinfo: {}, missingToken: true }
        }
      } else if (String(id) === DLC) {
        out[DLC] = { appinfo: dlcAppinfo() }
      }
    }
    return {
      ok: true,
      result: { apps: out, packages: {}, unknownApps: [], unknownPackages: [] }
    }
  }

/** One depot summary with (or without) a delta estimate. */
const summary = (
  depotId: string,
  totalBytes: number,
  delta?: {
    oldManifestAvailable: boolean
    changedBytes: number
    maxDownloadBytes: number
  }
) => ({
  depotId,
  fileCount: 3,
  totalBytes,
  matches: [],
  installscripts: [],
  ...(delta ? { delta: { ...delta, changedFiles: 2, removedFiles: 0 } } : {})
})

// ---------------------------------------------------------------------------------------------
// The 60 s estimate bound, driven from the fake clock
// ---------------------------------------------------------------------------------------------

interface EstimateBound {
  /** The bound the code asked for. */
  askedMs: number | null
  /** Fires the bound: the clock moves by it and the signal aborts with a TimeoutError. */
  fire(): void
}

/**
 * Replaces `AbortSignal.timeout` with a signal the case controls, so no real 60 s timer runs and a
 * hung summary times out at the bound the code asked for.
 */
function controlEstimateBound(p: SteamInstallOracleProfile): EstimateBound {
  const ctl = new AbortController()
  const bound: EstimateBound = {
    askedMs: null,
    fire: () => {
      p.advance(bound.askedMs ?? ESTIMATE_TIMEOUT_MS)
      ctl.abort(
        new DOMException(
          'The operation was aborted due to timeout',
          'TimeoutError'
        )
      )
    }
  }
  jest.spyOn(AbortSignal, 'timeout').mockImplementation((ms: number) => {
    bound.askedMs = ms
    return ctl.signal
  })
  return bound
}

// ---------------------------------------------------------------------------------------------
// The case world
// ---------------------------------------------------------------------------------------------

interface EstimateOpts extends Partial<UpdateWorldOpts> {
  cm?: CmSpec
  /** The `depot_manifest_summary` reply, or `'hang'` (the bound fires). */
  summaryReply?: unknown
  /** The `steamsvc_session_acquire_open` reply (default: no session is open). */
  openSession?: unknown
}

const NO_OPEN_SESSION = { ok: false, refusal: 'not-signed-in' }
const OPEN_SESSION = {
  ok: true,
  leaseId: 7,
  steamId: STEAM_ID64,
  licenses: [{ package_id: 1000 }]
}

function estimateWorld(
  p: SteamInstallOracleProfile,
  opts: EstimateOpts
): { w: UpdateWorld; bound: EstimateBound; game: () => SteamGame } {
  const w = updateWorld(p, {
    library: opts.library ?? [BRIDGE],
    files: opts.files ?? bridgeFiles(),
    ...(opts.priors ? { priors: opts.priors } : {}),
    ...(opts.anonPics !== undefined ? { anonPics: opts.anonPics } : {}),
    ...(opts.steamPids !== undefined ? { steamPids: opts.steamPids } : {})
  })
  scriptCm(p, opts.cm ?? cmSpec())
  p.scriptRust(
    'steamsvc_session_acquire_open',
    opts.openSession ?? NO_OPEN_SESSION
  )
  const bound = controlEstimateBound(p)
  if (opts.summaryReply !== undefined) {
    p.scriptRust('depot_manifest_summary', () => {
      if (opts.summaryReply !== 'hang') return opts.summaryReply
      setImmediate(() => bound.fire())
      return hang()
    })
  }
  return {
    w,
    bound,
    game: () => new SteamGame(BRIDGE, w.deps as unknown as ManagerDeps)
  }
}

/** A bridge update context as a golden holds it (the gid Map as pairs, in Map order). */
const plainContext = (ctx: unknown): unknown => {
  if (!ctx || typeof ctx !== 'object' || 'error' in ctx) return ctx
  const c = ctx as { oldGidByDepot: Map<string, string> }
  return { ...c, oldGidByDepot: [...c.oldGidByDepot.entries()] }
}

const mirrorState = (w: UpdateWorld, appId: string): unknown =>
  (
    w.deps.steamSession as {
      libraryState: { library: { updateState(id: string): unknown } }
    }
  ).libraryState.library.updateState(appId) ?? null

function contextCase(
  id: string,
  opts: EstimateOpts & { appId?: string }
): OracleCase {
  return {
    id,
    tag: 'update-badge',
    run: async (p) => {
      const { w } = estimateWorld(p, opts)
      const appId = opts.appId ?? BRIDGE
      const ctx = await resolveBridgeUpdateContext(
        new SteamGame(appId, w.deps as unknown as ManagerDeps)
      )
      return {
        seed: w.seed,
        steps: [
          recordStep(
            p,
            'resolveBridgeUpdateContext',
            { appId },
            plainContext(ctx)
          )
        ]
      }
    }
  }
}

function estimateCase(id: string, opts: EstimateOpts): OracleCase {
  return {
    id,
    tag: 'update-badge',
    run: async (p) => {
      const { w, bound, game } = estimateWorld(p, {
        priors: {
          [BRIDGE]: stalePrior('bridge', '100', '200')
        },
        ...opts
      })
      const result = await estimateBridgeUpdate(game(), {})
      return {
        seed: w.seed,
        steps: [
          recordStep(
            p,
            'estimateBridgeUpdate',
            { appId: BRIDGE, opts: {}, timeoutMs: bound.askedMs },
            { result, mirror: mirrorState(w, BRIDGE) }
          )
        ]
      }
    }
  }
}

function optInCase(
  id: string,
  opts: EstimateOpts & { windowsBuild?: boolean }
): OracleCase {
  return {
    id,
    tag: 'update-badge',
    run: async (p) => {
      const { w } = estimateWorld(p, opts)
      const input = {
        appId: BRIDGE,
        opts:
          opts.windowsBuild === undefined
            ? {}
            : { windowsBuild: opts.windowsBuild }
      }
      const result = await getSteamOptInDlc(
        w.deps as unknown as ManagerDeps,
        input.appId,
        input.opts
      )
      return {
        seed: w.seed,
        steps: [recordStep(p, 'getSteamOptInDlc', input, result)]
      }
    }
  }
}

function infoCase(
  id: string,
  opts: EstimateOpts & { appId?: string; computeSize?: boolean }
): OracleCase {
  return {
    id,
    tag: 'update-badge',
    run: async (p) => {
      const { w } = estimateWorld(p, opts)
      const appId = opts.appId ?? BRIDGE
      const callOpts =
        opts.computeSize === undefined ? {} : { computeSize: opts.computeSize }
      const result = await withBounds(
        p,
        [STEAM_UPDATE_REFRESH_TIMEOUT_MS],
        () =>
          getSteamUpdateInfo(w.deps as unknown as ManagerDeps, appId, callOpts)
      )
      return {
        seed: w.seed,
        steps: [
          recordStep(
            p,
            'getSteamUpdateInfo',
            { appId, opts: callOpts, steamPids: w.probes.steamPids },
            { result, mirror: mirrorState(w, appId) }
          )
        ]
      }
    }
  }
}

/** An owner state for the app, checked a minute before the pinned now. */
function stalePrior(
  kind: SteamUpdateState['kind'],
  installed: string,
  target: string,
  extra: Partial<SteamUpdateState> = {}
): OwnerPrior {
  const appId = kind === 'bridge' ? BRIDGE : REG
  return {
    state: {
      appId,
      kind,
      state: target === installed ? 'current' : 'stale',
      installedBuild: installed,
      targetBuild: target,
      branch: 'public',
      checkedAt: PINNED_NOW_MS - 60_000,
      ...extra
    },
    picsAt: PINNED_NOW_MS - 60_000
  }
}

const DELTAS_OK = {
  depots: [
    summary('441', 1048576, {
      oldManifestAvailable: true,
      changedBytes: 524288,
      maxDownloadBytes: 262144
    }),
    summary('442', 2097152, {
      oldManifestAvailable: true,
      changedBytes: 1048576,
      maxDownloadBytes: 786432
    })
  ],
  skippedDepots: []
}

const CACHED_ESTIMATE = {
  targetBuild: '200',
  downloadBytes: 1048576,
  peakBytes: 1572864,
  oldManifestAvailable: true,
  computedAt: PINNED_NOW_MS - 30_000
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

const CASES: readonly OracleCase[] = [
  // ── resolveBridgeUpdateContext ──────────────────────────────────────────────────────────────
  contextCase('update_estimate--context-bridge', {
    files: bridgeFiles(false, { betaKey: 'beta' })
  }),
  contextCase('update_estimate--context-registered-has-none', {
    appId: REG,
    library: [REG],
    files: nativeAcf({ appId: REG, buildid: '100' })
  }),
  contextCase('update_estimate--context-manifest-unreadable', {
    files: {
      ...bridgeFiles(),
      [`${bridgeSteamapps(BRIDGE)}/appmanifest_${BRIDGE}.acf`]: '\u0000{{{'
    }
  }),

  // ── estimateBridgeUpdate ────────────────────────────────────────────────────────────────────
  estimateCase('update_estimate--estimate-ok', { summaryReply: DELTAS_OK }),
  estimateCase('update_estimate--estimate-old-manifest-missing-and-new-depot', {
    cm: cmSpec(true),
    summaryReply: {
      depots: [
        summary('441', 1048576, {
          oldManifestAvailable: false,
          changedBytes: 524288,
          maxDownloadBytes: 1048576
        }),
        summary('442', 2097152, {
          oldManifestAvailable: true,
          changedBytes: 1048576,
          maxDownloadBytes: 786432
        }),
        summary('443', 4096)
      ],
      skippedDepots: []
    }
  }),
  estimateCase('update_estimate--estimate-opt-in-dlc-installed', {
    // The installed opt-in DLC depot stays selected, so its summary is asked for too.
    files: bridgeFiles(true),
    summaryReply: {
      depots: [
        ...DELTAS_OK.depots,
        summary('4411', 1000, {
          oldManifestAvailable: true,
          changedBytes: 0,
          maxDownloadBytes: 0
        })
      ],
      skippedDepots: []
    }
  }),
  estimateCase('update_estimate--estimate-timeout', {
    summaryReply: 'hang'
  }),
  estimateCase('update_estimate--estimate-summary-error', {
    summaryReply: {
      error: {
        file: null,
        kind: 'network',
        message: 'manifest fetch failed: connection reset',
        code: null,
        eresult: null,
        httpStatus: null,
        scope: null,
        msSinceProgress: null
      }
    }
  }),
  estimateCase('update_estimate--estimate-sign-in-unavailable', {
    cm: cmSpec(false, {
      acquireReplies: [{ ok: false, refusal: 'not-signed-in' }]
    })
  }),
  estimateCase('update_estimate--estimate-no-bridge-install', {
    library: [BRIDGE],
    files: {}
  }),

  // ── getSteamOptInDlc ────────────────────────────────────────────────────────────────────────
  optInCase('update_estimate--opt-in-anonymous-no-session', {
    // The anonymous read answers; no session is open, so ownership is unknown (null).
    files: bridgeFiles(true),
    anonPics: anonApps('full')
  }),
  optInCase('update_estimate--opt-in-open-session-second', {
    // A public-only anonymous answer: the session that is already open reads the app and owns it.
    files: bridgeFiles(false),
    anonPics: anonApps('public-only'),
    openSession: OPEN_SESSION
  }),
  optInCase('update_estimate--opt-in-anonymous-with-open-session', {
    // The anonymous answer is used; the open session only reads the licence list.
    files: bridgeFiles(false),
    anonPics: anonApps('full'),
    openSession: OPEN_SESSION
  }),
  optInCase('update_estimate--opt-in-windows-build-not-installed', {
    library: [[BRIDGE, libraryEntry(BRIDGE, {}, false)]],
    files: {},
    anonPics: anonApps('full'),
    windowsBuild: true
  }),
  optInCase('update_estimate--opt-in-public-only-no-session', {
    files: bridgeFiles(false),
    anonPics: anonApps('public-only')
  }),
  optInCase('update_estimate--opt-in-anonymous-fails-no-session', {
    files: bridgeFiles(false),
    anonPics: { ok: false, kind: 'network' }
  }),

  // ── getSteamUpdateInfo ──────────────────────────────────────────────────────────────────────
  infoCase('update_estimate--info-cached-bridge-with-estimate', {
    // The cached estimate is the badge's size while its target build is the state's.
    priors: {
      [BRIDGE]: stalePrior('bridge', '100', '200', {
        estimate: CACHED_ESTIMATE
      })
    }
  }),
  infoCase('update_estimate--info-nothing-cached-detects', {
    anonPics: picsBranches({ [BRIDGE]: { public: { buildid: '200' } } })
  }),
  infoCase('update_estimate--info-registered-acf-unchanged', {
    appId: REG,
    library: [REG],
    files: nativeAcf({ appId: REG, buildid: '100' }),
    priors: { [REG]: stalePrior('registered', '100', '200') }
  }),
  infoCase('update_estimate--info-registered-acf-changed-redetects', {
    // Steam finished the update: the ACF build moved, so the cached state is re-detected.
    appId: REG,
    library: [REG],
    files: nativeAcf({ appId: REG, buildid: '200' }),
    priors: { [REG]: stalePrior('registered', '100', '200') }
  }),
  infoCase('update_estimate--info-compute-size-on-click', {
    // The click: one estimate (the lease and the summary) and the free bytes of the bottle's disk.
    priors: { [BRIDGE]: stalePrior('bridge', '100', '200') },
    summaryReply: DELTAS_OK,
    computeSize: true
  }),
  infoCase('update_estimate--info-compute-size-error', {
    priors: { [BRIDGE]: stalePrior('bridge', '100', '200') },
    cm: cmSpec(false, {
      acquireReplies: [{ ok: false, refusal: 'not-signed-in' }]
    }),
    computeSize: true
  })
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam install oracle: ${FAMILY}`, () => {
  const retired = retiredCases(FAMILY, [], MODE)

  afterEach(() => {
    jest.restoreAllMocks()
  })

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(async (p) => {
        const name = createUuidNamer()
        const { seed, steps } = await c.run(p)
        const golden = name(
          goldenCase(p, { family: FAMILY, case: c.id, tag: c.tag, seed, steps })
        )
        writeOrCompareGolden(FAMILY, c.id, golden, MODE)
        if (c.id.includes('--opt-in-')) {
          // The opt-in read never logs on (T-90.1-18): only a session already open is reused.
          for (const step of golden.steps) {
            for (const call of step.rust) {
              expect(call.channel).not.toBe('steamsvc_session_acquire')
            }
          }
        }
      })
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UPDATE_ESTIMATE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UPDATE_ESTIMATE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UPDATE_ESTIMATE_FLOOR)
  })
})
