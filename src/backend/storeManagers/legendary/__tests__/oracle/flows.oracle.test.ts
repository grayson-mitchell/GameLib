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
 *
 * Retired after the cut-over (91-20, D-13): `LegendaryGame.install` and `update` now reach the Rust ops through the D-12
 * shims, so the TypeScript no longer runs the recorded flow and these cases cannot be recorded or compared from it. They
 * are listed in `RETIRED_AFTER_CUTOVER`; compare and write mode skip their recording, their goldens stay as the committed
 * reference, and the Rust replay (`golden_flows_install.rs`) holds the Rust ops to them. A test below asserts each retired
 * golden still exists and that the Rust replay names the slice and the two case prefixes. Every other case keeps comparing.
 *
 * The default save path cases (91.2-07) retire the same way in 91.2-09: `save_sync.ts`'s legendary arm became the `legendaryDefaultSavePath`
 * shim, so the six `flows--defaultsavepath--*` goldens stay as the reference and `golden_flows_other.rs` holds the Rust op to them.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'fs'
import { dirname, join, relative, sep } from 'path'
import { getDefaultSavePath, type SaveSyncDeps } from 'backend/save_sync'
import gracefulFs from 'graceful-fs'
import { realTurn } from 'backend/testUtils/legendaryOracle/oracleCommon'
import { axiosClient } from 'backend/utils'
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
  attribute,
  installedEntry,
  installedFile,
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
const FLOWS_FLOOR = 76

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

const managedBy = (launcher: string): Json => ({
  customAttributes: { ThirdPartyManagedApp: attribute(launcher) }
})
const files = (...parts: Seed[]): Seed => Object.assign({}, ...parts) as Seed
const installedWindows: Seed = {
  'installed.json': installedFile([installedEntry(APP, TITLE)])
}
/** `third-party-installed.json` as the TS writes it: a JSON list of `[app, platform]`, no trailing newline. */
const thirdPartyFile = (...entries: Array<[string, string]>): Seed => ({
  'third-party-installed.json': JSON.stringify(entries)
})

/** `installed.json` with the capture title installed for Mac, so a Mac host runs it natively; `savePath` is what legendary stored. */
const installedMac = (savePath: string | null): Seed => ({
  'installed.json': installedFile([
    installedEntry(APP, TITLE, {
      platform: 'Mac',
      executable: 'MacDemo',
      save_path: savePath
    })
  ])
})
/**
 * A save path legendary stored on an earlier run (synthetic; legendary computes it from the title's save folder). It sits on a
 * volume, not under a home folder: a seed file is replayed verbatim, so a `<HOME>` placeholder would not expand and a real
 * `/Users/<name>` path would trip the fixture redaction scan.
 */
const STORED_SAVE_PATH = '/Volumes/Oracle/Saves/old-save-folder'

const SEEDS: Record<string, Seed> = {
  game: metadata(),
  'game-installed-mac': files(metadata(), installedMac(null)),
  'game-installed-mac-save-path': files(
    metadata(),
    installedMac(STORED_SAVE_PATH)
  ),
  'game-installed': files(metadata(), installedWindows),
  /** An installed title whose metadata file is not there, so the library never loads its entry. */
  'game-installed-no-metadata': files(installedWindows),
  'game-ea': metadata(managedBy('Origin')),
  'game-ea-installed': files(
    metadata(managedBy('Origin')),
    thirdPartyFile([APP, 'Windows'])
  ),
  'game-ea-with-another-installed': files(
    metadata(managedBy('Origin')),
    thirdPartyFile(['OtherThirdPartyApp', 'Windows'])
  ),
  'game-ubisoft': metadata(managedBy('UbisoftConnect')),
  'game-other-managed': metadata(managedBy('Some Other Launcher'))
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
  /** Whether the install info is cached from `info-json-installed`; default: for install and update flows only. */
  installInfoCached?: boolean
  /** More rust channels to answer, over the shortcut ops. */
  rustChannels?: Record<string, () => unknown>
  /** More of the case's input (what a stand-in answers), merged into the golden's `input`. */
  inputExtra?: Json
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

// --- Transcripts built here (labelled synthetic) -----------------------------------------------

type Exit = { code: number | null; signal: string | null }
const EXIT_OK: Exit = { code: 0, signal: null }
const EXIT_1: Exit = { code: 1, signal: null }
const EXIT_SIGTERM: Exit = { code: null, signal: 'SIGTERM' }

/** A committed transcript with another exit, labelled synthetic: the text is real, the ending is not. */
const withExit = (base: string, caseId: string, exit: Exit): Transcript => {
  const transcript = loadTranscript(base)
  return {
    ...transcript,
    caseId,
    meta: { ...transcript.meta, source: 'synthetic', exit }
  }
}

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

// --- Helpers a case uses -------------------------------------------------------------------------

/**
 * Starts `start`, waits until the scripted runner has seen its call, then fires the abort id (what the renderer's
 * cancel does), and answers what `start` resolved to. The run under that id ends with `{ abort: true }`.
 */
async function abortWhileRunning<T>(
  rig: LibraryRig,
  id: string,
  start: () => Promise<T>
): Promise<T> {
  const before = rig.runner?.calls.length ?? 0
  const pending = start()
  for (let turn = 0; turn < 1000; turn += 1) {
    if ((rig.runner?.calls.length ?? 0) > before) break
    await Promise.resolve()
  }
  rig.runner?.aborts.call(id)
  return pending
}
const abortCalls = (rig: LibraryRig): Json => ({
  abortCalls: [...(rig.runner?.aborts.calledIds ?? [])]
})

/** Runs `then` after each legendary run, as legendary's own files change when it finishes. */
function afterEachLegendaryRun(rig: LibraryRig, then: () => void): void {
  const real = rig.deps.commandRunner.callRunner
  rig.deps.commandRunner.callRunner = async (...args) => {
    const result = await real(...args)
    then()
    return result
  }
}

/** The runner call ends, then rejects: the way a run that could not be waited on fails. */
function failAfterRun(rig: LibraryRig, message: string): void {
  const real = rig.deps.commandRunner.callRunner
  rig.deps.commandRunner.callRunner = async (...args) => {
    await real(...args)
    throw new Error(message)
  }
}

/** The path of an installer the third-party install looks for, in the profile's redist folder. */
const installerRel = (rig: LibraryRig, name: string): string =>
  `${relative(rig.profile.home, rig.profile.toolsPath).split(sep).join('/')}/redist/legendary/${name}`

const EA_INSTALLER = 'EAappInstaller.exe'
const UBISOFT_INSTALLER = 'UbisoftConnectInstaller.exe'
const INSTALLER_STAND_IN = 'a stand-in for an installer; nothing runs it\n'

/** Intercepts `axiosClient` requests: records them and fails each before the wire (no network, no mock). */
function failRequestsBeforeTheWire(requests: Json[]): () => void {
  const id = axiosClient.interceptors.request.use((config) => {
    requests.push({ method: config.method, url: config.url })
    config.adapter = () =>
      Promise.reject(new Error('synthetic: the network is unreachable'))
    return config
  })
  return () => axiosClient.interceptors.request.eject(id)
}

/** The Epic Games Launcher manifests folder `toggleGamesSync` creates on Windows. */
const WINDOWS_MANIFESTS =
  'C:\\ProgramData\\Epic\\EpicGamesLauncher\\Data\\Manifests'

/**
 * Answers `existsSync` for the Windows manifests folder with `exists`, records both probes of it, and does not
 * create it (on a real Windows host the real folder would be made). Every other path goes to the real function.
 */
function probeWindowsManifests(exists: boolean, probes: Json[]): () => void {
  const realExists = gracefulFs.existsSync
  const realMkdir = gracefulFs.mkdirSync
  const existsSpy = jest.spyOn(gracefulFs, 'existsSync')
  existsSpy.mockImplementation(((path: string) => {
    if (path !== WINDOWS_MANIFESTS) return realExists(path)
    probes.push({ call: 'existsSync', path, answer: exists })
    return exists
  }) as never)
  const mkdirSpy = jest.spyOn(gracefulFs, 'mkdirSync')
  mkdirSpy.mockImplementation(((path: string, options?: unknown) => {
    if (path !== WINDOWS_MANIFESTS) {
      return (realMkdir as (p: string, o?: unknown) => unknown)(path, options)
    }
    probes.push({ call: 'mkdirSync', path, options })
    return undefined
  }) as never)
  return () => {
    existsSpy.mockRestore()
    mkdirSpy.mockRestore()
  }
}

const macInstallPath = (rig: LibraryRig): string =>
  join(rig.profile.home, 'Games', 'DemoOurFreeWorld301a6')

/** Mac post-step cases: the Mach-O stand-in the arch check finds, and legendary writing installed.json. */
function macInstallSetup(rig: LibraryRig, put: Put): void {
  put(
    rig,
    `Games/DemoOurFreeWorld301a6/MacDemo`,
    'a stand-in for a Mach-O binary; lipo is scripted\n'
  )
}
const macInstalledJson = (rig: LibraryRig): string =>
  installedFile([
    installedEntry(APP, TITLE, {
      platform: 'Mac',
      executable: 'MacDemo',
      install_path: macInstallPath(rig)
    })
  ])
function legendaryWritesInstalledJson(rig: LibraryRig): Json {
  const text = macInstalledJson(rig)
  afterEachLegendaryRun(rig, () => {
    writeFileSync(join(rig.profile.legendaryConfigPath, 'installed.json'), text)
  })
  return { legendaryWrites: { '<CONFIG>/installed.json': text } }
}

/** The shortcut rust channel rejecting, the way a partial write answers. */
const SHORTCUT_ADD_REJECTS: Record<string, () => unknown> = {
  [RUST_SHORTCUTS_ADD]: () => {
    throw new Error('Could not write shortcuts: the desktop folder is locked')
  }
}

const sdl = (rig: LibraryRig, platform: 'Windows' | 'Mac', ...tags: string[]) =>
  installCall(rig, installArgs(rig, platform, { sdlList: tags }))

const SAVES = (rig: LibraryRig): string => join(rig.profile.home, 'Saves')

const syncCase = (
  branch: string,
  arg: string,
  transcript: string | Transcript
): FlowCase => ({
  id: `flows--syncsaves--${branch}`,
  flow: 'syncSaves',
  seed: 'game',
  script: [step('sync-saves', transcript)],
  run: async (rig) => {
    await rig.call(
      label(rig, `syncSaves(${JSON.stringify(arg)}, <HOME>/Saves)`),
      () => game(rig).syncSaves(arg, SAVES(rig))
    )
  }
})

// --- getDefaultSavePath (91.2-07, research gap 1) -----------------------------------------------

/** The save path a run of `legendary sync-saves --accept-path` stores (synthetic: legendary computes it from the title). */
const COMPUTED_SAVE_PATH = (rig: LibraryRig): string =>
  join(rig.profile.home, 'Saves', 'Our Free World Demo')

/** What the Wine environment stand-in answers for a title that is not native (a fixed env: the real one is the host's). */
const WINE_ENV: Record<string, string> = {
  WINEPREFIX: '/wine/prefixes/oracle',
  WINEDEBUG: '-all'
}

/** `installed.json` after the title's entry has gone from it (written after boot, before the call). */
const LOST_ENTRY = '{}\n'

/** `installed.json` as legendary leaves it after a run that stored `savePath` for the capture title. */
const installedAfterRun = (
  savePath: string,
  platform: 'Windows' | 'Mac'
): string =>
  installedFile([
    installedEntry(APP, TITLE, {
      platform,
      ...(platform === 'Mac' ? { executable: 'MacDemo' } : {}),
      save_path: savePath
    })
  ])

interface SavePathOptions {
  branch: string
  seed: string
  /** The platform of the installed title: a Mac title is native on the Mac host the oracle records as. */
  titlePlatform: 'Windows' | 'Mac'
  script: readonly FlowStep[]
  /** What `installed.json` holds after each run (`null`: legendary writes nothing); one entry per scripted run. */
  writes?: ReadonlyArray<(rig: LibraryRig) => string | null>
  /** How many times the save path is asked for. */
  times?: number
  /** `installed.json` loses the title after boot, so the stored path cannot be discarded. */
  loseInstalledEntry?: boolean
}

const defaultSavePathCase = (o: SavePathOptions): FlowCase => ({
  id: `flows--defaultsavepath--${o.branch}`,
  flow: 'defaultSavePath',
  seed: o.seed,
  script: o.script,
  inputExtra: {
    wineEnv: WINE_ENV,
    ...(o.loseInstalledEntry ? { installedJsonBeforeCall: LOST_ENTRY } : {})
  },
  run: async (rig) => {
    const installedPath = join(
      rig.profile.legendaryConfigPath,
      'installed.json'
    )
    const wineCalls: Json[] = []
    const launcher = {
      verifyWinePrefix: () => {
        wineCalls.push({ call: 'verifyWinePrefix' })
        return Promise.resolve({ res: { stdout: '', stderr: '' } })
      },
      setupWineEnvVars: () => {
        wineCalls.push({ call: 'setupWineEnvVars' })
        return Promise.resolve({ ...WINE_ENV })
      }
    }
    const deps = {
      runner: rig.deps.runner,
      managers: { library: { legendary: rig.manager } },
      commandRunner: rig.deps.commandRunner,
      launcher,
      paths: rig.deps.paths
    } as unknown as SaveSyncDeps

    // Legendary's side of each run: `installed.json` as it is when the run starts (after the discard), then the
    // file legendary leaves behind.
    const queue = (o.writes ?? []).map((write) => write(rig))
    const legendaryRuns: Json[] = []
    const realRun = rig.deps.commandRunner.callRunner
    rig.deps.commandRunner.callRunner = async (...args) => {
      const atRun = existsSync(installedPath)
        ? readFileSync(installedPath, 'utf8')
        : null
      const result = await realRun(...args)
      const written = queue.shift() ?? null
      if (written !== null) writeFileSync(installedPath, written)
      legendaryRuns.push({
        installedJsonAtRun: atRun,
        installedJsonWritten: written
      })
      return result
    }
    if (o.loseInstalledEntry) writeFileSync(installedPath, LOST_ENTRY)

    for (let time = 0; time < (o.times ?? 1); time += 1) {
      await rig.call('getDefaultSavePath()', () =>
        getDefaultSavePath(deps, APP, 'legendary', [])
      )
    }
    return {
      wineCalls,
      legendaryRuns,
      installedJsonAfter: readFileSync(installedPath, 'utf8')
    }
  }
})

const toggleCase = (
  branch: string,
  platform: OraclePlatform,
  arg: (rig: LibraryRig) => string,
  options: { script?: readonly FlowStep[]; manifestsExist?: boolean }
): FlowCase => ({
  id: `flows--togglegamessync--${branch}`,
  flow: 'toggleGamesSync',
  seed: 'game',
  platform,
  script: options.script ?? [],
  run: async (rig) => {
    const fsProbes: Json[] = []
    const restore =
      options.manifestsExist === undefined
        ? () => undefined
        : probeWindowsManifests(options.manifestsExist, fsProbes)
    try {
      await rig.call(
        label(rig, `toggleGamesSync(${JSON.stringify(arg(rig))})`),
        () => rig.manager.toggleGamesSync(arg(rig))
      )
    } finally {
      restore()
    }
    return options.manifestsExist === undefined ? {} : { fsProbes }
  }
})

const PREFIX = (rig: LibraryRig): string =>
  join(rig.profile.home, 'Prefixes', 'epic')

const EGL_OK = invented(
  'egl-sync-ok',
  EXIT_OK,
  [
    'stderr',
    '[cli] INFO: Trying to re-use existing login session...\n[cli] INFO: EGL sync has been updated.\n'
  ],
  ['stdout', 'sync done\n']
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
  },
  {
    id: 'flows--install--max-workers-and-no-https-settings',
    flow: 'install',
    seed: 'game',
    settings: { maxWorkers: 4, downloadNoHttps: true },
    script: [step('install', 'install-capture-title')],
    run: async (rig) => {
      await installCall(rig, installArgs(rig, 'Windows'))
    }
  },
  {
    id: 'flows--install--sdl-list-installs-the-tags',
    flow: 'install',
    seed: 'game',
    script: [step('install', 'install-capture-title')],
    run: async (rig) => {
      await sdl(rig, 'Windows', 'tag-a', 'tag-b')
    }
  },
  {
    id: 'flows--install--empty-sdl-list-skips-sdl',
    flow: 'install',
    seed: 'game',
    script: [step('install', 'install-capture-title')],
    run: async (rig) => {
      await sdl(rig, 'Windows')
    }
  },
  {
    id: 'flows--install--info-is-run-when-not-cached',
    flow: 'install',
    seed: 'game',
    installInfoCached: false,
    script: [
      step('info', 'info-json-installed'),
      step('install', 'install-capture-title')
    ],
    run: async (rig) => {
      await installCall(rig, installArgs(rig, 'Windows'))
    }
  },
  {
    id: 'flows--install--memory-error-retries-with-max-shared-memory',
    flow: 'install',
    seed: 'game',
    script: [
      // The committed transcript exits 1; the retry needs stderr to survive the run, which only an exit 0 keeps.
      step(
        'install',
        withExit('install-memory-error', 'install-memory-error-exit-0', EXIT_OK)
      ),
      step('install', 'install-capture-title')
    ],
    run: async (rig) => {
      await installCall(rig, installArgs(rig, 'Windows'))
      const installs = (rig.runner?.calls ?? []).filter(
        (call) => call.commandParts[0] === 'install'
      )
      expect(installs).toHaveLength(2)
      expect(installs[1]?.commandParts).toEqual(
        expect.arrayContaining(['--max-shared-memory', '5000'])
      )
    }
  },
  {
    id: 'flows--install--memory-error-on-a-non-zero-exit-never-retries',
    flow: 'install',
    seed: 'game',
    script: [step('install', 'install-memory-error')],
    run: async (rig) => {
      await installCall(rig, installArgs(rig, 'Windows'))
      expect(rig.runner?.calls).toHaveLength(1)
    }
  },
  {
    id: 'flows--install--abort-through-the-registry',
    flow: 'install',
    seed: 'game',
    script: [step('install', 'install-aborted', { fragment: 'line' })],
    run: async (rig) => {
      await rig.call(label(rig, 'install(abort mid-run)'), () =>
        abortWhileRunning(rig, APP, () =>
          game(rig).install(installArgs(rig, 'Windows') as never)
        )
      )
      return abortCalls(rig)
    }
  },
  {
    id: 'flows--install--signal-error-is-returned-and-not-logged',
    flow: 'install',
    seed: 'game',
    script: [step('install', 'install-aborted')],
    run: async (rig) => {
      await installCall(rig, installArgs(rig, 'Windows'))
    }
  },
  {
    id: 'flows--install--runner-error-is-logged',
    flow: 'install',
    seed: 'game',
    script: [step('install', 'install-unknown-app')],
    run: async (rig) => {
      await installCall(rig, installArgs(rig, 'Windows'))
    }
  },
  {
    id: 'flows--install--shortcuts-rejecting-is-only-warned',
    flow: 'install',
    seed: 'game',
    script: [step('install', 'install-capture-title')],
    rustChannels: SHORTCUT_ADD_REJECTS,
    run: async (rig) => {
      await installCall(rig, installArgs(rig, 'Windows'))
    }
  },
  {
    id: 'flows--install--third-party-app-that-is-neither-ea-nor-ubisoft',
    flow: 'install',
    seed: 'game-other-managed',
    run: async (rig) => {
      await installCall(rig, installArgs(rig, 'Windows'))
    }
  },
  {
    id: 'flows--install--mac-platform-post-steps-record-a-64-bit-verdict',
    flow: 'install',
    seed: 'game',
    platform: 'mac',
    script: [step('install', 'install-capture-title')],
    processRunner: [
      { command: 'lipo', result: { code: 0, stdout: 'x86_64 arm64\n' } }
    ],
    setup: macInstallSetup,
    run: async (rig) => {
      const written = legendaryWritesInstalledJson(rig)
      await installCall(rig, installArgs(rig, 'Mac'))
      return written
    }
  },
  {
    id: 'flows--install--mac-platform-post-steps-with-an-inconclusive-arch',
    flow: 'install',
    seed: 'game',
    platform: 'mac',
    script: [step('install', 'install-capture-title')],
    processRunner: [
      { command: 'lipo', result: { code: 1, stderr: 'lipo: not a Mach-O\n' } },
      { command: 'file', result: { code: 1, stderr: 'file: failed\n' } }
    ],
    setup: macInstallSetup,
    run: async (rig) => {
      const written = legendaryWritesInstalledJson(rig)
      await installCall(rig, installArgs(rig, 'Mac'))
      return written
    }
  },
  {
    id: 'flows--install--mac-platform-post-steps-without-an-install-path',
    flow: 'install',
    seed: 'game',
    platform: 'mac',
    script: [step('install', 'install-capture-title')],
    run: async (rig) => {
      await installCall(rig, installArgs(rig, 'Mac'))
    }
  },
  {
    id: 'flows--install--mac-title-on-a-non-mac-host-skips-the-post-steps',
    flow: 'install',
    seed: 'game',
    platform: 'windows',
    script: [step('install', 'install-capture-title')],
    run: async (rig) => {
      const written = legendaryWritesInstalledJson(rig)
      await installCall(rig, installArgs(rig, 'Mac'))
      return written
    }
  },

  // --- install: EA and Ubisoft managed titles -----------------------------------------------
  ...(
    [
      [
        'ea',
        'game-ea',
        EA_INSTALLER,
        ['EAX_LAUNCH_CLIENT=0', 'IGNORE_INSTALLED=1']
      ],
      ['ubisoft', 'game-ubisoft', UBISOFT_INSTALLER, ['/S']]
    ] as const
  ).flatMap(([kind, seed, installer, argv]): FlowCase[] => {
    const installerPresent: FlowCase['setup'] = (rig, put) =>
      put(rig, installerRel(rig, installer), INSTALLER_STAND_IN)
    const runInstaller = (code: number | null): readonly SpawnScriptStep[] => [
      {
        match: (command) => command.endsWith(installer),
        argv,
        result: { code }
      }
    ]
    const installAndRecord = async (rig: LibraryRig): Promise<Json> => {
      await installCall(rig, installArgs(rig, 'Windows'))
      return {
        installer: {
          path: rig.profile.normalise(
            join(rig.profile.toolsPath, 'redist', 'legendary', installer)
          ),
          existsAfter: existsSync(
            join(rig.profile.toolsPath, 'redist', 'legendary', installer)
          )
        }
      }
    }
    return [
      {
        id: `flows--install--${kind}-windows-runs-the-installer-and-adds-the-game`,
        flow: 'install',
        seed,
        platform: 'windows',
        spawn: runInstaller(0),
        setup: installerPresent,
        run: installAndRecord
      },
      {
        id: `flows--install--${kind}-windows-installer-code-3-is-an-abort`,
        flow: 'install',
        seed,
        platform: 'windows',
        spawn: runInstaller(3),
        setup: installerPresent,
        run: installAndRecord
      },
      {
        id: `flows--install--${kind}-windows-installer-failing-still-adds-the-game`,
        flow: 'install',
        seed,
        platform: 'windows',
        spawn: runInstaller(1),
        setup: installerPresent,
        run: installAndRecord
      },
      {
        id: `flows--install--${kind}-mac-runs-no-installer-and-adds-the-game`,
        flow: 'install',
        seed,
        platform: 'mac',
        setup: installerPresent,
        run: installAndRecord
      },
      {
        id: `flows--install--${kind}-installer-download-failing-is-an-error`,
        flow: 'install',
        seed,
        platform: 'windows',
        run: async (rig) => {
          const requests: Json[] = []
          const restore = failRequestsBeforeTheWire(requests)
          try {
            const recorded = await installAndRecord(rig)
            return { requests, ...recorded }
          } finally {
            restore()
          }
        }
      }
    ]
  }),
  {
    id: 'flows--install--ea-appends-to-the-existing-third-party-file',
    flow: 'install',
    seed: 'game-ea-with-another-installed',
    platform: 'mac',
    setup: (rig, put) =>
      put(rig, installerRel(rig, EA_INSTALLER), INSTALLER_STAND_IN),
    run: async (rig) => {
      await installCall(rig, installArgs(rig, 'Windows'))
    }
  },

  // --- update -------------------------------------------------------------------------------
  {
    id: 'flows--update--already-up-to-date',
    flow: 'update',
    seed: 'game-installed',
    script: [step('update', 'update-capture-title')],
    run: async (rig) => {
      await rig.call('update()', () => game(rig).update())
    }
  },
  {
    id: 'flows--update--progress-output',
    flow: 'update',
    seed: 'game-installed',
    script: [step('update', 'update-progress-synthetic')],
    run: async (rig) => {
      await rig.call('update()', () => game(rig).update())
    }
  },
  {
    id: 'flows--update--max-workers-and-no-https-settings',
    flow: 'update',
    seed: 'game-installed',
    settings: { maxWorkers: 8, downloadNoHttps: true },
    script: [step('update', 'update-capture-title')],
    run: async (rig) => {
      await rig.call('update()', () => game(rig).update())
    }
  },
  {
    id: 'flows--update--runner-error-is-logged',
    flow: 'update',
    seed: 'game-installed',
    script: [
      step(
        'update',
        withExit('update-capture-title', 'update-capture-title-exit-1', EXIT_1)
      )
    ],
    run: async (rig) => {
      await rig.call('update()', () => game(rig).update())
    }
  },
  {
    id: 'flows--update--signal-exit-is-an-error',
    flow: 'update',
    seed: 'game-installed',
    script: [
      step(
        'update',
        withExit(
          'update-capture-title',
          'update-capture-title-sigterm',
          EXIT_SIGTERM
        )
      )
    ],
    run: async (rig) => {
      await rig.call('update()', () => game(rig).update())
    }
  },
  {
    id: 'flows--update--abort-ends-as-done',
    flow: 'update',
    seed: 'game-installed',
    script: [step('update', 'update-progress-synthetic', { fragment: 'line' })],
    run: async (rig) => {
      await rig.call('update() aborted mid-run', () =>
        abortWhileRunning(rig, APP, () => game(rig).update())
      )
      return abortCalls(rig)
    }
  },

  // --- repair -------------------------------------------------------------------------------
  {
    id: 'flows--repair--capture-title',
    flow: 'repair',
    seed: 'game-installed',
    script: [step('repair', 'repair-capture-title')],
    run: async (rig) => {
      await rig.call('repair()', () => game(rig).repair())
    }
  },
  {
    id: 'flows--repair--max-workers-and-no-https-settings',
    flow: 'repair',
    seed: 'game-installed',
    settings: { maxWorkers: 2, downloadNoHttps: true },
    script: [step('repair', 'repair-capture-title')],
    run: async (rig) => {
      await rig.call('repair()', () => game(rig).repair())
    }
  },
  {
    id: 'flows--repair--runner-error-is-logged',
    flow: 'repair',
    seed: 'game-installed',
    script: [
      step(
        'repair',
        withExit('repair-capture-title', 'repair-capture-title-exit-1', EXIT_1)
      )
    ],
    run: async (rig) => {
      await rig.call('repair()', () => game(rig).repair())
    }
  },
  {
    id: 'flows--repair--abort-is-returned-as-is',
    flow: 'repair',
    seed: 'game-installed',
    script: [step('repair', 'repair-capture-title', { fragment: 'line' })],
    run: async (rig) => {
      await rig.call('repair() aborted mid-run', () =>
        abortWhileRunning(rig, APP, () => game(rig).repair())
      )
      return abortCalls(rig)
    }
  },

  // --- uninstall ----------------------------------------------------------------------------
  {
    id: 'flows--uninstall--capture-title',
    flow: 'uninstall',
    seed: 'game-installed',
    script: [step('uninstall', 'uninstall-capture-title')],
    run: async (rig) => {
      await rig.call('uninstall()', () => game(rig).uninstall())
    }
  },
  {
    id: 'flows--uninstall--runner-error-keeps-the-install',
    flow: 'uninstall',
    seed: 'game-installed',
    script: [
      step(
        'uninstall',
        withExit(
          'uninstall-capture-title',
          'uninstall-capture-title-exit-1',
          EXIT_1
        )
      )
    ],
    run: async (rig) => {
      await rig.call('uninstall()', () => game(rig).uninstall())
    }
  },
  {
    id: 'flows--uninstall--abort-keeps-the-install',
    flow: 'uninstall',
    seed: 'game-installed',
    script: [
      step('uninstall', 'uninstall-capture-title', { fragment: 'line' })
    ],
    run: async (rig) => {
      await rig.call('uninstall() aborted mid-run', () =>
        abortWhileRunning(rig, APP, () => game(rig).uninstall())
      )
      return abortCalls(rig)
    }
  },
  {
    // The title is in installed.json and has no metadata file, so `getGameInfo()` finds no entry and answers its
    // empty fallback: legendary removes the install, then `installState(app, false)` sets a property of `undefined`
    // and the call rejects before the refresh message (todo `legendary-uninstall-of-a-title-never-loaded-rejects-...`).
    id: 'flows--uninstall--title-never-loaded',
    flow: 'uninstall',
    seed: 'game-installed-no-metadata',
    script: [step('uninstall', 'uninstall-capture-title')],
    run: async (rig) => {
      await rig.call('uninstall()', () => game(rig).uninstall())
    }
  },
  {
    id: 'flows--uninstall--third-party-app-removes-its-entry',
    flow: 'uninstall',
    seed: 'game-ea-installed',
    run: async (rig) => {
      await rig.call('uninstall()', () => game(rig).uninstall())
    }
  },
  {
    id: 'flows--uninstall--third-party-app-not-listed-drops-the-last-entry',
    flow: 'uninstall',
    seed: 'game-ea-with-another-installed',
    run: async (rig) => {
      await rig.call('uninstall()', () => game(rig).uninstall())
    }
  },

  // --- import -------------------------------------------------------------------------------
  {
    id: 'flows--import--capture-title',
    flow: 'importGame',
    seed: 'game',
    script: [step('import', 'import-capture-title')],
    run: async (rig) => {
      await rig.call('importGame(<HOME>/Games/Imported, Windows)', () =>
        game(rig).importGame(
          join(rig.profile.home, 'Games', 'Imported'),
          'Windows'
        )
      )
    }
  },
  {
    id: 'flows--import--missing-folder-error-line-becomes-the-error',
    flow: 'importGame',
    seed: 'game',
    script: [step('import', 'import-missing-folder')],
    run: async (rig) => {
      await rig.call('importGame(<HOME>/Games/Missing, Windows)', () =>
        game(rig).importGame(
          join(rig.profile.home, 'Games', 'Missing'),
          'Windows'
        )
      )
    }
  },
  {
    id: 'flows--import--error-lines-are-joined-without-a-separator',
    flow: 'importGame',
    seed: 'game',
    script: [
      step(
        'import',
        invented('import-two-error-lines', EXIT_OK, [
          'stderr',
          '[Core] INFO: Trying to re-use existing login session...\n[cli] ERROR: first problem\n[cli] ERROR: second problem\n'
        ])
      )
    ],
    run: async (rig) => {
      await rig.call('importGame(<HOME>/Games/Broken, Windows)', () =>
        game(rig).importGame(
          join(rig.profile.home, 'Games', 'Broken'),
          'Windows'
        )
      )
    }
  },
  {
    id: 'flows--import--runner-error-exit',
    flow: 'importGame',
    seed: 'game',
    script: [
      step(
        'import',
        withExit(
          'import-missing-folder',
          'import-missing-folder-exit-1',
          EXIT_1
        )
      )
    ],
    run: async (rig) => {
      await rig.call('importGame(<HOME>/Games/Missing, Windows)', () =>
        game(rig).importGame(
          join(rig.profile.home, 'Games', 'Missing'),
          'Windows'
        )
      )
    }
  },

  // --- syncSaves ----------------------------------------------------------------------------
  {
    id: 'flows--syncsaves--no-path',
    flow: 'syncSaves',
    seed: 'game',
    run: async (rig) => {
      await rig.call('syncSaves("--skip-upload", "")', () =>
        game(rig).syncSaves('--skip-upload', '')
      )
    }
  },
  ...(
    [
      '--skip-upload',
      '--skip-download',
      '--force-upload',
      '--force-download',
      '--accept-path'
    ] as const
  ).map((arg) =>
    syncCase(
      `${arg.slice(2)}-collects-the-output`,
      arg,
      'sync-saves-accept-path'
    )
  ),
  syncCase(
    'an-arg-without-a-dash-is-dropped',
    'skip-upload',
    'sync-saves-accept-path'
  ),
  syncCase(
    'an-arg-can-name-the-save-path-option',
    '--save-path',
    'sync-saves-accept-path'
  ),
  syncCase(
    'an-arg-with-a-space-is-one-argument',
    '--skip-upload --skip-download',
    'sync-saves-accept-path'
  ),
  syncCase(
    'runner-error-still-returns-the-collected-output',
    '--skip-upload',
    withExit('sync-saves-accept-path', 'sync-saves-accept-path-exit-1', EXIT_1)
  ),
  {
    id: 'flows--syncsaves--a-relative-path-throws',
    flow: 'syncSaves',
    seed: 'game',
    run: async (rig) => {
      await rig.call('syncSaves("--skip-upload", "relative/saves")', () =>
        game(rig).syncSaves('--skip-upload', 'relative/saves')
      )
    }
  },

  // --- getDefaultSavePath (91.2-07) -----------------------------------------------------------
  defaultSavePathCase({
    branch: 'native-title-computes-the-path',
    seed: 'game-installed-mac',
    titlePlatform: 'Mac',
    script: [step('sync-saves', 'sync-saves-accept-path')],
    writes: [(rig) => installedAfterRun(COMPUTED_SAVE_PATH(rig), 'Mac')]
  }),
  defaultSavePathCase({
    branch: 'a-stored-path-is-discarded-first',
    seed: 'game-installed-mac-save-path',
    titlePlatform: 'Mac',
    script: [step('sync-saves', 'sync-saves-accept-path')],
    writes: [(rig) => installedAfterRun(COMPUTED_SAVE_PATH(rig), 'Mac')]
  }),
  defaultSavePathCase({
    branch: 'a-windows-title-runs-in-its-prefix',
    seed: 'game-installed',
    titlePlatform: 'Windows',
    script: [step('sync-saves', 'sync-saves-accept-path')],
    writes: [(rig) => installedAfterRun(COMPUTED_SAVE_PATH(rig), 'Windows')]
  }),
  defaultSavePathCase({
    branch: 'a-failing-run-answers-the-stored-state',
    seed: 'game-installed-mac-save-path',
    titlePlatform: 'Mac',
    script: [],
    loseInstalledEntry: true
  }),
  defaultSavePathCase({
    branch: 'a-failing-sync-run-answers-an-empty-path',
    seed: 'game-installed-mac',
    titlePlatform: 'Mac',
    script: [
      step(
        'sync-saves',
        withExit(
          'sync-saves-accept-path',
          'sync-saves-accept-path-exit-1',
          EXIT_1
        )
      )
    ]
  }),
  defaultSavePathCase({
    branch: 'run-twice-answers-the-same-path',
    seed: 'game-installed-mac-save-path',
    titlePlatform: 'Mac',
    times: 2,
    script: [
      step('sync-saves', 'sync-saves-accept-path'),
      step('sync-saves', 'sync-saves-accept-path')
    ],
    writes: [
      (rig) => installedAfterRun(COMPUTED_SAVE_PATH(rig), 'Mac'),
      (rig) => installedAfterRun(COMPUTED_SAVE_PATH(rig), 'Mac')
    ]
  }),

  // --- forceUninstall -----------------------------------------------------------------------
  {
    id: 'flows--forceuninstall--keeps-the-files-and-refreshes-the-library',
    flow: 'forceUninstall',
    seed: 'game-installed',
    script: [step('uninstall', 'uninstall-keep-files')],
    run: async (rig) => {
      await rig.call('forceUninstall()', () => game(rig).forceUninstall())
    }
  },
  {
    id: 'flows--forceuninstall--a-failing-run-is-logged-and-sends-no-refresh',
    flow: 'forceUninstall',
    seed: 'game-installed',
    script: [step('uninstall', 'uninstall-keep-files')],
    run: async (rig) => {
      failAfterRun(rig, 'legendary could not be waited on')
      await rig.call('forceUninstall()', () => game(rig).forceUninstall())
    }
  },

  // --- toggleGamesSync ----------------------------------------------------------------------
  toggleCase('unlink', 'mac', () => 'unlink', {
    script: [step('egl-sync', EGL_OK)]
  }),
  toggleCase('enable-with-a-valid-prefix', 'mac', PREFIX, {
    script: [step('egl-sync', EGL_OK)]
  }),
  toggleCase(
    'enable-with-an-invalid-prefix',
    'mac',
    () => 'relative/prefix',
    {}
  ),
  toggleCase('runner-error', 'mac', PREFIX, {
    script: [step('egl-sync', 'egl-sync-error')]
  }),
  toggleCase('stderr-with-ERROR-is-an-error', 'mac', PREFIX, {
    script: [
      step(
        'egl-sync',
        invented('egl-sync-stderr-upper', EXIT_OK, [
          'stderr',
          '[cli] ERROR: could not read the manifests\n'
        ])
      )
    ]
  }),
  toggleCase('stderr-with-lowercase-error-is-an-error', 'mac', PREFIX, {
    script: [
      step(
        'egl-sync',
        invented('egl-sync-stderr-lower', EXIT_OK, [
          'stderr',
          'an error was printed by a helper\n'
        ])
      )
    ]
  }),
  toggleCase('success-text-is-stdout-dash-stderr', 'mac', PREFIX, {
    script: [step('egl-sync', EGL_OK)]
  }),
  toggleCase(
    'windows-enable-creates-the-manifests-folder',
    'windows',
    () => 'windows',
    {
      script: [step('egl-sync', EGL_OK)],
      manifestsExist: false
    }
  ),
  toggleCase(
    'windows-enable-with-the-manifests-folder-present',
    'windows',
    () => 'windows',
    {
      script: [step('egl-sync', EGL_OK)],
      manifestsExist: true
    }
  ),
  toggleCase(
    'windows-unlink-still-creates-the-manifests-folder',
    'windows',
    () => 'unlink',
    {
      script: [step('egl-sync', EGL_OK)],
      manifestsExist: false
    }
  )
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
    'invocation, every `processCalls` entry, the `pushGameToLibrary` frontend message, the two log lines they write (`macArch: <app> native build is 64-bit` and the `Could not add shortcuts for <app>` warning), and the library `state` and store ' +
    'writes the post-steps cause. Everything the runner did (argv, env, abort id, log writers, progress messages, bus emits, ' +
    'the third-party file) is compared. 91.1 removes this key when the state moves to Rust.',
  'import-post-steps-run-in-ts':
    'The TS `importGame` adds the desktop shortcuts right after the run (a fire-and-forget `addShortcuts`, the ' +
    '`shortcuts_add` rust channel), whether the import worked or not. It acts on the TS-owned shortcut service and ' +
    "loads the game's info into the library state (`getGameInfo`), so the Rust `legendary_import` op of 91-15 does " +
    'not run it in 91 and the TS caller keeps running it. Its replay therefore drops the `shortcuts_add` rust ' +
    "invocation and, because the caller's `addShortcuts` is what loaded the game's info into the library state the " +
    'golden records, loads that info itself after the call before comparing the state. Everything the runner did ' +
    '(argv, env, abort id, log writers, the result with its joined `ERROR:` lines, the log lines) is compared. 91.1 ' +
    'removes this key when the shortcuts host seam is wired.',
  'legendary-bus-events-are-sidecar-frames':
    "The TS `sendProgressUpdate` sent the renderer's `progressUpdate` message and emitted `progressUpdate-<app>` on the " +
    'backend event bus, which only the install stall watchdog listens to; the Rust ops send the same payload to the sidecar ' +
    "as a `legendaryProgress` frame (D-14) for the TS side to turn back into that bus event until phase 93 (the frame's " +
    'schema and listener are 91-19 and 91-20), so each recorded `progressUpdate-<app>` bus entry is compared with one ' +
    'frame, in order. `sendGameStatusUpdate` also emitted `gameStatusUpdate` on the bus, which no code listens to outside ' +
    'one test (`engineWineResolvers.test.ts`), so the Rust update sends the renderer message only and the replay does not ' +
    'compare the bus `gameStatusUpdate` entries.',
  'legendary-default-save-path-logs-no-path':
    "The TS `getDefaultLegendarySavePath` logged the save path it handled and the JS error it caught: `Legendary has a save path stored, discarding it: <the stored path>` (debug), `Failed to discard save path: <the caught TypeError>` (error, when `installed.json` no longer holds the title) and `Computed save path: <the new path>` (info). A save path is the user's own folder, and a `gamelib.log` line names no path and no JS error object (Prohibition 1), so the Rust `legendary_default_save_path` op logs the three lines without their tails: `Legendary has a save path stored, discarding it`, `Failed to discard save path` and `Computed save path`, at the same levels and in the same places. Every other line, the runner call (argv, env, abort id `<app>-savePath`, message prefix `Getting default save path`), the answer, the library state and the `installed.json` bytes the discard writes (`JSON.stringify(data, undefined, '  ')`, no trailing newline) are compared as recorded. The cases that reach the three lines are `a-stored-path-is-discarded-first`, `native-title-computes-the-path`, `a-windows-title-runs-in-its-prefix`, `a-failing-run-answers-the-stored-state` and `run-twice-answers-the-same-path`; the replay maps each recorded line to the fixed one.",
  'legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure':
    "The TS `toggleGamesSync` answered `Error` whenever stderr held `ERROR` or `error` anywhere, so a sync that worked was a failure when a line merely mentioned the word, and it created the Windows Epic Games Launcher manifests folder before every call, `unlink` included. The Rust `legendary_egl_sync` op treats only an error-level record of legendary's (`[cli] ERROR: ...`, a bracketed logger name then `ERROR:`) as a failure, and makes the manifests folder only for the enable action. Two recorded cases therefore replay differently, and nothing else changes: `flows--togglegamessync--stderr-with-lowercase-error-is-an-error` (stderr `an error was printed by a helper`, exit 0) replays as a sync that worked, answering ` - an error was printed by a helper` (an empty stdout, the dash, the stderr line) with only its stdout line logged (the golden's error line is not logged); `flows--togglegamessync--windows-unlink-still-creates-the-manifests-folder` replays with no `mkdirSync`, the folder still absent afterwards. `stderr-with-ERROR-is-an-error` (`[cli] ERROR: ...`) and `runner-error` still answer `Error`, and the Windows enable cases still create the folder when it is absent. Todo: legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure (91.1-21).",
  'legendary-error-fixed-text':
    "Where the TS built an answer or a log line from a JS error object, the Rust ops name the failure's fixed category " +
    'instead (Prohibition 1). The EA and Ubisoft installer download is the one such case in the install and update flows: ' +
    "the TS result was `{ status: 'error', error: 'Error: Failed to get headers' }` (the Error `downloadFile` threw, as " +
    'text) and the downloader logged `Downloader: Failed to get headers for <url>. \\nError: <the JS error>` under the ' +
    "DownloadManager prefix, a line that names the URL. The Rust op answers `{ status: 'error', error: '<category>' }` and " +
    'logs `Downloader: failed to download the installer (<category>)` under the same prefix, where `<category>` is the ' +
    "engine `FetchError` text (`failed-to-get-headers` here). The replay maps the golden's text to those two.",
  'legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error':
    'The TS `forceUninstall` wrapped `runRunnerCommand` in a `catch` that logged ' +
    '`Error reading <config>/installed.json, could not complete operation: <the JS error>` for any rejection, never read ' +
    "the run's result, and sent the library refresh after a run that exited non-zero. The oracle reaches the `catch` by " +
    'rejecting the runner after the run ended (`legendary could not be waited on`). The Rust runner never rejects after a ' +
    'run: a run that ran answers its result. Rust reads that result: a run that failed is logged as `Failed to remove ' +
    "<app> from installed.json: <the run's error>` and sends no refresh, an aborted run sends none either, and only a run " +
    'that worked refreshes the library. The replay runs that one case as a run that exited 1 and expects `Failed to remove ' +
    "<app> from installed.json: Process exited with code 1` in place of the golden's line (the golden's runner call, no " +
    'refresh and state are compared as recorded). A run that could not start (the binary cannot be resolved, the ' +
    'arguments cannot be built) keeps its own line, `Error reading installed.json, could not complete operation: <the ' +
    "start failure's fixed text>` (the file's name, never its path, and never a JS error, Prohibition 1); a Rust test " +
    'pins it.',
  'legendary-sync-saves-arg-can-name-any-legendary-flag':
    "The TS `syncSaves(arg, path)` put `arg` in the command object as a key set to `true`, so the renderer's " +
    '64-character string became any legendary option placed right after the app name: `--save-path` replaced the path ' +
    "option's place, a word with a space was one argument legendary would not recognise, and a word with no dash was " +
    "dropped so the sync ran with no direction. The Rust `legendary_sync_saves` op accepts only legendary's five sync " +
    'options (`--skip-upload`, `--skip-download`, `--force-upload`, `--force-download`, `--accept-path`) and answers its ' +
    "fixed `<op>:bad-args` for anything else before anything runs; the renderer channel's schema is the closed set of the " +
    'four directions the renderer sends. The three recorded cases that sent a word outside the set ' +
    '(`an-arg-can-name-the-save-path-option`, `an-arg-with-a-space-is-one-argument`, `an-arg-without-a-dash-is-dropped`) ' +
    "replay as that refusal: the golden's runner call is not compared (nothing ran) and neither is its answer; its " +
    'frontend messages and logs are, as recorded (both empty), and its state is compared with the state before the call, ' +
    "because the TS loaded the game's entry into the library while it ran and a refused sync loads nothing.",
  'legendary-uninstall-of-a-title-never-loaded-rejects-after-legendary-removed-it':
    'The TS `uninstall` ran `legendary uninstall <app> -y` and then called `installState(app, false)`, which ' +
    'sets properties of the library entry; for a title the library never loaded (here an installed title with ' +
    'no metadata file, so `getGameInfo()` found no entry and logged its two lines) that entry is `undefined`, ' +
    'the assignment threw `TypeError: Cannot set properties of undefined (setting `is_installed`)`, and ' +
    '`uninstall` rejected after legendary had already removed the install and before it sent ' +
    '`refreshLibrary`. The Rust `legendary_uninstall` op treats a title with no loaded entry as already not ' +
    'installed: it drops the title from the installed set (through the mirror-committing write, so the mirror ' +
    'feed hears of it) and carries on to the refresh, and answers the run own result. ' +
    '`flows--uninstall--title-never-loaded` (recorded from the TS by 91.1-18) therefore replays as a resolved ' +
    'call whose result and `refreshLibrary` message are the ones of `flows--uninstall--capture-title` (the ' +
    'same run), whose state is the recorded one with the installed set emptied, and whose runner call and log ' +
    'lines are compared as recorded. Todo: ' +
    'legendary-uninstall-of-a-title-never-loaded-rejects-after-legendary-removed-it (91.1-18).',
  'legendary-thrown-validation-is-bad-args':
    "Where the TS threw a zod validation error (`Path.parse` of a `syncSaves` path that is not absolute; the golden's " +
    '`threw` is the issue list as JSON) the Rust op answers its fixed `<op>:bad-args` before anything runs, and the ' +
    "replay compares that text with the golden's refusal. The same text answers every argument the op bounds beyond " +
    'the TS schema: an app name or `arg` that legendary would read as an option, a path that is not absolute, a text ' +
    "over 4096 characters or with a NUL, and an `arg` that would replace the command's own `subcommand` or `appName` " +
    'key (the TS built a command legendary was never given).',
  'third-party-add-duplicates-and-overwrites-a-corrupt-list':
    'The TS `addInstalledGame` read the list (starting an empty one when the file was absent or could not be ' +
    'parsed, and logging the warning), pushed `[appName, platform]` and wrote it, so adding an entry the list ' +
    'already held recorded it again, and an add to a list that could not be read overwrote everything it held ' +
    'with a list of one. The Rust `third_party::add_installed_game` adds an entry only when that exact ' +
    '`[appName, platform]` is not listed (nothing is written otherwise: the file stays as it was), and moves ' +
    'a list that cannot be read aside to `third-party-installed.json.corrupt` (replacing an earlier one) ' +
    'before it starts the new list, logging the same warning; when the move fails it logs an error and writes ' +
    'nothing. `library--thirdparty--add-twice-duplicates-the-entry` therefore replays with the file expected ' +
    'as the seed had it, and `library--thirdparty--add-to-a-corrupt-file-overwrites-it` with the list of one ' +
    'the TS recorded plus `third-party-installed.json.corrupt` holding the unreadable bytes the seed had; ' +
    'everything else in each case is compared as recorded. Todo: ' +
    'legendary-third-party-add-duplicates-and-overwrites-a-corrupt-list (91.1-18).',
  'third-party-remove-of-an-absent-app-drops-the-last-entry':
    'The TS `removeInstalledGame` looked the app up with `findIndex` and spliced at the result, so an app ' +
    'that was not in `third-party-installed.json` (index -1) removed the LAST entry instead, and a file that ' +
    'could not be read, or was absent, was overwritten with `[]`. The Rust ' +
    '`third_party::remove_installed_game` removes an entry only when it finds one and writes only then: an ' +
    'app the list does not hold leaves the file byte for byte as it was, and an unreadable or absent file is ' +
    'logged (the warning is as recorded) and not written. The `golden/flows` case ' +
    '`flows--uninstall--third-party-app-not-listed-drops-the-last-entry` and the `golden/library` cases ' +
    '`library--thirdparty--remove-an-absent-app-drops-the-last-entry`, ' +
    '`library--thirdparty--remove-from-a-corrupt-file-empties-it` and ' +
    '`library--thirdparty--remove-from-an-absent-file-writes-an-empty-list` therefore replay with the file ' +
    'expected as the seed had it (an absent file stays absent); everything else in each case is compared as ' +
    'recorded. Todo: legendary-third-party-remove-of-an-absent-app-drops-the-last-entry (91.1-18).',
  'third-party-write-is-not-atomic':
    'The TS `thirdParty.ts` wrote the list with `writeFile`, which truncates the file and then writes it, so ' +
    'a crash or power loss between the two left an empty list that the next read logged as corrupt and the ' +
    'next add started over from. The Rust `third_party::write_list` writes the bytes to a temp file beside ' +
    'the list (the store crate atomic writer, `gamelib_store::atomic::write_atomic`, mode 0600, synced) and ' +
    'renames it over the list, so a reader sees the old list or the new one; it does not create the config ' +
    'directory (a missing one is logged as unwritable, as the TS `writeFile` failed in it). No recorded case ' +
    'observes an interrupted write, so every `golden/library` and `golden/flows` case replays as recorded; ' +
    '`tests/third_party.rs` pins the rename (the file is replaced, no temp file stays), a failed write ' +
    'leaving the old list whole and the missing directory. Todo: legendary-third-party-write-is-not-atomic ' +
    '(91.1-18).',
  'uninstall-post-steps-run-in-ts':
    'The TS `uninstall` removes the desktop and Start menu shortcuts and the Steam non-Steam entry ' +
    '(`removeShortcutsUtil` and `removeNonSteamGame`, the `shortcuts_remove` and `shortcuts_steam_remove` rust ' +
    'channels) after it marks the title not installed and before it tells the renderer to refresh. They act on ' +
    'TS-owned state, so the Rust `legendary_uninstall` op of 91-15 does not run them in 91 and the TS caller keeps ' +
    'running them. Its replay therefore drops the two rust invocations. Everything the runner did (argv, env, abort ' +
    'id, message prefix, the result), the install state, the log lines and the `refreshLibrary` message is compared. ' +
    '91.1 removes this key when the shortcuts host seam is wired.'
}

/**
 * The cases whose flow the TypeScript no longer runs after the cut-over (91-20, D-13): the install and update ones, whose
 * goldens the Rust replay holds the Rust ops to. Their recording is skipped here; the goldens stay.
 */
const RETIRED_FLOWS: readonly string[] = ['install', 'update']
/**
 * The default save path cases (91.2-07), retired by 91.2-09: `save_sync.ts`'s legendary arm is now the `legendaryDefaultSavePath`
 * shim, one rustInvoke call, so driving it records nothing of the TS logic the six goldens hold. Their recording is skipped; the six
 * goldens, the manifest entries and the seeds stay, and `golden_flows_other.rs` replays them against the Rust op.
 */
const RETIRED_SAVE_PATH_FLOW = 'defaultSavePath'
const isRetiredInstallOrUpdate = (c: FlowCase): boolean =>
  RETIRED_FLOWS.includes(c.flow)
const isRetired = (c: FlowCase): boolean =>
  isRetiredInstallOrUpdate(c) || c.flow === RETIRED_SAVE_PATH_FLOW
const RETIRED_AFTER_CUTOVER: readonly string[] = CASES.filter(
  isRetiredInstallOrUpdate
).map((c) => c.id)
const RETIRED_SAVE_PATH_CASES: readonly string[] = CASES.filter(
  (c) => c.flow === RETIRED_SAVE_PATH_FLOW
).map((c) => c.id)

const RUST_REPLAY = join(
  __dirname,
  ...Array<string>(6).fill('..'),
  'src-tauri',
  'crates',
  'gamelib-legendary',
  'tests',
  'golden_flows_install.rs'
)

const RUST_REPLAY_OTHER = join(
  __dirname,
  ...Array<string>(6).fill('..'),
  'src-tauri',
  'crates',
  'gamelib-legendary',
  'tests',
  'golden_flows_other.rs'
)
const SAVE_SYNC_TS = join(
  __dirname,
  ...Array<string>(4).fill('..'),
  'save_sync.ts'
)

const runCase = async (c: FlowCase): Promise<void> => {
  const seedDir = writeOrCheckSeed(SLICE, c.seed, SEEDS[c.seed] ?? {})
  const setupFiles: Record<string, string> = {}
  const put: Put = (rig, rel, text) => {
    const target = join(rig.profile.home, ...rel.split('/'))
    mkdirSync(dirname(target), { recursive: true })
    writeFileSync(target, text)
    setupFiles[rig.profile.normalise(target)] = rig.profile.normalise(text)
  }
  const platform = c.platform ?? 'mac'
  const cached =
    c.installInfoCached ?? (c.flow === 'install' || c.flow === 'update')
  await withLibraryRig(
    {
      seedDir,
      epicOffline: false,
      bus: true,
      script: c.script ?? [],
      settings: c.settings,
      spawn: c.spawn ?? [],
      processRunner: c.processRunner ?? [],
      rustChannels: { ...SHORTCUT_CHANNELS, ...c.rustChannels },
      setup: (rig) => {
        if (cached) {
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
          installInfoCached: cached,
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
          ),
          ...(c.inputExtra ?? {})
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
  it.each(CASES.filter((c) => !isRetired(c)).map((c) => [c.id, c] as const))(
    '%s',
    async (_id, c) => {
      await runCase(c)
    }
  )

  it('the install and update cases are retired from compare mode: each golden stays and the Rust replay names them', () => {
    // Anti-vacuity: the retired list is the install and update cases and is not empty.
    expect(RETIRED_AFTER_CUTOVER.length).toBeGreaterThan(0)
    expect(
      RETIRED_AFTER_CUTOVER.every(
        (id) =>
          id.startsWith('flows--install--') || id.startsWith('flows--update--')
      )
    ).toBe(true)
    expect(
      CASES.filter((c) => !isRetired(c)).every(
        (c) =>
          !c.id.startsWith('flows--install--') &&
          !c.id.startsWith('flows--update--')
      )
    ).toBe(true)
    for (const id of RETIRED_AFTER_CUTOVER) {
      expect({
        id,
        golden: existsSync(join(GOLDEN_DIR, `${id}.json`))
      }).toEqual({ id, golden: true })
    }
    // The Rust replay holds the Rust ops to them: it names the slice, both case prefixes and as many replayed cases.
    const replay = readFileSync(RUST_REPLAY, 'utf8')
    expect(replay).toContain('const SLICE: &str = "flows";')
    expect(replay).toContain('"flows--install--"')
    expect(replay).toContain('"flows--update--"')
    const replayed = /const REPLAYED_FLOOR: usize = (\d+);/.exec(replay)
    expect(Number(replayed?.[1])).toBe(RETIRED_AFTER_CUTOVER.length)
  })

  it('the default save path cases are retired from compare mode: each golden stays and the Rust replay names them (91.2-09)', () => {
    // Anti-vacuity: the six cases exist, and none of them runs in this suite.
    expect(RETIRED_SAVE_PATH_CASES).toHaveLength(6)
    expect(
      RETIRED_SAVE_PATH_CASES.every((id) =>
        id.startsWith('flows--defaultsavepath--')
      )
    ).toBe(true)
    expect(
      CASES.filter((c) => !isRetired(c)).some((c) =>
        c.id.startsWith('flows--defaultsavepath--')
      )
    ).toBe(false)
    for (const id of RETIRED_SAVE_PATH_CASES) {
      expect({
        id,
        golden: existsSync(join(GOLDEN_DIR, `${id}.json`))
      }).toEqual({ id, golden: true })
    }
    // The Rust replay holds the Rust op to them: it names the slice and the case prefix, and its replay floor covers them.
    const replay = readFileSync(RUST_REPLAY_OTHER, 'utf8')
    expect(replay).toContain('const SLICE: &str = "flows";')
    expect(replay).toContain('flows--defaultsavepath--')
    // `save_sync.ts`'s legendary arm is the shim, so the TS no longer runs the flow these goldens recorded.
    expect(readFileSync(SAVE_SYNC_TS, 'utf8')).toContain(
      'legendaryDefaultSavePath'
    )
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
