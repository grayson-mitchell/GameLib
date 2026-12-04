/**
 * The seven steamsvc shims (Phase 90, 90-16, P-01): each sends exactly one call on its `RUST_STEAMSVC_*` channel with
 * the args its parameters build, and returns what Rust answered, unchanged. The schedule test proves the one-call
 * shape; this proves the call itself.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import {
  steamsvcEnsureClientReady,
  steamsvcNoteAuthTrigger,
  steamsvcNoteRefreshTrigger,
  steamsvcProbeCredential,
  steamsvcRefresh,
  steamsvcSessionAcquire,
  steamsvcSessionAcquireOpen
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

  it('steamsvcSessionAcquireOpen sends the reason on steamsvc_session_acquire_open', async () => {
    const reply = { ok: false }
    const { rust, calls } = rustReturning(reply)
    await expect(steamsvcSessionAcquireOpen(rust, 'prescreen')).resolves.toBe(
      reply
    )
    expect(calls).toEqual([
      {
        channel: 'steamsvc_session_acquire_open',
        args: [{ reason: 'prescreen' }]
      }
    ])
  })

  it('steamsvcProbeCredential sends no args on steamsvc_probe_credential', async () => {
    const { rust, calls } = rustReturning('healthy')
    await expect(steamsvcProbeCredential(rust)).resolves.toBe('healthy')
    expect(calls).toEqual([{ channel: 'steamsvc_probe_credential', args: [] }])
  })

  it('steamsvcEnsureClientReady sends the appId on steamsvc_ensure_client_ready', async () => {
    const reply = { status: 'ready', ready: true }
    const { rust, calls } = rustReturning(reply)
    await expect(steamsvcEnsureClientReady(rust, '480')).resolves.toBe(reply)
    expect(calls).toEqual([
      { channel: 'steamsvc_ensure_client_ready', args: ['480'] }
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

  it('steamsvcNoteRefreshTrigger passes the renderer values through and sends an undefined one as null', async () => {
    const { rust, calls } = rustReturning({})
    await steamsvcNoteRefreshTrigger(rust, 'steam', 'user')
    await steamsvcNoteRefreshTrigger(rust, undefined, undefined)
    await steamsvcNoteRefreshTrigger(rust)
    expect(calls).toEqual([
      {
        channel: 'steamsvc_note_refresh_trigger',
        args: [{ runner: 'steam', origin: 'user' }]
      },
      {
        channel: 'steamsvc_note_refresh_trigger',
        args: [{ runner: null, origin: null }]
      },
      {
        channel: 'steamsvc_note_refresh_trigger',
        args: [{ runner: null, origin: null }]
      }
    ])
  })

  it('steamsvcRefresh sends the roots and the in-flight set on steamsvc_refresh and returns the reply', async () => {
    const reply = { exec: { stdout: '', stderr: 'deferred' }, bridgeAppIds: [] }
    const { rust, calls } = rustReturning(reply)
    const call = { roots: { steamRoot: '/steam' }, inFlight: ['480'] }
    await expect(steamsvcRefresh(rust, call)).resolves.toBe(reply)
    expect(calls).toEqual([{ channel: 'steamsvc_refresh', args: [call] }])
  })

  it('a rejection from Rust propagates: a shim never falls back', async () => {
    const rust = {
      requestRustInvoke: () => Promise.reject(new Error('steamsvc:bad-args'))
    } as unknown as RustInvokeDeps
    await expect(steamsvcProbeCredential(rust)).rejects.toThrow(
      'steamsvc:bad-args'
    )
  })
})
