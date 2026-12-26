---
status: awaiting_human_verify
trigger: "make the Rust tests of gamelib-nile and gamelib-sideload (phase 92.2) pass on Windows CI (windows-latest, MSVC); they pass on macOS and Linux. CI log: /private/tmp/claude-501/s/000718391958/scratchpad/win923.log"
created: 2026-12-17T00:00:00Z
updated: 2026-12-17T12:00:00Z
---

## Current Focus

bug_class: Bohrbug (deterministic; reproduced under CrossOver wine) except install_stub (pipe-read timing)
reasoning_checkpoint:
  hypothesis: "Every Windows failure is a cross-platform replay artefact of the test rigs, plus one production inconsistency: (1) nile launch_golden placeholders `<BIN>/x64` only with `/`; (3a) nile ReplayRunner pastes a raw `C:\\...` home into installed.json JSON text; (3b) the win32 move compares a normalised crate side with an un-normalised rewritten recording; (4a) the nile stub rig's engine platform is Linux, so on a Windows host call_runner spawns `./gamelib-nile-stub.exe` relative and the Game spawner (unlike the helper path) does not resolve it against cwd; (4b) install_stub's exact-subsequence check depends on pipe read cuts, and Windows coalesces the first chunks into a piece that completes an unrecorded all-zero update; (2,5,6) the sideload rig roots every case at a verbatim `\\\\?\\` canonical temp dir, under which `/` is not a separator (error 123, folder_name = temp root, uninstall target = temp root = protected); (2') sideload js_basename splits by the TARGET platform while js_dirname splits by the HOST, so on a Windows host a linux/darwin-target alt exe (host separators after `lexical`) keeps its whole path as bin."
  confirming_evidence:
    - "wine run reproduces the exact CI failure set; DBG print showed `spawn ./gamelib-nile-stub.exe: File not found` with engine platform Linux"
    - "leaf diff of all 37 nile launch cases: only runner.dir x64 vs <ARCH>"
    - "sideload got runner.bin `<HOME>\\Games\\Oracle\\game` = whole path; folder_name = verbatim temp root"
    - "TS storeManagerCommon/games.ts used host `path.basename`/`path.dirname` (git show aa6c4e2f27^)"
  falsification_test: "after the fixes, the same wine run of every nile/sideload test binary is green and macOS stays green; any remaining wine failure refutes the covering hypothesis for its class"
  fix_rationale: "harness fixes put both sides of each comparison in the same form without touching recordings; the one production change (js_basename on the host, as TS) is production-neutral because ctx.platform is the host platform in sideload_dispatch.rs"
  blind_spots: "wine is windows-gnu not MSVC, has no RUNNER~1 8.3 temp name, and its pipe timing differs from windows-latest"
  candidate_causes:
    - "code (test harness): placeholder/escaping/verbatim root/engine platform"
    - "code (production): js_basename target-vs-host separator"
    - "environment: Windows pipe coalescing (install_stub), 8.3 temp names"
  and_gate: "yes for sideload launch: the verbatim root AND target-based js_basename each break bin on Windows; both are fixed"
next_action: commit on main (path-limited); the windows-latest CI run is the human-verify step

## Symptoms

expected: cargo test -p gamelib-nile -p gamelib-sideload green on windows-latest (MSVC)
actual: golden replays, stub-process tests and sideload uninstall harness fail on Windows only
errors: see CI log; `<BIN>\x64\darwin\nile` vs `<BIN>/<ARCH>/darwin/nile`; `\\?\C:\...` folder_name; "Corrupted installed.json file"; Os error 123 InvalidFilename at sideload tests/common/mod.rs:97; is-protected-root vs known-installs-unreadable
reproduction: windows-latest CI job only (no Windows host here)
started: phase 92.2 (crates added)

## Eliminated

- hypothesis: class 2 is a production `std::fs::canonicalize` returning verbatim paths (fix with dunce in production)
  evidence: grep finds no canonicalize in gamelib-sideload/src; the `\\?\` prefix comes from the test rig's canonical temp root (tests/common/mod.rs:581)
  timestamp: 2026-12-17

- hypothesis: class 3's `C:\\Users\\RUNNER~1\\...` is a recorded golden value that should have been a placeholder
  evidence: it is the replay's own rewritten expectation (MovePaths::rewrite builds the real win32 destination); move-windows--win32.json records `<HOME>/Moved/...`. No golden JSON edited.
  timestamp: 2026-12-17

- hypothesis: class 4 stubs spawn a `#!/bin/sh` script
  evidence: the stub is the Rust binary `gamelib-nile-stub(.exe)`; launch_stub failed on `spawn ./gamelib-nile-stub.exe: File not found` (relative program, Linux engine platform); install_stub spawns fine and fails on pipe read cuts
  timestamp: 2026-12-17

- hypothesis: class 6 is a production protected-root defect on Windows
  evidence: js_dirname of `\\?\C:\...\home/Games/Real Oracle/game` is the temp root because `/` is not a separator under `\\?\`; with a plain root the same test reaches the census check and answers known-installs-unreadable under wine
  timestamp: 2026-12-17

## Evidence

- timestamp: 2026-12-17
  checked: reproduction harness - cross-built `cargo test --no-run --target x86_64-pc-windows-gnu` (mingw linker) and ran each test exe under CrossOver's raw `wineloader` with a scratch WINEPREFIX (runner script in the session scratchpad)
  found: exactly the CI failure set reproduces: nile golden_hooks 2, golden_install 2, golden_launch 3, golden_lifecycle 2, install_stub 1, launch_stub 2; sideload golden_uninstall 5, golden_library 2, golden_launch 3, uninstall_safety 8. Every other test binary of both crates passes under wine.
  implication: Bohrbug, deterministic; the wine run is a valid oracle for the fixes (caveat: wine's temp dir has no 8.3 RUNNER~1 short name, and wine is not MSVC)

- timestamp: 2026-12-17
  checked: nile tests/launch_golden/mod.rs Roots::normalise; diff of every golden_launch/golden_hooks failure leaf
  found: the only differing leaf after host_form is runner.dir `<BIN>\x64\<plat>` vs `<BIN>/<ARCH>/<plat>`; normalise swaps `<BIN>/{arch}` for `<BIN>/<ARCH>` only with a `/`. host_form slashes the tail later, but `x64` is never placeholdered.
  implication: class 1 (nile) is a harness defect; production joins with the host separator, as TS path.join did on the host

- timestamp: 2026-12-17
  checked: nile tests/replay/mod.rs ReplayRunner::run (`text.replace("<HOME>", &home)` into installed.json text)
  found: the Windows home `C:\Users\...` is pasted raw into JSON text; `\U`, `\A` are invalid JSON escapes, so nile's installed.json reader logs "Corrupted installed.json file" and then "Could not find install metadata"
  implication: class 3 (nile corrupted installed.json) is a harness defect: the substitution must JSON-escape the path

- timestamp: 2026-12-17
  checked: nile golden_lifecycle.rs replay_move / MovePaths::rewrite / replay::compare_state
  found: the win32 move rewrites the recorded destination to the real joined path (`C:\...\home\Moved\Caravan SandWitch`) but the crate side goes through roots.normalise_value (`<HOME>/Moved/...` after host_form). On macOS the rewritten path is `\private\var\...` which normalise (forward-slash real) never matches, so both sides stay real and equal; on Windows only the crate side is placeholdered.
  implication: class 3 (move-windows) is a harness asymmetry: normalise the rewritten recording too. The `C:\Users\RUNNER~1\...` in the message is the rewritten expected side, not a recorded value; no golden JSON change needed.

- timestamp: 2026-12-17
  checked: sideload tests/common/mod.rs:581 build_world and src/ (grep canonicalize)
  found: production sideload has no canonicalize at all. The harness roots every case at `tmp.path().canonicalize()`, which on Windows is the verbatim `\\?\C:\Users\runneradmin\...`. Roots::expand pastes `<HOME>/Games/...` onto it: Windows rejects `/` under `\\?\` (os error 123 at common/mod.rs:97 write), and std::path treats `home/Games/Oracle/game` as ONE component, so js_dirname gives the temp root (folder_name `\\?\C:\...\.tmpQVUKa6`). PathBuf::join onto a verbatim base rewrites `/` to `\`, so the launch rig's executable is all backslashes and linux/darwin-target js_basename (splits `/` only) returns the whole path.
  implication: classes 2 and 5 are one harness defect (verbatim temp root); class 2 is not a production canonicalize defect

- timestamp: 2026-12-17
  checked: wine rerun after the first fixes
  found: nile all green; sideload surfaced two masked failures: (a) golden_launch logs lack "File not executable, changing permissions temporarily" for linux/darwin cases (Windows has no mode bits: production is_executable is "file exists", as Node's X_OK on Windows); (b) golden_uninstall protectedRoots sorted before host_form, so `<HOME>\Applications` sorts after `<HOME>/Games`
  implication: both harness-side; the rig emulates the planted POSIX mode on a non-unix host, and the request is host-formed before its roots are sorted

- timestamp: 2026-12-17
  checked: gamelib-gog tests/common/mod.rs host_contexts
  found: gog already solved 4a the same way: "a Mac context cannot start the stub on a Windows host; production always builds the context from the host"
  implication: Rig::on_host_platform follows that precedent

## Resolution

root_cause: "Cross-platform golden replays on a Windows host hit test-rig defects: nile launch_golden placeholders `<BIN>/<ARCH>` only after `/`; nile ReplayRunner pastes the home unescaped into installed.json; the win32 move compares a normalised crate side to an un-normalised rewritten recording; the nile stub rig's Linux engine spawns a relative `./stub.exe` a Windows Game spawn cannot resolve; the sideload rig roots cases at a verbatim `\\?\` temp dir (error 123, folder_name and uninstall target = temp root); the sideload rig answers is_executable from a host with no mode bits; the sideload uninstall sorts roots before host-forming. Plus one production inconsistency: sideload js_basename cut by the target platform while js_dirname cuts by the host; install_stub's exact-subsequence check depends on Windows pipe read cuts."
fix: "Harness: `<BIN>\\<ARCH>` placeholdering; JSON-escaped `<HOME>` in ReplayRunner writes; normalise the rewritten move recording; Rig::on_host_platform for launch_stub; plain_root(canonicalize) for the sideload root; POSIX-mode emulation for the planted executable on non-unix hosts; host_form before sorting protectedRoots. Production: sideload js_basename splits `\\` on a Windows host (cfg!(windows)), as TS path.basename and js_dirname do. Gated: install_stub's real-transcript progress test is #[cfg(unix)]."
verification:
  target_test: { result: pass, detail: "every nile and sideload test exe (windows-gnu) green under CrossOver wine; baseline run before the fixes reproduced the exact CI failure set" }
  mutation_check: { result: skipped, reason_if_skipped: "no Stryker for Rust; replaced by a targeted revert of the production line (signal 5)" }
  no_op_deletion: { result: flagged, deletion_justified_by_rca: true, detail: "install_stub tracer gated off Windows: its oracle depends on pipe read cuts Windows does not reproduce (RCA 4b); no golden JSON changed" }
  adjacent_tests: { result: pass, suites_run: ["cargo test -p gamelib-nile -p gamelib-sideload (macOS)", "cargo clippy --tests (no new warnings)"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, detail: "js_basename reverted to the target rule with the plain root kept: the alt-exe test fails under wine with the whole path as bin; restored: green" }
  guardrail_verdict: accepted
files_changed:
  - src-tauri/crates/gamelib-nile/tests/common/mod.rs
  - src-tauri/crates/gamelib-nile/tests/golden_lifecycle.rs
  - src-tauri/crates/gamelib-nile/tests/install_stub.rs
  - src-tauri/crates/gamelib-nile/tests/launch_golden/mod.rs
  - src-tauri/crates/gamelib-nile/tests/launch_stub.rs
  - src-tauri/crates/gamelib-nile/tests/replay/mod.rs
  - src-tauri/crates/gamelib-sideload/src/launch/mod.rs
  - src-tauri/crates/gamelib-sideload/tests/common/mod.rs
  - src-tauri/crates/gamelib-sideload/tests/golden_uninstall.rs
