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
  const accepted: unknown[] = [true, false]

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
    // 97.3-09: the bridge head is Rust's, so Play no longer hands a route and flight to the TS.
    {
      route: { kind: 'bridge', bottle: 'B', retryAfterFailure: false },
      flightId: FLIGHT
    },
    {
      route: {
        kind: 'bridge-without-steam',
        input: {
          appId: '400',
          host: 'darwin',
          kind: 'bridge',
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
})

/**
 * One parser's table: every accepted reply parses to itself, every rejected one throws `<op>: ...` and nothing else.
 * Shared by the parsers below so each one's whole accepted and rejected set is visible in one place.
 */
function parserTable(
  label: string,
  parse: (reply: unknown) => unknown,
  op: string,
  accepted: readonly unknown[],
  rejected: readonly unknown[]
): void {
  describe(label, () => {
    it.each(accepted.map((reply) => [JSON.stringify(reply), reply]))(
      'accepts %s unchanged',
      (_name, reply) => {
        expect(parse(reply)).toEqual(reply)
      }
    )
    it.each(
      [null, undefined, 'x', 1, {}, [], ...rejected].map((reply) => [
        JSON.stringify(reply) ?? 'undefined',
        reply
      ])
    )('rejects %s', (_name, reply) => {
      expect(rejectionOf(() => parse(reply)).message).toBe(
        `${op}: the reply does not have the documented shape`
      )
    })
  })
}

parserTable(
  'parseEnrichAnswer',
  replies.parseEnrichAnswer,
  'steamlaunch_enrich',
  ['joined', 'refused', 'settled', 'no-entry'],
  ['done', true]
)
