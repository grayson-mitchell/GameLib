/**
 * The nile launch oracle (92.2-10, D-13, D-16, D-18): what the deployed TypeScript does when the Rust launch funnel asks it
 * to launch an Amazon game, recorded as `golden/launch/<case>.json` in the `gamelib-nile` fixtures. 92.2-19 replays the
 * goldens against the Rust nile launch.
 *
 * Every case drives the real `answerFunnelHook` `launch` op, so the real `NileGame.launch` runs the way production reaches
 * it: over the real `buildLaunchHooks`, the real `NileLibraryManager.runRunnerCommand`, the real `createRunnerAdapter` on the
 * scripted transport of `nileOracle/scriptedRunner.ts`, and the call-recording launcher and wine command runner of
 * `nileOracle/launchRig.ts`. No module is mocked: the spies only record and pass through (or answer a seam). Nothing is
 * spawned, no network is reached and the case's HOME is a fresh `createFakeHomeProfile()` (D-18).
 *
 * Replies. 92.2-03 (real nile captures) has not run, so every reply here is built in this file and labelled synthetic
 * (D-05): the game exits cleanly, or fails. `replyNote` says which lines of the TypeScript the reply stands in for.
 *
 * The golden shape is
 *   { family, case, platform, entry, input, reply, runnerCalls, delivered, result, rust, threw, replyNote,
 *     launcherCalls, wineCommands, spawnAsync, statusUpdates, dialogs, bus, logs, writerLines, settingWrites, timeline }
 * `input` is what the case was given (`launch` the funnel frame, `game`, `gameSettings`, `settings`, `launcher`, `knownFix`,
 * `umuId`, `umuInstalled`, and `quirk` when the case pins a recorded oddity of the TS, D-13). `result.returned` is the
 * funnel's `{ launched, rotated }` answer. `runnerCalls` are the `launch_runner_call` requests (the `env` holds only the
 * pairs GameLib added, never a host variable), which carry `wrappers`, `logMessagePrefix` (`Launching <title>`) and
 * `spawnClass: game`.
 *
 * The completed todo `2026-11-28-nile-has-no-override-exe-so-an-amazon-exe-override-launches-nothing` is recorded as parity:
 * every source of an executable override is ignored with one warning and the argv never carries one.
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  listTranscriptIds,
  syncManifest,
  writeOrCompareGolden,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import type { NileRunnerStep } from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  withNileLaunchRig,
  type LaunchInput,
  type LaunchRig,
  type LaunchRigOptions,
  type Outcome
} from 'backend/testUtils/nileOracle/launchRig'
import type { GameSettings, LaunchOption, WineInstallation } from 'common/types'
import { transcriptFor } from './libraryRig'

const FAMILY = 'launch'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const LAUNCH_FLOOR = 51

// ---------------------------------------------------------------------------------------------
// Synthetic replies, labelled as such (D-05). None of them is a capture.
// ---------------------------------------------------------------------------------------------

const isLaunch = (parts: readonly string[]): boolean => parts[0] === 'launch'

const LAUNCH_NOTE =
  'synthetic nile launch answer (D-05): the game exits cleanly; 92.2-03 owns the real launch capture'

interface LaunchCase {
  /** `<variant>` is `<variant>--<platform>`. */
  id: string
  platform: OraclePlatform
  entry: string
  /** A recorded oddity of the TS this case pins (D-13). */
  quirk?: string
  replyNote: string
  rig: Omit<LaunchRigOptions, 'platform'>
  /** The `stopWine` argument a stop case passed (recorded in the input; the Rust replay reads it back). */
  stopWine?: boolean
  /** The 92.2-06 lifecycle transcripts this case feeds (`launch` here; the check at the end proves each is fed). */
  feeds?: readonly string[]
  /** Runs after the rig is built and before the entry (writes the files the case needs). */
  prepare?: (rig: LaunchRig) => void
  launch?: LaunchInput
  /** A case with a flow of its own; the default is one funnel `launch`. */
  run?: (rig: LaunchRig) => Promise<Outcome>
}

const launchCase = (
  variant: string,
  platform: OraclePlatform,
  body: Partial<LaunchCase> & Pick<LaunchCase, 'rig'>
): LaunchCase => ({
  id: `${variant}--${platform}`,
  platform,
  entry: 'answerFunnelHook launch',
  replyNote: LAUNCH_NOTE,
  ...body
})

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

/** Wine installations that exist nowhere: only their shape and `type` reach the argv. */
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

/** The settings an Amazon (Windows) install on a non-Windows host runs with. */
const withWine = (
  wineVersion: WineInstallation,
  more: Partial<GameSettings> = {}
): Partial<GameSettings> => ({
  wineVersion,
  winePrefix: '/opt/oracle-prefix',
  ...more
})

/** What a wine launch's prepare step answers: a prefix variable, so the env shows where wine's output joins. */
const WINE_PREPARED = {
  success: true,
  envVars: { WINEPREFIX: '/opt/oracle-prefix' }
}

const altExe = (executable: string): LaunchOption => ({
  type: 'altExe',
  executable: executable as never
})

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

/** One case per platform, from a builder. */
const everywhere = (
  variant: string,
  build: (
    platform: OraclePlatform
  ) => Partial<LaunchCase> & Pick<LaunchCase, 'rig'>
): LaunchCase[] =>
  PLATFORMS.map((platform) => launchCase(variant, platform, build(platform)))

/** The settings a platform's install runs with: wine on a non-Windows host, none on Windows (nile runs the exe itself). */
const platformSettings = (
  platform: OraclePlatform,
  more: Partial<GameSettings> = {}
): Partial<GameSettings> =>
  platform === 'win32' ? { ...more } : withWine(PLAIN_WINE, more)

const platformLauncher = (platform: OraclePlatform) =>
  platform === 'win32' ? {} : { prepareWineLaunch: WINE_PREPARED }

/** Recorded as it is (D-13): a proton launch without umu and without wrappers hands nile `--wrapper ' "<proton>" waitforexitandrun'`, a leading space. */
const PROTON_SPACE_QUIRK =
  'a proton launch with no umu and no wrappers builds the `--wrapper` value as `${wrapper} "${bin}" waitforexitandrun` with an empty wrapper, so it starts with a space'

const RUNNER_FAILED: NileRunnerStep = {
  label: 'synthetic: nile launch fails',
  match: isLaunch,
  reply: {
    stdout: '',
    stderr: 'synthetic nile launch failure',
    error: 'synthetic nile launch failure'
  }
}

/**
 * The lifecycle transcripts of 92.2-06 this family owns (`parsers.oracle.test.ts` names them as owned by the launch and
 * uninstall ports), each with its `--linux` and `--win32` twin. The uninstall port's is not this family's. Every id is fed by a
 * case below; the check at the end of the file proves it.
 */
const OWNED_TRANSCRIPTS = ['launch'] as const

/** The real capture of `nile launch` (the platform's twin): the game runs until the capture's cap ends it with SIGTERM. */
const realLaunch = (platform: OraclePlatform): NileRunnerStep => {
  const id = transcriptFor('launch', platform)
  return {
    label: id,
    transcript: id,
    match: isLaunch,
    ...(platform === 'win32' ? { crlf: true } : {})
  }
}

const REAL_LAUNCH_NOTE =
  'the real nile launch capture of 92.2-06 (the platform twin): nile prints its launcher lines and the capture ends the run with SIGTERM at its cap, so the run answers `Process terminated with signal SIGTERM` and the launch answers not launched'

const EXE_NOTE =
  'synthetic nile launch answer (D-05): the game exits cleanly; the warning is the TS line that ignores an executable override (todo 2026-11-28, r52-D1)'

const STOP_NOTE =
  'no nile call: stop asks Rust to end the tracked run (`launch_tracked_kill` answers 1, synthetic) and then the wine server'

/** The golden of a stop: the real `NileGame.stop` after the kill channel, as the funnel's caller reaches it. */
const stopCase = (
  variant: string,
  platform: OraclePlatform,
  body: Partial<LaunchCase> & Pick<LaunchCase, 'rig'> & { stopWine?: boolean }
): LaunchCase => {
  const { stopWine, ...rest } = body
  return launchCase(variant, platform, {
    entry: 'NileGame.stop',
    replyNote: STOP_NOTE,
    run: (rig) => rig.call(() => rig.game().stop(stopWine)),
    ...(stopWine === undefined ? {} : { stopWine }),
    ...rest,
    rig: { runnerSteps: [], ...rest.rig }
  })
}

/**
 * What a case's extra Rust channels answer, as the golden records them: the answer, or the text of the throw. The Rust replay
 * reads this back to script the same channel (the two this family overrides take no arguments).
 */
const describeChannels = (
  channels: NonNullable<LaunchRigOptions['channels']>
): Record<string, { answer: unknown } | { throws: string }> =>
  Object.fromEntries(
    Object.entries(channels).map(([channel, answer]) => {
      try {
        return [channel, { answer: answer([]) }]
      } catch (error) {
        return [
          channel,
          { throws: error instanceof Error ? error.message : String(error) }
        ]
      }
    })
  )

const CASES: LaunchCase[] = [
  // The wine path, per wine kind.
  launchCase('wine', 'darwin', {
    rig: {
      gameSettings: withWine(CROSSOVER),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('wine', 'linux', {
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('wine-proton', 'linux', {
    quirk: PROTON_SPACE_QUIRK,
    rig: {
      gameSettings: withWine(PROTON),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('native', 'win32', { rig: {} }),
  // The wrappers, as `--wrapper shlex.join`.
  ...everywhere('wrappers', (platform) => ({
    rig: {
      gameSettings: platformSettings(platform),
      launcher: {
        ...platformLauncher(platform),
        setupWrappers: ['gamemoderun', 'mangohud', '--dlsym path with space']
      }
    }
  })),
  // The umu id (linux only: `isUmuSupported` needs linux, proton and an installed umu).
  launchCase('umu-gameid', 'linux', {
    rig: {
      gameSettings: withWine(PROTON),
      launcher: { prepareWineLaunch: WINE_PREPARED },
      umuInstalled: true,
      umuId: { id: 'umu-1234567' }
    }
  }),
  launchCase('umu-gameid-miss', 'linux', {
    rig: {
      gameSettings: withWine(PROTON),
      launcher: { prepareWineLaunch: WINE_PREPARED },
      umuInstalled: true,
      umuId: { id: null }
    }
  }),
  launchCase('umu-lookup-rejects', 'linux', {
    rig: {
      gameSettings: withWine(PROTON),
      launcher: { prepareWineLaunch: WINE_PREPARED },
      umuInstalled: true,
      umuId: { rejects: 'synthetic umu lookup failure' }
    }
  }),
  launchCase('umu-not-installed', 'linux', {
    quirk: PROTON_SPACE_QUIRK,
    rig: {
      gameSettings: withWine(PROTON),
      launcher: { prepareWineLaunch: WINE_PREPARED },
      umuId: { id: 'umu-1234567' }
    }
  }),
  launchCase('umu-disabled', 'linux', {
    quirk: PROTON_SPACE_QUIRK,
    rig: {
      gameSettings: withWine(PROTON, { disableUMU: true }),
      launcher: { prepareWineLaunch: WINE_PREPARED },
      umuInstalled: true,
      umuId: { id: 'umu-1234567' }
    }
  }),
  // nile cannot launch another executable: every source of an override is ignored with one warning (todo 2026-11-28).
  ...everywhere('exe-override-ignored', (platform) => ({
    replyNote: EXE_NOTE,
    launch: { launchArguments: altExe('Alt.exe') },
    rig: {
      gameSettings: platformSettings(platform, { targetExe: 'Setting.exe' }),
      launcher: platformLauncher(platform),
      knownFix: { value: { launchArgs: [], exeOverride: 'Fix.exe' } }
    }
  })),
  launchCase('exe-override-alt-only', 'darwin', {
    replyNote: EXE_NOTE,
    launch: { launchArguments: altExe('Alt.exe') },
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('exe-override-setting-only', 'darwin', {
    replyNote: EXE_NOTE,
    rig: {
      gameSettings: withWine(PLAIN_WINE, { targetExe: 'Setting.exe' }),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('exe-override-known-fix-only', 'darwin', {
    replyNote: EXE_NOTE,
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      launcher: { prepareWineLaunch: WINE_PREPARED },
      knownFix: { value: { launchArgs: [], exeOverride: 'Fix.exe' } }
    }
  }),
  launchCase('exe-override-known-fix-rejects', 'darwin', {
    replyNote: EXE_NOTE,
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      launcher: { prepareWineLaunch: WINE_PREPARED },
      knownFix: { rejects: 'synthetic known-fix failure' }
    }
  }),
  // The arguments: the launch option's parameters, the settings' launcher args, the known fix's and the passthrough args.
  ...everywhere('launch-args', (platform) => ({
    launch: {
      launchArguments: {
        type: 'basic',
        parameters: '-windowed --lang "en US"'
      } as LaunchOption,
      args: ['--passthrough', '--wrapper', 'evil']
    },
    rig: {
      gameSettings: platformSettings(platform, {
        launcherArgs: "-one 'two words'"
      }),
      launcher: platformLauncher(platform),
      knownFix: { value: { launchArgs: ['--fix-arg'], exeOverride: null } }
    }
  })),
  launchCase('launch-args-none', 'linux', {
    launch: { launchArguments: { type: 'dlc' } as LaunchOption },
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  // The environment the launch composes.
  ...everywhere('known-fix-env', (platform) => ({
    rig: {
      gameSettings: platformSettings(platform),
      launcher: {
        ...platformLauncher(platform),
        setupWrapperEnvVars: { ORACLE_WRAPPER_ENV: 'wrapper' },
        setupEnvVars: { ORACLE_SETTINGS_ENV: 'settings' },
        getKnownFixesEnvVariables: {
          ORACLE_FIX_ENV: 'fix',
          ORACLE_SETTINGS_ENV: 'overridden-by-the-fix'
        },
        prepareWineLaunch:
          platform === 'win32'
            ? undefined
            : {
                success: true,
                envVars: {
                  WINEPREFIX: '/opt/oracle-prefix',
                  ORACLE_FIX_ENV: 'overridden-by-wine'
                }
              }
      }
    }
  })),
  launchCase('offline-setting', 'darwin', {
    rig: {
      gameSettings: withWine(PLAIN_WINE, { offlineMode: true }),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('engine-overlay', 'linux', {
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      engineOverlay: { winePrefix: '/opt/oracle-overlay-prefix' },
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  // Failures.
  ...everywhere('prepare-fails', (platform) => ({
    rig: {
      gameSettings: platformSettings(platform),
      runnerSteps: [],
      launcher: {
        prepareLaunch: {
          success: false,
          failureReason: 'synthetic prepare failure'
        }
      }
    }
  })),
  launchCase('wine-prepare-fails', 'darwin', {
    rig: {
      gameSettings: withWine(CROSSOVER),
      runnerSteps: [],
      launcher: {
        prepareWineLaunch: {
          success: false,
          failureReason: 'synthetic wine prepare failure'
        }
      }
    }
  }),
  launchCase('wine-prepare-fails', 'linux', {
    rig: {
      gameSettings: withWine(PROTON),
      runnerSteps: [],
      launcher: {
        prepareWineLaunch: {
          success: false,
          failureReason: 'synthetic wine prepare failure'
        }
      }
    }
  }),
  launchCase('wine-prepare-fails-silent', 'linux', {
    quirk:
      'a wine prepare that fails with no reason writes `Launch aborted: undefined` to the game log and shows no dialog',
    rig: {
      gameSettings: withWine(PROTON),
      runnerSteps: [],
      launcher: { prepareWineLaunch: { success: false } }
    }
  }),
  ...everywhere('runner-error', (platform) => ({
    replyNote:
      'synthetic nile launch failure (D-05): the run answers an error, the `Error launching game:` line is the TS',
    rig: {
      gameSettings: platformSettings(platform),
      launcher: platformLauncher(platform),
      runnerSteps: [RUNNER_FAILED]
    }
  })),
  // The real capture of the launch (92.2-06): fed to the launch, the way the install oracle feeds its own.
  ...everywhere('launch-real', (platform) => ({
    replyNote: REAL_LAUNCH_NOTE,
    feeds: ['launch'],
    rig: {
      gameSettings: platformSettings(platform),
      launcher: platformLauncher(platform),
      runnerSteps: [realLaunch(platform)]
    }
  })),
  launchCase('launcher-throws', 'darwin', {
    replyNote:
      'no nile call: a launcher step throws and the funnel turns it into `launched: false` (the exception lines are the TS)',
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      launcher: {
        prepareWineLaunch: WINE_PREPARED,
        throws: { setupWrappers: 'synthetic wrapper failure' }
      },
      runnerSteps: []
    }
  }),
  launchCase('settings-reject', 'darwin', {
    replyNote:
      'no nile call: the engine launch-settings channel answers a non-object and the launch throws before anything runs',
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      channels: { engine_launch_settings_get: () => 'not an object' },
      runnerSteps: []
    }
  }),
  // The log hand-off the funnel sends.
  launchCase('log-disabled', 'linux', {
    launch: { log: { disabled: true, rotate: false } },
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('rotation-not-owed', 'darwin', {
    launch: { log: { disabled: false, rotate: false } },
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('skip-version-check', 'win32', {
    launch: { skipVersionCheck: true },
    rig: {}
  }),
  // Stop.
  stopCase('stop', 'win32', { rig: {}, stopWine: true }),
  stopCase('stop-wine', 'darwin', {
    rig: { gameSettings: withWine(PLAIN_WINE) }
  }),
  stopCase('stop-wine', 'linux', {
    rig: { gameSettings: withWine(PROTON) }
  }),
  stopCase('stop-wineserver', 'linux', {
    rig: {
      gameSettings: withWine({
        ...PLAIN_WINE,
        wineserver: '/opt/oracle-wine/wine/bin/wineserver'
      })
    }
  }),
  stopCase('stop-keep-wine', 'darwin', {
    rig: { gameSettings: withWine(PLAIN_WINE) },
    stopWine: false
  }),
  stopCase('stop-kill-rejects', 'linux', {
    rig: {
      gameSettings: withWine(PLAIN_WINE),
      channels: {
        launch_tracked_kill: () => {
          throw new Error('synthetic kill failure')
        }
      }
    }
  })
]

const caseIds = CASES.map((c) => c.id)

describe('golden/launch', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withNileLaunchRig(
      async (rig) => {
        c.prepare?.(rig)
        const outcome = await (c.run
          ? c.run(rig)
          : rig.launch({ args: [], ...c.launch }))
        await rig.settle()
        rig.caseRig.runner.expectAllConsumed()
        writeOrCompareGolden(
          FAMILY,
          c.id,
          rig.golden({
            family: FAMILY,
            id: c.id,
            platform: c.platform,
            entry: c.entry,
            input: {
              launch: c.launch ?? {},
              game: c.rig.game ?? {},
              gameSettings: c.rig.gameSettings ?? {},
              settings: c.rig.settings ?? {},
              launcher: c.rig.launcher ?? {},
              ...(c.rig.knownFix ? { knownFix: c.rig.knownFix } : {}),
              ...(c.rig.umuId ? { umuId: c.rig.umuId } : {}),
              ...(c.rig.umuInstalled ? { umuInstalled: true } : {}),
              ...(c.rig.engineOverlay
                ? { engineOverlay: c.rig.engineOverlay }
                : {}),
              ...(c.rig.channels
                ? { channels: describeChannels(c.rig.channels) }
                : {}),
              ...(c.stopWine === undefined ? {} : { stopWine: c.stopWine }),
              ...(c.quirk ? { quirk: c.quirk } : {})
            },
            outcome,
            replyNote: c.replyNote
          })
        )
      },
      { ...c.rig, platform: c.platform }
    )
  })

  it('feeds every lifecycle transcript this family owns, its twins included', () => {
    const fed = new Set(
      CASES.flatMap((c) =>
        (c.feeds ?? []).map((base) => transcriptFor(base, c.platform))
      )
    )
    const owned = OWNED_TRANSCRIPTS.flatMap((base) =>
      PLATFORMS.map((platform) => transcriptFor(base, platform))
    )
    expect(owned.filter((id) => !fed.has(id))).toEqual([])
    const committed = new Set(listTranscriptIds())
    expect(owned.filter((id) => !committed.has(id))).toEqual([])
    // A case that feeds a transcript this family does not own would hide a missing claim.
    const claimed = new Set<string>(OWNED_TRANSCRIPTS)
    expect(
      CASES.flatMap((c) => c.feeds ?? []).filter((id) => !claimed.has(id))
    ).toEqual([])
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, LAUNCH_FLOOR)
    assertManifest(FAMILY, caseIds, LAUNCH_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_FLOOR)
  })
})
