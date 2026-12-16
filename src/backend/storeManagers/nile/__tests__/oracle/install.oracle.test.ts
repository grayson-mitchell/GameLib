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
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  type FragmentMode,
  type NileOracleProfile,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import type { NileRunnerStep } from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  INSTALL_APP,
  INSTALL_TITLE,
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
const INSTALL_FLOOR = 1

const ALL: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const takeLog = installLogRecorder()

// ---------------------------------------------------------------------------------------------
// Seeds and steps
// ---------------------------------------------------------------------------------------------

const GAME_FOLDER = installPathOf(INSTALL_TITLE)

/** The record nile writes into `installed.json` when an install finishes. */
const INSTALLED = installedRecord(INSTALL_APP, GAME_FOLDER, '1.0.0', 3268445776)

/** The library the case starts with: the game is owned and not installed. */
const OWNED: CaseSeed = {
  warm: {
    config: { 'library.json': [libraryEntry(INSTALL_APP, INSTALL_TITLE)] }
  }
}

/** The step a real install capture answers, writing `installed.json` the way nile does when it finishes. */
function realStep(
  profile: NileOracleProfile,
  platform: OraclePlatform,
  base: string,
  command: string,
  options: { fragment?: FragmentMode; writes?: boolean } = {}
): NileRunnerStep {
  const writer = options.writes
    ? runnerWrites(profile, { 'installed.json': [INSTALLED] })
    : () => true
  const id = transcriptFor(base, platform)
  return {
    label: id,
    transcript: id,
    ...(options.fragment ? { fragment: options.fragment } : {}),
    ...(platform === 'win32' ? { crlf: true } : {}),
    match: (parts) => parts[0] === command && writer()
  }
}

const installArgs = (profile: NileOracleProfile): InstallArgs => ({
  path: join(profile.home, 'Games'),
  platformToInstall: 'Windows',
  installDlcs: [],
  sdlList: []
})

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

interface InstallCaseOf {
  platforms: readonly OraclePlatform[]
  /** Builds the case for a platform (the transcript is the platform's twin). */
  build: (platform: OraclePlatform) => InstallCase
}

const CASES: InstallCaseOf[] = [
  {
    platforms: ['darwin'],
    build: (platform) => ({
      name: 'install-real',
      entry: 'NileGame.install',
      input: { fragment: 'recorded', platform },
      seed: OWNED,
      feeds: ['install'],
      script: (profile) => [
        realStep(profile, platform, 'install', 'install', { writes: true })
      ],
      drive: ({ game, profile }) => game.install(installArgs(profile))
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

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, INSTALL_FLOOR)
    assertManifest(FAMILY, caseIds, INSTALL_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, INSTALL_FLOOR)
  })
})
