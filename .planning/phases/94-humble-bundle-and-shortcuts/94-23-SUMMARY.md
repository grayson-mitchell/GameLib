---
phase: 94-humble-bundle-and-shortcuts
plan: 23
subsystem: backend
tags: [rust, humble, adapter, server-actions, action-transport, flight, replay, cloudflare, d-05, pitfall-4, pitfall-5]
status: complete

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: 94-08 the adapter goldens and recordings; 94-10 the real capture, NOTES.md and WIRE_HEADERS.json; 94-15 the Http seam and Replay; 94-21 the secret owner (HumbleSecrets, HumbleSlot::Session); 94-26 (parallel) the shell's webview transport that implements HumbleActionTransport
provides:
  - "gamelib-humble::action: HumbleActionTransport (open, post, close), ActionSessionGuard (closes on drop), NoActionTransport, ActionPost, ActionReply, ActionError (fixed categories, no Debug), and under feature testing ActionReplay and split_recorded"
  - "HumbleCtx.action (with_action) and HumbleCtx.action_ids (HumbleActionIdCache, one slot per server action)"
  - "adapter::session (session_status, session_status_of, cookie_header), adapter::action_ids (discover_action_id, find_action_id, script_paths), adapter::library_action (library_parts, library_post, library_page, get_library_orders), adapter::flight (parse_library_flight, parse_redeem_flight, mirror_prev_state, to_json, library_item_to_order_detail), adapter::redeem (redeem_entitlement, RedeemResult)"
  - "Replay::without_header_pins and a global OrderLog shared by the two replays, so one recorded case is pinned in order across the Http seam and the action seam"
  - "tests/http_replay.rs (21 tests) and golden/adapter/deltas.json (two entries)"
affects: [94-24, 94-25, 94-26, 94-27, 94-29, 94-32]

requirements-completed: [SVC-04]

actuals:
  tokens: 68737
  tasks: 3
  commits: 5

plan_head_before: 2cb5069f353f1ab0c077e2bb27981820583a59c2
plan_head_after: 8ef1d74b74d2fb700371b2b8ccd0aadcc1aff054

coverage:
  - id: C1
    description: "Session-status replays against its goldens and the real capture with the pinned wire headers, and a 401 or a 302 to the auth host is Expired"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "cd src-tauri && cargo test -p gamelib-humble --test http_replay -- session (8 goldens, the real capture, no-session, fixed-word failure)"
        status: pass
    human_judgment: false
  - id: C2
    description: "Every Next-Action POST goes through ctx.action and never reaches the Http seam; every session opened is closed on every path"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "http_replay: action_seam_*, and Rig::http_requests / assert_finished run after every golden (no non-GET, no next-action on Http; opens == closes)"
        status: pass
    human_judgment: false
  - id: C3
    description: "All 33 library goldens and all 25 reveal goldens replay (results, cache end state, global order), the 23 item goldens map byte-for-byte in key order, and the three families equal the MANIFEST count"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "http_replay: every_library_golden_replays_through_the_two_seams, every_reveal_golden_replays_through_the_two_seams, every_item_golden_maps_to_the_same_order_detail_in_the_same_key_order, the_three_families_of_goldens_are_the_whole_manifest"
        status: pass
    human_judgment: false
  - id: C4
    description: "The webview's view of a POST is mapped: an opaque redirect is session_expired (two deltas), success:false with not_authenticated is session_expired, any other error is schema_error, and none is ever read as an empty page"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "http_replay: the_delta_file_names_exactly_the_post_cases_whose_redirect_the_page_cannot_read, a_not_authenticated_reply_*, a_failed_row_with_any_other_error_*, an_open_that_lands_on_the_auth_host_*"
        status: pass
    human_judgment: false
  - id: C5
    description: "The real capture replays: the chunk scan finds filterUserLibrary in 36 GETs, and the HAR's four library posts replay with the router-state tree, part 0 and browser-only headers reported rather than failed"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "http_replay: the_chunk_scan_finds_filter_user_library_in_the_real_chunks, the_hars_library_posts_replay_and_parse_to_the_recorded_pagination, the_hars_order_page_is_served_and_names_no_chunk_the_har_holds"
        status: pass
    human_judgment: false
  - id: C6
    description: "No adapter error, log line or replay record carries a cookie, token, gamekey, machine name, key, query or path; every ActionError variant renders as a fixed word; a Cloudflare 403 is access_denied and logged as an edge block by markers with status and byte count only"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "http_replay: no_log_line_or_error_of_any_case_carries_a_value (mutation-checked), every_action_error_renders_as_a_fixed_word_without_a_url_or_a_value, a_cloudflare_style_403_is_access_denied_and_logged_as_an_edge_block_by_its_markers"
        status: pass
    human_judgment: false
  - id: C7
    description: "A real Next-Action post through the shell webview against live Cloudflare, and the redeem id discovered from a real order page"
    requirement: SVC-04
    verification:
      - kind: other
        ref: "owed to 94-29 and 94-32 (live); the HAR holds no chunk that names redeemEntitlementAction"
        status: pending
    human_judgment: true

tech-stack:
  added:
    - "reqwest features gzip, brotli, deflate (Cargo.lock gains alloc-no-stdlib, alloc-stdlib, async-compression, brotli, brotli-decompressor, compression-codecs, compression-core)"
  patterns:
    - "one recorded case is split between two seams (GETs on Replay, POSTs on ActionReplay) and one shared consumption log pins the global order"
    - "a delta is derived from the recordings (a 3xx answer to a post that is not the auth host) and compared in both directions with deltas.json, so neither can drift"
    - "a payload type that can hold a key (Fetched, FlightPage, RedeemResult, RedeemRow) prints its variant only in Debug"

key-files:
  created:
    - src-tauri/crates/gamelib-humble/src/action.rs
    - src-tauri/crates/gamelib-humble/src/action/replay.rs
    - src-tauri/crates/gamelib-humble/src/adapter/mod.rs
    - src-tauri/crates/gamelib-humble/src/adapter/session.rs
    - src-tauri/crates/gamelib-humble/src/adapter/action_ids.rs
    - src-tauri/crates/gamelib-humble/src/adapter/library_action.rs
    - src-tauri/crates/gamelib-humble/src/adapter/flight.rs
    - src-tauri/crates/gamelib-humble/src/adapter/redeem.rs
    - src-tauri/crates/gamelib-humble/tests/http_replay.rs
    - src-tauri/crates/gamelib-humble/tests/fixtures/golden/adapter/deltas.json
  modified:
    - src-tauri/crates/gamelib-humble/src/ctx.rs
    - src-tauri/crates/gamelib-humble/src/lib.rs
    - src-tauri/crates/gamelib-humble/src/http.rs
    - src-tauri/crates/gamelib-humble/src/http/replay.rs
    - src-tauri/crates/gamelib-humble/Cargo.toml
    - src-tauri/Cargo.lock

key-decisions:
  - "GET Accept-Encoding is `gzip, deflate, br`, not the TS's `gzip, compress, deflate, br`: reqwest cannot decode `compress`, and WIRE_HEADERS.json shows the real session-status, library-page and chunk responses were `responseCompression: gzip`, so the GETs ask for compression and reqwest's gzip, brotli and deflate features decode it. The tests pin the Rust value and assert the evidence (`responseCompression` is gzip) it rests on. This is the one GET header that is not byte-equal to the TS."
  - "Session-status maps a 401 and a 302 to the auth host to `Expired` (Pitfall 5), where the TS returned `unknown` for any non-200. The two goldens (session-status-401, session-status-redirect-to-auth-host-not-followed) therefore differ by design; the test allows Expired only for those two ids and requires the golden word to be `unknown` there."
  - "A redirected Next-Action post is session_expired. A webview reads a manual redirect as an opaque redirect with no Location, so the TS's split (auth host = expired, elsewhere = stale id) cannot be made. Two goldens change (library-post-redirect-elsewhere-on-a-fresh-id-is-rejected and reveal-redirect-elsewhere-on-a-fresh-id-is-schema-error); both are in deltas.json, whose reasons name debug humble-library-cloudflare-403, and the key set is checked against the recordings in both directions."
  - "`libraryItemToOrderDetail` is ported (flight.rs) in zod loose-object key order so every library golden, 23 item cases included, compares key order as well as values, and classify gets the same JsValue shape the TS fed it."
  - "`cookie` is an explicit parameter of get_library_orders and redeem_entitlement (the golden's input.cookie); the stored session is read through `session_status`/`read_session` only. The replay's REDACTED wildcard accepts the live fake value."
  - "Fetched, FlightPage and RedeemResult print their variant only in Debug: library items can hold `keyFormatted` of a revealed key, so a stray `{:?}` could not leak one."

patterns-established:
  - "an action-transport session is opened after discovery and before the first post, held by ActionSessionGuard for the whole run (a stale re-discovery reuses it), and closed by Drop on every path including a shutdown"

requirements: [SVC-04]
duration: ~180min (approximate: the start time was not recorded before the context was compacted)
completed: 2026-12-07
---

# Phase 94 Plan 23: The Humble adapter in Rust Summary

**The whole Humble HTTP surface the TS used now runs in Rust: session-status, the order page and the chunk scan are pinned GETs on `Http`, and the two Next-Action server actions (`filterUserLibrary`, `redeemEntitlementAction`) are posted through a new `HumbleActionTransport` seam, with every golden and the real capture replayed against both.**

## What was built

- **Task 1 (tracer, `44da86af6`).** The action seam (`action.rs`: transport trait, `ActionSessionGuard` that closes on drop and on an aborted task, `NoActionTransport`), `ActionReplay` and `split_recorded` (`action/replay.rs`), the shared `OrderLog` and `Replay::without_header_pins` (`http/replay.rs`), `HumbleCtx.action` and `action_ids`, `adapter/session.rs`, the flight parser, the item mapping, the action-id discovery and cache, and `library_page` (one page). The `action_seam` tracer posts the one-item library golden page 1 through `ActionReplay`, parses it, and counts one open, one close and no next-action request on `Http`.
- **Task 2 (`d464afde4` red, `3fa9b0c88` green).** `get_library_orders`: cached or discovered id, one session on `/home/library` for the run, 300 ms gaps raced against shutdown, one stale re-scrape in the same session, the paging self-check, the totalDocs completeness check and the 200-page cap. 33 library goldens, 23 item goldens, the not_authenticated and success:false cases, the open-on-auth-host case, the real chunk scan and the HAR's four posts.
- **Task 3 (`00faad5a3` red, `8ef1d74b7` green).** `redeem_entitlement` (discovery from the key's page, a text post of `JSON.stringify([keyId, keyIntegrationId, "$undefined"])`, one stale re-discovery in the same session), the edge-block log classification, `AdapterError` with fixed categories, the hygiene tests, and the redeem delta. 25 reveal goldens.

## Evidence

- `cd src-tauri && cargo test -p gamelib-humble --lib --test http_replay`: lib 318 passed, http_replay 21 passed. Every `gamelib-humble` test binary passes except `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` (pre-existing, see Deferred issues).
- `cargo clippy -p gamelib-humble --all-targets -- -D warnings` clean; `cargo fmt -p gamelib-humble --check` clean; `cargo check -p gamelib-shortcuts` (the other crate that depends on gamelib-humble) clean.
- Acceptance greps: `cookie_store|cookies` in the crate's Cargo.toml is 0; `pub trait HumbleActionTransport` is 1; `Request::post` under `adapter/` is 0; the node deltas check exits 0.
- Mutation checks: changing `sort` to `mostRecentX` in the library post fails `every_library_golden_replays_through_the_two_seams` (case library-bare-cookie); adding the gamekey to a reveal log line fails `no_log_line_or_error_of_any_case_carries_a_value`; changing `SESSION_STATUS_UA` fails the two session-status tests.

## WIRE_HEADERS Accept-Encoding evidence

`recorded/real/WIRE_HEADERS.json`, the three `transport: "http"` entries (`session-status`, `library-page`, `chunk`): `fixedHeaders["accept-encoding"]` is `gzip, compress, deflate, br` and `responseCompression` is `gzip` in all three. The Rust GETs send `gzip, deflate, br` (`ACCEPT_ENCODING` in `session.rs`) and the tests assert both the sent value and that `responseCompression` is `gzip` for the kind. The crate's reqwest line gains `gzip`, `brotli` and `deflate`, which is the only Cargo.toml change besides the lock. Network was available, so the 7 new lock entries resolved with `cargo check`. No `cookies` feature is enabled.

## Session-status: Expired versus the goldens

The plan maps a 401 and a 302 to `auth.humblebundle.com` to session expired; the TS answered `unknown` for every non-200, and the goldens record `unknown`. Rust follows the plan, so `session-status-401` and `session-status-redirect-to-auth-host-not-followed` come back `Expired`. The test accepts `Expired` only for those two ids and only where the golden word is `unknown`; any other case must equal its golden. (A 500 and a null or unrecognised body stay `unknown`, as in the TS.)

## Item mapping port

`flight.rs::library_item_to_order_detail(item, zone)` ports `libraryItemToOrderDetail` with zod's loose-object output order: the key object is `redeemed_key_val, is_expired, key_type, human_name, machine_name, keyindex`, then `direct_redeem` and `expiry_date` when present; the order is `gamekey, tpkd_dict, human_name`. `$D` dates go through `js_date` (`flight_date_to_iso`). The 23 item goldens compare `to_json` text, so key order is part of the assertion.

## TDD

- Task 2 RED (`d464afde4`): `get_library_orders` was a stub returning a schema error; the library goldens, the open-on-auth-host case and the deltas test failed on assertions (for example `library-action-id-not-found-is-schema-error: result left "not implemented"`). The item goldens, the real sync scan, the HAR replay, the not_authenticated and success:false cases already passed because their units (flight.rs, library_page, discovery) were built in Task 1; the RED set is the paged run and the deltas. GREEN (`3fa9b0c88`) restored the run; the mutation check above confirms the goldens bite.
- Task 3 RED (`00faad5a3`): `redeem_entitlement` was a stub; the reveal goldens, the session-on-the-key's-page test and the Cloudflare test failed on assertions. The hygiene tests and the HAR order-page test passed at RED (the stub logs nothing), so the hygiene test was mutation-checked at GREEN instead. GREEN is `8ef1d74b7`.
- Two test assumptions were corrected after the RED commits, inside the GREEN commit and named in its message: the reveal golden count is 25, not 26, and `primedRedeemAction` in a reveal golden is a flag (the oracle's `b` x 42 id with the first chunk path), not an object.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in the plan] The Cloudflare golden has no Cloudflare markers**
- **Found during:** Task 3 (the reveal-403-cloudflare-style-html golden failed the `edgeBlock=true` assertion the plan implies).
- **Issue:** the recorded 403 body is a 72-byte `Just a moment...` stub with none of the markers (`cf-error-details`, `Cloudflare Ray ID`, `cf-footer-ip`, `Your IP`), so by the markers it is not an edge block.
- **Fix:** the two recorded 403s assert access_denied with `edgeBlock=false`; a scripted transport serving a body with the real page's markers asserts `edgeBlock=true`, the exact byte count, and that no address, ray id or marker text reaches a log line.
- **Files modified:** tests/http_replay.rs. **Commit:** `8ef1d74b7`.

**2. [Rule 2 - Missing critical] `Debug` that could print a key**
- **Found during:** self-review before the final commit. `Fetched<Vec<JsValue>>` and `FlightPage` derived `Debug`, and their items can hold a revealed `keyFormatted`.
- **Fix:** manual `Debug` printing the variant and counts only; `RedeemResult` and `RedeemRow` were written that way from the start.
- **Files modified:** adapter/mod.rs, adapter/flight.rs. **Commit:** `8ef1d74b7`.

**3. [Rule 3 - Blocking] Replay internals widened to share one order log**
- **Found during:** Task 1. `Replay`'s `Part`, `Exchange` and helper functions were private, and the action replay needs the same matching.
- **Fix:** they are `pub(crate)`; `Replay::from_exchanges` and `load_exchanges` were split out, and `without_header_pins` was added. No behaviour of the existing `Replay` changed (all 314 lib tests that existed pass).
- **Files modified:** http.rs, http/replay.rs. **Commit:** `44da86af6`.

**4. [Rule 3 - Blocking] A concurrent plan's staged rename was committed with Task 1**
- **Found during:** SUMMARY, reading `git show --stat`. `44da86af6` contains a 100% rename `.planning/todos/pending/2026-12-05-steam-watch-posix-already-running-at-play-is-never-tracked.md` to `completed/`, staged in the shared index by the parallel 90.3-09 run. It is content-neutral (no line changed) and 90.3-09 later committed the same path (`963b88524`). History was not rewritten (other commits sit on top). It is why the scoped commit count and the raw range count differ below.

**5. [Rule 3 - Blocking] The ledger append failed**
- `gsd_run windows append` refused all four entries: "Ledger table in .planning/WINDOWS.md disagrees with the fenced JSON entries ... for row id(s): 3". That is a pre-existing table/JSON disagreement in a file this plan does not own, and the dispatch says never hand-edit the rendered table, so no entry was written. The four entries to add once the ledger is repaired:
  - `unrun-verify` `library_action.rs`: no real Next-Action post has run through the shell webview against Cloudflare from this crate (94-29, 94-32).
  - `unrun-verify` `redeem.rs`: the redeem id was never discovered from a real order page (the HAR holds the page, not its chunks) and the real order address is `/home/library/content/<id>` (94-29, 94-32; address owed to 94-26).
  - `unrun-verify` `adapter/mod.rs`: `is_edge_block` is proven only by a scripted body, no recorded body carries the markers (94-32).
  - `deviation` `deltas.json`: two goldens differ from the TS by design (opaque redirect).

### Behaviour that changed (named, not hidden)

- A redirected post, wherever it points, is `SessionExpired` (two goldens, in deltas.json). A stale action id behind a redirect is not re-discovered; the next explicit refresh does it.
- A `success: false` result row is never read as a page; the TS parsed `not_authenticated` as an empty library.
- The GET `Accept-Encoding` drops `compress` (above).
- Session-status answers `Expired` where the TS answered `unknown` (above).

### Counts

- `commits: 5` is measured with `git rev-list --count --grep='(94-23)' 2cb5069f3..HEAD`. The unscoped range count is 8: three commits from the concurrent 90.3-09 and 90.3-10 runs landed on `main` in the same window (`963b88524`, `12374f857`, and a docs commit). The ledger file base is recorded as `plan_head_before`.
- `actuals.tokens` is chars/4 over the 14 files in the five 94-23 commits (Cargo.lock and the swept todo excluded). The estimate was 120000, so the plan came in at about 57 percent.

## Known Stubs

None. `redeem_entitlement` and `get_library_orders` are real. The `NoActionTransport` default is intentional: a context with no webview answers `Unavailable`, and 94-26 supplies the shell implementation.

## Threat Flags

None beyond the plan's register. Mitigations present: no cookie jar (`Cookie` is an explicit header, no `cookies` feature), no redirect is followed on any GET, no Http POST exists in `adapter/` (grep 0), the post path allowlist is enforced by the replay (header names must be lowercase and allowlisted), and logs and errors are fixed words and counts (asserted over every golden case).

## Deferred issues

- `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` fails because `recorded/real` exists since 94-10 (its tripwire says to un-ignore `the_real_capture_sends_no_header_the_seam_does_not_pin`). Not caused or touched here; logged in `deferred-items.md`.
- The real order page address is `/home/library/content/<id>` (94-10 deferred note), while the TS, the goldens and `redeem_entitlement` use `/home/library/<gamekey>` (`key_page_path`). 94-26 builds the reveal URL; `key_page_path` is the one place to change.
- Live checks owed: a real post through the webview under Cloudflare, and the redeem id discovered from a real order page (94-29, 94-32).

## Self-Check: PASSED

All ten created files exist; commits `44da86af6`, `d464afde4`, `3fa9b0c88`, `00faad5a3` and `8ef1d74b7` are ancestors of HEAD.
