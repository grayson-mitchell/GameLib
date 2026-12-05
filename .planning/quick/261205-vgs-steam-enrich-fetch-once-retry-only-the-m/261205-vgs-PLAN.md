---
phase: quick-261205-vgs
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamcm/src/refresh/store_http.rs
  - src-tauri/crates/gamelib-steamcm/src/refresh/mod.rs
  - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_enrich.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-once-retries.json
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-twice-retries.json
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-exhausts-gives-up.json
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--fetch-capture-lock-write-makes-stale.json
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/MANIFEST.json
  - .planning/todos/completed/2026-12-05-steam-enrich-two-stale-merges-give-up.md
files_deleted:
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--fetch-stale-once-reruns.json
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--fetch-stale-twice-gives-up.json
  - .planning/todos/pending/2026-12-05-steam-enrich-two-stale-merges-give-up.md
autonomous: true
requirements:
  - "todo:2026-12-05-steam-enrich-two-stale-merges-give-up"

estimate:
  tokens: 90000
  raw_tokens: 90000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "One metadata enrichment makes exactly one store call (`steamcm_store_enrich`), however many times its merge goes stale. Each of the four stale-path cases records exactly one store call, and the replay fails on any call the recording does not hold and on any recorded call that is not made"
    - "When the compare-and-set comes back stale, the merge is redone onto the freshest entries, under the capture lock it already holds. The `steam_metadata` entry is read again (that raw value is also the CAS `expected`), the library entry is read again, and `knownFixMac32` is worked out again against the fresh entry. No store call is made"
    - "The re-merge runs the same steamcm function the store op builds its reply with (`store_enrich_result`, over `enrich_entry`), fed the store details the one fetch returned. A re-merged entry is therefore exactly what the store op would have produced for those entries"
    - "Merging stops after 4 attempts (`MERGE_ATTEMPTS`). A merge that goes stale twice lands on the third attempt, carrying the second concurrent write's `refresh: 2` mark in both the metadata entry and the applied game. A merge that goes stale four times gives up with the existing warn line, leaves the concurrent writer's entry, and makes no apply call"
    - "The first merge still writes the store reply's own `entry` and applies its own `game`, so the 22 recorded cases outside the stale path replay unchanged"
    - "Fetch failures, malformed or `ok: false` replies, `noData` and the shutdown answer settle exactly as before, with the same log lines"
    - "No spawn, thread, timer, task or wait is added. The retries run on the fetching thread under the `steamlaunch-enrich` registrant `fetch_metadata_if_needed` already holds, and the capture lock is taken once, not once per attempt"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamcm/src/refresh/mod.rs"
      provides: "the shared merge-to-reply function, and the store op's ok reply carrying `details`"
      contains: "pub fn store_enrich_result("
    - path: "src-tauri/crates/gamelib-steamcm/src/refresh/store_http.rs"
      provides: "StoreDetails reads the `details_json` shape back"
      contains: "rename_all = \"camelCase\""
    - path: "src-tauri/crates/gamelib-steamlaunch/src/enrich.rs"
      provides: "fetch once, then a bounded merge-and-write loop that re-merges onto re-read entries"
      contains: "const MERGE_ATTEMPTS: usize = 4;"
    - path: "src-tauri/crates/gamelib-steamlaunch/tests/golden_enrich.rs"
      provides: "the concurrent writer's `refresh` mark, the CAS-time writer and the held section's entry from the step input"
      contains: "staleMerges"
    - path: "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-twice-retries.json"
      provides: "two stale merges, one store call, the third merge writes"
      contains: "\"staleMerges\": 2"
    - path: "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-exhausts-gives-up.json"
      provides: "the merge bound, pinned from both sides"
      contains: "\"staleMerges\": 4"
    - path: "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/MANIFEST.json"
      provides: "the family's case count and floor"
      contains: "\"count\": 26"
    - path: ".planning/todos/completed/2026-12-05-steam-enrich-two-stale-merges-give-up.md"
      provides: "the closed todo and its Resolution"
      contains: "## Resolution"
  key_links:
    - from: "src-tauri/crates/gamelib-steamlaunch/src/enrich.rs"
      to: "src-tauri/crates/gamelib-steamcm/src/refresh/mod.rs"
      via: "`Enricher::remerge` calls `gamelib_steamcm::refresh::store_enrich_result`, the function `store_enrich` builds its reply with"
    - from: "src-tauri/crates/gamelib-steamcm/src/refresh/mod.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/enrich.rs"
      via: "the `steamcm_store_enrich` ok reply's `result.details` (the `details_json` shape), kept as `StoreResult.details` and read into `StoreDetails` only on a re-merge"
    - from: "src-tauri/crates/gamelib-steamlaunch/tests/golden_enrich.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/enrich.rs"
      via: "`World`'s `MetadataWrite` lands a concurrent write before each of the first `staleMerges` writes, so the CAS comes back stale and the re-merge path runs"
---

<objective>
Fix quirk 17 of 90.2-04's D-18 list. Today, an enrichment whose compare-and-set goes stale runs the whole fetch again:
`enrich_via_rust` loops `ENRICH_ATTEMPTS = 2` times over `enrich_once`, and each pass is a store call of up to 15 s plus a
merge. A second stale result gives up, and the fetched result is lost. The user approved the fix: fetch once, and on a
stale write redo only the merge and the CAS, bounded, onto the freshest library and metadata entries.

One fact shapes the design. The merge does not happen in steamlaunch; it happens inside the store op. `steamcm_store_enrich`
fetches the appdetails and then runs steamcm's pure `enrich_entry(app_id, cached, current, details, known_fix_mac32, now)`.
Its reply holds only the merged `entry`/`game`, not the raw details. To redo the merge without fetching again, steamlaunch
needs those details. So the store op's ok reply gains `details` (the `steamcm_store_appdetails` shape `details_json` already
writes), and steamcm exposes the merge-to-reply step as `store_enrich_result`. The store op and steamlaunch's re-merge then
run the same code. steamlaunch already depends on gamelib-steamcm, and `Enricher::new`'s seven call sites stay as they are
(no new seam).

The goldens. Three recorded cases capture the second store call this removes: `enrich--fetch-stale-once-reruns`,
`enrich--fetch-stale-twice-gives-up` and `enrich--fetch-capture-lock-write-makes-stale`. The TS recorder was deleted with the
TS in 90.2, so they cannot be re-recorded. The user asked for the stale-twice case to be updated and renamed. All three are
rewritten by hand, the two whose names describe the old behaviour are renamed, and an exhaustion case is added. Quick
261205-u22's `deltas.json` pattern keeps the TS recording and derives the expectation from it. It does not fit here: the
call list itself changes, and the re-merged entry is steamcm's real `enrich_entry` output, which no recording holds.

Purpose: a Refresh that lands during a lazy enrichment no longer throws away a 15 s fetch, and no longer drops the
enrichment until the next fetch. The fix is bounded, adds no new network or concurrency, and exit timing does not change.
Output: the steamcm reply change and shared merge function, the steamlaunch fetch-once loop, four stale-path golden cases
(two renamed, one re-recorded in place, one new), and the todo closed with a Resolution.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md (frontmatter only)
@CLAUDE.md (the Rust shutdown convention: this change adds no spawn, task, timer or wait; the token-economy rule: filter every
test, build and lint run to failures plus the summary line; and the `<verify>` formatter rule)
@.planning/todos/pending/2026-12-05-steam-enrich-two-stale-merges-give-up.md
@src-tauri/crates/gamelib-steamlaunch/src/enrich.rs (lines 1-650; the test module below it needs no change)
@src-tauri/crates/gamelib-steamlaunch/tests/golden_enrich.rs

Interfaces the executor needs (read these, do not re-explore):

- `gamelib-steamlaunch/src/enrich.rs`: the constants at :48-76 (the fetch-loop bound is the `usize` at :58, value 2); the
  `MetadataWrite::set_if_unchanged(app_id, expected: Option<&Value>, entry: Value, now_ms: u64) -> Result<bool, String>`
  trait at :83, which writes only when the entry still equals `expected` exactly; `Fetch` at :174 (the `Settled` doc at
  :181); `enum Once` at :305; `StoreReply`/`StoreResult` at :310-328 (`StoreResult { kind, entry: Option<Map>, game:
  Option<Map> }`); `lock_capture` at :385, which races the shutdown token while it waits; `known_fix_says_mac32(&self, ctx,
  app_id, existing: Option<&Value>) -> bool` at :395, which reads `mac_arch_verified` off `existing`;
  `fetch_metadata_if_needed` at :453, which holds the `steamlaunch-enrich` registrant and a slot across `enrich_via_rust`;
  `enrich_via_rust` at :494; `store_call` at :512; `enrich_once` at :537 (its apply-enrichment block is :593-605). Owner
  reads go through `ctx.owner.metadata(app_id)` and `ctx.owner.entry(app_id)`, both `Option<Value>`, and the clock through
  `ctx.clock.now_ms() -> u64`.
- `gamelib-steamcm/src/refresh/mod.rs`: `now_ms()` at :81; `store_failure` just above `store_enrich`; `pub async fn
  store_enrich(client, base_url, app_id, cached: Option<&SteamMetadataEntry>, current: &Value, known_fix_mac32) -> Value`
  at :338; `fn details_json(d: &StoreDetails) -> Value` at :370 (keys `delisted`, `data`, `storageBytes`, `macMinOs`,
  `macArch`); the test `store_ops_return_enrichment_and_details` at :769 (a local mock store, `store_ok(&["10"])`).
- `gamelib-steamcm/src/refresh/store_http.rs`: `StoreDetails` at :46-59 (`Debug, Clone, PartialEq`; `delisted: bool`, `data:
  Option<Value>`, `storage_bytes: Option<u64>`, `mac_min_os: Option<String>`, `mac_arch: Option<String>`);
  `mac_arch_from_min_os` at :313. The crate has `serde` with `derive`.
- `gamelib-steamcm/src/refresh/enrich.rs`: `enrich_entry` at :123 (pure) and `EnrichOutcome {Delisted, Enriched, NoData}` at
  :38; `STEAM_CDN_BASE` at :33; `merged_extra` at :85. `resolve_platform_write` is in `refresh/meta_entry.rs` at :215.
  `SteamMetadataEntry` (Serialize + Deserialize) keeps every key it does not model in `#[serde(flatten)] rest`, and
  `enrich_entry` carries `rest` from the cached entry into the new one (T-79-123). The golden marks below depend on that.
- `golden_enrich.rs`: `struct World` at :68; `WorldStore::enrich` at :240 (the concurrent Refresh write, gated on
  `writes_left`); `impl MetadataWrite for World` at :278; the `"fetch-under-held-lock"` step at :410 (it takes the held
  section's write from the second store call's `cached` arg); `replay` at :483 (seeds `World` from `seed.bridge`, with
  `concurrentWrites` at :499). `seed.bridge` is a free JSON value, so new keys need no schema change.
- `tests/common/mod.rs`: `Scripted` answers each recorded `rust` call in order. `take` fails on a call the recording does not
  hold, and `finish` fails on a recorded call that was not made, so the call list is the store-call count. Every
  `GoldenCase`/`GoldenStep` struct is `deny_unknown_fields`, so case files gain no new top-level or step keys. `BASE_MS =
  1_795_953_600_000` is the scripted `now_ms` at `atMs` 0. The `GOLDEN_CASE=<case>` env var filters the family test.
  `report` only prints `golden enrich: compared N floor F`, so a filter that matches nothing passes: read N.
- Every case file is exactly `json.dumps(d, indent=2, ensure_ascii=False) + "\n"`, and so is `MANIFEST.json` (measured on
  `enrich--fetch-stale-twice-gives-up.json` and `MANIFEST.json`). Write fixtures with a `python3 -I` script kept in the
  scratchpad, never in the repo.

Deliberately not touched:
- `src/backend/storeManagers/steam/session/steamCmTypes.ts` (`StoreEnrichResult`). No TS code calls `steamcm_store_enrich`
  any more: a grep finds only the type map and the channel constant. An extra reply key breaks no reader.
- gamelib-steamlib's `golden/enrichment/enrichment--stale-twice.json`. It replays recorded replies into the owner's
  `apply_enrichment` and never runs this loop.
- The 90.2-04 SUMMARY's quirk list, which is history.

Commit hygiene (every task). The tree carries unrelated dirty files that are not this task's: `.planning/state.json`,
`.planning/debug/**`, `.planning/spikes/**`, two `.planning/todos/completed/*.md`,
`.planning/phases/89-steam-library-state/89-VERIFICATION.md`, `src-tauri/crates/gamelib-steamlib/tests/persist_window.rs`,
`src/backend/storeManagers/steam/bridge/drm/drmLaunchSetup.ts` and its test, and several untracked paths. Stage only the
paths a task names (`git add <path>`, `git rm <path>`, `git mv <a> <b>`). Never `git add -A`, `git add .` or `git add -u`. If
you commit through gsd-tools, pass `--files`; without it, it sweeps every dirty `.planning` file.

Formatter (gamelib-conventions, the `<verify>` rule), measured with `npx prettier --file-info`. The `.rs` files report
`{ "ignored": false, "inferredParser": null }` (no prettier parser), so their formatter check is `cargo fmt --check`.
Every enrich fixture, `MANIFEST.json` and the new fixture names report `{ "ignored": true, "inferredParser": null }`, and
`.planning/todos/**` is ignored. No path this plan writes has a meaningful `npx prettier --check`, so every verify block
leaves it out and says why. JSON consistency comes from writing with the exact `json.dumps` form above.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1 (tracer): one store call; a stale write is re-merged from the fetched details (the stale-once case end to end)</name>
  <files>src-tauri/crates/gamelib-steamcm/src/refresh/store_http.rs, src-tauri/crates/gamelib-steamcm/src/refresh/mod.rs, src-tauri/crates/gamelib-steamlaunch/src/enrich.rs, src-tauri/crates/gamelib-steamlaunch/tests/golden_enrich.rs, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-once-retries.json</files>
  <behavior>
    - Case `enrich--merge-stale-once-retries`: a concurrent Refresh writes once during the single store call, so the first CAS (expected: no entry) is stale. The Rust makes no second store call. It re-reads both entries, re-merges, writes, and applies. The written entry carries `refresh: 1` and the applied game carries `refresh: 1`.
    - steamcm: `store_enrich` ok replies carry `result.details`, equal to what `steamcm_store_appdetails` answers for the same app, and `details_json` round-trips through `StoreDetails`' Deserialize.
  </behavior>
  <action>
RED first, in the harness and the fixture:

1. In `golden_enrich.rs`, move the concurrent Refresh write out of `WorldStore::enrich` into a `World::concurrent_write(&self,
   app_id: &str)` helper. Its n-th call (bump the shared `refreshes` counter to n) does three things. It sets the metadata
   entry's `art_cover` to `https://oracle.invalid/{app_id}/refresh-{n}.jpg`, as today, starting from `{}` when absent. It
   also sets an unmodelled key `"refresh": n` (a JSON number) on that metadata entry. And it sets `"refresh": n` on the
   world's library entry for `app_id` when one exists. `WorldStore::enrich` calls it for each of the first `concurrentWrites`
   store calls, exactly where the inline write is now. Take and release each mutex in turn, and never call the helper while
   holding `metadata` (Task 2 calls it from inside `set_if_unchanged`). The `refresh` mark rides through `enrich_entry`
   (`rest` on the entry, the `current` clone in the game). That is how a case proves which write a re-merge was built on.

2. Write `enrich--merge-stale-once-retries.json` with a scratchpad `python3 -I` script, starting from
   `enrich--fetch-stale-once-reruns.json`, then `git rm` the old file. Set `case` to the new stem and keep `seed` as
   recorded (`concurrentWrites: 1`). In step 0, `rust` becomes two calls. First, the first `steamcm_store_enrich` call with
   its args unchanged; its reply keeps `kind`/`entry`/`game` as recorded and gains `result.details` =
   `{"delisted": false, "data": {"name": "Oracle Game 900300", "short_description": "About 900300", "platforms":
   {"windows": true, "mac": true, "linux": false}}, "storageBytes": null, "macMinOs": null, "macArch": "unknown"}` (the
   `details_json` shape). Second, the `steamlib_apply_enrichment` call, whose `args[0].game` is the re-merged game, with its
   recorded reply kept. The second store call is dropped. `result.metadata["900300"]` is the re-merged entry. `emits`,
   `files`, `atMs` and every other field stay as recorded.

   Derive the re-merged entry and game by hand from `enrich_entry`'s rules, applied to these inputs:
   - cached = the world's entry after the write, `{"art_cover": "https://oracle.invalid/900300/refresh-1.jpg", "refresh": 1}`;
   - current = the seeded library entry plus `"refresh": 1`;
   - those details;
   - knownFixMac32 false;
   - now = `BASE_MS`.

   The rules involved are `STEAM_CDN_BASE`, `merged_extra`, `resolve_platform_write`, `mac_arch_from_min_os` and the `rest`
   carry. Run the filtered case and confirm RED: the replay makes a second store call the recording does not hold.

GREEN, in steamcm and steamlaunch:

3. `store_http.rs`: derive `serde::Deserialize` on `StoreDetails` with `#[serde(rename_all = "camelCase")]`, so it reads
   exactly what `details_json` writes (null and absent both read as `None` for the `Option` fields).

4. `refresh/mod.rs`: extract `pub fn store_enrich_result(app_id: &str, cached: Option<&SteamMetadataEntry>, current:
   &Value, details: &StoreDetails, known_fix_mac32: bool, now_ms: i64) -> Value`. It returns the `result` object
   `store_enrich` builds today (`{kind: "delisted"|"enriched", entry, game}`, or `{kind: "noData"}`), with `"details":
   details_json(details)` added on every kind. `store_enrich` becomes: fetch, then `json!({"ok": true, "result":
   store_enrich_result(.., now_ms())})`. Failure replies are unchanged. Document it as the one merge-to-reply step that both
   the store op and steamlaunch's stale re-merge run, so the two cannot drift. Tests in that file's `tests` module:
   - extend `store_ops_return_enrichment_and_details` to assert that `v["result"]["details"]` equals the appdetails op's
     `d["result"]` for the same mock;
   - add a test that `serde_json::from_value::<StoreDetails>(details_json(&d))` equals `d`, for a fully populated
     `StoreDetails` and for one with every `Option` `None`.

5. `enrich.rs`:
   - Replace the fetch-loop bound at :58 with `const MERGE_ATTEMPTS: usize = 4;`. Doc comment: how many times one fetched
     enrichment is merged and compare-and-set written before it gives up. The first attempt writes the store reply's own
     merge; each later attempt re-merges the fetched store details onto the entries read again under the capture lock
     (quick 261205-vgs; the TS-era loop ran the whole fetch again, twice; quirk 17). The rename is deliberate: the bound
     now counts merges, not fetches.
   - `StoreResult` gains `#[serde(default)] details: Option<Value>`. Keep it as a raw `Value`, read into `StoreDetails` only
     on a re-merge, so a reply whose details do not parse still lands its first merge exactly as today.
   - Split `enrich_once` into two functions and delete `enum Once`:
     - `fn fetch_once(&self, ctx, app_id, current: &Value) -> Option<Fetched>` takes the snapshot read, the known-fix check,
       the args, `store_call`, and every settle path. A store error, a malformed reply, `ok: false`, a missing entry or
       game, and `noData` each return `None`, with their existing log lines verbatim.
     - `fn merge_and_write(&self, ctx, app_id, current: &Value, fetched: Fetched)` does the merging, described below.
     - `struct Fetched { snapshot: Option<Value>, entry: Map<String, Value>, game: Map<String, Value>, details:
       Option<Value> }`.
   - `merge_and_write`:
     - Take `lock_capture` once; `None` returns, as today.
     - Set `expected = snapshot`, then run `for attempt in 1..=MERGE_ATTEMPTS`. Each pass calls `set_if_unchanged(app_id,
       expected.as_ref(), Value::Object(entry), ctx.clock.now_ms())`.
     - `Ok(true)`: run the existing apply-enrichment block verbatim, then return. `Err`: the existing write-failed warn,
       then return.
     - `Ok(false)` on the last attempt: break. On any earlier attempt, read `fresh = ctx.owner.metadata(app_id)` and
       `game_now = ctx.owner.entry(app_id).unwrap_or_else(|| current.clone())` (the library entry, as the old retry read
       it). Call `self.remerge(ctx, app_id, fresh.as_ref(), &game_now, details.as_ref())`. `Ok((e, g))` replaces entry and
       game and sets `expected = fresh`. `Err(code)` logs `Steam metadata merge failed for appId {app_id}: {code}`, then
       returns.
     - After the loop, keep the existing "kept changing during the fetch; left for the next enrichment" warn, verbatim.
   - The CAS `expected` must be the raw re-read `Value`, never a re-serialised entry: the store compares exact JSON.
   - `fn remerge(&self, ctx, app_id, cached: Option<&Value>, current: &Value, details: Option<&Value>) -> Result<(Map<String,
     Value>, Map<String, Value>), &'static str>` returns these reason codes:
     - absent details: `steamlaunch:no-store-details`;
     - details that do not read into `StoreDetails`: `steamlaunch:bad-store-details`;
     - a cached value that does not read into `SteamMetadataEntry`: `steamlaunch:bad-metadata-entry` (`None` stays `None`).

     Otherwise:
     - compute `known_fix_mac32 = self.known_fix_says_mac32(ctx, app_id, cached)` against the fresh entry, because a
       Mach-O verify that lands in between flips it;
     - call `gamelib_steamcm::refresh::store_enrich_result(app_id, parsed.as_ref(), current, &details, known_fix_mac32,
       ctx.clock.now_ms() as i64)`;
     - parse the result as `StoreResult`, and return its entry and game, or `steamlaunch:remerge-no-data` when either is
       missing.

     Log reason codes and the appId only, never a reply, details or entry (T-28-04).
   - `enrich_via_rust` becomes `fetch_once` followed by `merge_and_write` when it answers `Some`. Reword its doc.
   - Shutdown contract (gamelib-conventions): add no thread, timer, task or wait. The loop is CPU-only, runs on the fetching
     thread under the registrant `fetch_metadata_if_needed` already holds, and is bounded by `MERGE_ATTEMPTS`.
   - Module docs. In the Writes paragraph, a stale merge now "is merged again from the fetched store details onto the
     entries there now, up to `MERGE_ATTEMPTS` times (quick 261205-vgs; the TS ran the whole fetch again)". In the D-18
     list sentence, replace the clause that has a merge giving up after its second stale attempt with a note that quirk 17
     is fixed (quick 261205-vgs), and keep quirks 14, 15, 16 and 18-19 as they read. `Fetch::Settled`'s doc becomes
     "written, stale past the merge bound, no data or a failure, each logged".

6. Run the filtered case: it must be GREEN. Expect `enrich--fetch-stale-twice-gives-up` and
   `enrich--fetch-capture-lock-write-makes-stale` to fail at this commit, because each records a second store call the Rust
   no longer makes. Task 2 rewrites them, so leave both untouched here. Reconcile any difference between your hand-derived
   values and the replay's answer to a named `enrich_entry` rule before pinning; never paste the answer unexamined.
   Commit with only this task's paths staged, plus the `git rm`.
  </action>
  <verify>
    <automated>cd src-tauri && GOLDEN_CASE=enrich--merge-stale-once-retries cargo test -j 2 -p gamelib-steamlaunch --test golden_enrich -- --nocapture 2>&1 | grep -E "golden enrich:|test result|panicked" | tail -5   # [HEAD=0 EXPECT==1] N in "golden enrich: compared N floor 25" (at HEAD the case file is absent, so the filter matches nothing and passes vacuously; read N, not the exit code), plus "1 passed; 0 failed"</automated>
    <automated>python3 -I -c "import json;p='src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-once-retries.json';t=open(p).read();d=json.loads(t);s=d['steps'][0];c=[r['channel'] for r in s['rust']];assert d['case']=='enrich--merge-stale-once-retries';assert c==['steamcm_store_enrich','steamlib_apply_enrichment'],c;assert s['rust'][0]['reply']['result']['details']['delisted'] is False;assert s['result']['metadata']['900300']['refresh']==1;assert s['rust'][1]['args'][0]['game']['refresh']==1;assert t==json.dumps(d,indent=2,ensure_ascii=False)+'\n'"   # [HEAD=error:1 EXPECT==0] exit status</automated>
    <automated>test ! -e src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--fetch-stale-once-reruns.json   # [HEAD=error:1 EXPECT==0] exit status</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamcm --lib refresh:: 2>&1 | grep -E "test result|FAILED|panicked" | tail -5   # [HEAD=133 EXPECT>=134] passed, 0 failed</automated>
    <automated>grep -vE '^[[:space:]]*//' src-tauri/crates/gamelib-steamlaunch/src/enrich.rs | grep -c 'ENRICH_ATTEMPTS'   # [HEAD=2 EXPECT==0]</automated>
    <automated>grep -vE '^[[:space:]]*//' src-tauri/crates/gamelib-steamlaunch/src/enrich.rs | grep -c 'store_enrich_result('   # [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c 'two stale merges give up' src-tauri/crates/gamelib-steamlaunch/src/enrich.rs   # [HEAD=1 EXPECT==0]</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlaunch -p gamelib-steamcm --check   # [HEAD=0 EXPECT==0 GUARD MUTATION: a mis-indented line in enrich.rs] exit status. No npx prettier --check: the .rs files have no prettier parser and the fixture is prettier-ignored (both measured with --file-info), so a prettier check here would prove nothing</automated>
  </verify>
  <done>The stale-once case replays green with one store call and a re-merged write that carries `refresh: 1` in both the entry and the applied game. steamcm's ok reply carries `details` and its refresh tests pass (at least 134). The fetch-loop constant is gone and `MERGE_ATTEMPTS = 4` bounds the merge. Only this task's paths are in its commit.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: rewrite the stale-twice and capture-lock cases, and pin the merge bound with an exhaustion case</name>
  <files>src-tauri/crates/gamelib-steamlaunch/tests/golden_enrich.rs, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-twice-retries.json, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--fetch-capture-lock-write-makes-stale.json, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--merge-stale-exhausts-gives-up.json, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/MANIFEST.json</files>
  <behavior>
    - `enrich--merge-stale-twice-retries`: two concurrent writes, each landing just before a metadata write. One store call; the third merge writes; the entry and the applied game carry `refresh: 2`.
    - `enrich--fetch-capture-lock-write-makes-stale`: the held section's write makes the first CAS stale. One store call; the re-merge onto the held entry writes and carries its `heldSection: true` mark.
    - `enrich--merge-stale-exhausts-gives-up`: four concurrent writes. One store call, four stale merges, no apply call. The metadata is left as the fourth write.
    - The whole enrich family replays green: 26 compared, floor 26.
  </behavior>
  <action>
1. `golden_enrich.rs`:
   - `World` gains `stale_merges_left: Mutex<u64>`, seeded in `replay` from `seed.bridge.staleMerges` (default 0).
   - In `impl MetadataWrite for World`, while `stale_merges_left` is above 0, decrement it and call
     `self.concurrent_write(app_id)` before taking the `metadata` lock, then compare as today. That write is what makes this
     CAS stale.
   - In the `"fetch-under-held-lock"` step, when `input.heldWrites` is true the held section's write is `input.heldEntry`
     (panic naming the case unless it is a JSON object). That replaces the lookup of the second store call's `cached` arg,
     because no second store call exists any more. `enrich--fetch-waits-for-capture-lock.json` (`heldWrites: false`) stays
     untouched.

2. Fixtures, written with a scratchpad `python3 -I` script in the `json.dumps` form. Use the same `details` object as Task 1
   on every store reply. Derive each re-merged entry and game by hand from `enrich_entry`'s rules, with now = `BASE_MS`
   (every step has `atMs` 0), then reconcile with the replay as in Task 1.
   - `enrich--merge-stale-twice-retries.json`, built from `enrich--fetch-stale-twice-gives-up.json`; then `git rm` the old
     file.
     - Set `case` to the new stem and `seed.bridge` to `concurrentWrites: 0, staleMerges: 2`.
     - Step 0's `rust` becomes the first store call (args as recorded, reply plus `details`) followed by a
       `steamlib_apply_enrichment` call `{appId: "900300", game: <re-merged game>}` with reply `{"rev": 101, "entry": <that
       same game>}`. That reply shape is the stale-once recording's, where `entry` equals the game sent. The old recording
       gave up and had no apply call.
     - What happens: write 1 lands before CAS 1 (stale), and the re-merge is built on `{art_cover: refresh-1.jpg, refresh:
       1}`. Write 2 builds on that entry and lands before CAS 2 (stale), so the re-merge is built on `{art_cover:
       refresh-2.jpg, refresh: 2}` and the library entry plus `refresh: 2`. CAS 3 writes.
     - `result.metadata["900300"]` is that third merge's entry (it carries `refresh: 2`), and the applied game carries
       `refresh: 2`. The remaining step fields stay as recorded.
   - `enrich--fetch-capture-lock-write-makes-stale.json`, rewritten in place with the same name:
     - Step input gains `heldEntry` = the recorded held-section entry (today's second store call `cached` arg: `art_cover`
       `.../held-section.jpg`, `art_square` "", `extra` `{reqs: []}`, `platformsCaptured` false) plus the unmodelled key
       `"heldSection": true`.
     - `rust` becomes the first store call (plus `details`) followed by the apply call, whose game is re-merged onto the
       library entry (no writer touches the library here) and whose recorded reply is kept.
     - `result.metadata["900300"]` is the re-merged entry, which carries `heldSection: true`. `mid` stays as recorded.
   - `enrich--merge-stale-exhausts-gives-up.json`, new, built from the same stale-twice recording:
     - Set `case` to the new stem and `seed.bridge` to `concurrentWrites: 0, staleMerges: 4`.
     - Step 0's `rust` is the one store call (plus `details`), with no apply call.
     - `result.metadata` is `{"900300": {"art_cover": "https://oracle.invalid/900300/refresh-4.jpg", "refresh": 4}}`.
       `emits` (syncing true, then false), `pendingFetches: []`, `files` and `atMs` are as in the source recording.
     - With `MERGE_ATTEMPTS` at 4, this pins the bound from both sides: a fifth attempt would write, and a bound of 3 would
       leave `refresh-3`.
   - `MANIFEST.json` becomes `{"count": 26, "floor": 26}`.

3. `golden_enrich.rs` module doc:
   - Update the world bullet. The concurrent Refresh write (during each of the first `concurrentWrites` store calls, and
     just before each of the first `staleMerges` metadata writes) rewrites `art_cover` to `refresh-<n>.jpg` and sets the
     unmodelled `refresh: n` on both the metadata and library entries. A re-merged entry and the applied game therefore
     show which write they were built on.
   - Note that a `fetch-under-held-lock` step takes the held write from `input.heldEntry`.
   - Add a paragraph. The four stale-path cases (`enrich--merge-stale-once-retries`, `enrich--merge-stale-twice-retries`,
     `enrich--merge-stale-exhausts-gives-up`, `enrich--fetch-capture-lock-write-makes-stale`) are Rust-authored (quick
     261205-vgs), not TS recordings. The recorder went with the TS in 90.2, and fetching once removed the second store call
     they recorded. Their store replies carry `details`, and a re-merged entry is steamcm's real `enrich_entry` output (its
     shape, not the oracle's stand-in reply's). The u22 `deltas.json` pattern is not used because the call list changed and
     the re-merge cannot be derived from a recording.

Run the whole family, then commit only this task's paths plus the `git rm`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamlaunch --test golden_enrich -- --nocapture 2>&1 | grep -E "golden enrich:|test result|panicked" | tail -5   # [HEAD=25 EXPECT==26] N in "golden enrich: compared N floor N" (floor 26 after), plus "1 passed; 0 failed"</automated>
    <automated>python3 -I -c "
import json
r='src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/'
def L(n):
    t=open(r+n+'.json').read();d=json.loads(t);assert t==json.dumps(d,indent=2,ensure_ascii=False)+'\n',n;assert d['case']==n,n;return d
def ch(d): return [c['channel'] for c in d['steps'][0]['rust']]
a=L('enrich--merge-stale-twice-retries');assert ch(a)==['steamcm_store_enrich','steamlib_apply_enrichment'],ch(a);assert a['seed']['bridge']['staleMerges']==2;assert a['steps'][0]['result']['metadata']['900300']['refresh']==2;assert a['steps'][0]['rust'][1]['args'][0]['game']['refresh']==2
b=L('enrich--fetch-capture-lock-write-makes-stale');assert ch(b)==['steamcm_store_enrich','steamlib_apply_enrichment'],ch(b);assert b['steps'][0]['input']['heldEntry']['heldSection'] is True;assert b['steps'][0]['result']['metadata']['900300']['heldSection'] is True
c=L('enrich--merge-stale-exhausts-gives-up');assert ch(c)==['steamcm_store_enrich'],ch(c);assert c['seed']['bridge']['staleMerges']==4;assert c['steps'][0]['result']['metadata']=={'900300':{'art_cover':'https://oracle.invalid/900300/refresh-4.jpg','refresh':4}}
m=json.load(open(r+'MANIFEST.json'));assert m=={'count':26,'floor':26},m
"   # [HEAD=error:1 EXPECT==0] exit status</automated>
    <automated>test ! -e src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/enrich--fetch-stale-twice-gives-up.json   # [HEAD=error:1 EXPECT==0] exit status</automated>
    <automated>out=$(git diff --no-renames --name-only 46d73c691 -- src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/) && printf '%s\n' "$out" | grep -c .   # [HEAD=0 EXPECT==7 @46d73c691] after both tasks are committed: 2 deleted, 3 added, the capture-lock case and MANIFEST.json modified (git's status is captured before the pipe)</automated>
    <automated>out=$(git diff --no-renames --name-only 46d73c691 -- src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/) && printf '%s\n' "$out" | grep . | grep -vc '/golden/enrich/'   # [HEAD=0 EXPECT==0 @46d73c691 GUARD MUTATION: editing any launch/route/stop fixture]</automated>
    <automated>grep -c 'staleMerges' src-tauri/crates/gamelib-steamlaunch/tests/golden_enrich.rs   # [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c '\.nth(1)' src-tauri/crates/gamelib-steamlaunch/tests/golden_enrich.rs   # [HEAD=1 EXPECT==0]</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlaunch --check   # [HEAD=0 EXPECT==0 GUARD MUTATION: a mis-indented line in golden_enrich.rs] exit status. No npx prettier --check: the fixtures and MANIFEST.json are prettier-ignored and the .rs file has no prettier parser (measured with --file-info)</automated>
  </verify>
  <done>The enrich family replays 26 of 26 green. Every stale-path case records one store call. Stale-twice lands on the third merge with `refresh: 2`. The capture-lock case lands carrying `heldSection: true`. Four stale merges give up with no apply call, leaving `refresh-4`. Golden changes since 46d73c691 are exactly the 7 enrich paths.</done>
</task>

<task type="auto">
  <name>Task 3: close the todo with a Resolution, and run the final gates</name>
  <files>.planning/todos/completed/2026-12-05-steam-enrich-two-stale-merges-give-up.md</files>
  <action>
1. `git mv .planning/todos/pending/2026-12-05-steam-enrich-two-stale-merges-give-up.md .planning/todos/completed/`, then
   append the Resolution, and commit both in ONE commit. In 2af6af130 the rename and the Resolution landed in two commits;
   do not repeat that. Keep the frontmatter as it is (`completed/` is exempt from the triage gate).

2. Append `## Resolution (2026-12-05)`, hand-wrapped at about 120 columns like
   `.planning/todos/completed/2026-12-05-steam-bundled-known-bad-list-is-empty.md`. Prose, no headings below it. Cover:
   - The decision (user-approved, 2026-12-05): a bounded retry of the merge, not a third fetch.
   - What changed: one store call per enrichment; up to 4 merge attempts (`MERGE_ATTEMPTS`); each retry re-reads the
     library and metadata entries under the capture lock and re-merges the fetched details onto them; the
     `steamcm_store_enrich` ok reply now carries `details`; both paths run steamcm's `store_enrich_result`.
   - What did not change: fetch failures, `noData`, shutdown, the first merge's write, the exhaustion warn line.
   - Cases: the two renames, the capture-lock rewrite, the new exhaustion case, and MANIFEST 25 to 26.
   - An `Evidence (macOS):` paragraph quoting the measured numbers from step 3.

3. Run the final gates below. Then run `graphify update .` from the repo root; its output is gitignored, so stage nothing
   from it.
  </action>
  <verify>
    <automated>test -e .planning/todos/completed/2026-12-05-steam-enrich-two-stale-merges-give-up.md && test ! -e .planning/todos/pending/2026-12-05-steam-enrich-two-stale-merges-give-up.md   # [HEAD=error:1 EXPECT==0] exit status</automated>
    <automated>grep -c '^## Resolution' .planning/todos/completed/2026-12-05-steam-enrich-two-stale-merges-give-up.md   # [HEAD=error:2 EXPECT==1]</automated>
    <automated>out=$(git log --format=%h -- .planning/todos/completed/2026-12-05-steam-enrich-two-stale-merges-give-up.md) && printf '%s\n' "$out" | grep -c .   # [HEAD=0 EXPECT==1] one commit carries both the move and the Resolution (git's status is captured before the pipe)</automated>
    <automated>pnpm planning-gates 2>&1 | tail -1   # [HEAD=12 EXPECT==12 GUARD MUTATION: a pending todo missing its ready: key] "12/12 planning gates passed."</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamlaunch --no-fail-fast 2>&1 | grep -E "^test result|FAILED|panicked" | awk '/test result/{p+=$4;f+=$6} /FAILED|panicked/{print} END{print "passed",p,"failed",f}'   # [HEAD=124 EXPECT>=124 GUARD MUTATION: restoring the HEAD stale-twice fixture fails golden_enrich] passed, and "failed 0"</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamcm --lib refresh:: 2>&1 | grep -E "test result|FAILED|panicked" | tail -3   # [HEAD=133 EXPECT>=134] passed, 0 failed</automated>
    <automated>cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamlaunch -p gamelib-steamcm --all-targets 2>&1 | grep -cE '^(warning|error)'   # [HEAD=0 EXPECT==0 GUARD MUTATION: an unused import in enrich.rs] (the pinned CI toolchain; the workspace ratchet is an equality ceiling)</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlaunch -p gamelib-steamcm --check   # [HEAD=0 EXPECT==0 GUARD MUTATION: a mis-indented line in refresh/mod.rs] exit status. No npx prettier --check: this task writes only a .planning todo, which is prettier-ignored (measured with --file-info: ignored true, inferredParser null)</automated>
  </verify>
  <done>The todo is in `completed/` with a measured Resolution, both landing in one commit. Planning gates pass 12/12. All steamlaunch tests pass with 0 failed. The steamcm refresh tests pass (at least 134). Clippy 1.99.1 names nothing in either crate, and cargo fmt is clean.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam store HTTP -> steamcm | appdetails JSON from the network, parsed into `StoreDetails` (unchanged) |
| steamcm reply -> steamlaunch | the `steamcm_store_enrich` reply, now carrying `details`, parsed typed in steamlaunch |
| concurrent writers -> `steam_metadata` | a Refresh or the owner's known-fix seed can write the entry while an enrichment is in flight |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-vgs-01 | Tampering | `merge_and_write` overwriting a concurrent writer's `steam_metadata` entry (lost update) | medium | mitigate | Every write is still `set_if_unchanged`, against the raw entry re-read as `expected`, and the re-merge is built from that same re-read. The marks pin it: `refresh: 2` in the stale-twice case, `heldSection: true` in the capture-lock case |
| T-vgs-02 | Denial of service | an unbounded retry holding the capture lock or the `steamlaunch-enrich` registrant at exit | medium | mitigate | `MERGE_ATTEMPTS = 4`. The re-merge is CPU-only, with no new wait, spawn, timer or task, and the capture lock is taken once. `enrich--merge-stale-exhausts-gives-up` pins the bound from both sides |
| T-vgs-03 | Information disclosure | the new merge-failure warn line | low | mitigate | It logs the appId and a fixed `steamlaunch:` reason code only, never a reply, details or entry (T-28-04) |
| T-vgs-04 | Tampering | malformed `details` or a malformed cached entry reaching the re-merge | low | mitigate | `details` stays a raw `Value` until a re-merge needs it. A parse failure logs a reason code and writes nothing, and the first merge's handling of the reply is unchanged |
| T-vgs-05 | Tampering | hand-written goldens bent so the replay passes | low | mitigate | Expected values are derived from `enrich_entry`'s rules and reconciled to a named rule, never pasted. A diff gate limits golden changes since 46d73c691 to the 7 enrich paths. The harness module doc names the four Rust-authored cases and why |
| T-vgs-SC | Tampering | package installs | low | accept | Nothing is installed: no manifest or lockfile changes (`serde` with `derive` is already a gamelib-steamcm dependency) |
</threat_model>

<verification>
- `golden_enrich`: 1 passed, `golden enrich: compared 26 floor 26` (25 at HEAD).
- `cargo test -j 2 -p gamelib-steamlaunch --no-fail-fast`: 0 failed; at least 124 passed (124 at HEAD).
- `cargo test -j 2 -p gamelib-steamcm --lib refresh::`: 0 failed; at least 134 passed (133 at HEAD).
- clippy 1.99.1 over both crates (`--all-targets`): no warning or error lines (0 at HEAD). `cargo fmt --check` on both crates: exit 0.
- Golden diff since 46d73c691: exactly 7 paths, all under `golden/enrich/`.
- `pnpm planning-gates`: 12/12.
- No `npx prettier --check` anywhere. Every written path is either prettier-ignored (fixtures, MANIFEST, `.planning`) or has
  no prettier parser (`.rs`), measured with `--file-info`. `cargo fmt` is the Rust formatter gate.
</verification>

<success_criteria>
- A stale compare-and-set no longer triggers a second store call. The merge is redone from the one fetch's details onto the
  re-read library and metadata entries, up to 4 attempts, under the capture lock.
- Two stale merges now land (on the third attempt) instead of giving up. Only four stale merges give up, with the existing
  warn line.
- The store op and the re-merge share one steamcm function, so they cannot drift.
- The 22 recorded enrich cases outside the stale path, and every other golden family, replay unchanged.
- The todo is closed in `completed/` with a measured Resolution, in one commit.
</success_criteria>

<output>
Create `.planning/quick/261205-vgs-steam-enrich-fetch-once-retry-only-the-m/261205-vgs-SUMMARY.md` when done
</output>
