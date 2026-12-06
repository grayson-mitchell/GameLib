# Phase 94 deferred items

## From 94-05 (found, not fixed: outside that plan's files)

- `.planning/milestones/v0.8-phases/34.4.1-tauri-embedded-browser-login-seam-replace-the-electron-webvi/seam-parity-sweep-gate.py`
  (run by `pnpm planning-gates`) fails with `Axis A site src/backend/sidecar/loginSeamRegistration.ts:331 matched none of
  the mechanical tiers ... AND has no SITE_PROFILES entry`. 94-04 moved the login-window seam into that new file; the
  gate needs a `SITE_PROFILES` entry (or the gate's file list updated) for the relocated site. Owner: whichever 94 plan
  next touches the login seam (94-17, 94-29 or 94-30 per the 94-04 summary), or a quick task.

  **Resolved 2026-11-24 (orchestrator, between 94-05 and 94-06):** the survivor set and the `SITE_PROFILES` entry
  now name `src/backend/sidecar/loginSeamRegistration.ts:331` (the same smoke guard, moved verbatim by 94-04), and
  `34.4.1-SEAM-PARITY-SWEEP.md` was regenerated with `--write`. `pnpm planning-gates` is 12/12 again.

## From 94-11 (found, not fixed: outside that plan's files)

- `src/backend/testUtils/humbleOracle/wireRecorder.ts` (94-06) trips two port-complete gates that run in the backend jest
  project: `humblePortComplete.test.ts` (`noRollbackFlag`: the file names `GAMELIB_HUMBLE_ORACLE`) and
  `infoPortComplete.test.ts` (`oraclePortComplete`: "no non-test file names the oracle recorder or harness", it exports
  `recordedCaseDir`). Both are red at `aa48ee062`, before 94-11, and nothing in 94-11 touches the file. Owner: whichever
  94 plan next edits the Humble oracle harness (94-10 consumes it) or removes it (94-30). The flag name is the 94-06
  forward-mode switch (`GAMELIB_HUMBLE_ORACLE=forward`, used only by 94-10), so the gate's text match needs either a
  rename or a scoped allowance there.
- `shortcutsFlows.test.ts` containment test (`knownFolder(desktop)` resolves under the real home) fails on the Windows
  host, as the Windows-local baseline note records; CI is ubuntu and passes it.

  **Resolved 2026-11-24 (orchestrator, after 94-11):** both gates fail on every OS, not only Windows. The forward-mode
  switch is renamed `GAMELIB_HUMBLE_ORACLE` -> `GAMELIB_ORACLE_HUMBLE` (it contained the `GAMELIB_HUMBLE` token the
  D-15 no-rollback-flag scan forbids), and the Humble recorder's `recordedCaseDir` -> `humbleRecordedCaseDir` (it
  collided with the 86 info oracle's retired identifier that `infoPortComplete` bans). 94-10-PLAN.md follows the
  rename. **For 94-10:** its `GAMELIB_HUMBLE_REDACT_*` variables also contain `GAMELIB_HUMBLE`; read them only from
  a file under `__tests__/` (the walk skips those), never from `testUtils/humbleOracle/*.ts`, or rename them.

## From 94-13 (found, not fixed: outside that plan's files)

- `src-tauri/src/info_dispatch.rs` `bundled_public_dir` joins `public` onto the app root in both a debug and a packaged
  build, but the sidecar's `publicDir` (and `steampoll_dispatch::app_root_and_asset_dir`) is `public` in dev and `build`
  packaged. The info crate's CrossOver cold-start snapshot is read from `InfoPaths.public_dir`, so a packaged build may
  look under `<root>/public` where the assets are under `<root>/build`. 94-13 loads the Humble catalog from the
  steampoll folder instead. Owner: a Phase 86 follow-up or a quick task; verify on a packaged build first.

## Found and fixed by the orchestrator after 94-22

- `src/backend/humble/__tests__/oracle/library.oracle.test.ts` had 8 cases red on every OS since 94-13: the
  tracer deleted the TS `humbleGetGiftedAt` / `humbleGetOwnershipOverrides` handles (the channels are native
  now), and the oracle's override and gift-link flows still read them through `env.ipc`, so each recorded
  `{threw: "no handler registered ..."}`. Fixed by recording the same step through `env.direct` under the same
  name, calling the library methods the deleted handles called (`getAllOwnershipOverrides`, `getAllGiftedAt`).
  No golden changed. All 17 Humble and shortcuts oracle suites pass (1558 tests, 28 skipped darwin-only).

## Found by the 94-10 operator HAR conversion (2026-12-03)

- Humble's REAL order page address is `/home/library/content/<id>`, not `/home/library/<gamekey>`. Observed in the
  operator's first real HAR: one GET of it with no query is the full order page load; `?_rsc` GETs of it are RSC
  navigation fetches; three `text/x-component` POSTs to it right after the page load are the server-action POSTs
  made on the order page (so the redeem server action's POST target, and the page the action id is discovered from,
  is that same address). The 94-10 converter and redaction now classify and redact it (canonical redacted form
  `/home/library/REDACTED`; the POSTs stay dropped).
- Not changed, outside 94-10: the TS `revealKey` in `src/backend/humble/adapter.ts` (`pagePath`) and plans 94-23 and
  94-26 assume `/home/library/<gamekey>`. 94-26's Rust reveal must use the observed address. Verify whether `<id>` is
  the order's gamekey when 94-10 Task 4 writes `NOTES.md`; if it is not, find which field of a library row carries it
  before building the reveal URL.

## Found by 94-23 (2026-12-07)

- `src-tauri/crates/gamelib-humble/tests/golden_app_id_resolver.rs`: `the_real_capture_check_runs_once_it_is_recorded` fails
  ("recorded/real exists: remove the #[ignore] on the_real_capture_sends_no_header_the_seam_does_not_pin and run it").
  It is a tripwire that fires once `tests/fixtures/recorded/real` exists, and 94-10 created that directory (commit
  `cf1ee60c4` and after). Not caused by 94-23 and not touched by it. Every other `gamelib-humble` test binary passes
  (lib 318, http_replay 21, golden_reads, golden_secrets, golden_alerts, state_roundtrip, vectors_*). Whoever owns the
  app-id resolver capture decides whether to un-ignore the real-capture test or move the tripwire.

## Found by 94-26 (2026-12-07)

- `cargo clippy --bin gamelib-shell -- -D warnings` fails with 12 errors in files 94-26 did not touch
  (`store_embed/state.rs` x2, `native_gamepad_shape.rs` (MSRV 1.82 item), `login_window/humble_open.rs` x2,
  `login_window/devtools.rs` x5, `login_window/humble_helpers.rs`, `shell_state.rs`): toolchain 1.99 lints against
  the 1.77.2 MSRV. None is in `humble_action_transport.rs`, `humble_dispatch.rs` or `humble_action.rs`. The
  crate's own `cargo clippy -p gamelib-humble --all-targets -- -D warnings` is clean.
- `cargo fmt -p gamelib-shell` reformats the generated `src-tauri/src/ipc_contract.rs` (about 1,400 lines of
  line wrapping). Never run it package-wide: format single files with `rustfmt --edition 2021 <file>`. 94-26 ran
  it once by mistake; the working-tree diff of `ipc_contract.rs` is that formatting only and is not committed.
- The reveal's order-page address is now `/home/library/content/<id>` (`adapter::redeem::key_page_path`), with
  `<id>` taken to be the library row's `id` (the gamekey the TypeScript used). The 94-10 HAR cannot say it is
  (`recorded/real/NOTES.md` item 21). A wrong id fails safe (no redeem action on the page, so a schema error
  and no post, no key consumed). 94-32 item 2 proves it live; if the page 404s or lacks the action, the field to
  try instead is the row's `contentId` or `productEntitlementId`, and `key_page_path` is the one place to change.

## Found during 94-27 (out of scope, not mine)

- `cargo test -p gamelib-humble --test golden_app_id_resolver` fails `the_real_capture_check_runs_once_it_is_recorded`
  at `tests/golden_app_id_resolver.rs:671`: `recorded/real` now exists (94-10's capture), so the test demands
  the `#[ignore = "pending: 94-10"]` on `the_real_capture_sends_no_header_the_seam_does_not_pin` be removed and
  that test run. 94-27 touches neither file; whoever owns the resolver goldens (94-10 / 94-24 follow-up) clears it.
- `cargo clippy --bin gamelib-shell -- -D warnings` (the plan's Task 1 verify) cannot be green on this tree: 12 findings sit in
  files 94-27 did not touch (`store_embed/state.rs`, `native_gamepad_shape.rs`, `login_window/humble_open.rs`,
  `login_window/humble_helpers.rs`, `login_window/devtools.rs`, `shell_state.rs`). None is in `humble_login.rs` or
  `humble_dispatch.rs`. 94-26 recorded the same.
