import { isDeepStrictEqual } from 'util'
import type { InstallResult } from 'common/types/game_manager'
import { logWarning, LogPrefix } from 'backend/logger'
import type { SteamBridgeScanVerdict } from '../stores'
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

/**
 * Narrows `steambridge_install`: `{ result, drmPrefetch }` passes only when `result` narrows through `parseInstallReply`
 * (the `steaminstall_install` narrowing) and `drmPrefetch` is `null` or `{ drmWrapper: 'steamstub', cegMarkers: string[] }`.
 * Every other shape, a rejection included, is `{ result: <the generic install error>, drmPrefetch: null }` with one
 * warning, so no DRM tail runs over a guessed reply. A `result` that failed to narrow reads as the generic error, so a
 * prefetch alongside anything but a `done` result is also refused: a refusal or an abort never starts a Valve-component
 * fetch.
 */
export function parseBridgeInstallReply(raw: unknown): BridgeInstallReply {
  if (isObj(raw) && 'drmPrefetch' in raw) {
    const { drmPrefetch } = raw
    const prefetchOk =
      drmPrefetch === null ||
      (isObj(drmPrefetch) &&
        drmPrefetch.drmWrapper === 'steamstub' &&
        isStrings(drmPrefetch.cegMarkers))
    if (prefetchOk) {
      const { result } = parseInstallReply({ result: raw.result })
      const narrowed = !isDeepStrictEqual(result, parseInstallReply({}).result)
      if (narrowed && (drmPrefetch === null || result.status === 'done')) {
        return {
          result,
          drmPrefetch:
            drmPrefetch === null
              ? null
              : {
                  drmWrapper: 'steamstub',
                  cegMarkers: [...(drmPrefetch.cegMarkers as string[])]
                }
        }
      }
    }
  }
  logWarning(
    'steambridge_install: the reply is not an install outcome',
    LogPrefix.Steam
  )
  return { result: parseInstallReply({}).result, drmPrefetch: null }
}

/**
 * Narrows `steambridge_install_finish`: `{ sent: true }` is true; anything else, a rejection included, is false (the
 * finish is not known to have been sent).
 */
export function parseInstallFinishReply(raw: unknown): boolean {
  return isObj(raw) && raw.sent === true
}
