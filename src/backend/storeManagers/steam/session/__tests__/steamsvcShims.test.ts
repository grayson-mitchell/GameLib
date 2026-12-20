/**
 * The steamsvc shim (Phase 90, 90-16, P-01; seven until 90.2-26 deleted the uncalled `steamsvcEnsureClientReady`, six until
 * 92.3-20 deleted `steamsvcProbeCredential` with its channel, five until 98.2-16 deleted the refresh pair, and one since 98.3-14
 * deleted `steamsvcSessionAcquire` with the lease side of the session shim):
 * each sends exactly one call on its `RUST_STEAMSVC_*` channel with the args its parameters build, and returns what Rust
 * answered, unchanged. The schedule test proves the one-call shape; this proves the call itself.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { steamsvcNoteAuthTrigger } from '../steamsvcShims'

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
