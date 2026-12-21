/**
 * The Phase 86 shim and resolver schedule (86-05, D-06 and D-24).
 *
 * D-06: once a service is ported, its TS survives only as a shim (one typed `requestRustInvoke` call
 * whose arguments are built from its parameters) or a resolver (D-24: `const` declarations that gather
 * TS-only inputs, then exactly one typed call), each with a scheduled deletion. This test lists every
 * one, so a shim cannot exist unscheduled and cannot outlive its row.
 *
 * `deletedBy` is the phase that deletes the row: the largest owning phase among its callers by the
 * ROADMAP goals (88 launch and gamedetails, 89/90 Steam, 91 Epic, 92 GOG/Amazon/sideload, 94
 * shortcuts, 98 shell), an integer in 87..99, or (92-02, D-20) a roadmap-declared sub-phase of one: 92.1 (GOG), 92.2 (Amazon and sideload, Rust only) or 92.3 (their cut-over).
 * 98-02 (2026-12-17): the shell phase split into 98, 98.1, 98.2, 98.3, 98.4 and 98.5, so a row dated for the shell names the
 * sub-phase that deletes its last caller (97 D-03, "rows follow their last caller"), not the bare 98.
 *
 * The discovered set is every exported function in non-test src/backend/info/ plus the function
 * holding every `requestRustInvoke(RUST_INFO_<X>` call site outside src/backend/info/. It must equal
 * SCHEDULE's rows by file and name, in both directions. Plans 86-09 onward add the rows, one with
 * each plan that ports its service, and the planted fixtures below keep the
 * detector proven rather than vacuous (82 D-05).
 *
 * Floor: the walk read 611 non-test .ts/.tsx files under src/backend when measured on 2026-11-22
 * (86-05). The floor sits under that so later deletions cannot trip it; never lower it.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  checkShimShape,
  findExportedFunctions,
  findImporters,
  findRustInfoCalls,
  REPO_ROOT,
  walkStripped
} from 'backend/testUtils/infoPortGate'
import type { ShimRow, StrippedFile } from 'backend/testUtils/infoPortGate'
import {
  roadmapText,
  withDeclaredSubphases
} from 'backend/testUtils/roadmapPhases'
import { mkdtempSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

// 97.3-14: 400 -> 390; the DRM / overlay / bridge-runtime closure left the walk reading 393 files (anti-vacuity only).
// 97.3-16: 390 -> 389 (engineSync.ts, selectionView.ts, offlineRefusal.ts and their tests are deleted; measured 389).
// 92.3-18: 389 -> 384. The plan deleted 11 files this walk counts (nile games, library, user, setup, constants, windowsPostInstall; umuGameId;
// runnerLaunchArgv; nileOracle harness, launchRig, scriptedRunner), so the walk reads 395 - 11 = 384; lowered by 5, under the 11 deleted.
// 92.3-19: 384 -> 375. The plan deleted 9 files this walk counts (the six `signInProbe/` modules, `utils/boundedOutputCapture.ts`, `gogrust/auth.ts` and `humbleshortcuts/humbleSignIn.ts`), so the walk reads 375.
// 92.3-20 (2026-12-17): 375 -> 367. The plan deleted 8 files this walk counts (launchAdapters, knownFixLaunchReply, launchrust/builders and
// prepare, info/recentGames, the gog, humble and legendary config stores, among them); measured 367.
// 367 -> 358 at Phase 93 plan 93-21 (2026-12-17): the plan deleted nine production files (backend/downloadmanager/ downloadqueue.ts,
// finishedList.ts, installStallWatchdog.ts, stores.ts and utils.ts, updateElement.ts moved, launchrust/knownFixes.ts and the three store flows.ts); measured 358.
// 358 -> 354 at Phase 93 plan 93-22 (2026-12-17): the four progress listener modules are deleted; measured 354.
// 354 -> 351 at the merge of main into 97.3 (2026-12-18): 97.3-18 deleted the 3 non-test files of testUtils/steamBridgeOracle; measured 351.
// 351 -> 350 at Phase 98 plan 98-01 (2026-12-18): clipboardFlowRegistration.ts and appshell/appManagement.ts deleted (98-04's onlineMonitorOracle/harness.ts added one first, so the walk read 352); measured 350.
// 350 -> 348 at Phase 98 plan 98-05 (2026-12-18): `sidecar/devEpicCookieSweepRegistration.ts` and `constants/urls.ts` deleted (the dead dev cookie-sweep channel and the three page URLs that moved to Rust); measured 348.
// 348 -> 346 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts` and `utils/openDialog.ts` deleted (`openDialog` is a native `app-shell` channel); measured 346.
// 346 -> 345 at Phase 98 plan 98-06 (2026-12-18): `dialog/displayAck.ts` deleted (the `dialogDisplayed` ack table left with the Rust handler); measured 345.
// 345 -> 343 at Phase 98 plan 98-07 (2026-12-18): `sidecar/storeEmbedFlowRegistration.ts` and `store/storeEmbedSeam.ts` deleted (the ten store-embed channels are native `app-shell` channels); measured 343.
// 343 -> 341 at Phase 98 plan 98-08 (2026-12-18): `utils/filesystem/{index,unix,windows}.ts` deleted (`checkDiskSpace` is a native `app-shell` invoke) and the oracle `testUtils/filesOracle/harness.ts` added; measured 341.
// 341 -> 340 at Phase 98 plan 98-09 (2026-12-18): src/backend/testUtils/onlineMonitorOracle/harness.ts and its test deleted (the oracle's goldens stay in the gamelib-app crate); measured 340.
// 340 -> 339 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 339.
// 339 -> 338 at Phase 98 plan 98-10 (2026-12-18): `gamedetails/overrides.ts` and `info/gameOverrides.ts` deleted (`getGameInfo` and `setGameMetadataOverride` are native `app-shell` channels) and the oracle `testUtils/gameDetailsOracle/harness.ts` added; measured 338.
// 338 -> 337 at Phase 98 plan 98-12 (2026-12-18): `testUtils/gameDetailsOracle/harness.ts` and its test deleted (every game channel is native; the goldens stay in the gamelib-app crate); measured 337.
// 337 -> 336 at Phase 98.1 plan 98.1-09 (2026-12-19): `appshell/language.ts` deleted (`changeLanguage` is a native `settings` send); measured 336.
// 336 -> 332 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 332.
// 332 -> 329 at 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts`, `utils/helperBinaries/index.ts` and `gogrust/presenceShims.ts` deleted (the four runner channels are native); measured 329.
// 329 -> 328 at 98.1-14 (2026-12-19): `testUtils/wineFactsOracle/harness.ts` is deleted with the recorder's last cases (`callTool` is native); measured 328.
// 328 -> 324 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 324.
// 324 -> 322 at 98.1-15 (2026-12-19): `testUtils/shortcutInputsOracle/harness.ts` and `sidecar/shortcutsResolvers.ts` deleted (the six shortcut channels are native); measured 322.
// 98.2-01 (2026-12-19): 322 -> 321, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 321.
// 98.2-11 (2026-12-19): lowered to the measured count after the TS uninstall files were deleted.
// 98.2-13 (2026-12-19): 318 -> 316; `launchrust/launchUtils.ts` and `humbleshortcuts/shortcuts.ts` are deleted.
// 98.2-16 (2026-12-20): 316 -> 314, `refreshShim.ts` and `humbleOwnership.ts` are deleted with the TS refresh; measured 314.
// 98.2-20 (2026-12-20): moveNative.ts, bridgeScan.ts, installReconcile.ts and their two recorders are deleted; 314 -> 310, measured 310.
// 98.2-22 (2026-12-20): the TS update check (`utils/checkGameUpdates.ts`, `sidecar/installFlowRegistration.ts`) is deleted, with `downloads/updateElement.ts` (its last caller was `autoUpdate`), and `autoUpdateAttempts.ts` and `mirror/updateShims.ts`; 310 -> 305, measured 305.
// 305 -> 301 at Phase 98.2 plan 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their
// tests are deleted. Measured 301.
// 301 -> 300 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted; measured 300.
// 98.3-03 (2026-12-21): 300 -> 297, `sidecar/steamAuthFlowRegistration.ts`, `gameRequirements.ts`, `bridge/bridgeInstallForm.ts` and `sweepInstallCopies.ts` are deleted (the three channels are native); measured 297.
// 98.3-07 (2026-12-21): 297 -> 296, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 296.
// 98.3-08 (2026-12-21): 296 -> 295, `bridgeMaintenanceDriver.ts` is deleted (Verify is native); measured 295.
// 98.3-10 (2026-12-21): 295 -> 287, the Stop surface is deleted (the `kill` channel is native): `gamedetails/dispatch.ts`, `gameDetailsFlowRegistration.ts`,
// `bridgeStopProbe.ts`, `launchEngineStep.ts`, `bestEffortKill.ts`, `sideloadrust/libraryShims.ts`, `enginewine/launch.ts`, `library/installPolling.ts` and the kill recorder's harness; measured 287.
// 98.3-12 (2026-12-21): 287 -> 279, the TS 32-bit recovery is deleted with its tests; measured 279.
// 98.3-13 (2026-12-21): 279 -> 266, the TS bridge install route is deleted with its tests; measured 266.
// 98.3-14 (2026-12-21): 266 -> 261, the lease side of the session shim and the two Steam sign-in listeners are deleted with their tests; measured 261.
// 98.3-16 (2026-12-21): 261 -> 252, `bridgeVerdict.ts`, `bridgeRoute.ts`, `acfState.ts`, `bridgeBottleLifecycle.ts` and `enginewine/bottles.ts` are deleted; measured 252.
// 224 -> 218 at 98.4-09 (2026-12-21): `appShellFlowRegistration.ts`, the app-shell helpers only it kept alive (`appshell/`, `testShellState.ts`, `appShellOracle/`, `launchrust/funnel.ts`) and their tests are deleted; measured 218.
// 218 -> 211 at 98.4-10 (2026-12-21): the OAuth capture, its registration, the login seam and its install, the user agent helper, the capture oracle and their tests are deleted; `testUtils/ipcViews.ts`, the helper only the deleted capture test imported, goes too; measured 211.
const BACKEND_FILES_FLOOR = 211 // // 252 -> 224 (98.4-08, 2026-12-21: protocol.ts, the TS store routers, the Steam router and launch shims, the save and library shims and the schedules they fed are deleted; measured 224)
const INFO_DIR = 'src/backend/info'

/** The integer phases a row may be deleted by (87..99). */
const PHASES_87_TO_99: readonly number[] = Array.from(
  { length: 13 },
  (_, i) => 87 + i
)

/** Those integers plus every sub-phase of one that the ROADMAP declares (92-02, D-20). */
const DELETED_BY = withDeclaredSubphases(PHASES_87_TO_99, roadmapText())

interface ScheduleRow extends ShimRow {
  /** The exported function's name. */
  name: string
  /** Repo-relative file holding it. */
  file: string
  /** The `RUST_INFO_*` constant its one typed call sends. */
  channel: string
  /** Repo-relative non-test files that import `file`. */
  callers: readonly string[]
  /** The phase that deletes this row, 87..99. */
  deletedBy: number
}

/**
 * `anticheat.ts` is imported by the sidecar boot alone (the `releasesInfoReady` listener calls the status
 * and download shims); the launcher's launch-time lookup left with `prepareWineLaunch` in 88.1-15. `callers` is
 * per FILE, so all three rows list the one importer.
 */
const ANTICHEAT_CALLERS = ['src/backend/sidecar/bootstrap.ts'] as const

const SCHEDULE: readonly ScheduleRow[] = [
  // 86-09, recent games: `info/recentGames.ts` held two one-call shims (`addRecentGame`, `removeRecentGame`). 90.2-25 deleted the Steam
  // launch dispatch caller and 97.3-09 the bridge router's; 92.3-16 deleted the last, the sideload manager (`sideload/games.ts`), so
  // 92.3-20 deleted both shims and the file, with their rows. Rust's Play and uninstall write the recent game themselves.
  // 86-11, per-game overrides: four one-call shims over `gamelib-info` `overrides` (`info/gameOverrides.ts`). Phase 98 plan 98-10
  // (2026-12-18) deleted the file and its four rows: `getGameInfo` and `setGameMetadataOverride` are native `app-shell` channels that
  // call the overrides ops in process, so the shims' last callers (`gamedetails/dispatch.ts`, `gamedetails/overrides.ts`) are gone.
  // 86-13, anti-cheat: three one-call shims over `gamelib-info` `anticheat`. The sidecar boot's
  // `releasesInfoReady` listener keeps TS's check-then-wait order: it calls `anticheatStatus`, and
  // only when the file is stale waits for the network and calls `anticheatDownload`. That online
  // wait is TS until phase 88 ports `online_monitor`, which deletes both; the launcher's launch-time
  // lookup (`gameAnticheatInfo`) goes with phase 88's launch rewrite.
  {
    name: 'anticheatStatus',
    file: 'src/backend/info/anticheat.ts',
    shape: 'shim',
    channel: 'RUST_INFO_ANTICHEAT_STATUS',
    callers: ANTICHEAT_CALLERS,
    deletedBy: 88
  },
  {
    name: 'anticheatDownload',
    file: 'src/backend/info/anticheat.ts',
    shape: 'shim',
    channel: 'RUST_INFO_ANTICHEAT_DOWNLOAD',
    callers: ANTICHEAT_CALLERS,
    deletedBy: 88
  },
  {
    name: 'gameAnticheatInfo',
    file: 'src/backend/info/anticheat.ts',
    shape: 'shim',
    channel: 'RUST_INFO_ANTICHEAT_INFO',
    callers: ANTICHEAT_CALLERS,
    deletedBy: 88
  }
  // 86-19's CrossOver rating-map resolver `getCrossoverIndex` (`info/crossover.ts`) is gone: 98.1-10 (2026-12-19) made the
  // channel native (`compat_native.rs`, which gathers every library's games in Rust) and deleted its row.
  // 86-23's wiki cache clear shim (`clearWikiGameInfoCache`, `info/wiki.ts`) went with the TS Clear Cache (98.2-23). Phase 94 plan 24
  // deleted the `getWikiGameInfo` resolver, and 92.3-20 the `getUmuId` shim.
]

const key = (file: string, name: string): string => `${file}#${name}`

/** `file#name` for every function the schedule must list, found in `files`. */
function discover(files: readonly StrippedFile[]): string[] {
  const found = new Set<string>()
  for (const f of files) {
    if (f.path.startsWith(`${INFO_DIR}/`) && /\.tsx?$/.test(f.path)) {
      for (const name of findExportedFunctions(f.path, f.code)) {
        found.add(key(f.path, name))
      }
    }
  }
  for (const call of findRustInfoCalls(
    files.filter((f) => !f.path.startsWith(`${INFO_DIR}/`))
  )) {
    found.add(key(call.path, call.fn))
  }
  return [...found].sort()
}

/** Both directions of the set-equality check. */
function diff(
  discovered: readonly string[],
  scheduled: readonly string[]
): { unscheduled: string[]; orphaned: string[] } {
  return {
    unscheduled: discovered.filter((k) => !scheduled.includes(k)),
    orphaned: scheduled.filter((k) => !discovered.includes(k))
  }
}

const planted = (path: string, code: string): StrippedFile => ({
  path,
  raw: code,
  code
})

const backendWalk = walkStripped(['src/backend'], { ext: /\.tsx?$/ })
const allWalk = walkStripped(['src', 'meta'], { ext: /\.tsx?$/ })

describe('infoShimSchedule', () => {
  it('anti-vacuity: the walk read a real src/backend tree', () => {
    assertAtOrAboveFloor(
      'infoShimSchedule src/backend files',
      backendWalk.count,
      BACKEND_FILES_FLOOR
    )
  })

  it('the discovered shims and resolvers equal the schedule rows, by file and name', () => {
    const scheduled = SCHEDULE.map((r) => key(r.file, r.name)).sort()
    expect(diff(discover(allWalk.files), scheduled)).toEqual({
      unscheduled: [],
      orphaned: []
    })
  })

  it('every row has a unique file and name', () => {
    const keys = SCHEDULE.map((r) => key(r.file, r.name))
    expect(new Set(keys).size).toBe(keys.length)
  })

  // One loop per check rather than `it.each`, so a schedule that ever empties again does not trip jest's empty-table refusal.
  it('every row has the shape it claims and sends its row channel', () => {
    const calls = findRustInfoCalls(allWalk.files)
    for (const row of SCHEDULE) {
      const source = readFileSync(join(REPO_ROOT, row.file), 'utf8')
      expect({
        row: row.name,
        problems: checkShimShape(source, row.name, row)
      }).toEqual({ row: row.name, problems: [] })
      const sent = calls.find((c) => c.path === row.file && c.fn === row.name)
      expect({ row: row.name, channel: sent?.constant }).toEqual({
        row: row.name,
        channel: row.channel
      })
    }
  })

  it('every row is scheduled for deletion in a phase 87..99 or a roadmap-declared sub-phase of one', () => {
    for (const row of SCHEDULE) {
      expect({ row: row.name, legal: DELETED_BY.has(row.deletedBy) }).toEqual({
        row: row.name,
        legal: true
      })
    }
  })

  it('self-test: a roadmap-declared sub-phase is legal and an undeclared one is not (92-02, D-20)', () => {
    const planted = withDeclaredSubphases(
      PHASES_87_TO_99,
      '### Phase 92.1: a\n### Phase 92.3: b\n'
    )
    expect(planted.has(92.1)).toBe(true)
    expect(planted.has(92.3)).toBe(true)
    expect(planted.has(92.5)).toBe(false)
    expect(DELETED_BY.has(92.1)).toBe(true)
    expect(DELETED_BY.has(92.3)).toBe(true)
    expect(DELETED_BY.has(92.5)).toBe(false)
  })

  it('every row is imported by exactly its listed callers', () => {
    for (const row of SCHEDULE) {
      expect({
        row: row.name,
        importers: findImporters(allWalk.files, row.file).sort()
      }).toEqual({ row: row.name, importers: [...row.callers].sort() })
    }
  })
})

describe('infoShimSchedule detector (planted fixtures)', () => {
  const SHIM =
    'export async function f(deps, a) { return deps.requestRustInvoke(RUST_INFO_X, [{ a }]) }'

  it('a planted shim passes as shape shim', () => {
    expect(checkShimShape(SHIM, 'f', { shape: 'shim' })).toEqual([])
  })

  it('an expression-bodied arrow shim and a destructured-deps shim pass', () => {
    expect(
      checkShimShape(
        'export const g = (deps, a) => deps.requestRustInvoke(RUST_INFO_X, [a])',
        'g',
        { shape: 'shim' }
      )
    ).toEqual([])
    expect(
      checkShimShape(
        'export async function h({ requestRustInvoke }, a) { return await requestRustInvoke(RUST_INFO_X, [a.id]) }',
        'h',
        { shape: 'shim' }
      )
    ).toEqual([])
  })

  it.each([
    ['a log', 'logInfo(a);', 'logInfo(a)'],
    ['an if', 'if (!a) { return null }', 'if (!a)'],
    ['a try', 'try { await x() } catch { }', 'try {'],
    ['a const', 'const b = a + 1;', 'const b = a + 1']
  ])(
    'a planted shim with %s before the call fails naming the statement',
    (_n, stmt, named) => {
      const src = `export async function f(deps, a) { ${stmt} return deps.requestRustInvoke(RUST_INFO_X, [{ a }]) }`
      const problems = checkShimShape(src, 'f', { shape: 'shim' })
      expect(problems).toHaveLength(1)
      expect(problems[0]).toContain('extra statement before the call')
      expect(problems[0]).toContain(named)
    }
  )

  it('a planted shim that does not return the call fails', () => {
    const src =
      'export async function f(deps, a) { await deps.requestRustInvoke(RUST_INFO_X, [a]) }'
    expect(checkShimShape(src, 'f', { shape: 'shim' })).toEqual([
      expect.stringContaining('the last statement must return the call')
    ])
  })

  it('a planted shim wrapping the call in a transform fails', () => {
    const src =
      'export async function f(deps, a) { return (await deps.requestRustInvoke(RUST_INFO_X, [a])).items }'
    expect(checkShimShape(src, 'f', { shape: 'shim' })).toEqual([
      expect.stringContaining(
        'the returned value must be the requestRustInvoke call'
      )
    ])
  })

  it('a planted function with two requestRustInvoke calls fails', () => {
    const twice =
      'export async function f(deps, a) { await deps.requestRustInvoke(RUST_INFO_X, [a]); return deps.requestRustInvoke(RUST_INFO_Y, [a]) }'
    expect(checkShimShape(twice, 'f', { shape: 'shim' })).toEqual([
      expect.stringContaining('holds 2 requestRustInvoke calls')
    ])
    const nested =
      'export async function f(deps, a) { return deps.requestRustInvoke(RUST_INFO_X, [deps.requestRustInvoke(RUST_INFO_Y, [a])]) }'
    expect(checkShimShape(nested, 'f', { shape: 'shim' })).toEqual([
      expect.stringContaining('holds 2 requestRustInvoke calls')
    ])
  })

  it('a planted call whose first argument is not a RUST_INFO constant fails', () => {
    const src =
      'export async function f(deps, a) { return deps.requestRustInvoke(RUST_APP_EXIT, [a]) }'
    expect(checkShimShape(src, 'f', { shape: 'shim' })).toEqual([
      expect.stringContaining(
        'the first argument must be a RUST_INFO_* constant'
      )
    ])
  })

  it.each([
    [
      'a module constant',
      'const TOKEN = 1;\nexport async function f(deps, a) { return deps.requestRustInvoke(RUST_INFO_X, [TOKEN]) }',
      "names 'TOKEN'"
    ],
    [
      'a function call',
      'export async function f(deps, a) { return deps.requestRustInvoke(RUST_INFO_X, [load(a)]) }',
      'CallExpression'
    ],
    [
      'a conditional',
      'export async function f(deps, a) { return deps.requestRustInvoke(RUST_INFO_X, [a ? 1 : 2]) }',
      'ConditionalExpression'
    ],
    [
      'a template with a substitution',
      'export async function f(deps, a) { return deps.requestRustInvoke(RUST_INFO_X, [`k-${a}`]) }',
      'TemplateExpression'
    ]
  ])('a planted shim argument built from %s fails', (_n, src, named) => {
    const problems = checkShimShape(src, 'f', { shape: 'shim' })
    expect(problems).toHaveLength(1)
    expect(problems[0]).toContain(named)
  })

  it('a planted shim calling through something that is not a parameter fails', () => {
    const src =
      'export async function f(a) { return globalRpc.requestRustInvoke(RUST_INFO_X, [a]) }'
    expect(checkShimShape(src, 'f', { shape: 'shim' })).toEqual([
      expect.stringContaining(
        "goes through 'globalRpc', which is not a parameter"
      )
    ])
  })

  it('a missing function and a shim row that names inputs fail', () => {
    expect(checkShimShape(SHIM, 'nope', { shape: 'shim' })).toEqual([
      expect.stringContaining('no exported function of that name')
    ])
    expect(checkShimShape(SHIM, 'f', { shape: 'shim', inputs: ['a'] })).toEqual(
      [expect.stringContaining('a shim row names no inputs')]
    )
  })

  const RESOLVER =
    'export async function r(deps, id) { const games = await load(id); return deps.requestRustInvoke(RUST_INFO_Y, [{ games }]) }'

  it('a planted resolver passes when the row inputs are the const names and fails when they are not', () => {
    expect(
      checkShimShape(RESOLVER, 'r', { shape: 'resolver', inputs: ['games'] })
    ).toEqual([])
    expect(
      checkShimShape(RESOLVER, 'r', { shape: 'resolver', inputs: ['other'] })
    ).toEqual([
      expect.stringContaining(
        "const names [games] are not exactly the row's inputs [other]"
      )
    ])
    expect(
      checkShimShape(RESOLVER, 'r', { shape: 'resolver', inputs: [] })
    ).toEqual([expect.stringContaining('are not exactly the row')])
  })

  it('a planted resolver with several consts passes in any order, and a missing const fails', () => {
    const src =
      'export async function r(deps) { const token = await t(); const games = await g(); return deps.requestRustInvoke(RUST_INFO_Y, [{ token, games }]) }'
    expect(
      checkShimShape(src, 'r', {
        shape: 'resolver',
        inputs: ['games', 'token']
      })
    ).toEqual([])
    expect(
      checkShimShape(src, 'r', { shape: 'resolver', inputs: ['games'] })
    ).toEqual([expect.stringContaining('are not exactly the row')])
  })

  it('a planted resolver with a non-const statement before the call fails naming it', () => {
    const letCase =
      'export async function r(deps) { let games = await g(); return deps.requestRustInvoke(RUST_INFO_Y, [{ games }]) }'
    const logCase =
      'export async function r(deps) { const games = await g(); logInfo(games); return deps.requestRustInvoke(RUST_INFO_Y, [{ games }]) }'
    expect(
      checkShimShape(letCase, 'r', { shape: 'resolver', inputs: ['games'] })
    ).toEqual(
      expect.arrayContaining([
        expect.stringContaining('only const declarations may precede the call')
      ])
    )
    expect(
      checkShimShape(logCase, 'r', { shape: 'resolver', inputs: ['games'] })
    ).toEqual([
      expect.stringContaining(
        'only const declarations may precede the call, found: logInfo(games)'
      )
    ])
  })

  it('a planted resolver argument may read its consts and parameters but not other names', () => {
    const bad =
      'export async function r(deps) { const games = await g(); return deps.requestRustInvoke(RUST_INFO_Y, [{ games, extra }]) }'
    expect(
      checkShimShape(bad, 'r', { shape: 'resolver', inputs: ['games'] })
    ).toEqual([expect.stringContaining("names 'extra'")])
  })

  describe('discovery set-equality', () => {
    const infoFile = planted(
      `${INFO_DIR}/things.ts`,
      `${SHIM}\nexport const g = (deps) => deps.requestRustInvoke(RUST_INFO_X, [])\nfunction hidden() {}`
    )
    const callerFile = planted(
      'src/backend/launch/use.ts',
      'export const callAnon = (deps) => { deps.list.forEach(() => deps.requestRustInvoke(RUST_INFO_Z, [])) }'
    )

    it('discovers exported info functions and the function holding an outside call site', () => {
      expect(discover([infoFile, callerFile])).toEqual([
        'src/backend/info/things.ts#f',
        'src/backend/info/things.ts#g',
        'src/backend/launch/use.ts#callAnon'
      ])
    })

    it('a planted exported function with no schedule row fails the check', () => {
      expect(
        diff(discover([infoFile]), [key(`${INFO_DIR}/things.ts`, 'f')])
      ).toEqual({
        unscheduled: ['src/backend/info/things.ts#g'],
        orphaned: []
      })
    })

    it('a row with no discovered function fails the check', () => {
      expect(
        diff(discover([infoFile]), [
          key(`${INFO_DIR}/things.ts`, 'f'),
          key(`${INFO_DIR}/things.ts`, 'g'),
          key(`${INFO_DIR}/things.ts`, 'gone')
        ])
      ).toEqual({
        unscheduled: [],
        orphaned: ['src/backend/info/things.ts#gone']
      })
    })

    it('an outside call site is discovered by the function that holds it, so an unlisted one fails', () => {
      const held = planted(
        'src/backend/launch/use.ts',
        'export function useIt(deps) { return deps.requestRustInvoke(RUST_INFO_Z, []) }'
      )
      expect(diff(discover([held]), [])).toEqual({
        unscheduled: ['src/backend/launch/use.ts#useIt'],
        orphaned: []
      })
    })

    it('an outside call to a non-INFO channel is not discovered', () => {
      const quiet = planted(
        'src/backend/launch/use.ts',
        'export function useIt(deps) { return deps.requestRustInvoke(RUST_APP_EXIT, []) }'
      )
      expect(discover([quiet])).toEqual([])
    })

    it('with no shims on disk and an empty schedule the check passes (the detector above is not vacuous)', () => {
      expect(diff(discover([]), [])).toEqual({ unscheduled: [], orphaned: [] })
      expect(
        diff(discover([planted('src/backend/a.ts', 'export const a = 1')]), [])
      ).toEqual({
        unscheduled: [],
        orphaned: []
      })
    })
  })

  describe('importer detection', () => {
    const files = [
      planted('src/backend/info/things.ts', 'export const f = 1'),
      planted(
        'src/backend/launch/a.ts',
        "import { f } from 'backend/info/things'"
      ),
      planted('src/backend/launch/b.ts', "export { f } from '../info/things'"),
      planted(
        'src/backend/launch/c.ts',
        "const m = await import('backend/info/things')"
      ),
      planted(
        'src/backend/launch/d.ts',
        "import { f } from 'backend/info/thingsMore'"
      ),
      planted('src/backend/info/e.ts', "import { f } from './things'")
    ]

    it('finds bare, relative, re-export and dynamic importers and not a sibling name', () => {
      expect(findImporters(files, 'src/backend/info/things.ts').sort()).toEqual(
        [
          'src/backend/info/e.ts',
          'src/backend/launch/a.ts',
          'src/backend/launch/b.ts',
          'src/backend/launch/c.ts'
        ]
      )
    })

    it('an unlisted importer is a difference the caller check would report', () => {
      const listed = ['src/backend/launch/a.ts']
      const actual = findImporters(files, 'src/backend/info/things.ts')
      expect(actual.filter((p) => !listed.includes(p)).length).toBeGreaterThan(
        0
      )
    })
  })

  it('self-test: an empty directory walks no files and fails the schedule floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'info-shim-schedule-'))
    try {
      const walk = walkStripped(['src/backend'], { base: dir })
      expect(walk.count).toBe(0)
      expect(() =>
        assertAtOrAboveFloor(
          'infoShimSchedule src/backend files',
          walk.count,
          BACKEND_FILES_FLOOR
        )
      ).toThrow(/infoShimSchedule src\/backend files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
