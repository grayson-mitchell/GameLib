---
phase: quick-261206-kqw
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
  - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json
  - .planning/todos/pending/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md
  - .planning/todos/completed/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md
files_deleted:
  - .planning/todos/pending/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md
autonomous: true
requirements: ["quick:261206-kqw"]

estimate:
  tokens: 90000
  raw_tokens: 90000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A Steam Refresh emits `steamSyncStatus` `syncing` at most once. A Mac Steam attempt that falls back to CM and then syncs emits `syncing, idle` (it emitted `syncing, syncing, idle`). The frames of every other ending are unchanged"
    - "On the Mac Steam to CM fallback the Refresh inputs (the ACF scans, the `steam_metadata` snapshot, the owner's library) are read once, by the Mac Steam attempt. The CM attempt sends the same arguments with only `source` changed. It reads the inputs itself only when the Mac Steam attempt's own read failed"
    - "The CM arguments the replay compares do not change in any case. At plan time all 12 recorded two-call fallback cases sent byte-identical inputs to both `steamcm_refresh` calls, apart from `source`"
    - "All 42 `golden/refresh` recordings and `MANIFEST.json` stay byte for byte as recorded: the TypeScript oracle is retired and nothing can re-record them. `refresh/deltas.json` names the 13 cases whose emits change. The replay derives the expected emits by one rule, and a guard test proves the rule changes exactly those cases"
    - "The replay counts input reads in every case and pins the count: one read for each case that called `steamcm_refresh` or failed its read, two for `refresh--mac-steam-fallback-inputs-read`, none for the rest"
    - "The todo is in `.planning/todos/completed/` with its frontmatter unchanged and a Resolution note"
  artifacts:
    - path: src-tauri/crates/gamelib-steamsvc/src/refresh.rs
      provides: "The Mac Steam attempt hands the CM path what it already did (the `syncing` frame, and the inputs it read) through a private carry value. No `pub` item changes"
    - path: src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
      provides: "SINGLE_SYNCING_DELTAS, SINGLE_SYNCING_QUICK, the single_syncing_emits rule, the extended deltas guard, and the input-read count pin in replay()"
    - path: src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json
      provides: "13 new reasons naming quick 261206-kqw (23 keys in total)"
    - path: .planning/todos/completed/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md
      provides: "The closed todo, with its Resolution"
  key_links:
    - from: src-tauri/crates/gamelib-steamsvc/src/refresh.rs
      to: src-tauri/crates/gamelib-steamsvc/src/refresh.rs
      via: "Run::go passes the carry from Run::mac_source to Run::with_lease and Run::sync_cm. sync_cm emits `syncing` only when the carry says it was not emitted, and reads the inputs only when the carry holds none"
    - from: src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
      to: src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json
      via: "the deltas guard test: the deltas.json keys are exactly REFUSED_APPLY_DELTAS, ONE_SHAPE_DELTAS and SINGLE_SYNCING_DELTAS together"
    - from: src-tauri/crates/gamelib-steamsvc/src/refresh.rs
      to: src-tauri/crates/gamelib-steamlib/src/refresh.rs
      via: "the reused install inputs are safe only because Owner::apply_refresh never writes an install, resume or mac_arch key onto an entry the owner already holds. That is a read-only dependency, and this plan does not edit gamelib-steamlib"
---

<objective>
Fix the parked todo `2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice`. The user has decided to fix it, so the parking is not re-argued. Two changes:

1. A Mac Steam Refresh that falls back to CM emits `steamSyncStatus` `syncing` once, not twice.
2. It reads the Refresh inputs once, not twice.

Purpose: the renderer gets one `syncing` per Refresh, and the fallback stops reading the same files twice. The 90.2 live gate's Mac items would then show a single `syncing`.

Output: a private carry in `refresh.rs`, the replay pins (one emit rule and one read-count rule), 13 `deltas.json` reasons, and the todo closed.

## Decision: reuse the inputs (the todo's staleness concern does not apply to the current code)

The todo parked this partly because reuse "would also reuse a metadata snapshot that is older by the time of the CM logon". I read each consumer of the inputs. Each one already tolerates inputs older than the apply, however much older:

- **`sent`, the `steam_metadata` snapshot.** `snapshot_metadata` (`refresh_inputs.rs` ~L479) takes it, and it feeds two things: the CM arguments, and the compare-and-set in `apply_metadata_updates` (`refresh_inputs.rs` ~L514, `Store::set_if_unchanged` / `set_if_still_absent`). The compare-and-set skips every entry a concurrent writer changed after `sent` was taken, so the concurrent writer wins (T-79-127). An older `sent` can only let a concurrent writer win more often. It can never overwrite newer data. The one cost: an app enriched lazily during the Mac attempt may be enriched again by the CM call. That is one wasted request, and its write is skipped. Accepted.
- **`previousGames` and `installState`, the owner's library and the ACF scans.** `gamelib-steamlib/src/refresh.rs` (module doc, L1-L17) makes `Owner::apply_refresh` a merge built for exactly this case: "A Refresh is one network call of up to 150 s. The entries it hands back were assembled from install state read before that call". It never writes an install, resume or mac_arch key onto an entry the owner holds. An entry it does not hold goes back through `needs_reconcile` for a reconcile pass. So older scans cannot revert an install.
- **How much older the inputs get.** Reuse ages them by one Mac attempt plus the CM logon. The Mac attempt is bounded by `HELPER_TIMEOUT` (30 s, `gamelib-steamcm/src/macowned.rs`), plus `PICS_TIMEOUT` (25 s) in the `pics-failed` case. The CM call that follows already ages them by up to 150 s, and neither guard above depends on how long that window is.
- **Proof from the recordings.** In all 12 recorded two-call fallback cases, the TypeScript sent byte-identical inputs to both calls (measured at plan time with `jq`: the `steamcm_refresh` args minus `source` are equal). So reuse changes none of the CM arguments the replay compares.

The one exception is when the Mac attempt's own read failed. Then there is nothing to reuse, and the CM attempt reads afresh, as it does today. `refresh--mac-steam-fallback-inputs-read` pins this: a transient read failure, then a successful read. It still emits `syncing` only once.

## How the goldens change (no regeneration exists)

The `golden/refresh` cases are recordings of the TypeScript Refresh. `src/backend/__tests__/oracle/steamSvcRefresh.oracle.test.ts` says it was "RETIRED (90-17)" and `rustRefresh.ts` was deleted in 90-18, so nothing can re-record a case.

The crate already has one way to handle a Rust difference from a recording, used twice (quick 261204-nnh, quick 261205-402):

- the recordings stay byte for byte;
- each changed case gets a reason in `refresh/deltas.json`;
- the replay derives the expectation from the recording by one named rule, never by hand;
- `the_documented_deltas_are_exactly_the_cases_..._rules_change` proves the rule changes exactly the tabled cases.

This plan uses that mechanism. Hand-editing the 13 recorded `emits` arrays would contradict the replay's documented contract ("The recordings stay as the TypeScript wrote them"). It would also break the claim that `deltas.json` records every way the Rust differs.

## Nothing else asserts the double `syncing`

Checked at plan time:

- `grep -rnE 'syncing.{0,60}syncing'` over `src-tauri/crates`, `src-tauri/src`, `src` and `meta`, with the goldens excluded, finds no assertion.
- `src/backend/storeManagers/steam/` holds no `syncing` test.
- The TS oracle test keeps only the case list, the manifest and the floor.
- The non-replay tests in `golden_refresh.rs` (`fixture()`) run with `is_mac: false` and never take the Mac path.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.planning/todos/pending/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md
@src-tauri/crates/gamelib-steamsvc/src/refresh.rs

Read in scope, not whole:

- `src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs`: L1-L180 (module doc, case tables, `one_shape_exec`), L656-L800 (`replay()` up to the answer check, including the INPUTS_FAIL builder at ~L756), the emits comparison at ~L839, and L988-L1073 (the deltas guard test).
- `src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json`: one existing reason, to copy its shape. The file has 10 keys, in sorted order, with 2-space indent.
- `src-tauri/crates/gamelib-steamlib/src/refresh.rs` L1-L17: the merge contract. Read-only.

A PreToolUse hook asks for `graphify query "<question>"` before reading source. Run one scoped query first, for example `graphify query "steamsvc refresh Run try_mac sync_cm"`.

Do not open `graphify-out/GRAPH_REPORT.md` or any golden case JSON whole. Use `jq` on the field you need.

Filter all test output (`2>&1 | tail -40`, or `grep -E` for failure markers).

The working tree carries many unrelated uncommitted changes, including `src-tauri` files in other crates. Stage only this plan's explicit paths, never `git add -A` or `.`. Before every commit, check that `git diff --cached --name-only` lists exactly the task's paths.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: One `syncing` per Refresh, end to end (the replay rule, the deltas, the carry)</name>
  <files>src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json, src-tauri/crates/gamelib-steamsvc/src/refresh.rs</files>
  <behavior>
    - Replaying the 13 cases `refresh--mac-steam-fallback-{account-mismatch, ambiguous-slot, helper-failed, helper-missing, inputs-read, not-logged-on, not-macos, other-kind, parse, pics-failed, timeout, transport, without-reason}` expects `syncing, idle`, the recording with its second `syncing` frame dropped.
    - Every other replayed case expects exactly its recorded emits: the rule is a no-op there.
    - The guard test proves the single-syncing rule changes exactly those 13 cases, and that the `deltas.json` keys are exactly the three tables together.
  </behavior>
  <action>
**RED.** Edit `golden_refresh.rs`:

- Add the `SINGLE_SYNCING_DELTAS` table, with the 13 case ids above, sorted.
- Add `SINGLE_SYNCING_QUICK` set to `"261206-kqw"`.
- Add one rule, `single_syncing_emits(step: &Step) -> Vec<Value>`. It returns the recorded `step.emits()` with every `steamSyncStatus` frame whose `args[0].status` is `syncing` removed after the first such frame. Every other frame stays, in order. Doc-comment it as the existing rules are: the rule stated once, applied to every case, never by hand.
- In `replay()`, compare `emitter.emits()` against `single_syncing_emits(step)` instead of `step.emits()`. Say in the problem message that the expectation is the recording under the single-syncing rule.
- Extend `the_documented_deltas_are_exactly_the_cases_the_two_rules_change` and rename it `..._the_three_rules_change`:
  - the key set is the deduplicated union of the three tables;
  - add a non-vacuous block: over every case that is neither TS_ONLY nor PENDING, the ids where `single_syncing_emits(step) != step.emits()`, sorted, equal `SINGLE_SYNCING_DELTAS`, sorted;
  - add the pair (`SINGLE_SYNCING_DELTAS`, `SINGLE_SYNCING_QUICK`) to the reason-check loop. That loop requires each reason to be longer than 150 chars, to name the quick, and to hold no home path.
- Add a third paragraph to the module doc, after the two existing delta paragraphs, in the same voice: thirteen cases replayed as documented single-syncing deltas (quick 261206-kqw, `refresh/deltas.json`, the table `SINGLE_SYNCING_DELTAS`), and why.

**deltas.json.** Add 13 keys, keeping the file's sorted key order and 2-space indent. Match the corpus by hand: the file is prettier-ignored. Model each reason on the existing ones. It should say:

- "Quick 261206-kqw."
- The recorded TypeScript emitted `steamSyncStatus` `syncing` twice: once when the Mac Steam attempt began, and again when the CM attempt began after Mac Steam fell back. Name the case's fallback. For the macFallback cases, take it from the recorded first reply's `reason` with `jq '.steps[0].rust[0].reply'`. For other-kind, it is a non-macFallback kind. For transport, it is a transport failure. For without-reason, it is a macFallback with no reason. For inputs-read, the Mac attempt's inputs read failed, so the CM attempt read afresh.
- The Rust emits `syncing` at most once per Refresh. On the fallback, the CM attempt reuses the inputs the Mac attempt read (except in inputs-read).
- The replay derives the expected emits from the recording by one rule (`single_syncing_emits`: every `syncing` frame after the first is dropped), never by hand.
- The call order, the CM arguments, the answer, the metadata file and the config document are the recorded ones.
- "rustRefresh.ts went in 90-18, so this case is never re-recorded and this delta is its record."

Use synthetic wording only. Put no path in any reason.

Do NOT edit any recorded `refresh--*.json` case or `MANIFEST.json`.

Run the RED check below. It must fail in `refresh_replays_what_the_typescript_recorded` only, with an emits problem for each of exactly the 13 cases. The guard test passes at RED, because it reads only the recordings.

Commit the two test-side paths: `test(quick-261206-kqw): a Mac Steam fallback Refresh emits syncing once (RED)`.

**GREEN.** Edit `refresh.rs`.

Add a private `Carry` struct deriving `Default`. Its doc: what a Mac Steam attempt that fell back leaves for the CM path. In this task it holds one field, `syncing: bool` (the frame is already out).

Thread it explicitly through the calls. Do not put a `Cell`, `RefCell` or `Mutex` on `Run`: the shell awaits this future on tokio, and an explicit value keeps it simple and `Send`.

- `mac_source` returns a private two-arm enum instead of `Option<RefreshOutcome>`: finished with an outcome, or fall back with a `Carry`.
  - The three gates that never start an attempt (not Mac or path off; no helper; no persisted SteamID) fall back with `Carry::default()`.
  - Any `try_mac` fallback carries `syncing: true`, because `try_mac` emits `syncing` as its first statement. That includes the inputs-read failure.
- `go` returns a finished outcome. Otherwise it keeps the carry and passes it to `with_lease(lease, carry)`. The no-grant `acquire_open` path passes `Carry::default()`.
- `with_lease` hands the carry to `sync_cm`.
- `sync_cm` keeps the empty-SteamID guard first, unchanged. It then emits `syncing` only when `carry.syncing` is false. Rewrite the 34.15 D-06/D-07 comment: `syncing` goes out once a usable lease exists, or it went out earlier, when the Mac Steam attempt began; one per Refresh (quick 261206-kqw).

Update the docs in place: the module doc's "emits `steamSyncStatus` in the TypeScript order" (note that `syncing` goes out at most once per Refresh, which the TypeScript repeated on a Mac Steam fallback), `mac_source` and `try_mac`.

Rules for the change:

- No `pub` item changes.
- No log line gains an app id, a name, a path or a token. That is the module's logging rule.
- Nothing new is spawned or awaited. The `steam-refresh` registrant and the shutdown-token select stay as they are (D-19 and the Rust shutdown contract).

Run the GREEN checks. Commit `refresh.rs`: `fix(quick-261206-kqw): a Mac Steam fallback Refresh emits syncing once`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test golden_refresh 2>&1 | tail -40   # RED (after the test-side edits, before refresh.rs): EXPECT 1 failed (refresh_replays_what_the_typescript_recorded), naming the 13 fallback cases and no other. GREEN: EXPECT `10 passed; 0 failed` and `compared 41 floor 42` [HEAD=10 passed, 0 failed, compared 41 EXPECT the same at GREEN]</automated>
    <automated>node -e 'const d=require("./src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json");const k=Object.keys(d);const s=[...k].sort();if(k.length!==23||k.filter(x=>d[x].includes("261206-kqw")).length!==13||JSON.stringify(k)!==JSON.stringify(s))process.exit(1)'   # [HEAD=10 keys, 0 naming 261206-kqw, sorted EXPECT 23 keys, 13 naming it, still sorted: exit 0]</automated>
    <automated>names=$(git diff --name-only 3ff117968 -- src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden) && test "$names" = src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json   # Diffed against the pre-quick base 3ff117968 (HEAD at plan time), so the gate holds before and after the commits. [HEAD=empty EXPECT exactly deltas.json: no recorded case and no MANIFEST.json changed]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs | grep -c 'SINGLE_SYNCING_DELTAS'   # [HEAD=0 EXPECT>=3: the table, the guard's union, the reason loop]</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check   # [HEAD=exit 0 EXPECT exit 0]. Formatter note: prettier has no parser for .rs (`--file-info` reports inferredParser null for both .rs paths) and deltas.json is prettier-ignored (`"ignored": true`), both measured at plan time. Every path this task writes is outside prettier, so the task carries no prettier check; rustfmt is the formatter here</automated>
  </verify>
  <done>
    - The 13 fallback cases replay as `syncing, idle`, with their recordings untouched.
    - `deltas.json` holds 23 sorted keys, 13 of them naming 261206-kqw.
    - The guard test proves the rule changes exactly those 13 cases.
    - `golden_refresh` reports 10 passed and 0 failed.
    - Two commits: one RED, one fix.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The fallback reads the Refresh inputs once (the read-count pin, the reused inputs)</name>
  <files>src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs, src-tauri/crates/gamelib-steamsvc/src/refresh.rs</files>
  <behavior>
    - Each replayed case reads its inputs as one rule says. One read when the recording holds a `steamcm_refresh` call, or the case is INPUTS_FAIL_ALWAYS. One more read for INPUTS_FAIL_ONCE, because its Mac Steam read failed and the CM attempt reads afresh. No read otherwise (deferred, refused, no-steamid).
    - So the 12 two-call fallback cases read once, `refresh--mac-steam-fallback-inputs-read` reads twice, `refresh--inputs-read-fails-sync-failed` reads once, and every single-call case reads once.
    - The CM call in a fallback case still matches its recorded arguments exactly. ScriptedCm checks them.
  </behavior>
  <action>
**RED.** In `replay()` (`golden_refresh.rs`), install a counting inputs builder in every case, not only in the two INPUTS_FAIL cases:

- Keep a shared `Arc<Mutex<usize>>`, incremented on every builder call.
- The INPUTS_FAIL_ALWAYS and INPUTS_FAIL_ONCE behaviour (fail every call, or fail the first call, with `InputsError::Allowlist`) moves inside the same counting closure.
- Every other case calls `build_refresh_inputs` through it.

After the run, compare the count with `expected_reads(case)`, stated once with a doc comment. The rule is: 1 if the recorded script holds a `steamcm_refresh` call or the id is INPUTS_FAIL_ALWAYS, plus 1 if the id is INPUTS_FAIL_ONCE. On a mismatch, push a problem naming the case and both numbers.

The recordings do not record reads, so this is a Rust-side pin, not a difference from a recording. It gets no `deltas.json` entry.

Run the RED check: it must fail on exactly the 12 two-call fallback cases (2 reads, expected 1). Commit `golden_refresh.rs`: `test(quick-261206-kqw): a Mac Steam fallback Refresh reads its inputs once (RED)`.

**GREEN.** In `refresh.rs`, `Carry` gains `built: Option<Built>`. Fix the `Built` doc while there: the inputs of one Refresh, read once by the first attempt that reaches the read.

- `try_mac`'s fallback carries the inputs it read. Every fallback after a successful read (a non-ok reply, a macFallback reason, a transport error) hands back `built`. `try_mac` already clones `built.args` before adding `source`, so `built` is intact. The inputs-read failure hands back none.
- `mac_source` passes them through in the carry.
- `sync_cm` takes `carry.built` when it holds one. Otherwise it calls `build_inputs`, with the `sync_failed` path unchanged. It inserts its own `cm` source into a clone of the args, as today, and applies against that `Built`'s `sent`. It returns that `Built`'s `bridge_app_ids`.
- Document on `Carry`, briefly, why reuse is safe. This is the objective's Decision in four sentences:
  - the snapshot feeds only the compare-and-set, which a concurrent writer wins;
  - the owner's merge never writes install keys onto a held entry;
  - the extra age is one Mac attempt (helper bounded at 30 s) plus the logon, against a CM call that already ages the inputs by up to 150 s;
  - when the Mac read failed, the CM attempt reads afresh.

Same rules as Task 1: no `pub` change, no interior mutability on `Run`, no new log content, nothing spawned.

Run the GREEN checks: the replay, the whole crate, fmt, and clippy, with its baseline recorded before the edit. Commit `refresh.rs`: `fix(quick-261206-kqw): a Mac Steam fallback Refresh reads its inputs once`.

Then run `graphify update .` to refresh the AST graph (CLAUDE.md). `graphify-out/` is gitignored, so it adds nothing to commit.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test golden_refresh 2>&1 | tail -40   # RED: EXPECT 1 failed, read-count problems for exactly the 12 two-call fallback cases. GREEN: EXPECT `10 passed; 0 failed` and `compared 41 floor 42` [HEAD=10 passed, 0 failed EXPECT the same]</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast 2>&1 | grep -E '^test result|FAILED|panicked' | tail -40   # EXPECT every `test result: ok`, 0 failed, and no FAILED or panicked line. Record the step-0 totals before editing and compare</automated>
    <automated>d=$(git diff 3ff117968 -- src-tauri/crates/gamelib-steamsvc/src/refresh.rs) && test -n "$d" && test "$(printf '%s\n' "$d" | grep -cE '^[-+][[:space:]]*pub ')" = 0   # Diffed against the pre-quick base 3ff117968, so it holds before and after the commits; `test -n` keeps it from passing on an empty diff. [HEAD=empty diff, 0 pub lines EXPECT a non-empty diff with 0 changed pub lines: no public signature changed, so the shell dispatch (src-tauri/src/steamsvc_dispatch.rs) needs no edit or rebuild here]</automated>
    <automated>cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short 2>&1 | grep -cE 'gamelib-steamsvc.*: (warning|error)'   # [HEAD=0, measured at plan time on 3ff117968 EXPECT 0. grep prints 0 and exits 1 when the count is zero. Re-measure at step 0 if unrelated work has landed in the crate since]</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check   # [HEAD=exit 0 EXPECT exit 0]. No prettier check: both paths are .rs, which prettier has no parser for (measured with --file-info at plan time)</automated>
  </verify>
  <done>
    - Every case reads its inputs the pinned number of times. The 12 fallback cases read once.
    - `golden_refresh` and the whole `gamelib-steamsvc` crate pass, and fmt is clean.
    - Clippy is at its baseline, and no `pub` line changed.
    - Two commits: one RED, one fix.
  </done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with a Resolution note</name>
  <files>.planning/todos/pending/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md, .planning/todos/completed/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md</files>
  <action>
`git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/`, keeping its name. Keep its frontmatter byte for byte: the 11 lines from `---` to `---`, including `severity: minor`, `platform: macos` and `ready: live-gate`. Leave the existing sections as they are.

Append a `## Resolution (2026-12-06)`, in the voice of `.planning/todos/completed/2026-12-02-steam-refresh-failure-answers-have-three-shapes.md`. Keep it short. It should cover:

- the four commit hashes, from `git log --oneline --grep=quick-261206-kqw`;
- that `syncing` now goes out once per Refresh, and that the fallback reuses the Mac attempt's inputs unless that read failed;
- why the todo's staleness concern does not hold, in two or three sentences from the objective's Decision: the compare-and-set, the owner merge, the 30 s helper bound against the 150 s CM call;
- that the goldens were not re-recorded, because the oracle is retired: 13 `deltas.json` reasons and the `single_syncing_emits` rule, plus the replay's new input-read pin;
- that the 90.2 live gate's Mac items, if run, would show a single `syncing`. No live run was part of this quick.

Stage only the two todo paths. `git mv` stages the deletion and the addition, then `git add` the edited completed file. Check `git diff --cached --name-only`. Commit with plain `git commit`, not a gsd-tools commit without `--files`, which sweeps every dirty `.planning` file: `docs(quick-261206-kqw): close the Refresh syncing-twice todo`.
  </action>
  <verify>
    <automated>test ! -e .planning/todos/pending/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md && test -f .planning/todos/completed/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md   # [HEAD=pending exists, completed absent EXPECT exit 0]</automated>
    <automated>orig=$(git show 3ff117968:.planning/todos/pending/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md) && diff <(printf '%s\n' "$orig" | head -11) <(head -11 .planning/todos/completed/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md)   # Read from the pre-quick base 3ff117968, so it holds before and after the commit. EXPECT no output and exit 0: the frontmatter is unchanged</automated>
    <automated>grep -c '^## Resolution (2026-12-06)' .planning/todos/completed/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md   # [HEAD=absent EXPECT 1]</automated>
    <automated>pnpm planning-gates 2>&1 | tail -15   # EXPECT every gate passes. The todo gate scopes pending/ only</automated>
    <automated>out=$(git show --name-only --no-renames --format= HEAD) && test "$(printf '%s\n' "$out" | sort)" = "$(printf '%s\n' .planning/todos/completed/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md .planning/todos/pending/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md | sort)"   # After the commit. EXPECT exit 0: the commit holds exactly the pending path (deleted) and the completed path. Formatter note: both are under .planning, which is prettier-ignored (measured with --file-info at plan time: "ignored": true), so no prettier check is carried</automated>
  </verify>
  <done>
    - The todo is in `completed/`, with the same frontmatter and a Resolution naming the commits, the decision and the delta route.
    - `planning-gates` is green.
    - One commit touching only the two todo paths.
  </done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high. No threat here is high. Threat IDs use the quick's own namespace (`T-kqw-NN`).

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| concurrent `steam_metadata` writers -> the Refresh's metadata apply | lazy enrichment or a per-game capture can write between the snapshot and the apply. Reuse widens that window by one Mac attempt plus the CM logon |
| ACF and library state on disk -> the owner's library | install state read before the CM call is applied after it |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-kqw-01 | Tampering | `apply_metadata_updates` with an older `sent` | low | mitigate | The compare-and-set is unchanged (`Store::set_if_unchanged` / `set_if_still_absent`), so a concurrent writer still wins and no newer entry is overwritten. The `refresh--metadata-*` golden cases still replay green |
| T-kqw-02 | Tampering | `Owner::apply_refresh` with older install inputs | low | accept | The owner never writes an install, resume or mac_arch key onto an entry it holds, and an entry it does not hold is reconciled through `needs_reconcile` (`gamelib-steamlib/src/refresh.rs`). This plan does not touch either |
| T-kqw-03 | Information disclosure | the new `deltas.json` reasons | low | mitigate | Synthetic wording only. The guard test asserts that no reason holds a home path |
| T-kqw-04 | Denial of service | exit while a fallback Refresh is in flight | low | accept | Nothing is spawned or newly awaited. The `steam-refresh` registrant and the shutdown-token select around the CM call are unchanged (D-19, the Rust shutdown contract) |
| T-kqw-SC | Tampering | package installs | low | accept | Nothing is installed: no manifest and no lockfile change |
</threat_model>

<verification>
- `cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast 2>&1 | grep -E '^test result|FAILED|panicked' | tail -40`: 0 failed.
- `golden_refresh` reports `compared 41 floor 42`, 10 passed.
- Only `deltas.json` differs under `tests/fixtures/golden` from the pre-quick HEAD.
- `refresh.rs` changes no `pub` line.
- The todo is closed, and `pnpm planning-gates` is green.
</verification>

<success_criteria>
- A Mac Steam to CM fallback Refresh emits `syncing` once and reads its inputs once. When the Mac read failed, it reads exactly once more.
- The CM arguments are the recorded ones in every case.
- The goldens record the change through 13 `deltas.json` reasons and one rule, with a non-vacuous guard. No recording was edited.
- Five commits (RED, fix, RED, fix, docs), each staging only its own paths.
</success_criteria>

<output>
Create `.planning/quick/261206-kqw-steam-refresh-a-mac-steam-attempt-that-f/261206-kqw-SUMMARY.md` when done. Include the step-0 clippy count and crate test totals.
</output>
