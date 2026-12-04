/**
 * The Steam update route oracle (Phase 90.2, D-14, D-05): the golden/update_route family, recorded from the
 * TypeScript before the Rust `update_route.rs` port (90.2-18).
 *
 * Drives the real `SteamGame.update(overwrites)` (`games.ts`) on an isolated fake HOME, one `update` step per
 * case. Its order is what the Rust holds to: the user-install auth trigger (a user-started update only), an
 * opt-in DLC change (bridge copies only, non-digit ids dropped), the bridge delta update, the Steam-registered
 * native copy (handed to Steam, never auto-updated) and the error for a copy that is neither.
 *
 * The bridge update stays bridge TS (D-04): `updateBridgeGame` is stubbed and named, and the step records the
 * options the TS handed it, not the bridge run. Every Rust call the op makes is recorded in `rust`: the auth
 * note, the native ACF read (`steampoll_acf_read_update`, over the native poll roots) and the hand-off to
 * Steam (`steaminstall_update_native`). Each step's `result` is `{ answer, terminal }`: the op's
 * `InstallResult`, and the bridge call it reached (or `null`).
 *
 * The auto-update attempt marker (`clearAutoUpdateAttempt` / `noteAutoUpdateAttempt`) is TS-held per-boot state
 * and stays with the TS half; it is not part of the recorded answer.
 *
 * `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1` records, the default compares. Every case is tagged `none`.
 */
import { join } from 'path'
import SteamGame from 'backend/storeManagers/steam/games'
import * as updateBridge from 'backend/storeManagers/steam/updateBridge'
import { derivePaths } from 'backend/process/appPaths'
import type { ManagerDeps } from 'backend/services/types'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamLibraryState } from 'backend/testUtils/steamLibrarySeed'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamLaunchGoldenMode,
  syncManifest,
  withSteamLaunchOracleProfile,
  writeOrCompareGolden,
  type GoldenSeed,
  type GoldenStep,
  type SteamLaunchOracleOptions,
  type SteamLaunchOracleProfile
} from 'backend/testUtils/steamLaunchOracle/harness'

const FAMILY = 'update_route'
const MODE = steamLaunchGoldenMode()

/** The floor the test itself carries (82 D-05). */
const UPDATE_FLOOR = 10

/** A synthetic appId on no list (T-90.2-01). */
const APP = '900300'

const BOTTLES = 'Library/Application Support/CrossOver/Bottles'
const STEAM_ROOT = 'Library/Application Support/Steam'

/** A ready per-game bridge bottle holding the app's appmanifest. */
function bridgeBottleFiles(appId: string): Record<string, string> {
  const bottle = `${BOTTLES}/GameLibSteamBridge-${appId}`
  return {
    [`${bottle}/cxbottle.conf`]: '[Bottle]\n"Template" = "win10_64"\n',
    [`${bottle}/drive_c/Program Files (x86)/Steam/steamapps/appmanifest_${appId}.acf`]: `"AppState"\n{\n\t"appid"\t\t"${appId}"\n\t"StateFlags"\t\t"4"\n\t"installdir"\t\t"Oracle Game"\n}\n`
  }
}

/** The ACF update fields of a Steam-registered native copy (the poll crate's reply). */
const NATIVE_ACF = {
  steamappsDir: `<HOME>/${STEAM_ROOT}/steamapps`,
  buildid: '1001',
  targetBuildId: '1002',
  stateFlags: 6,
  bytesToDownload: 0,
  bytesDownloaded: 0,
  scheduledAutoUpdate: 0,
  betaKey: null
}

// ---------------------------------------------------------------------------------------------
// The world
// ---------------------------------------------------------------------------------------------

interface UpdateWorldOpts {
  /** Files seeded in the profile, `<HOME>`-relative. */
  files?: Record<string, string>
  /** Settings over the defaults. */
  settings?: Record<string, unknown>
  /** The `steampoll_acf_read_update` reply (a value or a function); unscripted when absent. */
  acf?: unknown
  /** The `steaminstall_update_native` reply (a value or a function); unscripted when absent. */
  updateNative?: unknown
}

interface UpdateWorld {
  deps: ManagerDeps
  seed: Partial<GoldenSeed>
}

/** `<HOME>` in a scripted reply stands for the profile root. */
function homeIn<T>(value: T, home: string): T {
  return JSON.parse(JSON.stringify(value).split('<HOME>').join(home)) as T
}

function updateWorld(
  p: SteamLaunchOracleProfile,
  opts: UpdateWorldOpts
): UpdateWorld {
  const appData = join(p.home, 'Library', 'Application Support')
  const paths = derivePaths({
    appData,
    configRoot: appData,
    home: p.home,
    userHome: p.home,
    flatpakHome: p.home,
    appRoot: join(p.home, 'GameLib.app', 'Contents', 'Resources'),
    assetDir: 'build',
    arch: 'arm64',
    tempDir: join(p.home, 'tmp')
  })
  const settings = {
    defaultSteamPath: join(p.home, ...STEAM_ROOT.split('/')),
    ...(opts.settings ?? {})
  }
  const files = seedFiles(p, opts.files ?? {})
  const libraryState = createTestSteamLibraryState([])
  const deps = {
    requestRustInvoke: p.requestRustInvoke,
    stores: p.stores,
    paths,
    config: { getSettings: () => settings },
    steamSession: { ...createTestSteamSession(p.rustDeps), libraryState },
    steamBottle: {
      getSteamBottleSettings: () => ({ wineCrossoverBottle: 'GameLibSteam' }),
      resolveCrossoverWine: () => undefined,
      persistedWineBins: () => []
    },
    steamInstallRuntime: { autoUpdateAttempts: new Map<string, string>() },
    steamLaunchRuntime: {
      drmRunners: { getDrmBridgeRunner: () => undefined }
    },
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    appRuntime: { events: p.events }
  } as unknown as ManagerDeps
  p.scriptRust('steamsvc_note_auth_trigger', null)
  if (opts.acf !== undefined) {
    const acf = opts.acf
    p.scriptRust(
      'steampoll_acf_read_update',
      typeof acf === 'function' ? acf : homeIn(acf, p.home)
    )
  }
  if (opts.updateNative !== undefined) {
    p.scriptRust('steaminstall_update_native', opts.updateNative)
  }
  return {
    deps,
    seed: {
      config: { settings },
      files,
      bridge: {}
    }
  }
}

// ---------------------------------------------------------------------------------------------
// The op
// ---------------------------------------------------------------------------------------------

interface Overwrites {
  unattended?: boolean
  steamOptInDlc?: string[]
}

/** `update`: `SteamGame.update(overwrites)` with the bridge update stubbed and named. */
async function updateStep(
  p: SteamLaunchOracleProfile,
  w: UpdateWorld,
  input: { appId: string; overwrites?: Overwrites }
): Promise<GoldenStep> {
  let terminal: { name: string; args: unknown } | null = null
  const spy = jest
    .spyOn(updateBridge, 'updateBridgeGame')
    .mockImplementation((_game, opts) => {
      terminal = {
        name: 'bridge-update',
        args: {
          unattended: opts?.unattended ?? null,
          optInDlc: opts?.optInDlc ? [...opts.optInDlc] : null
        }
      }
      return Promise.resolve({ status: 'done' })
    })
  try {
    const game = new SteamGame(input.appId, w.deps)
    const answer = await game.update(input.overwrites)
    await new Promise((r) => setImmediate(r))
    return recordStep(p, 'update', input, { answer, terminal })
  } finally {
    spy.mockRestore()
  }
}

interface CaseRun {
  seed: Partial<GoldenSeed>
  steps: GoldenStep[]
}

interface OracleCase {
  id: string
  options?: SteamLaunchOracleOptions
  run(p: SteamLaunchOracleProfile): Promise<CaseRun>
}

/** A case of one world and one update step. */
const updateCase = (
  id: string,
  opts: UpdateWorldOpts,
  overwrites?: Overwrites,
  extra: { appId?: string; options?: SteamLaunchOracleOptions } = {}
): OracleCase => ({
  id,
  options: extra.options,
  run: async (p) => {
    const w = updateWorld(p, opts)
    const appId = extra.appId ?? APP
    const step = await updateStep(
      p,
      w,
      overwrites === undefined ? { appId } : { appId, overwrites }
    )
    return { seed: w.seed, steps: [step] }
  }
})

const BRIDGE = { files: bridgeBottleFiles(APP) }
const NATIVE = { acf: NATIVE_ACF, updateNative: { status: 'done' } }
const NEITHER = { acf: null }
const LINUX: SteamLaunchOracleOptions = { platform: 'linux' }

const CASES: readonly OracleCase[] = [
  // ── the Steam-registered native copy ──
  updateCase('update--native-user', NATIVE),
  updateCase('update--native-user-install-app-on', {
    ...NATIVE,
    settings: { steamExperimentalInstallApp: true }
  }),
  updateCase(
    'update--native-user-install-app-on-off-mac',
    { ...NATIVE, settings: { steamExperimentalInstallApp: true } },
    undefined,
    { options: LINUX }
  ),
  updateCase('update--native-unattended-aborts', NATIVE, { unattended: true }),
  updateCase('update--native-update-rejects', {
    ...NATIVE,
    updateNative: () => {
      throw new Error('steaminstall:update-failed')
    }
  }),
  updateCase('update--native-update-malformed-reply', {
    ...NATIVE,
    updateNative: { status: 'finished' }
  }),
  updateCase('update--native-update-error-reply', {
    ...NATIVE,
    updateNative: {
      status: 'error',
      error: 'Steam is running this game.',
      errorAction: 'retry'
    }
  }),

  // ── opt-in DLC ──
  updateCase('update--opt-in-dlc-native-steam-managed', NATIVE, {
    steamOptInDlc: ['900301']
  }),
  updateCase('update--opt-in-dlc-neither-steam-managed', NEITHER, {
    steamOptInDlc: []
  }),
  updateCase('update--opt-in-dlc-bridge', BRIDGE, {
    steamOptInDlc: ['900301', '900302']
  }),
  updateCase('update--opt-in-dlc-bridge-drops-non-digit-ids', BRIDGE, {
    steamOptInDlc: ['900301', 'x900302', '9003a3', '-900304', '', '900305']
  }),
  updateCase('update--opt-in-dlc-bridge-unattended-stays-user', BRIDGE, {
    unattended: true,
    steamOptInDlc: ['900301']
  }),

  // ── the bridge copy ──
  updateCase('update--bridge-user', BRIDGE),
  updateCase('update--bridge-unattended', BRIDGE, { unattended: true }),
  updateCase('update--bridge-before-native', { ...BRIDGE, ...NATIVE }),

  // ── neither ──
  updateCase('update--neither-bridge-nor-native', NEITHER),
  updateCase('update--neither-unattended', NEITHER, { unattended: true }),
  updateCase('update--acf-read-rejects', {
    acf: () => {
      throw new Error('steampoll:acf-unreadable')
    }
  }),
  updateCase('update--non-numeric-app', {}, undefined, {
    appId: 'not-numeric'
  })
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam launch oracle: ${FAMILY}`, () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withSteamLaunchOracleProfile(async (p) => {
      const run = await c.run(p)
      const golden = goldenCase(p, {
        family: FAMILY,
        case: c.id,
        tag: 'none',
        seed: run.seed,
        steps: run.steps
      })
      writeOrCompareGolden(FAMILY, c.id, golden, MODE)
    }, c.options)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UPDATE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UPDATE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UPDATE_FLOOR)
  })
})
