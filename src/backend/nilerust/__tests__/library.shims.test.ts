/**
 * The Amazon library and game transport shims (Phase 92.3, 92.3-07): `nilerust/libraryShims.ts`. The shape of each shim and the phase that
 * deletes it are pinned by `nileShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that the arguments pass
 * the same zod tuples the sidecar checks before the frame is written, and that a rejection is the caller's (no TypeScript fallback).
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import { RUST_NILE_LIBRARY_SNAPSHOT } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import { nileLibrarySnapshot } from '../libraryShims'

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

/** Every shim: its channel, the arguments it is called with, and the frame args it must send. */
const REQUEST_CASES: Array<{
  name: string
  channel: string
  call: (deps: RustInvokeDeps) => Promise<unknown>
  args: unknown[]
}> = [
  {
    name: 'nileLibrarySnapshot',
    channel: RUST_NILE_LIBRARY_SNAPSHOT,
    call: (d) => nileLibrarySnapshot(d),
    args: []
  }
]

describe('nile libraryShims', () => {
  it.each(REQUEST_CASES)(
    '$name sends one $channel call carrying exactly its arguments and answers what Rust did',
    async ({ channel, call, args }) => {
      const reply = { marker: channel }
      const deps = fakeTransport(reply)
      expect(await call(deps)).toBe(reply)
      expect(deps.calls).toEqual([[channel, args]])
    }
  )

  it.each(REQUEST_CASES)(
    '$name sends arguments that pass the channel schema',
    async ({ channel, call }) => {
      const deps = fakeTransport(null)
      await call(deps)
      const schema = rustInvokeArgs[channel as keyof typeof rustInvokeArgs]
      for (const [, args] of deps.calls)
        expect(() => schema.parse(args)).not.toThrow()
    }
  )

  it.each(REQUEST_CASES)(
    '$name rejects with what the transport rejected with, with no TypeScript fallback',
    async ({ channel, call }) => {
      const deps = fakeTransport(new Error(`${channel}:not-ready`))
      await expect(call(deps)).rejects.toThrow(`${channel}:not-ready`)
    }
  )

  // 98.2-16 (2026-12-20): ten -> nine, the refresh shim is deleted. 98.2-20: nine -> eight, the move shim is deleted.
  // 98.2-22 (2026-12-20): eight -> seven, the update-list shim is deleted. 98.3-08: seven -> six, the repair shim is deleted.
  // 98.3-10: six -> four, the two stop shims are deleted. 98.4-08: four -> one, the router's three shims are deleted.
  it('every shim has its own channel: one wire name', () => {
    expect(new Set(REQUEST_CASES.map((c) => c.channel)).size).toBe(1)
  })

  it('the channel names are the wire names the crate answers', () => {
    expect(RUST_NILE_LIBRARY_SNAPSHOT).toBe('nile_library_snapshot')
  })
})
