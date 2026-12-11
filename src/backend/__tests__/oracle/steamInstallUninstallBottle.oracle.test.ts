/**
 * The bottled Steam uninstall oracle (Phase 96.3-10): the `uninstall_bottle` golden family the 96.3 Rust uninstall is held to
 * (record before port, 95.3 Pitfall 1). It drives the real `uninstallBottleGameDirectly` and `requestBottleSetupForUninstall`
 * (`uninstallBottle.ts`) over a recorded `SteamGameHandle` whose library entry sits in the profile's `GameLibSteam` bottle,
 * on a fake HOME that holds the bottle's own files (`cxbottle.conf`, `steam.exe`, the manifest and the install folder).
 *
 * Nothing real runs (T-96.3-26). Every Rust call the TypeScript makes across the boundary is a scripted reply of the case
 * and an unscripted channel rejects by name and fails the case: the manifest read (`steampoll_acf_read_state`), the shared
 * installdir scan (`steampoll_acf_find_other_manifests`), the safety check and the guarded tree removal (`safety_check_removal`,
 * `safety_remove_tree`), the notice counter (`steampoll_next_notice_seq`) and the owner's uninstall observe
 * (`steamlib_uninstall_observe`, whose reply lands in the mirror). The scripted tree removal removes nothing from disk: the
 * only real file effect is the one the TypeScript has itself, the manifest `rmSync` inside the fake HOME, and that is the
 * step's `files.removed`.
 *
 * A step is `uninstall` (calls `uninstallBottleGameDirectly`) or `setupRequest` (calls `requestBottleSetupForUninstall`). Each
 * records its input, the answer (an `ExecResult`, or `{ threw }` for a rejection) and the library entry the mirror holds
 * afterwards, the ordered Rust calls with arguments and scripted replies, the frames and notices it sent, and the files
 * created and removed under the fake HOME. A case also records its seed, so a Rust replay seeds its ports from the golden
 * alone.
 *
 * `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamInstallGoldenMode,
  syncManifest,
  withSteamInstallOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import {
  createTestManagerDeps,
  createTestManagers
} from 'backend/testUtils/testServices'
import { createSteamBottle } from 'backend/storeManagers/steam/bottle'
import {
  requestBottleSetupForUninstall,
  uninstallBottleGameDirectly
} from 'backend/storeManagers/steam/uninstallBottle'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'
import type { ManagerDeps } from 'backend/services/types'
import type { GameInfo } from 'common/types'
import type { SteamGameInfo } from 'common/types/steam'
import type { SafetyRequest } from 'common/types/safety'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  getRunnerLogWriter: jest.fn().mockReturnValue({}),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'uninstall_bottle'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the floor. */
const UNINSTALL_BOTTLE_FLOOR = 14

const ID = (name: string): string => `uninstall_bottle--${name}`

/** A synthetic numeric app id (never a real one). */
const APP = '4242001'
const TITLE = 'Hoard'
const DEFAULT_INSTALLDIR = 'Hoard'

/** The `GameLibSteam` bottle inside the fake HOME, a win64 prefix, and the steamapps dir of its Steam client. */
const BOTTLE = 'Library/Application Support/CrossOver/Bottles/GameLibSteam'
const STEAM_ROOT = `${BOTTLE}/drive_c/Program Files (x86)/Steam`
const STEAMAPPS = `${STEAM_ROOT}/steamapps`

/** One install of another store, as the cross-store list the removal request carries. */
interface OtherInstall {
  runner: 'gog' | 'legendary' | 'nile'
  appName: string
  title: string
  /** `<HOME>` stands for the profile root. */
  installPath: string
}

type StepDef = { op: 'uninstall' } | { op: 'setupRequest' }

/** What a case's disk holds for the app's manifest. */
type ManifestSeed = 'file' | 'none' | 'directory'

interface UninstallCase {
  id: string
  tag: GateTag
  /** The app the handle names (default the numeric `APP`). */
  appId?: string
  /** The one folder of the install under `common/` (default `Hoard`). */
  installdir?: string
  /** The library entry's `install_path`, `<HOME>`-relative; `null` for none. Default: the installdir in the bottle. */
  entryPath?: string | null
  /** The app's manifest on disk (default `file`). */
  manifest?: ManifestSeed
  /** The manifest's `StateFlags` (default 4, fully installed). */
  flags?: number
  /** Other stores' installs (the `knownInstalls` the request carries). */
  others?: OtherInstall[]
  /** The Rust replies over `defaultRust`: a value, or a function of the request args (it may throw). */
  rust?: (w: World) => Record<string, unknown>
  steps: StepDef[]
}

/** What a case's Rust replies and files are built from. */
interface World {
  appId: string
  home: string
  installdir: string
  steamapps: string
  installRoot: string
  manifestPath: string
  /** The owner's `uninstall_observe` for a manifest that is gone: the entry is kept, marked not installed. */
  observeUninstalled(args: unknown[]): unknown
}

/** A scripted rejection of one Rust channel. */
const rejects = (message: string) => (): never => {
  throw new Error(message)
}

/** A `safety_check_removal` reply: one item per target, all with the same verdict and reason. */
const safetyItems = (
  args: unknown[],
  verdict: 'yes' | 'no' | 'unknown',
  reason: string,
  otherKey?: string
) =>
  (args[0] as SafetyRequest).targets.map((target) => ({
    id: target.id,
    verdict,
    reason,
    ...(otherKey !== undefined ? { otherKey } : {}),
    isLink: false,
    absent: false
  }))

const checkReply =
  (verdict: 'yes' | 'no' | 'unknown', reason: string, otherKey?: string) =>
  (args: unknown[]) => ({
    overall: verdict,
    items: safetyItems(args, verdict, reason, otherKey)
  })

const removeReply =
  (
    outcome: 'refused' | 'removed' | 'failed',
    verdict: 'yes' | 'no' | 'unknown',
    reason: string
  ) =>
  (args: unknown[]) => ({
    overall: verdict,
    items: safetyItems(args, verdict, reason),
    outcome
  })

/** `read_acf_state` for an installed manifest whose install path is `common/<installdir>`. */
const installedState = (w: World, installPath: string = w.installRoot) => ({
  state: 'installed',
  stateFlags: 4,
  installPath,
  sizeOnDisk: '123456',
  buildid: '100'
})

/** The replies of a clean uninstall: the manifest installed, nothing shared, the guard saying yes. */
const defaultRust = (w: World): Record<string, unknown> => ({
  steampoll_acf_read_state: installedState(w),
  steampoll_acf_find_other_manifests: [],
  safety_check_removal: checkReply('yes', 'ok'),
  safety_remove_tree: removeReply('removed', 'yes', 'ok'),
  steamlib_uninstall_observe: (args: unknown[]) => w.observeUninstalled(args),
  steampoll_next_notice_seq: 41
})

const CASES: UninstallCase[] = [
  // ---- the tracer: one uninstall of a title installed in the GameLibSteam bottle, from the guards to the observe ----
  {
    id: ID('bottle-uninstall-removes'),
    tag: 'none',
    others: [
      {
        runner: 'gog',
        appName: '1207658',
        title: 'Other Game',
        installPath: '<HOME>/Games/GOG/Other Game'
      }
    ],
    steps: [{ op: 'uninstall' }]
  },
  // ---- the arms that refuse before anything is asked of Rust to remove ----
  {
    // The appId is renderer-supplied: a non-numeric one is refused before either delete target is built.
    id: ID('non-numeric-appid-refused'),
    tag: 'none',
    appId: '../4242001',
    manifest: 'none',
    steps: [{ op: 'uninstall' }]
  },
  {
    // The library entry's own install_path is not inside the bottle: refused before the manifest is read.
    id: ID('entry-not-in-bottle-refused'),
    tag: 'none',
    entryPath: '<HOME>/Games/Elsewhere/Hoard',
    steps: [{ op: 'uninstall' }]
  },
  {
    // The manifest read rejected: nothing was learned, so it is a refusal and a terminal `done`, never "nothing to remove".
    id: ID('manifest-unreadable-refused'),
    tag: 'none',
    rust: () => ({
      steampoll_acf_read_state: rejects('steampoll unreachable')
    }),
    steps: [{ op: 'uninstall' }]
  },
  {
    // A manifest mid-download is never deleted under the writer: a refusal and a terminal `done`.
    id: ID('manifest-downloading-refused'),
    tag: 'none',
    flags: 1026,
    rust: () => ({
      steampoll_acf_read_state: {
        state: 'downloading',
        stateFlags: 1026,
        bytesDownloaded: 1048576,
        bytesToDownload: 4194304,
        bytesStaged: 0,
        bytesToStage: 4194304
      }
    }),
    steps: [{ op: 'uninstall' }]
  },
  {
    // The manifest is already gone: nothing to remove, so the one observe tick runs and the answer is a plain success.
    id: ID('copy-already-absent'),
    tag: 'none',
    manifest: 'none',
    rust: () => ({ steampoll_acf_read_state: { state: 'absent' } }),
    steps: [{ op: 'uninstall' }]
  },
  {
    // A nested installdir (`Studio/GameB`): its top folder may be shared with other apps, so it is refused.
    id: ID('nested-installdir-refused'),
    tag: 'none',
    installdir: 'Studio/GameB',
    steps: [{ op: 'uninstall' }]
  },
  {
    // The manifest says an install path outside the bottle's `common/`: refused as unsafe.
    id: ID('acf-path-outside-common-refused'),
    tag: 'none',
    rust: (w) => ({
      steampoll_acf_read_state: installedState(
        w,
        join(w.home, 'Elsewhere', 'Hoard')
      )
    }),
    steps: [{ op: 'uninstall' }]
  },
  // ---- the arms that remove ----
  {
    // Another app's manifest names the same installdir: only this manifest goes, the shared folder stays, and no guard runs.
    id: ID('shared-installdir-manifest-only'),
    tag: 'none',
    rust: () => ({ steampoll_acf_find_other_manifests: ['4242002'] }),
    steps: [{ op: 'uninstall' }]
  },
  {
    // Another store's install sits inside this one's folder: the guard says no, the notice names the other game, and
    // nothing is deleted (neither the folder nor the manifest).
    id: ID('guard-refuses-with-notice'),
    tag: 'none',
    others: [
      {
        runner: 'gog',
        appName: '1207658',
        title: 'Bonus Game',
        installPath: `<HOME>/${STEAMAPPS}/common/${DEFAULT_INSTALLDIR}/Bonus Game`
      }
    ],
    rust: () => ({
      safety_check_removal: checkReply(
        'no',
        'nested-known-install',
        'gog:1207658'
      )
    }),
    steps: [{ op: 'uninstall' }]
  },
  {
    // The guarded removal ran and its effect is unconfirmed: the notice says failed and the manifest is kept.
    id: ID('removal-fails-after-start'),
    tag: 'none',
    rust: () => ({
      safety_remove_tree: removeReply('failed', 'unknown', 'delete-failed')
    }),
    steps: [{ op: 'uninstall' }]
  },
  {
    // The folder went but the manifest could not be removed (a directory stands where it is): the in-app retry notice
    // with its counter, and no observe.
    id: ID('manifest-remove-fails'),
    tag: 'none',
    manifest: 'directory',
    steps: [{ op: 'uninstall' }]
  },
  {
    // The completion tick rejects after the removal: the uninstall rejects with it (the manifest is already gone).
    id: ID('observe-rejects'),
    tag: 'none',
    rust: () => ({
      steamlib_uninstall_observe: rejects('steamlib unreachable')
    }),
    steps: [{ op: 'uninstall' }]
  },
  // ---- the unprovisioned bottle ----
  {
    // A bottle-eligible title whose bottle was never provisioned asks for the guided setup, and touches nothing.
    id: ID('unprovisioned-requests-setup'),
    tag: 'none',
    manifest: 'none',
    steps: [{ op: 'setupRequest' }]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The text of an appmanifest, `StateFlags` per `manifest` (4 is fully installed). */
const acfText = (appId: string, installdir: string, flags = 4): string =>
  [
    '"AppState"',
    '{',
    `\t"appid"\t\t"${appId}"`,
    `\t"name"\t\t"${TITLE}"`,
    `\t"StateFlags"\t\t"${flags}"`,
    `\t"installdir"\t\t"${installdir}"`,
    '\t"SizeOnDisk"\t\t"123456"',
    '\t"buildid"\t\t"100"',
    '}',
    ''
  ].join('\n')

interface Built {
  handle: SteamGameHandle
  world: World
  /** The seed the golden records. */
  seed: {
    config: unknown
    library: unknown
    stores: Record<string, unknown>
    files: Record<string, string>
  }
  library(): SteamGameInfo | null
}

function buildWorld(p: SteamInstallOracleProfile, def: UninstallCase): Built {
  const appId = def.appId ?? APP
  const installdir = def.installdir ?? DEFAULT_INSTALLDIR
  const steamapps = join(p.home, ...STEAMAPPS.split('/'))
  const installRoot = join(steamapps, 'common', ...installdir.split('/'))
  const manifestPath = join(steamapps, `appmanifest_${appId}.acf`)

  // ---- the disk: the bottle's own files, the manifest as the case says, the install folder ----
  const manifest: ManifestSeed = def.manifest ?? 'file'
  const files: Record<string, string> = {
    [`${BOTTLE}/cxbottle.conf`]: '[Bottle]\n"WineArch" = "win64"\n',
    [`${STEAM_ROOT}/steam.exe`]: 'MZ steam',
    [`${STEAMAPPS}/common/${installdir}/Game.exe`]: 'MZ game',
    [`${STEAMAPPS}/common/${installdir}/data/level1.pak`]: 'PAK'
  }
  if (manifest === 'file') {
    files[`${STEAMAPPS}/appmanifest_${appId}.acf`] = acfText(
      appId,
      installdir,
      def.flags
    )
  } else if (manifest === 'directory') {
    // A directory where the manifest should be: `rmSync(manifest, { force: true })` cannot remove it.
    files[`${STEAMAPPS}/appmanifest_${appId}.acf/keep`] = 'x'
  }
  seedFiles(p, files)

  // ---- the handle's deps: real bottle helpers and mirror, scripted Rust, the profile's recorders ----
  const settings = {
    defaultSteamPath: join(p.home, 'Library', 'Application Support', 'Steam'),
    defaultInstallPath: join(p.home, 'Games', 'GameLib')
  }
  const config = createTestGlobalConfig(settings)
  const paths = { userHome: p.home, appFolder: p.userData }
  const steamBottle = createSteamBottle({
    // CrossOver is not located: the bottle helpers read the row and the settings only.
    crossover: {
      resolveCrossoverBinDir: () => undefined,
      resolveCrossoverBinDirAsync: () => Promise.resolve(undefined)
    },
    stores: p.stores,
    config,
    paths
  })
  const others = def.others ?? []
  const otherGames = (runner: string): GameInfo[] =>
    others
      .filter((o) => o.runner === runner)
      .map(
        (o) =>
          ({
            runner: o.runner,
            app_name: o.appName,
            title: o.title,
            is_installed: true,
            install: {
              install_path: o.installPath.split('<HOME>').join(p.home)
            }
          }) as unknown as GameInfo
      )
  const libraryManagers = Object.fromEntries(
    Object.entries(createTestManagers().library).map(([runner, manager]) => [
      runner,
      {
        ...manager,
        getListOfGames: () => otherGames(runner),
        getGame: (appName: string) => ({
          getGameInfo: () =>
            otherGames(runner).find((g) => g.app_name === appName) ?? {
              title: ''
            }
        })
      }
    ])
  ) as unknown as ManagerDeps['libraryManagers']
  const deps = createTestManagerDeps({
    paths: paths as never,
    config,
    stores: p.stores,
    steamBottle,
    libraryManagers,
    requestRustInvoke: p.requestRustInvoke,
    sendFrontendMessage: ((channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(
        channel,
        ...args
      )) as ManagerDeps['sendFrontendMessage']
  })

  // ---- the mirror: the library entry of the app, its install path as the case says ----
  const entryPath =
    def.entryPath === undefined
      ? installRoot
      : def.entryPath === null
        ? undefined
        : def.entryPath.split('<HOME>').join(p.home)
  const entry = {
    runner: 'steam',
    app_name: appId,
    title: TITLE,
    art_cover: '',
    art_square: '',
    is_installed: true,
    install: {
      ...(entryPath !== undefined ? { install_path: entryPath } : {}),
      platform: 'Windows'
    },
    extra: { reqs: [] },
    canRunOffline: true,
    installable: true
  } as unknown as SteamGameInfo
  const library = steamLibraryTestHandle(deps.steamSession.libraryState)
  library.set(appId, entry)

  let rev = 2000
  const world: World = {
    appId,
    home: p.home,
    installdir,
    steamapps,
    installRoot,
    manifestPath,
    observeUninstalled: () => {
      rev += 1
      const current = library.get(appId)
      return {
        rev,
        entry: current ? { ...current, is_installed: false, install: {} } : null
      }
    }
  }
  for (const [channel, reply] of Object.entries({
    ...defaultRust(world),
    ...(def.rust?.(world) ?? {})
  })) {
    p.scriptRust(channel, reply)
  }

  const handle = {
    appId,
    deps,
    getGameInfo: () => {
      throw new Error('getGameInfo is forbidden on the uninstall path')
    },
    findGameInfo: () => undefined,
    restorePinEngine: () => Promise.reject(new Error('unscripted engine pin'))
  } as unknown as SteamGameHandle

  return {
    handle,
    world,
    seed: {
      config: settings,
      library: entry,
      stores: {
        other_installs: others.map((o) => ({ ...o }))
      },
      files
    },
    library: () => library.get(appId) ?? null
  }
}

async function runCase(
  p: SteamInstallOracleProfile,
  def: UninstallCase
): Promise<{ seed: Built['seed']; steps: GoldenStep[] }> {
  const built = buildWorld(p, def)
  const steps: GoldenStep[] = []
  for (const stepDef of def.steps) {
    let result: unknown
    try {
      result =
        stepDef.op === 'uninstall'
          ? await uninstallBottleGameDirectly(built.handle)
          : requestBottleSetupForUninstall(built.handle)
    } catch (error) {
      result = { threw: error instanceof Error ? error.message : String(error) }
    }
    const step = recordStep(
      p,
      stepDef.op,
      { appId: built.world.appId },
      { result, entry: built.library() }
    )
    // A Rust channel the case did not script rejected by name: the code under test may swallow that, so fail it here.
    const unscripted = step.rust.filter((call) =>
      call.reject?.startsWith('unscripted rust channel')
    )
    if (unscripted.length > 0) {
      throw new Error(
        `${def.id}: ${stepDef.op} made unscripted call(s): ${unscripted
          .map((call) => call.channel)
          .join(', ')}`
      )
    }
    steps.push(step)
  }
  return { seed: built.seed, steps }
}

describe('steam install oracle: uninstall_bottle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamInstallOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      // The goldens carry the profile root as `<HOME>` and nothing of the machine that recorded them (T-96.3-26).
      expect(recorded).not.toContain(p.home)
      expect(recorded).not.toContain('/Users/')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          seed,
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UNINSTALL_BOTTLE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UNINSTALL_BOTTLE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UNINSTALL_BOTTLE_FLOOR)
  })
})
