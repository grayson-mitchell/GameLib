import { createTestSteamLibraryState } from 'backend/testUtils/steamLibrarySeed'
import * as logger from 'backend/logger'
import type { ManagerDeps } from 'backend/services/types'
import { noticeSeq } from '../noticeSeq'
import {
  readMacRunningAppId,
  readRunningAppId,
  readRunningAppIdOrThrow,
  type RunningPollProbeDeps
} from '../library/runningPoll'

beforeEach(() => {
  jest.spyOn(logger, 'logDebug').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
})
afterEach(() => jest.restoreAllMocks())

type Call = { channel: string; args: unknown[] }

function makeDeps(result: unknown = null) {
  const calls: Call[] = []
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
    stores: { steam: { steamMetadataStore: { get: () => undefined } } },
    steamSession: {
      libraryState: createTestSteamLibraryState([['10', { title: 'Ten' }]])
    },
    steamInstallRuntime: { noticeSeq: { last: 0 } }
  } as unknown as ManagerDeps
  return { deps, calls }
}

describe('uninstall API', () => {
  // 90.1-24: startUninstallPolling and stopUninstallPolling are retired with their last caller (gameUninstall.ts); the
  // uninstall poll start after a hand-off is Rust's (`uninstall.rs`, golden uninstall--delegate-*).
  it('rust: the notice seq comes from steampoll_next_notice_seq', async () => {
    const { deps, calls } = makeDeps(42)
    expect(await noticeSeq({ deps } as never)).toBe(42)
    expect(calls[0]?.channel).toBe('steampoll_next_notice_seq')
  })

  it('C-WR-03 a rejected seq read falls back to a seq between the last one and the next', async () => {
    const warn = jest
      .spyOn(logger, 'logWarning')
      .mockImplementation(() => undefined)
    const ok = makeDeps(100).deps
    expect(await noticeSeq({ deps: ok, appId: '10' } as never)).toBe(100)
    // The two deps objects share one boot-owned holder, which the old module variable modelled.
    const failing = {
      requestRustInvoke: () => Promise.reject(new Error('timeout')),
      steamInstallRuntime: ok.steamInstallRuntime
    }
    const first = await noticeSeq({ deps: failing, appId: '10' } as never)
    const second = await noticeSeq({ deps: failing, appId: '10' } as never)
    // Newer than every seq handed out so far, so the frontend shows it...
    expect(first).toBeGreaterThan(100)
    expect(second).toBeGreaterThan(first)
    // ...and never equal to or past the next Rust seq, so that one still shows too.
    expect(second).toBeLessThan(101)
    expect(warn).toHaveBeenCalledTimes(2)
  })
})

describe('running probe and poll', () => {
  beforeEach(() => {})
  afterEach(() => {})

  function probeDeps(impl: (channel: string, args: unknown[]) => unknown) {
    const calls: Call[] = []
    const run = jest.fn()
    const deps = {
      requestRustInvoke: jest.fn((channel: string, args: unknown[]) => {
        calls.push({ channel, args })
        return Promise.resolve().then(() => impl(channel, args))
      }),
      runner: { run },
      paths: { userHome: '/home/u' }
    } as unknown as RunningPollProbeDeps
    return { deps, calls, run }
  }

  it('rust: the three readers forward strict and never spawn', async () => {
    const { deps, calls, run } = probeDeps(() => 440)
    expect(await readRunningAppId(deps, 'win32')).toBe(440)
    expect(await readRunningAppIdOrThrow(deps, 'win32')).toBe(440)
    expect(await readMacRunningAppId(deps)).toBe(440)
    expect(calls.map((c) => c.channel)).toEqual([
      'steampoll_read_running_app_id',
      'steampoll_read_running_app_id',
      'steampoll_read_running_app_id'
    ])
    expect(calls.map((c) => c.args[0])).toEqual([
      { strict: false },
      { strict: true },
      { strict: false }
    ])
    expect(run).not.toHaveBeenCalled()
  })

  it('rust: a rejection is 0 non-strict and rejects strict', async () => {
    const { deps } = probeDeps(() => {
      throw new Error('boom')
    })
    expect(await readRunningAppId(deps, 'darwin')).toBe(0)
    await expect(readRunningAppIdOrThrow(deps, 'darwin')).rejects.toThrow(
      'boom'
    )
  })
  // 90.2-25: the launch watch's poller hold and report (`steamLaunchedDeps.ts`) went with the TS launch watch; Rust's
  // `gamelib-steamlaunch` `watch.rs` claims the running poll itself (golden launch_watch).
})
