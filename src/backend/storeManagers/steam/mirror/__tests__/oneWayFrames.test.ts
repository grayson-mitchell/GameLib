/**
 * The two ack-less shell frames (Phase 89-15, D-27): `steamAdoptionState` and `steamMacArchVerdict`. Each listener
 * does what the Phase 80 handler's arm did, answers nothing, and ignores a malformed frame.
 */
import * as logger from 'backend/logger'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { steamLibraryTestHandle } from 'backend/testUtils/steamLibrarySeed'
import * as adoptionWatch from '../../adoptionWatch'
import * as adoptionStatus from '../../adoptionStatus'
import * as macArch from '../../library/macArch'
import {
  registerSteamAdoptionStateListener,
  registerSteamMacArchVerdictListener
} from '../oneWayFrames'

type Listener = (event: unknown, ...args: unknown[]) => void

function install(
  register: (
    ipc: { on: (channel: string, listener: Listener) => void },
    manager: () => ReturnType<typeof createTestManagerDeps>
  ) => void
) {
  const listeners = new Map<string, Listener>()
  const deps = createTestManagerDeps()
  register(
    {
      on: (channel, listener) => {
        listeners.set(channel, listener)
      }
    },
    () => deps
  )
  return { listeners, deps }
}

let logInfo: jest.SpyInstance
let clearAndUnwatchPendingAdoption: jest.SpyInstance
let noteAdoptionSignedIn: jest.SpyInstance
let promptI386Recovery: jest.SpyInstance

beforeEach(() => {
  logInfo = jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  clearAndUnwatchPendingAdoption = jest
    .spyOn(adoptionWatch, 'clearAndUnwatchPendingAdoption')
    .mockImplementation(() => undefined)
  noteAdoptionSignedIn = jest
    .spyOn(adoptionStatus, 'noteAdoptionSignedIn')
    .mockImplementation(() => undefined)
  promptI386Recovery = jest
    .spyOn(macArch, 'promptI386Recovery')
    .mockResolvedValue(undefined)
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('steamAdoptionState listener', () => {
  const channel = 'steamAdoptionState'

  test('registers exactly one listener, on its channel', () => {
    const { listeners } = install(registerSteamAdoptionStateListener)
    expect([...listeners.keys()]).toEqual([channel])
  })

  test('an adopted frame clears and unwatches the pending adoption and logs once', () => {
    const { listeners, deps } = install(registerSteamAdoptionStateListener)
    listeners.get(channel)?.(
      {},
      { appId: '220', adopted: true, signedIn: null }
    )
    expect(clearAndUnwatchPendingAdoption).toHaveBeenCalledWith(deps, '220')
    expect(noteAdoptionSignedIn).not.toHaveBeenCalled()
    expect(logInfo).toHaveBeenCalledWith(
      'steamAdoptionState appId=220 adopted',
      'Steam'
    )
  })

  test('a not-adopted frame notes the signed-in reading and clears nothing', () => {
    const { listeners, deps } = install(registerSteamAdoptionStateListener)
    listeners.get(channel)?.(
      {},
      { appId: '220', adopted: false, signedIn: true }
    )
    expect(noteAdoptionSignedIn).toHaveBeenCalledWith(deps, '220', true)
    listeners.get(channel)?.(
      {},
      { appId: '220', adopted: false, signedIn: null }
    )
    expect(noteAdoptionSignedIn).toHaveBeenLastCalledWith(deps, '220', null)
    expect(clearAndUnwatchPendingAdoption).not.toHaveBeenCalled()
  })

  test('a malformed frame is ignored', () => {
    const { listeners } = install(registerSteamAdoptionStateListener)
    const on = listeners.get(channel)
    on?.({}, { appId: 'x', adopted: true, signedIn: null })
    on?.({}, { appId: '220', adopted: true })
    on?.({}, { appId: '220', adopted: true, signedIn: null, extra: 1 })
    on?.({}, 'frame')
    on?.({})
    expect(clearAndUnwatchPendingAdoption).not.toHaveBeenCalled()
    expect(noteAdoptionSignedIn).not.toHaveBeenCalled()
  })

  test('answers nothing: the listener returns undefined', () => {
    const { listeners } = install(registerSteamAdoptionStateListener)
    expect(
      listeners.get(channel)?.(
        {},
        { appId: '220', adopted: false, signedIn: null }
      )
    ).toBeUndefined()
  })
})

describe('steamMacArchVerdict listener', () => {
  const channel = 'steamMacArchVerdict'

  test('registers exactly one listener, on its channel', () => {
    const { listeners } = install(registerSteamMacArchVerdictListener)
    expect([...listeners.keys()]).toEqual([channel])
  })

  test("a '32' verdict logs the known-fix entry with the mirror's title and starts the recovery prompt", () => {
    const { listeners, deps } = install(registerSteamMacArchVerdictListener)
    steamLibraryTestHandle(deps.steamSession.libraryState).set('220', {
      title: 'Half-Life 2'
    } as never)
    listeners.get(channel)?.({}, { appId: '220', verdict: '32' })
    expect(promptI386Recovery).toHaveBeenCalledWith(deps, '220')
    const line = String(logInfo.mock.calls[0]?.[0])
    expect(line).toContain('appId 220 is 32-bit')
    expect(line).toContain('"title":"Half-Life 2"')
  })

  test("a '32' verdict for an app the mirror lacks names the appId as its title", () => {
    const { listeners } = install(registerSteamMacArchVerdictListener)
    listeners.get(channel)?.({}, { appId: '999', verdict: '32' })
    expect(String(logInfo.mock.calls[0]?.[0])).toContain('"title":"999"')
    expect(promptI386Recovery).toHaveBeenCalledTimes(1)
  })

  test("a '64' verdict does nothing", () => {
    const { listeners } = install(registerSteamMacArchVerdictListener)
    listeners.get(channel)?.({}, { appId: '220', verdict: '64' })
    expect(promptI386Recovery).not.toHaveBeenCalled()
    expect(logInfo).not.toHaveBeenCalled()
  })

  test('a failing prompt does not escape the listener', async () => {
    promptI386Recovery.mockRejectedValue(new Error('boom'))
    const { listeners } = install(registerSteamMacArchVerdictListener)
    expect(() =>
      listeners.get(channel)?.({}, { appId: '220', verdict: '32' })
    ).not.toThrow()
    await new Promise((resolve) => setImmediate(resolve))
  })

  test('a malformed frame is ignored', () => {
    const { listeners } = install(registerSteamMacArchVerdictListener)
    const on = listeners.get(channel)
    on?.({}, { appId: '220', verdict: '16' })
    on?.({}, { appId: '220' })
    on?.({}, { appId: 'x', verdict: '32' })
    on?.({}, { appId: '220', verdict: '32', extra: 1 })
    on?.({})
    expect(promptI386Recovery).not.toHaveBeenCalled()
  })
})
