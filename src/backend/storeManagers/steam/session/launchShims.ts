import type { InstallArgs } from 'common/types'
import {
  RUST_STEAMLAUNCH_ENRICH,
  RUST_STEAMLAUNCH_INSTALL,
  RUST_STEAMLAUNCH_PLAY
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import {
  parseEnrichAnswer,
  parseInstallAnswer,
  parsePlayAnswer
} from './launchReplies'

/**
 * The typed async shims over Rust's Steam launch, adoption and route ops (`gamelib-steamlaunch`, Phase 90.2, 90.2-23,
 * D-23). The Steam launch, the install and uninstall routes, the route reads and the metadata
 * enrichment are Rust's; the router (90.2-24) reaches them only through these until `LibraryManager.getGame`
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
 * One press of Play (`dispatchSteamLaunch`): the launch's boolean. The flight is Rust's own; no id travels.
 */
export async function steamlaunchPlay(rust: RustInvokeDeps, appId: string) {
  return parsePlayAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_PLAY, [{ appId }])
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
 * `fetchMetadataIfNeeded` for one game, in Rust: joined a fetch in flight, refused, settled, or no library entry.
 */
export async function steamlaunchEnrich(rust: RustInvokeDeps, appId: string) {
  return parseEnrichAnswer(
    await rust.requestRustInvoke(RUST_STEAMLAUNCH_ENRICH, [{ appId }])
  )
}
