/**
 * The scripted runner transport the GOG oracles use (92-06, D-13, D-18).
 *
 * `createScriptedRustInvoke` stands in for `deps.requestRustInvoke`. The oracle profile hands it to the REAL
 * `createRunnerAdapter` (`backend/runnerAdapter.ts`), so a `launch_runner_call` seen here is exactly the
 * request Rust's `call_runner` receives: argv, env pairs, runner, log targets, log message prefix, log
 * sanitizer, abort id, `observe`. It spawns nothing and reads no HOME. Each runner call is:
 *   1. recorded as a `RecordedRunnerCall`: the whole request, every string path-normalised, with the
 *      per-call `streamId` replaced by `<STREAM>` and `env` kept in its pair order;
 *   2. answered by the first unconsumed `RunnerScriptStep` whose subcommand (and optional argv fragments)
 *      accepts the call. The reply is one of:
 *        - `{ source: 'synthetic', chunks, exit }`: a labelled answer built in the test (D-05);
 *        - `{ abort: true }`: the run ended by its abort id;
 *        - `{ transcript, fragment, crlf? }`: a committed 92-05 transcript case re-cut as a pipe could.
 *      A call that watches its output gets the chunks as `RunnerOutputFrame`s through the stream table, in
 *      `seq` order, before the reply, exactly as the shell sends them; the chunks the caller's `onOutput`
 *      then received are recorded as `delivered`.
 *   3. settled into an `ExecResult` the way Rust builds one (`call_runner.rs` `settle` and
 *      `classify_failure`): each stream is its raw text trimmed once; a non-zero exit is the error
 *      `Process exited with code N` (stdout empty, the message as stderr); a signal is
 *      `Process terminated with signal S`; an abort is empty with `abort: true`.
 *
 * Any other channel is recorded in `invocations` and answered by `scriptChannels`. An unscripted runner
 * call or channel rejects naming only the channel and the subcommand: a default answer would hide a
 * missing script, and an argv can carry a secret.
 *
 * No module mock: the seam is the injected `requestRustInvoke`.
 */
import type { ExecResult } from 'common/types'
import type { RequestRustInvoke } from 'backend/host'
import type { RunnerCallRequest } from 'backend/launchrust/runner'
import {
  createRunnerStreams,
  type RunnerStreams,
  type RunnerStreamsDeps
} from 'backend/runnerStream'
import { RUST_LAUNCH_RUNNER_CALL } from 'common/types/sidecarTransport'
import {
  fragment,
  loadTranscript,
  type FragmentMode,
  type Transcript
} from './harness'

/** What an `ExecResult.fullCommand` holds here: Rust builds the redacted line, and gamelib-launch pins it. */
const FULL_COMMAND_PLACEHOLDER = '<REDACTED_BY_RUST>'

/** The `streamId` a recorded call holds: the real one counts per profile and is no part of the request. */
const STREAM_PLACEHOLDER = '<STREAM>'

/** One piece of output, as a transcript chunk holds it (the delay is not needed to answer a call). */
interface ReplyChunk {
  pipe: 'stdout' | 'stderr'
  text: string
}

/** How a child ended. */
interface ReplyExit {
  code: number | null
  signal: string | null
}

/** A labelled answer built in the test, never a capture (D-05). */
interface SyntheticReply {
  source: 'synthetic'
  chunks: readonly ReplyChunk[]
  /** Defaults to a clean exit. */
  exit?: ReplyExit
}

/** The run was ended by its abort id; it answers `{ abort: true }`. */
interface AbortReply {
  abort: true
}

/** A committed transcript case (92-05) answers, cut at `fragment` and optionally with CRLF line ends. */
interface TranscriptReply {
  transcript: string | Transcript
  fragment?: FragmentMode
  crlf?: boolean
}

export type RunnerReply = SyntheticReply | AbortReply | TranscriptReply

/** What answers a call. */
export interface RunnerScriptStep {
  /** The gogdl subcommand the call must carry (`info`, `auth`, `--version`, ...). */
  subcommand: string
  /** Argv fragments that must all appear in the call (any position). */
  argv?: readonly string[]
  reply: RunnerReply
  /** A consumed step does not match again unless `repeat`. */
  repeat?: boolean
}

/**
 * One runner request as recorded: the whole `launch_runner_call` request, path-normalised, `streamId` as `<STREAM>`.
 *
 * @public the element type of `ScriptedRustInvoke.runnerCalls`, which 92-08 through 92-12 record and 92-13 and 92-14 replay
 */
export type RecordedRunnerCall = Omit<RunnerCallRequest, 'streamId'> & {
  streamId?: typeof STREAM_PLACEHOLDER
}

/**
 * How a reply is written into a golden.
 *
 * @public the element type of `ScriptedRustInvoke.replies`, which 92-08 through 92-12 record and 92-13 and 92-14 replay
 */
export type RecordedReply =
  | {
      source: 'synthetic'
      chunks: ReplyChunk[]
      exit: ReplyExit
    }
  | { source: 'abort' }
  | {
      source: string
      transcript: string
      fragment: FragmentMode
      crlf: boolean
      exit: ReplyExit
    }

/** A recorded call to any other channel. */
export type RecordedInvocation = [channel: string, args: unknown[]]

/** The stream table with a record of what each stream's `onOutput` received. */
export interface RecordingRunnerStreams extends RunnerStreams {
  /** The chunks the stream's `onOutput` received, in delivery order. */
  deliveredFor(streamId: string): string[]
}

/** The real table (`createRunnerStreams`), wrapped so each callback's input is kept. */
export function createRecordingRunnerStreams(
  deps: RunnerStreamsDeps
): RecordingRunnerStreams {
  const inner = createRunnerStreams(deps)
  const delivered = new Map<string, string[]>()
  return {
    ...inner,
    open(callbacks) {
      // The id is only known once the table has made it, so the wrapper reads it at delivery time.
      const slot: { id?: string } = {}
      const id = inner.open({
        ...callbacks,
        onOutput: callbacks.onOutput
          ? (chunk, child) => {
              if (slot.id !== undefined) {
                delivered.get(slot.id)?.push(chunk)
              }
              callbacks.onOutput?.(chunk, child)
            }
          : undefined
      })
      slot.id = id
      delivered.set(id, [])
      return id
    },
    deliveredFor: (streamId) => [...(delivered.get(streamId) ?? [])]
  }
}

export interface ScriptedRustInvokeOptions {
  streams: RecordingRunnerStreams
  /** Applied to every string of a recorded request or invocation (`profile.normaliseValue`). */
  normaliseValue<T>(value: T): T
}

export interface ScriptedRustInvoke {
  requestRustInvoke: RequestRustInvoke
  /** Every runner call, in order. */
  readonly runnerCalls: readonly RecordedRunnerCall[]
  /** How each runner call was answered, aligned with `runnerCalls`. */
  readonly replies: readonly RecordedReply[]
  /** What each runner call's `onOutput` received, aligned with `runnerCalls` (empty for a call that did not watch). */
  readonly delivered: ReadonlyArray<readonly string[]>
  /** The `ExecResult` each runner call settled with, aligned with `runnerCalls`. */
  readonly execResults: readonly ExecResult[]
  /** Every other `[channel, args]` asked, in order, answered or not. */
  readonly invocations: readonly RecordedInvocation[]
  /** Adds runner steps after the profile exists (a case scripts what its entry will ask). */
  script(steps: readonly RunnerScriptStep[]): void
  /** Adds channel answers; each ask is recorded in `invocations`. */
  scriptChannels(
    channels: Readonly<Record<string, (args: unknown[]) => unknown>>
  ): void
  /** Throws when a step that is not `repeat` was never used. */
  expectAllConsumed(): void
}

/** The subcommand of a gogdl argv: the first part after `--auth-config-path <file>`. */
export function subcommandOf(parts: readonly string[]): string {
  let i = 0
  while (i < parts.length && parts[i] === '--auth-config-path') i += 2
  return parts[i] ?? ''
}

function exitOutcome(exit: ReplyExit): string | null {
  if (exit.signal) return `Process terminated with signal ${exit.signal}`
  if (exit.code !== null && exit.code !== 0) {
    return `Process exited with code ${exit.code}`
  }
  return null
}

/** Each stream is the raw text of its pipe, trimmed once. */
function windows(chunks: readonly ReplyChunk[]): {
  stdout: string
  stderr: string
} {
  const joined = (pipe: 'stdout' | 'stderr') =>
    chunks
      .filter((chunk) => chunk.pipe === pipe)
      .map((chunk) => chunk.text)
      .join('')
      .trim()
  return { stdout: joined('stdout'), stderr: joined('stderr') }
}

/** The settled result `call_runner.rs` builds for a run that ended with `exit`. */
function settle(chunks: readonly ReplyChunk[], exit: ReplyExit): ExecResult {
  const outcome = exitOutcome(exit)
  if (outcome !== null) {
    return {
      stdout: '',
      stderr: outcome,
      fullCommand: FULL_COMMAND_PLACEHOLDER,
      error: outcome
    }
  }
  return { ...windows(chunks), fullCommand: FULL_COMMAND_PLACEHOLDER }
}

const CLEAN_EXIT: ReplyExit = { code: 0, signal: null }

export function createScriptedRustInvoke(
  options: ScriptedRustInvokeOptions
): ScriptedRustInvoke {
  const steps: Array<{ step: RunnerScriptStep; used: boolean }> = []
  const channels: Record<string, (args: unknown[]) => unknown> = {}
  const runnerCalls: RecordedRunnerCall[] = []
  const replies: RecordedReply[] = []
  const delivered: string[][] = []
  const execResults: ExecResult[] = []
  const invocations: RecordedInvocation[] = []

  const take = (commandParts: readonly string[]): RunnerScriptStep => {
    const subcommand = subcommandOf(commandParts)
    for (const entry of steps) {
      if (entry.used && !entry.step.repeat) continue
      if (entry.step.subcommand !== subcommand) continue
      if (
        entry.step.argv?.some(
          (fragmentText) => !commandParts.includes(fragmentText)
        )
      ) {
        continue
      }
      entry.used = true
      return entry.step
    }
    // Names the channel and the subcommand only: an argv or an env can carry a secret.
    throw new Error(
      `unscripted rustInvoke channel: ${RUST_LAUNCH_RUNNER_CALL} (subcommand ${JSON.stringify(subcommand)})`
    )
  }

  async function runnerCall(request: RunnerCallRequest): Promise<ExecResult> {
    const recorded = options.normaliseValue({
      ...request,
      ...(request.streamId === undefined
        ? {}
        : { streamId: STREAM_PLACEHOLDER })
    }) as RecordedRunnerCall
    runnerCalls.push(recorded)
    const index = runnerCalls.length - 1
    delivered.push([])
    // An unscripted call stays recorded and rejects, naming no argv.
    const reply = take(request.commandParts).reply

    let chunks: readonly ReplyChunk[] = []
    let exit: ReplyExit = CLEAN_EXIT
    let aborted = false
    if ('abort' in reply) {
      aborted = true
      replies.push({ source: 'abort' })
    } else if ('transcript' in reply) {
      const transcript =
        typeof reply.transcript === 'string'
          ? loadTranscript(reply.transcript)
          : reply.transcript
      const mode = reply.fragment ?? 'recorded'
      chunks = fragment(transcript.chunks, mode, { crlf: reply.crlf })
      exit = transcript.meta.exit
      replies.push({
        source: transcript.meta.source ?? 'transcript',
        transcript: transcript.caseId,
        fragment: mode,
        crlf: reply.crlf === true,
        exit
      })
    } else {
      chunks = reply.chunks
      exit = reply.exit ?? CLEAN_EXIT
      replies.push({
        source: 'synthetic',
        chunks: options.normaliseValue([...reply.chunks]),
        exit
      })
    }

    // The shell sends each chunk as a `runnerOutput` frame ahead of the reply; the table delivers in `seq` order.
    if (
      !aborted &&
      request.observe === true &&
      request.streamId !== undefined
    ) {
      let seq = 0
      for (const piece of chunks) {
        options.streams.output({
          streamId: request.streamId,
          seq,
          pipe: piece.pipe,
          chunk: piece.text
        })
        seq += 1
        // One turn between frames, as a pipe read is its own task.
        await Promise.resolve()
      }
      delivered[index] = options.streams.deliveredFor(request.streamId)
    }

    const result: ExecResult = aborted
      ? {
          stdout: '',
          stderr: '',
          fullCommand: FULL_COMMAND_PLACEHOLDER,
          abort: true
        }
      : settle(chunks, exit)
    execResults.push(options.normaliseValue(result))
    return result
  }

  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    if (channel === RUST_LAUNCH_RUNNER_CALL) {
      return runnerCall(args[0] as RunnerCallRequest)
    }
    invocations.push(options.normaliseValue([channel, structuredClone(args)]))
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

  return {
    requestRustInvoke,
    runnerCalls,
    replies,
    delivered,
    execResults,
    invocations,
    script(added) {
      for (const step of added) steps.push({ step, used: false })
    },
    scriptChannels(added) {
      Object.assign(channels, added)
    },
    expectAllConsumed() {
      const left = steps.filter((entry) => !entry.used && !entry.step.repeat)
      if (left.length > 0) {
        throw new Error(
          `unconsumed script steps: ${left
            .map((entry) => JSON.stringify(entry.step.subcommand))
            .join(', ')}`
        )
      }
    }
  }
}
