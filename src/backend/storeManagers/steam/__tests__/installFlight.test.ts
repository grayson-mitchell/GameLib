/**
 * installFlight.ts (Phase 90.1, 90.1-22): the TS join over `nativeInstallsInFlight` in front of the Rust install op.
 *
 * Over a scripted rustInvoke (no module mocks): a caller that joins a live run gets the leader's result and its own run
 * is never invoked (T-23-12); an abort sends `steaminstall_cancel` without awaiting it (T-90.1-66, the sidecar exit
 * contract); a torn-down run is waited out before a fresh one (T-23-15); the table and the abort registration are
 * cleaned on every exit (T-23-13). The `installDepotDownload` cases went with that function in 96.3-17.
 */
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import { createSteamGameSessionState } from '../gameSessionState'
import {
  installResultForRefusal,
  runJoinedInstallFlight
} from '../installFlight'
import type { SteamGameHandle } from '../router/steamGameHandle'

const APP_ID = '100'

interface Call {
  channel: string
  args: unknown[]
}

/** A rustInvoke whose `steaminstall_install` answers only when the test releases it; every other channel is held. */
function scriptedRust() {
  const calls: Call[] = []
  let releaseInstall: (reply: unknown) => void = () => undefined
  const installReply = new Promise<unknown>((resolve) => {
    releaseInstall = resolve
  })
  const requestRustInvoke = (
    channel: string,
    args: unknown[]
  ): Promise<unknown> => {
    calls.push({ channel, args })
    if (channel === 'steaminstall_install') return installReply
    // steaminstall_cancel never answers: a caller that awaited it would hang.
    return new Promise<unknown>(() => undefined)
  }
  return {
    calls,
    release: (reply: unknown) => releaseInstall(reply),
    requestRustInvoke
  }
}

function gameOver(rust: ReturnType<typeof scriptedRust>) {
  const deps = {
    requestRustInvoke: rust.requestRustInvoke,
    aborts: createTestAbortRegistry(),
    steamSession: { gameSession: createSteamGameSessionState() }
  }
  return { appId: APP_ID, deps } as unknown as SteamGameHandle & {
    deps: typeof deps
  }
}

const of = (calls: Call[], channel: string) =>
  calls.filter((c) => c.channel === channel)

describe('installFlight.runJoinedInstallFlight', () => {
  it('a caller that joins a live run gets the leader result and its run is never invoked', async () => {
    const rust = scriptedRust()
    const game = gameOver(rust)
    let release: (result: { status: 'done' }) => void = () => undefined
    const leaderRun = jest.fn(
      () =>
        new Promise<{ status: 'done' }>((resolve) => {
          release = resolve
        })
    )
    const joinerRun = jest.fn(() =>
      Promise.resolve({ status: 'error' as const })
    )

    const first = runJoinedInstallFlight(game, undefined, leaderRun)
    const second = runJoinedInstallFlight(game, undefined, joinerRun)
    expect(
      game.deps.steamSession.gameSession.isNativeInstallInFlight(APP_ID)
    ).toBe(true)
    release({ status: 'done' })

    const [a, b] = await Promise.all([first, second])
    expect(a).toEqual({ status: 'done' })
    expect(b).toBe(a)
    expect(leaderRun).toHaveBeenCalledTimes(1)
    expect(joinerRun).not.toHaveBeenCalled()
    expect(
      game.deps.steamSession.gameSession.isNativeInstallInFlight(APP_ID)
    ).toBe(false)
    expect(game.deps.aborts.getSignal(APP_ID)).toBeUndefined()
  })

  it('an already-aborted signal answers abort and never invokes run', async () => {
    const rust = scriptedRust()
    const game = gameOver(rust)
    const controller = new AbortController()
    controller.abort()
    const run = jest.fn(() => Promise.resolve({ status: 'done' as const }))
    await expect(
      runJoinedInstallFlight(game, controller.signal, run)
    ).resolves.toEqual({ status: 'abort' })
    expect(run).not.toHaveBeenCalled()
    expect(rust.calls).toEqual([])
    expect(
      game.deps.steamSession.gameSession.isNativeInstallInFlight(APP_ID)
    ).toBe(false)
  })

  it('an abort during run sends steaminstall_cancel once and the entry is gone after', async () => {
    const rust = scriptedRust()
    const game = gameOver(rust)
    let release: (result: { status: 'abort' }) => void = () => undefined
    const flight = runJoinedInstallFlight(
      game,
      undefined,
      () =>
        new Promise<{ status: 'abort' }>((resolve) => {
          release = resolve
        })
    )
    await Promise.resolve()

    game.deps.steamSession.gameSession.nativeInstallsInFlight.markAborted(
      APP_ID
    )
    game.deps.aborts.call(APP_ID)
    // A second abort of the same controller sends nothing more (the listener is once).
    game.deps.aborts.call(APP_ID)

    expect(of(rust.calls, 'steaminstall_cancel')).toEqual([
      { channel: 'steaminstall_cancel', args: [{ appId: APP_ID }] }
    ])
    release({ status: 'abort' })
    await expect(flight).resolves.toEqual({ status: 'abort' })
    expect(
      game.deps.steamSession.gameSession.isNativeInstallInFlight(APP_ID)
    ).toBe(false)
    expect(game.deps.aborts.getSignal(APP_ID)).toBeUndefined()
  })

  it('a run that throws still releases the entry and the abort registration (T-23-13)', async () => {
    const rust = scriptedRust()
    const game = gameOver(rust)
    await expect(
      runJoinedInstallFlight(game, undefined, () =>
        Promise.reject(new Error('flight failed'))
      )
    ).rejects.toThrow('flight failed')
    expect(
      game.deps.steamSession.gameSession.isNativeInstallInFlight(APP_ID)
    ).toBe(false)
    expect(game.deps.aborts.getSignal(APP_ID)).toBeUndefined()
  })

  describe('reuseLiveSignal (95.3-14)', () => {
    it('by default the flight replaces a registered controller with its own and removes it after', async () => {
      const game = gameOver(scriptedRust())
      const queue = game.deps.aborts.create(APP_ID)
      let during: AbortSignal | undefined

      await runJoinedInstallFlight(game, undefined, () => {
        during = game.deps.aborts.getSignal(APP_ID)
        return Promise.resolve({ status: 'done' })
      })

      expect(during).not.toBe(queue.signal)
      expect(game.deps.aborts.getSignal(APP_ID)).toBeUndefined()
    })

    it('uses a live registered signal as it is, listens to it, and leaves it registered', async () => {
      const rust = scriptedRust()
      const game = gameOver(rust)
      const queue = game.deps.aborts.create(APP_ID)
      let during: AbortSignal | undefined

      const result = await runJoinedInstallFlight(
        game,
        undefined,
        () => {
          during = game.deps.aborts.getSignal(APP_ID)
          // The queue's cancel reaches the run: the listener sends steaminstall_cancel by app id.
          game.deps.aborts.call(APP_ID)
          return Promise.resolve({ status: 'abort' })
        },
        { reuseLiveSignal: true }
      )

      expect(result).toEqual({ status: 'abort' })
      expect(during).toBe(queue.signal)
      expect(of(rust.calls, 'steaminstall_cancel')).toEqual([
        { channel: 'steaminstall_cancel', args: [{ appId: APP_ID }] }
      ])
      expect(game.deps.aborts.getSignal(APP_ID)).toBe(queue.signal)
      expect(
        game.deps.steamSession.gameSession.isNativeInstallInFlight(APP_ID)
      ).toBe(false)
    })

    it('removes its listener from a reused signal when the run ends, so a later abort sends nothing', async () => {
      const rust = scriptedRust()
      const game = gameOver(rust)
      const queue = game.deps.aborts.create(APP_ID)

      await runJoinedInstallFlight(
        game,
        undefined,
        () => Promise.resolve({ status: 'done' }),
        { reuseLiveSignal: true }
      )
      queue.abort()

      expect(of(rust.calls, 'steaminstall_cancel')).toEqual([])
    })

    it('with no registered signal it creates its own and removes it after, as by default', async () => {
      const game = gameOver(scriptedRust())
      let during: AbortSignal | undefined

      await runJoinedInstallFlight(
        game,
        undefined,
        () => {
          during = game.deps.aborts.getSignal(APP_ID)
          return Promise.resolve({ status: 'done' })
        },
        { reuseLiveSignal: true }
      )

      expect(during?.aborted).toBe(false)
      expect(game.deps.aborts.getSignal(APP_ID)).toBeUndefined()
    })

    it('replaces an aborted registered controller (a stale one), and removes the replacement after', async () => {
      const game = gameOver(scriptedRust())
      const stale = game.deps.aborts.create(APP_ID)
      stale.abort()
      let during: AbortSignal | undefined

      await runJoinedInstallFlight(
        game,
        undefined,
        () => {
          during = game.deps.aborts.getSignal(APP_ID)
          return Promise.resolve({ status: 'done' })
        },
        { reuseLiveSignal: true }
      )

      expect(during).not.toBe(stale.signal)
      expect(during?.aborted).toBe(false)
      expect(game.deps.aborts.getSignal(APP_ID)).toBeUndefined()
    })

    it('a run that throws still releases the entry and leaves a reused signal registered', async () => {
      const game = gameOver(scriptedRust())
      const queue = game.deps.aborts.create(APP_ID)

      await expect(
        runJoinedInstallFlight(
          game,
          undefined,
          () => Promise.reject(new Error('flight failed')),
          { reuseLiveSignal: true }
        )
      ).rejects.toThrow('flight failed')

      expect(
        game.deps.steamSession.gameSession.isNativeInstallInFlight(APP_ID)
      ).toBe(false)
      expect(game.deps.aborts.getSignal(APP_ID)).toBe(queue.signal)
    })
  })
})

describe('installFlight.installResultForRefusal', () => {
  // The backend jest project echoes the i18n key, so the copy is pinned by its key.
  const game = { appId: APP_ID } as unknown as SteamGameHandle

  it.each([
    'not-signed-in',
    'token-absent',
    'token-unreadable',
    'logon-rejected'
  ] as const)(
    'maps %s to the not-signed-in copy with the Sign in affordance',
    (word) => {
      expect(installResultForRefusal(game, word)).toEqual({
        status: 'error',
        error: 'gamelib:steam.download.error.notSignedIn',
        errorAction: 'signIn'
      })
    }
  )

  it('maps client-not-ready to the connection-dropped copy with Retry', () => {
    expect(installResultForRefusal(game, 'client-not-ready')).toEqual({
      status: 'error',
      error: 'gamelib:steam.download.error.connectionDroppedV2',
      errorAction: 'retry'
    })
  })

  it('ends a shutting-down install quietly as an abort', () => {
    expect(installResultForRefusal(game, 'shutting-down')).toEqual({
      status: 'abort'
    })
  })
})
