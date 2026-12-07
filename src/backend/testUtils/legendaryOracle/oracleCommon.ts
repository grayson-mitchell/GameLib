/**
 * The log spy and the real-turn helper the legendary oracles share (91-08, 91-11, 91-12). Not a
 * test: nothing here records a golden. Moved from `backend/__tests__/oracle/oracleCommon.ts` when
 * 90.1-26 deleted that file with the Steam install oracles; only what the legendary oracles use.
 */
import * as logger from 'backend/logger'

type LogLevel = 'debug' | 'info' | 'warning' | 'error'

/** One call of a `backend/logger` function a module under test made. */
export interface LogLine {
  step: number
  level: LogLevel
  /** The `LogPrefix` the call carried, or `null` when it carried none. */
  prefix: string | null
  text: string
}

const LOGGER_FN = {
  debug: 'logDebug',
  info: 'logInfo',
  warning: 'logWarning',
  error: 'logError'
} as const

/**
 * Replaces the named `backend/logger` functions with recorders (spied, not mocked) and returns the
 * restore function. Each call becomes `{ step, level, prefix, text }` in `sink`.
 */
export function spyLogs(
  sink: LogLine[],
  stepOf: () => number,
  levels: readonly LogLevel[]
): () => void {
  const spies = levels.map((level) => {
    const spy = jest.spyOn(logger, LOGGER_FN[level]) as jest.SpyInstance
    spy.mockImplementation(((message: unknown, prefix?: unknown) => {
      sink.push({
        step: stepOf(),
        level,
        prefix: typeof prefix === 'string' ? prefix : null,
        text: Array.isArray(message) ? message.join(' ') : String(message)
      })
    }) as never)
    return spy
  })
  return () => {
    for (const spy of spies) spy.mockRestore()
  }
}

/** Resolves on the next turn of the real event loop (captured before any fake timer is installed). */
const realSetImmediate = setImmediate
export const realTurn = (): Promise<void> =>
  new Promise((resolve) => realSetImmediate(resolve))
