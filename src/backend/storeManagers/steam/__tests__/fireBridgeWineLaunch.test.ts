/**
 * The 97 head of a bridged Play (96.2-16, Q1): `fireBridgeWineLaunch` prepares the launch's inputs and makes ONE
 * `steambridge_launch` call. These cases run it over a recording `requestRustInvoke`, per arm, and prove what it sends,
 * what it registers before the op and binds after it, and that nothing of the session (the helper ensure, the deadline,
 * the redists, the ledger, the bridge-running flag) is asked of Rust by the TypeScript any more.
 */
import type { GameSettings } from 'common/types'
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import { RUST_STEAMBRIDGE_LAUNCH } from 'common/types/sidecarTransport'
import type { SteamGameHandle } from '../router/steamGameHandle'
import type { DrmWineLaunch } from '../gameDrmLaunch'
import {
  fireBridgeWineLaunch,
  type BridgeLaunchHelperHead
} from '../gameBridgeWineLaunch'
import { resolveBridgeGameInstallRoot } from '../bridgeInstallState'
import { bridgeBottleFacts } from '../bridgeBottleLifecycle'
import { resolveBridgeLaunchWorkingDir } from '../bridge/launchTarget'
import { readBridgeVerdict } from '../bridge/bridgeVerdict'
import {
  applySteamBridgeKnownFixes,
  steamBridgeLaunchCommandParts
} from '../bridgeKnownFixes'
import { applyBridgeBottleDllOverrides } from '../bridge/bottleDllOverrides'
import {
  createSteamGameSessionState,
  markBridgeFailedThisSession
} from '../gameSessionState'
import { openOverlayWineLog } from '../bridge/overlay/overlayWineLog'
import {
  maybeNotifyBridgeLimited,
  maybeNotifyDrmModeFailed
} from '../bridge/bridgeLaunchNotices'
import { pushDirectLaunchNotice } from '../bridge/bridgeDirectLaunchOutcome'
import { dropEngineSelection } from '../engine/engineSync'
import * as reactions from '../bridge/bridgeSessionReactions'

jest.mock('../bridgeKnownFixes', () => ({
  applySteamBridgeKnownFixes: jest.fn(),
  steamBridgeLaunchCommandParts: jest.fn()
}))
jest.mock('../bridge/bottleDllOverrides', () => ({
  applyBridgeBottleDllOverrides: jest.fn()
}))
jest.mock('../bridgeInstallState', () => ({
  ...jest.requireActual('../bridgeInstallState'),
  resolveBridgeGameInstallRoot: jest.fn()
}))
jest.mock('../bridgeBottleLifecycle', () => ({
  ...jest.requireActual('../bridgeBottleLifecycle'),
  bridgeBottleFacts: jest.fn()
}))
jest.mock('../bridge/launchTarget', () => ({
  resolveBridgeLaunchWorkingDir: jest.fn()
}))
jest.mock('../bridge/bridgeVerdict', () => ({
  ...jest.requireActual('../bridge/bridgeVerdict'),
  readBridgeVerdict: jest.fn()
}))
jest.mock('../bridge/bridgeLaunchNotices', () => ({
  ...jest.requireActual('../bridge/bridgeLaunchNotices'),
  maybeNotifyBridgeLimited: jest.fn(),
  maybeNotifyDrmModeFailed: jest.fn()
}))
jest.mock('../bridge/bridgeDirectLaunchOutcome', () => ({
  ...jest.requireActual('../bridge/bridgeDirectLaunchOutcome'),
  pushDirectLaunchNotice: jest.fn()
}))
jest.mock('../engine/engineSync', () => ({
  ...jest.requireActual('../engine/engineSync'),
  dropEngineSelection: jest.fn()
}))
jest.mock('../gameSessionState', () => ({
  ...jest.requireActual('../gameSessionState'),
  markBridgeFailedThisSession: jest.fn()
}))
jest.mock('../bridge/overlay/overlayWineLog', () => ({
  ...jest.requireActual('../bridge/overlay/overlayWineLog'),
  openOverlayWineLog: jest.fn()
}))

const APP_ID = '206060'
const EXE = '/bottle/drive_c/Game/Fixture.exe'
const ROOT = '/bottle/drive_c/Game'
const SETTINGS = {
  wineVersion: { bin: '/cx/bin/wine', name: 'CrossOver', type: 'crossover' },
  enviromentOptions: [{ key: 'WINEDEBUG', value: '-all' }],
  wineCrossoverBottle: 'GameLibSteamBridge-206060'
} as unknown as GameSettings

const HELPER: BridgeLaunchHelperHead = {
  shimPaths: [`${ROOT}/steam_api.dll`],
  fixLines: ['fix.wgl.hideExtensions=WGL_ARB_create_context*'],
  interfaceVersions: { SteamUser: 'SteamUser023' }
}

/** The channels the session moved to Rust: the head must send none of them. */
const SESSION_CHANNELS = [
  'steambridge_helper_ensure',
  'engine_deadline_arm',
  'steambridge_redist_install',
  'engine_ledger_mark_running',
  'steamlib_bridge_running'
]

interface Call {
  channel: string
  arg: unknown
}

function setup(
  answer: unknown = { started: true, generation: 4, helper: 'ready' }
) {
  const calls: Call[] = []
  const order: string[] = []
  const session = createSteamGameSessionState()
  const runWineCommand = jest.fn(() => Promise.resolve({ code: 0, stderr: '' }))
  const steamGame = {
    appId: APP_ID,
    deps: {
      steamSession: { gameSession: session },
      commandRunner: { runWineCommand },
      gameConfigs: {
        get: () => ({
          config: { enviromentOptions: [{ key: 'USER', value: '1' }] }
        })
      },
      paths: { appFolder: '/app', userHome: '/home/player' },
      sendFrontendMessage: jest.fn(),
      requestRustInvoke: (channel: string, args: unknown[]) => {
        order.push(`op ${channel}`)
        calls.push({ channel, arg: args[0] })
        return answer instanceof Error
          ? Promise.reject(answer)
          : Promise.resolve(answer)
      }
    },
    getGameInfo: () => ({ title: 'Fixture Game' })
  } as unknown as SteamGameHandle
  return { steamGame, calls, order, session, runWineCommand }
}

const launchCalls = (calls: Call[]) =>
  calls.filter((c) => c.channel === RUST_STEAMBRIDGE_LAUNCH)

/** The one launch call's payload, failing the case when the head made none. */
function launchArg(calls: Call[]): unknown {
  const [first] = launchCalls(calls)
  if (!first) throw new Error('the head sent no steambridge_launch call')
  return first.arg
}

function drmLaunch(over: Partial<DrmWineLaunch> = {}): DrmWineLaunch {
  return {
    ready: {
      bottleSettings: SETTINGS,
      bottle: { steamDirHost: '/steam', helperWinPath: 'C:\\helper.exe' },
      runner: { windowsDllDir: '/w', unixDllDir: '/u' },
      launchForm: 'direct',
      anchor: { crossover: '26.0', client: '1' }
    },
    gameWinPath: 'C:\\Game\\Fixture.exe',
    traceFile: '/trace/206060-9.log',
    anchorLine: '[bridge-drm] anchor',
    macSteamClientDir: '/mac-steam',
    buildEnv: () => ({
      status: 'ok',
      enviromentOptions: [{ key: 'DRM', value: '1' }],
      commandPrefix: ['prefix'],
      registryCommands: []
    }),
    ...over
  } as unknown as DrmWineLaunch
}

beforeEach(() => {
  jest.clearAllMocks()
  const mocked = <T>(fn: T) => fn as unknown as jest.Mock
  mocked(resolveBridgeGameInstallRoot).mockReturnValue(ROOT)
  mocked(bridgeBottleFacts).mockReturnValue({
    protectedNames: ['GameLibSteam'],
    drmRunnerBinDir: null,
    registeredWineserverBin: null,
    hintWineBins: []
  })
  mocked(resolveBridgeLaunchWorkingDir).mockReturnValue(undefined)
  mocked(readBridgeVerdict).mockReturnValue({ scan: {} })
  mocked(applySteamBridgeKnownFixes).mockImplementation(
    (_deps: unknown, _appId: string, settings: unknown) =>
      Promise.resolve(settings)
  )
  mocked(steamBridgeLaunchCommandParts).mockImplementation(
    (_deps: unknown, _appId: string, exePath: string) => [exePath, '-fixed']
  )
  mocked(applyBridgeBottleDllOverrides).mockImplementation(
    (_deps: unknown, _appId: string, settings: unknown) =>
      Promise.resolve(settings)
  )
  mocked(dropEngineSelection).mockResolvedValue(undefined)
  mocked(markBridgeFailedThisSession).mockResolvedValue(undefined)
  mocked(openOverlayWineLog).mockReturnValue({
    path: '/app/overlay/trace/206060-1.overlay.wine.log',
    write: jest.fn(),
    close: jest.fn()
  })
})

describe('fireBridgeWineLaunch (the 97 head over the Rust launch op)', () => {
  it('sends exactly one steambridge_launch for a bridge launch: the head data, the user env, the command parts and the start folder', async () => {
    const { steamGame, calls } = setup()

    await expect(
      fireBridgeWineLaunch(steamGame, EXE, SETTINGS, undefined, undefined, {
        helper: HELPER,
        offline: true
      })
    ).resolves.toBe(true)

    expect(calls.map((c) => c.channel)).toEqual([RUST_STEAMBRIDGE_LAUNCH])
    const arg = launchArg(calls)
    // The strict wire tuple accepts exactly this payload.
    expect(() =>
      rustInvokeArgs[RUST_STEAMBRIDGE_LAUNCH].parse([arg])
    ).not.toThrow()
    expect(arg).toMatchObject({
      appId: APP_ID,
      offline: true,
      title: 'Fixture Game',
      exePath: EXE,
      installRoot: ROOT,
      helper: {
        shimPaths: HELPER.shimPaths,
        fixLines: HELPER.fixLines,
        interfaceVersions: [{ family: 'SteamUser', version: 'SteamUser023' }]
      },
      commandParts: [EXE, '-fixed'],
      startFolder: ROOT,
      arms: { withoutSteam: false, drm: false, overlay: false },
      wineLog: null
    })
    // The game's own env reached the settings the wine command runs under and the redist step's settings.
    const sent = arg as {
      settings: { enviromentOptions: Array<{ key: string; value: string }> }
      redistSettings: {
        enviromentOptions: Array<{ key: string; value: string }>
      }
    }
    expect(sent.settings.enviromentOptions).toContainEqual({
      key: 'USER',
      value: '1'
    })
    expect(sent.redistSettings.enviromentOptions).toContainEqual({
      key: 'USER',
      value: '1'
    })
  })

  it('sends none of the session channels the op owns: no ensure, deadline, redist, ledger or bridge-running call', async () => {
    const { steamGame, calls } = setup()
    await fireBridgeWineLaunch(steamGame, EXE, SETTINGS, undefined, undefined, {
      helper: HELPER
    })
    for (const channel of SESSION_CHANNELS) {
      expect(calls.map((c) => c.channel)).not.toContain(channel)
    }
  })

  it('shows the limited notice once, after the op answers, from the helper word it returned', async () => {
    const { steamGame, order } = setup({
      started: true,
      generation: 2,
      helper: 'fallback-identity'
    })
    ;(maybeNotifyBridgeLimited as jest.Mock).mockImplementation(() =>
      order.push('limited notice')
    )

    await expect(
      fireBridgeWineLaunch(steamGame, EXE, SETTINGS, undefined, undefined, {
        helper: HELPER
      })
    ).resolves.toBe(true)

    expect(maybeNotifyBridgeLimited).toHaveBeenCalledTimes(1)
    expect(maybeNotifyBridgeLimited).toHaveBeenCalledWith(
      steamGame,
      { scan: {} },
      true
    )
    expect(order).toEqual([`op ${RUST_STEAMBRIDGE_LAUNCH}`, 'limited notice'])
  })

  it('a ready helper shows the notice check with no identity fallback; a launch with no helper word shows none', async () => {
    const ready = setup({ started: true, generation: 1, helper: 'ready' })
    await fireBridgeWineLaunch(
      ready.steamGame,
      EXE,
      SETTINGS,
      undefined,
      undefined,
      { helper: HELPER }
    )
    expect(maybeNotifyBridgeLimited).toHaveBeenLastCalledWith(
      ready.steamGame,
      { scan: {} },
      false
    )

    jest.clearAllMocks()
    const none = setup({ started: true, generation: 1 })
    await expect(
      fireBridgeWineLaunch(none.steamGame, EXE, SETTINGS)
    ).resolves.toBe(true)
    expect(maybeNotifyBridgeLimited).not.toHaveBeenCalled()
  })

  it('a throw in the post-launch bookkeeping never reads as a failed launch: the game started, so it resolves true and drops no selection (96.2 WR-06)', async () => {
    const { steamGame } = setup({
      started: true,
      generation: 2,
      helper: 'fallback-identity'
    })
    ;(maybeNotifyBridgeLimited as jest.Mock).mockImplementationOnce(() => {
      throw new Error('notice failed')
    })

    await expect(
      fireBridgeWineLaunch(steamGame, EXE, SETTINGS, undefined, undefined, {
        helper: HELPER
      })
    ).resolves.toBe(true)

    expect(dropEngineSelection).not.toHaveBeenCalled()
    expect(markBridgeFailedThisSession).not.toHaveBeenCalled()
  })

  it.each([
    ['a refusal', { started: false }],
    ['an unreadable answer', { nope: true }],
    ['a rejection', new Error('steambridge_launch:bad-args')]
  ])(
    '%s resolves false, shows no notice and binds no generation',
    async (_name, answer) => {
      const bind = jest.spyOn(reactions, 'bindBridgeSessionGeneration')
      const { steamGame } = setup(answer)

      await expect(
        fireBridgeWineLaunch(steamGame, EXE, SETTINGS, undefined, undefined, {
          helper: HELPER
        })
      ).resolves.toBe(false)

      expect(maybeNotifyBridgeLimited).not.toHaveBeenCalled()
      expect(bind).not.toHaveBeenCalled()
      bind.mockRestore()
    }
  )

  it('a launch with no install root sends installRoot null and the start folder falls back to the exe folder', async () => {
    ;(resolveBridgeGameInstallRoot as jest.Mock).mockReturnValue(undefined)
    const { steamGame, calls } = setup()

    await fireBridgeWineLaunch(steamGame, EXE, SETTINGS, undefined, undefined, {
      helper: HELPER
    })

    expect(launchArg(calls)).toMatchObject({
      installRoot: null,
      startFolder: '/bottle/drive_c/Game'
    })
  })

  it('a no-steam-api or withheld launch (no helper option, no arm) sends helper null and registers no reactions', async () => {
    const expectSpy = jest.spyOn(reactions, 'expectBridgeSessionReactions')
    const { steamGame, calls, session } = setup()

    await expect(fireBridgeWineLaunch(steamGame, EXE, SETTINGS)).resolves.toBe(
      true
    )

    expect(launchArg(calls)).toMatchObject({
      helper: null,
      arms: { withoutSteam: false, drm: false, overlay: false }
    })
    expect(expectSpy).not.toHaveBeenCalled()
    expect(session.bridgeSessionReactions.size).toBe(0)
    expectSpy.mockRestore()
  })

  it('registers the arms reactions before the op and binds the generation after it', async () => {
    const order: string[] = []
    const expectSpy = jest
      .spyOn(reactions, 'expectBridgeSessionReactions')
      .mockImplementation(() => void order.push('expect'))
    const bindSpy = jest
      .spyOn(reactions, 'bindBridgeSessionGeneration')
      .mockImplementation(() => void order.push('bind'))
    const { steamGame, order: ops } = setup({ started: true, generation: 9 })
    const originalPush = ops.push.bind(ops)
    ops.push = (...items: string[]) => {
      order.push(...items)
      return originalPush(...items)
    }

    await fireBridgeWineLaunch(steamGame, EXE, SETTINGS, undefined, undefined, {
      withoutSteam: { args: ['-direct'] }
    })

    expect(order).toEqual(['expect', `op ${RUST_STEAMBRIDGE_LAUNCH}`, 'bind'])
    expect(bindSpy).toHaveBeenCalledWith(steamGame, 9)
    expect(expectSpy).toHaveBeenCalledWith(
      steamGame,
      expect.objectContaining({ withoutSteam: true })
    )
    expectSpy.mockRestore()
    bindSpy.mockRestore()
  })

  describe('the without-Steam arm', () => {
    it('sends the arm with no helper, the extra args after the command parts, and registers the direct-launch reactions', async () => {
      const { steamGame, calls, session } = setup({
        started: true,
        generation: 3
      })

      await expect(
        fireBridgeWineLaunch(steamGame, EXE, SETTINGS, undefined, undefined, {
          withoutSteam: { args: ['-direct', '-x'] }
        })
      ).resolves.toBe(true)

      expect(launchArg(calls)).toMatchObject({
        helper: null,
        commandParts: [EXE, '-fixed', '-direct', '-x'],
        arms: { withoutSteam: true, drm: false, overlay: false }
      })
      expect(session.bridgeSessionReactions.get(APP_ID)).toBeDefined()
      expect(session.bridgeSessionReactions.get(APP_ID)?.generation).toBe(3)
      expect(maybeNotifyBridgeLimited).not.toHaveBeenCalled()
    })

    it('a head failure reports the direct-launch notice, not a session mark', async () => {
      const { steamGame } = setup()
      ;(applySteamBridgeKnownFixes as jest.Mock).mockImplementationOnce(() => {
        throw new Error('boom')
      })

      await expect(
        fireBridgeWineLaunch(steamGame, EXE, SETTINGS, undefined, undefined, {
          withoutSteam: { args: [] }
        })
      ).resolves.toBe(false)

      expect(pushDirectLaunchNotice).toHaveBeenCalledWith(
        steamGame,
        'direct-launch-failed'
      )
      expect(dropEngineSelection).toHaveBeenCalledWith(steamGame.deps, APP_ID)
    })
  })

  describe('the overlay arm', () => {
    it('sends the overlay arm with the wine log the head made, and registers the overlay reactions', async () => {
      const { steamGame, calls, session } = setup({
        started: true,
        generation: 5
      })

      await fireBridgeWineLaunch(
        steamGame,
        EXE,
        SETTINGS,
        undefined,
        {
          kind: 'env',
          vars: [{ key: 'DYLD_INSERT_LIBRARIES', value: '/shim.dylib' }]
        },
        { helper: HELPER }
      )

      const arg = launchArg(calls)
      expect(arg).toMatchObject({
        arms: { withoutSteam: false, drm: false, overlay: true },
        wineLog: { path: '/app/overlay/trace/206060-1.overlay.wine.log' }
      })
      expect(
        (arg as { settings: { enviromentOptions: unknown[] } }).settings
          .enviromentOptions
      ).toContainEqual({ key: 'DYLD_INSERT_LIBRARIES', value: '/shim.dylib' })
      expect(session.bridgeSessionReactions.get(APP_ID)).toBeDefined()
    })
  })

  describe('the DRM arm', () => {
    it('sends the DRM command parts, the wine log beside the trace, no helper, and registers the DRM reactions', async () => {
      const expectSpy = jest.spyOn(reactions, 'expectBridgeSessionReactions')
      const { steamGame, calls } = setup({ started: true, generation: 6 })

      await expect(
        fireBridgeWineLaunch(steamGame, EXE, SETTINGS, drmLaunch())
      ).resolves.toBe(true)

      expect(launchArg(calls)).toMatchObject({
        helper: null,
        commandParts: ['prefix', 'C:\\helper.exe', 'C:\\Game\\Fixture.exe'],
        wineLog: { path: '/trace/206060-9.wine.log' },
        arms: { withoutSteam: false, drm: true, overlay: false }
      })
      expect(expectSpy).toHaveBeenCalledWith(
        steamGame,
        expect.objectContaining({ drm: { traceFile: '/trace/206060-9.log' } })
      )
      expectSpy.mockRestore()
    })

    it('a failing registry write refuses before the op with the DRM notice', async () => {
      const { steamGame, calls, runWineCommand } = setup()
      runWineCommand.mockResolvedValueOnce({ code: 1, stderr: 'denied' })

      await expect(
        fireBridgeWineLaunch(
          steamGame,
          EXE,
          SETTINGS,
          drmLaunch({
            buildEnv: () => ({
              status: 'ok',
              enviromentOptions: [],
              commandPrefix: [],
              registryCommands: [['reg', 'add', 'x']]
            })
          } as Partial<DrmWineLaunch>)
        )
      ).resolves.toBe(false)

      expect(maybeNotifyDrmModeFailed).toHaveBeenCalledTimes(1)
      expect(calls).toEqual([])
    })

    it('a DRM environment error refuses before the op with the DRM notice', async () => {
      const { steamGame, calls } = setup()

      await expect(
        fireBridgeWineLaunch(
          steamGame,
          EXE,
          SETTINGS,
          drmLaunch({
            buildEnv: () => ({ status: 'error', cause: 'bad dll dir' })
          } as Partial<DrmWineLaunch>)
        )
      ).resolves.toBe(false)

      expect(maybeNotifyDrmModeFailed).toHaveBeenCalledTimes(1)
      expect(calls).toEqual([])
    })
  })
})
