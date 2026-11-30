/**
 * Phase 81 D-01..D-04: the game page's pending-adoption read and its two actions. Driven through an
 * in-memory record store, a scripted runner for the Steam client process probe, a fake
 * requestRustInvoke, the real launch single-flight and a clock whose sleep advances time at once.
 * Only the status sender and i18next are spied.
 */
import { createTestSteamLibraryState } from 'backend/testUtils/steamLibrarySeed'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { initHeadless } from 'backend/logger'
import { createRustLaunchFlights } from 'backend/launchrust/flights'
import { createFakeLaunchFlightTransport } from 'backend/testUtils/fakeLaunchFlightTransport'
import type { Clock } from 'backend/process/types'
import { createScriptedRunner } from 'backend/testUtils/scriptedRunner'
import * as backendUtils from 'backend/utils'
import {
  RUST_INFO_RECENT_ADD,
  RUST_STEAM_WINDOW_RAISE,
  RUST_STEAMPOLL_ADOPTION_UNWATCH,
  RUST_STEAMPOLL_NEXT_NOTICE_SEQ,
  RUST_STEAMPOLL_READ_RUNNING_APP_ID,
  RUST_STEAMPOLL_STATUS
} from 'common/types/sidecarTransport'
import {
  type AdoptionPushDeps,
  answerSteamAdoptionOpenSteam,
  answerSteamAdoptionRestartNow,
  answerSteamAdoptionStatus,
  getSteamAdoptionStatus,
  noteAdoptionSignedIn,
  openSteamForAdoption,
  pushSteamAdoptionStatus,
  restartSteamNowForAdoption
} from '../adoptionStatus'
import { dispatchSteamLaunch } from '../launchDispatch'
import { MAC_STEAM_OFFLINE_OWED_FILE } from '../macSteamClient'
import { STEAM_RESTART_FLIGHT_VALUE } from '../restartFlightValue'
import type SteamGame from '../games'
import type { PendingAdoptionRecord } from '../macSteamAdoption'

beforeAll(() => initHeadless())

const APP_ID = '112100'

function record(): PendingAdoptionRecord {
  return {
    steamPid: 100,
    manifestPath: '/steam/steamapps/appmanifest_112100.acf',
    baseline: { mtimeMs: 1000, content: '"AppState" {}' },
    recordedAt: 1_700_000_000_000
  }
}

function depsWith(entries: Array<[string, unknown]>) {
  const store = new Map<string, unknown>(entries)
  return {
    sendFrontendMessage: jest.fn(),
    steamInstallRuntime: {
      adoption: { pushSeq: { last: 0 }, signedIn: new Map() }
    },
    stores: {
      steam: {
        steamPendingAdoptionStore: {
          get: (k: string) => store.get(k),
          set: (k: string, v: unknown) => store.set(k, v),
          delete: (k: string) => store.delete(k)
        }
      }
    }
  } as unknown as AdoptionPushDeps
}

describe('getSteamAdoptionStatus (D-01)', () => {
  test('a stored valid record is pending, signed-in unknown', () => {
    expect(
      getSteamAdoptionStatus(depsWith([[APP_ID, record()]]), APP_ID)
    ).toEqual({ pending: true, steamSignedIn: null })
  })

  test('no record is not pending', () => {
    expect(getSteamAdoptionStatus(depsWith([]), APP_ID)).toEqual({
      pending: false,
      steamSignedIn: null
    })
  })

  test('a malformed stored value is not pending', () => {
    expect(
      getSteamAdoptionStatus(depsWith([[APP_ID, { steamPid: 'x' }]]), APP_ID)
    ).toEqual({ pending: false, steamSignedIn: null })
  })

  test('only the asked appId counts', () => {
    expect(
      getSteamAdoptionStatus(depsWith([['999', record()]]), APP_ID).pending
    ).toBe(false)
  })
})

describe('the signed-in cache and the page push (D-03, D-07)', () => {
  const pushesOf = (deps: ReturnType<typeof depsWith>) =>
    (deps.sendFrontendMessage as jest.Mock).mock.calls

  test('getSteamAdoptionStatus reads the cached signed-in reading, null when none', () => {
    const deps = depsWith([[APP_ID, record()]])
    expect(getSteamAdoptionStatus(deps, APP_ID).steamSignedIn).toBeNull()
    deps.steamInstallRuntime.adoption.signedIn.set(APP_ID, false)
    expect(getSteamAdoptionStatus(deps, APP_ID).steamSignedIn).toBe(false)
    deps.steamInstallRuntime.adoption.signedIn.set(APP_ID, null)
    expect(getSteamAdoptionStatus(deps, APP_ID).steamSignedIn).toBeNull()
  })

  test('pushSteamAdoptionStatus sends one steamAdoptionStatusChanged with the stored state and a strictly increasing seq', () => {
    const deps = depsWith([[APP_ID, record()]])
    pushSteamAdoptionStatus(deps, APP_ID)
    pushSteamAdoptionStatus(deps, APP_ID)
    expect(pushesOf(deps)).toEqual([
      [
        'steamAdoptionStatusChanged',
        { appName: APP_ID, pending: true, steamSignedIn: null, seq: 1 }
      ],
      [
        'steamAdoptionStatusChanged',
        { appName: APP_ID, pending: true, steamSignedIn: null, seq: 2 }
      ]
    ])
  })

  test('the push carries only appName, two status fields and a seq (T-81-29)', () => {
    const deps = depsWith([[APP_ID, record()]])
    pushSteamAdoptionStatus(deps, APP_ID)
    const payload = pushesOf(deps)[0][1] as Record<string, unknown>
    expect(Object.keys(payload).sort()).toEqual([
      'appName',
      'pending',
      'seq',
      'steamSignedIn'
    ])
  })

  test('pushSteamAdoptionStatus never throws when the push fails', () => {
    const deps = depsWith([[APP_ID, record()]])
    ;(deps.sendFrontendMessage as jest.Mock).mockImplementation(() => {
      throw new Error('transport down')
    })
    expect(() => pushSteamAdoptionStatus(deps, APP_ID)).not.toThrow()
  })

  test('noteAdoptionSignedIn stores the reading and pushes once', () => {
    const deps = depsWith([[APP_ID, record()]])
    noteAdoptionSignedIn(deps, APP_ID, false)
    expect(deps.steamInstallRuntime.adoption.signedIn.get(APP_ID)).toBe(false)
    expect(pushesOf(deps)).toEqual([
      [
        'steamAdoptionStatusChanged',
        { appName: APP_ID, pending: true, steamSignedIn: false, seq: 1 }
      ]
    ])
    noteAdoptionSignedIn(deps, APP_ID, true)
    expect(pushesOf(deps)).toHaveLength(2)
    expect(pushesOf(deps)[1][1]).toMatchObject({
      steamSignedIn: true,
      seq: 2
    })
  })

  test('answerSteamAdoptionStatus includes the cached reading', () => {
    const deps = depsWith([[APP_ID, record()]])
    deps.steamInstallRuntime.adoption.signedIn.set(APP_ID, false)
    expect(answerSteamAdoptionStatus(deps, APP_ID)).toEqual({
      pending: true,
      steamSignedIn: false
    })
  })
})

describe('answerSteamAdoptionStatus (T-81-27)', () => {
  const none = { pending: false, steamSignedIn: null }

  test.each([['abc'], ['12345678901'], [''], [570], [null], [undefined]])(
    'rejects %p with "not pending" and never throws',
    (bad) => {
      expect(
        answerSteamAdoptionStatus(depsWith([[APP_ID, record()]]), bad)
      ).toEqual(none)
    }
  )

  test('a valid appId answers the status', () => {
    expect(
      answerSteamAdoptionStatus(depsWith([[APP_ID, record()]]), APP_ID)
    ).toEqual({ pending: true, steamSignedIn: null })
  })

  test('a store that throws answers "not pending"', () => {
    const deps = {
      stores: {
        steam: {
          steamPendingAdoptionStore: {
            get: () => {
              throw new Error('boom')
            }
          }
        }
      }
    } as unknown as Parameters<typeof getSteamAdoptionStatus>[0]
    expect(answerSteamAdoptionStatus(deps, APP_ID)).toEqual(none)
  })
})

// --- D-02 / D-03: the two actions ------------------------------------------------------------

let sendGameStatusUpdate: jest.SpyInstance
let dir: string
beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'adoption-status-'))
  sendGameStatusUpdate = jest
    .spyOn(backendUtils, 'sendGameStatusUpdate')
    .mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
  rmSync(dir, { recursive: true, force: true })
})

const pgrepGone = { cmd: 'pgrep', argv: ['-x', 'steam'], result: { code: 1 } }
const pgrepRunning = {
  cmd: 'pgrep',
  argv: ['-x', 'steam'],
  result: { code: 0, stdout: '100\n' }
}

/** A clock whose sleeps resolve at once and move time forward, so the 30 s wait is instant. */
function instantClock(): Clock {
  let now = 0
  return {
    now: () => now,
    setTimeout: (fn: () => void, ms: number) => {
      now += ms
      queueMicrotask(fn)
      return { id: 1 }
    }
  } as unknown as Clock
}

interface Harness {
  game: SteamGame
  store: Map<string, unknown>
  openExternal: jest.Mock
  rust: Array<{ channel: string; args: unknown[] }>
  sendFrontendMessage: jest.Mock
  flights: ReturnType<typeof createRustLaunchFlights>
  /** Hold the running-app read until released, to keep the restart in flight. */
  hold: { release: () => void } | null
  macSteam: {
    isSteamRunning: jest.Mock
    openUrlDetached: jest.Mock
  }
}

function harness(
  options: {
    withRecord?: boolean
    script?: Parameters<typeof createScriptedRunner>[0]
    runningAppId?: number
    relaunchFails?: boolean
    holdRestart?: boolean
    // appId -> bottle of a bridged session GameLib launched (quick 261119-se9).
    bridgeLaunched?: Record<string, string>
    /** What Rust's steampoll_status lists as active install polls (default: none). */
    installPolls?: Array<{
      appId: string
      delegatedToSteamClient: boolean
      awaitingUpdate: boolean
    }>
    /** steampoll_status rejects. */
    pollStatusFails?: boolean
  } = {}
): Harness {
  const store = new Map<string, unknown>()
  if (options.withRecord !== false) store.set(APP_ID, record())
  const rust: Harness['rust'] = []
  // The single flight is Rust's table (88.3-18): the glue over a fake of it, one per harness, as one per boot.
  const flightTable = createFakeLaunchFlightTransport()
  const flights = createRustLaunchFlights({ transport: () => flightTable.deps })
  let release: () => void = () => undefined
  const gate = options.holdRestart
    ? new Promise<void>((resolve) => {
        release = resolve
      })
    : null
  const openExternal = jest.fn((url: string) =>
    options.relaunchFails && url === 'steam://open/main'
      ? Promise.reject(new Error('no handler'))
      : Promise.resolve(undefined)
  )
  const sendFrontendMessage = jest.fn()
  const macSteam = {
    isSteamRunning: jest.fn().mockResolvedValue(false),
    openUrlDetached: jest.fn()
  }
  const deps = {
    stores: {
      steam: {
        steamPendingAdoptionStore: {
          get: (k: string) => store.get(k),
          set: (k: string, v: unknown) => store.set(k, v),
          delete: (k: string) => store.delete(k),
          entries: () => [...store.entries()]
        }
      }
    },
    config: { getSettings: () => ({}) },
    requestRustInvoke: async (channel: string, args: unknown[]) => {
      rust.push({ channel, args })
      if (channel === RUST_STEAMPOLL_NEXT_NOTICE_SEQ) return 7
      if (channel === RUST_STEAMPOLL_STATUS) {
        if (options.pollStatusFails) throw new Error('steampoll down')
        return { installs: options.installPolls ?? [], uninstalls: [] }
      }
      if (channel === RUST_STEAMPOLL_READ_RUNNING_APP_ID) {
        if (gate) await gate
        return options.runningAppId ?? 0
      }
      return true
    },
    runner: createScriptedRunner(options.script ?? [pgrepGone]),
    openExternal: { openExternal },
    clock: instantClock(),
    paths: { appFolder: dir, userHome: dir },
    steamProcesses: {
      macSteam
    },
    sendFrontendMessage,
    appRuntime: { launchFlights: flights },
    steamSession: {
      libraryState: createTestSteamLibraryState([
        [APP_ID, { title: 'Dota 2' }]
      ]),
      gameSession: {
        bridgeLaunchBottles: new Map<string, { bottle: string }>(
          Object.entries(options.bridgeLaunched ?? {}).map(([id, bottle]) => [
            id,
            { bottle }
          ])
        ),
        bridgeLaunchesInFlight: new Map<string, Promise<boolean>>()
      }
    },
    steamInstallRuntime: {
      noticeSeq: { last: 0 },
      adoption: { pushSeq: { last: 0 }, signedIn: new Map() }
    }
  }
  const game = { deps, appId: APP_ID } as unknown as SteamGame
  return {
    game,
    store,
    openExternal,
    rust,
    sendFrontendMessage,
    flights,
    hold: gate ? { release } : null,
    macSteam
  }
}

/**
 * The Play's side of the same boot: the dispatch deps over the same flight table as the restart, with
 * a game whose launch is `launch`. The recent-game write goes through the harness game's own
 * `requestRustInvoke`, so it lands in `h.rust`.
 */
function playDeps(
  h: Harness,
  launch: jest.Mock
): Parameters<typeof dispatchSteamLaunch>[0] {
  return {
    libraryManagers: {
      steam: {
        getGame: () => ({
          launch,
          getSettings: jest.fn().mockResolvedValue({}),
          getGameInfo: () => ({
            app_name: APP_ID,
            title: 'Dota 2',
            runner: 'steam'
          })
        })
      }
    },
    notifications: { show: jest.fn() },
    sendFrontendMessage: h.sendFrontendMessage,
    requestRustInvoke: h.game.deps.requestRustInvoke,
    stores: {},
    appRuntime: { launchFlights: h.flights }
  } as unknown as Parameters<typeof dispatchSteamLaunch>[0]
}

const notices = (h: Harness) =>
  h.sendFrontendMessage.mock.calls
    .filter((c) => c[0] === 'steamRequestNotice')
    .map((c) => c[1])
const unwatched = (h: Harness) =>
  h.rust.some((c) => c.channel === RUST_STEAMPOLL_ADOPTION_UNWATCH)
const rungameidOpened = (h: Harness) =>
  h.openExternal.mock.calls.some(([url]) => String(url).includes('rungameid'))

describe('restartSteamNowForAdoption (D-02)', () => {
  test('no record and no GameLib install poll (not the 1026 edge): answers no-record and touches nothing', async () => {
    const h = harness({ withRecord: false })
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'no-record'
    )
    expect(h.openExternal).not.toHaveBeenCalled()
    expect(notices(h)).toEqual([])
    expect(sendGameStatusUpdate).not.toHaveBeenCalled()
  })

  test('quits Steam gracefully and relaunches Steam itself, never a game; only that clears the record', async () => {
    const h = harness()
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'relaunched'
    )
    expect(h.openExternal.mock.calls).toEqual([
      ['steam://exit', { activate: false }],
      ['steam://open/main']
    ])
    expect(rungameidOpened(h)).toBe(false)
    expect(h.store.has(APP_ID)).toBe(false)
    expect(unwatched(h)).toBe(true)
    expect(
      sendGameStatusUpdate.mock.calls.map(
        (c) => (c[1] as { status: string }).status
      )
    ).toEqual(['steam-starting', 'done'])
    expect(notices(h)).toEqual([])
  })

  test('a game running in Steam: the in-app notice without the launch action, record kept, Steam untouched', async () => {
    const h = harness({ runningAppId: 4000 })
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'game-running'
    )
    expect(h.openExternal).not.toHaveBeenCalled()
    expect(h.store.has(APP_ID)).toBe(true)
    expect(notices(h)).toEqual([
      {
        appId: APP_ID,
        title: 'Dota 2',
        kind: 'adopt-restart-game-running',
        launchWithoutSteam: false,
        seq: 7
      }
    ])
  })

  test('macOS: a running bridged game refuses Restart Steam now with the game-running notice (quick 261119-se9)', async () => {
    const h = harness({
      script: [{ cmd: '/usr/bin/pgrep', result: { code: 0, stdout: '100\n' } }],
      bridgeLaunched: { '206040': 'GameLibSteamBridge-206040' },
      runningAppId: 0
    })
    await expect(restartSteamNowForAdoption(h.game, 'darwin')).resolves.toBe(
      'game-running'
    )
    expect(h.openExternal).not.toHaveBeenCalled()
    expect(
      h.game.deps.steamProcesses.macSteam.openUrlDetached
    ).not.toHaveBeenCalled()
    expect(h.store.has(APP_ID)).toBe(true)
    expect(notices(h)).toEqual([
      {
        appId: APP_ID,
        title: 'Dota 2',
        kind: 'adopt-restart-game-running',
        launchWithoutSteam: false,
        seq: 7
      }
    ])
  })

  test('Steam never quits within 30 s: quit-timeout notice, only steam://exit fired, record kept', async () => {
    const h = harness({ script: [{ ...pgrepRunning, repeat: true }] })
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'quit-timeout'
    )
    expect(h.openExternal.mock.calls).toEqual([
      ['steam://exit', { activate: false }]
    ])
    expect(h.store.has(APP_ID)).toBe(true)
    expect(notices(h)).toEqual([
      expect.objectContaining({
        kind: 'adopt-restart-quit-timeout',
        launchWithoutSteam: false
      })
    ])
  })

  test('macOS with a go-offline wrap owed: steam-busy notice, Steam untouched', async () => {
    writeFileSync(join(dir, MAC_STEAM_OFFLINE_OWED_FILE), '{}')
    const h = harness()
    await expect(restartSteamNowForAdoption(h.game, 'darwin')).resolves.toBe(
      'steam-busy'
    )
    expect(h.openExternal).not.toHaveBeenCalled()
    expect(h.store.has(APP_ID)).toBe(true)
    expect(notices(h)).toEqual([
      expect.objectContaining({ kind: 'adopt-restart-busy' })
    ])
  })

  test('a throwing relaunch answers error and keeps the record', async () => {
    const h = harness({ relaunchFails: true })
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'error'
    )
    expect(h.store.has(APP_ID)).toBe(true)
  })

  test('a second click and a Play pressed meanwhile join the flight: in-progress, one restart, no recent game (T-81-28)', async () => {
    const h = harness({ holdRestart: true })
    const first = restartSteamNowForAdoption(h.game, 'linux')
    await Promise.resolve()
    const second = restartSteamNowForAdoption(h.game, 'linux')
    // Play shares the same key; its own launch body must never run while the restart is in flight.
    const play = jest.fn().mockResolvedValue(true)
    const onJoin = jest.fn()
    const playResult = h.flights.singleFlightLaunch(
      'steam',
      APP_ID,
      onJoin,
      play
    )
    h.hold?.release()
    await expect(second).resolves.toBe('in-progress')
    await expect(first).resolves.toBe('relaunched')
    // The restart settles its own value, never a launch's boolean, and a raw joiner runs no body and
    // records no recent game (quick 261128-dtg).
    await expect(playResult).resolves.toEqual(STEAM_RESTART_FLIGHT_VALUE)
    expect(play).not.toHaveBeenCalled()
    expect(onJoin).toHaveBeenCalledTimes(1)
    expect(
      h.openExternal.mock.calls.filter(([u]) => u === 'steam://exit')
    ).toHaveLength(1)
  })

  test.each([
    [true, 1],
    [false, 0]
  ])(
    'a Play pressed during the restart waits it out, then runs its own launch and answers its own result (launch %p, %p recent-game writes; quick 261128-dtg)',
    async (launched, recentWrites) => {
      const h = harness({ holdRestart: true })
      const launch = jest.fn().mockResolvedValue(launched)
      const first = restartSteamNowForAdoption(h.game, 'linux')
      await Promise.resolve()
      const play = dispatchSteamLaunch(playDeps(h, launch), APP_ID)
      await new Promise(setImmediate)
      // T-81-28: the Play's own launch never runs while the restart is in flight.
      expect(launch).not.toHaveBeenCalled()
      h.hold?.release()
      await expect(first).resolves.toBe('relaunched')
      await expect(play).resolves.toBe(launched)
      expect(launch).toHaveBeenCalledTimes(1)
      const openMain = h.openExternal.mock.calls.findIndex(
        ([u]) => u === 'steam://open/main'
      )
      expect(openMain).toBeGreaterThanOrEqual(0)
      expect(launch.mock.invocationCallOrder[0] ?? 0).toBeGreaterThan(
        h.openExternal.mock.invocationCallOrder[openMain] ?? Infinity
      )
      expect(
        h.openExternal.mock.calls.filter(([u]) => u === 'steam://exit')
      ).toHaveLength(1)
      expect(h.store.has(APP_ID)).toBe(false)
      const writes = h.rust.filter((c) => c.channel === RUST_INFO_RECENT_ADD)
      expect(writes).toHaveLength(recentWrites)
      if (recentWrites === 1) {
        expect(writes[0]?.args).toEqual([
          { appName: APP_ID, title: 'Dota 2', runner: 'steam' }
        ])
      }
    }
  )

  test('a restart whose relaunch throws still settles the restart value: a Play pressed meanwhile runs its own launch (quick 261128-dtg)', async () => {
    const h = harness({ holdRestart: true, relaunchFails: true })
    const launch = jest.fn().mockResolvedValue(true)
    const first = restartSteamNowForAdoption(h.game, 'linux')
    await Promise.resolve()
    const play = dispatchSteamLaunch(playDeps(h, launch), APP_ID)
    h.hold?.release()
    await expect(first).resolves.toBe('error')
    expect(h.store.has(APP_ID)).toBe(true)
    await expect(play).resolves.toBe(true)
    expect(launch).toHaveBeenCalledTimes(1)
  })
})

describe('Restart Steam now at the GameLib 1026 edge, no pending record (D-02, Phase 81 Gap 2)', () => {
  const gamelibPoll = [
    { appId: APP_ID, delegatedToSteamClient: false, awaitingUpdate: false }
  ]
  const edge = (
    options: Omit<
      Parameters<typeof harness>[0],
      'withRecord' | 'installPolls'
    > = {}
  ) => harness({ ...options, withRecord: false, installPolls: gamelibPoll })
  const pollStatusCalls = (h: Harness) =>
    h.rust.filter((c) => c.channel === RUST_STEAMPOLL_STATUS)
  const touchedNothingElse = (h: Harness) => {
    expect(h.store.has(APP_ID)).toBe(false)
    expect(unwatched(h)).toBe(false)
    expect(sendGameStatusUpdate).not.toHaveBeenCalled()
    expect(rungameidOpened(h)).toBe(false)
  }
  const gameRunningNotice = {
    appId: APP_ID,
    title: 'Dota 2',
    kind: 'adopt-restart-game-running',
    launchWithoutSteam: false,
    seq: 7
  }

  test('Steam not running: starts Steam with steam://open/main alone and answers relaunched', async () => {
    const h = edge()
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'relaunched'
    )
    expect(h.openExternal.mock.calls).toEqual([['steam://open/main']])
    touchedNothingElse(h)
    expect(notices(h)).toEqual([])
  })

  test('the handler body reaches the same restart end to end', async () => {
    const h = edge()
    await expect(
      answerSteamAdoptionRestartNow(() => h.game, APP_ID)
    ).resolves.toBe('relaunched')
    expect(h.openExternal.mock.calls).toEqual([['steam://open/main']])
  })

  test('with a record the poll status is never read and the restart is unchanged', async () => {
    const h = harness({ installPolls: gamelibPoll })
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'relaunched'
    )
    expect(h.openExternal.mock.calls).toEqual([
      ['steam://exit', { activate: false }],
      ['steam://open/main']
    ])
    expect(pollStatusCalls(h)).toEqual([])
  })

  test('Steam running (linux): the graceful restart, never a game, no status emits', async () => {
    const h = edge({ script: [pgrepRunning, pgrepGone] })
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'relaunched'
    )
    expect(h.openExternal.mock.calls).toEqual([
      ['steam://exit', { activate: false }],
      ['steam://open/main']
    ])
    touchedNothingElse(h)
  })

  test('Steam running (darwin): exits through the detached opener, then starts Steam', async () => {
    const h = edge()
    h.macSteam.isSteamRunning
      .mockResolvedValueOnce(true)
      .mockResolvedValue(false)
    await expect(restartSteamNowForAdoption(h.game, 'darwin')).resolves.toBe(
      'relaunched'
    )
    expect(h.macSteam.openUrlDetached).toHaveBeenCalledWith('steam://exit')
    expect(h.openExternal.mock.calls).toEqual([['steam://open/main']])
    touchedNothingElse(h)
  })

  test('Steam not running (darwin): starts Steam, no steam://exit', async () => {
    const h = edge()
    await expect(restartSteamNowForAdoption(h.game, 'darwin')).resolves.toBe(
      'relaunched'
    )
    expect(h.macSteam.openUrlDetached).not.toHaveBeenCalled()
    expect(h.openExternal.mock.calls).toEqual([['steam://open/main']])
  })

  test('a game running in Steam, Steam running: game-running notice, Steam untouched', async () => {
    const h = edge({ runningAppId: 4000, script: [pgrepRunning] })
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'game-running'
    )
    expect(h.openExternal).not.toHaveBeenCalled()
    expect(notices(h)).toEqual([gameRunningNotice])
    touchedNothingElse(h)
  })

  test('a game running in Steam, Steam not running: game-running notice, Steam not started', async () => {
    const h = edge({ runningAppId: 4000 })
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'game-running'
    )
    expect(h.openExternal).not.toHaveBeenCalled()
    expect(notices(h)).toEqual([gameRunningNotice])
  })

  test.each([
    ['Steam running', true],
    ['Steam not running', false]
  ])(
    'macOS with a go-offline wrap owed, %s: steam-busy notice, Steam untouched',
    async (_label, steamRunning) => {
      writeFileSync(join(dir, MAC_STEAM_OFFLINE_OWED_FILE), '{}')
      const h = edge()
      h.macSteam.isSteamRunning.mockResolvedValueOnce(steamRunning)
      await expect(restartSteamNowForAdoption(h.game, 'darwin')).resolves.toBe(
        'steam-busy'
      )
      expect(h.openExternal).not.toHaveBeenCalled()
      expect(h.macSteam.openUrlDetached).not.toHaveBeenCalled()
      expect(notices(h)).toEqual([
        expect.objectContaining({
          kind: 'adopt-restart-busy',
          launchWithoutSteam: false
        })
      ])
    }
  )

  test('Steam never quits: quit-timeout notice, only steam://exit fired', async () => {
    const h = edge({ script: [{ ...pgrepRunning, repeat: true }] })
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'quit-timeout'
    )
    expect(h.openExternal.mock.calls).toEqual([
      ['steam://exit', { activate: false }]
    ])
    expect(notices(h)).toEqual([
      expect.objectContaining({
        kind: 'adopt-restart-quit-timeout',
        launchWithoutSteam: false
      })
    ])
  })

  test.each([
    [
      'a poll for another appId',
      {
        installPolls: [
          { appId: '999', delegatedToSteamClient: false, awaitingUpdate: false }
        ]
      }
    ],
    [
      'a delegated poll',
      {
        installPolls: [
          { appId: APP_ID, delegatedToSteamClient: true, awaitingUpdate: false }
        ]
      }
    ],
    ['a rejected steampoll_status', { pollStatusFails: true }],
    ['a malformed steampoll_status answer', { malformed: true }]
  ])('fails closed on %s: no-record, nothing touched', async (_label, opts) => {
    const { malformed, ...harnessOptions } = opts as {
      malformed?: boolean
      installPolls?: NonNullable<Parameters<typeof harness>[0]>['installPolls']
      pollStatusFails?: boolean
    }
    const h = harness({ ...harnessOptions, withRecord: false })
    if (malformed) {
      const original = h.game.deps.requestRustInvoke
      h.game.deps.requestRustInvoke = ((channel: string, args: unknown[]) =>
        channel === RUST_STEAMPOLL_STATUS
          ? Promise.resolve(true)
          : original(channel as never, args as never)) as never
    }
    await expect(restartSteamNowForAdoption(h.game, 'linux')).resolves.toBe(
      'no-record'
    )
    expect(h.openExternal).not.toHaveBeenCalled()
    expect(notices(h)).toEqual([])
    expect(sendGameStatusUpdate).not.toHaveBeenCalled()
  })
})

describe('openSteamForAdoption (D-03)', () => {
  test('opens Steam forward: one argument, never activate:false', async () => {
    const h = harness()
    await openSteamForAdoption(h.game.deps)
    expect(h.openExternal).toHaveBeenCalledTimes(1)
    expect(h.openExternal).toHaveBeenCalledWith('steam://open/main')
  })

  const raised = (h: Harness) =>
    h.rust.filter((c) => c.channel === RUST_STEAM_WINDOW_RAISE)

  // Phase 81 live gate item 10 (e): a signed-out Windows Steam holds steam://open/main until login
  // finishes (no ExecCommandLine in its console_log for the presses), so the shell raises the
  // sign-in window itself.
  test('Windows: the shell raises Steam first, then the URL still goes out', async () => {
    const h = harness()
    const order: string[] = []
    const deps = h.game.deps
    const calls: unknown[][] = []
    deps.requestRustInvoke = ((channel: string, args: unknown[]) => {
      order.push(`rust:${channel}`)
      calls.push([channel, args])
      return Promise.resolve(true)
    }) as never
    h.openExternal.mockImplementation((url: string) => {
      order.push(`open:${url}`)
      return Promise.resolve(undefined)
    })
    await openSteamForAdoption(deps, 'win32')
    expect(calls).toEqual([[RUST_STEAM_WINDOW_RAISE, []]])
    expect(order).toEqual([
      `rust:${RUST_STEAM_WINDOW_RAISE}`,
      'open:steam://open/main'
    ])
  })

  test('Windows: a refused or failing raise never stops the open', async () => {
    const h = harness()
    const deps = h.game.deps
    deps.requestRustInvoke = jest
      .fn()
      .mockResolvedValueOnce(false)
      .mockRejectedValueOnce(new Error('shell gone')) as never
    await openSteamForAdoption(deps, 'win32')
    await expect(openSteamForAdoption(deps, 'win32')).resolves.toBeUndefined()
    expect(deps.requestRustInvoke).toHaveBeenCalledTimes(2)
    expect(h.openExternal).toHaveBeenCalledTimes(2)
    expect(h.openExternal).toHaveBeenLastCalledWith('steam://open/main')
  })

  test('darwin: no shell raise, the URL alone (unchanged)', async () => {
    const h = harness()
    await openSteamForAdoption(h.game.deps, 'darwin')
    expect(raised(h)).toHaveLength(0)
    expect(h.openExternal).toHaveBeenCalledTimes(1)
    expect(h.openExternal).toHaveBeenCalledWith('steam://open/main')
  })

  test('linux: the shell raises first, then the URL goes out', async () => {
    const h = harness()
    await openSteamForAdoption(h.game.deps, 'linux')
    expect(raised(h)).toHaveLength(1)
    expect(h.openExternal).toHaveBeenCalledTimes(1)
    expect(h.openExternal).toHaveBeenCalledWith('steam://open/main')
  })
})

describe('the action handler bodies reject a bad appId before doing anything (T-81-27)', () => {
  test.each([['abc'], ['12345678901'], [''], [112100], [null], [undefined]])(
    '%p',
    async (bad) => {
      const h = harness()
      const getGame = jest.fn(() => h.game)
      await expect(answerSteamAdoptionRestartNow(getGame, bad)).resolves.toBe(
        'error'
      )
      await expect(
        answerSteamAdoptionOpenSteam(getGame, bad)
      ).resolves.toBeUndefined()
      expect(getGame).not.toHaveBeenCalled()
      expect(h.openExternal).not.toHaveBeenCalled()
    }
  )

  test('a valid appId reaches the game; a throwing lookup answers error and never rejects', async () => {
    const h = harness()
    await expect(
      answerSteamAdoptionRestartNow(() => h.game, APP_ID)
    ).resolves.toBe('relaunched')
    const boom = () => {
      throw new Error('no such game')
    }
    await expect(answerSteamAdoptionRestartNow(boom, APP_ID)).resolves.toBe(
      'error'
    )
    await expect(
      answerSteamAdoptionOpenSteam(boom, APP_ID)
    ).resolves.toBeUndefined()
  })

  test('Open Steam through the handler body opens steam://open/main', async () => {
    const h = harness()
    await answerSteamAdoptionOpenSteam(() => h.game, APP_ID)
    expect(h.openExternal).toHaveBeenCalledWith('steam://open/main')
  })
})
