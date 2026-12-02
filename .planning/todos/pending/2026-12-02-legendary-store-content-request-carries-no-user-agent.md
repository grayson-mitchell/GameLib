---
created: 2026-12-02T07:00:00.000Z
title: "The Rust store-content GET sends no User-Agent at all, where the TS sent axios's default, so a CDN that refuses an anonymous agent would only show up live"
area: legendary
files:
  - src-tauri/crates/gamelib-legendary/src/extra.rs (extra_from_api)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/recorded/extra/ (the store-content exchanges carry no user-agent)
severity: minor
platform: any
ready: live-gate
---

## Problem

91-18's `getExtraFromAPI` replays the recorded exchange, which pins `user-agent` absent: the oracle recorded the request as the TS code built it, before axios's Node adapter added its own `axios/<version>` agent on the wire. The engine `Fetch` seam (reqwest) adds no default agent, so the Rust request reaches `store-content.ak.epicgames.com` with none. Nothing offline can show whether that host answers an anonymous agent the way it answers `axios/1.x`; the GraphQL requests carry the `EpicGamesLauncher` agent for exactly that kind of refusal, and GitHub is known to answer an anonymous agent with 403 (engine `fetch.rs`).

## Solution

On the Phase 99 live checks, open a game page for an Epic title and read the description and requirements. If the host refuses, send `FetchRequest::gamelib_agent` on this request, name the difference as a key in `golden/extra/deltas.json` (the replay pins the recorded absence, so the pin has to be relaxed for that one header, not the recording edited) and re-run the golden.
