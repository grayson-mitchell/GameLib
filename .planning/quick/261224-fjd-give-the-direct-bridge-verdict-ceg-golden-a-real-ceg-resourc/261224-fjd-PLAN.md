---
phase: quick-261224-fjd
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/direct_bridge_verdict/direct_bridge_verdict--ceg-markers-steam-drm.json
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs
autonomous: true
requirements:
  - TODO-2026-12-13-bridge-verdict-ceg-fixture-is-appended-ascii-not-a-ceg-resource

must_haves:
  truths:
    - "The recorded ceg case's exe holds an RT_RCDATA resource named STEAM_SPLIT_GUID and no appended ASCII marker"
    - "The case's recorded steps (answer, probes, cache, logs, rust calls) are the ones recorded in 97-02, unchanged"
    - "The real Rust PE scan agrees with the recording for every case it runs over, and no named finding is left in the replay"
    - "The case says in its own recipe note that the input was rebuilt in Rust and the answer is the original recording"
  artifacts:
    - path: src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/direct_bridge_verdict/direct_bridge_verdict--ceg-markers-steam-drm.json
      provides: "the ceg case with a real CEG resource"
    - path: src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs
      provides: "the replay with no named finding, and the builder that pins the rebuilt exe"
  key_links:
    - from: src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs
      to: src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/direct_bridge_verdict/direct_bridge_verdict--ceg-markers-steam-drm.json
      via: "bridge_golden_root() / load_family()"
---

<objective>
Give the `ceg-markers-steam-drm` case of the `direct_bridge_verdict` golden family an exe that really is a CEG PE,
and drop the named finding that excused it.

Purpose: today the case's exe only has the marker as text after its content, so the correct Rust scanner calls it
clean and the replay carries an exception. With a real resource the case holds the scanner to the recorded answer.
Output: one amended fixture, one amended test file, one commit.

The todo's "re-record from the TypeScript" is no longer possible (`src/backend` was deleted in 99-13). Only the input
is rebuilt, in Rust; the recorded answer stays the original.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
Facts checked at plan time (base `2f9e4e7020`):

- The ceg exe is byte for byte the clean case's exe (`TRACER`, 33792 bytes) plus 16 ASCII bytes. The clean exe is all
  zeros from file offset 0x4400 to 0x4C00, where the existing resource patch writes.
- `the_real_pe_drm_probe_reads_a_real_ceg_resource` already patches that clean exe into a CEG PE which the real probe
  reads as `PeDrm::Ceg`. Its byte patches are the ones to reuse.
- No checksum or byte manifest covers the family: `MANIFEST.json` is only `{count, floor}` (31/31, unchanged here).
  Both loaders refuse unknown members on the case, `seed` and step objects, but `seed.config` is free-form, and no
  Rust reads `recipe`. So the note goes inside the binary's `recipe`; a member anywhere else fails the loaders.
- No `deltas.json`: in this repo that file lists cases whose replay differs from the recording, and here none does.
- Other readers of the file: `gamelib-steambridge/tests/gate_tags.rs` (shape and tag), and the meta suites
  `steamBridgeFixtureRedaction.test.ts` (home paths, SteamIDs) and `rustSourceRules.test.ts` (manifest present).
- No sibling family has this defect. `place` uses `trailingAscii` only for Steam interface names, which really are
  plain strings in an exe. The ceg cases in `place`, `launch_head` and `launch_flow` script the scan's answer and hold
  no marker bytes.

The fixture is 74 KB with one 67,000-character hex line. Never Read or print it whole; use `cut -c1-160`.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Rebuild the ceg exe with a real CEG resource and drop the finding</name>
  <files>src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs, src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/direct_bridge_verdict/direct_bridge_verdict--ceg-markers-steam-drm.json</files>
  <read_first>golden_direct_bridge_verdict.rs lines 1-70, 205-230, 620-635 and 790-1040. Not the fixture.</read_first>
  <behavior>
    - The three real-probe tests and the whole-verdict test accept no disagreement for any case they run over.
    - The recorded ceg exe equals the clean case's exe with the resource written in, and the real probe reads it as Ceg.
    - Before the fixture changes, the DRM probe test and the whole-verdict test each fail naming only the ceg case.
  </behavior>
  <action>
    Test file first:
    1. Remove the named-finding constant and its doc comment, and `assert_findings` with it: every caller would now
       pass an empty list. `disagreements` returns the lines alone (no case id), the whole-verdict test collects lines
       alone, and all four callers assert the list is empty, printing the joined lines. Keep every `checked` and
       `compared` floor as it is.
    2. Move the resource patch out of `the_real_pe_drm_probe_reads_a_real_ceg_resource` into a function that takes the
       clean exe's bytes and returns the CEG exe's, with its layout comments. Same bytes as today. Say in its doc that
       the tree holds what the scan reads (an RT_RCDATA entry named by the marker) and no language level or data.
    3. Keep that test's name. It now takes the exe of the recorded ceg case, checks it equals the builder's output over
       the clean case's exe, writes the case's world with `materialise`, and expects `Some(PeDrm::Ceg)`. Compare the
       two byte vectors with `assert!(a == b, ...)` and a short message, never `assert_eq!`, which would print both.
       Reword its doc: it pins how the rebuilt input was made.
    4. Bring the other comments in line: "save the named finding" on the whole-verdict test, and one sentence in the
       module doc saying the ceg case's exe was rebuilt in Rust (261224-fjd) and its answers are the recording's.

    Run the file's tests (9 pass at base) and confirm exactly three fail, all on the ceg case: the DRM probe test, the
    whole-verdict test and the builder-equality test.

    Then the fixture, rebuilt by the Rust builder itself:
    5. Add a throwaway test that reads the fixture as text, asserts the old hex string and the old recipe line each
       occur exactly once, and replaces only those: the hex with the builder's output over the clean exe (lowercase),
       and the `trailingAscii` line with two lines at the same indent, `cegResource` holding the marker name and
       `note`. Do not go through a JSON value, so every other byte stays. Run it once, then delete it.
    6. The note says, in plain words: the exe was rebuilt in Rust on 2026-12-24 (quick 261224-fjd); the recorded one
       had the marker appended as plain text, which is not a CEG resource; this one is the clean case's exe with an
       RT_RCDATA resource named by the marker; the steps are the original TypeScript recording, unchanged.

    Do not change `gamelib-scan`, any recorded step, `MANIFEST.json` or another case. If the real scan still disagrees
    after the rebuild, stop and report it; do not edit an answer.

    One commit for both files, so no commit is red:
    `test(261224-fjd): give the direct bridge verdict ceg case a real CEG resource`.
  </action>
  <verify>
    <automated>set -o pipefail; export CARGO_TARGET_DIR=/tmp/gamelib-261224-fjd-target; cd src-tauri && cargo test -j 6 -p gamelib-steamlaunch --test golden_direct_bridge_verdict 2>&1 | grep -E '^test result|FAILED|panicked|^error' </automated>
  </verify>
  <done>9 tests pass with no exception list, the fixture's exe is the builder's output, its note is honest, its steps are untouched, and the throwaway test is gone.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

None crossed: the change is a test and its synthetic fixture. No shipped code, no game binary, no install.

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-fjd-01 | Tampering | the recorded answer in the golden | medium | mitigate | The recording check below compares everything but the exe with the base commit |
| T-fjd-02 | Repudiation | a hand-edited input passing as a recording | low | mitigate | The note in the case, and the builder-equality test |
</threat_model>

<verification>
Build prep in the fresh worktree: `pnpm install --frozen-lockfile` (jest and the commit hook need it). No sidecar, vite
or shell build is needed. Use the private `CARGO_TARGET_DIR=/tmp/gamelib-261224-fjd-target` for every cargo call, `-j 6`
(sibling items build at the same time), and remove that folder at the end.

Run from the worktree root, after Task 1. Group A and group B can run at the same time; the cargo commands in A share a
build lock, so run them one after another.

A. Rust (use `set -o pipefail`):
- `cargo test -j 6 -p gamelib-steambridge --test gate_tags --test golden_loader 2>&1 | grep -E '^test result|FAILED|panicked|^error'` (in `src-tauri`): no failure.
- `cargo +1.99.1 clippy -j 6 -p gamelib-steamlaunch --test golden_direct_bridge_verdict 2>&1 | grep -E -A6 'golden_direct_bridge_verdict|^error' ; true`: no output, as at base (1.99.1 is CI's pin).

B. Quick checks:
- `(cd src-tauri && cargo fmt -p gamelib-steamlaunch -- --check | tail -20)`: no output.
- `npx jest --selectProjects Meta --runTestsByPath meta/__tests__/steamBridgeFixtureRedaction.test.ts meta/__tests__/rustSourceRules.test.ts 2>&1 | tail -8`: 2 suites pass (107 tests at base).
- Finding gone: `grep -c 'CEG_FIXTURE\|assert_findings\|trailingAscii' src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs` prints 0 `[HEAD=6 EXPECT==0]`.
- Recording unchanged (a guard, already true at base):
  `python3 -c "import json,subprocess as s; p='src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/direct_bridge_verdict/direct_bridge_verdict--ceg-markers-steam-drm.json'; a=json.loads(s.check_output(['git','show','2f9e4e7020:'+p])); b=json.load(open(p)); [d['seed']['config'].pop('binaries') for d in (a,b)]; assert a==b; print('recording unchanged')"`
- `git diff --stat 2f9e4e7020 -- src-tauri meta` names only the two files; the fixture shows 3 lines added, 2 removed.

`gamelib-scan` is not touched, so its suite is not run. Prettier does not apply: the fixture folder is
prettier-ignored and `.rs` has no prettier parser.

Do not touch `.planning/`, `STATE.md`, `ROADMAP.md` or `.github/`, and do not push. The orchestrator closes the todo.
</verification>

<success_criteria>
- The real Rust scan gives the recorded answer for every case it can run over (30 of 31; the scripted scan failure stays
  with the scripted replay, as today), with no exception list.
- The ceg case's recorded steps are identical to the base commit's.
- Only the two files in `files_modified` change.
</success_criteria>

<output>
The orchestrator owns `.planning/`: return the summary in the final message instead of writing it there, unless the
dispatch says otherwise.
</output>
