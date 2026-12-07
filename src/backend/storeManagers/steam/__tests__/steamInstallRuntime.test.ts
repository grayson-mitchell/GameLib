/**
 * 66.4-09: the Steam install runtime holds per-instance state. Two runtimes share no lock; construction
 * arms no timer. The appinfo order tap and the depot job registry left with depot/ and depotRust/ (90.1-26).
 */
import * as logger from 'backend/logger'
import { createSteamInstallRuntime } from '../steamInstallRuntime'

describe('createSteamInstallRuntime', () => {
  beforeEach(() => {
    // invokeSteamPoll logs the channel; no writer is initialised in a unit test.
    jest.spyOn(logger, 'logDebug').mockImplementation(() => undefined)
  })
  afterEach(() => jest.restoreAllMocks())

  it('arms no timer at construction', () => {
    jest.useFakeTimers()
    try {
      createSteamInstallRuntime()
      expect(jest.getTimerCount()).toBe(0)
    } finally {
      jest.useRealTimers()
    }
  })

  it('two runtimes share no shared-redist lock and the temp sequence is per instance', async () => {
    const a = createSteamInstallRuntime()
    const b = createSteamInstallRuntime()
    expect([
      a.sharedRedistLocks.nextTmpSeq(),
      a.sharedRedistLocks.nextTmpSeq()
    ]).toEqual([1, 2])
    expect(b.sharedRedistLocks.nextTmpSeq()).toBe(1)

    const order: string[] = []
    let releaseFirst: () => void = () => undefined
    const first = a.sharedRedistLocks.withSharedRedistLock('k', async () => {
      order.push('first-start')
      await new Promise<void>((r) => (releaseFirst = r))
      order.push('first-end')
    })
    const second = a.sharedRedistLocks.withSharedRedistLock('k', () => {
      order.push('second')
      return Promise.resolve()
    })
    // A lock on the other runtime does not wait for `k` on this one.
    await b.sharedRedistLocks.withSharedRedistLock('k', () => {
      order.push('other-runtime')
      return Promise.resolve()
    })
    await Promise.resolve()
    expect(order).toEqual(['first-start', 'other-runtime'])
    releaseFirst()
    await Promise.all([first, second])
    expect(order).toEqual([
      'first-start',
      'other-runtime',
      'first-end',
      'second'
    ])
  })
})
