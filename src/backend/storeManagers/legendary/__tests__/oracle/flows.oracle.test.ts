/**
 * The legendary command-flow oracle (91-09, D-13): the real `LegendaryGame` flows (`install`, `update`, `repair`,
 * `uninstall`, `importGame`, `syncSaves`, `forceUninstall`) and `LegendaryLibraryManager.toggleGamesSync`, recorded from
 * the TypeScript through the scripted runner of 91-06 over the real 91-03 and 91-04 transcripts (or labelled synthetic
 * ones), before any Rust flow exists. The Rust ops of 91-14, 91-15 and 91-16 are held to the argv, env, abort ids,
 * frontend messages, bus emits, store writes and file effects recorded here.
 *
 * Every case is a golden `flows/<case>.json`: the rig's record (see `libraryRig.ts`: calls with their results,
 * `runnerCalls` in the shape the Rust replay also records, `rustInvocations`, `spawnCalls`, `processCalls`,
 * `storeWrites`, `frontend`, `bus`, `logs`, `state`) plus `input` (the settings, the platform and the scripts that
 * answered the runner, `spawnAsync` and `runner.run`), `files` (the bytes of `third-party-installed.json` afterwards)
 * and whatever the case adds (`abortCalls`, `legendaryWrites`, `requests`, `fsProbes`).
 *
 * What is NOT recorded, on purpose: no real legendary, installer, rsync or network runs (the harness spawns nothing,
 * D-18). The installer download of an EA or Ubisoft install goes through `downloadFile`, whose transfer is a third
 * party client; the oracle intercepts the `HEAD` request of `axiosClient` (a request adapter, never a module mock) and
 * records the failing branch, and an installer already on disk is the other branch. A successful transfer is not
 * recorded.
 *
 * A recorded answer that looks wrong is kept as recorded (D-15, D-20); the SUMMARY lists those.
 * `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes goldens, seeds and deltas; the default compares.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import { realTurn } from 'backend/__tests__/oracle/oracleCommon'
import {
  assertManifest,
  expectEmptyCasesToFail,
  loadTranscript,
  recordDelta,
  syncManifest,
  syncSeeds,
  writeOrCheckSeed,
  writeOrCompareGolden,
  type Transcript
} from 'backend/testUtils/legendaryOracle/harness'
import {
  metadataFile,
  withLibraryRig,
  type LibraryRig
} from 'backend/testUtils/legendaryOracle/libraryRig'
import type {
  ProcessRunStep,
  RunnerScriptStep,
  SpawnScriptStep
} from 'backend/testUtils/legendaryOracle/scriptedRunner'
import {
  injectPlatform,
  withInjected
} from 'backend/testUtils/launchOracle/probes'
import type { OraclePlatform } from 'backend/testUtils/engineWineOracle/harness'
import type { AppSettings } from 'common/types'
import {
  RUST_SHORTCUTS_ADD,
  RUST_SHORTCUTS_REMOVE,
  RUST_SHORTCUTS_STEAM_REMOVE
} from 'common/types/sidecarTransport'

const SLICE = 'flows'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const FLOWS_FLOOR = 1

/** The capture title of 91-03 and 91-04: the demo the real transcripts were recorded over. */
const APP = 'a65a0afe57db4cd1ae1d3f38e5c536a2'
const TITLE = 'Our Free World Demo'

type Json = Record<string, unknown>
type Seed = Record<string, string>

// ---------------------------------------------------------------------------------------------
// Seeds: synthetic config trees (D-03). Nothing is read from an account's legendary config.
// ---------------------------------------------------------------------------------------------

const release = (...platforms: string[]): Json => ({
  releaseInfo: [{ appId: APP, id: `${APP}-release-id`, platform: platforms }]
})
const metadata = (override: Json = {}): Seed => ({
  [`metadata/${APP}.json`]: metadataFile(APP, TITLE, {
    ...release('Windows', 'Mac'),
    ...override
  })
})

const SEEDS: Record<string, Seed> = {
  game: metadata()
}

// ---------------------------------------------------------------------------------------------
// Scripts
// ---------------------------------------------------------------------------------------------

/** A runner step that answers the first not yet used call of one legendary subcommand. */
interface FlowStep extends RunnerScriptStep {
  /** The subcommand the step answers (recorded in the golden's `input`; the matcher is built from it). */
  sub: string
}
const step = (
  sub: string,
  transcript: string | Transcript,
  extra: Partial<RunnerScriptStep> = {}
): FlowStep => ({
  sub,
  match: (parts) => parts[0] === sub,
  transcript,
  ...extra
})

/** What each step of a case's script is, as the golden records it. */
const describeStep = (s: FlowStep): Json => ({
  subcommand: s.sub,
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

/** The JSON a `legendary info --json` transcript printed on stdout (the install info the flows read). */
function infoJson(transcript: string): unknown {
  const stdout = loadTranscript(transcript)
    .chunks.filter((chunk) => chunk.pipe === 'stdout')
    .map((chunk) => chunk.text)
    .join('')
  return JSON.parse(stdout)
}

/** Every channel the flows may ask Rust: the shortcut ops (their answers are not read by the TS). */
const SHORTCUT_CHANNELS: Record<string, () => unknown> = {
  [RUST_SHORTCUTS_ADD]: () => null,
  [RUST_SHORTCUTS_REMOVE]: () => null,
  [RUST_SHORTCUTS_STEAM_REMOVE]: () => null
}

/** Several real event-loop turns, so a fire-and-forget step (shortcuts, the arch check) has settled. */
const settle = async (): Promise<void> => {
  for (let turn = 0; turn < 20; turn += 1) await realTurn()
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

type Put = (rig: LibraryRig, rel: string, text: string) => void

interface FlowCase {
  id: string
  flow: string
  seed: string
  /** The platform the flow runs as; every host records the same (default `mac`, the profile layout). */
  platform?: OraclePlatform
  script?: readonly FlowStep[]
  settings?: Partial<AppSettings>
  spawn?: readonly SpawnScriptStep[]
  processRunner?: readonly ProcessRunStep[]
  /** The install info is cached from `info-json-installed` unless this is false. */
  installInfoCached?: false
  /** Files written into the profile before the flow runs; recorded in the golden's `input.setupFiles`. */
  setup?: (rig: LibraryRig, put: Put) => void
  run: (rig: LibraryRig, put: Put) => Promise<Json | void>
}

const game = (rig: LibraryRig) => rig.manager.getGame(APP)

/** The install arguments of a flow, with the path inside the profile. */
const installArgs = (
  rig: LibraryRig,
  platformToInstall: 'Windows' | 'Mac' | 'Linux',
  extra: Json = {}
) => ({
  path: join(rig.profile.home, 'Games'),
  platformToInstall,
  ...extra
})

const label = (rig: LibraryRig, text: string): string =>
  rig.profile.normalise(text)

const installCall = (rig: LibraryRig, args: ReturnType<typeof installArgs>) =>
  rig.call(label(rig, `install(${JSON.stringify(args)})`), () =>
    game(rig).install(args as never)
  )

const CASES: readonly FlowCase[] = [
  // --- install ------------------------------------------------------------------------------
  {
    id: 'flows--install--capture-title-plain',
    flow: 'install',
    seed: 'game',
    script: [step('install', 'install-capture-title')],
    run: async (rig) => {
      const result = await installCall(rig, installArgs(rig, 'Windows'))
      // The tracer's own acceptance: one install run under the app name's abort id, observed, with progress.
      expect(result).toEqual({ status: 'done' })
      expect(rig.runner?.calls).toHaveLength(1)
      expect(rig.runner?.calls[0]?.abortId).toBe(APP)
      expect(rig.runner?.calls[0]?.observes).toBe(true)
      expect(
        rig.record().frontend as Array<{ channel: string }>
      ).toContainEqual(expect.objectContaining({ channel: 'progressUpdate' }))
    }
  }
]

// ---------------------------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------------------------

const GOLDEN_DIR = join(
  __dirname,
  ...Array<string>(6).fill('..'),
  'src-tauri',
  'crates',
  'gamelib-legendary',
  'tests',
  'fixtures',
  'golden',
  SLICE
)

/** The deliberate Rust differences of this slice (D-20), keyed by what the Rust replay drops or changes. */
const DELTAS: Record<string, string> = {
  'install-post-steps-run-in-ts':
    'The TS install does three things after the runner calls: it adds the desktop shortcuts (a fire-and-forget `addShortcuts`, the ' +
    '`shortcuts_add` rust channel), and on macOS for a Mac install it re-reads installed.json (`refreshInstalled`), reloads the ' +
    'game (`getGameInfo(app, true)`) and runs the fire-and-forget arch check (`lipo -archs` through `runner.run`, then the ' +
    'macArch store, `applyLegendaryMacArch` and a `pushGameToLibrary` frontend message). They act on TS-owned state (the ' +
    'library state, the shortcut service and the macArch store), so the Rust install op of 91-14 does not run them in 91 and ' +
    'the TS caller keeps running them. Its replay therefore drops, from the install cases: the `shortcuts_add` rust ' +
    'invocation, every `processCalls` entry, the `pushGameToLibrary` frontend message, and the library `state` and store ' +
    'writes the post-steps cause. Everything the runner did (argv, env, abort id, log writers, progress messages, bus emits, ' +
    'the third-party file) is compared. 91.1 removes this key when the state moves to Rust.'
}

const runCase = async (c: FlowCase): Promise<void> => {
  const seedDir = writeOrCheckSeed(SLICE, c.seed, SEEDS[c.seed] ?? {})
  const setupFiles: Record<string, string> = {}
  const put: Put = (rig, rel, text) => {
    const target = join(rig.profile.home, ...rel.split('/'))
    mkdirSync(dirname(target), { recursive: true })
    writeFileSync(target, text)
    setupFiles[`<HOME>/${rel}`] = rig.profile.normalise(text)
  }
  const platform = c.platform ?? 'mac'
  await withLibraryRig(
    {
      seedDir,
      epicOffline: false,
      bus: true,
      script: c.script ?? [],
      settings: c.settings,
      spawn: c.spawn ?? [],
      processRunner: c.processRunner ?? [],
      rustChannels: SHORTCUT_CHANNELS,
      setup: (rig) => {
        if (c.installInfoCached !== false) {
          rig.deps.stores.legendary.installStore.set(
            APP,
            infoJson('info-json-installed') as never
          )
        }
        c.setup?.(rig, put)
      }
    },
    async (rig) => {
      const extra = await withInjected([injectPlatform(platform)], async () => {
        await rig.boot()
        const ran = (await c.run(rig, put)) ?? {}
        await settle()
        return ran
      })
      rig.runner?.expectAllConsumed()
      const thirdParty = join(
        rig.profile.legendaryConfigPath,
        'third-party-installed.json'
      )
      writeOrCompareGolden(SLICE, c.id, {
        case: c.id,
        flow: c.flow,
        seed: c.seed,
        platform,
        input: {
          settings: c.settings ?? {},
          installInfoCached: c.installInfoCached !== false,
          setupFiles,
          runnerScript: (c.script ?? []).map(describeStep),
          spawnScript: (c.spawn ?? []).map(({ command, argv, result }) => ({
            command,
            argv,
            result
          })),
          processScript: (c.processRunner ?? []).map(
            ({ command, argv, result, throws }) => ({
              command,
              argv,
              result,
              throws
            })
          )
        },
        files: {
          'third-party-installed.json': existsSync(thirdParty)
            ? readFileSync(thirdParty, 'utf8')
            : null
        },
        ...rig.record(extra)
      })
    }
  )
}

/** Write mode records the deltas; compare mode asserts the committed file holds exactly these. */
function syncDeltas(): void {
  if (process.env.GAMELIB_WRITE_LEGENDARY_GOLDEN === '1') {
    for (const [key, reason] of Object.entries(DELTAS)) {
      recordDelta(SLICE, key, reason)
    }
    return
  }
  const file = join(GOLDEN_DIR, 'deltas.json')
  expect(existsSync(file)).toBe(true)
  expect(JSON.parse(readFileSync(file, 'utf8'))).toEqual(DELTAS)
}

describe('legendary command-flow oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await runCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, FLOWS_FLOOR)
    syncSeeds(
      SLICE,
      CASES.map((c) => c.seed)
    )
    assertManifest(SLICE, ids, FLOWS_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, FLOWS_FLOOR)
  })

  it('records the delta the Rust install op keeps', () => {
    syncDeltas()
  })

  it('every case runs over a seed this file builds, and every seed has a case', () => {
    for (const c of CASES) expect(SEEDS[c.seed]).toBeDefined()
    expect(
      Object.keys(SEEDS).filter((id) => !CASES.some((c) => c.seed === id))
    ).toEqual([])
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
