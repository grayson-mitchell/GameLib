import { t } from 'i18next'
import type { ExecResult } from 'common/types'
import type {
  InstallErrorAction,
  InstallResult
} from 'common/types/game_manager'
import type {
  SteamUpdateEstimate,
  SteamUpdateKind,
  SteamUpdateState
} from '../mirror/updateTypes'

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
const isNumber = (v: unknown): v is number =>
  typeof v === 'number' && Number.isFinite(v)
const isNumberOrNull = (v: unknown): v is number | null =>
  v === null || isNumber(v)

/** Every element narrowed by `narrow`, or null when any one is not: a list is whole or not at all. */
function narrowList<T>(
  raw: unknown,
  narrow: (item: unknown) => T | null
): T[] | null {
  if (!Array.isArray(raw)) return null
  const out: T[] = []
  for (const item of raw) {
    const narrowed = narrow(item)
    if (narrowed === null) return null
    out.push(narrowed)
  }
  return out
}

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

/**
 * Narrows `steaminstall_cancel` (whether anything was cancelled) and `steaminstall_queue_head_installed` (whether the
 * queue head is already a current full install). Anything but `true`, a rejection included, is `false`: nothing known
 * cancelled, and the head is installed again rather than skipped.
 */
export function parseBooleanReply(reply: unknown): boolean {
  return reply === true
}

/** What `steaminstall_delete_cancelled` answers once narrowed. */
export type CancelDeleteReply =
  | { status: 'deleted'; keptSharedDirectory?: true }
  | { status: 'refused'; reason: string }

/**
 * Narrows `steaminstall_delete_cancelled`. A malformed reply or a rejection is a refusal, which keeps every file and
 * the breadcrumb (the op's own fail-closed answer).
 */
export function parseCancelDeleteReply(reply: unknown): CancelDeleteReply {
  if (isRecord(reply)) {
    if (reply.status === 'deleted') {
      // Only a literal `true` counts: the folder was kept because another Steam game shares it.
      return reply.keptSharedDirectory === true
        ? { status: 'deleted', keptSharedDirectory: true }
        : { status: 'deleted' }
    }
    if (reply.status === 'refused' && isString(reply.reason)) {
      return { status: 'refused', reason: reply.reason }
    }
  }
  return { status: 'refused', reason: 'unreadable reply' }
}

/** Narrows one `SteamUpdateEstimate`, or null. */
function narrowEstimate(raw: unknown): SteamUpdateEstimate | null {
  if (
    !isRecord(raw) ||
    !isString(raw.targetBuild) ||
    !isNumber(raw.downloadBytes) ||
    !isNumber(raw.peakBytes) ||
    !isBoolean(raw.oldManifestAvailable) ||
    !isNumber(raw.computedAt)
  ) {
    return null
  }
  return {
    targetBuild: raw.targetBuild,
    downloadBytes: raw.downloadBytes,
    peakBytes: raw.peakBytes,
    oldManifestAvailable: raw.oldManifestAvailable,
    computedAt: raw.computedAt
  }
}

// A frozen array, not a module-level Set: the module-state census (moduleStateCensus.test.ts) counts every top-level
// `new Set`, and an unmutated array literal holds no state.
const UPDATE_REASONS: readonly unknown[] = Object.freeze([
  'branch-unresolved',
  'pics-timeout',
  'pics-failed',
  'acf-unreadable'
])

/** Narrows one `SteamUpdateState`, or null. */
function narrowUpdateState(raw: unknown): SteamUpdateState | null {
  if (!isRecord(raw)) return null
  const { kind, state } = raw
  if (kind !== 'bridge' && kind !== 'registered') return null
  if (state !== 'stale' && state !== 'current' && state !== 'unknown') {
    return null
  }
  if (
    !isString(raw.appId) ||
    !isString(raw.installedBuild) ||
    !isString(raw.branch) ||
    !isNumber(raw.checkedAt) ||
    !optional(raw.targetBuild, isString) ||
    !optional(raw.reason, (r) => UPDATE_REASONS.includes(r))
  ) {
    return null
  }
  const out: SteamUpdateState = {
    appId: raw.appId,
    kind: kind as SteamUpdateKind,
    state,
    installedBuild: raw.installedBuild,
    branch: raw.branch,
    checkedAt: raw.checkedAt
  }
  if (raw.targetBuild !== undefined) out.targetBuild = raw.targetBuild as string
  if (raw.reason !== undefined) {
    out.reason = raw.reason as NonNullable<SteamUpdateState['reason']>
  }
  if (raw.pending !== undefined) {
    const p = raw.pending
    if (
      !isRecord(p) ||
      !isNumber(p.bytesToDownload) ||
      !isNumber(p.bytesDownloaded) ||
      !isNumber(p.scheduledAutoUpdate)
    ) {
      return null
    }
    out.pending = {
      bytesToDownload: p.bytesToDownload,
      bytesDownloaded: p.bytesDownloaded,
      scheduledAutoUpdate: p.scheduledAutoUpdate
    }
  }
  if (raw.estimate !== undefined) {
    const estimate = narrowEstimate(raw.estimate)
    if (!estimate) return null
    out.estimate = estimate
  }
  return out
}

/**
 * Narrows `steaminstall_detect_updates`: the states the owner recorded, in library order. A malformed reply (one bad
 * state included) or a rejection is no states, which is what the TS pass answered when its owner refused.
 */
export function parseUpdateStates(reply: unknown): SteamUpdateState[] {
  return narrowList(reply, narrowUpdateState) ?? []
}

/** What `steaminstall_update_prompt_plan` answers once narrowed. */
type UpdatePromptPlan =
  | { kind: 'launch' }
  | { kind: 'invalid-args' }
  | { kind: 'abort-notice'; messageKey: string; title: string; body: string }
  | {
      kind: 'ask'
      messageKey: string
      title: string
      message: string
      targetBuild: string
    }

/**
 * Narrows `steaminstall_update_prompt_plan`. A malformed reply or a rejection is `{ kind: 'launch' }`: the gate's own
 * answer when no update is known (a PICS failure or timeout inside the pre-launch bound launched too).
 */
export function parseUpdatePromptPlan(reply: unknown): UpdatePromptPlan {
  const launch: UpdatePromptPlan = { kind: 'launch' }
  if (!isRecord(reply)) return launch
  switch (reply.kind) {
    case 'launch':
      return launch
    case 'invalid-args':
      return { kind: 'invalid-args' }
    case 'abort-notice':
      if (
        isString(reply.messageKey) &&
        isString(reply.title) &&
        isString(reply.body)
      ) {
        return {
          kind: 'abort-notice',
          messageKey: reply.messageKey,
          title: reply.title,
          body: reply.body
        }
      }
      return launch
    case 'ask':
      if (
        isString(reply.messageKey) &&
        isString(reply.title) &&
        isString(reply.message) &&
        isString(reply.targetBuild)
      ) {
        return {
          kind: 'ask',
          messageKey: reply.messageKey,
          title: reply.title,
          message: reply.message,
          targetBuild: reply.targetBuild
        }
      }
      return launch
    default:
      return launch
  }
}

/** What `steaminstall_update_prompt_answer` answers once narrowed. */
type UpdatePromptAnswerReply = { kind: 'launch' } | { kind: 'queue-update' }

/**
 * Narrows `steaminstall_update_prompt_answer`. A malformed reply or a rejection is `{ kind: 'launch' }`, the plan's
 * own failure answer: an unrecorded ack only means the prompt shows again.
 */
export function parseUpdatePromptAnswer(
  reply: unknown
): UpdatePromptAnswerReply {
  return isRecord(reply) && reply.kind === 'queue-update'
    ? { kind: 'queue-update' }
    : { kind: 'launch' }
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

/** What a `steaminstall_helper_request` of kind `move` (MoveApp) answers once narrowed. */
type MoveAppOutcome =
  | {
      kind: 'ok'
      tracked: boolean
      finished: boolean
      installState: number | null
      folderIndex: number | null
      reason?: string
      addedLibrary?: true
    }
  | {
      kind: 'not-settled'
      reason: string
      installState: number | null
      folderIndex: number | null
      nudged: boolean
      addedLibrary?: true
    }
  | { kind: 'refused'; reason: string }
  | { kind: 'error'; stage: string; code: number; addedLibrary?: true }
  | { kind: 'unavailable'; reason: string }

/** `{ addedLibrary: true }` when Rust says the library was added, `{}` otherwise; null for a wrong type. */
function addedLibraryOf(raw: Rec): { addedLibrary?: true } | null {
  if (!optional(raw.addedLibrary, isBoolean)) return null
  return raw.addedLibrary === true ? { addedLibrary: true } : {}
}

/**
 * Narrows a MoveApp helper request. A malformed reply or a rejection is `{ kind: 'unavailable', reason:
 * 'unreadable-reply' }`: no move is claimed.
 */
export function parseMoveAppOutcome(reply: unknown): MoveAppOutcome {
  const unavailable: MoveAppOutcome = {
    kind: 'unavailable',
    reason: 'unreadable-reply'
  }
  if (!isRecord(reply)) return unavailable
  const added = addedLibraryOf(reply)
  if (!added) return unavailable
  switch (reply.kind) {
    case 'ok':
      if (
        isBoolean(reply.tracked) &&
        isBoolean(reply.finished) &&
        isNumberOrNull(reply.installState) &&
        isNumberOrNull(reply.folderIndex) &&
        optional(reply.reason, isString)
      ) {
        return {
          kind: 'ok',
          tracked: reply.tracked,
          finished: reply.finished,
          installState: reply.installState,
          folderIndex: reply.folderIndex,
          ...(reply.reason !== undefined
            ? { reason: reply.reason as string }
            : {}),
          ...added
        }
      }
      return unavailable
    case 'not-settled':
      if (
        isString(reply.reason) &&
        isNumberOrNull(reply.installState) &&
        isNumberOrNull(reply.folderIndex) &&
        isBoolean(reply.nudged)
      ) {
        return {
          kind: 'not-settled',
          reason: reply.reason,
          installState: reply.installState,
          folderIndex: reply.folderIndex,
          nudged: reply.nudged,
          ...added
        }
      }
      return unavailable
    case 'refused':
      return isString(reply.reason)
        ? { kind: 'refused', reason: reply.reason }
        : unavailable
    case 'error':
      return isString(reply.stage) && isNumber(reply.code)
        ? { kind: 'error', stage: reply.stage, code: reply.code, ...added }
        : unavailable
    case 'unavailable':
      return isString(reply.reason)
        ? { kind: 'unavailable', reason: reply.reason }
        : unavailable
    default:
      return unavailable
  }
}

/** One registered Steam library an install can target. */
interface SteamLibraryTarget {
  path: string
  steamappsDir: string
  isPrimary: boolean
}

function narrowLibraryTarget(raw: unknown): SteamLibraryTarget | null {
  if (
    !isRecord(raw) ||
    !isString(raw.path) ||
    !isString(raw.steamappsDir) ||
    !isBoolean(raw.isPrimary)
  ) {
    return null
  }
  return {
    path: raw.path,
    steamappsDir: raw.steamappsDir,
    isPrimary: raw.isPrimary
  }
}

/**
 * Narrows `steaminstall_library_targets`. A malformed reply (one bad target included) or a rejection is no targets,
 * the answer a Steam with no readable library gives, never a list missing its primary.
 */
export function parseLibraryTargets(reply: unknown): SteamLibraryTarget[] {
  return narrowList(reply, narrowLibraryTarget) ?? []
}

/** One file a select-files job fetched: the manifest filename (Windows separators), its size and lowercase hex SHA-1. */
interface SelectedFile {
  filename: string
  size: number
  sha1: string
}

/** What `steaminstall_select_files` answers once narrowed. */
interface SelectFilesReply {
  status: 'done' | 'cancelled' | 'error'
  files: SelectedFile[]
  error?: string
}

function narrowSelectedFile(raw: unknown): SelectedFile | null {
  if (
    !isRecord(raw) ||
    !isString(raw.filename) ||
    !isNumber(raw.size) ||
    !isString(raw.sha1)
  ) {
    return null
  }
  return { filename: raw.filename, size: raw.size, sha1: raw.sha1 }
}

/**
 * Narrows `steaminstall_select_files`. A malformed reply (one bad file included) or a rejection is
 * `{ status: 'error', files: [], error: <the generic install copy> }`: no file is claimed fetched.
 */
export function parseSelectFilesReply(reply: unknown): SelectFilesReply {
  const failed: SelectFilesReply = {
    status: 'error',
    files: [],
    error: genericInstallError().error
  }
  if (!isRecord(reply)) return failed
  const { status } = reply
  if (status !== 'done' && status !== 'cancelled' && status !== 'error') {
    return failed
  }
  if (!optional(reply.error, isString)) return failed
  const files = narrowList(reply.files, narrowSelectedFile)
  if (!files) return failed
  return {
    status,
    files,
    ...(reply.error !== undefined ? { error: reply.error as string } : {})
  }
}
