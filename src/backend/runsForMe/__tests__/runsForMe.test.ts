const sendFrontendMessage = jest.fn()
/**
 * Quick 261029-mkz: backend persistence + auto-set rules for "Runs for me".
 * The store is an in-memory fake; backend/ipc is mocked.
 */
const mockData: { games?: Record<string, string> } = {}

const deps = {
  sendFrontendMessage,
  stores: {
    runsForMe: {
      runsForMeStore: {
        get: (key: 'games', def: unknown) =>
          mockData[key] === undefined ? def : mockData[key],
        set: (key: 'games', value: Record<string, string>) => {
          mockData[key] = value
        }
      }
    }
  } as never
}
jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Backend: 'Backend' }
}))

import { logInfo, logWarning } from 'backend/logger'
import {
  getRunsForMeMap,
  recordPlaySession,
  setRunsForMeByUser
} from '../index'

const mockedSend = sendFrontendMessage

describe('runsForMe backend', () => {
  beforeEach(() => {
    delete mockData.games
  })

  it('auto-sets at 60 s and pushes the full map once', () => {
    recordPlaySession(deps, 'a', 'gog', 60_000, 'darwin')
    expect(getRunsForMeMap(deps)).toEqual({ a_gog: 'auto' })
    expect(mockedSend).toHaveBeenCalledTimes(1)
    expect(mockedSend).toHaveBeenCalledWith('runsForMeChanged', {
      a_gog: 'auto'
    })
  })

  it('does nothing at 59 s', () => {
    recordPlaySession(deps, 'a', 'gog', 59_000, 'darwin')
    expect(getRunsForMeMap(deps)).toEqual({})
    expect(mockedSend).not.toHaveBeenCalled()
  })

  it('user-off is never overwritten by auto; user-on can be set later', () => {
    setRunsForMeByUser(deps, 'a', 'gog', false)
    mockedSend.mockClear()
    recordPlaySession(deps, 'a', 'gog', 600_000, 'darwin')
    expect(getRunsForMeMap(deps)).toEqual({ a_gog: 'user-off' })
    expect(mockedSend).not.toHaveBeenCalled()
    setRunsForMeByUser(deps, 'a', 'gog', true)
    expect(getRunsForMeMap(deps)).toEqual({ a_gog: 'user-on' })
  })

  it.each(['linux', 'win32'])('records nothing on %s', (platform) => {
    recordPlaySession(deps, 'a', 'gog', 600_000, platform)
    expect(getRunsForMeMap(deps)).toEqual({})
    expect(mockedSend).not.toHaveBeenCalled()
  })

  it('round-trips an appName containing dots', () => {
    setRunsForMeByUser(deps, 'Foo.Bar.Baz', 'steam', true)
    expect(getRunsForMeMap(deps)).toEqual({ 'Foo.Bar.Baz_steam': 'user-on' })
  })

  it('drops invalid values from a hand-edited store', () => {
    mockData.games = { ok_gog: 'auto', bad_gog: 'maybe' }
    expect(getRunsForMeMap(deps)).toEqual({ ok_gog: 'auto' })
  })

  it('a recorded session reads the store once', () => {
    let reads = 0
    const counting = {
      sendFrontendMessage,
      stores: {
        runsForMe: {
          runsForMeStore: {
            get: (key: 'games', def: unknown) => {
              reads++
              return mockData[key] === undefined ? def : mockData[key]
            },
            set: (key: 'games', value: Record<string, string>) => {
              mockData[key] = value
            }
          }
        }
      } as never
    }
    recordPlaySession(counting, 'a', 'gog', 60_000, 'darwin')
    expect(reads).toBe(1)
    expect(mockData.games).toEqual({ a_gog: 'auto' })
  })

  it('a push failure after a kept write keeps the record and is logged as a push failure', () => {
    mockedSend.mockImplementationOnce(() => {
      throw new Error('renderer gone')
    })
    expect(() =>
      recordPlaySession(deps, 'a', 'gog', 60_000, 'darwin')
    ).not.toThrow()
    expect(getRunsForMeMap(deps)).toEqual({ a_gog: 'auto' })
    expect(logWarning).toHaveBeenCalledTimes(1)
    const text = String(jest.mocked(logWarning).mock.calls[0]?.[0])
    expect(text).toContain('could not push it to the renderer')
    expect(text).toContain('renderer gone')
    expect(text).not.toContain('could not record play session')
    expect(logInfo).toHaveBeenCalledTimes(1)
    expect(String(jest.mocked(logInfo).mock.calls[0]?.[0])).toContain(
      'auto-set for a (gog) after 60s of play'
    )
  })

  it('a store holding an array is empty and no index survives into the written record', () => {
    mockData.games = ['auto'] as never
    expect(getRunsForMeMap(deps)).toEqual({})
    recordPlaySession(deps, 'a', 'gog', 60_000, 'darwin')
    expect(mockData.games).toEqual({ a_gog: 'auto' })
  })
})
