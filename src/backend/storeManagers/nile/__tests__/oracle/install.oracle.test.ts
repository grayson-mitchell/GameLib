/**
 * The nile install oracle (92.2-09, D-12, D-13, D-15, D-18): what the deployed TypeScript does when the download manager
 * installs, updates and repairs an Amazon game, recorded as `golden/install/<case>.json` in the `gamelib-nile` fixtures.
 * 92.2-18 replays the goldens against the Rust nile install.
 *
 * Every case drives the real `NileGame` the library manager hands the download manager (`getGame(app).install(...)`), over
 * the real `NileLibraryManager.runRunnerCommand`, the real `createRunnerAdapter` and the real `createRunnerStreams` on the
 * scripted transport of `nileOracle/scriptedRunner.ts`, and the recording seams of `nileOracle/installRig.ts`. No module is
 * mocked, nothing is spawned and the case's HOME is a fresh `createFakeHomeProfile()` (D-18).
 *
 * The replies are the real 92.2-06 lifecycle transcripts (`install`, `install-interrupted`, `install-resumed`, `verify`,
 * `update`, `import`), the macOS capture on darwin and its synthetic twin on linux and win32 (CRLF on win32), cut as a pipe
 * could deliver them (`recorded`, `line`, `whole`, `split-mid-line`). A reply typed in this file is labelled
 * `synthetic:` and says which line of the TypeScript it stands in for. Progress is what the TypeScript derives from those
 * real PROGRESS lines, so the same transcript under every cut pins the parser's behaviour on a split line.
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import { join } from 'path'
import type { InstallArgs } from 'common/types'
import type { Game } from 'common/types/game_manager'
import {
  assertManifest,
  expectEmptyCasesToFail,
  loadTranscript,
  syncManifest,
  listTranscriptIds,
  type FragmentMode,
  type NileOracleProfile,
  type OraclePlatform,
  type Transcript
} from 'backend/testUtils/nileOracle/harness'
import type { NileRunnerStep } from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  INSTALL_APP,
  INSTALL_TITLE,
  powershellByCommand,
  powershellExit,
  recordInstallCase,
  type InstallCase
} from 'backend/testUtils/nileOracle/installRig'
import {
  installLogRecorder,
  installedRecord,
  installPathOf,
  libraryEntry,
  runnerWrites,
  transcriptFor,
  type CaseSeed
} from 'backend/testUtils/nileOracle/libraryRig'

const FAMILY = 'install'
/** The count of goldens this file records (cases x platforms); lowering the committed MANIFEST alone cannot weaken the guard. */
const INSTALL_FLOOR = 75

const ALL: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']
const MODES = [
  'line',
  'whole',
  'split-mid-line'
] as const satisfies readonly FragmentMode[]

/**
 * The lifecycle transcripts of 92.2-06 this family owns (`parsers.oracle.test.ts` names them as owned here), each with
 * its `--linux` and `--win32` twin. Every id is fed by a case below; the check at the end of the file proves it.
 */
const OWNED_TRANSCRIPTS = [
  'import',
  'install',
  'install-interrupted',
  'install-resumed',
  'update',
  'verify'
] as const

const takeLog = installLogRecorder()

// ---------------------------------------------------------------------------------------------
// Seeds and steps
// ---------------------------------------------------------------------------------------------

const GAME_FOLDER = installPathOf(INSTALL_TITLE)

/** The record nile writes into `installed.json` when an install finishes. */
const INSTALLED = installedRecord(INSTALL_APP, GAME_FOLDER, '1.0.0', 3268445776)

const ENTRY = libraryEntry(INSTALL_APP, INSTALL_TITLE)

/** The library the case starts with: the game is owned and not installed. */
const OWNED: CaseSeed = {
  warm: { config: { 'library.json': [ENTRY] } }
}

/** The game is owned and installed (an update, a repair). */
const INSTALLED_SEED: CaseSeed = {
  warm: {
    config: { 'library.json': [ENTRY], 'installed.json': [INSTALLED] }
  }
}

/** Owned, with a fuel.json in the game folder that lists these post-install programs. */
const withFuel = (
  postInstall: ReadonlyArray<Record<string, unknown>>
): CaseSeed => ({
  ...OWNED,
  home: {
    [`Games/${INSTALL_TITLE}/fuel.json`]: { PostInstall: postInstall }
  }
})

/** What a step does when nile exits: writes `installed.json` the way nile does at the end of an install. */
const finishing = (
  profile: NileOracleProfile,
  record: unknown = INSTALLED
): (() => boolean) => runnerWrites(profile, { 'installed.json': [record] })

/** A step that answers a committed transcript (the platform's twin), cut as `fragment` says. */
function realStep(
  platform: OraclePlatform,
  base: string,
  command: string,
  options: {
    fragment?: FragmentMode
    onMatch?: () => boolean
  } = {}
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

/**
 * The first `head` chunks and the last chunk of a real install capture: the shape of an install (found, size, a few
 * progress lines, download complete) in a golden that is not about progress.
 */
function shortInstall(platform: OraclePlatform, head = 6): Transcript {
  const real = loadTranscript(transcriptFor('install', platform))
  const chunks = [...real.chunks.slice(0, head), real.chunks.at(-1)!]
  return {
    ...real,
    caseId: `synthetic-short-install-${platform}`,
    chunks,
    text: chunks.map((chunk) => chunk.text).join('')
  }
}

/** The first `count` chunks of a real install capture, cut as an update would print them. */
function progressUpdate(platform: OraclePlatform, count = 40): Transcript {
  const real = loadTranscript(transcriptFor('install', platform))
  const chunks = [
    ...real.chunks.slice(0, count),
    {
      pipe: 'stderr' as const,
      delayMs: 0,
      text: 'INFO [CLI]:\t Download complete\n'
    }
  ]
  return {
    ...real,
    caseId: `synthetic-progress-update-${platform}`,
    chunks,
    text: chunks.map((chunk) => chunk.text).join('')
  }
}

/** A step that answers a transcript built in this file. */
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

const EXIT_OK = { code: 0, signal: null }
const EXIT_1 = { code: 1, signal: null }

const installArgs = (
  profile: NileOracleProfile,
  path = join(profile.home, 'Games')
): InstallArgs => ({
  path,
  platformToInstall: 'Windows',
  installDlcs: [],
  sdlList: []
})

/** The download manager's update call: `Game.update` with the fields it passes (nile reads none of them). */
const UPDATE_OVERWRITES = { unattended: false }

/** One post-install program of a fuel.json. */
const SETUP_PROGRAM = { Command: 'redist\\vc_redist.x64.exe', Args: ['/q'] }

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

interface InstallCaseOf {
  platforms: readonly OraclePlatform[]
  /** Builds the case for a platform (the transcript is the platform's twin). */
  build: (platform: OraclePlatform) => InstallCase
}

const realInstall = (
  name: string,
  fragment: FragmentMode | undefined
): InstallCaseOf => ({
  platforms: ALL,
  build: (platform) => ({
    name,
    entry: 'NileGame.install',
    input: { fragment: fragment ?? 'recorded', platform },
    seed: OWNED,
    feeds: ['install'],
    script: (profile) => [
      realStep(platform, 'install', 'install', {
        fragment,
        onMatch: finishing(profile)
      })
    ],
    drive: ({ game, profile }) => game.install(installArgs(profile))
  })
})

const CASES: InstallCaseOf[] = [
  // --- install: the real capture under every cut -------------------------------------------
  realInstall('install-real', undefined),
  ...MODES.map((mode) => realInstall(`install-real-${mode}`, mode)),

  // --- install: interrupted, then again (nile has no resume: the second run restarts from 0) --
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-interrupted',
      entry: 'NileGame.install',
      input: { platform },
      seed: OWNED,
      feeds: ['install-interrupted'],
      script: () => [realStep(platform, 'install-interrupted', 'install')],
      drive: ({ game, profile }) => game.install(installArgs(profile))
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-resumed',
      entry: 'NileGame.install (twice, on one manager)',
      input: {
        platform,
        note: 'the interrupted install, then the same install again; nile has no resume, so the second run restarts from 0'
      },
      seed: OWNED,
      feeds: ['install-interrupted', 'install-resumed'],
      script: (profile) => [
        realStep(platform, 'install-interrupted', 'install'),
        realStep(platform, 'install-resumed', 'install', {
          onMatch: finishing(profile)
        })
      ],
      drive: async ({ game, profile }) => {
        const first = await game.install(installArgs(profile))
        const second = await game.install(installArgs(profile))
        return { first, second }
      }
    })
  },

  // --- install: arguments, failure signals, abort -------------------------------------------
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-max-workers',
      entry: 'NileGame.install',
      input: { platform, maxWorkers: 4 },
      seed: OWNED,
      settings: { maxWorkers: 4 },
      script: (profile) => [
        syntheticStep(
          platform,
          'the first chunks and the last of the real install',
          'install',
          shortInstall(platform),
          finishing(profile)
        )
      ],
      drive: ({ game, profile }) => game.install(installArgs(profile))
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-error-line',
      entry: 'NileGame.install',
      input: {
        platform,
        quirk:
          'an ERROR line on stderr with exit 0 is not a failure signal for install(): only the exit status is'
      },
      seed: OWNED,
      script: (profile) => [
        syntheticStep(
          platform,
          'nile prints an ERROR line and exits 0 (the TypeScript reads only the exit status of an install)',
          'install',
          syntheticTranscript(
            'synthetic-install-error-line',
            [
              ['stderr', `INFO [CLI]:\t Found: ${INSTALL_TITLE}\n`],
              ['stderr', 'ERROR [DOWNLOAD]:\t Could not fetch a chunk\n']
            ],
            EXIT_OK
          ),
          finishing(profile)
        )
      ],
      drive: ({ game, profile }) => game.install(installArgs(profile))
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-exit-error',
      entry: 'NileGame.install',
      input: { platform },
      seed: OWNED,
      script: () => [
        syntheticStep(
          platform,
          'nile prints an ERROR line and exits 1',
          'install',
          syntheticTranscript(
            'synthetic-install-exit-error',
            [
              ['stderr', `INFO [CLI]:\t Found: ${INSTALL_TITLE}\n`],
              ['stderr', 'ERROR [DOWNLOAD]:\t Could not fetch a chunk\n']
            ],
            EXIT_1
          )
        )
      ],
      drive: ({ game, profile }) => game.install(installArgs(profile))
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-aborted',
      entry: 'NileGame.install, then NileGame.stop(false)',
      input: { platform, stopWine: false },
      seed: OWNED,
      script: () => [
        {
          label: 'synthetic: the run was aborted under the app name',
          match: (parts) => parts[0] === 'install',
          reply: { stdout: '', stderr: '', abort: true }
        }
      ],
      drive: async ({ game, profile }) => {
        const installed = await game.install(installArgs(profile))
        await game.stop(false)
        return installed
      }
    })
  },

  // --- install: the Windows setup, and what it does to the install -------------------------
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-setup-fails',
      entry: 'NileGame.install',
      input: {
        platform,
        postInstall: [SETUP_PROGRAM],
        note: 'setup runs inside install() on Windows only; a post-install program exits 5 and the player answers Cancel'
      },
      seed: withFuel([SETUP_PROGRAM]),
      spawn: powershellByCommand({
        [SETUP_PROGRAM.Command]: [powershellExit(5)]
      }),
      dialogAnswers: [2],
      script: (profile) => [
        syntheticStep(
          platform,
          'the first chunks and the last of the real install',
          'install',
          shortInstall(platform),
          finishing(profile)
        )
      ],
      drive: ({ game, profile }) => game.install(installArgs(profile))
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-setup-ok',
      entry: 'NileGame.install',
      input: {
        platform,
        postInstall: [SETUP_PROGRAM],
        note: 'the post-install program exits 0'
      },
      seed: withFuel([SETUP_PROGRAM]),
      spawn: powershellByCommand({
        [SETUP_PROGRAM.Command]: [powershellExit(0)]
      }),
      script: (profile) => [
        syntheticStep(
          platform,
          'the first chunks and the last of the real install',
          'install',
          shortInstall(platform),
          finishing(profile)
        )
      ],
      drive: ({ game, profile }) => game.install(installArgs(profile))
    })
  },

  // --- install: the end diagnostic (installEndDiagnostics) -----------------------------------
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-end-diagnostics',
      entry: 'NileGame.install',
      input: {
        platform,
        note: 'library says installed=true; the line carries the app name and the boolean, never the install path'
      },
      seed: OWNED,
      script: (profile) => [
        syntheticStep(
          platform,
          'the first chunks and the last of the real install',
          'install',
          shortInstall(platform),
          finishing(
            profile,
            installedRecord(
              INSTALL_APP,
              installPathOf('secret/install/place'),
              '1.0.0'
            )
          )
        )
      ],
      drive: ({ game, profile }) =>
        game.install(installArgs(profile, join(profile.home, 'secret')))
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-end-not-installed',
      entry: 'NileGame.install',
      input: {
        platform,
        note: 'nile wrote no installed.json record: the library does not hold the game as installed'
      },
      seed: OWNED,
      script: () => [
        syntheticStep(
          platform,
          'the first chunks and the last of the real install, with no installed.json written',
          'install',
          shortInstall(platform)
        )
      ],
      drive: ({ game, profile }) => game.install(installArgs(profile))
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'install-end-unknown-game',
      entry: 'NileGame.install',
      input: { platform, note: 'the library has no entry for the game' },
      script: (profile) => [
        syntheticStep(
          platform,
          'the first chunks and the last of the real install',
          'install',
          shortInstall(platform),
          finishing(profile)
        )
      ],
      drive: ({ game, profile }) => game.install(installArgs(profile))
    })
  },

  // --- update ------------------------------------------------------------------------------
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'update',
      entry: 'NileGame.update',
      input: { platform, overwrites: UPDATE_OVERWRITES },
      seed: INSTALLED_SEED,
      feeds: ['update'],
      script: () => [realStep(platform, 'update', 'update')],
      drive: ({ game }) => (game as Game).update(UPDATE_OVERWRITES)
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'update-progress',
      entry: 'NileGame.update',
      input: { platform, overwrites: UPDATE_OVERWRITES, maxWorkers: 2 },
      seed: INSTALLED_SEED,
      settings: { maxWorkers: 2 },
      script: () => [
        syntheticStep(
          platform,
          'the first progress lines of the real install, printed by an update',
          'update',
          progressUpdate(platform)
        )
      ],
      drive: ({ game }) => (game as Game).update(UPDATE_OVERWRITES)
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'update-error',
      entry: 'NileGame.update',
      input: { platform, overwrites: UPDATE_OVERWRITES },
      seed: INSTALLED_SEED,
      script: () => [
        syntheticStep(
          platform,
          'nile exits 1',
          'update',
          syntheticTranscript(
            'synthetic-update-error',
            [['stderr', 'ERROR [UPDATE]:\t Could not fetch the manifest\n']],
            EXIT_1
          )
        )
      ],
      drive: ({ game }) => (game as Game).update(UPDATE_OVERWRITES)
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'update-aborted',
      entry: 'NileGame.update',
      input: { platform, overwrites: UPDATE_OVERWRITES },
      seed: INSTALLED_SEED,
      script: () => [
        {
          label: 'synthetic: the run was aborted under the app name',
          match: (parts) => parts[0] === 'update',
          reply: { stdout: '', stderr: '', abort: true }
        }
      ],
      drive: ({ game }) => (game as Game).update(UPDATE_OVERWRITES)
    })
  },

  // --- repair (nile verify) ------------------------------------------------------------------
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'repair',
      entry: 'NileGame.repair',
      input: { platform },
      seed: INSTALLED_SEED,
      feeds: ['verify'],
      script: () => [realStep(platform, 'verify', 'verify')],
      drive: ({ game }) => game.repair()
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'repair-error',
      entry: 'NileGame.repair',
      input: { platform },
      seed: INSTALLED_SEED,
      script: () => [
        syntheticStep(
          platform,
          'nile exits 1',
          'verify',
          syntheticTranscript(
            'synthetic-repair-error',
            [['stderr', 'ERROR [VERIFY]:\t Could not read the manifest\n']],
            EXIT_1
          )
        )
      ],
      drive: ({ game }) => game.repair()
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'repair-not-installed',
      entry: 'NileGame.repair',
      input: { platform, note: 'no install path: nile is never run' },
      seed: OWNED,
      drive: ({ game }) => game.repair()
    })
  },

  // --- import --------------------------------------------------------------------------------
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'import',
      entry: 'NileGame.importGame',
      input: { platform },
      seed: OWNED,
      feeds: ['import'],
      script: (profile) => [
        realStep(platform, 'import', 'import', { onMatch: finishing(profile) })
      ],
      drive: ({ game, profile }) =>
        game.importGame(join(profile.home, 'Games', INSTALL_TITLE))
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'import-error-line',
      entry: 'NileGame.importGame',
      input: { platform },
      seed: OWNED,
      script: () => [
        syntheticStep(
          platform,
          'nile prints an ERROR [IMPORT] line and exits 0 (the TypeScript reads the line)',
          'import',
          syntheticTranscript(
            'synthetic-import-error-line',
            [['stderr', 'ERROR [IMPORT]:\t Game not found in the folder\n']],
            EXIT_OK
          )
        )
      ],
      drive: ({ game, profile }) =>
        game.importGame(join(profile.home, 'Games', INSTALL_TITLE))
    })
  },
  {
    platforms: ALL,
    build: (platform) => ({
      name: 'import-exit-error',
      entry: 'NileGame.importGame',
      input: { platform },
      seed: OWNED,
      script: () => [
        syntheticStep(
          platform,
          'nile exits 1',
          'import',
          syntheticTranscript(
            'synthetic-import-exit-error',
            [['stderr', 'ERROR [IMPORT]:\t Game not found in the folder\n']],
            EXIT_1
          )
        )
      ],
      drive: ({ game, profile }) =>
        game.importGame(join(profile.home, 'Games', INSTALL_TITLE))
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

describe('golden/install', () => {
  it.each(ENTRIES.map((entry) => [entry.caseId, entry] as const))(
    '%s',
    async (caseId, { c, platform }) => {
      await recordInstallCase(FAMILY, caseId, c, platform, takeLog)
    }
  )

  it('feeds every lifecycle transcript this family owns, its twins included', () => {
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
    const claimed = new Set<string>(OWNED_TRANSCRIPTS)
    expect(
      ENTRIES.flatMap(({ c }) => c.feeds ?? []).filter((id) => !claimed.has(id))
    ).toEqual([])
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, INSTALL_FLOOR)
    assertManifest(FAMILY, caseIds, INSTALL_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, INSTALL_FLOOR)
  })
})
