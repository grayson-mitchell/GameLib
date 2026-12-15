/**
 * The `steamRemoveAllCopies` handler's body (Phase 96.3, 96.3-12, STM-04): the remove-all-copies sweep runs in Rust
 * (`steambridge_remove_all_copies`), and this is the part of it that only the TS can do. A native channel cannot read the
 * other stores' known installs, the protected roots or the bottle settings, so the sidecar registration stays as a thin
 * handler (PD-06) that gathers those facts and makes the one Rust call. The facts are the ones the retired TS sweep's
 * `steamSafetyRequest`, `pollRootsFor` and `bridgeRemovalFacts` read, in the same shape the bridge uninstall sends them.
 *
 * Scheduled: `deletedBy: 98`. The facts gatherers (`collectKnownInstalls`, `protectedRootsFor`, the poll roots) are 98's, and
 * the file goes with them, when the channel moves native.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import { knownInstallKey } from 'backend/safety/knownInstalls'
import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { bridgeRemovalFacts } from './bridgeBottleLifecycle'
import { NUMERIC_APP_ID } from './gameConstants'
import { isBridgeAuthoritativeForInstallState } from './library/installRoot'
import { pollRootsFor } from './pollRust/rustSteamPoll'
import { steambridgeRemoveAllCopies } from './session/bridgeShims'
import {
  parseRemoveAllCopiesReply,
  type RemoveAllCopiesReply
} from './session/bridgeReplies'

/** What the handler reads: the deps of its three readers, and the Rust transport. */
type RemoveAllCopiesDeps = RustInvokeDeps &
  Parameters<typeof pollRootsFor>[0] &
  Parameters<typeof isBridgeAuthoritativeForInstallState>[0] &
  Parameters<typeof bridgeRemovalFacts>[0]

/** The category word of a failure, or `unknown`; never a path or a message that could carry one. */
function failureWord(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error)
  return /^[a-z0-9_:-]{1,64}$/i.test(text) ? text : 'unknown'
}

/**
 * The guard facts the safety pre-check and the per-game bottle removal both decide on. When a reader throws (a manager
 * could not be read) the facts are the refusing ones: `knownInstalls: null` stays unknown, so Rust's guard refuses every
 * copy and the bottle, which is what the TS sweep did when `steamSafetyRequest` threw for each copy (each counted refused).
 */
function sweepRemovalFacts(deps: RemoveAllCopiesDeps, appName: string) {
  try {
    return { ...bridgeRemovalFacts(deps, appName) }
  } catch (error) {
    logWarning(
      `sweepInstallCopies: the removal facts could not be read for appId ${appName}, so every copy will be refused (${failureWord(error)})`,
      LogPrefix.Steam
    )
    return {
      knownInstalls: null,
      selfKey: knownInstallKey('steam', appName),
      protectedRoots: [] as string[],
      protectedNames: [] as string[]
    }
  }
}

/**
 * Sweeps every install copy of `appName` in Rust and answers `{ removed, refused, error? }`. `appName` arrives from the
 * renderer over IPC and is untrusted: a non-string or non-numeric one answers `invalid appId` before anything is read or
 * sent. Never throws: roots that cannot be read, a rejection from Rust (a sweep or uninstall of the same app already
 * running included) and an unreadable answer are all `sweep failed`.
 */
export async function sweepSteamInstallCopies(
  deps: RemoveAllCopiesDeps,
  appName: unknown
): Promise<RemoveAllCopiesReply> {
  if (typeof appName !== 'string' || !NUMERIC_APP_ID.test(appName)) {
    logWarning(
      'sweepInstallCopies: rejected non-string or non-numeric appName',
      LogPrefix.Steam
    )
    return { removed: 0, refused: 0, error: 'invalid appId' }
  }
  let observe: {
    roots: ReturnType<typeof pollRootsFor>
    bridgeAuthoritative: boolean
  }
  try {
    observe = {
      roots: pollRootsFor(deps, appName, 'native'),
      bridgeAuthoritative: isBridgeAuthoritativeForInstallState(deps, appName)
    }
  } catch (error) {
    logWarning(
      `sweepInstallCopies: the poll roots could not be read for appId ${appName} (${failureWord(error)})`,
      LogPrefix.Steam
    )
    return { removed: 0, refused: 0, error: 'sweep failed' }
  }
  return steambridgeRemoveAllCopies(deps, {
    appName,
    removal: sweepRemovalFacts(deps, appName),
    observe
  }).then(parseRemoveAllCopiesReply, (error: unknown) => {
    logWarning(
      `sweepInstallCopies: the Rust sweep did not answer for appId ${appName} (${failureWord(error)})`,
      LogPrefix.Steam
    )
    return parseRemoveAllCopiesReply(error)
  })
}
