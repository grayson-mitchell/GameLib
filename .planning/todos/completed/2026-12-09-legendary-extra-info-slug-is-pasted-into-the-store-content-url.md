---
created: 2026-12-09T00:00:00.000Z
title: "The extra-info store-content URL is built by pasting the slug into it unencoded, and a non-string pageSlug is printed as its JavaScript text"
area: legendary
files:
  - src-tauri/crates/gamelib-legendary/src/extra.rs (fetch_slug, js_text_opt, extra_from_api)
  - src/backend/storeManagers/legendary/games.ts:115-275 (getProductSlug)
severity: minor
platform: any
ready: code
---

## Problem

Split out of 2026-12-02-legendary-extra-info-graphql-query-interpolates-the-namespace-as-text (91.1-23 fixed the namespace half). `pageSlug` comes from Epic's GraphQL answer and goes into `https://store-content.ak.epicgames.com/api/<lang>/content/products/<slug>` with no encoding, and a `pageSlug` that is not a string is put there as its JavaScript text (`7`, `null`, `[object Object]`, `js_text_opt`). The slug comes from Epic's own endpoint, not from user input, which is why the risk was accepted when the TS was ported.

## Solution

Percent-encode the slug as a path segment only after checking that Epic's real slugs never hold a `/` the store-content API expects unencoded (ask the live endpoint with a few namespaces first; a slug such as `game/edition` would break if its slash were encoded), and reject a `pageSlug` that is not a string instead of printing its JavaScript text. The recorded exchanges pin the slug URL byte for byte, so this is a named delta in `golden/extra/deltas.json` with its replay rule, as the namespace fix is.

## Resolution 2026-12-10

Slug encoding fixed in c235bf6ea3 (91.2-18, D-52a): per-segment percent-encoding with the slash between segments kept, an empty, `.` or `..` segment refused; delta key legendary-extra-slug-is-encoded-per-segment. The non-string `pageSlug` half is fixed in b3123baaf6 (91.2-18, D-52a): `pageSlug` is read only as a JSON string; anything else logs once, makes no store-content request and uses the title slug; delta key legendary-extra-non-string-slug-is-no-slug.
