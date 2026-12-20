---
phase: quick-261220-gso
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-gog/src/http.rs
  - src-tauri/crates/gamelib-gog/tests/http_requests.rs
autonomous: true

must_haves:
  truths:
    - "Every identifier a GOG request builder puts into a URL path (user id, galaxy user id, app id, app name, store, game id, platform, client id) is percent-encoded with `encode_uri_component`, so an id holding `/`, `?`, `#` or `&` stays one path segment and cannot add a segment, a query or a fragment to a request that carries a bearer token"
    - "The `games_v2_request` locale is encoded with `search_param`, so a `lang` such as `en-US&expand=x` becomes one `locale` value and adds no query pair"
    - "Every recorded golden request still matches its builder for ordinary ids: the 237-request sweep in `http_requests.rs` passes with `HTTP_SWEEP_FLOOR` unchanged, and every other `gamelib-gog` golden family still passes"
  artifacts:
    - path: src-tauri/crates/gamelib-gog/src/http.rs
      provides: "The 14 request builders with no raw `{name}` interpolation into a URL string; path ids through `encode_uri_component`, query values through `search_param`"
    - path: src-tauri/crates/gamelib-gog/tests/http_requests.rs
      provides: "`every_interpolated_identifier_is_encoded`: a hostile id for each builder, its exact URL pinned"
  key_links:
    - from: src-tauri/crates/gamelib-gog/tests/http_requests.rs
      to: src-tauri/crates/gamelib-info/src/http.rs
      via: "the golden sweep replays each rebuilt request through `Replay`, whose `same_path` compares `Url::parse` paths (a raw `<USER_ID>` and an encoded `%3CUSER_ID%3E` normalise to the same path) and whose query check compares decoded pairs, so encoding ordinary ids leaves every recording matched"
---

<objective>
Close IN-05 of `92-REVIEW.md` (todo `.planning/todos/pending/2026-12-13-gog-request-builders-interpolate-ids-unencoded.md`):
encode every identifier the GOG request builders in `gamelib-gog/src/http.rs` interpolate into a URL.

Verified still present at HEAD `fae27421a3`: `users_request` encodes its id, but 11 URL literals still interpolate a
named value raw (lines 235, 256, 276, 291, 325, 345, 369, 378, 394, 436, 449). That is the review's ten lines plus
line 325, `product_request`'s `{app_name}`, which the review missed and which has the same defect.

Purpose: a stored id holding `/` or `?`, or a `lang` holding `&`, can change a request that carries the user's bearer
token. It is not exploitable today, because app names pass `is_plain_app_name` and user ids come from GOG's
credentials, but nothing in the builder enforces that.
Output: encoded builders, plus one test that pins each builder's URL for a hostile id.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-13-gog-request-builders-interpolate-ids-unencoded.md
@src-tauri/crates/gamelib-gog/src/http.rs
@src-tauri/crates/gamelib-gog/tests/http_requests.rs

Facts the planner measured (do not re-derive):
- `encode_uri_component` (http.rs 153) is JavaScript's `encodeURIComponent`. `search_param` (http.rs 179) is the
  `URLSearchParams` value serializer. Both are already in the file, and both leave `A-Z a-z 0-9 - _ .` unchanged, so
  every ordinary id the recordings hold encodes to itself. The recorded ids are numeric ids, `gog`, `osx`, `windows`,
  `en-US`, and the `<USER_ID>` / `<GALAXY_USER_ID>` placeholders.
- The placeholders are recorded raw in some cases (`galaxy-library.../users/<USER_ID>/releases`) and encoded in others
  (`presence.../users/%3CUSER_ID%3E/status`). Both already match, because `Replay::serve`
  (gamelib-info/src/http.rs 584-650) compares `Url::parse` paths, and `url` percent-encodes `<` and `>` in a path.
  Encoding the placeholder in the builder therefore yields the same parsed path.
- No caller pre-encodes an id. The callers are presence.rs 209/287, achievements.rs 50, playtime.rs 155/422,
  library/branches.rs 39, library/reads.rs 208/240 and library/gamesdb.rs 50/254/480, so encoding in the builder
  cannot double-encode anything.
- The `games_v2_request` locale is not a recorded golden quirk. The only recorded value is `en-US`, which reads the same
  encoded or raw. It is encoded like every other value (memory: TS parity quirks are fixed, not preserved).
- `meta_request` takes a whole URL from GOG's build listing and interpolates nothing. Leave it unchanged.
- Phase 98 (`.claude/worktrees/phase-98`) does not touch `http.rs` or `http_requests.rs`, so there is no merge risk.
  Sibling 261220-gsn edits `library/reads.rs`, the caller of `product_request`. Its `pt-BR` locale is unchanged by
  `search_param`, so the two items are independent.
- Build-cache trap, measured while planning: the shared gate target once failed to compile `gamelib-engine` with
  `E0432 unresolved import gamelib_i18n::LiveCatalog` (a stale artifact, since `LiveCatalog` is at
  gamelib-i18n/src/lib.rs 212). `cargo clean -p gamelib-i18n` against that target fixed it. With the fix, HEAD
  passed 7/7 in `http_requests`.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Pin a hostile id for every builder, then encode every interpolated URL value</name>
  <files>src-tauri/crates/gamelib-gog/tests/http_requests.rs, src-tauri/crates/gamelib-gog/src/http.rs</files>
  <behavior>
    New `#[test] fn every_interpolated_identifier_is_encoded()` in http_requests.rs, under "The builders' own
    contracts", next to `conditional_and_optional_headers_follow_the_ts_spread`, using `Rig::new()` for the ctx like its
    neighbours. Each line pins the exact `.url` string with `assert_eq!`:
    - `galaxy_releases_request("a/b?c", "t", None)` gives `https://galaxy-library.gog.com/users/a%2Fb%3Fc/releases`
    - `gamesdb_request(ctx, "g/o", "1?x", None, None, None)` gives `https://gamesdb.gog.com/platforms/g%2Fo/external_releases/1%3Fx`
    - `remote_config_request(ctx, "1/2")` gives `https://remote-config.gog.com/components/galaxy_client/clients/1%2F2?component_version=2.0.45`
    - `builds_request(ctx, "1/2", "osx#x", None, None)` gives `https://content-system.gog.com/products/1%2F2/os/osx%23x/builds?generation=2&_version=2`
    - `product_request(ctx, "5/6", "en", &[], None)` gives `https://api.gog.com/products/5%2F6?locale=en`
    - `games_v2_request(ctx, "5/6", Some("en-US&expand=x"))` gives `https://api.gog.com/v2/games/5%2F6?locale=en-US%26expand%3Dx`
    - `achievements_request(ctx, "1/2", "u/3", "t", "en-US")` gives `https://gameplay.gog.com/clients/1%2F2/users/u%2F3/achievements`
    - `sessions_get_request("1/2", "g/3", "t")` and `sessions_post_request("1/2", "g/3", "t", &1.into(), &2.into())` both give `https://gameplay.gog.com/games/1%2F2/users/g%2F3/sessions`
    - `presence_post_request(ctx, "u/1", "t", &PresencePayload::online("1", None))` and `presence_delete_request(ctx, "u/1", "t")` both give `https://presence.gog.com/users/u%2F1/status`
    - Ordinary values are unchanged: `games_v2_request(ctx, "5", Some("pt-BR"))` gives `https://api.gog.com/v2/games/5?locale=pt-BR`
    RED: run the test before touching http.rs. It must fail, on the galaxy_releases line at least.
  </behavior>
  <action>
    RED: add the test described in the behavior block. Every builder it calls is already in the file's
    `use gamelib_gog::http::{...}` list, so add no import. Run it and confirm it fails.

    GREEN, in http.rs: change each URL literal that interpolates a named value to positional `{}` arguments. Wrap
    each path value in `encode_uri_component(...)` and each query value in `search_param(...)`. That is the same
    shape `users_request` (lines 221-224) and `product_request`'s locale (lines 324-327) already use. Use
    positional `{}` with the encode call as the argument. Do not bind an encoded local and interpolate it as
    `{name}`, because the Task 2 gate counts every `{lowercase_name}` inside a URL string literal.
    - `galaxy_releases_request`: `user_id`.
    - `gamesdb_request`: `store` and `game_id`.
    - `remote_config_request`: `client_id`. Keep `?component_version=2.0.45` literal.
    - `builds_request`: `app_name` and `platform`. Keep the `?generation=2&_version=2` literal and the existing
      `password` handling.
    - `product_request`: `app_name`, the line the review missed. The locale and expand handling are already
      encoded and stay as they are.
    - `games_v2_request`: `app_name` through `encode_uri_component`, and `lang` through `search_param`. The `en-US`
      default stays. Rewrite its doc comment's last-but-one sentence ("The locale is written as the template does,
      unencoded.") to say the locale is encoded as a search-param value.
    - `achievements_request`: `app_id` and `user_id`.
    - `sessions_get_request` and `sessions_post_request`: `app_id` and `galaxy_user_id`.
    - `presence_post_request` and `presence_delete_request`: `user_id`.
    Leave `users_request`, `meta_request`, `redist_repository_request`, the `Authorization`/`X-Gog-Lc` headers and
    every body untouched. Doc comments keep their `<id>` notation, and no comment may hold a `{name}`-style URL.
    Do not change `HTTP_SWEEP_FLOOR` (237) or `UNRECORDED`. If the golden sweep fails, the encoding is wrong for an
    ordinary id. Fix the builder and never the floor or a recording.

    If the build stops on `E0432 unresolved import gamelib_i18n::LiveCatalog`, run
    `CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo clean -p gamelib-i18n` from
    `src-tauri` and retry. That is the stale-artifact trap from the context block, not a code defect.

    Prettier: both paths report `{ "ignored": false, "inferredParser": null }` from `npx prettier --file-info`, and
    `npx prettier --check` on them exits 2 ("No parser could be inferred"), so prettier cannot check Rust. The scoped
    formatter check for these files is `rustfmt --check` (HEAD exit 0), and it runs in Task 2.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test -p gamelib-gog --features harness --test http_requests 2>&1 | grep -E '^test |test result|panicked|^error|-->' | tail -25</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test -p gamelib-gog --features harness --lib http:: 2>&1 | grep -E 'test result|panicked|^error' | tail -10</automated>
  </verify>
  <done>
    RED was observed with the new test failing before the http.rs edit. After the edit `http_requests` reports
    `8 passed; 0 failed` (HEAD: 7), including `every_recorded_request_is_a_builders_request` with the floor still 237,
    and the `http::` lib unit tests pass.
  </done>
</task>

<task type="auto">
  <name>Task 2: Crate-wide regression, raw-interpolation gate, lint and format</name>
  <files>src-tauri/crates/gamelib-gog/src/http.rs, src-tauri/crates/gamelib-gog/tests/http_requests.rs</files>
  <action>
    Run every test in `gamelib-gog`, not only `http_requests`. The library, presence/playtime, saves and install
    golden families replay their flows through these builders with the `<USER_ID>` / `<GALAXY_USER_ID>`
    placeholders, so they prove the encoded placeholder still matches every recording. Run clippy on the crate and
    rustfmt on the two files. If anything fails, fix it in http.rs or http_requests.rs only, and touch no other file.
    Then run `graphify update .` from the repo root (`graphify-out/` is gitignored, so there is nothing to stage).
    Stage only the two files above by explicit path. Do not stage the unrelated dirty files in the main checkout
    (`92.3-HUMAN-UAT.md`, `.planning/debug/*`, the `.dmg`, other quick-batch dirs) and never run `git add -A`.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -cE '"https://[^"]*\{[a-z_]+\}' src-tauri/crates/gamelib-gog/src/http.rs  [HEAD=11 EXPECT==0]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -c 'fn every_interpolated_identifier_is_encoded' src-tauri/crates/gamelib-gog/tests/http_requests.rs  [HEAD=0 EXPECT>=1]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -cE 'const HTTP_SWEEP_FLOOR: usize =[[:space:]]237;' src-tauri/crates/gamelib-gog/tests/http_requests.rs  [HEAD=1 EXPECT>=1 GUARD MUTATION: Task 1 action, the sweep floor must not move to absorb a mismatch]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test -p gamelib-gog --features harness 2>&1 | grep -E 'test result|FAILED|panicked|^error' | tail -40</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo clippy -p gamelib-gog --features harness --all-targets 2>&1 | grep -E -A4 '^(warning|error)' | grep -E 'gamelib-gog/(src/http|tests/http_requests)\.rs' | head -20  [EXPECT no lines]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && rustfmt --check --edition 2021 crates/gamelib-gog/src/http.rs crates/gamelib-gog/tests/http_requests.rs >/dev/null 2>&1; echo "rustfmt exit=$?"  [HEAD exit=0 EXPECT exit=0]</automated>
  </verify>
  <done>
    No URL string literal in http.rs interpolates a named value. Every `gamelib-gog` test binary reports
    `0 failed`. Clippy names neither file. rustfmt exits 0 on both files. The commit holds exactly the two files.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| stored GOG credentials / library data -> request URL | `user_id`, `galaxyUserId`, app ids, store and platform names and the UI language are read from disk or config and written into URLs that carry the user's bearer token |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-gso-01 | Tampering | http.rs path builders (galaxy_releases, gamesdb, remote_config, builds, product, games_v2, achievements, sessions get/post, presence post/delete) | low | mitigate | Each path value goes through `encode_uri_component`, so `/ ? # &` cannot add a segment, query or fragment. Pinned by `every_interpolated_identifier_is_encoded` |
| T-gso-02 | Tampering | `games_v2_request` locale query | low | mitigate | `lang` goes through `search_param`, so `&` and `=` cannot add a query pair (for example `expand=`). Pinned by the `en-US&expand=x` case |
| T-gso-03 | Tampering | a path value that is exactly `.` or `..` | low | accept | Encoding cannot help here, because WHATWG URL parsing (the `url` crate, reqwest) treats `%2E` as a dot segment as well. App names pass `is_plain_app_name` (no dots), and user ids come from GOG. See Decision for user |
</threat_model>

<verification>
- `http_requests`: 8 passed (the new test plus the 7 from HEAD). The golden sweep compares 237 requests.
- Full `gamelib-gog` suite: 0 failed.
- Raw-interpolation gate: HEAD 11, after 0.
</verification>

<success_criteria>
Every interpolated identifier and query value in the GOG request builders is encoded. A hostile id is pinned for
every builder, and every golden recording still matches with the floor unchanged.
</success_criteria>

## Decision for user

None is needed to execute this plan. One residual is recorded rather than built. A path value that is exactly `.` or
`..` is still read as a dot segment after encoding, because the URL standard treats `%2E` as `.`. Closing that needs
the builders to reject such ids, which means a signature change to `Result`, or validation where the GOG credentials
are loaded. That is beyond the todo's fix. App names already cannot be dots (`is_plain_app_name`), and user ids come
from GOG. Conservative choice: leave it as it is. A follow-up todo can be filed if wanted.

<output>
Create `.planning/quick/261220-gso-some-gog-request-builders-interpolate-identifiers-into-urls/261220-gso-SUMMARY.md` when done
</output>
