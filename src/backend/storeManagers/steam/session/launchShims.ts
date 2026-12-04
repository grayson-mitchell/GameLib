import { RUST_STEAMLAUNCH_PLAY } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { parsePlayAnswer } from './launchReplies'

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
