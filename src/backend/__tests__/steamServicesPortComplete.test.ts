/**
 * Phase 90 deletion gate (SC3, D-08, D-22): the Steam session, sign-in, token store, anonymous client, Refresh, auth
 * trigger, client setup and configure gate live only in Rust (`crates/gamelib-steamsvc`, driven through `steamsvc_*`
 * rustInvoke channels). Fails if a deleted TS file comes back, if a forbidden symbol reappears in non-test source, if a
 * rustInvoke channel that carried session policy or a token (P-11) is registered again, or if a kept path (the crate, its
 * golden manifests, the scheduled shim layer) goes missing.
 *
 * The shape is `steamCmPortComplete.test.ts`'s (Phase 79): DELETED, `spec()`, FORBIDDEN, KEPT, SELF, a scan floor and a
 * planted empty walk that fails (82 D-05). The scheduled shim layer under `steam/session/` is not forbidden: it is the
 * thin TS the later phases call until their own slice ports, and `steamServicesShimSchedule.test.ts` owns its rows.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join, relative } from 'path'

const ROOT = join(__dirname, '..', '..', '..')
const STEAM = 'src/backend/storeManagers/steam'
const SVC_CRATE = 'src-tauri/crates/gamelib-steamsvc'
const GOLDEN = `${SVC_CRATE}/tests/fixtures/golden`

/** Every path SC3 deletes by name. `cm/` is a directory: its five modules and its tests are each listed, and the directory too. */
const DELETED = [
  `${STEAM}/user.ts`,
  `${STEAM}/userSignIn.ts`,
  `${STEAM}/userSignInState.ts`,
  `${STEAM}/userRedeem.ts`,
  `${STEAM}/userTypes.ts`,
  `${STEAM}/authTrigger.ts`,
  `${STEAM}/tokenStore.ts`,
  `${STEAM}/rustSession.ts`,
  `${STEAM}/logonVerdict.ts`,
  `${STEAM}/anonymousClient.ts`,
  `${STEAM}/clientSetup.ts`,
  `${STEAM}/cm`,
  `${STEAM}/cm/SteamCmClient.ts`,
  `${STEAM}/cm/RustCmClient.ts`,
  `${STEAM}/cm/liveLeaseClient.ts`,
  `${STEAM}/cm/rustSteamCm.ts`,
  `${STEAM}/cm/RustAnonClient.ts`,
  `${STEAM}/cm/steamCmTypes.ts`,
  `${STEAM}/cm/__tests__/RustCmClient.test.ts`,
  `${STEAM}/cm/__tests__/steamcmGolden.test.ts`,
  `${STEAM}/library/refresh.ts`,
  `${STEAM}/library/rustRefresh.ts`,
  `${STEAM}/library/macSteamPathFlag.ts`,
  'src/backend/sidecar/steamCmConfigGate.ts',
  // 98.3-14 (2026-12-21): the lease side of the session shim and the two Steam sign-in frame listeners.
  `${STEAM}/session/signInFrames.ts`,
  `${STEAM}/session/leaseClient.ts`,
  `${STEAM}/session/steamCmTypes.ts`,
  `${STEAM}/session/sessionTypes.ts`,
  `${STEAM}/session/__tests__/signInFrames.test.ts`,
  `${STEAM}/session/__tests__/leaseClient.test.ts`
]

// Module specifiers are matched as import/require/mock specifiers, so a word that is also a manager id or a boot step name
// (`steam-user`) does not convict on its own.
const spec = (name: string): RegExp =>
  new RegExp(
    `(?:from\\s*|require\\(\\s*|import\\(\\s*|mock\\(\\s*)['"]${name}(?:/[^'"]*)?['"]`
  )

/** The 21 rustInvoke channels P-11 retired: each carried a Steam refresh token or a session decision. */
const RETIRED_CHANNEL_CONSTANTS = [
  'RUST_STEAMCM_SESSION_ACQUIRE',
  'RUST_STEAMCM_SESSION_ACQUIRE_OPEN',
  'RUST_STEAMCM_SESSION_ENSURE_CONNECTED',
  'RUST_STEAMCM_SESSION_STATUS',
  'RUST_STEAMCM_SESSION_LOGOUT',
  'RUST_STEAMCM_SESSION_SHUTDOWN',
  'RUST_STEAMCM_LICENSES',
  'RUST_STEAMCM_PERSONAS',
  'RUST_STEAMCM_REDEEM_KEY',
  'RUST_STEAMCM_OWNED_APPS',
  'RUST_STEAMCM_MAC_OWNED_APPS',
  'RUST_STEAMCM_REFRESH',
  'RUST_STEAMCM_CONFIGURE',
  'RUST_STEAMCM_WRAP_RESTORE_IF_OWED',
  'RUST_STEAMCM_ANON_CLOSE',
  'RUST_STEAMCM_SIGNIN_CANCEL',
  'RUST_STEAMCM_SIGNIN_CREDENTIALS_START',
  'RUST_STEAMCM_SIGNIN_GUARD_SUBMIT',
  'RUST_STEAMCM_SIGNIN_QR_START',
  'RUST_STEAMCM_SIGNIN_STATUS',
  'RUST_STEAMLIB_APPLY_REFRESH'
]

/** The wire and backend layers: a `refreshToken:` key there is a token headed for (or back from) rustInvoke. */
const isWireSource = (rel: string): boolean =>
  rel.startsWith('src/backend/') ||
  rel.startsWith('src/common/types/ipc/') ||
  rel === 'src/common/types/sidecarTransport.ts'

interface Forbidden {
  name: string
  re: RegExp
  /** Repo-relative path filter; absent means every scanned file. */
  scope?: (rel: string) => boolean
}

const FORBIDDEN: readonly Forbidden[] = [
  { name: 'class SteamUser', re: /\bclass\s+SteamUser\b/ },
  { name: 'createSteamUser', re: /\bcreateSteamUser\b/ },
  { name: 'RustCmSession', re: /\bRustCmSession\b/ },
  { name: 'createSteamAuthTrigger', re: /\bcreateSteamAuthTrigger\b/ },
  { name: 'createAnonymousClient', re: /\bcreateAnonymousClient\b/ },
  { name: 'createTokenStoreSlot', re: /\bcreateTokenStoreSlot\b/ },
  { name: 'createSteamSignInState', re: /\bcreateSteamSignInState\b/ },
  { name: 'createSteamCmConfigGate', re: /\bcreateSteamCmConfigGate\b/ },
  { name: 'reportLogonVerdict', re: /\breportLogonVerdict\b/ },
  { name: 'startQRLogin', re: /\bstartQRLogin\b/ },
  { name: 'startCredentialLogin', re: /\bstartCredentialLogin\b/ },
  { name: 'submitSteamGuardCode', re: /\bsubmitSteamGuardCode\b/ },
  { name: 'startGuidedClientInstall', re: /\bstartGuidedClientInstall\b/ },
  { name: 'syncOwnedLibraryRust', re: /\bsyncOwnedLibraryRust\b/ },
  { name: 'buildRustRefreshInputs', re: /\bbuildRustRefreshInputs\b/ },
  { name: 'SidecarKeyringTokenStore', re: /\bSidecarKeyringTokenStore\b/ },
  { name: 'DevVaultTokenStore', re: /\bDevVaultTokenStore\b/ },
  { name: 'steam-user', re: spec('steam-user') },
  { name: 'steam-session', re: spec('steam-session') },
  {
    name: 'a retired channel constant',
    re: new RegExp(`\\b(?:${RETIRED_CHANNEL_CONSTANTS.join('|')})\\b`)
  },
  // The token never crosses to TypeScript (T-90-49): no object key `refreshToken:` in the code that talks to rustInvoke.
  {
    name: 'refreshToken: (object key)',
    re: /\brefreshToken\s*:/,
    scope: isWireSource
  }
]

const KEPT = [
  // The gamelib-steamsvc crate and the ten golden families' manifests (the Rust replays read them).
  `${SVC_CRATE}/Cargo.toml`,
  ...[
    'client_setup',
    'probe',
    'redeem',
    'refresh',
    'session',
    'signin_credentials',
    'signin_qr',
    'signout',
    'token',
    'trigger'
  ].map((family) => `${GOLDEN}/${family}/MANIFEST.json`),
  // The gamelib-steamcm crate, its fixtures and the CLI stay: the crate ops serve the CLI and the in-process callers.
  'src-tauri/crates/gamelib-steamcm/Cargo.toml',
  'src-tauri/crates/gamelib-steamcm/tests/fixtures/invocations.json',
  'src-tauri/crates/gamelib-steamcm/tests/fixtures/expected.json',
  'src-tauri/crates/gamelib-steamcm/tests/fixtures/rust-results.json',
  'src-tauri/crates/gamelib-steamcm-cli/Cargo.toml',
  'meta/gamelibSteamcmCli.ts',
  // The scheduled shim layer (D-07) and the types the survivors still use: each is a row in steamServicesShimSchedule.
  `${STEAM}/session/sessionShim.ts`,
  `${STEAM}/session/steamsvcShims.ts`,
  `${STEAM}/session/authTriggerShim.ts`,
  'src/backend/sidecar/tokenStoreTypes.ts'
]

// This file names every forbidden symbol by design.
const SELF = join(__dirname, 'steamServicesPortComplete.test.ts')

/**
 * Floor on files scanned (D-05): the walk read 1,295 non-test .ts/.tsx/.cjs/.js files under src and meta (self excluded) when
 * measured at 90-19, so the floor sits a margin under it. Never lower.
 */
// 97.3-09: 1200 -> 1171, the exact 29 files the walk lost (1211 -> 1182) when the TS bridge launch head and its closure were
// deleted; the margin under the measurement is unchanged. Not lowered to turn a run green.
// 97.3-14: 1171 -> 1143, measured after the DRM / overlay / bridge-runtime closure left.
// 97.3-16: 1143 -> 1140, engineSync.ts, selectionView.ts, offlineRefusal.ts and their tests deleted; measured 1140.
// 92.3-18: 1140 -> 1136, nile games.ts, library.ts, user.ts and setup.ts (and their tests and the other nile files) deleted; measured 1136.
// 92.3-19: 1136 -> 1127, the six `signInProbe/` modules, `boundedOutputCapture.ts`, `gogrust/auth.ts`, `humbleSignIn.ts` and the tests of this plan's deletions leave the walk; measured 1127.
// 92.3-20: 1127 -> 1119, the Launcher's dead modules (launchAdapters, builders, prepare, knownFixLaunchReply, recentGames and the config stores) and their tests leave the walk; measured 1119.
// 1119 -> 1110 at Phase 93 plan 93-21 (2026-12-17): the plan deleted nine production files (backend/downloadmanager/ downloadqueue.ts,
// finishedList.ts, installStallWatchdog.ts, stores.ts and utils.ts, updateElement.ts moved, launchrust/knownFixes.ts and the three store flows.ts); measured 1110.
// 1110 -> 1106 at Phase 93 plan 93-22 (2026-12-17): the four progress listener modules are deleted; measured 1106.
// 1106 -> 1103 at the merge of main into 97.3 (2026-12-18): 97.3-18 deleted the 3 non-test files of testUtils/steamBridgeOracle; measured 1103.
// 1103 -> 1101 at Phase 98 plan 98-01 (2026-12-18): `clipboardFlowRegistration.ts`, `appManagement.ts` and their two tests leave the walk (net of
// 98-04's onlineMonitorOracle harness and its test, which joined it first); measured 1101.
// 1101 -> 1099 at Phase 98 plan 98-05 (2026-12-18): `sidecar/devEpicCookieSweepRegistration.ts` and `constants/urls.ts` deleted; measured 1099.
// 1099 -> 1096 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts`, `utils/openDialog.ts` and `ipcSchemas/dialogClipboard.test.ts` deleted; measured 1096.
// 1096 -> 1095 at Phase 98 plan 98-06 (2026-12-18): `dialog/displayAck.ts` deleted; measured 1095.
// 1095 -> 1093 at Phase 98 plan 98-07 (2026-12-18): the plan's deletions this walk reads (`storeEmbedFlowRegistration.ts`, `storeEmbedSeam.ts` and their tests; the oracle files it added and removed within the plan net out); measured 1093.
// 1093 -> 1091 at Phase 98 plan 98-08 (2026-12-18): the plan's deletions this walk reads (`utils/filesystem/{index,unix,windows}.ts` and their two tests, `checkDiskSpace` being a native `app-shell` invoke; the oracle files it added net out against the ones it removed); measured 1091.
// 1091 -> 1089 at Phase 98 plan 98-09 (2026-12-18): the onlineMonitorOracle harness and its test, plus src/common/types/ipc/mainProcess.ts, deleted; measured 1089.
// 1089 -> 1088 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 1088.
// 1088 -> 1087 at Phase 98 plan 98-10 (2026-12-18): `gamedetails/overrides.ts`, `info/gameOverrides.ts` and `info/__tests__/gameOverrides.test.ts` deleted (this walk reads the whole tree) and the oracle's harness and test added; measured 1087.
// 1087 -> 1086 at Phase 98 plan 98-12 (2026-12-18): `testUtils/gameDetailsOracle/harness.ts` and its test deleted (every game channel is native); measured 1086.
// 1086 -> 1085 at Phase 98.1 plan 98.1-17 (2026-12-19): `sidecar/settingsFlowRegistration.ts`, `common/types/ipc/settings.ts`, their suites and
// `engineOverrideWriteGuard.test.ts` deleted (every settings channel is native); measured 1085.
// 1085 -> 1080 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 1080.
// 1080 -> 1077 at 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts`, `utils/helperBinaries/index.ts` and `gogrust/presenceShims.ts` deleted (the four runner channels are native); measured 1077.
// 1077 -> 1076 at 98.1-14 (2026-12-19): `testUtils/wineFactsOracle/harness.ts` is deleted with the recorder's last cases (`callTool` is native); measured 1076.
// 1076 -> 1072 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 1072.
// 1072 -> 1069 at 98.1-15 (2026-12-19): `sidecar/shortcutsResolvers.ts`, `common/types/ipc/shortcuts.ts` and the
// recorder's harness deleted (the six shortcut channels are native); measured 1069.
// 98.2-01 (2026-12-19): 1069 -> 1068, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 1068.
// 98.2-11 (2026-12-19): lowered to the measured count after the TS uninstall files were deleted.
// 98.2-13 (2026-12-19): 1065 -> 1063 with the TS import deletions (measured 1063).
// 98.2-16 (2026-12-20): 1063 -> 1061, `refreshShim.ts` and its test are deleted (measured 1061).
// 98.2-20 (2026-12-20): moveNative.ts, bridgeScan.ts, installReconcile.ts and their two recorders are deleted; 1061 -> 1057, measured 1057.
// 98.2-22 (2026-12-20): the TS update check (`utils/checkGameUpdates.ts`, `sidecar/installFlowRegistration.ts`) is deleted with the `install.ts` contract part, with `downloads/updateElement.ts` (its last caller was `autoUpdate`), and `autoUpdateAttempts.ts` and `mirror/updateShims.ts`; 1057 -> 1051, measured 1051.
// 1051 -> 1047 at Phase 98.2 plan 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their
// tests are deleted. Measured 1047.
// 1047 -> 1045 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` and `common/types/ipc/shellFiles.ts` are deleted; measured 1045.
// 98.3-03 (2026-12-21): 1045 -> 1044, modules deleted with the three small Steam bridge channels; measured 1044.
// 98.3-07 (2026-12-21): 1044 -> 1043, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 1043.
// 98.3-08 (2026-12-21): 1043 -> 1042, `bridgeMaintenanceDriver.ts` is deleted (Verify is native); measured 1042.
// 98.3-10 (2026-12-21): 1042 -> 1034, the TS Stop surface and its recorder are deleted with their tests (`kill` is native); measured 1034.
// 98.3-12 (2026-12-21): 1034 -> 1026, the TS 32-bit recovery is deleted with its tests; measured 1026.
// 98.3-13 (2026-12-21): 1026 -> 1013, the TS bridge install route is deleted with its tests; measured 1013.
// 98.3-14 (2026-12-21): 1013 -> 1008, the lease side of the session shim and the two Steam sign-in listeners are deleted with their tests; measured 1008.
// 98.3-16 (2026-12-21): 1008 -> 999, five non-test files are deleted (the carry-forward dead bridge and ACF TypeScript); measured 999.
// 971 -> 965 at 98.4-09 (2026-12-21): `appShellFlowRegistration.ts`, the app-shell helpers only it kept alive (`appshell/`, `testShellState.ts`, `appShellOracle/`, `launchrust/funnel.ts`) and their tests are deleted; measured 965.
// 965 -> 957 at 98.4-10 (2026-12-21): the OAuth capture, its registration, the login seam and its install, the user agent helper, the capture oracle and their tests are deleted; `testUtils/ipcViews.ts`, the helper only the deleted capture test imported, goes too; measured 957.
const SCANNED_FILES_FLOOR = 951 // 957 -> 951 (98.4-11, 2026-12-21: the boot-step modules (releases, the wine releases listener, the app-folder step), the wine manager and Epic sign-in shims and the boot jobs recorder are deleted; measured 951); // 999 -> 971 (98.4-08, 2026-12-21: protocol.ts, the TS store routers, the Steam router and launch shims, the save and library shims and the schedules they fed are deleted; measured 971)

function walk(dir: string, out: string[]): void {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === 'node_modules' || e.name === '__tests__') continue
    // meta/__tests__/runTsSignals.test.ts writes meta/runTs.__probe__.cjs for a moment; a scan that
    // lists the file and then reads it after the unlink died with ENOENT under full-suite load.
    if (e.name.includes('.__probe__.')) continue
    const full = join(dir, e.name)
    if (e.isDirectory()) walk(full, out)
    else if (/\.(ts|tsx|cjs|js)$/.test(e.name)) out.push(full)
  }
}

const stripComments = (src: string): string =>
  src
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .split('\n')
    .filter((l) => !/^\s*\/\//.test(l))
    .join('\n')

const findHits = (src: string, rel: string): string[] => {
  const code = stripComments(src)
  return FORBIDDEN.filter(
    ({ re, scope }) => (!scope || scope(rel)) && re.test(code)
  ).map(({ name }) => name)
}

describe('steam services port complete (Phase 90 SC3)', () => {
  const files: string[] = []
  walk(join(ROOT, 'src'), files)
  walk(join(ROOT, 'meta'), files)
  const scanned = files.filter((f) => f !== SELF)

  it.each(DELETED)('%s stays deleted', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(false)
  })

  it('no forbidden Steam session symbol remains in non-test source (comments stripped)', () => {
    const hits: string[] = []
    for (const f of scanned) {
      const rel = relative(ROOT, f)
      for (const needle of findHits(readFileSync(f, 'utf8'), rel))
        hits.push(`${rel}: ${needle}`)
    }
    expect(hits).toEqual([])
  })

  it('the scan can fail: a forbidden symbol in code is caught, the same symbol in a comment is not', () => {
    expect(findHits('export class SteamUser {}', 'src/backend/a.ts')).toContain(
      'class SteamUser'
    )
    expect(
      findHits(
        "import { RUST_STEAMCM_SESSION_ACQUIRE } from 'common/types/sidecarTransport'",
        'src/backend/a.ts'
      )
    ).toContain('a retired channel constant')
    expect(
      findHits("import SteamUser from 'steam-user'", 'src/backend/a.ts')
    ).toContain('steam-user')
    // The wire scope: a `refreshToken:` key convicts in the backend and the ipc layer, not in the frontend or a type file.
    expect(findHits('send({ refreshToken: t })', 'src/backend/a.ts')).toContain(
      'refreshToken: (object key)'
    )
    expect(
      findHits('send({ refreshToken: t })', 'src/common/types/steam.ts')
    ).toEqual([])
    expect(
      findHits(
        '// SteamUser.startQRLogin was deleted in 90-19\n/* createSteamUser */',
        'src/backend/a.ts'
      )
    ).toEqual([])
  })

  it.each(KEPT)('%s is kept', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(true)
  })

  it('ten golden families carry a MANIFEST.json', () => {
    expect(KEPT.filter((p) => p.endsWith('/MANIFEST.json'))).toHaveLength(10)
  })

  it('no generated contract args struct names a refresh token (T-90-58)', () => {
    const contract = readFileSync(
      join(ROOT, 'src-tauri/src/ipc_contract.rs'),
      'utf8'
    )
    expect(contract).not.toMatch(/refresh_token|refreshToken/)
    // Anti-vacuity: the file is the contract, not an empty read.
    expect(contract).toMatch(
      /pub\(crate\) struct SteamsvcNoteAuthTriggerArgs\b/
    )
    // 98.2-16: the refresh args left the wire for the hand-kept decoders, which the same rule covers.
    const decoders = readFileSync(
      join(ROOT, 'src-tauri/src/inprocess_args.rs'),
      'utf8'
    )
    expect(decoders).not.toMatch(/refresh_token|refreshToken/)
    expect(decoders).toMatch(/pub\(crate\) struct SteamsvcRefreshArgs\b/)
  })

  it('anti-vacuity: the walk scanned a real tree', () => {
    assertAtOrAboveFloor(
      'steamServicesPortComplete files',
      scanned.length,
      SCANNED_FILES_FLOOR
    )
  })

  it('empty-input (D-05): an empty directory walks no files and fails the scan floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'services-port-complete-'))
    try {
      const found: string[] = []
      walk(dir, found)
      expect(found).toHaveLength(0)
      expect(() =>
        assertAtOrAboveFloor(
          'steamServicesPortComplete files',
          found.length,
          SCANNED_FILES_FLOOR
        )
      ).toThrow(/steamServicesPortComplete files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
