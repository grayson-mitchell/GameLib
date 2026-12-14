/**
 * The pure overlay vectors oracle (Phase 97.2-01, D-13): the `overlay_pure` golden family the Rust `overlay::{policy,
 * paths, notice, tokens, input_fix}` modules are held to (record before port, 95 D-03). It drives the real
 * `overlayPolicy.ts` exports. Pure values in, values out: no rig, no spawn, no wine, no CrossOver and no file.
 *
 * A step records `{ op, input, result }`:
 * - `resolve_overlay_enabled`: `input` is `{ platform, userOverride, knownFixOff }` (`userOverride` is dropped from the
 *   record when it is `undefined`), `result` is `{ enabled, source }`;
 * - `parse_overlay_override`: `input` is `{ value }` (dropped when `undefined`), `result` is the word;
 * - `is_abnormal_overlay_exit`: `input` is `{ firstMatchAt?, stoppedAt, wrapperCode? }` (`wrapperCode` may be `null`),
 *   `result` is a boolean;
 * - `build_overlay_paths`: `input` is `{ appFolder, runner }` (the builds each getter is probed with), `result` is `null`
 *   or the three roots and each getter's answer;
 * - `format_overlay_notice_line`: `input` is `{ appId, step, cause }`, `result` is the line;
 * - `format_overlay_exit_notice_line`: `input` is `{ appId }`, `result` is the line;
 * - `overlay_step_error`: `input` is `{ step, cause }`, `result` is `{ status: 'error', step, cause }` (the cause
 *   normalised);
 * - `overlay_steps`: `input` is `{}`, `result` is the six step words in order;
 * - `overlay_step_text`: `input` is `{}`, `result` is `[{ step, key, en }]` in step order;
 * - `append_cx_env_tokens`: `input` is `{ env, tokens }`, `result` is `{ status: 'ok', env }` or `{ status: 'error', cause }`;
 * - `build_overlay_env_vars`, `build_overlay_cx_tokens`: `input` is the builder's args (`inputModulePath` and `probe` are
 *   dropped when absent), `result` is `{ status: 'ok', vars }` / `{ status: 'ok', tokens }` or the `env` step error; one
 *   input records both, in that order;
 * - `merge_overlay_env_vars`: `input` is `{ env, vars }`, `result` is the merged list;
 * - `overlay_input_probe_from_env`: `input` is `{ env, appId, traceRoot, dylibPath, now }` (the two variables a probe reads
 *   are the only members of `env`, an unset one dropped), `result` is the probe or `null`.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import {
  isAbnormalOverlayExit,
  parseOverlayOverride,
  resolveOverlayEnabled
} from 'backend/storeManagers/steam/bridge/overlay/overlayPolicy'
import { buildOverlayPaths } from 'backend/storeManagers/steam/bridge/overlay/overlayPaths'
import {
  appendCxEnvTokens,
  buildOverlayCxTokens,
  buildOverlayEnvVars,
  mergeOverlayEnvVars,
  overlayInputProbeFromEnv
} from 'backend/storeManagers/steam/bridge/overlay/overlayLaunch'
import {
  OVERLAY_STEPS,
  OVERLAY_STEP_TEXT,
  formatOverlayExitNoticeLine,
  formatOverlayNoticeLine,
  overlayStepError,
  type OverlayStep
} from 'backend/storeManagers/steam/bridge/overlay/overlayNotice'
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

const FAMILY = 'overlay_pure'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const OVERLAY_PURE_FLOOR = 35

const ID = (name: string): string => `${FAMILY}--${name}`

interface PathsProbe {
  appFolder: string
  runner: string[]
}

interface Ctx {
  resolve(a: {
    platform: NodeJS.Platform
    userOverride: unknown
    knownFixOff: boolean
  }): void
  parse(value: unknown): void
  abnormal(a: {
    firstMatchAt?: number
    stoppedAt: number
    wrapperCode?: number | null
  }): void
  paths(probe: PathsProbe): void
  noticeLine(appId: string, step: OverlayStep, cause: string): void
  exitNoticeLine(appId: string): void
  stepError(step: OverlayStep, cause: string): void
  steps(): void
  stepText(): void
  appendTokens(env: EnvVar[], tokens: string[]): void
  values(args: OverlayEnvArgs): void
  merge(env: EnvVar[], vars: EnvVar[]): void
  probeFromEnv(a: ProbeArgs): void
}

type EnvVar = { key: string; value: string }

type OverlayEnvArgs = Parameters<typeof buildOverlayEnvVars>[0]

interface ProbeArgs {
  env: Record<string, string | undefined>
  appId: string
  traceRoot: string
  dylibPath: string
  now: number
}

/** A synthetic home, never the profile's: a recorded path must not hold a real one. */
const STEAM_BIN =
  '/h/Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS'
const SHIM = '/r/GameLib.app/Resources/overlay/overlay_shim.dylib'
const INPUT = '/r/GameLib.app/Resources/overlay/overlay_input.dylib'
const PROBE_DYLIB = '/r/GameLib.app/Resources/overlay/overlay_probe.dylib'
const TRACE_ROOT =
  '/g/a b/Library/Application Support/GameLib/steam-bridge/overlay/trace'

/** An overlay env input every field of which is valid; a case changes what it is about. */
const ARGS: OverlayEnvArgs = {
  appId: '620',
  shimPath: SHIM,
  steamBinDir: STEAM_BIN
}

const PROBE = {
  dylibPath: PROBE_DYLIB,
  logPath: `${TRACE_ROOT}/input-probe-620-1700000000000.log`
}

/** Paths the safe-path rule refuses: relative, empty, a control character, a quote or a colon. */
const UNSAFE_PATHS = [
  '',
  'rel/x.dylib',
  './x.dylib',
  "/a'b.dylib",
  '/a:b.dylib',
  '/a\nb.dylib',
  '/a\tb.dylib',
  '/a\u0000b.dylib',
  '/a\u007fb.dylib',
  'C:\\x.dylib'
]

const OVERLAY_VARS: EnvVar[] = [
  { key: 'DYLD_INSERT_LIBRARIES', value: `${SHIM}:/s/loader:/s/renderer` },
  { key: 'SteamOverlayGameId', value: '620' },
  { key: 'SteamGameId', value: '620' },
  { key: 'SteamAppId', value: '620' }
]

const OVERLAY_VARS_WITH_PROBE: EnvVar[] = [
  ...OVERLAY_VARS,
  { key: 'GAMELIB_OVERLAY_PROBE_LOG', value: PROBE.logPath },
  { key: 'GAMELIB_OVERLAY_RELEASE_EXPERIMENT', value: 'cb:release' }
]

function probeArgs(env: Record<string, string | undefined>): ProbeArgs {
  return {
    env,
    appId: '620',
    traceRoot: TRACE_ROOT,
    dylibPath: PROBE_DYLIB,
    now: 1700000000000
  }
}

interface PureCase {
  id: string
  run(ctx: Ctx): void
}

const KNOWN_FIX = [false, true]

/** Every override a stored config could hold: the two words, the default word, near misses and non-strings. */
const OVERRIDES: unknown[] = [
  'on',
  'off',
  'automatic',
  'ON',
  'Off',
  ' on',
  '',
  5,
  true,
  null,
  undefined,
  {},
  ['on']
]

/** A case over resolve inputs, one step per input. */
function resolves(
  name: string,
  platforms: NodeJS.Platform[],
  overrides: unknown[]
): PureCase {
  return {
    id: ID(name),
    run: (c) => {
      for (const platform of platforms) {
        for (const userOverride of overrides) {
          for (const knownFixOff of KNOWN_FIX) {
            c.resolve({ platform, userOverride, knownFixOff })
          }
        }
      }
    }
  }
}

const APP_FOLDER = '/g/a b/Library/Application Support/GameLib'

const BUILDS = [
  '26.3.0.39832',
  '1.2.3',
  '1.2.3.4.5',
  '12.34.56.78',
  '1.2',
  '1',
  '1.2.3.4.5.6',
  '12345.1.2',
  '1.2.3.',
  '1..3',
  'a.b.c',
  '../x',
  '..',
  'a/b',
  '',
  ' 26.3.0.39832',
  '26.3.0.39832 ',
  '26.3.0.39832\n'
]

const APP_FOLDERS = [
  APP_FOLDER,
  '/g/x/../a//b/./c/',
  '/',
  '/g/a\u007fb',
  'g/a',
  './g',
  '',
  '/g/a\u0001b',
  '/g/a\nb',
  '/g/a\tb',
  'C:\\Users\\g',
  '/..'
]

const PLAIN_CAUSES = [
  'overlay shim is not a file',
  'cp failed: no space\nINJECT',
  'a b  [c] {d} (e) "f" \'g\' `h` $i ;j |k &l <m> n\\o',
  'tab\there\r\nline',
  'paths /a/b:c@d+e=f,g-h_i.j',
  '   padded   ',
  '',
  '\u0000\u0001',
  'unknown',
  'x'.repeat(160),
  'x'.repeat(161),
  'x'.repeat(400),
  `${'a'.repeat(158)} b`,
  `${'a'.repeat(159)} b`,
  'caf\u00e9 \u65e5\u672c \ud83d\ude00 end',
  `${'a'.repeat(158)}\ud83d\ude00`,
  `${'a'.repeat(159)}\ud83d\ude00`,
  'nbsp\u00a0here\u2003and\ufeffthere\u3000x',
  'nel\u0085here',
  '\u00a0',
  '\ufeff x \ufeff',
  'del\u007fhere'
]

const APP_IDS = [
  '620',
  '219990',
  '0',
  '1234567890',
  '12345678901',
  'abc',
  '',
  '12 3',
  '-1',
  '1.5',
  '\uff11\uff12',
  '620\n[bridge-notice] appId=1',
  ' 620'
]

const CASES: PureCase[] = [
  {
    id: ID('policy-darwin-default-on'),
    run: (c) => {
      c.resolve({
        platform: 'darwin',
        userOverride: undefined,
        knownFixOff: false
      })
    }
  },
  resolves('policy-non-darwin-is-always-off', ['linux', 'win32'], OVERRIDES),
  resolves('policy-darwin-every-override', ['darwin'], OVERRIDES),
  {
    id: ID('parse-override-values'),
    run: (c) => OVERRIDES.forEach((v) => c.parse(v))
  },
  {
    id: ID('abnormal-exit-never-seen-is-not-abnormal'),
    run: (c) => {
      for (const wrapperCode of [0, 1, null, undefined]) {
        c.abnormal({ stoppedAt: 1700000000000, wrapperCode })
        c.abnormal({ stoppedAt: 0, wrapperCode })
      }
    }
  },
  {
    id: ID('abnormal-exit-window-and-wrapper-code'),
    run: (c) => {
      const first = 1700000000000
      for (const lifetime of [0, 1, 1000, 29999, 30000, 30001, 60000]) {
        for (const wrapperCode of [0, 1, -1, 137, null, undefined]) {
          c.abnormal({
            firstMatchAt: first,
            stoppedAt: first + lifetime,
            wrapperCode
          })
        }
      }
    }
  },
  {
    id: ID('abnormal-exit-stopped-before-first-match'),
    run: (c) => {
      c.abnormal({ firstMatchAt: 1700000000500, stoppedAt: 1700000000000 })
      c.abnormal({
        firstMatchAt: 1700000000500,
        stoppedAt: 1700000000000,
        wrapperCode: 0
      })
      c.abnormal({ firstMatchAt: 0, stoppedAt: 0, wrapperCode: 0 })
      c.abnormal({ firstMatchAt: 0, stoppedAt: 30000, wrapperCode: 2 })
      c.abnormal({ firstMatchAt: 0, stoppedAt: 30001, wrapperCode: 2 })
    }
  },
  {
    id: ID('paths-layout-and-runner-getters'),
    run: (c) => c.paths({ appFolder: APP_FOLDER, runner: BUILDS })
  },
  {
    id: ID('paths-app-folder-rules'),
    run: (c) => {
      for (const appFolder of APP_FOLDERS) {
        c.paths({ appFolder, runner: ['26.3.0.39832', '1.2.3'] })
      }
    }
  },
  {
    id: ID('notice-line-per-step'),
    run: (c) => {
      for (const step of OVERLAY_STEPS) {
        c.noticeLine('219990', step, 'overlay shim is not a file')
      }
    }
  },
  {
    id: ID('notice-line-cause-token'),
    run: (c) =>
      PLAIN_CAUSES.forEach((cause) => c.noticeLine('620', 'env', cause))
  },
  {
    id: ID('notice-line-app-id'),
    run: (c) => APP_IDS.forEach((id) => c.noticeLine(id, 'clone', 'cp failed'))
  },
  {
    id: ID('exit-notice-line'),
    run: (c) => APP_IDS.forEach((id) => c.exitNoticeLine(id))
  },
  {
    id: ID('step-error-normalises-the-cause'),
    run: (c) => {
      // A lone surrogate is not text a golden can hold, so the cut-through-a-pair causes are token-only (notice line).
      const text = PLAIN_CAUSES.filter(
        (cause) => !/[\ud800-\udfff]/.test(cause)
      )
      text.forEach((cause) => c.stepError('env', cause))
      for (const step of OVERLAY_STEPS) c.stepError(step, 'a  b\nc')
    }
  },
  {
    id: ID('step-words-and-text'),
    run: (c) => {
      c.steps()
      c.stepText()
    }
  },

  // ----- the CX_ENV merge -----------------------------------------------------------------------
  {
    id: ID('cx-env-appends-to-nothing-or-to-the-first-entry'),
    run: (c) => {
      const tokens = ['A=1', "B='x y'"]
      c.appendTokens([], tokens)
      c.appendTokens([{ key: 'WINEESYNC', value: '1' }], tokens)
      c.appendTokens([{ key: 'CX_ENV', value: 'K=v' }], tokens)
      c.appendTokens(
        [
          { key: 'A', value: '1' },
          { key: 'cx_env', value: 'K=v' },
          { key: 'B', value: '2' }
        ],
        tokens
      )
      c.appendTokens([{ key: 'Cx_Env', value: '' }], tokens)
      c.appendTokens(
        [
          { key: 'CX_ENV', value: 'first' },
          { key: 'cx_env', value: 'second' }
        ],
        tokens
      )
    }
  },
  {
    id: ID('cx-env-empty-and-single-token-lists'),
    run: (c) => {
      c.appendTokens([], [])
      c.appendTokens([{ key: 'CX_ENV', value: 'A=1' }], [])
      c.appendTokens([{ key: 'CX_ENV', value: 'A=1' }], [''])
      c.appendTokens([], ['ONE=1'])
    }
  },
  {
    id: ID('cx-env-refuses-a-second-quote-in-a-quoted-value'),
    run: (c) => {
      const env = [{ key: 'WINEESYNC', value: '1' }]
      for (const token of [
        "K='a'b'",
        "K='a''",
        "'''",
        "K='a'b'c'",
        "K=a'b'c",
        "K='it's'"
      ]) {
        c.appendTokens(env, [token])
        c.appendTokens(env, ['OK=1', token])
      }
    }
  },
  {
    id: ID('cx-env-accepts-the-quote-shapes-the-check-lets-through'),
    run: (c) => {
      const env = [{ key: 'WINEESYNC', value: '1' }]
      for (const token of [
        "K='a'",
        "K=''",
        "K='",
        "K=a'",
        "K=a'b",
        "'",
        'K=plain',
        ''
      ]) {
        c.appendTokens(env, [token])
      }
    }
  },

  // ----- the env values and the CX_ENV tokens ---------------------------------------------------
  {
    id: ID('env-values-shim-loader-renderer-and-ids'),
    run: (c) => {
      c.values(ARGS)
      c.values({ ...ARGS, appId: '1' })
      c.values({ ...ARGS, appId: '1234567890' })
    }
  },
  {
    id: ID('env-values-steam-dir-is-joined-lexically'),
    run: (c) => {
      for (const steamBinDir of [
        '/s/MacOS/',
        '/s//MacOS/./x/..',
        '/s/a b/(1)/MacOS',
        '/',
        '/s/MacOS/../../..'
      ]) {
        c.values({ ...ARGS, steamBinDir })
      }
    }
  },
  {
    id: ID('env-values-input-module-follows-the-renderer'),
    run: (c) => c.values({ ...ARGS, inputModulePath: INPUT })
  },
  {
    id: ID('env-values-unsafe-input-module-is-dropped'),
    run: (c) => {
      for (const inputModulePath of UNSAFE_PATHS) {
        c.values({ ...ARGS, inputModulePath })
      }
    }
  },
  {
    id: ID('env-values-probe-goes-last-with-its-log'),
    run: (c) => c.values({ ...ARGS, probe: PROBE })
  },
  {
    id: ID('env-values-release-experiment-is-an-allowlist'),
    run: (c) => {
      for (const experiment of [
        'cb:release',
        'cb:release+block',
        'key:release',
        'key:release+block',
        'garbage',
        '',
        'CB:RELEASE',
        'cb:release\n'
      ]) {
        c.values({ ...ARGS, probe: { ...PROBE, experiment } })
      }
    }
  },
  {
    id: ID('env-values-input-module-is-dropped-beside-a-probe'),
    run: (c) => {
      c.values({ ...ARGS, inputModulePath: INPUT, probe: PROBE })
      c.values({
        ...ARGS,
        inputModulePath: INPUT,
        probe: { ...PROBE, experiment: 'cb:release' }
      })
    }
  },
  {
    id: ID('env-values-unsafe-probe-is-dropped-and-the-input-module-stays'),
    run: (c) => {
      for (const bad of UNSAFE_PATHS) {
        c.values({
          ...ARGS,
          inputModulePath: INPUT,
          probe: { ...PROBE, dylibPath: bad }
        })
        c.values({
          ...ARGS,
          inputModulePath: INPUT,
          probe: { ...PROBE, logPath: bad, experiment: 'key:release' }
        })
      }
    }
  },
  {
    id: ID('env-values-unsafe-shim-or-steam-dir-is-refused'),
    run: (c) => {
      for (const bad of UNSAFE_PATHS) {
        c.values({ ...ARGS, shimPath: bad })
        c.values({ ...ARGS, steamBinDir: bad })
      }
      c.values({ ...ARGS, shimPath: '/r/a:b.dylib', steamBinDir: '/s/a b' })
    }
  },
  {
    id: ID('env-values-bad-app-id-is-refused-first'),
    run: (c) => {
      for (const appId of [
        'abc',
        '',
        '12345678901',
        '1 2',
        '-1',
        '1.5',
        '１',
        '620\n'
      ]) {
        c.values({ ...ARGS, appId })
        c.values({ ...ARGS, appId, shimPath: 'rel' })
      }
    }
  },
  {
    id: ID('env-merge-replaces-our-keys-and-keeps-the-rest'),
    run: (c) => {
      const vars = OVERLAY_VARS
      c.merge([], vars)
      c.merge([{ key: 'WINEESYNC', value: '1' }], vars)
      c.merge(
        [
          { key: 'SteamAppId', value: '1' },
          { key: 'SteamGameId', value: '1' },
          { key: 'SteamOverlayGameId', value: '1' },
          { key: 'WINEESYNC', value: '1' }
        ],
        vars
      )
      c.merge(
        [
          { key: 'steamappid', value: 'kept' },
          { key: 'STEAMGAMEID', value: 'kept' },
          { key: 'OTHER', value: 'kept' }
        ],
        vars
      )
      c.merge(
        [
          { key: 'GAMELIB_OVERLAY_PROBE_LOG', value: '/old.log' },
          { key: 'GAMELIB_OVERLAY_RELEASE_EXPERIMENT', value: 'old' }
        ],
        vars
      )
      c.merge(
        [
          { key: 'GAMELIB_OVERLAY_PROBE_LOG', value: '/old.log' },
          { key: 'GAMELIB_OVERLAY_RELEASE_EXPERIMENT', value: 'old' }
        ],
        OVERLAY_VARS_WITH_PROBE
      )
    }
  },
  {
    id: ID('env-merge-keeps-an-existing-dyld-after-ours'),
    run: (c) => {
      const vars = OVERLAY_VARS
      c.merge([{ key: 'DYLD_INSERT_LIBRARIES', value: '/x.dylib' }], vars)
      c.merge([{ key: 'DYLD_INSERT_LIBRARIES', value: '"/x.dylib"' }], vars)
      c.merge([{ key: 'DYLD_INSERT_LIBRARIES', value: '""' }], vars)
      c.merge([{ key: 'DYLD_INSERT_LIBRARIES', value: '"' }], vars)
      c.merge([{ key: 'DYLD_INSERT_LIBRARIES', value: '' }], vars)
      c.merge([{ key: 'DYLD_INSERT_LIBRARIES', value: '"a":"b"' }], vars)
      c.merge(
        [
          { key: 'A', value: '1' },
          { key: 'DYLD_INSERT_LIBRARIES', value: '/x.dylib' },
          { key: 'DYLD_INSERT_LIBRARIES', value: '"/y.dylib"' },
          { key: 'B', value: '2' }
        ],
        vars
      )
      c.merge([{ key: 'dyld_insert_libraries', value: '/kept' }], vars)
    }
  },

  // ----- the dev input probe --------------------------------------------------------------------
  {
    id: ID('probe-arms-only-on-exactly-one'),
    run: (c) => {
      for (const probe of [
        '1',
        '0',
        'true',
        '',
        '2',
        ' 1',
        '1 ',
        '01',
        'yes',
        undefined
      ]) {
        c.probeFromEnv(probeArgs({ GAMELIB_OVERLAY_INPUT_PROBE: probe }))
      }
      c.probeFromEnv(probeArgs({}))
      c.probeFromEnv(
        probeArgs({ GAMELIB_OVERLAY_RELEASE_EXPERIMENT: 'cb:release' })
      )
    }
  },
  {
    id: ID('probe-keeps-only-a-listed-release-experiment'),
    run: (c) => {
      for (const experiment of [
        'cb:release',
        'cb:release+block',
        'key:release',
        'key:release+block',
        'garbage',
        '',
        'CB:RELEASE',
        'cb:release ',
        undefined
      ]) {
        c.probeFromEnv(
          probeArgs({
            GAMELIB_OVERLAY_INPUT_PROBE: '1',
            GAMELIB_OVERLAY_RELEASE_EXPERIMENT: experiment
          })
        )
      }
    }
  },
  {
    id: ID('probe-log-is-named-for-the-app-and-the-clock'),
    run: (c) => {
      const env = { GAMELIB_OVERLAY_INPUT_PROBE: '1' }
      for (const now of [0, 1, 1700000000000, 9007199254740991]) {
        c.probeFromEnv({ ...probeArgs(env), now })
      }
      for (const appId of ['1', '620', '1234567890']) {
        c.probeFromEnv({ ...probeArgs(env), appId })
      }
      for (const traceRoot of [
        '/g/a b/trace/',
        '/g//trace/./x/..',
        '/g/trace (1)'
      ]) {
        c.probeFromEnv({ ...probeArgs(env), traceRoot })
      }
    }
  },
  {
    id: ID('probe-app-id-must-be-digits'),
    run: (c) => {
      const env = { GAMELIB_OVERLAY_INPUT_PROBE: '1' }
      for (const appId of ['../../x', 'abc', '', '12345678901', '6/20']) {
        c.probeFromEnv({ ...probeArgs(env), appId })
      }
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

function runCase(p: SteamBridgeOracleProfile, def: PureCase): GoldenStep[] {
  const steps: GoldenStep[] = []
  const rec = (op: string, input: unknown, result: unknown): void => {
    steps.push(recordStep(p, op, input, result))
  }
  def.run({
    resolve: (a) => {
      rec('resolve_overlay_enabled', a, resolveOverlayEnabled(a))
    },
    parse: (value) => {
      rec('parse_overlay_override', { value }, parseOverlayOverride(value))
    },
    abnormal: (a) => {
      rec('is_abnormal_overlay_exit', a, isAbnormalOverlayExit(a))
    },
    paths: (probe) => {
      const paths = buildOverlayPaths(probe.appFolder)
      rec(
        'build_overlay_paths',
        probe,
        paths === null
          ? null
          : {
              root: paths.root,
              runnersRoot: paths.runnersRoot,
              traceRoot: paths.traceRoot,
              runnerDirs: probe.runner.map((b) => paths.runnerDir(b)),
              runnerCxRoots: probe.runner.map((b) => paths.runnerCxRoot(b))
            }
      )
    },
    noticeLine: (appId, step, cause) => {
      rec(
        'format_overlay_notice_line',
        { appId, step, cause },
        formatOverlayNoticeLine(appId, step, cause)
      )
    },
    exitNoticeLine: (appId) => {
      rec(
        'format_overlay_exit_notice_line',
        { appId },
        formatOverlayExitNoticeLine(appId)
      )
    },
    stepError: (step, cause) => {
      rec('overlay_step_error', { step, cause }, overlayStepError(step, cause))
    },
    steps: () => {
      rec('overlay_steps', {}, [...OVERLAY_STEPS])
    },
    stepText: () => {
      rec(
        'overlay_step_text',
        {},
        OVERLAY_STEPS.map((step) => ({ step, ...OVERLAY_STEP_TEXT[step] }))
      )
    },
    appendTokens: (env, tokens) => {
      rec(
        'append_cx_env_tokens',
        { env, tokens },
        appendCxEnvTokens(env, tokens)
      )
    },
    values: (args) => {
      rec('build_overlay_env_vars', args, buildOverlayEnvVars(args))
      rec('build_overlay_cx_tokens', args, buildOverlayCxTokens(args))
    },
    merge: (env, vars) => {
      rec(
        'merge_overlay_env_vars',
        { env, vars },
        mergeOverlayEnvVars(env, vars)
      )
    },
    probeFromEnv: (a) => {
      rec(
        'overlay_input_probe_from_env',
        a,
        overlayInputProbeFromEnv(a.env, a) ?? null
      )
    }
  })
  return steps
}

const TAG: GateTag = 'none'

describe('steam bridge oracle: overlay_pure', () => {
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
    syncManifest(FAMILY, CASE_IDS, OVERLAY_PURE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, OVERLAY_PURE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, OVERLAY_PURE_FLOOR)
  })
})
