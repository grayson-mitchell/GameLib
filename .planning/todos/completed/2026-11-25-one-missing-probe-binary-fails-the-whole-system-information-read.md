---
created: 2026-11-25T14:00:00.000Z
title: "One missing probe binary (free, sysctl, the Windows OS PowerShell query) fails the whole System Information read"
area: info
files:
  - src/backend/utils/systeminfo/memory/linux.ts (getMemoryInfo_linux lets a spawn failure of `free` escape)
  - src/backend/utils/systeminfo/memory/macos.ts (getPageSize lets a spawn failure of `sysctl` escape)
  - src/backend/utils/systeminfo/osInfo/windows.ts (osInfo_windows lets a spawn failure of `powershell` escape)
  - src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected/system-information-probes-spawn-through-the-runner-free-rejects-on-eno*/result.json
  - src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected/mac-sysctl-spawn-failure-rejects-the-whole-read/result.json
  - src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/expected/windows-os-info-powershell-missing-rejects-the-whole-read/result.json
severity: medium
platform: any
ready: code
---

## Problem

Recorded by the 88.1-05 system-information golden (D-20: kept as recorded, not fixed there).
The GPU probe catches every failure and yields no GPUs, but the memory probes (`free -b` on Linux, `sysctl` on macOS)
and the Windows OS query do not: a missing binary makes `getSystemInfo` reject with `spawn free ENOENT` (or the
equivalent), so the boot log line, the frontend's System Information and `isMacSonomaOrHigher` all lose their answer
because of one absent helper (a minimal container without procps has no `free`). A timeout or a non-zero exit is
tolerated (zero memory, default page size), so only a spawn failure is fatal.

## Solution

Not part of the port. After the Rust probes replay the three error goldens, decide the fallback (zero memory with a
warning, as a timeout already gives) in the Rust probe and the golden together, in one deliberate change recorded in
`deltas.json`.

## Resolution (2026-11-29)

Fixed in quick 261129-adp, in three fix commits.

**Where the code is now.** The TS files the todo names were removed with the port, so the TS side needed no change. The
probes are `gamelib-info`'s `sysinfo/memory.rs` (`free`, `sysctl`, `vm_stat`) and `sysinfo/os_info.rs` (the Windows
operating-system PowerShell query), assembled by `probe_parts` in `sysinfo/mod.rs`.

**The decision.** A probe that cannot start now reaches the fallback a timeout already reached, plus one fixed warning
line through `ctx.note` (the pattern `gpu.rs` uses). Each note is a fixed string that names only the program and never
carries the error text (prohibition 1).

- `free` (Linux): zero memory, with `Could not read memory: free missing or failed`.
- `sysctl` (macOS): the default 4096-byte page size and `vm_stat` still runs, with
  `Could not read the page size: sysctl missing or failed`.
- `vm_stat` (macOS): zero used memory, with `Could not read memory: vm_stat missing or failed`. The todo does not name
  it, but it is the same `?` in the same function with the same defect, and leaving it would have kept the todo's
  title true for a fourth binary.
- The Windows OS query: `Unknown Windows Version` with `os.release()` as the version, with
  `Could not read the Windows version: powershell missing or failed`.

`get_memory_info` and `get_os_info` no longer return a `Result`. `ProbeError::Spawn` stays, since `run_probe` still
returns it, but every caller falls back on it. The read now fails only for a host that lists no CPU, or for a cancelled
read. A timeout and a non-zero exit are unchanged, with no new line, so every other golden case replays unchanged.

**How it is verified.**

- The golden harness gained one delta kind, `spawn-failure-falls-back`. The three TS error goldens recorded a read that
  stopped at the failing probe, so each delta scripts only the probes the TS never reached (the harness asserts they
  were `null` in the recorded scenario), appends their spawns, and gives the read the Rust now answers. Each case's
  warning line goes through the existing `events.json` `replace` delta. No recorded golden file under `expected/` and no
  line of `cases.json` was edited.
- `a_vm_stat_that_cannot_start_falls_back_to_zero_used_memory_with_one_warning` covers the `vm_stat` fallback, which has
  no TS golden.
- Two shell tests in `info_dispatch.rs` were rewritten. A no-runner read now answers zero memory and no GPU on both
  calls, and the copy's failed-read branch is still tested, now through a context whose shutdown token is cancelled.

**The commits, by subject.** "fix(quick-261129-adp): a free that cannot start gives zero memory, not a failed
system-information read", "fix(quick-261129-adp): a sysctl or vm_stat that cannot start falls back instead of failing
the read" and "fix(quick-261129-adp): a Windows OS query that cannot start falls back instead of failing the read".

No live-app run was made.
