/**
 * The handed route's single-flight guard (96.2-18, Pitfall 8): a live launch of the app, either monitor's, answers "already
 * running" without dispatching another launch. The bridged session is Rust's, which the route reaches through
 * `steambridge_session_phase`. Since 96.3-04 the handed route is the bridge's only: bottled Steam and CrossOver required
 * run in Rust (`steamlaunch_play`), so this branch has no arm that launches either.
 */
import { RUST_STEAMBRIDGE_SESSION_PHASE } from 'common/types/sidecarTransport'
import * as logger from 'backend/logger'
import { addRecentGame } from 'backend/info/recentGames'
import { launchFlightEnd } from 'backend/launchrust/flights'
import type { SteamGameHandle } from '../../router/steamGameHandle'
import { sendLaunchDone } from '../bridgeLaunchNotices'

const mockLaunchBridgeGame = jest.fn()
const mockGate = jest.fn()

jest.mock('backend/info/recentGames', () => ({
  addRecentGame: jest.fn()
}))
jest.mock('backend/launchrust/flights', () => ({
  launchFlightEnd: jest.fn()
}))
jest.mock('../bridgeLaunchUpdateGate', () => ({
  gateBridgeLaunchOnUpdate: (...args: unknown[]) => mockGate(...args)
}))
jest.mock('../../gameBridgeLaunchGate', () => ({
  launchBridgeGame: (...args: unknown[]) => mockLaunchBridgeGame(...args)
}))
jest.mock('../bridgeLaunchNotices', () => ({
  sendLaunchDone: jest.fn()
}))
jest.mock('../directLaunchBridge', () => ({
  launchBridgeWithoutSteam: jest.fn()
}))

import {
  launchBridgeRouteInFlight,
  type PlayHandoff
} from '../bridgeLaunchRoute'

const APP = '1297900'
const BRIDGE_ANSWER = {
  route: {
    kind: 'bridge',
    bottle: `GameLibSteamBridge-${APP}`,
    retryAfterFailure: false
  },
  flightId: 'flight-1'
} as PlayHandoff

function handle(rust: Promise<unknown>, tsPhase: string | null = null) {
  const asked: Array<{ channel: string; args: unknown[] }> = []
  const game = {
    appId: APP,
    getGameInfo: () => ({ app_name: APP }),
    deps: {
      requestRustInvoke: (channel: string, args: unknown[]) => {
        asked.push({ channel, args })
        return rust
      },
      steamLaunchRuntime: {
        monitors: { getBottleProcessMonitorPhase: () => tsPhase }
      }
    }
  } as unknown as SteamGameHandle
  return { game, asked }
}

beforeEach(() => {
  // The project resets mock implementations between tests, so each is set here.
  jest.mocked(addRecentGame).mockResolvedValue(undefined as never)
  jest.mocked(launchFlightEnd).mockResolvedValue(undefined as never)
  mockLaunchBridgeGame.mockReset().mockResolvedValue(true)
  mockGate.mockReset().mockResolvedValue('go')
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('launchBridgeRouteInFlight single-flight guard (96.2-18)', () => {
  it.each(['starting', 'running'] as const)(
    'a live Rust bridged session (%s) answers true and dispatches no second launch',
    async (phase) => {
      const { game, asked } = handle(Promise.resolve({ phase }))
      await expect(
        launchBridgeRouteInFlight(game, BRIDGE_ANSWER)
      ).resolves.toBe(true)
      expect(asked).toEqual([
        { channel: RUST_STEAMBRIDGE_SESSION_PHASE, args: [{ appId: APP }] }
      ])
      expect(mockGate).not.toHaveBeenCalled()
      expect(mockLaunchBridgeGame).not.toHaveBeenCalled()
    }
  )

  it('a live bottled-Steam monitor answers true without asking Rust or dispatching', async () => {
    const { game, asked } = handle(Promise.resolve({ phase: null }), 'running')
    await expect(launchBridgeRouteInFlight(game, BRIDGE_ANSWER)).resolves.toBe(
      true
    )
    expect(asked).toEqual([])
    expect(mockLaunchBridgeGame).not.toHaveBeenCalled()
  })

  it('edge (empty): no monitor and no session dispatches the launch', async () => {
    const { game } = handle(Promise.resolve({ phase: null }))
    await expect(launchBridgeRouteInFlight(game, BRIDGE_ANSWER)).resolves.toBe(
      true
    )
    expect(mockLaunchBridgeGame).toHaveBeenCalledTimes(1)
  })

  it('a rejected phase question refuses the dispatch (fail closed, 96.2 WR-02): false, no launch, the tile settled', async () => {
    const { game } = handle(Promise.reject(new Error('steambridge:not-ready')))
    await expect(launchBridgeRouteInFlight(game, BRIDGE_ANSWER)).resolves.toBe(
      false
    )
    expect(mockGate).not.toHaveBeenCalled()
    expect(mockLaunchBridgeGame).not.toHaveBeenCalled()
    expect(sendLaunchDone).toHaveBeenCalledTimes(1)
  })
})

describe('launchBridgeRouteInFlight, the bridge-only branch (96.3-04)', () => {
  it('runs the update gate then the bridge launch for a bridge route and answers the launch', async () => {
    const { game } = handle(Promise.resolve({ phase: null }))
    await expect(launchBridgeRouteInFlight(game, BRIDGE_ANSWER)).resolves.toBe(
      true
    )
    expect(mockGate).toHaveBeenCalledTimes(1)
    expect(mockLaunchBridgeGame).toHaveBeenCalledTimes(1)
  })

  it('an update-gate abort launches nothing and answers false', async () => {
    mockGate.mockResolvedValue('abort')
    const { game } = handle(Promise.resolve({ phase: null }))
    await expect(launchBridgeRouteInFlight(game, BRIDGE_ANSWER)).resolves.toBe(
      false
    )
    expect(mockLaunchBridgeGame).not.toHaveBeenCalled()
  })

  it('a retry after a bridge failure logs it and still retries the bridge launch', async () => {
    const answer = {
      route: { ...BRIDGE_ANSWER.route, retryAfterFailure: true },
      flightId: 'flight-2'
    } as PlayHandoff
    const { game } = handle(Promise.resolve({ phase: null }))
    await expect(launchBridgeRouteInFlight(game, answer)).resolves.toBe(true)
    expect(logger.logInfo).toHaveBeenCalledWith(
      expect.stringContaining('retrying the bridge launch'),
      expect.anything()
    )
    expect(mockLaunchBridgeGame).toHaveBeenCalledTimes(1)
  })

  it('the module carries no bottled-Steam launch and no CrossOver-required arm', () => {
    const source = jest
      .requireActual<typeof import('fs')>('fs')
      .readFileSync(`${__dirname}/../bridgeLaunchRoute.ts`, 'utf8')
    expect(source).not.toContain('tellBottledSteamToLaunch')
    expect(source).not.toContain("'crossover-required'")
    expect(source).not.toContain('notifyCrossoverRequired')
  })
})
