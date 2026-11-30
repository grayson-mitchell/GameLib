import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { SendFrontendMessage } from 'backend/host/frontendMessage'
import {
  nextRunsForMeAfterSession,
  nextRunsForMeAfterUserToggle,
  runsForMeKey,
  type RunsForMeState
} from 'common/runsForMe'
import type { Runner } from 'common/types'
import type { Stores } from 'backend/services/types'

/** The store slice the runs-for-me map reads (66.1, R1). */
export interface RunsForMeDeps {
  stores: Pick<Stores, 'runsForMe'>
  sendFrontendMessage: SendFrontendMessage
}

const VALID_STATES: ReadonlySet<string> = Object.freeze(
  new Set(['auto', 'user-on', 'user-off'])
)

/**
 * The persisted map. Anything but a plain object (an array, null, a primitive)
 * is empty, and values outside the three-state set are dropped, so a
 * hand-edited store cannot leak garbage to the UI or into the next written
 * record (T-mkz-02).
 */
export function getRunsForMeMap(
  deps: RunsForMeDeps
): Record<string, RunsForMeState> {
  const raw: unknown = deps.stores.runsForMe.runsForMeStore.get('games', {})
  const out: Record<string, RunsForMeState> = {}
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return out
  for (const [key, value] of Object.entries(raw)) {
    if (typeof value === 'string' && VALID_STATES.has(value)) {
      out[key] = value as RunsForMeState
    }
  }
  return out
}

/**
 * The whole-record write: the already-read map with `key` set, written back as a unit (never `get('games.' + key)`:
 * dots in appNames). It reads nothing and pushes nothing, so a record reads the store once.
 */
function writeRecord(
  deps: RunsForMeDeps,
  map: Record<string, RunsForMeState>,
  key: string,
  state: RunsForMeState
): Record<string, RunsForMeState> {
  const next = { ...map, [key]: state }
  deps.stores.runsForMe.runsForMeStore.set('games', next)
  return next
}

/**
 * U-1: explicit user toggle. Wins over auto until toggled again. It reads the
 * store once; a push failure propagates to the caller.
 */
export function setRunsForMeByUser(
  deps: RunsForMeDeps,
  appName: string,
  runner: Runner,
  on: boolean
): Record<string, RunsForMeState> {
  const next = writeRecord(
    deps,
    getRunsForMeMap(deps),
    runsForMeKey(appName, runner),
    nextRunsForMeAfterUserToggle(on)
  )
  deps.sendFrontendMessage('runsForMeChanged', next)
  return next
}

/**
 * U-2: record a finished play session. Auto-sets once the session lasted the
 * threshold; never overrides a user choice. macOS only. Reads the store once
 * and passes the map down to the write. A push to the renderer that fails after
 * the record was kept is its own warning, not a failed record. Never throws: a
 * store failure must not break a game-stop path (T-mkz-03).
 */
export function recordPlaySession(
  deps: RunsForMeDeps,
  appName: string,
  runner: Runner,
  elapsedMs: number,
  platform: string = process.platform
): void {
  if (platform !== 'darwin') return
  let written: Record<string, RunsForMeState> | undefined
  try {
    const key = runsForMeKey(appName, runner)
    const map = getRunsForMeMap(deps)
    const current = map[key]
    const next = nextRunsForMeAfterSession(current, elapsedMs)
    if (next === current || next === undefined) return
    written = writeRecord(deps, map, key, next)
  } catch (error) {
    logWarning(
      `Runs for me: could not record play session for ${appName}: ${String(error)}`,
      LogPrefix.Backend
    )
    return
  }
  try {
    deps.sendFrontendMessage('runsForMeChanged', written)
  } catch (error) {
    logWarning(
      `Runs for me: recorded the play session for ${appName}, but could not push it to the renderer: ${String(error)}`,
      LogPrefix.Backend
    )
  }
  logInfo(
    `Runs for me: auto-set for ${appName} (${runner}) after ${Math.round(
      elapsedMs / 1000
    )}s of play`,
    LogPrefix.Backend
  )
}
