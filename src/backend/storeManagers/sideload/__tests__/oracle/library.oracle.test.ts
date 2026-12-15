/**
 * The sideload library oracle (92.2-12, D-13): what the deployed `SideloadLibraryManager` does, recorded as
 * `golden/library/<case>.json` in the `gamelib-sideload` fixtures. 92.2-14 builds the crate against these bytes.
 *
 * Every case drives the real manager (and, for the lookups, the real `SideloadGame`) over a fresh fake HOME profile
 * (`withNileOracleProfile`, D-18), the real `sideloadedStore` rooted in it, and the scripted transport of
 * `nileOracle/scriptedRunner.ts`. Nothing is spawned and no module is mocked. A Rust channel the entry reaches (the shortcut
 * add `addNewApp` starts for a new game) answers a labelled synthetic reply (D-05) and is recorded in `rust`.
 *
 * Golden shape: the nile one (`family, case, platform, entry, input, reply, runnerCalls, delivered, result, rust`) plus
 * `emits` (the frames sent to the renderer), `state` (`library`: the `games` the store holds after, `notified`) and `log`
 * (`LEVEL prefix: message`). Case ids are `<what>--<platform>`.
 *
 * Quirk recorded as it is (D-13): `addNewApp` starts the shortcut add BEFORE it writes the new game into the store, and the
 * add reads the game at that moment, so the `shortcuts_add` request carries the library's empty sentinel (no app name, an
 * empty title) for a game that is new.
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withNileOracleProfile,
  writeOrCompareGolden,
  type NileOracleProfile,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import { nileGolden, settle } from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  createSideloadCaseRig,
  sideloadEntry,
  type SideloadCaseRig
} from 'backend/testUtils/nileOracle/sideloadRig'
import type { SideloadGameInfo } from 'common/types/sideload'
import { RUST_SHORTCUTS_ADD } from 'common/types/sidecarTransport'

const FAMILY = 'library'
const CRATE = 'gamelib-sideload' as const
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 30

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const SYNTHETIC_SHORTCUTS =
  'synthetic: Rust answers the shortcut add with its result record (D-05); 92.2-14 owns the real shortcuts call'

interface LibraryCase {
  id: string
  platform: OraclePlatform
  entry: string
  quirk?: string
  /** The entries the store holds before the case. */
  library?: (profile: NileOracleProfile) => SideloadGameInfo[]
  /** Writes what the case needs on disk. */
  prepare?: (profile: NileOracleProfile) => void
  /** What the case was given, for the golden. */
  input: (profile: NileOracleProfile) => Record<string, unknown>
  drive(rig: SideloadCaseRig, profile: NileOracleProfile): Promise<unknown>
}

const everywhere = (
  variant: string,
  build: (platform: OraclePlatform) => Omit<LibraryCase, 'id' | 'platform'>
): LibraryCase[] =>
  PLATFORMS.map((platform) => ({
    id: `${variant}--${platform}`,
    platform,
    ...build(platform)
  }))

/** The platform name an install of each host carries. */
const installPlatform = (platform: OraclePlatform): string =>
  ({ darwin: 'Mac', linux: 'linux', win32: 'Windows' })[platform]

const addNew = (
  profile: NileOracleProfile,
  platform: OraclePlatform,
  more: Partial<SideloadGameInfo> = {}
): SideloadGameInfo => {
  const { entry } = sideloadEntry(profile, {
    platform: installPlatform(platform),
    executable:
      platform === 'win32' ? 'Games/Oracle/game.exe' : 'Games/Oracle/game'
  })
  return { ...entry, ...more }
}

const SENTINEL_QUIRK =
  'addNewApp starts the shortcut add before it stores the game, so the shortcuts_add request carries the empty sentinel (no app name, an empty title)'

const addNewApp =
  (
    gameInfo: (
      profile: NileOracleProfile,
      p: OraclePlatform
    ) => SideloadGameInfo
  ) =>
  (platform: OraclePlatform) => ({
    entry: 'SideloadLibraryManager.addNewApp',
    quirk: SENTINEL_QUIRK,
    input: (profile: NileOracleProfile) => ({
      gameInfo: gameInfo(profile, platform)
    }),
    drive: (rig: SideloadCaseRig, profile: NileOracleProfile) =>
      settle(async () => {
        rig.manager.addNewApp(gameInfo(profile, platform))
        await rig.settle()
      })
  })

/** One inert op: it only logs "not implemented" and answers its neutral value. */
const inertOp = (
  variant: string,
  call: (rig: SideloadCaseRig) => unknown
): LibraryCase => ({
  id: `${variant}--darwin`,
  platform: 'darwin',
  entry: `SideloadLibraryManager.${variant.replace(/-([a-z])/g, (_m, c: string) => c.toUpperCase())}`,
  input: () => ({}),
  drive: (rig) => settle(() => Promise.resolve(call(rig)))
})

const TWO_ENTRIES = (profile: NileOracleProfile): SideloadGameInfo[] => [
  sideloadEntry(profile, {
    appName: 'sideload-first',
    title: 'First Game',
    executable: 'Games/First/first.exe'
  }).entry,
  sideloadEntry(profile, {
    appName: 'sideload-second',
    title: 'Second Game',
    platform: 'Browser',
    browserUrl: 'https://example.invalid/play'
  }).entry
]

const CASES: LibraryCase[] = [
  // addNewApp: a new game, every field the manager builds.
  ...everywhere('add-new-app', (platform) =>
    addNewApp((profile, p) => addNew(profile, p))(platform)
  ),
  // A browser game: no executable, `canRunOffline` false.
  ...everywhere('add-new-app-browser', (platform) =>
    addNewApp((profile) => ({
      ...sideloadEntry(profile, {
        platform: 'Browser',
        browserUrl: 'https://example.invalid/play'
      }).entry,
      customUserAgent: 'OracleAgent/1.0',
      launchFullScreen: true,
      description: 'A synthetic browser game'
    }))(platform)
  ),
  // `is_installed` false is kept; omitted it defaults to true.
  ...everywhere('add-new-app-not-installed', (platform) =>
    addNewApp((profile, p) => addNew(profile, p, { is_installed: false }))(
      platform
    )
  ),
  ...everywhere('add-new-app-installed-omitted', (platform) =>
    addNewApp((profile, p) => {
      const info = addNew(profile, p) as Partial<SideloadGameInfo>
      delete info.is_installed
      return info as SideloadGameInfo
    })(platform)
  ),
  // The game is already in the store: its entry is edited in place and no shortcut add starts.
  ...everywhere('add-new-app-existing', (platform) => ({
    ...addNewApp((profile, p) =>
      addNew(profile, p, { title: 'Renamed Oracle', description: 'edited' })
    )(platform),
    quirk: undefined,
    library: (profile) => [
      ...TWO_ENTRIES(profile),
      {
        ...addNew(profile, platform),
        title: 'Old Title',
        art_logo: 'https://example.invalid/kept-logo.png'
      } as SideloadGameInfo
    ]
  })),
  // A macOS app bundle's executable is the first file in Contents/MacOS, on macOS only.
  ...(['darwin', 'linux'] as const).map(
    (platform): LibraryCase => ({
      id: `add-new-app-mac-bundle--${platform}`,
      platform,
      entry: 'SideloadLibraryManager.addNewApp',
      prepare: (profile) => {
        const dir = join(
          profile.home,
          'Applications',
          'Oracle.app',
          'Contents',
          'MacOS'
        )
        mkdirSync(dir, { recursive: true })
        writeFileSync(join(dir, 'OracleBin'), '')
      },
      input: (profile) => ({ gameInfo: bundleInfo(profile) }),
      drive: (rig, profile) =>
        settle(async () => {
          rig.manager.addNewApp(bundleInfo(profile))
          await rig.settle()
        })
    })
  ),
  {
    id: 'add-new-app-mac-bundle-empty--darwin',
    platform: 'darwin',
    entry: 'SideloadLibraryManager.addNewApp',
    prepare: (profile) => {
      mkdirSync(
        join(profile.home, 'Applications', 'Oracle.app', 'Contents', 'MacOS'),
        {
          recursive: true
        }
      )
    },
    input: (profile) => ({ gameInfo: bundleInfo(profile) }),
    drive: (rig, profile) =>
      settle(async () => {
        rig.manager.addNewApp(bundleInfo(profile))
        await rig.settle()
      })
  },
  // A bundle whose Contents/MacOS is missing: readdirSync throws and the entry is not stored.
  {
    id: 'add-new-app-mac-bundle-missing--darwin',
    platform: 'darwin',
    entry: 'SideloadLibraryManager.addNewApp',
    input: (profile) => ({ gameInfo: bundleInfo(profile) }),
    drive: (rig, profile) =>
      settle(async () => {
        rig.manager.addNewApp(bundleInfo(profile))
        await rig.settle()
      })
  },
  // The shortcut add rejects: the warning is logged and the entry is stored anyway.
  {
    id: 'add-new-app-shortcuts-reject--linux',
    platform: 'linux',
    entry: 'SideloadLibraryManager.addNewApp',
    input: (profile) => ({
      gameInfo: addNew(profile, 'linux'),
      shortcuts: 'rejects'
    }),
    drive: (rig, profile) =>
      settle(async () => {
        rig.manager.addNewApp(addNew(profile, 'linux'))
        await rig.settle()
      })
  },
  // The lookups.
  {
    id: 'get-game-info--darwin',
    platform: 'darwin',
    entry: 'SideloadLibraryManager.getGameInfo',
    input: () => ({}),
    drive: (rig) => settle(() => Promise.resolve(rig.manager.getGameInfo()))
  },
  {
    id: 'game-get-game-info-hit--linux',
    platform: 'linux',
    entry: 'SideloadGame.getGameInfo',
    library: TWO_ENTRIES,
    input: () => ({ appName: 'sideload-first' }),
    drive: (rig) =>
      settle(() =>
        Promise.resolve(rig.manager.getGame('sideload-first').getGameInfo())
      )
  },
  {
    id: 'game-get-game-info-miss--linux',
    platform: 'linux',
    entry: 'SideloadGame.getGameInfo',
    library: TWO_ENTRIES,
    input: () => ({ appName: 'sideload-unknown' }),
    drive: (rig) =>
      settle(() =>
        Promise.resolve(rig.manager.getGame('sideload-unknown').getGameInfo())
      )
  },
  ...(['darwin', 'win32'] as const).map(
    (platform): LibraryCase => ({
      id: `list-of-games-empty--${platform}`,
      platform,
      entry: 'SideloadLibraryManager.getListOfGames',
      input: () => ({}),
      drive: (rig) =>
        settle(() => Promise.resolve(rig.manager.getListOfGames()))
    })
  ),
  ...(['darwin', 'linux', 'win32'] as const).map(
    (platform): LibraryCase => ({
      id: `list-of-games--${platform}`,
      platform,
      entry: 'SideloadLibraryManager.getListOfGames',
      library: TWO_ENTRIES,
      input: () => ({}),
      drive: (rig) =>
        settle(() => Promise.resolve(rig.manager.getListOfGames()))
    })
  ),
  // The inert operations.
  inertOp('refresh', (rig) => rig.manager.refresh()),
  inertOp('list-updateable-games', (rig) => rig.manager.listUpdateableGames()),
  inertOp('run-runner-command', (rig) => rig.manager.runRunnerCommand()),
  inertOp('change-game-install-path', (rig) =>
    rig.manager.changeGameInstallPath()
  ),
  inertOp('get-install-info', (rig) => rig.manager.getInstallInfo()),
  inertOp('change-version-pinned-status', (rig) =>
    rig.manager.changeVersionPinnedStatus()
  ),
  inertOp('install-state', (rig) => rig.manager.installState()),
  inertOp('get-launch-options', (rig) => rig.manager.getLaunchOptions())
]

function bundleInfo(profile: NileOracleProfile): SideloadGameInfo {
  return {
    ...sideloadEntry(profile, {
      platform: 'Mac',
      absoluteExecutable: join(profile.home, 'Applications', 'Oracle.app')
    }).entry
  }
}

const caseIds = CASES.map((c) => c.id)

describe('golden/library', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withNileOracleProfile(
      async (profile) => {
        c.prepare?.(profile)
        const rig = await createSideloadCaseRig(profile, {
          library: c.library?.(profile),
          channels: {
            [RUST_SHORTCUTS_ADD]: () => {
              if (c.id.startsWith('add-new-app-shortcuts-reject')) {
                throw new Error('synthetic: the shortcut add failed')
              }
              return {
                written: [],
                failed: [],
                refused: false,
                existsAfter: false
              }
            }
          }
        })
        try {
          const result = await c.drive(rig, profile)
          await rig.settle()
          const observed = rig.observed() as {
            notified: unknown[]
            logs: Array<{ level: string; prefix: string | null; text: string }>
          }
          writeOrCompareGolden(
            FAMILY,
            c.id,
            nileGolden(
              profile,
              rig.caseRig,
              {
                family: FAMILY,
                caseId: c.id,
                entry: c.entry,
                input: {
                  ...c.input(profile),
                  ...(c.library ? { library: c.library(profile) } : {}),
                  ...(c.quirk ? { quirk: c.quirk } : {}),
                  replyNote: SYNTHETIC_SHORTCUTS
                }
              },
              result,
              {
                emits: true,
                state: { library: rig.library(), notified: observed.notified },
                log: observed.logs.map(
                  (l) =>
                    `${l.level.toUpperCase()} ${l.prefix ?? '-'}: ${l.text}`
                )
              }
            ),
            { crate: CRATE }
          )
        } finally {
          rig.restore()
        }
      },
      { platform: c.platform }
    )
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, CASE_FLOOR, {}, { crate: CRATE })
    assertManifest(FAMILY, caseIds, CASE_FLOOR, { crate: CRATE })
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, CASE_FLOOR)
  })
})
