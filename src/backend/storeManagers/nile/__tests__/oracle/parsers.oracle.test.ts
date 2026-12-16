/**
 * The nile parsers oracle (92.2-07, D-13, D-15, D-18): what the TypeScript makes of each REAL read-only nile
 * transcript of 92.2-03, however the pipe cut it. Every case feeds one committed transcript (a macOS capture and
 * its `--linux` and `--win32` twins) to the real TypeScript consumer of that output through the scripted runner's
 * `onOutput`, in one of the four `fragment` modes (`recorded`, `line`, `whole`, `split-mid-line`), and records what
 * the consumer parsed, returned or threw as `golden/parsers/<transcript>--<mode>.json`. The Windows twins are fed
 * with CRLF line ends, as a Windows pipe delivers a Python `print`.
 *
 * Which consumer reads which transcript:
 *   - `version`: `getNileVersion` (stdout, the bare version string);
 *   - `auth-login-data`: `NileUser.getLoginData` (stdout parsed as the PKCE login data);
 *   - `list-updates`, `list-updates-none-installed`, `auth-expired`: `NileLibraryManager.listUpdateableGames`
 *     (stdout parsed as the update list) and the sign-in probe `probeNileSession` (the classifier over the
 *     observed output), both over the same bytes;
 *   - `install-info`: `NileLibraryManager.getInstallInfo` (stdout parsed for the download size);
 *   - `library-sync`, `library-sync-network-down`: `NileLibraryManager.refresh` (the observed output classified
 *     for the sign-in verdict and the expiry latch).
 * A consumer that does not observe its call (`getNileVersion`, `getLoginData`, `listUpdateableGames`,
 * `getInstallInfo`) reads only the joined streams, so the recorded `delivered` list is empty for it and the
 * four modes agree by construction; the golden still pins that. The observing consumers (`probeNileSession`,
 * `refresh`) see the pieces, and `delivered` records the exact cutting.
 *
 * No expected value is typed by hand: `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the default run
 * compares. The test also holds that every committed transcript case is fed (a new capture without a case here
 * fails). The transcripts are redacted at capture (92.2-03), so the goldens carry placeholders, never account data.
 */
import type { SignInProbeOutcome } from 'common/signInState'
import { NileUser } from 'backend/storeManagers/nile/user'
import { probeNileSession } from 'backend/signInProbe/runnerProbes'
import {
  assertManifest,
  expectEmptyCasesToFail,
  listTranscriptIds,
  loadTranscript,
  syncManifest,
  type FragmentMode,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import {
  settle,
  type NileRunnerStep
} from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  APP_A,
  installLogRecorder,
  installPathOf,
  installedRecord,
  libraryEntry,
  recordLibraryCase,
  type CaseSeed,
  type DriveContext,
  type LibraryCase
} from './libraryRig'

/**
 * `getNileVersion` as it stood before 92.3-15 made it the native `nile_version` channel: the one `--version` run the oracle records. A local copy,
 * so the oracle keeps its recording while `utils/helperBinaries` no longer carries the function (92.3-16 deletes this suite with the TypeScript it proves).
 */
async function getNileVersion(deps: {
  libraryManagers: {
    nile: { runRunnerCommand: (...args: any[]) => Promise<any> }
  }
}): Promise<string> {
  const { stdout, error } = await deps.libraryManagers['nile'].runRunnerCommand(
    ['--version'],
    { abortId: 'nile-version' }
  )
  if (error) return 'invalid'
  return stdout
}

const FAMILY = 'parsers'
/** The count of goldens this file records (8 transcripts x 3 platforms x 4 modes); lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 96

const MODES: readonly FragmentMode[] = [
  'recorded',
  'line',
  'whole',
  'split-mid-line'
]

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

/** The real capture cases of 92.2-03 (`transcripts/MANIFEST.json`'s ids); each has a `--linux` and a `--win32` twin. */
const TRANSCRIPTS = [
  'auth-expired',
  'auth-login-data',
  'install-info',
  'library-sync',
  'library-sync-network-down',
  'list-updates',
  'list-updates-none-installed',
  'version'
] as const

type TranscriptName = (typeof TRANSCRIPTS)[number]

/**
 * The lifecycle capture cases of 92.2-06 (state-changing runs on the operator's title). They are not parser input: each
 * is owned by the golden family that replays it (install, install-interrupted, install-resumed, verify, update and import
 * by 92.2-09's `golden/install`; launch by `golden/launch`, whose three `launch-real` cases feed it (92.2-19); uninstall by
 * `golden/lifecycle`, whose three `uninstall-done` cases feed it (92.2-20)). Named here so the check below still fails
 * on a NEW transcript that no family claims.
 */
const LIFECYCLE_TRANSCRIPTS = [
  'import',
  'install',
  'install-interrupted',
  'install-resumed',
  'launch',
  'uninstall',
  'update',
  'verify'
] as const

const takeLog = installLogRecorder()

/** The transcript case id of a platform: the macOS capture, or its twin. */
const idFor = (
  base: TranscriptName | (typeof LIFECYCLE_TRANSCRIPTS)[number],
  platform: OraclePlatform
): string => (platform === 'darwin' ? base : `${base}--${platform}`)

/** The id of the game `install-info` was captured for (the last argv element of that capture). */
const INSTALL_INFO_APP = (() => {
  const argv = loadTranscript('install-info').meta.argv as string[]
  return argv[argv.length - 1] ?? ''
})()

const SIGNED_IN: CaseSeed = { signedIn: true }

/** An installed, owned game for `getInstallInfo`, which looks the game up before it runs nile. */
const INSTALL_INFO_SEED: CaseSeed = (() => {
  const config = {
    'library.json': [libraryEntry(INSTALL_INFO_APP, 'Synthetic Install Info')],
    'installed.json': [
      installedRecord(
        INSTALL_INFO_APP,
        installPathOf('Synthetic Install Info'),
        '1.0.0',
        2048
      )
    ]
  }
  return { warm: { config } }
})()

/** A signed-in profile with a latched expiry flag and one owned game, for the sync `refresh` publishes. */
const SYNC_SEED: CaseSeed = {
  signedIn: true,
  expired: true,
  config: { 'library.json': [libraryEntry(APP_A, 'Oracle App A')] }
}

/** What each transcript's consumers read from, as a seed. */
const SEEDS: Record<TranscriptName, CaseSeed> = {
  'auth-expired': SIGNED_IN,
  'auth-login-data': {},
  'install-info': INSTALL_INFO_SEED,
  'library-sync': SYNC_SEED,
  'library-sync-network-down': SYNC_SEED,
  'list-updates': SIGNED_IN,
  'list-updates-none-installed': SIGNED_IN,
  version: {}
}

/** The consumers a transcript's bytes reach, in the order they run; each is one scripted step. */
const CONSUMERS: Record<
  TranscriptName,
  ReadonlyArray<{
    name: string
    run(ctx: DriveContext): Promise<unknown>
  }>
> = {
  version: [
    { name: 'getNileVersion', run: ({ rig }) => getNileVersion(rig.deps) }
  ],
  'auth-login-data': [
    {
      name: 'NileUser.getLoginData',
      run: ({ rig }) => NileUser.getLoginData(rig.deps)
    }
  ],
  'list-updates': updatesConsumers(),
  'list-updates-none-installed': updatesConsumers(),
  'auth-expired': updatesConsumers(),
  'install-info': [
    {
      name: 'NileLibraryManager.getInstallInfo',
      run: ({ rig }) => rig.manager.getInstallInfo(INSTALL_INFO_APP)
    }
  ],
  'library-sync': [
    {
      name: 'NileLibraryManager.refresh',
      run: ({ rig }) => rig.manager.refresh()
    }
  ],
  'library-sync-network-down': [
    {
      name: 'NileLibraryManager.refresh',
      run: ({ rig }) => rig.manager.refresh()
    }
  ]
}

function updatesConsumers() {
  return [
    {
      name: 'NileLibraryManager.listUpdateableGames',
      run: ({ rig }: DriveContext) => rig.manager.listUpdateableGames()
    },
    {
      name: 'probeNileSession',
      run: ({ rig }: DriveContext): Promise<SignInProbeOutcome> =>
        probeNileSession(rig.deps)
    }
  ]
}

/** One case: a transcript (or its twin) fed to its consumers cut one way. */
function parserCase(
  base: TranscriptName,
  platform: OraclePlatform,
  mode: FragmentMode
): { caseId: string; platform: OraclePlatform; c: LibraryCase } {
  const id = idFor(base, platform)
  const meta = loadTranscript(id).meta
  const argv = meta.argv as string[]
  const crlf = platform === 'win32'
  const consumers = CONSUMERS[base]
  const script: readonly NileRunnerStep[] = consumers.map((consumer) => ({
    label: `${id}: ${consumer.name}`,
    argv,
    transcript: id,
    fragment: mode,
    ...(crlf ? { crlf: true } : {})
  }))
  const caseId = `${id}--${mode}`
  return {
    caseId,
    platform,
    c: {
      name: caseId,
      entry: consumers.map((consumer) => consumer.name).join(' + '),
      input: { transcript: id, argv, mode, crlf },
      seed: SEEDS[base],
      script,
      drive: async (ctx) => {
        const results: Record<string, unknown> = {}
        for (const consumer of consumers) {
          results[consumer.name] = await settle(() => consumer.run(ctx))
        }
        return results
      }
    }
  }
}

const CASES = TRANSCRIPTS.flatMap((base) =>
  PLATFORMS.flatMap((platform) =>
    MODES.map((mode) => parserCase(base, platform, mode))
  )
)

const caseIds = CASES.map(({ caseId }) => caseId)

describe('golden/parsers', () => {
  it.each(CASES.map((entry) => [entry.caseId, entry] as const))(
    '%s',
    async (caseId, { c, platform }) => {
      await recordLibraryCase(FAMILY, caseId, c, platform, takeLog)
    }
  )

  it('feeds every committed read-only transcript case, its twins included; the rest are named lifecycle cases', () => {
    const expected = [...TRANSCRIPTS, ...LIFECYCLE_TRANSCRIPTS]
      .flatMap((base) => PLATFORMS.map((platform) => idFor(base, platform)))
      .sort()
    expect(listTranscriptIds()).toEqual(expected)
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, CASE_FLOOR)
    assertManifest(FAMILY, caseIds, CASE_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, CASE_FLOOR)
  })
})
