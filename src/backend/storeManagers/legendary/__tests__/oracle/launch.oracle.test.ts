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
import { join } from 'path'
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
import type { GameSettings, WineInstallation } from 'common/types'

const SLICE = 'launch'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 1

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

interface LaunchCase {
  id: string
  platform: OraclePlatform
  seed: string
  settings?: (rig: LibraryRig) => Partial<GameSettings>
  rig?: RigOptions
  script?: readonly RunnerScriptStep[]
  input?: Partial<LaunchInput>
  /** Replaces the plain `launch(...)` of the funnel (an abort fired mid-run, say). */
  run?: (lr: LaunchRig) => Promise<Outcome>
  /** What the case looks at afterwards (a copied file, say), recorded as `after`. */
  after?: (lr: LaunchRig) => Json
  notes?: readonly string[]
}

/** The shape every launch case is named by. */
const launchCase = (
  platform: OraclePlatform,
  what: string,
  rest: Omit<LaunchCase, 'id' | 'platform' | 'seed'> &
    Partial<Pick<LaunchCase, 'seed'>>
): LaunchCase => ({
  id: `launch--${platform}--${what}`,
  platform,
  seed: 'windows',
  ...rest
})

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

const LAUNCH_CASES: readonly LaunchCase[] = [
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
  })
]

const CASES: readonly LaunchCase[] = LAUNCH_CASES

// ---------------------------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------------------------

const abortCallsOf = (lr: LaunchRig): string[] => [
  ...(lr.rig.runner?.aborts.calledIds ?? [])
]

const runLaunchCase = async (c: LaunchCase): Promise<void> => {
  const seedDir = writeOrCheckSeed(SLICE, c.seed, SEEDS[c.seed] ?? {})
  let gameSettings: Json = {}
  await createLaunchRig(
    {
      ...c.rig,
      platform: c.platform,
      seedDir,
      script: c.script ?? [launchStep()],
      gameSettings: (rig) => {
        const settings = c.settings?.(rig) ?? {}
        gameSettings = rig.profile.normaliseValue(settings) as Json
        return { [APP]: settings }
      }
    },
    async (lr) => {
      const outcome = await (c.run
        ? c.run(lr)
        : lr.launch({ appName: APP, ...c.input }))
      lr.rig.runner?.expectAllConsumed()
      const after = c.after?.(lr)
      writeOrCompareGolden(SLICE, c.id, {
        case: c.id,
        op: 'launch',
        seed: c.seed,
        platform: c.platform,
        input: {
          call: { appName: APP, ...c.input },
          gameSettings,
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
          runnerScript: (c.script ?? [launchStep()]).map(describeStep)
        },
        meta: { notes: c.notes ?? [] },
        ...outcome,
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
    await runLaunchCase(c)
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
      for (const step of c.script ?? [launchStep()]) {
        if (typeof step.transcript === 'string') names.add(step.transcript)
      }
    }
    expect(names.size).toBeGreaterThan(0)
    for (const name of names) {
      expect(['real', 'synthetic']).toContain(loadTranscript(name).meta.source)
    }
  })
})
