---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 36
subsystem: gog-validation
tags: [gog, ci, three-os, windows, gap-closure, push]
status: partial

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-32..92-35: the shutdown_comet_stub race fix, the gap-closure code, the local proof and the review dispositions"
provides:
  - "the gap head pushed fast-forward to phase-92-gog-rust (cd56ae59d6), scan hits 0 on every range"
  - "the first three-OS CI run that reached gamelib-gog on Windows, and the Windows-only test fixes it forced"
  - "92-VALIDATION.md `## Pre-push scan (92 gap closure)` and `## CI proof (92 end)`; 92-HANDOFF.md `## CI proof`"
affects: [92.1]

requirements-completed: []

actuals:
  tokens: 6000   # chars/4 over the added lines of the 92-36 commits (code about 2.8k, workflow and docs about 3k); an estimate, the diff against the plan base also holds other sessions' commits
  tasks: 2
  # MEASURED: the 92-36 commits are the five named below (git log --format=%s 91c28327b9..HEAD, subject "(92-36)"); the range also holds other sessions' commits.
  commits: 5
plan_head_before: 91c28327b9
plan_head_after: cd56ae59d6

key-files:
  modified:
    - .github/workflows/rust-test.yml
    - src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs
    - src-tauri/crates/gamelib-gog/tests/common/mod.rs
    - src-tauri/crates/gamelib-gog/tests/golden_install.rs
    - src-tauri/crates/gamelib-gog/tests/golden_presence_playtime.rs
    - src-tauri/crates/gamelib-gog/tests/golden_saves.rs
    - src-tauri/crates/gamelib-gog/tests/install_golden/mod.rs
    - src-tauri/crates/gamelib-gog/tests/launch_stub.rs
    - src-tauri/crates/gamelib-gog/tests/shutdown_comet_stub.rs
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-VALIDATION.md
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-HANDOFF.md

key-decisions:
  - "A job killed by its timeout uploads no log, so the Windows leg was blind for two runs: rust-test.yml got a 90-minute job limit and a 60-minute limit on the multi-crate step (CI infrastructure, Rule 3)"
  - "The game's stub case reaches a Windows game through the process env, because GOGGame.launch skips setupEnvVars on Windows (TS parity, kept): the tests changed, production did not"
  - "The unix-permission `unreadable` uninstall case is not replayed on a Windows host; it is counted there and compared on macOS and Linux"
  - "Stopped at the four-round cap with one 92 red standing on Windows rather than a fifth push"

commits:
  - "74222acacc docs(92-36): pre-push scan of the gap range reads hits 0"
  - "762b7bc14f ci(92-36): rust-test keeps the Windows multi-crate log when the leg runs long"
  - "276bb24296 fix(92-36): the gog goldens normalise a Windows runner folder and link; launch_stub ends a launch that never answers"
  - "fe3b40745c fix(92-36): the unreadable-folder uninstall case is a unix permission; the stub says why a game never started"
  - "cd56ae59d6 fix(92-36): the launch tests hand a Windows game its stub case through the process env"
---

# Phase 92 Plan 36: push and three-OS CI proof Summary

The gap head is pushed (`cd56ae59d6`, scan hits 0 on every range) and both workflows ran on it: ubuntu and macOS run all of gamelib-gog and gamelib-gog-cli green, test.yml is green, and Windows is green except one case, so SC1's three-OS proof is not met and the plan stopped at its four-round cap with "human required".

## Result by leg (final run)

rust-test https://github.com/grayson-mitchell/GameLib/actions/runs/49408884035, test https://github.com/grayson-mitchell/GameLib/actions/runs/49408940196, both on `cd56ae59d6`.

| leg | gamelib-gog / gog-cli | other reds | class |
|---|---|---|---|
| ubuntu | 43 + 2 binaries and `Doc-tests gamelib_gog`, all passed | shell-crate `steamlaunch_dispatch_delete_route_...` | carve-out |
| macOS | same, all passed | shell-crate carve-out; clippy ratchet 2 warnings (`import.rs:47`, `http_requests.rs:164`) | carve-out; 92.1-owned |
| Windows | same binaries; all passed except `golden_saves` (`path--darwin--symlink`, 2 tests) | shell-crate carve-out; Paradox `launcher_settings_declare_the_paradox_launcher` carve-out; clippy ratchet (those two plus `clear_cache.rs` warnings, dead_code 7 against 5) | 92 red stands; carve-outs; 92.1-owned |
| test.yml (ubuntu) | green | none | fixed |

## What the four rounds found

Run 49345055487 (first on the gap head): ubuntu and macOS gamelib-gog green (the first ubuntu gog result); the Windows multi-crate step hit the 45-minute job limit, as the earlier run 49218031543 had, and a killed job keeps no log. Round 1 widened the limits so a hung leg fails with its log; that log showed three Windows-only causes, all in 92's tests:

1. The install, saves and presence goldens normalised `<BIN>/<arch>` but a Windows runner folder is `<BIN>\<arch>`: fixed by normalising both (round 2).
2. The `unreadable` uninstall case needs a unix `chmod`; not replayed on Windows (round 3).
3. Five launch tests hung or failed because a Windows launch applies no game-settings env, so the game stub got no case and exited 70. The stub now writes its failure reason beside its binary (round 3 named it); the tests give the game's variables through the process env on Windows and the stub takes `GAMELIB_GOG_STUB_COMET_*` when run as comet (round 4).

`launch_stub` (7) and `shutdown_comet_stub` (1) pass on Windows at the final head.

## The red that stands

`golden_saves` `path--darwin--symlink` on Windows. The seeded link exists and `canonicalize` resolves it to the real folder, yet the production answer is the unresolved link path with an empty log. Not explained: the replay runs a Mac flavour on a Windows host, which is not a production configuration. The next step is a fifth round with a print of `native_path`'s `absolute`, `exists()` and the flavour, or a decision to carve the case out on a Windows host. The replay stops at its first differing case, so cases after it in file order were not compared on Windows.

## Round 5: prediction (written before the run)

The operator authorised one capped fifth round (one push, one dispatch pair). Reading alone, before it ran:

**Prediction: a rig artifact of the Mac flavour on a Windows host, not a production difference.** The golden world builds its root with `std::fs::canonicalize(tempdir)`, which on Windows is a verbatim `\\?\C:\...` path, and `user_home` is that root plus `home`. A darwin case expands `$HOME/Library/Application Support/Linked Saves` and joins with `/` (`windows_paths` false, `path_join`), giving `\\?\C:\...\home/Library/Application Support/Linked Saves`. Windows reads `/` as an ordinary character in a verbatim path, so `Path::new(..).exists()` in `native_path` is false, no realpath branch runs, no realpath-failed line is logged (the empty log), and the answer is the unresolved path. The rig's own check in round 2 built the link with a backslash path (`home.join(at)` of a root that was already verbatim, joined by `Path`), so it saw the link; the op's posix-joined string is what fails. Production never mixes the two: a Windows host runs the Windows flavour (`win32_normalize` turns `/` into `\`), and `user_home` is not a verbatim path.

**Fix pushed with the diagnostic:** `build_world` takes the root without the verbatim prefix on a Windows host for a case that seeds a link, so the case is compared on Windows rather than carved out. The failure message of a differing result on Windows now carries `link-facts`: the flavour, whether the home is verbatim, `exists()` of the path as the op forms it and as backslashed, `canonicalize` and `is_symlink`. If the case is still red, those facts explain it. No fixture, floor, ignore attribute or assertion changed; the replay stops at its first differing case, so any later Windows diff the stop hid will be recorded, not chased.

## Deviations from Plan

**1. [Rule 3 - Blocking] `.github/workflows/rust-test.yml` job and step limits.** Found during round 1: the Windows leg could not report. Fix: `timeout-minutes` 45 to 90 and 60 on the multi-crate step (`762b7bc14f`). The file is not in the plan's `files_modified`. 92.1-18 pinned the same limits in its workflow test (`48f07f540d`).

**2. [Rule 1 - Bug] Test rig defects found by the first Windows run** (the three causes above), each fixed in 92's own test files with a local run of the touched binaries on macOS. No production code changed.

**3. Scope of the push.** Each push is a fast-forward, so it carried the 92.1-18 commits and one `docs(92.2)` commit that landed on main meanwhile (92: 16, 92.1: 4, other: 1 of the 21 commits since `d3cd1fecfb`); every range was scanned, hits 0.

## Handed on

- 92.1-18 / 92.1: the macOS and Windows clippy-ratchet reds (92.1-05, 92.1-16, 92.1-02 files); a user's game environment options do not reach a native Windows GOG game (TS parity, recorded in the HANDOFF).
- Operator: the one Windows red above.

## Known Stubs

None.

## Threat Flags

None. No new network endpoint, auth path or schema change; the stub's failure file is written beside the test binary and holds variable names, never values.

## Self-Check: PASSED

Files named under key-files exist; commits `74222acacc`, `762b7bc14f`, `276bb24296`, `fe3b40745c`, `cd56ae59d6` are ancestors of HEAD and of `origin/phase-92-gog-rust`. The plan's Task 2 verify (final run free of gamelib-gog panics) would not pass: that is the standing red, recorded rather than hidden.
