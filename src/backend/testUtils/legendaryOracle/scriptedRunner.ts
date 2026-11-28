/**
 * The scripted runner the legendary oracles use (91-06, D-13, D-18).
 *
 * `createScriptedRunner(script)` stands in for `deps.commandRunner.callRunner`. It spawns nothing and
 * reads no HOME. Each call is:
 *   1. recorded in the normalised shape the Rust replay also records (`RecordedRunnerCall`): the argv
 *      (`commandParts`), the runner (`name`, `logPrefix`, with `bin` and `dir` as the placeholders
 *      `<RUNNER_BIN>` and `<RUNNER_DIR>`, as the real paths are host specific), the env (sorted, paths
 *      normalised), the abort id, the log message prefix, the targets of the log writers, and
 *      `observes` (an `onOutput` was given, so the call is not joinable);
 *   2. answered from a named transcript case of 91-03 or 91-04: the case's chunks go to `onOutput` at a
 *      chosen fragmentation (`recorded`, `line`, `whole`, `split-mid-line`, optionally with CRLF), then an
 *      `ExecResult` is built from the case's `exit` the way the Rust runner builds it (each stream its raw
 *      text trimmed once; a non-zero exit is the error `Process exited with code N` and the stderr; a
 *      signal is `Process terminated with signal S`).
 *
 * The recording abort registry (`scripted.aborts`) is what a flow under test is given as `deps.aborts`.
 * `aborts.call(id)` while chunks are being delivered stops the delivery and answers `{ abort: true }`
 * for the run holding that abort id; the EOS probes abort from their observer exactly so.
 *
 * An unscripted call rejects, naming its argv: a default answer would hide a missing script.
 *
 * `createScriptedSpawnAsync` and `createScriptedRustInvoke` are the same idea for `deps.spawnAsync` and
 * `deps.requestRustInvoke` (the `launch_epic_service_offline` channel and the like).
 *
 * No module mock: the seams are the injected deps.
 */
import type { CallRunnerOptions, ExecResult } from 'common/types'
import type { CommandRunner } from 'backend/services/types'
import type { RunnerProps } from 'backend/runnerAdapter'
import type { SpawnAsync } from 'backend/spawnAsync'
import type { ProcessRunner } from 'backend/process/types'
import type { RequestRustInvoke } from 'backend/host'
import type { AbortRegistry } from 'backend/utils/aborthandler/aborthandler'
import type { LogFrameTarget } from 'common/types/sidecarTransport'
import {
  fragment,
  loadTranscript,
  type FragmentMode,
  type FragmentPiece,
  type Transcript
} from './harness'

/** What a `RecordedRunnerCall` holds for the real binary path and its directory. */
const RUNNER_BIN_PLACEHOLDER = '<RUNNER_BIN>'
const RUNNER_DIR_PLACEHOLDER = '<RUNNER_DIR>'

/**
 * One runner call as recorded (the Rust replay records the same shape).
 *
 * @public the element type of `ScriptedRunner.calls`, which a flow oracle compares
 */
export interface RecordedRunnerCall {
  commandParts: string[]
  runner: { name: string; logPrefix: string; bin: string; dir: string | null }
  env: Record<string, string>
  abortId: string | null
  logMessagePrefix: string | null
  /** The `target` of each log writer the caller handed in, in order. */
  logWriters: LogFrameTarget[]
  /** An `onOutput` was given. */
  observes: boolean
  /** Present only when the caller set them. */
  wrappers?: string[]
  spawnClass?: string
  skipErrorHandler?: boolean
  trackKey?: string
  cwd?: string
  logSanitizer?: string
}

/** What answers a call: a committed case id, or a transcript built in the test (a labelled synthetic one). */
export interface RunnerScriptStep {
  /** The argv the call must carry, exactly. */
  argv?: readonly string[]
  /** Or any predicate over the argv. A step with neither matches any call. */
  match?: (commandParts: readonly string[]) => boolean
  /** The transcript case that answers. */
  transcript: string | Transcript
  fragment?: FragmentMode
  crlf?: boolean
  /** A consumed step does not match again unless `repeat`. */
  repeat?: boolean
}

export interface ScriptedRunnerOptions {
  /** Applied to every string of the recorded env and argv-independent fields (`profile.normalise`). */
  normalise?: (text: string) => string
  /** Overrides the transcripts root, for the harness's own test. */
  fixturesRoot?: string
}

/** Placeholder child handle: `onOutput` takes one, nothing here has a process. */
const NO_CHILD: Parameters<NonNullable<CallRunnerOptions['onOutput']>>[1] = {
  pid: undefined,
  exitCode: null,
  signalCode: null,
  kill: () => false
}

/**
 * A recording abort registry: `call(id)` is noted and ends any in-flight scripted run under that id.
 *
 * @public the type of `ScriptedRunner.aborts`, which a flow is given as `deps.aborts`
 */
export interface RecordingAbortRegistry extends AbortRegistry {
  /** Every id `call` was given, in order. */
  readonly calledIds: readonly string[]
}

function createRecordingAbortRegistry(
  onCall: (id: string) => void
): RecordingAbortRegistry {
  const controllers = new Map<string, AbortController>()
  const calledIds: string[] = []
  return {
    calledIds,
    create(id) {
      const controller = new AbortController()
      controllers.set(id, controller)
      return controller
    },
    call(id) {
      calledIds.push(id)
      controllers.get(id)?.abort()
      onCall(id)
    },
    abortAll() {
      for (const id of [...controllers.keys()]) controllers.get(id)?.abort()
    },
    delete(id) {
      controllers.delete(id)
    },
    has: (id) => controllers.has(id),
    getSignal: (id) => controllers.get(id)?.signal
  }
}

export interface ScriptedRunner {
  /** The `callRunner` to hand a manager as `deps.commandRunner.callRunner`. */
  callRunner: CommandRunner['callRunner']
  /** A whole `CommandRunner`: `callRunner` scripted, the wine members rejecting. */
  commandRunner: CommandRunner
  /** The recording abort registry to hand a flow as `deps.aborts`. */
  aborts: RecordingAbortRegistry
  /** Every call, in order. */
  readonly calls: readonly RecordedRunnerCall[]
  /** Throws when a step that is not `repeat` was never used. */
  expectAllConsumed(): void
}

const unscripted = (what: string): never => {
  throw new Error(`unscripted ${what}`)
}

function exitOutcome(exit: Transcript['meta']['exit']): string | null {
  if (exit.signal) return `Process terminated with signal ${exit.signal}`
  if (exit.code !== null && exit.code !== 0) {
    return `Process exited with code ${exit.code}`
  }
  return null
}

/** Each stream is the raw text of its pipe, trimmed once. */
function streamsOf(pieces: readonly FragmentPiece[]): {
  stdout: string
  stderr: string
} {
  const join = (pipe: 'stdout' | 'stderr') =>
    pieces
      .filter((piece) => piece.pipe === pipe)
      .map((piece) => piece.text)
      .join('')
      .trim()
  return { stdout: join('stdout'), stderr: join('stderr') }
}

export function createScriptedRunner(
  script: readonly RunnerScriptStep[],
  options: ScriptedRunnerOptions = {}
): ScriptedRunner {
  const normalise = options.normalise ?? ((text: string) => text)
  const steps = script.map((step) => ({ step, used: false }))
  const calls: RecordedRunnerCall[] = []
  /** The abort ids of the runs delivering right now, each with its aborted flag. */
  const live = new Map<string, { aborted: boolean }[]>()
  const aborts = createRecordingAbortRegistry((id) => {
    for (const run of live.get(id) ?? []) run.aborted = true
  })

  const record = (
    commandParts: string[],
    runner: RunnerProps,
    callOptions: CallRunnerOptions
  ): RecordedRunnerCall => {
    const env = Object.fromEntries(
      Object.entries(callOptions.env ?? {})
        .filter((entry): entry is [string, string] => entry[1] !== undefined)
        .map(([key, value]) => [key, normalise(value)] as const)
        .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    )
    const recorded: RecordedRunnerCall = {
      commandParts: [...commandParts],
      runner: {
        name: runner.name,
        logPrefix: runner.logPrefix,
        bin: RUNNER_BIN_PLACEHOLDER,
        dir: runner.dir === undefined ? null : RUNNER_DIR_PLACEHOLDER
      },
      env,
      abortId: callOptions.abortId ?? null,
      logMessagePrefix: callOptions.logMessagePrefix ?? null,
      logWriters: (callOptions.logWriters ?? []).map((writer) => writer.target),
      observes: callOptions.onOutput !== undefined
    }
    if (callOptions.wrappers) recorded.wrappers = [...callOptions.wrappers]
    if (callOptions.spawnClass) recorded.spawnClass = callOptions.spawnClass
    if (callOptions.skipErrorHandler !== undefined) {
      recorded.skipErrorHandler = callOptions.skipErrorHandler
    }
    if (callOptions.trackKey !== undefined) {
      recorded.trackKey = callOptions.trackKey
    }
    if (callOptions.cwd !== undefined) recorded.cwd = normalise(callOptions.cwd)
    if (callOptions.logSanitizer) {
      recorded.logSanitizer = callOptions.logSanitizer
    }
    return recorded
  }

  const take = (commandParts: readonly string[]): RunnerScriptStep => {
    for (const entry of steps) {
      const step = entry.step
      if (entry.used && !step.repeat) continue
      if (step.argv !== undefined) {
        if (step.argv.length !== commandParts.length) continue
        if (step.argv.some((part, i) => part !== commandParts[i])) continue
      }
      if (step.match && !step.match(commandParts)) continue
      entry.used = true
      return step
    }
    return unscripted(
      `legendary runner call: ${JSON.stringify([...commandParts])}`
    )
  }

  const callRunner: CommandRunner['callRunner'] = async (
    commandParts,
    runner,
    callOptions
  ): Promise<ExecResult> => {
    const recorded = record(commandParts, runner, callOptions ?? {})
    calls.push(recorded)
    const step = take(commandParts)
    const transcript =
      typeof step.transcript === 'string'
        ? loadTranscript(step.transcript, { root: options.fixturesRoot })
        : step.transcript
    const pieces = fragment(transcript.chunks, step.fragment ?? 'recorded', {
      crlf: step.crlf
    })
    const run = { aborted: false }
    const id = callOptions?.abortId
    if (id !== undefined) live.set(id, [...(live.get(id) ?? []), run])
    const delivered: FragmentPiece[] = []
    try {
      for (const piece of pieces) {
        if (run.aborted) break
        delivered.push(piece)
        callOptions?.onOutput?.(piece.text, NO_CHILD)
        // One turn between pieces, as a pipe read is its own task.
        await Promise.resolve()
      }
    } finally {
      if (id !== undefined) {
        const rest = (live.get(id) ?? []).filter((other) => other !== run)
        if (rest.length > 0) live.set(id, rest)
        else live.delete(id)
      }
    }
    const { stdout, stderr } = streamsOf(delivered)
    if (run.aborted) return { stdout, stderr, abort: true }
    const outcome = exitOutcome(transcript.meta.exit)
    if (outcome !== null) return { stdout, stderr: outcome, error: outcome }
    return { stdout, stderr }
  }

  return {
    callRunner,
    commandRunner: {
      callRunner,
      runWineCommand: () => unscripted('runWineCommand call'),
      getWinePath: () => unscripted('getWinePath call')
    },
    aborts,
    calls,
    expectAllConsumed() {
      const left = steps.filter((entry) => !entry.used && !entry.step.repeat)
      if (left.length > 0) {
        throw new Error(
          `unconsumed script steps: ${left
            .map(
              (entry) =>
                JSON.stringify(entry.step.argv ?? '*') +
                ` <- ${typeof entry.step.transcript === 'string' ? entry.step.transcript : entry.step.transcript.caseId}`
            )
            .join(', ')}`
        )
      }
    }
  }
}

// ---------------------------------------------------------------------------------------------
// spawnAsync
// ---------------------------------------------------------------------------------------------

export interface SpawnScriptStep {
  command?: string
  argv?: readonly string[]
  match?: (command: string, argv: readonly string[]) => boolean
  /** A transcript answers (delivered to the 4th argument, `onOutput`), or an explicit result does. */
  transcript?: string | Transcript
  result?: { code?: number | null; stdout?: string; stderr?: string }
  fragment?: FragmentMode
  repeat?: boolean
}

/** @public the element type of `ScriptedSpawnAsync.calls` */
export interface RecordedSpawnCall {
  command: string
  args: string[]
  cwd?: string
}

export type ScriptedSpawnAsync = SpawnAsync & {
  readonly calls: readonly RecordedSpawnCall[]
}

/** A `deps.spawnAsync` that answers named steps and rejects any other call naming its command and argv. */
export function createScriptedSpawnAsync(
  script: readonly SpawnScriptStep[],
  options: ScriptedRunnerOptions = {}
): ScriptedSpawnAsync {
  const normalise = options.normalise ?? ((text: string) => text)
  const steps = script.map((step) => ({ step, used: false }))
  const calls: RecordedSpawnCall[] = []
  const spawn: SpawnAsync = async (command, args, spawnOptions, onOutput) => {
    const recorded: RecordedSpawnCall = {
      command: normalise(command),
      args: args.map(normalise)
    }
    if (spawnOptions?.cwd !== undefined) {
      recorded.cwd = normalise(spawnOptions.cwd)
    }
    calls.push(recorded)
    const entry = steps.find(({ step, used }) => {
      if (used && !step.repeat) return false
      if (step.command !== undefined && step.command !== command) return false
      if (step.argv !== undefined) {
        if (step.argv.length !== args.length) return false
        if (step.argv.some((part, i) => part !== args[i])) return false
      }
      return step.match ? step.match(command, args) : true
    })
    if (!entry) {
      return unscripted(
        `spawnAsync call: ${command} ${JSON.stringify([...args])}`
      )
    }
    entry.used = true
    const { step } = entry
    if (step.transcript === undefined) {
      return {
        // A null code is a child ended by a signal: it must stay null, not become a clean exit.
        code: step.result?.code === undefined ? 0 : step.result.code,
        stdout: step.result?.stdout ?? '',
        stderr: step.result?.stderr ?? ''
      }
    }
    const transcript =
      typeof step.transcript === 'string'
        ? loadTranscript(step.transcript, { root: options.fixturesRoot })
        : step.transcript
    const pieces = fragment(transcript.chunks, step.fragment ?? 'recorded')
    for (const piece of pieces) {
      onOutput?.(piece.text)
      await Promise.resolve()
    }
    const { stdout, stderr } = streamsOf(pieces)
    return { code: transcript.meta.exit.code, stdout, stderr }
  }
  return Object.assign(spawn, { calls })
}

// ---------------------------------------------------------------------------------------------
// requestRustInvoke
// ---------------------------------------------------------------------------------------------

export interface ScriptedRustInvoke {
  requestRustInvoke: RequestRustInvoke
  /** Every `[channel, args]` asked, in order, answered or not. */
  readonly invocations: ReadonlyArray<[string, unknown[]]>
}

/**
 * A `deps.requestRustInvoke` that answers the named channels (`launch_epic_service_offline` and the
 * like) and rejects any other, naming it.
 */
export function createScriptedRustInvoke(
  channels: Readonly<Record<string, (args: unknown[]) => unknown>>
): ScriptedRustInvoke {
  const invocations: Array<[string, unknown[]]> = []
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    invocations.push([channel, args])
    const handler = channels[channel]
    if (!handler) {
      return Promise.reject(
        new Error(`unscripted rustInvoke channel: ${channel}`)
      )
    }
    try {
      return Promise.resolve(handler(args))
    } catch (error) {
      return Promise.reject(
        error instanceof Error ? error : new Error(String(error))
      )
    }
  }) as unknown as RequestRustInvoke
  return { requestRustInvoke, invocations }
}

// ---------------------------------------------------------------------------------------------
// ProcessRunner.run
// ---------------------------------------------------------------------------------------------

/** What answers one `deps.runner.run` call: a result, or a rejection with this message. */
export interface ProcessRunStep {
  command?: string
  argv?: readonly string[]
  match?: (command: string, argv: readonly string[]) => boolean
  result?: {
    code?: number | null
    stdout?: string
    stderr?: string
    timedOut?: boolean
  }
  /** The call rejects with `new Error(throws)`, as a spawn failure does. */
  throws?: string
  repeat?: boolean
}

/** One `runner.run` call as recorded: argv as a vector, and the options that matter to a probe. */
interface RecordedProcessCall {
  command: string
  args: string[]
  timeoutMs?: number
  stdin?: string
}

export type ScriptedProcessRunner = Pick<ProcessRunner, 'run'> & {
  readonly calls: readonly RecordedProcessCall[]
}

/**
 * A `deps.runner` whose `run` answers named steps and rejects any other call naming its command and argv.
 * Only `run` exists: a probe (`rsync --version`, `lipo -archs`) is the one member the flows under test use.
 */
export function createScriptedProcessRunner(
  script: readonly ProcessRunStep[],
  options: ScriptedRunnerOptions = {}
): ScriptedProcessRunner {
  const normalise = options.normalise ?? ((text: string) => text)
  const steps = script.map((step) => ({ step, used: false }))
  const calls: RecordedProcessCall[] = []
  const run: ProcessRunner['run'] = async (command, argv, runOptions) => {
    // A probe's answer arrives on a later turn, as a child's does.
    await Promise.resolve()
    const recorded: RecordedProcessCall = {
      command: normalise(command),
      args: argv.map(normalise)
    }
    if (runOptions?.timeoutMs !== undefined) {
      recorded.timeoutMs = runOptions.timeoutMs
    }
    if (runOptions?.stdin !== undefined) recorded.stdin = runOptions.stdin
    calls.push(recorded)
    const entry = steps.find(({ step, used }) => {
      if (used && !step.repeat) return false
      if (step.command !== undefined && step.command !== command) return false
      if (step.argv !== undefined) {
        if (step.argv.length !== argv.length) return false
        if (step.argv.some((part, i) => part !== argv[i])) return false
      }
      return step.match ? step.match(command, argv) : true
    })
    if (!entry) {
      return unscripted(
        `process runner call: ${command} ${JSON.stringify([...argv])}`
      )
    }
    entry.used = true
    const { step } = entry
    if (step.throws !== undefined) throw new Error(step.throws)
    return {
      code: step.result?.code === undefined ? 0 : step.result.code,
      signal: null,
      stdout: step.result?.stdout ?? '',
      stderr: step.result?.stderr ?? '',
      timedOut: step.result?.timedOut ?? false,
      aborted: false,
      truncated: false,
      pid: undefined
    }
  }
  return { run, calls }
}
