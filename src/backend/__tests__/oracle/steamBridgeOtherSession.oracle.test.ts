/**
 * The other-session guard and "Play here" kick oracle (Phase 96-09, D-02 correction, Pitfall 9): the `other_session`
 * golden family the Rust `helper/other_session.rs` owner is held to (record before port, 95.3 Pitfall 1).
 *
 * Drives the real `readOtherSessionPlaying`, `createOtherSessionGuard`, `kickOtherSession` and `answerSteamPlayHere`
 * over a scripted helper run, platform, helper-exists probe and env. Nothing starts a process: `run` is a plain
 * scripted function over the harness's `runHelper` (which records each run as `{ argv, timeoutMs, reply }`), and the
 * helper path is a fixed fake that does not exist on disk (T-96-19: a kick on a live account signs a real session out,
 * so no recorder runs the real `--steam-kick-other-session`). Stderr is scripted fixture text (T-96-20).
 *
 * Each step records the call's input (the platform, whether the helper exists, the env switch, and for Play here the
 * raw appId argument), its answer, every `backend/logger` line it produced, and (through the harness) every helper run
 * and the virtual time. The guard's 2,000 ms settle runs on jest's modern fake timers, one timer at a time, so the wait
 * is an exact virtual time. The helper path is `<HELPER>` wherever it appears.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte.
 */
import {
  createOtherSessionGuard,
  kickOtherSession,
  readOtherSessionPlaying,
  type OtherSessionDeps
} from 'backend/storeManagers/steam/bridge/otherSessionPlaying'
import { answerSteamPlayHere } from 'backend/storeManagers/steam/playHere'
import {
  advanceUntilSettled,
  captureHelperLogs,
  scrubHelperText
} from 'backend/testUtils/steamBridgeOracle/helperRig'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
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

const FAMILY = 'other_session'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count
 * is the floor.
 */
const OTHER_SESSION_FLOOR = 36

/** A fixed fake path: it does not exist on disk, and the injected `exists` probe is what answers for it. */
const HELPER_PATH = '/fixed/bin/steam-bridge-helper'
const SWITCH = 'GAMELIB_STEAM_OTHER_SESSION_CHECK'
const GUARD_APP_ID = '206060'

interface RunReply {
  stdout: string
  stderr: string
  code: number | null
}

/** One scripted helper run: an answer, or a run that throws. */
type Reply = RunReply | { throws: string }

type Op = 'read' | 'guard' | 'kick' | 'playHere'

interface StepDef {
  op: Op
  /** The scripted runs this step consumes, in order. A step that must run nothing scripts none (an unscripted run rejects). */
  replies?: Reply[]
  /** `playHere` only: the raw appId argument the renderer sent. */
  appId?: unknown
}

interface OtherSessionCase {
  id: string
  platform?: NodeJS.Platform
  /** Whether the helper binary exists (default true). */
  helperExists?: boolean
  /** The env handed to the call (default empty, so the check is on). */
  env?: NodeJS.ProcessEnv
  steps: StepDef[]
}

const ID = (name: string): string => `other_session--${name}`
const line = (o: Record<string, unknown>): string => `${JSON.stringify(o)}\n`

const out = (o: Record<string, unknown>, code = 0, stderr = ''): Reply => ({
  stdout: line(o),
  stderr,
  code
})
const raw = (stdout: string, code: number | null = 0, stderr = ''): Reply => ({
  stdout,
  stderr,
  code
})
const throws = (message = 'spawn failed'): Reply => ({ throws: message })

const PLAYING_570 = out({
  result: 'ok',
  loggedOn: 1,
  otherSessionPlaying: 1,
  otherAppId: 570
})
const CLEAR = out({
  result: 'ok',
  loggedOn: 1,
  otherSessionPlaying: 0,
  otherAppId: 0
})
const SIGNED_OUT = out({
  result: 'ok',
  loggedOn: 0,
  otherSessionPlaying: null,
  otherAppId: null
})
const KICKED_CLEARED = out({
  result: 'ok',
  loggedOn: 1,
  otherSessionPlaying: 1,
  otherAppId: 570,
  kicked: 1,
  returned: 1,
  callMs: 0,
  stillPlaying: 0,
  waitMs: 510,
  cleared: 1
})
const KICKED_STILL_PLAYING = out({
  result: 'ok',
  loggedOn: 1,
  otherSessionPlaying: 1,
  otherAppId: 570,
  kicked: 1,
  returned: 1,
  callMs: 0,
  stillPlaying: 1,
  waitMs: 8000,
  cleared: 0
})

/** 100 `A` then 300 `B`: the log keeps the last 300 characters, so only the `B`s. */
const LONG_STDERR = `${'A'.repeat(100)}${'B'.repeat(300)}`

const CASES: OtherSessionCase[] = [
  // ---- the read ----
  {
    id: ID('read-playing-with-app'),
    steps: [{ op: 'read', replies: [PLAYING_570] }]
  },
  {
    id: ID('read-disabled-by-env'),
    env: { [SWITCH]: 'off' },
    steps: [{ op: 'read' }]
  },
  {
    id: ID('read-not-macos'),
    platform: 'linux',
    steps: [{ op: 'read' }]
  },
  {
    id: ID('read-helper-missing'),
    helperExists: false,
    steps: [{ op: 'read' }]
  },
  {
    id: ID('read-run-throws'),
    steps: [{ op: 'read', replies: [throws()] }]
  },
  {
    // A timed-out or truncated run comes back as `code: null`; the result line it printed is never believed.
    id: ID('read-timed-out-code-null'),
    steps: [
      {
        op: 'read',
        replies: [
          raw(
            line({
              result: 'ok',
              loggedOn: 1,
              otherSessionPlaying: 1,
              otherAppId: 570
            }),
            null
          )
        ]
      }
    ]
  },
  {
    id: ID('read-no-result-line-logs-stderr-tail'),
    steps: [{ op: 'read', replies: [raw('', 1, LONG_STDERR)] }]
  },
  {
    id: ID('read-empty-stdout'),
    steps: [{ op: 'read', replies: [raw('', 0, '')] }]
  },
  {
    id: ID('read-blank-stdout'),
    steps: [{ op: 'read', replies: [raw('\n  \n\n', 0, '')] }]
  },
  {
    id: ID('read-non-json-last-line'),
    steps: [
      {
        op: 'read',
        replies: [
          raw(`${line({ result: 'ok', loggedOn: 1 })}steam: not a json line\n`)
        ]
      }
    ]
  },
  {
    id: ID('read-json-non-object-last-line'),
    steps: [{ op: 'read', replies: [raw('42\n')] }]
  },
  {
    id: ID('read-unavailable-with-reason'),
    steps: [
      {
        op: 'read',
        replies: [out({ result: 'unavailable', reason: 'no-steamclient' })]
      }
    ]
  },
  {
    id: ID('read-result-not-ok'),
    steps: [{ op: 'read', replies: [out({ result: 'error' })] }]
  },
  {
    id: ID('read-signed-out'),
    steps: [{ op: 'read', replies: [SIGNED_OUT] }]
  },
  {
    id: ID('read-playing-app-zero-is-null'),
    steps: [
      {
        op: 'read',
        replies: [
          out({
            result: 'ok',
            loggedOn: 1,
            otherSessionPlaying: 1,
            otherAppId: 0
          })
        ]
      }
    ]
  },
  {
    id: ID('read-clear'),
    steps: [{ op: 'read', replies: [CLEAR] }]
  },
  {
    id: ID('read-unknown-playing-value'),
    steps: [
      {
        op: 'read',
        replies: [
          out({
            result: 'ok',
            loggedOn: 1,
            otherSessionPlaying: null,
            otherAppId: null
          })
        ]
      }
    ]
  },
  // ---- the guard ----
  {
    // The first `clear` after a signed-out reading waits 2,000 ms and reads again; only the second answer counts.
    id: ID('guard-signed-out-then-clear-settles-and-rereads'),
    steps: [
      { op: 'guard', replies: [SIGNED_OUT] },
      { op: 'guard', replies: [CLEAR, CLEAR] }
    ]
  },
  {
    // A second unknown with the same reason is not logged twice; a different reason is.
    id: ID('guard-unknown-reason-logged-once'),
    steps: [
      { op: 'guard', replies: [SIGNED_OUT] },
      { op: 'guard', replies: [SIGNED_OUT] },
      { op: 'guard', replies: [throws()] }
    ]
  },
  {
    id: ID('guard-playing-logs-the-refusal'),
    steps: [{ op: 'guard', replies: [PLAYING_570] }]
  },
  // ---- the kick ----
  {
    id: ID('kick-disabled'),
    env: { [SWITCH]: 'off' },
    steps: [{ op: 'kick' }]
  },
  {
    id: ID('kick-not-macos'),
    platform: 'win32',
    steps: [{ op: 'kick' }]
  },
  {
    id: ID('kick-helper-missing'),
    helperExists: false,
    steps: [{ op: 'kick' }]
  },
  {
    id: ID('kick-run-throws'),
    steps: [{ op: 'kick', replies: [throws()] }]
  },
  {
    id: ID('kick-no-result-line'),
    steps: [{ op: 'kick', replies: [raw('', 1, '  steam went away  ')] }]
  },
  {
    id: ID('kick-unavailable-reason'),
    steps: [
      {
        op: 'kick',
        replies: [out({ result: 'unavailable', reason: 'method-unverified' })]
      }
    ]
  },
  {
    id: ID('kick-signed-out'),
    steps: [{ op: 'kick', replies: [SIGNED_OUT] }]
  },
  {
    id: ID('kick-nobody-playing-is-already-clear'),
    steps: [
      {
        op: 'kick',
        replies: [
          out({
            result: 'ok',
            loggedOn: 1,
            otherSessionPlaying: 0,
            otherAppId: 0,
            kicked: 0,
            reason: 'nobody-playing'
          })
        ]
      }
    ]
  },
  {
    id: ID('kick-declined-other-reason-fails'),
    steps: [
      {
        op: 'kick',
        replies: [
          out({
            result: 'ok',
            loggedOn: 1,
            otherSessionPlaying: 1,
            otherAppId: 570,
            kicked: 0,
            reason: 'method-unverified'
          })
        ]
      }
    ]
  },
  {
    id: ID('kick-cleared'),
    steps: [{ op: 'kick', replies: [KICKED_CLEARED] }]
  },
  {
    id: ID('kick-still-playing'),
    steps: [{ op: 'kick', replies: [KICKED_STILL_PLAYING] }]
  },
  {
    id: ID('kick-cleared-missing-is-helper-failed'),
    steps: [
      {
        op: 'kick',
        replies: [
          out({
            result: 'ok',
            loggedOn: 1,
            otherSessionPlaying: 1,
            otherAppId: 570,
            kicked: 1,
            returned: 1
          })
        ]
      }
    ]
  },
  // ---- Play here ----
  {
    id: ID('play-here-non-string-appid'),
    steps: [{ op: 'playHere', appId: 3205720 }]
  },
  {
    id: ID('play-here-eleven-digits'),
    steps: [{ op: 'playHere', appId: '12345678901' }]
  },
  {
    id: ID('play-here-valid-appid-cleared'),
    steps: [{ op: 'playHere', appId: '3205720', replies: [KICKED_CLEARED] }]
  },
  {
    id: ID('play-here-valid-appid-still-playing'),
    steps: [
      { op: 'playHere', appId: '3205720', replies: [KICKED_STILL_PLAYING] }
    ]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** A plain, JSON-safe copy (`undefined` becomes `null`). */
const plain = (value: unknown): unknown =>
  value === undefined ? null : (JSON.parse(JSON.stringify(value)) as unknown)

/** The helper path is `<HELPER>` wherever it appears in a recorded step. */
const scrub = <T>(value: T): T =>
  JSON.parse(
    scrubHelperText(JSON.stringify(value) ?? 'null', {
      helperPath: HELPER_PATH,
      stateDir: '/fixed/state',
      secret: ''
    })
  ) as T

async function runCase(
  p: SteamBridgeOracleProfile,
  def: OtherSessionCase
): Promise<GoldenStep[]> {
  // Fake `setTimeout`, `clearTimeout` and `Date` (the harness pinned `Date` only): the guard's settle is a virtual wait.
  jest.useFakeTimers({
    now: Date.now(),
    doNotFake: [
      'hrtime',
      'nextTick',
      'performance',
      'queueMicrotask',
      'requestAnimationFrame',
      'cancelAnimationFrame',
      'requestIdleCallback',
      'cancelIdleCallback',
      'setImmediate',
      'clearImmediate',
      'setInterval',
      'clearInterval'
    ]
  })
  // The recording is platform-stable: pin the host platform and clear the shell override a developer may carry.
  const platformDescriptor = Object.getOwnPropertyDescriptor(
    process,
    'platform'
  ) as PropertyDescriptor
  Object.defineProperty(process, 'platform', {
    ...platformDescriptor,
    value: 'darwin'
  })
  const savedSwitch = process.env[SWITCH]
  delete process.env[SWITCH]
  const savedRoot = process.env.GAMELIB_STEAM_ROOT_DEFAULT
  delete process.env.GAMELIB_STEAM_ROOT_DEFAULT

  try {
    const logs = captureHelperLogs()
    const platform = def.platform ?? 'darwin'
    const helperExists = def.helperExists ?? true
    const env = def.env ?? {}
    const callInput = {
      platform,
      helperExists,
      env: { [SWITCH]: env[SWITCH] ?? null }
    }
    const host = { platform, exists: () => helperExists, env }
    const deps: OtherSessionDeps = {
      ...host,
      paths: { steamBridgeHelperPath: HELPER_PATH },
      run: async (file, args, timeoutMs) =>
        (await p.runHelper([file, ...args], timeoutMs)) as RunReply
    }
    // One guard instance across the steps of a case: it carries the signed-out memory and the logged reasons.
    let guard: ReturnType<typeof createOtherSessionGuard> | undefined

    const steps: GoldenStep[] = []
    for (const stepDef of def.steps) {
      for (const reply of stepDef.replies ?? []) {
        p.scriptSpawn(
          'throws' in reply
            ? () => {
                throw new Error(reply.throws)
              }
            : reply
        )
      }
      let answer: unknown
      let input: unknown = callInput
      if (stepDef.op === 'read') {
        answer = await readOtherSessionPlaying(deps)
      } else if (stepDef.op === 'kick') {
        answer = await kickOtherSession(deps)
      } else if (stepDef.op === 'guard') {
        guard ??= createOtherSessionGuard({ ...deps, appId: GUARD_APP_ID })
        input = { ...callInput, appId: GUARD_APP_ID }
        // The settle is a 2,000 ms timer: advance it one timer at a time so it fires at its exact virtual time.
        const settled = await advanceUntilSettled(guard())
        answer = { verdict: settled.value, settledAtMs: settled.settledAtMs }
      } else {
        input = { ...callInput, appId: stepDef.appId }
        // The kick borrows a SteamGame's helper path and runner; the runner is the scripted helper run.
        const game = {
          deps: {
            paths: { steamBridgeHelperPath: HELPER_PATH },
            runner: {
              run: async (
                file: string,
                args: string[],
                options: { timeoutMs?: number }
              ) => ({
                ...((await p.runHelper(
                  [file, ...args],
                  options.timeoutMs
                )) as RunReply),
                truncated: false,
                timedOut: false
              })
            }
          }
        }
        answer = await answerSteamPlayHere(
          () => game as never,
          stepDef.appId,
          host
        )
      }
      steps.push(
        scrub(recordStep(p, stepDef.op, input, { answer, logs: logs.take() }))
      )
    }
    return steps.map((s) => plain(s) as GoldenStep)
  } finally {
    Object.defineProperty(process, 'platform', platformDescriptor)
    if (savedSwitch === undefined) delete process.env[SWITCH]
    else process.env[SWITCH] = savedSwitch
    if (savedRoot === undefined) delete process.env.GAMELIB_STEAM_ROOT_DEFAULT
    else process.env.GAMELIB_STEAM_ROOT_DEFAULT = savedRoot
  }
}

describe('steam bridge oracle: other_session', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const steps = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain(HELPER_PATH)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, { family: FAMILY, case: def.id, tag: 'none', steps }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, OTHER_SESSION_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, OTHER_SESSION_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, OTHER_SESSION_FLOOR)
  })
})
