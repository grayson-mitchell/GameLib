---
created: 2026-12-02T07:00:00.000Z
title: "The extra-info GraphQL queries are built by pasting the namespace into the query text, and the slug is pasted into the store-content URL"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:115-275 (getProductSlug, getExtraFromGraphql)
  - src-tauri/crates/gamelib-legendary/src/extra.rs (SLUG_QUERY, SANDBOX_QUERY, query_text, extra_from_api)
severity: minor
platform: any
ready: code
---

## Problem

Copied by 91-18 as the TS has it (D-15, T-91-41 accepted). `getProductSlug` and `getExtraFromGraphql` build the GraphQL query by template-literal interpolation of `namespace`, so a namespace containing a double quote or a brace changes the query rather than being a value of it. The same goes for the slug put into `https://store-content.ak.epicgames.com/api/<lang>/content/products/<slug>`: `pageSlug` comes from Epic's answer and is not encoded, and a non-string `pageSlug` is interpolated as its JavaScript text (`7`, `null`, `[object Object]`). The namespace comes from legendary's own metadata and the slug from Epic's own endpoint, not from user input, which is why the risk is accepted. The Rust query text is byte for byte the TS template (the recording pins it).

## Solution

Send the namespace as a GraphQL variable (`query($ns: String!) { ... catalogNs(namespace: $ns) ... }` with `variables`) and percent-encode the slug as a path segment. That changes the request body, so the `recorded/extra` exchanges for the two GraphQL requests must be re-recorded against the live endpoint first; do not hand-edit them. Reject a `pageSlug` that is not a string instead of printing its JavaScript text.
