/**
 * The world the Phase 90.1 update oracles (golden/update_detect, golden/update_native,
 * golden/update_estimate) drive the real TypeScript update code through. Not a test: nothing here
 * records a golden.
 *
 * - The Steam files are seeded in the fake HOME: `libraryfolders.vdf`, native appmanifests, and
 *   per-game bridge bottles (`cxbottle.conf`, `steam.exe`, the bottle's appmanifest).
 * - The ACF update reads (`steampoll_acf_read_update`, `steampoll_acf_read_update_from_dir`) are Rust
 *   calls in the TS, so they are recorded; their replies come from the seeded files through the same
 *   file-backed double the unit tests use (`fsBackedSteamFiles`).
 * - The library owner's update cache (`steamlib_update_*`) is scripted with the semantics of
 *   `gamelib-steamlib` `updates.rs` (`needs_pics`, `decide`, invalidate, set_estimate), so a reply is
 *   what the real owner would answer. Revs start at 1000, above any mirror seed.
 * - The host probes are answered here and never recorded as spawns: the Steam-process probe
 *   (`pgrep` / `tasklist`) answers the case's scripted pids on every CI host, and the free-space probe
 *   (`df` / `powershell`) answers one fixed disk. Every other runner call is a helper run, recorded.
 */
import { join } from 'path'
import type { SteamUpdateState } from 'backend/storeManagers/steam/mirror/updateTypes'
import type { SteamUpdateObservation } from 'backend/storeManagers/steam/mirror/updateShims'
import { isAcfUpdatePending } from 'backend/storeManagers/steam/library/acfUpdateState'
import { createAnonymousPicsSource } from 'backend/storeManagers/steam/session/anonPics'
import { fsBackedSteamFiles } from 'backend/storeManagers/steam/localFiles/__tests__/fixtures/stubRustSteamFiles'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import {
  createTestSteamLibraryState,
  seedSteamUpdateState
} from 'backend/testUtils/steamLibrarySeed'
import {
  seedFiles,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'
import { depotWorld, type DepotWorld } from './steamInstallCm'

/** The macOS Steam root under the profile, `<HOME>`-relative. */
export const STEAM_ROOT = 'Library/Application Support/Steam'
export const STEAMAPPS = `${STEAM_ROOT}/steamapps`
export const BOTTLES = 'Library/Application Support/CrossOver/Bottles'
/** The bridge helper the InstallApp route spawns, `<HOME>`-relative (seeded when a case needs it). */
export const HELPER = 'GameLib/steam-bridge/gamelib-steam-bridge-helper'

/** The owner's PICS TTL (`STEAM_UPDATE_PICS_TTL_MS`, updates.rs). */
const TTL_MS = 600_000

export const abs = (p: SteamInstallOracleProfile, rel: string): string =>
  join(p.home, ...rel.split('/'))

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

/** `libraryfolders.vdf` registering the profile's Steam root as the one library. */
export function libraryFoldersVdf(): string {
  return [
    '"libraryfolders"',
    '{',
    '\t"0"',
    '\t{',
    `\t\t"path"\t\t"<HOME>/${STEAM_ROOT}"`,
    '\t\t"label"\t\t""',
    '\t\t"contentid"\t\t"1000"',
    '\t\t"totalsize"\t\t"0"',
    '\t\t"apps"',
    '\t\t{',
    '\t\t}',
    '\t}',
    '}',
    ''
  ].join('\n')
}

export interface AcfSpec {
  appId: string
  buildid: string
  stateFlags?: number
  targetBuildId?: string
  bytesToDownload?: number
  bytesDownloaded?: number
  scheduledAutoUpdate?: number
  betaKey?: string
  installdir?: string
  depots?: Array<{ id: string; manifest: string; size: string }>
}

/** An appmanifest in the shape Steam writes it. */
export function acfText(a: AcfSpec): string {
  const lines = [
    '"AppState"',
    '{',
    `\t"appid"\t\t"${a.appId}"`,
    '\t"name"\t\t"Oracle Game"',
    `\t"StateFlags"\t\t"${a.stateFlags ?? 4}"`,
    `\t"installdir"\t\t"${a.installdir ?? 'Oracle Game'}"`,
    `\t"buildid"\t\t"${a.buildid}"`
  ]
  if (a.targetBuildId !== undefined) {
    lines.push(`\t"TargetBuildID"\t\t"${a.targetBuildId}"`)
  }
  lines.push(
    `\t"BytesToDownload"\t\t"${a.bytesToDownload ?? 0}"`,
    `\t"BytesDownloaded"\t\t"${a.bytesDownloaded ?? 0}"`,
    `\t"ScheduledAutoUpdate"\t\t"${a.scheduledAutoUpdate ?? 0}"`,
    '\t"InstalledDepots"',
    '\t{'
  )
  for (const d of a.depots ?? []) {
    lines.push(
      `\t\t"${d.id}"`,
      '\t\t{',
      `\t\t\t"manifest"\t\t"${d.manifest}"`,
      `\t\t\t"size"\t\t"${d.size}"`,
      '\t\t}'
    )
  }
  lines.push('\t}')
  if (a.betaKey !== undefined) {
    lines.push(
      '\t"UserConfig"',
      '\t{',
      `\t\t"BetaKey"\t\t"${a.betaKey}"`,
      '\t}'
    )
  }
  lines.push('}', '')
  return lines.join('\n')
}

/** A native install: its appmanifest in the profile's one Steam library. */
export const nativeAcf = (a: AcfSpec): Record<string, string> => ({
  [`${STEAMAPPS}/appmanifest_${a.appId}.acf`]: acfText(a)
})

/** The per-game bridge bottle's steamapps dir, `<HOME>`-relative. */
export const bridgeSteamapps = (appId: string): string =>
  `${BOTTLES}/GameLibSteamBridge-${appId}/drive_c/Program Files (x86)/Steam/steamapps`

/** A ready per-game bridge bottle (`GameLibSteamBridge-<appId>`) holding the app's appmanifest. */
export function bridgeInstall(a: AcfSpec): Record<string, string> {
  const bottle = `${BOTTLES}/GameLibSteamBridge-${a.appId}`
  return {
    [`${bottle}/cxbottle.conf`]: '[Bottle]\n"Template" = "win10_64"\n',
    [`${bottle}/drive_c/Program Files (x86)/Steam/steam.exe`]: 'MZ',
    [`${bridgeSteamapps(a.appId)}/appmanifest_${a.appId}.acf`]: acfText(a)
  }
}

/** A library entry for an installed (or not) app, a valid `steamGameInfoSchema`. */
export function libraryEntry(
  appId: string,
  install: Record<string, unknown> = {},
  isInstalled = true
): Record<string, unknown> {
  return {
    app_name: appId,
    art_cover: `https://oracle.invalid/${appId}/header.jpg`,
    art_square: '',
    install,
    is_installed: isInstalled,
    title: `Oracle Game ${appId}`,
    canRunOffline: true,
    runner: 'steam'
  }
}

/** The `steamcm_anon_product_info` reply carrying `depots.branches` per app. */
export function picsBranches(
  apps: Record<string, Record<string, unknown>>
): Record<string, unknown> {
  return {
    ok: true,
    result: {
      apps: Object.fromEntries(
        Object.entries(apps).map(([id, branches]) => [
          id,
          { appinfo: { depots: { branches } } }
        ])
      ),
      packages: {},
      unknownApps: [],
      unknownPackages: []
    }
  }
}

// ---------------------------------------------------------------------------------------------
// The scripted library owner (steamlib_update_*), with the semantics of updates.rs
// ---------------------------------------------------------------------------------------------

/** What the owner held for an app before the case: the state and when PICS last answered. */
export interface OwnerPrior {
  state: SteamUpdateState
  picsAt?: number
}

const branchOf = (c: SteamUpdateObservation['candidate']): string =>
  c.betaKey ? c.betaKey : 'public'

/** The ACF fields as `isAcfUpdatePending` reads them. */
const pendingOf = (c: SteamUpdateObservation['candidate']): boolean =>
  isAcfUpdatePending({
    steamappsDir: c.steamappsDir,
    buildid: c.buildid,
    ...(c.targetBuildId ? { targetBuildId: c.targetBuildId } : {}),
    stateFlags: c.stateFlags,
    bytesToDownload: c.bytesToDownload,
    bytesDownloaded: c.bytesDownloaded,
    scheduledAutoUpdate: c.scheduledAutoUpdate
  })

const wantsPics = (o: SteamUpdateObservation): boolean =>
  o.kind === 'bridge' || (o.steamNotRunning && !pendingOf(o.candidate))

function reusableTarget(
  prior: SteamUpdateState | undefined,
  at: number | undefined,
  o: SteamUpdateObservation,
  branch: string
): string | undefined {
  if (o.force || !wantsPics(o) || !prior || at === undefined) return undefined
  const target = prior.targetBuild
  if (!target) return undefined
  return prior.branch === branch &&
    prior.kind === o.kind &&
    o.nowMs - at < TTL_MS
    ? target
    : undefined
}

function isGated(v: unknown): boolean {
  if (v === undefined || v === null || v === false) return false
  if (typeof v === 'number') return v !== 0
  if (typeof v === 'string') return !(v === '' || v === '0')
  return true
}

function resolveBuild(branches: unknown, branch: string): string | undefined {
  if (!branches || typeof branches !== 'object') return undefined
  const entry = (branches as Record<string, unknown>)[branch]
  if (!entry || typeof entry !== 'object' || Array.isArray(entry)) {
    return undefined
  }
  const e = entry as Record<string, unknown>
  if (isGated(e.pwdrequired)) return undefined
  const raw = e.buildid
  const text =
    typeof raw === 'string'
      ? raw
      : typeof raw === 'number' && Number.isInteger(raw)
        ? String(raw)
        : undefined
  if (text === undefined || !/^\d{1,20}$/.test(text) || text === '0') {
    return undefined
  }
  return text
}

/** Drops the undefined keys, so the reply passes the strict mirror schema. */
function compact(s: SteamUpdateState): SteamUpdateState {
  return JSON.parse(JSON.stringify(s)) as SteamUpdateState
}

/** `updates.rs` `decide`: the state and the PICS time to record (undefined leaves it). */
function decide(
  prior: SteamUpdateState | undefined,
  priorAt: number | undefined,
  o: SteamUpdateObservation
): { state: SteamUpdateState; picsAt: number | undefined } {
  const c = o.candidate
  const branch = branchOf(c)
  const now = o.nowMs
  const base: SteamUpdateState = {
    appId: o.appId,
    kind: o.kind,
    state: 'unknown',
    installedBuild: c.buildid,
    branch,
    checkedAt: now
  }
  let picsAt: number | undefined
  let next: SteamUpdateState
  if (o.kind === 'registered' && pendingOf(c)) {
    const t = c.targetBuildId
    next = {
      ...base,
      state: 'stale',
      ...(t && t !== '0' ? { targetBuild: t } : {}),
      pending: {
        bytesToDownload: c.bytesToDownload,
        bytesDownloaded: c.bytesDownloaded,
        scheduledAutoUpdate: c.scheduledAutoUpdate
      }
    }
  } else {
    const known = reusableTarget(prior, priorAt, o, branch)
    const wasQueried = wantsPics(o) && known === undefined
    let target = known
    let fail: SteamUpdateState['reason']
    if (known !== undefined) {
      picsAt = priorAt
    } else if (wasQueried) {
      if (o.pics.outcome === 'answer') {
        target = resolveBuild(o.pics.branches, branch)
        if (target === undefined) fail = 'branch-unresolved'
        else picsAt = now
      } else if (o.pics.outcome === 'timeout') {
        fail = 'pics-timeout'
      } else {
        fail = 'pics-failed'
      }
    }
    const picsFailed = fail === 'pics-timeout' || fail === 'pics-failed'
    if (target !== undefined) {
      next = {
        ...base,
        state: target !== c.buildid ? 'stale' : 'current',
        targetBuild: target
      }
    } else if (o.kind === 'registered' && prior && picsFailed) {
      if (prior.installedBuild === c.buildid) {
        next = { ...prior, reason: fail, checkedAt: now }
      } else if (prior.targetBuild === c.buildid) {
        next = {
          ...base,
          state: 'current',
          ...(prior.targetBuild ? { targetBuild: prior.targetBuild } : {})
        }
      } else {
        const { pending: _dropped, ...rest } = prior
        next = {
          ...rest,
          installedBuild: c.buildid,
          reason: fail,
          checkedAt: now
        }
      }
    } else if (o.kind === 'registered') {
      next = { ...base, state: 'current' }
    } else if (picsFailed) {
      next = prior
        ? { ...prior, reason: fail, checkedAt: now }
        : { ...base, state: 'unknown', reason: fail }
    } else {
      next = { ...base, state: 'unknown', reason: 'branch-unresolved' }
    }
  }
  const estimate = prior?.estimate
  if (estimate && next.targetBuild === estimate.targetBuild) {
    next = { ...next, estimate }
  }
  return { state: compact(next), picsAt }
}

export interface UpdateOwner {
  /** What the owner holds for each app now. */
  states: Map<string, SteamUpdateState>
  picsAt: Map<string, number>
}

/**
 * Scripts `steamlib_update_needs_pics`, `_observe`, `_invalidate` and `_set_estimate` from `priors`,
 * with the owner's semantics. Every reply that changed something moves the rev.
 */
export function scriptUpdateOwner(
  p: SteamInstallOracleProfile,
  priors: Record<string, OwnerPrior> = {}
): UpdateOwner {
  let rev = 1000
  const states = new Map<string, SteamUpdateState>()
  const picsAt = new Map<string, number>()
  for (const [id, prior] of Object.entries(priors)) {
    states.set(id, compact(prior.state))
    if (prior.picsAt !== undefined) picsAt.set(id, prior.picsAt)
  }
  const reply = (appId: string) => ({
    rev,
    appId,
    state: states.get(appId) ?? null
  })
  p.scriptRust('steamlib_update_needs_pics', (args: unknown[]) => {
    const o = args[0] as SteamUpdateObservation
    const prior = states.get(o.appId)
    const at = picsAt.get(o.appId)
    return {
      needsPics:
        wantsPics(o) &&
        reusableTarget(prior, at, o, branchOf(o.candidate)) === undefined
    }
  })
  p.scriptRust('steamlib_update_observe', (args: unknown[]) => {
    const o = args[0] as SteamUpdateObservation
    const d = decide(states.get(o.appId), picsAt.get(o.appId), o)
    states.set(o.appId, d.state)
    if (d.picsAt !== undefined) picsAt.set(o.appId, d.picsAt)
    rev++
    return reply(o.appId)
  })
  p.scriptRust('steamlib_update_invalidate', (args: unknown[]) => {
    const { appId } = args[0] as { appId: string }
    const had = states.delete(appId)
    const hadAt = picsAt.delete(appId)
    if (had || hadAt) rev++
    return reply(appId)
  })
  p.scriptRust('steamlib_update_set_estimate', (args: unknown[]) => {
    const { appId, estimate } = args[0] as {
      appId: string
      estimate: SteamUpdateState['estimate']
    }
    const s = states.get(appId)
    if (s) {
      states.set(appId, compact({ ...s, estimate }))
      rev++
    }
    return reply(appId)
  })
  return { states, picsAt }
}

// ---------------------------------------------------------------------------------------------
// The host runner: the probes answered here, every other call a recorded helper run
// ---------------------------------------------------------------------------------------------

/** The free space the disk probe answers, in KiB (`df -P -k`'s Available column). */
const FREE_KIB = 476_490_576
/** The free space `getDiskInfo` reads from the probe, in bytes, on every host. */
export const FREE_BYTES = FREE_KIB * 1024

export interface HostProbes {
  /** The running Steam client pids (`[]` = not running), or `null` for a probe that fails. */
  steamPids: number[] | null
}

const fileName = (file: string): string =>
  file.split(/[\\/]/).pop()?.toLowerCase() ?? ''

/** The `ProcessRunner.run` a case's deps carry. */
export function hostRunner(p: SteamInstallOracleProfile, probes: HostProbes) {
  const result = (stdout: string, code: number) => ({
    stdout,
    stderr: '',
    code,
    truncated: false,
    timedOut: false
  })
  return {
    run: async (
      file: string,
      args: string[],
      o: { timeoutMs?: number } = {}
    ) => {
      const name = fileName(file)
      if (name === 'pgrep') {
        const pids = probes.steamPids
        if (pids === null) return result('', 2)
        return pids.length === 0
          ? result('', 1)
          : result(`${pids.join('\n')}\n`, 0)
      }
      if (name === 'tasklist.exe') {
        const pids = probes.steamPids
        if (pids === null) return result('', 1)
        return result(
          pids.length === 0
            ? 'INFO: No tasks are running which match the specified criteria.\r\n'
            : pids.map((pid) => `"steam.exe","${pid}"`).join('\r\n'),
          0
        )
      }
      if (name === 'df') {
        return result(
          `Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 976490576 500000000 ${FREE_KIB} 52% /\n`,
          0
        )
      }
      if (name === 'powershell') {
        return result(
          JSON.stringify({
            Caption: p.home.slice(0, 2),
            FreeSpace: FREE_BYTES,
            Size: 976490576 * 1024
          }),
          0
        )
      }
      const reply = (await p.runHelper([file, ...args], o.timeoutMs)) as {
        stdout: string
        stderr?: string
        code?: number
      }
      return {
        stdout: reply.stdout,
        stderr: reply.stderr ?? '',
        code: reply.code ?? 0,
        truncated: false,
        timedOut: false
      }
    }
  }
}

// ---------------------------------------------------------------------------------------------
// The update world
// ---------------------------------------------------------------------------------------------

export interface UpdateWorldOpts {
  /** Library entries, in this order (an id alone is an installed entry). */
  library: Array<string | [string, Record<string, unknown>]>
  /** Files seeded beside `libraryfolders.vdf`. */
  files?: Record<string, string>
  /** Settings beyond `defaultSteamPath`. */
  settings?: Record<string, unknown>
  /** The Steam-process probe answer (default: Steam running, pid 4242). */
  steamPids?: number[] | null
  /** What the owner held before the case (also seeded into the mirror). */
  priors?: Record<string, OwnerPrior>
  /** The `steamcm_anon_product_info` reply (a value, or a function of the args). */
  anonPics?: unknown
}

export interface UpdateWorld {
  deps: Record<string, unknown>
  owner: UpdateOwner
  depot: DepotWorld
  libraryState: ReturnType<typeof createTestSteamLibraryState>
  /** The host probe answers; a case may change them between steps. */
  probes: HostProbes
  /** The golden's seed. */
  seed: {
    config: Record<string, unknown>
    library: Record<string, unknown>
    stores: Record<string, unknown>
    files: Record<string, string>
  }
}

/**
 * Seeds the Steam files, the library mirror and the owner, scripts the ACF reads and the anonymous
 * PICS read, and builds the deps the update code reads (a `ManagerDeps` superset).
 */
export function updateWorld(
  p: SteamInstallOracleProfile,
  opts: UpdateWorldOpts
): UpdateWorld {
  const settings = {
    defaultSteamPath: abs(p, STEAM_ROOT),
    ...(opts.settings ?? {})
  }
  const entries: Array<[string, Record<string, unknown>]> = opts.library.map(
    (e) => (typeof e === 'string' ? [e, libraryEntry(e)] : e)
  )
  // Every entry's store metadata is already captured, so `SteamGame.getGameInfo` starts no
  // background metadata fetch (`steamcm_store_enrich`): that fetch is not part of an update op.
  const metadata = Object.fromEntries(
    entries.map(([id]) => [
      id,
      { platformsCaptured: true, is_windows_native: true }
    ])
  )
  const metadataStore = p.stores.steam.steamMetadataStore as unknown as {
    set(key: string, value: unknown): void
  }
  for (const [id, value] of Object.entries(metadata))
    metadataStore.set(id, value)
  // The store writes above are the seed, not a step's file change: the baseline starts after them.
  const files = seedFiles(p, {
    [`${STEAMAPPS}/libraryfolders.vdf`]: libraryFoldersVdf(),
    ...(opts.files ?? {})
  })
  const libraryState = createTestSteamLibraryState(entries as never)
  for (const prior of Object.values(opts.priors ?? {})) {
    seedSteamUpdateState(libraryState, compact(prior.state))
  }
  const owner = scriptUpdateOwner(p, opts.priors)

  const acfReads = fsBackedSteamFiles()
  for (const channel of [
    'steampoll_acf_read_update',
    'steampoll_acf_read_update_from_dir'
  ]) {
    p.scriptRust(channel, (args: unknown[]) =>
      acfReads.requestRustInvoke(channel, args)
    )
  }
  if (opts.anonPics !== undefined) {
    p.scriptRust('steamcm_anon_product_info', opts.anonPics)
  }

  const depot = depotWorld(p)
  const probes: HostProbes = {
    steamPids: opts.steamPids === undefined ? [4242] : opts.steamPids
  }
  const steamSession = {
    ...createTestSteamSession(),
    libraryState,
    gameSession: {
      nativeInstallsInFlight: new Map(),
      loggedEmptyGameInfoMisses: new Set<string>()
    }
  }
  const deps: Record<string, unknown> = {
    requestRustInvoke: p.requestRustInvoke,
    config: { getSettings: () => settings },
    paths: { userHome: p.home, steamBridgeHelperPath: abs(p, HELPER) },
    steamSession,
    anonymousClient: createAnonymousPicsSource({
      requestRustInvoke: p.requestRustInvoke
    }),
    runner: hostRunner(p, probes),
    steamBottle: {
      getSteamBottleSettings: () => ({ wineCrossoverBottle: 'GameLibSteam' }),
      resolveCrossoverWine: () => undefined,
      isBottleReady: () => true,
      isCrossoverInstalled: () => Promise.resolve(true)
    },
    steamLaunchRuntime: {
      drmRunners: { getDrmBridgeRunner: () => undefined }
    },
    steamUser: depot.steamUser,
    steamInstallRuntime: depot.installRuntime,
    openExternal: { openExternal: (url: string) => p.openExternal(url) },
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    appRuntime: { events: p.events },
    stores: p.stores
  }
  return {
    deps,
    owner,
    depot,
    libraryState,
    probes,
    seed: {
      config: settings,
      library: Object.fromEntries(entries),
      stores: {
        steamMetadata: metadata,
        ...(Object.keys(opts.priors ?? {}).length
          ? { steamUpdateOwner: opts.priors }
          : {})
      },
      files
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Bounds driven from the fake clock
// ---------------------------------------------------------------------------------------------

/**
 * Runs `fn` with every `setTimeout` of one of the `bounds` lengths fired on the next macrotask (after
 * every settled reply's microtasks), advancing the clock by its length when it fires, so a hung call
 * times out in the run at the time the bound says. A cleared timer advances nothing. Other timers stay
 * real.
 */
export async function withBounds<T>(
  p: SteamInstallOracleProfile,
  bounds: readonly number[],
  fn: () => Promise<T>
): Promise<T> {
  const real = global.setTimeout
  const driven = new Set(bounds)
  const spy = jest.spyOn(global, 'setTimeout').mockImplementation(((
    cb: (...a: unknown[]) => void,
    ms?: number,
    ...rest: unknown[]
  ) => {
    if (ms === undefined || !driven.has(ms)) return real(cb, ms, ...rest)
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

/** A reply that never settles: the call hangs until a bound fires. */
export const hang = (): Promise<never> => new Promise<never>(() => {})
