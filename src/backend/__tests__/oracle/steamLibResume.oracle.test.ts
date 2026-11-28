/**
 * The resume-breadcrumb oracle (89-05, D-17, D-25): how the TypeScript writes, clears and surfaces
 * the install-start breadcrumb, recorded before any Rust owner code exists.
 *
 * The code under test is the real one:
 *   - `markSteamNativeInstallStarted`   writes the breadcrumb and persists INSIDE the call (the
 *                                       260821-rb5 crash rule: a kill a microsecond later finds it),
 *   - `clearSteamResumeBreadcrumb`      strips it, persists and pushes,
 *   - `markSteamInstallIncomplete`      marks an entry incomplete and resumable, persists and pushes,
 *   - `resumeInterruptedSteamInstall`   clears `steamResumePending` with a push and NO persist (the
 *                                       D-20 quirk: the store keeps the old value until a later write),
 *   - `SteamLibraryManager.init()`      the boot surface: the cache load, the union of the ACF scan and
 *                                       the breadcrumbs, the self-heal of a breadcrumb whose app is fully
 *                                       installed on disk, and one `steam.resumeAvailable.notify` toast
 *                                       per surfaced app.
 *
 * A step records the entry after the op, the ordered emits (`pushGameToLibrary`, the notification the
 * boot raises), the scripted Rust requests, every store write (which store, which op, which key), the
 * three store files parsed and their digests, and the files as text read in the same turn the op
 * returned in (so "persist happens inside the call" is a fact of the golden, not an inference).
 *
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-20 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { mkdirSync } from 'fs'
import { join } from 'path'
import type { InstallResult } from 'common/types/game_manager'
import type { SteamGameInfo } from 'common/types/steam'
import {
  RUST_STEAMFILES_READ_ACF,
  RUST_STEAMFILES_READ_LIBRARY_FOLDERS,
  RUST_STEAMPOLL_ACF_SCAN_DOWNLOADING,
  RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK,
  RUST_STEAMPOLL_INSTALL_START
} from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import SteamLibraryManager from 'backend/storeManagers/steam/library'
import {
  clearSteamResumeBreadcrumb,
  markSteamInstallIncomplete,
  markSteamNativeInstallStarted
} from 'backend/storeManagers/steam/library/resumeBreadcrumbs'
import { resumeInterruptedSteamInstall } from 'backend/storeManagers/steam/library/resume'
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
  snapshotSteamLibFiles,
  steamLibGoldenMode,
  syncManifest,
  withSteamLibOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type SteamLibOracleProfile,
  type SteamLibSeed
} from 'backend/testUtils/steamLibOracle/harness'

const SLICE = 'resume'
const MODE = steamLibGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const RESUME_FLOOR = 14

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

const APP = '1000'
const OTHER = '2000'
const SCANNED = '3000'

interface Breadcrumb {
  targetSteamappsDir: string
  installdir: string
  installedAtStart?: boolean
}

type Op =
  | { op: 'markNativeInstallStarted'; appId: string; breadcrumb: Breadcrumb }
  | { op: 'clearSteamResumeBreadcrumb'; appId: string }
  | { op: 'markSteamInstallIncomplete'; appId: string }
  | { op: 'resumeInterruptedSteamInstall'; appId: string }
  | { op: 'init' }

interface ResumeCase {
  id: string
  /** The 90-CONTEXT D-12 gate item the case localises, or `none` (D-14). */
  tag: GateTag
  seed: SteamLibSeed
  /**
   * `steampoll_acf_scan_downloading` answers these appIds, or is left unscripted (the channel then
   * rejects by name, as a failed scan does).
   */
  scanDownloading?: string[] | 'unavailable'
  /** `steampoll_breadcrumb_installed_on_disk` answers true for these appIds, false for the rest. */
  fullyInstalledOnDisk?: string[]
  /** appIds with a live in-process native depot download. */
  inFlight?: string[]
  /** The Map starts empty and only the persisted store holds the library (a boot). */
  mapEmpty?: boolean
  /** The app whose entry each step records after the op. */
  watch: string
  op: Op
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

const NATIVE_INSTALLED = {
  is_installed: true,
  install: {
    install_path: '/fake/steam/steamapps/common/TestGame',
    install_size: '1 MiB',
    platform: 'Mac',
    version: '100'
  }
} as const

const CRUMB_FIELDS = {
  steamResumePending: true,
  steamResumeTargetSteamappsDir: '/fake/steam/steamapps',
  steamResumeInstalldir: 'TestGame',
  steamResumeInstalledAtStart: false
} as const

/** An entry that carries the install-start breadcrumb, with its install state as given. */
function withCrumb(
  appId: string,
  overrides: Partial<SteamGameInfo> = {}
): SteamGameInfo {
  return owned(appId, {
    ...overrides,
    install: { ...overrides.install, ...CRUMB_FIELDS }
  })
}

function seedOf(
  games: SteamGameInfo[],
  extra: Partial<SteamLibSeed> = {}
): SteamLibSeed {
  return { library: games, syncedAt: PINNED_NOW_MS - 60_000, ...extra }
}

const CRUMB: Breadcrumb = {
  targetSteamappsDir: '/fake/steam/steamapps',
  installdir: 'TestGame',
  installedAtStart: true
}

function caseOf(
  id: string,
  seed: SteamLibSeed,
  op: Op,
  extra: Partial<Omit<ResumeCase, 'id' | 'seed' | 'op'>> = {}
): ResumeCase {
  return {
    id: `resume--${id}`,
    tag: extra.tag ?? 'none',
    seed,
    ...extra,
    watch: extra.watch ?? APP,
    op
  }
}

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

function resumeCases(): ResumeCase[] {
  const mark = (appId = APP): Op => ({
    op: 'markNativeInstallStarted',
    appId,
    breadcrumb: CRUMB
  })
  const clear = (appId = APP): Op => ({
    op: 'clearSteamResumeBreadcrumb',
    appId
  })
  const incomplete = (appId = APP): Op => ({
    op: 'markSteamInstallIncomplete',
    appId
  })
  const interrupted = (appId = APP): Op => ({
    op: 'resumeInterruptedSteamInstall',
    appId
  })
  const init: Op = { op: 'init' }

  return [
    // markSteamNativeInstallStarted: persisted inside the call; is_installed is left alone.
    caseOf(
      'mark-started-on-installed',
      seedOf([owned(APP, NATIVE_INSTALLED)]),
      mark(),
      {
        tag: 'crash-boot-reconcile'
      }
    ),
    caseOf('mark-started-on-not-installed', seedOf([owned(APP)]), mark(), {
      tag: 'crash-boot-reconcile'
    }),
    caseOf('mark-started-absent', seedOf([]), mark()),
    // clearSteamResumeBreadcrumb: the four fields go (absence is the discriminator), pending is false.
    caseOf('clear', seedOf([withCrumb(APP, NATIVE_INSTALLED)]), clear(), {
      tag: 'crash-boot-reconcile'
    }),
    caseOf('clear-absent', seedOf([]), clear()),
    caseOf(
      'clear-no-breadcrumb',
      seedOf([owned(APP, NATIVE_INSTALLED)]),
      clear()
    ),
    // markSteamInstallIncomplete: the same-session cancel.
    caseOf(
      'mark-incomplete',
      seedOf([owned(APP, NATIVE_INSTALLED)]),
      incomplete(),
      {
        tag: 'crash-boot-reconcile'
      }
    ),
    caseOf('mark-incomplete-absent', seedOf([]), incomplete()),
    // resumeInterruptedSteamInstall: the clear is a push with no persist (D-20 candidate); the
    // locate step finds no library folder holding the manifest, so only the poll start follows.
    caseOf(
      'interrupted-clear-pushes-without-persist',
      seedOf([owned(APP, { install: { ...CRUMB_FIELDS } })]),
      interrupted(),
      { tag: 'crash-boot-reconcile' }
    ),
    caseOf(
      'interrupted-not-pending-pushes-nothing',
      seedOf([owned(APP)]),
      interrupted()
    ),
    // init(): two breadcrumbs, one whose app is fully installed on disk (the scripted reply self-heals
    // it), one that surfaces: a push and one toast. Each persisted entry is pushed at the cache load.
    caseOf(
      'init-surface',
      seedOf([withCrumb(APP, NATIVE_INSTALLED), withCrumb(OTHER)]),
      init,
      {
        tag: 'crash-boot-reconcile',
        mapEmpty: true,
        scanDownloading: [],
        fullyInstalledOnDisk: [APP],
        watch: OTHER
      }
    ),
    // init(): a download the ACF scan found (no breadcrumb) is surfaced the same way.
    caseOf(
      'init-surface-acf-scan-only',
      seedOf([owned(SCANNED), owned(APP)]),
      init,
      {
        tag: 'crash-boot-reconcile',
        mapEmpty: true,
        scanDownloading: [SCANNED],
        watch: SCANNED
      }
    ),
    // init(): an appId a live in-process install owns is skipped entirely.
    caseOf('init-surface-skips-in-flight', seedOf([withCrumb(APP)]), init, {
      tag: 'crash-boot-reconcile',
      mapEmpty: true,
      scanDownloading: [APP],
      inFlight: [APP]
    }),
    // init(): a failed ACF scan never blocks the breadcrumb surface (case C leaves no ACF at all).
    caseOf('init-surface-scan-unavailable', seedOf([withCrumb(APP)]), init, {
      tag: 'crash-boot-reconcile',
      mapEmpty: true,
      scanDownloading: 'unavailable',
      fullyInstalledOnDisk: []
    })
  ]
}

const CASES: ResumeCase[] = resumeCases()

// ---------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------

/**
 * The deps a case runs over: the profile's, with the home inside the profile (so the poll roots a
 * Rust request carries are `<HOME>` paths, never a placeholder) and the notification service
 * recording (`notification:show` in `emits`).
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

/** Lets fire-and-forget work run to its first await. */
async function settle(): Promise<void> {
  for (let i = 0; i < 5; i++) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

async function applyOp(deps: ManagerDeps, op: Op): Promise<void> {
  switch (op.op) {
    case 'markNativeInstallStarted':
      markSteamNativeInstallStarted(deps, op.appId, op.breadcrumb)
      return
    case 'clearSteamResumeBreadcrumb':
      clearSteamResumeBreadcrumb(deps, op.appId)
      return
    case 'markSteamInstallIncomplete':
      markSteamInstallIncomplete(deps, op.appId)
      return
    case 'resumeInterruptedSteamInstall':
      await resumeInterruptedSteamInstall(deps, op.appId)
      return
    case 'init':
      await new SteamLibraryManager(deps).init()
      return
  }
}

async function runResumeCase(c: ResumeCase): Promise<unknown> {
  return withSteamLibOracleProfile(async (p: SteamLibOracleProfile) => {
    const deps = depsFor(p)
    deps.config.setSetting('defaultSteamPath', join(p.home, 'Steam'), {
      configStore: deps.stores.kvs.configStore
    })
    // The resume locate step (non-strict): no library folder file, so the one built-in path remains
    // and holds no manifest.
    p.scriptRust(RUST_STEAMFILES_READ_LIBRARY_FOLDERS, {
      exists: false,
      parsed: false,
      readError: null,
      paths: []
    })
    p.scriptRust(RUST_STEAMFILES_READ_ACF, {
      exists: false,
      parsed: false,
      readError: null,
      record: null
    })
    p.scriptRust(RUST_STEAMPOLL_INSTALL_START, true)
    if (c.scanDownloading !== 'unavailable') {
      const scanned = c.scanDownloading ?? []
      p.scriptRust(RUST_STEAMPOLL_ACF_SCAN_DOWNLOADING, scanned)
    }
    const onDisk = new Set(c.fullyInstalledOnDisk ?? [])
    p.scriptRust(
      RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK,
      (args: unknown[]) => onDisk.has((args[0] as { appId: string }).appId)
    )
    mkdirSync(join(p.home, 'Steam'), { recursive: true })

    seedSteamLibraryState(deps, c.seed)
    const live = steamLibraryTestHandle(deps.steamSession.libraryState)
    if (c.mapEmpty) live.clear()
    for (const appId of c.inFlight ?? []) {
      deps.steamSession.gameSession.nativeInstallsInFlight.set(appId, {
        promise: new Promise<InstallResult>(() => undefined),
        aborted: false
      })
    }
    p.takeRecorded()

    await applyOp(deps, c.op)
    // Read in the same turn the op returned in: whether the op persisted before it returned.
    const filesRightAfter = snapshotSteamLibFiles(p.userData)
    await settle()
    const { emits, rust, storeWrites } = p.takeRecorded()
    const step = {
      input: c.op,
      entryAfter: plain(live.get(c.watch)) ?? null,
      ...(c.op.op === 'init'
        ? { libraryAfter: plain([...live.values()]) }
        : {}),
      emits,
      rust,
      storeWrites,
      fileText: filesRightAfter,
      ...recordFiles(p.userData, p.home)
    }
    return normalisePaths(
      {
        tag: c.tag,
        seed: c.seed,
        mapEmpty: !!c.mapEmpty,
        steps: [step]
      },
      p.home
    )
  })
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

interface RecordedStep {
  entryAfter: SteamGameInfo | null
  libraryAfter?: SteamGameInfo[]
  emits: { channel: string; args: unknown[] }[]
  rust: { channel: string }[]
  storeWrites: { store: string; op: string; key?: string }[]
  fileText: Record<string, string | null>
  fileSha256: Record<string, string | null>
}

async function recordedOf(id: string): Promise<RecordedStep> {
  const c = CASES.find((x) => x.id === `resume--${id}`)
  expect(c).toBeDefined()
  const step = (
    (await runResumeCase(c as ResumeCase)) as { steps: RecordedStep[] }
  ).steps[0]
  expect(step).toBeDefined()
  return step as RecordedStep
}

/** The value writes (not the `__timestamp.` bookkeeping frames) a step made to one store. */
const valueWrites = (step: RecordedStep, store: string) =>
  step.storeWrites.filter(
    (w) => w.store === store && !w.key?.startsWith('__timestamp.')
  )

const channels = (step: RecordedStep): string[] =>
  step.emits.map((e) => e.channel)

describe('steam resume breadcrumb oracle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareGolden(SLICE, c.id, await runResumeCase(c), MODE)
  })

  it('has a case list at or above the floor, one golden per case, and a manifest that agrees', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, RESUME_FLOOR, MODE)
    assertManifest(SLICE, ids, RESUME_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(SLICE, RESUME_FLOOR)
  })

  it('tags every case with a D-12 gate item or none', () => {
    for (const c of CASES) expect(GATE_TAGS).toContain(c.tag)
  })

  it('persists the breadcrumb before markSteamNativeInstallStarted returns and leaves is_installed alone', async () => {
    const onInstalled = await recordedOf('mark-started-on-installed')
    expect(onInstalled.fileText.steam_library).toEqual(
      expect.stringContaining('"steamResumePending": true')
    )
    expect(onInstalled.entryAfter?.is_installed).toBe(true)
    expect(channels(onInstalled)).toEqual(['pushGameToLibrary'])
    const onNot = await recordedOf('mark-started-on-not-installed')
    expect(onNot.entryAfter?.is_installed).toBe(false)
    expect(onNot.entryAfter?.install.steamResumeInstalledAtStart).toBe(true)
  })

  it('does nothing for an absent entry or a breadcrumb that is not there', async () => {
    for (const id of [
      'mark-started-absent',
      'clear-absent',
      'clear-no-breadcrumb',
      'mark-incomplete-absent'
    ]) {
      const step = await recordedOf(id)
      expect([id, step.emits, step.storeWrites]).toEqual([id, [], []])
    }
  })

  it('strips the four breadcrumb fields by deleting them, and persists the clear', async () => {
    const step = await recordedOf('clear')
    expect(step.entryAfter?.install).toEqual({
      ...NATIVE_INSTALLED.install,
      steamResumePending: false
    })
    expect(valueWrites(step, 'store_cache/steam_library')).toHaveLength(1)
    expect(channels(step)).toEqual(['pushGameToLibrary'])
  })

  it('marks an incomplete install not installed and persists it', async () => {
    const step = await recordedOf('mark-incomplete')
    expect(step.entryAfter?.is_installed).toBe(false)
    expect(step.entryAfter?.install.steamResumePending).toBe(true)
    expect(valueWrites(step, 'store_cache/steam_library')).toHaveLength(1)
  })

  it('pushes the resume clear and writes no steam_library bytes (the D-20 quirk)', async () => {
    const step = await recordedOf('interrupted-clear-pushes-without-persist')
    expect(step.entryAfter?.install.steamResumePending).toBe(false)
    expect(channels(step)).toEqual(['pushGameToLibrary'])
    expect(valueWrites(step, 'store_cache/steam_library')).toEqual([])
    // The store still holds the pending breadcrumb the push cleared.
    expect(step.fileText.steam_library).toEqual(
      expect.stringContaining('"steamResumePending": true')
    )
    const quiet = await recordedOf('interrupted-not-pending-pushes-nothing')
    expect(channels(quiet)).toEqual([])
  })

  it('self-heals the fully installed breadcrumb and surfaces the other, one toast per surfaced app', async () => {
    const step = await recordedOf('init-surface')
    const byApp = Object.fromEntries(
      (step.libraryAfter ?? []).map((g) => [g.app_name, g])
    )
    expect(byApp[APP]?.install.steamResumePending).toBe(false)
    expect(byApp[APP]?.install.steamResumeInstalldir).toBeUndefined()
    expect(byApp[OTHER]?.install.steamResumePending).toBe(true)
    const toasts = step.emits.filter((e) => e.channel === 'notification:show')
    expect(toasts).toHaveLength(1)
    expect(toasts[0]?.args[0]).toMatchObject({ title: 'Test Game 2000' })
  })

  it('surfaces an ACF-scanned download, skips an in-flight one and surfaces despite a failed scan', async () => {
    const scanned = await recordedOf('init-surface-acf-scan-only')
    expect(scanned.entryAfter?.install.steamResumePending).toBe(true)
    expect(
      scanned.emits.filter((e) => e.channel === 'notification:show')
    ).toHaveLength(1)
    const inFlight = await recordedOf('init-surface-skips-in-flight')
    expect(
      inFlight.emits.filter((e) => e.channel === 'notification:show')
    ).toEqual([])
    const unavailable = await recordedOf('init-surface-scan-unavailable')
    expect(
      unavailable.emits.filter((e) => e.channel === 'notification:show')
    ).toHaveLength(1)
  })
})
