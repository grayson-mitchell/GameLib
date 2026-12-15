---
spike: 098
idea: cargo-test-first-exec-cost
name: macos-first-exec-assessment
type: standard
validates: "Given freshly linked cargo test binaries on macOS, when each is first executed, then the first-exec assessment (syspolicyd/XProtect) costs enough to explain multi-minute full `cargo test` runs"
verdict: PARTIAL
related: []
tags: [macos, cargo, syspolicyd, test-speed]
---

# Spike 098: macOS first-exec assessment cost

## What This Validates
Given freshly linked cargo test binaries, when each is first executed, then the OS first-run
assessment costs enough to explain the 25 min to 2 h full `cargo test -p gamelib-gog` runs that the
phase 92 executors blamed on `syspolicyd`.

## How to Run
`SPIKE_ROOT=<scratch dir> [PAD_MB=48] [N=8] ./run.sh <label>` builds a throwaway crate (outside the
repo, own CARGO_TARGET_DIR) with N integration-test binaries and times three runs of each.

## Results (loaded machine: load average 5 to 12, VS Code `rg` and a phase-95 cargo build running)
| binaries | size | first run | second run | third run |
|---|---|---|---|---|
| 8 tiny | ~0.5 MB | 0.25 s | 0.004 s | 0.004 s |
| 8 padded | 49 MB (matches golden_auth at 48 MB) | 0.52 to 0.61 s | 0.005 s | 0.005 s |

- The first-run penalty is real (about 100x the second run) and grows with size, but is about 0.55 s
  for a real-sized binary.
- 37 test binaries therefore cost about 20 s in total, not the 25 min to 2 h reported.
## Follow-up on the real crate (gamelib-gog, 45 test binaries, 396 GB target dir)
- Touch lib.rs then `cargo test --no-run`: 4 min 42 s wall, 40 s user, 523 s system CPU.
- `cargo test` with everything already built: 48 min 27 s wall, only 25 s of CPU in the process tree
  (so it is waiting, not working), 432 passed.
- Right after that run, re-running already-executed binaries directly took 70.4 s (golden_auth),
  51.0 s (stores) and 52.0 s (runner_stub) at ~0% CPU.
- About 30 minutes later the same binaries took 1.8 s, 0.1 s and 0.1 s. `syspolicyd` was at 209% CPU at
  that moment, with a Wine game (XComEW.exe) and the phase-95 session active.

## Conclusion
The per-binary first-exec cost (0.55 s) is small, but exec of a binary can stall for ~1 minute when
`syspolicyd` is saturated, and the same binary then runs in 0.1 s. So the slowness is contention on
the OS policy daemon, not a fixed cost per binary, and it is not caused by the tests. What drives
`syspolicyd` into saturation was NOT identified (candidates: a Wine/Steam game launching processes,
the phase-95 session's builds, this crate's 45 fresh binaries). The first verdict (INVALIDATED) was
drawn from an idle-daemon measurement and was wrong. The Developer Tools exemption is untested, and is
again worth trying because it takes exec out of that queue (VS Code is the ancestor app).
