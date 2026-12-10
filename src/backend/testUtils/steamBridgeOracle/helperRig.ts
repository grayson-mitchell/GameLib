/**
 * What is left of the Phase 96 helper oracle rig: the log capture the session-monitor oracle uses.
 *
 * 96-24 deleted the TypeScript helper (spawn, readiness, registry, other-session guard), so the scripted
 * long-lived runner, the scripted socket factory and the virtual-time drivers that recorded `helper_spawn` and
 * `helper_ready` went with their last caller (96-26 removed them). The goldens they wrote stay; `gamelib-steambridge`
 * replays them.
 *
 * `captureHelperLogs` reads the `logInfo` and `logWarning` mocks the oracle test installs with
 * `jest.mock('backend/logger', ...)`; the rig itself mocks nothing.
 */
import { logInfo, logWarning } from 'backend/logger'

/** One captured `backend/logger` call. */
export interface HelperLog {
  level: 'info' | 'warn'
  message: string
}

/**
 * The `{ level, message }` list of `logInfo` and `logWarning` calls since the last take, in call order
 * across the two. `logInfo` and `logWarning` must be the `jest.fn()`s of the test's `backend/logger` mock.
 */
export function captureHelperLogs(): { take(): HelperLog[] } {
  const info = logInfo as unknown as jest.Mock<unknown, [unknown]>
  const warn = logWarning as unknown as jest.Mock<unknown, [unknown]>
  // Counters start at the mocks' current length, so an earlier case's calls are never taken.
  const seen = { info: info.mock.calls.length, warn: warn.mock.calls.length }
  return {
    take() {
      // `mock.invocationCallOrder` gives one global order across both mocks.
      const entries: Array<HelperLog & { order: number }> = []
      info.mock.calls.slice(seen.info).forEach((call, i) => {
        entries.push({
          level: 'info',
          message: String(call[0]),
          order: info.mock.invocationCallOrder[seen.info + i] ?? 0
        })
      })
      warn.mock.calls.slice(seen.warn).forEach((call, i) => {
        entries.push({
          level: 'warn',
          message: String(call[0]),
          order: warn.mock.invocationCallOrder[seen.warn + i] ?? 0
        })
      })
      seen.info = info.mock.calls.length
      seen.warn = warn.mock.calls.length
      return entries
        .sort((a, b) => a.order - b.order)
        .map(({ level, message }) => ({ level, message }))
    }
  }
}
