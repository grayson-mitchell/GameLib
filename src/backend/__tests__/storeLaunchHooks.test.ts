/**
 * 62-14: the per-runner hook table is behaviour-identical to the runner
 * branches launcher.ts used to carry.
 */
const gogSetupMock = jest.fn()
const nileSetupMock = jest.fn()
const getNodefaultMock = jest.fn()
const setCurrentGameMock = jest.fn()
const setPresenceMock = jest.fn()
const sendFrontendMessageMock = jest.fn()

jest.mock('backend/storeManagers/gog/setup', () => ({
  __esModule: true,
  default: (...a: unknown[]) => gogSetupMock(...a)
}))
jest.mock('backend/storeManagers/nile/setup', () => ({
  __esModule: true,
  default: (...a: unknown[]) => nileSetupMock(...a)
}))
jest.mock('backend/storeManagers/gog/presence', () => ({
  __esModule: true,
  default: {
    setCurrentGame: (...a: unknown[]) => setCurrentGameMock(...a),
    setPresence: (...a: unknown[]) => setPresenceMock(...a)
  }
}))

import type LogWriter from 'backend/logger/targetWriter'
import { buildLaunchHooks } from 'backend/storeManagers'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
import type { Stores } from 'backend/services/types'

// The hooks are built from deps (66.1-23); the legendary expired flag reads the injected store.
const legendaryStores = {
  legendaryConfigStore: {
    get_nodefault: (...a: unknown[]) => getNodefaultMock(...a)
  }
} as unknown as Stores['legendary']
const storeLaunchHooks = buildLaunchHooks(
  createTestManagerDeps({
    sendFrontendMessage: (...a: unknown[]) => sendFrontendMessageMock(...a),
    stores: createTestStores({ legendary: legendaryStores })
  })
)

const logWriter = {} as LogWriter

beforeEach(() => jest.clearAllMocks())

describe('storeLaunchHooks', () => {
  test('every runner has an entry', () => {
    expect(Object.keys(storeLaunchHooks).sort()).toEqual([
      'gog',
      'legendary',
      'nile',
      'sideload',
      'steam'
    ])
  })

  test('gog prepareLaunch runs gogSetup(appName) then announces launching', async () => {
    await storeLaunchHooks.gog.prepareLaunch!('a1', logWriter)
    expect(gogSetupMock).toHaveBeenCalledWith(expect.anything(), 'a1')
    expect(sendFrontendMessageMock).toHaveBeenCalledWith('gameStatusUpdate', {
      appName: 'a1',
      runner: 'gog',
      status: 'launching'
    })
  })

  test('nile prepareLaunch runs nileSetup(appName)', async () => {
    await storeLaunchHooks.nile.prepareLaunch!('n1', logWriter)
    expect(nileSetupMock).toHaveBeenCalledWith(expect.anything(), 'n1')
  })

  test('legendary, steam and sideload have no prepareLaunch (Epic setup is Rust, 91.2-28)', () => {
    expect(storeLaunchHooks.legendary.prepareLaunch).toBeUndefined()
    expect(storeLaunchHooks.steam.prepareLaunch).toBeUndefined()
    expect(storeLaunchHooks.sideload.prepareLaunch).toBeUndefined()
  })

  test('gog setPresence sets the current game then awaits setPresence', async () => {
    await storeLaunchHooks.gog.setPresence!('a1')
    expect(setCurrentGameMock).toHaveBeenCalledWith(expect.anything(), 'a1')
    expect(setPresenceMock).toHaveBeenCalledTimes(1)
  })

  test('gog clearPresence sets the empty game then awaits setPresence', async () => {
    await storeLaunchHooks.gog.clearPresence!()
    expect(setCurrentGameMock).toHaveBeenCalledWith(expect.anything(), '')
    expect(setPresenceMock).toHaveBeenCalledTimes(1)
  })

  test('other runners have neither presence hook', () => {
    for (const r of ['legendary', 'nile', 'steam', 'sideload'] as const) {
      expect(storeLaunchHooks[r].setPresence).toBeUndefined()
      expect(storeLaunchHooks[r].clearPresence).toBeUndefined()
    }
  })

  test('legendary storeExpired reads the expired flag from the injected store', () => {
    getNodefaultMock.mockReturnValue(true)
    expect(storeLaunchHooks.legendary.storeExpired!()).toBe(true)
    expect(getNodefaultMock).toHaveBeenCalledWith('expired')
    getNodefaultMock.mockReturnValue(undefined)
    expect(storeLaunchHooks.legendary.storeExpired!()).toBe(false)
  })

  test('only legendary has a storeExpired fact', () => {
    for (const r of ['gog', 'nile', 'steam', 'sideload'] as const) {
      expect(storeLaunchHooks[r].storeExpired).toBeUndefined()
    }
  })

  test('no runner has an isOverlayEnabled hook (Epic answers its overlay line in Rust, 91.2-28)', () => {
    for (const r of [
      'legendary',
      'gog',
      'nile',
      'steam',
      'sideload'
    ] as const) {
      expect(storeLaunchHooks[r].isOverlayEnabled).toBeUndefined()
    }
  })

  // 96.3-09 (PD-11): every Steam Play goes through the Rust `steamlaunch_play`, never the funnel, so the steam hook was
  // unreachable and is gone, and the Steam bottle's engine write is the native `persistBottleWineVersion` channel.
  test('no runner has a persistBottleWineVersion hook (the Steam bottle engine write is Rust)', () => {
    for (const r of [
      'legendary',
      'gog',
      'nile',
      'steam',
      'sideload'
    ] as const) {
      expect(Object.keys(storeLaunchHooks[r])).not.toContain(
        'persistBottleWineVersion'
      )
    }
    expect(storeLaunchHooks.steam).toEqual({})
  })
})
