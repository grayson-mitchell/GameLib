/**
 * The Steam game-page actions oracle (98.2-04): drives the real handlers through each case and records, or compares, the
 * golden the Rust port (`gamelib_app::steam_actions`) replays. `GAMELIB_WRITE_STEAM_ACTIONS_GOLDEN=1` records; the
 * default run compares, so a hand edit of a golden or a change in the TypeScript fails here.
 */
import * as logger from 'backend/logger'
import {
  runSteamActionsCase,
  writeOrCompareSteamActionsGolden,
  type CrateScript,
  type SteamActionChannel,
  type SteamActionsCase
} from '../harness'

const APP = '206060'

const reply = (value: unknown): CrateScript => ({ reply: value })
const fails = (error: string): CrateScript => ({ error })

const of =
  (channel: SteamActionChannel) =>
  (
    id: string,
    args: unknown[],
    crate: CrateScript,
    extra: Partial<SteamActionsCase> = {}
  ): SteamActionsCase => ({ id, channel, args, crate, ...extra })

const once = of('steamLaunchWithoutSteamOnce')
const playHere = of('steamPlayHere')

/** The renderer arguments that never reach Rust, for one channel. */
const refusedArgs = (
  prefix: string,
  make: ReturnType<typeof of>,
  crate: CrateScript
): SteamActionsCase[] =>
  (
    [
      ['absent', []],
      ['null', [null]],
      ['number', [570]],
      ['empty', ['']],
      ['letters', ['abc']],
      ['suffixed', ['12a']],
      ['signed', ['-5']],
      ['eleven-digits', ['12345678901']]
    ] as [string, unknown[]][]
  ).map(([name, args]) => make(`${prefix}-${name}`, args, crate))

const ONCE_CASES: SteamActionsCase[] = [
  ...refusedArgs('once', once, reply(true)),
  once('once-started', [APP], reply(true)),
  once('once-not-started', [APP], reply(false)),
  once('once-ten-digits', ['1234567890'], reply(true)),
  once(
    'once-crate-error',
    [APP],
    fails('steamlaunch_launch_without_steam_once:bad-args')
  ),
  once('once-get-game-throws', [APP], fails('getGame failed'), {
    getGameThrows: true
  }),
  once('once-reply-string', [APP], reply('true')),
  once('once-reply-null', [APP], reply(null))
]

const PLAY_HERE_CASES: SteamActionsCase[] = [
  ...refusedArgs('play-here', playHere, reply({ ok: true })),
  playHere('play-here-ok', [APP], reply({ ok: true, outcome: 'cleared' })),
  playHere('play-here-ok-bare', [APP], reply({ ok: true })),
  playHere('play-here-one-digit', ['1'], reply({ ok: true })),
  playHere(
    'play-here-refused',
    [APP],
    reply({ ok: false, reason: 'bad-app-id' })
  ),
  playHere('play-here-reply-unreadable', [APP], reply({ nope: 1 })),
  playHere('play-here-reply-null', [APP], reply(null)),
  playHere('play-here-reply-array', [APP], reply([true])),
  playHere('play-here-reply-ok-string', [APP], reply({ ok: 'true' })),
  playHere('play-here-crate-error', [APP], fails('steambridge:not-ready'))
]

/**
 * The verdict cases went with their TypeScript handler (98.2-04 Task 1). Their goldens and MANIFEST entries stay for the
 * Rust replay, so this run compares only the cases it still drives and does not rewrite or recount the manifest.
 */
const CASES: SteamActionsCase[] = [...ONCE_CASES, ...PLAY_HERE_CASES]

beforeEach(() => {
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('the Steam game-page actions oracle (98.2-04)', () => {
  it.each(CASES)('$id', async (entry) => {
    writeOrCompareSteamActionsGolden(entry.id, await runSteamActionsCase(entry))
  })
})
