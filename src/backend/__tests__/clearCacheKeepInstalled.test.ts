/**
 * debug/signed-out-installed-games-hidden: a sign-out empties the GOG and Amazon library caches but writes the
 * INSTALLED games' entries back, so the library keeps listing what needs no account. Everything else the sign-out clears
 * stays cleared, and a plain `clearCache` (Clear Cache in Settings, the version change) keeps nothing.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { ClearCacheDeps } from 'backend/utils'
import { clearCache } from 'backend/utils'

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

interface GogEntry {
  app_name: string
}
interface NileEntry {
  app_name: string
  is_installed: boolean
}

function setup(options: {
  gogLibrary: GogEntry[]
  gogInstalled: Array<{ appName: string }>
  nileLibrary: NileEntry[]
}) {
  const gogLibraryStore = fakeCache<GogEntry>('games', options.gogLibrary)
  const nileLibraryStore = fakeCache<NileEntry>('library', options.nileLibrary)
  const gog = {
    apiInfoCache: { clear: jest.fn() },
    libraryStore: gogLibraryStore,
    installInfoStore: { clear: jest.fn() },
    achievementStore: { clear: jest.fn() },
    installedGamesStore: {
      get: jest.fn((_key: string, fallback: unknown[]) =>
        options.gogInstalled.length ? options.gogInstalled : fallback
      )
    }
  }
  const nile = {
    installStore: { clear: jest.fn() },
    libraryStore: nileLibraryStore
  }
  const requestRustInvoke = jest.fn(() => Promise.resolve(null))
  const deps = {
    stores: { gog, nile },
    requestRustInvoke
  } as unknown as ClearCacheDeps & RustInvokeDeps
  return { deps, gog, nile, gogLibraryStore, nileLibraryStore }
}

const names = (games: Array<{ app_name: string }> | undefined) =>
  (games ?? []).map((game) => game.app_name)

describe('clearCache({ keepInstalled: true }) -- the sign-out', () => {
  const library = {
    gogLibrary: [
      { app_name: 'g-owned' },
      { app_name: 'g-installed' },
      { app_name: 'g-owned-2' },
      { app_name: 'g-installed-2' }
    ],
    gogInstalled: [{ appName: 'g-installed' }, { appName: 'g-installed-2' }],
    nileLibrary: [
      { app_name: 'a-owned', is_installed: false },
      { app_name: 'a-installed', is_installed: true },
      { app_name: 'a-owned-2', is_installed: false }
    ]
  }

  it('GOG: clears the library cache first (so a refresh that began earlier sees the clear), then writes back only the installed entries', () => {
    const { deps, gogLibraryStore } = setup(library)
    void clearCache(deps, 'gog', { keepInstalled: true })

    expect(gogLibraryStore.calls).toEqual(['clear', 'set'])
    expect(gogLibraryStore.clearGeneration).toBe(1)
    expect(names(gogLibraryStore.data.get('games'))).toEqual([
      'g-installed',
      'g-installed-2'
    ])
  })

  it('GOG: the other GOG caches are still emptied, nothing of them is kept', () => {
    const { deps, gog } = setup(library)
    void clearCache(deps, 'gog', { keepInstalled: true })

    expect(gog.apiInfoCache.clear).toHaveBeenCalledTimes(1)
    expect(gog.installInfoStore.clear).toHaveBeenCalledTimes(1)
    expect(gog.achievementStore.clear).toHaveBeenCalledTimes(1)
  })

  it('GOG: with no installed game the cache ends empty (no empty array is written back)', () => {
    const { deps, gogLibraryStore } = setup({ ...library, gogInstalled: [] })
    void clearCache(deps, 'gog', { keepInstalled: true })

    expect(gogLibraryStore.calls).toEqual(['clear'])
    expect(gogLibraryStore.data.get('games')).toBeUndefined()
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
      ...library,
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
})

describe('clearCache without keepInstalled -- Clear Cache and the version change -- keeps nothing', () => {
  it('empties the GOG and Amazon library caches completely, as before', () => {
    const { deps, gogLibraryStore, nileLibraryStore } = setup({
      gogLibrary: [{ app_name: 'g-installed' }],
      gogInstalled: [{ appName: 'g-installed' }],
      nileLibrary: [{ app_name: 'a-installed', is_installed: true }]
    })
    void clearCache(deps)

    expect(gogLibraryStore.calls).toEqual(['clear'])
    expect(nileLibraryStore.calls).toEqual(['clear'])
    expect(gogLibraryStore.data.size).toBe(0)
    expect(nileLibraryStore.data.size).toBe(0)
  })
})
