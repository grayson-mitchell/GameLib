/**
 * 90.5 D-12: setLaunchWithoutSteam sends one write, then confirms it by reading the game's
 * settings back. The poll runs on jest fake timers over a spied window.api.
 */
import 'frontend/testUtils/tauriWindow'
import {
  SETTING_POLL_INTERVAL_MS,
  SETTING_POLL_TIMEOUT_MS,
  isLaunchWithoutSteamWritePending,
  liveLaunchWithoutSteamSetting,
  setLaunchWithoutSteam
} from '../launchWithoutSteamSetting'

let setSetting: jest.Mock
let requestGameSettings: jest.Mock

/** `reads` are the answers to successive settings reads; the last repeats. An Error rejects. */
const useApi = (reads: unknown[]) => {
  let n = 0
  setSetting = jest.fn()
  requestGameSettings = jest.fn(() => {
    const answer = reads[Math.min(n++, reads.length - 1)]
    return answer instanceof Error
      ? Promise.reject(answer)
      : Promise.resolve(answer)
  })
  ;(window as unknown as { api: object }).api = {
    setSetting,
    requestGameSettings
  }
}

beforeEach(() => jest.useFakeTimers())
afterEach(() => jest.useRealTimers())

describe('setLaunchWithoutSteam', () => {
  it('sends one setSetting and resolves true on the first read showing it off', async () => {
    useApi([{ launchWithoutSteam: false }])
    await expect(setLaunchWithoutSteam('264160', false)).resolves.toBe(true)
    expect(setSetting).toHaveBeenCalledTimes(1)
    expect(setSetting).toHaveBeenCalledWith({
      appName: '264160',
      key: 'launchWithoutSteam',
      value: false
    })
    expect(requestGameSettings).toHaveBeenCalledWith('264160')
  })

  it('treats an absent setting as off', async () => {
    useApi([{}])
    await expect(setLaunchWithoutSteam('264160', false)).resolves.toBe(true)
  })

  it('treats a rejected read as a miss and carries on', async () => {
    useApi([new Error('read failed'), { launchWithoutSteam: false }])
    const p = setLaunchWithoutSteam('264160', false)
    await jest.advanceTimersByTimeAsync(SETTING_POLL_INTERVAL_MS)
    await expect(p).resolves.toBe(true)
    expect(requestGameSettings).toHaveBeenCalledTimes(2)
    expect(setSetting).toHaveBeenCalledTimes(1)
  })

  it('resolves false when the setting never lands by the deadline', async () => {
    useApi([{ launchWithoutSteam: true }])
    const p = setLaunchWithoutSteam('264160', false)
    await jest.advanceTimersByTimeAsync(SETTING_POLL_TIMEOUT_MS + 500)
    await expect(p).resolves.toBe(false)
    expect(setSetting).toHaveBeenCalledTimes(1)
  })

  it('on=true resolves true only once a read shows it on', async () => {
    useApi([{ launchWithoutSteam: false }, {}, { launchWithoutSteam: true }])
    const p = setLaunchWithoutSteam('264160', true)
    await jest.advanceTimersByTimeAsync(SETTING_POLL_INTERVAL_MS * 3)
    await expect(p).resolves.toBe(true)
    expect(requestGameSettings).toHaveBeenCalledTimes(3)
    expect(setSetting).toHaveBeenCalledWith({
      appName: '264160',
      key: 'launchWithoutSteam',
      value: true
    })
  })

  it.each([
    ['confirmed', { launchWithoutSteam: false }, true],
    ['never confirmed', { launchWithoutSteam: true }, false]
  ])(
    'marks the game as pending until the write is %s',
    async (_name, read, result) => {
      useApi([read])
      const p = setLaunchWithoutSteam('264160', false)
      expect(isLaunchWithoutSteamWritePending('264160')).toBe(true)
      expect(isLaunchWithoutSteamWritePending('730')).toBe(false)
      await jest.advanceTimersByTimeAsync(SETTING_POLL_TIMEOUT_MS + 500)
      await expect(p).resolves.toBe(result)
      expect(isLaunchWithoutSteamWritePending('264160')).toBe(false)
    }
  )

  it('the live port is this writer', () => {
    expect(liveLaunchWithoutSteamSetting.set).toBe(setLaunchWithoutSteam)
  })
})
