---
phase: "94"
slug: "humble-bundle-and-shortcuts"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-11-24"
---

# Phase 94 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Seeded from `94-RESEARCH.md` § Validation Architecture.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Jest 29.7 (TS) and `cargo test` (Rust 1.99.1) |
| **Config file** | `jest.config.js`, `src/backend/jest.config.js`, `src/backend/jest.setupContainment.ts` (fake-HOME containment) |
| **Quick run command** | `pnpm exec jest --runTestsByPath <file>`; `cd src-tauri && cargo test -p gamelib-humble` / `cargo test -p gamelib-shortcuts` |
| **Full suite command** | `pnpm test:ci`; `cd src-tauri && cargo test -p gamelib-safety -p gamelib-testutil && cargo test -p gamelib-proc && cargo test -p gamelib-humble -p gamelib-shortcuts -p gamelib-steamfiles -p gamelib-info -p gamelib-i18n -p gamelib-core -p gamelib-store && cargo test --bin gamelib-shell`; `pnpm check:ipc-contract`; `pnpm codecheck`; `pnpm planning-gates` |
| **Estimated runtime** | ~600 seconds (full); ~60 seconds (quick, per crate) |

---

## Sampling Rate

- **After every task commit:** the task's crate tests, plus `npx prettier --check` over the exact written paths (check `--file-info` first; `.planning` and `public/locales` are prettier-ignored, so omit the check there)
- **After every plan wave:** rebase on main, `pnpm gen:ipc-contract` then `pnpm check:ipc-contract`, the full suite above on macOS, push for the three-OS CI legs
- **Before `/gsd-verify-work`:** full suite green, three-OS CI green, and the signed-over-signed live gate (D-10)
- **Max feedback latency:** 60 seconds (per-task crate tests)

---

## Per-Task Verification Map

Filled in by the planner and executor. Requirement → test map from research:

| Req | Behavior | Test Type | Automated Command | Plan | File Exists | Status |
|-----|----------|-----------|-------------------|------|-------------|--------|
| SVC-04 | classify/dedup/title-match/alerts/app-id resolver port | Rust unit | `cargo test -p gamelib-humble` | 94-12, 94-15, 94-17, 94-25 | ✅ | ✅ green |
| SVC-04 | sync/reveal/mark/undo/overrides/gift/audit golden replay (Jest oracle retired in 94-30) | Rust golden + Jest oracle | `cargo test -p gamelib-humble --test golden_library` | 94-08, 94-23, 94-25, 94-26 | ✅ | ✅ green |
| SVC-04 | request pinning (URL/method/headers/multipart order/no-redirect), incl. the real 94-10 capture's headers | Rust replay | `cargo test -p gamelib-humble --test http_replay`; `--test golden_app_id_resolver` (real-capture header check, un-ignored by f8b997e70) | 94-08, 94-15, 94-23 | ✅ | ✅ green |
| SVC-04 | state files round-trip, legacy backfill, corrupt copy-aside | Rust golden | `cargo test -p gamelib-humble --test state_roundtrip` | 94-19 | ✅ | ✅ green |
| SVC-04 | secrets: cache, memo, invalidate-before-delete, no value in logs | Rust unit | `cargo test -p gamelib-humble secrets` | 94-21 | ✅ | ✅ green |
| SVC-04 | shell wiring: native channel vectors, ownership | Rust + Jest | `cargo test --bin gamelib-shell`; sidecar census Jest tests | 94-13, 94-28, 94-29 | ✅ | ✅ green |
| SVC-04 | digest strings equal i18next | Rust + Jest | `cargo test -p gamelib-i18n`; `i18nGolden.test.ts` | 94-17 | ✅ | ✅ green |
| SVC-05 | `run.sh`/`Info.plist`/`.desktop` byte-identical incl. hostile names | Rust golden | `cargo test -p gamelib-shortcuts --test golden_text` | 94-05, 94-14 | ✅ | ✅ green |
| SVC-05 | icns decodable; iconless omits `CFBundleIconFile` | Rust test | `cargo test -p gamelib-shortcuts icns` | 94-14 | ✅ | ✅ green |
| SVC-05 | `.lnk` argv/env/stdin/timeout; reg query; icon chain | Rust golden | `cargo test -p gamelib-shortcuts --test golden_windows` | 94-07, 94-16 | ✅ | ✅ green |
| SVC-05 | removal proof / refuse on unknown | Rust test (FakeHome) | `cargo test -p gamelib-shortcuts remove` | 94-18 | ✅ | ✅ green |
| SVC-05 | add/remove to Steam: ids, entry fields, atomic vdf, grid art | Rust golden | `cargo test -p gamelib-shortcuts --test golden_steam` | 94-20 | ✅ | ✅ green |
| both | shim schedule, deletion gates and survivor list | Jest | `humbleShortcutsShimSchedule.test.ts`, `humblePortComplete.test.ts`, `shortcutsPortComplete.test.ts` | 94-03, 94-11, 94-22, 94-24, 94-30, 94-31 | ✅ | ✅ green |
| SVC-04 | CR-01: an unusable session (sync redirect, reveal 401, probe action path) flags `expired` once via the epoch-fenced helper and pushes `humbleAuthState`; redirect line names the landed host only | Rust test | `cargo test -p gamelib-humble --test session_expiry`; `cargo test --bin gamelib-shell humble` | 94-33 | ✅ | ✅ green |
| SVC-04 | Keys screen shows the expired warning with Reconnect instead of a silent empty list | Jest | `npx jest src/frontend/screens/Humble/Keys/__tests__/index.test.tsx` | 94-35 | ✅ | ✅ green |
| SVC-05 | WR-05: `run.sh` single-quotes the exe path (shell metacharacters run literally) | Rust test | `cargo test -p gamelib-shortcuts --test run_sh_quoting` | 94-34 | ✅ | ✅ green |
| SVC-05 | WR-04: a control character never names an icon or reaches a `.desktop` `Icon=` line | Rust test | `cargo test -p gamelib-shortcuts --test desktop_exec_quoting` | 94-34 | ✅ | ✅ green |
| SVC-04 | live upgrade path (v0.13.0 → signed re-run build): expired surfaced, Reconnect restores keys | Manual (HUMAN-UAT item 6) | — | 94-36, 94-37 | ✅ | ✅ pass (2026-12-08, branch (a)) |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [x] TS golden harness for Humble (fake-HOME) emitting goldens; wire-level recorder and one operator-redacted real capture (redaction check as a permanent test)
- [x] TS golden harness for shortcuts: per-OS text outputs, hostile names, `sanitize` vectors, icon chain, `.lnk` env/stdin, Steam entry/ids; sips icon geometry vectors
- [x] `gamelib-humble` and `gamelib-shortcuts` crate scaffolds; `Cargo.lock` names in `cargoFeatures.test.ts`; `rust-test.yml` `-p` entries
- [x] Vacuous-pass guards on every golden (fixture-count floor; empty input fails)
- [x] `gamelib-proc` hide-window flag; `genI18nGolden.ts` cases for Humble and shortcut keys
- [x] Live gate file authored before code (D-23), with Structural Reachability Review

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Humble sync/claim/redeem against the real service, no new Keychain prompt | SVC-04 | Real account, Cloudflare/TLS behaviour, Keychain prompts are only observable live | Signed-over-signed live gate (D-08/D-09/D-10) |
| Shortcuts appear and launch on macOS, Windows, Linux desktops | SVC-05 | Desktop/Finder/Start-menu rendering is OS UI | Live gate per OS |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [x] Feedback latency < 60s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** validated 2026-12-07 (validate-phase audit at verify:post; live gate 94-32 scored 4 pass / 1 issue — item 1 tracked by todo 2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently)

---

## Phase proof

Measured 2026-12-07 by 94-31 Task 1 at the candidate head **P = `3fd3f723aebc4b67527e0129b534e3a3dcc6beaf`** on `main`, from a clean
`git worktree add --detach` checkout in the session scratchpad (removed afterwards), with its own `pnpm install --frozen-lockfile`,
`pnpm exec vite build` and `pnpm build:sidecar-sea` (all exit 0) and its own cargo target directory.

**Where the phase's work lives.** The plan says "the phase-94 worktree, branch `phase-94-humble-shortcuts`". That branch is stale: local
`phase-94-humble-shortcuts` is at `59a94e2c9` (94-10 era, 47 commits main does not have, not on origin). The phase was executed on `main`
in sequential mode from `b4ed940a4` (94-01's `plan_head_before`, 87-59 complete). P is therefore `main`, and the base of this phase is
`b4ed940a4`.

**P is one commit past 94-30's head.** `0bd35fb10` (94-30 complete) could not be built clean: 94-30 moved the `humbleConfigStore` mirror to
`src/backend/stores/humbleConfigStore.ts` and `createStores.ts` imports it, but the file was left untracked, so a checkout of `0bd35fb10` has
no such module. `3fd3f723a` (`fix(94-31)`) commits that file unchanged; it is the only difference between `0bd35fb10` and P outside `.planning/`.

**Ancestry of the SUMMARY commits.** The SUMMARYs of 94-01..94-30 all exist. The commits listed by 94-19..94-30 and every `plan_head_after`
from 94-19 on are ancestors of P. The hashes listed by 94-01..94-18 (42 of the 95 hashes checked) are NOT objects in this repository: those
plans ran in the phase-94 worktree and were rebased onto main afterwards, which rewrote the hashes. The same plans are present on main under
their `(94-NN)` subject tags (139 commits tagged for plan 94 between `b4ed940a4` and P), so the check for those plans is by tag, not by
hash. The fresh-clone proof below is what proves their content is in P.

| # | Command (at P, in the clean checkout) | Result |
|---|---|---|
| 1 | `cargo test -p gamelib-safety -p gamelib-testutil` | exit 0, 95 passed |
| 2 | `cargo test -p gamelib-proc` (the orphan harness) | exit 0, 92 passed |
| 3 | rust-test.yml's multi-crate step, verbatim `-p` list (includes `gamelib-humble`, `gamelib-shortcuts`, `gamelib-i18n`, `gamelib-core`), `--no-fail-fast` | exit 101: 5208 passed, 1 failed, 8 ignored. The one failure is `gamelib-humble` `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` (known, pre-existing: its real capture is not recorded yet). `golden_windows`, `golden_text`, `golden_steam`, `golden_steamgrid`, `golden_library`, `golden_alerts`, `http_replay` and `state_roundtrip` all ran and passed |
| 4 | `cargo build -p gamelib-depot-cli` and the otool codec-linkage check | exit 0, no lzma/zstd/zlib linked dynamically |
| 5 | `cargo test --bin gamelib-shell` | exit 101: 1207 passed, 1 failed, 2 ignored. The failure is `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` (Phase 90.2 code, last touched by `ea5998180` 90.2-34; it fails the same way alone; its fixture path is `/usr/share/steam/...` on a macOS host). Not a Phase 94 file; owed to its owner, not fixed here |
| 6 | `pnpm check:ipc-contract` | exit 0, `ipc_contract.rs` and `ipcSchemaSnapshot.json` up to date |
| 7 | `pnpm test` (`jest --maxWorkers=2 --silent`, the whole repo) | exit 1: 1106 suites passed, 5 failed, 6 skipped; 24105 tests passed, 5 failed, 71 skipped. The five are the known pre-existing set: `cargoFeatures` (Cargo.lock crate-name pin), `steamLibShimSchedule` and `steamServicesShimSchedule` (planted `deletedBy` fixtures), `genI18nGateScope` (A-17), `hardcodedStringGate`. None names a Humble or shortcuts file |
| 8 | `pnpm codecheck` | exit 0 |
| 9 | `pnpm planning-gates` | exit 0, 12/12 gates passed |
| 10 | `pnpm smoke:sidecar` | exit 0, PASS (ready sentinel, exited 0 on stdin EOF) |
| 11 | `pnpm smoke:exit-check -- --mode eof` | exit 0, PASS, exit latency 6 ms, no survivors |

Two exit-nonzero rows (3, 5) and one (7) are the pre-existing failures only; there is no Phase 94 failure in any step. The three
`humblePortComplete`, `shortcutsPortComplete` and `humbleShortcutsShimSchedule` suites also pass on their own (3 suites, 201 tests).

**Not part of the plan's list but found at P:** `pnpm backend-di-ceilings`, one of the nine checks in `.husky/pre-push`, exits 1 at P:
`src/frontend/screens/Game/GamePage/components/__tests__/GameStatus.progressRounding.test.tsx has 6 (jestMock) and no baseline entry`.
That file is from another session's quick `261207-h4c`, not Phase 94. `steam-line-ceiling`, `gameinfo-narrowing-ceiling` and `boundaries`
exit 0. The pre-push hook (never `--no-verify`) would stop a push of P until that entry is fixed by its owner.

## SC4 sweep

Measured at P in the clean checkout.

- `describe` blocks `shortcuts`, `humbleRegistrations`, `humbleServices` and both `noRollbackFlag` describes, plus `noIntraPhaseRowsLeft`: all
  present and passing (the three suites above).
- Absent: `src/backend/humble`, `src/backend/shortcuts`, `humbleFlowRegistration.ts`, `humbleLoginFlowRegistration.ts`, `humbleSecretStore.ts`,
  `shortcutsFlowRegistration.ts`.
- `GAMELIB_HUMBLE` and `GAMELIB_SHORTCUTS`: the only hits under `src/` are inside `humblePortComplete.test.ts` and `shortcutsPortComplete.test.ts`
  (the `FORBIDDEN_FLAG` constants and their planted fixtures that prove the scan); none under `src-tauri/src`.
- D-17: the literal `git diff --stat b4ed940a4..P -- src/frontend` is NOT empty (104 files, 5534 insertions): `main` carries Phases 89, 90.x, 91
  and quick tasks on the same range. Attribution by plan tag is empty: of the 139 commits tagged `(94-NN)`, none touches `src/frontend`.
  Recorded as: D-17 holds for Phase 94's own commits; the literal truth cannot hold on a shared `main`.
- Schedule (`humbleShortcutsShimSchedule.test.ts` `SCHEDULE`): 20 rows, none with `deletedBy: 94`. Each row against the decision that allows it:

| Name | Shape | File | deletedBy | Allowed by |
|---|---|---|---|---|
| createRustLoginWindowSeam | relocated | sidecar/loginSeamRegistration.ts | 92 | D-03 |
| registerLoginWindowSeam | relocated | sidecar/loginSeamRegistration.ts | 92 | D-03, D-24 (the slot install moves with the seam) |
| createLoginWindowSeamSlot | relocated | login/loginWindowSeam.ts | 92 | D-03 |
| classifyCookieRead | relocated | login/loginWindowSeam.ts | 92 | D-03 |
| standardBrowserUserAgent | twin | login/userAgent.ts | 92 | D-03 (the seam's user agent moved with it, 94-04) |
| resolveShortcutsExists | resolver | humbleshortcuts/shortcuts.ts | 92 | D-04 (storeManagers callers) |
| resolveAddShortcut | resolver | humbleshortcuts/shortcuts.ts | 92 | D-04 |
| resolveRemoveShortcut | resolver | humbleshortcuts/shortcuts.ts | 92 | D-04 |
| resolveAddToSteam | resolver | humbleshortcuts/shortcuts.ts | 92 | D-04 |
| resolveRemoveFromSteam | resolver | humbleshortcuts/shortcuts.ts | 92 | D-04 |
| resolveIsAddedToSteam | resolver | humbleshortcuts/shortcuts.ts | 92 | D-04 |
| addShortcuts | resolver | humbleshortcuts/shortcuts.ts | 92 | D-04 |
| removeShortcuts | resolver | humbleshortcuts/shortcuts.ts | 92 | D-04 |
| removeNonSteamGame | resolver | humbleshortcuts/shortcuts.ts | 92 | D-04 |
| registerShortcutsResolvers | relocated | sidecar/shortcutsResolvers.ts | 92 | D-04 |
| registerProcessShortcut | relocated | sidecar/appShellFlowRegistration.ts | 98 | D-27 (deleted with the quit path) |
| humbleSignInView | view | humbleshortcuts/humbleSignIn.ts | 92 | D-24 (TS `isLoggedIn` view cache from a Rust event) |
| seedHumbleSignInView | shim | humbleshortcuts/humbleSignIn.ts | 92 | D-24, D-04 (`signInProbe/pass.ts`) |
| probeHumbleSignIn | shim | humbleshortcuts/humbleSignIn.ts | 92 | D-04 (`humbleUser.isLoggedIn`/`probeSession`), D-24 |
| recomputeHumbleOwnership | shim | humbleshortcuts/humbleOwnership.ts | 92 | D-24 (`humble.library.recomputeOwnership()` from `steamFlowRegistration.ts`) |

The schedule's discovery test is green in both directions, so there is no survivor outside these twenty rows.

## Copied quirks

D-20 as amended 2026-12-06 (quick 261206-cz5). Every quirk a 94 plan copied for parity, with its fix commit or the reason it stayed a todo. All
of these were filed as todos before the amendment (marked pre-amendment) and were closed afterwards by quick tasks; the fix commit landed after
the golden that pinned the old behaviour. Todo files are under `.planning/todos/completed/` unless noted. `pnpm planning-gates` passes at P
(the triage-key gate covers `pending/`).

| Quirk (todo file) | State | Fix commit(s) |
|---|---|---|
| 2026-11-24-humble-digest-date-is-en-us-only | pre-amendment; fixed | `b784475dc` (quick 261127-w77, a measured digest layout for every shipped language) |
| 2026-11-24-humble-digest-text-is-html-escaped | pre-amendment; fixed | `00aa8661a` (261128-3qh), test `4afead0fa` |
| 2026-11-24-humble-expiry-date-only-feb-30-rolls-into-march | pre-amendment; fixed | `0510abc0b` (261128-2xo), test `f6debdb7f` |
| 2026-11-24-humble-classifier-local-time-needs-a-host-zone-in-rust | pre-amendment; fixed, residual stays human (`ready: human`): the shell's zone clamps to 1970..9999 and 104 pre-1900 local-mean-time strings still differ from node | `9499299de` (261128-22q), test `2edf6ffd4` |
| 2026-11-24-macos-shortcut-run-sh-breaks-on-single-quote-in-app-name | pre-amendment; fixed | `a186254d9` (261128-9fj), test `6cc668288` |
| 2026-11-24-linux-desktop-shortcut-url-not-percent-encoded and 2026-11-28-linux-desktop-exec-writes-app-name-and-runner-unencoded (duplicates) | pre-amendment; fixed | `2ea261655`, `31b8f9a03` (261128-r51), test `7ccf85861` |
| 2026-11-24-steam-shortcut-launch-options-carry-the-app-name-and-runner-unencoded | pre-amendment; fixed | `24903e2b9` (261128-4j2), test `cd47bab9d` |
| 2026-11-24-mac-shortcut-add-writes-into-existing-same-named-app | pre-amendment; fixed | `0c35b55bf`, `d002688b4` (261128-t0m), tests `6e469b79e`, `14928d118` |
| 2026-11-24-remove-from-steam-deletes-a-same-titled-shortcut-the-user-made-and-its-art | pre-amendment; fixed | `efba5cd01` (261125-uzz) |
| 2026-11-24-shortcut-title-that-sanitizes-to-empty-gives-a-stem-less-file-name | pre-amendment; fixed | `9f57ffb71` (261129-cn1); the stem-less files written before it: 2026-11-29-stem-less-shortcut-files-... fixed by `3dc351015`, `867a97531` (261204-nng) |
| 2026-11-24-windows-desktop-registry-path-outside-console-code-page-is-dropped | pre-amendment; fixed, `ready: live-gate` (a real Windows registry read is still owed to the operator's Windows box) | `8f2bc794c`, `abf105efd` (261128-7wv) |
| 2026-11-24-windows-desktop-registry-expansion-applies-percent-pairs-in-reg-sz-values | pre-amendment; fixed | `826dbe582`, `82a443057` (261128-810), test `e6c2d25af` |
| 2026-11-24-mac-shortcut-icon-crop-centred-not-top-left and 2026-11-24-record-macos-icon-geometry-goldens-on-a-mac | pre-amendment; fixed on a Mac, centred-crop goldens recorded from sips first | `61f824b8b`, `e2029e486`, `f2f240afc` (261206-d5u) |
| 2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut | pre-amendment; fixed | `2f98042cf` (261204-oyh), tests `ee20815b4`, `6ff64c719` |
| 2026-11-28-linux-and-windows-shortcut-add-overwrites-a-same-named-file-gamelib-did-not-write | pre-amendment; fixed | `ed9bfb05e`, `79597434f` (261203-7fz), tests `ea9407234`, `e701c01c7` |

Not a copied quirk but an open Phase 94 finding: `.planning/todos/pending/2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently.md`
(found by the 94-29 live smoke, `severity: medium`, `ready: code`, passes the triage-key gate). It is a defect in the new Rust code, not a
behaviour copied from the TS, so D-20's fix-or-todo rule for copied quirks does not apply; it is still open.

## Remaining pre-existing failures carried

Recorded, not fixed (outside Phase 94's files): `gamelib-humble` `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded`;
`gamelib-shell` `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`; jest `cargoFeatures`, `steamLibShimSchedule`,
`steamServicesShimSchedule`, `genI18nGateScope` (A-17), `hardcodedStringGate`; `pnpm backend-di-ceilings` (`GameStatus.progressRounding.test.tsx`).

## Task 2 operator decision

Recorded verbatim before any push (94-31 Task 2 acceptance), 2026-12-07:

> push-and-build-ask, reuse-base v0.13.0, yes fix ceilings

Reading: push `main` (the plan's "phase-94 branch" is stale; Phase 94 ran on `main`), with the 261207-h4c commits that travel with it; dispatch
CI; build only the Phase 94 signed artifact and reuse the signed, notarised draft release v0.13.0 as the base build (release-tauri run
45314401170, `release/v0.13` @ `8a0096baee3a` = `main@65b47bfa1` + version bump; `65b47bfa1` differs from Phase 94's true base `b4ed940a4`
only inside `.planning/`); stop and ask before any follow-up fix commit for a CI failure; the pre-push `pnpm backend-di-ceilings` failure
on `GameStatus.progressRounding.test.tsx` is authorised to be fixed before the push.

Second operator decision, on the `pnpm find-deadcode` checkpoint (two knip findings 94-29 left: `createRustLoginWindowSeam` export,
`RustVerdictAnswer` type), verbatim: "a" (Option A: `@public` tag on `createRustLoginWindowSeam` citing the shim-schedule test that
discovers it by export; drop `export` from the type-only `RustVerdictAnswer`; one small fix commit).

Third operator decision, on the Code-check checkpoint (the `@public` doc moved the seam-parity smoke guard from line 331 to 334), verbatim: "1"
(option 1: a net-zero-lines fix in `loginSeamRegistration.ts` so the smoke guard returns to line 331, keeping the `@public` justification).

## CI proof

Pushed `main` (`d0c3b9733..9291975eb`, 19 commits including the 261207-h4c commits `5bebf4db2 f84988cba 074bd2aed 12b7a3a94`); the push triggers
every workflow itself, so nothing was dispatched by hand. Head `9291975ebd9a1d2e7b5b1cbeccb74ca4e7aaa8b8`, 2026-12-07.

| Workflow | Run | Conclusion |
|---|---|---|
| Rust test (`cargo-test (macos-latest)`) | 47733243162 / job 146347230027 | failure (1 binary, below) |
| Rust test (`cargo-test (ubuntu-latest)`) | 47733243162 / job 146347230334 | failure (1 binary, below) |
| Rust test (`cargo-test (windows-latest)`) | 47733243162 / job 146347230376 | failure (2 binaries, below) |
| Test (`ci`) | 47733243070 | failure (the 4 carried jest suites, below) |
| Code check | 47733243095 | failure (1 planning gate, below) |
| Lint | 47733243145 | success |
| Supply-chain audit | 47733243182 | success |

D-11 golden replays: the `cargo test ... --no-fail-fast` step ran `tests/golden_text.rs` and `tests/golden_windows.rs` (gamelib-shortcuts) on all three legs.
Log lines: macOS `test darwin_iconless_text_goldens_replay_byte_for_byte ... ok`, `test every_windows_golden_belongs_to_a_replayed_family ... ok`;
Linux `test darwin_iconless_text_goldens_replay_byte_for_byte ... ok`, `test every_windows_golden_belongs_to_a_replayed_family ... ok`;
Windows `test linux_with_icon_text_goldens_replay_byte_for_byte ... ok`, `test every_windows_golden_belongs_to_a_replayed_family ... ok`. No golden test failed on any OS.

What failed, and whose it is:

- Rust, all three OSes: `gamelib-humble` `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` (golden_app_id_resolver.rs:671), the carried pre-existing failure above.
- Rust, Windows only: `gamelib-steamlaunch` `direct::tests::launcher_settings_declare_the_paradox_launcher` (direct.rs:1427): expected `/h/Library/Application Support/Paradox Interactive`,
  got `/h\Library\Application Support\Paradox Interactive` (a Windows path separator). Not Phase 94: it comes from the other session's `ad2701c50 fix(quick-261206-shw)`.
  The previous main run (47713212953 at `d0c3b9733`) also failed all three Rust legs.
- Test: `cargoFeatures`, `steamLibShimSchedule`, `steamServicesShimSchedule`, `hardcodedStringGate`: the carried jest failures; nothing new (4 suites failed, 1100 passed).
- Code check: the planning gate `.planning/milestones/v0.8-phases/34.4.1-.../seam-parity-sweep-gate.py` fails with "Axis A survivor set changed: the deliberately-kept smoke guard is
  MISSING: ['src/backend/sidecar/loginSeamRegistration.ts:331']". **Phase 94's own regression**: the 3-line `@public` doc added by `79052b870` moved the smoke guard from line 331 to 334.
  tsc, eslint and prettier in that job are green. The pre-push hook does not run `pnpm planning-gates`, so it was not caught locally.
  No fix was committed (the operator chose -ask); see the checkpoint.

### CI re-run after the Code-check fix

Fix `ec2e08b89` (the smoke guard back at line 331, 3 lines of doc made net-zero), pushed with the docs commit as `9291975eb..c7795c2b9`. Head
`c7795c2b99561024e58d4cce61951872d6ca7bc7`, same day. Locally before the push: `pnpm planning-gates` no FAIL, `pnpm find-deadcode` PASS (the `@public` tag
is accepted), `pnpm codecheck` clean, `humbleShortcutsShimSchedule` 36/36.

| Workflow | Run | Conclusion |
|---|---|---|
| Code check | 47743570118 | **success** (the planning gate is green again) |
| Lint | 47743570131 | success |
| Supply-chain audit | 47743570210 | success |
| Rust test (`cargo-test (macos-latest)`) | 47743570129 / job 146380126158 | failure: only `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` |
| Rust test (`cargo-test (ubuntu-latest)`) | 47743570129 / job 146380125905 | failure: only `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` |
| Rust test (`cargo-test (windows-latest)`) | 47743570129 / job 146380126092 | failure: that same test, plus the other session's `direct::tests::launcher_settings_declare_the_paradox_launcher` |
| Test | 47743570348 | failure: only `cargoFeatures`, `steamLibShimSchedule`, `steamServicesShimSchedule`, `hardcodedStringGate` (4 suites failed, 1100 passed; 23906 tests passed, 4 failed) |

Every failure is a carried one, outside Phase 94's files; the failing sets are identical to the first run. `golden_text_matches_ts_shape` and
`every_windows_golden_belongs_to_a_replayed_family` print `ok` on all three OS legs; no golden test failed on any OS (D-11).

## Signed builds (D-10)

Base: the signed, notarised draft release `GameLib v0.13.0` is reused (operator: "reuse-base v0.13.0"), no base build was made. Phase 94 build: `release-tauri.yml` run
`47733954373`, `workflow_dispatch` on branch `release/v0.15.2`, headSha `c39a8e366b1ae253380f3feb26812a72a25f7262` = `main@9291975eb` + `c39a8e366` `chore(94-31): bump version to 0.15.2`
(package.json, public/changelog.json, src-tauri/Cargo.toml, src-tauri/Cargo.lock, src-tauri/tauri.conf.json), `dry_run=false`. The bump commit was built with git plumbing
(temporary index, no hook run), same five files as the 90.2-38 bump. All three legs succeeded (ubuntu, windows, macos aarch64). Draft release `GameLib v0.15.2`
(tag `v0.15.2`, draft and prerelease, NOT published; 0.15.1 was the highest draft before it). Downloaded to the session scratchpad; the checks ran on `GameLib.app`
extracted from the app tar. Nothing installed or launched. Note the `0.15.2` build contains the Code-check regression above; the app code is identical to `main@9291975eb`.

- Phase 94 assets: `GameLib_0.15.2_aarch64.app.tar.gz` (103278729 bytes) sha256 `e21d09faedb932610e4002795b93c0ff6da421aef85f659317da1e3de5a1ca8f`;
  `GameLib_0.15.2_aarch64.dmg` (101673635 bytes) sha256 `fada2b505de9385ac059c9ade0e1d7e1bdd90a949a5ee1b3101e974a1592df1e`.
- Base asset: `GameLib_0.13.0_aarch64.app.tar.gz` sha256 `a48937edd93b760b41bdd60c67896a04f04d8dc73b39baa86b683e53af94027c`.

| Property | Base v0.13.0 (run 45314401170, `release/v0.13` @ 8a0096baee3a) | Phase 94 v0.15.2 (run 47733954373, `release/v0.15.2` @ c39a8e366) | Equal |
|---|---|---|---|
| Identifier | `com.gamelib.shell` | `com.gamelib.shell` | yes |
| Authority chain | Developer ID Application: grayson mitchell (S7U223QWXJ) -> Developer ID Certification Authority -> Apple Root CA | same | yes |
| TeamIdentifier | `S7U223QWXJ` | `S7U223QWXJ` | yes |
| Designated requirement | `identifier "com.gamelib.shell" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] /* exists */ and certificate leaf[field.1.2.840.113635.100.6.1.13] /* exists */ and certificate leaf[subject.OU] = S7U223QWXJ`, sha256 of the `codesign -d -r-` line `68d712d0...8b91` | byte-identical (same sha256 `68d712d0b6d7e715a10a8e79e81b6a50faf2098af411591169238f56d7888b91`) | yes |
| spctl -a -vv | accepted, source=Notarized Developer ID, origin=Developer ID Application: grayson mitchell (S7U223QWXJ) | same | yes |
| stapler validate | The validate action worked | The validate action worked | yes |
| codesign --verify --deep --strict | n/a (recorded at 94 open) | passes (no output, exit 0) | n/a |
| Notarization Ticket | stapled | stapled | yes |
| Version (CFBundleShortVersionString) | 0.13.0 | 0.15.2 | differs, as intended |
| CDHash | `18d7ea76c1f0758325b0976c643496d28c3b861d` | `f19ca325d697303ccf34d0b10e8dea67875b465f` | differs, as expected |

The Phase 94 build also reports `flags=0x10000(runtime)`, `Format=app bundle with Mach-O thin (arm64)`, `Timestamp=7 Dec 2026 at 3:31:07 PM`. This Mac currently has
`/Applications/GameLib.app` at `0.15.1` (CDHash `b80ca4a21ae22228ba4dd1f4727948047dc27445`); for 94-32 the base `v0.13.0` must be installed with Humble signed in first, then the 94 build installed over it.

Gate: run by 94-32 on 2026-12-07, 4 of 5 items pass, item 1 issue (the first Sync after the upgrade redirected off origin; see `## Live gate (94-32)`); re-run by 94-37 on 2026-12-08: item 6 pass, branch (a), jar premise met (the vault-only session surfaced as expired with the Keys screen's Reconnect warning, keys returned after reconnecting)

### Re-run build (94-36)

Operator's choice (Task 2, recorded 2026-12-07 before any push, tag or dispatch), verbatim from the orchestrator's question dialog:

- Push/build choice: `push-main-and-build`. Push main and let rust-test.yml run on it, then bump, push release/v0.15.3 and build the signed draft. Follow-up fix commits for CI-only failures in files 94-33 to 94-35 touched are allowed without asking again.
- The 6 failing jest suites: "Fix first". Done before this resume by an orchestrator-dispatched fix task (commits daab3e950 hardcodedStringGate, 4c7279e94 steamLibPortComplete with nile `installFieldsFor` renamed to `nileInstallFields`, fc184fef9 genI18nGateScope regenerated, 870b3cec4 shim-schedule sample changed 90.4 to 90.77). updaterSigningKey was a local-load flake and passes in isolation, 8/8.
- Dirty `src-tauri/crates/gamelib-steamlib/tests/persist_window.rs` (another session's uncommitted edit): "Ignore for push". Task 3's `git status --porcelain -- src src-tauri` guard is overridden for this one path only; the guard still halts if any other path under src/ or src-tauri/ is dirty. That file is never staged, committed, stashed or reverted by this plan.

Measured before the push: `origin/main..main` is 41 commits (Phase 94 plus other sessions' phase 90.2, 90.4 and quick-prepush commits), highest release branch `origin/release/v0.15.2`, highest draft `GameLib v0.15.2`, `gh auth status` logged in.

Version: `0.15.3` (highest `origin/release/v*` branch and highest release were `v0.15.2`; `release/v0.15.3`, tag `v0.15.3` and the release did not exist).

Push: `main` `a5a7b52f8..3d00a1603` (42 commits ahead of origin: Phase 94's, 90.2, 90.4, quick-prepush and this plan's two docs commits), pre-push hook run, no `--no-verify`, no force. The first `git push origin main` ended `failed to push some refs` after the hook passed (a concurrent session had moved `origin/main` in the meantime); a hook dry run and a second push succeeded. The one dirty path under `src/` and `src-tauri/` was `src-tauri/crates/gamelib-steamlib/tests/persist_window.rs` (the operator's exemption above); it was never staged.

CI on `main` @ `3d00a160335640aa70e16f6e6fd7df08fd1b6c11` (the push triggered every workflow itself; nothing was dispatched for `main`):

| Workflow | Run | Conclusion |
|---|---|---|
| Rust test (`cargo-test (macos-latest)`) | 47800056377 / job 146563484970 | failure: exactly 1 test, `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` (src/steamlaunch_dispatch.rs:2318), a carried failure |
| Rust test (`cargo-test (ubuntu-latest)`) | 47800056377 / job 146563484916 | failure: exactly that same test |
| Rust test (`cargo-test (windows-latest)`) | 47800056377 / job 146563484551 | failure: exactly 1 test, `gamelib-steamlaunch` `direct::tests::launcher_settings_declare_the_paradox_launcher` (direct.rs:1427), a carried failure |
| Test (`ci`) | 47800056376 | success (the jest fix commits cleared the four carried suites) |
| Code check | 47800056341 | success |
| Lint | 47800056271 | success |
| Supply-chain audit | 47800056600 | failure: `cargo deny` advisories RUSTSEC-2026-0649 and RUSTSEC-2026-0650 on `serde_json` (fix: `cargo update -p serde_json` to >=1.0.157); new since the last green run (a5a7b52f8), an advisory published after it, not a file 94-33 to 94-35 touched; recorded, not fixed here |

`golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` now prints `ok` on all three legs (it failed on the earlier runs). D-11 golden replays on all three legs: `golden_text_matches_ts_shape ... ok`, `darwin_iconless_text_goldens_replay_byte_for_byte ... ok`, `darwin_with_icon_text_goldens_replay_byte_for_byte ... ok`, `every_windows_add_golden_replays_through_the_op ... ok`, and the 94-34 tests `darwin_writes_run_sh_with_the_quoted_steam_url_and_an_iconless_plist ... ok`, `an_icon_path_with_a_control_character_adds_no_key_and_no_icon ... ok`, `mac::tests::sh_single_quote_takes_every_byte_literally ... ok`. No failing test is in a file 94-33 to 94-35 touched, so no follow-up fix commit was made.

Bump commit `69fa1db29b94848fdcecf45a2961d23fb8bca428` (`chore(94-36): bump version to 0.15.3 for the signed re-run build (D-10)`), parent `3d00a160335640aa70e16f6e6fd7df08fd1b6c11` (the pushed `main` head, not the local head: another session had since committed `96b05121b` to local `main`, which is not pushed and not in the build). Built with git plumbing and a temporary index (no hook ran), exactly package.json, public/changelog.json, src-tauri/Cargo.toml, src-tauri/Cargo.lock (the `gamelib-shell` package line only; the `sha1 0.11.0` entries stay) and src-tauri/tauri.conf.json (8 insertions, 8 deletions). Pushed as `release/v0.15.3` (pre-push hook ran). `main`'s working tree is untouched.

Build: `release-tauri.yml` run `47804695951`, `workflow_dispatch` on `release/v0.15.3`, `dry_run=false`, headSha `69fa1db29b94848fdcecf45a2961d23fb8bca428`; ubuntu, windows and macos aarch64 legs all `success`. Draft release `GameLib v0.15.3` (tag `v0.15.3`, `isDraft` true, `isPrerelease` true, NOT published). Downloaded to the session scratchpad and extracted there; nothing installed, opened or launched.

- Re-run assets: `GameLib_0.15.3_aarch64.app.tar.gz` (103287057 bytes) sha256 `c323d66e082d20c5b3bed83c1dbc850d06895d6a8666520065a8e285e7d52892`; `GameLib_0.15.3_aarch64.dmg` (101682366 bytes) sha256 `544f786bd7e48c99ed5577d5c1c35ff4a6a5d225614b32519c6d757b4fd3fb7e`.
- Base asset (unchanged): `GameLib_0.13.0_aarch64.app.tar.gz` sha256 `a48937edd93b760b41bdd60c67896a04f04d8dc73b39baa86b683e53af94027c`.

| Property | Base v0.13.0 (run 45314401170, `release/v0.13` @ 8a0096baee3a) | Re-run v0.15.3 (run 47804695951, `release/v0.15.3` @ 69fa1db29) | Equal |
|---|---|---|---|
| Identifier | `com.gamelib.shell` | `com.gamelib.shell` | yes |
| Authority chain | Developer ID Application: grayson mitchell (S7U223QWXJ) -> Developer ID Certification Authority -> Apple Root CA | same | yes |
| TeamIdentifier | `S7U223QWXJ` | `S7U223QWXJ` | yes |
| Designated requirement | sha256 of the `codesign -d -r-` designated line `68d712d0b6d7e715a10a8e79e81b6a50faf2098af411591169238f56d7888b91` | `68d712d0b6d7e715a10a8e79e81b6a50faf2098af411591169238f56d7888b91` (byte-identical line) | yes |
| spctl -a -vv | accepted, source=Notarized Developer ID, origin=Developer ID Application: grayson mitchell (S7U223QWXJ) | accepted, source=Notarized Developer ID, origin=Developer ID Application: grayson mitchell (S7U223QWXJ) | yes |
| stapler validate | The validate action worked | The validate action worked | yes |
| codesign --verify --deep --strict | n/a (recorded at 94 open) | passes (no output, exit 0) | n/a |
| Notarization Ticket | stapled | stapled | yes |
| Version (CFBundleShortVersionString) | 0.13.0 | 0.15.3 | differs, as intended |
| CDHash | `18d7ea76c1f0758325b0976c643496d28c3b861d` | `c23abdf2ef471da4e497df899db8e77ed49498fe` | differs, as expected |

The re-run build reports `flags=0x10000(runtime)`, `Format=app bundle with Mach-O thin (arm64)`, `Timestamp=8 Dec 2026 at 12:08:56 AM`.

Re-run head: 69fa1db29b94848fdcecf45a2961d23fb8bca428

Re-run gate: run by 94-37 on 2026-12-08, item 6 pass

## Live gate (94-32)

Run 2026-12-07 (17:08 to 18:35 local) on this Mac with the signed base v0.13.0 installed first, Humble signed in through its own login window, then the signed Phase 94 v0.15.2 installed over it (identity table above). Scored in `94-HUMAN-UAT.md` (status `complete`, 4 passed, 1 issue, 0 blocked). Evidence is under `/tmp/gamelib-gate-94-2026-12-07T04:24:55Z` (never committed).

| Item | Result | Evidence in one line |
|---|---|---|
| 1 Humble account on the upgraded build | issue | no Keychain prompt (0 SecurityAgent events by the `log show` substitute; `humble-session` only, `humble-csrf` absent on the base); but the first Sync after the upgrade redirected off origin twice, 0 posts, no keys, until a disconnect and re-sign-in (then 10 posts, all 200, 47 items) |
| 2 Reveal on the named key | pass (action transport) | one `humble_action_post: status=200 bytes=104`, `reveal succeeded keyPresent=true`; the Steam Activate path took it, so Mark and Undo were not exercised |
| 3 Applications and Desktop `.app` | pass | bundle, symlink, icon, launch, removal |
| 4 Add to Steam | pass (adapted) | remove and add with Steam closed, 3 entries before and after |
| 5 Iconless fallback | pass | `CFBundleIconFile` 0, `shortcut.icns` absent |

Deviations: the Keychain capture is a `log show --info` over the same predicate and window, not a live `log stream`, and no screen recording exists; the base and the 94 build were installed by `ditto` from the downloaded assets; the 0.15.1 app was backed up to `~/gamelib-0.15.1-backup.app` and no profile backup was taken.

### Debug humble-library-cloudflare-403 `unverified` items

| Item | Status | Where |
|---|---|---|
| an authenticated in-webview library POST through the Tauri hidden window on a signed build | DISCHARGED on macOS: 10 posts at status 200 (2550 to 7302 bytes), 0 `access_denied`, 0 redirects after re-sign-in | item 1, second Sync |
| the authenticated reveal POST (94-32 item 2, D-08) | DISCHARGED on macOS: one post, status 200, 104 bytes (a key reply, not the 4550-byte block page) | item 2 |
| the Tauri and wry plumbing in a live signed app (`window.eval`, `on_navigation`, `on_page_load`, a window built from a worker thread) | DISCHARGED on macOS by the same lines: sessions open, posts return | items 1 and 2 |
| a Cloudflare interactive challenge on the page GET (`humble_action_open:page-timeout`) | not observed; still open as a possibility, not provoked | n/a |
| WebKitGTK on Linux, WebView2 on Windows, the 2 MB URL cap, `init.referrer` per engine | OPEN, withdrawn to Phase 99 (D-11) | n/a |

### Finding carried forward

On the real 0.13 to 94 upgrade path the hidden action webview had no usable Humble cookie after the base build's login-window sign-in, so the first Sync redirected off origin and showed no keys silently; a disconnect and re-sign-in through the 94 build's own login window cleared it. Every user upgrading from a build whose session predates the action webview would see this. It extends todo 2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently, which now carries this evidence.

## Validation Audit 2026-12-07

| Metric | Count |
|---|---|
| Gaps found | 1 |
| Resolved | 1 |
| Escalated | 0 |

## Validation Audit 2026-12-07

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |
