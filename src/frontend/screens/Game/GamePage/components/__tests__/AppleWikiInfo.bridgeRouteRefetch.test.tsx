/**
 * @jest-environment jsdom
 */
/**
 * quick 261205-9sp: the game page's bridge-route row refetches its verdict when
 * a library push replaces this game's entry (todo 2026-12-04-game-page-bridge-
 * route-row-does-not-refetch-after-a-library-push). The push is fired through
 * the real `applyGamePushes` store action, which is where every renderer push
 * ends (`initStateSubscriptions.ts` `handleGamePush` -> `flushGamePushes`).
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import { use as registerI18nextPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, render } from '@testing-library/react'
import type { GameInfo } from 'common/types'
import type { SteamBridgeRouteVerdict } from 'common/types/steam'
import type { GameContextType } from 'frontend/types'
import useLibraryState from 'frontend/state/libraryState'
import { resetAllStores } from 'frontend/state/storeKit'
import GameContext from '../../../GameContext'
import AppleWikiInfo from '../AppleWikiInfo'

void registerI18nextPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

// Plain functions behind mutable variables, not jest.fn(): the frontend jest
// config sets resetMocks, which drops a jest.fn implementation before each test.
let bridgeRouteCalls: string[] = []
let bridgeRouteImpl: (
  appName: string
) => Promise<SteamBridgeRouteVerdict> = () =>
  Promise.reject(new Error('no verdict queued'))

/** Answers each call with the next queued verdict, in order. */
function queueVerdicts(...verdicts: SteamBridgeRouteVerdict[]): void {
  const queue = [...verdicts]
  bridgeRouteImpl = () => {
    const next = queue.shift()
    return next
      ? Promise.resolve(next)
      : Promise.reject(new Error('verdict queue empty'))
  }
}

const VISIBLE: SteamBridgeRouteVerdict = {
  route: 'bottle',
  reason: 'user-forced-bottle',
  knownBadReason: null,
  missingSymbols: [],
  noticeRequired: false,
  stubbedInterfaces: [],
  identityFallback: false,
  autoCloud: false,
  userRoute: 'bottle',
  installedIn: 'bottle'
}

const NOT_ELIGIBLE: SteamBridgeRouteVerdict = {
  route: 'not-eligible',
  reason: null,
  knownBadReason: null,
  missingSymbols: [],
  noticeRequired: false,
  stubbedInterfaces: [],
  identityFallback: false,
  autoCloud: false,
  userRoute: null,
  installedIn: null
}

const steamGame = (app_name: string, is_installed: boolean): GameInfo =>
  ({
    app_name,
    runner: 'steam',
    title: `Steam ${app_name}`,
    is_installed,
    is_mac_native: false
  }) as unknown as GameInfo

const gogGame = (app_name: string): GameInfo =>
  ({
    app_name,
    runner: 'gog',
    title: `GOG ${app_name}`,
    is_installed: true
  }) as unknown as GameInfo

/** A fresh, deserialised copy: what a real push delivers. */
const clone = (info: GameInfo): GameInfo =>
  JSON.parse(JSON.stringify(info)) as GameInfo

const DEFAULT_IS: GameContextType['is'] = {
  installing: false,
  importing: false,
  installingWinetricksPackages: false,
  installingRedist: false,
  preparingDrm: false,
  downloadingEngine: false,
  startingSteam: false,
  launching: false,
  linux: false,
  linuxNative: false,
  mac: false,
  macNative: false,
  moving: false,
  native: false,
  notAvailable: false,
  notInstallable: false,
  notSupportedGame: false,
  playing: false,
  queued: false,
  reparing: false,
  sideloaded: false,
  settingUpBottle: false,
  syncing: false,
  uninstalling: false,
  updating: false,
  win: false,
  notPlayableOffline: false
}

// Truthy, with no codeweavers, applegamingwiki or steamInfo, so the route row
// is the only row that can render.
const WIKI_INFO: NonNullable<GameContextType['wikiInfo']> = {
  pcgamingwiki: null,
  applegamingwiki: null,
  codeweavers: null,
  howlongtobeat: null,
  gamesdb: null,
  steamInfo: null,
  umuId: null
}

const contextFor = (gameInfo: GameInfo): GameContextType => ({
  appName: gameInfo.app_name,
  runner: gameInfo.runner,
  gameInfo,
  gameExtraInfo: null,
  gameSettings: null,
  gameInstallInfo: null,
  is: { ...DEFAULT_IS },
  statusContext: undefined,
  status: undefined,
  wikiInfo: WIKI_INFO
})

const tree = (prop: GameInfo) => (
  <GameContext.Provider value={contextFor(prop)}>
    <AppleWikiInfo gameInfo={prop} />
  </GameContext.Provider>
)

const mount = async (prop: GameInfo) => {
  const view = render(tree(prop))
  await act(async () => {})
  return view
}

const push = async (...infos: GameInfo[]) => {
  act(() => useLibraryState.getState().applyGamePushes(infos))
  await act(async () => {})
}

const routeRow = (container: HTMLElement) =>
  container.querySelector('span.steamBridgeRouteRow')

let entry620: GameInfo

beforeEach(() => {
  bridgeRouteCalls = []
  bridgeRouteImpl = () => Promise.reject(new Error('no verdict queued'))
  Object.assign(window, {
    api: {
      getSteamBridgeRoute: (appName: string) => {
        bridgeRouteCalls.push(appName)
        return bridgeRouteImpl(appName)
      },
      getGamelibFixStatus: () => Promise.resolve(null)
    }
  })
  entry620 = steamGame('620', true)
  useLibraryState.setState({
    steamLibrary: [entry620],
    epicLibrary: [],
    gogLibrary: [],
    amazonLibrary: [],
    sideloadedLibrary: []
  })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

describe('AppleWikiInfo bridge-route row refetch', () => {
  it('Test 1: mounting a Steam game fetches the route once and shows the row', async () => {
    queueVerdicts(VISIBLE)
    const { container } = await mount(clone(entry620))
    expect(bridgeRouteCalls).toEqual(['620'])
    expect(routeRow(container)).not.toBeNull()
  })

  it('Test 2: a push for this game that flips is_installed refetches and shows the new verdict', async () => {
    queueVerdicts(VISIBLE, NOT_ELIGIBLE)
    const { container } = await mount(clone(entry620))
    expect(routeRow(container)).not.toBeNull()

    await push(steamGame('620', false))

    expect(bridgeRouteCalls).toHaveLength(2)
    expect(bridgeRouteCalls).toEqual(['620', '620'])
    expect(routeRow(container)).toBeNull()
  })

  it('Test 3: a push of this game as held (same content, a new object) refetches', async () => {
    queueVerdicts(VISIBLE, VISIBLE)
    await mount(clone(entry620))

    await push(clone(entry620))

    expect(bridgeRouteCalls).toHaveLength(2)
  })

  it("Test 4: a push for a different Steam game does not refetch this game's route", async () => {
    queueVerdicts(VISIBLE, VISIBLE)
    await mount(clone(entry620))

    await push(steamGame('730', true))

    expect(useLibraryState.getState().steamLibrary).toHaveLength(2)
    expect(bridgeRouteCalls).toEqual(['620'])
  })

  it('Test 5: a re-render with a new gameInfo object whose fields are unchanged does not refetch', async () => {
    queueVerdicts(VISIBLE, VISIBLE)
    const prop = clone(entry620)
    const { rerender } = await mount(prop)

    rerender(tree({ ...prop }))
    await act(async () => {})

    expect(bridgeRouteCalls).toEqual(['620'])
  })

  it("Test 6: an earlier fetch's verdict that resolves after a newer one is never applied", async () => {
    const resolvers: ((verdict: SteamBridgeRouteVerdict) => void)[] = []
    bridgeRouteImpl = () =>
      new Promise<SteamBridgeRouteVerdict>((resolve) => {
        resolvers.push(resolve)
      })
    /** Resolves call `index` (0-based) and flushes the resulting render. */
    const settle = async (index: number, verdict: SteamBridgeRouteVerdict) => {
      const resolve = resolvers[index]
      if (!resolve) throw new Error(`no bridge-route call ${index} to settle`)
      act(() => resolve(verdict))
      await act(async () => {})
    }
    const { container } = await mount(clone(entry620))
    await settle(0, VISIBLE)
    expect(routeRow(container)).not.toBeNull()

    await push(clone(entry620))
    await push(clone(entry620))
    expect(bridgeRouteCalls).toHaveLength(3)

    await settle(2, NOT_ELIGIBLE)
    expect(routeRow(container)).toBeNull()
    await settle(1, VISIBLE)
    expect(routeRow(container)).toBeNull()
  })

  it('Test 7: a non-Steam game never fetches the route, before or after a push', async () => {
    queueVerdicts(VISIBLE, VISIBLE)
    const witcher = gogGame('1207664663')
    useLibraryState.setState({ gogLibrary: [witcher] })
    await mount(clone(witcher))

    await push(clone(witcher))

    expect(useLibraryState.getState().gogLibrary[0]).not.toBe(witcher)
    expect(bridgeRouteCalls).toEqual([])
  })
})
