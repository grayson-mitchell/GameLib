/**
 * Phase 74 plan 10: updateBridgeGame (D-10, D-13, D-15, D-16). 90.1-23: the context, the estimate and the delta job are
 * the steaminstall_* Rust ops, so the spec scripts what each channel answers and reads what the TS sent; the mirror's
 * update-state read and the invalidate shim run over a fake mirror.
 */
import { updateBridgeGame } from '../updateBridge'
import { runBridgeUpdateFollowUps } from '../bridge/bridgeUpdateFollowUps'
import { getDiskInfo } from 'backend/utils/filesystem'
import { logInfo } from 'backend/logger'
import { sendGameStatusUpdate } from 'backend/utils'
import { notify } from 'backend/dialog/dialog'
import {
  RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT,
  RUST_STEAMINSTALL_CANCEL,
  RUST_STEAMINSTALL_DOWNLOAD_DEPOTS,
  RUST_STEAMINSTALL_ESTIMATE_UPDATE,
  RUST_STEAMLIB_UPDATE_INVALIDATE
} from 'common/types/sidecarTransport'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))
jest.mock('i18next', () => {
  const t = (_k: string, d: string, o?: Record<string, string>) =>
    d.replace(/\{\{(\w+)\}\}/g, (_m, n: string) => o?.[n] ?? '')
  // The named `t` is the reply narrowers' (installReplies.ts), the default member the bridge's own copy.
  return { __esModule: true, t, default: { t } }
})
jest.mock('backend/dialog/dialog', () => ({ notify: jest.fn() }))
jest.mock('backend/utils', () => ({
  getFileSize: (n: number) => `${n}B`,
  sendGameStatusUpdate: jest.fn()
}))
jest.mock('backend/utils/filesystem', () => ({ getDiskInfo: jest.fn() }))
jest.mock('../bridge/bridgeUpdateFollowUps', () => ({
  runBridgeUpdateFollowUps: jest.fn()
}))

const GB = 1024 ** 3
const EST = {
  targetBuild: '9',
  downloadBytes: GB,
  peakBytes: 13 * GB,
  oldManifestAvailable: true,
  computedAt: 0
}
const CONTEXT = {
  bridgeBottleName: 'bottle',
  steamappsDir: '/b/steamapps',
  installdir: 'Game',
  branch: 'beta1',
  oldGidByDepot: [['100', '7234567890123456789']]
}

/** What each steaminstall_* channel answers: a value, or a function of the call's args. */
type Script = Record<string, unknown>
let script: Script
let updateState: jest.Mock
let invalidateFails = false

/** The channel-level double: answers from `script` and records every call. */
function answer(channel: string, args: unknown[]): Promise<unknown> {
  if (channel === RUST_STEAMLIB_UPDATE_INVALIDATE) {
    return invalidateFails
      ? Promise.reject(new Error('steamlib:not-ready'))
      : Promise.resolve({ rev: 1, appId: '12345', state: null })
  }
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
/** The order index of the first call on `channel`. */
const firstOrder = (channel: string): number => {
  const idx = requestRustInvoke.mock.calls.findIndex(([c]) => c === channel)
  return requestRustInvoke.mock.invocationCallOrder[idx] as number
}
const downloads = () => sent(RUST_STEAMINSTALL_DOWNLOAD_DEPOTS)
const estimates = () => sent(RUST_STEAMINSTALL_ESTIMATE_UPDATE)
const invalidated = () => sent(RUST_STEAMLIB_UPDATE_INVALIDATE)

function makeGame(phase: 'running' | 'starting' | null = null) {
  const signal = new AbortController()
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
          const c = signal
          aborts.set(id, c)
          return c
        },
        delete: (id: string) => aborts.delete(id)
      },
      steamLaunchRuntime: {
        monitors: { getBottleProcessMonitorPhase: () => phase }
      },
      steamSession: {
        gameSession: {
          nativeInstallsInFlight: inFlight,
          bridgeLaunchesInFlight: new Map()
        },
        libraryState: {
          library: { updateState, applyUpdateReply: jest.fn() }
        }
      }
    }
  }
  return { game: game as never, aborts, inFlight, signal }
}

describe('updateBridgeGame', () => {
  beforeEach(() => {
    // The jest config resets mock implementations between tests, so the double is installed per test.
    requestRustInvoke.mockReset().mockImplementation(answer)
    invalidateFails = false
    updateState = jest.fn().mockReturnValue(undefined)
    script = {
      [RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT]: CONTEXT,
      [RUST_STEAMINSTALL_ESTIMATE_UPDATE]: EST,
      [RUST_STEAMINSTALL_DOWNLOAD_DEPOTS]: {
        status: 'done',
        delta: delta('chunk', [])
      }
    }
    jest.mocked(getDiskInfo).mockResolvedValue({
      freeSpace: 100 * GB,
      totalSpace: 200 * GB
    })
    jest.mocked(runBridgeUpdateFollowUps).mockResolvedValue({
      errors: []
    } as never)
  })

  /** A Rust delta report, as `steaminstall_download_depots` answers it. */
  function delta(
    mode: 'chunk' | 'file_fallback' | 'commit_resume',
    changedFiles: string[],
    committed = false
  ) {
    return {
      mode,
      changedFiles,
      removedFiles: [],
      reusedBytes: 0,
      cdnBytes: 0,
      peakBytes: 0,
      committed
    }
  }

  describe('planning status (WR-07)', () => {
    const planning = {
      appName: '12345',
      runner: 'steam',
      status: 'updating',
      context: 'steam-update-planning'
    }
    const planningCalls = () =>
      jest
        .mocked(sendGameStatusUpdate)
        .mock.calls.filter((c) => c[1].context === 'steam-update-planning')

    it('is sent before the estimate and the job', async () => {
      const { game } = makeGame()
      await updateBridgeGame(game)
      expect(planningCalls()[0]?.[1]).toEqual(planning)
      const order = jest.mocked(sendGameStatusUpdate).mock.invocationCallOrder
      const idx = jest
        .mocked(sendGameStatusUpdate)
        .mock.calls.findIndex((c) => c[1].context === 'steam-update-planning')
      const at = order[idx] as number
      expect(at).toBeLessThan(firstOrder(RUST_STEAMINSTALL_ESTIMATE_UPDATE))
      expect(at).toBeLessThan(firstOrder(RUST_STEAMINSTALL_DOWNLOAD_DEPOTS))
    })

    it('is still sent before the job with a fresh cached estimate', async () => {
      updateState.mockReturnValue({
        targetBuild: EST.targetBuild,
        estimate: { ...EST, computedAt: Date.now() }
      })
      const { game } = makeGame()
      await updateBridgeGame(game)
      expect(estimates()).toHaveLength(0)
      const idx = jest
        .mocked(sendGameStatusUpdate)
        .mock.calls.findIndex((c) => c[1].context === 'steam-update-planning')
      expect(idx).toBeGreaterThanOrEqual(0)
      expect(
        jest.mocked(sendGameStatusUpdate).mock.invocationCallOrder[
          idx
        ] as number
      ).toBeLessThan(firstOrder(RUST_STEAMINSTALL_DOWNLOAD_DEPOTS))
    })

    it('is not sent when refused while running', async () => {
      const { game } = makeGame('running')
      await updateBridgeGame(game)
      expect(planningCalls()).toHaveLength(0)
    })

    it('is not sent when the branch is unresolved', async () => {
      updateState.mockReturnValue({ reason: 'branch-unresolved' })
      const { game } = makeGame()
      await updateBridgeGame(game)
      expect(planningCalls()).toHaveLength(0)
    })
  })

  it('refuses while running, before any work', async () => {
    const { game } = makeGame('running')
    const r = await updateBridgeGame(game)
    expect(r.status).toBe('error')
    expect(requestRustInvoke).not.toHaveBeenCalled()
    expect(getDiskInfo).not.toHaveBeenCalled()
  })

  it('reads the context through steaminstall_bridge_update_context and returns its error', async () => {
    script[RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT] = {
      error: 'No bridge install found'
    }
    const { game } = makeGame()
    expect(await updateBridgeGame(game)).toEqual({
      status: 'error',
      error: 'No bridge install found'
    })
    expect(sent(RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT)).toEqual([
      { appId: '12345' }
    ])
    expect(estimates()).toHaveLength(0)
    expect(downloads()).toHaveLength(0)
  })

  it('a rejected or malformed context reply starts nothing', async () => {
    script[RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT] = () =>
      Promise.reject(new Error('steaminstall:not-ready'))
    expect(await updateBridgeGame(makeGame().game)).toMatchObject({
      status: 'error'
    })
    script[RUST_STEAMINSTALL_BRIDGE_UPDATE_CONTEXT] = { steamappsDir: 7 }
    expect(await updateBridgeGame(makeGame().game)).toMatchObject({
      status: 'error'
    })
    expect(downloads()).toHaveLength(0)
  })

  it('refuses an unresolvable branch without a job', async () => {
    updateState.mockReturnValue({ reason: 'branch-unresolved' })
    const { game } = makeGame()
    const r = await updateBridgeGame(game)
    expect(r).toMatchObject({ status: 'error' })
    expect((r as { error: string }).error).toContain('beta1')
    expect(downloads()).toHaveLength(0)
  })

  it('refuses a short disk with both sizes and starts nothing', async () => {
    jest.mocked(getDiskInfo).mockResolvedValue({
      freeSpace: 4 * GB,
      totalSpace: 200 * GB
    })
    const { game } = makeGame()
    const r = (await updateBridgeGame(game)) as {
      status: string
      error: string
    }
    expect(r.status).toBe('error')
    expect(r.error).toContain(`${13 * GB}B`)
    expect(r.error).toContain(`${4 * GB}B`)
    expect(downloads()).toHaveLength(0)
  })

  it('happy path: delta job, follow-ups, invalidate, done', async () => {
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = {
      status: 'done',
      delta: delta('chunk', ['Game/Binaries/Win64/steam_api64.dll'])
    }
    const { game, aborts, inFlight } = makeGame()
    expect(await updateBridgeGame(game)).toEqual({ status: 'done' })
    expect(estimates()).toEqual([{ appId: '12345' }])
    expect(downloads()).toEqual([
      {
        appId: '12345',
        opts: {
          os: 'windows',
          branch: 'beta1',
          targetSteamappsDir: '/b/steamapps',
          installdir: 'Game',
          defaultSteamPath: '/steam',
          oldGidByDepot: [['100', '7234567890123456789']]
        }
      }
    ])
    expect(runBridgeUpdateFollowUps).toHaveBeenCalledWith(game, {
      changedPaths: ['Game/Binaries/Win64/steam_api64.dll'],
      fullReconcile: false,
      bridgeBottleName: 'bottle'
    })
    expect(invalidated()).toEqual([{ appId: '12345' }])
    await Promise.resolve()
    expect(aborts.size).toBe(0)
    expect(inFlight.size).toBe(0)
  })

  it('file_fallback runs follow-ups as a full reconcile', async () => {
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = {
      status: 'done',
      delta: delta('file_fallback', [])
    }
    const { game } = makeGame()
    await updateBridgeGame(game)
    expect(runBridgeUpdateFollowUps).toHaveBeenCalledWith(
      game,
      expect.objectContaining({ fullReconcile: true })
    )
  })

  it('cancelled maps to abort with no follow-ups and clean registries', async () => {
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = { status: 'cancelled' }
    const { game, aborts, inFlight } = makeGame()
    expect(await updateBridgeGame(game)).toEqual({ status: 'abort' })
    expect(runBridgeUpdateFollowUps).not.toHaveBeenCalled()
    await Promise.resolve()
    expect(aborts.size).toBe(0)
    expect(inFlight.size).toBe(0)
  })

  it('an abort sends steaminstall_cancel without awaiting it, and an uncommitted run reports abort', async () => {
    const { game, signal } = makeGame()
    let finish: (v: unknown) => void = () => undefined
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = () =>
      new Promise((res) => {
        finish = res
      })
    const run = updateBridgeGame(game)
    await new Promise((r) => setImmediate(r))
    expect(downloads()).toHaveLength(1)
    signal.abort()
    expect(sent(RUST_STEAMINSTALL_CANCEL)).toEqual([{ appId: '12345' }])
    // Rust's job finished before the cancel landed: an abort that raced an uncommitted job is still cancelled.
    finish({ status: 'done', delta: delta('chunk', []) })
    expect(await run).toEqual({ status: 'abort' })
    expect(runBridgeUpdateFollowUps).not.toHaveBeenCalled()
  })

  it('an abort during the estimate cancels it and reports abort before any job', async () => {
    const { game, signal } = makeGame()
    script[RUST_STEAMINSTALL_ESTIMATE_UPDATE] = () => {
      signal.abort()
      return { error: 'cancelled' }
    }
    expect(await updateBridgeGame(game)).toEqual({ status: 'abort' })
    expect(sent(RUST_STEAMINSTALL_CANCEL)).toEqual([{ appId: '12345' }])
    expect(downloads()).toHaveLength(0)
  })

  it('an abort during the disk read reports abort and starts no job (WR-02)', async () => {
    const { game, signal } = makeGame()
    jest.mocked(getDiskInfo).mockImplementationOnce(async () => {
      // The cancel this sends finds no Rust op: the job has not been requested yet.
      signal.abort()
      return { freeSpace: 100 * GB, totalSpace: 200 * GB }
    })
    expect(await updateBridgeGame(game)).toEqual({ status: 'abort' })
    expect(sent(RUST_STEAMINSTALL_CANCEL)).toEqual([{ appId: '12345' }])
    expect(downloads()).toHaveLength(0)
    expect(runBridgeUpdateFollowUps).not.toHaveBeenCalled()
  })

  it('a committed delta finishes its follow-ups even when the signal aborted', async () => {
    const { game, signal } = makeGame()
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = () => {
      signal.abort()
      return { status: 'done', delta: delta('chunk', ['a'], true) }
    }
    expect(await updateBridgeGame(game)).toEqual({ status: 'done' })
    expect(runBridgeUpdateFollowUps).toHaveBeenCalled()
    expect(invalidated()).toHaveLength(1)
  })

  it('a cancelled outcome that carries a committed delta is treated as done', async () => {
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = {
      status: 'cancelled',
      delta: delta('chunk', [], true)
    }
    const { game } = makeGame()
    expect(await updateBridgeGame(game)).toEqual({ status: 'done' })
    expect(runBridgeUpdateFollowUps).toHaveBeenCalled()
  })

  it('a cancelled outcome with an uncommitted delta stays abort', async () => {
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = {
      status: 'cancelled',
      delta: delta('chunk', [], false)
    }
    const { game } = makeGame()
    expect(await updateBridgeGame(game)).toEqual({ status: 'abort' })
    expect(runBridgeUpdateFollowUps).not.toHaveBeenCalled()
  })

  it('error maps through with no follow-ups and no retry', async () => {
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = {
      status: 'error',
      error: 'boom',
      errorAction: 'retry'
    }
    const { game } = makeGame()
    expect(await updateBridgeGame(game)).toEqual({
      status: 'error',
      error: 'boom',
      errorAction: 'retry'
    })
    expect(runBridgeUpdateFollowUps).not.toHaveBeenCalled()
    expect(downloads()).toHaveLength(1)
  })

  it('a rejected or malformed job reply is an error, never done', async () => {
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = () =>
      Promise.reject(new Error('steaminstall:not-ready'))
    expect(await updateBridgeGame(makeGame().game)).toMatchObject({
      status: 'error',
      errorAction: 'retry'
    })
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = {
      status: 'done',
      delta: { mode: 'chunk' }
    }
    expect(await updateBridgeGame(makeGame().game)).toMatchObject({
      status: 'error'
    })
    expect(runBridgeUpdateFollowUps).not.toHaveBeenCalled()
  })

  it('a failed invalidate is swallowed: the update is still done', async () => {
    invalidateFails = true
    const { game } = makeGame()
    expect(await updateBridgeGame(game)).toEqual({ status: 'done' })
    expect(invalidated()).toHaveLength(1)
  })

  it('unattended runs the same estimate and job: no flag crosses to Rust', async () => {
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = {
      status: 'done',
      delta: delta('chunk', [], true)
    }
    const { game } = makeGame()
    await updateBridgeGame(game, { unattended: true })
    expect(estimates()).toEqual([{ appId: '12345' }])
    expect(downloads()[0]).not.toHaveProperty('unattended')
    expect((downloads()[0] as { opts: object }).opts).not.toHaveProperty(
      'unattended'
    )
  })

  it('unattended refused lease: error result, one log line, no dialog', async () => {
    script[RUST_STEAMINSTALL_ESTIMATE_UPDATE] = {
      error: 'Steam sign-in unavailable (no-session)'
    }
    const { game } = makeGame()
    const r = await updateBridgeGame(game, { unattended: true })
    expect(r).toMatchObject({
      status: 'error',
      error: 'Steam sign-in unavailable (no-session)'
    })
    const lines = jest
      .mocked(logInfo)
      .mock.calls.filter(([m]) => String(m).includes('unattended=true'))
    expect(lines).toHaveLength(1)
    expect(notify).not.toHaveBeenCalled()
    expect(downloads()).toHaveLength(0)
  })

  it('unattended log names the phase: estimate and disk refusals are "not started", a download error is "failed"', async () => {
    const lines = () =>
      jest
        .mocked(logInfo)
        .mock.calls.map(([m]) => String(m))
        .filter((m) => m.includes('unattended=true'))
    script[RUST_STEAMINSTALL_ESTIMATE_UPDATE] = { error: 'e1' }
    await updateBridgeGame(makeGame().game, { unattended: true })
    expect(lines().at(-1)).toContain('update not started: e1')
    script[RUST_STEAMINSTALL_ESTIMATE_UPDATE] = EST

    jest.mocked(getDiskInfo).mockResolvedValueOnce({
      freeSpace: 1,
      totalSpace: 1
    } as never)
    await updateBridgeGame(makeGame().game, { unattended: true })
    expect(lines().at(-1)).toContain('update not started: Not enough')

    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = {
      status: 'error',
      error: 'boom'
    }
    await updateBridgeGame(makeGame().game, { unattended: true })
    expect(lines().at(-1)).toContain('update failed: boom')

    const before = lines().length
    await updateBridgeGame(makeGame().game)
    expect(lines()).toHaveLength(before)
  })

  describe('opt-in DLC change (quick 261122-rgi)', () => {
    it('261122-rgi: skips a fresh cached estimate and passes chosenOptInDlc to the estimate and the job, still with delta', async () => {
      updateState.mockReturnValue({
        targetBuild: EST.targetBuild,
        estimate: { ...EST, computedAt: Date.now() }
      })
      const { game } = makeGame()
      const optInDlc = new Set(['313250'])
      expect(await updateBridgeGame(game, { optInDlc })).toEqual({
        status: 'done'
      })
      expect(estimates()).toEqual([
        { appId: '12345', chosenOptInDlc: ['313250'] }
      ])
      expect(downloads()[0]).toMatchObject({
        opts: {
          chosenOptInDlc: ['313250'],
          oldGidByDepot: [['100', '7234567890123456789']]
        }
      })
    })

    it('261122-rgi: notifies with the optional-content copy, not the update copy', async () => {
      const { game } = makeGame()
      await updateBridgeGame(game, { optInDlc: new Set() })
      expect(notify).toHaveBeenLastCalledWith(
        expect.anything(),
        expect.objectContaining({ body: 'Optional content updated' })
      )
    })

    it('261122-rgi: without optInDlc nothing changes: no chosenOptInDlc key, the update copy', async () => {
      const { game } = makeGame()
      await updateBridgeGame(game)
      expect((downloads().at(-1) as { opts: object }).opts).not.toHaveProperty(
        'chosenOptInDlc'
      )
      expect(estimates().at(-1)).not.toHaveProperty('chosenOptInDlc')
      expect(notify).toHaveBeenLastCalledWith(
        expect.anything(),
        expect.objectContaining({ body: 'Update finished' })
      )
    })
  })

  it('a concurrent update joins the in-flight run (one job)', async () => {
    let finish: (v: unknown) => void = () => undefined
    script[RUST_STEAMINSTALL_DOWNLOAD_DEPOTS] = () =>
      new Promise((res) => {
        finish = res
      })
    const { game } = makeGame()
    const a = updateBridgeGame(game)
    const b = updateBridgeGame(game)
    await new Promise((r) => setImmediate(r))
    finish({ status: 'cancelled' })
    expect(await a).toEqual({ status: 'abort' })
    expect(await b).toEqual({ status: 'abort' })
    expect(downloads()).toHaveLength(1)
  })
})
