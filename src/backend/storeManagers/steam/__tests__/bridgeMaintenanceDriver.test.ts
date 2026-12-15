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
import * as logger from 'backend/logger'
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
import {
  driveBridgeUninstall,
  driveBridgeUpdate,
  driveBridgeVerify,
  type MaintenanceCollaborators
} from '../bridgeMaintenanceDriver'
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
  /** Replaces the prefetch op's answer (`steambridge_drm_prefetch`, 97.1-12); the default answers `{ status: 'ok' }`. */
  prefetch?: (args: unknown) => Promise<unknown>
  /** A registered DRM runner's bin dir. */
  drmRunnerBinDir?: string
  /** The phase the Rust bridged session answers (`steambridge_session_phase`); the default is no session. */
  sessionPhase?: 'starting' | 'running'
  /** The phase question rejects (Rust not ready, shutting down, a timeout): an unreadable phase reads as running (WR-02). */
  sessionPhaseRejects?: boolean
}

interface Harness {
  root: string
  deps: ManagerDeps
  game: SteamGameHandle
  calls: Call[]
  sent: [string, unknown][]
  /** Every Rust channel called and every DRM tail run, in order. */
  events: string[]
  prefetches: unknown[]
  /** The args of every `steambridge_session_phase` the drivers asked. */
  phaseAsks: unknown[][]
}

function makeHarness(
  script: Record<string, Answer>,
  options: HarnessOptions = {}
): Harness {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-bridge-maintenance-'))
  const paths = createTestAppPaths(root)
  const calls: Call[] = []
  const sent: [string, unknown][] = []
  const events: string[] = []
  const prefetches: unknown[] = []
  const phaseAsks: unknown[][] = []
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    // 97.1-12 (D-15): the DRM tail asks Rust's prefetch op. It is answered here and kept out of `calls`; the tail is one
    // `'tail'` event in `events` and its args in `prefetches`.
    if (channel === 'steambridge_drm_prefetch') {
      events.push('tail')
      prefetches.push(args[0])
      return options.prefetch?.(args[0]) ?? Promise.resolve({ status: 'ok' })
    }
    // 96.2-18: the running check asks Rust for the bridged session's phase (`steambridge_session_phase`). It is answered here
    // and kept out of `calls` and `events`, which hold the op channels the cases pin; `phaseAsks` records it.
    if (channel === 'steambridge_session_phase') {
      phaseAsks.push(args)
      if (options.sessionPhaseRejects) {
        return Promise.reject(new Error('steambridge:not-ready'))
      }
      return Promise.resolve({ phase: options.sessionPhase ?? null })
    }
    calls.push({ channel, args })
    events.push(channel)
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
  if (options.drmRunnerBinDir !== undefined) {
    const binDir = options.drmRunnerBinDir
    Object.assign(deps.steamLaunchRuntime.drmRunners, {
      getDrmBridgeRunner: () => ({}),
      drmRunnerBinDir: () => binDir
    })
  }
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
  return { root, deps, game, calls, sent, events, prefetches, phaseAsks }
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
    // 97.3-12: the root resolves from the stock settings now (the runner arm is Rust's), so the failing read is CrossOver's wine.
    ;(
      h.deps.steamBottle as unknown as { resolveCrossoverWine: () => never }
    ).resolveCrossoverWine = () => {
      throw new Error('no crossover table')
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

const DONE = { status: 'done' }
const STEAMSTUB = { drmWrapper: 'steamstub', cegMarkers: ['.bind'] }
const SETTINGS = { wineCrossoverBottle: BOTTLE }

type EngineDecision = { settings: object } | { skipped: string }

/** The engine decision a test scripts for the redist pass; `calls` counts how often the driver asked. */
function engineOf(decision: EngineDecision | Error = { settings: SETTINGS }) {
  const calls: unknown[][] = []
  const collab = {
    resolveSettings: (...args: unknown[]) => {
      calls.push(args)
      return decision instanceof Error
        ? Promise.reject(decision)
        : Promise.resolve(decision)
    }
  } as unknown as MaintenanceCollaborators
  return { collab, calls }
}

/** An engine decision that, while the settings are read, has the user cancel the app's registered run. */
function cancellingEngine(h: () => Harness) {
  return {
    resolveSettings: () => {
      h().deps.aborts.call(APP_ID)
      return Promise.resolve({ settings: SETTINGS })
    }
  } as unknown as MaintenanceCollaborators
}

const updateOk = (drmPrefetch: unknown = null) => ({
  steambridge_update: { result: DONE, drmPrefetch },
  steambridge_install_finish: { sent: true }
})

describe('bridgeMaintenanceDriver.driveBridgeUpdate', () => {
  let h: Harness
  afterEach(() => {
    rmSync(h.root, { recursive: true, force: true })
  })
  const USER = { unattended: false, optInDlc: null }

  it('a user update sends the app id, the flags and the engine settings, then the owed finish, and answers the result', async () => {
    h = makeHarness(updateOk())

    const result = await driveBridgeUpdate(h.game, USER, engineOf().collab)

    expect(result).toEqual(DONE)
    expect(h.events).toEqual([
      'steambridge_update',
      'steambridge_install_finish'
    ])
    expect(of(h, 'steambridge_update')[0]?.args).toEqual([
      {
        appId: APP_ID,
        running: false,
        unattended: false,
        optInDlc: null,
        bottleSettings: SETTINGS
      }
    ])
    expect(of(h, 'steambridge_install_finish')[0]?.args).toEqual([
      { appId: APP_ID }
    ])
    // Rust sends the one `done` and the one toast through the finish: the driver sends nothing.
    expect(statuses(h)).toEqual([])
    expect(h.deps.steamInstallRuntime.autoUpdateAttempts.has(APP_ID)).toBe(
      false
    )
  })

  it('an unattended update records the attempt before the op runs and sends unattended', async () => {
    let recordedAtCall: boolean | undefined
    h = makeHarness({
      ...updateOk(),
      steambridge_update: () => {
        recordedAtCall =
          h.deps.steamInstallRuntime.autoUpdateAttempts.has(APP_ID)
        return { result: DONE, drmPrefetch: null }
      }
    })

    await driveBridgeUpdate(
      h.game,
      { unattended: true, optInDlc: null },
      engineOf().collab
    )

    expect(recordedAtCall).toBe(true)
    expect(
      (of(h, 'steambridge_update')[0]?.args[0] as { unattended: boolean })
        .unattended
    ).toBe(true)
  })

  it('an opt-in DLC change sends its ids, is never unattended and records no attempt', async () => {
    h = makeHarness(updateOk())

    await driveBridgeUpdate(
      h.game,
      { unattended: true, optInDlc: ['1001', '1002'] },
      engineOf().collab
    )

    expect(of(h, 'steambridge_update')[0]?.args[0]).toMatchObject({
      unattended: false,
      optInDlc: ['1001', '1002']
    })
    expect(h.deps.steamInstallRuntime.autoUpdateAttempts.has(APP_ID)).toBe(
      false
    )
  })

  it('an empty opt-in set is still an opt-in change (the user switched every DLC off)', async () => {
    h = makeHarness(updateOk())

    await driveBridgeUpdate(
      h.game,
      { unattended: false, optInDlc: [] },
      engineOf().collab
    )

    expect(
      (of(h, 'steambridge_update')[0]?.args[0] as { optInDlc: unknown })
        .optInDlc
    ).toEqual([])
  })

  it("a registered DRM runner's bin dir is never sent: Rust reads its own registry (97.3-11)", async () => {
    h = makeHarness(updateOk(), { drmRunnerBinDir: '/drm/bin' })

    await driveBridgeUpdate(h.game, USER, engineOf().collab)

    const args = of(h, 'steambridge_update')[0]?.args[0] as Record<
      string,
      unknown
    >
    expect(args).toMatchObject({ bottleSettings: SETTINGS })
    expect(args).not.toHaveProperty('wineserverBinDir')
  })

  it.each([
    ['a skip reason', { skipped: 'engine unavailable: none' }],
    ['a throw', new Error('decision exploded')]
  ])(
    'no usable engine (%s) sends redistSkipped, never settings, and the op still runs',
    async (_label, decision) => {
      h = makeHarness(updateOk())

      const result = await driveBridgeUpdate(
        h.game,
        USER,
        engineOf(decision).collab
      )

      expect(result).toEqual(DONE)
      const args = of(h, 'steambridge_update')[0]?.args[0] as Record<
        string,
        unknown
      >
      expect(typeof args.redistSkipped).toBe('string')
      expect('bottleSettings' in args).toBe(false)
      expect('wineserverBinDir' in args).toBe(false)
    }
  )

  it('a skip reason is cut to the longest the op takes', async () => {
    h = makeHarness(updateOk())

    await driveBridgeUpdate(
      h.game,
      USER,
      engineOf({ skipped: 'x'.repeat(2000) }).collab
    )

    expect(
      (of(h, 'steambridge_update')[0]?.args[0] as { redistSkipped: string })
        .redistSkipped
    ).toHaveLength(512)
  })

  it.each([
    [
      'a bridge launch in flight',
      (g: Harness) =>
        g.deps.steamSession.gameSession.bridgeLaunchesInFlight.set(
          APP_ID,
          Promise.resolve(true)
        )
    ]
  ])(
    'a running game (%s) decides nothing: running with redistSkipped, and the op refuses first',
    async (_label, makeRunning) => {
      const refusal = {
        status: 'error',
        error: 'Quit Avernum 4 before updating it.'
      }
      h = makeHarness({
        steambridge_update: { result: refusal, drmPrefetch: null },
        steambridge_install_finish: { sent: false }
      })
      makeRunning(h)
      const engine = engineOf()

      const result = await driveBridgeUpdate(h.game, USER, engine.collab)

      expect(result).toEqual(refusal)
      expect(engine.calls).toEqual([])
      const args = of(h, 'steambridge_update')[0]?.args[0] as Record<
        string,
        unknown
      >
      expect(args.running).toBe(true)
      expect(typeof args.redistSkipped).toBe('string')
      expect('bottleSettings' in args).toBe(false)
    }
  )

  it.each(['starting', 'running'] as const)(
    'a live Rust bridged session (%s) decides nothing: running with redistSkipped, and the op refuses first (96.2-18)',
    async (sessionPhase) => {
      const refusal = {
        status: 'error',
        error: 'Quit Avernum 4 before updating it.'
      }
      h = makeHarness(
        {
          steambridge_update: { result: refusal, drmPrefetch: null },
          steambridge_install_finish: { sent: false }
        },
        { sessionPhase }
      )
      const engine = engineOf()

      const result = await driveBridgeUpdate(h.game, USER, engine.collab)

      expect(result).toEqual(refusal)
      expect(h.phaseAsks).toEqual([[{ appId: APP_ID }]])
      expect(engine.calls).toEqual([])
      const args = of(h, 'steambridge_update')[0]?.args[0] as Record<
        string,
        unknown
      >
      expect(args.running).toBe(true)
      expect(typeof args.redistSkipped).toBe('string')
      expect('bottleSettings' in args).toBe(false)
    }
  )

  it('an unreadable Rust phase answer reads as running, never idle: the update goes to the op with running (96.2 WR-02)', async () => {
    const refusal = {
      status: 'error',
      error: 'Quit Avernum 4 before updating it.'
    }
    h = makeHarness(
      {
        steambridge_update: { result: refusal, drmPrefetch: null },
        steambridge_install_finish: { sent: false }
      },
      { sessionPhaseRejects: true }
    )
    const engine = engineOf()

    const result = await driveBridgeUpdate(h.game, USER, engine.collab)

    expect(result).toEqual(refusal)
    expect(engine.calls).toEqual([])
    const args = of(h, 'steambridge_update')[0]?.args[0] as Record<
      string,
      unknown
    >
    expect(args.running).toBe(true)
  })

  it('two concurrent updates make one op call and the joiner gets the same result', async () => {
    let release!: () => void
    const gate = new Promise<void>((resolve) => {
      release = resolve
    })
    h = makeHarness({
      steambridge_update: async () => {
        await gate
        return { result: DONE, drmPrefetch: null }
      },
      steambridge_install_finish: { sent: true }
    })
    const engine = engineOf()

    const first = driveBridgeUpdate(h.game, USER, engine.collab)
    const second = driveBridgeUpdate(h.game, USER, engine.collab)
    release()

    await expect(Promise.all([first, second])).resolves.toEqual([DONE, DONE])
    expect(of(h, 'steambridge_update')).toHaveLength(1)
    expect(of(h, 'steambridge_install_finish')).toHaveLength(1)
    expect(
      h.deps.steamSession.gameSession.nativeInstallsInFlight.has(APP_ID)
    ).toBe(false)
  })

  it('a queue-registered live signal is reused, not replaced, and survives the run', async () => {
    let during: AbortSignal | undefined
    h = makeHarness({
      ...updateOk(),
      steambridge_update: () => {
        during = h.deps.aborts.getSignal(APP_ID)
        return { result: DONE, drmPrefetch: null }
      }
    })
    const queue = h.deps.aborts.create(APP_ID)

    await driveBridgeUpdate(h.game, USER, engineOf().collab)

    expect(during).toBe(queue.signal)
    expect(h.deps.aborts.getSignal(APP_ID)).toBe(queue.signal)
  })

  it("an abort on the queue's signal during the op sends steaminstall_cancel by app id", async () => {
    h = makeHarness({
      ...updateOk(),
      steaminstall_cancel: true,
      steambridge_update: () => {
        h.deps.aborts.call(APP_ID)
        return { result: { status: 'abort' }, drmPrefetch: null }
      }
    })
    h.deps.aborts.create(APP_ID)

    const result = await driveBridgeUpdate(h.game, USER, engineOf().collab)

    expect(result).toEqual({ status: 'abort' })
    expect(of(h, 'steaminstall_cancel')).toHaveLength(1)
    expect(of(h, 'steaminstall_cancel')[0]?.args).toEqual([{ appId: APP_ID }])
  })

  it('with no signal registered it creates its own for the run and removes it after', async () => {
    let during: AbortSignal | undefined
    h = makeHarness({
      ...updateOk(),
      steambridge_update: () => {
        during = h.deps.aborts.getSignal(APP_ID)
        return { result: DONE, drmPrefetch: null }
      }
    })

    await driveBridgeUpdate(h.game, USER, engineOf().collab)

    expect(during).toBeDefined()
    expect(during?.aborted).toBe(false)
    expect(h.deps.aborts.has(APP_ID)).toBe(false)
  })

  it('a stale aborted controller is replaced, and the replacement is removed after', async () => {
    let during: AbortSignal | undefined
    h = makeHarness({
      ...updateOk(),
      steambridge_update: () => {
        during = h.deps.aborts.getSignal(APP_ID)
        return { result: DONE, drmPrefetch: null }
      }
    })
    const stale = h.deps.aborts.create(APP_ID)
    stale.abort()

    await expect(
      driveBridgeUpdate(h.game, USER, engineOf().collab)
    ).resolves.toEqual(DONE)

    expect(during).not.toBe(stale.signal)
    expect(during?.aborted).toBe(false)
    expect(h.deps.aborts.has(APP_ID)).toBe(false)
  })

  it('a SteamStub drmPrefetch runs the prefetch op once between the op and the finish', async () => {
    h = makeHarness(updateOk(STEAMSTUB))

    const result = await driveBridgeUpdate(h.game, USER, engineOf().collab)

    expect(result).toEqual(DONE)
    expect(h.events).toEqual([
      'steambridge_update',
      'tail',
      'steambridge_install_finish'
    ])
    expect(h.prefetches).toEqual([
      { appId: APP_ID, drmWrapper: 'steamstub', cegMarkers: ['.bind'] }
    ])
  })

  it('a prefetch that answers error is one warning and the update still sends the finish and answers its result', async () => {
    const warn = jest
      .spyOn(logger, 'logWarning')
      .mockImplementation(() => undefined)
    try {
      h = makeHarness(updateOk(STEAMSTUB), {
        prefetch: () =>
          Promise.resolve({
            status: 'error',
            step: 'component',
            cause: 'cdn down'
          })
      })

      await expect(
        driveBridgeUpdate(h.game, USER, engineOf().collab)
      ).resolves.toEqual(DONE)
      expect(h.events).toEqual([
        'steambridge_update',
        'tail',
        'steambridge_install_finish'
      ])
      expect(warn).toHaveBeenCalledTimes(1)
      expect(JSON.stringify(warn.mock.calls[0])).toContain('component')
    } finally {
      warn.mockRestore()
    }
  })

  it('a throwing tail still sends the finish and answers the update result', async () => {
    h = makeHarness(updateOk(STEAMSTUB), {
      prefetch: () => Promise.reject(new Error('cdn down'))
    })

    await expect(
      driveBridgeUpdate(h.game, USER, engineOf().collab)
    ).resolves.toEqual(DONE)
    expect(h.events).toEqual([
      'steambridge_update',
      'tail',
      'steambridge_install_finish'
    ])
  })

  it('a prefetch beside an error result is refused by the narrower, so no tail runs', async () => {
    h = makeHarness({
      steambridge_update: {
        result: { status: 'error', error: 'x' },
        drmPrefetch: STEAMSTUB
      },
      steambridge_install_finish: { sent: false }
    })

    const result = await driveBridgeUpdate(h.game, USER, engineOf().collab)

    expect(result.status).toBe('error')
    expect(h.prefetches).toEqual([])
  })

  it('a finish that rejects does not fail the update', async () => {
    h = makeHarness({
      steambridge_update: { result: DONE, drmPrefetch: null },
      steambridge_install_finish: new Error('steambridge:shutting-down')
    })

    await expect(
      driveBridgeUpdate(h.game, USER, engineOf().collab)
    ).resolves.toEqual(DONE)
  })

  it.each(['error', 'abort'])(
    'an %s from the op passes through with no TS done (Rust sent its own)',
    async (status) => {
      h = makeHarness({
        steambridge_update: {
          result: status === 'abort' ? { status } : { status, error: 'no' },
          drmPrefetch: null
        },
        steambridge_install_finish: { sent: false }
      })

      const result = await driveBridgeUpdate(h.game, USER, engineOf().collab)

      expect(result.status).toBe(status)
      expect(statuses(h)).toEqual([])
    }
  )

  it('a cancel that lands while the settings are read answers abort with one done and calls neither op', async () => {
    h = makeHarness({ ...updateOk(), steaminstall_cancel: true })
    h.deps.aborts.create(APP_ID)

    const result = await driveBridgeUpdate(
      h.game,
      USER,
      cancellingEngine(() => h)
    )

    expect(result).toEqual({ status: 'abort' })
    expect(of(h, 'steambridge_update')).toEqual([])
    expect(of(h, 'steambridge_install_finish')).toEqual([])
    expect(statuses(h)).toEqual(['done'])
  })

  it.each([
    ['steambridge:not-ready', 'error', 1],
    ['steambridge_update:bad-args', 'error', 1],
    ['steambridge_update:not-macos', 'error', 1],
    ['a transport failure at /Users/someone/secret', 'error', 1],
    ['steambridge:shutting-down', 'abort', 1],
    ['steambridge_update:panic', 'error', 0]
  ])(
    'an op that did not answer (%s) answers %s with %i done',
    async (word, status, dones) => {
      h = makeHarness({
        steambridge_update: new Error(word),
        steambridge_install_finish: { sent: false }
      })

      const result = await driveBridgeUpdate(h.game, USER, engineOf().collab)

      expect(result.status).toBe(status)
      expect(statuses(h).filter((s) => s === 'done')).toHaveLength(dones)
      expect(h.deps.steamSession.gameSession.nativeInstallsInFlight.size).toBe(
        0
      )
    }
  )
})

const verified = (repaired: boolean, drmPrefetch: unknown = null) => ({
  outcome: 'verified',
  repaired,
  report: 'follow-ups: shimTouched=true redistRan=false drmPrefetched=false',
  drmPrefetch
})

describe('bridgeMaintenanceDriver.driveBridgeVerify', () => {
  let h: Harness
  afterEach(() => {
    rmSync(h.root, { recursive: true, force: true })
  })

  it('sends the app id, running, busy and the engine settings in the strict tuple, and no finish', async () => {
    h = makeHarness({ steambridge_verify: verified(false) })

    await driveBridgeVerify(h.game, engineOf().collab)

    expect(h.events).toEqual(['steambridge_verify'])
    expect(of(h, 'steambridge_verify')[0]?.args).toEqual([
      {
        appId: APP_ID,
        running: false,
        busy: false,
        bottleSettings: SETTINGS
      }
    ])
  })

  it.each([
    [true, 'repaired'],
    [false, 'clean']
  ])(
    'a verified answer (repaired: %s) is the report and whether anything was repaired',
    async (repaired) => {
      h = makeHarness({ steambridge_verify: verified(repaired) })

      const result = await driveBridgeVerify(h.game, engineOf().collab)

      expect(result).toEqual({
        stdout:
          'follow-ups: shimTouched=true redistRan=false drmPrefetched=false',
        stderr: '',
        repaired
      })
    }
  )

  it('a cancelled answer is an abort, not an error', async () => {
    h = makeHarness({
      steambridge_verify: { outcome: 'cancelled', drmPrefetch: null }
    })

    await expect(driveBridgeVerify(h.game, engineOf().collab)).resolves.toEqual(
      { stdout: '', stderr: '', abort: true }
    )
  })

  it('an error answer throws its text, which the dispatcher catch shows', async () => {
    h = makeHarness({
      steambridge_verify: {
        outcome: 'error',
        error: 'Could not verify Avernum 4: disk full',
        drmPrefetch: null
      }
    })

    await expect(driveBridgeVerify(h.game, engineOf().collab)).rejects.toThrow(
      'Could not verify Avernum 4: disk full'
    )
  })

  it.each([
    ['an unknown outcome', { outcome: 'done', drmPrefetch: null }],
    ['no drmPrefetch', { outcome: 'cancelled' }],
    ['null', null]
  ])(
    'an unreadable answer (%s) throws, never reads as verified',
    async (_l, raw) => {
      h = makeHarness({ steambridge_verify: raw })

      await expect(
        driveBridgeVerify(h.game, engineOf().collab)
      ).rejects.toThrow('steambridge_verify:bad-reply')
    }
  )

  it('a rejection throws its word and releases the in-flight entry', async () => {
    h = makeHarness({
      steambridge_verify: new Error('steambridge_verify:not-macos')
    })

    await expect(driveBridgeVerify(h.game, engineOf().collab)).rejects.toThrow(
      'steambridge_verify:not-macos'
    )
    await Promise.resolve()
    expect(h.deps.steamSession.gameSession.nativeInstallsInFlight.size).toBe(0)
  })

  it('the app quitting answers abort, not an error', async () => {
    h = makeHarness({
      steambridge_verify: new Error('steambridge:shutting-down')
    })

    await expect(driveBridgeVerify(h.game, engineOf().collab)).resolves.toEqual(
      { stdout: '', stderr: '', abort: true }
    )
  })

  it('a running game is sent as running with redistSkipped and no engine decision', async () => {
    h = makeHarness({
      steambridge_verify: {
        outcome: 'error',
        error: 'Quit Avernum 4 before verifying it.',
        drmPrefetch: null
      }
    })
    h.deps.steamSession.gameSession.bridgeLaunchesInFlight.set(
      APP_ID,
      Promise.resolve(true)
    )
    const engine = engineOf()

    await expect(driveBridgeVerify(h.game, engine.collab)).rejects.toThrow(
      'Quit Avernum 4 before verifying it.'
    )

    expect(engine.calls).toEqual([])
    const args = of(h, 'steambridge_verify')[0]?.args[0] as Record<
      string,
      unknown
    >
    expect(args.running).toBe(true)
    expect(args.busy).toBe(false)
    expect(typeof args.redistSkipped).toBe('string')
    expect('bottleSettings' in args).toBe(false)
  })

  it.each(['starting', 'running'] as const)(
    'a live Rust bridged session (%s) is a running game: running with redistSkipped, no engine decision (96.2-18)',
    async (sessionPhase) => {
      h = makeHarness(
        {
          steambridge_verify: {
            outcome: 'error',
            error: 'Quit Avernum 4 before verifying it.',
            drmPrefetch: null
          }
        },
        { sessionPhase }
      )
      const engine = engineOf()

      await expect(driveBridgeVerify(h.game, engine.collab)).rejects.toThrow(
        'Quit Avernum 4 before verifying it.'
      )

      expect(h.phaseAsks).toEqual([[{ appId: APP_ID }]])
      expect(engine.calls).toEqual([])
      const args = of(h, 'steambridge_verify')[0]?.args[0] as Record<
        string,
        unknown
      >
      expect(args.running).toBe(true)
      expect(typeof args.redistSkipped).toBe('string')
      expect('bottleSettings' in args).toBe(false)
    }
  )

  it('a live install or update is sent as busy, keeps its own entry and its own signal', async () => {
    h = makeHarness({
      steambridge_verify: {
        outcome: 'error',
        error:
          'Avernum 4 is installing or updating; verify it when that finishes.',
        drmPrefetch: null
      }
    })
    const live = {
      promise: new Promise<never>(() => undefined),
      aborted: false
    }
    h.deps.steamSession.gameSession.nativeInstallsInFlight.set(APP_ID, live)
    const queue = h.deps.aborts.create(APP_ID)
    const engine = engineOf()

    await expect(driveBridgeVerify(h.game, engine.collab)).rejects.toThrow(
      'installing or updating'
    )

    expect(engine.calls).toEqual([])
    const args = of(h, 'steambridge_verify')[0]?.args[0] as Record<
      string,
      unknown
    >
    expect(args.busy).toBe(true)
    expect(
      h.deps.steamSession.gameSession.nativeInstallsInFlight.get(APP_ID)
    ).toBe(live)
    expect(h.deps.aborts.getSignal(APP_ID)).toBe(queue.signal)
    expect(of(h, 'steaminstall_cancel')).toEqual([])
  })

  it('a run tearing down settles first, and its entry no longer makes the verify busy', async () => {
    h = makeHarness({ steambridge_verify: verified(false) })
    let settle!: () => void
    const tearing = {
      promise: new Promise<{ status: 'abort' }>((resolve) => {
        settle = () => {
          h.deps.steamSession.gameSession.nativeInstallsInFlight.delete(APP_ID)
          resolve({ status: 'abort' })
        }
      }),
      aborted: true
    }
    h.deps.steamSession.gameSession.nativeInstallsInFlight.set(APP_ID, tearing)

    const verify = driveBridgeVerify(h.game, engineOf().collab)
    await new Promise((resolve) => setImmediate(resolve))
    expect(of(h, 'steambridge_verify')).toEqual([])
    settle()
    await verify

    expect(
      (of(h, 'steambridge_verify')[0]?.args[0] as { busy: boolean }).busy
    ).toBe(false)
  })

  it('registers its own entry while the op runs and releases it after', async () => {
    let during: { aborted: boolean; promise: Promise<unknown> } | undefined
    h = makeHarness({
      steambridge_verify: () => {
        during =
          h.deps.steamSession.gameSession.nativeInstallsInFlight.get(APP_ID)
        return verified(false)
      }
    })

    await driveBridgeVerify(h.game, engineOf().collab)

    expect(during).toBeDefined()
    expect(during?.aborted).toBe(false)
    await during?.promise
    expect(
      h.deps.steamSession.gameSession.nativeInstallsInFlight.has(APP_ID)
    ).toBe(false)
  })

  it('an update asked for during a verify joins the verify instead of racing it', async () => {
    let release!: () => void
    const gate = new Promise<void>((resolve) => {
      release = resolve
    })
    h = makeHarness({
      steambridge_verify: async () => {
        await gate
        return verified(false)
      },
      steambridge_update: updateOk().steambridge_update,
      steambridge_install_finish: { sent: true }
    })
    const verify = driveBridgeVerify(h.game, engineOf().collab)
    await new Promise((resolve) => setImmediate(resolve))

    const update = driveBridgeUpdate(
      h.game,
      { unattended: false, optInDlc: null },
      engineOf().collab
    )
    release()
    await verify

    await expect(update).resolves.toEqual({ status: 'done' })
    expect(of(h, 'steambridge_update')).toEqual([])
  })

  it('a queue-registered live signal is reused and survives; an abort sends steaminstall_cancel', async () => {
    let during: AbortSignal | undefined
    h = makeHarness({
      steaminstall_cancel: true,
      steambridge_verify: () => {
        during = h.deps.aborts.getSignal(APP_ID)
        h.deps.aborts.call(APP_ID)
        return { outcome: 'cancelled', drmPrefetch: null }
      }
    })
    const queue = h.deps.aborts.create(APP_ID)

    const result = await driveBridgeVerify(h.game, engineOf().collab)

    expect(result.abort).toBe(true)
    expect(during).toBe(queue.signal)
    expect(h.deps.aborts.getSignal(APP_ID)).toBe(queue.signal)
    expect(of(h, 'steaminstall_cancel')[0]?.args).toEqual([{ appId: APP_ID }])
  })

  it('with no signal registered it creates its own for the run and removes it after', async () => {
    let during: AbortSignal | undefined
    h = makeHarness({
      steambridge_verify: () => {
        during = h.deps.aborts.getSignal(APP_ID)
        return verified(false)
      }
    })

    await driveBridgeVerify(h.game, engineOf().collab)

    expect(during?.aborted).toBe(false)
    expect(h.deps.aborts.has(APP_ID)).toBe(false)
  })

  it('a cancel that lands while the settings are read answers abort and never calls the op', async () => {
    h = makeHarness({ steambridge_verify: verified(false) })

    const result = await driveBridgeVerify(
      h.game,
      cancellingEngine(() => h)
    )

    expect(result).toEqual({ stdout: '', stderr: '', abort: true })
    expect(of(h, 'steambridge_verify')).toEqual([])
    expect(h.deps.aborts.has(APP_ID)).toBe(false)
  })

  it.each([
    ['verified', verified(false, STEAMSTUB)],
    ['cancelled', { outcome: 'cancelled', drmPrefetch: STEAMSTUB }],
    [
      'error',
      { outcome: 'error', error: 'Could not verify it', drmPrefetch: STEAMSTUB }
    ]
  ])(
    'a drmPrefetch answer runs the tail before the %s outcome is mapped',
    async (_outcome, reply) => {
      h = makeHarness({ steambridge_verify: reply })

      await driveBridgeVerify(h.game, engineOf().collab).catch(() => undefined)

      expect(h.events).toEqual(['steambridge_verify', 'tail'])
      expect(h.prefetches).toEqual([
        { appId: APP_ID, drmWrapper: 'steamstub', cegMarkers: ['.bind'] }
      ])
    }
  )

  it('a failing tail never fails the verify', async () => {
    h = makeHarness(
      { steambridge_verify: verified(true, STEAMSTUB) },
      { prefetch: () => Promise.reject(new Error('cdn down')) }
    )

    await expect(
      driveBridgeVerify(h.game, engineOf().collab)
    ).resolves.toMatchObject({ repaired: true })
  })
})
