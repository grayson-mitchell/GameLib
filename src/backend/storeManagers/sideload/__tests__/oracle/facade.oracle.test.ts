/**
 * The sideload facade oracle (92.3-04, 92.2-HANDOFF `## 92.3` item 4, Decision F, D-13, D-18): what the deployed TypeScript
 * `SideloadLibraryManager` and `SideloadGame` answer for the synchronous reads the thin sideload router will answer from the
 * read-only `sideloadedStore` view (Rust `gamelib-sideload` is the sole writer), recorded as `golden/facade/<case>.json` in the
 * `gamelib-sideload` fixtures BEFORE the manager is deleted (92.3-18), so the router (92.3-09) can be held to the same answers.
 * It is the GOG precedent (92.1-07) carried to sideload.
 *
 * The members: `SideloadLibraryManager.getGameInfo` (it ignores its argument: it logs one "not implemented" warning and answers
 * the empty sentinel for every title), `SideloadLibraryManager.getListOfGames` (seeded and empty), `SideloadGame.getGameInfo` (a
 * Windows hit, a browser hit and a miss, which answers an empty object, not the sentinel) and `SideloadGame.isNative` (every host
 * platform over every install platform: a browser game is native everywhere, `Windows` only on a Windows host, `Mac` only on a
 * Mac host, `linux` only on a Linux host).
 *
 * Not recorded: `SideloadGame.isNative` for a title the store lacks. The TypeScript destructures `install.platform` from the empty
 * object and throws a `TypeError` whose text is the Node version's, not the manager's (92.3 fixes that read as it ports it,
 * Decision I), so there is no stable answer to hold the router to.
 *
 * Every case runs the real manager and game (`createSideloadCaseRig`) over a fresh fake HOME profile (`withNileOracleProfile`,
 * D-18) and the real `sideloadedStore` rooted in it. Nothing is mocked and nothing is spawned; the logger spies only record. The
 * store is seeded with synthetic rows (synthetic ids and titles, `example.invalid` art, executable paths under the profile's home,
 * none written to disk: these reads never touch the file system), so no account data and no real path is in a case.
 *
 * The golden shape is the GOG facade one, `{ family, case, platform, call, seed, result, logs }`:
 *   - `call`: `{ target: 'library' | 'game', member, args }`, what was asked;
 *   - `seed`: `{ library }`, the `games` the store was seeded with (the router test seeds its read-only view from the same list);
 *   - `result`: what the member answered (`null` for `undefined`);
 *   - `logs`: every `backend/logger` line written, `{ level, prefix, text }`.
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest (the sideload oracles share the nile harness); the default
 * compares, so editing a recorded case fails.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withNileOracleProfile,
  writeOrCompareGolden,
  type NileOracleProfile,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import type { SideloadGameInfo } from 'common/types/sideload'
import { createSideloadCaseRig, sideloadEntry } from './sideloadRig'

const FAMILY = 'facade'
const CRATE = 'gamelib-sideload' as const
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const FACADE_FLOOR = 18

const HOSTS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const WINDOWS_APP = 'sideload-facade-windows'
const MAC_APP = 'sideload-facade-mac'
const LINUX_APP = 'sideload-facade-linux'
const BROWSER_APP = 'sideload-facade-browser'
const MISSING_APP = 'sideload-facade-missing'

/** A Windows install, a Mac install, a Linux install and a browser game, as `addNewApp` stores them. */
function seedLibrary(profile: NileOracleProfile): SideloadGameInfo[] {
  return [
    sideloadEntry(profile, {
      appName: WINDOWS_APP,
      title: 'Facade Windows',
      platform: 'Windows',
      executable: 'Games/Facade Windows/game.exe'
    }).entry,
    sideloadEntry(profile, {
      appName: MAC_APP,
      title: 'Facade Mac',
      platform: 'Mac',
      executable: 'Games/Facade Mac/game.app/Contents/MacOS/game'
    }).entry,
    sideloadEntry(profile, {
      appName: LINUX_APP,
      title: 'Facade Linux',
      platform: 'linux',
      executable: 'Games/Facade Linux/game'
    }).entry,
    {
      ...sideloadEntry(profile, {
        appName: BROWSER_APP,
        title: 'Facade Browser',
        platform: 'Browser',
        browserUrl: 'https://example.invalid/facade-browser'
      }).entry
    }
  ]
}

interface FacadeCase {
  id: string
  platform: OraclePlatform
  /** The store holds the seeded games (false: it is empty, as before the first sideload). */
  seeded: boolean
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
    id: 'library-getGameInfo--darwin--not-implemented-sentinel',
    platform: 'darwin',
    seeded: true,
    call: libraryCall('getGameInfo', WINDOWS_APP)
  },
  {
    id: 'library-getListOfGames--darwin--seeded',
    platform: 'darwin',
    seeded: true,
    call: libraryCall('getListOfGames')
  },
  {
    id: 'library-getListOfGames--darwin--empty',
    platform: 'darwin',
    seeded: false,
    call: libraryCall('getListOfGames')
  },
  {
    id: 'game-getGameInfo--darwin--hit-windows',
    platform: 'darwin',
    seeded: true,
    call: gameCall('getGameInfo', WINDOWS_APP)
  },
  {
    id: 'game-getGameInfo--darwin--hit-browser',
    platform: 'darwin',
    seeded: true,
    call: gameCall('getGameInfo', BROWSER_APP)
  },
  {
    id: 'game-getGameInfo--darwin--miss',
    platform: 'darwin',
    seeded: true,
    call: gameCall('getGameInfo', MISSING_APP)
  },
  ...HOSTS.flatMap((platform) =>
    (
      [
        ['windows-install', WINDOWS_APP],
        ['mac-install', MAC_APP],
        ['linux-install', LINUX_APP],
        ['browser-install', BROWSER_APP]
      ] as const
    ).map(([variant, appName]) => ({
      id: `game-isNative--${platform}--${variant}`,
      platform,
      seeded: true,
      call: gameCall('isNative', appName)
    }))
  )
]

async function recordCase(c: FacadeCase): Promise<void> {
  await withNileOracleProfile(
    async (profile) => {
      const library = c.seeded ? seedLibrary(profile) : []
      const rig = await createSideloadCaseRig(profile, { library })
      // Lines logged while the rig was built are not the member's.
      rig.logs.splice(0)
      let result: unknown
      try {
        const [first] = c.call.args as [string?]
        if (c.call.target === 'library') {
          result =
            c.call.member === 'getListOfGames'
              ? rig.manager.getListOfGames()
              : rig.manager.getGameInfo()
        } else {
          const game = rig.manager.getGame(first ?? '')
          result =
            c.call.member === 'isNative' ? game.isNative() : game.getGameInfo()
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
                seed: { library },
                result: result ?? null,
                logs: rig.logs
              })
            ) as Record<string, unknown>
          ),
          { crate: CRATE }
        )
      } finally {
        rig.restore()
      }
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
    syncManifest(FAMILY, ids, FACADE_FLOOR, {}, { crate: CRATE })
    assertManifest(FAMILY, ids, FACADE_FLOOR, { crate: CRATE })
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
