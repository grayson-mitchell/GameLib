/**
 * Phase 82 (FND-02; D-10, D-11, D-12, D-13), 95.1-15 and 95.3-15: the Steam bridge's destructive paths ask the Rust
 * guard before anything is deleted. The per-game bottle removal itself is Rust's (`engine_bottle_remove_bridge`, held by
 * the bottle_remove goldens and the engine's real-tree tests), and since 95.3-15 so is the whole bridge uninstall: the
 * removal and the owner's observation both run in `steambridge_uninstall` (95.3-07). These suites drive the real
 * bridge uninstall driver (`driveBridgeUninstall`, the route the router's uninstall takes when Rust answers `bridge`)
 * over a scripted `steambridge_uninstall`, and the real `removePerGameBridgeBottle` adapter (which `acfState.ts` still
 * calls) over the scripted `engine_bottle_remove_bridge`, with real tmp bottle trees. They pin what is sent (the app
 * id and the facts, never a bottle name), how each outcome reaches the uninstall route, and that TS touches no tree and
 * spawns nothing. No module is mocked; the one poll spy proves TS no longer observes the uninstall itself.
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
import { join, sep } from 'node:path'
import type { RequestRustInvoke } from 'backend/host'
import {
  RUST_ENGINE_BOTTLE_REMOVE_BRIDGE,
  RUST_STEAMBRIDGE_UNINSTALL
} from 'common/types/sidecarTransport'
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
import { DEFAULT_BRIDGE_BOTTLE_NAME, getBottleSteamappsDir } from '../bottle'
import { driveBridgeUninstall } from '../bridgeMaintenanceDriver'
import { removePerGameBridgeBottle } from '../bridgeBottleLifecycle'
import * as uninstallPollingModule from '../library/uninstallPolling'
import type { SteamGameHandle } from '../router/steamGameHandle'
import type { SteamGameInfo } from 'common/types/steam'

const APP_ID = '206040'
const TITLE = 'Avernum 4'

type Sent = [string, unknown]

interface RemoveCall {
  appId: string
  knownInstalls: { key?: string }[] | null
  selfKey?: string | null
  protectedRoots: string[]
  protectedNames: string[]
}

/** What `steambridge_uninstall` is sent: the app id and the facts, never a bottle name. */
interface UninstallCall {
  appId: string
  removal: { knownInstalls: unknown[] | null; selfKey?: string | null }
  observe: unknown
}

interface Harness {
  root: string
  deps: ManagerDeps
  steamGame: SteamGameHandle
  sent: Sent[]
  /** The `engine_bottle_remove_bridge` requests, in order. */
  removeCalls: RemoveCall[]
  /** The `steambridge_uninstall` requests, in order. */
  uninstallCalls: UninstallCall[]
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
    uninstallReply?: unknown
    otherGames?: GameInfo[]
  } = {}
): Harness {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-bridge-removal-'))
  const paths = createTestAppPaths(root)
  const sent: Sent[] = []
  const spawned: { bin: string; args: string[] }[] = []
  const channels: string[] = []
  const removeCalls: RemoveCall[] = []
  const uninstallCalls: UninstallCall[] = []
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
    if (channel === RUST_STEAMBRIDGE_UNINSTALL) {
      uninstallCalls.push(args[0] as UninstallCall)
      const reply = options.uninstallReply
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
    sendFrontendMessage: ((name: string, payload: unknown) => {
      sent.push([name, payload])
    }) as ManagerDeps['sendFrontendMessage'],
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
    sent,
    removeCalls,
    uninstallCalls,
    channels,
    spawned,
    bottleDir: (name) => getBottleDir(paths, name),
    steamapps: (name) => getBottleSteamappsDir(paths, name)
  }
}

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

const messages = (h: Harness, name: string): unknown[] =>
  h.sent.filter(([n]) => n === name).map(([, payload]) => payload)

/** Every string anywhere in a value, so a path check is not fooled by a longer sibling name. */
function stringsIn(value: unknown): string[] {
  if (typeof value === 'string') return [value]
  if (Array.isArray(value)) return value.flatMap(stringsIn)
  if (value !== null && typeof value === 'object') {
    return Object.values(value).flatMap(stringsIn)
  }
  return []
}

const statuses = (h: Harness): string[] =>
  messages(h, 'gameStatusUpdate').map((p) => (p as { status: string }).status)

beforeAll(() => initHeadless())

describe('bridge uninstall never reaches the shared bottle (G-95-3, T-95-52)', () => {
  let h: Harness
  let pollSpy: jest.SpyInstance

  beforeEach(() => {
    pollSpy = jest
      .spyOn(uninstallPollingModule, 'pollUninstallOnce')
      .mockResolvedValue(undefined)
  })

  afterEach(() => {
    pollSpy.mockRestore()
    rmSync(h.root, { recursive: true, force: true })
  })

  it('an install left in the shared GameLibSteamBridge bottle is never touched by an uninstall', async () => {
    // The per-game bottle was never made, so Rust answers absent.
    h = makeHarness({ uninstallReply: { outcome: 'absent' } })
    // The shared bottle holds the title's manifest and an install dir.
    seedBottle(h, DEFAULT_BRIDGE_BOTTLE_NAME)
    const installDir = join(
      h.steamapps(DEFAULT_BRIDGE_BOTTLE_NAME),
      'common',
      TITLE
    )
    const manifestPath = join(
      h.steamapps(DEFAULT_BRIDGE_BOTTLE_NAME),
      `appmanifest_${APP_ID}.acf`
    )
    mkdirSync(installDir, { recursive: true })
    writeFileSync(join(installDir, 'Avernum4.exe'), 'binary-stub')

    const result = await driveBridgeUninstall(h.steamGame)

    expect(result).toEqual({ stdout: '', stderr: '' })
    // Nothing under the shared bottle was removed, and TS spawned nothing.
    expect(existsSync(join(installDir, 'Avernum4.exe'))).toBe(true)
    expect(existsSync(manifestPath)).toBe(true)
    expect(existsSync(h.bottleDir(DEFAULT_BRIDGE_BOTTLE_NAME))).toBe(true)
    expect(h.spawned).toEqual([])
    // Rust was asked once, about the appId only: no bottle name, and no path under the shared bottle.
    expect(h.uninstallCalls).toHaveLength(1)
    expect(h.uninstallCalls[0]?.appId).toBe(APP_ID)
    const shared = h.bottleDir(DEFAULT_BRIDGE_BOTTLE_NAME)
    expect(
      stringsIn(h.uninstallCalls).filter(
        (text) => text === shared || text.startsWith(shared + sep)
      )
    ).toEqual([])
    expect(h.channels).not.toContain(RUST_ENGINE_BOTTLE_REMOVE_BRIDGE)
    // The observation is Rust's (95.3-07): TS runs no poll of its own.
    expect(pollSpy).not.toHaveBeenCalled()
    expect(messages(h, 'removalRefusedNotice')).toEqual([])
  })
})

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

  describe('through the uninstall route (D-13)', () => {
    let pollSpy: jest.SpyInstance

    beforeEach(() => {
      pollSpy = jest
        .spyOn(uninstallPollingModule, 'pollUninstallOnce')
        .mockResolvedValue(undefined)
    })
    afterEach(() => pollSpy.mockRestore())

    it('a refused bottle pushes the generic notice, settles the tile and keeps the bottle', async () => {
      seedPerGame({
        uninstallReply: { outcome: 'refused', reason: 'rust-invoke-failed' }
      })

      const result = await driveBridgeUninstall(h.steamGame)

      expect(result.refused).toBe(true)
      expect(result.failed).toBeUndefined()
      expect(existsSync(bottleDir)).toBe(true)
      expect(h.spawned).toEqual([])
      expect(pollSpy).not.toHaveBeenCalled()
      expect(messages(h, 'removalRefusedNotice')).toEqual([
        {
          kind: 'remove-bottle',
          outcome: 'refused',
          reason: 'rust-invoke-failed',
          title: TITLE,
          appName: APP_ID,
          runner: 'steam'
        }
      ])
      expect(messages(h, 'steamRequestNotice')).toEqual([])
      expect(statuses(h).at(-1)).toBe('done')
    })

    it('a failed removal fails the uninstall with the uninstall-failed notice and no poll', async () => {
      seedPerGame({
        uninstallReply: { outcome: 'error', error: 'delete-failed' }
      })

      const result = await driveBridgeUninstall(h.steamGame)

      expect(result.failed).toBe(true)
      expect(result.stderr).toContain('delete-failed')
      expect(pollSpy).not.toHaveBeenCalled()
      expect(messages(h, 'removalRefusedNotice')).toEqual([])
      expect(messages(h, 'steamRequestNotice')).toHaveLength(1)
    })

    it('a yes completes in Rust: one op call carrying this game and the guard facts, no TS poll, no refusal notice', async () => {
      seedPerGame()

      const result = await driveBridgeUninstall(h.steamGame)

      expect(result).toEqual({ stdout: '', stderr: '' })
      expect(h.uninstallCalls).toHaveLength(1)
      const request = h.uninstallCalls[0] as UninstallCall
      expect(request.appId).toBe(APP_ID)
      expect(request.removal.selfKey).toBe(`steam:${APP_ID}`)
      expect(Array.isArray(request.removal.knownInstalls)).toBe(true)
      expect(stringsIn(request)).not.toContain(PER_GAME)
      expect(existsSync(join(bottleDir, 'cxbottle.conf'))).toBe(true)
      expect(pollSpy).not.toHaveBeenCalled()
      expect(messages(h, 'removalRefusedNotice')).toEqual([])
      expect(h.spawned).toEqual([])
    })
  })
})
