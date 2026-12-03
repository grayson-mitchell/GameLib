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
const EOS_FLOOR = 53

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

const INSTALLED = json({
  version: '1.2.3',
  install_path: '/Opt/Oracle/eos_overlay'
})
const VERSION_FILE = json({ data: { buildVersion: '3.4.5-oracle' } })

const SEEDS: Record<string, Seed> = {
  /** Installed, but not in the default location (legendary's `overlay_install.json`). */
  'installed-elsewhere': { 'overlay_install.json': INSTALLED },
  /** Installed, with the latest-version file legendary keeps (`overlay_version.json`). */
  'installed-with-version': {
    'overlay_install.json': INSTALLED,
    'overlay_version.json': VERSION_FILE
  },
  /** Only the latest-version file: the overlay is not installed. */
  'version-only': { 'overlay_version.json': VERSION_FILE }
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

// --- Helpers a case uses -------------------------------------------------------------------------

const REG_FILE = 'WINE REGISTRY Version 2\n;; a stand-in user.reg\n'

/** The prefix folder of a Linux case (a folder of the fake profile). */
const prefixOf = (rig: LibraryRig, name: string): string =>
  join(rig.profile.home, 'prefixes', name)

const wineSettings = (rig: LibraryRig): Partial<GameSettings> => ({
  winePrefix: prefixOf(rig, 'oracle'),
  wineVersion: {
    type: 'wine',
    name: 'Wine-Oracle',
    bin: '/opt/oracle/wine/bin/wine'
  }
})
const protonSettings = (rig: LibraryRig): Partial<GameSettings> => ({
  winePrefix: prefixOf(rig, 'proton'),
  wineVersion: {
    type: 'proton',
    name: 'Proton-Oracle',
    bin: '/opt/oracle/proton/proton'
  }
})

/** A folder that is a valid Wine prefix (it holds `user.reg`). */
const validWinePrefix: EosCase['setup'] = (rig, put) =>
  put(rig, join(prefixOf(rig, 'oracle'), 'user.reg'), REG_FILE)
/** A Proton prefix keeps the Wine prefix under `pfx`. */
const validProtonPrefix: EosCase['setup'] = (rig, put) =>
  put(rig, join(prefixOf(rig, 'proton'), 'pfx', 'user.reg'), REG_FILE)
/** A folder that exists but holds no `user.reg`. */
const invalidWinePrefix: EosCase['setup'] = (rig, put) =>
  put(rig, join(prefixOf(rig, 'oracle'), 'system.reg'), REG_FILE)

/** What a stand-in legendary leaves on disk once a run ends; recorded as `legendaryWrites`. */
function writesAfterRun(rig: LibraryRig, name: string, text: string): Json {
  const real = rig.deps.commandRunner.callRunner
  const target = configFile(rig, name)
  rig.deps.commandRunner.callRunner = async (...args) => {
    const result = await real(...args)
    mkdirSync(dirname(target), { recursive: true })
    writeFileSync(target, text)
    return result
  }
  return { legendaryWrites: { [`<CONFIG>/${name}`]: text } }
}

// --- Scripts --------------------------------------------------------------------------------------

const statusStep = eosStep(
  'status: the update-info run (the status-json capture answers; its text is not read)',
  (parts) => parts[0] === 'status',
  'status-json'
)
const infoStep = (
  transcript: string | Transcript,
  extra: Partial<RunnerScriptStep> = {}
): EosStep =>
  eosStep(
    'eos-overlay info [--prefix <p>]: the enabled probe, aborted from its observer on `Overlay enabled`',
    eosCall('info'),
    transcript,
    extra
  )
const enableStep = eosStep(
  'eos-overlay enable [--prefix <p>]',
  eosCall('enable'),
  'eos-enable'
)
const disableStep = eosStep(
  'eos-overlay disable [--prefix <p>]',
  eosCall('disable'),
  'eos-disable'
)
const removeStep = eosStep(
  'eos-overlay remove -y',
  eosCall('remove', true),
  'eos-remove'
)

const err = (text: string): ['stderr', string] => [
  'stderr',
  `[cli] INFO: ${text}\n`
]

/** The `eos-overlay info` output of a Windows registry-backed overlay: extra registry-path lines (Pitfall 13, synthetic). */
const windowsInfo = (answer: 'Yes' | 'No', otherYes = false): Transcript =>
  invented(
    `eos-info-windows-registry-${answer.toLowerCase()}${otherYes ? '-other-yes' : ''}`,
    EXIT_OK,
    err('Overlay information:'),
    err('Installed version: <VERSION>'),
    err('Installed path: C:\\Games\\Oracle\\eos_overlay'),
    err(
      'Enabled Overlay path: C:\\Games\\Oracle\\eos_overlay\\EOSOverlayRenderer-Win64-Shipping.exe'
    ),
    err(
      `Registry key HKLM\\SOFTWARE\\Epic Games\\EOS present: ${otherYes ? 'Yes' : 'No'}`
    ),
    err(`Overlay enabled: ${answer}`)
  )

/** The `eos-overlay info` output on Linux: Vulkan-layer lines before the enabled line (Pitfall 13, synthetic). */
const linuxInfo = (answer: 'Yes' | 'No'): Transcript =>
  invented(
    `eos-info-linux-vulkan-${answer.toLowerCase()}`,
    EXIT_OK,
    err('Overlay information:'),
    err('Installed path: <HOME>/eos_overlay'),
    err('Vulkan overlay layer (64-bit) registered: Yes'),
    err('Vulkan overlay layer (32-bit) registered: Yes'),
    err(`Overlay enabled: ${answer}`)
  )

const installedElsewhere = { seed: 'installed-elsewhere' }

// --- The cases ------------------------------------------------------------------------------------

const call =
  (label: string, fn: (rig: LibraryRig) => unknown): EosCase['run'] =>
  async (rig) => {
    await rig.call(label, () => fn(rig))
    return abortCalls(rig)
  }

const getStatus = (rig: LibraryRig) => eos.getStatus(rig.deps)
const getLatestVersion = (rig: LibraryRig) =>
  eos.getLatestVersion(overlayDeps(rig))
const updateInfo = (rig: LibraryRig) => eos.updateInfo(overlayDeps(rig))
const enable = (rig: LibraryRig) => eos.enable(overlayDeps(rig), APP)
const disable = (rig: LibraryRig) => eos.disable(overlayDeps(rig), APP)
const isEnabled = (rig: LibraryRig) => eos.isEnabled(overlayDeps(rig), APP)

/** Runs `install`, and answers what the overlay's game entry was given. */
const installRun: EosCase['run'] = async (rig) => {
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

const REMOVE_REFUSED_NOTE =
  'T-91-24: the destructive remove is gated on `confirmed === true` (the literal); anything else is refused with a ' +
  'warning and no runner call, whatever it would be in a truthiness test.'

/** A `remove` case that is refused. */
const refusedRemove = (
  id: string,
  label: string,
  confirmed: unknown
): EosCase => ({
  id,
  op: 'remove',
  platform: 'mac',
  ...installedElsewhere,
  notes: [REMOVE_REFUSED_NOTE],
  run: call(label, (rig) => eos.remove(overlayDeps(rig), confirmed as boolean))
})

const CASES: EosCase[] = [
  // --- getStatus ---
  {
    id: 'eos--getStatus--macos-not-installed',
    op: 'getStatus',
    platform: 'mac',
    run: call('getStatus()', getStatus)
  },
  {
    id: 'eos--getStatus--macos-installed-default-path',
    op: 'getStatus',
    platform: 'mac',
    setup: installedAtDefault,
    notes: [
      'The overlay is installed in `<tools>/eos_overlay`, which depends on the profile: the version file is written ' +
        'by the case (`input.setupFiles`), and no warning is logged.'
    ],
    run: call('getStatus()', getStatus)
  },
  {
    id: 'eos--getStatus--macos-installed-elsewhere-warns',
    op: 'getStatus',
    platform: 'mac',
    ...installedElsewhere,
    run: call('getStatus()', getStatus)
  },
  {
    id: 'eos--getStatus--windows-installed-default-path',
    op: 'getStatus',
    platform: 'windows',
    setup: installedAtDefault,
    run: call('getStatus()', getStatus)
  },
  {
    id: 'eos--getStatus--linux-not-installed',
    op: 'getStatus',
    platform: 'linux',
    run: call('getStatus()', getStatus)
  },

  // --- getLatestVersion ---
  {
    id: 'eos--getLatestVersion--macos-no-version-file-not-installed',
    op: 'getLatestVersion',
    platform: 'mac',
    notes: [
      "The version file is not created when the overlay isn't installed: the answer is empty with no runner call."
    ],
    run: call('getLatestVersion()', getLatestVersion)
  },
  {
    id: 'eos--getLatestVersion--macos-version-file-present-not-installed',
    op: 'getLatestVersion',
    platform: 'mac',
    seed: 'version-only',
    run: call('getLatestVersion()', getLatestVersion)
  },
  {
    id: 'eos--getLatestVersion--macos-installed-with-version-file',
    op: 'getLatestVersion',
    platform: 'mac',
    seed: 'installed-with-version',
    run: call('getLatestVersion()', getLatestVersion)
  },
  {
    id: 'eos--getLatestVersion--macos-installed-update-info-writes-the-file',
    op: 'getLatestVersion',
    platform: 'mac',
    ...installedElsewhere,
    script: [statusStep],
    notes: [
      'A stand-in legendary writes `overlay_version.json` when its `status` run ends (`legendaryWrites`): the real ' +
        'legendary does so for a signed-in account.'
    ],
    run: async (rig) => {
      const written = writesAfterRun(rig, 'overlay_version.json', VERSION_FILE)
      await rig.call('getLatestVersion()', () => getLatestVersion(rig))
      return { ...abortCalls(rig), ...written }
    }
  },
  {
    id: 'eos--getLatestVersion--macos-installed-file-still-missing-logs-an-error',
    op: 'getLatestVersion',
    platform: 'mac',
    ...installedElsewhere,
    script: [statusStep],
    run: call('getLatestVersion()', getLatestVersion)
  },
  {
    id: 'eos--getLatestVersion--windows-installed-with-version-file',
    op: 'getLatestVersion',
    platform: 'windows',
    seed: 'installed-with-version',
    run: call('getLatestVersion()', getLatestVersion)
  },

  // --- updateInfo ---
  {
    id: 'eos--updateInfo--macos-not-installed-skips-the-run',
    op: 'updateInfo',
    platform: 'mac',
    run: call('updateInfo()', updateInfo)
  },
  {
    id: 'eos--updateInfo--macos-installed-runs-status',
    op: 'updateInfo',
    platform: 'mac',
    ...installedElsewhere,
    script: [statusStep],
    run: call('updateInfo()', updateInfo)
  },
  {
    id: 'eos--updateInfo--windows-installed-runs-status',
    op: 'updateInfo',
    platform: 'windows',
    ...installedElsewhere,
    script: [statusStep],
    run: call('updateInfo()', updateInfo)
  },

  // --- install ---
  {
    id: 'eos--install--macos-fresh',
    op: 'install',
    platform: 'mac',
    script: installScript(),
    notes: [
      'The probe is the real 91-04 capture: it ends at the `Download size:` line, whose match aborts the run from its ' +
        'observer (`aborts.call` with the overlay app name). The install run is the synthetic `eos-install` transcript ' +
        "(a real `eos-overlay install -y` never runs, D-28). `install` sets the size in bytes on the overlay's game " +
        "entry, and the install run's own `Download size:` line then overwrites it with the MiB figure."
    ],
    run: installRun
  },
  {
    id: 'eos--install--macos-update-when-installed',
    op: 'install',
    platform: 'mac',
    ...installedElsewhere,
    script: installScript(),
    notes: ['An installed overlay reports `updating` instead of `installing`.'],
    run: installRun
  },
  {
    id: 'eos--install--windows-fresh',
    op: 'install',
    platform: 'windows',
    script: installScript(),
    run: installRun
  },
  {
    id: 'eos--install--linux-fresh',
    op: 'install',
    platform: 'linux',
    script: installScript(),
    run: installRun
  },
  {
    id: 'eos--install--macos-probe-without-a-size-line',
    op: 'install',
    platform: 'mac',
    script: installScript('eos-overlay-info'),
    notes: [
      'A probe that never prints `Download size:` is not aborted and leaves the size at 0; with a zero total the ' +
        'percent is never a number, so the install run sends no progress message at all.'
    ],
    run: installRun
  },
  {
    id: 'eos--install--macos-install-error-is-returned',
    op: 'install',
    platform: 'mac',
    script: installScript(
      'eos-install-size-probe',
      invented('eos-install-fails', { code: 1, signal: null }, [
        'stderr',
        '[cli] ERROR: Overlay installation failed (synthetic)\n'
      ])
    ),
    notes: [
      'The `-y` run exits 1: `install` returns the runner error text and still sends `done`.'
    ],
    run: installRun
  },
  {
    id: 'eos--install--macos-aborted-during-the-install-run',
    op: 'install',
    platform: 'mac',
    script: installScript(),
    notes: [
      'The renderer cancels (`aborts.call` with the overlay app name) while the `-y` run is delivering output: the run ' +
        'answers `abort: true`, no error is returned and `done` is still sent.'
    ],
    run: async (rig) => {
      const sizes = watchDownloadSize(rig)
      const pending = rig.call('install()', () => eos.install(overlayDeps(rig)))
      for (let turn = 0; turn < 1000; turn += 1) {
        if ((rig.runner?.calls.length ?? 0) >= 2) break
        await Promise.resolve()
      }
      rig.runner?.aborts.call(OVERLAY_APP)
      await pending
      return {
        ...abortCalls(rig),
        overlayGame: { setCurrentDownloadSizeCalls: sizes }
      }
    }
  },

  // --- remove ---
  {
    id: 'eos--remove--macos-confirmed-true-runs-remove',
    op: 'remove',
    platform: 'mac',
    ...installedElsewhere,
    script: [removeStep],
    run: call('remove(true)', (rig) => eos.remove(overlayDeps(rig), true))
  },
  {
    id: 'eos--remove--windows-confirmed-true-runs-remove',
    op: 'remove',
    platform: 'windows',
    ...installedElsewhere,
    script: [removeStep],
    run: call('remove(true)', (rig) => eos.remove(overlayDeps(rig), true))
  },
  refusedRemove(
    'eos--remove--macos-string-true-is-refused',
    "remove('true')",
    'true'
  ),
  refusedRemove('eos--remove--macos-number-1-is-refused', 'remove(1)', 1),
  refusedRemove(
    'eos--remove--macos-undefined-is-refused',
    'remove(undefined)',
    undefined
  ),
  refusedRemove('eos--remove--macos-false-is-refused', 'remove(false)', false),
  refusedRemove('eos--remove--macos-object-is-refused', 'remove({})', {}),

  // --- enable ---
  {
    id: 'eos--enable--macos-not-installed-answers-install-now',
    op: 'enable',
    platform: 'mac',
    run: call(`enable(${APP})`, enable)
  },
  {
    id: 'eos--enable--macos-installed-has-no-prefix',
    op: 'enable',
    platform: 'mac',
    ...installedElsewhere,
    script: [enableStep],
    notes: ['D-07: macOS and Windows run prefix-less.'],
    run: call(`enable(${APP})`, enable)
  },
  {
    id: 'eos--enable--windows-installed-has-no-prefix',
    op: 'enable',
    platform: 'windows',
    setup: installedAtDefault,
    script: [enableStep],
    run: call(`enable(${APP})`, enable)
  },
  {
    id: 'eos--enable--linux-valid-wine-prefix',
    op: 'enable',
    platform: 'linux',
    ...installedElsewhere,
    gameSettings: wineSettings,
    setup: validWinePrefix,
    script: [enableStep],
    notes: [
      'D-28: with the `disable`/`isEnabled` cases this pins the Linux overlay-on command sequence (`info --prefix`, then ' +
        '`enable --prefix`); the `legendarySetup` pre-launch that drives it is recorded with the launch goldens in 91.1.'
    ],
    run: call(`enable(${APP})`, enable)
  },
  {
    id: 'eos--enable--linux-proton-prefix-uses-pfx',
    op: 'enable',
    platform: 'linux',
    ...installedElsewhere,
    gameSettings: protonSettings,
    setup: validProtonPrefix,
    script: [enableStep],
    run: call(`enable(${APP})`, enable)
  },
  {
    id: 'eos--enable--linux-invalid-prefix-answers-not-enabled',
    op: 'enable',
    platform: 'linux',
    ...installedElsewhere,
    gameSettings: wineSettings,
    setup: invalidWinePrefix,
    notes: [
      'A prefix folder with no `user.reg` is declined silently: no runner call, `wasEnabled: false` (the TS carries an ' +
        'unacted note to tell the user).'
    ],
    run: call(`enable(${APP})`, enable)
  },
  {
    id: 'eos--enable--linux-not-installed-answers-install-now',
    op: 'enable',
    platform: 'linux',
    gameSettings: wineSettings,
    setup: validWinePrefix,
    notes: ['The installed check comes before the prefix lookup.'],
    run: call(`enable(${APP})`, enable)
  },
  {
    id: 'eos--enable--linux-game-without-settings-throws',
    op: 'enable',
    platform: 'linux',
    ...installedElsewhere,
    gameSettings: () => ({}),
    notes: [
      'A game whose settings have no `wineVersion` makes the prefix lookup throw a TypeError out of `enable`.'
    ],
    run: call(`enable(${APP})`, enable)
  },

  // --- disable ---
  {
    id: 'eos--disable--macos-has-no-prefix',
    op: 'disable',
    platform: 'mac',
    script: [disableStep],
    run: call(`disable(${APP})`, disable)
  },
  {
    id: 'eos--disable--windows-has-no-prefix',
    op: 'disable',
    platform: 'windows',
    script: [disableStep],
    run: call(`disable(${APP})`, disable)
  },
  {
    id: 'eos--disable--linux-valid-wine-prefix',
    op: 'disable',
    platform: 'linux',
    gameSettings: wineSettings,
    setup: validWinePrefix,
    script: [disableStep],
    run: call(`disable(${APP})`, disable)
  },
  {
    id: 'eos--disable--linux-proton-prefix-uses-pfx',
    op: 'disable',
    platform: 'linux',
    gameSettings: protonSettings,
    setup: validProtonPrefix,
    script: [disableStep],
    run: call(`disable(${APP})`, disable)
  },
  {
    id: 'eos--disable--linux-invalid-prefix-runs-nothing',
    op: 'disable',
    platform: 'linux',
    gameSettings: wineSettings,
    setup: invalidWinePrefix,
    notes: [
      'With no valid prefix there is nothing to disable: no runner call and no result.'
    ],
    run: call(`disable(${APP})`, disable)
  },

  // --- isEnabled ---
  {
    id: 'eos--isEnabled--macos-yes-aborts-the-probe',
    op: 'isEnabled',
    platform: 'mac',
    script: [infoStep('eos-info-enabled-yes')],
    notes: [
      'The observer reads `Overlay enabled` then `Yes` and ends the run through `aborts.call` (the run answers `abort: true`).'
    ],
    run: call(`isEnabled(${APP})`, isEnabled)
  },
  {
    id: 'eos--isEnabled--macos-no-aborts-the-probe',
    op: 'isEnabled',
    platform: 'mac',
    script: [infoStep('eos-info-enabled-no')],
    run: call(`isEnabled(${APP})`, isEnabled)
  },
  {
    id: 'eos--isEnabled--macos-no-overlay-line-is-false-and-never-aborts',
    op: 'isEnabled',
    platform: 'mac',
    script: [infoStep('eos-overlay-info')],
    notes: [
      'The real capture of a machine with no Legendary-managed overlay: no `Overlay enabled` line, no abort.'
    ],
    run: call(`isEnabled(${APP})`, isEnabled)
  },
  {
    id: 'eos--isEnabled--windows-yes',
    op: 'isEnabled',
    platform: 'windows',
    script: [infoStep('eos-info-enabled-yes')],
    run: call(`isEnabled(${APP})`, isEnabled)
  },
  {
    id: 'eos--isEnabled--linux-valid-prefix-yes',
    op: 'isEnabled',
    platform: 'linux',
    gameSettings: wineSettings,
    setup: validWinePrefix,
    script: [infoStep('eos-info-enabled-yes')],
    run: call(`isEnabled(${APP})`, isEnabled)
  },
  {
    id: 'eos--isEnabled--linux-invalid-prefix-is-false-with-no-run',
    op: 'isEnabled',
    platform: 'linux',
    gameSettings: wineSettings,
    setup: invalidWinePrefix,
    run: call(`isEnabled(${APP})`, isEnabled)
  },
  {
    id: 'eos--isEnabled--linux-without-an-app-name-runs-prefix-less',
    op: 'isEnabled',
    platform: 'linux',
    script: [infoStep('eos-info-enabled-yes')],
    notes: [
      '`appName` is optional: without one the prefix is null and the probe carries no `--prefix`, even on Linux.'
    ],
    run: call('isEnabled()', (rig) => eos.isEnabled(overlayDeps(rig)))
  },

  // --- Pitfall 13: the extra lines of the Windows registry and the Linux Vulkan-layer info variants (synthetic) ---
  {
    id: 'eos--isEnabled--windows-registry-path-lines-yes',
    op: 'isEnabled',
    platform: 'windows',
    script: [infoStep(windowsInfo('Yes'))],
    notes: [
      'Pitfall 13: synthetic `info` output with an `Enabled Overlay path:` and a registry line around `Overlay enabled: Yes`.'
    ],
    run: call(`isEnabled(${APP})`, isEnabled)
  },
  {
    id: 'eos--isEnabled--windows-registry-path-lines-no-with-a-yes-on-another-line',
    op: 'isEnabled',
    platform: 'windows',
    script: [infoStep(windowsInfo('No', true))],
    notes: [
      'Pitfall 13: a registry line that says `present: Yes` is its own chunk and holds no `Overlay enabled`, so it is ignored: false.'
    ],
    run: call(`isEnabled(${APP})`, isEnabled)
  },
  {
    id: 'eos--isEnabled--windows-registry-lines-in-one-chunk-read-a-yes-from-another-line',
    op: 'isEnabled',
    platform: 'windows',
    script: [infoStep(windowsInfo('No', true), { fragment: 'whole' })],
    notes: [
      'Pitfall 13: the same output delivered as one chunk. `Overlay enabled: No` shares a chunk with `present: Yes`, so ' +
        "the `includes('Yes')` test reads true (a quirk kept as recorded, D-15)."
    ],
    run: call(`isEnabled(${APP})`, isEnabled)
  },
  {
    id: 'eos--isEnabled--linux-vulkan-layer-lines-yes',
    op: 'isEnabled',
    platform: 'linux',
    gameSettings: wineSettings,
    setup: validWinePrefix,
    script: [infoStep(linuxInfo('Yes'))],
    notes: [
      'Pitfall 13: synthetic Vulkan-layer lines (each `registered: Yes`) before `Overlay enabled: Yes`.'
    ],
    run: call(`isEnabled(${APP})`, isEnabled)
  },
  {
    id: 'eos--isEnabled--linux-vulkan-layer-lines-no',
    op: 'isEnabled',
    platform: 'linux',
    gameSettings: wineSettings,
    setup: validWinePrefix,
    script: [infoStep(linuxInfo('No'))],
    notes: [
      'Pitfall 13: the layer lines say `Yes` in their own chunks; only the `Overlay enabled` chunk is read, so the answer is false.'
    ],
    run: call(`isEnabled(${APP})`, isEnabled)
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
