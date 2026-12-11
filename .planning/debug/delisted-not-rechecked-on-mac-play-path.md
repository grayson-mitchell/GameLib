---
status: diagnosed
trigger: "delisted-not-rechecked-on-mac-play-path: The macOS Play/install path (ensure_platforms_captured) must keep fetching a delisted Steam entry, so a relisted game can clear is_delisted; covered by one test."
created: 2026-12-08T00:00:00Z
updated: 2026-12-08T00:00:00Z
---

## Current Focus

hypothesis: Phase 90.4-04 (commit d46c6a8ad) put the `entry_is_fresh` gate INSIDE `Enricher::fetch_metadata_if_needed`; its first branch treats `is_delisted == true` as fresh. `ensure_platforms_captured` calls that same function, and in that caller the delisted branch is the ONLY way the gate can fire (the art+depot branch needs platformsCaptured==true, which `ensure_platforms_captured` already returned on). So a delisted entry is never re-fetched on the Mac Play/install path and `is_delisted` can never clear.
test: Read call chain; temporary unit test (reverted afterwards) driving ensure_platforms_captured with a delisted library entry and counting store calls
expecting: 0 store calls, Capture::Uncaptured on current code
next_action: run the temporary test, revert it, then return ROOT CAUSE FOUND (goal find_root_cause_only; do not fix)
bug_class: Bohrbug (deterministic, pure logic)

## Symptoms

expected: The macOS Play/install path (`ensure_platforms_captured` in `src-tauri/crates/gamelib-steamlaunch/src/enrich.rs`) keeps fetching a delisted entry whose platforms were never captured, so a relisted game can clear `is_delisted`. Delisted stays terminal for the refresh-stage gate (`needs_enrichment`) and the TS `memberReads.ts` gate; only this caller is exempt.
actual: User decided in UAT (90.4 test 1, review WR-01) that delisted must NOT be terminal on the Play/install path. Phase 90.4 added an `entry_is_fresh` gate inside `fetch_metadata_if_needed` that treats `is_delisted == true` as fresh; `ensure_platforms_captured` also calls `fetch_metadata_if_needed`, so a delisted game is never re-fetched there and stays flagged forever.
errors: None reported
reproduction: UAT Test 1 (decision test); reproduce by reading code or a failing unit test, no Mac needed
started: Phase 90.4-04 (d46c6a8ad, 2026-12-08)

## Eliminated

## Evidence

- timestamp: 2026-12-08
  checked: git log -S entry_is_fresh on gamelib-steamlaunch/src/enrich.rs
  found: introduced by e9649bd99 (RED stub) / d46c6a8ad (GREEN) "feat(90.4-04): a complete Steam entry is not enriched again"
  implication: regression window is exactly 90.4-04; before it fetch_metadata_if_needed had no freshness gate
- timestamp: 2026-12-08
  checked: enrich.rs fetch_metadata_if_needed (492-537) and entry_is_fresh (383-392)
  found: gate at 511-516 returns Fetch::Fresh before the syncing emit / slot / store call; entry_is_fresh branch 1 is `current["is_delisted"] == true`
  implication: any delisted library entry short-circuits
- timestamp: 2026-12-08
  checked: enrich.rs ensure_platforms_captured (742-775)
  found: returns AlreadyCaptured when raw platformsCaptured==true (747); otherwise fetches via fetch_metadata_if_needed(ctx, app_id, &ctx.owner.entry(app_id)) (751-753); the post-fetch wait only runs when `pending` contains app_id, which a Fresh return never sets
  implication: on Fresh, function returns Capture::Uncaptured with zero store calls
- timestamp: 2026-12-08
  checked: depot_signal_captured (372-377) vs platforms_captured (364-368)
  found: depot_signal_captured requires platformsCaptured==true; ensure_platforms_captured has already returned if that is true
  implication: inside this caller entry_is_fresh's art+depot branch can never be true; the only reachable Fresh cause is is_delisted. The gate is pure regression here, nothing else is lost by exempting it.
- timestamp: 2026-12-08
  checked: gamelib-steamcm/src/refresh/enrich.rs enrich_entry (123-249)
  found: Delisted details -> writes is_delisted:true, returns BEFORE setting platforms_captured (entry stays platformsCaptured unset); Enriched details -> game.is_delisted=false and entry.is_delisted=Some(false), platforms_captured=true
  implication: a delisted game never satisfies platforms_captured(), so ensure_platforms_captured always wants to fetch it; a fetch on a relisted game is exactly what writes is_delisted:false
- timestamp: 2026-12-08
  checked: other delisted gates
  found: TS memberReads.ts:162-172 (`!existing.is_delisted && ...`) and Rust needs_enrichment refresh/enrich.rs:79-83 both exclude delisted
  implication: ensure_platforms_captured was the only path that re-asked the store for a delisted game (pre-90.4-04)

- timestamp: 2026-12-08
  checked: TEMPORARY unit test (reverted; git shows enrich.rs clean) in enrich.rs `mod tests`: Fake ctx on darwin/arm64, library entry `{is_delisted:true, art_cover:""}`, no metadata, store call pre-released, then `ensure_platforms_captured(ctx, "900399")`
  found: `answer=Uncaptured store_calls=[]`; assertion `store_calls == ["900399"]` FAILED (left [], right ["900399"])
  implication: bug reproduced on current HEAD. A delisted entry gets zero store calls on the Mac capture path.
- timestamp: 2026-12-08
  checked: all callers
  found: fetch_metadata_if_needed non-test callers = ensure_platforms_captured (enrich.rs:752) and Request::Enrich in ops.rs:590-599 (op steamlaunch_enrich, fired by TS memberReads.ts which already gates on !is_delisted). entry_is_fresh sole production caller = enrich.rs:511. ensure_platforms_captured callers: play.rs:553, install_route.rs:314, route.rs:292 (check_bottle_eligibility), :953, :978 (windows_build_chosen), :1498 (uninstall_route).
  implication: exempting the capture path is safe; the op path keeps its terminal-delisted behaviour

## Resolution

root_cause: 90.4-04 (d46c6a8ad) placed the `entry_is_fresh` short-circuit inside the shared `Enricher::fetch_metadata_if_needed` (enrich.rs:511-516). Its first branch (enrich.rs:384-386) treats `is_delisted == true` as complete. `ensure_platforms_captured` (enrich.rs:742-775) reaches the fetch only when raw `platformsCaptured` is not true, and a delisted entry never gets `platformsCaptured` (enrich_entry's Delisted branch returns before setting it), so delisted entries always reach line 752, where the gate now answers Fetch::Fresh with no store call, no pending entry and no wait, and the function returns Capture::Uncaptured. Inside this caller the art+depot branch of entry_is_fresh is unreachable (depot_signal_captured needs platformsCaptured==true), so the delisted branch is the only thing the gate does here; it is a pure regression of the pre-90.4 behaviour. A relisted game can therefore never have is_delisted:false written (only a successful Enriched outcome does that, refresh/enrich.rs:195,213).
fix: (not applied; find_root_cause_only)
verification: (not applied) reproduced with a temporary failing unit test, reverted
files_changed: []
