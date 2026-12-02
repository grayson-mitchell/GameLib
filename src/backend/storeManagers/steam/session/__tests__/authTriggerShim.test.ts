/**
 * `createAuthTriggerShim` (Phase 90, 90-18, D-10): the auth-trigger slot is two calls over the `steamsvc_note_*` channels.
 * The gate, the origin allowlist, the runner gate and the one-shot grant are Rust's and are pinned there by
 * `golden/trigger`; what is asserted here is what the shim sends and how it fails: the trigger note is fire-and-forget
 * with a warning, the refresh note is awaited, and neither failure ever reaches the caller.
 */
import {
  RUST_STEAMSVC_NOTE_AUTH_TRIGGER,
  RUST_STEAMSVC_NOTE_REFRESH_TRIGGER
} from 'common/types/sidecarTransport'
import * as logger from 'backend/logger'
import { createAuthTriggerShim } from '../authTriggerShim'

type Call = { channel: string; args: unknown[] }

function recording(answer: (call: Call) => Promise<unknown>) {
  const calls: Call[] = []
  const rust = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      const call = { channel, args }
      calls.push(call)
      return answer(call)
    }
  } as never
  return { calls, shim: createAuthTriggerShim(rust) }
}

let logWarning: jest.SpyInstance
beforeEach(() => {
  logWarning = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('noteSteamAuthTrigger', () => {
  it.each([
    'startup',
    'user-refresh',
    'game-page',
    'user-install',
    'user-play',
    'login'
  ] as const)(
    'sends steamsvc_note_auth_trigger for %s and returns at once',
    (trigger) => {
      const { calls, shim } = recording(() => new Promise(() => undefined))
      expect(shim.noteSteamAuthTrigger(trigger)).toBeUndefined()
      expect(calls).toEqual([
        { channel: RUST_STEAMSVC_NOTE_AUTH_TRIGGER, args: [{ trigger }] }
      ])
    }
  )

  it('a rejected note warns with the trigger and the error class only, and never throws', async () => {
    const { shim } = recording(() =>
      Promise.reject(new TypeError('boom: secret'))
    )
    shim.noteSteamAuthTrigger('user-play')
    await new Promise((resolve) => setImmediate(resolve))
    expect(logWarning).toHaveBeenCalledTimes(1)
    const line = String(logWarning.mock.calls[0]?.[0])
    expect(line).toContain('user-play')
    expect(line).toContain('TypeError')
    expect(line).not.toContain('secret')
  })
})

describe('noteRefreshTrigger', () => {
  it('sends the raw runner and origin, and resolves only once Rust has answered', async () => {
    let answer: (value: unknown) => void = () => undefined
    const { calls, shim } = recording(
      () => new Promise((resolve) => (answer = resolve))
    )
    let settled = false
    const pending = shim
      .noteRefreshTrigger('steam', 'action-icons-refresh-button')
      .then(() => {
        settled = true
      })
    await new Promise((resolve) => setImmediate(resolve))
    expect(calls).toEqual([
      {
        channel: RUST_STEAMSVC_NOTE_REFRESH_TRIGGER,
        args: [{ runner: 'steam', origin: 'action-icons-refresh-button' }]
      }
    ])
    expect(settled).toBe(false)
    answer({})
    await pending
    expect(settled).toBe(true)
  })

  it.each([
    ['undefined runner and origin', undefined, undefined],
    ['null runner and origin', null, null],
    [
      'a named non-Steam runner (Rust arms nothing for it)',
      'gog',
      'login-success'
    ]
  ])('%s are sent as the wire carries them', async (_label, runner, origin) => {
    const { calls, shim } = recording(() => Promise.resolve({}))
    await shim.noteRefreshTrigger(runner, origin)
    expect(calls[0]?.args).toEqual([
      { runner: runner ?? null, origin: origin ?? null }
    ])
  })

  it('a rejected note warns and resolves: a failed arm defers the Steam Refresh and never fails the refresh of another store', async () => {
    const { shim } = recording(() => Promise.reject(new RangeError('too long')))
    await expect(
      shim.noteRefreshTrigger('steam', 'x'.repeat(100))
    ).resolves.toBeUndefined()
    expect(logWarning).toHaveBeenCalledTimes(1)
    const line = String(logWarning.mock.calls[0]?.[0])
    expect(line).toContain('RangeError')
    expect(line).not.toContain('xxxx')
  })
})
