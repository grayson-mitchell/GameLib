/**
 * The per-game bridge bottle removal oracle (Phase 95.1-05, D-02): the golden/bottle_remove family the
 * Rust removal in 95.1-11 is held to, byte for byte.
 *
 * Drives the real `removePerGameBridgeBottle` on a fresh fake HOME over real bottle trees. Every case
 * seeds the same three bottles under the CrossOver Bottles root: the target
 * `GameLibSteamBridge-1000000`, a sibling `GameLibSteamBridge-10000001` (its name starts with the
 * target's, on purpose) with distinct bytes, and the retired shared `GameLibSteamBridge` bottle. A step's
 * `tree` holds the Bottles-root manifest before and after the call (every entry's path, kind, size, sha1
 * of every file, link target of every link; see `fixtureTrees.bottlesManifest`), so "never touches a
 * sibling and never follows a link" is a comparison of bytes, and a link case adds `referent`, the manifest
 * of the directory the link points at, which sits outside the Bottles root.
 *
 * What is scripted and what is real: the two safety channels are `fakeSafetyRustInvoke` (its `remove` really
 * deletes under the OS temp dir, as the crate would), the CrossOver lookup and the survivor reap are scripted
 * Rust channels, and the `wineserver -k` and `cxbottle --delete --force` runs go through the deps' spawn seam
 * (`profile.runHelper`), where a `cxbottle` that deletes the bottle directory does what the real one does.
 * Everything else, the name guard, the forbidden set, the containment check, the order of the guard before
 * any spawn, the WR-09 re-check, the link-only-unlink and the final confirmation, is the production code.
 *
 * One step is one call: `input` is `{ appId }`, `result` the TS reply, `tree` the manifests; `rust` holds
 * every channel in call order (`safety_check_removal`, `safety_remove_tree`, `engine_cx_resolve_bin_dir`,
 * `engine_bottle_reap_survivors`) and `spawns` holds the two runs with the `timeoutMs` the TS gave (none for
 * either). The case's `seed.config` holds `appId`, the stored Phase 17 `bottleName`, the settings'
 * `wineCrossoverBottle` and, for a link case, the link. The shared case shape has no per-step `seed` and no
 * spawn `env`, so the env of each run is `tree.spawnEnv[i]`, in spawn order: the names of the variables the
 * TS added to the child's environment and the values of `WINEPREFIX` and `CX_ROOT` (synthetic paths under
 * the fake HOME and the CrossOver app), never the ambient environment, or `null` for a run given no `env`.
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode
 * exists here, never from Rust); the default run recomputes and compares byte for byte. Every case runs on a
 * fresh fake HOME, with synthetic ids.
 */
import { rmSync, symlinkSync } from 'fs'
import { join } from 'path'
import {
  RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
  RUST_ENGINE_CX_RESOLVE_BIN_DIR,
  RUST_SAFETY_CHECK_REMOVAL,
  RUST_SAFETY_REMOVE_TREE
} from 'common/types/sidecarTransport'
import type { SafetyReply } from 'common/types/safety'
import {
  removePerGameBridgeBottle,
  type BottleRemovalDeps
} from 'backend/storeManagers/steam/bridgeBottleLifecycle'
import { crossoverBottlesRoot } from 'backend/storeManagers/steam/bridgeBottle'
import {
  fakeSafetyRustInvoke,
  type FakeSafetyOptions
} from 'backend/testUtils/fakeSafetyRust'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { createTestSteamLaunchRuntime } from 'backend/testUtils/testSteamLaunchRuntime'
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
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import { bottlesManifest } from 'backend/testUtils/steamBridgeOracle/fixtureTrees'

const FAMILY = 'bottle_remove'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor: measured 2026-12-09 as the number of case files, one per removal behaviour
 * `bridgeRemovalSafety.test.ts` and `bridgeBottleLifecycle.test.ts` exercise (the five invalid-id rows
 * counting separately), plus the arms of the function neither suite reaches (no CrossOver, a throwing
 * cxbottle, a leftover directory, a lookup or reap that fails). 95.1-11 replays this family; raise the
 * floor when a case is added, never lower it.
 */
const BOTTLE_REMOVE_FLOOR = 26

/** A synthetic app id, never a real title. */
const APP_ID = '1000000'
const TARGET = `GameLibSteamBridge-${APP_ID}`
/** Its name starts with the target's: a prefix match would take it too. */
const SIBLING = `GameLibSteamBridge-${APP_ID}1`
/** The retired shared bridge bottle, seeded to prove it is never touched. */
const SHARED = 'GameLibSteamBridge'

const BOTTLES_REL = 'Library/Application Support/CrossOver/Bottles'

/** A synthetic CrossOver `bin` directory Rust's lookup answers. */
const CX_BIN =
  '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'

const OK = { code: 0, stdout: '', stderr: '' }

/** What a scripted helper run does: answer 0, answer 0 and delete the bottle like cxbottle, or throw. */
type SpawnKind = 'ok' | 'deletes-bottle' | 'throws'

/** The safety options of a case: the fake's, plus the other game's key a non-yes item carries. */
type SafetyOptions = FakeSafetyOptions & { otherKey?: string }

interface CaseDef {
  id: string
  /** What the case passes as the app id. Default the synthetic id. */
  appId?: string
  /** What the case seeds under the target's name. Default a populated bottle directory. */
  target?: 'dir' | 'link' | 'none'
  /** Whether Rust finds CrossOver: `found`, `none` (an empty answer) or `rejects`. Default `found`. */
  crossover?: 'found' | 'none' | 'rejects'
  /** The stored Phase 17 bottle name (`steamBottleConfigStore.bottleName`). */
  storedBottleName?: string
  /** The settings' `wineCrossoverBottle`. */
  wineCrossoverBottle?: string
  /** The safety options of every call. Default: every verdict `yes`. */
  safety?: SafetyOptions
  /** The safety options of the Nth `safety_check_removal` call (1-based), over `safety`. */
  perCheck?: Record<number, SafetyOptions>
  /** False: `safety_remove_tree` answers `removed` and deletes nothing. Default true. */
  removeDeletes?: boolean
  /** How the survivor reap answers. Default: nothing found. */
  reap?: 'clean' | 'kills' | 'rejects'
  /** The helper runs the TS makes, in order. */
  spawns: SpawnKind[]
}

const CASES: CaseDef[] = [
  {
    id: 'remove--yes-stops-wineserver-reaps-runs-cxbottle-removed',
    spawns: ['ok', 'deletes-bottle']
  },
  {
    id: 'remove--guard-refuses-touches-nothing',
    safety: { rejectCheck: true },
    spawns: []
  },
  {
    id: 'remove--guard-unknown-verdict-refuses-touches-nothing',
    safety: { checkVerdict: 'unknown', reason: 'canonicalize-failed' },
    spawns: []
  },
  {
    id: 'remove--guard-malformed-reply-refuses-bad-reply',
    safety: { malformed: true },
    spawns: []
  },
  {
    id: 'remove--other-store-game-inside-refused-with-other-key',
    safety: {
      checkVerdict: 'no',
      reason: 'nested-known-install',
      otherKey: 'gog:gog-1'
    },
    spawns: []
  },
  {
    id: 'remove--symlinked-bottle-only-unlinked-referent-survives',
    target: 'link',
    spawns: []
  },
  {
    id: 'remove--symlinked-bottle-unlink-refused-when-guard-changes-its-mind',
    target: 'link',
    perCheck: { 2: { checkVerdict: 'no', reason: 'nested-known-install' } },
    spawns: []
  },
  {
    id: 'remove--wr09-guard-objects-after-cxbottle-error',
    perCheck: { 2: { checkVerdict: 'no', reason: 'nested-known-install' } },
    spawns: ['ok', 'deletes-bottle']
  },
  {
    id: 'remove--absent-no-guard-call',
    target: 'none',
    spawns: []
  },
  {
    id: 'remove--no-crossover-skips-cxbottle-guarded-delete',
    crossover: 'none',
    spawns: []
  },
  {
    id: 'remove--crossover-lookup-rejects-same-as-no-crossover',
    crossover: 'rejects',
    spawns: []
  },
  {
    id: 'remove--cxbottle-throws-guarded-delete-follows',
    spawns: ['ok', 'throws']
  },
  {
    id: 'remove--wineserver-throws-removal-goes-on',
    spawns: ['throws', 'deletes-bottle']
  },
  {
    id: 'remove--survivors-reaped-before-cxbottle',
    reap: 'kills',
    spawns: ['ok', 'deletes-bottle']
  },
  {
    id: 'remove--reap-rejects-removal-goes-on',
    reap: 'rejects',
    spawns: ['ok', 'deletes-bottle']
  },
  {
    id: 'remove--leftover-guarded-delete-refused',
    perCheck: { 3: { checkVerdict: 'no', reason: 'nested-known-install' } },
    spawns: ['ok', 'ok']
  },
  {
    id: 'remove--leftover-delete-failed-error',
    safety: { rejectRemove: true },
    spawns: ['ok', 'ok']
  },
  {
    id: 'remove--still-present-after-removal-error',
    removeDeletes: false,
    spawns: ['ok', 'ok']
  },
  {
    id: 'remove--non-numeric-appid-error',
    appId: 'abc',
    spawns: []
  },
  {
    id: 'remove--empty-appid-error',
    appId: '',
    spawns: []
  },
  {
    id: 'remove--traversal-appid-error',
    appId: '../1',
    spawns: []
  },
  {
    id: 'remove--trailing-traversal-appid-error',
    appId: `${APP_ID}/..`,
    spawns: []
  },
  {
    id: 'remove--blank-appid-error',
    appId: ' ',
    spawns: []
  },
  {
    id: 'remove--stored-phase17-bottlename-equals-per-game-name-error',
    storedBottleName: `  ${TARGET}  `,
    spawns: []
  },
  {
    id: 'remove--shared-crossover-bottle-setting-equals-per-game-name-error',
    wineCrossoverBottle: `  ${TARGET}  `,
    spawns: []
  },
  {
    id: 'remove--other-stored-and-settings-bottles-do-not-block-removal',
    storedBottleName: 'GameLibSteam',
    wineCrossoverBottle: 'My GOG Bottle',
    spawns: ['ok', 'deletes-bottle']
  }
]

const CASE_IDS = CASES.map((c) => c.id)

const messageOf = (error: unknown): string =>
  error instanceof Error ? error.message : String(error)

/** A bottle's seeded files, its bytes distinct per bottle and per file. */
function bottleFiles(name: string): Record<string, string> {
  const root = `${BOTTLES_REL}/${name}`
  return {
    [`${root}/cxbottle.conf`]: `[Bottle]\nName=${name}\n`,
    [`${root}/system.reg`]: `WINE REGISTRY Version 2\n;; ${name}\n`,
    [`${root}/drive_c/Program Files (x86)/Steam/steamapps/common/Game/game.bin`]: `game bytes of ${name}\n`
  }
}

/** The safety channels with a per-call choice of options and a remove that may delete nothing. */
function safetyChannel(def: CaseDef, p: SteamBridgeOracleProfile) {
  let checkCalls = 0
  const stamp = (reply: unknown, otherKey?: string): unknown => {
    const safe = reply as SafetyReply
    if (otherKey === undefined || !Array.isArray(safe.items)) return reply
    return {
      ...safe,
      items: safe.items.map((item) =>
        item.verdict === 'yes' ? item : { ...item, otherKey }
      )
    }
  }
  const call = (
    options: SafetyOptions,
    channel: string,
    args: unknown[]
  ): Promise<unknown> => {
    const { otherKey, ...fakeOptions } = options
    const fake = fakeSafetyRustInvoke(fakeOptions)
    return (
      fake.requestRustInvoke as unknown as (
        c: string,
        a: unknown[]
      ) => Promise<unknown>
    )(channel, args).then((reply) => stamp(reply, otherKey))
  }
  return async (channel: string, args: unknown[]): Promise<unknown> => {
    const entry = p.recordRust(channel, args)
    try {
      let reply: unknown
      if (channel === RUST_SAFETY_CHECK_REMOVAL) {
        checkCalls += 1
        reply = await call(
          { ...def.safety, ...def.perCheck?.[checkCalls] },
          channel,
          args
        )
      } else if (def.removeDeletes === false) {
        // The delete is claimed and never happens: the TS must not take Rust's word for it.
        const checked = (await call(
          { ...def.safety, rejectCheck: false },
          RUST_SAFETY_CHECK_REMOVAL,
          args
        )) as SafetyReply
        reply = {
          ...checked,
          outcome: checked.overall === 'yes' ? 'removed' : 'refused'
        }
      } else {
        reply = await call({ ...def.safety }, channel, args)
      }
      entry.reply = JSON.parse(JSON.stringify(reply ?? null)) as unknown
      return reply
    } catch (error) {
      entry.reject = messageOf(error)
      throw error
    }
  }
}

async function runCase(def: CaseDef): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const appId = def.appId ?? APP_ID
    const { home, userData } = p
    const paths = createTestAppPaths(home, {
      userHome: home,
      userData,
      // The default roots the guard protects, at the spellings a real profile has them.
      appFolder: userData,
      heroicInstallPath: join(home, 'Games', 'GameLib'),
      defaultWinePrefixDir: join(home, 'Games', 'GameLib', 'Prefixes'),
      defaultWinePrefix: join(home, 'Games', 'GameLib', 'Prefixes', 'default'),
      sharedWinePrefix: join(home, 'Games', 'GameLib', 'Prefixes', 'shared'),
      steamSupportPath: join(userData, 'steam_store'),
      fixesPath: join(userData, 'fixes'),
      localFixesPath: join(userData, 'fixes', 'local'),
      bundledFixesPath: join(userData, 'bundled-fixes')
    })
    const bottlesRoot = crossoverBottlesRoot(paths)

    // The three bottles every case holds: the target, the sibling, the retired shared bottle.
    const files: Record<string, string> = {
      ...(def.target === 'dir' || def.target === undefined
        ? bottleFiles(TARGET)
        : {}),
      ...bottleFiles(SIBLING),
      ...bottleFiles(SHARED),
      'precious-referent/precious.txt': 'the referent of a symlinked bottle\n'
    }
    // The referent only matters to the link case, but it sits there in every case: outside the Bottles
    // root, never reachable from a name guard that holds.
    const seeded = seedFiles(p, files)
    const link =
      def.target === 'link'
        ? { name: TARGET, target: '<HOME>/precious-referent' }
        : null
    if (link) {
      symlinkSync(join(home, 'precious-referent'), join(bottlesRoot, TARGET))
      // The link is part of the seed: the next step's file diff starts after it.
      seedFiles(p, {})
    }

    const storedBottleName = def.storedBottleName ?? null
    const wineCrossoverBottle = def.wineCrossoverBottle ?? null
    const config = createTestGlobalConfig(
      wineCrossoverBottle === null ? {} : { wineCrossoverBottle }
    )
    const steamBottle = createTestSteamBottle({
      stores: p.stores,
      config,
      paths
    })
    if (storedBottleName !== null) {
      steamBottle.configStore().set('bottleName', storedBottleName)
    }

    // The CrossOver lookup and the survivor reap are Rust's, scripted.
    const crossover = def.crossover ?? 'found'
    p.scriptRust(RUST_ENGINE_CX_RESOLVE_BIN_DIR, () => {
      if (crossover === 'rejects') throw new Error('spotlight search failed')
      return crossover === 'found' ? CX_BIN : ''
    })
    const reap = def.reap ?? 'clean'
    p.scriptRust(RUST_ENGINE_BOTTLE_REAP_SURVIVORS, () => {
      if (reap === 'rejects') throw new Error('reap refused')
      return reap === 'kills'
        ? {
            found: [
              { pid: 4101, name: 'winedevice.exe' },
              { pid: 4102, name: 'services.exe' }
            ],
            terminated: 1,
            killed: 1,
            kept: []
          }
        : { found: [], terminated: 0, killed: 0, kept: [] }
    })

    const safety = safetyChannel(def, p)
    const requestRustInvoke = ((channel: string, args: unknown[]) =>
      channel === RUST_SAFETY_CHECK_REMOVAL ||
      channel === RUST_SAFETY_REMOVE_TREE
        ? safety(channel, args)
        : p.requestRustInvoke(
            channel as never,
            args as never
          )) as unknown as BottleRemovalDeps['requestRustInvoke']

    // Every helper run: scripted per kind, and the environment the TS added to the child recorded.
    const envs: Array<Record<string, unknown> | null> = []
    for (const kind of def.spawns) {
      p.scriptSpawn((argv: string[]) => {
        if (kind === 'throws') throw new Error('spawn failed')
        if (kind === 'deletes-bottle') {
          rmSync(join(bottlesRoot, argv[argv.indexOf('--bottle') + 1] ?? ''), {
            recursive: true,
            force: true
          })
        }
        return OK
      })
    }
    const spawnAsync = ((
      command: string,
      args: string[],
      options?: { timeout?: number; env?: Record<string, string> }
    ) => {
      const given = options?.env
      envs.push(
        given
          ? {
              added: Object.keys(given)
                .filter((name) => given[name] !== process.env[name])
                .sort(),
              WINEPREFIX: given.WINEPREFIX ?? null,
              CX_ROOT: given.CX_ROOT ?? null
            }
          : null
      )
      return p.runHelper([command, ...args], options?.timeout)
    }) as unknown as BottleRemovalDeps['spawnAsync']

    const libraryManagers = Object.fromEntries(
      ['sideload', 'gog', 'legendary', 'nile', 'steam'].map((runner) => [
        runner,
        { getListOfGames: () => [] }
      ])
    )
    const deps = {
      spawnAsync,
      paths,
      steamBottle,
      requestRustInvoke,
      steamLaunchRuntime: createTestSteamLaunchRuntime({ clock: p.clock }),
      config,
      libraryManagers
    } as unknown as BottleRemovalDeps

    const referentRoot = join(home, 'precious-referent')
    const before = bottlesManifest(bottlesRoot)
    const referentBefore = bottlesManifest(referentRoot)
    const result = await removePerGameBridgeBottle(deps, appId)
    const after = bottlesManifest(bottlesRoot)
    const referentAfter = bottlesManifest(referentRoot)

    const step = recordStep(p, 'removePerGameBridgeBottle', { appId }, result)
    if (step.spawns.length !== envs.length) {
      throw new Error(
        `${def.id}: ${envs.length} helper runs were made, the step records ${step.spawns.length}`
      )
    }
    if (step.spawns.length !== def.spawns.length) {
      throw new Error(
        `${def.id}: ${def.spawns.length} helper runs were scripted, the steps record ${step.spawns.length}`
      )
    }
    const recorded: GoldenStep = {
      ...step,
      tree: {
        before,
        after,
        referent: { before: referentBefore, after: referentAfter },
        spawnEnv: envs
      }
    }

    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, {
        family: FAMILY,
        case: def.id,
        tag: 'none',
        seed: {
          config: {
            appId,
            target: def.target ?? 'dir',
            link,
            bottleName: storedBottleName,
            wineCrossoverBottle
          },
          files: seeded
        },
        steps: [recorded]
      }),
      MODE
    )
  })
}

describe('steam bridge oracle: bottle_remove', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, BOTTLE_REMOVE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, BOTTLE_REMOVE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, BOTTLE_REMOVE_FLOOR)
  })
})
