/**
 * The game oracle (98-10): drives the real game-details registrations over the production library managers for every case and records,
 * or compares, the golden the Rust port replays. `GAMELIB_WRITE_GAME_GOLDEN=1` records; the default run compares, so a hand edit of a
 * golden or a change in the TypeScript fails here.
 *
 * Eight channels: `getGameInfo`, `getExtraInfo`, `getInstallInfo`, `getLaunchOptions`, `isGameAvailable`, `changeInstallPath`,
 * `changeGameVersionPinnedStatus` and `isNative`. 98-10 ports `getGameInfo` (its TypeScript is deleted, so its goldens are FROZEN below);
 * 98-11 and 98-12 port the rest and freeze theirs the same way.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import i18next from 'i18next'
import {
  assertGameManifest,
  GAME_CHANNELS,
  productionLibrary,
  runGameCase,
  syncGameManifest,
  writeOrCompareGameGolden,
  type GameCase,
  type GameChannel,
  type HostOs,
  type RunnerWord,
  type Scenario,
  type TreeEntry
} from '../harness'
import { GogRouterLibrary } from 'backend/storeManagers/gog/router/gogRouterLibrary'
import { LegendaryRouterLibrary } from 'backend/storeManagers/legendary/router/legendaryRouterLibrary'
import { NileRouterLibrary } from 'backend/storeManagers/nile/router/nileRouterLibrary'
import { SideloadRouterLibrary } from 'backend/storeManagers/sideload/router/sideloadRouterLibrary'
import SteamLibraryManager from 'backend/storeManagers/steam/library'

// The real i18next, not the project's echo automock: `getLaunchOptions` translates `gamepage:launch.default`.
jest.unmock('i18next')

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 130

const APP: Record<RunnerWord, string> = {
  legendary: 'LegendaryApp',
  gog: '1207658930',
  nile: 'amzn1.adg.product.OracleApp',
  sideload: 'SideloadApp',
  steam: '220'
}

const GAME_DIR = '{root}/game'
const GAME_TREE: TreeEntry[] = [{ path: 'game', type: 'dir' }]
const RUN_TREE: TreeEntry[] = [
  { path: 'game', type: 'dir' },
  { path: 'game/run.sh', type: 'file' }
]

const entry = (
  runner: RunnerWord,
  over: Record<string, unknown> = {}
): Record<string, unknown> => ({
  runner,
  app_name: APP[runner],
  title: `The ${runner} game`,
  art_cover: 'https://example.invalid/cover.png',
  art_square: 'https://example.invalid/square.png',
  install: {},
  is_installed: false,
  canRunOffline: true,
  ...over
})

const installedAt = (
  runner: RunnerWord,
  platform: string,
  over: Record<string, unknown> = {}
): Record<string, unknown> =>
  entry(runner, {
    is_installed: true,
    install: { install_path: GAME_DIR, platform, ...over }
  })

/** A Steam metadata entry whose depot signal was captured, so reading the entry starts no enrichment. */
const CAPTURED = { platformsCaptured: true, is_windows_native: true }

const attachOk = { transform: 'override-title' } as const
const attachFails = { error: 'overrides are down' } as const

/** One scenario seeding the named runner's inputs. */
const seeded = (
  runner: RunnerWord,
  entries: Record<string, unknown>[],
  rest: Scenario = {}
): Scenario => {
  switch (runner) {
    case 'legendary':
      return { legendary: { games: entries }, ...rest }
    case 'gog':
      return { gog: entries, ...rest }
    case 'nile':
      return { nile: entries, ...rest }
    case 'sideload':
      return { sideload: entries, ...rest }
    case 'steam':
      return {
        steam: { library: entries, metadata: { [APP.steam]: CAPTURED } },
        ...rest
      }
  }
}

const RUNNERS: RunnerWord[] = ['legendary', 'gog', 'nile', 'sideload', 'steam']

// ── getGameInfo (FROZEN) ───────────────────────────────────────────────────────────────────────────────────────────────────────────
// Phase 98 (98-10): `getGameInfo` is served by Rust and its TypeScript (`gamedetails/dispatch.ts getGameInfo`, the registration, the zod
// entry) is deleted, so the recorder can no longer drive it. The goldens recorded from it stay, byte for byte, under
// `golden/game/getGameInfo`; `gamelib-app/tests/golden_game.rs` replays every one through the Rust shaping. This table is the frozen
// list of their ids: the manifest check still counts them, and a golden cannot be added, dropped or renamed without this list changing.
const FROZEN_IDS: Partial<Record<GameChannel, readonly string[]>> = {
  getGameInfo: [
    'gog-absent-reads-the-miss-stub',
    'gog-present-attach-fails',
    'gog-present-attach-ok',
    'legendary-in-account-not-loaded',
    'legendary-not-in-account',
    'legendary-present-attach-answers-null',
    'legendary-present-attach-fails',
    'legendary-present-attach-ok',
    'nile-absent-reads-the-miss-stub',
    'nile-present-attach-ok',
    'sideload-absent-is-empty',
    'sideload-present-attach-fails',
    'sideload-present-attach-ok',
    'steam-absent-is-empty',
    'steam-delisted-starts-no-enrichment',
    'steam-enrichment-rejects-never-blocks',
    'steam-no-art-starts-enrichment',
    'steam-platforms-never-captured-starts-enrichment',
    'steam-present-attach-fails',
    'steam-present-complete',
    'steam-residue-metadata-starts-enrichment'
  ]
}

// ── getExtraInfo ───────────────────────────────────────────────────────────────────────────────────────────────────────────────────
const extraCase = (
  id: string,
  description: string,
  runner: RunnerWord,
  scenario: Scenario
): GameCase => ({
  id,
  description,
  channel: 'getExtraInfo',
  runner,
  args: [APP[runner], runner],
  scenario
})

const EXTRA = {
  reqs: [{ title: 'Minimum', minimum: '1 GB', recommended: '2 GB' }],
  about: { description: 'About text', shortDescription: 'Short' },
  storeUrl: 'https://example.invalid/store'
}

const EXTRA_INFO_CASES: GameCase[] = [
  extraCase(
    'legendary-not-in-account',
    'a title the account does not hold answers null (the fast path)',
    'legendary',
    { legendary: { games: [], allGames: [] } }
  ),
  extraCase(
    'legendary-present',
    "Rust's extra info passes through",
    'legendary',
    {
      legendary: { games: [entry('legendary')] },
      rust: { legendary_extra_info: { answer: EXTRA } }
    }
  ),
  extraCase(
    'legendary-answer-without-reqs-rejects',
    'an answer with no reqs array fails the reply check and rejects',
    'legendary',
    {
      legendary: { games: [entry('legendary')] },
      rust: { legendary_extra_info: { answer: { about: {} } } }
    }
  ),
  extraCase(
    'legendary-rust-rejects',
    "Rust's rejection passes to the renderer",
    'legendary',
    {
      legendary: { games: [entry('legendary')] },
      rust: { legendary_extra_info: { error: 'legendary_extra_info:timeout' } }
    }
  ),
  extraCase('gog-present', "Rust's extra info passes through", 'gog', {
    gog: [entry('gog')],
    rust: { gog_extra_info: { answer: EXTRA } }
  }),
  extraCase(
    'gog-answer-without-reqs-rejects',
    'an answer with no reqs array rejects',
    'gog',
    {
      gog: [entry('gog')],
      rust: { gog_extra_info: { answer: null } }
    }
  ),
  extraCase(
    'nile-present-with-description',
    "the mirror entry's description and release date",
    'nile',
    {
      nile: [
        entry('nile', {
          description: 'A description',
          extra: { releaseDate: '2020-01-02' }
        })
      ]
    }
  ),
  extraCase(
    'nile-present-without-description',
    'no description leaves about undefined',
    'nile',
    { nile: [entry('nile')] }
  ),
  extraCase(
    'nile-absent',
    'an absent title reads the miss stub (logs) and answers the empty shape',
    'nile',
    { nile: [] }
  ),
  extraCase('sideload-present', 'the canned info and one warning', 'sideload', {
    sideload: [entry('sideload')]
  }),
  extraCase(
    'sideload-absent',
    'the same canned info for an unknown app',
    'sideload',
    { sideload: [] }
  ),
  extraCase(
    'steam-present-with-extra',
    "the mirror entry's extra info, after the game-page auth note",
    'steam',
    {
      steam: {
        library: [entry('steam', { extra: EXTRA })],
        metadata: { [APP.steam]: CAPTURED }
      }
    }
  ),
  extraCase(
    'steam-present-without-extra',
    'no extra on the entry answers the empty default',
    'steam',
    {
      steam: {
        library: [entry('steam')],
        metadata: {
          [APP.steam]: { platformsCaptured: true, is_windows_native: true }
        }
      }
    }
  ),
  extraCase(
    'steam-absent',
    'a library miss answers the empty default and logs the double-miss warning',
    'steam',
    { steam: { library: [] } }
  ),
  extraCase(
    'steam-no-art-starts-enrichment',
    'reading extra info of an entry with no art starts the enrichment too',
    'steam',
    {
      steam: { library: [entry('steam', { art_cover: '' })] },
      rust: { steamlaunch_enrich: { answer: 'settled' } }
    }
  )
]

// ── getInstallInfo ─────────────────────────────────────────────────────────────────────────────────────────────────────────────────
const installCase = (
  id: string,
  description: string,
  runner: RunnerWord,
  scenario: Scenario,
  extra: unknown[] = []
): GameCase => ({
  id,
  description,
  channel: 'getInstallInfo',
  runner,
  args: [APP[runner], runner, 'Windows', ...extra],
  scenario
})

const INSTALL_INFO = { manifest: { download_size: 1, disk_size: 2 } }

const INSTALL_INFO_CASES: GameCase[] = [
  installCase(
    'legendary-value',
    "Rust's install info passes through",
    'legendary',
    { rust: { legendary_get_install_info: { answer: INSTALL_INFO } } }
  ),
  installCase(
    'legendary-rust-rejects',
    'a rejection is logged under the Legendary prefix and the reply is null',
    'legendary',
    { rust: { legendary_get_install_info: { error: 'not signed in' } } }
  ),
  installCase(
    'legendary-ignores-build-and-branch',
    'the Epic router takes no options, so build and branch never reach Rust',
    'legendary',
    { rust: { legendary_get_install_info: { answer: INSTALL_INFO } } },
    ['build-1', 'branch-1']
  ),
  installCase('gog-value', 'the info passes through', 'gog', {
    rust: { gog_install_info: { answer: INSTALL_INFO } }
  }),
  installCase(
    'gog-with-build-and-branch',
    'build then branch reach Rust as one options object',
    'gog',
    { rust: { gog_install_info: { answer: INSTALL_INFO } } },
    ['build-1', 'branch-1']
  ),
  installCase(
    'gog-null-answer-is-null',
    'a null answer is undefined for the manager and null for the renderer',
    'gog',
    { rust: { gog_install_info: { answer: null } } }
  ),
  installCase(
    'gog-rust-rejects',
    'a rejection is logged under the Gog prefix and the reply is null',
    'gog',
    { rust: { gog_install_info: { error: 'gogdl failed' } } }
  ),
  installCase('nile-value', 'the info passes through', 'nile', {
    rust: { nile_install_info: { answer: INSTALL_INFO } }
  }),
  installCase(
    'nile-rust-rejects',
    'a rejection is logged under the Gog prefix (the TS only knew Epic and GOG) and the reply is null',
    'nile',
    { rust: { nile_install_info: { error: 'nile_install_info:not-run' } } }
  ),
  installCase(
    'sideload-not-implemented',
    'the manager answers undefined (one warning), so the reply is null',
    'sideload',
    {}
  ),
  installCase(
    'steam-not-implemented',
    'the Steam library manager answers undefined, so the reply is null',
    'steam',
    {}
  )
]

// ── getLaunchOptions ───────────────────────────────────────────────────────────────────────────────────────────────────────────────
const launchCase = (
  id: string,
  description: string,
  runner: RunnerWord,
  rust: Scenario['rust'] = {}
): GameCase => ({
  id,
  description,
  channel: 'getLaunchOptions',
  runner,
  args: [APP[runner], runner],
  scenario: { rust }
})

const OPTION = { name: 'Safe mode', parameters: '-safe' }
const BASIC_DEFAULT = { name: 'Default', parameters: '', type: 'basic' }

const LAUNCH_OPTION_CASES: GameCase[] = [
  launchCase('legendary-empty', 'no options stay empty', 'legendary', {
    legendary_launch_options: { answer: [] }
  }),
  launchCase(
    'legendary-without-default',
    'a Default is added in front when others exist and none is the default',
    'legendary',
    { legendary_launch_options: { answer: [OPTION] } }
  ),
  launchCase(
    'legendary-with-basic-default',
    'a basic Default with empty parameters is left alone',
    'legendary',
    { legendary_launch_options: { answer: [BASIC_DEFAULT, OPTION] } }
  ),
  launchCase(
    'legendary-default-without-type',
    'a Default with no type counts as basic',
    'legendary',
    {
      legendary_launch_options: {
        answer: [{ name: 'Default', parameters: '' }, OPTION]
      }
    }
  ),
  launchCase(
    'legendary-default-with-parameters',
    'a Default that carries parameters is not the default, so one is added',
    'legendary',
    {
      legendary_launch_options: {
        answer: [{ name: 'Default', parameters: '-x', type: 'basic' }]
      }
    }
  ),
  launchCase(
    'legendary-default-of-another-type',
    'a Default of a non-basic type is not the default, so one is added',
    'legendary',
    {
      legendary_launch_options: {
        answer: [{ name: 'Default', parameters: '', type: 'altExe' }]
      }
    }
  ),
  launchCase(
    'legendary-answer-not-a-list-rejects',
    'a reply that is not a list rejects',
    'legendary',
    { legendary_launch_options: { answer: { not: 'a list' } } }
  ),
  launchCase('gog-empty', 'no options stay empty', 'gog', {
    gog_launch_options: { answer: [] }
  }),
  launchCase('gog-without-default', 'a Default is added in front', 'gog', {
    gog_launch_options: { answer: [OPTION] }
  }),
  launchCase('gog-with-basic-default', 'a basic Default is left alone', 'gog', {
    gog_launch_options: { answer: [BASIC_DEFAULT] }
  }),
  launchCase('nile-empty', 'Amazon has no launch options', 'nile'),
  launchCase('sideload-empty', 'a sideloaded title has none', 'sideload'),
  launchCase('steam-empty', 'the Steam library manager has none', 'steam')
]

// ── isGameAvailable ────────────────────────────────────────────────────────────────────────────────────────────────────────────────
const availableCase = (
  id: string,
  description: string,
  runner: RunnerWord,
  scenario: Scenario
): GameCase => ({
  id,
  description,
  channel: 'isGameAvailable',
  runner,
  args: [{ appName: APP[runner], runner }],
  scenario
})

const AVAILABLE_CASES: GameCase[] = [
  // GOG, Legendary, Nile and Steam share one rule over their own mirror: installed, with an install path that exists.
  ...(['legendary', 'gog', 'nile', 'steam'] as const).flatMap((runner) => [
    availableCase(
      `${runner}-not-installed`,
      'a title that is not installed is not available',
      runner,
      seeded(runner, [entry(runner, { install: { install_path: GAME_DIR } })], {
        tree: GAME_TREE
      })
    ),
    availableCase(
      `${runner}-installed-without-install-path`,
      'installed with no install path is not available',
      runner,
      seeded(runner, [entry(runner, { is_installed: true, install: {} })])
    ),
    availableCase(
      `${runner}-install-path-missing`,
      'installed with a path that does not exist is not available',
      runner,
      seeded(runner, [installedAt(runner, 'windows')])
    ),
    availableCase(
      `${runner}-install-path-exists`,
      'installed with a path that exists is available',
      runner,
      seeded(runner, [installedAt(runner, 'windows')], { tree: GAME_TREE })
    )
  ]),
  availableCase(
    'legendary-absent',
    'a title the mirror lacks is not available',
    'legendary',
    { legendary: { games: [] } }
  ),
  availableCase(
    'gog-absent',
    'a title the mirror lacks is not available',
    'gog',
    { gog: [] }
  ),
  availableCase(
    'nile-absent',
    'the miss stub reads (it logs) and is not available',
    'nile',
    { nile: [] }
  ),
  availableCase(
    'steam-absent',
    'a library miss logs the double-miss warning and is not available',
    'steam',
    { steam: { library: [] } }
  ),
  availableCase(
    'steam-no-art-starts-enrichment',
    'reading availability of an entry with no art starts the enrichment',
    'steam',
    {
      steam: { library: [installedAt('steam', 'windows', {})] },
      tree: GAME_TREE,
      rust: { steamlaunch_enrich: { answer: 'settled' } }
    }
  ),
  // Sideload: a browser game is always available; otherwise its executable must exist.
  availableCase(
    'sideload-browser-without-executable',
    'a Browser game is available with no executable at all',
    'sideload',
    {
      sideload: [
        entry('sideload', {
          install: { platform: 'Browser' },
          is_installed: true
        })
      ]
    }
  ),
  availableCase(
    'sideload-executable-exists',
    'an executable that exists is available',
    'sideload',
    {
      sideload: [
        entry('sideload', {
          is_installed: true,
          install: { executable: '{root}/game/run.sh', platform: 'linux' }
        })
      ],
      tree: RUN_TREE
    }
  ),
  availableCase(
    'sideload-executable-missing',
    'an executable that does not exist is not available',
    'sideload',
    {
      sideload: [
        entry('sideload', {
          is_installed: true,
          install: { executable: '{root}/game/run.sh', platform: 'linux' }
        })
      ]
    }
  ),
  availableCase(
    'sideload-no-executable',
    'an install with no executable is not available',
    'sideload',
    {
      sideload: [
        entry('sideload', {
          is_installed: true,
          install: { platform: 'linux' }
        })
      ]
    }
  ),
  availableCase(
    'sideload-no-install',
    'a title the library lacks is not available',
    'sideload',
    { sideload: [] }
  )
]

// ── changeInstallPath ──────────────────────────────────────────────────────────────────────────────────────────────────────────────
const pathCase = (
  id: string,
  description: string,
  runner: RunnerWord,
  rust: Scenario['rust'] = {}
): GameCase => ({
  id,
  description,
  channel: 'changeInstallPath',
  runner,
  args: [{ appName: APP[runner], path: '{root}/moved', runner }],
  scenario: { rust }
})

const CHANGE_PATH_CASES: GameCase[] = [
  pathCase(
    'legendary-ok',
    "Rust records the new path, then the 'Finished' line is written",
    'legendary',
    { legendary_change_install_path: { answer: null } }
  ),
  pathCase(
    'legendary-rust-rejects',
    'a rejection rejects the invoke and writes no line',
    'legendary',
    { legendary_change_install_path: { error: 'refused' } }
  ),
  pathCase(
    'gog-not-routed',
    'GOG warns that the call is not routed to Rust, then writes the Finished line',
    'gog'
  ),
  pathCase(
    'nile-ok',
    'Rust records the new path, then the Finished line',
    'nile',
    {
      nile_change_install_path: { answer: null }
    }
  ),
  pathCase('nile-rust-rejects', 'a rejection rejects the invoke', 'nile', {
    nile_change_install_path: { error: 'refused' }
  }),
  pathCase(
    'sideload-not-implemented',
    'one warning, then the Finished line',
    'sideload'
  ),
  pathCase(
    'steam-no-op',
    'the Steam manager does nothing; the Finished line is still written',
    'steam'
  )
]

// ── changeGameVersionPinnedStatus ──────────────────────────────────────────────────────────────────────────────────────────────────
const pinCase = (
  id: string,
  description: string,
  runner: RunnerWord,
  status: boolean,
  rust: Scenario['rust'] = {}
): GameCase => ({
  id,
  description,
  channel: 'changeGameVersionPinnedStatus',
  runner,
  args: [APP[runner], runner, status],
  scenario: { rust }
})

const PINNED_CASES: GameCase[] = [
  pinCase(
    'legendary-not-implemented',
    'Epic warns that it is not implemented and calls nothing',
    'legendary',
    true
  ),
  pinCase('gog-pin', 'GOG records the pin in Rust', 'gog', true, {
    gog_change_pinned_status: { answer: null }
  }),
  pinCase('gog-unpin', 'GOG records the unpin in Rust', 'gog', false, {
    gog_change_pinned_status: { answer: null }
  }),
  pinCase(
    'gog-rust-rejects',
    'a rejection is one warning, never a thrown error',
    'gog',
    true,
    { gog_change_pinned_status: { error: 'refused' } }
  ),
  pinCase('nile-pin', 'Amazon records the pin in Rust', 'nile', true, {
    nile_change_version_pinned_status: { answer: null }
  }),
  pinCase(
    'nile-rust-rejects',
    'a rejection is one warning, never a thrown error',
    'nile',
    false,
    { nile_change_version_pinned_status: { error: 'refused' } }
  ),
  pinCase(
    'sideload-not-implemented',
    'sideload warns that it is not implemented',
    'sideload',
    true
  ),
  pinCase('steam-no-op', 'the Steam manager does nothing', 'steam', true)
]

// ── isNative ───────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
const nativeCase = (
  id: string,
  description: string,
  runner: RunnerWord,
  host: HostOs,
  scenario: Scenario
): GameCase => ({
  id,
  description,
  channel: 'isNative',
  runner,
  args: [{ appName: APP[runner], runner }],
  scenario: { ...scenario, host }
})

const withPlatform = (
  runner: RunnerWord,
  platform: string | undefined
): Record<string, unknown> =>
  entry(runner, {
    install: platform === undefined ? {} : { platform },
    is_installed: true
  })

const HOSTS: HostOs[] = ['darwin', 'linux', 'win32']

const NATIVE_CASES: GameCase[] = [
  // Epic: Windows is native on a Windows host; on a Mac a title is native when its install platform is Mac.
  ...(
    [
      ['darwin', 'Mac'],
      ['darwin', 'Windows'],
      ['linux', 'Mac'],
      ['linux', 'Windows'],
      ['win32', 'Windows'],
      ['win32', 'Mac']
    ] as const
  ).map(([host, platform]) =>
    nativeCase(
      `legendary-${host}-${platform.toLowerCase()}`,
      `an Epic title installed for ${platform} on ${host}`,
      'legendary',
      host,
      seeded('legendary', [withPlatform('legendary', platform)])
    )
  ),
  nativeCase(
    'legendary-darwin-not-installed',
    'an Epic title with no install platform on a Mac is not native',
    'legendary',
    'darwin',
    seeded('legendary', [withPlatform('legendary', undefined)])
  ),
  nativeCase(
    'legendary-darwin-absent',
    'an Epic title the mirror lacks reads the miss stub (logs) and is not native',
    'legendary',
    'darwin',
    { legendary: { games: [] } }
  ),
  // Amazon: native only on a Windows host.
  ...HOSTS.map((host) =>
    nativeCase(
      `nile-${host}`,
      `an Amazon title on ${host}`,
      'nile',
      host,
      seeded('nile', [withPlatform('nile', undefined)])
    )
  ),
  // Sideload: no platform is false; Browser is true everywhere; Windows is true on a Windows host; Mac on a Mac; linux on Linux.
  nativeCase(
    'sideload-no-platform',
    'an install with no platform is not native',
    'sideload',
    'linux',
    seeded('sideload', [withPlatform('sideload', undefined)])
  ),
  nativeCase(
    'sideload-absent',
    'a title the library lacks has no platform',
    'sideload',
    'linux',
    { sideload: [] }
  ),
  ...HOSTS.map((host) =>
    nativeCase(
      `sideload-browser-${host}`,
      `a Browser game is native on ${host}`,
      'sideload',
      host,
      seeded('sideload', [withPlatform('sideload', 'Browser')])
    )
  ),
  ...(
    [
      ['win32', 'Windows'],
      ['win32', 'linux'],
      ['darwin', 'Mac'],
      ['darwin', 'Windows'],
      ['linux', 'linux'],
      ['linux', 'Linux'],
      ['linux', 'Mac'],
      ['linux', 'Windows']
    ] as const
  ).map(([host, platform]) =>
    nativeCase(
      `sideload-${host}-${platform === 'Linux' ? 'linux-capitalised' : platform}`,
      `a sideloaded title installed for ${platform} on ${host}`,
      'sideload',
      host,
      seeded('sideload', [withPlatform('sideload', platform)])
    )
  ),
  // GOG: the install platform is read first (a miss logs on every host), then Windows host, Mac with osx, Linux with linux.
  ...(
    [
      ['win32', 'windows'],
      ['darwin', 'osx'],
      ['darwin', 'windows'],
      ['linux', 'linux'],
      ['linux', 'osx']
    ] as const
  ).map(([host, platform]) =>
    nativeCase(
      `gog-${host}-${platform}`,
      `a GOG title installed for ${platform} on ${host}`,
      'gog',
      host,
      seeded('gog', [withPlatform('gog', platform)])
    )
  ),
  ...HOSTS.map((host) =>
    nativeCase(
      `gog-absent-${host}`,
      `a GOG title the mirror lacks reads the miss stub (logs) on ${host}`,
      'gog',
      host,
      { gog: [] }
    )
  ),
  // Steam: native unless the metadata mirror says it must run in a bottle (macOS only).
  nativeCase(
    'steam-darwin-no-metadata',
    'a Mac with no metadata yet is native',
    'steam',
    'darwin',
    {
      steam: { library: [entry('steam')] }
    }
  ),
  nativeCase(
    'steam-darwin-mac-arch-32',
    'a 32-bit Mac title needs the bottle',
    'steam',
    'darwin',
    {
      steam: {
        library: [entry('steam')],
        metadata: { [APP.steam]: { mac_arch: '32' } }
      }
    }
  ),
  nativeCase(
    'steam-darwin-windows-only',
    'captured platforms with no Mac build need the bottle',
    'steam',
    'darwin',
    {
      steam: {
        library: [entry('steam')],
        metadata: {
          [APP.steam]: { platformsCaptured: true, is_mac_native: false }
        }
      }
    }
  ),
  nativeCase(
    'steam-darwin-mac-build',
    'captured platforms with a Mac build are native',
    'steam',
    'darwin',
    {
      steam: {
        library: [entry('steam')],
        metadata: {
          [APP.steam]: { platformsCaptured: true, is_mac_native: true }
        }
      }
    }
  ),
  nativeCase(
    'steam-darwin-forced-windows',
    'a title forced to Windows via the bottle is not native',
    'steam',
    'darwin',
    {
      steam: {
        library: [entry('steam')],
        metadata: { [APP.steam]: { forcedWindowsViaBottle: true } }
      }
    }
  ),
  nativeCase(
    'steam-linux-windows-only',
    'the bottle rules are macOS only: Linux is always native',
    'steam',
    'linux',
    {
      steam: {
        library: [entry('steam')],
        metadata: {
          [APP.steam]: { platformsCaptured: true, is_mac_native: false }
        }
      }
    }
  ),
  nativeCase(
    'steam-win32-mac-arch-32',
    'the bottle rules are macOS only: Windows is always native',
    'steam',
    'win32',
    {
      steam: {
        library: [entry('steam')],
        metadata: { [APP.steam]: { mac_arch: '32' } }
      }
    }
  )
]

/** The recorder's case tables, by channel. */
const CASES: Record<Exclude<GameChannel, 'getGameInfo'>, GameCase[]> = {
  getExtraInfo: EXTRA_INFO_CASES,
  getInstallInfo: INSTALL_INFO_CASES,
  getLaunchOptions: LAUNCH_OPTION_CASES,
  isGameAvailable: AVAILABLE_CASES,
  changeInstallPath: CHANGE_PATH_CASES,
  changeGameVersionPinnedStatus: PINNED_CASES,
  isNative: NATIVE_CASES
}

const LIVE_CHANNELS = GAME_CHANNELS.filter(
  (channel): channel is Exclude<GameChannel, 'getGameInfo'> =>
    channel !== 'getGameInfo'
)

const idsByChannel = Object.fromEntries(
  GAME_CHANNELS.map((channel) => [
    channel,
    FROZEN_IDS[channel] ??
      CASES[channel as Exclude<GameChannel, 'getGameInfo'>].map((c) => c.id)
  ])
) as Record<GameChannel, string[]>

beforeAll(async () => {
  const gamepage = JSON.parse(
    readFileSync(
      join(__dirname, '../../../../../public/locales/en/gamepage.json'),
      'utf8'
    )
  ) as Record<string, unknown>
  await i18next.init({
    lng: 'en',
    fallbackLng: 'en',
    ns: ['gamepage'],
    defaultNS: 'gamepage',
    resources: { en: { gamepage } }
  })
})

describe('the game oracle (98-10)', () => {
  it('holds one case per golden, above the floor', () => {
    syncGameManifest(idsByChannel, CASE_FLOOR)
    assertGameManifest(idsByChannel, CASE_FLOOR)
  })

  it('runs over the five production library managers, never a scripted manager', () => {
    const library = productionLibrary()
    expect(Object.keys(library).sort()).toEqual([
      'gog',
      'legendary',
      'nile',
      'sideload',
      'steam'
    ])
    expect(library.gog).toBeInstanceOf(GogRouterLibrary)
    expect(library.legendary).toBeInstanceOf(LegendaryRouterLibrary)
    expect(library.nile).toBeInstanceOf(NileRouterLibrary)
    expect(library.sideload).toBeInstanceOf(SideloadRouterLibrary)
    expect(library.steam).toBeInstanceOf(SteamLibraryManager)
  })

  for (const channel of LIVE_CHANNELS) {
    describe(channel, () => {
      it.each(CASES[channel].map((c) => [c.id, c] as const))(
        '%s',
        async (_id, testCase) => {
          const golden = await runGameCase(testCase)
          writeOrCompareGameGolden(channel, testCase.id, golden)
        }
      )
    })
  }

  it('covers every runner on every channel it applies to', () => {
    for (const channel of LIVE_CHANNELS) {
      const runners = new Set(CASES[channel].map((c) => c.runner))
      for (const runner of RUNNERS) {
        expect({ channel, runner, covered: runners.has(runner) }).toEqual({
          channel,
          runner,
          covered: true
        })
      }
    }
  })
})
