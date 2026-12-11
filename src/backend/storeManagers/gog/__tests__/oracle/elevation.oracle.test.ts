/**
 * The GOG Windows elevation oracle (92-11, D-13, D-15, D-18): the quoting builders of `backend/utils/powershellLiteral.ts`
 * and the elevated-launch builders of `gog/windowsElevation.ts`, recorded from the deployed TypeScript as one
 * `golden/elevation/<function>.json` per function. 92-16 holds `elevation.rs` to every vector.
 *
 * The two TypeScript test files that cover these builders are partly or wholly Windows-only (their round trips run
 * PowerShell), so the vectors are recorded here from the builders themselves, on any host, spawning nothing: the
 * spawning functions run over a recording `spawnAsync` that answers the scripted exit codes.
 *
 * Shape: `{ family: 'elevation', case: <function>, vectors: [{ id, from, input, output }] }`.
 *   - `from` is `<test file>:<line>` for an input the TypeScript tests already use, or `generated`;
 *   - `input` is what the function was given. A string of thousands of characters is written as
 *     `{ "repeat": <text>, "count": <n> }` (the text repeated n times): a port expands it before the call;
 *   - `output` is what it answered or `{ threw }`. A string longer than 4000 characters is written as
 *     `{ length, utf8Bytes, sha256 }` (UTF-16 units, UTF-8 bytes, the hex digest of the UTF-8 text), so a port
 *     compares the digest of its own text.
 * `batchStatement` adds the statement's `length` (UTF-16 units, what the 30_000 cap counts), its `utf8Bytes`, the
 * base64 `encoded` script and the decoded `lines`. `runElevatedSteps` adds each `spawn` (`command`, `argv`, `options`,
 * which holds the `cwd` a step asked for), `codes` (the exit code each spawn answered), `statementLength` (the first
 * spawn's `-Command` statement), `batchLength` (the batch statement the cap compared, several steps only) and the log lines (`level`, `prefix`, `text`). `runElevatedStepsWithRetry` is driven by `codes`
 * and `answers` (what the question answered, in order, `false` after) and records `asks`.
 *
 * The 30_000 cap: a batch statement is `144 + 4 * ceil(2 * scriptUnits / 3)` characters (the base64 of the UTF-16LE
 * script), so its length is always a multiple of 4. 30_000 is reachable and 30_001 is not: the vectors sit on 30_000
 * (one spawn, the last length the cap lets through) and 30_004 (the first length above it: one spawn per step), and
 * the cap compares UTF-16 units of the base64 text, so a script of multi-byte or astral characters is held to the same
 * limit as an ASCII one (the `-cjk` and `-astral` vectors).
 *
 * `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens and the manifest; the default compares. Nothing is mocked at module
 * level; every function's vectors run on a fresh fake-HOME profile (D-18) and nothing is spawned.
 */
import { createHash } from 'crypto'
import { readFileSync } from 'fs'
import { join } from 'path'
import * as logger from 'backend/logger'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withGogOracleProfile,
  writeOrCompareGolden
} from 'backend/testUtils/gogOracle/harness'
import type { SpawnAsync } from 'backend/spawnAsync'
import {
  powershellCommandArgs,
  toPowerShellLiteral,
  toPowerShellPathLiteral,
  toStartProcessArgumentList,
  toWindowsArgument
} from 'backend/utils/powershellLiteral'
import {
  MAX_BATCH_STATEMENT_CHARS,
  batchStatement,
  elevatedStartProcessArgs,
  gogUninstallStep,
  runElevatedSteps,
  runElevatedStepsWithRetry,
  startProcessStatement,
  type ElevatedStep
} from '../../windowsElevation'

const FAMILY = 'elevation'
/** The count of function goldens this file records. */
const ELEVATION_FLOOR = 11
/** The count of vectors in them; lowering the committed MANIFEST alone cannot weaken the guard. */
const ELEVATION_VECTOR_FLOOR = 349

const TEST_DIR = join(__dirname, '..')

// ---------------------------------------------------------------------------------------------
// Where an input comes from
// ---------------------------------------------------------------------------------------------

type TestFile = 'windowsElevation.test.ts' | 'setupElevation.win32.test.ts'

const testSources = new Map<TestFile, string[]>()

/** `<file>:<line>` of the first line holding `needle`: a vector cites an input the TS tests already use. */
function cite(file: TestFile, needle: string): string {
  let lines = testSources.get(file)
  if (!lines) {
    lines = readFileSync(join(TEST_DIR, file), 'utf8').split('\n')
    testSources.set(file, lines)
  }
  const at = lines.findIndex((line) => line.includes(needle))
  if (at === -1) {
    throw new Error(`${file} no longer holds ${JSON.stringify(needle)}`)
  }
  return `${file}:${at + 1}`
}

const fromWin = (needle: string): string =>
  cite('windowsElevation.test.ts', needle)
const fromSetup = (needle: string): string =>
  cite('setupElevation.win32.test.ts', needle)
const GENERATED = 'generated'

// ---------------------------------------------------------------------------------------------
// Inputs
// ---------------------------------------------------------------------------------------------

interface StringInput {
  id: string
  from: string
  value: string
}

const str = (id: string, value: string, from = GENERATED): StringInput => ({
  id,
  from,
  value
})

const MARKER = 'C:\\marker.txt'

/** Every string literal of the TS tests that reaches a quoting builder, then the generated edge cases. */
const STRINGS: StringInput[] = [
  str('apostrophe', "Baldur's Gate", fromWin("Baldur's Gate")),
  str('dollar-backtick-subexpr', 'a $x `b $(calc)', fromWin('a $x')),
  str('brackets-and-backtick', 'C:\\a[1]`b', fromWin('a[1]')),
  str(
    'spaced-path-apostrophe',
    "C:\\Some Game\\it's",
    fromWin("Some Game\\\\it's")
  ),
  str('switch-keepsaves', '/KEEPSAVES', fromWin("'/KEEPSAVES'")),
  str('switch-dir-spaced', '/dir=C:\\a b', fromWin('/dir=C:\\\\a b')),
  str('embedded-quotes', 'say "hi"', fromWin('say "hi"')),
  str('backslash-before-quote', 'a\\"b', fromWin("'a\\\\\"b'")),
  str('trailing-backslash-spaced', 'C:\\a b\\', fromWin("'C:\\\\a b\\\\'")),
  str('empty', '', fromWin("toWindowsArgument('')")),
  str(
    'uninstaller-path',
    'C:\\Some Game\\unins000.exe',
    fromWin('Some Game\\\\unins000.exe')
  ),
  str('install-dir', 'C:\\Some Game', fromWin("'C:\\\\Some Game'")),
  str('short-exe', 'C:\\x.exe', fromWin('C:\\\\x.exe')),
  str('two-words', 'y z', fromWin("'y z'")),
  str('apostrophe-only', "it's", fromWin(`["it's"]`)),
  str(
    'real-dir-argument',
    "/dir=C:\\Games\\Bal's Gate [GOG] $env:USERNAME `tick",
    fromWin("Bal's Gate [GOG]")
  ),
  str('trailing-dir', 'C:\\trailing dir\\', fromWin('trailing dir')),
  str(
    'injection-attempt',
    `'; New-Item -ItemType File -Path '${MARKER}'; '`,
    fromWin('New-Item')
  ),
  str(
    'injection-attempt-smart-quote',
    `\u2019; New-Item -ItemType File -Path \u2019${MARKER}\u2019; #`,
    fromWin('u2019; New-Item')
  ),
  str('smart-apostrophe', 'it\u2019s', fromWin("'it\\u2019s'")),
  str('smart-single-left', 'a\u2018b', fromWin("'a\\u2018b'")),
  str('smart-single-right', 'a\u2019b', fromWin("'a\\u2019b'")),
  str('smart-low-single', 'a\u201Ab', fromWin("'a\\u201Ab'")),
  str('smart-reversed-single', 'a\u201Bb', fromWin("'a\\u201Bb'")),
  str('smart-double', 'say \u201Chi\u201D', fromWin('say \\u201Chi')),
  str(
    'smart-mixed',
    'it\u2019s \u2018all\u2019 \u201Aof\u201B them',
    fromWin('\\u2018all')
  ),
  str('dollar-env', 'one $env:USERNAME', fromWin('one $env:USERNAME')),
  str('apostrophe-two', "two it's", fromWin("two it's")),
  str(
    'setup-redist-first',
    'MSVC2017\\setup.exe',
    fromSetup('MSVC2017\\\\setup.exe')
  ),
  str(
    'setup-redist-second',
    'MSVC2017_x64\\setup.exe',
    fromSetup('MSVC2017_x64\\\\setup.exe')
  ),
  str('setup-quiet-switch', '/q', fromSetup("arguments: '/q'")),
  // Generated edge cases.
  str('backslash-run-2', 'a\\\\'),
  str('backslash-run-3', 'a\\\\\\'),
  str('backslash-run-4-spaced', 'a b\\\\\\\\'),
  str('backslash-run-before-quote', 'a b\\\\\\"c'),
  str('backslash-run-2-before-quote', 'a\\\\"b'),
  str('single-backslash', '\\'),
  str('single-quote-char', '"'),
  str('quote-pair', '""'),
  str('tab', 'a\tb'),
  str('newline', 'a\nb'),
  str('carriage-return-newline', 'a\r\nb'),
  str('vertical-tab', 'a\u000Bb'),
  str('form-feed', 'a\u000Cb'),
  str('nbsp', 'a\u00A0b'),
  str('ogham-space', 'a\u1680b'),
  str('em-space', 'a\u2003b'),
  str('narrow-nbsp', 'a\u202Fb'),
  str('medium-math-space', 'a\u205Fb'),
  str('line-separator', 'a\u2028b'),
  str('paragraph-separator', 'a\u2029b'),
  str('ideographic-space', 'a\u3000b'),
  str('byte-order-mark', 'a\uFEFFb'),
  str('next-line-not-space', 'a\u0085b'),
  str('zero-width-space-not-space', 'a\u200Bb'),
  str('mongolian-vowel-separator', 'a\u180Eb'),
  str('subexpression', '$()'),
  str('subexpression-calc', '$(calc)'),
  str('variable', '$env:TEMP'),
  str('backtick', '`'),
  str('backtick-run', '``'),
  str('brackets', '[x]'),
  str('left-bracket-only', '['),
  str('right-bracket-only', ']'),
  str('wildcard-star-question', 'C:\\a*\\b?.exe'),
  str('astral', '\u{1F600}'),
  str('astral-spaced', 'a\u{1F600} b'),
  str('cjk', '\u3042\u3044\u3046'),
  str('relative-file-path', 'redist[x]\\tool.exe'),
  str('relative-file-path-backtick', 'redist`x\\tool.exe'),
  str('semicolon-and-pipe', 'a;b|c&d'),
  str('percent-and-caret', '%PATH%^x'),
  str('unc-path', '\\\\server\\share\\my game\\setup.exe'),
  str('drive-only', 'C:'),
  str(
    'long-spaced-path',
    'C:\\Program Files (x86)\\GOG Galaxy\\Games\\My Game [1.0]\\unins000.exe'
  )
]

/** An argument that is a long run of one text, written as a recipe so the golden stays small. */
interface Repeat {
  repeat: string
  count: number
}
type Arg = string | Repeat
const expandArg = (arg: Arg): string =>
  typeof arg === 'string' ? arg : arg.repeat.repeat(arg.count)

interface StepInput {
  filePath: string
  args: Arg[]
  workingDirectory?: string
}

const expandStep = (step: StepInput): ElevatedStep => ({
  filePath: step.filePath,
  args: step.args.map(expandArg),
  ...(step.workingDirectory === undefined
    ? {}
    : { workingDirectory: step.workingDirectory })
})

interface StepVector {
  id: string
  from: string
  step: StepInput
}

const stepVector = (
  id: string,
  step: StepInput,
  from = GENERATED
): StepVector => ({ id, from, step })

const UNINSTALL_ARGS = [
  '/VERYSILENT',
  '/ProductId=12',
  '/galaxyclient',
  '/KEEPSAVES',
  '/dir=C:\\Some Game'
]

const STEPS: StepVector[] = [
  stepVector(
    'plain',
    { filePath: 'C:\\a.exe', args: ['/x'] },
    fromWin("filePath: 'C:\\\\a.exe', args: ['/x']")
  ),
  stepVector(
    'no-args',
    { filePath: 'C:\\x.exe', args: [] },
    fromWin("filePath: 'C:\\\\x.exe'")
  ),
  stepVector(
    'with-working-directory',
    { filePath: 'C:\\a.exe', args: ['/x'], workingDirectory: 'C:\\w' },
    fromWin("workingDirectory: 'C:\\\\w'")
  ),
  stepVector(
    'spaced-uninstaller',
    { filePath: 'C:\\Some Game\\unins000.exe', args: UNINSTALL_ARGS },
    fromWin('Some Game\\\\unins000.exe')
  ),
  stepVector(
    'spaced-and-two-words',
    { filePath: 'C:\\a b\\one.exe', args: ['/x', 'y z'] },
    fromWin('C:\\\\a b\\\\one.exe')
  ),
  stepVector(
    'working-directory-no-args',
    { filePath: 'C:\\two.exe', args: [], workingDirectory: 'C:\\w' },
    fromWin('C:\\\\two.exe')
  ),
  stepVector(
    'apostrophe-argument',
    { filePath: 'C:\\three.exe', args: ["it's"] },
    fromWin('C:\\\\three.exe')
  ),
  stepVector('real-dir-argument-step', {
    filePath: 'C:\\Games\\Bal Gate\\unins000.exe',
    args: [
      '/VERYSILENT',
      "/dir=C:\\Games\\Bal's Gate [GOG] $env:USERNAME `tick",
      'say "hi" there',
      'C:\\trailing dir\\'
    ]
  }),
  stepVector('bracketed-paths', {
    filePath: 'C:\\Program Files\\Game [1]\\setup`x.exe',
    args: ['/q'],
    workingDirectory: 'C:\\Program Files\\Game [1]'
  }),
  stepVector('relative-file-path', {
    filePath: 'redist[x]\\tool.exe',
    args: []
  }),
  stepVector('smart-quote-paths', {
    filePath: 'C:\\o\u2019brien \u2018x\u2019 \u201Ay\u201B\\probe.exe',
    args: [
      'a\u2018b',
      'a\u2019b',
      'a\u201Ab',
      'a\u201Bb',
      'say \u201Chi\u201D'
    ],
    workingDirectory: 'C:\\o\u2019brien'
  }),
  stepVector('empty-argument', { filePath: 'C:\\a.exe', args: [''] }),
  stepVector('newline-and-tab-arguments', {
    filePath: 'C:\\a.exe',
    args: ['a\nb', 'a\tb', 'a\u00A0b', 'a\u3000b']
  }),
  stepVector('astral-and-cjk', {
    filePath: 'C:\\\u3042\u3044\\\u{1F600}.exe',
    args: ['\u{1F600} x', '\u3042\u3044\u3046'],
    workingDirectory: 'C:\\\u{1F600}'
  }),
  stepVector('injection-argument', {
    filePath: 'C:\\a.exe',
    args: [`'; New-Item -ItemType File -Path '${MARKER}'; '`]
  }),
  stepVector(
    'setup-first-redist',
    {
      filePath:
        'C:\\Games\\Setup Game\\redist\\__redist\\ISI\\scriptinterpreter.exe',
      args: ['/VERYSILENT', '/ProductId=1000000001'],
      workingDirectory: 'C:\\Games\\Setup Game'
    },
    fromSetup('scriptinterpreter.exe')
  ),
  stepVector(
    'setup-msvc-redist',
    {
      filePath: 'C:\\Games\\redist\\MSVC2017\\setup.exe',
      args: ['/q'],
      workingDirectory: 'C:\\Games\\redist'
    },
    fromSetup('MSVC2017\\\\setup.exe')
  )
]

// ---------------------------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------------------------

/** What a golden holds of a long string, so a 30 000-character statement is a digest and not a 30 KB line. */
const COMPACT_ABOVE = 4000

const sha256 = (text: string): string =>
  createHash('sha256').update(text, 'utf8').digest('hex')

function compact(value: unknown): unknown {
  if (typeof value === 'string') {
    return value.length > COMPACT_ABOVE
      ? {
          length: value.length,
          utf8Bytes: Buffer.byteLength(value, 'utf8'),
          sha256: sha256(value)
        }
      : value
  }
  if (Array.isArray(value)) return value.map(compact)
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        compact(v)
      ])
    )
  }
  return value
}

interface Vector {
  id: string
  from: string
  input: unknown
  output: unknown
}

type VectorRun = () => unknown

interface VectorSpec {
  id: string
  from: string
  input: unknown
  run: VectorRun
}

/** What `fn` answered, or `{ threw }` with the error text (a stack's paths are not behaviour). */
async function answerOf(run: VectorRun): Promise<unknown> {
  try {
    return await run()
  } catch (error) {
    return { threw: error instanceof Error ? error.message : String(error) }
  }
}

let totalVectors = 0

async function recordFunction(
  fn: string,
  specs: readonly VectorSpec[]
): Promise<void> {
  const ids = specs.map((spec) => spec.id)
  expect(new Set(ids).size).toBe(ids.length)
  const vectors = await withGogOracleProfile(
    async () => {
      const out: Vector[] = []
      for (const spec of specs) {
        out.push({
          id: spec.id,
          from: spec.from,
          input: spec.input,
          output: compact(await answerOf(spec.run))
        })
      }
      return out
    },
    { platform: 'win32' }
  )
  totalVectors += vectors.length
  writeOrCompareGolden(FAMILY, fn, { family: FAMILY, case: fn, vectors })
}

// --- the spawn and log recorders -------------------------------------------------------------------

interface ScriptedSpawn {
  code: number | null
  stderr?: string
  reject?: boolean
}

interface SpawnRecord {
  command: string
  argv: string[]
  options: unknown
}

function recordingSpawn(script: readonly ScriptedSpawn[]): {
  spawnAsync: SpawnAsync
  calls: SpawnRecord[]
  codes: Array<number | null | 'reject'>
} {
  const calls: SpawnRecord[] = []
  const codes: Array<number | null | 'reject'> = []
  const queue = [...script]
  const spawnAsync: SpawnAsync = (command, argv, options) => {
    calls.push({ command, argv: [...argv], options })
    const next = queue.shift() ?? { code: 0 }
    if (next.reject) {
      codes.push('reject')
      return Promise.reject(new Error('spawn failed'))
    }
    codes.push(next.code)
    return Promise.resolve({
      code: next.code,
      stdout: '',
      stderr: next.stderr ?? ''
    })
  }
  return { spawnAsync, calls, codes }
}

interface LogLine {
  level: 'info' | 'warning'
  prefix: string | null
  text: string
}

/** The `logInfo` and `logWarning` lines `fn` writes, in order. */
async function withLogs<T>(
  fn: (logs: LogLine[]) => Promise<T>
): Promise<{ value: T; logs: LogLine[] }> {
  const logs: LogLine[] = []
  const spies = (['logInfo', 'logWarning'] as const).map((name) =>
    jest.spyOn(logger, name).mockImplementation(((
      message: unknown,
      prefix?: unknown
    ) => {
      logs.push({
        level: name === 'logInfo' ? 'info' : 'warning',
        prefix: typeof prefix === 'string' ? prefix : null,
        text: Array.isArray(message) ? message.join(' ') : String(message)
      })
    }) as never)
  )
  try {
    return { value: await fn(logs), logs }
  } finally {
    for (const spy of spies) spy.mockRestore()
  }
}

/** The base64 script of a batch statement, decoded to its lines. */
function decodeBatch(statement: string): string[] {
  const encoded = /'-EncodedCommand','([A-Za-z0-9+/=]+)'/.exec(statement)?.[1]
  if (encoded === undefined) throw new Error('no -EncodedCommand in statement')
  return Buffer.from(encoded, 'base64').toString('utf16le').split('\n')
}

// ---------------------------------------------------------------------------------------------
// The 30 000-character cap
// ---------------------------------------------------------------------------------------------

interface BoundaryRecipe {
  id: string
  filler: string
  /** A fixed tail step; `pad` extra ASCII characters in it reach lengths the filler's own granularity skips. */
  pad: number
  steps: StepInput[]
  length: number
}

/**
 * Two steps whose batch statement is exactly `target` characters long, or (`first: 'above'`) the first length above it.
 * The first step's argument is `count` repeats of `filler`; `pad` ASCII characters are added to the second step.
 */
function boundarySteps(
  id: string,
  filler: string,
  target: number,
  mode: 'exact' | 'above'
): BoundaryRecipe {
  const build = (count: number, pad: number): StepInput[] => [
    { filePath: 'C:\\a.exe', args: [{ repeat: filler, count }] },
    { filePath: 'C:\\b.exe', args: ['b'.repeat(pad)] }
  ]
  const lengthOf = (count: number, pad: number): number =>
    batchStatement(build(count, pad).map(expandStep), { elevate: true }).length
  for (let pad = 0; pad < 6; pad++) {
    let low = 1
    let high = 40_000
    while (low < high) {
      const mid = Math.floor((low + high) / 2)
      if (lengthOf(mid, pad) >= target + (mode === 'above' ? 1 : 0)) high = mid
      else low = mid + 1
    }
    const length = lengthOf(low, pad)
    if (mode === 'above' ? length > target : length === target) {
      return { id, filler, pad, steps: build(low, pad), length }
    }
  }
  throw new Error(`no ${mode} step set for ${id}`)
}

const BOUNDARIES: BoundaryRecipe[] = [
  boundarySteps('batch-30000-ascii', 'a', MAX_BATCH_STATEMENT_CHARS, 'exact'),
  boundarySteps('batch-30004-ascii', 'a', MAX_BATCH_STATEMENT_CHARS, 'above'),
  boundarySteps(
    'batch-30000-cjk',
    '\u3042',
    MAX_BATCH_STATEMENT_CHARS,
    'exact'
  ),
  boundarySteps(
    'batch-30004-cjk',
    '\u3042',
    MAX_BATCH_STATEMENT_CHARS,
    'above'
  ),
  boundarySteps(
    'batch-30000-astral',
    '\u{1F600}',
    MAX_BATCH_STATEMENT_CHARS,
    'exact'
  ),
  boundarySteps(
    'batch-30004-astral',
    '\u{1F600}',
    MAX_BATCH_STATEMENT_CHARS,
    'above'
  )
]

// ---------------------------------------------------------------------------------------------
// The functions
// ---------------------------------------------------------------------------------------------

const stringVectors = (fn: (value: string) => unknown): VectorSpec[] =>
  STRINGS.map((entry) => ({
    id: entry.id,
    from: entry.from,
    input: { value: entry.value },
    run: () => fn(entry.value)
  }))

/** Argument lists for `toStartProcessArgumentList`, from the tests' steps and generated. */
const ARG_LISTS: Array<{ id: string; from: string; args: string[] }> = [
  { id: 'empty-list', from: GENERATED, args: [] },
  { id: 'one-plain', from: GENERATED, args: ['/x'] },
  {
    id: 'uninstall-switches',
    from: fromWin("'/ProductId=12'"),
    args: UNINSTALL_ARGS
  },
  {
    id: 'spaced-and-apostrophe',
    from: fromWin('y z'),
    args: ['/x', 'y z', "it's"]
  },
  { id: 'empty-argument', from: GENERATED, args: ['', 'a'] },
  {
    id: 'quote-and-backslash-edges',
    from: fromWin('say "hi"'),
    args: ['say "hi"', 'a\\"b', 'C:\\a b\\', '']
  },
  {
    id: 'smart-quotes',
    from: fromWin('a\\u2018b'),
    args: ['a\u2018b', 'a\u2019b', 'a\u201Ab', 'a\u201Bb', 'say \u201Chi\u201D']
  },
  {
    id: 'injection',
    from: fromWin('New-Item'),
    args: [`'; New-Item -ItemType File -Path '${MARKER}'; '`, 'x']
  },
  {
    id: 'whitespace-kinds',
    from: GENERATED,
    args: ['a\tb', 'a\nb', 'a\u00A0b', 'a\u2028b', 'a\u3000b', 'a\uFEFFb']
  },
  {
    id: 'astral-and-cjk',
    from: GENERATED,
    args: ['\u{1F600} x', '\u3042\u3044']
  },
  {
    id: 'dollar-and-backtick',
    from: GENERATED,
    args: ['$(calc)', '`x`', '[x]']
  },
  {
    id: 'real-dir-argument',
    from: fromWin("Bal's Gate [GOG]"),
    args: ["/dir=C:\\Games\\Bal's Gate [GOG] $env:USERNAME `tick"]
  }
]

const STATEMENTS: Array<{ id: string; statement: string }> = [
  { id: 'simple', statement: "Start-Process -FilePath 'C:\\a.exe' -Wait" },
  { id: 'empty', statement: '' },
  { id: 'with-quotes', statement: `Write-Host "a 'b' c"` },
  { id: 'multiline', statement: 'a\nb' },
  { id: 'smart-quote', statement: 'Write-Host \u2019x\u2019' },
  { id: 'astral', statement: 'Write-Host \u{1F600}' }
]

const OPTIONS = [
  { id: 'elevated', opts: { elevate: true } },
  { id: 'plain', opts: { elevate: false } },
  { id: 'elevated-hidden', opts: { elevate: true, hidden: true } },
  { id: 'plain-hidden', opts: { elevate: false, hidden: true } }
] as const

function statementSpecs(): VectorSpec[] {
  const out: VectorSpec[] = []
  for (const entry of STEPS) {
    for (const option of OPTIONS.slice(0, 2)) {
      out.push({
        id: `${entry.id}--${option.id}`,
        from: entry.from,
        input: { step: entry.step, opts: option.opts },
        run: () => startProcessStatement(expandStep(entry.step), option.opts)
      })
    }
  }
  const sample = STEPS[2] as StepVector
  for (const option of OPTIONS.slice(2)) {
    out.push({
      id: `${sample.id}--${option.id}`,
      from: sample.from,
      input: { step: sample.step, opts: option.opts },
      run: () => startProcessStatement(expandStep(sample.step), option.opts)
    })
  }
  return out
}

const BATCHES: Array<{
  id: string
  from: string
  steps: StepInput[]
}> = [
  {
    id: 'three-steps',
    from: fromWin('batchStatement is one hidden elevated'),
    steps: [
      { filePath: 'C:\\a b\\one.exe', args: ['/x', 'y z'] },
      { filePath: 'C:\\two.exe', args: [], workingDirectory: 'C:\\w' },
      { filePath: 'C:\\three.exe', args: ["it's"] }
    ]
  },
  {
    id: 'two-steps-with-an-order-probe',
    from: fromWin('does-not-exist'),
    steps: [
      {
        filePath: 'C:\\node.exe',
        args: ['probe.js', 'out1.json', 'one $env:USERNAME']
      },
      { filePath: 'C:\\missing.exe', args: ['/x'] },
      { filePath: 'C:\\node.exe', args: ['probe.js', 'out2.json', "two it's"] }
    ]
  },
  {
    id: 'one-step',
    from: GENERATED,
    steps: [{ filePath: 'C:\\a.exe', args: ['/x'] }]
  },
  { id: 'no-steps', from: GENERATED, steps: [] },
  {
    id: 'setup-redists',
    from: fromSetup('scriptinterpreter.exe'),
    steps: [STEPS[15], STEPS[16]].map((entry) => (entry as StepVector).step)
  },
  {
    id: 'multibyte-steps',
    from: GENERATED,
    steps: [STEPS[10], STEPS[13], STEPS[12]].map(
      (entry) => (entry as StepVector).step
    )
  }
]

function batchOutput(statement: string): unknown {
  return {
    statement,
    length: statement.length,
    utf8Bytes: Buffer.byteLength(statement, 'utf8'),
    encoded:
      /'-EncodedCommand','([A-Za-z0-9+/=]+)'/.exec(statement)?.[1] ?? null,
    lines: decodeBatch(statement)
  }
}

function batchSpecs(): VectorSpec[] {
  const out: VectorSpec[] = []
  for (const entry of BATCHES) {
    for (const option of OPTIONS.slice(0, 2)) {
      out.push({
        id: `${entry.id}--${option.id}`,
        from: entry.from,
        input: { steps: entry.steps, opts: option.opts },
        run: () =>
          batchOutput(batchStatement(entry.steps.map(expandStep), option.opts))
      })
    }
  }
  for (const boundary of BOUNDARIES) {
    out.push({
      id: boundary.id,
      from: fromWin('batchStatement(big'),
      input: { steps: boundary.steps, opts: { elevate: true } },
      run: () =>
        batchOutput(
          batchStatement(boundary.steps.map(expandStep), { elevate: true })
        )
    })
  }
  return out
}

interface RunCase {
  id: string
  from: string
  steps: StepInput[]
  script: ScriptedSpawn[]
}

const A_STEP: StepInput = { filePath: 'C:\\a.exe', args: ['/x'] }

const RUN_CASES: RunCase[] = [
  {
    id: 'no-steps',
    from: fromWin('makes no spawn for no steps'),
    steps: [],
    script: []
  },
  {
    id: 'one-step-no-cwd',
    from: fromWin('spawns one step directly'),
    steps: [A_STEP],
    script: [{ code: 0 }]
  },
  {
    id: 'one-step-with-cwd',
    from: fromWin("workingDirectory: 'C:\\\\w'"),
    steps: [{ ...A_STEP, workingDirectory: 'C:\\w' }],
    script: [{ code: 0 }]
  },
  {
    id: 'one-step-declined',
    from: fromWin('counts a non-zero exit'),
    steps: [{ filePath: 'C:\\a.exe', args: [] }],
    script: [{ code: 1, stderr: ' declined ' }]
  },
  {
    id: 'one-step-null-exit',
    from: GENERATED,
    steps: [A_STEP],
    script: [{ code: null }]
  },
  {
    id: 'one-step-rejects',
    from: fromWin('does not swallow a spawn rejection'),
    steps: [{ filePath: 'C:\\a.exe', args: [] }],
    script: [{ code: 0, reject: true }]
  },
  {
    id: 'three-steps-one-spawn',
    from: fromWin('puts several steps under ONE spawn'),
    steps: BATCHES[0]?.steps ?? [],
    script: [{ code: 0 }]
  },
  {
    id: 'three-steps-declined-batch',
    from: GENERATED,
    steps: BATCHES[0]?.steps ?? [],
    script: [{ code: 1, stderr: 'x' }]
  },
  {
    id: 'three-steps-batch-rejects',
    from: GENERATED,
    steps: BATCHES[0]?.steps ?? [],
    script: [{ code: 0, reject: true }]
  },
  {
    id: 'two-long-steps-fall-back',
    from: fromWin('falls back to one elevated spawn per step'),
    steps: [
      { filePath: 'C:\\a.exe', args: [{ repeat: 'a', count: 20_000 }] },
      { filePath: 'C:\\b.exe', args: [{ repeat: 'b', count: 20_000 }] }
    ],
    script: [{ code: 0 }, { code: 0 }]
  },
  {
    id: 'fall-back-one-declined',
    from: GENERATED,
    steps: [
      { filePath: 'C:\\a.exe', args: [{ repeat: 'a', count: 20_000 }] },
      {
        filePath: 'C:\\b.exe',
        args: [{ repeat: 'b', count: 20_000 }],
        workingDirectory: 'C:\\w'
      }
    ],
    script: [{ code: 1, stderr: 'abc' }, { code: 0 }]
  },
  {
    id: 'fall-back-second-rejects',
    from: GENERATED,
    steps: [
      { filePath: 'C:\\a.exe', args: [{ repeat: 'a', count: 20_000 }] },
      { filePath: 'C:\\b.exe', args: [{ repeat: 'b', count: 20_000 }] }
    ],
    script: [{ code: 0 }, { code: 0, reject: true }]
  },
  ...BOUNDARIES.map(
    (boundary): RunCase => ({
      id: boundary.id.replace('batch-', 'cap-'),
      from: fromWin('batchStatement(big'),
      steps: boundary.steps,
      script: [{ code: 0 }, { code: 0 }]
    })
  )
]

async function runElevatedVector(entry: RunCase): Promise<unknown> {
  const recorder = recordingSpawn(entry.script)
  const { value, logs } = await withLogs(() =>
    answerOf(() =>
      runElevatedSteps(
        { spawnAsync: recorder.spawnAsync },
        entry.steps.map(expandStep)
      )
    )
  )
  const first = recorder.calls[0]?.argv[3]
  return {
    result: value,
    spawns: recorder.calls.map((call) => ({
      command: call.command,
      argv: call.argv,
      options: call.options
    })),
    codes: recorder.codes,
    statementLength: typeof first === 'string' ? first.length : null,
    // What the 30_000 cap compared: the batch statement of these steps (several steps only).
    batchLength:
      entry.steps.length > 1
        ? batchStatement(entry.steps.map(expandStep), { elevate: true }).length
        : null,
    logs
  }
}

interface RetryCase {
  id: string
  from: string
  steps: StepInput[]
  codes: ScriptedSpawn[]
  answers: boolean[]
}

const RETRY_CASES: RetryCase[] = [
  {
    id: 'no-steps',
    from: fromWin('makes no spawn and no ask for no steps'),
    steps: [],
    codes: [],
    answers: []
  },
  {
    id: 'ok-first-time',
    from: fromWin('does not ask when every launch exits 0'),
    steps: [{ filePath: 'C:\\a.exe', args: ['/x'] }],
    codes: [{ code: 0 }],
    answers: []
  },
  {
    id: 'declined-answer-no',
    from: fromWin('asks once and stops when the answer is no'),
    steps: [{ filePath: 'C:\\a.exe', args: ['/x'] }],
    codes: [{ code: 1 }],
    answers: [false]
  },
  {
    id: 'declined-answer-yes-then-ok',
    from: fromWin('re-runs the same steps on yes'),
    steps: [{ filePath: 'C:\\a.exe', args: ['/x'] }],
    codes: [{ code: 1 }, { code: 0 }],
    answers: [true]
  },
  {
    id: 'declined-twice-yes-then-no',
    from: fromWin('asks again after a second failure'),
    steps: [{ filePath: 'C:\\a.exe', args: ['/x'] }],
    codes: [{ code: 1 }, { code: 1 }],
    answers: [true, false]
  },
  {
    id: 'rejecting-spawn-asks-nothing',
    from: fromWin('rejects on a rejecting spawn without asking'),
    steps: [{ filePath: 'C:\\a.exe', args: ['/x'] }],
    codes: [{ code: 0, reject: true }],
    answers: []
  },
  {
    id: 'batch-retry-reruns-every-step',
    from: GENERATED,
    steps: BATCHES[0]?.steps ?? [],
    codes: [{ code: 1 }, { code: 0 }],
    answers: [true]
  },
  {
    id: 'three-declines-then-no',
    from: GENERATED,
    steps: [{ filePath: 'C:\\a.exe', args: ['/x'] }],
    codes: [{ code: 1 }, { code: 1 }, { code: 1 }],
    answers: [true, true, false]
  },
  {
    id: 'null-exit-counts-as-failed',
    from: GENERATED,
    steps: [{ filePath: 'C:\\a.exe', args: ['/x'] }],
    codes: [{ code: null }, { code: 0 }],
    answers: [true]
  },
  {
    id: 'fall-back-retry',
    from: GENERATED,
    steps: [
      { filePath: 'C:\\a.exe', args: [{ repeat: 'a', count: 20_000 }] },
      { filePath: 'C:\\b.exe', args: [{ repeat: 'b', count: 20_000 }] }
    ],
    codes: [{ code: 0 }, { code: 1 }, { code: 0 }, { code: 0 }],
    answers: [true]
  }
]

async function retryVector(entry: RetryCase): Promise<unknown> {
  const recorder = recordingSpawn(entry.codes)
  const answers = [...entry.answers]
  let asks = 0
  const { value, logs } = await withLogs(() =>
    answerOf(() =>
      runElevatedStepsWithRetry(
        { spawnAsync: recorder.spawnAsync },
        entry.steps.map(expandStep),
        () => {
          asks++
          return Promise.resolve(answers.shift() ?? false)
        }
      )
    )
  )
  return {
    result: value,
    asks,
    spawns: recorder.calls.map((call) => ({
      command: call.command,
      argv: call.argv,
      options: call.options
    })),
    codes: recorder.codes,
    logs
  }
}

const UNINSTALL_STEPS: Array<{
  id: string
  from: string
  uninstallerPath: string
  productId: string
  installDirectory: string
}> = [
  {
    id: 'short-path',
    from: fromWin("gogUninstallStep('C:\\\\g\\\\unins000.exe'"),
    uninstallerPath: 'C:\\g\\unins000.exe',
    productId: '12',
    installDirectory: 'C:\\g'
  },
  {
    id: 'spaced-path',
    from: fromWin('Some Game\\\\unins000.exe'),
    uninstallerPath: 'C:\\Some Game\\unins000.exe',
    productId: '12',
    installDirectory: 'C:\\Some Game'
  },
  {
    id: 'real-product-id',
    from: fromWin('1207658930'),
    uninstallerPath: 'C:\\GOG Games\\Cyberpunk 2077\\unins000.exe',
    productId: '1207658930',
    installDirectory: 'C:\\GOG Games\\Cyberpunk 2077'
  },
  {
    id: 'brackets-and-apostrophe',
    from: GENERATED,
    uninstallerPath: "C:\\Games\\Bal's Gate [GOG]\\unins000.exe",
    productId: '1',
    installDirectory: "C:\\Games\\Bal's Gate [GOG]"
  },
  {
    id: 'trailing-backslash-directory',
    from: GENERATED,
    uninstallerPath: 'C:\\g\\unins000.exe',
    productId: '12',
    installDirectory: 'C:\\g dir\\'
  },
  {
    id: 'smart-quotes',
    from: GENERATED,
    uninstallerPath: 'C:\\o\u2019brien\\unins000.exe',
    productId: '\u20189\u2019',
    installDirectory: 'C:\\o\u2019brien'
  },
  {
    id: 'empty-product-id',
    from: GENERATED,
    uninstallerPath: 'C:\\g\\unins000.exe',
    productId: '',
    installDirectory: 'C:\\g'
  }
]

const FUNCTIONS: Array<{
  fn: string
  specs: () => VectorSpec[]
}> = [
  {
    fn: 'toPowerShellLiteral',
    specs: () => stringVectors(toPowerShellLiteral)
  },
  {
    fn: 'toPowerShellPathLiteral',
    specs: () => stringVectors(toPowerShellPathLiteral)
  },
  { fn: 'toWindowsArgument', specs: () => stringVectors(toWindowsArgument) },
  {
    fn: 'toStartProcessArgumentList',
    specs: () =>
      ARG_LISTS.map((entry) => ({
        id: entry.id,
        from: entry.from,
        input: { args: entry.args },
        run: () => toStartProcessArgumentList(entry.args)
      }))
  },
  {
    fn: 'powershellCommandArgs',
    specs: () =>
      STATEMENTS.map((entry) => ({
        id: entry.id,
        from: GENERATED,
        input: { statement: entry.statement },
        run: () => powershellCommandArgs(entry.statement)
      }))
  },
  { fn: 'startProcessStatement', specs: statementSpecs },
  {
    fn: 'elevatedStartProcessArgs',
    specs: () =>
      STEPS.map((entry) => ({
        id: entry.id,
        from: entry.from,
        input: { step: entry.step },
        run: () => elevatedStartProcessArgs(expandStep(entry.step))
      }))
  },
  {
    fn: 'gogUninstallStep',
    specs: () =>
      UNINSTALL_STEPS.map((entry) => ({
        id: entry.id,
        from: entry.from,
        input: {
          uninstallerPath: entry.uninstallerPath,
          productId: entry.productId,
          installDirectory: entry.installDirectory
        },
        run: () =>
          gogUninstallStep(
            entry.uninstallerPath,
            entry.productId,
            entry.installDirectory
          )
      }))
  },
  { fn: 'batchStatement', specs: batchSpecs },
  {
    fn: 'runElevatedSteps',
    specs: () =>
      RUN_CASES.map((entry) => ({
        id: entry.id,
        from: entry.from,
        input: { steps: entry.steps, codes: entry.script },
        run: () => runElevatedVector(entry)
      }))
  },
  {
    fn: 'runElevatedStepsWithRetry',
    specs: () =>
      RETRY_CASES.map((entry) => ({
        id: entry.id,
        from: entry.from,
        input: {
          steps: entry.steps,
          codes: entry.codes,
          answers: entry.answers
        },
        run: () => retryVector(entry)
      }))
  }
]

describe('golden/elevation: the quoting and batching rules of the elevated Windows launches', () => {
  it.each(FUNCTIONS.map((entry) => [entry.fn, entry] as const))(
    '%s',
    async (_fn, entry) => {
      await recordFunction(entry.fn, entry.specs())
    }
  )

  it('has the vacuous-pass guards', () => {
    const ids = FUNCTIONS.map((entry) => entry.fn)
    syncManifest(FAMILY, ids, ELEVATION_FLOOR, {
      vectors: totalVectors,
      vectorFloor: ELEVATION_VECTOR_FLOOR
    })
    const manifest = assertManifest(FAMILY, ids, ELEVATION_FLOOR)
    assertAtOrAboveFloor(
      'elevation oracle vectors',
      totalVectors,
      ELEVATION_VECTOR_FLOOR
    )
    if (manifest) {
      expect(manifest.vectors).toBe(totalVectors)
      assertAtOrAboveFloor(
        'elevation oracle manifest vector floor',
        Number(manifest.vectorFloor),
        ELEVATION_VECTOR_FLOOR
      )
    }
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, ELEVATION_FLOOR)
  })

  it('every exported function of both modules has a golden but gogUninstallerSwitches', () => {
    expect(FUNCTIONS.map((entry) => entry.fn).sort()).toEqual(
      [
        'batchStatement',
        'elevatedStartProcessArgs',
        'gogUninstallStep',
        'powershellCommandArgs',
        'runElevatedSteps',
        'runElevatedStepsWithRetry',
        'startProcessStatement',
        'toPowerShellLiteral',
        'toPowerShellPathLiteral',
        'toStartProcessArgumentList',
        'toWindowsArgument'
      ].sort()
    )
  })

  it('the cap vectors sit on 30000 and the first length above it', () => {
    for (const boundary of BOUNDARIES) {
      expect(boundary.length).toBe(
        boundary.id.includes('30000')
          ? MAX_BATCH_STATEMENT_CHARS
          : MAX_BATCH_STATEMENT_CHARS + 4
      )
    }
  })
})
