'use strict'
/**
 * Phase 65 (65-01, D-01/D-02/D-13): shrink-only per-file line ceiling for
 * src/backend/storeManagers/steam/.
 *
 * Contract (same family as meta/clippyRatchet.cjs):
 *   - No non-generated, non-test source file under steam/ may exceed 1,000
 *     lines unless it is allowlisted in meta/steamLineCeilingBaseline.json.
 *   - An allowlisted file must match its entry EXACTLY: growth fails, and a
 *     shrink fails until the entry is lowered in the same commit as the move.
 *   - An entry at or under the ceiling, or naming a missing file, fails.
 *   - There is NO --update flag. Numbers move by hand, in the same commit as
 *     the move (D-13). The phase ends with the baseline `{}`.
 *   - Scope is steam/ only; a backend-wide ceiling is a deferred idea.
 *   - Generated files are exempt only by explicit path (GENERATED_EXEMPT), not
 *     by name: renaming a hand-written module to `*.generated.*` does not take
 *     it out of the gate. A listed path that no longer exists fails.
 *
 * Counting is `wc -l` semantics (newline count).
 */
const fs = require('node:fs')
const path = require('node:path')

const CEILING = 1000
const REPO_ROOT = path.join(__dirname, '..')
const DEFAULT_ROOT = path.join(
  REPO_ROOT,
  'src',
  'backend',
  'storeManagers',
  'steam'
)
const DEFAULT_BASELINE = path.join(__dirname, 'steamLineCeilingBaseline.json')
// Scanned-file floor: ~80% of the 128 code files measured at 65-01. Zero files
// scanned must never read as a pass.
// 100 -> 72 at 97.3-15 (2026-12-15): the 97.3 deletions shrank the steam tree to 90 code files (91 at HEAD before 97.3-15, already
// under the old floor since 97.3-14); ~80% of 90, as the floor was set against the tree measured.
// 72 -> 70 at 98.3-10 (2026-12-21): `bridge/bridgeStopProbe.ts` and `library/installPolling.ts` are deleted with the TS Stop; measured 70.
// 98.3-12 (2026-12-21): 70 -> 67, the TS 32-bit recovery is deleted with its tests; measured 67.
// 98.3-13 (2026-12-21): 67 -> 57, the TS bridge install route is deleted with its tests; measured 57.
// 98.3-14 (2026-12-21): 57 -> 53, the session shim's lease side (`leaseClient.ts`, `sessionTypes.ts`, `steamCmTypes.ts`) and `signInFrames.ts` are deleted; measured 53.
// 98.3-16 (2026-12-21): 53 -> 48, `bridge/bridgeVerdict.ts`, `bridge/bridgeRoute.ts`, `library/acfState.ts`, `bridgeBottleLifecycle.ts` and `safeSteamRemove.ts` are deleted (no production importer left); measured 48.
// 98.4-08 (2026-12-21): 48 -> 35, the Steam router, `memberReads.ts`, `steamGameHandle.ts`, `library/index.ts`, `bottleGameSettings.ts`,
// `steamEngineDeps.ts`, `gameMaintenance.ts`, `titleSettings.ts`, `metadataCapture.ts`, `launchShims.ts`, `launchReplies.ts` and the router and
// launch tests under `steam/` are deleted; measured 35.
// 98.5-11 (2026-12-22): 35 -> 1, the sidecar backend is deleted on purpose; the one steam file left is the types module
// `localFiles/steamFilesTypes.ts` (measured 1). A mis-rooted or empty scan still reads 0 and fails.
const DEFAULT_MIN_FILES = 1
const CODE_EXT = new Set(['.ts', '.tsx', '.cjs', '.mjs', '.js'])
const SKIP_DIRS = new Set(['__tests__', '__mocks__', 'node_modules'])
// Paths relative to DEFAULT_ROOT (POSIX). Applies to the default scan only.
const GENERATED_EXEMPT = new Set([])

/** @param {string} text */
function countLines(text) {
  if (text === '') return 0
  const n = text.split('\n').length
  return text.endsWith('\n') ? n - 1 : n
}

/**
 * @param {string} root directory to scan
 * @param {string} [base] paths are returned relative to this (POSIX)
 * @param {Set<string>} [exempt] root-relative POSIX paths to skip
 * @returns {string[]}
 */
function collectFiles(root, base = REPO_ROOT, exempt = new Set()) {
  const out = []
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name)
      if (entry.isDirectory()) {
        if (!SKIP_DIRS.has(entry.name)) walk(full)
        continue
      }
      if (!entry.isFile()) continue
      const name = entry.name
      if (!CODE_EXT.has(path.extname(name))) continue
      if (/\.(test|spec)\./.test(name)) continue
      if (exempt.has(path.relative(root, full).split(path.sep).join('/')))
        continue
      out.push(path.relative(base, full).split(path.sep).join('/'))
    }
  }
  walk(root)
  return out
}

/**
 * Pure. Returns failure messages (empty = pass).
 * @param {Record<string, number>} baseline
 * @param {Record<string, number>} current
 * @param {number} [ceiling]
 * @returns {string[]}
 */
function evaluate(baseline, current, ceiling = CEILING) {
  const failures = []
  for (const file of Object.keys(current).sort()) {
    const n = current[file]
    const allowed = baseline[file]
    // A missing entry and an invalid (at/under-ceiling) entry both leave the
    // file held to the plain ceiling. The invalid entry itself is reported in
    // the baseline loop below, whatever the file's size.
    if (allowed === undefined || allowed <= ceiling) {
      if (n > ceiling)
        failures.push(
          `over ceiling: ${file} has ${n} lines (max ${ceiling}); split it, do not allowlist it`
        )
      continue
    }
    if (n > allowed) failures.push(`grew: ${file} ${n} > baseline ${allowed}`)
    else if (n < allowed && n > ceiling)
      failures.push(
        `shrank: lower ${file} to ${n} in this commit (baseline says ${allowed})`
      )
  }
  for (const file of Object.keys(baseline).sort()) {
    if (current[file] === undefined) {
      failures.push(
        `stale baseline entry: ${file} (file is gone; remove the entry in this commit)`
      )
    } else if (baseline[file] <= ceiling) {
      failures.push(
        `at or under ceiling: remove ${file} from the baseline in this commit (entry ${baseline[file]} is not above the ceiling of ${ceiling}; an entry cannot cap a file)`
      )
    } else if (current[file] <= ceiling) {
      failures.push(
        `at or under ceiling: remove ${file} from the baseline in this commit (${current[file]} lines)`
      )
    }
  }
  return failures
}

/**
 * @param {string} root
 * @param {Set<string>} exempt root-relative POSIX paths
 * @returns {string[]} failure messages for listed paths that are not files
 */
function staleExemptions(root, exempt) {
  const failures = []
  for (const rel of [...exempt].sort()) {
    const full = path.join(root, ...rel.split('/'))
    if (!fs.existsSync(full) || !fs.statSync(full).isFile())
      failures.push(
        `stale generated exemption: ${rel} (file is gone; remove it from GENERATED_EXEMPT in this commit)`
      )
  }
  return failures
}

/**
 * Pure. Parses `--root`, `--baseline` and `--min-files`. A flag given without
 * a value, or a `--min-files` that is not a positive integer, is an error,
 * never a silent fallback to the default (that would disable the floor).
 * @param {string[]} argv
 * @returns {{ root?: string, baseline?: string, minFiles: number } | { error: string }}
 */
function parseArgs(argv) {
  const values = {}
  for (const flag of ['--root', '--baseline', '--min-files']) {
    const i = argv.indexOf(flag)
    if (i === -1) continue
    const v = argv[i + 1]
    if (v === undefined || v === '' || v.startsWith('--'))
      return { error: `${flag} needs a value` }
    values[flag] = v
  }
  let minFiles = DEFAULT_MIN_FILES
  if (values['--min-files'] !== undefined) {
    minFiles = Number(values['--min-files'])
    if (!Number.isInteger(minFiles) || minFiles < 1)
      return {
        error: `invalid --min-files: ${values['--min-files']} (need a positive integer)`
      }
  }
  return { root: values['--root'], baseline: values['--baseline'], minFiles }
}

function main() {
  const args = parseArgs(process.argv.slice(2))
  if ('error' in args) {
    console.error(`FAIL: ${args.error}`)
    process.exit(1)
  }
  const root = args.root ? path.resolve(args.root) : DEFAULT_ROOT
  const base = args.root ? root : REPO_ROOT
  const baselinePath = args.baseline || DEFAULT_BASELINE
  const minFiles = args.minFiles

  let baseline
  try {
    baseline = JSON.parse(fs.readFileSync(baselinePath, 'utf8'))
  } catch (e) {
    console.error(`cannot read baseline ${baselinePath}: ${e.message}`)
    process.exit(1)
  }

  const exempt = args.root ? new Set() : GENERATED_EXEMPT
  const files = collectFiles(root, base, exempt)
  if (files.length < minFiles) {
    console.error(
      `FAIL: scanned only ${files.length} files, below the floor of ${minFiles}; the scan is broken`
    )
    process.exit(1)
  }
  const current = {}
  for (const rel of files)
    current[rel] = countLines(fs.readFileSync(path.join(base, rel), 'utf8'))

  const failures = [
    ...staleExemptions(root, exempt),
    ...evaluate(baseline, current)
  ]
  if (failures.length === 0) {
    console.log(
      `PASS (${files.length} files scanned, ${Object.keys(baseline).length} allowlisted over ${CEILING})`
    )
    return
  }
  for (const f of failures) console.error(`FAIL: ${f}`)
  process.exit(1)
}

module.exports = {
  countLines,
  collectFiles,
  evaluate,
  parseArgs,
  staleExemptions,
  GENERATED_EXEMPT
}

if (require.main === module) main()
