// Phase 98 (98-07): the ten store-embed channels are native (`nativeChannels.json`, answered by the Rust `app-shell` slice), so the
// sidecar's zod tables and the `StoreEmbedSeam` that lived behind them are gone. What stays is the shape of the values and replies,
// shared by the renderer's types (the seam's two value types moved here from `backend/store/storeEmbedSeam.ts`).

/**
 * The store embed's screen rect, in LOGICAL px (D-18, spike 017). Whatever carries this value end to end -- the preload binder, the
 * native router, the embed's own entry point -- is a COURIER, never a participant: no rounding, no clamping, no default, no fallback
 * rect. Spike 017 proved two geometry writers silently last-write-wins with no error; a substituted rect would be a second writer wearing
 * a disguise. A missing or non-finite field is refused, never coerced to a plausible value.
 */
export interface StoreEmbedBounds {
  x: number
  y: number
  w: number
  h: number
}

/**
 * Pushed navigation state (D-22's inversion): `canGoBack`/`canGoForward` are FIELDS the Rust history stack reports, never something the
 * renderer can synchronously ask for. `40-EMBED-API-VERIFICATION.md` Q1/Q2 confirmed no native back/forward/history API exists on
 * `tauri::webview::Webview` or `wry::WebView`, so this shape is fed by a Rust-side history stack.
 *
 * `surface` (Phase 50 Plan 01) distinguishes which Rust-side implementation emitted the event: the Tauri-managed `add_child` embed
 * (`'tauri'`) every store used before Phase 50, or the raw `WKWebView` subview macOS uses for Epic (`'epic'`, `macos_epic_embed.rs`).
 * Optional and never defaulted; it is validated only when present.
 *
 * `loadTimedOut` (Phase 50 Plan 02) is a load-timeout flag. REQUIRED when `surface` is `'epic'`: a boolean the caller cannot tell apart
 * from "not timed out" if it were allowed to default. OPTIONAL on the Tauri-managed embed (quick 261120-8i5), where
 * `STORE_EMBED_LOAD_TIMEOUT` (`store_embed/state.rs`) raises it from the `store_embed_take_nav_events` drain.
 *
 * `challenged` (Phase 50 Plan 02, D-09/D-10) is `true` once a main-frame response has carried Cloudflare's `cf-mitigated: challenge`
 * header, the signal the renderer uses to swap the subview for `WebviewUnavailablePanel`'s `'epic-challenged'` reason. Cleared by
 * `navigate()` and by the next `didStartProvisionalNavigation` (D-11: no stickiness). Same REQUIRED-on-`'epic'`/FORBIDDEN-otherwise
 * discipline as `loadTimedOut`.
 *
 * `blockedLauncherSchemeCount` (Phase 50 Plan 02, D-14) is a MONOTONIC count of navigations blocked because their scheme was the Epic
 * Games Launcher's own custom scheme (`EpicEmbedSurface::blocked_launcher_scheme_count`, `macos_epic_embed.rs`). Same
 * REQUIRED-on-`'epic'`/FORBIDDEN-otherwise discipline, and a non-negative integer.
 *
 * The shell enforces every one of these rules when it answers the channels (`gamelib_app::store_embed`, pinned by the goldens in
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/store_embed/`).
 */
export interface StoreEmbedNavEvent {
  url: string
  host: string
  canGoBack: boolean
  canGoForward: boolean
  surface?: 'tauri' | 'epic'
  loadTimedOut?: boolean
  challenged?: boolean
  blockedLauncherSchemeCount?: number
}

/** The reply of `storeEmbedOpen`, `storeEmbedHide`, `storeEmbedShow` and `storeEmbedClose`. */
export type StoreEmbedStatusReply = { status: 'ok' | 'error'; error?: string }

/**
 * The reply of `storeEmbedBack`, `storeEmbedForward`, `storeEmbedReload` and `storeEmbedNavigate` (D-22: nav state is pushed, never a
 * synchronous canGoBack() query): the resulting pushed navigation state on success, or `{ status: 'error', error }` on failure, never
 * a silent default or plausible state.
 */
export type StoreEmbedNavReply =
  | { status: 'ok'; navState: StoreEmbedNavEvent }
  | { status: 'error'; error: string }
