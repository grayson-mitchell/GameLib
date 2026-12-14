---
created: 2026-12-13T12:00:00.000Z
title: "Some GOG request builders interpolate identifiers into URLs without encoding"
area: gog
files:
  - src-tauri/crates/gamelib-gog/src/http.rs:235,256,276,291,345,369,378,394,436,449 (the raw interpolations)
  - src-tauri/crates/gamelib-gog/tests/fixtures/golden/ (the recordings that pin a request URL)
severity: minor
platform: any
ready: code
---

## Problem

IN-05 of `92-REVIEW.md`. `users_request` runs the user id through `encode_uri_component`, but `galaxy_releases_request`,
`achievements_request`, the two playtime session builders and both presence builders put `user_id` or `galaxy_user_id` into
the path raw. `games_v2_request` writes `lang` into the query raw, and `gamesdb_request` and `builds_request` do the same for
the store, id and platform. Most callers validate the app name with `is_plain_app_name`, and the user ids come from GOG's
credentials, so this is not exploitable today. A `lang` such as `en-US&expand=x`, or a stored `galaxyUserId` containing `/`,
would still alter the request, and a bearer token is attached to it.

## Solution

The review's fix: encode every interpolated segment with `encode_uri_component` and the query values with `search_param`. If
the unencoded `games_v2_request` locale is a recorded golden quirk, keep that one as a recorded unencoded locale and encode
the rest. Check that every golden request URL still matches for ordinary ids.

From 92-REVIEW.md, deferred by 92-35.
