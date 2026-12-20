/**
 * bridgeMaintenanceDriver.ts (95.3-14): the TS driver over the Rust bridge verify op. The update's driver is deleted
 * (98.3-07): the download queue runs `orchestrate::run_update` in the shell.
 *
 * Over a scripted `requestRustInvoke` and the real test deps (no module mocks): the arguments the op is sent, the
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
import {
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
  /** The phase the Rust bridged session answers (`steambridge_session_phase`); the default is no session. */
  sessionPhase?: 'starting' | 'running'
  /** Whether the Rust launch head is running a Play of the app (the same answer's `launching`); the default is no. */
  sessionLaunching?: boolean
  /** The phase question rejects (Rust not ready, shutting down, a timeout): an unreadable phase reads as running (WR-02). */
  sessionPhaseRejects?: boolean
}

interface Harness {
  root: string
  deps: ManagerDeps
  game: SteamGameHandle
  calls: Call[]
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
      return Promise.resolve({
        phase: options.sessionPhase ?? null,
        launching: options.sessionLaunching ?? false
      })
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
    requestRustInvoke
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
  return { root, deps, game, calls, events, prefetches, phaseAsks }
}

const of = (h: Harness, channel: string) =>
  h.calls.filter((c) => c.channel === channel)

beforeAll(() => initHeadless())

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

  it('a launch still in its Rust head is sent as running with redistSkipped and no engine decision', async () => {
    h = makeHarness(
      {
        steambridge_verify: {
          outcome: 'error',
          error: 'Quit Avernum 4 before verifying it.',
          drmPrefetch: null
        }
      },
      { sessionLaunching: true }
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

  it.each([
    ['a skip reason', { skipped: 'engine unavailable: none' }],
    ['a throw', new Error('decision exploded')]
  ])(
    'no usable engine (%s) sends redistSkipped, never settings, and the op still runs',
    async (_label, decision) => {
      h = makeHarness({ steambridge_verify: verified(false) })

      await driveBridgeVerify(h.game, engineOf(decision).collab)

      const args = of(h, 'steambridge_verify')[0]?.args[0] as Record<
        string,
        unknown
      >
      expect(typeof args.redistSkipped).toBe('string')
      expect('bottleSettings' in args).toBe(false)
      expect('wineserverBinDir' in args).toBe(false)
    }
  )

  it('a skip reason is cut to the longest the op takes', async () => {
    h = makeHarness({ steambridge_verify: verified(false) })

    await driveBridgeVerify(
      h.game,
      engineOf({ skipped: 'x'.repeat(2000) }).collab
    )

    expect(
      (of(h, 'steambridge_verify')[0]?.args[0] as { redistSkipped: string })
        .redistSkipped
    ).toHaveLength(512)
  })

  it('a stale aborted controller is replaced, and the replacement is removed after', async () => {
    let during: AbortSignal | undefined
    h = makeHarness({
      steambridge_verify: () => {
        during = h.deps.aborts.getSignal(APP_ID)
        return verified(false)
      }
    })
    const stale = h.deps.aborts.create(APP_ID)
    stale.abort()

    await driveBridgeVerify(h.game, engineOf().collab)

    expect(during).not.toBe(stale.signal)
    expect(during?.aborted).toBe(false)
    expect(h.deps.aborts.has(APP_ID)).toBe(false)
  })

  it('a prefetch that answers error is one warning and the verify still answers', async () => {
    const warn = jest
      .spyOn(logger, 'logWarning')
      .mockImplementation(() => undefined)
    try {
      h = makeHarness(
        { steambridge_verify: verified(true, STEAMSTUB) },
        {
          prefetch: () =>
            Promise.resolve({
              status: 'error',
              step: 'component',
              cause: 'cdn down'
            })
        }
      )

      await expect(
        driveBridgeVerify(h.game, engineOf().collab)
      ).resolves.toMatchObject({ repaired: true })
      expect(warn).toHaveBeenCalledTimes(1)
      expect(JSON.stringify(warn.mock.calls[0])).toContain('component')
    } finally {
      warn.mockRestore()
    }
  })

  it('an unreadable Rust phase answer reads as running, never idle (96.2 WR-02)', async () => {
    h = makeHarness(
      { steambridge_verify: verified(false) },
      { sessionPhaseRejects: true }
    )
    const engine = engineOf()

    await driveBridgeVerify(h.game, engine.collab)

    expect(engine.calls).toEqual([])
    const args = of(h, 'steambridge_verify')[0]?.args[0] as Record<
      string,
      unknown
    >
    expect(args.running).toBe(true)
  })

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
