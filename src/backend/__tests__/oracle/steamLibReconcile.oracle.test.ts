/**
 * The reconcile oracle (89-05, D-13, D-17, D-25): how the TypeScript reconciles the Steam library
 * with what is on disk at boot and on window focus, recorded before any Rust owner code exists. The
 * Rust owner reproduces it (89-09 runs one shared reconcile at READY), and 90.2's crash and boot gate
 * item traces back to these cases, so each one localises a single behaviour.
 *
 * The code under test is the real one:
 *   - `refreshInstallState`        the focus reconcile: the native, bottle and bridge install maps
 *                                  (`steamfiles_scan_acfs`) diffed against every library entry; only a
 *                                  flip, a stale version or a stale path persists and pushes,
 *   - `restoreLocalSteamLibrary`   the cached library into the Map (a push each), then the reconcile,
 *   - `SteamLibraryManager.init()` the boot: the art-URL migration (`migrateStaleArtUrls`), the cache
 *                                  load, the resume surface. It does NOT run `refreshInstallState`.
 *
 * A6 (recorded assumption, the operator did not separately rule): today's boot runs this init() subset
 * and runs `refreshInstallState` only at the first window focus. The cases record both functions
 * separately (`init-sequence` is an init step and then a focus step) so 89-09 can run one shared
 * reconcile at READY and file the boot-time difference as a named delta.
 *
 * D-15: the bridge-bottle rows (`*-d15`) are pinned by goldens only. No live gate item covers a bridge
 * bottle, so a case here is the only thing that holds the Rust owner to the TypeScript's answer.
 *
 * The world a step runs over is data: the ACFs the three roots hold (`native`, `bottle`, `bridge`),
 * which Rust polls are live, and what the downloading scan answers. The roots are directories in the
 * fake HOME and a recorded path carries `<HOME>`; a seed path written `{native}/Game` (or `{bottle}`,
 * `{bridge}`) is that root's `common` folder, resolved when the case runs.
 *
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-20 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { join } from 'path'
import type { SteamGameInfo } from 'common/types/steam'
import {
  RUST_STEAMFILES_READ_ACF,
  RUST_STEAMFILES_READ_LIBRARY_FOLDERS,
  RUST_STEAMFILES_SCAN_ACFS,
  RUST_STEAMPOLL_ACF_SCAN_DOWNLOADING,
  RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK,
  RUST_STEAMPOLL_MAC_ARCH_VERDICT,
  RUST_STEAMPOLL_STATUS
} from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import type { SteamMetadataCacheEntry } from 'backend/storeManagers/steam/stores'
import type { ScannedAcf } from 'backend/storeManagers/steam/localFiles/steamFilesTypes'
import { getBottleSteamappsDir } from 'backend/storeManagers/steam/bottle'
import { DEFAULT_STEAM_BOTTLE_NAME } from 'backend/storeManagers/steam/constants'
import SteamLibraryManager from 'backend/storeManagers/steam/library'
import { restoreLocalSteamLibrary } from 'backend/storeManagers/steam/library/localLibrary'
import { refreshInstallState } from 'backend/storeManagers/steam/library/refresh'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import {
  GATE_TAGS,
  PINNED_NOW_MS,
  assertManifest,
  expectEmptyCasesToFail,
  normalisePaths,
  plain,
  recordFiles,
  seedSteamLibraryState,
  steamLibGoldenMode,
  syncManifest,
  withSteamLibOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type OraclePlatform,
  type SteamLibOracleProfile,
  type SteamLibSeed
} from 'backend/testUtils/steamLibOracle/harness'

const SLICE = 'reconcile'
const MODE = steamLibGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const RECONCILE_FLOOR = 21

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

const APP = '1000'
const OTHER = '2000'
const SCANNED = '3000'
/** An app on the bridge allowlist, so `isBridgeAuthoritativeForInstallState` can answer true. */
const BRIDGE_APP = '206060'

/** The bundled legacy shared bridge bottle (`DEFAULT_BRIDGE_BOTTLE_NAME`). */
const LEGACY_BRIDGE_BOTTLE = 'GameLibSteamBridge'

/** One ACF on disk, as the scan reports it. Plain data, so the golden can rebuild it. */
interface AcfSpec {
  appId: string
  installdir: string
  sizeOnDisk: string
  buildid: string | null
  stateFlags: number
}

/** What the three roots hold and which Rust answers are live while a step runs. */
interface World {
  /** ACFs in the native library's `steamapps`. */
  native?: AcfSpec[]
  /** ACFs in the Steam bottle's `steamapps`; present (even empty) means the bottle is provisioned. */
  bottle?: AcfSpec[]
  /** ACFs in the legacy bridge bottle's `steamapps`; present means the bottle is ready. */
  bridge?: AcfSpec[]
  /** appIds with a live Rust install poll (`steampoll_status`). */
  livePolls?: string[]
  /** What `steampoll_acf_scan_downloading` answers (the boot's downloading scan). */
  scanDownloading?: string[]
  /** `steamfiles_scan_acfs` is left unscripted, so it rejects by name (a timeout, a shell restart). */
  scanUnavailable?: boolean
}

type Op =
  | { op: 'refreshInstallState' }
  | { op: 'restoreLocalSteamLibrary'; pushAll?: boolean }
  | { op: 'init' }

interface ReconcileStep {
  /** The world for this step; absent keeps the previous step's (or the case's) world. */
  world?: World
  op: Op
}

interface ReconcileCase {
  id: string
  /** The 90-CONTEXT D-12 gate item the case localises, or `none` (D-14). */
  tag: GateTag
  seed: SteamLibSeed
  platform?: OraclePlatform
  /** The Map starts empty and only the persisted store holds the library (a boot). */
  mapEmpty?: boolean
  world: World
  steps: ReconcileStep[]
}

function owned(
  appId: string,
  overrides: Partial<SteamGameInfo> = {}
): SteamGameInfo {
  return {
    runner: 'steam',
    app_name: appId,
    title: `Test Game ${appId}`,
    art_cover: '',
    art_square: '',
    is_installed: false,
    install: {},
    canRunOffline: false,
    ...overrides
  }
}

/** An entry installed under `root` (`{native}`, `{bottle}` or `{bridge}`), as a reconcile writes it. */
function installedUnder(
  appId: string,
  root: '{native}' | '{bottle}' | '{bridge}',
  overrides: { version?: string; platform?: 'Mac' | 'Windows' | 'linux' } = {}
): SteamGameInfo {
  return owned(appId, {
    is_installed: true,
    install: {
      install_path: `${root}/TestGame`,
      install_size: '1 MiB',
      platform: overrides.platform ?? (root === '{native}' ? 'Mac' : 'Windows'),
      version: overrides.version ?? '100'
    }
  })
}

const acf = (appId: string, overrides: Partial<AcfSpec> = {}): AcfSpec => ({
  appId,
  installdir: 'TestGame',
  sizeOnDisk: '1048576',
  buildid: '100',
  stateFlags: 4,
  ...overrides
})

function seedOf(
  games: SteamGameInfo[],
  extra: Partial<SteamLibSeed> = {}
): SteamLibSeed {
  return { library: games, syncedAt: PINNED_NOW_MS - 60_000, ...extra }
}

function meta(
  extra: Partial<SteamMetadataCacheEntry> = {}
): SteamMetadataCacheEntry {
  return { art_cover: '', art_square: '', extra: { reqs: [] }, ...extra }
}

const focus: ReconcileStep = { op: { op: 'refreshInstallState' } }
const boot: ReconcileStep = { op: { op: 'init' } }

function caseOf(
  id: string,
  seed: SteamLibSeed,
  world: World,
  steps: ReconcileStep[],
  extra: Partial<Pick<ReconcileCase, 'tag' | 'platform' | 'mapEmpty'>> = {}
): ReconcileCase {
  return {
    id: `reconcile--${id}`,
    tag: extra.tag ?? 'none',
    seed,
    ...(extra.platform ? { platform: extra.platform } : {}),
    ...(extra.mapEmpty ? { mapEmpty: true } : {}),
    world,
    steps
  }
}

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

const STALE_ART = 'https://example.invalid/apps/1000/capsule_616x353.jpg'
const NEW_ART = 'https://example.invalid/apps/1000/library_600x900.jpg'

function reconcileCases(): ReconcileCase[] {
  const CRASH: GateTag = 'crash-boot-reconcile'
  return [
    // The flip to installed: the native ACF is fully installed and the entry says otherwise. The
    // arch-check backstop (steampoll_mac_arch_verdict) follows on a native Mac flip with no live poll.
    caseOf(
      'flipped-to-installed',
      seedOf([owned(APP)]),
      { native: [acf(APP)] },
      [focus],
      { tag: CRASH }
    ),
    caseOf(
      'flipped-to-installed-live-poll',
      seedOf([owned(APP)]),
      { native: [acf(APP)], livePolls: [APP] },
      [focus]
    ),
    caseOf(
      'flipped-to-installed-linux-host',
      seedOf([owned(APP)]),
      { native: [acf(APP)] },
      [focus],
      { platform: 'linux' }
    ),
    // The flip to not installed: removed outside GameLib, no manifest left anywhere.
    caseOf(
      'flipped-to-uninstalled',
      seedOf([installedUnder(APP, '{native}')]),
      { native: [] },
      [focus],
      { tag: CRASH }
    ),
    // A Steam update changes the buildid without flipping is_installed.
    caseOf(
      'version-stale',
      seedOf([installedUnder(APP, '{native}', { version: '100' })]),
      { native: [acf(APP, { buildid: '200' })] },
      [focus],
      { tag: 'update-badge' }
    ),
    // A game moved: the same buildid and installed flag, a different installdir.
    caseOf(
      'path-stale',
      seedOf([installedUnder(APP, '{native}')]),
      { native: [acf(APP, { installdir: 'MovedGame' })] },
      [focus],
      { tag: CRASH }
    ),
    // D-15: a bridge-eligible title reconciles ONLY against the bridge map. The stale native copy
    // does not satisfy is_installed, so the entry flips to not installed.
    caseOf(
      'bridge-authoritative-d15-native-copy-ignored',
      seedOf([installedUnder(BRIDGE_APP, '{native}')], {
        metadata: { [BRIDGE_APP]: meta({ mac_arch: '32' }) }
      }),
      { native: [acf(BRIDGE_APP)], bridge: [] },
      [focus],
      { tag: 'mac-steam-managed' }
    ),
    // D-15: the bridge copy wins over a native one, and the install reads Windows.
    caseOf(
      'bridge-authoritative-d15-bridge-copy-wins',
      seedOf([installedUnder(BRIDGE_APP, '{native}')], {
        metadata: { [BRIDGE_APP]: meta({ mac_arch: '32' }) }
      }),
      { native: [acf(BRIDGE_APP)], bridge: [acf(BRIDGE_APP)] },
      [focus],
      { tag: 'mac-steam-managed' }
    ),
    // D-15: the Phase 17 bottle is a source only when the native scan found nothing for the app.
    caseOf(
      'bottle-source-d15',
      seedOf([owned(APP)]),
      { native: [], bottle: [acf(APP)] },
      [focus]
    ),
    caseOf(
      'native-wins-over-bottle-d15',
      seedOf([owned(APP)]),
      { native: [acf(APP, { installdir: 'NativeGame' })], bottle: [acf(APP)] },
      [focus]
    ),
    // D-15: a copy in the legacy bridge bottle, for a title that is not bridge-authoritative.
    caseOf(
      'bridge-source-d15',
      seedOf([owned(APP)]),
      { native: [], bridge: [acf(APP)] },
      [focus],
      { tag: 'mac-steam-managed' }
    ),
    // A kill mid-download of a new install leaves an ACF at StateFlags 1026 and no entry flag: the
    // boot surfaces it as resumable, and the focus reconcile leaves it alone.
    caseOf(
      'crash-mid-install-incomplete',
      seedOf([owned(APP)]),
      {
        native: [acf(APP, { stateFlags: 1026, buildid: null })],
        scanDownloading: [APP]
      },
      [boot, focus],
      { tag: CRASH, mapEmpty: true }
    ),
    // A kill mid-update of an installed game: the boot marks it resumable (still installed), then the
    // focus reconcile finds no fully installed manifest and flips it, replacing the install with {}.
    caseOf(
      'crash-mid-update-incomplete',
      seedOf([installedUnder(APP, '{native}')]),
      {
        native: [acf(APP, { stateFlags: 1026 })],
        scanDownloading: [APP]
      },
      [boot, focus],
      { tag: CRASH, mapEmpty: true }
    ),
    // The second pass over an unchanged disk writes nothing and pushes nothing.
    caseOf(
      'idempotent-second-run',
      seedOf([owned(APP)]),
      { native: [acf(APP)], livePolls: [APP] },
      [focus, focus],
      { tag: CRASH }
    ),
    // restoreLocalSteamLibrary: the persisted library into an empty Map (a push each), then the
    // reconcile flips what changed on disk.
    caseOf(
      'restore-local-library',
      seedOf([owned(APP), installedUnder(OTHER, '{native}')]),
      { native: [acf(APP)], livePolls: [APP] },
      [{ op: { op: 'restoreLocalSteamLibrary' } }],
      { tag: CRASH, mapEmpty: true }
    ),
    // A non-empty Map is pushed whole only on request, then reconciled.
    caseOf(
      'restore-local-library-push-all',
      seedOf([owned(APP), owned(OTHER)]),
      { native: [] },
      [{ op: { op: 'restoreLocalSteamLibrary', pushAll: true } }]
    ),
    // migrateStaleArtUrls: the old landscape capsule URL is rewritten in the metadata cache and the
    // persisted library before the cache loads, and the rewrite persists.
    caseOf(
      'art-url-rewrite',
      seedOf([owned(APP, { art_square: STALE_ART }), owned(OTHER)], {
        metadata: { [APP]: meta({ art_square: STALE_ART }) }
      }),
      { native: [], scanDownloading: [] },
      [boot],
      { mapEmpty: true }
    ),
    caseOf(
      'art-url-rewrite-idempotent',
      seedOf([owned(APP, { art_square: STALE_ART })], {
        metadata: { [APP]: meta({ art_square: STALE_ART }) }
      }),
      { native: [], scanDownloading: [] },
      [boot, boot],
      { mapEmpty: true }
    ),
    caseOf(
      'art-url-already-migrated',
      seedOf([owned(APP, { art_square: NEW_ART })], {
        metadata: { [APP]: meta({ art_square: NEW_ART }) }
      }),
      { native: [], scanDownloading: [] },
      [boot],
      { mapEmpty: true }
    ),
    // The whole boot over a seeded store and roots, then the first focus. init() loads the cache and
    // surfaces a download, and does NOT reconcile install state: the stale installed entry stays
    // installed until the focus step flips it (the A6 delta 89-09 files).
    caseOf(
      'init-sequence',
      seedOf([
        installedUnder(APP, '{native}'),
        installedUnder(OTHER, '{native}'),
        owned(SCANNED)
      ]),
      {
        native: [acf(APP), acf(SCANNED, { stateFlags: 1026, buildid: null })],
        scanDownloading: [SCANNED]
      },
      [boot, focus],
      { tag: CRASH, mapEmpty: true }
    ),
    // WR-01 (75 review): a manifest scan that rejects says nothing about what is installed, so the
    // reconcile skips instead of persisting every installed title as not installed.
    caseOf(
      'scan-unavailable-skips-reconcile',
      seedOf([installedUnder(APP, '{native}')]),
      { native: [], scanUnavailable: true },
      [focus],
      { tag: CRASH }
    )
  ]
}

const CASES: ReconcileCase[] = reconcileCases()

// ---------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------

/**
 * The deps a case runs over: the profile's, with the home inside the profile (so the bottle and
 * bridge roots are real directories there), the Steam bottle helper over that home, and the
 * notification service recording (`notification:show` in `emits`).
 */
function depsFor(p: SteamLibOracleProfile): ManagerDeps {
  const paths = { ...p.deps.paths, userHome: p.home }
  return {
    ...p.deps,
    paths,
    steamBottle: createTestSteamBottle({
      stores: p.deps.stores,
      config: p.deps.config,
      paths: { userHome: p.home }
    }),
    notifications: {
      show: (options: { title?: string; body?: string }) => {
        p.emits.push({ channel: 'notification:show', args: [plain(options)] })
      }
    }
  } as ManagerDeps
}

/** The three `steamapps` roots of a case, and where a seed's `{native}` style token points. */
interface Roots {
  native: string
  bottle: string
  bridge: string
}

/**
 * The default bottle names, not `getSteamBottleSettings()`: resolving the bottle root through the
 * settings getter persists `wineVersion` to `steam_store/config`, and that write must land inside the
 * step that reconciles (as it does at a real focus), not in the case's setup.
 */
function rootsOf(deps: ManagerDeps, home: string): Roots {
  return {
    native: join(home, 'steam-lib', 'steamapps'),
    bottle: getBottleSteamappsDir(deps.paths, DEFAULT_STEAM_BOTTLE_NAME),
    bridge: getBottleSteamappsDir(deps.paths, LEGACY_BRIDGE_BOTTLE)
  }
}

/** Replaces `{native}`, `{bottle}` and `{bridge}` in any string of `value` with that root's `common`. */
function fill<T>(value: T, roots: Roots): T {
  const text = JSON.stringify(value)
    .split('{native}')
    .join(join(roots.native, 'common'))
    .split('{bottle}')
    .join(join(roots.bottle, 'common'))
    .split('{bridge}')
    .join(join(roots.bridge, 'common'))
  return JSON.parse(text) as T
}

function scanRecords(specs: AcfSpec[], steamappsDir: string): ScannedAcf[] {
  return specs.map((s) => ({
    steamappsDir,
    fileName: `appmanifest_${s.appId}.acf`,
    record: {
      appid: s.appId,
      name: `Test Game ${s.appId}`,
      installdir: s.installdir,
      stateFlags: s.stateFlags,
      stateFlagsRaw: String(s.stateFlags),
      sizeOnDisk: s.sizeOnDisk,
      buildid: s.buildid,
      lastOwner: null,
      bytesDownloaded: null,
      bytesToDownload: null,
      bytesStaged: null,
      bytesToStage: null,
      targetBuildId: null,
      scheduledAutoUpdate: null,
      betaKey: null,
      installedDepots: []
    }
  }))
}

/** Provisions the bottle and the bridge bottle on disk the way the readiness checks look for them. */
function provision(
  p: SteamLibOracleProfile,
  roots: Roots,
  worlds: World[]
): void {
  if (worlds.some((w) => w.bottle !== undefined)) {
    const dir = join(
      p.home,
      'Library/Application Support/CrossOver/Bottles',
      DEFAULT_STEAM_BOTTLE_NAME
    )
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, 'cxbottle.conf'), '[Bottle]\n')
    mkdirSync(roots.bottle, { recursive: true })
  }
  if (worlds.some((w) => w.bridge !== undefined)) {
    const dir = join(
      p.home,
      'Library/Application Support/CrossOver/Bottles',
      LEGACY_BRIDGE_BOTTLE
    )
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, 'cxbottle.conf'), '[Bottle]\n')
    mkdirSync(roots.bridge, { recursive: true })
    // The bridge owner of an appId is decided by the manifest on disk (findBridgeInstallBottle).
    for (const w of worlds) {
      for (const s of w.bridge ?? []) {
        writeFileSync(
          join(roots.bridge, `appmanifest_${s.appId}.acf`),
          '"AppState"\n{\n}\n'
        )
      }
    }
  }
}

function scriptWorld(
  p: SteamLibOracleProfile,
  roots: Roots,
  world: () => World
): void {
  p.scriptRust(RUST_STEAMFILES_READ_LIBRARY_FOLDERS, {
    exists: true,
    parsed: true,
    readError: null,
    paths: [join(roots.native, '..')]
  })
  p.scriptRust(RUST_STEAMFILES_READ_ACF, {
    exists: false,
    parsed: false,
    readError: null,
    record: null
  })
  p.scriptRust(RUST_STEAMPOLL_MAC_ARCH_VERDICT, null)
  p.scriptRust(RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK, false)
  p.scriptRust(RUST_STEAMPOLL_STATUS, () => ({
    installs: (world().livePolls ?? []).map((appId) => ({
      appId,
      delegatedToSteamClient: false,
      awaitingUpdate: false
    })),
    uninstalls: []
  }))
  p.scriptRust(RUST_STEAMPOLL_ACF_SCAN_DOWNLOADING, () => [
    ...(world().scanDownloading ?? [])
  ])
  if (!world().scanUnavailable) {
    p.scriptRust(RUST_STEAMFILES_SCAN_ACFS, (args: unknown[]) => {
      const { steamappsDirs } = args[0] as { steamappsDirs: string[] }
      const w = world()
      const records = steamappsDirs.flatMap((dir) => {
        if (dir === roots.native) return scanRecords(w.native ?? [], dir)
        if (dir === roots.bottle) return scanRecords(w.bottle ?? [], dir)
        if (dir === roots.bridge) return scanRecords(w.bridge ?? [], dir)
        return []
      })
      return { records, skipped: [], missingDirs: [] }
    })
  }
}

/** Lets fire-and-forget work (the arch-check backstop) run to its first await. */
async function settle(): Promise<void> {
  for (let i = 0; i < 5; i++) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

async function applyOp(deps: ManagerDeps, op: Op): Promise<unknown> {
  switch (op.op) {
    case 'refreshInstallState':
      await refreshInstallState(deps)
      return null
    case 'restoreLocalSteamLibrary':
      return restoreLocalSteamLibrary(
        deps,
        op.pushAll ? { pushAll: true } : undefined
      )
    case 'init':
      await new SteamLibraryManager(deps).init()
      return null
  }
}

async function runReconcileCase(c: ReconcileCase): Promise<unknown> {
  return withSteamLibOracleProfile(
    async (p: SteamLibOracleProfile) => {
      const deps = depsFor(p)
      deps.config.setSetting('defaultSteamPath', join(p.home, 'Steam'), {
        configStore: deps.stores.kvs.configStore
      })
      mkdirSync(join(p.home, 'Steam'), { recursive: true })

      const worlds = [c.world, ...c.steps.map((s) => s.world ?? c.world)]
      const roots = rootsOf(deps, p.home)
      mkdirSync(roots.native, { recursive: true })
      provision(p, roots, worlds)

      let current = c.world
      scriptWorld(p, roots, () => current)

      const seed = fill(c.seed, roots)
      seedSteamLibraryState(deps, seed)
      const live = steamLibraryTestHandle(deps.steamSession.libraryState)
      if (c.mapEmpty) live.clear()
      p.takeRecorded()

      const steps: unknown[] = []
      for (const step of c.steps) {
        current = step.world ?? current
        const reply = await applyOp(deps, step.op)
        await settle()
        const { emits, rust, storeWrites } = p.takeRecorded()
        steps.push({
          input: { op: step.op, world: current },
          libraryAfter: plain([...live.values()]),
          emits,
          reply: plain(reply),
          rust,
          storeWrites,
          ...recordFiles(p.userData, p.home)
        })
      }
      return normalisePaths(
        {
          tag: c.tag,
          seed,
          mapEmpty: !!c.mapEmpty,
          steps
        },
        p.home
      )
    },
    { platform: c.platform }
  )
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

interface RecordedStep {
  libraryAfter: SteamGameInfo[]
  emits: { channel: string; args: unknown[] }[]
  reply: unknown
  rust: { channel: string; args: unknown[] }[]
  storeWrites: { store: string; op: string; key?: string }[]
  fileSha256: Record<string, string | null>
}

async function recordedOf(id: string): Promise<RecordedStep[]> {
  const c = CASES.find((x) => x.id === `reconcile--${id}`)
  expect(c).toBeDefined()
  return (
    (await runReconcileCase(c as ReconcileCase)) as { steps: RecordedStep[] }
  ).steps
}

const entryOf = (
  step: RecordedStep,
  appId: string
): SteamGameInfo | undefined =>
  step.libraryAfter.find((g) => g.app_name === appId)

/** The value writes (not the `__timestamp.` bookkeeping frames) a step made to one store. */
const valueWrites = (step: RecordedStep, store: string) =>
  step.storeWrites.filter(
    (w) => w.store === store && !w.key?.startsWith('__timestamp.')
  )

const pushes = (step: RecordedStep): string[] =>
  step.emits
    .filter((e) => e.channel === 'pushGameToLibrary')
    .map((e) => (e.args[0] as SteamGameInfo).app_name)

const scans = (step: RecordedStep): number =>
  step.rust.filter((r) => r.channel === RUST_STEAMFILES_SCAN_ACFS).length

describe('steam reconcile oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareGolden(SLICE, c.id, await runReconcileCase(c), MODE)
  })

  it('has a case list at or above the floor, one golden per case, and a manifest that agrees', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, RECONCILE_FLOOR, MODE)
    assertManifest(SLICE, ids, RECONCILE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(SLICE, RECONCILE_FLOOR)
  })

  it('tags every case with a D-12 gate item or none', () => {
    for (const c of CASES) expect(GATE_TAGS).toContain(c.tag)
  })

  it('tags each crash, init and flip case crash-boot-reconcile', () => {
    for (const c of CASES) {
      const crashOrBoot =
        c.id.includes('crash-') ||
        c.id.includes('init-sequence') ||
        c.id.includes('flipped-to-installed') ||
        c.id.includes('flipped-to-uninstalled')
      if (crashOrBoot && c.id.includes('live-poll')) continue
      if (crashOrBoot && c.id.includes('linux-host')) continue
      if (crashOrBoot)
        expect([c.id, c.tag]).toEqual([c.id, 'crash-boot-reconcile'])
    }
  })

  it('names the D-15 note on every bridge and bottle case', () => {
    for (const c of CASES) {
      if (c.world.bridge !== undefined || c.world.bottle !== undefined) {
        expect(c.id).toContain('-d15')
      }
    }
  })

  it('flips an entry to installed and to not installed, persisting and pushing each once', async () => {
    const [on] = await recordedOf('flipped-to-installed')
    expect(entryOf(on as RecordedStep, APP)?.is_installed).toBe(true)
    expect(entryOf(on as RecordedStep, APP)?.install.platform).toBe('Mac')
    expect(
      valueWrites(on as RecordedStep, 'store_cache/steam_library')
    ).toHaveLength(1)
    expect(pushes(on as RecordedStep)).toEqual([APP])
    const [off] = await recordedOf('flipped-to-uninstalled')
    expect(entryOf(off as RecordedStep, APP)?.is_installed).toBe(false)
    expect(entryOf(off as RecordedStep, APP)?.install).toEqual({})
    expect(
      valueWrites(off as RecordedStep, 'store_cache/steam_library')
    ).toHaveLength(1)
  })

  it('asks for the arch check on a native Mac flip only when no poll is live', async () => {
    const verdictCalls = (s: RecordedStep) =>
      s.rust.filter((r) => r.channel === RUST_STEAMPOLL_MAC_ARCH_VERDICT).length
    const [flip] = await recordedOf('flipped-to-installed')
    expect(verdictCalls(flip as RecordedStep)).toBe(1)
    const [live] = await recordedOf('flipped-to-installed-live-poll')
    expect(verdictCalls(live as RecordedStep)).toBe(0)
    const [linux] = await recordedOf('flipped-to-installed-linux-host')
    expect(verdictCalls(linux as RecordedStep)).toBe(0)
    expect(entryOf(linux as RecordedStep, APP)?.install.platform).toBe('linux')
  })

  it('updates only the version, or only the path, of an entry that did not flip', async () => {
    const [version] = await recordedOf('version-stale')
    expect(entryOf(version as RecordedStep, APP)?.install.version).toBe('200')
    const [path] = await recordedOf('path-stale')
    expect(entryOf(path as RecordedStep, APP)?.install.install_path).toMatch(
      /MovedGame$/
    )
  })

  it('lets the bridge copy win for a bridge-authoritative title and ignores a native one', async () => {
    const [ignored] = await recordedOf(
      'bridge-authoritative-d15-native-copy-ignored'
    )
    expect(entryOf(ignored as RecordedStep, BRIDGE_APP)?.is_installed).toBe(
      false
    )
    const [wins] = await recordedOf('bridge-authoritative-d15-bridge-copy-wins')
    expect(entryOf(wins as RecordedStep, BRIDGE_APP)?.is_installed).toBe(true)
    expect(entryOf(wins as RecordedStep, BRIDGE_APP)?.install.platform).toBe(
      'Windows'
    )
    expect(
      entryOf(wins as RecordedStep, BRIDGE_APP)?.install.install_path
    ).toContain('GameLibSteamBridge')
  })

  it('reads a bottle copy and a bridge copy as Windows installs, and the native one wins over the bottle', async () => {
    const [bottle] = await recordedOf('bottle-source-d15')
    expect(entryOf(bottle as RecordedStep, APP)?.install.platform).toBe(
      'Windows'
    )
    const [bridge] = await recordedOf('bridge-source-d15')
    expect(entryOf(bridge as RecordedStep, APP)?.install.platform).toBe(
      'Windows'
    )
    const [both] = await recordedOf('native-wins-over-bottle-d15')
    expect(entryOf(both as RecordedStep, APP)?.install.platform).toBe('Mac')
    expect(entryOf(both as RecordedStep, APP)?.install.install_path).toMatch(
      /NativeGame$/
    )
  })

  it('surfaces a crashed install at boot and leaves it to the focus reconcile', async () => {
    const [bootStep, focusStep] = await recordedOf(
      'crash-mid-install-incomplete'
    )
    expect(
      entryOf(bootStep as RecordedStep, APP)?.install.steamResumePending
    ).toBe(true)
    expect(
      entryOf(focusStep as RecordedStep, APP)?.install.steamResumePending
    ).toBe(true)
    expect(focusStep?.storeWrites).toEqual([])
    const [updBoot, updFocus] = await recordedOf('crash-mid-update-incomplete')
    expect(entryOf(updBoot as RecordedStep, APP)?.is_installed).toBe(true)
    expect(
      entryOf(updBoot as RecordedStep, APP)?.install.steamResumePending
    ).toBe(true)
    // The flip replaces the install with {}: the resumable marker goes with it.
    expect(entryOf(updFocus as RecordedStep, APP)?.install).toEqual({})
  })

  it('records no emit and no write on the second pass over an unchanged disk', async () => {
    const [first, second] = await recordedOf('idempotent-second-run')
    expect(pushes(first as RecordedStep)).toEqual([APP])
    expect(second?.emits).toEqual([])
    expect(second?.storeWrites).toEqual([])
    expect(second?.fileSha256).toEqual(first?.fileSha256)
    expect(scans(second as RecordedStep)).toBeGreaterThan(0)
  })

  it('seeds the Map from the cache with a push each and then reconciles', async () => {
    const [step] = await recordedOf('restore-local-library')
    expect(step?.reply).toEqual({ seeded: 2 })
    expect(pushes(step as RecordedStep).slice(0, 2)).toEqual([APP, OTHER])
    const [all] = await recordedOf('restore-local-library-push-all')
    expect(pushes(all as RecordedStep)).toEqual([APP, OTHER])
  })

  it('rewrites the stale capsule art URL once, in both caches, and not again', async () => {
    const [once] = await recordedOf('art-url-rewrite')
    expect(entryOf(once as RecordedStep, APP)?.art_square).toBe(NEW_ART)
    expect(
      valueWrites(once as RecordedStep, 'store_cache/steam_library')
    ).toHaveLength(1)
    expect(
      valueWrites(once as RecordedStep, 'store_cache/steam_metadata')
    ).toHaveLength(1)
    const [first, second] = await recordedOf('art-url-rewrite-idempotent')
    expect(
      valueWrites(first as RecordedStep, 'store_cache/steam_library')
    ).toHaveLength(1)
    expect(second?.storeWrites).toEqual([])
    const [done] = await recordedOf('art-url-already-migrated')
    expect(done?.storeWrites).toEqual([])
  })

  it('runs init() without refreshInstallState: no ACF scan, and the stale entry stays installed until the focus', async () => {
    const [bootStep, focusStep] = await recordedOf('init-sequence')
    expect(scans(bootStep as RecordedStep)).toBe(0)
    expect(entryOf(bootStep as RecordedStep, OTHER)?.is_installed).toBe(true)
    expect(
      entryOf(bootStep as RecordedStep, SCANNED)?.install.steamResumePending
    ).toBe(true)
    expect(scans(focusStep as RecordedStep)).toBeGreaterThan(0)
    expect(entryOf(focusStep as RecordedStep, OTHER)?.is_installed).toBe(false)
  })

  it('skips the whole reconcile when the manifest scan rejects', async () => {
    const [step] = await recordedOf('scan-unavailable-skips-reconcile')
    expect(entryOf(step as RecordedStep, APP)?.is_installed).toBe(true)
    expect(step?.storeWrites).toEqual([])
    expect(step?.emits).toEqual([])
  })
})
