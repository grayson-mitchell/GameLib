/**
 * The nile setup oracle (92.2-09, D-12, D-13, D-15, D-18): what the deployed TypeScript does after nile has downloaded a
 * game, recorded as `golden/setup/<case>.json` in the `gamelib-nile` fixtures. 92.2-18 replays the goldens against the Rust
 * setup. It covers `setup()` (reached by `install()` on Windows and by the launch hook everywhere else), the Windows
 * post-install actions (`runPostInstallActionsWithRetry`: the PowerShell argv, the exit markers, the valid returns, the wait
 * and the retry), the wine path on macOS and Linux, and `askNileSetupRetry`'s dialog answers.
 *
 * Every case drives the real entry over the real `NileLibraryManager` and the recording seams of
 * `nileOracle/installRig.ts`: `spawnAsync` answers the PowerShell result the case scripted (the program's exit code, a
 * failure, no process), the wine command runner records the commands, and the dialog seam presses the buttons the case
 * lists and records the text a player reads. No module is mocked, nothing is spawned and the case's HOME is a fresh
 * `createFakeHomeProfile()` (D-18). A reply typed in this file is a synthetic stand-in for powershell.exe; there is no
 * capture of a Windows post-install (the 92.2-06 title has none), so the labels say `synthetic`.
 *
 * Windows cases run on a posix host with `process.platform` and `isWindows` injected: the game folder in the PowerShell
 * argv is the profile's posix path spelled `<HOME>/...`, and a file test of a Command resolves against the real (empty)
 * game folder. The pure cases (`pure-args`, `pure-parse-result`, `pure-action-worked`) carry real Windows paths and are the
 * authority for the argv text.
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import { win32 } from 'path'
import type { GameSettings, WineInstallation } from 'common/types'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import {
  INSTALL_APP,
  INSTALL_TITLE,
  powershellByCommand,
  powershellExit,
  powershellFailure,
  powershellNoProcess,
  recordInstallCase,
  type InstallCase,
  type SpawnAnswer
} from 'backend/testUtils/nileOracle/installRig'
import {
  installLogRecorder,
  installedRecord,
  installPathOf,
  libraryEntry,
  type CaseSeed
} from 'backend/testUtils/nileOracle/libraryRig'
import setup, {
  askNileSetupRetry,
  runNileWindowsPostInstall
} from 'backend/storeManagers/nile/setup'
import {
  DEFAULT_VALID_RETURNS,
  POST_INSTALL_EXIT_MARKER,
  POST_INSTALL_NONE_MARKER,
  parsePostInstallResult,
  postInstallActionWorked,
  postInstallPowerShellArgs,
  runPostInstallActionsWithRetry,
  type PostInstallResult
} from 'backend/storeManagers/nile/windowsPostInstall'

const FAMILY = 'setup'
/** The count of goldens this file records (cases x platforms); lowering the committed MANIFEST alone cannot weaken the guard. */
const SETUP_FLOOR = 60

const ALL: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']
const WINE_HOSTS: readonly OraclePlatform[] = ['darwin', 'linux']
const WINDOWS: readonly OraclePlatform[] = ['win32']

const takeLog = installLogRecorder()

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

const GAME_FOLDER = installPathOf(INSTALL_TITLE)
const ENTRY = libraryEntry(INSTALL_APP, INSTALL_TITLE)
const INSTALLED = installedRecord(INSTALL_APP, GAME_FOLDER, '1.0.0', 1024)

/** Owned, not installed: the game has no install path. */
const OWNED: CaseSeed = {
  warm: { config: { 'library.json': [ENTRY] } }
}

/** Installed, with this `fuel.json` (or none) in the game folder. */
const installedWith = (fuel?: unknown): CaseSeed => ({
  warm: {
    config: { 'library.json': [ENTRY], 'installed.json': [INSTALLED] }
  },
  ...(fuel === undefined
    ? {}
    : { home: { [`Games/${INSTALL_TITLE}/fuel.json`]: fuel } })
})

const withPostInstall = (
  postInstall: ReadonlyArray<Record<string, unknown>>
): CaseSeed => installedWith({ PostInstall: postInstall })

/** Wine installations that exist nowhere: only their shape reaches the recorded settings. */
const CROSSOVER = {
  bin: '/opt/oracle-wine/crossover/bin/wine',
  name: 'CrossOver 24',
  type: 'crossover'
} as WineInstallation
const PROTON = {
  bin: '/opt/oracle-wine/proton/proton',
  name: 'Proton 9',
  type: 'proton'
} as WineInstallation

const WINE_SETTINGS = (wine: WineInstallation): Partial<GameSettings> => ({
  wineVersion: wine,
  winePrefix: '/opt/oracle-prefix'
})

// ---------------------------------------------------------------------------------------------
// The post-install programs the cases run
// ---------------------------------------------------------------------------------------------

const VC = { Command: 'redist\\vc_redist.x64.exe', Args: ['/q', '/norestart'] }
const DX = { Command: 'redist\\dxsetup.exe' }
const HIDDEN = { Command: 'redist\\quiet.exe', Args: [], HideWindow: true }

const A = { Command: 'a.exe', Args: ['/q'] }
const B = { Command: 'b.exe', Args: ['/quiet', 'x y'] }
const C = { Command: 'c.exe', Args: [] }

const run = (
  name: string,
  platforms: readonly OraclePlatform[],
  build: (platform: OraclePlatform) => Omit<InstallCase, 'name'>
): CaseOf => ({
  platforms,
  build: (platform) => ({ name, ...build(platform) })
})

interface CaseOf {
  platforms: readonly OraclePlatform[]
  build: (platform: OraclePlatform) => InstallCase
}

/** A case that drives `setup()` over a seed. */
const setupCase = (
  name: string,
  platforms: readonly OraclePlatform[],
  body: Omit<InstallCase, 'name' | 'entry' | 'drive'> & {
    installedPath?: string
  }
): CaseOf =>
  run(name, platforms, (platform) => {
    const { installedPath, ...rest } = body
    return {
      entry: 'setup',
      ...rest,
      input: { platform, ...rest.input },
      drive: ({ deps }) => setup(deps as never, INSTALL_APP, installedPath)
    }
  })

// ---------------------------------------------------------------------------------------------
// The pure vectors (windowsPostInstall.test.ts and setupPostInstall.win32.test.ts)
// ---------------------------------------------------------------------------------------------

const FOLDER = 'C:\\Games\\Some Game'
const G = 'C:\\Games\\G [x]'
const HOSTILE_ARGS = [
  '$env:USERNAME',
  'a;b',
  '(calc)',
  'back`tick `n $(calc)',
  'say "hi"',
  'C:\\t d\\',
  '',
  '\u2019',
  "it's",
  'a,b',
  '@(1)',
  '-Verb',
  '/v"/qn"',
  'line1\nline2 $x',
  'C:\\two\\\\',
  'a\\"b'
]
const QUOTES_ARGS = [
  'a\u2018b',
  'a\u2019b',
  'a\u201Ab',
  'a\u201Bb',
  'say \u201Chi\u201D',
  'it\u2019s \u2018all\u2019 \u201Aof\u201B them',
  "'; Write-Host x; '",
  '\u2019; Write-Host x; \u2019'
]
const HOSTILE_STATEMENTS = [
  '; New-Item x; #',
  "'; calc; '",
  '\u2019; calc; \u2019',
  '$(calc)',
  '`; calc',
  '} catch { calc } try {'
]

interface ArgsVector {
  id: string
  command: string
  args: readonly string[]
  folder?: string
  /** `hidden` as the options carry it; absent leaves the options empty. */
  hidden?: boolean
  /** The file test says the Command resolved against the folder is a file. */
  present?: boolean
  /** The file test says every path is a file (the folder itself passes for one). */
  everything?: boolean
}

const quoteVectors: ArgsVector[] = [
  'U+0027',
  'U+2018',
  'U+2019',
  'U+201A',
  'U+201B'
].map((name) => {
  const q = String.fromCodePoint(Number.parseInt(name.slice(2), 16))
  return {
    id: `single-quote-${name}`,
    command: `a${q}b.exe`,
    args: [`c${q}d`],
    folder: `C:\\e${q}f`
  }
})

const ARGS_VECTORS: ArgsVector[] = [
  {
    id: 'basic',
    command: 'redist\\tool.exe',
    args: ['/q', '/norestart']
  },
  { id: 'no-arguments', command: 'tool.exe', args: [] },
  { id: 'one-empty-argument', command: 'tool.exe', args: [''] },
  ...quoteVectors,
  {
    id: 'other-typographic-quote-and-hostile-punctuation',
    command: 'a\u201Cb.exe',
    args: ['; New-Item x; #', '$(calc)', 'back`tick', 'two\nlines']
  },
  {
    id: 'plain-arguments-for-the-same-command',
    command: 'a\u201Cb.exe',
    args: ['a', 'b', 'c', 'd']
  },
  {
    id: 'windows-quoting',
    command: 'tool.exe',
    args: ['C:\\a b\\', 'say "hi"', 'plain']
  },
  {
    id: 'brackets-and-backtick-in-the-folder',
    command: 'redist[y]\\tool.exe',
    args: ['[z]'],
    folder: 'C:\\Games\\G [x]`'
  },
  { id: 'hidden-true', command: 'tool.exe', args: ['/q'], hidden: true },
  { id: 'hidden-false', command: 'tool.exe', args: ['/q'], hidden: false },
  { id: 'hidden-absent', command: 'tool.exe', args: ['/q'] },
  {
    id: 'hostile-command-arguments-and-folder',
    command: "x'; calc; '.exe",
    args: HOSTILE_STATEMENTS,
    folder: "C:\\G'; calc; '",
    hidden: true
  },
  {
    id: 'hostile-arguments-as-plain-ones',
    command: 'x.exe',
    args: HOSTILE_STATEMENTS.map((_, i) => `a${i}`),
    folder: 'C:\\G',
    hidden: true
  },
  {
    id: 'hostile-arguments-from-a-hostile-folder',
    command: 'redist\\to;(o) l $x \u2019.exe',
    args: ['probe.js', 'out.json', ...HOSTILE_ARGS],
    folder: "C:\\gl-a4o-o'brien [x] \u2019Gate\u2019 $HOME ",
    present: true
  },
  {
    id: 'every-typographic-quote-in-the-folder',
    command: 'tool.exe',
    args: ['probe.js', 'out.json', ...QUOTES_ARGS],
    folder: 'C:\\gl-a4o-q\u2018a\u2019 \u201Ab\u201B [y] \u201Cc\u201D ',
    present: true
  },
  {
    id: 'injection-ascii-quote-argument',
    command: 'tool.exe',
    args: [
      'probe.js',
      'out.json',
      '; New-Item -ItemType File -Path C:\\m\\marker.txt; #'
    ],
    present: true
  },
  {
    id: 'injection-u2019-argument',
    command: 'tool.exe',
    args: [
      'probe.js',
      'out.json',
      '\u2019; New-Item -ItemType File -Path \u2019C:\\m\\marker.txt\u2019; #'
    ],
    present: true
  },
  {
    id: 'injection-backtick-and-subexpression-argument',
    command: 'tool.exe',
    args: [
      'probe.js',
      'out.json',
      '$(New-Item -ItemType File -Path C:\\m\\marker.txt) `; #'
    ],
    present: true
  },
  {
    id: 'injection-in-the-command',
    command: "x'; New-Item -ItemType File -Path C:\\m\\marker.txt; #",
    args: []
  },
  {
    id: 'game-folder-own-where-exe',
    command: 'where.exe',
    args: ['probe.js', 'out.json', '/q'],
    present: true
  },
  {
    id: 'brackets-and-backtick-in-folder-and-file-names',
    command: 'redist[y] d`1\\to[z]`o l.exe',
    args: ['probe.js', 'out.json', '[z]'],
    folder: 'C:\\gl-a4o-brk [x] ',
    present: true
  },
  {
    id: 'no-extension',
    command: 'redist\\tool',
    args: ['probe.js', 'out.json', 'x']
  },
  {
    id: 'file-in-the-folder-backslash',
    command: 'redist[y]\\tool.exe',
    args: [],
    folder: G,
    present: true
  },
  {
    id: 'file-in-the-folder-slash',
    command: 'redist[y]/tool.exe',
    args: [],
    folder: G,
    present: true
  },
  {
    id: 'absolute-file',
    command: 'D:\\Other [z]\\tool.exe',
    args: [],
    folder: G,
    present: true
  },
  { id: 'program-on-path', command: 'msiexec.exe', args: [], folder: G },
  { id: 'no-such-file', command: 'redist\\tool', args: [], folder: G },
  {
    id: 'no-such-file-with-brackets',
    command: 'redist[y]\\tool',
    args: [],
    folder: G
  },
  {
    id: 'empty-command-folder-passes-for-a-file',
    command: '',
    args: [],
    folder: G,
    everything: true
  }
]

const argsRow = (vector: ArgsVector) => {
  const folder = vector.folder ?? FOLDER
  const resolved = win32.resolve(folder, vector.command)
  const isFile = (path: string): boolean =>
    vector.everything === true || (vector.present === true && path === resolved)
  return {
    id: vector.id,
    command: vector.command,
    args: vector.args,
    folder,
    ...(vector.hidden === undefined ? {} : { hidden: vector.hidden }),
    fileTest: vector.everything
      ? 'every path is a file'
      : vector.present
        ? `only ${resolved} is a file`
        : 'no path is a file',
    argv: postInstallPowerShellArgs(
      vector.command,
      vector.args,
      folder,
      isFile,
      vector.hidden === undefined ? {} : { hidden: vector.hidden }
    )
  }
}

const EXIT = POST_INSTALL_EXIT_MARKER
const NONE = POST_INSTALL_NONE_MARKER
const PARSE_VECTORS: Array<{
  id: string
  code: number | null
  stdout: string
  stderr: string
}> = [
  { id: 'exit-code', code: 0, stdout: `${EXIT}7`, stderr: '' },
  {
    id: 'crlf-and-last-marker',
    code: 0,
    stdout: `noise\r\n${EXIT}1\r\n${EXIT}3010\r\n`,
    stderr: ''
  },
  {
    id: 'negative-exit-code',
    code: 0,
    stdout: `${EXIT}-1073741819\n`,
    stderr: ''
  },
  { id: 'no-process', code: 0, stdout: `${NONE}\r\n`, stderr: '' },
  {
    id: 'non-zero-with-stderr',
    code: 1,
    stdout: '',
    stderr:
      '\r\nThis command cannot be run due to the error: The system cannot find the file specified.\r\nsecond line\r\n'
  },
  { id: 'non-zero-with-no-stderr', code: 2, stdout: '', stderr: '' },
  {
    id: 'non-zero-with-a-marker',
    code: 1,
    stdout: `${EXIT}0`,
    stderr: ''
  },
  { id: 'no-marker', code: 0, stdout: 'hello\n', stderr: '' },
  { id: 'marker-without-a-code', code: 0, stdout: `${EXIT}`, stderr: '' },
  { id: 'marker-with-text', code: 0, stdout: `${EXIT}abc`, stderr: '' },
  { id: 'marker-with-a-fraction', code: 0, stdout: `${EXIT}1.5`, stderr: '' },
  { id: 'killed-with-a-marker', code: null, stdout: `${EXIT}0`, stderr: '' }
]

const exited = (exitCode: number): PostInstallResult => ({
  kind: 'exited',
  exitCode
})
const FAILED: PostInstallResult = { kind: 'failed', reason: 'declined' }
const NOT_WAITED: PostInstallResult = { kind: 'not-waited' }
const WORKED_VECTORS: Array<{
  id: string
  result: PostInstallResult
  validReturns: unknown
}> = [
  { id: 'default-3010', result: exited(3010), validReturns: undefined },
  { id: 'default-0', result: exited(0), validReturns: undefined },
  { id: 'default-5', result: exited(5), validReturns: undefined },
  { id: 'listed-7', result: exited(7), validReturns: [0, 7] },
  { id: 'listed-excludes-1638', result: exited(1638), validReturns: [0] },
  { id: 'empty-list', result: exited(1641), validReturns: [] },
  { id: 'no-integer', result: exited(1641), validReturns: ['x', 1.5] },
  { id: 'a-string', result: exited(1641), validReturns: 'x' },
  { id: 'an-object', result: exited(1641), validReturns: { 0: 0 } },
  { id: 'null-list', result: exited(5), validReturns: null },
  { id: 'mixed-list-hit', result: exited(0), validReturns: ['x', 0] },
  { id: 'mixed-list-miss', result: exited(3010), validReturns: ['x', 0] },
  ...[undefined, [], [0], [1], ['x']].map((list, i) => ({
    id: `failed-with-list-${i}`,
    result: FAILED,
    validReturns: list
  })),
  { id: 'not-waited', result: NOT_WAITED, validReturns: [0] }
]

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

/** The PowerShell answers of one post-install program, one per run, the last repeating. */
const programs = (
  queues: Record<string, readonly SpawnAnswer[]>
): Pick<InstallCase, 'spawn'> => ({ spawn: powershellByCommand(queues) })

/** A case that asks `askNileSetupRetry` over the dialog seam. */
const askCase = (
  name: string,
  answer: number | { rejects: string },
  note: string
): CaseOf =>
  run(name, ALL, (platform) => ({
    entry: 'askNileSetupRetry',
    input: { platform, answer, note, title: 'Tom & Jerry' },
    dialogAnswers: [answer],
    drive: ({ deps }) => askNileSetupRetry(deps, 'Tom & Jerry')
  }))

const CASES: CaseOf[] = [
  // --- setup() with nothing to run -----------------------------------------------------------
  setupCase('setup-no-game', ALL, {
    input: { note: 'the library holds no such game' }
  }),
  setupCase('setup-no-install-path', ALL, {
    input: { note: 'owned, not installed, and setup is given no path' },
    seed: OWNED
  }),
  setupCase('setup-no-fuel', ALL, {
    input: { note: 'the game folder holds no fuel.json' },
    seed: installedWith()
  }),
  setupCase('setup-no-post-install', ALL, {
    input: { note: 'fuel.json lists no PostInstall' },
    seed: withPostInstall([])
  }),

  // --- setup() on macOS and Linux: the wine path -------------------------------------------
  run('setup-wine-actions', WINE_HOSTS, (platform) => ({
    entry: 'setup',
    input: { platform, postInstall: [VC, DX], engine: 'skip' },
    seed: withPostInstall([VC, DX]),
    gameSettings: WINE_SETTINGS(platform === 'darwin' ? CROSSOVER : PROTON),
    drive: ({ deps }) => setup(deps as never, INSTALL_APP)
  })),
  run('setup-wine-engine-use', ['darwin'], (platform) => ({
    entry: 'setup',
    input: {
      platform,
      postInstall: [VC],
      engine: 'use, with the settings the engine overlays'
    },
    seed: withPostInstall([VC]),
    gameSettings: WINE_SETTINGS(CROSSOVER),
    channels: {
      engine_launch_select: () => ({
        kind: 'use',
        key: `nile:${INSTALL_APP}`,
        logLines: ['synthetic: CrossOver 24 chosen for the setup'],
        launchSettings: {
          ...WINE_SETTINGS(CROSSOVER),
          winePrefix: '/opt/oracle-engine-prefix'
        }
      }),
      engine_launch_settings_get: () => ({
        ...WINE_SETTINGS(CROSSOVER),
        winePrefix: '/opt/oracle-engine-prefix'
      })
    },
    drive: ({ deps }) => setup(deps as never, INSTALL_APP)
  })),
  run('setup-wine-engine-refused', ['darwin'], (platform) => ({
    entry: 'setup',
    input: { platform, postInstall: [VC], engine: 'refused' },
    seed: withPostInstall([VC]),
    gameSettings: WINE_SETTINGS(CROSSOVER),
    channels: {
      engine_launch_select: () => ({
        kind: 'refused',
        key: `nile:${INSTALL_APP}`,
        logLines: []
      })
    },
    drive: ({ deps }) => setup(deps as never, INSTALL_APP)
  })),
  run('setup-wine-check-fails', ['linux'], (platform) => ({
    entry: 'setup',
    input: { platform, postInstall: [VC], wineCheck: 'not ok' },
    seed: withPostInstall([VC]),
    gameSettings: WINE_SETTINGS(PROTON),
    channels: {
      launch_check_wine_before_launch: () => ({
        ok: false,
        log: [
          {
            level: 'error',
            parts: ['synthetic: no usable wine for the setup']
          }
        ]
      })
    },
    drive: ({ deps }) => setup(deps as never, INSTALL_APP)
  })),

  // --- setup() on Windows: every program waited for and judged by its exit code -------------
  setupCase('setup-win32-actions', WINDOWS, {
    input: {
      postInstall: [VC, DX, HIDDEN],
      note: 'an action with Args, one with none, one with HideWindow; every program exits 0 or a restart code'
    },
    seed: withPostInstall([VC, DX, HIDDEN]),
    ...programs({
      [VC.Command]: [powershellExit(0)],
      [DX.Command]: [powershellExit(3010)],
      [HIDDEN.Command]: [powershellExit(1641)]
    })
  }),
  setupCase('setup-win32-judged', WINDOWS, {
    input: {
      note: 'exit 7 against ValidReturns [0] fails, [0, 7] passes; 3010 with no list passes; 5 with no list fails; the player answers Install anyway'
    },
    seed: withPostInstall([
      { Command: 'strict.exe', Args: [], ValidReturns: [0] },
      { Command: 'listed.exe', Args: [], ValidReturns: [0, 7] },
      { Command: 'restart.exe', Args: [] },
      { Command: 'five.exe', Args: [] }
    ]),
    dialogAnswers: [1],
    ...programs({
      'strict.exe': [powershellExit(7)],
      'listed.exe': [powershellExit(7)],
      'restart.exe': [powershellExit(3010)],
      'five.exe': [powershellExit(5)]
    })
  }),
  setupCase('setup-win32-invalid-return', WINDOWS, {
    input: {
      note: 'powershell.exe exits 0 with no marker: no result reported, a failure'
    },
    seed: withPostInstall([A]),
    dialogAnswers: [2],
    ...programs({
      'a.exe': [{ code: 0, stdout: 'hello\r\n', stderr: '' }]
    })
  }),
  setupCase('setup-win32-start-fails', WINDOWS, {
    input: {
      note: 'Start-Process threw (the program does not exist): stderr and exit 1; the player answers Cancel'
    },
    seed: withPostInstall([A]),
    dialogAnswers: [2],
    ...programs({
      'a.exe': [
        powershellFailure(
          'This command cannot be run due to the error: The system cannot find the file specified.'
        )
      ]
    })
  }),
  setupCase('setup-win32-spawn-rejects', WINDOWS, {
    input: { note: 'powershell.exe cannot be started: setup() rejects' },
    seed: withPostInstall([A]),
    ...programs({ 'a.exe': [{ rejects: 'spawn powershell ENOENT' }] })
  }),
  setupCase('setup-win32-not-waited', WINDOWS, {
    input: {
      note: 'Start-Process returned no process to wait for: logged, not counted'
    },
    seed: withPostInstall([A]),
    ...programs({ 'a.exe': [powershellNoProcess()] })
  }),
  setupCase('setup-win32-retry-then-ok', WINDOWS, {
    input: { note: 'the program fails once; Try again; it passes' },
    seed: withPostInstall([A]),
    dialogAnswers: [0],
    ...programs({ 'a.exe': [powershellExit(5), powershellExit(0)] })
  }),
  setupCase('setup-win32-retry-failed-only', WINDOWS, {
    input: {
      note: 'three programs, two fail; Try again re-runs only those two, in order, with the same argv'
    },
    seed: withPostInstall([A, B, C]),
    dialogAnswers: [0],
    ...programs({
      'a.exe': [powershellExit(5), powershellExit(0)],
      'b.exe': [powershellExit(0)],
      'c.exe': [powershellExit(7), powershellExit(0)]
    })
  }),
  setupCase('setup-win32-retry-give-up', WINDOWS, {
    input: {
      note: 'the program keeps failing; Try again twice, then Cancel: one blocking failure after three runs'
    },
    seed: withPostInstall([A]),
    dialogAnswers: [0, 0, 2],
    ...programs({ 'a.exe': [powershellExit(5)] })
  }),
  setupCase('setup-win32-keep', WINDOWS, {
    input: { note: 'the program fails; Install anyway: nothing blocks' },
    seed: withPostInstall([A]),
    dialogAnswers: [1],
    ...programs({ 'a.exe': [powershellExit(5)] })
  }),
  setupCase('setup-win32-closed-dialog', WINDOWS, {
    input: {
      note: 'the program fails and the dialog transport fails: read as Cancel'
    },
    seed: withPostInstall([A]),
    dialogAnswers: [{ rejects: 'transport closed' }],
    ...programs({ 'a.exe': [powershellExit(5)] })
  }),
  run('setup-win32-watchdog-pause', WINDOWS, (platform) => ({
    entry: 'runNileWindowsPostInstall',
    input: {
      platform,
      note: 'the stall watchdog is paused across every launch and question, and ends after Try again'
    },
    dialogAnswers: [0],
    ...programs({ 'a.exe': [powershellExit(5), powershellExit(0)] }),
    drive: ({ deps }) =>
      runNileWindowsPostInstall(
        deps as never,
        INSTALL_APP,
        'Some Game',
        FOLDER,
        [A]
      )
  })),
  run('setup-win32-nothing-to-run', WINDOWS, (platform) => ({
    entry: 'runNileWindowsPostInstall',
    input: {
      platform,
      note: 'no program: nothing spawned, the pause balanced'
    },
    drive: ({ deps }) =>
      runNileWindowsPostInstall(
        deps as never,
        INSTALL_APP,
        'Some Game',
        FOLDER,
        []
      )
  })),
  run('retry-loop-all-pass', WINDOWS, (platform) => ({
    entry: 'runPostInstallActionsWithRetry',
    input: { platform, actions: [A, B, C], note: 'nothing is asked' },
    ...programs({
      'a.exe': [powershellExit(0)],
      'b.exe': [powershellExit(0)],
      'c.exe': [powershellExit(3010)]
    }),
    drive: ({ deps }) =>
      runPostInstallActionsWithRetry(deps as never, [A, B, C], FOLDER, () =>
        Promise.resolve('cancel')
      )
  })),
  run('retry-loop-none', WINDOWS, (platform) => ({
    entry: 'runPostInstallActionsWithRetry',
    input: { platform, actions: [], note: 'no actions: attempts is 0' },
    drive: ({ deps }) =>
      runPostInstallActionsWithRetry(deps as never, [], FOLDER, () =>
        Promise.resolve('cancel')
      )
  })),
  run('retry-loop-rounds', WINDOWS, (platform) => ({
    entry: 'runPostInstallActionsWithRetry',
    input: {
      platform,
      actions: [A, B, C],
      answers: ['retry', 'retry', 'cancel'],
      note: 'each round runs only what still failed; the loop asks after every round'
    },
    ...programs({
      'a.exe': [powershellExit(5)],
      'b.exe': [powershellExit(5), powershellExit(0)],
      'c.exe': [powershellExit(0)]
    }),
    drive: ({ deps }) => {
      const answers: Array<'retry' | 'keep' | 'cancel'> = [
        'retry',
        'retry',
        'cancel'
      ]
      return runPostInstallActionsWithRetry(
        deps as never,
        [A, B, C],
        FOLDER,
        () => Promise.resolve(answers.shift() ?? 'cancel')
      )
    }
  })),

  // --- askNileSetupRetry ---------------------------------------------------------------------
  askCase('ask-retry-yes', 0, 'Try again'),
  askCase('ask-retry-no', 1, 'Install anyway'),
  askCase('ask-retry-closed', 2, 'Cancel, the safe dismissal'),
  askCase('ask-retry-unknown-button', 7, 'a response past the buttons'),
  askCase(
    'ask-retry-rejects',
    { rejects: 'transport closed' },
    'a failed dialog'
  ),
  run('ask-retry-no-dialogs', ALL, (platform) => ({
    entry: 'askNileSetupRetry',
    input: { platform, note: 'the deps hold no dialogs' },
    drive: () => askNileSetupRetry({} as never, 'Some Game')
  })),

  // --- the pure functions, over every vector of the two unit-test files -----------------------
  run('pure-args', ALL, (platform) => ({
    entry: 'postInstallPowerShellArgs',
    input: { platform, vectors: ARGS_VECTORS.map((vector) => vector.id) },
    drive: () => ARGS_VECTORS.map(argsRow)
  })),
  run('pure-parse-result', ALL, (platform) => ({
    entry: 'parsePostInstallResult',
    input: {
      platform,
      markers: { exit: EXIT, none: NONE },
      vectors: PARSE_VECTORS.map((vector) => vector.id)
    },
    drive: () =>
      PARSE_VECTORS.map((vector) => ({
        ...vector,
        parsed: parsePostInstallResult(vector)
      }))
  })),
  run('pure-action-worked', ALL, (platform) => ({
    entry: 'postInstallActionWorked',
    input: {
      platform,
      defaultValidReturns: [...DEFAULT_VALID_RETURNS],
      vectors: WORKED_VECTORS.map((vector) => vector.id)
    },
    drive: () =>
      WORKED_VECTORS.map((vector) => ({
        ...vector,
        worked: postInstallActionWorked(vector.result, vector.validReturns)
      }))
  }))
]

const ENTRIES = CASES.flatMap((entry) =>
  entry.platforms.map((platform) => {
    const c = entry.build(platform)
    return { caseId: `${c.name}--${platform}`, c, platform }
  })
)
const caseIds = ENTRIES.map((entry) => entry.caseId)

describe('golden/setup', () => {
  it.each(ENTRIES.map((entry) => [entry.caseId, entry] as const))(
    '%s',
    async (caseId, { c, platform }) => {
      await recordInstallCase(FAMILY, caseId, c, platform, takeLog)
    }
  )

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, SETUP_FLOOR)
    assertManifest(FAMILY, caseIds, SETUP_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, SETUP_FLOOR)
  })

  it('the pure vectors keep their names unique', () => {
    for (const vectors of [ARGS_VECTORS, PARSE_VECTORS, WORKED_VECTORS]) {
      const ids = vectors.map((vector) => vector.id)
      expect(new Set(ids).size).toBe(ids.length)
    }
    expect(ARGS_VECTORS.length).toBeGreaterThanOrEqual(30)
  })
})
