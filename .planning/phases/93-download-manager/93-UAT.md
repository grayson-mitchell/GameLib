---
status: testing
phase: 93-download-manager
source: [93-VERIFICATION.md]
started: 2026-12-17T07:49:25Z
updated: 2026-12-17T07:49:25Z
---

## Current Test

number: 1
name: Quit mid-download and relaunch
expected: |
  the download resumes with its files kept; record the displayed percent and the bytes downloaded separately (the GOG percent baseline is in memory only, so it may open near 0%)
awaiting: user response

## Tests

### 1. Quit mid-download and relaunch
expected: the download resumes with its files kept; record the displayed percent and the bytes downloaded separately (the GOG percent baseline is in memory only, so it may open near 0%)
result: [pending]

### 2. A paused download stays paused across a restart
expected: pause a download, quit, relaunch; it is still paused and does not start on its own
result: [pending]

### 3. Retry after a stall
expected: SIGSTOP gogdl, wait 8 minutes for the stall trip, retry the same game; the retry starts (WR-02 leaves open that it may be refused as already running)
result: [pending]

### 4. Queue and history survive a signed-build upgrade
expected: the finished list and the queued items are intact after upgrading a signed build
result: [pending]

### 5. Basic flows and bridge updates
expected: install and pause/resume work; a bridge 'Update now' runs the queued update; a bridge auto-update that finishes during play does not close the game
result: [pending]

### 6. Cancel dialog deletes only the cancelled install
expected: 'Delete Files' removes only the cancelled install; a cancelled update offers no 'Delete Files'
result: [pending]

### 7. CI on three OSes
expected: after main is pushed, the rust-test legs pass on macOS, Linux and Windows
result: [pending]

### 8. Accept the 93-04 narrowing
expected: developer accepts that a resumed GOG run can report a lower percent than where it paused (18.96% after 23.48% on the real recording); override text is in 93-VERIFICATION.md
result: [pending]

### 9. Accept the 93-14 narrowing
expected: developer accepts that the bridge hand-off calls stop(false) only after cancelled, install-mode and failed router/settle runs; override text is in 93-VERIFICATION.md
result: [pending]

### 10. Review the plans' must-not statements
expected: developer confirms the unresolved must-not statements in the plans hold, or names one that does not
result: [pending]

## Summary

total: 10
passed: 0
issues: 0
pending: 10
skipped: 0
blocked: 0

## Gaps
