/**
 * The steamlaunch reply parsers (Phase 90.2, 90.2-23, T-90.2-52): each accepts every shape `gamelib-steamlaunch`
 * serializes for its op, returned unchanged, and rejects anything else with an error that names the op and no value.
 * None answers a default.
 */
import * as replies from '../launchReplies'

const FLIGHT = '0123456789abcdef0123456789abcdef'

/** The error a parser throws, or a failure when it parsed. */
function rejectionOf(parse: () => unknown): Error {
  try {
    parse()
  } catch (error) {
    return error as Error
  }
  throw new Error('the reply parsed')
}

describe('parsePlayAnswer', () => {
  const accepted: unknown[] = [
    true,
    false,
    {
      route: {
        kind: 'bridge',
        bottle: 'GameLibBridge-1',
        retryAfterFailure: false
      },
      flightId: FLIGHT
    },
    { route: { kind: 'bottled-steam' }, flightId: FLIGHT },
    {
      route: {
        kind: 'crossover-required',
        preflight: {
          kind: 'expired',
          binDir: '/cx/bin',
          build: null,
          daysAgo: 3
        }
      },
      flightId: FLIGHT
    },
    {
      route: {
        kind: 'crossover-required',
        preflight: {
          kind: 'broken',
          binDir: null,
          build: '24.0',
          detail: 'no wine',
          inconclusive: true
        }
      },
      flightId: FLIGHT
    },
    {
      route: {
        kind: 'crossover-required',
        preflight: { kind: 'missing', detail: 'x' }
      },
      flightId: FLIGHT
    },
    {
      route: {
        kind: 'bridge-without-steam',
        input: {
          appId: '400',
          host: 'darwin',
          kind: 'bridge',
          installPath: '/bottle/drive_c/Steam/steamapps/common',
          buildid: ''
        },
        once: true
      },
      flightId: FLIGHT
    }
  ]

  it.each(accepted.map((reply) => [JSON.stringify(reply), reply]))(
    'accepts %s unchanged',
    (_name, reply) => {
      expect(replies.parsePlayAnswer(reply)).toEqual(reply)
    }
  )

  const rejected: unknown[] = [
    null,
    undefined,
    'true',
    0,
    {},
    // A route Play never hands on (native, a live monitor, setup) is not a hand-off.
    { route: { kind: 'native' }, flightId: FLIGHT },
    {
      route: { kind: 'bottle-monitor-live', phase: 'running' },
      flightId: FLIGHT
    },
    { route: { kind: 'bottle-setup-required' }, flightId: FLIGHT },
    // A flight id that is not 32 lowercase hex digits.
    { route: { kind: 'bottled-steam' }, flightId: 7 },
    { route: { kind: 'bottled-steam' }, flightId: FLIGHT.toUpperCase() },
    { route: { kind: 'bottled-steam' } },
    // A member of the wrong type, and an unknown member.
    {
      route: { kind: 'bridge', bottle: 'B', retryAfterFailure: 'no' },
      flightId: FLIGHT
    },
    { route: { kind: 'bottled-steam', extra: 1 }, flightId: FLIGHT },
    { route: { kind: 'bottled-steam' }, flightId: FLIGHT, extra: 1 },
    // A pre-flight of an unknown kind, and a without-Steam input that is not the bridge arm's.
    {
      route: { kind: 'crossover-required', preflight: { kind: 'weird' } },
      flightId: FLIGHT
    },
    {
      route: {
        kind: 'bridge-without-steam',
        input: {
          appId: '400',
          host: 'darwin',
          kind: 'mac-native',
          installPath: '/x',
          buildid: ''
        },
        once: false
      },
      flightId: FLIGHT
    }
  ]

  it.each(
    rejected.map((reply) => [JSON.stringify(reply) ?? 'undefined', reply])
  )('rejects %s with an error naming the op and no value', (_name, reply) => {
    const error = rejectionOf(() => replies.parsePlayAnswer(reply))
    expect(error.message).toBe(
      'steamlaunch_play: the reply does not have the documented shape'
    )
  })

  it('names the op it parses for', () => {
    expect(
      rejectionOf(() =>
        replies.parsePlayAnswer(null, 'steamlaunch_launch_without_steam_once')
      ).message
    ).toMatch(/^steamlaunch_launch_without_steam_once: /)
  })
})
