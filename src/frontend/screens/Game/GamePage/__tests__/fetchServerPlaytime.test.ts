/**
 * `fetchServerPlaytime` (debug/epic-at-boot, the 2026-12-11 empty-app-name todo): the game page footer asked
 * `getPlaytimeFromRunner` with whatever `gameInfo.app_name` held, so a nameless entry (the backend's miss stub)
 * sent `''` and the native channel's `too_small` rejection was never caught.
 */
import { fetchServerPlaytime } from '../fetchServerPlaytime'

function stubApi(api: {
  fetchPlaytimeFromServer: jest.Mock
  logError?: jest.Mock
}) {
  ;(globalThis as unknown as { window: unknown }).window = {
    api: { logError: jest.fn(), ...api }
  }
}

describe('fetchServerPlaytime', () => {
  it('sends nothing for an empty app name', async () => {
    const fetchPlaytimeFromServer = jest.fn()
    stubApi({ fetchPlaytimeFromServer })

    await expect(fetchServerPlaytime('legendary', '')).resolves.toBeUndefined()

    expect(fetchPlaytimeFromServer).not.toHaveBeenCalled()
  })

  it('answers what the channel answers for a real name', async () => {
    const fetchPlaytimeFromServer = jest.fn().mockResolvedValue(42)
    stubApi({ fetchPlaytimeFromServer })

    await expect(fetchServerPlaytime('gog', '1207658924')).resolves.toBe(42)

    expect(fetchPlaytimeFromServer).toHaveBeenCalledWith('gog', '1207658924')
  })

  it('catches a rejection: it answers undefined and logs instead of leaving an unhandled rejection', async () => {
    const fetchPlaytimeFromServer = jest
      .fn()
      .mockRejectedValue(new Error('[GAMELIB_IPC_INVALID_ARGS] paths=1'))
    const logError = jest.fn()
    stubApi({ fetchPlaytimeFromServer, logError })

    await expect(
      fetchServerPlaytime('legendary', 'Rosemallow')
    ).resolves.toBeUndefined()

    expect(logError).toHaveBeenCalledTimes(1)
    expect(String(logError.mock.calls[0]?.[0])).toContain('Rosemallow')
  })
})
