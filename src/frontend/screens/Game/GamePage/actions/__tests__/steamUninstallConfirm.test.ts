import { readSteamDeleteRoute } from '../steamUninstallConfirm'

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
    expect(read.delegated).toBe(false)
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
