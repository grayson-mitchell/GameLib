/**
 * 92.2-21 (HANDOFF [92-21] collectKnownInstalls, [92-23] the census that replaces `removal.knownInstalls` and
 * `knownTitles`): the cross-store census of installed games, recorded from the deployed TypeScript as goldens the Rust
 * `gamelib_safety::census` replays.
 *
 * The inputs are the vectors of `knownInstalls.test.ts` (an installed game per store, a sideload with only an
 * executable, a Steam install in progress named by its breadcrumb, a resume-pending Steam entry with an install path,
 * a not-installed entry, the caller's own key, a store whose list throws, and every `titleForKnownKey` key), plus a few
 * shapes the test leaves open (a sideload executable at the root or with no folder, a breadcrumb with a trailing
 * separator or a dot segment, an empty install path, source order). Each case drives the real `collectKnownInstalls` or
 * `titleForKnownKey` over fake library managers; the golden records the sources (an ARRAY, so the order the TypeScript
 * walked them in is kept), the caller's own key, and what the TypeScript answered. `null` is "the list could not be
 * read". The expectations are never typed: `GAMELIB_WRITE_CENSUS_GOLDEN=1` records what the TypeScript did, and the
 * default compares.
 *
 * Goldens live in `src-tauri/crates/gamelib-safety/tests/fixtures/golden/census/`. The write/compare helpers are
 * 92.2-05's `goldenIo.ts`, driven with an explicit `mode` so its own `GAMELIB_WRITE_SIGNIN_GOLDEN` switch is not read.
 */
import { join } from 'path'
import type { Runner } from 'common/types'
import {
  collectKnownInstalls,
  titleForKnownKey
} from 'backend/safety/knownInstalls'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/signInProbe/__tests__/oracle/goldenIo'
import type {
  GoldenMode,
  GoldenOptions
} from 'backend/signInProbe/__tests__/oracle/goldenIo'

const FAMILY = 'census'
const MODE: GoldenMode =
  process.env.GAMELIB_WRITE_CENSUS_GOLDEN === '1' ? 'write' : 'compare'
const OPTIONS: GoldenOptions = {
  mode: MODE,
  root: join(
    __dirname,
    '..',
    '..',
    '..',
    '..',
    '..',
    'src-tauri',
    'crates',
    'gamelib-safety',
    'tests',
    'fixtures'
  )
}
/** The case count the family must keep (the MANIFEST floor equals it; the test carries its own copy). */
const CASE_FLOOR = 38

type Entry = Record<string, unknown> & { app_name: string }
type Source = { runner: Runner; games: Entry[] | 'throws' }
type DepsArg = Parameters<typeof collectKnownInstalls>[0]

const RUNNERS: Runner[] = ['legendary', 'gog', 'nile', 'sideload', 'steam']

/** One fake manager per source, in the order given; a `throws` source makes that manager's list unreadable. */
function managers(sources: Source[]): DepsArg {
  const library = Object.fromEntries(
    sources.map(({ runner, games }) => [
      runner,
      {
        getListOfGames: () => {
          if (games === 'throws') throw new Error('store unreadable')
          return games
        },
        getGame: (appName: string) => ({
          getGameInfo: () => ({
            title:
              games === 'throws'
                ? undefined
                : games.find((game) => game.app_name === appName)?.title
          })
        })
      }
    ])
  )
  return { libraryManagers: library } as unknown as DepsArg
}

/** The five stores in the usual order, the unnamed ones empty. */
function stores(lists: Partial<Record<Runner, Entry[] | 'throws'>>): Source[] {
  return RUNNERS.map((runner) => ({ runner, games: lists[runner] ?? [] }))
}

const installed = (
  app_name: string,
  install_path: string,
  title?: string
): Entry => ({
  app_name,
  ...(title === undefined ? {} : { title }),
  is_installed: true,
  install: { install_path }
})

const steamBreadcrumb = (app_name: string, install: object): Entry => ({
  app_name,
  is_installed: false,
  install
})

interface OracleCase {
  id: string
  /** `collectKnownInstalls` over `sources` (with `self`), or `titleForKnownKey` over `sources` for each `keys`. */
  fn: 'collectKnownInstalls' | 'titleForKnownKey'
  sources: Source[]
  self?: { runner: Runner; appName: string }
  keys?: string[]
}

const collect = (
  id: string,
  sources: Source[],
  self?: { runner: Runner; appName: string }
): OracleCase => ({ id, fn: 'collectKnownInstalls', sources, self })

const titles = (id: string, sources: Source[], keys: string[]): OracleCase => ({
  id,
  fn: 'titleForKnownKey',
  sources,
  keys
})

const exe = join('/sideload', 'Game', 'game.exe')
const half = { steamResumeInstalldir: 'Half Game' }
const lib = join('/lib', 'steamapps')

const TITLE_SOURCES = stores({
  steam: [installed('730', '/g/steam/730', 'Counter-Strike 2')],
  gog: [installed('777', '/g/gog/777', '')]
})

const cases: OracleCase[] = [
  collect(
    'one-installed-game-per-store',
    stores({
      legendary: [installed('epicA', '/g/epicA')],
      gog: [installed('gogA', '/g/gogA')],
      nile: [installed('nileA', '/g/nileA')],
      sideload: [
        { app_name: 'sideA', is_installed: true, install: { executable: exe } }
      ],
      steam: [installed('730', '/g/steam/730')]
    })
  ),
  collect(
    'skips-not-installed-and-no-usable-path',
    stores({
      legendary: [
        { app_name: 'owned', is_installed: false, install: {} },
        { ...installed('stale', '/g/stale'), is_installed: false },
        { app_name: 'blank', is_installed: true, install: { install_path: '' } }
      ],
      gog: [installed('ok', '/g/ok')]
    })
  ),
  collect(
    'steam-breadcrumb-names-the-in-progress-folder',
    stores({
      steam: [
        steamBreadcrumb('730', {
          steamResumePending: true,
          steamResumeTargetSteamappsDir: lib,
          ...half
        })
      ]
    })
  ),
  collect(
    'steam-breadcrumb-without-the-pending-flag',
    stores({
      steam: [
        steamBreadcrumb('730', {
          steamResumeTargetSteamappsDir: lib,
          ...half
        })
      ]
    })
  ),
  collect(
    'steam-resume-pending-uses-install-path',
    stores({
      steam: [
        steamBreadcrumb('731', {
          steamResumePending: true,
          install_path: '/g/steam/731'
        })
      ]
    })
  ),
  collect(
    'steam-stale-install-path-is-skipped',
    stores({
      steam: [steamBreadcrumb('732', { install_path: '/g/stale' })]
    })
  ),
  collect(
    'steam-resume-pending-false-with-install-path-is-skipped',
    stores({
      steam: [
        steamBreadcrumb('732', {
          steamResumePending: false,
          install_path: '/g/stale'
        })
      ]
    })
  ),
  collect(
    'steam-breadcrumb-under-the-callers-own-key-is-excluded',
    stores({
      steam: [
        steamBreadcrumb('730', {
          steamResumeTargetSteamappsDir: lib,
          ...half
        })
      ]
    }),
    { runner: 'steam', appName: '730' }
  ),
  collect(
    'steam-breadcrumb-beats-the-install-path',
    stores({
      steam: [
        steamBreadcrumb('730', {
          steamResumePending: true,
          steamResumeTargetSteamappsDir: lib,
          ...half,
          install_path: '/g/other'
        })
      ]
    })
  ),
  collect(
    'steam-breadcrumb-with-an-empty-installdir-falls-back',
    stores({
      steam: [
        steamBreadcrumb('730', {
          steamResumePending: true,
          steamResumeTargetSteamappsDir: lib,
          steamResumeInstalldir: '',
          install_path: '/g/steam/730'
        })
      ]
    })
  ),
  collect(
    'steam-breadcrumb-with-an-empty-target-is-skipped',
    stores({
      steam: [
        steamBreadcrumb('730', {
          steamResumeTargetSteamappsDir: '',
          ...half
        })
      ]
    })
  ),
  collect(
    'steam-breadcrumb-target-with-a-trailing-separator',
    stores({
      steam: [
        steamBreadcrumb('730', {
          steamResumeTargetSteamappsDir: `${lib}/`,
          ...half
        })
      ]
    })
  ),
  collect(
    'steam-breadcrumb-installdir-with-a-trailing-separator',
    stores({
      steam: [
        steamBreadcrumb('730', {
          steamResumeTargetSteamappsDir: lib,
          steamResumeInstalldir: 'Half Game/'
        })
      ]
    })
  ),
  collect(
    'steam-breadcrumb-installdir-with-a-dot-segment',
    stores({
      steam: [
        steamBreadcrumb('730', {
          steamResumeTargetSteamappsDir: lib,
          steamResumeInstalldir: '../Other Game'
        })
      ]
    })
  ),
  collect(
    'installed-steam-entry-ignores-the-breadcrumb',
    stores({
      steam: [
        {
          app_name: '730',
          is_installed: true,
          install: {
            install_path: '/g/steam/730',
            steamResumeTargetSteamappsDir: lib,
            ...half
          }
        }
      ]
    })
  ),
  collect(
    'installed-non-steam-entry-ignores-the-breadcrumb',
    stores({
      gog: [
        {
          app_name: '1',
          is_installed: true,
          install: {
            steamResumeTargetSteamappsDir: lib,
            ...half
          }
        }
      ],
      legendary: [
        steamBreadcrumb('2', {
          steamResumePending: true,
          steamResumeTargetSteamappsDir: lib,
          ...half
        })
      ]
    })
  ),
  collect(
    'non-sideload-entry-with-only-an-executable-is-skipped',
    stores({
      steam: [
        {
          app_name: '1',
          is_installed: true,
          install: { executable: '/x/game.exe' }
        }
      ],
      gog: [
        {
          app_name: '2',
          is_installed: true,
          install: { executable: '/x/game.exe' }
        }
      ]
    })
  ),
  collect(
    'sideload-install-path-wins-over-the-executable',
    stores({
      sideload: [
        {
          app_name: 'sideA',
          is_installed: true,
          install: { install_path: '/g/side', executable: exe }
        }
      ]
    })
  ),
  collect(
    'sideload-empty-install-path-falls-to-the-executable',
    stores({
      sideload: [
        {
          app_name: 'sideA',
          is_installed: true,
          install: { install_path: '', executable: exe }
        }
      ]
    })
  ),
  collect(
    'sideload-executable-at-the-root',
    stores({
      sideload: [
        {
          app_name: 'sideA',
          is_installed: true,
          install: { executable: '/game.exe' }
        }
      ]
    })
  ),
  collect(
    'sideload-bare-executable-name',
    stores({
      sideload: [
        {
          app_name: 'sideA',
          is_installed: true,
          install: { executable: 'game.exe' }
        }
      ]
    })
  ),
  collect(
    'sideload-executable-with-a-trailing-separator',
    stores({
      sideload: [
        {
          app_name: 'sideA',
          is_installed: true,
          install: { executable: '/sideload/Game/bin/' }
        }
      ]
    })
  ),
  collect(
    'sideload-with-neither-path-nor-executable',
    stores({
      sideload: [{ app_name: 'sideA', is_installed: true, install: {} }]
    })
  ),
  collect(
    'self-key-excluded-and-the-same-app-name-under-another-runner-kept',
    stores({
      gog: [installed('42', '/g/gog42')],
      steam: [installed('42', '/g/steam42')]
    }),
    { runner: 'gog', appName: '42' }
  ),
  collect(
    'self-key-that-matches-nothing-excludes-nothing',
    stores({ gog: [installed('42', '/g/gog42')] }),
    { runner: 'gog', appName: '43' }
  ),
  collect(
    'two-games-in-one-store-keep-their-order',
    stores({
      gog: [installed('b', '/g/b'), installed('a', '/g/a')]
    })
  ),
  collect('source-order-is-the-walk-order', [
    { runner: 'steam', games: [installed('730', '/g/steam/730')] },
    { runner: 'gog', games: [installed('gogA', '/g/gogA')] },
    { runner: 'legendary', games: [installed('epicA', '/g/epicA')] }
  ]),
  collect(
    'a-store-whose-list-throws-answers-null',
    stores({ legendary: [installed('a', '/g/a')], nile: 'throws' })
  ),
  collect(
    'a-store-whose-list-throws-answers-null-even-when-it-comes-first',
    stores({ legendary: 'throws', nile: [installed('a', '/g/a')] })
  ),
  collect(
    'every-store-throws-answers-null',
    RUNNERS.map((runner) => ({ runner, games: 'throws' }))
  ),
  collect(
    'a-throwing-store-answers-null-with-a-self-key',
    stores({ steam: 'throws', gog: [installed('42', '/g/gog42')] }),
    { runner: 'gog', appName: '42' }
  ),
  collect('nothing-installed-answers-an-empty-list', stores({})),
  collect('no-sources-answers-an-empty-list', []),
  titles('title-maps-a-key-back-to-the-title', TITLE_SOURCES, ['steam:730']),
  titles('title-falls-back-to-the-app-name', TITLE_SOURCES, [
    'gog:555',
    'gog:777'
  ]),
  titles('title-keeps-colons-inside-the-app-name', TITLE_SOURCES, [
    'sideload:a:b'
  ]),
  titles('title-of-an-unparseable-or-unknown-key-is-undefined', TITLE_SOURCES, [
    '',
    'nocolon',
    ':x',
    'steam:',
    'epic:1',
    'constructor:1'
  ]),
  titles(
    'title-of-a-runner-with-no-source-is-undefined',
    [{ runner: 'steam', games: [installed('730', '/g/steam/730', 'CS')] }],
    ['steam:730', 'gog:1']
  )
]

function run(oracle: OracleCase): unknown {
  const deps = managers(oracle.sources)
  const head = {
    family: FAMILY,
    case: oracle.id,
    fn: oracle.fn,
    inputSource: 'ts-test-vector',
    sources: oracle.sources
  }
  if (oracle.fn === 'collectKnownInstalls') {
    return {
      ...head,
      self: oracle.self ?? null,
      result: collectKnownInstalls(deps, oracle.self)
    }
  }
  return {
    ...head,
    titles: (oracle.keys ?? []).map((key) => ({
      key,
      title: titleForKnownKey(deps, key) ?? null
    }))
  }
}

describe('census goldens (knownInstalls)', () => {
  const ids = cases.map((c) => c.id)

  it('has cases at or above the floor, and the MANIFEST agrees', () => {
    assertManifest(FAMILY, ids, CASE_FLOOR, OPTIONS)
    syncManifest(FAMILY, ids, CASE_FLOOR, OPTIONS)
  })

  it('fails the floor guard for an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, CASE_FLOOR, OPTIONS)
  })

  it.each(cases.map((c) => [c.id, c] as const))('%s', (_id, oracle) => {
    writeOrCompareGolden(FAMILY, oracle.id, run(oracle), OPTIONS)
  })
})
