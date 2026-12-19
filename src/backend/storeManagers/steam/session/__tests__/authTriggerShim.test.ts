/**
 * `createAuthTriggerShim` (Phase 90, 90-18, D-10): the auth-trigger slot is one call over `steamsvc_note_auth_trigger`.
 * The label is Rust's and is pinned there by `golden/trigger`; what is asserted here is what the shim sends and how it
 * fails: the note is fire-and-forget with a warning, and its failure never reaches the caller. The refresh note is made
 * by the Rust refresh itself (98.2-16).
 */
import { RUST_STEAMSVC_NOTE_AUTH_TRIGGER } from 'common/types/sidecarTransport'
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
