/**
 * Renderer-side half of the Epic-embed surface contract (Phase 50 Plan 01) that has no natural
 * home in an existing suite:
 *
 *   `WebView/index.tsx`'s final JSX return wires plan 02's nav signals (surfaced through plan
 *   05's `useStoreEmbedHost` extension) into plan 03's three chrome components -- the slow-load
 *   banner and blocked-launcher notice as rows above the embed slot, the `'epic-challenged'`
 *   unavailable panel as the one sanctioned exception to the slot's "placeholder is its only
 *   child" rule (D-19), and the placeholder's own render condition widened to fire
 *   unconditionally on the Epic surface.
 *
 * Phase 98 (98-07, 2026-12-18): this file used to hold two more blocks, over the raw source of
 * `storeEmbedFlowRegistration.ts`: (1) `coerceNavState()` REJECTS rather than defaults a malformed
 * `surface` value (an `'epic'` surface passes through, an event with no surface is accepted, a bogus
 * one refused), and (2) `open()` sends `storeKey` in `store_embed_open`'s wire payload (the Rust
 * `store_embed_open_args` needs it to route macOS's Epic key to `macos_epic_embed::open()`, D-02).
 * The registration is deleted (the ten store-embed channels are answered by Rust), and both facts
 * are now held by goldens recorded from that TypeScript before it went and replayed against the Rust
 * that replaced it: `src-tauri/crates/gamelib-app/tests/golden_store_embed.rs` over
 * `tests/fixtures/golden/store_embed/` (`back-malformed-surface`, `take-nav-events-epic-event`,
 * `take-nav-events-event-without-surface-accepted`, `open-store-key-reaches-the-wire`).
 *
 * WHY THIS RUNS THE REAL SOURCE, NOT A REIMPLEMENTATION
 *
 * `WebView/index.tsx` cannot be imported here -- no jsdom, and the module graph touches `window`
 * at import time (see `WebViewOAuthNavigation.test.ts`'s own docstring). Rather than hand-copy its
 * logic as a second, drifting implementation, this suite asserts structurally on the raw text of
 * its final-return JSX, which cannot be executed in isolation here (JSX with no React runtime in
 * scope).
 *
 * Self-tested against synthetic regressed sources per this project's anti-vacuity requirement:
 * each negative control below proves its structural assertion is not vacuously true.
 */
import { readFileSync } from 'fs'
import { join } from 'path'

// ── `WebView/index.tsx`'s Epic nav-signal chrome wiring (Phase 50 Plan 05, raw-source) ───────
// Not executed: this is JSX with no React runtime in scope. Asserted structurally on the raw
// text instead (the same technique `WebViewDeepLinkAndRestore.test.ts` uses for this same file).
const indexPath = join(__dirname, '..', 'index.tsx')
const indexSource = readFileSync(indexPath, 'utf-8')

// From the final return's own root element through end-of-file -- this is the LAST statement in
// the component, so there is no later marker to bound it with; slicing to EOF is exact.
const finalReturnSource = indexSource.slice(
  indexSource.indexOf('<div className="WebView WebView__embedContainer">')
)

describe('WebView index.tsx — Epic nav-signal chrome wiring (Phase 50 Plan 05, structural)', () => {
  it('derives isEpicSurface from storeKey and platform', () => {
    expect(indexSource).toMatch(
      /const isEpicSurface = storeKey === 'epic' && platform === 'darwin'/
    )
  })

  it('renders StoreEmbedTimeoutBanner and EpicLauncherBlockedNotice as notice rows between StoreEmbedControls and the embed slot', () => {
    const controlsIdx = finalReturnSource.indexOf('<StoreEmbedControls')
    const bannerIdx = finalReturnSource.indexOf('<StoreEmbedTimeoutBanner')
    const noticeIdx = finalReturnSource.indexOf('<EpicLauncherBlockedNotice')
    const slotIdx = finalReturnSource.indexOf('className="WebView__embedSlot"')
    expect(controlsIdx).toBeGreaterThanOrEqual(0)
    expect(bannerIdx).toBeGreaterThan(controlsIdx)
    expect(noticeIdx).toBeGreaterThan(bannerIdx)
    expect(slotIdx).toBeGreaterThan(noticeIdx)
  })

  it('wires StoreEmbedTimeoutBanner to embedHost.loadTimedOut/onReload and EpicLauncherBlockedNotice to the local notice state', () => {
    expect(finalReturnSource).toMatch(/timedOut=\{embedHost\.loadTimedOut\}/)
    expect(finalReturnSource).toMatch(/visible=\{launcherNoticeVisible\}/)
    // Review finding 15: the notice's auto-dismiss effect is keyed on the attempt identity.
    expect(finalReturnSource).toMatch(
      /attemptKey=\{embedHost\.launcherSchemeBlockedAt\}/
    )
    expect(finalReturnSource).toMatch(
      /onDismissed=\{\(\) => setLauncherNoticeVisible\(false\)\}/
    )
  })

  // Quick 261120-8i5: the banner serves both surfaces. Reload on the Epic surface stays the
  // native reload; off Epic it re-requests the URL that did not load, because a WKWebView
  // reload of a never-committed page does nothing.
  it('passes the banner its surface and routes Reload to a navigate-based retry off Epic', () => {
    expect(finalReturnSource).toMatch(/isEpicSurface=\{isEpicSurface\}/)
    expect(finalReturnSource).toMatch(
      /onReload=\{isEpicSurface \? embedHost\.onReload : retryEmbedLoad\}/
    )
  })

  // Review finding 6 (D-06/D-10/D-11/D-19): the slot's children are ONE component that picks
  // exactly one of challenged panel / placeholder / nothing -- its choice is tested behaviourally
  // in `components/__tests__/StoreEmbedSlotContents.test.tsx`. This half pins the WIRING, since
  // the JSX here cannot be executed: every prop comes from the right source, `url` included (the
  // challenged panel's Open in browser button renders only with it), and nothing else -- no
  // placeholder or panel of its own -- is rendered inside the slot to stack against it.
  const SLOT_CONTENTS_WIRING =
    /<div className="WebView__embedSlot" ref=\{slotCallbackRef\}>\s*<StoreEmbedSlotContents\s+suppressed=\{embedSuppressed\}\s+isEpicSurface=\{isEpicSurface\}\s+challenged=\{embedHost\.challenged\}\s+url=\{embedHost\.currentUrl\}\s+onTryAgain=\{embedHost\.onTryAgain\}\s*\/>\s*<\/div>/

  it("renders StoreEmbedSlotContents as the embed slot's only child, wired to the host state including url", () => {
    expect(finalReturnSource).toMatch(SLOT_CONTENTS_WIRING)
  })

  it('renders no placeholder or unavailable panel of its own in the final return', () => {
    expect(finalReturnSource).not.toMatch(/<StoreEmbedPlaceholder\b/)
    expect(finalReturnSource).not.toMatch(/<WebviewUnavailablePanel\b/)
  })

  it('negative control: the pre-fix slot (placeholder, then a url-less ungated panel) fails both assertions', () => {
    const regressedSource = finalReturnSource.replace(
      SLOT_CONTENTS_WIRING,
      `<div className="WebView__embedSlot" ref={slotCallbackRef}>
        {(embedSuppressed || isEpicSurface) && <StoreEmbedPlaceholder />}
        {embedHost.challenged && (
          <WebviewUnavailablePanel
            reason="epic-challenged"
            onTryAgain={embedHost.onTryAgain}
          />
        )}
      </div>`
    )
    expect(regressedSource).not.toBe(finalReturnSource)
    expect(regressedSource).not.toMatch(SLOT_CONTENTS_WIRING)
    expect(regressedSource).toMatch(/<StoreEmbedPlaceholder\b/)
  })

  it('negative control: dropping url from the wiring fails the wiring assertion', () => {
    const regressedSource = finalReturnSource.replace(
      /(challenged=\{embedHost\.challenged\})\s+url=\{embedHost\.currentUrl\}/,
      '$1'
    )
    expect(regressedSource).not.toBe(finalReturnSource)
    expect(regressedSource).not.toMatch(SLOT_CONTENTS_WIRING)
  })
})
