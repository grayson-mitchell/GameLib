/**
 * The Steam bridge-helper request oracle (Phase 90.1, D-14, T-79-104, T-80-38): the golden/helper
 * family, recorded from the TypeScript before the Rust `helper.rs` port (90.1-11, 90.1-13).
 *
 * Each case calls one request of `steamInstallApp.ts` (`requestSteamInstallApp`,
 * `requestSteamUninstallApp`, `requestSteamValidateApp`, `requestSteamMoveApp`) through the real run
 * seam `createSteamInstallAppRun`, over a scripted `ProcessRunner`. Nothing is ever run: the runner
 * records `{ argv, timeoutMs }` (argv[0] is the helper path) as the step's `spawns` and answers the
 * case's scripted `RunResult`. The step `result` is:
 *  - `outcome`: what the request answered;
 *  - `run`: the runner options the seam passed for each spawn (`timeoutMs`, the 64 KiB
 *    `maxBufferBytes` stdout cap, `windowsHide`, `stdin`, and whether an abort `signal` rode along);
 *  - `logs`: the `backend/logger` warnings the request wrote (the stderr tail included).
 *
 * The refusals before any spawn are pinned with `spawns: []`: a non-numeric or over-long appId, a
 * missing helper, a non-macOS host for uninstall/validate/move, and (op `moveRegisteredSteamGame`,
 * `moveNative.ts`, where the check lives) a picked folder over `STEAM_LIBRARY_PATH_MAX_BYTES`.
 * The host is passed explicitly (`platform`), so the goldens do not depend on the machine.
 *
 * Each case runs in a fresh fake HOME (D-20) with the helper seeded as a file there.
 * `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default compares.
 */
import { join } from 'path'
import type { ProcessRunner, RunOptions } from 'backend/process/types'
import type SteamGame from 'backend/storeManagers/steam/games'
import { moveRegisteredSteamGame } from 'backend/storeManagers/steam/moveNative'
import {
  createSteamInstallAppRun,
  MOVE_WAIT_TIMEOUT_MS,
  requestSteamInstallApp,
  requestSteamMoveApp,
  requestSteamUninstallApp,
  requestSteamValidateApp,
  STEAM_LIBRARY_PATH_MAX_BYTES,
  VALIDATE_WAIT_TIMEOUT_MS
} from 'backend/storeManagers/steam/steamInstallApp'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
  seedFiles,
  steamInstallGoldenMode,
  syncManifest,
  withSteamInstallOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'
import { spyLogs, type LogLine } from './oracleCommon'

const MODE = steamInstallGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const HELPER_FLOOR = 32

const FAMILY = 'helper'

/** The helper, `<HOME>`-relative. */
const HELPER = 'bin/steam-bridge-helper'

const APP_ID = '100'

// ---------------------------------------------------------------------------------------------
// The scripted runner
// ---------------------------------------------------------------------------------------------

/** A scripted helper answer: the `RunResult` fields a case sets (the rest default). */
interface RunReply {
  stdout?: string
  stderr?: string
  code?: number | null
  timedOut?: boolean
  truncated?: boolean
}

/** A reply, or the spawn rejecting with this message. */
type SpawnScript = RunReply | { throws: string }

interface RecordedRunOptions {
  timeoutMs: number | null
  maxBufferBytes: number | null
  windowsHide: boolean | null
  stdin: string | null
  signal: boolean
}

interface HelperWorld {
  runner: Pick<ProcessRunner, 'run'>
  runOptions: RecordedRunOptions[]
  helperPath: string
}

const json = (value: unknown): string => JSON.stringify(value)

function helperWorld(
  p: SteamInstallOracleProfile,
  scripts: SpawnScript[]
): HelperWorld {
  for (const s of scripts) {
    p.scriptSpawn(() => {
      if ('throws' in s) throw new Error(s.throws)
      return s
    })
  }
  const runOptions: RecordedRunOptions[] = []
  const runner: Pick<ProcessRunner, 'run'> = {
    run: async (file: string, args: string[], opts: RunOptions = {}) => {
      runOptions.push({
        timeoutMs: opts.timeoutMs ?? null,
        maxBufferBytes: opts.maxBufferBytes ?? null,
        windowsHide: opts.windowsHide ?? null,
        stdin: opts.stdin ?? null,
        signal: opts.signal !== undefined
      })
      const reply = (await p.runHelper(
        [file, ...args],
        opts.timeoutMs
      )) as RunReply
      return {
        code: 0,
        signal: null,
        stdout: '',
        stderr: '',
        timedOut: false,
        aborted: false,
        truncated: false,
        pid: undefined,
        ...reply
      }
    }
  }
  return { runner, runOptions, helperPath: join(p.home, ...HELPER.split('/')) }
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

type Request =
  | { op: 'requestSteamInstallApp'; appId: string; libraryPath?: string }
  | { op: 'requestSteamUninstallApp'; appId: string; platform: string }
  | {
      op: 'requestSteamValidateApp'
      appId: string
      platform: string
      wait: boolean
    }
  | {
      op: 'requestSteamMoveApp'
      appId: string
      platform: string
      libraryPath: string
      wait: boolean
      addLibrary?: boolean
    }
  | {
      op: 'moveRegisteredSteamGame'
      appId: string
      platform: string
      /** `<HOME>`-relative segments of the picked folder (created before the call). */
      pickedSegments: string[]
    }

interface HelperCase {
  id: string
  tag: GateTag
  request: Request
  /** Seed the helper file (default true). */
  helper?: boolean
  spawns: SpawnScript[]
}

const ok = (fields: Record<string, unknown> = {}): RunReply => ({
  stdout: `${json({ result: 'ok', ...fields })}\n`,
  stderr: '',
  code: 0
})
const line = (
  fields: Record<string, unknown>,
  stderr = '',
  code = 0
): RunReply => ({ stdout: `${json(fields)}\n`, stderr, code })

const install = (
  id: string,
  spawns: SpawnScript[],
  over: Partial<HelperCase> & { libraryPath?: string; appId?: string } = {}
): HelperCase => ({
  id: `helper--install-${id}`,
  tag: 'mac-steam-managed',
  request: {
    op: 'requestSteamInstallApp',
    appId: over.appId ?? APP_ID,
    ...(over.libraryPath !== undefined ? { libraryPath: over.libraryPath } : {})
  },
  ...(over.helper !== undefined ? { helper: over.helper } : {}),
  spawns
})

const uninstall = (
  id: string,
  spawns: SpawnScript[],
  over: { appId?: string; platform?: string } = {}
): HelperCase => ({
  id: `helper--uninstall-${id}`,
  tag: 'refresh-during-install',
  request: {
    op: 'requestSteamUninstallApp',
    appId: over.appId ?? APP_ID,
    platform: over.platform ?? 'darwin'
  },
  spawns
})

const validate = (
  id: string,
  wait: boolean,
  spawns: SpawnScript[],
  over: { appId?: string; platform?: string } = {}
): HelperCase => ({
  id: `helper--validate-${id}`,
  tag: 'none',
  request: {
    op: 'requestSteamValidateApp',
    appId: over.appId ?? APP_ID,
    platform: over.platform ?? 'darwin',
    wait
  },
  spawns
})

const LIBRARY = '/Volumes/Games Drive/SteamLibrary'

const move = (
  id: string,
  spawns: SpawnScript[],
  over: { appId?: string; wait?: boolean; addLibrary?: boolean } = {}
): HelperCase => ({
  id: `helper--move-${id}`,
  tag: 'none',
  request: {
    op: 'requestSteamMoveApp',
    appId: over.appId ?? APP_ID,
    platform: 'darwin',
    libraryPath: LIBRARY,
    wait: over.wait ?? true,
    ...(over.addLibrary ? { addLibrary: true } : {})
  },
  spawns
})

const CASES: HelperCase[] = [
  // --- InstallApp (`--steam-installapp`)
  install('ok', [ok({ folderIndex: 1 })]),
  // A library path with spaces and a quote is one argv element, after `--library` (T-80-38).
  install('ok-library-path', [ok({ folderIndex: 2 })], {
    libraryPath: "/Volumes/Games Drive/Steam's Library"
  }),
  install('ok-without-folder-index', [ok()]),
  install('error', [
    line(
      { result: 'error', eAppUpdateError: 8 },
      'InstallApp: EAppUpdateError 8'
    )
  ]),
  install('unavailable', [
    line({ result: 'unavailable', reason: 'steam-not-running' })
  ]),
  install('unrecognised-result', [
    line({ result: 'refused', reason: 'not-owned' }, 'refused by Steam')
  ]),
  install('helper-missing', [], { helper: false }),
  install('non-numeric-appid', [], { appId: '100; rm -rf /' }),
  install('appid-too-long', [], { appId: '12345678901' }),
  // The seam maps a timeout to `code: null`; with no result line the request is helper-failed.
  install('timeout-no-output', [
    { stdout: '', stderr: 'waiting for Steam', code: 143, timedOut: true }
  ]),
  // A timeout after the result line was printed: the TS still reads the line (code is not read).
  install('timeout-with-result-line', [
    { ...ok({ folderIndex: 0 }), code: 143, timedOut: true }
  ]),
  // The 64 KiB cap cut the result line short: truncated, then no parseable line.
  install('oversize-stdout', [
    {
      stdout: `${'progress\n'.repeat(4)}{"result":"ok","folderIn`,
      stderr: '',
      code: 0,
      truncated: true
    }
  ]),
  install('spawn-throws', [{ throws: 'spawn EACCES' }]),
  // The last non-empty line is the result: log lines before it and blank lines after it are noise.
  install('trailing-noise', [
    {
      stdout: `helper: attaching to Steam\n{"debug":true}\n${json({ result: 'ok', folderIndex: 3 })}\n\n   \n`,
      stderr: '',
      code: 0
    }
  ]),
  install('noise-after-result', [
    {
      stdout: `${json({ result: 'ok', folderIndex: 3 })}\nhelper: detached\n`,
      stderr: 'detach warning',
      code: 0
    }
  ]),
  install('non-object-result-line', [{ stdout: '42\n', stderr: '', code: 0 }]),

  // --- UninstallApp (`--steam-uninstallapp`)
  uninstall('ok', [ok()]),
  uninstall('error-installed-apps', [
    line({ result: 'error', eAppUpdateError: 2, installedApps: 3 })
  ]),
  uninstall('error-installed-apps-negative', [
    line({ result: 'error', eAppUpdateError: 2, installedApps: -1 })
  ]),
  uninstall('unavailable', [
    line({ result: 'unavailable', reason: 'not-signed-in' }, 'no user')
  ]),
  uninstall('unsupported-platform', [], { platform: 'linux' }),
  uninstall('non-numeric-appid', [], { appId: 'abc' }),

  // --- StartValidatingApp (`--steam-validateapp`)
  validate('wait-ok', true, [
    ok({ tracked: true, finished: true, installState: 4 })
  ]),
  validate('no-wait-ok', false, [ok({ tracked: false, reason: 'untracked' })]),
  validate('refused', true, [line({ result: 'refused' }, 'validate refused')]),
  validate('unavailable', true, [
    line({ result: 'unavailable', reason: 'wait-cap' })
  ]),

  // --- CanMoveApp + MoveApp (`--steam-moveapp`)
  move(
    'wait-ok-add-library',
    [
      ok({
        tracked: true,
        finished: true,
        installState: 4,
        folderIndex: 2,
        addedLibrary: true
      })
    ],
    { addLibrary: true }
  ),
  move('not-settled', [
    line({
      result: 'not-settled',
      reason: 'verify-pending',
      installState: 36,
      folderIndex: 1,
      nudged: true
    })
  ]),
  move('error-stage', [
    line({ result: 'error', stage: 'MoveApp', eAppUpdateError: 18 })
  ]),
  move('refused', [line({ result: 'refused', reason: 'already-in-folder' })]),
  move('non-numeric-appid', [], { appId: '1e3' }),

  // The over-long picked folder is refused by moveNative before the helper is asked.
  {
    id: 'helper--move-path-too-long-refused-before-spawn',
    tag: 'none',
    request: {
      op: 'moveRegisteredSteamGame',
      appId: APP_ID,
      platform: 'darwin',
      pickedSegments: [
        'Picked',
        'a'.repeat(100),
        'b'.repeat(100),
        'c'.repeat(100)
      ]
    },
    spawns: []
  }
]

// ---------------------------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------------------------

async function call(
  p: SteamInstallOracleProfile,
  r: Request,
  world: HelperWorld
): Promise<unknown> {
  const deps = {
    paths: { steamBridgeHelperPath: world.helperPath },
    platform: 'platform' in r ? (r.platform as NodeJS.Platform) : undefined,
    run: createSteamInstallAppRun({ runner: world.runner })
  }
  switch (r.op) {
    case 'requestSteamInstallApp':
      return requestSteamInstallApp(
        r.appId,
        r.libraryPath !== undefined ? { libraryPath: r.libraryPath } : {},
        deps
      )
    case 'requestSteamUninstallApp':
      return requestSteamUninstallApp(r.appId, deps)
    case 'requestSteamValidateApp': {
      const controller = new AbortController()
      return requestSteamValidateApp(
        r.appId,
        { wait: r.wait, signal: controller.signal },
        deps
      )
    }
    case 'requestSteamMoveApp': {
      const controller = new AbortController()
      return requestSteamMoveApp(
        r.appId,
        {
          libraryPath: r.libraryPath,
          wait: r.wait,
          signal: controller.signal,
          ...(r.addLibrary ? { addLibrary: true } : {})
        },
        deps
      )
    }
    case 'moveRegisteredSteamGame': {
      const picked = join(p.home, ...r.pickedSegments)
      if (Buffer.byteLength(picked) <= STEAM_LIBRARY_PATH_MAX_BYTES) {
        throw new Error('the picked folder must be over the Steam path cap')
      }
      const game = {
        appId: r.appId,
        deps: { paths: deps.paths, runner: world.runner },
        getGameInfo: () => ({ title: 'Oracle Game', install: {} })
      } as unknown as SteamGame
      // 90.1-25: moveNative's MoveApp request is the Rust shim now; the over-long folder is refused before it is
      // reached, so the request answers nothing here.
      return moveRegisteredSteamGame(game, picked, {
        requestMove: () => Promise.reject(new Error('the helper is not asked')),
        readRunningApp: () => Promise.resolve(0),
        listLibraries: () => Promise.resolve([]),
        reconcile: () => Promise.resolve(),
        platform: r.platform as NodeJS.Platform
      })
    }
  }
}

async function runCase(
  p: SteamInstallOracleProfile,
  c: HelperCase
): Promise<{ seed: Partial<GoldenSeed>; steps: GoldenStep[] }> {
  const files = seedFiles(p, {
    ...(c.helper === false ? {} : { [HELPER]: '' }),
    // The picked folder must exist: moveNative resolves it before the length check.
    ...(c.request.op === 'moveRegisteredSteamGame'
      ? { [`${c.request.pickedSegments.join('/')}/.keep`]: '' }
      : {})
  })
  const world = helperWorld(p, c.spawns)
  const logs: LogLine[] = []
  const restoreLogs = spyLogs(logs, () => 0, ['warning', 'info'])
  try {
    const { op, ...input } = c.request
    const outcome = await call(p, c.request, world)
    const step = recordStep(p, op, input, {
      outcome,
      run: world.runOptions,
      logs: logs.map(({ level, prefix, text }) => ({ level, prefix, text }))
    })
    return { seed: { files }, steps: [step] }
  } finally {
    restoreLogs()
  }
}

afterEach(() => {
  jest.restoreAllMocks()
})

describe(`steam install oracle: ${FAMILY}`, () => {
  const caseIds = CASES.map((c) => c.id)
  const retired = retiredCases(FAMILY, [], MODE)

  it('pins the wait bounds the seam passes', () => {
    expect(VALIDATE_WAIT_TIMEOUT_MS).toBe((21600 + 120) * 1000)
    expect(MOVE_WAIT_TIMEOUT_MS).toBe((21600 + 120) * 1000)
    expect(STEAM_LIBRARY_PATH_MAX_BYTES).toBe(254)
  })

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(async (p) => {
        const { seed, steps } = await runCase(p, c)
        const [step] = steps as [GoldenStep]
        // Every scripted spawn was consumed, and a case scripted with none spawned nothing.
        expect(step.spawns).toHaveLength(c.spawns.length)
        writeOrCompareGolden(
          FAMILY,
          c.id,
          goldenCase(p, {
            family: FAMILY,
            case: c.id,
            tag: c.tag,
            seed,
            steps
          }),
          MODE
        )
      })
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, caseIds, HELPER_FLOOR, MODE)
    assertManifest(FAMILY, caseIds, HELPER_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, HELPER_FLOOR)
  })
})
