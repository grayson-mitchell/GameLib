/**
 * The Steam router (Phase 90.2, 90.2-24, SC3, D-04, D-16): each routed member is one Rust call and one branch on its
 * answer. Rust is a scripted `requestRustInvoke` answering by channel; the bridge and bottle functions the router
 * branches into are mocked, so each test reads which one ran, with what, and what reached Rust.
 *
 * The bridge Play runs inside the flight Rust adopted: it ends that flight exactly once, also when the bridge launch
 * throws (T-90.2-54), and writes the recent game only on a launch.
 */
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import {
  RUST_INFO_RECENT_ADD,
  RUST_LAUNCH_FLIGHT_END,
  RUST_STEAMLAUNCH_ENRICH,
  RUST_STEAMLAUNCH_PLAY
} from 'common/types/sidecarTransport'
import { SteamRouterGame } from '../steamRouter'
import { launchBridgeGame } from '../../gameBridgeLaunchGate'
import { gateBridgeLaunchOnUpdate } from '../../bridge/bridgeLaunchUpdateGate'
import { tellBottledSteamToLaunch } from '../../bottledSteam'
import {
  notifyCrossoverRequired,
  sendLaunchDone
} from '../../bridge/bridgeLaunchNotices'

jest.mock('backend/logger', () => ({
  ...jest.requireActual<object>('backend/logger'),
  logInfo: jest.fn(),
  logWarning: jest.fn()
}))
jest.mock('../../gameBridgeLaunchGate', () => ({ launchBridgeGame: jest.fn() }))
jest.mock('../../bridge/bridgeLaunchUpdateGate', () => ({
  gateBridgeLaunchOnUpdate: jest.fn()
}))
jest.mock('../../bottledSteam', () => ({ tellBottledSteamToLaunch: jest.fn() }))
jest.mock('../../bridge/bridgeLaunchNotices', () => ({
  ...jest.requireActual<object>('../../bridge/bridgeLaunchNotices'),
  notifyCrossoverRequired: jest.fn(),
  sendLaunchDone: jest.fn()
}))

const APP = '70'
const FLIGHT = '0123456789abcdef0123456789abcdef'
const LOG = undefined as unknown as LogWriter

/** A channel's script: a value, a function of the args, or an Error to reject with. */
type Answer = unknown

interface Call {
  channel: string
  args: unknown[]
}

/** A scripted Rust: each channel answers its script entry (a value, a function of the args, or a thrown Error). */
function scripted(
  answers: Record<string, Answer>,
  opts: { monitorPhase?: 'starting' | 'running' } = {}
) {
  const calls: Call[] = []
  const requestRustInvoke = jest.fn(
    (channel: string, args: unknown[]): Promise<unknown> => {
      calls.push({ channel, args })
      const answer =
        channel === RUST_STEAMLAUNCH_ENRICH
          ? 'settled'
          : channel === RUST_INFO_RECENT_ADD
            ? null
            : answers[channel]
      if (answer instanceof Error) return Promise.reject(answer)
      return Promise.resolve(
        typeof answer === 'function'
          ? (answer as (a: unknown[]) => unknown)(args)
          : answer
      )
    }
  )
  const deps = {
    requestRustInvoke,
    steamLaunchRuntime: {
      monitors: {
        getBottleProcessMonitorPhase: jest.fn(() => opts.monitorPhase ?? null)
      }
    },
    steamSession: {
      libraryState: {
        library: {
          get: (appId: string) =>
            appId === APP
              ? {
                  app_name: APP,
                  title: 'Seventy',
                  runner: 'steam',
                  art_cover: 'cover.jpg',
                  is_installed: true
                }
              : undefined
        }
      },
      gameSession: { loggedEmptyGameInfoMisses: new Set<string>() }
    },
    stores: {
      steam: {
        steamMetadataStore: {
          get: () => ({ platformsCaptured: true, is_windows_native: true })
        }
      }
    }
  } as unknown as ManagerDeps
  /** The Rust calls, the enrichment's fire-and-forget excluded. */
  const rust = () => calls.filter((c) => c.channel !== RUST_STEAMLAUNCH_ENRICH)
  const of = (channel: string) => rust().filter((c) => c.channel === channel)
  return { deps, rust, of }
}

const handoff = (route: Record<string, unknown>) => ({
  route,
  flightId: FLIGHT
})

beforeEach(() => {
  jest.clearAllMocks()
  jest.mocked(gateBridgeLaunchOnUpdate).mockResolvedValue('launch')
  jest.mocked(launchBridgeGame).mockResolvedValue(true)
  jest
    .mocked(tellBottledSteamToLaunch)
    .mockResolvedValue({ status: 'done' } as never)
})

describe('SteamRouterGame.launch (Play)', () => {
  it('a native answer is the launch: one Rust call, no bridge, no flight end', async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_PLAY]: true })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      true
    )
    expect(r.rust()).toEqual([
      { channel: RUST_STEAMLAUNCH_PLAY, args: [{ appId: APP }] }
    ])
    expect(launchBridgeGame).not.toHaveBeenCalled()
  })

  it('a not-launched answer is false with nothing else run', async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_PLAY]: false })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      false
    )
    expect(r.rust()).toHaveLength(1)
  })

  it('a bridge answer runs the update gate and the bridge launch, writes the recent game, and ends the flight once', async () => {
    const r = scripted({
      [RUST_STEAMLAUNCH_PLAY]: handoff({
        kind: 'bridge',
        bottle: 'GameLibSteamBridge-70',
        retryAfterFailure: false
      }),
      [RUST_LAUNCH_FLIGHT_END]: true
    })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      true
    )
    expect(gateBridgeLaunchOnUpdate).toHaveBeenCalledTimes(1)
    expect(launchBridgeGame).toHaveBeenCalledTimes(1)
    expect(r.of(RUST_INFO_RECENT_ADD)).toEqual([
      {
        channel: RUST_INFO_RECENT_ADD,
        args: [{ appName: APP, title: 'Seventy', runner: 'steam' }]
      }
    ])
    expect(r.of(RUST_LAUNCH_FLIGHT_END)).toEqual([
      {
        channel: RUST_LAUNCH_FLIGHT_END,
        args: [{ flightId: FLIGHT, result: true }]
      }
    ])
  })

  it('a bridge launch that throws ends the flight once with the rejected marker and rejects the Play', async () => {
    jest.mocked(launchBridgeGame).mockRejectedValue(new Error('wine died'))
    const r = scripted({
      [RUST_STEAMLAUNCH_PLAY]: handoff({
        kind: 'bridge',
        bottle: 'GameLibSteamBridge-70',
        retryAfterFailure: true
      }),
      [RUST_LAUNCH_FLIGHT_END]: true
    })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).rejects.toThrow(
      'wine died'
    )
    expect(r.of(RUST_LAUNCH_FLIGHT_END)).toEqual([
      {
        channel: RUST_LAUNCH_FLIGHT_END,
        args: [{ flightId: FLIGHT, result: { rejected: true } }]
      }
    ])
    expect(r.of(RUST_INFO_RECENT_ADD)).toEqual([])
  })

  it('an aborted update gate launches nothing and ends the flight with false', async () => {
    jest.mocked(gateBridgeLaunchOnUpdate).mockResolvedValue('abort')
    const r = scripted({
      [RUST_STEAMLAUNCH_PLAY]: handoff({
        kind: 'bridge',
        bottle: 'GameLibSteamBridge-70',
        retryAfterFailure: false
      }),
      [RUST_LAUNCH_FLIGHT_END]: true
    })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      false
    )
    expect(launchBridgeGame).not.toHaveBeenCalled()
    expect(r.of(RUST_LAUNCH_FLIGHT_END)[0]?.args).toEqual([
      { flightId: FLIGHT, result: false }
    ])
    expect(r.of(RUST_INFO_RECENT_ADD)).toEqual([])
  })

  it("a live bottle or bridge monitor in this sidecar keeps the status: true, nothing dispatched (Rust's route cannot see it)", async () => {
    const r = scripted(
      {
        [RUST_STEAMLAUNCH_PLAY]: handoff({
          kind: 'bridge',
          bottle: 'GameLibSteamBridge-70',
          retryAfterFailure: false
        }),
        [RUST_LAUNCH_FLIGHT_END]: true
      },
      { monitorPhase: 'running' }
    )
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      true
    )
    expect(launchBridgeGame).not.toHaveBeenCalled()
    expect(r.of(RUST_LAUNCH_FLIGHT_END)).toHaveLength(1)
  })

  it('a bottled-Steam answer tells bottled Steam to launch inside the flight', async () => {
    const r = scripted({
      [RUST_STEAMLAUNCH_PLAY]: handoff({ kind: 'bottled-steam' }),
      [RUST_LAUNCH_FLIGHT_END]: true
    })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      true
    )
    expect(tellBottledSteamToLaunch).toHaveBeenCalledWith(r.deps, APP)
    expect(r.of(RUST_LAUNCH_FLIGHT_END)[0]?.args).toEqual([
      { flightId: FLIGHT, result: true }
    ])
  })

  it('a CrossOver-required answer shows the notice and the done frame, and ends the flight with false', async () => {
    const preflight = { kind: 'missing', detail: 'no CrossOver.app' }
    const r = scripted({
      [RUST_STEAMLAUNCH_PLAY]: handoff({
        kind: 'crossover-required',
        preflight
      }),
      [RUST_LAUNCH_FLIGHT_END]: true
    })
    const game = new SteamRouterGame(APP, r.deps)
    await expect(game.launch(LOG)).resolves.toBe(false)
    expect(notifyCrossoverRequired).toHaveBeenCalledWith(
      game,
      'bottled',
      preflight
    )
    expect(sendLaunchDone).toHaveBeenCalledWith(game)
    expect(r.of(RUST_LAUNCH_FLIGHT_END)).toHaveLength(1)
  })

  it('a lost flight end is logged and never changes the launch result', async () => {
    const r = scripted({
      [RUST_STEAMLAUNCH_PLAY]: handoff({ kind: 'bottled-steam' }),
      [RUST_LAUNCH_FLIGHT_END]: new Error('steamlaunch:not-ready')
    })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      true
    )
  })

  it('a Rust rejection rejects the Play (no default answer)', async () => {
    const r = scripted({
      [RUST_STEAMLAUNCH_PLAY]: new Error('steamlaunch:not-ready')
    })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).rejects.toThrow(
      'steamlaunch:not-ready'
    )
  })
})
