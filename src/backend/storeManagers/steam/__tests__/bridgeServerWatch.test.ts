/**
 * The Wine-side half of the dead-wineserver watch (debug headless-exe-dead-wineserver): how the server's pid is read
 * from the bottle's members, which bottles may be watched at all, and what ending a session means (one reap, scope
 * `all`, one INFO line) and when it must not happen. The tick counting is `bottleProcessMonitor.serverWatch.test.ts`;
 * the reap itself is `gamelib-engine`'s `tests/bottle_reap.rs`.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { RUST_ENGINE_BOTTLE_REAP_SURVIVORS } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as logger from 'backend/logger'
import { createBridgeServerWatch, wineServerPidOf } from '../bridgeServerWatch'

let mockedLogInfo: jest.SpyInstance

beforeEach(() => {
  mockedLogInfo = jest
    .spyOn(logger, 'logInfo')
    .mockImplementation(() => undefined)
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
})

afterEach(() => {
  jest.restoreAllMocks()
})

const APP = '1297900'
const BOTTLE = `GameLibSteamBridge-${APP}`
const report = (found: Array<{ pid: number; name: string }>) => ({
  found,
  terminated: 0,
  killed: 0,
  kept: []
})

interface Transport extends RustInvokeDeps {
  calls: Array<{ channel: string; arg: unknown }>
}

function transport(answer: unknown = report([])): Transport {
  const calls: Transport['calls'] = []
  return {
    calls,
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push({ channel, arg: args[0] })
      return Promise.resolve(answer)
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
}

function watchFor(
  deps: RustInvokeDeps,
  over: Partial<{
    bottleName: string
    appId: string
    current: boolean
    inFlight: boolean
  }> = {}
) {
  return createBridgeServerWatch({
    deps,
    appId: over.appId ?? APP,
    bottleName: over.bottleName ?? BOTTLE,
    isCurrentSession: () => over.current ?? true,
    launchInFlight: () => over.inFlight ?? false
  })
}

describe('wineServerPidOf', () => {
  const plumbing = [
    { pid: 40001, name: 'services.exe' },
    { pid: 40002, name: 'winedevice.exe' },
    { pid: 40003, name: 'g1r-win64-shipping.exe' }
  ]

  it('names the one wineserver among the members as ps prints its pid', () => {
    expect(
      wineServerPidOf(report([{ pid: 40000, name: 'wineserver' }, ...plumbing]))
    ).toBe('40000')
  })

  it('names nothing when the bottle holds no server: that is the dead-server shape, never a pid to learn', () => {
    expect(wineServerPidOf(report(plumbing))).toBeUndefined()
  })

  it('names nothing for two servers: one of them is only just ending, and a pid learned from it would be declared gone while the real one runs', () => {
    expect(
      wineServerPidOf(
        report([
          { pid: 40000, name: 'wineserver' },
          { pid: 40009, name: 'wineserver' },
          ...plumbing
        ])
      )
    ).toBeUndefined()
  })

  it('names nothing for a failed or empty answer, or a pid that is not a real one', () => {
    expect(wineServerPidOf(undefined)).toBeUndefined()
    expect(wineServerPidOf(report([]))).toBeUndefined()
    expect(
      wineServerPidOf(report([{ pid: 1, name: 'wineserver' }]))
    ).toBeUndefined()
    expect(
      wineServerPidOf(report([{ pid: 4.5, name: 'wineserver' }]))
    ).toBeUndefined()
  })

  it('matches the server by name only: a program that merely mentions it is not one', () => {
    expect(
      wineServerPidOf(
        report([{ pid: 40007, name: 'wineserver-helper.exe' }, ...plumbing])
      )
    ).toBeUndefined()
  })
})

describe('createBridgeServerWatch', () => {
  it.each([
    ['another game bottle', 'GameLibSteamBridge-206040', APP],
    ['the shared bridge bottle', 'GameLibSteamBridge', APP],
    ['the shared GOG and Epic bottle', 'GameLib-shared', APP],
    ['an empty name', '', APP],
    ['a path', `../${BOTTLE}`, APP],
    ['an appId with no per-game bottle', 'GameLibSteamBridge-abc', 'abc']
  ])(
    'refuses %s: a reap with scope all there could end other games',
    (_n, bottleName, appId) => {
      expect(watchFor(transport(), { bottleName, appId })).toBeUndefined()
    }
  )

  it('looks the server up with scope observe on the game bottle, which signals nothing', async () => {
    const deps = transport(
      report([
        { pid: 40000, name: 'wineserver' },
        { pid: 40001, name: 'services.exe' }
      ])
    )
    const pid = await watchFor(deps)?.findServerPid()
    expect(pid).toBe('40000')
    expect(deps.calls).toEqual([
      {
        channel: RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
        arg: { bottleName: BOTTLE, scope: 'observe', graceMs: undefined }
      }
    ])
  })

  it('a refused or failed lookup is nothing known, and never rejects', async () => {
    const failing: RustInvokeDeps = {
      requestRustInvoke: (() =>
        Promise.reject(new Error('channel closed'))) as never
    }
    await expect(watchFor(failing)?.findServerPid()).resolves.toBeUndefined()
  })

  it('ends the session with one reap of scope all and one INFO line that says why', () => {
    const deps = transport()
    watchFor(deps)?.onServerGone('40000')
    expect(deps.calls).toEqual([
      {
        channel: RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
        arg: { bottleName: BOTTLE, scope: 'all', graceMs: undefined }
      }
    ])
    expect(mockedLogInfo).toHaveBeenCalledTimes(1)
    const line = String(mockedLogInfo.mock.calls[0]?.[0])
    expect(line).toContain(APP)
    expect(line).toContain(BOTTLE)
    expect(line).toContain('pid 40000')
    expect(line).toContain('wineserver')
    expect(line).toContain('gone')
    expect(line).toContain('ending the session')
  })

  it('does nothing when the launch record is no longer this session (Stop, a superseding launch, the deadline ended it)', () => {
    const deps = transport()
    watchFor(deps, { current: false })?.onServerGone('40000')
    expect(deps.calls).toEqual([])
    expect(mockedLogInfo).not.toHaveBeenCalled()
  })

  it('does nothing while a launch of the same appId is preparing the bottle (its pre-flight stops and starts servers)', () => {
    const deps = transport()
    watchFor(deps, { inFlight: true })?.onServerGone('40000')
    expect(deps.calls).toEqual([])
    expect(mockedLogInfo).not.toHaveBeenCalled()
  })
})

describe('the bridged game launch hands the monitor its watch', () => {
  // There is no harness that drives a whole bridged launch to the monitor, so the call site is pinned by shape (as
  // `bridgeBottleSettle.test.ts` pins `onStopped`): the watch is built inside the monitor's start args, for the
  // launch's own ledger bottle, and its two guards read exactly the facts the tests above exercise: this launch's own
  // record, and the in-flight launches of the boot. The behaviour on the real app is the operator's live gate.
  const source = readFileSync(
    join(__dirname, '..', 'gameBridgeWineLaunch.ts'),
    'utf8'
  )
  const monitorStart = source.indexOf(
    'startBottleProcessMonitor(steamGame.deps, {'
  )
  const watch = source.indexOf('serverWatch: createBridgeServerWatch({')
  const stopped = source.indexOf('onStopped: (reason) => {')
  const watchEnd = source.indexOf('}),', watch)
  const block = source.slice(watch, watchEnd)

  it('builds the watch once, inside the monitor start args and before onStopped', () => {
    expect(monitorStart).toBeGreaterThan(-1)
    expect(watch).toBeGreaterThan(monitorStart)
    expect(stopped).toBeGreaterThan(watch)
    expect(source.match(/createBridgeServerWatch\(/g)).toHaveLength(1)
  })

  it('watches the launch ledger bottle, and treats only this launch own record as the live session', () => {
    expect(block).toContain('bottleName: ledgerBottle')
    expect(block).toContain('appId: steamGame.appId')
    expect(block).toMatch(
      /bridgeLaunchBottles\.get\(\s*steamGame\.appId\s*\) === launchRecord/
    )
    expect(block).toMatch(
      /bridgeLaunchesInFlight\.has\(\s*steamGame\.appId\s*\)/
    )
  })
})
