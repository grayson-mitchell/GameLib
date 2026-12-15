import { mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import type { GameSettings } from 'common/types'
import { getBottleGameSettings } from '../bottleGameSettings'

/**
 * The per-game overlay override the router's `getSettings` merges back (60-UAT G3, T-60-06-01), moved with its two
 * helpers out of the deleted TS overlay policy (97.3-14): 'on' and 'off' only; anything else stays Automatic, which
 * reads as no `steamOverlayOverride` at all.
 */
const mockDir = mkdtempSync(join(tmpdir(), 'gamelib-overlay-cfg-'))
const base = { wineVersion: { name: 'stock' } } as unknown as GameSettings
const handle = (appId: string) =>
  ({
    appId,
    deps: {
      paths: { gamesConfigPath: mockDir },
      steamBottle: { getSteamBottleSettings: () => base }
    }
  }) as unknown as Parameters<typeof getBottleGameSettings>[0]

afterAll(() => rmSync(mockDir, { recursive: true, force: true }))

describe('getBottleGameSettings overlay override', () => {
  test.each([
    ['on', 'on'],
    ['off', 'off']
  ])('a stored %p is merged as %p', async (stored, merged) => {
    writeFileSync(
      join(mockDir, '620.json'),
      JSON.stringify({ '620': { steamOverlayOverride: stored } })
    )
    expect(
      (await getBottleGameSettings(handle('620'))).steamOverlayOverride
    ).toBe(merged)
  })

  test.each(['automatic', 'junk', 7, null])(
    'a stored %p stays Automatic (no override merged)',
    async (stored) => {
      writeFileSync(
        join(mockDir, '630.json'),
        JSON.stringify({ '630': { steamOverlayOverride: stored } })
      )
      const settings = await getBottleGameSettings(handle('630'))
      expect(settings).not.toHaveProperty('steamOverlayOverride')
    }
  )

  test.each(['../1', '', '12a'])('a bad appId %p reads nothing', async (id) => {
    const settings = await getBottleGameSettings(handle(id))
    expect(settings).not.toHaveProperty('steamOverlayOverride')
  })

  test('a missing file reads nothing', async () => {
    expect(await getBottleGameSettings(handle('111'))).toBe(base)
  })

  test('an invalid JSON file reads nothing', async () => {
    writeFileSync(join(mockDir, '222.json'), '{nope')
    expect(await getBottleGameSettings(handle('222'))).toBe(base)
  })
})
