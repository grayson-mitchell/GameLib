/**
 * The bridge install-flow oracle (Phase 95.2-01, D-14): the golden/install_flow family the Rust
 * `gamelib-steambridge` install op is held to, call for call.
 *
 * Drives the real `installBridgeGame` (`bridgeInstallDriver.ts`) on a fresh fake HOME through the install-flow
 * rig (`installFlowRig.ts`): every Rust channel the run makes is scripted by name (an unscripted one rejects
 * by name), everything else (the status frames, the verdict writes into the real Steam metadata store, the
 * lease, the abort registry, the shared-redist adapter and the DRM prefetch's scans) is the production code.
 * One step is one `installBridgeGame` call. Its `input` holds the app id and the install args, `result`
 * holds `{ installResult, metadataEntry }` (the answer, and `steam_metadata.<appId>` after the step, or
 * null); `rust` holds the ordered calls (the lease acquire and release are TS-side and the replay strips
 * them), `emits` and `bus` hold the `gameStatusUpdate` frames and `steamBridgeSetupRequired` messages,
 * `notifies` holds the toast. The success path ends in exactly one `done` and one toast (D-03).
 *
 * Provisioning stays TypeScript (D-02): every case seeds a ready per-game bottle, so the run starts at the
 * Rust op's first step. With a ready bottle and no engine the TS decides and prepares the engine through
 * the Rust engine channels before the shared redists (`resolveInstallEngineSettings`).
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here, never from Rust); the
 * default run recomputes and compares byte for byte. Every case runs on a fresh fake HOME, with synthetic
 * ids. 95.2-04 records the rest of the family through the same rig.
 */
import i18next from 'i18next'
import Backend from 'i18next-fs-backend/cjs'
import { join } from 'path'
import type { InstallArgs } from 'common/types'
import { i18nextLanguageOptions, localeFileSegments } from 'common/languages'
import { installBridgeGame } from 'backend/storeManagers/steam/bridgeInstallDriver'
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
  createInstallFlowRig,
  type InstallFlowRig,
  type InstallFlowSeeded
} from 'backend/testUtils/steamBridgeOracle/installFlowRig'
import type { TreeEntry } from 'backend/testUtils/steamBridgeOracle/treeSpec'

// The backend jest project shadows i18next with a key-echoing mock. The toast's body is recorded as the
// text the user reads ("Installation Finished"), which the Rust replay renders through its catalog, so this
// test runs on the real i18next over the shipped en catalog.
jest.unmock('i18next')

const LOCALES_DIR = join(__dirname, '..', '..', '..', '..', 'public', 'locales')

const FAMILY = 'install_flow'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor: 95.2-01 recorded two cases, 95.2-04 the CEG dead end and every other branch.
 */
const INSTALL_FLOW_FLOOR = 23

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

/** A metadata entry the way the owner leaves one at library refresh (no `.bridge` record yet). */
const BASE_ENTRY = {
  art_cover: '',
  art_square: '',
  extra: { reqs: [] },
  platformsCaptured: true,
  mac_arch: '64',
  mac_arch_source: 'macho'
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

interface Ctx {
  p: SteamBridgeOracleProfile
  rig: InstallFlowRig
  seeded: InstallFlowSeeded
  /** The launch exe the resolver answers: the game's own `Game.exe`. */
  exe: string
  /** Runs `installBridgeGame` once and records the step. */
  install(): Promise<void>
}

interface FlowCase {
  id: string
  tag: GateTag
  /** The game tree, built under `steamapps/common/<installdir>`. */
  tree: TreeEntry[]
  /** The `steam_metadata.<appId>` entry the case starts from. */
  metadata: Record<string, unknown> | null
  /** Members merged over the install args (`path` and `platformToInstall` are always set). */
  installArgs?: Partial<InstallArgs>
  /** Scripts the case-specific Rust channels (the place answer). */
  script(c: Ctx): void
}

/** The channels every install makes, scripted the way a healthy install is answered. */
function scriptCommon(c: Ctx): void {
  const { p } = c
  p.scriptRust('steamsvc_session_acquire', {
    ok: true,
    leaseId: 1,
    steamId: '76561190000000001',
    licenses: []
  })
  p.scriptRust('steamcm_session_release', {})
  p.scriptRust('steampoll_bridge_finalized', {})
  p.scriptRust('steaminstall_install', { result: { status: 'done' } })
  p.scriptRust('steambridge_resolve_launch_exe', { exe: c.exe })
  p.scriptRust('steamlib_bridge_installed', { rev: 1, entry: null })
  p.scriptRust('steamlib_bridge_failed', {
    rev: 2,
    inFlight: false,
    aborted: false,
    bridgeFailed: false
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
}

/** The reply of a plain x64 placement (a clean verdict, no DRM signal); a case overrides what it varies. */
function placed(c: Ctx): Record<string, unknown> {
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

/** A metadata entry carrying the given `.bridge` members (a stored verdict, a user route, a DRM finding). */
function withBridge(bridge: Record<string, unknown>): Record<string, unknown> {
  return { ...BASE_ENTRY, bridge }
}

/** The `steaminstall_install` reply of the depot run. */
function depot(c: Ctx, result: Record<string, unknown>): void {
  c.p.scriptRust('steaminstall_install', { result })
}

/** The rollback channels the dead ends make: the poll stop and the own-bottle removal. */
function scriptRollback(c: Ctx, removal: Record<string, unknown>): void {
  c.p.scriptRust('steampoll_install_stop', {})
  c.p.scriptRust('engine_bottle_remove_bridge', removal)
}

/** A CEG-marked placement: what a CEG exe answers, over the plain placed reply. */
function cegPlacement(c: Ctx): Record<string, unknown> {
  return { ...placed(c), drm: { kind: 'ceg', markers: ['.bind'] } }
}

/** The DRM scans of a SteamStub-wrapped launch exe, carrying the given CEG markers. */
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

const GAME_TREE: TreeEntry[] = [
  { path: 'Game.exe', text: 'MZ' },
  { path: 'steam_api64.dll', text: 'MZ original' }
]

const CASES: FlowCase[] = [
  {
    id: 'install_flow--fresh-install-places-runs-redists-and-finishes',
    tag: 'fresh-install',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      { path: 'steam_api64.dll', text: 'MZ original' }
    ],
    // No prior `.bridge` record: the placement writes the verdict.
    metadata: BASE_ENTRY,
    script: (c) => {
      c.p.scriptRust('steambridge_place_shim', {
        status: 'placed',
        shimPath: join(c.seeded.gameDir, 'steam_api64.dll'),
        shimPaths: [join(c.seeded.gameDir, 'steam_api64.dll')],
        verdict: CLEAN_VERDICT,
        exeArch: 'x64',
        drmWrapper: 'none',
        drm: null
      })
    }
  },
  {
    id: 'install_flow--verified-reinstall-keeps-the-verdict-and-finishes',
    tag: 'verified-reinstall',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      { path: 'steam_api64.dll', text: 'MZ shim' },
      { path: 'steam_api64.dll.gamelib-orig', text: 'MZ original' }
    ],
    // A previously verified title: the scan verdict, the Steam API prescreen and the launch target are stored.
    metadata: {
      ...BASE_ENTRY,
      bridge: {
        scan: CLEAN_VERDICT,
        steamApi: 'x64',
        launchTarget: {
          executable: 'Game.exe',
          installdir: INSTALLDIR,
          workingdir: ''
        }
      }
    },
    script: (c) => {
      // The byte-identical shim is already in place: the placement carries no verdict and nothing is rewritten.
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
    // The CEG dead end (261024-br4): a CEG exe needs a Windows Steam client a bridge bottle lacks, so the
    // install records the DRM verdict, reports the fix, stops the poll, removes its own bottle, marks the
    // bridge failed and sends the setup frame. The error path ends in one `done` and no toast.
    id: 'install_flow--ceg-dead-end-removes-own-bottle',
    tag: 'ceg-dead-end',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      { path: 'steam_api64.dll', text: 'MZ original' }
    ],
    metadata: BASE_ENTRY,
    script: (c) => {
      c.p.scriptRust('steambridge_place_shim', {
        ...placed(c),
        drm: { kind: 'ceg', markers: ['.bind'] }
      })
      c.p.scriptRust('knownfix_report_detected', {})
      c.p.scriptRust('steampoll_install_stop', {})
      c.p.scriptRust('engine_bottle_remove_bridge', { outcome: 'removed' })
    }
  },
  {
    id: 'install_flow--depot-deferred-to-setup-returns-without-failing',
    tag: 'none',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    // A Steam client that was never launched: a dialog owns the next step, nothing was downloaded (261027-tot).
    script: (c) => depot(c, { status: 'done', deferredToSetup: true })
  },
  {
    id: 'install_flow--depot-abort-is-not-a-bridge-failure',
    tag: 'stop-mid-install',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    script: (c) => depot(c, { status: 'abort' })
  },
  {
    id: 'install_flow--depot-error-marks-bridge-failed',
    tag: 'none',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    script: (c) =>
      depot(c, { status: 'error', error: 'The depot download failed.' })
  },
  {
    id: 'install_flow--no-launch-exe-sends-the-setup-frame',
    tag: 'none',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    // The forced-bottle flag rides the frame (261107-lum).
    installArgs: { steamForceWindowsViaBottle: true },
    script: (c) =>
      c.p.scriptRust('steambridge_resolve_launch_exe', { exe: null })
  },
  {
    id: 'install_flow--placement-error-marks-bridge-failed',
    tag: 'none',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    script: (c) =>
      c.p.scriptRust('steambridge_place_shim', {
        status: 'error',
        error: 'The shim could not be written.'
      })
  },
  {
    id: 'install_flow--shim-not-built-x86-marks-bridge-failed',
    tag: 'none',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    // A 32-bit game with no 32-bit shim built: not the win64 dead end, so no removal and no frame.
    script: (c) =>
      c.p.scriptRust('steambridge_place_shim', {
        status: 'shim-not-built',
        arch: 'x86'
      })
  },
  {
    id: 'install_flow--win64-no-shim-removes-own-bottle',
    tag: 'none',
    tree: GAME_TREE,
    // The forced attempt is spent: the stored `userRoute` is cleared and the prescreen persisted as x64.
    metadata: withBridge({ userRoute: 'bridge' }),
    script: (c) => {
      c.p.scriptRust('steambridge_place_shim', {
        status: 'shim-not-built',
        arch: 'x64'
      })
      scriptRollback(c, { outcome: 'removed' })
    }
  },
  {
    id: 'install_flow--win64-no-shim-removal-refused-still-reports',
    tag: 'none',
    tree: GAME_TREE,
    metadata: withBridge({ userRoute: 'bridge' }),
    // A refused removal is logged and the rollback carries on: the frame is still sent.
    script: (c) => {
      c.p.scriptRust('steambridge_place_shim', {
        status: 'shim-not-built',
        arch: 'x64'
      })
      scriptRollback(c, { outcome: 'refused', reason: 'in-use' })
    }
  },
  {
    id: 'install_flow--forced-bridge-ceg-reports-and-continues',
    tag: 'none',
    tree: GAME_TREE,
    // The user forced the bridge: the CEG finding is stored and reported, and the install finishes.
    metadata: withBridge({ userRoute: 'bridge' }),
    script: (c) => {
      c.p.scriptRust('steambridge_place_shim', cegPlacement(c))
      c.p.scriptRust('knownfix_report_detected', {})
    }
  },
  {
    id: 'install_flow--drm-null-clears-a-stale-ceg-verdict',
    tag: 'none',
    tree: GAME_TREE,
    metadata: withBridge({ drm: 'ceg' }),
    // The exe parsed as a PE and is not CEG: the stale finding is cleared.
    script: (c) => c.p.scriptRust('steambridge_place_shim', placed(c))
  },
  {
    id: 'install_flow--placed-miss-persists-the-miss-and-finishes',
    tag: 'none',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    // A coverage miss is not a failure since 261023-oq7: the shim was placed, the verdict is stored.
    script: (c) =>
      c.p.scriptRust('steambridge_place_shim', {
        ...placed(c),
        status: 'placed-miss',
        verdict: {
          ...CLEAN_VERDICT,
          status: 'miss',
          missingSymbols: ['SteamAPI_SyntheticExport']
        }
      })
  },
  {
    id: 'install_flow--no-steam-api-writes-prescreen-none',
    tag: 'none',
    tree: [{ path: 'Game.exe', text: 'MZ' }],
    metadata: BASE_ENTRY,
    script: (c) =>
      c.p.scriptRust('steambridge_place_shim', {
        status: 'no-steam-api',
        verdict: CLEAN_VERDICT,
        exeArch: 'x64',
        drmWrapper: 'none',
        drm: null
      })
  },
  {
    id: 'install_flow--already-placed-without-a-record-writes-no-verdict',
    tag: 'none',
    tree: [
      { path: 'Game.exe', text: 'MZ' },
      { path: 'steam_api64.dll', text: 'MZ shim' },
      { path: 'steam_api64.dll.gamelib-orig', text: 'MZ original' }
    ],
    metadata: BASE_ENTRY,
    script: (c) =>
      c.p.scriptRust('steambridge_place_shim', {
        status: 'already-placed',
        shimPath: join(c.seeded.gameDir, 'steam_api64.dll'),
        shimPaths: [join(c.seeded.gameDir, 'steam_api64.dll')],
        exeArch: 'x64',
        drmWrapper: 'none',
        drm: null
      })
  },
  {
    id: 'install_flow--placed-upgrades-a-none-prescreen',
    tag: 'none',
    tree: GAME_TREE,
    // A stored `none` prescreen is upgraded to the arch the placement scanned (CR-04).
    metadata: withBridge({ steamApi: 'none' }),
    script: (c) => c.p.scriptRust('steambridge_place_shim', placed(c))
  },
  {
    id: 'install_flow--redist-skipped-when-the-engine-is-unavailable',
    tag: 'none',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    script: (c) => {
      c.p.scriptRust('steambridge_place_shim', placed(c))
      c.p.scriptRust('engine_decide_launch', {
        kind: 'unavailable',
        override: 'automatic',
        detail: 'no usable engine'
      })
    }
  },
  {
    id: 'install_flow--redist-rejection-is-logged-and-the-install-finishes',
    tag: 'none',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    script: (c) => {
      c.p.scriptRust('steambridge_place_shim', placed(c))
      c.p.scriptRust('steambridge_redist_install', () => {
        throw new Error('the redist run failed')
      })
    }
  },
  {
    id: 'install_flow--steamstub-prefetches-in-steamclient-layer-mode',
    tag: 'none',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    script: (c) => {
      c.p.scriptRust('steambridge_place_shim', placed(c))
      scriptSteamStub(c, [])
    }
  },
  {
    id: 'install_flow--steamstub-with-ceg-markers-still-prefetches-in-tcp-mode',
    tag: 'none',
    tree: GAME_TREE,
    // CEG reached through a forced bridge on a SteamStub exe: the mode is `tcp` and the TS still calls the prefetch.
    // That is the TS behaviour, recorded as it is (Pitfall 10); 95.2-08 records the Rust fix as a delta.
    metadata: withBridge({ userRoute: 'bridge' }),
    script: (c) => {
      c.p.scriptRust('steambridge_place_shim', cegPlacement(c))
      c.p.scriptRust('knownfix_report_detected', {})
      scriptSteamStub(c, ['.bind'])
    }
  },
  {
    id: 'install_flow--no-metadata-entry-is-fabricated-on-write',
    tag: 'none',
    tree: GAME_TREE,
    // No `steam_metadata` entry at all: the TS creates one on its first write (Pitfall 5).
    metadata: null,
    script: (c) => c.p.scriptRust('steambridge_place_shim', placed(c))
  },
  {
    id: 'install_flow--exe-outside-common-writes-no-installed-root',
    tag: 'none',
    tree: GAME_TREE,
    metadata: BASE_ENTRY,
    // A launch exe outside `steamapps/common`: no install root, so no `steamlib_bridge_installed` call.
    script: (c) => {
      c.p.scriptRust('steambridge_resolve_launch_exe', {
        exe: join(c.seeded.gameDir, '..', '..', 'OutsideCommon', 'Game.exe')
      })
      c.p.scriptRust('steambridge_place_shim', placed(c))
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

async function runCase(def: FlowCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const rig = createInstallFlowRig(p, { appId: APP_ID, title: TITLE })
    const seeded = rig.seed({
      installdir: INSTALLDIR,
      tree: def.tree,
      metadata: def.metadata
    })
    const steps: GoldenStep[] = []
    const installArgs = {
      path: join(p.home, 'Games'),
      platformToInstall: 'Windows',
      ...def.installArgs
    } as InstallArgs
    const ctx: Ctx = {
      p,
      rig,
      seeded,
      exe: join(seeded.gameDir, 'Game.exe'),
      install: async () => {
        const installResult = await installBridgeGame(
          rig.steamGame as unknown as SteamGameHandle,
          installArgs
        )
        steps.push(
          recordStep(
            p,
            'installBridgeGame',
            { appId: APP_ID, installArgs },
            { installResult, metadataEntry: rig.metadataEntry() }
          )
        )
      }
    }
    scriptCommon(ctx)
    def.script(ctx)
    await ctx.install()

    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, {
        family: FAMILY,
        case: def.id,
        tag: def.tag,
        seed: {
          config: seeded.config,
          stores: seeded.stores
        },
        steps
      }),
      MODE
    )
  })
}

describe('steam bridge oracle: install_flow', () => {
  beforeAll(async () => {
    // The default instance, because that is the one `bridgeInstallDriver.ts` calls (as the sidecar's init does).
    // eslint-disable-next-line import-x/no-named-as-default-member
    await i18next.use(Backend).init({
      initImmediate: false,
      backend: {
        allowMultiLoading: false,
        loadPath: (lng: string, namespace: string) =>
          join(LOCALES_DIR, ...localeFileSegments(lng, namespace))
      },
      debug: false,
      returnEmptyString: false,
      returnNull: false,
      fallbackLng: 'en',
      ...i18nextLanguageOptions('en'),
      ns: ['translation', 'gamelib'],
      defaultNS: 'translation'
    })
  })

  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, INSTALL_FLOW_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, INSTALL_FLOW_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, INSTALL_FLOW_FLOOR)
  })
})
