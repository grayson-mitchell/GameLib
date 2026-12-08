/**
 * The Steam bridge shim-coverage oracle (Phase 95-05, D-14): the golden/coverage family the Rust
 * `gamelib-steambridge` coverage and interface-version resolution are held to.
 *
 * Pure vectors, no game tree: every step is `{ op, input, result }` from the real TypeScript,
 * recorded on a fresh fake HOME like every other family.
 *  - RETIRED (95-14): `shimCoverage.ts` (the coverage evaluation, the unservable-version checks, the runner
 *    names, the export-set version, the scan-verdict test) and the tables it read are deleted; the Rust
 *    tables are the only source, so the TS run of those 18 cases is retired through `retiredCases`. Their
 *    goldens stay committed, counted in the manifest and replayed by the Rust coverage tests;
 *  - `interfaceVersions.ts`: `familyOfInterfaceVersion`, `selectInterfaceVersionPool`,
 *    `resolveRequiredInterfaceVersions` (exact, ambiguous, unknown-version, the runtime-lookup pool),
 *    `usesRuntimeInterfaceLookup`;
 *  - `BARE_ACCESSOR_FAMILY`, the one table that still runs (retired with `interfaceVersions.ts` in 95-15).
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import {
  BARE_ACCESSOR_FAMILY,
  familyOfInterfaceVersion,
  resolveRequiredInterfaceVersions,
  selectInterfaceVersionPool,
  usesRuntimeInterfaceLookup
} from 'backend/storeManagers/steam/bridge/interfaceVersions'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'coverage'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const COVERAGE_FLOOR = 25

interface Ctx {
  /** Records one step: the call, what it was given and what it answered. */
  step(op: string, input: unknown, result: unknown): void
}

interface CoverageCase {
  id: string
  run(ctx: Ctx): void
}

const CASES: CoverageCase[] = [
  // ----- interface versions ------------------------------------------------------------------
  {
    id: 'coverage--family-of-interface-version',
    run: (c) => {
      for (const version of [
        'STEAMAPPS_INTERFACE_VERSION004',
        'STEAMUSERSTATS_INTERFACE_VERSION011',
        'STEAMHTMLSURFACE_INTERFACE_VERSION_005',
        'STEAMINVENTORY_INTERFACE_V003',
        'STEAMTIMELINE_INTERFACE_V001',
        'STEAMREMOTEPLAY_INTERFACE_VERSION002',
        'STEAMFOO_INTERFACE_VERSION001',
        'SteamUser016',
        'SteamFriends018',
        'SteamMatchMaking009',
        'SteamMatchMakingServers002',
        'SteamGameServer012',
        'SteamMatchGameSearch001',
        'SteamParties002',
        'SteamFoo001',
        'SteamUser16',
        'SteamUser0161',
        'steamuser016',
        'SteamInput006',
        ''
      ]) {
        c.step(
          'familyOfInterfaceVersion',
          { version },
          familyOfInterfaceVersion(version)
        )
      }
    }
  },
  {
    id: 'coverage--select-interface-version-pool',
    run: (c) => {
      const dllVersions = ['SteamUser016', 'SteamUser020']
      const exeVersions = ['SteamApps008']
      for (const [name, managedVersions] of [
        ['managed versions replace both pools', ['SteamUser023']],
        ['an empty managed list keeps the pools', []],
        ['no managed scan keeps the pools', null]
      ] as const) {
        c.step(
          'selectInterfaceVersionPool',
          { name, managedVersions, dllVersions, exeVersions },
          selectInterfaceVersionPool({
            managedVersions: managedVersions ? [...managedVersions] : null,
            dllVersions,
            exeVersions
          })
        )
      }
    }
  },
  {
    id: 'coverage--resolve-required-exact',
    run: (c) => {
      const vectors: Array<[string, string[], string[], string[]]> = [
        [
          'each imported accessor resolves from the dll pool',
          ['SteamUser', 'SteamUtils', 'SteamAPI_Init'],
          ['SteamUser016', 'SteamUtils005'],
          []
        ],
        [
          'the exe pool counts too',
          ['SteamApps'],
          [],
          ['STEAMAPPS_INTERFACE_VERSION004']
        ],
        [
          'the same version in both pools is one version',
          ['SteamUser'],
          ['SteamUser016'],
          ['SteamUser016']
        ],
        [
          'the Matchmaking accessor spelling maps to the version-string family',
          ['SteamMatchmaking'],
          ['SteamMatchMaking009'],
          []
        ],
        [
          'a bare accessor with no family entry is ignored',
          ['SteamGameServer', 'SteamAPI_Init'],
          ['SteamUser016'],
          []
        ],
        [
          'strings of an unrecognised shape are ignored',
          ['SteamUser'],
          ['SteamUser016', 'SteamFoo001', 'noise'],
          []
        ]
      ]
      for (const [name, importedSymbols, dllVersions, exeVersions] of vectors) {
        c.step(
          'resolveRequiredInterfaceVersions',
          { name, importedSymbols, dllVersions, exeVersions },
          resolveRequiredInterfaceVersions({
            importedSymbols,
            dllVersions,
            exeVersions
          })
        )
      }
    }
  },
  {
    id: 'coverage--resolve-required-ambiguous-and-unknown',
    run: (c) => {
      const vectors: Array<[string, string[], string[], string[]]> = [
        [
          'two distinct versions of one family are ambiguous, sorted',
          ['SteamUser'],
          ['SteamUser020', 'SteamUser016'],
          []
        ],
        [
          'distinct versions split across the two pools are ambiguous',
          ['SteamUser'],
          ['SteamUser016'],
          ['SteamUser020']
        ],
        [
          'no version string for the imported family is unknown-version',
          ['SteamFriends'],
          ['SteamUser016'],
          []
        ],
        [
          'an empty pool names every imported family',
          ['SteamUser', 'SteamUtils'],
          [],
          []
        ],
        [
          'one resolved, one ambiguous, one unknown',
          ['SteamUser', 'SteamUtils', 'SteamApps'],
          ['SteamUser016', 'SteamUtils005', 'SteamUtils008'],
          []
        ]
      ]
      for (const [name, importedSymbols, dllVersions, exeVersions] of vectors) {
        c.step(
          'resolveRequiredInterfaceVersions',
          { name, importedSymbols, dllVersions, exeVersions },
          resolveRequiredInterfaceVersions({
            importedSymbols,
            dllVersions,
            exeVersions
          })
        )
      }
    }
  },
  {
    id: 'coverage--resolve-required-runtime-lookup-pool',
    run: (c) => {
      const pool = [
        'SteamUser019',
        'STEAMAPPS_INTERFACE_VERSION008',
        'SteamFriends015',
        'SteamFriends017',
        'STEAMHTTP_INTERFACE_VERSION002',
        'SteamFoo001'
      ]
      const vectors: Array<[string, string[], string[], string[]]> = [
        [
          'SteamInternal_CreateInterface: every known family in the pool',
          ['SteamInternal_CreateInterface'],
          pool,
          []
        ],
        ['the SteamClient accessor', ['SteamClient'], pool, []],
        [
          'FindOrCreateUserInterface',
          ['SteamInternal_FindOrCreateUserInterface'],
          [],
          pool
        ],
        [
          'FindOrCreateGameServerInterface',
          ['SteamInternal_FindOrCreateGameServerInterface'],
          pool,
          []
        ],
        [
          'runtime lookup ignores the bare accessors imported beside it',
          ['SteamInternal_CreateInterface', 'SteamUtils'],
          pool,
          []
        ],
        [
          'SteamInternal_ContextInit is not runtime lookup',
          ['SteamInternal_ContextInit', 'SteamUser'],
          pool,
          []
        ],
        [
          'an empty pool resolves nothing',
          ['SteamInternal_CreateInterface'],
          [],
          []
        ]
      ]
      for (const [name, importedSymbols, dllVersions, exeVersions] of vectors) {
        c.step(
          'resolveRequiredInterfaceVersions',
          { name, importedSymbols, dllVersions, exeVersions },
          resolveRequiredInterfaceVersions({
            importedSymbols,
            dllVersions,
            exeVersions
          })
        )
      }
    }
  },
  {
    id: 'coverage--uses-runtime-interface-lookup',
    run: (c) => {
      for (const symbols of [
        ['SteamInternal_CreateInterface'],
        ['SteamInternal_FindOrCreateUserInterface'],
        ['SteamInternal_FindOrCreateGameServerInterface'],
        ['SteamClient'],
        ['SteamAPI_Init', 'SteamClient'],
        ['SteamInternal_ContextInit'],
        ['SteamUser', 'SteamFriends'],
        ['steamclient'],
        []
      ]) {
        c.step(
          'usesRuntimeInterfaceLookup',
          { symbols },
          usesRuntimeInterfaceLookup(symbols)
        )
      }
    }
  },

  // ----- the tables --------------------------------------------------------------------------
  {
    id: 'coverage--bare-accessor-family-table',
    run: (c) => {
      c.step(
        'BARE_ACCESSOR_FAMILY',
        {},
        Object.entries(BARE_ACCESSOR_FAMILY).sort(([a], [b]) =>
          a < b ? -1 : a > b ? 1 : 0
        )
      )
    }
  }
]

/**
 * The cases whose TypeScript was deleted in 95-14: `shimCoverage.ts` (the coverage evaluation, the
 * unservable-version checks, the runner names, the export-set version, the scan-verdict test and the
 * served and export tables) and its generated `shimExports.generated.ts` are gone, so the Rust tables in
 * `gamelib-steambridge` are the only source. The goldens stay committed and counted; the Rust coverage
 * tests replay them. `retiredCases` asserts each golden file is still there.
 */
const RETIRED_CASE_IDS = retiredCases(
  FAMILY,
  [
    'coverage--eval-all-exported-and-served',
    'coverage--eval-missing-symbol',
    'coverage--eval-unserved-required-version',
    'coverage--eval-stubbed-served-version',
    'coverage--eval-x64-null-object-through-runtime-lookup',
    'coverage--eval-x64-null-object-refused-by-bare-accessor',
    'coverage--eval-x64-null-object-refused-without-lookup-or-flag',
    'coverage--eval-x86-per-version-null-object',
    'coverage--eval-x86-null-object-refused-for-unknown-version',
    'coverage--eval-version-problems-appended-last',
    'coverage--unservable-find',
    'coverage--unservable-classify',
    'coverage--extract-steam-api-names',
    'coverage--runner-unserved-exports',
    'coverage--export-set-version',
    'coverage--scan-verdict-now-covered',
    'coverage--core-startup-families-table',
    'coverage--shim-tables'
  ],
  MODE
)

/** Every case the manifest counts: the ones still driven here and the retired ones. */
const CASE_IDS = [...CASES.map((c) => c.id), ...RETIRED_CASE_IDS].sort()

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(def: CoverageCase): Promise<void> {
  await withSteamBridgeOracleProfile((p: SteamBridgeOracleProfile) => {
    const steps: GoldenStep[] = []
    def.run({
      step: (op, input, result) => {
        steps.push(recordStep(p, op, input, result))
      }
    })
    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, { family: FAMILY, case: def.id, tag: 'none', steps }),
      MODE
    )
  })
}

describe('steam bridge oracle: coverage', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('records the x64 null-object fallback refused by a bare-accessor import', () => {
    expect(CASE_IDS).toContain(
      'coverage--eval-x64-null-object-refused-by-bare-accessor'
    )
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, COVERAGE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, COVERAGE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, COVERAGE_FLOOR)
  })
})
