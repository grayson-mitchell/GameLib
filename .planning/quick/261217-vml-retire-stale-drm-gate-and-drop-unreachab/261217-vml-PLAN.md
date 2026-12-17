---
phase: quick-261217-vml
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steambridge/tests/golden_drm_launch.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_launch_head.rs
  - src-tauri/crates/gamelib-steambridge/tests/shutdown_head.rs
  - src-tauri/crates/gamelib-steambridge/tests/shutdown_overlay.rs
  - src-tauri/crates/gamelib-steambridge/tests/shutdown_reactions.rs
  - src-tauri/crates/gamelib-steambridge/src/lib.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/seam.rs
  - src-tauri/crates/gamelib-steambridge/src/head/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/head/run.rs
  - src-tauri/crates/gamelib-steambridge/src/head/ports.rs
  - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
  - src-tauri/crates/gamelib-steambridge/src/head/settings.rs
  - src-tauri/crates/gamelib-steambridge/src/head/known_fixes.rs
  - src-tauri/crates/gamelib-steambridge/src/head/connectivity.rs
  - src-tauri/crates/gamelib-steambridge/src/head/notices.rs
  - src-tauri/crates/gamelib-steambridge/src/clone/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/clone/runner_settings.rs
  - src-tauri/crates/gamelib-steambridge/src/overlay/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/overlay/seam.rs
  - src-tauri/crates/gamelib-steambridge/src/overlay/steps.rs
  - src-tauri/crates/gamelib-steambridge/src/overlay/prepare.rs
  - src-tauri/crates/gamelib-steambridge/src/session/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/session/reactions.rs
  - src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs
  - src-tauri/crates/gamelib-engine/src/bottles/paths.rs
autonomous: true
requirements:
  - "261217-vml item 1: retire the stale pre-cutover DRM gate (and its stale siblings)"
  - "261217-vml item 2: drop the bottle guard's unreachable default-name comparison"

estimate:
  tokens: 80000
  raw_tokens: 80000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "golden_drm_launch is green: the D-13 pre-cutover source gate and its rust_files helper are gone, and the file is byte-identical to its copy at 61121790a4, the 97.3 branch's own retirement of the same gate, so merging that branch later adds no conflict"
    - "golden_launch_head's sibling source gate keeps its live half (D-14: head/run.rs names no update gate) under the name the_head_holds_no_update_gate, with a doc that no longer claims the head is not live"
    - "No doc comment in gamelib-steambridge src/ or tests/ still claims that the head, the DRM seam, the overlay seam/steps, the reactions, the clone core or the runner registry is not built or not called live before 97.3; every replacement sentence names a fact true at HEAD (the shell builds it in steambridge_dispatch.rs since 97.3-07, Play reaches bridge_play through play.rs since 97.3-08)"
    - "per_game_name no longer compares its built name with STEAM_BOTTLE_DEFAULT_NAME; the shared GameLibSteam bottle is still unreachable (as an app id it is InvalidAppId, and every numeric app id yields GameLibSteamBridge-<digits>), and a caller's protected name is still refused (the bottle_lifecycle goldens stay green)"
    - "guard.rs and gamelib-engine's paths.rs no longer say the guard refuses the shared bottle by name"
    - "A trial merge of HEAD with phase/97.3-bridge-cutover-gate reports no conflicted path under src-tauri/"
  artifacts:
    - path: src-tauri/crates/gamelib-steambridge/tests/golden_drm_launch.rs
      provides: "the DRM launch goldens without the expired D-13 source gate"
    - path: src-tauri/crates/gamelib-steambridge/tests/golden_launch_head.rs
      provides: "the_head_holds_no_update_gate, the D-14 half of the old sibling gate"
      contains: "fn the_head_holds_no_update_gate"
    - path: src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs
      provides: "per_game_name with the step-(3) check over the caller's protected names only"
  key_links:
    - from: src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs
      to: src-tauri/crates/gamelib-steaminstall/src/bridge_facts.rs
      via: "per_game_name's only name source is bridge_bottle_name_for, which formats GameLibSteamBridge-<app id> for an all-digit app id and answers None otherwise"
    - from: src-tauri/crates/gamelib-steambridge/src/bottle/stop.rs
      to: src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs
      via: "the only two callers (stop.rs:65 and :124) pass an app id, the caller's protected names and a home; no caller can hand per_game_name a bottle name"
---

<objective>
Two small fixes in `gamelib-steambridge`, one commit each.

1. Retire the red pre-cutover gate `golden_drm_launch::nothing_live_names_the_drm_seam_or_the_head`, and clear what it left behind: the sibling gate that still claims the head is not live, and the doc comments that still say so.
2. Drop the unreachable default-name comparison from `bottle/guard.rs:104`. The same comparison was already removed from the engine's `remove_bridge.rs` in b48011751c.

Purpose: `cargo test -p gamelib-steambridge` is red on main because a time-boxed invariant outlived its deadline. The guard carries a dead clause, and docs on two crates describe it as a live refusal.

Output: two commits plus the SUMMARY. The SUMMARY is left uncommitted for the orchestrator.

**Confirmed at plan time (HEAD `e0d8285b70`): the hypothesis holds.**
- The gate was added in `f8c1b54131` (97.1-10) to enforce D-13 as 97.1-10-PLAN.md wrote it: "no production code constructs a HeadCtx or calls head::run or ProdDrmSeam **before the 97.3 cutover**". Its own doc says "before the 97.3 cutover". It was an expiring invariant.
- The cutover wired the head on purpose. `b8079bec91` (97.3-07) installs `HeadCtx` and `ProdDrmSeam` at boot, in `steambridge_dispatch.rs` (`bridge_head_parts_over`, `install_bridge_head`, `head_ctx_over`). `19beda2901` (97.3-08) routes Play through `head::run::bridge_play` in `gamelib-steamlaunch/src/play.rs`.
- The gate has been red since 97.3-07. 97.3-11-SUMMARY and 97.3-13-SUMMARY list it as "pre-existing, left alone" and never retired it. The wiring is not the bug.
- The 97.3 phase branch already retired it. `phase/97.3-bridge-cutover-gate` (worktree `.claude/worktrees/phase-97.3`, live gate in progress) deleted the same 40 lines in `61121790a4` (97.3-19). That branch is not merged to main. Main has not touched the file since the merge base, so applying that commit's hunk to this file gives byte-identical content, and the later merge stays clean. Its other change, to the two shell tests in `steambridge_dispatch.rs`, is out of scope here.
- Sibling gates: no other test scans the shell or steamlaunch sources for these names. One sibling has the same shape: `golden_launch_head.rs:730-742`. Its doc and name claim "D-14 and D-13", but its body checks only the D-14 half: `head/run.rs` names no update gate. That half is still a live invariant, because the update gate stays the router's pre-step per 97.3-08-SUMMARY. Narrow it, do not delete it.
- Stale doc comments: 28 lines in `gamelib-steambridge` src/tests carry the word "dark", and 18 lines cite D-13 with "before/until 97.3". All of them describe the pre-cutover state, and they are listed in Task 1. Out of scope: the separate class of comments saying the TypeScript shares a directory or names "until 97.3" (`drm/component.rs`, `drm/valve_client.rs`, `clone/build.rs`, `head/run.rs:34`, `session/reactions.rs:11`, `overlay/seam.rs:60`, `head/prod.rs:1097`, `tests/shutdown_clone.rs:319`). They track the TS deletion still in flight on the 97.3 branch (97.3-18), so they are reported, not edited.

**Confirmed at plan time: item 2 is unreachable for every caller.**
- `per_game_name(app_id, protected_names, home)` builds `name` only from `bridge_bottle_name_for(app_id)` (`gamelib-steaminstall/src/bridge_facts.rs:27`). That function returns `format!("GameLibSteamBridge-{app_id}")` for an all-digit id, and `None` otherwise. Step (2) only accepts a name that equals its own sanitize result. Every name that reaches step (3) starts with the 19-character `GameLibSteamBridge-`, so it can never equal the 12-character `GameLibSteam`, whatever the input.
- Callers: only `bottle/stop.rs:65` and `bottle/stop.rs:124` in the whole `src-tauri` tree. Both pass an app id, and the signature takes no name, so no caller can inject one.
- The `pub use ... STEAM_BOTTLE_DEFAULT_NAME` re-export at `guard.rs:25` stays. `bottled/facts.rs`, `bottled/provision.rs`, `session/stop.rs` and `gamelib-steamlaunch/src/direct.rs:80` import it from there.
- The 97.3 branch does not touch `guard.rs` or `paths.rs`.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md

Project rules that bind this plan:
- Token economy: filter every cargo run to failures plus the summary line, as the verify commands below do.
- Cargo: prefix with `CARGO_TARGET_DIR=../GameLib-gate-target`. The default target is bloated and slow, per memory "Bloated cargo target slows tests". It may hold stale builds from other worktrees, and cargo rebuilds what changed. Every command assumes the checkout root as cwd.
- Formatter check: `npx prettier --file-info` on a `.rs` path reports `{ "ignored": false, "inferredParser": null }` (measured on this tree, `guard.rs`). prettier has no Rust parser, so `--check` cannot check these files. The formatter gate for them is `cargo fmt --check`, scoped to the touched crates. The SUMMARY lives under `.planning`, which prettier ignores, so it gets no prettier check.
- Commits: stage the task's paths explicitly with `git add <paths>`. Never use `git add -A`, `git commit -a` or an unscoped gsd-tools commit (memory "GSD commit sweeps .planning"). The untracked `.planning/debug/922-nile-sideload-windows-tests.md` is not this task's file and must stay untouched.
- Memory "No users yet: no back-compat": the test renames below need no alias.

Facts the executor needs (HEAD `e0d8285b70`):
- The gate under retirement is `fn nothing_live_names_the_drm_seam_or_the_head` (`tests/golden_drm_launch.rs:710-733`), with its helper `fn rust_files` at `:695-708`. `use std::path::PathBuf` stays, because `PlainPorts` uses it at `:85` and `:90`.
- The shell builds every formerly unwired type in `src-tauri/src/steambridge_dispatch.rs`. Each of these has at least one hit there: `ProdDrmSeam`, `HeadCtx`, `ProdOverlaySeam`, `ProdOverlaySteps`, `ProdOverlayStatePort`, `LazyReactionEffects`, `RunnerRegistry`, `ProdSettingsSource`, `ProdHeadOps`, `ProdNoticePorts`, `ProdEnginePorts`, `ProdKnownFixPorts`, `with_reaction_effects`. Boot path: `bridge_head_parts_over` (`:1975`), `install_bridge_head` (`:2117`), `head_ctx_over` (`:2122`), all from 97.3-07. Play reaches the head through `bridge_play` in `src-tauri/crates/gamelib-steamlaunch/src/play.rs:158` (97.3-08).
- Guard tests: `bottle::guard::tests` (lib) and `tests/golden_bottle_lifecycle.rs`. The goldens `bottle_lifecycle--*-refused-protected-bottle.json` and `--stop-refused-stored-steam-bottle-name.json` refuse a caller-protected `GameLibSteamBridge-206060`, which step (3) still refuses.
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Retire the expired D-13 gate the 97.3 cutover left red, narrow its sibling to the live D-14 half, and correct the not-yet-live doc comments</name>
  <files>src-tauri/crates/gamelib-steambridge/tests/golden_drm_launch.rs, src-tauri/crates/gamelib-steambridge/tests/golden_launch_head.rs, src-tauri/crates/gamelib-steambridge/tests/shutdown_head.rs, src-tauri/crates/gamelib-steambridge/tests/shutdown_overlay.rs, src-tauri/crates/gamelib-steambridge/tests/shutdown_reactions.rs, src-tauri/crates/gamelib-steambridge/src/lib.rs, src-tauri/crates/gamelib-steambridge/src/drm/mod.rs, src-tauri/crates/gamelib-steambridge/src/drm/seam.rs, src-tauri/crates/gamelib-steambridge/src/head/mod.rs, src-tauri/crates/gamelib-steambridge/src/head/run.rs, src-tauri/crates/gamelib-steambridge/src/head/ports.rs, src-tauri/crates/gamelib-steambridge/src/head/prod.rs, src-tauri/crates/gamelib-steambridge/src/head/settings.rs, src-tauri/crates/gamelib-steambridge/src/head/known_fixes.rs, src-tauri/crates/gamelib-steambridge/src/head/connectivity.rs, src-tauri/crates/gamelib-steambridge/src/head/notices.rs, src-tauri/crates/gamelib-steambridge/src/clone/mod.rs, src-tauri/crates/gamelib-steambridge/src/clone/runner_settings.rs, src-tauri/crates/gamelib-steambridge/src/overlay/mod.rs, src-tauri/crates/gamelib-steambridge/src/overlay/seam.rs, src-tauri/crates/gamelib-steambridge/src/overlay/steps.rs, src-tauri/crates/gamelib-steambridge/src/overlay/prepare.rs, src-tauri/crates/gamelib-steambridge/src/session/mod.rs, src-tauri/crates/gamelib-steambridge/src/session/reactions.rs</files>
  <precondition>Commit 61121790a4 (97.3-19, the 97.3 branch's retirement of the same gate) is reachable: `git cat-file -e 61121790a4^{commit}` exits 0.</precondition>
  <action>
This task touches 24 files, more than the usual five. Twenty-two of the edits are comment-only, and one commit keeps the whole retirement atomic, so the orchestrator's two-task shape is kept.

1. Retire the gate (D-13 expired at the 97.3 cutover). Apply the exact hunk of `61121790a4` for this one file: pipe `git diff 61121790a4^ 61121790a4 -- src-tauri/crates/gamelib-steambridge/tests/golden_drm_launch.rs` into `git apply`. This removes the gate test and its helper at `:695-733`. Do not hand-edit: byte identity with the 97.3 branch is what keeps the later merge clean. If `git apply` refuses, stop and report. Do not improvise a different deletion.

2. Narrow the sibling gate in `tests/golden_launch_head.rs:730-742`. Rename the test function to `the_head_holds_no_update_gate`. Rewrite its doc to state only D-14: the head (`src/head/run.rs`, comment lines excluded) names no update gate, because the pre-launch update gate is the router's pre-step (97.3-08). Drop the D-13 half and the "nothing calls it live" clause: the head is live since 97.3-07 and 97.3-08. Leave the body unchanged.

3. Correct the doc comments that still describe the pre-cutover state. These are the 28 lines in `gamelib-steambridge` src/tests that the first `<verify>` gate counts, plus the 18 lines that cite D-13 with "before" or "until" 97.3, as the second gate counts. The two sets overlap. Sites at HEAD:
   - `src/lib.rs:29`, `:34`, `:41`, `:56`
   - `src/drm/mod.rs:6`, `:44-45`
   - `src/drm/seam.rs:19-20`
   - `src/head/ports.rs:5`, `:570`
   - `src/head/known_fixes.rs:7`
   - `src/head/run.rs:4-5`
   - `src/head/connectivity.rs:2`
   - `src/head/mod.rs:4-6`, `:23`
   - `src/head/settings.rs:10`
   - `src/head/prod.rs:416`, `:905`
   - `src/head/notices.rs:2`
   - `src/clone/runner_settings.rs:15`
   - `src/clone/mod.rs:9`
   - `src/overlay/seam.rs:29`
   - `src/overlay/prepare.rs:27`
   - `src/overlay/steps.rs:22-23`
   - `src/overlay/mod.rs:1-2`
   - `src/session/reactions.rs:14-15`, `:108`, `:529-530`
   - `src/session/mod.rs:113`
   - `tests/shutdown_head.rs:4`, `tests/shutdown_overlay.rs:5`, `tests/shutdown_reactions.rs:5`

   Rules for each site:
   (a) Delete the claim that the item is not built, not called, not constructed or not filled live before the cutover. Keep everything else in the sentence: the phase provenance, golden or recording references, intra-doc links, and the D-11/D-14 and other decision cites. Re-wrap to the surrounding width.
   (b) Where the sentence needs a replacement to stay true, state only a fact you have confirmed by grep at HEAD. Use one of: the shell builds it at boot in `src-tauri/src/steambridge_dispatch.rs` (`bridge_head_parts_over` / `head_ctx_over`, 97.3-07); Play reaches `head::run::bridge_play` through `gamelib-steamlaunch`'s `play.rs` (97.3-08); the shell fills it through `with_reaction_effects` (97.3-07). For `session/mod.rs:113`, the field is a no-op unless the shell fills it through `with_reaction_effects` (97.3-07). For the three `tests/shutdown_*.rs` headers, keep "what is proven here is the mechanism ..." and drop only the not-live preamble.
   (c) Do not write the replacement as "was X until 97.3". Neither gate allows a D-13 line saying "before" or "until" 97.3, or a line with the bare word the first gate counts.
   (d) Do not touch the TypeScript-coexistence class of "until 97.3" comments listed in the objective. They are out of scope, and the SUMMARY lists them as a follow-up for the 97.3 close-out.
   (e) `src/overlay/steps.rs`: edit only lines 22-23. Leave line 24 (blank) and the `use` lines below it untouched. The 97.3 branch rewrites line 25, and a one-line gap merges clean (measured with `git merge-tree`).

4. Run the verify block. If the trial merge in the last gate names any `src-tauri/` path, revert this task's comment edit in that file, note it in the SUMMARY, and re-run the gate.

5. Commit only the 24 paths above as `test(quick-261217-vml): retire the expired D-13 pre-cutover gate and its stale siblings`. The body names `61121790a4` as the source of the deletion hunk and gives the reason: the head is live since 97.3-07/08.
  </action>
  <verify>
    <automated>CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge --test golden_drm_launch --test golden_launch_head --test shutdown_head --test shutdown_overlay --test shutdown_reactions 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge -- --check 2>&1 | tail -20</automated>
    <automated>grep -c 'fn nothing_live_names_the_drm_seam_or_the_head' src-tauri/crates/gamelib-steambridge/tests/golden_drm_launch.rs # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c 'fn rust_files' src-tauri/crates/gamelib-steambridge/tests/golden_drm_launch.rs # [HEAD=1 EXPECT==0]</automated>
    <automated>git diff --quiet 61121790a4 -- src-tauri/crates/gamelib-steambridge/tests/golden_drm_launch.rs; echo $? # [HEAD=1 EXPECT==0] byte-identical to the 97.3 branch's retirement</automated>
    <automated>grep -c 'the_head_is_dark' src-tauri/crates/gamelib-steambridge/tests/golden_launch_head.rs # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c 'fn the_head_holds_no_update_gate' src-tauri/crates/gamelib-steambridge/tests/golden_launch_head.rs # [HEAD=0 EXPECT==1]</automated>
    <automated>grep -rniE '\bdark\b' src-tauri/crates/gamelib-steambridge/src src-tauri/crates/gamelib-steambridge/tests | grep -c . # [HEAD=28 EXPECT==0]</automated>
    <automated>grep -rnE 'D-13' src-tauri/crates/gamelib-steambridge/src src-tauri/crates/gamelib-steambridge/tests | grep -cE '(before|until) (the )?97\.3' # [HEAD=18 EXPECT==0]</automated>
    <automated>out=$(git merge-tree --write-tree --name-only HEAD phase/97.3-bridge-cutover-gate); s=$?; [ "$s" -le 1 ] || echo "merge-tree did not run (exit $s): the branch is gone or git failed; say so in the SUMMARY"; printf '%s\n' "$out" | grep -c '^src-tauri/' # [HEAD=0 EXPECT==0 @e0d8285b70 GUARD MUTATION: a comment edit within one line of a 97.3-branch hunk, e.g. touching overlay/steps.rs line 24 or 25] run after the commit; exit 1 from merge-tree is expected (the .planning/ and TS conflicts exist at HEAD)</automated>
  </verify>
  <done>The five named test targets are green, and `golden_drm_launch` is green for the first time since 97.3-07. The gate and its helper are gone, and the file matches `61121790a4` byte for byte. The sibling is renamed and checks D-14 only. No steambridge doc line carries the not-live wording. `cargo fmt --check` is clean, the trial merge with the 97.3 branch adds no `src-tauri/` conflict, and one commit exists.</done>
</task>

<task type="auto">
  <name>Task 2: Drop the bottle guard's unreachable default-name comparison and the docs that describe it as a live refusal</name>
  <files>src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs, src-tauri/crates/gamelib-engine/src/bottles/paths.rs</files>
  <action>
1. Re-confirm reachability before editing. Do not take it from the sibling commit b48011751c. Run `grep -rn --include='*.rs' 'per_game_name(' src-tauri` and confirm the only callers outside `guard.rs` are `bottle/stop.rs:65` and `:124`. Read `bridge_bottle_name_for` in `src-tauri/crates/gamelib-steaminstall/src/bridge_facts.rs:27` and confirm it still prefixes `GameLibSteamBridge-`. If either has changed, stop and report.

2. `src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs:104`: remove the `STEAM_BOTTLE_DEFAULT_NAME` equality from the step-(3) condition. Keep only the check over the caller's trimmed protected names, and keep the `Protected` refusal and its log line. Above it, add a one-line comment matching the engine's sibling at `gamelib-engine/src/bottles/remove_bridge.rs:151`: the name always starts with `GameLibSteamBridge-` (prefix plus ASCII digits), so it is never the shared Steam bottle's. Keep the `pub use` re-export at `:25`, because four modules import the constant from there.

3. Correct the docs in the same file:
   - Module doc item 3 (`:9`): the check is now each trimmed name the caller sends (CR-01). Add that the shared Steam bottle needs no check here because no per-game name can spell it (96.3-06).
   - `per_game_name`'s doc (`:78-80`): drop the sentence saying the shared name is protected unconditionally. Say instead that no per-game name can be it.
   - The test at `:188`: rename it to `a_blank_protected_name_protects_nothing_and_no_per_game_name_is_the_default`. Reword its comment at `:191` to say the shape of the name excludes the shared bottle, so the const assertion pins the name the shape excludes. Leave the assertions unchanged.
   - The comment at `:289-290` in `every_per_game_entry_refuses_the_shared_bottle_name_padded_or_not`: since b48011751c the engine's removal can no longer build that name either. Reword it to say so.

4. `src-tauri/crates/gamelib-engine/src/bottles/paths.rs:16-18`: the `STEAM_BOTTLE_DEFAULT_NAME` doc still says `bottle::guard` refuses the shared bottle by its name. Reword it so neither the steambridge `bottle::guard` nor this crate's `remove_bridge_bottle` can build that name, because both build names ending in `-<digits>`. Doc-only change.

5. Commit only these two paths as `refactor(quick-261217-vml): drop the bottle guard's unreachable default-name comparison`. In the body, give the reachability proof in one line each: the name source and the two callers.
  </action>
  <verify>
    <automated>CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge --lib bottle::guard 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20</automated>
    <automated>CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge --test golden_bottle_lifecycle 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge -p gamelib-engine -- --check 2>&1 | tail -20</automated>
    <automated>grep -v '^\s*//' src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs | grep -c 'name == STEAM_BOTTLE_DEFAULT_NAME' # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c 'GameLibSteam` always' src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c 'always.protected' src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs # [HEAD=2 EXPECT==0]</automated>
    <automated>grep -c 'still_protects_the_default' src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c 'its own removal refuses' src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c 'refuses it by this name' src-tauri/crates/gamelib-engine/src/bottles/paths.rs # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c 'pub use gamelib_engine::bottles::paths::STEAM_BOTTLE_DEFAULT_NAME' src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs # [HEAD=1 EXPECT==1 @e0d8285b70 GUARD MUTATION: deleting the re-export along with the comparison, which breaks four importers]</automated>
  </verify>
  <done>Every `bottle::guard` lib test and the `golden_bottle_lifecycle` replay are green with their assertions unchanged. Step (3) checks only the caller's protected names. No doc in `guard.rs` or `paths.rs` claims a by-name refusal of the shared bottle, the re-export is still there, `cargo fmt --check` is clean, and one commit exists.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| wire or in-process caller → `per_game_name` | the app id and protected names come from the caller and decide which bottle a stop, remove or provision targets |
| test suite → future edits | a retired source gate no longer guards the wiring it used to guard |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-vml-01 | Elevation of privilege | `bottle::guard::per_game_name` | high | mitigate | Dropping the clause must not let a per-game op reach the shared `GameLibSteam` bottle, which hosts the Windows Steam client. The name has one source, `bridge_bottle_name_for`, which emits `GameLibSteamBridge-` plus an all-digit id or nothing. Step (2) keeps names to their own sanitize result. `every_per_game_entry_refuses_the_shared_bottle_name_padded_or_not` stays green unchanged and pins both the app-id side and the numeric side. Task 2 step 1 re-checks the name source and both callers before the edit |
| T-vml-02 | Tampering | retired D-13 gate | low | accept | The invariant was time-boxed to "before the 97.3 cutover", and the cutover wired the head on purpose (97.3-07/08). The live wiring now has positive tests in the shell (`head_install_tests`: `install_steambridge_installs_the_bridge_head`, `install_bridge_head_is_pure_at_boot`). The D-14 half that is still live stays enforced by `the_head_holds_no_update_gate` |
| T-vml-SC | Tampering | npm/pip/cargo installs | high | accept | This plan installs no package |
</threat_model>

<verification>
- Once, after both commits, run `CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -60`. Everything this plan touches must be green. Any red test that is not in this plan's files must also be red at `e0d8285b70`. Record each one in the SUMMARY by name as pre-existing. 97.3-13-SUMMARY already lists timing flakes in `two_sessions`, `session_reactions_rig` and the `session::effects` deadline test.
- `CARGO_TARGET_DIR=../GameLib-gate-target cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge -p gamelib-engine --all-targets 2>&1 | grep -E -- "--> .*(gamelib-steambridge/(src/(lib|drm/(mod|seam)|head/|clone/(mod|runner_settings)|overlay/(mod|seam|steps|prepare)|session/(mod|reactions)|bottle/guard)|tests/(golden_drm_launch|golden_launch_head|shutdown_head|shutdown_overlay|shutdown_reactions))|bottles/paths\.rs)" | head -20` must print nothing, meaning no clippy diagnostic names a touched file. The darwin clippy ratchet ceiling is 0 in every lint, per `meta/clippyRatchet.cjs`.
- `git log --oneline e0d8285b70..HEAD` shows exactly the two commits. `git status --short` shows only the SUMMARY and the pre-existing untracked `.planning/debug/922-nile-sideload-windows-tests.md`, which stays untouched.
</verification>

<success_criteria>
- `golden_drm_launch` passes on main. Its deletion is identical to the 97.3 branch's, and a trial merge with `phase/97.3-bridge-cutover-gate` adds no `src-tauri/` conflict.
- The D-14 "no update gate in the head" check survives under an honest name.
- No steambridge doc still claims the head, the DRM seam, the overlay, the reactions, the clone core or the runner registry are not built or not called live.
- `bottle/guard.rs` step (3) has no default-name clause, no guard or golden assertion changed, and `guard.rs` and `paths.rs` docs match the code.
- The SUMMARY records these notes:
  - The hypothesis was confirmed: D-13 was time-boxed, the gate has been red since 97.3-07 (`b8079bec91`), and `61121790a4` on the 97.3 branch already retired it.
  - The two shell tests `61121790a4` also fixes (`steambridge_bottle_stop_runs_the_stop_family_and_refuses_a_bad_payload`, `steambridge_dispatch_channels_are_the_ts_channels_and_name_crate_ops`) were not touched here. They stay red on main until the 97.3 branch merges.
  - The TypeScript-coexistence "until 97.3" comments listed in the objective are left for the 97.3 close-out.
  - The reachability proof for item 2: the name source and both callers.
</success_criteria>

<output>
Create `.planning/quick/261217-vml-retire-stale-drm-gate-and-drop-unreachab/261217-vml-SUMMARY.md` when done. Do not commit it: the orchestrator commits planning docs.
</output>
