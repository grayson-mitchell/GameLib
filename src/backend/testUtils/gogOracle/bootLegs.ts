/**
 * The three GOG boot legs the sidecar's `bootstrap.ts` ran until 92.1-10 (D-17), kept here only so the presence and playtime oracle
 * (`presencePlaytime.oracle.test.ts`) can keep replaying the TypeScript behaviour its goldens record: the stranded playtime lock
 * clear, the queued playtime drain and the presence set, each as the boot called it. Rust owns all three now (`playtime::
 * clear_stranded_lock` inside the boot init, `playtime::drain_when_online`, `presence::set_when_online`); the boot calls none of
 * these. 92.1-16 deletes this file with the rest of `gogOracle/`.
 */
import type { OnlineMonitor } from 'backend/online_monitor'
import type { GlobalConfigSlice } from 'backend/config'
import type { StoreManagers, Stores } from 'backend/services/types'
import type { GOGPresenceDeps } from 'backend/storeManagers/gog/presence'
import gogPresence from 'backend/storeManagers/gog/presence'
import { logDebug, logWarning, LogPrefix } from 'backend/logger'

/** The stranded `lock` sentinel clear: a lock left by an interrupted sync is deleted, with a warning. */
export function clearStrandedPlaytimeSyncLock(deps: {
  playtimeSyncQueue: Stores['gog']['playtimeSyncQueue']
}): void {
  const { playtimeSyncQueue } = deps
  try {
    if (!playtimeSyncQueue.has('lock')) {
      return
    }
    playtimeSyncQueue.delete('lock')
    logWarning(
      '[bootstrap] Cleared a stranded GOG playtime sync lock left by an interrupted sync',
      LogPrefix.Backend
    )
  } catch (error) {
    logWarning(
      `[bootstrap] clearStrandedPlaytimeSyncLock() failed: ${String(error)}`,
      LogPrefix.Backend
    )
  }
}

/** The queued playtime drain: skipped (with a debug line) when playtime sync is disabled, otherwise run once when online. */
export function syncQueuedPlaytimeWhenOnline(deps: {
  managers: Pick<StoreManagers, 'library'>
  config: Pick<GlobalConfigSlice, 'getSettings'>
  onlineMonitor: Pick<OnlineMonitor, 'runOnceWhenOnline'>
}): void {
  const { runOnceWhenOnline } = deps.onlineMonitor
  const library = deps.managers.library
  try {
    const settings = deps.config.getSettings()
    if (settings.disablePlaytimeSync) {
      logDebug('Skipping playtime sync queue upload - playtime sync disabled', {
        prefix: LogPrefix.Backend
      })
      return
    }
    runOnceWhenOnline(() => {
      try {
        library['gog'].syncQueuedPlaytime().catch((error: unknown) => {
          logWarning(
            `[bootstrap] syncQueuedPlaytimeWhenOnline: syncQueuedPlaytime() failed: ${String(error)}`,
            LogPrefix.Backend
          )
        })
      } catch (error) {
        logWarning(
          `[bootstrap] syncQueuedPlaytimeWhenOnline: callback failed: ${String(error)}`,
          LogPrefix.Backend
        )
      }
    })
  } catch (error) {
    logWarning(
      `[bootstrap] syncQueuedPlaytimeWhenOnline: could not be started: ${String(error)}`,
      LogPrefix.Backend
    )
  }
}

/** The presence set, run once when online (the call is a property access on the default export, resolved at call time). */
export function setGogPresenceWhenOnline(deps: GOGPresenceDeps): void {
  const { runOnceWhenOnline } = deps.onlineMonitor
  try {
    runOnceWhenOnline(() => {
      try {
        gogPresence.setPresence(deps).catch((error: unknown) => {
          logWarning(
            `[bootstrap] setGogPresenceWhenOnline: gogPresence.setPresence(deps) failed: ${String(error)}`,
            LogPrefix.Backend
          )
        })
      } catch (error) {
        logWarning(
          `[bootstrap] setGogPresenceWhenOnline: callback failed: ${String(error)}`,
          LogPrefix.Backend
        )
      }
    })
  } catch (error) {
    logWarning(
      `[bootstrap] setGogPresenceWhenOnline: could not be started: ${String(error)}`,
      LogPrefix.Backend
    )
  }
}
