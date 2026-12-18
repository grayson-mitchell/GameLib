/**
 * Headless bridge contract test (Phase 27 Plan 03 -- Task 3, mirrors spike 012's
 * bridge-shim-demo). Stubs @tauri-apps/api's `invoke`/`listen` with an in-memory mock
 * sidecar, assembles the three re-pointed `ipc.ts` factories + `tauriTransport.ts`'s
 * synchronous store-snapshot bridge exactly as GameLib's real preload does, and proves
 * the invoke/send/on + synchronous-store contract holds with ZERO electron symbols
 * touched on the Tauri path.
 *
 * TOKEN-WIPE SAFETY (Phase 29 Plan 05): this whole suite constructs NO real store and
 * imports NO real file-system-backed persistence layer -- `tauriTransport.ts` is a pure
 * in-memory bridge over the mocked `@tauri-apps/api`, and every test below stays within
 * that in-memory surface. IF a future edit to this file ever introduces a real store
 * construction (e.g. pulling in the sidecar's actual file store implementation instead of
 * mocking `@tauri-apps/api`), the three-way `os`+`electron`+persistence-layer isolation
 * mock used by `skeletonFlows.test.ts` becomes MANDATORY (29-VALIDATION.md § MANDATORY
 * TEST-ISOLATION RULE; commit 92c29a5e fixed a real dev machine's Steam token getting
 * wiped by a suite that skipped this). This property is enforced mechanically by this
 * file's own acceptance criteria (no reference to the real persistence package's name
 * appears anywhere below).
 */

// Phase 35 Plan 18 (T-27-07): this suite used to count `require('electron')` calls via a
// throw-on-require jest.mock('electron', ...) factory (mockElectronRequireCount), asserted
// to stay at 0 by a 'touches zero electron symbols' test (now removed, along with the
// counter and this mock). Plan 18 retired the 'electron' devDependency outright, so the
// guard -- and the counter it fed -- is now structural: 'electron' cannot resolve on ANY
// path, in ANY suite, because it no longer exists in node_modules at all. See
// meta/__tests__/electronAbsence.test.ts for the project-wide mechanized version of this
// same guarantee.

jest.mock('@tauri-apps/api/core', () => ({
  invoke: jest.fn()
}))

jest.mock('@tauri-apps/api/event', () => ({
  listen: jest.fn()
}))

import { invoke as coreInvoke } from '@tauri-apps/api/core'
import { listen as eventListen } from '@tauri-apps/api/event'
import { makeHandlerInvoker, frontendListenerSlot } from '../ipc'
import {
  snapshotGet,
  snapshotHas,
  snapshotSet,
  snapshotSetChecked,
  snapshotDelete,
  hydrateStoreSnapshot,
  registerStore,
  send,
  ensureStoreHydrated,
  onStoreChanged
} from '../tauriTransport'
import { defined } from './defined'
import {
  STORE_FETCH_CHANNEL,
  STORE_CHANGED_CHANNEL,
  STORE_LAZY_MISS_MARKER,
  STORE_SET_CHECKED_CHANNEL
} from 'common/types/sidecarTransport'

const mockedInvoke = coreInvoke as jest.MockedFunction<typeof coreInvoke>
const mockedListen = eventListen as jest.MockedFunction<typeof eventListen>

/**
 * R-01 (REQ-34.3-13, opened 2026-08-23 by commit `d15f4bb1e`, closed here by plan 34.6-16).
 *
 * `send()` used to be `void tauriInvoke(...)`, for which an `undefined` mock return was
 * harmless. It is now `tauriInvoke(...).catch(...)` -- the REQ-34.3-11 item-1 live-gate fix
 * that stopped every send-channel rejection being silently discarded. Under
 * `resetMocks: true`, plus the explicit `mockedInvoke.mockReset()` in `change events`'
 * `beforeAll` below, the mock returns `undefined` rather than a Promise, so `.catch` throws
 * synchronously and eight tests across `change events`, `CR-03` and `WR-03` fail with
 * `TypeError: Cannot read properties of undefined (reading 'catch')`.
 *
 * This is a TEST-HARNESS defect, not a production one: the real `@tauri-apps/api` `invoke()`
 * always returns a Promise. The fix is to give the mock the resolved default the real thing
 * has. **Do NOT "harden" `send()` against a non-Promise return to paper over this** -- that
 * would weaken production code to satisfy a mock, and would re-open the exact silent-rejection
 * hole `d15f4bb1e` closed.
 *
 * A file-level `beforeEach` runs before any describe-level one, so the describes that install
 * their own implementation (the first one) still override this freely; the describes that
 * install none (`CR-03`, `WR-03`) inherit a Promise-returning mock instead of `undefined`.
 * `beforeAll` hooks run earlier still, which is why `change events` needs its own explicit
 * restore at its `mockReset()` site.
 */
beforeEach(() => {
  mockedInvoke.mockResolvedValue(undefined as never)
})

describe('Tauri renderer bridge contract (spike 012 parity)', () => {
  // tauriTransport's own Tauri-context detection (Phase 27 Plan 05) keyed off
  // `globalThis.__TAURI_INTERNALS__` (the runtime's ground-truth injection), not a mockable
  // core flag. Simulate a real Tauri webview so ipc.ts's factories take the Tauri path
  // instead of falling through to their guarded Electron branch (require('electron'),
  // mocked to throw above).
  beforeAll(() => {
    ;(globalThis as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {}
  })

  afterAll(() => {
    delete (globalThis as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
  })

  beforeEach(() => {
    // jest.config.js sets `resetMocks: true`, which wipes each jest.fn()'s
    // implementation (not just its call history) before every test.
    mockedInvoke.mockReset()
    mockedListen.mockReset()
  })

  it('round-trips an invoke call through makeHandlerInvoker via a mock sidecar (req/resp shape preserved)', async () => {
    mockedInvoke.mockImplementation((async (cmd: string, payload?: unknown) => {
      if (cmd === 'sidecar_invoke') {
        const { channel, args } = payload as { channel: string; args: unknown[] }
        return { echoedChannel: channel, echoedArgs: args }
      }
      throw new Error(`unmocked command: ${cmd}`)
    }) as typeof mockedInvoke)

    const invoker = makeHandlerInvoker('getHeroicVersion')
    const result = await invoker()

    expect(result).toEqual({ echoedChannel: 'getHeroicVersion', echoedArgs: [] })
    expect(mockedInvoke).toHaveBeenCalledWith('sidecar_invoke', {
      channel: 'getHeroicVersion',
      args: []
    })
  })

  it('delivers a pushed frontend message to a frontendListenerSlot subscription, and the returned unsubscribe fn stops delivery', async () => {
    const mockUnlisten = jest.fn()
    let registeredHandler: ((event: { payload: { channel: string; args: unknown[] } }) => void) | undefined

    mockedListen.mockImplementation((async (_event: unknown, handler: unknown) => {
      registeredHandler = handler as typeof registeredHandler
      return mockUnlisten
    }) as unknown as typeof mockedListen)

    const received: unknown[][] = []
    const slot = frontendListenerSlot('maximized')
    const unsubscribe = slot(((..._args: unknown[]) => {
      received.push(_args)
    }) as never)

    // Flush the microtask the mocked async `listen()` registration resolves on, so
    // tauriTransport's `listen()` has attached its filter callback + captured `unlisten`.
    await Promise.resolve()
    await Promise.resolve()

    expect(registeredHandler).toBeDefined()
    registeredHandler!({ payload: { channel: 'maximized', args: [] } })
    // A push for a DIFFERENT channel must not be delivered to this listener.
    registeredHandler!({ payload: { channel: 'unmaximized', args: [] } })
    expect(received).toEqual([[]])

    unsubscribe()
    expect(mockUnlisten).toHaveBeenCalledTimes(1)
  })

  it('snapshotGet returns synchronously from a hydrated snapshot; a denied secret key returns undefined', async () => {
    mockedInvoke.mockImplementation((async (cmd: string) => {
      if (cmd === 'sidecar_store_snapshot') {
        return {
          configStore: { language: 'en' },
          steamConfigStore: { refreshToken: 'super-secret-token' },
          // 85-16: the Rust snapshot's revs ride beside the stores and are not a store.
          '@rev': { configStore: 2, steamConfigStore: 0 }
        }
      }
      throw new Error(`unmocked command: ${cmd}`)
    }) as typeof mockedInvoke)

    await hydrateStoreSnapshot()

    const language = snapshotGet('configStore', 'language')
    expect(language).toBe('en')
    // Synchronous -- not a Promise.
    expect(language).not.toBeInstanceOf(Promise)

    const deniedToken = snapshotGet('steamConfigStore', 'refreshToken')
    expect(deniedToken).toBeUndefined()
  })
})

describe('lazy hydrate', () => {
  // Use store names never hydrated by the describe block above (which hydrates
  // `configStore`/`steamConfigStore` eagerly) -- module-level snapshot/hydrated state in
  // `tauriTransport.ts` persists for the lifetime of this file's test run, so a fresh,
  // never-hydrated store name per test keeps these assertions independent of run order.

  afterEach(() => {
    jest.restoreAllMocks()
  })

  it('a synchronous read of an un-hydrated store returns the caller default, warns exactly once with the STORE_LAZY_MISS_MARKER, and does not throw', () => {
    mockedInvoke.mockResolvedValue({})
    const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
    // Every lazy store has its own case in this file, so this miss reads `nileConfigStore`: allow-listed
    // and never hydrated here (the boot snapshot above carries only configStore and steamConfigStore).

    let result: unknown
    expect(() => {
      result = snapshotGet('nileConfigStore', 'expired', 'FALLBACK')
    }).not.toThrow()

    expect(result).toBe('FALLBACK')
    expect(warnSpy).toHaveBeenCalledTimes(1)
    const [message] = warnSpy.mock.calls[0] as [string]
    expect(message.split(' ')[0]).toBe(STORE_LAZY_MISS_MARKER)
  })

  it('a miss fires a SIDECAR_INVOKE through the mocked invoke with channel STORE_FETCH_CHANNEL and the store name as args', () => {
    mockedInvoke.mockResolvedValue({})
    jest.spyOn(console, 'warn').mockImplementation(() => {})

    // A different, still-un-hydrated store from the test above -- the previous test's
    // fetch of `nileConfigStore` resolves asynchronously and marks it hydrated, which would
    // make a second miss on that same store name silently skip the fetch (correctly, per
    // D-03/D-04) and falsify this assertion.
    snapshotGet('gogSyncStore', 'lazyMissB', 'FALLBACK')

    expect(mockedInvoke).toHaveBeenCalledWith('sidecar_invoke', {
      channel: STORE_FETCH_CHANNEL,
      args: ['gogSyncStore']
    })
  })

  it('a completed fetch self-heals the next read, with no second warning', async () => {
    mockedInvoke.mockImplementation((async (cmd: string, payload?: unknown) => {
      if (cmd === 'sidecar_invoke') {
        const { channel } = payload as { channel: string; args: unknown[] }
        if (channel === STORE_FETCH_CHANNEL) {
          // 85-16: the shell answers `{ values, rev? }`.
          return { values: { someKey: 'real' }, rev: 4 }
        }
      }
      throw new Error(`unmocked command: ${cmd}`)
    }) as typeof mockedInvoke)
    const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})

    const first = snapshotGet('wikigameinfo', 'someKey', 'FALLBACK')
    expect(first).toBe('FALLBACK')
    expect(warnSpy).toHaveBeenCalledTimes(1)

    // Let the fired-and-forgotten hydrateStore() resolve.
    await Promise.resolve()
    await Promise.resolve()
    await Promise.resolve()

    const second = snapshotGet('wikigameinfo', 'someKey', 'FALLBACK')
    expect(second).toBe('real')
    // No second warning -- the store is now marked hydrated.
    expect(warnSpy).toHaveBeenCalledTimes(1)
    // The reply's `rev` rides beside the values and never becomes a field of a '*' store.
    expect(snapshotGet('wikigameinfo', 'rev', 'NONE')).toBe('NONE')
    expect(snapshotGet('wikigameinfo', 'values', 'NONE')).toBe('NONE')
  })

  it('a rejecting fetch is swallowed -- no unhandled rejection, and the read still returns the default', async () => {
    mockedInvoke.mockImplementation((async () => {
      throw new Error('sidecar unreachable')
    }) as unknown as typeof mockedInvoke)
    jest.spyOn(console, 'warn').mockImplementation(() => {})
    const errorSpy = jest.spyOn(console, 'error').mockImplementation(() => {})

    const result = snapshotGet('gogPrivateBranches', 'anything', 'FALLBACK')
    expect(result).toBe('FALLBACK')

    // Let the caught-and-logged rejection settle before the test ends.
    await Promise.resolve()
    await Promise.resolve()
    await Promise.resolve()

    expect(errorSpy).toHaveBeenCalled()
  })
})

// Review 261027-jjz WR-01/WR-04: the Library's Last-played sort reads `timestampStore`
// only after this resolves `true`; on `false` it retries instead of reading a cold store
// (which would warn once per key and return `undefined` for every game).
describe('ensureStoreHydrated', () => {
  afterEach(() => {
    jest.restoreAllMocks()
  })

  function fetchCalls(store: string): number {
    return mockedInvoke.mock.calls.filter((call) => {
      const p = call[1] as { channel?: string; args?: unknown[] } | undefined
      return p?.channel === STORE_FETCH_CHANNEL && p.args?.[0] === store
    }).length
  }

  it('resolves true after a successful fetch, and true again without re-fetching once hydrated', async () => {
    mockedInvoke.mockResolvedValue({ values: { game: { lastPlayed: '2026-01-01T00:00:00.000Z' } } } as never)

    await expect(ensureStoreHydrated('steamBottleConfigStore')).resolves.toBe(true)
    expect(fetchCalls('steamBottleConfigStore')).toBe(1)

    await expect(ensureStoreHydrated('steamBottleConfigStore')).resolves.toBe(true)
    expect(fetchCalls('steamBottleConfigStore')).toBe(1)
  })

  it('de-dupes with a fetch already in flight: one fetch, both callers resolve true', async () => {
    let resolveFetch: ((value: unknown) => void) | undefined
    mockedInvoke.mockImplementation((() => new Promise((r) => (resolveFetch = r))) as never)

    const first = ensureStoreHydrated('fontsStore')
    const second = ensureStoreHydrated('fontsStore')
    resolveFetch?.({})

    await expect(Promise.all([first, second])).resolves.toEqual([true, true])
    expect(fetchCalls('fontsStore')).toBe(1)
  })

  it('resolves false (never rejects) when the fetch fails, and a later call retries the fetch', async () => {
    const errorSpy = jest.spyOn(console, 'error').mockImplementation(() => {})
    mockedInvoke.mockRejectedValueOnce(new Error('sidecar unreachable'))

    await expect(ensureStoreHydrated('downloadManager')).resolves.toBe(false)
    expect(errorSpy).toHaveBeenCalled()

    mockedInvoke.mockResolvedValueOnce({} as never)
    await expect(ensureStoreHydrated('downloadManager')).resolves.toBe(true)
    expect(fetchCalls('downloadManager')).toBe(2)
  })
})

describe('change events', () => {
  let storeChangedHandler: ((event: { payload: { channel: string; args: unknown[] } }) => void) | undefined

  beforeAll(() => {
    // The previous describe block's last test may have left `mockedInvoke` rejecting
    // (its "rejecting fetch" case) -- `resetMocks: true` only rewinds mocks immediately
    // before each `it`, not before a sibling describe's `beforeAll`. `registerStore()`
    // below calls `send()`, which fires-and-forgets a `tauriInvoke()` call; a leftover
    // rejecting implementation there would surface as an unhandled promise rejection.
    mockedInvoke.mockReset()
    // R-01: `beforeAll` runs before the file-level `beforeEach` above, and `registerStore()`
    // at the end of this hook reaches `send()` -- which now `.catch`es its invoke. Restore the
    // Promise-returning default the real `invoke()` always has, or that call throws
    // synchronously here, before any test has run.
    mockedInvoke.mockResolvedValue(undefined as never)

    mockedListen.mockImplementation((async (_event: unknown, handler: unknown) => {
      storeChangedHandler = handler as typeof storeChangedHandler
      return jest.fn()
    }) as unknown as typeof mockedListen)

    // First-ever registerStore() call in this suite attaches the lazy
    // STORE_CHANGED_CHANNEL subscription (D-06) -- mirrors how the real app triggers it,
    // via storeNew's Tauri branch at boot. Uses a real allow-listed configStore field
    // name (`theme`) purely as the registration target; the store itself is what gets
    // subscribed, not this particular field.
    registerStore('configStore')
  })

  beforeEach(async () => {
    // Flush the microtask the mocked async `listen()` registration resolves on.
    await Promise.resolve()
    await Promise.resolve()
  })

  it('a storeChanged set patches the snapshot in place', () => {
    expect(storeChangedHandler).toBeDefined()
    storeChangedHandler!({
      payload: {
        channel: STORE_CHANGED_CHANNEL,
        args: [{ store: 'configStore', key: 'theme', value: 'dark' }]
      }
    })
    expect(snapshotGet('configStore', 'theme')).toBe('dark')
  })

  // 87-62 (F4): the frame the shell pushes after a Rust wine-manager install or remove. The shell
  // test `a_wine_manager_install_and_remove_push_the_new_list_before_the_list_re_reads_it` fixes the
  // ORDER (this frame before `wineVersionsUpdated`); this fixes what the preload does with it: it
  // patches the snapshot, a newer rev replaces an older one, and a subscriber of the store hears the
  // change after the patch, so a re-read inside it sees the new list.
  it('a wine-manager list push patches the snapshot before its subscribers re-read it', () => {
    const listOf = (isInstalled: boolean): unknown[] => [{ version: 'GE-Proton9-27', isInstalled }]
    const heard: unknown[] = []
    const stop = onStoreChanged('wineDownloaderInfoStore', () => {
      heard.push(snapshotGet('wineDownloaderInfoStore', 'wine-releases'))
    })
    const frame = (rev: number, isInstalled: boolean) =>
      storeChangedHandler!({
        payload: {
          channel: STORE_CHANGED_CHANNEL,
          args: [{ store: 'wineDownloaderInfoStore', key: 'wine-releases', value: listOf(isInstalled), rev }]
        }
      })

    frame(2, true)
    expect(heard).toEqual([listOf(true)])
    expect(snapshotGet('wineDownloaderInfoStore', 'wine-releases')).toEqual(listOf(true))

    frame(3, false)
    expect(heard).toEqual([listOf(true), listOf(false)])
    expect(snapshotGet('wineDownloaderInfoStore', 'wine-releases')).toEqual(listOf(false))
    stop()
  })

  it('a storeChanged delete removes the key', () => {
    storeChangedHandler!({
      payload: {
        channel: STORE_CHANGED_CHANNEL,
        args: [{ store: 'configStore', key: 'language', value: 'en' }]
      }
    })
    expect(snapshotHas('configStore', 'language')).toBe(true)

    storeChangedHandler!({
      payload: {
        channel: STORE_CHANGED_CHANNEL,
        args: [{ store: 'configStore', key: 'language', deleted: true }]
      }
    })
    expect(snapshotHas('configStore', 'language')).toBe(false)
  })

  it('a payload on an unrelated channel does not mutate the snapshot', () => {
    storeChangedHandler!({
      payload: {
        channel: 'someOtherChannel',
        args: [{ store: 'configStore', key: 'zoomPercent', value: 'unexpected' }]
      }
    })
    expect(snapshotHas('configStore', 'zoomPercent')).toBe(false)
  })

  it('an `invalidated` push re-fetches the store instead of patching a key', async () => {
    // Regression pin for .planning/debug/gog-login-ui-never-updates.md.
    //
    // `hydrated` used to be append-only, so once a store was hydrated the renderer could
    // never pick up a sidecar-side bulk change (`store.clear()`, `CacheStore.commit()`).
    // A per-key patch cannot express those either: it has no way to state the REMOVALS,
    // so stale keys survived for the life of the window. The `invalidated` branch drops
    // the store from `hydrated` and re-fetches, and `hydrateStore` REPLACES (WR-07).
    //
    // Set up a stale key that the authoritative re-fetch does NOT contain: if the branch
    // merely patched, `staleKey` would survive.
    storeChangedHandler!({
      payload: {
        channel: STORE_CHANGED_CHANNEL,
        args: [{ store: 'configStore', key: 'theme', value: 'stale-value' }]
      }
    })
    expect(snapshotGet('configStore', 'theme')).toBe('stale-value')

    mockedInvoke.mockResolvedValueOnce({ values: { theme: 'authoritative-value' } })

    storeChangedHandler!({
      payload: {
        channel: STORE_CHANGED_CHANNEL,
        args: [{ store: 'configStore', key: '', invalidated: true }]
      }
    })

    // The re-fetch is fired with `void` from a synchronous handler — let it settle.
    await Promise.resolve()
    await Promise.resolve()
    await Promise.resolve()

    expect(snapshotGet('configStore', 'theme')).toBe('authoritative-value')
  })

  // todo 2026-10-05 tauri-rpc-transport-minor-defects (defect 1). A `storeChanged` push and
  // an in-flight fetch's result travel different routes with no ordering guarantee, and the
  // fetch result REPLACES the store wholesale.
  async function settle(): Promise<void> {
    for (let i = 0; i < 6; i++) await Promise.resolve()
  }

  function deferredFetch(): {
    resolve: (value: Record<string, unknown>) => void
  } {
    // Stays undefined if the fetch is never issued -- resolving it is then a no-op, so the
    // test fails on its own assertions rather than on a TypeError.
    let resolve: ((value: Record<string, unknown>) => void) | undefined
    mockedInvoke.mockImplementationOnce(
      () =>
        new Promise((r) => {
          resolve = r as typeof resolve
        }) as never
    )
    // 85-16: the shell's fetch reply wraps the store's values.
    return { resolve: (value) => resolve?.({ values: value }) }
  }

  function fetchCallCount(): number {
    return mockedInvoke.mock.calls.filter(
      (call) => (call[1] as { channel?: string } | undefined)?.channel === STORE_FETCH_CHANNEL
    ).length
  }

  it('a change pushed while a re-fetch is in flight survives the older fetch result', async () => {
    const fetch = deferredFetch()
    storeChangedHandler!({
      payload: {
        channel: STORE_CHANGED_CHANNEL,
        args: [{ store: 'configStore', key: '', invalidated: true }]
      }
    })
    storeChangedHandler!({
      payload: {
        channel: STORE_CHANGED_CHANNEL,
        args: [{ store: 'configStore', key: 'theme', value: 'newer' }]
      }
    })
    fetch.resolve({ theme: 'older' })
    await settle()
    expect(snapshotGet('configStore', 'theme')).toBe('newer')
  })

  it('an invalidation during an in-flight fetch starts a fresh fetch instead of reusing it', async () => {
    const first = deferredFetch()
    const second = deferredFetch()
    storeChangedHandler!({
      payload: {
        channel: STORE_CHANGED_CHANNEL,
        args: [{ store: 'configStore', key: '', invalidated: true }]
      }
    })
    storeChangedHandler!({
      payload: {
        channel: STORE_CHANGED_CHANNEL,
        args: [{ store: 'configStore', key: '', invalidated: true }]
      }
    })
    first.resolve({ theme: 'before-second-invalidation' })
    await settle()
    second.resolve({ theme: 'after-second-invalidation' })
    await settle()
    expect(fetchCallCount()).toBe(2)
    expect(snapshotGet('configStore', 'theme')).toBe('after-second-invalidation')
  })

  // Review 261027-jjz WR-05: a renderer subscriber must observe the PATCHED snapshot, so it
  // never depends on some other push arriving after the store change.
  it('onStoreChanged fires after a field patch, reading the new value, and stops after unsubscribe', () => {
    const seen: unknown[] = []
    const unsubscribe = onStoreChanged('configStore', () => seen.push(snapshotGet('configStore', 'theme')))

    storeChangedHandler!({
      payload: { channel: STORE_CHANGED_CHANNEL, args: [{ store: 'configStore', key: 'theme', value: 'listener-a' }] }
    })
    // A change to a different store does not fire this subscriber.
    storeChangedHandler!({
      payload: { channel: STORE_CHANGED_CHANNEL, args: [{ store: 'legendaryConfigStore', key: 'unrelated', value: 1 }] }
    })
    expect(seen).toEqual(['listener-a'])

    unsubscribe()
    storeChangedHandler!({
      payload: { channel: STORE_CHANGED_CHANNEL, args: [{ store: 'configStore', key: 'theme', value: 'listener-b' }] }
    })
    expect(seen).toEqual(['listener-a'])
  })

  it('onStoreChanged fires once the re-fetch an `invalidated` push started has landed, not before', async () => {
    const fetch = deferredFetch()
    const seen: unknown[] = []
    const unsubscribe = onStoreChanged('configStore', () => seen.push(snapshotGet('configStore', 'theme')))

    storeChangedHandler!({
      payload: { channel: STORE_CHANGED_CHANNEL, args: [{ store: 'configStore', key: '', invalidated: true }] }
    })
    await settle()
    expect(seen).toEqual([])

    fetch.resolve({ theme: 'refetched' })
    await settle()
    expect(seen).toEqual(['refetched'])
    unsubscribe()
  })

  it('a throwing onStoreChanged subscriber neither escapes the push handler nor starves the others', () => {
    const errorSpy = jest.spyOn(console, 'error').mockImplementation(() => {})
    const other = jest.fn()
    const offA = onStoreChanged('configStore', () => {
      throw new Error('boom')
    })
    const offB = onStoreChanged('configStore', other)

    expect(() =>
      storeChangedHandler!({
        payload: { channel: STORE_CHANGED_CHANNEL, args: [{ store: 'configStore', key: 'theme', value: 'x' }] }
      })
    ).not.toThrow()
    expect(other).toHaveBeenCalledTimes(1)
    expect(errorSpy).toHaveBeenCalled()
    offA()
    offB()
    errorSpy.mockRestore()
  })

  it('ensureStoreHydrated waits for the re-fetch an `invalidated` push started, then resolves true', async () => {
    const fetch = deferredFetch()
    storeChangedHandler!({
      payload: {
        channel: STORE_CHANGED_CHANNEL,
        args: [{ store: 'configStore', key: '', invalidated: true }]
      }
    })

    let settled: boolean | undefined
    void ensureStoreHydrated('configStore').then((ok) => (settled = ok))
    await settle()
    expect(settled).toBeUndefined()

    fetch.resolve({ theme: 'post-invalidation' })
    await settle()
    expect(settled).toBe(true)
    expect(fetchCallCount()).toBe(1)
    expect(snapshotGet('configStore', 'theme')).toBe('post-invalidation')
  })

  // Phase 85 (85-17, research Pitfall 8, S1 rule 9): a push carries the rev Rust applied it at, and
  // the boot snapshot and a fetch carry the rev they read at. A push not newer than what the store's
  // snapshot reflects is dropped. Each case uses its own store: the guard is per store and module state.
  function push(change: Record<string, unknown>): void {
    storeChangedHandler!({ payload: { channel: STORE_CHANGED_CHANNEL, args: [change] } })
  }

  function deferredFetchWithRev(): { resolve: (values: Record<string, unknown>, rev?: number) => void } {
    let resolve: ((value: unknown) => void) | undefined
    mockedInvoke.mockImplementationOnce(
      () =>
        new Promise((r) => {
          resolve = r
        }) as never
    )
    return {
      resolve: (values, rev) => resolve?.(rev === undefined ? { values } : { values, rev })
    }
  }

  it('85-17: a push with rev 5 after a fetch at rev 7 is dropped; a push with rev 8 is applied', async () => {
    mockedInvoke.mockResolvedValueOnce({ values: { k: 'fetched-at-7' }, rev: 7 } as never)
    expect(await ensureStoreHydrated('timestampStore')).toBe(true)
    expect(snapshotGet('timestampStore', 'k')).toBe('fetched-at-7')

    push({ store: 'timestampStore', key: 'k', value: 'stale-5', rev: 5 })
    expect(snapshotGet('timestampStore', 'k')).toBe('fetched-at-7')
    push({ store: 'timestampStore', key: 'k', value: 'at-7-again', rev: 7 })
    expect(snapshotGet('timestampStore', 'k')).toBe('fetched-at-7')

    push({ store: 'timestampStore', key: 'k', value: 'newer-8', rev: 8 })
    expect(snapshotGet('timestampStore', 'k')).toBe('newer-8')
    // The applied push moved the guard: a second rev 8 is already reflected.
    push({ store: 'timestampStore', key: 'k', value: 'repeat-8', rev: 8 })
    expect(snapshotGet('timestampStore', 'k')).toBe('newer-8')
    // Revs may skip (a field the renderer cannot read is never pushed): a gap is applied, not refused.
    push({ store: 'timestampStore', key: 'k', value: 'after-gap-12', rev: 12 })
    expect(snapshotGet('timestampStore', 'k')).toBe('after-gap-12')
  })

  it('85-17: a push without rev (a store no Rust-owned file backs) is handled as today, including replay over a fetch', async () => {
    const fetch = deferredFetchWithRev()
    push({ store: 'gogSyncStore', key: '', invalidated: true })
    push({ store: 'gogSyncStore', key: 'k', value: 'newer-no-rev' })
    fetch.resolve({ k: 'older-no-rev' })
    await settle()
    expect(snapshotGet('gogSyncStore', 'k')).toBe('newer-no-rev')
    push({ store: 'gogSyncStore', key: 'k', value: 'later-no-rev' })
    expect(snapshotGet('gogSyncStore', 'k')).toBe('later-no-rev')
  })

  it('85-17: a change buffered during a fetch is replayed only when newer than the rev the fetch read', async () => {
    const first = deferredFetchWithRev()
    push({ store: 'gogPrivateBranches', key: '', invalidated: true, rev: 1 })
    push({ store: 'gogPrivateBranches', key: 'a', value: 'pushed-6', rev: 6 })
    push({ store: 'gogPrivateBranches', key: 'b', value: 'pushed-9', rev: 9 })
    // The fetch read at rev 8: it already holds a later `a` than push 6, but not push 9.
    first.resolve({ a: 'fetched-at-8', b: 'fetched-at-8' }, 8)
    await settle()
    expect(snapshotGet('gogPrivateBranches', 'a')).toBe('fetched-at-8')
    expect(snapshotGet('gogPrivateBranches', 'b')).toBe('pushed-9')
  })

  it('85-17: an `invalidated` push with a newer rev re-fetches; a stale one does not', async () => {
    // Seed the store at rev 10 through the existing re-fetch (the lazy-hydrate case above left it at 4).
    mockedInvoke.mockResolvedValueOnce({ values: { a: 1 }, rev: 10 } as never)
    push({ store: 'wikigameinfo', key: '', invalidated: true, rev: 10 })
    await settle()
    expect(snapshotGet('wikigameinfo', 'a')).toBe(1)
    const before = fetchCallCount()

    push({ store: 'wikigameinfo', key: '', invalidated: true, rev: 9 })
    await settle()
    expect(fetchCallCount()).toBe(before)
    expect(snapshotGet('wikigameinfo', 'a')).toBe(1)

    mockedInvoke.mockResolvedValueOnce({ values: { a: 2 }, rev: 11 } as never)
    push({ store: 'wikigameinfo', key: '', invalidated: true, rev: 11 })
    await settle()
    expect(fetchCallCount()).toBe(before + 1)
    expect(snapshotGet('wikigameinfo', 'a')).toBe(2)
  })

  it('85-17: the boot snapshot seeds each store guard from STORE_REV_KEY and replays a newer push that raced it', async () => {
    let resolveSnapshot: ((value: unknown) => void) | undefined
    mockedInvoke.mockImplementationOnce(
      () =>
        new Promise((r) => {
          resolveSnapshot = r
        }) as never
    )
    const hydrating = hydrateStoreSnapshot()
    // Pushes that arrive while the snapshot is in flight: one already in it, one newer.
    push({ store: 'steamConfigStore', key: 'isLoggedIn', value: false, rev: 49 })
    push({ store: 'steamConfigStore', key: 'credentialsMissing', value: 'raced-51', rev: 51 })
    resolveSnapshot?.({
      steamConfigStore: { isLoggedIn: true, credentialsMissing: 'boot-50' },
      '@rev': { steamConfigStore: 50 }
    })
    await hydrating
    expect(snapshotGet('steamConfigStore', 'isLoggedIn')).toBe(true)
    expect(snapshotGet('steamConfigStore', 'credentialsMissing')).toBe('raced-51')
    // The guard is at 51 now: an older push is dropped, a newer one applied.
    push({ store: 'steamConfigStore', key: 'isLoggedIn', value: false, rev: 50 })
    expect(snapshotGet('steamConfigStore', 'isLoggedIn')).toBe(true)
    push({ store: 'steamConfigStore', key: 'isLoggedIn', value: false, rev: 52 })
    expect(snapshotGet('steamConfigStore', 'isLoggedIn')).toBe(false)
  })

  it('C-WR-06: an `invalidated` push that raced the boot snapshot leaves the store to its re-fetch', async () => {
    let resolveSnapshot: ((value: unknown) => void) | undefined
    mockedInvoke.mockImplementationOnce(
      () =>
        new Promise((r) => {
          resolveSnapshot = r
        }) as never
    )
    const refetch = deferredFetchWithRev()
    const hydrating = hydrateStoreSnapshot()
    push({ store: 'steamConfigStore', key: '', invalidated: true, rev: 60 })
    // The re-fetch read after the clear and comes back before the older snapshot does.
    refetch.resolve({ isLoggedIn: false }, 60)
    await settle()
    resolveSnapshot?.({
      steamConfigStore: { isLoggedIn: true },
      '@rev': { steamConfigStore: 55 }
    })
    await hydrating
    expect(snapshotGet('steamConfigStore', 'isLoggedIn')).toBe(false)
  })

  it('D-WR-03: hydrateStoreSnapshot does not return until the re-fetch it deferred to has landed', async () => {
    const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
    let resolveSnapshot: ((value: unknown) => void) | undefined
    mockedInvoke.mockImplementationOnce(
      () =>
        new Promise((r) => {
          resolveSnapshot = r
        }) as never
    )
    const refetch = deferredFetchWithRev()
    const hydrating = hydrateStoreSnapshot()
    push({ store: 'steamConfigStore', key: '', invalidated: true, rev: 80 })
    // The older snapshot comes back FIRST; the re-fetch is still pending.
    resolveSnapshot?.({
      steamConfigStore: { isLoggedIn: true },
      '@rev': { steamConfigStore: 75 }
    })
    let returned = false
    void hydrating.then(() => {
      returned = true
    })
    await settle()
    expect(returned).toBe(false)
    refetch.resolve({ isLoggedIn: false }, 80)
    await hydrating
    expect(returned).toBe(true)
    // Populated by the re-fetch, and hydrated: a synchronous read neither misses nor warns.
    expect(snapshotGet('steamConfigStore', 'isLoggedIn')).toBe(false)
    expect(warnSpy).not.toHaveBeenCalled()
  })

  it('E-WR-01: a second `invalidated` push after the boot wait parked on the running re-fetch is still waited for', async () => {
    // Revs sit between the two D-WR-03 cases': the stale-push guard is per store and module state, and
    // the next case leaves a never-answered fetch in `inflight`, so this one must run before it.
    const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
    let resolveSnapshot: ((value: unknown) => void) | undefined
    mockedInvoke.mockImplementationOnce(
      () =>
        new Promise((r) => {
          resolveSnapshot = r
        }) as never
    )
    const first = deferredFetchWithRev()
    const second = deferredFetchWithRev()
    const hydrating = hydrateStoreSnapshot()
    push({ store: 'steamConfigStore', key: '', invalidated: true, rev: 82 })
    resolveSnapshot?.({
      steamConfigStore: { isLoggedIn: true },
      '@rev': { steamConfigStore: 81 }
    })
    let returned = false
    void hydrating.then(() => {
      returned = true
    })
    // The boot wait is now parked on the first re-fetch. A second bulk invalidation arrives and
    // queues another fetch behind it.
    await settle()
    push({ store: 'steamConfigStore', key: '', invalidated: true, rev: 83 })
    // The first re-fetch lands (and is discarded, it predates the second invalidation). The boot
    // wait must not return in the gap before the queued second fetch has started.
    first.resolve({ isLoggedIn: 'from-first' }, 82)
    await settle()
    expect(returned).toBe(false)
    second.resolve({ isLoggedIn: 'from-second' }, 83)
    await hydrating
    expect(returned).toBe(true)
    expect(fetchCallCount()).toBe(2)
    // Hydrated from the second fetch, and a synchronous read neither misses nor warns.
    expect(snapshotGet('steamConfigStore', 'isLoggedIn')).toBe('from-second')
    expect(warnSpy).not.toHaveBeenCalled()
  })

  it('D-WR-03: a re-fetch that never answers does not hold boot past the bound', async () => {
    jest.useFakeTimers()
    try {
      let resolveSnapshot: ((value: unknown) => void) | undefined
      mockedInvoke.mockImplementationOnce(
        () =>
          new Promise((r) => {
            resolveSnapshot = r
          }) as never
      )
      // The re-fetch is issued and never resolved.
      mockedInvoke.mockImplementationOnce(() => new Promise(() => {}) as never)
      const hydrating = hydrateStoreSnapshot()
      push({ store: 'steamConfigStore', key: '', invalidated: true, rev: 90 })
      resolveSnapshot?.({
        steamConfigStore: { isLoggedIn: true },
        '@rev': { steamConfigStore: 85 }
      })
      let returned = false
      void hydrating.then(() => {
        returned = true
      })
      await jest.advanceTimersByTimeAsync(4000)
      expect(returned).toBe(false)
      await jest.advanceTimersByTimeAsync(1500)
      await hydrating
      expect(returned).toBe(true)
    } finally {
      jest.useRealTimers()
    }
  })
})

describe('allow-list', () => {
  afterEach(() => {
    jest.restoreAllMocks()
  })

  it('snapshotGet("humbleConfigStore", "csrfToken", "x") returns undefined (blocked, not the default) and warns', () => {
    const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
    const result = snapshotGet('humbleConfigStore', 'csrfToken', 'x')
    expect(result).toBeUndefined()
    expect(warnSpy).toHaveBeenCalledTimes(1)
  })

  it('snapshotGet("steamConfigStore", "refreshToken.sub", "x") returns undefined (dot-notation subpath blocked)', () => {
    jest.spyOn(console, 'warn').mockImplementation(() => {})
    const result = snapshotGet('steamConfigStore', 'refreshToken.sub', 'x')
    expect(result).toBeUndefined()
  })

  it('snapshotGet("steamConfigStore", "userData", undefined) is NOT blocked by the allow-list', () => {
    const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
    const result = snapshotGet('steamConfigStore', 'userData', 'DEFAULT')
    // A denied field's warning names it as blocked; an allowed field's read must never
    // produce that specific message (it may still lazy-miss-warn if un-hydrated, which is
    // a different, non-blocking signal).
    for (const call of warnSpy.mock.calls) {
      expect(String(call[0])).not.toContain('blocked')
    }
    expect(result === 'DEFAULT' || result === undefined).toBe(true)
  })
})

/**
 * CR-03 REGRESSION (Phase 29 code review): `snapshotSet` wrote FLAT
 * (`snapshot[storeName][key] = value`) while every read resolved the key through
 * `key.split('.')`. The two were not inverses, so the shipped dot-key call sites --
 * `configStore.set('games.hidden'|'games.favourites'|'games.customCategories', …)`
 * (the old GlobalState class) and every frontend `CacheStore.set()` (which writes a
 * `__timestamp.<key>` entry, stores.ts:116) -- read back the PRE-write value
 * for the rest of the session. A hidden game un-hid itself; a freshly written cache
 * entry could never be read back in-session.
 */
describe('CR-03: dot-notation write/read symmetry', () => {
  it('a dot-notation write is readable through the nested read path in the same session', () => {
    snapshotSet('configStore', 'games.hidden', [{ appName: 'a', title: 'A' }])
    expect(snapshotGet('configStore', 'games.hidden')).toEqual([{ appName: 'a', title: 'A' }])
    expect(snapshotHas('configStore', 'games.hidden')).toBe(true)
    // The nested container itself must be a real object, not a flat `'games.hidden'` key.
    expect(snapshotGet('configStore', 'games')).toEqual({
      hidden: [{ appName: 'a', title: 'A' }]
    })
  })

  it('sibling dot-keys under the same parent coexist (write must merge, not replace)', () => {
    snapshotSet('configStore', 'games.hidden', ['h'])
    snapshotSet('configStore', 'games.favourites', ['f'])
    expect(snapshotGet('configStore', 'games.hidden')).toEqual(['h'])
    expect(snapshotGet('configStore', 'games.favourites')).toEqual(['f'])
  })

  it('a dot-notation delete removes only that leaf and is observable through the read path', () => {
    snapshotSet('configStore', 'games.hidden', ['h'])
    snapshotSet('configStore', 'games.favourites', ['f'])
    snapshotDelete('configStore', 'games.hidden')
    expect(snapshotHas('configStore', 'games.hidden')).toBe(false)
    expect(snapshotGet('configStore', 'games.favourites')).toEqual(['f'])
  })

  it('CR-01: a hostile dot-key write through the snapshot cannot pollute Object.prototype', () => {
    jest.spyOn(console, 'warn').mockImplementation(() => {})
    snapshotSet('timestampStore', '__proto__.polluted', 'PWNED')
    snapshotSet('configStore', 'games.constructor.prototype.polluted', 'PWNED')
    expect(({} as Record<string, unknown>)['polluted']).toBeUndefined()
    expect(Object.prototype).not.toHaveProperty('polluted')
    jest.restoreAllMocks()
  })
})

/**
 * WR-03 REGRESSION (Phase 29 code review): the write pair was ungated while the read
 * pair gated on `isAllowedStoreField`. An ungated write updated the renderer's snapshot
 * optimistically, was rejected by sidecar guard (c) with a stderr line the renderer
 * never sees, and the UI then showed a value that was not on disk until restart.
 */
describe('WR-03: snapshotSet/snapshotDelete are allow-list gated', () => {
  afterEach(() => {
    jest.restoreAllMocks()
  })

  it('a write to a non-allow-listed field warns in the renderer and does not update the snapshot', () => {
    const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
    snapshotSet('gogConfigStore', 'credentials', { access_token: 'x' })
    expect(warnSpy).toHaveBeenCalled()
    expect(String(defined(warnSpy.mock.calls[0], 'first warn call')[0])).toContain('blocked write')

    // The optimistic local update must NOT have happened -- otherwise the UI would
    // show a value the sidecar refused to persist.
    jest.spyOn(console, 'warn').mockImplementation(() => {})
    expect(snapshotGet('gogConfigStore', 'credentials')).toBeUndefined()
  })

  it('a write to an unknown store name is rejected too', () => {
    const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
    snapshotSet('notARealStore', 'anything', 1)
    snapshotDelete('notARealStore', 'anything')
    expect(warnSpy).toHaveBeenCalledTimes(2)
  })

  it('an allow-listed write is NOT blocked', () => {
    const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
    snapshotSet('configStore', 'theme', 'gsd')
    for (const call of warnSpy.mock.calls) {
      expect(String(call[0])).not.toContain('blocked write')
    }
    expect(snapshotGet('configStore', 'theme')).toBe('gsd')
  })
})

/**
 * Phase 64 plan 03: `snapshotSetChecked` is the awaitable write. The local snapshot moves only
 * after the sidecar confirms persistence, so a refused or failed write never shows a value that
 * is not on disk.
 */
describe('snapshotSetChecked: confirmed write', () => {
  afterEach(() => {
    jest.restoreAllMocks()
  })

  it('a resolved true invoke updates the snapshot and returns true', async () => {
    mockedInvoke.mockResolvedValue(true as never)
    snapshotSet('configStore', 'theme', 'before')
    mockedInvoke.mockClear()
    mockedInvoke.mockResolvedValue(true as never)

    await expect(snapshotSetChecked('configStore', 'theme', 'after')).resolves.toBe(true)

    expect(mockedInvoke).toHaveBeenCalledWith(
      expect.any(String),
      expect.objectContaining({ channel: STORE_SET_CHECKED_CHANNEL, args: ['configStore', 'theme', 'after'] })
    )
    expect(snapshotGet('configStore', 'theme')).toBe('after')
  })

  it('a resolved false invoke returns false and leaves the snapshot unchanged', async () => {
    snapshotSet('configStore', 'theme', 'kept')
    mockedInvoke.mockResolvedValue(false as never)

    await expect(snapshotSetChecked('configStore', 'theme', 'refused')).resolves.toBe(false)

    expect(snapshotGet('configStore', 'theme')).toBe('kept')
  })

  it('a rejected invoke returns false and leaves the snapshot unchanged', async () => {
    snapshotSet('configStore', 'theme', 'kept')
    mockedInvoke.mockRejectedValue(new Error('sidecar gone') as never)

    await expect(snapshotSetChecked('configStore', 'theme', 'lost')).resolves.toBe(false)

    expect(snapshotGet('configStore', 'theme')).toBe('kept')
  })

  it('only an exact true counts as persisted', async () => {
    snapshotSet('configStore', 'theme', 'kept')
    mockedInvoke.mockResolvedValue('true' as never)

    await expect(snapshotSetChecked('configStore', 'theme', 'truthy')).resolves.toBe(false)

    expect(snapshotGet('configStore', 'theme')).toBe('kept')
  })

  it('a non-writable field returns false without invoking', async () => {
    const warnSpy = jest.spyOn(console, 'warn').mockImplementation(() => {})
    mockedInvoke.mockClear()

    await expect(snapshotSetChecked('gogConfigStore', 'credentials', { access_token: 'x' })).resolves.toBe(false)

    expect(mockedInvoke).not.toHaveBeenCalled()
    expect(warnSpy).toHaveBeenCalled()
  })
})

/**
 * WR-07 REGRESSION (Phase 29 code review): both hydrate paths merged
 * (`{ ...(snapshot[storeName] ?? {}), ...values }`), so a key removed on disk stayed
 * in the renderer's copy for the life of the window and `snapshotGet` kept returning
 * the stale value in preference to the caller's default.
 */
describe('WR-07: hydration replaces a store snapshot rather than merging into it', () => {
  it('a key absent from the eager snapshot payload is dropped from the renderer copy', async () => {
    mockedInvoke.mockReset()
    mockedInvoke.mockResolvedValueOnce({ configStore: { theme: 'dark', language: 'en' } })
    await hydrateStoreSnapshot()
    expect(snapshotGet('configStore', 'language')).toBe('en')

    // A second hydrate whose payload no longer carries `language` (deleted on disk).
    mockedInvoke.mockReset()
    mockedInvoke.mockResolvedValueOnce({ configStore: { theme: 'dark' } })
    await hydrateStoreSnapshot()

    expect(snapshotGet('configStore', 'theme')).toBe('dark')
    expect(snapshotHas('configStore', 'language')).toBe(false)
    expect(snapshotGet('configStore', 'language', 'FALLBACK')).toBe('FALLBACK')
  })
})

/**
 * Debug session `open-external-frame-noop` (2026-08-23, closing Phase 34.3 live-gate item 1 /
 * REQ-34.3-11 item 1). `send()` used to be `void tauriInvoke(SIDECAR_SEND, {...})`, unconditionally
 * discarding the invoke's rejection for all ~57 `send()`-routed channels. A single caller
 * (`openDiscordLink`, a channel since removed in quick 261115-tk8, bound bare as a JSX handler) rejected on every click and produced NO signal
 * anywhere. The fix routes rejections through `window.api.logError`, naming the channel, with a
 * recursion guard for the `logError` channel itself (see `tauriTransport.ts`'s own docstring above
 * `send()` for why an unguarded version would recurse forever).
 *
 * These tests pin the three invariants that docstring calls out. None of them existed before this
 * gap-fill; before the fix, (a) would have observed nothing routed anywhere and (b)/(c) would not
 * have been meaningfully assertable at all (there was nothing to route, and nothing to guard).
 */
describe('send() rejection routing (debug session open-external-frame-noop)', () => {
  afterEach(() => {
    delete (globalThis as unknown as { api?: unknown }).api
  })

  it('a rejecting tauriInvoke routes the error through window.api.logError, naming the channel', async () => {
    mockedInvoke.mockImplementation((async () => {
      throw new Error('sidecar unreachable')
    }) as unknown as typeof mockedInvoke)
    const logError = jest.fn()
    ;(globalThis as unknown as { api: { logError: typeof logError } }).api = { logError }

    const result = send('openExternal', ['https://discord.gg/rHJ2uqdquK'])
    expect(result).toBeUndefined()

    // Let the fired-and-forgotten invoke's rejection settle and the .catch() run.
    await Promise.resolve()
    await Promise.resolve()
    await Promise.resolve()

    expect(logError).toHaveBeenCalledTimes(1)
    const [message] = logError.mock.calls[0] as [string]
    // The whole point of the fix: the channel must be NAMED, so a future silent no-op caused
    // the same way is identifiable in gamelib.log on the first occurrence, not just "something
    // failed somewhere".
    expect(message).toContain('openExternal')
    expect(message).toContain('sidecar unreachable')
  })

  it('RECURSION GUARD: channel="logError" falls back to console.error and NEVER calls window.api.logError', async () => {
    mockedInvoke.mockImplementation((async () => {
      throw new Error('logError channel itself unreachable')
    }) as unknown as typeof mockedInvoke)
    const logError = jest.fn()
    ;(globalThis as unknown as { api: { logError: typeof logError } }).api = { logError }
    const errorSpy = jest.spyOn(console, 'error').mockImplementation(() => {})

    send('logError', ['some', 'args'])

    await Promise.resolve()
    await Promise.resolve()
    await Promise.resolve()

    // If this guard were ever removed, this assertion is what turns RED: an unguarded
    // implementation calls window.api.logError here too (proven by the self-test below).
    expect(logError).not.toHaveBeenCalled()
    expect(errorSpy).toHaveBeenCalledTimes(1)
    expect(String(defined(errorSpy.mock.calls[0], 'first error call')[0])).toContain('logError')
  })

  it('send() still returns undefined synchronously, throws nothing, and blocks nothing (fire-and-forget contract preserved)', () => {
    mockedInvoke.mockImplementation((async () => {
      throw new Error('boom')
    }) as unknown as typeof mockedInvoke)

    let result: unknown = 'unset'
    expect(() => {
      result = send('openExternal', [])
    }).not.toThrow()
    // Synchronous return, before the rejected promise has any chance to settle.
    expect(result).toBeUndefined()
  })

  describe('self-test (anti-vacuity, RED-proof precursor for the recursion guard)', () => {
    it('an UNGUARDED reimplementation (the pre-fix shape) DOES call window.api.logError for channel=logError -- proving the parent assertion is sensitive to the guard, not vacuously true', async () => {
      // This function lives ONLY in this test. It is not a copy of the real `send()`; it
      // reproduces, for comparison, exactly the shape the docstring warns against: routing
      // EVERY channel's rejection through `window.api.logError` unconditionally, including
      // `logError` itself. Confirms the parent test's `expect(logError).not.toHaveBeenCalled()`
      // would actually fail (go RED) against an implementation missing the guard.
      function unguardedSend(channel: string, args: unknown[]): void {
        rejectingInvokeStandIn(channel, args).catch((err: unknown) => {
          const w = globalThis as unknown as { api?: { logError?: (msg: string) => void } }
          w.api?.logError?.(`[tauriTransport.send] rejected for channel=${channel}: ${String(err)}`)
        })
      }
      async function rejectingInvokeStandIn(_channel: string, _args: unknown[]): Promise<never> {
        throw new Error('logError channel itself unreachable')
      }

      const logError = jest.fn()
      ;(globalThis as unknown as { api: { logError: typeof logError } }).api = { logError }

      unguardedSend('logError', ['x'])
      await Promise.resolve()
      await Promise.resolve()
      await Promise.resolve()

      expect(logError).toHaveBeenCalledTimes(1)
    })
  })
})

// Debug library-empty-after-sign-in (G-92.2-5, G-92.2-6b): the next failing sign-in must leave a
// gamelib.log that says what happened to each push and re-fetch of the four sign-in stores, and
// that carries no account name, token or game title.
describe('sign-in store trace (debug library-empty-after-sign-in, G-92.2-5)', () => {
  const PLANTED = ['PlantedName-7f3a', 'planted-token-9c1e', 'Planted Game Title'] as const

  type Push = Record<string, unknown>
  type Transport = typeof import('../tauriTransport')

  let logInfo: jest.Mock

  beforeEach(() => {
    logInfo = jest.fn()
    ;(globalThis as unknown as { api: { logInfo: jest.Mock } }).api = { logInfo }
  })

  afterEach(() => {
    delete (globalThis as unknown as { api?: unknown }).api
    jest.restoreAllMocks()
  })

  /** A fresh transport (its own snapshot and rev guard), with a re-fetch answered by `onFetch`. */
  async function load(
    onFetch: (store: string) => Promise<unknown> = async () => ({ values: {} })
  ): Promise<{ transport: Transport; push: (change: Push) => void }> {
    let transport: Transport | undefined
    let handler: ((event: { payload: { channel: string; args: unknown[] } }) => void) | undefined
    jest.isolateModules(() => {
      const core = jest.requireMock<typeof import('@tauri-apps/api/core')>('@tauri-apps/api/core')
      const events = jest.requireMock<typeof import('@tauri-apps/api/event')>('@tauri-apps/api/event')
      ;(core.invoke as jest.Mock).mockImplementation(async (cmd: string, payload?: { args: unknown[] }) =>
        cmd === 'sidecar_invoke' ? onFetch(payload?.args[0] as string) : undefined
      )
      ;(events.listen as jest.Mock).mockImplementation(async (_event: unknown, listener: unknown) => {
        handler = listener as typeof handler
        return jest.fn()
      })
      transport = jest.requireActual<Transport>('../tauriTransport')
    })
    transport!.registerStore('gogConfigStore')
    await flush()
    return {
      transport: transport!,
      push: (change) =>
        handler!({
          payload: { channel: STORE_CHANGED_CHANNEL, args: [change] }
        })
    }
  }

  async function flush(): Promise<void> {
    for (let i = 0; i < 10; i++) await Promise.resolve()
  }

  const lines = (prefix: string): string[] =>
    logInfo.mock.calls.map(([message]) => String(message)).filter((message) => message.startsWith(prefix))

  const namePush = {
    store: 'gogConfigStore',
    key: 'userData.username',
    value: PLANTED[0],
    rev: 12
  }

  it('logs one line per push, naming the store, field and rev', async () => {
    const { push } = await load()

    push(namePush)

    expect(logInfo.mock.calls).toEqual([
      ['[storeChanged] store=gogConfigStore key=userData rev=12 invalidated=false deleted=false stale=false']
    ])
  })

  it('logs a stale push as stale and still drops it', async () => {
    const { transport, push } = await load()

    push(namePush)
    push({ ...namePush, value: 'older' })

    expect(lines('[storeChanged]')[1]).toBe(
      '[storeChanged] store=gogConfigStore key=userData rev=12 invalidated=false deleted=false stale=true'
    )
    expect(transport.snapshotGet('gogConfigStore', 'userData.username')).toBe(PLANTED[0])
  })

  it('logs a delete, an unknown key as `other` and a missing rev as `none`', async () => {
    const { push } = await load()

    push({ store: 'nileConfigStore', key: 'userData', deleted: true, rev: 3 })
    push({ store: 'nileConfigStore', key: PLANTED[0], value: 1 })

    expect(lines('[storeChanged]')).toEqual([
      '[storeChanged] store=nileConfigStore key=userData rev=3 invalidated=false deleted=true stale=false',
      '[storeChanged] store=nileConfigStore key=other rev=none invalidated=false deleted=false stale=false'
    ])
  })

  it('logs an invalidated push and the re-fetch that applied', async () => {
    const { push } = await load(async () => ({
      values: { games: [], __timestamp: {} },
      rev: 7
    }))

    push({ store: 'gog_library', key: '', invalidated: true, rev: 6 })
    await flush()

    expect(lines('[storeChanged]')).toEqual([
      '[storeChanged] store=gog_library key=other rev=6 invalidated=true deleted=false stale=false'
    ])
    expect(lines('[storeRefetch]')).toEqual(['[storeRefetch] store=gog_library rev=7 keys=2 outcome=applied'])
  })

  it('logs a re-fetch superseded by a second invalidation as discarded', async () => {
    const replies: ((reply: unknown) => void)[] = []
    const { push } = await load(() => new Promise((resolve) => replies.push(resolve)))

    push({ store: 'gog_library', key: '', invalidated: true, rev: 1 })
    push({ store: 'gog_library', key: '', invalidated: true, rev: 2 })
    replies[0]!({ values: { games: [] }, rev: 1 })
    await flush()
    replies[1]!({ values: { games: [] }, rev: 2 })
    await flush()

    expect(lines('[storeRefetch]')).toEqual([
      '[storeRefetch] store=gog_library rev=1 keys=1 outcome=discarded',
      '[storeRefetch] store=gog_library rev=2 keys=1 outcome=applied'
    ])
  })

  it('logs a rejecting re-fetch as failed and keeps the console error', async () => {
    const errorSpy = jest.spyOn(console, 'error').mockImplementation(() => {})
    const { push } = await load(async () => {
      throw new Error('sidecar unreachable')
    })

    push({ store: 'nile_library', key: '', invalidated: true })
    await flush()

    expect(lines('[storeRefetch]')).toEqual(['[storeRefetch] store=nile_library rev=none keys=0 outcome=failed'])
    expect(errorSpy).toHaveBeenCalled()
  })

  it('logs nothing for any other store', async () => {
    const { push } = await load()

    push({ store: 'steamConfigStore', key: 'userData', value: 1, rev: 1 })
    push({ store: 'steamConfigStore', key: '', invalidated: true, rev: 2 })
    await flush()

    expect(logInfo).not.toHaveBeenCalled()
  })

  it('never puts a stored value in a line', async () => {
    const secrets = {
      username: PLANTED[0],
      access_token: PLANTED[1],
      title: PLANTED[2]
    }
    const { push } = await load(async () => ({
      values: { userData: secrets, games: [secrets], library: [secrets] },
      rev: 50
    }))
    const stores = [
      ['gogConfigStore', 'userData'],
      ['nileConfigStore', 'userData'],
      ['gog_library', 'games'],
      ['nile_library', 'library']
    ] as const

    for (const [store, key] of stores) {
      push({ store, key, value: secrets, rev: 10 })
      push({ store, key: `${key}.${PLANTED[2]}`, value: secrets, rev: 11 })
      push({ store, key: '', value: secrets, invalidated: true, rev: 12 })
    }
    await flush()

    expect(lines('[storeChanged]')).toHaveLength(12)
    expect(lines('[storeRefetch]')).toHaveLength(4)
    const logged = JSON.stringify(logInfo.mock.calls)
    for (const planted of PLANTED) expect(logged).not.toContain(planted)
  })
})
