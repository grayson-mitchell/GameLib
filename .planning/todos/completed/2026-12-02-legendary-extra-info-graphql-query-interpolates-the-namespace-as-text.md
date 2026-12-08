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
status: "RESOLVED 2026-12-09 by 91.1-23 for the namespace: `extra_info` sends it as the GraphQL variable `$ns` (`query ($ns: String!) { ... namespace: $ns ... }` with `variables`), so a namespace holding a quote or a brace is a value of the query, never part of its text (`extra.rs` unit test `the_namespace_is_a_graphql_variable_and_never_part_of_the_query_text`). The live endpoint answered the same document for both forms. The recorded exchanges were not hand-edited: the replay (`golden_extra.rs`) puts the golden body into the variable shape for the comparison and serves the recording with the TS body put back, under the named delta `legendary-extra-info-graphql-query-interpolates-the-namespace-as-text` in golden/extra/deltas.json. The slug put into the store-content URL and the non-string `pageSlug` are split out into 2026-12-09-legendary-extra-info-slug-is-pasted-into-the-store-content-url.md, which stays pending."
resolves_phase: "91.1"
---

## Problem

Copied by 91-18 as the TS has it (D-15, T-91-41 accepted). `getProductSlug` and `getExtraFromGraphql` build the GraphQL query by template-literal interpolation of `namespace`, so a namespace containing a double quote or a brace changes the query rather than being a value of it. The same goes for the slug put into `https://store-content.ak.epicgames.com/api/<lang>/content/products/<slug>`: `pageSlug` comes from Epic's answer and is not encoded, and a non-string `pageSlug` is interpolated as its JavaScript text (`7`, `null`, `[object Object]`). The namespace comes from legendary's own metadata and the slug from Epic's own endpoint, not from user input, which is why the risk is accepted. The Rust query text is byte for byte the TS template (the recording pins it).

## Solution

Send the namespace as a GraphQL variable (`query($ns: String!) { ... catalogNs(namespace: $ns) ... }` with `variables`) and percent-encode the slug as a path segment. That changes the request body, so the `recorded/extra` exchanges for the two GraphQL requests must be re-recorded against the live endpoint first; do not hand-edit them. Reject a `pageSlug` that is not a string instead of printing its JavaScript text.
