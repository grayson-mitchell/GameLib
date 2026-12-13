---
phase: 92-gog-amazon-and-sideloaded-runners
verified: 2026-12-13T05:30:00Z
status: gaps_found
score: 5/6 must-haves verified
covered_files:
  - .github/workflows/rust-test.yml
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-01-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-01-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-02-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-02-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-03-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-03-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-04-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-04-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-05-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-05-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-06-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-06-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-07-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-07-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-08-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-08-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-09-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-09-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-10-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-10-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-11-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-11-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-12-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-12-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-13-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-13-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-14-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-14-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-15-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-15-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-16-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-16-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-17-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-17-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-18-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-18-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-19-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-19-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-20-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-20-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-21-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-21-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-22-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-22-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-23-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-23-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-24-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-24-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-25-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-25-SUMMARY.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-26-PLAN.md
  - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-26-SUMMARY.md
  - src-tauri/crates/gamelib-gog-cli/Cargo.toml
  - src-tauri/crates/gamelib-gog/Cargo.toml
  - src-tauri/crates/gamelib-gog/src/lib.rs
  - src-tauri/crates/gamelib-gog/src/runner.rs
  - src/backend/__tests__/discordPresenceAbsent.test.ts
covered_digest: "v4:sha256:d3150b6761c475c5b255e7f1420e18590df1a92cf448eef78a5dd07f7eb0dd83"
behavior_unverified: 0
overrides_applied: 0
gaps:
  - truth: "Rust GOG argv builders, parsers, sign-in, library, install-family, setup/elevation, saves, launch, presence and playtime pass goldens recorded from the TS, on the three-OS CI matrix (ROADMAP SC1)"
    status: failed
    reason: "The only CI run of the 92 head (b0f6d4c663; every later commit is docs-only) is red on both workflows, and the red is 92's own tests. rust-test.yml: windows-latest fails about 45 gamelib-gog tests across the golden_auth, golden_hooks, golden_install, golden_launch, golden_library*, golden_presence_playtime, golden_runner and golden_saves binaries plus the runner.rs and keep_saves.rs unit tests; ubuntu-latest fails shutdown_comet_stub (at_exit_the_launch_settles_in_the_bound_comet_is_gone_and_the_game_is_not, 'the launch was ended by the token': left answered, right shutdown); macOS fails only the non-92 Tauri-shell tests. test.yml: jest fails on library.oracle.test.ts (golden/library init--darwin--manifest-restore-gen2: the recorded zlib body bytes differ on the CI Linux zlib). 92-VALIDATION.md and 92-HANDOFF.md record no CI result (the HANDOFF still reads 'Not run yet'), and 92-25's own gate for verify-work was 'full suite green on the three-OS CI matrix'."
    artifacts:
      - path: "src-tauri/crates/gamelib-gog/src/runner.rs"
        issue: "Unit tests build expected bundled-binary paths with POSIX separators but the code joins with the host Path::join; on Windows the result is '/pub\\bin\\arm64\\darwin\\gogdl' vs '/pub/bin/arm64/darwin/gogdl' (5 tests, runner.rs 567-665)"
      - path: "src-tauri/crates/gamelib-gog/tests/golden_auth.rs"
        issue: "Replaying darwin-recorded cases on a Windows host yields mixed-separator paths in recorded commandParts ('.../GameLib\\gog_store\\auth.json' vs '.../GameLib/gog_store/auth.json'); the same class fails the other golden_* replays on Windows"
      - path: "src-tauri/crates/gamelib-gog/tests/shutdown_comet_stub.rs"
        issue: "line 297: on ubuntu-latest the launch settles 'answered' where the test requires 'shutdown'; passed on the macOS local run, so it is either a Linux difference or a timing race"
      - path: "src/backend/storeManagers/gog/__tests__/oracle/library.oracle.test.ts"
        issue: "golden/library init--darwin--manifest-restore-gen2 compares compressed bytes that are zlib-implementation-specific; red on CI Linux"
    missing:
      - "Make the gamelib-gog replays and unit tests host-independent (compare in the recorded POSIX form, or build expected paths with the same host join) so windows-latest passes, keeping every MANIFEST floor"
      - "Diagnose the ubuntu shutdown_comet_stub failure: fix the Linux behaviour or the race"
      - "Record the gzip/zlib body in the library golden in a form that does not depend on the zlib build (compare decoded content, or store the recorded bytes and do not re-deflate)"
      - "Push, run rust-test.yml and test.yml on macOS, Windows and Linux, and record the run URLs under '## CI proof (92 end)' in 92-VALIDATION.md and in 92-HANDOFF.md (still 'Not run yet'). The 92.1-18 plan owns a three-OS-green push for the 92.1 head but does not name these 92 reds, so this is not deferred"
deferred:
  - truth: "Live proof: sign-in, library, install, update, repair, move, uninstall, launch and cloud-save round trip against a real GOG account on a signed build"
    addressed_in: "Phase 92.2"
    evidence: "92-CONTEXT.md D-02/D-20: 92.2-HUMAN-UAT.md is the one operator gate; 92 closes on goldens and CI with no signed build. 92.2-HUMAN-UAT.md items 1-5 and 8 hold the GOG steps"
  - truth: "The GOG TypeScript, save_sync and GOG-only registrations are deleted; shell wiring of the Rust ops, composite hooks arm and native router"
    addressed_in: "Phase 92.1"
    evidence: "D-19/D-20: 92 deletes nothing (36 tracked files under src/backend/storeManagers/gog, save_sync.ts present, 0 deletions since the base); the three '92.1' rows of 92-VALIDATION.md are deferred by design"
  - truth: "Real Windows and Linux gogdl output and the live Windows UAC elevation check"
    addressed_in: "Phase 99"
    evidence: "D-15 and the reviewed-todos list in 92-CONTEXT.md"
---

# Phase 92: GOG runner (Rust side) Verification Report

**Phase Goal:** The GOG runner exists in Rust over the bundled gogdl and comet binaries, proven by goldens and three-OS CI, while the GOG TypeScript stays deployed.
**Verified:** 2026-12-13
**Status:** gaps_found
**Re-verification:** No, initial verification

Scope: 92's own goal and must-haves (D-02, D-19, D-20). Live-account items belong to 92.2, the TS deletion and shell wiring to 92.1.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: Rust GOG builders, parsers, sign-in, library, install family, setup/elevation, saves, launch, presence and playtime pass goldens recorded from the TS on the three-OS CI matrix | FAILED | macOS: the golden binaries exist and are the validated green set (1010 cargo tests, per 92-VALIDATION). Three-OS CI: run 49049417490 (rust-test.yml) and 49049419964 (test.yml) on head `b0f6d4c663` both failed; Windows fails about 45 gamelib-gog tests, Linux fails one comet shutdown test, jest fails one library oracle case. See gaps |
| 2 | SC2: Discord rich presence is absent by recorded decision; a gate test fails if a Discord client or toggle returns | VERIFIED | `src/backend/__tests__/discordPresenceAbsent.test.ts` has five arms, each with a planted-violation self-test, floors and a stale-allow check; I ran it: passes (with gogFixtureRedaction and rustTestWorkflow, 71 tests green) |
| 3 | SC3: `92.2-HUMAN-UAT.md` is written before any 92 code | VERIFIED | `92.2-HUMAN-UAT.md` added in `e0b38cebfd` (2026-12-11 23:55 +1300, 8 `### N.` items); the first code commit is `5f0bb238a6` (92-02, 2026-12-12 05:51) and the first crate commit `7e67bdb5f9` (06:15) |
| 4 | The Rust GOG runner exists and is substantive over the bundled gogdl and comet (D-17 shape) | VERIFIED | `gamelib-gog` has about 21.9k lines of src across auth, library (single-flight refresh, overlay, D-09 reconcile), game (install, update, repair, import, move, uninstall), saves, launch (comet as Helper, REDmod), presence, playtime, boot, elevation, setup, redist, parse; `gamelib-gog-cli` and the stub gogdl bin exist. No `todo!`/`unimplemented!`/TBD/FIXME/XXX in either crate's src. Goldens: ten MANIFEST files at count == floor (auth 49, elevation 11, hooks 29, install 72, launch 56, library 93, parsers 105, presence_playtime 65, runner 33, saves 61); deltas.json present in nine families (D-09, D-10 and the D-13 fixes recorded as named deltas) |
| 5 | The GOG TypeScript stays deployed and STO-02 stays Pending (D-19, D-20) | VERIFIED | 36 tracked files under `src/backend/storeManagers/gog`, `save_sync.ts` present, 0 deletions since base `f5f0a6a79c`; REQUIREMENTS-v0.11.md row `STO-02 | Phase 92 | Pending` |
| 6 | Fixtures leak no capture-machine identifier; the crate is in the three-OS CI entry | VERIFIED | `gogFixtureRedaction.test.ts` and `rustTestWorkflow.test.ts` pass on my run; rust-test.yml line 143 carries `-p gamelib-gog -p gamelib-gog-cli` and the matrix is windows/macos/ubuntu |

**Score:** 5/6 truths verified (0 behavior-unverified)

### Deferred Items

| # | Item | Addressed In | Evidence |
|---|------|--------------|----------|
| 1 | Live GOG account proof (sign-in, library, install family, launch, cloud saves) | Phase 92.2 | D-02, D-20; 92.2-HUMAN-UAT.md items 1-5 and 8 |
| 2 | TS deletion, shell hooks arm, native router, port-complete gate | Phase 92.1 | D-19, D-20; the three 92.1 rows in 92-VALIDATION.md |
| 3 | Real Windows/Linux gogdl output, live UAC check | Phase 99 | D-15 |

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `src-tauri/crates/gamelib-gog/` | Rust GOG runner crate | VERIFIED (macOS) | Substantive, golden-covered; Windows and Linux CI red (gap) |
| `src-tauri/crates/gamelib-gog-cli/` | CLI over the crate | VERIFIED | Exists with tests, in the CI crate list |
| `src-tauri/crates/gamelib-gog/tests/fixtures/golden/*` | Ten golden families recorded from the TS | VERIFIED | counts == floors |
| `src/backend/testUtils/gogOracle/` and `storeManagers/gog/__tests__/oracle/*` | TS oracle that records the goldens | PARTIAL | Exists; `library.oracle.test.ts` is red on CI Linux (zlib bytes) |
| `src/backend/__tests__/discordPresenceAbsent.test.ts` | SC2 gate | VERIFIED | Passes |
| `.planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md` | Gate written first | VERIFIED | Eight items, written before code |
| `.github/workflows/rust-test.yml` | gog crates in the matrix step | VERIFIED | Present; the step it runs is red on two OSes |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| gamelib-gog runner | gamelib-launch `call_runner` | `run_gogdl` | WIRED | runner goldens replayed through it (macOS) |
| gamelib-gog launch | gamelib-proc Game/Helper, shutdown Registrant | comet Helper, `gog-comet` registrant | WIRED (macOS) | `shutdown_comet_stub` fails on ubuntu CI |
| gamelib-gog | the Tauri shell and renderer | native router, composite hooks | NOT WIRED by design | owned by 92.1 (D-19, D-20); not a 92 gap |

### Data-Flow Trace (Level 4)

Not applicable to 92: no renderer-visible output is produced until 92.1 wires the shell.

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| SC2 gate, fixture leak gate, CI workflow literal | `npx jest --runTestsByPath src/backend/__tests__/discordPresenceAbsent.test.ts src/backend/__tests__/gogFixtureRedaction.test.ts meta/__tests__/rustTestWorkflow.test.ts` | 3 suites, 71 tests passed | PASS |
| Three-OS CI for the 92 head | `gh run view 49049417490` and `49049419964` | both conclusion failure; failing tests listed in gaps | FAIL |
| Golden replays on macOS | `cargo test -p gamelib-gog --test golden_hooks --test golden_parsers --test golden_runner --test golden_auth` | started in the background; no result returned before this report was written. Not relied on; the macOS evidence is 92-VALIDATION.md's recorded run | SKIP |

### Probe Execution

No probe scripts are declared by the 92 plans. Step 7c: not applicable.

### Requirements Coverage

| Requirement | Source Plans | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| STO-02 | 92-01 through 92-26 (every PLAN frontmatter lists `[STO-02]`) | GOG sign-in, library, install/update/repair/move/uninstall, launch and cloud saves work as before | PARTIAL for 92's slice | The Rust side is built and macOS-golden-green; three-OS CI is red (gap). By D-20 the row stays `Pending` until the 92.2 gate, which is correct. No orphaned requirement: REQUIREMENTS-v0.11.md maps only STO-02 to 92 (STO-03 is 92.2) |

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `src-tauri/crates/gamelib-gog/` (crate directory) | n/a | 31 empty stray directories whose names are a backslash-form copy of a temp path ending in `moved\Hero_of_the_Kingdom_TLT3.app`, left in the crate root by a test run (empty, so untracked and not in `git status`) | Warning | A test (the move cases in `golden_install.rs`, around line 2250) creates relative directories under the crate's working directory on macOS because a Windows-form path is treated as one relative name. Same root class as the Windows path-form reds; clean them and fix the test |
| 92-REVIEW.md | n/a | 7 warnings, 5 info, 0 critical (advisory) | Info | Not re-adjudicated here |

No TBD/FIXME/XXX markers in the crates' src.

### Human Verification Required

None owed by 92. The live GOG steps are 92.2's (deferred above).

### Gaps Summary

92 built what its goal names, and the macOS evidence is credible. The Rust GOG runner is a large, substantive crate with ten golden families at their floors, the SC2 gate and the SC3 ordering are met, and the TS stays deployed. The goal is not met on its own terms, because the goal says "proven by goldens and three-OS CI". The only CI run of the 92 head is red on both workflows, and every failure is in 92's own tests:

- **Windows (about 45 gamelib-gog tests):** the replay and unit tests assume POSIX path joins, so darwin-recorded goldens compare unequal on a Windows host. Production behaviour on real Windows is not proven wrong by this; the tests do not yet replay Windows hosts, which is exactly what D-15 asks the CI matrix to do.
- **Ubuntu (1 test):** `shutdown_comet_stub` settles `answered` where the contract says `shutdown`. This touches the comet-dies-with-the-game contract, so it should be diagnosed rather than skipped.
- **jest (1 case):** the library oracle's compressed-body golden is not stable across zlib builds.

The phase documents do not mention the red (92-HANDOFF.md still reads "Not run yet" and 92-VALIDATION.md says the head was pushed), so 92.1 does not know it inherits them. 92.1-18 owns a green three-OS push for the 92.1 head, which would catch these only by accident; it is not a named deferral, so this stays a 92 gap.

All three gaps are test-side or small, and one closure plan (fix, push, run both workflows on all three OSes, record URLs in 92-VALIDATION.md and 92-HANDOFF.md) closes them.

---

_Verified: 2026-12-13_
_Verifier: Claude (gsd-verifier)_
