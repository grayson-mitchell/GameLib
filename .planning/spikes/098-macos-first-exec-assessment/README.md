---
spike: 098
idea: cargo-test-first-exec-cost
name: macos-first-exec-assessment
type: standard
validates: "Given freshly linked cargo test binaries on macOS, when each is first executed, then the first-exec assessment (syspolicyd/XProtect) costs enough to explain multi-minute full `cargo test` runs"
verdict: INVALIDATED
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
- Conclusion: the OS assessment is NOT the main cost of the slow runs. The Developer Tools
  exemption (`spctl developer-mode enable-terminal`, add VS Code, the ancestor of the Claude process)
  could save at most about 20 s per full run, so it was not tried.

## Not measured
Compile and link time of the 37 real debug test binaries, and cargo lock waits against another
session in the same checkout. Those are the remaining suspects, along with machine load.
