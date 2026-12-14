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
 * - `overlay_step_text`: `input` is `{}`, `result` is `[{ step, key, en }]` in step order.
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
const OVERLAY_PURE_FLOOR = 15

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
