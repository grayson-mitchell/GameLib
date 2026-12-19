/**
 * The three steamsvc shims (Phase 90, 90-16, P-01; seven until 90.2-26 deleted the uncalled `steamsvcEnsureClientReady`, six until
 * 92.3-20 deleted `steamsvcProbeCredential` with its channel, five until 98.2-16 deleted the refresh pair):
 * each sends exactly one call on its `RUST_STEAMSVC_*` channel with the args its parameters build, and returns what Rust
 * answered, unchanged. The schedule test proves the one-call shape; this proves the call itself.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import {
  steamsvcNoteAuthTrigger,
  steamsvcSessionAcquire
} from '../steamsvcShims'

function rustReturning(reply: unknown) {
  const calls: Array<{ channel: string; args: unknown[] }> = []
  const rust = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      calls.push({ channel, args })
      return Promise.resolve(reply)
    }
  } as unknown as RustInvokeDeps
  return { rust, calls }
}

describe('steamsvc shims', () => {
  it('steamsvcSessionAcquire sends the opts on steamsvc_session_acquire and returns the reply', async () => {
    const reply = { ok: true, leaseId: 1, steamId: '1', licenses: null }
    const { rust, calls } = rustReturning(reply)
    await expect(
      steamsvcSessionAcquire(rust, { reason: 'user-install', appName: 'a' })
    ).resolves.toBe(reply)
    expect(calls).toEqual([
      {
        channel: 'steamsvc_session_acquire',
        args: [{ reason: 'user-install', appName: 'a' }]
      }
    ])
  })

  it('steamsvcNoteAuthTrigger sends the trigger on steamsvc_note_auth_trigger', async () => {
    const { rust, calls } = rustReturning({})
    await expect(steamsvcNoteAuthTrigger(rust, 'user-play')).resolves.toEqual(
      {}
    )
    expect(calls).toEqual([
      {
        channel: 'steamsvc_note_auth_trigger',
        args: [{ trigger: 'user-play' }]
      }
    ])
  })

  it('a rejection from Rust propagates: a shim never falls back', async () => {
    const rust = {
      requestRustInvoke: () => Promise.reject(new Error('steamsvc:bad-args'))
    } as unknown as RustInvokeDeps
    await expect(steamsvcNoteAuthTrigger(rust, 'startup')).rejects.toThrow(
      'steamsvc:bad-args'
    )
  })
})
