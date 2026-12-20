---
phase: quick-261220-gsn
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-gog/src/library/reads.rs
  - src-tauri/crates/gamelib-gog/src/library/install_info.rs
  - src-tauri/crates/gamelib-gog/tests/product_locale.rs
  - src-tauri/crates/gamelib-gog/Cargo.toml
  - src-tauri/Cargo.lock
autonomous: true

must_haves:
  truths:
    - "With the UI in Brazilian Portuguese, the GOG product request goes to `https://api.gog.com/products/<id>?locale=pt-BR`, not `locale=pt_BR`"
    - "zh_Hans, zh_Hant and nb_NO are sent as zh-Hans, zh-Hant and nb-NO; English is still sent as `en`, so every recorded golden product request is unchanged"
    - "The product API and the install-info language preference spell the UI language the same way, from one helper"
  artifacts:
    - path: src-tauri/crates/gamelib-gog/src/library/reads.rs
      provides: "pub(crate) fn gog_locale(ctx) and product_api sending it as ?locale="
    - path: src-tauri/crates/gamelib-gog/tests/product_locale.rs
      provides: "product_api URL pinned for pt_BR, zh_Hans, zh_Hant, nb_NO and en over a capturing Http; ui_languages pinned for pt_BR"
  key_links:
    - from: src-tauri/crates/gamelib-gog/src/library/reads.rs
      to: src-tauri/crates/gamelib-gog/src/http.rs
      via: "product_api -> gog_locale(ctx) -> product_request(ctx, app_name, &locale, expand, token) -> search_param"
    - from: src-tauri/crates/gamelib-gog/src/library/install_info.rs
      to: src-tauri/crates/gamelib-gog/src/library/reads.rs
      via: "ui_languages uses reads::gog_locale instead of its own replace"
---

<objective>
Send the GOG product API the UI language as GOG spells a locale (`pt-BR`, `zh-Hans`, `nb-NO`), not as the
shipped catalog directory is named (`pt_BR`, `zh_Hans`, `nb_NO`). Todo:
`.planning/todos/pending/2026-12-20-gog-product-api-locale-uses-underscore.md` (92.2 review WR-31).

The problem still exists at HEAD (checked 2026-12-20):
- `src-tauri/crates/gamelib-gog/src/library/reads.rs:207-208`: `product_api` takes
  `ctx.launch.engine.i18n.language()` and passes it straight to `product_request`.
- `LiveCatalog::language()` / `Catalog::language()` (`src-tauri/crates/gamelib-i18n/src/lib.rs:130-135, 280-283`)
  answer the resolved shipped directory name from `SHIPPED_LANGUAGES` (`nb_NO`, `pt_BR`, `zh_Hans`, `zh_Hant` carry an
  underscore).
- `product_request` (`src-tauri/crates/gamelib-gog/src/http.rs:317-337`) runs the locale through `search_param`, which
  keeps `_` (http.rs:183), so the URL is `?locale=pt_BR`.
- `install_info.rs:148-153` (`ui_languages`) already converts with `.replace('_', "-")` for GOG; `product_api` does not.

Callers of `product_api` that get the fix: `reads.rs:228` (linux installer languages), `reads.rs:450` (changelog),
`library/mod.rs:472` (the `gog_product_api` op), `library/updates.rs:124`, `game/update.rs:138`. The shell wiring the
todo names (`src-tauri/src/engine_dispatch.rs:471`, `LiveCatalog::following` over the profile language) needs no change:
the conversion belongs at the GOG call, not in the catalog, which other stores and the Humble digest date read as the
directory name.

Purpose: GOG users in those UI languages get the localized description and changelog instead of whatever GOG answers an
unrecognized locale with.
Output: one helper, the fixed `product_api`, `ui_languages` on the same helper, and a test pinning the URL.

Scope: only the underscore spelling, as the todo asks. Bare codes such as `de` or `pt` are sent unchanged, as today.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-20-gog-product-api-locale-uses-underscore.md
@src-tauri/crates/gamelib-gog/src/library/reads.rs (lines 1-30 imports, 179-236 product_api)
@src-tauri/crates/gamelib-gog/src/library/install_info.rs (lines 14-35 imports, 144-153 ui_languages)
@src-tauri/crates/gamelib-gog/tests/common/mod.rs (lines 105-185: launch_ctx_timed, the LaunchCtx shape to copy)
@src-tauri/crates/gamelib-gog/Cargo.toml

Interfaces the executor needs (read, not to be re-derived):
- `gamelib_engine::ctx::EngineCtx::new(host: Arc<StoreHost>, clock: Arc<dyn Clock>, platform: Platform, paths: EnginePaths, shutdown: Shutdown)`
  and `.with_i18n(i18n: Arc<gamelib_i18n::Catalog>)` (engine ctx.rs:251, 322).
- `gamelib_i18n::Catalog::load(locales_dir: &Path, language: &str) -> Catalog` never fails; the resolved `language()`
  comes from `SHIPPED_LANGUAGES` alone, so a locales dir with no files still yields `pt_BR` etc.
- `gamelib_gog::ctx::GogCtx::new(launch: Arc<LaunchCtx>, paths: GogPaths, platform: Platform)` and
  `.with_http(http: Arc<dyn Http>)` (ctx.rs:110, 144); `GogPaths::derive(app_folder, user_data, tools_path)`.
- `gamelib_gog::http::{Http, HttpFuture, Request, Response}`; `Http::send(&self, request: Request) -> HttpFuture<'_>`
  (see the `Hostile` impl at tests/http_requests.rs:701-716 for the exact shape).
- `gamelib_gog::library::reads::product_api(ctx, app_name, expand, token) -> Option<ProductResponse>` (pub);
  `gamelib_gog::library::install_info::ui_languages(ctx) -> Vec<String>` (pub).

Batch notes:
- Sibling 261220-gso edits `src-tauri/crates/gamelib-gog/src/http.rs` and `tests/http_requests.rs`. This plan touches
  neither: the fix lives in reads.rs and the test in a new file, so there is no ordering dependency. Do not edit http.rs
  or http_requests.rs here.
- Sibling 261220-gsm edits `game/update.rs`, a caller of `product_api`; `product_api`'s signature does not change.
- Phase 98 (`.claude/worktrees/phase-98`, never touch it) changes none of the gog source files above. It adds a
  `gamelib-app` package to `src-tauri/Cargo.lock` about 100 lines above the `gamelib-gog` block; the one-line addition
  this plan causes there is low merge risk.
- The main checkout has unrelated uncommitted files (92.3-HUMAN-UAT.md, .planning/debug/*, a .dmg). Stage only the
  paths in `files_modified` by name; never `git add -A` or `git add .`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Pin the product API URL in a non-English UI, then send GOG's spelling</name>
  <files>src-tauri/crates/gamelib-gog/tests/product_locale.rs, src-tauri/crates/gamelib-gog/Cargo.toml, src-tauri/Cargo.lock, src-tauri/crates/gamelib-gog/src/library/reads.rs</files>
  <behavior>
    - product_api over a context whose catalog is pt_BR sends exactly `https://api.gog.com/products/1207658930?locale=pt-BR&expand=changelog` (one request, captured).
    - The same for zh_Hans -> zh-Hans, zh_Hant -> zh-Hant, nb_NO -> nb-NO.
    - The default (English) catalog still sends `locale=en`.
    - The test fails at HEAD with `locale=pt_BR` and passes after the fix.
  </behavior>
  <action>
RED first. In `src-tauri/crates/gamelib-gog/Cargo.toml` `[dev-dependencies]`, add `gamelib-i18n = { path = "../gamelib-i18n" }`
with a one-line comment above it in the file's style (the tests build an `EngineCtx` in a given UI language; an
in-repo crate gamelib-engine already depends on, so no new package). Leave `[dependencies]` and its allow-list comment
alone: this is a dev-dependency only.

Create `src-tauri/crates/gamelib-gog/tests/product_locale.rs`:
- Module doc comment: what it pins (the product API is sent the UI language as GOG spells a locale, quick 261220-gsn,
  92.2 WR-31) in the crate's plain-sentence comment style.
- `#![cfg(feature = "harness")]` like `http_requests.rs`.
- A capturing transport: a struct holding `Mutex<Vec<String>>`, implementing `Http` by pushing `request.url` and
  answering `Ok(Response { status: 200, headers: Vec::new(), body: b"{}".to_vec() })` in a `Box::pin(async move ...)`.
  The test keeps an `Arc` of it and hands a clone to the context as `Arc<dyn Http>`.
- A context builder `fn ctx_in(language: Option<&str>, root: &Path, http: Arc<dyn Http>) -> GogCtx` that copies the
  shape of `common::launch_ctx_timed` (tests/common/mod.rs:132-185: EngineCtx::new with `StoreHost::new()`,
  `SystemClock`, `EnginePlatform::Linux`, the `EnginePaths` under `root`, `Shutdown::new()`; KnownFixCtx, WineCtx,
  InfoCtx; `LaunchCtx::new`), adding `.with_i18n(Arc::new(Catalog::load(&root.join("locales"), language)))` to the
  EngineCtx chain when `language` is `Some`, then `GogCtx::new(launch, GogPaths::derive(root, root, &root.join("tools")), Platform::Linux).with_http(http)`.
  Do not edit `tests/common/mod.rs` (shared by many test files and by sibling batch items); do not `mod common;` unless
  you need `StatusPageUp` for `with_fetch` — `product_api` never fetches, so it is not needed. Use `tempfile::tempdir()`
  for `root`. No child process is spawned, so the fake-HOME rule does not apply.
- `#[tokio::test] async fn the_product_api_is_sent_the_ui_language_as_gog_spells_it()`: for each of
  `("pt_BR", "pt-BR")`, `("zh_Hans", "zh-Hans")`, `("zh_Hant", "zh-Hant")`, `("nb_NO", "nb-NO")` build a fresh context
  and capture, call `product_api(&ctx, "1207658930", &["changelog"], None).await`, assert it is `Some`, and assert the
  captured URLs equal exactly one `https://api.gog.com/products/1207658930?locale=<expected>&expand=changelog`, with the
  language in the assertion message.
- `#[tokio::test] async fn an_english_ui_still_sends_en()`: `language: None` (the default catalog), assert the one
  captured URL ends `?locale=en&expand=changelog`. This is the case every recorded golden uses, so it guards them.

Run it and confirm it FAILS on the pt_BR row with `locale=pt_BR` before touching reads.rs (record that in the summary).

GREEN. In `src-tauri/crates/gamelib-gog/src/library/reads.rs`, in the `api.gog.com` section above `product_api`, add
`pub(crate) fn gog_locale(ctx: &GogCtx) -> String` returning `ctx.launch.engine.i18n.language()` with every underscore
replaced by a hyphen (the same `str::replace` call install_info.rs:150 makes today), with a doc comment: the UI language as GOG spells a locale, the shipped catalog name with a hyphen (`pt_BR` is
`pt-BR`, `zh_Hans` is `zh-Hans`, `nb_NO` is `nb-NO`), `en` unchanged. In `product_api`, replace the `language` binding
with `let locale = gog_locale(ctx);` and pass `&locale` to `product_request`. Update `product_api`'s doc line so it says
the request carries the UI language in GOG's spelling. Do not change `product_request` or anything in http.rs.

Run the test again: green. Then `cargo fmt -p gamelib-gog` and check the diff is only your files.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && out=$(CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test -p gamelib-gog --test product_locale 2>&1); rc=$?; printf '%s\n' "$out" | grep -E 'FAILED|panicked|^error|^test result:' | tail -15; [ $rc -eq 0 ] && cargo fmt --check -p gamelib-gog && test "$(grep -v '^\s*//' crates/gamelib-gog/src/library/reads.rs | grep -c 'fn gog_locale')" -eq 1 # [HEAD=0 EXPECT==1]. Prettier check omitted: .rs, Cargo.toml and Cargo.lock all probe {"ignored": false, "inferredParser": null} (no parser), so --check would match nothing; cargo fmt is the formatter gate here.</automated>
  </verify>
  <done>product_locale.rs exists with both tests; it was observed red at `locale=pt_BR` and is now green; reads.rs has `gog_locale` and `product_api` sends `locale=pt-BR` for a pt_BR UI and `locale=en` for English.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Put the install-info language preference on the same helper and prove nothing recorded moved</name>
  <files>src-tauri/crates/gamelib-gog/src/library/install_info.rs, src-tauri/crates/gamelib-gog/tests/product_locale.rs</files>
  <behavior>
    - ui_languages over a pt_BR context is `["pt-BR", "en"]`; over the default catalog it is `["en", "en"]` (today's output, unchanged).
    - Every existing gamelib-gog test, including the golden library reads (the recorded `getProductApi` cases) and http_requests, still passes.
  </behavior>
  <action>
In `src-tauri/crates/gamelib-gog/src/library/install_info.rs`, add `gog_locale` to the existing `use super::reads::{...}`
import and make `ui_languages` return `vec![gog_locale(ctx), "en".to_string()]`, removing its own inline
underscore-to-hyphen call so there is one spelling of the conversion in the crate. Keep its doc comment's meaning
(catalog language in GOG's spelling, then English; Decision 2) and point it at `reads::gog_locale`; do not quote the
removed call in any comment in install_info.rs (the verify gate counts it on non-comment lines, but keep the file
free of it anyway).

In `tests/product_locale.rs`, add `#[test] fn the_install_info_languages_use_the_same_spelling()` (plain test; build the
context with the same `ctx_in` helper and a capture that is never called): pt_BR gives `["pt-BR", "en"]`, the default
catalog gives `["en", "en"]`.

Then run the whole crate's tests, clippy and fmt (commands in verify). Every recorded golden uses the default English
catalog, so no fixture or golden should change; if one does, stop and report it rather than re-recording.

Commit (both tasks may be one commit or two) staging only the five `files_modified` paths by name.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && export CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target; out=$(cargo test -p gamelib-gog 2>&1); rc=$?; printf '%s\n' "$out" | grep -E 'FAILED|panicked|^error|^test result:' | grep -vE '^test result: ok\. 0 passed' | tail -25; [ $rc -eq 0 ] && out=$(cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings 2>&1); c=$?; printf '%s\n' "$out" | grep -E '^(warning|error)' | head -15; [ $rc -eq 0 ] && [ $c -eq 0 ] && cargo fmt --check -p gamelib-gog && test "$(grep -v '^\s*//' crates/gamelib-gog/src/library/install_info.rs | grep -c "replace('_'")" -eq 0 # [HEAD=1 EXPECT==0]. Prettier check omitted: only .rs paths written, which probe {"ignored": false, "inferredParser": null}.</automated>
  </verify>
  <done>`ui_languages` calls `gog_locale`; install_info.rs has no `replace('_'` of its own; the full gamelib-gog suite, clippy -D warnings and cargo fmt --check are green; no fixture changed; only the five declared paths are committed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| GameLib -> api.gog.com | The product request carries the UI language in its query and, for some callers, a bearer token |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-gsn-01 | Tampering | reads.rs gog_locale -> product_request query | low | accept | The value is a `SHIPPED_LANGUAGES` entry resolved by gamelib-i18n (a closed list of letters and underscores), the replace only swaps `_` for `-`, and `product_request` still passes it through `search_param`; no user text reaches the query |
| T-gsn-02 | Information disclosure | tests/product_locale.rs capture | low | accept | The capture records URLs only, holds no token (every call passes `None`), and lives in a tempdir context with no real profile |
</threat_model>

<verification>
- `cargo test -p gamelib-gog --test product_locale` was red at `locale=pt_BR` before the reads.rs change and is green after.
- `cargo test -p gamelib-gog` (all tests, goldens included), clippy `-D warnings` and `cargo fmt --check -p gamelib-gog` pass, with CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target.
- `git diff --name-only HEAD~N` for this task's commits lists only the five `files_modified` paths.
</verification>

<success_criteria>
- A pt_BR, zh_Hans, zh_Hant or nb_NO UI sends `?locale=pt-BR` / `zh-Hans` / `zh-Hant` / `nb-NO` to api.gog.com/products.
- English still sends `?locale=en`; no golden fixture changed.
- One conversion helper (`reads::gog_locale`) serves both the product API and the install-info language preference.
</success_criteria>

<output>
Create `.planning/quick/261220-gsn-gog-product-api-is-sent-pt-br-zh-hans-and-nb-no-as-its-local/261220-gsn-SUMMARY.md` when done.
</output>
