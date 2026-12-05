import type { SteamLibrariesDeps } from 'backend/utils'
import type { FrontendMessageDeps } from '../../../host/frontendMessage'
import type { NotifyDeps } from '../../../dialog/dialog'
import type { AcfSource, SteamStoresDeps } from './installRoot'
import type { SteamLibraryStateDeps } from 'backend/services/types'
import type { BottleSettingsDeps } from '../bottle'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { steamlibUninstallObserve } from '../mirror/libraryShims'

// 90.1-24: `startUninstallPolling` and its companion `stopUninstallPolling` are deleted with their last caller
// (`gameUninstall.ts`): the poll start after a `steam://uninstall` hand-off is Rust's (`uninstall.rs`). The poll itself
// was already Rust's (Phase 80 D-01).

/** The stores plus the config and notification slices the uninstall poll reads. */
export type UninstallPollDeps = SteamStoresDeps &
  SteamLibrariesDeps &
  BottleSettingsDeps &
  SteamLibraryStateDeps &
  NotifyDeps &
  FrontendMessageDeps

/**
 * One uninstall polling tick for appId on `source`'s root (Phase 89, D-01, D-10). The look itself is the owner's
 * `uninstall_observe` op: Rust reads the manifest on `source` and every other known root, flips the library entry to
 * not-installed when none holds a copy (or re-resolves the install to a surviving copy and keeps the badge), sends the
 * `gameStatusUpdate` (`done` or `uninstalling`), clears a forced-Windows verdict on a confirmed-absent bottle or bridge
 * tick, and ignores a tick whose read learned nothing. What it announces (quick 261203-qap): a surviving copy on
 * another root gets the "copy survives" notice whether or not the library holds an entry, and a SizeOnDisk that is
 * empty or not a number leaves the entry with no install_size (quick 261204-qz4); a confirmed full uninstall gets the
 * "Game Uninstalled" toast only when the owner holds an entry, and otherwise only the `done` status goes out. The
 * sidecar only supplies the TS-only inputs (the bottle roots and whether the bridge copy decides `is_installed`); the
 * shim applies the reply to the mirror before this resolves.
 * Install state is never optimistically flipped (D-02).
 * Exported for unit testing and for the callers that finish an uninstall through one last tick.
 */
export async function pollUninstallOnce(
  deps: UninstallPollDeps & RustInvokeDeps,
  appId: string,
  source: AcfSource = 'native'
): Promise<void> {
  await steamlibUninstallObserve(deps, appId, source)
}
