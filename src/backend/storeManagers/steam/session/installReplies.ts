import { t } from 'i18next'
import type { ExecResult } from 'common/types'
import type {
  InstallErrorAction,
  InstallResult
} from 'common/types/game_manager'

/**
 * The narrowers for what the `steaminstall_*` shims answer (`installShims.ts`, Phase 90.1, D-23). Each reads the
 * `unknown` a shim resolves to and returns a typed value, and fails closed: a reply that does not have the documented
 * shape becomes the op's plain refusal or error result, never a half-built value and never a thrown error (the 90-16
 * `parseAcquireReply` precedent, T-90.1-63). Only the members a narrower knows are copied out; an unknown member is
 * dropped, a known member of the wrong type fails the whole reply.
 *
 * A rejection narrows the same way: the transport rejects with an `Error`, which has none of a reply's members, so a
 * caller that wants a rejection read as the op's failure passes it to the same narrower
 * (`shim(...).then(parseX, parseX)`). A caller that must surface what Rust threw (validate) lets it propagate instead.
 *
 * Each narrower is a survivor row in `steamServicesShimSchedule.test.ts`, carrying `wiredIn` until the plan that wires
 * its caller (90.1-22 to 90.1-25) lands. Pure functions: no timer, no handle and nothing at load (the sidecar exit
 * contract). None reads or returns a credential, a depot key or a manifest request code (T-90.1-62).
 *
 * 95.3-18: the narrowers for the bridge depot download and verify outcome, the update estimate, the update context and the
 * installed-depot read are deleted with their shims. The bridge verify and update are Rust's own jobs (95.3-16, 95.3-17),
 * so no TS reads those replies; the channels retire in 95.3-20.
 */

type Rec = Record<string, unknown>

const isRecord = (v: unknown): v is Rec =>
  typeof v === 'object' &&
  v !== null &&
  !Array.isArray(v) &&
  !(v instanceof Error)

const isStringArray = (v: unknown): v is string[] =>
  Array.isArray(v) && v.every((s) => typeof s === 'string')

/** True when `v` is absent or of the type `check` admits. */
const optional = (v: unknown, check: (x: unknown) => boolean): boolean =>
  v === undefined || check(v)

const isString = (v: unknown): v is string => typeof v === 'string'
const isBoolean = (v: unknown): v is boolean => typeof v === 'boolean'

/**
 * The fixed text a narrowed failure carries where the op has no copy of its own (the estimate, the bridge context, an
 * `ExecResult`). English, as Rust's own `{ error }` texts are.
 */
const UNREADABLE = 'The Steam install service gave no usable reply'

const isErrorAction = (v: unknown): v is InstallErrorAction =>
  v === 'retry' || v === 'signIn' || v === 'none'

/**
 * The TS generic install failure copy (`classifyDepotError`'s fallback: the same key and default, so the catalogue
 * entry is the one already shipped). What an install reads when Rust's reply could not be read.
 */
function genericInstallError(): InstallResult {
  return {
    status: 'error',
    error: t(
      'gamelib:steam.download.error.genericV2',
      'The Steam download failed.'
    ),
    errorAction: 'retry'
  }
}

/** Narrows one `InstallResult`, or null when it is not one. */
function narrowInstallResult(raw: unknown): InstallResult | null {
  if (!isRecord(raw)) return null
  const { status } = raw
  if (status !== 'done' && status !== 'error' && status !== 'abort') return null
  if (
    !optional(raw.error, isString) ||
    !optional(raw.deferredToSetup, isBoolean) ||
    !optional(raw.installdirFallbackUsed, isBoolean) ||
    !optional(raw.errorAction, isErrorAction) ||
    !optional(raw.handedOffToSteam, isBoolean)
  ) {
    return null
  }
  const out: InstallResult = { status }
  if (raw.error !== undefined) out.error = raw.error as string
  if (raw.deferredToSetup !== undefined) {
    out.deferredToSetup = raw.deferredToSetup as boolean
  }
  if (raw.installdirFallbackUsed !== undefined) {
    out.installdirFallbackUsed = raw.installdirFallbackUsed as boolean
  }
  if (raw.errorAction !== undefined) {
    out.errorAction = raw.errorAction as InstallErrorAction
  }
  if (raw.handedOffToSteam !== undefined) {
    out.handedOffToSteam = raw.handedOffToSteam as boolean
  }
  return out
}

/** The manifest a finished native install hands the adoption tail (Phase 81 D-14). */
interface InstallHandoff {
  manifestPath: string
  skippedDepots: string[]
}

/** What `steaminstall_install` and `steaminstall_handoff` answer once narrowed. */
interface InstallReply {
  result: InstallResult
  handoff?: InstallHandoff
}

/**
 * Narrows `steaminstall_install` (and `steaminstall_handoff`, which answers the same `{ result }` with no `handoff`).
 * A malformed reply or a rejection is `{ result: { status: 'error', error: <the generic install copy> } }`, with no
 * `handoff`, so no adoption tail runs over a guessed manifest.
 */
export function parseInstallReply(reply: unknown): InstallReply {
  const failed: InstallReply = { result: genericInstallError() }
  if (!isRecord(reply)) return failed
  const result = narrowInstallResult(reply.result)
  if (!result) return failed
  if (reply.handoff === undefined) return { result }
  const { handoff } = reply
  if (
    !isRecord(handoff) ||
    !isString(handoff.manifestPath) ||
    !isStringArray(handoff.skippedDepots)
  ) {
    return failed
  }
  return {
    result,
    handoff: {
      manifestPath: handoff.manifestPath,
      skippedDepots: [...handoff.skippedDepots]
    }
  }
}

/** An `ExecResult` plus the uninstall's flag that the route shell clears the pending adoption. */
type ExecReply = ExecResult & { clearPendingAdoption?: boolean }

const EXEC_FLAGS = [
  'abort',
  'handedOffToSteam',
  'refused',
  'failed',
  'clearPendingAdoption'
] as const

/**
 * Narrows `steaminstall_uninstall_native` and `steaminstall_validate` to an `ExecResult`. A malformed reply or a
 * rejection is `{ stdout: '', stderr, error, failed: true }`: what happened is unknown and may be partial, so the
 * uninstall callback keeps the settings and clears the status for a retry, and claims neither a clean removal nor a
 * refusal that changed nothing.
 */
export function parseExecReply(reply: unknown): ExecReply {
  const failed: ExecReply = {
    stdout: '',
    stderr: UNREADABLE,
    error: UNREADABLE,
    failed: true
  }
  if (
    !isRecord(reply) ||
    !isString(reply.stdout) ||
    !isString(reply.stderr) ||
    !optional(reply.fullCommand, isString) ||
    !optional(reply.error, isString) ||
    EXEC_FLAGS.some((flag) => !optional(reply[flag], isBoolean))
  ) {
    return failed
  }
  const out: ExecReply = { stdout: reply.stdout, stderr: reply.stderr }
  if (reply.fullCommand !== undefined) {
    out.fullCommand = reply.fullCommand as string
  }
  if (reply.error !== undefined) out.error = reply.error as string
  for (const flag of EXEC_FLAGS) {
    if (reply[flag] !== undefined) out[flag] = reply[flag] as boolean
  }
  return out
}
