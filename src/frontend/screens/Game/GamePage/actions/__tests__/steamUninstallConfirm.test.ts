/**
 * quick 261112-90h: the pure decision behind the game-page Steam Uninstall.
 * No jsdom (see rowAction.test.ts): a plain function call, no rendering.
 */
import {
  CLOSED_STEAM_DELETE_ROUTE,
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
