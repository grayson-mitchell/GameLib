/**
 * Unit tests for bottleLaunchSignals.ts, which since 96.3-16 holds only the two log helpers the 97 overlay
 * watch imports: the bounded log-tail reader and the timestamped-line parser. (The block classifier, the log
 * paths and the waiting constants left with the bottled launch's move to Rust.)
 *
 * `readBoundedTail` touches a real filesystem, so it is tested against a real temp file, mirroring
 * depot/manifest.test.ts's `mkdtempSync` pattern rather than mocking `node:fs/promises`.
 */
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { parseTimestampedLine, readBoundedTail } from '../bottleLaunchSignals'

describe('readBoundedTail', () => {
  let dir: string

  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), 'gamelib-bottle-launch-signals-test-'))
  })

  afterEach(() => {
    rmSync(dir, { recursive: true, force: true })
  })

  test('returns at most 65536 bytes -- the LAST ones -- from a 1 MiB file', async () => {
    const path = join(dir, 'console_log.txt')
    // Build a 1 MiB file out of distinguishable 1-byte-per-offset content so
    // "the last 64 KiB" is provable rather than merely plausible.
    const totalSize = 1024 * 1024
    const buffer = Buffer.alloc(totalSize)
    for (let i = 0; i < totalSize; i++) {
      buffer[i] = 32 + (i % 94) // printable ASCII range
    }
    writeFileSync(path, buffer)

    const tail = await readBoundedTail(path)

    expect(Buffer.byteLength(tail, 'utf8')).toBeLessThanOrEqual(65536)
    const expectedTail = buffer
      .subarray(totalSize - 65536, totalSize)
      .toString('utf8')
    expect(tail).toBe(expectedTail)
  })

  test('a missing file returns "" without throwing', async () => {
    const path = join(dir, 'does-not-exist.txt')

    await expect(readBoundedTail(path)).resolves.toBe('')
  })

  test('a file smaller than maxBytes returns its full content', async () => {
    const path = join(dir, 'small.txt')
    writeFileSync(path, 'hello world')

    await expect(readBoundedTail(path)).resolves.toBe('hello world')
  })

  test('a custom maxBytes is honored', async () => {
    const path = join(dir, 'custom.txt')
    writeFileSync(path, '0123456789')

    await expect(readBoundedTail(path, 4)).resolves.toBe('6789')
  })
})

describe('parseTimestampedLine', () => {
  test('parses the bracketed local timestamp and returns the rest of the line', () => {
    const parsed = parseTimestampedLine('[2026-10-16 20:13:00] hello world')
    expect(parsed).toEqual({
      timestampMs: new Date(2026, 9, 16, 20, 13, 0).getTime(),
      rest: ' hello world'
    })
  })

  test('strips a trailing carriage return', () => {
    expect(parseTimestampedLine('[2026-10-16 20:13:00] x\r')?.rest).toBe(' x')
  })

  test('a line with no timestamp prefix is null', () => {
    expect(parseTimestampedLine('no prefix here')).toBeNull()
  })
})
