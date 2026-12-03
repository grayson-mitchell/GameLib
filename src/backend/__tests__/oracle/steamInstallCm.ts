/**
 * The scripted Steam CM session the Phase 90.1 depot oracles (golden/plan_build, golden/install_job,
 * golden/bridge_job) drive the real TypeScript plan build through. Not a test: nothing here records
 * a golden.
 *
 * The session is the real `createSteamSessionShim` over the harness's scripted `requestRustInvoke`,
 * so a lease is one `steamsvc_session_acquire` (its reply carries the licence list, the 90 shape:
 * there is no `steamcm_licenses` call any more) and a release is one `steamcm_session_release`. The
 * CM reads (`steamcm_product_info`, `steamcm_depot_key`, `steamcm_content_servers`,
 * `steamcm_manifest_request_code`) answer from a `CmSpec`: the apps and packages Steam knows, and
 * per-channel queues of replies the first calls take before the normal answer (a failure, or `HANG`,
 * a reply that never settles). The install runtime is the real one over the same seam, so a depot
 * job's `depot_*` calls and its progress pushes are recorded too.
 *
 * Timers stay real except two the plan build waits on, which `withPlanTimers` drives from the fake
 * clock: the 500 ms retry pause (fired at once, the clock advanced by 500) and, when asked, the PICS
 * bounds (fired at once, the clock advanced by the bound), so a hung CM call times out in the run.
 *
 * Every key is synthetic (`synthKey`), never a real depot key (T-90.1-11). Every job id and summary
 * id the TS draws from `randomUUID` is renamed `<UUID-n>` in order of appearance (`createUuidNamer`).
 */
import { join } from 'path'
import type { DepotTransport } from 'backend/storeManagers/steam/depotRust/jobRegistry'
import type { DownloadSteamDepotsOpts } from 'backend/storeManagers/steam/depot/planModel'
import type {
  DepotRefEntry,
  DepotRefsResult
} from 'backend/storeManagers/steam/depot/plan'
import type { ContentServerHosts } from 'backend/storeManagers/steam/depotRust/jobBuilder'
import type { RawContentServer } from 'backend/storeManagers/steam/session/steamCmTypes'
import {
  createSteamSessionShim,
  type SteamSessionShim
} from 'backend/storeManagers/steam/session/sessionShim'
import {
  createSteamInstallRuntime,
  type SteamInstallRuntime
} from 'backend/storeManagers/steam/steamInstallRuntime'
import {
  STEAM_PICS_BULK_TIMEOUT_MS,
  STEAM_PICS_TIMEOUT_MS
} from 'backend/storeManagers/steam/withTimeout'
import type { SteamInstallOracleProfile } from 'backend/testUtils/steamInstallOracle/harness'

/** A synthetic SteamID64 (the account id is 1). */
export const STEAM_ID64 = '76561197960265729'

/** The steamapps dir under the profile, `<HOME>`-relative. */
export const STEAMAPPS = 'Library/Application Support/Steam/steamapps'

/** The retry pause `withPlanBuildRetry` waits (`PLAN_BUILD_RETRY_DELAY_MS`, not exported by plan.ts). */
const PLAN_BUILD_RETRY_DELAY_MS = 500

/**
 * A synthetic 64-hex depot key: `fa4e` ("fake"), zeros, then the depot id in hex. Never a real key
 * (T-90.1-11); every recorded `key` matches `^fa4e0+[0-9a-f]{1,8}$`.
 */
export const synthKey = (depotId: string | number): string => {
  const tail = Number(depotId).toString(16)
  return `fa4e${'0'.repeat(60 - tail.length)}${tail}`
}

/** A 19-digit synthetic manifest gid (above Number.MAX_SAFE_INTEGER, so a Number would lose it). */
export const gid = (n: number): string => `9${String(n).padStart(18, '0')}`

/** A depot with one public manifest. */
export const depot = (
  manifest: string,
  size: number,
  extra: Record<string, unknown> = {}
): Record<string, unknown> => ({
  manifests: { public: { gid: manifest, size } },
  ...extra
})

/** A reply that never settles: the call hangs until a bound fires. */
export const HANG = 'HANG' as const

/** A CM op failure, as the steamcm envelope carries it. */
export interface CmFailure {
  ok: false
  kind: string
  eresult?: number
}

export type CmReply = CmFailure | { ok: true; result: unknown } | typeof HANG

export const NETWORK: CmFailure = { ok: false, kind: 'network' }
export const eresultFailure = (eresult: number): CmFailure => ({
  ok: false,
  kind: 'eresult',
  eresult
})

/** One app Steam answers for: its appinfo and the raw VDF depot order the steamcm result carries. */
export interface CmApp {
  appinfo: Record<string, unknown>
  depotOrder?: string[]
}

/** What the scripted Steam CM knows and how its first calls fail. JSON-shaped: the golden's seed. */
export interface CmSpec {
  apps: Record<string, CmApp>
  /** packageId -> the apps and depots the package grants. */
  packages: Record<string, { appids: number[]; depotids: number[] }>
  /** The licence list on every granted lease; default one entry per package. `null` = unreadable. */
  licenses?: Array<{ package_id: number }> | null
  servers?: RawContentServer[]
  /** Replies the first `steamsvc_session_acquire` calls take (default: granted). */
  acquireReplies?: unknown[]
  /** Replies the first appinfo reads (`steamcm_product_info` with apps) take. */
  appInfoReplies?: CmReply[]
  /** Replies the first ownership reads (`steamcm_product_info` with packages) take. */
  ownedReplies?: CmReply[]
  /** depotId -> replies its first `steamcm_depot_key` calls take. */
  keyReplies?: Record<string, CmReply[]>
  /** Replies the first `steamcm_content_servers` calls take. */
  serverReplies?: CmReply[]
}

/** Hooks a case uses to act at a recorded point (an abort); never recorded themselves. */
export interface CmHooks {
  onAcquire?(n: number): void
  onAppInfo?(n: number): void
  onDepotKey?(depotId: string, n: number): void
}

const DEFAULT_SERVERS: RawContentServer[] = [
  {
    Host: 'cdn-a.oracle.invalid',
    type: 'CDN',
    https_support: 'mandatory',
    weightedload: '130'
  },
  {
    Host: 'cache-b.oracle.invalid',
    type: 'SteamCache',
    https_support: 'optional',
    weightedload: 200
  }
]

function settle(reply: CmReply): unknown {
  return reply === HANG ? new Promise<never>(() => {}) : reply
}

/**
 * Scripts the lease and CM channels from `spec` on `p`. Lease ids count up from 1 per case; every
 * granted lease carries `spec.licenses`.
 */
export function scriptCm(
  p: SteamInstallOracleProfile,
  spec: CmSpec,
  hooks: CmHooks = {}
): void {
  const licenses =
    spec.licenses === undefined
      ? Object.keys(spec.packages).map((id) => ({ package_id: Number(id) }))
      : spec.licenses
  const acquireQueue = [...(spec.acquireReplies ?? [])]
  const appInfoQueue = [...(spec.appInfoReplies ?? [])]
  const ownedQueue = [...(spec.ownedReplies ?? [])]
  const serverQueue = [...(spec.serverReplies ?? [])]
  const keyQueues = new Map(
    Object.entries(spec.keyReplies ?? {}).map(([id, q]) => [id, [...q]])
  )
  let acquires = 0
  let appInfos = 0
  const keyCalls = new Map<string, number>()

  p.scriptRust('steamsvc_session_acquire', () => {
    acquires++
    hooks.onAcquire?.(acquires)
    if (acquireQueue.length > 0) return acquireQueue.shift()
    return {
      ok: true,
      leaseId: acquires,
      steamId: STEAM_ID64,
      ...(licenses === null ? {} : { licenses })
    }
  })
  p.scriptRust('steamcm_session_release', {})
  p.scriptRust('steamcm_product_info', (args: unknown[]) => {
    const a = args[0] as { apps: number[]; packages: number[] }
    if (a.packages.length > 0) {
      if (ownedQueue.length > 0) return settle(ownedQueue.shift()!)
      const packages: Record<string, unknown> = {}
      const unknownPackages: number[] = []
      for (const id of a.packages) {
        const pkg = spec.packages[String(id)]
        if (pkg) packages[String(id)] = { packageinfo: pkg }
        else unknownPackages.push(id)
      }
      return {
        ok: true,
        result: { apps: {}, packages, unknownApps: [], unknownPackages }
      }
    }
    appInfos++
    hooks.onAppInfo?.(appInfos)
    if (appInfoQueue.length > 0) return settle(appInfoQueue.shift()!)
    const apps: Record<string, unknown> = {}
    const unknownApps: number[] = []
    for (const id of a.apps) {
      const app = spec.apps[String(id)]
      if (app) {
        apps[String(id)] = {
          appinfo: app.appinfo,
          ...(app.depotOrder ? { depotOrder: app.depotOrder } : {})
        }
      } else unknownApps.push(id)
    }
    return {
      ok: true,
      result: { apps, packages: {}, unknownApps, unknownPackages: [] }
    }
  })
  p.scriptRust('steamcm_depot_key', (args: unknown[]) => {
    const { depotId } = args[0] as { depotId: number }
    const id = String(depotId)
    const n = (keyCalls.get(id) ?? 0) + 1
    keyCalls.set(id, n)
    hooks.onDepotKey?.(id, n)
    const queue = keyQueues.get(id)
    if (queue && queue.length > 0) return settle(queue.shift()!)
    return { ok: true, result: { eresult: 1, keyHex: synthKey(id) } }
  })
  p.scriptRust('steamcm_content_servers', () => {
    if (serverQueue.length > 0) return settle(serverQueue.shift()!)
    return { ok: true, result: spec.servers ?? DEFAULT_SERVERS }
  })
  p.scriptRust('steamcm_manifest_request_code', (args: unknown[]) => {
    const { manifestId } = args[0] as { manifestId: string }
    return { ok: true, result: { requestCode: `7${manifestId.slice(-6)}` } }
  })
}

/** The depot transport over the profile: rustInvoke, the renderer push and the bus, all recorded. */
export function depotTransport(p: SteamInstallOracleProfile): DepotTransport {
  return {
    requestRustInvoke: p.requestRustInvoke,
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    appRuntime: { events: p.events }
  } as unknown as DepotTransport
}

export interface DepotWorld {
  steamUser: SteamSessionShim
  installRuntime: SteamInstallRuntime
}

/** A fresh session shim and install runtime over the profile's seam (one per case). */
export function depotWorld(p: SteamInstallOracleProfile): DepotWorld {
  return {
    steamUser: createSteamSessionShim({
      rustInvoke: p.rustDeps,
      stores: p.stores as never
    }),
    installRuntime: createSteamInstallRuntime(depotTransport(p))
  }
}

/** The JSON-shaped options a case records; `depotOptions` builds the real ones from it. */
export interface DepotOptsInput {
  os: string
  language?: string
  branch?: string
  installdir?: string
  /** `delta.oldGidByDepot` as [depotId, gid] pairs, in Map order. */
  oldGidByDepot?: Array<[string, string]>
  installedDepotIds?: string[]
  chosenOptInDlc?: string[]
  sessionReason?: DownloadSteamDepotsOpts['sessionReason']
}

/** The real `DownloadSteamDepotsOpts` for a case: the profile's steamapps dir and Steam root. */
export function depotOptions(
  p: SteamInstallOracleProfile,
  world: DepotWorld,
  input: DepotOptsInput,
  signal?: AbortSignal
): DownloadSteamDepotsOpts {
  const steamRoot = join(p.home, 'Library', 'Application Support', 'Steam')
  return {
    installRuntime: world.installRuntime,
    steamUser: world.steamUser,
    config: {
      getSettings: () => ({ defaultSteamPath: steamRoot })
    } as unknown as DownloadSteamDepotsOpts['config'],
    targetSteamappsDir: join(p.home, ...STEAMAPPS.split('/')),
    installdir: input.installdir ?? 'Oracle Game',
    os: input.os,
    ...(input.language !== undefined ? { language: input.language } : {}),
    ...(input.branch !== undefined ? { branch: input.branch } : {}),
    ...(input.sessionReason !== undefined
      ? { sessionReason: input.sessionReason }
      : {}),
    ...(input.oldGidByDepot
      ? { delta: { oldGidByDepot: new Map(input.oldGidByDepot) } }
      : {}),
    ...(input.installedDepotIds
      ? { installedDepotIds: new Set(input.installedDepotIds) }
      : {}),
    ...(input.chosenOptInDlc
      ? { chosenOptInDlc: new Set(input.chosenOptInDlc) }
      : {}),
    ...(signal ? { signal } : {})
  }
}

/** A depot ref as a golden holds it: the key as hex (always a `synthKey` value). */
export const plainRef = (r: DepotRefEntry): Record<string, unknown> => ({
  ...r,
  key: r.key.toString('hex')
})

/** `buildDepotRefs`'s result as a golden holds it. */
export const plainRefs = (refs: DepotRefsResult): Record<string, unknown> => ({
  ...refs,
  depots: refs.depots.map(plainRef)
})

/** `getContentServerHosts`'s result with its two Maps as [key, value] pairs in Map order. */
export const plainHosts = (h: ContentServerHosts): Record<string, unknown> => ({
  hosts: h.hosts,
  weightedLoads: [...h.weightedLoads.entries()],
  hostMeta: [...h.hostMeta.entries()]
})

/** A thrown error as a golden records it: the constructor name, the message and any `eresult`. */
export function thrown(err: unknown): Record<string, unknown> {
  if (!(err instanceof Error))
    return { threw: typeof err, message: String(err) }
  const eresult = (err as Error & { eresult?: unknown }).eresult
  return {
    threw: err.constructor.name,
    message: err.message,
    ...(typeof eresult === 'number' ? { eresult } : {})
  }
}

/**
 * Renames every UUID in a value `<UUID-n>`, numbered in order of first appearance across the whole
 * case (one namer per case), so the TS's `randomUUID` job ids record stably.
 */
export function createUuidNamer(): <T>(value: T) => T {
  const names = new Map<string, string>()
  const pattern =
    /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g
  return <T>(value: T): T =>
    JSON.parse(
      JSON.stringify(value).replace(pattern, (uuid) => {
        let name = names.get(uuid)
        if (!name) {
          name = `<UUID-${names.size + 1}>`
          names.set(uuid, name)
        }
        return name
      })
    ) as T
}

export interface PlanTimerOptions {
  /** Called when the retry pause starts (before it elapses); an abort here lands during the backoff. */
  onBackoff?(): void
  /** Fire the PICS bounds at once (a hung call then times out), advancing the clock by the bound. */
  fireBounds?: boolean
}

/**
 * Runs `fn` with the retry pause, and optionally the PICS bounds, driven from the fake clock: each
 * fires on the next macrotask (after every settled reply's microtasks) and advances the clock by its
 * own length when it fires. A cleared timer advances nothing. Other timers stay real.
 */
export async function withPlanTimers<T>(
  p: SteamInstallOracleProfile,
  opts: PlanTimerOptions,
  fn: () => Promise<T>
): Promise<T> {
  const real = global.setTimeout
  const bounds = new Set([STEAM_PICS_TIMEOUT_MS, STEAM_PICS_BULK_TIMEOUT_MS])
  const spy = jest.spyOn(global, 'setTimeout').mockImplementation(((
    cb: (...a: unknown[]) => void,
    ms?: number,
    ...rest: unknown[]
  ) => {
    const driven =
      ms === PLAN_BUILD_RETRY_DELAY_MS ||
      (opts.fireBounds === true && ms !== undefined && bounds.has(ms))
    if (!driven) return real(cb, ms, ...rest)
    if (ms === PLAN_BUILD_RETRY_DELAY_MS)
      queueMicrotask(() => opts.onBackoff?.())
    return real(() => {
      p.advance(ms)
      cb(...rest)
    }, 0)
  }) as unknown as typeof setTimeout)
  try {
    return await fn()
  } finally {
    spy.mockRestore()
  }
}
