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
 * records the rest of the family through the same rig.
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
const UPDATE_FLOW_FLOOR = 2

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
      updateState: STALE_STATE
    })
    rig.setRunning(def.running)
    const steps: GoldenStep[] = []
    const unattended = false
    const ctx: Ctx = {
      p,
      rig,
      seeded,
      exe: join(seeded.gameDir, 'Game.exe'),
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
