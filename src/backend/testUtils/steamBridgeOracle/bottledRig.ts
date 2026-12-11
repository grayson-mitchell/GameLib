/**
 * The bottled rig for the bottled-Steam launch oracle (Phase 96.3-01): what the real `tellBottledSteamToLaunch` runs over,
 * built from the profile's fake HOME and its fake clock.
 *
 * What is real: `createSteamBottle` (readiness, the bottle row's name, the composed bottle settings), the bottle's files
 * under the fake HOME (`cxbottle.conf`, `steam.exe`, the game's folder), `createBottleProcessMonitors` and
 * `createBottledSteamRaiser` (platform `darwin`, the profile's clock), the library mirror and the real Steam bottle config
 * store inside the profile.
 *
 * What is scripted, and nothing real runs (T-96.3-01): no wine, no `ps`, no `osascript`. `spawnAsync` answers the monitor's
 * `ps -axo pid=,command=` from a queue (one entry per poll) and the raise loop's `osascript -e <script>` from a queue (one
 * answer per attempt); a spawn the case did not script (an empty queue, or any other command) rejects by name and is
 * noted as a violation the recorder fails the case on, because the code under test swallows a failed spawn as a miss.
 * `runWineCommand` is a recorder that resolves, or rejects with the case's message. The window raiser, `appState.hide` and
 * `sendFrontendMessage` are recorders. Every sleep runs on the profile's fake clock, so a tick is `profile.advance(<cadence>)`
 * and a flush of the promise chains that follow it, never a real wait.
 *
 * `events` is the one ordered timeline of everything the code did: the status frames it pushed, the wine command (its
 * parts, options and the full composed settings), each `ps` and `osascript` spawn (the raise script verbatim and its
 * answer), `hide` and the window raise, each with the virtual time. Listing lines may spell `<HOME>` for the profile root;
 * it is replaced when the line is answered, so a case table is profile-independent and the goldens carry `<HOME>`
 * (T-95-05, T-96.3-02).
 */
import { mkdirSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import { logError, logInfo, logWarning } from 'backend/logger'
import { createScriptedRunner } from 'backend/testUtils/scriptedRunner'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import {
  createBottledSteamRaiser,
  type BottledSteamDeps,
  type BottledSteamRaiser
} from 'backend/storeManagers/steam/bottledSteam'
import {
  createBottleProcessMonitors,
  type BottleProcessMonitors
} from 'backend/storeManagers/steam/bottleProcessMonitor'
import { createSteamBottle } from 'backend/storeManagers/steam/bottle'
import { DEFAULT_STEAM_BOTTLE_NAME } from 'backend/storeManagers/steam/constants'
import { getBottleDir } from 'backend/enginewine/twin'
import { stopBridgeSession } from 'backend/storeManagers/steam/bridge/bridgeStopProbe'
import {
  PINNED_NOW_MS,
  seedFiles,
  type SteamBridgeOracleProfile
} from './harness'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'
import type { SpawnAsync } from 'backend/spawnAsync'
import type { SendFrontendMessage } from 'backend/host/frontendMessage'
import type { SteamGameInfo } from 'common/types/steam'

/** The app the bottled cases run for: a synthetic numeric id. */
export const BOTTLED_APP = '200510'

/** The game's folder under `steamapps/common`, and its exe. */
export const BOTTLED_INSTALLDIR = 'Launch Fixture Game'
export const BOTTLED_EXE = 'Game.exe'

/**
 * The monitor's poll cadence and the raise loop's sleep (their own constants, neither exported). A case never passes a
 * cadence, so a change of either changes the goldens, which is the point.
 */
export const BOTTLED_TICK_MS = 1500

/** `<HOME>/Library/Application Support/CrossOver/Bottles`: where the bottles live. */
export const bottlesRootOf = (home: string): string =>
  join(home, 'Library', 'Application Support', 'CrossOver', 'Bottles')

/** The Steam root inside a bottle, relative to the bottle's folder (a win64 prefix). */
const STEAM_ROOT = ['drive_c', 'Program Files (x86)', 'Steam'] as const

/** An unrelated process of the host, as `ps` prints it. */
export const BOTTLED_UNRELATED =
  '   100 /Applications/Safari.app/Contents/MacOS/Safari'

/** The game's exe as CrossOver's wrapper prints it: a `C:\` path under the game's folder. */
export const bottledGameLine = (
  pid: number,
  options: { installdir?: string; exe?: string } = {}
): string =>
  `  ${pid} C:\\Program Files (x86)\\Steam\\steamapps\\common\\${
    options.installdir ?? BOTTLED_INSTALLDIR
  }\\${options.exe ?? BOTTLED_EXE}`

/**
 * One poll's answer: `ps` answers with those lines, or rejects with `psFails`. A failed `ps` is followed by the monitor's
 * `pgrep -lf .` fallback (the listing helper tries it before it rethrows the `ps` error): `pgrep` lines answer it, `pgrep`
 * absent rejects it ("pgrep unavailable").
 */
export type BottledListingEntry =
  | { ps: string[] }
  | { psFails: string; pgrep?: string[] }

/** One `osascript` attempt's answer: its stdout, or a rejection with that message. */
export type BottledOsascriptAnswer = string | { rejects: string }

/** What a case seeds besides the defaults. */
export interface BottledRigOptions {
  /** The row's `bottleName`. Omitted: the row has none and the default bottle name applies. */
  bottleName?: string
  /** `steam.exe` is inside the bottle (default true). False leaves a bottle with `cxbottle.conf` only. */
  steamExe?: boolean
  /** The library has an entry for the app, with an `install_path` inside the bottle (default true). */
  library?: boolean
  /** `runWineCommand` rejects with this message (default it resolves). */
  wineRejects?: string
  /** Contents of the bottled Steam client's three log files, seeded under the bottle (default none of them exists). */
  logs?: BottledLogFiles
}

/** The three Steam client log files the waiting-for-Steam check reads, as whole-file contents. */
export interface BottledLogFiles {
  bootstrap?: string
  console?: string
  login?: string
}

/** The log file names inside `Steam/logs`, by the key `BottledLogFiles` uses. */
const LOG_FILE_NAMES = {
  bootstrap: 'bootstrap_log.txt',
  console: 'console_log.txt',
  login: 'steamui_login.txt'
} as const

const two = (n: number): string => String(n).padStart(2, '0')

/**
 * One Steam client log line, `[YYYY-MM-DD HH:MM:SS] <text>`, stamped `offsetMs` from the pinned clock. The harness pins
 * `TZ=UTC`, and the classifier parses the stamp as local time, so the stamp is the UTC time of the instant.
 */
export function bottledLogLine(offsetMs: number, text: string): string {
  const d = new Date(PINNED_NOW_MS + offsetMs)
  const stamp = `${d.getUTCFullYear()}-${two(d.getUTCMonth() + 1)}-${two(d.getUTCDate())} ${two(d.getUTCHours())}:${two(d.getUTCMinutes())}:${two(d.getUTCSeconds())}`
  return `[${stamp}] ${text}`
}

/** `lines` as one log file's content (newline-terminated). */
export const bottledLogFile = (...lines: string[]): string =>
  lines.length === 0 ? '' : `${lines.join('\n')}\n`

/** The seeded log files, as `seedFiles` takes them (paths relative to `<HOME>`). */
function logSeedFiles(
  bottle: string,
  logs: BottledLogFiles | undefined
): Record<string, string> {
  const out: Record<string, string> = {}
  for (const key of ['bootstrap', 'console', 'login'] as const) {
    const content = logs?.[key]
    if (content === undefined) continue
    out[
      `Library/Application Support/CrossOver/Bottles/${bottle}/${STEAM_ROOT.join('/')}/logs/${LOG_FILE_NAMES[key]}`
    ] = content
  }
  return out
}

/** One thing the code did, in order, with the virtual time. */
interface BottledEvent {
  atMs: number
  kind: 'frame' | 'wine' | 'ps' | 'osascript' | 'hide' | 'raise'
  detail: unknown
}

/** One captured `backend/logger` call. */
interface BottledLog {
  level: 'info' | 'warn' | 'error'
  message: string
}

/** What a case's golden holds of its seed. */
export interface BottledSeedView {
  config: unknown
  library: unknown
  stores: Record<string, unknown>
  files: Record<string, string>
}

export interface BottledRig {
  readonly deps: BottledSteamDeps
  readonly monitors: BottleProcessMonitors
  readonly raiser: BottledSteamRaiser
  /** What the case starts from, as the golden's seed (paths spelled `<HOME>`). */
  readonly seed: BottledSeedView
  /** The Steam bottle config store's three readiness-relevant keys, as the code under test left them. */
  bottleStore(): Record<string, unknown>
  /** The bottle's own name for this case (the row's, or the default). */
  readonly bottleName: string
  /** Queues the answers of the next `ps` polls, one entry each. */
  pushPs(...entries: BottledListingEntry[]): void
  /** Queues the answers of the next `osascript` attempts, one each. */
  pushOsascript(...answers: BottledOsascriptAnswer[]): void
  /** Entries queued and not yet consumed, as `ps 1, osascript 2` (empty when all were). */
  pending(): string
  /** Spawns the case did not script since the last call; a non-empty list fails the case. */
  takeViolations(): string[]
  /** The ordered timeline since the last call. */
  takeEvents(): BottledEvent[]
  /** The `backend/logger` calls since the last call, in call order across the three levels. */
  takeLogs(): BottledLog[]
  /** One tick: advances the clock `ms` and lets every promise chain it started settle. */
  advance(ms: number): Promise<void>
  /** Lets every promise chain settle (no timer moves). */
  flush(): Promise<void>
  /**
   * Starts the real monitor for `appId` (default the bottled app) the way `tellBottledSteamToLaunch` does: the install path
   * (default the game's folder in the case's bottle) and the bottle's folder. Answers whether a monitor started.
   */
  startMonitor(options?: BottledMonitorStart): boolean
  /** Lets every promise chain of the started monitors settle, including their real log-file reads, without moving time. */
  settleMonitors(): Promise<void>
  /** One tick of the monitors: advances the clock `ms`, then settles them. */
  advanceMonitors(ms: number): Promise<void>
  /** Replaces the content of the seeded Steam log files named in `files` (writes them if absent). */
  writeLogs(files: BottledLogFiles): void
  /** The runs-for-me map the store holds (the real store inside the profile). */
  runsForMe(): unknown
  /** The real `stopBridgeSession` for `appId`, the Rust session stop answering `{ stopped: false }`. */
  stopSession(appId?: string): Promise<boolean>
  /** Cancels the raise loops and every monitor, so nothing outlives the case. */
  dispose(): void
}

/** What `startMonitor` takes. */
export interface BottledMonitorStart {
  appId?: string
  /** The install path, `<HOME>` standing for the profile root. Default the game's folder in the case's bottle. */
  installPath?: string
  /** The bottle the monitor watches. Default the case's bottle. */
  bottleName?: string
  /** The poll cadence (default the monitor's own 1,500 ms). */
  pollIntervalMs?: number
}

/** `<HOME>` spelled out in `text` for the profile. */
const spell = (text: string, home: string): string =>
  text.split('<HOME>').join(home)

/** A plain, JSON-safe copy of a value. */
const plain = (value: unknown): unknown =>
  value === undefined ? null : (JSON.parse(JSON.stringify(value)) as unknown)

/** The text a `backend/logger` argument stands for (a message, or `[message, error]`). */
const describeLog = (arg: unknown): string =>
  Array.isArray(arg) ? arg.map((part) => String(part)).join(' | ') : String(arg)

/** The seeded wine the global settings name: not CrossOver, so the bottle row's CrossOver wine visibly wins. */
const GLOBAL_WINE = {
  bin: '<HOME>/Games/Wine/bin/wine',
  name: 'Global Wine',
  type: 'wine'
}

/** The wine the Steam bottle's row names: a CrossOver install whose `bin` lives in the fake HOME. */
const BOTTLE_WINE = {
  bin: '<HOME>/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine',
  name: 'CrossOver 25.0',
  type: 'crossover',
  wineserver:
    '<HOME>/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineserver'
}

/** The CrossOver `bin` directory the locator facade answers (nothing is read from it). */
const CROSSOVER_BIN_DIR =
  '<HOME>/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'

/** The global settings `config.getSettings()` answers. */
const GLOBAL_SETTINGS = {
  wineVersion: GLOBAL_WINE,
  winePrefix: '<HOME>/Games/Prefixes/default',
  enableEsync: true,
  showFps: false
}

/**
 * The files of a bottle under the fake HOME: `cxbottle.conf` (a win64 prefix), the Steam client when `steamExe` and the
 * game's own folder with its exe. Returned in the shape `seedFiles` takes (paths relative to `<HOME>`).
 */
export function bottleFiles(
  bottle: string,
  options: { steamExe?: boolean; installdir?: string; exe?: string } = {}
): Record<string, string> {
  const root = `Library/Application Support/CrossOver/Bottles/${bottle}`
  const steam = `${root}/${STEAM_ROOT.join('/')}`
  const files: Record<string, string> = {
    [`${root}/cxbottle.conf`]: '[Bottle]\n"WineArch" = "win64"\n'
  }
  if (options.steamExe !== false) files[`${steam}/steam.exe`] = 'MZ steam'
  files[
    `${steam}/steamapps/common/${options.installdir ?? BOTTLED_INSTALLDIR}/${
      options.exe ?? BOTTLED_EXE
    }`
  ] = 'MZ game'
  return files
}

/** The `install_path` of the game's folder inside `bottle`, with `<HOME>` standing for the profile root. */
export const bottledInstallPath = (
  bottle: string,
  installdir: string = BOTTLED_INSTALLDIR
): string =>
  `<HOME>/Library/Application Support/CrossOver/Bottles/${bottle}/${STEAM_ROOT.join('/')}/steamapps/common/${installdir}`

/**
 * The bottled rig over `profile`: a seeded `GameLibSteam` (or custom-named) bottle, the Steam bottle row in the profile's
 * steam store, a library entry for `BOTTLED_APP`, and the deps `tellBottledSteamToLaunch` reads, over scripted spawns.
 */
export function createBottledRig(
  profile: SteamBridgeOracleProfile,
  options: BottledRigOptions = {}
): BottledRig {
  const home = profile.home
  const bottleName = options.bottleName ?? DEFAULT_STEAM_BOTTLE_NAME

  // ---- the seed: files in the fake HOME, the bottle row in the real store, the library entry ----
  const files = seedFiles(profile, {
    ...bottleFiles(bottleName, { steamExe: options.steamExe }),
    ...logSeedFiles(bottleName, options.logs)
  })
  const row: Record<string, unknown> = {
    ...(options.bottleName !== undefined
      ? { bottleName: options.bottleName }
      : {}),
    wineCrossoverBottle: bottleName,
    wineVersion: BOTTLE_WINE
  }
  const store = profile.stores.steam.steamBottleConfigStore as unknown as {
    set(key: string, value: unknown): void
    get_nodefault(key: string): unknown
  }
  for (const [key, value] of Object.entries(row)) {
    store.set(key, JSON.parse(spell(JSON.stringify(value), home)) as unknown)
  }
  // The row's own file is part of the seed: baseline the profile again so a step's `files.created` shows only what the code
  // under test wrote.
  seedFiles(profile, {})
  const steamSession = createTestSteamSession()
  const entry =
    options.library === false
      ? null
      : {
          runner: 'steam',
          app_name: BOTTLED_APP,
          title: BOTTLED_INSTALLDIR,
          install: { install_path: bottledInstallPath(bottleName) }
        }
  if (entry) {
    steamLibraryTestHandle(steamSession.libraryState).set(
      BOTTLED_APP,
      JSON.parse(spell(JSON.stringify(entry), home)) as unknown as SteamGameInfo
    )
  }

  // ---- the scripted spawns and the recorders ----
  const events: BottledEvent[] = []
  const violations: string[] = []
  const psQueue: BottledListingEntry[] = []
  /** The answer of the `pgrep` fallback a failed `ps` is followed by (consumed by the next `pgrep` spawn). */
  let pgrepNext: string[] | null | 'none' = 'none'
  const osaQueue: BottledOsascriptAnswer[] = []
  const note = (kind: BottledEvent['kind'], detail: unknown): void => {
    events.push({ atMs: profile.atMs(), kind, detail: plain(detail) })
  }

  const spawnAsync: SpawnAsync = (command, args) => {
    if (command === 'ps') {
      const next = psQueue.shift()
      if (!next) {
        violations.push(`unscripted ps listing: ${args.join(' ')}`)
        note('ps', {
          command,
          args: [...args],
          outcome: 'rejected: unscripted ps listing'
        })
        return Promise.reject(new Error('unscripted ps listing'))
      }
      if ('psFails' in next) {
        note('ps', {
          command,
          args: [...args],
          outcome: `rejected: ${next.psFails}`
        })
        pgrepNext = next.pgrep ?? null
        return Promise.reject(new Error(next.psFails))
      }
      note('ps', {
        command,
        args: [...args],
        outcome: `answered ${next.ps.length} lines`
      })
      return Promise.resolve({
        code: 0,
        stdout: next.ps.map((line) => spell(line, home)).join('\n'),
        stderr: ''
      })
    }
    if (command === 'pgrep') {
      // The listing helper's fallback, made right after a failed `ps` of the same poll; any other `pgrep` was not scripted.
      if (pgrepNext === 'none') {
        violations.push(`unscripted command: ${command}`)
        note('ps', {
          command,
          args: [...args],
          outcome: 'rejected: unscripted command pgrep'
        })
        return Promise.reject(new Error('unscripted command: pgrep'))
      }
      const lines = pgrepNext
      pgrepNext = 'none'
      if (lines === null) {
        note('ps', {
          command,
          args: [...args],
          outcome: 'rejected: pgrep unavailable'
        })
        return Promise.reject(new Error('pgrep unavailable'))
      }
      note('ps', {
        command,
        args: [...args],
        outcome: `answered ${lines.length} lines`
      })
      return Promise.resolve({
        code: 0,
        stdout: lines.map((line) => spell(line, home)).join('\n'),
        stderr: ''
      })
    }
    if (command === 'osascript') {
      const script = String(args[1] ?? '')
      const next = osaQueue.shift()
      if (next === undefined) {
        violations.push(`unscripted osascript: ${script.split('\n')[0] ?? ''}`)
        note('osascript', {
          args: [args[0] ?? null],
          script,
          outcome: 'rejected: unscripted osascript'
        })
        return Promise.reject(new Error('unscripted osascript'))
      }
      if (typeof next === 'object') {
        note('osascript', {
          args: [args[0] ?? null],
          script,
          outcome: `rejected: ${next.rejects}`
        })
        return Promise.reject(new Error(next.rejects))
      }
      note('osascript', {
        args: [args[0] ?? null],
        script,
        outcome: `answered ${JSON.stringify(next)}`
      })
      return Promise.resolve({ code: 0, stdout: next, stderr: '' })
    }
    violations.push(`unscripted command: ${command}`)
    note('ps', {
      command,
      args: [...args],
      outcome: `rejected: unscripted command ${command}`
    })
    return Promise.reject(new Error(`unscripted command: ${command}`))
  }

  const sendFrontendMessage = ((channel: string, ...args: unknown[]) => {
    note('frame', { channel, args })
    return true
  }) as unknown as SendFrontendMessage

  const windowRaiser = {
    raise: (
      _deps: unknown,
      opts: { context: string; pids?: string[]; processNames?: string[] }
    ): Promise<void> => {
      note('raise', {
        context: opts.context,
        pids: opts.pids ?? null,
        processNames: opts.processNames ?? null
      })
      return Promise.resolve()
    }
  }

  const runWineCommand = (
    args: Record<string, unknown>
  ): Promise<{ stdout: string; stderr: string; code: number }> => {
    note('wine', {
      commandParts: args.commandParts,
      wait: args.wait ?? null,
      protonVerb: args.protonVerb ?? null,
      skipPrefixCheckIKnowWhatImDoing:
        args.skipPrefixCheckIKnowWhatImDoing ?? null,
      startFolder: args.startFolder ?? null,
      gameSettings: args.gameSettings
    })
    return options.wineRejects !== undefined
      ? Promise.reject(new Error(options.wineRejects))
      : Promise.resolve({ stdout: '', stderr: '', code: 0 })
  }

  // ---- the real bottle helpers, monitors and raiser, over the fake HOME and the fake clock ----
  const crossover = {
    resolveCrossoverBinDir: () => spell(CROSSOVER_BIN_DIR, home),
    resolveCrossoverBinDirAsync: () =>
      Promise.resolve(spell(CROSSOVER_BIN_DIR, home))
  }
  const settings = JSON.parse(
    spell(JSON.stringify(GLOBAL_SETTINGS), home)
  ) as unknown
  const paths = { userHome: home }
  const steamBottle = createSteamBottle({
    crossover,
    stores: profile.stores,
    config: { getSettings: () => settings } as never,
    paths
  })
  const monitors = createBottleProcessMonitors({ clock: profile.clock })
  const raiser = createBottledSteamRaiser({
    clock: profile.clock,
    platform: 'darwin'
  })

  const deps = {
    steamLaunchRuntime: { raiser, monitors },
    steamSession,
    steamBottle,
    paths,
    stores: profile.stores,
    appState: {
      hide: () => {
        note('hide', null)
      }
    },
    spawnAsync,
    // The monitor reaches processes only through `spawnAsync`; this runner fails any call by name.
    runner: createScriptedRunner([]),
    windowRaiser,
    sendFrontendMessage,
    commandRunner: { runWineCommand }
  } as unknown as BottledSteamDeps

  // ---- the log capture: the three `backend/logger` mocks the recorder installs ----
  const logMocks = {
    info: logInfo as unknown as jest.Mock<unknown, [unknown]>,
    warn: logWarning as unknown as jest.Mock<unknown, [unknown]>,
    error: logError as unknown as jest.Mock<unknown, [unknown]>
  }
  const seen = {
    info: logMocks.info.mock.calls.length,
    warn: logMocks.warn.mock.calls.length,
    error: logMocks.error.mock.calls.length
  }

  // `setImmediate` is not faked by the harness: it runs after every pending microtask has run.
  const flush = async (): Promise<void> => {
    for (let i = 0; i < 3; i++) {
      await new Promise<void>((resolve) => setImmediate(resolve))
    }
  }

  // The apps a monitor was started for, so the settle loop knows whose phase to watch.
  const startedApps = new Set<string>()

  // A monitor is idle when it is asleep on the clock (one pending timer) or over. A live monitor with no pending timer is
  // between a wake and its next sleep: reading the Steam log files (real, asynchronous file I/O no `setImmediate` count
  // bounds) or still chaining promises.
  const settleMonitors = async (): Promise<void> => {
    for (let i = 0; i < 2000; i++) {
      await new Promise<void>((resolve) => setImmediate(resolve))
      const busy =
        profile.clock.pendingCount() === 0 &&
        [...startedApps].some(
          (id) => monitors.getBottleProcessMonitorPhase(id) !== null
        )
      if (i >= 2 && !busy) return
    }
    throw new Error('a bottle monitor never went idle')
  }

  return {
    deps,
    monitors,
    raiser,
    bottleName,
    seed: {
      config: plain(settings),
      library: entry,
      stores: { steam_bottle_config: row },
      files
    },
    bottleStore: () => ({
      bottleName: store.get_nodefault('bottleName') ?? null,
      wineCrossoverBottle: store.get_nodefault('wineCrossoverBottle') ?? null,
      provisioned: store.get_nodefault('provisioned') ?? null
    }),
    pushPs: (...entries) => {
      psQueue.push(...entries)
    },
    pushOsascript: (...answers) => {
      osaQueue.push(...answers)
    },
    pending: () =>
      [
        psQueue.length > 0 ? `ps ${psQueue.length}` : '',
        osaQueue.length > 0 ? `osascript ${osaQueue.length}` : ''
      ]
        .filter(Boolean)
        .join(', '),
    takeViolations: () => violations.splice(0),
    takeEvents: () => events.splice(0),
    takeLogs: () => {
      const entries: Array<BottledLog & { order: number }> = []
      for (const level of ['info', 'warn', 'error'] as const) {
        const mock = logMocks[level]
        mock.mock.calls.slice(seen[level]).forEach((call, i) => {
          entries.push({
            level,
            message: describeLog(call[0]),
            order: mock.mock.invocationCallOrder[seen[level] + i] ?? 0
          })
        })
        seen[level] = mock.mock.calls.length
      }
      return entries
        .sort((a, b) => a.order - b.order)
        .map(({ level, message }) => ({ level, message }))
    },
    async advance(ms) {
      profile.advance(ms)
      await flush()
    },
    flush,
    startMonitor: (start = {}) => {
      const appId = start.appId ?? BOTTLED_APP
      startedApps.add(appId)
      const installPath = spell(
        start.installPath ?? bottledInstallPath(bottleName),
        home
      )
      const handle = monitors.startBottleProcessMonitor(deps as never, {
        appId,
        installPath,
        bottleDir: getBottleDir(paths, start.bottleName ?? bottleName),
        ...(start.pollIntervalMs !== undefined
          ? { pollIntervalMs: start.pollIntervalMs }
          : {})
      })
      return handle !== null
    },
    settleMonitors,
    async advanceMonitors(ms) {
      profile.advance(ms)
      await settleMonitors()
    },
    writeLogs: (logFiles) => {
      for (const [rel, content] of Object.entries(
        logSeedFiles(bottleName, logFiles)
      )) {
        const file = join(home, ...rel.split('/'))
        mkdirSync(dirname(file), { recursive: true })
        writeFileSync(file, content)
      }
    },
    runsForMe: () =>
      plain(profile.stores.runsForMe.runsForMeStore.get('games', {})),
    stopSession: (appId = BOTTLED_APP) => {
      profile.scriptRust('steambridge_session_stop', { stopped: false })
      const handle = {
        appId,
        deps: {
          requestRustInvoke: profile.requestRustInvoke,
          steamLaunchRuntime: { monitors }
        }
      } as unknown as SteamGameHandle
      return stopBridgeSession(handle)
    },
    dispose: () => {
      raiser.cancelRaiseLoops()
      monitors.stopAllBottleProcessMonitors()
    }
  }
}
