/**
 * The sideload launch oracle (92.2-12, D-12a, D-13, D-16, D-18): what the deployed TypeScript does when the Rust launch funnel
 * asks it to launch a sideloaded game, that is `storeManagerCommon` `launchGame` as `SideloadGame.launch` reaches it, recorded as
 * `golden/launch/<case>.json` in the `gamelib-sideload` fixtures. 92.2-14 replays the goldens against the `gamelib-sideload` launch.
 *
 * Every case drives the real `answerFunnelHook` `launch` op (or, for `stop`, the real `SideloadGame.stop`) over the rig of
 * `nileOracle/launchRig.ts` parameterised with runner `sideload` and the seed of `nileOracle/sideloadRig.ts`: the real
 * `SideloadLibraryManager` and `SideloadGame`, the real `launchGame`, the real funnel and `buildLaunchHooks`, the real
 * `createRunnerAdapter` on the scripted transport, and the call-recording launcher, wine command runner and `spawnAsync` of the
 * rig. The game's executable is a real file in the fake HOME (D-18), so the native X_OK probe and the `chmod` are real; a `chmod`
 * spy records every mode asked (`chmodCalls`) and the file's mode before and after (`executableMode`). Nothing is spawned.
 *
 * Golden shape: the one `golden/launch` of nile documents (`launchRig.ts` `golden`), plus
 *   - `windowRaises`: every `windowRaiser.raise` the launch made (the macOS wine path raises the window before the wine
 *     command, by the executable's base name; recorded as it is, the pending todo
 *     `2026-12-06-sideload-window-raise-misses-launcher-stub-games` is not folded);
 *   - `chmodCalls` and `executableMode` (native cases).
 * `result.returned` is the funnel's `{ launched, rotated }` answer. The `sideload`-specific entries: `known-fix-reader` runs the
 * real known-fix reader for runner sideload over decoy files named as an undefined store would name them (the reader must never
 * look up `<id>-undefined.json`, D-12a, parity at HEAD), and `umu-*` runs the real `resolveLaunchUmuId` (`launchGame` itself
 * never reaches it for sideload: the GAMEID is added by the wine command runner, which the rig fakes).
 *
 * Replies are built here and labelled synthetic (D-05); 92.2-03 and 92.2-06 real captures are not involved (sideload spawns no
 * runner binary).
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import {
  chmodSync,
  mkdirSync,
  promises as fsPromises,
  statSync,
  writeFileSync
} from 'fs'
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import type { NileRunnerStep } from 'backend/testUtils/nileOracle/scriptedRunner'
import * as i18nextModule from 'i18next'
import {
  englishTranslator,
  withNileLaunchRig,
  type LaunchInput,
  type LaunchRig,
  type LaunchRigOptions,
  type Outcome
} from 'backend/testUtils/nileOracle/launchRig'
import {
  sideloadEntry,
  sideloadSeed,
  SIDELOAD_APP,
  type SideloadSpec
} from 'backend/testUtils/nileOracle/sideloadRig'
import {
  readKnownFixLaunchOverridesSync,
  readKnownFixes
} from 'backend/launchrust/knownFixTwins'
import { resolveLaunchUmuId } from 'backend/storeManagers/storeManagerCommon/umuGameId'
import type { GameSettings, LaunchOption, WineInstallation } from 'common/types'

const FAMILY = 'launch'
const CRATE = 'gamelib-sideload' as const
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const LAUNCH_FLOOR = 40

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const LAUNCH_NOTE =
  'synthetic sideload run (D-05): the game exits cleanly; a sideload spawns no runner binary, so no capture exists'
const NO_RUNNER_NOTE =
  'no runner call: the wine path hands the command to the wine command runner (recorded in wineCommands), nothing else is asked'
const STOP_NOTE =
  'no runner call: stop asks Rust to end the tracked run (`launch_tracked_kill` answers 1, synthetic) and then the wine server'

const EXITS = (): NileRunnerStep[] => [
  {
    label: 'synthetic: the game exits cleanly',
    match: () => true,
    reply: { stdout: '', stderr: '' }
  }
]

interface LaunchCase {
  id: string
  platform: OraclePlatform
  entry: string
  quirk?: string
  replyNote: string
  /** The sideloaded game's entry and executable. */
  spec: SideloadSpec
  rig: Omit<LaunchRigOptions, 'platform' | 'seed'>
  launch?: LaunchInput
  /** A case with a flow of its own; the default is one funnel `launch`. */
  run?: (rig: LaunchRig) => Promise<Outcome>
}

const wine = (
  type: WineInstallation['type'],
  bin: string,
  name: string
): WineInstallation => ({ bin, name, type }) as WineInstallation

const CROSSOVER = wine(
  'crossover',
  '/opt/oracle-wine/crossover/bin/wine',
  'CrossOver 24'
)
const PLAIN_WINE = wine('wine', '/opt/oracle-wine/wine/bin/wine', 'Wine 9')
const PROTON = wine('proton', '/opt/oracle-wine/proton/proton', 'Proton 9')

const withWine = (
  wineVersion: WineInstallation,
  more: Partial<GameSettings> = {}
): Partial<GameSettings> => ({
  wineVersion,
  winePrefix: '/opt/oracle-prefix',
  ...more
})

const WINE_PREPARED = {
  success: true,
  envVars: { WINEPREFIX: '/opt/oracle-prefix' }
}

/** What an install of each host calls its platform (native on that host). */
const NATIVE_PLATFORM: Record<OraclePlatform, string> = {
  darwin: 'Mac',
  linux: 'linux',
  win32: 'Windows'
}

const native = (
  variant: string,
  platform: OraclePlatform,
  body: Partial<LaunchCase> = {}
): LaunchCase => ({
  id: `${variant}--${platform}`,
  platform,
  entry: 'answerFunnelHook launch',
  replyNote: LAUNCH_NOTE,
  spec: {
    platform: NATIVE_PLATFORM[platform],
    executable:
      platform === 'win32' ? 'Games/Oracle/game.exe' : 'Games/Oracle/game',
    // Windows has no exec bit (its X_OK probe only asks that the file exists), so the file is made executable here.
    ...(platform === 'win32' ? { mode: 0o755 } : {})
  },
  rig: { runnerSteps: EXITS() },
  ...body
})

/** A Windows install on a host that is not Windows: the wine path. */
const viaWine = (
  variant: string,
  platform: 'darwin' | 'linux',
  body: Partial<LaunchCase> & { wineVersion?: WineInstallation } = {}
): LaunchCase => {
  const { wineVersion = PLAIN_WINE, ...rest } = body
  return {
    id: `${variant}--${platform}`,
    platform,
    entry: 'answerFunnelHook launch',
    replyNote: NO_RUNNER_NOTE,
    spec: { platform: 'Windows', executable: 'Games/Oracle/game.exe' },
    ...rest,
    rig: {
      runnerSteps: [],
      gameSettings: withWine(wineVersion),
      launcher: { prepareWineLaunch: WINE_PREPARED },
      ...rest.rig
    }
  }
}

const stopCase = (
  variant: string,
  platform: OraclePlatform,
  body: Partial<LaunchCase> & Pick<LaunchCase, 'spec'>
): LaunchCase => ({
  id: `${variant}--${platform}`,
  platform,
  entry: 'SideloadGame.stop',
  replyNote: STOP_NOTE,
  run: (rig) => rig.call(() => rig.game().stop()),
  ...body,
  rig: { runnerSteps: [], ...body.rig }
})

const WIN_SPEC: SideloadSpec = {
  platform: 'Windows',
  executable: 'Games/Oracle/game.exe'
}

const CASES: LaunchCase[] = [
  // A browser game opens no window in this build: the launch rejects and the funnel answers false.
  ...PLATFORMS.map((platform) =>
    native('browser-url', platform, {
      spec: { platform: 'Browser', browserUrl: 'https://example.invalid/play' },
      rig: { runnerSteps: [] },
      replyNote:
        'no runner call: a browser game is refused before anything is prepared'
    })
  ),
  // The native path: X_OK probe, chmod 0o775 on linux and a non-.app mac file, then the runner call, then chmod again.
  native('native-linux', 'linux'),
  native('native-linux-executable', 'linux', {
    spec: { platform: 'linux', executable: 'Games/Oracle/game', mode: 0o755 }
  }),
  native('native-mac-file', 'darwin'),
  native('native-mac-file-executable', 'darwin', {
    spec: { platform: 'Mac', executable: 'Games/Oracle/game', mode: 0o755 }
  }),
  native('native-mac-app', 'darwin', {
    spec: { platform: 'Mac', executable: 'Applications/Oracle.app' }
  }),
  native('native-mac-app-missing', 'darwin', {
    spec: {
      platform: 'Mac',
      executable: 'Applications/Oracle.app',
      noFile: true
    }
  }),
  native('native-win32', 'win32'),
  native('native-win32-wrappers', 'win32', {
    rig: { runnerSteps: EXITS(), launcher: { setupWrappers: ['gamemoderun'] } }
  }),
  native('native-wrappers', 'linux', {
    spec: { platform: 'linux', executable: 'Games/Oracle/game', mode: 0o755 },
    rig: {
      runnerSteps: EXITS(),
      launcher: { setupWrappers: ['gamemoderun', 'mangohud'] }
    }
  }),
  native('native-env', 'linux', {
    spec: { platform: 'linux', executable: 'Games/Oracle/game', mode: 0o755 },
    rig: {
      runnerSteps: EXITS(),
      launcher: {
        setupWrapperEnvVars: { FROM_WRAPPER: '1', SHARED: 'wrapper' },
        setupEnvVars: { FROM_SETTINGS: '1', SHARED: 'settings' },
        getKnownFixesEnvVariables: { FROM_FIX: '1', SHARED: 'fix' }
      }
    }
  }),
  // The wine path: the macOS raise first, then the wine command.
  viaWine('wine', 'darwin', { wineVersion: CROSSOVER }),
  viaWine('wine', 'linux'),
  viaWine('wine-proton', 'linux', { wineVersion: PROTON }),
  viaWine('wine-wrappers', 'linux', {
    rig: {
      launcher: {
        prepareWineLaunch: WINE_PREPARED,
        setupWrappers: ['gamemoderun', 'mangohud']
      }
    }
  }),
  viaWine('wine-known-fix-env', 'linux', {
    rig: {
      launcher: {
        prepareWineLaunch: {
          ...WINE_PREPARED,
          knownFixEnv: { PROTON_NO_ESYNC: '1' }
        }
      }
    }
  }),
  // The settings' target executable replaces the entry's.
  viaWine('wine-target-exe', 'darwin', {
    rig: {
      gameSettings: withWine(PLAIN_WINE, { targetExe: '/opt/oracle/other.exe' })
    }
  }),
  // The arguments: the settings' launcher args and the passthrough args.
  ...PLATFORMS.map((platform) =>
    platform === 'win32'
      ? native('launcher-args', platform, {
          launch: { args: ['--passthrough', '-x'] },
          rig: {
            runnerSteps: EXITS(),
            gameSettings: { launcherArgs: "-one 'two words'" }
          }
        })
      : viaWine('launcher-args', platform, {
          launch: { args: ['--passthrough', '-x'] },
          rig: {
            gameSettings: withWine(PLAIN_WINE, {
              launcherArgs: "-one 'two words'"
            })
          }
        })
  ),
  // The launch option and a skipped version check do not reach a sideload launch.
  native('launch-option-ignored', 'linux', {
    spec: { platform: 'linux', executable: 'Games/Oracle/game', mode: 0o755 },
    launch: {
      launchArguments: {
        type: 'basic',
        parameters: '-windowed'
      } as LaunchOption,
      skipVersionCheck: true
    }
  }),
  // A game with no executable: nothing to launch, the funnel answers false.
  native('no-executable', 'linux', {
    spec: { platform: 'Browser' },
    rig: { runnerSteps: [] },
    replyNote: 'no runner call: the entry has no executable'
  }),
  // The prepare step refuses: the dialog, the log line, no launch.
  ...PLATFORMS.map((platform) =>
    native('prepare-fails', platform, {
      rig: {
        runnerSteps: [],
        launcher: {
          prepareLaunch: { success: false, failureReason: 'synthetic refusal' }
        }
      },
      replyNote: 'no runner call: the prepare step refuses'
    })
  ),
  viaWine('prepare-fails-silent', 'linux', {
    rig: { launcher: { prepareLaunch: { success: false } } }
  }),
  // A launcher step throws: the funnel writes the exception and answers false.
  native('launcher-throws', 'linux', {
    rig: {
      runnerSteps: [],
      launcher: { throws: { setupWrappers: 'synthetic launcher failure' } }
    },
    replyNote: 'no runner call: a launcher step throws'
  }),
  // The runner fails: the exit is an error the launch lets through.
  native('runner-fails', 'linux', {
    spec: { platform: 'linux', executable: 'Games/Oracle/game', mode: 0o755 },
    rig: {
      runnerSteps: [
        {
          label: 'synthetic: the game fails to start',
          match: () => true,
          reply: {
            stdout: '',
            stderr: 'synthetic failure',
            error: 'synthetic failure'
          }
        }
      ]
    }
  }),
  // The log hand-off the funnel sends.
  native('log-disabled', 'linux', {
    spec: { platform: 'linux', executable: 'Games/Oracle/game', mode: 0o755 },
    launch: { log: { disabled: true, rotate: false } }
  }),
  // The known-fix reader, as a sideload reaches it: no store word, so no file name is built (D-12a).
  ...PLATFORMS.map(
    (platform): LaunchCase => ({
      id: `known-fix-reader--${platform}`,
      platform,
      entry: 'readKnownFixes, readKnownFixLaunchOverridesSync',
      replyNote: 'no runner call: the reader answers from disk only',
      spec: WIN_SPEC,
      rig: { runnerSteps: [] },
      run: (rig) =>
        rig.call(() => {
          const { paths } = rig.caseRig.deps
          // The files the reader would open if it built a name from an undefined store; it must open none.
          const decoy = `${SIDELOAD_APP}-${String(undefined)}.json`
          // The bundled layer is the repo's own `public/fixes` (a symlink in the profile): nothing is written there.
          for (const dir of [paths.localFixesPath, paths.fixesPath]) {
            if (!dir.startsWith(rig.profile.home)) {
              throw new Error('a decoy must stay inside the fake HOME')
            }
            mkdirSync(dir, { recursive: true })
            writeFileSync(
              join(dir, decoy),
              JSON.stringify({
                launchArgs: ['--decoy'],
                exeOverride: 'decoy.exe'
              })
            )
          }
          return {
            tier1: readKnownFixes({ paths }, SIDELOAD_APP, 'sideload'),
            overrides: readKnownFixLaunchOverridesSync(
              { paths },
              SIDELOAD_APP,
              'sideload',
              rig.installPath
            )
          }
        })
    })
  ),
  // The umu id lookup (`resolveLaunchUmuId`), which a sideload's GAMEID rides on.
  ...[
    ['umu-gameid', { id: 'umu-1234567' }],
    ['umu-gameid-miss', { id: null }],
    ['umu-lookup-rejects', { rejects: 'synthetic umu lookup failure' }]
  ].map(
    ([variant, umuId]): LaunchCase => ({
      id: `${variant as string}--linux`,
      platform: 'linux',
      entry: 'resolveLaunchUmuId',
      replyNote:
        'no runner call: the lookup is one Rust channel (`info_umu_get`, synthetic)',
      spec: WIN_SPEC,
      rig: { runnerSteps: [], umuId: umuId as LaunchRigOptions['umuId'] },
      run: (rig) =>
        rig.call(() =>
          resolveLaunchUmuId(rig.caseRig.deps, SIDELOAD_APP, 'sideload')
        )
    })
  ),
  // Stop: the tracked kill for the game, then for wine and the wine server when the install is not native.
  stopCase('stop-native', 'linux', {
    spec: { platform: 'linux', executable: 'Games/Oracle/game', mode: 0o755 }
  }),
  stopCase('stop-native', 'win32', { spec: WIN_SPEC }),
  stopCase('stop-wine', 'darwin', {
    spec: WIN_SPEC,
    rig: { gameSettings: withWine(PLAIN_WINE) }
  }),
  stopCase('stop-wine', 'linux', {
    spec: WIN_SPEC,
    rig: { gameSettings: withWine(PROTON) }
  }),
  stopCase('stop-wineserver', 'linux', {
    spec: WIN_SPEC,
    rig: {
      gameSettings: withWine({
        ...PLAIN_WINE,
        wineserver: '/opt/oracle-wine/wine/bin/wineserver'
      })
    }
  }),
  stopCase('stop-no-executable', 'linux', {
    spec: { platform: 'Browser', browserUrl: 'https://example.invalid/play' }
  }),
  // A failing kill is logged and stopping goes on.
  stopCase('stop-kill-rejects', 'linux', {
    spec: WIN_SPEC,
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      channels: {
        launch_tracked_kill: () => {
          throw new Error('synthetic kill failure')
        }
      }
    }
  }),
  stopCase('stop-kill-rejects-native', 'darwin', {
    spec: { platform: 'Mac', executable: 'Games/Oracle/game', mode: 0o755 },
    rig: {
      channels: {
        launch_tracked_kill: () => {
          throw new Error('synthetic kill failure')
        }
      }
    }
  })
]

const caseIds = CASES.map((c) => c.id)

const modeOf = (path: string): string | null => {
  try {
    return `0o${(statSync(path).mode & 0o777).toString(8)}`
  } catch {
    return null
  }
}

describe('golden/launch', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    const chmodCalls: Array<{ path: string; mode: string }> = []
    const chmodSpy = jest.spyOn(fsPromises, 'chmod')
    const i18nSpy = jest.spyOn(
      i18nextModule.default as unknown as {
        t: (...args: unknown[]) => unknown
      },
      't'
    )
    try {
      await withNileLaunchRig(
        async (rig) => {
          const { executable } = sideloadEntry(rig.profile, c.spec)
          const modeBefore = executable ? modeOf(executable) : null
          chmodSpy.mockImplementation(((path: string, mode: number) => {
            chmodCalls.push({
              path: rig.profile.normalise(String(path)),
              mode: `0o${mode.toString(8)}`
            })
            // Pass through: the file really changes, as in production.
            chmodSync(path, mode)
            return Promise.resolve()
          }) as typeof fsPromises.chmod)
          // The shared helper reads the default `i18next` object, which the rig's own spy leaves as the key-answering mock.
          const english = await englishTranslator()
          i18nSpy.mockImplementation((...args: unknown[]) => english.t(...args))
          const windowRaises: unknown[] = []
          const { windowRaiser } = rig.caseRig.deps
          windowRaiser.raise = ((_deps: unknown, options: unknown) => {
            windowRaises.push(rig.profile.normaliseValue(options))
            rig.step('windowRaiser.raise')
            return Promise.resolve()
          }) as typeof windowRaiser.raise
          const outcome = await (c.run
            ? c.run(rig)
            : rig.launch({ args: [], ...c.launch }))
          await rig.settle()
          rig.caseRig.runner.expectAllConsumed()
          const golden = rig.golden({
            family: FAMILY,
            id: c.id,
            platform: c.platform,
            entry: c.entry,
            input: {
              launch: c.launch ?? {},
              spec: c.spec,
              game: c.rig.game ?? {},
              gameSettings: c.rig.gameSettings ?? {},
              settings: c.rig.settings ?? {},
              launcher: c.rig.launcher ?? {},
              ...(c.rig.knownFix ? { knownFix: c.rig.knownFix } : {}),
              ...(c.rig.umuId ? { umuId: c.rig.umuId } : {}),
              ...(c.quirk ? { quirk: c.quirk } : {})
            },
            outcome,
            replyNote: c.replyNote
          })
          writeOrCompareGolden(
            FAMILY,
            c.id,
            {
              ...golden,
              windowRaises,
              chmodCalls,
              executableMode: {
                before: modeBefore,
                after: executable ? modeOf(executable) : null
              }
            },
            { crate: CRATE }
          )
        },
        {
          ...c.rig,
          platform: c.platform,
          runner: 'sideload',
          game: { appName: SIDELOAD_APP },
          seed: sideloadSeed(c.spec)
        }
      )
    } finally {
      chmodSpy.mockRestore()
      i18nSpy.mockRestore()
    }
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, LAUNCH_FLOOR, {}, { crate: CRATE })
    assertManifest(FAMILY, caseIds, LAUNCH_FLOOR, { crate: CRATE })
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_FLOOR)
  })
})
