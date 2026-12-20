import { createTestSteamLibraryState } from 'backend/testUtils/steamLibrarySeed'
import * as logger from 'backend/logger'
import type { ManagerDeps } from 'backend/services/types'
import {
  invokeSteamPoll,
  pollRootsFor,
  titleFor
} from '../pollRust/rustSteamPoll'
import { stopInstallPolling } from '../library/installStop'

beforeEach(() => {
  jest.spyOn(logger, 'logDebug').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
})
afterEach(() => jest.restoreAllMocks())

type Call = { channel: string; args: unknown[] }

function makeDeps(result: unknown = null) {
  const calls: Call[] = []
  const send = jest.fn()
  const deps = {
    requestRustInvoke: jest.fn((channel: string, args: unknown[]) => {
      calls.push({ channel, args })
      return Promise.resolve(result)
    }),
    config: { getSettings: () => ({ defaultSteamPath: "'/steam'" }) },
    paths: { userHome: '/home/u' },
    steamBottle: {
      getSteamBottleSettings: () => ({ wineCrossoverBottle: 'GameLibSteam' })
    },
    steamSession: {
      libraryState: createTestSteamLibraryState([['10', { title: 'Ten' }]])
    },
    sendFrontendMessage: send
  } as unknown as ManagerDeps
  return { deps, calls, send }
}

describe('wrapper', () => {
  it('forwards channel and one args object, and propagates a rejection', async () => {
    const { deps, calls } = makeDeps()
    await invokeSteamPoll(deps, 'steampoll_status')
    expect(calls).toEqual([{ channel: 'steampoll_status', args: [] }])
    const rejecting = {
      requestRustInvoke: () => Promise.reject(new Error('boom'))
    }
    await expect(
      invokeSteamPoll(rejecting, 'steampoll_status')
    ).rejects.toThrow('boom')
  })

  it('resolves roots and title', () => {
    const { deps } = makeDeps()
    const roots = pollRootsFor(deps, '10', 'bottle')
    expect(roots.steamRoot).toBe('/steam')
    expect(roots.bottleSteamappsRoot).toEqual(
      expect.stringContaining('steamapps')
    )
    expect(titleFor(deps, '10')).toBe('Ten')
    expect(titleFor(deps, '11')).toBe('')
  })
})

describe('rust branch', () => {
  beforeEach(() => {
    jest.useFakeTimers()
  })
  afterEach(() => {
    jest.useRealTimers()
  })

  it('stop sends steampoll_install_stop', async () => {
    const { deps, calls } = makeDeps()
    await stopInstallPolling(deps, '10')
    expect(calls).toEqual([
      { channel: 'steampoll_install_stop', args: [{ appId: '10' }] }
    ])
  })
})
