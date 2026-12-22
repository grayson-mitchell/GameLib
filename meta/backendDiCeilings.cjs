'use strict'
/**
 * Phase 66 (66-02, D-06/D-13/D-14/D-16): shrink-only ratchet for backend
 * module-level state, child_process imports and jest.mock calls.
 *
 * 66.4 (D-66.4-02): the moduleState ceiling is gone. Zero module state is a jest test,
 * src/backend/__tests__/moduleStateCensus.test.ts, which uses census().moduleState and
 * listModuleStateSites() below and carries the sanctioned list as a literal. A shard that
 * still has a moduleState key fails loadShards. The text below describes the counter.
 *
 * Three exact per-file counts, taken with the TypeScript compiler API
 * (`ts.createSourceFile`, no type-check, no program):
 *   - moduleState: non-test src/backend files. Each top-level let/var name
 *     (destructuring per name, `export let` included), and each top-level
 *     const bound to `new X` (X not in IMMUTABLE_NEW) or to an object/array
 *     literal that the same file later mutates. Rewriting `let m` as
 *     `const m = new Map()` therefore does not lower the count (D-06). Each
 *     non-readonly `static` class field counts too (C-WR-2): a static holder
 *     is module-level state wearing a class.
 *   - childProcess (66.2 D-16: the ceiling is deleted and shards may not carry
 *     the section; the counter is the gate, so any site outside the sanctioned
 *     process/runner.ts is a new violation): non-test src/backend files. Each import/export-from,
 *     require() call and dynamic import() of child_process / node:child_process
 *     (type-only imports do not count).
 *   - jestMock: every .ts/.tsx under src/. Each jest.mock/doMock/setMock/unstable_mockModule call
 *     (and calls of names destructured from jest);
 *     comments never count.
 *
 * 66.3 COMPLETE (C-WR-2): when static fields joined the census the baseline ROSE by 17
 * (234 -> 251); that was the ratchet recording existing state, not new growth. Phase 66.3
 * replaced every static holder it owned with an injected slice (SteamUser, bottle, the
 * humble/dxmt store binders, humble/user.ts activeWatch, GlobalConfig.globalInstance,
 * GameConfig.instances) and deleted the `backend/platform` delegate. What remains in the
 * moduleState section was the long tail owned by Phase 66.4; it reached zero and the three
 * sanctioned sites (logger x2, sidecar/bootstrap x1) live in the census test's literal list.
 *
 * Known residual, documented not hidden: `const reg = createRegistry()` (a
 * call returning a container) is NOT counted syntactically. A fixture test
 * pins that; the 66.3 zero flip and code review cover it. `containerCallResidual()`
 * is that pin: it lists every top-level `const x = create*()/make*()/build*()` or
 * `*Registry/*Cache/*Queue/*Emitter/*Map/*Set()` call in non-test src/backend. It never
 * feeds census() counts. It was empty at the 66.3 end state.
 *
 * Baselines live in sharded files meta/backendDiCeilings/*.json (any name),
 * so parallel plans each own a shard. A path may appear in only one shard per
 * section. Shard format (every section optional, keys are repo-root-relative
 * POSIX paths):
 *   { "jestMock": {p: n},
 *     "sanctioned": { p: { kind, childProcess, reason,
 *                          deletedBy? } } }
 * Sanctioned `kind` is runner | logger-sink | boot-entry | rust-overlap
 * (D-13). rust-overlap needs `deletedBy: "Phase N"` (D-14). A sanctioned entry
 * is an EXACT pair of counts, not an exemption: growth and shrink both fail
 * (65 CR-01 was an allowlist that exempted a file at any size).
 *
 * Contract (D-16): a file above its entry fails (grew); below fails (shrank:
 * lower it in this commit); an entry for a vanished file fails (stale); a zero
 * entry fails; a nonzero file in no shard fails (new violation). There is NO
 * update flag: numbers move by hand in the commit that removes the sites.
 * File-count floors make "scanned nothing" fail rather than pass.
 *
 * `--shard <name>` restricts evaluation to the paths listed in
 * meta/backendDiCeilings/<name>.json (floors still enforced) so a parallel
 * plan can verify only what it owns; the unrestricted run is the wave-end gate.
 */
const fs = require('node:fs')
const path = require('node:path')
const ts = require('typescript')

const REPO_ROOT = path.join(__dirname, '..')
const DEFAULT_BASELINE_DIR = path.join(__dirname, 'backendDiCeilings')
// Tests are colocated, so __tests__/__mocks__/node_modules are skipped at any depth.
// testUtils is skipped ONLY at src/backend/testUtils (IN-02): a production directory that
// happens to be named testUtils elsewhere must still be scanned. The skip covers moduleState
// only: production value-imports testUtils/fakeHomeProfile, so testUtils ships, and its
// non-test files still count toward childProcess (66.2 WR-02).
const SKIP_DIRS = new Set(['__tests__', '__mocks__', 'node_modules'])
const SKIP_PATHS = ['src/backend/testUtils']
// Floors: about 90% of the files measured on 2026-11-10 (494 scanned non-test backend
// files; 1,961 .ts/.tsx files under src/), so a half-scanned tree fails (T-66.2-05).
// 445 -> 407 at Phase 90.1 plan 90.1-26 (2026-12-04): the plan deleted exactly 38 non-test backend files this walk reads
// (depot/, depotRust/, depotHostRegistration.ts and 16 named install/update/uninstall files), leaving 437. The floor
// tracks the tree that plan shrank; it is not lowered to turn a run green.
// 407 -> 402 at Phase 96 plan 96-24 (2026-12-10): the plan deleted exactly 5 non-test backend files this walk reads
// (bridge/otherSessionPlaying.ts, bridge/steamOfflineMode.ts, bridge/steamApiPin.ts, bridgeWaitNotice.ts, playHere.ts),
// leaving 402.
// 402 -> 401 at Phase 96.1 plan 96.1-09 (2026-12-10): the plan deleted exactly 1 non-test backend file this walk reads
// (steam/engine/fallbackBottleCall.ts, the cancellable fallback creation the TS bridge provision used), leaving 401.
// 407 -> 406 at Phase 91.2 plan 91.2-14 (2026-12-10): the Epic TypeScript deletion (about 20 non-test files under storeManagers/legendary and sidecar) left the walk reading 406; the floor tracks the tree that plan shrank.
// -> 383 at the merge of main into phase/95 (2026-12-11): both sides' deletions apply. Measured on the merged tree: the
// census walk reads 384 and the 66.1/66.3 nonTestSources walk 383 (91.2-14 deleted more than the 1 its note above
// counts). The floor tracks the tree the deletions shrank; it is not lowered to turn a run green.
// 383 -> 378 at Phase 96.3 (2026-12-12): plans 96.3-15/16/17 deleted 7 non-test backend files (the bottled-Steam
// TypeScript Rust replaced); measured, the census walk reads 378.
// 378 -> 377 at the merge of main into phase/95 (2026-12-15): main's Phase 92.1 GOG TypeScript deletion applies too; measured, the census walk reads 377.
// 377 -> 351 and 1765 -> 1704 at Phase 97.3 plan 97.3-09 (2026-12-15): the plan deleted exactly 26 non-test backend files this walk
// reads and 61 files under src/ in all (the TS bridge launch head, its direct-launch arm, their exclusive closure, the anonymous
// PICS client and the recorders and rigs that drove them); measured, the census walk reads 351 and the src walk 2147 (2208
// before). The floors track the tree the plan shrank; they are not lowered to turn a run green.
// 351 -> 344 at Phase 97.3 plan 97.3-13 (2026-12-15): the plan deleted exactly 7 non-test backend files this walk reads
// (bridgeSessionReactions.ts and its closure); measured, the census walk reads 344. The floor tracks the tree the plan shrank.
// 344 -> 314 and 1704 -> 1637 at Phase 97.3 plan 97.3-14 (2026-12-15): the plan deleted exactly 30 non-test backend files this walk
// reads (the TS DRM mode, overlay, bridge runtime and the files only they imported) and 68 ts files under src/ in all, tests, rigs and
// recorders included, and added 1 test (bottleGameSettingsOverlayOverride.test.ts); measured, the census walk reads 314 and the src
// walk 2066. The floors track the tree the plan shrank; they are not lowered to turn a run green.
// 314 -> 313 at 97.3-15 (2026-12-15): drmPaths.ts deleted (its one export moved to meta/); measured, the census walk reads 313.
// 313 -> 310 at 97.3-16 (2026-12-15): engineSync.ts, selectionView.ts and offlineRefusal.ts are deleted; measured, the census walk reads 310.
// 310 -> 291 at 92.3-20 (2026-12-17): 92.3-18 and 92.3-19 never lowered this floor (they lowered the moduleStateCensus floor, which reads the same
// walk: 310 -> 308 -> 299), and 92.3-20 deleted 8 more non-test backend files (stores/gogConfigStore.ts, humbleConfigStore.ts,
// storeManagers/legendary/stores.ts, launchAdapters.ts, knownFixLaunchReply.ts, launchrust/builders.ts, launchrust/prepare.ts,
// info/recentGames.ts); 299 - 8 = 291, measured, and equal to the moduleStateCensus floor.
// 291 -> 282 at Phase 93 plan 93-21 (2026-12-17): the plan deleted six production backend files (five of backend/downloadmanager/ and
// launchrust/knownFixes.ts); measured, and equal to the moduleStateCensus floor.
// 282 -> 278 at Phase 93 plan 93-22 (2026-12-17): the plan deleted the four progress listener modules; measured 278.
// 278 -> 276 at Phase 98 plan 98-01 (2026-12-18): clipboardFlowRegistration.ts and appshell/appManagement.ts deleted; measured 276.
// 276 -> 274 at Phase 98 plan 98-05 (2026-12-18): `sidecar/devEpicCookieSweepRegistration.ts` and `constants/urls.ts` deleted; measured 274.
// 274 -> 272 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts` and `utils/openDialog.ts` deleted (`openDialog` is a native `app-shell` channel); measured 272.
// 272 -> 271 at Phase 98 plan 98-06 (2026-12-18): `dialog/displayAck.ts` deleted; measured 271.
// 271 -> 269 at Phase 98 plan 98-07 (2026-12-18): `sidecar/storeEmbedFlowRegistration.ts` and `store/storeEmbedSeam.ts` deleted (the ten store-embed channels are native `app-shell` channels); measured 269.
// 269 -> 266 at Phase 98 plan 98-08 (2026-12-18): `utils/filesystem/{index,unix,windows}.ts` deleted (`checkDiskSpace` is a native `app-shell` invoke); measured 266.
// 266 -> 265 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 265.
// 265 -> 263 at Phase 98 plan 98-10 (2026-12-18): `gamedetails/overrides.ts` and `info/gameOverrides.ts` deleted (`getGameInfo` and `setGameMetadataOverride` are native `app-shell` channels); measured 263.
// 263 -> 262 at Phase 98.1 plan 98.1-04 (2026-12-19): `settingsMirrorResync.ts` deleted (the boot's settings mirror resync is Rust's); measured 262.
// 262 -> 261 at Phase 98.1 plan 98.1-05 (2026-12-19): `sidecar/gameSettingWrite.ts` deleted (`setSetting` writes through the Rust
// writer); measured 261.
// 261 -> 260 at Phase 98.1 plan 98.1-06 (2026-12-19): `enginewine/wineDiscovery.ts` deleted (its one caller, `getAlternativeWine` in
// `config.ts`, is gone); measured 260.
// 260 -> 259 at Phase 98.1 plan 98.1-17 (2026-12-19): `sidecar/settingsFlowRegistration.ts` deleted (every settings channel is native); measured 259.
// 259 -> 254 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts` and
// `sidecar/enrichmentFlowRegistration.ts` deleted (the three compatibility-mark channels are native), and 98.1-09's
// `appshell/language.ts`, which left the walk reading 258 without the floor moving; measured 254.
// 254 -> 251 at Phase 98.1 plan 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts`, `utils/helperBinaries/index.ts` and
// `gogrust/presenceShims.ts` deleted (the four runner channels are native); measured 251.
// 251 -> 247 at Phase 98.1 plan 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`,
// `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS
// caller); measured 247.
// 247 -> 246 at Phase 98.1 plan 98.1-15 (2026-12-19): `sidecar/shortcutsResolvers.ts` deleted (the six shortcut
// channels are native); measured 246.
// 246 -> 245 at Phase 98.2 plan 98.2-01 (2026-12-19): `launchrust/funnelHooks.ts` deleted with the launch hook channel;
// measured 245.
// 245 -> 244 at Phase 98.2 plan 98.2-04 (2026-12-19): `steam/bridge/directLaunchVerdictCore.ts` deleted; measured 244.
// 244 -> 241 at Phase 98.2 plan 98.2-11 (2026-12-19): `utils/uninstaller.ts`, `steam/router/uninstallFacts.ts` and
// `steam/noticeSeq.ts` deleted (`uninstall` is native); measured 241.
// 241 -> 239 at Phase 98.2 plan 98.2-13 (2026-12-19): `launchrust/launchUtils.ts` and `humbleshortcuts/shortcuts.ts` deleted
// (`importGame` is native); measured 239. The same commit lowers the five steam library suites' jestMock baselines by one
// (their mock of the deleted shortcuts module).
// 239 -> 237 at Phase 98.2 plan 98.2-16 (2026-12-20): `steam/session/refreshShim.ts` and `humbleshortcuts/humbleOwnership.ts`
// deleted (`refreshLibrary` is native); measured 237. The same commit drops the two deleted refresh flow suites' baselines
// and lowers `library.updates.test.ts`'s by one (its mock of the deleted shim).
// 237 -> 236 at Phase 98.2 plan 98.2-17 (2026-12-20): `sidecar/steamFlowRegistration.ts` deleted (the window-focus reconcile
// is the shell's); measured 236. The same commit drops the deleted wire suite's jestMock baseline.
// 236 -> 233 at Phase 98.2 plan 98.2-20 (2026-12-20): `steam/moveNative.ts`, `steam/bridge/bridgeScan.ts` and
// `steam/library/installReconcile.ts` deleted (`moveInstall` is native); measured 233. The same commit lowers
// `installFlows.test.ts`'s jestMock baseline by one (its dialog mock).
// 233 -> 230 at Phase 98.2 plan 98.2-22 (2026-12-20): `utils/checkGameUpdates.ts`, `sidecar/installFlowRegistration.ts` and
// `downloads/updateElement.ts` deleted (`checkGameUpdates` is native); measured 230. The same commit drops the two deleted
// suites' jestMock baselines. 230 -> 228 in the plan's second commit: `steam/autoUpdateAttempts.ts` and
// `steam/mirror/updateShims.ts` deleted with their suites (one jestMock baseline dropped); measured 228.
// 228 -> 224 at 98.2-23 (2026-12-20): `info/wiki.ts`, the two cache shim modules and `nile/stores.ts` are deleted with their
// suites; measured 224.
// 224 -> 223 at 98.2-24 (2026-12-20): `sidecar/shellFilesFlowRegistration.ts` is deleted; measured 223. The same commit
// drops the deleted `shellFilesFlows.test.ts`'s jestMock baseline.
// 223 -> 219 at 98.3-03 (2026-12-21): `sidecar/steamAuthFlowRegistration.ts`, `gameRequirements.ts`, `bridge/bridgeInstallForm.ts` and `sweepInstallCopies.ts` are deleted (the three channels are native);
// measured 219.
// 219 -> 218 at 98.3-07 (2026-12-21): `downloadHandOff.ts` is deleted with the queue's hand-off; measured 218.
// 218 -> 217 at 98.3-08 (2026-12-21): `bridgeMaintenanceDriver.ts` is deleted (Verify is native); measured 217.
// 217 -> 209 at 98.3-10 (2026-12-21): the TS Stop surface and its recorder are deleted (`kill` is native); measured 209.
// 98.3-12 (2026-12-21): 209 -> 202, the TS 32-bit recovery is deleted with its tests; measured 202.
// 98.3-13 (2026-12-21): 202 -> 190, the TS bridge install route is deleted with its tests; measured 190. The same commit
// lowers `steamEngineDeps.test.ts`'s jestMock baseline (3 -> 1: the suite keeps the stored-override cases only).
// 98.3-14 (2026-12-21): 190 -> 185, the session shim's lease side, the two Steam sign-in listeners and `services/managerDeps.ts` (no caller left) are deleted; measured 185.
// 98.3-16 (2026-12-21): 185 -> 178 (then `safeSteamRemove.ts` and `safety/protectedRoots.ts` went too), `bridge/bridgeVerdict.ts`, `bridge/bridgeRoute.ts`, `library/acfState.ts`, `bridgeBottleLifecycle.ts` and `enginewine/bottles.ts` (no production importer left) are deleted; measured 178.
// 98.4-06 (2026-12-21): 178 -> 175, `quitHandler.ts`, `session/bridgeShims.ts` and `session/bridgeReplies.ts` are deleted; measured 175.
// 98.4-08 (2026-12-21): 175 -> 148, `protocol.ts`, the five store router directories and `storeManagers/index.ts`, `launchrust/launcher.ts`
// and `launchBuilderReply.ts`, the Steam router, `memberReads.ts`, `steamGameHandle.ts`, `library/index.ts`, `bottleGameSettings.ts`,
// `steamEngineDeps.ts`, `gameMaintenance.ts`, `i18nFallback.ts`, `titleSettings.ts`, `metadataCapture.ts`, `launchShims.ts`, `launchReplies.ts`,
// `gogrust/saveShims.ts` and `legendaryrust/libraryShims.ts` are deleted; measured 148.
// 98.4-09 (2026-12-21): 148 -> 144, `appShellFlowRegistration.ts`, `appshell/themes.ts`, `appshell/releases.ts` and `testShellState.ts` are deleted; measured 144.
// 144 -> 139 at 98.4-10 (2026-12-21): the OAuth capture, its registration, the login seam, its install and the user agent helper are deleted; measured 139.
// 139 -> 134 at 98.4-11 (2026-12-21): `utils/releases.ts`, `sidecar/wineReleasesListener.ts`, `sidecar/appFolderStep.ts`, `enginewine/wineManager.ts` and `legendaryrust/auth.ts` are deleted; measured 134.
// 134 -> 10 and 1637 -> 1280 at 98.5-11 (2026-12-22): 98.5-09 deleted the Node sidecar backend (393 files) and 98.5-10 the
// rustInvoke contract; measured, the census walk reads 10 non-test backend files and the src walk 1280. `process/runner.ts`
// went with the backend, so no sanctioned child_process site is left. The floors track the tree the phase shrank.
const DEFAULT_MIN_BACKEND_FILES = 10
const DEFAULT_MIN_SRC_FILES = 1280

const SECTIONS = ['childProcess', 'jestMock']
const SHARD_KEYS = new Set([...SECTIONS, 'sanctioned'])
const KINDS = new Set(['runner', 'logger-sink', 'boot-entry', 'rust-overlap'])
// WR-04 (D-66.2-04): a sanctioned entry is valid only at the one path its kind allows. A hard-coded
// table, not a git compare, so a PR that edits the shard JSON cannot sanction a new site.
const SANCTIONED_PATHS = {
  runner: ['src/backend/process/runner.ts'],
  'logger-sink': ['src/backend/logger/index.ts'],
  'boot-entry': ['src/backend/sidecar/bootstrap.ts'],
  'rust-overlap': []
}
const JEST_MOCK_METHODS = new Set([
  'mock',
  'doMock',
  'setMock',
  'unstable_mockModule'
])
const DELETED_BY = /^Phase \d+(\.\d+)?$/
const IMMUTABLE_NEW = new Set([
  'RegExp',
  'URL',
  'URLSearchParams',
  'TextDecoder',
  'TextEncoder',
  'Error',
  'Date'
])
const MUTATORS = new Set([
  'push',
  'pop',
  'shift',
  'unshift',
  'splice',
  'set',
  'add',
  'delete',
  'clear',
  'sort',
  'reverse',
  'fill',
  'copyWithin'
])
const CP_MODULES = new Set(['child_process', 'node:child_process'])

const parse = (text, fileName) =>
  ts.createSourceFile(fileName, text, ts.ScriptTarget.Latest, true)

function namesOf(name) {
  if (ts.isIdentifier(name)) return [name.text]
  const out = []
  for (const el of name.elements) {
    if (ts.isOmittedExpression(el)) continue
    out.push(...namesOf(el.name))
  }
  return out
}

function unwrap(expr) {
  let e = expr
  while (
    ts.isAsExpression(e) ||
    ts.isSatisfiesExpression(e) ||
    ts.isNonNullExpression(e) ||
    ts.isParenthesizedExpression(e) ||
    ts.isTypeAssertionExpression(e)
  )
    e = e.expression
  return e
}

/** Identifier at the root of a property/element access chain, or null. */
function rootId(expr) {
  let e = unwrap(expr)
  while (ts.isPropertyAccessExpression(e) || ts.isElementAccessExpression(e))
    e = unwrap(e.expression)
  return ts.isIdentifier(e) ? e.text : null
}

const isAccess = (e) =>
  ts.isPropertyAccessExpression(e) || ts.isElementAccessExpression(e)

/** Names (from `ids`) that the file mutates through a property/element path. */
function mutatedIds(sf, ids) {
  const hit = new Set()
  const mark = (expr) => {
    const r = rootId(expr)
    if (r !== null && ids.has(r)) hit.add(r)
  }
  const visit = (node) => {
    if (
      ts.isBinaryExpression(node) &&
      node.operatorToken.kind >= ts.SyntaxKind.FirstAssignment &&
      node.operatorToken.kind <= ts.SyntaxKind.LastAssignment &&
      isAccess(unwrap(node.left))
    )
      mark(node.left)
    else if (
      (ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) &&
      (node.operator === ts.SyntaxKind.PlusPlusToken ||
        node.operator === ts.SyntaxKind.MinusMinusToken) &&
      isAccess(unwrap(node.operand))
    )
      mark(node.operand)
    else if (ts.isCallExpression(node)) {
      const callee = unwrap(node.expression)
      if (ts.isPropertyAccessExpression(callee)) {
        if (MUTATORS.has(callee.name.text)) mark(callee.expression)
        if (
          callee.name.text === 'assign' &&
          ts.isIdentifier(callee.expression) &&
          callee.expression.text === 'Object' &&
          node.arguments.length > 0
        )
          mark(node.arguments[0])
      }
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
  return hit
}

/**
 * One record {line, symbol, kind} per counted module-state site. The single definition (D-06):
 * countModuleState is this list's length and listModuleStateSites reports the same rows per file.
 */
function moduleStateSites(sourceText, fileName = 'x.ts') {
  const sf = parse(sourceText, fileName)
  const sites = []
  const lineOf = (node) =>
    sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1
  const candidates = new Map()
  for (const st of sf.statements) {
    if (!ts.isVariableStatement(st)) continue
    if (st.modifiers?.some((m) => m.kind === ts.SyntaxKind.DeclareKeyword))
      continue
    const isConst = (st.declarationList.flags & ts.NodeFlags.Const) !== 0
    const keyword = isConst
      ? 'const'
      : (st.declarationList.flags & ts.NodeFlags.Let) !== 0
        ? 'let'
        : 'var'
    for (const decl of st.declarationList.declarations) {
      if (!isConst) {
        for (const symbol of namesOf(decl.name))
          sites.push({ line: lineOf(decl), symbol, kind: keyword })
        continue
      }
      if (!decl.initializer) continue
      const init = unwrap(decl.initializer)
      if (ts.isNewExpression(init)) {
        const callee = init.expression.getText(sf)
        if (!IMMUTABLE_NEW.has(callee) && !callee.startsWith('Intl.'))
          sites.push({
            line: lineOf(decl),
            symbol: ts.isIdentifier(decl.name)
              ? decl.name.text
              : decl.name.getText(sf),
            kind: `new ${callee}`
          })
      } else if (
        (ts.isObjectLiteralExpression(init) ||
          ts.isArrayLiteralExpression(init)) &&
        ts.isIdentifier(decl.name)
      )
        candidates.set(decl.name.text, {
          line: lineOf(decl),
          kind: ts.isObjectLiteralExpression(init)
            ? 'mutated object'
            : 'mutated array'
        })
    }
  }
  if (candidates.size > 0)
    for (const symbol of mutatedIds(sf, new Set(candidates.keys()))) {
      const c = candidates.get(symbol)
      sites.push({ line: c.line, symbol, kind: c.kind })
    }
  return [...sites, ...staticFieldSites(sf)]
}

function countModuleState(sourceText, fileName = 'x.ts') {
  return moduleStateSites(sourceText, fileName).length
}

/**
 * Non-readonly `static` class fields (C-WR-2). A `class X { static bound }` holder is ambient
 * module-level state exactly like a top-level `let`: the 66.1 store/dep holders
 * (SteamUser.bindStores, bindBottleStores, ...) lived here and were invisible to the census,
 * so the ceilings fell while the state moved. Methods, accessors, static blocks and
 * `static readonly` fields do not count (a readonly field cannot be re-bound).
 */
function staticFieldSites(sf) {
  const sites = []
  const visit = (node) => {
    if (
      ts.isPropertyDeclaration(node) &&
      node.parent &&
      ts.isClassLike(node.parent)
    ) {
      const mods = node.modifiers ?? []
      const has = (k) => mods.some((m) => m.kind === k)
      if (
        has(ts.SyntaxKind.StaticKeyword) &&
        !has(ts.SyntaxKind.ReadonlyKeyword) &&
        !has(ts.SyntaxKind.DeclareKeyword)
      )
        sites.push({
          line: sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1,
          symbol: node.name.getText(sf),
          kind: 'static'
        })
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
  return sites
}

const BYPASS_NAMES = new Set(['getBuiltinModule', 'createRequire'])

function countChildProcessImports(sourceText, fileName = 'x.ts') {
  const sf = parse(sourceText, fileName)
  let n = 0
  const isCp = (spec) =>
    spec && ts.isStringLiteralLike(spec) && CP_MODULES.has(spec.text)
  const allTypeNamed = (bindings, elementsKey) =>
    bindings &&
    elementsKey(bindings) &&
    elementsKey(bindings).length > 0 &&
    elementsKey(bindings).every((e) => e.isTypeOnly)
  const isBypassCallee = (callee) =>
    (ts.isIdentifier(callee) && BYPASS_NAMES.has(callee.text)) ||
    (ts.isPropertyAccessExpression(callee) &&
      BYPASS_NAMES.has(callee.name.text))
  const visit = (node) => {
    if (ts.isImportDeclaration(node) && isCp(node.moduleSpecifier)) {
      const c = node.importClause
      const typeOnly =
        c &&
        (c.isTypeOnly ||
          (!c.name &&
            c.namedBindings &&
            ts.isNamedImports(c.namedBindings) &&
            allTypeNamed(c.namedBindings, (b) => b.elements)))
      if (!typeOnly) n += 1
    } else if (ts.isExportDeclaration(node) && isCp(node.moduleSpecifier)) {
      const typeOnly =
        node.isTypeOnly ||
        (node.exportClause &&
          ts.isNamedExports(node.exportClause) &&
          allTypeNamed(node.exportClause, (b) => b.elements))
      if (!typeOnly) n += 1
    } else if (
      ts.isImportEqualsDeclaration(node) &&
      ts.isExternalModuleReference(node.moduleReference) &&
      isCp(node.moduleReference.expression) &&
      !node.isTypeOnly
    ) {
      n += 1
    } else if (ts.isCallExpression(node) && node.arguments.length > 0) {
      const callee = node.expression
      const isRequire = ts.isIdentifier(callee) && callee.text === 'require'
      const isDynamic = callee.kind === ts.SyntaxKind.ImportKeyword
      const arg = node.arguments[0]
      if (isRequire || isDynamic) {
        if (ts.isStringLiteralLike(arg)) {
          if (isCp(arg)) n += 1
        } else n += 1 // computed specifier (WR-05): cannot prove it is not child_process
      } else if (isBypassCallee(callee)) n += 1
    } else if (ts.isCallExpression(node) && isBypassCallee(node.expression)) {
      n += 1
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
  return n
}

function countJestMock(sourceText, fileName = 'x.ts') {
  const sf = parse(sourceText, fileName)
  let n = 0
  const aliases = new Set()
  const isJest = (e) => ts.isIdentifier(e) && e.text === 'jest'
  const collect = (node) => {
    if (
      ts.isVariableDeclaration(node) &&
      ts.isObjectBindingPattern(node.name) &&
      node.initializer &&
      isJest(unwrap(node.initializer))
    ) {
      for (const el of node.name.elements) {
        const source = el.propertyName ?? el.name
        const srcName = ts.isIdentifier(source) ? source.text : undefined
        if (
          srcName &&
          JEST_MOCK_METHODS.has(srcName) &&
          ts.isIdentifier(el.name)
        )
          aliases.add(el.name.text)
      }
    }
    ts.forEachChild(node, collect)
  }
  collect(sf)
  const visit = (node) => {
    if (ts.isCallExpression(node)) {
      const c = node.expression
      if (
        ts.isPropertyAccessExpression(c) &&
        isJest(c.expression) &&
        JEST_MOCK_METHODS.has(c.name.text)
      )
        n += 1
      else if (ts.isIdentifier(c) && aliases.has(c.text)) n += 1
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
  return n
}

const toPosix = (p) => p.split(path.sep).join('/')

function walkTs(dir, skipDirs, out, skipFull = new Set()) {
  if (!fs.existsSync(dir)) return out
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) {
      if (!skipDirs.has(entry.name) && !skipFull.has(full))
        walkTs(full, skipDirs, out, skipFull)
      continue
    }
    if (!entry.isFile()) continue
    if (!/\.tsx?$/.test(entry.name)) continue
    out.push(full)
  }
  return out
}

/** The backend files the moduleState census counts (tests and .d.ts excluded, SKIP_PATHS exempt). */
function moduleStateFiles(root) {
  const isTest = (f) => /\.(test\.tsx?|d\.ts)$/.test(f)
  return walkTs(
    path.join(root, 'src', 'backend'),
    SKIP_DIRS,
    [],
    new Set(SKIP_PATHS.map((p) => path.join(root, ...p.split('/'))))
  )
    .sort()
    .filter((f) => !isTest(f))
}

/**
 * One row {file, line, symbol, kind} per site census() counts as moduleState, sorted by file then
 * line. Same file set, same visit as census(): per file the row count equals census().moduleState.
 */
function listModuleStateSites(root = REPO_ROOT) {
  const rows = []
  for (const f of moduleStateFiles(root)) {
    const file = toPosix(path.relative(root, f))
    const sites = moduleStateSites(fs.readFileSync(f, 'utf8'), f)
    sites.sort((x, y) => x.line - y.line)
    for (const s of sites) rows.push({ file, ...s })
  }
  return rows
}

function census(root = REPO_ROOT) {
  const result = {
    moduleState: {},
    childProcess: {},
    jestMock: {},
    backendFiles: 0,
    srcFiles: 0
  }
  const rel = (f) => toPosix(path.relative(root, f))
  const backendDir = path.join(root, 'src', 'backend')
  const isTest = (f) => /\.(test\.tsx?|d\.ts)$/.test(f)
  for (const f of walkTs(
    backendDir,
    SKIP_DIRS,
    [],
    new Set(SKIP_PATHS.map((p) => path.join(root, ...p.split('/'))))
  ).sort()) {
    if (isTest(f)) continue
    result.backendFiles += 1
    const text = fs.readFileSync(f, 'utf8')
    const ms = countModuleState(text, f)
    const cp = countChildProcessImports(text, f)
    if (ms > 0) result.moduleState[rel(f)] = ms
    if (cp > 0) result.childProcess[rel(f)] = cp
  }
  // 66.2 WR-02: the SKIP_PATHS dirs are exempt from moduleState, never from the ban.
  for (const skipped of SKIP_PATHS) {
    for (const f of walkTs(
      path.join(root, ...skipped.split('/')),
      SKIP_DIRS,
      []
    ).sort()) {
      if (isTest(f)) continue
      const cp = countChildProcessImports(fs.readFileSync(f, 'utf8'), f)
      if (cp > 0) result.childProcess[rel(f)] = cp
    }
  }
  const srcFiles = walkTs(
    path.join(root, 'src'),
    new Set(['node_modules']),
    []
  ).sort()
  for (const f of srcFiles) {
    result.srcFiles += 1
    const text = fs.readFileSync(f, 'utf8')
    if (!text.includes('jest')) continue
    const n = countJestMock(text, f)
    if (n > 0) result.jestMock[rel(f)] = n
  }
  return result
}

const CONTAINER_NAME =
  /^(create|make|build)[A-Z]|(Registry|Cache|Queue|Emitter|Map|Set)$/
const CONTAINER_SKIP_CALLEES = new Set(['require', 'Symbol', 'freeze'])
const CONTAINER_SKIP_OBJECTS = new Set(['path', 'Object', 'JSON'])

/**
 * Top-level `const x = <call>()` declarations whose callee reads as a container factory.
 * Not part of the census (D-66.3-09: the definition is unchanged); a pin for the residual.
 */
function topLevelContainerCalls(sourceText, fileName = 'x.ts') {
  const sf = parse(sourceText, fileName)
  const out = []
  for (const st of sf.statements) {
    if (!ts.isVariableStatement(st)) continue
    if (st.modifiers?.some((m) => m.kind === ts.SyntaxKind.DeclareKeyword))
      continue
    for (const decl of st.declarationList.declarations) {
      if (!decl.initializer || !ts.isIdentifier(decl.name)) continue
      const init = unwrap(decl.initializer)
      if (!ts.isCallExpression(init)) continue
      const callee = unwrap(init.expression)
      let name
      if (ts.isIdentifier(callee)) name = callee.text
      else if (ts.isPropertyAccessExpression(callee)) {
        name = callee.name.text
        const obj = unwrap(callee.expression)
        if (ts.isIdentifier(obj) && CONTAINER_SKIP_OBJECTS.has(obj.text))
          continue
      } else continue
      if (CONTAINER_SKIP_CALLEES.has(name)) continue
      if (CONTAINER_NAME.test(name)) out.push(decl.name.text)
    }
  }
  return out
}

/** Sorted `<repo-relative path>:<identifier>` for the non-test src/backend tree census() walks. */
function containerCallResidual(root = REPO_ROOT) {
  const out = []
  const isTest = (f) => /\.(test\.tsx?|d\.ts)$/.test(f)
  for (const f of walkTs(
    path.join(root, 'src', 'backend'),
    SKIP_DIRS,
    [],
    new Set(SKIP_PATHS.map((p) => path.join(root, ...p.split('/'))))
  ).sort()) {
    if (isTest(f)) continue
    for (const id of topLevelContainerCalls(fs.readFileSync(f, 'utf8'), f))
      out.push(`${toPosix(path.relative(root, f))}:${id}`)
  }
  return out.sort()
}

const isPlainObject = (v) =>
  typeof v === 'object' && v !== null && !Array.isArray(v)

/**
 * Reads every *.json in dir. A path in two shards for one section is a
 * failure. Returns { merged, failures }.
 */
function loadShards(dir = DEFAULT_BASELINE_DIR) {
  const merged = {
    childProcess: {},
    jestMock: {},
    sanctioned: {}
  }
  const failures = []
  const names = fs.existsSync(dir)
    ? fs
        .readdirSync(dir)
        .filter((f) => f.endsWith('.json'))
        .sort()
    : []
  for (const name of names) {
    let data
    try {
      data = JSON.parse(fs.readFileSync(path.join(dir, name), 'utf8'))
    } catch (e) {
      failures.push(`cannot read shard ${name}: ${e.message}`)
      continue
    }
    if (!isPlainObject(data)) {
      failures.push(`shard ${name}: top level must be an object`)
      continue
    }
    for (const key of Object.keys(data)) {
      if (key === 'childProcess') {
        failures.push(
          `shard ${name}: childProcess ceiling deleted (66.2 D-16): remove the section; only sanctioned process/runner.ts may import child_process`
        )
        continue
      }
      if (key === 'moduleState') {
        failures.push(
          `shard ${name}: moduleState ceilings were removed in 66.4; the census is a test: src/backend/__tests__/moduleStateCensus.test.ts`
        )
        continue
      }
      if (!SHARD_KEYS.has(key)) {
        failures.push(`shard ${name}: unknown key "${key}"`)
        continue
      }
      if (!isPlainObject(data[key])) {
        failures.push(`shard ${name}: "${key}" must be an object`)
        continue
      }
      for (const file of Object.keys(data[key])) {
        const value = data[key][file]
        if (key !== 'sanctioned' && !(Number.isInteger(value) && value > 0)) {
          failures.push(
            `shard ${name}: ${key} ${file} must be a positive integer (a zero entry is removed, not kept)`
          )
          continue
        }
        if (key === 'sanctioned' && !isPlainObject(value)) {
          failures.push(`shard ${name}: sanctioned ${file} must be an object`)
          continue
        }
        if (Object.prototype.hasOwnProperty.call(merged[key], file)) {
          failures.push(
            `duplicate: ${file} appears in two shards for ${key} (second: ${name})`
          )
          continue
        }
        merged[key][file] = value
      }
    }
  }
  return { merged, failures }
}

/**
 * Pure. Returns failure strings (empty = pass).
 * @param {{childProcess?:object, jestMock?:object, sanctioned?:object}} merged
 * @param {{childProcess:object, jestMock:object}} current
 */
function evaluate(merged, current) {
  const failures = []
  const sanctioned = merged.sanctioned || {}
  const sanctionedPaths = new Set(Object.keys(sanctioned))

  for (const file of [...sanctionedPaths].sort()) {
    const e = sanctioned[file]
    let valid = true
    if (!KINDS.has(e.kind)) {
      failures.push(`sanctioned ${file}: unknown kind "${e.kind}"`)
      valid = false
    }
    if (KINDS.has(e.kind) && !SANCTIONED_PATHS[e.kind].includes(file)) {
      failures.push(
        `sanctioned ${file}: kind ${e.kind} only allows [${SANCTIONED_PATHS[e.kind].join(', ')}]`
      )
      valid = false
    }
    if (typeof e.reason !== 'string' || e.reason.length < 20) {
      failures.push(
        `sanctioned ${file}: reason must be a string of at least 20 characters`
      )
      valid = false
    }
    if (e.kind === 'rust-overlap' && !DELETED_BY.test(e.deletedBy || '')) {
      failures.push(
        `sanctioned ${file}: rust-overlap needs deletedBy "Phase N" (D-14)`
      )
      valid = false
    }
    if (!Number.isInteger(e.childProcess) || e.childProcess < 0) {
      failures.push(
        `sanctioned ${file}: childProcess must be a non-negative integer`
      )
      valid = false
    }
    if (merged.childProcess && merged.childProcess[file] !== undefined)
      failures.push(
        `sanctioned ${file} also appears in childProcess; a path is sanctioned or baselined, not both`
      )
    if (!valid) continue
    if (e.childProcess === 0) {
      failures.push(
        `sanctioned ${file}: childProcess count is 0, remove the entry in this commit (module state is the census test, 66.4)`
      )
      continue
    }
    const curCp = current.childProcess[file] || 0
    if (curCp === 0) {
      failures.push(
        `stale sanctioned entry: ${file} (no sites left; remove the entry in this commit)`
      )
      continue
    }
    if (curCp > e.childProcess)
      failures.push(
        `grew: ${file} ${curCp} > baseline ${e.childProcess} (sanctioned childProcess)`
      )
    else if (curCp < e.childProcess)
      failures.push(
        `shrank: lower ${file} to ${curCp} in this commit (sanctioned childProcess baseline says ${e.childProcess})`
      )
  }

  for (const section of SECTIONS) {
    const baseline = merged[section] || {}
    const cur = current[section] || {}
    const skip = section === 'jestMock' ? new Set() : sanctionedPaths
    for (const file of Object.keys(cur).sort()) {
      if (skip.has(file)) continue
      const n = cur[file]
      const b = baseline[file]
      if (b === undefined)
        failures.push(
          `new violation: ${file} has ${n} (${section}) and no baseline entry; remove it instead` +
            (section === 'childProcess'
              ? ' (66.2 D-16: only sanctioned process/runner.ts may import child_process; spawn through the ProcessRunner)'
              : '')
        )
      else if (n > b)
        failures.push(`grew: ${file} ${n} > baseline ${b} (${section})`)
      else if (n < b)
        failures.push(
          `shrank: lower ${file} to ${n} in this commit (${section} baseline says ${b})`
        )
    }
    for (const file of Object.keys(baseline).sort()) {
      if (skip.has(file)) continue
      if (baseline[file] === 0)
        failures.push(`zero entry: remove ${file} (${section}) in this commit`)
      else if (cur[file] === undefined)
        failures.push(
          `stale baseline entry: ${file} (${section}) (no sites left; remove the entry in this commit)`
        )
    }
  }
  return failures
}

/** Paths listed in any section of one shard's data. */
function restrictTo(paths, merged, current) {
  const pick = (obj) => {
    const out = {}
    for (const k of Object.keys(obj || {})) if (paths.has(k)) out[k] = obj[k]
    return out
  }
  const m = {}
  const c = {}
  for (const s of SECTIONS) {
    m[s] = pick(merged[s])
    c[s] = pick(current[s])
  }
  m.sanctioned = pick(merged.sanctioned)
  return { merged: m, current: c }
}

function parseArgs(argv) {
  const out = {
    root: undefined,
    baselineDir: undefined,
    shard: undefined,
    minBackendFiles: DEFAULT_MIN_BACKEND_FILES,
    minSrcFiles: DEFAULT_MIN_SRC_FILES
  }
  const flags = {
    '--root': 'root',
    '--baseline-dir': 'baselineDir',
    '--shard': 'shard',
    '--min-backend-files': 'minBackendFiles',
    '--min-src-files': 'minSrcFiles'
  }
  for (let i = 0; i < argv.length; i++) {
    const key = flags[argv[i]]
    if (!key) throw new Error(`unknown argument: ${argv[i]}`)
    const v = argv[i + 1]
    if (v === undefined || v === '' || v.startsWith('--'))
      throw new Error(`${argv[i]} needs a value`)
    i += 1
    if (key === 'minBackendFiles' || key === 'minSrcFiles') {
      const num = Number(v)
      if (!Number.isInteger(num) || num < 1)
        throw new Error(
          `invalid ${argv[i - 1]}: ${v} (need a positive integer)`
        )
      out[key] = num
    } else out[key] = v
  }
  return out
}

function sum(obj) {
  return Object.values(obj).reduce((a, b) => a + b, 0)
}

function main() {
  let args
  try {
    args = parseArgs(process.argv.slice(2))
  } catch (e) {
    console.error(`FAIL: ${e.message}`)
    process.exit(1)
  }
  const root = args.root ? path.resolve(args.root) : REPO_ROOT
  const dir = args.baselineDir
    ? path.resolve(args.baselineDir)
    : DEFAULT_BASELINE_DIR
  const current = census(root)
  const failures = []
  if (current.backendFiles < args.minBackendFiles)
    failures.push(
      `scanned only ${current.backendFiles} backend files, below the floor of ${args.minBackendFiles}; the scan is broken`
    )
  if (current.srcFiles < args.minSrcFiles)
    failures.push(
      `scanned only ${current.srcFiles} src files, below the floor of ${args.minSrcFiles}; the scan is broken`
    )
  const loaded = loadShards(dir)
  failures.push(...loaded.failures)
  let merged = loaded.merged
  let cur = current
  if (args.shard !== undefined) {
    const shardFile = path.join(dir, `${args.shard}.json`)
    if (!fs.existsSync(shardFile)) {
      failures.push(`unknown shard: ${args.shard} (no ${shardFile})`)
    } else {
      let data
      try {
        data = JSON.parse(fs.readFileSync(shardFile, 'utf8'))
      } catch (e) {
        failures.push(`cannot read shard ${args.shard}.json: ${e.message}`)
      }
      if (data !== undefined) {
        const paths = new Set()
        for (const k of Object.keys(data))
          for (const p of Object.keys(data[k] || {})) paths.add(p)
        ;({ merged, current: cur } = restrictTo(paths, merged, current))
      }
    }
  }
  failures.push(...evaluate(merged, cur))
  if (failures.length > 0) {
    for (const f of failures) console.error(`FAIL: ${f}`)
    process.exit(1)
  }
  const files = (o) => Object.keys(o).length
  console.log(
    `backend-di-ceilings: PASS childProcess=${sum(cur.childProcess)} (${files(cur.childProcess)} files) jestMock=${sum(cur.jestMock)} (${files(cur.jestMock)} files) sanctioned=${Object.keys(merged.sanctioned).length}`
  )
}

module.exports = {
  census,
  countModuleState,
  moduleStateSites,
  listModuleStateSites,
  countChildProcessImports,
  countJestMock,
  topLevelContainerCalls,
  containerCallResidual,
  evaluate,
  loadShards,
  SANCTIONED_PATHS,
  parseArgs,
  restrictTo
}

if (require.main === module) main()
