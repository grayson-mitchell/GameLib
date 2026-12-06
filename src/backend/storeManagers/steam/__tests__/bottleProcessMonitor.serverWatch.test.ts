/**
 * The dead-wineserver watch of the bottle process monitor (debug headless-exe-dead-wineserver). A bridged game whose
 * bottle's wineserver dies keeps its exe alive, so the monitor's match never empties. The monitor learns the server's
 * pid once the game is matched and then reads it off the `ps` listing every tick costs anyway; after
 * `SERVER_GONE_CONFIRM_TICKS` consecutive ticks with the pid absent AND a game process still matched it calls
 * `serverWatch.onServerGone` once. What it must never do is call it for "nothing known": a server it could not name,
 * a failed lookup, a failed `ps`, a game that is going away.
 */
import { join } from 'node:path'
import * as logger from 'backend/logger'
import * as environment from 'backend/constants/environment'
import * as runsForMe from 'backend/runsForMe'
import { getBottleDir } from 'backend/enginewine/twin'
import { createContainedHomeAppPaths } from 'backend/testUtils/testAppPaths'
import { createGlobalTimerClock } from 'backend/testUtils/globalTimerClock'
import { createScriptedRunner } from 'backend/testUtils/scriptedRunner'
import {
  createBottleProcessMonitors,
  SERVER_GONE_CONFIRM_TICKS,
  type BottleProcessMonitors,
  type SessionServerWatch
} from '../bottleProcessMonitor'

const sendFrontendMessage = jest.fn()

const mockedSpawnAsync = jest.fn()
let mockedLogInfo: jest.SpyInstance
let mockedLogWarning: jest.SpyInstance
const spawnDeps = {
  sendFrontendMessage,
  windowRaiser: { raise: jest.fn().mockResolvedValue(undefined) },
  spawnAsync: mockedSpawnAsync,
  runner: createScriptedRunner([]),
  stores: { runsForMe: {} } as never
}

const APP = '1297900'
const TICK_MS = 1500
const paths = createContainedHomeAppPaths()
const bottleDir = getBottleDir(paths, `GameLibSteamBridge-${APP}`)
const installPath = join(
  bottleDir,
  'drive_c',
  'Program Files (x86)',
  'Steam',
  'steamapps',
  'common',
  'Gothic 1 Remake'
)
const GAME_PID = '37083'
const SERVER_PID = '37060'
const gameLine = `  ${GAME_PID} C:\\Program Files (x86)\\Steam\\steamapps\\common\\Gothic 1 Remake\\G1R\\Binaries\\Win64\\G1R-Win64-Shipping.exe`
const serverLine = `  ${SERVER_PID} /Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineserver`
const unrelatedLine = '   100 /Applications/Safari.app/Contents/MacOS/Safari'

/** The `ps` text of a tick: the game running, with or without the server. */
const listing = (opts: { server: boolean; game?: boolean }): string =>
  [
    unrelatedLine,
    ...(opts.server ? [serverLine] : []),
    ...(opts.game === false ? [] : [gameLine])
  ].join('\n')

const flushMicrotasks = async (times = 10) => {
  for (let i = 0; i < times; i++) await Promise.resolve()
}

const tick = async (times = 1) => {
  for (let i = 0; i < times; i++) {
    await jest.advanceTimersByTimeAsync(TICK_MS)
    await flushMicrotasks()
  }
}

/** The listing every following tick returns (the last `mockResolvedValue` wins). */
const psShows = (opts: { server: boolean; game?: boolean }) =>
  mockedSpawnAsync.mockResolvedValue({
    code: 0,
    stdout: listing(opts),
    stderr: ''
  })

function makeWatch(
  findServerPid: SessionServerWatch['findServerPid'] = () =>
    Promise.resolve(SERVER_PID)
): {
  watch: SessionServerWatch
  find: jest.Mock
  gone: jest.Mock
} {
  const find = jest.fn(findServerPid)
  const gone = jest.fn()
  return {
    watch: { findServerPid: find, onServerGone: gone },
    find,
    gone
  }
}

let monitors: BottleProcessMonitors
const start = (
  watch: SessionServerWatch | undefined,
  extra: { onStopped?: jest.Mock } = {}
) =>
  monitors.startBottleProcessMonitor(spawnDeps, {
    appId: APP,
    installPath,
    bottleDir,
    kind: 'bridge',
    serverWatch: watch,
    ...extra
  })

describe('bottleProcessMonitor serverWatch', () => {
  beforeEach(() => {
    monitors = createBottleProcessMonitors({ clock: createGlobalTimerClock() })
    mockedSpawnAsync.mockReset()
    mockedLogInfo = jest
      .spyOn(logger, 'logInfo')
      .mockImplementation(() => undefined)
    mockedLogWarning = jest
      .spyOn(logger, 'logWarning')
      .mockImplementation(() => undefined)
    jest.spyOn(logger, 'logError').mockImplementation(() => undefined)
    jest
      .spyOn(runsForMe, 'recordPlaySession')
      .mockImplementation(() => Promise.resolve())
    jest.replaceProperty(environment, 'isMac', true)
    jest.replaceProperty(environment, 'isWindows', false)
    jest.replaceProperty(environment, 'isLinux', false)
    sendFrontendMessage.mockReset()
    jest.useFakeTimers()
  })

  afterEach(() => {
    monitors.stopAllBottleProcessMonitors()
    jest.useRealTimers()
    jest.restoreAllMocks()
  })

  it('learns the server on the tick of the first match, then calls onServerGone once after the confirm ticks', async () => {
    const { watch, find, gone } = makeWatch()
    psShows({ server: true })
    start(watch)

    await tick() // first match: the lookup starts
    expect(find).toHaveBeenCalledTimes(1)
    // the one line that tells a log reader the watch is armed, and on which pid
    expect(
      mockedLogInfo.mock.calls.filter((c) =>
        String(c[0]).includes(
          `watching the bottle's wineserver (pid ${SERVER_PID})`
        )
      )
    ).toHaveLength(1)

    await tick(3) // server listed: nothing is counted
    expect(gone).not.toHaveBeenCalled()

    // The wineserver is killed; the game exe stays (state R) and keeps matching.
    psShows({ server: false })
    await tick(SERVER_GONE_CONFIRM_TICKS - 1)
    expect(gone).not.toHaveBeenCalled()

    await tick()
    expect(gone).toHaveBeenCalledTimes(1)
    expect(gone).toHaveBeenCalledWith(SERVER_PID)

    // Once per monitor, however long the game stays headless.
    await tick(10)
    expect(gone).toHaveBeenCalledTimes(1)
    expect(find).toHaveBeenCalledTimes(1)
  })

  it('needs consecutive ticks: a pid that comes back resets the count', async () => {
    const { watch, gone } = makeWatch()
    psShows({ server: true })
    start(watch)
    await tick(2)

    psShows({ server: false })
    await tick(SERVER_GONE_CONFIRM_TICKS - 1)
    psShows({ server: true }) // one tick where the pid is listed again
    await tick()
    psShows({ server: false })
    await tick(SERVER_GONE_CONFIRM_TICKS - 1)
    expect(gone).not.toHaveBeenCalled()

    await tick()
    expect(gone).toHaveBeenCalledTimes(1)
  })

  it('confirms across more than the ~3 s the probe, stop and relaunch windows last', () => {
    expect(SERVER_GONE_CONFIRM_TICKS * TICK_MS).toBeGreaterThan(3_000 * 1.5)
  })

  it('never calls onServerGone when the game is gone too: that is the normal exit, not a dead server', async () => {
    const { watch, gone } = makeWatch()
    const onStopped = jest.fn()
    psShows({ server: true })
    start(watch, { onStopped })
    await tick(3)

    // The game exits and the server goes with it (the common order).
    psShows({ server: false, game: false })
    await tick(SERVER_GONE_CONFIRM_TICKS + 3)
    expect(onStopped).toHaveBeenCalledWith('game-gone')
    expect(gone).not.toHaveBeenCalled()
  })

  it('does not count a tick whose game match is empty, even with the server already missing', async () => {
    const { watch, gone } = makeWatch()
    psShows({ server: true })
    start(watch)
    await tick(2)

    // Server missing for SERVER_GONE_CONFIRM_TICKS - 1 ticks, then the game ends: the monitor stops first.
    psShows({ server: false })
    await tick(SERVER_GONE_CONFIRM_TICKS - 1)
    psShows({ server: false, game: false })
    await tick(3)
    expect(gone).not.toHaveBeenCalled()
  })

  it('never declares a server gone that it could not name: a lookup that answers nothing is only retried', async () => {
    const { watch, find, gone } = makeWatch(() => Promise.resolve(undefined))
    psShows({ server: false })
    start(watch)
    await tick(12)
    expect(gone).not.toHaveBeenCalled()
    // asked on the first tick and then every few ticks, not every tick
    expect(find.mock.calls.length).toBeGreaterThanOrEqual(2)
    expect(find.mock.calls.length).toBeLessThan(12)
  })

  it('gives the lookup up after a bounded number of answers that named no server, and says so once', async () => {
    const { watch, find, gone } = makeWatch(() => Promise.resolve(undefined))
    psShows({ server: false })
    start(watch)
    await tick(80)
    expect(gone).not.toHaveBeenCalled()
    const asked = find.mock.calls.length
    expect(asked).toBeGreaterThan(5)
    await tick(30)
    expect(find).toHaveBeenCalledTimes(asked)
    const lines = mockedLogInfo.mock.calls.filter((c) =>
      JSON.stringify(c).includes('could not identify the bottle')
    )
    expect(lines).toHaveLength(1)
  })

  it('a lookup that rejects is a warning and a retry, never a dead server', async () => {
    const { watch, find, gone } = makeWatch(() =>
      Promise.reject(new Error('rust is busy'))
    )
    psShows({ server: false })
    start(watch)
    await tick(10)
    expect(find.mock.calls.length).toBeGreaterThanOrEqual(2)
    expect(gone).not.toHaveBeenCalled()
    expect(
      mockedLogWarning.mock.calls.some((c) =>
        JSON.stringify(c).includes('wineserver lookup failed')
      )
    ).toBe(true)
  })

  it('holds one lookup at a time: a slow answer is not asked again', async () => {
    let answer: (pid: string | undefined) => void = () => undefined
    const { watch, find, gone } = makeWatch(
      () =>
        new Promise<string | undefined>((resolve) => {
          answer = resolve
        })
    )
    psShows({ server: true })
    start(watch)
    await tick(10)
    expect(find).toHaveBeenCalledTimes(1)

    // The answer arrives late; from then on the pid is known.
    answer(SERVER_PID)
    await flushMicrotasks()
    psShows({ server: false })
    await tick(SERVER_GONE_CONFIRM_TICKS)
    expect(find).toHaveBeenCalledTimes(1)
    expect(gone).toHaveBeenCalledWith(SERVER_PID)
  })

  it('ignores an answer that arrives after the monitor was stopped', async () => {
    let answer: (pid: string | undefined) => void = () => undefined
    const { watch, gone } = makeWatch(
      () =>
        new Promise<string | undefined>((resolve) => {
          answer = resolve
        })
    )
    psShows({ server: true })
    start(watch)
    await tick(2)
    monitors.stopBottleProcessMonitor(APP)

    answer(SERVER_PID)
    await flushMicrotasks()
    psShows({ server: false })
    await tick(SERVER_GONE_CONFIRM_TICKS + 2)
    expect(gone).not.toHaveBeenCalled()
  })

  it('counts a server whose line the match parser cannot read (no command column) as present', async () => {
    const { watch, gone } = makeWatch()
    psShows({ server: true })
    start(watch)
    await tick(2)

    // The server is still in the listing, but as a bare pid: it is alive, whatever its command looks like.
    mockedSpawnAsync.mockResolvedValue({
      code: 0,
      stdout: [unrelatedLine, `  ${SERVER_PID}`, gameLine].join('\n'),
      stderr: ''
    })
    await tick(SERVER_GONE_CONFIRM_TICKS * 2)
    expect(gone).not.toHaveBeenCalled()
  })

  it('does not count a tick whose ps failed as an absent server', async () => {
    const { watch, gone } = makeWatch()
    psShows({ server: true })
    start(watch)
    await tick(2)

    // ps and its pgrep fallback both fail for a few ticks, then the server is listed again.
    mockedSpawnAsync.mockRejectedValue(new Error('spawn EPERM'))
    await tick(SERVER_GONE_CONFIRM_TICKS + 2)
    psShows({ server: true })
    await tick(SERVER_GONE_CONFIRM_TICKS + 2)
    expect(gone).not.toHaveBeenCalled()
  })

  it('does not look the server up before a game process has matched', async () => {
    const { watch, find, gone } = makeWatch()
    psShows({ server: true, game: false })
    start(watch)
    await tick(10)
    expect(find).not.toHaveBeenCalled()
    expect(gone).not.toHaveBeenCalled()
  })

  it('runs no watch at all when the caller hands none over', async () => {
    const onStopped = jest.fn()
    psShows({ server: true })
    start(undefined, { onStopped })
    await tick(3)
    psShows({ server: false })
    await tick(SERVER_GONE_CONFIRM_TICKS * 3)
    expect(onStopped).not.toHaveBeenCalled()
    // still matching: the monitor is exactly as it was
    expect(monitors.getBottleProcessMonitorPhase(APP)).toBe('running')
  })

  it('a throwing onServerGone is logged and leaves the poll loop running', async () => {
    const { watch, gone } = makeWatch()
    gone.mockImplementation(() => {
      throw new Error('boom')
    })
    const onStopped = jest.fn()
    psShows({ server: true })
    start(watch, { onStopped })
    await tick(2)
    psShows({ server: false })
    await tick(SERVER_GONE_CONFIRM_TICKS)
    expect(gone).toHaveBeenCalledTimes(1)
    expect(
      mockedLogWarning.mock.calls.some((c) =>
        JSON.stringify(c).includes('onServerGone callback threw')
      )
    ).toBe(true)

    // The reaper the callback starts ends the game; the loop is still alive to see that.
    psShows({ server: false, game: false })
    await tick(2)
    expect(onStopped).toHaveBeenCalledWith('game-gone')
  })

  it('adds no timer of its own: the only timer is the poll loop sleep', async () => {
    const { watch } = makeWatch()
    psShows({ server: true })
    start(watch)
    await tick(2)
    expect(jest.getTimerCount()).toBeLessThanOrEqual(1)
    monitors.stopBottleProcessMonitor(APP)
    expect(jest.getTimerCount()).toBe(0)
  })
})
