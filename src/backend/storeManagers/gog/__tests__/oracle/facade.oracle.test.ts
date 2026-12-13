/**
 * The GOG facade oracle (92.1-07, 92-06 owed line, D-13, D-18): what the deployed TypeScript manager answers for the library's
 * synchronous members, recorded as `golden/facade/<case>.json` in the `gamelib-gog` fixtures BEFORE the manager is deleted (92.1-16),
 * so the thin router (`storeManagers/gog/router/`) can be held to the same answers over a mirror seeded from the same library.
 *
 * The members: `GOGLibraryManager.getGameInfo` (a hit, a miss, an app name that looks numeric), `GOGLibraryManager.getListOfGames`,
 * `GOGGame.getGameInfo` (the hit and the miss, whose sentinel and one error line are the answer) and `GOGGame.isNative` (every host
 * platform over every install platform, and a title the library does not hold). The TypeScript GOG library has no `hasGame`, so
 * there is no answer to record for one (the router has none either, and no caller asks for it).
 *
 * Every case runs the real `GOGLibraryManager` and `GOGGame` (`profile.gog`, `profile.game`) over a fresh `createFakeHomeProfile()`
 * (D-18). Nothing is mocked and nothing is spawned; the logger spies only record. The library is seeded the way a boot leaves it: the
 * persisted store holds entries without install data, `installed.json` holds the install records, and the in-memory library holds
 * the entries with the overlay laid over them.
 *
 * The golden shape is `{ family, case, platform, call, seed, result, logs }`:
 *   - `call`: `{ target: 'library' | 'game', member, args }`, what was asked;
 *   - `seed`: `{ library, installed }`, the persisted entries and the install records the profile was seeded with (the router test
 *     seeds its mirror from the very same two lists);
 *   - `result`: what the member answered (`null` for `undefined`);
 *   - `logs`: every `backend/logger` line written, `{ level, prefix, text }`.
 *
 * `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens and the manifest; the default compares, so editing a recorded case fails.
 */
import * as logger from 'backend/logger'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withGogOracleProfile,
  writeOrCompareGolden,
  type GogOracleProfile,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import type { GogGameInfo, GogInstalledInfo } from 'common/types/gog'

const FAMILY = 'facade'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const FACADE_FLOOR = 19

const HOSTS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

/** The seed's apps: a Windows install, a Mac install, a Linux install and a title that is not installed. */
const WINDOWS_APP = '1207658930'
const MAC_APP = '1207666243'
const LINUX_APP = '1207666253'
const PLAIN_APP = '1207659129'
const MISSING_APP = '1999999999'

interface Seed {
  library: GogGameInfo[]
  installed: GogInstalledInfo[]
}

function entry(
  appName: string,
  title: string,
  over: Partial<GogGameInfo> = {}
): GogGameInfo {
  return {
    runner: 'gog',
    app_name: appName,
    title,
    art_cover: `https://images.gog-statics.com/${appName}_cover.jpg`,
    art_square: `https://images.gog-statics.com/${appName}_square.jpg`,
    art_logo: `https://images.gog-statics.com/${appName}_logo.png`,
    folder_name: title.replace(/\W+/g, '_'),
    developer: 'Facade Studio',
    store_url: `https://www.gog.com/game/${appName}`,
    cloud_save_enabled: false,
    canRunOffline: true,
    is_installed: false,
    is_mac_native: false,
    is_linux_native: false,
    install: {},
    ...over
  }
}

function installRecord(
  appName: string,
  platform: GogInstalledInfo['platform'],
  installPath: string
): GogInstalledInfo {
  return {
    appName,
    platform,
    executable: '',
    install_path: installPath,
    install_size: '4.20 GiB',
    is_dlc: false,
    version: '1.0.2',
    language: 'en-US',
    versionEtag: `etag-${appName}`,
    buildId: `build-${appName}`,
    installedDLCs: [],
    pinnedVersion: false
  }
}

const SEED: Seed = {
  library: [
    entry(WINDOWS_APP, 'Facade Windows'),
    entry(MAC_APP, 'Facade Mac', { is_mac_native: true }),
    entry(LINUX_APP, 'Facade Linux', { is_linux_native: true }),
    entry(PLAIN_APP, 'Facade Plain')
  ],
  installed: [
    installRecord(WINDOWS_APP, 'windows', '/games/gog/Facade_Windows'),
    installRecord(MAC_APP, 'osx', '/games/gog/Facade_Mac'),
    installRecord(LINUX_APP, 'linux', '/games/gog/Facade_Linux')
  ]
}

interface FacadeCase {
  id: string
  platform: OraclePlatform
  call: {
    target: 'library' | 'game'
    member: string
    args: unknown[]
  }
}

const libraryCall = (
  member: string,
  ...args: unknown[]
): FacadeCase['call'] => ({
  target: 'library',
  member,
  args
})
const gameCall = (member: string, appName: string): FacadeCase['call'] => ({
  target: 'game',
  member,
  args: [appName]
})

const CASES: FacadeCase[] = [
  {
    id: 'library-getGameInfo--darwin--hit-installed-windows',
    platform: 'darwin',
    call: libraryCall('getGameInfo', WINDOWS_APP)
  },
  {
    id: 'library-getGameInfo--darwin--hit-installed-mac',
    platform: 'darwin',
    call: libraryCall('getGameInfo', MAC_APP)
  },
  {
    id: 'library-getGameInfo--darwin--hit-not-installed',
    platform: 'darwin',
    call: libraryCall('getGameInfo', PLAIN_APP)
  },
  {
    id: 'library-getGameInfo--darwin--miss',
    platform: 'darwin',
    call: libraryCall('getGameInfo', MISSING_APP)
  },
  {
    id: 'library-getListOfGames--darwin--seeded',
    platform: 'darwin',
    call: libraryCall('getListOfGames')
  },
  {
    id: 'game-getGameInfo--darwin--hit',
    platform: 'darwin',
    call: gameCall('getGameInfo', WINDOWS_APP)
  },
  {
    id: 'game-getGameInfo--darwin--miss-sentinel',
    platform: 'darwin',
    call: gameCall('getGameInfo', MISSING_APP)
  },
  ...HOSTS.flatMap((platform) =>
    (
      [
        ['windows-install', WINDOWS_APP],
        ['mac-install', MAC_APP],
        ['linux-install', LINUX_APP],
        ['missing', MISSING_APP]
      ] as const
    ).map(([variant, appName]) => ({
      id: `game-isNative--${platform}--${variant}`,
      platform,
      call: gameCall('isNative', appName)
    }))
  )
]

/** The in-memory library a boot leaves: every persisted entry with the install overlay laid over it. */
function overlaid(seed: Seed): GogGameInfo[] {
  return seed.library.map((game) => {
    const installed = seed.installed.find((i) => i.appName === game.app_name)
    return installed
      ? { ...game, is_installed: true, install: installed }
      : game
  })
}

function seedProfile(profile: GogOracleProfile, seed: Seed): void {
  const stores = profile.deps.stores.gog
  stores.libraryStore.set('games', structuredClone(seed.library))
  stores.installedGamesStore.set('installed', structuredClone(seed.installed))
  profile.gog.refreshInstalled()
  profile.seedLibrary(structuredClone(overlaid(seed)))
}

type Log = {
  level: 'info' | 'warning' | 'error'
  prefix: unknown
  text: unknown
}

function spyOnLogs(): { logs: Log[]; restore: () => void } {
  const logs: Log[] = []
  const spy = (
    level: Log['level'],
    name: 'logInfo' | 'logWarning' | 'logError'
  ) =>
    jest
      .spyOn(logger, name)
      .mockImplementation((text: unknown, prefix?: unknown) => {
        logs.push({ level, prefix, text })
      })
  const spies = [
    spy('info', 'logInfo'),
    spy('warning', 'logWarning'),
    spy('error', 'logError')
  ]
  return { logs, restore: () => spies.forEach((s) => s.mockRestore()) }
}

async function recordCase(c: FacadeCase): Promise<void> {
  await withGogOracleProfile(
    (profile) => {
      seedProfile(profile, SEED)
      const { logs, restore } = spyOnLogs()
      let result: unknown
      try {
        const [first] = c.call.args as [string?]
        if (c.call.target === 'library') {
          result =
            c.call.member === 'getListOfGames'
              ? profile.gog.getListOfGames()
              : profile.gog.getGameInfo(first ?? '')
        } else {
          const game = profile.game(first ?? '')
          result =
            c.call.member === 'isNative' ? game.isNative() : game.getGameInfo()
        }
      } finally {
        restore()
      }
      writeOrCompareGolden(
        FAMILY,
        c.id,
        profile.normaliseValue(
          JSON.parse(
            JSON.stringify({
              family: FAMILY,
              case: c.id,
              platform: c.platform,
              call: c.call,
              seed: SEED,
              result: result ?? null,
              logs
            })
          ) as Record<string, unknown>
        )
      )
    },
    { platform: c.platform }
  )
}

describe('golden/facade: what the TS manager answers for the synchronous library members', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, FACADE_FLOOR)
    assertManifest(FAMILY, ids, FACADE_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, FACADE_FLOOR)
  })

  it('every case names its platform in its id', () => {
    for (const c of CASES) {
      expect(c.id.split('--')[1]).toBe(c.platform)
    }
  })
})
