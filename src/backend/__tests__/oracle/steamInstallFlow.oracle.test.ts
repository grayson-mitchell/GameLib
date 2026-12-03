/**
 * The Steam install flow oracle (Phase 90.1, D-14): the golden/install_flow family.
 *
 * golden/install_flow records the native install terminal and the steam://install hand-off from the
 * TypeScript, before the Rust `install.rs` port (90.1-15) replaces them:
 *  - op `install`: `installDepotDownload` (`gameInstallDepot.ts`), which runs
 *    `runNativeDepotDownload` and `runNativeDepotDownloadLeased`: the client-ready gate, the
 *    `user-install` lease, the target, the `installedAtStart` read, the awaited `steamlib_resume`
 *    markStarted (the crash breadcrumb, before the download starts: Pitfall 3), the plan, the job,
 *    the outcome, the breadcrumb clear or incomplete mark, and the `handoff` value the native route
 *    hands the adoption tail (D-12 item 4). The input is the Rust op's: `{ appId, os,
 *    targetSteamappsDirOverride, pollerSource, installArgs }`; the result is `{ result, handoff? }`
 *    (no handoff when `pollerSource` is set: the poll is started instead).
 *  - op `installConcurrent`: the T-23-12 join and the T-23-15 teardown-then-restart, two calls on
 *    one appId (Pitfall 4).
 *  - op `handoffInstall`: the `steam://install` branch of `gameInstall.ts` `install()`: the
 *    client-ready gate, the experimental InstallApp route, the open and the poll start. Input
 *    `{ appId, experimentalInstallApp }`, result `{ result }`.
 *
 * The adoption tail of `runNativeDepotDownload` (the Steam pid probe, InstallApp adoption, the
 * pending-adoption record, the handoff poll start) is NOT recorded: it stays TS in the route shell
 * (user ruling 1). The case stops it at its first step: `probeSteamPid` answers a pid, the tail's
 * `readAcfSnapshot` hands over the manifest path and answers no snapshot, and the tail's Rust calls
 * go to a side recorder instead of the golden. The handoff value is read from what the tail was given
 * (`readAcfSnapshot`'s path, the poll start's `skippedDepots`), so it is the TS's own value.
 *
 * The prelude of `install()` before the hand-off branch (the auth trigger, the stale verdict clear,
 * the resume check, routing) is not part of `handoff_install` either: its Rust calls go to the same
 * side recorder until the hand-off's first call, `steamsvc_ensure_client_ready`.
 *
 * Every case drives the real SteamGame over test deps: the session shim and install runtime over the
 * scripted seam (`steamInstallCm.ts`), the real abort registry and in-flight map (its
 * `steamlib_session_native` pushes are recorded, as production sends them), and a scripted library
 * owner for `steamlib_resume`. Every case runs in a fresh fake HOME (D-20); every key is synthetic and
 * every job id records as `<UUID-n>`. `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default
 * compares.
 */
import type { InstallArgs } from 'common/types'
import type { InstallResult } from 'common/types/game_manager'
import SteamGame from 'backend/storeManagers/steam/games'
import { installDepotDownload } from 'backend/storeManagers/steam/gameInstallDepot'
import { install as steamInstall } from 'backend/storeManagers/steam/gameInstall'
import { getBottleSteamappsDir } from 'backend/storeManagers/steam/bottle'
import type { RustOutcome } from 'backend/storeManagers/steam/depotRust/types'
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
  gid,
  thrown,
  withPlanTimers,
  type CmSpec
} from './steamInstallCm'
import {
  abs,
  ACF_PATH,
  acf,
  anonPics,
  APP_ID,
  appSpec,
  flowWorld,
  HELPER,
  outcome,
  STEAM_ROOT,
  type FlowCtx,
  type FlowOpts,
  type FlowWorld
} from './steamInstallFlowWorld'

const MODE = steamInstallGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const INSTALL_FLOW_FLOOR = 30

const FAMILY = 'install_flow'

/**
 * Base 100 lists DLC 500 (an opt-in soundtrack whose depot 501 the base app declares with
 * `optionaldlc`) beside an ordinary depot 502 (the golden/plan_build opt-in spec).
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

// ---------------------------------------------------------------------------------------------
// Steps
// ---------------------------------------------------------------------------------------------

/** The `install` op's input, as the Rust op takes it. A string path is `<HOME>`-relative. */
interface InstallInput {
  appId?: string
  os: string
  targetSteamappsDirOverride?:
    | string
    | ((p: SteamInstallOracleProfile) => string)
    | null
  pollerSource?: 'bottle' | 'bridge' | null
  installArgs?: Partial<InstallArgs> & { steamOptInDlc?: string[] }
}

interface RealInstallInput {
  appId: string
  os: string
  targetSteamappsDirOverride: string | null
  pollerSource: 'bottle' | 'bridge' | null
  installArgs: InstallArgs
}

function realInput(
  p: SteamInstallOracleProfile,
  input: InstallInput
): RealInstallInput {
  const override = input.targetSteamappsDirOverride
  return {
    appId: input.appId ?? APP_ID,
    os: input.os,
    targetSteamappsDirOverride:
      override == null
        ? null
        : typeof override === 'function'
          ? override(p)
          : abs(p, override),
    pollerSource: input.pollerSource ?? null,
    installArgs: {
      path: abs(p, STEAM_ROOT),
      platformToInstall: 'Mac',
      ...(input.installArgs ?? {})
    } as InstallArgs
  }
}

/** One `installDepotDownload` call as the route shell, the bottle and the bridge make it. */
function callInstall(
  game: SteamGame,
  real: RealInstallInput
): Promise<InstallResult> {
  return installDepotDownload(game, real.installArgs, {
    os: real.os,
    ...(real.targetSteamappsDirOverride !== null
      ? { targetSteamappsDirOverride: real.targetSteamappsDirOverride }
      : {}),
    ...(real.pollerSource !== null ? { pollerSource: real.pollerSource } : {})
  })
}

/**
 * The handoff the native route hands the adoption tail, read from what the tail was given. The tail
 * itself is checked, not recorded: with InstallApp off and no snapshot it starts the handoff poll and
 * nothing else.
 */
function handoffOf(w: FlowWorld): Record<string, unknown> | null {
  if (w.tail.manifestPath === null) return null
  expect(w.side.map((c) => c.channel)).toEqual(['steampoll_install_start'])
  expect(w.tail.pollOptions).toMatchObject({ isNativeHandoff: true })
  const options = w.tail.pollOptions as { skippedDepots?: unknown } | null
  return {
    manifestPath: w.tail.manifestPath,
    skippedDepots: options?.skippedDepots ?? null
  }
}

/** Lets the fire-and-forget releases and pushes a run sent land in its step. */
const settleSends = (): Promise<void> => new Promise((r) => setImmediate(r))

/** Runs one native install of app 100 (or `input.appId`) through `installDepotDownload`. */
async function stepInstall(
  p: SteamInstallOracleProfile,
  w: FlowWorld,
  input: InstallInput
): Promise<GoldenStep> {
  const real = realInput(p, input)
  const game =
    real.appId === APP_ID ? w.game : new SteamGame(real.appId, w.deps)
  const result = await withPlanTimers(p, {}, async () => {
    try {
      return await callInstall(game, real)
    } catch (err) {
      return thrown(err)
    }
  })
  await settleSends()
  const handoff = handoffOf(w)
  return recordStep(p, 'install', real, {
    result,
    ...(handoff ? { handoff } : {})
  })
}

/**
 * Two install calls on app 100 (Pitfall 4). `join`: the second starts while the first's job runs and
 * joins it (T-23-12). `teardown`: the job stops the first run (`SteamGame.stop()`), then the second
 * starts; it waits out the first's teardown and runs fresh (T-23-15). The job calls `startSecond`.
 */
async function stepConcurrent(
  p: SteamInstallOracleProfile,
  w: FlowWorld,
  input: InstallInput,
  second: 'during-job' | 'after-stop-during-job'
): Promise<GoldenStep> {
  const real = realInput(p, input)
  const started: { run: Promise<InstallResult> | null } = { run: null }
  w.second.start = () => {
    started.run = callInstall(w.game, real)
  }
  const results = await withPlanTimers(p, {}, async () => {
    const first = await callInstall(w.game, real)
    if (!started.run) throw new Error('the second call never started')
    return [first, await started.run]
  })
  await settleSends()
  const handoff = handoffOf(w)
  return recordStep(
    p,
    'installConcurrent',
    { calls: [real, real], second },
    { results, ...(handoff ? { handoff } : {}) }
  )
}

/** The `steam://install` hand-off branch of `install()` (native install off). */
async function stepHandoff(
  p: SteamInstallOracleProfile,
  w: FlowWorld,
  input: { appId?: string; experimentalInstallApp: boolean }
): Promise<GoldenStep> {
  const appId = input.appId ?? APP_ID
  const game = appId === APP_ID ? w.game : new SteamGame(appId, w.deps)
  let result: unknown
  try {
    result = await steamInstall(game, {
      platformToInstall: 'Mac'
    } as InstallArgs)
  } catch (err) {
    result = thrown(err)
  }
  await settleSends()
  return recordStep(
    p,
    'handoffInstall',
    { appId, experimentalInstallApp: input.experimentalInstallApp },
    { result }
  )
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

/** A one-step native install case over `opts`. */
const installCase = (
  id: string,
  tag: GateTag,
  input: InstallInput,
  opts: FlowOpts = {}
): OracleCase => ({
  id,
  tag,
  run: async (p) => {
    const w = flowWorld(p, opts)
    const step = await stepInstall(p, w, input)
    return { seed: w.seed, steps: [step] }
  }
})

/** A two-call single-flight case. */
const concurrentCase = (
  id: string,
  second: 'during-job' | 'after-stop-during-job',
  opts: FlowOpts
): OracleCase => ({
  id,
  tag: 'refresh-during-install',
  run: async (p) => {
    const w = flowWorld(p, opts)
    const step = await stepConcurrent(p, w, MAC, second)
    return { seed: w.seed, steps: [step] }
  }
})

/** The metadata a mac-native, 64-bit app 100 carries (not bottle-eligible: the hand-off route). */
const MAC_NATIVE_METADATA = {
  platformsCaptured: true,
  is_mac_native: true,
  is_windows_native: true,
  mac_arch: '64'
}

/** A hand-off route case: native install off, the experimental InstallApp setting as given. */
const handoffCase = (
  id: string,
  input: { appId?: string; experimentalInstallApp: boolean },
  opts: FlowOpts = {}
): OracleCase => ({
  id,
  tag: 'mac-steam-managed',
  run: async (p) => {
    const w = flowWorld(p, {
      ...opts,
      prelude: true,
      metadata: MAC_NATIVE_METADATA,
      settings: {
        enableSteamNativeInstall: false,
        steamExperimentalInstallApp: input.experimentalInstallApp,
        ...(opts.settings ?? {})
      }
    })
    const step = await stepHandoff(p, w, input)
    return { seed: w.seed, steps: [step] }
  }
})

const MAC: InstallInput = { os: 'macos' }
const WIN: InstallInput = { os: 'windows' }

/** Stops the run from inside a scripted reply, after the in-flight entry is registered. */
const stopThen =
  (reply: unknown) =>
  async (ctx: FlowCtx): Promise<unknown> => {
    await Promise.resolve()
    await ctx.stop()
    return reply
  }

/** The bridge helper's last stdout line. */
const helperLine = (value: Record<string, unknown>): unknown => ({
  stdout: `${JSON.stringify(value)}\n`,
  stderr: '',
  code: 0
})

const HELPER_FILE = { [HELPER]: '#!/bin/sh\n# oracle stand-in, never run\n' }

const REFUSALS = [
  'shutting-down',
  'not-signed-in',
  'token-unreadable',
  'token-absent',
  'logon-rejected',
  'client-not-ready'
] as const

const CASES: OracleCase[] = [
  // The tracer: client ready, lease, target from the seeded library and the anonymous PICS
  // installdir, installedAtStart false, the awaited markStarted, the plan, the job done, the clear,
  // and the handoff value the native route hands the adoption tail.
  installCase('install_flow--native-ok-handoff', 'mac-steam-managed', MAC),

  // --- the client-ready gate: a deferral is done + deferredToSetup with no lease; a reported error
  // (the non-numeric appId, T-21-05) and an unusable reply stay errors

  installCase('install_flow--gate-needs-install-deferred', 'none', MAC, {
    clientReady: { ready: false, status: 'needs-install' }
  }),
  installCase('install_flow--gate-needs-launch-deferred', 'none', MAC, {
    clientReady: { ready: false, status: 'needs-launch' }
  }),
  installCase(
    'install_flow--gate-non-numeric-appid',
    'none',
    { ...MAC, appId: 'abc' },
    {
      clientReady: {
        ready: false,
        status: 'needs-install',
        error: 'Invalid appId: "abc"'
      }
    }
  ),
  installCase('install_flow--gate-unusable-reply', 'none', MAC, {
    clientReady: { ready: 'yes' }
  }),

  // --- each lease refusal word: the fixed not-signed-in copy, no target, no breadcrumb

  ...REFUSALS.map((word) =>
    installCase(
      `install_flow--lease-refused-${word}`,
      'refresh-during-install',
      MAC,
      { cm: appSpec({ acquireReplies: [{ ok: false, refusal: word }] }) }
    )
  ),

  // --- single-flight (Pitfall 4): one job for a join, two for a teardown then restart

  concurrentCase('install_flow--join-live-run', 'during-job', {
    job: (job, ctx, n) => {
      if (n === 1) ctx.startSecond()
      return outcome(job.jobId, 'completed')
    }
  }),
  concurrentCase(
    'install_flow--teardown-then-restart',
    'after-stop-during-job',
    {
      job: async (job, ctx, n) => {
        if (n === 1) {
          await ctx.stop()
          ctx.startSecond()
          return outcome(job.jobId, 'cancelled')
        }
        return outcome(job.jobId, 'completed')
      }
    }
  ),

  // --- aborts before the download (D-UAT-05): no breadcrumb, no job

  installCase(
    'install_flow--abort-during-client-gate',
    'refresh-during-install',
    MAC,
    { clientReady: stopThen({ ready: true }) }
  ),
  installCase(
    'install_flow--abort-during-target-resolve',
    'refresh-during-install',
    MAC,
    { anonPics: stopThen(anonPics('Oracle Game')) }
  ),

  // --- the installdir: an unsafe PICS value is a classified security abort (T-37-01); none at all
  // falls back to app_<id> and flags it

  installCase(
    'install_flow--unsafe-pics-installdir',
    'refresh-during-install',
    MAC,
    { anonPics: anonPics('../../escape') }
  ),
  installCase(
    'install_flow--installdir-fallback',
    'refresh-during-install',
    MAC,
    {
      anonPics: anonPics(null),
      acquireOpen: { ok: false, refusal: 'not-signed-in' }
    }
  ),

  // --- installedAtStart (the breadcrumb cancel-delete reads): a full install, and a manifest that
  // does not parse (WR-07: counts as installed)

  installCase('install_flow--installed-at-start', 'crash-boot-reconcile', MAC, {
    files: { [ACF_PATH]: acf('4') }
  }),
  installCase(
    'install_flow--installed-at-start-unparseable',
    'crash-boot-reconcile',
    MAC,
    // Not VDF at all: no AppState block and an unbalanced brace (the steamfiles reader and the
    // gamelib-steamfiles crate both answer exists, not parsed).
    { files: { [ACF_PATH]: '}{ not an appmanifest\n' } }
  ),

  // --- the outcome: a cancel marks the entry incomplete (D-UAT-09); an error carries the
  // classifier's copy and errorAction untouched

  installCase(
    'install_flow--cancel-marks-incomplete',
    'crash-boot-reconcile',
    MAC,
    {
      job: async (job, ctx) => {
        await ctx.stop()
        return outcome(job.jobId, 'cancelled')
      }
    }
  ),
  installCase('install_flow--error-classified', 'refresh-during-install', MAC, {
    job: (job) =>
      outcome(job.jobId, 'error', {
        failures: [
          {
            file: 'bin/game',
            kind: 'disk_full',
            message: 'ENOSPC: no space left on device',
            code: null,
            eresult: null,
            httpStatus: null,
            scope: null,
            msSinceProgress: null
          } as RustOutcome['failures'][number]
        ]
      })
  }),

  // --- opt-in DLC (quick 261122-rgi): the digit-only chosen ids reach the plan

  installCase(
    'install_flow--opt-in-dlc-chosen',
    'refresh-during-install',
    { ...MAC, installArgs: { steamOptInDlc: ['500', 'x5'] } },
    { cm: OPT_IN_SPEC() }
  ),

  // --- the bottle and bridge targets: the poll starts with its source, no handoff

  installCase(
    'install_flow--bottle-target',
    'refresh-during-install',
    {
      ...WIN,
      targetSteamappsDirOverride: (p) =>
        getBottleSteamappsDir({ userHome: p.home }, 'GameLibSteam'),
      pollerSource: 'bottle'
    },
    { cm: appSpec({}, 'windows') }
  ),
  installCase(
    'install_flow--bridge-target',
    'refresh-during-install',
    {
      ...WIN,
      targetSteamappsDirOverride: (p) =>
        getBottleSteamappsDir(
          { userHome: p.home },
          `GameLibSteamBridge-${APP_ID}`
        ),
      pollerSource: 'bridge'
    },
    { cm: appSpec({}, 'windows') }
  ),

  // --- the steam://install hand-off route (native install off)

  handoffCase(
    'install_flow--handoff-client-not-ready',
    { experimentalInstallApp: false },
    { clientReady: { ready: false, status: 'needs-launch' } }
  ),
  handoffCase('install_flow--handoff-open-and-poll', {
    experimentalInstallApp: false
  }),
  handoffCase('install_flow--handoff-non-numeric-appid', {
    appId: 'abc',
    experimentalInstallApp: false
  }),
  handoffCase(
    'install_flow--handoff-installapp-ok',
    { experimentalInstallApp: true },
    {
      files: HELPER_FILE,
      spawns: [helperLine({ result: 'ok', folderIndex: 0 })]
    }
  ),
  handoffCase(
    'install_flow--handoff-installapp-error',
    { experimentalInstallApp: true },
    {
      files: HELPER_FILE,
      spawns: [helperLine({ result: 'error', eAppUpdateError: 8 })]
    }
  ),
  handoffCase(
    'install_flow--handoff-installapp-unavailable',
    { experimentalInstallApp: true },
    {
      files: HELPER_FILE,
      spawns: [helperLine({ result: 'unavailable', reason: 'not-signed-in' })]
    }
  )
]

// ---------------------------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------------------------

afterEach(() => {
  jest.restoreAllMocks()
})

describe(`steam install oracle: ${FAMILY}`, () => {
  const caseIds = CASES.map((c) => c.id)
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
    syncManifest(FAMILY, caseIds, INSTALL_FLOW_FLOOR, MODE)
    assertManifest(FAMILY, caseIds, INSTALL_FLOW_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, INSTALL_FLOW_FLOOR)
  })
})
