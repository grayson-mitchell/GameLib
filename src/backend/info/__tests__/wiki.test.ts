import { clearWikiGameInfoCache } from '../wiki'
import { RUST_INFO_WIKI_CACHE_CLEAR } from 'common/types/sidecarTransport'
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

function fakeDeps(answer: unknown = null): {
  deps: RustInvokeDeps
  calls: unknown[][]
} {
  const calls: unknown[][] = []
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    calls.push([channel, args])
    return answer instanceof Error
      ? Promise.reject(answer)
      : Promise.resolve(answer)
  }) as unknown as RustInvokeDeps['requestRustInvoke']
  return { deps: { requestRustInvoke }, calls }
}

describe('clearWikiGameInfoCache shim', () => {
  it('makes one RUST_INFO_WIKI_CACHE_CLEAR call carrying the empty object, which the schema accepts', async () => {
    const { deps, calls } = fakeDeps(null)
    await expect(clearWikiGameInfoCache(deps)).resolves.toBeNull()
    expect(calls).toEqual([[RUST_INFO_WIKI_CACHE_CLEAR, [{}]]])
    expect(
      rustInvokeArgs[RUST_INFO_WIKI_CACHE_CLEAR].safeParse(calls[0]?.[1])
        .success
    ).toBe(true)
  })

  it('rejects with the failure text', async () => {
    await expect(
      clearWikiGameInfoCache(
        fakeDeps(new Error('info_wiki_cache_clear:store-write')).deps
      )
    ).rejects.toThrow('store-write')
  })
})
