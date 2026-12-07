---
phase: quick-261205-ugd
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/backend/storeManagers/steam/bridge/bridge-allowlist.json
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src/backend/storeManagers/steam/bridge/allowlist.ts
  - src/backend/storeManagers/steam/bridge/bridgeRoute.ts
  - src/backend/storeManagers/steam/bridge/__tests__/allowlist.test.ts
  - src/backend/storeManagers/steam/bridge/__tests__/bridgeRuntime.test.ts
  - src/backend/storeManagers/steam/bridge/__tests__/bridgeRoute.test.ts
  - src/common/types/steam.ts
  - src/backend/storeManagers/steam/session/launchReplies.ts
  - src/backend/storeManagers/steam/session/__tests__/launchReplies.test.ts
  - src/frontend/state/SteamBridgeRouteNotice.ts
  - src/frontend/state/__tests__/SteamBridgeRouteNotice.test.ts
  - src/frontend/screens/Game/GamePage/components/bridgeRouteDisplay.ts
  - src/frontend/screens/Game/GamePage/components/__tests__/bridgeRouteDisplay.test.ts
  - src/frontend/screens/Library/components/InstallModal/steamBridgeRouteLine.ts
  - src/frontend/screens/Library/components/InstallModal/__tests__/steamBridgeRouteLine.test.ts
  - public/locales/*/gamelib.json
  - public/locales/*/gamelib.mt.json
  - meta/bridgeCensus.ts
  - meta/__tests__/bridgeCensus.test.ts
  - .planning/todos/completed/2026-12-05-steam-bundled-known-bad-list-is-empty.md
files_deleted:
  - .planning/todos/pending/2026-12-05-steam-bundled-known-bad-list-is-empty.md
autonomous: true
requirements:
  - "todo:2026-12-05-steam-bundled-known-bad-list-is-empty"

estimate:
  tokens: 130000
  raw_tokens: 130000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "The bundled `bridge-allowlist.json` has no knownBad key and is still `version: 2`, and every reader still loads its 4 seed ids: the Rust route (`allowlist()` does not fall back to empty), the Rust Refresh read (`gamelib-steamsvc`), and the TS allowlist (no throw at module load)"
    - "A CEG title (scan verdict `drm: 'ceg'` or a known fix with `drm: \"ceg\"`) still routes bottle / `known-bad` / `drm-wrapped` with its notice (route row 4). Every recorded route golden case replays unchanged: `golden route: compared 105 floor 105` and `golden route bridge-route: compared 53 floor 53`"
    - "The known-bad reason taxonomy is `drm-wrapped` alone, in Rust `KnownBadReason`, in TS `SteamBridgeKnownBadReason` and in the `launchReplies` reply validator. A Rust reply that carries a retired reason is rejected. The wire values `known-bad` and `drm-wrapped` and the `knownBadReason` field name are unchanged"
    - "The three UI reason maps and every locale's `steam.bridge.knownBad` block hold only `drmWrapped`. The catalogue parity test, `lint-translations:gamelib` (23328 findings, 0 hard failures) and the churn guard are unchanged"
    - "The bridge census no longer reads the allowlist's knownBad field. Its known-bad rows come only from detected CEG markers"
    - "The todo is in `.planning/todos/completed/` with a `## Resolution (2026-12-05)` section, and `pnpm planning-gates` passes 12/12"
  artifacts:
    - path: "src/backend/storeManagers/steam/bridge/bridge-allowlist.json"
      provides: "the bundled allowlist: version 2 and the seed list only"
      contains: "\"version\": 2"
    - path: "src-tauri/crates/gamelib-steamlaunch/src/route.rs"
      provides: "the allowlist parse with no knownBad field, a `BridgeRouteInput` with no bundled reason, the single-variant `KnownBadReason`, and a unit test that fails if the bundled file stops parsing"
      contains: "route_bundled_allowlist_still_reads_every_seed"
    - path: "src/backend/storeManagers/steam/bridge/allowlist.ts"
      provides: "the zod schema with `version` and `seed` only, and `bridgeAllowlist` with `seedIds()` and `has()` only"
      contains: "261205-ugd"
    - path: "src/common/types/steam.ts"
      provides: "`SteamBridgeKnownBadReason` narrowed to `'drm-wrapped'`"
      contains: "SteamBridgeKnownBadReason"
    - path: ".planning/todos/completed/2026-12-05-steam-bundled-known-bad-list-is-empty.md"
      provides: "the closed todo with its Resolution section"
      contains: "## Resolution (2026-12-05)"
  key_links:
    - from: "src-tauri/crates/gamelib-steamlaunch/src/route.rs"
      to: "src/backend/storeManagers/steam/bridge/bridge-allowlist.json"
      via: "`include_str!` of `ALLOWLIST_JSON`, parsed by `allowlist()`. A required field missing from the JSON makes the parse fall back to an empty list"
      pattern: "ALLOWLIST_JSON"
    - from: "src/backend/storeManagers/steam/bridge/allowlist.ts"
      to: "src/backend/storeManagers/steam/bridge/bridge-allowlist.json"
      via: "static JSON import, `bridgeAllowlistSchema.parse` at module load (throws when malformed)"
      pattern: "bridgeAllowlistSchema.parse"
    - from: "src/backend/storeManagers/steam/session/launchReplies.ts"
      to: "src-tauri/crates/gamelib-steamlaunch/src/route.rs"
      via: "the zod `knownBadReason` enum validates the `knownBadReason` the Rust `RouteVerdict` and `notice_payload` serialise"
      pattern: "knownBadReason"
    - from: "src/frontend/state/SteamBridgeRouteNotice.ts"
      to: "public/locales/en/gamelib.json"
      via: "`knownBadReasonKey` builds `steam.bridge.knownBad.<key>`, rendered by `SteamBridgeRouteNotice.tsx`"
      pattern: "drmWrapped"
---

<objective>
Retire the bundled Steam bridge knownBad list. This closes todo `2026-12-05-steam-bundled-known-bad-list-is-empty`.

Locked decision (user, 2026-12-05): the user will test and debug every Windows game in their library. Each game ends as
a seed entry with `playVerified`, a known fix, or a debug todo. A curated known-bad list would duplicate "verified", so
the bundled list is retired. The decisions below are numbered for traceability:

- **D-01 (locked):** remove the knownBad field from `bridge-allowlist.json` and everything that reads it. That means the
  Rust route reader and route input in `route.rs`, the TS allowlist schema and its `knownBadReason()` lookup, the TS
  resolver's bundled-reason input, and the bridge census (`meta/bridgeCensus.ts` reads the field too).
- **D-02 (locked):** remove the three list-only reasons (does-not-run, win64-only, p2p-required) from Rust
  `KnownBadReason`, TS `SteamBridgeKnownBadReason` and the reply validator. Also remove their three UI mappings, and the
  locale strings `steam.bridge.knownBad.{doesNotRun,p2pRequired,win64Only}` in every `public/locales/*/gamelib.json`
  and from every `gamelib.mt.json` provenance list. Keep `drmWrapped`.
- **D-03 (locked):** keep `drm-wrapped`, which is derived from the scan verdict (`drm` CEG) or the known fix
  `drm: 'ceg'`, and keep route row 4 (DRM goes to the bottle, with its notice). `RouteReason::KnownBad`, the `known-bad`
  wire string and its notice stay, and from now on they mean DRM only. No wire value or field is renamed.
- **D-04 (Claude's discretion, recorded):** keep `"version": 2`. The knownBad key is absent, and no reader requires it.
  Why no bump: the JSON is compiled into the same build as all of its readers, so no reader of another version exists.
  Every reader ignores unknown keys: serde's default, zod `z.object`'s strip mode, and the census's plain `JSON.parse`.
  A bump to 3 would edit three version checks (`route.rs`, `gamelib-steamsvc/src/refresh_inputs.rs`,
  `allowlist.ts`) and the steamsvc version-1 rejection test, and it would protect against nothing.
  `gamelib-steamsvc/src/refresh_inputs.rs` never read the field. Its test literal that carries a stray knownBad key
  stays unchanged, as proof that the reader tolerates an extra key.

Live versus dead TS, checked at plan time. `allowlist.ts` is live: `installRoot.ts` and `libraryShims.ts` import
`bridgeAllowlist`, although no production code calls `bridgeAllowlist.knownBadReason()`. `launchReplies.ts` is live
(it validates Rust replies), and so are the three UI maps. In `bridgeRoute.ts`, production imports only
`NOTICE_REASONS` (`bridgeInstallForm.ts`). `resolveBridgeRoute` runs only in its own tests. It is the TS twin of the
Rust resolver, so this plan edits it to match the Rust rather than deleting it, and deleting it stays out of scope.

Outputs stay identical. The bundled list was empty, so no recorded golden case and no live title ever took a list-only
reason. Every Rust and TS route verdict stays byte for byte what it was, and the 105 golden route cases prove that.

Purpose: one source of truth for "does this title run", namely seed with `playVerified`, a known fix, or a debug todo.
Output: the list, its readers, the three reasons, their UI keys and their catalogue strings are gone. `drm-wrapped`
routing is unchanged, and the todo is closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-12-05-steam-bundled-known-bad-list-is-empty.md

Load `Skill("gamelib-conventions")`, specifically its formatter-check section and its todo section, before writing a
`<verify>` run or moving the todo.

Ground truth measured at plan time (HEAD `cd1867006`, macOS):
- `cargo test -p gamelib-steamlaunch`: all binaries green. The lib has 69 tests, and the `route::` filter runs 11.
  `--test golden_route` gives 5 passed, `golden route: compared 105 floor 105` and
  `golden route bridge-route: compared 53 floor 53`. `cargo clippy -p gamelib-steamlaunch --all-targets -- -D warnings`
  is clean, and `cargo fmt -p gamelib-steamlaunch -- --check` is clean.
- The nine TS suites touched here give `Tests: 697 passed` across 9 suites. They are allowlist, bridgeRoute,
  bridgeRuntime, launchReplies, bridgeRouteDisplay, steamBridgeRouteLine, SteamBridgeRouteNotice, bridgeCensus and
  gamelibCatalogParity. `pnpm codecheck` is clean, and `npx eslint` is clean on the touched source files.
- i18n: `pnpm -s lint-translations:gamelib` reports `23328 findings, 0 hard failures`, and
  `pnpm -s i18n-churn-guard` reports `clean`. `meta/i18nCatalogPresenceBaseline.json` has 0 `steam.bridge.knownBad`
  entries, because every locale carries all four keys, so the baseline does not change. The four meta i18n suites
  (lintTranslations, i18nParserConfig, gamelibCatalogParity, i18nCatalogChurnGuard) give 255 passed.
- Every `public/locales/*/gamelib.json` (49 files) round-trips byte-identically through Python
  `json.dumps(obj, indent=4, ensure_ascii=False) + "\n"`. Every `gamelib.mt.json` (48 files) does the same with
  `indent=2`. Each file holds all three retired keys: 291 occurrences in total, and 97 for `drmWrapped`.
- `pnpm planning-gates`: 12/12.
- The test runner is jest (`pnpm exec jest --runTestsByPath ...`), not vitest.
- The working tree has unrelated dirty files that this plan does not own: `.planning/state.json`,
  `src/backend/storeManagers/steam/bridge/drm/drmLaunchSetup.ts` and its test, `gamelib-steamlib/tests/persist_window.rs`,
  and others. **Stage only the paths each task names, with `git add <paths>`. Never use `git add -A`, `git add .` or
  `git commit -a`, and never `gsd-tools commit` without `--files`** (it sweeps every dirty `.planning` file).

Prettier coverage, from `npx prettier --file-info`: `bridge-allowlist.json` (json) and every `.ts` path here are
`"ignored": false`. `public/locales/**` and `.planning/**` are `"ignored": true`, so a `--check` on them would prove
nothing and is omitted. `route.rs` has no inferred parser, so `cargo fmt --check` covers it instead.
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Drop the knownBad field end to end: the bundled JSON, the Rust route reader and input, the TS allowlist and the TS resolver input</name>
  <files>src/backend/storeManagers/steam/bridge/bridge-allowlist.json, src-tauri/crates/gamelib-steamlaunch/src/route.rs, src/backend/storeManagers/steam/bridge/allowlist.ts, src/backend/storeManagers/steam/bridge/bridgeRoute.ts, src/backend/storeManagers/steam/bridge/__tests__/allowlist.test.ts, src/backend/storeManagers/steam/bridge/__tests__/bridgeRuntime.test.ts, src/backend/storeManagers/steam/bridge/__tests__/bridgeRoute.test.ts</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlaunch/src/route.rs lines 545-632 (the allowlist section), 739-951 (`BridgeRouteInput`, `resolve_bridge_route`, `assemble_route_input`) and 1638-1730 (`mod tests`)
    - src/backend/storeManagers/steam/bridge/allowlist.ts (whole file, 185 lines)
    - src/backend/storeManagers/steam/bridge/bridgeRoute.ts (whole file, 330 lines)
    - src/backend/storeManagers/steam/bridge/__tests__/allowlist.test.ts and bridgeRuntime.test.ts lines 100-125
  </read_first>
  <action>
This is the thinnest slice through every layer the field touches. It runs from the bundled file, through the Rust
route verdict (proved by the golden replays), to the TS allowlist loaded at module load. It implements D-01 and D-04.

<!-- planner-discipline-allow: "knownBad" -->
<!-- planner-discipline-allow: KnownBadEntry -->
<!-- planner-discipline-allow: allowlist_known_bad_reason -->
<!-- planner-discipline-allow: bridge_known_bad_notice -->
<!-- planner-discipline-allow: bundledKnownBadReason -->
<!-- planner-discipline-allow: KNOWN_BAD_REASONS -->
<!-- planner-discipline-allow: knownBadEntrySchema -->

1. `bridge-allowlist.json`: delete the `"knownBad": []` line, and drop the trailing comma from the `seed` array's
   closing `],` line. Keep `"version": 2` (D-04). Do not change any seed entry, including the ELEX `note`. Its
   "Was knownBad does-not-run" sentence is historical provenance, not a reader.

2. `route.rs`, the allowlist section (D-01):
   - Delete the `KnownBadEntry` struct, the knownBad field of `AllowlistFile` (with its serde rename attribute), and the
     `known_bad` member of `Allowlist` along with both places it is built inside `allowlist()`.
   - Reword the fallback `log::warn!` to "bridge allowlist: the bundled file did not parse; no seed ids". Reword the doc
     comment above `allowlist()` so that a file that does not parse "reads as empty, so no app is a seed".
   - Delete `allowlist_known_bad_reason` (it has no other caller: `git grep` finds none outside route.rs).
   - Do not add `#[serde(deny_unknown_fields)]`. The default tolerance of unknown keys matches zod's strip mode in
     `allowlist.ts` (D-04).
   - Delete the `known_bad_reason` field from `BridgeRouteInput`, and its line in `assemble_route_input`.
   - In `resolve_bridge_route`, `known_bad_reason` becomes `Some(KnownBadReason::DrmWrapped)` when
     `verdict.drm == Ceg || input.known_fix_ceg`, and `None` otherwise.
   - Delete the `bridge_known_bad_notice` binding and pass `false` in its place at rows 6, 8, 9, 10 and 11. Leave every
     `known_bad_reason` argument at rows 4-11 as it is. This is output-identical. At row 6 the flag was already false,
     because it required the user route not to be the bridge. Rows 8-11 are reached only when row 4 did not fire and
     row 6 did not fire. Row 6 not firing means the user route is not the bridge, and then row 4 not firing means
     `known_bad_reason` is `None`, so the flag was false there too.
   - Add a `#[test] fn route_bundled_allowlist_still_reads_every_seed()` to `mod tests`. It parses `ALLOWLIST_JSON` as
     a `serde_json::Value` and asserts the following: `version` is 2; the object has no knownBad key; `seed` is
     non-empty; `allowlist_is_seed` is true for every `seed[].appId`; and `allowlist_is_seed("1")` is false. It must
     fail if the struct parse ever falls back to empty, which is threat T-ugd-01.

3. `allowlist.ts` (D-01):
   - Delete the `SteamBridgeKnownBadReason` import, `KNOWN_BAD_REASONS`, `knownBadReasonSchema`,
     `_knownBadReasonExhaustiveness`, `knownBadEntrySchema`, the `knownBad` member of `bridgeAllowlistSchema`, the
     `knownBadReasons` constant and the `knownBadReason()` method.
   - Keep `bridgeAllowlistSchema` as a non-strict `z.object` holding `version: z.literal(2)` and `seed`. A stray
     knownBad key then parses and is stripped, the same tolerance as serde. Keep `allowlistEntrySchema`, because
     `seedEntrySchema` extends it.
   - Rewrite the header doc comment to drop the knownBad description: the second array, its reason taxonomy, its
     lifted-titles history, and "a `knownBad.reason` outside the closed taxonomy" in the fail-loud list. Add one dated
     line: quick 261205-ugd retired the list (user decision 2026-12-05: each Windows title is play-verified into seed,
     given a known fix, or filed as a debug todo), and drm-wrapped now comes only from the scan's CEG verdict or a known
     fix's `drm: "ceg"`.
   - Drop "and the known-bad list" from the `has()` doc.

4. `bridgeRoute.ts`, mirroring step 2 for the TS twin:
   - Delete the knownBadReason member, and its doc, from `BridgeRouteInput`. Drop the bundled-reason destructure.
     `knownBadReason` becomes `'drm-wrapped'` when `verdict?.drm === 'ceg' || knownFixDrm === 'ceg'`, and `null`
     otherwise.
   - Delete the `bridgeKnownBad` object. Row 6 becomes `toBridge('user-forced-bridge', { knownBadReason, missingSymbols })`.
     Rows 8-11 become `toBridge(<reason>, { knownBadReason })`, where `noticeRequired` defaults to false. This is the
     same output-identity argument as step 2.
   - Rewrite every doc comment that describes a bundled reason or a bridge-row known-bad notice: the module header
     (lines 3-7), the `NOTICE_REASONS` doc, row 4 in the precedence list, the paragraph that begins "`knownBadReason`
     is carried on every row from 4 onward", the comment above the CEG computation, and the row-7 parenthetical about
     the list's non-DRM reasons. Say what is true now: the reason is `'drm-wrapped'` or null; it reaches a bridge row
     only through row 6 (the user forced the bridge); row 5 can carry it; and no bridge row owes a known-bad notice.
     Do not restate the retired reason names.

5. Tests:
   - `allowlist.test.ts`:
     - Drop the knownBad member from `makeValidPayload()` and from every inline payload. Update the header comment
       (lines 13-17).
     - Delete the knownBad-array schema tests (from "accepts an EMPTY" through "missing a `reason`"), "rejects
       playVerified on a knownBad entry", and the "D-16: bundled knownBad is empty" test.
     - Rewrite "is version 2 with no knownBad entries" so it asserts `version === 2` and that the knownBad key is
       absent from the parsed bundled file.
     - In the lifted-title tests (Unclaimed World, HOARD, ELEX, The Age of Decadence, XCOM), remove the
       `knownBadReason()` calls and the `parsed.knownBad.some(...)` checks. Keep every seed, note, playVerified and
       known-fix assertion. Update the titles that say "is no longer known-bad" to say what the remaining assertions
       prove.
     - Drop `...parsed.knownBad` from the evidence-note test.
     - Replace the three `knownBadReason()` lookup tests with one test asserting `'knownBadReason' in bridgeAllowlist`
       is false, and one asserting that a payload with a stray knownBad key parses and its `data` has no such key.
   - `bridgeRuntime.test.ts` ("answers allowlist lookups"): drop the knownBad member from the `require` cast, the loop
     over it, and the two `knownBadReason` assertions. Keep the seed and `has()` assertions.
   - `bridgeRoute.test.ts`:
     - Drop the knownBadReason member from `baseInput` and from the D-17 pin fixture.
     - Convert the three row-4 tests (lines 55-87), which feed a bundled `'drm-wrapped'`, to
       `knownFixDrm: 'ceg'`, keeping their expectations.
     - Delete the whole `describe('row 4 amendment 2026-10-23 ...')` block, except its two drm-wrapped cases ("drm-wrapped
       still routes to bottle / known-bad (XCOM)" and "drm-wrapped + an uncovered miss still lands on bottle /
       known-bad"). Move those two to the top-level describe, fed by `knownFixDrm: 'ceg'`.
     - Delete "known-bad does-not-run is still carried, notice still suppressed" from the row-7 DRM-mode describe, and
       delete the two "beats a bundled" tests in the CEG and known-fix describes.
     - Add one test: a CEG title with the user route set to the bridge and a clean scan answers
       bridge / user-forced-bridge, `knownBadReason: 'drm-wrapped'`, `noticeRequired: false`.

Commit with explicit paths, the seven files above:
`refactor(quick-261205-ugd): retire the bundled bridge knownBad field and its readers`.
  </action>
  <verify>
    <automated>set -o pipefail && cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --lib route:: 2>&1 | tail -4 && O=$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --test golden_route 2>&1) && echo "$O" | grep -E 'golden route|test result' && echo "$O" | grep -q 'golden route: compared 105 floor 105' && echo "$O" | grep -q 'golden route bridge-route: compared 53 floor 53' && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --all-targets -- -D warnings 2>&1 | tail -3 && cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch -- --check && pnpm exec jest --runTestsByPath src/backend/storeManagers/steam/bridge/__tests__/allowlist.test.ts src/backend/storeManagers/steam/bridge/__tests__/bridgeRuntime.test.ts src/backend/storeManagers/steam/bridge/__tests__/bridgeRoute.test.ts 2>&1 | tail -6 && pnpm -s codecheck 2>&1 | tail -20 && [ "$(grep -c '"knownBad"' src/backend/storeManagers/steam/bridge/bridge-allowlist.json)" = 0 ] && python3 -c "import json;d=json.load(open('src/backend/storeManagers/steam/bridge/bridge-allowlist.json'));assert d['version']==2 and len(d['seed'])==4 and 'knownBad' not in d" && [ "$(grep -v -E '^\s*//' src-tauri/crates/gamelib-steamlaunch/src/route.rs | grep -c -E 'KnownBadEntry|allowlist_known_bad_reason|bridge_known_bad_notice|known_bad: Vec|input\.known_bad_reason')" = 0 ] && { git grep -h -F -e 'knownBadReason(' -e 'knownBadEntrySchema' -e 'KNOWN_BAD_REASONS' -e 'bundledKnownBadReason' -- src ':!**/__tests__/**' > "${TMPDIR:-/tmp}/ugd-t1-readers.txt"; [ $? -le 1 ]; } && [ "$(grep -v -E '^\s*(\*|//|/\*)' "${TMPDIR:-/tmp}/ugd-t1-readers.txt" | wc -l | tr -d ' ')" = 0 ] && npx eslint src/backend/storeManagers/steam/bridge/allowlist.ts src/backend/storeManagers/steam/bridge/bridgeRoute.ts && npx prettier --check src/backend/storeManagers/steam/bridge/bridge-allowlist.json src/backend/storeManagers/steam/bridge/allowlist.ts src/backend/storeManagers/steam/bridge/bridgeRoute.ts src/backend/storeManagers/steam/bridge/__tests__/allowlist.test.ts src/backend/storeManagers/steam/bridge/__tests__/bridgeRuntime.test.ts src/backend/storeManagers/steam/bridge/__tests__/bridgeRoute.test.ts</automated>
    Baselines:
    - `route::` lib tests passed [HEAD=11 EXPECT==12], the extra one being the new seed test.
    - golden_route `compared`:
      [HEAD=105 EXPECT==105 @cd1867006 GUARD MUTATION: keep AllowlistFile's required list field, so row8-seed fails]
    - bridge-route `compared`:
      [HEAD=53 EXPECT==53 @cd1867006 GUARD MUTATION: delete one bridge-route fixture, so the floor check fails]
    - Both are preservation guards, and the binary must report 5 passed.
    - clippy and fmt are clean at HEAD and must stay clean.
    - The three jest suites must report 3 passed, 0 failed, with fewer tests than HEAD because the list-only cases are
      deleted.
    - JSON knownBad key lines [HEAD=1 EXPECT==0].
    - Rust reader and input census, comment lines stripped [HEAD=13 EXPECT==0].
    - TS reader census, production `src` only, comment lines stripped [HEAD=7 EXPECT==0]. Its `git grep` status is
      captured before filtering (0 and 1 are fine, anything higher is an error).

    The census in `meta/` is Task 3's. `route.rs` has no prettier parser, so `cargo fmt --check` stands in for it.
    `pnpm codecheck` must print nothing (it is clean at HEAD). If it fails only in a file this task does not own (the
    dirty `drmLaunchSetup.ts`), stop and report rather than editing that file.
  </verify>
  <done>The bundled JSON is version 2 with seed only. The Rust allowlist and route input carry no list, and the new
  Rust test proves all 4 seeds still load. All 105 golden route cases replay unchanged. The TS allowlist has
  `seedIds()` and `has()` only, and the TS resolver takes no bundled reason. clippy, fmt, codecheck, eslint and
  prettier are clean, and one commit holds the seven paths.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Narrow the known-bad reason taxonomy to drm-wrapped in Rust, the TS type, the reply validator and the three UI maps</name>
  <files>src-tauri/crates/gamelib-steamlaunch/src/route.rs, src/common/types/steam.ts, src/backend/storeManagers/steam/session/launchReplies.ts, src/backend/storeManagers/steam/session/__tests__/launchReplies.test.ts, src/frontend/state/SteamBridgeRouteNotice.ts, src/frontend/state/__tests__/SteamBridgeRouteNotice.test.ts, src/frontend/screens/Game/GamePage/components/bridgeRouteDisplay.ts, src/frontend/screens/Game/GamePage/components/__tests__/bridgeRouteDisplay.test.ts, src/frontend/screens/Library/components/InstallModal/steamBridgeRouteLine.ts, src/frontend/screens/Library/components/InstallModal/__tests__/steamBridgeRouteLine.test.ts</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlaunch/src/route.rs lines 555-565 (`KnownBadReason`)
    - src/common/types/steam.ts lines 112-175
    - src/backend/storeManagers/steam/session/launchReplies.ts lines 180-280
    - src/frontend/state/SteamBridgeRouteNotice.ts lines 170-195, bridgeRouteDisplay.ts lines 48-82, steamBridgeRouteLine.ts lines 50-95
  </read_first>
  <behavior>
    - The `launchReplies` bridge-route validator accepts a verdict whose `knownBadReason` is `'drm-wrapped'` or null, and rejects one carrying a retired reason
    - `knownBadReasonKey('drm-wrapped')` returns `'drmWrapped'`. The display and line maps turn a `known-bad` + `drm-wrapped` verdict into `reasonKey: 'steam.bridge.knownBad.drmWrapped'`
    - `resolveRouteNoticeContent` returns the same content for each reason/route combination as it did at HEAD, now fed `'drm-wrapped'` where the fixtures used a retired reason
  </behavior>
  <action>
This implements D-02, keeping D-03.
<!-- planner-discipline-allow: DoesNotRun -->
<!-- planner-discipline-allow: Win64Only -->
<!-- planner-discipline-allow: P2pRequired -->

1. `route.rs`: `KnownBadReason` keeps only `DrmWrapped`, with `#[serde(rename_all = "kebab-case")]` unchanged so it
   still serialises as `"drm-wrapped"` (D-03). Drop `Deserialize` from its derive, because nothing deserialises it
   once the list is gone. If the compiler shows another deserialiser, keep it. Change its doc to say it is derived
   only from a CEG verdict or a known fix. Do not touch `RouteReason::KnownBad`, `NOTICE_REASONS` or
   `notice_payload` (D-03).

2. `src/common/types/steam.ts`: `SteamBridgeKnownBadReason` becomes the single member `'drm-wrapped'`. Keep the name,
   because every consumer and the wire field `knownBadReason` keep theirs. Rewrite its doc comment, which currently
   says the reason is produced by `bridgeAllowlist.knownBadReason()` from `knownBad[]`, to say what is true now: a
   detected CEG verdict or a known fix's `drm: "ceg"`, resolved in `route.rs` and shown by the known-bad notice. Do
   the same for the `knownBadReason` field's doc near line 170 if it names the bundled list.

3. `launchReplies.ts`: the zod `knownBadReason` enum becomes `z.enum(['drm-wrapped'])`. Both uses keep
   `.nullable()`.

4. The three UI maps (`KNOWN_BAD_REASON_KEYS` in `SteamBridgeRouteNotice.ts`, and `KNOWN_BAD_KEYS` in
   `bridgeRouteDisplay.ts` and `steamBridgeRouteLine.ts`) keep only their `'drm-wrapped'` entry. Their
   `Record<SteamBridgeKnownBadReason, string>` type stays, so tsc still forces a key per member. Fix the
   `knownBadReasonKey` doc comment, which says "the SAME four keys", to say one key.
   Leave `SteamBridgeRouteNotice.tsx` unchanged: it builds its key through `knownBadReasonKey`.

5. Tests. Edit the existing cases first and run them red against the narrowed type/validator (tsc), then green.
   - `launchReplies.test.ts`: the bridge-route accepted verdict at about line 506 changes its `knownBadReason` to
     `'drm-wrapped'`. Add a `rejected` entry to the same bridge-route case: `{ ...VERDICT, route: 'bottle', reason:
     'known-bad', knownBadReason: 'does-not-run' }`.
     <!-- planner-discipline-allow: 'does-not-run' -->
   - `SteamBridgeRouteNotice.test.ts`:
     - Change every payload fixture that uses a retired reason to `'drm-wrapped'`, keeping each expected result. Do
       this in the `open(payload)` test, the `payload()` helper's parameter type, the
       "'known-bad' on route 'bridge'", "'scan-miss' + known-bad", "'win64-no-shim' + ..." and default-branch tests.
     - Retitle the "'win64-no-shim' + ..." test so it names drm-wrapped.
     - Reduce the `knownBadReasonKey` `it.each` to the one `['drm-wrapped', 'drmWrapped']` row.
   - `bridgeRouteDisplay.test.ts` (about line 67): use `'drm-wrapped'` and expect `steam.bridge.knownBad.drmWrapped`.
   - `steamBridgeRouteLine.test.ts`: make the same swap at lines 92/98, 198 and 245.

Commit the ten paths explicitly:
`refactor(quick-261205-ugd): narrow the bridge known-bad reason to drm-wrapped`.
  </action>
  <verify>
    <automated>set -o pipefail && cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch 2>&1 | grep -E '^test result|FAILED|panicked' | sort | uniq -c && O=$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --test golden_route 2>&1) && echo "$O" | grep -q 'golden route: compared 105 floor 105' && echo "$O" | grep -q 'golden route bridge-route: compared 53 floor 53' && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --all-targets -- -D warnings 2>&1 | tail -3 && cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch -- --check && pnpm exec jest --runTestsByPath src/backend/storeManagers/steam/session/__tests__/launchReplies.test.ts src/frontend/state/__tests__/SteamBridgeRouteNotice.test.ts src/frontend/screens/Game/GamePage/components/__tests__/bridgeRouteDisplay.test.ts src/frontend/screens/Library/components/InstallModal/__tests__/steamBridgeRouteLine.test.ts src/backend/storeManagers/steam/bridge/__tests__/bridgeRoute.test.ts 2>&1 | tail -6 && pnpm -s codecheck 2>&1 | tail -20 && [ "$(grep -v -E '^\s*//' src-tauri/crates/gamelib-steamlaunch/src/route.rs | grep -c -E 'DoesNotRun|Win64Only|P2pRequired')" = 0 ] && [ "$(grep -v -E '^\s*//' src-tauri/crates/gamelib-steamlaunch/src/route.rs | grep -c 'DrmWrapped')" -ge 3 ] && { git grep -h -F -e "'does-not-run'" -e "'win64-only'" -e "'p2p-required'" -- src meta ':!**/__tests__/**' > "${TMPDIR:-/tmp}/ugd-t2-reasons.txt"; [ $? -le 1 ]; } && [ "$(grep -v -E '^\s*(\*|//|/\*)' "${TMPDIR:-/tmp}/ugd-t2-reasons.txt" | wc -l | tr -d ' ')" = 0 ] && [ "$(grep -c 'steam.bridge.knownBad.drmWrapped' src/frontend/screens/Game/GamePage/components/bridgeRouteDisplay.ts)" -ge 1 ] && [ "$(grep -c 'steam.bridge.knownBad.drmWrapped' src/frontend/screens/Library/components/InstallModal/steamBridgeRouteLine.ts)" -ge 1 ] && [ "$(grep -c "'drm-wrapped'" src/common/types/steam.ts)" -ge 1 ] && [ "$(grep -c "'drm-wrapped'" src/backend/storeManagers/steam/session/launchReplies.ts)" -ge 1 ] && npx eslint src/common/types/steam.ts src/backend/storeManagers/steam/session/launchReplies.ts src/frontend/state/SteamBridgeRouteNotice.ts src/frontend/screens/Game/GamePage/components/bridgeRouteDisplay.ts src/frontend/screens/Library/components/InstallModal/steamBridgeRouteLine.ts && npx prettier --check src/common/types/steam.ts src/backend/storeManagers/steam/session/launchReplies.ts src/backend/storeManagers/steam/session/__tests__/launchReplies.test.ts src/frontend/state/SteamBridgeRouteNotice.ts src/frontend/state/__tests__/SteamBridgeRouteNotice.test.ts src/frontend/screens/Game/GamePage/components/bridgeRouteDisplay.ts src/frontend/screens/Game/GamePage/components/__tests__/bridgeRouteDisplay.test.ts src/frontend/screens/Library/components/InstallModal/steamBridgeRouteLine.ts src/frontend/screens/Library/components/InstallModal/__tests__/steamBridgeRouteLine.test.ts</automated>
    Baselines:
    - Full `cargo test -p gamelib-steamlaunch`: every binary reports `ok`. The lib has 69 tests at HEAD and 70 after
      Task 1.
    - golden_route `compared`, unchanged:
      [HEAD=105 EXPECT==105 @cd1867006 GUARD MUTATION: rename the DrmWrapped serde value, so every row-4 case fails]
    - bridge-route `compared`, unchanged:
      [HEAD=53 EXPECT==53 @cd1867006 GUARD MUTATION: delete one bridge-route fixture, so the floor check fails]
    - Rust retired-variant lines, comments stripped [HEAD=3 EXPECT==0].
    - `DrmWrapped` lines, a preservation guard:
      [HEAD=3 EXPECT>=3 @cd1867006 GUARD MUTATION: drop the DrmWrapped variant together with its row-4 use]
    - TS production quoted retired reasons, comments stripped [HEAD=21 EXPECT==0]. The count is 15 once Task 1 has
      landed.
    - The `drmWrapped` key in each map, a preservation guard:
      [HEAD=1 EXPECT>=1 @cd1867006 GUARD MUTATION: delete the drm-wrapped entry from a map]
    - `'drm-wrapped'` in steam.ts and launchReplies.ts, a preservation guard:
      [HEAD=1 EXPECT>=1 @cd1867006 GUARD MUTATION: empty the union or the enum]
    - The five jest suites must report 5 passed, 0 failed, with launchReplies one test higher than HEAD.
    - eslint, prettier and codecheck are clean at HEAD and must stay clean.

    The full crate run is filtered to its `test result` lines. If any line is not `ok`, rerun only the failing test
    binary unfiltered.
  </verify>
  <done>Rust `KnownBadReason`, TS `SteamBridgeKnownBadReason` and the reply validator hold `drm-wrapped` only, and a
  reply carrying a retired reason is rejected. The three UI maps carry the drmWrapped key only. The wire values are
  unchanged, and the crate, the goldens and the five suites are green. One commit holds the ten paths.</done>
</task>

<task type="auto">
  <name>Task 3: Drop the three catalogue strings in every locale, retire the census's knownBad read, and close the todo</name>
  <files>public/locales/*/gamelib.json, public/locales/*/gamelib.mt.json, meta/bridgeCensus.ts, meta/__tests__/bridgeCensus.test.ts, .planning/todos/pending/2026-12-05-steam-bundled-known-bad-list-is-empty.md, .planning/todos/completed/2026-12-05-steam-bundled-known-bad-list-is-empty.md</files>
  <read_first>
    - meta/bridgeCensus.ts lines 250-262 (`CensusTitleInput`), 326-350 (the precedence doc), 452-476 (rows 0-1), 690-720 (`isRoutedToBridge` and its doc), 1828-1850 (`loadKnownBad`), 2025-2075 and 2225-2340 (the threading)
    - meta/__tests__/bridgeCensus.test.ts lines 170-200, 240-270, 380-410, 470-540, 1600-1620
    - public/locales/en/gamelib.json lines 1018-1030 (the `steam.bridge.knownBad` block)
  </read_first>
  <action>
1. Catalogues (D-02). Use a throwaway Python script written outside the repo, in the session scratchpad or `$TMPDIR`.
   Never commit it. Run it with `python3 -I <script> <repo-root>`. Do not hand-edit 97 files, do not run `pnpm i18n`
   (the parser), and do not touch any `translation.json`, `gamepage.json` or `login.json`.
   - For each `public/locales/*/gamelib.json`, do the following. Read the raw text. Assert that
     `json.dumps(obj, indent=4, ensure_ascii=False) + "\n"` reproduces the raw text byte for byte; this held for all
     49 files at plan time, so a mismatch means stop and report. Delete `doesNotRun`, `p2pRequired` and `win64Only`
     from `obj["steam"]["bridge"]["knownBad"]`, asserting that each one existed and that only `drmWrapped` remains.
     Write the result back with the same dump.
   - For each `public/locales/*/gamelib.mt.json`, do the same with `indent=2`. Remove the three
     `steam.bridge.knownBad.<key>` strings from `obj["keys"]`, asserting each was present exactly once, and keep
     `steam.bridge.knownBad.drmWrapped`.
   - The presence baseline (`meta/i18nCatalogPresenceBaseline.json`) holds no `steam.bridge.knownBad` entry, so it is
     not regenerated. If `lint-translations:gamelib` no longer prints `23328 findings, 0 hard failures`, stop and
     report. Do not re-record the baseline.

2. `meta/bridgeCensus.ts` (D-01):
   - Delete the `knownBadReason` member of `CensusTitleInput` and its doc. Delete the row-1 branch of
     `classifyCensusTitle`, which classifies on the input's reason.
   - Delete `loadKnownBad()`, the `knownBad` parameter of `classifyInstalledTitle`, its local and both property passes,
     and the `loadKnownBad()` call with its pass at the call site (around lines 2306-2332). Keep the seed and
     playVerified read of `bridge-allowlist.json` (around line 1565).
   - In `isRoutedToBridge`, a `known-bad` row is not routed, whatever its detail, because every known-bad row is now
     the CEG row. Simplify the check to the class alone.
   - Rewrite the precedence doc (drop item 1, and the CEG item's "checked ahead of a bundled" clause) and the
     routed-summary doc ("non-DRM known-bad titles"). Do not restate the retired reason names in the comments.

3. `meta/__tests__/bridgeCensus.test.ts`:
   - Delete "a does-not-run title (ELEX 411300) still classifies 'known-bad'" and "a detected CEG beats a bundled ...
     reason".
   - Change the playRecorded `mk` helper's second parameter to a `ceg` boolean that sets
     `steamDrm: { cegMarkers: ['STEAM_GUIDD'], hasBindSection: false }`. Its third assertion becomes
     `mk(true, true).playRecorded === false`.
   - In the summary test, delete the `mk('known-bad', <retired>)` row and update the expectations to routed 4,
     covered 2, total 7.
   - Remove the `knownBadReason: null` lines from the two `.bind` tests.
   - Feed "a known-bad row never gains the .bind suffix" `steamDrm: { cegMarkers: ['STEAM_GUIDD'], hasBindSection: true }`
     and expect detail `drm-wrapped`.
   - Feed "a known-bad row is never verified" a CEG `steamDrm` and expect evidenceDetail `known-bad: drm-wrapped`.

4. Todo. `git mv` the pending todo to `.planning/todos/completed/` with the same filename. Keep its frontmatter
   unchanged (`completed/` is exempt from the gate). Append a `## Resolution (2026-12-05)` section, in the house style
   of `2026-12-05-steam-stop-eperm-probe-counts-alive-then-kill-fails-as-stopped.md`. It must say:
   - The list was retired, not filled, by user decision.
   - D-04: version 2 was kept and why.
   - Which readers were removed: the Rust route, the TS allowlist, the TS resolver input and the census.
   - Which reasons and strings went (49 locales and 48 sidecars).
   - That drm-wrapped stays, from CEG or a known fix.
   - Evidence: the golden route counts (105/105, 53/53), the new Rust seed test, the jest suite counts, and the i18n
     lint line.
   - The Task 1-3 commit hashes.
   - Owed, not run: nothing live. Routing outputs are byte-identical, and no live title ever took a list-only
     reason.

5. Run `graphify update .` from the repo root. Its output is gitignored, so stage nothing from it.

Commit the catalogue and census changes as
`refactor(quick-261205-ugd): drop the retired known-bad strings and the census list read`, staging
`public/locales/*/gamelib.json`, `public/locales/*/gamelib.mt.json`, `meta/bridgeCensus.ts` and
`meta/__tests__/bridgeCensus.test.ts` explicitly. Then commit the two todo paths as
`docs(quick-261205-ugd): close the bundled known-bad list todo`.
  </action>
  <verify>
    <automated>set -o pipefail && [ "$(cat public/locales/*/gamelib.json public/locales/*/gamelib.mt.json | grep -c -E 'doesNotRun|p2pRequired|win64Only')" = 0 ] && python3 -c "import json,glob;J=sorted(glob.glob('public/locales/*/gamelib.json'));M=sorted(glob.glob('public/locales/*/gamelib.mt.json'));assert len(J)==49 and len(M)==48;assert all(list(json.load(open(f,encoding='utf-8'))['steam']['bridge']['knownBad'])==['drmWrapped'] for f in J);R={'steam.bridge.knownBad.'+k for k in ('doesNotRun','p2pRequired','win64Only')};assert all(not (R & set(json.load(open(f,encoding='utf-8'))['keys'])) and 'steam.bridge.knownBad.drmWrapped' in json.load(open(f,encoding='utf-8'))['keys'] for f in M)" && pnpm -s lint-translations:gamelib 2>&1 | tail -1 | grep -q '23328 findings, 0 hard failures' && pnpm -s i18n-churn-guard 2>&1 | tail -1 && pnpm exec jest --runTestsByPath meta/__tests__/bridgeCensus.test.ts meta/__tests__/gamelibCatalogParity.test.ts meta/__tests__/lintTranslations.test.ts meta/__tests__/i18nParserConfig.test.ts meta/__tests__/i18nCatalogChurnGuard.test.ts 2>&1 | tail -6 && pnpm -s codecheck 2>&1 | tail -20 && [ "$(grep -v -E '^\s*(\*|//|/\*)' meta/bridgeCensus.ts | grep -c -E 'loadKnownBad|input\.knownBadReason|knownBadReason\?:')" = 0 ] && [ "$(grep -c 'bridge-allowlist.json' meta/bridgeCensus.ts)" -ge 1 ] && test ! -e .planning/todos/pending/2026-12-05-steam-bundled-known-bad-list-is-empty.md && [ "$(grep -c '^## Resolution (2026-12-05)' .planning/todos/completed/2026-12-05-steam-bundled-known-bad-list-is-empty.md)" -ge 1 ] && pnpm -s planning-gates 2>&1 | tail -1 | grep -q '12/12 planning gates passed' && npx eslint meta/bridgeCensus.ts && npx prettier --check meta/bridgeCensus.ts meta/__tests__/bridgeCensus.test.ts</automated>
    Baselines:
    - Retired locale key lines [HEAD=291 EXPECT==0].
    - The Python block-shape check fails at HEAD, because every block holds four keys, and must pass after: every
      `steam.bridge.knownBad` block is exactly `drmWrapped`, and every sidecar keeps the drmWrapped path and lists none
      of the three.
    - lint findings, with 0 hard failures, a preservation guard:
      [HEAD=23328 EXPECT==23328 @cd1867006 GUARD MUTATION: delete drmWrapped from one non-en locale, adding a finding]
    - The churn guard prints `clean` at HEAD and must still print `clean`.
    - The five meta suites must report 5 passed, 0 failed, with bridgeCensus two tests fewer than HEAD.
    - Census reader lines, comments stripped [HEAD=5 EXPECT==0].
    - Census allowlist path lines, a preservation guard. The seed and playVerified read is kept, and the removal itself
      is proven by the reader count:
      [HEAD=2 EXPECT>=1 @cd1867006 GUARD MUTATION: delete the seed and playVerified read along with the list read]
    - Resolution heading [HEAD=absent EXPECT>=1].
    - planning-gates passed [HEAD=12 EXPECT==12 @cd1867006 GUARD MUTATION: drop `ready:` from any pending todo].

    `public/locales/**` and `.planning/**` are prettier-ignored (`--file-info` reports `"ignored": true`), so a
    `--check` there would pass vacuously and is omitted. The parse and shape check and the byte-identical round-trip
    assertion inside the script stand in for it.
  </verify>
  <done>No locale carries the three retired strings, and every `drmWrapped` remains. The i18n lint, churn guard and
  parity are unchanged. The census reads only seed and playVerified from the allowlist, and its known-bad rows are CEG
  rows. The todo is in `completed/` with its Resolution, and planning-gates pass 12/12. There are two commits: the
  catalogue and census commit, and the todo commit.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| bundled allowlist JSON -> Rust `allowlist()` | A compiled-in asset that drives a routing decision. A parse failure falls back to an empty list, with only a log line |
| bundled allowlist JSON -> TS `loadBridgeAllowlist()` | Parsed at module load. A schema mismatch throws and stops the backend from starting |
| Rust `RouteVerdict` / notice -> TS `launchReplies` validator | A reply crosses from Rust into TS and is validated by zod before it reaches the UI |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-ugd-01 | Denial of service | `route.rs` `allowlist()` | high | mitigate | Leaving a required knownBad serde field in `AllowlistFile` after the JSON key is dropped would make every parse fail. `allowlist()` would then fall back to empty and silently move all 4 seed titles off the seed row. Task 1 removes the field in the same edit, and adds `route_bundled_allowlist_still_reads_every_seed`, which fails on that fallback. The golden `route--row8-seed` case (206060) replays the seed row end to end |
| T-ugd-02 | Denial of service | `allowlist.ts` module-load `.parse()` | high | mitigate | A schema that still required the knownBad member would throw at backend start. Task 1 removes it from `bridgeAllowlistSchema`, and `allowlist.test.ts` parses the bundled file and asserts the key is absent |
| T-ugd-03 | Tampering | `launchReplies.ts` reply validator | medium | mitigate | The enum is narrowed to `drm-wrapped`, so a stale or mismatched Rust reply carrying a retired reason is rejected instead of reaching a UI map that has no catalogue key for it. Task 2 adds a rejected case that proves this |
| T-ugd-04 | Tampering | `gamelib-steamsvc/src/refresh_inputs.rs` | low | accept | It never read the field, because serde ignores unknown keys. `version` stays 2 (D-04), so its version check is unaffected, and its stray-key test literal stays as a tolerance proof |
| T-ugd-05 | Tampering | the catalogue rewrite script | low | mitigate | The script asserts a byte-identical round trip before it writes, asserts that each removed key existed, and touches only `gamelib.json` and `gamelib.mt.json`. `i18n-churn-guard` proves no upstream catalogue changed |
| T-ugd-SC | Tampering | npm/pip/cargo installs | low | accept | This plan installs no packages and adds no dependencies |
</threat_model>

<verification>
- Rust: the whole of `cargo test -p gamelib-steamlaunch` is green, golden route is 105/105 and bridge-route 53/53
  (unchanged), the new seed-load test passes, and clippy (`-D warnings`) and fmt are clean.
- TS: `pnpm codecheck` is clean, and the touched jest suites pass (allowlist, bridgeRuntime, bridgeRoute,
  launchReplies, SteamBridgeRouteNotice, bridgeRouteDisplay, steamBridgeRouteLine, bridgeCensus, and the four meta
  i18n suites).
- i18n: `lint-translations:gamelib` still prints `23328 findings, 0 hard failures`, and `i18n-churn-guard` is clean.
- Gates: the retired-identifier censuses (Rust, TS `src`, census, locales) all read 0, and the drm-wrapped and seed
  preservation counts hold.
- `pnpm planning-gates` passes 12/12.
</verification>

<success_criteria>
- `bridge-allowlist.json` is version 2 with seed only, and the Rust route, the Rust Refresh and the TS allowlist all
  load its 4 seeds.
- `drm-wrapped` (from CEG or a known fix) still routes row 4 to the bottle with its notice, and every recorded route
  case replays unchanged.
- The retired reasons exist nowhere in Rust or TS production code, the UI maps or any locale catalogue.
- The census does not read the list.
- The todo is closed with a Resolution, and there are four commits, each staging only its own paths.
</success_criteria>

<output>
Create `.planning/quick/261205-ugd-retire-the-bundled-steam-bridge-knownbad/261205-ugd-SUMMARY.md` when done
</output>
