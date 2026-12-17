/**
 * The Steam router (Phase 90.2, 90.2-24, SC3, D-04, D-16): each routed member is one Rust call and one branch on its
 * answer. Rust is a scripted `requestRustInvoke` answering by channel; the bridge and bottle functions the router
 * branches into are spied on their own modules (`jest.spyOn`, no module mocks: the backend DI ratchet), so each test
 * reads which one ran, with what, and what reached Rust. The host is pinned with `jest.replaceProperty`.
 *
 * The bridge Play runs inside the flight Rust adopted: it ends that flight exactly once, also when the bridge launch
 * throws (T-90.2-54), and writes the recent game only on a launch.
 */
import type { ManagerDeps } from 'backend/services/types'
import type LogWriter from 'backend/logger/targetWriter'
import {
  RUST_INFO_RECENT_ADD,
  RUST_STEAMBRIDGE_SESSION_PHASE,
  RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT,
  RUST_STEAMLAUNCH_ENRICH,
  RUST_STEAMLAUNCH_INSTALL,
  RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE,
  RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN,
  RUST_STEAMLAUNCH_PLAY,
  RUST_STEAMLAUNCH_ROUTE,
  RUST_STEAMLAUNCH_STOP,
  RUST_STEAMLAUNCH_UNINSTALL,
  RUST_STEAMLAUNCH_UPDATE
} from 'common/types/sidecarTransport'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import * as titleSettings from '../../titleSettings'
import { SteamRouterGame } from '../steamRouter'
import * as bridgeLaunchUpdateGate from '../../bridge/bridgeLaunchUpdateGate'
import * as bottleInstallRoute from '../../bottleInstallRoute'
import * as acfState from '../../library/acfState'
import * as uninstallPolling from '../../library/uninstallPolling'
import * as bridgeMaintenanceDriver from '../../bridgeMaintenanceDriver'
import * as uninstallFacts from '../uninstallFacts'
import * as autoUpdateAttempts from '../../autoUpdateAttempts'
import * as bridgeStopProbe from '../../bridge/bridgeStopProbe'

const APP = '70'
const FLIGHT = '0123456789abcdef0123456789abcdef'
const LOG = undefined as unknown as LogWriter

/** A channel's script: a value, a function of the args, or an Error to reject with. */
type Answer = unknown

interface Call {
  channel: string
  args: unknown[]
}

/** A scripted Rust: each channel answers its script entry (a value, a function of the args, or a thrown Error). */
function scripted(
  answers: Record<string, Answer>,
  opts: {
    meta?: Record<string, unknown>
  } = {}
) {
  const calls: Call[] = []
  const requestRustInvoke = jest.fn(
    (channel: string, args: unknown[]): Promise<unknown> => {
      calls.push({ channel, args })
      const answer =
        channel === RUST_STEAMLAUNCH_ENRICH
          ? 'settled'
          : channel === RUST_INFO_RECENT_ADD
            ? null
            : // 96.2 WR-02: an unreadable phase now refuses the dispatch, so an unscripted phase query answers
              // "nothing live" (the reply Rust gives with no session) rather than reading as unreadable.
              channel === RUST_STEAMBRIDGE_SESSION_PHASE &&
                !(channel in answers)
              ? { phase: null }
              : answers[channel]
      if (answer instanceof Error) return Promise.reject(answer)
      return Promise.resolve(
        typeof answer === 'function'
          ? (answer as (a: unknown[]) => unknown)(args)
          : answer
      )
    }
  )
  const deps = {
    requestRustInvoke,
    sendFrontendMessage: jest.fn(),
    getDownloadQueue: () => ({
      getQueueInformation: () => ({ elements: [], state: 'idle' })
    }),
    steamSession: {
      libraryState: {
        library: {
          get: (appId: string) =>
            appId === APP
              ? {
                  app_name: APP,
                  title: 'Seventy',
                  runner: 'steam',
                  art_cover: 'cover.jpg',
                  is_installed: true
                }
              : undefined
        }
      },
      gameSession: {
        loggedEmptyGameInfoMisses: new Set<string>(),
        nativeInstallsInFlight: new Map(),
        updateGatesInFlight: new Map(),
        playsInFlight: new Set()
      }
    },
    stores: {
      steam: {
        steamMetadataStore: {
          get: () =>
            opts.meta ?? { platformsCaptured: true, is_windows_native: true }
        }
      }
    }
  } as unknown as ManagerDeps
  /** The Rust calls, the enrichment's fire-and-forget excluded. */
  const rust = () => calls.filter((c) => c.channel !== RUST_STEAMLAUNCH_ENRICH)
  const of = (channel: string) => rust().filter((c) => c.channel === channel)
  return { deps, rust, of }
}

const FACTS = {
  roots: { steamRoot: '/steam' },
  bridgeAuthoritative: false,
  knownInstalls: [],
  protectedRoots: []
}

let playBehindUpdateGate: jest.SpyInstance
let readStoredTitleConfig: jest.SpyInstance
let installBottleOrBridge: jest.SpyInstance
let removeDemotedNativeOrphan: jest.SpyInstance
let removeSteamInstallCopy: jest.SpyInstance
let pollUninstallOnce: jest.SpyInstance
let driveBridgeUninstall: jest.SpyInstance
let gatherRemovalFacts: jest.SpyInstance
let driveBridgeUpdate: jest.SpyInstance
let clearAutoUpdateAttempt: jest.SpyInstance
let noteAutoUpdateAttempt: jest.SpyInstance
let stopBridgeSession: jest.SpyInstance

beforeEach(() => {
  jest.replaceProperty(environment, 'isMac', true)
  jest.replaceProperty(environment, 'isAppleSiliconMac', true)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  playBehindUpdateGate = jest
    .spyOn(bridgeLaunchUpdateGate, 'playBehindUpdateGate')
    .mockImplementation((_game, play) => play())
  readStoredTitleConfig = jest
    .spyOn(titleSettings, 'readStoredTitleConfig')
    .mockReturnValue(undefined)
  installBottleOrBridge = jest
    .spyOn(bottleInstallRoute, 'installBottleOrBridge')
    .mockResolvedValue(undefined as never)
  removeDemotedNativeOrphan = jest
    .spyOn(bottleInstallRoute, 'removeDemotedNativeOrphan')
    .mockResolvedValue(undefined)
  jest
    .spyOn(acfState, 'readAcfState')
    .mockResolvedValue({ state: 'installed' } as never)
  removeSteamInstallCopy = jest
    .spyOn(acfState, 'removeSteamInstallCopy')
    .mockResolvedValue({ status: 'removed' } as never)
  pollUninstallOnce = jest
    .spyOn(uninstallPolling, 'pollUninstallOnce')
    .mockResolvedValue(undefined as never)
  driveBridgeUninstall = jest
    .spyOn(bridgeMaintenanceDriver, 'driveBridgeUninstall')
    .mockResolvedValue(undefined as never)
  gatherRemovalFacts = jest
    .spyOn(uninstallFacts, 'gatherRemovalFacts')
    .mockReturnValue(FACTS as never)
  driveBridgeUpdate = jest
    .spyOn(bridgeMaintenanceDriver, 'driveBridgeUpdate')
    .mockResolvedValue(undefined as never)
  clearAutoUpdateAttempt = jest
    .spyOn(autoUpdateAttempts, 'clearAutoUpdateAttempt')
    .mockImplementation(() => undefined)
  noteAutoUpdateAttempt = jest
    .spyOn(autoUpdateAttempts, 'noteAutoUpdateAttempt')
    .mockImplementation(() => undefined)
  stopBridgeSession = jest
    .spyOn(bridgeStopProbe, 'stopBridgeSession')
    .mockResolvedValue(undefined as never)
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('SteamRouterGame.launch (Play)', () => {
  it('a launched answer is the launch: one Rust call', async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_PLAY]: true })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      true
    )
    expect(r.rust()).toEqual([
      { channel: RUST_STEAMLAUNCH_PLAY, args: [{ appId: APP }] }
    ])
  })

  it('a not-launched answer is false with nothing else run', async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_PLAY]: false })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      false
    )
    expect(r.rust()).toHaveLength(1)
  })

  it('a stopped update gate answers false before steamlaunch_play: no Play', async () => {
    playBehindUpdateGate.mockResolvedValue(false)
    const r = scripted({})
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
      false
    )
    expect(r.rust()).toEqual([])
  })

  describe('the pre-launch update gate (97.3-02, D-14, Pitfall 5), through the real pre-step', () => {
    const BRIDGE = {
      kind: 'bridge',
      bottle: 'GameLibSteamBridge-70',
      retryAfterFailure: false
    }
    const ASK = { kind: 'launch' }
    beforeEach(() => playBehindUpdateGate.mockRestore())

    it('a bridge route runs the gate before steamlaunch_play', async () => {
      const r = scripted({
        [RUST_STEAMLAUNCH_ROUTE]: BRIDGE,
        [RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN]: ASK,
        [RUST_STEAMLAUNCH_PLAY]: true
      })
      await new SteamRouterGame(APP, r.deps).launch(LOG)
      expect(r.rust().map((c) => c.channel)).toEqual([
        RUST_STEAMLAUNCH_ROUTE,
        RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN,
        RUST_STEAMLAUNCH_PLAY
      ])
    })

    it('a live session route (bottle-monitor-live) skips the gate', async () => {
      const r = scripted({
        [RUST_STEAMLAUNCH_ROUTE]: {
          kind: 'bottle-monitor-live',
          phase: 'running'
        },
        [RUST_STEAMLAUNCH_PLAY]: true
      })
      await new SteamRouterGame(APP, r.deps).launch(LOG)
      expect(r.of(RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN)).toEqual([])
      expect(r.of(RUST_STEAMLAUNCH_PLAY)).toHaveLength(1)
    })

    it('a bridge route with Launch without Steam on still runs the gate (97.3 review WR-61)', async () => {
      readStoredTitleConfig.mockReturnValue({ launchWithoutSteam: true })
      const r = scripted({
        [RUST_STEAMLAUNCH_ROUTE]: BRIDGE,
        [RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN]: ASK,
        [RUST_STEAMLAUNCH_PLAY]: true
      })
      await new SteamRouterGame(APP, r.deps).launch(LOG)
      expect(r.rust().map((c) => c.channel)).toEqual([
        RUST_STEAMLAUNCH_ROUTE,
        RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN,
        RUST_STEAMLAUNCH_PLAY
      ])
    })

    it('a failing route read launches: no gate, Play called', async () => {
      const r = scripted({
        [RUST_STEAMLAUNCH_ROUTE]: new Error('route read failed'),
        [RUST_STEAMLAUNCH_PLAY]: true
      })
      await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).resolves.toBe(
        true
      )
      expect(r.of(RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN)).toEqual([])
      expect(r.of(RUST_STEAMLAUNCH_PLAY)).toHaveLength(1)
    })

    it('a press while the first Play is still launching joins it and is not asked about an update (97.3 review WR-62)', async () => {
      let finish: (launched: boolean) => void = () => undefined
      const launching = new Promise<boolean>((resolve) => {
        finish = resolve
      })
      let entered: () => void = () => undefined
      const inPlay = new Promise<void>((resolve) => {
        entered = resolve
      })
      const r = scripted({
        [RUST_STEAMLAUNCH_ROUTE]: BRIDGE,
        [RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN]: ASK,
        [RUST_STEAMLAUNCH_PLAY]: () => {
          entered()
          return launching
        }
      })
      const game = new SteamRouterGame(APP, r.deps)
      const first = game.launch(LOG)
      await inPlay
      const second = game.launch(LOG)
      finish(true)
      await expect(Promise.all([first, second])).resolves.toEqual([true, true])
      expect(r.of(RUST_STEAMLAUNCH_ROUTE)).toHaveLength(1)
      expect(r.of(RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN)).toHaveLength(1)
      expect(r.of(RUST_STEAMLAUNCH_PLAY)).toHaveLength(2)

      // The leading Play settled: the next press is gated again.
      await game.launch(LOG)
      expect(r.of(RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN)).toHaveLength(2)
    })

    it('a Play that rejects releases the app for the next press gate (97.3 review WR-62)', async () => {
      let calls = 0
      const r = scripted({
        [RUST_STEAMLAUNCH_ROUTE]: BRIDGE,
        [RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN]: ASK,
        [RUST_STEAMLAUNCH_PLAY]: () =>
          ++calls === 1
            ? Promise.reject(new Error('steamlaunch:not-ready'))
            : true
      })
      const game = new SteamRouterGame(APP, r.deps)
      await expect(game.launch(LOG)).rejects.toThrow('steamlaunch:not-ready')
      await expect(game.launch(LOG)).resolves.toBe(true)
      expect(r.of(RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN)).toHaveLength(2)
    })

    it('a double press joins one gate: one plan read for two presses', async () => {
      const r = scripted({
        [RUST_STEAMLAUNCH_ROUTE]: BRIDGE,
        [RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN]: ASK,
        [RUST_STEAMLAUNCH_PLAY]: true
      })
      const game = new SteamRouterGame(APP, r.deps)
      await Promise.all([game.launch(LOG), game.launch(LOG)])
      expect(r.of(RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN)).toHaveLength(1)
    })
  })

  it.each([
    [
      'a bridge route and flight',
      {
        route: {
          kind: 'bridge',
          bottle: 'GameLibSteamBridge-70',
          retryAfterFailure: false
        },
        flightId: FLIGHT
      }
    ],
    [
      'a bottled Steam hand-off',
      { route: { kind: 'bottled-steam' }, flightId: FLIGHT }
    ]
  ])(
    '%s is not on the wire any more (the bridge head is Rust, 97.3-09): the reply is refused and nothing launches',
    async (_name, answer) => {
      const r = scripted({ [RUST_STEAMLAUNCH_PLAY]: answer })
      await expect(
        new SteamRouterGame(APP, r.deps).launch(LOG)
      ).rejects.toThrow('the reply does not have the documented shape')
    }
  )

  it('a Rust rejection rejects the Play (no default answer)', async () => {
    const r = scripted({
      [RUST_STEAMLAUNCH_PLAY]: new Error('steamlaunch:not-ready')
    })
    await expect(new SteamRouterGame(APP, r.deps).launch(LOG)).rejects.toThrow(
      'steamlaunch:not-ready'
    )
  })
})

const DONE = { status: 'done' as const }

describe('SteamRouterGame.install', () => {
  it('an install Rust finished is its result, with no bridge or bottle install and no orphan removal', async () => {
    const r = scripted({
      [RUST_STEAMLAUNCH_INSTALL]: { result: DONE, nativeOrphan: false }
    })
    await expect(
      new SteamRouterGame(APP, r.deps).install({ path: '/x' } as never)
    ).resolves.toEqual(DONE)
    expect(r.rust()).toEqual([
      {
        channel: RUST_STEAMLAUNCH_INSTALL,
        args: [{ appId: APP, args: { path: '/x' } }]
      }
    ])
    expect(installBottleOrBridge).not.toHaveBeenCalled()
    expect(removeSteamInstallCopy).not.toHaveBeenCalled()
  })

  it('a finished refusal that flags a native orphan removes the orphan here (90.2-19), then answers the refusal', async () => {
    const refusal = { status: 'error' as const, error: 'CrossOver required' }
    const r = scripted(
      { [RUST_STEAMLAUNCH_INSTALL]: { result: refusal, nativeOrphan: true } },
      { meta: { mac_arch: '32' } }
    )
    await expect(
      new SteamRouterGame(APP, r.deps).install({} as never)
    ).resolves.toEqual(refusal)
    expect(removeSteamInstallCopy).toHaveBeenCalledWith(r.deps, APP, 'native')
    expect(pollUninstallOnce).toHaveBeenCalledWith(r.deps, APP, 'native')
    expect(installBottleOrBridge).not.toHaveBeenCalled()
  })

  // 96.3-13 (PD-08): the bottle terminal runs in Rust now, so a demoted native orphan goes first, as it did in the TS
  // shell, before Rust reads the route and installs.
  it('removes a demoted native orphan before it calls steamlaunch_install', async () => {
    const r = scripted({
      [RUST_STEAMLAUNCH_INSTALL]: { result: DONE, nativeOrphan: false }
    })
    let rustCallsAtRemoval = -1
    removeDemotedNativeOrphan.mockImplementation(() => {
      rustCallsAtRemoval = r.rust().length
      return Promise.resolve()
    })
    const game = new SteamRouterGame(APP, r.deps)
    await expect(game.install({} as never)).resolves.toEqual(DONE)
    expect(removeDemotedNativeOrphan).toHaveBeenCalledTimes(1)
    expect(removeDemotedNativeOrphan).toHaveBeenCalledWith(game)
    expect(rustCallsAtRemoval).toBe(0)
    expect(r.rust()).toHaveLength(1)
  })

  it('a bridge route goes to installBottleOrBridge with the Rust answer', async () => {
    const answer = {
      route: 'bridge' as const,
      forceWindowsViaBottle: false,
      nativeOrphan: false
    }
    installBottleOrBridge.mockResolvedValue(DONE)
    const r = scripted({ [RUST_STEAMLAUNCH_INSTALL]: answer })
    const game = new SteamRouterGame(APP, r.deps)
    const args = { path: '/y' } as never
    await expect(game.install(args)).resolves.toEqual(DONE)
    const [handle, passed, routeAnswer] =
      installBottleOrBridge.mock.calls[0] ?? []
    expect(handle).toBe(game)
    expect(passed).toBe(args)
    expect(routeAnswer).toEqual(answer)
    expect(r.rust()).toHaveLength(1)
  })
})

describe('SteamRouterGame.update', () => {
  it('a user update clears the auto-update marker and answers the result Rust ran', async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_UPDATE]: { result: DONE } })
    await expect(new SteamRouterGame(APP, r.deps).update()).resolves.toEqual(
      DONE
    )
    expect(clearAutoUpdateAttempt).toHaveBeenCalledWith(r.deps, APP)
    expect(r.rust()).toEqual([
      {
        channel: RUST_STEAMLAUNCH_UPDATE,
        args: [{ appId: APP, unattended: false }]
      }
    ])
    expect(driveBridgeUpdate).not.toHaveBeenCalled()
  })

  it('an unattended bridge update keeps the marker and hands the driver the answer (the driver notes the attempt)', async () => {
    driveBridgeUpdate.mockResolvedValue(DONE)
    const r = scripted({
      [RUST_STEAMLAUNCH_UPDATE]: {
        route: 'bridge',
        unattended: true,
        optInDlc: null
      }
    })
    const game = new SteamRouterGame(APP, r.deps)
    await expect(game.update({ unattended: true })).resolves.toEqual(DONE)
    expect(clearAutoUpdateAttempt).not.toHaveBeenCalled()
    expect(noteAutoUpdateAttempt).not.toHaveBeenCalled()
    expect(driveBridgeUpdate).toHaveBeenCalledWith(
      game,
      expect.objectContaining({ unattended: true, optInDlc: null })
    )
    expect(r.rust()[0]?.args).toEqual([{ appId: APP, unattended: true }])
  })

  it("an opt-in DLC bridge update hands the driver Rust's ids", async () => {
    driveBridgeUpdate.mockResolvedValue(DONE)
    const r = scripted({
      [RUST_STEAMLAUNCH_UPDATE]: {
        route: 'bridge',
        unattended: false,
        optInDlc: ['71']
      }
    })
    const game = new SteamRouterGame(APP, r.deps)
    await game.update({ steamOptInDlc: ['71', 'x'] })
    expect(r.rust()[0]?.args).toEqual([
      { appId: APP, unattended: false, optInDlc: ['71', 'x'] }
    ])
    expect(driveBridgeUpdate).toHaveBeenCalledWith(
      game,
      expect.objectContaining({ unattended: false, optInDlc: ['71'] })
    )
  })

  it('a user bridge update hands the driver the answer as is', async () => {
    driveBridgeUpdate.mockResolvedValue(DONE)
    const r = scripted({
      [RUST_STEAMLAUNCH_UPDATE]: {
        route: 'bridge',
        unattended: false,
        optInDlc: null
      }
    })
    const game = new SteamRouterGame(APP, r.deps)
    await game.update()
    expect(driveBridgeUpdate).toHaveBeenCalledWith(
      game,
      expect.objectContaining({ unattended: false, optInDlc: null })
    )
    expect(clearAutoUpdateAttempt).toHaveBeenCalledWith(r.deps, APP)
  })
})

describe('SteamRouterGame.uninstall', () => {
  const EXEC = { stdout: '', stderr: '' }

  it('sends the TS-only removal facts and answers the result Rust ran', async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_UNINSTALL]: { result: EXEC } })
    await expect(
      new SteamRouterGame(APP, r.deps).uninstall({} as never)
    ).resolves.toEqual(EXEC)
    expect(gatherRemovalFacts).toHaveBeenCalledWith(r.deps, APP)
    expect(r.rust()).toEqual([
      {
        channel: RUST_STEAMLAUNCH_UNINSTALL,
        args: [{ appId: APP, facts: FACTS }]
      }
    ])
    expect(driveBridgeUninstall).not.toHaveBeenCalled()
  })

  it('a bridge answer removes the bridge copy', async () => {
    driveBridgeUninstall.mockResolvedValue(EXEC)
    const r = scripted({
      [RUST_STEAMLAUNCH_UNINSTALL]: {
        route: 'bridge',
        bottle: 'GameLibSteamBridge-70'
      }
    })
    const game = new SteamRouterGame(APP, r.deps)
    await expect(game.uninstall({} as never)).resolves.toEqual(EXEC)
    expect(driveBridgeUninstall).toHaveBeenCalledWith(game)
  })

  // 96.3-11: a title in the GameLibSteam bottle is uninstalled in Rust, and so is the unprovisioned bottle's
  // guided-setup request (the frame and the bare refusal), so both come back as a plain `{ result }`.
  it("a bottled title's uninstall returns Rust's result untouched", async () => {
    const bottled = { stdout: '', stderr: 'delete-failed', failed: true }
    const r = scripted({ [RUST_STEAMLAUNCH_UNINSTALL]: { result: bottled } })
    await expect(
      new SteamRouterGame(APP, r.deps).uninstall({} as never)
    ).resolves.toEqual(bottled)
    expect(driveBridgeUninstall).not.toHaveBeenCalled()
    expect(r.deps.sendFrontendMessage).not.toHaveBeenCalled()
  })

  it('an unprovisioned bottle is refused by Rust, with the setup frame sent there and not here', async () => {
    const refused = { stdout: '', stderr: '', refused: true }
    const r = scripted({ [RUST_STEAMLAUNCH_UNINSTALL]: { result: refused } })
    await expect(
      new SteamRouterGame(APP, r.deps).uninstall({} as never)
    ).resolves.toEqual(refused)
    expect(r.deps.sendFrontendMessage).not.toHaveBeenCalled()
    expect(driveBridgeUninstall).not.toHaveBeenCalled()
  })

  it.each([{ route: 'bottle' }, { route: 'bottle-unprovisioned' }])(
    'the retired bottle route %j is not a uninstall answer',
    async (retired) => {
      const r = scripted({ [RUST_STEAMLAUNCH_UNINSTALL]: retired })
      await expect(
        new SteamRouterGame(APP, r.deps).uninstall({} as never)
      ).rejects.toThrow()
      expect(driveBridgeUninstall).not.toHaveBeenCalled()
    }
  )
})

describe('SteamRouterGame.stop', () => {
  const stopArgs = (phase: string) => [{ appId: APP, phase }]

  it.each(['install-aborted', 'delegated-cancelled', 'direct-killed'])(
    "Rust's before-bridge phase stopping it (%s) ends the cascade there",
    async (stopped) => {
      const r = scripted({ [RUST_STEAMLAUNCH_STOP]: { stopped } })
      await new SteamRouterGame(APP, r.deps).stop()
      expect(r.rust()).toEqual([
        { channel: RUST_STEAMLAUNCH_STOP, args: stopArgs('before-bridge') }
      ])
      expect(stopBridgeSession).not.toHaveBeenCalled()
    }
  )

  it("the bridge's own stop ends the cascade before Rust's after-bridge phase", async () => {
    stopBridgeSession.mockResolvedValue(true)
    const r = scripted({ [RUST_STEAMLAUNCH_STOP]: { stopped: null } })
    const game = new SteamRouterGame(APP, r.deps)
    await game.stop()
    expect(stopBridgeSession).toHaveBeenCalledWith(game)
    expect(r.rust().map((c) => c.args)).toEqual([stopArgs('before-bridge')])
  })

  it("nothing stopped before or by the bridge runs Rust's after-bridge phase, in that order", async () => {
    stopBridgeSession.mockResolvedValue(false)
    const r = scripted({
      [RUST_STEAMLAUNCH_STOP]: (args: unknown[]) =>
        (args[0] as { phase: string }).phase === 'before-bridge'
          ? { stopped: null }
          : { outcome: { kind: 'no-folder' }, doneSent: false }
    })
    await new SteamRouterGame(APP, r.deps).stop()
    expect(r.rust().map((c) => c.args)).toEqual([
      stopArgs('before-bridge'),
      stopArgs('after-bridge')
    ])
  })
})

describe('SteamRouterGame direct launch (Launch without Steam)', () => {
  it("getDirectLaunchVerdict answers Rust's verdict", async () => {
    const verdict = { applies: false, reason: 'steam-drm' }
    const r = scripted({
      [RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT]: { kind: 'answered', verdict }
    })
    await expect(
      new SteamRouterGame(APP, r.deps).getDirectLaunchVerdict()
    ).resolves.toEqual(verdict)
  })

  it('getDirectLaunchVerdict refuses a bridge input hand-off (the bridge arm is Rust, 97.3-09)', async () => {
    const r = scripted({
      [RUST_STEAMLAUNCH_DIRECT_LAUNCH_VERDICT]: {
        kind: 'bridge',
        input: {
          appId: APP,
          host: 'darwin',
          kind: 'bridge',
          installPath: '/b/steamapps/common',
          buildid: '9'
        }
      }
    })
    await expect(
      new SteamRouterGame(APP, r.deps).getDirectLaunchVerdict()
    ).rejects.toThrow('the reply does not have the documented shape')
  })

  it("the one-shot's boolean answer is the launch", async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE]: true })
    await expect(
      new SteamRouterGame(APP, r.deps).launchWithoutSteam()
    ).resolves.toBe(true)
    expect(r.rust()).toEqual([
      {
        channel: RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE,
        args: [{ appId: APP }]
      }
    ])
  })

  it('a one-shot that Rust did not launch is false, with no Steam fallback from here', async () => {
    const r = scripted({ [RUST_STEAMLAUNCH_LAUNCH_WITHOUT_STEAM_ONCE]: false })
    await expect(
      new SteamRouterGame(APP, r.deps).launchWithoutSteam()
    ).resolves.toBe(false)
    expect(r.of(RUST_STEAMLAUNCH_PLAY)).toEqual([])
  })
})
