import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import {
  RUST_STEAMBRIDGE_BOTTLE_DISCARD,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL,
  RUST_STEAMBRIDGE_BOTTLE_SETTLE,
  RUST_STEAMBRIDGE_BOTTLE_STOP,
  RUST_STEAMBRIDGE_DRM_PREFETCH,
  RUST_STEAMBRIDGE_HELPER_HOSTING,
  RUST_STEAMBRIDGE_INSTALL,
  RUST_STEAMBRIDGE_INSTALL_FINISH,
  RUST_STEAMBRIDGE_LAUNCH,
  RUST_STEAMBRIDGE_OTHER_SESSION,
  RUST_STEAMBRIDGE_PLACE_SHIM,
  RUST_STEAMBRIDGE_PLAY_HERE,
  RUST_STEAMBRIDGE_DIALOG_DISPLAYED,
  RUST_STEAMBRIDGE_REMOVE_ALL_COPIES,
  RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE,
  RUST_STEAMBRIDGE_SESSION_PHASE,
  RUST_STEAMBRIDGE_SESSION_STOP,
  RUST_STEAMBRIDGE_UNINSTALL,
  RUST_STEAMBRIDGE_UPDATE,
  RUST_STEAMBRIDGE_VERIFY,
  type RustInvokeChannel
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * The typed async shims over Rust's Steam bridge install ops (`gamelib-steambridge`, Phase 95). The bridge install
 * path moves into Rust across Phases 95 to 97; the TypeScript that survives until its own slice ports (the bridge launch
 * branch, the bridge queue hooks) reaches it only through these.
 *
 * Each shim is exactly one returned typed `requestRustInvoke(RUST_STEAMBRIDGE_*)` call (the 86 shape rule, enforced by
 * `steamServicesShimSchedule.test.ts`): no second call, no statement before it, arguments built only from the shim's
 * parameters. A rejection from Rust propagates; whether to fail soft is the caller's. Before the shell's boot every
 * channel answers `steambridge:not-ready`.
 *
 * A shim answers `Promise<unknown>`, the type of the transport; `bridgeReplies.ts` holds the narrower each caller reads
 * the reply through, which fails closed. No timer, no handle and nothing at load (the sidecar exit contract). The crate
 * never calls TS (D-03): nothing here is a listener.
 */

/** The one object a channel takes, as its zod tuple types it. */
type OpArgs<C extends RustInvokeChannel> = RustInvokeArgsOf<C>[0]

/**
 * The stop family of one app's own per-game bridge bottle in Rust (96.1-06; `steambridge_bottle_stop`): the TS shapes
 * (`endPerGameBridgeBottleSession` and `endPerGameBridgeBottleSessionWith`) ride one
 * channel, told apart by `mode`, and answer `{ killed }`; `parseBottleKilledReply` narrows it. The `stop` mode answers
 * `{ status, error? }`; its one TS caller, `stopPerGameBridgeBottle`, left in 96.2-18 when the user's Stop became the
 * session's (`steambridge_session_stop`), so only the crate's own session reads it. Callers until 97 ports them:
 * `bridge/drm/bottleProcesses.ts`, `bridge/drm/drmLaunchSetup.ts` and `bridge/overlay/launchOverlay.ts` (the two
 * end-of-session kills), which is why the shim goes with 97.
 */
export async function steambridgeBottleStop(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_BOTTLE_STOP>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_BOTTLE_STOP, [args])
}

/**
 * The creation of one app's own per-game bridge bottle in Rust (96.1-07; `steambridge_bottle_provision`): the CrossOver
 * `cxbottle --create` or a pinned fallback engine's create, the post-create kill and the engine marker, all Rust's. The
 * facts the crate cannot read itself ride as data (`fallbackSettings`, built-in arm only; `hintWineBins`). Answers `{ status, errorCode?,
 * error?, createdHere? }`; `parseBottleProvisionReply` narrows it. Its one caller is `provisionBridgeBottle`, for
 * `bridgeInstallDriver.ts`, until 96.4 ports the install driver.
 */
export async function steambridgeBottleProvision(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_BOTTLE_PROVISION>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_BOTTLE_PROVISION, [args])
}

/**
 * Ends a running provision by its cancel id (96.1-07; `steambridge_bottle_provision_cancel`), answering `{ cancelled }`.
 * `provisionBridgeBottle` sends it when the install's `AbortSignal` aborts mid-call, until 96.4 ports the install driver.
 */
export async function steambridgeBottleProvisionCancel(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL, [
    args
  ])
}

/**
 * Discards a bottle this process created for an install that was then aborted (96.1-07; `steambridge_bottle_discard`),
 * answering `{ removed }`; Rust removes only a bottle one of its provisions made. `discardNewBridgeBottle` is its one
 * caller, for `bridgeInstallDriver.ts`, until 96.4 ports the install driver.
 */
export async function steambridgeBottleDiscard(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_BOTTLE_DISCARD>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_BOTTLE_DISCARD, [args])
}

/**
 * The exit settle of one app's own per-game bridge bottle in Rust (96.1-06; `steambridge_bottle_settle`): `schedule` arms
 * the delayed idle-only reap and answers `{ scheduled }`, `cancel` drops it, waits for a reap already running and answers
 * `{ cancelled }`. `parseBottleSettleReply` narrows both. Rust schedules the exit settle in process (96.2-09); the one TS
 * caller is the early cancel in `bridgeBottleSettle.ts` that the launch gate makes before the Phase 97 head (97's).
 */
export async function steambridgeBottleSettle(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_BOTTLE_SETTLE>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_BOTTLE_SETTLE, [args])
}

/**
 * A bridge title's Windows launch executable, from the stored `.bridge.launchTarget` under the title's bridge bottle
 * (`resolveBridgeLaunchExe`'s stored arm: the offline arm and its last fallback). Answers `{ exe: string | null }`;
 * `parseResolveLaunchExeReply` narrows it.
 */
export async function steambridgeResolveLaunchExe(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE, [args])
}

/**
 * Places GameLib's `steam_api(64).dll` shim next to a bridge game's exe inside its bridge bottle (`placeShimForGame`: the
 * guards, the import scan, the coverage verdict, the withhold rules, the copy and the DRM stamp). The built shim paths are
 * the shell's, never an argument. Answers the `PlaceShimResult` object; `parsePlaceShimReply` narrows it and fails closed
 * to an `error` status.
 */
export async function steambridgePlaceShim(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_PLACE_SHIM>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_PLACE_SHIM, [args])
}

/**
 * Runs a game's whole bridge install in Rust (95.2: the depot install, the redistributable pass, the shim placement and
 * the DRM prefetch decision). Exactly one of `bottleSettings` and `redistSkipped` is sent; the bottle is never an
 * argument. Answers `{ result, drmPrefetch }`; `parseBridgeInstallReply` narrows it and fails closed to an install
 * error with no prefetch. The run is unbounded (it outlasts the long ceiling), so a caller that wants it ended calls
 * `steaminstall_cancel` by app id. The bridge install driver (95.2-15) calls it.
 */
export async function steambridgeInstall(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_INSTALL>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_INSTALL, [args])
}

/**
 * Sends the owed finish of a bridge install once the TS DRM tail has run (95.2). Answers `{ sent: true }`;
 * `parseInstallFinishReply` narrows it and answers false for anything else. The bridge install driver (95.2-15) calls it.
 */
export async function steambridgeInstallFinish(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_INSTALL_FINISH>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_INSTALL_FINISH, [args])
}

/**
 * Removes a bridge game's own per-game bridge bottle in Rust (95.3: the engine's guarded removal, then the owner's
 * uninstall observation when the bottle is removed or already absent). `removal` is the install's guard facts and
 * `observe` the roots the TS gathered; the bottle is never an argument. Answers `{ outcome }`
 * (`removed | absent | refused | error`); `parseBridgeUninstallReply` narrows it and fails closed to an error. A rejection
 * propagates: `steambridge_uninstall:observe-failed` means the removal ran and the observation did not. The run is long
 * (it outlasts the short ceiling). The bridge maintenance driver (95.3-14) calls it.
 */
export async function steambridgeUninstall(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_UNINSTALL>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_UNINSTALL, [args])
}

/**
 * Sweeps every install copy of one Steam title in Rust (96.3-12; `steambridge_remove_all_copies`): for each copy the safety
 * pre-check over the facts the TS gathered, the copy's removal and, for a bridge copy, the app's own per-game bottle through
 * the engine's guarded op, then the owner's one observation. `removal` is the guard facts (as `steambridgeUninstall` takes
 * them) and `observe` the poll roots every copy's ops use with `bridgeAuthoritative`; the bottle is never an argument. Answers
 * `{ removed, refused, error? }`; `parseRemoveAllCopiesReply` narrows it and fails closed to `sweep failed`. A rejection
 * propagates (`steambridge_uninstall:busy` is a sweep or uninstall of the same app already running). The run is unbounded (it
 * deletes whole install folders in turn). The `steamRemoveAllCopies` handler calls it until 98 moves the facts gatherer into
 * Rust.
 */
export async function steambridgeRemoveAllCopies(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_REMOVE_ALL_COPIES>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_REMOVE_ALL_COPIES, [args])
}

/**
 * Runs a bridge game's update in Rust (95.3: the context, the estimate, the disk check, the chunk-level delta job and the
 * shared follow-ups). The driver reads whether the game runs (`running`) and decides the redist engine settings before the
 * call: exactly one of `bottleSettings` and `redistSkipped` is sent, and the bottle is never an argument. Answers
 * `{ result, drmPrefetch }`; `parseBridgeUpdateReply` narrows it and fails closed to an install error with no prefetch.
 * The run is unbounded, so a caller that wants it ended calls `steaminstall_cancel` by app id, and it owes the
 * `steambridge_install_finish` once the DRM tail has run. The bridge maintenance driver (95.3-14) calls it.
 */
export async function steambridgeUpdate(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_UPDATE>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_UPDATE, [args])
}

/**
 * Runs a bridge game's verify in Rust (95.3: the context, the installed depots, the chunk-level verify job and the shared
 * follow-ups, always). The driver reads `running` and `busy` (the monitors and the in-flight table are TS-only) and
 * decides the redist engine settings before the call. Answers `{ outcome, ... , drmPrefetch }`;
 * `parseBridgeVerifyReply` narrows it and fails closed to an error. The run is unbounded, so a caller that wants it ended
 * calls `steaminstall_cancel` by app id. A verify owes no finish. The bridge maintenance driver (95.3-14) calls it.
 */
export async function steambridgeVerify(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_VERIFY>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_VERIFY, [args])
}

/**
 * Asks Rust whether any native helper is hosting a bridged game (96-17; `steambridge_helper_hosting`). Takes no argument and
 * answers `{ hosting }`; `parseHelperHostingReply` narrows it and reads anything but `{ hosting: false }` as hosting. The
 * sidecar's quit wiring (`bootstrap.ts`) calls it until 98.
 */
export async function steambridgeHelperHosting(
  rust: RustInvokeDeps
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_HELPER_HOSTING, [])
}

/**
 * One fresh other-session guard reading (96-17; `steambridge_other_session`), the DRM-mode launch's check: is another
 * session of the account playing? Answers `{ kind: 'playing', otherAppId } | { kind: 'clear' } | { kind: 'unknown',
 * reason }`; `parseOtherSessionReply` narrows it. The DRM-mode launch in `gameBridgeLaunch.ts` calls it until 97.
 */
export async function steambridgeOtherSession(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_OTHER_SESSION>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_OTHER_SESSION, [args])
}

/**
 * "Play here" (96-17; `steambridge_play_here`): disconnects the other device's Steam session so this Mac may claim the
 * play slot. The kick is account-wide and nothing is launched. Answers `{ ok: true, outcome } | { ok: false, reason }`;
 * `parsePlayHereReply` narrows it to the `ok` flag. The `steamPlayHere` registration calls it until 98.
 */
export async function steambridgePlayHere(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_PLAY_HERE>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_PLAY_HERE, [args])
}

/**
 * Asks Rust which phase one app's bridged session is in (96.2-12; `steambridge_session_phase`): the crate's session registry
 * is the one record of it. Answers `{ phase: 'starting' | 'running' | null }`, `null` for an app with no session;
 * `parseSessionPhaseReply` narrows it. `appId` must be a Steam appId (one to ten digits): the crate answers
 * `steambridge_session_phase:bad-args` for anything else, so a caller that holds a non-Steam id must not ask. The sync
 * readers of the TypeScript bridge state (96.2-18) await it once the bridge monitor is Rust's, until 97 takes the engine
 * facts of the 97 head (`engine/steamEngineDeps.ts`) into Rust.
 */
export async function steambridgeSessionPhase(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_SESSION_PHASE>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_SESSION_PHASE, [args])
}

/**
 * Launches one bridged game's session in Rust (96.2-12; `steambridge_launch`): the cfg write, the helper wait, the wine spawn
 * and the session's monitors, answered at the wine spawn and never when the game ends. Every path, setting and command
 * part rides as data the shell gathered; the strict tuple refuses an unknown member. Answers `{ started, generation?,
 * helper? }`; `parseLaunchReply` narrows it. `appId` must be a Steam appId (one to ten digits): the crate answers
 * `steambridge_launch:bad-args` for anything else. The run holds a worker through the helper wait and the shared-redist
 * installers, so the channel is unbounded. The launch body (`gameBridgeWineLaunch.ts`, 96.2-16) calls it until 97, whose
 * residue that file is.
 */
export async function steambridgeLaunch(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_LAUNCH>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_LAUNCH, [args])
}

/**
 * The user's Stop of one app's bridged session in Rust (96.2-12; `steambridge_session_stop`): the own-bottle stop, the helper,
 * the flag and the monitors. Answers `{ stopped }`, `false` when nothing of the bridge's was running;
 * `parseSessionStopReply` narrows it. `appId` must be a Steam appId (one to ten digits): the crate answers
 * `steambridge_session_stop:bad-args` for anything else. `stopBridgeSession` calls it from 96.2-18, as the router's
 * one-call adapter, until 98 cuts the router over.
 */
export async function steambridgeSessionStop(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_SESSION_STOP>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_SESSION_STOP, [args])
}

/**
 * Tells Rust the renderer has a dialog of the Rust head's on screen (97.3-05; `steambridge_dialog_displayed`): the
 * renderer's `dialogDisplayed` echo of a `head:` ack id. Rust settles the head's own ack for that id once and logs the
 * display. Resolves `{ confirmed }`: `true` when Rust was waiting on the id, `false` for a repeated, unknown or forged one;
 * rejects with Rust's category word for a malformed argument. The sidecar's `dialogDisplayed` handler is its one caller
 * until 98 moves that registration, and reads nothing from the reply.
 */
export async function steambridgeDialogDisplayed(
  rust: RustInvokeDeps,
  ackId: string
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_DIALOG_DISPLAYED, [{ ackId }])
}

/**
 * The DRM mode's install-time warm-up in Rust (97.1-11; `steambridge_drm_prefetch`, D-15): the CrossOver allowlist, the
 * compatibility runner, the Steam client component and the Valve client, so the first Play only stages the bottle. It is its
 * own op, separate from install and update. `{ appId, drmWrapper?, cegMarkers }` is the decision the install, update and
 * verify ops answered as `drmPrefetch`; the app folder is the shell's own and never an argument. Answers `{ status: 'ok' |
 * 'not-applicable' | 'error', step?, cause? }`; `parseDrmPrefetchReply` narrows it. The channel is unbounded (the downloads
 * are long). The install driver (`bridgeInstallDriver.ts`) and the maintenance driver (`bridgeMaintenanceDriver.ts`) call it
 * until 98.
 */
export async function steambridgeDrmPrefetch(
  rust: RustInvokeDeps,
  args: OpArgs<typeof RUST_STEAMBRIDGE_DRM_PREFETCH>
): Promise<unknown> {
  return rust.requestRustInvoke(RUST_STEAMBRIDGE_DRM_PREFETCH, [args])
}
