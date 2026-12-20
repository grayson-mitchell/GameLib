---
status: awaiting_human_verify
trigger: "G-92.2-CI-2: run 50469773343 (17ae78efd9), gamelib-gog golden_launch fails 8/27 on windows-latest; gamelib-nile install_stub fails on ubuntu-latest"
created: 2026-12-20
updated: 2026-12-20
---

## Current Focus

hypothesis: both confirmed; both are test defects
test: done (code, CI log, Python replica of the nile parser)
expecting: n/a
next_action: the operator pushes main; read the Rust test run on all three legs
bug_class: gog = Bohrbug (every Windows run); nile = timing-dependent (pipe coalescing)

## Symptoms

expected: the 92.2 crates pass on Linux, macOS and Windows
actual: gog golden_launch 19 passed / 8 failed on windows-latest; nile install_stub 3 passed / 1 failed on ubuntu-latest
errors: |
  gog: "the launch was to fail: ()", "the setup was to fail", left [] / right ["... launching without it"],
       log "SETUP: no manifest for Oracle Quest unable to continue setup"
  nile: 167 updates, 166 recorded; extra {bytes 0.00MB, eta 00:00:00, percent 0, diskSpeed 0, downSpeed 0}
reproduction: CI "Rust test", cargo test ... --no-fail-fast
started: first CI run containing the 92.2-24/30 hook tests; nile since the unconditional frame compare (4ddc061b21)

## Eliminated

- hypothesis: GOG retry/mark logic (PendingMark, FailedSetups) behaves wrongly on Windows
  evidence: the failing tests never reach it with an error; setup returned Ok at the manifest existence check
- hypothesis: nile progress code emits a frame the TypeScript parser would not
  evidence: the parser is a documented parity port; a replica reproduces all 166 recorded updates and emits the zero frame only for a merged read

## Evidence

- checked: ci.log, windows gog golden_launch
  found: a_mark_that_cannot_be_taken_back logs "no manifest" although run_hook had just created a directory at manifests_dir.join(app)
  implication: the product-side existence check missed a path that was there
- checked: tests/launch_golden/mod.rs:1303; gamelib-launch runner/call_runner.rs:247; gamelib-gog setup.rs:1117-1118
  found: test root is tmp.path().canonicalize() (verbatim \\?\ on Windows); tests pass windows_paths=false, so join_path joins the manifest name with '/'
  implication: '/' is not a separator under \\?\, so exists() is false and setup answers Ok (mechanism inferred from Windows path rules; not run on Windows)
- checked: gamelib-gog library/reads.rs:98-101, launch/mod.rs:374-376, game/mod.rs:251
  found: on Windows is_native is true, so the launch never reaches prefix_updated_hook; production setup passes windows_paths=true
  implication: no Windows user sees a difference
- checked: replica of parse/progress.rs over golden/install/install-real--darwin delivered chunks
  found: recorded cut = 166 identical updates; merging chunks 2+3 = 167 with the exact CI zero frame, and the next update also differs (bytes 13.30MB, recorded 0.00MB); 127 of 297 single adjacent merges break the ordered-subset assertion, 3 change the last update
  implication: the assertion at install_stub.rs:251-261 is not a property of the parser; the stub's 2 ms pacing (cap 5 ms) cannot stop a loaded runner merging reads
- checked: a201f166eb
  found: the same zero frame was seen on a Windows host and the test was gated cfg(unix); the sideload rig got a verbatim-prefix strip that the gog rig did not
  implication: both failures have a precedent in the repo

## Resolution

root_cause: |
  gog (test only): the gog launch test rig's canonicalised temp root is a verbatim \\?\ path on Windows, and the darwin-platform
  hooks tests join onto it with '/', so the manifest is never found and no setup error arises.
  nile (test only): install_stub requires a real child's frames to be an ordered subset of one recorded pipe cut; a merged read
  legitimately yields frames outside it (parity with the TypeScript parser).
fix: |
  applied by plan 92.2-37, test-only.
  2c48fa0387 (gog): the launch golden rig root goes through plain_root (tests/launch_golden/mod.rs).
  b94db740bb (nile): install_stub checks only what pipe merges keep, with the merge test and the drain probe; its unix
  gate is gone (tests/install_stub.rs).
verification: |
  macOS (2026-12-20, CARGO_TARGET_DIR=../GameLib-gate-target-922):
  cargo test -p gamelib-gog --test golden_launch: 27 passed; --test golden_hooks: 8 passed.
  cargo test -p gamelib-nile --test install_stub: 5 passed; --test golden_install: 4 passed.
  Linux and Windows: owed. The human-gated three-OS CI run named in the 92.2-37 SUMMARY proves them, with the four things
  to read there.
files_changed:
  - src-tauri/crates/gamelib-gog/tests/launch_golden/mod.rs
  - src-tauri/crates/gamelib-nile/tests/install_stub.rs
