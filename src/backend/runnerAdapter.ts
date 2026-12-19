import { wineCommandRun } from 'backend/launchrust/runner'
import type { WineCommandRequest } from 'backend/launchrust/runner'
import type { RunnerStreams } from 'backend/runnerStream'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { CallRunnerOptions, WineCommandArgs } from 'common/types'
import type LogWriter from 'backend/logger/targetWriter'

/**
 * The commandRunner-shaped adapter over the command transport (Phase 88.2, 88.2-16, D-02, D-19, D-30). `runWineCommand` has
 * the signature the TS command runner had, and runs the command in Rust (`launch_wine_command`) instead of in
 * `ProcessRunner`. The boot wires it in (88.2-21) and the TS runner is deleted (88.2-24). Its other member, `callRunner`, had
 * no caller left and went with the `launch_runner_call` channel (98.2-02).
 *
 * What the adapter does around the one invoke:
 * - hands Rust the caller's writers, each through `LogWriter.handOff()` (the TS facade stays the only rotator, D-30);
 * - waits for the log forwarder to flush, so the lines the TypeScript logged before the call precede the ones Rust writes;
 * - opens a stream in the table of `runnerStream.ts` when the caller watches the output or the spawn, sends its id as the
 *   call's `streamId` with `observe: true`, and closes it when the call settles (which delivers anything still held);
 * - narrows the answer, which the transport leaves `unknown`, to a `WineCommandResult`.
 *
 * The adapter logs nothing itself and keeps no state, and there is no TypeScript fallback (D-19), so a call Rust could not
 * make rejects the caller.
 */

/** What the adapter takes from the rest of the backend, all of it passed in at boot (88.2-21). */
export interface RunnerAdapterDeps extends RustInvokeDeps {
  /** The table `registerRunnerOutputListener` feeds, built with `createRunnerStreams({ kill })`. */
  streams: RunnerStreams
  /** `flushLogForwarder`: resolves once every line queued so far is written; never rejects. */
  flushLogs(): Promise<void>
}

/**
 * The options of a wine command: the TS ones, and the spawn class Rust runs the child as (`game` for the sideload wine launch,
 * a child that outlives GameLib; `helper`, the default, for everything else).
 */
type RunnerAdapterWineOptions = CallRunnerOptions & {
  spawnClass?: 'helper' | 'game'
}

/** What a wine command settles with (88.2-24: moved here from the deleted `commandRunner.ts`). */
export interface WineCommandResult {
  stderr: string
  stdout: string
  code?: number | null
}

/** `WineCommandArgs` with the adapter's wine options. A `WineCommandArgs` is assignable to it. */
type RunnerAdapterWineCommandArgs = Omit<WineCommandArgs, 'options'> & {
  options?: RunnerAdapterWineOptions
}

export interface RunnerAdapter {
  runWineCommand: (
    args: RunnerAdapterWineCommandArgs
  ) => Promise<WineCommandResult>
}

/**
 * Narrows Rust's answer to a wine command to a `WineCommandResult`: an object with a string `stdout` and `stderr`, and a
 * `code` that is a number or `null` when it is there (it is absent when nothing ran, an invalid wine). The answer is handed
 * on as it came.
 */
export function settleWineCommandResult(reply: unknown): WineCommandResult {
  if (
    typeof reply === 'object' &&
    reply !== null &&
    'stdout' in reply &&
    typeof reply.stdout === 'string' &&
    'stderr' in reply &&
    typeof reply.stderr === 'string' &&
    (!('code' in reply) ||
      reply.code === null ||
      typeof reply.code === 'number')
  ) {
    return reply as WineCommandResult
  }
  throw new Error('runWineCommand: the reply was not a command result')
}

/** The caller's environment as a string map; a variable with no value is left out. */
function envRecord(
  env: CallRunnerOptions['env']
): Record<string, string> | undefined {
  if (!env) return undefined
  const record: Record<string, string> = {}
  for (const [key, value] of Object.entries(env)) {
    if (typeof value === 'string') record[key] = value
  }
  return record
}

export function createRunnerAdapter(deps: RunnerAdapterDeps): RunnerAdapter {
  /**
   * The log writers handed off, in order, each once; a closed or refused writer is left out. Called after the log forwarder's
   * flush and sent with nothing awaited in between.
   */
  function handOffAll(
    writers: readonly LogWriter[] | undefined
  ): NonNullable<WineCommandRequest['logTargets']> {
    const targets: NonNullable<WineCommandRequest['logTargets']> = []
    for (const writer of writers ?? []) {
      const handOff = writer.handOff()
      if (handOff) targets.push(handOff)
    }
    return targets
  }

  async function runWineCommand(
    args: RunnerAdapterWineCommandArgs
  ): Promise<WineCommandResult> {
    const options = args.options
    const observe = !!options?.onOutput || !!args.onSpawn
    const streamId = observe
      ? deps.streams.open({
          onOutput: options?.onOutput,
          onSpawn: args.onSpawn
        })
      : undefined

    try {
      await deps.flushLogs()

      const request: WineCommandRequest = {
        // A copy: Rust builds its own argv, and the caller's list is never touched (87 finding 3).
        commandParts: [...args.commandParts],
        logTargets: handOffAll(options?.logWriters),
        spawnClass: options?.spawnClass ?? 'helper'
      }
      if (streamId !== undefined) {
        request.streamId = streamId
        request.observe = true
      }
      if (args.gameSettings) request.gameSettings = args.gameSettings
      if (args.wait !== undefined) request.wait = args.wait
      if (args.protonVerb !== undefined) request.protonVerb = args.protonVerb
      if (args.installFolderName !== undefined)
        request.installFolderName = args.installFolderName
      if (args.gameInstallPath !== undefined)
        request.gameInstallPath = args.gameInstallPath
      if (args.startFolder !== undefined) request.startFolder = args.startFolder
      if (args.skipPrefixCheckIKnowWhatImDoing !== undefined)
        request.skipPrefixCheckIKnowWhatImDoing =
          args.skipPrefixCheckIKnowWhatImDoing
      if (args.ignoreLogging !== undefined)
        request.ignoreLogging = args.ignoreLogging
      if (args.resolveOnExit !== undefined)
        request.resolveOnExit = args.resolveOnExit
      if (options?.logMessagePrefix !== undefined)
        request.logMessagePrefix = options.logMessagePrefix
      const env = envRecord(options?.env)
      const wineOptions: NonNullable<WineCommandRequest['options']> = {}
      if (env) wineOptions.env = env
      if (options?.wrappers) wineOptions.wrappers = [...options.wrappers]
      if (options?.trackKey !== undefined)
        wineOptions.trackKey = options.trackKey
      if (Object.keys(wineOptions).length) request.options = wineOptions

      return settleWineCommandResult(await wineCommandRun(deps, request))
    } finally {
      if (streamId !== undefined) deps.streams.close(streamId)
    }
  }

  return { runWineCommand }
}
