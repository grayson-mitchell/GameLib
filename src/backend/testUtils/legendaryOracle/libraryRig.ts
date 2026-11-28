/**
 * The rig the legendary library oracles share (91-08, D-13): a real `LegendaryLibraryManager` over
 * `createTestManagerDeps`, a seeded fake profile, and recorders for everything a case may observe.
 *
 * What it records, as the golden `library` and `library_runner` slices hold it:
 *   - `calls`: each call a case made through `rig.call` with its result, or `threw` with the error text;
 *   - `storeWrites`: every `set` on the library and install stores, `{ store, key, value }`, the value taken
 *     at call time (a later mutation of the same object cannot rewrite it);
 *   - `frontend`: every message sent to the renderer, `{ channel, payload }`;
 *   - `logs`: every `backend/logger` debug, info, warning and error line, `{ level, prefix, text }`;
 *   - `state`: the in-memory `legendaryRuntime.libraryState` after the case (the library entries and
 *     `allGames` sorted by app name because their order follows `readdir`; `installedGames` in its own
 *     insertion order, which is `installed.json` order then the third-party entries).
 * Every string of the record goes through the profile's path normaliser. A number JSON cannot hold is
 * recorded as its name; an `undefined` field is absent, exactly as `JSON.stringify` keeps it.
 *
 * The runner, `requestRustInvoke` and the online monitor are the scripted seams of 91-06 (no module mock).
 * The stores are real, on a store root inside the profile, so no case sees another's cache.
 */
import { spyLogs, type LogLine } from 'backend/__tests__/oracle/oracleCommon'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
import { createTestOnlineMonitor } from 'backend/testUtils/testOnlineMonitor'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import type { ManagerDeps } from 'backend/services/types'
import LegendaryLibraryManager from 'backend/storeManagers/legendary/library'
import {
  withLegendaryOracleProfile,
  type LegendaryOracleProfile,
  type LegendaryOracleProfileOptions
} from './harness'
import {
  createScriptedRunner,
  createScriptedRustInvoke,
  type RunnerScriptStep,
  type ScriptedRunner
} from './scriptedRunner'

/** The rust channel `isEpicServiceOffline` asks. */
const EPIC_OFFLINE_CHANNEL = 'launch_epic_service_offline'

export interface LibraryRigOptions {
  /** Files under the legendary config dir, from `writeOrCheckSeed`'s directory. */
  seedDir?: string
  /** What `launch_epic_service_offline` answers; absent means a call to it is unscripted. */
  epicOffline?: boolean
  /** Whether the online monitor says online (default true). */
  online?: boolean
  /** The legendary runner script; absent means any runner call is unscripted. */
  script?: readonly RunnerScriptStep[]
  /** Runs once the rig exists, before the case (seed a store, say); its store writes are not recorded. */
  setup?: (rig: LibraryRig) => void | Promise<void>
}

interface RecordedCall {
  call: string
  result?: unknown
  threw?: string
}

interface StoreWrite {
  store: 'library' | 'install'
  key: string
  value: unknown
}

interface Sent {
  channel: string
  payload: unknown
}

export interface LibraryRig {
  readonly profile: LegendaryOracleProfile
  readonly deps: ManagerDeps
  readonly manager: LegendaryLibraryManager
  /** Present when `script` was given. */
  readonly runner: ScriptedRunner | undefined
  readonly rustInvocations: ReadonlyArray<[string, unknown[]]>
  /** `init()` under fake timers: the Mac arch sweep it schedules must never fire in a case. */
  boot(): Promise<void>
  /** Runs `fn`, records its result (or its throw) under `label`, and returns the result. */
  call<T>(label: string, fn: () => T | Promise<T>): Promise<T | undefined>
  /** The record of everything observed so far, normalised, ready to be a golden's body. */
  record(extra?: Record<string, unknown>): Record<string, unknown>
}

/** A value as JSON keeps it: a non-finite number is its name, a Map and a Set are their entries. */
function jsonSafe(value: unknown): unknown {
  if (typeof value === 'number' && !Number.isFinite(value)) return String(value)
  if (value instanceof Map) return [...value.entries()].map(jsonSafe)
  if (value instanceof Set) return [...value.values()].map(jsonSafe)
  if (Array.isArray(value)) return value.map(jsonSafe)
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        jsonSafe(v)
      ])
    )
  }
  return value
}

/** A deep copy taken now, JSON safe. */
const snapshot = (value: unknown): unknown => jsonSafe(structuredClone(value))

/** The engine's own JSON parse message differs between Node majors and is not the port's to copy. */
const engineText = (text: string): string =>
  text.replace(/SyntaxError: .*/g, 'SyntaxError: <JSON parse error>')

/**
 * The `library` array a refresh writes follows `allGames`, which follows `readdir`. Its order is not the
 * behaviour under test, so it is recorded sorted by app name (the library state is too).
 */
function orderOfLibrary(store: StoreWrite['store'], value: unknown): unknown {
  if (store !== 'library' || !Array.isArray(value)) return value
  return [...(value as Array<{ app_name?: string }>)].sort((a, b) =>
    String(a.app_name) < String(b.app_name) ? -1 : 1
  )
}

const byKey = (
  [a]: readonly [string, unknown],
  [b]: readonly [string, unknown]
): number => (a < b ? -1 : a > b ? 1 : 0)

export async function withLibraryRig<T>(
  options: LibraryRigOptions,
  fn: (rig: LibraryRig) => Promise<T> | T
): Promise<T> {
  const profileOptions: LegendaryOracleProfileOptions = {
    seedDir: options.seedDir
  }
  return withLegendaryOracleProfile(async (profile) => {
    const frontend: Sent[] = []
    const logs: LogLine[] = []
    const storeWrites: StoreWrite[] = []
    const calls: RecordedCall[] = []
    const stores = createTestStores({}, createTestStoreRoot(profile.userData))
    const scriptedRunner = options.script
      ? createScriptedRunner(options.script, {
          normalise: (text) => profile.normalise(text)
        })
      : undefined
    const rust = createScriptedRustInvoke(
      options.epicOffline === undefined
        ? {}
        : { [EPIC_OFFLINE_CHANNEL]: () => options.epicOffline }
    )
    const deps = createTestManagerDeps({
      paths: profile.paths,
      stores,
      onlineMonitor: createTestOnlineMonitor({
        online: options.online ?? true
      }),
      requestRustInvoke: rust.requestRustInvoke,
      sendFrontendMessage: ((channel: string, payload: unknown) => {
        frontend.push({ channel, payload: snapshot(payload) })
      }) as unknown as ManagerDeps['sendFrontendMessage'],
      ...(scriptedRunner
        ? {
            commandRunner: scriptedRunner.commandRunner,
            aborts: scriptedRunner.aborts
          }
        : {})
    })
    const manager = new LegendaryLibraryManager(deps)
    ;(
      deps as { libraryManagers: ManagerDeps['libraryManagers'] }
    ).libraryManagers = { ...deps.libraryManagers, legendary: manager }

    const spies: jest.SpyInstance[] = []
    const watch = (store: 'library' | 'install') => {
      const target =
        store === 'library'
          ? deps.stores.legendary.libraryStore
          : deps.stores.legendary.installStore
      const original = target.set.bind(target) as (
        key: string,
        value: unknown
      ) => void
      const spy = jest.spyOn(target, 'set') as unknown as jest.SpyInstance
      spy.mockImplementation(((key: string, value: unknown) => {
        storeWrites.push({
          store,
          key,
          value: orderOfLibrary(store, snapshot(value))
        })
        return original(key, value)
      }) as never)
      spies.push(spy)
    }
    watch('library')
    watch('install')
    const restoreLogs = spyLogs(logs, () => 0, [
      'debug',
      'info',
      'warning',
      'error'
    ])

    const rig: LibraryRig = {
      profile,
      deps,
      manager,
      runner: scriptedRunner,
      rustInvocations: rust.invocations,
      async boot() {
        jest.useFakeTimers()
        try {
          await manager.init()
        } finally {
          jest.clearAllTimers()
          jest.useRealTimers()
        }
      },
      async call(label, run) {
        try {
          const result = await run()
          calls.push({ call: label, result: snapshot(result) })
          return result
        } catch (error) {
          calls.push({ call: label, threw: engineText(String(error)) })
          return undefined
        }
      },
      record(extra = {}) {
        const state = deps.legendaryRuntime.libraryState
        const body = {
          calls: [...calls],
          ...(scriptedRunner ? { runnerCalls: [...scriptedRunner.calls] } : {}),
          ...(options.epicOffline === undefined
            ? {}
            : { rustInvocations: rust.invocations.map(([c, a]) => [c, a]) }),
          storeWrites: [...storeWrites],
          frontend: [...frontend],
          logs: logs.map(({ level, prefix, text }) => ({
            level,
            prefix,
            text: engineText(text)
          })),
          state: {
            library: [...state.library.entries()].sort(byKey),
            installedGames: [...state.installedGames.entries()],
            allGames: [...state.allGames].sort()
          },
          ...extra
        }
        return profile.normaliseValue(snapshot(body)) as Record<string, unknown>
      }
    }
    try {
      await options.setup?.(rig)
      // What setup wrote (a seeded cache) is the case's input, not something the code under test did.
      storeWrites.length = 0
      return await fn(rig)
    } finally {
      restoreLogs()
      for (const spy of spies) spy.mockRestore()
    }
  }, profileOptions)
}

// ---------------------------------------------------------------------------------------------
// Seed builders: synthetic files shaped like the real ones (D-03). Nothing here is read from an
// account's legendary config; the titles, developers and ids are made up.
// ---------------------------------------------------------------------------------------------

type Json = Record<string, unknown>

/** The `metadata` part `legendary` caches per title, with a made-up catalog entry. Override any field. */
function metadataInner(
  appName: string,
  title: string,
  override: Json = {}
): Json {
  return {
    ageGatings: {},
    applicationId: appName,
    categories: [{ path: 'games' }, { path: 'applications' }],
    creationDate: '2020-01-01T00:00:00.000Z',
    customAttributes: {},
    description: `${title} is a made-up catalog entry.`,
    developer: 'Oracle Studio',
    developerId: 'oracle-studio',
    endOfSupport: false,
    entitlementName: appName,
    entitlementType: 'EXECUTABLE',
    eulaIds: ['egstore'],
    id: `${appName}-catalog-id`,
    keyImages: [],
    lastModifiedDate: '2020-01-01T00:00:00.000Z',
    namespace: 'oracle-namespace',
    releaseInfo: [
      { appId: appName, id: `${appName}-release-id`, platform: ['Windows'] }
    ],
    status: 'ACTIVE',
    title,
    unsearchable: false,
    ...override
  }
}

/** A whole `metadata/<app>.json`: `{ app_name, app_title, asset_infos, base_urls, metadata }`. */
export function metadataFile(
  appName: string,
  title: string,
  override: Json = {}
): string {
  return `${JSON.stringify(
    {
      app_name: appName,
      app_title: title,
      asset_infos: {},
      base_urls: [],
      metadata: metadataInner(appName, title, override)
    },
    null,
    2
  )}\n`
}

/** A `customAttributes` entry. */
export const attribute = (value: string): Json => ({ type: 'STRING', value })

/** One `installed.json` entry, the fields legendary writes. */
export function installedEntry(
  appName: string,
  title: string,
  override: Json = {}
): Json {
  return {
    app_name: appName,
    base_urls: [],
    can_run_offline: true,
    egl_guid: `${appName}-egl-guid`,
    executable: 'Game.exe',
    install_path: `/Games/Oracle/${appName}`,
    install_size: 123456789,
    install_tags: [],
    is_dlc: false,
    launch_parameters: '',
    needs_verification: false,
    platform: 'Windows',
    prereq_info: null,
    requires_ot: false,
    save_path: null,
    title,
    version: '1.0.0',
    ...override
  }
}

/** An `installed.json` body: the entries keyed by app name, in the order given. */
export const installedFile = (entries: readonly Json[]): string =>
  `${JSON.stringify(
    Object.fromEntries(entries.map((e) => [e.app_name as string, e])),
    null,
    2
  )}\n`
