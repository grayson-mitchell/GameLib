/**
 * The head rig for the bridged Play's launch head (Phase 97-01): the `SteamGameHandle` that `launchBridgeGame` (the G26
 * gate, `launchBridgeGameBody` and `fireBridgeWineLaunch`) runs over, built from the profile's fake HOME and its scripted
 * Rust seam. It rebuilds, for the head that stays TypeScript until 97 ports it, what the 96-20 `launchRig.ts` was for the
 * launch body (deleted in 96.2-16 with the body's recorder; read it with `git show 44f690feed^:src/backend/testUtils/
 * steamBridgeOracle/launchRig.ts`).
 *
 * What is scripted, and what is recorded (T-97-01):
 * - Every rustInvoke goes through the harness: an unscripted channel rejects by name and fails the case. The recorder
 *   scripts each channel the head reaches; the rig scripts none of them.
 * - The wine command runner records every `runWineCommand` the head makes (the known-fix verbs, the DLL-override
 *   registry write, the DRM registry writes) and answers `code 0` unless the case says otherwise. The wine launch itself
 *   is the Rust op's since 96.2-16, so no launch wine command is ever recorded here.
 * - `drmLaunchSetup` (97.1's) is scripted: the rig records the input the head hands it and answers what the case says.
 * - The connectivity answer is the case's: the recorder mocks `backend/connectivityNow` (so no DNS lookup runs, ever)
 *   and the rig's online monitor says the same thing for the readers that ask the monitor.
 * - No process runs: there is no `spawnAsync`, so a head step that tried to spawn one rejects as unscripted.
 *
 * The per-game bridge bottle is a directory tree inside the profile's fake HOME. The dialog ack ids the real table draws
 * at random are counted (`ack-1`, ...) so a golden holds the same bytes every run.
 */
import { existsSync, readFileSync, readdirSync } from 'fs'
import { join, relative, sep } from 'path'
import type { GameInfo, GameSettings, WineInstallation } from 'common/types'
import { seedFiles, type SteamBridgeOracleProfile } from './harness'
import { seedBridgeBottle } from './fixtureTrees'
import { createDisplayAcks } from 'backend/dialog/displayAck'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestOnlineMonitor } from 'backend/testUtils/testOnlineMonitor'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestHostServices } from 'backend/testUtils/testHostServices'
import { stubRustScan } from 'backend/storeManagers/steam/bridge/__tests__/fixtures/stubRustScan'
import type { ScanOp } from 'backend/scanners/scanTypes'
import type { ManagerDeps } from 'backend/services/types'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'

/** The app the head cases run for: a synthetic numeric id, the per-game bottle is `GameLibSteamBridge-<it>`. */
export const HEAD_APP = '206060'

/** The game's folder name under `steamapps/common`, and its exe. */
const HEAD_INSTALLDIR = 'Launch Fixture Game'
const HEAD_EXE = 'LaunchFixture.exe'

/** A wine installation that exists nowhere: the global default the launch settings are built from. */
const FIXTURE_WINE: WineInstallation = {
  bin: '/fixed/crossover/bin/wine',
  name: 'CrossOver (fixture)',
  type: 'crossover',
  wineserver: '/fixed/crossover/bin/wineserver'
}

/** The per-game bottle name of an app. */
const headBottleNameOf = (appId: string): string =>
  `GameLibSteamBridge-${appId}`

/** `<HOME>/Library/Application Support/CrossOver/Bottles`: where the per-game bottles live. */
const bottlesRootOf = (home: string): string =>
  join(home, 'Library', 'Application Support', 'CrossOver', 'Bottles')

/** A recorded `runWineCommand`: a known-fix verb, a registry write. The launch's own wine spawn is the op's. */
interface RecordedWineCommand {
  commandParts: string[]
  startFolder: string | null
  wait: boolean | null
  protonVerb: string | null
  skipPrefixCheckIKnowWhatImDoing: boolean | null
  /** The settings the command runs under, reduced to the members that decide the run. */
  gameSettings: {
    wineVersion: Pick<WineInstallation, 'bin' | 'name' | 'type' | 'wineserver'>
    wineCrossoverBottle: string | null
    winePrefix: string | null
    env: Array<{ key: string; value: string }>
  }
}

/** A recorded `drmLaunchSetup`: the input the head hands the DRM-mode setup (97.1's). */
interface RecordedDrmSetup {
  appId: string
  appFolder: string
  bottleName: string
  exePath: string
  installRoot: string
  installdir: string
  drmWrapper: string | null
  cegMarkers: string[]
  drmExe: string
}

/** What `runWineCommand` answers for one command. */
interface WineAnswer {
  code?: number
  stderr?: string
}

/** What a head case scripts besides the Rust replies it sets on the profile. */
export interface HeadScript {
  /** The app. Default {@link HEAD_APP}. */
  appId?: string
  /** The library title. Default `Launch Fixture`. */
  title?: string
  /** The Play's own connectivity reading (G25). Default online. */
  offline?: boolean
  /** The global settings the launch settings are built from. */
  settings?: Partial<GameSettings>
  /** What `drmLaunchSetup` answers. Default `not-applicable` (the TCP arm). */
  drmSetup?:
    | { status: 'not-applicable' }
    | { status: 'error'; step: string; cause: string }
  /** What the head's wine commands answer, by order (default `code 0`). */
  wine?: (parts: readonly string[], index: number) => WineAnswer
  /**
   * The bottle facts the op payload carries cannot be read: `persistedWineBins` throws when `bridgeBottleFacts` asks for
   * it (and only then), so a head step throws after the engine is chosen and before the op is called.
   */
  factsReadThrows?: boolean
}

export interface HeadRig {
  handle: SteamGameHandle
  deps: ManagerDeps
  /** Every wine command since the last take. */
  takeWineCommands(): RecordedWineCommand[]
  /** Every DRM setup call since the last take. */
  takeDrmSetups(): RecordedDrmSetup[]
  /** How many times the head raised the main window since the last take. */
  takeWindowRaises(): number
}

/** The scan channels the head's DRM probe reads, answered over the fake HOME's real files by the shared stub. */
const SCAN_CHANNELS = [
  'scan_contained_real',
  'scan_steamstub_section',
  'scan_steam_drm',
  'scan_pe_imported_dlls'
] as const

/**
 * Scripts the scan channels the head reads (`detectLaunchDrmWrapper`, the CEG marker read) over the real files of the
 * profile, so a `.bind` exe is told from a plain one. The harness records each call in the step's `rust` list.
 */
export function scriptHeadScans(profile: SteamBridgeOracleProfile): void {
  for (const channel of SCAN_CHANNELS) {
    profile.scriptRust(channel, (args: unknown) =>
      stubRustScan(channel as ScanOp, (args as [Record<string, string>])[0])
    )
  }
}

export interface HeadBottleOptions {
  /**
   * The text of the exe. Default `MZ` and a plain marker: the scan stub the rig uses reads the file as text, so a
   * `.bind` marker makes it a SteamStub exe and a CEG marker a CEG one. No real PE is written (a golden's seed holds
   * text, and the Rust replay seeds the same bytes).
   */
  exe?: string
  /** Leave the exe out of the tree: the bottle is ready, the exe is gone. */
  omitExe?: boolean
  /** Extra files in the game folder, as text. */
  files?: Record<string, string>
}

/**
 * Seeds the per-game bridge bottle with the game folder and its exe, returns the exe's absolute path and the
 * `seed.files` a golden case holds. The caller runs `seedFiles(profile, {})` afterwards so the first recorded step does
 * not report the tree as created.
 */
export function seedHeadBottle(
  profile: SteamBridgeOracleProfile,
  appId: string = HEAD_APP,
  options: HeadBottleOptions = {}
): { exePath: string; seed: Record<string, string> } {
  const tree = seedBridgeBottle(profile.home, appId, {
    installdir: HEAD_INSTALLDIR,
    files: {
      ...(options.omitExe
        ? {}
        : { [HEAD_EXE]: options.exe ?? 'MZ launch fixture exe\n' }),
      ...(options.files ?? {})
    }
  })
  const root = join(bottlesRootOf(profile.home), headBottleNameOf(appId))
  const seed: Record<string, string> = {}
  const walk = (dir: string): void => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else {
        seed[relative(profile.home, full).split(sep).join('/')] = readFileSync(
          full,
          'utf8'
        )
          .split(profile.home)
          .join('<HOME>')
      }
    }
  }
  walk(root)
  return {
    exePath: join(tree.gameDir, HEAD_EXE),
    seed: Object.fromEntries(
      Object.entries(seed).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    )
  }
}

/** Where the app's exe lives in its per-game bottle, whether or not the tree is seeded. */
export function headExePath(
  profile: SteamBridgeOracleProfile,
  appId: string = HEAD_APP
): string {
  return join(
    bottlesRootOf(profile.home),
    headBottleNameOf(appId),
    'drive_c',
    'Program Files (x86)',
    'Steam',
    'steamapps',
    'common',
    HEAD_INSTALLDIR,
    HEAD_EXE
  )
}

/** The paths the head reads: the user's home is the profile's, the app folder is `<userData>`. */
function headPaths(profile: SteamBridgeOracleProfile) {
  return createTestAppPaths(profile.userData, {
    userHome: profile.home,
    appFolder: profile.userData,
    gamesConfigPath: join(profile.userData, 'GamesConfig')
  } as never)
}

const relFromHome = (profile: SteamBridgeOracleProfile, abs: string): string =>
  relative(profile.home, abs).split(sep).join('/')

/** The per-title config file the head reads the overlay choice and the per-game env from. */
function gameConfigFile(
  profile: SteamBridgeOracleProfile,
  appId: string
): string {
  return join(headPaths(profile).gamesConfigPath, `${appId}.json`)
}

/** Reads the title's stored config entry from the fake HOME (the seeded file), or `{}` when none is seeded. */
function readGameConfigEntry(
  profile: SteamBridgeOracleProfile,
  appId: string
): Record<string, unknown> {
  const file = gameConfigFile(profile, appId)
  if (!existsSync(file)) return {}
  const doc = JSON.parse(readFileSync(file, 'utf8')) as Record<string, unknown>
  return (doc[appId] ?? {}) as Record<string, unknown>
}

/** Merges `patch` into the title's stored config file (the overlay choice and the per-game env share it). */
function writeGameConfigEntry(
  profile: SteamBridgeOracleProfile,
  appId: string,
  patch: Record<string, unknown>
): Record<string, string> {
  const current = readGameConfigEntry(profile, appId)
  const merged: Record<string, unknown> = { ...current, ...patch }
  // A fixed key order, so two helpers writing in either order give the same bytes.
  const ordered: Record<string, unknown> = {}
  for (const key of ['steamOverlayOverride', 'enviromentOptions']) {
    if (key in merged) ordered[key] = merged[key]
  }
  for (const key of Object.keys(merged)) {
    if (!(key in ordered)) ordered[key] = merged[key]
  }
  const rel = relFromHome(profile, gameConfigFile(profile, appId))
  return seedFiles(profile, {
    [rel]: `${JSON.stringify({ [appId]: ordered }, null, 2)}\n`
  })
}

/**
 * Writes the title's stored config with the Steam overlay switched `off` (or `on`): the user's own per-game choice, so
 * the TCP launch carries no overlay payload and the overlay preparation (97.2's) stays out of the case. Returns the
 * `seed.files` entry a golden holds.
 */
export function seedOverlayOverride(
  profile: SteamBridgeOracleProfile,
  appId: string,
  value: 'off' | 'on'
): Record<string, string> {
  return writeGameConfigEntry(profile, appId, { steamOverlayOverride: value })
}

/**
 * Writes the title's per-game environment variables (Settings > Advanced > Environment variables) into its stored config:
 * the head reads them through the rig's game config. Returns the `seed.files` entry a golden holds.
 */
export function seedGameEnv(
  profile: SteamBridgeOracleProfile,
  appId: string,
  env: ReadonlyArray<{ key: string; value: string }>
): Record<string, string> {
  return writeGameConfigEntry(profile, appId, {
    enviromentOptions: env.map(({ key, value }) => ({ key, value }))
  })
}

/**
 * Writes the title's local tier-2 known-fix profile (`<appId>-steam.profile.json`) with `content` as its content: the
 * source of the `fix.` lines the helper carries. Returns the `seed.files` entry a golden holds.
 */
export function seedKnownFixProfile(
  profile: SteamBridgeOracleProfile,
  appId: string,
  content: Record<string, unknown>
): Record<string, string> {
  const rel = relFromHome(
    profile,
    join(headPaths(profile).localFixesPath, `${appId}-steam.profile.json`)
  )
  return seedFiles(profile, { [rel]: `${JSON.stringify(content, null, 2)}\n` })
}

/**
 * Writes the title's local tier-1 known fix (`<appId>-steam.json`): the source of the env, the launch arguments, the
 * winetricks verbs and the exe override the head applies. Returns the `seed.files` entry a golden holds.
 */
export function seedKnownFix(
  profile: SteamBridgeOracleProfile,
  appId: string,
  content: Record<string, unknown>
): Record<string, string> {
  const rel = relFromHome(
    profile,
    join(headPaths(profile).localFixesPath, `${appId}-steam.json`)
  )
  return seedFiles(profile, { [rel]: `${JSON.stringify(content, null, 2)}\n` })
}

/**
 * Writes the title's tier-1 known fix (`<appId>-steam.json`) or tier-2 profile (`<appId>-steam.profile.json`) into the
 * remote layer (`<userData>/fixes`, the downloaded one): the layer tier 1 reads last and tier 2 never reads. Returns the
 * `seed.files` entry a golden holds.
 */
export function seedRemoteKnownFix(
  profile: SteamBridgeOracleProfile,
  appId: string,
  kind: 'fix' | 'profile',
  content: Record<string, unknown>
): Record<string, string> {
  const file =
    kind === 'fix' ? `${appId}-steam.json` : `${appId}-steam.profile.json`
  const rel = relFromHome(profile, join(headPaths(profile).fixesPath, file))
  return seedFiles(profile, { [rel]: `${JSON.stringify(content, null, 2)}\n` })
}

/**
 * Stores `bridge` as the app's persisted bridge verdict (the `bridge` member of its Steam metadata entry: `userRoute`,
 * `scan` with its `interfaceVersions` and `originalFingerprints`, `drmWrapper`, ...). Returns the `seed.stores` member a
 * golden holds (`steam_metadata`). The caller runs `seedFiles(profile, {})` afterwards.
 */
export function seedBridgeVerdictStore(
  profile: SteamBridgeOracleProfile,
  appId: string,
  bridge: Record<string, unknown>
): Record<string, unknown> {
  const entry = { art_cover: '', art_square: '', extra: {}, bridge }
  profile.stores.steam.steamMetadataStore.set(appId, entry as never)
  return { steam_metadata: { [appId]: entry } }
}

/**
 * Stores a "Launch without Steam" verdict record for the app (the cache the verdict reads before any probe runs), so the
 * case scripts the verdict instead of running its probes. Returns the `seed.stores` member a golden holds
 * (`steam_direct_launch_verdict`).
 */
export function seedDirectLaunchVerdict(
  profile: SteamBridgeOracleProfile,
  appId: string,
  record: {
    installPath: string
    buildid: string
    verdict:
      | {
          applies: true
          kind: 'bridge'
          warning: 'none' | 'steam-api'
          launch: { args: string[] }
        }
      | { applies: false; reason: 'steam-drm' }
  }
): Record<string, unknown> {
  const entry = {
    v: 4,
    kind: 'bridge',
    installPath: record.installPath,
    buildid: record.buildid,
    verdict: record.verdict,
    computedAt: profile.nowMs
  }
  profile.stores.steam.steamDirectLaunchVerdictStore.set(appId, entry as never)
  return { steam_direct_launch_verdict: { [appId]: entry } }
}

const reducedSettings = (
  settings: GameSettings
): RecordedWineCommand['gameSettings'] => ({
  wineVersion: {
    bin: settings.wineVersion?.bin,
    name: settings.wineVersion?.name,
    type: settings.wineVersion?.type,
    ...(settings.wineVersion?.wineserver
      ? { wineserver: settings.wineVersion.wineserver }
      : {})
  } as RecordedWineCommand['gameSettings']['wineVersion'],
  wineCrossoverBottle: settings.wineCrossoverBottle ?? null,
  winePrefix: settings.winePrefix ?? null,
  env: (settings.enviromentOptions ?? []).map((e) => ({
    key: e.key,
    value: e.value
  }))
})

/** `bottle`, or a copy whose `persistedWineBins` throws for the launch facts read (`bridgeBottleFacts`) only. */
function withFactsRead(
  bottle: ManagerDeps['steamBottle'],
  throwsForFacts: boolean
): ManagerDeps['steamBottle'] {
  if (!throwsForFacts) return bottle
  return {
    ...bottle,
    persistedWineBins: () => {
      if ((new Error().stack ?? '').includes('bridgeBottleFacts')) {
        throw new Error('scripted: the bottle facts could not be read')
      }
      return bottle.persistedWineBins()
    }
  }
}

/**
 * The `SteamGameHandle` a bridged Play's head runs over: the profile's scripted Rust seam, its stores and paths, a
 * scripted command runner and the scripted connectivity answer (`connectivity` is the test's own mock of
 * `backend/connectivityNow`, set here so the rig owns the answer).
 */
export function createHeadRig(
  profile: SteamBridgeOracleProfile,
  script: HeadScript,
  connectivity: jest.Mock
): HeadRig {
  const appId = script.appId ?? HEAD_APP
  const wineCommands: RecordedWineCommand[] = []
  const drmSetups: RecordedDrmSetup[] = []
  let windowRaises = 0

  connectivity.mockImplementation(() =>
    Promise.resolve({
      offline: script.offline === true,
      source: script.offline === true ? 'no-interface' : 'dns-ok',
      elapsedMs: 0
    })
  )

  const config = createTestGlobalConfig({
    wineVersion: FIXTURE_WINE,
    enviromentOptions: [],
    ...(script.settings ?? {})
  } as never)
  const paths = headPaths(profile)
  const stores = profile.stores

  let commandIndex = 0
  const commandRunner = {
    runWineCommand: (spec: {
      commandParts?: string[]
      gameSettings: GameSettings
      wait?: boolean
      protonVerb?: string
      startFolder?: string
      skipPrefixCheckIKnowWhatImDoing?: boolean
    }) => {
      const parts = [...(spec.commandParts ?? [])]
      wineCommands.push({
        commandParts: parts,
        startFolder: spec.startFolder ?? null,
        wait: spec.wait ?? null,
        protonVerb: spec.protonVerb ?? null,
        skipPrefixCheckIKnowWhatImDoing:
          spec.skipPrefixCheckIKnowWhatImDoing ?? null,
        gameSettings: reducedSettings(spec.gameSettings)
      })
      const answer = script.wine?.(parts, commandIndex) ?? {}
      commandIndex += 1
      return Promise.resolve({
        stdout: '',
        stderr: answer.stderr ?? '',
        code: answer.code ?? 0
      })
    }
  }

  // The in-app dialogs carry an ack id the real table draws at random; a golden needs the same bytes every run.
  const host = createTestHostServices()
  const acks = createDisplayAcks()
  let ackCount = 0
  const dialogs = Object.assign(
    Object.create(host.dialogs) as typeof host.dialogs,
    {
      displayAcks: { ...acks, newId: () => `ack-${(ackCount += 1)}` }
    }
  )
  const appState = {
    ...host.appState,
    raiseMainWindow: () => {
      windowRaises += 1
    },
    raiseMainWindowForInAppDialog: () => undefined
  }

  // The per-game env the title's own config holds: read from the seeded config file, as the golden's seed shows it.
  const gameConfigs = {
    get: () => {
      const env = readGameConfigEntry(profile, appId).enviromentOptions
      return {
        config: { enviromentOptions: env } as unknown,
        getSettings: () =>
          Promise.resolve({ enviromentOptions: env } as unknown)
      }
    },
    forget: () => undefined
  }

  const deps = createTestManagerDeps({
    config,
    stores,
    paths,
    dialogs,
    appState: appState as ManagerDeps['appState'],
    requestRustInvoke: profile.requestRustInvoke,
    sendFrontendMessage: (channel, ...args) =>
      profile.sendFrontendMessage(channel, ...args),
    notifications: {
      show: (options, callbacks) =>
        profile.notifications.show(options, callbacks)
    } as ManagerDeps['notifications'],
    onlineMonitor: createTestOnlineMonitor({ online: script.offline !== true }),
    steamSession: createTestSteamSession(profile.rustDeps),
    steamBottle: withFactsRead(
      createTestSteamBottle({ stores, config, paths }),
      script.factsReadThrows === true
    ),
    steamProcesses: {
      drm: {
        drmLaunchSetup: (arg: RecordedDrmSetup) => {
          drmSetups.push({
            appId: arg.appId,
            appFolder: arg.appFolder,
            bottleName: arg.bottleName,
            exePath: arg.exePath,
            installRoot: arg.installRoot,
            installdir: arg.installdir,
            drmWrapper: arg.drmWrapper ?? null,
            cegMarkers: [...(arg.cegMarkers ?? [])],
            drmExe: arg.drmExe
          })
          return Promise.resolve(
            script.drmSetup ?? { status: 'not-applicable' }
          )
        }
      }
    } as unknown as ManagerDeps['steamProcesses'],
    commandRunner: commandRunner as unknown as ManagerDeps['commandRunner'],
    gameConfigs: gameConfigs as unknown as ManagerDeps['gameConfigs']
  })

  const info = { title: script.title ?? 'Launch Fixture' } as GameInfo
  const handle: SteamGameHandle = {
    appId,
    deps,
    getGameInfo: () => info,
    findGameInfo: () => undefined,
    restorePinEngine: () => Promise.resolve(null)
  }

  return {
    handle,
    deps,
    takeWineCommands: () => wineCommands.splice(0),
    takeDrmSetups: () => drmSetups.splice(0),
    takeWindowRaises: () => {
      const raised = windowRaises
      windowRaises = 0
      return raised
    }
  }
}
