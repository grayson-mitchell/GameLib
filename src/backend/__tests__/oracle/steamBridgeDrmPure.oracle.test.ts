/**
 * The pure DRM vectors oracle (Phase 97.1-03, D-13): the `drm_pure` golden family the Rust `drm::{mode, env, paths,
 * registry}` modules are held to (record before port, 95 D-03). It drives the real `steamclientLayerMode.ts`,
 * `gameDrmLaunch.ts`, `drmPaths.ts` and `drmRegistry.ts` exports. Pure values in, values out: no rig, no spawn, no wine,
 * no CrossOver and no file (the DRM boundary: nothing here reads a game or the installed CrossOver).
 *
 * A step records `{ op, input, result }`:
 * - `format_bridge_drm_anchor`: `input` is `{ fields }`, `result` is the anchor line or `null`;
 * - `drm_notice_reason`: `input` is `{ step }`, `result` is `drm-<step>`;
 * - `drm_step_error`: `input` is `{ step, cause }`, `result` is `{ status: 'error', step, cause }` (the cause normalised);
 * - `drm_bottle_win_path`: `input` is `{ bottleDir, hostPath }`, `result` is the `C:\` path or `null`;
 * - `drm_wine_debug_from_env`: `input` is `{ value }` (`null` for an unset variable), `result` is the value or `null`;
 * - `drm_env_constants`: `input` is `{}`, `result` is the channel words and the Mac Steam client sub-path;
 * - `drm_launch_environment`: `input` is the builder's input (the live form `bin/wine+CX_BOTTLE`, the `not-needed` path
 *   channel and the `dll-option` overrides channel are fixed, so they are not in it) plus `wineDebug` (the raw
 *   `GAMELIB_DRM_WINEDEBUG` value or `null`) and the two Windows paths. `result` is what `gameBridgeWineLaunch.ts` hands
 *   the wine command: `{ status: 'ok', env, wrapperArgs, commandParts }` or `{ status: 'error', cause }`. The record is
 *   composed in this file from the real `buildDrmLaunchEnvironment`, `drmWineDebugFromEnv` and the `commandParts` line of
 *   the launch, in the order that launch runs them;
 * - `build_drm_paths`: `input` is `{ appFolder, valveClient, runner, component, trace }` (the values each getter is probed
 *   with), `result` is `null` or the roots and every getter's answer;
 * - `steamclient_layer_component_id`, `new_drm_launch_id`: one value in, the answer out;
 * - `drm_registry_constants`: `input` is `{}`, `result` is every exported constant of `drmRegistry.ts`;
 * - `build_drm_registry_commands`: `input` is `{}`, `result` is the four argv arrays;
 * - `drm_registry_mismatches`, `drm_registry_staged_in_user_reg`: `input` is `{ text }`;
 * - `drm_registry_mismatches_sized`: the same over a generated text (`input` is `{ chars }`: that many spaces), so the
 *   64 MiB cap is held without a 64 MiB golden;
 * - `is_phase52_forwarder_bytes`: `input` is `{ bytes }` (base64), `result` is a boolean.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import {
  DRM_DLLOVERRIDES_CHANNEL,
  DRM_DLLPATH_CHANNEL,
  MAC_STEAM_CLIENT_SUBPATH,
  buildDrmLaunchEnvironment,
  drmBottleWinPath,
  drmWineDebugFromEnv
} from 'backend/storeManagers/steam/gameDrmLaunch'
import { DRM_LAUNCH_FORM } from 'backend/storeManagers/steam/bridgeBottle'
import {
  drmNoticeReason,
  drmStepError,
  formatBridgeDrmAnchor,
  type BridgeDrmAnchorFields,
  type DrmStep
} from 'backend/storeManagers/steam/bridge/drm/steamclientLayerMode'
import {
  buildDrmPaths,
  newDrmLaunchId,
  steamclientLayerComponentId
} from 'backend/storeManagers/steam/bridge/drm/drmPaths'
import {
  DRM_COMPONENT_FILES,
  DRM_HELPER_WIN,
  DRM_REG_ADD_RETRIES,
  DRM_REG_ADD_TIMEOUT_MS,
  DRM_STEAM_DIR_SEGMENTS,
  DRM_STEAM_DIR_WIN,
  DRM_STEAMCLIENT64_WIN,
  DRM_VALVE_FILES,
  MAX_USER_REG_BYTES,
  buildDrmRegistryCommands,
  drmRegistryMismatches,
  drmRegistryStagedInUserReg,
  isPhase52ForwarderBytes
} from 'backend/storeManagers/steam/bridge/drm/drmRegistry'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'drm_pure'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_PURE_FLOOR = 51

const ID = (name: string): string => `${FAMILY}--${name}`

const APP = '219990'
/** A synthetic home, never the profile's: a recorded path must not hold a real one. */
const HOME = '/h'
const APP_FOLDER = '/g/a b/Library/Application Support/GameLib'
const TRACE_FILE = `${APP_FOLDER}/steam-bridge/drm/trace/${APP}-1700000000000.log`
const MAC_STEAM_CLIENT_DIR = [HOME, ...MAC_STEAM_CLIENT_SUBPATH].join('/')
const BOTTLE_DIR = `${APP_FOLDER}/bottles/GameLibSteamBridge-${APP}`
const STEAM_DIR_HOST = `${BOTTLE_DIR}/drive_c/${DRM_STEAM_DIR_SEGMENTS.join('/')}`
const RUNNER_LIB = `${APP_FOLDER}/steam-bridge/drm/runners/crossover-26.3.0.39832/CrossOver/lib/wine`
const WINDOWS_DLL_DIR = `${RUNNER_LIB}/x86_64-windows`
const UNIX_DLL_DIR = `${RUNNER_LIB}/x86_64-unix`
const GAME_EXE = `${BOTTLE_DIR}/drive_c/Program Files (x86)/Steam/steamapps/common/Demo/Demo.exe`

interface EnvInput {
  appId: string
  traceFile: string
  macSteamClientDir: string
  steamDirHost: string
  windowsDllDir: string
  unixDllDir: string
  base: Array<{ key: string; value: string }>
  overlayTokens?: string[]
  wineDebug: string | null
  helperWinPath: string
  gameWinPath: string
}

/** A launch input every field of which is valid; a case changes what it is about. */
const ENV: EnvInput = {
  appId: APP,
  traceFile: TRACE_FILE,
  macSteamClientDir: MAC_STEAM_CLIENT_DIR,
  steamDirHost: STEAM_DIR_HOST,
  windowsDllDir: WINDOWS_DLL_DIR,
  unixDllDir: UNIX_DLL_DIR,
  base: [
    { key: 'WINEESYNC', value: '1' },
    { key: 'MTL_HUD_ENABLED', value: '0' }
  ],
  wineDebug: null,
  helperWinPath: DRM_HELPER_WIN,
  gameWinPath:
    'C:\\Program Files (x86)\\Steam\\steamapps\\common\\Demo\\Demo.exe'
}

const withEnv = (change: Partial<EnvInput>): EnvInput => ({ ...ENV, ...change })

/**
 * What `gameBridgeWineLaunch.ts` does with a DRM launch, in its order: the environment builder over the live form and
 * channels, the allowlisted `GAMELIB_DRM_WINEDEBUG` appended after it, then the command parts. A refusal answers the
 * builder's own cause.
 */
function launchEnvironment(input: EnvInput):
  | {
      status: 'ok'
      env: Array<{ key: string; value: string }>
      wrapperArgs: string[]
      commandParts: string[]
    }
  | { status: 'error'; cause: string } {
  const built = buildDrmLaunchEnvironment({
    appId: input.appId,
    traceFile: input.traceFile,
    macSteamClientDir: input.macSteamClientDir,
    steamDirHost: input.steamDirHost,
    windowsDllDir: input.windowsDllDir,
    unixDllDir: input.unixDllDir,
    launchForm: DRM_LAUNCH_FORM,
    dllPathChannel: DRM_DLLPATH_CHANNEL,
    dllOverridesChannel: DRM_DLLOVERRIDES_CHANNEL,
    base: input.base,
    ...(input.overlayTokens ? { overlayTokens: input.overlayTokens } : {})
  })
  if (built.status === 'error') return { status: 'error', cause: built.cause }
  let env = built.enviromentOptions
  const wineDebug = drmWineDebugFromEnv(input.wineDebug ?? undefined)
  if (wineDebug) env = [...env, { key: 'WINEDEBUG', value: wineDebug }]
  return {
    status: 'ok',
    env,
    wrapperArgs: built.commandPrefix,
    commandParts: [
      ...built.commandPrefix,
      input.helperWinPath,
      input.gameWinPath
    ]
  }
}

interface PathsProbe {
  appFolder: string
  valveClient: string[]
  runner: string[]
  component: string[]
  trace: Array<[string, string]>
}

interface Ctx {
  anchor(fields: BridgeDrmAnchorFields): void
  noticeReason(step: DrmStep): void
  stepError(step: DrmStep, cause: string): void
  bottleWinPath(bottleDir: string, hostPath: string): void
  wineDebug(value: string | null): void
  envConstants(): void
  launch(input: EnvInput): void
  paths(probe: PathsProbe): void
  componentId(build: string): void
  launchId(now: number): void
  registryConstants(): void
  registryCommands(): void
  mismatches(text: string): void
  mismatchesSized(chars: number): void
  forwarder(bytes: Buffer): void
}

interface PureCase {
  id: string
  run(ctx: Ctx): void
}

const ANCHOR: BridgeDrmAnchorFields = {
  appId: APP,
  crossover: '26.3.0.39832',
  client: '1761084000',
  trace: TRACE_FILE
}

const DRM_STEPS: DrmStep[] = [
  'steam-not-running',
  'unsupported-crossover',
  'component-missing',
  'component-verify',
  'runner-clone',
  'runner-patch',
  'valve-fetch',
  'valve-verify',
  'bottle-stage'
]

/** A case over anchors, one step per field set. */
function anchors(
  name: string,
  sets: Array<Partial<BridgeDrmAnchorFields>>
): PureCase {
  return {
    id: ID(name),
    run: (c) => sets.forEach((s) => c.anchor({ ...ANCHOR, ...s }))
  }
}

/** A case over launch inputs, one step per input. */
function launches(name: string, inputs: EnvInput[]): PureCase {
  return { id: ID(name), run: (c) => inputs.forEach((i) => c.launch(i)) }
}

const ENV_PATH_FIELDS = [
  'traceFile',
  'macSteamClientDir',
  'steamDirHost',
  'windowsDllDir',
  'unixDllDir'
] as const

const emoji = (n: number): string => '\u{1F600}'.repeat(n)

// A wine user.reg as the staging writes it: section names and values carry every backslash twice.
const ACTIVE_SECTION = 'Software\\\\Valve\\\\Steam\\\\ActiveProcess'
const STEAM_SECTION = 'Software\\\\Valve\\\\Steam'
const DLL_LINE =
  '"SteamClientDll64"="C:\\\\Program Files (x86)\\\\Steam\\\\steamclient64.dll"'
const STEAM_PATH_LINE = '"SteamPath"="C:\\\\Program Files (x86)\\\\Steam"'
const UNIVERSE_LINE = '"Universe"="Public"'
const userReg = (
  active: string[] = [DLL_LINE, STEAM_PATH_LINE, UNIVERSE_LINE],
  steam: string[] = [STEAM_PATH_LINE],
  activeHeader = `[${ACTIVE_SECTION}] 1700000000`,
  steamHeader = `[${STEAM_SECTION}] 1700000001`
): string =>
  [
    activeHeader,
    '#time=1dbf0',
    ...active,
    '',
    steamHeader,
    '#time=1dbf1',
    ...steam,
    ''
  ].join('\n')
const STAGED = userReg()

function regCase(name: string, texts: string[]): PureCase {
  return { id: ID(name), run: (c) => texts.forEach((t) => c.mismatches(t)) }
}

const DLL_MARKER = Buffer.from('GameLib steamclient forwarder', 'utf16le')

const MORE_CASES: PureCase[] = [
  // ----- the anchor ---------------------------------------------------------------------------
  anchors('anchor-field-limits-are-accepted', [
    { appId: '1234567890' },
    { crossover: '1.2.3' },
    { crossover: '1.2.3.4.5' },
    { crossover: '9999.999999.999999.999999.999999' },
    { client: '12345678901234567890' },
    { trace: `/${'a'.repeat(1023)}` },
    { trace: `/${emoji(511)}` },
    { trace: '/' }
  ]),
  anchors('anchor-allows-what-the-pattern-allows', [
    { trace: '/a b/c=d e/\u0085/\u2028/é/t.log' },
    { trace: '/trace=/trace=x' }
  ]),
  anchors('anchor-refuses-a-bad-app-id', [
    { appId: '' },
    { appId: '12345678901' },
    { appId: 'abc' },
    { appId: '12 3' },
    { appId: '1\n' },
    { appId: ' 1' },
    { appId: '\u0663' },
    { appId: '-1' }
  ]),
  anchors('anchor-refuses-a-bad-crossover-build', [
    { crossover: '' },
    { crossover: '26' },
    { crossover: '26.3' },
    { crossover: '26.3.0.39832.1.2' },
    { crossover: '12345.1.2' },
    { crossover: '1.1234567.2' },
    { crossover: '26.3.0.' },
    { crossover: 'v26.3.0' },
    { crossover: '26.3.0\n' },
    { crossover: '26..0' }
  ]),
  anchors('anchor-refuses-a-bad-client', [
    { client: '' },
    { client: '123456789012345678901' },
    { client: 'abc' },
    { client: '-1' },
    { client: '1.5' },
    { client: '1\n' }
  ]),
  anchors('anchor-refuses-a-bad-trace-path', [
    { trace: '' },
    { trace: 'relative/t.log' },
    { trace: './t.log' },
    { trace: ` ${TRACE_FILE}` },
    { trace: `/${'a'.repeat(1024)}` },
    { trace: `/${emoji(512)}` },
    { trace: '/a\nb' },
    { trace: '/a\rb' },
    { trace: '/a\tb' },
    { trace: '/a\u0000b' },
    { trace: '/a\u001fb' },
    { trace: '/a\u007fb' }
  ]),

  // ----- the step error and the notice reason ----------------------------------------------------
  {
    id: ID('notice-reason-for-every-step'),
    run: (c) => DRM_STEPS.forEach((s) => c.noticeReason(s))
  },
  {
    id: ID('step-error-for-every-step'),
    run: (c) => DRM_STEPS.forEach((s) => c.stepError(s, 'it failed'))
  },
  {
    id: ID('step-error-normalises-the-cause'),
    run: (c) => {
      for (const cause of [
        '',
        '   ',
        'a\tb\nc',
        'a\r\n\r\nb',
        '\u0001\u007f',
        '\u00a0 x \ufeff y \u2003',
        'x'.repeat(200),
        `${'a'.repeat(158)} b c`,
        `${'a'.repeat(159)} b`,
        'caf\u00e9 \u{1F600} ok',
        '  padded  '
      ]) {
        c.stepError('runner-clone', cause)
      }
    }
  },

  // ----- the game's Windows path and WINEDEBUG ---------------------------------------------------
  {
    id: ID('bottle-win-path-under-drive-c'),
    run: (c) => {
      const dc = `${BOTTLE_DIR}/drive_c`
      c.bottleWinPath(BOTTLE_DIR, `${dc}/g.exe`)
      c.bottleWinPath(BOTTLE_DIR, `${dc}/a/b/g.exe`)
      c.bottleWinPath(BOTTLE_DIR, `${dc}/..x/g.exe`)
      c.bottleWinPath(BOTTLE_DIR, `${dc}/./a//b/../c/g.exe`)
      c.bottleWinPath(`${BOTTLE_DIR}/`, `${dc}/Program Files (x86)/G (1)/g.exe`)
      c.bottleWinPath(BOTTLE_DIR, `${dc}/a\\b/g.exe`)
      c.bottleWinPath('/', '/drive_c/g.exe')
      c.bottleWinPath('/b/x', '/b/x/drive_c/\u00e9/\u{1F600}.exe')
    }
  },
  {
    id: ID('bottle-win-path-refuses-a-path-outside-drive-c'),
    run: (c) => {
      const dc = `${BOTTLE_DIR}/drive_c`
      c.bottleWinPath(BOTTLE_DIR, dc)
      c.bottleWinPath(BOTTLE_DIR, `${dc}/`)
      c.bottleWinPath(BOTTLE_DIR, `${dc}/../g.exe`)
      c.bottleWinPath(BOTTLE_DIR, `${dc}/a/../../g.exe`)
      c.bottleWinPath(BOTTLE_DIR, `${dc}2/g.exe`)
      c.bottleWinPath(BOTTLE_DIR, `${dc}x/g.exe`)
      c.bottleWinPath(BOTTLE_DIR, `${BOTTLE_DIR}/g.exe`)
      c.bottleWinPath(BOTTLE_DIR, '/g.exe')
      c.bottleWinPath(BOTTLE_DIR, '/')
      c.bottleWinPath(BOTTLE_DIR, 'rel/g.exe')
      c.bottleWinPath(BOTTLE_DIR, '')
    }
  },
  {
    id: ID('bottle-win-path-refuses-a-control-character'),
    run: (c) => {
      const dc = `${BOTTLE_DIR}/drive_c`
      c.bottleWinPath(BOTTLE_DIR, `${dc}/a\nb.exe`)
      c.bottleWinPath(BOTTLE_DIR, `${dc}/a\u0000b.exe`)
      c.bottleWinPath(BOTTLE_DIR, `${dc}/a\u007fb.exe`)
      c.bottleWinPath(`${BOTTLE_DIR}\u0001`, `${dc}/g.exe`)
    }
  },
  {
    id: ID('wine-debug-accepts-a-channel-list'),
    run: (c) => {
      for (const value of [
        '+loaddll,-all',
        'err+all',
        'a.b_c-d+e,f',
        'x',
        'a'.repeat(200)
      ]) {
        c.wineDebug(value)
      }
    }
  },
  {
    id: ID('wine-debug-ignores-anything-else'),
    run: (c) => {
      for (const value of [
        null,
        '',
        'a b',
        'a;b',
        "a'b",
        '$(id)',
        'a\n',
        '\u00e9',
        '+loaddll -all',
        'a'.repeat(201)
      ]) {
        c.wineDebug(value)
      }
    }
  },
  {
    id: ID('env-constants'),
    run: (c) => c.envConstants()
  },

  // ----- the launch environment ---------------------------------------------------------------
  launches('launch-wine-debug-is-appended-after-the-base', [
    withEnv({ wineDebug: '+loaddll,-all' }),
    withEnv({
      wineDebug: 'err+all',
      base: [{ key: 'WINEDEBUG', value: '-all' }, ...ENV.base]
    })
  ]),
  launches('launch-wine-debug-that-is-not-allowlisted-is-left-out', [
    withEnv({ wineDebug: 'a b' }),
    withEnv({ wineDebug: '' }),
    withEnv({ wineDebug: 'a'.repeat(201) })
  ]),
  launches('launch-replaces-a-base-key-in-any-case', [
    withEnv({
      base: [
        { key: 'steamappid', value: 'old' },
        { key: 'STEAMGAMEID', value: 'old' },
        { key: 'gamelib_drm_trace_file', value: '/old.log' },
        { key: 'Steam_Compat_Client_Install_Path', value: '/old' },
        { key: 'KEEP_ME', value: 'x' },
        { key: 'SteamAppId', value: 'older' }
      ]
    })
  ]),
  launches('launch-with-an-empty-base', [withEnv({ base: [] })]),
  launches('launch-merges-overlay-tokens-into-cx-env', [
    withEnv({ overlayTokens: ["DYLD_INSERT_LIBRARIES='/x/o.dylib'"] }),
    withEnv({
      overlayTokens: ["A='1'", "B='two words'"],
      base: [{ key: 'cx_env', value: "OLD='1'" }, ...ENV.base]
    }),
    withEnv({
      overlayTokens: ["A='1'"],
      base: [{ key: 'CX_ENV', value: '' }, ...ENV.base]
    }),
    withEnv({
      overlayTokens: ["A='1'"],
      base: [
        { key: 'CX_ENV', value: "FIRST='1'" },
        { key: 'cx_env', value: "SECOND='2'" },
        ...ENV.base
      ]
    }),
    withEnv({ overlayTokens: [] })
  ]),
  launches('launch-overlay-token-quoting', [
    withEnv({ overlayTokens: ['plain'] }),
    withEnv({ overlayTokens: ["x'"] }),
    withEnv({ overlayTokens: ["A=''"] }),
    withEnv({ overlayTokens: ["A='b'c'"] }),
    withEnv({ overlayTokens: ["A='b''"] }),
    withEnv({ overlayTokens: ["'"] }),
    withEnv({ overlayTokens: ["A='1'", "B='x'y'"] })
  ]),
  launches('launch-refuses-a-bad-app-id', [
    withEnv({ appId: '' }),
    withEnv({ appId: '12345678901' }),
    withEnv({ appId: 'x' }),
    withEnv({ appId: '1 2' }),
    withEnv({ appId: '1\n' })
  ]),
  launches(
    'launch-refuses-a-relative-path',
    ENV_PATH_FIELDS.map((field) => withEnv({ [field]: `rel/${field}` }))
  ),
  launches(
    'launch-refuses-a-path-with-a-control-character',
    ENV_PATH_FIELDS.flatMap((field) => [
      withEnv({ [field]: '/g/a\nb' }),
      withEnv({ [field]: '/g/a\u0001b' }),
      withEnv({ [field]: '/g/a\u007fb' })
    ])
  ),
  launches('launch-refuses-a-colon-in-a-host-directory', [
    withEnv({ steamDirHost: '/g/a:b' }),
    withEnv({ windowsDllDir: '/g/a:b' }),
    withEnv({ unixDllDir: '/g/a:b' }),
    withEnv({ unixDllDir: '/g/a:b', steamDirHost: '/g/a:c' })
  ]),
  launches('launch-allows-a-colon-in-the-trace-and-client-paths', [
    withEnv({ traceFile: '/g/a:b/t.log', macSteamClientDir: '/g/c:d' })
  ]),
  launches('launch-answers-the-first-refusal-in-the-builders-order', [
    withEnv({ appId: 'x', traceFile: 'rel' }),
    withEnv({ traceFile: 'rel', macSteamClientDir: 'rel' }),
    withEnv({ unixDllDir: 'rel', steamDirHost: '/g/a:b' }),
    withEnv({ windowsDllDir: '/g/a:b', unixDllDir: '/g/a:b' }),
    withEnv({ overlayTokens: ["A='b'c'"], steamDirHost: '/g/a:b' })
  ]),
  launches('launch-keeps-spaces-and-unicode-in-the-paths', [
    withEnv({
      traceFile: '/g/a b/\u00e9 \u{1F600}/t.log',
      macSteamClientDir: '/h/Library/Application Support/Steam/MacOS',
      gameWinPath: 'C:\\Games\\caf\u00e9 \u{1F600}\\g.exe'
    })
  ]),

  // ----- the layout ----------------------------------------------------------------------------
  {
    id: ID('paths-for-an-absolute-folder'),
    run: (c) =>
      c.paths({
        appFolder: APP_FOLDER,
        valveClient: ['1761084000'],
        runner: ['26.3.0.39832'],
        component: ['steamclient-layer-cx26.3.0.39832'],
        trace: [[APP, '1700000000000']]
      })
  },
  {
    id: ID('paths-resolve-the-folder-as-join-does'),
    run: (c) => {
      for (const appFolder of [
        '/g/a b/',
        '/g/x/../a//b/./c/',
        '/',
        '/..',
        '/g/..',
        '//g//a',
        '/g/a\u007fb',
        '/g/\u00e9 \u{1F600}'
      ]) {
        c.paths({
          appFolder,
          valveClient: ['1'],
          runner: ['1.2.3'],
          component: ['steamclient-layer-cx1.2.3'],
          trace: [['1', '1']]
        })
      }
    }
  },
  {
    id: ID('paths-refuse-a-folder-that-is-not-absolute-or-holds-a-control'),
    run: (c) => {
      for (const appFolder of [
        '',
        'g/a',
        './g',
        '../g',
        ' /g',
        '/g/\u0001a',
        '/g/a\nb',
        '/g/a\tb',
        '/g/a\u0000b'
      ]) {
        c.paths({
          appFolder,
          valveClient: ['1'],
          runner: ['1.2.3'],
          component: [],
          trace: []
        })
      }
    }
  },
  {
    id: ID('paths-getters-answer-null-off-pattern'),
    run: (c) =>
      c.paths({
        appFolder: '/g/a',
        valveClient: [
          '0',
          '1761084000',
          '',
          '12345678901234567890',
          '123456789012345678901',
          '1.2',
          ' 1',
          '1 ',
          '1\n',
          '\u0663\u0662',
          '../1',
          'a1',
          '-1'
        ],
        runner: [
          '26.3.0.39832',
          '26.3.0',
          '1.2.3.4.5',
          '9999.999999.999999',
          '26.3',
          '26',
          '',
          '26.3.0.39832.1.2',
          '12345.1.2',
          '26.3.0\n',
          ' 26.3.0',
          '../26.3.0',
          'a.b.c'
        ],
        component: [
          'steamclient-layer-cx26.3.0.39832',
          'steamclient-layer-cx1.2.3',
          'steamclient-layer-cx',
          'steamclient-layer-cx26.3',
          'steamclient-layer-26.3.0',
          'x-steamclient-layer-cx26.3.0',
          'steamclient-layer-cx26.3.0\n',
          '../steamclient-layer-cx26.3.0',
          ''
        ],
        trace: [
          [APP, '1700000000000'],
          ['1', '1'],
          ['1234567890', '1234567890123456'],
          ['', '1'],
          [APP, ''],
          ['12345678901', '1'],
          ['1', '12345678901234567'],
          ['a', '1'],
          ['1', 'b'],
          ['1\n', '1'],
          ['1', '1\n'],
          ['../1', '1']
        ]
      })
  },
  {
    id: ID('component-id-for-a-build'),
    run: (c) => {
      for (const build of [
        '26.3.0.39832',
        '26.3.0',
        '1.2.3.4.5',
        '26.3',
        '26',
        '',
        '26.3.0.39832.1.2',
        '26.3.0.39832\n',
        ' 26.3.0.39832',
        'abc'
      ]) {
        c.componentId(build)
      }
    }
  },
  {
    id: ID('launch-id-is-the-truncated-start-time'),
    run: (c) => {
      for (const now of [
        0, 1, 1700000000000, 1700000000123.9, 0.4, -5, 9007199254740991
      ]) {
        c.launchId(now)
      }
    }
  },

  // ----- the registry ---------------------------------------------------------------------------
  {
    id: ID('registry-constants'),
    run: (c) => c.registryConstants()
  },
  {
    id: ID('registry-commands-are-four-hkcu-argvs'),
    run: (c) => c.registryCommands()
  },
  regCase('registry-fully-staged', [STAGED]),
  regCase('registry-nothing-staged', [
    '',
    '   \n\n',
    'garbage',
    '[Software\\\\Wine\\\\X] 1\n"a"="b"\n'
  ]),
  regCase('registry-steam-path-with-trailing-backslashes', [
    userReg(undefined, [
      '"SteamPath"="C:\\\\Program Files (x86)\\\\Steam\\\\"'
    ]),
    userReg(
      [
        DLL_LINE,
        '"SteamPath"="C:\\\\Program Files (x86)\\\\Steam\\\\"',
        UNIVERSE_LINE
      ],
      [STEAM_PATH_LINE]
    ),
    userReg(undefined, [
      '"SteamPath"="C:\\\\Program Files (x86)\\\\Steam\\\\\\\\"'
    ]),
    userReg(undefined, [
      '"SteamPath"="C:\\\\Program Files (x86)\\\\Steam\\\\\\"'
    ]),
    userReg(undefined, ['"SteamPath"="C:\\\\Program Files (x86)\\\\Steam\\"'])
  ]),
  regCase('registry-one-value-wrong', [
    userReg([DLL_LINE, STEAM_PATH_LINE, '"Universe"="Beta"']),
    userReg([DLL_LINE, STEAM_PATH_LINE, '"Universe"="public"']),
    userReg([
      '"SteamClientDll64"="C:\\\\Program Files (x86)\\\\Steam\\\\other.dll"',
      STEAM_PATH_LINE,
      UNIVERSE_LINE
    ]),
    userReg(undefined, ['"SteamPath"="C:\\\\Program Files\\\\Steam"']),
    userReg([DLL_LINE, '"SteamPath"="D:\\\\Steam"', UNIVERSE_LINE])
  ]),
  regCase('registry-one-value-missing', [
    userReg([STEAM_PATH_LINE, UNIVERSE_LINE]),
    userReg([DLL_LINE, STEAM_PATH_LINE]),
    userReg([DLL_LINE, UNIVERSE_LINE]),
    userReg(undefined, [])
  ]),
  regCase('registry-steam-path-compares-without-case', [
    userReg(undefined, ['"SteamPath"="c:\\\\program files (x86)\\\\steam"']),
    userReg(undefined, ['"SteamPath"="C:\\\\PROGRAM FILES (X86)\\\\STEAM"'])
  ]),
  regCase('registry-values-in-the-wrong-section', [
    STAGED.replace(/Software\\\\Valve/g, 'Software\\\\Wow6432Node\\\\Valve'),
    STAGED.replace(/Software\\\\Valve/g, 'Machine\\\\Software\\\\Valve'),
    [DLL_LINE, STEAM_PATH_LINE, UNIVERSE_LINE].join('\n'),
    `${[DLL_LINE, STEAM_PATH_LINE, UNIVERSE_LINE].join('\n')}\n${STAGED}`
  ]),
  regCase('registry-line-endings', [
    STAGED.replace(/\n/g, '\r\n'),
    STAGED.replace(/\n/g, '\r'),
    `${STAGED}\n\n\n`,
    STAGED.replace(/\n/g, '\n  ')
  ]),
  regCase('registry-header-shapes', [
    userReg(undefined, undefined, `[${ACTIVE_SECTION}]`, `[${STEAM_SECTION}]`),
    userReg(
      undefined,
      undefined,
      `[${ACTIVE_SECTION}]   1700000000   `,
      `[${STEAM_SECTION}]\t1`
    ),
    userReg(
      undefined,
      undefined,
      `[${ACTIVE_SECTION}] abc`,
      `[${STEAM_SECTION}] 1`
    ),
    userReg(
      undefined,
      undefined,
      `[${ACTIVE_SECTION}]x`,
      `[${STEAM_SECTION}] 1`
    ),
    userReg(
      undefined,
      undefined,
      ` [${ACTIVE_SECTION}] 1`,
      `[${STEAM_SECTION}] 1`
    ),
    userReg(
      undefined,
      undefined,
      `[${ACTIVE_SECTION}] 1 2`,
      `[${STEAM_SECTION}] 1`
    ),
    userReg(
      undefined,
      undefined,
      `[${ACTIVE_SECTION}]] 1`,
      `[${STEAM_SECTION}] 1`
    ),
    userReg(undefined, undefined, '[] 1', '[]')
  ]),
  regCase('registry-repeated-sections-merge-and-the-last-value-wins', [
    `${userReg([DLL_LINE, STEAM_PATH_LINE, '"Universe"="Beta"'])}\n[${ACTIVE_SECTION}] 2\n${UNIVERSE_LINE}\n`,
    `${STAGED}\n[${ACTIVE_SECTION}] 2\n"Universe"="Beta"\n`,
    userReg([DLL_LINE, STEAM_PATH_LINE, '"Universe"="Beta"', UNIVERSE_LINE]),
    userReg([DLL_LINE, STEAM_PATH_LINE, UNIVERSE_LINE, '"Universe"="Beta"'])
  ]),
  regCase('registry-value-line-shapes', [
    userReg([DLL_LINE, STEAM_PATH_LINE, '"Universe"="Public"   ']),
    userReg([DLL_LINE, STEAM_PATH_LINE, ' "Universe"="Public"']),
    userReg([DLL_LINE, STEAM_PATH_LINE, '"Universe"=dword:00000001']),
    userReg([DLL_LINE, STEAM_PATH_LINE, '"Universe"="Pub"lic"']),
    userReg([DLL_LINE, STEAM_PATH_LINE, '@="Public"', UNIVERSE_LINE]),
    userReg([DLL_LINE, STEAM_PATH_LINE, '"Universe" = "Public"']),
    userReg([DLL_LINE, STEAM_PATH_LINE, '"Universe"=""', UNIVERSE_LINE]),
    userReg([DLL_LINE, STEAM_PATH_LINE, '""="x"', UNIVERSE_LINE])
  ]),
  {
    id: ID('registry-size-cap'),
    run: (c) => {
      c.mismatchesSized(0)
      c.mismatchesSized(1000)
      c.mismatchesSized(MAX_USER_REG_BYTES)
      c.mismatchesSized(MAX_USER_REG_BYTES + 1)
    }
  },
  {
    id: ID('forwarder-marker'),
    run: (c) => {
      c.forwarder(DLL_MARKER)
      c.forwarder(
        Buffer.concat([Buffer.from('MZ'), Buffer.alloc(300), DLL_MARKER])
      )
      c.forwarder(
        Buffer.concat([
          Buffer.from('MZ'),
          Buffer.alloc(301),
          DLL_MARKER,
          Buffer.alloc(9)
        ])
      )
      c.forwarder(Buffer.from('GameLib steamclient forwarder', 'utf8'))
      c.forwarder(DLL_MARKER.subarray(0, DLL_MARKER.length - 2))
      c.forwarder(Buffer.from('steamclient64.dll\0\0MZ genuine Valve client'))
      c.forwarder(Buffer.alloc(0))
    }
  }
]

const CASES: PureCase[] = [
  {
    id: ID('launch-environment-for-a-steamstub-title'),
    run: (c) => {
      // The chain a launch takes: the game's Windows path first, then the environment and the command parts.
      c.bottleWinPath(BOTTLE_DIR, GAME_EXE)
      c.launch(ENV)
    }
  },
  {
    id: ID('anchor-line'),
    run: (c) => {
      c.anchor(ANCHOR)
    }
  },
  ...MORE_CASES
]

const CASE_IDS = CASES.map((c) => c.id)

function runCase(p: SteamBridgeOracleProfile, def: PureCase): GoldenStep[] {
  const steps: GoldenStep[] = []
  const rec = (op: string, input: unknown, result: unknown): void => {
    steps.push(recordStep(p, op, input, result))
  }
  def.run({
    anchor: (fields) => {
      rec('format_bridge_drm_anchor', { fields }, formatBridgeDrmAnchor(fields))
    },
    noticeReason: (step) => {
      rec('drm_notice_reason', { step }, drmNoticeReason(step))
    },
    stepError: (step, cause) => {
      rec('drm_step_error', { step, cause }, drmStepError(step, cause))
    },
    bottleWinPath: (bottleDir, hostPath) => {
      rec(
        'drm_bottle_win_path',
        { bottleDir, hostPath },
        drmBottleWinPath(bottleDir, hostPath)
      )
    },
    wineDebug: (value) => {
      rec(
        'drm_wine_debug_from_env',
        { value },
        drmWineDebugFromEnv(value ?? undefined) ?? null
      )
    },
    envConstants: () => {
      rec(
        'drm_env_constants',
        {},
        {
          dllpathChannel: DRM_DLLPATH_CHANNEL,
          dlloverridesChannel: DRM_DLLOVERRIDES_CHANNEL,
          launchForm: DRM_LAUNCH_FORM,
          macSteamClientSubpath: [...MAC_STEAM_CLIENT_SUBPATH]
        }
      )
    },
    launch: (input) => {
      rec('drm_launch_environment', input, launchEnvironment(input))
    },
    paths: (probe) => {
      const paths = buildDrmPaths(probe.appFolder)
      rec(
        'build_drm_paths',
        probe,
        paths === null
          ? null
          : {
              root: paths.root,
              valveClientRoot: paths.valveClientRoot,
              runnersRoot: paths.runnersRoot,
              componentRoot: paths.componentRoot,
              traceRoot: paths.traceRoot,
              valveClientDirs: probe.valveClient.map((v) =>
                paths.valveClientDir(v)
              ),
              runnerDirs: probe.runner.map((b) => paths.runnerDir(b)),
              runnerAppPaths: probe.runner.map((b) => paths.runnerAppPath(b)),
              componentDirs: probe.component.map((i) => paths.componentDir(i)),
              traceFiles: probe.trace.map(([a, l]) => paths.traceFile(a, l))
            }
      )
    },
    componentId: (build) => {
      rec(
        'steamclient_layer_component_id',
        { build },
        steamclientLayerComponentId(build)
      )
    },
    launchId: (now) => {
      rec('new_drm_launch_id', { now }, newDrmLaunchId(now))
    },
    registryConstants: () => {
      rec(
        'drm_registry_constants',
        {},
        {
          steamDirSegments: [...DRM_STEAM_DIR_SEGMENTS],
          steamDirWin: DRM_STEAM_DIR_WIN,
          steamclient64Win: DRM_STEAMCLIENT64_WIN,
          helperWin: DRM_HELPER_WIN,
          valveFiles: [...DRM_VALVE_FILES],
          componentFiles: [...DRM_COMPONENT_FILES],
          regAddTimeoutMs: DRM_REG_ADD_TIMEOUT_MS,
          regAddRetries: DRM_REG_ADD_RETRIES,
          maxUserRegBytes: MAX_USER_REG_BYTES
        }
      )
    },
    registryCommands: () => {
      rec('build_drm_registry_commands', {}, buildDrmRegistryCommands())
    },
    mismatches: (text) => {
      rec('drm_registry_mismatches', { text }, drmRegistryMismatches(text))
      rec(
        'drm_registry_staged_in_user_reg',
        { text },
        drmRegistryStagedInUserReg(text)
      )
    },
    mismatchesSized: (chars) => {
      rec(
        'drm_registry_mismatches_sized',
        { chars },
        drmRegistryMismatches(' '.repeat(chars))
      )
    },
    forwarder: (bytes) => {
      rec(
        'is_phase52_forwarder_bytes',
        { bytes: bytes.toString('base64') },
        isPhase52ForwarderBytes(bytes)
      )
    }
  })
  return steps
}

const TAG: GateTag = 'none'

describe('steam bridge oracle: drm_pure', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile((p) => {
      const steps = runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, { family: FAMILY, case: def.id, tag: TAG, steps }),
        MODE
      )
      return Promise.resolve()
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DRM_PURE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_PURE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_PURE_FLOOR)
  })

  it('pins the live launch form the Rust port builds', () => {
    expect(DRM_LAUNCH_FORM).toBe('bin/wine+CX_BOTTLE')
    expect(DRM_DLLPATH_CHANNEL).toBe('not-needed')
    expect(DRM_DLLOVERRIDES_CHANNEL).toBe('dll-option')
  })
})
