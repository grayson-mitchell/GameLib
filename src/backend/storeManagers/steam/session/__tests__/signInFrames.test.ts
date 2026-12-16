/**
 * The two Steam sign-in frames the sidecar still hears (Phase 92.3, 92.3-14). The shell's Rust sign-in owner owns the probe pass,
 * the outcome map and every verdict; the sidecar keeps the half of Steam's sign-in only it can reach: the lease drop on a
 * `steamSignInChanged` `signedOut` frame, and the `credentialsMissing` flag in the TypeScript Steam config store, written by the
 * owner's `steamCredentialsMissingChanged` frame (Decision D).
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import * as logger from 'backend/logger'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import {
  registerSteamCredentialsMissingListener,
  registerSteamLeaseDropListener
} from '../signInFrames'

type Listener = (event: unknown, ...args: unknown[]) => void

const SIGN_IN_CHANNEL = 'steamSignInChanged'
const FLAG_CHANNEL = 'steamCredentialsMissingChanged'
const FLAG_FRAME_DROPPED =
  'steamCredentialsMissingChanged: dropped a frame that failed its schema'

function installLeaseDrop() {
  const listeners = new Map<string, Listener>()
  const deps = createTestManagerDeps()
  registerSteamLeaseDropListener(
    {
      on: (channel, listener) => {
        listeners.set(channel, listener)
      }
    },
    () => deps
  )
  const frame = (...args: unknown[]): void => {
    listeners.get(SIGN_IN_CHANNEL)?.({}, ...args)
  }
  return { listeners, deps, frame }
}

function installFlag() {
  const listeners = new Map<string, Listener>()
  const deps = createTestManagerDeps()
  // The test stores outlive a case, so the flag a case latched is cleared before the next one starts.
  deps.stores.steam.configStore.delete('credentialsMissing')
  registerSteamCredentialsMissingListener(
    {
      on: (channel, listener) => {
        listeners.set(channel, listener)
      }
    },
    () => deps
  )
  const frame = (...args: unknown[]): void => {
    listeners.get(FLAG_CHANNEL)?.({}, ...args)
  }
  const flag = (): unknown =>
    deps.stores.steam.configStore.get_nodefault('credentialsMissing')
  return { listeners, deps, frame, flag }
}

let logWarning: jest.SpyInstance

beforeEach(() => {
  logWarning = jest.spyOn(logger, 'logWarning').mockImplementation(() => {})
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('steamSignInChanged lease-drop listener', () => {
  test('registers exactly one listener, on its channel', () => {
    const { listeners } = installLeaseDrop()
    expect([...listeners.keys()]).toEqual([SIGN_IN_CHANNEL])
  })

  test('a signedOut frame drops the shim leases once (P-10)', () => {
    const { deps, frame } = installLeaseDrop()
    const drop = jest.spyOn(deps.steamUser, 'dropLeases')
    frame({ kind: 'signedOut' })
    expect(drop).toHaveBeenCalledTimes(1)
  })

  test('a signedIn or verdict frame leaves the leases held and touches no outcome, epoch or flag', () => {
    const { deps, frame } = installLeaseDrop()
    const drop = jest.spyOn(deps.steamUser, 'dropLeases')
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const out = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const record = jest.spyOn(deps.signIn.outcomes, 'record')
    const before = deps.signIn.epochs.capture('steam')
    frame({ kind: 'signedIn' })
    frame({ kind: 'verdict', outcome: 'expired' })
    frame({ kind: 'verdict', outcome: 'healthy' })
    expect(drop).not.toHaveBeenCalled()
    expect(note).not.toHaveBeenCalled()
    expect(out).not.toHaveBeenCalled()
    expect(record).not.toHaveBeenCalled()
    expect(deps.signIn.epochs.isCurrent('steam', before)).toBe(true)
  })

  test('a signedOut frame notes no sign-out and moves no epoch: the shell owner does that', () => {
    const { deps, frame } = installLeaseDrop()
    const out = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const before = deps.signIn.epochs.capture('steam')
    frame({ kind: 'signedOut' })
    expect(out).not.toHaveBeenCalled()
    expect(deps.signIn.epochs.isCurrent('steam', before)).toBe(true)
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['signedOut']],
    ['an unknown kind', [{ kind: 'loggedOut' }]],
    ['a verdict with no outcome', [{ kind: 'verdict' }]],
    [
      'a signedOut that carries an outcome',
      [{ kind: 'signedOut', outcome: 'expired' }]
    ],
    ['an extra key', [{ kind: 'signedOut', token: 'x' }]],
    ['a second argument', [{ kind: 'signedOut' }, { kind: 'signedOut' }]]
  ])('a malformed frame is dropped: %s', (_name, args) => {
    const { deps, frame } = installLeaseDrop()
    const drop = jest.spyOn(deps.steamUser, 'dropLeases')
    frame(...args)
    expect(drop).not.toHaveBeenCalled()
  })
})

describe('steamCredentialsMissingChanged listener', () => {
  test('registers exactly one listener, on its channel', () => {
    const { listeners } = installFlag()
    expect([...listeners.keys()]).toEqual([FLAG_CHANNEL])
  })

  test('true sets the key in the Steam config store and false deletes it (never stores false)', () => {
    const { frame, flag } = installFlag()
    frame({ credentialsMissing: true })
    expect(flag()).toBe(true)
    frame({ credentialsMissing: false })
    expect(flag()).toBeUndefined()
    // A clear with nothing latched is not an error.
    frame({ credentialsMissing: false })
    expect(flag()).toBeUndefined()
  })

  test('the frame writes the flag only: no outcome, epoch or publish', () => {
    const { deps, frame } = installFlag()
    const record = jest.spyOn(deps.signIn.outcomes, 'record')
    const publish = jest.spyOn(deps.signIn.outcomes, 'publish')
    const before = deps.signIn.epochs.capture('steam')
    frame({ credentialsMissing: true })
    expect(record).not.toHaveBeenCalled()
    expect(publish).not.toHaveBeenCalled()
    expect(deps.signIn.epochs.isCurrent('steam', before)).toBe(true)
  })

  test.each([
    ['no frame', []],
    ['a non-object', [true]],
    ['no flag', [{}]],
    ['a string flag', [{ credentialsMissing: 'true' }]],
    ['a number flag', [{ credentialsMissing: 1 }]],
    ['an extra key', [{ credentialsMissing: true, token: 'x' }]],
    [
      'a second argument',
      [{ credentialsMissing: true }, { credentialsMissing: false }]
    ]
  ])('a malformed frame is dropped with one fixed line: %s', (_name, args) => {
    const { frame, flag } = installFlag()
    frame(...args)
    expect(flag()).toBeUndefined()
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(logWarning.mock.calls[0]?.[0]).toBe(FLAG_FRAME_DROPPED)
  })
})

describe('the listeners', () => {
  test('create no timer, handle or promise, and write no outcome or verdict (the sidecar exit contract; the shell owns them)', () => {
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'signInFrames.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setTimeout|setInterval|new Promise/)
    expect(source).not.toMatch(
      /noteSignInSucceeded|noteSignedOut|applySignInVerdict|signInProbe/
    )
  })
})
