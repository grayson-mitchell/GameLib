/**
 * The legendary library oracle, the on-disk readers (91-08, D-13): the real `LegendaryLibraryManager` and
 * `thirdParty` module recorded from the TypeScript over seeded legendary config trees, before any Rust disk
 * reader exists. The library is parsed from legendary's JSON files, not from its stdout (RESEARCH Pattern 2),
 * so the Rust readers are held to the exact `LegendaryGameInfo` the renderer reads.
 *
 * Every case is a golden `library/<case>.json`: the calls it made with their results (or the text they
 * threw), the store writes, the frontend messages, the log lines and the in-memory library state afterwards
 * (see `libraryRig.ts`). A case names the seed it ran over, `library/seed/<seed>/`, a config tree of synthetic
 * `metadata/<app>.json`, `installed.json` and `third-party-installed.json` files shaped like legendary's own.
 * No file of an account's library is copied into a seed (D-03); the 91-03 leak scan walks the seeds.
 *
 * Case ids are `library--<function>--<branch>`. A recorded answer that looks wrong is kept as recorded (D-15,
 * D-20); the SUMMARY lists those. `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes goldens and seeds; the default
 * compares, so a hand edit of either fails. Deleted with the TS in 91.1; the goldens and seeds stay.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  syncSeeds,
  writeOrCheckSeed,
  writeOrCompareGolden
} from 'backend/testUtils/legendaryOracle/harness'
import {
  installedEntry,
  installedFile,
  metadataFile,
  withLibraryRig,
  type LibraryRig,
  type LibraryRigOptions
} from 'backend/testUtils/legendaryOracle/libraryRig'

const SLICE = 'library'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const LIBRARY_FLOOR = 1

type Seed = Record<string, string>

/** A case runs over one seed and returns what it wants recorded beyond the rig's own record. */
interface LibraryCase {
  id: string
  /** The function under test, for a reader of the golden. */
  fn: string
  seed: string
  options?: Pick<LibraryRigOptions, 'setup' | 'online' | 'epicOffline'>
  run: (rig: LibraryRig) => Promise<Record<string, unknown> | void>
}

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

const SEEDS: Record<string, Seed> = {
  'normal-game': {
    'metadata/OracleNormal.json': metadataFile(
      'OracleNormal',
      'Oracle Normal',
      {
        releaseInfo: [
          {
            appId: 'OracleNormal',
            id: 'OracleNormal-release-id',
            platform: ['Mac', 'Windows']
          }
        ]
      }
    ),
    'installed.json': installedFile([
      installedEntry('OracleNormal', 'Oracle Normal', {
        platform: 'Mac',
        executable: 'OracleNormal.app',
        install_path: '/Applications/Oracle Games/Oracle Normal'
      })
    ])
  }
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

const CASES: readonly LibraryCase[] = [
  {
    id: 'library--loadfile--normal-installed-mac',
    fn: 'init, getGameInfo',
    seed: 'normal-game',
    run: async (rig) => {
      await rig.boot()
      await rig.call('getGameInfo("OracleNormal")', () =>
        rig.manager.getGameInfo('OracleNormal')
      )
    }
  }
]

const run = async (c: LibraryCase) => {
  const seedDir = writeOrCheckSeed(SLICE, c.seed, SEEDS[c.seed] ?? {})
  await withLibraryRig({ ...c.options, seedDir }, async (rig) => {
    const extra = (await c.run(rig)) ?? {}
    writeOrCompareGolden(SLICE, c.id, {
      case: c.id,
      fn: c.fn,
      seed: c.seed,
      ...rig.record(extra)
    })
  })
}

describe('legendary library oracle (disk readers)', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await run(c)
  })

  it('the tracer case records an installed Mac game', async () => {
    await withLibraryRig(
      {
        seedDir: writeOrCheckSeed(
          SLICE,
          'normal-game',
          SEEDS['normal-game'] ?? {}
        )
      },
      async (rig) => {
        await rig.boot()
        const info = rig.manager.getGameInfo('OracleNormal')
        expect(info?.is_installed).toBe(true)
        expect(info?.is_mac_native).toBe(true)
        expect(info?.install.install_path).toBe(
          '/Applications/Oracle Games/Oracle Normal'
        )
      }
    )
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, LIBRARY_FLOOR)
    syncSeeds(
      SLICE,
      CASES.map((c) => c.seed)
    )
    assertManifest(SLICE, ids, LIBRARY_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, LIBRARY_FLOOR)
  })
})
