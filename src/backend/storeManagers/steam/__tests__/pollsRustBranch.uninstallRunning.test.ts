import * as logger from 'backend/logger'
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

describe('running probe and poll', () => {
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
