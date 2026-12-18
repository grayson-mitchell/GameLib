/**
 * The engine/Wine facts oracle (98.1-02): records what the TypeScript does for the ten engine/Wine channels, from the real
 * resolvers, fact builders and library managers, so 98.1-12 to 98.1-14 can build the Rust fact gatherer against the
 * goldens after the TypeScript is gone. `GAMELIB_WRITE_WINE_FACTS_GOLDEN=1` writes; the default compares.
 */
import { homedir, tmpdir } from 'os'
import * as gameCommandFacts from 'backend/services/gameCommandFacts'
import * as winetricksTarget from 'backend/services/winetricksTarget'
import * as steamEngineDeps from 'backend/storeManagers/steam/engine/steamEngineDeps'
import { GogRouterLibrary } from 'backend/storeManagers/gog/router/gogRouterLibrary'
import { LegendaryRouterLibrary } from 'backend/storeManagers/legendary/router/legendaryRouterLibrary'
import { NileRouterLibrary } from 'backend/storeManagers/nile/router/nileRouterLibrary'
import { SideloadRouterLibrary } from 'backend/storeManagers/sideload/router/sideloadRouterLibrary'
import SteamLibraryManager from 'backend/storeManagers/steam/library'
import * as compatibilityLayers from 'backend/utils/compatibility_layers'
import { RUST_WINE_DXVK_INSTALL_REMOVE } from 'common/types/sidecarTransport'
import {
  assertWineFactsManifest,
  expectEmptyWineFactsCasesToFail,
  productionLibrary,
  runWineFactsCase,
  syncWineFactsManifest,
  WINE,
  writeOrCompareWineFactsGolden,
  type HostOs,
  type RunnerWord,
  type Scenario,
  type WineFactsCase,
  type WineFactsGolden
} from '../harness'

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 16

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
              is_mac_native: options.macNative === true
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

type ToggleChannel = 'toggleDXVK' | 'toggleDXVKNVAPI' | 'toggleVKD3D'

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
        run('native', 'a native title', nativeGame, titleDoc(runner))
      ]
    })
  )
}

const CASES: WineFactsCase[] = [...toggleCases('toggleDXVK', ['darwin'])]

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

  it('has no fake fact builder', () => {
    expect(jest.isMockFunction(gameCommandFacts.gatherGameCommandFacts)).toBe(
      false
    )
    expect(jest.isMockFunction(winetricksTarget.resolveWinetricksTarget)).toBe(
      false
    )
    expect(jest.isMockFunction(steamEngineDeps.steamEngineStateFacts)).toBe(
      false
    )
  })

  it.each(CASES.map((c) => [`${c.channel}/${c.id}`, c] as const))(
    '%s',
    async (_name, testCase) => {
      const golden = await runWineFactsCase(testCase)
      recorded.push(golden)
      writeOrCompareWineFactsGolden(testCase, golden)
    }
  )

  it('scripted every Rust call a case made and recorded no host path', () => {
    expect(recorded.length).toBe(CASES.length)
    const text = JSON.stringify(recorded)
    expect(text).not.toContain('unscripted')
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
