/**
 * The sidecar's seam to Rust's Humble sign-in owner (Phase 94, 94-29, D-24): the signed-in view and its frame, the
 * seed, the probe resolver and the recompute shim.
 *
 * The frame vectors are the ones Rust's `frame_args` produces (`gamelib-humble`, `user::sign_in`): `{ isLoggedIn,
 * note }` with the note `signedIn`, `signedOut` or null. They pin the view to Rust.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import {
  RUST_HUMBLE_IS_LOGGED_IN,
  RUST_HUMBLE_RECOMPUTE_OWNERSHIP,
  RUST_HUMBLE_SIGN_IN_PROBE
} from 'common/types/sidecarTransport'
import { logWarning } from 'backend/logger'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import {
  humbleSignInView,
  probeHumbleSignIn,
  registerHumbleSignInView,
  seedHumbleSignInView
} from '../humbleSignIn'
import { recomputeHumbleOwnership } from '../humbleOwnership'

jest.mock('backend/logger', () => ({
  ...jest.requireActual('backend/logger'),
  logWarning: jest.fn()
}))

type Listener = (event: unknown, ...args: unknown[]) => void

const CHANNEL = 'humbleSignInChanged'
const warnMock = logWarning as unknown as jest.Mock

function install() {
  const listeners = new Map<string, Listener>()
  const deps = createTestManagerDeps()
  registerHumbleSignInView(
    {
      on: (channel, listener) => {
        listeners.set(channel, listener)
      }
    },
    deps.signIn.outcomes
  )
  const frame = (...args: unknown[]): void => {
    listeners.get(CHANNEL)?.({}, ...args)
  }
  return { listeners, deps, frame }
}

beforeEach(() => {
  humbleSignInView.reset()
  warnMock.mockClear()
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('the humbleSignInChanged frame', () => {
  test('registers exactly one listener, on its channel', () => {
    const { listeners } = install()
    expect([...listeners.keys()]).toEqual([CHANNEL])
  })

  test('a signedIn note sets the view, notes the sign-in once, moves the epoch and records healthy', () => {
    const { deps, frame } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const before = deps.signIn.epochs.capture('humble')
    frame({ isLoggedIn: true, note: 'signedIn' })
    expect(humbleSignInView.isLoggedIn()).toBe(true)
    expect(note).toHaveBeenCalledTimes(1)
    expect(note).toHaveBeenCalledWith('humble')
    expect(deps.signIn.epochs.isCurrent('humble', before)).toBe(false)
    expect(deps.signIn.outcomes.get().humble).toBe('healthy')
  })

  test('a signedOut note clears the view, notes the sign-out once and drops the outcome', () => {
    const { deps, frame } = install()
    frame({ isLoggedIn: true, note: 'signedIn' })
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const before = deps.signIn.epochs.capture('humble')
    frame({ isLoggedIn: false, note: 'signedOut' })
    expect(humbleSignInView.isLoggedIn()).toBe(false)
    expect(note).toHaveBeenCalledTimes(1)
    expect(note).toHaveBeenCalledWith('humble')
    expect(deps.signIn.epochs.isCurrent('humble', before)).toBe(false)
    expect(deps.signIn.outcomes.get().humble).toBeUndefined()
  })

  test('a null note moves the view and applies nothing else', () => {
    const { deps, frame } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const out = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const before = deps.signIn.epochs.capture('humble')
    frame({ isLoggedIn: true, note: null })
    expect(humbleSignInView.isLoggedIn()).toBe(true)
    expect(note).not.toHaveBeenCalled()
    expect(out).not.toHaveBeenCalled()
    expect(deps.signIn.epochs.isCurrent('humble', before)).toBe(true)
  })

  test.each([
    ['no frame', []],
    ['a non-object', ['signedIn']],
    ['an unknown note', [{ isLoggedIn: true, note: 'verdict' }]],
    ['a missing flag', [{ note: 'signedIn' }]],
    ['a string flag', [{ isLoggedIn: 'true', note: 'signedIn' }]],
    ['an extra key', [{ isLoggedIn: true, note: 'signedIn', cookie: 'x' }]],
    [
      'a second argument',
      [
        { isLoggedIn: true, note: 'signedIn' },
        { isLoggedIn: false, note: 'signedOut' }
      ]
    ]
  ])('a malformed frame is dropped: %s', (_name, args) => {
    const { deps, frame } = install()
    const note = jest.spyOn(deps.signIn.outcomes, 'noteSignInSucceeded')
    const out = jest.spyOn(deps.signIn.outcomes, 'noteSignedOut')
    const before = deps.signIn.epochs.capture('humble')
    frame(...args)
    expect(humbleSignInView.isLoggedIn()).toBe(false)
    expect(note).not.toHaveBeenCalled()
    expect(out).not.toHaveBeenCalled()
    expect(deps.signIn.epochs.isCurrent('humble', before)).toBe(true)
  })
})

describe('the seed', () => {
  test('makes one humble_is_logged_in call and holds what Rust answered', async () => {
    const request = jest.fn().mockResolvedValue(true)
    await humbleSignInView.seed(request)
    expect(request).toHaveBeenCalledTimes(1)
    expect(request).toHaveBeenCalledWith(RUST_HUMBLE_IS_LOGGED_IN, [])
    expect(humbleSignInView.isLoggedIn()).toBe(true)
    expect(warnMock).not.toHaveBeenCalled()
  })

  test('a false answer leaves the view false without a warning', async () => {
    await humbleSignInView.seed(jest.fn().mockResolvedValue(false))
    expect(humbleSignInView.isLoggedIn()).toBe(false)
    expect(warnMock).not.toHaveBeenCalled()
  })

  test('a rejection leaves the view false with exactly one warning that names no value', async () => {
    await humbleSignInView.seed(
      jest.fn().mockRejectedValue(new Error('SECRET-ERROR-TEXT'))
    )
    expect(humbleSignInView.isLoggedIn()).toBe(false)
    expect(warnMock).toHaveBeenCalledTimes(1)
    expect(JSON.stringify(warnMock.mock.calls)).not.toContain('SECRET')
  })

  test('a non-boolean answer is a failed read: false with one warning', async () => {
    await humbleSignInView.seed(jest.fn().mockResolvedValue('yes'))
    expect(humbleSignInView.isLoggedIn()).toBe(false)
    expect(warnMock).toHaveBeenCalledTimes(1)
  })

  test("the shim is the one call and returns Rust's raw answer", async () => {
    const request = jest.fn().mockResolvedValue(true)
    await expect(seedHumbleSignInView(request)).resolves.toBe(true)
    expect(request).toHaveBeenCalledTimes(1)
  })
})

describe('the probe resolver', () => {
  test('makes one humble_sign_in_probe call carrying only the trigger and returns the raw answer', async () => {
    const answer = { outcome: 'healthy', applied: true }
    const requestRustInvoke = jest.fn().mockResolvedValue(answer)
    await expect(
      probeHumbleSignIn({ requestRustInvoke }, 'boot-probe')
    ).resolves.toBe(answer)
    expect(requestRustInvoke).toHaveBeenCalledTimes(1)
    expect(requestRustInvoke).toHaveBeenCalledWith(RUST_HUMBLE_SIGN_IN_PROBE, [
      { trigger: 'boot-probe' }
    ])
  })

  test("a rejection is the caller's: the resolver does not swallow it", async () => {
    const requestRustInvoke = jest.fn().mockRejectedValue(new Error('boom'))
    await expect(
      probeHumbleSignIn({ requestRustInvoke }, 'humble-health-check')
    ).rejects.toThrow('boom')
  })
})

describe('the ownership shim', () => {
  test('makes one humble_recompute_ownership call with no argument', async () => {
    const requestRustInvoke = jest.fn().mockResolvedValue(null)
    await recomputeHumbleOwnership({ requestRustInvoke })
    expect(requestRustInvoke).toHaveBeenCalledTimes(1)
    expect(requestRustInvoke).toHaveBeenCalledWith(
      RUST_HUMBLE_RECOMPUTE_OWNERSHIP,
      []
    )
  })

  test("a failure rejects, for the caller's own try/catch", async () => {
    const requestRustInvoke = jest.fn().mockRejectedValue(new Error('nope'))
    await expect(
      recomputeHumbleOwnership({ requestRustInvoke })
    ).rejects.toThrow('nope')
  })
})

describe('the sidecar exit contract', () => {
  test.each(['humbleSignIn.ts', 'humbleOwnership.ts'])(
    '%s creates no timer, interval, watcher or promise of its own',
    (file) => {
      const source = stripSourceComments(
        readFileSync(join(__dirname, '..', file), 'utf8')
      )
      expect(source).not.toMatch(
        /setTimeout|setInterval|setImmediate|new Promise|\.watch\(|spawn\(/
      )
    }
  )
})
