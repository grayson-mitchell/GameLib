/**
 * quick 261112-90h: the pure decision behind the game-page Steam Uninstall.
 * No jsdom (see rowAction.test.ts): a plain function call, no rendering.
 */
import {
  CLOSED_STEAM_DELETE_ROUTE,
  readSteamDeleteRoute,
  steamUninstallNeedsConfirm,
  uninstallNeedsConfirm
} from '../steamUninstallConfirm'

describe('steamUninstallNeedsConfirm', () => {
  it('a delegated route skips the modal (Steam confirms, D-05)', () => {
    expect(
      steamUninstallNeedsConfirm({ gamelibDelete: false, delegated: true })
    ).toBe(false)
  })

  it('a GameLib-delete route confirms', () => {
    expect(
      steamUninstallNeedsConfirm({ gamelibDelete: true, delegated: false })
    ).toBe(true)
  })

  it('bridge/bottle/unadopted routes (neither flag) confirm', () => {
    expect(
      steamUninstallNeedsConfirm({ gamelibDelete: false, delegated: false })
    ).toBe(true)
  })

  it.each([undefined, null, {}, { delegated: 'yes' }, 'delegated', 1])(
    'unsure input %j fails closed',
    (route) => {
      expect(steamUninstallNeedsConfirm(route)).toBe(true)
    }
  )

  it('a contradictory reply fails closed', () => {
    expect(
      steamUninstallNeedsConfirm({ gamelibDelete: true, delegated: true })
    ).toBe(true)
  })

  it('the closed fallback confirms', () => {
    expect(steamUninstallNeedsConfirm(CLOSED_STEAM_DELETE_ROUTE)).toBe(true)
  })
})

/** quick 261228-ue7: the one decision the game page and the library card share. */
describe('uninstallNeedsConfirm', () => {
  const getSteamDeleteRoute = jest.fn()

  beforeEach(() => {
    Object.assign(globalThis, { window: { api: { getSteamDeleteRoute } } })
  })

  it.each(['legendary', 'gog', 'nile', 'sideload'] as const)(
    'a %s game confirms without asking the route',
    async (runner) => {
      await expect(uninstallNeedsConfirm('g1', runner)).resolves.toBe(true)
      expect(getSteamDeleteRoute).not.toHaveBeenCalled()
    }
  )

  it('a delegated Steam route skips the box', async () => {
    getSteamDeleteRoute.mockResolvedValue({
      gamelibDelete: false,
      delegated: true
    })

    await expect(uninstallNeedsConfirm('440', 'steam')).resolves.toBe(false)
    expect(getSteamDeleteRoute.mock.calls).toEqual([['440']])
  })

  it.each([
    { gamelibDelete: true, delegated: false },
    { gamelibDelete: false, delegated: false },
    'delegated',
    null
  ])('a Steam route of %j confirms', async (route) => {
    getSteamDeleteRoute.mockResolvedValue(route)

    await expect(uninstallNeedsConfirm('440', 'steam')).resolves.toBe(true)
  })

  it('a rejected route query confirms', async () => {
    getSteamDeleteRoute.mockRejectedValue(new Error('invalid args'))

    await expect(uninstallNeedsConfirm('440', 'steam')).resolves.toBe(true)
  })
})

/** quick 261231-cdj: the one reader of the route channel. A bridge bottle never reads as checked by default. */
describe('readSteamDeleteRoute', () => {
  const getSteamDeleteRoute = jest.fn()
  const route = { gamelibDelete: false, delegated: false }
  const bottle = {
    name: 'GameLibSteamBridge-440',
    contents: { found: ['drive_c/Games'], complete: true }
  }
  const unchecked = {
    name: 'GameLibSteamBridge-440',
    contents: { found: [], complete: false }
  }

  const onPlatform = (platform: string) =>
    Object.assign(globalThis, {
      window: { platform, api: { getSteamDeleteRoute } }
    })

  beforeEach(() => onPlatform('darwin'))

  it('answers the reply when it is readable', async () => {
    getSteamDeleteRoute.mockResolvedValue({ ...route, bridgeBottle: bottle })
    await expect(readSteamDeleteRoute('440')).resolves.toEqual({
      ...route,
      bridgeBottle: bottle
    })

    getSteamDeleteRoute.mockResolvedValue({ ...route, bridgeBottle: null })
    await expect(readSteamDeleteRoute('440')).resolves.toEqual({
      ...route,
      bridgeBottle: null
    })
  })

  it.each([
    null,
    'x',
    {},
    route,
    { ...route, bridgeBottle: {} },
    { ...route, bridgeBottle: { name: 7, contents: bottle.contents } },
    { ...route, bridgeBottle: { ...bottle, contents: { found: [] } } },
    { ...route, bridgeBottle: { ...bottle, extra: true } }
  ])('on macOS the reply %j is an unchecked bottle', async (reply) => {
    getSteamDeleteRoute.mockResolvedValue(reply)

    const read = await readSteamDeleteRoute('440')

    expect(read.bridgeBottle).toEqual(unchecked)
    expect(steamUninstallNeedsConfirm(read)).toBe(true)
  })

  it('on macOS a rejected query is closed, with an unchecked bottle', async () => {
    getSteamDeleteRoute.mockRejectedValue(new Error('invalid args'))

    await expect(readSteamDeleteRoute('440')).resolves.toEqual({
      ...route,
      bridgeBottle: unchecked
    })
  })

  it.each([
    ['linux', '440'],
    ['win32', '440'],
    ['darwin', 'abc']
  ])('a rejected query on %s for %s names no bottle', async (platform, app) => {
    onPlatform(platform)
    getSteamDeleteRoute.mockRejectedValue(new Error('invalid args'))

    await expect(readSteamDeleteRoute(app)).resolves.toEqual({
      ...route,
      bridgeBottle: null
    })
  })
})
