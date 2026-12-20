/**
 * Tauri↔sidecar renderer transport (Phase 27 Plan 03 — spike 012, the cheapest leg).
 *
 * Wraps `@tauri-apps/api` to provide the same three verb shapes the Electron preload's
 * `ipc.ts` factories expect -- `invoke` (req/resp), `send` (fire-and-forget), `listen`
 * (backend->frontend push) -- plus a fourth primitive: a synchronous in-memory store
 * snapshot for `misc.ts`'s `storeGet`/`storeHas` (the Steam login-gate reads
 * `steamConfigStore` synchronously, in `authState.readInitialAuth`).
 *
 * This module has NO import of the electron package (or any other Node-only package) --
 * it is safe to be part of the Tauri renderer's own JS bundle. `ipc.ts`/`misc.ts` used to
 * keep their Node/Electron access behind a lazily-invoked, guarded `require` for the same
 * reason; Phase 35 plan 16 removed those requires entirely once nothing ran under
 * Electron anymore -- see those files' own comments.
 *
 * Phase 35 plan 17: this module used to also export a robust Tauri-context detection
 * predicate (a `globalThis` convenience flag the Tauri webview sets at injection time,
 * OR `__TAURI_INTERNALS__` as ground truth) that `ipc.ts`/`misc.ts`/`preload/index.ts`/
 * the frontend guarded their Electron-vs-Tauri branches with. Tauri is the only shell
 * now, so every one of those branches always took the Tauri arm -- each call site was
 * collapsed to its unconditional Tauri body across the whole tree, and this predicate
 * was deleted last, once nothing called it. See the removal completeness gate under
 * `meta/__tests__/` (named for the deleted predicate -- deliberately not spelled out
 * here, so this comment cannot itself defeat that gate's own zero-match search).
 */
import { invoke as tauriInvoke } from '@tauri-apps/api/core'
import { listen as tauriListen, type UnlistenFn } from '@tauri-apps/api/event'
import {
  SIDECAR_INVOKE,
  SIDECAR_SEND,
  SIDECAR_STORE_SNAPSHOT,
  FRONTEND_MESSAGE_EVENT,
  STORE_FETCH_CHANNEL,
  STORE_SET_CHANNEL,
  STORE_DELETE_CHANNEL,
  STORE_SET_CHECKED_CHANNEL,
  STORE_NEW_CHANNEL,
  STORE_CHANGED_CHANNEL,
  STORE_LAZY_MISS_MARKER,
  STORE_REV_KEY,
  type StoreChangedPayload
} from 'common/types/sidecarTransport'
import { isAllowedStoreField, isSafeKeyPath, isWritableStoreField } from 'common/types/storePolicy'

/**
 * Mirrors `makeHandlerInvoker`'s req/resp shape: `invoke(channel, args) -> Promise<Ret>`.
 * Relayed by the Rust shell's `sidecar_invoke` command to the sidecar's stdio JSON-RPC loop.
 */
export async function invoke<Ret = unknown>(channel: string, args: unknown[]): Promise<Ret> {
  return tauriInvoke<Ret>(SIDECAR_INVOKE, { channel, args })
}

/**
 * Mirrors `makeListenerCaller`'s fire-and-forget shape: `send(channel, args)`.
 * Relayed by the Rust shell's `sidecar_send` command; no response is awaited.
 *
 * Debug session `open-external-frame-noop` (2026-08-23): this used to be
 * `void tauriInvoke(SIDECAR_SEND, { channel, args })` -- the leading `void` unconditionally
 * discarded the invoke's rejection for all ~57 channels that call `send()`. A single caller
 * (`openDiscordLink`, a channel since removed in quick 261115-tk8, bound bare as a JSX `onClick` handler) passed a React SyntheticEvent as
 * an arg; Tauri's `invoke()` JSON-serializes its payload internally, and the SyntheticEvent's
 * cyclic references (e.g. `nativeEvent`/DOM back-references) made that serialization throw,
 * rejecting the invoke promise. With the rejection discarded, the click produced NO signal
 * anywhere -- no browser navigation, no error, no log line -- and took four instrumentation
 * rounds and roughly a dozen human clicks to localise. `send()` now stays fire-and-forget
 * (still returns `void`, still throws nothing at the call site, still blocks nothing) but
 * surfaces any rejection through `window.api.logError`, naming the channel, so a future
 * "silent no-op" caused the same way is visible in `gamelib.log` on the FIRST occurrence.
 *
 * RECURSION GUARD: `window.api.logError` is ITSELF a `send()`-routed channel (`logError` is
 * just another entry in the same 57-channel set). If we unconditionally routed every
 * rejection through `logError`, a rejection on the `logError` channel's own invoke would
 * recurse into this exact `.catch()` forever (`logError` fails -> log via `logError` -> fails
 * -> log via `logError` -> ...). DO NOT remove this guard to "simplify" the code -- fall back
 * to `console.error` for that one channel only. Renderer `console.error` does not reach
 * `gamelib.log`, but `logError` failing to send is an extremely rare, secondary case compared
 * to silently losing every other channel's rejections, which is the actual bug this fixes.
 */
export function send(channel: string, args: unknown[]): void {
  tauriInvoke(SIDECAR_SEND, { channel, args }).catch((err: unknown) => {
    if (channel === 'logError') {
      // see recursion guard comment above for why this falls back to console.error
      console.error(`[tauriTransport.send] rejected for channel=logError:`, err)
      return
    }
    const w = globalThis as unknown as { api?: { logError?: (msg: string) => void } }
    w.api?.logError?.(`[tauriTransport.send] rejected for channel=${channel}: ${String(err)}`)
  })
}

/**
 * Mirrors `frontendListenerSlot`'s backend->frontend push shape: `listen(channel, cb) ->
 * unsubscribe`. The Rust shell re-emits every `SidecarNotification` the sidecar pushes as a
 * single `FRONTEND_MESSAGE_EVENT` Tauri event carrying `{channel, args}`; filter by channel
 * here since the sidecar multiplexes every backend->frontend push over that one event name.
 */
export function listen(channel: string, callback: (...args: unknown[]) => void): () => void {
  let unlisten: UnlistenFn | undefined
  let cancelled = false

  void tauriListen<{ channel: string; args: unknown[] }>(FRONTEND_MESSAGE_EVENT, (event) => {
    if (event.payload.channel === channel) {
      callback(...event.payload.args)
    }
  }).then((fn) => {
    if (cancelled) {
      fn()
    } else {
      unlisten = fn
    }
  })

  return () => {
    cancelled = true
    unlisten?.()
  }
}

// ---- Synchronous store snapshot bridge (the fourth primitive misc.ts needs) ----

type StoreSnapshot = Record<string, Record<string, unknown>>

const snapshot: StoreSnapshot = {}

/**
 * D-03: which store names have a confirmed-fresh copy in `snapshot` -- either from the
 * eager `hydrateStoreSnapshot()` boot call, or a completed per-store `hydrateStore()`.
 * `registerStore()` seeds `snapshot[name] = {}` immediately on registration, so presence
 * in `snapshot` alone cannot distinguish "genuinely empty" from "not fetched yet" --
 * `hydrated` is the one signal D-04 uses to tell those apart.
 */
const hydrated = new Set<string>()

/** D-03: de-dupes concurrent `hydrateStore()` calls for the same store (T-29-22). */
const inflight = new Map<string, Promise<void>>()
/**
 * E-WR-01: the re-fetch an `invalidated` push queued behind a running fetch, until it has run. It is
 * recorded here rather than inferred from `inflight` because it only enters `inflight` once the
 * running fetch's reactions have run, and `settleRefetches` must not look in that gap.
 */
const queuedRefetch = new Map<string, Promise<void>>()

/**
 * Per-store invalidation counter (todo 2026-10-05 tauri-rpc-transport-minor-defects, defect
 * 1). A fetch records the value it started under; if an `invalidated` push bumps it before
 * the fetch resolves, that result may predate the bulk change and is discarded.
 */
const invalidationEpoch = new Map<string, number>()

/**
 * Field changes pushed while a store's fetch is in flight, replayed over its result in
 * arrival order. A push and a fetch result take different routes from the shell with no
 * ordering guarantee, so a change can land BEFORE the older fetch that would otherwise
 * replace it away. Replaying a change the fetch already contains is harmless: the last
 * write for a key still wins.
 */
const changesDuringFetch = new Map<string, StoreChangedPayload[]>()

/**
 * Phase 85 (85-17, research Pitfall 8, S1 rule 9): the newest rev each store's snapshot reflects,
 * from the boot snapshot (`STORE_REV_KEY`), a fetch result (`{ values, rev }`) or an applied push.
 * A push whose `rev` is present and not above it is stale (it is already in the snapshot, or a newer
 * state replaced it) and is dropped. A store with no entry here (no rev read yet, or a store no
 * Rust-owned file backs) takes every push, exactly as before. Revs are never required to be gapless: a
 * change to a field the renderer may not read is never pushed, so a gap is normal, not a resync.
 */
const lastRev = new Map<string, number>()

/** Records `rev` as seen for `store` when it is newer than what is recorded. */
function noteRev(store: string, rev: number | undefined): void {
  if (rev === undefined) return
  if (rev > (lastRev.get(store) ?? -1)) lastRev.set(store, rev)
}

/** A push carrying a rev the store's snapshot already reflects. A rev-less push is never stale. */
function isStalePush(change: StoreChangedPayload): boolean {
  if (change.rev === undefined) return false
  const seen = lastRev.get(change.store)
  return seen !== undefined && change.rev <= seen
}

/** A change buffered during a read that read at `readRev` is replayed only when it is newer. */
function newerThanRead(change: StoreChangedPayload, readRev: number | undefined): boolean {
  return change.rev === undefined || readRev === undefined || change.rev > readRev
}

/**
 * Pushes that arrive while the boot snapshot is in flight, replayed over its result per store when
 * newer than the rev that store was read at (`null` when no boot snapshot is in flight).
 */
let changesDuringSnapshot: StoreChangedPayload[] | null = null

/** D-04: warn at most once per store+key pair, so a hot render loop cannot flood the console. */
const lazyMissWarned = new Set<string>()

/** D-06: guards the one-time, lazy `STORE_CHANGED_CHANNEL` subscription below. */
let changeListenerAttached = false

/**
 * Diagnostic for the intermittent empty library after sign-in (debug
 * library-empty-after-sign-in, G-92.2-5, G-92.2-6b): the four sign-in stores, each with its known
 * top-level field names. The trace lines carry store names, field names, revs, counts and booleans
 * only, never a value: these stores hold account names, tokens and game titles. A key that is not
 * one of the listed names is logged as `other`.
 */
const SIGN_IN_TRACE_STORES: ReadonlyMap<string, ReadonlySet<string>> = new Map([
  ['gogConfigStore', new Set(['userData', 'isLoggedIn', 'expired'])],
  ['nileConfigStore', new Set(['userData', 'expired'])],
  ['gog_library', new Set(['games', '__timestamp'])],
  ['nile_library', new Set(['library', '__timestamp'])]
])

/** Optional at every step: this module also loads with no `api`, and must not throw (SEAM Invariant B). */
function logSignInTrace(line: string): void {
  const w = globalThis as unknown as { api?: { logInfo?: (msg: string) => void } }
  w.api?.logInfo?.(line)
}

/** One `[storeChanged]` line for a push to a traced store. Never reads `change.value`. */
function traceStorePush(change: StoreChangedPayload, stale: boolean): void {
  const fields = SIGN_IN_TRACE_STORES.get(change.store)
  if (!fields) return
  const segment = typeof change.key === 'string' ? change.key.split('.')[0] : undefined
  const key = segment !== undefined && fields.has(segment) ? segment : 'other'
  const rev = typeof change.rev === 'number' ? change.rev : 'none'
  logSignInTrace(
    `[storeChanged] store=${change.store} key=${key} rev=${rev} invalidated=${change.invalidated === true} ` +
      `deleted=${change.deleted === true} stale=${stale}`
  )
}

/** One `[storeRefetch]` line for a traced store: the rev read and how many top-level keys came back. */
function traceStoreRefetch(
  store: string,
  readRev: number | undefined,
  keys: number,
  outcome: 'applied' | 'discarded' | 'failed'
): void {
  if (!SIGN_IN_TRACE_STORES.has(store)) return
  logSignInTrace(`[storeRefetch] store=${store} rev=${readRev ?? 'none'} keys=${keys} outcome=${outcome}`)
}

/**
 * D-06: subscribes once to `STORE_CHANGED_CHANNEL` and patches the in-memory snapshot in
 * place on every push, so the renderer's copy cannot silently diverge from what the
 * sidecar actually persisted -- this closes the loop even for the optimistic writer
 * itself (an optimistic `snapshotSet` that ends up differing from the persisted value
 * self-heals once this push arrives). Deliberately NOT re-filtered by
 * `isAllowedStoreField` on the way in -- the sidecar's own emitter already filtered the
 * payload on the way out (plan 29-06); a second gate here would be redundant, not safer.
 *
 * Attached LAZILY, on first `registerStore()` call, so this module never calls Tauri's
 * `listen()` outside a real Tauri webview (this module is also reached, inertly, from
 * non-Tauri bundles via `misc.ts`).
 */
function ensureChangeListenerAttached(): void {
  if (changeListenerAttached) return
  changeListenerAttached = true

  listen(STORE_CHANGED_CHANNEL, (...args: unknown[]) => {
    const payload = args[0] as StoreChangedPayload | undefined
    if (!payload) return
    const { store, invalidated } = payload
    // Phase 85 (85-17): a push the snapshot already reflects (or a newer state replaced) is dropped
    // before it can be applied, buffered or trigger a re-fetch.
    const stale = isStalePush(payload)
    traceStorePush(payload, stale)
    if (stale) return
    noteRev(store, payload.rev)
    changesDuringSnapshot?.push(payload)
    if (!snapshot[store]) snapshot[store] = {}

    // A whole-store change (`store.clear()`, or a `CacheStore.commit()` replacing the
    // store object wholesale) carries no meaningful `key`. Patching a field would be
    // wrong in both directions: it cannot express the REMOVALS a clear/commit performs,
    // so stale keys would survive in the snapshot for the life of the window. Drop the
    // store from `hydrated` and re-fetch instead — `hydrateStore` REPLACES rather than
    // merges (WR-07), which is exactly the semantics a bulk change needs.
    //
    // This is the ONLY place `hydrated` is removed from. Without it the set is
    // append-only, which is precisely how a hydrated store became permanently frozen
    // against sidecar writes (see .planning/debug/gog-login-ui-never-updates.md).
    //
    // A fetch already in flight began BEFORE this invalidation, so it is not reused: the
    // epoch bump makes it discard its result, and a fresh fetch starts once it settles.
    if (invalidated) {
      hydrated.delete(store)
      invalidationEpoch.set(store, (invalidationEpoch.get(store) ?? 0) + 1)
      const running = inflight.get(store)
      if (running) {
        const next = running.then(() => hydrateStore(store))
        queuedRefetch.set(store, next)
        void next.finally(() => {
          if (queuedRefetch.get(store) === next) queuedRefetch.delete(store)
        })
      } else {
        void hydrateStore(store)
      }
      return
    }

    applyFieldChange(snapshot[store], payload)
    changesDuringFetch.get(store)?.push(payload)
    notifyStoreListeners(store)
  })
}

/**
 * Renderer-side subscribers to "this store's snapshot just changed" (review 261027-jjz
 * WR-05). Before this, a renderer component could only learn of a sidecar write through
 * some unrelated push that happened to follow it -- the Library's Last-played sort re-read
 * `timestampStore` on `recentGamesChanged`, which the backend sends after the
 * `lastPlayed` write but over a separate push with no ordering guarantee against the
 * `STORE_CHANGED_CHANNEL` frame that patches the snapshot. A listener here fires AFTER the
 * snapshot reflects the change, so a read inside it can never see the pre-change value.
 */
const storeListeners = new Map<string, Set<() => void>>()

function notifyStoreListeners(storeName: string): void {
  const listeners = storeListeners.get(storeName)
  if (!listeners) return
  for (const listener of [...listeners]) {
    // One throwing subscriber must not starve the others, nor escape into the shared
    // push handler (SEAM Invariant B).
    try {
      listener()
    } catch (error) {
      console.error(`onStoreChanged: listener for "${storeName}" threw`, error)
    }
  }
}

/**
 * Calls `callback` (with no arguments; re-read through the snapshot) every time
 * `storeName`'s renderer snapshot changes: after a `STORE_CHANGED_CHANNEL` field patch, and
 * after a successful (re-)hydrate -- which covers both a lazy store's first fetch and the
 * re-fetch an `invalidated` push starts. Returns an unsubscribe function.
 */
export function onStoreChanged(storeName: string, callback: () => void): () => void {
  let listeners = storeListeners.get(storeName)
  if (!listeners) {
    listeners = new Set()
    storeListeners.set(storeName, listeners)
  }
  listeners.add(callback)
  return () => {
    listeners.delete(callback)
  }
}

function applyFieldChange(target: Record<string, unknown>, change: StoreChangedPayload): void {
  // CR-03: the echo must patch the snapshot through the SAME nested path helpers
  // the read side uses, otherwise it re-creates the flat/nested mismatch it exists
  // to repair.
  if (change.deleted) {
    deleteAtPath(target, change.key)
  } else {
    setAtPath(target, change.key, change.value)
  }
}

/**
 * Registers a store name so snapshotGet/snapshotHas know to look for it (mirrors
 * misc.ts's storeNew), and forwards the registration to the sidecar over
 * `STORE_NEW_CHANNEL` with the caller's construction `options`, so the sidecar can build
 * a matching instance there. Registration ALONE must not mark the store hydrated -- doing
 * so would permanently defeat D-04's lazy-miss fallback for any lazy store, since
 * `hydrated` is the only gate that fallback checks.
 */
export function registerStore(storeName: string, options?: Record<string, unknown>): void {
  ensureChangeListenerAttached()
  if (!snapshot[storeName]) {
    snapshot[storeName] = {}
  }
  send(STORE_NEW_CHANNEL, [storeName, options])
}

/**
 * Calls the `SIDECAR_STORE_SNAPSHOT` Tauri command once and fills the in-memory snapshot
 * map, marking every store name present in the result as hydrated (D-03). Must be
 * awaited before React mounts (index.tsx) -- the Steam login-gate (`authState.readInitialAuth`)
 * and the CacheStore reads (the library store's `readInitial*`) read synchronously during
 * `initStateSubscriptions`. This is the EAGER tier -- `BOOT_SET_STORES`
 * (src/common/types/storePolicy.ts). Anything not in that set is a lazy store, hydrated
 * on demand by `hydrateStore()` below.
 *
 * A store whose snapshot raced an `invalidated` push is left to the re-fetch that push started, and
 * this function waits for that re-fetch (D-WR-03) so the store is populated and `hydrated` when
 * boot goes on to mount. The wait is bounded by `BOOT_REFETCH_WAIT_MS`: a re-fetch that never
 * answers must not hold the first paint, so past the bound boot proceeds and the store takes the
 * lazy-miss path until the re-fetch lands.
 */
export async function hydrateStoreSnapshot(): Promise<void> {
  const buffered: StoreChangedPayload[] = []
  changesDuringSnapshot = buffered
  let result: StoreSnapshot
  try {
    result = await tauriInvoke<StoreSnapshot>(SIDECAR_STORE_SNAPSHOT)
  } finally {
    changesDuringSnapshot = null
  }
  // Phase 85 (85-16): the Rust snapshot carries each store's rev under STORE_REV_KEY, which can
  // never be a store name. 85-17: each rev seeds that store's stale-push guard.
  const revs: Record<string, unknown> = result?.[STORE_REV_KEY] ?? {}
  const deferredToRefetch: string[] = []
  for (const [storeName, values] of Object.entries(result ?? {})) {
    if (storeName === STORE_REV_KEY) continue
    const readRev = typeof revs[storeName] === 'number' ? revs[storeName] : undefined
    // An `invalidated` push that raced the snapshot and is newer than the rev it was read at left
    // the store to the re-fetch it started: this snapshot predates the bulk change, so it must neither
    // overwrite what that fetch returned nor mark the store hydrated (C-WR-06).
    if (buffered.some((change) => change.store === storeName && change.invalidated && newerThanRead(change, readRev))) {
      deferredToRefetch.push(storeName)
      continue
    }
    // WR-07: REPLACE, do not merge. See `hydrateStore` below for the rationale. A push that
    // arrived while the snapshot was in flight and is newer than the rev it was read at is
    // replayed over it, as a fetch does.
    const fresh = { ...values }
    for (const change of buffered) {
      if (change.store === storeName && !change.invalidated && newerThanRead(change, readRev)) {
        applyFieldChange(fresh, change)
      }
    }
    snapshot[storeName] = fresh
    noteRev(storeName, readRev)
    hydrated.add(storeName)
  }
  if (deferredToRefetch.length > 0) await settleRefetches(deferredToRefetch)
}

/**
 * How long `hydrateStoreSnapshot` waits for the re-fetches it deferred to (D-WR-03). Boot must not
 * hang on a re-fetch that never answers.
 */
const BOOT_REFETCH_WAIT_MS = 5000

/**
 * Resolves once no re-fetch is in flight for any of `stores`, or after `BOOT_REFETCH_WAIT_MS`,
 * whichever is first. Never rejects: `hydrateStore` catches its own fetch failure. An invalidation
 * that arrives while a fetch runs queues another behind it (see the change listener), so each store
 * is followed until `inflight` is empty rather than awaited once.
 */
async function settleRefetches(stores: string[]): Promise<void> {
  const drained = Promise.all(
    stores.map(async (storeName) => {
      // A queued re-fetch is awaited before `inflight` is read: the waiter's own continuation on a
      // settled fetch runs before the queued `hydrateStore` has started, so `inflight` alone can look
      // empty while a second fetch is about to begin (E-WR-01).
      for (
        let task = queuedRefetch.get(storeName) ?? inflight.get(storeName);
        task;
        task = queuedRefetch.get(storeName) ?? inflight.get(storeName)
      ) {
        await task
      }
    })
  )
  let timer: ReturnType<typeof setTimeout> | undefined
  const bound = new Promise<void>((resolve) => {
    timer = setTimeout(resolve, BOOT_REFETCH_WAIT_MS)
  })
  try {
    await Promise.race([drained, bound])
  } finally {
    clearTimeout(timer)
  }
}

/**
 * D-03: lazy per-store hydrate. Fetches one `LAZY_STORES` store's filtered snapshot on
 * demand via `STORE_FETCH_CHANNEL` (ridden over the existing `SIDECAR_INVOKE` command --
 * no new Tauri command required) and merges it into the in-memory snapshot. De-dupes
 * concurrent callers for the same store through `inflight`. A rejecting fetch is caught
 * and logged, NEVER rethrown -- SEAM Invariant B: a throw here (this is fired with `void`
 * from a synchronous read) can blank the window, the same failure class as the 27-05
 * boot-time crash.
 */
// Not exported: used only within this module (ts-prune / `pnpm find-deadcode`
// flagged the previously-exported form as a used-in-module finding -- no
// external consumer references it anywhere in the repo).
async function hydrateStore(storeName: string): Promise<void> {
  const existing = inflight.get(storeName)
  if (existing) return existing

  const epoch = invalidationEpoch.get(storeName) ?? 0
  const buffered: StoreChangedPayload[] = []
  changesDuringFetch.set(storeName, buffered)

  const task = (async () => {
    let readRev: number | undefined
    let replyKeys = 0
    try {
      // Phase 85 (85-16): the Rust shell answers `{ values, rev? }`; the values are wrapped
      // because a `'*'` store's top-level keys are arbitrary strings and a `rev` sibling could
      // collide with one. `rev` is read by the stale-push guard (85-17).
      const reply = await invoke<{ values?: Record<string, unknown>; rev?: number }>(STORE_FETCH_CHANNEL, [storeName])
      const result = reply?.values
      readRev = typeof reply?.rev === 'number' ? reply.rev : undefined
      replyKeys = Object.keys(result ?? {}).length
      if ((invalidationEpoch.get(storeName) ?? 0) !== epoch) {
        // Invalidated while in flight: this result may predate the bulk change. The
        // invalidation handler has queued a fresh fetch behind this one.
        traceStoreRefetch(storeName, readRev, replyKeys, 'discarded')
        return
      }
      // WR-07 (Phase 29 code review): REPLACE the store's snapshot wholesale rather
      // than merging into it. Merging meant a key removed on disk -- by the backend, a
      // migration, or `store.clear()` -- stayed in the renderer's copy for the life of
      // the window, and `snapshotGet` kept returning the stale value in preference to
      // the caller's default. That also defeated the self-heal the D-06 change listener
      // is supposed to guarantee for backend-side deletions. The sidecar's filtered
      // payload is authoritative for the store it names.
      const fresh = { ...(result ?? {}) }
      // 85-17: a change buffered during the fetch is replayed only when it is newer than the rev the
      // fetch read at (a rev-less one always is, as before).
      for (const change of buffered) {
        if (newerThanRead(change, readRev)) applyFieldChange(fresh, change)
      }
      snapshot[storeName] = fresh
      noteRev(storeName, readRev)
      hydrated.add(storeName)
      traceStoreRefetch(storeName, readRev, replyKeys, 'applied')
      notifyStoreListeners(storeName)
    } catch (error) {
      traceStoreRefetch(storeName, readRev, replyKeys, 'failed')
      console.error(
        `hydrateStore: fetch of "${storeName}" failed; leaving the snapshot degraded ` + 'for this store',
        error
      )
    } finally {
      changesDuringFetch.delete(storeName)
      inflight.delete(storeName)
    }
  })()

  inflight.set(storeName, task)
  return task
}

function getAtPath(obj: Record<string, unknown> | undefined, key: string): unknown {
  if (!obj) return undefined
  // CR-01: never traverse a prototype-chain segment, even on a read.
  if (!isSafeKeyPath(key)) return undefined
  // electron-store dot-notation parity (misc.ts's storeGet supports subpaths).
  return key.split('.').reduce<unknown>((acc, segment) => {
    if (acc && typeof acc === 'object') {
      return (acc as Record<string, unknown>)[segment]
    }
    return undefined
  }, obj)
}

/**
 * CR-03 (Phase 29 code review): the WRITE side must be the exact inverse of `getAtPath`
 * above. It was not — `snapshotSet` did a FLAT `snapshot[storeName][key] = value` while
 * every read resolved the key through `key.split('.')`. Shipped call sites that write
 * dot keys (`configStore.set('games.hidden'|'games.favourites'|'games.customCategories', …)`
 * in `libraryState`, and every frontend `CacheStore.set()`, which writes a
 * `` `__timestamp.${key}` `` entry) therefore read back the PRE-write hydrated value for
 * the rest of the session: a hidden game un-hid itself, and a freshly written cache
 * entry could never be read back in-session. Only a restart repaired it, because the
 * sidecar's store does split on dots, so disk was always correct.
 *
 * Carries CR-01's disallowed-segment guard (single-sourced from `storePolicy`) so the
 * renderer snapshot cannot be prototype-polluted either.
 */
function setAtPath(obj: Record<string, unknown>, key: string, value: unknown): void {
  if (!isSafeKeyPath(key)) return
  const segments = key.split('.')
  const last = segments.pop() as string
  let cursor = obj
  for (const segment of segments) {
    const next = cursor[segment]
    if (typeof next !== 'object' || next === null) {
      cursor[segment] = {}
    }
    cursor = cursor[segment] as Record<string, unknown>
  }
  cursor[last] = value
}

function deleteAtPath(obj: Record<string, unknown>, key: string): void {
  if (!isSafeKeyPath(key)) return
  const segments = key.split('.')
  const last = segments.pop() as string
  let cursor: Record<string, unknown> | undefined = obj
  for (const segment of segments) {
    if (!cursor || typeof cursor[segment] !== 'object' || cursor[segment] === null) {
      return
    }
    cursor = cursor[segment] as Record<string, unknown>
  }
  if (cursor) delete cursor[last]
}

/**
 * D-04: records+warns at most once per store+key pair that a lazy miss occurred, and
 * kicks off (never awaits) the self-correcting hydrate.
 */
function reportLazyMiss(storeName: string, key: string, forCall: string): void {
  const missKey = `${storeName}.${key}`
  if (!lazyMissWarned.has(missKey)) {
    lazyMissWarned.add(missKey)
    console.warn(
      `${STORE_LAZY_MISS_MARKER} ${forCall}("${storeName}", "${key}") missed an ` +
        'un-hydrated store; returning the caller default and hydrating asynchronously'
    )
  }
  void hydrateStore(storeName)
}

/**
 * Hydrates `storeName` if it is not already, and resolves with whether it now IS hydrated.
 * A lazy store's first synchronous read returns the caller default and only kicks off a
 * background fetch; a caller that must not act on that miss awaits this first and reads
 * only on `true`. `false` means the fetch failed (`hydrateStore` logs and swallows the
 * error) or was discarded by an invalidation: reading then would hit the lazy-miss path
 * once per key, so retry later instead. Never rejects, and de-dupes with any in-flight
 * fetch.
 */
export async function ensureStoreHydrated(storeName: string): Promise<boolean> {
  if (!hydrated.has(storeName)) await hydrateStore(storeName)
  return hydrated.has(storeName)
}

/**
 * Synchronous read from the in-memory snapshot (D-03: boot-set stores are populated by
 * `hydrateStoreSnapshot()`, lazy stores by `hydrateStore()` on first miss).
 *
 * D-08: gates on `isAllowedStoreField` -- the TAURI path's fail-closed ALLOW-list
 * (src/common/types/storePolicy.ts), replacing the module's former local hardcoded
 * secret-key deny-list. Phase 35 plan 16 converged `src/preload/api/misc.ts`'s
 * `storeGet` onto this same allow-list (it used to carry its own, deliberately
 * divergent, Electron-only deny-list until the Electron cutover -- see that file's
 * own D-08 comment for the convergence history and the Phase 28 D-11 precedent this
 * followed).
 *
 * D-04: a synchronous read of a NOT-YET-HYDRATED store returns `defaultValue` rather
 * than throwing or blocking (SEAM Invariant B) -- logs one greppable
 * `STORE_LAZY_MISS_MARKER` warning per store+key pair, fires an async `hydrateStore()`
 * so the NEXT read is correct, and never throws. This is an accepted risk: it admits a
 * silently-wrong first read that self-corrects, which is only diagnosable because the
 * marker is distinct and greppable -- modelled on `UNPORTED_CHANNEL_MARKER`, and
 * deliberately NOT folded into generic logging.
 */
export function snapshotGet(storeName: string, key: string, defaultValue?: unknown): unknown {
  if (!isAllowedStoreField(storeName, key)) {
    console.warn(
      `snapshotGet: blocked read of "${key}" from "${storeName}" -- not in the Tauri ` + 'store-field allow-list'
    )
    return undefined
  }

  const value = getAtPath(snapshot[storeName], key)
  if (value === undefined && !hydrated.has(storeName)) {
    reportLazyMiss(storeName, key, 'snapshotGet')
    return defaultValue
  }

  return value === undefined ? defaultValue : value
}

/** Synchronous has-check from the in-memory snapshot -- same D-04/D-08 gating as `snapshotGet`. */
export function snapshotHas(storeName: string, key: string): boolean {
  if (!isAllowedStoreField(storeName, key)) return false

  const found = getAtPath(snapshot[storeName], key) !== undefined
  if (!found && !hydrated.has(storeName)) {
    reportLazyMiss(storeName, key, 'snapshotHas')
    return false
  }

  return found
}

/**
 * WR-03 (Phase 29 code review): the write pair must be gated by the SAME allow-list as
 * `snapshotGet`/`snapshotHas`. Ungated, a write to a non-allow-listed field updated the
 * renderer's snapshot optimistically, was rejected by sidecar guard (c) with a stderr
 * line the renderer never sees, and the UI then showed a saved value that was not on
 * disk until restart — 29-RESEARCH Pitfall 1 reproduced in a new location, and silent
 * data loss for any future `StoreStructure` field added without a matching
 * `STORE_ALLOWLIST` entry. Rejection now warns in the RENDERER, where the caller is.
 */
function rejectSnapshotWrite(forCall: string, storeName: string, key: string): void {
  console.warn(
    `${forCall}: blocked write of "${key}" to "${storeName}" -- not in the Tauri ` +
      'store-field allow-list; the sidecar would reject it, so the local snapshot is ' +
      'deliberately NOT updated optimistically'
  )
}

/**
 * Optimistically updates the local snapshot (so an immediate synchronous read after a set
 * observes it, electron-store parity) and forwards the write to the sidecar asynchronously.
 */
export function snapshotSet(storeName: string, key: string, value?: unknown): void {
  // WR-04: the WRITE predicate, strictly narrower than the read predicate.
  if (!isWritableStoreField(storeName, key)) {
    rejectSnapshotWrite('snapshotSet', storeName, key)
    return
  }
  if (!snapshot[storeName]) snapshot[storeName] = {}
  // CR-03: nested write, mirroring `getAtPath`'s nested read.
  setAtPath(snapshot[storeName], key, value)
  send(STORE_SET_CHANNEL, [storeName, key, value])
}

/**
 * Confirmed counterpart of `snapshotSet`: resolves `true` only after the sidecar reports the
 * write was persisted, and `false` when it refused it (not allow-listed, unsafe key path,
 * unknown or read-only store, a throwing write) or the invoke itself failed. The local
 * snapshot is written ONLY on a `true` result, never optimistically, so a refused write leaves
 * the renderer showing exactly what is on disk (Phase 64 plan 03).
 */
export async function snapshotSetChecked(storeName: string, key: string, value?: unknown): Promise<boolean> {
  // WR-04: the WRITE predicate, strictly narrower than the read predicate.
  if (!isWritableStoreField(storeName, key)) {
    rejectSnapshotWrite('snapshotSetChecked', storeName, key)
    return false
  }
  let persisted: unknown
  try {
    persisted = await invoke<boolean>(STORE_SET_CHECKED_CHANNEL, [storeName, key, value])
  } catch {
    return false
  }
  if (persisted !== true) return false
  if (!snapshot[storeName]) snapshot[storeName] = {}
  // CR-03: nested write, mirroring `getAtPath`'s nested read.
  setAtPath(snapshot[storeName], key, value)
  return true
}

/** Deletes locally and forwards the delete to the sidecar asynchronously. */
export function snapshotDelete(storeName: string, key: string): void {
  // WR-04: the WRITE predicate, strictly narrower than the read predicate.
  if (!isWritableStoreField(storeName, key)) {
    rejectSnapshotWrite('snapshotDelete', storeName, key)
    return
  }
  // CR-03: nested delete, mirroring `getAtPath`'s nested read.
  if (snapshot[storeName]) deleteAtPath(snapshot[storeName], key)
  send(STORE_DELETE_CHANNEL, [storeName, key])
}
