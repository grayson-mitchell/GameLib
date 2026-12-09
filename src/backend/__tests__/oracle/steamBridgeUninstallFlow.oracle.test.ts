/**
 * The bridge uninstall-flow oracle (Phase 95.3-04, D-01, D-05): the golden/uninstall_flow family the Rust bridge
 * uninstall op is held to, call for call.
 *
 * Drives the real `uninstallBridgeGame` (`uninstallBridge.ts`) on a fresh fake HOME through the maintenance rig
 * (`maintenanceRig.ts`): every Rust channel the run makes is scripted by name (an unscripted one rejects by name),
 * everything else (the removal request's facts, the refusal and failure notices, the observe request's roots) is the
 * production code. One step is one `uninstallBridgeGame` call. Its `input` holds `{ appId }`, `result` holds
 * `{ execResult }`; `rust` holds the ordered calls, `emits` the frames (the refusal notice and the settling `done`, or
 * the uninstall-failed notice).
 *
 * The `engine_bottle_remove_bridge` entry carries the request as the TS sent it: `knownInstalls`, `selfKey`,
 * `protectedRoots` and `protectedNames` are what `bridgeRemovalFacts` built from the seeded stores, the seeded other
 * store's library and the settings, and the removal reply is the scripted answer. For a removed or an absent bottle
 * the run then finishes through `steamlib_uninstall_observe`, whose request carries the `roots` and
 * `bridgeAuthoritative` the TS computed.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte. Every case runs on a fresh fake HOME, with synthetic ids and a synthetic
 * other-store install.
 */
import { join } from 'path'
import { uninstallBridgeGame } from 'backend/storeManagers/steam/uninstallBridge'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'
import type { ManagerDeps } from 'backend/services/types'
import { createTestManagers } from 'backend/testUtils/testServices'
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

// The backend jest project shadows i18next with a key-echoing mock; the shared rig initialises the shipped en catalog.
jest.unmock('i18next')

const LOCALES_DIR = join(__dirname, '..', '..', '..', '..', 'public', 'locales')

const FAMILY = 'uninstall_flow'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
const UNINSTALL_FLOW_FLOOR = 7

/** A synthetic app id and title, never a real game. */
const APP_ID = '1000000'
const TITLE = 'Synthetic Game'
const INSTALLDIR = 'SyntheticGame'

/** An app id the per-game bottle name rule refuses. */
const NON_NUMERIC_APP_ID = 'not-numeric'

/** A synthetic installed GOG game, the other store's entry the removal facts and the refusal name. */
const OTHER_APP = 'synthetic-other'
const OTHER_TITLE = 'Synthetic Other Game'

/** The library entry the owner leaves once the uninstall is confirmed: kept, marked not installed. */
const UNINSTALLED_ENTRY = {
  app_name: APP_ID,
  runner: 'steam',
  title: TITLE,
  art_cover: '',
  art_square: '',
  is_installed: false,
  install: {},
  canRunOffline: true
}

interface Ctx {
  p: SteamBridgeOracleProfile
  rig: MaintenanceRig
  seeded: MaintenanceSeeded
}

interface FlowCase {
  id: string
  tag: GateTag
  /** The app id the game handle carries. Default `APP_ID`. */
  appId?: string
  /** False lays no per-game bottle. Default true. */
  bottle?: boolean
  /** True seeds an installed GOG game in the other store's library; otherwise every store's list is empty. */
  otherStoreGame?: boolean
  /** Scripts the case-specific Rust channels. */
  script(c: Ctx): void
}

/** The owner's answer to the one look at the finished uninstall. */
function scriptObserve(c: Ctx): void {
  c.p.scriptRust('steamlib_uninstall_observe', {
    rev: 1_000_000,
    entry: UNINSTALLED_ENTRY
  })
}

/** The failure notice's sequence number, which Rust issues. */
function scriptNoticeSeq(c: Ctx): void {
  c.p.scriptRust('steampoll_next_notice_seq', 7)
}

/**
 * Replaces the other stores' libraries with readable ones: every store answers an empty list, and the GOG list holds
 * the synthetic installed game when the case asks for it. The rig's default managers throw on a list read, which the
 * removal facts send as an unreadable `knownInstalls: null`; a real profile answers lists, so the cases record those.
 */
function seedOtherStores(c: Ctx, withOtherGame: boolean): void {
  const other = {
    runner: 'gog',
    app_name: OTHER_APP,
    title: OTHER_TITLE,
    is_installed: true,
    install: { install_path: join(c.p.home, 'Games', 'GameLib', OTHER_TITLE) }
  }
  const libraryManagers = Object.fromEntries(
    Object.entries(createTestManagers().library).map(([runner, manager]) => [
      runner,
      {
        ...manager,
        getListOfGames: () =>
          runner === 'gog' && withOtherGame ? [other] : [],
        getGame: (appName: string) => ({
          getGameInfo: () => (appName === OTHER_APP ? other : undefined)
        })
      }
    ])
  ) as unknown as ManagerDeps['libraryManagers']
  Object.assign(c.rig.deps, { libraryManagers })
}

const CASES: FlowCase[] = [
  {
    // The removal answers removed: the run finishes through the owner's one observe, which carries the roots, with the
    // other store's install recorded in the request's known installs.
    id: 'uninstall_flow--removed-finishes-through-the-observe',
    tag: 'none',
    otherStoreGame: true,
    script: (c) => {
      c.p.scriptRust('engine_bottle_remove_bridge', { outcome: 'removed' })
      scriptObserve(c)
    }
  },
  {
    // No bottle on disk: the removal answers absent, and the run finishes through the same observe.
    id: 'uninstall_flow--absent-finishes-through-the-observe',
    tag: 'none',
    bottle: false,
    script: (c) => {
      c.p.scriptRust('engine_bottle_remove_bridge', { outcome: 'absent' })
      scriptObserve(c)
    }
  },
  {
    // The guard refused before anything was touched: the generic notice, the settling frame, no observe.
    id: 'uninstall_flow--refused-pushes-the-notice-and-keeps-the-bottle',
    tag: 'none',
    script: (c) => {
      c.p.scriptRust('engine_bottle_remove_bridge', {
        outcome: 'refused',
        reason: 'rust-invoke-failed'
      })
    }
  },
  {
    // The bottle holds another store's game: refused naming it, and the notice carries its title.
    id: 'uninstall_flow--refused-naming-another-store-game',
    tag: 'none',
    otherStoreGame: true,
    script: (c) => {
      c.p.scriptRust('engine_bottle_remove_bridge', {
        outcome: 'refused',
        reason: 'nested-known-install',
        otherKey: `gog:${OTHER_APP}`
      })
    }
  },
  {
    // A failure after the delete ran is an error: the uninstall fails with the retry notice and no observe.
    id: 'uninstall_flow--removal-error-fails-the-uninstall',
    tag: 'none',
    script: (c) => {
      c.p.scriptRust('engine_bottle_remove_bridge', {
        outcome: 'failed',
        reason: 'delete-failed'
      })
      scriptNoticeSeq(c)
    }
  },
  {
    // The removal call rejecting is the same failure, worded as an unexpected answer.
    id: 'uninstall_flow--rejected-removal-call-fails-the-uninstall',
    tag: 'none',
    script: (c) => {
      c.p.scriptRust('engine_bottle_remove_bridge', () => {
        throw new Error('engine_bottle_remove_bridge:bad-args')
      })
      scriptNoticeSeq(c)
    }
  },
  {
    // An app id that is not a number has no per-game bottle name: the engine's name guard answers invalid, and the
    // uninstall fails from it.
    id: 'uninstall_flow--non-numeric-app-id-fails-from-the-name-guard',
    tag: 'none',
    appId: NON_NUMERIC_APP_ID,
    bottle: false,
    script: (c) => {
      c.p.scriptRust('engine_bottle_remove_bridge', {
        outcome: 'invalid',
        reason: 'bad-app-id'
      })
      scriptNoticeSeq(c)
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

async function runCase(def: FlowCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const appId = def.appId ?? APP_ID
    const rig = createMaintenanceRig(p, { appId, title: TITLE })
    const seeded = rig.seed({
      installdir: INSTALLDIR,
      bottle: def.bottle !== false
    })
    const ctx: Ctx = { p, rig, seeded }
    seedOtherStores(ctx, def.otherStoreGame === true)
    def.script(ctx)

    const steps: GoldenStep[] = []
    const execResult = await uninstallBridgeGame(
      rig.steamGame as unknown as SteamGameHandle
    )
    steps.push(recordStep(p, 'uninstallBridgeGame', { appId }, { execResult }))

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

describe('steam bridge oracle: uninstall_flow', () => {
  beforeAll(async () => {
    await initMaintenanceI18n(LOCALES_DIR)
  })

  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UNINSTALL_FLOW_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UNINSTALL_FLOW_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UNINSTALL_FLOW_FLOOR)
  })
})
