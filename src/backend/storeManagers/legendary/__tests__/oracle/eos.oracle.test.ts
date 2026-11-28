/**
 * The EOS overlay oracle (91-10, D-13, D-06, D-07, D-28): the eight real functions of `eos_overlay.ts` (`getStatus`,
 * `getLatestVersion`, `updateInfo`, `install`, `remove`, `enable`, `disable`, `isEnabled`) recorded from the
 * TypeScript through the scripted runner of 91-06 (with its abort hook) over the 91-03 and 91-04 EOS transcripts,
 * before any Rust EOS operation exists. The Rust ops of 91-17 are held to the argv, abort ids, status messages, log
 * lines and results recorded here.
 *
 * Every case is a golden `eos/<case>.json`, named `eos--<op>--<platform>-<branch>`: the rig's record (see
 * `libraryRig.ts`: `calls` with their results, `runnerCalls` in the shape the Rust replay also records, `frontend`
 * messages, `bus` emits, `logs`) plus `input` (the platform, the per-game settings, the files written into the
 * profile and the scripts that answered the runner), `abortCalls` (the ids the observers passed to `aborts.call`),
 * and whatever the case adds (`overlayGame`, `legendaryWrites`).
 *
 * The platform is injected (`injectPlatform`): a macOS host records the Windows and Linux branches too. Nothing real
 * runs: no legendary is spawned, no registry or Wine prefix is touched (D-28); a Linux prefix is a folder of the fake
 * profile that holds (or lacks) a `user.reg`.
 *
 * What is synthetic, and labelled so: the `Overlay enabled: Yes|No` lines (the 91-04 `eos-info-enabled-*`
 * transcripts), the `enable`, `disable` and `remove` outputs, the install output, and the Windows registry-path and
 * Linux Vulkan-layer `info` variants (Pitfall 13) built in this file. A real Windows or Linux run stays Phase 99.
 *
 * The `legendarySetup` pre-launch sequence that drives the Linux overlay-on path (with its `EOS Overlay: Enabling`
 * log line) is recorded with the launch goldens in 91.1; this file pins the commands it runs.
 *
 * A recorded answer that looks wrong is kept as recorded (D-15, D-20); the SUMMARY lists those.
 * `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes goldens and seeds; the default compares.
 */
import { mkdirSync, writeFileSync } from 'fs'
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
  withLibraryRig,
  type LibraryRig
} from 'backend/testUtils/legendaryOracle/libraryRig'
import type { RunnerScriptStep } from 'backend/testUtils/legendaryOracle/scriptedRunner'
import {
  injectPlatform,
  withInjected
} from 'backend/testUtils/launchOracle/probes'
import type { OraclePlatform } from 'backend/testUtils/engineWineOracle/harness'
import { createTestGameConfigs } from 'backend/testUtils/testConfig'
import type { GameSettings } from 'common/types'
import type { ManagerDeps } from 'backend/services/types'
import * as eos from 'backend/storeManagers/legendary/eos_overlay/eos_overlay'

const SLICE = 'eos'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const EOS_FLOOR = 1

/** The overlay's own app name (`eosOverlayAppName`), the abort id and the game entry the size is set on. */
const OVERLAY_APP = '98bc04bc842e4906993fd6d6644ffb8d'
/** The capture title of 91-03 and 91-04: the game whose Wine prefix a per-game case asks about. */
const APP = 'a65a0afe57db4cd1ae1d3f38e5c536a2'

type Json = Record<string, unknown>
type Seed = Record<string, string>

// ---------------------------------------------------------------------------------------------
// Seeds (synthetic config trees, D-03). The overlay's two version files live in the legendary config dir.
// ---------------------------------------------------------------------------------------------

const json = (value: unknown): string => `${JSON.stringify(value, null, 2)}\n`

const SEEDS: Record<string, Seed> = {
  /** Installed, but not in the default location. */
  'installed-elsewhere': {
    'overlay_install.json': json({
      version: '1.2.3',
      install_path: '/Opt/Oracle/eos_overlay'
    })
  }
}

// ---------------------------------------------------------------------------------------------
// Scripts
// ---------------------------------------------------------------------------------------------

/** A runner step that answers the first not yet used call it matches. */
interface EosStep extends RunnerScriptStep {
  /** What the step answers, recorded in the golden's `input`. */
  desc: string
}
const eosStep = (
  desc: string,
  match: (parts: readonly string[]) => boolean,
  transcript: string | Transcript,
  extra: Partial<RunnerScriptStep> = {}
): EosStep => ({ desc, match, transcript, ...extra })

/** `eos-overlay <action>`, with the `-y` flag required, forbidden, or ignored (`null`). */
const eosCall =
  (action: string, yes: boolean | null = null) =>
  (parts: readonly string[]): boolean =>
    parts[0] === 'eos-overlay' &&
    parts[1] === action &&
    (yes === null || parts.includes('-y') === yes)

const describeStep = (s: EosStep): Json => ({
  step: s.desc,
  fragment: s.fragment ?? 'recorded',
  transcript:
    typeof s.transcript === 'string'
      ? s.transcript
      : {
          caseId: s.transcript.caseId,
          source: s.transcript.meta.source,
          exit: s.transcript.meta.exit,
          chunks: s.transcript.chunks.map(({ pipe, text }) => ({ pipe, text }))
        }
})

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

/** Writes a file into the profile before the flow runs; recorded in the golden's `input.setupFiles`. */
type Put = (rig: LibraryRig, absolutePath: string, text: string) => void

interface EosCase {
  id: string
  op: string
  platform: OraclePlatform
  /** The seed the legendary config dir starts from; none means an empty config dir. */
  seed?: string
  script?: readonly EosStep[]
  /** The per-game settings of `APP` (a Linux prefix is a path inside the profile, built from its home). */
  gameSettings?: (rig: LibraryRig) => Partial<GameSettings>
  setup?: (rig: LibraryRig, put: Put) => void
  run: (rig: LibraryRig) => Promise<Json | void>
  notes?: readonly string[]
}

const overlayDeps = (rig: LibraryRig): eos.EosOverlayDeps => rig.deps

const abortCalls = (rig: LibraryRig): Json => ({
  abortCalls: [...(rig.runner?.aborts.calledIds ?? [])]
})

/** Every size `install` sets on the overlay's game entry (bytes), then read back after the run by the case. */
function watchDownloadSize(rig: LibraryRig): number[] {
  const sizes: number[] = []
  const game = rig.manager.getGame(OVERLAY_APP)
  const real = game.setCurrentDownloadSize.bind(game)
  jest.spyOn(game, 'setCurrentDownloadSize').mockImplementation((size) => {
    sizes.push(size)
    real(size)
  })
  return sizes
}

const configFile = (rig: LibraryRig, name: string): string =>
  join(rig.profile.legendaryConfigPath, name)

/** The overlay installed in its default location (`<tools>/eos_overlay`), which depends on the profile. */
const installedAtDefault = (rig: LibraryRig, put: Put): void =>
  put(
    rig,
    configFile(rig, 'overlay_install.json'),
    json({
      version: '1.2.3',
      install_path: join(rig.profile.toolsPath, 'eos_overlay')
    })
  )

// --- Transcripts built here (labelled synthetic) -----------------------------------------------

type Exit = { code: number | null; signal: string | null }
const EXIT_OK: Exit = { code: 0, signal: null }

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

// --- The cases ------------------------------------------------------------------------------------

/** The probe run (no `-y`) then the `-y` run: the install's two runner calls. */
const installScript = (
  probe: string | Transcript = 'eos-install-size-probe',
  install: string | Transcript = 'eos-install'
): readonly EosStep[] => [
  eosStep(
    'eos-overlay install --path <default>, no -y: the size probe, aborted from its observer',
    eosCall('install', false),
    probe
  ),
  eosStep(
    'eos-overlay install -y --path <default>: the install',
    eosCall('install', true),
    install
  )
]

const CASES: EosCase[] = [
  {
    id: 'eos--install--macos-fresh',
    op: 'install',
    platform: 'mac',
    script: installScript(),
    notes: [
      'The probe is the real 91-04 capture: it ends at the `Download size:` line, whose match aborts the run from its ' +
        'observer (`aborts.call` with the overlay app name). The install run is the synthetic `eos-install` transcript ' +
        '(a real `eos-overlay install -y` never runs, D-28).'
    ],
    run: async (rig) => {
      const sizes = watchDownloadSize(rig)
      await rig.call('install()', () => eos.install(overlayDeps(rig)))
      return {
        ...abortCalls(rig),
        overlayGame: {
          setCurrentDownloadSizeCalls: sizes,
          currentDownloadSize: rig.manager
            .getGame(OVERLAY_APP)
            .getCurrentDownloadSize()
        }
      }
    }
  }
]

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

const runCase = async (c: EosCase): Promise<void> => {
  const seedDir = c.seed
    ? writeOrCheckSeed(SLICE, c.seed, SEEDS[c.seed] ?? {})
    : undefined
  const setupFiles: Record<string, string> = {}
  const runnerResults: Json[] = []
  let gameSettings: Json | undefined
  await withLibraryRig(
    {
      seedDir,
      epicOffline: false,
      bus: true,
      script: c.script ?? [],
      setup: (rig) => {
        const put: Put = (target, absolutePath, text) => {
          mkdirSync(dirname(absolutePath), { recursive: true })
          writeFileSync(absolutePath, text)
          setupFiles[target.profile.normalise(absolutePath)] =
            target.profile.normalise(text)
        }
        if (c.gameSettings) {
          const settings = c.gameSettings(rig)
          gameSettings = rig.profile.normaliseValue(settings) as Json
          ;(
            rig.deps as { gameConfigs: ManagerDeps['gameConfigs'] }
          ).gameConfigs = createTestGameConfigs({ [APP]: settings })
        }
        c.setup?.(rig, put)
        // The answer each runner call got: the abort flag and the error text are what the flows read.
        const real = rig.deps.commandRunner.callRunner
        rig.deps.commandRunner.callRunner = async (...args) => {
          const result = await real(...args)
          runnerResults.push({
            abort: result.abort ?? false,
            error: result.error ?? null
          })
          return result
        }
      }
    },
    async (rig) => {
      const extra = await withInjected(
        [injectPlatform(c.platform)],
        async () => (await c.run(rig)) ?? {}
      )
      rig.runner?.expectAllConsumed()
      writeOrCompareGolden(SLICE, c.id, {
        case: c.id,
        op: c.op,
        seed: c.seed ?? null,
        platform: c.platform,
        input: {
          gameSettings: gameSettings ?? null,
          setupFiles,
          runnerScript: (c.script ?? []).map(describeStep)
        },
        meta: { notes: c.notes ?? [] },
        ...rig.record({ runnerResults, ...extra })
      })
    }
  )
}

describe('legendary EOS overlay oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await runCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, EOS_FLOOR)
    syncSeeds(
      SLICE,
      CASES.flatMap((c) => (c.seed ? [c.seed] : []))
    )
    assertManifest(SLICE, ids, EOS_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, EOS_FLOOR)
  })

  it('every transcript a case scripts is committed and says whether it is real', () => {
    const names = new Set<string>()
    for (const c of CASES) {
      for (const s of c.script ?? []) {
        if (typeof s.transcript === 'string') names.add(s.transcript)
      }
    }
    expect(names.size).toBeGreaterThan(0)
    for (const name of names) {
      expect(['real', 'synthetic']).toContain(loadTranscript(name).meta.source)
    }
  })
})

// Referenced by the cases Task 2 adds.
void invented
void EXIT_OK
void installedAtDefault
void SEEDS
