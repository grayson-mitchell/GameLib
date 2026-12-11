/**
 * The early cancel of a bridged game's exit settle, as the adapter over `steambridge_bottle_settle` (96.1-08, D-03;
 * cancel-only and stateless since 96.2-22): each call sends one request at once, the answer is narrowed, and a failure is
 * a resolved `cancel`. Rust schedules the settle (96.2-09) and owns the delay, the bottle-name rule, the replaced-pending
 * rule and the idle-only reap (`bottle::settle`, held by its own tests); none is asserted here and the adapter holds no
 * timer, map, set or ordering tail.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { RUST_STEAMBRIDGE_BOTTLE_SETTLE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { logWarning } from 'backend/logger'
import { createBottleSettles, type BottleSettles } from '../bridgeBottleSettle'
import { createSteamGameSessionState } from '../gameSessionState'

jest.mock('backend/logger', () => ({
  getRunnerLogWriter: jest.fn().mockReturnValue({}),
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))

const APP = '1297900'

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

describe('independent forward calls (96.2-22)', () => {
  it('two cancels made back to back are both sent at once; neither waits on the other', async () => {
    const owner = newOwner()
    const deps = transport({ hold: true })

    const first = owner.cancel(deps, APP)
    const second = owner.cancel(deps, '440')
    await flush()
    expect(deps.calls.map((c) => c.arg)).toEqual([
      { action: 'cancel', appId: APP },
      { action: 'cancel', appId: '440' }
    ])

    deps.answerNext({ cancelled: true })
    await first
    deps.answerNext({ cancelled: true })
    await second
  })

  it('a failed cancel does not stop the one behind it', async () => {
    const owner = newOwner()
    let firstCall = true
    const deps = transport({
      answer: () => {
        if (firstCall) {
          firstCall = false
          return new Error('steambridge:not-ready')
        }
        return { cancelled: true }
      }
    })

    await expect(owner.cancel(deps, APP)).resolves.toBeUndefined()
    await expect(owner.cancel(deps, APP)).resolves.toBeUndefined()
    expect(deps.calls).toHaveLength(2)
  })

  it('holds no timer: nothing is pending after the answer, whatever the clock does', async () => {
    jest.useFakeTimers()
    try {
      const deps = transport({ answer: () => ({ cancelled: true }) })
      await newOwner().cancel(deps, APP)
      expect(jest.getTimerCount()).toBe(0)
    } finally {
      jest.useRealTimers()
    }
  })

  it('has no schedule: Rust schedules the exit settle in process', () => {
    expect(newOwner()).not.toHaveProperty('schedule')
  })

  it('the boot session gives every boot its own settles', () => {
    const a = createSteamGameSessionState()
    const b = createSteamGameSessionState()
    expect(a.bottleSettles).not.toBe(b.bottleSettles)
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

  it('holds no timer, map, set, ordering tail or closure state, and makes one forward call', () => {
    expect(code).not.toMatch(/setTimeout|setInterval|clearTimeout|unref\(/)
    expect(code).not.toMatch(
      /new (Weak)?(Map|Set)|inOrder|\btail\b|^ {0,2}let /m
    )
    expect(code).not.toMatch(/schedule|BOTTLE_SETTLE_DELAY_MS/)
    expect(code.match(/steambridgeBottleSettle\(/g)).toHaveLength(1)
  })
})
