/**
 * The Amazon router pair (Phase 92.3, 92.3-09, D-21, D-12): `NileRouterGame` and `NileRouterLibrary`. Rust is a scripted
 * `requestRustInvoke` answering by channel; the library is a real mirror seeded the way Rust's snapshot seeds it; the cross-store
 * utils the router calls after a Rust op are spied on their own modules (`jest.spyOn`, no module mocks: the backend DI ratchet).
 *
 * The facade replay holds the router to what the TypeScript manager answered: every case of `golden/facade/` (recorded from the TS
 * by `facade.oracle.test.ts` before it is deleted) is replayed over a mirror seeded from the case's own library, and the compared
 * count is printed against the MANIFEST floor. Nile's `deltas.json` is empty: no facade answer changes.
 *
 * The rest holds the pair to what it is for: the member tests (one shim call per member and the TS post-steps it owes), the
 * member-surface guards (every member of the TypeScript classes and every member the rest of the backend calls is a router member,
 * bar the rows Rust owns or a later plan removes), and the source-shape check (nothing in either file two members could share).
 */
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'
import type { ManagerDeps } from 'backend/services/types'
import type { GameSettings } from 'common/types'
import type { NileGameInfo, NileInstallMetadataInfo } from 'common/types/nile'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { walkStripped, type StrippedFile } from 'backend/testUtils/infoPortGate'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import * as shortcuts from 'backend/humbleshortcuts/shortcuts'
import { createNileRuntime } from '../../nileRuntime'
import type { NileMirrorGame } from '../../mirror/NileLibraryMirror'
import { NileRouterGame } from '../nileRouterGame'
import { NileRouterLibrary } from '../nileRouterLibrary'

const APP = 'oracle-app-0001'

interface Call {
  channel: string
  args: unknown[]
}

/** A scripted Rust: each channel answers its script entry (a value, a function of the args, or an Error to reject with). */
function rig(
  answers: Record<string, unknown> = {},
  config: Record<string, unknown> = {}
) {
  const calls: Call[] = []
  const requestRustInvoke = jest.fn(
    (channel: string, args: unknown[]): Promise<unknown> => {
      calls.push({ channel, args })
      const answer = answers[channel]
      if (answer instanceof Error) return Promise.reject(answer)
      return Promise.resolve(
        typeof answer === 'function'
          ? (answer as (a: unknown[]) => unknown)(args)
          : answer
      )
    }
  )
  const nileRuntime = createNileRuntime()
  const settings = { wineVersion: { name: 'w' } } as unknown as GameSettings
  const aborts = { create: jest.fn(), delete: jest.fn() }
  const sendFrontendMessage = jest.fn()
  const libraryManagers: Record<string, unknown> = {}
  const deps = {
    requestRustInvoke,
    nileRuntime,
    libraryManagers,
    aborts,
    sendFrontendMessage,
    gameConfigs: { get: () => ({ config: settings, getSettings: jest.fn() }) },
    paths: { userHome: '/home/u', appFolder: '/home/u/gamelib' },
    config: { getSettings: () => ({ defaultInstallPath: '/games', ...config }) }
  } as unknown as ManagerDeps
  const of = (channel: string) => calls.filter((c) => c.channel === channel)
  return {
    deps,
    calls,
    of,
    aborts,
    sendFrontendMessage,
    libraryManagers,
    mirror: nileRuntime.mirror,
    game: (appName: string = APP) => new NileRouterGame(appName, deps),
    library: () => new NileRouterLibrary(deps)
  }
}

type Rig = ReturnType<typeof rig>

/** Seeds the mirror as Rust's boot snapshot does. */
function seed(
  mirror: Rig['mirror'],
  entries: NileGameInfo[],
  installed: NileInstallMetadataInfo[] = []
) {
  mirror.applySnapshot({
    rev: 1,
    entries: entries as NileMirrorGame[],
    installed: installed.map((info) => ({
      appName: info.id,
      info: { ...info }
    }))
  })
}

const entry = (over: Partial<NileGameInfo> = {}): NileGameInfo => ({
  runner: 'nile',
  app_name: APP,
  title: 'Oracle App A',
  art_cover: 'https://example.invalid/cover.png',
  art_square: 'https://example.invalid/square.png',
  install: {},
  is_installed: false,
  canRunOffline: true,
  ...over
})

const run = (over: Record<string, unknown> = {}) => ({
  stdout: '',
  stderr: '',
  ...over
})

let logError: jest.SpyInstance
let logWarning: jest.SpyInstance
let logInfo: jest.SpyInstance
let removeShortcuts: jest.SpyInstance
let removeNonSteamGame: jest.SpyInstance

beforeEach(() => {
  logInfo = jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  logWarning = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
  logError = jest.spyOn(logger, 'logError').mockImplementation(() => undefined)
  removeShortcuts = jest
    .spyOn(shortcuts, 'removeShortcuts')
    .mockResolvedValue(undefined)
  removeNonSteamGame = jest
    .spyOn(shortcuts, 'removeNonSteamGame')
    .mockResolvedValue(undefined)
  jest.spyOn(shortcuts, 'addShortcuts').mockResolvedValue(undefined)
  jest.replaceProperty(environment, 'isMac', false)
  jest.replaceProperty(environment, 'isWindows', false)
  jest.replaceProperty(environment, 'isLinux', false)
})

// ---- the facade replay ---------------------------------------------------------------------------------------------------

const FACADE_DIR = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-nile',
  'tests',
  'fixtures',
  'golden',
  'facade'
)

interface FacadeGolden {
  case: string
  platform: 'darwin' | 'linux' | 'win32'
  call: { target: 'library' | 'game'; member: string; args: string[] }
  seed: {
    library: NileGameInfo[]
    installedJson: NileInstallMetadataInfo[]
  }
  result: unknown
  logs: Array<{
    level: 'info' | 'warning' | 'error'
    prefix: unknown
    text: unknown
  }>
}

function readFacade(): { cases: FacadeGolden[]; floor: number } {
  const manifest = JSON.parse(
    readFileSync(join(FACADE_DIR, 'MANIFEST.json'), 'utf8')
  ) as { count: number; floor: number }
  const cases = readdirSync(FACADE_DIR)
    .filter(
      (n) => n.endsWith('.json') && n !== 'MANIFEST.json' && n !== 'deltas.json'
    )
    .sort()
    .map(
      (n) =>
        JSON.parse(readFileSync(join(FACADE_DIR, n), 'utf8')) as FacadeGolden
    )
  return { cases, floor: manifest.floor }
}

function replay(c: FacadeGolden): { result: unknown; logs: unknown[] } {
  const r = rig()
  seed(r.mirror, c.seed.library, c.seed.installedJson)
  jest.replaceProperty(environment, 'isMac', c.platform === 'darwin')
  jest.replaceProperty(environment, 'isLinux', c.platform === 'linux')
  jest.replaceProperty(environment, 'isWindows', c.platform === 'win32')
  logInfo.mockClear()
  logWarning.mockClear()
  logError.mockClear()
  const [first] = c.call.args
  let result: unknown
  if (c.call.target === 'library') {
    result =
      c.call.member === 'getListOfGames'
        ? r.library().getListOfGames()
        : r.library().getGameInfo(first ?? '')
  } else {
    const game = r.library().getGame(first ?? '')
    result = c.call.member === 'isNative' ? game.isNative() : game.getGameInfo()
  }
  // The recorded order is by level, as the oracle collected them: info, warning, error.
  const logs = [
    ...logInfo.mock.calls.map(([text, prefix]) => ({
      level: 'info',
      prefix,
      text
    })),
    ...logWarning.mock.calls.map(([text, prefix]) => ({
      level: 'warning',
      prefix,
      text
    })),
    ...logError.mock.calls.map(([text, prefix]) => ({
      level: 'error',
      prefix,
      text
    }))
  ]
  expect(r.calls).toEqual([])
  return { result: JSON.parse(JSON.stringify(result ?? null)) as unknown, logs }
}

describe('the tracer: the router answers what the TS manager recorded (golden/facade)', () => {
  const facade = readFacade()

  test('anti-vacuity: the facade golden is read at or above the MANIFEST floor', () => {
    assertAtOrAboveFloor(
      'nileRouter facade cases',
      facade.cases.length,
      facade.floor
    )
  })

  test('no recorded answer was changed by the crate (deltas.json is empty)', () => {
    const deltas = JSON.parse(
      readFileSync(join(FACADE_DIR, 'deltas.json'), 'utf8')
    ) as Record<string, unknown>
    expect(Object.keys(deltas)).toEqual([])
  })

  test.each(facade.cases.map((c) => [c.case, c] as const))('%s', (_id, c) => {
    const { result, logs } = replay(c)
    expect(result).toEqual(c.result)
    expect(logs).toEqual(c.logs)
  })

  test('a miss logs the info line then the error line once each, and the game adds its own error', () => {
    const r = rig()
    seed(r.mirror, [entry()])
    expect(r.library().getGameInfo('Missing')).toBeUndefined()
    expect(logInfo).toHaveBeenCalledTimes(1)
    expect(logError).toHaveBeenCalledTimes(1)
    logInfo.mockClear()
    logError.mockClear()
    expect(r.game('Missing').getGameInfo().app_name).toBe('')
    expect(logInfo).toHaveBeenCalledTimes(1)
    expect(logError).toHaveBeenCalledTimes(2)
  })

  test('prints the compared count against the floor', () => {
    let compared = 0
    for (const c of facade.cases) {
      const { result, logs } = replay(c)
      expect({ result, logs }).toEqual({ result: c.result, logs: c.logs })
      compared++
    }
    assertAtOrAboveFloor('nileRouter facade compared', compared, facade.floor)
    process.stdout.write(
      `facade golden: compared ${compared} floor ${facade.floor}\n`
    )
  })
})

// ---- the uninstall post-steps ---------------------------------------------------------------------------------------------

describe('NileRouterGame.uninstall: the shortcut inputs are read before Rust removes the install', () => {
  const installedEntry = () =>
    entry({
      is_installed: true,
      install: { install_path: '/games/Oracle App A', platform: 'Windows' }
    })

  /** What each post-step was told the game's install path was, in call order. */
  function trace() {
    const order: string[] = []
    const paths: Array<string | undefined> = []
    const record =
      (name: string) =>
      (_deps: unknown, game: { getGameInfo: () => NileGameInfo }) => {
        order.push(name)
        paths.push(game.getGameInfo().install.install_path)
        return Promise.resolve(undefined)
      }
    removeShortcuts.mockImplementation(record('removeShortcuts'))
    removeNonSteamGame.mockImplementation(record('removeNonSteamGame'))
    return { order, paths }
  }

  test('a done uninstall reads the entry first, calls nile_uninstall, then runs removeShortcuts and removeNonSteamGame with the install path read before', async () => {
    const t = trace()
    // Rust's uninstall as it behaves: the library loses the install path, then the run answers.
    const r: Rig = rig({
      nile_uninstall: () => {
        seed(r.mirror, [entry()])
        return run()
      }
    })
    seed(r.mirror, [installedEntry()])
    expect(await r.game().uninstall({})).toEqual(run())
    expect(r.calls).toEqual([{ channel: 'nile_uninstall', args: [APP] }])
    // The mirror no longer holds the install path, yet both steps were told the path from before the call.
    expect(r.mirror.game(APP)?.install.install_path).toBeUndefined()
    expect(t.order).toEqual(['removeShortcuts', 'removeNonSteamGame'])
    expect(t.paths).toEqual(['/games/Oracle App A', '/games/Oracle App A'])
  })

  test.each([
    ['failed', { error: 'boom' }],
    ['aborted', { abort: true }]
  ])('a %s uninstall runs neither post-step', async (_name, over) => {
    const r = rig({ nile_uninstall: run(over) })
    seed(r.mirror, [installedEntry()])
    const answer = await r.game().uninstall({})
    expect(answer).toEqual(run(over))
    expect(removeShortcuts).not.toHaveBeenCalled()
    expect(removeNonSteamGame).not.toHaveBeenCalled()
  })

  test('the uninstall answers the TS ExecResult unchanged and sends nothing else to Rust', async () => {
    const r = rig({ nile_uninstall: run({ stdout: 'removed' }) })
    seed(r.mirror, [installedEntry()])
    expect(await r.game().uninstall({ shouldRemovePrefix: true })).toEqual(
      run({ stdout: 'removed' })
    )
    expect(r.calls).toEqual([{ channel: 'nile_uninstall', args: [APP] }])
  })
})

// ---- the member-surface guard --------------------------------------------------------------------------------------------

/**
 * The public members of a TypeScript class, read from its source: the lines at the class body's own indent that open a method or an
 * arrow-function field and carry no `private` modifier. Derived by reading the class, not from a hand list.
 */
function publicMembers(source: string, classStart: RegExp): string[] {
  const start = source.search(classStart)
  if (start < 0) return []
  const members = new Set<string>()
  for (const line of source.slice(start).split('\n').slice(1)) {
    if (/^}/.test(line)) break
    const m =
      /^ {2}(?!private\b|protected\b)(?:public\s+|static\s+|readonly\s+|async\s+|get\s+|set\s+)*([A-Za-z_$][\w$]*)\s*(?:[(<=:])/.exec(
        line
      )
    if (m?.[1] && m[1] !== 'constructor') members.add(m[1])
  }
  return [...members].sort()
}

const read = (path: string): string =>
  readFileSync(join(__dirname, '..', '..', path), 'utf8')

/**
 * Members of the TypeScript nile classes the router deliberately lacks, each because Rust owns the work (the library load, the
 * install metadata read, the fuel.json read and the one runner entry point) and a later plan removes the last TS caller.
 */
const RUST_OWNED: { library: readonly string[]; game: readonly string[] } = {
  library: [
    'fetchFuelJSON',
    'getInstallMetadata',
    'loadGamesInAccount',
    'removeFromInstalledConfig',
    'runRunnerCommand'
  ],
  game: []
}

describe('member guard: every member of the TS class is a router member, bar the rows Rust owns', () => {
  const gameClass = /^export default class NileGameManager\b/m
  const libraryClass = /^export default class NileLibraryManager\b/m
  const routerGame = Object.getOwnPropertyNames(NileRouterGame.prototype)
  const routerLibrary = Object.getOwnPropertyNames(NileRouterLibrary.prototype)

  test('the readers see the TS classes (anti-vacuity)', () => {
    expect(publicMembers(read('games.ts'), gameClass).length).toBeGreaterThan(
      15
    )
    expect(
      publicMembers(read('library.ts'), libraryClass).length
    ).toBeGreaterThan(12)
  })

  test('every public member of the TS NileGame is on NileRouterGame', () => {
    const missing = publicMembers(read('games.ts'), gameClass).filter(
      (m) => !routerGame.includes(m)
    )
    expect(missing).toEqual([...RUST_OWNED.game])
  })

  test('every public member of the TS library manager is on NileRouterLibrary, bar the Rust-owned rows', () => {
    const missing = publicMembers(read('library.ts'), libraryClass).filter(
      (m) => !routerLibrary.includes(m)
    )
    expect(missing).toEqual([...RUST_OWNED.library].sort())
  })

  test('the detector sees a planted member the router lacks', () => {
    const planted =
      'export default class NileGameManager {\n  constructor(private x: number) {}\n  planted() {}\n  private hidden() {}\n  async stop(): Promise<void> {}\n}\n'
    const found = publicMembers(planted, gameClass)
    expect(found).toEqual(['planted', 'stop'])
    expect(found.filter((m) => !routerGame.includes(m))).toEqual(['planted'])
  })
})

const MEMBER_CALL =
  /(?:\blibrary|\blibraryManagers|\bmanagers\.library)(?:\.nile|\[\s*['"]nile['"]\s*\])\s*\??\.\s*([A-Za-z_$][\w$]*)/g

/**
 * Members the router lacks that a live caller outside the TS nile folder still names, each removed by the plan that owns the caller.
 * Keyed `file#member`; a row must name the 92.3 plan that removes its caller.
 */
const PENDING_MEMBER_CALLERS: Readonly<Record<string, string>> = {
  // The sign-in probe pass moves to Rust in 92.3-08.
  'src/backend/signInProbe/runnerProbes.ts#runRunnerCommand': '92.3-08',
  // `getNileVersion` goes native over `nile_version` in 92.3-15.
  'src/backend/utils/helperBinaries/index.ts#runRunnerCommand': '92.3-15'
}

/** `file#member` for every member of the nile library manager a file calls that the router class lacks. */
function missingMembers(files: readonly StrippedFile[]): string[] {
  const served = new Set(
    Object.getOwnPropertyNames(NileRouterLibrary.prototype)
  )
  const missing = new Set<string>()
  for (const f of files) {
    for (const m of f.code.matchAll(MEMBER_CALL)) {
      const member = m[1] ?? ''
      if (!served.has(member)) missing.add(`${f.path}#${member}`)
    }
  }
  return [...missing].sort()
}

const backendWalk = walkStripped(['src/backend'], { ext: /\.tsx?$/ })
// 97.3-16: the walk read 389 files (anti-vacuity only; never lower it).
const FILES_FLOOR = 389

/** The TS nile manager's own files: the code the router replaces, deleted by 92.3-16, so what it calls is not a live caller. */
const isTsNileManager = (path: string): boolean =>
  path.startsWith('src/backend/storeManagers/nile/') &&
  !path.startsWith('src/backend/storeManagers/nile/router/')

describe('member-surface guard (T-92.1-17 shape)', () => {
  test('anti-vacuity: the walk read a real src/backend tree', () => {
    assertAtOrAboveFloor(
      'nileRouter member-surface files',
      backendWalk.count,
      FILES_FLOOR
    )
  })

  test('every member a `src/backend` file calls on the nile library manager is a router member, bar the pending rows', () => {
    const missing = missingMembers(
      backendWalk.files.filter((f) => !isTsNileManager(f.path))
    ).filter((row) => !(row in PENDING_MEMBER_CALLERS))
    expect(missing).toEqual([])
  })

  test('every pending row names the 92.3 plan that removes its caller, and still has a caller', () => {
    for (const [row, plan] of Object.entries(PENDING_MEMBER_CALLERS)) {
      expect(plan).toMatch(/^92\.3-\d\d$/)
      expect(missingMembers(backendWalk.files)).toContain(row)
    }
  })

  test('the detector sees a planted call to a member the router lacks, in both spellings', () => {
    const plant = (path: string, code: string): StrippedFile => ({
      path,
      raw: code,
      code
    })
    expect(
      missingMembers([
        plant(
          'src/backend/planted.ts',
          "deps.managers.library.nile.runRunnerCommand({})\ndeps.libraryManagers['nile'].fetchFuelJSON(x)\nlibraryManagers.nile.getGameInfo('a')"
        )
      ])
    ).toEqual([
      'src/backend/planted.ts#fetchFuelJSON',
      'src/backend/planted.ts#runRunnerCommand'
    ])
  })
})
