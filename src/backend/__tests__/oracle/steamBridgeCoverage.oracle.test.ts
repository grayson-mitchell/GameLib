/**
 * The Steam bridge shim-coverage oracle (Phase 95-05, D-14): the golden/coverage family the Rust
 * `gamelib-steambridge` coverage and interface-version resolution are held to.
 *
 * Pure vectors, no game tree: every step is `{ op, input, result }` from the real TypeScript,
 * recorded on a fresh fake HOME like every other family.
 *  - `shimCoverage.ts`: `evaluateShimCoverage` and `evaluateShimCoverageWith` over the real export and
 *    served tables (all exported on x86 and x64, a missing symbol, an unserved required version, a stubbed
 *    served version, the x64 null-object fallback through runtime lookup and its refusal by a bare-accessor
 *    import or by no runtime lookup or by the flag, the x86 per-version fallback for a manifest-backed
 *    version and its refusal for an unknown one, `versionProblems` appended last),
 *    `findUnservableInterfaceVersions`, `classifyUnservableInterfaceVersions`, `extractSteamApiNames`,
 *    `findRunnerUnservedExports`, `SHIM_EXPORT_SET_VERSION` and `computeExportSetVersion` on copies with
 *    one input changed, and `isScanVerdictNowCovered` (arch-scoped);
 *  - `interfaceVersions.ts`: `familyOfInterfaceVersion`, `selectInterfaceVersionPool`,
 *    `resolveRequiredInterfaceVersions` (exact, ambiguous, unknown-version, the runtime-lookup pool),
 *    `usesRuntimeInterfaceLookup`;
 *  - the tables themselves, so the Rust ones are pinned to them: `BARE_ACCESSOR_FAMILY`,
 *    `CORE_STARTUP_FAMILIES`, the served-version maps, the x86 null-object version list, the x86 export
 *    set in full and the x64 export set by count and the sha256 of its sorted names joined by newlines.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import { createHash } from 'crypto'
import {
  BARE_ACCESSOR_FAMILY,
  familyOfInterfaceVersion,
  resolveRequiredInterfaceVersions,
  selectInterfaceVersionPool,
  usesRuntimeInterfaceLookup
} from 'backend/storeManagers/steam/bridge/interfaceVersions'
import {
  CORE_STARTUP_FAMILIES,
  SHIM64_EXPORTED_SYMBOLS,
  SHIM_EXPORTED_SYMBOLS,
  SHIM_EXPORT_SET_VERSION,
  SHIM_X64_NULL_OBJECT_FALLBACK,
  classifyUnservableInterfaceVersions,
  computeExportSetVersion,
  evaluateShimCoverage,
  evaluateShimCoverageWith,
  extractSteamApiNames,
  findRunnerUnservedExports,
  findUnservableInterfaceVersions,
  isScanVerdictNowCovered,
  shim64ServedInterfaceVersions,
  shimServedInterfaceVersions
} from 'backend/storeManagers/steam/bridge/shimCoverage'
import { SHIM86_NULL_OBJECT_VERSIONS } from 'backend/storeManagers/steam/bridge/shimExports.generated'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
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

type Arch = 'x86' | 'x64'

interface Ctx {
  /** Records one step: the call, what it was given and what it answered. */
  step(op: string, input: unknown, result: unknown): void
}

interface CoverageCase {
  id: string
  run(ctx: Ctx): void
}

const sorted = (values: Iterable<string>): string[] => [...values].sort()
const sha256 = (text: string): string =>
  createHash('sha256').update(text).digest('hex')

const runtimeLookup = ['SteamInternal_CreateInterface', 'SteamAPI_Init']

/** One `evaluateShimCoverage` call recorded with its input. */
function coverage(
  c: Ctx,
  name: string,
  arch: Arch,
  symbols: string[],
  requiredInterfaceVersions: Record<string, string>,
  versionProblems: string[] = []
): void {
  const input = { arch, symbols, requiredInterfaceVersions, versionProblems }
  c.step(
    'evaluateShimCoverage',
    { name, ...input },
    evaluateShimCoverage(input)
  )
}

/** The real sets `evaluateShimCoverage` uses, for the `With` variants. */
const realSets = (x64NullObjectFallback: boolean) => ({
  x86ExportedSymbols: SHIM_EXPORTED_SYMBOLS,
  x64ExportedSymbols: SHIM64_EXPORTED_SYMBOLS,
  x86ServedVersions: shimServedInterfaceVersions(),
  x64ServedVersions: shim64ServedInterfaceVersions(),
  x64NullObjectFallback,
  x86NullObjectVersions: new Set(SHIM86_NULL_OBJECT_VERSIONS)
})

/** An x64 export that the x86 shim does not have, by sorted name. */
const X64_ONLY_SYMBOL =
  sorted(Object.keys(SHIM64_EXPORTED_SYMBOLS)).find(
    (name) => !Object.hasOwn(SHIM_EXPORTED_SYMBOLS, name)
  ) ?? ''

const unservable = (
  arch: Arch,
  symbols: string[],
  requiredInterfaceVersions: Record<string, string>
) => ({ arch, symbols, requiredInterfaceVersions })

const CASES: CoverageCase[] = [
  // ----- evaluateShimCoverage ----------------------------------------------------------------
  {
    id: 'coverage--eval-all-exported-and-served',
    run: (c) => {
      coverage(
        c,
        'x86: flat exports, a bare accessor and a served wire version',
        'x86',
        ['SteamAPI_Init', 'SteamAPI_Shutdown', 'SteamUser'],
        { SteamUser: 'SteamUser023' }
      )
      coverage(
        c,
        'x64: flat exports and a served wire version',
        'x64',
        ['SteamAPI_Init', 'SteamAPI_RunCallbacks', 'SteamUser'],
        { SteamApps: 'STEAMAPPS_INTERFACE_VERSION008' }
      )
      coverage(c, 'x86: nothing imported', 'x86', [], {})
      coverage(c, 'x64: nothing imported', 'x64', [], {})
    }
  },
  {
    id: 'coverage--eval-missing-symbol',
    run: (c) => {
      coverage(
        c,
        'x86: unexported symbols come back in import order',
        'x86',
        [
          'SteamAPI_Init',
          'SteamAPI_NoSuchExport',
          'AnotherUnknown',
          'SteamAPI_Shutdown'
        ],
        {}
      )
      coverage(
        c,
        'x86: an x64-only export is missing on x86',
        'x86',
        [X64_ONLY_SYMBOL],
        {}
      )
      coverage(
        c,
        'x64: the same x64-only export is covered on x64',
        'x64',
        [X64_ONLY_SYMBOL],
        {}
      )
      coverage(
        c,
        'inherited object keys are never exports',
        'x64',
        ['toString', 'constructor', '__proto__', 'hasOwnProperty'],
        {}
      )
    }
  },
  {
    id: 'coverage--eval-unserved-required-version',
    run: (c) => {
      coverage(
        c,
        'x86: a bare accessor of a family at a version the shim does not serve',
        'x86',
        ['SteamUser'],
        { SteamUser: 'SteamUser099' }
      )
      coverage(
        c,
        'x64: the same, a bare accessor import',
        'x64',
        ['SteamUser'],
        { SteamUser: 'SteamUser099' }
      )
      coverage(
        c,
        'order: missing symbols, then unserved versions in family order',
        'x86',
        ['SteamAPI_NoSuchExport', 'SteamUser', 'SteamFriends'],
        { SteamUser: 'SteamUser099', SteamFriends: 'SteamFriends099' }
      )
    }
  },
  {
    id: 'coverage--eval-stubbed-served-version',
    run: (c) => {
      coverage(
        c,
        'x86: a served stub version is a stubbed interface, not a miss',
        'x86',
        ['SteamAPI_Init'],
        { SteamNetworking: 'SteamNetworking005' }
      )
      coverage(
        c,
        'x64: a served stub and a served wire version together',
        'x64',
        ['SteamAPI_Init'],
        {
          SteamNetworking: 'SteamNetworking005',
          SteamUser: 'SteamUser023'
        }
      )
      coverage(
        c,
        'the stubbed family is the served entry family, not the request key',
        'x86',
        ['SteamAPI_Init'],
        { Whatever: 'SteamNetworking005' }
      )
    }
  },
  {
    id: 'coverage--eval-x64-null-object-through-runtime-lookup',
    run: (c) => {
      coverage(
        c,
        'x64: an unserved version reached by runtime lookup is a stub (SteamInternal_CreateInterface)',
        'x64',
        runtimeLookup,
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099' }
      )
      coverage(
        c,
        'x64: runtime lookup through the SteamClient accessor',
        'x64',
        ['SteamClient'],
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099' }
      )
      coverage(
        c,
        'x64: runtime lookup through SteamInternal_FindOrCreateUserInterface',
        'x64',
        ['SteamInternal_FindOrCreateUserInterface'],
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099' }
      )
      coverage(
        c,
        'x64: SteamInternal_ContextInit is not runtime lookup',
        'x64',
        ['SteamInternal_ContextInit'],
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099' }
      )
    }
  },
  {
    id: 'coverage--eval-x64-null-object-refused-by-bare-accessor',
    run: (c) => {
      coverage(
        c,
        'x64: runtime lookup AND a bare accessor import of the family is a miss (CR-03)',
        'x64',
        [...runtimeLookup, 'SteamHTTP'],
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099' }
      )
      coverage(
        c,
        'x64: a bare accessor of another family does not refuse it',
        'x64',
        [...runtimeLookup, 'SteamUser'],
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099' }
      )
      coverage(
        c,
        'x64: the family spelling follows the accessor table (Matchmaking)',
        'x64',
        [...runtimeLookup, 'SteamMatchmaking'],
        { SteamMatchMaking: 'SteamMatchMaking099' }
      )
    }
  },
  {
    id: 'coverage--eval-x64-null-object-refused-without-lookup-or-flag',
    run: (c) => {
      coverage(
        c,
        'x64: no runtime lookup import is a miss',
        'x64',
        ['SteamAPI_Init'],
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099' }
      )
      const input = {
        arch: 'x64' as const,
        symbols: runtimeLookup,
        requiredInterfaceVersions: {
          SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099'
        },
        versionProblems: []
      }
      for (const flag of [true, false]) {
        c.step(
          'evaluateShimCoverageWith',
          {
            name: `x64 null-object fallback flag ${flag}`,
            ...input,
            x64NullObjectFallback: flag
          },
          evaluateShimCoverageWith(realSets(flag), input)
        )
      }
      c.step('SHIM_X64_NULL_OBJECT_FALLBACK', {}, SHIM_X64_NULL_OBJECT_FALLBACK)
    }
  },
  {
    id: 'coverage--eval-x86-per-version-null-object',
    run: (c) => {
      coverage(
        c,
        'x86: a manifest-backed unserved version (in the x86 null-object list) through runtime lookup is a stub',
        'x86',
        runtimeLookup,
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION003' }
      )
      coverage(
        c,
        'x86: the same version reached by a bare accessor import is a miss',
        'x86',
        [...runtimeLookup, 'SteamHTTP'],
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION003' }
      )
      coverage(
        c,
        'x86: the same version without runtime lookup is a miss',
        'x86',
        ['SteamAPI_Init'],
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION003' }
      )
    }
  },
  {
    id: 'coverage--eval-x86-null-object-refused-for-unknown-version',
    run: (c) => {
      coverage(
        c,
        'x86: a version with no manifest answers NULL and stays a miss, even through runtime lookup',
        'x86',
        runtimeLookup,
        { SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099' }
      )
      const input = {
        arch: 'x86' as const,
        symbols: runtimeLookup,
        requiredInterfaceVersions: {
          SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION003'
        },
        versionProblems: []
      }
      c.step(
        'evaluateShimCoverageWith',
        { name: 'x86 with an empty null-object version set', ...input },
        evaluateShimCoverageWith(
          { ...realSets(true), x86NullObjectVersions: new Set<string>() },
          input
        )
      )
      c.step(
        'evaluateShimCoverageWith',
        { name: 'x86 with the null-object version set absent', ...input },
        evaluateShimCoverageWith(
          { ...realSets(true), x86NullObjectVersions: undefined },
          input
        )
      )
    }
  },
  {
    id: 'coverage--eval-version-problems-appended-last',
    run: (c) => {
      coverage(
        c,
        'problems follow missing symbols and unserved versions, verbatim',
        'x86',
        ['SteamAPI_NoSuchExport', 'SteamUser'],
        { SteamUser: 'SteamUser099' },
        [
          'SteamFriends@unknown-version',
          'SteamUtils@ambiguous(SteamUtils005,SteamUtils008)'
        ]
      )
      coverage(c, 'problems alone', 'x64', ['SteamAPI_Init'], {}, [
        'SteamApps@unknown-version'
      ])
      c.step(
        'isScanVerdictNowCovered',
        {
          name: 'a problem entry is never covered',
          arch: 'x64',
          missingSymbols: ['SteamApps@unknown-version']
        },
        isScanVerdictNowCovered({
          arch: 'x64',
          missingSymbols: ['SteamApps@unknown-version']
        })
      )
    }
  },

  // ----- unservable versions -----------------------------------------------------------------
  {
    id: 'coverage--unservable-find',
    run: (c) => {
      for (const [name, input] of [
        [
          'a served version is never unservable',
          unservable('x64', runtimeLookup, { SteamUser: 'SteamUser023' })
        ],
        [
          'x64, runtime lookup, family not served at all: the designed null-object answer',
          unservable('x64', runtimeLookup, {
            SteamUnifiedMessages: 'STEAMUNIFIEDMESSAGES_INTERFACE_VERSION001'
          })
        ],
        [
          'x64, runtime lookup, family served at another version: skew',
          unservable('x64', runtimeLookup, { SteamFriends: 'SteamFriends099' })
        ],
        [
          'x64, runtime lookup, a non-core family served at another version: skew',
          unservable('x64', runtimeLookup, {
            SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099'
          })
        ],
        [
          'x64 without runtime lookup: answered NULL',
          unservable('x64', ['SteamAPI_Init'], {
            SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099'
          })
        ],
        [
          'x64, family reached by a bare accessor: answered NULL',
          unservable('x64', [...runtimeLookup, 'SteamHTTP'], {
            SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099'
          })
        ],
        [
          'x86, no manifest for the version: answered NULL',
          unservable('x86', runtimeLookup, {
            SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION099'
          })
        ],
        [
          'x86, manifest-backed version, family not served: the designed answer',
          unservable('x86', runtimeLookup, {
            SteamHTTP: 'STEAMHTTP_INTERFACE_VERSION003'
          })
        ],
        [
          'x86, manifest-backed version, family served at another version: skew',
          unservable('x86', runtimeLookup, {
            SteamApps: 'STEAMAPPS_INTERFACE_VERSION007'
          })
        ],
        [
          'two families sharing one version string are listed once, in entry order',
          unservable('x64', ['SteamAPI_Init'], {
            A: 'SteamUser099',
            B: 'SteamUser099',
            C: 'SteamFriends099'
          })
        ]
      ] as const) {
        c.step(
          'findUnservableInterfaceVersions',
          { name, ...input },
          findUnservableInterfaceVersions(input)
        )
      }
    }
  },
  {
    id: 'coverage--unservable-classify',
    run: (c) => {
      for (const [name, input] of [
        [
          'a core family skewed is blocking even when a null object would answer',
          unservable('x64', runtimeLookup, { SteamFriends: 'SteamFriends099' })
        ],
        [
          'a non-core family skewed on x64 through runtime lookup is non-core',
          unservable('x64', runtimeLookup, {
            SteamRemoteStorage: 'STEAMREMOTESTORAGE_INTERFACE_VERSION099'
          })
        ],
        [
          'a version answered NULL is blocking whatever its family',
          unservable('x64', ['SteamAPI_Init'], {
            SteamRemoteStorage: 'STEAMREMOTESTORAGE_INTERFACE_VERSION099'
          })
        ],
        [
          'x86 with no manifest is blocking',
          unservable('x86', runtimeLookup, {
            SteamRemoteStorage: 'STEAMREMOTESTORAGE_INTERFACE_VERSION099'
          })
        ],
        [
          'an unknown family the shim serves no version of is answered by the null object, so it is in neither list',
          unservable('x64', runtimeLookup, {
            SteamNoSuchFamily: 'SteamNoSuchFamily001',
            SteamFriends: 'SteamFriends099'
          })
        ],
        [
          'a family the shim serves no version of is in neither list',
          unservable('x64', runtimeLookup, {
            SteamUnifiedMessages: 'STEAMUNIFIEDMESSAGES_INTERFACE_VERSION001'
          })
        ],
        [
          'blocking and non-core lists keep entry order',
          unservable('x64', runtimeLookup, {
            SteamRemoteStorage: 'STEAMREMOTESTORAGE_INTERFACE_VERSION098',
            SteamUser: 'SteamUser099',
            SteamNetworking: 'SteamNetworking099',
            SteamFriends: 'SteamFriends099'
          })
        ],
        [
          'two families sharing one version string list it once',
          unservable('x64', runtimeLookup, {
            SteamRemoteStorage: 'SharedVersion098',
            SteamNetworking: 'SharedVersion098'
          })
        ],
        ['nothing required', unservable('x86', runtimeLookup, {})]
      ] as const) {
        c.step(
          'classifyUnservableInterfaceVersions',
          { name, ...input },
          classifyUnservableInterfaceVersions(input)
        )
      }
    }
  },

  // ----- runner names ------------------------------------------------------------------------
  {
    id: 'coverage--extract-steam-api-names',
    run: (c) => {
      for (const [name, latin1] of [
        [
          'names among binary noise',
          'MZ\0SteamAPI_InitSafe\0xx SteamAPI_GetHSteamPipe\0ÿSteamAPI_RunCallbacks'
        ],
        [
          'a name needs two characters after the prefix',
          'SteamAPI_ SteamAPI_A SteamAPI_AB SteamAPI_ABC'
        ],
        [
          'digits and underscores are part of a name',
          'SteamAPI_ISteamUser_GetSteamID SteamAPI_Init2_x'
        ],
        ['duplicates collapse', 'SteamAPI_Init SteamAPI_Init SteamAPI_Init'],
        ['lower case prefix is not a name', 'steamapi_init Steamapi_Init'],
        ['no names', 'nothing here'],
        ['empty', '']
      ] as const) {
        c.step(
          'extractSteamApiNames',
          { name, latin1 },
          sorted(extractSteamApiNames(Buffer.from(latin1, 'latin1')))
        )
      }
    }
  },
  {
    id: 'coverage--runner-unserved-exports',
    run: (c) => {
      const runner = [
        'SteamAPI_Init',
        'SteamAPI_InitSafe',
        'SteamAPI_GetHSteamPipe',
        'SteamAPI_GetHSteamUser',
        'SteamAPI_RunCallbacks',
        'SteamAPI_NoSuchExport'
      ]
      const cases: Array<
        [string, Arch, string[], string[] | null | undefined]
      > = [
        [
          'x86, no original exports: every unserved runner name',
          'x86',
          runner,
          undefined
        ],
        ['x86, original exports null', 'x86', runner, null],
        [
          'x86, narrowed to names the original exports',
          'x86',
          runner,
          ['SteamAPI_Init', 'SteamAPI_InitSafe', 'SteamAPI_GetHSteamPipe']
        ],
        ['x86, original exports empty: nothing survives', 'x86', runner, []],
        ['x64, no original exports', 'x64', runner, undefined],
        [
          'x64, narrowed',
          'x64',
          runner,
          ['SteamAPI_InitSafe', 'SteamAPI_NoSuchExport']
        ],
        ['no runner names', 'x86', [], undefined]
      ]
      for (const [name, arch, runnerNames, originalExports] of cases) {
        c.step(
          'findRunnerUnservedExports',
          { name, arch, runnerNames, originalExports: originalExports ?? null },
          findRunnerUnservedExports({
            arch,
            runnerNames: new Set(runnerNames),
            originalExports: originalExports
              ? new Set(originalExports)
              : originalExports
          })
        )
      }
    }
  },

  // ----- the export-set version --------------------------------------------------------------
  {
    id: 'coverage--export-set-version',
    run: (c) => {
      const base = () => ({
        x86ExportedSymbols: SHIM_EXPORTED_SYMBOLS,
        x64ExportedSymbols: SHIM64_EXPORTED_SYMBOLS,
        x86ServedVersions: shimServedInterfaceVersions(),
        x64ServedVersions: shim64ServedInterfaceVersions(),
        x64NullObjectFallback: SHIM_X64_NULL_OBJECT_FALLBACK,
        x86NullObjectVersions: new Set(SHIM86_NULL_OBJECT_VERSIONS)
      })
      c.step('SHIM_EXPORT_SET_VERSION', {}, SHIM_EXPORT_SET_VERSION)
      c.step(
        'computeExportSetVersion',
        { name: 'the real inputs' },
        computeExportSetVersion(base())
      )
      c.step(
        'computeExportSetVersion',
        { name: 'one symbol added to a copy of the x86 exports' },
        computeExportSetVersion({
          ...base(),
          x86ExportedSymbols: {
            ...SHIM_EXPORTED_SYMBOLS,
            SteamAPI_AddedForTest: true
          }
        })
      )
      c.step(
        'computeExportSetVersion',
        { name: 'one symbol added to a copy of the x64 exports' },
        computeExportSetVersion({
          ...base(),
          x64ExportedSymbols: {
            ...SHIM64_EXPORTED_SYMBOLS,
            SteamAPI_AddedForTest: true
          }
        })
      )
      c.step(
        'computeExportSetVersion',
        { name: 'one served version added on x86' },
        computeExportSetVersion({
          ...base(),
          x86ServedVersions: new Map([
            ...shimServedInterfaceVersions(),
            ['SteamUser099', { family: 'SteamUser', mode: 'wire' as const }]
          ])
        })
      )
      c.step(
        'computeExportSetVersion',
        { name: 'a served version changing mode' },
        computeExportSetVersion({
          ...base(),
          x64ServedVersions: new Map(
            [...shim64ServedInterfaceVersions()].map(([v, s]) => [
              v,
              v === 'SteamNetworking005' ? { ...s, mode: 'wire' as const } : s
            ])
          )
        })
      )
      c.step(
        'computeExportSetVersion',
        { name: 'the x64 null-object flag off' },
        computeExportSetVersion({ ...base(), x64NullObjectFallback: false })
      )
      c.step(
        'computeExportSetVersion',
        { name: 'no x86 null-object versions (the optional field absent)' },
        computeExportSetVersion({ ...base(), x86NullObjectVersions: undefined })
      )
      c.step(
        'computeExportSetVersion',
        { name: 'an empty x86 null-object set equals the absent field' },
        computeExportSetVersion({
          ...base(),
          x86NullObjectVersions: new Set<string>()
        })
      )
    }
  },

  // ----- isScanVerdictNowCovered -------------------------------------------------------------
  {
    id: 'coverage--scan-verdict-now-covered',
    run: (c) => {
      const vectors: Array<[string, Arch, string[]]> = [
        ['an x86 miss the x86 shim now exports', 'x86', ['SteamAPI_Init']],
        [
          'an x86 miss of a version the x86 shim now serves',
          'x86',
          ['SteamUser023']
        ],
        [
          'an x86 miss of an x64-only symbol is not covered (CR-01)',
          'x86',
          [X64_ONLY_SYMBOL]
        ],
        [
          'the same x64-only symbol is covered on x64',
          'x64',
          [X64_ONLY_SYMBOL]
        ],
        [
          'an x86-only served version is not covered on x64',
          'x64',
          ['SteamUser016']
        ],
        [
          'an unknown-version entry is never covered',
          'x86',
          ['SteamUser@unknown-version']
        ],
        [
          'an ambiguous entry is never covered',
          'x64',
          ['SteamUser@ambiguous(SteamUser016,SteamUser020)']
        ],
        [
          'one uncovered entry among covered ones',
          'x86',
          ['SteamAPI_Init', 'SteamAPI_NoSuchExport']
        ],
        ['all entries covered', 'x64', ['SteamAPI_Init', 'SteamUser023']],
        ['no entries', 'x86', []],
        [
          'inherited object keys are never covered',
          'x64',
          ['toString', 'constructor']
        ]
      ]
      for (const [name, arch, missingSymbols] of vectors) {
        c.step(
          'isScanVerdictNowCovered',
          { name, arch, missingSymbols },
          isScanVerdictNowCovered({ arch, missingSymbols })
        )
      }
    }
  },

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
  },
  {
    id: 'coverage--core-startup-families-table',
    run: (c) => {
      c.step(
        'CORE_STARTUP_FAMILIES',
        {},
        sorted(Object.keys(CORE_STARTUP_FAMILIES))
      )
    }
  },
  {
    id: 'coverage--shim-tables',
    run: (c) => {
      const served = (
        map: ReadonlyMap<string, { family: string; mode: string }>
      ) =>
        [...map.entries()]
          .map(([version, s]) => [version, s.family, s.mode])
          .sort(([a], [b]) => ((a ?? '') < (b ?? '') ? -1 : 1))
      c.step(
        'shimServedInterfaceVersions',
        {},
        served(shimServedInterfaceVersions())
      )
      c.step(
        'shim64ServedInterfaceVersions',
        {},
        served(shim64ServedInterfaceVersions())
      )
      c.step(
        'SHIM86_NULL_OBJECT_VERSIONS',
        {},
        sorted(SHIM86_NULL_OBJECT_VERSIONS)
      )
      c.step(
        'SHIM_EXPORTED_SYMBOLS',
        {},
        sorted(Object.keys(SHIM_EXPORTED_SYMBOLS))
      )
      const x64 = sorted(Object.keys(SHIM64_EXPORTED_SYMBOLS))
      c.step(
        'SHIM64_EXPORTED_SYMBOLS',
        { digest: 'sha256 of the sorted names joined by a newline' },
        { count: x64.length, sha256: sha256(x64.join('\n')) }
      )
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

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
