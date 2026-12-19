/**
 * The recorder for the Phase 98.2 uninstall goldens (98.2-08).
 *
 * It drives the REAL `uninstallGameCallback` over the REAL router of each runner (`LegendaryRouterGame`, `GogRouterGame`,
 * `NileRouterGame`, `SideloadRouterGame`, `SteamRouterGame`) with recording fakes injected through the deps, and records
 * `{ input, effects, answer }` per case under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/uninstall/<runner>--<case>.json`. `effects` is every observable
 * call in order: a frontend message, a notification, a Rust request (with the reply it was given), the settings document
 * drop and the game config forget. The Rust port (`gamelib_app::uninstall`) is held to those bytes by
 * `tests/golden_uninstall.rs`. No expected value is typed by hand: `GAMELIB_WRITE_UNINSTALL_GOLDEN=1` writes the goldens
 * from the TypeScript, and the default mode compares against them.
 *
 * Nothing here can delete anything of the user's: each case has its own temporary app folder, the Rust transport is a
 * fake that removes nothing, and every install and prefix path is a name under `/gamelib-golden` that is never touched.
 *
 * A notification's body is its translation key (the backend project's `i18next` mock answers the key).
 *
 * Machine-dependent values are replaced after being checked: the temporary root is `<root>`, the protected roots are
 * `<protectedRoots>` once they equal `protectedRootsFor`, and the Steam poll roots are `<pollRoots:...>` once they equal
 * `pollRootsFor`.
 */
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import type { GameInfo, GameSettings, Runner } from 'common/types'
import type { ManagerDeps } from 'backend/services/types'
import {
  uninstallGameCallback,
  type UninstallerDeps
} from 'backend/utils/uninstaller'
import { collectKnownInstalls } from 'backend/safety/knownInstalls'
import { protectedRootsFor } from 'backend/safety/protectedRoots'
import { LegendaryRouterGame } from 'backend/storeManagers/legendary/router/legendaryRouterGame'
import { GogRouterGame } from 'backend/storeManagers/gog/router/gogRouterGame'
import { NileRouterGame } from 'backend/storeManagers/nile/router/nileRouterGame'
import { SideloadRouterGame } from 'backend/storeManagers/sideload/router/sideloadRouterGame'
import { SteamRouterGame } from 'backend/storeManagers/steam/router/steamRouter'
import { pollRootsFor } from 'backend/storeManagers/steam/pollRust/rustSteamPoll'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import { isStore } from 'common/storeCapabilities'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import {
  createTestManagerDeps,
  createTestManagers
} from 'backend/testUtils/testServices'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'uninstall'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-app',
  'tests',
  'fixtures'
)

export const TITLE = 'Test Game'
export const DEFAULT_PREFIX = '/gamelib-golden/prefixes/default'
export const OWN_PREFIX = '/gamelib-golden/prefixes/own'
const INSTALL_PATH = '/gamelib-golden/games/own'

/** A rejected Rust request. */
export class Reject {
  constructor(readonly message: string) {}
}

/** One scripted reply: a value, a rejection, or a function of the request's arguments. */
export type Reply = unknown

export type AppDataFile = 'settings' | 'log' | 'lastPlayLog' | 'fix'

export interface OtherGame {
  runner: Runner
  appName: string
  title: string
  installPath: string
}

export interface UninstallCase {
  runner: Runner
  /** The case's name; the golden is `<runner>--<name>`. */
  name: string
  appName?: string
  shouldRemovePrefix?: boolean
  shouldRemoveSetting?: boolean
  /** The game's stored settings; `'unreadable'` makes `getSettings` reject. Default: no stored prefix. */
  stored?: Record<string, unknown> | 'unreadable'
  others?: OtherGame[]
  censusUnreadable?: boolean
  /** The app-data files that exist before the uninstall. */
  files?: AppDataFile[]
  /** Per channel, the replies in call order; a channel asked more often than scripted gets the default. */
  replies?: Record<string, Reply[]>
}

export const caseId = (testCase: UninstallCase): string =>
  `${testCase.runner}--${testCase.name}`

interface SafetyArgs {
  targets: { id: string }[]
}

/** A guard reply to `safety_check_removal`: every target gets the one verdict. */
export const checkReply =
  (verdict: 'yes' | 'no' | 'unknown', reason = 'ok', otherKey?: string) =>
  (args: unknown[]) => ({
    overall: verdict,
    items: (args[0] as SafetyArgs).targets.map((target) => ({
      id: target.id,
      verdict,
      reason,
      ...(otherKey !== undefined ? { otherKey } : {}),
      isLink: false,
      absent: false
    }))
  })

/** A guard reply to `safety_remove_tree`. */
export const removeReply =
  (
    outcome: 'removed' | 'refused' | 'failed',
    verdict: 'yes' | 'no' | 'unknown' = 'yes',
    reason = 'ok'
  ) =>
  (args: unknown[]) => ({
    outcome,
    ...checkReply(verdict, reason)(args)
  })

const cleanRun = { stdout: '', stderr: '' }

function defaultReply(channel: string): Reply {
  switch (channel) {
    case 'legendary_uninstall':
    case 'gog_uninstall':
    case 'nile_uninstall':
    case 'sideload_uninstall':
      return cleanRun
    case 'safety_check_removal':
      return checkReply('yes')
    case 'safety_remove_tree':
      return removeReply('removed')
    case 'engine_bottle_remove_per_game':
      return { outcome: 'not-bottle-backed' }
    case 'shortcuts_remove':
    case 'shortcuts_steam_remove':
      return null
    case 'steamlaunch_uninstall':
      return { result: cleanRun }
    case 'steambridge_uninstall':
      return { outcome: 'removed' }
    case 'steampoll_next_notice_seq':
      return 7
    default:
      return new Reject(`unscripted:${channel}`)
  }
}

export interface UninstallGolden {
  input: Record<string, unknown>
  effects: Record<string, unknown>[]
  answer: unknown
}

const RUNNERS: Runner[] = ['legendary', 'gog', 'nile', 'sideload', 'steam']

const ROUTERS = {
  legendary: LegendaryRouterGame,
  gog: GogRouterGame,
  nile: NileRouterGame,
  sideload: SideloadRouterGame,
  steam: SteamRouterGame
}

/** A Steam appId outside the bridge allowlist, so no host reads the Mac-only bridge-authoritative rule. */
const STEAM_APP_ID = '999000111'

const info = (
  runner: Runner,
  appName: string,
  title: string,
  installPath: string
): GameInfo =>
  ({
    runner,
    app_name: appName,
    title,
    art_cover: 'cover',
    art_square: 'square',
    is_installed: true,
    canRunOffline: true,
    install: { install_path: installPath, platform: 'Windows' }
  }) as unknown as GameInfo

/** A deep copy with the temporary root written as `<root>` and `/`-separated. */
function portable<T>(value: T, root: string): T {
  if (typeof value === 'string') {
    return (
      value.includes(root)
        ? value.split(root).join('<root>').split('\\').join('/')
        : value
    ) as T
  }
  if (Array.isArray(value)) {
    return value.map((item: unknown) => portable<unknown>(item, root)) as T
  }
  if (value && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value).map(([key, item]): [string, unknown] => [
        key,
        portable<unknown>(item, root)
      ])
    ) as T
  }
  return value
}

export async function runUninstallCase(
  testCase: UninstallCase
): Promise<UninstallGolden> {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-uninstall-oracle-'))
  try {
    return await record(testCase, root)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
}

async function record(
  testCase: UninstallCase,
  root: string
): Promise<UninstallGolden> {
  const { runner } = testCase
  const isSteam = isStore(runner, 'steam')
  const appName = testCase.appName ?? (isSteam ? STEAM_APP_ID : 'own-app')
  const shouldRemovePrefix = testCase.shouldRemovePrefix ?? false
  const shouldRemoveSetting = testCase.shouldRemoveSetting ?? false
  const stored = testCase.stored ?? {}
  const others = testCase.others ?? []

  const paths = createTestAppPaths(root)
  mkdirSync(paths.gamesConfigPath, { recursive: true })
  mkdirSync(paths.fixesPath, { recursive: true })
  const store = { legendary: 'epic', gog: 'gog', nile: 'amazon' } as Record<
    string,
    string
  >
  const filePaths: Record<AppDataFile, string> = {
    settings: join(paths.gamesConfigPath, `${appName}.json`),
    log: join(paths.gamesConfigPath, `${appName}.log`),
    lastPlayLog: join(paths.gamesConfigPath, `${appName}-lastPlay.log`),
    fix: join(
      paths.fixesPath,
      `${appName}-${isSteam ? 'steam' : (store[runner] ?? 'none')}.json`
    )
  }
  const files = (testCase.files ?? []).map((file) => filePaths[file])
  for (const file of files) writeFileSync(file, '{}')

  const effects: Record<string, unknown>[] = []
  const unexpected: string[] = []
  const queues = new Map(
    Object.entries(testCase.replies ?? {}).map(([channel, replies]) => [
      channel,
      [...replies]
    ])
  )

  const own = info(runner, appName, TITLE, INSTALL_PATH)
  const before = structuredClone(own.install)

  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    const queue = queues.get(channel)
    let reply = queue?.length ? queue.shift() : defaultReply(channel)
    if (typeof reply === 'function') {
      reply = (reply as (a: unknown[]) => unknown)(args)
    }
    const recorded = { rust: channel, args: structuredClone(args) }
    if (reply instanceof Reject) {
      if (reply.message.startsWith('unscripted:')) unexpected.push(channel)
      effects.push({ ...recorded, reject: reply.message })
      return Promise.reject(new Error(reply.message))
    }
    effects.push({ ...recorded, reply })
    // The store's Rust op marks a cleanly removed game not installed; the post-steps after it read the entry so.
    const answer = reply as Record<string, unknown> | null
    if (
      channel === `${runner}_uninstall` &&
      !answer?.error &&
      !answer?.abort &&
      !answer?.refused &&
      !answer?.failed
    ) {
      own.is_installed = false
      own.install = { is_dlc: false } as GameInfo['install']
    }
    return Promise.resolve(reply)
  }) as ManagerDeps['requestRustInvoke']

  const config = createTestGlobalConfig({
    defaultInstallPath: '/gamelib-golden/install-root',
    sharedWinePrefix: '/gamelib-golden/shared-prefix',
    winePrefix: DEFAULT_PREFIX,
    defaultSteamPath: "'/gamelib-golden/steam'",
    wineCrossoverBottle: 'Shared',
    addDesktopShortcuts: false,
    addStartMenuShortcuts: false,
    addSteamShortcuts: false
  })

  // Filled once the router exists; the managers below hand it out.
  const slot: { router?: unknown } = {}
  const libraryManagers = Object.fromEntries(
    Object.entries(createTestManagers().library).map(([name, manager]) => [
      name,
      {
        ...manager,
        getListOfGames: () => {
          if (testCase.censusUnreadable && name === 'gog') {
            throw new Error('unreadable library')
          }
          const listed = others
            .filter((other) => other.runner === name)
            .map((other) =>
              info(other.runner, other.appName, other.title, other.installPath)
            )
          return name === runner
            ? [info(runner, appName, TITLE, INSTALL_PATH), ...listed]
            : listed
        },
        getGame: (wanted: string) => {
          if (name === runner && wanted === appName) return slot.router
          const other = others.find(
            (o) => o.runner === name && o.appName === wanted
          )
          return {
            getGameInfo: () =>
              other
                ? info(
                    other.runner,
                    other.appName,
                    other.title,
                    other.installPath
                  )
                : {}
          }
        }
      }
    ])
  ) as unknown as ManagerDeps['libraryManagers']
  // The census reads the managers in this order; the goldens pin it.
  expect(Object.keys(libraryManagers).sort()).toEqual([...RUNNERS].sort())

  const base = createTestManagerDeps({
    paths,
    config,
    libraryManagers,
    requestRustInvoke,
    sendFrontendMessage: ((name: string, payload: unknown) => {
      effects.push({ frontend: name, payload: structuredClone(payload) })
    }) as ManagerDeps['sendFrontendMessage'],
    notifications: {
      show: ({ title, body }: { title: string; body: string }) => {
        effects.push({ notify: { title, body } })
      }
    } as unknown as ManagerDeps['notifications'],
    gameConfigs: {
      forget: (name: string) => {
        effects.push({ forgetConfig: name })
      }
    } as unknown as ManagerDeps['gameConfigs']
  })
  const deps = {
    ...base,
    storeRoot: {
      userData: paths.appFolder,
      mirrors: {
        peek: () => undefined,
        drop: (path: string) => {
          effects.push({ dropSettingsDoc: path })
          return true
        }
      }
    }
  } as unknown as ManagerDeps & UninstallerDeps

  if (isSteam) {
    steamLibraryTestHandle(deps.steamSession.libraryState).set(appName, {
      runner: 'steam',
      app_name: appName,
      title: TITLE
    } as never)
  }

  const Router = ROUTERS[runner]
  const game = new Router(appName, deps)
  game.getGameInfo = () => own
  game.getSettings = () =>
    stored === 'unreadable'
      ? Promise.reject(new Error('unreadable settings'))
      : Promise.resolve(stored as unknown as GameSettings)
  slot.router = game

  // Read before the run: the lists the guard is asked about.
  const census = collectKnownInstalls(deps)

  let answer: unknown
  try {
    const resolved = await uninstallGameCallback(
      deps,
      undefined,
      appName,
      runner,
      shouldRemovePrefix,
      shouldRemoveSetting
    )
    answer = resolved ?? null
  } catch (error) {
    answer = { rejected: String(error) }
  }
  expect(unexpected).toEqual([])

  tokenise(effects, deps, appName, isSteam)

  const golden: UninstallGolden = {
    input: {
      runner,
      appName,
      shouldRemovePrefix,
      shouldRemoveSetting,
      title: TITLE,
      storedSettings: stored,
      defaultWinePrefix: DEFAULT_PREFIX,
      census,
      titles: Object.fromEntries(
        others.map((o) => [`${o.runner}:${o.appName}`, o.title])
      ),
      gamesConfigDir: paths.gamesConfigPath,
      fixesDir: paths.fixesPath,
      appDataFiles: files,
      game: {
        before: { installPath: before.install_path ?? null },
        after: { installPath: own.install.install_path ?? null }
      }
    },
    effects,
    answer
  }
  return portable(golden, root)
}

/** Replaces the protected roots and the Steam poll roots with tokens, each only after it equals what the TS builds. */
function tokenise(
  effects: Record<string, unknown>[],
  deps: ManagerDeps,
  appName: string,
  isSteam: boolean
): void {
  const protectedRoots = protectedRootsFor(deps)
  // The route's removal facts carry the native roots, the bridge op's observe facts the bridge ones.
  const rootSources = { facts: 'native', observe: 'bridge' } as const
  const walk = (value: unknown, parent: string): void => {
    if (!value || typeof value !== 'object') return
    const record = value as Record<string, unknown>
    for (const [key, item] of Object.entries(record)) {
      if (key === 'protectedRoots') {
        expect(item).toEqual(protectedRoots)
        record[key] = ['<protectedRoots>']
      } else if (key === 'roots') {
        expect(isSteam).toBe(true)
        const source = rootSources[parent as keyof typeof rootSources]
        expect(item).toEqual(pollRootsFor(deps, appName, source))
        record[key] = `<pollRoots:${source}>`
      } else {
        walk(item, key)
      }
    }
  }
  walk(effects, '')
}

/** `GAMELIB_WRITE_UNINSTALL_GOLDEN=1` writes the goldens, anything else compares. */
function uninstallGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_UNINSTALL_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

const options = () => ({ root: FIXTURES_ROOT, mode: uninstallGoldenMode() })

export function writeOrCompareUninstallGolden(
  id: string,
  golden: UninstallGolden
): void {
  writeOrCompareGolden(FAMILY, id, golden, options())
}

export function syncUninstallManifest(
  ids: readonly string[],
  floor: number
): void {
  syncManifest(FAMILY, ids, floor, options())
}

export function assertUninstallManifest(
  ids: readonly string[],
  floor: number
): void {
  assertManifest(FAMILY, ids, floor, options())
}
