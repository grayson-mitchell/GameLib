import type { AppRuntimeSlice } from '../appRuntime'
import type { RustInvokeDeps } from '../host/rustInvokeDeps'
import { logDebug, logError, LogPrefix } from '../logger'
import { wineReleasesInfoReady } from '../enginewine/wineManager'

/**
 * The `releasesInfoReady` listener, all that is left of the engine and wine resolvers (Phase 87, D-23): every wine
 * channel is native (98.1-12 to 98.1-14). `utils/releases.ts` still emits the event, so Phase 98.4 deletes the two
 * together.
 */
export type WineReleasesListenerDeps = RustInvokeDeps &
  AppRuntimeSlice<'events'>

/** Subscribes the wine releases check, once per boot, from `handlers.ts` (pinned by `registrationOncePerBoot.test.ts`). */
export function registerWineReleasesListener(
  deps: WineReleasesListenerDeps
): void {
  // A `releasesInfoReady` event (a wine-release refresh finished) checks the stored lists: a backend event, not an
  // IPC channel, and the sidecar has no other init path that subscribes, so omitting it would silently drop the wine
  // list refresh with nothing failing (T-34.5-16). The check runs in Rust (`wine_releases_info_ready`, 87-20, D-15); a
  // rejected call (the shell refused it, or the transport failed) is logged, never an unhandled rejection.
  deps.appRuntime.events.on('releasesInfoReady', (releasesInfo) => {
    logDebug('Releases info ready, checking wine releases', LogPrefix.Backend)
    wineReleasesInfoReady(deps, releasesInfo).catch((error: unknown) =>
      logError(['Wine releases check failed', error], LogPrefix.WineDownloader)
    )
  })
}
