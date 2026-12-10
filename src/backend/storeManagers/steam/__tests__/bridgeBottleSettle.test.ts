/**
 * The exit settle of a bridged game's per-game bottle, as the adapter over `steambridge_bottle_stop`'s sibling
 * `steambridge_bottle_settle` (96.1-08, D-03): each call sends one request, the answer is narrowed, a failure is a soft
 * `false` or a resolved `cancel`, and a per-instance tail keeps the calls in the order they were made, so a relaunch's
 * cancel can never overtake the exit's schedule on the rustInvoke worker pool (T-96.1-23). The delay, the bottle-name rule,
 * the replaced-pending rule and the idle-only reap are Rust's (`bottle::settle`), held by its own tests; none is asserted
 * here and the adapter holds no timer.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { RUST_STEAMBRIDGE_BOTTLE_SETTLE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { logWarning } from 'backend/logger'
import { createBottleSettles, type BottleSettles } from '../bridgeBottleSettle'
import { settleBottleAfterExit } from '../gameBridgeWineLaunch'
import { createSteamGameSessionState } from '../gameSessionState'
import type { SteamGameHandle } from '../router/steamGameHandle'

jest.mock('backend/logger', () => ({
  getRunnerLogWriter: jest.fn().mockReturnValue({}),
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))

const APP = '1297900'
const BOTTLE = `GameLibSteamBridge-${APP}`

interface Call {
  channel: string
  arg: unknown
}

interface Transport extends RustInvokeDeps {
  calls: Call[]
  /** Answers the requests received so far, oldest first, one per call (a held transport only). */
  answerNext: (reply: unknown) => void
}

/** Answers each request with `answer(arg)` at once, or (`hold`) keeps it unanswered until `answerNext` is called. */
function transport(
  options: {
    hold?: boolean
    answer?: (arg: unknown) => unknown
  } = {}
): Transport {
  const calls: Call[] = []
  const waiting: Array<(reply: unknown) => void> = []
  return {
    calls,
    answerNext: (reply) => waiting.shift()?.(reply),
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push({ channel, arg: args[0] })
      if (options.hold) {
        return new Promise((resolve) => {
          waiting.push(resolve)
        })
      }
      const answered = options.answer?.(args[0])
      if (answered instanceof Error) return Promise.reject(answered)
      return Promise.resolve(answered)
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
}

/** One instance per test, as `createSteamGameSessionState` makes one per boot. */
const newOwner = (): BottleSettles => createBottleSettles()

/** Lets the promise chains the adapter started settle. */
const flush = async (): Promise<void> => {
  for (let i = 0; i < 20; i += 1) await Promise.resolve()
}

describe('schedule', () => {
  it('sends one schedule request holding the app and the bottle, and no delay', async () => {
    const deps = transport({ answer: () => ({ scheduled: true }) })

    await expect(newOwner().schedule(deps, APP, BOTTLE)).resolves.toBe(true)

    expect(deps.calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_BOTTLE_SETTLE,
        arg: { action: 'schedule', appId: APP, bottleName: BOTTLE }
      }
    ])
  })

  it("Rust's { scheduled: false } resolves false", async () => {
    const deps = transport({ answer: () => ({ scheduled: false }) })
    await expect(newOwner().schedule(deps, APP, BOTTLE)).resolves.toBe(false)
  })

  it.each([
    ['undefined', undefined],
    ['null', null],
    ['a string', 'true'],
    ['a truthy non-boolean', { scheduled: 1 }],
    ['the cancel shape', { cancelled: true }]
  ])('an unreadable answer (%s) resolves false', async (_n, reply) => {
    const deps = transport({ answer: () => reply })
    await expect(newOwner().schedule(deps, APP, BOTTLE)).resolves.toBe(false)
  })

  it('a rejection resolves false with one warn line holding its category word, never a path', async () => {
    const deps = transport({
      answer: () => new Error('steambridge:shutting-down')
    })

    await expect(newOwner().schedule(deps, APP, BOTTLE)).resolves.toBe(false)

    const warns = (logWarning as jest.Mock).mock.calls
    expect(warns).toHaveLength(1)
    expect(String(warns[0]?.[0])).toContain('(steambridge:shutting-down)')
  })

  it('a rejection that carries a path logs the word unknown', async () => {
    const deps = transport({
      answer: () => new Error('failed at /Users/someone/Bottles/x')
    })

    await newOwner().schedule(deps, APP, BOTTLE)

    const line = String((logWarning as jest.Mock).mock.calls[0]?.[0])
    expect(line).toContain('(unknown)')
    expect(line).not.toContain('/Users/')
  })

  it('holds no timer: nothing is pending after the answer, whatever the clock does', async () => {
    jest.useFakeTimers()
    try {
      const deps = transport({ answer: () => ({ scheduled: true }) })
      await newOwner().schedule(deps, APP, BOTTLE)
      expect(jest.getTimerCount()).toBe(0)
    } finally {
      jest.useRealTimers()
    }
  })
})

describe('cancel', () => {
  it('sends one cancel request holding the app only, and resolves after it answers', async () => {
    const deps = transport({ hold: true })
    let done = false
    const cancelling = newOwner()
      .cancel(deps, APP)
      .then(() => {
        done = true
      })
    await flush()
    expect(deps.calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_BOTTLE_SETTLE,
        arg: { action: 'cancel', appId: APP }
      }
    ])
    expect(done).toBe(false)

    deps.answerNext({ cancelled: true })
    await cancelling
    expect(done).toBe(true)
  })

  it('a { cancelled: false } answer (a reap still running) resolves, with one warn line', async () => {
    const deps = transport({ answer: () => ({ cancelled: false }) })

    await expect(newOwner().cancel(deps, APP)).resolves.toBeUndefined()

    expect((logWarning as jest.Mock).mock.calls).toHaveLength(1)
  })

  it('a rejection resolves with one warn line holding its category word, and never rejects', async () => {
    const deps = transport({ answer: () => new Error('bad-args') })

    await expect(newOwner().cancel(deps, APP)).resolves.toBeUndefined()

    const warns = (logWarning as jest.Mock).mock.calls
    expect(warns).toHaveLength(1)
    expect(String(warns[0]?.[0])).toContain('(bad-args)')
  })

  it('is a request even with nothing scheduled by this instance: Rust holds the state', async () => {
    const deps = transport({ answer: () => ({ cancelled: true }) })
    await expect(newOwner().cancel(deps, APP)).resolves.toBeUndefined()
    expect(deps.calls).toHaveLength(1)
  })
})

describe('ordering (T-96.1-23)', () => {
  it('a cancel called right behind a schedule is sent only after the schedule answered', async () => {
    const owner = newOwner()
    const deps = transport({ hold: true })

    const scheduled = owner.schedule(deps, APP, BOTTLE)
    const cancelled = owner.cancel(deps, APP)
    await flush()
    expect(deps.calls.map((c) => (c.arg as { action: string }).action)).toEqual(
      ['schedule']
    )

    deps.answerNext({ scheduled: true })
    await expect(scheduled).resolves.toBe(true)
    await flush()
    expect(deps.calls.map((c) => (c.arg as { action: string }).action)).toEqual(
      ['schedule', 'cancel']
    )

    deps.answerNext({ cancelled: true })
    await cancelled
  })

  it('a failed schedule does not stop the cancel behind it', async () => {
    const owner = newOwner()
    let first = true
    const deps = transport({
      answer: () => {
        if (first) {
          first = false
          return new Error('steambridge:not-ready')
        }
        return { cancelled: true }
      }
    })

    const scheduled = owner.schedule(deps, APP, BOTTLE)
    const cancelled = owner.cancel(deps, APP)

    await expect(scheduled).resolves.toBe(false)
    await expect(cancelled).resolves.toBeUndefined()
    expect(deps.calls).toHaveLength(2)
  })

  it('two instances (two boots) keep their own order: one held request does not hold the other', async () => {
    const heldDeps = transport({ hold: true })
    const freeDeps = transport({ answer: () => ({ scheduled: true }) })
    const a = newOwner()
    const b = newOwner()

    void a.schedule(heldDeps, APP, BOTTLE)
    await expect(b.schedule(freeDeps, APP, BOTTLE)).resolves.toBe(true)
  })

  it('the boot session gives every boot its own settles', () => {
    const a = createSteamGameSessionState()
    const b = createSteamGameSessionState()
    expect(a.bottleSettles).not.toBe(b.bottleSettles)
  })
})

describe('settleBottleAfterExit (the bridged game exit hook)', () => {
  function handle(
    deps: RustInvokeDeps,
    bottleSettles: BottleSettles
  ): SteamGameHandle {
    return {
      appId: APP,
      deps: { ...deps, steamSession: { gameSession: { bottleSettles } } }
    } as unknown as SteamGameHandle
  }

  it('a self-exit of the game in its own bottle sends the schedule through the boot session and resolves its answer', async () => {
    const deps = transport({ answer: () => ({ scheduled: true }) })

    await expect(
      settleBottleAfterExit(handle(deps, newOwner()), BOTTLE, true)
    ).resolves.toBe(true)

    expect(deps.calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_BOTTLE_SETTLE,
        arg: { action: 'schedule', appId: APP, bottleName: BOTTLE }
      }
    ])
  })

  it('Stop, a superseding launch and the launch deadline (not a self-exit) resolve false with no call', async () => {
    const deps = transport()
    await expect(
      settleBottleAfterExit(handle(deps, newOwner()), BOTTLE, false)
    ).resolves.toBe(false)
    expect(deps.calls).toEqual([])
  })

  it("Rust's refusal of a bottle that is not the app's own resolves false", async () => {
    const deps = transport({ answer: () => ({ scheduled: false }) })
    await expect(
      settleBottleAfterExit(handle(deps, newOwner()), 'GameLib-shared', true)
    ).resolves.toBe(false)
  })
})

describe('the onStopped hook of the bridged game launch', () => {
  // There is no harness that drives a whole bridged launch to the monitor's stop, so the hook's call site is pinned by
  // shape: the helper runs inside `onStopped`, after `endedOnItsOwn` is known and the record is cleared, and is handed
  // exactly the facts the tests above exercise it with.
  const source = readFileSync(
    join(__dirname, '..', 'gameBridgeWineLaunch.ts'),
    'utf8'
  )
  const onStopped = source.indexOf('onStopped: (reason) => {')
  const ownExit = source.indexOf('const endedOnItsOwn =', onStopped)
  const cleared = source.indexOf('clearLaunchRecord()', ownExit)
  const settle = source.indexOf(
    'settleBottleAfterExit(steamGame, ledgerBottle, endedOnItsOwn)',
    onStopped
  )
  const reported = source.indexOf(
    'reportExitedBeforeStartIfDue(steamGame, {',
    onStopped
  )

  it('calls settleBottleAfterExit once, in onStopped, between the cleared record and the exit notice', () => {
    expect(onStopped).toBeGreaterThan(-1)
    expect(ownExit).toBeGreaterThan(onStopped)
    expect(cleared).toBeGreaterThan(ownExit)
    expect(settle).toBeGreaterThan(cleared)
    expect(reported).toBeGreaterThan(settle)
    expect(source.match(/settleBottleAfterExit\(/g)).toHaveLength(2) // the declaration and this one call
  })

  it('does not wait on the answer: the hook stays synchronous (void)', () => {
    expect(
      source.slice(settle - 'void '.length, settle).endsWith('void ')
    ).toBe(true)
  })
})

describe('the adapter source', () => {
  const code = readFileSync(
    join(__dirname, '..', 'bridgeBottleSettle.ts'),
    'utf8'
  )
    .split('\n')
    .filter((line) => !/^\s*(\/\/|\*|\/\*)/.test(line))
    .join('\n')

  it('holds no timer and no module state (the sidecar exit contract)', () => {
    expect(code).not.toMatch(/setTimeout|setInterval|clearTimeout|unref\(/)
    expect(code).not.toMatch(/^(let|const|var) [a-zA-Z]+ = new (Map|Set)/m)
  })
})
