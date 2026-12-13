/**
 * Phase 51 Plan 18, Task 1: unit tests for the pure half of the closing
 * census tool -- `classifyCensusTitle` and `summarizeCensus`. Per the task's
 * own contract these are exercised against FIXTURE inputs only (no
 * filesystem, no scan spawn, no real bottle) -- the impure I/O half
 * (bottle enumeration, ACF parsing, the CLI scans, file reads) is only
 * exercised live via `pnpm bridge-census` (the plan's second `<verify>`
 * line), never here.
 *
 * Phase 95 plan 12: the classifier's coverage dependencies are the Rust
 * `gamelib-steambridge-cli`'s answers (`coverage_evaluate`, `managed_partition`,
 * `shim_exports`, `verdict_parse`). Most cases below rely on the real,
 * currently-shipped coverage data (the census tool's whole point is to measure
 * against whatever the build actually ships), so they run over answers RECORDED
 * from that CLI (`fixtures/steambridgeCliReplay.ts`): no binary is needed here,
 * and a question nobody recorded fails. Only the 'win64-no-shim' structural
 * case injects `x64ShimBuilt: () => false`, because the real x64 set is
 * non-empty since 51-15's D-51-13 GO.
 */

import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { at } from './fixtures/indexed'

import {
  type CensusCoverageDeps,
  assertCensusInputs,
  appLogSegmentFor,
  attributeHelperLines,
  censusAccumulators,
  classifyBridgeEvidence,
  classifyBridgeLogs,
  classifyMultiplayerEvidence,
  parseMultiplayerArgs,
  parseNetLine,
  findUnityPlayerLogs,
  resetCensusAccumulators,
  selectLatestUnrealLogs,
  classifyCensusTitle as classifyCensusTitleWith,
  countX86ModernOrFlat,
  countX86ModernOrFlatUnexported,
  detectEngine,
  isInitOnlyImportSet,
  formatCensusMarkdown,
  makeCoverageDeps,
  pickRuntimeSteamApiDll,
  readDrmEvidence,
  readManifests,
  readPersistedScanArch,
  readPersistedScanVerdict,
  selectCensusExe,
  sliceAppLogSegment,
  summarizeCensus,
  type AppLogText,
  type CensusRow
} from '../bridgeCensus'
import { resolveSteambridgeCliPath } from '../gamelibSteambridgeCli'
import { replayCli, replayCliOverFiles } from './fixtures/steambridgeCliReplay'

/** The end-to-end census test needs the built Rust CLI; `pnpm steambridge-cli:build` builds it. */
const itBuilt = existsSync(resolveSteambridgeCliPath()) ? it : it.skip

/**
 * Log files on disk for the tests that read DRM evidence (97.1-02): the Rust `drm_evidence` op takes file paths and
 * sizes, never text, so a test writes its log to a file and names it, as the census does. One directory per run,
 * removed after; the answers come from the recorded CLI keyed by the files' content (`replayCliOverFiles`).
 */
let diskLogDir: string | null = null
let diskLogCount = 0

function diskLog(name: string, mtimeMs: number, text: string): AppLogText {
  diskLogDir ??= mkdtempSync(join(tmpdir(), 'gamelib-census-drm-'))
  const path = join(diskLogDir, `${String(diskLogCount++)}-${name}`)
  writeFileSync(path, text)
  return { name, mtimeMs, text, path, size: Buffer.byteLength(text) }
}

afterAll(() => {
  if (diskLogDir !== null) rmSync(diskLogDir, { recursive: true, force: true })
})

/** The coverage dependencies over the recorded CLI answers. */
const recordedDeps = makeCoverageDeps(replayCli)

/** `classifyCensusTitle` over the recorded answers unless a case injects its own. */
const classifyCensusTitle = (
  input: Parameters<typeof classifyCensusTitleWith>[0],
  deps: CensusCoverageDeps = recordedDeps
): ReturnType<typeof classifyCensusTitleWith> =>
  classifyCensusTitleWith(input, deps)

/** `verdict_parse` over the recorded answers. */
const parseRecorded = (record: unknown) =>
  replayCli('verdict_parse', { record })

/** A whole `bridge.scan` record: what the app persists, and what Rust's verdict reader accepts. */
const fullScan = (over: Record<string, unknown> = {}): unknown => ({
  status: 'clean',
  arch: 'x64',
  missingSymbols: [],
  interfaceVersions: {},
  stubbedInterfaces: [],
  shimExportSetVersion: '0123456789ab',
  scannedAt: '2026-12-01T00:00:00.000Z',
  ...over
})

describe('classifyCensusTitle', () => {
  it('an x86 import set fully covered by the shipped shim classifies "bridge"', () => {
    const row = classifyCensusTitle({
      appid: '206060',
      name: 'Avernum 6',
      installdir: 'Avernum 6',
      exe: {
        arch: 'x86',
        symbols: ['SteamUser'],
        dllVersions: ['SteamUser023'],
        exeVersions: []
      }
    })

    expect(row.class).toBe('bridge')
    expect(row.detail).toBe('')
  })

  it('x64 with an empty SHIM64 export set classifies "win64-no-shim" without evaluating coverage', () => {
    const coverageEvaluate = jest.fn()
    const partitionManagedImports = jest.fn()

    const row = classifyCensusTitle(
      {
        appid: '411300',
        name: 'ELEX',
        installdir: 'ELEX',
        exe: {
          arch: 'x64',
          symbols: ['SteamUser'],
          dllVersions: ['SteamUser019'],
          exeVersions: []
        }
      },
      {
        coverageEvaluate,
        partitionManagedImports,
        x64ShimBuilt: () => false
      }
    )

    expect(row.class).toBe('win64-no-shim')
    expect(coverageEvaluate).not.toHaveBeenCalled()
    expect(partitionManagedImports).not.toHaveBeenCalled()
  })

  it('x64 covered by the real shipped SHIM64 set classifies "bridge"', () => {
    const row = classifyCensusTitle({
      appid: '63000',
      name: 'Hoard (x64 fixture)',
      installdir: 'Hoard',
      exe: {
        arch: 'x64',
        symbols: ['SteamUserStats'],
        dllVersions: ['STEAMUSERSTATS_INTERFACE_VERSION011'],
        exeVersions: []
      }
    })

    expect(row.class).toBe('bridge')
  })

  it('a plain missing exported symbol classifies "missing-symbols" carrying the list', () => {
    const row = classifyCensusTitle({
      appid: '999001',
      name: 'Missing Symbol Fixture',
      installdir: 'Missing Symbol Fixture',
      exe: {
        arch: 'x86',
        symbols: ['SteamAPI_Init', 'SteamAPI_SteamScreenshots_v003'],
        dllVersions: [],
        exeVersions: []
      }
    })

    expect(row.class).toBe('missing-symbols')
    expect(row.detail).toBe('SteamAPI_SteamScreenshots_v003')
  })

  it('an unresolved interface version classifies "unknown-version" with the "<Family>@unknown-version" entry', () => {
    const row = classifyCensusTitle({
      appid: '999002',
      name: 'Unknown Version Fixture',
      installdir: 'Unknown Version Fixture',
      exe: {
        arch: 'x86',
        symbols: ['SteamUser'],
        dllVersions: [],
        exeVersions: []
      }
    })

    expect(row.class).toBe('unknown-version')
    expect(row.detail).toBe('SteamUser@unknown-version')
  })

  it('a title with detected CEG markers classifies "known-bad" / drm-wrapped, regardless of its exe', () => {
    const row = classifyCensusTitle({
      appid: '123456',
      name: 'Known Bad Fixture',
      installdir: 'Known Bad Fixture',
      steamDrm: { cegMarkers: ['STEAM_GUIDD'], hasBindSection: false },
      exe: {
        arch: 'x86',
        symbols: ['SteamUser'],
        dllVersions: ['SteamUser023'],
        exeVersions: []
      }
    })

    expect(row.class).toBe('known-bad')
    expect(row.detail).toBe('drm-wrapped')
  })

  it('no scannable PE exe found under installdir classifies "no-binary"', () => {
    const row = classifyCensusTitle({
      appid: '38410',
      name: 'Fallout 2',
      installdir: 'Fallout 2',
      exe: null
    })

    expect(row.class).toBe('no-binary')
  })

  it('an exe with no steam_api import and no steam_api dll in the tree classifies "no-steam-api" (routed, labelled)', () => {
    const row = classifyCensusTitle({
      appid: '2706020',
      name: 'All Will Fall',
      installdir: 'All Will Fall',
      exe: {
        arch: 'none',
        symbols: [],
        dllVersions: [],
        exeVersions: []
      }
    })

    expect(row.class).toBe('no-steam-api')
    expect(row.detail).toBe(
      'launch exe imports no steam_api and none ships in the install tree'
    )
    expect(summarizeCensus([row]).covered).toBe(1)
  })

  it('an exe with no import but a shipped steam_api64.dll classifies "missing-symbols" with the runtime-loaded marker', () => {
    const row = classifyCensusTitle({
      appid: '1',
      name: 'Loader',
      installdir: 'Loader',
      runtimeLoadedDll: 'steam_api64.dll',
      exe: { arch: 'none', symbols: [], dllVersions: [], exeVersions: [] }
    })

    expect(row.class).toBe('missing-symbols')
    expect(row.detail).toBe('steam_api64.dll@runtime-loaded')
    expect(summarizeCensus([row]).covered).toBe(0)
  })

  it('playRecorded is true only for a routed row with playVerified', () => {
    const exe = {
      arch: 'x86' as const,
      symbols: ['SteamUser'],
      dllVersions: ['SteamUser023'],
      exeVersions: []
    }
    const mk = (playVerified: boolean, ceg = false) =>
      classifyCensusTitle({
        appid: '1',
        name: 'N',
        installdir: 'N',
        playVerified,
        ...(ceg
          ? {
              steamDrm: { cegMarkers: ['STEAM_GUIDD'], hasBindSection: false }
            }
          : {}),
        exe
      })

    expect(mk(true).playRecorded).toBe(true)
    expect(mk(false).playRecorded).toBe(false)
    expect(mk(true, true).playRecorded).toBe(false)
  })

  it('a row carries only appid, name, installdir, arch, class, detail -- never a path or account field', () => {
    const row = classifyCensusTitle({
      appid: '206040',
      name: 'Avernum 5',
      installdir: 'Avernum 5',
      exe: {
        arch: 'x86',
        symbols: ['SteamUser'],
        dllVersions: ['SteamUser023'],
        exeVersions: []
      }
    })

    expect(Object.keys(row).sort()).toEqual(
      [
        'appid',
        'arch',
        'class',
        'detail',
        'evidence',
        'evidenceDetail',
        'installdir',
        'name',
        'playRecorded'
      ].sort()
    )
  })
})

describe('formatCensusMarkdown', () => {
  it('prints the Play recorded and Evidence columns and the verified summary line', () => {
    const mk = (
      appid: string,
      cls: CensusRow['class'],
      evidence: CensusRow['evidence'],
      evidenceDetail: string,
      playRecorded = false
    ): CensusRow => ({
      appid,
      name: appid,
      installdir: appid,
      arch: 'x86',
      class: cls,
      detail: '',
      playRecorded,
      evidence,
      evidenceDetail
    })
    const out = formatCensusMarkdown([
      mk('1', 'bridge', 'verified', '', true),
      mk('2', 'bridge', 'init-failed', 'SteamAPI_Init'),
      // Every known-bad row is the CEG row (quick 261205-ugd), so it is not routed.
      mk('3', 'known-bad', 'unverified', 'no HELLO')
    ])

    expect(out).toContain(
      '| AppID | Name | Installdir | Arch | Class (static scan) | Play recorded (allowlist) | Evidence | Detail |'
    )
    expect(out).toContain('| bridge | yes | verified |')
    expect(out).toContain('init-failed (SteamAPI_Init)')
    expect(out).toContain('unverified (no HELLO)')
    expect(out).toContain(
      '2 of 3 routed to the bridge; 1 of 3 verified running through the bridge (HELLO + clean game log; 1 init-failed, 1 unverified); 1 of 3 play recorded in the allowlist; 2 of 3 symbols covered by the shim (static scan) (bridge=2, known-bad=1)'
    )
  })
})

describe('summarizeCensus', () => {
  const rows: CensusRow[] = [
    {
      appid: '1',
      name: 'Bridge A',
      installdir: 'Bridge A',
      arch: 'x86',
      class: 'bridge',
      detail: '',
      playRecorded: false,
      evidence: 'unverified',
      evidenceDetail: 'x'
    },
    {
      appid: '2',
      name: 'Bridge B',
      installdir: 'Bridge B',
      arch: 'x64',
      class: 'bridge',
      detail: '',
      playRecorded: false,
      evidence: 'unverified',
      evidenceDetail: 'x'
    },
    {
      appid: '3',
      name: 'Missing',
      installdir: 'Missing',
      arch: 'x86',
      class: 'missing-symbols',
      detail: 'SteamAPI_SteamScreenshots_v003',
      playRecorded: false,
      evidence: 'unverified',
      evidenceDetail: 'x'
    },
    {
      appid: '4',
      name: 'No Binary',
      installdir: 'No Binary',
      arch: 'none',
      class: 'no-binary',
      detail: 'no scannable PE executable found under installdir',
      playRecorded: false,
      evidence: 'unverified',
      evidenceDetail: 'x'
    }
  ]

  it('classes: routed follows the resolver, covered is bridge + no-steam-api', () => {
    const mk = (cls: CensusRow['class'], detail = ''): CensusRow => ({
      appid: cls + detail,
      name: cls,
      installdir: cls,
      arch: 'x86',
      class: cls,
      detail,
      playRecorded: false,
      evidence: 'unverified',
      evidenceDetail: 'x'
    })
    const summary = summarizeCensus([
      mk('bridge'),
      mk('no-steam-api'),
      mk('missing-symbols', 'X'),
      mk('unknown-version', 'Y'),
      mk('known-bad', 'drm-wrapped'),
      mk('win64-no-shim'),
      mk('no-binary')
    ])
    expect(summary.routed).toBe(4)
    expect(summary.covered).toBe(2)
    expect(summary.total).toBe(7)
  })

  it('formatCensusMarkdown keeps the 51-30 prefix', () => {
    const out = formatCensusMarkdown(rows)
    expect(out).toMatch(
      /[0-9]+ of [0-9]+ routed to the bridge; [0-9]+ of [0-9]+ verified running through the bridge/
    )
    expect(out).toContain('symbols covered by the shim')
  })

  it('counts routed per the resolver (scan-miss counts), covered as bridge rows, and total as every row including no-binary', () => {
    const summary = summarizeCensus(rows)

    expect(summary.routed).toBe(3)
    expect(summary.covered).toBe(2)
    expect(summary.total).toBe(4)
    expect(summary.byClass).toEqual({
      bridge: 2,
      'missing-symbols': 1,
      'no-binary': 1
    })
  })

  it('never counts a no-binary row as routed', () => {
    const onlyNoBinary: CensusRow[] = [
      {
        appid: '5',
        name: 'Solo No Binary',
        installdir: 'Solo No Binary',
        arch: 'none',
        class: 'no-binary',
        detail: 'no scannable PE executable found under installdir',
        playRecorded: false,
        evidence: 'unverified',
        evidenceDetail: 'x'
      }
    ]

    expect(summarizeCensus(onlyNoBinary).routed).toBe(0)
    expect(summarizeCensus(onlyNoBinary).covered).toBe(0)
  })
})

describe('quick 261024-br4: detected Steam CEG / SteamStub .bind', () => {
  const coveredExe = {
    arch: 'x86' as const,
    symbols: ['SteamUser'],
    dllVersions: ['SteamUser023'],
    exeVersions: []
  }

  it('CEG markers with no bundled reason classify known-bad "drm-wrapped" and are not routed', () => {
    const row = classifyCensusTitle({
      appid: '200510',
      name: 'XCOM: Enemy Unknown',
      installdir: 'XCom-Enemy-Unknown',
      steamDrm: { cegMarkers: ['STEAM_SPLIT_GUID'], hasBindSection: false },
      exe: coveredExe
    })

    expect(row.class).toBe('known-bad')
    expect(row.detail).toBe('drm-wrapped')
    expect(summarizeCensus([row]).routed).toBe(0)
  })

  it('a .bind section keeps a bridge row bridge and says it is routed to DRM mode', () => {
    const row = classifyCensusTitle({
      appid: '206060',
      name: 'Avernum 6',
      installdir: 'Avernum 6',
      steamDrm: { cegMarkers: [], hasBindSection: true },
      exe: coveredExe
    })

    expect(row.class).toBe('bridge')
    expect(row.detail).toBe(
      'SteamStub .bind: routed to DRM mode (steamclient-layer)'
    )
    expect(summarizeCensus([row]).routed).toBe(1)
  })

  it('a .bind section appends the routed to DRM mode note to an existing detail', () => {
    const row = classifyCensusTitle({
      appid: '1',
      name: 'Unknown Version',
      installdir: 'Unknown Version',
      steamDrm: { cegMarkers: [], hasBindSection: true },
      exe: { ...coveredExe, dllVersions: [] }
    })

    expect(row.class).toBe('unknown-version')
    expect(row.detail).toBe(
      'SteamUser@unknown-version; SteamStub .bind: routed to DRM mode (steamclient-layer)'
    )
  })

  it('a known-bad row never gains the .bind suffix', () => {
    const row = classifyCensusTitle({
      appid: '123456',
      name: 'CEG Fixture',
      installdir: 'CEG Fixture',
      steamDrm: { cegMarkers: ['STEAM_GUIDD'], hasBindSection: true },
      exe: coveredExe
    })

    expect(row.class).toBe('known-bad')
    expect(row.detail).toBe('drm-wrapped')
  })
})

describe('quick 261024-f0w: dual-arch exe selection', () => {
  const x86Table = {
    dll: 'steam_api.dll' as const,
    arch: 'x86' as const,
    symbols: ['SteamAPI_Init', 'SteamAPI_SteamScreenshots_v003'],
    conflict: false
  }
  const x64Table = {
    dll: 'steam_api64.dll' as const,
    arch: 'x64' as const,
    symbols: ['SteamUser'],
    conflict: false
  }
  const aod = [
    { path: 'common/Age of Decadence/AoD.exe', table: x86Table },
    { path: 'common/Age of Decadence/AoD64.exe', table: x64Table }
  ]

  it('readPersistedScanArch reads bridge.scan.arch for the appId', () => {
    const text = JSON.stringify({
      '230070': {
        art_cover: '',
        bridge: {
          steamApi: 'both',
          scan: fullScan()
        }
      }
    })
    expect(readPersistedScanArch(text, '230070', parseRecorded)).toBe('x64')
  })

  it('readPersistedScanArch is total over missing and malformed input', () => {
    const noScan = JSON.stringify({ '1': { bridge: { steamApi: 'both' } } })
    const badArch = JSON.stringify({
      '1': { bridge: { scan: fullScan({ arch: 'arm' }) } }
    })
    // A scan that is not a whole verdict fails Rust's shape: never scanned.
    const partial = JSON.stringify({
      '1': { bridge: { scan: { status: 'clean', arch: 'x64' } } }
    })
    expect(readPersistedScanArch(noScan, '1', parseRecorded)).toBeUndefined()
    expect(readPersistedScanArch(noScan, '2', parseRecorded)).toBeUndefined()
    expect(readPersistedScanArch(badArch, '1', parseRecorded)).toBeUndefined()
    expect(readPersistedScanArch(partial, '1', parseRecorded)).toBeUndefined()
    expect(
      readPersistedScanArch('{not json', '1', parseRecorded)
    ).toBeUndefined()
    expect(readPersistedScanArch('null', '1', parseRecorded)).toBeUndefined()
    expect(readPersistedScanArch(null, '1', parseRecorded)).toBeUndefined()
  })

  it('persisted x64 picks AoD64.exe even though AoD.exe is first', () => {
    const sel = selectCensusExe(aod, 'x64')
    expect(sel?.chosen.path).toContain('AoD64.exe')
    expect(sel?.chosen.table.arch).toBe('x64')
    expect(sel?.archNote).toBe('')
  })

  it('persisted x86 picks AoD.exe', () => {
    const sel = selectCensusExe(aod, 'x86')
    expect(sel?.chosen.path.endsWith('AoD.exe')).toBe(true)
  })

  it('no persisted verdict keeps the first importer and says the arch is unconfirmed', () => {
    const sel = selectCensusExe(aod, undefined)
    expect(sel?.chosen.path.endsWith('AoD.exe')).toBe(true)
    expect(sel?.archNote).toMatch(/dual-arch install/)
    expect(sel?.archNote).toMatch(/unconfirmed/)
  })

  it('a persisted arch absent from the scanned exes falls back with a note', () => {
    const sel = selectCensusExe([at(aod, 0, 'aod')], 'x64')
    expect(sel?.chosen.table.arch).toBe('x86')
    expect(sel?.archNote).toMatch(/not among the scanned exes/)
  })

  it('single-arch and empty candidate lists behave as before', () => {
    expect(selectCensusExe([at(aod, 1, 'aod')], undefined)?.archNote).toBe('')
    expect(selectCensusExe([at(aod, 1, 'aod')], 'x64')?.archNote).toBe('')
    expect(selectCensusExe([], 'x64')).toBeNull()
  })

  it('AoD regression: the selected x64 candidate classifies as arch x64, not the x86 symbol list', () => {
    const sel = selectCensusExe(aod, 'x64')!
    const row = classifyCensusTitle({
      appid: '230070',
      name: 'The Age of Decadence',
      installdir: 'Age of Decadence',
      archNote: sel.archNote || undefined,
      exe: {
        arch: sel.chosen.table.arch,
        symbols: sel.chosen.table.symbols,
        dllVersions: ['SteamUser019'],
        exeVersions: []
      }
    })
    expect(row.arch).toBe('x64')
    expect(row.detail).not.toContain('SteamAPI_SteamScreenshots_v003')
  })

  it('an archNote is appended to the detail', () => {
    const row = classifyCensusTitle({
      appid: '1',
      name: 'N',
      installdir: 'N',
      archNote: 'dual-arch install, arch unconfirmed',
      exe: null
    })
    expect(row.detail).toMatch(/; dual-arch install, arch unconfirmed$/)
  })
})

describe('quick 261024-f0w: classifyBridgeEvidence', () => {
  const hello = (id: string) =>
    `bridge helper [${id}]: [2026-10-23T21:19:34Z] HELLO  shim attached appid=${id}\n`
  const rogueLog =
    'Unity intercepted Exception: EntryPointNotFoundException: SteamAPI_ISteamClient_GetISteamUser assembly:<unknown assembly> type:<unknown type> member:(null)\n' +
    '  at Steamworks.SteamAPI.Init () [0x00000] in <filename unknown>:0\n'
  const clean = 'Initialize engine version: 2021.3\nLoaded scene\n'

  it('1691190 RogueWaters is init-failed carrying the missing symbol', () => {
    expect(
      classifyBridgeEvidence({
        appid: '1691190',
        appLogTexts: [hello('1691190')],
        gameLogTexts: [rogueLog]
      })
    ).toEqual({
      status: 'init-failed',
      detail: 'SteamAPI_ISteamClient_GetISteamUser'
    })
  })

  it('a SteamInternal_ EntryPointNotFoundException is init-failed with that symbol', () => {
    const r = classifyBridgeEvidence({
      appid: '1',
      appLogTexts: [hello('1')],
      gameLogTexts: [
        'EntryPointNotFoundException: SteamInternal_FindOrCreateUserInterface assembly:x'
      ]
    })
    expect(r).toEqual({
      status: 'init-failed',
      detail: 'SteamInternal_FindOrCreateUserInterface'
    })
  })

  it('SteamAPI_Init and SteamAPI_InitEx failure text are init-failed', () => {
    const run = (text: string) =>
      classifyBridgeEvidence({
        appid: '1',
        appLogTexts: [hello('1')],
        gameLogTexts: [text]
      })
    expect(run('[Steamworks.NET] SteamAPI_Init() failed.')).toEqual({
      status: 'init-failed',
      detail: 'SteamAPI_Init'
    })
    expect(run('SteamAPI_InitEx returned false')).toEqual({
      status: 'init-failed',
      detail: 'SteamAPI_InitEx'
    })
  })

  it('a HELLO and a clean game log is verified', () => {
    expect(
      classifyBridgeEvidence({
        appid: '1',
        appLogTexts: [hello('1')],
        gameLogTexts: [clean]
      }).status
    ).toBe('verified')
  })

  it('a HELLO with no game log is unverified', () => {
    expect(
      classifyBridgeEvidence({
        appid: '1',
        appLogTexts: [hello('1')],
        gameLogTexts: []
      })
    ).toEqual({ status: 'unverified', detail: 'no game log found' })
  })

  it('no HELLO is unverified, and near-miss appids do not vouch', () => {
    const run = (appLog: string) =>
      classifyBridgeEvidence({
        appid: '230070',
        appLogTexts: [appLog],
        gameLogTexts: [clean]
      })
    expect(run('')).toEqual({ status: 'unverified', detail: 'no HELLO' })
    expect(run(hello('2300700')).status).toBe('unverified')
    expect(run(hello('23007')).status).toBe('unverified')
    expect(run(hello('230070')).status).toBe('verified')
  })

  it('a bare Init stack frame or a non-Steam missing symbol is not a failure', () => {
    const r = classifyBridgeEvidence({
      appid: '1',
      appLogTexts: [hello('1')],
      gameLogTexts: [
        'at Steamworks.SteamAPI.Init () [0x00000]\nEntryPointNotFoundException: SomeOtherLib_Foo assembly:x'
      ]
    })
    expect(r.status).toBe('verified')
  })

  it('a non-numeric appid is unverified', () => {
    expect(
      classifyBridgeEvidence({
        appid: '1.*',
        appLogTexts: [hello('1')],
        gameLogTexts: [clean]
      }).status
    ).toBe('unverified')
  })

  it('classifyCensusTitle without evidence reads unverified / evidence not collected', () => {
    const row = classifyCensusTitle({
      appid: '1',
      name: 'N',
      installdir: 'N',
      exe: null
    })
    expect(row.evidence).toBe('unverified')
    expect(row.evidenceDetail).toBe('evidence not collected')
  })

  it('summarizeCensus counts verified from evidence, not playRecorded', () => {
    const mk = (
      evidence: CensusRow['evidence'],
      playRecorded: boolean
    ): CensusRow => ({
      appid: evidence,
      name: 'n',
      installdir: 'n',
      arch: 'x86',
      class: 'bridge',
      detail: '',
      playRecorded,
      evidence,
      evidenceDetail: ''
    })
    const s = summarizeCensus([
      mk('verified', false),
      mk('init-failed', true),
      mk('unverified', true)
    ])
    expect(s.verified).toBe(1)
    expect(s.initFailed).toBe(1)
    expect(s.unverified).toBe(1)
    expect(s.playRecorded).toBe(2)
  })
})

describe('quick 261024-uir: shim-placed runtime-loaded steam_api', () => {
  const noImportExe = {
    arch: 'none' as const,
    symbols: [],
    dllVersions: [],
    exeVersions: []
  }
  const classify = (
    found: Parameters<typeof pickRuntimeSteamApiDll>[0],
    scan: Parameters<typeof pickRuntimeSteamApiDll>[1],
    playVerified = false
  ): CensusRow =>
    classifyCensusTitle({
      appid: '284100',
      name: 'Title',
      installdir: 'Title',
      playVerified,
      ...pickRuntimeSteamApiDll(found, scan),
      exe: noImportExe
    })
  const missVerdict = {
    status: 'miss' as const,
    arch: 'x64' as const,
    missingSymbols: [
      'SteamAPI_RestartAppIfNecessary',
      'steam_api64.dll@runtime-loaded'
    ],
    interfaceVersions: {}
  }

  it('no dll at all stays no-steam-api and covered', () => {
    expect(pickRuntimeSteamApiDll([], undefined)).toEqual({
      runtimeLoadedDll: null,
      shimOnlyRuntimeDll: null
    })
    const row = classify([], undefined)
    expect(row.class).toBe('no-steam-api')
    expect(row.detail).toBe(
      'launch exe imports no steam_api and none ships in the install tree'
    )
    expect(summarizeCensus([row]).covered).toBe(1)
  })

  it('shim with backup classifies exactly as the original', () => {
    const picked = pickRuntimeSteamApiDll(
      [{ name: 'steam_api64.dll', provenance: 'shim-backed' }],
      undefined
    )
    expect(picked).toEqual({
      runtimeLoadedDll: 'steam_api64.dll',
      shimOnlyRuntimeDll: null
    })
    const backed = classify(
      [{ name: 'steam_api64.dll', provenance: 'shim-backed' }],
      undefined
    )
    expect(backed).toEqual(
      classify([{ name: 'steam_api64.dll', provenance: 'original' }], undefined)
    )
    expect(backed.class).toBe('missing-symbols')
    expect(backed.detail).toBe('steam_api64.dll@runtime-loaded')
  })

  it('shim-only plus persisted miss verdict is missing-symbols with the persisted symbols', () => {
    const row = classify(
      [{ name: 'steam_api64.dll', provenance: 'shim-only' }],
      missVerdict
    )
    expect(row.class).toBe('missing-symbols')
    expect(row.detail.startsWith('steam_api64.dll@runtime-loaded')).toBe(true)
    expect(row.detail).toContain('SteamAPI_RestartAppIfNecessary')
    expect(row.detail.split('SteamAPI_RestartAppIfNecessary')).toHaveLength(2)
    expect(row.detail.split('@runtime-loaded')).toHaveLength(2)
    const s = summarizeCensus([row])
    expect(s.covered).toBe(0)
    expect(s.routed).toBe(1)
  })

  it('shim-only plus persisted clean verdict is missing-symbols, not covered', () => {
    const row = classify(
      [{ name: 'steam_api64.dll', provenance: 'shim-only' }],
      { ...missVerdict, status: 'clean', missingSymbols: [] }
    )
    expect(row.class).toBe('missing-symbols')
    expect(row.detail.startsWith('steam_api64.dll@runtime-loaded')).toBe(true)
    expect(row.detail).toContain('persisted bridge.scan clean')
    expect(summarizeCensus([row]).covered).toBe(0)
  })

  it('shim-only with no verdict is unconfirmed: routed, not covered, never play-recorded', () => {
    const row = classify(
      [{ name: 'steam_api64.dll', provenance: 'shim-only' }],
      undefined,
      true
    )
    expect(row.class).toBe('unconfirmed')
    expect(row.arch).toBe('none')
    expect(row.playRecorded).toBe(false)
    expect(row.detail).toContain('steam_api64.dll')
    expect(row.detail).not.toMatch(/[/\\]/)
    const s = summarizeCensus([row])
    expect(s.covered).toBe(0)
    expect(s.routed).toBe(1)
  })

  it('picker precedence: original > shim-backed > shim-only; 64 beats 32', () => {
    expect(
      pickRuntimeSteamApiDll(
        [
          { name: 'steam_api64.dll', provenance: 'shim-only' },
          { name: 'steam_api64.dll', provenance: 'original' }
        ],
        undefined
      ).runtimeLoadedDll
    ).toBe('steam_api64.dll')
    expect(
      pickRuntimeSteamApiDll(
        [
          { name: 'steam_api64.dll', provenance: 'shim-only' },
          { name: 'steam_api64.dll', provenance: 'shim-backed' }
        ],
        undefined
      ).runtimeLoadedDll
    ).toBe('steam_api64.dll')
    const picked = pickRuntimeSteamApiDll(
      [
        { name: 'steam_api.dll', provenance: 'original' },
        { name: 'steam_api64.dll', provenance: 'shim-only' }
      ],
      undefined
    )
    expect(picked.runtimeLoadedDll).toBeNull()
    expect(picked.shimOnlyRuntimeDll).toEqual({
      dll: 'steam_api64.dll',
      persistedScan: null
    })
  })

  it('readPersistedScanVerdict is total and sanitises', () => {
    const wrap = (scan: unknown): string =>
      JSON.stringify({ '1': { bridge: { scan } } })
    const read = (text: string | null) =>
      readPersistedScanVerdict(text, '1', parseRecorded)
    expect(read(null)).toBeUndefined()
    expect(read('{not json')).toBeUndefined()
    expect(read('null')).toBeUndefined()
    expect(read('{}')).toBeUndefined()
    expect(read(wrap({ arch: 'x64' }))).toBeUndefined()
    expect(read(wrap(fullScan({ status: 'weird' })))).toBeUndefined()
    expect(read(wrap(fullScan({ arch: 'arm' })))).toBeUndefined()
    // Rust refuses the whole record for a non-string symbol or version, and for a scan
    // whose lists are not lists: it reads as never scanned, not as a sanitised half.
    expect(
      read(wrap(fullScan({ missingSymbols: ['A', 5], arch: 'x86' })))
    ).toBeUndefined()
    expect(
      read(wrap(fullScan({ interfaceVersions: { SteamUser: 7 } })))
    ).toBeUndefined()
    expect(
      read(
        wrap(fullScan({ missingSymbols: 'nope', interfaceVersions: 'nope' }))
      )
    ).toBeUndefined()
    // A path-bearing or overlong symbol is dropped before it can reach a row (T-51-39).
    expect(
      read(
        wrap(
          fullScan({
            status: 'miss',
            arch: 'x86',
            missingSymbols: ['A', 'a/b', 'c\\d', 'x'.repeat(129), 'B'],
            interfaceVersions: { SteamUser: 'SteamUser023' }
          })
        )
      )
    ).toEqual({
      status: 'miss',
      arch: 'x86',
      missingSymbols: ['A', 'B'],
      interfaceVersions: { SteamUser: 'SteamUser023' }
    })
    expect(read(wrap(fullScan()))).toEqual({
      status: 'clean',
      arch: 'x64',
      missingSymbols: [],
      interfaceVersions: {}
    })
  })

  it('formatCensusMarkdown shows unconfirmed=1, routed not covered', () => {
    const row = classify(
      [{ name: 'steam_api.dll', provenance: 'shim-only' }],
      undefined
    )
    const md = formatCensusMarkdown([row])
    expect(md).toContain('unconfirmed=1')
    expect(md).toContain('1 of 1 routed')
    expect(md).toContain('0 of 1 symbols covered')
  })
})

describe('D-53-13: engine-aware bridge evidence', () => {
  const hello = (id: string) =>
    `bridge helper [${id}]: [2026-10-24T18:29:26Z] HELLO  shim attached appid=${id}\n`
  const call = (id: string, m = 'SteamUser023.GetSteamID') =>
    `bridge helper [${id}]: [2026-10-24T18:29:27Z] CALL   ${m}\n`
  const fwd = (id: string) =>
    `bridge helper [${id}]: [2026-10-24T18:29:27Z] FWD    FWD CreateInterface ver=x\n`
  const id = '3410180'

  it('godot: HELLO then a game call is verified with the call named', () => {
    expect(
      classifyBridgeEvidence({
        appid: id,
        engine: 'godot',
        appLogTexts: [
          hello(id) + call(id) + call(id, 'SteamUtils010.GetAppID')
        ],
        gameLogTexts: []
      })
    ).toEqual({
      status: 'verified',
      detail: 'game call SteamUser023.GetSteamID'
    })
  })

  it('a CALL before HELLO does not count', () => {
    expect(
      classifyBridgeEvidence({
        appid: id,
        engine: 'godot',
        appLogTexts: [call(id) + hello(id)],
        gameLogTexts: []
      })
    ).toEqual({ status: 'unverified', detail: 'no game-originated call' })
  })

  it.each(['34101800', '341018'])(
    'a CALL for appid %s does not count for %s',
    (other) => {
      expect(
        classifyBridgeEvidence({
          appid: id,
          engine: 'godot',
          appLogTexts: [hello(id) + call(other)],
          gameLogTexts: []
        })
      ).toEqual({ status: 'unverified', detail: 'no game-originated call' })
    }
  )

  it.each(['godot', 'gamemaker', 'unknown'] as const)(
    '%s with HELLO and only FWD lines is unverified',
    (engine) => {
      expect(
        classifyBridgeEvidence({
          appid: id,
          engine,
          appLogTexts: [hello(id) + fwd(id)],
          gameLogTexts: []
        })
      ).toEqual({ status: 'unverified', detail: 'no game-originated call' })
    }
  )

  it('no HELLO is unverified for every engine', () => {
    for (const engine of ['unity', 'unreal', 'godot', 'gamemaker'] as const) {
      expect(
        classifyBridgeEvidence({
          appid: id,
          engine,
          appLogTexts: [call(id)],
          gameLogTexts: ['clean']
        })
      ).toEqual({ status: 'unverified', detail: 'no HELLO' })
    }
  })

  it('unity: HELLO + clean Player.log is verified with or without a CALL', () => {
    for (const extra of ['', call(id)]) {
      expect(
        classifyBridgeEvidence({
          appid: id,
          engine: 'unity',
          appLogTexts: [hello(id) + extra],
          gameLogTexts: ['Initialize engine\n']
        })
      ).toEqual({ status: 'verified', detail: '' })
    }
  })

  it('unity: a CALL does not substitute for a missing Player.log', () => {
    expect(
      classifyBridgeEvidence({
        appid: id,
        engine: 'unity',
        appLogTexts: [hello(id) + call(id)],
        gameLogTexts: []
      })
    ).toEqual({ status: 'unverified', detail: 'no game log found' })
  })

  it('unity: EntryPointNotFoundException is init-failed with the symbol', () => {
    expect(
      classifyBridgeEvidence({
        appid: id,
        engine: 'unity',
        appLogTexts: [hello(id)],
        gameLogTexts: [
          'EntryPointNotFoundException: SteamAPI_ISteamUtils_IsSteamRunningOnSteamDeck\n'
        ]
      })
    ).toEqual({
      status: 'init-failed',
      detail: 'SteamAPI_ISteamUtils_IsSteamRunningOnSteamDeck'
    })
  })

  it('unreal: a failure marker is init-failed even with a CALL', () => {
    expect(
      classifyBridgeEvidence({
        appid: id,
        engine: 'unreal',
        appLogTexts: [hello(id) + call(id)],
        gameLogTexts: [
          'LogSteamShared: Warning: SteamAPI failed to initialize\n'
        ]
      })
    ).toEqual({ status: 'init-failed', detail: 'UE SteamAPI init failed' })
  })

  it('unreal: the Client API marker verifies', () => {
    expect(
      classifyBridgeEvidence({
        appid: id,
        engine: 'unreal',
        appLogTexts: [hello(id)],
        gameLogTexts: [
          `LogOnline: STEAM: [AppId: ${id}] Client API initialized 1\n`
        ]
      })
    ).toEqual({ status: 'verified', detail: '' })
  })

  it('unreal: a clean log plus a CALL verifies; without either it does not', () => {
    expect(
      classifyBridgeEvidence({
        appid: id,
        engine: 'unreal',
        appLogTexts: [
          hello(id) + call(id) + call(id, 'SteamUtils010.GetAppID')
        ],
        gameLogTexts: ['LogInit: ok\n']
      }).status
    ).toBe('verified')
    expect(
      classifyBridgeEvidence({
        appid: id,
        engine: 'unreal',
        appLogTexts: [hello(id)],
        gameLogTexts: ['LogInit: ok\n']
      }).status
    ).toBe('unverified')
  })

  it('detectEngine recognises each engine', () => {
    expect(detectEngine(['Game.exe', 'Game_Data', 'UnityPlayer.dll'])).toBe(
      'unity'
    )
    expect(detectEngine(['Engine', 'Proj', 'Proj.exe'])).toBe('unreal')
    expect(detectEngine(['Proj-Win64-Shipping.exe'])).toBe('unreal')
    expect(detectEngine(['Game.exe', 'Game.pck'])).toBe('godot')
    expect(detectEngine(['libgodotsteam.windows.dll'])).toBe('godot')
    expect(detectEngine(['data.win', 'Game.exe'])).toBe('gamemaker')
    expect(detectEngine(['a.exe'])).toBe('unknown')
  })
})

describe('D-53-14: Steamworks-using denominator', () => {
  const mk = (
    cls: CensusRow['class'],
    evidence: CensusRow['evidence']
  ): CensusRow => ({
    appid: '1',
    name: 'n',
    installdir: 'n',
    arch: 'x86',
    class: cls,
    detail: '',
    playRecorded: false,
    evidence,
    evidenceDetail: ''
  })

  it('keeps known-bad and win64-no-shim in, drops no-steam-api and no-binary', () => {
    const s = summarizeCensus([
      mk('bridge', 'verified'),
      mk('known-bad', 'unverified'),
      mk('win64-no-shim', 'unverified'),
      mk('no-steam-api', 'verified'),
      mk('no-binary', 'unverified')
    ])
    expect(s.steamworksUsing).toBe(3)
    expect(s.verifiedSteamworksUsing).toBe(1)
    expect(s.majority).toBe(false)
  })

  it('reports a majority and prints the line', () => {
    const rows = [
      mk('bridge', 'verified'),
      mk('bridge', 'verified'),
      mk('known-bad', 'unverified')
    ]
    expect(summarizeCensus(rows).majority).toBe(true)
    expect(formatCensusMarkdown(rows)).toContain(
      '2 of 3 Steamworks-using rows verified (majority: yes)'
    )
  })

  it('exactly half is not a majority', () => {
    expect(
      summarizeCensus([mk('bridge', 'verified'), mk('bridge', 'unverified')])
        .majority
    ).toBe(false)
  })
})

// Phase 53 (53-07, D-53-12): the census answers every scan question through
// bridgeScan.ts; managed, importer and AnyCPU evidence flow into rows.
describe('D-53-12 census shares the install scan', () => {
  const flatFixture: { names: string[] } = JSON.parse(
    readFileSync(
      join(
        __dirname,
        '..',
        '..',
        'src/backend/storeManagers/steam/bridge/__tests__/fixtures/steamworksNetFlatNames.json'
      ),
      'utf-8'
    )
  )
  const base = {
    appid: '1691190',
    name: 'Rogue Waters',
    installdir: 'RogueWaters'
  }
  const noStatic = {
    arch: 'none' as const,
    symbols: [],
    dllVersions: [],
    exeVersions: []
  }

  it('judges a Mono row on lifecycle plus served-family names and counts the unserved families (D-53-04)', () => {
    // 58-14: SteamNetworkingUtils004 is served and the two SDK-165 flat-only
    // names its Proton vtable has no slot for (InitRelayNetworkAccess,
    // IsFakeIPv4) are now exported by the shim, so the full measured set
    // resolves.
    const row = classifyCensusTitle({
      ...base,
      runtimeLoadedDll: 'steam_api64.dll',
      managed: {
        kind: 'mono',
        symbols: flatFixture.names,
        versionStrings: ['SteamClient020', 'SteamUser021'],
        assemblies: 3
      },
      exe: noStatic
    })
    // The Rogue Waters shape: every served-family and lifecycle name resolves.
    expect(row.class).toBe('bridge')
    expect(row.arch).toBe('x64')
    expect(row.detail).toMatch(/^\+\d+ unserved-family imports \(lazy\)$/)
    expect(row.detail).not.toMatch(/ISteamUGC|ISteamHTTP|ISteamInventory/)
  })

  it('carries the il2cpp reason in the detail', () => {
    const row = classifyCensusTitle({
      ...base,
      runtimeLoadedDll: 'steam_api64.dll',
      managed: { kind: 'il2cpp', reason: 'il2cpp: not scanned' },
      exe: noStatic
    })
    expect(row.class).toBe('missing-symbols')
    expect(row.detail).toContain('il2cpp: not scanned')
    expect(row.detail).toContain('steam_api64.dll@runtime-loaded')
  })

  it('classifies a UE stub plus Shipping layout from importer evidence, never no-steam-api', () => {
    const row = classifyCensusTitle({
      appid: '1363080',
      name: 'Manor Lords',
      installdir: 'Manor Lords',
      runtimeLoadedDll: 'steam_api64.dll',
      launchArch: 'x64',
      importerEvidence: {
        symbols: ['SteamAPI_Init', 'SteamAPI_Shutdown'],
        dllVersions: ['SteamUser021', 'SteamClient020'],
        exeVersions: []
      },
      exe: noStatic
    })
    expect(row.class).not.toBe('no-steam-api')
    expect(['bridge', 'missing-symbols', 'unknown-version']).toContain(
      row.class
    )
    expect(row.arch).toBe('x64')
  })

  it('reports an AnyCPU launch exe as x64 on a runtime-loaded row (D-53-10)', () => {
    const row = classifyCensusTitle({
      appid: '284100',
      name: 'Unclaimed World',
      installdir: 'Unclaimed World',
      runtimeLoadedDll: 'steam_api64.dll',
      launchArch: 'x64',
      exe: noStatic
    })
    expect(row.arch).toBe('x64')
  })

  it('counts x86 titles that need the modern or flat names (D-53-09)', () => {
    expect(
      countX86ModernOrFlat([
        { appid: '1', arch: 'x86', symbols: ['SteamAPI_Init'] },
        { appid: '2', arch: 'x86', symbols: ['SteamInternal_ContextInit'] },
        { appid: '3', arch: 'x64', symbols: ['SteamInternal_ContextInit'] },
        { appid: '4', arch: 'x86', symbols: ['SteamAPI_ISteamUser_GetSteamID'] }
      ])
    ).toEqual({ count: 2, appids: ['2', '4'] })
    expect(countX86ModernOrFlat([])).toEqual({ count: 0, appids: [] })
  })

  it('counts an x86 title only when a modern or flat symbol is not in the x86 export table (quick 261120-rdo)', () => {
    // Amnesia 57300's measured static imports: every modern name is exported on x86 now.
    const amnesia = {
      appid: '57300',
      arch: 'x86' as const,
      symbols: [
        'SteamAPI_GetHSteamUser',
        'SteamAPI_Init',
        'SteamInternal_ContextInit',
        'SteamInternal_FindOrCreateUserInterface'
      ]
    }
    expect(
      countX86ModernOrFlatUnexported([amnesia], undefined, replayCli)
    ).toEqual({
      count: 0,
      appids: []
    })
    // ... while it still NEEDS them (the need line is unchanged).
    expect(countX86ModernOrFlat([amnesia]).count).toBe(1)
    // Cat Quest: the flat tier is not built, so its flat symbol stays unexported.
    const flat = {
      appid: '593280',
      arch: 'x86' as const,
      symbols: ['SteamAPI_ISteamClient_GetISteamUser']
    }
    expect(
      countX86ModernOrFlatUnexported([amnesia, flat], undefined, replayCli)
    ).toEqual({
      count: 1,
      appids: ['593280']
    })
    // x64 titles never count; an explicit export table is honoured.
    expect(
      countX86ModernOrFlatUnexported(
        [{ appid: '9', arch: 'x64', symbols: ['SteamInternal_ContextInit'] }],
        undefined,
        replayCli
      )
    ).toEqual({ count: 0, appids: [] })
    expect(
      countX86ModernOrFlatUnexported([amnesia], {
        SteamInternal_ContextInit: true
      }).count
    ).toBe(1)
  })

  it('keeps no parallel scan copy: reads the walks, readers and coverage through the CLIs, imports none of the TS bridge modules, spawns no objdump', () => {
    const src = readFileSync(join(__dirname, '..', 'bridgeCensus.ts'), 'utf-8')
    const code = src
      .split('\n')
      .filter((l) => !/^\s*(\/\/|\/?\*)/.test(l))
      .join('\n')
    expect(code).toMatch(/runSteambridgeCliSync/)
    expect(code).not.toMatch(
      /bridge\/(importParse|interfaceVersions|shimCoverage|managedImports|bridgeScan)'/
    )
    expect(code).not.toMatch(/objdump/i)
    expect(code).not.toMatch(/spawnSync/)
    expect(src).not.toMatch(/function\s+walkUnreal/)
    expect(src).not.toMatch(/function\s+findRuntimeSteamApiDll/)
    expect(src).not.toMatch(/function\s+readPe(Machine|Effective)?Arch/)
    expect(src).not.toMatch(/^import .*'backend\//m)
  })
})

describe('53-11: honest per-launch evidence', () => {
  const hello = (id: string) =>
    `bridge helper [${id}]: [2026-10-24T18:29:26Z] HELLO  shim attached appid=${id}\n`
  const call = (id: string, m = 'SteamUser023.GetSteamID') =>
    `bridge helper [${id}]: [2026-10-24T18:29:27Z] CALL   ${m}\n`
  const id = '3410180'

  it('UE: backup logs are dropped and <Project>.log wins', () => {
    const sel = selectLatestUnrealLogs(
      [
        { name: 'AbioticFactor-backup-2026.10.23-21.35.54.log', mtimeMs: 9 },
        { name: 'AbioticFactor.log', mtimeMs: 1 },
        { name: 'Other.log', mtimeMs: 5 }
      ],
      'AbioticFactor'
    )
    expect(sel).toEqual(['AbioticFactor.log'])
  })

  it('UE: without <Project>.log only the newest non-backup .log is kept', () => {
    const sel = selectLatestUnrealLogs(
      [
        { name: 'a.log', mtimeMs: 1 },
        { name: 'b.log', mtimeMs: 7 },
        { name: 'x-backup-1.log', mtimeMs: 99 },
        { name: 'notes.txt', mtimeMs: 100 }
      ],
      'Proj'
    )
    expect(sel).toEqual(['b.log'])
  })

  it('UE: a stale backup failure no longer fails a clean current log', () => {
    const sel = selectLatestUnrealLogs(
      [
        { name: 'AbioticFactor-backup-1.log', mtimeMs: 9 },
        { name: 'AbioticFactor.log', mtimeMs: 1 }
      ],
      'AbioticFactor'
    )
    expect(sel).not.toContain('AbioticFactor-backup-1.log')
  })

  it('Unity: Player.log is read, Player-prev.log is not', () => {
    const bottle = mkdtempSync(join(tmpdir(), 'census-5311-'))
    try {
      const dir = join(
        bottle,
        'drive_c/users/crossover/AppData/LocalLow/Co/Prod'
      )
      mkdirSync(dir, { recursive: true })
      writeFileSync(join(dir, 'Player.log'), 'clean')
      writeFileSync(join(dir, 'Player-prev.log'), 'SteamAPI_Init() failed.')
      const found = findUnityPlayerLogs(bottle)
      expect(found).toHaveLength(1)
      expect(at(found, 0, 'found').endsWith('Player.log')).toBe(true)
    } finally {
      rmSync(bottle, { recursive: true, force: true })
    }
  })

  it('segment: the newest file with a HELLO wins, an older session never pairs', () => {
    const older = {
      name: 'gamelib.log.1',
      mtimeMs: 1,
      text:
        hello(id) +
        call(id) +
        call(id, 'SteamFriends017.GetPersonaName') +
        call(id, 'SteamUtils010.GetAppID')
    }
    const newer = { name: 'gamelib.log', mtimeMs: 2, text: hello(id) }
    const seg = appLogSegmentFor(id, [older, newer])
    expect(seg).toBe(newer.text)
    expect(
      classifyBridgeEvidence({
        appid: id,
        engine: 'godot',
        appLogTexts: seg === null ? [] : [seg],
        gameLogTexts: []
      })
    ).toEqual({ status: 'unverified', detail: 'no game-originated call' })
  })

  it('segment: starts at the LAST HELLO within one file', () => {
    const text = hello(id) + call(id) + call(id, 'A.b') + hello(id)
    const seg = appLogSegmentFor(id, [
      { name: 'gamelib.log', mtimeMs: 1, text }
    ])
    expect(seg).toBe(hello(id).trimEnd() + '\n'.slice(0, 0) + '\n')
    expect(seg).not.toContain('CALL')
  })

  it('segment: null when no file holds a HELLO for the appid', () => {
    expect(
      appLogSegmentFor(id, [{ name: 'g', mtimeMs: 1, text: hello('999') }])
    ).toBeNull()
  })

  it('attributeHelperLines: continuation lines go to the nearest prefix', () => {
    const text =
      `(10:15:27) [WARNING]: [Steam]:           bridge helper [${id}]: [ts] HELLO  shim attached appid=${id}\n` +
      '[ts] CALL   SteamUser023.GetSteamID\n' +
      '[ts] CALL   SteamFriends017.GetPersonaName\n'
    const lines = attributeHelperLines(id, text)
    expect(lines.filter((l) => /CALL/.test(l))).toHaveLength(2)
  })

  it('attributeHelperLines: bare lines after another appid prefix are not attributed', () => {
    const text =
      `(10:15:27) [WARNING]: [Steam]:           bridge helper [${id}]: [ts] HELLO  shim attached appid=${id}\n` +
      '(10:15:28) [WARNING]: [Steam]:           bridge helper [999]: [ts] HELLO  shim attached appid=999\n' +
      '[ts] CALL   SteamUser023.GetSteamID\n'
    const lines = attributeHelperLines(id, text)
    expect(lines.filter((l) => /CALL/.test(l))).toHaveLength(0)
  })

  it('IN-02: the census accumulators reset between runs', () => {
    resetCensusAccumulators()
    expect(censusAccumulators()).toEqual({ judged: 0, scanWarnings: 0 })
  })

  it('IN-04: *_data selects unity only with a matching exe or UnityPlayer.dll', () => {
    expect(detectEngine(['save_data', 'game.exe'])).not.toBe('unity')
    expect(detectEngine(['Game_Data', 'Game.exe'])).toBe('unity')
    expect(detectEngine(['UnityPlayer.dll'])).toBe('unity')
  })
})

describe('53-11: tightened verified rule', () => {
  const id = '3410180'
  const hello = `bridge helper [${id}]: [t] HELLO  shim attached appid=${id}\n`
  const call = (m: string, who = id) =>
    `bridge helper [${who}]: [t] CALL   ${m}\n`
  const nover = (v: string, who = id) =>
    `bridge helper [${who}]: [t] NOVER  flat lookup ver=${v} served=no\n`
  const run = (
    engine: 'unity' | 'unreal' | 'godot' | 'unknown',
    app: string,
    game: string[] = []
  ) =>
    classifyBridgeEvidence({
      appid: id,
      engine,
      appLogTexts: [hello + app],
      gameLogTexts: game
    })

  it('one CALL is unverified and says what is needed', () => {
    for (const engine of ['godot', 'unknown', 'unreal'] as const) {
      expect(
        run(engine, call('STEAMAPPS_INTERFACE_VERSION008.BIsSubscribedApp'), [
          'clean'
        ])
      ).toEqual({
        status: 'unverified',
        detail: '1 game call; needs 2 incl. identity'
      })
    }
  })

  it('BLoggedOn + GetAppID verifies', () => {
    expect(
      run(
        'godot',
        call('SteamUser023.BLoggedOn') + call('SteamUtils010.GetAppID')
      ).status
    ).toBe('verified')
  })

  it('two calls without an identity call stay unverified', () => {
    expect(
      run(
        'godot',
        call('SteamUtils010.GetAppID') +
          call('STEAMAPPS_INTERFACE_VERSION008.BIsSubscribed')
      ).status
    ).toBe('unverified')
  })

  it('the same CALL twice counts once', () => {
    expect(
      run(
        'godot',
        call('SteamUser023.GetSteamID') + call('SteamUser023.GetSteamID')
      )
    ).toEqual({
      status: 'unverified',
      detail: '1 game call; needs 2 incl. identity'
    })
  })

  it('unity: NOVER makes the row init-failed', () => {
    expect(
      run('unity', nover('STEAMSCREENSHOTS_INTERFACE_VERSION003'), ['clean'])
    ).toEqual({
      status: 'init-failed',
      detail: 'unserved STEAMSCREENSHOTS_INTERFACE_VERSION003'
    })
  })

  it('unreal: NOVER with Client API initialized 1 stays verified, noted', () => {
    expect(
      run('unreal', nover('V1'), [
        `LogOnline: STEAM: [AppId: ${id}] Client API initialized 1\n`
      ])
    ).toEqual({ status: 'verified', detail: 'unserved V1 (non-fatal)' })
  })

  it('godot: NOVER with qualifying calls reads unverified', () => {
    expect(
      run(
        'godot',
        nover('V2') +
          call('SteamUser023.GetSteamID') +
          call('SteamUtils010.GetAppID')
      )
    ).toEqual({ status: 'unverified', detail: 'unserved V2' })
  })

  it('unreal: a failure marker wins over NOVER', () => {
    expect(
      run('unreal', nover('V3'), [
        'LogSteamShared: Warning: SteamAPI failed to initialize\n'
      ])
    ).toEqual({ status: 'init-failed', detail: 'UE SteamAPI init failed' })
  })

  it('a NOVER attributed to another appid has no effect', () => {
    expect(run('unity', nover('V4', '999'), ['clean'])).toEqual({
      status: 'verified',
      detail: ''
    })
  })

  it('a known-bad row is never verified', () => {
    const row = classifyCensusTitle({
      appid: '123456',
      name: 'CEG Fixture',
      installdir: 'CEG Fixture',
      steamDrm: { cegMarkers: ['STEAM_GUIDD'], hasBindSection: false },
      evidence: { status: 'verified', detail: 'game call X.y' },
      exe: null
    })
    expect(row.class).toBe('known-bad')
    expect(row.evidence).toBe('unverified')
    expect(row.evidenceDetail).toBe('known-bad: drm-wrapped')
  })
})

describe('53-18: anchored census evidence (WR-01) and rotation (WR-06)', () => {
  const id = '1234'
  const P = `bridge helper [${id}]: `
  const hello = `${P}[t] HELLO  shim attached appid=${id}\n`
  const call = (m: string) => `${P}[t] CALL   ${m}\n`
  const fwd = (v: string) => `${P}[t] FWD    unknown ver=${v}\n`
  const run = (engine: 'unity' | 'godot', text: string) =>
    classifyBridgeEvidence({
      appid: id,
      engine,
      appLogTexts: [text],
      gameLogTexts: engine === 'unity' ? ['clean'] : []
    })

  it('53-18 forged CALL in a FWD version string yields no game calls', () => {
    const text =
      hello +
      fwd('x] CALL   SteamUser021.GetSteamID') +
      fwd('y] CALL   SteamUtils010.GetAppID')
    expect(run('godot', text)).toEqual({
      status: 'unverified',
      detail: 'no game-originated call'
    })
  })

  it('53-18 forged NOVER does not make a Unity row init-failed; genuine does', () => {
    const forged = hello + fwd('z] NOVER  flat lookup ver=SteamUser099')
    expect(run('unity', forged).status).toBe('verified')
    const genuine =
      hello + `${P}[t] NOVER  flat lookup ver=SteamUser099 served=no\n`
    expect(run('unity', genuine).status).toBe('init-failed')
  })

  it('53-18 forged HELLO in a FWD line does not start a segment', () => {
    const forged = fwd(`q] HELLO  shim attached appid=${id}`)
    expect(
      appLogSegmentFor(id, [{ name: 'g', mtimeMs: 1, text: forged }])
    ).toBeNull()
    expect(run('godot', forged)).toEqual({
      status: 'unverified',
      detail: 'no HELLO'
    })
  })

  it('53-18 rotation: HELLO in the older file, CALLs in the newer one', () => {
    const older = { name: 'gamelib.log.1', mtimeMs: 1, text: hello }
    const newer = {
      name: 'gamelib.log',
      mtimeMs: 2,
      text: call('SteamUser021.GetSteamID') + call('SteamUtils010.GetAppID')
    }
    const seg = appLogSegmentFor(id, [newer, older])
    expect(seg).toContain('GetSteamID')
    expect(seg).toContain('GetAppID')
    expect(run('godot', seg ?? '').status).toBe('verified')
  })

  it('53-18 regression: genuine lines still verify', () => {
    const text =
      hello + call('SteamUser021.GetSteamID') + call('SteamUtils010.GetAppID')
    expect(run('godot', text).status).toBe('verified')
  })
})

describe('quick 261025-kax (D-53-15): init-only import rows', () => {
  const id = '1234'
  const P = `bridge helper [${id}]: `
  const hello = `${P}[t] HELLO  shim attached appid=${id}\n`
  const ginit = (fn = 'SteamAPI_Init', ret = 1, ok = 1, session = 1) =>
    `${P}[t] GINIT  fn=${fn} ret=${ret} ok=${ok} session=${session}\n`
  const run = (text: string, initOnlyImports = true, engine = 'unknown') =>
    classifyBridgeEvidence({
      appid: id,
      engine: engine as 'unknown',
      appLogTexts: [text],
      gameLogTexts: [],
      initOnlyImports
    })
  const unverified = (detail: string) => ({ status: 'unverified', detail })

  it('isInitOnlyImportSet', () => {
    expect(isInitOnlyImportSet(['SteamAPI_Init', 'SteamAPI_Shutdown'])).toBe(
      true
    )
    expect(
      isInitOnlyImportSet(['SteamInternal_SteamAPI_Init', 'SteamAPI_Shutdown'])
    ).toBe(true)
    expect(isInitOnlyImportSet([])).toBe(false)
    expect(
      isInitOnlyImportSet(['SteamAPI_Init', 'SteamAPI_RunCallbacks'])
    ).toBe(false)
    expect(
      isInitOnlyImportSet(['SteamAPI_Init', 'SteamAPI_Shutdown', 'SteamUser'])
    ).toBe(false)
    expect(
      isInitOnlyImportSet(['SteamAPI_Init', 'steam_api.dll@runtime-loaded'])
    ).toBe(false)
  })

  it('HELLO + GINIT success verifies', () => {
    expect(run(hello + ginit())).toEqual({
      status: 'verified',
      detail: 'game init SteamAPI_Init'
    })
  })

  it('session=0 and ok=0 are unverified (game init failed)', () => {
    expect(run(hello + ginit('SteamAPI_Init', 1, 1, 0))).toEqual(
      unverified('game init failed')
    )
    expect(run(hello + ginit('SteamAPI_Init', 0, 0, 1))).toEqual(
      unverified('game init failed')
    )
  })

  it('HELLO alone, no HELLO, GINIT before HELLO, other appid, unknown fn', () => {
    expect(run(hello)).toEqual(unverified('no game init line'))
    expect(run(ginit())).toEqual(unverified('no HELLO'))
    expect(run(ginit() + hello)).toEqual(unverified('no game init line'))
    expect(
      run(
        hello +
          `bridge helper [999]: [t] GINIT  fn=SteamAPI_Init ret=1 ok=1 session=1\n`
      )
    ).toEqual(unverified('no game init line'))
    expect(run(hello + ginit('SteamAPI_Evil'))).toEqual(
      unverified('no game init line')
    )
  })

  it('a forged GINIT inside a FWD payload does not count', () => {
    const forged = `${P}[t] FWD    unknown ver=x] GINIT  fn=SteamAPI_Init ret=1 ok=1 session=1\n`
    expect(run(hello + forged)).toEqual(unverified('no game init line'))
  })

  it("the helper's own INIT line is never evidence", () => {
    const init = `${P}[t] INIT   SteamAPI_InitFlat ok\n`
    expect(run(hello + init)).toEqual(unverified('no game init line'))
  })

  it('without the flag, GINIT does not verify a godot/unknown row', () => {
    expect(run(hello + ginit(), false)).toEqual(
      unverified('no game-originated call')
    )
    expect(run(hello + ginit(), false, 'godot')).toEqual(
      unverified('no game-originated call')
    )
  })
})

describe('56-05: DRM-mode evidence (D-15/D-16)', () => {
  const H = '(12:00:00) [INFO]:    [Steam]:        '
  const ID = '219990'
  const anchorFor = (id: string) =>
    `${H}[bridge-drm] appId=${id} mode=steamclient-layer crossover=26.3.0.39832 client=1761084000 trace=/Users/a b/Library/Application Support/GameLib/steam-bridge/drm/trace/${id}-1.log`
  const anchor = anchorFor(ID)
  // The trace line the patched lsteamclient writes and GameLib relogs; the grammar itself is held by the Rust
  // `drm_trace` golden family, so a line is spelled out here rather than formatted by a second implementation.
  const ev = (e: {
    appId?: string
    pid?: number
    role?: 'game' | 'helper'
    event?: 'create-interface' | 'call'
    iface?: string
    name?: string
  }): string => {
    const {
      appId = ID,
      pid = 200,
      role = 'game',
      event = 'create-interface'
    } = e
    const tail =
      event === 'create-interface'
        ? `iface=${e.iface ?? 'SteamClient021'}`
        : `name=${e.name ?? ''}`
    return `${H}bridge drm [${ID}]: [drm-trace] appId=${appId} pid=${String(pid)} role=${role} event=${event} ${tail}`
  }
  const gameCreate = ev({})
  const gameCall = (name: string, pid = 200) => ev({ event: 'call', name, pid })
  const helperCreate = ev({ role: 'helper', pid: 100 })
  const GETID = 'ISteamUser_SteamUser023_GetSteamID'
  const run = (
    lines: string[],
    extra: {
      gameLogTexts?: string[]
      engine?: 'unreal'
      drmMode?: boolean
    } = {}
  ) =>
    classifyBridgeLogs({
      appid: ID,
      files: [diskLog('gamelib.log', 1, lines.join('\n'))],
      gameLogTexts: extra.gameLogTexts ?? [],
      engine: extra.engine,
      drmMode: extra.drmMode ?? true,
      run: replayCliOverFiles
    })

  it('verifies anchor + game create-interface + game call beyond init', () => {
    expect(run([anchor, gameCreate, gameCall(GETID), helperCreate])).toEqual({
      status: 'verified',
      detail: 'game call ISteamUser_SteamUser023_GetSteamID'
    })
  })

  it('does not count ISteamClient plumbing calls', () => {
    expect(
      run([
        anchor,
        gameCreate,
        gameCall('ISteamClient_SteamClient021_CreateSteamPipe'),
        gameCall('ISteamClient_SteamClient021_ConnectToGlobalUser')
      ])
    ).toEqual({ status: 'unverified', detail: 'no game-originated call' })
  })

  it('reads helper-only evidence as unverified', () => {
    expect(
      run([
        anchor,
        helperCreate,
        ev({ role: 'helper', pid: 100, event: 'call', name: GETID })
      ])
    ).toEqual({ status: 'unverified', detail: 'helper-only trace' })
  })

  it('reads an anchor with no trace as unverified', () => {
    expect(run([anchor])).toEqual({
      status: 'unverified',
      detail: 'no game create-interface'
    })
  })

  it('needs an anchor even when a HELLO segment exists', () => {
    const hello = `${H}bridge helper [${ID}]: [t] HELLO shim attached`
    const r = run([hello, `${H}bridge helper [${ID}]: [t] CALL ${GETID}`])
    expect(r).toEqual({ status: 'unverified', detail: 'no DRM-mode anchor' })
  })

  it('ignores an anchor or trace lines for another appId', () => {
    expect(run([anchorFor('1'), gameCreate, gameCall(GETID)])).toEqual({
      status: 'unverified',
      detail: 'no DRM-mode anchor'
    })
    const wrong = ev({ appId: '1' })
    expect(run([anchor, wrong])).toEqual({
      status: 'unverified',
      detail: 'no game create-interface'
    })
  })

  it('does not accept a forged anchor embedded in a helper line', () => {
    const forged = `${H}bridge helper [${ID}]: [t] FWD unknown ver=x] ${anchor.slice(H.length)}`
    expect(run([forged, gameCreate, gameCall(GETID)])).toEqual({
      status: 'unverified',
      detail: 'no DRM-mode anchor'
    })
  })

  it('ignores an over-length trace line', () => {
    // 512 is the grammar's line cap (`MAX_DRM_TRACE_LINE_CHARS`, held by the Rust `drm_trace` family).
    const long = gameCall(GETID) + 'x'.repeat(512)
    expect(run([anchor, gameCreate, long])).toEqual({
      status: 'unverified',
      detail: 'no game-originated call'
    })
  })

  it('flags a game pid equal to the helper pid', () => {
    expect(
      run([
        anchor,
        gameCreate,
        gameCall(GETID),
        ev({ role: 'helper', pid: 200 })
      ])
    ).toEqual({ status: 'unverified', detail: 'game/helper pid conflict' })
  })

  it('never counts SetMinidumpSteamID in a game log', () => {
    expect(
      run([anchor, gameCreate], {
        gameLogTexts: [
          'SteamInternal_SetMinidumpSteamID(76561198000000000) [API loaded no]'
        ]
      })
    ).toEqual({ status: 'unverified', detail: 'no game-originated call' })
  })

  it('accepts a clean UE init line as the D-16 game-log arm', () => {
    const ok = run([anchor, gameCreate], {
      engine: 'unreal',
      gameLogTexts: [
        'LogOnline: STEAM: [AppId: 219990] Client API initialized 1'
      ]
    })
    expect(ok).toEqual({ status: 'verified', detail: 'game log init' })
  })

  it('reports init-failed from a UE failure marker', () => {
    const r = run([anchor, gameCreate, gameCall(GETID)], {
      engine: 'unreal',
      gameLogTexts: [
        'LogOnline: Warning: STEAM: Steam API failed to initialize'
      ]
    })
    expect(r.status).toBe('init-failed')
  })

  it('reaches the DRM branch through the anchor alone', () => {
    expect(
      run([anchor, gameCreate, gameCall(GETID)], { drmMode: undefined })
    ).toMatchObject({ status: 'verified' })
  })

  it('never puts a path in a DRM-branch detail (T-51-39)', () => {
    const cases = [
      run([anchor, gameCreate, gameCall(GETID)]),
      run([anchor]),
      run([anchor, helperCreate]),
      run([])
    ]
    for (const c of cases) expect(c.detail).not.toContain('/')
  })

  it('the DRM segment starts at the last genuine anchor and appends newer files', () => {
    const files = [
      diskLog('a', 1, `junk\n${anchor}\nold\n${anchor}\nA`),
      diskLog('b', 2, 'newer')
    ]
    const answer = readDrmEvidence(ID, files, replayCliOverFiles)
    expect(answer.segment).toEqual({ fileIndex: 0, lineIndex: 3 })
    const seg = sliceAppLogSegment(files, answer.segment!)
    expect(seg.startsWith(anchor)).toBe(true)
    expect(seg.endsWith('A\nnewer')).toBe(true)
    expect(seg).not.toContain('old')
    const none = readDrmEvidence(ID, [diskLog('c', 1, 'x')], replayCliOverFiles)
    expect(none.segment).toBeNull()
    expect(none.evidence.anchored).toBe(false)
    const forged = `${H}bridge helper [${ID}]: [t] FWD x] ${anchor.slice(H.length)}`
    expect(
      readDrmEvidence(ID, [diskLog('d', 1, forged)], replayCliOverFiles).segment
    ).toBeNull()
  })

  itBuilt(
    'drives the real drm_evidence op end to end over a temp log: anchor and relogged role=game events verify',
    () => {
      const files = [
        diskLog(
          'gamelib.log',
          1,
          [anchor, gameCreate, gameCall(GETID), helperCreate].join('\n')
        )
      ]
      // No injected `run`: the census's own CLI path, the real binary.
      expect(
        classifyBridgeLogs({
          appid: ID,
          files,
          gameLogTexts: [],
          drmMode: true
        })
      ).toEqual({
        status: 'verified',
        detail: 'game call ISteamUser_SteamUser023_GetSteamID'
      })
      // The same op, over the same file, carries the multiplayer verdict's evidence.
      expect(
        classifyMultiplayerEvidence({
          appid: ID,
          drmMode: true,
          appLogTexts: files
        })
      ).toMatchObject({ status: 'unverified', mode: 'drm' })
    }
  )

  it('a log held only in memory (no path) is not one the op can read: no anchor', () => {
    const answer = readDrmEvidence(
      ID,
      [{ name: 'm', mtimeMs: 1, text: anchor }],
      () => {
        throw new Error('the op must not be called for a file with no path')
      }
    )
    expect(answer.segment).toBeNull()
    expect(answer.evidence.anchored).toBe(false)
  })

  it('reads a segment made of text the census read through the op, never through a second grammar', () => {
    // The HELLO segment arm reads no DRM evidence at all: a HELLO beats an anchor outside DRM mode.
    const hello = `${H}bridge helper [${ID}]: [2026-10-31T12:00:00Z] HELLO  shim attached appid=${ID} v1`
    const files = [
      diskLog('gamelib.log', 1, [hello, anchor, gameCreate].join('\n'))
    ]
    expect(
      classifyBridgeLogs({
        appid: ID,
        files,
        gameLogTexts: [],
        drmMode: false,
        run: () => {
          throw new Error('no DRM op for a HELLO segment')
        }
      })
    ).toEqual({ status: 'unverified', detail: 'no game log found' })
  })
})

describe('58-05: multiplayer evidence (D-08)', () => {
  const H = '(12:00:00) [INFO]:    [Steam]:        '
  const ID = '3205720'
  const hello = (id = ID) =>
    `${H}bridge helper [${id}]: [2026-10-31T12:00:00Z] HELLO  shim attached appid=${id} v1`
  const net = (
    kind: string,
    over: { role?: string; id?: string; iface?: string; path?: string } = {}
  ) =>
    `${H}bridge helper [${over.id ?? ID}]: [2026-10-31T12:00:01Z] NET    role=${over.role ?? 'game'} kind=${kind} iface=${over.iface ?? 'Sockets'} cb=0 n=1 path=${over.path ?? 'unknown'}`
  const tcp = (lines: string[]) =>
    classifyMultiplayerEvidence({
      appid: ID,
      drmMode: false,
      appLogTexts: [{ name: 'gamelib.log', mtimeMs: 1, text: lines.join('\n') }]
    })
  const full = [
    net('join', { iface: 'Matchmaking' }),
    net('send'),
    net('recv', { path: 'direct' })
  ]

  it('TCP verified with all three game-originated lines', () => {
    expect(tcp([hello(), ...full])).toMatchObject({
      status: 'verified',
      mode: 'tcp',
      join: true,
      send: true,
      recv: true,
      path: 'direct'
    })
  })

  describe('58-27: direction fields', () => {
    const call = (name: string, id = ID) =>
      `${H}bridge helper [${id}]: [2026-10-31T12:00:00Z] CALL   ${name}`

    it('AcceptConnection gives host, not client', () => {
      const v = tcp([
        hello(),
        call('SteamNetworkingSockets013.AcceptConnection'),
        ...full
      ])
      expect(v).toMatchObject({ status: 'verified', host: true, client: false })
    })

    it('ConnectP2P and JoinLobby give client', () => {
      const v = tcp([
        hello(),
        call('SteamNetworkingSockets013.ConnectP2P'),
        call('SteamMatchMaking009.JoinLobby'),
        ...full
      ])
      expect(v).toMatchObject({ host: false, client: true })
    })

    it('AcceptP2PSessionWithUser gives host', () => {
      const v = tcp([
        hello(),
        call('SteamNetworking006.AcceptP2PSessionWithUser'),
        ...full
      ])
      expect(v.host).toBe(true)
    })

    it('never widens status', () => {
      const v = tcp([
        hello(),
        call('SteamNetworkingSockets013.AcceptConnection'),
        net('join'),
        net('send')
      ])
      expect(v).toMatchObject({ status: 'unverified', host: true })
    })

    it('ignores another appid helper CALL lines', () => {
      const v = tcp([
        hello(),
        call('SteamNetworkingSockets013.AcceptConnection', '999'),
        ...full
      ])
      expect(v).toMatchObject({ host: false, client: false })
    })
  })

  it('TCP role=helper join does not count', () => {
    const v = tcp([
      hello(),
      net('join', { role: 'helper', iface: 'Matchmaking' }),
      net('send'),
      net('recv')
    ])
    expect(v.status).toBe('unverified')
    expect(v.detail).toContain('no game-originated join')
  })

  it('TCP send without recv is unverified', () => {
    const v = tcp([hello(), net('join'), net('send')])
    expect(v.status).toBe('unverified')
    expect(v.detail).toBe('no game-originated receive')
  })

  it('TCP ignores NET lines before the last HELLO', () => {
    expect(tcp([...full, hello()]).status).toBe('unverified')
  })

  it('TCP ignores NET lines attributed to another appid', () => {
    const other = full.map((_, i) =>
      net(at(['join', 'send', 'recv'], i, 'net call'), { id: '1' })
    )
    expect(tcp([hello(), ...other]).status).toBe('unverified')
  })

  it('TCP ignores malformed NET lines', () => {
    const good =
      '[2026-10-31T12:00:01Z] NET    role=game kind=send iface=Sockets cb=0 n=1 path=unknown'
    expect(parseNetLine(good)).not.toBeNull()
    expect(parseNetLine(good + ' extra=1')).toBeNull()
    expect(parseNetLine(good.replace('Sockets', 'Bogus'))).toBeNull()
    expect(
      parseNetLine('[ts] NET    role=game kind=%s iface=%s cb=%d n=%d path=%s')
    ).toBeNull()
    expect(
      parseNetLine('[ts] NET    cap of 32 reached; later lines are not logged')
    ).toBeNull()
    for (const note of [
      'cap kind=send iface=Sockets reached; later lines are not logged',
      'cap kind=join reached; later lines are not logged'
    ]) {
      expect(parseNetLine('[ts] NET    ' + note)).toBeNull()
    }
    expect(parseNetLine('x'.repeat(300))).toBeNull()
  })

  it('TCP reports mixed paths and counts oversize', () => {
    const v = tcp([
      hello(),
      net('join', { path: 'relayed' }),
      net('send'),
      net('recv', { path: 'direct' }),
      net('oversize', { role: 'helper' })
    ])
    expect(v.status).toBe('verified')
    expect(v.path).toBe('relayed')
    expect(v.oversize).toBe(1)
    expect(v.detail).toContain('mixed')
  })

  describe('DRM', () => {
    const anchor = `${H}[bridge-drm] appId=${ID} mode=steamclient-layer crossover=26.3.0.39832 client=1761084000 trace=/x/${ID}-1.log`
    const t = (tail: string, role = 'game') =>
      `${H}bridge drm [${ID}]: [drm-trace] appId=${ID} pid=${role === 'game' ? 200 : 100} role=${role} ${tail}`
    const create = t('event=create-interface iface=SteamClient021')
    const SEND =
      'ISteamNetworkingSockets_SteamNetworkingSockets012_SendMessageToConnection'
    const RECV =
      'ISteamNetworkingSockets_SteamNetworkingSockets012_ReceiveMessagesOnConnection'
    const drm = (lines: string[]) =>
      classifyMultiplayerEvidence({
        appid: ID,
        drmMode: true,
        appLogTexts: [diskLog('gamelib.log', 1, lines.join('\n'))],
        run: replayCliOverFiles
      })

    it('verified with 1221 state=3, send and receive', () => {
      expect(
        drm([
          anchor,
          create,
          t('event=callback id=1221 state=3'),
          t(`event=call name=${SEND}`),
          t(`event=call name=${RECV}`)
        ])
      ).toMatchObject({ status: 'verified', mode: 'drm', path: 'unknown' })
    })

    it('only 1202 is unverified and says so', () => {
      const v = drm([
        anchor,
        create,
        t('event=callback id=1202'),
        t(`event=call name=${SEND}`),
        t(`event=call name=${RECV}`)
      ])
      expect(v.status).toBe('unverified')
      expect(v.detail).toContain('only P2PSessionRequest_t')
    })

    describe('D-08a legacy P2P join', () => {
      const PEER = '1'
      const REQ = t(`event=callback id=1202 peer=${PEER}`)
      const ACC = t(`event=p2p op=accept peer=${PEER} ok=1`)
      const PSEND = t(`event=p2p op=send peer=${PEER} bytes=32`)
      const PREAD = t(`event=p2p op=read peer=${PEER} bytes=16`)
      const SENDCALL = t(
        'event=call name=ISteamNetworking_SteamNetworking006_SendP2PPacket'
      )
      const READCALL = t(
        'event=call name=ISteamNetworking_SteamNetworking006_ReadP2PPacket'
      )

      it('verifies 1202(X), later Accept(X), nonzero send and read with X', () => {
        const v = drm([
          anchor,
          create,
          REQ,
          ACC,
          SENDCALL,
          PSEND,
          READCALL,
          PREAD
        ])
        expect(v).toMatchObject({ status: 'verified', join: true })
        expect(v.detail).toContain('D-08a')
        expect(v.detail).not.toMatch(/peer=|\d{15,}/)
      })

      it('stays unverified without the Accept and names the missing clause', () => {
        const v = drm([anchor, create, REQ, SENDCALL, PSEND, READCALL, PREAD])
        expect(v.status).toBe('unverified')
        expect(v.detail).toContain('no Accept after 1202 for that peer')
        expect(v.detail).not.toMatch(/peer=|\d{15,}/)
      })

      it('stays unverified when the traffic names a different peer', () => {
        const v = drm([
          anchor,
          create,
          REQ,
          ACC,
          SENDCALL,
          t('event=p2p op=send peer=2 bytes=32'),
          READCALL,
          PREAD
        ])
        expect(v.status).toBe('unverified')
        expect(v.detail).toContain('no nonzero send to the peer')
      })

      it('stays unverified on a stale archive that traces raw SteamID64s or overflow', () => {
        const ID = '76561198000000001'
        for (const tail of [ID, 'overflow']) {
          const v = drm([
            anchor,
            create,
            t(`event=callback id=1202 peer=${tail}`),
            t(`event=p2p op=accept peer=${tail} ok=1`),
            SENDCALL,
            t(`event=p2p op=send peer=${tail} bytes=32`),
            READCALL,
            t(`event=p2p op=read peer=${tail} bytes=16`)
          ])
          expect(v.status).toBe('unverified')
          expect(v.detail).not.toContain(ID)
        }
      })

      it('does not widen the 504 / 1221 path: a delivered 1221 state=1 blocks it', () => {
        const v = drm([
          anchor,
          create,
          t('event=callback id=1221 state=1'),
          REQ,
          ACC,
          SENDCALL,
          PSEND,
          READCALL,
          PREAD
        ])
        expect(v.status).toBe('unverified')
        expect(v.join).toBe(false)
      })

      it('a helper-role 1202 never counts', () => {
        const v = drm([
          anchor,
          create,
          t(`event=callback id=1202 peer=${PEER}`, 'helper'),
          ACC,
          SENDCALL,
          PSEND,
          READCALL,
          PREAD
        ])
        expect(v.status).toBe('unverified')
      })
    })

    it('helper-only join is unverified', () => {
      const v = drm([
        anchor,
        create,
        t('event=callback id=504 resp=1', 'helper'),
        t(`event=call name=${SEND}`),
        t(`event=call name=${RECV}`)
      ])
      expect(v.status).toBe('unverified')
      expect(v.join).toBe(false)
    })
  })
})

describe('58-05: parseMultiplayerArgs', () => {
  it('parses TCP, --drm, and rejects bad input', () => {
    expect(parseMultiplayerArgs(['--multiplayer', '3205720'])).toEqual({
      appid: '3205720',
      drm: false
    })
    expect(parseMultiplayerArgs(['--multiplayer', '3205720', '--drm'])).toEqual(
      {
        appid: '3205720',
        drm: true
      }
    )
    expect(parseMultiplayerArgs(['--multiplayer', 'abc'])).toBeNull()
    expect(parseMultiplayerArgs(['--multiplayer'])).toBeNull()
    expect(parseMultiplayerArgs(['--multiplayer', '1', '--bogus'])).toBeNull()
  })

  it('58-27: parses --log', () => {
    expect(
      parseMultiplayerArgs(['--multiplayer', '3205720', '--log', '/tmp/x.log'])
    ).toEqual({ appid: '3205720', drm: false, log: '/tmp/x.log' })
    expect(parseMultiplayerArgs(['--multiplayer', '1', '--log'])).toBeNull()
    expect(
      parseMultiplayerArgs(['--multiplayer', '1', '--log', '--drm'])
    ).toBeNull()
    expect(
      parseMultiplayerArgs(['--multiplayer', '1', '--drm', '--log', 'a.log'])
    ).toEqual({ appid: '1', drm: true, log: 'a.log' })
  })
})

describe('75-17: readManifests reads bottle ACFs through the steamfiles CLI result', () => {
  const rec = (name: string | null, installdir: string | null) =>
    ({ name, installdir }) as never
  const dir = mkdtempSync(join(tmpdir(), 'census-manifests-'))
  afterAll(() => rmSync(dir, { recursive: true, force: true }))

  it('maps records to entries, keeping appid from the file name and skipping incomplete ones', () => {
    const calls: unknown[] = []
    const out = readManifests(dir, 'bottle-a', (args) => {
      calls.push(args)
      return {
        records: [
          {
            steamappsDir: dir,
            fileName: 'appmanifest_10.acf',
            record: rec('Alpha', 'AlphaDir')
          },
          {
            steamappsDir: dir,
            fileName: 'appmanifest_20.acf',
            record: rec(null, 'NoName')
          },
          {
            steamappsDir: dir,
            fileName: 'appmanifest_30.acf',
            record: rec('NoDir', null)
          },
          {
            steamappsDir: dir,
            fileName: 'notamanifest.acf',
            record: rec('X', 'Y')
          }
        ],
        skipped: [],
        missingDirs: []
      }
    })
    expect(calls).toEqual([{ steamappsDirs: [dir] }])
    expect(out).toEqual([
      {
        appid: '10',
        name: 'Alpha',
        installdir: 'AlphaDir',
        installPath: join(dir, 'common', 'AlphaDir'),
        bottleName: 'bottle-a'
      }
    ])
  })

  it('does not call the CLI for a missing steamapps dir', () => {
    const scan = jest.fn()
    expect(readManifests(join(dir, 'nope'), 'b', scan)).toEqual([])
    expect(scan).not.toHaveBeenCalled()
  })
})

describe('assertCensusInputs: a census cannot pass vacuously (D-05)', () => {
  it('fails on zero inputs with a message saying zero inputs must fail', () => {
    expect(() => assertCensusInputs(0)).toThrow(/zero inputs/)
  })

  it('fails on a non-finite count', () => {
    expect(() => assertCensusInputs(Number.NaN)).toThrow(/zero inputs/)
  })

  it('passes with a single title (the adjacent boundary)', () => {
    expect(() => assertCensusInputs(1)).not.toThrow()
  })
})
