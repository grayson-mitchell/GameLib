import type { InstallArgs } from 'common/types'
import {
  RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT,
  RUST_STEAMLAUNCH_ENRICH,
  RUST_STEAMLAUNCH_INSTALL,
  RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE,
  RUST_STEAMLAUNCH_PLAY,
  RUST_STEAMLAUNCH_ROUTE,
  RUST_STEAMLAUNCH_STOP,
  RUST_STEAMLAUNCH_UNINSTALL,
  RUST_STEAMLAUNCH_UPDATE
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { gatherRemovalFacts } from '../router/uninstallFacts'
import {
  parseDirectLaunchVerdictAnswer,
  parseEnrichAnswer,
  parseInstallAnswer,
  parsePlayAnswer,
  parseRouteAnswer,
  parseStopAnswer,
  parseUninstallAnswer,
  parseUpdateAnswer,
  type SteamLaunchRouteOp
} from './launchReplies'

/**
 * The typed async shims over Rust's Steam launch, adoption and route ops (`gamelib-steamlaunch`, Phase 90.2, 90.2-23,
 * D-23). The Steam launch, Stop, the install, uninstall and update routes, the route reads, the direct-launch verdict and
 * the metadata enrichment are Rust's; the router (90.2-24) reaches them only through these until `LibraryManager.getGame`
 * goes (98).
 *
 * Each shim is one `requestRustInvoke(RUST_STEAMLAUNCH_*)` call and one strict parse of its answer (`launchReplies.ts`),
 * returned: no statement before it, arguments built only from the shim's parameters (`steamLaunchShimSchedule.test.ts`
 * pins the shape). A rejection from Rust propagates, and so does a reply that fails its parse: no shim answers a default
 * (T-90.2-52). Before the shell's boot every channel answers `steamlaunch:not-ready`.
 *
 * Each shim is a `rust-shim` row in `steamLaunchShimSchedule.test.ts`, `deletedBy: 98`. No timer, no handle and nothing
 * at load (the sidecar exit contract).
 */

/**
 * One press of Play (`dispatchSteamLaunch`): the launch's boolean, or the flight handed to the TS bridge branch.
 * `flightId` is the late-Steam-DRM fallback's: an adopted flight of this app the TS bridge arm still holds.
 */
export async function steamlaunchPlay(
  rust: RustInvokeDeps,
  appId: string,
  flightId?: string
) {
  return parsePlayAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_PLAY, [
      flightId === undefined ? { appId } : { appId, flightId }
    ])
  )
}

/**
 * The refused-restart notice's one-shot "Launch without Steam" (`dispatchSteamLaunchWithoutSteamOnce`): the Play
 * answer. A verdict that does not apply answers `false` and launches nothing (no Steam fallback).
 */
export async function steamlaunchLaunchWithoutSteamOnce(
  rust: RustInvokeDeps,
  appId: string
) {
  return parsePlayAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE, [
      { appId }
    ]),
    'steamlaunch_launch_without_steam_once'
  )
}

/**
 * One phase of the non-bridge half of `SteamGame.stop()`: `before-bridge` (an install abort, a delegated cancel, a
 * direct-launch kill, or nothing stopped) and `after-bridge` (the Steam-launched stop and its `done` frame).
 */
export async function steamlaunchStop(
  rust: RustInvokeDeps,
  appId: string,
  phase: 'before-bridge' | 'after-bridge'
) {
  return parseStopAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_STOP, [{ appId, phase }])
  )
}

/**
 * The install route of `SteamGame.install()` with the renderer's `InstallArgs`: the install's result, or the bridge or
 * bottle route the TS half runs. Either answer says whether a demoted native copy is left for the TS to remove.
 */
export async function steamlaunchInstall(
  rust: RustInvokeDeps,
  appId: string,
  args: InstallArgs
) {
  return parseInstallAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_INSTALL, [
      { appId, args: { ...args } }
    ])
  )
}

/**
 * The uninstall route of `SteamGame.uninstall()`, over the removal facts only the TS holds (`gatherRemovalFacts`,
 * 90.2-19): the uninstall's `ExecResult`, or the bridge or bottle removal the TS half runs.
 */
export async function steamlaunchUninstall(
  rust: RustInvokeDeps,
  appId: string,
  facts: ReturnType<typeof gatherRemovalFacts>
) {
  return parseUninstallAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_UNINSTALL, [
      { appId, facts: { ...facts } }
    ])
  )
}

/**
 * The update route of `SteamGame.update()`: the update's result, or the bridge update the TS runs. `optInDlc` is an
 * opt-in DLC change (never unattended).
 */
export async function steamlaunchUpdate(
  rust: RustInvokeDeps,
  appId: string,
  unattended: boolean,
  optInDlc?: string[]
) {
  return parseUpdateAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_UPDATE, [
      optInDlc === undefined
        ? { appId, unattended }
        : { appId, unattended, optInDlc }
    ])
  )
}

/**
 * One route read for `op` (`launch`, `install`, `uninstall`, `update`, `repair`, `move`, `bridge-route`,
 * `bottle-eligible`, `is-native`), answered in that read's shape. `windowsBuildChosen` is the `bridge-route` read's
 * alone; the crate refuses it on any other.
 */
export async function steamlaunchRoute<Op extends SteamLaunchRouteOp>(
  rust: RustInvokeDeps,
  appId: string,
  op: Op,
  windowsBuildChosen?: boolean
) {
  return parseRouteAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_ROUTE, [
      windowsBuildChosen === undefined
        ? { appId, op }
        : { appId, op, windowsBuildChosen }
    ]),
    op
  )
}

/**
 * Whether a Mac-native copy can launch without Steam: the verdict, or a bridge install the router asks the TS bridge
 * arm about with the input Rust handed back.
 */
export async function steamlaunchDirectLaunchVerdict(
  rust: RustInvokeDeps,
  appId: string
) {
  return parseDirectLaunchVerdictAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT, [
      { appId }
    ])
  )
}

/**
 * `fetchMetadataIfNeeded` for one game, in Rust: joined a fetch in flight, refused, settled, or no library entry.
 */
export async function steamlaunchEnrich(rust: RustInvokeDeps, appId: string) {
  return parseEnrichAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_ENRICH, [{ appId }])
  )
}
