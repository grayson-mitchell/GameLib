/**
 * How a bridge launch's engine session ends (quick 261211-9uv): the launch's selection clear and ledger stop run once,
 * from whichever end path comes first. Covers a user Stop (`stopBridgeSession`) and, with the launch deadline
 * (`onBridgeLaunchDeadline`), the other path that cancels the bottle process monitor, whose `onStopped` never fires on a
 * cancel.
 *
 * Pins the 56b-1 live finding of 2026-12-11: GameLib's Stop of Avernum 6 (206060) under `no-crossover.sb` logged 0
 * `selection cleared` lines, because the cancelled monitor's `onStopped` was the launch's only Stop-time clear and
 * ledger stop.
 */
import { mkdirSync, mkdtempSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import {
  RUST_ENGINE_BOTTLE_KILL_WINESERVER,
  RUST_ENGINE_LEDGER_MARK_STOPPED,
  RUST_ENGINE_SELECTION_CLEAR
} from 'common/types/sidecarTransport'
import type { EngineSelection } from 'common/types/engine'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { getBottleDir } from 'backend/enginewine/twin'
import { createEngineSessionEnd } from '../../engine/engineSync'
import { createSteamGameSessionState } from '../../gameSessionState'
import { stopBridgeSession } from '../bridgeStopProbe'
import { onBridgeLaunchDeadline } from '../bridgeLaunchNotices'
import * as logger from 'backend/logger'
import type { SteamGameHandle } from '../../router/steamGameHandle'

const APP_ID = '206060'
const PER_GAME_BOTTLE = `GameLibSteamBridge-${APP_ID}`
const SHARED_BOTTLE = 'GameLibSteamBridge'

/** A non-CrossOver engine: the real bottle kill then goes straight to Rust's wineserver call. */
const PINNED = {
  kind: 'pinned',
  reason: 'cx-missing',
  name: 'Pin',
  version: '1',
  wineBin: '/w/wine',
  wineserverBin: '/w/wineserver'
} as unknown as EngineSelection

let home: string
beforeEach(() => {
  home = mkdtempSync(`${tmpdir()}/bridge-session-end-`)
})
afterEach(() => rmSync(home, { recursive: true, force: true }))

/**
 * The real bottle lifecycle and dialog code run against these fakes. `bottleOnDisk` is whether the per-game bottle
 * exists (a stop of an absent bottle answers `absent`); `protectedBottle` names the user's stored shared bottle, which
 * the lifecycle's guard refuses to stop (a stop answers `refused`).
 */
function setup(
  opts: { bottleOnDisk?: boolean; protectedBottle?: string } = {}
) {
  engineSelectionView.reset()
  if (opts.bottleOnDisk !== false) {
    mkdirSync(getBottleDir({ userHome: home }, PER_GAME_BOTTLE), {
      recursive: true
    })
  }
  const callLog: string[] = []
  const engineOps: Array<[string, unknown]> = []
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    if (channel === RUST_ENGINE_BOTTLE_KILL_WINESERVER) {
      callLog.push('kill')
      return Promise.resolve(true)
    }
    if (
      channel === RUST_ENGINE_SELECTION_CLEAR ||
      channel === RUST_ENGINE_LEDGER_MARK_STOPPED
    ) {
      engineOps.push([channel, args[0]])
      callLog.push(`rust:${channel}`)
      return Promise.resolve(channel === RUST_ENGINE_SELECTION_CLEAR)
    }
    return Promise.resolve(null)
  }) as never
  const stopHelper = jest.fn(() => callLog.push('helper-stop'))
  const stopBottleProcessMonitor = jest.fn(() => callLog.push('monitor-cancel'))
  const deps = {
    requestRustInvoke,
    paths: { userHome: home },
    config: {
      getSettings: () => ({ wineCrossoverBottle: opts.protectedBottle ?? '' })
    },
    steamBottle: {
      configStore: () => ({ get_nodefault: () => undefined }),
      persistedWineBins: () => []
    },
    spawnAsync: jest.fn(),
    runner: { run: jest.fn() },
    // showEngineDialog and sendLaunchDone, which the launch deadline runs for real.
    notifications: { show: jest.fn() },
    appState: {
      raiseMainWindow: jest.fn(),
      raiseMainWindowForInAppDialog: jest.fn()
    },
    dialogs: {
      displayAcks: { newId: () => 'ack', track: jest.fn() },
      showErrorBox: jest.fn(),
      showMessageBox: jest.fn()
    },
    sendFrontendMessage: jest.fn(() => true),
    appRuntime: { events: { emit: jest.fn() } },
    steamSession: { gameSession: createSteamGameSessionState() },
    bridgeHelpers: { stop: stopHelper },
    steamLaunchRuntime: {
      drmRunners: { getDrmBridgeRunner: () => undefined },
      monitors: {
        stopBottleProcessMonitor,
        getBottleProcessMonitorPhase: jest.fn(() => undefined)
      }
    }
  }
  const handle = {
    appId: APP_ID,
    getGameInfo: () => ({ title: 'Avernum 6' }),
    deps
  } as unknown as SteamGameHandle
  const records = deps.steamSession.gameSession.bridgeLaunchBottles
  return {
    handle,
    deps,
    records,
    callLog,
    engineOps,
    stopHelper,
    stopBottleProcessMonitor
  }
}

type Setup = ReturnType<typeof setup>

/** What `launchBridgeGame` stores: the bottle plus the launch's once-only end. */
function addLaunch(s: Setup, bottle: string) {
  const end = createEngineSessionEnd(s.deps as never, bottle, APP_ID)
  const record = {
    bottle,
    endSession: () => {
      s.callLog.push('endSession')
      return end()
    }
  }
  s.records.set(APP_ID, record)
  return record
}

describe('stopBridgeSession ends the launch engine session (quick 261211-9uv)', () => {
  it('a Stop that ended the per-game bottle clears the selection and stops the ledger once, after the monitor cancel', async () => {
    const s = setup()
    engineSelectionView.apply(APP_ID, PINNED)
    addLaunch(s, PER_GAME_BOTTLE)

    await expect(stopBridgeSession(s.handle)).resolves.toBe(true)

    expect(s.records.has(APP_ID)).toBe(false)
    expect(s.callLog).toContain('kill')
    expect(s.stopHelper).toHaveBeenCalledTimes(1)
    expect(s.stopBottleProcessMonitor).toHaveBeenCalledTimes(1)
    expect(engineSelectionView.get(APP_ID)).toBeUndefined()
    expect(s.engineOps).toEqual([
      [RUST_ENGINE_SELECTION_CLEAR, { key: APP_ID }],
      [
        RUST_ENGINE_LEDGER_MARK_STOPPED,
        { bottleName: PER_GAME_BOTTLE, key: APP_ID }
      ]
    ])
    expect(s.callLog.indexOf('endSession')).toBeGreaterThan(
      s.callLog.indexOf('monitor-cancel')
    )
  })

  it("a late end from the stopped launch does not clear a newer launch's selection or write again", async () => {
    const s = setup()
    engineSelectionView.apply(APP_ID, PINNED)
    const launchA = addLaunch(s, PER_GAME_BOTTLE)
    await stopBridgeSession(s.handle)
    const opsAfterStop = s.engineOps.length
    expect(opsAfterStop).toBe(2)

    // Launch B registers its own selection; launch A's wine promise then settles and ends its session again.
    engineSelectionView.apply(APP_ID, PINNED)
    await launchA.endSession()

    expect(engineSelectionView.get(APP_ID)).toEqual(PINNED)
    expect(s.engineOps).toHaveLength(opsAfterStop)
  })

  it('a per-game stop that answers absent still ends the session', async () => {
    const s = setup({ bottleOnDisk: false })
    engineSelectionView.apply(APP_ID, PINNED)
    addLaunch(s, PER_GAME_BOTTLE)

    await expect(stopBridgeSession(s.handle)).resolves.toBe(true)

    expect(s.callLog).not.toContain('kill')
    expect(engineSelectionView.get(APP_ID)).toBeUndefined()
    expect(s.engineOps).toHaveLength(2)
  })

  it('a refused per-game stop keeps the selection and the ledger entry: the game still runs on that engine', async () => {
    const s = setup({ protectedBottle: PER_GAME_BOTTLE })
    engineSelectionView.apply(APP_ID, PINNED)
    addLaunch(s, PER_GAME_BOTTLE)

    await expect(stopBridgeSession(s.handle)).resolves.toBe(true)

    expect(s.stopHelper).toHaveBeenCalledTimes(1)
    expect(s.stopBottleProcessMonitor).toHaveBeenCalledTimes(1)
    expect(s.callLog).not.toContain('kill')
    expect(s.engineOps).toEqual([])
    expect(engineSelectionView.get(APP_ID)).toEqual(PINNED)
  })

  it('a shared-bottle record is not killed and its session is not ended', async () => {
    const s = setup()
    engineSelectionView.apply(APP_ID, PINNED)
    addLaunch(s, SHARED_BOTTLE)

    await expect(stopBridgeSession(s.handle)).resolves.toBe(true)

    expect(s.callLog).not.toContain('kill')
    expect(s.stopHelper).toHaveBeenCalledTimes(1)
    expect(s.stopBottleProcessMonitor).toHaveBeenCalledTimes(1)
    expect(s.engineOps).toEqual([])
    expect(engineSelectionView.get(APP_ID)).toEqual(PINNED)
  })

  it('a record without endSession stops without throwing', async () => {
    const s = setup()
    s.records.set(APP_ID, { bottle: PER_GAME_BOTTLE })

    await expect(stopBridgeSession(s.handle)).resolves.toBe(true)

    expect(s.engineOps).toEqual([])
  })
})

describe('onBridgeLaunchDeadline ends the launch engine session (quick 261211-9uv)', () => {
  afterEach(() => jest.restoreAllMocks())

  function deadlineOn(s: Setup, record: ReturnType<typeof addLaunch>) {
    const clearLaunchRecord = () => {
      s.callLog.push('clearLaunchRecord')
      s.records.delete(APP_ID)
    }
    return onBridgeLaunchDeadline(
      s.handle,
      clearLaunchRecord,
      undefined,
      record.endSession
    )
  }

  it('sends one selection clear and one ledger stop, after the monitor cancel, the kill and the record clear, and the warning still names the selection', async () => {
    const warn = jest
      .spyOn(logger, 'logWarning')
      .mockImplementation(() => undefined)
    const s = setup()
    engineSelectionView.apply(APP_ID, PINNED)
    const record = addLaunch(s, PER_GAME_BOTTLE)

    await deadlineOn(s, record)

    expect(s.engineOps).toEqual([
      [RUST_ENGINE_SELECTION_CLEAR, { key: APP_ID }],
      [
        RUST_ENGINE_LEDGER_MARK_STOPPED,
        { bottleName: PER_GAME_BOTTLE, key: APP_ID }
      ]
    ])
    const at = (name: string) => s.callLog.indexOf(name)
    expect(at('endSession')).toBeGreaterThan(at('monitor-cancel'))
    expect(at('kill')).toBeGreaterThan(-1)
    expect(at('endSession')).toBeGreaterThan(at('kill'))
    expect(at('endSession')).toBeGreaterThan(at('clearLaunchRecord'))
    const warning = String(warn.mock.calls[0]?.[0])
    expect(warning).toContain('launch deadline fired')
    expect(warning).toContain('engine=')
    expect(warning).not.toContain('engine=crossover')
  })

  it('a Stop of the same launch after the deadline sends no second engine op', async () => {
    const s = setup()
    engineSelectionView.apply(APP_ID, PINNED)
    const record = addLaunch(s, PER_GAME_BOTTLE)
    await deadlineOn(s, record)
    expect(s.engineOps).toHaveLength(2)

    // The same launch's record is back (a Stop racing the deadline), and its end already ran.
    s.records.set(APP_ID, record)
    await stopBridgeSession(s.handle)

    expect(s.engineOps).toHaveLength(2)
  })
})
