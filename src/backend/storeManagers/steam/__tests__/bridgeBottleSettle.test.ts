/**
 * The exit settle of a bridged game's per-game bottle (debug orphan-winedevice-stale-claim): when it fires and in
 * which mode, which bottle it may name, and that a relaunch of the same appId can neither be raced by it nor wait on a
 * timer. The reap itself is `gamelib-engine`'s `tests/bottle_reap.rs`.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { RUST_ENGINE_BOTTLE_REAP_SURVIVORS } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import {
  BOTTLE_SETTLE_DELAY_MS,
  createBottleSettles,
  type BottleSettles
} from '../bridgeBottleSettle'
import { settleBottleAfterExit } from '../gameBridgeWineLaunch'
import { createSteamGameSessionState } from '../gameSessionState'
import type { SteamGameHandle } from '../router/steamGameHandle'

const APP = '1297900'
const BOTTLE = `GameLibSteamBridge-${APP}`
const EMPTY_REPORT = { found: [], terminated: 0, killed: 0, kept: [] }

interface Transport extends RustInvokeDeps {
  calls: Array<{ channel: string; arg: unknown }>
  /** Resolve the reap currently in flight (a held answer). */
  release: () => void
}

/** Answers every reap at once, or holds it until `release()` when `hold` is set. */
function transport(hold = false): Transport {
  const calls: Transport['calls'] = []
  let releaseHeld: (() => void) | undefined
  const deps = {
    calls,
    release: () => releaseHeld?.(),
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push({ channel, arg: args[0] })
      if (!hold) return Promise.resolve(EMPTY_REPORT)
      return new Promise((resolve) => {
        releaseHeld = () => resolve(EMPTY_REPORT)
      })
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
  return deps
}

/** One instance per test, as `createSteamGameSessionState` makes one per boot. */
const newOwner = (): BottleSettles => createBottleSettles()
const scheduleBottleSettle = (
  owner: BottleSettles,
  deps: RustInvokeDeps,
  appId: string,
  bottleName: string,
  delayMs?: number
) => owner.schedule(deps, appId, bottleName, delayMs)
const cancelBottleSettle = (owner: BottleSettles, appId: string) =>
  owner.cancel(appId)

beforeEach(() => {
  jest.useFakeTimers()
})
afterEach(() => {
  jest.useRealTimers()
})

describe('scheduleBottleSettle', () => {
  it('reaps the bottle idle-only once the delay has passed, and not before', async () => {
    const owner = newOwner()
    const deps = transport()
    expect(scheduleBottleSettle(owner, deps, APP, BOTTLE)).toBe(true)

    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS - 1)
    expect(deps.calls).toEqual([])

    await jest.advanceTimersByTimeAsync(1)
    expect(deps.calls).toEqual([
      {
        channel: RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
        arg: { bottleName: BOTTLE, scope: 'idle-only', graceMs: undefined }
      }
    ])
  })

  it('waits past the measured orderly shutdown of Wine (3 to 4 s after the last user process)', () => {
    expect(BOTTLE_SETTLE_DELAY_MS).toBeGreaterThan(4_000)
  })

  it.each([
    ['another game bottle', 'GameLibSteamBridge-206040'],
    ['the shared bridge bottle', 'GameLibSteamBridge'],
    ['the shared GOG and Epic bottle', 'GameLib-shared'],
    ['an empty name', ''],
    ['a path', `../${BOTTLE}`]
  ])(
    'refuses %s: nothing is scheduled and nothing is sent',
    async (_n, name) => {
      const deps = transport()
      expect(scheduleBottleSettle(newOwner(), deps, APP, name)).toBe(false)
      await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS * 2)
      expect(deps.calls).toEqual([])
    }
  )

  it('refuses an appId that has no per-game bottle', async () => {
    const deps = transport()
    expect(
      scheduleBottleSettle(newOwner(), deps, 'abc', 'GameLibSteamBridge-abc')
    ).toBe(false)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS * 2)
    expect(deps.calls).toEqual([])
  })

  it('a second schedule for the same appId replaces the first: one reap, not two', async () => {
    const owner = newOwner()
    const deps = transport()
    scheduleBottleSettle(owner, deps, APP, BOTTLE)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS / 2)
    scheduleBottleSettle(owner, deps, APP, BOTTLE)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS * 2)
    expect(deps.calls).toHaveLength(1)
  })

  it('does not hold the event loop open: the timer is unref()ed (the sidecar exits by drain)', () => {
    const unref = jest.fn()
    const realSetTimeout = global.setTimeout
    const spy = jest.spyOn(global, 'setTimeout').mockImplementation(((
      fn: () => void,
      ms?: number
    ) => {
      const handle = realSetTimeout(fn, ms)
      const original = handle.unref.bind(handle)
      handle.unref = () => {
        unref()
        return original()
      }
      return handle
    }) as unknown as typeof setTimeout)
    try {
      scheduleBottleSettle(newOwner(), transport(), APP, BOTTLE)
      expect(unref).toHaveBeenCalledTimes(1)
    } finally {
      spy.mockRestore()
    }
  })

  it('never rejects when the call is refused', async () => {
    const owner = newOwner()
    const deps = {
      calls: [],
      release: () => undefined,
      requestRustInvoke: (() =>
        Promise.reject(
          new Error('bad-args')
        )) as unknown as RustInvokeDeps['requestRustInvoke']
    } as Transport
    scheduleBottleSettle(owner, deps, APP, BOTTLE)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS)
    await expect(cancelBottleSettle(owner, APP)).resolves.toBeUndefined()
  })

  it('two owners (two boots) never share a settle', async () => {
    const a = newOwner()
    const b = newOwner()
    const deps = transport()
    scheduleBottleSettle(a, deps, APP, BOTTLE)
    await cancelBottleSettle(b, APP)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS)
    expect(deps.calls).toHaveLength(1)
  })
})

describe('cancelBottleSettle', () => {
  it('a pending settle never fires once cancelled (a relaunch took the bottle)', async () => {
    const owner = newOwner()
    const deps = transport()
    scheduleBottleSettle(owner, deps, APP, BOTTLE)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS - 1_000)
    await cancelBottleSettle(owner, APP)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS * 2)
    expect(deps.calls).toEqual([])
  })

  it('waits for a settle that is already running before the launch goes on', async () => {
    const owner = newOwner()
    const deps = transport(true)
    scheduleBottleSettle(owner, deps, APP, BOTTLE)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS)
    expect(deps.calls).toHaveLength(1)

    let cancelled = false
    const waiting = cancelBottleSettle(owner, APP).then(() => {
      cancelled = true
    })
    await jest.advanceTimersByTimeAsync(10)
    expect(cancelled).toBe(false)

    deps.release()
    await waiting
    expect(cancelled).toBe(true)
  })

  it('is a no-op when nothing is pending', async () => {
    await expect(cancelBottleSettle(newOwner(), APP)).resolves.toBeUndefined()
  })

  it('a settle that finished leaves nothing behind to wait for', async () => {
    const owner = newOwner()
    const deps = transport()
    scheduleBottleSettle(owner, deps, APP, BOTTLE)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS)
    await expect(cancelBottleSettle(owner, APP)).resolves.toBeUndefined()
    expect(deps.calls).toHaveLength(1)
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

  it('a self-exit of the game in its own bottle schedules the settle on the boot session', async () => {
    const session = newOwner()
    const deps = transport()
    expect(settleBottleAfterExit(handle(deps, session), BOTTLE, true)).toBe(
      true
    )
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS)
    expect(deps.calls).toHaveLength(1)
    // ... and the same session object is what a relaunch cancels on
    scheduleBottleSettle(session, deps, APP, BOTTLE)
    await cancelBottleSettle(session, APP)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS)
    expect(deps.calls).toHaveLength(1)
  })

  it('Stop, a superseding launch and the launch deadline (not a self-exit) schedule nothing', async () => {
    const deps = transport()
    expect(settleBottleAfterExit(handle(deps, newOwner()), BOTTLE, false)).toBe(
      false
    )
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS * 2)
    expect(deps.calls).toEqual([])
  })

  it('a game run in a bottle that is not its own per-game bottle schedules nothing', async () => {
    const deps = transport()
    expect(
      settleBottleAfterExit(handle(deps, newOwner()), 'GameLib-shared', true)
    ).toBe(false)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS * 2)
    expect(deps.calls).toEqual([])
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
})

describe('the boot session', () => {
  it('gives every boot its own settles, so two boots never share a pending settle', async () => {
    const a = createSteamGameSessionState()
    const b = createSteamGameSessionState()
    expect(a.bottleSettles).not.toBe(b.bottleSettles)

    const deps = transport()
    a.bottleSettles.schedule(deps, APP, BOTTLE)
    await b.bottleSettles.cancel(APP)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS)
    expect(deps.calls).toHaveLength(1)
  })
})
