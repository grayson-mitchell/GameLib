---
created: 2026-12-20
title: GOG product API is sent pt_BR, zh_Hans and nb_NO as its locale
area: gog
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-gog/src/library/reads.rs:207
  - src-tauri/src/engine_dispatch.rs:471
---

## Problem

Source: 92.2 code review WR-31. `product_api` puts `i18n.language()` straight into `?locale=`,
with an underscore. `library/install_info.rs:150` converts it to a hyphen for GOG. The effect on
api.gog.com is untested; the likely one is English changelog and description for those users.

## Solution

`.replace('_', "-")` before building the request, and pin the URL for `pt_BR` or `zh_Hans` in a
test.
