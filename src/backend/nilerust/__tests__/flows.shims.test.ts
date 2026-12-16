/**
 * The Amazon install and update transport shims (Phase 92.3, 92.3-07, D-12): `nilerust/flows.ts`. The shape of each shim and the phase that
 * deletes it (93) are pinned by `nileShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that the arguments pass
 * the same zod tuples the sidecar checks before the frame is written, and that a rejection is the caller's (no TypeScript fallback).
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_NILE_INSTALL,
  RUST_NILE_UPDATE
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import { nileInstall, nileUpdate } from '../flows'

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
    name: 'nileInstall',
    channel: RUST_NILE_INSTALL,
    call: (d) =>
      nileInstall(d, [
        { appName: 'A', path: '/g', platformToInstall: 'windows' }
      ]),
    args: [{ appName: 'A', path: '/g', platformToInstall: 'windows' }]
  },
  {
    name: 'nileUpdate',
    channel: RUST_NILE_UPDATE,
    call: (d) => nileUpdate(d, ['A', null]),
    args: ['A', null]
  }
]

describe('nile flows shims', () => {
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

  it('an update carries the max workers it was given, or none, unchanged', async () => {
    const deps = fakeTransport(null)
    await nileUpdate(deps, ['A', 4])
    await nileUpdate(deps, ['B'])
    expect(deps.calls).toEqual([
      [RUST_NILE_UPDATE, ['A', 4]],
      [RUST_NILE_UPDATE, ['B']]
    ])
  })

  it('the schemas refuse a stray install key and a negative worker count', () => {
    expect(() =>
      rustInvokeArgs[RUST_NILE_INSTALL].parse([
        { appName: 'A', path: '/g', sdlList: [] }
      ])
    ).toThrow()
    expect(() => rustInvokeArgs[RUST_NILE_UPDATE].parse(['A', -1])).toThrow()
  })

  it('the channel names are the wire names the crate answers', () => {
    expect(RUST_NILE_INSTALL).toBe('nile_install')
    expect(RUST_NILE_UPDATE).toBe('nile_update')
  })
})
