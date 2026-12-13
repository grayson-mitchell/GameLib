/**
 * The ack-less GOG frames Rust sends the sidecar (Phase 92.1-06, D-12, D-22): `gogInstallAwaitingUser` becomes the
 * `installAwaitingUser-<app>` bus event the install stall watchdog pauses on, and `gogSignInChanged` is applied to the TS sign-in
 * probe state through the same three calls the `steamSignInChanged` listener makes.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import * as logger from 'backend/logger'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import {
  registerGogInstallAwaitingUserListener,
  registerGogSignInChangedListener
} from '../oneWayFrames'

const GOG_INSTALL_AWAITING_USER_FRAME_DROPPED =
  'gogInstallAwaitingUser: dropped a frame that failed its schema'
const GOG_SIGN_IN_FRAME_DROPPED =
  'gogSignInChanged: dropped a frame that failed its schema'

type Listener = (event: unknown, ...args: unknown[]) => void

let logWarning: jest.SpyInstance

beforeEach(() => {
  logWarning = jest.spyOn(logger, 'logWarning').mockImplementation(() => {})
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('gogInstallAwaitingUser listener', () => {
  const CHANNEL = 'gogInstallAwaitingUser'

  function install() {
    const listeners = new Map<string, Listener>()
    const emit = jest.fn()
    registerGogInstallAwaitingUserListener(
      {
        on: (channel, listener) => {
          listeners.set(channel, listener)
        }
      },
      { emit } as never
    )
    const frame = (...args: unknown[]): void => {
      listeners.get(CHANNEL)?.({}, ...args)
    }
    return { listeners, emit, frame }
  }

  test('registers exactly one listener, on its channel', () => {
    expect([...install().listeners.keys()]).toEqual([CHANNEL])
  })

  test('a frame for app A emits installAwaitingUser-A with the flag, true then false', () => {
    const { emit, frame } = install()
    frame({ appName: '1207658930', awaiting: true })
    frame({ appName: '1207658930', awaiting: false })
    expect(emit).toHaveBeenCalledTimes(2)
    expect(emit).toHaveBeenNthCalledWith(
      1,
      'installAwaitingUser-1207658930',
      true
    )
    expect(emit).toHaveBeenNthCalledWith(
      2,
      'installAwaitingUser-1207658930',
      false
    )
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['x']],
    ['no flag', [{ appName: 'A' }]],
    ['a non-boolean flag', [{ appName: 'A', awaiting: 'yes' }]],
    ['an empty app name', [{ appName: '', awaiting: true }]],
    ['an extra key', [{ appName: 'A', awaiting: true, extra: 1 }]],
    ['a second argument', [{ appName: 'A', awaiting: true }, 1]]
  ])('a malformed frame is dropped with one fixed line: %s', (_n, args) => {
    const { emit, frame } = install()
    frame(...args)
    expect(emit).not.toHaveBeenCalled()
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(logWarning.mock.calls[0]?.[0]).toBe(
      GOG_INSTALL_AWAITING_USER_FRAME_DROPPED
    )
  })
})

describe('gogSignInChanged listener', () => {
  const CHANNEL = 'gogSignInChanged'

  function install() {
    const listeners = new Map<string, Listener>()
    const deps = createTestManagerDeps()
    // The test stores outlive a case, so the flag a case latched is cleared before the next one starts.
    deps.stores.gog.configStore.delete('expired')
    registerGogSignInChangedListener(
      {
        on: (channel, listener) => {
          listeners.set(channel, listener)
        }
      },
      () => deps
    )
    const frame = (...args: unknown[]): void => {
      listeners.get(CHANNEL)?.({}, ...args)
    }
    const flag = (): unknown =>
      deps.stores.gog.configStore.get_nodefault('expired')
    return { listeners, deps, frame, flag }
  }

  test('registers exactly one listener, on its channel', () => {
    expect([...install().listeners.keys()]).toEqual([CHANNEL])
  })

  test('a signedIn frame notes the gog sign-in once: the epoch moves and the outcome is healthy', () => {
    const { deps, frame } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const before = deps.signIn.epochs.capture('gog')
    frame({ kind: 'signedIn' })
    expect(note).toHaveBeenCalledTimes(1)
    expect(note).toHaveBeenCalledWith('gog')
    expect(deps.signIn.epochs.isCurrent('gog', before)).toBe(false)
    expect(deps.signIn.outcomes.get().gog).toBe('healthy')
  })

  test('a signedOut frame notes the gog sign-out once', () => {
    const { deps, frame } = install()
    frame({ kind: 'signedIn' })
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    frame({ kind: 'signedOut' })
    expect(note).toHaveBeenCalledTimes(1)
    expect(note).toHaveBeenCalledWith('gog')
    expect(deps.signIn.outcomes.get().gog).toBeUndefined()
  })

  test('an expired verdict applies applySignInVerdict with its outcome: latches the flag, records and publishes once; a repeat changes nothing', () => {
    const { deps, frame, flag } = install()
    const record = jest.spyOn(deps.signIn.outcomes, 'record')
    const publish = jest.spyOn(deps.signIn.outcomes, 'publish')
    frame({ kind: 'verdict', outcome: 'expired' })
    expect(flag()).toBe(true)
    expect(record).toHaveBeenCalledTimes(1)
    expect(record).toHaveBeenCalledWith('gog', 'expired')
    expect(publish).toHaveBeenCalledTimes(1)
    frame({ kind: 'verdict', outcome: 'expired' })
    expect(record).toHaveBeenCalledTimes(1)
    expect(publish).toHaveBeenCalledTimes(1)
  })

  test('a healthy verdict clears a latched flag; an unknown verdict never writes', () => {
    const { deps, frame, flag } = install()
    frame({ kind: 'verdict', outcome: 'expired' })
    const record = jest.spyOn(deps.signIn.outcomes, 'record')
    frame({ kind: 'verdict', outcome: 'unknown' })
    expect(flag()).toBe(true)
    expect(record).not.toHaveBeenCalled()
    frame({ kind: 'verdict', outcome: 'healthy' })
    expect(flag()).toBeUndefined()
    expect(record).toHaveBeenCalledWith('gog', 'healthy')
  })

  test('the frame never touches another stores sign-in state', () => {
    const { deps, frame } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    frame({ kind: 'signedIn' })
    expect(note).not.toHaveBeenCalledWith('steam')
    expect(deps.signIn.outcomes.get().steam).toBeUndefined()
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['signedIn']],
    ['an unknown kind', [{ kind: 'loggedIn' }]],
    ['a verdict with no outcome', [{ kind: 'verdict' }]],
    ['a verdict with an unknown outcome', [{ kind: 'verdict', outcome: 'ok' }]],
    [
      'a signedIn that carries an outcome',
      [{ kind: 'signedIn', outcome: 'healthy' }]
    ],
    ['an extra key', [{ kind: 'signedIn', token: 'x' }]],
    ['a second argument', [{ kind: 'signedIn' }, { kind: 'signedOut' }]]
  ])('a malformed frame is dropped with one fixed line: %s', (_name, args) => {
    const { deps, frame, flag } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const out = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const record = jest.spyOn(deps.signIn.outcomes, 'record')
    const publish = jest.spyOn(deps.signIn.outcomes, 'publish')
    const before = deps.signIn.epochs.capture('gog')
    frame(...args)
    expect(note).not.toHaveBeenCalled()
    expect(out).not.toHaveBeenCalled()
    expect(record).not.toHaveBeenCalled()
    expect(publish).not.toHaveBeenCalled()
    expect(flag()).toBeUndefined()
    expect(deps.signIn.epochs.isCurrent('gog', before)).toBe(true)
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(logWarning.mock.calls[0]?.[0]).toBe(GOG_SIGN_IN_FRAME_DROPPED)
  })
})

describe('the listeners', () => {
  test('create no timer, handle or promise and write no store (the sidecar exit contract; Rust is the one writer)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'oneWayFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setTimeout|setInterval|new Promise/)
    expect(source).not.toMatch(/gogInstalledGamesStore|gogLibraryStore/)
  })
})
