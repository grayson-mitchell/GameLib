---
phase: quick-261218-mkn
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/src/downloads_dispatch.rs
  - .planning/phases/93-download-manager/93-UAT.md
autonomous: true
requirements: [G-93-2]

estimate:
  tokens: 30000
  raw_tokens: 30000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "On macOS, pinned clippy 1.99.1 over gamelib-downloads and gamelib-shell (all targets) prints no warning and no error, and the darwin clippy ratchet over `--workspace --all-targets` prints PASS (darwin, toolchain 1.99.1)"
    - "Each of the four G-93-2 sites uses a form that is stable at the 1.77.2 MSRV and behaves exactly as before: the actor's runner test (None matches every runner, Some matches only that runner), and the three shell tests' slice, error and strong-count reads"
    - "gamelib-downloads tests pass 113/0 and the shell's downloads_ tests pass 170/0, the same counts as at HEAD d4f57807a0"
    - "The four touched Rust files are rustfmt-clean"
    - "No clippy baseline is edited: meta/clippyRatchet.cjs is byte-identical to HEAD"
    - "G-93-2 in 93-UAT.md reads status: resolved and has a resolution: line saying what was verified on macOS and what was not verified on Windows; G-93-1 and STATE.md are untouched"
  artifacts:
    - path: "src-tauri/src/downloads_dispatch.rs"
      provides: "enqueue_hands_the_element_to_the_actor test passing a borrowed one-element slice, rustfmt-wrapped"
      contains: "std::slice::from_ref(&element)"
    - path: ".planning/phases/93-download-manager/93-UAT.md"
      provides: "G-93-2 closed with a resolution line"
      contains: "gap_id: G-93-2"
  key_links:
    - from: "meta/clippyRatchet.cjs"
      to: ".github/workflows/rust-test.yml"
      via: "CLIPPY_TOOLCHAIN '1.99.1' equals the `cargo +1.99.1 clippy --workspace --all-targets` CI step; the local check must use the same pinned toolchain"
      pattern: "1\\.99\\.1"
    - from: ".planning/phases/93-download-manager/93-UAT.md"
      to: "src-tauri/src/downloads_dispatch.rs"
      via: "G-93-2's resolution names the commits that cleared the four sites (5578e7789e) and the rustfmt fix (Task 1)"
      pattern: "5578e7789e"
---

<objective>
Close gap G-93-2: the Windows clippy ratchet in CI run 50041248806 (job 154310969531) flagged four
new warnings in phase-93 files. Prove they are gone with the same pinned toolchain the ratchet
uses, finish the one leftover defect, and record the resolution in the UAT.

Purpose: phase 93 must add no warnings to the per-platform clippy ratchet.

**What planning found at HEAD d4f57807a0 (measured, not assumed):**

- **All four sites were already fixed in `5578e7789e`** ("fix(97.3): build the shell without
  cfg(test)... Also clear four clippy warnings inherited from main"), on main, two commits before
  HEAD:
  - `src-tauri/crates/gamelib-downloads/src/actor.rs` `remove_from_queue` (~line 487-490),
    `incompatible_msrv`: the Option combinator stabilised in 1.82 was replaced by
    `runner.is_none() || runner.is_some_and(|runner| element::runner(e) == Some(runner))`.
    `Option::is_some_and` has been stable since 1.70, within the 1.77.2 MSRV. Behaviour is identical:
    None matches every element, Some(r) matches only elements whose runner is r. Covered by
    `crates/gamelib-downloads/tests/regressions.rs`
    (`a_cancel_names_the_runner_as_well_as_the_app`, the two `..._same_app_name` tests).
  - `src-tauri/src/downloads_dispatch.rs` test `enqueue_hands_the_element_to_the_actor` (~line 889),
    `cloned_ref_to_slice_refs`: now `std::slice::from_ref(&element)`.
  - `src-tauri/src/downloads_handoff.rs` stall-timeout test (~line 872), `err_expect`: now
    `ended.expect_err("the window ran out")`.
  - `src-tauri/src/downloads_launch_gate.rs` joiner test (~line 879-881), `redundant_closure`: now
    `locked(&joins.by_app).get(APP).map_or(0, Arc::strong_count)`.
  The three shell sites are test-only (`mod tests`). The one production site is the actor's.
- **One leftover defect:** `5578e7789e` left the `from_ref` line in `downloads_dispatch.rs` (line 889)
  longer than rustfmt's 100 columns. `rustfmt --check` fails on that file, with one hunk at :886.
  The other three files are clean. (`cargo fmt --all --check` also reports drift in
  `src-tauri/src/ipc_contract.rs`. That file is out of scope and must not be touched.)
- **The darwin ratchet passes at HEAD:** `cargo +1.99.1 clippy --workspace --all-targets` gives
  `PASS (darwin, toolchain 1.99.1)` with 0 warnings. gamelib-downloads tests: 113 passed, 0 failed.
  Shell `downloads_` tests: 170 passed, 0 failed.
- **Why only Windows flagged them:** none of the four sites, and no phase-93 file (`src-tauri/src/downloads_*.rs`,
  `src-tauri/crates/gamelib-downloads/src/*.rs`), has any `cfg(windows|unix|target_os|target_family)`
  gate. The macOS leg of run 50041248806 never got a hosted runner, so Windows was the only leg
  whose clippy step ran.

**The ratchet and its baselines:**

- The gate is `meta/clippyRatchet.cjs`, run by the CI step "cargo clippy ratchet (shrink-only,
  per-platform baseline)" in `.github/workflows/rust-test.yml` (`cargo +1.99.1 clippy --workspace
  --all-targets --message-format=json`, then `node ../meta/clippyRatchet.cjs <json> --list`).
- The ceilings live inline in `CLIPPY_CEILINGS`, keyed by `process.platform`. Each ceiling is an
  equality ceiling and can only shrink. Current values: `darwin: {}` (measured 0 at 91.1-24) and
  `win32: { dead_code: 5 }`. There is no `linux` map because Linux has no clippy leg.
- None of the four lints is in any map: the Windows run failed each one as "no ceiling". The fix
  therefore needs no baseline edit. Adding them would raise a ceiling, which is forbidden. darwin is
  already empty and cannot shrink. win32 can only be measured natively on Windows (the file's own
  rule), so it cannot be regenerated here. **Do not edit `meta/clippyRatchet.cjs`.**
- **What can be verified here:** the darwin ratchet and per-package clippy on the pinned 1.99.1
  toolchain. The four sites compile identically on macOS and Windows (no OS cfg), and these four
  lints do not depend on the target. A clean darwin run is therefore direct evidence that the four
  are gone from the code Windows lints.
- **What cannot be verified here:** the win32 ratchet verdict itself. That needs the windows-latest
  CI leg or the operator's Windows box. That leg stays red anyway on 9 warnings outside phase 93:
  `bool_comparison` (signin_dispatch.rs), `cloned_ref_to_slice_refs` (nile_dispatch.rs),
  `redundant_closure` x2 (sideload_dispatch.rs, signin_dispatch.rs) and `type_complexity` x5
  (signin_dispatch.rs x3, steambridge_dispatch.rs, gamelib-nile parse/progress.rs). Those are out of
  scope. Do not touch them, and do not touch the untracked
  `.planning/debug/922-nile-sideload-windows-tests.md`, which belongs to another session.

Output: one rustfmt commit to `src-tauri/src/downloads_dispatch.rs`, and G-93-2 marked resolved in
`.planning/phases/93-download-manager/93-UAT.md`.

Tracer-first does not apply. This is a single-gap quick task. The code path is already fixed on
main, and what remains is one format hunk, a verification pass and a planning-doc edit. Neither
task opens a new path to wire end to end.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/phases/93-download-manager/93-UAT.md (read only the `## Gaps` section, lines ~72-93)
@meta/clippyRatchet.cjs (read only the header comment and `CLIPPY_CEILINGS`, lines 1-80)

Shared checkout: another session works in this same checkout.
- Stage only this plan's files, each by explicit path (`git add <path>`).
- Never use `git add -A`, `git add .`, `git commit -a`, or `gsd-tools commit` without `--files`.
  That tool sweeps every dirty `.planning/` file into the commit.
- Never push. Do NOT touch `.planning/STATE.md`.
- End each commit message with the two attribution lines from the session's system reminder.
</context>

<tasks>

<task type="auto">
  <name>Task 1: Confirm the four G-93-2 sites at HEAD, rustfmt the dispatch test line, and prove clippy-clean on the pinned toolchain</name>
  <files>src-tauri/src/downloads_dispatch.rs (and, only if a confirmation gate below fails, src-tauri/crates/gamelib-downloads/src/actor.rs, src-tauri/src/downloads_handoff.rs, src-tauri/src/downloads_launch_gate.rs)</files>
  <action>
1. Run the six confirmation greps in the verify block first. They pass at HEAD by design, because
   `5578e7789e` already landed the fixes; here they guard against regression. If one fails because
   the code changed after planning, re-apply that fix exactly as the objective describes, and keep
   the behaviour identical:
   - actor.rs: express "runner absent, or runner equal" as the is-none check OR-ed with the
     some-and check, which is stable since 1.70. Do not use the 1.82-only none-or combinator. Do not
     use map_or(true, ...), which clippy would steer back to the 1.82 form once the MSRV is raised.
   - dispatch test: borrow the element into a one-element slice with std::slice::from_ref instead
     of cloning it into an array.
   - handoff test: take the error with Result::expect_err, not the err-then-expect chain.
   - launch-gate test: pass Arc::strong_count to map_or as a path, not wrapped in a closure.
   If every gate passes, those three files are not touched.
2. From `src-tauri/`, run `rustfmt +1.99.1 --edition 2021 src/downloads_dispatch.rs`. No rustfmt
   config exists, so the defaults apply (max_width 100). The file declares no out-of-line `mod x;`,
   so rustfmt touches only this file. The expected diff is the single
   `assert_eq!(enqueue_in(slot, std::slice::from_ref(&element)).unwrap(), Value::Null);` line
   becoming a four-line `assert_eq!(` call: 4 insertions, 1 deletion. If the diff is anything
   else, stop and report it. Do not run `cargo fmt --all`: it would also rewrite the out-of-scope
   `src/ipc_contract.rs`.
3. Run the clippy, ratchet, test and rustfmt gates in the verify block, each with output filtered
   as written. Use `+1.99.1` explicitly. It is the ratchet's `CLIPPY_TOOLCHAIN` and the CI pin, and
   it is also this machine's stable today, but naming it keeps the check honest after a toolchain
   bump. Pass `-p gamelib-shell --all-targets`, not bare `--bin gamelib-shell`. The three shell
   sites live in `mod tests`, which the bin target alone does not compile under clippy.
4. Do not edit `meta/clippyRatchet.cjs` (see the objective: darwin is already `{}`, and win32 cannot
   be regenerated off Windows).
5. Commit only `src-tauri/src/downloads_dispatch.rs`, plus any of the three other files that step 1
   actually had to touch, each by explicit path. Message:
   `style(quick-261218-mkn): rustfmt the slice::from_ref line in the downloads dispatch test (G-93-2)`.
   Note the commit SHA for Task 2. If rustfmt produced no diff (someone formatted it meanwhile),
   make no commit and use HEAD's SHA.
6. Run `graphify update .` from the repo root, as CLAUDE.md asks after a code change. Do not stage
   anything under `graphify-out/`.

Prettier: not applicable. `npx prettier --file-info src-tauri/src/downloads_dispatch.rs` reports
`"inferredParser": null`, because prettier has no Rust parser. A `--check` would match nothing, so
it is omitted on purpose and rustfmt is the formatter gate here.
  </action>
  <verify>
    <automated>cd src-tauri && rustfmt +1.99.1 --check --edition 2021 src/downloads_dispatch.rs src/downloads_handoff.rs src/downloads_launch_gate.rs crates/gamelib-downloads/src/actor.rs >/dev/null 2>&1; echo $?   # [HEAD=1 EXPECT==0 @d4f57807a0] (HEAD fails on one hunk at downloads_dispatch.rs:886)</automated>
    <automated>git show --numstat --format= TASK1_SHA -- src-tauri/src/downloads_dispatch.rs   # post-commit only; substitute the Task 1 commit SHA, never HEAD~1 (another session may commit in between); expect exactly: 4, 1, src-tauri/src/downloads_dispatch.rs</automated>
    <automated>cd src-tauri && CARGO_TARGET_DIR=../../GameLib-gate-target cargo +1.99.1 clippy -p gamelib-downloads -p gamelib-shell --all-targets > ../../GameLib-gate-target/261218-mkn-clippy-p.log 2>&1; tail -2 ../../GameLib-gate-target/261218-mkn-clippy-p.log; grep -cE '^(warning|error)' ../../GameLib-gate-target/261218-mkn-clippy-p.log || true   # [HEAD=0 EXPECT==0 @d4f57807a0 GUARD MUTATION: git revert 5578e7789e (re-adds the four warnings)] (tail must show Finished)</automated>
    <automated>cd src-tauri && CARGO_TARGET_DIR=../../GameLib-gate-target cargo +1.99.1 clippy --workspace --all-targets --message-format=json > ../../GameLib-gate-target/261218-mkn-clippy.json 2>/dev/null; node ../meta/clippyRatchet.cjs ../../GameLib-gate-target/261218-mkn-clippy.json --list 2>&1 | tail -20 | grep -c '^PASS (darwin, toolchain 1.99.1)$' || true   # [HEAD=1 EXPECT==1 @d4f57807a0 GUARD MUTATION: git revert 5578e7789e (ratchet FAILs: new warnings with no ceiling)] (on 0, re-run the node command without the grep to read the FAIL lines)</automated>
    <automated>cd src-tauri && set -o pipefail && CARGO_TARGET_DIR=../../GameLib-gate-target cargo +1.99.1 test -p gamelib-downloads 2>&1 | grep -E '^test result:|FAILED|panicked|^error' | tail -15   # at d4f57807a0: seven "test result: ok" lines totalling 113 passed, 0 failed; expect the same</automated>
    <automated>cd src-tauri && set -o pipefail && CARGO_TARGET_DIR=../../GameLib-gate-target cargo +1.99.1 test --bin gamelib-shell downloads_ 2>&1 | grep -E '^test result:|FAILED|panicked|^error' | tail -15   # at d4f57807a0: "ok. 170 passed; 0 failed"; expect the same</automated>
    <automated>cat src-tauri/crates/gamelib-downloads/src/*.rs src-tauri/crates/gamelib-downloads/tests/*.rs src-tauri/src/downloads_*.rs | grep -v '^\s*//' | grep -c 'is_none_or' || true   # [HEAD=0 EXPECT==0 @d4f57807a0 GUARD MUTATION: git revert 5578e7789e]</automated>
    <automated>cat src-tauri/crates/gamelib-downloads/src/*.rs src-tauri/crates/gamelib-downloads/tests/*.rs src-tauri/src/downloads_*.rs | grep -v '^\s*//' | grep -c '\.err()\.expect(' || true   # [HEAD=0 EXPECT==0 @d4f57807a0 GUARD MUTATION: git revert 5578e7789e]</automated>
    <automated>grep -v '^\s*//' src-tauri/crates/gamelib-downloads/src/actor.rs | grep -c 'runner.is_some_and(|runner| element::runner(e) == Some(runner))'   # [HEAD=1 EXPECT==1 @d4f57807a0 GUARD MUTATION: git revert 5578e7789e]</automated>
    <automated>grep -v '^\s*//' src-tauri/src/downloads_dispatch.rs | grep -c 'std::slice::from_ref(&element)'   # [HEAD=1 EXPECT==1 @d4f57807a0 GUARD MUTATION: git revert 5578e7789e]</automated>
    <automated>grep -v '^\s*//' src-tauri/src/downloads_handoff.rs | grep -c 'expect_err("the window ran out")'   # [HEAD=1 EXPECT==1 @d4f57807a0 GUARD MUTATION: git revert 5578e7789e]</automated>
    <automated>grep -v '^\s*//' src-tauri/src/downloads_launch_gate.rs | grep -c 'map_or(0, Arc::strong_count)'   # [HEAD=1 EXPECT==1 @d4f57807a0 GUARD MUTATION: git revert 5578e7789e]</automated>
    <automated>out=$(git diff --name-only d4f57807a0 -- meta/clippyRatchet.cjs) && { printf '%s\n' "$out" | grep -c . || true; }   # no output at all means git itself failed; [HEAD=0 EXPECT==0 @d4f57807a0 GUARD MUTATION: any edit to meta/clippyRatchet.cjs, committed or not]</automated>
  </verify>
  <done>
- rustfmt --check passes on all four files.
- The only Rust diff is the 4+/1- wrap in downloads_dispatch.rs, unless a confirmation gate forced
  a re-fix.
- Pinned clippy 1.99.1 over gamelib-downloads and gamelib-shell (all targets) prints no warning or
  error lines.
- The darwin ratchet prints PASS (darwin, toolchain 1.99.1).
- gamelib-downloads tests: 113 passed, 0 failed. Shell downloads_ tests: 170 passed, 0 failed.
- meta/clippyRatchet.cjs is unchanged.
- The commit contains only the named Rust file(s).
  </done>
</task>

<task type="auto">
  <name>Task 2: Mark G-93-2 resolved in the phase-93 UAT</name>
  <files>.planning/phases/93-download-manager/93-UAT.md</files>
  <action>
Edit only the `- gap_id: G-93-2` entry in `## Gaps`. Use the same shape as G-93-1 directly above it.

1. Change `  status: failed` to `  status: resolved`.
2. Insert one new line, `  resolution: "..."`, directly after `  evidence:` and before
   `  artifacts: []`. That is where G-93-1 carries its resolution: two-space indent, one
   double-quoted line. The text should say, in plain sentences, at about G-93-1's length or a
   little more:
   - Fixed in 5578e7789e. The actor's runner test now uses is_none() OR-ed with is_some_and
     (stable 1.70, within the 1.77.2 MSRV). The three shell tests use slice::from_ref, expect_err
     and map_or(0, Arc::strong_count).
   - The from_ref line was rustfmt-wrapped in <Task 1 SHA>.
   - No site is cfg-gated, so macOS lints the same code. At <Task 1 SHA>, cargo +1.99.1 clippy
     --workspace --all-targets gave a darwin ratchet PASS with 0 warnings. Downloads tests 113/0,
     shell downloads_ tests 170/0.
   - Windows was not re-run here. Its ratchet leg stays red on 9 warnings outside phase 93
     (signin, sideload, steambridge and nile dispatch, gamelib-nile progress.rs). No ratchet
     baseline was edited.
   Use the real SHA from Task 1 (HEAD's SHA if Task 1 made no commit). Do not put a double quote
   inside the value.
3. Leave everything else as it is: the gap's `truth`, `reason`, `severity`, `test` and `evidence`
   lines, every other gap, every `### N.` test item (test 7's result stays as written), the
   Summary counts and the file's frontmatter. Do NOT touch `.planning/STATE.md`.
4. Commit only this file, by explicit path:
   `git add .planning/phases/93-download-manager/93-UAT.md`. Message:
   `docs(93): resolve G-93-2: the four phase-93 clippy sites are clean on the pinned toolchain`.

Prettier: not applicable. `npx prettier --file-info .planning/phases/93-download-manager/93-UAT.md`
reports `{ "ignored": true, "inferredParser": null }` (`.planning` is prettier-ignored), so a
`--check` would be a vacuous green and is left out on purpose. Match the surrounding YAML by hand.
  </action>
  <verify>
    <automated>awk '/^- gap_id: G-93-2$/{f=1;next} /^- gap_id:/{f=0} f' .planning/phases/93-download-manager/93-UAT.md | grep -c '^  status: resolved$' || true   # [HEAD=0 EXPECT==1 @d4f57807a0] (HEAD reads "  status: failed")</automated>
    <automated>awk '/^- gap_id: G-93-2$/{f=1;next} /^- gap_id:/{f=0} f' .planning/phases/93-download-manager/93-UAT.md | grep -c '^  resolution: "' || true   # [HEAD=0 EXPECT==1 @d4f57807a0]</automated>
    <automated>awk '/^- gap_id: G-93-2$/{f=1;next} /^- gap_id:/{f=0} f' .planning/phases/93-download-manager/93-UAT.md | grep '^  resolution: ' | grep -c '5578e7789e' || true   # [HEAD=0 EXPECT==1 @d4f57807a0]</automated>
    <automated>awk '/^- gap_id: G-93-1$/{f=1;next} /^- gap_id:/{f=0} f' .planning/phases/93-download-manager/93-UAT.md | grep -c '^  status: resolved$'   # [HEAD=1 EXPECT==1 @d4f57807a0 GUARD MUTATION: editing G-93-1's status line instead of G-93-2's]</automated>
    <automated>git show --numstat --format= TASK2_SHA   # post-commit only; substitute the Task 2 commit SHA, never HEAD~1; expect exactly one line: 2, 1, .planning/phases/93-download-manager/93-UAT.md (so no STATE.md and no other file)</automated>
  </verify>
  <done>
- G-93-2 reads status: resolved.
- It has exactly one resolution: line, in G-93-1's position and shape, naming 5578e7789e and the
  Task 1 SHA. That line says what was verified on macOS (pinned-toolchain darwin ratchet PASS, tests)
  and what was not verified (the win32 ratchet, which stays red on 9 warnings outside phase 93).
- G-93-1, all test items, the frontmatter and STATE.md are unchanged.
- The commit contains only 93-UAT.md (2 insertions, 1 deletion).
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| none new | The changes are one rustfmt line wrap in a test, plus a planning-doc edit. No input, IPC, network or process boundary is added or changed. |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-mkn-01 | Tampering | git index in a checkout shared with another session | medium | mitigate | Stage only by explicit path (`git add src-tauri/src/downloads_dispatch.rs`, `git add .planning/phases/93-download-manager/93-UAT.md`). Never use `-A`, `.`, `commit -a`, or `gsd-tools commit` without `--files`. The other session's untracked `.planning/debug/922-nile-sideload-windows-tests.md` must not enter a commit. No push. |
| T-mkn-02 | Repudiation | meta/clippyRatchet.cjs ceilings | medium | mitigate | No baseline edit. The RATCHET-UNTOUCHED gate in Task 1 proves the file is unchanged since d4f57807a0. The win32 map is never edited off Windows, and the UAT resolution states plainly that the Windows verdict was not re-measured. |
| T-mkn-03 | Tampering | actor.rs remove_from_queue (production queue removal) | low | mitigate | If Task 1 has to re-apply the fix, it must keep None-matches-all and Some-matches-only-that-runner. regressions.rs's runner-scoped removal tests, inside the 113/0 run, gate it. |
</threat_model>

<verification>
- `cd src-tauri && CARGO_TARGET_DIR=../../GameLib-gate-target cargo +1.99.1 clippy --workspace --all-targets --message-format=json > ../../GameLib-gate-target/261218-mkn-clippy.json 2>/dev/null && node ../meta/clippyRatchet.cjs ../../GameLib-gate-target/261218-mkn-clippy.json --list | tail -20`
  prints `PASS (darwin, toolchain 1.99.1)`.
- rustfmt --check passes on the four files. gamelib-downloads tests: 113/0. Shell downloads_ tests:
  170/0.
- `git log --stat -2` shows exactly the two planned commits, each touching only its named file.
- Not verifiable on this machine: the win32 ratchet verdict, which needs the windows-latest CI leg
  or the operator's Windows box, and Linux, which has no clippy leg or ceiling map.
</verification>

<success_criteria>
- The four G-93-2 sites carry MSRV-1.77.2-safe forms with unchanged behaviour, and pinned clippy
  1.99.1 on macOS reports nothing for them or anything else in the workspace.
- downloads_dispatch.rs is rustfmt-clean.
- No clippy baseline is edited.
- G-93-2 is marked resolved with a resolution line that is honest about what macOS proved and what
  Windows has not re-measured.
</success_criteria>

<output>
Create `.planning/quick/261218-mkn-g-93-2-fix-four-windows-clippy-warnings-/261218-mkn-SUMMARY.md` when done
</output>
