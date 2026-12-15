---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 25
subsystem: validation-handoff
tags: [validation, coverage-gate, handoff, pre-push-scan, ci-proof, d-13, d-19, d-20]
status: partial

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-01..92-24 and 92-26 (every Rust GOG family, the goldens, the SUMMARYs' Owed forward lines)"
provides:
  - "92-VALIDATION.md: ## Per-task map (92 end) (78 rows), the corrected requirement-to-test map, ## Local proof (92 end), ## Pre-push scan (92 end)"
  - "92-coverage-gate.py: every http.rs builder and every gamelib-gog fixture host must be in 92-COVERAGE.md (BUILDER_FLOOR 14, HOST_FLOOR 19, a reason per exemption); the thirteenth planning gate"
  - "92-HANDOFF.md: 142 tagged Owed forward entries grouped 92.1/92.2/93/98/99, 76 intra-92 lines closed with evidence, 92-02's flagged rows, 62 delta keys; ROADMAP 92.1 and 92.2 point at it"
  - "meta/runPlanningGates.py MINIMUM_EXPECTED_GATES 12 -> 13"
affects: [92.1, 92.2]

actuals:
  tokens: 23852   # chars/4 over the added lines of the net diff (tests, gate, docs)
  tasks: 2        # Task 1 and Task 2 done (Task 2's scan line is a STOP, not a pass); Task 3 answered up front; Task 4 not run
  # MEASURED: git rev-list --count 2ab7d0c7e0..HEAD is 5 and all five are 92-25 commits (this SUMMARY's docs commit follows).
  commits: 5
plan_head_before: 2ab7d0c7e090d839bb51feb0829cee7dc2c087b8
plan_head_after: 88936ab80f26b8e8137ebad22066af52b4239fb9

tech-stack:
  added: []
  patterns:
    - "A planning gate that fails closed on its own list: it names a pub fn or a host missing from the doc, refuses below a floor, refuses a stale exemption, and self-tests a planted miss"

key-files:
  created:
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-coverage-gate.py
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-HANDOFF.md
  modified:
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-VALIDATION.md
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-COVERAGE.md
    - .planning/ROADMAP.md
    - meta/runPlanningGates.py
    - src/backend/__tests__/engineWineShimSchedule.test.ts
    - src/backend/__tests__/humbleShortcutsShimSchedule.test.ts
    - src/backend/storeManagers/gog/__tests__/oracle/library.oracle.test.ts

key-decisions:
  - "Decision A (handoff file): standalone 92-HANDOFF.md, as planned"
  - "Decision B (coverage gate): a *-gate.py beside the doc, run by pnpm planning-gates, as planned"
  - "STOP at the pre-push scan: one unpushed commit adds a home path; the push did not happen"

requirements-completed: []  # STO-02 spans 92, 92.1 and 92.2 (D-20) and stays Pending
---

# Phase 92 Plan 25: Local proof, coverage gate, handoff, pre-push scan Summary

**The 92 head is green locally (72 Rust test binaries, 1010 tests, clippy ratchet PASS, 13/13 planning gates, lint and knip PASS) with two reds of 92's own fixed, the API-coverage gate and the one `92-HANDOFF.md` written, and the plan stopped at the pre-push scan: one unpushed non-92 commit adds the operator's home path, so nothing was pushed and no CI proof exists yet.**

## What was done

| Task | Result | Commits |
|---|---|---|
| 1 Tracer: full local suite, floors, D-19, per-task map | done | `bc1cd109be`, `a4a4e12bc2` (fixes), `34b73a289a` (record) |
| 2 Coverage gate, handoff, deltas inventory, pre-push scan | gate, handoff and ROADMAP pointers done; **scan hit, STOP** | `34f892f69d`, `88936ab80f` |
| 3 The operator's go to push | answered up front (below); the go does not override a scan hit | none |
| 4 Push, watch both workflows, record the CI proof | **not run** (precondition: last scan line reads `hits 0`; it reads `hits 2`) | none |

### Suite results and floors

Full detail is `## Local proof (92 end)` in `92-VALIDATION.md`. In short: `cargo test -p gamelib-gog -p gamelib-gog-cli -p gamelib-launch` 72 binaries, 1010 passed, 0 failed (88 min wall: exec stalls behind a saturated `syspolicyd`), Doc-tests `gamelib_gog` ran; `pnpm codecheck` 0; jest `src/backend src/common meta` 17859 passed (plus the four fixed suites, 723 passed on re-run); `pnpm lint` production PASS and tests PASS after the fix; knip PASS; `pnpm planning-gates` 13/13; darwin clippy `PASS (darwin, toolchain 1.99.1)` with 0 warnings. Every family replays with `compared N floor N` and N >= floor; the ten golden `MANIFEST.json` floors and `FILES_FLOOR` 725 never decreased in history; 36 gog TS files stand (D-19) with `save_sync.ts`; STO-02 still reads Pending.

### Fix commits (D-13)

- `bc1cd109be`: the schedule tests (`humbleShortcutsShimSchedule`, `engineWineShimSchedule`, through it `launchPortComplete` and `engineWinePortComplete`) were red since the gogOracle rigs of 92-06/92-10/92-11 import survivors the schedules list. 92-02 verified them before the rigs existed. Five caller lists gain the oracle files; 92.1 drops them with `gogOracle/` (stated in the handoff).
- `a4a4e12bc2`: two unused constants (`REAL_GAMES`, `SEED_AB`) in 92-09's `library.oracle.test.ts` failed the lint tests ceiling.

### Reds not from 92 (recorded, not fixed)

`genI18nGateScope` A-17 (the fork-touched list lacks `storeLibraryVisibility.ts`, from `e08adf714a`, a non-92 commit); two `--bin gamelib-shell` steam dispatch tests (`steamlaunch_dispatch` delete route, `steamsvc_dispatch` mid-body download) that reproduce on a re-run of the two and that no 92 commit touches; `cargo fmt --check` drift in `src-tauri/src/ipc_contract.rs` (91.2-23, no fmt step in CI). CI is the arbiter for the first two.

## The pre-push scan (why the plan stopped)

Range `5f0bb238a6..HEAD`, 154 commits, 206365 added lines, **hits 2 (home 1, literals 1)**, both the same line of one commit: `0f9ef7ef53` (`docs(debug): resolve gog-install-state-vs-disk as diagnosed, no code change`, a non-92 commit among the 21 other ones) adds line 65 of `.planning/debug/resolved/gog-install-state-vs-disk.md`, which holds the operator's home path (it carries the OS user name). JWT 0, leak-hash 0, token and session values 0, no account id; none of 92's commits is hit. For scale: `origin/main` already holds that home path in 915 tracked files. The dispatch go does not override a hit and a history rewrite is outside it, so nothing was pushed and `phase-92-gog-rust` does not exist on origin (checked after `git fetch origin`).

**The operator's decision to resume Task 4** (they should pick one): accept the line and push as is; or reword/rewrite `0f9ef7ef53` (a history rewrite of an unpushed commit, theirs to authorise) and re-run the scan; or drop the line in a follow-up commit (does not remove it from the pushed history, so it is only cosmetic). The scan script is read-only in the scratchpad and can be re-run in minutes.

## How the go was given (quoted for the CI proof record)

Question: "Where should it push, so CI can prove Windows and Linux?" (HEAD `2ab7d0c7e0`, 150 commits unpushed: 129 phase 92, 21 other work). Operator answer, in their own words through the question dialog before dispatch: **"Branch phase-92-gog-rust"**. Branch: `phase-92-gog-rust`, option `branch NAME`; fast-forward only, never main, never forced. The pushed branch would carry 21 non-92 commits from other sessions (and the one scan hit sits in them).

## Assumption-deltas

- **Decision A (handoff file):** as planned, standalone `92-HANDOFF.md`; ROADMAP 92.1 and 92.2 carry `**Handoff from 92**`.
- **Decision B (coverage gate):** as planned, `92-coverage-gate.py` beside the doc. `92-COVERAGE.md` already existed (the plan-phase orchestrator wrote it), so it was updated, not written: a `Builder in http.rs` column per endpoint, the CDN hosts the builds reply names, and the Owner paragraph pointing at the gate. 14 builders, 19 fixture hosts, 8 exempt hosts (store pages, artwork, the user-agent repo link, reserved-TLD synthetics), 6 non-builder `pub fn`s, a reason each; the gate refuses a stale exemption and self-tests a planted miss. A mutation (a builder and a host removed from the doc) turned it red naming both.
- **Scan design:** one scratchpad script (`node --experimental-strip-types`, importing `meta/gogRedact.ts`'s `leftoverLiterals`): per commit of the range, the added lines only; home path and OS user name; JWT shape; 8+ digit runs sha256-compared to both `leak-hashes.json` files; in-memory literals read read-only from the real `gog_store` the way `captureGogTranscripts.ts` reads them, plus the token and session values (an extra gate the plan did not ask for). Output is labels and counts only.
- **Evidence for `## Closed inside 92`:** for each intra-92 Owed forward line, the receiving plan's SUMMARY section that names the item (best match by the line's identifiers, then the identifiers checked against the crate sources) or, for invariants over many plans, a 92-25 source scan (no `Command::new`, `spawn_helper`, `ProcRunner` or `reqwest` in `gamelib-gog/src` outside the stub binary; `access_token()` only from a credentials answer; installed-map writes through `mirror::commit`). No line ended `re-owed to 92.1`; one line's premise did not hold and says so (`golden_argv.rs`'s `UNEXPRESSIBLE` is kept on purpose, per `92-22-SUMMARY.md` deviation 5). This is a weaker proof than a per-line code reading; it is stated that way in the file.

## Deviations from Plan

**1. [Rule 1 - Bug] Schedule tests red from 92's own oracle rigs** (found in Task 1; fix `bc1cd109be`; files `engineWineShimSchedule.test.ts`, `humbleShortcutsShimSchedule.test.ts`).

**2. [Rule 1 - Bug] Two unused constants failed `pnpm lint`'s tests ceiling** (found in Task 1; fix `a4a4e12bc2`; file `library.oracle.test.ts`).

**3. [Plan, not a defect] `92-COVERAGE.md` existed** and was updated, not written (Task 2 step 1).

**4. [Stop, not a defect] Task 2's scan found a hit and Task 4 did not run.** Task 2's `<verify>` requires a `hits 0` scan line and does not hold; the scan section in `92-VALIDATION.md` reads `hits 2` with the STOP reason. `nyquist_compliant: true` is set (every row has an automated verify and the 92-01..92-24, 92-26 rows are green; 92-25's T2 row reads `blocked` and T4 `pending`).

**5. [Scope] ROADMAP and STATE were not advanced.** The `- [x] 92-25-PLAN.md` tick and the 26/26 plan count are for a completed plan; the line `- [ ] 92-02..92-26` stays unticked for the orchestrator; no state.advance-plan or record-metric was run (concurrent-session rule).

**6. [Note] Two delta keys in the range are 91.2's, not 92's** (`legendary-run-under-a-claimed-id-never-displaces-the-claim`, `move-windows-robocopy-copies-then-deletes-through-safety`); the handoff lists them marked `91.2 commit, not 92` because the plan's check asks for every key added since the base.

## Handoff to 92.1 / 92.2

Pointer: `.planning/phases/92-gog-amazon-and-sideloaded-runners/92-HANDOFF.md`, read whole before planning 92.1 or 92.2 (ROADMAP carries `**Handoff from 92**` on both). Entries per group: 92.1 38, 92.2 17 (plus 92-02's flagged-rows table), 93 2, 98 1, 99 8; closed inside 92: 76; 142 tagged entries in all; delta keys: 62 (60 `gog-*` over eight families, 2 from 91.2). New for 92.1: drop the five gogOracle caller entries added by `bc1cd109be` in the same commit that deletes `gogOracle/`.

## Owed forward

- **Operator:** decide the scan hit (above), then re-dispatch Task 4: `git push origin HEAD:refs/heads/phase-92-gog-rust` (fast-forward only), `gh workflow run rust-test.yml --ref phase-92-gog-rust` and `test.yml`, the per-OS x step table against 91.2's baseline, `Doc-tests gamelib_gog` per leg, `## CI proof (92 end)` and the URLs in `92-HANDOFF.md`'s header (the header reads "Not run yet" until then). Re-run the scan first; it covers this plan's own commits and the SUMMARY's docs commit.
- **92.1:** the five oracle caller entries; `gog_probe_session` and the rest of the 92.1 list in the handoff.
- **CI:** if the genI18nGateScope A-17 test or the two steam dispatch tests are red on the branch they are not 92's; the first is cleared by regenerating `meta/i18nForkTouchedFiles.json` in that session's pre-push routine.

## Known Stubs

None. No placeholder, empty-value or TODO text in the files this plan wrote.

## Threat Flags

None new. T-92-138 (information disclosure, unpushed commits) fired as designed: the scan stopped the push before the checkpoint.

## Self-Check: PASSED

- Created files present: `92-coverage-gate.py`, `92-HANDOFF.md`, this SUMMARY.
- Commits present on HEAD: `bc1cd109be`, `a4a4e12bc2`, `34b73a289a`, `34f892f69d`, `88936ab80f`.
- `python3 92-coverage-gate.py` OK; `pnpm planning-gates` 13/13; `MINIMUM_EXPECTED_GATES = 13`; 2 `**Handoff from 92**` lines in ROADMAP; every 92-NN tag present in the handoff; every added delta key present.
- The plan's own goal is not met (Task 4 and the CI proof); the status above is `partial` for that reason, not a failed self-check.
