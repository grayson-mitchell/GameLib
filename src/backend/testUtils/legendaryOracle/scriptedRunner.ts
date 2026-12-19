/**
 * The scripted seams the legendary oracle harness uses (91-06, D-13, D-18).
 *
 * `createScriptedSpawnAsync`, `createScriptedRustInvoke` and `createScriptedProcessRunner` stand in for
 * `deps.spawnAsync`, `deps.requestRustInvoke` (the `launch_epic_service_offline` channel and the like) and
 * `deps.runner`. They spawn nothing and read no HOME. A transcript step is delivered from a named case of
 * 91-03 or 91-04 at a chosen fragmentation. The scripted `callRunner` that stood here went with the
 * `launch_runner_call` channel (98.2-02).
 *
 * An unscripted call rejects, naming its argv: a default answer would hide a missing script.
 *
 * No module mock: the seams are the injected deps.
 */
import type { SpawnAsync } from 'backend/spawnAsync'
import type { ProcessRunner } from 'backend/process/types'
import type { RequestRustInvoke } from 'backend/host'
import {
  fragment,
  loadTranscript,
  type FragmentMode,
  type FragmentPiece,
  type Transcript
} from './harness'

export interface ScriptedRunnerOptions {
  /** Applied to every recorded command, argument and `cwd` (`profile.normalise`). */
  normalise?: (text: string) => string
  /** Overrides the transcripts root, for the harness's own test. */
  fixturesRoot?: string
}

const unscripted = (what: string): never => {
  throw new Error(`unscripted ${what}`)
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
