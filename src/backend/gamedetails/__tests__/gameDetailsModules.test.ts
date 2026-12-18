/**
 * Direct-call behavior tests for the D-01/D-03/D-08 extracted game-details
 * modules (Phase 34.2 Plan 02, REQ-34.2-01/REQ-34.2-03/REQ-34.2-08/
 * REQ-34.2-09/REQ-34.2-14). Every exported function is invoked DIRECTLY --
 * never through `backend/main`, never through IPC/RPC -- proving the same
 * observable behavior the Electron `main.ts` handlers had before extraction.
 * A by-construction source gate also proves the modules stay Electron-free
 * (D-09), mirroring `appshellModules.test.ts`'s own gate.
 */

// ── i18next -- DEFEAT Jest's project-wide automatic manual mock. This is the
// load-bearing line of this whole suite: `src/backend/__mocks__/i18next.ts`
// sits adjacent to this jest project's `roots` (`src/backend`), so Jest
// substitutes it for the REAL npm `i18next` package in EVERY backend test
// file automatically -- with no `jest.mock('i18next', ...)` call required
// anywhere. This is the exact quiet-mock trap Phase 34.1's CR-01 finding
// warned about (34.2-01's `bootstrapWirings.test.ts` header). `repair`'s
// notify calls and `getLaunchOptions`'s synthesized-default option both go
// through `i18next.t(...)`; asserting against a FAKE `t()` (which just
// echoes the key) would prove nothing about what the uninitialized real
// singleton actually returns, so this file asserts against whatever the
// real, unmocked, uninitialized `i18next.t()` yields instead of hardcoding
// a translated string -- translator-independent, and not a second CR-01
// blind spot. `jest.unmock` -- not `jest.mock` -- restores default (real)
// module resolution; it does not substitute a replacement. ────────────────
jest.unmock('i18next')

// ── backend/storeManagers mock -- six fully-mocked managers so no real
// store manager (and none of their electron-store/network dependencies) is
// loaded, mirroring crossover_index/__tests__/ratingMap.test.ts's own
// approach. ──────────────────────────────────────────────────────────────
function makeGameDouble(overrides: Partial<Record<string, jest.Mock>> = {}) {
  return {
    isGameAvailable: jest.fn(),
    getGameInfo: jest.fn(),
    getExtraInfo: jest.fn(),
    getSettings: jest.fn(),
    stop: jest.fn(),
    repair: jest.fn(),
    ...overrides
  }
}

function makeManagerDouble() {
  return {
    getGame: jest.fn(),
    hasGame: jest.fn(),
    refresh: jest.fn(),
    getListOfGames: jest.fn(),
    changeGameInstallPath: jest.fn(),
    getLaunchOptions: jest.fn(),
    changeVersionPinnedStatus: jest.fn(),
    getCyberpunkMods: jest.fn(),
    setCyberpunkModConfig: jest.fn()
  }
}

const managerMocks = {
  steam: makeManagerDouble(),
  legendary: makeManagerDouble(),
  gog: makeManagerDouble(),
  nile: makeManagerDouble(),
  sideload: makeManagerDouble()
}

// The manager map reaches the dispatchers by deps (66.1-11), not by module mock.
// The connectivity slice: `isOnlineMock` is read at call time so a case can flip it.
const isOnlineMock = jest.fn()
const dispatchDeps = {
  aborts: {
    call: (id: string, opts?: unknown) => callAbortControllerMock(id, opts)
  },
  onlineMonitor: { isOnline: () => isOnlineMock() as boolean },
  managers: { library: managerMocks },
  stores: { kvs: { configStore: {} } }
} as never

// ── backend/dialog/dialog mock ──────────────────────────────────────────
const notifyMock = jest.fn()
jest.mock('backend/dialog/dialog', () => ({
  notify: (_deps: unknown, ...args: [unknown]) => notifyMock(...args)
}))

// ── backend/utils mock (sendGameStatusUpdate and sendProgressUpdate only --
// this module has many other exports main.ts still needs, but dispatch.ts
// only imports these two). ───────────────────────────────────────────────
const sendGameStatusUpdateMock = jest.fn()
const sendProgressUpdateMock = jest.fn()
jest.mock('backend/utils', () => ({
  sendGameStatusUpdate: (...args: [unknown]) =>
    sendGameStatusUpdateMock(...args),
  sendProgressUpdate: (...args: [unknown]) => sendProgressUpdateMock(...args)
}))

// ── abort registry: injected into the dispatch deps (66.4-13) ──────────────
const callAbortControllerMock = jest.fn()

// ── backend/storeManagers/steam/library/installPolling mock (quick 261106-pvk) ─────────
const isDelegatedInstallPollingMock = jest.fn()
jest.mock('backend/storeManagers/steam/library/installPolling', () => ({
  isDelegatedInstallPolling: (...args: [string]) =>
    isDelegatedInstallPollingMock(...args)
}))

// ── backend/logger mock -- heroicLogWriter is unset until bootstrap.ts's
// init() runs (this repo's own documented gotcha); mocked so logInfo/
// logWarning/logError are no-ops rather than throwing on the unset writer.
// Deliberately NOT mocking i18next here (see the top-of-file comment). ────
const logInfoMock = jest.fn()
const logErrorMock = jest.fn()
const logWarningMock = jest.fn()
jest.mock('backend/logger', () => ({
  logInfo: (...args: unknown[]) => logInfoMock(...args),
  logError: (...args: unknown[]) => logErrorMock(...args),
  logWarning: (...args: unknown[]) => logWarningMock(...args),
  LogPrefix: { Backend: 'Backend' }
}))

import {
  isGameAvailable,
  getGameSettings,
  kill,
  repair,
  changeInstallPath,
  changeGameVersionPinnedStatus
} from '../dispatch'
import { createAbortRegistry } from '../../utils/aborthandler/aborthandler'

describe('backend/gamedetails/dispatch.ts (REQ-34.2-01/REQ-34.2-09)', () => {
  // Phase 98 (98-11): the real i18next singleton is no longer initialized here (it was seeded for `getLaunchOptions`'s translated
  // Default, which Rust now names); `repair`'s notifications are asserted on `title` alone.
  beforeEach(() => {
    jest.clearAllMocks()
  })

  // ── isGameAvailable ─────────────────────────────────────────────────
  it('REQ-34.2-01 isGameAvailable forwards to the runner-pinned getGame().isGameAvailable()', async () => {
    const gameDouble = makeGameDouble({
      isGameAvailable: jest.fn().mockResolvedValue(true)
    })
    managerMocks.steam.getGame.mockReturnValue(gameDouble)

    const result = await isGameAvailable(dispatchDeps, {
      appName: '440',
      runner: 'steam'
    })

    expect(result).toBe(true)
    expect(managerMocks.steam.getGame).toHaveBeenCalledWith('440')
  })

  // ── getGameInfo ─────────────────────────────────────────────────────
  // Phase 98 (98-10): `getGameInfo` is a native channel served by Rust; its cases are pinned by the goldens under
  // `src-tauri/crates/gamelib-app/tests/fixtures/golden/game/getGameInfo` and `gamelib-app/tests/golden_game.rs`.

  // ── getExtraInfo ────────────────────────────────────────────────────
  // Phase 98 (98-11): `getExtraInfo` is a native channel served by Rust; its cases are pinned by the goldens under
  // `src-tauri/crates/gamelib-app/tests/fixtures/golden/game/getExtraInfo` and `gamelib-app/tests/golden_game.rs`.

  // ── getGameSettings ─────────────────────────────────────────────────
  it('REQ-34.2-01 getGameSettings returns null and logs when the underlying getSettings() rejects', async () => {
    const error = new Error('boom')
    const gameDouble = makeGameDouble({
      getSettings: jest.fn().mockRejectedValue(error)
    })
    managerMocks.steam.getGame.mockReturnValue(gameDouble)

    const result = await getGameSettings(dispatchDeps, '440', 'steam')

    expect(result).toBeNull()
    expect(logErrorMock).toHaveBeenCalledWith(error, 'Backend')
  })

  // ── kill ────────────────────────────────────────────────────────────
  it("REQ-34.2-01 kill calls callAbortController(appName) BEFORE getGame(appName).stop() and returns stop()'s result", async () => {
    const order: string[] = []
    callAbortControllerMock.mockImplementation(() => {
      order.push('abort')
    })
    const stopResult = Symbol('stopped')
    const gameDouble = makeGameDouble({
      stop: jest.fn().mockImplementation(() => {
        order.push('stop')
        return Promise.resolve(stopResult)
      })
    })
    managerMocks.steam.getGame.mockReturnValue(gameDouble)

    const result = await kill(dispatchDeps, '440', 'steam')

    expect(order).toEqual(['abort', 'stop'])
    expect(result).toBe(stopResult)
  })

  it('PVK-5 kill skips callAbortController for a delegated Steam install but still stops it', async () => {
    isDelegatedInstallPollingMock.mockReturnValue(true)
    const stopResult = Symbol('stopped')
    const gameDouble = makeGameDouble({
      stop: jest.fn().mockResolvedValue(stopResult)
    })
    managerMocks.steam.getGame.mockReturnValue(gameDouble)

    const result = await kill(dispatchDeps, '203160', 'steam')

    expect(callAbortControllerMock).not.toHaveBeenCalled()
    expect(managerMocks.steam.getGame).toHaveBeenCalledWith('203160')
    expect(gameDouble.stop).toHaveBeenCalled()
    expect(result).toBe(stopResult)
  })

  it('C-WR-01 kill still aborts and stops when the steampoll status read rejects', async () => {
    isDelegatedInstallPollingMock.mockRejectedValue(
      new Error('rustInvoke timeout')
    )
    const stopResult = Symbol('stopped')
    const gameDouble = makeGameDouble({
      stop: jest.fn().mockResolvedValue(stopResult)
    })
    managerMocks.steam.getGame.mockReturnValue(gameDouble)

    const result = await kill(dispatchDeps, '440', 'steam')

    expect(callAbortControllerMock).toHaveBeenCalledWith('440', {
      ifMissing: 'info'
    })
    expect(gameDouble.stop).toHaveBeenCalled()
    expect(result).toBe(stopResult)
    expect(logWarningMock).toHaveBeenCalled()
  })

  it('PVK-6 kill still calls callAbortController for other runners and never consults the predicate', async () => {
    isDelegatedInstallPollingMock.mockReturnValue(true)
    managerMocks.legendary.getGame.mockReturnValue(makeGameDouble({}))

    await kill(dispatchDeps, 'x', 'legendary')

    expect(callAbortControllerMock).toHaveBeenCalledWith('x', {
      ifMissing: 'info'
    })
    expect(isDelegatedInstallPollingMock).not.toHaveBeenCalled()
  })

  it.each(['steam', 'legendary', 'gog', 'nile', 'sideload'] as const)(
    "quick 261128-935 kill aborts best-effort for %s: { ifMissing: 'info' }",
    async (runner) => {
      isDelegatedInstallPollingMock.mockReturnValue(false)
      managerMocks[runner].getGame.mockReturnValue(makeGameDouble({}))

      await kill(dispatchDeps, 'app-1', runner)

      expect(callAbortControllerMock).toHaveBeenCalledWith('app-1', {
        ifMissing: 'info'
      })
    }
  )

  // quick 261128-935: a REAL registry, so the miss line the user saw is produced by the real code path. Rust answers
  // `false` for a running Steam game (its wine run is `wine-<serial>`), which is the live condition.
  const realRegistryDeps = (forwardAbort: (id: string) => Promise<boolean>) =>
    ({
      aborts: createAbortRegistry({ forwardAbort }),
      onlineMonitor: { isOnline: () => true },
      managers: { library: managerMocks },
      stores: { kvs: { configStore: {} } }
    }) as never

  it('quick 261128-935 Stop on a running Steam bridge title (206060) with no abort controller logs no ERROR and still stops it', async () => {
    isDelegatedInstallPollingMock.mockResolvedValue(false)
    const forwardAbort = jest.fn().mockResolvedValue(false)
    const stopResult = Symbol('stopped')
    const gameDouble = makeGameDouble({
      stop: jest.fn().mockResolvedValue(stopResult)
    })
    managerMocks.steam.getGame.mockReturnValue(gameDouble)

    const result = await kill(realRegistryDeps(forwardAbort), '206060', 'steam')
    await Promise.resolve()
    await Promise.resolve()

    expect(forwardAbort).toHaveBeenCalledWith('206060')
    expect(logErrorMock).not.toHaveBeenCalled()
    expect(logInfoMock).toHaveBeenCalledTimes(1)
    expect(logInfoMock).toHaveBeenCalledWith(
      ['No abort controller for', '206060', '- nothing to abort'],
      'Backend'
    )
    expect(managerMocks.steam.getGame).toHaveBeenCalledWith('206060')
    expect(gameDouble.stop).toHaveBeenCalled()
    expect(result).toBe(stopResult)
  })

  it('quick 261128-935 Stop still aborts a download/maintenance controller held under the app id, before stop() runs, and logs no abort line', async () => {
    isDelegatedInstallPollingMock.mockResolvedValue(false)
    const forwardAbort = jest.fn().mockResolvedValue(false)
    const deps = realRegistryDeps(forwardAbort) as unknown as {
      aborts: ReturnType<typeof createAbortRegistry>
    }
    const controller = deps.aborts.create('206060')
    let abortedWhenStopRan: boolean | undefined
    const gameDouble = makeGameDouble({
      stop: jest.fn().mockImplementation(() => {
        abortedWhenStopRan = controller.signal.aborted
        return Promise.resolve(undefined)
      })
    })
    managerMocks.steam.getGame.mockReturnValue(gameDouble)

    await kill(deps as never, '206060', 'steam')
    await Promise.resolve()
    await Promise.resolve()

    expect(abortedWhenStopRan).toBe(true)
    expect(logInfoMock).not.toHaveBeenCalled()
    expect(logErrorMock).not.toHaveBeenCalled()
  })

  // ── repair ──────────────────────────────────────────────────────────
  it('REQ-34.2-01 repair returns early with a logWarning and fires NO sendGameStatusUpdate when isOnline() is false', async () => {
    isOnlineMock.mockReturnValue(false)

    await repair(dispatchDeps, '440', 'steam')

    expect(logWarningMock).toHaveBeenCalled()
    expect(sendGameStatusUpdateMock).not.toHaveBeenCalled()
    expect(sendProgressUpdateMock).not.toHaveBeenCalled()
    expect(managerMocks.steam.getGame).not.toHaveBeenCalled()
  })

  // 95.3-23 (G-95.3-21-D): the renderer keeps each app's last percent, so a repair that starts
  // after an op that ended at 100% would read "Repairing Game, please wait 100%" until the job's
  // first own frame. One zero frame right after `repairing`, before the runner's repair() runs.
  it('95.3-23 repair zeroes the app progress once, after "repairing" and before the runner repair()', async () => {
    isOnlineMock.mockReturnValue(true)
    const repairMock = jest.fn().mockResolvedValue(undefined)
    const gameDouble = makeGameDouble({
      getGameInfo: jest.fn().mockReturnValue({ title: 'Portal 2' }),
      repair: repairMock
    })
    managerMocks.steam.getGame.mockReturnValue(gameDouble)

    await repair(dispatchDeps, '440', 'steam')

    expect(sendProgressUpdateMock).toHaveBeenCalledTimes(1)
    expect(sendProgressUpdateMock).toHaveBeenCalledWith(expect.anything(), {
      appName: '440',
      runner: 'steam',
      status: 'repairing',
      progress: { percent: 0, bytes: '0.00MB', eta: '' }
    })
    // NaN on a missing call makes every comparison below fail rather than pass vacuously.
    const [statusRepairing = NaN, statusDone = NaN] =
      sendGameStatusUpdateMock.mock.invocationCallOrder
    const [progressZero = NaN] = sendProgressUpdateMock.mock.invocationCallOrder
    const [repairRan = NaN] = repairMock.mock.invocationCallOrder
    expect(progressZero).toBeGreaterThan(statusRepairing)
    expect(progressZero).toBeLessThan(repairRan)
    expect(progressZero).toBeLessThan(statusDone)
  })

  it('REQ-34.2-01 repair on the happy path fires sendGameStatusUpdate with status:"repairing" then "done", and calls notify exactly once', async () => {
    isOnlineMock.mockReturnValue(true)
    const gameDouble = makeGameDouble({
      getGameInfo: jest.fn().mockReturnValue({ title: 'Portal 2' }),
      repair: jest.fn().mockResolvedValue(undefined)
    })
    managerMocks.steam.getGame.mockReturnValue(gameDouble)

    await repair(dispatchDeps, '440', 'steam')

    expect(sendGameStatusUpdateMock).toHaveBeenNthCalledWith(
      1,
      expect.anything(),
      {
        appName: '440',
        runner: 'steam',
        status: 'repairing'
      }
    )
    expect(sendGameStatusUpdateMock).toHaveBeenNthCalledWith(
      2,
      expect.anything(),
      {
        appName: '440',
        runner: 'steam',
        status: 'done'
      }
    )
    expect(notifyMock).toHaveBeenCalledTimes(1)
    expect(notifyMock).toHaveBeenCalledWith(
      expect.objectContaining({ title: 'Portal 2' })
    )
  })

  it.each([
    ['handedOffToSteam', { handedOffToSteam: true }],
    ['abort', { abort: true }]
  ])(
    'quick 261120-p2j repair resolving %s sends repairing then done and NO success notify',
    async (_name, result) => {
      isOnlineMock.mockReturnValue(true)
      managerMocks.steam.getGame.mockReturnValue(
        makeGameDouble({
          getGameInfo: jest.fn().mockReturnValue({ title: 'Portal 2' }),
          repair: jest
            .fn()
            .mockResolvedValue({ stdout: '', stderr: '', ...result })
        })
      )

      await repair(dispatchDeps, '440', 'steam')

      expect(sendGameStatusUpdateMock).toHaveBeenNthCalledWith(
        1,
        expect.anything(),
        expect.objectContaining({ status: 'repairing' })
      )
      expect(sendGameStatusUpdateMock).toHaveBeenNthCalledWith(
        2,
        expect.anything(),
        expect.objectContaining({ status: 'done' })
      )
      expect(notifyMock).not.toHaveBeenCalled()
    }
  )

  // IN-02 (34.2-REVIEW.md round 1). This test USED to assert the opposite --
  // "calls notify TWICE (error then finished) and still ends with
  // status:'done'" -- pinning the upstream fall-through bug as the contract.
  // The code is fixed (dispatch.ts:178-215); this now pins the fix.
  //
  // Body text CANNOT distinguish the two notifications here: this suite runs
  // real, uninitialized i18next (`jest.unmock('i18next')` at the top of the
  // file), whose `t()` returns `undefined` for BOTH keys -- with or without a
  // defaultValue argument. That is why every notify assertion in this file
  // matches on `title` alone. The success path is therefore identified by its
  // OTHER side effect, `logInfo('Finished repairing')`, which is the only
  // logInfo call `repair()` makes.
  //
  // RED-PROOF: against the pre-fix body this fails twice over -- notify is
  // called 2x, and logInfo fires. Reverting either half of the fix (the
  // `repairFailed` flag or the `if (!repairFailed)` guard) re-reds it.
  it('REQ-34.2-01 repair on a rejecting repair() notifies ONCE (the error), does NOT log "Finished repairing", and still ends with status:"done"', async () => {
    isOnlineMock.mockReturnValue(true)
    const gameDouble = makeGameDouble({
      getGameInfo: jest.fn().mockReturnValue({ title: 'Portal 2' }),
      repair: jest.fn().mockRejectedValue(new Error('repair failed'))
    })
    managerMocks.steam.getGame.mockReturnValue(gameDouble)

    await repair(dispatchDeps, '440', 'steam')

    expect(notifyMock).toHaveBeenCalledTimes(1)
    expect(notifyMock).toHaveBeenCalledWith(
      expect.objectContaining({ title: 'Portal 2' })
    )
    expect(logErrorMock).toHaveBeenCalled()
    expect(logInfoMock).not.toHaveBeenCalledWith(
      'Finished repairing',
      expect.anything()
    )

    // Unconditional even on failure: this is what clears the renderer's
    // `repairing` spinner. Dropping it would leave the card stuck.
    expect(sendGameStatusUpdateMock).toHaveBeenLastCalledWith(
      expect.anything(),
      {
        appName: '440',
        runner: 'steam',
        status: 'done'
      }
    )
  })

  // ── changeInstallPath ───────────────────────────────────────────────
  it('REQ-34.2-01 changeInstallPath forwards {appName, path} to changeGameInstallPath and logs', async () => {
    managerMocks.steam.changeGameInstallPath.mockResolvedValue(undefined)

    await changeInstallPath(dispatchDeps, {
      appName: '440',
      path: '/new/path',
      runner: 'steam'
    })

    expect(managerMocks.steam.changeGameInstallPath).toHaveBeenCalledWith(
      '440',
      '/new/path'
    )
    expect(logInfoMock).toHaveBeenCalled()
  })

  // Phase 98 (98-11): `getLaunchOptions` is a native `app-shell` channel; its translated-Default tests moved to Rust (`game_native` and the
  // `gamelib-i18n` `gamepage` test).

  // ── changeGameVersionPinnedStatus ───────────────────────────────────
  it('REQ-34.2-01 changeGameVersionPinnedStatus forwards to the runner-pinned changeVersionPinnedStatus', () => {
    changeGameVersionPinnedStatus(dispatchDeps, '440', 'steam', true)

    expect(managerMocks.steam.changeVersionPinnedStatus).toHaveBeenCalledWith(
      '440',
      true
    )
  })

  // `readConfig` is a native `legendary` channel since 91.2-06 (gap 3): no dispatch body, no LegendaryUser import here.

  // ── pinned-manager dispatch (`getGameOverride` and `getGameSdl` are native `legendary` channels since 91.1-21;
  // `addNewApp` is a native `sideload` send since 92.3-11, so this module has no dispatch body for it). ──────────────
  // Phase 92.1 (92.1-09, D-21): `getAvailableCyberpunkMods` and `setCyberpunkModConfig` are native `gog` channels, so this module has no
  // dispatch body for either.
})

// Phase 98 (98-10): `gamedetails/overrides.ts` and the `info/gameOverrides` shims are deleted; `setGameMetadataOverride` is a native `app-shell`
// send (Rust `game_native`), tested there.

// WR-10 (34.2-REVIEW.md round 1): the `backend/gamedetails source gate`
// describe block that used to live here was DELETED, not lost. It scanned the
// same directory for the same six patterns (electron import, electron
// require, backend/ipc, ../ipc, ../launcher, main_window) as
// `sidecar/__tests__/gameDetailsImportGate.test.ts` Gate 3, which keeps it
// alongside the rest of that file's gates and their sha256 pins. Two
// byte-equivalent copies of one gate cost maintenance without adding cover:
// a tightening applied to one silently skips the other.
//
// If you are here because you want to tighten the gamedetails import rules,
// edit `gameDetailsImportGate.test.ts` Gate 3 -- it is now the only copy.
