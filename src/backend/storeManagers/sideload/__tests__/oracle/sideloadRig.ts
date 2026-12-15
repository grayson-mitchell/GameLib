/**
 * The rig the sideload oracles run over (92.2-12, D-13): the real `SideloadLibraryManager` and `SideloadGame` over the nile
 * oracle's scripted transport and fake HOME profile (`harness.ts`, `scriptedRunner.ts`). Nothing is mocked as a module: the
 * spies record and pass through.
 *
 * Two entry points:
 *   - `withSideloadCaseRig` (library and uninstall): the real stores rooted in the profile, other stores' games supplied as
 *     plain lists (what `collectKnownInstalls` reads), every Rust channel the entry reaches scripted by the case, and the
 *     frontend frames, notifications and `backend/logger` lines recorded;
 *   - `sideloadSeed` (launch and hooks): the `seed` callback of `withNileLaunchRig` that puts one sideloaded game in the real
 *     library store and the real manager in `deps.libraryManagers.sideload`.
 *
 * A reply a case scripts for Rust (the safety verdict, the shortcut calls) is typed in the case and labelled synthetic (D-05).
 */
import { existsSync, mkdirSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import * as i18nextModule from 'i18next'
import * as logger from 'backend/logger'
import SideloadLibraryManager from 'backend/storeManagers/sideload/library'
import type { ManagerDeps } from 'backend/services/types'
import type { GameInfo, InstallPlatform, Runner } from 'common/types'
import type { SideloadGameInfo } from 'common/types/sideload'
import type { NileOracleProfile } from 'backend/testUtils/nileOracle/harness'
import {
  createNileCaseRig,
  type NileCaseRig,
  type NileCaseRigOptions
} from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  englishTranslator,
  type SeedContext
} from 'backend/testUtils/nileOracle/launchRig'

type Json = Record<string, unknown>

/** What a sideloaded game is, as a case states it. */
export interface SideloadSpec {
  appName?: string
  title?: string
  /** The `install.platform` the entry carries (`Windows`, `linux`, `Mac`, `Browser`). */
  platform?: string
  /** The executable's path relative to the profile's home; the file is written unless `noFile`. */
  executable?: string
  /** An absolute executable path (kept as given, never written). */
  absoluteExecutable?: string
  /** Leave the executable file out of the profile. */
  noFile?: boolean
  /** The mode the executable file is written with (default 0o644: not executable). */
  mode?: number
  browserUrl?: string
  /** The entry is stored with `is_installed: false`. */
  notInstalled?: boolean
}

export const SIDELOAD_APP = 'sideload-oracle-0001'

/** The library entry a spec stands for, and the executable's absolute path (undefined for a browser game). */
export function sideloadEntry(
  profile: NileOracleProfile,
  spec: SideloadSpec = {}
): { entry: SideloadGameInfo; executable: string | undefined } {
  const executable =
    spec.absoluteExecutable ??
    (spec.platform === 'Browser'
      ? undefined
      : join(profile.home, spec.executable ?? 'Games/Oracle Game/game.exe'))
  const entry: SideloadGameInfo = {
    runner: 'sideload',
    app_name: spec.appName ?? SIDELOAD_APP,
    title: spec.title ?? 'Oracle Sideload',
    install: {
      executable,
      platform: (spec.platform ?? 'Windows') as InstallPlatform,
      is_dlc: false
    },
    folder_name: executable === undefined ? undefined : dirname(executable),
    art_cover: 'https://example.invalid/cover.png',
    art_square: 'https://example.invalid/square.png',
    is_installed: !spec.notInstalled,
    canRunOffline: !spec.browserUrl,
    ...(spec.browserUrl ? { browserUrl: spec.browserUrl } : {})
  }
  return { entry, executable }
}

/** Writes the executable of `spec` into the profile (a plain file, mode `spec.mode`). */
export function writeSideloadExecutable(
  executable: string,
  spec: SideloadSpec
): void {
  if (spec.noFile || existsSync(executable)) return
  // A macOS app bundle is a folder.
  if (executable.endsWith('.app')) {
    mkdirSync(executable, { recursive: true, mode: 0o755 })
    return
  }
  mkdirSync(dirname(executable), { recursive: true })
  writeFileSync(executable, '#!/bin/sh\n', { mode: spec.mode ?? 0o644 })
}

/**
 * The `seed` callback of `withNileLaunchRig` for runner sideload: the entry in the real library store, its executable on
 * disk, and `SideloadLibraryManager` in `deps.libraryManagers`. Returns the executable's folder (the rig's `installPath`).
 */
export function sideloadSeed(
  spec: SideloadSpec = {}
): (context: SeedContext) => string {
  return ({ profile, rig, appName, game }) => {
    const { entry, executable } = sideloadEntry(profile, {
      ...spec,
      appName,
      title: game.title ?? spec.title
    })
    if (game.installed === false) entry.is_installed = false
    if (executable !== undefined) writeSideloadExecutable(executable, spec)
    rig.deps.stores.sideload.libraryStore.set('games', [entry])
    ;(rig.deps.libraryManagers as unknown as Record<string, unknown>).sideload =
      new SideloadLibraryManager(rig.deps)
    return executable === undefined ? profile.home : dirname(executable)
  }
}

/** One installed game of another store, as `collectKnownInstalls` reads it. */
export interface OtherStoreGame {
  runner: Exclude<Runner, 'sideload'>
  appName: string
  installPath: string
  title?: string
}

export interface SideloadRigOptions extends NileCaseRigOptions {
  /** Games of other stores the known-installs census reads. */
  others?: readonly OtherStoreGame[]
  /** A store whose `getListOfGames` throws (the census then answers null). */
  throwingStore?: Exclude<Runner, 'sideload'>
  /** The entries the sideload store holds before the case. */
  library?: readonly SideloadGameInfo[]
}

export interface SideloadCaseRig {
  readonly caseRig: NileCaseRig
  readonly deps: ManagerDeps
  readonly manager: SideloadLibraryManager
  /** Every notification shown. */
  readonly notified: Json[]
  /** Every `backend/logger` line (`level`, `prefix`, `text`). */
  readonly logs: Json[]
  /** The sideload library store's `games` now. */
  library(): SideloadGameInfo[]
  /** Everything observed, path-normalised, ready for a golden's `state`. */
  observed(): Json
  /** Lets fire-and-forget work settle. */
  settle(): Promise<void>
  restore(): void
}

const withoutFrames = (text: string): string =>
  text
    .split('\n')
    .filter((line) => !/^\s+at /.test(line))
    .join('\n')

/** The real sideload manager over the scripted transport, in `profile`; call `restore` when the case is done. */
export async function createSideloadCaseRig(
  profile: NileOracleProfile,
  options: SideloadRigOptions = {}
): Promise<SideloadCaseRig> {
  const caseRig = createNileCaseRig(profile, [], options)
  const { deps } = caseRig
  const spies: jest.SpyInstance[] = []
  const notified: Json[] = []
  const logs: Json[] = []
  Object.assign(deps, {
    notifications: {
      show: (props: unknown) => {
        notified.push({ ...(props as Json) })
        return undefined
      }
    }
  })
  const levels = {
    logDebug: 'debug',
    logInfo: 'info',
    logWarning: 'warning',
    logError: 'error'
  } as const
  for (const [fn, level] of Object.entries(levels)) {
    const spy = jest.spyOn(
      logger as unknown as Record<string, (...a: unknown[]) => unknown>,
      fn
    ) as unknown as jest.SpyInstance
    spy.mockImplementation(((message: unknown, second?: unknown) => {
      logs.push({
        level,
        prefix: typeof second === 'string' ? second : null,
        text: withoutFrames(
          Array.isArray(message) ? message.join(' ') : String(message)
        )
      })
    }) as never)
    spies.push(spy)
  }
  // The English text a player reads, not the key the jest mock would answer.
  const english = await englishTranslator()
  for (const target of [i18nextModule, i18nextModule.default]) {
    spies.push(
      jest
        .spyOn(target as unknown as { t: (...args: unknown[]) => unknown }, 't')
        .mockImplementation((...args: unknown[]) =>
          english.t(...args)
        ) as unknown as jest.SpyInstance
    )
  }
  if (options.library) {
    deps.stores.sideload.libraryStore.set('games', [...options.library])
  }
  const manager = new SideloadLibraryManager(deps)
  const library = deps.libraryManagers as unknown as Record<string, unknown>
  library.sideload = manager
  const byRunner = new Map<string, OtherStoreGame[]>()
  for (const other of options.others ?? []) {
    byRunner.set(other.runner, [...(byRunner.get(other.runner) ?? []), other])
  }
  const others = ['gog', 'legendary', 'nile', 'steam'] as const
  for (const runner of others) {
    const games = byRunner.get(runner) ?? []
    library[runner] = {
      getListOfGames: (): GameInfo[] => {
        if (options.throwingStore === runner) {
          throw new Error('synthetic: the store list could not be read')
        }
        return games.map(
          (g) =>
            ({
              app_name: g.appName,
              title: g.title ?? g.appName,
              runner,
              is_installed: true,
              install: { install_path: g.installPath }
            }) as unknown as GameInfo
        )
      },
      getGame: (id: string) => ({
        getGameInfo: () => ({
          app_name: id,
          title: games.find((g) => g.appName === id)?.title ?? id,
          runner
        })
      })
    }
  }
  return {
    caseRig,
    deps,
    manager,
    notified,
    logs,
    library: () => deps.stores.sideload.libraryStore.get('games', []),
    observed: () =>
      profile.normaliseValue(
        JSON.parse(
          JSON.stringify({
            emits: caseRig.emits,
            notified,
            logs
          })
        ) as Json
      ),
    settle: () => new Promise((resolve) => setImmediate(resolve)),
    restore: () => {
      for (const spy of spies.reverse()) spy.mockRestore()
    }
  }
}
