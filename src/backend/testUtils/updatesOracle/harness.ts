/**
 * The recorder for the Phase 98.2 update-check goldens (98.2-21).
 *
 * It drives the REAL registered `checkGameUpdates` handler over the real library managers and the real `autoUpdate`, with
 * each store's list, the Steam detection pass, each game, the queue and the logger faked, and records
 * `{ input, effects, answer }` per case under `src-tauri/crates/gamelib-app/tests/fixtures/golden/check_updates/<case>.json`.
 * `effects` is every log line and every enqueued element, in order. The Rust port (`gamelib_app::updates`, and the shell's
 * `updates_native.rs` over it) is held to those bytes. No expected value is typed by hand:
 * `GAMELIB_WRITE_CHECK_UPDATES_GOLDEN=1` writes the goldens from the TypeScript, and the default mode compares against them.
 *
 * `autoUpdate` starts one unawaited chain per game. Every faked read here takes its own macrotask turn, in call order, so
 * each game's chain ends before the next one moves and the recorded order is the order the games were listed in.
 *
 * Nothing here touches a filesystem, a process or the network.
 */
import { join } from 'path'
import type { Runner } from 'common/types'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'check_updates'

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

/** The instant every enqueued element is queued at. */
export const PINNED_NOW_MS = 1_700_000_000_000

/** The stores whose list is one Rust op answering app names. */
type ListedRunner = 'gog' | 'legendary' | 'nile'

const LISTED: readonly ListedRunner[] = ['gog', 'legendary', 'nile']

const LIST_CHANNELS: Record<string, ListedRunner> = {
  gog_list_updateable: 'gog',
  legendary_list_updateable: 'legendary',
  nile_list_updates: 'nile'
}

const DETECT_CHANNEL = 'steaminstall_detect_updates'

/** A call that rejects with `error`. */
interface Rejects {
  error: string
}

/** One Steam update state a case names; the rest of the shape is filled in. */
interface SteamStateSeed {
  appId: string
  kind?: 'bridge' | 'registered'
  state?: 'stale' | 'current' | 'unknown'
  targetBuild?: string
}

export interface UpdateCase {
  id: string
  /** On unless the case says otherwise. */
  autoUpdateGames?: boolean
  lists?: Partial<Record<ListedRunner, string[] | Rejects>>
  steam?: SteamStateSeed[] | Rejects
  /** The attempt map at the start: appId to the target build it was recorded for, or `*`. */
  attempted?: Record<string, string>
  /** `<runner>/<appName>` keys. */
  ignored?: string[]
  unavailable?: string[]
  queued?: { runner: Runner; appName: string }[]
  /** Reading the queue rejects with this text. */
  queueError?: string
  /** Enqueueing these apps rejects with the given text. */
  enqueueErrors?: Record<string, string>
}

interface GameSeed {
  info: Record<string, unknown>
  ignoreGameUpdates: boolean
  available: boolean
}

export interface UpdateGolden {
  input: {
    autoUpdateGames: boolean
    lists: Record<ListedRunner, string[] | Rejects>
    steam: Record<string, unknown>[] | Rejects
    attempted: Record<string, string>
    games: Record<string, GameSeed>
    queued: { runner: Runner; appName: string }[]
    queueError: string | null
    enqueueErrors: Record<string, string>
    nowMs: number
  }
  effects: Record<string, unknown>[]
  answer: string[]
}

type Handler = (event: unknown, ...args: unknown[]) => Promise<unknown>

/** The fake game `autoUpdate` reads. */
interface FakeGame {
  getSettings: () => Promise<{ ignoreGameUpdates: boolean }>
  getGameInfo: () => Record<string, unknown>
  isGameAvailable: () => Promise<boolean>
}

/** The queue `autoUpdate` reads and writes. */
interface FakeQueue {
  info: () => Promise<unknown>
  enqueue: (element: unknown) => Promise<void>
}

/** The part of the built managers the recorder touches. */
interface Managers {
  library: Record<Runner, { getGame: (appName: string) => unknown }>
}

/**
 * What the test injects: the handler's registration, the managers and the log spies. They are imported there, because
 * the registration census counts who imports them and a non-test file here would read as a new caller.
 */
export interface Wiring {
  register: (deps: never) => void
  buildManagers: (seams: {
    requestRustInvoke: (channel: string, args: unknown[]) => Promise<unknown>
    queue: FakeQueue
    attempted: Record<string, string>
  }) => Managers
  /** Hands every log line the handler writes to `sink`. */
  captureLog: (
    sink: (level: 'info' | 'warning', message: unknown, prefix: unknown) => void
  ) => void
}

const errorText = (error: unknown): string =>
  error instanceof Error ? error.message : String(error)

const rejects = (value: unknown): value is Rejects =>
  !Array.isArray(value) && typeof (value as Rejects).error === 'string'

const PLATFORMS: Record<Runner, string> = {
  gog: 'windows',
  legendary: 'Windows',
  nile: 'windows',
  sideload: 'windows',
  steam: 'windows'
}

/** A game info the queue accepts, as each store's library holds one. */
function gameInfo(runner: Runner, appName: string): Record<string, unknown> {
  return {
    runner,
    app_name: appName,
    title: `Title ${appName}`,
    art_cover: '',
    art_square: '',
    canRunOffline: true,
    is_installed: true,
    install: {
      install_path: `/gamelib-golden/${runner}/${appName}`,
      platform: PLATFORMS[runner]
    }
  }
}

function steamState(seed: SteamStateSeed): Record<string, unknown> {
  return {
    appId: seed.appId,
    kind: seed.kind ?? 'bridge',
    state: seed.state ?? 'stale',
    installedBuild: '100',
    ...(seed.targetBuild === undefined
      ? {}
      : { targetBuild: seed.targetBuild }),
    branch: 'public',
    checkedAt: PINNED_NOW_MS
  }
}

function inputOf(testCase: UpdateCase): UpdateGolden['input'] {
  const lists = Object.fromEntries(
    LISTED.map((runner) => [runner, testCase.lists?.[runner] ?? []])
  ) as UpdateGolden['input']['lists']
  const steamSeed = testCase.steam ?? []
  const steam = rejects(steamSeed) ? steamSeed : steamSeed.map(steamState)

  const apps: [Runner, string][] = []
  for (const runner of LISTED) {
    const list = lists[runner]
    if (!rejects(list))
      apps.push(...list.map((app): [Runner, string] => [runner, app]))
  }
  if (!rejects(steamSeed)) {
    apps.push(
      ...steamSeed.map((state): [Runner, string] => ['steam', state.appId])
    )
  }
  const games: Record<string, GameSeed> = {}
  for (const [runner, app] of apps) {
    const key = `${runner}/${app}`
    games[key] = {
      info: gameInfo(runner, app),
      ignoreGameUpdates: testCase.ignored?.includes(key) ?? false,
      available: !(testCase.unavailable?.includes(key) ?? false)
    }
  }

  return {
    autoUpdateGames: testCase.autoUpdateGames ?? true,
    lists,
    steam,
    attempted: testCase.attempted ?? {},
    games,
    queued: testCase.queued ?? [],
    queueError: testCase.queueError ?? null,
    enqueueErrors: testCase.enqueueErrors ?? {},
    nowMs: PINNED_NOW_MS
  }
}

export async function runUpdateCase(
  testCase: UpdateCase,
  wiring: Wiring
): Promise<UpdateGolden> {
  const input = inputOf(testCase)
  const effects: Record<string, unknown>[] = []

  let turn: Promise<unknown> = Promise.resolve()
  const nextMacrotask = () =>
    new Promise<void>((resolve) => setImmediate(resolve))
  /** `value` after this read's own turn: one macrotask after the read before it. */
  const inTurn = <T>(value: () => T): Promise<T> => {
    const mine = turn.then(nextMacrotask)
    turn = mine
    return mine.then(value)
  }
  const reply = <T>(answer: T | Rejects): Promise<T> =>
    inTurn(() => {
      if (rejects(answer)) throw new Error(answer.error)
      return structuredClone(answer)
    })

  wiring.captureLog((level, message, prefix) => {
    // The code under test logs either one string or `[text, error]`.
    const parts = (Array.isArray(message) ? message : [message]) as unknown[]
    const [text, error] = parts
    effects.push({
      log: level,
      prefix: prefix === undefined || prefix === '' ? 'General' : prefix,
      message: text,
      ...(error === undefined ? {} : { error: errorText(error) })
    })
  })

  const managers = wiring.buildManagers({
    requestRustInvoke: (channel) => {
      const listed = LIST_CHANNELS[channel]
      if (listed) return reply(input.lists[listed])
      if (channel === DETECT_CHANNEL) return reply(input.steam)
      return Promise.reject(new Error(`unscripted channel: ${channel}`))
    },
    queue: {
      info: () =>
        input.queueError === null
          ? Promise.resolve({
              elements: input.queued.map((params) => ({ params })),
              finished: [],
              state: 'idle'
            })
          : Promise.reject(new Error(input.queueError)),
      enqueue: (element) => {
        effects.push({ enqueue: structuredClone(element) })
        const { appName } = (element as { params: { appName: string } }).params
        const failure = input.enqueueErrors[appName]
        return failure === undefined
          ? Promise.resolve()
          : Promise.reject(new Error(failure))
      }
    },
    attempted: input.attempted
  })

  for (const runner of Object.keys(managers.library) as Runner[]) {
    managers.library[runner].getGame = (appName: string): FakeGame => {
      const game = input.games[`${runner}/${appName}`]
      if (!game) throw new Error(`no seeded game ${runner}/${appName}`)
      return {
        getSettings: () =>
          inTurn(() => ({ ignoreGameUpdates: game.ignoreGameUpdates })),
        getGameInfo: () => structuredClone(game.info),
        isGameAvailable: () => Promise.resolve(game.available)
      }
    }
  }

  const handlers: Record<string, Handler> = {}
  wiring.register({
    ipc: {
      handle: (channel: string, handler: Handler) => {
        handlers[channel] = handler
      }
    },
    managers,
    config: {
      getSettings: () => ({ autoUpdateGames: input.autoUpdateGames })
    }
  } as never)

  const checkGameUpdates = handlers['checkGameUpdates']
  if (!checkGameUpdates) throw new Error('checkGameUpdates was not registered')
  const answer = (await checkGameUpdates(undefined)) as string[]

  // The last games' chains are still running: wait until no read takes a new turn.
  let seen: Promise<unknown>
  do {
    seen = turn
    await seen
    await nextMacrotask()
  } while (seen !== turn)

  return { input, effects, answer }
}

/** `GAMELIB_WRITE_CHECK_UPDATES_GOLDEN=1` writes the goldens, anything else compares. */
function updatesGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_CHECK_UPDATES_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

const options = () => ({ root: FIXTURES_ROOT, mode: updatesGoldenMode() })

export function writeOrCompareUpdateGolden(
  id: string,
  golden: UpdateGolden
): void {
  writeOrCompareGolden(FAMILY, id, golden, options())
}

export function syncUpdateManifest(
  ids: readonly string[],
  floor: number
): void {
  syncManifest(FAMILY, ids, floor, options())
}

export function assertUpdateManifest(
  ids: readonly string[],
  floor: number
): void {
  assertManifest(FAMILY, ids, floor, options())
}
