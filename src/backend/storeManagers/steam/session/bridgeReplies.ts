import { isDeepStrictEqual } from 'util'
import type { GameSettings } from 'common/types'
import type { InstallResult } from 'common/types/game_manager'
import { REMOVAL_REASONS, type RemovalReason } from 'common/types/safety'
import { logWarning, LogPrefix } from 'backend/logger'
import type { ProvisionBottleResult } from '../bridgeBottleLifecycle'
import { parseInstallReply } from './installReplies'

/**
 * The narrowers for what the `steambridge_*` shims answer (`bridgeShims.ts`, Phase 95). Each reads the `unknown` a shim
 * resolves to and returns a typed value, and fails closed: a reply that does not have the documented shape becomes the
 * op's plain "nothing" answer, never a half-built value and never a thrown error (the `installReplies.ts` precedent). A
 * rejection narrows the same way, so a caller that wants a rejection read as the op's failure passes it to the same
 * narrower (`shim(...).then(parseX, parseX)`).
 *
 * Each narrower is a survivor row in `steamServicesShimSchedule.test.ts`, carrying `wiredIn` until the plan that wires
 * its caller lands. Pure functions: no timer, no handle and nothing at load (the sidecar exit contract).
 */

type Obj = Record<string, unknown>

const isObj = (v: unknown): v is Obj =>
  typeof v === 'object' && v !== null && !Array.isArray(v)

const isStrings = (v: unknown): v is string[] =>
  Array.isArray(v) && v.every((s) => typeof s === 'string')

/**
 * What `steambridge_install` answers: the install's outcome and, when the exe carries SteamStub, the prefetch decision
 * the TS DRM tail acts on (`null` means no prefetch).
 */
export interface BridgeInstallReply {
  result: InstallResult
  drmPrefetch: { drmWrapper: 'steamstub'; cegMarkers: string[] } | null
}

/** The prefetch decision an op answers for the TS DRM tail: a SteamStub exe and its CEG markers. */
export type BridgeDrmPrefetch = BridgeInstallReply['drmPrefetch']

/** `null`, or a copy of a well-formed SteamStub decision; `undefined` for any other shape (the reply is then refused). */
function readPrefetch(raw: unknown): BridgeDrmPrefetch | undefined {
  if (raw === null) return null
  if (
    isObj(raw) &&
    raw.drmWrapper === 'steamstub' &&
    isStrings(raw.cegMarkers)
  ) {
    return { drmWrapper: 'steamstub', cegMarkers: [...raw.cegMarkers] }
  }
  return undefined
}

/**
 * The reading both `steambridge_install` and `steambridge_update` share: `{ result, drmPrefetch }` passes only when
 * `result` narrows through `parseInstallReply` (the `steaminstall_install` narrowing) and `drmPrefetch` is `null` or
 * `{ drmWrapper: 'steamstub', cegMarkers: string[] }`. Every other shape, a rejection included, is
 * `{ result: <the generic install error>, drmPrefetch: null }` with one warning naming `op`, so no DRM tail runs over a
 * guessed reply. A `result` that failed to narrow reads as the generic error, so a prefetch alongside anything but a
 * `done` result is also refused: a refusal or an abort never starts a Valve-component fetch.
 */
function readInstallLikeReply(raw: unknown, op: string): BridgeInstallReply {
  if (isObj(raw) && 'drmPrefetch' in raw) {
    const prefetch = readPrefetch(raw.drmPrefetch)
    if (prefetch !== undefined) {
      const { result } = parseInstallReply({ result: raw.result })
      const narrowed = !isDeepStrictEqual(result, parseInstallReply({}).result)
      if (narrowed && (prefetch === null || result.status === 'done')) {
        return { result, drmPrefetch: prefetch }
      }
    }
  }
  logWarning(`${op}: the reply is not an install outcome`, LogPrefix.Steam)
  return { result: parseInstallReply({}).result, drmPrefetch: null }
}

/** Narrows `steambridge_install`; see {@link readInstallLikeReply}. */
export function parseBridgeInstallReply(raw: unknown): BridgeInstallReply {
  return readInstallLikeReply(raw, 'steambridge_install')
}

/**
 * Narrows `steambridge_update` (95.3): the same `{ result, drmPrefetch }` as the install, read the same way and failing
 * closed the same way (an unreadable reply or a rejection is the generic install error with no prefetch, never a done
 * update).
 */
export function parseBridgeUpdateReply(raw: unknown): BridgeInstallReply {
  return readInstallLikeReply(raw, 'steambridge_update')
}

/**
 * Narrows `steambridge_install_finish`: `{ sent: true }` is true; anything else, a rejection included, is false (the
 * finish is not known to have been sent).
 */
export function parseInstallFinishReply(raw: unknown): boolean {
  return isObj(raw) && raw.sent === true
}

/** What `steambridge_uninstall` answers: the removal's outcome, which the driver maps to an `ExecResult`. */
export type BridgeUninstallReply =
  | { outcome: 'removed' | 'absent' }
  | { outcome: 'refused'; reason: RemovalReason; otherKey?: string }
  | { outcome: 'error'; error: string }

/** What the TS read an unreadable removal reply as (`UNEXPECTED_REMOVE_REPLY`, `bridgeBottleLifecycle.ts`), byte for byte. */
const UNEXPECTED_REMOVE_REPLY = 'Bottle removal answered unexpectedly'

/**
 * Narrows `steambridge_uninstall` (95.3): `removed` and `absent`; `refused` with a `reason` in the known removal words and
 * an optional string `otherKey`; `error` with its text. Every other shape, a rejection included, and a refusal naming a
 * reason outside the words, is `{ outcome: 'error', error: <the generic removal copy> }` with one warning: an unreadable
 * answer is a removal that did not complete, never a removed bottle. A caller that must tell the observation failing
 * (`steambridge_uninstall:observe-failed`) from the rest reads the rejection before this.
 */
export function parseBridgeUninstallReply(raw: unknown): BridgeUninstallReply {
  if (isObj(raw)) {
    switch (raw.outcome) {
      case 'removed':
      case 'absent':
        return { outcome: raw.outcome }
      case 'refused':
        if (
          typeof raw.reason === 'string' &&
          (REMOVAL_REASONS as readonly string[]).includes(raw.reason) &&
          (raw.otherKey === undefined || typeof raw.otherKey === 'string')
        ) {
          return {
            outcome: 'refused',
            reason: raw.reason as RemovalReason,
            ...(raw.otherKey !== undefined ? { otherKey: raw.otherKey } : {})
          }
        }
        break
      case 'error':
        if (typeof raw.error === 'string') {
          return { outcome: 'error', error: raw.error }
        }
        break
    }
  }
  logWarning(
    'steambridge_uninstall: the reply is not a removal outcome',
    LogPrefix.Steam
  )
  return { outcome: 'error', error: UNEXPECTED_REMOVE_REPLY }
}

/**
 * What `steambridge_remove_all_copies` answers (96.3-12): the sweep's tally, as the renderer's `steamRemoveAllCopies` reads
 * it. `error` is `invalid appId` (a non-numeric name, nothing was called) or `sweep failed` (the closing observation
 * failed, or the answer was unreadable); the counts are what was removed and refused before it.
 */
export interface RemoveAllCopiesReply {
  removed: number
  refused: number
  error?: 'invalid appId' | 'sweep failed'
}

const isCount = (v: unknown): v is number =>
  typeof v === 'number' && Number.isSafeInteger(v) && v >= 0

/**
 * Narrows `steambridge_remove_all_copies` (96.3-12): non-negative whole `removed` and `refused` counts, and an `error`
 * that is absent or one of the two words the sweep answers. Every other shape, a rejection included, is
 * `{ removed: 0, refused: 0, error: 'sweep failed' }` with one warning: an unreadable answer is a sweep that did not
 * complete, never a clean one. A caller passes a rejection to this same narrower (`shim(...).then(parseX, parseX)`).
 */
export function parseRemoveAllCopiesReply(raw: unknown): RemoveAllCopiesReply {
  if (isObj(raw) && isCount(raw.removed) && isCount(raw.refused)) {
    const { removed, refused } = raw
    if (raw.error === undefined) return { removed, refused }
    if (raw.error === 'invalid appId' || raw.error === 'sweep failed') {
      return { removed, refused, error: raw.error }
    }
  }
  logWarning(
    'steambridge_remove_all_copies: the reply is not a sweep tally',
    LogPrefix.Steam
  )
  return { removed: 0, refused: 0, error: 'sweep failed' }
}

/**
 * What `steambridge_verify` answers (95.3): a verified tree (whether anything was repaired, and the report text the
 * dispatcher shows), a verify the user stopped, or an error with its text. Each carries the follow-ups' prefetch decision
 * for the TS DRM tail, which runs whatever the outcome (the follow-ups run after any attempted job).
 */
export type BridgeVerifyReply =
  | {
      outcome: 'verified'
      repaired: boolean
      report: string
      drmPrefetch: BridgeDrmPrefetch
    }
  | { outcome: 'cancelled'; drmPrefetch: BridgeDrmPrefetch }
  | { outcome: 'error'; error: string; drmPrefetch: BridgeDrmPrefetch }

/** What an unreadable verify reply reads as: a fixed word, like a rejection word, so no copy is rendered here. */
const VERIFY_BAD_REPLY = 'steambridge_verify:bad-reply'

/** The category word of a rejection, or `unknown`; never a path. */
function rejectionWord(error: Error): string {
  return /^[a-z0-9_:-]{1,64}$/i.test(error.message) ? error.message : 'unknown'
}

/**
 * Narrows `steambridge_verify` (95.3): `verified` with a boolean `repaired` and a string `report`, `cancelled`, and
 * `error` with its text, each with `drmPrefetch` either `null` or `{ drmWrapper: 'steamstub', cegMarkers }`. A rejection
 * reads as an error carrying the rejection's word (the category word, never a path), and every other shape as
 * `{ outcome: 'error', error: 'steambridge_verify:bad-reply', drmPrefetch: null }` with one warning: an unreadable answer
 * is never a verified game. The words are fixed, so the narrower renders no copy.
 */
export function parseBridgeVerifyReply(raw: unknown): BridgeVerifyReply {
  if (raw instanceof Error) {
    return { outcome: 'error', error: rejectionWord(raw), drmPrefetch: null }
  }
  if (isObj(raw) && 'drmPrefetch' in raw) {
    const drmPrefetch = readPrefetch(raw.drmPrefetch)
    if (drmPrefetch !== undefined) {
      if (raw.outcome === 'cancelled') {
        return { outcome: 'cancelled', drmPrefetch }
      }
      if (raw.outcome === 'error' && typeof raw.error === 'string') {
        return { outcome: 'error', error: raw.error, drmPrefetch }
      }
      if (
        raw.outcome === 'verified' &&
        typeof raw.repaired === 'boolean' &&
        typeof raw.report === 'string'
      ) {
        return {
          outcome: 'verified',
          repaired: raw.repaired,
          report: raw.report,
          drmPrefetch
        }
      }
    }
  }
  logWarning(
    'steambridge_verify: the reply is not a verify outcome',
    LogPrefix.Steam
  )
  return { outcome: 'error', error: VERIFY_BAD_REPLY, drmPrefetch: null }
}

/**
 * Narrows `steambridge_helper_hosting` (96-17, T-96-41, fail closed): `false` only for exactly `{ hosting: false }`.
 * Everything else, a rejection included, reads as hosting, so the quit dialog asks whenever Rust cannot say no helper is
 * hosting a game.
 */
export function parseHelperHostingReply(raw: unknown): boolean {
  return !(isObj(raw) && raw.hosting === false)
}

/**
 * Narrows `steambridge_play_here` (96-17): `true` only for `{ ok: true, ... }`. A refusal (`{ ok: false, reason }`,
 * `bad-app-id` included), any other shape and a rejection are `false`: the dialog stays and nothing is launched.
 */
export function parsePlayHereReply(raw: unknown): boolean {
  return isObj(raw) && raw.ok === true
}

/**
 * Narrows `steambridge_bottle_stop` in `kill`, `end` and `end-with` mode (96.1-08): `true` only for exactly `{ killed: true }`.
 * Everything else, a rejection included, is `false`: the three TS kills resolved `false` for "nothing ended", so an
 * unreadable answer is never read as a kill that ran.
 */
export function parseBottleKilledReply(raw: unknown): boolean {
  return isObj(raw) && raw.killed === true
}

/**
 * Narrows `steambridge_bottle_settle` (96.1-08): `true` only for `{ [key]: true }`, where `key` is `scheduled` for a
 * schedule and `cancelled` for a cancel (the one TS caller since 96.2-22 is the gate's early cancel, 97's). Any other
 * shape, a rejection included, is `false`.
 */
export function parseBottleSettleReply(
  raw: unknown,
  key: 'scheduled' | 'cancelled'
): boolean {
  return isObj(raw) && raw[key] === true
}

/** What an unreadable provision reply, a rejection included, reads as: a fixed text, never a path. */
const BOTTLE_PROVISION_BAD_REPLY = 'Bottle provisioning answered unexpectedly'

/** The error codes the install driver branches on (`ProvisionBottleResult.errorCode`); any other code is dropped. */
const PROVISION_ERROR_CODES: readonly NonNullable<
  ProvisionBottleResult['errorCode']
>[] = [
  'crossover-missing',
  'crossover-create-timeout',
  'crossover-create-failed',
  'provision-aborted'
]

/**
 * Narrows `steambridge_bottle_provision` (96.1-09) to the `ProvisionBottleResult` the install driver reads. `status` must be
 * `done` or `error`; `errorCode` is passed only when it is one of the known codes, `error` only as text and `createdHere`
 * only as a boolean. Any other shape, a rejection included, is `{ status: 'error', error: 'Bottle provisioning answered
 * unexpectedly' }`: an unreadable answer is never read as a created bottle. An error with no text takes the fixed text.
 */
export function parseBottleProvisionReply(raw: unknown): ProvisionBottleResult {
  if (isObj(raw) && (raw.status === 'done' || raw.status === 'error')) {
    const code = PROVISION_ERROR_CODES.find((known) => known === raw.errorCode)
    const text =
      typeof raw.error === 'string' && raw.error.length > 0
        ? raw.error
        : undefined
    return {
      status: raw.status,
      ...(code ? { errorCode: code } : {}),
      ...(text !== undefined
        ? { error: text }
        : raw.status === 'error'
          ? { error: BOTTLE_PROVISION_BAD_REPLY }
          : {}),
      ...(typeof raw.createdHere === 'boolean'
        ? { createdHere: raw.createdHere }
        : {})
    }
  }
  return { status: 'error', error: BOTTLE_PROVISION_BAD_REPLY }
}

/**
 * Narrows `steambridge_bottle_discard` (96.1-09): `true` only for exactly `{ removed: true }`. Any other shape, a rejection
 * included, is `false`: the discard is best effort, and an unreadable answer is never read as a removed bottle.
 */
export function parseBottleDiscardReply(raw: unknown): boolean {
  return isObj(raw) && raw.removed === true
}

/**
 * Narrows `steambridge_session_phase` (96.2-12): `'starting'` or `'running'` for exactly `{ phase: 'starting' | 'running' }`,
 * and `null` for `{ phase: null }` (the app has no session), which is silent. Any other shape reads as `'unknown'` with one
 * warning holding a fixed word, and so does a rejection, with its category word only (`steambridge_session_phase:bad-args`
 * for a non-Steam appId, never a path). An unreadable answer is never "nothing live": the readers are guards (the engine
 * switch, the verify/update gate, the duplicate-dispatch guard) that must fail closed (96.2 WR-02). The warning names no
 * reply body.
 */
export function parseSessionPhaseReply(
  raw: unknown
): 'starting' | 'running' | 'unknown' | null {
  if (raw instanceof Error) {
    logWarning(
      `steambridge_session_phase: rejected (${rejectionWord(raw)})`,
      LogPrefix.Steam
    )
    return 'unknown'
  }
  if (isObj(raw)) {
    if (raw.phase === 'starting' || raw.phase === 'running') return raw.phase
    if (raw.phase === null) return null
  }
  logWarning(
    'steambridge_session_phase: the reply is not a phase answer',
    LogPrefix.Steam
  )
  return 'unknown'
}

/**
 * Narrows `steambridge_session_stop` (96.2-12): `true` only for exactly `{ stopped: true }`, `false` for `{ stopped: false }`
 * (nothing of the bridge's was running), silently. Any other shape is `false` with one warning, and so is a rejection, with
 * its category word only (`steambridge_session_stop:bad-args` for a non-Steam appId, never a path): an unreadable answer is
 * never a session that ended.
 */
export function parseSessionStopReply(raw: unknown): boolean {
  if (raw instanceof Error) {
    logWarning(
      `steambridge_session_stop: rejected (${rejectionWord(raw)})`,
      LogPrefix.Steam
    )
    return false
  }
  if (isObj(raw) && typeof raw.stopped === 'boolean') return raw.stopped
  logWarning(
    'steambridge_session_stop: the reply is not a stop answer',
    LogPrefix.Steam
  )
  return false
}

/** What `steambridge_drm_prefetch` answers: `step` is the failed step's word, `null` when GameLib was quitting. */
export type DrmPrefetchReply =
  | { status: 'ok' }
  | { status: 'not-applicable' }
  | { status: 'error'; step: string | null; cause: string }

/** The most of Rust's own fixed cause word a reading carries. */
const PREFETCH_CAUSE_MAX = 200

/**
 * Narrows `steambridge_drm_prefetch` (97.1-12, D-15): `{ status: 'ok' }`, `{ status: 'not-applicable' }` and `{ status:
 * 'error', step?, cause? }`, the last read as `{ status: 'error', step, cause }` with `step` `null` when it is not a
 * word. Any other shape reads as `{ status: 'error', step: null, cause: 'bad-reply' }` with one warning holding a fixed
 * word, and so does a rejection, with its category word only (never a path or a reply body): an unreadable answer is never
 * an `ok`, so the caller reports a prefetch that did not finish (Play retries it).
 */
export function parseDrmPrefetchReply(raw: unknown): DrmPrefetchReply {
  if (raw instanceof Error) {
    logWarning(
      `steambridge_drm_prefetch: rejected (${rejectionWord(raw)})`,
      LogPrefix.Steam
    )
    return { status: 'error', step: null, cause: rejectionWord(raw) }
  }
  if (isObj(raw)) {
    if (raw.status === 'ok') return { status: 'ok' }
    if (raw.status === 'not-applicable') return { status: 'not-applicable' }
    if (raw.status === 'error') {
      return {
        status: 'error',
        step:
          typeof raw.step === 'string' && /^[a-z0-9_:-]{1,64}$/i.test(raw.step)
            ? raw.step
            : null,
        cause:
          typeof raw.cause === 'string'
            ? raw.cause.slice(0, PREFETCH_CAUSE_MAX)
            : 'unknown'
      }
    }
  }
  logWarning(
    'steambridge_drm_prefetch: the reply is not a prefetch answer',
    LogPrefix.Steam
  )
  return { status: 'error', step: null, cause: 'bad-reply' }
}

/** What `steambridge_bridge_bottle_settings` answers: whether a runner or engine is live for the app, and the settings. */
export interface BridgeBottleSettingsReply {
  live: boolean
  settings: GameSettings
}

/**
 * Narrows `steambridge_bridge_bottle_settings` (97.3-12): exactly `{ live: boolean, settings: object }`, the settings
 * holding a wine installation and a string bottle name. Any other shape is `null` with one warning holding a fixed word, and
 * so is a rejection, with its category word only (`steambridge:not-ready`, `steambridge_bridge_bottle_settings:bad-args`,
 * never a path). An unreadable answer is never stock settings: the callers answer "unavailable" for `null`. The warning
 * names no reply body (the settings hold paths).
 */
export function parseBridgeBottleSettingsReply(
  raw: unknown
): BridgeBottleSettingsReply | null {
  if (raw instanceof Error) {
    logWarning(
      `steambridge_bridge_bottle_settings: rejected (${rejectionWord(raw)})`,
      LogPrefix.Steam
    )
    return null
  }
  if (
    isObj(raw) &&
    Object.keys(raw).length === 2 &&
    typeof raw.live === 'boolean' &&
    isObj(raw.settings) &&
    isObj(raw.settings.wineVersion) &&
    typeof raw.settings.wineVersion.bin === 'string' &&
    typeof raw.settings.wineCrossoverBottle === 'string'
  ) {
    return { live: raw.live, settings: raw.settings as unknown as GameSettings }
  }
  logWarning(
    'steambridge_bridge_bottle_settings: the reply is not a settings answer',
    LogPrefix.Steam
  )
  return null
}
