/**
 * quick 261120-p2j: verifyBridgeGame over a faked pinned-GID job, context and follow-ups. 90.1-23: the context, the
 * installed-depot read and the job are steaminstall_* Rust ops, so the spec scripts what each channel answers and reads
 * what the TS sent.
 */
import { verifyBridgeGame } from '../verifyBridge'
import { initHeadless } from 'backend/logger'
import {
  RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT,
  RUST_STEAMINSTALL_CANCEL,
  RUST_STEAMINSTALL_READ_ACF_INSTALLED_DEPOTS,
  RUST_STEAMINSTALL_VERIFY
} from 'common/types/sidecarTransport'

// The real logger needs a writer; jest.setupContainment keeps the log file under a fake HOME.
beforeAll(() => initHeadless())

const runBridgeUpdateFollowUps = jest.fn()
const isBridgeGameRunning = jest.fn()
const collab = {
  isRunning: isBridgeGameRunning,
  runFollowUps: runBridgeUpdateFollowUps
}

/** What each steaminstall_* channel answers: a value, or a function of the call's args. */
let script: Record<string, unknown>
function answer(channel: string, args: unknown[]): Promise<unknown> {
  if (channel === RUST_STEAMINSTALL_CANCEL) return Promise.resolve(true)
  const reply = script[channel]
  return Promise.resolve(
    typeof reply === 'function'
      ? (reply as (a: unknown[]) => unknown)(args)
      : reply
  )
}
const requestRustInvoke = jest.fn(answer)
/** The args of every call sent on `channel`. */
const sent = (channel: string): unknown[] =>
  requestRustInvoke.mock.calls
    .filter(([c]) => c === channel)
    .map(([, args]) => args[0])
const verifies = () => sent(RUST_STEAMINSTALL_VERIFY)

function makeGame() {
  const controller = new AbortController()
  const aborts = new Map<string, AbortController>()
  const inFlight = new Map<
    string,
    { promise: Promise<unknown>; aborted: boolean }
  >()
  const game = {
    appId: '12345',
    getGameInfo: () => ({ title: 'Game' }),
    deps: {
      requestRustInvoke,
      config: { getSettings: () => ({ defaultSteamPath: '/steam' }) },
      aborts: {
        has: (id: string) => aborts.has(id),
        getSignal: (id: string) => aborts.get(id)?.signal,
        create: (id: string) => {
          aborts.set(id, controller)
          return controller
        },
        delete: (id: string) => aborts.delete(id)
      },
      steamSession: {
        gameSession: { nativeInstallsInFlight: inFlight }
      }
    }
  }
  return { game: game as never, aborts, inFlight, controller }
}

describe('verifyBridgeGame', () => {
  beforeEach(() => {
    jest.resetAllMocks()
    requestRustInvoke.mockImplementation(answer)
    isBridgeGameRunning.mockReturnValue(false)
    script = {
      [RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT]: {
        bridgeBottleName: 'bottle',
        steamappsDir: '/b/steamapps',
        installdir: 'Game',
        branch: 'public',
        oldGidByDepot: []
      },
      [RUST_STEAMINSTALL_READ_ACF_INSTALLED_DEPOTS]: {
        buildid: '321',
        installedDepots: [
          { depotId: '100', manifest: '7234567890123456789', size: '0' }
        ]
      },
      [RUST_STEAMINSTALL_VERIFY]: { status: 'done' }
    }
    runBridgeUpdateFollowUps.mockResolvedValue({
      shimTouched: true,
      redistRan: false,
      drmPrefetched: false,
      errors: []
    } as never)
  })

  it('refuses a running game before reading any context', async () => {
    isBridgeGameRunning.mockReturnValue(true)
    const { game } = makeGame()
    await expect(verifyBridgeGame(game, collab)).rejects.toThrow(
      'Quit Game before verifying it.'
    )
    expect(requestRustInvoke).not.toHaveBeenCalled()
  })

  it('refuses while an install or update is in flight', async () => {
    const { game, inFlight } = makeGame()
    inFlight.set('12345', { promise: new Promise(() => {}), aborted: false })
    await expect(verifyBridgeGame(game, collab)).rejects.toThrow(
      'is installing or updating'
    )
    expect(verifies()).toHaveLength(0)
  })

  it('runs the pinned job with the installed build and follows up with a full reconcile', async () => {
    const { game, aborts, inFlight } = makeGame()
    const res = await verifyBridgeGame(game, collab)
    expect(sent(RUST_STEAMINSTALL_READ_ACF_INSTALLED_DEPOTS)).toEqual([
      { steamappsDir: '/b/steamapps', appId: '12345' }
    ])
    expect(verifies()).toEqual([
      {
        appId: '12345',
        opts: {
          os: 'windows',
          branch: 'public',
          targetSteamappsDir: '/b/steamapps',
          installdir: 'Game',
          defaultSteamPath: '/steam'
        },
        installed: {
          buildid: '321',
          depots: [
            { depotId: '100', manifest: '7234567890123456789', size: '0' }
          ]
        }
      }
    ])
    expect(runBridgeUpdateFollowUps).toHaveBeenCalledWith(game, {
      changedPaths: [],
      fullReconcile: true,
      bridgeBottleName: 'bottle'
    })
    expect(res.stdout).toContain('shimTouched=true')
    expect(aborts.has('12345')).toBe(false)
    // The in-flight entry is released once the run settles.
    await Promise.resolve()
    await Promise.resolve()
    expect(inFlight.has('12345')).toBe(false)
  })

  it('registers in nativeInstallsInFlight while running', async () => {
    const { game, inFlight } = makeGame()
    let seen = false
    script[RUST_STEAMINSTALL_VERIFY] = () => {
      seen = inFlight.has('12345')
      return { status: 'done' }
    }
    await verifyBridgeGame(game, collab)
    expect(seen).toBe(true)
  })

  it('runs the follow-ups after a cancelled job, then throws', async () => {
    script[RUST_STEAMINSTALL_VERIFY] = { status: 'cancelled' }
    const { game, aborts } = makeGame()
    await expect(verifyBridgeGame(game, collab)).rejects.toThrow(
      'Verify of Game was cancelled'
    )
    expect(runBridgeUpdateFollowUps).toHaveBeenCalledTimes(1)
    expect(aborts.has('12345')).toBe(false)
  })

  it('runs the follow-ups after a failed job, then throws the job error', async () => {
    script[RUST_STEAMINSTALL_VERIFY] = { status: 'error', error: 'cdn down' }
    const { game } = makeGame()
    await expect(verifyBridgeGame(game, collab)).rejects.toThrow(
      'Could not verify Game: cdn down'
    )
    expect(runBridgeUpdateFollowUps).toHaveBeenCalledTimes(1)
  })

  it('throws naming follow-up errors after a done job', async () => {
    runBridgeUpdateFollowUps.mockResolvedValue({
      shimTouched: true,
      redistRan: false,
      drmPrefetched: false,
      errors: ['shim: boom']
    } as never)
    const { game } = makeGame()
    await expect(verifyBridgeGame(game, collab)).rejects.toThrow(
      'Verified Game, but the bridge follow-ups failed: shim: boom'
    )
  })

  it('throws on an unreadable install without running a job', async () => {
    script[RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT] = {
      error: 'No bridge install found'
    }
    const { game } = makeGame()
    await expect(verifyBridgeGame(game, collab)).rejects.toThrow(
      'No bridge install found'
    )
    expect(verifies()).toHaveLength(0)
    expect(runBridgeUpdateFollowUps).not.toHaveBeenCalled()
  })

  it('names skipped depots in the report', async () => {
    script[RUST_STEAMINSTALL_VERIFY] = {
      status: 'done',
      skippedDepots: ['101']
    }
    const { game } = makeGame()
    const res = await verifyBridgeGame(game, collab)
    expect(res.stdout).toContain('skipped depots: 101')
  })

  it('an unreadable installed-depot reply (or a rejection) throws without a job', async () => {
    script[RUST_STEAMINSTALL_READ_ACF_INSTALLED_DEPOTS] = null
    await expect(verifyBridgeGame(makeGame().game, collab)).rejects.toThrow(
      'The install manifest could not be read'
    )
    script[RUST_STEAMINSTALL_READ_ACF_INSTALLED_DEPOTS] = () =>
      Promise.reject(new Error('steaminstall:not-ready'))
    await expect(verifyBridgeGame(makeGame().game, collab)).rejects.toThrow(
      'The install manifest could not be read'
    )
    expect(verifies()).toHaveLength(0)
  })

  it('a malformed job reply is a failure, never a verified game', async () => {
    script[RUST_STEAMINSTALL_VERIFY] = { status: 'verified' }
    await expect(verifyBridgeGame(makeGame().game, collab)).rejects.toThrow(
      'Could not verify Game'
    )
    expect(runBridgeUpdateFollowUps).toHaveBeenCalledTimes(1)
  })

  it('an abort sends steaminstall_cancel without awaiting it; a job that raced it still reports cancelled', async () => {
    const { game, controller } = makeGame()
    let finish: (v: unknown) => void = () => undefined
    script[RUST_STEAMINSTALL_VERIFY] = () =>
      new Promise((res) => {
        finish = res
      })
    const run = verifyBridgeGame(game, collab)
    await new Promise((r) => setImmediate(r))
    controller.abort()
    expect(sent(RUST_STEAMINSTALL_CANCEL)).toEqual([{ appId: '12345' }])
    finish({ status: 'done' })
    await expect(run).rejects.toThrow('Verify of Game was cancelled')
    expect(runBridgeUpdateFollowUps).toHaveBeenCalledTimes(1)
  })
})
