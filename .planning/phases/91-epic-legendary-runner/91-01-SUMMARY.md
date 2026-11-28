---
phase: 91-epic-legendary-runner
plan: 01
subsystem: testing
tags: [live-gate, uat, structural-reachability-review, epic, legendary, macos]

requires:
  - phase: 88.3
    provides: the signed build the gate installs 91.1 over, and the per-game log capture (88 D-29) item 2 scores
provides:
  - "91-HUMAN-UAT.md: the Phase 91 live macOS gate contract (four scored D-08 items, two owed D-32a steps) with its Structural Reachability Review"
  - "91-VALIDATION.md: a Plan column naming 91-NN or 91.1 for every row, and the two corrected commands"
affects: [91-03, 91-04, 91-17, 91.1 gate plan, 91.1 sign-in and sign-out plans]

actuals:
  tokens: 14000
  tasks: 2
  commits: 3
plan_head_before: 105710eb499404df461be3e77358e9f077df6c94
plan_head_after: 309e6e764bd4ed8c1ac52ff27e3652f6f2e69085

tech-stack:
  added: []
  patterns:
    - "Gate contract authored before the code it gates, run by a different plan (standing rule D-E)"

key-files:
  created:
    - .planning/phases/91-epic-legendary-runner/91-HUMAN-UAT.md
  modified:
    - .planning/phases/91-epic-legendary-runner/91-VALIDATION.md

key-decisions:
  - "Items 5 and 6 carry result `[pending — owed, D-32a]` so the parser reads them as pending, not unknown"
  - "user.json is never copied in preflight (it holds the Epic tokens); only presence, size, mtime are recorded"
  - "Two named inputs added beyond the plan's list: N4 (a slow title for item 1's kill -9) and N5 (a pending-update title for item 3)"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "91-HUMAN-UAT.md parses as six pending items (four D-08 items plus two owed D-32a steps) with builds under test, named inputs, preflight and run order"
    requirement: "STO-01"
    verification:
      - kind: other
        ref: "node uat.cjs parseUatItemsWithStats: headingsSeen 0, 6 items, 6 pending"
        status: pass
    human_judgment: false
  - id: D2
    description: "Structural Reachability Review applying all seven defect-class tests, Required literals (all CONDITIONAL), Golden-invisible coverage, Withdrawn from live scoring, Evidence capture"
    requirement: "STO-01"
    verification:
      - kind: other
        ref: "pnpm planning-gates (12/12 pass) and grep for the five section headings and 16 re-check markers"
        status: pass
    human_judgment: true
    rationale: "Whether the review found every impossibility can only be shown by running the gate; the standing rule says a green check never closes a live gate"
  - id: D3
    description: "91-VALIDATION.md Plan column and the corrected fixture-leak and shim-schedule commands"
    requirement: "STO-01"
    verification:
      - kind: other
        ref: "grep '| Plan |' 91-VALIDATION.md"
        status: pass
    human_judgment: false

duration: 5min
completed: 2026-11-28
status: complete
---

# Phase 91 Plan 01: Epic live-gate contract Summary

**The Phase 91 live macOS gate (upgrade survival, install-launch-uninstall, update/repair/move/import, sign-out and EOS lifecycle, plus two owed overnight steps) is authored and reachability-reviewed against today's code, so 91.1's gate plan can run it without the author's memory.**

## Performance

- **Duration:** 5 min
- **Started:** 2026-11-28T11:00:45Z
- **Completed:** 2026-11-28T11:05:34Z
- **Tasks:** 2
- **Files modified:** 2 (one created, one amended)

## Accomplishments

- `91-HUMAN-UAT.md` holds six `### N.` items that parse with `headingsSeen 0`: items 1 to 4 are the D-08 list as `pending`, items 5 (network-down capture) and 6 (capture title confirmation) are `[pending — owed, D-32a]`. It states the two-identity build rule (a dev or unsigned build scores item 1 blocked), the two deliberate behaviour changes (D-27, D-30), five named inputs, ten preflight steps and a run order that puts the owed steps first and the signing-out item 4 last.
- The Structural Reachability Review applies all seven tests. Test 5 states **77 pairs considered** (11 state-mutating steps by 7 evidence-bearing ones) and **10 flagged** (log rotation on relaunch, sign-out wiping the library cache, uninstall removing launch evidence, move rewriting `install_path`, kill -9 and the resume data, first-launch Keychain capture timing, import needing a copy taken before uninstall, sign-in rewriting the caches, the EOS version text, per-launch Keychain capture).
- Sixteen "re-check: 91.1 gate plan Task 1" markers: every Required-literals row is CONDITIONAL (install progress, install/update/repair/move/import/uninstall lines, the sign-out census and verification lines, the EOS install and remove lines, the EOS refusal line that must be absent, the Keychain capture, the store-frame rejection lines).
- `91-VALIDATION.md` gained a Plan column for all 16 rows; the fixture-leak command now names `legendaryFixtureRedaction.test.ts` and the schedule row names `legendaryShimSchedule.test.ts`.

## Task Commits

1. **Task 1: Tracer, the contract end to end** - `f8350eaef` (docs)
2. **Task 2: Structural Reachability Review, required literals, coverage, withdrawn items, evidence capture** - `5a3294c11` (docs)
3. **Authoring-date correction** - `309e6e764` (docs)

**Plan metadata:** the commit that carries this SUMMARY, STATE.md and ROADMAP.md.

## Files Created/Modified

- `.planning/phases/91-epic-legendary-runner/91-HUMAN-UAT.md` - the gate contract (created)
- `.planning/phases/91-epic-legendary-runner/91-VALIDATION.md` - Plan column and two corrected commands

## Decisions Made

- `user.json` holds the Epic tokens, so the plan's "copy of installed.json and user.json, presence" was read as: copy `installed.json` and the `legendary_*` caches, and record only presence, size and mtime of `user.json`. This follows T-91-01 and means the restore path for Epic sign-in is item 4's own sign-in.
- The two extra named inputs (N4, N5) came out of the review: a short download cannot be killed inside (Test 2), and an update half needs a real pending update (Test 6).
- Watcher row of 91-VALIDATION.md is attributed to 91-13 and 91-14 (the plans that mention Registrant and shutdown), and the IPC contract row to 91-19 and 91-20; the plan listed no owner for them.

### Decisions made overnight

- Every reply word in the contract is "done" or "next"; item 5's off, run, on, report sequence has the operator run the one command, so Claude is not needed while the network is down.
- Item 4 gets a documented second sign-out cycle if the first census before-count is zero on every host, rather than scoring a vacuous wipe.
- Date: the wall clock read 2026-11-28 throughout the run, so the review is dated that day (a first draft said 2026-11-29 and was corrected in `309e6e764`).

## Deviations from Plan

None - plan executed exactly as written. The extra N4/N5 inputs and P5 to P10 preflight steps are additions the review required, not changes to what the plan asked for; the one commit beyond the two task commits is the date correction above.

## Authentication Gates

None.

## Known Stubs

None.

## Threat Flags

None. The plan adds no code, endpoint or file access; `## Evidence capture` carries the T-91-01 mitigation (no token, account id or cookie value in any capture) and `## Builds under test` the T-91-02 mitigation (matching signing identities, dev build scores item 1 blocked).

## Issues Encountered

- `91-RESEARCH.md` Pitfall 4 and the sign-out lines in `user.ts` confirmed the census line texts; the Rust emitters do not exist yet, so none of the 16 literal rows could be resolved here. That is expected and is why they are CONDITIONAL.
- Not verified at authoring and marked `[ASSUMED]` in the review: legendary's resume file living under `legendaryConfig/legendary/tmp/`, and the exact rendered state of an interrupted install on the game page (both re-checked by the 91.1 gate plan Task 1).
- The TypeScript logs the move-start line under `LogPrefix.Gog` (`games.ts:357`); copied for parity under D-15 and noted in the Required-literals row, no todo filed by this plan.

## Next Phase Readiness

Ready for 91-02. 91-03 writes `legendaryFixtureRedaction.test.ts` and `CAPTURE_TITLE.json` that items 5 and 6 refer to; 91-04 records the default capture title.

## Self-Check: PASSED

- FOUND: `.planning/phases/91-epic-legendary-runner/91-HUMAN-UAT.md`
- FOUND: `.planning/phases/91-epic-legendary-runner/91-VALIDATION.md` with the Plan column
- FOUND commits `f8350eaef`, `5a3294c11`, `309e6e764` on HEAD
