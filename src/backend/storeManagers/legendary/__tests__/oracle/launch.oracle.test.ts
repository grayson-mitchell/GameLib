/**
 * The legendary launch oracle (91.1-05, D-13, D-16): `LegendaryGame.launch`, `legendarySetup` (the `prepareLaunch`
 * hook) and the funnel's legendary hook ops (`launch_facts`, `game_title`) recorded from the TypeScript, through
 * the entry production uses (`answerFunnelHook`, `launchHooks.legendary.prepareLaunch`, the `launchManagerCall`
 * handler), before the Rust launch composition of 91.1-11 and the Rust hooks of 91.1-16 exist. Those are held to
 * the launcher steps called and their arguments, the final `legendary launch` argv, the env keys and values
 * GameLib adds, the wrappers, the spawn class, the abort id, the log prefix, the status updates, the dialogs, the
 * log lines and the answer recorded here.
 *
 * Every case is a golden `launch/<case>.json` (the rig's record, see `launchRig.ts`, plus `input`, `answer` or
 * `threw`, and `after`). The ids are `launch--<platform>--<what>` (the funnel's `launch`), `facts--...` and `title--...`
 * (the other two funnel ops) and `setup--<platform>--<what>` (the `prepareLaunch` hook).
 *
 * What is faked, and how: the launcher's steps and `commandRunner.getWinePath` / `runWineCommand` are scripted,
 * call-recording fakes (their own Rust ports have goldens under `gamelib-launch`); the legendary runner is the
 * scripted runner of 91-06 over the real `launch-dry-run-installed` capture of 91-04 (a clean launch) or a
 * transcript built here and labelled synthetic (a failed one). The platform, `isCLINoGui`, `PATH` and the variables
 * GameLib reads are controlled per case (D-18). `process.env` is never recorded whole: the env of a runner call is
 * only the keys GameLib added (T-91.1-09).
 *
 * Paths in the cases are POSIX-shaped on every platform, because `Path` (the `--override-exe` schema) is checked by the
 * host's `path` module; the platform the case injects changes what the code under test does, not the shape of a path.
 *
 * A recorded answer that looks wrong is kept as recorded (D-15, D-20); the SUMMARY lists those.
 * `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes goldens and seeds; the default compares.
 */
import { readFileSync } from 'fs'
import { dirname, join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  loadTranscript,
  syncManifest,
  syncSeeds,
  writeOrCheckSeed,
  writeOrCompareGolden,
  type Transcript
} from 'backend/testUtils/legendaryOracle/harness'
import {
  attribute,
  installedEntry,
  installedFile,
  metadataFile,
  type LibraryRig
} from 'backend/testUtils/legendaryOracle/libraryRig'
import {
  createLaunchRig,
  LAUNCH_APP,
  type LaunchInput,
  type LaunchRig,
  type LaunchRigOptions,
  type Outcome
} from 'backend/testUtils/legendaryOracle/launchRig'
import type { RunnerScriptStep } from 'backend/testUtils/legendaryOracle/scriptedRunner'
import type { OraclePlatform } from 'backend/testUtils/engineWineOracle/harness'
import type { GameSettings, LaunchOption, WineInstallation } from 'common/types'

const SLICE = 'launch'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 79

const APP = LAUNCH_APP
const TITLE = 'Oracle Launch'

type Json = Record<string, unknown>
type Seed = Record<string, string>

// ---------------------------------------------------------------------------------------------
// Seeds (synthetic config trees, D-03)
// ---------------------------------------------------------------------------------------------

const release = (app: string, ...names: string[]): Json => ({
  releaseInfo: [{ appId: app, id: `${app}-release-id`, platform: names }]
})
const metadata = (override: Json = {}): Seed => ({
  [`metadata/${APP}.json`]: metadataFile(APP, TITLE, {
    ...release(APP, 'Windows', 'Mac'),
    ...override
  })
})
const installedAs = (override: Json = {}): Seed => ({
  'installed.json': installedFile([installedEntry(APP, TITLE, override)])
})
const files = (...parts: Seed[]): Seed => Object.assign({}, ...parts) as Seed

const SEEDS: Record<string, Seed> = {
  /** Installed as a Windows title. */
  windows: files(metadata(), installedAs()),
  /** Installed as a Mac title (a native macOS launch). */
  mac: files(
    metadata(),
    installedAs({
      platform: 'Mac',
      executable: `${APP}.app`,
      install_path: `/Applications/Oracle Games/${TITLE}`
    })
  ),
  /** Managed by the EA app (`--origin`). */
  ea: files(
    metadata({
      customAttributes: { ThirdPartyManagedApp: attribute('Origin') }
    }),
    installedAs()
  ),
  /** Managed by Ubisoft Connect (`--ubisoft`). */
  ubisoft: files(
    metadata({
      customAttributes: { ThirdPartyManagedApp: attribute('UbisoftConnect') }
    }),
    installedAs()
  ),
  /** In the library, not installed. */
  'not-installed': metadata(),
  /** A library that does not hold `APP` at all. */
  'other-game': {
    'metadata/OracleOther.json': metadataFile('OracleOther', 'Oracle Other', {
      ...release('OracleOther', 'Windows')
    })
  }
}

// ---------------------------------------------------------------------------------------------
// Settings, scripts, transcripts
// ---------------------------------------------------------------------------------------------

const WINE: WineInstallation = {
  type: 'wine',
  name: 'Wine-Oracle',
  bin: '/opt/oracle/wine/bin/wine'
}

/** Per-game settings of `APP` with a wine and a prefix inside the profile. */
const withWine =
  (
    wineVersion: WineInstallation = WINE,
    override: Partial<GameSettings> = {}
  ) =>
  (rig: LibraryRig): Partial<GameSettings> => ({
    wineVersion,
    winePrefix: join(rig.profile.home, 'prefixes', 'oracle'),
    ...override
  })

type Exit = { code: number | null; signal: string | null }
const EXIT_OK: Exit = { code: 0, signal: null }
const EXIT_1: Exit = { code: 1, signal: null }

/** A transcript written in the test: invented text, labelled synthetic. */
const invented = (
  caseId: string,
  exit: Exit,
  ...chunks: Array<['stdout' | 'stderr', string]>
): Transcript => ({
  caseId,
  chunks: chunks.map(([pipe, text]) => ({ pipe, delayMs: 0, text })),
  meta: { source: 'synthetic', exit },
  text: chunks.map(([, text]) => text).join('')
})

/** The step that answers `legendary launch`: the real clean dry run of 91-04, unless a case scripts another. */
const launchStep = (
  transcript: string | Transcript = 'launch-dry-run-installed'
): RunnerScriptStep => ({
  match: (parts) => parts[0] === 'launch',
  transcript
})

const describeStep = (step: RunnerScriptStep): Json => {
  const t = step.transcript
  if (typeof t === 'string') return { transcript: t }
  const chars = t.chunks.reduce((n, chunk) => n + chunk.text.length, 0)
  return {
    transcript: {
      caseId: t.caseId,
      source: t.meta.source,
      exit: t.meta.exit,
      chunks: t.chunks.length,
      chars,
      // A long invented output is described by its size, not copied into the golden.
      ...(chars <= 600
        ? { text: t.chunks.map(({ pipe, text }) => ({ pipe, text })) }
        : {})
    }
  }
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

type RigOptions = Omit<
  LaunchRigOptions,
  'platform' | 'seedDir' | 'script' | 'gameSettings'
>

/** Which funnel op (or hook) a case drives. */
type Op = 'launch' | 'facts' | 'title' | 'setup'

interface LaunchCase {
  id: string
  op: Op
  platform: OraclePlatform
  seed: string
  settings?: (rig: LibraryRig) => Partial<GameSettings>
  rig?: RigOptions
  script?: readonly RunnerScriptStep[]
  input?: Partial<LaunchInput>
  /** Replaces the plain op call (an abort fired mid-run, say). */
  run?: (lr: LaunchRig) => Promise<Outcome>
  /** What the case looks at afterwards (a copied file, say), recorded as `after`. */
  after?: (lr: LaunchRig) => Json
  notes?: readonly string[]
}

/** The shape every case is named by: `<prefix>--<platform>--<what>`. */
const named = (
  prefix: string,
  op: Op,
  platform: OraclePlatform,
  what: string,
  rest: Omit<LaunchCase, 'id' | 'op' | 'platform' | 'seed'> &
    Partial<Pick<LaunchCase, 'seed'>>
): LaunchCase => ({
  id: `${prefix}--${platform}--${what}`,
  op,
  platform,
  seed: 'windows',
  ...rest
})
const launchCase = (
  platform: OraclePlatform,
  what: string,
  rest: Parameters<typeof named>[4] = {}
): LaunchCase => named('launch', 'launch', platform, what, rest)
const factsCase = (
  platform: OraclePlatform,
  what: string,
  rest: Parameters<typeof named>[4] = {}
): LaunchCase => named('facts', 'facts', platform, what, rest)
const titleCase = (
  platform: OraclePlatform,
  what: string,
  rest: Parameters<typeof named>[4] = {}
): LaunchCase => named('title', 'title', platform, what, rest)

const setupCase = (
  platform: OraclePlatform,
  what: string,
  rest: Parameters<typeof named>[4] = {}
): LaunchCase => named('setup', 'setup', platform, what, rest)

/** The runner steps a case starts from: a launch answers `legendary launch`, the other ops run no legendary. */
const defaultScript = (op: Op): readonly RunnerScriptStep[] =>
  op === 'launch' ? [launchStep()] : []

const PROTON: WineInstallation = {
  type: 'proton',
  name: 'Proton-Oracle',
  bin: '/opt/oracle/proton/proton'
}
const CROSSOVER: WineInstallation = {
  type: 'crossover',
  name: 'CrossOver-Oracle',
  bin: '/opt/oracle/crossover/bin/wine'
}
const GAME_DIR = `/Games/Oracle/${APP}`

/** The launcher answers that show the order the env is built in: a later source wins. */
const PRECEDENCE_SCRIPT = {
  setupWrapperEnvVars: {
    ORACLE_WRAPPER_ENV: 'from-wrapper-env',
    ORACLE_PRECEDENCE: 'wrapper-env'
  },
  setupEnvVars: {
    ORACLE_SETTINGS_ENV: 'from-settings',
    ORACLE_PRECEDENCE: 'settings'
  },
  getKnownFixesEnvVariables: {
    ORACLE_KNOWN_FIX_ENV: 'from-known-fix',
    ORACLE_PRECEDENCE: 'known-fix'
  }
}

// --- Transcripts of a failed launch (invented, labelled synthetic) ---------------------------------

/** The text of a failed `legendary launch`, by what it says. */
const FAILURE = {
  credentials:
    '[cli] ERROR: Stored credentials are no longer valid! Please sign in again.\n',
  network: '[Core] ERROR: HTTP request for login failed: connection refused\n',
  login: '[cli] ERROR: Login failed, cannot continue!\n',
  other: '[cli] ERROR: The game OracleLaunch could not be started\n'
}
const failing = (caseId: string, text: string, exit: Exit = EXIT_1) =>
  launchStep(invented(caseId, exit, ['stderr', text]))

/** One output chunk of exactly `size` characters. */
const filler = (size: number): ['stderr', string] => [
  'stderr',
  `${'[Core] DEBUG: oracle filler '.padEnd(size - 1, '.')}\n`
]
const fillers = (count: number, size = 2000): Array<['stderr', string]> =>
  Array.from({ length: count }, () => filler(size))
const MARKER = 'Stored credentials are no longer valid'

/** Starts a launch, waits until the runner has seen its call, then fires the abort id (the renderer's cancel). */
async function abortWhileRunning(lr: LaunchRig): Promise<Outcome> {
  const before = lr.rig.runner?.calls.length ?? 0
  const pending = lr.launch({ appName: APP })
  for (let turn = 0; turn < 1000; turn += 1) {
    if ((lr.rig.runner?.calls.length ?? 0) > before) break
    await Promise.resolve()
  }
  lr.rig.runner?.aborts.call(APP)
  return pending
}

// --- The fake EPIC exe's copy into a prefix ------------------------------------------------------

const PREFIX = (rig: LibraryRig): string =>
  join(rig.profile.home, 'prefixes', 'oracle')
const EXE_IN_PREFIX = (rig: LibraryRig): string =>
  join(PREFIX(rig), 'drive_c', 'windows', 'command', 'EpicGamesLauncher.exe')
const fileState = (lr: LaunchRig, path: string): Json =>
  lr.exists(path)
    ? { exists: true, text: readFileSync(path, 'utf8') }
    : { exists: false }
/** A case that wants the folder of the prefix's exe to exist (the copy needs it) writes a marker beside it. */
const prefixFolder = (rig: LibraryRig): Record<string, string> => ({
  [join(dirname(EXE_IN_PREFIX(rig)), '.oracle-keep')]: ''
})

const LAUNCH_CASES: readonly LaunchCase[] = [
  // --- linux ---------------------------------------------------------------------------------------
  // The tracer: a Linux wine launch reached through the funnel, every launcher step answering.
  launchCase('linux', 'wine', {
    settings: withWine(),
    rig: {
      launcher: {
        ...PRECEDENCE_SCRIPT,
        prepareWineLaunch: {
          success: true,
          envVars: {
            ORACLE_WINE_ENV: 'from-wine-prepare',
            ORACLE_PRECEDENCE: 'wine-prepare'
          }
        }
      }
    },
    notes: [
      'Env precedence: the wrapper env, the settings env and the known-fix env, then the wine prepare env: the later one wins (ORACLE_PRECEDENCE).'
    ]
  }),
  launchCase('linux', 'wine-with-wrappers', {
    settings: withWine(),
    rig: {
      launcher: {
        prepareLaunch: {
          success: true,
          mangoHudCommand: ['mangohud', '--dlsym'],
          gameModeBin: '/usr/bin/gamemoderun',
          gameScopeCommand: ['gamescope', '-f', '--']
        },
        setupWrappers: ['gamemoderun', 'mangohud --dlsym']
      }
    },
    notes: [
      'The wrappers answer joins into `--wrapper` through the wine flags (not the first `--wrapper`, which a non-native launch replaces).'
    ]
  }),
  launchCase('linux', 'proton', {
    settings: withWine(PROTON),
    notes: [
      'No umu runner installed: Proton runs through `--no-wine --wrapper "<proton>" waitforexitandrun`.'
    ]
  }),
  launchCase('linux', 'umu', {
    settings: withWine(PROTON),
    rig: { umuInstalled: true, umuId: { id: 'umu-oracle-id' } },
    notes: [
      'umu installed and an id found: GAMEID is set and the wrapper is the umu runner.'
    ]
  }),
  launchCase('linux', 'umu-no-id', {
    settings: withWine(PROTON),
    rig: { umuInstalled: true, umuId: { id: null } },
    notes: [
      'umu installed, the lookup answers null: no GAMEID, the wrapper is still the umu runner.'
    ]
  }),
  launchCase('linux', 'umu-lookup-rejects', {
    settings: withWine(PROTON),
    rig: { umuInstalled: true, umuId: { rejects: 'network down' } },
    notes: [
      'The lookup failing is a warning and the launch goes on without GAMEID.'
    ]
  }),
  launchCase('linux', 'umu-disabled-in-settings', {
    settings: withWine(PROTON, { disableUMU: true }),
    rig: { umuInstalled: true, umuId: { id: 'umu-oracle-id' } },
    notes: [
      '`disableUMU` skips umu: no lookup is asked and the proton wrapper is used.'
    ]
  }),
  launchCase('linux', 'fake-epic-exe-copied', {
    settings: withWine(),
    rig: {
      fakeEpicExe: true,
      processEnv: { USE_FAKE_EPIC_EXE: '1' },
      winePath: EXE_IN_PREFIX,
      files: prefixFolder
    },
    after: (lr) => ({ fakeExeInPrefix: fileState(lr, EXE_IN_PREFIX(lr.rig)) }),
    notes: [
      'Not native: the fake exe is copied into the prefix and LEGENDARY_WRAPPER_EXE is the Windows path.'
    ]
  }),
  launchCase('linux', 'fake-epic-exe-already-in-prefix', {
    settings: withWine(),
    rig: {
      fakeEpicExe: true,
      processEnv: { USE_FAKE_EPIC_EXE: 'true' },
      winePath: EXE_IN_PREFIX,
      files: (rig) => ({
        ...prefixFolder(rig),
        [EXE_IN_PREFIX(rig)]: 'already in the prefix\n'
      })
    },
    after: (lr) => ({ fakeExeInPrefix: fileState(lr, EXE_IN_PREFIX(lr.rig)) }),
    notes: ['A copy already in the prefix is kept as it is.']
  }),
  launchCase('linux', 'fake-epic-exe-prefix-folder-missing', {
    settings: withWine(),
    script: [],
    rig: {
      fakeEpicExe: true,
      processEnv: { USE_FAKE_EPIC_EXE: '1' },
      winePath: EXE_IN_PREFIX
    },
    after: (lr) => ({ fakeExeInPrefix: fileState(lr, EXE_IN_PREFIX(lr.rig)) }),
    notes: [
      'The copy into a prefix whose folder does not exist throws out of launch(): the funnel exception path.'
    ]
  }),
  launchCase('linux', 'fake-epic-exe-disabled-by-value', {
    settings: withWine(),
    rig: { fakeEpicExe: true, processEnv: { USE_FAKE_EPIC_EXE: 'false' } },
    notes: [
      '`0`, `false` and an unset variable switch the fake exe off; no getWinePath is asked.'
    ]
  }),
  launchCase('linux', 'wine-prepare-fails', {
    settings: withWine(),
    script: [],
    rig: {
      launcher: {
        prepareWineLaunch: {
          success: false,
          failureReason: 'The Wine prefix could not be created'
        }
      }
    },
    notes: [
      'A failed wine prepare with a reason: the log line, the dialog and `launched: false`; no runner call.'
    ]
  }),
  launchCase('linux', 'wine-prepare-fails-without-reason', {
    settings: withWine(),
    script: [],
    rig: { launcher: { prepareWineLaunch: { success: false } } },
    notes: ['No reason means no dialog, only the writer line.']
  }),

  // --- mac -----------------------------------------------------------------------------------------
  launchCase('mac', 'native', {
    seed: 'mac',
    notes: ['A Mac install on macOS is native: no wine prepare, no wine flags.']
  }),
  launchCase('mac', 'crossover', {
    settings: withWine(CROSSOVER),
    rig: {
      launcher: {
        prepareWineLaunch: {
          success: true,
          envVars: { CX_BOTTLE: 'oracle-bottle' }
        }
      },
      engineOverlay: { wineVersion: CROSSOVER }
    },
    notes: [
      'A Windows install on macOS runs under CrossOver: `--wine <cx wine>`.'
    ]
  }),

  // --- windows -------------------------------------------------------------------------------------
  launchCase('windows', 'native', {
    rig: { launcher: PRECEDENCE_SCRIPT }
  }),
  launchCase('windows', 'wrappers-on-native', {
    rig: { launcher: { setupWrappers: ['/opt/oracle/my wrapper', '--flag'] } },
    notes: [
      'A wrapper with a space is quoted by shlex.join into the one `--wrapper` value.'
    ]
  }),
  launchCase('windows', 'fake-epic-exe', {
    rig: { fakeEpicExe: true, processEnv: { USE_FAKE_EPIC_EXE: '1' } },
    notes: [
      'On Windows the wrapper exe is the shipped fake exe itself, nothing is copied.'
    ]
  }),
  launchCase('windows', 'fake-epic-exe-missing-file', {
    rig: { processEnv: { USE_FAKE_EPIC_EXE: '1' } },
    notes: [
      'The variable is on but the shipped exe is absent: no LEGENDARY_WRAPPER_EXE.'
    ]
  }),
  launchCase('windows', 'known-fix-args-and-exe', {
    rig: {
      knownFix: {
        value: {
          launchArgs: ['--fix-a', '--fix-b value'],
          exeOverride: `${GAME_DIR}/Fix.exe`
        }
      }
    },
    notes: [
      'Known-fix launch args come before the caller args after `--`; the exe override becomes `--override-exe`.'
    ]
  }),
  launchCase('windows', 'known-fix-overrides-rejects', {
    rig: { knownFix: { rejects: 'timeout' } },
    notes: ['A rejected overrides read is a warning and the defaults.']
  }),
  launchCase('windows', 'known-fix-bad-shape', {
    rig: { knownFix: { value: { launchArgs: 'not-a-list' } } },
    notes: ['An answer of the wrong shape is a warning and the defaults.']
  }),
  launchCase('windows', 'target-exe', {
    settings: () => ({ targetExe: `${GAME_DIR}/Target.exe` }),
    rig: {
      knownFix: {
        value: { launchArgs: [], exeOverride: `${GAME_DIR}/Fix.exe` }
      }
    },
    notes: ['The game setting beats the known fix.']
  }),
  launchCase('windows', 'alt-exe', {
    input: {
      launchArguments: {
        type: 'altExe',
        executable: `${GAME_DIR}/Alt.exe`
      } as unknown as LaunchOption
    }
  }),
  launchCase('windows', 'alt-exe-beats-target-exe-and-known-fix', {
    settings: () => ({ targetExe: `${GAME_DIR}/Target.exe` }),
    rig: {
      knownFix: {
        value: { launchArgs: [], exeOverride: `${GAME_DIR}/Fix.exe` }
      }
    },
    input: {
      launchArguments: {
        type: 'altExe',
        executable: `${GAME_DIR}/Alt.exe`
      } as unknown as LaunchOption
    }
  }),
  launchCase('windows', 'dlc', {
    input: {
      launchArguments: {
        type: 'dlc',
        dlcAppName: 'OracleDlc',
        dlcTitle: 'Oracle DLC'
      }
    },
    notes: [
      'The DLC is launched by its own app name; the abort id and the log prefix stay the base game.'
    ]
  }),
  launchCase('windows', 'basic-parameters', {
    input: {
      launchArguments: {
        type: 'basic',
        name: 'Windowed',
        parameters: '-windowed -nosplash'
      }
    }
  }),
  launchCase('windows', 'basic-parameters-without-type', {
    input: {
      launchArguments: { name: 'Untyped', parameters: '-untyped' }
    },
    notes: ['A launch option with no `type` is a basic one.']
  }),
  launchCase('windows', 'launcher-args-and-caller-args', {
    settings: () => ({ launcherArgs: '-from-settings' }),
    input: {
      launchArguments: {
        type: 'basic',
        name: 'Windowed',
        parameters: '-windowed'
      },
      args: ['--game-arg', 'two words']
    }
  }),
  launchCase('windows', 'ea', {
    seed: 'ea',
    notes: ['An EA-managed title carries `--origin`.']
  }),
  launchCase('windows', 'ubisoft', {
    seed: 'ubisoft',
    notes: ['A Ubisoft-managed title carries `--ubisoft`.']
  }),
  launchCase('windows', 'offline', {
    rig: { launcher: { prepareLaunch: { success: true, offlineMode: true } } }
  }),
  launchCase('windows', 'language-from-game-settings', {
    settings: () => ({ language: 'fr' }),
    rig: { globalLanguage: 'de' },
    notes: ['The game setting wins over the global store.']
  }),
  launchCase('windows', 'language-from-global-store', {
    rig: { globalLanguage: 'de' }
  }),
  launchCase('windows', 'skip-version-check', {
    input: { skipVersionCheck: true }
  }),
  launchCase('windows', 'no-gui', {
    rig: { cliNoGui: true },
    notes: ['`--no-gui` sets `--skip-version-check` too.']
  }),
  launchCase('windows', 'verbose-logs', {
    settings: () => ({ verboseLogs: true }),
    notes: ['`verboseLogs` hands the launch log writer to the runner call.']
  }),
  launchCase('windows', 'game-not-installed', {
    seed: 'not-installed'
  }),
  launchCase('windows', 'game-not-in-library', {
    seed: 'other-game',
    notes: [
      'An unknown app gets the empty game info (and a logged error) and the launch goes on with it.'
    ]
  }),
  launchCase('windows', 'prepare-fails', {
    script: [],
    rig: {
      launcher: {
        prepareLaunch: {
          success: false,
          failureReason: 'The game is not installed'
        }
      }
    },
    notes: [
      'A failed prepare: the writer line, the dialog and `launched: false`; no other launcher step, no runner call.'
    ]
  }),
  launchCase('windows', 'prepare-fails-without-reason', {
    script: [],
    rig: { launcher: { prepareLaunch: { success: false } } },
    notes: [
      'A failed prepare with no reason still shows a dialog (its message absent).'
    ]
  }),
  launchCase('windows', 'prepare-throws', {
    script: [],
    rig: {
      launcher: {
        throws: {
          prepareLaunch: 'prepareLaunch: the reply was not a prepare result'
        }
      }
    },
    notes: [
      'A throw out of launch(): the funnel logs `An exception occurred when launching the game:` and answers false.'
    ]
  }),
  launchCase('windows', 'runner-throws', {
    rig: { runnerThrows: 'spawn legendary EACCES' },
    notes: [
      'The runner call rejecting is the funnel exception path, after the playing status.'
    ]
  }),

  // --- what a failed `legendary launch` says -------------------------------------------------------
  launchCase('windows', 'sign-in-credentials-failure', {
    script: [failing('launch-sign-in-credentials', FAILURE.credentials)]
  }),
  launchCase('windows', 'sign-in-network-failure', {
    script: [failing('launch-sign-in-network', FAILURE.network)]
  }),
  launchCase('windows', 'sign-in-login-failed', {
    script: [failing('launch-sign-in-login-failed', FAILURE.login)]
  }),
  launchCase('windows', 'error-without-sign-in-marker', {
    script: [failing('launch-error-plain', FAILURE.other)],
    notes: [
      'A failed run that is not a sign-in failure: `launched: false` and no dialog, no writer line.'
    ]
  }),
  launchCase('windows', 'sign-in-marker-without-error', {
    script: [failing('launch-marker-exit-0', FAILURE.credentials, EXIT_OK)],
    notes: [
      'The marker in the output of a run that ended cleanly is not a failure.'
    ]
  }),
  launchCase('windows', 'sign-in-marker-but-aborted', {
    script: [
      launchStep(
        invented(
          'launch-marker-then-abort',
          EXIT_1,
          ['stderr', FAILURE.credentials],
          ['stderr', '[Core] INFO: still going 1\n'],
          ['stderr', '[Core] INFO: still going 2\n'],
          ['stderr', '[Core] INFO: still going 3\n'],
          ['stderr', '[Core] INFO: still going 4\n']
        )
      )
    ],
    run: abortWhileRunning,
    notes: [
      'An abort ends the run with `abort` and no error: nothing is classified, and the launch answers true.'
    ]
  }),
  launchCase('windows', 'output-past-cap-sign-in-in-head', {
    script: [
      launchStep(
        invented(
          'launch-cap-marker-in-head',
          EXIT_1,
          ['stderr', FAILURE.credentials],
          ...fillers(9)
        )
      )
    ],
    notes: [
      'More than 16,000 characters of output; the capture keeps the head, so a marker in it is classified.'
    ]
  }),
  launchCase('windows', 'output-past-cap-marker-after-cap', {
    script: [
      launchStep(
        invented('launch-cap-marker-after-cap', EXIT_1, ...fillers(8), [
          'stderr',
          FAILURE.credentials
        ])
      )
    ],
    notes: [
      'The capture is the head, 16,000 characters: a sign-in failure printed after them is not seen (no dialog).'
    ]
  }),
  launchCase('windows', 'output-past-cap-marker-cut-by-cap', {
    script: [
      launchStep(
        invented('launch-cap-marker-cut', EXIT_1, ...fillers(7), filler(1990), [
          'stderr',
          `${MARKER}\n`
        ])
      )
    ],
    notes: [
      'The marker starts 10 characters before the cap: its head is kept and the match fails.'
    ]
  })
]

/** `launch_facts` and `game_title`, the funnel's other legendary ops. */
const OP_CASES: readonly LaunchCase[] = [
  factsCase('windows', 'installed-native', {
    rig: {
      settings: {
        minimizeOnLaunch: true,
        noTrayIcon: false,
        disableLogs: true,
        disablePlaytimeSync: false
      },
      cliNoGui: true
    },
    notes: [
      'The global flags are narrowed to booleans; `cliNoGui` is the process flag.'
    ]
  }),
  factsCase('mac', 'installed-mac-native', { seed: 'mac' }),
  factsCase('mac', 'windows-install-is-not-native'),
  factsCase('linux', 'installed', { settings: withWine() }),
  factsCase('linux', 'not-installed', { seed: 'not-installed' }),
  factsCase('linux', 'unknown-app', { seed: 'other-game' }),
  titleCase('linux', 'installed'),
  titleCase('linux', 'not-installed', { seed: 'not-installed' }),
  titleCase('linux', 'unknown-app', {
    seed: 'other-game',
    notes: [
      'An unknown app has no title: the dialog title falls back to the app name.'
    ]
  })
]

// --- legendarySetup (the `prepareLaunch` hook, run before a wine launch in a prefix that gained the game) ---

/** What `getInstallInfo` answers from the install cache: the manifest, with or without prerequisites. */
const prerequisitesCache =
  (prerequisites: Json | null) => (rig: LibraryRig) => {
    rig.deps.stores.legendary.installStore.set(APP, {
      manifest: { prerequisites }
    } as never)
  }
const PREREQUISITES = {
  path: 'Engine/Extras/Redist/en-us/UEPrereqSetup_x64.exe',
  args: '/quiet /norestart'
}
const withPrerequisites = prerequisitesCache(PREREQUISITES)
const withoutPrerequisites = prerequisitesCache(null)

/** The EOS overlay installed in its default folder (legendary's `overlay_install.json`). */
const overlayInstalled = (rig: LibraryRig): Record<string, string> => ({
  [join(rig.profile.legendaryConfigPath, 'overlay_install.json')]:
    `${JSON.stringify(
      {
        version: '1.2.3',
        install_path: join(rig.profile.toolsPath, 'eos_overlay')
      },
      null,
      2
    )}\n`
})
/** A folder that is a valid Wine prefix (it holds `user.reg`), a Proton one keeps it under `pfx`. */
const REG_FILE = 'WINE REGISTRY Version 2\n;; a stand-in user.reg\n'
const validPrefix = (rig: LibraryRig): Record<string, string> => ({
  [join(PREFIX(rig), 'user.reg')]: REG_FILE
})
const validProtonPrefix = (rig: LibraryRig): Record<string, string> => ({
  [join(PREFIX(rig), 'pfx', 'user.reg')]: REG_FILE
})
const together =
  (...parts: Array<(rig: LibraryRig) => Record<string, string>>) =>
  (rig: LibraryRig): Record<string, string> =>
    Object.assign({}, ...parts.map((part) => part(rig))) as Record<
      string,
      string
    >

const eosCall =
  (action: string) =>
  (parts: readonly string[]): boolean =>
    parts[0] === 'eos-overlay' && parts[1] === action
const eosInfo = (transcript: string): RunnerScriptStep => ({
  match: eosCall('info'),
  transcript
})
const eosEnable: RunnerScriptStep = {
  match: eosCall('enable'),
  transcript: 'eos-enable'
}

const isEaInstaller = (parts: readonly string[]): boolean =>
  parts[0]?.endsWith('EAappInstaller.exe') ?? false
const isUbisoftInstaller = (parts: readonly string[]): boolean =>
  parts[0]?.endsWith('UbisoftConnectInstaller.exe') ?? false
const isPrerequisite = (parts: readonly string[]): boolean =>
  parts[0]?.endsWith('UEPrereqSetup_x64.exe') ?? false

const SETUP_CASES: readonly LaunchCase[] = [
  setupCase('linux', 'no-game-info', {
    seed: 'other-game',
    settings: withWine(),
    notes: [
      'The game is not in the library, but `getGameInfo` answers an empty object (never undefined), so the early return is dead and the whole setup runs.'
    ]
  }),
  setupCase('linux', 'windows-platform-with-prerequisites', {
    settings: withWine(),
    rig: { setup: withPrerequisites },
    notes: [
      'A Windows install: `reg add`, then the prerequisites installer from the cached install info.'
    ]
  }),
  setupCase('linux', 'windows-platform-no-prerequisites', {
    settings: withWine(),
    rig: { setup: withoutPrerequisites }
  }),
  setupCase('linux', 'windows-platform-empty-prerequisites-path', {
    settings: withWine(),
    rig: { setup: prerequisitesCache({ path: '', args: '' }) },
    notes: ['An empty prerequisites path runs nothing.']
  }),
  setupCase('linux', 'non-windows-platform-skips-prerequisites', {
    seed: 'mac',
    settings: withWine(),
    notes: [
      'An install whose platform is not a Windows one never asks for the prerequisites.'
    ]
  }),
  setupCase('linux', 'prerequisites-lookup-throws', {
    settings: withWine(),
    script: [
      {
        match: (parts) => parts[0] === 'info',
        transcript: invented('setup-info-not-json', EXIT_OK, [
          'stdout',
          'this is not json\n'
        ])
      }
    ],
    notes: ['`getInstallInfo` failing is logged and setup goes on.']
  }),
  setupCase('linux', 'prerequisites-run-throws', {
    settings: withWine(),
    rig: {
      setup: withPrerequisites,
      wineThrows: (parts) =>
        isPrerequisite(parts) ? 'prerequisites installer crashed' : undefined
    },
    notes: [
      'A throwing prerequisites installer is logged as `getInstallInfo failed with ...` and setup goes on.'
    ]
  }),
  setupCase('linux', 'ea-installer', {
    seed: 'ea',
    settings: withWine(),
    notes: [
      'An EA-managed title skips the prerequisites and runs the EA app installer.'
    ]
  }),
  setupCase('linux', 'ea-installer-throws', {
    seed: 'ea',
    settings: withWine(),
    rig: {
      wineThrows: (parts) =>
        isEaInstaller(parts) ? 'ea installer failed' : undefined
    }
  }),
  setupCase('linux', 'ubisoft-installer', {
    seed: 'ubisoft',
    settings: withWine()
  }),
  setupCase('linux', 'ubisoft-installer-throws', {
    seed: 'ubisoft',
    settings: withWine(),
    rig: {
      wineThrows: (parts) =>
        isUbisoftInstaller(parts) ? 'ubisoft installer failed' : undefined
    }
  }),
  setupCase('linux', 'overlay-installed-not-enabled', {
    settings: withWine(),
    script: [eosInfo('eos-info-enabled-no'), eosEnable],
    rig: {
      setup: withoutPrerequisites,
      files: together(overlayInstalled, validPrefix)
    },
    notes: [
      'The Linux EOS overlay branch: not enabled and installed, so it is enabled for the prefix.'
    ]
  }),
  setupCase('linux', 'overlay-installed-not-enabled-proton-prefix', {
    settings: withWine(PROTON),
    script: [eosInfo('eos-info-enabled-no'), eosEnable],
    rig: {
      setup: withoutPrerequisites,
      files: together(overlayInstalled, validProtonPrefix)
    },
    notes: ['A Proton prefix keeps the Wine prefix under `pfx`.']
  }),
  setupCase('linux', 'overlay-not-installed', {
    settings: withWine(),
    script: [eosInfo('eos-info-enabled-no')],
    rig: { setup: withoutPrerequisites, files: validPrefix },
    notes: [
      'Not enabled and not installed: only the log line `EOS Overlay: Not Installed`.'
    ]
  }),
  setupCase('linux', 'overlay-enabled', {
    settings: withWine(),
    script: [eosInfo('eos-info-enabled-yes')],
    rig: {
      setup: withoutPrerequisites,
      files: together(overlayInstalled, validPrefix)
    },
    notes: ['Already enabled: the probe runs and nothing else.']
  }),
  setupCase('linux', 'overlay-invalid-prefix', {
    settings: withWine(),
    rig: { setup: withoutPrerequisites, files: overlayInstalled },
    notes: [
      'A prefix with no `user.reg` is declined silently: no probe run, then `enable` runs nothing either.'
    ]
  }),
  setupCase('mac', 'no-overlay-branch', {
    settings: withWine(CROSSOVER),
    rig: { setup: withPrerequisites },
    notes: ['Only Linux enables the overlay: no EOS probe on macOS.']
  }),
  setupCase('windows', 'no-overlay-branch', {
    settings: withWine(),
    rig: { setup: withoutPrerequisites }
  })
]

const CASES: readonly LaunchCase[] = [
  ...LAUNCH_CASES,
  ...OP_CASES,
  ...SETUP_CASES
]

// ---------------------------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------------------------

const abortCallsOf = (lr: LaunchRig): string[] => [
  ...(lr.rig.runner?.aborts.calledIds ?? [])
]

const runCase = async (c: LaunchCase): Promise<void> => {
  // `legendarySetup` prints `Installing <path>` for the Ubisoft installer; it is not behaviour to record.
  const quiet = jest.spyOn(console, 'log').mockImplementation(() => undefined)
  try {
    await runRecorded(c)
  } finally {
    quiet.mockRestore()
  }
}

const runRecorded = async (c: LaunchCase): Promise<void> => {
  const seedDir = writeOrCheckSeed(SLICE, c.seed, SEEDS[c.seed] ?? {})
  const script = c.script ?? defaultScript(c.op)
  let gameSettings: Json = {}
  await createLaunchRig(
    {
      ...c.rig,
      platform: c.platform,
      seedDir,
      script,
      gameSettings: (rig) => {
        const settings = c.settings?.(rig) ?? {}
        gameSettings = rig.profile.normaliseValue(settings) as Json
        return { [APP]: settings }
      }
    },
    async (lr) => {
      const call = async (): Promise<Outcome> => {
        switch (c.op) {
          case 'launch':
            return lr.launch({ appName: APP, ...c.input })
          case 'facts':
            return lr.facts(APP)
          case 'title':
            return lr.title(APP)
          case 'setup':
            return lr.setup(APP)
        }
      }
      const outcome = await (c.run ? c.run(lr) : call())
      lr.rig.runner?.expectAllConsumed()
      const after = c.after?.(lr)
      writeOrCompareGolden(SLICE, c.id, {
        case: c.id,
        op: c.op,
        seed: c.seed,
        platform: c.platform,
        input: {
          call: { appName: APP, ...c.input },
          gameSettings,
          globalSettings: c.rig?.settings ?? null,
          globalLanguage: c.rig?.globalLanguage ?? null,
          launcher: c.rig?.launcher ?? {},
          fakeEpicExe: c.rig?.fakeEpicExe ?? false,
          umuInstalled: c.rig?.umuInstalled ?? false,
          knownFix: c.rig?.knownFix ?? null,
          umuId: c.rig?.umuId ?? null,
          engineOverlay: c.rig?.engineOverlay ?? null,
          cliNoGui: c.rig?.cliNoGui ?? false,
          processEnv: c.rig?.processEnv ?? {},
          runnerThrows: c.rig?.runnerThrows ?? null,
          runnerScript: script.map(describeStep)
        },
        meta: { notes: c.notes ?? [] },
        ...lr.rig.profile.normaliseValue(outcome),
        ...lr.record({
          abortCalls: abortCallsOf(lr),
          ...(after ? { after } : {})
        })
      })
    }
  )
}

describe('legendary launch oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await runCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, CASE_FLOOR)
    syncSeeds(
      SLICE,
      CASES.map((c) => c.seed)
    )
    assertManifest(SLICE, ids, CASE_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, CASE_FLOOR)
  })

  it('every transcript a case scripts is committed and says whether it is real', () => {
    const names = new Set<string>()
    for (const c of CASES) {
      for (const step of c.script ?? defaultScript(c.op)) {
        if (typeof step.transcript === 'string') names.add(step.transcript)
      }
    }
    expect(names.size).toBeGreaterThan(0)
    for (const name of names) {
      expect(['real', 'synthetic']).toContain(loadTranscript(name).meta.source)
    }
  })
})
