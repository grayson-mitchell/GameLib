/**
 * 62-14: the per-runner hook table is behaviour-identical to the runner
 * branches launcher.ts used to carry.
 */
const getNodefaultMock = jest.fn()
const sendFrontendMessageMock = jest.fn()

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

  // 92.3-12: the nile setup runs in Rust through the prefix hook (92.3-10), so the nile arm is empty like GOG's.
  test('nile answers {} (no nileSetup arm: nile setup is Rust, 92.3-10, 92.3-12)', () => {
    expect(storeLaunchHooks.nile).toEqual({})
  })

  test('gog, legendary, nile, steam and sideload have no prepareLaunch (Epic setup is Rust, 91.2-28; GOG setup is Rust, 92.1-12; nile setup is Rust, 92.3-12)', () => {
    expect(storeLaunchHooks.gog.prepareLaunch).toBeUndefined()
    expect(storeLaunchHooks.nile.prepareLaunch).toBeUndefined()
    expect(storeLaunchHooks.legendary.prepareLaunch).toBeUndefined()
    expect(storeLaunchHooks.steam.prepareLaunch).toBeUndefined()
    expect(storeLaunchHooks.sideload.prepareLaunch).toBeUndefined()
  })

  test('no runner has a presence hook (GOG presence is Rust, 92.1-10, 92.1-12)', () => {
    for (const r of [
      'gog',
      'legendary',
      'nile',
      'steam',
      'sideload'
    ] as const) {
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
