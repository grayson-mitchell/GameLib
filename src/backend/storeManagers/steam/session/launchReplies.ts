import { z } from 'zod'
import type { DirectLaunchInput } from '../directLaunch/directLaunchVerdict'

/**
 * The strict parsers for what the `steamlaunch_*` ops answer (`launchShims.ts`, Phase 90.2, 90.2-23, D-23). Each reads
 * the `unknown` a shim's one `requestRustInvoke` resolves to against the shape `gamelib-steamlaunch` serializes
 * (`ops.rs` and the `to_json` of each answer), and returns it typed.
 *
 * Unlike the 90.1 narrowers (`installReplies.ts`), these never substitute a default (T-90.2-52): a reply that fails its
 * schema is an `Error` the shim rejects with, so a drifted Rust contract fails loudly at the router instead of reading
 * as a refusal or a "not launched". Objects are strict (an unknown member fails the reply too), and the error names the
 * op only, never a value from the reply (a path can ride in one, T-28-04).
 *
 * Each parser is a `reply` row in `steamLaunchShimSchedule.test.ts`, deleted with its shim (98). Pure functions: no
 * timer, no handle and nothing at load (the sidecar exit contract).
 */

/** Parses `reply` with `schema`, or throws `<op>: ...` naming no value from it. */
function strict<T>(op: string, schema: z.ZodType<T>, reply: unknown): T {
  const parsed = schema.safeParse(reply)
  if (!parsed.success) {
    throw new Error(`${op}: the reply does not have the documented shape`)
  }
  return parsed.data
}

/** A launch flight id as the funnel mints it: 32 lowercase hex digits. */
const flightId = z.string().regex(/^[0-9a-f]{32}$/)

/** The engine's CrossOver pre-flight (`CrossoverPreflight`, `gamelib-engine` `preflight.rs` `to_value`). */
const crossoverPreflight = z.discriminatedUnion('kind', [
  z.strictObject({
    kind: z.literal('healthy'),
    binDir: z.string(),
    build: z.string().nullable(),
    trialDaysRemaining: z.number().nullable()
  }),
  z.strictObject({
    kind: z.literal('expired'),
    binDir: z.string(),
    build: z.string().nullable(),
    daysAgo: z.number()
  }),
  z.strictObject({
    kind: z.literal('broken'),
    binDir: z.string().nullable(),
    build: z.string().nullable(),
    detail: z.string(),
    inconclusive: z.literal(true).optional()
  }),
  z.strictObject({ kind: z.literal('missing'), detail: z.string() })
])

/** The routes Play hands the TS bridge branch (`play.rs` `route_json`: bridge, bottled Steam, CrossOver required). */
const handedRoute = [
  z.strictObject({
    kind: z.literal('bridge'),
    bottle: z.string(),
    retryAfterFailure: z.boolean()
  }),
  z.strictObject({ kind: z.literal('bottled-steam') }),
  z.strictObject({
    kind: z.literal('crossover-required'),
    preflight: crossoverPreflight
  })
] as const

/** The bridge arm of "Launch without Steam" (`direct.rs` `BridgeHandoff::to_json`): the TS `DirectLaunchInput`. */
const bridgeLaunchInput = z.strictObject({
  appId: z.string(),
  host: z.enum(['darwin', 'linux', 'win32']),
  kind: z.literal('bridge'),
  installPath: z.string(),
  buildid: z.string()
}) satisfies z.ZodType<DirectLaunchInput>

/** A Play hand-off (`play.rs` `Handoff::to_json`). */
const playHandoff = z.discriminatedUnion('kind', [
  ...handedRoute,
  z.strictObject({
    kind: z.literal('bridge-without-steam'),
    input: bridgeLaunchInput,
    once: z.boolean()
  })
])

/**
 * What a Play answers (`play.rs` `PlayAnswer::to_json`): the launch's own boolean (started or already live, or the
 * value a joined leader settled), or the flight handed to the TS bridge branch, which ends `flightId` through
 * `launch_flight_end`.
 */
const playAnswer = z.union([
  z.boolean(),
  z.strictObject({ route: playHandoff, flightId })
])

/** Parses `steamlaunch_play` (and `steamlaunch_launch_without_steam_once`, which answers the same). */
export function parsePlayAnswer(
  reply: unknown,
  op = 'steamlaunch_play'
): z.infer<typeof playAnswer> {
  return strict(op, playAnswer, reply)
}
