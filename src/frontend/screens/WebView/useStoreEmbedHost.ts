import { useCallback, useEffect, useRef, useState } from 'react'

import { useStoreEmbedSuppressed } from 'frontend/components/UI/NavShell/StoreEmbedSuppressionContext'
import { resolveStoreForUrl, isEmbeddableOrigin } from './storeEmbedOrigins'
import {
  armForUrl,
  isStoreExitStoreKey,
  type StoreExitStoreKey
} from './storeExitRefresh'
import { readWebviewZoomFactor, scaleRectForZoom } from './storeEmbedZoom'

// Dispatched on `window` by `applyFramelessDecorations` (`src/preload/api/tauriWindowChrome.ts`,
// which cannot import from frontend/ -- keep the two string literals identical).
const TITLEBAR_STYLE_APPLIED_EVENT = 'gamelib-titlebar-style-applied'

/**
 * The hook instance that currently owns the shared native embed, or null once the route has been
 * left. Module-level because a route leave unmounts the hook and a late `storeEmbedOpen`
 * resolution from that dead instance must still be able to tell whether a NEWER instance has
 * since taken the embed over (a fast Stores -> Library -> Stores bounce) before it hides anything.
 */
let activeEmbedOwner: symbol | null = null

/**
 * Store embed host hook (Phase 40 Plan 08, D-18/D-19/D-20/D-21, REQ-40-02/REQ-40-03).
 *
 * Under the retired Electron `<webview>` model the element was IN the document and CSS laid it
 * out. Under `Window::add_child` (spike 016-018) the embed is a native subview the DOM cannot
 * contain, only describe the position of. This hook is that description: it owns the ONE thing
 * that makes the inversion work (bounds sync, T-40-08-03/T-40-08-01) plus the three things a
 * long-lived native subview needs that a DOM element gets for free (open/re-point, a
 * hide-not-close route lifecycle, and hiding under app-UI suppression).
 *
 * SINGLE GEOMETRY ORACLE (D-18, spike 017): the interactive spike panel's own `ResizeObserver`
 * silently overrode a scripted run's bounds with zero error — a second writer always wins
 * silently, so the only defence is structural, not a runtime check. This hook contains the ONE
 * `storeEmbedSetBounds` call site in the entire renderer (T-40-08-03), fed by nothing but
 * `slot.getBoundingClientRect()`. There is no fallback rect anywhere in this file: a missing slot
 * element sends nothing at all and only logs.
 *
 * The rect's ONLY source is still that one call. Each field is then converted from CSS px to the
 * logical px Rust positions in, by multiplying by the applied webview zoom (`--webview-zoom`,
 * quick 261012-gn8 / W8; spike 017's 1:1 mapping was measured at zoom 1). That factor is a UNIT
 * CONVERSION, not a geometry source: it never supplies, substitutes or defaults a rect. Computing
 * the rect itself from `window.innerWidth/innerHeight`, a CSS custom property, or a parent
 * element's box would still be the second writer wearing a disguise that D-18 forbids.
 */

// Spike 017's measured bounds-sync interval (`tauri-embedded-store-browser.md`, "Bounds sync"
// section: "ResizeObserver on the slot div, debounced ~40 ms"). Named so a future retune is a
// one-line diff against a comment, not a search for a buried magic number.
//
// This is a THROTTLE interval, not a debounce delay -- see `scheduleFlush` below. The distinction
// is not cosmetic: it is the difference between an embed that tracks a live window drag and one
// that visibly lags it (plan 40-11 live gate, Item 3, 2026-09-05).
const BOUNDS_SYNC_INTERVAL_MS = 40

// Drain cadence for Rust's in-embed navigation queue (GAP-D, D-22, REQ-40-06). This is the ONE
// thing standing between an in-embed link click and the chrome: Rust's `on_page_load` queues a
// navigation state and emits nothing, so if nobody drains, `canGoBack` stays false forever and
// the host label stays frozen on the START URL's host.
//
// 250 ms, not the 40 ms above. The two intervals answer different questions. Bounds sync tracks
// a CONTINUOUS gesture (a window drag) where a human eye reads any lag as jank, so it must be
// near frame rate. This one waits on a page load -- already hundreds of milliseconds of network
// -- and its output is a button's enabled state and a text label, neither of which a user can
// perceive arriving a quarter-second late. Polling it at 40 ms would multiply the embed's IPC
// round-trips for no perceivable gain.
const NAV_POLL_INTERVAL_MS = 250

// Derived from the real IPC return type rather than re-declared here, so this file cannot drift
// from `common/types/ipc.ts` the way the four nav methods' types already had (Rule 1 fix, this
// plan's SUMMARY) — if that type changes again, this one follows it instead of going stale next
// to it.
type StoreEmbedNavCallResult = Awaited<
  ReturnType<typeof window.api.storeEmbedBack>
>
type StoreEmbedNavState = Extract<
  StoreEmbedNavCallResult,
  { status: 'ok' }
>['navState']

/**
 * Display-only host derivation for the hook's OWN initial state, before any real navigation
 * event has arrived from the Rust history stack. Mirrors `StoreEmbedControls`'s own
 * `parseDisplayUrl` fail-soft shape (empty string, never a thrown error) — duplicated rather than
 * imported because that component's parser is private to its display concerns, not a shared
 * utility, and this hook needs only the host, not the insecure-scheme flag.
 */
function deriveInitialHost(url: string): string {
  try {
    return new URL(url).host
  } catch {
    return ''
  }
}

/**
 * Which native surface `store_embed_open` routes `storeKey` to (Phase 50 D-02): on macOS the
 * Epic key goes to the raw `WKWebView` subview (`macos_epic_embed.rs`), every other key -- and
 * every key on every other platform -- to the Tauri-managed child webview. Mirrors Rust's
 * `macos_epic_embed::surface_for_store_key` plus its `#[cfg(target_os = "macos")]` gate.
 */
type StoreEmbedSurface = 'epic' | 'tauri'

function embedSurfaceFor(
  storeKey: string,
  platform: string
): StoreEmbedSurface {
  return storeKey === 'epic' && platform === 'darwin' ? 'epic' : 'tauri'
}

/**
 * Phase 50 D-04 (review finding 9): the resolved sign-in state each store's page was last
 * loaded or shown under, keyed by storeKey. MODULE-level, not a per-mount ref, because the real
 * sign-in path unmounts this hook: from /store/epic the user goes to /login (the `WebView`
 * unmounts, the embed is only hidden, D-21), signs in, and comes back to a fresh mount. A
 * per-mount ref was re-seeded by that remount's own open, so the change was never seen, while
 * Rust's warm open saw the same URL and did not navigate -- the signed-out header stayed. The
 * hook only ever stores the RESOLVED four-value state here, never a cookie (Phase 40 D-16).
 */
const signInStateAtLoadByStore = new Map<string, string>()

/**
 * Records `signInState` as `storeKey`'s new baseline and reports whether it differs from a
 * PREVIOUS baseline. The first record for a store reports no change: a first load is fresh by
 * definition, so it is a baseline, never a reload.
 */
function recordSignInBaseline(storeKey: string, signInState: string): boolean {
  const previous = signInStateAtLoadByStore.get(storeKey)
  signInStateAtLoadByStore.set(storeKey, signInState)
  return previous !== undefined && previous !== signInState
}

/** Test seam: the baseline outlives every mount by design, so each test starts from empty. */
export function resetStoreEmbedSignInBaselines(): void {
  signInStateAtLoadByStore.clear()
}

function logNavCallFailure(label: string, error: unknown): void {
  window.api.logInfo(`[useStoreEmbedHost] ${label} threw: ${String(error)}`)
}

// Not exported: used only within this module (ts-prune / `pnpm find-deadcode`
// flagged the previously-exported form as a used-in-module finding -- there
// is no external consumer, so the export served no purpose).
interface UseStoreEmbedHostOptions {
  /** The route's resolved start URL (from `WebView/index.tsx`'s existing `urls` map/session restore). */
  startUrl: string
  /** Which store the caller is opening (e.g. `'steam'`) — bookkeeping only, per `storeEmbedSeam.open`'s own doc comment. */
  storeKey: string
  /**
   * The store's home page (quick 261031), forwarded on every open. Rust seeds it beneath a
   * first open at a remembered page, so Back from that page reaches the store home. Undefined
   * for the wiki.
   */
  homeUrl?: string
  /**
   * True while the route currently rendering this hook is a store/wiki route. Guards the
   * suppression-release transition (T-40-08-02): a suppression released after the user has
   * already navigated away must not resurrect the embed on whatever screen they landed on next.
   */
  isStoreRoute: boolean
  /**
   * The slot div currently attached, or null while the route renders none -- the single geometry
   * oracle. Read, never written, by this hook. `index.tsx`'s callback ref sets it on EVERY attach
   * and detach, so its IDENTITY is what keys the open/bounds effect below.
   *
   * Some routes (deep-link/platform/Epic early returns in `index.tsx`) render no slot div at all,
   * so (CR-02) a cold start on one of those must not strand the effect at a no-op: the effect
   * re-arms when the slot arrives. And (quick 260930 Linux dead-resize) the slot is ALSO replaced
   * by a brand-new element when the same mounted `WebView` goes GOG -> Epic -> GOG (`store/:store`
   * is one route, so nothing remounts): a hook keyed on "has a slot ever attached" would keep its
   * ResizeObserver, `resize`/`scroll` listeners and `flush()` bound to the DETACHED element, whose
   * rect is all zero, and the embed would never follow a window resize again.
   */
  slotNode: HTMLDivElement | null
  /**
   * `window.platform` (Phase 50 Plan 01) — threaded into `isEmbeddableOrigin` below so the
   * CR-01/D-05 refused-target guard reflects the (store, platform) embeddability pair rather
   * than a single store-wide flag. Required, not defaulted: every caller already resolves this
   * from the same `useUiState` `platform` value `index.tsx` itself reads before rendering this hook.
   */
  platform: string
  /**
   * Phase 50 Plan 05 (D-04): the resolved four-value Epic sign-in state -- `resolveSignInState`
   * applied to `collectSignInInputs(...)`'s `legendary` entry in `index.tsx`. This hook receives
   * only the RESOLVED value, never a persisted expiry flag and never a cookie (Phase 40 D-16):
   * `src/common/signInState.ts` is the one place the underlying rule table is written, and this
   * hook's only use of the value is a single auth-triggered reload on return to the Epic surface
   * (D-04) -- see `signInStateAtLoadByStore` above.
   */
  signInState: string
  /**
   * Quick 261030-qqh (Steam), generalised by 261030-ts4 to Epic, GOG and Amazon: called with the
   * PREVIOUS storeKey when the user leaves a store session in which the main frame loaded a page
   * that store's purchase-intent predicate accepts (route leave or a switch to another store).
   * Never on app teardown, never on suppression. Optional: omitting it changes no behaviour.
   */
  onStoreExit?: (storeKey: StoreExitStoreKey) => void
}

export interface StoreEmbedHostState {
  currentUrl: string
  host: string
  canGoBack: boolean
  canGoForward: boolean
  /**
   * Phase 50 Plan 05 (D-07/D-08/D-11): mirrors Rust's load-timeout monitor (Plan 02), surfaced
   * through this hook's existing drain -- see the derivation below for why no new state slot or
   * poll loop was needed. Quick 261120-8i5: on the Tauri embed it mirrors
   * `STORE_EMBED_LOAD_TIMEOUT`, raised in the Rust drain and cleared by any later Finished.
   */
  loadTimedOut: boolean
  /**
   * Phase 50 Plan 05 (D-10/D-11): mirrors Rust's Cloudflare-challenge detection (Plan 02),
   * surfaced through the same drain.
   */
  challenged: boolean
  /**
   * Phase 50 Plan 05 (D-14): a fresh, distinct value each time a NEW blocked-launcher-scheme
   * attempt is observed (never on the first-ever drain, which only seeds the baseline); `null`
   * until the first notice fires. See the baseline-tracking effect below for the monotonic-
   * counter reasoning.
   */
  launcherSchemeBlockedAt: number | null
  onBack: () => void
  onForward: () => void
  onReload: () => void
  onNavigate: (url: string) => void
  /**
   * Phase 50 Plan 05 (D-10/D-11): retry for `reason="epic-challenged"` only -- navigates the
   * live embed back to the route's start URL (never the current url: a challenge can leave the
   * embed sitting on Cloudflare's own interstitial) and re-shows it.
   */
  onTryAgain: () => void
}

export function useStoreEmbedHost({
  slotNode,
  startUrl,
  storeKey,
  homeUrl,
  isStoreRoute,
  platform,
  signInState,
  onStoreExit
}: UseStoreEmbedHostOptions): StoreEmbedHostState {
  // Quick 261030-qqh: latest values for closures that outlive a render (the `[]`-deps drain and
  // the firing cleanup below).
  const onStoreExitRef = useRef(onStoreExit)
  onStoreExitRef.current = onStoreExit
  const storeKeyRef = useRef(storeKey)
  storeKeyRef.current = storeKey
  const startUrlRef = useRef(startUrl)
  startUrlRef.current = startUrl
  // Quick 261030-ts4: the macOS raw Epic WKWebView feeds this same drain
  // (main.rs `store_embed_take_nav_events` returns `macos_epic_embed::take_nav_events()` when
  // selected), so no Epic-specific arming branch is needed.
  const purchaseIntentArmedRef = useRef(false)
  const noteVisitedUrl = (url: string) => {
    purchaseIntentArmedRef.current = armForUrl(
      storeKeyRef.current,
      url,
      purchaseIntentArmedRef.current,
      'nav',
      (line) => window.api.logInfo(line)
    )
  }
  const noteVisitedUrlRef = useRef(noteVisitedUrl)
  noteVisitedUrlRef.current = noteVisitedUrl
  const [navState, setNavState] = useState<StoreEmbedNavState>(() => ({
    url: startUrl,
    host: deriveInitialHost(startUrl),
    canGoBack: false,
    canGoForward: false
  }))

  // D-22: `canGoBack`/`canGoForward` are FIELDS pushed by the Rust history stack, never a
  // synchronous query — this is the one place that state lands, from whichever call resolved it.
  const applyNavResult = useCallback((result: StoreEmbedNavCallResult) => {
    if (result.status === 'ok') {
      noteVisitedUrlRef.current(result.navState.url)
      setNavState(result.navState)
      return
    }
    // T-40-08-05: tolerate an absent/erroring embed by leaving the last-known state in place
    // rather than throwing into the render path — the handle dies with the webview (planning
    // finding 5), so a failed nav call is a normal condition, not a bug to surface as a crash.
    window.api.logInfo(
      `[useStoreEmbedHost] navigation call resolved with status=error error=${result.error}`
    )
  }, [])

  // Phase 50 Plan 05 (D-04): gates the auth-triggered reload below to the Epic surface only, so
  // the Tauri-embed stores keep their current instant-return semantics unchanged. Derived from
  // the same two params `index.tsx`'s own (duplicate, render-condition) `isEpicSurface` uses --
  // no new option is threaded in for it.
  const isEpicSurface = embedSurfaceFor(storeKey, platform) === 'epic'

  // ── EPIC NAV-SIGNAL SURFACING (Phase 50 Plan 05, D-07/D-10/D-11/D-14) ──────────────────────
  //
  // Plan 02 (Rust) emits three new OPTIONAL `StoreEmbedNavEvent` fields on an `'epic'` surface
  // only -- REQUIRED there. `challenged` and `blockedLauncherSchemeCount` are FORBIDDEN
  // everywhere else (`coerceNavState` enforces this in `storeEmbedFlowRegistration.ts`);
  // `loadTimedOut` is OPTIONAL elsewhere (quick 261120-8i5: the Tauri embed's
  // `STORE_EMBED_LOAD_TIMEOUT` raise), so `?? false` below is a safe default rather than a
  // channel that could ever go dark on a store that actually emits it. `StoreEmbedNavState` is
  // structurally identical to the exported `StoreEmbedNavEvent` -- no new type declaration is
  // needed for either field, and the drain effect just below (unchanged) is the only thing that
  // ever writes `navState`, so these two plain derivations need no state slot of their own.
  const loadTimedOut = navState.loadTimedOut ?? false
  const challenged = navState.challenged ?? false

  // `blockedLauncherSchemeCount` is a MONOTONIC COUNTER, not a boolean, precisely because the
  // drain effect below applies only the LAST queued event per tick (GAP-D coalescing): a single
  // tick landing after several blocked `com.epicgames.launcher://` attempts would otherwise
  // report just one of them, or -- with a boolean that was already `true` -- none at all. Rust
  // increments the count every time its block fires; this hook's only job is noticing the count
  // MOVED, never reading its absolute value.
  const launcherSchemeBaselineRef = useRef<number | null>(null)
  const [launcherSchemeBlockedAt, setLauncherSchemeBlockedAt] = useState<
    number | null
  >(null)

  useEffect(() => {
    const count = navState.blockedLauncherSchemeCount
    if (count === undefined) return
    const baseline = launcherSchemeBaselineRef.current
    if (baseline === null) {
      // First-ever observed count: this is the pre-existing baseline (possibly a restored
      // session already above zero), not a new attempt -- seeding it here fires no notice
      // (D-14: one toast per attempt, never one at mount).
      launcherSchemeBaselineRef.current = count
      return
    }
    if (count > baseline) {
      launcherSchemeBaselineRef.current = count
      setLauncherSchemeBlockedAt(Date.now())
      return
    }
    if (count < baseline) {
      // The surface closed and reopened (a fresh Epic session starts its own count over) --
      // reseed silently. Nothing was blocked just now, so this is not a notice.
      launcherSchemeBaselineRef.current = count
    }
    // count === baseline: no-op, and effectively unreachable -- React never re-runs this effect
    // for an unchanged dependency value, so a coalesced drain re-reporting the same count never
    // even gets here. Left explicit anyway: the no-op IS the contract this property pins.
  }, [navState.blockedLauncherSchemeCount])

  // ── IN-EMBED NAVIGATION DRAIN (GAP-D, D-22, REQ-40-06) ─────────────────────────────────────
  //
  // The four callbacks at the bottom of this file learn about navigations the CHROME initiated,
  // from the return value of the call they themselves made. Nothing learns about the ones the
  // PAGE initiated -- a link clicked inside the embed -- because there is no handle in the
  // renderer to attach a `did-navigate` listener to, and (D-25, vendored-source-verified) no
  // native history API on the Rust side either. Rust's `on_page_load` Finished handler queues
  // the resulting state; this effect is the only thing that collects it.
  //
  // ANCHORED TO A SURVIVOR (the 013-015 rule). The interval belongs to THIS hook, which lives
  // in the main webview and outlives the embed. It holds no embed handle -- `storeEmbedTakeNavEvents`
  // drains a process-static queue in Rust. Rust reads the embed's live URL only after the embed
  // has finished loading a page (G-47-9) and returns the queue alone otherwise, so a drain issued
  // while the embed is hidden, closed, never opened or never loaded resolves empty rather than
  // erroring.
  useEffect(() => {
    let cancelled = false
    let inFlight = false

    const drain = () => {
      // A slow round-trip must not stack a second drain behind the first: two in flight would
      // race, and whichever resolved last would win with whichever half of the queue it got.
      if (inFlight) return
      inFlight = true
      window.api
        .storeEmbedTakeNavEvents()
        .then((events) => {
          if (cancelled) return
          // Superseded fields (url/host/canGoBack/canGoForward) take the LAST event in the
          // batch -- the earlier ones are intermediate states this drain already superseded, so
          // setting each in turn would render a burst of stale hosts. `loadTimedOut` is a
          // ONE-SHOT RAISE on Epic, not a superseded state, so it does not get the same treatment: if it
          // clears later in the SAME batch (G-50-16's live sequence -- raise, then the -999
          // failure, then the next provisional start, all landing inside one 250 ms poll
          // interval), applying only the last event would coalesce the raise away before the
          // renderer ever saw it. Merge it stickily across the whole batch instead, same spirit
          // as `blockedLauncherSchemeCount` just above being a counter rather than a flag for
          // exactly this coalescing reason. Strict `=== true` (not truthiness) so an Epic batch
          // with no raise latches nothing. The latch is Epic-only (quick 261120-8i5): the
          // Tauri embed's raise is queued immediately before the drain's take, so it is always
          // the LAST event of its batch and latest-wins is exact there -- which is also what
          // lets a late Finished's clear, landing in the same batch, clear the row.
          const latest = events[events.length - 1]
          if (!latest) return
          // Quick 261030-qqh: arm from EVERY event -- the coalescing above would otherwise
          // drop an app page followed by another load inside one tick.
          for (const event of events) noteVisitedUrlRef.current(event.url)
          const loadTimedOut = events.some(
            (event) => event.surface === 'epic' && event.loadTimedOut === true
          )
            ? true
            : latest.loadTimedOut
          setNavState({ ...latest, loadTimedOut })
        })
        .catch((error) => {
          logNavCallFailure('storeEmbedTakeNavEvents', error)
        })
        .finally(() => {
          inFlight = false
        })
    }

    const handle = setInterval(drain, NAV_POLL_INTERVAL_MS)
    return () => {
      cancelled = true
      clearInterval(handle)
    }
  }, [])

  // ── D-30 RESTORE PERSISTENCE — write on navigation, not on route entry ─────────────────────
  // This hook's own `navState` initializer (above) is a DISPLAY-ONLY derivation of `startUrl`,
  // not a navigation -- persisting it here on mount would write the caller's own resolved start
  // URL straight back to storage on every route entry, defeating "write on navigation, not on
  // route entry" (D-30's own wording) before a single real navigation ever happened.
  // `hasNavigatedRef` skips exactly that first effect run; every run after it corresponds to a
  // REAL change to `navState`, from either of the two writers above: `applyNavResult`
  // (back/forward/reload/navigate -- navigations the chrome initiated) or the drain effect
  // (in-embed link clicks -- navigations the page initiated). Before GAP-D was fixed the second
  // writer did not exist, so an in-embed click was never persisted; it is now.
  //
  // VALIDATED ON WRITE, against THIS route's own store (debug session
  // `linux-embed-gog-reload-loop-real-profile`). `navState.url` is whatever the embed's last
  // main-frame Finished reported, and that is not always a page of the route's own store:
  //   * a redirect chain's intermediate hop -- GOG's affiliate start URL goes
  //     `af.gog.com` -> `track.adtraction.com` -> `www.gog.com`, and the tracker interstitial IS
  //     reported as a Finished main-frame URL while it sits there;
  //   * a store switch -- this effect is keyed on `storeKey` too, so on GOG -> Epic -> GOG (one
  //     mounted `WebView`, `store/:store` is a single route) it re-runs with the NEW key but the
  //     PREVIOUS store's `navState.url`, and used to write the Epic URL under `last-url-gog`.
  // Persisting either poisoned the restore key: the read side in `index.tsx` throws such a value
  // away, so the next session's restore was lost, and (before that read was made once-per-entry)
  // the write/clear flip-flopped `startUrl` and drove a re-navigation loop. Writing only what the
  // read side would itself accept keeps the two halves of the restore agreeing on what a valid
  // value is -- both use `resolveStoreForUrl(url).key === storeKey`.
  const hasNavigatedRef = useRef(false)

  useEffect(() => {
    if (!hasNavigatedRef.current) {
      hasNavigatedRef.current = true
      return
    }
    const owner = resolveStoreForUrl(navState.url)
    if (owner === null || owner.key !== storeKey) return
    try {
      localStorage.setItem(`last-url-${storeKey}`, navState.url)
    } catch (error) {
      logNavCallFailure(`persisting last-url-${storeKey}`, error)
    }
  }, [navState.url, storeKey])

  // ── BOUNDS SYNC + OPEN — the single geometry oracle (D-18, T-40-08-01/03) ──────────────────
  const openedRef = useRef(false)
  // Set by the route-leave cleanup. Read by the open follow-up below (see there).
  const unmountedRef = useRef(false)
  // Declared here (CR-02), ABOVE this effect, because `flush()` below seeds it on a late open —
  // see the seed at the `!openedRef.current` branch. The start-url effect further down is the
  // effect that actually CONSUMES this ref; it still reads/writes it the same way it always has.
  const previousUrlRef = useRef<string | null>(null)
  // Phase 50 Plan 05 (D-04): the sign-in state baseline is `signInStateAtLoadByStore` (module
  // level, review finding 9). Recorded in `flush()`'s open branch below, next to
  // `previousUrlRef`'s own seed -- comparing first, so a RE-open after signing in elsewhere
  // reloads once -- and compared again by the two show branches further down.
  // Phase 50 review finding 1 (D-02): the surface the last `storeEmbedOpen` routed to, and a
  // handle the start-URL effect uses to RE-OPEN when a store switch crosses surfaces. Set by the
  // open/bounds effect below (which owns the slot element and the throttle state), null while no
  // slot is attached.
  const openedSurfaceRef = useRef<StoreEmbedSurface | null>(null)
  // Quick 261030-ts4: the storeKey the last `storeEmbedOpen` carried. Any store switch, not only
  // a surface-crossing one, re-opens, because Rust drops the shared embed's Back history only in
  // `store_embed_open` (on a storeKey change); a navigate kept it, so Back on GOG went to Amazon.
  const openedStoreKeyRef = useRef<string | null>(null)
  const reopenRef = useRef<(() => void) | null>(null)
  // Whether the latest render was under a suppression hold. Written where `suppressed` is read,
  // below; the open follow-up in `flush()` reads it when the open resolves.
  const suppressedRef = useRef(false)
  // The open branch in `flush()` reads the CURRENT render's values, not the ones captured when
  // the slot attached: since finding 1 it can also run later, from a store switch, while the
  // effect that created `flush()` (keyed on the slot element only) has not re-run.
  const openArgsRef = useRef({
    startUrl,
    storeKey,
    homeUrl,
    signInState,
    platform
  })
  openArgsRef.current = { startUrl, storeKey, homeUrl, signInState, platform }

  useEffect(() => {
    const slot = slotNode
    if (!slot) {
      window.api.logInfo(
        '[useStoreEmbedHost] slot ref is null (no slot element attached) -- no ResizeObserver attached, no bounds sent (D-18: no fallback rect)'
      )
      return undefined
    }

    let trailingHandle: ReturnType<typeof setTimeout> | null = null
    let lastFlushAt = 0
    // The zoom factor the most recent flush converted with, so the MutationObserver below can
    // tell a real zoom publish from an unrelated write to the root's style attribute.
    let lastSentFactor = 1
    // Set by the cleanup. The open follow-up below resolves asynchronously and must not schedule
    // a send for a slot this effect no longer owns.
    let disposed = false

    // The ONLY place in the renderer that reads a rect and sends bounds (grep-checked by this
    // plan's own acceptance criteria). `slot.getBoundingClientRect()` is the sole SOURCE of both
    // the initial `open()` and every later `setBounds()` rect — never `window.innerWidth/
    // innerHeight` or a parent element's box, not even as a fallback for a momentarily zero-sized
    // slot. The applied webview zoom (`--webview-zoom`) then converts that CSS-px rect into the
    // logical px Rust positions in (quick 261012-gn8, W8). It is a unit conversion, read fresh on
    // every flush and never cached, and it never supplies a rect of its own.
    const flush = () => {
      const factor = readWebviewZoomFactor()
      lastSentFactor = factor
      const bounds = scaleRectForZoom(slot.getBoundingClientRect(), factor)
      if (!openedRef.current) {
        const { startUrl, storeKey, homeUrl, signInState, platform } =
          openArgsRef.current
        openedRef.current = true
        openedSurfaceRef.current = embedSurfaceFor(storeKey, platform)
        openedStoreKeyRef.current = storeKey
        // CR-02: seed here so a slot that arrives AFTER a start-url change (e.g. cold start on
        // `/store/epic`, then navigate to `/store/gog` before the slot ever attached) opens
        // directly at the then-current `startUrl` and is not ALSO immediately re-navigated to
        // the same URL by the start-url effect below -- that effect only fires on a startUrl it
        // has not already recorded as current, and this line records it in the same render pass,
        // before that effect's own equality check runs.
        previousUrlRef.current = startUrl
        // D-04 (finding 9): an open is a "return to the Epic surface" too -- the remount after
        // signing in on /login, or a store switch back to Epic (finding 1). A warm Rust open of
        // the same URL does not navigate, so a changed state needs an explicit reload, issued
        // once the open has resolved (reloading before it would hit the old surface).
        const authChanged =
          recordSignInBaseline(storeKey, signInState) &&
          embedSurfaceFor(storeKey, platform) === 'epic'
        window.api
          .storeEmbedOpen(startUrl, bounds, storeKey, homeUrl)
          // Follow every successful open with a throttled bounds send (W8, quick 261012-gn8). On
          // macOS and Windows, `src-tauri/src/main.rs` `store_embed_open`'s existing-embed branch
          // shows and navigates but does not apply the rect, and on every return to a store route
          // the remount's only ResizeObserver observation is consumed by this very open. Without
          // this, a zoom change or window resize made while away from the route leaves the embed
          // at stale geometry. Rust's zero-area guard on `store_embed_set_bounds` still drops a
          // 0x0 rect. On a fresh create, and on Linux (which re-applies the rect inside open),
          // this re-sends the same rect, which is harmless. It goes through `scheduleFlush` ->
          // `flush`, so it is not a second `storeEmbedSetBounds` call site.
          .then((result) => {
            // Lost-hide guard. Rust runs every embed channel on its own freshly spawned worker
            // thread, so a route-leave `storeEmbedHide` is NOT ordered against an earlier
            // `storeEmbedOpen`: on a first open the webview does not exist yet when the hide
            // lands (`store_embed_hide:no-webview`, only logged), and on a warm open the hide can
            // run before the open's own `show()`. Either way the open then leaves the embed drawn
            // over whatever page the user moved to. If the route was left while this open was in
            // flight (and no newer instance has taken the embed over), hide again now that the
            // open is known to have finished.
            //
            // The same goes for a suppression hold. An open always shows, and after a mount or a
            // surface switch during a hold nothing else hides the page again: the hold's own hide
            // was sent before the slot attached, or races the open on its own thread.
            if (
              unmountedRef.current &&
              activeEmbedOwner === null &&
              result?.status === 'ok'
            ) {
              window.api.storeEmbedHide().catch((error) => {
                logNavCallFailure(
                  'storeEmbedHide (open resolved after leave)',
                  error
                )
              })
              return
            }
            // No `return`: the bounds send and the auth reload below still apply to a hidden
            // view. The unmounted check keeps a dead instance off a view a newer mount owns.
            if (
              result?.status === 'ok' &&
              !unmountedRef.current &&
              suppressedRef.current
            ) {
              window.api.storeEmbedHide().catch((error) => {
                logNavCallFailure(
                  'storeEmbedHide (open resolved while suppressed)',
                  error
                )
              })
            }
            if (disposed || result?.status !== 'ok') return
            scheduleFlush()
            if (authChanged) {
              window.api
                .storeEmbedReload()
                .then(applyNavResult)
                .catch((error) => {
                  logNavCallFailure(
                    'storeEmbedReload (auth-triggered on open, D-04)',
                    error
                  )
                })
            }
          })
          .catch((error) => {
            logNavCallFailure('storeEmbedOpen', error)
          })
      } else {
        window.api.storeEmbedSetBounds(bounds)
      }
    }

    // LEADING-EDGE THROTTLE WITH A TRAILING FLUSH (D-18 unchanged: `flush` above is still the
    // only call site that reads a rect and sends bounds).
    //
    // The retired implementation was a pure trailing-edge debounce -- every tick called
    // `clearTimeout` and restarted the timer, so during a CONTINUOUS drag-resize the timer was
    // perpetually reset and `flush()` never ran until the drag paused for a full interval. The
    // plan 40-11 live gate caught this on real hardware: the embed updated "only on mouse
    // stopping or maybe being quite slow movement", against a browser that tracked the pointer
    // smoothly. A slow drag left inter-tick gaps longer than the interval and so looked fine,
    // which is why it survived every automated test and a first eyeball pass.
    //
    // The throttle keeps the debounce's actual purpose -- bounding IPC round-trips, since every
    // flush is renderer -> sidecar -> Rust -- while guaranteeing forward progress:
    //   * leading edge: the first tick after an idle interval sends IMMEDIATELY, so motion is
    //     visible from its first frame rather than after a delay;
    //   * max-wait: during sustained motion a send lands at least once per interval, because the
    //     pending trailing timer is NEVER cleared and restarted by a later tick (that restart was
    //     precisely the defect);
    //   * trailing edge: the final rect always lands, so the embed cannot come to rest misaligned.
    const scheduleFlush = () => {
      const now = Date.now()
      const sinceLastFlush = now - lastFlushAt

      if (sinceLastFlush >= BOUNDS_SYNC_INTERVAL_MS) {
        if (trailingHandle !== null) {
          clearTimeout(trailingHandle)
          trailingHandle = null
        }
        lastFlushAt = now
        flush()
        return
      }

      // Inside the interval: ensure exactly one trailing flush is pending. Deliberately NOT
      // rescheduled on subsequent ticks -- an already-armed timer is left alone so it fires on
      // schedule and motion keeps progressing.
      if (trailingHandle === null) {
        trailingHandle = setTimeout(() => {
          trailingHandle = null
          lastFlushAt = Date.now()
          flush()
        }, BOUNDS_SYNC_INTERVAL_MS - sinceLastFlush)
      }
    }

    // Finding 1: a store switch that crosses native surfaces must go through `storeEmbedOpen`
    // with the new storeKey (only open routes between the surfaces in Rust), so the start-URL
    // effect calls this instead of navigating. It re-runs `flush()`'s open branch immediately --
    // a leading-edge flush, cancelling any pending trailing one -- so the re-open carries this
    // slot's live rect and the same `.then(scheduleFlush)` follow-up as the first open.
    reopenRef.current = () => {
      openedRef.current = false
      if (trailingHandle !== null) {
        clearTimeout(trailingHandle)
        trailingHandle = null
      }
      lastFlushAt = Date.now()
      flush()
    }

    const observer = new ResizeObserver(scheduleFlush)
    observer.observe(slot)

    // T-40-08-06: `getBoundingClientRect` is viewport-relative, so a scroll that moves the slot
    // changes its rect WITHOUT changing its size — a resize-only observer would strand the
    // embed. Determined (not assumed) for THIS layout: the slot renders inside `<Outlet/>`,
    // which App.css places inside `.App .content` — and that element is `overflow-y: auto`
    // (F-34.10-06), the app's real scroll container for every routed screen. So yes, the slot
    // CAN move without resizing here. `scroll` does not bubble, but a capturing-phase listener
    // on `window` still observes it on the way down to whichever element actually scrolled, so
    // one listener here catches `.App .content` (or any other scrollable ancestor introduced
    // later) without this hook needing to know which ancestor it is.
    window.addEventListener('resize', scheduleFlush)
    window.addEventListener('scroll', scheduleFlush, true)
    // macOS: toggling `framelessWindow` at runtime changes the native titlebar under a live embed,
    // which shifts the offset Rust adds to the rect (`content_top_inset`) without moving the slot
    // in the page. `applyFramelessDecorations` fires this once `setTitleBarStyle` has resolved.
    window.addEventListener(TITLEBAR_STYLE_APPLIED_EVENT, scheduleFlush)

    // Re-send when the webview zoom is PUBLISHED (W8, quick 261012-gn8). The trigger is the
    // property write, not `resize`/the ResizeObserver: `publishWebviewZoom` writes
    // `--webview-zoom` only after `setZoom` resolves, so a zoom-caused resize can run first and
    // read the stale factor. Fires only when the factor actually changed since the last send, so
    // an unrelated write to the root's style (theme, font) sends nothing, and every send still
    // goes through the 40 ms throttle. Guarded because node-env harnesses
    // (`storeEmbedReloadLoop.test.tsx`) run the real hook with no DOM; both globals always exist
    // in a webview.
    let zoomObserver: MutationObserver | null = null
    if (
      typeof MutationObserver === 'function' &&
      typeof document !== 'undefined' &&
      document.documentElement
    ) {
      zoomObserver = new MutationObserver(() => {
        if (readWebviewZoomFactor() !== lastSentFactor) scheduleFlush()
      })
      zoomObserver.observe(document.documentElement, {
        attributes: true,
        attributeFilter: ['style']
      })
    }

    return () => {
      disposed = true
      reopenRef.current = null
      observer.disconnect()
      zoomObserver?.disconnect()
      window.removeEventListener('resize', scheduleFlush)
      window.removeEventListener('scroll', scheduleFlush, true)
      window.removeEventListener(TITLEBAR_STYLE_APPLIED_EVENT, scheduleFlush)
      if (trailingHandle !== null) clearTimeout(trailingHandle)
    }
    // Re-arms exactly when the slot ELEMENT changes identity, NOT on every render and NOT on
    // `startUrl`. Two things need this, and a one-way "a slot has attached once" latch (this
    // effect's previous key) served only the first:
    //   * CR-02: the slot div is absent on the first render of some routes (the deep-link/
    //     platform/Epic early returns in `index.tsx` render no slot at all), so a cold start on
    //     one of those routes left this effect's `!slot` branch a permanent no-op -- `openedRef`
    //     stayed false, `storeEmbedOpen` was never called and no ResizeObserver ever attached.
    //     The null -> element change re-runs the effect once the slot finally exists (opening at
    //     whatever `startUrl` is current, seeded into `previousUrlRef` by `flush()` so the
    //     start-url effect below does not ALSO fire a redundant navigate).
    //   * Element REPLACEMENT while `WebView` stays mounted (GOG -> Epic -> GOG): the Epic early
    //     return unmounts the slot (element -> null) and the return mounts a NEW element. The
    //     cleanup below disconnects the observer bound to the dead element and removes its
    //     listeners; the re-run observes the new one, whose first observation reports the real
    //     rect straight away via `flush()`'s `setBounds` branch (the embed is already open).
    // The plan 40-11 property is preserved: `startUrl` is deliberately EXCLUDED from these deps,
    // because adding it would re-create the observer on every same-store navigation. A same-store
    // URL change does not change the slot element's identity, so it never re-runs this effect (a
    // URL change is handled by the dedicated start-url effect below -- a navigate, or, only when
    // the switch crosses native surfaces, a re-open through `reopenRef` (finding 1)). `flush()`
    // reads its open arguments from `openArgsRef`, so nothing here depends on a stale render.
    // `applyNavResult` (the D-04 reload-on-open, finding 9) is a `useCallback` with no deps --
    // stable for the hook's lifetime -- so it is left out rather than re-arming the observer.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [slotNode])

  // ── START-URL CHANGE — navigate within a surface, re-open across surfaces (finding 1) ─────
  // Latch set when a start-URL change was refused below (CR-01, D-05) because it targeted a
  // known-but-non-embeddable store. Cleared, and the embed re-shown, on the way back to an
  // embeddable target -- see the visibility-restore step in the effect below.
  const refusedTargetRef = useRef(false)

  // Read here, ABOVE the start-URL effect, because that effect consults it when deciding
  // whether to restore visibility on a return to an embeddable target (D-19/D-20). Its OWN
  // effect -- the suppression hide/show transition -- still lives further down, unchanged.
  const suppressed = useStoreEmbedSuppressed()
  suppressedRef.current = suppressed

  useEffect(() => {
    if (previousUrlRef.current === null) {
      previousUrlRef.current = startUrl
      return
    }
    if (previousUrlRef.current === startUrl) return
    previousUrlRef.current = startUrl

    // CR-01 (D-05) target guard: refuse to navigate the live embed into a KNOWN store this app
    // has deliberately chosen not to embed (Epic) -- fingerprinting runs on page load, not on
    // visibility, so hiding the route's render (`index.tsx`'s `WebviewUnavailablePanel`) does
    // nothing to stop the background load this effect would otherwise still issue.
    //
    // Written as "a known store the app does not embed", NOT as the bare negation of
    // `isEmbeddableOrigin`. Measured at plan time: the `/wiki` route's github start URL
    // resolves to NO configured store at all (`resolveStoreForUrl` returns null), so the bare
    // negation is true for the wiki too and would hide that route's embed instead of navigating
    // it -- removing a shipped route's entire function. This app embeds the wiki deliberately
    // and that route has no unavailable-panel fallback of its own.
    const resolvedTarget = resolveStoreForUrl(startUrl)
    const isRefusedTarget =
      resolvedTarget !== null && !isEmbeddableOrigin(startUrl, platform)

    if (isRefusedTarget) {
      refusedTargetRef.current = true
      window.api.storeEmbedHide().catch((error) => {
        logNavCallFailure('storeEmbedHide (non-embeddable target, D-05)', error)
      })
      return
    }

    // Nothing open yet to re-point -- the open effect above will open at whatever `startUrl`
    // is current when the slot arrives (CR-02, Task 2 makes this reachable).
    if (!openedRef.current) return

    // Phase 50 review finding 1 (D-02): a store switch that crosses native surfaces -- on darwin,
    // Epic (raw `WKWebView`) <-> any other store (Tauri child webview) -- RE-OPENS with the new
    // storeKey instead of navigating. `store_embed_navigate` navigates whichever surface is
    // currently selected, so a navigate here loaded Epic into the Tauri webview (Turnstile-
    // challenged every time, spike 024) or GOG into the raw Epic view, and never deselected
    // either. Only `store_embed_open` routes by storeKey, hides the other surface and shows the
    // target. Quick 261030-ts4 widens this to a plain same-surface switch between configured
    // stores (gog -> steam), so Rust starts the new store on a fresh Back history
    // (`openedStoreKeyRef`). Not on a return from a refused target or while suppressed: an open
    // SHOWS the embed, and those two paths own visibility below (properties 15/16). The wiki
    // (no configured store) and a start-URL change within one store still navigate.
    const storeSwitch =
      resolvedTarget !== null &&
      !refusedTargetRef.current &&
      !suppressed &&
      openedStoreKeyRef.current !== storeKey
    if (
      openedSurfaceRef.current !== embedSurfaceFor(storeKey, platform) ||
      storeSwitch
    ) {
      refusedTargetRef.current = false
      const reopen = reopenRef.current
      if (reopen) {
        reopen()
      } else {
        // No slot attached right now: the open effect opens on the new surface when one arrives.
        openedRef.current = false
      }
      return
    }

    if (refusedTargetRef.current) {
      refusedTargetRef.current = false
      // D-19/D-20: only re-show when suppression is clear, so a hidden-then-restored embed
      // cannot resurface over a modal. The suppression effect below owns the ordinary release
      // transition; this is only the "returned from a refused target" transition.
      if (!suppressed) {
        window.api.storeEmbedShow().catch((error) => {
          logNavCallFailure(
            'storeEmbedShow (return from non-embeddable target)',
            error
          )
        })
        // D-04: a show that follows a recorded sign-in-state change issues exactly one reload,
        // on the Epic surface only -- see `signInStateAtLoadByStore`'s own doc comment above.
        if (isEpicSurface && recordSignInBaseline(storeKey, signInState)) {
          window.api
            .storeEmbedReload()
            .then(applyNavResult)
            .catch((error) => {
              logNavCallFailure(
                'storeEmbedReload (auth-triggered, D-04)',
                error
              )
            })
        }
      }
    }

    window.api
      .storeEmbedNavigate(startUrl)
      .then(applyNavResult)
      .catch((error) => {
        logNavCallFailure('storeEmbedNavigate (start-url change)', error)
      })
  }, [
    startUrl,
    storeKey,
    applyNavResult,
    suppressed,
    platform,
    isEpicSurface,
    signInState
  ])

  // ── SUPPRESSION (D-19/D-20, T-40-08-02) ─────────────────────────────────────────────────────
  const wasSuppressedRef = useRef(false)

  useEffect(() => {
    if (suppressed) {
      wasSuppressedRef.current = true
      window.api.storeEmbedHide().catch((error) => {
        logNavCallFailure('storeEmbedHide (suppression)', error)
      })
      return
    }
    if (wasSuppressedRef.current) {
      wasSuppressedRef.current = false
      if (isStoreRoute) {
        window.api.storeEmbedShow().catch((error) => {
          logNavCallFailure('storeEmbedShow (suppression)', error)
        })
        // D-04: a show that follows a recorded sign-in-state change issues exactly one reload,
        // on the Epic surface only -- see `signInStateAtLoadByStore`'s own doc comment above.
        if (isEpicSurface && recordSignInBaseline(storeKey, signInState)) {
          window.api
            .storeEmbedReload()
            .then(applyNavResult)
            .catch((error) => {
              logNavCallFailure(
                'storeEmbedReload (auth-triggered, D-04)',
                error
              )
            })
        }
      }
    }
  }, [
    suppressed,
    isStoreRoute,
    isEpicSurface,
    storeKey,
    signInState,
    applyNavResult
  ])

  // ── ROUTE LIFECYCLE — hide on leave, close only at app teardown (D-21) ─────────────────────
  const tearingDownRef = useRef(false)

  // Quick 261030-qqh: fire the store-exit callback (all four stores, 261030-ts4). The cleanup of an effect keyed on
  // `[storeKey]` runs on a store switch (`store/:store` is one route, so no unmount) AND on
  // unmount (route leave), with the PREVIOUS storeKey in its closure -- one lifecycle point for
  // both "leaving" shapes. Deliberately NOT the suppression hide (a modal is not leaving).
  //
  // Quick 261102-s32: the reset is followed by an entry-arm from `startUrl`. The shared embed is
  // hidden, not closed, so re-entry (and SPA claim clicks on gaming.amazon.com) yield no
  // page-load nav event and nothing else would arm. `startUrl` (not `navState.url`) because on a
  // store switch `navState.url` still holds the previous store's last URL.
  useEffect(() => {
    purchaseIntentArmedRef.current = false
    purchaseIntentArmedRef.current = armForUrl(
      storeKey,
      startUrlRef.current,
      false,
      'entry',
      (line) => window.api.logInfo(line)
    )
    return () => {
      const armed = purchaseIntentArmedRef.current
      purchaseIntentArmedRef.current = false
      if (tearingDownRef.current) return
      if (armed && isStoreExitStoreKey(storeKey)) {
        onStoreExitRef.current?.(storeKey)
      }
    }
  }, [storeKey])

  useEffect(() => {
    const owner = Symbol('storeEmbedHost')
    activeEmbedOwner = owner
    unmountedRef.current = false
    const handleBeforeUnload = () => {
      tearingDownRef.current = true
    }
    window.addEventListener('beforeunload', handleBeforeUnload)

    return () => {
      window.removeEventListener('beforeunload', handleBeforeUnload)
      unmountedRef.current = true
      if (activeEmbedOwner === owner) activeEmbedOwner = null
      // This cleanup fires when the hook unmounts, i.e. when the user leaves the store/wiki
      // route. `beforeunload` firing FIRST is the only signal that this unmount is instead part
      // of the whole app tearing down — in that case, and ONLY that case, close() rather than
      // hide(). Never close() on an ordinary route change: that would throw away the webview and
      // its cookie jar, defeating the "instant, state-intact return" this hook exists to give.
      if (tearingDownRef.current) {
        window.api.storeEmbedClose().catch((error) => {
          logNavCallFailure('storeEmbedClose (app teardown)', error)
        })
      } else {
        window.api.storeEmbedHide().catch((error) => {
          logNavCallFailure('storeEmbedHide (route leave)', error)
        })
      }
    }
  }, [])

  const onBack = useCallback(() => {
    window.api
      .storeEmbedBack()
      .then(applyNavResult)
      .catch((error) => logNavCallFailure('storeEmbedBack', error))
  }, [applyNavResult])

  const onForward = useCallback(() => {
    window.api
      .storeEmbedForward()
      .then(applyNavResult)
      .catch((error) => logNavCallFailure('storeEmbedForward', error))
  }, [applyNavResult])

  const onReload = useCallback(() => {
    window.api
      .storeEmbedReload()
      .then(applyNavResult)
      .catch((error) => logNavCallFailure('storeEmbedReload', error))
  }, [applyNavResult])

  const onNavigate = useCallback(
    (url: string) => {
      window.api
        .storeEmbedNavigate(url)
        .then(applyNavResult)
        .catch((error) => logNavCallFailure('storeEmbedNavigate', error))
    },
    [applyNavResult]
  )

  const onTryAgain = useCallback(() => {
    // D-10/D-11: navigate FIRST, then show -- showing before the navigate resolves would flash
    // the stale challenged content under the panel for one frame. Retries the route's START
    // url, never `navState.url`/`onReload`'s current-url semantics: a challenge can leave the
    // embed sitting on Cloudflare's own interstitial, which is not a url worth retrying.
    window.api
      .storeEmbedNavigate(startUrl)
      .then((result) => {
        applyNavResult(result)
        window.api.storeEmbedShow().catch((error) => {
          logNavCallFailure('storeEmbedShow (onTryAgain)', error)
        })
      })
      .catch((error) => {
        logNavCallFailure('storeEmbedNavigate (onTryAgain)', error)
      })
  }, [applyNavResult, startUrl])

  return {
    currentUrl: navState.url,
    host: navState.host,
    canGoBack: navState.canGoBack,
    canGoForward: navState.canGoForward,
    loadTimedOut,
    challenged,
    launcherSchemeBlockedAt,
    onBack,
    onForward,
    onReload,
    onNavigate,
    onTryAgain
  }
}
