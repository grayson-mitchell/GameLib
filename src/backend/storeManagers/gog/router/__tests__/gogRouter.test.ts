/**
 * The GOG router pair (Phase 92.1, 92.1-07, D-21, D-12): `GogRouterGame` and `GogRouterLibrary`. Rust is a scripted
 * `requestRustInvoke` answering by channel; the library is a real mirror seeded the way Rust's snapshot seeds it; the cross-store
 * utils the router calls after a Rust op are spied on their own modules (`jest.spyOn`, no module mocks: the backend DI ratchet).
 *
 * The facade replay holds the router to what the TypeScript manager answered: every case of `golden/facade/` (recorded from the TS
 * by `facade.oracle.test.ts` before it is deleted) is replayed over a mirror seeded from the case's own library, and the compared
 * count is printed against the MANIFEST floor.
 */
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'
import type { ManagerDeps } from 'backend/services/types'
import type { GogGameInfo, GogInstalledInfo } from 'common/types/gog'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import { createGogRuntime } from '../../gogRuntime'
import type { GogMirrorGame } from '../../mirror/GogLibraryMirror'
import { GogRouterGame } from '../gogRouterGame'
import { GogRouterLibrary } from '../gogRouterLibrary'

interface Call {
  channel: string
  args: unknown[]
}

/** A scripted Rust: each channel answers its script entry (a value, a function of the args, or an Error to reject with). */
function rig(answers: Record<string, unknown> = {}) {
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
  const gogRuntime = createGogRuntime({ clock: {} as never })
  const deps = {
    requestRustInvoke,
    gogRuntime
  } as unknown as ManagerDeps
  return {
    deps,
    calls,
    mirror: gogRuntime.mirror,
    game: (appName: string) => new GogRouterGame(appName, deps),
    library: () => new GogRouterLibrary(deps)
  }
}

type Rig = ReturnType<typeof rig>

/** Seeds the mirror as Rust's boot snapshot does. */
function seed(
  mirror: Rig['mirror'],
  games: GogGameInfo[],
  installed: GogInstalledInfo[] = []
) {
  mirror.applySnapshot({
    rev: 1,
    games: games as GogMirrorGame[],
    installed: installed.map((info) => ({
      appName: info.appName ?? '',
      info
    })),
    missingInstallFolders: []
  })
}

let logError: jest.SpyInstance
let logWarning: jest.SpyInstance
let logInfo: jest.SpyInstance

beforeEach(() => {
  logInfo = jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  logWarning = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
  logError = jest.spyOn(logger, 'logError').mockImplementation(() => undefined)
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
  'gamelib-gog',
  'tests',
  'fixtures',
  'golden',
  'facade'
)

interface FacadeGolden {
  case: string
  platform: 'darwin' | 'linux' | 'win32'
  call: { target: 'library' | 'game'; member: string; args: string[] }
  seed: { library: GogGameInfo[]; installed: GogInstalledInfo[] }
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

/** The mirror's library as Rust frames it: every entry with the install overlay laid over it. */
function overlaid(library: GogGameInfo[], installed: GogInstalledInfo[]) {
  return library.map((game) => {
    const record = installed.find((i) => i.appName === game.app_name)
    return record ? { ...game, is_installed: true, install: record } : game
  })
}

function replay(c: FacadeGolden): { result: unknown; logs: unknown[] } {
  const r = rig()
  seed(r.mirror, overlaid(c.seed.library, c.seed.installed), c.seed.installed)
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
      'gogRouter facade cases',
      facade.cases.length,
      facade.floor
    )
  })

  test.each(facade.cases.map((c) => [c.case, c] as const))('%s', (_id, c) => {
    const { result, logs } = replay(c)
    expect(result).toEqual(c.result)
    expect(logs).toEqual(c.logs)
  })

  test('a mirror hit answers the mirror entry; a miss answers the sentinel and logs the existing line once', () => {
    const r = rig()
    const hit = facade.cases[0]?.seed.library[0]
    expect(hit).toBeDefined()
    seed(r.mirror, hit ? [hit] : [])
    expect(r.game(hit?.app_name ?? '').getGameInfo()).toEqual(hit)
    expect(logError).not.toHaveBeenCalled()
    expect(r.game('Missing').getGameInfo().app_name).toBe('')
    expect(logError).toHaveBeenCalledTimes(1)
  })

  test('prints the compared count against the floor', () => {
    let compared = 0
    for (const c of facade.cases) {
      const { result, logs } = replay(c)
      expect({ result, logs }).toEqual({ result: c.result, logs: c.logs })
      compared++
    }
    assertAtOrAboveFloor('gogRouter facade compared', compared, facade.floor)
    process.stdout.write(
      `facade golden: compared ${compared} floor ${facade.floor}\n`
    )
  })
})
