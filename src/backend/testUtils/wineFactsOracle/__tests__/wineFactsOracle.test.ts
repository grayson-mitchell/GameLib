/**
 * The engine/Wine facts oracle (98.1-02): records what the TypeScript does for the engine/Wine channels it still serves, from the real
 * resolvers, fact builders and library managers, so 98.1-12 to 98.1-14 can build the Rust fact gatherer against the
 * goldens after the TypeScript is gone. `GAMELIB_WRITE_WINE_FACTS_GOLDEN=1` writes; the default compares.
 */
import { homedir, tmpdir } from 'os'
import * as gameCommandFacts from 'backend/services/gameCommandFacts'
import { registerEngineWineResolvers } from 'backend/sidecar/engineWineResolvers'
import { GogRouterLibrary } from 'backend/storeManagers/gog/router/gogRouterLibrary'
import { LegendaryRouterLibrary } from 'backend/storeManagers/legendary/router/legendaryRouterLibrary'
import { NileRouterLibrary } from 'backend/storeManagers/nile/router/nileRouterLibrary'
import { SideloadRouterLibrary } from 'backend/storeManagers/sideload/router/sideloadRouterLibrary'
import SteamLibraryManager from 'backend/storeManagers/steam/library'
import * as compatibilityLayers from 'backend/utils/compatibility_layers'
import {
  RUST_ENGINE_RESOLVE_TOOL_SETTINGS,
  RUST_GOG_CHECK_OFFLINE_INSTALLER,
  RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS,
  RUST_WINE_TOOL_CALL
} from 'common/types/sidecarTransport'
import {
  assertWineFactsManifest,
  expectEmptyWineFactsCasesToFail,
  productionLibrary,
  runWineFactsCase,
  syncWineFactsManifest,
  WINE,
  writeOrCompareWineFactsGolden,
  type HostOs,
  type RegisterResolvers,
  type RunnerWord,
  type RustScript,
  type Scenario,
  type WineFactsCase,
  type WineFactsGolden
} from '../harness'

/**
 * The fewest cases the recorder may hold: lowering the manifest's floor alone cannot weaken this. 460 -> 181 at
 * 98.1-12 (2026-12-19): the goldens of the three DXVK toggles (47 each) and the three Winetricks channels (46 each)
 * are frozen, replayed by `wine_facts.rs` alone. 181 -> 121 at 98.1-13 (2026-12-19): so are the 60 goldens of
 * `getEngineState`. 121 -> 38 at the same plan: and those of `runWineCommand` and `runWineCommandForGame`, which
 * leaves the `callTool` cases.
 */
const CASE_FLOOR = 38

// ── Scripted inputs ──────────────────────────────────────────────────────────

const RUNNERS: RunnerWord[] = ['legendary', 'gog', 'nile', 'sideload', 'steam']

const APPS: Record<RunnerWord, string> = {
  legendary: 'Quail',
  gog: '1207658930',
  nile: 'amzn1.adg.product.abc123',
  sideload: 'sideloadapp1',
  steam: '220'
}

/** The install platform that needs Wine on macOS and Linux, as each store spells it. */
const FOREIGN: Record<RunnerWord, string> = {
  legendary: 'Windows',
  gog: 'windows',
  nile: 'Windows',
  sideload: 'Windows',
  steam: 'Windows'
}

/** The store's spelling of the host's own platform (a native title). Amazon has no Mac or Linux build. */
const NATIVE: Record<HostOs, Record<RunnerWord, string>> = {
  darwin: {
    legendary: 'Mac',
    gog: 'osx',
    nile: 'Windows',
    sideload: 'Mac',
    steam: 'Mac'
  },
  linux: {
    legendary: 'Windows',
    gog: 'linux',
    nile: 'Windows',
    sideload: 'linux',
    steam: 'Linux'
  },
  win32: FOREIGN
}

/** Legendary has no Linux build and Amazon none outside Windows, so neither has a native title there. */
const hasNative = (runner: RunnerWord, host: HostOs): boolean =>
  host === 'win32' ||
  !(runner === 'nile' || (runner === 'legendary' && host === 'linux'))

/** The title's own stored settings (`GamesConfig/<app>.json`). */
const TITLE_SETTINGS = {
  winePrefix: '~/Games/Prefixes/title',
  wineCrossoverBottle: 'TitleBottle',
  wineVersion: {
    bin: '/opt/oracle/title/wine',
    name: 'title wine',
    type: 'crossover'
  },
  enviromentOptions: [{ key: 'ORACLE', value: '1' }]
}

/** A stored title document for the runner's app. */
const titleDoc = (runner: RunnerWord): Scenario => ({
  games: { [APPS[runner]]: TITLE_SETTINGS }
})

interface InstalledOptions {
  platform: string
  /** `false`: the library entry has no install path. */
  installPath?: boolean
  /** A Steam title the metadata records as having a macOS build (so it is native on macOS). */
  macNative?: boolean
  /** A Steam title's stored bridge verdict (`steam_metadata`'s `bridge`). */
  bridge?: object
}

/** One installed library entry of the runner, in the shape its Rust owner feeds the mirror or store. */
function installed(runner: RunnerWord, options: InstalledOptions): Scenario {
  const appName = APPS[runner]
  const folder = `{root}/games/${runner}`
  const path = options.installPath === false ? {} : { install_path: folder }
  const entry = {
    app_name: appName,
    runner,
    title: `Oracle ${runner}`,
    folder_name: `Oracle ${runner}`,
    art_cover: 'art',
    is_installed: true,
    install: { platform: options.platform, ...path }
  }
  switch (runner) {
    case 'legendary':
      return { legendary: [entry] }
    case 'gog':
      return { gog: [entry] }
    case 'nile':
      return { nile: [entry] }
    case 'sideload':
      // `gamelib-sideload`'s `build_entry`: an executable and no `install_path`, the folder is the executable's.
      return {
        sideload: [
          {
            ...entry,
            folder_name: folder,
            install: {
              executable: `${folder}/game.exe`,
              platform: options.platform,
              is_dlc: false
            }
          }
        ]
      }
    case 'steam':
      return {
        steam: {
          library: [entry],
          metadata: {
            [appName]: {
              platformsCaptured: true,
              is_windows_native: true,
              is_mac_native: options.macNative === true,
              ...(options.bridge && { bridge: options.bridge })
            }
          }
        }
      }
  }
}

const BOTTLES = '{root}/home/Library/Application Support/CrossOver/Bottles'

const bridgeBottle = (appId: string) => `GameLibSteamBridge-${appId}`

/** The files that make `GameLibSteamBridge-<appId>` a provisioned bottle holding the title. */
function ownBottle(appId: string): Scenario {
  const bottle = `${BOTTLES}/${bridgeBottle(appId)}`
  return {
    tree: [
      { path: `${bottle}/cxbottle.conf`, type: 'file' },
      {
        path: `${bottle}/drive_c/Program Files (x86)/Steam/steamapps/appmanifest_${appId}.acf`,
        type: 'file'
      }
    ]
  }
}

/** Joins scenario fragments; the tree, the games and the Rust scripts add up, everything else is last wins. */
function scenario(...parts: Scenario[]): Scenario {
  return parts.reduce<Scenario>(
    (all, part) => ({
      ...all,
      ...part,
      ...((all.games || part.games) && {
        games: { ...all.games, ...part.games }
      }),
      ...((all.tree || part.tree) && {
        tree: [...(all.tree ?? []), ...(part.tree ?? [])]
      }),
      ...((all.rust || part.rust) && { rust: { ...all.rust, ...part.rust } })
    }),
    {}
  )
}

function wineCase(
  channel: WineFactsCase['channel'],
  runner: string,
  host: HostOs,
  name: string,
  description: string,
  args: unknown[],
  inputs: Scenario
): WineFactsCase {
  return {
    id: `${runner}-${host}-${name}`,
    channel,
    runner,
    host,
    description,
    args,
    scenario: inputs
  }
}

// ── What Rust answers ────────────────────────────────────────────────────────

const HOSTS: HostOs[] = ['darwin', 'linux', 'win32']

const script = (op: string, answer: unknown): Scenario => ({
  rust: { [op]: { answer } }
})

const refusal = (op: string, error: string): Scenario => ({
  rust: { [op]: { error } as RustScript }
})

/** The settings `engine_resolve_tool_settings` decides on. */
const ENGINE_SETTINGS = {
  winePrefix: '{root}/engine/prefix',
  wineCrossoverBottle: 'EngineBottle',
  wineVersion: {
    bin: '/opt/oracle/engine/wine',
    name: 'engine wine',
    type: 'wine'
  }
}

const resolves = (answer: unknown) =>
  script(RUST_ENGINE_RESOLVE_TOOL_SETTINGS, answer)

const resolvesEngine = (runner: string) =>
  resolves({
    kind: 'engine',
    key: `${runner}:${APPS[runner as RunnerWord]}`,
    settings: ENGINE_SETTINGS
  })

/** A live bridge's composed settings, as `steambridge_bridge_bottle_settings` answers them. */
const bridgeSettings = () =>
  script(RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS, {
    live: true,
    settings: {
      wineCrossoverBottle: bridgeBottle(APPS.steam),
      wineVersion: {
        bin: '/opt/oracle/crossover/wine',
        name: 'CrossOver',
        type: 'crossover'
      }
    }
  })

/** The runner's installed title that needs Wine on macOS and Linux (a Windows build). */
const foreignGame = (runner: RunnerWord) =>
  installed(runner, { platform: FOREIGN[runner] })

/**
 * An installed title with a usable tool environment: for Steam its own bridge bottle and a live bridge, for the other
 * runners the engine settings Rust decides on.
 */
const usable = (runner: RunnerWord): Scenario =>
  runner === 'steam'
    ? scenario(
        foreignGame(runner),
        titleDoc(runner),
        ownBottle(APPS.steam),
        bridgeSettings()
      )
    : scenario(foreignGame(runner), titleDoc(runner), resolvesEngine(runner))

const nativeGame = (runner: RunnerWord, host: HostOs) =>
  scenario(
    installed(runner, {
      platform: NATIVE[host][runner],
      macNative: true
    }),
    titleDoc(runner)
  )

// ── callTool ─────────────────────────────────────────────────────────────────

/** A sideload entry that carries an install path, which `gamelib-sideload` does not write today. */
function sideloadWithPath(platform: string): Scenario {
  const folder = '{root}/games/sideload'
  return {
    sideload: [
      {
        app_name: APPS.sideload,
        runner: 'sideload',
        title: 'Oracle sideload',
        folder_name: folder,
        art_cover: 'art',
        is_installed: true,
        install: { platform, install_path: folder }
      }
    ]
  }
}

function toolCase(
  runner: string,
  host: HostOs,
  name: string,
  description: string,
  inputs: Scenario,
  extra: Record<string, unknown> = {}
): WineFactsCase {
  return wineCase(
    'callTool',
    runner,
    host,
    name,
    description,
    [
      {
        tool: 'winecfg',
        appName: APPS[runner as RunnerWord] ?? 'some-app',
        runner,
        ...extra
      }
    ],
    scenario(
      script(RUST_WINE_TOOL_CALL, null),
      script(RUST_GOG_CHECK_OFFLINE_INSTALLER, null),
      inputs
    )
  )
}

const tools: WineFactsCase[] = [
  ...HOSTS.flatMap((host) =>
    RUNNERS.map((runner) =>
      toolCase(
        runner,
        host,
        'installed',
        'an installed title with a Windows build',
        usable(runner)
      )
    )
  ),
  ...RUNNERS.map((runner) =>
    toolCase(
      runner,
      'darwin',
      'run-exe',
      'Run EXE in the prefix',
      usable(runner),
      { tool: 'runExe', exe: '{root}/downloads/setup.exe' }
    )
  ),
  ...HOSTS.map((host) =>
    toolCase(
      'sideload',
      host,
      'with-install-path',
      'a sideload entry that carries an install path',
      scenario(
        sideloadWithPath('Windows'),
        titleDoc('sideload'),
        resolvesEngine('sideload')
      )
    )
  ),
  ...RUNNERS.filter((runner) => hasNative(runner, 'darwin')).map((runner) =>
    toolCase(
      runner,
      'darwin',
      'native',
      'a native title',
      scenario(
        nativeGame(runner, 'darwin'),
        ...(runner === 'steam' ? [ownBottle(APPS.steam)] : [])
      )
    )
  ),
  ...RUNNERS.map((runner) =>
    toolCase(
      runner,
      'darwin',
      'not-installed',
      'a title the library does not hold',
      {}
    )
  ),
  toolCase(
    'steam',
    'darwin',
    'no-own-bottle',
    'a Steam title without its own bridge bottle',
    foreignGame('steam')
  ),
  toolCase(
    'legendary',
    'darwin',
    'bottle-not-created',
    "the title's bottle does not exist yet",
    scenario(
      foreignGame('legendary'),
      resolves({ kind: 'unavailable', reason: 'bottle-not-created' })
    )
  ),
  toolCase(
    'gog',
    'darwin',
    'tool-rejects',
    'a refused tool call checks and pushes nothing',
    scenario(usable('gog'), refusal(RUST_WINE_TOOL_CALL, 'wine_tool:failed'))
  ),
  toolCase(
    'gog',
    'darwin',
    'offline-check-rejects',
    'a failed offline-installer check pushes nothing and reports no done',
    scenario(
      usable('gog'),
      refusal(RUST_GOG_CHECK_OFFLINE_INSTALLER, 'gog:offline-check')
    )
  ),
  toolCase('humble', 'darwin', 'unknown-runner', 'a word no runner is', {}),
  wineCase(
    'callTool',
    'none',
    'darwin',
    'no-argument',
    'no argument at all',
    [],
    script(RUST_WINE_TOOL_CALL, null)
  )
]

const CASES: WineFactsCase[] = tools

// ── The production registration ──────────────────────────────────────────────

/** `registerEngineWineResolvers` over `services`, with `handlers.ts`'s `engineSourceFrom` / `toolSlices` slice. */
const register: RegisterResolvers = (ipc, services) => {
  const engineSource = {
    libraryManagers: services.managers.library,
    config: services.config,
    gameConfigs: services.gameConfigs,
    appInfo: services.appInfo,
    dialogs: services.host.dialogs,
    sendFrontendMessage: services.host.sendFrontendMessage,
    appState: services.host.appState,
    notifications: services.host.notifications,
    onlineMonitor: services.onlineMonitor,
    requestRustInvoke: services.host.requestRustInvoke,
    storeRoot: services.storeRoot,
    paths: services.paths,
    aborts: services.aborts,
    appRuntime: services.appRuntime,
    steamBottle: services.steamBottle,
    steamLaunchRuntime: services.steamLaunchRuntime
  }
  registerEngineWineResolvers({
    ipc,
    managers: services.managers,
    sendFrontendMessage: services.host.sendFrontendMessage,
    appRuntime: services.appRuntime,
    requestRustInvoke: services.host.requestRustInvoke,
    gameCommandFacts: (runner, appName, opts) =>
      gameCommandFacts.gatherGameCommandFacts(
        engineSource,
        runner,
        appName,
        opts
      )
  })
}

// ── The tests ────────────────────────────────────────────────────────────────

const recorded: WineFactsGolden[] = []

// Per test: the jest config resets mocks between tests.
beforeEach(() => {
  jest
    .spyOn(compatibilityLayers, 'getDefaultWineBinary')
    .mockImplementation(() => WINE)
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('the engine and Wine facts oracle (98.1-02)', () => {
  it('records over the five production library managers', () => {
    const library = productionLibrary()
    expect(library.gog).toBeInstanceOf(GogRouterLibrary)
    expect(library.legendary).toBeInstanceOf(LegendaryRouterLibrary)
    expect(library.nile).toBeInstanceOf(NileRouterLibrary)
    expect(library.sideload).toBeInstanceOf(SideloadRouterLibrary)
    expect(library.steam).toBeInstanceOf(SteamLibraryManager)
  })

  it('answers through the production fact builder', async () => {
    // A call-through spy: the real function still runs.
    const spy = jest.spyOn(gameCommandFacts, 'gatherGameCommandFacts')
    const id = 'callTool/legendary-darwin-installed'
    const testCase = CASES.find((c) => `${c.channel}/${c.id}` === id)
    expect(testCase).toBeDefined()
    await runWineFactsCase(testCase as WineFactsCase, register)
    expect(spy).toHaveBeenCalledTimes(1)
  })

  it.each(CASES.map((c) => [`${c.channel}/${c.id}`, c] as const))(
    '%s',
    async (_name, testCase) => {
      const golden = await runWineFactsCase(testCase, register)
      recorded.push(golden)
      writeOrCompareWineFactsGolden(testCase, golden)
    }
  )

  it('scripted every Rust call a case made and recorded no host path', () => {
    expect(recorded.length).toBe(CASES.length)
    const unscripted = recorded.flatMap((golden) =>
      golden.effects.flatMap((effect) =>
        'rust' in effect && !golden.scenario.rust?.[effect.rust]
          ? [`${golden.channel} ${golden.description}: ${effect.rust}`]
          : []
      )
    )
    expect(unscripted).toEqual([])
    const text = JSON.stringify(recorded)
    for (const hostPath of [homedir(), tmpdir(), process.cwd()]) {
      expect(text).not.toContain(JSON.stringify(hostPath).slice(1, -1))
    }
  })

  it('holds one golden per case, above the floor', () => {
    syncWineFactsManifest(CASES, CASE_FLOOR)
    assertWineFactsManifest(CASES, CASE_FLOOR)
  })

  it('fails an empty case list', () => {
    expectEmptyWineFactsCasesToFail(CASE_FLOOR)
  })
})
