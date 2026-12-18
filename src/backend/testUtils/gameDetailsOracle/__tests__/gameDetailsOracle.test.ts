/**
 * The game oracle (98-10): drives the real game-details registrations over the production library managers for every case and records,
 * or compares, the golden the Rust port replays. `GAMELIB_WRITE_GAME_GOLDEN=1` records; the default run compares, so a hand edit of a
 * golden or a change in the TypeScript fails here.
 *
 * Eight channels: `getGameInfo`, `getExtraInfo`, `getInstallInfo`, `getLaunchOptions`, `isGameAvailable`, `changeInstallPath`,
 * `changeGameVersionPinnedStatus` and `isNative`. 98-10 ports `getGameInfo` and 98-11 `getExtraInfo`, `getInstallInfo` and `getLaunchOptions`
 * (their TypeScript is deleted, so their goldens are FROZEN below); 98-12 ports the rest and freezes theirs the same way.
 */
import {
  assertGameManifest,
  GAME_CHANNELS,
  productionLibrary,
  runGameCase,
  syncGameManifest,
  writeOrCompareGameGolden,
  type GameCase,
  type GameChannel,
  type RunnerWord,
  type Scenario,
  type TreeEntry
} from '../harness'
import { GogRouterLibrary } from 'backend/storeManagers/gog/router/gogRouterLibrary'
import { LegendaryRouterLibrary } from 'backend/storeManagers/legendary/router/legendaryRouterLibrary'
import { NileRouterLibrary } from 'backend/storeManagers/nile/router/nileRouterLibrary'
import { SideloadRouterLibrary } from 'backend/storeManagers/sideload/router/sideloadRouterLibrary'
import SteamLibraryManager from 'backend/storeManagers/steam/library'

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
const FROZEN_CHANNELS = [
  'getGameInfo',
  'getExtraInfo',
  'getInstallInfo',
  'getLaunchOptions',
  'isNative'
] as const
type FrozenChannel = (typeof FROZEN_CHANNELS)[number]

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
  ],
  // Phase 98 (98-11): `getExtraInfo` is served by Rust and its TypeScript (`gamedetails/dispatch.ts getExtraInfo`, the registration, the
  // zod entry) is deleted. Its goldens stay under `golden/game/getExtraInfo`; `golden_game.rs` replays every one.
  getExtraInfo: [
    'gog-answer-without-reqs-rejects',
    'gog-present',
    'legendary-answer-without-reqs-rejects',
    'legendary-not-in-account',
    'legendary-present',
    'legendary-rust-rejects',
    'nile-absent',
    'nile-present-with-description',
    'nile-present-without-description',
    'sideload-absent',
    'sideload-present',
    'steam-absent',
    'steam-no-art-starts-enrichment',
    'steam-present-with-extra',
    'steam-present-without-extra'
  ],
  // Phase 98 (98-11): `getInstallInfo` is served by Rust and its TypeScript (`gamedetails/dispatch.ts getInstallInfo`, the registration, the
  // zod entry) is deleted. Its goldens stay under `golden/game/getInstallInfo`; `golden_game.rs` replays every one.
  getInstallInfo: [
    'gog-null-answer-is-null',
    'gog-rust-rejects',
    'gog-value',
    'gog-with-build-and-branch',
    'legendary-ignores-build-and-branch',
    'legendary-rust-rejects',
    'legendary-value',
    'nile-rust-rejects',
    'nile-value',
    'sideload-not-implemented',
    'steam-not-implemented'
  ],
  getLaunchOptions: [
    'gog-empty',
    'gog-with-basic-default',
    'gog-without-default',
    'legendary-answer-not-a-list-rejects',
    'legendary-default-of-another-type',
    'legendary-default-with-parameters',
    'legendary-default-without-type',
    'legendary-empty',
    'legendary-with-basic-default',
    'legendary-without-default',
    'nile-empty',
    'sideload-empty',
    'steam-empty'
  ],
  // Phase 98 (98-12): `isNative` is served by Rust and its TypeScript (the `settingsFlowRegistration.ts` handler, the zod entry) is deleted.
  // Its goldens stay under `golden/game/isNative`; `golden_game.rs` replays the thirty-two store cases and `game_native.rs` the seven Steam ones.
  isNative: [
    'gog-absent-darwin',
    'gog-absent-linux',
    'gog-absent-win32',
    'gog-darwin-osx',
    'gog-darwin-windows',
    'gog-linux-linux',
    'gog-linux-osx',
    'gog-win32-windows',
    'legendary-darwin-absent',
    'legendary-darwin-mac',
    'legendary-darwin-not-installed',
    'legendary-darwin-windows',
    'legendary-linux-mac',
    'legendary-linux-windows',
    'legendary-win32-mac',
    'legendary-win32-windows',
    'nile-darwin',
    'nile-linux',
    'nile-win32',
    'sideload-absent',
    'sideload-browser-darwin',
    'sideload-browser-linux',
    'sideload-browser-win32',
    'sideload-darwin-Mac',
    'sideload-darwin-Windows',
    'sideload-linux-Mac',
    'sideload-linux-Windows',
    'sideload-linux-linux',
    'sideload-linux-linux-capitalised',
    'sideload-no-platform',
    'sideload-win32-Windows',
    'sideload-win32-linux',
    'steam-darwin-forced-windows',
    'steam-darwin-mac-arch-32',
    'steam-darwin-mac-build',
    'steam-darwin-no-metadata',
    'steam-darwin-windows-only',
    'steam-linux-windows-only',
    'steam-win32-mac-arch-32'
  ]
}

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

/** The recorder's case tables, by channel. */
const CASES: Record<Exclude<GameChannel, FrozenChannel>, GameCase[]> = {
  isGameAvailable: AVAILABLE_CASES,
  changeInstallPath: CHANGE_PATH_CASES,
  changeGameVersionPinnedStatus: PINNED_CASES
}

const LIVE_CHANNELS = GAME_CHANNELS.filter(
  (channel): channel is Exclude<GameChannel, FrozenChannel> =>
    !(FROZEN_CHANNELS as readonly string[]).includes(channel)
)

const idsByChannel = Object.fromEntries(
  GAME_CHANNELS.map((channel) => [
    channel,
    FROZEN_IDS[channel] ??
      CASES[channel as Exclude<GameChannel, FrozenChannel>].map((c) => c.id)
  ])
) as Record<GameChannel, string[]>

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
