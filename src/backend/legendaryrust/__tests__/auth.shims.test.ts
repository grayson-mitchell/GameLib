/**
 * The Epic sign-in transport shims (Phase 91.1, 91.1-12, D-10, D-11): `legendaryrust/auth.ts`. The shape of each shim and the phase
 * that deletes it are pinned by `legendaryShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that the
 * arguments pass the same zod tuple the sidecar checks before the frame is written, and that a rejection is the transport's own
 * (no TypeScript fallback, D-13): sign-out in particular never turns a failure into success.
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import { RUST_LEGENDARY_IS_LOGGED_IN } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import { legendaryIsLoggedIn } from '../auth'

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
