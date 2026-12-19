/**
 * The `launch` oracle (98.2-05): drives the real handler through each case and records, or compares, the golden the
 * Rust port (`gamelib_app::launch`) replays. `GAMELIB_WRITE_LAUNCH_GOLDEN=1` records; the default run compares, so a
 * hand edit of a golden or a change in the TypeScript fails here. It goes with `handleLaunch` in 98.2-06.
 */
import * as logger from 'backend/logger'
import {
  assertLaunchManifest,
  runHidesCase,
  runLaunchCase,
  syncLaunchManifest,
  writeOrCompareLaunchGolden,
  type CrateScript,
  type HidesCase,
  type HideSettings,
  type LaunchCase
} from '../harness'

const APP = 'Alpha'
const STEAM_APP = '206060'

const reply = (value: unknown): CrateScript => ({ reply: value })
const fails = (error: string): CrateScript => ({ error })

const SHOWN: HideSettings = { minimizeOnLaunch: false, noTrayIcon: false }
const HIDDEN: HideSettings = { minimizeOnLaunch: true, noTrayIcon: false }

const launch = (
  id: string,
  args: unknown[],
  crate: CrateScript,
  settings: HideSettings = SHOWN
): LaunchCase => ({ id, args, crate, settings })

const of = (appName: unknown, runner: unknown, extra: object = {}) => [
  { appName, runner, ...extra }
]

/** Refused by the guard: nothing reaches Rust. The script would answer `done` if anything did. */
const REFUSALS: LaunchCase[] = (
  [
    ['no-params', []],
    ['params-null', [null]],
    ['params-string', ['legendary']],
    ['params-empty-object', [{}]],
    ['app-name-absent', [{ runner: 'legendary' }]],
    ['app-name-empty', of('', 'legendary')],
    ['app-name-number', of(7, 'legendary')],
    ['runner-absent', [{ appName: APP }]],
    ['runner-number', of(APP, 7)],
    ['runner-epic', of(APP, 'epic')],
    ['runner-constructor', of(APP, 'constructor')],
    ['runner-to-string', of(APP, 'toString')],
    ['runner-proto', of(APP, '__proto__')],
    ['runner-has-own-property', of(APP, 'hasOwnProperty')]
  ] as [string, unknown[]][]
).map(([name, args]) =>
  launch(`refused-${name}`, args, reply({ status: 'done' }), HIDDEN)
)

/** Every funnel runner against every kind of funnel reply. */
const FUNNEL_REPLIES: LaunchCase[] = [
  'legendary',
  'gog',
  'sideload',
  'nile'
].flatMap((runner) =>
  (
    [
      ['done', reply({ status: 'done' })],
      ['error', reply({ status: 'error' })],
      ['abort', reply({ status: 'abort' })],
      ['malformed', reply({ status: 'finished' })],
      ['throw', fails('launch_run:not-ready')]
    ] as [string, CrateScript][]
  ).map(([name, crate]) =>
    launch(`${runner}-${name}`, of(APP, runner), crate, HIDDEN)
  )
)

const DONE = reply({ status: 'done' })

/** How the funnel request is shaped, and what else reads as a launch status. */
const FUNNEL_SHAPES: LaunchCase[] = [
  launch(
    'funnel-launch-arguments',
    of(APP, 'gog', {
      launchArguments: { type: 'basic', name: 'Play', parameters: '-x' }
    }),
    DONE
  ),
  launch(
    'funnel-args-and-skip-check',
    of(APP, 'legendary', { args: ['-a', '-b'], skipVersionCheck: true }),
    DONE
  ),
  launch(
    'funnel-every-member',
    of(APP, 'nile', {
      launchArguments: {
        type: 'dlc',
        releaseInfo: [],
        app_name: 'Extra',
        title: 'Extra'
      },
      args: [],
      skipVersionCheck: false
    }),
    DONE
  ),
  launch(
    'funnel-unknown-member-dropped',
    of(APP, 'sideload', { secret: 'x' }),
    DONE
  ),
  launch(
    'funnel-null-members',
    of(APP, 'gog', {
      launchArguments: null,
      args: null,
      skipVersionCheck: null
    }),
    DONE
  ),
  launch(
    'funnel-reply-extra-member',
    of(APP, 'gog'),
    reply({ status: 'abort', more: 1 })
  ),
  launch('funnel-reply-null', of(APP, 'gog'), reply(null)),
  launch('funnel-reply-word', of(APP, 'gog'), reply('done')),
  launch('funnel-reply-empty', of(APP, 'gog'), reply({}))
]

/**
 * A Steam Play. No case sets both `minimizeOnLaunch` and `noTrayIcon`: that one differs by platform and is held by the
 * matrix below, so these goldens read the same on every host.
 */
const STEAM: LaunchCase[] = [
  launch('steam-started', of(STEAM_APP, 'steam'), reply(true)),
  launch('steam-not-started', of(STEAM_APP, 'steam'), reply(false)),
  launch(
    'steam-throw',
    of(STEAM_APP, 'steam'),
    fails('steamlaunch_play:bad-args')
  ),
  launch('steam-reply-status', of(STEAM_APP, 'steam'), reply({ ok: true })),
  launch('steam-hidden-started', of(STEAM_APP, 'steam'), reply(true), HIDDEN),
  launch(
    'steam-hidden-not-started',
    of(STEAM_APP, 'steam'),
    reply(false),
    HIDDEN
  ),
  launch('steam-no-tray-shown', of(STEAM_APP, 'steam'), reply(true), {
    minimizeOnLaunch: false,
    noTrayIcon: true
  }),
  launch(
    'steam-options-ignored',
    of(STEAM_APP, 'steam', { args: ['-x'], skipVersionCheck: true }),
    reply(true)
  )
]

const CASES: LaunchCase[] = [
  ...REFUSALS,
  ...FUNNEL_REPLIES,
  ...FUNNEL_SHAPES,
  ...STEAM
]

const BOTH = [false, true]

const HIDES: HidesCase[] = BOTH.flatMap((minimizeOnLaunch) =>
  BOTH.flatMap((noTrayIcon) =>
    BOTH.map((isMac) => ({
      id: `hides-minimize-${String(minimizeOnLaunch)}-no-tray-${String(noTrayIcon)}-mac-${String(isMac)}`,
      settings: { minimizeOnLaunch, noTrayIcon },
      isMac
    }))
  )
)

const IDS = [...CASES, ...HIDES].map((entry) => entry.id)

/** The fewest goldens the family may hold; `golden_launch.rs` carries the same number. */
const FLOOR = 59

beforeEach(() => {
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('the launch oracle (98.2-05)', () => {
  it.each(CASES)('$id', async (entry) => {
    writeOrCompareLaunchGolden(entry.id, await runLaunchCase(entry))
  })

  it.each(HIDES)('$id', (entry) => {
    writeOrCompareLaunchGolden(entry.id, runHidesCase(entry))
  })

  it('holds one golden per case, at or above the floor', () => {
    syncLaunchManifest(IDS, FLOOR)
    assertLaunchManifest(IDS, FLOOR)
  })
})
