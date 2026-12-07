/**
 * The native uninstall's TS-only facts (Phase 90.2, 90.2-19, H8). Scheduled: `deletedBy: 95`. `nativeRemovalInputs`
 * moved unchanged out of `uninstallRouteShell.ts` (the 62-06 precedent: no behaviour change), so the router's
 * uninstall member is a branch plus this one call. Its last input, the bridge-authoritative read
 * (`isBridgeAuthoritativeForInstallState`), is 95's, so the file goes with it.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import {
  collectKnownInstalls,
  titleForKnownKey
} from 'backend/safety/knownInstalls'
import { protectedRootsFor } from 'backend/safety/protectedRoots'
import { isBridgeAuthoritativeForInstallState } from '../library/installRoot'
import { pollRootsFor } from '../pollRust/rustSteamPoll'

/** What `gatherRemovalFacts` reads: the deps of its four readers, and nothing else. */
type RemovalFactsDeps = Parameters<typeof collectKnownInstalls>[0] &
  Parameters<typeof pollRootsFor>[0] &
  Parameters<typeof isBridgeAuthoritativeForInstallState>[0] &
  Parameters<typeof protectedRootsFor>[0]

/**
 * The removal inputs only the TS holds (90.1-13): the native poll roots, whether the bridge copy decides
 * `is_installed`, every other store's installs with their titles (`null` when a manager could not be read) and the
 * protected roots from settings and app paths. The facts object `steaminstallUninstallNative` takes beside the appId
 * and mode.
 */
export function gatherRemovalFacts(deps: RemovalFactsDeps, appId: string) {
  const known = collectKnownInstalls(deps, { runner: 'steam', appName: appId })
  return {
    roots: pollRootsFor(deps, appId, 'native'),
    bridgeAuthoritative: isBridgeAuthoritativeForInstallState(deps, appId),
    knownInstalls:
      known?.map((install) => ({
        ...install,
        title: titleForKnownKey(deps, install.key) ?? null
      })) ?? null,
    protectedRoots: protectedRootsFor(deps)
  }
}
