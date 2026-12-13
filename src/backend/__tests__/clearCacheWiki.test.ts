/**
 * 86-23 (D-05): `clearCache` empties the wiki cache through `clearWikiGameInfoCache`, one Rust call.
 * It starts the clear at once and answers a promise that settles when the Rust clears have settled
 * (91.2-33, WR-31); it never rejects, a rejection is logged. The sign-outs do not await it.
 */
import * as logger from 'backend/logger'
import { clearCache, startLegendaryCleanup } from 'backend/utils'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { ClearCacheDeps } from 'backend/utils'
import {
  RUST_GOG_CLEAR_CACHE,
  RUST_INFO_WIKI_CACHE_CLEAR,
  RUST_LEGENDARY_CLEANUP,
  RUST_LEGENDARY_CLEAR_CACHE
} from 'common/types/sidecarTransport'

function fakeStores(): ClearCacheDeps['stores'] {
  const family = (names: string[]) =>
    Object.fromEntries(names.map((n) => [n, { clear: jest.fn() }]))
  return {
    nile: family(['installStore', 'libraryStore'])
  } as unknown as ClearCacheDeps['stores']
}

function fakeDeps(
  request: (channel: string, args: unknown[]) => Promise<unknown>
) {
  const requestRustInvoke = jest.fn(request)
  const deps = {
    stores: fakeStores(),
    requestRustInvoke
  } as unknown as ClearCacheDeps
  return { deps, requestRustInvoke }
}

describe('clearCache and the wiki cache', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => jest.restoreAllMocks())

  it('starts one RUST_INFO_WIKI_CACHE_CLEAR call at once and answers a promise', async () => {
    const { deps, requestRustInvoke } = fakeDeps(() => Promise.resolve(null))
    const result = clearCache(deps)
    expect(requestRustInvoke).toHaveBeenCalledWith(RUST_INFO_WIKI_CACHE_CLEAR, [
      {}
    ])
    expect(
      requestRustInvoke.mock.calls.filter(
        ([channel]) => channel === RUST_INFO_WIKI_CACHE_CLEAR
      )
    ).toHaveLength(1)
    await expect(result).resolves.toBeUndefined()
  })

  it('settles only after the held Epic clear has settled, and resolves when it rejects (WR-31)', async () => {
    let release: () => void = () => undefined
    const { deps } = fakeDeps((channel) =>
      channel === RUST_LEGENDARY_CLEAR_CACHE
        ? new Promise<void>((_resolve, reject) => {
            release = () => reject(new Error('legendary_clear_cache:late'))
          })
        : Promise.resolve(null)
    )
    let settled = false
    const result = clearCache(deps).then(() => {
      settled = true
    })
    await new Promise((resolve) => setImmediate(resolve))
    expect(settled).toBe(false)
    release()
    await result
    expect(settled).toBe(true)
    expect(warn).toHaveBeenCalledTimes(1)
  })

  // 91.2-10 (gap 2): the Epic caches are Rust's. A whole clear sends the scope `all` once, and still empties the gog and nile
  // stores itself; a gog-only or nile-only clear sends none.
  it('sends RUST_LEGENDARY_CLEAR_CACHE [all] and RUST_GOG_CLEAR_CACHE once each for a whole clear and still clears the nile stores', () => {
    const { deps, requestRustInvoke } = fakeDeps(() => Promise.resolve(null))
    clearCache(deps, undefined)
    const epic = requestRustInvoke.mock.calls.filter(
      ([channel]) => channel === RUST_LEGENDARY_CLEAR_CACHE
    )
    expect(epic).toEqual([[RUST_LEGENDARY_CLEAR_CACHE, ['all']]])
    expect(
      requestRustInvoke.mock.calls.filter(
        ([channel]) => channel === RUST_GOG_CLEAR_CACHE
      )
    ).toEqual([[RUST_GOG_CLEAR_CACHE, [{ keepInstalled: false }]]])
    expect(requestRustInvoke).toHaveBeenCalledTimes(3)
    expect(deps.stores.nile.libraryStore.clear).toHaveBeenCalled()
  })

  it('sends RUST_LEGENDARY_CLEAR_CACHE for a legendary clear only, and none for gog or nile', () => {
    const { deps, requestRustInvoke } = fakeDeps(() => Promise.resolve(null))
    clearCache(deps, 'legendary')
    expect(requestRustInvoke).toHaveBeenCalledWith(RUST_LEGENDARY_CLEAR_CACHE, [
      'all'
    ])
    expect(requestRustInvoke).not.toHaveBeenCalledWith(
      RUST_GOG_CLEAR_CACHE,
      expect.anything()
    )
    requestRustInvoke.mockClear()
    clearCache(deps, 'nile')
    expect(requestRustInvoke).not.toHaveBeenCalledWith(
      RUST_LEGENDARY_CLEAR_CACHE,
      expect.anything()
    )
  })

  it('logs a rejected Epic clear as a warning and does not throw or leave a rejection unhandled', async () => {
    const { deps } = fakeDeps((channel) =>
      channel === RUST_LEGENDARY_CLEAR_CACHE
        ? Promise.reject(new Error('legendary_clear_cache:store-unavailable'))
        : Promise.resolve(null)
    )
    expect(() => clearCache(deps)).not.toThrow()
    await new Promise((resolve) => setImmediate(resolve))
    expect(warn).toHaveBeenCalledTimes(1)
    const [parts] = warn.mock.calls[0] as [unknown[]]
    expect(String(parts[1])).toContain('store-unavailable')
  })

  it('clears the wiki cache for a per-library clear as well, as the TS did', () => {
    const { deps, requestRustInvoke } = fakeDeps(() => Promise.resolve(null))
    clearCache(deps, 'gog')
    expect(requestRustInvoke).toHaveBeenCalledTimes(2)
    expect(requestRustInvoke).toHaveBeenCalledWith(RUST_INFO_WIKI_CACHE_CLEAR, [
      {}
    ])
    expect(requestRustInvoke).toHaveBeenCalledWith(RUST_GOG_CLEAR_CACHE, [
      { keepInstalled: false }
    ])
    expect(deps.stores.nile.libraryStore.clear).not.toHaveBeenCalled()
  })

  it('logs a rejected wiki clear as a warning and does not throw or leave a rejection unhandled', async () => {
    const { deps } = fakeDeps((channel) =>
      channel === RUST_INFO_WIKI_CACHE_CLEAR
        ? Promise.reject(new Error('info_wiki_cache_clear:store-write'))
        : Promise.resolve(null)
    )
    expect(() => clearCache(deps)).not.toThrow()
    await new Promise((resolve) => setImmediate(resolve))
    expect(warn).toHaveBeenCalledTimes(1)
    const [parts] = warn.mock.calls[0] as [unknown[]]
    expect(String(parts[1])).toContain('store-write')
    // The rest of the clear ran: the GOG clear was sent.
    expect(deps.requestRustInvoke).toHaveBeenCalledWith(RUST_GOG_CLEAR_CACHE, [
      { keepInstalled: false }
    ])
  })

  // WR-64: the transport is a required member. These are compile-time checks (codecheck compiles
  // test files): an `@ts-expect-error` that stops being an error fails the type check, so the
  // omission that stopped sign-outs emptying the wiki cache (86-23, fixed at one site in 86-27)
  // cannot come back without a compile error at the construction.
  it('requires requestRustInvoke on ClearCacheDeps', () => {
    type WithoutTransport<T> = Omit<T, 'requestRustInvoke'>
    // @ts-expect-error a ClearCacheDeps without the Rust transport is not assignable
    const clearDeps: ClearCacheDeps = {} as WithoutTransport<ClearCacheDeps>
    expect([clearDeps]).toHaveLength(1)
  })
})

// 91.2-10 (gap 2): `startLegendaryCleanup` is one RUST_LEGENDARY_CLEANUP [] call, not awaited, and a rejection is logged.
describe('startLegendaryCleanup', () => {
  afterEach(() => jest.restoreAllMocks())

  it('sends RUST_LEGENDARY_CLEANUP [] once and returns synchronously', () => {
    const requestRustInvoke = jest.fn(() => Promise.resolve(null))
    const result: unknown = startLegendaryCleanup({
      requestRustInvoke
    } as unknown as RustInvokeDeps)
    expect(result).toBeUndefined()
    expect(requestRustInvoke).toHaveBeenCalledTimes(1)
    expect(requestRustInvoke).toHaveBeenCalledWith(RUST_LEGENDARY_CLEANUP, [])
  })

  it('logs a rejected run as a warning and leaves no rejection unhandled', async () => {
    const warn = jest
      .spyOn(logger, 'logWarning')
      .mockImplementation(() => undefined)
    const requestRustInvoke = jest.fn(() =>
      Promise.reject(new Error('legendary_cleanup:idle-timeout'))
    )
    expect(() =>
      startLegendaryCleanup({
        requestRustInvoke
      } as unknown as RustInvokeDeps)
    ).not.toThrow()
    await new Promise((resolve) => setImmediate(resolve))
    expect(warn).toHaveBeenCalledTimes(1)
    const [parts] = warn.mock.calls[0] as [unknown[]]
    expect(String(parts[1])).toContain('idle-timeout')
  })
})
