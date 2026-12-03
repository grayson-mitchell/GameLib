/**
 * Steam update detection for both install kinds (STEAM-01, spikes 069/070).
 *
 * - bridge installs (an ACF in a bridge bottle): stale iff the ACF buildid differs from the anonymous
 *   PICS `depots.branches.<branch>.buildid`, branch = ACF BetaKey or public. A branch PICS cannot show
 *   anonymously, or that is password-gated, is 'unknown', never 'stale' (D-15).
 * - Steam-registered installs (an ACF in a native library root): stale from the ACF alone; PICS is
 *   consulted only when Steam is definitely not running.
 *
 * One batched anonymous PICS read per call; the timeout bounds the anonymous connect and the read together. What this
 * file keeps is the I/O: the ACF read, the PICS call with its timeout and the Steam-process probe. The decision and the
 * per-boot cache are Rust's (`gamelib-steamlib` `updates.rs`, D-03 group 3, D-24): a pass sends the owner one
 * observation per app (`steamlibUpdateObserve`) and the state it answers is applied to the mirror, which is where every
 * reader (`getLastKnownSteamUpdateState`, the update badge's pull, D-31) reads it. A PICS failure never turns a known
 * state into 'stale' or 'current', except that a registered game whose ACF reached the known target build is
 * 'current'; with no prior knowledge a failed PICS read leaves the game 'unknown' with its reason, and a bridge app
 * whose ACF cannot be read is sent with no candidate and is 'unknown'/'acf-unreadable'. The owner decides all of that.
 */
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { SteamLibrariesDeps } from 'backend/utils'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamLibraryStateDeps } from 'backend/services/types'
import type { AnonymousClientSlice } from './session/anonPics'
import { getBottleSteamappsDir, type BottleSettingsDeps } from './bottle'
import { findBridgeInstallBottle } from './bridgeBottle'
import { listSteamClientPids, type SteamProbeDeps } from './steamClientProcess'
import { withTimeout, isTimeoutError } from './withTimeout'
import {
  steamlibUpdateInvalidate,
  steamlibUpdateNeedsPics,
  steamlibUpdateObserve,
  steamlibUpdateSetEstimate,
  type SteamUpdateObservation
} from './mirror/updateShims'
import {
  readAcfUpdateFieldsFromDir,
  readAcfUpdateState,
  type AcfUpdateFields
} from './library/acfUpdateState'

export type SteamUpdateKind = 'bridge' | 'registered'
export type SteamUpdateStateValue = 'stale' | 'current' | 'unknown'

export interface SteamUpdateEstimate {
  targetBuild: string
  downloadBytes: number
  peakBytes: number
  oldManifestAvailable: boolean
  computedAt: number
}

export interface SteamUpdateState {
  appId: string
  kind: SteamUpdateKind
  state: SteamUpdateStateValue
  installedBuild: string
  targetBuild?: string
  branch: string
  reason?:
    | 'branch-unresolved'
    | 'pics-timeout'
    | 'pics-failed'
    | 'acf-unreadable'
  checkedAt: number
  pending?: {
    bytesToDownload: number
    bytesDownloaded: number
    scheduledAutoUpdate: number
  }
  estimate?: SteamUpdateEstimate
}

export const STEAM_UPDATE_PICS_TTL_MS = 600_000
export const STEAM_UPDATE_REFRESH_TIMEOUT_MS = 20_000
export const STEAM_UPDATE_PRELAUNCH_TIMEOUT_MS = 3_000

export type SteamUpdateDeps = SteamLibraryStateDeps &
  SteamLibrariesDeps &
  BottleSettingsDeps &
  AnonymousClientSlice &
  SteamProbeDeps &
  RustInvokeDeps

type PicsOutcome = 'ok' | 'timeout' | 'failed'

/** One app of a pass. `fields` is null only for a bridge app whose bottle holds it and whose ACF did not read. */
interface Candidate {
  appId: string
  kind: SteamUpdateKind
  fields: AcfUpdateFields | null
}

type PicsBuilds = Map<string, unknown>

/** The state Rust holds for `appId`, read from the mirror it answers into (D-31: the badge's pull reads this). */
export function getLastKnownSteamUpdateState(
  deps: SteamLibraryStateDeps,
  appId: string
): SteamUpdateState | undefined {
  return deps.steamSession.libraryState.library.updateState(appId)
}

/**
 * Forgets the owner's state for `appId`, awaited so the mirror no longer holds it when this resolves. A failure is
 * logged by kind and swallowed: the callers invalidate after the work is done (a committed update, a game found already
 * current), and a state left stale only costs one more detection pass.
 */
export async function invalidateSteamUpdateState(
  deps: SteamLibraryStateDeps & RustInvokeDeps,
  appId: string
): Promise<void> {
  try {
    await steamlibUpdateInvalidate(deps, appId)
  } catch (err) {
    logWarning(
      `Steam: could not clear the update state for appId ${appId} (${err instanceof Error ? err.name : typeof err})`,
      LogPrefix.Steam
    )
  }
}

/** Attaches a computed estimate to the owner's state for `appId`; a failure is logged by kind and swallowed (the estimate is still returned to the caller). */
export async function recordSteamUpdateEstimate(
  deps: SteamLibraryStateDeps & RustInvokeDeps,
  appId: string,
  estimate: SteamUpdateEstimate
): Promise<void> {
  try {
    await steamlibUpdateSetEstimate(deps, appId, estimate)
  } catch (err) {
    logWarning(
      `Steam: could not record the update estimate for appId ${appId} (${err instanceof Error ? err.name : typeof err})`,
      LogPrefix.Steam
    )
  }
}

async function classify(
  deps: SteamUpdateDeps,
  appId: string
): Promise<Candidate | null> {
  const bridgeBottle = findBridgeInstallBottle(deps.paths, appId)
  if (bridgeBottle !== null) {
    const fields = await readAcfUpdateFieldsFromDir(
      deps,
      getBottleSteamappsDir(deps.paths, bridgeBottle),
      appId
    )
    // Present at findBridgeInstallBottle time but unreadable now: still a candidate, observed with no ACF fields
    // (`candidate: null`), and the owner reports it unknown/acf-unreadable. PICS is never asked about it.
    return { appId, kind: 'bridge', fields: fields ?? null }
  }
  // A native read that answers nothing means no Steam-registered install was found: not a candidate.
  const fields = await readAcfUpdateState(deps, appId, 'native')
  return fields ? { appId, kind: 'registered', fields } : null
}

/** The observation the owner decodes for one candidate, before its PICS outcome is known. */
function observationOf(
  c: Candidate,
  pass: { now: number; steamNotRunning: boolean; force: boolean }
): SteamUpdateObservation {
  return {
    appId: c.appId,
    kind: c.kind,
    candidate: c.fields && {
      steamappsDir: c.fields.steamappsDir,
      buildid: c.fields.buildid,
      targetBuildId: c.fields.targetBuildId,
      stateFlags: c.fields.stateFlags,
      bytesToDownload: c.fields.bytesToDownload,
      bytesDownloaded: c.fields.bytesDownloaded,
      scheduledAutoUpdate: c.fields.scheduledAutoUpdate,
      betaKey: c.fields.betaKey
    },
    pics: { outcome: 'notAsked' },
    steamNotRunning: pass.steamNotRunning,
    force: pass.force,
    nowMs: pass.now
  }
}

export async function detectSteamUpdates(
  deps: SteamUpdateDeps,
  opts: { appIds?: string[]; force?: boolean; timeoutMs?: number } = {}
): Promise<SteamUpdateState[]> {
  const results: SteamUpdateState[] = []
  let outcome: PicsOutcome | 'skipped' = 'skipped'
  try {
    const wanted = opts.appIds ? new Set(opts.appIds) : undefined
    const candidates: Candidate[] = []
    for (const [appId, info] of deps.steamSession.libraryState.library) {
      if (!info.is_installed || (wanted && !wanted.has(appId))) continue
      const c = await classify(deps, appId)
      if (c) candidates.push(c)
    }

    const now = Date.now()
    const steamPids = candidates.some((c) => c.kind === 'registered')
      ? await listSteamClientPids(deps)
      : undefined
    const steamNotRunning = Array.isArray(steamPids) && steamPids.length === 0
    const pass = { now, steamNotRunning, force: opts.force === true }

    // The owner holds the cache, so it says which candidates the one batched PICS call has to name. An app with no
    // ACF fields is never asked about (the owner's answer would be false), and `asks` stays aligned with `candidates`.
    const asks = await Promise.all(
      candidates.map(async (c) =>
        c.fields === null
          ? false
          : steamlibUpdateNeedsPics(deps, observationOf(c, pass))
      )
    )
    const needPics = candidates.filter((_c, i) => asks[i] === true)

    const builds: PicsBuilds = new Map()
    let picsErr: PicsOutcome = 'ok'
    if (needPics.length > 0) {
      const ids = needPics.map((c) => Number(c.appId))
      try {
        // One bound over connect AND read: the anonymous connect used to sit outside the timeout.
        const inner = (async () => {
          const client = await deps.anonymousClient.get('update-check')
          if (!client) return null
          return client.getProductInfo(ids, [], true)
        })()
        inner.catch(() => undefined) // a late rejection after the timeout must not be unhandled
        const res = await withTimeout(
          inner,
          opts.timeoutMs ?? STEAM_UPDATE_REFRESH_TIMEOUT_MS,
          'detectSteamUpdates PICS read'
        )
        if (!res) {
          picsErr = 'failed'
        } else {
          for (const c of needPics) {
            const appinfo = res.apps?.[Number(c.appId)]?.appinfo as
              | { depots?: { branches?: unknown } }
              | undefined
            builds.set(c.appId, appinfo?.depots?.branches)
          }
        }
      } catch (err) {
        picsErr = isTimeoutError(err) ? 'timeout' : 'failed'
      }
      outcome = picsErr
    }

    // One observation per app, awaited in turn: an app's decision starts from what its own last observation left.
    for (const c of candidates) {
      const base = observationOf(c, pass)
      let pics: SteamUpdateObservation['pics'] = { outcome: 'notAsked' }
      if (needPics.includes(c)) {
        if (picsErr === 'ok') {
          pics = { outcome: 'answer', branches: builds.get(c.appId) }
        } else {
          pics = { outcome: picsErr }
        }
      }
      const next = await steamlibUpdateObserve(deps, { ...base, pics })
      if (next) results.push(next)
    }
  } catch {
    outcome = outcome === 'skipped' ? 'failed' : outcome
  }

  logInfo(
    `Steam: update check apps=${results.length} stale=${results.filter((r) => r.state === 'stale').length} unknown=${results.filter((r) => r.state === 'unknown').length} pics=${outcome === 'skipped' ? 'ok' : outcome}`,
    LogPrefix.Steam
  )
  return results
}
