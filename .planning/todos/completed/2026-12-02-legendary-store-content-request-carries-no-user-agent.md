---
created: 2026-12-02T07:00:00.000Z
title: "The Rust store-content GET sends no User-Agent at all, where the TS sent axios's default, so a CDN that refuses an anonymous agent would only show up live"
area: legendary
files:
  - src-tauri/crates/gamelib-legendary/src/extra.rs (extra_from_api)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/recorded/extra/ (the store-content exchanges carry no user-agent)
severity: minor
platform: any
ready: code
---

## Problem

91-18's `getExtraFromAPI` replays the recorded exchange, which pins `user-agent` absent: the oracle recorded the request as the TS code built it, before axios's Node adapter added its own `axios/<version>` agent on the wire. The engine `Fetch` seam (reqwest) adds no default agent, so the Rust request reaches `store-content.ak.epicgames.com` with none. Nothing offline can show whether that host answers an anonymous agent the way it answers `axios/1.x`; the GraphQL requests carry the `EpicGamesLauncher` agent for exactly that kind of refusal, and GitHub is known to answer an anonymous agent with 403 (engine `fetch.rs`).

## Solution

On the Phase 99 live checks, open a game page for an Epic title and read the description and requirements. If the host refuses, send `FetchRequest::gamelib_agent` on this request, name the difference as a key in `golden/extra/deltas.json` (the replay pins the recorded absence, so the pin has to be relaxed for that one header, not the recording edited) and re-run the golden.

## Decision

2026-12-09, operator (91.2 D-54): folded into 91.2 batch C (D-48), in the extra-info plan with the D-52 slug fix. Set
an explicit User-Agent on the reqwest client now, rather than waiting for a live refusal on the Phase 99 checks. The
replay pins the recorded absence, so the change is named in `golden/extra/deltas.json` as the Solution describes.

## Resolution 2026-12-10

Fixed in 68d9c0e136 (91.2-18, D-54): the store-content GET goes through `axios_client_get` and carries the GameLib User-Agent; delta key legendary-extra-store-content-sends-the-gamelib-agent (the replay relaxes the recorded absence for that one header; the recordings are not edited). The Phase 99 live check of an Epic game page (description and requirements) still applies.

