/**
 * The never-rejecting caller of the bottle reap op (debug orphan-winedevice-stale-claim). What the op does to the
 * process list is `gamelib-engine`'s `tests/bottle_reap.rs`; this file pins what the caller sends and how it uses the
 * answer, including that no failure of the call can reach the stop or the launch that asked.
 */
import { RUST_ENGINE_BOTTLE_REAP_SURVIVORS } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as logger from 'backend/logger'
import { reapBottleSurvivors } from '../bridgeBottleReap'

let mockedLogWarning: jest.SpyInstance

beforeEach(() => {
  mockedLogWarning = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
})

afterEach(() => {
  jest.restoreAllMocks()
})

function transport(
  answer: () => Promise<unknown>
): RustInvokeDeps & { calls: Array<[string, unknown[]]> } {
  const calls: Array<[string, unknown[]]> = []
  return {
    calls,
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push([channel, args])
      return answer()
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
}

describe('reapBottleSurvivors', () => {
  it('sends the bottle and the scope on the reap channel and resolves the typed report', async () => {
    const deps = transport(() =>
      Promise.resolve({
        found: [{ pid: 4242, name: 'winedevice.exe' }],
        terminated: 0,
        killed: 1,
        kept: []
      })
    )
    const report = await reapBottleSurvivors(
      deps,
      'GameLibSteamBridge-1297900',
      {
        scope: 'all'
      }
    )
    expect(deps.calls).toEqual([
      [
        RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
        [
          {
            bottleName: 'GameLibSteamBridge-1297900',
            scope: 'all',
            graceMs: undefined
          }
        ]
      ]
    ])
    expect(report).toEqual({
      found: [{ pid: 4242, name: 'winedevice.exe' }],
      terminated: 0,
      killed: 1,
      kept: []
    })
  })

  it('carries idle-only and an explicit grace', async () => {
    const deps = transport(() =>
      Promise.resolve({ found: [], terminated: 0, killed: 0, kept: [] })
    )
    await reapBottleSurvivors(deps, 'GameLibSteamBridge-1', {
      scope: 'idle-only',
      graceMs: 500
    })
    expect(deps.calls[0]?.[1]).toEqual([
      { bottleName: 'GameLibSteamBridge-1', scope: 'idle-only', graceMs: 500 }
    ])
  })

  it('fills the counts a short reply leaves out and resolves undefined for a reply that is not a report', async () => {
    const short = transport(() => Promise.resolve({ found: [] }))
    expect(await reapBottleSurvivors(short, 'b', { scope: 'all' })).toEqual({
      found: [],
      terminated: 0,
      killed: 0,
      kept: []
    })
    for (const bad of [null, undefined, 'x', 3, {}, { found: 'no' }]) {
      const deps = transport(() => Promise.resolve(bad))
      expect(await reapBottleSurvivors(deps, 'b', { scope: 'all' })).toBe(
        undefined
      )
    }
  })

  it('never rejects: a refused call is one warning and an undefined answer', async () => {
    mockedLogWarning.mockClear()
    const deps = transport(() => Promise.reject(new Error('bad-args')))
    await expect(
      reapBottleSurvivors(deps, 'GameLibSteamBridge-9', { scope: 'all' })
    ).resolves.toBeUndefined()
    expect(mockedLogWarning).toHaveBeenCalledTimes(1)
    expect(String(mockedLogWarning.mock.calls[0]?.[0])).toContain(
      'GameLibSteamBridge-9'
    )
  })
})
