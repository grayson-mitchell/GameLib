import { isDeepStrictEqual } from 'util'
import type { InstallResult } from 'common/types/game_manager'
import { REMOVAL_REASONS, type RemovalReason } from 'common/types/safety'
import { logWarning, LogPrefix } from 'backend/logger'
import type { SteamBridgeScanVerdict } from '../stores'
import type { ProvisionBottleResult } from '../provisionBottle'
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

/**
 * Narrows `steambridge_resolve_launch_exe`: `{ exe: string }` is the executable's absolute path; `{ exe: null }` (Rust
 * could not resolve one: no stored target, a non-numeric appId, an unsafe installdir) and every other shape, a rejection
 * included, is `undefined` (no exe), with one warning. A caller treats `undefined` as `resolveBridgeLaunchExe` does: it
 * cannot launch, and says so.
 */
export function parseResolveLaunchExeReply(raw: unknown): string | undefined {
  if (typeof raw === 'object' && raw !== null && !Array.isArray(raw)) {
    const exe = (raw as { exe?: unknown }).exe
    if (typeof exe === 'string' && exe.length > 0) {
      return exe
    }
  }
  logWarning(
    'steambridge_resolve_launch_exe: no launch executable in the reply',
    LogPrefix.Steam
  )
  return undefined
}

type PlaceArch = 'x86' | 'x64'

/** What the DRM stamp adds to a placement that carries a shim outcome (`drm` alone on `shim-not-built`). */
interface PlaceShimStamp {
  exeArch?: PlaceArch | null
  drmWrapper?: 'steamstub' | 'none'
  /** An object means CEG was detected; `null` means the exe parsed as a PE and is not CEG; absent means not checked. */
  drm?: { kind: 'ceg'; markers: string[] } | null
}

/**
 * What `steambridge_place_shim` answers: the `PlaceShimResult` of `placeShimForGame`, by status. A placement is a typed
 * result, never a rejection: `error` carries the reason, `shim-not-built` the arch whose built shim is missing.
 */
export type PlaceShimReply =
  | ({
      status: 'placed' | 'already-placed'
      shimPath: string
      shimPaths?: string[]
      verdict?: SteamBridgeScanVerdict
    } & PlaceShimStamp)
  | ({
      status: 'placed-miss'
      shimPaths: string[]
      verdict: SteamBridgeScanVerdict
    } & PlaceShimStamp)
  | ({
      status: 'no-steam-api'
      verdict: SteamBridgeScanVerdict
    } & PlaceShimStamp)
  | ({
      status: 'withheld'
      verdict: SteamBridgeScanVerdict
      restored: string[]
    } & PlaceShimStamp)
  | ({ status: 'shim-not-built'; arch: PlaceArch } & PlaceShimStamp)
  | { status: 'error'; error: string }

const PLACE_MALFORMED: PlaceShimReply = {
  status: 'error',
  error: 'steambridge_place_shim answered a malformed reply'
}

type Obj = Record<string, unknown>

const isObj = (v: unknown): v is Obj =>
  typeof v === 'object' && v !== null && !Array.isArray(v)

const isStrings = (v: unknown): v is string[] =>
  Array.isArray(v) && v.every((s) => typeof s === 'string')

const isArch = (v: unknown): v is PlaceArch => v === 'x86' || v === 'x64'

/** The members of a scan verdict a caller persists; a reply whose verdict lacks one is malformed. */
function isPlacedVerdict(v: unknown): v is SteamBridgeScanVerdict {
  return (
    isObj(v) &&
    (v.status === 'clean' || v.status === 'miss') &&
    isArch(v.arch) &&
    isStrings(v.missingSymbols) &&
    isObj(v.interfaceVersions) &&
    Object.values(v.interfaceVersions).every((x) => typeof x === 'string') &&
    isStrings(v.stubbedInterfaces) &&
    typeof v.shimExportSetVersion === 'string' &&
    typeof v.scannedAt === 'string'
  )
}

/** `exeArch`, `drmWrapper` and `drm` when present are of the documented shapes. */
function hasValidStamp(r: Obj): boolean {
  if ('exeArch' in r && r.exeArch !== null && !isArch(r.exeArch)) return false
  if (
    'drmWrapper' in r &&
    r.drmWrapper !== 'steamstub' &&
    r.drmWrapper !== 'none'
  ) {
    return false
  }
  if ('drm' in r && r.drm !== null) {
    const drm = r.drm
    if (!isObj(drm) || drm.kind !== 'ceg' || !isStrings(drm.markers)) {
      return false
    }
  }
  return true
}

function isPlaceReply(r: Obj): boolean {
  switch (r.status) {
    case 'placed':
    case 'already-placed':
      return (
        typeof r.shimPath === 'string' &&
        r.shimPath.length > 0 &&
        (r.shimPaths === undefined || isStrings(r.shimPaths)) &&
        (r.verdict === undefined || isPlacedVerdict(r.verdict))
      )
    case 'placed-miss':
      return isStrings(r.shimPaths) && isPlacedVerdict(r.verdict)
    case 'no-steam-api':
      return isPlacedVerdict(r.verdict)
    case 'withheld':
      return isPlacedVerdict(r.verdict) && isStrings(r.restored)
    case 'shim-not-built':
      return isArch(r.arch)
    case 'error':
      return typeof r.error === 'string'
    default:
      return false
  }
}

/**
 * Narrows `steambridge_place_shim`: a known status with its members, and a stamp of the documented shapes, passes; any
 * other shape, a rejection included, becomes `{ status: 'error', error: 'steambridge_place_shim answered a malformed
 * reply' }` with one warning. A caller reads the result as it reads `placeShimForGame`'s: an `error` is a placement that
 * did not happen and says why.
 */
export function parsePlaceShimReply(raw: unknown): PlaceShimReply {
  if (isObj(raw) && isPlaceReply(raw) && hasValidStamp(raw)) {
    return raw as PlaceShimReply
  }
  logWarning(
    'steambridge_place_shim: the reply is not a placement result',
    LogPrefix.Steam
  )
  return { ...PLACE_MALFORMED }
}

/** The five words `steambridge_redist_install` answers in `status`. */
const REDIST_STATUSES = [
  'settled',
  'unsettled',
  'offline',
  'skipped',
  'cancelled'
] as const

/**
 * What `steambridge_redist_install` answers (Q7): a status, the component labels it installed and the depot ids that
 * failed.
 */
export interface RedistInstallReply {
  status: (typeof REDIST_STATUSES)[number]
  installed: string[]
  failed: string[]
}

/**
 * Narrows `steambridge_redist_install` (Q7): `{ status }` in the five words, with string-array `installed` and `failed`,
 * passes (unknown members dropped). Every other shape, a rejection included, and any status word outside the five (an
 * `aborted`, say) is `{ status: 'unsettled', installed: [], failed: [] }` with one warning: a pass whose outcome is not
 * known is one whose work may be left, so nothing unrecognised reads as `settled` or `skipped`. A caller never reads that
 * as success and never as a clean skip.
 */
export function parseRedistInstallReply(raw: unknown): RedistInstallReply {
  if (
    isObj(raw) &&
    (REDIST_STATUSES as readonly unknown[]).includes(raw.status) &&
    isStrings(raw.installed) &&
    isStrings(raw.failed)
  ) {
    return {
      status: raw.status as RedistInstallReply['status'],
      installed: [...raw.installed],
      failed: [...raw.failed]
    }
  }
  logWarning(
    'steambridge_redist_install: the reply is not a pass outcome',
    LogPrefix.Steam
  )
  return { status: 'unsettled', installed: [], failed: [] }
}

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

/** The words `steambridge_helper_ensure` answers as a status: the TS readiness words, unchanged. */
export type HelperEnsureStatus =
  | 'ready'
  | 'not-inited'
  | 'steam-client-updated'
  | 'unreachable'
  | 'fallback-identity'
  | 'steam-not-running'
  | 'steam-not-signed-in'
  | 'other-session-playing'

/**
 * What `steambridge_helper_ensure` answers once narrowed: the readiness of a bridged Play's helper. `port` and `secret`
 * are the helper's real port and the launch secret of the exact entry probed; both are present on `ready` and
 * `fallback-identity`, and the secret is exactly 64 lowercase hex.
 *
 * `rejected` is not a readiness word Rust answers: it is what a REJECTED call reads as (`steambridge:shutting-down`,
 * `steambridge:not-ready`, a `helper:*` spawn word, a transport error or a lost reply), with the rejection's category
 * word in `error`. It says nothing about this game's bridge, so it must never mark the bridge failed or offer a
 * fallback; the launch just does not go ahead.
 */
export interface HelperEnsureReply {
  status: HelperEnsureStatus | 'rejected'
  ready: boolean
  port?: number
  secret?: string
  error?: string
}

const ENSURE_STATUSES: readonly string[] = [
  'ready',
  'not-inited',
  'steam-client-updated',
  'unreachable',
  'fallback-identity',
  'steam-not-running',
  'steam-not-signed-in',
  'other-session-playing'
] satisfies HelperEnsureStatus[]

const LAUNCH_SECRET = /^[0-9a-f]{64}$/

/** The category word of the rejection a quit racing a Play produces (`steambridge:shutting-down`). */
const SHUTTING_DOWN_WORD = 'steambridge:shutting-down'

/** The category word of the rejection a Stop (or the sidecar's end) overtaking a waiting ensure produces (WR-03). */
const STOPPED_WORD = 'steambridge:stopped'

/** What an unreadable ensure reply reads as: the helper never answered, so the launch does not go ahead. */
function ensureUnreachable(): HelperEnsureReply {
  return { status: 'unreachable', ready: false }
}

/**
 * Narrows `steambridge_helper_ensure` (96-17, T-96-34): `{ status, ready, port?, secret? }` where `status` is one of the
 * eight readiness words, `port` an integer in 1024..65535 when present, and `secret` exactly 64 lowercase hex when
 * present. `ready` must agree with the status (`ready` and `fallback-identity` are the only ready ones, and carry both
 * a port and a secret). A rejection answers `{ status: 'rejected', ready: false, error: <category word> }`, kept apart
 * from a real `unreachable` because a rejection is not an answer about the game's bridge (WR-01). Any other unreadable
 * reply answers `{ status: 'unreachable', ready: false }`. Unknown members are dropped. The warning names a rejection's
 * category word only (and none for `steambridge:shutting-down` or `steambridge:stopped`, a quit or a Stop racing a Play): it never holds the reply, so it
 * never holds the secret.
 */
export function parseHelperEnsureReply(raw: unknown): HelperEnsureReply {
  if (raw instanceof Error) {
    const word = rejectionWord(raw)
    if (word !== SHUTTING_DOWN_WORD && word !== STOPPED_WORD) {
      logWarning(
        `steambridge_helper_ensure: rejected (${word})`,
        LogPrefix.Steam
      )
    }
    return { status: 'rejected', ready: false, error: word }
  }
  if (isObj(raw) && typeof raw.status === 'string') {
    const status = raw.status
    const hasPort = raw.port !== undefined && raw.port !== null
    const hasSecret = raw.secret !== undefined && raw.secret !== null
    const portOk =
      !hasPort ||
      (typeof raw.port === 'number' &&
        Number.isInteger(raw.port) &&
        raw.port >= 1024 &&
        raw.port <= 65535)
    const secretOk =
      !hasSecret ||
      (typeof raw.secret === 'string' && LAUNCH_SECRET.test(raw.secret))
    const readyStatus = status === 'ready' || status === 'fallback-identity'
    if (
      ENSURE_STATUSES.includes(status) &&
      typeof raw.ready === 'boolean' &&
      raw.ready === readyStatus &&
      portOk &&
      secretOk &&
      (!readyStatus || (hasPort && hasSecret)) &&
      (raw.error === undefined || typeof raw.error === 'string')
    ) {
      return {
        status: status as HelperEnsureStatus,
        ready: raw.ready,
        ...(hasPort ? { port: raw.port as number } : {}),
        ...(hasSecret ? { secret: raw.secret as string } : {}),
        ...(typeof raw.error === 'string' ? { error: raw.error } : {})
      }
    }
  }
  logWarning(
    'steambridge_helper_ensure: the reply is not a readiness answer',
    LogPrefix.Steam
  )
  return ensureUnreachable()
}

/**
 * Narrows `steambridge_helper_stop` (96-17): `{ stopped }` with a boolean. Any other shape, a rejection included, is
 * `{ stopped: false }`: a stop is a safe no-op, so an unreadable answer never fails the stop path. A rejection logs one
 * warning holding its category word only.
 */
export function parseHelperStopReply(raw: unknown): { stopped: boolean } {
  if (raw instanceof Error) {
    logWarning(
      `steambridge_helper_stop: rejected (${rejectionWord(raw)})`,
      LogPrefix.Steam
    )
    return { stopped: false }
  }
  if (isObj(raw) && typeof raw.stopped === 'boolean') {
    return { stopped: raw.stopped }
  }
  return { stopped: false }
}

/**
 * Narrows `steambridge_helper_hosting` (96-17, T-96-41, fail closed): `false` only for exactly `{ hosting: false }`.
 * Everything else, a rejection included, reads as hosting, so the quit dialog asks whenever Rust cannot say no helper is
 * hosting a game.
 */
export function parseHelperHostingReply(raw: unknown): boolean {
  return !(isObj(raw) && raw.hosting === false)
}

/** What `steambridge_other_session` answers: the guard's three verdicts. */
export type OtherSessionReply =
  | { kind: 'playing'; otherAppId: number | null }
  | { kind: 'clear' }
  | { kind: 'unknown'; reason: string }

/**
 * Narrows `steambridge_other_session` (96-17): `playing` (with the other app's id or `null`), `clear`, or `unknown`
 * (with a reason word). Any other shape, a rejection included, is `{ kind: 'unknown', reason: 'bad-reply' }`: an
 * unreadable reading is never "playing", so it never blocks a launch.
 */
export function parseOtherSessionReply(raw: unknown): OtherSessionReply {
  if (isObj(raw)) {
    if (
      raw.kind === 'playing' &&
      (raw.otherAppId === null || typeof raw.otherAppId === 'number')
    ) {
      return { kind: 'playing', otherAppId: raw.otherAppId }
    }
    if (raw.kind === 'clear') return { kind: 'clear' }
    if (raw.kind === 'unknown' && typeof raw.reason === 'string') {
      return { kind: 'unknown', reason: raw.reason }
    }
  }
  return { kind: 'unknown', reason: 'bad-reply' }
}

/**
 * Narrows `steambridge_play_here` (96-17): `true` only for `{ ok: true, ... }`. A refusal (`{ ok: false, reason }`,
 * `bad-app-id` included), any other shape and a rejection are `false`: the dialog stays and nothing is launched.
 */
export function parsePlayHereReply(raw: unknown): boolean {
  return isObj(raw) && raw.ok === true
}

/** What `steambridge_bottle_stop` answers in `stop` mode: the three outcomes the Stop path reads. */
type BottleStopReply =
  | { status: 'stopped' }
  | { status: 'absent' }
  | { status: 'refused'; error: string }

/** What an unreadable stop reply, a rejection included, reads as: a fixed text, never a path. */
const BOTTLE_STOP_BAD_REPLY = 'Bottle stop answered unexpectedly'

/**
 * Narrows `steambridge_bottle_stop` in `stop` mode (96.1-08): `stopped`, `absent`, or `refused` with Rust's error text. Any
 * other shape, a rejection included, is `{ status: 'refused', error: 'Bottle stop answered unexpectedly' }`: an unreadable
 * answer is never read as a stopped bottle. A refusal with no text keeps the fixed text.
 */
export function parseBottleStopReply(raw: unknown): BottleStopReply {
  if (isObj(raw)) {
    if (raw.status === 'stopped') return { status: 'stopped' }
    if (raw.status === 'absent') return { status: 'absent' }
    if (raw.status === 'refused') {
      return {
        status: 'refused',
        error:
          typeof raw.error === 'string' && raw.error.length > 0
            ? raw.error
            : BOTTLE_STOP_BAD_REPLY
      }
    }
  }
  return { status: 'refused', error: BOTTLE_STOP_BAD_REPLY }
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
 * schedule and `cancelled` for a cancel. Any other shape, a rejection included, is `false`.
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
 * and `null` for `{ phase: null }` (the app has no session), which is silent. Any other shape reads as `null` with one
 * warning holding a fixed word, and so does a rejection, with its category word only (`steambridge_session_phase:bad-args`
 * for a non-Steam appId, never a path): an unreadable answer is never a live session. The warning names no reply body.
 */
export function parseSessionPhaseReply(
  raw: unknown
): 'starting' | 'running' | null {
  if (raw instanceof Error) {
    logWarning(
      `steambridge_session_phase: rejected (${rejectionWord(raw)})`,
      LogPrefix.Steam
    )
    return null
  }
  if (isObj(raw)) {
    if (raw.phase === 'starting' || raw.phase === 'running') return raw.phase
    if (raw.phase === null) return null
  }
  logWarning(
    'steambridge_session_phase: the reply is not a phase answer',
    LogPrefix.Steam
  )
  return null
}

/** What `steambridge_launch` answers once the wine child is spawned: the session's generation and the helper's status word. */
type LaunchReply =
  | {
      started: true
      generation: number
      helper: 'ready' | 'fallback-identity' | null
    }
  | { started: false }

/**
 * Narrows `steambridge_launch` (96.2-12): `{ started: true, generation, helper }` only for `{ started: true }` with a
 * non-negative integer `generation` and a `helper` that is absent (`null` here), `ready` or `fallback-identity`. A refusal
 * (`{ started: false }`, with or without a generation) is `{ started: false }` and silent. Any other shape, a rejection
 * included (its category word only, `steambridge_launch:bad-args` for a non-Steam appId, never a path), is
 * `{ started: false }` with one warning: an unreadable answer is never a started game. Members it does not know are dropped.
 */
export function parseLaunchReply(raw: unknown): LaunchReply {
  if (raw instanceof Error) {
    logWarning(
      `steambridge_launch: rejected (${rejectionWord(raw)})`,
      LogPrefix.Steam
    )
    return { started: false }
  }
  if (isObj(raw)) {
    if (raw.started === false) return { started: false }
    if (
      raw.started === true &&
      typeof raw.generation === 'number' &&
      Number.isSafeInteger(raw.generation) &&
      raw.generation >= 0 &&
      (raw.helper === undefined ||
        raw.helper === 'ready' ||
        raw.helper === 'fallback-identity')
    ) {
      return {
        started: true,
        generation: raw.generation,
        helper: raw.helper ?? null
      }
    }
  }
  logWarning(
    'steambridge_launch: the reply is not a launch answer',
    LogPrefix.Steam
  )
  return { started: false }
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
