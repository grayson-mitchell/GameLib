/**
 * The Epic sign-in transport shims (Phase 91.1, 91.1-12, D-10, D-11): `legendaryrust/auth.ts`. The shape of each shim and the phase
 * that deletes it are pinned by `legendaryShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that the
 * arguments pass the same zod tuple the sidecar checks before the frame is written, and that a rejection is the transport's own
 * (no TypeScript fallback, D-13): sign-out in particular never turns a failure into success.
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_LEGENDARY_IS_LOGGED_IN,
  RUST_LEGENDARY_LOGIN,
  RUST_LEGENDARY_LOGOUT,
  RUST_LEGENDARY_PROBE
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import {
  legendaryIsLoggedIn,
  legendaryLogin,
  legendaryLogout,
  legendaryProbe
} from '../auth'

function fakeTransport(answer: unknown): RustInvokeDeps & {
  calls: Array<[string, unknown[]]>
} {
  const calls: Array<[string, unknown[]]> = []
  return {
    calls,
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push([channel, args])
      return answer instanceof Error
        ? Promise.reject(answer)
        : Promise.resolve(answer)
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
}

describe('legendaryLogin', () => {
  it('sends one legendary_login call carrying the code alone and answers what Rust did', async () => {
    const reply = { status: 'done', data: null }
    const deps = fakeTransport(reply)
    expect(await legendaryLogin(deps, 'an-exchange-code')).toBe(reply)
    expect(deps.calls).toEqual([[RUST_LEGENDARY_LOGIN, ['an-exchange-code']]])
    expect(RUST_LEGENDARY_LOGIN).toBe('legendary_login')
  })

  it('sends args that pass the channel schema, and the schema refuses a non-string, an object and an extra argument', async () => {
    const deps = fakeTransport({ status: 'failed', data: null })
    await legendaryLogin(deps, 'a-code')
    const schema = rustInvokeArgs[RUST_LEGENDARY_LOGIN]
    for (const [, args] of deps.calls)
      expect(() => schema.parse(args)).not.toThrow()
    expect(() => schema.parse([4])).toThrow()
    expect(() => schema.parse([{ code: 'a-code', osUser: 'x' }])).toThrow()
    expect(() => schema.parse(['a-code', 'b'])).toThrow()
    expect(() => schema.parse([])).toThrow()
  })

  it('rejects with what the transport rejected with, with no TypeScript fallback', async () => {
    const deps = fakeTransport(new Error('legendary_login:not-ready'))
    await expect(legendaryLogin(deps, 'a-code')).rejects.toThrow(
      'legendary_login:not-ready'
    )
    expect(deps.calls).toHaveLength(1)
  })
})

describe('legendaryLogout', () => {
  it('sends one legendary_logout call with no arguments and answers what Rust did', async () => {
    const deps = fakeTransport(null)
    expect(await legendaryLogout(deps)).toBeNull()
    expect(deps.calls).toEqual([[RUST_LEGENDARY_LOGOUT, []]])
    expect(RUST_LEGENDARY_LOGOUT).toBe('legendary_logout')
    const schema = rustInvokeArgs[RUST_LEGENDARY_LOGOUT]
    for (const [, args] of deps.calls)
      expect(() => schema.parse(args)).not.toThrow()
    expect(() => schema.parse(['x'])).toThrow()
  })

  it('rejects with the failure Rust reported: a sign-out that left credentials never resolves', async () => {
    const deps = fakeTransport(new Error('legendary_logout:credentials-remain'))
    await expect(legendaryLogout(deps)).rejects.toThrow(
      'legendary_logout:credentials-remain'
    )
    expect(deps.calls).toHaveLength(1)
  })
})

describe('legendaryProbe', () => {
  it('sends one legendary_probe call with no arguments and answers the verdict as Rust did', async () => {
    const deps = fakeTransport('expired')
    expect(await legendaryProbe(deps)).toBe('expired')
    expect(deps.calls).toEqual([[RUST_LEGENDARY_PROBE, []]])
    expect(RUST_LEGENDARY_PROBE).toBe('legendary_probe')
    const schema = rustInvokeArgs[RUST_LEGENDARY_PROBE]
    for (const [, args] of deps.calls)
      expect(() => schema.parse(args)).not.toThrow()
    expect(() => schema.parse(['x'])).toThrow()
  })

  it('rejects with what the transport rejected with', async () => {
    const deps = fakeTransport(new Error('legendary_probe:not-ready'))
    await expect(legendaryProbe(deps)).rejects.toThrow(
      'legendary_probe:not-ready'
    )
  })
})

describe('legendaryIsLoggedIn', () => {
  it('sends one legendary_is_logged_in call with no arguments and answers the boolean as Rust did', async () => {
    const deps = fakeTransport(true)
    expect(await legendaryIsLoggedIn(deps)).toBe(true)
    expect(deps.calls).toEqual([[RUST_LEGENDARY_IS_LOGGED_IN, []]])
    expect(RUST_LEGENDARY_IS_LOGGED_IN).toBe('legendary_is_logged_in')
    const schema = rustInvokeArgs[RUST_LEGENDARY_IS_LOGGED_IN]
    for (const [, args] of deps.calls)
      expect(() => schema.parse(args)).not.toThrow()
    expect(() => schema.parse([true])).toThrow()
  })

  it('rejects with what the transport rejected with', async () => {
    const deps = fakeTransport(new Error('legendary_is_logged_in:not-ready'))
    await expect(legendaryIsLoggedIn(deps)).rejects.toThrow(
      'legendary_is_logged_in:not-ready'
    )
  })
})
