/**
 * The nile facade oracle (92.3-04, 92.2-HANDOFF `## 92.3` item 4, D-13, D-18): what the deployed TypeScript `NileLibraryManager` and
 * `NileGame` answer for the synchronous reads the thin nile router will answer locally, recorded as `golden/facade/<case>.json` in
 * the `gamelib-nile` fixtures BEFORE the manager is deleted (92.3-16), so the router (92.3-09) can be held to the same answers over a
 * mirror seeded from the same library. It is the GOG precedent (92.1-07) carried to nile.
 *
 * The members: `NileLibraryManager.getGameInfo` (an installed hit, a not-installed hit, an untitled hit and a miss, whose two log
 * lines are part of the answer), `NileLibraryManager.getListOfGames` (seeded and empty), `NileGame.getGameInfo` (the hit and the
 * miss, whose empty sentinel and one error line are the answer) and `NileGame.isNative` (every host platform, for an installed
 * title and one the library does not hold: nile answers `isWindows` whatever the title).
 *
 * Every case runs the real `NileLibraryManager` and `NileGame` (`createNileCaseRig`) over a fresh fake HOME profile
 * (`withNileOracleProfile`, D-18). Nothing is mocked and nothing is spawned (the scripted runner has no steps, so a case that
 * reached it would fail); the logger spies only record. The library is seeded the way a boot leaves it: `library.json` and
 * `installed.json` on disk, the install records read, the in-memory library built from the two, and that list written to the
 * `nile_library` store, which is what `getListOfGames` reads. Every entry is synthetic (`example.invalid` art, synthetic ids and
 * titles, a path under the profile's home), so no account data is in a case.
 *
 * The golden shape is the GOG facade one, `{ family, case, platform, call, seed, result, logs }`:
 *   - `call`: `{ target: 'library' | 'game', member, args }`, what was asked;
 *   - `seed`: `{ libraryJson, installedJson, library }`, the two nile files and the in-memory list the profile was left with (the
 *     router test seeds its mirror from `library`; the files are what a miss re-reads);
 *   - `result`: what the member answered (`null` for `undefined`);
 *   - `logs`: every `backend/logger` line written, `{ level, prefix, text }`.
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest; the default compares, so editing a recorded case fails.
 */
import * as logger from 'backend/logger'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withNileOracleProfile,
  writeOrCompareGolden,
  type NileOracleProfile,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import { createNileCaseRig } from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  APP_A,
  APP_B,
  APP_C,
  APP_D,
  applySeed,
  inMemoryLibrary,
  installPathOf,
  installedRecord,
  libraryEntry
} from './libraryRig'
import type {
  NileInstallMetadataInfo,
  NileLibraryEntry
} from 'common/types/nile'

const FAMILY = 'facade'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const FACADE_FLOOR = 14

const HOSTS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const MISSING_APP = 'oracle-app-9999'

interface FileSeed {
  libraryJson: NileLibraryEntry[]
  installedJson: NileInstallMetadataInfo[]
}

/** An installed title, a title that is not installed, an untitled one (the `???` fallback) and an installed one with no library row. */
const FULL_SEED: FileSeed = {
  libraryJson: [
    libraryEntry(APP_A, 'Oracle App A', {
      background1: 'https://example.invalid/a/bg1.png',
      background2: 'https://example.invalid/a/bg2.png',
      logo: 'https://example.invalid/a/logo.png'
    }),
    libraryEntry(APP_B, 'Oracle: App B (Deluxe) & Friends!'),
    libraryEntry(APP_D, undefined, {
      background2: 'https://example.invalid/d/bg2.png'
    })
  ],
  installedJson: [
    installedRecord(APP_A, installPathOf('Oracle App A'), '1.0.0', 2048),
    installedRecord(APP_C, installPathOf('Oracle App C'), '2.1.0', 4096)
  ]
}

const EMPTY_SEED: FileSeed = { libraryJson: [], installedJson: [] }

interface FacadeCase {
  id: string
  platform: OraclePlatform
  seed: FileSeed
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
    id: 'library-getGameInfo--darwin--hit-installed',
    platform: 'darwin',
    seed: FULL_SEED,
    call: libraryCall('getGameInfo', APP_A)
  },
  {
    id: 'library-getGameInfo--darwin--hit-not-installed',
    platform: 'darwin',
    seed: FULL_SEED,
    call: libraryCall('getGameInfo', APP_B)
  },
  {
    id: 'library-getGameInfo--darwin--hit-untitled',
    platform: 'darwin',
    seed: FULL_SEED,
    call: libraryCall('getGameInfo', APP_D)
  },
  {
    id: 'library-getGameInfo--darwin--miss',
    platform: 'darwin',
    seed: FULL_SEED,
    call: libraryCall('getGameInfo', MISSING_APP)
  },
  {
    id: 'library-getListOfGames--darwin--seeded',
    platform: 'darwin',
    seed: FULL_SEED,
    call: libraryCall('getListOfGames')
  },
  {
    id: 'library-getListOfGames--darwin--empty',
    platform: 'darwin',
    seed: EMPTY_SEED,
    call: libraryCall('getListOfGames')
  },
  {
    id: 'game-getGameInfo--darwin--hit',
    platform: 'darwin',
    seed: FULL_SEED,
    call: gameCall('getGameInfo', APP_A)
  },
  {
    id: 'game-getGameInfo--darwin--miss-sentinel',
    platform: 'darwin',
    seed: FULL_SEED,
    call: gameCall('getGameInfo', MISSING_APP)
  },
  ...HOSTS.flatMap((platform) =>
    (
      [
        ['installed', APP_A],
        ['missing', MISSING_APP]
      ] as const
    ).map(([variant, appName]) => ({
      id: `game-isNative--${platform}--${variant}`,
      platform,
      seed: FULL_SEED,
      call: gameCall('isNative', appName)
    }))
  )
]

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
        logs.push({
          level,
          prefix,
          // An error logged with a stack carries frames that name this checkout and the Node version: only the message is recorded.
          text: (Array.isArray(text) ? text.map(String) : [String(text)]).map(
            (part) =>
              part
                .split('\n')
                .filter((line) => !/^\s+at /.test(line))
                .join('\n')
          )
        })
      })
  const spies = [
    spy('info', 'logInfo'),
    spy('warning', 'logWarning'),
    spy('error', 'logError')
  ]
  return { logs, restore: () => spies.forEach((s) => s.mockRestore()) }
}

/** Seeds the profile the way a boot leaves it and returns the in-memory list the router's mirror is seeded from. */
function seedProfile(
  profile: NileOracleProfile,
  rig: ReturnType<typeof createNileCaseRig>,
  seed: FileSeed
) {
  applySeed(profile, rig, {
    config: {
      'library.json': seed.libraryJson,
      'installed.json': seed.installedJson
    }
  })
  rig.manager.refreshInstalled()
  rig.manager.loadGamesInAccount()
  const library = structuredClone(inMemoryLibrary(rig.manager))
  rig.deps.stores.nile.libraryStore.set('library', structuredClone(library))
  return library
}

async function recordCase(c: FacadeCase): Promise<void> {
  await withNileOracleProfile(
    (profile) => {
      const rig = createNileCaseRig(profile, [])
      const library = seedProfile(profile, rig, c.seed)
      const { logs, restore } = spyOnLogs()
      let result: unknown
      try {
        const [first] = c.call.args as [string?]
        if (c.call.target === 'library') {
          result =
            c.call.member === 'getListOfGames'
              ? rig.manager.getListOfGames()
              : rig.manager.getGameInfo(first ?? '')
        } else {
          const game = rig.manager.getGame(first ?? '')
          result =
            c.call.member === 'isNative' ? game.isNative() : game.getGameInfo()
        }
      } finally {
        restore()
      }
      rig.runner.expectAllConsumed()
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
              seed: { ...c.seed, library },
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
