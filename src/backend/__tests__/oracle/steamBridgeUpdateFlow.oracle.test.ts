/**
 * The bridge update-flow oracle (Phase 95.3-01, D-01, D-05): the golden/update_flow family the Rust bridge update
 * op is held to, call for call.
 *
 * Drives the real `updateBridgeGame` (`updateBridge.ts`) on a fresh fake HOME through the maintenance rig
 * (`maintenanceRig.ts`): every Rust channel the run makes is scripted by name (an unscripted one rejects by name),
 * everything else (the status frames, the verdict writes into the real Steam metadata store, the mirror's update
 * state, the abort registry and the follow-ups' scans) is the production code. One step is one `updateBridgeGame`
 * call. Its `input` holds `{ appId, running, unattended, optInDlc }` (what the Rust op takes as arguments: `running`
 * is the boolean the TS computed from the bottle's process monitor and the launches in flight, `optInDlc` an array
 * or null), `result` holds `{ installResult, metadataEntry }` (the answer, and `steam_metadata.<appId>` after the
 * step, or null); `rust` holds the ordered calls (the free-disk read is the `disk_free` pseudo entry, the DRM
 * prefetch the `drm_prefetch` one), `emits` and `bus` hold the `gameStatusUpdate` frames, `notifies` holds the
 * toast.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte. Every case runs on a fresh fake HOME, with synthetic ids. 95.3-03
 * records the rest of the family through the same rig: the early exits, the three abort races (each with its
 * `steaminstall_cancel` entry in call order), the committed-delta rule and the follow-up and DRM branches.
 *
 * An abort is scripted as a reply function that calls the real abort registry (`aborts.call(appId)`) before it
 * answers, so the TS's own listener sends `steaminstall_cancel` right after that entry. The disk-read abort wraps
 * the rig's `df` runner the same way, so the cancel lands after the `disk_free` entry (WR-02).
 */
import { join } from 'path'
import { updateBridgeGame } from 'backend/storeManagers/steam/updateBridge'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'
import type { SteamUpdateState } from 'backend/storeManagers/steam/mirror/updateTypes'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  PINNED_NOW_MS,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  createMaintenanceRig,
  initMaintenanceI18n,
  type MaintenanceRig,
  type MaintenanceSeeded
} from 'backend/testUtils/steamBridgeOracle/maintenanceRig'
import type { TreeEntry } from 'backend/testUtils/steamBridgeOracle/treeSpec'

// The backend jest project shadows i18next with a key-echoing mock. The refusal and the toast are recorded as the
// text the user reads, which the Rust replay renders through its catalog, so this test runs on the real i18next
// over the shipped en catalog.
jest.unmock('i18next')

const LOCALES_DIR = join(__dirname, '..', '..', '..', '..', 'public', 'locales')

const FAMILY = 'update_flow'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor: 95.3-01 recorded two cases, 95.3-03 records the rest of the update.
 */
const UPDATE_FLOW_FLOOR = 35

/** A synthetic app id and title, never a real game. */
const APP_ID = '1000000'
const TITLE = 'Synthetic Game'
const INSTALLDIR = 'SyntheticGame'

/** The recorded place-shim scan verdict of a clean x64 import scan. */
const CLEAN_VERDICT = {
  status: 'clean',
  arch: 'x64',
  missingSymbols: [],
  interfaceVersions: { SteamUser: 'SteamUser023' },
  stubbedInterfaces: [],
  shimExportSetVersion: '3',
  scannedAt: '2026-11-29T12:00:00.000Z'
}

/** A metadata entry the way a bridge install leaves one: a stored verdict, the prescreen and the launch target. */
const BRIDGE_ENTRY = {
  art_cover: '',
  art_square: '',
  extra: { reqs: [] },
  platformsCaptured: true,
  mac_arch: '64',
  mac_arch_source: 'macho',
  bridge: {
    scan: CLEAN_VERDICT,
    steamApi: 'x64',
    launchTarget: {
      executable: 'Game.exe',
      installdir: INSTALLDIR,
      workingdir: ''
    },
    mode: 'tcp'
  }
}

/** What the owner holds for the app once detection found a newer build (no size estimate yet). */
const STALE_STATE: SteamUpdateState = {
  appId: APP_ID,
  kind: 'bridge',
  state: 'stale',
  installedBuild: '100',
  targetBuild: '200',
  branch: 'public',
  checkedAt: PINNED_NOW_MS - 60_000
}

/** The estimate Rust computed for the target build, still inside the owner's PICS TTL. */
const FRESH_ESTIMATE = {
  targetBuild: '200',
  downloadBytes: 50_000_000,
  peakBytes: 120_000_000,
  oldManifestAvailable: true,
  computedAt: PINNED_NOW_MS - 1_000
}

/** The same state once the owner cached an estimate for the build detection sees. */
const ESTIMATED_STATE: SteamUpdateState = {
  ...STALE_STATE,
  estimate: FRESH_ESTIMATE
}

/** What `engine_decide_launch` answers for a healthy CrossOver: the redist step then runs on its bottle. */
const CX_BIN =
  '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'
const CROSSOVER_DECISION = {
  kind: 'use',
  selection: {
    kind: 'crossover',
    reason: 'cx-healthy',
    crossoverBuild: '24.0.0',
    binDir: CX_BIN
  },
  preflight: {
    kind: 'healthy',
    binDir: CX_BIN,
    build: '24.0.0',
    trialDaysRemaining: null
  },
  pin: null,
  needsDownload: false,
  override: 'automatic',
  logLines: []
}

const GAME_TREE: TreeEntry[] = [
  { path: 'Game.exe', text: 'MZ' },
  { path: 'steam_api64.dll', text: 'MZ shim' },
  { path: 'steam_api64.dll.gamelib-orig', text: 'MZ original' }
]

const GIB = 1024 ** 3

interface Ctx {
  p: SteamBridgeOracleProfile
  rig: MaintenanceRig
  seeded: MaintenanceSeeded
  /** The launch exe the resolver answers: the game's own `Game.exe`. */
  exe: string
  /** Aborts the app's registry controller, as the download queue's Stop does. */
  cancel(): void
  /** Runs `updateBridgeGame` once and records the step. */
  update(): Promise<void>
}

interface FlowCase {
  id: string
  tag: GateTag
  /** True makes the bottle's process monitor report the game running. */
  running: boolean
  /** The opt-in DLC set the update is asked for, or null for a plain update. */
  optInDlc: string[] | null
  /** True for an unattended (background) update. Default false. */
  unattended?: boolean
  /** The owner's cached update state the case starts from. Default `STALE_STATE`. */
  updateState?: SteamUpdateState
  /** Scripts the case-specific Rust channels. */
  script(c: Ctx): void
}

/** The channels a delta update makes, scripted the way a healthy update is answered. */
function scriptHealthyUpdate(c: Ctx): void {
  const { p, seeded } = c
  c.rig.setFreeBytes(10 * GIB)
  p.scriptRust('steaminstall_bridge_update_context', {
    bridgeBottleName: `GameLibSteamBridge-${APP_ID}`,
    steamappsDir: seeded.steamappsDir,
    installdir: INSTALLDIR,
    branch: 'public',
    oldGidByDepot: [
      ['1000001', '1111111111111111111'],
      ['1000002', '2222222222222222222']
    ]
  })
  p.scriptRust('steaminstall_estimate_update', {
    targetBuild: '200',
    downloadBytes: 50_000_000,
    peakBytes: 120_000_000,
    oldManifestAvailable: true,
    computedAt: PINNED_NOW_MS
  })
  p.scriptRust('steaminstall_download_depots', {
    status: 'done',
    delta: {
      mode: 'chunk',
      changedFiles: ['Game.exe', 'steam_api64.dll'],
      removedFiles: [],
      reusedBytes: 900_000_000,
      cdnBytes: 50_000_000,
      peakBytes: 120_000_000,
      committed: true
    }
  })
  p.scriptRust('steambridge_resolve_launch_exe', { exe: c.exe })
  p.scriptRust('steambridge_place_shim', {
    status: 'placed',
    shimPath: join(seeded.gameDir, 'steam_api64.dll'),
    shimPaths: [join(seeded.gameDir, 'steam_api64.dll')],
    verdict: CLEAN_VERDICT,
    exeArch: 'x64',
    drmWrapper: 'none',
    drm: null
  })
  p.scriptRust('engine_decide_launch', CROSSOVER_DECISION)
  p.scriptRust('engine_bottle_prepare', { ok: true, changed: false })
  p.scriptRust('steambridge_redist_install', {
    status: 'settled',
    installed: [],
    failed: []
  })
  // The DRM prefetch's scans: the exe is inside its folder and carries no SteamStub (mode `tcp`, no prefetch).
  p.scriptRust('scan_contained_real', (args: unknown[]) => ({
    real: (args[0] as { path: string }).path,
    reason: null
  }))
  p.scriptRust('scan_steamstub_section', {
    drmWrapper: 'none',
    readError: null
  })
  // The owner forgets the state it held: a newer rev than the seeded one, so the mirror applies it.
  p.scriptRust('steamlib_update_invalidate', {
    rev: 1_000_000,
    appId: APP_ID,
    state: null
  })
  // An abort sends `steaminstall_cancel` without awaiting it; Rust answers whether it found an op to stop.
  p.scriptRust('steaminstall_cancel', true)
  // The known-fix report a CEG signal triggers (the setting is off, so Rust answers `disabled`).
  p.scriptRust('knownfix_report_detected', 'disabled')
}

/** A committed or uncommitted chunk delta of one changed file, as `steaminstall_download_depots` reports it. */
function chunkDelta(
  changedFiles: string[],
  committed: boolean,
  mode: 'chunk' | 'commit_resume' | 'file_fallback' = 'chunk'
) {
  return {
    mode,
    changedFiles,
    removedFiles: [],
    reusedBytes: 900_000_000,
    cdnBytes: 50_000_000,
    peakBytes: 120_000_000,
    committed
  }
}

/** The placement of a clean shim over a game folder: the reply a healthy `steambridge_place_shim` gives. */
function placed(c: Ctx, extra: Record<string, unknown> = {}) {
  return {
    status: 'placed',
    shimPath: join(c.seeded.gameDir, 'steam_api64.dll'),
    shimPaths: [join(c.seeded.gameDir, 'steam_api64.dll')],
    verdict: CLEAN_VERDICT,
    exeArch: 'x64',
    drmWrapper: 'none',
    drm: null,
    ...extra
  }
}

/** The launch exe carries SteamStub, with the given CEG markers: the DRM tail's scans answer so. */
function scriptSteamStub(c: Ctx, cegMarkers: string[]): void {
  c.p.scriptRust('scan_steamstub_section', {
    drmWrapper: 'steamstub',
    readError: null
  })
  c.p.scriptRust('scan_steam_drm', {
    parsed: true,
    cegMarkers,
    hasBindSection: cegMarkers.length > 0,
    readError: null
  })
}

const CASES: FlowCase[] = [
  {
    // The committed-delta happy path: the estimate, the disk read, the delta job, then the follow-ups in order (the
    // launch exe, the shim handover, the redists, the DRM scans), the owner's invalidate and the one toast.
    id: 'update_flow--happy-delta-runs-follow-ups-invalidates-and-finishes',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: scriptHealthyUpdate
  },
  {
    // A running game is refused before any network or disk work: no Rust call, no frame, no toast.
    id: 'update_flow--refused-while-running-starts-nothing',
    tag: 'none',
    running: true,
    optInDlc: null,
    script: () => undefined
  },
  {
    // The owner could not resolve the install: its error is the answer, no frame, no estimate, no job.
    id: 'update_flow--context-error-returns-its-error',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_bridge_update_context', {
        error: 'No bridge install found'
      })
    }
  },
  {
    // A context reply that is not a context starts nothing: the generic unreadable error.
    id: 'update_flow--malformed-context-reply-starts-nothing',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_bridge_update_context', { steamappsDir: 7 })
    }
  },
  {
    // A context call that rejects starts nothing either.
    id: 'update_flow--rejected-context-call-starts-nothing',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_bridge_update_context', () => {
        throw new Error('steaminstall:not-ready')
      })
    }
  },
  {
    // The owner could not see the branch: refused after the context and before the planning frame, no job.
    id: 'update_flow--branch-unresolved-refuses-without-a-job',
    tag: 'none',
    running: false,
    optInDlc: null,
    updateState: { ...STALE_STATE, reason: 'branch-unresolved' },
    script: scriptHealthyUpdate
  },
  {
    // The estimate needs more than the disk holds: refused with both sizes, no job and no closing frame.
    id: 'update_flow--short-disk-refuses-with-both-sizes',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_estimate_update', {
        ...FRESH_ESTIMATE,
        peakBytes: 13 * GIB
      })
      c.rig.setFreeBytes(4 * GIB)
    }
  },
  {
    // The estimate answers an error: returned as is, no job, no `done` frame.
    id: 'update_flow--estimate-error-is-returned-without-a-job',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_estimate_update', {
        error: 'Steam sign-in unavailable (no-session)'
      })
    }
  },
  {
    // A fresh cached estimate for the target build is used: no `steaminstall_estimate_update` entry at all.
    id: 'update_flow--fresh-cached-estimate-skips-the-estimate',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    updateState: ESTIMATED_STATE,
    script: scriptHealthyUpdate
  },
  {
    // Stop pressed while the estimate runs: the cancel follows the estimate entry, the answer is abort, no job.
    id: 'update_flow--abort-during-the-estimate-reports-abort',
    tag: 'stop-mid-install',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_estimate_update', () => {
        c.cancel()
        return { error: 'cancelled' }
      })
    }
  },
  {
    // WR-02: Stop pressed during the disk read. Its cancel finds no Rust op, so the TS must see the abort itself
    // and start no job. The cancel entry follows the `disk_free` entry.
    id: 'update_flow--abort-during-the-disk-read-starts-no-job',
    tag: 'stop-mid-install',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      const runner = c.rig.deps.runner as unknown as {
        run: (...args: unknown[]) => Promise<unknown>
      }
      const dfRun = runner.run.bind(runner)
      runner.run = async (...args: unknown[]) => {
        const result = await dfRun(...args)
        c.cancel()
        return result
      }
    }
  },
  {
    // Rust answers a plain cancelled outcome (no delta): abort, no follow-ups.
    id: 'update_flow--cancelled-outcome-maps-to-abort',
    tag: 'stop-mid-install',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', { status: 'cancelled' })
    }
  },
  {
    // An abort that raced a job which finished uncommitted is still cancelled (D-UAT-09): the cancel follows the job.
    id: 'update_flow--abort-raced-an-uncommitted-job-reports-abort',
    tag: 'stop-mid-install',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', () => {
        c.cancel()
        return { status: 'done', delta: chunkDelta(['Game.exe'], false) }
      })
    }
  },
  {
    // Pitfall 4: commit is the point of no return, so a committed delta finishes its follow-ups whatever the abort says.
    id: 'update_flow--committed-delta-finishes-despite-the-abort',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', () => {
        c.cancel()
        return {
          status: 'done',
          delta: chunkDelta(['Game.exe', 'steam_api64.dll'], true)
        }
      })
    }
  },
  {
    // A cancelled outcome that carries a committed delta is done.
    id: 'update_flow--cancelled-outcome-with-a-committed-delta-is-done',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', {
        status: 'cancelled',
        delta: chunkDelta(['Game.exe', 'steam_api64.dll'], true)
      })
    }
  },
  {
    // A cancelled outcome with an uncommitted delta stays abort.
    id: 'update_flow--cancelled-outcome-with-an-uncommitted-delta-stays-abort',
    tag: 'stop-mid-install',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', {
        status: 'cancelled',
        delta: chunkDelta(['Game.exe'], false)
      })
    }
  },
  {
    // The job's error maps through with its `errorAction`; no follow-ups and no retry.
    id: 'update_flow--job-error-maps-through-with-no-follow-ups',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', {
        status: 'error',
        error: 'boom',
        errorAction: 'retry'
      })
    }
  },
  {
    // A job reply that is not an outcome is an error, never done.
    id: 'update_flow--malformed-job-reply-is-an-error',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', {
        status: 'done',
        delta: { mode: 'chunk' }
      })
    }
  },
  {
    // A job call that rejects is the retryable generic error.
    id: 'update_flow--rejected-job-call-is-a-retryable-error',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', () => {
        throw new Error('steaminstall:not-ready')
      })
    }
  },
  {
    // The owner failing to forget the state is swallowed: the update is still done, with the toast.
    id: 'update_flow--failed-invalidate-is-swallowed',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steamlib_update_invalidate', () => {
        throw new Error('steamlib:not-ready')
      })
    }
  },
  {
    // An unattended update runs the same estimate and job: no flag crosses to Rust.
    id: 'update_flow--unattended-runs-the-same-estimate-and-job',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    unattended: true,
    script: scriptHealthyUpdate
  },
  {
    // An unattended update whose lease is refused ends as an error result, not started, with no dialog.
    id: 'update_flow--unattended-estimate-refusal-is-not-started',
    tag: 'none',
    running: false,
    optInDlc: null,
    unattended: true,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_estimate_update', {
        error: 'Steam sign-in unavailable (no-session)'
      })
    }
  },
  {
    // Quick 261122-rgi: an opt-in set skips even a fresh cached estimate, reaches the estimate and the job as
    // `chosenOptInDlc`, and the toast is the optional-content copy.
    id: 'update_flow--opt-in-dlc-skips-the-cached-estimate-and-passes-the-set',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: ['313250'],
    updateState: ESTIMATED_STATE,
    script: scriptHealthyUpdate
  },
  {
    // A file-fallback delta has no changed list to trust, so the follow-ups run as a full reconcile.
    id: 'update_flow--file-fallback-runs-a-full-reconcile',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', {
        status: 'done',
        delta: chunkDelta([], true, 'file_fallback')
      })
    }
  },
  {
    // The changed files carry no steam_api DLL: the placement is asked all the same and finds the shim in place.
    id: 'update_flow--follow-ups-untouched-shim-is-byte-identical',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', {
        status: 'done',
        delta: chunkDelta(['Game.exe'], true)
      })
      c.p.scriptRust('steambridge_place_shim', {
        status: 'already-placed',
        shimPath: join(c.seeded.gameDir, 'steam_api64.dll'),
        shimPaths: [join(c.seeded.gameDir, 'steam_api64.dll')],
        exeArch: 'x64',
        drmWrapper: 'none',
        drm: null
      })
    }
  },
  {
    // A new genuine steam_api64.dll came down in the delta: the placement hands it to `.gamelib-orig` and restores the
    // shim, and the fresh scan verdict is persisted.
    id: 'update_flow--follow-ups-genuine-dll-handed-to-gamelib-orig',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steaminstall_download_depots', {
        status: 'done',
        delta: chunkDelta(['Binaries\\Win64\\steam_api64.dll'], true)
      })
      c.p.scriptRust('steambridge_place_shim', placed(c))
    }
  },
  {
    // No Windows launch exe resolves: the error is recorded, the shim and the DRM prefetch are skipped, the redists and
    // the update still finish.
    id: 'update_flow--follow-ups-no-launch-exe-records-an-error-and-skips-the-shim',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steambridge_resolve_launch_exe', { exe: null })
    }
  },
  {
    // A placement error is recorded and the update finishes.
    id: 'update_flow--follow-ups-placement-error-is-recorded-and-the-update-finishes',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steambridge_place_shim', {
        status: 'error',
        error: 'could not write the shim'
      })
    }
  },
  {
    // The shim is not built: recorded, and the bottle is kept (no bottle removal, no bridge-failed mark), which an
    // install would do and an update must not.
    id: 'update_flow--follow-ups-shim-not-built-is-recorded-and-the-bottle-is-kept',
    tag: 'none',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steambridge_place_shim', {
        status: 'shim-not-built',
        arch: 'x64'
      })
    }
  },
  {
    // The shared-redist step refusing is no follow-up error: the call is made once, the update finishes.
    id: 'update_flow--follow-ups-redist-refusal-is-no-follow-up-error',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('steambridge_redist_install', () => {
        throw new Error('steambridge:bad-args')
      })
    }
  },
  {
    // No usable engine: the redist step is skipped (no bottle preparation, no redist call) and the update finishes.
    id: 'update_flow--follow-ups-redist-skipped-when-the-engine-is-unavailable',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust('engine_decide_launch', {
        kind: 'unavailable',
        override: 'automatic',
        detail: 'CrossOver is not installed'
      })
    }
  },
  {
    // Pitfall 7: a CEG signal in the placement is persisted and the known-fix report is sent, and the update goes on
    // (no bottle removal, no bridge-failed mark).
    id: 'update_flow--follow-ups-ceg-signal-persists-and-the-update-continues',
    tag: 'ceg-dead-end',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      c.p.scriptRust(
        'steambridge_place_shim',
        placed(c, { drm: { kind: 'ceg', markers: ['.bind'] } })
      )
    }
  },
  {
    // A SteamStub exe: the DRM tail writes the steamclient-layer mode verdict and prefetches the DRM downloads.
    id: 'update_flow--follow-ups-steamstub-prefetches-in-steamclient-layer-mode',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      scriptSteamStub(c, [])
    }
  },
  {
    // Pitfall 10: a SteamStub exe that also carries CEG markers still prefetches (the mode verdict is `tcp`).
    id: 'update_flow--follow-ups-steamstub-with-ceg-markers-still-prefetches',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      scriptSteamStub(c, ['.bind'])
    }
  },
  {
    // The prefetch call rejecting is a follow-up error only: the update finishes done.
    id: 'update_flow--follow-ups-drm-prefetch-rejection-is-a-follow-up-error',
    tag: 'verified-reinstall',
    running: false,
    optInDlc: null,
    script: (c) => {
      scriptHealthyUpdate(c)
      scriptSteamStub(c, [])
      // The rig's recorder resolves; this one records the same entry and rejects it.
      const drm = (
        c.rig.deps.steamProcesses as unknown as {
          drm: {
            prefetchDrmDownloads: (args: {
              appId: string
              drmWrapper: string
              cegMarkers: string[]
            }) => Promise<void>
          }
        }
      ).drm
      drm.prefetchDrmDownloads = (args) => {
        const entry = c.p.recordRust('drm_prefetch', [
          {
            appId: args.appId,
            drmWrapper: args.drmWrapper,
            cegMarkers: args.cegMarkers
          }
        ])
        entry.reject = 'drm prefetch failed'
        return Promise.reject(new Error('drm prefetch failed'))
      }
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

async function runCase(def: FlowCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const rig = createMaintenanceRig(p, { appId: APP_ID, title: TITLE })
    const seeded = rig.seed({
      installdir: INSTALLDIR,
      tree: GAME_TREE,
      metadata: BRIDGE_ENTRY,
      updateState: def.updateState ?? STALE_STATE
    })
    rig.setRunning(def.running)
    const steps: GoldenStep[] = []
    const unattended = def.unattended === true
    const ctx: Ctx = {
      p,
      rig,
      seeded,
      exe: join(seeded.gameDir, 'Game.exe'),
      cancel: () => rig.deps.aborts.call(APP_ID),
      update: async () => {
        const installResult = await updateBridgeGame(
          rig.steamGame as unknown as SteamGameHandle,
          {
            unattended,
            ...(def.optInDlc ? { optInDlc: new Set(def.optInDlc) } : {})
          }
        )
        steps.push(
          recordStep(
            p,
            'updateBridgeGame',
            {
              appId: APP_ID,
              running: def.running,
              unattended,
              optInDlc: def.optInDlc
            },
            { installResult, metadataEntry: rig.metadataEntry() }
          )
        )
      }
    }
    def.script(ctx)
    await ctx.update()

    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, {
        family: FAMILY,
        case: def.id,
        tag: def.tag,
        seed: {
          config: seeded.config,
          library: seeded.library,
          stores: seeded.stores
        },
        steps
      }),
      MODE
    )
  })
}

describe('steam bridge oracle: update_flow', () => {
  beforeAll(async () => {
    await initMaintenanceI18n(LOCALES_DIR)
  })

  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UPDATE_FLOW_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UPDATE_FLOW_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UPDATE_FLOW_FLOOR)
  })
})
