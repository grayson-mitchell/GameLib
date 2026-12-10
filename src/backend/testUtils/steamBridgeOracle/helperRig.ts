/**
 * The scripted long-lived helper rig shared by the Phase 96 helper oracles (96-03 `helper_spawn`, and the
 * later helper-facing recorders that reuse it).
 *
 * What it fakes: a `spawnLongLived` runner whose handle is driven by hand. A case pushes stdout and stderr
 * chunks, an exit and a close through `runChunkTimeline`, and the real `ensureHelperSpawned` and
 * `createBridgeHelperRegistry` react exactly as they would to a real helper.
 *
 * What it does not do: start a process, open a socket or arm a timer. Every stream is a string a case
 * wrote, so the sidecar exit contract (unref every handle, no unbounded boot work) is moot here because
 * nothing real is created. The long-lived spawn's env is read for its KEYS and its secret only, and the
 * secret is scrubbed from everything a golden holds (T-96-05).
 *
 * `captureHelperLogs` reads the `logInfo` and `logWarning` mocks the oracle test installs with
 * `jest.mock('backend/logger', ...)`; the rig itself mocks nothing.
 */
import { logInfo, logWarning } from 'backend/logger'
import type { RecordedSpawn } from 'backend/testUtils/steamBridgeOracle/harness'
import type {
  LongLivedHandle,
  LongLivedOptions,
  ProcessRunner
} from 'backend/process/types'

/** One scripted timeline item: a chunk on a pipe, the process exit, or the stdio close. */
export type TimelineItem =
  | { pipe: 'stdout' | 'stderr'; chunk: string }
  | { exit: { code: number | null; signal: NodeJS.Signals | null } }
  | { close: true }

/** What one `spawnLongLived` call received (the env is kept whole here, the golden holds its keys only). */
export interface HelperSpawnRecord {
  program: string
  args: string[]
  id: string
  cwd: string | undefined
  env: NodeJS.ProcessEnv
  replaceEnv: boolean | undefined
}

/** A long-lived handle the case drives by hand. */
export interface ScriptedHelperHandle extends LongLivedHandle {
  pushStdout(chunk: string): void
  pushStderr(chunk: string): void
  exit(result: { code: number | null; signal: NodeJS.Signals | null }): void
  close(): void
  /** Every `kill` call, as its signal (`null` for the default). */
  readonly kills: Array<NodeJS.Signals | null>
  /** How many times `unregister` ran. */
  readonly unregisters: () => number
  /** Runs the teardown the spawner registered (what the runner does at quit). */
  runTeardown(): void
}

export interface ScriptedHelperRunner {
  runner: Pick<ProcessRunner, 'spawnLongLived'>
  /** Every handle spawned, in order. */
  readonly handles: ScriptedHelperHandle[]
  /** Every spawn call, in order. */
  readonly spawns: HelperSpawnRecord[]
}

/**
 * Builds a runner whose `spawnLongLived` records the call and returns a hand-driven handle. `onSpawn`
 * runs synchronously inside the spawn call, so a recorder can file the spawn into the step it belongs to.
 */
export function createScriptedHelperRunner(
  onSpawn?: (spawn: HelperSpawnRecord) => void
): ScriptedHelperRunner {
  const handles: ScriptedHelperHandle[] = []
  const spawns: HelperSpawnRecord[] = []
  const runner: Pick<ProcessRunner, 'spawnLongLived'> = {
    spawnLongLived(
      program: string,
      args: readonly string[],
      opts: LongLivedOptions
    ): LongLivedHandle {
      const record: HelperSpawnRecord = {
        program,
        args: [...args],
        id: opts.id,
        cwd: opts.cwd,
        env: { ...(opts.env ?? {}) },
        replaceEnv: opts.replaceEnv
      }
      spawns.push(record)

      let settleExit: (r: {
        code: number | null
        signal: NodeJS.Signals | null
      }) => void = () => {}
      const exited = new Promise<{
        code: number | null
        signal: NodeJS.Signals | null
      }>((resolve) => {
        settleExit = resolve
      })
      let settleClose: () => void = () => {}
      const closed = new Promise<void>((resolve) => {
        settleClose = resolve
      })
      const kills: Array<NodeJS.Signals | null> = []
      let unregisters = 0

      const handle: ScriptedHelperHandle = {
        id: opts.id,
        pid: undefined,
        exited,
        closed,
        kills,
        unregisters: () => unregisters,
        kill: (signal) => {
          kills.push(signal ?? null)
          return true
        },
        unregister: () => {
          unregisters += 1
        },
        pushStdout: (chunk) => {
          opts.onStdout?.(chunk, undefined as never)
        },
        pushStderr: (chunk) => {
          opts.onStderr?.(chunk, undefined as never)
        },
        exit: (result) => settleExit(result),
        close: () => settleClose(),
        runTeardown: () => {
          if (opts.teardown) opts.teardown(handle)
          else handle.kill('SIGTERM')
        }
      }
      handles.push(handle)
      onSpawn?.(record)
      return handle
    }
  }
  return { runner, handles, spawns }
}

/** One captured `backend/logger` call. */
export interface HelperLog {
  level: 'info' | 'warn'
  message: string
}

/**
 * The `{ level, message }` list of `logInfo` and `logWarning` calls since the last take, in call order
 * across the two. `logInfo` and `logWarning` must be the `jest.fn()`s of the test's `backend/logger` mock.
 */
export function captureHelperLogs(): { take(): HelperLog[] } {
  const info = logInfo as unknown as jest.Mock<unknown, [unknown]>
  const warn = logWarning as unknown as jest.Mock<unknown, [unknown]>
  // Counters start at the mocks' current length, so an earlier case's calls are never taken.
  const seen = { info: info.mock.calls.length, warn: warn.mock.calls.length }
  return {
    take() {
      // `mock.invocationCallOrder` gives one global order across both mocks.
      const entries: Array<HelperLog & { order: number }> = []
      info.mock.calls.slice(seen.info).forEach((call, i) => {
        entries.push({
          level: 'info',
          message: String(call[0]),
          order: info.mock.invocationCallOrder[seen.info + i] ?? 0
        })
      })
      warn.mock.calls.slice(seen.warn).forEach((call, i) => {
        entries.push({
          level: 'warn',
          message: String(call[0]),
          order: warn.mock.invocationCallOrder[seen.warn + i] ?? 0
        })
      })
      seen.info = info.mock.calls.length
      seen.warn = warn.mock.calls.length
      return entries
        .sort((a, b) => a.order - b.order)
        .map(({ level, message }) => ({ level, message }))
    }
  }
}

/** The placeholders a golden spells for the machine-bound values. */
export interface HelperNormalisation {
  helperPath: string
  stateDir: string
  secret: string
}

/** Replaces the secret, the helper path and the state dir in `text` with `<secret>`, `<HELPER>`, `<STATE>`. */
export function scrubHelperText(
  text: string,
  { helperPath, stateDir, secret }: HelperNormalisation
): string {
  let out = text
  if (secret) out = out.split(secret).join('<secret>')
  out = out.split(helperPath).join('<HELPER>')
  out = out.split(stateDir).join('<STATE>')
  return out
}

/**
 * The golden form of one spawn: `argv` is the program then its args, and `reply` holds the cwd, the sorted
 * env KEYS (never a value), the runner id and `replaceEnv`. The secret is `<secret>` wherever it appears.
 */
export function normaliseHelperSpawn(
  spawn: HelperSpawnRecord,
  normalisation: HelperNormalisation
): RecordedSpawn {
  const scrub = (text: string): string => scrubHelperText(text, normalisation)
  return {
    argv: [spawn.program, ...spawn.args].map(scrub),
    timeoutMs: null,
    reply: {
      id: scrub(spawn.id),
      cwd: spawn.cwd === undefined ? null : scrub(spawn.cwd),
      envKeys: Object.keys(spawn.env).sort(),
      replaceEnv: spawn.replaceEnv ?? null
    }
  }
}

/** Yields to the microtask queue enough times for the promise chains the spawner hangs off the handle. */
export async function flushMicrotasks(): Promise<void> {
  for (let i = 0; i < 8; i += 1) await Promise.resolve()
}

/** Applies a timeline to a handle in order, flushing microtasks after each item. */
export async function runChunkTimeline(
  handle: ScriptedHelperHandle,
  timeline: readonly TimelineItem[]
): Promise<void> {
  for (const item of timeline) {
    if ('pipe' in item) {
      if (item.pipe === 'stdout') handle.pushStdout(item.chunk)
      else handle.pushStderr(item.chunk)
    } else if ('exit' in item) {
      handle.exit(item.exit)
    } else {
      handle.close()
    }
    await flushMicrotasks()
  }
}

const PENDING = Symbol('pending')

/** A promise's settled value, or the string `'pending'` while it has not settled. */
export async function peekSettled<T>(
  promise: Promise<T>
): Promise<T | 'pending'> {
  const answer = await Promise.race([promise, Promise.resolve(PENDING)])
  return answer === PENDING ? 'pending' : answer
}
