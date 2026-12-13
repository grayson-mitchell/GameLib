/**
 * The GOG install and update transport shims (Phase 92.1, 92.1-03, D-12): `gogrust/flows.ts`. The shape of each shim and the phase that
 * deletes it (93) are pinned by `gogShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that the arguments pass
 * the same zod tuples the sidecar checks before the frame is written, and that a rejection is the caller's (no TypeScript fallback).
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_GOG_INSTALL,
  RUST_GOG_UPDATE
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import { gogInstall, gogUpdate } from '../flows'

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
    name: 'gogInstall',
    channel: RUST_GOG_INSTALL,
    call: (d) =>
      gogInstall(d, [
        { appName: '123', path: '/g', platformToInstall: 'windows' }
      ]),
    args: [{ appName: '123', path: '/g', platformToInstall: 'windows' }]
  },
  {
    name: 'gogUpdate',
    channel: RUST_GOG_UPDATE,
    call: (d) => gogUpdate(d, ['123', null]),
    args: ['123', null]
  }
]

describe('gog flows shims', () => {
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

  it('an update carries the redist dependencies it was given, unchanged', async () => {
    const deps = fakeTransport(null)
    const args: Parameters<typeof gogUpdate>[1] = [
      'gog-redist',
      { dependencies: ['vcredist'] }
    ]
    await gogUpdate(deps, args)
    expect(deps.calls).toEqual([[RUST_GOG_UPDATE, args]])
  })

  it('the schemas refuse the Epic-only keys and a stray key', () => {
    expect(() =>
      rustInvokeArgs[RUST_GOG_INSTALL].parse([
        { appName: '1', path: '/g', platformToInstall: 'windows', sdlList: [] }
      ])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_GOG_INSTALL].parse([
        {
          appName: '1',
          path: '/g',
          platformToInstall: 'windows',
          dependencies: ['x']
        }
      ])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_GOG_UPDATE].parse(['1', { password: 'x' }])
    ).toThrow()
  })

  it('the channel names are the wire names the crate answers', () => {
    expect(RUST_GOG_INSTALL).toBe('gog_install')
    expect(RUST_GOG_UPDATE).toBe('gog_update')
  })
})
