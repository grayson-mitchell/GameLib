/**
 * bridgeMaintenanceDriver.ts (95.3-14): the TS drivers over the Rust bridge maintenance ops.
 *
 * Over a scripted `requestRustInvoke` and the real test deps (no module mocks): the arguments each op is sent, the
 * mapping of each typed answer to the result the router reads, the TS notices that stay TS (OD-F), and the TS-only state
 * the drivers keep.
 */
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import type { RequestRustInvoke } from 'backend/host'
import { initHeadless } from 'backend/logger'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import {
  createTestManagerDeps,
  createTestManagers
} from 'backend/testUtils/testServices'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import type { ManagerDeps } from 'backend/services/types'
import type { GameInfo } from 'common/types'
import type { SteamGameInfo } from 'common/types/steam'
import { getBottleSteamappsDir } from '../bottle'
import { driveBridgeUninstall } from '../bridgeMaintenanceDriver'
import type { SteamGameHandle } from '../router/steamGameHandle'

const APP_ID = '206040'
const TITLE = 'Avernum 4'
const BOTTLE = `GameLibSteamBridge-${APP_ID}`

interface Call {
  channel: string
  args: unknown[]
}

/** A reply value, an Error to reject with, or a function answering the call. */
type Answer = unknown

interface HarnessOptions {
  otherGames?: GameInfo[]
}

interface Harness {
  root: string
  deps: ManagerDeps
  game: SteamGameHandle
  calls: Call[]
  sent: [string, unknown][]
}

function makeHarness(
  script: Record<string, Answer>,
  options: HarnessOptions = {}
): Harness {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-bridge-maintenance-'))
  const paths = createTestAppPaths(root)
  const calls: Call[] = []
  const sent: [string, unknown][] = []
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    calls.push({ channel, args })
    if (!(channel in script)) {
      return Promise.reject(new Error(`unscripted:${channel}`))
    }
    const answer = script[channel]
    if (answer instanceof Error) return Promise.reject(answer)
    if (typeof answer === 'function') {
      return Promise.resolve(
        (answer as (call: Call) => unknown)({ channel, args })
      )
    }
    return Promise.resolve(answer)
  }) as unknown as RequestRustInvoke
  const managers = createTestManagers().library
  const otherGames = options.otherGames ?? []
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
    }) as ManagerDeps['sendFrontendMessage']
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
  const game = {
    appId: APP_ID,
    deps,
    getGameInfo: () => deps.steamSession.libraryState.library.get(APP_ID),
    findGameInfo: () => undefined
  } as unknown as SteamGameHandle
  return { root, deps, game, calls, sent }
}

const of = (h: Harness, channel: string) =>
  h.calls.filter((c) => c.channel === channel)
const messages = (h: Harness, name: string): unknown[] =>
  h.sent.filter(([n]) => n === name).map(([, payload]) => payload)
const statuses = (h: Harness): string[] =>
  messages(h, 'gameStatusUpdate').map((p) => (p as { status: string }).status)

beforeAll(() => initHeadless())

describe('bridgeMaintenanceDriver.driveBridgeUninstall', () => {
  let h: Harness
  afterEach(() => {
    rmSync(h.root, { recursive: true, force: true })
  })

  const OTHER = {
    runner: 'gog',
    app_name: 'gog-1',
    title: 'Other Game',
    is_installed: true,
    install: { install_path: '/other', platform: 'windows' },
    extra: { reqs: [] },
    canRunOffline: true,
    installable: true
  } as unknown as GameInfo

  it.each(['removed', 'absent'])(
    '%s answers an empty result and leaves the tile to Rust: no notice, no status frame from TS',
    async (outcome) => {
      h = makeHarness({ steambridge_uninstall: { outcome } })

      const result = await driveBridgeUninstall(h.game)

      expect(result).toEqual({ stdout: '', stderr: '' })
      expect(h.calls.map((c) => c.channel)).toEqual(['steambridge_uninstall'])
      expect(messages(h, 'removalRefusedNotice')).toEqual([])
      expect(messages(h, 'steamRequestNotice')).toEqual([])
      expect(statuses(h)).toEqual([])
    }
  )

  it('sends the app id, the removal facts and the observation facts, in the one object', async () => {
    h = makeHarness({ steambridge_uninstall: { outcome: 'removed' } })

    await driveBridgeUninstall(h.game)

    const [args] = of(h, 'steambridge_uninstall')[0]?.args as [
      Record<string, unknown>
    ]
    expect(Object.keys(args).sort()).toEqual(['appId', 'observe', 'removal'])
    expect(args.appId).toBe(APP_ID)
    expect(args.removal).toMatchObject({
      selfKey: `steam:${APP_ID}`,
      protectedRoots: expect.any(Array),
      protectedNames: expect.any(Array)
    })
    expect(
      Array.isArray((args.removal as { knownInstalls: unknown }).knownInstalls)
    ).toBe(true)
    expect(args.observe).toEqual({
      roots: {
        steamRoot: '/steam',
        bottleSteamappsRoot: expect.any(String),
        bridgeSteamappsRoot: getBottleSteamappsDir(h.deps.paths, BOTTLE)
      },
      bridgeAuthoritative: false
    })
  })

  it('never sends a bottle name or path as a removal target (the per-game bottle is derived in Rust)', async () => {
    h = makeHarness({ steambridge_uninstall: { outcome: 'removed' } })

    await driveBridgeUninstall(h.game)

    const [args] = of(h, 'steambridge_uninstall')[0]?.args as [
      { appId: string; removal: object; observe: object }
    ]
    // The only place the bottle's directory appears is the observation's root, which the observe schema carries.
    const { observe: _observe, ...target } = args
    expect(JSON.stringify(target)).not.toContain(BOTTLE)
    expect(Object.keys(args.removal).sort()).toEqual([
      'knownInstalls',
      'protectedNames',
      'protectedRoots',
      'selfKey'
    ])
    for (const key of Object.keys(args)) {
      expect(key).not.toMatch(/bottle/i)
    }
  })

  it('reads the removal facts from the one bridgeRemovalFacts, including another store game', async () => {
    h = makeHarness(
      { steambridge_uninstall: { outcome: 'removed' } },
      { otherGames: [OTHER] }
    )

    await driveBridgeUninstall(h.game)

    const [args] = of(h, 'steambridge_uninstall')[0]?.args as [
      { removal: { knownInstalls: { key?: string }[] } }
    ]
    expect(args.removal.knownInstalls.map((k) => k.key)).toContain('gog:gog-1')
  })

  it('a removal-facts read failure sends knownInstalls: null, so the engine guard refuses', async () => {
    h = makeHarness({ steambridge_uninstall: { outcome: 'removed' } })
    ;(h.deps as unknown as { steamBottle: unknown }).steamBottle = {
      configStore: () => {
        throw new Error('config unreadable at /Users/someone/secret')
      }
    }

    await driveBridgeUninstall(h.game)

    const [args] = of(h, 'steambridge_uninstall')[0]?.args as [
      { removal: Record<string, unknown> }
    ]
    expect(args.removal).toEqual({
      knownInstalls: null,
      selfKey: `steam:${APP_ID}`,
      protectedRoots: [],
      protectedNames: []
    })
  })

  it('an unresolvable bridge root falls back to the roots without it', async () => {
    h = makeHarness({ steambridge_uninstall: { outcome: 'removed' } })
    ;(
      h.deps.steamLaunchRuntime.drmRunners as unknown as {
        getDrmBridgeRunner: () => never
      }
    ).getDrmBridgeRunner = () => {
      throw new Error('no runner table')
    }

    await expect(driveBridgeUninstall(h.game)).resolves.toEqual({
      stdout: '',
      stderr: ''
    })

    const [args] = of(h, 'steambridge_uninstall')[0]?.args as [
      { observe: { roots: { bridgeSteamappsRoot: string | null } } }
    ]
    expect(args.observe.roots.bridgeSteamappsRoot).toBeNull()
  })

  it('a refusal runs the removal-refusal notice and one done, and answers refused', async () => {
    h = makeHarness({
      steambridge_uninstall: { outcome: 'refused', reason: 'is-protected-root' }
    })

    const result = await driveBridgeUninstall(h.game)

    expect(result).toEqual({
      stdout: '',
      stderr: 'is-protected-root',
      refused: true
    })
    expect(messages(h, 'removalRefusedNotice')).toEqual([
      {
        kind: 'remove-bottle',
        outcome: 'refused',
        reason: 'is-protected-root',
        title: TITLE,
        appName: APP_ID,
        runner: 'steam'
      }
    ])
    expect(statuses(h)).toEqual(['done'])
    expect(messages(h, 'steamRequestNotice')).toEqual([])
  })

  it('a refusal naming another game carries that game in the notice', async () => {
    h = makeHarness(
      {
        steambridge_uninstall: {
          outcome: 'refused',
          reason: 'nested-known-install',
          otherKey: 'gog:gog-1'
        }
      },
      { otherGames: [OTHER] }
    )

    const result = await driveBridgeUninstall(h.game)

    expect(result.refused).toBe(true)
    expect(messages(h, 'removalRefusedNotice')).toEqual([
      expect.objectContaining({
        reason: 'nested-known-install',
        otherTitle: 'Other Game'
      })
    ])
    expect(statuses(h)).toEqual(['done'])
  })

  it('an error runs the uninstall-failed notice with the next notice seq and answers failed', async () => {
    h = makeHarness({
      steambridge_uninstall: {
        outcome: 'error',
        error: 'Bottle removal for app 206040 did not complete (delete-failed)'
      },
      steampoll_next_notice_seq: 41
    })

    const result = await driveBridgeUninstall(h.game)

    expect(result).toEqual({
      stdout: '',
      stderr:
        'Failed to remove bridge bottle: Bottle removal for app 206040 did not complete (delete-failed)',
      failed: true
    })
    expect(messages(h, 'steamRequestNotice')).toEqual([
      { appId: APP_ID, title: TITLE, kind: 'uninstall-failed', seq: 41 }
    ])
    expect(messages(h, 'removalRefusedNotice')).toEqual([])
  })

  it('an unreadable answer fails the uninstall, never reads as removed', async () => {
    h = makeHarness({
      steambridge_uninstall: { outcome: 'gone' },
      steampoll_next_notice_seq: 3
    })

    const result = await driveBridgeUninstall(h.game)

    expect(result.failed).toBe(true)
    expect(result.stderr).toBe(
      'Failed to remove bridge bottle: Bottle removal answered unexpectedly'
    )
  })

  it('an observe-failed rejection is rethrown, as the TS observe rejection was', async () => {
    const rejection = new Error('steambridge_uninstall:observe-failed')
    h = makeHarness({ steambridge_uninstall: rejection })

    await expect(driveBridgeUninstall(h.game)).rejects.toBe(rejection)
    expect(messages(h, 'steamRequestNotice')).toEqual([])
  })

  it.each([
    'steambridge:not-ready',
    'steambridge:shutting-down',
    'steambridge_uninstall:not-macos',
    'a transport failure at /Users/someone/secret'
  ])('any other rejection (%s) fails the uninstall', async (word) => {
    h = makeHarness({
      steambridge_uninstall: new Error(word),
      steampoll_next_notice_seq: 5
    })

    const result = await driveBridgeUninstall(h.game)

    expect(result).toEqual({
      stdout: '',
      stderr:
        'Failed to remove bridge bottle: Bottle removal answered unexpectedly',
      failed: true
    })
    expect(messages(h, 'steamRequestNotice')).toHaveLength(1)
  })
})
