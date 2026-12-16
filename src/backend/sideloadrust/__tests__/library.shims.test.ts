/**
 * The sideload game transport shims (Phase 92.3, 92.3-06): `sideloadrust/libraryShims.ts`. The shape of each shim and the phase that
 * deletes it are pinned by `sideloadShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that the arguments
 * pass the same zod tuples the sidecar checks before the frame is written, and that a rejection is the caller's (no TypeScript
 * fallback).
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_SIDELOAD_STOP,
  RUST_SIDELOAD_UNINSTALL
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import { sideloadStop, sideloadUninstall } from '../libraryShims'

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
    name: 'sideloadStop',
    channel: RUST_SIDELOAD_STOP,
    call: (d) => sideloadStop(d, 'a'),
    args: ['a']
  },
  {
    name: 'sideloadUninstall',
    channel: RUST_SIDELOAD_UNINSTALL,
    call: (d) =>
      sideloadUninstall(d, [
        {
          appName: 'a',
          deleteFiles: true,
          knownInstalls: [{ key: 'gog:1', path: '/g/one' }],
          protectedRoots: ['/r'],
          knownTitles: { 'gog:1': 'One' }
        }
      ]),
    args: [
      {
        appName: 'a',
        deleteFiles: true,
        knownInstalls: [{ key: 'gog:1', path: '/g/one' }],
        protectedRoots: ['/r'],
        knownTitles: { 'gog:1': 'One' }
      }
    ]
  }
]

describe('sideload libraryShims', () => {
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

  it('the stop schema refuses a missing, extra or mistyped argument', () => {
    const schema = rustInvokeArgs[RUST_SIDELOAD_STOP]
    expect(() => schema.parse([])).toThrow()
    expect(() => schema.parse(['a', 'b'])).toThrow()
    expect(() => schema.parse([1])).toThrow()
  })

  it('a census that could not be read crosses as null or left out, and a stray removal key or a path to remove is refused', () => {
    const schema = rustInvokeArgs[RUST_SIDELOAD_UNINSTALL]
    expect(() =>
      schema.parse([{ appName: 'a', knownInstalls: null }])
    ).not.toThrow()
    expect(() => schema.parse([{ appName: 'a' }])).not.toThrow()
    expect(() => schema.parse([{ appName: 'a', extra: 1 }])).toThrow()
    expect(() => schema.parse([{ appName: 'a', path: '/x' }])).toThrow()
    expect(() => schema.parse([{ deleteFiles: true }])).toThrow()
    expect(() => schema.parse([])).toThrow()
  })

  it('the channel names are the wire names the crate answers', () => {
    expect(RUST_SIDELOAD_STOP).toBe('sideload_stop')
    expect(RUST_SIDELOAD_UNINSTALL).toBe('sideload_uninstall')
  })
})
