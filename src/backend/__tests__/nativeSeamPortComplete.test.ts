/**
 * Phase 83 D-05 deletion gate for the Rust native seam: the `*PortComplete` template, derived from
 * `nativeChannels.json` so every later slice is covered without editing this file.
 *
 * For every native channel in the manifest:
 *   - no TypeScript registration survives (`ipcMain`/`ipc` handle/on/once, `addHandler`,
 *     `addListener`, `handleTyped(deps.ipc, ...)` with the channel as a string literal), and
 *   - no zod key survives in a `src/common/types/ipc/*.ts` domain file (the typing-only
 *     `native.ts` declares the channels on purpose and is the one exclusion).
 * For every slice:
 *   - no `GAMELIB_<SLICE>` text survives in src/, meta/ or src-tauri/src, matched as a whole word.
 *     D-05: no rollback flag exists for these channels, and none is built. A later slice that
 *     needs one records a named window in its plan and adds an explicit exemption here
 *     (`FLAG_EXEMPTIONS`; empty since plan 85-21 deleted the store slice's Phase 85 D-01 flag).
 * The intended survivors still exist, the walk reads at least a floor of files, and self-tests
 * prove the scan can fail.
 *
 * Limit: a registration through a constant (`addHandler(NAME, ...)`) is not matched here; the
 * ownership census (`sidecar/__tests__/nativeChannelOwnership.test.ts`) resolves constants.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  domainSources,
  parseDomainFile
} from 'backend/testUtils/ipcDomainParse'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join, relative } from 'path'

const ROOT = join(__dirname, '..', '..', '..')

interface Manifest {
  channels: Record<string, { slice: string }>
}

const manifest = JSON.parse(
  readFileSync(
    join(ROOT, 'src', 'common', 'types', 'ipc', 'nativeChannels.json'),
    'utf8'
  )
) as Manifest

const channelSlice = Object.entries(manifest.channels).map(
  ([name, spec]) => [name, spec.slice] as const
)
const slices = [...new Set(channelSlice.map(([, slice]) => slice))].sort()

/** `app-shell` -> `GAMELIB_APP_SHELL`, the flag name a rollback switch for the slice would take. */
const flagFor = (slice: string): string =>
  `GAMELIB_${slice.toUpperCase().replace(/-/g, '_')}`

/**
 * Slices whose rollback flag may survive, each with its named window. EXACT: a self-test below
 * fails on any other entry. Empty: the one window (the store slice, Phase 85 D-01) closed when plan
 * 85-21 deleted its flag after the phase's live gate.
 */
const FLAG_EXEMPTIONS: Record<string, string> = {}

/**
 * True when `src` names `flag` as a whole word. The store slice's flag is a prefix of two names that
 * legitimately stay (`<flag>_BOOT`, 85-09, and the `[<flag>_LAZY_MISS]` marker), so a substring
 * match would report them; `_` is a word character, so `\b` does not split them.
 */
const namesFlag = (src: string, flag: string): boolean =>
  new RegExp(`\\b${flag}\\b`).test(src)

// Modules the TS side keeps after the first slice (D-05): the sidecar's own URL policy and the host seams.
// 88.1-18: `utils/systeminfo/heroicVersion.ts` left this list with the TS system-information tree (nothing
// imported it; `host/appInfo.ts` reads the version itself), so no sidecar consumer reads a version helper any more.
const KEPT = [
  'src/backend/sidecar/openPolicy.ts',
  'src/backend/host/appInfo.ts',
  'src/backend/host/openExternal.ts'
]

// This file builds every forbidden pattern by design; native.ts declares the channels on purpose.
const SELF = join(__dirname, 'nativeSeamPortComplete.test.ts')
const NATIVE_TYPES = join(ROOT, 'src', 'common', 'types', 'ipc', 'native.ts')

/**
 * Floor on files scanned (D-05). Measured 2026-11-20 (83-05) over src/, meta/ and src-tauri/src:
 * 1381 files (1322 TS, 59 Rust, excluding this file and native.ts); the floor is that minus a
 * margin of 100. Never lower it to make a red run green.
 *
 * 1281 -> 1252 at Phase 97.3 plan 97.3-09: the plan deleted exactly 29 files this walk read (the TS bridge launch head, its
 * direct-launch arm, their exclusive closure, the anonymous PICS client and the recorders and rigs that drove them); the walk
 * read 1301 before and 1272 after, 20 over the floor each time.
 */
// 1252 -> 1233 at Phase 97.3 plan 97.3-14: measured after the DRM / overlay / bridge-runtime closure left (the walk read 1233).
// 1233 -> 1230 at 97.3-16: the three files above and their three tests are deleted; measured, the walk reads 1230.
// 1230 -> 1221 at 92.3-19: the sign-in probe tree, `boundedOutputCapture.ts`, `gogrust/auth.ts`, `humbleSignIn.ts` and their tests are deleted; measured, the walk reads 1221.
// 1221 -> 1213 at 92.3-20 (2026-12-17): the Launcher's dead modules, the config stores, `launcherOverlayCensus.test.ts` and the tests of this plan's deletions leave the walk; measured 1213.
// 1213 -> 1212 at Phase 93 plan 93-21 (2026-12-17): the TS download queue, its oracle, the store `flows.ts` shims and their tests leave the walk (net of the moved and new files); measured 1212.
// 1212 -> 1208 at Phase 93 plan 93-22 (2026-12-17): the four progress listener modules are deleted; measured 1208.
// 1208 -> 1205 at the merge of main into 97.3 (2026-12-18): 97.3-18 deleted the 3 non-test files of testUtils/steamBridgeOracle; measured 1205.
// 1205 -> 1204 at Phase 98 plan 98-01 (2026-12-18): `clipboardFlowRegistration.ts`, `appManagement.ts` and their two tests leave the walk (net of 98-04's
// onlineMonitorOracle harness and its test, which joined it first); measured 1204.
// 1204 -> 1202 at Phase 98 plan 98-05 (2026-12-18): `sidecar/devEpicCookieSweepRegistration.ts` and `constants/urls.ts` deleted; measured 1202.
// 1202 -> 1199 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts`, `utils/openDialog.ts` and `ipcSchemas/dialogClipboard.test.ts` deleted; measured 1199.
// 1199 -> 1198 at Phase 98 plan 98-07 (2026-12-18): the plan's deletions this walk reads (`storeEmbedFlowRegistration.ts`, `storeEmbedSeam.ts` and their tests; the oracle files it added and removed within the plan net out); measured 1198.
// 1198 -> 1197 at Phase 98 plan 98-08 (2026-12-18): the plan's deletions this walk reads (`utils/filesystem/{index,unix,windows}.ts` and their two tests, `checkDiskSpace` being a native `app-shell` invoke; the oracle files it added net out against the ones it removed); measured 1197.
// 1197 -> 1196 at Phase 98 plan 98-09 (2026-12-18): src/backend/testUtils/onlineMonitorOracle/harness.ts and its test deleted (the oracle's goldens stay in the gamelib-app crate); measured 1196.
// 1196 -> 1195 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 1195.
// 1195 -> 1194 at Phase 98 plan 98-12 (2026-12-18): `testUtils/gameDetailsOracle/harness.ts` and its test deleted (every game channel is native); measured 1194.
// 1194 -> 1192 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 1192.
// 1192 -> 1190 at 98.1-11 (2026-12-19): the deleted runner-channel files under the walked roots; measured 1190.
// 1190 -> 1186 at 98.1-14 (2026-12-19): `services/{gameCommandFacts,winetricksTarget}.ts`, `enginewine/toolSettings.ts` and `steam/bridgeWineTools.ts` deleted (the engine and Wine fact assembly has no TS caller); measured 1186.
// 1186 -> 1184 at 98.1-15 (2026-12-19): `sidecar/shortcutsResolvers.ts` and `common/types/ipc/shortcuts.ts` deleted; measured 1184.
// 98.2-01 (2026-12-19): 1184 -> 1183, `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 1183.
// 98.2-13 (2026-12-19): 1183 -> 1182 with the TS import deletions (measured 1182).
// 98.2-20 (2026-12-20): moveNative.ts, bridgeScan.ts, installReconcile.ts and their two recorders are deleted; 1182 -> 1180, measured 1180.
// 98.2-22 (2026-12-20): the TS update check (`utils/checkGameUpdates.ts`, `sidecar/installFlowRegistration.ts`) is deleted, with `downloads/updateElement.ts` (its last caller was `autoUpdate`), and `autoUpdateAttempts.ts` and `mirror/updateShims.ts`; 1180 -> 1175, measured 1175.
// 1175 -> 1172 at Phase 98.2 plan 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their
// tests are deleted. Measured 1172.
// 1172 -> 1171 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` and `common/types/ipc/shellFiles.ts` are deleted; measured 1171.
// 98.3-07 (2026-12-21): 1171 -> 1170, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 1170.
// 98.3-10 (2026-12-21): 1170 -> 1162, the TS Stop surface and its recorder are deleted with their tests (`kill` is native); measured 1162.
// 98.3-12 (2026-12-21): 1162 -> 1155, the TS 32-bit recovery is deleted with its tests; measured 1155.
// 98.3-13 (2026-12-21): 1155 -> 1142, the TS bridge install route is deleted with its tests; measured 1142.
// 98.3-14 (2026-12-21): 1142 -> 1137, the lease side of the session shim and the two Steam sign-in listeners are deleted with their tests; measured 1137.
// 98.3-16 (2026-12-21): 1137 -> 1128, `bridgeVerdict.ts`, `bridgeRoute.ts`, `acfState.ts`, `bridgeBottleLifecycle.ts` and `enginewine/bottles.ts` are deleted; measured 1128.
// 1103 -> 1097 at 98.4-09 (2026-12-21): `appShellFlowRegistration.ts`, the app-shell helpers only it kept alive (`appshell/`, `testShellState.ts`, `appShellOracle/`, `launchrust/funnel.ts`) and their tests are deleted; measured 1097.
// 1097 -> 1090 at 98.4-10 (2026-12-21): the OAuth capture, its registration, the login seam and its install, the user agent helper, the capture oracle and their tests are deleted; `testUtils/ipcViews.ts`, the helper only the deleted capture test imported, goes too; measured 1090.
const SCANNED_FILES_FLOOR = 1082 // 1083 -> 1082 (98.5-04, 2026-12-22: `meta/captureShellScrollback.ts` and its test are deleted with the sidecar diagnostic they watched; measured 1082); // 1085 -> 1083 (98.5-04, 2026-12-22: 98.5-01 deleted `sidecar.rs`, `shell_state.rs` and `sidecar_served_ledger.rs`, 98.5-02 `rust_dispatch.rs`, `scan_dispatch.rs`, `steamfiles_dispatch.rs` and `store_dispatch.rs`; measured 1083); // 1090 -> 1085 (98.4-11, 2026-12-21: the boot-step modules (releases, the wine releases listener, the app-folder step), the wine manager and Epic sign-in shims and the boot jobs recorder are deleted; measured 1085); // 1128 -> 1103 (98.4-08, 2026-12-21: protocol.ts, the TS store routers, the Steam router and launch shims, the save and library shims and the schedules they fed are deleted; measured 1103)

function walk(dir: string, out: string[], ext: RegExp): void {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === 'node_modules' || e.name === '__tests__') continue
    // meta/__tests__/runTsSignals.test.ts writes meta/runTs.__probe__.cjs for a moment; a scan that lists the file and
    // then reads it after the unlink would die with ENOENT under full-suite load (96-26).
    if (e.name.includes('.__probe__.')) continue
    const full = join(dir, e.name)
    if (e.isDirectory()) walk(full, out, ext)
    else if (ext.test(e.name)) out.push(full)
  }
}

const stripComments = (src: string): string =>
  src
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .split('\n')
    .filter((l) => !/^\s*\/\//.test(l))
    .join('\n')

const escapeRe = (s: string): string => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/** True when `src` (comments already stripped) registers `name` as a literal channel. */
function registersChannel(src: string, name: string): boolean {
  const n = escapeRe(name)
  return [
    new RegExp(`(ipcMain|ipc)\\.(handle|on|once)\\(\\s*['"]${n}['"]`),
    new RegExp(`add(Handler|Listener)\\(\\s*['"]${n}['"]`),
    new RegExp(`handleTyped\\(\\s*[\\w.]+\\s*,\\s*['"]${n}['"]`)
  ].some((re) => re.test(src))
}

/** `file: channel` for every surviving registration of one of `names` in `files`. */
function survivingRegistrations(
  files: readonly { path: string; src: string }[],
  names: readonly string[]
): string[] {
  const hits: string[] = []
  for (const f of files) {
    const code = stripComments(f.src)
    for (const name of names) {
      if (registersChannel(code, name)) hits.push(`${f.path}: ${name}`)
    }
  }
  return hits
}

describe('native seam port complete (Phase 83 D-05)', () => {
  const tsFiles: string[] = []
  walk(join(ROOT, 'src'), tsFiles, /\.(ts|tsx|cjs|js)$/)
  walk(join(ROOT, 'meta'), tsFiles, /\.(ts|tsx|cjs|js)$/)
  const rsFiles: string[] = []
  walk(join(ROOT, 'src-tauri', 'src'), rsFiles, /\.rs$/)
  const scannedTs = tsFiles.filter((f) => f !== SELF && f !== NATIVE_TYPES)
  const scannedAll = [...scannedTs, ...rsFiles]
  const loaded = scannedTs.map((f) => ({
    path: relative(ROOT, f),
    src: readFileSync(f, 'utf8')
  }))

  it('the manifest names at least one channel and one slice (not vacuous)', () => {
    assertAtOrAboveFloor('native manifest channels', channelSlice.length, 1)
    assertAtOrAboveFloor('native manifest slices', slices.length, 1)
  })

  it.each(channelSlice)(
    'native channel %s (slice %s): no TS registration survives',
    (name) => {
      expect(survivingRegistrations(loaded, [name])).toEqual([])
    }
  )

  it.each(channelSlice)(
    'native channel %s (slice %s): no zod key survives in a domain file',
    (name) => {
      const hits: string[] = []
      for (const [file, source] of Object.entries(domainSources())) {
        if (file === 'native') continue
        for (const part of parseDomainFile(source)) {
          // 98-09 (2026-12-18): a `FrontendMessages` part declares backend -> renderer pushes, typing only and never parsed: it owns no inbound
          // direction, so a push may share its name with a native renderer channel (`connectivity-changed`).
          if (part.kind === 'FrontendMessages') continue
          if (part.keys.includes(name)) hits.push(`${file}.ts: ${part.name}`)
        }
      }
      expect(hits).toEqual([])
    }
  )

  it.each(slices.filter((slice) => !(slice in FLAG_EXEMPTIONS)))(
    'slice %s: no rollback flag text survives',
    (slice) => {
      const flag = flagFor(slice)
      const hits: string[] = []
      for (const f of scannedAll) {
        const src = stripComments(readFileSync(f, 'utf8'))
        if (namesFlag(src, flag)) hits.push(relative(ROOT, f))
      }
      expect(hits).toEqual([])
    }
  )

  it('no slice has a flag exemption, and the store slice is scanned like every other', () => {
    expect(FLAG_EXEMPTIONS).toEqual({})
    expect(slices).toContain('store')
  })

  it('the flag scan matches the flag as a whole word only', () => {
    const flag = flagFor('store')
    // Built from parts so this file does not name the deleted flag itself.
    expect(flag).toBe(['GAMELIB', 'STORE'].join('_'))
    expect(namesFlag(`std::env::var("${flag}_BOOT")`, flag)).toBe(false)
    expect(
      namesFlag(`export const M = '[${flag}_LAZY_MISS]' as const`, flag)
    ).toBe(false)
    expect(namesFlag(`${flag}=ts pnpm tauri:dev`, flag)).toBe(true)
    expect(namesFlag(`env::var("${flag}")`, flag)).toBe(true)
    expect(namesFlag(`MY_${flag}`, flag)).toBe(false)
  })

  it.each(KEPT)('%s is kept', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(true)
  })

  it('openPolicy.ts still exports assertOpenableExternalUrl', () => {
    expect(
      readFileSync(join(ROOT, 'src/backend/sidecar/openPolicy.ts'), 'utf8')
    ).toMatch(/export function assertOpenableExternalUrl\(/)
  })

  it('the scan can fail: a registration in code is caught, the same text in a comment is not', () => {
    const code = "deps.ipc.handle('getHeroicVersion', async () => 'x')"
    const comment =
      "// deps.ipc.handle('getHeroicVersion', ...) moved to Rust\n/* addListener('getHeroicVersion', f) */"
    expect(registersChannel(stripComments(code), 'getHeroicVersion')).toBe(true)
    expect(registersChannel(stripComments(comment), 'getHeroicVersion')).toBe(
      false
    )
    for (const reg of [
      "ipcMain.on('x:y', f)",
      "ipcMain.once('x:y', f)",
      "addHandler('x:y', f)",
      "addListener('x:y', f)",
      "handleTyped(deps.ipc, 'x:y', f)"
    ]) {
      expect(registersChannel(reg, 'x:y')).toBe(true)
    }
    expect(registersChannel("ipc.handle('x-y-z', f)", 'x:y')).toBe(false)
  })

  it('a manifest channel the walk does register would fail the gate (synthetic source)', () => {
    const hits = survivingRegistrations(
      [
        { path: 'synthetic/registers.ts', src: "ipc.handle('fakeChannel', f)" },
        { path: 'synthetic/quiet.ts', src: "ipc.handle('otherChannel', f)" }
      ],
      ['fakeChannel']
    )
    expect(hits).toEqual(['synthetic/registers.ts: fakeChannel'])
  })

  it('the flag name is derived from the slice', () => {
    expect(flagFor('app-shell')).toBe('GAMELIB_APP_SHELL')
    expect(flagFor('shell')).toBe('GAMELIB_SHELL')
  })

  it('anti-vacuity: the walk scanned a real tree', () => {
    assertAtOrAboveFloor(
      'nativeSeamPortComplete files',
      scannedAll.length,
      SCANNED_FILES_FLOOR
    )
  })

  it('empty-input (D-05): an empty directory walks no files and fails the scan floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'native-port-complete-'))
    try {
      const found: string[] = []
      walk(dir, found, /\.(ts|rs)$/)
      expect(found).toHaveLength(0)
      expect(() =>
        assertAtOrAboveFloor(
          'nativeSeamPortComplete files',
          found.length,
          SCANNED_FILES_FLOOR
        )
      ).toThrow(/nativeSeamPortComplete files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
