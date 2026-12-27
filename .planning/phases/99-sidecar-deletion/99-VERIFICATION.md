---
phase: 99-sidecar-deletion
verified: 2026-12-27T02:20:49Z
status: passed
score: 10/10 must-haves verified
behavior_unverified: 0
overrides_applied: 1
overrides:
  - must_have: "Live checks of the review fixes that landed on main after 0.16.1 (four human items)"
    reason: "The fixes are in no released package and touch no success criterion. The operator chose to close the phase and run the checks before and at the next release: 99-UAT items 96 to 99, todo 2026-12-27-live-checks-of-the-phase-99-update-fixes-before-the-next-release. None of them has been run."
    accepted_by: "operator"
    accepted_at: "2026-12-27T00:00:00Z"
covered_files:
  - ".claude/skills/gamelib-conventions/SKILL.md"
  - ".github/workflows/promote-updater-feed.yml"
  - ".github/workflows/release-tauri.yml"
  - ".github/workflows/rust-test.yml"
  - ".planning/phases/99-sidecar-deletion/99-01-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-01-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-02-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-02-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-03-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-03-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-04-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-04-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-05-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-05-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-06-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-06-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-07-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-07-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-08-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-08-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-09-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-09-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-10-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-10-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-11-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-11-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-12-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-12-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-13-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-13-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-14-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-14-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-15-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-15-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-16-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-16-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-17-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-17-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-18-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-18-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-19-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-19-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-20-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-20-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-21-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-21-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-22-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-22-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-23-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-23-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-24-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-24-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-25-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-25-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-26-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-26-SUMMARY.md"
  - ".planning/phases/99-sidecar-deletion/99-27-PLAN.md"
  - ".planning/phases/99-sidecar-deletion/99-27-SUMMARY.md"
  - "CLAUDE.md"
  - "PRIVACY.md"
  - "README.md"
  - "jest.config.js"
  - "meta/__tests__/noNodeInPackage.test.ts"
  - "meta/__tests__/noNodeInPackageWorkflow.test.ts"
  - "meta/__tests__/nodeRetired.test.ts"
  - "meta/__tests__/releaseChecksMarker.test.ts"
  - "meta/__tests__/rustTestWorkflow.test.ts"
  - "meta/noNodeInPackage.cjs"
  - "package.json"
  - "src-tauri/crates/gamelib-app/src/app_update.rs"
  - "src-tauri/crates/gamelib-core/src/child_env.rs"
  - "src-tauri/src/app_update_native.rs"
  - "src-tauri/src/links_native.rs"
  - "src-tauri/src/main.rs"
  - "src-tauri/src/quit_native.rs"
  - "src-tauri/tauri.conf.json"
covered_digest: "v4:sha256:2efd3d659ed05ab08d8aa743b2c6b9f9a29c062c22337e9712babe7fa6b19d1d"
deferred_human_checks:
  - test: "NOW (before the next release): Mac update rehearsal with a build of current main, same method as 99-25. Lower the version on the build command line only, use its own home folder, close the installed GameLib first. Start it, press Install. While there, also start one from a disk image, and accept one update while a Wine version is downloading."
    expected: "0.16.1 is offered; after Install a notification says the download has begun, then GameLib closes and comes back as 0.16.1. With the Wine download running it asks before it cuts it off. From the disk image the log says the app cannot update in place and no box appears."
    why_human: "The updater was rewritten after 0.16.1 (review fixes WR-01 to WR-04) and has only unit tests. A wrong refusal or a failed install would ship in the next release, and users on that release could not update by themselves."
  - test: "NOW (before the next release): the same rehearsal on Linux with an AppImage built from current main with a lowered version, own home folder, preferably on Fedora."
    expected: "0.16.1 is offered (the real AppImage is still recognised), Install replaces the file and it comes back as 0.16.1. The update check and a store or game network request over TLS work."
    why_human: "CR-01 changed which AppImage may be replaced and WR-05 changed the certificate variables; both depend on the real AppImage environment."
  - test: "AT NEXT RELEASE only: watch the release build and the publish step."
    expected: "The draft carries three checks-passed files (macOS, Ubuntu, Windows) and promote-updater-feed succeeds after publishing."
    why_human: "The WR-06 marker steps have never run on GitHub."
  - test: "AT NEXT RELEASE only: with that release installed on the Mac, quit GameLib and start it by opening a gamelib:// link."
    expected: "The log says the update check was skipped because a link started GameLib."
    why_human: "CR-02 depends on macOS delivering the link event before the window is ready, and the installed copy must be the link handler."
---

# Phase 99: Sidecar deletion Verification Report

**Phase Goal:** GameLib ships and updates with no Node runtime, and a gate keeps it that way.
**Verified:** 2026-12-27T02:20:49Z (HEAD `45fc00c662`)
**Status:** passed (the verifier reported `human_needed`; the operator moved the four live checks to the next release on 2026-12-27, see `overrides`)
**Re-verification:** No, initial verification

All five success criteria hold for what was published. The verifier set `human_needed` only because `main` now carries updater and release-workflow changes that are in no released package and have never run live.

## Goal Achievement

### Observable Truths

Truths 1 to 5 are the ROADMAP success criteria. Truths 6 to 10 are what the plan `must_haves` add to them.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: no package holds a Node runtime or sidecar; the signed, notarized macOS build passes `codesign --verify --deep` | VERIFIED | Checked here on the published 0.16.1 macOS `app.tar.gz`: `inspected files=518 findings=0 result=clean`; `codesign --verify --deep --strict` valid; `spctl` accepted, `source=Notarized Developer ID`; `stapler validate` worked; `Contents/MacOS` holds only `gamelib-shell`. CI job logs read here for all six packages of 0.16.0 and 0.16.1: every inspection `findings=0` (Windows 245, Linux 518, macOS 1038 files). |
| 2 | SC2: credentials and settings carry over 0.15.6 to 0.16.0, and 0.16.0 updates itself to 0.16.1 | VERIFIED | 99-UAT #2 to #5, #20 to #23, #59 to #62 pass; update items #13 to #17, #53 to #57, #91 to #95 pass on three systems with the published packages. #6 accepted by the operator; the finished list itself matched (61 entries). Releases v0.16.0 and v0.16.1 are public; the `updater` feed downloaded here says 0.16.1 with six platform keys. Limits are listed under "Limits of the SC2 evidence". |
| 3 | SC3: `src/backend`, the SEA build, the backend jest project, `smoke:sidecar` and the sidecar CI steps are deleted, and `nodeRetired.test.ts` fails if one returns | VERIFIED | `git ls-files src/backend src/sidecar` is empty; `jest.config.js` lists common, frontend, preload, meta, relay; no sidecar step in any workflow (comments only). `meta/__tests__/nodeRetired.test.ts` reads git's tracked files, `package.json`, the four tauri configs, jest projects, workflows and hooks, and has a planted case per rule. It passed here inside the Meta project (171 suites passed, 2 skipped; 4678 tests passed, 18 skipped, 0 failed). `test.yml` runs `pnpm test:ci`, which includes Meta. |
| 4 | SC4: `cargo test --workspace` is green on all three systems and the size change is recorded | VERIFIED | Run 52039096922 on `45fc00c662`: step `cargo test (whole workspace)` success on ubuntu, windows and macos. 99-RELEASE.md sizes table matches the release asset sizes read here (macOS dmg -37.2 %, AppImage -24.8 %, Windows setup -19.8 %). |
| 5 | SC5: the CLAUDE.md sidecar convention is replaced by the Rust shutdown contract | VERIFIED | The CLAUDE.md conventions table has the `gamelib-proc` / `Shutdown` row and no sidecar row; the `nodeRetired` conventions case holds it and the skill heading. |
| 6 | The package check really goes red on a Node program | VERIFIED | Run here against the v0.15.6 macOS package: exit 1, `gamelib-sidecar` found by name and by all three needles. Wired after the build in each release leg. |
| 7 | An update installs only after a yes, with signature checking, no downgrade, no renderer permission | VERIFIED | `app_update.rs` `run_offer`; tests seen `ok` in the macOS CI log of run 52039096922 (`an_accepted_update_runs_every_step_in_order`, failed-install, exit-during-download and exit-blocks-install cases); the source test refuses `.pubkey(`, `.endpoints(`, `.version_comparator(`; no `updater:` permission in capabilities. Live: "Not now" and interrupted download, #13, #14, #53, #54, #91, #92. |
| 8 | 0.16.0's update code installed a real update before it was published | VERIFIED | 99-UPDATE-REHEARSAL.md `Result: pass` at `7b41e0fe09`, offered the real 0.8.0 feed. |
| 9 | Live tests were kept or accounted for when `src/backend` went (D-06) | VERIFIED | 124 test files at `9b501f1c06` (counted here with `git ls-tree`), matching 99-TEST-BASELINE.md; its totals equation adds up (13343). Per-file fates not re-audited. |
| 10 | RET-03's gate is green on the commit the phase ends with | VERIFIED | Meta run above at HEAD; CI Test, Code check, Lint, Supply-chain audit and Rust test green on HEAD (reported by the orchestrator; Rust test read here). |

**Score:** 10/10 (0 present, behavior-unverified)

### The unreleased review fixes

`5a7914d76a`, `62aa477711` to `559cb7b96e` and `b08e7d8e4a` are on `main` only (`app_update_native.rs` changed by about 570 lines against `v0.16.1`).

- They do not undo any success criterion. The update proven live is run by the code already in 0.16.0 and 0.16.1, so the next update of current users does not depend on them.
- They do decide whether the release after the next one can be reached automatically. CR-01 and WR-04 add new reasons to refuse an update, so an error there would be silent.
- Unit tests pass and CI compiles and tests the Windows and Linux branches on HEAD, which 99-REVIEW-FIX.md could not do locally. That is not a live check.
- Until the next release, published 0.16.x keeps the defects they fix. CR-01 needs a non-AppImage GameLib started from another AppImage, and only an AppImage is published for Linux. CR-02 means a published Mac build still checks for updates on a link start.

### Required Artifacts and Key Links

`verify.artifacts` passed for all 27 plans. `verify.key-links` failed on three links, all expected:

| Plan | Link | Why it is not a gap |
|------|------|---------------------|
| 99-05 | `src/backend` re-export | Deleted by 99-13, as planned |
| 99-19 | `"version": "0.16.0"` | Version is now 0.16.1 |
| 99-25 | `^Result: pass` | The line is in the file (the tool matches without multiline) |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Source gate and package-check tests | `pnpm exec jest --selectProjects Meta ...` (ran the whole project) | 0 failed | PASS |
| Package check on published 0.16.1 (macOS) | `node meta/noNodeInPackage.cjs --tree <unpacked> --min-files 259` | exit 0, clean | PASS |
| Package check on v0.15.6 (control) | same | exit 1, sidecar found | PASS |
| Signature of published 0.16.1 app | `codesign`, `spctl`, `stapler` | all accepted | PASS |

No probe scripts are declared. The installed app was not run.

### Requirements Coverage

| Requirement | Description | Status | Evidence |
|-------------|-------------|--------|----------|
| RET-02 | Packages hold no Node or sidecar; macOS build passes `codesign --verify --deep`; auto-update from the previous release works | SATISFIED | Truths 1, 2, 6 to 8. "Previous release" is 0.16.0 to 0.16.1: no build before 0.16.0 checks for updates (D-02, SC2). |
| RET-03 | `src/backend`, SEA build, backend jest project and sidecar CI steps deleted, with a gate | SATISFIED | Truths 3, 9, 10 |

No other requirement ID is mapped to Phase 99 in REQUIREMENTS-v0.11.md. RET-01 belongs to phases 98 to 98.5.

### Decision Coverage

All trackable CONTEXT.md decisions are honored by shipped artifacts (9/9; `check.decision-coverage-verify`, non-blocking). D-08's two Windows checks (#50, #51) were not run and are kept by todo.

### Prohibitions

The plan prohibitions carry no `verification` tier. Code-level ones that bear on the goal (consent, signature, downgrade, updater permission, release notes not shown) are covered by truth 7. Process ones (who pushed, tagged, published) rest on 99-RELEASE.md records; this is a judgment from records, not an independent check, and none is raised as a human item.

### Limits of the SC2 evidence

- The Mac Humble session was not proven over the upgrade (it had expired, #4). Windows (#22) and Linux (#61) cover Humble.
- Epic and GOG on Linux could not sign in on 0.15.6, so there was nothing to carry over (#58, #61).
- No API keys were saved on Windows or Linux.
- The install over 0.15.6 used drafts, not the published 0.16.0 (the later drafts changed Linux environment handling, dialogs and first GOG sign-in).

### Warnings (not blocking)

| # | Finding | Impact |
|---|---------|--------|
| 1 | The live checks that 99-REVIEW-FIX.md marks "requires human verification" (CR-01, CR-02, WR-01 to WR-05) are in no pending todo | They are lost when the phase closes unless this report's items are recorded |
| 2 | `PRIVACY.md` says a start from a `gamelib://` link does not check for updates. True of `main`, not of published 0.16.0 and 0.16.1 on macOS | Public text is ahead of the release until the next one |
| 3 | WR-06 is skipped: assets still reach the draft before they are inspected | A rejected asset could be downloaded by hand if such a draft were published; the feed is guarded by the unrun markers |
| 4 | T-99-50 (no digest comparison for the Windows setup file in the sittings) is open, medium | Below the block threshold |
| 5 | IN-01 to IN-05 are open, including comments that still describe a running sidecar; CLAUDE.md still says "via rustInvoke" | Cosmetic |
| 6 | ROADMAP.md still shows 99-23 unticked and "25/27 plans executed" | Bookkeeping for the orchestrator |

No `TBD`, `FIXME` or `XXX` marker was added by the phase.

Open gaps the operator has already decided to keep as todos (99-RELEASE.md, 99-UAT.md) are not reopened here. The Linux relaunch fix `5a4d775f21` is also unreleased; its todo already asks for the live check at the next update.

### Human Verification Required

**Can be done now (nothing is published):**

1. **Mac update rehearsal from current `main`.** Build with `pnpm build-steam-bridge`, `pnpm exec vite build`, then `pnpm exec tauri build --debug --bundles app --config '{"version":"0.7.9","bundle":{"createUpdaterArtifacts":false}}'`. Run the copy with its own home folder as in 99-UPDATE-REHEARSAL.md, with the installed GameLib closed. Press Install. Also start it once from a disk image, and accept once while a Wine version downloads.
   Expected: offered 0.16.1, notification, comes back as 0.16.1; asks before cutting off the download; from the disk image the log says it cannot update in place.
2. **Linux update rehearsal from current `main`.** The same with `--bundles appimage`, on the Linux machine, preferably Fedora.
   Expected: offered and installed, comes back as 0.16.1, network requests over TLS work.

**Only at the next release:**

3. **Release markers.** The draft holds three `checks-passed-*.txt` files and `promote-updater-feed` succeeds.
4. **Link start on macOS.** With the new release installed and closed, open a `gamelib://` link; the log says the check was skipped because a link started GameLib.

### Could not verify

- The live sittings themselves. 99-SECURITY.md (T-99-48) says only two feed files were kept from the Mac gate folder, so the logs the results cite could not be re-read.
- The contents of the Windows and Linux packages were not unpacked here; CI job logs only.
- The deletion of the data copies on Windows and Linux (operator's word).
- 99-RELEASE.md records 1162 Rust tests that run on Ubuntu and are compiled out on Windows, so "green on Windows" covers less.

### Gaps Summary

No gaps. The published releases meet the phase goal. What is left is the live check of code written after those releases.

---

_Verified: 2026-12-27T02:20:49Z_
_Verifier: Claude (gsd-verifier)_
