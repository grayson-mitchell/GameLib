/**
 * Phase 66.1 end-state source gates (plan 27). Zero jest.mock: this file only reads source text,
 * so it adds nothing to the mock ceilings.
 *
 * What it pins: the transitional registries/facades are gone and stay gone; stores modules are
 * only value-imported by the stores factory and the boot; the launcher, command runner,
 * quit handler and every flow registration spawn nothing through child_process directly; and
 * neither the manager table nor any stores module constructs anything at import time.
 *
 * Every scan asserts a minimum file count so a half-empty walk cannot pass.
 */
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, relative as nodeRelative, sep } from 'node:path'
import * as ts from 'typescript'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

const BACKEND = join(__dirname, '..')

/**
 * Every census here matches `/`-separated text (regexes, `startsWith('stores/')`, `includes`), so
 * paths are read in their `/` form on every host; on win32 `path.relative` and `join` would
 * otherwise hand them back with backslashes and each scan would silently match nothing.
 */
const posix = (p: string): string => p.split(sep).join('/')
const relative = (from: string, to: string): string =>
  posix(nodeRelative(from, to))

function walk(dir: string, out: string[] = []): string[] {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name)
    if (statSync(full).isDirectory()) walk(full, out)
    else out.push(full)
  }
  return out
}

/**
 * Test infrastructure is excluded from the production scans by name, not by accident. The one
 * place in it that may value-import stores modules is testUtils/testServices.ts (the test-side
 * stores factory); a dedicated test below pins that no other testUtils file does.
 */
const isTestInfra = (file: string): boolean =>
  /(^|\/)(__tests__|__mocks__|testUtils)\//.test(relative(BACKEND, file)) ||
  /\.(test|spec)\.tsx?$/.test(file) ||
  /jest\.[A-Za-z]+\.(ts|js)$/.test(file)

const nonTestSources = walk(BACKEND).filter(
  (f) => /\.ts$/.test(f) && !f.endsWith('.d.ts') && !isTestInfra(f)
)

const stripped = new Map<string, string>()
const source = (file: string): string => {
  let text = stripped.get(file)
  if (text === undefined) {
    text = stripSourceComments(readFileSync(file, 'utf-8'))
    stripped.set(file, text)
  }
  return text
}

/**
 * Top-level `const|let|var` statements whose initializer constructs something at import time
 * (a `new X(...)` outside any function body). Matched on the whole statement via the parser,
 * so a prettier-wrapped `const x =\n  new X(` is caught as well as the one-line form.
 */
function topLevelNewStatements(text: string): string[] {
  const sf = ts.createSourceFile('x.ts', text, ts.ScriptTarget.Latest, true)
  const out: string[] = []
  const hasNewOutsideFunctions = (node: ts.Node): boolean => {
    if (ts.isNewExpression(node)) return true
    if (ts.isFunctionLike(node) || ts.isClassLike(node)) return false
    return ts.forEachChild(node, hasNewOutsideFunctions) ?? false
  }
  for (const st of sf.statements) {
    if (!ts.isVariableStatement(st)) continue
    for (const decl of st.declarationList.declarations) {
      if (decl.initializer && hasNewOutsideFunctions(decl.initializer)) {
        out.push(decl.getText(sf).replace(/\s+/g, ' ').slice(0, 80))
      }
    }
  }
  return out
}

const rel = (file: string): string => relative(BACKEND, file)

const STORES_MODULES = [
  'constants/key_value_stores.ts',
  ...walk(BACKEND)
    .map(rel)
    .filter(
      (f) =>
        /(^|\/)stores\.ts$/.test(f) &&
        !f.startsWith('stores/') &&
        !f.includes('__tests__')
    )
]

describe('census floors cannot pass vacuously (D-05)', () => {
  it('an empty directory walk fails the floor guard', () => {
    const empty = mkdtempSync(join(tmpdir(), 'gamelib-diphasegates-empty-'))
    try {
      const scanned = walk(empty).filter((f) => /\.ts$/.test(f))
      expect(scanned).toHaveLength(0)
      expect(() =>
        assertAtOrAboveFloor('empty walk', scanned.length, 400)
      ).toThrow(/below the floor/)
    } finally {
      rmSync(empty, { recursive: true, force: true })
    }
  })
})

describe('66.1 end state: removed collaborators', () => {
  it('scans a full backend tree', () => {
    // 400 -> 383 at the merge of main into phase/95 (2026-12-11): the Phase 95-96.2 and 91.2 deletions together, measured.
    // 383 -> 380 by 96.3-15, which deleted four non-test sources (provisionBottle, setupDownloads, setupPayloadMemory,
    // bridgeBottleReap); the floor follows the deletion.
    // 380 -> 378 by 96.3-16, which deleted two non-test sources (bottledSteam, bottleProcessMonitor); 378 -> 377 by 96.3-17,
    // which deleted uninstallBottle.ts. 376 -> 350 by 97.3-09, which deleted exactly 26 non-test sources (the TS bridge launch head,
    // its direct-launch arm, their exclusive closure, the anonymous PICS client and gameEngineDialogs.ts); measured 376 before and 350 after.
    // 350 -> 343 by 97.3-13 (2026-12-15), which deleted exactly 7 non-test sources (bridgeSessionReactions.ts and its closure:
    // enginewine/state.ts, bottleLaunchSignals.ts, bridgeDirectLaunchOutcome.ts, bridgeLaunchNotices.ts, overlayAttachWatch.ts,
    // bridgeBottleSettle.ts); measured 350 before and 343 after.
    // 343 -> 313 by 97.3-14 (2026-12-15), which deleted exactly 30 non-test sources (the TS DRM mode, overlay and bridge runtime and
    // the files only they imported: gameDrmLaunch.ts, bridgeRuntime.ts, bridge/drm/* bar drmPaths.ts, bridge/overlay/*, bridgeConfig.ts,
    // containedWrite.ts, originalRestore.ts, shimOriginals.ts, steamProcesses.ts); measured 343 before and 313 after.
    // 313 -> 312 by 97.3-15, which deleted drmPaths.ts (its one export moved to meta/steamBridgeArchives.ts); measured 313 before and 312 after.
    // 312 -> 309 by 97.3-16 (engineSync.ts, selectionView.ts and offlineRefusal.ts deleted); measured 309.
    // 309 -> 307 by 92.3-18 (nile/games.ts, library.ts, user.ts, setup.ts and the other nile files deleted); measured 307.
    // 307 -> 298 by 92.3-19 (the six `signInProbe/` modules, `utils/boundedOutputCapture.ts`, `gogrust/auth.ts` and `humbleshortcuts/humbleSignIn.ts` deleted); measured 298.
    // 298 -> 290 by 92.3-20 (2026-12-17): the 8 non-test backend files named in `DEFAULT_MIN_BACKEND_FILES` (meta/backendDiCeilings.cjs); measured 290.
    // 290 -> 281 at Phase 93 plan 93-21 (2026-12-17): the plan deleted nine production files (backend/downloadmanager/ downloadqueue.ts,
    // finishedList.ts, installStallWatchdog.ts, stores.ts and utils.ts, updateElement.ts moved, launchrust/knownFixes.ts and the three store flows.ts); measured 281.
    // 281 -> 277 at Phase 93 plan 93-22 (2026-12-17): the four progress listener modules are deleted; measured 277.
    // 277 -> 275 at Phase 98 plan 98-01 (2026-12-18): `clipboardFlowRegistration.ts` and `appshell/appManagement.ts` are deleted; measured 275.
    // 275 -> 273 at Phase 98 plan 98-05 (2026-12-18): devEpicCookieSweepRegistration.ts and constants/urls.ts deleted; measured 273.
    // 273 -> 271 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts` and `utils/openDialog.ts` deleted; measured 271.
    // 271 -> 270 at Phase 98 plan 98-06 (2026-12-18): `dialog/displayAck.ts` deleted; measured 270.
    // 270 -> 268 at Phase 98 plan 98-07 (2026-12-18): `sidecar/storeEmbedFlowRegistration.ts` and `store/storeEmbedSeam.ts` deleted (the ten store-embed channels are native `app-shell` channels); measured 268.
    // 268 -> 265 at Phase 98 plan 98-08 (2026-12-18): `utils/filesystem/{index,unix,windows}.ts` deleted (`checkDiskSpace` is a native `app-shell` invoke); measured 265.
    // 265 -> 264 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 264.
    // 264 -> 262 at Phase 98 plan 98-10 (2026-12-18): `gamedetails/overrides.ts` and `info/gameOverrides.ts` deleted (`getGameInfo` and `setGameMetadataOverride` are native `app-shell` channels); measured 262.
    // 262 -> 261 at Phase 98.1 plan 98.1-04 (2026-12-19): `settingsMirrorResync.ts` deleted (the boot's settings mirror resync is Rust's); measured 261.
    // 261 -> 260 at Phase 98.1 plan 98.1-05 (2026-12-19): `sidecar/gameSettingWrite.ts` deleted (`setSetting` writes through the Rust writer); measured 260.
    // 260 -> 259 at Phase 98.1 plan 98.1-06 (2026-12-19): `enginewine/wineDiscovery.ts` deleted; measured 259.
    // 259 -> 258 at Phase 98.1 plan 98.1-17 (2026-12-19): `sidecar/settingsFlowRegistration.ts` deleted (every settings channel is native); measured 258.
    // 258 -> 257 at Phase 98.1 plan 98.1-09 (2026-12-19): `appshell/language.ts` deleted (`changeLanguage` is a native `settings` send); measured 257.
    // 257 -> 253 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 253.
    // 253 -> 250 at 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts`, `utils/helperBinaries/index.ts` and `gogrust/presenceShims.ts` deleted (the four runner channels are native); measured 250.
    // 250 -> 246 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 246.
    // 246 -> 245 at 98.1-15 (2026-12-19): `sidecar/shortcutsResolvers.ts` is deleted; measured 245.
    // 98.2-01 (2026-12-19): 245 -> 244, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 244.
    // 98.2-04 (2026-12-19): 244 -> 243, `steam/bridge/directLaunchVerdictCore.ts` is deleted (the verdict view is Rust's); measured 243.
    // 98.2-11 (2026-12-19): lowered to the measured count after the TS uninstall files were deleted.
    // 98.2-13 (2026-12-19): 240 -> 238, two TS modules deleted with the TS import (measured 238).
    // 98.2-16 (2026-12-20): 238 -> 236, `refreshShim.ts` and `humbleOwnership.ts` are deleted (measured 236).
    // 98.2-17 (2026-12-20): 236 -> 235, `sidecar/steamFlowRegistration.ts` is deleted with the focus frame (measured 235).
    // 98.2-20 (2026-12-20): 235 -> 232, moveNative.ts, bridgeScan.ts and installReconcile.ts are deleted (measured 232).
    // 98.2-22 (2026-12-20): 232 -> 227, the TS update check, its registration module, `downloads/updateElement.ts`, the auto-update marker and the update-state mirror read are deleted (measured 227).
    // 227 -> 223 at 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their tests are deleted (measured 223).
    // 223 -> 222 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted; measured 222.
    // 98.3-07 (2026-12-21): 218 -> 217, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 217.
    // 98.3-08 (2026-12-21): 217 -> 216, `bridgeMaintenanceDriver.ts` is deleted (Verify is native); measured 216.
    // 98.3-10 (2026-12-21): 216 -> 208, the TS Stop surface and its recorder are deleted (measured 208).
    // 98.3-12 (2026-12-21): 208 -> 201, the TS 32-bit recovery is deleted with its tests; measured 201.
    // 98.3-13 (2026-12-21): 201 -> 189, the TS bridge install route is deleted with its tests; measured 189.
    // 98.3-14 (2026-12-21): 189 -> 184, the session shim's lease side is deleted; measured 184.
    // 98.3-16 (2026-12-21): 184 -> 177, `bridgeVerdict.ts`, `bridgeRoute.ts`, `acfState.ts`, `bridgeBottleLifecycle.ts` and `enginewine/bottles.ts` are deleted; measured 177.
    // 98.4-06 (2026-12-21): 177 -> 174, `quitHandler.ts`, `bridgeShims.ts` and `bridgeReplies.ts` are deleted; measured 174.
    // 98.4-08 (2026-12-21): 174 -> 173, `protocol.ts` is deleted; 173 -> 154, the TS store routers, `createStoreManagers`, the launcher,
    // the Steam library manager and the bottle-settings overlay are deleted; measured 154.
    // 98.4-08 (2026-12-21): 154 -> 151, the router shim files (`gogrust/saveShims.ts`, `legendaryrust/libraryShims.ts`) and the files only they kept alive are deleted; measured 151.
    // 98.4-08 (2026-12-21): 151 -> 149, `steam/session/launchShims.ts` and `launchReplies.ts` are deleted with their only callers; measured 149.
    // 98.4-08 (2026-12-21): 149 -> 147, `steam/titleSettings.ts` and `steam/metadataCapture.ts` are deleted with the Steam router's last callers; measured 147.
    // 98.4-09 (2026-12-21): 147 -> 143, `appShellFlowRegistration.ts`, `appshell/themes.ts`, `appshell/releases.ts` and `launchrust/funnel.ts` are deleted; measured 143.
    // 98.4-10 (2026-12-21): 143 -> 138, the OAuth capture, its registration, the login seam, its install and the user agent helper are deleted; measured 138.
    // 138 -> 133 (98.4-11, 2026-12-21: five non-test sources are deleted with the boot jobs; measured 133)
    assertAtOrAboveFloor('66.1 nonTestSources', nonTestSources.length, 133)
  })

  const FORBIDDEN = [
    'libraryManagerMap',
    'storeLaunchHooks',
    'trackedChildren',
    'longLivedChildren',
    'legacyManagerDeps',
    'legacyBootQueue',
    'legacyChildren',
    'services/legacyFacades'
  ]

  it.each(FORBIDDEN)('no non-test file references %s', (name) => {
    const offenders = nonTestSources
      .filter((f) => source(f).includes(name))
      .map(rel)
    expect(offenders).toEqual([])
  })

  it('the legacy facades module does not exist', () => {
    expect(existsSync(join(BACKEND, 'services', 'legacyFacades.ts'))).toBe(
      false
    )
    expect(existsSync(join(BACKEND, 'trackedChildren.ts'))).toBe(false)
    expect(existsSync(join(BACKEND, 'longLivedChildren.ts'))).toBe(false)
  })

  it('utils.ts no longer exports spawnAsync, handleExit or getGame', () => {
    expect(source(join(BACKEND, 'utils.ts'))).not.toMatch(
      /^export (const|async function|function) (spawnAsync|handleExit|getGame)\b/m
    )
  })
})

describe('66.1 end state: stores modules', () => {
  // 17 -> 16 at Phase 84 plan 84-06 (2026-11-21): logger/stores.ts was deleted (its one store,
  // `uploadedLogs`, is owned by Rust now); the walk found one fewer module, not a parse miss.
  // 16 -> 15 at Phase 85 plan 85-21 (2026-11-22): migration/stores.ts was deleted with the TS
  // migration system (D-06).
  // 15 -> 14 at Phase 86 plan 86-11 (2026-11-23): game_overrides/stores.ts was deleted (per-game
  // overrides are Rust's).
  // 14 -> 13 at Phase 86 plan 86-17 (2026-11-23): storeSearch/stores.ts was deleted (the ITAD store
  // search and its two caches are Rust's).
  // 13 -> 11 at Phase 86 plan 86-24 (2026-11-23): crossover_index/stores.ts and wiki_game_info/stores.ts
  // were deleted (the wiki and CrossOver index slices are Rust's).
  // 11 -> 10 at Phase 87 plan 87-37 (2026-11-24): wine/manager/stores.ts was deleted (the wine manager and its
  // store are Rust's).
  // 10 -> 9 at Phase 94 plan 94-30 (2026-12-07): humble/stores.ts was deleted with src/backend/humble/; the surviving
  // `humbleConfigStore` factory now lives in stores/humbleConfigStore.ts, which the `stores/` prefix filter excludes.
  // 9 -> 8 at Phase 92.1 plan 92.1-16 (2026-12-14): gog/stores.ts was deleted with the GOG TypeScript; the surviving
  // `gogConfigStore` factory now lives in stores/gogConfigStore.ts, which the `stores/` prefix filter excludes.
  // 8 -> 7 at Phase 92.3 plan 92.3-20 (2026-12-17): legendary/stores.ts was deleted (its one store, `legendaryConfigStore`, is Rust's);
  // stores/gogConfigStore.ts and stores/humbleConfigStore.ts went too, which the `stores/` prefix filter never counted.
  // 7 -> 6 at Phase 93 plan 93-21 (2026-12-17): downloadmanager/stores.ts was deleted (the queue and its store are Rust's).
  // 6 -> 5 at Phase 98.1 plan 98.1-10 (2026-12-19): runsForMe/stores.ts was deleted (the "Runs for me" record is Rust's).
  // 5 -> 4 at Phase 98.2 plan 98.2-23 (2026-12-20): storeManagers/nile/stores.ts was deleted (the Amazon caches are Rust's).
  it('finds the 4 stores modules', () => {
    expect(STORES_MODULES).toHaveLength(4)
    for (const m of STORES_MODULES) {
      expect(existsSync(join(BACKEND, m))).toBe(true)
    }
  })

  it('no non-test file outside the stores modules and the stores factory value-imports one', () => {
    const allowed = new Set([...STORES_MODULES, 'stores/createStores.ts'])
    // `typeof import('...')` is a type position, not a value import, so the lookbehind skips it.
    const importRe =
      /^(import|export)\s+(type\s+)?[\s\S]*?\sfrom\s+['"]([^'"]+)['"]|(?<!typeof\s)(?:require|import)\(\s*['"]([^'"]+)['"]\s*\)/gm
    const offenders: string[] = []
    for (const file of nonTestSources) {
      if (allowed.has(rel(file))) continue
      for (const m of source(file).matchAll(importRe)) {
        if (m[2]) continue // import type / export type
        const spec = m[3] ?? m[4] ?? ''
        if (/(^|\/)stores$/.test(spec) || /key_value_stores$/.test(spec)) {
          offenders.push(`${rel(file)} -> ${spec}`)
        }
      }
    }
    expect(offenders).toEqual([])
  })

  it('the top-level-new scan catches one-line and prettier-wrapped statements, not factories', () => {
    expect(topLevelNewStatements('export const a = new Map()')).toHaveLength(1)
    expect(topLevelNewStatements('export const a =\n  new Map()')).toHaveLength(
      1
    )
    expect(
      topLevelNewStatements('const a = foo(\n  new Map()\n)')
    ).toHaveLength(1)
    expect(
      topLevelNewStatements(
        'export const make = () => {\n  return new Map()\n}'
      )
    ).toHaveLength(0)
    expect(
      topLevelNewStatements('function f() { return new Map() }')
    ).toHaveLength(0)
  })

  it('testUtils: only testServices.ts value-imports a stores module', () => {
    const files = walk(join(BACKEND, 'testUtils')).filter((f) =>
      /\.ts$/.test(f)
    )
    // Measured 53 testUtils .ts files at c0fbfa775; a floor of 3 passed on a nearly empty walk.
    assertAtOrAboveFloor('66.1 testUtils walk', files.length, 50)
    const importRe =
      /^(import|export)\s+(type\s+)?[\s\S]*?\sfrom\s+['"]([^'"]+)['"]|(?<!typeof\s)(?:require|import)\(\s*['"]([^'"]+)['"]\s*\)/gm
    const offenders: string[] = []
    for (const file of files) {
      if (rel(file) === 'testUtils/testServices.ts') continue
      for (const m of source(file).matchAll(importRe)) {
        if (m[2]) continue
        const spec = m[3] ?? m[4] ?? ''
        if (/(^|\/)stores$/.test(spec) || /key_value_stores$/.test(spec)) {
          offenders.push(`${rel(file)} -> ${spec}`)
        }
      }
    }
    expect(offenders).toEqual([])
    expect(source(join(BACKEND, 'testUtils/testServices.ts'))).not.toMatch(
      /\brequire\(/
    )
  })

  it('every stores module has no top-level new (storeManagers/index.ts is deleted, 98.4-08)', () => {
    const files = [...STORES_MODULES]
    // 16 -> 15 at Phase 86 plan 86-11 (2026-11-23): index.ts plus 14 stores modules now, after
    // game_overrides/stores.ts was deleted with the slice. The deletion is the only change.
    // 15 -> 14 at Phase 86 plan 86-17 (2026-11-23): index.ts plus 13 stores modules now, after
    // storeSearch/stores.ts was deleted with the slice.
    // 14 -> 12 at Phase 86 plan 86-24 (2026-11-23): index.ts plus 11 stores modules now, after
    // crossover_index/stores.ts and wiki_game_info/stores.ts were deleted with their slices.
    // 12 -> 11 at Phase 87 plan 87-37 (2026-11-24): index.ts plus 10 stores modules now, after
    // wine/manager/stores.ts was deleted with the wine manager slice.
    // 11 -> 10 at Phase 94 plan 94-30 (2026-12-07): index.ts plus 9 stores modules now, after humble/stores.ts was
    // deleted with the Humble services (the relocated stores/humbleConfigStore.ts is excluded by the `stores/` prefix).
    // 10 -> 9 at Phase 92.1 plan 92.1-16 (2026-12-14): index.ts plus 8 stores modules now, after gog/stores.ts was deleted with the GOG
    // TypeScript (the relocated stores/gogConfigStore.ts is excluded by the `stores/` prefix).
    // 9 -> 8 at Phase 92.3 plan 92.3-20 (2026-12-17): index.ts plus 7 stores modules now, after legendary/stores.ts was deleted.
    // 8 -> 7 at Phase 93 plan 93-21 (2026-12-17): index.ts plus 6 stores modules now, after downloadmanager/stores.ts was deleted.
    // 7 -> 6 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 6.
    // 6 -> 5 at 98.2-23 (2026-12-20): `storeManagers/nile/stores.ts` is deleted; measured 5.
    // 5 -> 4 at 98.4-08 (2026-12-21): `storeManagers/index.ts` (`createStoreManagers`) is deleted; measured 4.
    assertAtOrAboveFloor('66.1 stores modules', files.length, 4)
    const offenders: string[] = []
    for (const f of files) {
      const text = source(join(BACKEND, f))
      expect(text.length).toBeGreaterThan(0)
      offenders.push(...topLevelNewStatements(text).map((st) => `${f}: ${st}`))
    }
    expect(offenders).toEqual([])
  })
})

describe('66.1 end state: no direct child_process', () => {
  const registrations = nonTestSources.filter((f) =>
    /\/sidecar\/[^/]*Registration\.ts$/.test(posix(f))
  )

  it('finds the flow registrations', () => {
    // 24 -> 23 (Phase 87 Plan 36): `wineToolsFlowRegistration.ts` is deleted.
    // 23 -> 22 (Phase 87 Plan 53): `engineFlowRegistration.ts` is deleted.
    // 22 -> 21 (Phase 89 Plan 15): `steamPollEventRegistration.ts` is deleted.
    // 21 -> 20 (2026-12-04, Phase 90.1 Plan 26): `depotHostRegistration.ts` is deleted.
    // 20 -> 18 (2026-12-07, Phase 94 Plan 29): `humbleFlowRegistration.ts` and `humbleLoginFlowRegistration.ts` are
    // deleted (every Humble renderer channel is native); the measured count is 18.
    // 18 -> 17 (2026-12-09, Phase 91.1 Plan 22): `eosOverlayFlowRegistration.ts` is deleted (all eight EOS overlay channels are native).
    // 17 -> 16 (Phase 92.3 Plan 15): `runnerAuthFlowRegistration.ts` is deleted (its last five channels are native).
    // 16 -> 15 (Phase 93 Plan 17): `downloadQueueFlowRegistration.ts` is deleted (its five channels are native).
    // 15 -> 14 at Phase 98 plan 98-01 (2026-12-18): `clipboardFlowRegistration.ts` is deleted; measured 14.
    // 14 -> 13 at Phase 98 plan 98-05 (2026-12-18): registerDevEpicCookieSweepFlow's file is deleted; measured 13.
    // 13 -> 12 at Phase 98 plan 98-06 (2026-12-18): `dialogFlowRegistration.ts` is deleted (`openDialog` is native); measured 12.
    // 12 -> 11 at Phase 98 plan 98-07 (2026-12-18): `storeEmbedFlowRegistration.ts` is deleted (its ten channels are native); measured 11.
    // 11 -> 10 at Phase 98.1 plan 98.1-17 (2026-12-19): `settingsFlowRegistration.ts` is deleted (every settings channel is native); measured 10.
    // 10 -> 9 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 9.
    // 9 -> 8 at 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts` is deleted; measured 8.
    // 8 -> 7 at 98.2-17 (2026-12-20): `sidecar/steamFlowRegistration.ts` is deleted; measured 7.
    // 7 -> 6 at 98.2-22 (2026-12-20): `sidecar/installFlowRegistration.ts` is deleted; measured 6.
    // 6 -> 5 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted; measured 5.
    // 5 -> 4 at 98.3-03 (2026-12-21): `sidecar/steamAuthFlowRegistration.ts` is deleted; measured 4.
    // 4 -> 3 at 98.3-10 (2026-12-21): `sidecar/gameDetailsFlowRegistration.ts` is deleted; measured 3.
    // 3 -> 2 at 98.4-09 (2026-12-21): `sidecar/appShellFlowRegistration.ts` is deleted; measured 2.
    // 2 -> 0 at 98.4-10 (2026-12-21): `oauthLoginFlowRegistration.ts` and `loginSeamRegistration.ts` are deleted; measured 0. The sidecar
    // registers no renderer channel, and `assertAtOrAboveFloor` refuses a zero floor, so the scan asserts the family is empty instead.
    expect(registrations).toEqual([])
  })

  // 98.4-08 (2026-12-21): `launchrust/launcher.ts` is deleted, so the launcher is no longer in the list.
  it('runner front doors and every registration import no child_process', () => {
    const files = [join(BACKEND, 'spawnAsync.ts'), ...registrations]
    const offenders = files
      .filter((f) =>
        /(?:from|require\()\s*['"](?:node:)?child_process['"]/.test(source(f))
      )
      .map(rel)
    expect(offenders).toEqual([])
  })
})

describe('66.2 end state: one process runner', () => {
  // The ceilings module is CommonJS (a node script); there is no ESM form to import.
  // eslint-disable-next-line @typescript-eslint/no-require-imports
  const ceilings = require('../../../meta/backendDiCeilings.cjs') as {
    census: () => { childProcess: Record<string, number> }
    loadShards: () => {
      merged: { sanctioned: Record<string, { childProcess: number }> }
      failures: string[]
    }
  }

  it('only src/backend/process/runner.ts imports child_process', () => {
    expect(ceilings.census().childProcess).toEqual({
      'src/backend/process/runner.ts': 1
    })
  })

  it('the sanctioned list has exactly one child_process entry: the runner', () => {
    const { merged, failures } = ceilings.loadShards()
    expect(failures).toEqual([])
    const withCp = Object.entries(merged.sanctioned)
      .filter(([, e]) => e.childProcess > 0)
      .map(([p]) => p)
    expect(withCp).toEqual(['src/backend/process/runner.ts'])
  })

  it('the ESLint config rejects a child_process import in a backend production path', () => {
    const config = readFileSync(
      join(BACKEND, '..', '..', 'eslint.config.mjs'),
      'utf8'
    )
    const start = config.indexOf("files: ['src/backend/**/*.ts']")
    expect(start).toBeGreaterThan(-1)
    const block = config.slice(start, start + 1500)
    expect(block).toContain("name: 'child_process'")
    expect(block).toContain("name: 'node:child_process'")
    expect(block).toContain('...RESTRICTED_PATHS')
    expect(block).toContain("'src/backend/process/runner.ts'")
    expect(block).toMatch(/'no-restricted-imports': \[\s*'error'/)
  })
})

describe('66.3 end state: shim, config and process-wide owners at zero', () => {
  const importsPlatformShim = (
    text: string,
    opts?: { allowTypes?: boolean }
  ): boolean => {
    const code = stripSourceComments(text)
    return code.split('\n').some((line) => {
      if (opts?.allowTypes && /^\s*import\s+type\b/.test(line)) return false
      const m =
        /from\s*(['"])(backend\/platform|(?:\.\.?\/)+platform|\.\/platform)(\/index)?\1/.exec(
          line
        )
      return m !== null
    })
  }
  const callsStaticConfigGet = (text: string): boolean =>
    /\b(GlobalConfig|GameConfig)\.get\(/.test(stripSourceComments(text))

  const OWNED_66_3 = [
    'src/backend/platform/index.ts',
    'src/backend/config.ts',
    'src/backend/game_config.ts',
    'src/backend/online_monitor.ts',
    'src/backend/sidecar/processGuards.ts',
    'src/backend/storeManagers/steam/gameSessionState.ts',
    'src/backend/storeManagers/steam/state.ts',
    'src/backend/storeManagers/steam/bottle.ts'
  ] as const

  it('scans a full backend tree', () => {
    // 400 -> 383 at the merge of main into phase/95 (2026-12-11): the Phase 95-96.2 and 91.2 deletions together, measured.
    // 383 -> 380 by 96.3-15, which deleted four non-test sources (provisionBottle, setupDownloads, setupPayloadMemory,
    // bridgeBottleReap); the floor follows the deletion.
    // 380 -> 378 by 96.3-16, which deleted two non-test sources (bottledSteam, bottleProcessMonitor); 378 -> 377 by 96.3-17,
    // which deleted uninstallBottle.ts. 376 -> 350 by 97.3-09, which deleted exactly 26 non-test sources (the TS bridge launch head,
    // its direct-launch arm, their exclusive closure, the anonymous PICS client and gameEngineDialogs.ts); measured 376 before and 350 after.
    // 350 -> 343 by 97.3-13 (2026-12-15), which deleted exactly 7 non-test sources (bridgeSessionReactions.ts and its closure:
    // enginewine/state.ts, bottleLaunchSignals.ts, bridgeDirectLaunchOutcome.ts, bridgeLaunchNotices.ts, overlayAttachWatch.ts,
    // bridgeBottleSettle.ts); measured 350 before and 343 after.
    // 343 -> 313 by 97.3-14 (2026-12-15), which deleted exactly 30 non-test sources (the TS DRM mode, overlay and bridge runtime and
    // the files only they imported: gameDrmLaunch.ts, bridgeRuntime.ts, bridge/drm/* bar drmPaths.ts, bridge/overlay/*, bridgeConfig.ts,
    // containedWrite.ts, originalRestore.ts, shimOriginals.ts, steamProcesses.ts); measured 343 before and 313 after.
    // 313 -> 312 by 97.3-15 (drmPaths.ts deleted); measured 313 before and 312 after.
    // 312 -> 309 by 97.3-16 (engineSync.ts, selectionView.ts and offlineRefusal.ts deleted); measured 309.
    // 309 -> 307 by 92.3-18 (nile/games.ts, library.ts, user.ts, setup.ts and the other nile files deleted); measured 307.
    // 307 -> 298 by 92.3-19 (the six `signInProbe/` modules, `utils/boundedOutputCapture.ts`, `gogrust/auth.ts` and `humbleshortcuts/humbleSignIn.ts` deleted); measured 298.
    // 298 -> 290 by 92.3-20 (2026-12-17): the same 8 non-test backend files; measured 290.
    // 290 -> 281 at Phase 93 plan 93-21 (2026-12-17): the plan deleted nine production files (backend/downloadmanager/ downloadqueue.ts,
    // finishedList.ts, installStallWatchdog.ts, stores.ts and utils.ts, updateElement.ts moved, launchrust/knownFixes.ts and the three store flows.ts); measured 281.
    // 281 -> 277 at Phase 93 plan 93-22 (2026-12-17): the four progress listener modules are deleted; measured 277.
    // 277 -> 275 at Phase 98 plan 98-01 (2026-12-18): `clipboardFlowRegistration.ts` and `appshell/appManagement.ts` are deleted; measured 275.
    // 275 -> 273 at Phase 98 plan 98-05 (2026-12-18): see the 66.1 floor above; measured 273.
    // 273 -> 271 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts` and `utils/openDialog.ts` deleted; measured 271.
    // 271 -> 270 at Phase 98 plan 98-06 (2026-12-18): `dialog/displayAck.ts` deleted; measured 270.
    // 270 -> 268 at Phase 98 plan 98-07 (2026-12-18): see the 66.1 floor above; measured 268.
    // 268 -> 265 at Phase 98 plan 98-08 (2026-12-18): see the 66.1 floor above; measured 265.
    // 265 -> 264 at Phase 98 plan 98-09 (2026-12-18): see the 66.1 floor above; measured 264.
    // 264 -> 262 at Phase 98 plan 98-10 (2026-12-18): `gamedetails/overrides.ts` and `info/gameOverrides.ts` deleted (`getGameInfo` and `setGameMetadataOverride` are native `app-shell` channels); measured 262.
    // 262 -> 261 at Phase 98.1 plan 98.1-04 (2026-12-19): `settingsMirrorResync.ts` deleted (the boot's settings mirror resync is Rust's); measured 261.
    // 261 -> 260 at Phase 98.1 plan 98.1-05 (2026-12-19): `sidecar/gameSettingWrite.ts` deleted (`setSetting` writes through the Rust writer); measured 260.
    // 260 -> 259 at Phase 98.1 plan 98.1-06 (2026-12-19): `enginewine/wineDiscovery.ts` deleted; measured 259.
    // 259 -> 258 at Phase 98.1 plan 98.1-17 (2026-12-19): `sidecar/settingsFlowRegistration.ts` deleted (every settings channel is native); measured 258.
    // 258 -> 257 at Phase 98.1 plan 98.1-09 (2026-12-19): `appshell/language.ts` deleted (`changeLanguage` is a native `settings` send); measured 257.
    // 257 -> 253 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 253.
    // 253 -> 250 at 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts`, `utils/helperBinaries/index.ts` and `gogrust/presenceShims.ts` deleted (the four runner channels are native); measured 250.
    // 250 -> 246 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 246.
    // 246 -> 245 at 98.1-15 (2026-12-19): `sidecar/shortcutsResolvers.ts` is deleted; measured 245.
    // 98.2-01 (2026-12-19): 245 -> 244, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 244.
    // 98.2-04 (2026-12-19): 244 -> 243, `steam/bridge/directLaunchVerdictCore.ts` is deleted (the verdict view is Rust's); measured 243.
    // 98.2-11 (2026-12-19): lowered to the measured count after the TS uninstall files were deleted.
    // 98.2-13 (2026-12-19): 240 -> 238, as above (measured 238).
    // 98.2-16 (2026-12-20): 238 -> 236, `refreshShim.ts` and `humbleOwnership.ts` are deleted (measured 236).
    // 98.2-17 (2026-12-20): 236 -> 235, as above (measured 235).
    // 98.2-20 (2026-12-20): 235 -> 232, moveNative.ts, bridgeScan.ts and installReconcile.ts are deleted (measured 232).
    // 98.2-22 (2026-12-20): 232 -> 227, the TS update check, its registration module, `downloads/updateElement.ts`, the auto-update marker and the update-state mirror read are deleted (measured 227).
    // 227 -> 223 at 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their tests are deleted (measured 223).
    // 223 -> 222 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted; measured 222.
    // 98.3-07 (2026-12-21): 218 -> 217, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 217.
    // 98.3-08 (2026-12-21): 217 -> 216, `bridgeMaintenanceDriver.ts` is deleted (Verify is native); measured 216.
    // 98.3-10 (2026-12-21): 216 -> 208, the TS Stop surface and its recorder are deleted (measured 208).
    // 98.3-12 (2026-12-21): 208 -> 201, the TS 32-bit recovery is deleted with its tests; measured 201.
    // 98.3-13 (2026-12-21): 201 -> 189, the TS bridge install route is deleted with its tests; measured 189.
    // 98.3-14 (2026-12-21): 189 -> 184, the session shim's lease side is deleted; measured 184.
    // 98.3-16 (2026-12-21): 184 -> 177, `bridgeVerdict.ts`, `bridgeRoute.ts`, `acfState.ts`, `bridgeBottleLifecycle.ts` and `enginewine/bottles.ts` are deleted; measured 177.
    // 98.4-06 (2026-12-21): 177 -> 174, `quitHandler.ts`, `bridgeShims.ts` and `bridgeReplies.ts` are deleted; measured 174.
    // 98.4-08 (2026-12-21): 174 -> 173, `protocol.ts` is deleted; 173 -> 154, the TS store routers and their tail are deleted; measured 154.
    // 98.4-08 (2026-12-21): 154 -> 151, the router shim files and the files only they kept alive are deleted; measured 151.
    // 98.4-08 (2026-12-21): 151 -> 149, the two steamlaunch shim files are deleted; measured 149.
    // 98.4-08 (2026-12-21): 149 -> 147, `steam/titleSettings.ts` and `steam/metadataCapture.ts` are deleted; measured 147.
    // 98.4-09 (2026-12-21): 147 -> 143, see the 66.1 floor above; measured 143.
    // 98.4-10 (2026-12-21): 143 -> 138, see the 66.1 floor above; measured 138.
    // 138 -> 133 (98.4-11, 2026-12-21: as 66.1; measured 133)
    assertAtOrAboveFloor('66.3 nonTestSources', nonTestSources.length, 133)
  })

  it('importsPlatformShim fires on shim imports and not on comments or siblings', () => {
    expect(importsPlatformShim("import { app } from 'backend/platform'")).toBe(
      true
    )
    expect(importsPlatformShim("import { a } from '../platform'")).toBe(true)
    expect(
      importsPlatformShim("import { a } from '../../platform/index'")
    ).toBe(true)
    expect(importsPlatformShim("import { a } from './platform'")).toBe(true)
    expect(
      importsPlatformShim("import type { T } from 'backend/platform'", {
        allowTypes: true
      })
    ).toBe(false)
    expect(importsPlatformShim("// from 'backend/platform'")).toBe(false)
    expect(
      importsPlatformShim("import { a } from 'backend/platformCapture'")
    ).toBe(false)
  })

  it('callsStaticConfigGet fires on static config reads and not on comments or injected config', () => {
    expect(
      callsStaticConfigGet('const s = GlobalConfig.get().getSettings()')
    ).toBe(true)
    expect(callsStaticConfigGet('GameConfig.get(appName)')).toBe(true)
    expect(callsStaticConfigGet('deps.config.getSettings()')).toBe(false)
    expect(callsStaticConfigGet('// GlobalConfig.get()')).toBe(false)
    expect(callsStaticConfigGet('gameConfigs.get(appName)')).toBe(false)
  })

  it('OWNED_66_3 lists the 8 files 66.3 owns, all existing (but the deleted platform delegate) and none sanctioned', () => {
    // 66.3-17 deleted humble/humbleStores.ts outright (its holder had no remaining reader), so it
    // leaves the owned list: the file went away, it did not move.
    // Phase 86 plan 86-15 (2026-11-23): 28 -> 26. The SteamGridDB secret store and its sidecar
    // keyring owner moved to Rust and were deleted, so both leave the list with the files; the count
    // tracks the list this plan shrinks.
    // Phase 87 Plan 37 (D-06): 26 -> 24. tools/winetricksQueue.ts and tools/dxmt.ts were deleted with the TS tools tree.
    // Phase 87 Plan 56c (D-06): 24 -> 23. engine/engineState.ts was deleted with the engine directory.
    // Phase 90 Plan 17: 23 -> 20. storeManagers/steam/user.ts, userSignInState.ts and anonymousClient.ts were deleted (the
    // session and the sign-in are Rust's; the shim holds the leases and the PICS source is session/anonPics.ts).
    // Phase 90 Plan 18: 20 -> 19. storeManagers/steam/authTrigger.ts was deleted (the gate and the grant are Rust's;
    // the slot is session/authTriggerShim.ts, which holds no state).
    // Phase 94 Plan 30: 19 -> 14. humble/classify.ts, library.ts, secretStore.ts, syncFence.ts and user.ts were deleted
    // with src/backend/humble/ (the Humble library, session and secret are Rust's); loginWindowSeam.ts stays (92.2).
    // Phase 95 Plan 14: 14 -> 13. bridge/shimCoverage.ts was deleted (the coverage tables are gamelib-steambridge's).
    // Phase 96 Plan 21: 13 -> 12. bridge/helperRegistry.ts was deleted (the helper registry is gamelib-steambridge's).
    // Phase 92.3 Plan 19: 12 -> 9. The three `signInProbe/` modules were deleted (the Rust sign-in owner holds the pass, the outcomes and the epochs).
    // Phase 98.4 Plan 10: 9 -> 8. login/loginWindowSeam.ts was deleted with the OAuth capture and the login seam.
    expect(OWNED_66_3).toHaveLength(8)
    const root = join(BACKEND, '..', '..')
    const sanctioned = [
      'src/backend/logger/index.ts',
      'src/backend/sidecar/bootstrap.ts',
      'src/backend/process/runner.ts'
    ]
    for (const p of OWNED_66_3) {
      // 66.3-18 deleted the platform delegate: it is on the owned list as the one file that must
      // no longer exist.
      expect(existsSync(join(root, p))).toBe(
        p !== 'src/backend/platform/index.ts'
      )
      expect(sanctioned).not.toContain(p)
    }
  })
  // The ceilings module is CommonJS (a node script); there is no ESM form to import.
  // eslint-disable-next-line @typescript-eslint/no-require-imports
  const ceilings = require('../../../meta/backendDiCeilings.cjs') as {
    census: () => { moduleState: Record<string, number> }
    containerCallResidual: () => string[]
    loadShards: () => {
      merged: {
        sanctioned: Record<string, { kind: string; childProcess: number }>
      }
      failures: string[]
    }
    SANCTIONED_PATHS: Record<string, string[]>
  }
  const root = join(BACKEND, '..', '..')
  const SRC = join(root, 'src')

  // One census walk for the whole block (it reads every backend file).
  let censusState: Record<string, number> | undefined
  const moduleStateOf = (): Record<string, number> =>
    (censusState ??= ceilings.census().moduleState)

  it.each(OWNED_66_3)('%s has no module state', (file) => {
    expect(moduleStateOf()[file]).toBeUndefined()
    if (file === 'src/backend/platform/index.ts') {
      expect(existsSync(join(root, file))).toBe(false)
    }
  })

  // 66.4-19 (D-66.4-01): the five once-only latches, converted (not sanctioned). Phase 94 Plan 22 deleted
  // `sidecar/shortcutsFlowRegistration.ts` (D-27, SC4), one of the five.
  it.each([
    'src/backend/sidecar/devEpicCookieSweepRegistration.ts',
    'src/backend/sidecar/storeWriteHandlers.ts'
  ])('%s has no module state', (file) => {
    expect(moduleStateOf()[file]).toBeUndefined()
  })

  it('src/backend/platform does not exist', () => {
    expect(existsSync(join(BACKEND, 'platform'))).toBe(false)
  })

  const srcFiles = walk(SRC).filter(
    (f) => /\.(ts|tsx|js|cjs)$/.test(f) && !f.endsWith('.d.ts')
  )

  it('no non-test file under src imports backend/platform', () => {
    // The walk covers every source file of the repo's TypeScript tree (backend, common, preload
    // and frontend), so a type import from the retired facade is caught as well.
    assertAtOrAboveFloor('66.3 src walk', srcFiles.length, 1500)
    const offenders = srcFiles
      .filter((f) => !isTestInfra(f) && !/\/__tests__\//.test(posix(f)))
      .filter((f) => importsPlatformShim(readFileSync(f, 'utf-8')))
      .map((f) => relative(SRC, f))
    expect(offenders).toEqual([])
  })

  it('no non-test backend file calls GlobalConfig.get( or GameConfig.get(', () => {
    const offenders = nonTestSources
      .filter((f) => callsStaticConfigGet(readFileSync(f, 'utf-8')))
      .map(rel)
    expect(offenders).toEqual([])
  })

  it('the only sanctioned shard entry is the runner (module state is the 66.4 census test)', () => {
    const { merged, failures } = ceilings.loadShards()
    expect(failures).toEqual([])
    expect(Object.keys(merged.sanctioned)).toEqual([
      'src/backend/process/runner.ts'
    ])
  })

  it('no sanctioned entry has kind rust-overlap and its allowed path list is empty (D-14)', () => {
    const { merged } = ceilings.loadShards()
    expect(
      Object.values(merged.sanctioned).filter((e) => e.kind === 'rust-overlap')
    ).toEqual([])
    expect(ceilings.SANCTIONED_PATHS['rust-overlap']).toEqual([])
  })

  it('containerCallResidual() names no OWNED_66_3 file and no platform entry', () => {
    const residual = ceilings.containerCallResidual()
    expect(residual).toEqual([])
    for (const entry of residual) {
      expect(OWNED_66_3.some((f) => entry.startsWith(f + ':'))).toBe(false)
      expect(entry).not.toContain('/platform/')
    }
  })

  // 66.4-20 (D-66.4-04 / D-66.4-05): the import-bound path sources are deleted, and nothing under
  // src or meta imports them (a comment naming one is history, not an importer).
  it.each([
    'src/backend/constants/paths.ts',
    'src/backend/sidecar/pathShim.ts',
    'src/backend/storeManagers/steam/bottleDirs.ts',
    'src/backend/testUtils/pathShimPaths.ts'
  ])('%s is deleted', (file) => {
    expect(existsSync(join(root, file))).toBe(false)
  })

  it('no file under src or meta imports, requires or mocks backend/constants/paths, sidecar/pathShim or steam/bottleDirs', () => {
    const files = [
      ...srcFiles,
      ...walk(join(root, 'meta')).filter((f) => /\.(ts|tsx|js|cjs)$/.test(f))
    ]
      // These name the specifiers as DATA: this gate, testContainment's cross-project specifier
      // list and its self-test, and a module-hygiene text assertion.
      .filter(
        (f) =>
          f !== __filename &&
          !/sidecar\/__tests__\/testContainment\.test\.ts$/.test(posix(f)) &&
          !/drm\/__tests__\/steamclientLayerInstall\.test\.ts$/.test(posix(f))
      )
    const SPECIFIER =
      /['"][^'"]*(constants\/paths|sidecar\/pathShim|\.\/pathShim|\.\.\/pathShim|steam\/bottleDirs|\.\/bottleDirs|pathShimPaths)['"]/
    const offenders = files
      .filter((f) =>
        SPECIFIER.test(stripSourceComments(readFileSync(f, 'utf-8')))
      )
      .map((f) => relative(root, f))
    expect(offenders).toEqual([])
  })

  // A class member that is `static get(`, or a static field that is not readonly: the two shapes a
  // static config accessor and its cache take. Methods (`static create(`) and readonly constants
  // are not state and do not match.
  const STATIC_GETTER = /\bstatic\s+(async\s+)?get\s*\(/
  const STATIC_MUTABLE_FIELD =
    /^\s*(public\s+|protected\s+|private\s+)?static\s+(?!readonly\b)(?!async\b)(?!get\b)(?!set\b)[A-Za-z_$][\w$]*\s*[?!]?\s*[:=;]/m
  const hasStaticConfigMember = (text: string): boolean => {
    const code = stripSourceComments(text)
    return STATIC_GETTER.test(code) || STATIC_MUTABLE_FIELD.test(code)
  }

  it('hasStaticConfigMember fires on a static getter and a static mutable field, and not on a method, a readonly constant or a comment', () => {
    expect(hasStaticConfigMember('class A { static get() {} }')).toBe(true)
    expect(
      hasStaticConfigMember(
        'class A {\n  protected static globalInstance: GlobalConfig\n}'
      )
    ).toBe(true)
    expect(
      hasStaticConfigMember('class A {\n  static instances = new Map()\n}')
    ).toBe(true)
    expect(
      hasStaticConfigMember('class A {\n  private static x?: number;\n}')
    ).toBe(true)
    expect(
      hasStaticConfigMember('class A {\n  static readonly DEFAULTS = {}\n}')
    ).toBe(false)
    expect(
      hasStaticConfigMember('class A {\n  static create(): X { return 1 }\n}')
    ).toBe(false)
    expect(
      hasStaticConfigMember(
        '// static get() {}\n/* static x = 1 */\nconst a = 1'
      )
    ).toBe(false)
  })

  it('config.ts and game_config.ts have no static get and no static mutable field', () => {
    for (const f of ['config.ts', 'game_config.ts']) {
      const text = readFileSync(join(BACKEND, f), 'utf-8')
      expect(text.length).toBeGreaterThan(0)
      expect(hasStaticConfigMember(text)).toBe(false)
    }
  })

  // The tokens the interim 66.3 scaffolding used. Raw text, not comment-stripped: a comment that
  // names one is just as stale as code that uses it.
  const INTERIM_TOKENS = [
    'interimIpc',
    'bindHostServices',
    'shim-bind',
    'adoptGlobalConfig',
    '@66.3-compat'
  ] as const
  const containsInterimToken = (text: string): string[] =>
    INTERIM_TOKENS.filter((token) => text.includes(token))

  it.each(INTERIM_TOKENS)(
    'the interim-scaffolding detector fires on %s and not on clean source',
    (token) => {
      expect(containsInterimToken(`const x = ${token}()`)).toEqual([token])
      expect(containsInterimToken('const x = createIpcRegistry()')).toEqual([])
    }
  )

  it('no 66.3 interim scaffolding remains under src', () => {
    const self = join(BACKEND, '__tests__', 'diPhaseGates.test.ts')
    const scanned = srcFiles.filter((f) => f !== self)
    // A walk that saw only a handful of files would pass vacuously.
    assertAtOrAboveFloor('66.3 interim scaffolding scan', scanned.length, 400)
    const offenders = scanned
      .map(
        (f) =>
          [
            relative(SRC, f),
            containsInterimToken(readFileSync(f, 'utf-8'))
          ] as const
      )
      .filter(([, tokens]) => tokens.length > 0)
    expect(offenders).toEqual([])
  })
})

// 66.4 end state (plan 21): the long tail is at zero, the census is a jest test, the path shim is gone.
describe('66.4 end state: long tail at zero, census is a test, path shim gone', () => {
  // Every file the 66.4 conversion plans took off the census and that still exists (the 85 shard
  // entries at the start of 66.4, less the modules deleted outright).
  const OWNED_66_4 = [
    'src/backend/backend_events.ts',
    'src/backend/dialog/dialog.ts',
    'src/backend/dialog/displayAck.ts',
    'src/backend/gamedetails/overrides.ts',
    'src/backend/runsForMe/index.ts',
    'src/backend/sidecar/devEpicCookieSweepRegistration.ts',
    'src/backend/sidecar/enrichmentFlowRegistration.ts',
    'src/backend/sidecar/ipcValidation.ts',
    'src/backend/sidecar/outboundHttpRegistry.ts',
    'src/backend/sidecar/sidecarRpc.ts',
    'src/backend/sidecar/storeWriteHandlers.ts',
    'src/backend/store/storeEmbedSeam.ts',
    'src/backend/storeManagers/steam/bridge/allowlist.ts',
    'src/backend/storeManagers/steam/bridgeBottle.ts',
    'src/backend/storeManagers/steam/gameLaunchOverlay.ts',
    'src/backend/storeManagers/steam/library/uninstallPolling.ts',
    'src/backend/storeManagers/steam/platformCapture.ts',
    'src/backend/storeManagers/steam/tokenStore.ts',
    'src/backend/storeManagers/steam/userTypes.ts',
    'src/backend/utils.ts',
    'src/backend/utils/aborthandler/aborthandler.ts'
  ] as const
  // eslint-disable-next-line @typescript-eslint/no-require-imports
  const ceilings = require('../../../meta/backendDiCeilings.cjs') as {
    census: () => { moduleState: Record<string, number> }
  }
  const root = join(BACKEND, '..', '..')
  let censusMemo: Record<string, number> | undefined
  const moduleStateNow = (): Record<string, number> =>
    (censusMemo ??= ceilings.census().moduleState)

  /** True when text imports, requires, re-exports or mocks constants/paths or sidecar/pathShim. */
  const importsPathModules = (text: string): boolean =>
    /(?:from\s+|import\s*\(\s*|require\s*\(\s*|import\s+|jest\.\w+\s*\(\s*)['"][^'"]*(?:constants\/paths|sidecar\/pathShim|\.\/pathShim|\.\.\/pathShim)['"]/.test(
      stripSourceComments(text)
    )

  it('importsPathModules fires on import/require forms and not on comments or siblings', () => {
    expect(
      importsPathModules("import { a } from 'backend/constants/paths'")
    ).toBe(true)
    expect(importsPathModules("import { a } from './pathShim'")).toBe(true)
    expect(importsPathModules("const a = require('../sidecar/pathShim')")).toBe(
      true
    )
    expect(importsPathModules("await import('backend/constants/paths')")).toBe(
      true
    )
    expect(importsPathModules("jest.mock('backend/constants/paths')")).toBe(
      true
    )
    expect(
      importsPathModules("// import { a } from 'backend/constants/paths'")
    ).toBe(false)
    expect(
      importsPathModules("import { a } from 'backend/constants/pathsExtra'")
    ).toBe(false)
    expect(importsPathModules("import { a } from './pathShimmer'")).toBe(false)
    expect(
      importsPathModules("import { a } from 'backend/constants/other'")
    ).toBe(false)
  })

  it('the owned list is a full scan (floor)', () => {
    // Phase 82 Plan 10 deleted gog/e2eMock.ts (D-19), so the list is 79 entries and the floor moves 80 -> 79
    // with the deliberate deletion; the floor stays equal to the list length, so a parse miss still turns it red.
    // Phase 82 Plan 15 deleted legendary/e2eMock.ts and nile/e2eMock.ts (D-19): 79 -> 77.
    // Quick 261121-pwt deleted sidecar/fileStore.ts (the Phase 82 criterion 5 file-store clause): 77 -> 76.
    // Phase 85 Plan 24 deleted storeMigrations/index.ts, storeVersioning/engine.ts and
    // storeVersioning/readOnlyStores.ts (D-03, SC5): 76 -> 73.
    // Phase 86 Plan 05 deleted images_cache.ts (D-22, a deliberate deletion, not a lowered floor): 73 -> 72.
    // Phase 86 Plan 17 deleted storeSearch/itad.ts with the TS store-search slice (D-13): 72 -> 71.
    // Phase 86 Plan 24 deleted crossover_index/fetcher.ts, crossover_index/index.ts and
    // wiki_game_info/howlongtobeat/utils.ts with the TS wiki and CrossOver slices (D-13): 71 -> 68.
    // Phase 87 Plan 36 deleted sidecar/wineToolsFlowRegistration.ts with the wine tools cluster (D-06, D-23): 68 -> 67.
    // Phase 87 Plan 37 deleted tools/index.ts and tools/winetricksEnvironment.ts with the TS tools tree (D-06): 67 -> 65.
    // Phase 87 Plan 43 deleted engine/bottlePrimitives.ts and engine/engineSwitch.ts with the TS bottle switch (D-06): 65 -> 63.
    // Phase 87 Plan 56 deleted engine/launchDeadline.ts and engine/launchEngine.ts with the TS launch step (D-06): 63 -> 61.
    // Phase 87 Plan 56c deleted engine/bottleLedger.ts, crossoverLocation.ts, engineNoticeStore.ts, engineRegistry.ts, fallbackEngine.ts,
    // launchSettings.ts and perGameBottle.ts with the engine directory (D-06): 61 -> 54.
    // Phase 88 Plan 16 deleted knownFixOverlayInstall.ts and knownFixesFetcher.ts with the TS known-fix slice (D-18, D-25): 54 -> 52.
    // Phase 94 Plan 22 deleted sidecar/shortcutsFlowRegistration.ts with the shortcuts registration (D-27, SC4): 54 -> 53.
    // Both, after the 88/94 merge: 54 - 2 - 1 = 51.
    // Phase 88.1 Plan 18 deleted utils/systeminfo/gpu/pci_ids.ts and utils/systeminfo/index.ts with the TS system-information tree (D-25): 51 -> 49.
    // Phase 88.3 Plan 18 deleted launchSingleFlight.ts with the TS launch single-flight table (D-04, D-18, SC4): 49 -> 48.
    // Phase 88.3 Plan 20 deleted utils/wineWindowRaise.ts with the TS window raiser (D-18, SC4): 48 -> 47.
    // Phase 90.1 Plan 26 (2026-12-04) deleted depot/appinfoOrder.ts, depot/sharedRedist.ts and depotRust/jobRegistry.ts
    // with depot/ and depotRust/ (D-08, SC4): 47 -> 44. The same plan deleted depotDecodeErrors.ts and depotErrors.ts by
    // name (D-08, SC4): 44 -> 42.
    // Phase 95 Plan 15 deleted bridge/interfaceVersions.ts with the TS interface-version module (SC4): 42 -> 41.
    // Phase 95.1 Plan 19 dropped the shared-redist runner path (deleted by 95.1-18 with the TS shared-redist runner, SC4): 41 -> 40.
    // Phase 91.2 Plan 14 (292424bafc) deleted sidecar/installedJsonWatcher.ts and storeManagers/legendary/library.ts with
    // the Epic TypeScript (D-42); 91.2-29 took their entries out of the list: 42 -> 40.
    // Both after the merge of main into phase/95 (2026-12-11): 42 - 2 - 2 = 38.
    // Phase 96.3 Plan 16 deleted storeManagers/steam/bottleProcessMonitor.ts and bottledSteam.ts with the bottled launch
    // and monitor TypeScript (SC4), and took their entries out of the list: 38 -> 36.
    // Phase 92.1 Plan 16 deleted storeManagers/gog/{library,presence,resumeProgress,user}.ts with the GOG TypeScript (D-19): 40 -> 36.
    // Phase 97.3 Plan 14 deleted gameDrmLaunch.ts, bridge/drm/runnerClone.ts, bridge/drm/runnerEntitlements.ts, bridge/overlay/overlayLaunch.ts
    // and bridge/overlay/overlayRunnerClone.ts (SC4) and took their entries out of the list: 32 -> 27.
    // Phase 92.3 Plan 15 deleted sidecar/runnerAuthFlowRegistration.ts and took its entry out of the list: 27 -> 26.
    // Phase 92.3 Plan 20 (2026-12-17) took `storeManagers/nile/user.ts` out of the list (deleted in 92.3-18): 26 -> 25.
    // 98.3-12 (2026-12-21): 25 -> 24, the TS 32-bit recovery is deleted with its tests; measured 24.
    // 98.3-16 (2026-12-21): 24 -> 23, bridge/bridgeRoute.ts is deleted (no production importer); measured 23.
    // 98.4-08 (2026-12-21): 23 -> 22, `protocol.ts` is deleted; measured 22.
    // 98.4-09 (2026-12-21): 22 -> 21, `sidecar/appShellFlowRegistration.ts` is deleted; measured 21.
    assertAtOrAboveFloor('66.4 owned list', OWNED_66_4.length, 21)
  })

  it.each(OWNED_66_4)('%s is absent from the census', (file) => {
    expect(moduleStateNow()[file]).toBeUndefined()
  })

  it('pathShim.ts and constants/paths.ts are gone and imported nowhere under src', () => {
    expect(existsSync(join(root, 'src/backend/sidecar/pathShim.ts'))).toBe(
      false
    )
    expect(existsSync(join(root, 'src/backend/constants/paths.ts'))).toBe(false)
    const files = walk(join(root, 'src')).filter((f) =>
      /\.(ts|tsx|js|cjs)$/.test(f)
    )
    assertAtOrAboveFloor('66.4 src walk', files.length, 1500)
    const offenders = files
      .filter(
        (f) =>
          f !== __filename &&
          !/testContainment\.test\.ts$/.test(f) &&
          !/steamclientLayerInstall\.test\.ts$/.test(f)
      )
      .filter((f) => importsPathModules(readFileSync(f, 'utf-8')))
      .map((f) => relative(root, f))
    expect(offenders).toEqual([])
  })

  it('the ceilings script has no moduleState section and no shard carries the key', () => {
    const cjs = join(root, 'meta/backendDiCeilings.cjs')
    const sections = /const SECTIONS = \[([^\]]*)\]/.exec(
      readFileSync(cjs, 'utf-8')
    )
    expect(sections?.[1]).toBeDefined()
    expect(sections?.[1]).not.toContain('moduleState')
    const dir = join(root, 'meta/backendDiCeilings')
    const shards = readdirSync(dir).filter((f) => f.endsWith('.json'))
    assertAtOrAboveFloor('66.4 ceilings shards', shards.length, 1)
    for (const name of shards)
      expect(
        Object.keys(JSON.parse(readFileSync(join(dir, name), 'utf-8')))
      ).not.toContain('moduleState')
  })

  it('has no app-folder boot step (98.4-11, D-09: dropped, no users and no legacy folder to move)', () => {
    const match = /export const BOOT_STEP_NAMES = \[([\s\S]*?)\] as const/.exec(
      readFileSync(join(BACKEND, 'sidecar/bootstrap.ts'), 'utf-8')
    )
    const names = [...(match?.[1] ?? '').matchAll(/'([^']+)'/g)].map(
      (m) => m[1]
    )
    expect(names).not.toContain('app-folder')
    expect(names[0]).toBe('outbound-http-tracking')
  })
})
