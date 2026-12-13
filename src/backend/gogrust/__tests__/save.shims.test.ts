/**
 * The GOG cloud-save transport shims (Phase 92.1, 92.1-03, 92-22): `gogrust/saveShims.ts`. The shape of each shim and the phase that
 * deletes it (92.2) are pinned by `gogShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that the arguments
 * pass the same zod tuples the sidecar checks before the frame is written, and that a rejection is the caller's (no TypeScript fallback).
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_GOG_DEFAULT_SAVE_PATHS,
  RUST_GOG_SYNC_SAVES
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import { gogDefaultSavePaths, gogSyncSaves } from '../saveShims'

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
    name: 'gogDefaultSavePaths',
    channel: RUST_GOG_DEFAULT_SAVE_PATHS,
    call: (d) =>
      gogDefaultSavePaths(d, [
        {
          appName: '123',
          alreadyDefined: [{ name: 'Saves', location: '/s' }],
          documents: null
        }
      ]),
    args: [
      {
        appName: '123',
        alreadyDefined: [{ name: 'Saves', location: '/s' }],
        documents: null
      }
    ]
  },
  {
    name: 'gogSyncSaves',
    channel: RUST_GOG_SYNC_SAVES,
    call: (d) =>
      gogSyncSaves(d, [
        { appName: '123', arg: '--skip-upload', locations: null }
      ]),
    args: [{ appName: '123', arg: '--skip-upload', locations: null }]
  }
]

describe('gog save shims', () => {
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

  it('the sync schema refuses a direction word the crate would refuse, and a stray key', () => {
    expect(() =>
      rustInvokeArgs[RUST_GOG_SYNC_SAVES].parse([
        { appName: '1', arg: '--rm-rf' }
      ])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_GOG_SYNC_SAVES].parse([
        { appName: '1', arg: '--skip-upload', path: '/s' }
      ])
    ).toThrow()
    expect(() =>
      rustInvokeArgs[RUST_GOG_DEFAULT_SAVE_PATHS].parse([
        { appName: '1', extra: 1 }
      ])
    ).toThrow()
  })

  it('the channel names are the wire names the crate answers', () => {
    expect(RUST_GOG_DEFAULT_SAVE_PATHS).toBe('gog_default_save_paths')
    expect(RUST_GOG_SYNC_SAVES).toBe('gog_sync_saves')
  })
})
