import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'

// A title's first per-game `get` in a session reads and writes nothing. The write half this suite once
// pinned (G17, WR-04) went with the TS writer (98.1-06): the shell is the one writer.

const dir = mkdtempSync(join(tmpdir(), 'gamelib-gameconfig-'))

jest.mock('../constants/environment', () => ({
  isMac: true,
  isWindows: false
}))
const globalExtra: Record<string, unknown> = {}
import { createGameConfigs } from '../game_config'
const games = join(dir, 'GamesConfig')
mkdirSync(games)
const pathsModule = createTestAppPaths(dir, {
  configPath: join(dir, 'config.json'),
  gamesConfigPath: games,
  sharedWinePrefix: join(dir, 'prefixes'),
  userHome: dir
})

// The global defaults the per-game config reads through its injected slice.
const gameConfigs = createGameConfigs({
  paths: pathsModule,
  root: createTestStoreRoot(dir),
  config: {
    getSettings: () =>
      ({
        enviromentOptions: [],
        wineVersion: {},
        ...globalExtra
      }) as never
  }
})

afterAll(() => rmSync(dir, { recursive: true, force: true }))

describe('GameConfig first read', () => {
  it('a first read with no global document resets no game: the shell writes that document at boot (98.1-04)', async () => {
    rmSync(join(dir, 'config.json'), { force: true })
    const path = join(games, 'p981first.json')
    const held = JSON.stringify({
      p981first: { targetExe: 'a.exe' },
      version: 'v0',
      explicit: true
    })
    writeFileSync(path, held)

    expect((await gameConfigs.get('p981first').getSettings()).targetExe).toBe(
      'a.exe'
    )
    expect(readFileSync(path, 'utf-8')).toBe(held)
    expect(existsSync(join(dir, 'config.json'))).toBe(false)
  })

  it('a read of a missing game config creates no file as a side effect (68-05, RESEARCH A5)', async () => {
    writeFileSync(join(dir, 'config.json'), '{}')
    await gameConfigs.get('p68missing').getSettings()
    expect(existsSync(join(games, 'p68missing.json'))).toBe(false)
  })

  describe('Phase 61: engineOverride is never a game default (CR-05, D-08)', () => {
    afterEach(() => delete globalExtra.engineOverride)

    it('a config-less game has no engineOverride even with a global pick', async () => {
      writeFileSync(join(dir, 'config.json'), '{}')
      globalExtra.engineOverride = 'pinned:wine-staging-11.20'
      expect(
        (await gameConfigs.get('p61new').getSettings()).engineOverride
      ).toBeUndefined()
    })

    it('no global key leaves a new game without one', async () => {
      expect(
        (await gameConfigs.get('p61none').getSettings()).engineOverride
      ).toBeUndefined()
    })
  })
})
