/**
 * The two bottled-Steam log helpers that outlived the TypeScript bottled launch (96.3-16): the bounded
 * log-tail reader and the `[YYYY-MM-DD HH:MM:SS]` line parser. Their last caller is Phase 97's overlay
 * attach watch (`bridge/overlay/overlayAttachWatch.ts`), which tails the bottle's Steam logs.
 * (The block classifier and the waiting-state constants moved to Rust with the launch monitor.)
 *
 * `readBoundedTail` is the one function that does real I/O -- `node:fs/promises` only (open + read from an
 * offset + close in `finally`), never a synchronous whole-file read, so the caller's await chain is never
 * blocked by a slow or huge bottle log file.
 */
import { open } from 'node:fs/promises'

/** Default cap for `readBoundedTail` -- T-51-18's mitigation. */
const DEFAULT_MAX_TAIL_BYTES = 65536

/**
 * Read at most `maxBytes` from the END of the file at `path`, using
 * `node:fs/promises` only. Returns `''` (never throws) when the file does
 * not exist or cannot otherwise be opened -- a bottled Steam install that
 * has not written `logs/` yet, or any other transient read failure, is not
 * this function's problem to raise; the caller treats an empty tail as "no
 * signal" either way.
 */
export async function readBoundedTail(
  path: string,
  maxBytes: number = DEFAULT_MAX_TAIL_BYTES
): Promise<string> {
  let handle
  try {
    handle = await open(path, 'r')
  } catch {
    return ''
  }

  try {
    const { size } = await handle.stat()
    const start = Math.max(0, size - maxBytes)
    const length = size - start
    if (length <= 0) {
      return ''
    }
    const buffer = Buffer.alloc(length)
    await handle.read(buffer, 0, length, start)
    return buffer.toString('utf8')
  } catch {
    return ''
  } finally {
    await handle.close()
  }
}

/** A single `[YYYY-MM-DD HH:MM:SS]`-prefixed log line, parsed as LOCAL
 * time per the task's own instruction. */
export interface ParsedLine {
  timestampMs: number
  rest: string
}

const TIMESTAMP_PREFIX = /^\[(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2}):(\d{2})\]/

export function parseTimestampedLine(line: string): ParsedLine | null {
  const match = TIMESTAMP_PREFIX.exec(line.replace(/\r$/, ''))
  if (!match) return null
  const [, year, month, day, hour, minute, second] = match
  const timestampMs = new Date(
    Number(year),
    Number(month) - 1,
    Number(day),
    Number(hour),
    Number(minute),
    Number(second)
  ).getTime()
  return { timestampMs, rest: line.replace(/\r$/, '').slice(match[0].length) }
}
