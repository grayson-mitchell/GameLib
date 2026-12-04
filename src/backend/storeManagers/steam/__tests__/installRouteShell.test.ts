/**
 * installRouteShell.ts (Phase 90.1, 90.1-22, user ruling 1): the TS install routing in front of the Rust terminals.
 *
 * Over a scripted rustInvoke, with the routing reads spied (no module mocks): the native route makes ONE
 * `steaminstall_install` call for two concurrent installs and runs the Mac Steam adoption tail ONCE; the tail asks a
 * running Steam to adopt through `steaminstall_helper_request` (kind `install`) when InstallApp is on; the setting-OFF
 * route sends `steaminstall_handoff`; a pending resume sends `steaminstall_resume` first and its failure never blocks
 * the install.
 */
import type { InstallArgs } from 'common/types'
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import { createSteamGameSessionState } from '../gameSessionState'
import * as eligibility from '../gameEligibility'
import * as memberReads from '../router/memberReads'
import * as experimentalInstallApp from '../experimentalInstallAppSetting'
import * as macSteamAdoption from '../macSteamAdoption'
import * as adoptionWatch from '../adoptionWatch'
import * as installPolling from '../library/installPolling'
import { install } from '../installRouteShell'
import type SteamGame from '../games'

const APP_ID = '100'
const ARGS = { path: '/Steam', platformToInstall: 'Mac' } as InstallArgs
const MANIFEST = '/Steam/steamapps/appmanifest_100.acf'

interface Call {
  channel: string
  args: unknown[]
}

/** `replies` answers a channel; a channel with no reply is held forever (an await on it would hang the test). */
function scriptedRust(replies: Record<string, () => Promise<unknown>>) {
  const calls: Call[] = []
  const requestRustInvoke = (
    channel: string,
    args: unknown[]
  ): Promise<unknown> => {
    calls.push({ channel, args })
    const reply = replies[channel]
    return reply ? reply() : new Promise<unknown>(() => undefined)
  }
  return { calls, requestRustInvoke }
}

function gameOver(
  rust: ReturnType<typeof scriptedRust>,
  opts: { nativeInstall?: boolean; resumePending?: boolean } = {}
) {
  const deps = {
    requestRustInvoke: rust.requestRustInvoke,
    aborts: createTestAbortRegistry(),
    runner: {},
    config: {
      getSettings: () => ({
        enableSteamNativeInstall: opts.nativeInstall ?? true,
        steamExperimentalInstallApp: false,
        defaultSteamPath: '/Steam'
      })
    },
    stores: { steam: { steamMetadataStore: { get: () => undefined } } },
    steamSession: {
      authTrigger: { noteSteamAuthTrigger: jest.fn() },
      libraryState: {
        library: {
          get: () =>
            opts.resumePending
              ? { install: { steamResumePending: true } }
              : undefined
        }
      },
      gameSession: createSteamGameSessionState()
    }
  }
  return { appId: APP_ID, deps } as unknown as SteamGame & { deps: typeof deps }
}

const channels = (calls: Call[]) => calls.map((c) => c.channel)
const of = (calls: Call[], channel: string) =>
  calls.filter((c) => c.channel === channel)

let startPolling: jest.SpyInstance
let clearAdoption: jest.SpyInstance

beforeEach(() => {
  jest
    .spyOn(eligibility, 'clearStaleBridgeVerdict')
    .mockImplementation(() => {})
  jest.spyOn(eligibility, 'ensurePlatformsCaptured').mockResolvedValue()
  jest.spyOn(memberReads, 'isBottleEligibleFromMirror').mockReturnValue(false)
  jest
    .spyOn(experimentalInstallApp, 'isSteamExperimentalInstallAppEnabled')
    .mockReturnValue(false)
  jest.spyOn(macSteamAdoption, 'probeSteamPid').mockResolvedValue(null)
  clearAdoption = jest
    .spyOn(adoptionWatch, 'clearAndUnwatchPendingAdoption')
    .mockImplementation(() => {})
  startPolling = jest
    .spyOn(installPolling, 'startInstallPolling')
    .mockResolvedValue(true)
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('installRouteShell.install', () => {
  it('the native route makes one steaminstall_install call for two concurrent installs and runs the adoption tail once', async () => {
    let release: (reply: unknown) => void = () => undefined
    const installReply = new Promise<unknown>((resolve) => {
      release = resolve
    })
    const rust = scriptedRust({ steaminstall_install: () => installReply })
    const game = gameOver(rust)

    const first = install(game, ARGS)
    const second = install(game, ARGS)
    for (
      let i = 0;
      i < 10 && of(rust.calls, 'steaminstall_install').length === 0;
      i++
    ) {
      await Promise.resolve()
    }
    release({
      result: { status: 'done' },
      handoff: { manifestPath: MANIFEST, skippedDepots: ['102'] }
    })
    const [a, b] = await Promise.all([first, second])

    expect(a).toEqual({ status: 'done' })
    expect(b).toEqual({ status: 'done' })
    expect(of(rust.calls, 'steaminstall_install')).toHaveLength(1)
    expect(of(rust.calls, 'steaminstall_install')[0]?.args).toEqual([
      {
        appId: APP_ID,
        os: expect.stringMatching(/^(macos|linux|windows)$/),
        targetSteamappsDirOverride: null,
        pollerSource: null,
        installArgs: { ...ARGS }
      }
    ])
    // The tail ran once: Steam not running drops any stale record, then the handoff poll starts.
    expect(clearAdoption).toHaveBeenCalledTimes(1)
    expect(startPolling).toHaveBeenCalledTimes(1)
    expect(startPolling).toHaveBeenCalledWith(game.deps, APP_ID, {
      isNativeHandoff: true,
      skippedDepots: ['102']
    })
    expect(
      game.deps.steamSession.authTrigger.noteSteamAuthTrigger
    ).toHaveBeenCalledWith('user-install')
  })

  it('the tail asks a running Steam to adopt through steaminstall_helper_request (kind install) when InstallApp is on', async () => {
    jest
      .spyOn(experimentalInstallApp, 'isSteamExperimentalInstallAppEnabled')
      .mockReturnValue(true)
    jest.spyOn(macSteamAdoption, 'probeSteamPid').mockResolvedValue(4242)
    const rust = scriptedRust({
      steaminstall_install: () =>
        Promise.resolve({
          result: { status: 'done' },
          handoff: { manifestPath: MANIFEST, skippedDepots: [] }
        }),
      steaminstall_helper_request: () =>
        Promise.resolve({ kind: 'ok', folderIndex: 0 })
    })
    const game = gameOver(rust)

    await expect(install(game, ARGS)).resolves.toEqual({ status: 'done' })
    expect(of(rust.calls, 'steaminstall_helper_request')).toEqual([
      {
        channel: 'steaminstall_helper_request',
        args: [{ kind: 'install', appId: APP_ID, libraryPath: '/Steam' }]
      }
    ])
    expect(clearAdoption).toHaveBeenCalledTimes(1)
    expect(startPolling).toHaveBeenCalledWith(game.deps, APP_ID, {
      isNativeHandoff: false,
      skippedDepots: []
    })
  })

  it('a failed native install runs no adoption step', async () => {
    const rust = scriptedRust({
      steaminstall_install: () =>
        Promise.resolve({
          result: { status: 'error', error: 'The Steam download failed.' }
        })
    })
    const game = gameOver(rust)
    await expect(install(game, ARGS)).resolves.toEqual({
      status: 'error',
      error: 'The Steam download failed.'
    })
    expect(clearAdoption).not.toHaveBeenCalled()
    expect(startPolling).not.toHaveBeenCalled()
  })

  it('with native install OFF the install is handed to Steam through steaminstall_handoff', async () => {
    const rust = scriptedRust({
      steaminstall_handoff: () =>
        Promise.resolve({
          result: { status: 'done', handedOffToSteam: true }
        })
    })
    const game = gameOver(rust, { nativeInstall: false })
    await expect(install(game, ARGS)).resolves.toEqual({
      status: 'done',
      handedOffToSteam: true
    })
    expect(channels(rust.calls)).toEqual(['steaminstall_handoff'])
    expect(rust.calls[0]?.args).toEqual([
      { appId: APP_ID, experimentalInstallApp: false, path: '/Steam' }
    ])
  })

  it('a rejected hand-off fails closed to the generic install error', async () => {
    const rust = scriptedRust({
      steaminstall_handoff: () =>
        Promise.reject(new Error('steaminstall:not-ready'))
    })
    const game = gameOver(rust, { nativeInstall: false })
    const result = await install(game, ARGS)
    expect(result.status).toBe('error')
    expect(result.errorAction).toBe('retry')
  })

  it('no pending resume sends no steaminstall_resume (a normal fresh install)', async () => {
    const rust = scriptedRust({
      steaminstall_install: () =>
        Promise.resolve({ result: { status: 'done' } })
    })
    const game = gameOver(rust)
    await expect(install(game, ARGS)).resolves.toEqual({ status: 'done' })
    expect(channels(rust.calls)).toEqual(['steaminstall_install'])
  })

  it('a pending resume sends steaminstall_resume first, and its failure does not block the install', async () => {
    const rust = scriptedRust({
      steaminstall_resume: () => Promise.reject(new Error('resume failed')),
      steaminstall_install: () =>
        Promise.resolve({ result: { status: 'done' } })
    })
    const game = gameOver(rust, { resumePending: true })
    await expect(install(game, ARGS)).resolves.toEqual({ status: 'done' })
    expect(channels(rust.calls)).toEqual([
      'steaminstall_resume',
      'steaminstall_install'
    ])
    expect(rust.calls[0]?.args).toEqual([{ appId: APP_ID }])
  })
})
