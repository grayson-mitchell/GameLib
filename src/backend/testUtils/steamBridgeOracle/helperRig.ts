/**
 * The scripted long-lived helper rig shared by the Phase 96 helper oracles (96-03 `helper_spawn`, and the
 * later helper-facing recorders that reuse it).
 *
 * What it fakes: a `spawnLongLived` runner whose handle is driven by hand. A case pushes stdout and stderr
 * chunks, an exit and a close through `runChunkTimeline`, and the real `ensureHelperSpawned` and
 * `createBridgeHelperRegistry` react exactly as they would to a real helper.
 *
 * What it does not do: start a process, open a socket or arm a timer of its own. Every stream is a string a
 * case wrote, so the sidecar exit contract (unref every handle, no unbounded boot work) is moot here because
 * nothing real is created. The readiness recorder (96-05) adds a scripted `node:net` socket and a scripted
 * bounded `run`, both in this file, and drives virtual time with `advanceUntilSettled`. The long-lived spawn's env is read for its KEYS and its secret only, and the
 * secret is scrubbed from everything a golden holds (T-96-05).
 *
 * `captureHelperLogs` reads the `logInfo` and `logWarning` mocks the oracle test installs with
 * `jest.mock('backend/logger', ...)`; the rig itself mocks nothing.
 */
import { EventEmitter } from 'node:events'
import { logInfo, logWarning } from 'backend/logger'
import {
  PINNED_NOW_MS,
  type RecordedSpawn
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  decodeRequest,
  encodeResponse
} from 'backend/storeManagers/steam/bridge/protocol'
import type {
  LongLivedHandle,
  LongLivedOptions,
  ProcessRunner,
  RunOptions,
  RunResult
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
  runner: Pick<ProcessRunner, 'spawnLongLived' | 'run'>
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
  onSpawn?: (spawn: HelperSpawnRecord) => void,
  onRun?: (call: {
    file: string
    args: string[]
    timeoutMs: number | null
  }) => Promise<Pick<RunResult, 'stdout' | 'stderr' | 'code'>>
): ScriptedHelperRunner {
  const handles: ScriptedHelperHandle[] = []
  const spawns: HelperSpawnRecord[] = []
  const runner: Pick<ProcessRunner, 'spawnLongLived' | 'run'> = {
    /**
     * A bounded run (the other-session helper). `onRun` answers it; a rig built without one rejects, so
     * an unscripted run is a loud failure and never a hang.
     */
    async run(
      file: string,
      args: readonly string[],
      opts?: RunOptions
    ): Promise<RunResult> {
      if (!onRun) throw new Error(`unscripted helper run: ${file}`)
      const reply = await onRun({
        file,
        args: [...args],
        timeoutMs: opts?.timeoutMs ?? null
      })
      return {
        code: reply.code,
        signal: null,
        stdout: reply.stdout,
        stderr: reply.stderr,
        timedOut: false,
        aborted: false,
        truncated: false,
        pid: undefined
      }
    },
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

/**
 * Yields to the microtask queue enough times for the promise chains the spawner hangs off the handle.
 *
 * @public consumed by the helper recorders that drive their own timelines (96-08)
 */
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

// ---------------------------------------------------------------------------------------------
// The scripted probe socket (96-05)
// ---------------------------------------------------------------------------------------------

/** What a scripted connection does with one frame the code under test wrote. */
export type SocketFrameStep =
  /** Answers with this status and return blob (hex), the way the helper does. */
  | { answer: { status: number; retBlobHex?: string } }
  /** Never answers: the probe's own timer ends the wait. */
  | 'silent'
  /** Resets the connection (an `error` event, as a reset peer produces). */
  | 'close'

/** One connection: refused outright, or one step per frame written, in order. */
export type SocketConnectionScript = 'refuse' | SocketFrameStep[]

/** The answer to a frame, as a step. */
export const answerWith = (
  status: number,
  retBlobHex?: string
): SocketFrameStep => ({
  answer: { status, ...(retBlobHex === undefined ? {} : { retBlobHex }) }
})

/** One frame the probe wrote, decoded, with what the script did with it. */
interface RecordedSocketFrame {
  atMs: number
  ordinal: number
  slot: number
  requestId: number
  /** The arg blob as hex, the launch secret's ASCII bytes spelled `<secret>`. */
  arg: string
  answer:
    | { status: number; retBlobHex: string }
    | 'silent'
    | 'reset'
    | 'unparsed'
}

/** One connection the code under test opened. */
interface RecordedSocketConnection {
  n: number
  atMs: number
  host: string
  port: number
  refused: boolean
  frames: RecordedSocketFrame[]
  /** The virtual time `destroy` ran, or `null` when the connection was never destroyed. */
  destroyedAtMs: number | null
}

export interface ScriptedSocketFactory {
  /** What `new Socket()` returns: the next scripted connection. */
  create(): EventEmitter
  /** The connections opened since the last take, in order. */
  take(): RecordedSocketConnection[]
  /** How many connections were opened in all. */
  readonly opened: number
}

/**
 * The `node:net` `Socket` fake the readiness probe talks to. The test mocks `node:net` with a `Socket` that
 * returns `create()`'s answer; each `new Socket()` takes the next connection script, and once the scripts are
 * used up `rest` (or a loud error, when there is none) stands in. Every written frame is decoded with the real
 * `decodeRequest` and recorded; a launch secret in an arg blob is `<secret>` in the record (T-96-10), and
 * `secrets` is the set the test fills as each helper spawns. Answers arrive on `process.nextTick`, so no
 * virtual time passes between a write and its answer.
 */
export function createScriptedSocketFactory(
  script: readonly SocketConnectionScript[],
  options: { secrets: ReadonlySet<string>; rest?: SocketConnectionScript }
): ScriptedSocketFactory {
  const recorded: RecordedSocketConnection[] = []
  let opened = 0
  const now = (): number => Date.now() - PINNED_NOW_MS

  const spellSecrets = (hex: string): string => {
    let out = hex
    for (const secret of options.secrets) {
      out = out
        .split(Buffer.from(secret, 'ascii').toString('hex'))
        .join('<secret>')
    }
    return out
  }

  return {
    get opened() {
      return opened
    },
    take: () => recorded.splice(0),
    create() {
      const index = opened
      opened += 1
      const connectionScript = script[index] ?? options.rest
      if (connectionScript === undefined) {
        throw new Error(`unscripted probe connection #${index}`)
      }
      const record: RecordedSocketConnection = {
        n: index,
        atMs: now(),
        host: '',
        port: 0,
        refused: connectionScript === 'refuse',
        frames: [],
        destroyedAtMs: null
      }
      recorded.push(record)
      const socket = new EventEmitter() as EventEmitter & {
        connect: (port: number, host: string, cb: () => void) => void
        write: (data: Buffer) => boolean
        destroy: () => void
      }
      let writes = 0
      socket.connect = (port, host, cb) => {
        record.port = port
        record.host = host
        record.atMs = now()
        if (connectionScript === 'refuse') {
          process.nextTick(() =>
            socket.emit('error', new Error('connect ECONNREFUSED'))
          )
          return
        }
        process.nextTick(cb)
      }
      socket.write = (data) => {
        const step = Array.isArray(connectionScript)
          ? connectionScript[writes]
          : undefined
        writes += 1
        let requestId = 0
        let frame: RecordedSocketFrame
        try {
          const decoded = decodeRequest(data)
          requestId = decoded.requestId
          frame = {
            atMs: now(),
            ordinal: decoded.ordinal,
            slot: decoded.slot,
            requestId,
            arg: spellSecrets(decoded.argBlob.toString('hex')),
            answer: 'silent'
          }
        } catch {
          frame = {
            atMs: now(),
            ordinal: 0,
            slot: 0,
            requestId: 0,
            arg: '',
            answer: 'unparsed'
          }
        }
        record.frames.push(frame)
        if (step === undefined || step === 'silent') {
          frame.answer = 'silent'
        } else if (step === 'close') {
          frame.answer = 'reset'
          process.nextTick(() =>
            socket.emit('error', new Error('read ECONNRESET'))
          )
        } else {
          const retBlobHex = step.answer.retBlobHex ?? ''
          frame.answer = { status: step.answer.status, retBlobHex }
          process.nextTick(() =>
            socket.emit(
              'data',
              encodeResponse(
                requestId,
                step.answer.status,
                Buffer.from(retBlobHex, 'hex')
              )
            )
          )
        }
        return true
      }
      socket.destroy = () => {
        record.destroyedAtMs ??= now()
      }
      return socket
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Virtual time (96-05)
// ---------------------------------------------------------------------------------------------

const yieldToEventLoop = async (): Promise<void> => {
  await new Promise<void>((resolve) => setImmediate(resolve))
  await flushMicrotasks()
}

/**
 * Drives jest's modern fake timers until `promise` settles, one pending timer at a time, so every timer
 * fires at its exact virtual time and the settle time is exact. `setImmediate` and `process.nextTick` stay
 * real, so the scripted socket's answers land between timers. Throws when nothing is pending and the
 * promise has not settled (a case that would hang), or when more than `limitMs` of real time has passed.
 * Returns the value and the virtual time it settled at.
 */
export async function advanceUntilSettled<T>(
  promise: Promise<T>,
  limitMs = 60_000
): Promise<{ value: T; settledAtMs: number }> {
  let settled = false
  let failure: { error: unknown } | null = null
  let value: T | undefined
  promise.then(
    (v) => {
      settled = true
      value = v
    },
    (error: unknown) => {
      settled = true
      failure = { error }
    }
  )
  const started = performance.now()
  for (;;) {
    await yieldToEventLoop()
    if (!settled && jest.getTimerCount() === 0) {
      // Let a chain that is still in microtasks or ticks run before calling it a hang.
      for (let i = 0; i < 4 && !settled; i += 1) await yieldToEventLoop()
      if (!settled && jest.getTimerCount() === 0) {
        throw new Error('advanceUntilSettled: nothing pending and not settled')
      }
    }
    if (settled) break
    if (performance.now() - started > limitMs) {
      throw new Error(`advanceUntilSettled: still pending after ${limitMs} ms`)
    }
    await jest.advanceTimersToNextTimerAsync()
  }
  if (failure !== null) throw (failure as { error: unknown }).error
  return { value: value as T, settledAtMs: Date.now() - PINNED_NOW_MS }
}
