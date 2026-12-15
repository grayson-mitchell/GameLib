/**
 * debug/signed-out-installed-games-hidden: a sign-out empties the GOG and Amazon library caches but keeps the INSTALLED
 * games' entries, so the library keeps listing what needs no account. Everything else the sign-out clears stays cleared,
 * and a plain `clearCache` (Clear Cache in Settings, the version change) keeps nothing.
 *
 * The GOG half is Rust's since 92.1-14 (`gogClearCache`, the crate's `clear_cache`, which owns the write-back and has its own
 * test, 92.1-02): here it is asserted as the argument Rust receives and as ordering (the clear's promise settles after the
 * shim does, so a refresh sent after it cannot be erased by it, WR-31). The Amazon half is still TypeScript.
 */
import * as logger from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { ClearCacheDeps } from 'backend/utils'
import { clearCache } from 'backend/utils'
import { RUST_GOG_CLEAR_CACHE } from 'common/types/sidecarTransport'

/** A cache store with the calls the sign-out makes: it records every call in order and holds the value like a real one. */
function fakeCache<T>(key: string, initial: T[]) {
  const calls: string[] = []
  const data = new Map<string, T[]>(initial.length ? [[key, initial]] : [])
  let clears = 0
  return {
    calls,
    data,
    get: jest.fn((k: string, fallback: T[]) => data.get(k) ?? fallback),
    set: jest.fn((k: string, value: T[]) => {
      calls.push('set')
      data.set(k, value)
    }),
    clear: jest.fn(() => {
      calls.push('clear')
      clears += 1
      data.clear()
    }),
    get clearGeneration() {
      return clears
    }
  }
}

interface NileEntry {
  app_name: string
  is_installed: boolean
}

function setup(options: { nileLibrary: NileEntry[] }) {
  const nileLibraryStore = fakeCache<NileEntry>('library', options.nileLibrary)
  const nile = {
    installStore: { clear: jest.fn() },
    libraryStore: nileLibraryStore
  }
  const requestRustInvoke = jest.fn((_channel: string, _args: unknown[]) =>
    Promise.resolve<unknown>(null)
  )
  const deps = {
    stores: { nile },
    requestRustInvoke
  } as unknown as ClearCacheDeps & RustInvokeDeps
  return { deps, nile, nileLibraryStore, requestRustInvoke }
}

const names = (games: Array<{ app_name: string }> | undefined) =>
  (games ?? []).map((game) => game.app_name)

const gogClears = (requestRustInvoke: jest.Mock) =>
  requestRustInvoke.mock.calls.filter(
    ([channel]) => channel === RUST_GOG_CLEAR_CACHE
  )

describe('clearCache({ keepInstalled: true }) -- the sign-out', () => {
  const library = {
    nileLibrary: [
      { app_name: 'a-owned', is_installed: false },
      { app_name: 'a-installed', is_installed: true },
      { app_name: 'a-owned-2', is_installed: false }
    ]
  }

  it('GOG: sends gogClearCache with keepInstalled true, once', () => {
    const { deps, requestRustInvoke } = setup(library)
    void clearCache(deps, 'gog', { keepInstalled: true })

    expect(gogClears(requestRustInvoke)).toEqual([
      [RUST_GOG_CLEAR_CACHE, [{ keepInstalled: true }]]
    ])
  })

  it('GOG: a clear-and-refresh sends the refresh only after the Rust clear settled (WR-31)', async () => {
    const { deps, requestRustInvoke } = setup(library)
    let settleGogClear: (value: unknown) => void = () => undefined
    requestRustInvoke.mockImplementation((channel: string) =>
      channel === RUST_GOG_CLEAR_CACHE
        ? new Promise<unknown>((resolve) => {
            settleGogClear = resolve
          })
        : Promise.resolve(null)
    )
    const events: string[] = []

    const cleared = clearCache(deps, undefined).then(() => {
      events.push('refreshLibrary')
    })
    await new Promise((resolve) => setImmediate(resolve))
    expect(events).toEqual([])

    settleGogClear(null)
    await cleared
    expect(events).toEqual(['refreshLibrary'])
  })

  it('GOG: a rejected Rust clear logs one warning and does not reject', async () => {
    const warn = jest
      .spyOn(logger, 'logWarning')
      .mockImplementation(() => undefined)
    const { deps, requestRustInvoke } = setup(library)
    requestRustInvoke.mockImplementation((channel: string) =>
      channel === RUST_GOG_CLEAR_CACHE
        ? Promise.reject(new Error('gog_clear_cache:failed'))
        : Promise.resolve(null)
    )

    await expect(clearCache(deps, 'gog')).resolves.toBeUndefined()

    expect(warn).toHaveBeenCalledTimes(1)
    warn.mockRestore()
  })

  it('Amazon: clears the library cache, then writes back only the entries marked installed', () => {
    const { deps, nile, nileLibraryStore } = setup(library)
    void clearCache(deps, 'nile', { keepInstalled: true })

    expect(nileLibraryStore.calls).toEqual(['clear', 'set'])
    expect(names(nileLibraryStore.data.get('library'))).toEqual(['a-installed'])
    expect(nile.installStore.clear).toHaveBeenCalledTimes(1)
  })

  it('Amazon: with nothing installed the cache ends empty', () => {
    const { deps, nileLibraryStore } = setup({
      nileLibrary: [{ app_name: 'a-owned', is_installed: false }]
    })
    void clearCache(deps, 'nile', { keepInstalled: true })

    expect(nileLibraryStore.calls).toEqual(['clear'])
  })

  it('scopes to the store asked for: a GOG sign-out leaves the Amazon cache alone', () => {
    const { deps, nileLibraryStore } = setup(library)
    void clearCache(deps, 'gog', { keepInstalled: true })

    expect(nileLibraryStore.calls).toEqual([])
    expect(names(nileLibraryStore.data.get('library'))).toHaveLength(3)
  })

  it('scopes to the store asked for: an Amazon sign-out sends no GOG clear', () => {
    const { deps, requestRustInvoke } = setup(library)
    void clearCache(deps, 'nile', { keepInstalled: true })

    expect(gogClears(requestRustInvoke)).toEqual([])
  })
})

describe('clearCache without keepInstalled -- Clear Cache and the version change -- keeps nothing', () => {
  it('sends gogClearCache with keepInstalled false and empties the Amazon library cache completely', () => {
    const { deps, nileLibraryStore, requestRustInvoke } = setup({
      nileLibrary: [{ app_name: 'a-installed', is_installed: true }]
    })
    void clearCache(deps)

    expect(gogClears(requestRustInvoke)).toEqual([
      [RUST_GOG_CLEAR_CACHE, [{ keepInstalled: false }]]
    ])
    expect(nileLibraryStore.calls).toEqual(['clear'])
    expect(nileLibraryStore.data.size).toBe(0)
  })
})
