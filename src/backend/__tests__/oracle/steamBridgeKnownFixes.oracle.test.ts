/**
 * The bridge's per-game known fixes oracle (Phase 97-02): the `known_fixes` golden family the Rust known-fix port (97-06)
 * is held to (record before port, 95 D-03). It drives the real appliers over a fake HOME that holds the app's per-game
 * bridge bottle: `applySteamBridgeKnownFixes` (tier 1 env, winetricks verbs and runInPrefix entries; tier 2 registry,
 * dllOverrides and GStreamer overlays; the GameMaker D3D11 default), `steamShimFeatureCfgLines` (the `fix.` lines of the
 * helper config), `steamBridgeLaunchCommandParts` (the launch arguments and the contained exe override),
 * `applyBridgeBottleDllOverrides` (the one measured `reg add`) and `withUserGameEnv` (the per-game env folded in first).
 *
 * What a step records (T-97-03: nothing real runs, no wine, no CrossOver, no Steam; every rustInvoke is scripted and the
 * harness rejects an unscripted channel by name):
 * - `input`: what the step handed the applier (the settings in, the install root, the exe).
 * - `result.answer`: what the applier answered (the settings out, the cfg lines, the command parts).
 * - `rust`: every rustInvoke the applier made, in call order (the registry step, the overlay env, the winetricks install,
 *   the PE import scan). `emits` and `bus` hold the status frames (`winetricks`, `redist`). `result.wineCommands` holds
 *   the wine commands the applier ran itself (the runInPrefix entries, the DLL-override `reg add`) with the settings
 *   they ran under. `result.logs` holds every `backend/logger` line, in order.
 * - `seed`: the files of the fake HOME (the bottle tree, the local and remote fix files). The two bundled layers a case
 *   reads are the repo's own committed `public/fixes` (read only, nothing is written there): `seed.config.bundledLayer`
 *   names the files read, and a replay reads them from the repo.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { dirname } from 'path'
import {
  applySteamBridgeKnownFixes,
  steamBridgeLaunchCommandParts,
  steamShimFeatureCfgLines,
  type BridgeKnownFixDeps
} from 'backend/storeManagers/steam/bridgeKnownFixes'
import { applyBridgeBottleDllOverrides } from 'backend/storeManagers/steam/bridge/bottleDllOverrides'
import { withUserGameEnv } from 'backend/storeManagers/steam/gameBridgeWineLaunch'
import { GAMEMAKER_MSAA_PROBE } from 'backend/storeManagers/steam/bridge/gameMakerRunner'
import { KNOWN_FIX_OVERLAY_BASE_ENV_KEYS } from 'common/knownFixOverlayCatalogue'
import { logError, logInfo, logWarning } from 'backend/logger'
import type { GameSettings } from 'common/types'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles as seedProfileFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  HEAD_APP,
  createHeadRig,
  headExePath,
  seedHeadBottle,
  seedKnownFix,
  seedKnownFixProfile,
  seedRemoteKnownFix,
  type HeadBottleOptions,
  type HeadScript
} from 'backend/testUtils/steamBridgeOracle/headRig'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'known_fixes'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const KNOWN_FIXES_FLOOR = 50

const ID = (name: string): string => `known_fixes--${name}`

type Env = Array<{ key: string; value: string }>

/** The bridge bottle's settings as the launch builds them: the global settings plus the bottle's name. */
function bridgeSettings(
  appId: string,
  env: Env = [],
  wine: 'crossover' | 'wine' = 'crossover'
): GameSettings {
  const wineVersion =
    wine === 'crossover'
      ? {
          bin: '/fixed/crossover/bin/wine',
          name: 'CrossOver (fixture)',
          type: 'crossover',
          wineserver: '/fixed/crossover/bin/wineserver'
        }
      : {
          bin: '/fixed/wine/bin/wine',
          name: 'Wine (fixture)',
          type: 'wine',
          wineserver: '/fixed/wine/bin/wineserver'
        }
  return {
    wineVersion,
    wineCrossoverBottle: `GameLibSteamBridge-${appId}`,
    enviromentOptions: env
  } as unknown as GameSettings
}

/** One thing a case does with an applier. */
type FixStep =
  | {
      op: 'apply'
      /** The app the step reads fixes for. Default the case's. */
      appId?: string
      env?: Env
      wine?: 'crossover' | 'wine'
      /** Hand the applier the seeded exe (the GameMaker default reads it). */
      exe?: boolean
      /** Leave the install root unknown (`undefined`). */
      noInstallRoot?: boolean
    }
  | { op: 'dllOverrides'; appId: string }
  | { op: 'cfgLines'; appId?: string }
  | { op: 'commandParts'; noInstallRoot?: boolean }
  | { op: 'userEnv'; base: Env; user: Env | undefined }

interface FixCase {
  id: string
  tag: GateTag
  /** The app the case's bottle, fixes and steps are for. Default {@link HEAD_APP}. */
  appId?: string
  bottle?: HeadBottleOptions
  /** The bundled-layer files the case reads from the repo (named in `seed.config.bundledLayer`). */
  bundled?: string[]
  /** The title's local tier-1 known fix and tier-2 profile. */
  fix?: Record<string, unknown>
  profile?: Record<string, unknown>
  /** The remote (downloaded) layer's tier-1 fix and tier-2 profile. */
  remoteFix?: Record<string, unknown>
  remoteProfile?: Record<string, unknown>
  /** Rust channel replies by name: a value, or a function of the request args (it may throw). */
  rust?: Record<string, unknown>
  wine?: HeadScript['wine']
  steps: FixStep[]
}

/** An exe whose bytes carry the GameMaker D3D11 runner's MSAA probe string. */
const GAMEMAKER_EXE = `MZ gamemaker runner fixture ${GAMEMAKER_MSAA_PROBE}\n`
const DATA_WIN = { 'data.win': 'FORM gamemaker data fixture\n' }

/** The PE import scan of an exe that imports `d3d11.dll` (in the spelling a PE carries it). */
const IMPORTS_D3D11 = { names: ['KERNEL32.dll', 'D3D11.dll'], readError: null }
const IMPORTS_NO_D3D11 = { names: ['KERNEL32.dll'], readError: null }

/** Every winetricks verb installs. */
const ALL_INSTALLED = (args: unknown): string[] =>
  (args as [unknown, string[]])[1].map(() => 'installed')

const rejects = (message: string) => (): never => {
  throw new Error(message)
}

const CASES: FixCase[] = [
  // ---- the tracer: the bundled Mining Mechs fix, end to end (SC2: a title that ships a bundled fix) ----
  {
    id: ID('bundled-mining-mechs-graphics-backend'),
    tag: 'bridge-known-fix',
    appId: '1603180',
    bundled: ['1603180-steam.json'],
    // A GameMaker tree: the pinned backend means it is never scanned (no rustInvoke is recorded).
    bottle: { exe: GAMEMAKER_EXE, files: DATA_WIN },
    steps: [{ op: 'apply', exe: true }]
  },
  {
    id: ID('bundled-hoard-shim-feature-line'),
    tag: 'bridge-known-fix',
    appId: '63000',
    bundled: ['63000-steam.json', '63000-steam.profile.json'],
    steps: [{ op: 'cfgLines' }, { op: 'apply' }]
  },
  {
    id: ID('bundled-3205720-graphics-backend'),
    tag: 'bridge-known-fix',
    appId: '3205720',
    bundled: ['3205720-steam.json'],
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('bundled-284100-registry-and-gstreamer-overlay'),
    tag: 'bridge-known-fix',
    appId: '284100',
    bundled: ['284100-steam.profile.json'],
    rust: {
      knownfix_apply_registry: null,
      knownfix_resolve_overlay_env: {
        GST_PLUGIN_PATH: '/fixture/overlay/gst-libav-1.24.13'
      }
    },
    steps: [{ op: 'apply' }]
  },
  {
    // The routing-only bundled fixes (macArch, drm) carry no env: the settings come back as they went in.
    id: ID('bundled-routing-only-fixes-leave-settings-alone'),
    tag: 'none',
    bundled: ['200510-steam.json', '402060-steam.json', '57300-steam.json'],
    steps: [
      { op: 'apply', appId: '200510' },
      { op: 'apply', appId: '402060' },
      { op: 'apply', appId: '57300' }
    ]
  },
  // ---- no fix at all ----
  {
    id: ID('no-fixes-and-no-profile-settings-unchanged'),
    tag: 'none',
    steps: [
      { op: 'apply' },
      { op: 'apply', exe: true },
      { op: 'cfgLines' },
      { op: 'commandParts' }
    ]
  },
  // ---- the GameMaker D3D11 default ----
  {
    id: ID('gamemaker-default-applies'),
    tag: 'none',
    bottle: { exe: GAMEMAKER_EXE, files: DATA_WIN },
    rust: { scan_pe_imported_dlls: IMPORTS_D3D11 },
    steps: [{ op: 'apply', exe: true }]
  },
  {
    id: ID('gamemaker-default-applies-beside-a-profile'),
    tag: 'none',
    bottle: { exe: GAMEMAKER_EXE, files: DATA_WIN },
    profile: { title: 'GameMaker fixture' },
    rust: { scan_pe_imported_dlls: IMPORTS_D3D11 },
    steps: [{ op: 'apply', exe: true, env: [{ key: 'KEEP', value: 'me' }] }]
  },
  {
    id: ID('gamemaker-default-user-env-pins-the-backend'),
    tag: 'none',
    bottle: { exe: GAMEMAKER_EXE, files: DATA_WIN },
    steps: [
      {
        op: 'apply',
        exe: true,
        env: [{ key: 'CX_GRAPHICS_BACKEND', value: 'd3dmetal' }]
      }
    ]
  },
  {
    id: ID('gamemaker-default-not-on-a-non-crossover-wine'),
    tag: 'none',
    bottle: { exe: GAMEMAKER_EXE, files: DATA_WIN },
    steps: [{ op: 'apply', exe: true, wine: 'wine' }]
  },
  {
    id: ID('gamemaker-default-without-data-win'),
    tag: 'none',
    bottle: { exe: GAMEMAKER_EXE },
    steps: [{ op: 'apply', exe: true }]
  },
  {
    id: ID('gamemaker-default-without-the-msaa-probe'),
    tag: 'none',
    bottle: { files: DATA_WIN },
    rust: { scan_pe_imported_dlls: IMPORTS_D3D11 },
    steps: [{ op: 'apply', exe: true }]
  },
  {
    id: ID('gamemaker-default-without-the-d3d11-import'),
    tag: 'none',
    bottle: { exe: GAMEMAKER_EXE, files: DATA_WIN },
    rust: { scan_pe_imported_dlls: IMPORTS_NO_D3D11 },
    steps: [{ op: 'apply', exe: true }]
  },
  {
    id: ID('gamemaker-default-scan-rejects-reads-as-no-match'),
    tag: 'none',
    bottle: { exe: GAMEMAKER_EXE, files: DATA_WIN },
    rust: { scan_pe_imported_dlls: rejects('scan:unavailable scripted') },
    steps: [{ op: 'apply', exe: true }]
  },
  // ---- tier 1 env: precedence and shapes ----
  {
    // A tier-1 pin is checked before any scan: a GameMaker tree is never read.
    id: ID('tier1-env-pins-the-backend-before-the-gamemaker-scan'),
    tag: 'none',
    bottle: { exe: GAMEMAKER_EXE, files: DATA_WIN },
    fix: { envVariables: { CX_GRAPHICS_BACKEND: 'd3dmetal' } },
    steps: [{ op: 'apply', exe: true }]
  },
  {
    // The fix's entries follow the user's own in the list, a same-named key included (GOG's fixes-win order).
    id: ID('tier1-env-is-appended-after-the-user-env'),
    tag: 'none',
    fix: { envVariables: { FOO: 'fix', BAR: 'fix' } },
    steps: [
      {
        op: 'apply',
        env: [
          { key: 'FOO', value: 'user' },
          { key: 'KEEP', value: 'me' }
        ]
      }
    ]
  },
  {
    // The applier does not filter the key: the bottle stays the launch's (`setupWineEnvVars` sets `CX_BOTTLE` last).
    id: ID('tier1-env-naming-cx-bottle-is-appended-not-filtered'),
    tag: 'none',
    fix: { envVariables: { CX_BOTTLE: 'Evil', CX_ENV: 'DXVK_HUD=1' } },
    steps: [
      {
        op: 'apply',
        env: [{ key: 'CX_BOTTLE', value: `GameLibSteamBridge-${HEAD_APP}` }]
      }
    ]
  },
  {
    id: ID('tier1-env-value-shapes'),
    tag: 'none',
    fix: {
      envVariables: {
        A_STRING: 'text',
        A_NUMBER: 7,
        A_BOOLEAN: true,
        A_NULL: null,
        A_LIST: [1, 2],
        AN_OBJECT: { x: 1 },
        'line\nbreak': null,
        [`LONG_${'K'.repeat(70)}`]: false,
        [`LONGER_${'K'.repeat(70)}`]: null
      }
    },
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('tier1-env-not-an-object-ignored'),
    tag: 'none',
    fix: { title: 'Fixture', envVariables: ['A=1'] },
    steps: [{ op: 'apply' }]
  },
  // ---- the layers ----
  {
    id: ID('local-layer-beats-the-bundled-layer'),
    tag: 'none',
    appId: '1603180',
    fix: { envVariables: { CX_GRAPHICS_BACKEND: 'd3dmetal' } },
    steps: [{ op: 'apply' }]
  },
  {
    // Tier 1 reads the remote layer last; tier 2 never reads it, so its registry and shim features are ignored.
    id: ID('remote-layer-tier1-applies-and-tier2-is-ignored'),
    tag: 'none',
    remoteFix: { envVariables: { FROM_REMOTE: '1' } },
    remoteProfile: {
      registry: [
        {
          key: 'HKCU\\Software\\Remote',
          name: 'Flag',
          type: 'REG_DWORD',
          value: 1
        }
      ],
      shimFeatures: { 'wgl.hideExtensions': ['WGL_ARB_create_context*'] }
    },
    steps: [{ op: 'apply' }, { op: 'cfgLines' }]
  },
  // ---- winetricks ----
  {
    id: ID('winetricks-valid-and-invalid-verbs'),
    tag: 'none',
    fix: { winetricks: ['vcrun2019', '', '-q', 7, 'dotnet48'] },
    rust: { wine_winetricks_install: ALL_INSTALLED },
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('winetricks-only-invalid-verbs-skipped'),
    tag: 'none',
    fix: { winetricks: ['', '-q'] },
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('winetricks-verb-did-not-install-warns'),
    tag: 'none',
    fix: { winetricks: ['vcrun2019', 'dotnet48'] },
    rust: { wine_winetricks_install: ['installed', 'failed'] },
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('winetricks-install-rejects-warns-and-goes-on'),
    tag: 'none',
    fix: { winetricks: ['vcrun2019'], envVariables: { AFTER: 'winetricks' } },
    rust: { wine_winetricks_install: rejects('wine:busy scripted') },
    steps: [{ op: 'apply' }]
  },
  // ---- runInPrefix ----
  {
    id: ID('run-in-prefix-inside-the-install-root'),
    tag: 'none',
    fix: { runInPrefix: ['redist/vcredist_x86.exe', 'Support/dxsetup.exe'] },
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('run-in-prefix-outside-the-install-root-refused'),
    tag: 'none',
    fix: {
      runInPrefix: ['../outside.exe', '/etc/other.exe', '.', 'ok/in.exe']
    },
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('run-in-prefix-unknown-install-root-skipped'),
    tag: 'none',
    fix: { runInPrefix: ['redist/vcredist_x86.exe'] },
    steps: [{ op: 'apply', noInstallRoot: true }]
  },
  {
    id: ID('run-in-prefix-nonzero-exit-warns-and-goes-on'),
    tag: 'none',
    fix: { runInPrefix: ['redist/fail.exe', 'redist/ok.exe'] },
    wine: (parts) => (parts[0]?.endsWith('fail.exe') ? { code: 3 } : {}),
    steps: [{ op: 'apply' }]
  },
  // ---- launch arguments and the exe override ----
  {
    id: ID('launch-args-and-exe-override'),
    tag: 'none',
    bottle: { files: { 'bin/Alt.exe': 'MZ alt exe\n' } },
    fix: {
      launchArgs: ['-windowed', '-nosplash'],
      exeOverride: 'bin/Alt.exe'
    },
    steps: [{ op: 'commandParts' }]
  },
  {
    id: ID('launch-args-only-keep-the-default-exe'),
    tag: 'none',
    fix: { launchArgs: ['-windowed'] },
    steps: [{ op: 'commandParts' }]
  },
  {
    id: ID('exe-override-missing-file-ignored'),
    tag: 'none',
    fix: { launchArgs: ['-a'], exeOverride: 'bin/Gone.exe' },
    steps: [{ op: 'commandParts' }]
  },
  {
    id: ID('exe-override-escaping-the-install-root-dropped'),
    tag: 'none',
    fix: { exeOverride: '../Other.exe', launchArgs: ['-b'] },
    steps: [{ op: 'commandParts' }]
  },
  {
    id: ID('exe-override-install-root-unknown-ignored'),
    tag: 'none',
    bottle: { files: { 'bin/Alt.exe': 'MZ alt exe\n' } },
    fix: { exeOverride: 'bin/Alt.exe', launchArgs: ['-c'] },
    steps: [{ op: 'commandParts', noInstallRoot: true }]
  },
  {
    id: ID('launch-args-of-the-wrong-type-dropped'),
    tag: 'none',
    fix: { launchArgs: ['-ok', 7] },
    steps: [{ op: 'commandParts' }]
  },
  // ---- tier 2: registry, dllOverrides, overlays ----
  {
    id: ID('tier2-registry-and-dll-overrides-hand-rust-the-bottle'),
    tag: 'none',
    profile: {
      registry: [
        {
          key: 'HKCU\\Software\\Fixture',
          name: 'Flag',
          type: 'REG_DWORD',
          value: 1
        }
      ],
      dllOverrides: [{ exe: 'Game.exe', dlls: { nvapi64: 'disabled' } }]
    },
    rust: { knownfix_apply_registry: null },
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('tier2-registry-only-hands-rust-the-bottle'),
    tag: 'none',
    profile: {
      registry: [
        {
          key: 'HKCU\\Software\\Fixture',
          name: 'Other',
          type: 'REG_SZ',
          value: 'x'
        }
      ]
    },
    rust: { knownfix_apply_registry: null },
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('tier2-registry-call-rejects-warns-and-goes-on'),
    tag: 'none',
    profile: {
      registry: [
        {
          key: 'HKCU\\Software\\Fixture',
          name: 'Flag',
          type: 'REG_DWORD',
          value: 1
        }
      ]
    },
    fix: { envVariables: { AFTER: 'registry' } },
    rust: { knownfix_apply_registry: rejects('knownfix:not-ready scripted') },
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('gstreamer-overlay-env-merged-after-the-tier1-entries'),
    tag: 'none',
    profile: {
      overlays: [{ id: 'gst-libav-1.24.13', target: 'gstreamer-plugin-path' }]
    },
    fix: { envVariables: { FROM_FIX: '1' } },
    rust: {
      knownfix_resolve_overlay_env: {
        GST_PLUGIN_PATH: '/user/gst:/fixture/overlay/gst-libav-1.24.13'
      }
    },
    steps: [
      { op: 'apply', env: [{ key: 'GST_PLUGIN_PATH', value: '/user/gst' }] }
    ]
  },
  {
    id: ID('gstreamer-overlay-reply-of-the-wrong-shape-ignored'),
    tag: 'none',
    profile: {
      overlays: [{ id: 'gst-libav-1.24.13', target: 'gstreamer-plugin-path' }]
    },
    rust: { knownfix_resolve_overlay_env: ['not', 'a', 'map'] },
    steps: [{ op: 'apply' }]
  },
  {
    id: ID('gstreamer-overlay-call-rejects-warns-and-goes-on'),
    tag: 'none',
    profile: {
      overlays: [{ id: 'gst-libav-1.24.13', target: 'gstreamer-plugin-path' }]
    },
    rust: {
      knownfix_resolve_overlay_env: rejects('knownfix:offline scripted')
    },
    steps: [{ op: 'apply' }]
  },
  // ---- the shim's feature lines ----
  {
    id: ID('shim-features-valid-patterns-joined'),
    tag: 'none',
    profile: {
      shimFeatures: {
        'wgl.hideExtensions': [
          'WGL_ARB_create_context*',
          'WGL_ARB_pixel_format'
        ]
      }
    },
    steps: [{ op: 'cfgLines' }]
  },
  {
    id: ID('shim-features-unknown-feature-and-invalid-pattern-dropped'),
    tag: 'none',
    profile: {
      shimFeatures: {
        'bogus.feature': ['x'],
        'wgl.hideExtensions': ['WGL_ARB_create_context*', 'bad pattern!']
      }
    },
    steps: [{ op: 'cfgLines' }]
  },
  {
    id: ID('shim-features-empty-and-too-many-patterns-dropped'),
    tag: 'none',
    profile: {
      shimFeatures: {
        'wgl.hideExtensions': Array.from({ length: 17 }, (_, i) => `WGL_P${i}`)
      }
    },
    steps: [{ op: 'cfgLines' }]
  },
  {
    id: ID('shim-features-not-a-list-dropped'),
    tag: 'none',
    profile: {
      shimFeatures: { 'wgl.hideExtensions': 'WGL_ARB_create_context*' }
    },
    steps: [{ op: 'cfgLines' }]
  },
  {
    id: ID('shim-features-not-an-object-ignored'),
    tag: 'none',
    profile: { shimFeatures: 'wgl.hideExtensions' },
    steps: [{ op: 'cfgLines' }]
  },
  // ---- the DLL override table ----
  {
    id: ID('dll-override-overlooting-reg-add'),
    tag: 'none',
    appId: '3410180',
    steps: [{ op: 'dllOverrides', appId: '3410180' }]
  },
  {
    id: ID('dll-override-other-apps-and-a-failed-write'),
    tag: 'none',
    appId: '3410180',
    wine: () => ({ code: 1, stderr: 'wine: scripted failure' }),
    steps: [
      { op: 'dllOverrides', appId: '206060' },
      { op: 'dllOverrides', appId: 'not-numeric' },
      { op: 'dllOverrides', appId: '3410180' }
    ]
  },
  // ---- the per-game env ----
  {
    id: ID('user-env-replaces-a-same-named-entry-case-insensitively'),
    tag: 'none',
    steps: [
      {
        op: 'userEnv',
        base: [
          { key: 'CX_ENV', value: 'global' },
          { key: 'keep', value: 'base' },
          { key: 'Shared', value: 'base' }
        ],
        user: [
          { key: 'cx_env', value: 'per-game' },
          { key: 'SHARED', value: 'per-game' },
          { key: 'ONLY_USER', value: '1' }
        ]
      }
    ]
  },
  {
    id: ID('user-env-empty-or-absent-keeps-the-base'),
    tag: 'none',
    steps: [
      { op: 'userEnv', base: [{ key: 'A', value: '1' }], user: [] },
      { op: 'userEnv', base: [{ key: 'A', value: '1' }], user: undefined }
    ]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The `{ level, message }` list of the logger mock's calls since the last take, in call order across the three levels. */
function captureLogs(): { take(): Array<{ level: string; message: string }> } {
  const levels = [
    ['info', logInfo as unknown as jest.Mock],
    ['warn', logWarning as unknown as jest.Mock],
    ['error', logError as unknown as jest.Mock]
  ] as const
  const seen = new Map<string, number>(
    levels.map(([level, mock]) => [level, mock.mock.calls.length])
  )
  return {
    take() {
      const entries: Array<{ level: string; message: string; order: number }> =
        []
      for (const [level, mock] of levels) {
        const from = seen.get(level) ?? 0
        mock.mock.calls.slice(from).forEach((call, i) => {
          entries.push({
            level,
            message: String(call[0]),
            order: mock.mock.invocationCallOrder[from + i] ?? 0
          })
        })
        seen.set(level, mock.mock.calls.length)
      }
      return entries
        .sort((a, b) => a.order - b.order)
        .map(({ level, message }) => ({ level, message }))
    }
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: FixCase
): Promise<{
  seed: Record<string, string>
  config: Record<string, unknown>
  steps: GoldenStep[]
}> {
  // The overlay base values are read from the sidecar's own env: a developer's shell must not reach a recording.
  const saved = new Map<string, string | undefined>()
  for (const key of KNOWN_FIX_OVERLAY_BASE_ENV_KEYS) {
    saved.set(key, process.env[key])
    delete process.env[key]
  }
  try {
    const appId = def.appId ?? HEAD_APP
    const seeded = seedHeadBottle(p, appId, def.bottle)
    const fixSeed = def.fix ? seedKnownFix(p, appId, def.fix) : {}
    const profileSeed = def.profile
      ? seedKnownFixProfile(p, appId, def.profile)
      : {}
    const remoteFixSeed = def.remoteFix
      ? seedRemoteKnownFix(p, appId, 'fix', def.remoteFix)
      : {}
    const remoteProfileSeed = def.remoteProfile
      ? seedRemoteKnownFix(p, appId, 'profile', def.remoteProfile)
      : {}
    // The seeded files are the baseline, not the first step's creations.
    seedProfileFiles(p, {})
    for (const [channel, reply] of Object.entries(def.rust ?? {})) {
      p.scriptRust(channel, reply)
    }
    const exePath = headExePath(p, appId)
    const gameDir = dirname(exePath)

    const logs = captureLogs()
    const rig = createHeadRig(
      p,
      { appId, wine: def.wine },
      jest.fn() as unknown as jest.Mock
    )
    // The status frames reach the profile's bus as well as the renderer push.
    const deps = {
      ...rig.deps,
      appRuntime: { ...rig.deps.appRuntime, events: p.events }
    } as unknown as BridgeKnownFixDeps & typeof rig.deps

    const steps: GoldenStep[] = []
    const closeStep = (
      op: string,
      input: Record<string, unknown>,
      answer: unknown
    ): void => {
      const step = recordStep(p, op, input, {})
      step.result = {
        answer,
        wineCommands: rig.takeWineCommands(),
        logs: logs.take()
      }
      steps.push(step)
    }

    for (const step of def.steps) {
      if (step.op === 'apply') {
        const stepApp = step.appId ?? appId
        const settings = bridgeSettings(stepApp, step.env, step.wine)
        const installRoot = step.noInstallRoot ? undefined : gameDir
        const exe = step.exe ? exePath : undefined
        const answer = await applySteamBridgeKnownFixes(
          deps,
          stepApp,
          settings,
          installRoot,
          exe
        )
        closeStep(
          'apply',
          {
            appId: stepApp,
            settings,
            installRoot: installRoot ?? null,
            exePath: exe ?? null
          },
          answer
        )
      } else if (step.op === 'dllOverrides') {
        const settings = bridgeSettings(step.appId)
        const answer = await applyBridgeBottleDllOverrides(
          deps,
          step.appId,
          settings
        )
        closeStep('dllOverrides', { appId: step.appId, settings }, answer)
      } else if (step.op === 'cfgLines') {
        const stepApp = step.appId ?? appId
        const answer = steamShimFeatureCfgLines(deps, stepApp)
        closeStep('cfgLines', { appId: stepApp }, answer)
      } else if (step.op === 'commandParts') {
        const installRoot = step.noInstallRoot ? undefined : gameDir
        const answer = steamBridgeLaunchCommandParts(
          deps,
          appId,
          exePath,
          installRoot
        )
        closeStep(
          'commandParts',
          { appId, exePath, installRoot: installRoot ?? null },
          answer
        )
      } else {
        const base = bridgeSettings(appId, step.base)
        const answer = withUserGameEnv(base, step.user)
        closeStep('userEnv', { base, user: step.user ?? null }, answer)
      }
    }
    return {
      seed: {
        ...seeded.seed,
        ...fixSeed,
        ...profileSeed,
        ...remoteFixSeed,
        ...remoteProfileSeed
      },
      config: {
        appId,
        ...(def.bundled
          ? { bundledLayer: { dir: 'public/fixes', files: def.bundled } }
          : {})
      },
      steps
    }
  } finally {
    for (const [key, value] of saved) {
      if (value === undefined) delete process.env[key]
      else process.env[key] = value
    }
  }
}

describe('steam bridge oracle: known_fixes', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, config, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      // A applier that reaches a channel the case did not script would be swallowed by its own catch and logged.
      expect(recorded).not.toContain('unscripted')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          seed: { config, files: seed },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, KNOWN_FIXES_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, KNOWN_FIXES_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, KNOWN_FIXES_FLOOR)
  })
})
