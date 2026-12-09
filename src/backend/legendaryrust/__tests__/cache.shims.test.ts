/**
 * The Epic cache transport shims (Phase 91.2, 91.2-10, research gap 2): `legendaryrust/cacheShims.ts`. The shape of the shims and the
 * phase that deletes them are pinned by `legendaryShimSchedule.test.ts`; this file pins the channels and the arguments that cross,
 * and that the arguments pass the same zod tuples the sidecar checks before the frame is written.
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_LEGENDARY_CLEANUP,
  RUST_LEGENDARY_CLEAR_CACHE
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import { legendaryCleanup, legendaryClearCache } from '../cacheShims'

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

describe('legendaryClearCache', () => {
  it('sends one legendary_clear_cache call carrying the scope', async () => {
    const deps = fakeTransport(null)
    await legendaryClearCache(deps, 'all')
    await legendaryClearCache(deps, 'gameinfo')
    expect(deps.calls).toEqual([
      [RUST_LEGENDARY_CLEAR_CACHE, ['all']],
      [RUST_LEGENDARY_CLEAR_CACHE, ['gameinfo']]
    ])
    expect(RUST_LEGENDARY_CLEAR_CACHE).toBe('legendary_clear_cache')
  })

  it('sends requests that pass the channel schema, which refuses any other scope, an object, no scope and a second argument', async () => {
    const deps = fakeTransport(null)
    await legendaryClearCache(deps, 'all')
    await legendaryClearCache(deps, 'gameinfo')
    const schema = rustInvokeArgs[RUST_LEGENDARY_CLEAR_CACHE]
    for (const [, args] of deps.calls)
      expect(() => schema.parse(args)).not.toThrow()
    expect(() => schema.parse(['everything'])).toThrow()
    expect(() => schema.parse(['ALL'])).toThrow()
    expect(() => schema.parse([{ scope: 'all' }])).toThrow()
    expect(() => schema.parse([])).toThrow()
    expect(() => schema.parse(['all', 'all'])).toThrow()
  })

  it('rejects with what the transport rejected with, with no TypeScript fallback', async () => {
    const deps = fakeTransport(new Error('legendary_clear_cache:not-ready'))
    await expect(legendaryClearCache(deps, 'all')).rejects.toThrow(
      'legendary_clear_cache:not-ready'
    )
    expect(deps.calls).toHaveLength(1)
  })
})

describe('legendaryCleanup', () => {
  it('sends one legendary_cleanup call with no arguments', async () => {
    const deps = fakeTransport(null)
    await legendaryCleanup(deps)
    expect(deps.calls).toEqual([[RUST_LEGENDARY_CLEANUP, []]])
    expect(RUST_LEGENDARY_CLEANUP).toBe('legendary_cleanup')
  })

  it('sends a request that passes the channel schema, which refuses any argument', async () => {
    const deps = fakeTransport(null)
    await legendaryCleanup(deps)
    const schema = rustInvokeArgs[RUST_LEGENDARY_CLEANUP]
    for (const [, args] of deps.calls)
      expect(() => schema.parse(args)).not.toThrow()
    expect(() => schema.parse([{}])).toThrow()
    expect(() => schema.parse(['x'])).toThrow()
  })

  it('rejects with the runner text the transport rejected with, with no TypeScript fallback', async () => {
    const deps = fakeTransport(new Error('legendary_cleanup:idle-timeout'))
    await expect(legendaryCleanup(deps)).rejects.toThrow(
      'legendary_cleanup:idle-timeout'
    )
    expect(deps.calls).toHaveLength(1)
  })
})
