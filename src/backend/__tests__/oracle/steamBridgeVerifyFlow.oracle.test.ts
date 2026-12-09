/**
 * The bridge verify-flow oracle (Phase 95.3-04, D-01, D-05): the golden/verify_flow family the Rust bridge verify op is
 * held to, call for call.
 *
 * Drives the real `verifyBridgeGame` (`verifyBridge.ts`) on a fresh fake HOME through the maintenance rig
 * (`maintenanceRig.ts`): every Rust channel the run makes is scripted by name (an unscripted one rejects by name),
 * everything else (the abort registry, the follow-ups' verdict write into the real Steam metadata store and their
 * scans) is the production code. One step is one `verifyBridgeGame` call. Its `input` holds `{ appId, running, busy }`:
 * the facts the Rust op takes as arguments (OD-B), `running` the boolean the TS computed from the bottle's process
 * monitor and `busy` whether the rig seeded a live entry in `nativeInstallsInFlight`, the TS-only in-flight fact.
 * `result` holds `{ execResult }` on a success and `{ threw }` (the error's message) on a throw; the metadata entry
 * follows it. `rust` holds the ordered calls (the DRM prefetch is the `drm_prefetch` pseudo entry), `emits` and `bus`
 * the frames.
 *
 * Two cases carry the tag `verify-clean-repaired`: a clean tree whose scripted `steaminstall_verify` reply carries
 * `repaired: false` and a damaged tree whose reply carries `repaired: true`. The TS narrower (`parseDepotOutcome`)
 * ignores the member, so the recorded TS result is the same for both; 95.3-09 documents the Rust answer's `repaired`
 * as a delta.
 *
 * Two behaviours `verifyBridge.test.ts` pins are not recorded here, because they need the driver and not a scripted
 * channel: that a run registers itself in `nativeInstallsInFlight`, and that a run tearing down settles first. The
 * 95.3-14 driver test holds both.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte. Every case runs on a fresh fake HOME, with synthetic ids. An abort is
 * scripted as a reply function that calls the real abort registry (`aborts.call(appId)`) before it answers, so the
 * TS's own listener sends `steaminstall_cancel` right after that entry.
 */
import { join } from 'path'
import { verifyBridgeGame } from 'backend/storeManagers/steam/verifyBridge'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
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

// The backend jest project shadows i18next with a key-echoing mock. The follow-ups render text the user reads, which
// the Rust replay renders through its catalog, so this test runs on the real i18next over the shipped en catalog.
jest.unmock('i18next')

const LOCALES_DIR = join(__dirname, '..', '..', '..', '..', 'public', 'locales')

const FAMILY = 'verify_flow'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
const VERIFY_FLOW_FLOOR = 14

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

/** An intact game tree: the files a clean install leaves. */
const CLEAN_TREE: TreeEntry[] = [
  { path: 'Game.exe', text: 'MZ' },
  { path: 'steam_api64.dll', text: 'MZ shim' },
  { path: 'steam_api64.dll.gamelib-orig', text: 'MZ original' }
]

/** A damaged game tree: the launch exe is cut short, so the verify job has a chunk to fetch again. */
const DAMAGED_TREE: TreeEntry[] = [
  { path: 'Game.exe', text: 'M' },
  { path: 'steam_api64.dll', text: 'MZ shim' },
  { path: 'steam_api64.dll.gamelib-orig', text: 'MZ original' }
]

interface Ctx {
  p: SteamBridgeOracleProfile
  rig: MaintenanceRig
  seeded: MaintenanceSeeded
  /** The launch exe the resolver answers: the game's own `Game.exe`. */
  exe: string
  /** Aborts the app's registry controller, as the download queue's Stop does. */
  cancel(): void
}

interface FlowCase {
  id: string
  tag: GateTag
  /** The game tree the case starts from. Default `CLEAN_TREE`. */
  tree?: TreeEntry[]
  /** True makes the bottle's process monitor report the game running. */
  running?: boolean
  /** True seeds a live entry in `nativeInstallsInFlight`: another install or update owns the tree. */
  busy?: boolean
  /** Scripts the case-specific Rust channels, on top of the healthy verify. */
  script?(c: Ctx): void
}

/** The channels a verify makes, scripted the way a healthy, clean verify is answered. */
function scriptHealthyVerify(c: Ctx): void {
  const { p, seeded } = c
  p.scriptRust('steaminstall_bridge_update_context', {
    bridgeBottleName: `GameLibSteamBridge-${APP_ID}`,
    steamappsDir: seeded.steamappsDir,
    installdir: INSTALLDIR,
    branch: 'public',
    oldGidByDepot: []
  })
  p.scriptRust('steaminstall_read_acf_installed_depots', {
    buildid: '321',
    installedDepots: [
      { depotId: '1000001', manifest: '1111111111111111111', size: '0' },
      { depotId: '1000002', manifest: '2222222222222222222', size: '0' }
    ]
  })
  p.scriptRust('steaminstall_verify', { status: 'done', repaired: false })
  // The follow-ups, in the order they ask: the launch exe, the shim handover, the redists, the DRM scans.
  p.scriptRust('steambridge_resolve_launch_exe', { exe: c.exe })
  p.scriptRust('steambridge_place_shim', placed(c))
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
  // An abort sends `steaminstall_cancel` without awaiting it; Rust answers whether it found an op to stop.
  p.scriptRust('steaminstall_cancel', true)
  // The known-fix report a CEG signal triggers (the setting is off, so Rust answers `disabled`).
  p.scriptRust('knownfix_report_detected', 'disabled')
}

/** The placement of a clean shim over a game folder: the reply a healthy `steambridge_place_shim` gives. */
function placed(c: Ctx) {
  return {
    status: 'placed',
    shimPath: join(c.seeded.gameDir, 'steam_api64.dll'),
    shimPaths: [join(c.seeded.gameDir, 'steam_api64.dll')],
    verdict: CLEAN_VERDICT,
    exeArch: 'x64',
    drmWrapper: 'none',
    drm: null
  }
}

/** The launch exe carries SteamStub: the DRM tail's scans answer so, and the downloads are prefetched. */
function scriptSteamStub(c: Ctx): void {
  c.p.scriptRust('scan_steamstub_section', {
    drmWrapper: 'steamstub',
    readError: null
  })
  c.p.scriptRust('scan_steam_drm', {
    parsed: true,
    cegMarkers: [],
    hasBindSection: false,
    readError: null
  })
}

const CASES: FlowCase[] = [
  {
    // A clean tree: the job answers done and reports nothing repaired. The tag's first case.
    id: 'verify_flow--clean-tree-verifies-clean',
    tag: 'verify-clean-repaired',
    script: (c) => {
      c.p.scriptRust('steaminstall_verify', { status: 'done', repaired: false })
    }
  },
  {
    // A damaged tree: the job answers done and reports it repaired. The TS ignores the member, so the answer is the
    // same as the clean one; the Rust answer carries it (95.3-09's delta).
    id: 'verify_flow--damaged-tree-verifies-repaired',
    tag: 'verify-clean-repaired',
    tree: DAMAGED_TREE,
    script: (c) => {
      c.p.scriptRust('steaminstall_verify', { status: 'done', repaired: true })
    }
  },
  {
    // A running game is refused before any read: no Rust call at all.
    id: 'verify_flow--refuses-a-running-game-before-any-read',
    tag: 'none',
    running: true
  },
  {
    // An install or update owns the tree: refused before any read, and the other run's entry is left alone.
    id: 'verify_flow--refuses-while-an-install-or-update-is-in-flight',
    tag: 'none',
    busy: true
  },
  {
    // The owner could not resolve the install: its error is thrown, no installed-depot read, no job, no follow-up.
    id: 'verify_flow--context-error-throws-without-a-job',
    tag: 'none',
    script: (c) => {
      c.p.scriptRust('steaminstall_bridge_update_context', {
        error: 'No bridge install found'
      })
    }
  },
  {
    // The installed-depot read answers nothing readable: thrown before the job.
    id: 'verify_flow--unreadable-install-throws-without-a-job',
    tag: 'none',
    script: (c) => {
      c.p.scriptRust('steaminstall_read_acf_installed_depots', null)
    }
  },
  {
    // The installed-depot read rejecting reads the same as an unreadable one.
    id: 'verify_flow--rejected-installed-depot-read-throws-without-a-job',
    tag: 'none',
    script: (c) => {
      c.p.scriptRust('steaminstall_read_acf_installed_depots', () => {
        throw new Error('steaminstall:not-ready')
      })
    }
  },
  {
    // Rust stops the job: the follow-ups still run (the genuine DLL may be back over the shim), then it throws.
    id: 'verify_flow--follow-ups-run-after-a-cancelled-job',
    tag: 'stop-mid-install',
    script: (c) => {
      c.p.scriptRust('steaminstall_verify', { status: 'cancelled' })
    }
  },
  {
    // The job fails: the follow-ups still run, then the job's own error is thrown.
    id: 'verify_flow--follow-ups-run-after-a-failed-job',
    tag: 'none',
    script: (c) => {
      c.p.scriptRust('steaminstall_verify', {
        status: 'error',
        error: 'cdn down'
      })
    }
  },
  {
    // The job is done but no Windows launch exe resolves: the follow-up error is thrown after the follow-ups ran.
    id: 'verify_flow--follow-up-errors-after-a-done-job-throw',
    tag: 'none',
    script: (c) => {
      c.p.scriptRust('steambridge_resolve_launch_exe', { exe: null })
    }
  },
  {
    // Depots the job skipped are named in the report the success answers.
    id: 'verify_flow--skipped-depots-are-named-in-the-report',
    tag: 'none',
    script: (c) => {
      c.p.scriptRust('steaminstall_verify', {
        status: 'done',
        skippedDepots: ['1000003']
      })
    }
  },
  {
    // A job reply that is not an outcome is a failure, never a verified game; the follow-ups still run.
    id: 'verify_flow--malformed-job-reply-is-a-failure',
    tag: 'none',
    script: (c) => {
      c.p.scriptRust('steaminstall_verify', { status: 'verified' })
    }
  },
  {
    // Stop pressed while the job ran and the job finished anyway: the cancel follows the job entry, the follow-ups run,
    // and the run still reports cancelled.
    id: 'verify_flow--abort-raced-a-finished-job-still-reports-cancelled',
    tag: 'stop-mid-install',
    script: (c) => {
      c.p.scriptRust('steaminstall_verify', () => {
        c.cancel()
        return { status: 'done' }
      })
    }
  },
  {
    // A SteamStub exe: the follow-ups' DRM tail writes the mode verdict and prefetches the DRM downloads after the verify.
    id: 'verify_flow--steamstub-prefetches-after-the-verify',
    tag: 'verified-reinstall',
    script: scriptSteamStub
  }
]

const CASE_IDS = CASES.map((c) => c.id)

async function runCase(def: FlowCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const rig = createMaintenanceRig(p, { appId: APP_ID, title: TITLE })
    const seeded = rig.seed({
      installdir: INSTALLDIR,
      tree: def.tree ?? CLEAN_TREE,
      metadata: BRIDGE_ENTRY
    })
    const running = def.running === true
    const busy = def.busy === true
    rig.setRunning(running)
    if (busy) {
      rig.setInFlight({ promise: new Promise(() => undefined), aborted: false })
    }
    const ctx: Ctx = {
      p,
      rig,
      seeded,
      exe: join(seeded.gameDir, 'Game.exe'),
      cancel: () => rig.deps.aborts.call(APP_ID)
    }
    scriptHealthyVerify(ctx)
    def.script?.(ctx)

    const steps: GoldenStep[] = []
    let result: { execResult: unknown } | { threw: string }
    try {
      result = {
        execResult: await verifyBridgeGame(
          rig.steamGame as unknown as SteamGameHandle
        )
      }
    } catch (error) {
      result = { threw: error instanceof Error ? error.message : String(error) }
    }
    steps.push(
      recordStep(
        p,
        'verifyBridgeGame',
        { appId: APP_ID, running, busy },
        { ...result, metadataEntry: rig.metadataEntry() }
      )
    )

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

describe('steam bridge oracle: verify_flow', () => {
  beforeAll(async () => {
    await initMaintenanceI18n(LOCALES_DIR)
  })

  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, VERIFY_FLOW_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, VERIFY_FLOW_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, VERIFY_FLOW_FLOOR)
  })
})
