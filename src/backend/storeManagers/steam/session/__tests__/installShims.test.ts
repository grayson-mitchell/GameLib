/**
 * The steaminstall shims (Phase 90.1, 90.1-21, D-23): each sends exactly one call on its `RUST_STEAMINSTALL_*` channel
 * with the args its parameters build, and returns what Rust answered, unchanged. The schedule test proves the one-call
 * shape; this proves the call itself.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { steaminstallCancel, steaminstallInstall } from '../installShims'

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

describe('steaminstall shims', () => {
  it('steaminstallInstall sends the op args on steaminstall_install and returns the reply', async () => {
    const reply = { result: { status: 'done' } }
    const { rust, calls } = rustReturning(reply)
    const args = {
      appId: '100',
      os: 'macos' as const,
      targetSteamappsDirOverride: null,
      pollerSource: null,
      installArgs: { path: '/Steam', platformToInstall: 'Mac' }
    }
    await expect(steaminstallInstall(rust, args)).resolves.toBe(reply)
    expect(calls).toEqual([{ channel: 'steaminstall_install', args: [args] }])
  })

  it('steaminstallCancel sends the appId on steaminstall_cancel', async () => {
    const { rust, calls } = rustReturning(true)
    await expect(steaminstallCancel(rust, '100')).resolves.toBe(true)
    expect(calls).toEqual([
      { channel: 'steaminstall_cancel', args: [{ appId: '100' }] }
    ])
  })

  it('a rejection from Rust propagates unchanged', async () => {
    const err = new Error('steaminstall:not-ready')
    const rust = {
      requestRustInvoke: () => Promise.reject(err)
    } as unknown as RustInvokeDeps
    await expect(steaminstallCancel(rust, '100')).rejects.toBe(err)
  })
})
