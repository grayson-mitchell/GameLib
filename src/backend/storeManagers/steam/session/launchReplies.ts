import { z } from 'zod'

/**
 * The strict parsers for what the `steamlaunch_*` ops answer (`launchShims.ts`, Phase 90.2, 90.2-23, D-23). Each reads
 * the `unknown` a shim's one `requestRustInvoke` resolves to against the shape `gamelib-steamlaunch` serializes
 * (`ops.rs` and the `to_json` of each answer), and returns it typed.
 *
 * Unlike the 90.1 narrowers (`installReplies.ts`), these never substitute a default (T-90.2-52): a reply that fails its
 * schema is an `Error` the shim rejects with, so a drifted Rust contract fails loudly at the router instead of reading
 * as a "not launched". The error names the op only, never a value from the reply (a path can ride in one, T-28-04).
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
