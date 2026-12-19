/**
 * The recorder for the Reset GameLib goldens (98.2-24).
 *
 * An oracle test drives the REAL TypeScript `resetHeroic` over fakes (the guard's two replies, the store libraries, the
 * renderer push, the settings mirror, the clock and the app state) and records what it did as a golden under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/reset/<case>.json`. The Rust body (`reset_native::reset_with`) replays
 * those files. No expected value is typed by hand: `GAMELIB_WRITE_RESET_GOLDEN=1` writes the goldens from the TypeScript, and
 * the default mode compares against them.
 *
 * Nothing here deletes or writes outside the fixtures folder: the guard is a fake, and every path is the placeholder
 * `{root}`, which the Rust replay rewrites to its temporary directory. Recorded paths use `/` on every host.
 */
import { join } from 'path'
import type { GoldenMode } from 'backend/testUtils/goldenIo'
import type { resetHeroic } from 'backend/utils'
import type { SafetyItem, SafetyRequest } from 'common/types/safety'
import {
  RUST_SAFETY_CHECK_REMOVAL,
  RUST_SAFETY_REMOVE_TREE
} from 'common/types/sidecarTransport'

/** The family folder under the crate's `tests/fixtures/golden`. */
export const RESET_FAMILY = 'reset'

export const RESET_FIXTURES_ROOT = join(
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

/** `GAMELIB_WRITE_RESET_GOLDEN=1` writes the goldens, anything else compares. */
export function resetGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_RESET_GOLDEN === '1' ? 'write' : 'compare'
}

/** How long after the removal the TypeScript restarts. */
const RELAUNCH_MS = 1000

export interface FakeGame {
  app_name: string
  title: string
  /** The install folder; absent for a game that is not installed. */
  install_path?: string
}

/** What one safety call answers: every item `yes`, a scripted list of items, or a call that fails. */
export type GuardScript =
  | 'yes'
  | 'reject'
  | 'malformed'
  | {
      items: Partial<Omit<SafetyItem, 'id'>>[]
      outcome?: 'refused' | 'removed' | 'failed'
    }

export interface ResetCase {
  id: string
  description: string
  /** The global settings the protected roots read. */
  settings: { defaultInstallPath: string; sharedWinePrefix: string }
  /** Each store's library; `unreadable` is a store whose list throws. */
  library: Record<string, FakeGame[] | 'unreadable'>
  check: GuardScript
  /** Only consulted when the check says `yes`. */
  remove?: GuardScript
}

type ReplyRecord = { reply: unknown } | { reject: true }

export interface ResetGolden {
  kind: 'reset'
  description: string
  settings: ResetCase['settings']
  knownInstalls: SafetyRequest['knownInstalls']
  /** The title the census gives each key a refusal may name. */
  titles: Record<string, string>
  check: ReplyRecord
  remove: ReplyRecord | null
  result: {
    calls: { op: 'check' | 'remove'; request: SafetyRequest }[]
    notice: unknown
    settingsDropped: boolean
    relaunch: { delayMs: number; calls: string[] } | null
  }
}

const slashed = (value: string): string => value.replaceAll('\\', '/')

function slashedRequest(request: SafetyRequest): SafetyRequest {
  return {
    ...request,
    targets: request.targets.map((target) => ({
      ...target,
      path: slashed(target.path),
      ...(target.trustRoot === undefined
        ? {}
        : { trustRoot: slashed(target.trustRoot) })
    })),
    knownInstalls:
      request.knownInstalls?.map((known) => ({
        key: known.key,
        path: slashed(known.path)
      })) ?? null,
    protectedRoots: request.protectedRoots.map(slashed)
  }
}

function fold(items: SafetyItem[]): SafetyItem['verdict'] {
  if (items.some((item) => item.verdict === 'no')) return 'no'
  if (items.some((item) => item.verdict === 'unknown')) return 'unknown'
  return 'yes'
}

/** The reply a script stands for, over the targets of the request it answers. */
function replyFor(
  script: GuardScript,
  request: SafetyRequest,
  op: 'check' | 'remove'
): ReplyRecord {
  if (script === 'reject') return { reject: true }
  if (script === 'malformed') return { reply: { not: 'a reply' } }
  const scripted = script === 'yes' ? { items: [] } : script
  const items: SafetyItem[] = request.targets.map((target, index) => ({
    id: target.id,
    verdict: 'yes',
    reason: 'ok',
    isLink: false,
    absent: false,
    ...scripted.items[index]
  }))
  const overall = fold(items)
  if (op === 'check') return { reply: { overall, items } }
  const outcome =
    script !== 'yes' && script.outcome
      ? script.outcome
      : overall === 'yes'
        ? 'removed'
        : 'refused'
  return { reply: { overall, items, outcome } }
}

function paths() {
  const home = '{root}/home'
  const games = `${home}/Games/GameLib`
  const appFolder = '{root}/app'
  return {
    appFolder,
    configPath: `${appFolder}/config.json`,
    gamesConfigPath: `${appFolder}/GamesConfig`,
    userHome: home,
    heroicInstallPath: games,
    defaultWinePrefixDir: `${games}/Prefixes`,
    defaultWinePrefix: `${games}/Prefixes/default`,
    sharedWinePrefix: `${games}/Prefixes/shared`
  }
}

function libraryManagers(library: ResetCase['library']) {
  return Object.fromEntries(
    Object.entries(library).map(([runner, games]) => [
      runner,
      {
        getListOfGames: () => {
          if (games === 'unreadable') throw new Error('unreadable store')
          return games.map((game) => ({
            app_name: game.app_name,
            title: game.title,
            is_installed: game.install_path !== undefined,
            install: { install_path: game.install_path }
          }))
        },
        getGame: (appName: string) => ({
          getGameInfo: () => ({
            title:
              games === 'unreadable'
                ? ''
                : (games.find((game) => game.app_name === appName)?.title ?? '')
          })
        })
      }
    ])
  )
}

type TitleLookup = (key: string) => string | undefined

export interface ResetDriver {
  resetHeroic: typeof resetHeroic
  /** `titleForKnownKey` over the fake libraries. */
  titleFor: (libraryManagers: unknown, key: string) => string | undefined
  /** Runs every due timer after `ms`. */
  advance: (ms: number) => void
}

/** Runs one case through the real `resetHeroic`; the caller has fake timers on. */
export async function runResetCase(
  testCase: ResetCase,
  driver: ResetDriver
): Promise<ResetGolden> {
  const calls: ResetGolden['result']['calls'] = []
  let check: ReplyRecord | undefined
  let remove: ReplyRecord | null = null
  let notice: unknown = null
  let settingsDropped = false
  const appCalls: string[] = []
  const libraries = libraryManagers(testCase.library)

  const requestRustInvoke = (channel: string, args: unknown[]) => {
    if (
      channel !== RUST_SAFETY_CHECK_REMOVAL &&
      channel !== RUST_SAFETY_REMOVE_TREE
    ) {
      throw new Error(`reset oracle: unexpected channel ${channel}`)
    }
    const op = channel === RUST_SAFETY_CHECK_REMOVAL ? 'check' : 'remove'
    const request = args[0] as SafetyRequest
    calls.push({ op, request: slashedRequest(request) })
    const script = op === 'check' ? testCase.check : (testCase.remove ?? 'yes')
    const record = replyFor(script, request, op)
    if (op === 'check') check = record
    else remove = record
    return 'reject' in record
      ? Promise.reject(new Error('fake rustInvoke rejected'))
      : Promise.resolve(record.reply)
  }

  await driver.resetHeroic({
    appState: {
      relaunch: () => appCalls.push('relaunch'),
      quit: () => appCalls.push('quit')
    },
    paths: paths(),
    config: { getSettings: () => testCase.settings },
    libraryManagers: libraries,
    storeRoot: {
      userData: '{root}/app',
      mirrors: {
        dropWhere: () => {
          settingsDropped = true
          return 0
        }
      }
    },
    requestRustInvoke,
    sendFrontendMessage: (channel: string, payload: unknown) => {
      if (channel !== 'removalRefusedNotice') {
        throw new Error(`reset oracle: unexpected push ${channel}`)
      }
      notice = payload
    }
  } as unknown as Parameters<typeof resetHeroic>[0])

  let relaunch: ResetGolden['result']['relaunch'] = null
  driver.advance(RELAUNCH_MS - 1)
  if (appCalls.length > 0) {
    throw new Error('reset oracle: the app restarted early')
  }
  driver.advance(1)
  if (appCalls.length > 0) {
    relaunch = { delayMs: RELAUNCH_MS, calls: appCalls }
  }

  if (!check) throw new Error('reset oracle: the guard was never asked')
  const known = calls[0]?.request.knownInstalls ?? null
  const titleFor: TitleLookup = (key) => driver.titleFor(libraries, key)
  const titles: Record<string, string> = {}
  const namedKeys = new Set([
    ...(known?.map((install) => install.key) ?? []),
    ...otherKeys(testCase.check),
    ...otherKeys(testCase.remove)
  ])
  for (const key of namedKeys) {
    const title = titleFor(key)
    if (title !== undefined) titles[key] = title
  }

  return {
    kind: 'reset',
    description: testCase.description,
    settings: testCase.settings,
    knownInstalls: known,
    titles,
    check,
    remove,
    result: { calls, notice, settingsDropped, relaunch }
  }
}

function otherKeys(script: GuardScript | undefined): string[] {
  if (typeof script !== 'object') return []
  return script.items.flatMap((item) => (item.otherKey ? [item.otherKey] : []))
}
