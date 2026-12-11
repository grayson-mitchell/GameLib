---
phase: "91"
slug: "epic-legendary-runner"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-11-28"
---

# Phase 91 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Derived from
> `91-RESEARCH.md` § Validation Architecture. Phase 91.1 shares this strategy (D-21); rows marked
> (91.1) land there.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` per crate (tokio test-util for time); TS Jest 29.7 (`pnpm exec jest`), oracle tests under `src/backend/__tests__/oracle/` |
| **Config file** | `jest.config.js`; crate `Cargo.toml` (`testing`/`harness` features) |
| **Quick run command** | `cd src-tauri && cargo test -p gamelib-legendary --lib` plus `pnpm exec jest --runTestsByPath <touched test>` |
| **Full suite command** | `cd src-tauri && cargo test -p gamelib-safety -p gamelib-testutil && cargo test -p gamelib-proc && cargo test -p gamelib-legendary -p gamelib-legendary-cli -p gamelib-launch -p gamelib-engine --no-fail-fast && cargo test --bin gamelib-shell`; then `pnpm codecheck`, `pnpm check:ipc-contract`, `pnpm planning-gates`, and the schedule/gate Jest tests |
| **Estimated runtime** | ~600 seconds (full); ~60 seconds (quick) |

---

## Sampling Rate

- **After every task commit:** the quick run command plus the single golden/Jest file the task touched
- **After every plan wave:** the full suite command (macOS locally; three-OS CI is owed, D-32b — nothing is pushed overnight)
- **Before `/gsd-verify-work`:** full suite green, `pnpm lint`, `pnpm find-deadcode` ratchet
- **Max feedback latency:** 120 seconds per task

---

## Per-Task Verification Map

| Behavior | Plan | Requirement | Test Type | Automated Command | File Exists | Status |
|----------|------|-------------|-----------|-------------------|-------------|--------|
| Parsers pass real redacted transcripts at three fragmentations (+ CRLF) | 91-06, 91-07, 91-11 | STO-01 / SC3 | unit + golden | `cargo test -p gamelib-legendary --features harness --test transcripts --test golden_progress --test golden_classify` | ✅ | ✅ green |
| Committed fixtures carry no identifier/token/email/home path (pattern and hash arms; the literal arm is manual) | 91-03 | STO-01 / SC3 | unit | `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryFixtureRedaction.test.ts` | ✅ | ✅ green |
| argv builder equals TS `commandToArgsArray` | 91-06, 91-11 | STO-01 | golden | `cargo test -p gamelib-legendary --features harness --test golden_argv` | ✅ | ✅ green |
| Library readers equal TS output | 91-08, 91-12, 91-13 | STO-01 | golden | `cargo test -p gamelib-legendary --features harness --test golden_library --test golden_library_runner` | ✅ | ✅ green |
| install/update/repair/uninstall/move/import/sync-saves flows | 91-09, 91-14, 91-15, 91-16 | STO-01 / SC1 | golden over scripted runner + stub binary | `cargo test -p gamelib-legendary --features harness --test golden_flows_install --test golden_flows_other --test golden_move --test flows_stub` plus `cargo test -p gamelib-launch --test move_install_real` | ✅ | ✅ green |
| Eight EOS ops + Windows/Linux enable/disable goldens | 91-10, 91-17 | STO-01 / SC2 / D-06 / D-28 | golden | `cargo test -p gamelib-legendary --features harness --test golden_eos --test eos_stub` | ✅ | ✅ green |
| Extra info / overrides / SDL replay | 91-10, 91-18 | STO-01 | golden over Replay fetch | `cargo test -p gamelib-legendary --features harness --test golden_extra` | ✅ | ✅ green |
| Epic status `major_outage` delta | 91-05 | STO-01 / D-27 | golden + `deltas.json` | `cargo test -p gamelib-launch --test utils_pieces every_golden_epic_status_case_replays` | ✅ | ✅ green |
| Watcher / in-flight work holds a Registrant, exits in budget | 91-13, 91-14 | STO-01 / D-17 | unit + proc harness | `cargo test -p gamelib-legendary --features harness --test shutdown_stub --test shutdown_install_stub` and `cargo test -p gamelib-proc` | ✅ | ✅ green |
| Shim / mirror / native-channel schedule rows | 91-19, 91-20 | STO-01 / D-12 | Jest + shell unit | `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryShimSchedule.test.ts src/backend/legendaryrust/__tests__/flows.shims.test.ts src/backend/__tests__/legendaryChannelParity.test.ts src/backend/storeManagers/legendary/__tests__/installShimCutover.test.ts` and `cargo test --bin gamelib-shell legendary` | ✅ | ✅ green |
| IPC contract and snapshot | 91-19, 91-20 | STO-01 | gate | `pnpm check:ipc-contract` | ✅ | ✅ green |
| Sign-out sequence golden (91.1) | 91.1 | STO-01 / D-10 | golden | `cargo test -p gamelib-legendary --test golden_logout` | ❌ W0 | ⬜ pending |
| Launch argv/env matrix (91.1) | 91.1 | STO-01 / SC2 | golden | `cargo test -p gamelib-legendary --test golden_launch` | ❌ W0 | ⬜ pending |
| `game_settings` merge equals `GameConfig.getSettings()` (91.1) | 91.1 | STO-01 / D-24 | golden | `cargo test -p gamelib-engine --test golden_game_settings` | ❌ W0 | ⬜ pending |
| Hook router overrides every `ManagerHooks` op (91.1) | 91.1 | STO-01 | unit | `cargo test --bin gamelib-shell legendary_hooks` | ❌ W0 | ⬜ pending |
| TS and registrations deleted; survivors exist (91.1) | 91.1 | STO-01 / SC4 | Jest gate | `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryPortComplete.test.ts` | ❌ W0 | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [x] `src-tauri/crates/gamelib-legendary/` and `gamelib-legendary-cli/` scaffold (dispatch, OPS, stub binary under `harness`): `gamelib-legendary/src/lib.rs`, `gamelib-legendary-cli/src/main.rs`, `src/bin/legendary_stub.rs` exist (`test -e`, 91-22)
- [x] Transcript fixtures with `meta.json`, the redaction tool, and the `fixture_leak` test: `tests/fixtures/transcripts`, `meta/legendaryRedact.ts`, `legendaryFixtureRedaction.test.ts` exist (`test -e`, 91-22)
- [x] TS oracle harness for legendary (argv, library, flows, eos, extra-info; user/launch in 91.1) with `MANIFEST.json` floors and vacuous-pass guards, recorded under `createFakeHomeProfile()` (named real-profile arm for captures only): `src/backend/testUtils/legendaryOracle/harness.ts` exists (`test -e`, 91-22); the user and launch arms are 91.1
- [x] `91-HUMAN-UAT.md` with the Structural Reachability Review: exists (`test -e`, 91-22)
- [ ] `legendaryPortComplete.test.ts` (91.1)
- [ ] Rust `game_settings` golden (91.1)

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Sign in, library, install/update/repair/move/uninstall on a signed build | STO-01 / SC1 | Real Epic account + signed app | `91-HUMAN-UAT.md` (run end of 91.1) |
| EOS overlay install, update check, remove on macOS | STO-01 / SC2 | Live overlay | `91-HUMAN-UAT.md` |
| Network-off capture and the title pick | STO-01 / SC3 | Operator network toggle | `91-HUMAN-UAT.md` (off → act → on → report) |
| Three-OS CI legs green | STO-01 | Nothing pushed overnight (D-32b) | Push branch, watch CI |
| Redaction literal arm (display name, email, account id) | STO-01 / SC3 | The identifiers exist only on the capture machine; without them the test runs only the pattern and hash arms | On the capture machine, run `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryFixtureRedaction.test.ts` with the literals supplied in the environment; the literal arm must scan files > 0 and find nothing |
| Windows host check: robocopy move, registry per-game overlay toggle, Game Job kill | STO-01 / D-05 / D-19 | Windows output and process-tree behaviour are replayed from Mac captures with rewritten paths (D-05) | Phase 99: run the Rust move, EOS overlay enable/disable and kill paths against real legendary on a Windows host and compare with the goldens |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies (91-01..91-22: each PLAN's task count equals its `<automated>` count, 91-22)
- [x] Sampling continuity: no 3 consecutive tasks without automated verify (follows from the box above)
- [x] Wave 0 covers all MISSING references (every Phase 91 row's targets ran green in 91-22)
- [x] No watch-mode flags (0 across 91-01..91-22 PLANs, 91-22)
- [x] Feedback latency < 120s (quick command 0.13 s warm, 91-22)
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** approved 2026-12-03 for the Phase 91 rows (91-22, results in 91-22-SUMMARY.md); the (91.1) rows and Manual-Only rows are outside this approval

## Validation Audit 2026-12-03

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |


## Signed builds (91.2)

Release branch: release/v0.15.4

- Head: 9860aa25c062e6e5c5b9765f97000f8226178739 (`1a9c98e22e`, the head the 91.2 end CI proof in 91.2-VALIDATION.md "## CI proof (91.2 end)" covers, plus the one bump commit `9860aa25c0` over package.json, public/changelog.json (tag_name, name, html_url, body heading), src-tauri/Cargo.toml, src-tauri/Cargo.lock and src-tauri/tauri.conf.json). The branch was cut from `1a9c98e22e`, not from the local tip of main, which by then carried another session's unpushed commits that no CI had read. main stays at 0.11.0. The changelog version gate (`meta/__tests__/changelogVersionGate.test.ts`, 7 of 7) and `npx prettier --check package.json public/changelog.json src-tauri/tauri.conf.json` passed on the bump before the push.
- Approval: the operator's advance OK of 2026-12-09 (relayed in the 91.2 plan revision), which covers one dispatch for this build and one for a D-39 gap-closure rebuild; the plan's Task 2 checkpoint carries `auto_select="dispatch"` and the unattended run resolved it as "dispatch" (the version, head and the five bump files were logged first). No live OK was given for this run. This is the first of the two pre-approved dispatches; nothing was published or tagged.
- Dispatch: `gh workflow run release-tauri.yml --ref release/v0.15.4 -f dry_run=false`, once: run https://github.com/grayson-mitchell/GameLib/actions/runs/48619101560, success on all three legs (ubuntu-22.04 x86_64-unknown-linux-gnu, windows-latest x86_64-pc-windows-msvc, macos-latest aarch64-apple-darwin). Runs dispatched: 1; `gh run list --workflow release-tauri.yml --branch release/v0.15.4 --json databaseId -q length` = 1.
- Draft: `v0.15.4` "GameLib v0.15.4" (draft, prerelease flag set as on the earlier drafts), target 9860aa25c062e6e5c5b9765f97000f8226178739, https://github.com/grayson-mitchell/GameLib/releases/tag/untagged-09a6735eb92f80d36357. Not published, no tag.
- Assets: `GameLib_0.15.4_aarch64.app.tar.gz` (+ `.sig`), `GameLib_0.15.4_aarch64.dmg`, `GameLib_0.15.4_amd64.AppImage` (+ `.sig`), `GameLib_0.15.4_x64-setup.exe` (+ `.sig`), `latest.json`
- `gh release list` before (18 lines) and after (19 lines) differs by exactly one line, the new `GameLib v0.15.4 Draft v0.15.4`. No existing draft was touched.

Identity of the extracted `GameLib.app` from the aarch64 app tar (downloaded into its own new empty scratchpad directory and extracted there; nothing installed, opened or launched; the check script lives outside it), compared with the installed v0.15.3 at /Applications/GameLib.app:

| Check | v0.15.4 (draft) | v0.15.3 (installed base) |
|-------|-----------------|--------------------------|
| CFBundleShortVersionString | 0.15.4 | 0.15.3 |
| Identifier | com.gamelib.shell | com.gamelib.shell |
| Authority | Developer ID Application: grayson mitchell (S7U223QWXJ), Developer ID Certification Authority, Apple Root CA | same |
| TeamIdentifier | S7U223QWXJ | S7U223QWXJ |
| CDHash | 9c39550ee6ca814b239f5777c4c98bff75afec3d | c23abdf2ef471da4e497df899db8e77ed49498fe |
| Hardened runtime | flags=0x10000(runtime) | flags=0x10000(runtime) |
| `codesign --verify --deep --strict` | exit 0 | exit 0 |
| `designated =>` line sha256 (`codesign -d -r- \| grep '^designated' \| shasum -a 256`) | 68d712d0b6d7e715a10a8e79e81b6a50faf2098af411591169238f56d7888b91 | 68d712d0b6d7e715a10a8e79e81b6a50faf2098af411591169238f56d7888b91 |
| `spctl -a -vv` | accepted, source=Notarized Developer ID | accepted, source=Notarized Developer ID |
| `xcrun stapler validate` (app) | The validate action worked | The validate action worked |
| `steamlaunch_play` in `Contents/MacOS/gamelib-shell` | present (2) | present (2) |

Every row that must match does (Identifier, Authority chain, TeamIdentifier, designated requirement); the CDHash and version differ, as they must for a different build.

The `.dmg` itself carries no stapled ticket (`stapler validate` exit 65, `spctl -t open` "Unnotarized Developer ID"), measured on `GameLib_0.15.4_aarch64.dmg` the same way as for v0.15.0 in 90.2. That is how the pipeline has always shipped the dmg, not a regression; the app inside is notarized and stapled.

### v0.15.5 (D-39 gap-closure rebuild, plan 91.2-32)

v0.15.4 failed gate item 1 at launch 1 (no Epic titles: a null `manifest_path` refused the library snapshot, Rust legendary ops
found no runner binary, the boot refresh was skipped as Epic offline). Plan 91.2-32 fixed the causes (`8e72dc74a3`,
`4d378abff4`, `2bb4a5a084`; test fixes `db0b192fdf`, and `7b3be33a17` after the dispatch). This is the second of the two
pre-approved dispatches; no third build is approved.

- Release branch `release/v0.15.5`, head `0f670e6eb31d27ae8f6a202f7c6e432a4cb3ce1d` (`0f670e6eb3`, main `db0b192fdf` plus one bump commit).
- Dispatch: run 48733713075, success on all three legs. Draft `v0.15.5`, not published, no tag.
- CI on `db0b192fdf`: Test and Code check green. Rust test red only on the steamlaunch delete-route carve-out (three OS), the
  Paradox Windows carve-out, and `bundled_bin` on Windows (a test-only Debug-escaping bug, fixed in `7b3be33a17`, not yet
  pushed). Supply-chain red only on RUSTSEC-2026-0649, -0650 and -0659. Lint red only on `backend-di-ceilings` for another
  session's `src/backend/storeManagers/steam/bridge/__tests__/bridgeSessionEnd.test.ts` (quick-261211-9uv), not 91.2.

| Check | v0.15.5 (installed at /Applications/GameLib.app, read 2026-12-11) | v0.15.4 | v0.15.3 (base) |
|-------|------------------------------------------|---------|----------------|
| CFBundleShortVersionString | 0.15.5 | 0.15.4 | 0.15.3 |
| Identifier | com.gamelib.shell | same | same |
| Authority | Developer ID Application: grayson mitchell (S7U223QWXJ), Developer ID Certification Authority, Apple Root CA | same | same |
| TeamIdentifier | S7U223QWXJ | S7U223QWXJ | S7U223QWXJ |
| CDHash | 8d8c645cd2894eb575d73060e686a78bb4781ff3 | 9c39550ee6ca814b239f5777c4c98bff75afec3d | c23abdf2ef471da4e497df899db8e77ed49498fe |
| `designated =>` line sha256 | 68d712d0b6d7e715a10a8e79e81b6a50faf2098af411591169238f56d7888b91 | same | same |
| `spctl -a -vv` | accepted, source=Notarized Developer ID | same | same |
| `xcrun stapler validate` (app) | The validate action worked | same | same |
| dmg sha256 | 936a10d7fe3c75ad0085cbf7c4b572365a1feec985894df32b93a3006e04cacd | 05c9447b84c5bdd83f054f84b5beb73ce37126b6de0d6a705b36a205c3c2fa54 | n/a |

Gate (91.2-26, 2026-12-11): v0.15.4 ran item 1 once (launch 1) and failed it; v0.15.5 was installed over v0.15.4 by `ditto`
and ran items 1 to 4 (launches 2 and 3), then item 3's launch re-run (launch 4) and N1's last uninstall (launch 5). First
score on v0.15.5: items 2 and 4 pass, items 1 and 3 are issues (item 1: the D-53 `isLoggedIn` and `getEpicGamesStatus`
native-path lines are absent because no caller invokes those channels; item 3: N1 was not launched after Verify or Move). The
operator chose option A for both: rows D3 and D5 amended to IMPOSSIBLE and item 1 re-scored pass; item 3's launches re-run and
scored pass. Items 5 and 6 passed with no build. All six pass; STO-01 is Complete. Detail: `91-HUMAN-UAT.md` and
`91.2-VALIDATION.md` "## Gate (91.2)".
