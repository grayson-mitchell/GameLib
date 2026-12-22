import {
  __resetConsoleModeBootForTests,
  shouldStartInConsole,
  startInConsoleOnce
} from '../consoleModeBoot'

beforeEach(() => {
  __resetConsoleModeBootForTests()
})

describe('shouldStartInConsole', () => {
  it('is true for a true setting on the default landing route', () => {
    expect(shouldStartInConsole({ setting: true, pathname: '/' })).toBe(true)
    expect(shouldStartInConsole({ setting: true, pathname: '' })).toBe(true)
  })

  it('is false when the setting is off', () => {
    expect(shouldStartInConsole({ setting: false, pathname: '/' })).toBe(false)
  })

  it('is false when already under /console', () => {
    expect(shouldStartInConsole({ setting: true, pathname: '/console' })).toBe(
      false
    )
  })

  it('is false on any other route (a reload inside Settings or a game page)', () => {
    for (const pathname of [
      '/settings/general',
      '/gamepage/steam/123',
      '/login',
      '/download-manager'
    ]) {
      expect(shouldStartInConsole({ setting: true, pathname })).toBe(false)
    }
  })
})

describe('startInConsoleOnce', () => {
  it('navigates to /console with replace exactly once when the boot value is true', async () => {
    const navigate = jest.fn()
    const read = jest.fn().mockResolvedValue(true)

    await startInConsoleOnce(read, () => '/', navigate)
    await startInConsoleOnce(read, () => '/', navigate)

    expect(read).toHaveBeenCalledTimes(1)
    expect(navigate).toHaveBeenCalledTimes(1)
    expect(navigate).toHaveBeenCalledWith('/console', { replace: true })
  })

  it('does not navigate when the boot value is false', async () => {
    const navigate = jest.fn()
    await startInConsoleOnce(
      jest.fn().mockResolvedValue(false),
      () => '/',
      navigate
    )
    expect(navigate).not.toHaveBeenCalled()
  })

  it('does not navigate when the user left the landing route while the read was in flight', async () => {
    const navigate = jest.fn()
    let pathname = '/'
    const read = jest.fn().mockImplementation(() => {
      pathname = '/settings/general'
      return Promise.resolve(true)
    })
    await startInConsoleOnce(read, () => pathname, navigate)
    expect(navigate).not.toHaveBeenCalled()
  })

  it('does not navigate, and does not throw, when the read fails', async () => {
    const navigate = jest.fn()
    await expect(
      startInConsoleOnce(
        jest.fn().mockRejectedValue(new Error('x')),
        () => '/',
        navigate
      )
    ).resolves.toBeUndefined()
    expect(navigate).not.toHaveBeenCalled()
  })

  it('a later flip of the setting, in either direction, never navigates', async () => {
    const navigate = jest.fn()
    let stored = false
    const read = jest.fn().mockImplementation(() => Promise.resolve(stored))

    await startInConsoleOnce(read, () => '/', navigate) // boot: off
    stored = true // toggled on during the session
    await startInConsoleOnce(read, () => '/', navigate)
    stored = false // and back off
    await startInConsoleOnce(read, () => '/', navigate)

    expect(read).toHaveBeenCalledTimes(1)
    expect(navigate).not.toHaveBeenCalled()
  })
})
