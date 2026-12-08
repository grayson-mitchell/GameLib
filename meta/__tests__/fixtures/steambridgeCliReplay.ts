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
 */
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

import {
  runSteambridgeCliSync,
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

export const replayCli: SteambridgeCliRun = (op, args) => {
  const recordings = load()
  const key = `${op} ${JSON.stringify(args)}`
  if (Object.hasOwn(recordings, key)) {
    return recordings[key] as ReturnType<SteambridgeCliRun>
  }
  if (process.env.GAMELIB_RECORD_CLI === '1') {
    const answer = runSteambridgeCliSync(op, args)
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
