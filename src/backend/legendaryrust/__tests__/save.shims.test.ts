/**
 * The Epic default save path transport shim (Phase 91.2, 91.2-09, research gap 1): `legendaryrust/saveShims.ts`. The shape of the
 * shim and the phase that deletes it are pinned by `legendaryShimSchedule.test.ts`; this file pins the channel and the arguments that
 * cross, that the arguments pass the same zod tuple the sidecar checks before the frame is written, and that `save_sync.ts`'s
 * legendary arm is exactly this one call.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import { RUST_LEGENDARY_DEFAULT_SAVE_PATH } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { getDefaultSavePath } from 'backend/save_sync'
import type { SaveSyncDeps } from 'backend/save_sync'

import { legendaryDefaultSavePath } from '../saveShims'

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

describe('legendaryDefaultSavePath', () => {
  it('sends one legendary_default_save_path call carrying { appName } and answers the string Rust computed', async () => {
    const deps = fakeTransport('/Users/<name>/Saves/Demo')
    expect(await legendaryDefaultSavePath(deps, 'Fortnite')).toBe(
      '/Users/<name>/Saves/Demo'
    )
    expect(deps.calls).toEqual([
      [RUST_LEGENDARY_DEFAULT_SAVE_PATH, [{ appName: 'Fortnite' }]]
    ])
    expect(RUST_LEGENDARY_DEFAULT_SAVE_PATH).toBe('legendary_default_save_path')
  })

  it('sends a request that passes the channel schema, and the schema refuses a stray key, a missing field and a bare string', async () => {
    const deps = fakeTransport('')
    await legendaryDefaultSavePath(deps, 'Fortnite')
    const schema = rustInvokeArgs[RUST_LEGENDARY_DEFAULT_SAVE_PATH]
    for (const [, args] of deps.calls)
      expect(() => schema.parse(args)).not.toThrow()
    expect(() => schema.parse([{ appName: 'x', extra: 1 }])).toThrow()
    expect(() => schema.parse([{}])).toThrow()
    expect(() => schema.parse(['x'])).toThrow()
    expect(() => schema.parse([])).toThrow()
  })

  it('rejects with what the transport rejected with, with no TypeScript fallback', async () => {
    const deps = fakeTransport(
      new Error('legendary_default_save_path:not-ready')
    )
    await expect(legendaryDefaultSavePath(deps, 'Fortnite')).rejects.toThrow(
      'legendary_default_save_path:not-ready'
    )
    expect(deps.calls).toHaveLength(1)
  })
})

describe('save_sync.ts legendary arm', () => {
  const depsFor = (transport: RustInvokeDeps): SaveSyncDeps =>
    ({
      requestRustInvoke: transport.requestRustInvoke,
      // Any other dependency being touched would throw: the arm is the one call.
      managers: new Proxy(
        {},
        {
          get() {
            throw new Error('the legendary arm touched the managers')
          }
        }
      )
    }) as unknown as SaveSyncDeps

  it('answers what the shim answers and calls nothing else', async () => {
    const transport = fakeTransport('/Volumes/Saves/Demo')
    expect(
      await getDefaultSavePath(depsFor(transport), 'Fortnite', 'legendary', [])
    ).toBe('/Volumes/Saves/Demo')
    expect(transport.calls).toEqual([
      [RUST_LEGENDARY_DEFAULT_SAVE_PATH, [{ appName: 'Fortnite' }]]
    ])
  })

  it('rejects a reply that is not a string instead of passing it on', async () => {
    const transport = fakeTransport({ path: 'x' })
    await expect(
      getDefaultSavePath(depsFor(transport), 'Fortnite', 'legendary', [])
    ).rejects.toThrow('legendary_default_save_path:bad-reply')
  })

  it('imports nothing from storeManagers/legendary and runs no legendary command of its own', () => {
    const source = readFileSync(
      join(__dirname, '..', '..', 'save_sync.ts'),
      'utf8'
    )
    expect(source).not.toContain('storeManagers/legendary')
    expect(source).not.toContain("library['legendary']")
    expect(source).not.toContain('installed.json')
  })
})
