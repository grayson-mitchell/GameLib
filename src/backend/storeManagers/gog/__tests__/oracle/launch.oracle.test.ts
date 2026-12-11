/**
 * The GOG launch oracle (92-10, D-13, D-18): what the deployed TypeScript does when the Rust launch funnel asks it to
 * launch a GOG game, recorded as `golden/launch/<case>.json` in the `gamelib-gog` fixtures. 92-24 replays the goldens in
 * `cargo test -p gamelib-gog --test golden_launch`.
 *
 * Every case drives the real `answerFunnelHook` `launch` op, so the real `GOGGame.launch` runs the way production reaches
 * it: over the real `buildLaunchHooks`, the real `runRunnerCommand`, the real `createRunnerAdapter` on the scripted transport
 * of `gogOracle/scriptedRunner.ts`, and the call-recording launcher, process runner and wine command runner of
 * `gogOracle/launchRig.ts`. No module is mocked: the spies only record and pass through (or answer a seam). Nothing is
 * spawned, no network is reached and the case's HOME is a fresh `createFakeHomeProfile()` (D-18).
 *
 * Replies. 92-07 (same wave) owns the launch and comet transcripts, so every reply here is built in this file and labelled
 * synthetic, and `replyNote` says which TS lines the reply stands in for. Comet's credentials come from a synthetic gogdl
 * `auth` reply carrying two sentinel tokens; `guardTokens` writes them as `<TOKEN>` where the comet argv, that reply and the
 * scripted comet chunks hold them, and throws `token leaked into <field>` anywhere else (T-92-45).
 *
 * The golden shape is
 *   { family, case, platform, entry, input, reply, runnerCalls, delivered, result, rust, threw, replyNote,
 *     launcherCalls, wineCommands, spawnAsync, comet, statusUpdates, dialogs, bus, logs, writerLines, storeWrites,
 *     timeline }
 * 92-24 replays it, so change it in both places or neither. `reply`, `runnerCalls` and `delivered` are aligned.
 *   - `input`: what the case was given: `launch` (the funnel frame: launch option, args), `game` (the install seed),
 *     `gameSettings`, `settings`, `user`, `launcher` (what each launcher step answered), `knownFix`, `umuId`, `cometChunks`,
 *     and `quirk` when the case pins a recorded oddity of the TS (D-13) that 92-24 fixes in its own commit.
 *   - `result`: `{ returned, execResults }`: the funnel's `{ launched, rotated }` answer and what each runner call settled
 *     with; `threw` is the error text or `null` (the funnel itself turns a manager's exception into `launched: false`).
 *   - `runnerCalls`: the `launch_runner_call` requests, `commandParts` starting `--auth-config-path <file>`, then the
 *     subcommand; `env` holds only the pairs GameLib added (never a host variable).
 *   - `comet`: `{ spawn: { cmd, argv, id }, lines, unregister, kill, writer }`: the helper started before the game call,
 *     every line its log received (after the TS redaction), whether it was unregistered and killed afterwards, and the
 *     log writer it asked for.
 *   - `launcherCalls`, `wineCommands`, `spawnAsync`: the launcher steps, the wine commands and the `spawnAsync` calls, in
 *     order. `statusUpdates`, `dialogs` and `bus` are what reached the renderer. `logs` carry the timeline length they were
 *     written at. `writerLines` are the lines a log writer sent. `timeline` is one ordered list across all of it.
 *
 * Quirks recorded as they are (D-13), owed to 92-24: (a) stderr containing `deploy has succeeded` shows "Mod deploy failed"
 * and answers launched `true` with no game call; (b) comet's redaction works per chunk, so a token split across two chunks
 * reaches the comet log; (c) comet is killed only after the game call resolves (no `finally`), so a rejected call leaves it
 * running until quit; (d) REDmod's stdout goes to gamelib.log at Info and "No mods selected" has no GOG prefix.
 *
 * `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import type { RunnerScriptStep } from 'backend/testUtils/gogOracle/scriptedRunner'
import {
  RUST_ENGINE_LAUNCH_SELECT,
  RUST_LAUNCH_ASK_FORCE_UNINSTALL,
  RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH,
  RUST_LAUNCH_PREPARE_WINE_BEGIN,
  RUST_LAUNCH_PREPARE_WINE_FINISH
} from 'common/types/sidecarTransport'
import type { GameSettings, LaunchOption, WineInstallation } from 'common/types'
import {
  ACCESS_SENTINEL,
  AUTH_REPLY_STDOUT,
  CYBERPUNK_APP,
  guardTokens,
  REFRESH_SENTINEL,
  withGogLaunchRig,
  type LaunchInput,
  type LaunchRig,
  type LaunchRigOptions,
  type Outcome,
  type TokenSplit
} from 'backend/testUtils/gogOracle/launchRig'

const FAMILY = 'launch'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const LAUNCH_FLOOR = 56

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

// ---------------------------------------------------------------------------------------------
// Synthetic replies, labelled as such (D-05). None of them is a capture.
// ---------------------------------------------------------------------------------------------

/** Clean exit, nothing printed. */
const GAME_EXITED: RunnerScriptStep['reply'] = {
  source: 'synthetic',
  chunks: [],
  exit: { code: 0, signal: null }
}

const LAUNCH_NOTE =
  'synthetic gogdl launch answer (D-05): the game exits cleanly; 92-07 owns the real launch capture'

type RustScript = Readonly<Record<string, (args: unknown[]) => unknown>>

interface LaunchCase {
  /** `<variant>` is `launch--<platform>--<variant>` unless the id carries its own prefix. */
  id: string
  platform: OraclePlatform
  /** The entry point under test, as the golden names it. */
  entry: string
  /** A recorded oddity of the TS this case pins (D-13). */
  quirk?: string
  /** Which reply it is, in words. */
  replyNote: string
  rig: Omit<LaunchRigOptions, 'platform'>
  runner: readonly RunnerScriptStep[]
  rust?: RustScript | ((rig: LaunchRig) => RustScript)
  /** Runs after the rig is scripted and before the entry (writes the files the case needs). */
  prepare?: (rig: LaunchRig) => void
  launch?: LaunchInput
  /** A case with a flow of its own; the default is one funnel `launch`. */
  run?: (rig: LaunchRig) => Promise<Outcome>
  splits?: readonly TokenSplit[]
}

const launchCase = (
  variant: string,
  platform: OraclePlatform,
  body: Partial<LaunchCase> & Pick<LaunchCase, 'rig'>
): LaunchCase => ({
  id: `launch--${platform}--${variant}`,
  platform,
  entry: 'answerFunnelHook launch',
  replyNote: LAUNCH_NOTE,
  runner: [{ subcommand: 'launch', reply: GAME_EXITED }],
  ...body
})

// ---------------------------------------------------------------------------------------------
// Seeds and scripts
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
const TOOLKIT = wine(
  'toolkit',
  '/opt/oracle-wine/toolkit/bin/wine64',
  'Game Porting Toolkit'
)
const OLD_QUOTED = wine('wine', "'/opt/oracle-wine/old/bin/wine'", 'Old Wine')
const PLAIN_WINE = wine('wine', '/opt/oracle-wine/wine/bin/wine', 'Wine 9')
const PROTON = wine('proton', '/opt/oracle-wine/proton/proton', 'Proton 9')

/** The settings a Windows install on a non-Windows host runs with. */
const withWine = (
  wineVersion: WineInstallation,
  more: Partial<GameSettings> = {}
): Partial<GameSettings> => ({ wineVersion, ...more })

/** What a wine launch's prepare step answers: a prefix variable, so the env shows where wine's output joins. */
const WINE_PREPARED = {
  success: true,
  envVars: { WINEPREFIX: '/opt/oracle-prefix' }
}

const NATIVE_MAC = { platform: 'osx' } as const
const WINDOWS_INSTALL = { platform: 'windows' } as const

/** A gogdl `auth` step answering `stdout` (default: the full synthetic credentials). */
const authStep = (stdout = AUTH_REPLY_STDOUT): RunnerScriptStep => ({
  subcommand: 'auth',
  reply: {
    source: 'synthetic',
    chunks: [{ pipe: 'stdout', text: stdout }],
    exit: { code: 0, signal: null }
  }
})

/** A gogdl `launch` step. */
const launchStep = (reply: RunnerScriptStep['reply']): RunnerScriptStep => ({
  subcommand: 'launch',
  reply
})

const AUTH_NOTE =
  'synthetic gogdl auth answer (credentials with sentinel tokens, D-05) and a synthetic launch answer'

/** The synthetic gogdl exit reply for a run that failed. */
const GAME_FAILED: RunnerScriptStep['reply'] = {
  source: 'synthetic',
  chunks: [{ pipe: 'stderr', text: 'synthetic gogdl launch failure\n' }],
  exit: { code: 1, signal: null }
}

const altExe = (executable: string): LaunchOption => ({
  type: 'altExe',
  executable: executable as never
})

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

const MAC_NATIVE_RIG = { game: NATIVE_MAC } as const

/** The exe and the arguments (darwin, native install: only the argv varies). */
const ARGV_CASES: LaunchCase[] = [
  launchCase('alt-exe', 'darwin', {
    rig: { ...MAC_NATIVE_RIG },
    launch: { launchArguments: altExe('bin/alt.exe') }
  }),
  launchCase('target-exe', 'darwin', {
    rig: { ...MAC_NATIVE_RIG, gameSettings: { targetExe: 'bin/target.exe' } }
  }),
  launchCase('known-fix-exe', 'darwin', {
    rig: {
      ...MAC_NATIVE_RIG,
      knownFix: { value: { launchArgs: [], exeOverride: 'bin/fix.exe' } }
    }
  }),
  launchCase('alt-exe-beats-target-exe-and-known-fix', 'darwin', {
    rig: {
      ...MAC_NATIVE_RIG,
      gameSettings: { targetExe: 'bin/target.exe' },
      knownFix: { value: { launchArgs: [], exeOverride: 'bin/fix.exe' } }
    },
    launch: { launchArguments: altExe('bin/alt.exe') }
  }),
  launchCase('target-exe-beats-known-fix', 'darwin', {
    rig: {
      ...MAC_NATIVE_RIG,
      gameSettings: { targetExe: 'bin/target.exe' },
      knownFix: { value: { launchArgs: [], exeOverride: 'bin/fix.exe' } }
    }
  }),
  launchCase('known-fix-args-dash-dropped', 'darwin', {
    rig: {
      ...MAC_NATIVE_RIG,
      knownFix: {
        value: {
          launchArgs: ['--windowed', '-nosplash', '--skip-intro=1', 'level2'],
          exeOverride: null
        }
      }
    }
  }),
  launchCase('known-fix-bad-shape', 'darwin', {
    rig: {
      ...MAC_NATIVE_RIG,
      knownFix: { value: { launchArgs: 'not-a-list' } }
    }
  }),
  launchCase('basic-parameters', 'darwin', {
    rig: { ...MAC_NATIVE_RIG },
    launch: {
      launchArguments: {
        type: 'basic',
        name: 'Params',
        parameters: '--prefer-task 2 "two words"'
      }
    }
  }),
  launchCase('basic-parameters-without-type', 'darwin', {
    rig: { ...MAC_NATIVE_RIG },
    launch: {
      launchArguments: { name: 'Params', parameters: '--prefer-task 1' }
    }
  }),
  launchCase('alt-exe-option-ignores-parameters', 'darwin', {
    rig: { ...MAC_NATIVE_RIG },
    launch: {
      launchArguments: {
        ...altExe('bin/alt.exe'),
        parameters: '--ignored-flag'
      } as LaunchOption
    }
  }),
  launchCase('launcher-args-and-caller-args', 'darwin', {
    // The npm `shlex` split, quotes and all: the Rust lexer 92-24 builds must match it.
    rig: {
      ...MAC_NATIVE_RIG,
      gameSettings: { launcherArgs: `--from-settings "a b" 'c d' e\\ f` }
    },
    launch: {
      launchArguments: {
        type: 'basic',
        name: 'Params',
        parameters: `--from-option "g h" 'i j'`
      },
      args: ['--from-caller', 'k l']
    }
  })
]

/** The wine flags, per platform and wine type. */
const WINE_CASES: LaunchCase[] = [
  launchCase('crossover', 'darwin', {
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(CROSSOVER),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('toolkit', 'darwin', {
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(TOOLKIT),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('old-quoted-wine-bin', 'darwin', {
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(OLD_QUOTED),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('native', 'linux', {
    rig: { game: { platform: 'linux' } }
  }),
  launchCase('wine', 'linux', {
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(PLAIN_WINE),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('wine-with-wrappers', 'linux', {
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(PLAIN_WINE),
      launcher: {
        prepareWineLaunch: WINE_PREPARED,
        setupWrappers: ['gamemoderun', 'mangohud']
      }
    }
  }),
  launchCase('wine-env-merge', 'linux', {
    // The env of the five steps joins in a fixed order; SHARED is set by each, so the last writer shows.
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(PLAIN_WINE),
      launcher: {
        setupWrapperEnvVars: { SHARED: 'wrapper', FROM_WRAPPER: '1' },
        setupEnvVars: { SHARED: 'env', FROM_ENV: '1' },
        getKnownFixesEnvVariables: { SHARED: 'known-fix', FROM_FIX: '1' },
        prepareWineLaunch: {
          success: true,
          envVars: { SHARED: 'wine', WINEPREFIX: '/opt/oracle-prefix' }
        }
      }
    }
  }),
  launchCase('proton', 'linux', {
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(PROTON),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('proton-umu', 'linux', {
    // The umu runner is in the profile (`defaultUmuPath`), so umu is supported and its id sets GAMEID.
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(PROTON),
      umuInstalled: true,
      umuId: { id: 'umu-1000000001' },
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('proton-umu-disabled', 'linux', {
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(PROTON, { disableUMU: true }),
      umuInstalled: true,
      umuId: { id: 'umu-1000000001' },
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  }),
  launchCase('native', 'win32', {
    rig: { game: WINDOWS_INSTALL }
  }),
  launchCase('wrappers-on-native', 'win32', {
    rig: {
      game: WINDOWS_INSTALL,
      launcher: { setupWrappers: ['oracle-wrapper', '--flag'] }
    }
  })
]

/** The ways a launch ends without a clean exit (darwin). */
const FAILURE_CASES: LaunchCase[] = [
  launchCase('install-folder-missing', 'darwin', {
    // The folder-missing prompt is asked in Rust and not awaited: it is in `rust`, and the launch is `false`.
    rig: { game: { platform: 'osx', folder: false } },
    runner: [],
    rust: {
      [RUST_LAUNCH_ASK_FORCE_UNINSTALL]: () => 0
    }
  }),
  launchCase('no-install-platform', 'darwin', {
    rig: { game: { platform: undefined } },
    runner: []
  }),
  launchCase('prepare-fails', 'darwin', {
    rig: {
      ...MAC_NATIVE_RIG,
      launcher: {
        prepareLaunch: {
          success: false,
          failureReason: 'synthetic: the prepare step refused'
        }
      }
    },
    runner: []
  }),
  launchCase('wine-prepare-fails', 'darwin', {
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(CROSSOVER),
      launcher: {
        prepareWineLaunch: {
          success: false,
          failureReason: 'synthetic: wine could not be prepared'
        }
      }
    },
    runner: []
  }),
  launchCase('wine-prepare-fails-without-reason', 'darwin', {
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(CROSSOVER),
      launcher: { prepareWineLaunch: { success: false } }
    },
    runner: []
  }),
  launchCase('runner-error', 'darwin', {
    rig: { ...MAC_NATIVE_RIG },
    runner: [launchStep(GAME_FAILED)]
  }),
  launchCase('aborted', 'darwin', {
    rig: { ...MAC_NATIVE_RIG },
    replyNote: 'synthetic gogdl abort (the run ended by its abort id, D-05)',
    runner: [launchStep({ abort: true })]
  })
]

/** The comet cases: an osx install and a stored user, so the Galaxy helper is considered. */
const COMET_RIG = { game: NATIVE_MAC, user: true } as const

const COMET_LINES: LaunchCase['rig']['cometChunks'] = [
  { pipe: 'stdout', text: 'comet: connected\n' },
  { pipe: 'stderr', text: 'comet: heartbeat\n' }
]

/** A comet case whose credentials come from the synthetic auth reply. */
const cometCase = (
  variant: string,
  body: Partial<LaunchCase> & { rig?: Partial<LaunchCase['rig']> } = {}
): LaunchCase => {
  const { rig, ...rest } = body
  return launchCase(variant, 'darwin', {
    replyNote: AUTH_NOTE,
    runner: [authStep(), launchStep(GAME_EXITED)],
    ...rest,
    rig: { ...COMET_RIG, ...rig }
  })
}

const COMET_CASES: LaunchCase[] = [
  cometCase('comet-started', { rig: { cometChunks: COMET_LINES } }),
  launchCase('comet-skip-no-username', 'darwin', {
    rig: { ...COMET_RIG, user: 'no-username' }
  }),
  launchCase('comet-skip-support-off', 'darwin', {
    rig: {
      ...COMET_RIG,
      settings: { experimentalFeatures: { cometSupport: false } }
    }
  }),
  launchCase('comet-skip-no-credentials', 'darwin', {
    // Offline: gogdl auth is not run, the warning names the offline state, and the game still launches.
    rig: { ...COMET_RIG, online: false }
  }),
  cometCase('comet-skip-partial-credentials', {
    runner: [
      authStep(
        `${JSON.stringify({ access_token: ACCESS_SENTINEL, user_id: '<USER_ID>' })}\n`
      ),
      launchStep(GAME_EXITED)
    ]
  }),
  cometCase('comet-redacts-token-substrings', {
    rig: {
      cometChunks: [
        {
          pipe: 'stdout',
          text: `connected with ${ACCESS_SENTINEL} and again ${ACCESS_SENTINEL}\n`
        },
        {
          pipe: 'stderr',
          text: `refresh ${REFRESH_SENTINEL} ok, access ${ACCESS_SENTINEL}\n`
        },
        { pipe: 'stdout', text: 'no secret in this line\n' }
      ]
    }
  }),
  cometCase('comet-token-split-across-chunks', {
    quirk:
      '(b) comet output is redacted per chunk, so a token split across two chunks reaches the comet log in two pieces; 92-24 redacts across chunks',
    rig: {
      cometChunks: [
        { pipe: 'stdout', text: `access=${ACCESS_SENTINEL.slice(0, 10)}` },
        { pipe: 'stdout', text: `${ACCESS_SENTINEL.slice(10)} end\n` }
      ]
    },
    splits: [{ secret: ACCESS_SENTINEL, at: 10 }]
  }),
  cometCase('comet-killed-after-runner-error', {
    runner: [authStep(), launchStep(GAME_FAILED)]
  }),
  cometCase('comet-killed-after-abort', {
    runner: [authStep(), launchStep({ abort: true })]
  }),
  cometCase('comet-runner-throws', {
    quirk:
      '(c) comet is killed only after the game call resolves (no finally), so a rejected call leaves it running until quit; 92-24 kills it on every outcome (D-17)',
    runner: [authStep()],
    run: async (rig) => {
      // The auth call goes through the same method, so only `launch` rejects.
      const { gog } = rig.profile
      const original = gog.runRunnerCommand.bind(gog)
      const spy = jest
        .spyOn(gog, 'runRunnerCommand')
        .mockImplementation((parts, options) =>
          parts[0] === 'launch'
            ? Promise.reject(new Error('synthetic runner rejection'))
            : original(parts, options)
        )
      try {
        return await rig.launch()
      } finally {
        spy.mockRestore()
      }
    }
  }),
  cometCase('comet-alt-bin', {
    rig: { settings: { altCometBin: '/opt/comet-alt/comet' } }
  }),
  cometCase('comet-disable-logs', {
    rig: { settings: { disableLogs: true }, cometChunks: COMET_LINES }
  })
]

// --- REDmod ------------------------------------------------------------------------------------

const CYBERPUNK = (
  modsEnabled: boolean,
  modsToLoad: string[] = []
): LaunchCase['rig']['game'] => ({
  appName: CYBERPUNK_APP,
  title: 'Cyberpunk 2077',
  platform: 'windows',
  cyberpunk: { modsEnabled, modsToLoad }
})

/** The wine path of the install folder, as `winepath` would answer it. */
const WINE_INSTALL_DIR = 'Z:\\oracle\\Games\\Cyberpunk 2077'

const cyberpunkRig = (
  modsEnabled: boolean,
  modsToLoad: string[] = [],
  more: Partial<LaunchCase['rig']> = {}
): LaunchCase['rig'] => ({
  game: CYBERPUNK(modsEnabled, modsToLoad),
  gameSettings: withWine(CROSSOVER),
  launcher: { prepareWineLaunch: WINE_PREPARED },
  winePath: WINE_INSTALL_DIR,
  ...more
})

/** The REDmod tool and the mods the deploy reads. */
const putRedmod = (rig: LaunchRig): void => {
  rig.put(join(rig.installPath, 'tools', 'redmod', 'bin', 'redMod.exe'), '')
}
const putMods = (rig: LaunchRig): void => {
  for (const mod of ['modA', 'modB']) {
    rig.put(join(rig.installPath, 'mods', mod, 'info.json'), '{}')
  }
  // A folder with no info.json and a loose file are not mods.
  rig.put(join(rig.installPath, 'mods', 'modC', 'notes.txt'), 'x')
  rig.put(join(rig.installPath, 'mods', 'readme.txt'), 'x')
}

const cyberpunkCase = (
  variant: string,
  platform: OraclePlatform,
  body: Partial<LaunchCase> & Pick<LaunchCase, 'rig'>
): LaunchCase => ({
  ...launchCase(variant, platform, body),
  id: `cyberpunk--${platform}--${variant}`
})

const DEPLOY_OK = { stdout: 'REDmod: deploy complete\n', stderr: '' }

const REDMOD_CASES: LaunchCase[] = [
  cyberpunkCase('mods-disabled', 'darwin', { rig: cyberpunkRig(false) }),
  cyberpunkCase('mods-enabled-no-redmod-folder', 'darwin', {
    rig: cyberpunkRig(true, ['modA'])
  }),
  cyberpunkCase('redmod-deploy', 'darwin', {
    rig: cyberpunkRig(true, ['modB', 'modX'], { deploy: DEPLOY_OK }),
    prepare: (rig) => {
      putRedmod(rig)
      putMods(rig)
    }
  }),
  cyberpunkCase('redmod-none-selected-loads-all', 'darwin', {
    quirk:
      '(d) "No mods selected to load, loading all in alphabetic order" is logged with no GOG prefix, and the deploy stdout goes to gamelib.log at Info',
    rig: cyberpunkRig(true, [], { deploy: DEPLOY_OK }),
    prepare: (rig) => {
      putRedmod(rig)
      putMods(rig)
    }
  }),
  cyberpunkCase('redmod-stderr-success-quirk', 'darwin', {
    quirk:
      '(a) stderr containing "deploy has succeeded" shows "Mod deploy failed" and answers launched true without a game call; 92-24 fixes the success check',
    rig: cyberpunkRig(true, ['modA'], {
      deploy: { stdout: '', stderr: 'REDmod: deploy has succeeded\n' }
    }),
    runner: [],
    prepare: (rig) => {
      putRedmod(rig)
      putMods(rig)
    }
  }),
  cyberpunkCase('redmod-deploy', 'win32', {
    // Windows runs `redMod.exe` itself, through `spawnAsync` in the tool's folder.
    rig: {
      game: CYBERPUNK(true, ['modA']),
      deploy: DEPLOY_OK
    },
    prepare: (rig) => {
      putRedmod(rig)
      putMods(rig)
    }
  }),
  ...(
    [
      ['not-installed', undefined, false],
      ['no-mods-folder', CYBERPUNK(false), false],
      ['mixed', CYBERPUNK(false), true]
    ] as const
  ).map(
    ([variant, game, mods]): LaunchCase => ({
      id: `redmod-list--darwin--${variant}`,
      platform: 'darwin',
      entry: 'GOGLibraryManager.getCyberpunkMods',
      replyNote: 'no gogdl call: the mods are read from the install folder',
      rig: { game },
      runner: [],
      prepare: (rig) => {
        if (mods) putMods(rig)
      },
      run: (rig) => rig.call(() => rig.profile.gog.getCyberpunkMods())
    })
  ),
  ...(
    [
      ['installed', CYBERPUNK(false)],
      ['not-installed', undefined]
    ] as const
  ).map(
    ([variant, game]): LaunchCase => ({
      id: `redmod-config--darwin--${variant}`,
      platform: 'darwin',
      entry: 'GOGLibraryManager.setCyberpunkModConfig',
      replyNote: 'no gogdl call: the config is written to the installed store',
      rig: { game },
      runner: [],
      run: (rig) =>
        rig.call(() =>
          rig.profile.gog.setCyberpunkModConfig({
            enabled: true,
            modsToLoad: ['modB']
          })
        )
    })
  )
]

// --- Setup required -----------------------------------------------------------------------------

/** What Rust answers the first half of a wine prepare: the prefix gained this game. */
const wineBegin =
  (prefixUpdated: boolean) =>
  (rig: LaunchRig): ((args: unknown[]) => unknown) =>
  () => ({
    success: true,
    log: [{ level: 'info', parts: ['synthetic wine prepare, first half'] }],
    settings: withWine(CROSSOVER),
    prefixUpdated,
    updatedFolder: { path: join(rig.profile.home, 'Bottles', 'Oracle Quest') }
  })

const SETUP_NOTE =
  'synthetic Rust answers for the wine prepare (begin, finish), the engine step and the wine check, and a synthetic launch answer (D-05)'

const setupRust =
  (
    engine: { kind: 'skip' } | { kind: 'refused'; key: string; logLines: [] }
  ): ((rig: LaunchRig) => RustScript) =>
  (rig) => ({
    [RUST_LAUNCH_PREPARE_WINE_BEGIN]: wineBegin(true)(rig),
    [RUST_ENGINE_LAUNCH_SELECT]: () => engine,
    [RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH]: () => ({ ok: true, log: [] }),
    [RUST_LAUNCH_PREPARE_WINE_FINISH]: () => ({
      success: true,
      log: [{ level: 'info', parts: ['synthetic wine prepare, second half'] }],
      envVars: { WINEPREFIX: '/opt/oracle-prefix' },
      knownFixEnv: {}
    })
  })

const setupCase = (
  variant: string,
  engine: Parameters<typeof setupRust>[0]
): LaunchCase => ({
  ...launchCase(variant, 'darwin', {
    replyNote: SETUP_NOTE,
    rig: {
      game: WINDOWS_INSTALL,
      gameSettings: withWine(CROSSOVER),
      launcher: { prepareWineLaunch: 'real' }
    },
    rust: setupRust(engine)
  }),
  id: `setup--darwin--${variant}`
})

const SETUP_CASES: LaunchCase[] = [
  setupCase('prefix-updated', { kind: 'skip' }),
  setupCase('engine-refused', {
    kind: 'refused',
    key: 'gog:1000000001',
    logLines: []
  })
]

const CASES: LaunchCase[] = [
  // The tracer: one native-mac launch argv. An `osx` install runs natively, so there is no wine step, no wrapper and no
  // comet (no stored user): the one gogdl `launch` call is the whole story.
  launchCase('native', 'darwin', {
    rig: { game: { platform: 'osx' } }
  }),
  ...ARGV_CASES,
  ...WINE_CASES,
  ...FAILURE_CASES,
  ...COMET_CASES,
  ...REDMOD_CASES,
  ...SETUP_CASES
]

// ---------------------------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------------------------

async function recordCase(c: LaunchCase): Promise<void> {
  await withGogLaunchRig(
    async (rig) => {
      rig.script(c.runner)
      if (c.rust)
        rig.scriptRust(typeof c.rust === 'function' ? c.rust(rig) : c.rust)
      c.prepare?.(rig)
      const outcome = c.run ? await c.run(rig) : await rig.launch(c.launch)
      await rig.settle()
      const recorded = rig.record()
      const { profile } = rig
      profile.rust.expectAllConsumed()
      const input = profile.normaliseValue({
        launch: c.launch ?? {},
        game: c.rig.game ?? {},
        gameSettings: c.rig.gameSettings ?? {},
        settings: c.rig.settings ?? {},
        user: c.rig.user === true,
        launcher: c.rig.launcher ?? {},
        ...(c.rig.knownFix ? { knownFix: c.rig.knownFix } : {}),
        ...(c.rig.umuId ? { umuId: c.rig.umuId } : {}),
        ...(c.rig.cometChunks ? { cometChunks: c.rig.cometChunks } : {}),
        ...(c.quirk ? { quirk: c.quirk } : {})
      })
      const { execResults, ...rest } = recorded
      const body = {
        family: FAMILY,
        case: c.id,
        platform: c.platform,
        entry: c.entry,
        input,
        reply: rest.reply,
        runnerCalls: rest.runnerCalls,
        delivered: rest.delivered,
        result: { returned: outcome.answer ?? null, execResults },
        rust: rest.rust,
        threw: outcome.threw ?? null,
        replyNote: c.replyNote,
        launcherCalls: rest.launcherCalls,
        wineCommands: rest.wineCommands,
        spawnAsync: rest.spawnAsync,
        comet: rest.comet,
        statusUpdates: rest.statusUpdates,
        dialogs: rest.dialogs,
        bus: rest.bus,
        logs: rest.logs,
        writerLines: rest.writerLines,
        storeWrites: rest.storeWrites,
        timeline: rest.timeline
      }
      writeOrCompareGolden(FAMILY, c.id, guardTokens(body, c.splits))
    },
    { ...c.rig, platform: c.platform }
  )
}

describe('golden/launch: what GOGGame.launch does for the Rust launch funnel', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, LAUNCH_FLOOR)
    assertManifest(FAMILY, ids, LAUNCH_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_FLOOR)
  })

  it('every case names its platform in its id', () => {
    for (const c of CASES) {
      expect(PLATFORMS).toContain(c.platform)
      expect(c.id.split('--')[1]).toBe(c.platform)
    }
  })

  it('the token guard writes the sentinels as <TOKEN> where they belong and throws anywhere else', () => {
    const ok = guardTokens({
      reply: [{ chunks: [{ text: `{"access_token":"${ACCESS_SENTINEL}"}` }] }],
      comet: { spawn: { argv: ['--access-token', ACCESS_SENTINEL] } },
      result: { returned: null, execResults: [{ stdout: REFRESH_SENTINEL }] },
      logs: []
    })
    expect(JSON.stringify(ok)).not.toContain('oracle-')
    expect(ok.comet.spawn.argv).toEqual(['--access-token', '<TOKEN>'])
    expect(() =>
      guardTokens({ logs: [{ text: `token ${ACCESS_SENTINEL}` }] })
    ).toThrow('token leaked into logs')
    expect(() =>
      guardTokens({ result: { returned: ACCESS_SENTINEL, execResults: [] } })
    ).toThrow('token leaked into result')
    expect(() =>
      guardTokens({ writerLines: [{ text: REFRESH_SENTINEL }] })
    ).toThrow('token leaked into writerLines')
  })

  it('a token cut in two is written as its two ranges, and a cut anywhere else throws', () => {
    const at = 10
    const splits = [{ secret: ACCESS_SENTINEL, at }]
    const ok = guardTokens(
      {
        comet: {
          lines: [
            `a=${ACCESS_SENTINEL.slice(0, at)}`,
            `${ACCESS_SENTINEL.slice(at)}!`
          ]
        }
      },
      splits
    )
    expect(ok.comet.lines).toEqual(['a=<TOKEN:0-10>', '<TOKEN:10->!'])
    expect(() =>
      guardTokens({ logs: [ACCESS_SENTINEL.slice(at)] }, splits)
    ).toThrow('token leaked into logs')
  })
})
