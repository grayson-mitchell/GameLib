/**
 * The sidecar's seam to Rust's Humble sign-in owner (Phase 94, 94-29, D-24): the signed-in view, the seed, the probe resolver
 * and the recompute shim. Since 92.3-14 the shell's sign-in owner consumes the `humbleSignInChanged` frame (no TypeScript
 * listener or schema remains), so the frame's tests moved to the shell (`signin_dispatch.rs`).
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
import {
  humbleSignInView,
  probeHumbleSignIn,
  seedHumbleSignInView
} from '../humbleSignIn'
import { recomputeHumbleOwnership } from '../humbleOwnership'

jest.mock('backend/logger', () => ({
  ...jest.requireActual('backend/logger'),
  logWarning: jest.fn()
}))

const warnMock = logWarning as unknown as jest.Mock

beforeEach(() => {
  humbleSignInView.reset()
  warnMock.mockClear()
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('the humbleSignInChanged frame', () => {
  test('no TypeScript listener is registered for it: the shell consumes it (92.3-14)', () => {
    const sources = ['humbleSignIn.ts', '../sidecar/handlers.ts'].map((file) =>
      stripSourceComments(readFileSync(join(__dirname, '..', file), 'utf8'))
    )
    for (const source of sources) {
      expect(source).not.toMatch(/humbleSignInChanged|registerHumbleSignInView/)
    }
  })

  test('the view stays what the seed said: nothing else moves it', () => {
    expect(humbleSignInView.isLoggedIn()).toBe(false)
    humbleSignInView.apply(true)
    expect(humbleSignInView.isLoggedIn()).toBe(true)
    humbleSignInView.reset()
    expect(humbleSignInView.isLoggedIn()).toBe(false)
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
