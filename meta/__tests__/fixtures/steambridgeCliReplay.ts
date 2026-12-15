/**
 * Phase 95 plan 12: the census classifier's unit tests need the Rust coverage answers but no binary, so they
 * run over answers RECORDED from `gamelib-steambridge-cli` (`steambridgeCliRecordings.json`, one entry per
 * `<op> <json args>`). A call with no recording throws, naming the op and the arguments: a test can never pass
 * on an answer nobody recorded.
 *
 * Re-record (after a coverage table, a family rule or a verdict rule changes, or a test asks a new question)
 * with the built binary, `pnpm steambridge-cli:build` first:
 *
 *   GAMELIB_RECORD_CLI=1 pnpm exec jest --runTestsByPath meta/__tests__/bridgeCensus.test.ts
 *
 * Recording runs the real CLI (under its own fake HOME, `runSteambridgeCliSync`) for every call that has no
 * entry yet and writes the file back, sorted; delete an entry to refresh it. The file is formatted by prettier
 * after a recording (`npx prettier --write meta/__tests__/fixtures/steambridgeCliRecordings.json`).
 *
 * `drm_evidence` (97.1-02) names log files by PATH, and a test's files live under a fresh temp directory each run, so
 * a recording keyed by the arguments could never be found again. `replayCliOverFiles` keys that one op by what the op
 * reads instead: the sha1 of each named file's bytes, with the mtime and size named. A test that changes a line of
 * its log changes the key and fails until it is re-recorded: the answer cannot go stale under the test.
 */
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

import {
  runSteambridgeCliSync,
  type SteambridgeCliArgsFor,
  type SteambridgeCliRun
} from '../../gamelibSteambridgeCli'

const RECORDINGS = join(__dirname, 'steambridgeCliRecordings.json')

let table: Record<string, unknown> | null = null

function load(): Record<string, unknown> {
  table ??= JSON.parse(readFileSync(RECORDINGS, 'utf-8')) as Record<
    string,
    unknown
  >
  return table
}

/** The recording under `key`; with `GAMELIB_RECORD_CLI=1` a missing one is made by `record()` and written back. */
function recorded(key: string, record: () => unknown): unknown {
  const recordings = load()
  if (Object.hasOwn(recordings, key)) return recordings[key]
  if (process.env.GAMELIB_RECORD_CLI === '1') {
    const answer = record()
    recordings[key] = answer
    const sorted = Object.fromEntries(
      Object.entries(recordings).sort(([a], [b]) => (a < b ? -1 : 1))
    )
    writeFileSync(RECORDINGS, JSON.stringify(sorted, null, 2) + '\n')
    return answer
  }
  throw new Error(
    `no recording of the steambridge CLI for ${key}; re-record with GAMELIB_RECORD_CLI=1 (see steambridgeCliReplay.ts)`
  )
}

export const replayCli: SteambridgeCliRun = (op, args) =>
  recorded(`${op} ${JSON.stringify(args)}`, () =>
    runSteambridgeCliSync(op, args)
  ) as ReturnType<SteambridgeCliRun>

/** `replayCli`, with `drm_evidence` keyed by the content of the files it names (see the header). */
export const replayCliOverFiles: SteambridgeCliRun = (op, args) => {
  if (op !== 'drm_evidence') return replayCli(op, args)
  const named = args as SteambridgeCliArgsFor<'drm_evidence'>
  const keyed = {
    ...named,
    files: named.files.map((f) => ({
      sha1: createHash('sha1').update(readFileSync(f.path)).digest('hex'),
      mtimeMs: f.mtimeMs,
      size: f.size
    }))
  }
  return recorded(`${op} ${JSON.stringify(keyed)}`, () =>
    runSteambridgeCliSync(op, args)
  ) as ReturnType<SteambridgeCliRun>
}
