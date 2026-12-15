/**
 * The sideload hooks oracle (92.2-12, D-13, D-16, D-18): what the deployed TypeScript answers when the Rust launch funnel calls
 * `launchManagerCall` with runner `sideload`, recorded as `golden/hooks/<case>.json` in the `gamelib-sideload` fixtures. 92.2-14
 * replays the goldens against its sideload hooks.
 *
 * Every case calls the handler the real `registerLaunchManagerHooks` registers (over a recording ipc with only `handle`), with
 * `[op, payload]` as the shell sends it, so the frame is validated twice as it is in production and the op reaches the real
 * `answerFunnelHook`, the real `SideloadGame` and the real `buildLaunchHooks` (whose sideload entry is empty). The rig is
 * `nileOracle/launchRig.ts` with runner `sideload` and the seed of `nileOracle/sideloadRig.ts`; nothing is spawned (D-18).
 *
 * Replies are built here and labelled synthetic (D-05). The golden shape is the one `golden/launch` documents
 * (`launch.oracle.test.ts`), with `entry` `launchManagerCall <op>`, `input` `{ op, payload, ... }` and `threw` the refusal or
 * error text. A frame the handler refuses is a `refusal--<name>` case: the Rust sideload hooks must refuse with the same text and
 * touch nothing.
 *
 * Sideload has no presence hook, no bottle-version hook and no saves (`syncSaves` answers ''): `set_presence`, `clear_presence`,
 * `persist_bottle_wine_version` and `update_gog_playtime` answer `false`, and a malformed wine payload to
 * `persist_bottle_wine_version` is not refused (the hook is absent, so it is never narrowed): `refusal--persist-bad-wine`
 * records that as it is, answering `false`. Only `wine_settings_write` narrows a wine, so only it refuses one.
 *
 * Quirk recorded as it is (D-13): `launch_facts` for an app the library does not hold throws `TypeError: Cannot read properties of
 * undefined (reading 'platform')` (the library's empty sentinel has no `install`), where nile answers; the case
 * `launch_facts--darwin--unknown-game` pins it.
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import {
  withNileLaunchRig,
  type LaunchRig,
  type LaunchRigOptions,
  type Outcome
} from 'backend/testUtils/nileOracle/launchRig'
import {
  sideloadSeed,
  SIDELOAD_APP,
  type SideloadSpec
} from 'backend/testUtils/nileOracle/sideloadRig'
import type { GameSettings, WineInstallation } from 'common/types'

const CRATE = 'gamelib-sideload' as const

/** An install the funnel launches on every platform: Windows (wine off Windows, native on it), executable. */
const SPEC: SideloadSpec = {
  platform: 'Windows',
  executable: 'Games/Oracle/game.exe',
  mode: 0o755
}

const FAMILY = 'hooks'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const HOOKS_FLOOR = 34

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const CROSSOVER = {
  bin: '/opt/oracle-wine/crossover/bin/wine',
  name: 'CrossOver 24',
  type: 'crossover'
} as WineInstallation

const PLAIN_WINE = {
  bin: '/opt/oracle-wine/wine/bin/wine',
  name: 'Wine 9',
  type: 'wine'
} as WineInstallation

const WINDOWS_SETTINGS: Partial<GameSettings> = {
  wineVersion: CROSSOVER,
  winePrefix: '/opt/oracle-prefix'
}

interface HookCase {
  /** `<op>--<platform>--<variant>`, or `refusal--<name>`. */
  id: string
  platform: OraclePlatform
  op: string
  /** The op the frame carries (a `refusal` case carries a forged one) and its payload. */
  payload: unknown
  replyNote: string
  rig: Omit<LaunchRigOptions, 'platform'>
  /** Runs after the rig is built and before the call. */
  prepare?: (rig: LaunchRig) => void
  /** A case with a flow of its own; the default is the one `launchManagerCall`. */
  run?: (rig: LaunchRig) => Promise<Outcome>
}

const game = { runner: 'sideload', appName: SIDELOAD_APP }

const launchPayload = (log: { disabled: boolean; rotate: boolean }) => ({
  ...game,
  log: { target: { kind: 'game', ...game, type: 'launch' }, ...log }
})

const NOTE_NONE =
  'no runner call: the op answers from the library and the settings (nothing scripted)'
const NOTE_LAUNCH =
  'synthetic sideload run (D-05): the game exits cleanly; a sideload spawns no runner binary, so no capture exists'

const hookCase = (
  op: string,
  platform: OraclePlatform,
  variant: string,
  body: Partial<HookCase> & Pick<HookCase, 'rig'>
): HookCase => ({
  id: `${op}--${platform}--${variant}`,
  platform,
  op,
  payload: game,
  replyNote: NOTE_NONE,
  ...body
})

/** A forged or malformed frame: refused before any manager is touched. */
const refusal = (
  name: string,
  op: string,
  payload: unknown,
  body: Partial<HookCase> = {}
): HookCase => ({
  id: `refusal--${name}`,
  platform: 'darwin',
  op,
  payload,
  replyNote: 'no runner call: the frame is refused at the boundary',
  rig: { runnerSteps: [] },
  ...body
})

const quiet = { runnerSteps: [] }

const CASES: HookCase[] = [
  // launch_facts: the manager's facts and the global flags.
  hookCase('launch_facts', 'darwin', 'windows-install', {
    rig: { ...quiet, gameSettings: WINDOWS_SETTINGS }
  }),
  hookCase('launch_facts', 'linux', 'windows-install', {
    rig: { ...quiet, gameSettings: { ...WINDOWS_SETTINGS, verboseLogs: true } }
  }),
  hookCase('launch_facts', 'win32', 'native', { rig: quiet }),
  hookCase('launch_facts', 'darwin', 'global-flags-on', {
    rig: {
      ...quiet,
      gameSettings: WINDOWS_SETTINGS,
      settings: {
        minimizeOnLaunch: true,
        noTrayIcon: true,
        disableLogs: true,
        disablePlaytimeSync: true
      }
    }
  }),
  hookCase('launch_facts', 'linux', 'cli-no-gui', {
    rig: { ...quiet, gameSettings: WINDOWS_SETTINGS, cliNoGui: true }
  }),
  hookCase('launch_facts', 'darwin', 'not-installed', {
    rig: { ...quiet, game: { installed: false } }
  }),
  hookCase('launch_facts', 'darwin', 'unknown-game', {
    payload: { runner: 'sideload', appName: 'sideload-unknown' },
    rig: quiet
  }),
  // launch: true, false, threw.
  ...PLATFORMS.map((platform) =>
    hookCase('launch', platform, 'launched', {
      payload: launchPayload({ disabled: false, rotate: true }),
      replyNote: NOTE_LAUNCH,
      rig: {
        gameSettings: platform === 'win32' ? {} : WINDOWS_SETTINGS,
        launcher:
          platform === 'win32'
            ? {}
            : {
                prepareWineLaunch: {
                  success: true,
                  envVars: { WINEPREFIX: '/opt/oracle-prefix' }
                }
              }
      }
    })
  ),
  hookCase('launch', 'darwin', 'not-launched', {
    payload: launchPayload({ disabled: false, rotate: true }),
    replyNote:
      'no runner call: the launcher refuses, so the manager answers false',
    rig: {
      ...quiet,
      gameSettings: WINDOWS_SETTINGS,
      launcher: {
        prepareLaunch: { success: false, failureReason: 'synthetic refusal' }
      }
    }
  }),
  hookCase('launch', 'linux', 'threw', {
    payload: launchPayload({ disabled: false, rotate: true }),
    replyNote:
      'no runner call: a launcher step throws, the funnel writes the exception and answers false',
    rig: {
      ...quiet,
      gameSettings: WINDOWS_SETTINGS,
      launcher: { throws: { prepareLaunch: 'synthetic launcher failure' } }
    }
  }),
  hookCase('launch', 'darwin', 'log-disabled', {
    payload: launchPayload({ disabled: true, rotate: false }),
    replyNote: NOTE_LAUNCH,
    rig: {
      gameSettings: WINDOWS_SETTINGS,
      launcher: {
        prepareWineLaunch: {
          success: true,
          envVars: { WINEPREFIX: '/opt/oracle-prefix' }
        }
      }
    }
  }),
  // sync_saves: a sideload has no cloud saves.
  hookCase('sync_saves', 'darwin', 'download', {
    payload: {
      ...game,
      direction: '--skip-upload',
      savesPath: null,
      gogSaves: []
    },
    rig: quiet
  }),
  hookCase('sync_saves', 'linux', 'upload-with-path', {
    payload: {
      ...game,
      direction: '--skip-download',
      savesPath: '/opt/oracle-saves',
      gogSaves: [{ name: 'slot', location: '/opt/oracle-saves/slot' }]
    },
    rig: quiet
  }),
  // Presence: a sideload has none.
  hookCase('set_presence', 'darwin', 'no-hook', { rig: quiet }),
  hookCase('clear_presence', 'darwin', 'no-hook', {
    payload: { runner: 'sideload' },
    rig: quiet
  }),
  // The bottle's wine version: a sideload has no hook.
  hookCase('persist_bottle_wine_version', 'darwin', 'no-hook', {
    payload: { ...game, wine: PLAIN_WINE },
    rig: quiet
  }),
  hookCase('update_gog_playtime', 'darwin', 'no-hook', {
    payload: {
      appName: SIDELOAD_APP,
      start: '2026-12-11T11:50:00.000Z',
      end: '2026-12-11T11:52:30.000Z'
    },
    rig: quiet
  }),
  // wine_settings_write: the global one first, then the game's; only `wineVersion` is written.
  hookCase('wine_settings_write', 'darwin', 'both', {
    payload: { appName: SIDELOAD_APP, global: PLAIN_WINE, game: CROSSOVER },
    rig: quiet
  }),
  hookCase('wine_settings_write', 'linux', 'global-only', {
    payload: { appName: SIDELOAD_APP, global: PLAIN_WINE },
    rig: quiet
  }),
  hookCase('wine_settings_write', 'darwin', 'game-only', {
    payload: { appName: SIDELOAD_APP, game: CROSSOVER },
    rig: quiet
  }),
  hookCase('wine_settings_write', 'win32', 'neither', {
    payload: { appName: SIDELOAD_APP },
    rig: quiet
  }),
  // The ops the handler answers itself.
  hookCase('game_title', 'darwin', 'installed', { rig: quiet }),
  hookCase('game_title', 'darwin', 'unknown-game', {
    payload: { runner: 'sideload', appName: 'sideload-unknown' },
    rig: quiet
  }),
  hookCase('force_uninstall', 'darwin', 'installed', { rig: quiet }),
  // Refusals: Rust's sideload hooks must refuse with the same text and touch nothing.
  refusal('bad-frame', 'launch_facts', { runner: 'sideload' }),
  refusal('unknown-op', 'not_an_op', game),
  refusal('extra-key', 'set_presence', { ...game, extra: true }),
  refusal('empty-app-name', 'launch_facts', {
    runner: 'sideload',
    appName: ''
  }),
  refusal('unknown-runner', 'launch_facts', { runner: 'epic', appName: 'x' }),
  refusal('persist-bad-wine', 'persist_bottle_wine_version', {
    ...game,
    wine: { bin: 1, name: 'not a wine' }
  }),
  refusal('wine-settings-bad-global', 'wine_settings_write', {
    appName: SIDELOAD_APP,
    global: { bin: 'only-a-bin' },
    game: CROSSOVER
  }),
  refusal('wine-settings-bad-game', 'wine_settings_write', {
    appName: SIDELOAD_APP,
    global: PLAIN_WINE,
    game: 'not-a-wine'
  }),
  refusal('log-for-another-game', 'launch', {
    ...game,
    log: {
      target: {
        kind: 'game',
        runner: 'sideload',
        appName: 'other',
        type: 'launch'
      },
      disabled: false,
      rotate: true
    }
  }),
  refusal('long-op-name', `${'a'.repeat(40)}/../etc`, game)
]

const caseIds = CASES.map((c) => c.id)

describe('golden/hooks', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withNileLaunchRig(
      async (rig) => {
        c.prepare?.(rig)
        const outcome = await (c.run ? c.run(rig) : rig.hook(c.op, c.payload))
        await rig.settle()
        rig.caseRig.runner.expectAllConsumed()
        writeOrCompareGolden(
          FAMILY,
          c.id,
          rig.golden({
            family: FAMILY,
            id: c.id,
            platform: c.platform,
            entry: `launchManagerCall ${c.op.slice(0, 32)}`,
            input: {
              op: c.op,
              payload: c.payload as Record<string, unknown>,
              game: c.rig.game ?? {},
              gameSettings: c.rig.gameSettings ?? {},
              settings: c.rig.settings ?? {},
              launcher: c.rig.launcher ?? {},
              ...(c.rig.cliNoGui ? { cliNoGui: true } : {})
            },
            outcome,
            replyNote: c.replyNote
          }),
          { crate: CRATE }
        )
      },
      {
        ...c.rig,
        // A native (win32) launch asks the runner once; the wine path asks nothing.
        runnerSteps:
          c.rig.runnerSteps ??
          (c.platform === 'win32'
            ? [
                {
                  label: 'synthetic: the game exits cleanly',
                  match: () => true,
                  reply: { stdout: '', stderr: '' }
                }
              ]
            : []),
        platform: c.platform,
        runner: 'sideload',
        game: { ...c.rig.game, appName: SIDELOAD_APP },
        seed: sideloadSeed(SPEC)
      }
    )
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, HOOKS_FLOOR, {}, { crate: CRATE })
    assertManifest(FAMILY, caseIds, HOOKS_FLOOR, { crate: CRATE })
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, HOOKS_FLOOR)
  })
})
