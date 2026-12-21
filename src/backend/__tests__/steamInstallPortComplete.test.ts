/**
 * Phase 90.1 deletion gate (SC2, SC4, D-22): Steam install, update, uninstall and the depot path live only in Rust
 * (`crates/gamelib-steaminstall`, driven through `steaminstall_*` rustInvoke channels; depot jobs run in process there).
 * Fails if a TS file 90.1 deleted comes back, if a deleted module is imported again or a forbidden symbol reappears in
 * non-test source (comments stripped), if a retired depot job channel is registered again in the generated contract, or
 * if a kept path (the crate, its golden manifests, the shim layer, the route shells, the scheduled stragglers) goes
 * missing.
 *
 * The shape is `steamServicesPortComplete.test.ts`'s (Phase 90): DELETED, FORBIDDEN, KEPT, SELF, a scan floor and a
 * planted empty walk that fails (82 D-05). The deleted-module imports are found by resolving each import, require,
 * dynamic import and mock specifier against the importing file (relative, or the `src/` baseUrl), so a specifier
 * spelled any way that reaches a deleted file convicts, and a same-named module elsewhere does not.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { dirname, join, relative, resolve } from 'path'

const ROOT = join(__dirname, '..', '..', '..')
const STEAM = 'src/backend/storeManagers/steam'
const CRATE = 'src-tauri/crates/gamelib-steaminstall'
const GOLDEN = `${CRATE}/tests/fixtures/golden`

/** The two directories 90.1-26 deleted whole: anything under them is deleted too. */
const DELETED_DIRS = [`${STEAM}/depot`, `${STEAM}/depotRust`]

/** Every production module 90.1 deleted by name (90.1-22, -24, -26), measured from the phase's deletion commits. */
const DELETED_MODULES = [
  // depot/ (90.1-26)
  `${STEAM}/depot/appinfoOrder.ts`,
  `${STEAM}/depot/betaBranch.ts`,
  `${STEAM}/depot/contentServers.ts`,
  `${STEAM}/depot/index.ts`,
  `${STEAM}/depot/outcome.ts`,
  `${STEAM}/depot/plan.ts`,
  `${STEAM}/depot/planModel.ts`,
  `${STEAM}/depot/select.ts`,
  `${STEAM}/depot/sharedRedist.ts`,
  // depotRust/ (90.1-26)
  `${STEAM}/depotRust/errorMap.ts`,
  `${STEAM}/depotRust/install.ts`,
  `${STEAM}/depotRust/jobBuilder.ts`,
  `${STEAM}/depotRust/jobRegistry.ts`,
  `${STEAM}/depotRust/progress.ts`,
  `${STEAM}/depotRust/progressBridge.ts`,
  `${STEAM}/depotRust/retire.ts`,
  `${STEAM}/depotRust/rustDepot.ts`,
  `${STEAM}/depotRust/secondary.ts`,
  `${STEAM}/depotRust/types.ts`,
  `${STEAM}/depotRust/updateEstimate.ts`,
  `${STEAM}/depotRust/verify.ts`,
  // The install, update and uninstall flows (90.1-22, -24)
  `${STEAM}/gameInstall.ts`,
  `${STEAM}/gameInstallDepot.ts`,
  `${STEAM}/gameUninstall.ts`,
  `${STEAM}/removeAllCopies.ts`,
  `${STEAM}/nativeDelete.ts`,
  `${STEAM}/updateNative.ts`,
  `${STEAM}/library/resume.ts`,
  `${STEAM}/clientReadyReply.ts`,
  // The 16 named files (90.1-26)
  `${STEAM}/installLocation.ts`,
  `${STEAM}/optInDlc.ts`,
  `${STEAM}/steamInstallApp.ts`,
  `${STEAM}/acfInstalldir.ts`,
  `${STEAM}/acfInstalledDepots.ts`,
  `${STEAM}/queueHeadRevalidation.ts`,
  `${STEAM}/depotErrors.ts`,
  `${STEAM}/depotDecodeErrors.ts`,
  `${STEAM}/depotPaths.ts`,
  `${STEAM}/updateDetection.ts`,
  `${STEAM}/updateInfo.ts`,
  `${STEAM}/updateLaunchPrompt.ts`,
  `${STEAM}/updatePromptAck.ts`,
  `${STEAM}/cancelDelete.ts`,
  `${STEAM}/validateNative.ts`,
  `${STEAM}/library/resumeBreadcrumbs.ts`,
  // The Node half of the depot callback round trip (90.1-26)
  'src/backend/sidecar/depotHostRegistration.ts',
  // 95.1-19: the shared-redist lock the install runtime held for the TS runner; it lives in
  // `gamelib-steaminstall::redist_locks` now.
  `${STEAM}/bridge/sharedRedistLocks.ts`,
  // 96.3-15: the bottled setup's installer download, kept as a scheduled straggler by 90.1-26; Rust's setup downloads it.
  `${STEAM}/setupDownloads.ts`,
  // 98.2-22: the per-boot auto-update attempt record is the shell's.
  `${STEAM}/autoUpdateAttempts.ts`,
  // 98.3-13 (2026-12-21): the TS bridge install route is deleted: the flight and the steaminstall cancel and reply layer
  // that the shim layer and the route shells' survivors had become.
  `${STEAM}/installFlight.ts`,
  `${STEAM}/session/installShims.ts`,
  `${STEAM}/session/installReplies.ts`,
  // 98.3-16 (2026-12-21): the copy-removal safety request builder; its one caller, `library/acfState.ts`, is deleted.
  `${STEAM}/safeSteamRemove.ts`
]

/** The oracle world files that drove the deleted TS (90.1-26); the runners are retired, the goldens kept. */
const DELETED_ORACLE_HELPERS = [
  'src/backend/__tests__/oracle/oracleCommon.ts',
  'src/backend/__tests__/oracle/steamInstallCm.ts',
  'src/backend/__tests__/oracle/steamInstallFlowWorld.ts',
  'src/backend/__tests__/oracle/steamInstallUpdateWorld.ts'
]

const DELETED = [...DELETED_DIRS, ...DELETED_MODULES, ...DELETED_ORACLE_HELPERS]

/**
 * The four rustInvoke channels 90.1-27 retired with the shell's depot job host, `steaminstall_shared_redist`
 * (95.1-20; the bridge runner downloads in process under the FIFO lock, so no sidecar-reachable channel can start
 * the download outside the Rust runner's lock and cancel registration), and `store_version_gate` and
 * `store_backup_file` (95.1-21, Q3; after 95.1-19 no TS file called them, and the Rust ledger asks `gamelib_store`
 * in process, so no sidecar-reachable channel can write a sidecar-named file into a bottle).
 */
const RETIRED_CHANNELS = [
  'depot_finalize',
  'depot_job_cancel',
  'depot_job_run',
  'depot_manifest_summary',
  'steaminstall_shared_redist',
  'store_version_gate',
  'store_backup_file'
]
const RETIRED_CHANNEL_CONSTANTS = RETIRED_CHANNELS.map(
  (c) => `RUST_${c.toUpperCase()}`
)

/** The three Node-side callback channels the shell's depot job host called (90.1-26 Node half, 90.1-27 shell half). */
const RETIRED_CALLBACK_CHANNELS = [
  'depotCdnToken',
  'depotManifestRequestCode',
  'depotJobEvent'
]

interface Forbidden {
  name: string
  re: RegExp
}

const quoted = (name: string): RegExp => new RegExp(`['"\`]${name}['"\`]`)

const FORBIDDEN: readonly Forbidden[] = [
  { name: 'ShellJobHost', re: /\bShellJobHost\b/ },
  { name: 'registerDepotHostFlows', re: /\bregisterDepotHostFlows\b/ },
  { name: 'createDepotJobRegistry', re: /\bcreateDepotJobRegistry\b/ },
  ...RETIRED_CALLBACK_CHANNELS.map((c) => ({
    name: `callback channel ${c}`,
    re: new RegExp(`\\b${c}\\b`)
  })),
  {
    name: 'a retired depot job channel constant',
    re: new RegExp(`\\b(?:${RETIRED_CHANNEL_CONSTANTS.join('|')})\\b`)
  },
  ...RETIRED_CHANNELS.map((c) => ({
    name: `retired channel literal ${c}`,
    re: quoted(c)
  }))
]

const KEPT = [
  // The crate and every golden family's manifest (the Rust replays read them, D-14).
  `${CRATE}/Cargo.toml`,
  ...[
    'bridge_job',
    'errors',
    'helper',
    'install_flow',
    'install_job',
    'install_location',
    'plan_build',
    'plan_select',
    'progress',
    'redist',
    'resume_cancel',
    'uninstall',
    // 96.3-10: the bottled uninstall recorded from the real uninstallBottleGameDirectly (replayed in 96.3-11).
    'uninstall_bottle',
    'update_detect',
    'update_estimate',
    'update_native',
    'validate'
  ].map((family) => `${GOLDEN}/${family}/MANIFEST.json`),
  // The depot crate stays for the CLI and the in-process host.
  'src-tauri/crates/gamelib-depot/Cargo.toml'
  // 98.3-13 (2026-12-21): the shim layer over the steaminstall channels moved to DELETED_MODULES.
  // 93-22: session/installProgressFrames.ts is deleted (downloadPortComplete.test.ts owns that gate).
  // The route shells' survivors (90.1-22, -24, -25). 90.2-25 deleted the shells themselves (installRouteShell.ts,
  // uninstallRouteShell.ts): the router's members call Rust's route (steamLaunchPortComplete.test.ts owns that gate).
  // 98.3-13 (2026-12-21): installFlight.ts moved to DELETED_MODULES.
  // 95.3-15: uninstallBridge.ts is deleted (steamBridgeInstallPortComplete.test.ts owns that gate).
  // 96.3-17: uninstallBottle.ts is deleted (the bottled uninstall is Rust's `uninstall_bottle_directly`).
  // 93-19: bridge/bridgeLaunchUpdateGate.ts is deleted (the gate is the shell's downloads_launch_gate.rs).
  // The scheduled stragglers 90.1-26 kept for later phases.
  // 98.3-16 (2026-12-21): safeSteamRemove.ts moved to DELETED_MODULES (its one caller, library/acfState.ts, is deleted).
  // 90.2-25: installFormIpc.ts is deleted; its two bridge writes moved to bridge/bridgeInstallForm.ts.
  // 98.3-03: bridge/bridgeInstallForm.ts is deleted (the route write is `steam_bridge_native.rs`).
  // 98.2-22: autoUpdateAttempts.ts is deleted (the attempt record is the shell's, `updates_native.rs`).
  // 95.3-17: updateBridge.ts is deleted (steamBridgeInstallPortComplete.test.ts owns that gate).
]

// This file names every deleted path and forbidden symbol by design.
const SELF = join(__dirname, 'steamInstallPortComplete.test.ts')

/**
 * Floor on files scanned (D-05): the walk read 1,343 files (1,262 non-test .ts/.tsx/.cjs/.js files under src and meta,
 * and the shell's 81 .rs files) when measured at 90.1-27 (2026-12-04), rounded down to a hundred. Never lower, save to follow a
 * deletion: re-measured 1,299 at the merge of main into phase/95 (2026-12-11), where the Phase 91.2 Epic TypeScript
 * deletion and the Phase 95-96.2 bridge deletions met, so 1,200 by the same rounding.
 */
// 1200 -> 1199 at Phase 98 plan 98-07 (2026-12-18): the plan's deletions this walk reads (`storeEmbedFlowRegistration.ts`, `storeEmbedSeam.ts` and their tests; the oracle files it added and removed within the plan net out); measured 1199.
// 1199 -> 1198 at Phase 98 plan 98-08 (2026-12-18): the plan's deletions this walk reads (`utils/filesystem/{index,unix,windows}.ts` and their two tests, `checkDiskSpace` being a native `app-shell` invoke; the oracle files it added net out against the ones it removed); measured 1198.
// 1198 -> 1197 at Phase 98 plan 98-09 (2026-12-18): src/backend/testUtils/onlineMonitorOracle/harness.ts and its test deleted (the oracle's goldens stay in the gamelib-app crate); measured 1197.
// 1197 -> 1196 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 1196.
// 1196 -> 1195 at Phase 98 plan 98-12 (2026-12-18): `testUtils/gameDetailsOracle/harness.ts` and its test deleted (every game channel is native); measured 1195.
// 1195 -> 1193 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 1193.
// 1193 -> 1191 at 98.1-11 (2026-12-19): the deleted runner-channel files under the walked roots; measured 1191.
// 1191 -> 1187 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 1187.
// 1187 -> 1185 at 98.1-15 (2026-12-19): `sidecar/shortcutsResolvers.ts` and `common/types/ipc/shortcuts.ts` deleted; measured 1185.
// 98.2-01 (2026-12-19): 1185 -> 1184, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 1184.
// 98.2-13 (2026-12-19): 1184 -> 1183 with the TS import deletions (measured 1183).
// 98.2-20 (2026-12-20): moveNative.ts, bridgeScan.ts, installReconcile.ts and their two recorders are deleted; 1183 -> 1181, measured 1181.
// 98.2-22 (2026-12-20): the TS update check (`utils/checkGameUpdates.ts`, `sidecar/installFlowRegistration.ts`) is deleted, with `downloads/updateElement.ts` (its last caller was `autoUpdate`), and `autoUpdateAttempts.ts` and `mirror/updateShims.ts`; 1181 -> 1176, measured 1176.
// 1176 -> 1173 at Phase 98.2 plan 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their
// tests are deleted. Measured 1173.
// 1173 -> 1172 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` and `common/types/ipc/shellFiles.ts` are deleted; measured 1172.
// 98.3-07 (2026-12-21): 1172 -> 1171, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 1171.
// 98.3-10 (2026-12-21): 1171 -> 1163, the TS Stop surface and its recorder are deleted with their tests (`kill` is native); measured 1163.
// 98.3-12 (2026-12-21): 1163 -> 1156, the TS 32-bit recovery is deleted with its tests; measured 1156.
// 98.3-13 (2026-12-21): 1156 -> 1143, the TS bridge install route is deleted with its tests; measured 1143.
// 98.3-14 (2026-12-21): 1143 -> 1138, the lease side of the session shim and the two Steam sign-in listeners are deleted with their tests; measured 1138.
// 98.3-16 (2026-12-21): 1138 -> 1129, `bridgeVerdict.ts`, `bridgeRoute.ts`, `acfState.ts`, `bridgeBottleLifecycle.ts` and `enginewine/bottles.ts` are deleted; measured 1129.
// 1104 -> 1098 at 98.4-09 (2026-12-21): `appShellFlowRegistration.ts`, the app-shell helpers only it kept alive (`appshell/`, `testShellState.ts`, `appShellOracle/`, `launchrust/funnel.ts`) and their tests are deleted; measured 1098.
// 1098 -> 1091 at 98.4-10 (2026-12-21): the OAuth capture, its registration, the login seam and its install, the user agent helper, the capture oracle and their tests are deleted; `testUtils/ipcViews.ts`, the helper only the deleted capture test imported, goes too; measured 1091.
const SCANNED_FILES_FLOOR = 1083 // 1084 -> 1083 (98.5-04, 2026-12-22: `meta/captureShellScrollback.ts` and its test are deleted with the sidecar diagnostic they watched; measured 1083); // 1086 -> 1084 (98.5-04, 2026-12-22: 98.5-01 deleted `sidecar.rs`, `shell_state.rs` and `sidecar_served_ledger.rs`, 98.5-02 `rust_dispatch.rs`, `scan_dispatch.rs`, `steamfiles_dispatch.rs` and `store_dispatch.rs`; measured 1084); // 1091 -> 1086 (98.4-11, 2026-12-21: the boot-step modules (releases, the wine releases listener, the app-folder step), the wine manager and Epic sign-in shims and the boot jobs recorder are deleted; measured 1086); // 1129 -> 1104 (98.4-08, 2026-12-21: protocol.ts, the TS store routers, the Steam router and launch shims, the save and library shims and the schedules they fed are deleted; measured 1104)

function walk(dir: string, out: string[]): void {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === 'node_modules' || e.name === '__tests__') continue
    // meta/__tests__/runTsSignals.test.ts writes meta/runTs.__probe__.cjs for a moment; a scan that
    // lists the file and then reads it after the unlink died with ENOENT under full-suite load.
    if (e.name.includes('.__probe__.')) continue
    if (/\.test\.(ts|tsx)$/.test(e.name)) continue
    const full = join(dir, e.name)
    if (e.isDirectory()) walk(full, out)
    else if (/\.(ts|tsx|cjs|js|rs)$/.test(e.name)) out.push(full)
  }
}

/** Block comments, then whole-line `//` comments (Rust `///` and `//!` docs included). */
const stripComments = (src: string): string =>
  src
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .split('\n')
    .filter((l) => !/^\s*\/\//.test(l))
    .join('\n')

const SPECIFIER =
  /(?:from\s*|require\(\s*|import\(\s*|mock\(\s*|import\s+)['"]([^'"]+)['"]/g

const DELETED_FILES = new Set(DELETED_MODULES)

/** The repo-relative deleted path a specifier reaches, or null. */
function deletedTarget(spec: string, fromRel: string): string | null {
  const base = spec.startsWith('.')
    ? resolve(ROOT, dirname(fromRel), spec)
    : join(ROOT, 'src', spec)
  const rel = relative(ROOT, base)
  for (const dir of DELETED_DIRS) {
    if (rel === dir || rel.startsWith(`${dir}/`)) return rel
  }
  for (const candidate of [rel, `${rel}.ts`, `${rel}.tsx`, `${rel}/index.ts`]) {
    if (DELETED_FILES.has(candidate)) return candidate
  }
  return null
}

const findHits = (src: string, rel: string): string[] => {
  const code = stripComments(src)
  const hits = FORBIDDEN.filter(({ re }) => re.test(code)).map(
    ({ name }) => name
  )
  if (!rel.endsWith('.rs')) {
    for (const m of code.matchAll(SPECIFIER)) {
      const target = deletedTarget(m[1] ?? '', rel)
      if (target) hits.push(`import of deleted ${target}`)
    }
  }
  return hits
}

describe('steam install port complete (Phase 90.1 SC2, SC4)', () => {
  const files: string[] = []
  walk(join(ROOT, 'src'), files)
  walk(join(ROOT, 'meta'), files)
  walk(join(ROOT, 'src-tauri/src'), files)
  const scanned = files.filter((f) => f !== SELF)

  it.each(DELETED)('%s stays deleted', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(false)
  })

  it('no deleted module is imported and no forbidden symbol remains in non-test source (comments stripped)', () => {
    const hits: string[] = []
    for (const f of scanned) {
      const rel = relative(ROOT, f)
      for (const needle of findHits(readFileSync(f, 'utf8'), rel))
        hits.push(`${rel}: ${needle}`)
    }
    expect(hits).toEqual([])
  })

  it('the scan can fail: a forbidden symbol or deleted import in code is caught, the same in a comment is not', () => {
    const at = `${STEAM}/a.ts`
    expect(
      findHits('pub(crate) struct ShellJobHost {}', 'src-tauri/src/x.rs')
    ).toContain('ShellJobHost')
    expect(
      findHits(
        "import { RUST_DEPOT_JOB_RUN } from 'common/types/sidecarTransport'",
        'src/backend/a.ts'
      )
    ).toContain('a retired depot job channel constant')
    expect(
      findHits(
        "rust.requestRustInvoke('depot_job_run', [])",
        'src/backend/a.ts'
      )
    ).toContain('retired channel literal depot_job_run')
    expect(findHits("send('depotJobEvent', ev)", 'src/backend/a.ts')).toContain(
      'callback channel depotJobEvent'
    )
    // Imports resolve against the importing file: relative, deep, baseUrl and mock specifiers all convict.
    expect(findHits("import { plan } from './depot/plan'", at)).toContain(
      `import of deleted ${STEAM}/depot/plan`
    )
    expect(findHits("import x from '../steam/updateDetection'", at)).toContain(
      `import of deleted ${STEAM}/updateDetection.ts`
    )
    expect(
      findHits(
        "jest.mock('backend/storeManagers/steam/depotRust/install')",
        'src/backend/x.ts'
      )
    ).toContain(`import of deleted ${STEAM}/depotRust/install`)
    expect(
      findHits("import { r } from './depot'", at).some((h) =>
        h.startsWith('import of deleted')
      )
    ).toBe(true)
    // A same-named module somewhere else is not the deleted one.
    expect(
      findHits("import x from './updateDetection'", 'src/backend/other/a.ts')
    ).toEqual([])
    expect(
      findHits(
        '// ShellJobHost and depot_job_run were retired in 90.1-27\n/* registerDepotHostFlows */\n/// RUST_DEPOT_JOB_RUN',
        'src/backend/a.ts'
      )
    ).toEqual([])
  })

  it.each(KEPT)('%s is kept', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(true)
  })

  it('seventeen golden families carry a MANIFEST.json, and every family directory on disk is one of them', () => {
    const manifests = KEPT.filter((p) => p.endsWith('/MANIFEST.json'))
    expect(manifests).toHaveLength(17)
    const onDisk = readdirSync(join(ROOT, GOLDEN), { withFileTypes: true })
      .filter((e) => e.isDirectory())
      .map((e) => `${GOLDEN}/${e.name}/MANIFEST.json`)
      .sort()
    expect(onDisk).toEqual([...manifests].sort())
  })

  it('the generated contract names no retired depot job channel (90 P-11: proven from the contract)', () => {
    const contract = readFileSync(
      join(ROOT, 'src-tauri/src/ipc_contract.rs'),
      'utf8'
    )
    for (const c of RETIRED_CHANNELS) expect(contract).not.toContain(c)
    expect(contract).not.toMatch(
      /\bDepot(JobRun|JobCancel|Finalize|ManifestSummary)\b/
    )
    // Anti-vacuity: the file is the contract, with a kept channel in it (98.3-15 retired the last steaminstall one; 98.4-12 retired the
    // last steamlaunch ones, so the download queue's enqueue and info stand in).
    expect(contract).toContain('"downloads_enqueue"')
    expect(contract).toContain('"downloads_info"')
  })

  it('anti-vacuity: the walk scanned a real tree, the shell included', () => {
    assertAtOrAboveFloor(
      'steamInstallPortComplete files',
      scanned.length,
      SCANNED_FILES_FLOOR
    )
    expect(scanned.some((f) => f.endsWith('depot_dispatch.rs'))).toBe(true)
  })

  it('empty-input (D-05): an empty directory walks no files and fails the scan floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'steam-install-port-complete-'))
    try {
      const found: string[] = []
      walk(dir, found)
      expect(found).toHaveLength(0)
      expect(() =>
        assertAtOrAboveFloor(
          'steamInstallPortComplete files',
          found.length,
          SCANNED_FILES_FLOOR
        )
      ).toThrow(/steamInstallPortComplete files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})

/**
 * The crate's own source rules (Nyquist, 90.1-13 T1 and 90.1-02 T2), scanned comments stripped over
 * `gamelib-steaminstall/src` only (its tests may call anything):
 *
 * - no `remove_dir_all`: every removal goes through `SafetyOps` (T-90.1-32);
 * - no `asyncapi::block_on` and no steamcm sync facade: CM futures go through `asyncapi::call_blocking`
 *   (T-90.1-05). A tokio runtime's own `block_on` on a thread the crate spawned (install.rs's shutdown
 *   watch) is neither, so the rule names the steamcm paths, not every `block_on(`.
 */
const CRATE_FORBIDDEN: readonly Forbidden[] = [
  { name: 'remove_dir_all', re: /\bremove_dir_all\b/ },
  { name: 'asyncapi::block_on', re: /\basyncapi::block_on\b/ },
  {
    name: 'asyncapi block_on import',
    re: /\basyncapi::\{[^}]*\bblock_on\b/
  },
  { name: 'steamcm sync facade', re: /\bfacade::/ },
  {
    name: 'steamcm sync facade import',
    re: /\bgamelib_steamcm::(?:facade\b|\{[^}]*\bfacade\b)/
  }
]

const crateHits = (src: string): string[] => {
  const code = stripComments(src)
  return CRATE_FORBIDDEN.filter(({ re }) => re.test(code)).map(
    ({ name }) => name
  )
}

describe('gamelib-steaminstall source rules (90.1-13 T1, 90.1-02 T2)', () => {
  const crateFiles: string[] = []
  walk(join(ROOT, CRATE, 'src'), crateFiles)

  it('no remove_dir_all, asyncapi::block_on or steamcm sync facade in the crate source (comments stripped)', () => {
    const hits: string[] = []
    for (const f of crateFiles) {
      for (const h of crateHits(readFileSync(f, 'utf8')))
        hits.push(`${relative(ROOT, f)}: ${h}`)
    }
    expect(hits).toEqual([])
  })

  it('anti-vacuity: the crate walk read its real source, the modules the rules guard included', () => {
    // 30 .rs files under src/ at 90.1-28 (2026-12-04).
    assertAtOrAboveFloor('steaminstall crate src files', crateFiles.length, 30)
    for (const m of ['delete.rs', 'uninstall.rs', 'prod.rs', 'host.rs'])
      expect(crateFiles.some((f) => f.endsWith(`/src/${m}`))).toBe(true)
  })

  it('the crate scan can fail: planted calls are caught, the same in comments is not', () => {
    expect(crateHits('std::fs::remove_dir_all(&dir)?;')).toContain(
      'remove_dir_all'
    )
    expect(crateHits('use std::fs::{remove_dir_all, read};')).toContain(
      'remove_dir_all'
    )
    expect(
      crateHits('let r = asyncapi::block_on(asyncapi::licenses(lease));')
    ).toContain('asyncapi::block_on')
    expect(
      crateHits('use gamelib_steamcm::asyncapi::{block_on, licenses};')
    ).toContain('asyncapi block_on import')
    expect(
      crateHits('let v = gamelib_steamcm::facade::licenses(lease_id);')
    ).toContain('steamcm sync facade')
    expect(crateHits('use gamelib_steamcm::{asyncapi, facade};')).toContain(
      'steamcm sync facade import'
    )
    // Legal shapes: call_blocking, and a runtime's own block_on.
    expect(
      crateHits(
        'asyncapi::call_blocking(async move { r });\nrt.block_on(token.run_until_cancelled(ended));'
      )
    ).toEqual([])
    expect(
      crateHits(
        '//! Nothing calls the sync facade or `asyncapi::block_on`\n/// no remove_dir_all here\n/* facade::x */'
      )
    ).toEqual([])
  })
})
