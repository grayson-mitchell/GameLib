import { z } from 'zod'
import type { ExecResult } from 'common/types'
import type { InstallResult } from 'common/types/game_manager'
import type { BottleOrBridgeRoute } from '../bottleInstallRoute'
import type { DirectLaunchVerdict } from '../bridge/directLaunchVerdictCore'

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

/** Parses `steamlaunch_play` (and `steamlaunch_launch_without_steam_once`, which answers the same). */
export function parsePlayAnswer(
  reply: unknown,
  op = 'steamlaunch_play'
): z.infer<typeof playAnswer> {
  return strict(op, playAnswer, reply)
}

// ---------------------------------------------------------------------------------------------------------------------
// Stop
// ---------------------------------------------------------------------------------------------------------------------

/** How a Steam-launched stop ended (`stop.rs` `StopOutcome::to_json`). */
const stopOutcome = z.discriminatedUnion('kind', [
  z.strictObject({ kind: z.literal('no-folder') }),
  z.strictObject({ kind: z.literal('no-process'), folder: z.string() }),
  z.strictObject({
    kind: z.literal('not-permitted'),
    folder: z.string(),
    pids: z.array(z.number().int().nonnegative())
  }),
  z.strictObject({
    kind: z.literal('stopped'),
    folder: z.string(),
    termed: z.array(z.number().int().nonnegative()),
    killed: z.array(z.number().int().nonnegative())
  }),
  z.strictObject({ kind: z.literal('failed'), error: z.string() })
])

/**
 * What one Stop phase answers (`stop.rs` `PhaseResult::to_json`): before the bridge, `{ stopped: <by> }` (stopped here)
 * or `{ stopped: null }` (run the bridge half, then the after phase); after it, `{ outcome, doneSent }`.
 */
const stopAnswer = z.union([
  z.strictObject({
    stopped: z
      .enum(['install-aborted', 'delegated-cancelled', 'direct-killed'])
      .nullable()
  }),
  z.strictObject({ outcome: stopOutcome, doneSent: z.boolean() })
])

/** Parses `steamlaunch_stop`. */
export function parseStopAnswer(reply: unknown): z.infer<typeof stopAnswer> {
  return strict('steamlaunch_stop', stopAnswer, reply)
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

/** One TS `ExecResult` as the crate narrows it (`adoption.rs` `parseExecReply`, `clearPendingAdoption` consumed). */
const execResult = z.strictObject({
  stdout: z.string(),
  stderr: z.string(),
  fullCommand: z.string().optional(),
  error: z.string().optional(),
  abort: z.boolean().optional(),
  handedOffToSteam: z.boolean().optional(),
  refused: z.boolean().optional(),
  failed: z.boolean().optional()
}) satisfies z.ZodType<ExecResult>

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

/**
 * What an uninstall answers (`uninstall_route.rs` `UninstallAnswer::to_json`): the uninstall ran (or was refused) in
 * Rust, which since 96.3-11 includes a title in the GameLibSteam bottle and the unprovisioned bottle's setup request,
 * or the bridge bottle the TS half removes from.
 */
const uninstallAnswer = z.union([
  z.strictObject({ result: execResult }),
  z.strictObject({ route: z.literal('bridge'), bottle: z.string() })
])

/** Parses `steamlaunch_uninstall`. */
export function parseUninstallAnswer(
  reply: unknown
): z.infer<typeof uninstallAnswer> {
  return strict('steamlaunch_uninstall', uninstallAnswer, reply)
}

/**
 * What an update answers (`update_route.rs` `UpdateAnswer::to_json`): the update ran (or was refused) here, or a bridge
 * update the TS hands back to Rust (`driveBridgeUpdate`, `bridgeMaintenanceDriver.ts`), unattended or with the opt-in DLC ids (strings, or null when none).
 */
const updateAnswer = z.union([
  z.strictObject({ result: installResult }),
  z.strictObject({
    route: z.literal('bridge'),
    unattended: z.boolean(),
    optInDlc: z.array(z.string().regex(/^\d+$/)).nullable()
  })
])

/** Parses `steamlaunch_update`. */
export function parseUpdateAnswer(
  reply: unknown
): z.infer<typeof updateAnswer> {
  return strict('steamlaunch_update', updateAnswer, reply)
}

// ---------------------------------------------------------------------------------------------------------------------
// The direct-launch verdict and the enrichment
// ---------------------------------------------------------------------------------------------------------------------

/** One computed verdict (`direct.rs` `Verdict::to_json`), the type the verdict cache and the renderer's view read. */
const directLaunchVerdict = z.discriminatedUnion('applies', [
  z.strictObject({
    applies: z.literal(true),
    kind: z.enum(['mac-native', 'bridge']),
    warning: z.enum(['none', 'steam-api', 'unknown']),
    launch: z.strictObject({
      binaryPath: z.string().optional(),
      args: z.array(z.string()),
      workingDir: z.string().optional()
    })
  }),
  z.strictObject({
    applies: z.literal(false),
    reason: z.enum([
      'host-unsupported',
      'route-unsupported',
      'not-installed',
      'steam-drm',
      'mac-arch-unsupported'
    ])
  })
]) satisfies z.ZodType<DirectLaunchVerdict>

/** What the direct-launch verdict answers (`ops.rs` `direct_verdict_json`): the verdict, answered in Rust. */
const directVerdictAnswer = z.strictObject({
  kind: z.literal('answered'),
  verdict: directLaunchVerdict
})

/** Parses `steamlaunch_direct_launch_verdict`. */
export function parseDirectLaunchVerdictAnswer(
  reply: unknown
): z.infer<typeof directVerdictAnswer> {
  return strict('steamlaunch_direct_launch_verdict', directVerdictAnswer, reply)
}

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
