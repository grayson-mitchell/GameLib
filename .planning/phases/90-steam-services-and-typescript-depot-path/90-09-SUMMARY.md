---
phase: 90-steam-services-and-typescript-depot-path
plan: 09
subsystem: steam
tags: [rust, steam, client-setup, guided-install, golden-replay, spawn-port]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-02 the gamelib-steamsvc crate, SpawnPort, Emitter and the scripted golden loader; 90-06 golden/client_setup (23 cases) recorded from clientSetup.ts
provides:
  - ClientSetup (is_steam_client_installed, ensure_steam_client_ready, start_guided_client_install) replayed against all 23 golden/client_setup cases
  - EnsureReply / GuidedReply with the wire shape of the TS replies (error absent unless there is one)
  - ClientPlatform (injectable), STEAM_INSTALL_PATHS, install_paths, STEAM_DOWNLOAD_URL, STEAM_MAC_INSTALLER_URL, STEAM_SETUP_EXE_URL
affects: [90-14, 90-15, 90-16]

status: complete
commits: 2
plan_head_before: ea1298dd4e9bcac3a222480a9f1fd2d15fb0336e
plan_head_after: 40330e0c3b0c22a547ab0f36942bcbfaf3a06ff1
actuals:
  tokens: 9300
  tasks: 2
  commits: 2

tech-stack:
  added: []
  patterns:
    - "The install probe is an injectable existence closure: a replay answers the fixed darwin and linux install paths from the case and records each probe, so the host's own Steam never decides a golden, while every other path is a real seeded file under a temp HOME"
    - "The download progress closure borrows the setup and an AtomicU64 for the last byte count and is handed to SpawnPort::download as a &dyn Fn, so no task, timer or handle is created in the crate"

key-files:
  created:
    - .planning/todos/pending/2026-12-02-steam-guided-install-launches-a-truncated-installer-left-by-a-failed-download.md
    - .planning/todos/pending/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md
    - .planning/todos/pending/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs

key-decisions:
  - "ensure_steam_client_ready is synchronous (the TS had no real await in it); only start_guided_client_install is async"
  - "The TS `Error: ` prefix in `Failed to download the Steam installer: Error: <message>` is kept byte for byte: the renderer has always shown it and the golden pins it"
  - "A non-numeric appId is logged Debug-formatted so a hostile id cannot forge a second log line; the reply text is the TS one"
  - "The spawnAsync options the oracle recorded ({windowsHide: true} on win32) have no counterpart on SpawnPort::spawn_helper; they are not compared and the shell implementation (90-14) must hide the window"
  - "The three D-18 candidates 90-06 listed for client_setup are copied as recorded and filed as todos"

patterns-established:
  - "Percent from the port's (received, total): rounded and clamped to 0..=100, 0 when there is no total or it is zero (the TS answered 0 for a non-finite percentage)"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "ensure_steam_client_ready answers ready, needs-install and needs-launch for darwin, linux and win32 with the steamClientSetupRequired payloads, the blank win32 path as not installed, and a non-numeric appId as needs-install with the TS error, no emit and no probe"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs (golden client_setup: compared 23 floor 23)"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/src/client_setup.rs#a_non_numeric_app_id_never_reaches_a_probe_or_an_emit"
        status: pass
    human_judgment: false
  - id: D2
    description: "start_guided_client_install links out on linux, downloads then opens the dmg on darwin and downloads then runs PowerShell Start-Process -Verb RunAs on win32, with the progress frames, the already-downloaded skip and every failure; every launch goes through SpawnPort"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs (the 12 guided cases, argv, URLs and progress frames compared)"
        status: pass
    human_judgment: false
  - id: D3
    description: "T-90-25: an http:// URL is refused before any download call or progress frame; the PowerShell literal doubles all five quote characters; the argv has no -Wait, -ArgumentList or silent flag"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/src/client_setup.rs#an_http_url_is_refused_before_any_download_call_or_progress_frame"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/src/client_setup.rs#a_powershell_literal_doubles_all_five_quote_characters"
        status: pass
    human_judgment: false
---

# Phase 90 Plan 09: Steam client setup Summary

**The guided Steam-client setup (`clientSetup.ts`) is Rust in `gamelib-steamsvc`: readiness, the per-OS installer download with `steamSetupDownloadProgress`, and a launch that only goes through `SpawnPort`, replayed on all three platforms against 23 golden cases.**

## Performance

- **Duration:** about 14 minutes
- **Started:** 2026-12-02T05:16:33Z
- **Completed:** 2026-12-02T05:30:03Z
- **Tasks:** 2
- **Files modified:** 2 (plus 3 todos)

## Accomplishments

- Task 1 (tracer): `ClientSetup` with an injectable platform, home, Steam-path setting and existence probe; `is_steam_client_installed` and `ensure_steam_client_ready` replay the 11 readiness cases (ready / needs-install / needs-launch for each OS, the blank win32 path, five hostile appIds) on every host.
- Task 2: `start_guided_client_install` (linux link-out, darwin dmg + `open`, win32 `powershell` argv byte for byte), the download with running / error / done frames, the https-only refusal and a private `to_powershell_literal` with its own tests. All 23 cases replay: `golden client_setup: compared 23 floor 23`.
- The replay was shown to be able to fail: changing `RunAs` to `RunAz` in the argv turned the guided cases red.
- `client_setup.rs` contains no `process::Command`.

## Task Commits

1. **Task 1: readiness tracer** - `cf36a22dd`
2. **Task 2: guided install** - `40330e0c3`

## Deviations from Plan

None - plan executed as written. Task 1's commit holds a trimmed `client_setup.rs` (readiness only, `#![allow(dead_code)]`) and a test that replays only the readiness cases, so each task commit is green on its own; Task 2 restores the full module and the full replay.

## Verification

- `cargo test -p gamelib-steamsvc`: all binaries pass (26 lib tests, 23 client_setup cases).
- `cargo clippy -p gamelib-steamsvc --all-targets -- -D warnings` and `cargo fmt -p gamelib-steamsvc --check`: clean.
- `python3 .planning/todos/todo-frontmatter-gate.py`: OK for 78 pending todos.

## D-18 candidates (filed as todos)

| Case | What looks wrong | Severity | Todo |
| ---- | ---------------- | -------- | ---- |
| `client_setup--guided-*-already-downloaded` | any file at the payload path is launched, so a truncated payload from a failed download is opened next time | medium | `2026-12-02-steam-guided-install-launches-a-truncated-installer-left-by-a-failed-download.md` |
| `client_setup--non-numeric-appid` | an invalid appId answers `status: needs-install`, so a caller that reads `status` alone would open the install flow | minor | `2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md` |
| `client_setup--guided-download-fails` | the error frame has the bytes so far but `percent: 0` after running frames with a real percent | minor | `2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md` |

One further recorded quirk, not filed: with a blank `defaultSteamPath` on darwin or linux the `libraryfolders.vdf` probe resolves relative to the working directory (`Path::new("").join(...)`), as `join('', ...)` did in the TS. Only the win32 install probe guards a blank path.

## Notes for the shell (90-14)

- `SpawnPort::spawn_helper` must run the win32 launch with the console window hidden (the TS passed `{windowsHide: true}`); the port has no options, so the golden does not compare them.
- `SpawnPort::download` should write to a temporary name and rename on success (see the truncated-installer todo); the crate only checks for the final path.
- The crate logs through the `log` facade (`gamelib_steamsvc` target); the appId and nothing else identifying is in a line.
- The `golden_trigger` and `golden_*` test binaries stalled for tens of seconds on first launch twice during a full `cargo test` run right after a rebuild, and completed on their own (90-08 recorded the same kind of stall for another binary); not caused by this plan's code, which a plain re-run did not reproduce.

## Known Stubs

None.

## Threat Flags

None. No new network endpoint, auth path or file access beyond the `redist` directory under the support path that the TS already used. Threat register: T-90-25 (https-only refusal before any request, non-silent `Start-Process -Verb RunAs`, argv pinned by the golden), T-90-26 (numeric guard before any probe, emit or path; the appId never reaches an argv), T-90-27 (every launch is `SpawnPort::spawn_helper`; no `process::Command` in the module) are mitigated by the tests above; T-90-SC: no package was installed.

## Next Phase Readiness

90-14 implements `SpawnPort` over `gamelib-proc` (`SpawnClass::Helper`) and supplies the `defaultSteamPath` closure; 90-15 exposes `steamClientSetupRecheck` and the guided-install channel over `ClientSetup`; 90-16's install shim reaches `ensure_steam_client_ready` through its `to_wire()` shape.

## Self-Check: PASSED

- Created files exist: `client_setup.rs`, `golden_client_setup.rs`, and the three todos.
- Commits exist on HEAD: `cf36a22dd`, `40330e0c3`.
- Measured: `git rev-list --count ea1298dd4..HEAD` was 2 at SUMMARY time, matching `commits: 2`.
