/**
 * Guard tests for `handleNonAvailableGames` (debug/epic-at-boot, the 2026-12-11 todo
 * "isGameAvailable and getPlaytimeFromRunner are invoked with an empty app name at boot").
 *
 * The backend's miss stub for a title its library cannot read carries `app_name: ''`. A card that adopted it
 * reached `handleNonAvailableGames('', runner)` for one render (hasStatus reads `appName` from the live prop and
 * `is_installed` from state the sync effect only updates after the render), and the native `isGameAvailable`
 * refuses an empty `appName` (`too_small`). Nothing caught the rejection, so every boot logged an
 * `unhandled-rejection IpcValidationError`.
 *
 * Same stubbing convention as reconcileNonAvailableGames.test.ts: this project's jest environment is `node`, and
 * `constants.ts` seeds its list from `window.localStorage` once at import time, so each test stubs a fake `window`
 * on `globalThis` and loads a fresh module copy with `jest.isolateModules`.
 */
import type { Runner } from 'common/types'

type FakeLocalStorage = {
  getItem: (key: string) => string | null
  setItem: (key: string, value: string) => void
}

type ConstantsModule = typeof import('../constants')

function load(api: {
  isGameAvailable: jest.Mock
  getGameInfo?: jest.Mock
  logError?: jest.Mock
}): { constants: ConstantsModule; backing: Map<string, string> } {
  const backing = new Map<string, string>()
  const storage: FakeLocalStorage = {
    getItem: (key) => (backing.has(key) ? (backing.get(key) as string) : null),
    setItem: (key, value) => {
      backing.set(key, value)
    }
  }
  ;(globalThis as unknown as { window: unknown }).window = {
    localStorage: storage,
    api: { logError: jest.fn(), getGameInfo: jest.fn(), ...api }
  }
  let constants!: ConstantsModule
  jest.isolateModules(() => {
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    constants = require('../constants')
  })
  return { constants, backing }
}

const runners: Runner[] = ['legendary', 'gog', 'nile', 'steam', 'sideload']

describe('handleNonAvailableGames', () => {
  it.each(runners)(
    'an empty app name (%s) asks nothing, answers available and lists nothing',
    async (runner) => {
      const isGameAvailable = jest.fn()
      const { constants, backing } = load({ isGameAvailable })

      await expect(constants.handleNonAvailableGames('', runner)).resolves.toBe(
        true
      )

      expect(isGameAvailable).not.toHaveBeenCalled()
      expect(backing.has('nonAvailableGames')).toBe(false)
    }
  )

  it('a check that rejects is caught: it answers available, logs, and leaves the list alone', async () => {
    const isGameAvailable = jest
      .fn()
      .mockRejectedValue(new Error('[GAMELIB_IPC_INVALID_ARGS] boom'))
    const logError = jest.fn()
    const { constants, backing } = load({ isGameAvailable, logError })

    await expect(
      constants.handleNonAvailableGames('Rosemallow', 'legendary')
    ).resolves.toBe(true)

    expect(isGameAvailable).toHaveBeenCalledTimes(1)
    expect(logError).toHaveBeenCalledTimes(1)
    expect(String(logError.mock.calls[0]?.[0])).toContain('Rosemallow')
    // Failing closed would hide an installed game: the list was not written.
    expect(backing.has('nonAvailableGames')).toBe(false)
  })

  it('a real name is still checked and the verdict still lists a game whose files are gone', async () => {
    const isGameAvailable = jest.fn().mockResolvedValue(false)
    const getGameInfo = jest.fn().mockResolvedValue({ is_installed: true })
    const { constants, backing } = load({ isGameAvailable, getGameInfo })

    await expect(
      constants.handleNonAvailableGames('Rosemallow', 'legendary')
    ).resolves.toBe(false)

    expect(isGameAvailable).toHaveBeenCalledWith({
      appName: 'Rosemallow',
      runner: 'legendary'
    })
    expect(JSON.parse(backing.get('nonAvailableGames') ?? '[]')).toEqual([
      'Rosemallow'
    ])
  })
})
