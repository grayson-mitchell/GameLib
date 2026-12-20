/**
 * The Steam router (Phase 90.2, 90.2-24, SC3, D-04, D-16): Play is one Rust call and its own boolean. Rust is a scripted
 * `requestRustInvoke` answering by channel, so each test reads what reached Rust. The `install` member and its cases went
 * with the TS bridge install route (98.3-13).
 */
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import {
  RUST_STEAMLAUNCH_ENRICH,
  RUST_STEAMLAUNCH_PLAY
} from 'common/types/sidecarTransport'
import * as logger from 'backend/logger'
import { SteamRouterGame } from '../steamRouter'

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
  opts: {
    meta?: Record<string, unknown>
  } = {}
) {
  const calls: Call[] = []
  const requestRustInvoke = jest.fn(
    (channel: string, args: unknown[]): Promise<unknown> => {
      calls.push({ channel, args })
      const answer =
        channel === RUST_STEAMLAUNCH_ENRICH ? 'settled' : answers[channel]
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
    sendFrontendMessage: jest.fn(),
    getQueueClient: () => ({
      info: () => Promise.resolve({ elements: [], finished: [], state: 'idle' })
    }),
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
      gameSession: {
        loggedEmptyGameInfoMisses: new Set<string>(),
        nativeInstallsInFlight: new Map()
      }
    },
    stores: {
      steam: {
        steamMetadataStore: {
          get: () =>
            opts.meta ?? { platformsCaptured: true, is_windows_native: true }
        }
      }
    }
  } as unknown as ManagerDeps
  /** The Rust calls, the enrichment's fire-and-forget excluded. */
  const rust = () => calls.filter((c) => c.channel !== RUST_STEAMLAUNCH_ENRICH)
  const of = (channel: string) => rust().filter((c) => c.channel === channel)
  return { deps, rust, of }
}

beforeEach(() => {
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('SteamRouterGame.launch (Play)', () => {
  it('a launched answer is the launch: one Rust call', async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_PLAY]: true })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      true
    )
    expect(r.rust()).toEqual([
      { channel: RUST_STEAMLAUNCH_PLAY, args: [{ appId: APP }] }
    ])
  })

  it('a not-launched answer is false with nothing else run', async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_PLAY]: false })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      false
    )
    expect(r.rust()).toHaveLength(1)
  })

  // 93-19: the bridge update gate is Rust's, inside steamlaunch_play, so nothing runs ahead of the play op here.
  it('a double press is one play op per press, with no route read or gate ahead of it', async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_PLAY]: true })
    const game = new SteamRouterGame(APP, r.deps)
    await Promise.all([game.launch(LOG), game.launch(LOG)])
    expect(r.rust()).toEqual([
      { channel: RUST_STEAMLAUNCH_PLAY, args: [{ appId: APP }] },
      { channel: RUST_STEAMLAUNCH_PLAY, args: [{ appId: APP }] }
    ])
  })

  it.each([
    [
      'a bridge route and flight',
      {
        route: {
          kind: 'bridge',
          bottle: 'GameLibSteamBridge-70',
          retryAfterFailure: false
        },
        flightId: FLIGHT
      }
    ],
    [
      'a bottled Steam hand-off',
      { route: { kind: 'bottled-steam' }, flightId: FLIGHT }
    ]
  ])(
    '%s is not on the wire any more (the bridge head is Rust, 97.3-09): the reply is refused and nothing launches',
    async (_name, answer) => {
      const r = scripted({ [RUST_STEAMLAUNCH_PLAY]: answer })
      await expect(
        new SteamRouterGame(APP, r.deps).launch(LOG)
      ).rejects.toThrow('the reply does not have the documented shape')
    }
  )

  it('a Rust rejection rejects the Play (no default answer)', async () => {
    const r = scripted({
      [RUST_STEAMLAUNCH_PLAY]: new Error('steamlaunch:not-ready')
    })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).rejects.toThrow(
      'steamlaunch:not-ready'
    )
  })
})
