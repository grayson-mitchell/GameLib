/**
 * The nile library oracle (92.2-07, D-13, D-15, D-18): what every `NileLibraryManager` entry point does and
 * returns over a seeded `library.json`, `installed.json`, stores and `fuel.json`, failure paths included,
 * recorded from the TypeScript before 92.2 ports it into `gamelib-nile`. Every case is a golden
 * `library/<case>--<platform>.json` under the gamelib-nile fixtures.
 *
 * No expected value is typed by hand: `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the default run
 * compares. Each case runs on a fresh `withNileOracleProfile` (two-profile rule, isolated arm) on an injected
 * platform, over the real runner adapter and a scripted transport. A seed is data (`CaseSeed`), recorded in the
 * golden as `input.seed` with every path spelled `<HOME>`, so the Rust replay builds the same profile from the
 * golden alone. A golden records the return or throw, the store writes in order (`nile_library`,
 * `nile_install_info`, `nileConfigStore`), the stores and files left behind, the frames sent to the renderer,
 * the sign-in probe outcomes and the general-log lines.
 *
 * The replies are the real 92.2-03 transcripts where one exists (`library-sync`, `library-sync-network-down`),
 * named by their case id and chosen per platform, and otherwise labelled synthetic replies in nile's shape.
 * The vectors of `refreshAwaitsSync`, `librarySyncLatchClear` and `installStateEntry` each map to a case here
 * (named in the comment above it). Case ids are `<what>--<platform>`.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import {
  APP_A,
  APP_B,
  APP_C,
  inMemoryInstalled,
  inMemoryLibrary,
  installLogRecorder,
  installPathOf,
  installedRecord,
  libraryEntry,
  recordLibraryCase,
  type CaseSeed,
  type DriveContext,
  type LibraryCase
} from 'backend/testUtils/nileOracle/libraryRig'

const FAMILY = 'library'
/** The count of goldens this file records (cases x 3 platforms); lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 3

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const takeLog = installLogRecorder()

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

const PATH_A = installPathOf('Oracle App A')
const PATH_C = installPathOf('Oracle App C')

const ENTRY_A = libraryEntry(APP_A, 'Oracle App A', {
  background1: 'https://example.invalid/a/bg1.png',
  background2: 'https://example.invalid/a/bg2.png',
  logo: 'https://example.invalid/a/logo.png'
})
const ENTRY_B = libraryEntry(APP_B, 'Oracle: App B (Deluxe) & Friends!')

const INSTALLED_A = installedRecord(APP_A, PATH_A, '1.0.0', 2048)
const INSTALLED_C = installedRecord(APP_C, PATH_C, '2.1.0', 4096)

/** The publisher's `fuel.json` as it ships: comments and trailing commas, which only JSON5 reads. */
const FUEL_JSON5 = `// the publisher's fuel.json
{
  "SchemaVersion": "2",
  /* the actions run after an install */
  "PostInstall": [
    { "Command": "redist/setup.exe", "Args": ["/q", "/norestart",], "ValidReturns": [0, 3010,], },
  ],
  "Main": { "Command": "OracleApp.exe", "Args": [], },
}
`

const SEED_BASE: CaseSeed = {
  config: {
    'library.json': [ENTRY_A, ENTRY_B],
    'installed.json': [INSTALLED_A, INSTALLED_C]
  },
  home: { 'Games/Oracle App A/fuel.json': FUEL_JSON5 }
}

/** What a case without a return reads back: the manager's in-memory view. */
const memory = ({ rig }: DriveContext) => ({
  library: inMemoryLibrary(rig.manager),
  installed: inMemoryInstalled(rig.manager)
})

const CASES: LibraryCase[] = [
  {
    name: 'load-games',
    entry: 'NileLibraryManager.loadGamesInAccount',
    seed: SEED_BASE,
    drive: (ctx) => {
      ctx.rig.manager.refreshInstalled()
      ctx.rig.manager.loadGamesInAccount()
      return Promise.resolve(memory(ctx))
    }
  }
]

const caseIds = CASES.flatMap((c) => PLATFORMS.map((p) => `${c.name}--${p}`))

describe('golden/library', () => {
  it.each(
    CASES.flatMap((c) =>
      PLATFORMS.map(
        (platform) => [`${c.name}--${platform}`, c, platform] as const
      )
    )
  )('%s', async (caseId, c, platform) => {
    await recordLibraryCase(FAMILY, caseId, c, platform, takeLog)
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, CASE_FLOOR)
    assertManifest(FAMILY, caseIds, CASE_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, CASE_FLOOR)
  })
})
