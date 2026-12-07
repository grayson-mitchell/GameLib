# recorded/real: what the real capture shows (inputs for 94-23)

Structural notes only. No title, id, token or key value appears here (D-05: game titles are kept in the fixtures, not in
this file). Written by 94-10 Task 4 after comparing the redacted capture with the synthetic builders
(`src/backend/humble/__tests__/oracle/flight.ts`, the 94-08 goldens under `golden/adapter/` and `recorded/adapter/`) and
with `postLibraryAction` / `parseLibraryFlight` / `discoverActionId` in `src/backend/humble/adapter.ts`.

## What is here

| Part    | Source                            | Content                                                                                                                             |
| ------- | --------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `sync/` | forward capture (HTTP client)     | 36 GETs: `session-status`, the library page (reduced, see below), 34 chunk GETs (the scan, in page order, stopping after the hit)   |
| `har/`  | one HAR from the operator browser | 4 `filterUserLibrary` POSTs (pages 1, 1 again, 2, 3 of 10; 47 docs, page size 5) and 1 order-page GET (the library path plus one gamekey segment)   |

`WIRE_HEADERS.json` was checked against the fourth truth and needed no re-derivation: `session-status`, `library-page`
and `chunk` are `transport: "http"` (the headers an axios/Node client sent); `library-action`,
`library-action-next-page` and `redeem-page` are `transport: "webview"` with status 200. `library-action` is the browser
200 entry, not the Node 403 one. Its caller headers are exactly `accept`, `next-action`, `next-router-state-tree` (all in
the `humble_action` allowlist) and the multipart fields end with `0`. `deriveWebviewWireHeaders` was not changed.

## Differences from the synthetic builders (each one is an input for 94-23)

### Flight response rows

1. Row numbering is the same: row `0` is the action-state row, row `1` is the result row, two rows, trailing newline.
2. Row `0` real shape is `{a, q, i, b}`: `a` is `"$@1"`, `q` echoes the request URL query (`""`, `"?page=2"`, `"?page=3"`),
   `i` is `false`, `b` is a 21-character token (looks like a build id). The synthetic builder writes `{a, f:"", b:"x"}` plus
   an optional `q`. `f` is absent in the real row and `i` is missing from the builder. `parseLibraryFlight` reads only
   `q`, so nothing breaks, but the builder should emit `i` and drop `f`.
3. Row `1` top-level keys are `results, bundlesCount, pagination, success, requestId`. No `error` and no `retryable` key on a
   successful page. `bundlesCount` is `0` on all four pages. `success` is `true`. `requestId` is a string that counts
   1, 2, 3, 4 across the four POSTs (same as the builder's `requestId`, same as the TS increment).
4. Pagination echoes `{page, totalPages, totalDocs}` as integers. Page `1` was answered twice (POST 1 and POST 2 are
   identical requests apart from `requestId` and part `0`), then pages 2 and 3. `cursor` is `5 * page`, `limit` is `5`:
   the TS `LIBRARY_PAGE_SIZE * pageNumber` matches.
5. A result item carries more than the builder writes: `id`, `title`, `subTitle`, `itemType` (always
   `content-entitlement`), `type` (store type such as `steam`, `gog`, `gog_keyless`, `vaultn_steamkey`,
   `download_drm_free`), `userId`, `contentId`, `productEntitlementId`, `collection`, `entitlements`, `deliveryMethods`
   (array of one string), and three keys whose value is the marker `"$undefined"` on every item: `preOrder`,
   `releaseDate`, `choiceDate`. The builder has none of `subTitle`, `type`, `userId`, `contentId`,
   `productEntitlementId`, `collection`, `deliveryMethods` and the three markers at item level.
6. A key object carries `id, title, subTitle, type, redemptionData, redeemedAt, notGiftable, unavailableBefore,
   unavailableAfter, redemptionExpiryDate, customDisclaimer, customCtaLabel, customCtaUrl, instructionsHtml,
   keyIntegrationId, directRedeem, giftStatus, gameKey, expired, preOrdered, outOfStock, redeemable`. The builder writes a
   subset. `redemptionData` is always an object `{keyFormatted, externalOrderStatus, externalAccountName}` in the real
   rows (the builder adds it only when `keyFormatted` is given).
7. Where the value of a revealed key lives: a revealed key has `redemptionData.keyFormatted` set (redacted here) and
   `redeemedAt` set, while `gameKey` stays `null` on every key in the capture. An unrevealed key has `keyFormatted: null`,
   `redeemedAt: null`, `gameKey: null`. So the real revealed signal is `keyFormatted` plus `redeemedAt`; the builder's
   `gameKey`-carries-the-value case (golden `item-revealed-by-game-key-fallback`) is not seen live. Keep the fallback, but the
   port should treat `keyFormatted` as primary.
8. `$D` dates: not present anywhere in the capture. Every date is a plain ISO-8601 string (`unavailableAfter`,
   `redeemedAt`, `unavailableBefore`). `redemptionExpiryDate` is the marker `"$undefined"` on every key, never `"$D..."`.
   The builder's `$D2030-...` example, and the goldens `item-expiry-date-*`, exercise a shape the live site did not send in
   this capture. Keep them as defensive cases and add a real-shaped one (marker `$undefined`, plain ISO elsewhere).
9. `directRedeem` is `null` on every key (not `true`, `false` or absent). `expired` is `false`, `redeemable` is `true`,
   `giftStatus` is `"unassigned"`, `notGiftable` is `false` on every key. No expired or non-redeemable key was captured.
10. `keyIntegrationId` equals the item `type` in every sampled key (`steam`, `gog`, `gog_keyless`, `vaultn_steamkey`).
    `gog_keyless` and `vaultn_steamkey` are types the builder never produces.
11. Download-only items (`type: download_drm_free`, `deliveryMethods: ["download"]`) have `entitlements.keys: []` and one
    `entitlements.downloads` entry (fields `id, title, type, redemptionData, downloads, signedUrls, notGiftable,
    unavailableBefore, unavailableAfter, giftStatus, expired, preOrdered, outOfStock, redeemable`). The builder writes
    `downloads: []` only. Two of 20 items were download-only.
12. `$undefined` handling: 20 or 21 `"$undefined"` markers per page (3 item-level plus 1 per key, per item). A
    `mirrorPrevState` that drops them reproduces the browser's part `0` exactly (see the POST section).
13. Every item `id` here is pseudonymised (`fake-gamekey-NNNN`, 17 characters) and every key `id` is `fake-key-NNNN`, as are
    `userId` (`fake-user-NNNN`) and `productEntitlementId` (`fake-entitlement-NNNN`); key values are `REDACTED`. The real
    `userId` is one account uuid repeated on every item, and `productEntitlementId` is a per-entitlement uuid (13 distinct
    over 20 items, so one entitlement can back several items). `contentId` is a store catalogue machine name, public, kept.
    `collection` is a constant label, kept. The builder's ids are `fake-gamekey-0001`-shaped too, so item ids in the two
    sets can look alike. 94-23's parser must not depend on any of these being a uuid or a gamekey-length string.

### The browser POST against the TS POST

14. Caller headers: the browser sent `accept: text/x-component`, `next-action`, `next-router-state-tree`, `origin`,
    `referer`, plus engine headers (`accept-encoding`, `accept-language`, `baggage`, `cache-control`, `content-length`,
    `content-type`, `pragma`, `priority`, `sec-ch-ua*`, `sec-fetch-*`, `sentry-trace`, `user-agent`). It did NOT send
    `next-url`. The TS sends `Cookie`, `User-Agent`, `Accept`, `Next-Action`, `Next-Router-State-Tree`, `Origin`, `Referer`:
    the webview port should pass only `accept`, `next-action`, `next-router-state-tree` (the allowlist also admits
    `next-url` and `content-type`; neither is needed). `Cookie` and `User-Agent` must not be passed: the webview owns them.
    `origin` and `referer` are engine headers in the webview, and the referer matches the page URL (the library path, then
    the same path with `?page=2` and `?page=3`).
15. The router-state-tree value in all four browser POSTs is byte-equal to the TS `ROUTER_STATE_TREE` constant. No change.
16. Multipart: field order is `_1_requestId, _1_query, _1_sort, _1_cursor, _1_page, _1_limit, _1_hideRevealed,
    _1_hideExpired, _1_dateExpires, 0`, with `0` last (the TS comment calls this load-bearing; the real POST confirms it).
    Values: `query` empty, `sort` `mostRecent`, `hideRevealed` and `hideExpired` `false`, `dateExpires` empty, `limit` `5`.
    All of these equal what `postLibraryAction` builds.
17. Part `0` is `[<previous state>, "$K1"]`. For POST 1 the previous state is `{results: [], pagination: {page:1,
    totalPages:1, totalDocs:0}, success: true}` (equals the TS `INITIAL_LIBRARY_STATE`). For POST 2 and later it is the
    previous response's row `1` re-encoded: `results, bundlesCount, pagination, success, requestId`, with every
    `"$undefined"`-valued key dropped. That is exactly `mirrorPrevState`. POST 3 (page 2) carried the response of POST 2
    (`requestId` 2, page 1), and POST 4 (page 3) carried the response of POST 3 (`requestId` 3, page 2). The TS passes page N-1's
    result to page N, which matches.
18. `_1_requestId` is the previous state's `requestId` plus one (`1` for the first POST because the initial state has none).
    Matches the TS. Note POST 2 repeated page 1 with `requestId` 2, so a client that asks for page 1 twice still counts up.
19. The action id the HAR's POSTs carried is not the id `discoverActionId` finds in the sync/ chunks: both are 42-character
    hex ids, they differ. The two captures were taken at different times, so a redeploy in between (new build, new
    ids) explains it; it is not a defect. The discovery regex (`"<40-44 hex>",<up to 60 non-quote chars>"filterUserLibrary"`)
    matches the real chunk text, which uses a minified `a0.callServer,void 0,a0.findSourceMapURL` argument list (the
    builder writes `e.callServer`). The id is found in the last of the 34 scanned chunks. `redeemEntitlementAction` is not in
    any scanned library chunk (it is not named on the library page's chunk set), so the redeem id needs the order-page
    chunk set or another source: 94-23 must not assume the library scan finds it.

### Document bodies

20. The library page (`sync/body-2.html`) and the order page (`har/body-5.html`) are stored reduced: one script path per
    line (38 and 36 lines), not HTML. Any replay that parses `<script src=...>` from these files must be given the path
    list form. The real page lists more script paths than the 34 chunk GETs the scan made (it stops at the hit).
21. The order page address the browser used is the library path, a `content` segment, then one id (see 94-10's
    `deferred-items.md`), not the library path plus a gamekey. The capture stores the whole tail as `REDACTED`, so it cannot
    say whether that id is the gamekey of a library item (`id` of a result row). This is still open for 94-26: before building
    the reveal URL, check live (94-32) which field of a result row the address carries. The browser's own order-page POSTs (the
    redeem action) were dropped by design.
22. `session-status` answers a small JSON object with a `status` field (value `authenticated`).

## Reductions and pseudonyms applied

- No request cookie or authorization value is stored; the `cookiePresent` flag in `WIRE_HEADERS.json` records only whether a
  cookie header was sent. The HAR request headers are stored as the browser sent them minus pseudo-headers, with
  `content-length` and the multipart boundary replaced by placeholders.
- HAR input was reduced to named fields (method, target, header list, multipart fields, status, response headers, body
  file); 50 entries were dropped (24 other host, 26 other kind) and 20 pseudo-headers removed.
- sync/ lost one POST and one document body was reduced to its script paths (counts in `CAPTURE.json`).
- Flight `id`, `userId`, `productEntitlementId` and the part `0` copies of them were pseudonymised structurally (`userId` and
  `productEntitlementId` by 94-10 Task 4: the first converter run left both as real uuids, found when the new
  `account uuid field` scan rule ran over the committed capture; the converter and the scan now cover them, and the
  committed har/ was rewritten offline with the same mapping); key value fields are `REDACTED`; the order-page target keeps the library path and replaces the gamekey segment with `REDACTED`.
- Game titles are kept (D-05, operator-accepted).

## Not captured, by design

- The redeem POST (`redeemEntitlementAction`, text body to the order-page address) is deliberately not captured (D-05):
  its shape is pinned by the 94-08 goldens and proven live by 94-32 item 2.
- The `not_authenticated` reply. `.planning/debug/humble-library-cloudflare-403.md` Evidence 06:42 records what a real
  WKWebView received for an anonymous library POST from a page that stays on the www origin: status 200, content type
  `text/x-component`, 224 characters, a flight reply whose result carries `"error":"not_authenticated"` (the action
  handler ran; not a Cloudflare page). Cloudflare's block for a non-browser client is 403 `text/html`, 4550 bytes. This
  capture has no such reply (it is authenticated), so 94-23 pins the unauthenticated shape from that evidence, and the 200 +
  `error` shape needs a branch of its own next to the 401, 403 and redirect cases the TS maps today.
- No expired, non-redeemable, gifted, pre-order or out-of-stock key was captured, and no multi-key item.
