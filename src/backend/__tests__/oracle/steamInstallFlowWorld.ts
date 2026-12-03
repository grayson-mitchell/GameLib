/**
 * The installing world the Phase 90.1 install-flow oracles (golden/install_flow,
 * golden/resume_cancel) drive the real TypeScript through. Not a test: nothing here records a golden.
 *
 * `flowWorld` builds a real `SteamGame` for app 100 over test deps on the oracle profile: the session
 * shim and install runtime over the scripted seam (`steamInstallCm.ts`), the real abort registry and
 * in-flight map (its `steamlib_session_native` pushes go to Rust, as production sends them), a
 * scripted library owner for `steamlib_resume` with the semantics of `gamelib-steamlib`, the seeded
 * `libraryfolders.vdf`, and a scripted client gate, anonymous PICS read and depot job.
 *
 * The adoption tail of `runNativeDepotDownload` (the Steam pid probe onward) stays TS in the route
 * shell (user ruling 1) and is not part of the Rust op: `probeSteamPid` answers a pid, the tail's
 * `readAcfSnapshot` hands over the manifest path and answers no snapshot, and every Rust call from
 * there on goes to a side recorder instead of the golden. `install()`'s prelude before the hand-off
 * branch (`prelude: true`) goes to the same side recorder until the first
 * `steamsvc_ensure_client_ready`.
 */
import { join } from 'path'
import type { SteamGameInfo } from 'common/types/steam'
import type { ManagerDeps } from 'backend/services/types'
import SteamGame from 'backend/storeManagers/steam/games'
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
  seedFiles,
  type GoldenSeed,
  type RecordedRust,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'
import {
  depot,
  depotWorld,
  gid,
  scriptCm,
  STEAMAPPS,
  type CmSpec,
  type DepotWorld
} from './steamInstallCm'

export const APP_ID = '100'

/** The macOS Steam root under the profile, `<HOME>`-relative. */
export const STEAM_ROOT = 'Library/Application Support/Steam'

/** The bridge helper the InstallApp route spawns, `<HOME>`-relative (seeded when a case needs it). */
export const HELPER = 'GameLib/steam-bridge/gamelib-steam-bridge-helper'

export const abs = (p: SteamInstallOracleProfile, rel: string): string =>
  join(p.home, ...rel.split('/'))

// ---------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------

/** `libraryfolders.vdf` registering the profile's Steam root as the one library. */
export function libraryFoldersVdf(): string {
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

/** An appmanifest for app 100 with the given StateFlags. */
export const acf = (stateFlags: string): string =>
  [
    '"AppState"',
    '{',
    `\t"appid"\t\t"${APP_ID}"`,
    '\t"name"\t\t"Oracle Game"',
    `\t"StateFlags"\t\t"${stateFlags}"`,
    '\t"installdir"\t\t"Oracle Game"',
    '\t"buildid"\t\t"9001"',
    '}',
    ''
  ].join('\n')

export const ACF_PATH = `${STEAMAPPS}/appmanifest_${APP_ID}.acf`

/** Depots 101 and 102 for `os` on a public branch at build 9001, both owned. */
export const appSpec = (extra: Partial<CmSpec> = {}, os = 'macos'): CmSpec => ({
  apps: {
    [APP_ID]: {
      appinfo: {
        common: { name: 'Oracle Game' },
        config: { installdir: 'Oracle Game' },
        depots: {
          '101': depot(gid(101), 1010, { config: { oslist: os } }),
          '102': depot(gid(102), 1020, { config: { oslist: os } }),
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
export const anonPics = (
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
export const libraryEntry = (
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
export function scriptOwner(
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
    // The owner refuses a non-numeric appId (dispatch.rs `numeric_app_id`).
    if (!/^\d+$/.test(a.appId)) {
      throw new Error(`steamlib_session_native: bad args`)
    }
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
export function outcome(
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

/** What a scripted job (or a scripted client gate or PICS read) may do while it "runs". */
export interface FlowCtx {
  /** `SteamGame.stop()` on the installing game (the queue's cancel, the pause). */
  stop(): Promise<void>
  /** Starts the second install call of an `installConcurrent` step. */
  startSecond(): void
}

/** The `depot_job_run` reply, from the job, the context and the run's 1-based number. */
export type JobRun = (job: RustDepotJob, ctx: FlowCtx, n: number) => unknown

/** A scripted reply that may act first: a value, or a function of the context. */
export type CtxReply = unknown

// ---------------------------------------------------------------------------------------------
// The installing world: a SteamGame over test deps
// ---------------------------------------------------------------------------------------------

export interface FlowOpts {
  /** The CM the plan reads (default: `appSpec()`). */
  cm?: CmSpec
  /** The `steamsvc_ensure_client_ready` reply (default ready), or a function of the context. */
  clientReady?: CtxReply
  /** The `steamcm_anon_product_info` reply (default: the installdir `Oracle Game`), or a function. */
  anonPics?: CtxReply
  /** The `steamsvc_session_acquire_open` reply (only read when the anonymous answer has no installdir). */
  acquireOpen?: unknown
  /** The `depot_job_run` reply. */
  job?: JobRun
  /** Settings beyond `defaultSteamPath`. */
  settings?: Record<string, unknown>
  /** The library entry for app 100 (default: not installed, no breadcrumb). */
  entry?: SteamGameInfo
  /** More library entries, after app 100's, in this order. */
  others?: Array<[string, SteamGameInfo]>
  /** Extra files seeded beside `libraryfolders.vdf`. */
  files?: Record<string, string>
  /** The Steam metadata cache entry for app 100 (the hand-off route's routing reads it). */
  metadata?: Record<string, unknown>
  /** Queued helper-run replies (the InstallApp route). */
  spawns?: unknown[]
  /**
   * The hand-off route: every Rust call before the first `steamsvc_ensure_client_ready` is
   * `install()`'s prelude (routing, not `handoff_install`) and goes to the side recorder.
   */
  prelude?: boolean
}

export interface FlowWorld {
  game: SteamGame
  deps: ManagerDeps
  world: DepotWorld
  /** The tail's (and the prelude's) Rust calls: answered, never in the golden. */
  side: RecordedRust[]
  /** What the adoption tail was handed. */
  tail: { manifestPath: string | null; pollOptions: unknown }
  /** The second call of an `installConcurrent` step, set by the step. */
  second: { start: (() => void) | null }
  seed: Partial<GoldenSeed>
}

export const replyOf = (reply: CtxReply, ctx: FlowCtx): unknown =>
  typeof reply === 'function'
    ? () => (reply as (c: FlowCtx) => unknown)(ctx)
    : reply

/**
 * Builds the SteamGame for a case: seeds the library files, scripts the CM, the owner, the client
 * gate, PICS and the job, and wires the adoption-tail stop.
 */
export function flowWorld(
  p: SteamInstallOracleProfile,
  opts: FlowOpts
): FlowWorld {
  const settings = {
    defaultSteamPath: abs(p, STEAM_ROOT),
    ...(opts.settings ?? {})
  }
  if (opts.metadata) {
    ;(
      p.stores.steam.steamMetadataStore as unknown as {
        set(key: string, value: unknown): void
      }
    ).set(APP_ID, opts.metadata)
  }
  // The store write above is the seed, not a step's file change: the baseline starts after it.
  const files = seedFiles(p, {
    [`${STEAM_ROOT}/steamapps/libraryfolders.vdf`]: libraryFoldersVdf(),
    ...(opts.files ?? {})
  })
  const cm = opts.cm ?? appSpec()
  scriptCm(p, cm)
  const entry = opts.entry ?? libraryEntry()
  const library: Array<[string, SteamGameInfo]> = [
    [APP_ID, entry],
    ...(opts.others ?? [])
  ]
  scriptOwner(p, Object.fromEntries(library))
  p.scriptRust('steampoll_install_start', false)
  p.scriptRust('depot_job_cancel', { cancelled: true })
  if (opts.acquireOpen !== undefined) {
    p.scriptRust('steamsvc_session_acquire_open', opts.acquireOpen)
  }
  for (const reply of opts.spawns ?? []) p.scriptSpawn(reply)

  const side: RecordedRust[] = []
  const tail: FlowWorld['tail'] = { manifestPath: null, pollOptions: null }
  let tailStarted = false
  let preludeOpen = opts.prelude === true
  const sideInvoke = (channel: string, args: unknown[]): Promise<unknown> => {
    side.push({ channel, args: JSON.parse(JSON.stringify(args)) as unknown[] })
    if (channel === 'steampoll_install_start') {
      tail.pollOptions = (args[0] as { options: unknown }).options
      return Promise.resolve(false)
    }
    return Promise.resolve({})
  }
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    if (channel.startsWith('steamfiles_')) {
      return p.requestRustInvoke(channel as never, args as never)
    }
    if (preludeOpen && channel === 'steamsvc_ensure_client_ready') {
      preludeOpen = false
    }
    return tailStarted || preludeOpen
      ? sideInvoke(channel, args)
      : p.requestRustInvoke(channel as never, args as never)
  }) as never

  const world = depotWorld(p)
  const steamSession = {
    ...createTestSteamSession(),
    libraryState: createTestSteamLibraryState(library),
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
    appRuntime: { events: p.events },
    // The known installs a removal check sends: the Steam library as the mirror holds it.
    libraryManagers: {
      steam: {
        getListOfGames: () => [...steamSession.libraryState.library.values()],
        getGame: (id: string) => ({
          getGameInfo: () =>
            steamSession.libraryState.library.get(id) ?? { title: '' }
        })
      }
    },
    stores: p.stores
  } as unknown as ManagerDeps
  const game = new SteamGame(APP_ID, deps)

  const second: FlowWorld['second'] = { start: null }
  const ctx: FlowCtx = {
    stop: () => game.stop(),
    startSecond: () => {
      if (!second.start) throw new Error('no second call to start')
      second.start()
    }
  }
  p.scriptRust(
    'steamsvc_ensure_client_ready',
    replyOf(opts.clientReady ?? { ready: true }, ctx)
  )
  p.scriptRust(
    'steamcm_anon_product_info',
    replyOf(opts.anonPics ?? anonPics('Oracle Game'), ctx)
  )
  let jobs = 0
  p.scriptRust('depot_job_run', async (args: unknown[]) => {
    const job = args[0] as RustDepotJob
    jobs++
    return opts.job
      ? await opts.job(job, ctx, jobs)
      : outcome(job.jobId, 'completed')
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
    second,
    seed: {
      config: settings,
      library: Object.fromEntries(library),
      stores: {
        cm,
        ...(opts.metadata ? { steamMetadata: { [APP_ID]: opts.metadata } } : {})
      },
      files
    }
  }
}
