/**
 * The Steam Play oracle (Phase 90.2, D-14): the golden/launch family, recorded from the TypeScript before
 * the Rust port of the Play path (90.2-17).
 *
 * Drives the real `dispatchSteamLaunch` (and `dispatchSteamLaunchWithoutSteamOnce`) on a real `SteamGame`
 * over an isolated fake HOME. The dispatch runs whole: the single flight (its three `launch_flight_*`
 * channels answered by a fake of the Rust table, so the lead, the join and the restart-flight loop are
 * recorded as Rust calls), the launch-without-Steam setting read, the route, the per-OS `steam://` URL,
 * the opener (macOS opens it through a detached `/usr/bin/open -g`, recorded as a `helper` spawn; Windows
 * and Linux hand it to the Rust opener, recorded in `opens`), the "already starting" notice (a
 * `notification_show` Rust call) and the recent-games write (`info_recent_add`).
 *
 * Hand-offs, stubbed at their entry and named in `result.terminals` with what they were handed:
 *  - `adoption-gate`: `gatePlayOnAdoption` (the gate itself is the adoption family's), answering the
 *    case's outcome (`proceed`, `launched`, `opened-steam`, `refused`);
 *  - `launch-watch`: `watchSteamLaunch` (the watch is the launch_watch family's);
 *  - `direct-launch`: `launchWithoutSteam` and `direct-verdict`: `getSteamDirectLaunchVerdict` (the
 *    direct launch is its own family's);
 *  - `bridge-launch` and `bridge-update-gate`: the bridge route's terminals.
 * The bridge update gate is NOT stubbed on the native cases: the native path never calls it (ruling 8),
 * and `launch--native-update-pending-no-prompt` scripts the plan channel and the dialog so a call would
 * be recorded.
 *
 * Ops: `play` (one press), `play-concurrent` (presses started together), `play-during-restart` (a
 * Restart Steam now leader holds the Steam flight when Play is pressed, then settles), `play-sequential`
 * (presses one after another), `play-once-without-steam` (the refused-restart notice's one-shot) and
 * `play-concurrent-with-once` (a Play press and the one-shot in the same turn). Every
 * step's `result` is `{ answers, terminals, dialogs }` (`answer` for a one-press op): what each press
 * resolved (or `{ error }` when it rejected), the hand-offs reached in order, and the message boxes shown.
 *
 * Tags: native Play happy paths `refresh-during-install` (gate item 1's launch leg), the adoption hand-offs
 * `mac-steam-managed`, the rest `none`. `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1` records, the default compares.
 * Quirks are recorded as the TS behaves (D-18) and listed in 90.2-02-SUMMARY.md.
 */
import { join } from 'path'
import SteamGame from 'backend/storeManagers/steam/games'
import {
  dispatchSteamLaunch,
  dispatchSteamLaunchWithoutSteamOnce
} from 'backend/storeManagers/steam/launchDispatch'
import { STEAM_RESTART_FLIGHT_VALUE } from 'backend/storeManagers/steam/restartFlightValue'
import * as playAdoption from 'backend/storeManagers/steam/playAdoption'
import * as steamLaunched from 'backend/storeManagers/steam/steamLaunchedDeps'
import * as directLaunch from 'backend/storeManagers/steam/directLaunch/launchWithoutSteam'
import * as directProbes from 'backend/storeManagers/steam/directLaunch/directLaunchProbes'
import * as bridgeLaunchGate from 'backend/storeManagers/steam/gameBridgeLaunchGate'
import * as launchUpdateGate from 'backend/storeManagers/steam/bridge/bridgeLaunchUpdateGate'
import { createRustLaunchFlights } from 'backend/launchrust/flights'
import { createOpenExternal } from 'backend/host/openExternal'
import { createNotifications } from 'backend/host/notifications'
import { derivePaths } from 'backend/process/appPaths'
import type { ManagerDeps } from 'backend/services/types'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import {
  createTestSteamLibraryState,
  seedSteamUpdateState
} from 'backend/testUtils/steamLibrarySeed'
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
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamLaunchOracleOptions,
  type SteamLaunchOracleProfile
} from 'backend/testUtils/steamLaunchOracle/harness'

const FAMILY = 'launch'
const MODE = steamLaunchGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const LAUNCH_FLOOR = 30

// ---------------------------------------------------------------------------------------------
// Fixture vocabulary (synthetic appIds and names only, T-90.2-04)
// ---------------------------------------------------------------------------------------------

/** A synthetic appId on no list. */
const APP = '900200'

/** A Windows-only title, platforms captured. */
const WINDOWS_ONLY = {
  platformsCaptured: true,
  is_mac_native: false,
  is_windows_native: true
}
/** A Mac-native title that also ships Windows, platforms captured. */
const MAC_NATIVE = {
  platformsCaptured: true,
  is_mac_native: true,
  is_windows_native: true
}

const BOTTLES = 'Library/Application Support/CrossOver/Bottles'
const STEAM_ROOT = 'Library/Application Support/Steam'
const STEAMAPPS = `${STEAM_ROOT}/steamapps`

/** The opener the darwin runner spawns for a background `steam:` open (`process/context.ts`). */
const OPENER = '/usr/bin/open'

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

/** An installed native copy in the profile's Steam library. */
const installedNative = (appId: string) => ({
  [appId]: libraryEntry(
    appId,
    { install_path: `<HOME>/${STEAMAPPS}/common/Oracle Game` },
    true
  )
})

/** A ready per-game bridge bottle holding the app's appmanifest. */
function bridgeBottleFiles(appId: string): Record<string, string> {
  const bottle = `${BOTTLES}/GameLibSteamBridge-${appId}`
  return {
    [`${bottle}/cxbottle.conf`]: '[Bottle]\n"Template" = "win10_64"\n',
    [`${bottle}/drive_c/Program Files (x86)/Steam/steamapps/appmanifest_${appId}.acf`]: `"AppState"\n{\n\t"appid"\t\t"${appId}"\n\t"StateFlags"\t\t"4"\n\t"installdir"\t\t"Oracle Game"\n}\n`
  }
}

/** An appmanifest in the profile's Steam library; StateFlags 6 is installed with an update required. */
const appManifest = (
  appId: string,
  stateFlags: string
): Record<string, string> => ({
  [`${STEAMAPPS}/appmanifest_${appId}.acf`]: `"AppState"\n{\n\t"appid"\t\t"${appId}"\n\t"StateFlags"\t\t"${stateFlags}"\n\t"installdir"\t\t"Oracle Game"\n\t"buildid"\t\t"100"\n}\n`
})

/** `libraryfolders.vdf` registering the profile's Steam root as the one library. */
const LIBRARY_FOLDERS = {
  [`${STEAMAPPS}/libraryfolders.vdf`]: `"libraryfolders"\n{\n\t"0"\n\t{\n\t\t"path"\t\t"<HOME>/${STEAM_ROOT}"\n\t\t"apps"\n\t\t{\n\t\t}\n\t}\n}\n`
}

// ---------------------------------------------------------------------------------------------
// The Play world
// ---------------------------------------------------------------------------------------------

/** The paths the launch code resolves, derived from roots inside the profile. */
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

/** What a hand-off was given. */
interface Terminal {
  name: string
  args: unknown
}

/** A message box the code under test asked for. */
interface Dialog {
  title: unknown
  message: unknown
  buttons: unknown
}

interface PlayWorldOpts {
  /** The library entries, by appId. */
  library?: Record<string, Record<string, unknown>>
  /** The `steam_metadata` entries, by appId. */
  metadata?: Record<string, Record<string, unknown>>
  /** Files seeded in the profile, `<HOME>`-relative. */
  files?: Record<string, string>
  /** The game's stored settings (`gameConfigs.get(appId).config`), or `unreadable` to reject the read. */
  gameSettings?: Record<string, unknown> | 'unreadable'
  /** The Phase 17 `GameLibSteam` bottle is ready (default true). */
  bottleReady?: boolean
  /** The update state Rust holds for the app (the 89 mirror's `updates`). */
  updateState?: Record<string, unknown>
}

interface PlayWorld {
  deps: ManagerDeps
  seed: Partial<GoldenSeed>
  terminals: Terminal[]
  dialogs: Dialog[]
}

const metadataStoreOf = (p: SteamLaunchOracleProfile) =>
  p.stores.steam.steamMetadataStore as unknown as {
    get(key: string): Record<string, unknown> | undefined
    set(key: string, value: unknown): void
  }

/** `<HOME>` in a seeded value stands for the profile root. */
function homeIn<T>(value: T, home: string): T {
  return JSON.parse(JSON.stringify(value).split('<HOME>').join(home)) as T
}

function playWorld(
  p: SteamLaunchOracleProfile,
  opts: PlayWorldOpts = {}
): PlayWorld {
  const paths = profilePaths(p)
  const settings = {
    defaultSteamPath: join(p.home, ...STEAM_ROOT.split('/'))
  }
  const metadataStore = metadataStoreOf(p)
  for (const [id, value] of Object.entries(opts.metadata ?? {})) {
    metadataStore.set(id, value)
  }
  // The store writes above are the seed, not a step's file change: the baseline starts after them.
  const files = seedFiles(p, { ...LIBRARY_FOLDERS, ...(opts.files ?? {}) })
  const library = Object.entries(opts.library ?? {})
  const libraryState = createTestSteamLibraryState(
    homeIn(library, p.home) as never
  )
  if (opts.updateState) {
    seedSteamUpdateState(libraryState, opts.updateState as never)
  }
  const steamSession = {
    ...createTestSteamSession(p.rustDeps),
    libraryState
  }
  const bottleReady = opts.bottleReady ?? true
  const terminals: Terminal[] = []
  const dialogs: Dialog[] = []
  const gameSettings = opts.gameSettings ?? {}
  const deps = {
    requestRustInvoke: p.requestRustInvoke,
    stores: p.stores,
    paths,
    config: { getSettings: () => settings },
    steamSession,
    steamBottle: {
      isBottleReady: () => bottleReady,
      isCrossoverInstalled: () => Promise.resolve(true),
      getSteamBottleSettings: () => ({ wineCrossoverBottle: 'GameLibSteam' }),
      resolveCrossoverWine: () => undefined,
      persistedWineBins: () => []
    },
    steamLaunchRuntime: {
      monitors: { getBottleProcessMonitorPhase: () => null },
      drmRunners: { getDrmBridgeRunner: () => undefined }
    },
    gameConfigs: {
      get: () =>
        gameSettings === 'unreadable'
          ? {
              config: undefined,
              getSettings: () =>
                Promise.reject(new Error('oracle: settings unreadable'))
            }
          : { config: gameSettings }
    },
    libraryManagers: {
      steam: {
        getListOfGames: () => [...libraryState.library.values()],
        getGame: (id: string) => new SteamGame(id, deps)
      }
    },
    notifications: createNotifications({
      requestRustInvoke: p.requestRustInvoke
    }),
    dialogs: {
      showMessageBox: (o: Record<string, unknown>) => {
        dialogs.push({
          title: o.title ?? null,
          message: o.message ?? null,
          buttons: o.buttons ?? null
        })
        return Promise.resolve({ response: 0 })
      }
    },
    getDownloadQueue: () => ({
      getQueueInformation: () => ({ elements: [], state: 'idle' })
    }),
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    openExternal: createOpenExternal({
      platform: p.platform,
      requestOpenExternal: (url) => void p.openExternal(url),
      // The darwin runner's `openDetached`: one detached `/usr/bin/open -g <url>`, never awaited.
      openDetached: (url) =>
        void p.runHelper([OPENER, '-g', url]).catch(() => undefined),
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
    dialogs,
    seed: {
      config: {
        settings,
        gameSettings,
        paths: {
          userHome: paths.userHome,
          localFixesPath: paths.localFixesPath
        }
      },
      library: Object.fromEntries(library),
      metadata: opts.metadata ?? {},
      files,
      bridge: {
        bottleReady,
        updateState: opts.updateState ?? null
      }
    }
  }
}

/** The fake Rust single-flight table, answering the three `launch_flight_*` channels. */
function scriptFlightTable(p: SteamLaunchOracleProfile): void {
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
}

/**
 * The owner's `steamlib_mac_arch` `seedKnownFix` (gamelib-steamlib `mac_arch.rs` `seed_known_fix`) for a title
 * with no known fix: nothing to seed, nothing to retract. Answers the library entry or null.
 */
function scriptMacArchOwner(p: SteamLaunchOracleProfile, w: PlayWorld): void {
  let rev = 100
  p.scriptRust('steamlib_mac_arch', (args: unknown[]) => {
    const a = args[0] as { appId: string }
    const entry = w.deps.steamSession.libraryState.library.get(a.appId)
    return { rev: ++rev, entry: entry ?? null }
  })
}

// ---------------------------------------------------------------------------------------------
// Hand-offs
// ---------------------------------------------------------------------------------------------

type AdoptionOutcome = 'proceed' | 'launched' | 'opened-steam' | 'refused'

interface HandOffs {
  /** What `gatePlayOnAdoption` answers (default `proceed`), or `throw` to reject with an error. */
  adoption?: AdoptionOutcome | 'throw'
  /** What `launchWithoutSteam` answers (default true). */
  direct?: boolean
  /** Whether the direct-launch verdict applies (default true). */
  directApplies?: boolean
  /** Whether the bridge terminals are stubbed (default false: the native cases leave the update gate real). */
  bridge?: boolean
  /** What the bridge update gate answers when stubbed (default `launch`). */
  updateGate?: 'launch' | 'abort'
}

/** Spies a module export as a named hand-off that records what it was given. */
function handOff<M extends object>(
  w: PlayWorld,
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

const appIdOf = (args: unknown[]) => ({
  appId: (args[0] as { appId?: string }).appId ?? null
})

function stubHandOffs(
  w: PlayWorld,
  h: HandOffs
): Array<{ mockRestore(): void }> {
  const spies = [
    handOff(
      w,
      playAdoption,
      'gatePlayOnAdoption',
      'adoption-gate',
      () => {
        if (h.adoption === 'throw') {
          throw new Error('oracle: adoption gate failed')
        }
        return h.adoption ?? 'proceed'
      },
      appIdOf
    ),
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
      directLaunch,
      'launchWithoutSteam',
      'direct-launch',
      () => h.direct ?? true,
      appIdOf
    ),
    handOff(
      w,
      directProbes,
      'getSteamDirectLaunchVerdict',
      'direct-verdict',
      () =>
        h.directApplies === false
          ? { applies: false, reason: 'steam-drm' }
          : {
              applies: true,
              kind: 'mac-native',
              warning: null,
              launch: { args: [] }
            },
      appIdOf
    )
  ]
  if (h.bridge) {
    spies.push(
      handOff(
        w,
        bridgeLaunchGate,
        'launchBridgeGame',
        'bridge-launch',
        () => true,
        appIdOf
      ),
      handOff(
        w,
        launchUpdateGate,
        'gateBridgeLaunchOnUpdate',
        'bridge-update-gate',
        () => h.updateGate ?? 'launch',
        appIdOf
      )
    )
  }
  return spies
}

// ---------------------------------------------------------------------------------------------
// The ops
// ---------------------------------------------------------------------------------------------

/** Lets fire-and-forget sends and microtask chains land. */
const settle = async (): Promise<void> => {
  for (let i = 0; i < 3; i++) await new Promise((r) => setImmediate(r))
}

/** A press's answer, or `{ error }` when it rejected. */
const answerOf = (press: Promise<unknown>): Promise<unknown> =>
  press.then(
    (value) => value,
    (error: unknown) => ({
      error: error instanceof Error ? error.message : String(error)
    })
  )

async function closeStep(
  p: SteamLaunchOracleProfile,
  w: PlayWorld,
  op: string,
  input: Record<string, unknown>,
  answers: Record<string, unknown>
): Promise<GoldenStep> {
  await settle()
  const step = recordStep(p, op, input, {
    ...answers,
    terminals: w.terminals.splice(0),
    dialogs: w.dialogs.splice(0)
  })
  return step
}

type StepFn = (p: SteamLaunchOracleProfile, w: PlayWorld) => Promise<GoldenStep>

/** `play`: one press of Play, `dispatchSteamLaunch(deps, appId)`. */
const play =
  (h: HandOffs = {}, appId = APP): StepFn =>
  async (p, w) => {
    const spies = stubHandOffs(w, h)
    try {
      const answer = await answerOf(dispatchSteamLaunch(w.deps, appId))
      return await closeStep(p, w, 'play', { appId, handOffs: h }, { answer })
    } finally {
      for (const s of spies) s.mockRestore()
    }
  }

/** `play-concurrent`: `presses` Play presses started in the same turn. */
const playConcurrent =
  (presses: number, h: HandOffs = {}): StepFn =>
  async (p, w) => {
    const spies = stubHandOffs(w, h)
    try {
      const all: Promise<unknown>[] = []
      for (let i = 0; i < presses; i++) {
        all.push(answerOf(dispatchSteamLaunch(w.deps, APP)))
      }
      const answers = await Promise.all(all)
      return await closeStep(
        p,
        w,
        'play-concurrent',
        { appId: APP, presses, handOffs: h },
        { answers }
      )
    } finally {
      for (const s of spies) s.mockRestore()
    }
  }

/** `play-sequential`: `presses` Play presses, each after the last one resolved. */
const playSequential =
  (presses: number, h: HandOffs = {}): StepFn =>
  async (p, w) => {
    const spies = stubHandOffs(w, h)
    try {
      const answers: unknown[] = []
      for (let i = 0; i < presses; i++) {
        answers.push(await answerOf(dispatchSteamLaunch(w.deps, APP)))
      }
      return await closeStep(
        p,
        w,
        'play-sequential',
        { appId: APP, presses, handOffs: h },
        { answers }
      )
    } finally {
      for (const s of spies) s.mockRestore()
    }
  }

/**
 * `play-during-restart`: a Restart Steam now leader holds the Steam flight for the app (it leads through the same
 * single flight as `restartSteamNowForAdoption`), `presses` Play presses arrive while it runs, then it settles with
 * `STEAM_RESTART_FLIGHT_VALUE` (or `restartAnswer`).
 */
const playDuringRestart =
  (
    presses: number,
    h: HandOffs = {},
    restartAnswer: unknown = STEAM_RESTART_FLIGHT_VALUE
  ): StepFn =>
  async (p, w) => {
    const spies = stubHandOffs(w, h)
    try {
      let settleRestart!: (value: unknown) => void
      const restart = answerOf(
        w.deps.appRuntime.launchFlights.singleFlightLaunch<unknown>(
          'steam',
          APP,
          () => undefined,
          () =>
            new Promise((resolve) => {
              settleRestart = resolve
            })
        )
      )
      await settle()
      const all: Promise<unknown>[] = []
      for (let i = 0; i < presses; i++) {
        all.push(answerOf(dispatchSteamLaunch(w.deps, APP)))
      }
      await settle()
      const launchesBeforeRestartSettled = w.terminals.length
      settleRestart(restartAnswer)
      const answers = await Promise.all(all)
      return await closeStep(
        p,
        w,
        'play-during-restart',
        { appId: APP, presses, restartAnswer, handOffs: h },
        {
          restart: await restart,
          handOffsBeforeRestartSettled: launchesBeforeRestartSettled,
          answers
        }
      )
    } finally {
      for (const s of spies) s.mockRestore()
    }
  }

/** `play-once-without-steam`: the refused-restart notice's one-shot, `dispatchSteamLaunchWithoutSteamOnce`. */
const playOnceWithoutSteam =
  (h: HandOffs = {}): StepFn =>
  async (p, w) => {
    const spies = stubHandOffs(w, h)
    try {
      const answer = await answerOf(
        dispatchSteamLaunchWithoutSteamOnce(w.deps, APP)
      )
      return await closeStep(
        p,
        w,
        'play-once-without-steam',
        { appId: APP, handOffs: h },
        { answer }
      )
    } finally {
      for (const s of spies) s.mockRestore()
    }
  }

/** `play-concurrent-with-once`: a Play press, then the one-shot without Steam in the same turn. */
const playThenOnce =
  (h: HandOffs = {}): StepFn =>
  async (p, w) => {
    const spies = stubHandOffs(w, h)
    try {
      const first = answerOf(dispatchSteamLaunch(w.deps, APP))
      const second = answerOf(dispatchSteamLaunchWithoutSteamOnce(w.deps, APP))
      const answers = await Promise.all([first, second])
      return await closeStep(
        p,
        w,
        'play-concurrent-with-once',
        { appId: APP, handOffs: h },
        { answers }
      )
    } finally {
      for (const s of spies) s.mockRestore()
    }
  }

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface CaseRun {
  seed: Partial<GoldenSeed>
  steps: GoldenStep[]
}

interface OracleCase {
  id: string
  tag: GateTag
  options?: SteamLaunchOracleOptions
  run(p: SteamLaunchOracleProfile): Promise<CaseRun>
}

interface CaseScript {
  /** `info_recent_add` rejects. */
  recentAddFails?: boolean
  /** `steaminstall_update_prompt_plan` answers an `ask` plan, so a call to the update gate would prompt. */
  updatePromptAsks?: boolean
}

/** A case of one world and its steps, in order. The Rust channels the Play path calls are scripted. */
const playCase = (
  id: string,
  opts: PlayWorldOpts,
  steps: StepFn[],
  extra: {
    tag?: GateTag
    options?: SteamLaunchOracleOptions
    script?: CaseScript
  } = {}
): OracleCase => ({
  id,
  tag: extra.tag ?? 'none',
  options: extra.options,
  run: async (p) => {
    const w = playWorld(p, opts)
    scriptFlightTable(p)
    scriptMacArchOwner(p, w)
    p.scriptRust('steamsvc_note_auth_trigger', null)
    p.scriptRust('notification_show', 'plugin')
    // The detached `open -g` has no reply: it is never awaited and reports only a spawn error.
    for (let i = 0; i < 4; i++) p.scriptSpawn(null)
    p.scriptRust('info_recent_add', () => {
      if (extra.script?.recentAddFails) {
        throw new Error('oracle: recent games write failed')
      }
      return null
    })
    if (extra.script?.updatePromptAsks) {
      p.scriptRust('steaminstall_update_prompt_plan', {
        kind: 'ask',
        title: 'Update available',
        message: 'An update is available for Oracle Game.'
      })
      p.scriptRust('steaminstall_update_prompt_answer', null)
    }
    const out: GoldenStep[] = []
    for (const s of steps) out.push(await s(p, w))
    return { seed: w.seed, steps: out }
  }
})

/** A Mac-native title with its installed copy in the library mirror. */
const MAC = { metadata: { [APP]: MAC_NATIVE }, library: installedNative(APP) }
/** A Windows-only title in the library mirror, routed to a bottle on macOS. */
const BRIDGE = {
  metadata: { [APP]: WINDOWS_ONLY },
  library: { [APP]: libraryEntry(APP, {}, true) }
}
const LINUX: SteamLaunchOracleOptions = { platform: 'linux' }
const WINDOWS: SteamLaunchOracleOptions = { platform: 'win32' }
const INTEL: SteamLaunchOracleOptions = { appleSilicon: false }

const CASES: readonly OracleCase[] = [
  // ── the native Play path: lead, route native, per-OS URL, opener, watch hand-off, recent ──
  playCase('launch--mac-native-rungameid', MAC, [play()], {
    tag: 'refresh-during-install'
  }),
  playCase('launch--mac-native-rungameid-intel', MAC, [play()], {
    tag: 'refresh-during-install',
    options: INTEL
  }),
  playCase(
    'launch--linux-native-rungameid',
    { metadata: { [APP]: WINDOWS_ONLY }, library: installedNative(APP) },
    [play()],
    { tag: 'refresh-during-install', options: LINUX }
  ),
  playCase(
    'launch--windows-native-launch-dialog',
    { metadata: { [APP]: WINDOWS_ONLY }, library: installedNative(APP) },
    [play()],
    { tag: 'refresh-during-install', options: WINDOWS }
  ),
  playCase(
    'launch--not-in-library-recent-add-empty',
    { metadata: { [APP]: MAC_NATIVE } },
    [play()]
  ),
  playCase(
    'launch--native-update-pending-no-prompt',
    {
      ...MAC,
      files: appManifest(APP, '6'),
      updateState: {
        appId: APP,
        kind: 'registered',
        state: 'stale',
        installedBuild: '100',
        targetBuild: '200',
        branch: 'public',
        checkedAt: 0
      }
    },
    [play()],
    { tag: 'refresh-during-install', script: { updatePromptAsks: true } }
  ),
  playCase(
    'launch--settings-unreadable-uses-steam',
    { ...MAC, gameSettings: 'unreadable' },
    [play()],
    { tag: 'refresh-during-install' }
  ),
  playCase('launch--non-numeric-app', {}, [play({}, 'not-numeric')]),
  playCase('launch--recent-add-fails-still-launched', MAC, [play()], {
    script: { recentAddFails: true }
  }),

  // ── the single flight ──
  playCase('launch--second-press-joins-notifies-once', MAC, [
    playConcurrent(2)
  ]),
  playCase('launch--three-presses-one-launch', MAC, [playConcurrent(3)]),
  playCase('launch--sequential-presses-launch-each', MAC, [playSequential(2)]),
  playCase('launch--joiner-sees-leader-false', MAC, [
    playConcurrent(2, { adoption: 'refused' })
  ]),
  playCase('launch--error-adoption-gate-rejects', MAC, [
    play({ adoption: 'throw' })
  ]),
  playCase('launch--error-joiner-sees-rejection', MAC, [
    playConcurrent(2, { adoption: 'throw' })
  ]),
  playCase('launch--restart-flight-waits-then-launches-once', MAC, [
    playDuringRestart(1)
  ]),
  playCase('launch--restart-flight-two-presses-launch-once', MAC, [
    playDuringRestart(2)
  ]),
  playCase('launch--restart-flight-settles-a-boolean', MAC, [
    playDuringRestart(1, {}, false)
  ]),

  // ── the launch-without-Steam setting and the one-shot ──
  playCase(
    'launch--without-steam-setting-direct',
    { ...MAC, gameSettings: { launchWithoutSteam: true } },
    [play()]
  ),
  playCase(
    'launch--without-steam-setting-direct-fails',
    { ...MAC, gameSettings: { launchWithoutSteam: true } },
    [play({ direct: false })]
  ),
  playCase('launch--once-without-steam-applies', MAC, [playOnceWithoutSteam()]),
  playCase('launch--once-without-steam-not-qualified', MAC, [
    playOnceWithoutSteam({ directApplies: false })
  ]),
  playCase('launch--once-without-steam-joins-play', MAC, [playThenOnce()]),

  // ── the adoption gate hand-offs (the gate itself is the adoption family's) ──
  playCase(
    'launch--adoption-gate-proceed',
    MAC,
    [play({ adoption: 'proceed' })],
    {
      tag: 'mac-steam-managed'
    }
  ),
  playCase(
    'launch--adoption-gate-launched',
    MAC,
    [play({ adoption: 'launched' })],
    { tag: 'mac-steam-managed' }
  ),
  playCase(
    'launch--adoption-gate-opened-steam',
    MAC,
    [play({ adoption: 'opened-steam' })],
    { tag: 'mac-steam-managed' }
  ),
  playCase(
    'launch--adoption-gate-refused',
    MAC,
    [play({ adoption: 'refused' })],
    { tag: 'mac-steam-managed' }
  ),

  // ── the bridge route, its terminals stubbed ──
  playCase(
    'launch--bridge-route-stubbed',
    { ...BRIDGE, files: bridgeBottleFiles(APP) },
    [play({ bridge: true })]
  ),
  playCase(
    'launch--bridge-update-gate-aborts',
    { ...BRIDGE, files: bridgeBottleFiles(APP) },
    [play({ bridge: true, updateGate: 'abort' })]
  ),
  playCase(
    'launch--bottle-not-ready-no-launch',
    { ...BRIDGE, bottleReady: false },
    [play()]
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
        tag: c.tag,
        seed: run.seed,
        steps: run.steps
      })
      writeOrCompareGolden(FAMILY, c.id, golden, MODE)
    }, c.options)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, LAUNCH_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, LAUNCH_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_FLOOR)
  })
})
