/**
 * The scripted runner transport the nile oracles use (92.2-04, D-13, D-18).
 *
 * `createScriptedNileRunner(script)` stands in for the Rust end of `launch_runner_call`: a scripted
 * `requestRustInvoke` behind the REAL `createRunnerAdapter` and the REAL `createRunnerStreams`, so what a
 * case records is the exact request the TypeScript hands the shell (argv, `NILE_CONFIG_PATH` env,
 * `logMessagePrefix`, `logSanitizer`, `abortId`, `observe`), not the options it gave the adapter. It
 * spawns nothing and reads no HOME. Each `launch_runner_call` is:
 *   1. recorded as the request it carried, normalised (`RecordedRunnerCall`);
 *   2. answered by the next matching step: an explicit `ExecResult` (`reply`), or a transcript whose chunks
 *      are delivered to the call's stream as `runnerOutput` frames (`fragment` picks the cutting) and whose
 *      `exit` is turned into the `ExecResult` the way the Rust runner builds it (each stream its raw text
 *      trimmed once; a non-zero exit is the error `Process exited with code N`; a signal is
 *      `Process terminated with signal S`).
 *
 * Every step carries a mandatory `label`: a reply typed in a test is synthetic and says so, so nothing
 * here can pass for a real capture. A real capture is a named transcript case of 92.2-03.
 *
 * An unscripted call (or channel) rejects naming itself: a default answer would hide a missing script.
 * No module mock: the seams are the injected deps.
 */
import type { AppSettings, ExecResult } from 'common/types'
import type { CommandRunner, ManagerDeps } from 'backend/services/types'
import NileLibraryManager from 'backend/storeManagers/nile/library'
import {
  createTestManagerDeps,
  createTestManagers,
  createTestStores
} from 'backend/testUtils/testServices'
import {
  createLoginWindowSeamSlot,
  type LoginWindowSeam
} from 'backend/login/loginWindowSeam'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import type { RequestRustInvoke } from 'backend/host'
import { createRunnerAdapter } from 'backend/runnerAdapter'
import { createRunnerStreams } from 'backend/runnerStream'
import type { RunnerCallRequest } from 'backend/launchrust/runner'
import { RUST_LAUNCH_RUNNER_CALL } from 'common/types/sidecarTransport'
import LogWriter from 'backend/logger/targetWriter'
import {
  fragment,
  loadTranscript,
  type NileOracleProfile,
  type FragmentMode,
  type FragmentPiece,
  type Transcript
} from './harness'

/**
 * One `launch_runner_call` request as recorded, every string normalised.
 *
 * @public the element type of `ScriptedNileRunner.calls`, which a flow oracle compares
 */
export type RecordedRunnerCall = RunnerCallRequest

/** What answers one call. */
export interface NileRunnerStep {
  /** Says what the reply is: `synthetic: ...` for a reply typed in a test, the case id for a capture. */
  label: string
  /** The argv the call must carry, exactly. A step with neither this nor `match` matches any call. */
  argv?: readonly string[]
  match?: (commandParts: readonly string[]) => boolean
  /** A committed transcript case, or a transcript built in the test (labelled synthetic). */
  transcript?: string | Transcript
  fragment?: FragmentMode
  crlf?: boolean
  /** An explicit result, instead of a transcript. */
  reply?: ExecResult
  /** A consumed step does not match again unless `repeat`. */
  repeat?: boolean
}

export interface ScriptedNileRunnerOptions {
  /** Applied to every string of the recorded request (`profile.normaliseValue`). */
  normalise?: <T>(value: T) => T
  /** Overrides the transcripts root, for the harness's own test. */
  fixturesRoot?: string
  /** Answers for every channel other than `launch_runner_call` (anything else rejects by name). */
  channels?: Readonly<Record<string, (args: unknown[]) => unknown>>
}

export interface ScriptedNileRunner {
  /** The `commandRunner` to hand a manager: the real adapter over the scripted transport. */
  commandRunner: CommandRunner
  /** The scripted `requestRustInvoke` (also a manager dep). */
  requestRustInvoke: RequestRustInvoke
  /** Every `launch_runner_call` request, in order. */
  readonly calls: readonly RecordedRunnerCall[]
  /** What was delivered to each call's stream (a call that does not observe delivers nothing). */
  readonly delivered: ReadonlyArray<readonly FragmentPiece[]>
  /** Every other `[channel, args]` asked, in order, answered or not. */
  readonly invocations: ReadonlyArray<[string, unknown[]]>
  /** Throws when a step that is not `repeat` was never used. */
  expectAllConsumed(): void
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

function stepLabel(step: NileRunnerStep): string {
  return `${JSON.stringify(step.argv ?? '*')} <- ${step.label}`
}

export function createScriptedNileRunner(
  script: readonly NileRunnerStep[],
  options: ScriptedNileRunnerOptions = {}
): ScriptedNileRunner {
  for (const step of script) {
    if (step.label.trim() === '') {
      throw new Error('a scripted nile step needs a label')
    }
    if ((step.transcript === undefined) === (step.reply === undefined)) {
      throw new Error(
        `scripted nile step ${JSON.stringify(step.label)} needs exactly one of transcript and reply`
      )
    }
  }
  const normalise = options.normalise ?? (<T>(value: T): T => value)
  const steps = script.map((step) => ({ step, used: false }))
  const calls: RecordedRunnerCall[] = []
  const delivered: FragmentPiece[][] = []
  const invocations: Array<[string, unknown[]]> = []
  const channels = options.channels ?? {}

  const take = (commandParts: readonly string[]): NileRunnerStep => {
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
    throw new Error(
      `unscripted nile runner call: ${JSON.stringify([...commandParts])}`
    )
  }

  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    if (channel === RUST_LAUNCH_RUNNER_CALL) {
      return answerRunnerCall(args[0] as RunnerCallRequest)
    }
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

  const streams = createRunnerStreams({
    // Nothing here ends a run: the scripted answer is already settled when a caller could kill it.
    kill: (streamId) => requestRustInvoke('launch_runner_kill', [streamId])
  })

  async function answerRunnerCall(
    request: RunnerCallRequest
  ): Promise<ExecResult> {
    calls.push(normalise(structuredClone(request)))
    const step = take(request.commandParts)
    const pieces: FragmentPiece[] = []
    delivered.push(pieces)
    if (step.reply !== undefined) {
      return { ...step.reply }
    }
    const transcript =
      typeof step.transcript === 'string'
        ? loadTranscript(step.transcript, { root: options.fixturesRoot })
        : step.transcript
    if (transcript === undefined) {
      throw new Error(`scripted nile step ${step.label} has no reply`)
    }
    const cut = fragment(transcript.chunks, step.fragment ?? 'recorded', {
      crlf: step.crlf
    })
    let seq = 0
    for (const piece of cut) {
      // The shell delivers a frame only to a call that watches (`observe`), ahead of the reply.
      if (request.observe && request.streamId !== undefined) {
        pieces.push(piece)
        streams.output({
          streamId: request.streamId,
          seq,
          pipe: piece.pipe,
          chunk: piece.text
        })
        seq += 1
      }
      // One turn between pieces, as a pipe read is its own task.
      await Promise.resolve()
    }
    const { stdout, stderr } = streamsOf(cut)
    const outcome = exitOutcome(transcript.meta.exit)
    // A non-zero exit or a signal answers what the shell's runner answers (`call_runner.rs` `settle` ->
    // `classify_failure`): no stdout, the message as both stderr and error (92.2 review WR-08).
    if (outcome !== null) return { stdout: '', stderr: outcome, error: outcome }
    return { stdout, stderr }
  }

  const adapter = createRunnerAdapter({
    requestRustInvoke,
    streams,
    getRunnerLogWriter: (runner) =>
      new LogWriter({ kind: 'runner', runner }, false),
    flushLogs: () => Promise.resolve()
  })

  return {
    commandRunner: {
      callRunner: adapter.callRunner,
      runWineCommand: () => {
        throw new Error('unscripted runWineCommand call')
      }
    },
    requestRustInvoke,
    calls,
    delivered,
    invocations,
    expectAllConsumed() {
      const left = steps.filter((entry) => !entry.used && !entry.step.repeat)
      if (left.length > 0) {
        throw new Error(
          `unconsumed script steps: ${left.map((entry) => stepLabel(entry.step)).join(', ')}`
        )
      }
    }
  }
}

// ---------------------------------------------------------------------------------------------
// A case's managers over the scripted transport
// ---------------------------------------------------------------------------------------------

export interface NileCaseRigOptions {
  /** App settings the nile code reads (`maxWorkers`, `disableLogs`, ...). */
  settings?: Partial<AppSettings>
  /** Answers for every channel other than `launch_runner_call`. */
  channels?: ScriptedNileRunnerOptions['channels']
  /** The login-window seam installed in the boot's slot; none leaves the slot empty (as before boot). */
  loginWindowSeam?: LoginWindowSeam
}

/** What a case drives: the real nile library manager over the scripted runner, on the profile's roots. */
export interface NileCaseRig {
  readonly deps: ManagerDeps
  readonly manager: NileLibraryManager
  readonly runner: ScriptedNileRunner
  readonly script: readonly NileRunnerStep[]
  /** Every `sendFrontendMessage(channel, ...args)` the entry made, in order. */
  readonly emits: ReadonlyArray<{ channel: string; args: unknown[] }>
}

/**
 * The real `NileLibraryManager` (its `runRunnerCommand` and every flow of `NileGame` and `NileUser` that goes
 * through it) over the scripted runner, with the persisted stores rooted in the profile's `userData`. The
 * library manager is also `deps.libraryManagers.nile`, as it is at boot. No module mock.
 */
export function createNileCaseRig(
  profile: NileOracleProfile,
  script: readonly NileRunnerStep[],
  options: NileCaseRigOptions = {}
): NileCaseRig {
  const runner = createScriptedNileRunner(script, {
    normalise: (value) => profile.normaliseValue(value),
    // `clearCache` (sign-out) asks Rust to empty the wiki cache; Rust answers `null`.
    channels: { info_wiki_cache_clear: () => null, ...options.channels }
  })
  const library = { ...createTestManagers().library }
  const emits: Array<{ channel: string; args: unknown[] }> = []
  const loginWindowSeam = createLoginWindowSeamSlot()
  if (options.loginWindowSeam) loginWindowSeam.install(options.loginWindowSeam)
  const deps = createTestManagerDeps({
    paths: profile.paths,
    stores: createTestStores({}, createTestStoreRoot(profile.userData)),
    config: createTestGlobalConfig(options.settings),
    commandRunner: runner.commandRunner,
    requestRustInvoke: runner.requestRustInvoke,
    sendFrontendMessage: ((channel: string, ...args: unknown[]) => {
      emits.push({ channel, args })
      return true
    }) as ManagerDeps['sendFrontendMessage'],
    loginWindowSeam,
    libraryManagers: library
  })
  const manager = new NileLibraryManager(deps)
  ;(library as { nile: NileLibraryManager }).nile = manager
  return { deps, manager, runner, script, emits }
}

/** What an entry returned or threw, as a golden records it. */
export type Settled = { returned: unknown } | { threw: string }

/** Runs `entry` and records its return or the message it threw: a failure path is a recorded outcome. */
export async function settle(entry: () => Promise<unknown>): Promise<Settled> {
  try {
    return { returned: (await entry()) ?? null }
  } catch (error) {
    return { threw: error instanceof Error ? error.message : String(error) }
  }
}

/** The labelled reply of a step as a golden records it (never the full transcript text). */
export function replyOf(step: NileRunnerStep): Record<string, unknown> {
  const recorded: Record<string, unknown> = { label: step.label }
  if (step.argv) recorded.argv = [...step.argv]
  if (step.reply) recorded.result = step.reply
  if (step.transcript !== undefined) {
    recorded.transcript =
      typeof step.transcript === 'string'
        ? step.transcript
        : { caseId: step.transcript.caseId, meta: step.transcript.meta }
    if (step.fragment) recorded.fragment = step.fragment
    if (step.crlf) recorded.crlf = true
  }
  return recorded
}

/** The fixed shape of a golden: what the case was, what it was asked and what the TypeScript did. */
export interface NileGolden {
  family: string
  case: string
  platform: string
  entry: string
  input: unknown
  reply: Record<string, unknown>[]
  runnerCalls: RecordedRunnerCall[]
  delivered: FragmentPiece[][]
  result: unknown
  rust: Array<{ channel: string; args: unknown[] }>
  /** The frames sent to the renderer; present when the case records them. */
  emits?: Array<{ channel: string; args: unknown[] }>
  /** What the entry left behind (stores, seam calls, probe outcomes); present when the case records it. */
  state?: unknown
  /** The general-log lines the entry wrote, as `LEVEL prefix: message`; present when the case records them. */
  log?: string[]
}

/** What a case records beyond the fixed shape. */
export interface NileGoldenExtra {
  emits?: boolean
  state?: unknown
  log?: string[]
}

export function nileGolden(
  profile: NileOracleProfile,
  rig: NileCaseRig,
  meta: { family: string; caseId: string; entry: string; input: unknown },
  result: unknown,
  extra: NileGoldenExtra = {}
): NileGolden {
  const golden: NileGolden = {
    family: meta.family,
    case: meta.caseId,
    platform: profile.platform,
    entry: meta.entry,
    input: profile.normaliseValue(meta.input),
    reply: profile.normaliseValue(rig.script.map(replyOf)),
    runnerCalls: [...rig.runner.calls],
    delivered: rig.runner.delivered.map((pieces) => [...pieces]),
    result: profile.normaliseValue(result),
    rust: rig.runner.invocations
      // A kill on a stream id is the adapter closing a handle, not a call the entry made.
      .filter(([channel]) => channel !== 'launch_runner_kill')
      .map(([channel, args]) => ({
        channel,
        args: profile.normaliseValue(args)
      }))
  }
  if (extra.emits) {
    golden.emits = profile.normaliseValue(rig.emits.map((e) => ({ ...e })))
  }
  if (extra.state !== undefined) {
    golden.state = profile.normaliseValue(extra.state)
  }
  if (extra.log) golden.log = profile.normaliseValue(extra.log)
  return golden
}
