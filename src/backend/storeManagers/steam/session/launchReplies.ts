import { z } from 'zod'
import type { InstallResult } from 'common/types/game_manager'
import type { BottleOrBridgeRoute } from '../bottleInstallRoute'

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

/**
 * What a Play answers (`play.rs` `PlayAnswer::to_json`): the launch's own boolean (started or already live, or the
 * value a joined leader settled). The bridge head runs in Rust, so no hand-off rides the answer (97.3-09).
 */
const playAnswer = z.boolean()

/** Parses `steamlaunch_play`. */
export function parsePlayAnswer(reply: unknown): z.infer<typeof playAnswer> {
  return strict('steamlaunch_play', playAnswer, reply)
}

// ---------------------------------------------------------------------------------------------------------------------
// The install, uninstall and update routes
// ---------------------------------------------------------------------------------------------------------------------

/** One TS `InstallResult` as the crate narrows it (`install_route.rs` `narrow_install_result`). */
const installResult = z.strictObject({
  status: z.enum(['done', 'error', 'abort']),
  error: z.string().optional(),
  deferredToSetup: z.boolean().optional(),
  installdirFallbackUsed: z.boolean().optional(),
  errorAction: z.enum(['retry', 'signIn', 'none']).optional(),
  handedOffToSteam: z.boolean().optional()
}) satisfies z.ZodType<InstallResult>

/**
 * What an install answers (`install_route.rs` `InstallAnswer::to_json`): the install ran (or was refused) here, which
 * since 96.3-13 includes the bottled depot install, the route notice and the bottle setup request, or the bridge install
 * the TS half runs (`installBottleOrBridge`, which takes the route answer as is). Either way `nativeOrphan`: a demoted
 * native copy (`removeDemotedNativeOrphan`). The install wire has no `bottle` route, no `notice` and no
 * `targetSteamappsDir`; the route READ union below still does (`route.rs` answers every kind).
 */
const installAnswer = z.union([
  z.strictObject({ result: installResult, nativeOrphan: z.boolean() }),
  z.strictObject({
    route: z.literal('bridge'),
    forceWindowsViaBottle: z.boolean(),
    nativeOrphan: z.boolean()
  }) satisfies z.ZodType<BottleOrBridgeRoute & { nativeOrphan: boolean }>
])

/** Parses `steamlaunch_install`. */
export function parseInstallAnswer(
  reply: unknown
): z.infer<typeof installAnswer> {
  return strict('steamlaunch_install', installAnswer, reply)
}

// ---------------------------------------------------------------------------------------------------------------------
// The enrichment
// ---------------------------------------------------------------------------------------------------------------------

/**
 * What an enrichment answers (`ops.rs`): `joined` a fetch in flight, `refused` (a non-numeric appId), `settled`, or
 * `no-entry` when the owner holds no library entry for the app.
 */
const enrichAnswer = z.enum(['joined', 'refused', 'settled', 'no-entry'])

/** Parses `steamlaunch_enrich`. */
export function parseEnrichAnswer(
  reply: unknown
): z.infer<typeof enrichAnswer> {
  return strict('steamlaunch_enrich', enrichAnswer, reply)
}
