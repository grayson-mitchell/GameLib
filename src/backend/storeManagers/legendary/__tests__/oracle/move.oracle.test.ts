/**
 * The legendary move-install oracle (91-09, D-13): `LegendaryGame.moveInstall` over `moveOnUnix` and `moveOnWindows`
 * (`backend/utils`) recorded from the TypeScript with a scripted `runner.run` (the `rsync --version` probe) and a
 * scripted `spawnAsync` (`rsync`, `mv`, `rm`, `robocopy`), then `changeGameInstallPath`'s `move --skip-move` call
 * through the scripted legendary runner of 91-06. The Rust op of 91-16 is held to the spawn argv, the `moving`
 * progress messages, the logs, the install path change and the result recorded here.
 *
 * Every case is a golden `move/<case>.json`: the rig's record (`calls` with their results, `runnerCalls`,
 * `spawnCalls` as argv vectors, `processCalls`, `storeWrites`, `frontend`, `logs`, `state`) plus `input` (what answered
 * each probe and spawn, with the synthetic output the progress parser was fed) and `meta`. Nothing runs: no rsync,
 * mv, rm or robocopy is spawned, the harness answers every call (D-18).
 *
 * The rsync and robocopy progress output is written in this file and labelled `synthetic`: no real transfer was
 * captured (the parser's own comments say openrsync's `--progress` is byte compatible with GNU's progress lines;
 * that stays owed to a live run). The `rm -rf` of the old install folder is a destructive step; every case that
 * records one says in `meta.notes` that 91-16 replays it under the D-30 delta (a Rust-side removal with its own
 * guard, not a spawned `rm`).
 *
 * A recorded answer that looks wrong is kept as recorded (D-15, D-20); the SUMMARY lists those: the robocopy exit
 * code is read inverted, `/MIR` purges the destination, `moveInstall` logs its first line with the GOG prefix, and
 * `changeGameInstallPath` runs after the files have moved whatever it answers.
 * `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes goldens and seeds; the default compares.
 */
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  loadTranscript,
  syncManifest,
  syncSeeds,
  writeOrCheckSeed,
  writeOrCompareGolden,
  type Transcript
} from 'backend/testUtils/legendaryOracle/harness'
import {
  installedEntry,
  installedFile,
  metadataFile,
  withLibraryRig
} from 'backend/testUtils/legendaryOracle/libraryRig'
import type {
  ProcessRunStep,
  SpawnScriptStep
} from 'backend/testUtils/legendaryOracle/scriptedRunner'
import {
  injectPlatform,
  withInjected
} from 'backend/testUtils/launchOracle/probes'
import type { OraclePlatform } from 'backend/testUtils/engineWineOracle/harness'

const SLICE = 'move'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const MOVE_FLOOR = 18

/** The capture title of 91-03 and 91-04. */
const APP = 'a65a0afe57db4cd1ae1d3f38e5c536a2'
const TITLE = 'Our Free World Demo'

type Json = Record<string, unknown>
type Seed = Record<string, string>

// ---------------------------------------------------------------------------------------------
// Seeds (synthetic config trees, D-03)
// ---------------------------------------------------------------------------------------------

const metadata: Seed = {
  [`metadata/${APP}.json`]: metadataFile(APP, TITLE, {
    releaseInfo: [
      { appId: APP, id: `${APP}-release-id`, platform: ['Windows', 'Mac'] }
    ]
  })
}
const SEEDS: Record<string, Seed> = {
  /** Not installed: the game has no install path. */
  game: metadata,
  /** Installed under `/Games/Oracle/<app>`; the folder name the move appends is the app name. */
  'game-installed': {
    ...metadata,
    'installed.json': installedFile([installedEntry(APP, TITLE)])
  }
}
const OLD_PATH = `/Games/Oracle/${APP}`

// ---------------------------------------------------------------------------------------------
// Scripts
// ---------------------------------------------------------------------------------------------

type Exit = { code: number | null; signal: string | null }
const EXIT_OK: Exit = { code: 0, signal: null }
const EXIT_1: Exit = { code: 1, signal: null }

/** A transcript written in the test: invented output, labelled synthetic. */
const invented = (
  caseId: string,
  exit: Exit,
  ...chunks: Array<['stdout' | 'stderr', string]>
): Transcript => ({
  caseId,
  chunks: chunks.map(([pipe, text]) => ({ pipe, delayMs: 0, text })),
  meta: { source: 'synthetic', exit },
  text: chunks.map(([, text]) => text).join('')
})

/**
 * The runner step that answers `move --skip-move`. Its transcript is the real capture of 91-04, unless a case
 * scripts a failing one.
 */
const skipMove = (transcript: string | Transcript = 'move-skip-move') => ({
  sub: 'move',
  match: (parts: readonly string[]) => parts[0] === 'move',
  transcript
})
type SkipMove = ReturnType<typeof skipMove>

/** The chunks GNU rsync prints with `--info=name,progress` and `--no-human-readable`: a name, then progress lines. */
const GNU_PROGRESS = invented(
  'rsync-gnu-progress',
  EXIT_OK,
  ['stdout', 'data/pak0.bin\n'],
  ['stdout', '     12582912  25%   10.50MB/s    0:00:03 (xfr#1, to-chk=2/4)\n'],
  [
    'stdout',
    'data/pak1.bin\n     25165824 100%   11.00MB/s    0:00:00 (xfr#2, to-chk=1/4)\n'
  ]
)
/** The chunks openrsync prints with `--progress`: the same line shape (the parser relies on that, unverified). */
const OPEN_PROGRESS = invented(
  'rsync-openrsync-progress',
  EXIT_OK,
  ['stdout', 'data/pak0.bin\n'],
  ['stdout', '     12582912  50%   10.50MB/s    0:00:01\n'],
  ['stdout', 'data/pak1.bin\n     25165824 100%   11.00MB/s    0:00:00\n']
)
/** Robocopy's percent and file name arrive in separate chunks. */
const ROBOCOPY_PROGRESS = (exit: Exit) =>
  invented(
    `robocopy-progress-exit-${exit.code}`,
    exit,
    ['stdout', '\t    New File  \t\t 12.0 m\t'],
    ['stdout', 'C:\\Games\\Oracle\\data\\pak0.bin'],
    ['stdout', '\n  0.0%\r  25%\r  100%\r'],
    ['stdout', 'C:\\Games\\Oracle\\data\\pak1.bin']
  )

const GNU_VERSION = 'rsync  version 3.2.7  protocol version 31\n'
const OPENRSYNC_VERSION =
  'openrsync: protocol version 29\nrsync version 2.6.9 compatible\n'
const probe = (result: NonNullable<ProcessRunStep['result']>) => [
  { command: 'rsync', argv: ['--version'], result } satisfies ProcessRunStep
]

const rsyncStep = (transcript: Transcript): SpawnScriptStep => ({
  command: 'rsync',
  match: (_command, argv) => argv[0] === '--archive',
  transcript
})
const mvStep = (
  result: NonNullable<SpawnScriptStep['result']>
): SpawnScriptStep => ({
  command: 'mv',
  match: (_command, argv) => argv[0] === '-f' && argv[1] === OLD_PATH,
  result
})
const removeStep = (code: number): SpawnScriptStep => ({
  command: 'rm',
  argv: ['-rf', OLD_PATH],
  result: { code }
})

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface MoveCase {
  id: string
  /** `mac`, `linux` or `windows`: which platform the move runs as (`windows` picks robocopy). */
  platform: OraclePlatform
  seed: string
  script?: readonly SkipMove[]
  processRunner?: readonly ProcessRunStep[]
  spawn?: readonly SpawnScriptStep[]
  /** Notes recorded in the golden's `meta`. */
  notes?: readonly string[]
}

const RM_NOTE =
  'the rm -rf of the old install folder: 91-16 replays it under the D-30 delta (a guarded removal in Rust, not a spawned rm)'

/** `moveOnUnix` with a given probe, rsync answer and the `rm`. */
const unixMove = (
  id: string,
  options: Omit<MoveCase, 'id' | 'platform' | 'seed'> &
    Partial<Pick<MoveCase, 'platform' | 'seed'>>
): MoveCase => ({
  id: `move--${options.platform ?? 'mac'}--${id}`,
  platform: 'mac',
  seed: 'game-installed',
  ...options
})
const windowsMove = (
  id: string,
  options: Omit<MoveCase, 'id' | 'platform' | 'seed'> &
    Partial<Pick<MoveCase, 'seed'>>
): MoveCase => ({
  id: `move--windows--${id}`,
  platform: 'windows',
  seed: 'game-installed',
  ...options
})

const CASES: readonly MoveCase[] = [
  // --- unix: rsync, mv, rm -------------------------------------------------------------------
  unixMove('no-install-path-is-an-error', { seed: 'game' }),
  unixMove('gnu-rsync-moves-and-removes-the-old-folder', {
    script: [skipMove()],
    processRunner: probe({ code: 0, stdout: GNU_VERSION }),
    spawn: [rsyncStep(GNU_PROGRESS), removeStep(0)],
    notes: [RM_NOTE]
  }),
  unixMove('gnu-rsync-moves-and-removes-the-old-folder', {
    platform: 'linux',
    script: [skipMove()],
    processRunner: probe({ code: 0, stdout: GNU_VERSION }),
    spawn: [rsyncStep(GNU_PROGRESS), removeStep(0)],
    notes: [RM_NOTE]
  }),
  unixMove('openrsync-moves-with-its-own-flags', {
    script: [skipMove()],
    processRunner: probe({ code: 0, stdout: OPENRSYNC_VERSION }),
    spawn: [rsyncStep(OPEN_PROGRESS), removeStep(0)],
    notes: [RM_NOTE]
  }),
  unixMove('rsync-probe-failing-falls-back-to-mv', {
    script: [skipMove()],
    processRunner: probe({ code: 127, stderr: 'rsync: command not found\n' }),
    spawn: [mvStep({ code: 0 })]
  }),
  unixMove('rsync-probe-timing-out-falls-back-to-mv', {
    script: [skipMove()],
    processRunner: probe({ code: null, timedOut: true }),
    spawn: [mvStep({ code: 0 })]
  }),
  unixMove('rsync-probe-throwing-falls-back-to-mv', {
    script: [skipMove()],
    processRunner: [{ command: 'rsync', throws: 'spawn rsync ENOENT' }],
    spawn: [mvStep({ code: 0 })]
  }),
  unixMove('rsync-partial-transfer-is-an-error-and-keeps-the-old-folder', {
    processRunner: probe({ code: 0, stdout: GNU_VERSION }),
    spawn: [
      {
        command: 'rsync',
        match: (_command, argv) => argv[0] === '--archive',
        result: {
          code: 23,
          stderr:
            'rsync error: some files/attrs were not transferred (code 23)\n'
        }
      }
    ]
  }),
  unixMove('rsync-killed-by-a-signal-is-an-error-and-keeps-the-old-folder', {
    processRunner: probe({ code: 0, stdout: GNU_VERSION }),
    spawn: [
      {
        command: 'rsync',
        match: (_command, argv) => argv[0] === '--archive',
        result: { code: null, stderr: '' }
      }
    ]
  }),
  unixMove('mv-failing-is-an-error', {
    processRunner: probe({ code: 127 }),
    spawn: [
      mvStep({ code: 1, stderr: 'mv: rename failed: Permission denied\n' })
    ]
  }),
  unixMove('rm-failing-after-a-good-rsync-is-ignored', {
    script: [skipMove()],
    processRunner: probe({ code: 0, stdout: GNU_VERSION }),
    spawn: [rsyncStep(GNU_PROGRESS), removeStep(1)],
    notes: [RM_NOTE]
  }),
  unixMove('skip-move-failing-is-logged-and-the-move-is-done', {
    script: [
      skipMove(
        invented('move-skip-move-exit-1', EXIT_1, [
          'stderr',
          '[cli] ERROR: could not rewrite the metadata\n'
        ])
      )
    ],
    processRunner: probe({ code: 0, stdout: GNU_VERSION }),
    spawn: [rsyncStep(GNU_PROGRESS), removeStep(0)],
    notes: [RM_NOTE]
  }),

  // --- windows: robocopy ---------------------------------------------------------------------
  windowsMove('no-install-path-is-an-error', { seed: 'game' }),
  windowsMove('robocopy-code-1-logs-finished-moving', {
    script: [skipMove()],
    spawn: [robocopyStep(ROBOCOPY_PROGRESS({ code: 1, signal: null }))]
  }),
  windowsMove('robocopy-code-0-logs-the-stderr-as-an-error-and-is-done', {
    script: [skipMove()],
    spawn: [robocopyStep(ROBOCOPY_PROGRESS(EXIT_OK))]
  }),
  windowsMove('robocopy-code-8-is-still-done', {
    script: [skipMove()],
    spawn: [
      {
        command: 'robocopy',
        match: (_command, argv) => argv.includes('/MOVE'),
        result: { code: 8, stderr: 'ERROR 5 (0x00000005) Access is denied.\n' }
      }
    ]
  }),
  windowsMove('robocopy-chunk-without-a-percent-or-a-file-name', {
    script: [skipMove()],
    spawn: [
      robocopyStep(
        invented(
          'robocopy-bare-chunk',
          { code: 1, signal: null },
          ['stdout', '\n'],
          ['stdout', '  50%\r']
        )
      )
    ]
  }),
  windowsMove('skip-move-failing-is-logged-and-the-move-is-done', {
    script: [
      skipMove(
        invented('move-skip-move-exit-1', EXIT_1, [
          'stderr',
          '[cli] ERROR: could not rewrite the metadata\n'
        ])
      )
    ],
    spawn: [robocopyStep(ROBOCOPY_PROGRESS({ code: 1, signal: null }))]
  })
]

function robocopyStep(transcript: Transcript): SpawnScriptStep {
  return {
    command: 'robocopy',
    match: (_command, argv) => argv.includes('/MOVE'),
    transcript
  }
}

// ---------------------------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------------------------

const describeSpawn = (step: SpawnScriptStep): Json => ({
  command: step.command,
  argv: step.argv,
  result: step.result,
  transcript:
    step.transcript === undefined || typeof step.transcript === 'string'
      ? step.transcript
      : {
          caseId: step.transcript.caseId,
          source: step.transcript.meta.source,
          exit: step.transcript.meta.exit,
          chunks: step.transcript.chunks.map(({ pipe, text }) => ({
            pipe,
            text
          }))
        }
})

const describeStepScript = (step: SkipMove): Json => ({
  subcommand: step.sub,
  transcript:
    typeof step.transcript === 'string'
      ? step.transcript
      : {
          caseId: step.transcript.caseId,
          source: step.transcript.meta.source,
          exit: step.transcript.meta.exit,
          chunks: step.transcript.chunks.map(({ pipe, text }) => ({
            pipe,
            text
          }))
        }
})

const runCase = async (c: MoveCase): Promise<void> => {
  const seedDir = writeOrCheckSeed(SLICE, c.seed, SEEDS[c.seed] ?? {})
  await withLibraryRig(
    {
      seedDir,
      epicOffline: false,
      script: c.script ?? [],
      processRunner: c.processRunner ?? [],
      spawn: c.spawn ?? []
    },
    async (rig) => {
      await rig.boot()
      const newBase = join(rig.profile.home, 'Moved')
      await withInjected([injectPlatform(c.platform)], async () => {
        await rig.call(
          rig.profile.normalise(`moveInstall(${JSON.stringify(newBase)})`),
          () => rig.manager.getGame(APP).moveInstall(newBase)
        )
      })
      rig.runner?.expectAllConsumed()
      writeOrCompareGolden(SLICE, c.id, {
        case: c.id,
        flow: 'moveInstall',
        seed: c.seed,
        platform: c.platform,
        input: {
          oldInstallPath: OLD_PATH,
          processScript: (c.processRunner ?? []).map(
            ({ command, argv, result, throws }) => ({
              command,
              argv,
              result,
              throws
            })
          ),
          spawnScript: (c.spawn ?? []).map(describeSpawn),
          runnerScript: (c.script ?? []).map(describeStepScript)
        },
        meta: { notes: c.notes ?? [] },
        ...rig.record()
      })
    }
  )
}

describe('legendary move-install oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await runCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, MOVE_FLOOR)
    syncSeeds(
      SLICE,
      CASES.map((c) => c.seed)
    )
    assertManifest(SLICE, ids, MOVE_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, MOVE_FLOOR)
  })

  it('every case runs over a seed this file builds, and every seed has a case', () => {
    for (const c of CASES) expect(SEEDS[c.seed]).toBeDefined()
    expect(
      Object.keys(SEEDS).filter((id) => !CASES.some((c) => c.seed === id))
    ).toEqual([])
  })

  it('every transcript a case scripts is committed and says whether it is real', () => {
    const names = new Set<string>()
    for (const c of CASES) {
      for (const s of c.script ?? []) {
        if (typeof s.transcript === 'string') names.add(s.transcript)
      }
    }
    expect(names.size).toBeGreaterThan(0)
    for (const name of names) {
      expect(['real', 'synthetic']).toContain(loadTranscript(name).meta.source)
    }
  })

  it('every case that records an rm -rf says so in its meta', () => {
    for (const c of CASES) {
      const removes = (c.spawn ?? []).some((s) => s.command === 'rm')
      expect(c.notes?.includes(RM_NOTE) ?? false).toBe(removes)
    }
  })
})
