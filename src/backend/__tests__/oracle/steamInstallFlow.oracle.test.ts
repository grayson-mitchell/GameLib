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
import { join } from 'path'
import type { InstallArgs } from 'common/types'
import type { InstallResult } from 'common/types/game_manager'
import type { SteamGameInfo } from 'common/types/steam'
import type { ManagerDeps } from 'backend/services/types'
import SteamGame from 'backend/storeManagers/steam/games'
import { installDepotDownload } from 'backend/storeManagers/steam/gameInstallDepot'
import * as adoption from 'backend/storeManagers/steam/macSteamAdoption'
import { createSteamGameSessionState } from 'backend/storeManagers/steam/gameSessionState'
import { createAnonymousPicsSource } from 'backend/storeManagers/steam/session/anonPics'
import type {
  RustDepotJob,
  RustOutcome
} from 'backend/storeManagers/steam/depotRust/types'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import { createTestSteamLibraryState } from 'backend/testUtils/steamLibrarySeed'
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
  type RecordedRust,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'
import {
  createUuidNamer,
  depot,
  depotWorld,
  gid,
  scriptCm,
  thrown,
  withPlanTimers,
  type CmSpec,
  type DepotWorld
} from './steamInstallCm'

const MODE = steamInstallGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const INSTALL_FLOW_FLOOR = 1

const FAMILY = 'install_flow'
const APP_ID = '100'

/** The macOS Steam root under the profile, `<HOME>`-relative. */
const STEAM_ROOT = 'Library/Application Support/Steam'

/** The bridge helper the InstallApp route spawns, `<HOME>`-relative (seeded when a case needs it). */
const HELPER = 'GameLib/steam-bridge/gamelib-steam-bridge-helper'

const abs = (p: SteamInstallOracleProfile, rel: string): string =>
  join(p.home, ...rel.split('/'))

// ---------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------

/** `libraryfolders.vdf` registering the profile's Steam root as the one library. */
function libraryFoldersVdf(): string {
  return [
    '"libraryfolders"',
    '{',
    '\t"0"',
    '\t{',
    `\t\t"path"\t\t"<HOME>/${STEAM_ROOT}"`,
    '\t\t"label"\t\t""',
    '\t\t"contentid"\t\t"1000"',
    '\t\t"totalsize"\t\t"0"',
    '\t\t"apps"',
    '\t\t{',
    '\t\t}',
    '\t}',
    '}',
    ''
  ].join('\n')
}

/** macOS depots 101 and 102 on a public branch at build 9001, both owned. */
const appSpec = (extra: Partial<CmSpec> = {}): CmSpec => ({
  apps: {
    [APP_ID]: {
      appinfo: {
        common: { name: 'Oracle Game' },
        config: { installdir: 'Oracle Game' },
        depots: {
          '101': depot(gid(101), 1010, { config: { oslist: 'macos' } }),
          '102': depot(gid(102), 1020, { config: { oslist: 'macos' } }),
          branches: { public: { buildid: '9001' } }
        }
      },
      depotOrder: ['101', '102']
    }
  },
  packages: { '1000': { appids: [100], depotids: [101, 102] } },
  ...extra
})

/** The anonymous PICS answer naming the installdir (or none, or a public-only entry). */
const anonPics = (
  installdir: string | null,
  extra: Record<string, unknown> = {}
): Record<string, unknown> => ({
  ok: true,
  result: {
    apps: {
      [APP_ID]: {
        appinfo: {
          ...(installdir === null ? {} : { config: { installdir } }),
          ...extra
        }
      }
    }
  }
})

/** The library entry the owner and the mirror hold for app 100 (a valid `steamGameInfoSchema`). */
const libraryEntry = (
  install: Record<string, unknown> = {},
  isInstalled = false
): SteamGameInfo =>
  ({
    app_name: APP_ID,
    art_cover: '',
    art_square: '',
    install,
    is_installed: isInstalled,
    title: 'Oracle Game',
    canRunOffline: true,
    runner: 'steam'
  }) as unknown as SteamGameInfo

// ---------------------------------------------------------------------------------------------
// The scripted library owner (steamlib_resume, steamlib_session_native)
// ---------------------------------------------------------------------------------------------

/**
 * The owner's answers for the two `steamlib_*` channels the flow sends, with the semantics of
 * `gamelib-steamlib` (`groups.rs` `Owner::resume`, `session.rs` `Owner::session_native`): `rev` moves
 * only when something changed. Revs start at 1000 so a reply is always newer than the mirror's seed.
 */
function scriptOwner(
  p: SteamInstallOracleProfile,
  entries: Record<string, SteamGameInfo>
): void {
  let rev = 1000
  const held = new Map(
    Object.entries(entries).map(([id, e]) => [
      id,
      JSON.parse(JSON.stringify(e)) as Record<string, unknown>
    ])
  )
  const RESUME_KEYS = [
    'steamResumePending',
    'steamResumeTargetSteamappsDir',
    'steamResumeInstalldir',
    'steamResumeInstalledAtStart'
  ]
  const truthy = (v: unknown): boolean =>
    v === true || (typeof v === 'string' && v.length > 0)
  p.scriptRust('steamlib_resume', (args: unknown[]) => {
    const a = args[0] as Record<string, unknown> & {
      appId: string
      op: string
    }
    const entry = held.get(a.appId)
    if (!entry) return { rev, entry: null }
    const install = { ...((entry.install as Record<string, unknown>) ?? {}) }
    let changed = true
    switch (a.op) {
      case 'markStarted':
        install.steamResumePending = true
        install.steamResumeTargetSteamappsDir = a.targetSteamappsDir
        install.steamResumeInstalldir = a.installdir
        install.steamResumeInstalledAtStart = a.installedAtStart
        break
      case 'clear':
        if (!RESUME_KEYS.some((k) => truthy(install[k]))) {
          changed = false
          break
        }
        delete install.steamResumeTargetSteamappsDir
        delete install.steamResumeInstalldir
        delete install.steamResumeInstalledAtStart
        install.steamResumePending = false
        break
      case 'markIncomplete':
        entry.is_installed = false
        install.steamResumePending = true
        break
      case 'clearPending':
        if (!truthy(install.steamResumePending)) {
          changed = false
          break
        }
        install.steamResumePending = false
        break
      default:
        throw new Error(`scripted owner: unknown resume op ${a.op}`)
    }
    if (changed) {
      entry.install = install
      rev++
    }
    return { rev, entry: JSON.parse(JSON.stringify(entry)) as unknown }
  })
  const native = new Map<
    string,
    { token: number; inFlight: boolean; aborted: boolean }
  >()
  p.scriptRust('steamlib_session_native', (args: unknown[]) => {
    const a = args[0] as { appId: string; token: number; op: string }
    const cur = native.get(a.appId)
    let changed = false
    if (a.op === 'begin') {
      native.set(a.appId, { token: a.token, inFlight: true, aborted: false })
      changed = true
    } else if (cur && cur.token === a.token) {
      if (a.op === 'aborted' && !cur.aborted) {
        cur.aborted = true
        changed = true
      } else if (a.op === 'end') {
        native.delete(a.appId)
        changed = true
      }
    }
    if (changed) rev++
    const now = native.get(a.appId)
    return {
      rev,
      inFlight: now?.inFlight ?? false,
      aborted: now?.aborted ?? false,
      bridgeFailed: false
    }
  })
}

// ---------------------------------------------------------------------------------------------
// The depot job over a scripted depot_job_run
// ---------------------------------------------------------------------------------------------

/** A Rust outcome with every field at its quiet default. */
function outcome(
  jobId: string,
  status: RustOutcome['status'],
  extra: Partial<RustOutcome> = {}
): RustOutcome {
  return {
    jobId,
    status,
    failures: [],
    allFilesVerified: status === 'completed',
    allModesApplied: status === 'completed',
    attemptedDepots: [],
    skippedDepots: [],
    acf:
      status === 'completed' ? { stateFlags: '4', sizeOnDisk: '4096' } : null,
    missing: null,
    files: null,
    stats: {
      bytesFetched: status === 'completed' ? 4096 : 0,
      chunksFetched: status === 'completed' ? 4 : 0,
      containers: { vz: 0, vsza: 0, pk: 0 },
      machoExecApplied: 0,
      shebangExecApplied: 0,
      pathCollisions: 0,
      elapsedMs: 1200
    },
    ...extra
  }
}

/** What a scripted job may do while it "runs". */
interface JobCtx {
  /** `SteamGame.stop()` on the installing game (the queue's cancel). */
  stop(): Promise<void>
}

/** The `depot_job_run` reply, from the job and the run context. Default: completed. */
type JobRun = (job: RustDepotJob, ctx: JobCtx) => unknown

// ---------------------------------------------------------------------------------------------
// The installing world: a SteamGame over test deps
// ---------------------------------------------------------------------------------------------

interface FlowOpts {
  /** The CM the plan reads (default: `appSpec()`). */
  cm?: CmSpec
  /** The `steamsvc_ensure_client_ready` reply, or a function of the run context. */
  clientReady?: unknown
  /** The `steamcm_anon_product_info` reply (default: the installdir `Oracle Game`). */
  anonPics?: unknown
  /** The `steamsvc_session_acquire_open` reply (only read when the anonymous answer is public-only). */
  acquireOpen?: unknown
  /** The `depot_job_run` reply. */
  job?: JobRun
  /** Settings beyond `defaultSteamPath`. */
  settings?: Record<string, unknown>
  /** The library entry for app 100 (default: not installed, no breadcrumb). */
  entry?: SteamGameInfo
  /** Extra files seeded beside `libraryfolders.vdf`. */
  files?: Record<string, string>
}

interface FlowWorld {
  game: SteamGame
  deps: ManagerDeps
  world: DepotWorld
  /** The tail's (and the prelude's) Rust calls: answered, never in the golden. */
  side: RecordedRust[]
  /** What the adoption tail was handed. */
  tail: { manifestPath: string | null; pollOptions: unknown }
  seed: Partial<GoldenSeed>
}

/**
 * Builds the SteamGame for a case: seeds the library files, scripts the CM, the owner, the client
 * gate, PICS and the job, and wires the adoption-tail stop. The side recorder takes every Rust call
 * while `routeToSide()` says so.
 */
function flowWorld(
  p: SteamInstallOracleProfile,
  opts: FlowOpts,
  routeToSide: () => boolean = () => false
): FlowWorld {
  const settings = {
    defaultSteamPath: abs(p, STEAM_ROOT),
    ...(opts.settings ?? {})
  }
  const files = seedFiles(p, {
    [`${STEAM_ROOT}/steamapps/libraryfolders.vdf`]: libraryFoldersVdf(),
    ...(opts.files ?? {})
  })
  const cm = opts.cm ?? appSpec()
  scriptCm(p, cm)
  const entry = opts.entry ?? libraryEntry()
  scriptOwner(p, { [APP_ID]: entry })
  p.scriptRust('steampoll_install_start', false)
  p.scriptRust('depot_job_cancel', { cancelled: true })
  p.scriptRust(
    'steamcm_anon_product_info',
    opts.anonPics ?? anonPics('Oracle Game')
  )
  if (opts.acquireOpen !== undefined) {
    p.scriptRust('steamsvc_session_acquire_open', opts.acquireOpen)
  }

  const side: RecordedRust[] = []
  const tail: FlowWorld['tail'] = { manifestPath: null, pollOptions: null }
  let tailStarted = false
  const toSide = (): boolean => tailStarted || routeToSide()
  const sideInvoke = (channel: string, args: unknown[]): Promise<unknown> => {
    side.push({ channel, args: JSON.parse(JSON.stringify(args)) as unknown[] })
    if (channel === 'steampoll_install_start') {
      tail.pollOptions = (args[0] as { options: unknown }).options
      return Promise.resolve(false)
    }
    if (channel === 'steampoll_adoption_unwatch') return Promise.resolve(null)
    return Promise.resolve({})
  }
  const requestRustInvoke = ((channel: string, args: unknown[]) =>
    toSide() && !channel.startsWith('steamfiles_')
      ? sideInvoke(channel, args)
      : p.requestRustInvoke(channel as never, args as never)) as never

  const world = depotWorld(p)
  const steamSession = {
    ...createTestSteamSession(),
    libraryState: createTestSteamLibraryState([[APP_ID, entry]]),
    gameSession: createSteamGameSessionState(p.rustDeps)
  }
  const deps = {
    requestRustInvoke,
    config: { getSettings: () => settings },
    steamSession,
    aborts: createTestAbortRegistry(),
    steamUser: world.steamUser,
    steamInstallRuntime: world.installRuntime,
    anonymousClient: createAnonymousPicsSource({ requestRustInvoke }),
    paths: {
      userHome: p.home,
      steamBridgeHelperPath: abs(p, HELPER)
    },
    steamBottle: {
      getSteamBottleSettings: () => ({ wineCrossoverBottle: 'GameLibSteam' }),
      resolveCrossoverWine: () => undefined,
      isBottleReady: () => true,
      isCrossoverInstalled: () => Promise.resolve(true)
    },
    steamLaunchRuntime: {
      drmRunners: { getDrmBridgeRunner: () => undefined }
    },
    runner: {
      run: async (file: string, args: string[], o: { timeoutMs?: number }) => {
        const reply = (await p.runHelper([file, ...args], o.timeoutMs)) as {
          stdout: string
          stderr?: string
          code?: number
        }
        return {
          stdout: reply.stdout,
          stderr: reply.stderr ?? '',
          code: reply.code ?? 0,
          truncated: false,
          timedOut: false
        }
      }
    },
    openExternal: { openExternal: (url: string) => p.openExternal(url) },
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    stores: p.stores
  } as unknown as ManagerDeps
  const game = new SteamGame(APP_ID, deps)

  const ctx: JobCtx = { stop: () => game.stop() }
  if (opts.clientReady !== undefined) {
    const reply = opts.clientReady
    p.scriptRust(
      'steamsvc_ensure_client_ready',
      typeof reply === 'function'
        ? () => (reply as (c: JobCtx) => unknown)(ctx)
        : reply
    )
  } else {
    p.scriptRust('steamsvc_ensure_client_ready', { ready: true })
  }
  p.scriptRust('depot_job_run', async (args: unknown[]) => {
    const job = args[0] as RustDepotJob
    return opts.job ? await opts.job(job, ctx) : outcome(job.jobId, 'completed')
  })

  // The adoption tail starts with the Steam pid probe: from here every Rust call is the tail's.
  jest.spyOn(adoption, 'probeSteamPid').mockImplementation(() => {
    tailStarted = true
    return Promise.resolve(4242)
  })
  jest.spyOn(adoption, 'readAcfSnapshot').mockImplementation((_r, path) => {
    tail.manifestPath = path
    return Promise.resolve(null)
  })

  return {
    game,
    deps,
    world,
    side,
    tail,
    seed: {
      config: settings,
      library: { [APP_ID]: entry },
      stores: { cm },
      files
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Steps
// ---------------------------------------------------------------------------------------------

/** The `install` op's input, as the Rust op takes it. Paths are `<HOME>`-relative here. */
interface InstallInput {
  appId?: string
  os: string
  targetSteamappsDirOverride?: string | null
  pollerSource?: 'bottle' | 'bridge' | null
  installArgs?: Partial<InstallArgs> & { steamOptInDlc?: string[] }
}

function realInput(
  p: SteamInstallOracleProfile,
  input: InstallInput
): {
  appId: string
  os: string
  targetSteamappsDirOverride: string | null
  pollerSource: 'bottle' | 'bridge' | null
  installArgs: InstallArgs
} {
  return {
    appId: input.appId ?? APP_ID,
    os: input.os,
    targetSteamappsDirOverride:
      input.targetSteamappsDirOverride == null
        ? null
        : abs(p, input.targetSteamappsDirOverride),
    pollerSource: input.pollerSource ?? null,
    installArgs: {
      path: abs(p, STEAM_ROOT),
      platformToInstall: 'Mac',
      ...(input.installArgs ?? {})
    } as InstallArgs
  }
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

/** The op result: the InstallResult and, on the native route, the handoff. */
function installOpResult(
  result: InstallResult | Record<string, unknown>,
  w: FlowWorld
): Record<string, unknown> {
  const handoff = handoffOf(w)
  return { result, ...(handoff ? { handoff } : {}) }
}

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
      return await installDepotDownload(game, real.installArgs, {
        os: real.os,
        ...(real.targetSteamappsDirOverride !== null
          ? { targetSteamappsDirOverride: real.targetSteamappsDirOverride }
          : {}),
        ...(real.pollerSource !== null
          ? { pollerSource: real.pollerSource }
          : {})
      })
    } catch (err) {
      return thrown(err)
    }
  })
  // Let the fire-and-forget releases and pushes the run sent land in this step.
  await new Promise((r) => setImmediate(r))
  return recordStep(p, 'install', real, installOpResult(result, w))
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

const MAC: InstallInput = { os: 'macos' }

const CASES: OracleCase[] = [
  // The tracer: client ready, lease, target from the seeded library and the anonymous PICS
  // installdir, installedAtStart false, the awaited markStarted, the plan, the job done, the clear,
  // and the handoff value the native route hands the adoption tail.
  installCase('install_flow--native-ok-handoff', 'mac-steam-managed', MAC)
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
