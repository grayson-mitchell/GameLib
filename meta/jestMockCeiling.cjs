'use strict'
/**
 * Shrink-only ratchet for jest.mock calls in the renderer, preload and common code.
 *
 * History: Phase 66 (66-02) wrote this as `backend-di-ceilings`, which also counted backend module
 * state and child_process imports. Plan 99-02 removed those halves ahead of the src/backend deletion.
 * The jest.mock count is the one rule that guards code that stays, so it has its own name now; the
 * per-file numbers carried over unchanged.
 *
 * One exact per-file count, taken with the TypeScript compiler API (`ts.createSourceFile`, no
 * type-check, no program): every .ts/.tsx under src/frontend, src/preload and src/common. Each
 * jest.mock/doMock/setMock/unstable_mockModule call counts, and so do calls of names destructured
 * from jest. Comments never count.
 *
 * Baselines live in sharded files meta/jestMockCeilings/*.json (any name), so parallel plans each
 * own a shard. A path may appear in only one shard. Shard format (keys are repo-root-relative POSIX
 * paths):
 *   { "jestMock": {p: n} }
 *
 * Contract: a file above its entry fails (grew); below fails (shrank: lower it in this commit); an
 * entry for a vanished file fails (stale); a zero entry fails; a nonzero file in no shard fails (new
 * violation). There is NO update flag: numbers move by hand in the commit that removes the calls.
 * The file-count floor makes "scanned nothing" fail rather than pass.
 *
 * `--shard <name>` restricts evaluation to the paths listed in meta/jestMockCeilings/<name>.json
 * (the floor still applies) so a parallel plan can verify only what it owns; the unrestricted run is
 * the wave-end gate.
 */
const fs = require('node:fs')
const path = require('node:path')
const ts = require('typescript')

const REPO_ROOT = path.join(__dirname, '..')
const DEFAULT_BASELINE_DIR = path.join(__dirname, 'jestMockCeilings')
const SCAN_ROOTS = ['src/frontend', 'src/preload', 'src/common']
// About 95% of the 1131 files the three roots held when 99-02 wrote this, so a half-scanned tree
// fails. Lower it only in the commit that deletes files, to what that commit leaves.
const DEFAULT_MIN_FILES = 1075

const JEST_MOCK_METHODS = new Set([
  'mock',
  'doMock',
  'setMock',
  'unstable_mockModule'
])

const parse = (text, fileName) =>
  ts.createSourceFile(fileName, text, ts.ScriptTarget.Latest, true)

function unwrap(expr) {
  let e = expr
  while (
    ts.isAsExpression(e) ||
    ts.isSatisfiesExpression(e) ||
    ts.isNonNullExpression(e) ||
    ts.isParenthesizedExpression(e) ||
    ts.isTypeAssertionExpression(e)
  )
    e = e.expression
  return e
}

function countJestMock(sourceText, fileName = 'x.ts') {
  const sf = parse(sourceText, fileName)
  let n = 0
  const aliases = new Set()
  const isJest = (e) => ts.isIdentifier(e) && e.text === 'jest'
  const collect = (node) => {
    if (
      ts.isVariableDeclaration(node) &&
      ts.isObjectBindingPattern(node.name) &&
      node.initializer &&
      isJest(unwrap(node.initializer))
    ) {
      for (const el of node.name.elements) {
        const source = el.propertyName ?? el.name
        const srcName = ts.isIdentifier(source) ? source.text : undefined
        if (
          srcName &&
          JEST_MOCK_METHODS.has(srcName) &&
          ts.isIdentifier(el.name)
        )
          aliases.add(el.name.text)
      }
    }
    ts.forEachChild(node, collect)
  }
  collect(sf)
  const visit = (node) => {
    if (ts.isCallExpression(node)) {
      const c = node.expression
      if (
        ts.isPropertyAccessExpression(c) &&
        isJest(c.expression) &&
        JEST_MOCK_METHODS.has(c.name.text)
      )
        n += 1
      else if (ts.isIdentifier(c) && aliases.has(c.text)) n += 1
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
  return n
}

const toPosix = (p) => p.split(path.sep).join('/')

function walkTs(dir, out) {
  if (!fs.existsSync(dir)) return out
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) {
      if (entry.name !== 'node_modules') walkTs(full, out)
      continue
    }
    if (entry.isFile() && /\.tsx?$/.test(entry.name)) out.push(full)
  }
  return out
}

/** { jestMock: {path: n} for every file with a call, files: number of files read }. */
function census(root = REPO_ROOT) {
  const result = { jestMock: {}, files: 0 }
  const found = []
  for (const scanRoot of SCAN_ROOTS)
    walkTs(path.join(root, ...scanRoot.split('/')), found)
  for (const f of found.sort()) {
    result.files += 1
    const text = fs.readFileSync(f, 'utf8')
    if (!text.includes('jest')) continue
    const n = countJestMock(text, f)
    if (n > 0) result.jestMock[toPosix(path.relative(root, f))] = n
  }
  return result
}

const isPlainObject = (v) =>
  typeof v === 'object' && v !== null && !Array.isArray(v)

/**
 * Reads every *.json in dir. A path in two shards is a failure.
 * Returns { baseline: {path: n}, failures }.
 */
function loadShards(dir = DEFAULT_BASELINE_DIR) {
  const baseline = {}
  const failures = []
  const names = fs.existsSync(dir)
    ? fs
        .readdirSync(dir)
        .filter((f) => f.endsWith('.json'))
        .sort()
    : []
  for (const name of names) {
    let data
    try {
      data = JSON.parse(fs.readFileSync(path.join(dir, name), 'utf8'))
    } catch (e) {
      failures.push(`cannot read shard ${name}: ${e.message}`)
      continue
    }
    if (!isPlainObject(data)) {
      failures.push(`shard ${name}: top level must be an object`)
      continue
    }
    for (const key of Object.keys(data)) {
      if (key !== 'jestMock') {
        failures.push(`shard ${name}: unknown key "${key}"`)
        continue
      }
      if (!isPlainObject(data[key])) {
        failures.push(`shard ${name}: "${key}" must be an object`)
        continue
      }
      for (const [file, value] of Object.entries(data[key])) {
        if (!(Number.isInteger(value) && value > 0)) {
          failures.push(
            `shard ${name}: ${file} must be a positive integer (a zero entry is removed, not kept)`
          )
          continue
        }
        if (Object.prototype.hasOwnProperty.call(baseline, file)) {
          failures.push(
            `duplicate: ${file} appears in two shards (second: ${name})`
          )
          continue
        }
        baseline[file] = value
      }
    }
  }
  return { baseline, failures }
}

/**
 * Pure. Returns failure strings (empty = pass).
 * @param {Record<string, number>} baseline
 * @param {Record<string, number>} current
 */
function evaluate(baseline, current) {
  const failures = []
  for (const file of Object.keys(current).sort()) {
    const n = current[file]
    const b = baseline[file]
    if (b === undefined)
      failures.push(
        `new violation: ${file} has ${n} jest.mock calls and no baseline entry; remove them instead`
      )
    else if (n > b) failures.push(`grew: ${file} ${n} > baseline ${b}`)
    else if (n < b)
      failures.push(
        `shrank: lower ${file} to ${n} in this commit (baseline says ${b})`
      )
  }
  for (const file of Object.keys(baseline).sort()) {
    if (baseline[file] === 0)
      failures.push(`zero entry: remove ${file} in this commit`)
    else if (current[file] === undefined)
      failures.push(
        `stale baseline entry: ${file} (no calls left; remove the entry in this commit)`
      )
  }
  return failures
}

function parseArgs(argv) {
  const out = {
    root: undefined,
    baselineDir: undefined,
    shard: undefined,
    minFiles: DEFAULT_MIN_FILES
  }
  const flags = {
    '--root': 'root',
    '--baseline-dir': 'baselineDir',
    '--shard': 'shard',
    '--min-files': 'minFiles'
  }
  for (let i = 0; i < argv.length; i++) {
    const key = flags[argv[i]]
    if (!key) throw new Error(`unknown argument: ${argv[i]}`)
    const v = argv[i + 1]
    if (v === undefined || v === '' || v.startsWith('--'))
      throw new Error(`${argv[i]} needs a value`)
    i += 1
    if (key === 'minFiles') {
      const num = Number(v)
      if (!Number.isInteger(num) || num < 1)
        throw new Error(
          `invalid ${argv[i - 1]}: ${v} (need a positive integer)`
        )
      out[key] = num
    } else out[key] = v
  }
  return out
}

const pick = (obj, paths) =>
  Object.fromEntries(Object.entries(obj).filter(([k]) => paths.has(k)))

function main() {
  let args
  try {
    args = parseArgs(process.argv.slice(2))
  } catch (e) {
    console.error(`FAIL: ${e.message}`)
    process.exit(1)
  }
  const root = args.root ? path.resolve(args.root) : REPO_ROOT
  const dir = args.baselineDir
    ? path.resolve(args.baselineDir)
    : DEFAULT_BASELINE_DIR
  const current = census(root)
  const failures = []
  if (current.files < args.minFiles)
    failures.push(
      `scanned only ${current.files} files, below the floor of ${args.minFiles}; the scan is broken`
    )
  const loaded = loadShards(dir)
  failures.push(...loaded.failures)
  let baseline = loaded.baseline
  let counts = current.jestMock
  if (args.shard !== undefined) {
    const shardFile = path.join(dir, `${args.shard}.json`)
    if (!fs.existsSync(shardFile)) {
      failures.push(`unknown shard: ${args.shard} (no ${shardFile})`)
    } else {
      let data
      try {
        data = JSON.parse(fs.readFileSync(shardFile, 'utf8'))
      } catch (e) {
        failures.push(`cannot read shard ${args.shard}.json: ${e.message}`)
      }
      if (data !== undefined) {
        const paths = new Set(Object.keys(data?.jestMock ?? {}))
        baseline = pick(baseline, paths)
        counts = pick(counts, paths)
      }
    }
  }
  failures.push(...evaluate(baseline, counts))
  if (failures.length > 0) {
    for (const f of failures) console.error(`FAIL: ${f}`)
    process.exit(1)
  }
  const total = Object.values(counts).reduce((a, b) => a + b, 0)
  console.log(
    `jest-mock-ceiling: PASS ${total} calls in ${Object.keys(counts).length} files`
  )
}

module.exports = {
  census,
  countJestMock,
  evaluate,
  loadShards,
  parseArgs,
  SCAN_ROOTS
}

if (require.main === module) main()
