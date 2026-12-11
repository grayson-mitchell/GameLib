/**
 * The handed route's single-flight guard (96.2-18, Pitfall 8): a live launch of the app, either monitor's, answers "already
 * running" without dispatching another launch. The bottled-Steam monitor is TypeScript's until 96.3; the bridged session is
 * Rust's, which the route reaches through `steambridge_session_phase`.
 */
import { RUST_STEAMBRIDGE_SESSION_PHASE } from 'common/types/sidecarTransport'
import * as logger from 'backend/logger'
import { addRecentGame } from 'backend/info/recentGames'
import { launchFlightEnd } from 'backend/launchrust/flights'
import type { SteamGameHandle } from '../../router/steamGameHandle'
import { sendLaunchDone } from '../bridgeLaunchNotices'

const mockLaunchBridgeGame = jest.fn()
const mockGate = jest.fn()
const mockTellBottledSteam = jest.fn()

jest.mock('backend/info/recentGames', () => ({
  addRecentGame: jest.fn()
}))
jest.mock('backend/launchrust/flights', () => ({
  launchFlightEnd: jest.fn()
}))
jest.mock('../bridgeLaunchUpdateGate', () => ({
  gateBridgeLaunchOnUpdate: (...args: unknown[]) => mockGate(...args)
}))
jest.mock('../../bottledSteam', () => ({
  tellBottledSteamToLaunch: (...args: unknown[]) =>
    mockTellBottledSteam(...args)
}))
jest.mock('../../gameBridgeLaunchGate', () => ({
  launchBridgeGame: (...args: unknown[]) => mockLaunchBridgeGame(...args)
}))
jest.mock('../bridgeLaunchNotices', () => ({
  notifyCrossoverRequired: jest.fn(),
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
  route: { kind: 'bridge', bottle: `GameLibSteamBridge-${APP}` },
  flightId: 'flight-1'
} as unknown as PlayHandoff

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
  mockTellBottledSteam.mockReset().mockResolvedValue({ status: 'done' })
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
