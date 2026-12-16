/**
 * The shared rig of the nile library and parser oracles (92.2-07, D-13, D-18).
 *
 * A case here is data: a `CaseSeed` (the files, store values and sign-in state the profile starts with), the
 * scripted runner steps, and a `drive` that calls the real TypeScript entry. `recordLibraryCase` applies the
 * seed, runs the entry on a fresh `withNileOracleProfile`, and records a golden whose `input.seed` is the seed
 * exactly as given (paths spelled `<HOME>`), so the Rust replay can build the same profile from the golden alone.
 * A golden also carries what the entry left behind: the store writes in order (`nile_library`,
 * `nile_install_info`, `nileConfigStore`), the store contents at the end, the files the entry wrote or removed under the nile config dir,
 * the frames sent to the renderer, the sign-in probe outcomes and what the probe published, and the general-log lines.
 *
 * No module is mocked. The store writes are recorded by wrapping the store instances' own methods (a call
 * goes through to the real store); the log lines come from the logger's own transport bound to a recorder.
 */
import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync
} from 'fs'
import { dirname, join, relative, sep } from 'path'
import { bindLogTransport, flushLogForwarder } from 'backend/logger'
import type { LogFrame } from 'common/types/sidecarTransport'
import type { AppSettings } from 'common/types'
import { deriveNilePaths } from 'backend/storeManagers/nile/constants'
import type NileLibraryManager from 'backend/storeManagers/nile/library'
import type {
  NileGameInfo,
  NileInstallMetadataInfo,
  NileLibraryEntry,
  NileUserData
} from 'common/types/nile'
import {
  withNileOracleProfile,
  writeOrCompareGolden,
  type NileOracleProfile,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import {
  createNileCaseRig,
  nileGolden,
  settle,
  type NileCaseRig,
  type NileRunnerStep
} from 'backend/testUtils/nileOracle/scriptedRunner'

/** The three owned-or-installed ids the library cases share. */
export const APP_A = 'oracle-app-0001'
export const APP_B = 'oracle-app-0002'
export const APP_C = 'oracle-app-0003'
export const APP_D = 'oracle-app-0004'

export const ORACLE_USER: NileUserData = {
  user_id: 'synthetic-user',
  name: 'Synthetic User'
}

/** Where a seeded game is installed; `<HOME>` becomes the profile's home when the seed is applied. */
export const installPathOf = (name: string): string => `<HOME>/Games/${name}`

/** What a case's profile starts with. String values are written as given, anything else as JSON. */
export interface CaseSeed {
  /** The persisted nile config holds a `userData`, so the flows that check sign-in run nile. */
  signedIn?: boolean
  /** The expiry latch is set before the entry runs. */
  expired?: boolean
  /** Files under the nile config dir (`<appFolder>/nile_config/nile`), keyed by relative path. */
  config?: Record<string, unknown>
  /** Files under the profile's home, keyed by path relative to it. */
  home?: Record<string, unknown>
  /** Files under the OS app-data dir (`<appData>/nile/...` is the pre-GameLib global nile config). */
  appData?: Record<string, unknown>
  /** The nile config dir is removed first (the profile starts with none, as a first boot does). */
  removeConfigDir?: boolean
  /**
   * The manager is warmed over these config files before `config` is written over them: `installed.json` and
   * `library.json` are read, and the in-memory library is written to the `nile_library` store, as the
   * tail of a `refresh()` does. It lets a case start from a library that is loaded while the files have
   * moved on (an install ran, the sync rewrote `library.json`).
   */
  warm?: { config: Record<string, unknown> }
  /** The stored `nile_library` list. */
  libraryStore?: unknown[]
  /** The cached `nile_install_info` entries, by app name. */
  installStore?: Record<string, unknown>
}

/** A library entry as nile's `library.json` holds it (the fields the TypeScript reads, the rest empty). */
/** A scripted step's `match` that writes files into the nile config dir (what nile itself writes while it runs). */
export function runnerWrites(
  profile: NileOracleProfile,
  files: Record<string, unknown>,
  then?: () => void
): () => boolean {
  return () => {
    const root = deriveNilePaths(profile.paths).nileConfigPath
    for (const [rel, value] of Object.entries(files)) {
      writeSeedFile(root, rel, value, profile.home)
    }
    then?.()
    return true
  }
}

export function libraryEntry(
  id: string,
  title: string | undefined,
  details: { background1?: string; background2?: string; logo?: string } = {}
): NileLibraryEntry {
  return {
    id,
    product: {
      id,
      ...(title === undefined ? {} : { title }),
      productDetail: {
        iconUrl: `https://example.invalid/${id}/icon.png`,
        details: {
          backgroundUrl1: details.background1 ?? '',
          backgroundUrl2: details.background2 ?? '',
          developer: 'Synthetic Dev',
          esrbRatins: '',
          gameModes: [],
          genres: ['Synthetic', 'Oracle'],
          keywords: [],
          legacyProductIds: [],
          logoUrl: details.logo ?? '',
          otherDevelopers: [],
          pegiRating: '',
          pgCrownImageUrl: '',
          publisher: 'Synthetic Pub',
          releaseDate: '2020-01-01',
          screenshots: [],
          shortDescription: `A synthetic game ${id}`,
          trailerImageUrl: '',
          uskRating: '',
          videos: [],
          websites: { official: null, steam: null, support: null, gog: null }
        }
      }
    }
  }
}

/** A record of nile's `installed.json`. */
export function installedRecord(
  id: string,
  path: string,
  version: string,
  size?: number
): NileInstallMetadataInfo {
  return { id, version, path, ...(size === undefined ? {} : { size }) }
}

const HOME_TOKEN = '<HOME>'

function expandHome<T>(value: T, home: string): T {
  if (typeof value === 'string') {
    return value.split(HOME_TOKEN).join(home) as T
  }
  if (Array.isArray(value)) {
    return value.map((entry: unknown) => expandHome(entry, home)) as T
  }
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        expandHome(v, home)
      ])
    ) as T
  }
  return value
}

function writeSeedFile(
  root: string,
  rel: string,
  value: unknown,
  home: string
) {
  const target = join(root, ...rel.split('/'))
  mkdirSync(dirname(target), { recursive: true })
  writeFileSync(
    target,
    typeof value === 'string' ? value : JSON.stringify(expandHome(value, home))
  )
}

/** Applies a seed to a profile and its rig, before any store write is recorded. */
export function applySeed(
  profile: NileOracleProfile,
  rig: NileCaseRig,
  seed: CaseSeed
): void {
  const { nileConfigPath } = deriveNilePaths(profile.paths)
  if (seed.removeConfigDir) {
    rmSync(dirname(nileConfigPath), { recursive: true, force: true })
  }
  if (seed.warm) {
    for (const [rel, value] of Object.entries(seed.warm.config)) {
      writeSeedFile(nileConfigPath, rel, value, profile.home)
    }
    rig.manager.refreshInstalled()
    rig.manager.loadGamesInAccount()
    rig.deps.stores.nile.libraryStore.set(
      'library',
      inMemoryLibrary(rig.manager)
    )
  }
  for (const [rel, value] of Object.entries(seed.config ?? {})) {
    writeSeedFile(nileConfigPath, rel, value, profile.home)
  }
  for (const [rel, value] of Object.entries(seed.home ?? {})) {
    writeSeedFile(profile.home, rel, value, profile.home)
  }
  for (const [rel, value] of Object.entries(seed.appData ?? {})) {
    writeSeedFile(profile.paths.appData, rel, value, profile.home)
  }
  const { configStore, libraryStore, installStore } = rig.deps.stores.nile
  if (seed.signedIn) configStore.set('userData', ORACLE_USER)
  if (seed.expired) configStore.set('expired', true)
  if (seed.libraryStore) {
    libraryStore.set(
      'library',
      expandHome(seed.libraryStore, profile.home) as NileGameInfo[]
    )
  }
  for (const [app, value] of Object.entries(seed.installStore ?? {})) {
    installStore.set(app, expandHome(value, profile.home) as never)
  }
}

export interface StoreWrite {
  store: string
  op: 'set' | 'delete'
  key: string
  value?: unknown
}

/** Wraps `set` and `delete` of the nile stores; every call goes through to the real store. */
export function recordStoreWrites(rig: NileCaseRig): StoreWrite[] {
  const writes: StoreWrite[] = []
  const { configStore, libraryStore, installStore } = rig.deps.stores.nile
  const wrap = (target: object, store: string) => {
    const methods = target as {
      set: (key: string, value?: unknown) => unknown
      delete: (key: string) => unknown
    }
    for (const op of ['set', 'delete'] as const) {
      const original = methods[op].bind(target) as (
        key: string,
        value?: unknown
      ) => unknown
      jest.spyOn(methods, op).mockImplementation(((
        key: string,
        value?: unknown
      ) => {
        writes.push(
          op === 'set'
            ? { store, op, key, value: structuredClone(value) }
            : { store, op, key }
        )
        return original(key, value)
      }) as never)
    }
  }
  wrap(libraryStore, 'nile_library')
  wrap(installStore, 'nile_install_info')
  wrap(configStore, 'nileConfigStore')
  return writes
}

/** Every regular file under the nile config dir, `{ "<relative path>": "<text>" }`, paths normalised. */
export function snapshotConfigFiles(
  profile: NileOracleProfile
): Record<string, string> {
  const root = deriveNilePaths(profile.paths).nileConfigPath
  const out: Record<string, string> = {}
  const walk = (dir: string) => {
    if (!existsSync(dir)) return
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else {
        out[relative(root, full).split(sep).join('/')] = profile.normalise(
          readFileSync(full, 'utf-8')
        )
      }
    }
  }
  walk(root)
  return Object.fromEntries(
    Object.entries(out).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
  )
}

/** The files the entry wrote (new or changed, with their text) and the files it removed. */
export function diffFiles(
  before: Record<string, string>,
  after: Record<string, string>
): { filesWritten: Record<string, string>; filesRemoved: string[] } {
  return {
    filesWritten: Object.fromEntries(
      Object.entries(after).filter(([rel, text]) => before[rel] !== text)
    ),
    filesRemoved: Object.keys(before).filter((rel) => !(rel in after))
  }
}

/** The in-memory library map of a manager (`getGameInfo` answers from it), as the list of its entries. */
export function inMemoryLibrary(mgr: NileLibraryManager): NileGameInfo[] {
  return Array.from(
    (mgr as unknown as { library: Map<string, NileGameInfo> }).library.values()
  )
}

/** The in-memory installed map of a manager, as the list of its records. */
export function inMemoryInstalled(
  mgr: NileLibraryManager
): NileInstallMetadataInfo[] {
  return Array.from(
    (
      mgr as unknown as { installedGames: Map<string, NileInstallMetadataInfo> }
    ).installedGames.values()
  )
}

/** An error logged in a line carries its stack, whose frames name this checkout and the Node version: only the message is recorded. */
function withoutStack(message: string): string {
  return message
    .split('\n')
    .filter((line) => !/^\s+at /.test(line))
    .join('\n')
}

/**
 * The general-log lines, read from the logger's own transport bound to a recorder. Call it at the top
 * level of a test file; `take()` returns the lines sent since the last call, as `LEVEL prefix: message`.
 */
export function installLogRecorder(): () => Promise<string[]> {
  const frames: LogFrame[] = []
  beforeAll(() => {
    bindLogTransport({
      send(frame, onWritten) {
        frames.push(frame)
        onWritten()
        return true
      },
      onReady() {
        // Never backed up.
      }
    })
  })
  return async () => {
    await flushLogForwarder()
    return frames
      .splice(0)
      .flatMap((frame) => frame.batch)
      .filter((batch) => batch.target.kind === 'general')
      .flatMap((batch) =>
        batch.entries.flatMap((entry) =>
          'line' in entry
            ? [
                `${entry.line.level} ${entry.line.prefix}: ${withoutStack(entry.line.msg)}`
              ]
            : []
        )
      )
  }
}

/** The helpers `drive` receives besides the rig. */
export interface DriveContext {
  profile: NileOracleProfile
  /** Lets a scripted step's `match` reach the rig that is built after the script. */
  rig: NileCaseRig
}

export interface LibraryCase {
  /** The case id without its platform suffix. */
  name: string
  /** The entry driven, as `Class.method`. */
  entry: string
  input?: Record<string, unknown>
  seed?: CaseSeed
  settings?: Partial<AppSettings>
  /** The scripted replies, in call order; a function of the profile when a path or the platform shows. */
  script?:
    | readonly NileRunnerStep[]
    | ((profile: NileOracleProfile) => readonly NileRunnerStep[])
  /** Reached before the entry runs, after the seed (a case that needs a holder for its steps). */
  prepare?(ctx: DriveContext): void
  drive(ctx: DriveContext): unknown
}

/** The platform each real transcript twin was captured for: the id suffix `--linux`, `--win32`, else darwin. */
export function transcriptFor(base: string, platform: OraclePlatform): string {
  return platform === 'darwin' ? base : `${base}--${platform}`
}

/**
 * Runs one case on one platform and writes or compares its golden `<family>/<caseId>.json`.
 *
 * `caseId` is the full id (`<what>--<platform>` for the library family). The golden is the shared
 * `NileGolden` shape with `input.seed` and the `state` described in the file header.
 */
export async function recordLibraryCase(
  family: string,
  caseId: string,
  c: LibraryCase,
  platform: OraclePlatform,
  takeLog: () => Promise<string[]>
): Promise<void> {
  await withNileOracleProfile(
    async (profile) => {
      const script =
        typeof c.script === 'function' ? c.script(profile) : (c.script ?? [])
      const rig = createNileCaseRig(profile, script, { settings: c.settings })
      const ctx: DriveContext = { profile, rig }
      applySeed(profile, rig, c.seed ?? {})
      c.prepare?.(ctx)
      const writes = recordStoreWrites(rig)
      // Lines logged while seeding are not the entry's.
      await takeLog()
      const filesBefore = snapshotConfigFiles(profile)
      const result = await settle(
        () => new Promise((resolve) => resolve(c.drive(ctx)))
      )
      rig.runner.expectAllConsumed()
      const { libraryStore, installStore, configStore } = rig.deps.stores.nile
      const state = {
        writes,
        stored: {
          nile_library: libraryStore.get('library') ?? null,
          nile_install_info: Object.fromEntries(
            [APP_A, APP_B, APP_C, APP_D].map((app) => [
              app,
              installStore.get(app) ?? null
            ])
          ),
          userData: configStore.get_nodefault('userData') ?? null,
          expired: configStore.get_nodefault('expired') ?? null
        },
        probeOutcomes: rig.deps.signIn.outcomes.get(),
        probePublished:
          (rig.deps.signIn as { pushed?: unknown[] }).pushed ?? [],
        ...diffFiles(filesBefore, snapshotConfigFiles(profile))
      }
      writeOrCompareGolden(
        family,
        caseId,
        nileGolden(
          profile,
          rig,
          {
            family,
            caseId,
            entry: c.entry,
            input: { ...(c.input ?? {}), seed: c.seed ?? {} }
          },
          result,
          { emits: true, state, log: await takeLog() }
        )
      )
    },
    { platform }
  )
}
