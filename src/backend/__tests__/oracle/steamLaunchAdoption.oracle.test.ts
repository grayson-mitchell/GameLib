/**
 * The Mac Steam adoption oracle (Phase 90.2, D-14, SC2, D-12 gate item 4): the golden/adoption family, recorded from
 * the TypeScript before the Rust port of adoption and restart-on-Play (90.2-13).
 *
 * Drives the real adoption code on a real `SteamGame` over an isolated fake HOME:
 *  - `restart-now`: the `steamAdoptionRestartNow` handler body (`answerSteamAdoptionRestartNow`), through the shared
 *    Steam single flight (its `launch_flight_*` channels answered by a fake of the Rust table), the record path
 *    (`restartSteamForAdoption`) and the no-record 1026 waiting edge;
 *  - `restart-now-concurrent`: two presses in the same turn (the second joins and answers `in-progress`);
 *  - `open-steam`: the `steamAdoptionOpenSteam` handler body;
 *  - `status`: the `steamAdoptionStatus` handler body, per record state;
 *  - `play-gate`: `gatePlayOnAdoption`, the Play-time decision and its four outcomes;
 *  - `adoption-frame`: the `steamAdoptionState` one-way frame (the Rust watch seeing Steam adopt, or a new signed-in
 *    reading), delivered through `registerSteamAdoptionStateListener`;
 *  - `boot-resume` and `boot-migrate`: `resumeAdoptionWatches` and `migrateRestartHolds`;
 *  - `install-tail`: `install()` on the native route with the depot run stubbed, so its `afterRun` (the adoption tail)
 *    runs over a scripted finished reply;
 *  - `uninstall`: `uninstall()` on the native route with delete-in-GameLib off, so the unadopted native branch decides.
 *
 * The Steam client process is scripted (D-20, T-90.2-08): a `pgrep` (or `tasklist`) is a recorded `helper` spawn
 * answered from the case's Steam world, `steam://exit` is a recorded detached `open -g` (darwin) or Rust open, and the
 * world's Steam exits `quitAfterMs` after that open. Nothing reaches a real `open`, `osascript` or kill. Time moves only
 * through the restart's own sleeps: the injected clock advances the pinned date by each sleep, so the 30 s quit wait
 * is recorded at exact milliseconds.
 *
 * Hand-offs, stubbed at their entry and named in `result.terminals`: `launch-watch` (`watchSteamLaunch`, the
 * launch_watch family's), `direct-verdict` (`getSteamDirectLaunchVerdict`, the direct_launch family's), `depot` (the
 * native depot run) and `native-uninstall` (`steaminstall_uninstall_native`, recorded with its mode).
 *
 * Every step's `result` is `{ answer, terminals, record, status }`: what the op answered, the hand-offs reached, the
 * stored pending-adoption record after the op (or null) and the page status `getSteamAdoptionStatus` reads.
 *
 * Every case is tagged `mac-steam-managed` (gate item 4; `gate_tags.rs` counts it). `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1`
 * records, the default compares. Quirks are recorded as the TS behaves (D-18) and listed in 90.2-04-SUMMARY.md.
 */
import { join } from 'path'
import { utimesSync } from 'fs'
import SteamGame from 'backend/storeManagers/steam/games'
import {
  answerSteamAdoptionOpenSteam,
  answerSteamAdoptionRestartNow,
  answerSteamAdoptionStatus,
  getSteamAdoptionStatus
} from 'backend/storeManagers/steam/adoptionStatus'
import {
  migrateRestartHolds,
  resumeAdoptionWatches
} from 'backend/storeManagers/steam/adoptionWatch'
import { gatePlayOnAdoption } from 'backend/storeManagers/steam/playAdoption'
import { install } from 'backend/storeManagers/steam/installRouteShell'
import { uninstall } from 'backend/storeManagers/steam/uninstallRouteShell'
import { registerSteamAdoptionStateListener } from 'backend/storeManagers/steam/mirror/oneWayFrames'
import { createMacSteamClient } from 'backend/storeManagers/steam/macSteamClient'
import { createSteamInstallRuntime } from 'backend/storeManagers/steam/steamInstallRuntime'
import { parseInstallReply } from 'backend/storeManagers/steam/session/installReplies'
import * as installFlight from 'backend/storeManagers/steam/installFlight'
import * as installShims from 'backend/storeManagers/steam/session/installShims'
import * as steamLaunched from 'backend/storeManagers/steam/steamLaunchedDeps'
import * as directProbes from 'backend/storeManagers/steam/directLaunch/directLaunchProbes'
import { createRustLaunchFlights } from 'backend/launchrust/flights'
import { createOpenExternal } from 'backend/host/openExternal'
import { derivePaths } from 'backend/process/appPaths'
import type { Clock, ProcessRunner } from 'backend/process/types'
import type { ManagerDeps } from 'backend/services/types'
import type { InstallArgs } from 'common/types'
import type { RemoveArgs } from 'common/types/game_manager'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamLibraryState } from 'backend/testUtils/steamLibrarySeed'
import { createFakeLaunchFlightTransport } from 'backend/testUtils/fakeLaunchFlightTransport'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamLaunchGoldenMode,
  syncManifest,
  withSteamLaunchOracleProfile,
  writeOrCompareGolden,
  type GoldenSeed,
  type GoldenStep,
  type SteamLaunchOracleOptions,
  type SteamLaunchOracleProfile
} from 'backend/testUtils/steamLaunchOracle/harness'

const FAMILY = 'adoption'
const MODE = steamLaunchGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const ADOPTION_FLOOR = 59

// ---------------------------------------------------------------------------------------------
// Fixture vocabulary (synthetic appIds, pids and names only, T-90.2-04)
// ---------------------------------------------------------------------------------------------

/** The synthetic appId the record is for. */
const APP = '900200'
/** Another game: the one running in Steam, or the bridged session's. */
const OTHER_APP = '900201'
/** The Steam client pid at install end, and a later one. */
const STEAM_PID = 4242
const LATER_PID = 5151

const STEAM_ROOT = 'Library/Application Support/Steam'
const STEAMAPPS = `${STEAM_ROOT}/steamapps`
const MANIFEST_REL = `${STEAMAPPS}/appmanifest_${APP}.acf`
const INSTALL_REL = `${STEAMAPPS}/common/Oracle Game`

/** The opener the darwin runner spawns for a detached `steam:` open (`process/runner.ts` `openDetached`). */
const OPENER = '/usr/bin/open'

/** The fixed mtime every seeded appmanifest carries (seconds), so a snapshot's `mtimeMs` is host-independent. */
const ACF_MTIME_S = Math.floor(Date.UTC(2026, 10, 29, 11, 0, 0) / 1000)

/** The ACF GameLib wrote at install end: StateFlags 1026 (the 1026 handoff), buildid 0. */
const GAMELIB_ACF = `"AppState"\n{\n\t"appid"\t\t"${APP}"\n\t"StateFlags"\t\t"1026"\n\t"installdir"\t\t"Oracle Game"\n\t"buildid"\t\t"0"\n}\n`
/** The same ACF after Steam adopted it: StateFlags 4, a real buildid. */
const STEAM_ACF = `"AppState"\n{\n\t"appid"\t\t"${APP}"\n\t"StateFlags"\t\t"4"\n\t"installdir"\t\t"Oracle Game"\n\t"buildid"\t\t"100"\n\t"LastOwner"\t\t"0"\n}\n`

/** `libraryfolders.vdf` registering the profile's Steam root as the one library. */
const LIBRARY_FOLDERS = {
  [`${STEAMAPPS}/libraryfolders.vdf`]: `"libraryfolders"\n{\n\t"0"\n\t{\n\t\t"path"\t\t"<HOME>/${STEAM_ROOT}"\n\t\t"apps"\n\t\t{\n\t\t}\n\t}\n}\n`
}

/** A Mac-native title that also ships Windows, platforms captured. */
const MAC_NATIVE = {
  platformsCaptured: true,
  is_mac_native: true,
  is_windows_native: true
}

/** A library entry, a valid `steamGameInfoSchema`. */
function libraryEntry(
  appId: string,
  install: Record<string, unknown> = {},
  isInstalled = false
): Record<string, unknown> {
  return {
    app_name: appId,
    art_cover: `https://oracle.invalid/${appId}/header.jpg`,
    art_square: '',
    install,
    is_installed: isInstalled,
    title: `Oracle Game ${appId}`,
    canRunOffline: true,
    runner: 'steam'
  }
}

/** The installed native copy in the profile's Steam library. */
const INSTALLED = {
  [APP]: libraryEntry(APP, { install_path: `<HOME>/${INSTALL_REL}` }, true)
}

// ---------------------------------------------------------------------------------------------
// The adoption world
// ---------------------------------------------------------------------------------------------

/** The scripted Steam client process. */
interface SteamWorld {
  /** Whether Steam runs when the case starts. */
  running: boolean
  /** Its pid (the lowest steam_osx / steam pid). */
  pid: number
  /** How long after `steam://exit` Steam is gone; null never quits. */
  quitAfterMs: number | null
  /** Every process probe fails (pgrep exits 2 / tasklist fails). */
  probeFails?: boolean
}

/** One bridged session GameLib launched this boot (ruling 5: the owner flag Rust reads in 90.2-13). */
interface BridgedSession {
  appId: string
  bottle: string
  /** `spawned` is `bridgeLaunchBottles`, `in-flight` is `bridgeLaunchesInFlight`. */
  phase: 'spawned' | 'in-flight'
}

/** The pending-adoption record a case starts from: `valid`, `malformed` (fails validation), or none. */
type SeedRecord = 'valid' | 'malformed' | 'other-manifest' | null

interface AdoptionWorldOpts {
  steam?: Partial<SteamWorld>
  record?: SeedRecord
  /** The appmanifest on disk: GameLib's own (default), Steam's rewrite, or none. */
  acf?: 'gamelib' | 'steam' | 'none'
  /** `steamfiles_read_acf` rejects (the snapshot's parsed fields unknown, WR-01). */
  acfReadFails?: boolean
  /** The `steampoll_adoption_read` reading, `reject`, or a malformed reply. */
  reading?: Record<string, unknown> | 'reject' | 'malformed'
  /** What `steampoll_read_running_app_id` answers (default 0). */
  runningAppId?: number
  /** Bridged sessions GameLib launched this boot. */
  bridged?: BridgedSession[]
  /** The go-offline wrap is owed (the owed file exists, macOS). */
  wrapOwed?: boolean
  /** What `steampoll_status` lists (default no installs), or `reject`. */
  pollStatus?: Record<string, unknown> | 'reject'
  /** What `steam_window_raise` answers (default true), or `reject`. */
  windowRaise?: boolean | 'reject'
  /** Whether the direct-launch verdict applies on a refusal (default false), or `reject`. */
  directApplies?: boolean | 'reject'
  /** What `steampoll_adoption_watch` does (default accepts). */
  watch?: 'ok' | 'reject'
  /** The signed-in reading cached for the app at the start (D-03). */
  signedIn?: boolean | null
  /** Settings over the defaults. */
  settings?: Record<string, unknown>
  /** What `steaminstall_helper_request` (InstallApp) answers, or `reject`. */
  installApp?: Record<string, unknown> | 'reject'
  /** What `steampoll_hold_drain` answers, or `reject`. */
  holds?: unknown[] | 'reject'
  /** What `steaminstall_uninstall_native` answers. */
  uninstallReply?: Record<string, unknown>
  /** Library entries (default the installed native copy). */
  library?: Record<string, Record<string, unknown>>
}

/** What a hand-off was given. */
interface Terminal {
  name: string
  args: unknown
}

interface AdoptionWorld {
  deps: ManagerDeps
  seed: Partial<GoldenSeed>
  terminals: Terminal[]
  /** The pending-adoption store, raw. */
  store: {
    get(key: string): unknown
    set(key: string, value: unknown): void
  }
  /** The `steamAdoptionState` listener the registration installed. */
  frameListener?: (event: unknown, ...args: unknown[]) => void
  manifestAbs: string
  opts: AdoptionWorldOpts
}

/** The paths the adoption code resolves, derived from roots inside the profile. */
function profilePaths(p: SteamLaunchOracleProfile) {
  const appData = join(p.home, 'Library', 'Application Support')
  return derivePaths({
    appData,
    configRoot: appData,
    home: p.home,
    userHome: p.home,
    flatpakHome: p.home,
    appRoot: join(p.home, 'GameLib.app', 'Contents', 'Resources'),
    assetDir: 'build',
    arch: 'arm64',
    tempDir: join(p.home, 'tmp')
  })
}

/** `<HOME>` in a seeded value stands for the profile root. */
function homeIn<T>(value: T, home: string): T {
  return JSON.parse(JSON.stringify(value).split('<HOME>').join(home)) as T
}

/** The record GameLib wrote at install end (Steam pid 4242, the GameLib ACF as baseline). */
function seededRecord(manifestPath: string): Record<string, unknown> {
  return {
    steamPid: STEAM_PID,
    manifestPath,
    baseline: {
      mtimeMs: ACF_MTIME_S * 1000,
      content: GAMELIB_ACF,
      stateFlags: 1026,
      buildid: '0'
    },
    recordedAt: Date.UTC(2026, 10, 29, 11, 0, 0)
  }
}

/** A `steampoll_adoption_read` reading, not adopted, signed in, Steam running. */
const reading = (over: Record<string, unknown> = {}) => ({
  adopted: false,
  signedIn: true,
  steamRunning: true,
  helperState: null,
  evidence: null,
  ...over
})

function adoptionWorld(
  p: SteamLaunchOracleProfile,
  opts: AdoptionWorldOpts = {}
): AdoptionWorld {
  const paths = profilePaths(p)
  const settings = {
    defaultSteamPath: join(p.home, ...STEAM_ROOT.split('/')),
    ...(opts.settings ?? {})
  }
  const steam: SteamWorld = {
    running: true,
    pid: STEAM_PID,
    quitAfterMs: 12_000,
    ...(opts.steam ?? {})
  }
  const manifestAbs = join(p.home, ...MANIFEST_REL.split('/'))
  const metadata = { [APP]: MAC_NATIVE }
  const metadataStore = p.stores.steam.steamMetadataStore as unknown as {
    set(key: string, value: unknown): void
  }
  for (const [id, value] of Object.entries(metadata)) {
    metadataStore.set(id, value)
  }
  const store = p.stores.steam.steamPendingAdoptionStore as unknown as {
    get(key: string): unknown
    set(key: string, value: unknown): void
  }
  const record = opts.record === undefined ? 'valid' : opts.record
  let seededRecordValue: unknown = null
  if (record === 'valid') seededRecordValue = seededRecord(manifestAbs)
  if (record === 'other-manifest') {
    seededRecordValue = seededRecord(
      join(p.home, 'Games', 'Elsewhere', `appmanifest_${APP}.acf`)
    )
  }
  if (record === 'malformed') {
    seededRecordValue = { steamPid: 'not-a-pid', manifestPath: manifestAbs }
  }
  if (seededRecordValue !== null) store.set(APP, seededRecordValue)

  const acf = opts.acf ?? 'gamelib'
  const acfFiles: Record<string, string> =
    acf === 'none'
      ? {}
      : { [MANIFEST_REL]: acf === 'steam' ? STEAM_ACF : GAMELIB_ACF }
  const files: Record<string, string> = {
    ...LIBRARY_FOLDERS,
    ...acfFiles,
    ...(opts.wrapOwed
      ? {
          'Library/Application Support/GameLib/mac-steam-offline-owed.json':
            '{"owed":true}\n'
        }
      : {})
  }
  // The store and metadata writes above are the seed, not a step's file change: the baseline starts after them.
  const seededFiles = seedFiles(p, files)
  if (acf !== 'none') utimesSync(manifestAbs, ACF_MTIME_S, ACF_MTIME_S)

  const library = Object.entries(opts.library ?? INSTALLED)
  const libraryState = createTestSteamLibraryState(
    homeIn(library, p.home) as never
  )
  const steamSession = {
    ...createTestSteamSession(p.rustDeps),
    libraryState
  }
  for (const b of opts.bridged ?? []) {
    if (b.phase === 'spawned') {
      steamSession.gameSession.bridgeLaunchBottles.set(b.appId, {
        bottle: b.bottle
      })
    } else {
      steamSession.gameSession.bridgeLaunchesInFlight.set(
        b.appId,
        Promise.resolve(true)
      )
    }
  }
  const steamInstallRuntime = createSteamInstallRuntime()
  if (opts.signedIn !== undefined) {
    steamInstallRuntime.adoption.signedIn.set(APP, opts.signedIn)
  }

  // The scripted Steam client: running until `quitAfterMs` after the steam://exit open.
  let exitAt: number | null = null
  const steamRunningNow = (): boolean =>
    steam.running &&
    !(
      exitAt !== null &&
      steam.quitAfterMs !== null &&
      p.atMs() - exitAt >= steam.quitAfterMs
    )
  const noteOpen = (url: string): void => {
    if (url === 'steam://exit' && exitAt === null) exitAt = p.atMs()
  }

  const processReply = (file: string): Record<string, unknown> => {
    if (steam.probeFails) {
      return { code: 2, stdout: '', stderr: '', timedOut: false }
    }
    const up = steamRunningNow()
    if (file.endsWith('tasklist.exe')) {
      return {
        code: 0,
        stdout: up ? `"steam.exe","${steam.pid}","Console","1","10 K"\r\n` : '',
        stderr: '',
        timedOut: false
      }
    }
    return up
      ? { code: 0, stdout: `${steam.pid}\n`, stderr: '', timedOut: false }
      : { code: 1, stdout: '', stderr: '', timedOut: false }
  }

  const runner = {
    run: (file: string, args: string[], o?: { timeoutMs?: number }) => {
      p.scriptSpawn(processReply(file))
      return p.runHelper([file, ...args], o?.timeoutMs)
    },
    openDetached: (url: string) => {
      noteOpen(url)
      p.scriptSpawn(null)
      void p.runHelper([OPENER, '-g', url]).catch(() => undefined)
    }
  } as unknown as Pick<ProcessRunner, 'run' | 'openDetached'>

  // A clock whose timers advance the pinned date by their delay when they fire, on the next turn.
  const clock = {
    now: () => Date.now(),
    setTimeout: (fn: () => void, ms: number) =>
      setImmediate(() => {
        p.advance(ms)
        fn()
      }),
    setInterval: () => {
      throw new Error('oracle: the adoption code sets no interval')
    },
    clear: (h: unknown) => clearImmediate(h as NodeJS.Immediate)
  } as unknown as Clock

  const terminals: Terminal[] = []
  const rustInvoke = (channel: string, args: unknown[]): Promise<unknown> => {
    if (channel === 'steamfiles_read_acf' && opts.acfReadFails) {
      return Promise.reject(new Error('oracle: steamfiles read rejected'))
    }
    return p.requestRustInvoke(channel as never, args as never)
  }

  const deps = {
    requestRustInvoke: rustInvoke,
    stores: p.stores,
    paths,
    config: { getSettings: () => settings },
    steamSession,
    steamInstallRuntime,
    runner,
    clock,
    steamProcesses: { macSteam: createMacSteamClient({ runner }) },
    steamBottle: {
      isBottleReady: () => true,
      isCrossoverInstalled: () => Promise.resolve(true),
      getSteamBottleSettings: () => ({ wineCrossoverBottle: 'GameLibSteam' }),
      resolveCrossoverWine: () => undefined,
      persistedWineBins: () => []
    },
    steamUser: {
      acquireAuthenticated: () =>
        Promise.resolve({ ok: true, release: () => undefined })
    },
    steamLaunchRuntime: {
      monitors: { getBottleProcessMonitorPhase: () => null },
      drmRunners: { getDrmBridgeRunner: () => undefined }
    },
    libraryManagers: {
      steam: {
        getListOfGames: () => [...libraryState.library.values()],
        getGame: (id: string) => new SteamGame(id, deps)
      }
    },
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    openExternal: createOpenExternal({
      platform: p.platform,
      requestOpenExternal: (url) => {
        noteOpen(url)
        void p.openExternal(url)
      },
      openDetached: (url) => runner.openDetached(url),
      requestRustInvoke: p.requestRustInvoke
    }),
    appRuntime: {
      events: p.events,
      launchFlights: createRustLaunchFlights({
        transport: () => p.rustDeps
      })
    }
  } as unknown as ManagerDeps

  return {
    deps,
    terminals,
    store,
    manifestAbs,
    opts,
    seed: {
      config: {
        settings,
        paths: { userHome: paths.userHome, appFolder: paths.appFolder }
      },
      library: Object.fromEntries(library),
      metadata,
      files: seededFiles,
      stores: {
        steamPendingAdoption:
          seededRecordValue === null ? {} : { [APP]: seededRecordValue },
        acfMtimeMs: acf === 'none' ? null : ACF_MTIME_S * 1000
      },
      bridge: {
        steam,
        running: (opts.bridged ?? []).map((b) => ({ ...b })),
        runningAppId: opts.runningAppId ?? 0,
        wrapOwed: opts.wrapOwed ?? false,
        acfReadFails: opts.acfReadFails ?? false,
        signedIn: opts.signedIn === undefined ? null : opts.signedIn,
        directApplies: opts.directApplies ?? false
      }
    }
  }
}

/** Scripts every Rust channel the adoption code reaches, from the world. */
function scriptWorld(p: SteamLaunchOracleProfile, w: AdoptionWorld): void {
  const o = w.opts
  const table = createFakeLaunchFlightTransport()
  for (const channel of [
    'launch_flight_begin',
    'launch_flight_wait',
    'launch_flight_end'
  ]) {
    p.scriptRust(channel, (args: unknown[]) =>
      table.deps.requestRustInvoke(channel as never, args as never)
    )
  }
  p.scriptRust('steampoll_read_running_app_id', () => o.runningAppId ?? 0)
  p.scriptRust('steampoll_adoption_read', () => {
    if (o.reading === 'reject') {
      throw new Error('oracle: adoption read rejected')
    }
    if (o.reading === 'malformed') return { adopted: 'yes' }
    return o.reading ?? reading()
  })
  p.scriptRust('steampoll_adoption_watch', () => {
    if (o.watch === 'reject') throw new Error('oracle: watch rejected')
    return null
  })
  p.scriptRust('steampoll_adoption_unwatch', null)
  let seq = 40
  p.scriptRust('steampoll_next_notice_seq', () => ++seq)
  p.scriptRust('steampoll_status', () => {
    if (o.pollStatus === 'reject') {
      throw new Error('oracle: poll status rejected')
    }
    return o.pollStatus ?? { installs: [] }
  })
  p.scriptRust('steam_window_raise', () => {
    if (o.windowRaise === 'reject') {
      throw new Error('oracle: window raise rejected')
    }
    return o.windowRaise ?? true
  })
  p.scriptRust('steaminstall_helper_request', () => {
    if (o.installApp === 'reject') {
      throw new Error('oracle: InstallApp request rejected')
    }
    return o.installApp ?? { kind: 'ok', folderIndex: 0 }
  })
  p.scriptRust('steampoll_install_start', true)
  p.scriptRust('steampoll_hold_drain', () => {
    if (o.holds === 'reject') throw new Error('oracle: hold drain rejected')
    return o.holds ?? []
  })
  p.scriptRust('steampoll_hold_discard', null)
  p.scriptRust('steampoll_acf_read_state', () => ({
    state: 'installed',
    stateFlags: 4,
    installPath: join(p.home, ...INSTALL_REL.split('/')),
    sizeOnDisk: '0',
    buildid: '100'
  }))
  p.scriptRust('steamsvc_note_auth_trigger', null)
  let rev = 100
  p.scriptRust('steamlib_mac_arch', (args: unknown[]) => {
    const a = args[0] as { appId: string }
    const entry = w.deps.steamSession.libraryState.library.get(a.appId)
    return { rev: ++rev, entry: entry ?? null }
  })
}

// ---------------------------------------------------------------------------------------------
// Hand-offs and steps
// ---------------------------------------------------------------------------------------------

/** Spies a module export as a named hand-off that records what it was given. */
function handOff<M extends object>(
  w: AdoptionWorld,
  mod: M,
  key: keyof M & string,
  name: string,
  reply: (args: unknown[]) => unknown,
  record: (args: unknown[]) => unknown
) {
  return jest.spyOn(mod, key as never).mockImplementation(((
    ...args: unknown[]
  ) => {
    w.terminals.push({ name, args: record(args) })
    return Promise.resolve().then(() => reply(args))
  }) as never)
}

function stubHandOffs(w: AdoptionWorld): Array<{ mockRestore(): void }> {
  const applies = w.opts.directApplies ?? false
  return [
    handOff(
      w,
      steamLaunched,
      'watchSteamLaunch',
      'launch-watch',
      () => undefined,
      (a) => ({ appId: a[1] })
    ),
    handOff(
      w,
      directProbes,
      'getSteamDirectLaunchVerdict',
      'direct-verdict',
      () => {
        if (applies === 'reject') {
          throw new Error('oracle: direct verdict rejected')
        }
        return applies
          ? {
              applies: true,
              kind: 'mac-native',
              warning: null,
              launch: { args: [] }
            }
          : { applies: false, reason: 'steam-drm' }
      },
      (a) => ({ appId: (a[0] as { appId?: string }).appId ?? null })
    )
  ]
}

/** Lets fire-and-forget sends and microtask chains land. */
const settle = async (): Promise<void> => {
  for (let i = 0; i < 3; i++) await new Promise((r) => setImmediate(r))
}

/** An op's answer, or `{ error }` when it rejected. */
const answerOf = (op: Promise<unknown>): Promise<unknown> =>
  op.then(
    (value) => (value === undefined ? null : value),
    (error: unknown) => ({
      error: error instanceof Error ? error.message : String(error)
    })
  )

type StepFn = (
  p: SteamLaunchOracleProfile,
  w: AdoptionWorld
) => Promise<GoldenStep>

/** Runs `run` with the hand-offs stubbed and closes the step with the record and the page status after it. */
function adoptionStep(
  op: string,
  input: Record<string, unknown>,
  run: (p: SteamLaunchOracleProfile, w: AdoptionWorld) => Promise<unknown>,
  extraSpies: (w: AdoptionWorld) => Array<{ mockRestore(): void }> = () => []
): StepFn {
  return async (p, w) => {
    const spies = [...stubHandOffs(w), ...extraSpies(w)]
    try {
      const answer = await run(p, w)
      await settle()
      return recordStep(p, op, input, {
        answer,
        terminals: w.terminals.splice(0),
        record: w.store.get(APP) ?? null,
        status: getSteamAdoptionStatus(w.deps as never, APP)
      })
    } finally {
      for (const s of spies) s.mockRestore()
    }
  }
}

const getGame = (w: AdoptionWorld) => (id: string) => new SteamGame(id, w.deps)

/** `restart-now`: one press of Restart Steam now, through the handler body. */
const restartNow = (appId: unknown = APP): StepFn =>
  adoptionStep('restart-now', { appId }, (_p, w) =>
    answerOf(answerSteamAdoptionRestartNow(getGame(w), appId))
  )

/** `restart-now-concurrent`: two presses in the same turn. */
const restartNowConcurrent = (): StepFn =>
  adoptionStep('restart-now-concurrent', { appId: APP, presses: 2 }, (_p, w) =>
    Promise.all([
      answerOf(answerSteamAdoptionRestartNow(getGame(w), APP)),
      answerOf(answerSteamAdoptionRestartNow(getGame(w), APP))
    ])
  )

/** `open-steam`: the adoption note's Open Steam, through the handler body. */
const openSteam = (appId: unknown = APP): StepFn =>
  adoptionStep('open-steam', { appId }, (_p, w) =>
    answerOf(answerSteamAdoptionOpenSteam(getGame(w), appId))
  )

/** `status`: the page-status handler body. */
const status = (appId: unknown = APP): StepFn =>
  adoptionStep('status', { appId }, (_p, w) =>
    Promise.resolve(answerSteamAdoptionStatus(w.deps as never, appId))
  )

/** `play-gate`: the Play-time adoption gate. */
const playGate = (): StepFn =>
  adoptionStep('play-gate', { appId: APP }, (_p, w) =>
    answerOf(gatePlayOnAdoption(new SteamGame(APP, w.deps)))
  )

/** `adoption-frame`: one `steamAdoptionState` frame from the Rust watch. */
const adoptionFrame = (payload: unknown): StepFn =>
  adoptionStep('adoption-frame', { payload }, (_p, w) => {
    if (!w.frameListener) {
      registerSteamAdoptionStateListener(
        {
          on: (_channel: string, listener: never) => {
            w.frameListener = listener
          }
        } as never,
        () => w.deps
      )
    }
    w.frameListener?.({}, payload)
    return Promise.resolve(null)
  })

/** `boot-resume`: re-registering every stored record with the Rust watch. */
const bootResume = (): StepFn =>
  adoptionStep('boot-resume', {}, (_p, w) =>
    answerOf(resumeAdoptionWatches(w.deps as never))
  )

/** `boot-migrate`: turning an older build's restart holds into records. */
const bootMigrate = (): StepFn =>
  adoptionStep('boot-migrate', {}, (_p, w) =>
    answerOf(migrateRestartHolds(w.deps as never))
  )

/**
 * `install-tail`: `install()` on the native route; the depot run is stubbed to answer `reply` (a raw
 * `steaminstall_install` reply, narrowed by the production parser) and run the route shell's `afterRun`, the adoption
 * tail, over it.
 */
const installTail = (handoff: 'manifest' | 'missing' | 'none' = 'manifest') => {
  const input = { appId: APP, handoff }
  return adoptionStep(
    'install-tail',
    input,
    (_p, w) =>
      answerOf(
        install(new SteamGame(APP, w.deps), {
          path: '',
          platformToInstall: 'Mac'
        } as unknown as InstallArgs)
      ),
    (w) => [
      jest
        .spyOn(installFlight, 'installDepotDownload')
        .mockImplementation((async (
          _g: unknown,
          _a: unknown,
          o: installFlight.InstallDepotOpts
        ) => {
          const raw =
            handoff === 'none'
              ? { result: { status: 'done' } }
              : {
                  result: { status: 'done' },
                  handoff: {
                    manifestPath:
                      handoff === 'manifest'
                        ? w.manifestAbs
                        : join(
                            w.manifestAbs,
                            '..',
                            `appmanifest_${OTHER_APP}.acf`
                          ),
                    skippedDepots: []
                  }
                }
          w.terminals.push({ name: 'depot', args: { os: o.os, reply: raw } })
          const reply = parseInstallReply(raw)
          if (o.afterRun) await o.afterRun(reply)
          return reply.result
        }) as never)
    ]
  )
}

/** `uninstall`: `uninstall()` on the native route; the native terminal is recorded with its mode. */
const uninstallStep = (): StepFn =>
  adoptionStep(
    'uninstall',
    { appId: APP },
    (_p, w) =>
      answerOf(
        uninstall(new SteamGame(APP, w.deps), {
          appName: APP,
          runner: 'steam'
        } as RemoveArgs)
      ),
    (w) => [
      jest
        .spyOn(installShims, 'steaminstallUninstallNative')
        .mockImplementation(((_d: unknown, a: { mode: string }) => {
          w.terminals.push({
            name: 'native-uninstall',
            args: { mode: a.mode }
          })
          return Promise.resolve(
            w.opts.uninstallReply ?? {
              stdout: '',
              stderr: '',
              clearPendingAdoption: true
            }
          )
        }) as never)
    ]
  )

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface CaseRun {
  seed: Partial<GoldenSeed>
  steps: GoldenStep[]
}

interface OracleCase {
  id: string
  options?: SteamLaunchOracleOptions
  run(p: SteamLaunchOracleProfile): Promise<CaseRun>
}

/** A case of one world and its steps, in order. Every adoption case is `mac-steam-managed`. */
const adoptionCase = (
  id: string,
  opts: AdoptionWorldOpts,
  steps: StepFn[],
  options?: SteamLaunchOracleOptions
): OracleCase => ({
  id,
  options,
  run: async (p) => {
    const w = adoptionWorld(p, opts)
    scriptWorld(p, w)
    const out: GoldenStep[] = []
    for (const s of steps) out.push(await s(p, w))
    return { seed: w.seed, steps: out }
  }
})

const LINUX: SteamLaunchOracleOptions = { platform: 'linux' }
const WINDOWS: SteamLaunchOracleOptions = { platform: 'win32' }

/** Steam not running when the case starts. */
const STEAM_DOWN = { steam: { running: false } }

/** The GameLib-owned install poll at the 1026 waiting edge. */
const WAITING_EDGE = {
  record: null,
  pollStatus: { installs: [{ appId: APP, delegatedToSteamClient: false }] }
}

const CASES: readonly OracleCase[] = [
  // ── Restart Steam now with a record (D-02): the tracer, then the refusals and the quit wait ──
  adoptionCase('adoption--restart-now-quits-and-relaunches', {}, [
    restartNow()
  ]),
  adoptionCase(
    'adoption--restart-refused-game-running',
    { runningAppId: Number(OTHER_APP) },
    [restartNow()]
  ),
  adoptionCase(
    'adoption--restart-refused-bridged-game-running',
    {
      bridged: [
        {
          appId: OTHER_APP,
          bottle: `GameLibSteamBridge-${OTHER_APP}`,
          phase: 'spawned'
        }
      ]
    },
    [restartNow()]
  ),
  adoptionCase(
    'adoption--restart-refused-bridged-launch-in-flight',
    {
      bridged: [
        {
          appId: OTHER_APP,
          bottle: `GameLibSteamBridge-${OTHER_APP}`,
          phase: 'in-flight'
        }
      ]
    },
    [restartNow()]
  ),
  adoptionCase('adoption--restart-refused-wrap-owed', { wrapOwed: true }, [
    restartNow()
  ]),
  adoptionCase(
    'adoption--restart-quit-wait-29999-relaunches',
    { steam: { quitAfterMs: 29_999 } },
    [restartNow()]
  ),
  adoptionCase(
    'adoption--restart-quit-wait-30000-relaunches',
    { steam: { quitAfterMs: 30_000 } },
    [restartNow()]
  ),
  adoptionCase(
    'adoption--restart-quit-wait-30001-times-out',
    { steam: { quitAfterMs: 30_001 } },
    [restartNow()]
  ),
  adoptionCase(
    'adoption--restart-steam-never-quits-probe-fails',
    { steam: { probeFails: true } },
    [restartNow()]
  ),
  adoptionCase('adoption--restart-steam-not-running-with-record', STEAM_DOWN, [
    restartNow()
  ]),
  adoptionCase('adoption--restart-two-presses-second-in-progress', {}, [
    restartNowConcurrent()
  ]),
  adoptionCase('adoption--restart-bad-appid-error', {}, [
    restartNow('not-an-app')
  ]),
  adoptionCase(
    'adoption--restart-linux-quits-and-relaunches',
    {},
    [restartNow()],
    LINUX
  ),

  // ── Restart Steam now with no record: only at the GameLib 1026 waiting edge ──
  adoptionCase('adoption--restart-no-record-no-poll', { record: null }, [
    restartNow()
  ]),
  adoptionCase(
    'adoption--restart-no-record-delegated-poll',
    {
      record: null,
      pollStatus: { installs: [{ appId: APP, delegatedToSteamClient: true }] }
    },
    [restartNow()]
  ),
  adoptionCase(
    'adoption--restart-no-record-poll-status-rejects',
    { record: null, pollStatus: 'reject' },
    [restartNow()]
  ),
  adoptionCase(
    'adoption--restart-waiting-edge-starts-steam',
    { ...WAITING_EDGE, ...STEAM_DOWN },
    [restartNow()]
  ),
  adoptionCase('adoption--restart-waiting-edge-restarts-steam', WAITING_EDGE, [
    restartNow()
  ]),
  adoptionCase(
    'adoption--restart-waiting-edge-refused-game-running',
    { ...WAITING_EDGE, runningAppId: Number(OTHER_APP) },
    [restartNow()]
  ),
  adoptionCase(
    'adoption--restart-waiting-edge-not-running-wrap-owed',
    { ...WAITING_EDGE, ...STEAM_DOWN, wrapOwed: true },
    [restartNow()]
  ),

  // ── Open Steam (D-03) ──
  adoptionCase('adoption--open-steam-mac', { signedIn: false }, [openSteam()]),
  adoptionCase(
    'adoption--open-steam-linux-raises-window',
    { signedIn: false },
    [openSteam()],
    LINUX
  ),
  adoptionCase(
    'adoption--open-steam-windows-raise-rejects',
    { signedIn: false, windowRaise: 'reject' },
    [openSteam()],
    WINDOWS
  ),
  adoptionCase('adoption--open-steam-bad-appid', {}, [openSteam('../440')]),

  // ── The page status per record state ──
  adoptionCase('adoption--status-pending-signed-in-unknown', {}, [status()]),
  adoptionCase('adoption--status-pending-signed-out', { signedIn: false }, [
    status()
  ]),
  adoptionCase('adoption--status-no-record', { record: null }, [status()]),
  adoptionCase('adoption--status-malformed-record', { record: 'malformed' }, [
    status()
  ]),
  adoptionCase('adoption--status-bad-appid', {}, [status('12345678901')]),

  // ── The watch: the Rust frame seeing Steam adopt, a signed-in reading, and the boot re-watch ──
  adoptionCase('adoption--watch-frame-adopted-clears-record', {}, [
    adoptionFrame({ appId: APP, adopted: true, signedIn: true })
  ]),
  adoptionCase('adoption--watch-frame-signed-out-noted', {}, [
    adoptionFrame({ appId: APP, adopted: false, signedIn: false }),
    adoptionFrame({ appId: APP, adopted: false, signedIn: true })
  ]),
  adoptionCase('adoption--watch-frame-malformed-dropped', {}, [
    adoptionFrame({ appId: APP, adopted: 'yes', signedIn: true })
  ]),
  adoptionCase('adoption--watch-boot-resume-watches-record', {}, [
    bootResume()
  ]),
  adoptionCase(
    'adoption--watch-boot-resume-manifest-gone-clears',
    { acf: 'none' },
    [bootResume()]
  ),
  adoptionCase(
    'adoption--watch-boot-resume-watch-rejects-keeps-record',
    { watch: 'reject' },
    [bootResume()]
  ),
  adoptionCase(
    'adoption--watch-boot-migrate-hold-to-record',
    {
      record: null,
      holds: [
        {
          appId: APP,
          steamPid: STEAM_PID,
          recordedAtMs: Date.UTC(2026, 10, 29, 11, 0, 0)
        }
      ]
    },
    [bootMigrate()]
  ),
  adoptionCase(
    'adoption--watch-boot-migrate-drain-rejects',
    { record: null, holds: 'reject' },
    [bootMigrate()]
  ),

  // ── The Play gate's four outcomes ──
  adoptionCase('adoption--play-no-record-proceeds', { record: null }, [
    playGate()
  ]),
  adoptionCase(
    'adoption--play-reading-adopted-clears-and-proceeds',
    { reading: reading({ adopted: true, evidence: 'acf-rewritten' }) },
    [playGate()]
  ),
  adoptionCase(
    'adoption--play-reading-steam-not-running-clears',
    { reading: reading({ steamRunning: false }), ...STEAM_DOWN },
    [playGate()]
  ),
  adoptionCase(
    'adoption--play-signed-out-opens-steam',
    { reading: reading({ signedIn: false }) },
    [playGate()]
  ),
  adoptionCase('adoption--play-restart-launched', {}, [playGate()]),
  adoptionCase(
    'adoption--play-restart-refused-game-running',
    { runningAppId: Number(OTHER_APP), directApplies: true },
    [playGate()]
  ),
  adoptionCase(
    'adoption--play-restart-refused-quit-timeout',
    { steam: { quitAfterMs: null } },
    [playGate()]
  ),
  adoptionCase(
    'adoption--play-restart-refused-wrap-owed-verdict-rejects',
    { wrapOwed: true, directApplies: 'reject' },
    [playGate()]
  ),
  adoptionCase(
    'adoption--play-read-fails-pid-changed-clears',
    { reading: 'reject', steam: { pid: LATER_PID } },
    [playGate()]
  ),
  adoptionCase(
    'adoption--play-read-fails-acf-unreadable-proceeds-keeps',
    { reading: 'reject', acfReadFails: true },
    [playGate()]
  ),
  adoptionCase(
    'adoption--play-read-fails-steam-rewrote-acf-clears',
    { reading: 'malformed', acf: 'steam' },
    [playGate()]
  ),
  adoptionCase(
    'adoption--play-linux-restart-launched',
    {},
    [playGate()],
    LINUX
  ),

  // ── The install adoption tail ──
  adoptionCase(
    'adoption--install-tail-installapp-ok-no-record',
    { record: null, settings: { steamExperimentalInstallApp: true } },
    [installTail()]
  ),
  adoptionCase(
    'adoption--install-tail-installapp-refused-records-and-watches',
    {
      record: null,
      settings: { steamExperimentalInstallApp: true },
      installApp: { kind: 'unavailable', reason: 'helper-not-running' },
      reading: reading({ signedIn: false })
    },
    [installTail()]
  ),
  adoptionCase(
    'adoption--install-tail-installapp-error-code-records',
    {
      record: null,
      settings: { steamExperimentalInstallApp: true },
      installApp: { kind: 'error', code: 8 }
    },
    [installTail()]
  ),
  adoptionCase('adoption--install-tail-records-and-watches', { record: null }, [
    installTail()
  ]),
  adoptionCase(
    'adoption--install-tail-already-adopted-no-record',
    { record: null, reading: reading({ adopted: true, evidence: 'helper' }) },
    [installTail()]
  ),
  adoptionCase(
    'adoption--install-tail-no-steam-pid-clears',
    { ...STEAM_DOWN },
    [installTail()]
  ),
  adoptionCase(
    'adoption--install-tail-no-manifest-no-record',
    { record: null },
    [installTail('missing')]
  ),

  // ── The unadopted native uninstall ──
  adoptionCase(
    'adoption--uninstall-unadopted-removes-directly',
    { settings: { enableSteamNativeDelete: false } },
    [uninstallStep()]
  ),
  adoptionCase(
    'adoption--uninstall-adopted-delegates',
    {
      settings: { enableSteamNativeDelete: false },
      reading: reading({ adopted: true, evidence: 'acf-rewritten' })
    },
    [uninstallStep()]
  ),
  adoptionCase(
    'adoption--uninstall-manifest-mismatch-delegates',
    { settings: { enableSteamNativeDelete: false }, record: 'other-manifest' },
    [uninstallStep()]
  )
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam launch oracle: ${FAMILY}`, () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withSteamLaunchOracleProfile(async (p) => {
      const run = await c.run(p)
      const golden = goldenCase(p, {
        family: FAMILY,
        case: c.id,
        tag: 'mac-steam-managed',
        seed: run.seed,
        steps: run.steps
      })
      writeOrCompareGolden(FAMILY, c.id, golden, MODE)
    }, c.options)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, ADOPTION_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, ADOPTION_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, ADOPTION_FLOOR)
  })
})
