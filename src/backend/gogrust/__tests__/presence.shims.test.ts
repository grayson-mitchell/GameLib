/**
 * The GOG presence, achievements and playtime transport shims (Phase 92.1, 92.1-03, D-12): `gogrust/presenceShims.ts`. The shape of each
 * shim and the phase that deletes it are pinned by `gogShimSchedule.test.ts`; this file pins the channel and the arguments that cross, that
 * the arguments pass the same zod tuples the sidecar checks before the frame is written, and that a rejection is the caller's (no
 * TypeScript fallback).
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import {
  RUST_GOG_ACHIEVEMENTS,
  RUST_GOG_PLAYTIME_GET,
  RUST_GOG_PRESENCE_SETTING_CHANGED
} from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

import {
  gogAchievements,
  gogPlaytimeGet,
  gogPresenceSettingChanged
} from '../presenceShims'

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
    name: 'gogPresenceSettingChanged',
    channel: RUST_GOG_PRESENCE_SETTING_CHANGED,
    call: (d) => gogPresenceSettingChanged(d, [true]),
    args: [true]
  },
  {
    name: 'gogAchievements',
    channel: RUST_GOG_ACHIEVEMENTS,
    call: (d) => gogAchievements(d, ['123', null]),
    args: ['123', null]
  },
  {
    name: 'gogPlaytimeGet',
    channel: RUST_GOG_PLAYTIME_GET,
    call: (d) => gogPlaytimeGet(d, ['123']),
    args: ['123']
  }
]

describe('gog presence shims', () => {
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

  it('the achievements language reaches the channel unchanged', async () => {
    const deps = fakeTransport([])
    await gogAchievements(deps, ['123', 'de-DE'])
    expect(deps.calls).toEqual([[RUST_GOG_ACHIEVEMENTS, ['123', 'de-DE']]])
  })

  it('the setting schema refuses a non-boolean', () => {
    expect(() =>
      rustInvokeArgs[RUST_GOG_PRESENCE_SETTING_CHANGED].parse(['yes'])
    ).toThrow()
  })

  it('the channel names are the wire names the crate answers', () => {
    expect(RUST_GOG_PRESENCE_SETTING_CHANGED).toBe(
      'gog_presence_setting_changed'
    )
    expect(RUST_GOG_ACHIEVEMENTS).toBe('gog_achievements')
    expect(RUST_GOG_PLAYTIME_GET).toBe('gog_playtime_get')
  })
})
