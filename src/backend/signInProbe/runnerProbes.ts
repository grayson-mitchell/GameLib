/**
 * Phase 49 (49-05, R2, D-17): the Epic and Amazon expiry probes. Each spawns one
 * authenticated runner command, captures its output, and hands the capture to a
 * 49-04 classifier. The only `expired` verdict is an authentication failure;
 * `applySignInVerdict` (49-04) is the only writer, called by 49-08's pass.
 *
 * 91.1-12: the Epic run, capture and classification are Rust's now (`legendary_probe`,
 * `gamelib-legendary` `auth::probe`, abort id `signin-probe-legendary`, the same bounded
 * capture and `skip_error_handler`), so `probeLegendarySession` only asks for the verdict and
 * narrows it. The pass's 45 s bound-abort still ends that run by its id (the abort registry
 * forwards an id it does not hold to Rust). Everything below about spawns, `onOutput` and
 * `skipErrorHandler` is now the Amazon (nile) probe's.
 *
 * Limits, recorded plainly (RESEARCH Probe Discretion 1a / 1c):
 *   - legendary `status --json` also checks for updates and refreshes the game
 *     list, so it is not cheap. It is still the only login-only entry that never
 *     falls into the interactive `auth` flow.
 *   - nile `list-updates --json` only refreshes its token when the access token
 *     has already expired, so a revoked refresh token is invisible until the
 *     access token ages out (RESEARCH A4). With zero installed games it exits 0
 *     before any auth call (F-49-R1-4, measured), so that run classifies
 *     `unknown`, never `healthy`. `library sync` is not a permitted substitute
 *     for THIS probe (D-16: the pass never triggers a library sync). The
 *     zero-installed latch-never-clears defect this created is resolved (quick
 *     261016-n7s): this probe command and its `unknown` verdict are unchanged,
 *     and the latch now clears from a separate observer on the `library sync`
 *     spawn that `refreshNile()` already makes on every library refresh --
 *     D-16 still holds, because that observer does not trigger a new spawn.
 *   Both were live-gated by 49-11 / 49-12; a drifted marker degrades to `unknown`.
 *
 * Every spawn passes `skipErrorHandler: true` (no modal, P2) and feeds
 * `onOutput` into a bounded capture. The capture is NEVER logged: a runner's
 * output can carry tokens (T-49-15), so this module imports no logger.
 *
 * The library managers arrive by injection (66.1), so nothing here imports
 * `storeManagers`.
 *
 * 92.1-12 (D-22): the GOG probe is Rust's too (`gog_probe_session`, `gamelib-gog` `auth::probe`): Rust runs the one
 * `gogdl auth` under the abort id `gogdl-get-credentials` and answers the verdict with the sign-in epoch captured before
 * the run. `probeGogSession` only asks and narrows. The pass's bound-abort ends that run by its id (the abort registry
 * forwards an id it does not hold to Rust).
 *
 * Sidecar exit contract: this module creates no timer, watcher or socket, so it
 * `unref()`s nothing. The child processes it starts are created by `callRunner`,
 * which does not `unref()` them (`launcher.ts`), so they ARE in-flight work and
 * the contract's second half applies: each is bounded by 49-08's
 * `boundedSignInProbe`, whose bound-abort path is
 * `callAbortController(SIGN_IN_PROBE_ABORT_IDS[store])` at
 * `SIGN_IN_PROBE_BOUND_MS` (45 000 ms). That kills the child through the
 * `AbortController` `callRunner` registered under the id. The ids are therefore
 * unique per probe (`signin-probe-legendary`, `signin-probe-nile`) or the
 * existing single GOG id (`gogdl-get-credentials`), so a bound abort can never
 * kill an unrelated runner command.
 */
import type { ExecResult } from 'common/types'
import type { SignInProbeOutcome } from 'common/signInState'
import type { ManagerDeps } from 'backend/services/types'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { gogProbeSession } from 'backend/gogrust/auth'
import { legendaryProbe } from 'backend/legendaryrust/auth'
import { classifyNileOutput, createBoundedOutputCapture } from './classify'

/** The library managers each probe drives (66.1, R3). */
export interface RunnerProbeDeps<
  R extends keyof ManagerDeps['libraryManagers']
> {
  libraryManagers: Pick<ManagerDeps['libraryManagers'], R>
}

export const SIGN_IN_PROBE_ABORT_IDS = {
  legendary: 'signin-probe-legendary',
  nile: 'signin-probe-nile',
  gog: 'gogdl-get-credentials'
} as const

/**
 * `legendary status --json`: Rust runs it under the abort id `signin-probe-legendary` and classifies the captured output
 * (`legendary_probe`, 91.1-12, RESEARCH 1a). The TS keeps the outcome bookkeeping: the verdict is narrowed to the three outcomes, and
 * a rejected call (the shell not ready, a lost reply, the bound-abort) is `unknown`, never a write.
 */
export async function probeLegendarySession(
  deps: RustInvokeDeps
): Promise<SignInProbeOutcome> {
  try {
    const verdict = await legendaryProbe(deps)
    return verdict === 'healthy' || verdict === 'expired' ? verdict : 'unknown'
  } catch {
    return 'unknown'
  }
}

/**
 * The one member of the TypeScript nile manager this probe drove. 92.3-18 deleted that manager and the Rust-backed router has no such
 * member, so from there the probe's call below throws, is caught, and reads `unknown` (as it has since 92.3-12 constructed the
 * router); Rust runs and classifies the Amazon probe itself (`nile_probe_session`). The pass and this file go in 92.3-19.
 */
export interface NileProbeRunner {
  runRunnerCommand(
    commandParts: string[],
    options: {
      abortId: string
      skipErrorHandler: boolean
      logMessagePrefix: string
      onOutput: (chunk: string) => void
    }
  ): Promise<ExecResult>
}

/** `nile list-updates --json`: classify the captured output (RESEARCH 1c). */
export async function probeNileSession(deps: {
  libraryManagers: { nile: NileProbeRunner }
}): Promise<SignInProbeOutcome> {
  try {
    const capture = createBoundedOutputCapture()
    const res = await deps.libraryManagers.nile.runRunnerCommand(
      ['list-updates', '--json'],
      {
        abortId: SIGN_IN_PROBE_ABORT_IDS.nile,
        skipErrorHandler: true,
        logMessagePrefix: 'Sign-in probe',
        onOutput: (chunk) => capture.onOutput(chunk)
      }
    )
    return classifyNileOutput({
      output: capture.text(),
      observed: capture.observed(),
      errored: Boolean(res.error),
      aborted: Boolean(res.abort)
    })
  } catch {
    return 'unknown'
  }
}

/** What the GOG probe concluded, and the Rust sign-in epoch the run began under (absent when Rust did not answer a usable one). */
export interface GogProbeAnswer {
  outcome: SignInProbeOutcome
  epoch: number | undefined
}

const UNANSWERED: GogProbeAnswer = { outcome: 'unknown', epoch: undefined }

/**
 * GOG: `gog_probe_session` answers `{ credentialsPresent, verdict, epoch }` (never the credentials). The verdict is narrowed to the
 * three outcomes and the epoch to a whole non-negative number; anything else is `unknown` (an answer with no usable verdict) or an
 * absent epoch (the pass then fences with its own counter alone). A rejected call (the shell not ready, a lost reply, the
 * bound-abort) is `unknown`, never an error and never a write.
 */
export async function probeGogSession(
  deps: RustInvokeDeps
): Promise<GogProbeAnswer> {
  try {
    const answer = await gogProbeSession(deps)
    if (typeof answer !== 'object' || answer === null) return UNANSWERED
    const { verdict, epoch } = answer as Record<string, unknown>
    if (
      verdict !== 'healthy' &&
      verdict !== 'expired' &&
      verdict !== 'unknown'
    ) {
      return UNANSWERED
    }
    return {
      outcome: verdict,
      epoch:
        typeof epoch === 'number' && Number.isInteger(epoch) && epoch >= 0
          ? epoch
          : undefined
    }
  } catch {
    return UNANSWERED
  }
}
