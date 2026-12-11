/**
 * `liveLaunchPhase` is the one awaited answer every TS reader of the launch phase takes (96.2-18, Pitfall 8): a live
 * bottled-Steam monitor's phase without asking Rust, else the Rust session's. A bridged session Rust holds is never read as
 * `null` by a TS reader, and an unreadable answer is `'unknown'`, never `null`: the readers are guards that fail closed
 * (96.2 WR-02).
 */
import { RUST_STEAMBRIDGE_SESSION_PHASE } from 'common/types/sidecarTransport'
import * as logger from 'backend/logger'
import { liveLaunchPhase, type LivePhaseDeps } from '../livePhase'

const APP = '1297900'

function depsAnswering(
  answer: () => Promise<unknown>,
  bottled: 'starting' | 'running' | null = null
) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const deps = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      calls.push({ channel, args })
      return answer()
    },
    steamLaunchRuntime: {
      monitors: { getBottleProcessMonitorPhase: jest.fn(() => bottled) }
    }
  } as unknown as LivePhaseDeps
  return { deps, calls }
}

let warn: jest.SpyInstance
beforeEach(() => {
  warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('liveLaunchPhase (96.2-18)', () => {
  it.each(['starting', 'running'] as const)(
    'a live bottled-Steam monitor answers %s without asking Rust',
    async (phase) => {
      const { deps, calls } = depsAnswering(
        () => Promise.resolve({ phase: null }),
        phase
      )
      await expect(liveLaunchPhase(deps, APP)).resolves.toBe(phase)
      expect(calls).toEqual([])
    }
  )

  it.each(['starting', 'running'] as const)(
    'with no TS monitor, a Rust session in phase %s answers it through one steambridge_session_phase',
    async (phase) => {
      const { deps, calls } = depsAnswering(() => Promise.resolve({ phase }))
      await expect(liveLaunchPhase(deps, APP)).resolves.toBe(phase)
      expect(calls).toEqual([
        { channel: RUST_STEAMBRIDGE_SESSION_PHASE, args: [{ appId: APP }] }
      ])
    }
  )

  it('edge (empty): no bottled monitor and no Rust session answers null, silently', async () => {
    const { deps, calls } = depsAnswering(() =>
      Promise.resolve({ phase: null })
    )
    await expect(liveLaunchPhase(deps, APP)).resolves.toBeNull()
    expect(calls).toHaveLength(1)
    expect(warn).not.toHaveBeenCalled()
  })

  it('a rejection reads unknown (never idle) with one category word and never throws', async () => {
    const { deps } = depsAnswering(() =>
      Promise.reject(new Error('steambridge:not-ready'))
    )
    await expect(liveLaunchPhase(deps, APP)).resolves.toBe('unknown')
    expect(warn).toHaveBeenCalledTimes(1)
    expect(JSON.stringify(warn.mock.calls)).toContain('steambridge:not-ready')
  })

  it.each([
    ['an unknown phase word', { phase: 'stopped' }],
    ['a bare string', 'running'],
    ['null', null]
  ])('%s is unreadable, never nothing live', async (_label, reply) => {
    const { deps } = depsAnswering(() => Promise.resolve(reply))
    await expect(liveLaunchPhase(deps, APP)).resolves.toBe('unknown')
    expect(warn).toHaveBeenCalledTimes(1)
  })

  it.each(['', 'steam', '12345678901', '12a'])(
    'a non-Steam id (%j) answers null without a Rust call',
    async (appId) => {
      const { deps, calls } = depsAnswering(() =>
        Promise.resolve({ phase: 'running' })
      )
      await expect(liveLaunchPhase(deps, appId)).resolves.toBeNull()
      expect(calls).toEqual([])
    }
  )
})
