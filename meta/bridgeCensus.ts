/**
 * Phase 51 Plan 18 (D-51-15): the closing measurement -- re-runs the
 * research session's one-shot owned-Windows-library import census against
 * whatever coverage the build actually SHIPS, on demand, forever. No
 * threshold is pre-set: the tool reports N of M titles routed to the
 * bridge, with every miss classified. Amended 2026-10-23 (quick 261023-oq7):
 * "routed" follows the live resolver (scan-miss titles are placed and
 * launched anyway); "covered" is the old routed meaning and the D-51-15
 * coverage verdict. Amended 2026-10-24 (quick 261024-f0w): "verified" means
 * the helper logged a HELLO for the appid AND the game's own Unity
 * Player.log shows no Steam-init failure; the allowlist's playVerified
 * record is shown separately as "Play recorded (allowlist)".
 * Amended 2026-10-24 (quick 261024-uir): a steam_api*.dll that is the GameLib
 * shim still means "a steam_api ships" -- the original is read from its
 * .gamelib-orig backup, else from the persisted bridge.scan verdict, else the
 * row is 'unconfirmed' (routed, never covered); it is never 'no-steam-api'.
 *
 * Two halves, same split as `captureShellScrollback.ts`/
 * `extractProtonInventory.ts`:
 *
 *  - The CLASSIFIER (`classifyCensusTitle`, `summarizeCensus`) is pure and
 *    unit-tested against fixture inputs -- no filesystem, no scan spawn.
 *    Its coverage dependency (`CensusCoverageDeps`) is the Rust
 *    `gamelib-steambridge-cli`'s answer (Phase 95 plan 12: the interface-version
 *    pool, the required versions and the shim coverage are `coverage_evaluate`),
 *    so a census result can never silently diverge from what install/launch
 *    would actually decide. The unit tests inject answers recorded from that CLI.
 *  - The CLI DRIVER (`findBridgeBottles` down to `main`) is operator-run,
 *    read-only, and NEVER unit-tested with a real filesystem -- exercised live
 *    via `pnpm bridge-census` (this plan's second `<verify>` line). It
 *    enumerates `appmanifest_*.acf` across the shared and per-game bridge
 *    bottles, finds each title's own exe, reads its steam_api import table
 *    (`scan_steam_api_imports`), and classifies.
 *
 * Exe selection (quick 261024-f0w): every candidate exe is import-scanned and the
 * one whose arch matches the persisted `steam_metadata.json`
 * `<appId>.bridge.scan.arch` verdict (what install scanned and launch ran) is
 * chosen -- a dual-arch title (AoD.exe x86 + AoD64.exe x64) is no longer
 * measured by whichever exe walks first. With no verdict the first importer
 * is kept and the row's detail says the arch is unconfirmed.
 *
 * T-51-39 (mitigate, low): a row ever printed or returned contains ONLY
 * appid/name/installdir/arch/class/detail/playRecorded/evidence/
 * evidenceDetail -- never a full filesystem path
 * under the user's HOME, and never any other ACF field (no account data).
 * `CensusTitleInput.installdir` is always the bare ACF `installdir` value
 * (a folder NAME, e.g. "Avernum 6"), never the resolved absolute install
 * path -- the absolute path is used internally to find and scan the exe and
 * is never threaded into a `CensusRow`.
 * Quick 261024-uir: persisted `missingSymbols` are filtered to path-free strings
 * (no '/' or '\\', at most 128 chars) before they can reach `detail`.
 *
 * Two-profile rule (CLAUDE.md, gamelib-conventions SKILL.md "Fake-HOME isolation"), Phase 95 plan 12.
 * Every spawn this tool makes is a Rust CLI -- `gamelib-steambridge-cli`
 * (`gamelibSteambridgeCli.ts`), `gamelib-scan-cli` (`gamelibScanCli.ts`) or
 * `gamelib-steamfiles-cli` (`gamelibSteamfilesCli.ts`) -- spawned argv-form under
 * its own FRESH `createFakeHomeProfile()` with every input an explicit path in
 * its argument: that is the isolated half. The census spawns no objdump; the
 * steam_api import table comes from scan-cli's `scan_steam_api_imports`, so
 * this tool is held to the same no-objdump rule as the app
 * (`scannerPortComplete.test.ts`).
 * The declared real-profile arm (named here because the convention asks every
 * real-profile arm to name itself in its own docblock) is not a spawn: this
 * tool's entire purpose is READING the OPERATOR'S REAL, populated CrossOver
 * bottles (their `appmanifest_*.acf`, install trees, `.gamelib-orig` backups,
 * Unity `Player.log` files and the app log) and the persisted
 * `steam_metadata.json` verdict, read-only -- an isolated fake HOME would have
 * nothing to census, and there is no other way to census a real library.
 *
 * Phase 75 (P75-C): bottle ACF reads go through `gamelib-steamfiles-cli`, no VDF parser here.
 *
 * Phase 63 (D-01, D-09): the Steam DRM read goes through `gamelibScanCli.ts`.
 *
 * Imports: only `node:*` builtins and the CLI helpers above. It imports none
 * of the TypeScript bridge modules the bridge port deletes (`importParse.ts`,
 * `interfaceVersions.ts`, `shimCoverage.ts`, `managedImports.ts`, the
 * `bridgeScan.ts` walks), and since 97.1-02 not `drm/drmTrace.ts` either: the
 * DRM trace grammar is read by the Rust `drm_evidence` op. This keeps
 * `pnpm bridge-census` (`node meta/runTs.cjs --bundle --platform=node
 * --target=node21 meta/bridgeCensus.ts`) bundleable standalone.
 *
 * Amended Phase 56 (D-15/D-16): a `.bind` title runs in steamclient-layer DRM
 * mode, so its verified evidence is the `[bridge-drm]` anchor plus role=game
 * lsteamclient trace lines, never a HELLO. 97.1-02: those lines are read by
 * the `drm_evidence` op, which takes the census's log file paths and sizes
 * (never log text) and reads each file itself.
 *
 * Repo-relative reads use `process.cwd()`, NOT `__dirname` -- `runTs.cjs`
 * bundles this file into a private `mkdtempSync` tmpdir and runs it from
 * there, so `__dirname` resolves outside the repo (the same `captureShell
 * Scrollback.ts`/`checkBuildBinMirror.ts`/`genI18nGateScope.ts` convention).
 * `pnpm` runs package scripts with the repo root as cwd.
 */

import {
  closeSync,
  existsSync,
  lstatSync,
  openSync,
  readdirSync,
  readFileSync,
  readSync,
  realpathSync,
  statSync
} from 'node:fs'
import { homedir } from 'node:os'
import { basename, dirname, join } from 'node:path'

import { assertScanCliPresent, runScanCliSync } from './gamelibScanCli'
import {
  assertSteamfilesCliPresent,
  runSteamfilesCliSync
} from './gamelibSteamfilesCli'
import type { ScanResult } from '../src/backend/storeManagers/steam/localFiles/steamFilesTypes'
import {
  assertSteambridgeCliPresent,
  runSteambridgeCliSync,
  type CoverageEvaluateArgs,
  type CoverageEvaluateResult,
  type DrmEvidence,
  type DrmEvidenceResult,
  type DrmSegmentLocation,
  type ParsedBridgeVerdict,
  type SteambridgeCliArgsFor,
  type SteambridgeCliOp,
  type SteambridgeCliResultFor,
  type SteambridgeCliRun
} from './gamelibSteambridgeCli'

/** Capture group `n` of a regex match whose pattern makes the group
 * mandatory. A missing group means the pattern and its caller disagree, so it
 * throws rather than defaulting. */
function capture(m: RegExpMatchArray, n: number): string {
  const value = m[n]
  if (value === undefined) {
    throw new Error(`bridgeCensus: regex capture group ${String(n)} missing`)
  }
  return value
}

/** Element `i` of an array that is parallel to a sibling array of equal
 * length; a short array fails loudly. */
function parallelAt<T>(arr: readonly T[], i: number, what: string): T {
  const value = arr[i]
  if (value === undefined) {
    throw new Error(`bridgeCensus: ${what}[${String(i)}] missing`)
  }
  return value
}

// ---------------------------------------------------------------------------
// Pure classifier
// ---------------------------------------------------------------------------

export type CensusClass =
  | 'bridge'
  | 'no-steam-api'
  | 'win64-no-shim'
  | 'missing-symbols'
  | 'unknown-version'
  | 'known-bad'
  | 'no-binary'
  | 'unconfirmed'

/** T-51-39: the ONLY fields a row may ever carry -- never a path, never an
 * account field. */
export interface CensusRow {
  appid: string
  name: string
  installdir: string
  arch: 'x86' | 'x64' | 'none'
  class: CensusClass
  detail: string
  /** True only when the title is routed AND its allowlist seed entry carries
   * a playVerified record. That record is NOT proof the bridge ran the game
   * (it cites Mac Steam In-Game status, which the helper's own SteamAPI_Init
   * produces), so it is shown as "Play recorded (allowlist)", never verified. */
  playRecorded: boolean
  /** 'verified' = HELLO for this appid AND a found, clean game log. */
  evidence: 'verified' | 'unverified' | 'init-failed'
  /** A Steam symbol name or a short fixed reason; never a path or log line. */
  evidenceDetail: string
}

export interface BridgeEvidence {
  status: 'verified' | 'unverified' | 'init-failed'
  detail: string
}

/** Quick 261024-uir: where a steam_api*.dll found in the install tree came
 * from. 'original' = a non-shim file on disk; 'shim-backed' = the GameLib
 * shim with a valid non-shim `.gamelib-orig` beside it; 'shim-only' = the shim
 * with no usable backup. */
export type RuntimeDllProvenance = 'original' | 'shim-backed' | 'shim-only'

export type RuntimeDllName = 'steam_api.dll' | 'steam_api64.dll'

/** Quick 261024-uir: the persisted `<appId>.bridge.scan` verdict, mirroring
 * `bridgeScanVerdictSchema` without importing it (zero-backend-import). */
export interface PersistedScanVerdict {
  status: 'clean' | 'miss'
  arch: 'x86' | 'x64'
  missingSymbols: string[]
  interfaceVersions: Record<string, string>
}

/** The steam_api import table of one exe, as `scan_steam_api_imports` reads it. */
export interface ImportTable {
  dll: string | null
  arch: 'x86' | 'x64' | 'none'
  symbols: string[]
  conflict: boolean
}

/** The marker the live path records for a steam_api*.dll the exe loads at runtime. */
function runtimeLoadedSteamApiMarker(
  dll: 'steam_api.dll' | 'steam_api64.dll'
): string {
  return `${dll}@runtime-loaded`
}

/** What the CLI's `managed_partition` answers. */
export interface ManagedPartition {
  required: string[]
  unservedFamilyCount: number
}

/** Structural twin of the CLI's `managed_scan` answer (`unparsed` optional
 * so fixtures stay small). */
export type CensusManaged =
  | {
      kind: 'mono'
      assemblies: number
      unparsed?: number
      symbols: string[]
      versionStrings: string[]
    }
  | { kind: 'il2cpp'; reason: 'il2cpp: not scanned' }
  | { kind: 'none' }

const RUNTIME_DLL_ARCH: Record<RuntimeDllName, 'x86' | 'x64'> = {
  'steam_api.dll': 'x86',
  'steam_api64.dll': 'x64'
}

export interface CensusTitleInput {
  appid: string
  name: string
  installdir: string
  /** The seed entry carries a `playVerified` record (live evidence). */
  playVerified?: boolean
  /** A steam_api*.dll ships in the install tree although the launch exe's
   * import table has no steam_api entry -- the exe loads it at runtime. Set
   * for a non-shim file OR a shim whose `.gamelib-orig` backup is the game's
   * original. Same signal the live path records as `<dll>@runtime-loaded`. */
  runtimeLoadedDll?: 'steam_api.dll' | 'steam_api64.dll' | null
  /** Quick 261024-uir: the install tree's only steam_api*.dll is the GameLib
   * shim with no `.gamelib-orig` backup. `persistedScan` is the persisted
   * bridge.scan verdict when one exists, else null. Never 'no-steam-api'. */
  shimOnlyRuntimeDll?: {
    dll: 'steam_api.dll' | 'steam_api64.dll'
    persistedScan: PersistedScanVerdict | null
  } | null
  /** Quick 261024-br4: the chosen exe's Steam DRM scan (`peSteamDrm.ts`).
   * `null`/absent when not scanned or the PE did not parse (not CEG). */
  steamDrm?: { cegMarkers: string[]; hasBindSection: boolean } | null
  /** Quick 261024-f0w: set when the chosen exe's arch was not confirmed by a
   * persisted install verdict (dual-arch install). Appended to `detail`;
   * names an arch, never a path. */
  archNote?: string
  /** Quick 261024-f0w: the live-log evidence verdict; absent reads as
   * 'unverified' / 'evidence not collected'. */
  evidence?: BridgeEvidence
  /** D-53-10: the arch the chosen exe launches as (AnyCPU without
   * 32BITREQUIRED/32BITPREFERRED is x64). Reported on rows whose exe imports
   * no steam_api statically, instead of 'none'. */
  launchArch?: 'x86' | 'x64' | null
  /** D-53-04: the Mono / IL2CPP managed scan of the chosen exe's `_Data`
   * dir (the shared `scanManagedSteamApi`). Absent reads as 'none'. */
  managed?: CensusManaged | null
  /** D-53-12: importer PEs (UE Shipping exe, Grim Dawn-style engine dlls)
   * that import the runtime-loaded dll's arch, merged by the driver. Used
   * when the launch exe itself imports no steam_api (arch 'none'). */
  importerEvidence?: {
    symbols: string[]
    dllVersions: string[]
    exeVersions: string[]
  } | null
  /** `null` when no scannable PE exe (with or without a steam_api import)
   * was found anywhere under the title's installdir at all. */
  exe: {
    arch: 'x86' | 'x64' | 'none'
    symbols: string[]
    dllVersions: string[]
    exeVersions: string[]
  } | null
}

/** Injectable coverage dependencies -- backed by the REAL, shipped Rust code
 * (`gamelib-steambridge-cli`) the live bridge uses. Tests override them with
 * answers recorded from that CLI, or `x64ShimBuilt: () => false` to exercise
 * the 'win64-no-shim' structural case, since the real x64 set has been
 * non-empty since 51-15's D-51-13 GO. */
export interface CensusCoverageDeps {
  /** The interface-version pool, the required versions and the shim coverage
   * (the CLI's `coverage_evaluate`). */
  coverageEvaluate: (args: CoverageEvaluateArgs) => CoverageEvaluateResult
  /** The managed imports the shim must cover for `arch`, and the count of the
   * ones of a family it does not serve (`managed_partition`). */
  partitionManagedImports: (
    names: string[],
    arch: 'x86' | 'x64'
  ) => ManagedPartition
  /** True when the x64 shim exports anything at all (`shim_exports`). */
  x64ShimBuilt: () => boolean
}

/** The coverage dependencies over one CLI runner. */
export function makeCoverageDeps(run: SteambridgeCliRun): CensusCoverageDeps {
  return {
    coverageEvaluate: (args) => run('coverage_evaluate', args),
    partitionManagedImports: (names, arch) =>
      run('managed_partition', { names, arch }),
    x64ShimBuilt: () => run('shim_exports', { arch: 'x64' }).count > 0
  }
}

export const DEFAULT_COVERAGE_DEPS: CensusCoverageDeps = makeCoverageDeps(
  runSteambridgeCliSync
)

/**
 * Pure classifier. Composes the CLI's `coverage_evaluate` (version pool,
 * required versions, shim coverage) -- the exact Rust the real install-time
 * placement check runs -- so a census verdict can never silently diverge
 * from what a real install/launch would decide.
 *
 * Precedence (each branch is mutually exclusive with the ones below it):
 *  0. `steamDrm.cegMarkers` non-empty -> 'known-bad' with detail exactly
 *     'drm-wrapped' (quick 261024-br4), classified regardless of what its
 *     exe looks like -- the same signal the live resolver routes to the
 *     bottle (`verdict.drm === 'ceg'`). This is the only known-bad row: quick
 *     261205-ugd retired the bundled known-bad list.
 *  2. `exe === null` -> 'no-binary' (nothing scannable was found at all).
 *  3. `exe.arch === 'none'` (an exe WAS found, but imports nothing from
 *     `steam_api(64)?.dll`): when a steam_api*.dll ships in the install tree
 *     (`runtimeLoadedDll`) -> 'missing-symbols' with the live path's
 *     `<dll>@runtime-loaded` marker (the exe loads it at runtime, so the
 *     import table proves nothing). Quick 261024-uir: a placed GameLib shim
 *     still means "a steam_api ships" -- with a `.gamelib-orig` backup the row
 *     is the original's (`runtimeLoadedDll`); with no backup but a persisted
 *     bridge.scan verdict (`shimOnlyRuntimeDll.persistedScan`) -> 'missing-
 *     symbols' carrying the marker and the persisted symbols; with neither ->
 *     'unconfirmed' (routed, never covered, never play-recorded). Only a tree
 *     with no steam_api*.dll at all -> 'no-steam-api', routed but labelled so
 *     it is never mistaken for a coverage proof.
 *  4. `arch === 'x64'` and the x64 export set is structurally empty ->
 *     'win64-no-shim', without ever calling into coverage resolution --
 *     there is nothing to evaluate against.
 *  5. Any unresolved interface-version family (`coverage_evaluate`'s
 *     `problems`, e.g. `"SteamUser@unknown-version"` or
 *     `"SteamUser@ambiguous(...)"`) -> 'unknown-version', carrying every
 *     problem string verbatim.
 *  6. Any symbol/version `coverage_evaluate` reports missing ->
 *     'missing-symbols', carrying the list verbatim.
 *  7. Otherwise -> 'bridge'.
 *
 * After classification, a SteamStub `.bind` section (`steamDrm.hasBindSection`)
 * appends a suffix to `detail` on every non-known-bad row. `.bind` rows launch
 * in steamclient-layer DRM mode (Phase 56 D-12); the class is still the
 * TCP-bridge coverage verdict and is informational for these rows. Known-bad
 * (CEG) rows are unchanged, and no `CensusRow` key is added (T-51-39).
 */
export function classifyCensusTitle(
  input: CensusTitleInput,
  deps: CensusCoverageDeps = DEFAULT_COVERAGE_DEPS
): CensusRow {
  let row = classifyCensusTitleCore(input, deps)
  if (input.archNote) {
    const note = input.archNote
    row = { ...row, detail: row.detail ? `${row.detail}; ${note}` : note }
  }
  row = withManagedNote(input, row, deps)
  if (input.steamDrm?.hasBindSection && row.class !== 'known-bad') {
    const note = 'SteamStub .bind: routed to DRM mode (steamclient-layer)'
    return { ...row, detail: row.detail ? `${row.detail}; ${note}` : note }
  }
  return row
}

/** The arch the title's managed names are served against: the row's own arch,
 * else the runtime-loaded dll's. */
function managedArchFor(
  input: CensusTitleInput,
  rowArch: CensusRow['arch']
): 'x86' | 'x64' | null {
  if (rowArch !== 'none') return rowArch
  return input.runtimeLoadedDll
    ? RUNTIME_DLL_ARCH[input.runtimeLoadedDll]
    : null
}

/** D-53-04: a Mono row's detail appends the lazy unserved-family count; an
 * IL2CPP row says it was not scanned. Fixed strings and counts only. */
function withManagedNote(
  input: CensusTitleInput,
  row: CensusRow,
  deps: CensusCoverageDeps
): CensusRow {
  const managed = input.managed
  if (!managed || row.class === 'known-bad' || row.class === 'no-binary') {
    return row
  }
  let note = ''
  if (managed.kind === 'il2cpp') {
    note = managed.reason
  } else if (managed.kind === 'mono') {
    const arch = managedArchFor(input, row.arch)
    if (arch) {
      const { unservedFamilyCount } = deps.partitionManagedImports(
        managed.symbols,
        arch
      )
      if (unservedFamilyCount > 0) {
        note = `+${unservedFamilyCount} unserved-family imports (lazy)`
      }
    }
  }
  if (!note) return row
  return { ...row, detail: row.detail ? `${row.detail}; ${note}` : note }
}

function classifyCensusTitleCore(
  input: CensusTitleInput,
  deps: CensusCoverageDeps
): CensusRow {
  const base = {
    appid: input.appid,
    name: input.name,
    installdir: input.installdir
  }
  const withFlags = (
    row: Omit<CensusRow, 'playRecorded' | 'evidence' | 'evidenceDetail'>
  ): CensusRow => ({
    ...row,
    playRecorded:
      input.playVerified === true &&
      (row.class === 'bridge' || row.class === 'no-steam-api'),
    ...(row.class === 'known-bad' && input.evidence?.status === 'verified'
      ? {
          // 53-11: a known-bad row is never verified.
          evidence: 'unverified' as const,
          evidenceDetail: `known-bad: ${row.detail}`
        }
      : {
          evidence: input.evidence?.status ?? 'unverified',
          evidenceDetail: input.evidence?.detail ?? 'evidence not collected'
        })
  })

  if (input.steamDrm && input.steamDrm.cegMarkers.length > 0) {
    return withFlags({
      ...base,
      arch: input.exe?.arch ?? 'none',
      class: 'known-bad',
      detail: 'drm-wrapped'
    })
  }

  if (input.exe === null) {
    return withFlags({
      ...base,
      arch: 'none',
      class: 'no-binary',
      detail: 'no scannable PE executable found under installdir'
    })
  }

  const { arch, symbols, dllVersions, exeVersions } = input.exe

  const launchArch = input.launchArch ?? 'none'
  if (arch === 'none') {
    if (input.runtimeLoadedDll) {
      // D-53-12: the same evidence rule as shimGenerate -- importer PEs or
      // managed required names make the title evaluable; neither leaves the
      // runtime-loaded marker.
      const rtArch = RUNTIME_DLL_ARCH[input.runtimeLoadedDll]
      const managedReq =
        input.managed?.kind === 'mono'
          ? deps.partitionManagedImports(input.managed.symbols, rtArch).required
          : []
      const importer = input.importerEvidence ?? null
      if (importer === null && managedReq.length === 0) {
        return withFlags({
          ...base,
          arch: launchArch,
          class: 'missing-symbols',
          detail: runtimeLoadedSteamApiMarker(input.runtimeLoadedDll)
        })
      }
      return evaluate(
        withFlags,
        base,
        deps,
        rtArch,
        [...new Set([...(importer?.symbols ?? []), ...managedReq])],
        importer?.dllVersions ?? [],
        importer?.exeVersions ?? [],
        input.managed?.kind === 'mono' ? input.managed.versionStrings : null
      )
    }
    if (input.shimOnlyRuntimeDll) {
      const { dll, persistedScan } = input.shimOnlyRuntimeDll
      if (persistedScan) {
        const marker = runtimeLoadedSteamApiMarker(dll)
        const base2 = `${marker}; shim placed over the original, no .gamelib-orig backup -- persisted bridge.scan`
        // A clean verdict still reads missing-symbols: the census never
        // evaluates importer PEs, so the unshimmed original classifies the
        // same way (marker miss). Keeps output independent of launch history.
        const detail =
          persistedScan.status === 'miss'
            ? (() => {
                const list = persistedScan.missingSymbols.filter(
                  (m) => m !== marker
                )
                return list.length > 0
                  ? `${base2} miss: ${list.join(', ')}`
                  : `${base2} miss`
              })()
            : `${base2} clean (importer coverage not re-measured by the census)`
        return withFlags({
          ...base,
          arch: launchArch,
          class: 'missing-symbols',
          detail
        })
      }
      return withFlags({
        ...base,
        arch: launchArch,
        class: 'unconfirmed',
        detail: `${dll} in the install tree is the GameLib shim; no .gamelib-orig backup and no persisted bridge.scan verdict -- original unconfirmed`
      })
    }
    return withFlags({
      ...base,
      arch: 'none',
      class: 'no-steam-api',
      detail:
        'launch exe imports no steam_api and none ships in the install tree'
    })
  }

  const managedReq =
    input.managed?.kind === 'mono'
      ? deps.partitionManagedImports(input.managed.symbols, arch).required
      : []
  return evaluate(
    withFlags,
    base,
    deps,
    arch,
    [...new Set([...symbols, ...managedReq])],
    dllVersions,
    exeVersions,
    input.managed?.kind === 'mono' ? input.managed.versionStrings : null
  )
}

/** The shared tail of the classifier: structural x64 gap, interface-version
 * resolution and coverage (the CLI's `coverage_evaluate`; managed constants
 * alone form the pool, 53-05). */
function evaluate(
  withFlags: (
    row: Omit<CensusRow, 'playRecorded' | 'evidence' | 'evidenceDetail'>
  ) => CensusRow,
  base: { appid: string; name: string; installdir: string },
  deps: CensusCoverageDeps,
  arch: 'x86' | 'x64',
  symbols: string[],
  dllVersions: string[],
  exeVersions: string[],
  managedVersions: string[] | null
): CensusRow {
  if (arch === 'x64' && !deps.x64ShimBuilt()) {
    return withFlags({
      ...base,
      arch: 'x64',
      class: 'win64-no-shim',
      detail: 'no Win64 shim capability built (SHIM64 export set empty)'
    })
  }

  // The CLI selects the pool (managed constants alone form it when there are
  // any, 53-05), resolves the required versions and evaluates the coverage.
  const coverage = deps.coverageEvaluate({
    arch,
    symbols,
    pool: { managedVersions, dllVersions, exeVersions }
  })

  if (coverage.problems.length > 0) {
    return withFlags({
      ...base,
      arch,
      class: 'unknown-version',
      detail: coverage.problems.join(', ')
    })
  }

  if (coverage.missingSymbols.length > 0) {
    return withFlags({
      ...base,
      arch,
      class: 'missing-symbols',
      detail: coverage.missingSymbols.join(', ')
    })
  }

  return withFlags({ ...base, arch, class: 'bridge', detail: '' })
}

export interface JudgedSymbols {
  appid: string
  arch: 'x86' | 'x64' | 'none'
  symbols: string[]
}

const X86_MODERN_OR_FLAT = [
  'SteamInternal_SteamAPI_Init',
  'SteamInternal_ContextInit',
  'SteamInternal_FindOrCreate',
  'SteamInternal_GameServer_Init',
  'SteamAPI_ISteam'
]

/** D-53-09: the x86-launch titles whose judged symbols need the modern
 * SteamInternal_* family or the flat API. Pure. This is the NEED measurement
 * (the todo's unblock trigger): it ignores what the shim exports. */
export function countX86ModernOrFlat(items: JudgedSymbols[]): {
  count: number
  appids: string[]
} {
  const appids = items
    .filter(
      (i) =>
        i.arch === 'x86' &&
        i.symbols.some((sym) =>
          X86_MODERN_OR_FLAT.some((prefix) => sym.startsWith(prefix))
        )
    )
    .map((i) => i.appid)
  return { count: appids.length, appids: [...new Set(appids)].sort() }
}

/** quick 261120-rdo: the coverage-aware companion of countX86ModernOrFlat. An
 * x86 title counts only when at least one of its modern-or-flat symbols is NOT
 * in the given x86 export table (default: the shipped x86 shim's, asked of the
 * CLI's `shim_exports` for just the candidate symbols), so a title the x86 shim
 * now fully covers drops out. */
export function countX86ModernOrFlatUnexported(
  items: JudgedSymbols[],
  exported?: Readonly<Record<string, true>>,
  run: SteambridgeCliRun = runSteambridgeCliSync
): { count: number; appids: string[] } {
  const isModernOrFlat = (sym: string): boolean =>
    X86_MODERN_OR_FLAT.some((prefix) => sym.startsWith(prefix))
  const x86 = items.filter((i) => i.arch === 'x86')
  const candidates = [
    ...new Set(x86.flatMap((i) => i.symbols.filter(isModernOrFlat)))
  ]
  const exportedSet = new Set<string>(
    exported
      ? Object.keys(exported)
      : candidates.length > 0
        ? run('shim_exports', { arch: 'x86', symbols: candidates }).exported
        : []
  )
  const appids = x86
    .filter((i) =>
      i.symbols.some((sym) => isModernOrFlat(sym) && !exportedSet.has(sym))
    )
    .map((i) => i.appid)
  return { count: appids.length, appids: [...new Set(appids)].sort() }
}

/** Rows the live resolver sends to the bridge (amended 2026-10-23, quick
 * 261023-oq7): every class except win64-no-shim, no-binary (counted
 * conservatively as not routed) and known-bad (every known-bad row is the
 * CEG 'drm-wrapped' row since quick 261205-ugd). Quick
 * 261024-uir: 'unconfirmed' IS routed -- a placed shim is the live path's own
 * evidence of bridge routing -- but is never covered. */
function isRoutedToBridge(row: CensusRow): boolean {
  return (
    row.class !== 'win64-no-shim' &&
    row.class !== 'no-binary' &&
    row.class !== 'known-bad'
  )
}

/**
 * routed = what the resolver sends to the bridge (see `isRoutedToBridge`),
 * which now includes scan-miss titles that are placed and launched anyway. covered = class 'bridge' or 'no-steam-api': the shim
 * fully covers the title's symbols (static scan), the D-51-15 coverage
 * verdict ('unconfirmed', quick 261024-uir, is routed but never covered).
 * verified = rows whose evidence is 'verified' (HELLO + clean game
 * log, or for DRM-mode rows the anchor + role=game trace evidence). playRecorded = the allowlist's playVerified record, kept apart. A
 * 'no-binary' row never counts as routed or covered, but it DOES count
 * toward `total`.
 */
export function summarizeCensus(rows: CensusRow[]): {
  routed: number
  covered: number
  verified: number
  initFailed: number
  unverified: number
  playRecorded: number
  total: number
  steamworksUsing: number
  verifiedSteamworksUsing: number
  majority: boolean
  byClass: Record<string, number>
} {
  const byClass: Record<string, number> = {}
  let routed = 0
  let covered = 0
  let verified = 0
  let initFailed = 0
  let unverified = 0
  let playRecorded = 0
  let steamworksUsing = 0
  let verifiedSteamworksUsing = 0

  for (const row of rows) {
    byClass[row.class] = (byClass[row.class] ?? 0) + 1
    // D-53-14: the majority denominator. known-bad and win64-no-shim rows
    // DO use Steamworks, so they stay in; no-steam-api / no-binary do not.
    if (row.class !== 'no-steam-api' && row.class !== 'no-binary') {
      steamworksUsing++
      if (row.evidence === 'verified') verifiedSteamworksUsing++
    }
    if (isRoutedToBridge(row)) {
      routed++
    }
    if (row.class === 'bridge' || row.class === 'no-steam-api') {
      covered++
    }
    if (row.evidence === 'verified') {
      verified++
    } else if (row.evidence === 'init-failed') {
      initFailed++
    } else {
      unverified++
    }
    if (row.playRecorded) {
      playRecorded++
    }
  }

  return {
    routed,
    covered,
    verified,
    initFailed,
    unverified,
    playRecorded,
    total: rows.length,
    steamworksUsing,
    verifiedSteamworksUsing,
    majority: verifiedSteamworksUsing * 2 > steamworksUsing,
    byClass
  }
}

/**
 * Quick 261024-uir: picks the runtime-loaded steam_api dll from the walk's
 * per-dll provenance, mirroring the live `findRuntimeLoadedSteamApiDlls`
 * (steam_api64.dll preferred when both ship). 'original' / 'shim-backed' set
 * `runtimeLoadedDll` (the backup IS the original); 'shim-only' sets
 * `shimOnlyRuntimeDll` carrying the persisted verdict (or null).
 */
export function pickRuntimeSteamApiDll(
  found: Array<{ name: RuntimeDllName; provenance: RuntimeDllProvenance }>,
  persistedScan: PersistedScanVerdict | undefined
): {
  runtimeLoadedDll: RuntimeDllName | null
  shimOnlyRuntimeDll: {
    dll: RuntimeDllName
    persistedScan: PersistedScanVerdict | null
  } | null
} {
  const name: RuntimeDllName | null = found.some(
    (f) => f.name === 'steam_api64.dll'
  )
    ? 'steam_api64.dll'
    : found.length > 0
      ? 'steam_api.dll'
      : null
  if (!name) return { runtimeLoadedDll: null, shimOnlyRuntimeDll: null }
  const provenances = found
    .filter((f) => f.name === name)
    .map((f) => f.provenance)
  if (provenances.includes('original') || provenances.includes('shim-backed')) {
    return { runtimeLoadedDll: name, shimOnlyRuntimeDll: null }
  }
  return {
    runtimeLoadedDll: null,
    shimOnlyRuntimeDll: { dll: name, persistedScan: persistedScan ?? null }
  }
}

export type CensusEngine =
  | 'unity'
  | 'unreal'
  | 'godot'
  | 'gamemaker'
  | 'unknown'

/** D-53-13: engine guess from top-level install entry names (and exe
 * basenames). Pure. Unity wins first (UnityPlayer.dll / *_Data), then
 * Unreal, Godot, GameMaker. */
export function detectEngine(entryNames: string[]): CensusEngine {
  const names = entryNames.map((n) => n.toLowerCase())
  // IN-04: `<x>_data` is Unity's data dir only when `<x>.exe` sits beside it;
  // a bare `save_data` folder is not evidence of an engine.
  if (
    names.includes('unityplayer.dll') ||
    names.some(
      (n) => n.endsWith('_data') && names.includes(`${n.slice(0, -5)}.exe`)
    )
  ) {
    return 'unity'
  }
  if (
    names.includes('engine') ||
    names.some((n) => n.endsWith('-win64-shipping.exe'))
  ) {
    return 'unreal'
  }
  if (
    names.some((n) => n.endsWith('.pck') || /^libgodotsteam.*\.dll$/.test(n))
  ) {
    return 'godot'
  }
  if (names.includes('data.win')) return 'gamemaker'
  return 'unknown'
}

const UE_INIT_FAILED = [
  /LogSteamShared:\s*Warning:\s*SteamAPI failed to initialize/,
  /LogOnline:\s*Warning:\s*STEAM:\s*Steam API failed to initialize/
]
const UE_INIT_OK =
  /LogOnline:\s*STEAM:\s*\[AppId:\s*\d+\]\s*Client API initialized 1/

const HELPER_PREFIX = /bridge helper \[(\d+)\]:\s?/
const LOGGER_HEADER = /^\(\d{1,2}:\d{2}:\d{2}\) \[/

/** 53-11 (WR-03, census side): the helper-line payloads that belong to
 * `appid`. A line belongs to it when it carries `bridge helper [<appid>]:`, or
 * when it is a logger continuation line (no `(hh:mm:ss) [` header) that
 * follows the nearest preceding prefix line for the same appid. A logger
 * header line without a prefix ends the continuation. Pure. */
export function attributeHelperLines(appid: string, text: string): string[] {
  const out: string[] = []
  let current: string | null = null
  for (const line of text.split('\n')) {
    const m = HELPER_PREFIX.exec(line)
    if (m) {
      current = capture(m, 1)
      if (current === appid) out.push(line.slice(m.index + m[0].length))
      continue
    }
    if (LOGGER_HEADER.test(line)) {
      current = null
      continue
    }
    if (current === appid && line.trim() !== '') out.push(line)
  }
  return out
}

/** 53-18 (WR-01): anchored per-appid HELLO matcher. Applied to an attributed
 * helper payload, so a game-supplied version string inside a FWD/NOVER line
 * (`[ts] FWD ... x] HELLO ...`) can never match: only a payload that STARTS
 * `[<ts>] HELLO  shim attached appid=<appid>` counts. */
function helloRegex(appid: string): RegExp {
  return new RegExp(
    `^\\[[^\\]]*\\]\\s+HELLO\\s+shim attached appid=${appid}(?![0-9])`
  )
}

/** 53-18 (WR-01): true when `text` holds a genuine helper HELLO for `appid`. */
function hasHello(appid: string, text: string): boolean {
  if (!/^\d+$/.test(appid)) return false
  const hello = helloRegex(appid)
  return attributeHelperLines(appid, text).some((l) => hello.test(l))
}

/** One app-log file: its name, its mtime and its tail text. A file the census
 * read from disk also carries its absolute `path` and the `size` its read
 * observed: the Rust `drm_evidence` op re-reads the file from those (97.1-02),
 * never from the text. */
export interface AppLogText {
  name: string
  mtimeMs: number
  text: string
  path?: string
  size?: number
}

/** 53-11 + 53-18: app-log evidence for `appid` comes from a single launch.
 * Takes the newest file holding a genuine HELLO (a `bridge helper [<appid>]:`
 * line whose payload starts with the HELLO, WR-01) and returns its text from
 * that appid's LAST HELLO to end of file, then (WR-06) appends the full text
 * of every newer file in ascending mtime order so evidence written after a
 * gamelib.log rotation is still read; null when no file has a HELLO. Pure. */
export function appLogSegmentFor(
  appid: string,
  files: AppLogText[]
): string | null {
  const at = appLogSegmentLocation(appid, files)
  return at === null ? null : sliceAppLogSegment(files, at)
}

/** Where `appLogSegmentFor`'s segment starts: the file (an index into `files`
 * as given) and the line of its last genuine HELLO. null when no file has one. */
function appLogSegmentLocation(
  appid: string,
  files: AppLogText[]
): DrmSegmentLocation | null {
  if (!/^\d+$/.test(appid)) return null
  const hello = helloRegex(appid)
  const sorted = [...files].sort((a, b) => b.mtimeMs - a.mtimeMs)
  for (const f of sorted) {
    let last = -1
    let index = 0
    for (const line of f.text.split('\n')) {
      const m = HELPER_PREFIX.exec(line)
      if (
        m &&
        m[1] === appid &&
        hello.test(line.slice(m.index + m[0].length))
      ) {
        last = index
      }
      index++
    }
    if (last >= 0) return { fileIndex: files.indexOf(f), lineIndex: last }
  }
  return null
}

/** The text of a segment: the located file from its line, then (WR-06) the full
 * text of every newer file in ascending mtime order, so evidence written after
 * a gamelib.log rotation is still read. The census's slice of a location; the
 * `drm_evidence` op answers the DRM locations (Rust `drm::trace::segment_text`
 * is the same rule). */
export function sliceAppLogSegment(
  files: AppLogText[],
  at: DrmSegmentLocation
): string {
  const f = files[at.fileIndex]
  if (f === undefined) return ''
  const newer = files
    .filter((o) => o.mtimeMs > f.mtimeMs)
    .sort((x, y) => x.mtimeMs - y.mtimeMs)
  let out = f.text.split('\n').slice(at.lineIndex).join('\n')
  for (const o of newer) {
    if (!out.endsWith('\n')) out += '\n'
    out += o.text
  }
  return out
}

/** Identity calls: a game that really initialised Steam asks who it is. */
const IDENTITY_CALL =
  /^SteamUser\d+\.(GetSteamID|BLoggedOn)$|^SteamFriends\d+\.GetPersonaName$/

/** DISTINCT game-originated bridge CALLs (`Interface.Method`) for `appid` that
 * follow a HELLO for the same appid in the same app-log text. Read only from
 * GameLib's own app logs (T-53-09), appid bracket-anchored. */
function findGameCalls(appid: string, appLogTexts: string[]): string[] {
  const hello = helloRegex(appid)
  const call = /^\[[^\]]*\]\s+CALL\s+([A-Za-z0-9_]+\.[A-Za-z0-9_]+)\s*$/
  const found = new Set<string>()
  for (const text of appLogTexts) {
    const payloads = attributeHelperLines(appid, text)
    const h = payloads.findIndex((l) => hello.test(l))
    if (h < 0) continue
    for (const l of payloads.slice(h + 1)) {
      const m = call.exec(l)
      if (m) found.add(capture(m, 1))
    }
  }
  return [...found]
}

/** D-53-15: the init/shutdown family. A title whose judged steam_api import set
 * is made up of only these names has no interface call to observe, so a
 * successful game-originated init is the only evidence it can give. */
const INIT_SHUTDOWN_FAMILY: ReadonlySet<string> = new Set([
  'SteamAPI_Init',
  'SteamAPI_InitSafe',
  'SteamAPI_InitFlat',
  'SteamInternal_SteamAPI_Init',
  'SteamAPI_Shutdown'
])

/** D-53-15: true only when `symbols` is non-empty and every entry is in the
 * init/shutdown family. Any other symbol (an interface accessor, RunCallbacks,
 * a `<dll>@runtime-loaded` marker, ...) makes it false. Pure. */
export function isInitOnlyImportSet(symbols: string[]): boolean {
  return symbols.length > 0 && symbols.every((s) => INIT_SHUTDOWN_FAMILY.has(s))
}

/** D-53-15: the game's own init report for `appid` (a `GINIT` line the helper
 * writes only from the shim's REPORT_INIT frame), scanned after the first HELLO
 * and anchored at payload start so a GINIT-looking string inside a FWD/NOVER
 * payload never matches. The helper's own `INIT` category is never read.
 * Returns the first success (ok=1 AND session=1), else the first matching
 * non-success line, else null. */
function findGameInit(
  appid: string,
  appLogTexts: string[]
): { fn: string; success: boolean } | null {
  const hello = helloRegex(appid)
  const ginit =
    /^\[[^\]]*\]\s+GINIT\s+fn=(SteamAPI_Init|SteamInternal_SteamAPI_Init|SteamAPI_InitSafe|SteamAPI_InitFlat)\s+ret=(-?\d+)\s+ok=([01])\s+session=([01])\s*$/
  let failure: { fn: string; success: boolean } | null = null
  for (const text of appLogTexts) {
    const payloads = attributeHelperLines(appid, text)
    const h = payloads.findIndex((l) => hello.test(l))
    if (h < 0) continue
    for (const l of payloads.slice(h + 1)) {
      const m = ginit.exec(l)
      if (!m) continue
      if (m[3] === '1' && m[4] === '1') {
        return { fn: capture(m, 1), success: true }
      }
      failure ??= { fn: capture(m, 1), success: false }
    }
  }
  return failure
}

/** First `NOVER` flat-lookup version attributed to `appid` (the sanitised
 * version token only, T-53-46), or null. */
function findNover(appid: string, appLogTexts: string[]): string | null {
  for (const text of appLogTexts) {
    for (const l of attributeHelperLines(appid, text)) {
      const m = /^\[[^\]]*\]\s+NOVER\s+flat lookup ver=([A-Za-z0-9_]+)/.exec(l)
      if (m) return capture(m, 1)
    }
  }
  return null
}

/** Phase 56 (D-16): a failure in the game's own log, DRM branch only. */
function findDrmGameLogFailure(gameLogTexts: string[]): BridgeEvidence | null {
  if (gameLogTexts.some((t) => UE_INIT_FAILED.some((re) => re.test(t)))) {
    return { status: 'init-failed', detail: 'UE SteamAPI init failed' }
  }
  for (const text of gameLogTexts) {
    const missing = text.match(
      /EntryPointNotFoundException:\s*((?:SteamAPI|SteamInternal)_\w+)/
    )
    if (missing) {
      return { status: 'init-failed', detail: capture(missing, 1) }
    }
  }
  const initFail =
    /(SteamAPI[_.]Init(Ex)?)\s*(\(\))?[^\n]*?(failed|returned false)/i
  for (const text of gameLogTexts) {
    const m = text.match(initFail)
    if (m) {
      return {
        status: 'init-failed',
        detail: m[2] ? 'SteamAPI_InitEx' : 'SteamAPI_Init'
      }
    }
  }
  return null
}

/** Phase 56 (D-15/D-16): DRM-mode verdict. No detail ever carries the
 * anchor's trace path (T-51-39). */
function classifyDrmEvidence(
  ev: DrmEvidence,
  gameLogTexts: string[]
): BridgeEvidence {
  const ifaces = new Set<string>(ev.gameInterfaces)
  const calls = new Set<string>(ev.gameCalls)
  if (!ev.anchored)
    return { status: 'unverified', detail: 'no DRM-mode anchor' }
  if (ev.pidConflict) {
    return { status: 'unverified', detail: 'game/helper pid conflict' }
  }
  if (ifaces.size === 0) {
    return {
      status: 'unverified',
      detail:
        ev.helperEvents > 0 ? 'helper-only trace' : 'no game create-interface'
    }
  }
  const failure = findDrmGameLogFailure(gameLogTexts)
  if (failure) return failure
  // D-16 "a call beyond init": ISteamClient_* is pipe/user/accessor plumbing
  // that SteamAPI_Init itself performs, and SetMinidumpSteamID never counts.
  // Claude's discretion under D-16; 56-15 records the exact traced names.
  const counting = [...calls].filter(
    (c) => !c.startsWith('ISteamClient_') && !/SetMinidumpSteamID/i.test(c)
  )
  if (counting.length > 0) {
    const pick =
      counting.find((c) => /_(GetSteamID|BLoggedOn|GetPersonaName)$/.test(c)) ??
      counting[0]
    return { status: 'verified', detail: `game call ${pick}` }
  }
  if (gameLogTexts.some((t) => UE_INIT_OK.test(t))) {
    return { status: 'verified', detail: 'game log init' }
  }
  return { status: 'unverified', detail: 'no game-originated call' }
}

/**
 * Quick 261024-f0w + D-53-13 + 53-11 (VERIFICATION gap 4): pure live-evidence
 * check. Phase 56 (D-15/D-16) comes first: with `drmMode`, or with no HELLO
 * but a `[bridge-drm]` anchor, the DRM branch decides (anchor + role=game
 * create-interface + a game call beyond init, or a clean game-log init line).
 * Otherwise, per engine. Order: no HELLO -> unverified. Unity (the default): no
 * game log -> unverified; a NOVER line for the appid in the launch segment ->
 * init-failed (a flat lookup answered NULL is exactly a Steamworks.NET
 * CSteamAPIContext.Init failure); failure marker -> init-failed; else
 * verified (HELLO + clean Player.log). Unreal: Saved-log failure markers win
 * (init-failed), then `Client API initialized 1` -> verified (a NOVER is
 * noted, non-fatal), else CALL evidence. Godot / GameMaker / unknown log
 * nothing about Steam init, so CALL evidence is used: at least 2 distinct
 * game-originated CALL methods, one an identity call
 * (SteamUser*.GetSteamID/BLoggedOn, SteamFriends*.GetPersonaName); one CALL
 * (ELEX 411300) is unverified, and CALL-only evidence plus a NOVER reads
 * unverified. Helper-originated lines (HELLO, FWD) never count, and Mac Steam
 * In-Game status is deliberately NOT an input.
 *
 * D-53-15: with `initOnlyImports` (judged import set is init/shutdown only)
 * the verdict is HELLO + an anchored `GINIT ... ok=1 session=1` line, nothing
 * else. The helper's own `INIT` line and In-Game status are never inputs.
 */
export function classifyBridgeEvidence(input: {
  appid: string
  appLogTexts: string[]
  gameLogTexts: string[]
  engine?: CensusEngine
  /** D-53-15: the row's judged steam_api import set is init/shutdown only. */
  initOnlyImports?: boolean
  /** Phase 56 D-12: the row launches in steamclient-layer DRM mode. */
  drmMode?: boolean
  /** The DRM evidence over the segment in `appLogTexts` (97.1-02: the Rust
   * `drm_evidence` op's answer, never read from text here). Absent reads as
   * no anchor and no event. */
  drmEvidence?: DrmEvidence
}): BridgeEvidence {
  if (!/^\d+$/.test(input.appid)) {
    return { status: 'unverified', detail: 'no HELLO' }
  }
  const drmEvidence = input.drmEvidence ?? emptyDrmEvidence()
  if (
    input.drmMode === true ||
    (!input.appLogTexts.some((t) => hasHello(input.appid, t)) &&
      drmEvidence.anchored)
  ) {
    return classifyDrmEvidence(drmEvidence, input.gameLogTexts)
  }
  if (!input.appLogTexts.some((t) => hasHello(input.appid, t))) {
    return { status: 'unverified', detail: 'no HELLO' }
  }
  if (input.initOnlyImports === true) {
    // D-53-15: strict -- an init-only row never falls through to the engine
    // logic. HELLO + a GINIT success (ok=1, live session) verifies it; a failed
    // or missing init line does not.
    const g = findGameInit(input.appid, input.appLogTexts)
    if (g === null) return { status: 'unverified', detail: 'no game init line' }
    if (!g.success) return { status: 'unverified', detail: 'game init failed' }
    return { status: 'verified', detail: `game init ${g.fn}` }
  }
  const engine = input.engine ?? 'unity'
  const nover = findNover(input.appid, input.appLogTexts)
  const callVerdict = (): BridgeEvidence => {
    const calls = findGameCalls(input.appid, input.appLogTexts)
    if (calls.length === 0) {
      return { status: 'unverified', detail: 'no game-originated call' }
    }
    if (calls.length >= 2 && calls.some((c) => IDENTITY_CALL.test(c))) {
      return nover === null
        ? { status: 'verified', detail: `game call ${calls[0]}` }
        : { status: 'unverified', detail: `unserved ${nover}` }
    }
    const n = calls.length
    return {
      status: 'unverified',
      detail: `${n} game call${n === 1 ? '' : 's'}; needs 2 incl. identity`
    }
  }
  if (engine === 'godot' || engine === 'gamemaker' || engine === 'unknown') {
    return callVerdict()
  }
  if (engine === 'unreal') {
    if (
      input.gameLogTexts.some((t) => UE_INIT_FAILED.some((re) => re.test(t)))
    ) {
      return { status: 'init-failed', detail: 'UE SteamAPI init failed' }
    }
    if (input.gameLogTexts.some((t) => UE_INIT_OK.test(t))) {
      return {
        status: 'verified',
        detail: nover === null ? '' : `unserved ${nover} (non-fatal)`
      }
    }
    const v = callVerdict()
    if (v.status === 'unverified' && v.detail === 'no game-originated call') {
      return {
        status: 'unverified',
        detail:
          input.gameLogTexts.length === 0
            ? 'no game log found'
            : 'no game-originated call'
      }
    }
    return v
  }
  if (nover !== null && engine === 'unity') {
    return { status: 'init-failed', detail: `unserved ${nover}` }
  }
  if (input.gameLogTexts.length === 0) {
    return { status: 'unverified', detail: 'no game log found' }
  }
  for (const text of input.gameLogTexts) {
    const missing = text.match(
      /EntryPointNotFoundException:\s*((?:SteamAPI|SteamInternal)_\w+)/
    )
    if (missing) {
      return { status: 'init-failed', detail: capture(missing, 1) }
    }
  }
  const initFail =
    /(SteamAPI[_.]Init(Ex)?)\s*(\(\))?[^\n]*?(failed|returned false)/i
  for (const text of input.gameLogTexts) {
    const m = text.match(initFail)
    if (m) {
      return {
        status: 'init-failed',
        detail: m[2] ? 'SteamAPI_InitEx' : 'SteamAPI_Init'
      }
    }
  }
  return { status: 'verified', detail: '' }
}

function evidenceCell(r: CensusRow): string {
  return r.evidence === 'verified'
    ? 'verified'
    : `${r.evidence} (${r.evidenceDetail})`
}

/** Markdown table + the "N of M routed to the bridge" summary line the
 * plan's `<verify>` greps for (`pnpm bridge-census | tail -3`). */
export function formatCensusMarkdown(rows: CensusRow[]): string {
  const summary = summarizeCensus(rows)
  const header =
    '| AppID | Name | Installdir | Arch | Class (static scan) | Play recorded (allowlist) | Evidence | Detail |\n' +
    '|---|---|---|---|---|---|---|---|'
  const body = rows
    .map(
      (r) =>
        `| ${r.appid} | ${r.name} | ${r.installdir} | ${r.arch} | ${r.class} | ${r.playRecorded ? 'yes' : 'no'} | ${evidenceCell(r)} | ${r.detail} |`
    )
    .join('\n')
  const byClassSummary = Object.entries(summary.byClass)
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([cls, count]) => `${cls}=${count}`)
    .join(', ')

  return [
    header,
    body,
    '',
    `${summary.routed} of ${summary.total} routed to the bridge; ${summary.verified} of ${summary.total} verified running through the bridge (HELLO + clean game log; ${summary.initFailed} init-failed, ${summary.unverified} unverified); ${summary.playRecorded} of ${summary.total} play recorded in the allowlist; ${summary.covered} of ${summary.total} symbols covered by the shim (static scan) (${byClassSummary})`,
    `${summary.verifiedSteamworksUsing} of ${summary.steamworksUsing} Steamworks-using rows verified (majority: ${summary.majority ? 'yes' : 'no'})`
  ].join('\n')
}

// ---------------------------------------------------------------------------
// Impure I/O driver (operator-run, never unit-tested with a real filesystem)
// ---------------------------------------------------------------------------

const BOTTLES_DIR = join(
  homedir(),
  'Library/Application Support/CrossOver/Bottles'
)
const STEAMAPPS_SUBPATH = join(
  'drive_c',
  'Program Files (x86)',
  'Steam',
  'steamapps'
)
// Quick 261024-f0w: the app's persisted per-title metadata. `cache.ts`
// opens `CacheStore('steam_metadata')` with `cwd: 'store_cache'`, and
// `process/appPaths.ts` resolves userData to this directory on macOS.
const STEAM_METADATA_PATH = join(
  homedir(),
  'Library/Application Support/gamelib/store_cache/steam_metadata.json'
)
// Quick 261024-f0w: the app log directory; `logger/paths.ts` darwin branch.
// Carries the helper's `HELLO  shim attached appid=<id>` lines. Pitfall 6:
// gamelib.log AND its rotated gamelib.log* siblings are read, bounded.
const APP_LOG_DIR = join(homedir(), 'Library/Logs/GameLib')
const MAX_APP_LOGS = 12
const MAX_APP_LOG_BYTES = 32 * 1024 * 1024
const MAX_ENGINE_LOGS = 16
const MAX_EXE_DEPTH = 4

// Mirrors `shimGenerate.ts`'s `isGameLibShimBytes` marker check verbatim
// (not imported: that module pulls `process/appPaths` and other
// backend imports this zero-backend-import tool must not carry). Either
// signal alone is sufficient -- a genuine game dll has no reason to
// contain either string.
const GAMELIB_SHIM_MARKER = 'GameLibSteamBridgeShim'
const GAMELIB_SHIM_LOOPBACK_MARKER = '127.0.0.1'

function isGameLibShimBytes(buf: Buffer): boolean {
  const text = buf.toString('latin1')
  return (
    text.includes(GAMELIB_SHIM_MARKER) ||
    text.includes(GAMELIB_SHIM_LOOPBACK_MARKER)
  )
}

const REDIST_EXE_NAME = /^(vcredist|dxsetup|unitycrashhandler).*\.exe$/i
const UNINSTALLER_EXE_NAME = /unins.*\.exe$/i

function isExcludedExeName(name: string): boolean {
  return REDIST_EXE_NAME.test(name) || UNINSTALLER_EXE_NAME.test(name)
}

/** The two bottle-name shapes bridge installs live in: the Phase 17
 * `GameLibSteam` bottle and any per-game `GameLibSteamBridge-<appId>` bottle
 * (D-51-12). A bare `GameLibSteamBridge` bottle on disk is never visited. */
function isBridgeBottleName(name: string): boolean {
  return name === 'GameLibSteam' || name.startsWith('GameLibSteamBridge-')
}

function findBridgeBottles(): string[] {
  if (!existsSync(BOTTLES_DIR)) {
    return []
  }
  return readdirSync(BOTTLES_DIR, { withFileTypes: true })
    .filter((entry) => entry.isDirectory() && isBridgeBottleName(entry.name))
    .map((entry) => join(BOTTLES_DIR, entry.name))
}

interface ManifestEntry {
  appid: string
  name: string
  installdir: string
  installPath: string
  /** Internal only (never on a CensusRow): the bottle directory name. */
  bottleName: string
}

/** Reads every `appmanifest_<appId>.acf` in a bottle's steamapps dir through the Rust
 * `steamfiles_scan_acfs` op (75 D-02; the CLI spawn runs under a fake HOME, every input is an
 * explicit path). Never throws on bad data -- a missing dir, unreadable file, or corrupt/incomplete
 * ACF is a normal "nothing to report for this entry" outcome; only a missing CLI binary throws,
 * and the census checks for that once up front. */
export function readManifests(
  steamappsDir: string,
  bottleName: string,
  scan: (args: { steamappsDirs: string[] }) => ScanResult = (args) =>
    runSteamfilesCliSync('steamfiles_scan_acfs', args)
): ManifestEntry[] {
  if (!existsSync(steamappsDir)) {
    return []
  }

  const out: ManifestEntry[] = []
  for (const { fileName, record } of scan({ steamappsDirs: [steamappsDir] })
    .records) {
    const match = fileName.match(/^appmanifest_(\d+)\.acf$/)
    if (!match || !record.name || !record.installdir) {
      continue
    }
    out.push({
      appid: capture(match, 1),
      name: record.name,
      installdir: record.installdir,
      installPath: join(steamappsDir, 'common', record.installdir),
      bottleName
    })
  }
  return out
}

/** Collects every `*.exe` under `dir`, depth-bounded, excluding known
 * redistributable/uninstaller names. */
function walkExes(dir: string, depth: number, out: string[]): void {
  if (depth > MAX_EXE_DEPTH || !existsSync(dir)) {
    return
  }
  let entries
  try {
    entries = readdirSync(dir, { withFileTypes: true })
  } catch {
    return
  }
  for (const entry of entries) {
    const full = join(dir, entry.name)
    if (entry.isDirectory()) {
      walkExes(full, depth + 1, out)
    } else if (
      entry.isFile() &&
      entry.name.toLowerCase().endsWith('.exe') &&
      !isExcludedExeName(entry.name)
    ) {
      out.push(full)
    }
  }
}

/** 63 WR-02: a CLI transport failure (spawn error, non-zero exit, unparseable
 * output) is not a scan result. It is logged to stderr and counted in the
 * footer's scan warnings, never silently read as "no evidence". */
function reportScanCliFailure(
  op: string,
  exePath: string,
  error: unknown
): void {
  scanWarnings++
  console.error(
    `bridge-census: ${op} failed for ${basename(exePath)}: ${
      error instanceof Error ? error.message : String(error)
    }`
  )
}

/** D-53-09: per-title judged symbol sets, collected by the driver for the x86
 * modern-SDK / flat-API count (CensusRow stays path- and symbol-free). */
const judgedSymbols: JudgedSymbols[] = []

/** Count of scan-time warnings the shared scan emitted (printed in the footer;
 * the census has no logger). */
let scanWarnings = 0

/** IN-02: runCensus clears the per-run accumulators so a second run in the
 * same process does not double-count. */
export function resetCensusAccumulators(): void {
  judgedSymbols.length = 0
  scanWarnings = 0
}

export function censusAccumulators(): { judged: number; scanWarnings: number } {
  return { judged: judgedSymbols.length, scanWarnings }
}

/** The warnings a CLI walk reports are fixed reason words (`importer-pe-cap`,
 * `managed-cap`), never a message that names a path; the census only counts them. */
function countWalkWarnings(warnings: string[]): void {
  scanWarnings += warnings.length
}

/** The steam_api import table of one exe through the Rust `scan_steam_api_imports`
 * (closure and delay imports included, in process, no objdump). `null` for a PE
 * that does not parse, a conflict (both a `steam_api.dll` and a `steam_api64.dll`
 * heading, skipped rather than guessed, T-51-06) or a scan error. A CLI
 * transport failure is also null but is reported (63 WR-02). */
function readImportTable(exePath: string, appId: string): ImportTable | null {
  try {
    const result = runScanCliSync('scan_steam_api_imports', { exePath, appId })
    if (result.status !== 'ok') return null
    return {
      dll: result.dll,
      arch: result.arch,
      symbols: result.symbols,
      conflict: false
    }
  } catch (error) {
    reportScanCliFailure(
      'gamelib-scan-cli scan_steam_api_imports',
      exePath,
      error
    )
    return null
  }
}

function loadPlayVerified(): Set<string> {
  const allowlistPath = join(
    process.cwd(),
    'src/backend/storeManagers/steam/bridge/bridge-allowlist.json'
  )
  if (!existsSync(allowlistPath)) {
    return new Set()
  }
  try {
    const parsed = JSON.parse(readFileSync(allowlistPath, 'utf-8')) as {
      seed?: Array<{ appId: string; playVerified?: unknown }>
    }
    return new Set(
      (parsed.seed ?? []).filter((e) => e.playVerified).map((e) => e.appId)
    )
  } catch {
    return new Set()
  }
}

/** Quick 261024-f0w: Unity's `Player.log` files under
 * `drive_c/users/crossover/AppData/LocalLow/<Company>/<Product>/` (exactly two
 * levels, readdir-based). Player.log only, not Player-prev.log: it is the
 * latest run. Never throws. */
export function findUnityPlayerLogs(bottleDir: string): string[] {
  const lowDir = join(
    bottleDir,
    'drive_c',
    'users',
    'crossover',
    'AppData',
    'LocalLow'
  )
  const out: string[] = []
  try {
    for (const company of readdirSync(lowDir, { withFileTypes: true })) {
      if (!company.isDirectory()) continue
      for (const product of readdirSync(join(lowDir, company.name), {
        withFileTypes: true
      })) {
        if (!product.isDirectory()) continue
        const log = join(lowDir, company.name, product.name, 'Player.log')
        if (existsSync(log)) out.push(log)
      }
    }
  } catch {
    // no LocalLow -- no game logs
  }
  return out
}

function readTexts(paths: string[]): string[] {
  const out: string[] = []
  for (const p of paths) {
    try {
      out.push(readFileSync(p, 'utf-8'))
    } catch {
      // missing or unreadable -- skipped
    }
  }
  return out
}

/** Reads at most the last `maxBytes` of a regular file (ranged read, never an
 * unbounded readFileSync) and answers it with the `size` it read up to: the
 * Rust `drm_evidence` op re-reads the same bytes from that size. Null when
 * unreadable. */
function readTail(
  path: string,
  maxBytes: number
): { text: string; size: number } | null {
  let fd: number | undefined
  try {
    const size = statSync(path).size
    const len = Math.min(size, maxBytes)
    const buf = Buffer.alloc(len)
    fd = openSync(path, 'r')
    readSync(fd, buf, 0, len, size - len)
    return { text: buf.toString('utf-8'), size }
  } catch {
    return null
  } finally {
    if (fd !== undefined) closeSync(fd)
  }
}

/** Pitfall 6 / T-53-10 / T-53-12: gamelib.log plus rotated `gamelib.log.*`
 * siblings, regular files only (lstat; symlinks skipped), newest first, at
 * most MAX_APP_LOGS, each tail-read to MAX_APP_LOG_BYTES. Never throws. */
function findAppLogs(): {
  names: string[]
  texts: string[]
  mtimes: number[]
  paths: string[]
  sizes: number[]
} {
  const names: string[] = []
  const texts: string[] = []
  const mtimes: number[] = []
  const paths: string[] = []
  const sizes: number[] = []
  try {
    const found: Array<{ name: string; mtime: number }> = []
    for (const name of readdirSync(APP_LOG_DIR)) {
      if (name !== 'gamelib.log' && !name.startsWith('gamelib.log.')) continue
      try {
        const st = lstatSync(join(APP_LOG_DIR, name))
        if (st.isFile() && !st.isSymbolicLink()) {
          found.push({ name, mtime: st.mtimeMs })
        }
      } catch {
        // vanished -- skipped
      }
    }
    found.sort((a, b) => b.mtime - a.mtime)
    for (const f of found.slice(0, MAX_APP_LOGS)) {
      const path = join(APP_LOG_DIR, f.name)
      const read = readTail(path, MAX_APP_LOG_BYTES)
      if (read !== null) {
        names.push(f.name)
        texts.push(read.text)
        mtimes.push(f.mtime)
        paths.push(path)
        sizes.push(read.size)
      }
    }
  } catch {
    // no log directory
  }
  return { names, texts, mtimes, paths, sizes }
}

function crossoverAppData(bottleDir: string, ...rest: string[]): string {
  return join(bottleDir, 'drive_c', 'users', 'crossover', 'AppData', ...rest)
}

function isRegularFile(path: string): boolean {
  try {
    const st = lstatSync(path)
    return st.isFile() && !st.isSymbolicLink()
  } catch {
    return false
  }
}

/** 53-11: which `Saved/Logs` files describe the LATEST run. UE rotates the
 * previous run to `<Project>-backup-<stamp>.log`; those are never read. Returns
 * `<Project>.log` alone when present, else the single newest remaining `.log`.
 * Pure. */
export function selectLatestUnrealLogs(
  entries: Array<{ name: string; mtimeMs: number }>,
  project: string
): string[] {
  const live = entries.filter(
    (e) => e.name.toLowerCase().endsWith('.log') && !/-backup-/i.test(e.name)
  )
  const main = live.find(
    (e) => e.name.toLowerCase() === `${project.toLowerCase()}.log`
  )
  if (main) return [main.name]
  if (live.length === 0) return []
  return [live.reduce((a, b) => (b.mtimeMs > a.mtimeMs ? b : a)).name]
}

/** D-53-13: UE `Saved/Logs/<Project>.log` at
 * `AppData/Local/<Project>/Saved/Logs/` (exactly that depth, <= 16 files),
 * latest run only (53-11). Never throws. */
function findUnrealSavedLogs(bottleDir: string): string[] {
  const out: string[] = []
  const localDir = crossoverAppData(bottleDir, 'Local')
  try {
    for (const project of readdirSync(localDir, { withFileTypes: true })) {
      if (!project.isDirectory()) continue
      const logsDir = join(localDir, project.name, 'Saved', 'Logs')
      let names: string[] = []
      try {
        names = readdirSync(logsDir)
      } catch {
        continue
      }
      const entries: Array<{ name: string; mtimeMs: number }> = []
      for (const n of names) {
        try {
          const st = lstatSync(join(logsDir, n))
          if (st.isFile() && !st.isSymbolicLink()) {
            entries.push({ name: n, mtimeMs: st.mtimeMs })
          }
        } catch {
          // vanished -- skipped
        }
      }
      for (const n of selectLatestUnrealLogs(entries, project.name)) {
        if (out.length >= MAX_ENGINE_LOGS) return out
        out.push(join(logsDir, n))
      }
    }
  } catch {
    // no Local dir
  }
  return out
}

/** D-53-13: Godot user logs at
 * `AppData/Roaming/Godot/app_userdata/<name>/logs/godot.log`. Never throws. */
function findGodotLogs(bottleDir: string): string[] {
  const out: string[] = []
  const base = crossoverAppData(bottleDir, 'Roaming', 'Godot', 'app_userdata')
  try {
    for (const proj of readdirSync(base, { withFileTypes: true })) {
      if (!proj.isDirectory()) continue
      const log = join(base, proj.name, 'logs', 'godot.log')
      if (isRegularFile(log)) out.push(log)
      if (out.length >= MAX_ENGINE_LOGS) break
    }
  } catch {
    // no Godot userdata
  }
  return out
}

function engineLogPaths(engine: CensusEngine, bottleDir: string): string[] {
  if (engine === 'unity') return findUnityPlayerLogs(bottleDir)
  if (engine === 'unreal') return findUnrealSavedLogs(bottleDir)
  if (engine === 'godot') return findGodotLogs(bottleDir)
  return []
}

/** Only a per-game `GameLibSteamBridge-<appId>` bottle can attribute a
 * Player.log to one title; shared bottles read 'unverified'. */
type AppLogFile = AppLogText

const NO_P2P_SCORE = {
  request: false,
  accepted: false,
  send: false,
  read: false,
  complete: false
}

/** What no anchor and no event reads as. */
function emptyDrmEvidence(): DrmEvidence {
  return {
    anchored: false,
    gameInterfaces: [],
    gameCalls: [],
    gameCallbacks: [],
    gameLobbyEnterOk: false,
    gameConnStates: [],
    gameP2p: [],
    helperEvents: 0,
    pidConflict: false
  }
}

/** The DRM segment and evidence for `appid` over `files`, answered by the Rust
 * `drm_evidence` op (97.1-02). The op takes paths and sizes, never text: it
 * reads each file itself, so a file listed without its `path` and `size` (one
 * a test built in memory) is not a log it can read and the answer is empty.
 * With no `run` a transport failure is logged, counted and read as empty, as
 * every census call to the CLI is (`bridgeCli`); an injected `run` is called
 * as is, so a test never reads an unrecorded answer as "no anchor". */
export function readDrmEvidence(
  appid: string,
  files: AppLogText[],
  run?: SteambridgeCliRun,
  from?: DrmSegmentLocation
): DrmEvidenceResult {
  const empty: DrmEvidenceResult = {
    segment: null,
    evidence: emptyDrmEvidence(),
    legacyP2p: { ...NO_P2P_SCORE }
  }
  if (!/^\d+$/.test(appid)) return empty
  const named: Array<{ path: string; mtimeMs: number; size: number }> = []
  for (const f of files) {
    if (f.path === undefined || f.size === undefined) return empty
    named.push({ path: f.path, mtimeMs: f.mtimeMs, size: f.size })
  }
  const args = { appId: appid, files: named, ...(from ? { from } : {}) }
  return run
    ? run('drm_evidence', args)
    : bridgeCli('drm_evidence', args, 'app logs', empty)
}

/**
 * The census's reading of one title's app logs and game logs: finds the launch
 * segment (the HELLO segment, else the DRM anchor segment; with `drmMode` only
 * the DRM one), asks the Rust `drm_evidence` op for the DRM evidence over the
 * DRM segment, and classifies. The HELLO segment is read without the op: a
 * HELLO segment is by construction one where `hasHello` holds, and the DRM
 * branch is then never entered unless `drmMode` says so.
 */
export function classifyBridgeLogs(input: {
  appid: string
  files: AppLogFile[]
  gameLogTexts: string[]
  engine?: CensusEngine
  initOnlyImports?: boolean
  drmMode?: boolean
  run?: SteambridgeCliRun
}): BridgeEvidence {
  let segment: string | null = null
  let drmEvidence: DrmEvidence | undefined
  const drmSegment = (): void => {
    const answer = readDrmEvidence(input.appid, input.files, input.run)
    if (answer.segment !== null) {
      segment = sliceAppLogSegment(input.files, answer.segment)
    }
    drmEvidence = answer.evidence
  }
  if (input.drmMode === true) {
    drmSegment()
  } else {
    const hello = appLogSegmentLocation(input.appid, input.files)
    if (hello !== null) segment = sliceAppLogSegment(input.files, hello)
    else drmSegment()
  }
  return classifyBridgeEvidence({
    appid: input.appid,
    appLogTexts: segment === null ? [] : [segment],
    engine: input.engine,
    initOnlyImports: input.initOnlyImports,
    drmMode: input.drmMode,
    drmEvidence,
    gameLogTexts: input.gameLogTexts
  })
}

function collectEvidence(
  entry: ManifestEntry,
  appLogFiles: AppLogFile[],
  engine: CensusEngine,
  initOnlyImports = false,
  drmMode = false
): BridgeEvidence {
  if (entry.bottleName !== `GameLibSteamBridge-${entry.appid}`) {
    return { status: 'unverified', detail: 'no per-game bridge bottle' }
  }
  return classifyBridgeLogs({
    appid: entry.appid,
    files: appLogFiles,
    engine,
    initOnlyImports,
    drmMode,
    gameLogTexts: readTexts(
      engineLogPaths(engine, join(BOTTLES_DIR, entry.bottleName))
    )
  })
}

// Mirrors `shimGenerate.ts`'s `ORIGINAL_BACKUP_SUFFIX` (not imported, same
// reason as `GAMELIB_SHIM_MARKER`): the backup of a replaced original is
// `<dll>.gamelib-orig`.
const ORIGINAL_BACKUP_SUFFIX = '.gamelib-orig'

/** Quick 261024-uir: path of the `.gamelib-orig` backup beside `dllPath`, only
 * when it is a regular non-symlink file whose bytes are not the shim --
 * `restoreOriginalIfBackedUp`'s acceptance test. Never throws; read-only (the
 * census never restores, copies or writes). */
function readOriginalBackup(dllPath: string): string | null {
  const backup = dllPath + ORIGINAL_BACKUP_SUFFIX
  try {
    const st = lstatSync(backup)
    if (!st.isFile() || st.isSymbolicLink()) return null
    return isGameLibShimBytes(readFileSync(backup)) ? null : backup
  } catch {
    return null
  }
}

interface ChosenExe {
  path: string
  table: ImportTable
}

/** What the CLI's `verdict_parse` makes of a raw `.bridge` record (`null` when it fails the shape). */
export type ParseBridgeRecord = (record: unknown) => ParsedBridgeVerdict | null

/** The default reading: Rust's, through `verdict_parse`. */
const parseBridgeRecordViaCli: ParseBridgeRecord = (record) =>
  runSteambridgeCliSync('verdict_parse', { record })

/** The `.bridge` record of `appId` in the persisted `steam_metadata.json` text,
 * or `undefined`. Total: the file is untrusted disk content. */
function persistedBridgeRecord(
  metadataJsonText: string | null,
  appId: string
): unknown {
  if (!metadataJsonText) return undefined
  try {
    const parsed = JSON.parse(metadataJsonText) as unknown
    if (!parsed || typeof parsed !== 'object') return undefined
    const entry = (parsed as Record<string, unknown>)[appId] as
      | { bridge?: unknown }
      | null
      | undefined
    return entry?.bridge ?? undefined
  } catch {
    return undefined
  }
}

/**
 * Quick 261024-f0w: reads `<appId>.bridge.scan.arch` out of the persisted
 * `steam_metadata.json` text. The record is read by the Rust verdict reader
 * (`verdict_parse`, Phase 95 plan 12), not by a second parser here. Total:
 * malformed JSON, a missing entry, a record that fails the verdict shape or an
 * arch outside x86/x64 all read as "never scanned" (`undefined`).
 */
export function readPersistedScanArch(
  metadataJsonText: string | null,
  appId: string,
  parse: ParseBridgeRecord = parseBridgeRecordViaCli
): 'x86' | 'x64' | undefined {
  const record = persistedBridgeRecord(metadataJsonText, appId)
  if (record === undefined) return undefined
  const arch = parse(record)?.scan?.arch
  return arch === 'x86' || arch === 'x64' ? arch : undefined
}

/**
 * Quick 261024-uir: reads the whole `<appId>.bridge.scan` verdict out of the
 * persisted `steam_metadata.json` text, through the Rust verdict reader. Same
 * totality discipline as `readPersistedScanArch`; missingSymbols entries are
 * dropped unless they are path-free strings of at most 128 chars (T-51-39),
 * and interfaceVersions keeps only string values.
 */
export function readPersistedScanVerdict(
  metadataJsonText: string | null,
  appId: string,
  parse: ParseBridgeRecord = parseBridgeRecordViaCli
): PersistedScanVerdict | undefined {
  const record = persistedBridgeRecord(metadataJsonText, appId)
  if (record === undefined) return undefined
  const scan = parse(record)?.scan
  if (!scan) return undefined
  const { status, arch } = scan
  if (status !== 'clean' && status !== 'miss') return undefined
  if (arch !== 'x86' && arch !== 'x64') return undefined
  const missingSymbols = Array.isArray(scan.missingSymbols)
    ? scan.missingSymbols.filter(
        (m): m is string =>
          typeof m === 'string' &&
          m.length <= 128 &&
          !m.includes('/') &&
          !m.includes('\\')
      )
    : []
  const interfaceVersions: Record<string, string> = {}
  const iv = scan.interfaceVersions
  if (iv && typeof iv === 'object' && !Array.isArray(iv)) {
    for (const [k, v] of Object.entries(iv)) {
      if (typeof v === 'string') interfaceVersions[k] = v
    }
  }
  return { status, arch, missingSymbols, interfaceVersions }
}

/**
 * Quick 261024-f0w: pure exe selection over import-scanned, non-conflict,
 * steam_api-importing candidates (walk order). The arch install/launch
 * actually scanned is the persisted `bridge.scan.arch` verdict, so it is
 * reused here rather than re-implementing a "prefer x64" heuristic.
 * `resolveBridgeLaunchExe` is not callable from the census: it needs a PICS
 * round-trip over a live CM session plus backend imports.
 *
 * `archNote` is '' when there is nothing to flag. Never contains a path.
 */
export function selectCensusExe(
  candidates: ChosenExe[],
  persistedArch: 'x86' | 'x64' | undefined
): { chosen: ChosenExe; archNote: string } | null {
  if (candidates.length === 0) return null
  const first = candidates[0]
  if (first === undefined) return null
  const hasBoth =
    candidates.some((c) => c.table.arch === 'x86') &&
    candidates.some((c) => c.table.arch === 'x64')

  if (persistedArch) {
    const match = candidates.find((c) => c.table.arch === persistedArch)
    if (match) return { chosen: match, archNote: '' }
    return {
      chosen: first,
      archNote: `persisted ${persistedArch} arch is not among the scanned exes`
    }
  }
  if (hasBoth) {
    return {
      chosen: first,
      archNote: `dual-arch install, no persisted bridge.scan verdict: ${first.table.arch} arch unconfirmed`
    }
  }
  return { chosen: first, archNote: '' }
}

/**
 * Import-scans EVERY candidate exe (no early return), keeps the importing,
 * non-conflict ones (a binary reporting BOTH a `steam_api.dll` and a
 * `steam_api64.dll` heading is skipped rather than guessed, the scan's
 * fail-closed T-51-06 posture) and delegates the
 * choice to `selectCensusExe`. Falls back to the largest exe (by file size)
 * when none import `steam_api(64)?.dll` at all -- its import table is then
 * `arch: 'none'`, `symbols: []`, classified `no-steam-api` (or runtime-loaded
 * `missing-symbols`).
 */
function chooseExe(
  appId: string,
  exePaths: string[],
  persistedArch: 'x86' | 'x64' | undefined
): { chosen: ChosenExe; archNote: string } | null {
  let largest: { path: string; size: number } | null = null
  const candidates: ChosenExe[] = []

  for (const exePath of exePaths) {
    try {
      const size = statSync(exePath).size
      if (!largest || size > largest.size) {
        largest = { path: exePath, size }
      }
    } catch {
      continue
    }

    const table = readImportTable(exePath, appId)
    if (!table) {
      continue
    }
    if (table.arch !== 'none') {
      candidates.push({ path: exePath, table })
    }
  }

  const selected = selectCensusExe(candidates, persistedArch)
  if (selected) return selected
  if (!largest) {
    return null
  }
  return {
    chosen: {
      path: largest.path,
      table: { dll: null, arch: 'none', symbols: [], conflict: false }
    },
    archNote: ''
  }
}

/** Never throws; the app-written metadata cache, or null when absent. */
function loadSteamMetadataText(): string | null {
  try {
    return readFileSync(STEAM_METADATA_PATH, 'utf-8')
  } catch {
    return null
  }
}

/** One `gamelib-steambridge-cli` call that never throws on a transport failure:
 * a failure (spawn error, non-zero exit, unparseable output) is not a result,
 * so it is logged to stderr, counted in the footer's scan warnings (63 WR-02)
 * and answered with `fallback`. A missing binary is caught up front by
 * `runCensus`. `subject` is only ever printed as its basename. */
function bridgeCli<Op extends SteambridgeCliOp>(
  op: Op,
  args: SteambridgeCliArgsFor<Op>,
  subject: string,
  fallback: SteambridgeCliResultFor<Op>
): SteambridgeCliResultFor<Op> {
  try {
    return runSteambridgeCliSync(op, args)
  } catch (error) {
    reportScanCliFailure(`gamelib-steambridge-cli ${op}`, subject, error)
    return fallback
  }
}

function readVersionsOrEmpty(path: string): string[] {
  return bridgeCli('interface_versions', { path }, path, { versions: [] })
    .versions
}

function usesRuntimeInterfaceLookup(symbols: string[]): boolean {
  return bridgeCli('runtime_lookup', { symbols }, 'symbols', {
    runtimeLookup: false
  }).runtimeLookup
}

function unrealLayoutOf(
  bottleDir: string,
  dir: string
): SteambridgeCliResultFor<'unreal_layout'> {
  return bridgeCli('unreal_layout', { bottleDir, dir }, dir, null)
}

function classifyInstalledTitle(
  entry: ManifestEntry,
  playVerifiedSet: Set<string>,
  persistedArch: 'x86' | 'x64' | undefined,
  appLogTexts: AppLogFile[],
  persistedScan: PersistedScanVerdict | undefined
): CensusRow {
  const playVerified = playVerifiedSet.has(entry.appid)

  const exePaths: string[] = []
  walkExes(entry.installPath, 0, exePaths)

  let topLevel: string[] = []
  try {
    topLevel = readdirSync(entry.installPath)
  } catch {
    // unreadable install dir -- engine stays unknown
  }
  const engine = detectEngine([
    ...topLevel,
    ...exePaths.map((p) => basename(p))
  ])

  // Census-only stand-in choice (the census has no launch config): an Unreal
  // install launches its root-level bootstrap stub, not the Shipping exe the
  // stub starts. The layout probe is the CLI's `unreal_layout` (the shared Rust walk).
  const bottleDir = join(BOTTLES_DIR, entry.bottleName)
  const ueLayout = unrealLayoutOf(bottleDir, entry.installPath)
  const rootExes = exePaths.filter((p) => dirname(p) === entry.installPath)
  const selected = chooseExe(
    entry.appid,
    ueLayout && rootExes.length > 0 ? rootExes : exePaths,
    persistedArch
  )
  if (!selected) {
    return classifyCensusTitle({
      appid: entry.appid,
      name: entry.name,
      installdir: entry.installdir,
      playVerified,
      evidence: collectEvidence(entry, appLogTexts, engine, false),
      exe: null
    })
  }

  const { chosen, archNote } = selected
  const steamDrm = scanExeSteamDrm(chosen.path)
  // D-53-10: the arch the exe launches as (AnyCPU without 32BIT flags is x64).
  const effectiveArch = bridgeCli(
    'effective_arch',
    { path: chosen.path },
    chosen.path,
    { arch: null }
  ).arch
  const { symbols } = chosen.table
  const arch: 'x86' | 'x64' | 'none' =
    chosen.table.arch !== 'none' && effectiveArch
      ? effectiveArch
      : chosen.table.arch
  let dllVersions: string[] = []
  let exeVersions: string[] = []

  let runtimeLoadedDll: RuntimeDllName | null = null
  let shimOnlyRuntimeDll: ReturnType<
    typeof pickRuntimeSteamApiDll
  >['shimOnlyRuntimeDll'] = null
  let managed: CensusManaged | null = null
  let importerEvidence: CensusTitleInput['importerEvidence'] = null
  if (arch === 'none') {
    // D-53-12: every scan question below is answered by the CLI's Rust walks,
    // in the order the install placement asks them. Only the stand-in exe
    // choice above is census-only (the census has no launch config).
    const walkRoot = bridgeCli(
      'walk_root',
      {
        bottleDir,
        exePath: chosen.path,
        installPath: entry.installPath
      },
      chosen.path,
      { root: dirname(chosen.path) }
    ).root
    const unreal = unrealLayoutOf(bottleDir, dirname(chosen.path))
    const runtimeDlls = bridgeCli(
      'runtime_dlls',
      {
        root: walkRoot,
        extraRoots: unreal?.steamworksDir ? [unreal.steamworksDir] : []
      },
      walkRoot,
      { dlls: [] }
    ).dlls
    const names = (['steam_api.dll', 'steam_api64.dll'] as const).filter((n) =>
      runtimeDlls.some((d) => d.name === n)
    )
    const launchName =
      effectiveArch === 'x64'
        ? 'steam_api64.dll'
        : effectiveArch === 'x86'
          ? 'steam_api.dll'
          : null
    const considered =
      launchName !== null && names.includes(launchName) ? [launchName] : names
    const found = runtimeDlls
      .filter((d) => considered.includes(d.name))
      .map((d) => ({
        name: d.name,
        provenance: !d.isGamelibShim
          ? ('original' as const)
          : readOriginalBackup(d.path)
            ? ('shim-backed' as const)
            : ('shim-only' as const),
        path: d.path
      }))
    ;({ runtimeLoadedDll, shimOnlyRuntimeDll } = pickRuntimeSteamApiDll(
      found,
      persistedScan
    ))
    const rtName = runtimeLoadedDll ?? shimOnlyRuntimeDll?.dll ?? null
    if (rtName) {
      const rtArch = rtName === 'steam_api64.dll' ? 'x64' : 'x86'
      const { warnings: managedWarnings, ...scanned } = bridgeCli(
        'managed_scan',
        { bottleDir, exePath: chosen.path, arch: rtArch },
        chosen.path,
        { kind: 'none', warnings: [] }
      )
      countWalkWarnings(managedWarnings)
      managed = scanned
      if (runtimeLoadedDll) {
        const walked = bridgeCli(
          'importer_pes',
          {
            root: walkRoot,
            excludePath: chosen.path,
            appId: entry.appid,
            priorityPaths: unreal?.shippingExes ?? []
          },
          chosen.path,
          { importers: [], warnings: [] }
        )
        countWalkWarnings(walked.warnings)
        const importers = walked.importers.filter((i) => i.arch === rtArch)
        const merged = [...new Set(importers.flatMap((i) => i.symbols))]
        if (importers.length > 0) {
          const original = found.find(
            (f) => f.name === rtName && f.provenance === 'original'
          )
          const backup = found.find(
            (f) => f.name === rtName && f.provenance === 'shim-backed'
          )
          const versionSource =
            original?.path ?? (backup ? readOriginalBackup(backup.path) : null)
          const dllV = versionSource
            ? readVersionsOrEmpty(versionSource)
            : Object.values(persistedScan?.interfaceVersions ?? {})
          const exeV = usesRuntimeInterfaceLookup(merged)
            ? importers.flatMap((i) => readVersionsOrEmpty(i.path))
            : []
          importerEvidence = {
            symbols: merged,
            dllVersions: dllV,
            exeVersions: exeV
          }
        }
      }
    }
  }

  if (arch !== 'none') {
    const dllName = arch === 'x64' ? 'steam_api64.dll' : 'steam_api.dll'
    const dllPath = join(dirname(chosen.path), dllName)
    if (existsSync(dllPath)) {
      try {
        const buf = readFileSync(dllPath)
        if (!isGameLibShimBytes(buf)) {
          dllVersions = readVersionsOrEmpty(dllPath)
        } else {
          // Quick 261024-uir: the dll is the shim. Read the original from its
          // .gamelib-orig backup, else the persisted verdict's interface
          // versions -- the live path's persistedInterfaceVersions fallback.
          const backup = readOriginalBackup(dllPath)
          dllVersions = backup
            ? readVersionsOrEmpty(backup)
            : Object.values(persistedScan?.interfaceVersions ?? {})
        }
      } catch {
        // unreadable original dll -- leave dllVersions empty, same as "not found"
      }
    }

    if (usesRuntimeInterfaceLookup(symbols)) {
      exeVersions = readVersionsOrEmpty(chosen.path)
    }
  }

  const judgedArch: 'x86' | 'x64' | 'none' =
    arch !== 'none'
      ? arch
      : runtimeLoadedDll
        ? RUNTIME_DLL_ARCH[runtimeLoadedDll]
        : 'none'
  const judged = [
    ...symbols,
    ...(importerEvidence?.symbols ?? []),
    ...(managed?.kind === 'mono' ? managed.symbols : [])
  ]
  judgedSymbols.push({
    appid: entry.appid,
    arch: judgedArch,
    symbols: judged
  })
  // D-53-15: unscanned IL2CPP Steam usage is never assumed init-only.
  const initOnly = isInitOnlyImportSet(judged) && managed?.kind !== 'il2cpp'
  const evidence = collectEvidence(
    entry,
    appLogTexts,
    engine,
    initOnly,
    steamDrm?.hasBindSection === true && steamDrm.cegMarkers.length === 0
  )

  return classifyCensusTitle({
    appid: entry.appid,
    name: entry.name,
    installdir: entry.installdir,
    playVerified,
    runtimeLoadedDll,
    shimOnlyRuntimeDll,
    steamDrm,
    archNote: archNote || undefined,
    evidence,
    managed,
    importerEvidence,
    launchArch: effectiveArch,
    exe: { arch, symbols, dllVersions, exeVersions }
  })
}

/** Quick 261024-br4 / D-09: the Rust `scan_steam_drm` scanner via the CLI. A
 * failed parse or a read error reads as null -- not CEG. A CLI failure is also
 * null but is reported (63 WR-02). Read-only. */
function scanExeSteamDrm(
  exePath: string
): { cegMarkers: string[]; hasBindSection: boolean } | null {
  try {
    const result = runScanCliSync('scan_steam_drm', { exePath })
    return result.parsed && result.readError === null
      ? { cegMarkers: result.cegMarkers, hasBindSection: result.hasBindSection }
      : null
  } catch (error) {
    reportScanCliFailure('gamelib-scan-cli scan_steam_drm', exePath, error)
    return null
  }
}

/** Enumerates every bridge-routed bottle's `appmanifest_*.acf`, de-duped by
 * appid (first occurrence wins -- a title installed in more than one bottle
 * at once is an operator-side artifact, not two distinct owned titles), and
 * classifies each. Read-only throughout: never writes into a bottle, never
 * prints an ACF field beyond appid/name/installdir (T-51-39). */
let lastLogsRead: string[] = []

/**
 * Phase 82 Plan 02 (D-05): a census over zero titles proves nothing -- no bottles, no manifests or a
 * broken bottle walk all printed an empty table and exited 0. Zero inputs must fail, with a message
 * that says so, so the empty case can never be read as "every title is covered".
 */
export function assertCensusInputs(count: number): void {
  if (!Number.isInteger(count) || count < 1) {
    throw new Error(
      `bridge-census: zero inputs (${String(count)} installed titles found in any bridge bottle); ` +
        'a census over nothing is a failure, not a clean pass. Install a title through the bridge ' +
        'or check that the bottle directories are readable.'
    )
  }
}

export function runCensus(): CensusRow[] {
  // 63 WR-02: without the CLI every exe would read as "no delay imports, not
  // CEG" and the verdict table would be plausible but wrong. Abort instead.
  assertScanCliPresent()
  assertSteamfilesCliPresent()
  assertSteambridgeCliPresent()
  resetCensusAccumulators()
  const playVerifiedSet = loadPlayVerified()
  const metadataText = loadSteamMetadataText()
  const appLogs = findAppLogs()
  const appLogTexts: AppLogFile[] = appLogs.texts.map((text, i) => ({
    name: parallelAt(appLogs.names, i, 'appLogs.names'),
    mtimeMs: parallelAt(appLogs.mtimes, i, 'appLogs.mtimes'),
    text,
    path: parallelAt(appLogs.paths, i, 'appLogs.paths'),
    size: parallelAt(appLogs.sizes, i, 'appLogs.sizes')
  }))
  lastLogsRead = appLogs.names
  const seen = new Map<string, ManifestEntry>()

  for (const bottleDir of findBridgeBottles()) {
    const steamappsDir = join(bottleDir, STEAMAPPS_SUBPATH)
    for (const entry of readManifests(steamappsDir, basename(bottleDir))) {
      if (!seen.has(entry.appid)) {
        seen.set(entry.appid, entry)
      }
    }
  }

  const rows: CensusRow[] = []
  for (const entry of seen.values()) {
    rows.push(
      classifyInstalledTitle(
        entry,
        playVerifiedSet,
        readPersistedScanArch(metadataText, entry.appid),
        appLogTexts,
        readPersistedScanVerdict(metadataText, entry.appid)
      )
    )
  }
  return rows
}

/** Phase 58 (D-08): the TCP-mode helper `NET` line grammar. 58-07's emitter
 * writes exactly this text; the regex anchors at the start of an attributed
 * helper payload (after `[ts]`) so a NET-looking string inside another
 * category's payload can never match (T-58-14). */
export const NET_LINE_RE =
  /^\[[^\]]*\]\s+NET\s+role=(game|helper) kind=(join|send|recv|path|oversize) iface=(Matchmaking|Networking|Sockets|Messages) cb=(0|[1-9]\d{0,4}) n=(0|[1-9]\d{0,9}) path=(direct|relayed|unknown)$/

export interface NetEvent {
  role: 'game' | 'helper'
  kind: 'join' | 'send' | 'recv' | 'path' | 'oversize'
  iface: 'Matchmaking' | 'Networking' | 'Sockets' | 'Messages'
  cb: number
  n: number
  path: 'direct' | 'relayed' | 'unknown'
}

/** Parses one attributed helper payload as a NET event; null otherwise. */
export function parseNetLine(payload: string): NetEvent | null {
  if (payload.length > 256) return null
  const m = NET_LINE_RE.exec(payload)
  if (!m) return null
  return {
    role: m[1] as NetEvent['role'],
    kind: m[2] as NetEvent['kind'],
    iface: m[3] as NetEvent['iface'],
    cb: Number(m[4]),
    n: Number(m[5]),
    path: m[6] as NetEvent['path']
  }
}

/** Phase 58-27: direction evidence from helper CALL lines. The helper logs a
 * CALL only after dispatching a shim wire request that returned STATUS_OK
 * (bridge_helper.c, once per method per process), so these are
 * game-originated by construction. Host = the game accepted a peer; client =
 * the game connected or joined. */
export const NET_DIRECTION_CALL_RE =
  /^\[[^\]]*\]\s+CALL\s+(SteamNetworkingSockets\d{3}\.AcceptConnection|SteamNetworking\d{3}\.AcceptP2PSessionWithUser|SteamNetworkingSockets\d{3}\.ConnectP2P|SteamMatchMaking\d{3}\.JoinLobby)$/

export interface MultiplayerVerdict {
  status: 'verified' | 'unverified'
  mode: 'tcp' | 'drm'
  /** Direction fields are reported only and never widen `status`. */
  host: boolean
  client: boolean
  join: boolean
  send: boolean
  recv: boolean
  path: 'direct' | 'relayed' | 'unknown'
  oversize: number
  detail: string
}

const DRM_SEND_SUFFIXES = [
  '_SendP2PPacket',
  '_SendMessageToConnection',
  '_SendMessages',
  '_SendMessageToUser'
]
const DRM_RECV_SUFFIXES = [
  '_ReadP2PPacket',
  '_ReceiveMessagesOnConnection',
  '_ReceiveMessagesOnPollGroup',
  '_ReceiveMessagesOnChannel'
]

/** D-08a clause names only: never a peer value or SteamID (T-58-15). */
function legacyP2pMissing(p: {
  request: boolean
  accepted: boolean
  send: boolean
  read: boolean
}): string {
  const missing: string[] = []
  if (!p.request) missing.push('no 1202 naming a peer')
  else if (!p.accepted) missing.push('no Accept after 1202 for that peer')
  if (!p.send) missing.push('no nonzero send to the peer')
  if (!p.read) missing.push('no nonzero read from the peer')
  return 'D-08a: ' + missing.join(', ')
}

function missingDetail(join: boolean, send: boolean, recv: boolean): string {
  const missing: string[] = []
  if (!join) missing.push('no game-originated join')
  if (!send) missing.push('no game-originated send')
  if (!recv) missing.push('no game-originated receive')
  return missing.join('; ')
}

/** Phase 58 (D-08 items 1 and 2): strict multiplayer evidence verdict for one
 * appid and one launch segment. helper-role lines never count; the
 * direct/relayed marker is reported, never gating (D-06). Item 3 (operator
 * sees both players move) is a UAT result and is never inferred. Pure;
 * detail carries fixed phrases and counts only (T-58-15). */
export function classifyMultiplayerEvidence(input: {
  appid: string
  drmMode: boolean
  appLogTexts: AppLogText[]
  /** The CLI the `drm_evidence` op runs through (a test's; default the real one). */
  run?: SteambridgeCliRun
}): MultiplayerVerdict {
  const mode: 'tcp' | 'drm' = input.drmMode ? 'drm' : 'tcp'
  const base = {
    mode,
    host: false,
    client: false,
    join: false,
    send: false,
    recv: false,
    path: 'unknown' as const,
    oversize: 0
  }
  if (input.drmMode) {
    const answer = readDrmEvidence(input.appid, input.appLogTexts, input.run)
    if (answer.segment === null) {
      return { ...base, status: 'unverified', detail: 'no DRM-mode anchor' }
    }
    const e = answer.evidence
    if (!e.anchored) {
      return { ...base, status: 'unverified', detail: 'no DRM-mode anchor' }
    }
    if (e.pidConflict) {
      return {
        ...base,
        status: 'unverified',
        detail: 'game/helper pid conflict'
      }
    }
    const standardJoin = e.gameLobbyEnterOk || e.gameConnStates.includes(3)
    // D-08a applies only when the title never delivered 504 or 1221 at all;
    // it never widens the 504 / 1221 path.
    const legacyP2p =
      !standardJoin &&
      !e.gameCallbacks.includes(504) &&
      !e.gameCallbacks.includes(1221)
    const p2p = legacyP2p ? answer.legacyP2p : null
    const join = standardJoin || (p2p?.complete ?? false)
    const send = e.gameCalls.some((c) =>
      DRM_SEND_SUFFIXES.some((s) => c.endsWith(s))
    )
    const recv = e.gameCalls.some((c) =>
      DRM_RECV_SUFFIXES.some((s) => c.endsWith(s))
    )
    const verified = join && send && recv
    let detail = verified
      ? p2p
        ? 'game join (D-08a legacy P2P), send and receive observed'
        : 'game join, send and receive observed'
      : ''
    if (!verified) {
      detail = missingDetail(join, send, recv)
      if (
        !join &&
        e.gameCallbacks.length > 0 &&
        e.gameCallbacks.every((id) => id === 1202)
      ) {
        detail += '; only P2PSessionRequest_t (1202) seen'
      }
      if (p2p && !p2p.complete) detail += '; ' + legacyP2pMissing(p2p)
    }
    return {
      ...base,
      status: verified ? 'verified' : 'unverified',
      join,
      send,
      recv,
      detail
    }
  }
  const segment = appLogSegmentFor(input.appid, input.appLogTexts)
  if (segment === null) {
    return { ...base, status: 'unverified', detail: 'no HELLO' }
  }
  let join = false
  let send = false
  let recv = false
  let oversize = 0
  let host = false
  let client = false
  const paths: Array<'direct' | 'relayed'> = []
  for (const payload of attributeHelperLines(input.appid, segment)) {
    const dir = NET_DIRECTION_CALL_RE.exec(payload)
    if (dir) {
      if (
        /\.(AcceptConnection|AcceptP2PSessionWithUser)$/.test(capture(dir, 1))
      ) {
        host = true
      } else client = true
      continue
    }
    const ev = parseNetLine(payload)
    if (!ev) continue
    if (ev.kind === 'oversize') oversize++
    if (ev.role !== 'game') continue
    if (ev.kind === 'join') join = true
    else if (ev.kind === 'send') send = true
    else if (ev.kind === 'recv') recv = true
    if ((ev.kind === 'join' || ev.kind === 'recv') && ev.path !== 'unknown') {
      paths.push(ev.path)
    }
  }
  const verified = join && send && recv
  let detail = verified
    ? 'game join, send and receive observed'
    : missingDetail(join, send, recv)
  if (paths.length > 0 && paths.some((p) => p !== paths[0])) {
    detail += '; mixed direct and relayed paths'
  }
  if (oversize > 0) detail += `; ${oversize} oversize message(s)`
  return {
    ...base,
    status: verified ? 'verified' : 'unverified',
    host,
    client,
    join,
    send,
    recv,
    path: paths[0] ?? 'unknown',
    oversize,
    detail
  }
}

/** Phase 58: `--multiplayer <appid> [--drm] [--log <file>]` argument parse.
 * null = usage. */
export function parseMultiplayerArgs(
  argv: string[]
): { appid: string; drm: boolean; log?: string } | null {
  const i = argv.indexOf('--multiplayer')
  if (i < 0) return null
  const appid = argv[i + 1]
  if (appid === undefined || !/^\d+$/.test(appid)) return null
  const rest = argv.slice(i + 2).filter((a) => a !== '--json')
  let drm = false
  let log: string | undefined
  for (let k = 0; k < rest.length; k++) {
    if (rest[k] === '--drm' && !drm) drm = true
    else if (rest[k] === '--log' && log === undefined) {
      const v = rest[++k]
      if (v === undefined || v === '' || v.startsWith('--')) return null
      log = v
    } else return null
  }
  return log === undefined ? { appid, drm } : { appid, drm, log }
}

/** 58-27 (T-58-86): `--log <file>` reads exactly one regular file, capped at
 * the app-log size cap. Exits 2 with a fixed message on refusal. */
function readExplicitLog(path: string): {
  names: string[]
  texts: string[]
  mtimes: number[]
  paths: string[]
  sizes: number[]
} {
  let st
  try {
    st = statSync(path)
  } catch {
    console.error('bridge-census: --log file is not readable')
    process.exit(2)
  }
  if (!st.isFile()) {
    console.error('bridge-census: --log must name a regular file')
    process.exit(2)
  }
  if (st.size > MAX_APP_LOG_BYTES) {
    console.error('bridge-census: --log file exceeds the size cap')
    process.exit(2)
  }
  const read = readTail(path, MAX_APP_LOG_BYTES)
  if (read === null) {
    console.error('bridge-census: --log file is not readable')
    process.exit(2)
  }
  // The `drm_evidence` op wants an absolute path and never follows a link
  // (the read above did): name the file it really is.
  const real = realpathSync(path)
  return {
    names: [basename(path)],
    texts: [read.text],
    mtimes: [st.mtimeMs],
    paths: [real],
    sizes: [read.size]
  }
}

function main(): void {
  if (process.argv.includes('--multiplayer')) {
    const args = parseMultiplayerArgs(process.argv.slice(2))
    if (!args) {
      console.error(
        'usage: bridge-census --multiplayer <appid> [--drm] [--log <file>] [--json]'
      )
      process.exit(2)
    }
    const logs = args.log ? readExplicitLog(args.log) : findAppLogs()
    const verdict = classifyMultiplayerEvidence({
      appid: args.appid,
      drmMode: args.drm,
      appLogTexts: logs.texts.map((text, i) => ({
        name: parallelAt(logs.names, i, 'logs.names'),
        mtimeMs: parallelAt(logs.mtimes, i, 'logs.mtimes'),
        text,
        path: parallelAt(logs.paths, i, 'logs.paths'),
        size: parallelAt(logs.sizes, i, 'logs.sizes')
      }))
    })
    if (process.argv.includes('--json')) {
      console.log(JSON.stringify({ appid: args.appid, ...verdict }, null, 2))
    } else {
      console.log(
        `multiplayer ${args.appid} ${verdict.mode}: ${verdict.status} join=${+verdict.join} send=${+verdict.send} recv=${+verdict.recv} path=${verdict.path} oversize=${verdict.oversize} host=${+verdict.host} client=${+verdict.client} — ${verdict.detail}`
      )
    }
    return
  }
  const rows = runCensus()
  assertCensusInputs(rows.length)
  if (process.argv.includes('--json')) {
    console.log(JSON.stringify(rows, null, 2))
    return
  }
  console.log(formatCensusMarkdown(rows))
  console.log(`Logs read: ${lastLogsRead.join(', ') || '(none)'}`)
  const x86 = countX86ModernOrFlat(judgedSymbols)
  console.log(
    `x86 titles needing modern SteamInternal_* or flat API: ${x86.count} (${x86.appids.join(', ') || 'none'})`
  )
  const x86Unexported = countX86ModernOrFlatUnexported(judgedSymbols)
  console.log(
    `x86 titles whose modern SteamInternal_* or flat API need the x86 shim does not export: ${x86Unexported.count} (${x86Unexported.appids.join(', ') || 'none'})`
  )
  console.log(`Scan warnings: ${scanWarnings}`)
}

// `require.main === module` idiom doesn't survive `runTs.cjs` bundling into
// a private tmpdir (same reasoning as `extractProtonInventory.ts`'s own
// bottom guard) -- but this module is also imported directly by its jest
// suite, so `JEST_WORKER_ID` still reliably distinguishes "imported under
// test" from "run as the CLI entrypoint".
if (!process.env.JEST_WORKER_ID) {
  try {
    main()
  } catch (error: unknown) {
    console.error(error)
    process.exit(1)
  }
}
