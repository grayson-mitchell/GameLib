/**
 * Phase 82 (FND-02; D-10, D-11, D-12), 95.1-15: the Steam bridge's per-game bottle removal asks the Rust guard before
 * anything is deleted. The removal itself is Rust's (`engine_bottle_remove_bridge`, held by the bottle_remove goldens and
 * the engine's real-tree tests). This suite drives the real `removePerGameBridgeBottle` adapter (which `acfState.ts`
 * calls) over the scripted op, with real tmp bottle trees. It pins what is sent (the app id and the facts, never a bottle
 * name), how each outcome is answered, and that TS touches no tree and spawns nothing. No module is mocked. The bridge
 * uninstall is Rust's alone since 98.2-11: G-95-3 and D-13 are held by `uninstall_native.rs` and the gamelib-app goldens.
 */
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  rmSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import type { RequestRustInvoke } from 'backend/host'
import { RUST_ENGINE_BOTTLE_REMOVE_BRIDGE } from 'common/types/sidecarTransport'
import { initHeadless } from 'backend/logger'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import {
  createTestManagerDeps,
  createTestManagers
} from 'backend/testUtils/testServices'
import type { ManagerDeps } from 'backend/services/types'
import type { GameInfo } from 'common/types'
import { createTestEngineTransport } from 'backend/testUtils/testEngineTransport'
import { getBottleDir } from 'backend/enginewine/twin'
import { getBottleSteamappsDir } from '../bottle'
import { removePerGameBridgeBottle } from '../bridgeBottleLifecycle'
import type { SteamGameHandle } from '../router/steamGameHandle'
import type { SteamGameInfo } from 'common/types/steam'

const APP_ID = '206040'
const TITLE = 'Avernum 4'

interface RemoveCall {
  appId: string
  knownInstalls: { key?: string }[] | null
  selfKey?: string | null
  protectedRoots: string[]
  protectedNames: string[]
}

interface Harness {
  root: string
  deps: ManagerDeps
  steamGame: SteamGameHandle
  /** The `engine_bottle_remove_bridge` requests, in order. */
  removeCalls: RemoveCall[]
  /** The `steambridge_uninstall` requests, in order. */
  /** Every channel asked of Rust, in order. */
  channels: string[]
  spawned: { bin: string; args: string[] }[]
  /** The tmp bottle dir for a bottle name (what getBottleDir resolves). */
  bottleDir: (name: string) => string
  steamapps: (name: string) => string
}

function makeHarness(
  options: {
    /** What the scripted Rust removal answers; a function may throw to script a rejection. */
    removeReply?: unknown
    /** What the scripted Rust bridge uninstall answers; a function may throw to script a rejection. */
    otherGames?: GameInfo[]
  } = {}
): Harness {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-bridge-removal-'))
  const paths = createTestAppPaths(root)
  const spawned: { bin: string; args: string[] }[] = []
  const channels: string[] = []
  const removeCalls: RemoveCall[] = []
  const engineTransport = createTestEngineTransport()
  const requestRustInvoke: RequestRustInvoke = (async (
    channel: string,
    args: unknown[]
  ) => {
    channels.push(channel)
    if (channel === RUST_ENGINE_BOTTLE_REMOVE_BRIDGE) {
      removeCalls.push(args[0] as RemoveCall)
      const reply = options.removeReply
      return typeof reply === 'function'
        ? (reply as () => unknown)()
        : (reply ?? { outcome: 'removed' })
    }
    return (
      engineTransport.requestRustInvoke as (
        c: string,
        a: unknown[]
      ) => Promise<unknown>
    )(channel, args)
  }) as RequestRustInvoke
  const managers = createTestManagers().library
  const otherGames = options.otherGames ?? []
  // Every manager answers its list (a manager that throws reads as an unknown known-installs list).
  const libraryManagers = Object.fromEntries(
    Object.entries(managers).map(([runner, manager]) => [
      runner,
      {
        ...manager,
        getListOfGames: () => (runner === 'gog' ? otherGames : []),
        getGame: (appName: string) => ({
          getGameInfo: () => otherGames.find((g) => g.app_name === appName)
        })
      }
    ])
  ) as unknown as ManagerDeps['libraryManagers']
  const deps = createTestManagerDeps({
    paths,
    config: createTestGlobalConfig({ defaultSteamPath: "'/steam'" }),
    libraryManagers,
    requestRustInvoke,
    // TS spawns nothing for the removal; any spawn is recorded so a test can pin that.
    spawnAsync: ((bin: string, args: string[]) => {
      spawned.push({ bin, args })
      return Promise.resolve({ code: 0, stdout: '', stderr: '' })
    }) as ManagerDeps['spawnAsync']
  })
  steamLibraryTestHandle(deps.steamSession.libraryState).set(APP_ID, {
    runner: 'steam',
    app_name: APP_ID,
    title: TITLE,
    art_cover: '',
    art_square: '',
    is_installed: true,
    install: {},
    extra: { reqs: [] },
    canRunOffline: true,
    installable: true
  } as SteamGameInfo)
  // The platforms-captured gate returns at once, so no metadata fetch is attempted.
  deps.stores.steam.steamMetadataStore.set(APP_ID, {
    art_cover: '',
    art_square: '',
    extra: { reqs: [] },
    platformsCaptured: true
  } as never)
  const steamGame = {
    appId: APP_ID,
    deps,
    getGameInfo: () => deps.steamSession.libraryState.library.get(APP_ID),
    findGameInfo: () => undefined
  } as unknown as SteamGameHandle
  return {
    root,
    deps,
    steamGame,
    removeCalls,
    channels,
    spawned,
    bottleDir: (name) => getBottleDir(paths, name),
    steamapps: (name) => getBottleSteamappsDir(paths, name)
  }
}

beforeAll(() => initHeadless())

/** A bottle that findBridgeInstallBottle sees: provisioned (cxbottle.conf) with the appId's manifest. */
function seedBottle(h: Harness, name: string): void {
  const dir = h.bottleDir(name)
  mkdirSync(join(dir, 'drive_c'), { recursive: true })
  writeFileSync(join(dir, 'cxbottle.conf'), '[Bottle]\n')
  mkdirSync(join(h.steamapps(name), 'common'), { recursive: true })
  writeFileSync(
    join(h.steamapps(name), `appmanifest_${APP_ID}.acf`),
    '"AppState"\n{\n}\n'
  )
}

describe('per-game bridge bottle removal (D-11, D-12, D-16, 95.1-15)', () => {
  const PER_GAME = `GameLibSteamBridge-${APP_ID}`
  let h: Harness
  let bottleDir: string

  function seedPerGame(options?: Parameters<typeof makeHarness>[0]): void {
    h = makeHarness(options)
    seedBottle(h, PER_GAME)
    bottleDir = h.bottleDir(PER_GAME)
  }

  afterEach(() => {
    rmSync(h.root, { recursive: true, force: true })
  })

  it('removed: one Rust call carrying this game, the guard facts and the other games, and TS touches nothing', async () => {
    const other = {
      runner: 'gog',
      app_name: 'gog-1',
      title: 'Other',
      is_installed: true,
      install: { install_path: join(tmpdir(), 'gog-1-install') }
    } as unknown as GameInfo
    seedPerGame({ otherGames: [other] })

    const result = await removePerGameBridgeBottle(h.deps, APP_ID)

    expect(result).toEqual({ status: 'removed' })
    expect(h.channels).toEqual([RUST_ENGINE_BOTTLE_REMOVE_BRIDGE])
    expect(h.removeCalls).toHaveLength(1)
    const request = h.removeCalls[0] as RemoveCall
    expect(request.appId).toBe(APP_ID)
    expect(request.selfKey).toBe(`steam:${APP_ID}`)
    expect(request.knownInstalls).toHaveLength(1)
    expect(Array.isArray(request.protectedRoots)).toBe(true)
    expect(request.protectedNames).toEqual([])
    // The bottle is on disk and stays: deletion is Rust's, so a TS that touched it would show here.
    expect(existsSync(join(bottleDir, 'cxbottle.conf'))).toBe(true)
    expect(h.spawned).toEqual([])
  })

  it('a Rust refusal reaches the caller with its reason and touches nothing in TS', async () => {
    seedPerGame({
      removeReply: { outcome: 'refused', reason: 'rust-invoke-failed' }
    })

    const result = await removePerGameBridgeBottle(h.deps, APP_ID)

    expect(result).toEqual({ status: 'refused', reason: 'rust-invoke-failed' })
    expect(existsSync(join(bottleDir, 'cxbottle.conf'))).toBe(true)
    expect(h.spawned).toEqual([])
  })

  it('D-16: a bottle holding another store game is refused naming that game', async () => {
    seedPerGame({
      removeReply: {
        outcome: 'refused',
        reason: 'nested-known-install',
        otherKey: 'gog:gog-1'
      }
    })

    const result = await removePerGameBridgeBottle(h.deps, APP_ID)

    expect(result).toEqual({
      status: 'refused',
      reason: 'nested-known-install',
      otherKey: 'gog:gog-1'
    })
    expect(existsSync(bottleDir)).toBe(true)
  })

  it('WR-09: a failure after the delete ran is an error, not removed', async () => {
    seedPerGame({
      removeReply: { outcome: 'failed', reason: 'guard-objects-after-cxbottle' }
    })

    const result = await removePerGameBridgeBottle(h.deps, APP_ID)

    expect(result.status).toBe('error')
  })

  it('an absent bottle is answered absent', async () => {
    h = makeHarness({ removeReply: { outcome: 'absent' } })

    const result = await removePerGameBridgeBottle(h.deps, APP_ID)

    expect(result).toEqual({ status: 'absent' })
    expect(h.channels).toEqual([RUST_ENGINE_BOTTLE_REMOVE_BRIDGE])
  })

  it('a rejected call answers an error and never throws', async () => {
    h = makeHarness({
      removeReply: () => {
        throw new Error('engine_bottle_remove_bridge:bad-args')
      }
    })

    const result = await removePerGameBridgeBottle(h.deps, APP_ID)

    expect(result).toEqual({
      status: 'error',
      error: 'Bottle removal answered unexpectedly'
    })
  })
})
