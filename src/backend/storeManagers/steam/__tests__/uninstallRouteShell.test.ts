/**
 * uninstallRouteShell.ts (Phase 90.1, 90.1-24, user ruling 1): the TS uninstall routing in front of the Rust native
 * terminals.
 *
 * Over a scripted rustInvoke, with the routing reads spied (no module mocks): setting ON sends one
 * `steaminstall_uninstall_native` in mode `gamelib` and reads no adoption record; setting OFF with no pending record
 * sends mode `delegate`, and the reply's `clearPendingAdoption` deletes the record and pushes the page status without a
 * second unwatch; a pending record Steam never adopted sends mode `direct`; a bridge bottle routes to
 * `uninstallBridgeGame` and sends nothing to Rust; a `root === null` install is refused with no Rust call. What each
 * mode does inside is pinned by golden/uninstall (`gamelib-steaminstall/tests/golden_uninstall.rs`), not here.
 */
import { join, resolve } from 'node:path'
import * as eligibility from '../gameEligibility'
import * as memberReads from '../router/memberReads'
import * as bridgeBottle from '../bridgeBottle'
import * as installRoot from '../library/installRoot'
import * as acfState from '../library/acfState'
import * as nativeInstallSetting from '../nativeInstallSetting'
import * as macSteamAdoption from '../macSteamAdoption'
import * as adoptionWatch from '../adoptionWatch'
import * as adoptionStatus from '../adoptionStatus'
import * as rustSteamPoll from '../pollRust/rustSteamPoll'
import * as knownInstalls from 'backend/safety/knownInstalls'
import * as protectedRoots from 'backend/safety/protectedRoots'
import * as uninstallBridge from '../uninstallBridge'
import * as uninstallBottle from '../uninstallBottle'
import { uninstall } from '../uninstallRouteShell'
import type SteamGame from '../games'
import type { RemoveArgs } from 'common/types/game_manager'

const APP_ID = '100'
const INSTALL_PATH = resolve('/Steam/steamapps/common/Game')
const MANIFEST = join(resolve(INSTALL_PATH, '..', '..'), 'appmanifest_100.acf')
const ROOTS = {
  steamRoot: '/Steam',
  bottleSteamappsRoot: null,
  bridgeSteamappsRoot: null
}
const RECORD = {
  steamPid: 50647,
  manifestPath: MANIFEST,
  baseline: { mtimeMs: 1, content: 'gamelib' },
  recordedAt: 0
}
const ADOPTION_STORE = { name: 'steamPendingAdoptionStore' }
const ARGS = {} as RemoveArgs

interface Call {
  channel: string
  args: unknown[]
}

/** `replies` answers a channel; a channel with no reply rejects, so an unexpected call is visible as a failure. */
function scriptedRust(replies: Record<string, () => Promise<unknown>>) {
  const calls: Call[] = []
  const requestRustInvoke = (
    channel: string,
    args: unknown[]
  ): Promise<unknown> => {
    calls.push({ channel, args })
    const reply = replies[channel]
    return reply ? reply() : Promise.reject(new Error(`unscripted ${channel}`))
  }
  return { calls, requestRustInvoke }
}

function gameOver(rust: ReturnType<typeof scriptedRust>) {
  const sendFrontendMessage = jest.fn()
  const deps = {
    requestRustInvoke: rust.requestRustInvoke,
    paths: {},
    runner: {},
    libraryManagers: {},
    config: { getSettings: () => ({ defaultSteamPath: '/Steam' }) },
    stores: { steam: { steamPendingAdoptionStore: ADOPTION_STORE } },
    steamBottle: { isBottleReady: () => true },
    sendFrontendMessage,
    steamInstallRuntime: {
      adoption: { signedIn: new Map([[APP_ID, true]]), pushSeq: { last: 0 } }
    },
    steamSession: {
      libraryState: {
        library: {
          get: () => ({
            title: 'Game',
            install: { install_path: INSTALL_PATH }
          })
        }
      }
    }
  }
  return { appId: APP_ID, deps } as unknown as SteamGame & { deps: typeof deps }
}

const OK = () => Promise.resolve({ stdout: '', stderr: '' })
const CLEARING = () =>
  Promise.resolve({ stdout: '', stderr: '', clearPendingAdoption: true })

const of = (calls: Call[], channel: string) =>
  calls.filter((c) => c.channel === channel)
const sentModes = (calls: Call[]) =>
  of(calls, 'steaminstall_uninstall_native').map(
    (c) => (c.args[0] as { mode: string }).mode
  )

let resolveRoot: jest.SpyInstance
let findBridge: jest.SpyInstance
let deleteSetting: jest.SpyInstance
let readRecord: jest.SpyInstance
let decide: jest.SpyInstance
let clearRecord: jest.SpyInstance
let pushStatus: jest.SpyInstance
let bridgeUninstall: jest.SpyInstance
let bottleUninstall: jest.SpyInstance

beforeEach(() => {
  jest.spyOn(eligibility, 'ensurePlatformsCaptured').mockResolvedValue()
  jest.spyOn(memberReads, 'isBottleEligibleFromMirror').mockReturnValue(false)
  findBridge = jest
    .spyOn(bridgeBottle, 'findBridgeInstallBottle')
    .mockReturnValue(null)
  resolveRoot = jest
    .spyOn(installRoot, 'resolveInstallRoot')
    .mockResolvedValue('native')
  jest
    .spyOn(installRoot, 'isBridgeAuthoritativeForInstallState')
    .mockReturnValue(false)
  jest.spyOn(rustSteamPoll, 'pollRootsFor').mockReturnValue(ROOTS)
  jest
    .spyOn(knownInstalls, 'collectKnownInstalls')
    .mockReturnValue([{ key: 'gog:7', path: '/Games/Other' }])
  jest.spyOn(knownInstalls, 'titleForKnownKey').mockReturnValue('Other Game')
  jest.spyOn(protectedRoots, 'protectedRootsFor').mockReturnValue(['/Apps'])
  deleteSetting = jest
    .spyOn(nativeInstallSetting, 'isSteamNativeDeleteEnabled')
    .mockReturnValue(false)
  readRecord = jest
    .spyOn(macSteamAdoption, 'readPendingAdoption')
    .mockReturnValue(undefined)
  jest.spyOn(macSteamAdoption, 'probeSteamPid').mockResolvedValue(50647)
  jest
    .spyOn(macSteamAdoption, 'readAcfSnapshot')
    .mockResolvedValue(RECORD.baseline)
  decide = jest
    .spyOn(macSteamAdoption, 'decidePlayAdoption')
    .mockReturnValue('restart')
  jest.spyOn(adoptionWatch, 'readSteamAdoption').mockResolvedValue(null)
  jest.spyOn(acfState, 'readAcfState').mockResolvedValue({
    state: 'installed',
    installPath: INSTALL_PATH,
    stateFlags: 4
  } as Awaited<ReturnType<typeof acfState.readAcfState>>)
  clearRecord = jest
    .spyOn(macSteamAdoption, 'clearPendingAdoption')
    .mockImplementation(() => {})
  pushStatus = jest
    .spyOn(adoptionStatus, 'pushSteamAdoptionStatus')
    .mockImplementation(() => {})
  bridgeUninstall = jest
    .spyOn(uninstallBridge, 'uninstallBridgeGame')
    .mockResolvedValue({ stdout: '', stderr: '' })
  bottleUninstall = jest
    .spyOn(uninstallBottle, 'uninstallBottleGameDirectly')
    .mockResolvedValue({ stdout: '', stderr: '' })
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('uninstallRouteShell.uninstall', () => {
  it('setting ON sends one steaminstall_uninstall_native in mode gamelib with the removal inputs, and reads no adoption record', async () => {
    deleteSetting.mockReturnValue(true)
    const rust = scriptedRust({ steaminstall_uninstall_native: OK })

    const result = await uninstall(gameOver(rust), ARGS)

    expect(result).toEqual({ stdout: '', stderr: '' })
    expect(rust.calls.map((c) => c.channel)).toEqual([
      'steaminstall_uninstall_native'
    ])
    expect(of(rust.calls, 'steaminstall_uninstall_native')[0]?.args).toEqual([
      {
        appId: APP_ID,
        mode: 'gamelib',
        roots: ROOTS,
        bridgeAuthoritative: false,
        knownInstalls: [
          { key: 'gog:7', path: '/Games/Other', title: 'Other Game' }
        ],
        protectedRoots: ['/Apps']
      }
    ])
    expect(readRecord).not.toHaveBeenCalled()
    expect(clearRecord).not.toHaveBeenCalled()
  })

  it('setting OFF with no pending record sends mode delegate, then clears the record and pushes the status without unwatching again', async () => {
    const rust = scriptedRust({ steaminstall_uninstall_native: CLEARING })
    const game = gameOver(rust)

    const result = await uninstall(game, ARGS)

    expect(sentModes(rust.calls)).toEqual(['delegate'])
    expect(result).toEqual({ stdout: '', stderr: '' })
    expect(clearRecord).toHaveBeenCalledWith(APP_ID, ADOPTION_STORE)
    expect(game.deps.steamInstallRuntime.adoption.signedIn.has(APP_ID)).toBe(
      false
    )
    expect(pushStatus).toHaveBeenCalledWith(game.deps, APP_ID)
    expect(rust.calls.map((c) => c.channel)).toEqual([
      'steaminstall_uninstall_native'
    ])
    expect(decide).not.toHaveBeenCalled()
  })

  it('a pending record the running Steam never adopted sends mode direct for the removal leg', async () => {
    readRecord.mockReturnValue(RECORD)
    const rust = scriptedRust({ steaminstall_uninstall_native: CLEARING })

    const result = await uninstall(gameOver(rust), ARGS)

    expect(sentModes(rust.calls)).toEqual(['direct'])
    expect(result).toEqual({ stdout: '', stderr: '' })
    expect(clearRecord).toHaveBeenCalledWith(APP_ID, ADOPTION_STORE)
  })

  it('a pending record Steam adopted is delegated, not removed directly', async () => {
    readRecord.mockReturnValue(RECORD)
    decide.mockReturnValue('launch')
    const rust = scriptedRust({ steaminstall_uninstall_native: CLEARING })

    await uninstall(gameOver(rust), ARGS)

    expect(sentModes(rust.calls)).toEqual(['delegate'])
  })

  it('a refusal reply keeps the record and passes through; a rejection is failed, never a clean removal', async () => {
    deleteSetting.mockReturnValue(true)
    const refused = scriptedRust({
      steaminstall_uninstall_native: () =>
        Promise.resolve({ stdout: '', stderr: 'Refused', refused: true })
    })
    expect(await uninstall(gameOver(refused), ARGS)).toEqual({
      stdout: '',
      stderr: 'Refused',
      refused: true
    })
    expect(clearRecord).not.toHaveBeenCalled()

    const rejected = scriptedRust({
      steaminstall_uninstall_native: () => Promise.reject(new Error('timeout'))
    })
    const result = await uninstall(gameOver(rejected), ARGS)
    expect(result.failed).toBe(true)
    expect(result.refused).toBeUndefined()
    expect(clearRecord).not.toHaveBeenCalled()
  })

  it('a bridge bottle routes to uninstallBridgeGame and sends nothing to Rust', async () => {
    findBridge.mockReturnValue('GameLib-Bridge-100')
    const rust = scriptedRust({})
    const game = gameOver(rust)

    await uninstall(game, ARGS)

    expect(bridgeUninstall).toHaveBeenCalledWith(game)
    expect(rust.calls).toEqual([])
    expect(resolveRoot).not.toHaveBeenCalled()
  })

  it('a bottle root routes to uninstallBottleGameDirectly and sends nothing to Rust', async () => {
    resolveRoot.mockResolvedValue('bottle')
    const rust = scriptedRust({})
    const game = gameOver(rust)

    await uninstall(game, ARGS)

    expect(bottleUninstall).toHaveBeenCalledWith(game)
    expect(rust.calls).toEqual([])
  })

  it('root === null refuses with no Rust call', async () => {
    resolveRoot.mockResolvedValue(null)
    deleteSetting.mockReturnValue(true)
    const rust = scriptedRust({})

    const result = await uninstall(gameOver(rust), ARGS)

    expect(result).toEqual({
      stdout: '',
      stderr: `Refused to uninstall: install_path does not resolve inside any known root for appId ${APP_ID}`,
      refused: true
    })
    expect(rust.calls).toEqual([])
    expect(bridgeUninstall).not.toHaveBeenCalled()
    expect(bottleUninstall).not.toHaveBeenCalled()
  })

  it('a non-numeric appId on a native root is refused before any Rust call', async () => {
    const rust = scriptedRust({})
    const game = gameOver(rust)
    ;(game as { appId: string }).appId = '10x'

    const result = await uninstall(game, ARGS)

    expect(result).toEqual({
      stdout: '',
      stderr: 'Invalid appId: 10x',
      refused: true
    })
    expect(rust.calls).toEqual([])
  })
})
