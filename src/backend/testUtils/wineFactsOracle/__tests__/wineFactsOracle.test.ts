/**
 * The engine/Wine facts oracle (98.1-02): records what the TypeScript does for the ten engine/Wine channels, from the real
 * resolvers, fact builders and library managers, so 98.1-12 to 98.1-14 can build the Rust fact gatherer against the
 * goldens after the TypeScript is gone. `GAMELIB_WRITE_WINE_FACTS_GOLDEN=1` writes; the default compares.
 */
import { homedir, tmpdir } from 'os'
import * as gameCommandFacts from 'backend/services/gameCommandFacts'
import { registerEngineWineResolvers } from 'backend/sidecar/engineWineResolvers'
import * as winetricksTarget from 'backend/services/winetricksTarget'
import * as steamEngineDeps from 'backend/storeManagers/steam/engine/steamEngineDeps'
import { GogRouterLibrary } from 'backend/storeManagers/gog/router/gogRouterLibrary'
import { LegendaryRouterLibrary } from 'backend/storeManagers/legendary/router/legendaryRouterLibrary'
import { NileRouterLibrary } from 'backend/storeManagers/nile/router/nileRouterLibrary'
import { SideloadRouterLibrary } from 'backend/storeManagers/sideload/router/sideloadRouterLibrary'
import SteamLibraryManager from 'backend/storeManagers/steam/library'
import * as compatibilityLayers from 'backend/utils/compatibility_layers'
import {
  RUST_ENGINE_NON_CROSSOVER_ENGINE,
  RUST_ENGINE_RESOLVE_TOOL_SETTINGS,
  RUST_ENGINE_STATE_GET,
  RUST_GOG_CHECK_OFFLINE_INSTALLER,
  RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS,
  RUST_WINE_DXVK_INSTALL_REMOVE,
  RUST_WINE_RUN_COMMAND,
  RUST_WINE_RUN_COMMAND_FOR_GAME,
  RUST_WINE_TOOL_CALL,
  RUST_WINE_WINETRICKS_APPLY,
  RUST_WINE_WINETRICKS_AVAILABLE,
  RUST_WINE_WINETRICKS_INSTALLED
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
 * The fewest cases the recorder may hold: lowering the manifest's floor alone cannot weaken this. 460 -> 413 at 98.1-12
 * (2026-12-19): the 47 `toggleDXVK` goldens are frozen, replayed by `wine_facts.rs` alone.
 */
const CASE_FLOOR = 413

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

/** The files that make `GameLibSteamBridge-<appId>` a provisioned bottle holding the title, with an optional engine marker. */
function ownBottle(appId: string, marker?: object): Scenario {
  const bottle = `${BOTTLES}/${bridgeBottle(appId)}`
  return {
    tree: [
      { path: `${bottle}/cxbottle.conf`, type: 'file' },
      {
        path: `${bottle}/drive_c/Program Files (x86)/Steam/steamapps/appmanifest_${appId}.acf`,
        type: 'file'
      },
      ...(marker
        ? [
            {
              path: `${bottle}/.gamelib-engine.json`,
              type: 'file' as const,
              text: JSON.stringify(marker)
            }
          ]
        : [])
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

// ── The DXVK toggles ─────────────────────────────────────────────────────────

type ToggleChannel = 'toggleDXVKNVAPI' | 'toggleVKD3D'

/**
 * A DXVK toggle reads the game's own stored settings only: neither the library nor, for Steam, the bridge bottle. The
 * cases show that for every runner and every state of the title.
 */
function toggleCases(channel: ToggleChannel, hosts: HostOs[]): WineFactsCase[] {
  const rust = { [RUST_WINE_DXVK_INSTALL_REMOVE]: { answer: true } }
  return hosts.flatMap((host) =>
    RUNNERS.flatMap((runner) => {
      const args = [{ appName: APPS[runner], action: 'backup' }]
      const run = (name: string, description: string, ...parts: Scenario[]) =>
        wineCase(
          channel,
          runner,
          host,
          name,
          description,
          args,
          scenario(...parts, { rust })
        )
      const foreign = installed(runner, { platform: FOREIGN[runner] })
      const nativeGame = installed(runner, {
        platform: NATIVE[host][runner],
        macNative: true
      })
      const states =
        runner === 'steam'
          ? [
              run(
                'own-bottle',
                'a Steam title installed in its own bridge bottle',
                foreign,
                titleDoc(runner),
                ownBottle(APPS.steam)
              ),
              run(
                'no-own-bottle',
                'a Steam title without its own bridge bottle',
                foreign,
                titleDoc(runner)
              )
            ]
          : [
              run(
                'own-settings',
                'an installed title with its own stored bottle and prefix',
                foreign,
                titleDoc(runner)
              )
            ]
      return [
        ...states,
        run('not-installed', 'a title with no library entry and no document'),
        ...(hasNative(runner, host)
          ? [run('native', 'a native title', nativeGame, titleDoc(runner))]
          : [])
      ]
    })
  )
}

// ── What Rust answers ────────────────────────────────────────────────────────

const HOSTS: HostOs[] = ['darwin', 'linux', 'win32']

/** The runners whose tool environment `engine_resolve_tool_settings` decides. */
const ENGINE_RUNNERS: RunnerWord[] = ['legendary', 'gog', 'nile', 'sideload']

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

/** The bridge bottle's composed settings, as `steambridge_bridge_bottle_settings` answers them. */
const bridgeSettings = (
  live: boolean,
  bottle = bridgeBottle(APPS.steam),
  type = 'crossover'
) =>
  script(RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS, {
    live,
    settings: {
      wineCrossoverBottle: bottle,
      wineVersion: {
        bin: '/opt/oracle/crossover/wine',
        name: 'CrossOver',
        type
      }
    }
  })

const marker = (kind: string, id: string) => ({
  kind,
  id,
  wineserverBin: ''
})

const WINE_MANAGER_OVERRIDE = 'wine-manager:Wine-Staging-9.0'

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
        bridgeSettings(true)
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

/** Every reason `engine_resolve_tool_settings` can give, and the two ways its answer can fail. */
const ENGINE_STATES: Array<[string, string, Scenario]> = [
  [
    'stored-settings',
    'Rust answers the stored settings',
    resolves({ kind: 'stored', settings: ENGINE_SETTINGS })
  ],
  [
    'bottle-not-created',
    "the title's bottle does not exist yet",
    resolves({ kind: 'unavailable', reason: 'bottle-not-created' })
  ],
  [
    'no-engine',
    'there is no engine',
    resolves({ kind: 'unavailable', reason: 'no-engine' })
  ],
  [
    'invalid-prefix',
    'the stored prefix is not valid',
    resolves({ kind: 'unavailable', reason: 'invalid-prefix' })
  ],
  [
    'not-own-bottle',
    "the bottle is not the title's own",
    resolves({ kind: 'unavailable', reason: 'not-own-bottle' })
  ],
  [
    'resolver-rejects',
    'Rust refuses the resolve call',
    refusal(RUST_ENGINE_RESOLVE_TOOL_SETTINGS, 'engine:bad-args')
  ],
  [
    'resolver-bad-reply',
    'the resolve answer is none of the three shapes',
    resolves({ kind: 'unavailable', reason: 'something-else' })
  ]
]

/** Every state of a Steam title's bridge bottle the Wine-tool path reads. */
const STEAM_STATES: Array<[string, string, Scenario[]]> = [
  ['no-own-bottle', 'no bridge bottle holds the title', []],
  [
    'live-other-bottle',
    "a live bridge runs in a bottle that is not the title's own",
    [ownBottle(APPS.steam), bridgeSettings(true, 'SharedBottle')]
  ],
  [
    'bridge-rejects',
    'Rust cannot answer the bridge bottle settings',
    [
      ownBottle(APPS.steam),
      refusal(RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS, 'steambridge:not-ready')
    ]
  ],
  [
    'idle-crossover-marker',
    'no live bridge, a bottle marked CrossOver',
    [
      ownBottle(APPS.steam, marker('crossover', 'crossover')),
      bridgeSettings(false)
    ]
  ],
  [
    'idle-without-crossover',
    'no live bridge and no CrossOver wine to fall back on',
    [ownBottle(APPS.steam), bridgeSettings(false, undefined, 'wine')]
  ],
  [
    'fallback-engine',
    'a bottle marked for a Wine Manager engine that is installed',
    [
      ownBottle(APPS.steam, marker('wine-manager', 'Wine-Staging-9.0')),
      { games: { [APPS.steam]: { engineOverride: WINE_MANAGER_OVERRIDE } } },
      bridgeSettings(false),
      script(RUST_ENGINE_NON_CROSSOVER_ENGINE, {
        wineBin: '{root}/engines/wine',
        wineserverBin: '{root}/engines/wineserver',
        label: 'Wine-Staging 9.0',
        version: '9.0'
      })
    ]
  ],
  [
    'fallback-engine-missing',
    'the older override key names an engine that is not installed',
    [
      ownBottle(APPS.steam),
      {
        games: {
          [APPS.steam]: { steamEngineOverride: WINE_MANAGER_OVERRIDE }
        }
      },
      bridgeSettings(false),
      script(RUST_ENGINE_NON_CROSSOVER_ENGINE, null)
    ]
  ],
  [
    'non-crossover-marker',
    'a bottle marked for a non-CrossOver engine with no override',
    [
      ownBottle(APPS.steam, marker('wine-manager', 'Wine-Staging-9.0')),
      bridgeSettings(false),
      script(RUST_ENGINE_NON_CROSSOVER_ENGINE, null)
    ]
  ],
  [
    'fallback-engine-bad-reply',
    'the engine answer is neither an engine nor null',
    [
      ownBottle(APPS.steam),
      { games: { [APPS.steam]: { engineOverride: WINE_MANAGER_OVERRIDE } } },
      bridgeSettings(false),
      script(RUST_ENGINE_NON_CROSSOVER_ENGINE, { wineBin: 1 })
    ]
  ]
]

// ── The DXVK toggles, every host ─────────────────────────────────────────────

function toggleEdgeCases(channel: ToggleChannel): WineFactsCase[] {
  return [
    wineCase(
      channel,
      'legendary',
      'darwin',
      'restore',
      'removes the tool',
      [{ appName: APPS.legendary, action: 'restore' }],
      scenario(
        foreignGame('legendary'),
        script(RUST_WINE_DXVK_INSTALL_REMOVE, true)
      )
    ),
    wineCase(
      channel,
      'legendary',
      'darwin',
      'rust-rejects',
      'a failed install reaches the renderer',
      [{ appName: APPS.legendary, action: 'backup' }],
      scenario(
        foreignGame('legendary'),
        refusal(RUST_WINE_DXVK_INSTALL_REMOVE, 'wine_dxvk:copy-failed')
      )
    )
  ]
}

const toggles = (['toggleDXVKNVAPI', 'toggleVKD3D'] as const)
  .map((channel) => [
    ...toggleCases(channel, HOSTS),
    ...toggleEdgeCases(channel)
  ])
  .flat()

// ── Winetricks ───────────────────────────────────────────────────────────────

const WINETRICKS = [
  ['winetricksApply', RUST_WINE_WINETRICKS_APPLY, { state: 'queued' }],
  [
    'winetricksAvailable',
    RUST_WINE_WINETRICKS_AVAILABLE,
    ['vcrun2019', 'd3dx9']
  ],
  ['winetricksInstalled', RUST_WINE_WINETRICKS_INSTALLED, ['vcrun2019']]
] as const

function winetricksCases([
  channel,
  op,
  answer
]: (typeof WINETRICKS)[number]): WineFactsCase[] {
  const make = (
    runner: string,
    host: HostOs,
    name: string,
    description: string,
    inputs: Scenario
  ) => {
    const appName = APPS[runner as RunnerWord] ?? 'some-app'
    const args =
      channel === 'winetricksApply'
        ? [runner, appName, ['vcrun2019']]
        : [runner, appName]
    return wineCase(
      channel,
      runner,
      host,
      name,
      description,
      args,
      scenario(script(op, answer), inputs)
    )
  }
  return [
    ...HOSTS.flatMap((host) =>
      RUNNERS.map((runner) =>
        make(
          runner,
          host,
          'installed',
          'an installed title with a Windows build',
          usable(runner)
        )
      )
    ),
    ...(['darwin', 'linux'] as const).flatMap((host) =>
      RUNNERS.filter((runner) => hasNative(runner, host)).map((runner) =>
        make(runner, host, 'native', 'a native title', nativeGame(runner, host))
      )
    ),
    ...RUNNERS.map((runner) =>
      make(
        runner,
        'darwin',
        'not-installed',
        'a title the library does not hold',
        runner === 'steam' ? {} : resolvesEngine(runner)
      )
    ),
    ...ENGINE_STATES.map(([name, description, state]) =>
      make(
        'legendary',
        'darwin',
        name,
        description,
        scenario(foreignGame('legendary'), titleDoc('legendary'), state)
      )
    ),
    ...STEAM_STATES.map(([name, description, states]) =>
      make(
        'steam',
        'darwin',
        name,
        description,
        scenario(foreignGame('steam'), ...states)
      )
    ),
    make('humble', 'darwin', 'unknown-runner', 'a word no runner is', {}),
    wineCase(
      channel,
      'steam',
      'darwin',
      'id-not-digits',
      'a Steam id that is not digits',
      channel === 'winetricksApply'
        ? ['steam', 'abc', ['vcrun2019']]
        : ['steam', 'abc'],
      script(op, answer)
    ),
    make(
      'legendary',
      'darwin',
      'op-rejects',
      'the Winetricks op itself refuses',
      scenario(usable('legendary'), refusal(op, 'wine_winetricks:busy'))
    )
  ]
}

// ── getEngineState ───────────────────────────────────────────────────────────

const ENGINE_STATE_ANSWER = { engine: 'crossover', preflight: 'ok' }

function engineStateCase(
  runner: string,
  host: HostOs,
  name: string,
  description: string,
  args: unknown[],
  inputs: Scenario = {}
): WineFactsCase {
  return wineCase(
    'getEngineState',
    runner,
    host,
    name,
    description,
    args,
    scenario(script(RUST_ENGINE_STATE_GET, ENGINE_STATE_ANSWER), inputs)
  )
}

const identity = (runner: string, appName = APPS[runner as RunnerWord]) => [
  { runner, appName }
]

const STUB_SCAN = {
  status: 'clean',
  arch: 'x86',
  missingSymbols: [],
  interfaceVersions: {},
  stubbedInterfaces: [],
  shimExportSetVersion: '1',
  scannedAt: '2026-01-01T00:00:00.000Z',
  drmWrapper: 'steamstub'
}

const VERDICTS: Array<[string, string, object]> = [
  ['drm-mode', 'a title in DRM mode', { mode: 'steamclient-layer' }],
  ['drm-ceg', 'a CEG title', { mode: 'tcp', drm: 'ceg' }],
  ['tcp-mode', 'a title in TCP mode', { mode: 'tcp' }],
  [
    'drm-scan-without-mode',
    'a SteamStub scan and no persisted mode',
    { scan: STUB_SCAN }
  ],
  ['verdict-malformed', 'a stored verdict of another shape', { mode: 'other' }]
]

const engineState: WineFactsCase[] = [
  ...HOSTS.flatMap((host) =>
    RUNNERS.flatMap((runner) => [
      engineStateCase(
        runner,
        host,
        'installed',
        'an installed title with a Windows build',
        identity(runner),
        runner === 'steam'
          ? scenario(foreignGame(runner), ownBottle(APPS.steam))
          : foreignGame(runner)
      ),
      ...(hasNative(runner, host)
        ? [
            engineStateCase(
              runner,
              host,
              'native',
              'a native title',
              identity(runner),
              nativeGame(runner, host)
            )
          ]
        : []),
      engineStateCase(
        runner,
        host,
        'not-installed',
        'a title the library does not hold',
        identity(runner)
      )
    ])
  ),
  ...HOSTS.map((host) =>
    engineStateCase(
      'sideload',
      host,
      'browser',
      'a browser game',
      identity('sideload'),
      installed('sideload', { platform: 'Browser' })
    )
  ),
  ...VERDICTS.map(([name, description, bridge]) =>
    engineStateCase(
      'steam',
      'darwin',
      name,
      description,
      identity('steam'),
      scenario(
        installed('steam', { platform: 'Windows', bridge }),
        ownBottle(APPS.steam)
      )
    )
  ),
  engineStateCase(
    'gog',
    'darwin',
    'lookup-fails',
    'a library entry with no install record, so the native test throws',
    identity('gog'),
    { gog: [{ app_name: APPS.gog, runner: 'gog', title: 'Oracle gog' }] }
  ),
  engineStateCase(
    'steam',
    'darwin',
    'id-not-digits',
    'a Steam id that is not digits',
    identity('steam', 'abc')
  ),
  engineStateCase(
    'humble',
    'darwin',
    'unknown-runner',
    'a word no runner is',
    identity('humble', 'some-app')
  ),
  engineStateCase(
    'legendary',
    'darwin',
    'ineligible-key',
    'an empty app name',
    identity('legendary', '')
  ),
  engineStateCase('none', 'darwin', 'no-argument', 'no argument at all', []),
  engineStateCase('none', 'darwin', 'null', 'a null argument', [null]),
  engineStateCase('none', 'darwin', 'string', 'a string argument', ['text']),
  engineStateCase('none', 'darwin', 'no-app-name', 'a runner alone', [
    { runner: 'legendary' }
  ]),
  engineStateCase('none', 'darwin', 'numbers', 'two numbers', [
    { runner: 1, appName: 220 }
  ]),
  engineStateCase(
    'legendary',
    'darwin',
    'op-rejects',
    'the state op itself refuses',
    identity('legendary'),
    scenario(
      foreignGame('legendary'),
      refusal(RUST_ENGINE_STATE_GET, 'engine:bad-args')
    )
  )
]

// ── runWineCommandForGame and callTool ───────────────────────────────────────

const RESULT = { stdout: 'out', stderr: '' }

const COMMAND = ['reg', 'query', 'HKCU']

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

function commandCase(
  runner: string,
  host: HostOs,
  name: string,
  description: string,
  inputs: Scenario,
  extra: Record<string, unknown> = {}
): WineFactsCase {
  return wineCase(
    'runWineCommandForGame',
    runner,
    host,
    name,
    description,
    [
      {
        appName: APPS[runner as RunnerWord] ?? 'some-app',
        runner,
        commandParts: COMMAND,
        ...extra
      }
    ],
    scenario(script(RUST_WINE_RUN_COMMAND_FOR_GAME, RESULT), inputs)
  )
}

const PENDING = { pendingInstall: true, wait: true }

const commandForGame: WineFactsCase[] = [
  ...HOSTS.flatMap((host) =>
    RUNNERS.map((runner) =>
      commandCase(
        runner,
        host,
        'installed',
        'an installed title with a Windows build',
        usable(runner)
      )
    )
  ),
  ...HOSTS.map((host) =>
    commandCase(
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
  ...(['darwin', 'linux'] as const).flatMap((host) =>
    RUNNERS.filter((runner) => hasNative(runner, host)).map((runner) =>
      commandCase(
        runner,
        host,
        'native',
        'a native title',
        scenario(
          nativeGame(runner, host),
          ...(runner === 'steam' ? [ownBottle(APPS.steam)] : [])
        )
      )
    )
  ),
  ...RUNNERS.map((runner) =>
    commandCase(
      runner,
      'darwin',
      'not-installed',
      'a title the library does not hold',
      {}
    )
  ),
  ...ENGINE_RUNNERS.map((runner) =>
    commandCase(
      runner,
      'darwin',
      'no-install-path',
      'a library entry with no install path',
      installed(runner, { platform: FOREIGN[runner], installPath: false })
    )
  ),
  commandCase(
    'steam',
    'darwin',
    'no-install-path',
    'a Steam entry with no install path in its own bottle',
    scenario(
      installed('steam', { platform: 'Windows', installPath: false }),
      ownBottle(APPS.steam)
    )
  ),
  ...ENGINE_STATES.map(([name, description, state]) =>
    commandCase(
      'legendary',
      'darwin',
      name,
      description,
      scenario(foreignGame('legendary'), titleDoc('legendary'), state)
    )
  ),
  ...STEAM_STATES.map(([name, description, states]) =>
    commandCase(
      'steam',
      'darwin',
      name,
      description,
      scenario(foreignGame('steam'), ...states)
    )
  ),
  commandCase(
    'legendary',
    'darwin',
    'renderer-wait-and-verb',
    "the renderer's wait, verb and folder are not passed on",
    usable('legendary'),
    { wait: true, protonVerb: 'run', startFolder: '{root}/elsewhere' }
  ),
  ...HOSTS.map((host) =>
    commandCase(
      'sideload',
      host,
      'pending-install',
      'Run installer before the game is in the library',
      scenario(titleDoc('sideload'), resolvesEngine('sideload')),
      PENDING
    )
  ),
  commandCase(
    'sideload',
    'darwin',
    'pending-install-no-wait',
    'Run installer without wait',
    scenario(titleDoc('sideload'), resolvesEngine('sideload')),
    { pendingInstall: true }
  ),
  ...ENGINE_STATES.map(([name, description, state]) =>
    commandCase(
      'sideload',
      'darwin',
      `pending-install-${name}`,
      `Run installer: ${description}`,
      scenario(titleDoc('sideload'), state),
      PENDING
    )
  ),
  ...RUNNERS.filter((runner) => runner !== 'sideload').map((runner) =>
    commandCase(
      runner,
      'darwin',
      'pending-install',
      'a pending install of a runner that is not sideload',
      {},
      PENDING
    )
  ),
  commandCase(
    'steam',
    'darwin',
    'id-not-digits',
    'a Steam id that is not digits',
    {},
    { appName: 'abc' }
  ),
  commandCase('humble', 'darwin', 'unknown-runner', 'a word no runner is', {}),
  commandCase(
    'legendary',
    'darwin',
    'op-rejects',
    'the command op itself refuses',
    scenario(
      usable('legendary'),
      refusal(RUST_WINE_RUN_COMMAND_FOR_GAME, 'wine_run:bad-command')
    )
  ),
  ...(['darwin', 'win32'] as const).flatMap((host) => [
    wineCase(
      'runWineCommandForGame',
      'none',
      host,
      'no-argument',
      'no argument at all',
      [],
      script(RUST_WINE_RUN_COMMAND_FOR_GAME, RESULT)
    ),
    wineCase(
      'runWineCommandForGame',
      'none',
      host,
      'string',
      'a string argument',
      ['text'],
      script(RUST_WINE_RUN_COMMAND_FOR_GAME, RESULT)
    )
  ])
]

const PAYLOAD_SETTINGS = {
  winePrefix: '{root}/payload/prefix',
  language: 'de',
  wineVersion: {
    bin: '/opt/oracle/payload/wine',
    name: 'payload',
    type: 'wine'
  }
}

function plainCommandCase(
  host: HostOs,
  name: string,
  description: string,
  args: unknown[],
  inputs: Scenario = {}
): WineFactsCase {
  return wineCase(
    'runWineCommand',
    'none',
    host,
    name,
    description,
    args,
    scenario(script(RUST_WINE_RUN_COMMAND, RESULT), inputs)
  )
}

const plainCommand: WineFactsCase[] = [
  ...HOSTS.flatMap((host) => [
    plainCommandCase(
      host,
      'with-settings',
      "the global settings fill every key the payload's gameSettings leaves out",
      [{ commandParts: COMMAND, wait: true, gameSettings: PAYLOAD_SETTINGS }]
    ),
    plainCommandCase(
      host,
      'without-settings',
      'a command with no gameSettings goes through as it came',
      [{ commandParts: COMMAND, protonVerb: 'run' }]
    )
  ]),
  plainCommandCase('darwin', 'string', 'a string argument', ['text']),
  plainCommandCase('darwin', 'no-argument', 'no argument at all', []),
  plainCommandCase(
    'darwin',
    'op-rejects',
    'the command op itself refuses',
    [{ commandParts: COMMAND }],
    refusal(RUST_WINE_RUN_COMMAND, 'wine_run:bad-command')
  )
]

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

const CASES: WineFactsCase[] = [
  ...toggles,
  ...WINETRICKS.flatMap(winetricksCases),
  ...engineState,
  ...commandForGame,
  ...plainCommand,
  ...tools
]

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
    gameConfigs: services.gameConfigs,
    config: services.config,
    managers: services.managers,
    sendFrontendMessage: services.host.sendFrontendMessage,
    appRuntime: services.appRuntime,
    requestRustInvoke: services.host.requestRustInvoke,
    winetricksTarget: (runner, appName, opts) =>
      winetricksTarget.resolveWinetricksTarget(
        engineSource,
        runner,
        appName,
        opts
      ),
    gameCommandFacts: (runner, appName, opts) =>
      gameCommandFacts.gatherGameCommandFacts(
        engineSource,
        runner,
        appName,
        opts
      ),
    steamEngineStateFacts: (appId) =>
      Promise.resolve(
        steamEngineDeps.steamEngineStateFacts(
          { stores: services.stores, paths: services.paths },
          appId
        )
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

  it('answers through the three production fact builders', async () => {
    // Call-through spies: the real functions still run.
    const spies = [
      jest.spyOn(gameCommandFacts, 'gatherGameCommandFacts'),
      jest.spyOn(winetricksTarget, 'resolveWinetricksTarget'),
      jest.spyOn(steamEngineDeps, 'steamEngineStateFacts')
    ]
    for (const id of [
      'callTool/legendary-darwin-installed',
      'winetricksInstalled/legendary-darwin-installed',
      'getEngineState/steam-darwin-installed'
    ]) {
      const testCase = CASES.find((c) => `${c.channel}/${c.id}` === id)
      expect(testCase).toBeDefined()
      await runWineFactsCase(testCase as WineFactsCase, register)
    }
    for (const spy of spies) expect(spy).toHaveBeenCalledTimes(1)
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
