/**
 * The remove-all-copies oracle (Phase 96.3-10): the `remove_all_copies` golden family the 96.3 Rust sweep is held to
 * (record before port, 95.3 Pitfall 1). It drives the real `removeAllSteamInstallCopies` (`uninstallBottle.ts`): the
 * enumeration of every install root the app has (native, bottle, bridge), the per-copy safety pre-check and removal, the
 * per-game bridge bottle removal for a bridge copy, the one owner observe at the end and the `{ removed, refused, error? }`
 * tally.
 *
 * Nothing real runs (T-96.3-26). Every Rust call the TypeScript makes across the boundary is a scripted reply of the case and
 * an unscripted channel rejects by name and fails the case: `steampoll_acf_enumerate_copies`, `steampoll_acf_read_state`,
 * `safety_check_removal`, `steampoll_acf_remove_copy`, `engine_bottle_remove_bridge` (the per-game bridge bottle removal,
 * through `bridgeBottleLifecycle.ts`) and `steamlib_uninstall_observe`. The sweep deletes nothing itself (Rust removes the
 * copies and the bottle), so a step's `files` stay empty and the three copies' files stay in the fake HOME.
 *
 * A step is `sweep`: it calls `removeAllSteamInstallCopies(deps, appName)` and records its input, the tally and the library
 * entry the mirror holds afterwards, the ordered Rust calls with arguments and scripted replies, and the frames and notices
 * it sent. The deps carry what the pre-check and the bottle removal read: other stores' installs (the `knownInstalls`), the
 * protected roots (settings and app paths) and the two protected bottle names. A case also records its seed, so a Rust
 * replay seeds its ports from the golden alone.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import {
  createTestManagerDeps,
  createTestManagers
} from 'backend/testUtils/testServices'
import { createSteamBottle } from 'backend/storeManagers/steam/bottle'
import { removeAllSteamInstallCopies } from 'backend/storeManagers/steam/uninstallBottle'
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

const FAMILY = 'remove_all_copies'
const MODE = steamBridgeGoldenMode()

/** The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the floor. */
const REMOVE_ALL_COPIES_FLOOR = 13

const ID = (name: string): string => `remove_all_copies--${name}`

/** A synthetic numeric app id (never a real one). */
const APP = '4242001'
const TITLE = 'Hoard'
const INSTALLDIR = 'Hoard'

type Source = 'native' | 'bottle' | 'bridge'

/** The three install roots' steamapps dirs inside the fake HOME (`<HOME>`-relative), each a win64 prefix where it is a bottle. */
const NATIVE_STEAMAPPS = 'Library/Application Support/Steam/steamapps'
const BOTTLES = 'Library/Application Support/CrossOver/Bottles'
const BOTTLE_ROOT = `${BOTTLES}/GameLibSteam`
const BRIDGE_ROOT = `${BOTTLES}/GameLibSteamBridge-${APP}`
const STEAM_IN_BOTTLE = 'drive_c/Program Files (x86)/Steam'
const STEAMAPPS: Record<Source, string> = {
  native: NATIVE_STEAMAPPS,
  bottle: `${BOTTLE_ROOT}/${STEAM_IN_BOTTLE}/steamapps`,
  bridge: `${BRIDGE_ROOT}/${STEAM_IN_BOTTLE}/steamapps`
}

/** The per-game bridge bottle's name, as Rust names the candidate it hands back. */
const BRIDGE_BOTTLE = `GameLibSteamBridge-${APP}`

/** One install of another store, as the cross-store list the removal requests carry. */
interface OtherInstall {
  runner: 'gog' | 'legendary' | 'nile'
  appName: string
  title: string
  /** `<HOME>` stands for the profile root. */
  installPath: string
}

interface SweepStep {
  /** What the renderer sent as the app name (any value). */
  appName: unknown
}

interface SweepCase {
  id: string
  tag: GateTag
  /** The copies the sweep finds, in the order the enumeration answers them. */
  copies: Source[]
  /** Other stores' installs (the `knownInstalls` the requests carry). */
  others?: OtherInstall[]
  /** The bottle helpers cannot resolve the Steam bottle's settings (its root throws for a `bottle` read). */
  bottleSettingsThrow?: boolean
  /** The Rust replies over `defaultRust`: a value, or a function of the request args (it may throw). */
  rust?: (w: World) => Record<string, unknown>
  /** The sweeps (default one, for the app). */
  steps?: SweepStep[]
}

/** What a case's Rust replies are built from. */
interface World {
  home: string
  /** The install root of the app's copy on `source` (`.../steamapps/common/Hoard`). */
  rootOf(source: Source): string
  /** Which source an install root belongs to, from the path a safety request names. */
  sourceOfPath(path: string): Source | null
  /** The owner's `uninstall_observe` for the sweep's end: the entry is kept, marked not installed. */
  observeUninstalled(args: unknown[]): unknown
}

/** A scripted rejection of one Rust channel. */
const rejects = (message: string) => (): never => {
  throw new Error(message)
}

/** A `safety_check_removal` reply: one item per target, all with the same verdict and reason. */
const checkReply =
  (verdict: 'yes' | 'no' | 'unknown', reason: string, otherKey?: string) =>
  (args: unknown[]) => ({
    overall: verdict,
    items: (args[0] as SafetyRequest).targets.map((target) => ({
      id: target.id,
      verdict,
      reason,
      ...(otherKey !== undefined ? { otherKey } : {}),
      isLink: false,
      absent: false
    }))
  })

/** `read_acf_state` for an installed manifest whose install path is `common/<installdir>` of `source`. */
const installedState = (w: World, source: Source) => ({
  state: 'installed',
  stateFlags: 4,
  installPath: w.rootOf(source),
  sizeOnDisk: '123456',
  buildid: '100'
})

/** What `remove_copy` answers when it removes `source`'s copy (the bridge one names its per-game bottle). */
const removedCopy = (source: Source, manifestOnly = false) => ({
  status: 'removed',
  source,
  manifestOnly,
  bridgeBottle: source === 'bridge' ? BRIDGE_BOTTLE : null
})

const sourceOfArgs = (args: unknown[]): Source =>
  (args[0] as { source: Source }).source

/**
 * The replies of a clean sweep: every copy installed and removable, the guard saying yes, the bridge bottle removed. The
 * per-copy channels answer by the source the request names (the safety check by the install root it names).
 */
const defaultRust = (w: World, copies: Source[]): Record<string, unknown> => ({
  steampoll_acf_enumerate_copies: copies.map((source) => ({
    source,
    installPath: w.rootOf(source),
    sizeOnDisk: '123456'
  })),
  steampoll_acf_read_state: (args: unknown[]) =>
    installedState(w, sourceOfArgs(args)),
  safety_check_removal: checkReply('yes', 'ok'),
  steampoll_acf_remove_copy: (args: unknown[]) =>
    removedCopy(sourceOfArgs(args)),
  engine_bottle_remove_bridge: { outcome: 'removed' },
  steamlib_uninstall_observe: (args: unknown[]) => w.observeUninstalled(args)
})

/** The other game of the sweeps that carry a known install. */
const OTHER_GOG: OtherInstall = {
  runner: 'gog',
  appName: '1207658',
  title: 'Other Game',
  installPath: '<HOME>/Games/GOG/Other Game'
}

const CASES: SweepCase[] = [
  // ---- the tracer's sibling: one sweep over the one copy of a title installed natively ----
  {
    id: ID('sweep-native-only'),
    tag: 'none',
    copies: ['native'],
    others: [OTHER_GOG]
  },
  {
    // The three roots: the native and bottle copies go, and the bridge copy's per-game bottle is removed after it.
    id: ID('sweep-native-bottle-and-bridge'),
    tag: 'none',
    copies: ['native', 'bottle', 'bridge'],
    others: [OTHER_GOG]
  },
  {
    // The bridge copy went but its per-game bottle was refused (a game is running in it): the bottle stays and the copy
    // still counts as removed.
    id: ID('sweep-bridge-bottle-left-in-place'),
    tag: 'none',
    copies: ['native', 'bridge'],
    rust: () => ({
      engine_bottle_remove_bridge: { outcome: 'refused', reason: 'in-use' }
    })
  },
  {
    // The bottle removal call itself rejected: the bottle stays, the copy still counts as removed, and nothing throws.
    id: ID('sweep-bridge-bottle-removal-rejects'),
    tag: 'none',
    copies: ['bridge'],
    rust: () => ({
      engine_bottle_remove_bridge: rejects('engine-unreachable')
    })
  },
  {
    // The safety pre-check refuses the bottle copy (another store's install sits inside it): that root is left alone and
    // counted refused, and the other roots are still removed.
    id: ID('sweep-one-root-refused-others-removed'),
    tag: 'none',
    copies: ['native', 'bottle', 'bridge'],
    others: [
      {
        runner: 'gog',
        appName: '1207658',
        title: 'Bonus Game',
        installPath: `<HOME>/${STEAMAPPS.bottle}/common/${INSTALLDIR}/Bonus Game`
      }
    ],
    rust: (w) => ({
      safety_check_removal: (args: unknown[]) =>
        w.sourceOfPath((args[0] as SafetyRequest).targets[0]?.path ?? '') ===
        'bottle'
          ? checkReply('no', 'inside-known-install', 'gog:1207658')(args)
          : checkReply('yes', 'ok')(args)
    })
  },
  {
    // The pre-check passes but Rust's own removal refuses the bottle copy (an install in progress): counted refused too.
    id: ID('sweep-rust-refuses-one-root'),
    tag: 'none',
    copies: ['native', 'bottle'],
    rust: () => ({
      steampoll_acf_remove_copy: (args: unknown[]) =>
        sourceOfArgs(args) === 'bottle'
          ? {
              status: 'refused',
              source: 'bottle',
              reason: 'install in progress'
            }
          : removedCopy('native')
    })
  },
  {
    // One root's removal throws (its bottle settings cannot be read): counted refused, the sweep goes on to the observe.
    id: ID('sweep-one-root-throws-counts-refused'),
    tag: 'none',
    copies: ['native', 'bottle'],
    bottleSettingsThrow: true
  },
  {
    // A copy that is gone by the time Rust looks counts as neither removed nor refused.
    id: ID('sweep-copy-absent-counts-neither'),
    tag: 'none',
    copies: ['native', 'bottle'],
    rust: () => ({
      steampoll_acf_remove_copy: (args: unknown[]) =>
        sourceOfArgs(args) === 'bottle'
          ? { status: 'absent', source: 'bottle' }
          : removedCopy('native')
    })
  },
  {
    // A copy whose installdir another app shares loses its manifest only: for the bridge copy that also means no bottle step.
    id: ID('sweep-shared-manifest-only'),
    tag: 'none',
    copies: ['native', 'bridge'],
    rust: () => ({
      steampoll_acf_remove_copy: (args: unknown[]) =>
        removedCopy(sourceOfArgs(args), true)
    })
  },
  {
    // The app name is renderer-supplied: a non-numeric string, a numeric-looking mix and a non-string are all refused before
    // any Rust call.
    id: ID('sweep-non-numeric-refused'),
    tag: 'none',
    copies: [],
    steps: [
      { appName: '../4242001' },
      { appName: '42abc' },
      { appName: 4242001 }
    ]
  },
  {
    // The enumeration rejects: it reads as no copies, so the sweep still ends with its one observe and reports no error.
    id: ID('sweep-enumerate-fails'),
    tag: 'none',
    copies: ['native'],
    rust: () => ({
      steampoll_acf_enumerate_copies: rejects('steampoll unreachable')
    })
  },
  {
    // Nothing is installed anywhere: the sweep is the enumeration and the one observe.
    id: ID('sweep-nothing-installed'),
    tag: 'none',
    copies: []
  },
  {
    // The copies were removed and the closing observe rejects: the tally so far comes back with `error: 'sweep failed'`.
    id: ID('sweep-observe-rejects-sweep-failed'),
    tag: 'none',
    copies: ['native', 'bottle'],
    rust: () => ({
      steamlib_uninstall_observe: rejects('steamlib unreachable')
    })
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The text of an appmanifest, fully installed. */
const acfText = (): string =>
  [
    '"AppState"',
    '{',
    `\t"appid"\t\t"${APP}"`,
    `\t"name"\t\t"${TITLE}"`,
    '\t"StateFlags"\t\t"4"',
    `\t"installdir"\t\t"${INSTALLDIR}"`,
    '\t"SizeOnDisk"\t\t"123456"',
    '\t"buildid"\t\t"100"',
    '}',
    ''
  ].join('\n')

interface Built {
  deps: ManagerDeps
  world: World
  seed: {
    config: unknown
    library: unknown
    stores: Record<string, unknown>
    files: Record<string, string>
  }
  library(): SteamGameInfo | null
}

function buildWorld(p: SteamBridgeOracleProfile, def: SweepCase): Built {
  // ---- the disk: each copy's manifest and install folder, and the two bottles' own files ----
  const files: Record<string, string> = {}
  for (const source of def.copies) {
    const steamapps = STEAMAPPS[source]
    files[`${steamapps}/appmanifest_${APP}.acf`] = acfText()
    files[`${steamapps}/common/${INSTALLDIR}/Game.exe`] = 'MZ game'
    files[`${steamapps}/common/${INSTALLDIR}/data/level1.pak`] = 'PAK'
    if (source !== 'native') {
      const bottle = source === 'bottle' ? BOTTLE_ROOT : BRIDGE_ROOT
      files[`${bottle}/cxbottle.conf`] = '[Bottle]\n"WineArch" = "win64"\n'
      files[`${bottle}/${STEAM_IN_BOTTLE}/steam.exe`] = 'MZ steam'
    }
  }
  seedFiles(p, files)

  // ---- the deps: real bottle helpers and mirror, scripted Rust, the profile's recorders ----
  const settings = {
    defaultSteamPath: join(p.home, 'Library', 'Application Support', 'Steam'),
    defaultInstallPath: join(p.home, 'Games', 'GameLib'),
    // The shared GOG/Epic bottle: one of the two protected bottle names the bridge bottle removal carries.
    wineCrossoverBottle: 'GameLib'
  }
  const config = createTestGlobalConfig(settings)
  const paths = { userHome: p.home, appFolder: p.userData }
  const realBottle = createSteamBottle({
    // CrossOver is not located: the bottle helpers read the row and the settings only.
    crossover: {
      resolveCrossoverBinDir: () => undefined,
      resolveCrossoverBinDirAsync: () => Promise.resolve(undefined)
    },
    stores: p.stores,
    config,
    paths
  })
  const steamBottle = def.bottleSettingsThrow
    ? {
        ...realBottle,
        getSteamBottleSettings: () => {
          throw new Error('the Steam bottle settings cannot be read')
        }
      }
    : realBottle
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

  // ---- the mirror: the library entry of the app (the native copy decides the badge) ----
  const entry = {
    runner: 'steam',
    app_name: APP,
    title: TITLE,
    art_cover: '',
    art_square: '',
    is_installed: true,
    install: {
      install_path: join(
        p.home,
        ...STEAMAPPS.native.split('/'),
        'common',
        INSTALLDIR
      ),
      platform: 'Mac'
    },
    extra: { reqs: [] },
    canRunOffline: true,
    installable: true
  } as unknown as SteamGameInfo
  const library = steamLibraryTestHandle(deps.steamSession.libraryState)
  library.set(APP, entry)

  let rev = 2000
  const rootOf = (source: Source): string =>
    join(p.home, ...STEAMAPPS[source].split('/'), 'common', INSTALLDIR)
  const world: World = {
    home: p.home,
    rootOf,
    sourceOfPath: (path) =>
      (['native', 'bottle', 'bridge'] as const).find(
        (source) => path === rootOf(source)
      ) ?? null,
    observeUninstalled: () => {
      rev += 1
      const current = library.get(APP)
      return {
        rev,
        entry: current ? { ...current, is_installed: false, install: {} } : null
      }
    }
  }
  for (const [channel, reply] of Object.entries({
    ...defaultRust(world, def.copies),
    ...(def.rust?.(world) ?? {})
  })) {
    p.scriptRust(channel, reply)
  }

  return {
    deps,
    world,
    seed: {
      config: settings,
      library: entry,
      stores: { other_installs: others.map((o) => ({ ...o })) },
      files
    },
    library: () => library.get(APP) ?? null
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: SweepCase
): Promise<{ seed: Built['seed']; steps: GoldenStep[] }> {
  const built = buildWorld(p, def)
  const steps: GoldenStep[] = []
  for (const stepDef of def.steps ?? [{ appName: APP }]) {
    const result = await removeAllSteamInstallCopies(
      built.deps as unknown as Parameters<
        typeof removeAllSteamInstallCopies
      >[0],
      stepDef.appName
    )
    const step = recordStep(
      p,
      'sweep',
      { appName: stepDef.appName },
      { result, entry: built.library() }
    )
    // A Rust channel the case did not script rejected by name: the code under test may swallow that, so fail it here.
    const unscripted = step.rust.filter((call) =>
      call.reject?.startsWith('unscripted rust channel')
    )
    if (unscripted.length > 0) {
      throw new Error(
        `${def.id}: sweep made unscripted call(s): ${unscripted
          .map((call) => call.channel)
          .join(', ')}`
      )
    }
    steps.push(step)
  }
  return { seed: built.seed, steps }
}

describe('steam bridge oracle: remove_all_copies', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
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
    syncManifest(FAMILY, CASE_IDS, REMOVE_ALL_COPIES_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, REMOVE_ALL_COPIES_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, REMOVE_ALL_COPIES_FLOOR)
  })
})
