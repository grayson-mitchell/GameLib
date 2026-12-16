/**
 * The nile lifecycle oracle (92.2-20, D-12, D-13, D-15, D-18): what the deployed TypeScript does when an Amazon game is
 * uninstalled, imported, moved or force-uninstalled, recorded as `golden/lifecycle/<case>.json` in the `gamelib-nile`
 * fixtures. 92.2-20 replays the goldens against the Rust nile `game` ops.
 *
 * Every case drives the real `NileGame` the library manager hands the download manager (`getGame(app).uninstall()`,
 * `.importGame(folder)`, `.moveInstall(path)`, `.forceUninstall()`) over the real `NileLibraryManager.runRunnerCommand`,
 * the real `createRunnerAdapter` and the real `createRunnerStreams` on the scripted transport of
 * `nileOracle/scriptedRunner.ts` and the recording seams of `./installRig.ts`. No module is mocked, nothing is spawned
 * (a move's `rsync`, `mv`, `rm` and `robocopy` are scripted `spawnAsync` answers, its `rsync --version` a scripted
 * `runner.run`) and the case's HOME is a fresh `createFakeHomeProfile()` (D-18).
 *
 * The replies are the real 92.2-06 transcripts (`uninstall`, `import`), the macOS capture on darwin and its synthetic twin
 * on linux and win32 (CRLF on win32). A reply typed in this file is labelled `synthetic:`. The moves' rsync and robocopy
 * output is typed here and labelled synthetic: no real transfer was captured.
 *
 * **Post-steps.** `uninstall` and `importGame` run steps that are not nile's: `removeShortcuts`, `removeNonSteamGame` and
 * `addShortcuts`. Each case records them by name in `postSteps` (T-92.2-46), so 92.3's shim, which runs them after the Rust
 * op answers, cannot drop one unseen.
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  listTranscriptIds,
  syncManifest,
  type FragmentMode,
  type NileOracleProfile,
  type OraclePlatform,
  type Transcript
} from 'backend/testUtils/nileOracle/harness'
import type { NileRunnerStep } from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  INSTALL_APP,
  INSTALL_TITLE,
  recordInstallCase,
  type InstallCase,
  type ProbeAnswer,
  type SpawnAnswer
} from './installRig'
import {
  installLogRecorder,
  installedRecord,
  installPathOf,
  libraryEntry,
  runnerWrites,
  transcriptFor,
  type CaseSeed
} from './libraryRig'

const FAMILY = 'lifecycle'
/** The count of goldens this file records (cases x platforms); lowering the committed MANIFEST alone cannot weaken the guard. */
const LIFECYCLE_FLOOR = 34

const ALL: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']
const UNIX: readonly OraclePlatform[] = ['darwin', 'linux']
const WINDOWS: readonly OraclePlatform[] = ['win32']

/**
 * The 92.2-06 lifecycle transcript this family owns (`parsers.oracle.test.ts` names it as owned by the uninstall port),
 * with its `--linux` and `--win32` twin. Every id is fed by a case below; the check at the end of the file proves it.
 */
const OWNED_TRANSCRIPTS = ['uninstall'] as const

/** A transcript `golden/install` owns (92.2-09) that `import-done` replays too: fed here, never claimed here. */
const SHARED_TRANSCRIPTS = ['import'] as const

const takeLog = installLogRecorder()

// ---------------------------------------------------------------------------------------------
// Seeds and steps
// ---------------------------------------------------------------------------------------------

const GAME_FOLDER = installPathOf(INSTALL_TITLE)
const INSTALLED = installedRecord(INSTALL_APP, GAME_FOLDER, '1.0.0', 3268445776)
const ENTRY = libraryEntry(INSTALL_APP, INSTALL_TITLE)

/** The game is owned and not installed. */
const OWNED: CaseSeed = { warm: { config: { 'library.json': [ENTRY] } } }

/** The game is owned and installed. */
const INSTALLED_SEED: CaseSeed = {
  warm: { config: { 'library.json': [ENTRY], 'installed.json': [INSTALLED] } }
}

/** What nile does when an uninstall ends: its `installed.json` no longer lists the game. */
const uninstalling = (profile: NileOracleProfile): (() => boolean) =>
  runnerWrites(profile, { 'installed.json': [] })

/** What nile does when an import ends: its `installed.json` lists the game. */
const importing = (profile: NileOracleProfile): (() => boolean) =>
  runnerWrites(profile, { 'installed.json': [INSTALLED] })

/** A step that answers a committed transcript (the platform's twin), cut as `fragment` says. */
function realStep(
  platform: OraclePlatform,
  base: string,
  command: string,
  options: { fragment?: FragmentMode; onMatch?: () => boolean } = {}
): NileRunnerStep {
  const id = transcriptFor(base, platform)
  return {
    label: id,
    transcript: id,
    ...(options.fragment ? { fragment: options.fragment } : {}),
    ...(platform === 'win32' ? { crlf: true } : {}),
    match: (parts) => parts[0] === command && (options.onMatch?.() ?? true)
  }
}

/** A transcript built in this file, labelled synthetic where it is used. */
function syntheticTranscript(
  id: string,
  chunks: ReadonlyArray<readonly ['stdout' | 'stderr', string]>,
  exit: Transcript['meta']['exit']
): Transcript {
  const list = chunks.map(([pipe, text]) => ({ pipe, delayMs: 0, text }))
  return {
    caseId: id,
    chunks: list,
    meta: { exit },
    text: list.map((chunk) => chunk.text).join('')
  }
}

function syntheticStep(
  platform: OraclePlatform,
  label: string,
  command: string,
  transcript: Transcript,
  onMatch?: () => boolean
): NileRunnerStep {
  return {
    label: `synthetic: ${label}`,
    transcript,
    ...(platform === 'win32' ? { crlf: true } : {}),
    match: (parts) => parts[0] === command && (onMatch?.() ?? true)
  }
}

const abortedStep = (command: string): NileRunnerStep => ({
  label: 'synthetic: the run was aborted under the app name',
  match: (parts) => parts[0] === command,
  reply: { stdout: '', stderr: '', abort: true }
})

const EXIT_OK = { code: 0, signal: null }
const EXIT_1 = { code: 1, signal: null }

const importFolder = (profile: NileOracleProfile): string =>
  join(profile.home, 'Games', INSTALL_TITLE)

// ---------------------------------------------------------------------------------------------
// The move's seams
// ---------------------------------------------------------------------------------------------

/** The chunks GNU rsync prints with `--info=name,progress` and `--no-human-readable`: a name, then progress lines. */
const GNU_PROGRESS = [
  'data/pak0.bin\n',
  '     12582912  25%   10.50MB/s    0:00:03 (xfr#1, to-chk=2/4)\n',
  'data/pak1.bin\n     25165824 100%   11.00MB/s    0:00:00 (xfr#2, to-chk=1/4)\n'
] as const
/** The chunks openrsync prints with `--progress`: the same line shape. */
const OPEN_PROGRESS = [
  'data/pak0.bin\n',
  '     12582912  50%   10.50MB/s    0:00:01\n',
  'data/pak1.bin\n     25165824 100%   11.00MB/s    0:00:00\n'
] as const
/** Robocopy's percent and file name arrive in separate chunks. */
const ROBOCOPY_PROGRESS = [
  '\t    New File  \t\t 12.0 m\t',
  'C:\\Games\\Oracle\\data\\pak0.bin',
  '\n  0.0%\r  25%\r  100%\r',
  'C:\\Games\\Oracle\\data\\pak1.bin'
] as const

const GNU_VERSION = 'rsync  version 3.2.7  protocol version 31\n'
const OPENRSYNC_VERSION =
  'openrsync: protocol version 29\nrsync version 2.6.9 compatible\n'

/** What one scripted spawn answers, by the command it is for. */
interface SpawnStep {
  command: string
  answer: SpawnAnswer
}

/**
 * A `spawnAsync` script: the spawns a move makes, in order. A spawn the script does not expect rejects by name, so a
 * missing step is never a silent answer.
 */
function spawnScript(steps: readonly SpawnStep[]): InstallCase['spawn'] {
  const left = [...steps]
  return (call) => {
    const next = left.shift()
    if (next === undefined || next.command !== call.command) {
      return {
        rejects: `unscripted spawn: ${call.command} (expected ${next?.command ?? 'none'})`
      }
    }
    return next.answer
  }
}

const reply = (
  code: number | null,
  options: { stderr?: string; chunks?: readonly string[] } = {}
): SpawnAnswer => ({
  code,
  stdout: (options.chunks ?? []).join(''),
  stderr: options.stderr ?? '',
  ...(options.chunks ? { chunks: options.chunks } : {})
})

const probeReply =
  (answer: ProbeAnswer): InstallCase['probe'] =>
  () =>
    answer

const newBase = (profile: NileOracleProfile): string =>
  join(profile.home, 'Moved')

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

interface LifecycleCase {
  platforms: readonly OraclePlatform[]
  /** Builds the case for a platform (the transcript is the platform's twin). */
  build: (platform: OraclePlatform) => InstallCase
}

const uninstallCase = (
  name: string,
  build: (platform: OraclePlatform) => Partial<InstallCase>
): LifecycleCase => ({
  platforms: ALL,
  build: (platform) => ({
    name,
    entry: 'NileGame.uninstall',
    input: { platform },
    seed: INSTALLED_SEED,
    postSteps: true,
    script: () => [],
    drive: ({ game }) => game.uninstall(),
    ...build(platform)
  })
})

const importCase = (
  name: string,
  build: (platform: OraclePlatform) => Partial<InstallCase>
): LifecycleCase => ({
  platforms: ALL,
  build: (platform) => ({
    name,
    entry: 'NileGame.importGame',
    input: { platform },
    seed: OWNED,
    postSteps: true,
    script: () => [],
    drive: ({ game, profile }) => game.importGame(importFolder(profile)),
    ...build(platform)
  })
})

/** What a move is scripted with: the `rsync --version` answer (a Windows move has none) and each spawn, in order. */
interface MoveScript {
  note: string
  probe?: ProbeAnswer
  spawns?: readonly SpawnStep[]
}

/**
 * A move: the game is installed, and `moveInstall` is given a folder under HOME. The probe and spawn answers are part of the
 * golden's `input`, so the Rust replay scripts the mover from the recording and not from a copy typed twice.
 */
const moveCase = (
  name: string,
  platforms: readonly OraclePlatform[],
  script: MoveScript
): LifecycleCase => ({
  platforms,
  build: (platform) => ({
    name,
    entry: 'NileGame.moveInstall',
    input: {
      platform,
      note: script.note,
      probeScript: script.probe === undefined ? [] : [script.probe],
      spawnScript: script.spawns ?? []
    },
    seed: INSTALLED_SEED,
    postSteps: true,
    ...(script.probe === undefined ? {} : { probe: probeReply(script.probe) }),
    ...(script.spawns === undefined
      ? {}
      : { spawn: spawnScript(script.spawns) }),
    drive: ({ game, profile }) => game.moveInstall(newBase(profile))
  })
})

const CASES: LifecycleCase[] = [
  // --- uninstall ---------------------------------------------------------------------------
  uninstallCase('uninstall-done', (platform) => ({
    input: { platform, note: 'the real 92.2-06 uninstall transcript' },
    feeds: ['uninstall'],
    script: (profile) => [
      realStep(platform, 'uninstall', 'uninstall', {
        onMatch: uninstalling(profile)
      })
    ]
  })),
  uninstallCase('uninstall-error', (platform) => ({
    input: { platform, note: 'nile exits 1: the install state is not changed' },
    script: () => [
      syntheticStep(
        platform,
        'nile prints an ERROR line and exits 1',
        'uninstall',
        syntheticTranscript(
          'synthetic-uninstall-error',
          [['stderr', 'ERROR [UNINSTALL]:\t Could not remove the game\n']],
          EXIT_1
        )
      )
    ]
  })),
  uninstallCase('uninstall-aborted', () => ({
    input: { note: 'aborted: no post-step and no install state change' },
    script: () => [abortedStep('uninstall')]
  })),

  // --- import ------------------------------------------------------------------------------
  importCase('import-done', (platform) => ({
    input: { platform, note: 'the real 92.2-06 import transcript' },
    feeds: ['import'],
    script: (profile) => [
      realStep(platform, 'import', 'import', { onMatch: importing(profile) })
    ]
  })),
  importCase('import-error', (platform) => ({
    input: {
      platform,
      note: 'nile prints an ERROR [IMPORT] line and exits 0: the TypeScript reads the line'
    },
    script: () => [
      syntheticStep(
        platform,
        'nile prints an ERROR [IMPORT] line and exits 0',
        'import',
        syntheticTranscript(
          'synthetic-lifecycle-import-error',
          [['stderr', 'ERROR [IMPORT]:\t Game not found in the folder\n']],
          EXIT_OK
        )
      )
    ]
  })),
  importCase('import-aborted', () => ({
    input: { note: 'aborted: no post-step and no install state change' },
    script: () => [abortedStep('import')]
  })),

  // --- force uninstall ---------------------------------------------------------------------
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'force-uninstall',
      entry: 'NileGame.forceUninstall',
      input: {
        platform,
        note: 'drops the game from nile installed.json; nile is never run'
      },
      seed: INSTALLED_SEED,
      postSteps: true,
      drive: ({ game }) => game.forceUninstall()
    })
  },

  // --- move: rsync (or mv), then the old folder's rm -rf ------------------------------------
  moveCase('move-unix', UNIX, {
    note: 'GNU rsync moves and then rm -rf removes the old folder',
    probe: { code: 0, stdout: GNU_VERSION },
    spawns: [
      { command: 'rsync', answer: reply(0, { chunks: GNU_PROGRESS }) },
      { command: 'rm', answer: reply(0) }
    ]
  }),
  moveCase('move-unix-openrsync', ['darwin'], {
    note: 'openrsync (macOS 15) moves with its own flags',
    probe: { code: 0, stdout: OPENRSYNC_VERSION },
    spawns: [
      { command: 'rsync', answer: reply(0, { chunks: OPEN_PROGRESS }) },
      { command: 'rm', answer: reply(0) }
    ]
  }),
  moveCase('move-unix-mv', UNIX, {
    note: 'rsync is not there: mv -f moves the folder',
    probe: { code: 127, stderr: 'rsync: command not found\n' },
    spawns: [{ command: 'mv', answer: reply(0) }]
  }),
  moveCase('move-refused', UNIX, {
    note: 'rsync works and the old folder cannot be removed (rm -rf exits 1): the TypeScript ignores it and answers done. Rust asks gamelib-safety, which refuses; the move is done either way',
    probe: { code: 0, stdout: GNU_VERSION },
    spawns: [
      { command: 'rsync', answer: reply(0, { chunks: GNU_PROGRESS }) },
      { command: 'rm', answer: reply(1, { stderr: 'rm: Permission denied\n' }) }
    ]
  }),
  moveCase('move-error', UNIX, {
    note: 'rsync exits 23 (a partial transfer): an error, the old folder stays and nothing is recorded',
    probe: { code: 0, stdout: GNU_VERSION },
    spawns: [
      {
        command: 'rsync',
        answer: reply(23, {
          stderr:
            'rsync error: some files/attrs were not transferred (code 23)\n'
        })
      }
    ]
  }),
  moveCase('move-windows', WINDOWS, {
    note: 'robocopy exits 1 (files copied)',
    spawns: [
      { command: 'robocopy', answer: reply(1, { chunks: ROBOCOPY_PROGRESS }) }
    ]
  }),
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'move-no-install-path',
      entry: 'NileGame.moveInstall',
      input: { platform, note: 'the game is not installed: nothing runs' },
      seed: OWNED,
      postSteps: true,
      drive: ({ game, profile }) => game.moveInstall(newBase(profile))
    })
  }
]

const ENTRIES = CASES.flatMap((entry) =>
  entry.platforms.map((platform) => {
    const c = entry.build(platform)
    return { caseId: `${c.name}--${platform}`, c, platform }
  })
)
const caseIds = ENTRIES.map((entry) => entry.caseId)

describe('golden/lifecycle', () => {
  it.each(ENTRIES.map((entry) => [entry.caseId, entry] as const))(
    '%s',
    async (caseId, { c, platform }) => {
      await recordInstallCase(FAMILY, caseId, c, platform, takeLog)
    }
  )

  it('feeds the uninstall transcript this family owns, its twins included', () => {
    const fed = new Set(
      ENTRIES.flatMap(({ c, platform }) =>
        (c.feeds ?? []).map((base) => transcriptFor(base, platform))
      )
    )
    const owned = OWNED_TRANSCRIPTS.flatMap((base) =>
      ALL.map((platform) => transcriptFor(base, platform))
    )
    expect(owned.filter((id) => !fed.has(id))).toEqual([])
    const committed = new Set(listTranscriptIds())
    expect(owned.filter((id) => !committed.has(id))).toEqual([])
    // A case that feeds a transcript this family does not own would hide a missing claim.
    const claimed = new Set<string>([
      ...OWNED_TRANSCRIPTS,
      ...SHARED_TRANSCRIPTS
    ])
    expect(
      ENTRIES.flatMap(({ c }) => c.feeds ?? []).filter((id) => !claimed.has(id))
    ).toEqual([])
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, LIFECYCLE_FLOOR)
    assertManifest(FAMILY, caseIds, LIFECYCLE_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, LIFECYCLE_FLOOR)
  })
})
