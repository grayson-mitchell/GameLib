---
phase: quick-261204-vzf
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json
  - src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs
  - src-tauri/src/steamsvc_dispatch.rs
  - src/common/types/ipc/nativeChannels.json
  - src/common/types/ipc/ipcSchemaSnapshot.json
  - src/common/types/ipc/native.ts
  - src/frontend/screens/Game/GamePage/components/SteamClientSetup.tsx
  - src/frontend/screens/Game/GamePage/components/__tests__/SteamClientSetup.waitingDialog.test.tsx
  - src/backend/storeManagers/steam/clientReadyReply.ts
  - src/backend/storeManagers/steam/__tests__/clientReadyReply.test.ts
  - src/backend/storeManagers/steam/__tests__/games.test.ts
  - src/frontend/state/__tests__/InstallGameModal.test.ts
  - src/frontend/screens/ConsoleMode/InstallOverlay/__tests__/consoleSteamTarget.test.ts
  - .planning/todos/completed/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md
files_deleted:
  - .planning/todos/pending/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md
autonomous: true
requirements: ["quick:261204-vzf"]

estimate:
  # T1 tracer 55k (deltas.json + the replay's third delta kind, the producer, its unit test, the gamelib-shell
  # handler test and a gamelib-shell test compile; two commits) + T2 30k (wire contract, generator, the waiting
  # dialog and its test) + T3 35k (normalizer + new unit test, three test files, todo move + Resolution).
  # estimate-calibration 2026-12-04: factor 1, 0 samples, confidence low.
  tokens: 120000
  raw_tokens: 120000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A non-numeric appId (\"\", \"abc\", \"220; rm -rf\", \"../220\", \"-1\", \"22\\n0\", fullwidth \"２２０\") answers {status: 'invalid-app-id', ready: false, error: 'Invalid appId: \"<id>\"'} from ClientSetup::ensure_steam_client_ready, still with no steamClientSetupRequired emit and no file-system probe (D-01, T-21-05)"
    - "Both native entry points carry it: the native steamClientSetupRecheck handler answers status invalid-app-id for \"abc\", and every numeric case (needs-install, needs-launch, ready, guided) replays exactly as before"
    - "The golden changes in its own commit, before the producer: client_setup/deltas.json documents client_setup--non-numeric-appid under quick 261204-vzf, the replay derives the new expectation from the recording by one rule, and the recorded case file is byte-identical to HEAD 9a5a31b07 (D-02)"
    - "readClientReady passes invalid-app-id through instead of folding it into needs-install, and both install paths (the steam:// hand-off and the native depot download) end an install as an error for it, with or without an error text, never as deferredToSetup (D-03)"
    - "A reader that branches on status alone takes no setup route for a bad id: steamClientSetupCause answers undefined for invalid-app-id with or without an error (desktop degrade dialog, Console Mode library-missing card), and the SteamClientSetup waiting dialog neither changes its copy nor dispatches an install on it (D-04)"
    - "native.ts, nativeChannels.json and the regenerated ipcSchemaSnapshot.json all name the four statuses, and pnpm check:ipc-contract passes"
    - "The todo sits in .planning/todos/completed/ with its frontmatter byte-for-byte and a `## Resolution (quick 261204-vzf, 2026-12-04)` section; nothing is left in pending/ under its name"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamsvc/src/client_setup.rs"
      provides: "the numeric guard answering invalid-app-id"
      contains: "\"invalid-app-id\""
    - path: "src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs"
      provides: "INVALID_APP_ID_DELTAS and the rule invalid_app_id_has_its_own_status, applied to every case"
      contains: "INVALID_APP_ID_DELTAS"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json"
      provides: "the recorded delta for client_setup--non-numeric-appid"
      contains: "261204-vzf"
    - path: "src/backend/storeManagers/steam/clientReadyReply.ts"
      provides: "ClientReadyReply status union with invalid-app-id; the normalizer keeps it"
      contains: "'invalid-app-id'"
    - path: "src/backend/storeManagers/steam/__tests__/clientReadyReply.test.ts"
      provides: "unit tests of readClientReady"
      contains: "invalid-app-id"
    - path: "src/common/types/ipc/native.ts"
      provides: "steamClientSetupRecheck's reply type"
      contains: "'invalid-app-id'"
  key_links:
    - from: "src-tauri/crates/gamelib-steamsvc/src/client_setup.rs ensure_steam_client_ready"
      to: "src-tauri/src/steamsvc_dispatch.rs steam_client_setup_recheck and rpc_steamsvc_ensure_client_ready"
      via: "Services::ensure_client_ready -> EnsureReply::to_wire"
      pattern: "ensure_client_ready"
    - from: "src/backend/storeManagers/steam/clientReadyReply.ts readClientReady"
      to: "gameInstall.ts (~393) and gameInstallDepot.ts (~184)"
      via: "the status/error branch that defers only for needs-install / needs-launch with no error"
      pattern: "readClientReady"
    - from: "src/common/types/ipc/native.ts steamClientSetupRecheck"
      to: "InstallGameModal.ts steamClientSetupCause (-> consoleSteamTarget.ts) and SteamClientSetup.tsx poll"
      via: "window.api.steamClientSetupRecheck"
      pattern: "steamClientSetupRecheck"
---

<objective>
Fix the todo `.planning/todos/pending/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md`: a
non-numeric appId answers `{status: 'needs-install', ready: false, error: 'Invalid appId: "..."'}`, so a caller that
branches on `status` alone opens the guided-install flow for a bad id. The todo's "If it ever matters" section is the
fix, and this plan carries it out.

**Decisions (planner, from the todo; there is no CONTEXT.md for a quick task).**

- **D-01**: a distinct status word, `invalid-app-id`, for an appId that fails the `^\d+$` guard. `ready` stays false.
  The `error` text stays exactly `Invalid appId: "<id>"` (the install paths show it as the install error). The guard
  still runs first, emits nothing and probes nothing (T-21-05). The `log::warn!` line is unchanged.
- **D-02**: the golden changes in a **separate, recorded step**, which is the todo's condition. The TypeScript oracle
  retired its runs in 90-17 (`steamSvcClientSetup.oracle.test.ts`: "to re-record, restore this file from the commit
  before 90-17"), so the case cannot be re-recorded and its file is never hand-edited. The repo's mechanism for
  this is a documented delta (quick 261203-7fy and 261203-qas, same family): one entry in
  `client_setup/deltas.json`, plus one rule in the Rust replay that derives the expectation from the recording.
  It is committed on its own, RED, before the producer changes.
- **D-03, the todo's precondition ("once every consumer is native")**, was verified while planning at HEAD
  9a5a31b07. `src/backend/storeManagers/steam/clientSetup.ts` is gone (90-17), so the Rust `ClientSetup` is the
  only producer. Its readers:
  - the rustInvoke `steamsvc_ensure_client_ready` -> `steamsvcShims.steamsvcEnsureClientReady` ->
    `readClientReady`, read by `gameInstall.ts:393` (the steam:// hand-off) and `gameInstallDepot.ts:184` (the
    native depot download);
  - the native `steamClientSetupRecheck` channel (90-15), read by `InstallGameModal.ts` `steamClientSetupCause`
    (which `consoleSteamTarget.ts:122` reuses) and by the `SteamClientSetup.tsx` poll.

  The normalizer `readClientReady` folds any unknown status into `needs-install`, so it must learn the new word.
  Without that it would fold the fix away on the backend path.
- **D-04 (discretion)**: every reader keeps its existing `error`-first guard. `readClientReady`'s own fallback for
  a transport failure or a malformed reply still answers `needs-install` with an `error`. Both of its callers check
  `error` first, and the module is deleted with them in Phase 90.1, so that fallback is out of scope; record it as a
  residual in the Resolution. `gameInstall.ts`, `gameInstallDepot.ts` and `InstallGameModal.ts` need no code change.
  They defer only for `needs-install`/`needs-launch` with no `error`, so `invalid-app-id` already lands on their
  error or fail-open branch. The new tests pin that. `SteamClientSetup.tsx` must change, because widening the
  native type breaks its `setLiveStatus(result.status)`.

Purpose: with a distinct status, a status-only reader cannot raise the guided-install consent for an id that is
not a Steam appId.
Output: one status word from producer to every reader, one recorded golden delta, and the todo closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md

<interfaces>
Extracted while planning (HEAD 9a5a31b07). Use these and do not re-explore.

gamelib-steamsvc `src/client_setup.rs`:
- Module doc lines 9-12 say a non-numeric appId "answers `needs-install` with the TS error text, emits nothing and probes nothing (T-21-05)".
- `pub struct EnsureReply { pub status: &'static str, pub ready: bool, pub error: Option<String> }` (~103), doc "`ready`, `needs-install` or `needs-launch`."; `fn of(status)` sets `ready: status == "ready"`; `to_wire()` adds `error` only when Some.
- `pub fn ensure_steam_client_ready(&self, app_id: &str) -> EnsureReply` (~246): the guard (`app_id.is_empty() || !all ascii digits`) builds `EnsureReply { status: "needs-install", ready: false, error: Some(format!("Invalid appId: \"{app_id}\"")) }` at ~251-255.
- Unit test `a_non_numeric_app_id_never_reaches_a_probe_or_an_emit` (~640-665) asserts `reply.status == "needs-install"` for seven ids, plus zero probes and zero emits.
- `services.rs:166` `Services::ensure_client_ready` just forwards (doc `{status, ready, error?}`; no change).

gamelib-steamsvc `tests/golden_client_setup.rs` (582 lines):
- Module doc 1-32 describes the two existing delta kinds (twins, quick 261203-7fy; error percent, quick 261203-qas).
- `const DELTA_TWINS` (~124), `const ERROR_PERCENT_DELTAS: &[&str] = &["client_setup--guided-download-fails"]` (~138), `fn error_frame_keeps_last_percent(case: &Case) -> Case` (~145, the analog to copy: it clones the case and mutates `derived.value["steps"]` in place), `fn replayed_case(case, all) -> Case` (~175; every return currently ends in `error_frame_keeps_last_percent(..)`).
- `replay()` compares `setup.ensure_steam_client_ready(app_id).to_wire()` against `step.result()` (~352-369) and reports `"{id} step {index}: the reply was {result}, the recording says {..}"`.
- Test `the_documented_deltas_are_exactly_those_this_replay_treats_differently` (~460-582): builds `twins` and `error_percent` sets, asserts disjoint and `documented == twins ∪ error_percent`, maps each key's reason to quick `261203-7fy` (twins) else `261203-qas`, requires reason length > 150 and no `/Users/`, then checks each kind's derivation (the error-percent block at ~534-581 is the analog for "only one field moves").
- `tests/common/mod.rs`: `Case { pub id: String, pub value: Value }` (Clone), `Step { pub value: Value }` with `op()`, `input()`, `result()`, `emits()`, `outcomes()`; `load_family`, `GOLDEN_ROOT`, `report`.

Golden `client_setup--non-numeric-appid.json`: platform darwin, five `ensureSteamClientReady` steps (appId `""`, `abc`, `220; rm -rf`, `../220`, `-1`). Each `result` is `{status: "needs-install", ready: false, error: "Invalid appId: \"<id>\""}` with empty `emits`/`outcomes`/`rust`/`keyring`. No other case's result carries an `Invalid appId` error.

`client_setup/deltas.json`: one JSON object, 2-space indent, one line per key, keys today `client_setup--guided-darwin-already-downloaded`, `client_setup--guided-win32-already-downloaded`, `client_setup--guided-download-fails`; ends `"\n}\n`. Each reason names its quick and ends "...so this case is never re-recorded and this delta is its record." `client_setup--non-numeric-appid` sorts after every existing key, so it goes last.

gamelib-shell `src/steamsvc_dispatch.rs`:
- `rpc_steamsvc_ensure_client_ready` (~916) and `steam_client_setup_recheck` (~1291): both return `svc.ensure_client_ready(..).to_wire()`. No code change.
- Test `the_client_setup_channels_answer_the_recorded_payloads` (~2720-2741): asserts `call(steam_client_setup_recheck, vec![json!("abc")])` equals `Ok(json!({"status": "needs-install", "ready": false, "error": "Invalid appId: \"abc\""}))`; comment at ~2725 "golden/client_setup: a non-numeric appId is refused before any probe; ...".

TypeScript:
- `src/common/types/ipc/native.ts:320-324`: `steamClientSetupRecheck: (appId: string) => Promise<{ status: 'ready' | 'needs-install' | 'needs-launch'; ready: boolean; error?: string }>`.
- `src/common/types/ipc/nativeChannels.json:2265`: `"returns": "{ status: 'ready' | 'needs-install' | 'needs-launch', ready: boolean, error?: string }"`. `ipcSchemaSnapshot.json:6852` holds the same string and is generated by `pnpm gen:ipc-contract` (meta/genIpcContract.ts). `pnpm check:ipc-contract` regenerates in memory and fails on any difference. `src-tauri/src/ipc_contract.rs` holds no returns text (0 matches for needs-launch), so the generator should not change it.
- `src/backend/storeManagers/steam/clientReadyReply.ts` (51 lines): `ClientReadyReply.status: 'ready' | 'needs-install' | 'needs-launch'`. The `error` doc reads "A real error (a non-numeric appId, a failed check)". `UNUSABLE_REPLY = 'The Steam client check returned an unusable reply'` is not exported. `readClientReady` behaves as follows:
  - a reject, a non-object or a non-boolean `ready` -> `needs-install` + UNUSABLE;
  - `ready` true -> `{status:'ready', ready:true}`;
  - a status other than needs-install/needs-launch -> `needs-install` with the reply's error or UNUSABLE;
  - otherwise `{status, ready:false, ...error-if-string}`.
  No test file exists for it today.
- `gameInstall.ts:393-412` and `gameInstallDepot.ts:194-216`: `if (!clientReady.ready) { if (clientReady.error === undefined && (status === 'needs-install' || status === 'needs-launch')) return {status:'done', deferredToSetup:true}; return {status:'error', error: clientReady.error ?? \`Steam client not ready for appId ${appId}\`} }`.
- `InstallGameModal.ts:247-262` `steamClientSetupCause`: undefined unless `ready === false && error === undefined`, then needs-install -> 'install', needs-launch -> 'launch-once', else undefined.
- `SteamClientSetup.tsx`: `const [liveStatus, setLiveStatus] = useState<'needs-install' | 'needs-launch'>()` (~64). The poll's then-handler (~131-150) is `if (cancelled) return; if (result.status !== 'ready') { setLiveStatus(result.status); return }` and then it clears the poll, dispatches `installSteamGame` and calls `close()`. `waitingStatus` (~207) falls back to the store reason.

Tests that model the bad-id reply today (each passes at HEAD on this Windows machine, measured):
- `games.test.ts:4744` `quick 261027-tot: a not-ready result that carries an error (non-numeric appId, T-21-05) is still an error, not a deferral` (native path, `isSteamNativeInstallEnabled` true; mock `{status:'needs-install', ready:false, error:'Invalid appId: "../x"'}`). Steam:// path siblings: `D-UAT-19` tests at ~4388-4420 (the `'boom'` error test at ~4408 stays as it is). Mocks: `steamsvcEnsureClientReady as jest.Mock`, `shellOpenExternal`, `startInstallPollingSpy`, `downloadSteamDepots`, `APP_ID`, `steamTestDeps`.
- `InstallGameModal.test.ts:430-442` `U5: D-UAT-15 library-missing + an error verdict is not a setup precondition -> degrade dialog opens` (helpers `armMissingLibrary`, `steamClientSetupRecheckMock`, `startSteamQuickInstall('570', makeGameInfo())`).
- `consoleSteamTarget.test.ts:532-555` `A12 (261102-pgy): %s keeps the existing library-missing card, no clientSetup`, an `it.each` of three rows; the row `'a recheck carrying an error'` mocks `{status:'needs-install', ready:false, error:'Invalid appId'}`.
- `SteamClientSetup.waitingDialog.test.tsx:480-493` `L3 a REJECTED recheck keeps the last known copy ...` is the analog for a new L6 (helpers `openInstallWaiting`, `flush`, `bodyText(reinvoke())`, `LAUNCH_ONCE`, `mockRecheck`, `mockInstallSteamGame`, `mockClose`, fake timers, poll 3000 ms).

Measured baselines (Windows, HEAD 9a5a31b07):
- `SteamClientSetup.waitingDialog.test.tsx` 14 passed; `InstallGameModal.test.ts` 54 passed; `consoleSteamTarget.test.ts` 98 passed; `steamSvcClientSetup.oracle.test.ts` 3 passed.
- `games.test.ts` filtered with `-t "261204-vzf|D-UAT-19|261027-tot: (steamsvcEnsureClientReady|a not-ready result)"`: 7 passed, 767 skipped.
- Unrelated and pre-existing on Windows: `games.test.ts` `quick 261027-tot: opt-in ON + bottle-eligible + Steam client not ready defers the install ...` fails with `TypeError ... reading 'errorCode'` at `gameInstallBridge.ts:305`. Never run games.test.ts unfiltered as a gate.

prettier `--file-info` (measured): `nativeChannels.json`, `native.ts`, `clientReadyReply.ts`, the new `clientReadyReply.test.ts`, `SteamClientSetup.tsx` and `InstallGameModal.ts` are `"ignored": false`. `client_setup/deltas.json`, `ipcSchemaSnapshot.json` and everything under `.planning/` are `"ignored": true`. Prettier has no Rust parser; `cargo fmt` / `rustfmt` is the Rust formatter. Both crates are `edition = "2021"`. The CI clippy pin `1.99.1` is installed here.

The working tree carries the user's uncommitted edits to `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs` and `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`, plus untracked `.planning/` directories. Never stage, revert or edit them. Commit by explicit path only.
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Tracer: the golden delta as its own RED commit, then invalid-app-id from the Rust guard out through the native steamClientSetupRecheck handler</name>
  <files>src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json, src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs, src-tauri/crates/gamelib-steamsvc/src/client_setup.rs, src-tauri/src/steamsvc_dispatch.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs lines 1-32, 122-186 and 459-582
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json (whole file, 5 lines)
    - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs lines 1-27, 102-128, 244-280 and 636-665
    - src-tauri/src/steamsvc_dispatch.rs lines 2719-2741
  </read_first>
  <behavior>
    - Replay, RED commit: in the derived expectation, each of the five steps of client_setup--non-numeric-appid expects `{status: "invalid-app-id", ready: false, error: "Invalid appId: \"<id>\""}`. The unchanged producer still answers needs-install, so the replay test reports exactly five problems, all naming that case. The deltas test and the URL test pass.
    - Deltas test: the three delta sets are pairwise disjoint and their union is exactly the keys of deltas.json. The new key's reason names quick 261204-vzf, is longer than 150 characters and names no `/Users/` path. The new rule, applied to every case of the family, changes exactly `INVALID_APP_ID_DELTAS`. In that case every step moves, and only `result.status` moves, from recorded `needs-install` to derived `invalid-app-id`. `ready`, `error`, `op`, `input`, `emits` and `outcomes` stay as recorded.
    - Producer, GREEN commit: `ensure_steam_client_ready` answers status `invalid-app-id` for "", "abc", "220; rm -rf", "../220", "-1", "22\n0" and "２２０". It keeps ready false and the same error text, with 0 probes and 0 emits. Every numeric golden replays unchanged, and all 23 cases are compared.
    - Native handler: `steam_client_setup_recheck` with `"abc"` answers `{"status": "invalid-app-id", "ready": false, "error": "Invalid appId: \"abc\""}`.
  </behavior>
  <action>
    Implements D-01 and D-02. Shutdown contract: not relevant, because nothing here spawns, starts a task or timer,
    or adds exit work.

    **Step 0, baseline (before editing; record each result in the SUMMARY).** Run these from the checkout root and
    record the counts:
    - `cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test golden_client_setup` (expected 3 passed);
    - `cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast` (record the passed count);
    - `cd src-tauri && cargo test -j 2 -p gamelib-shell steamsvc_dispatch::tests::the_client_setup_channels_answer_the_recorded_payloads`
      (expected 1 passed; this is a cold gamelib-shell test compile, so allow up to 10 minutes);
    - `cd src-tauri && rustfmt --edition 2021 --check src/steamsvc_dispatch.rs` (record exit 0).

    Then re-confirm D-03 with one grep over `src/` for `steamClientSetupRecheck|steamsvcEnsureClientReady|readClientReady`,
    excluding `__tests__`. The production readers must be exactly the ones the objective lists. If there is another
    reader, stop and report it before going on.

    **RED, the separately recorded golden step (D-02). Edit only the two test-side files, then commit them alone as
    `test(quick-261204-vzf): the non-numeric appId golden expects invalid-app-id, a recorded delta`.**

    1. `deltas.json`: append one key, `client_setup--non-numeric-appid`, after the last entry. Hand-match the
       file: 2-space indent, one line, a comma after the previous entry, and the trailing `\n}\n` kept. Write the
       reason as one prose sentence chain in the house style of the existing entries. It must:
       - open "Quick 261204-vzf.";
       - say the recorded TypeScript answered a non-numeric appId with status needs-install, ready false and the
         error `Invalid appId: "<id>"`, and that 90-09 copied it as recorded (D-18);
       - explain that the error was the only thing telling it apart from a real missing client, so a reader that
         branched on status alone (the native steamClientSetupRecheck channel of 90-15, or the install shim of
         90-16) would raise the guided-install consent for a bad id;
       - say the Rust now answers status invalid-app-id, with the same ready false and the same error, and still
         emits nothing and probes nothing (T-21-05);
       - state the rule, derived from the recording and never by hand: within an ensureSteamClientReady step, a
         recorded result whose status is needs-install and whose error begins `Invalid appId: ` takes status
         invalid-app-id, and nothing else moves;
       - end with "clientSetup.ts went in 90-17, so this case is never re-recorded and this delta is its record."
       Write no real filesystem path.
    2. `golden_client_setup.rs`:
       - Add `const INVALID_APP_ID_DELTAS: &[&str] = &["client_setup--non-numeric-appid"];` with a doc line
         naming quick 261204-vzf and `client_setup/deltas.json`.
       - Add `fn invalid_app_id_has_its_own_status(case: &Case) -> Case`, shaped like
         `error_frame_keeps_last_percent`. Clone the case, walk `derived.value["steps"]`, and for each step whose
         `op` is `ensureSteamClientReady` and whose `result` has `status == "needs-install"` and an `error` string
         starting with `Invalid appId: `, set `result["status"]` to `"invalid-app-id"`. Its doc states the rule
         in the same words as the delta.
       - Make `replayed_case` apply it to every case, after the existing rules. Both return paths wrap their
         current value in `invalid_app_id_has_its_own_status(..)`, and its doc says so.
       - Add one module-doc paragraph after the 261203-qas paragraph, saying that
         `client_setup--non-numeric-appid` is replayed as a third kind of documented delta (quick 261204-vzf):
         the recorded `needs-install` reply of a non-numeric appId becomes `invalid-app-id`, derived by
         `invalid_app_id_has_its_own_status`, and no recorded case file is edited.
       - Extend `the_documented_deltas_are_exactly_those_this_replay_treats_differently`:
         - build an `invalid_app_id` set from `INVALID_APP_ID_DELTAS`;
         - assert all three sets are pairwise disjoint ("a case is one kind of delta");
         - make `treated` the union of all three;
         - change the quick lookup to three arms: twins -> `261203-7fy`, error-percent -> `261203-qas`,
           invalid-app-id -> `261204-vzf`;
         - append a block shaped like the error-percent block. Applying the new rule to every case must change
           exactly the invalid-app-id set. In each such case, the seed is unchanged and the step counts are equal.
           Every step has equal op, input, emits and outcomes. Every step's result differs. After the derived
           status is put back to the recorded one, the derived result equals the recorded result. The recorded
           status is `"needs-install"` and the derived one is `"invalid-app-id"`.
    3. Run the replay. EXPECT 2 passed and 1 failed. The failure, `client_setup_answers_and_launches_what_the_typescript_did`,
       lists exactly 5 problem lines, each starting `client_setup--non-numeric-appid step `. Run `cargo fmt -p
       gamelib-steamsvc` and confirm that `git diff --exit-code 9a5a31b07 --
       src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/client_setup--non-numeric-appid.json`
       exits 0. Commit the two files by explicit path. Record the RED commit hash and the 5-problem output in the
       SUMMARY.

    **GREEN: the producer and the native handler test. Commit as `fix(quick-261204-vzf): a non-numeric appId answers
    invalid-app-id, not needs-install`.**

    4. `client_setup.rs`, per D-01:
       - In the guard, change only the `status` literal of the `EnsureReply` to `"invalid-app-id"`. Keep
         `ready: false`, the `format!` error text and the `log::warn!` line exactly as they are. Do not add a
         constant: the other statuses are literals too.
       - Change the `EnsureReply.status` doc to list `ready`, `needs-install`, `needs-launch` or `invalid-app-id`.
       - Rewrite the module-doc sentence at lines 11-12 to say a non-numeric appId answers `invalid-app-id`
         (quick 261204-vzf; the TypeScript answered `needs-install`, kept as a documented golden delta) with the
         TS error text, emits nothing and probes nothing (T-21-05).
       - In `a_non_numeric_app_id_never_reaches_a_probe_or_an_emit`, change the status assertion to
         `"invalid-app-id"`. Keep the seven ids and the probe and emit counts.
    5. `steamsvc_dispatch.rs` test `the_client_setup_channels_answer_the_recorded_payloads`: change the expected
       `"status"` to `"invalid-app-id"`. Change the comment at ~2725 to say a non-numeric appId is refused before
       any probe with its own status (the golden's documented delta, quick 261204-vzf). Make no production code
       change in this file.
    6. Run every verify command. Commit `client_setup.rs` and `steamsvc_dispatch.rs` by explicit path.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test golden_client_setup   # EXPECT 3 passed, 0 failed (after GREEN; after RED it was 2 passed 1 failed with 5 non-numeric-appid problems)</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast   # EXPECT 0 failed and the same passed count as step 0 (no test function is added; two are changed in place)</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-shell steamsvc_dispatch::tests::the_client_setup_channels_answer_the_recorded_payloads   # EXPECT 1 passed across the harnesses, 0 failed (the end-to-end check: Rust guard -> Services -> native handler -> wire JSON)</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check && rustfmt --edition 2021 --check src/steamsvc_dispatch.rs   # EXPECT exit 0. The formatter for the three Rust files (prettier has no Rust parser). deltas.json is prettier-ignored (measured), so this task carries no prettier check</automated>
    <automated>cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short   # EXPECT no warning line that names gamelib-steamsvc (1.99.1 is the CI clippy pin)</automated>
    <automated>node -e "const d=require('./src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json');const k=Object.keys(d);if(k.length!==4||k[3]!=='client_setup--non-numeric-appid'||!d[k[3]].includes('261204-vzf')||d[k[3]].length<=150)process.exit(1)"   # EXPECT exit 0</automated>
    <automated>git diff --exit-code 9a5a31b07 -- src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/client_setup--non-numeric-appid.json   # EXPECT exit 0: the recording is untouched</automated>
    <automated>git log -2 --format=%s -- src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json   # EXPECT the newest subject is the test(quick-261204-vzf) RED commit, and git show --stat of it lists only deltas.json and golden_client_setup.rs</automated>
  </verify>
  <done>Two commits: RED (deltas.json and golden_client_setup.rs only; the replay fails on exactly the five non-numeric-appid steps), then GREEN (the producer and the shell test). The replay compares all 23 cases green, the native recheck handler answers invalid-app-id for "abc", and the recorded case file is byte-identical.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The native steamClientSetupRecheck contract names invalid-app-id, and the waiting dialog takes no setup step on it</name>
  <files>src/common/types/ipc/nativeChannels.json, src/common/types/ipc/ipcSchemaSnapshot.json, src/common/types/ipc/native.ts, src/frontend/screens/Game/GamePage/components/SteamClientSetup.tsx, src/frontend/screens/Game/GamePage/components/__tests__/SteamClientSetup.waitingDialog.test.tsx</files>
  <read_first>
    - src/common/types/ipc/native.ts lines 314-325
    - src/common/types/ipc/nativeChannels.json lines 2254-2268
    - src/frontend/screens/Game/GamePage/components/SteamClientSetup.tsx lines 52-70 and 120-160
    - src/frontend/screens/Game/GamePage/components/__tests__/SteamClientSetup.waitingDialog.test.tsx lines 150-175, 312-334 and 455-536
  </read_first>
  <behavior>
    - L6 (new, name contains `261204-vzf`): with the waiting dialog open on a needs-launch copy, a recheck that answers `{status:'invalid-app-id', ready:false, error:'Invalid appId: "x"'}` keeps the launch-once copy and dispatches no installSteamGame. It does not call close, and the next 3000 ms tick polls again.
    - Every existing waiting-dialog test (W0-W6b, L1-L5) still passes unchanged.
    - `pnpm check:ipc-contract` passes with the new returns text, and the generator changes only ipcSchemaSnapshot.json among generated files.
  </behavior>
  <action>
    Implements D-01 on the native channel and D-04 for the SteamClientSetup reader.

    1. `nativeChannels.json`, `steamClientSetupRecheck.returns`: set it to `{ status: 'ready' | 'needs-install' |
       'needs-launch' | 'invalid-app-id', ready: boolean, error?: string }`, on one line, with the same spacing
       style as today. Leave `args`, `valid` and `invalid` alone.
    2. Run `pnpm gen:ipc-contract`. It regenerates `ipcSchemaSnapshot.json` (the same string at ~6852). Then
       `git status --short src-tauri/src/ipc_contract.rs` must print nothing. If the generator changed that file,
       stop and report: the returns text is not part of the Rust contract.
    3. `native.ts`: add `'invalid-app-id'` to the `steamClientSetupRecheck` status union. Above the member, add a
       one-line comment: `invalid-app-id` is a non-numeric appId (quick 261204-vzf); it never names a setup
       prompt, and `error` carries the text.
    4. `SteamClientSetup.tsx`, poll then-handler: replace the single `result.status !== 'ready'` branch with two
       branches.
       - For `needs-install` or `needs-launch`, `setLiveStatus(result.status)` and return.
       - For any other non-ready status (that is, `invalid-app-id`), return without touching the live status.
         Leave the interval armed, dispatch no install and do not call close. This matches the rejected-recheck
         path (C-19(b)).
       Add a short comment: the dialog opens only from a `steamClientSetupRequired` push, which Rust sends only
       after its numeric guard, so this path is defensive, and the copy has no wording for a bad id. Keep the
       `liveStatus` state type as `'needs-install' | 'needs-launch'`, with no cast.
    5. `SteamClientSetup.waitingDialog.test.tsx`: add `L6 (261204-vzf) an invalid-app-id recheck keeps the last
       known copy, dispatches no install and keeps polling`, modelled on L3:
       - mock needs-launch, `openInstallWaiting()`, flush, expect `LAUNCH_ONCE`, note the call count;
       - mock the invalid-app-id reply, advance 3000 ms, flush;
       - expect the call count plus one, the copy still `LAUNCH_ONCE`, `mockInstallSteamGame` not called and
         `mockClose` not called.
    6. Run the verify commands. Commit the five files by explicit path as `fix(quick-261204-vzf): the
       steamClientSetupRecheck contract names invalid-app-id; the waiting dialog ignores it`.
  </action>
  <verify>
    <automated>pnpm check:ipc-contract   # EXPECT exit 0</automated>
    <automated>git status --short src-tauri/src/ipc_contract.rs   # EXPECT no output</automated>
    <automated>pnpm exec jest --runTestsByPath src/frontend/screens/Game/GamePage/components/__tests__/SteamClientSetup.waitingDialog.test.tsx   # EXPECT 1 suite passed, 15 tests passed (14 measured at planning + L6), 0 failed</automated>
    <automated>pnpm -s codecheck   # EXPECT exit 0 (the widened native type compiles at every reader)</automated>
    <automated>npx prettier --check src/common/types/ipc/nativeChannels.json src/common/types/ipc/native.ts src/frontend/screens/Game/GamePage/components/SteamClientSetup.tsx src/frontend/screens/Game/GamePage/components/__tests__/SteamClientSetup.waitingDialog.test.tsx   # EXPECT exit 0. ipcSchemaSnapshot.json is prettier-ignored (measured) and generated, so it is not checked</automated>
    <automated>grep -c "invalid-app-id" src/common/types/ipc/nativeChannels.json src/common/types/ipc/ipcSchemaSnapshot.json src/common/types/ipc/native.ts   # EXPECT 1 or more in each of the three files</automated>
  </verify>
  <done>The native channel's contract, its snapshot and its TypeScript type name invalid-app-id. The waiting dialog ignores that status for its copy and never installs or closes on it, pinned by L6. codecheck and check:ipc-contract are green.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: readClientReady keeps invalid-app-id, every status reader is pinned for it, and the todo is closed</name>
  <files>src/backend/storeManagers/steam/clientReadyReply.ts, src/backend/storeManagers/steam/__tests__/clientReadyReply.test.ts, src/backend/storeManagers/steam/__tests__/games.test.ts, src/frontend/state/__tests__/InstallGameModal.test.ts, src/frontend/screens/ConsoleMode/InstallOverlay/__tests__/consoleSteamTarget.test.ts, .planning/todos/pending/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md, .planning/todos/completed/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md</files>
  <read_first>
    - src/backend/storeManagers/steam/clientReadyReply.ts (whole file, 51 lines)
    - src/backend/storeManagers/steam/__tests__/games.test.ts lines 4384-4422 and 4725-4760
    - src/frontend/state/__tests__/InstallGameModal.test.ts lines 425-445
    - src/frontend/screens/ConsoleMode/InstallOverlay/__tests__/consoleSteamTarget.test.ts lines 530-560
    - .planning/todos/completed/2026-11-29-steam-install-event-records-an-empty-or-non-numeric-size-as-zero-bytes.md from its `## Resolution` heading to the end (the house shape of a Resolution)
  </read_first>
  <behavior>
    - clientReadyReply.test.ts (new, exactly 7 `it` cases):
      - (1) `{status:'invalid-app-id', ready:false, error:'Invalid appId: "abc"'}` resolves to exactly that object;
      - (2) `{status:'invalid-app-id', ready:false}` resolves to `{status:'invalid-app-id', ready:false}` with no `error` key;
      - (3) `{status:'needs-install', ready:false}` and (4) `{status:'needs-launch', ready:false}` resolve unchanged;
      - (5) `{status:'ready', ready:true}` resolves to `{status:'ready', ready:true}`;
      - (6) `{status:'bogus', ready:false}` resolves to `{status:'needs-install', ready:false, error:'The Steam client check returned an unusable reply'}`;
      - (7) a rejected promise resolves to that same object.
    - games.test.ts:
      - On the native path, the existing 261027-tot error test now mocks `invalid-app-id` with the error and still ends `{status:'error', error:'Invalid appId: "../x"'}`.
      - A new 261204-vzf test mocks `invalid-app-id` with no error. It ends `{status:'error', error:\`Steam client not ready for appId ${APP_ID}\`}`, and downloadSteamDepots is not called.
      - On the steam:// hand-off path, a new 261204-vzf `it.each` covers `invalid-app-id` with and without the error. Each row ends as an error, never `deferredToSetup`, and neither shellOpenExternal nor startInstallPollingSpy is called.
      - The D-UAT-19 `'boom'` test stays `needs-install` with an error. It pins the error-first guard, which the UNUSABLE fallback still needs.
    - InstallGameModal.test.ts: U5 mocks `invalid-app-id` with its error. A new U5b (`261204-vzf`) mocks `invalid-app-id` with no error. Both open the degrade dialog with reason `library-missing`.
    - consoleSteamTarget.test.ts: in A12, the error row becomes `'an invalid-app-id recheck (a non-numeric appId)'` with `{status:'invalid-app-id', ready:false, error:'Invalid appId: "x"'}`. A new row, `'an invalid-app-id recheck with no error'`, is added. Both keep the library-missing card with no clientSetup.
  </behavior>
  <action>
    Implements D-01 at the rustInvoke reader and D-03/D-04 for every status reader, then closes the todo.

    1. RED: write `clientReadyReply.test.ts` with the seven cases (import `readClientReady` from
       `../clientReadyReply` and pass `Promise.resolve(..)` / `Promise.reject(new Error('x'))`). Run it. EXPECT
       case 1 and case 2 to fail (they come back as needs-install) and the other five to pass.
    2. GREEN: in `clientReadyReply.ts`, per D-01:
       - add `'invalid-app-id'` to `ClientReadyReply.status`;
       - make the fold condition pass `invalid-app-id` through as well as `needs-install` and `needs-launch`, so
         the reply returned keeps the status and carries `error` only when it is a string, as today;
       - change the `error` doc to say a non-numeric appId now has its own status (`invalid-app-id`, quick
         261204-vzf) and still carries its text;
       - add one sentence to the module doc: an unknown status word still folds into a `needs-install` refusal
         carrying an `error`, which is why both callers check `error` before `status`.
       Do not change the UNUSABLE fallback (D-04). Re-run: 7 passed.
    3. `games.test.ts`, `InstallGameModal.test.ts`, `consoleSteamTarget.test.ts`: make the edits in
       `<behavior>`. Include `261204-vzf` in every new test name so the filtered run below picks them up, and keep
       the existing 261027-tot test's name so the filter still matches it. Do not edit `gameInstall.ts`,
       `gameInstallDepot.ts` or `InstallGameModal.ts`. Their branches already treat `invalid-app-id` as an error or
       as no setup cause, and these tests are what proves it. If any new test fails, stop and report rather than
       editing those files.
    4. Commit the five source and test files by explicit path as `fix(quick-261204-vzf): readClientReady keeps
       invalid-app-id; status-only readers are pinned for it`.
    5. Close the todo. Run `git mv` on the todo from `.planning/todos/pending/` to `.planning/todos/completed/`,
       keeping the same file name. Keep its frontmatter byte-for-byte, including the `files:` entry for the
       deleted `clientSetup.ts`. Append `## Resolution (quick 261204-vzf, 2026-12-04)` in the house shape, with:
       - the commit hashes (RED golden, GREEN producer, the native contract, the readers);
       - the decision (D-01: `invalid-app-id`, the error text kept, no emit or probe);
       - how the golden changed (D-02: a third delta kind in `client_setup/deltas.json`, derived by
         `invalid_app_id_has_its_own_status`, committed alone and RED, with the recording untouched);
       - the precondition check (D-03, with the producer and the five readers named);
       - what each reader now does;
       - the residual (D-04: `readClientReady`'s UNUSABLE fallback still answers `needs-install` with an `error`;
         both callers check `error` first, and the module is deleted with them in Phase 90.1, so no todo is filed);
       - the test counts from the verify block.
       Hand-match the wrap and style of the completed sibling you read. Run `pnpm planning-gates`, then commit
       both todo paths by explicit path as `docs(quick-261204-vzf): close the invalid appId todo`.
  </action>
  <verify>
    <automated>pnpm exec jest --runTestsByPath src/backend/storeManagers/steam/__tests__/clientReadyReply.test.ts src/frontend/state/__tests__/InstallGameModal.test.ts src/frontend/screens/ConsoleMode/InstallOverlay/__tests__/consoleSteamTarget.test.ts src/backend/__tests__/oracle/steamSvcClientSetup.oracle.test.ts   # EXPECT 4 suites passed; tests 7 + 55 + 99 + 3 = 164 passed (measured at planning: 54, 98, 3), 0 failed</automated>
    <automated>pnpm exec jest --runTestsByPath src/backend/storeManagers/steam/__tests__/games.test.ts -t "261204-vzf|D-UAT-19|261027-tot: (steamsvcEnsureClientReady|a not-ready result)"   # EXPECT 10 passed (7 measured at planning + 1 native-path + 2 hand-off rows), 0 failed. Never run this suite unfiltered as a gate: one unrelated bridge-bottle test is red on Windows at HEAD</automated>
    <automated>pnpm -s codecheck   # EXPECT exit 0</automated>
    <automated>npx prettier --check src/backend/storeManagers/steam/clientReadyReply.ts src/backend/storeManagers/steam/__tests__/clientReadyReply.test.ts src/backend/storeManagers/steam/__tests__/games.test.ts src/frontend/state/__tests__/InstallGameModal.test.ts src/frontend/screens/ConsoleMode/InstallOverlay/__tests__/consoleSteamTarget.test.ts   # EXPECT exit 0. The todo file is under .planning/ (prettier-ignored, measured), so it is not checked</automated>
    <automated>pnpm planning-gates   # EXPECT exit 0 (pending/ lost one file; completed/ is exempt from the frontmatter gate)</automated>
    <automated>test ! -e .planning/todos/pending/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md && grep -c "^## Resolution (quick 261204-vzf, 2026-12-04)" .planning/todos/completed/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md   # EXPECT 1</automated>
  </verify>
  <done>readClientReady passes invalid-app-id through, and each of the five readers is pinned for it with and without an error text. No reader defers to or opens a setup prompt for a bad id. The todo is in completed/ with its Resolution, and planning-gates is green.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer -> native `steamClientSetupRecheck` | the appId is renderer-supplied text (schema: a string of at most 64 UTF-16 units; no digit pattern) |
| sidecar -> rustInvoke `steamsvc_ensure_client_ready` | the appId comes from the install path's game record |
| Rust reply -> TypeScript readers | the readers decide whether to raise the guided-install consent or the launch-once prompt |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261204-vzf-01 | Spoofing (a misleading verdict) | `ClientSetup::ensure_steam_client_ready` -> status-only readers | low | mitigate | Task 1 gives a bad id its own status, so no reader can mistake it for a missing client. Tasks 2-3 pin each reader to take no setup route for it, with or without an `error` |
| T-261204-vzf-02 | Tampering (injection) | the numeric guard (T-21-05) | medium | mitigate | Unchanged: the guard still runs before any path, emit, log of a raw id (Debug-formatted) or argv. The unit test keeps its seven hostile ids and asserts 0 probes and 0 emits |
| T-261204-vzf-03 | Tampering (contract drift) | `readClientReady` normalizer | low | mitigate | Task 3 teaches it the new word, so it does not fold `invalid-app-id` back into `needs-install`. The new unit test pins both shapes |
| T-261204-vzf-04 | Repudiation (evidence) | golden `client_setup--non-numeric-appid` | low | mitigate | The recording stays byte-identical. The change is a documented delta derived by one rule, committed alone (RED) and checked by the deltas test |
| T-261204-vzf-SC | Tampering | npm/pip/cargo installs | low | accept | No package is installed or added by this plan |
</threat_model>

<verification>
- The Rust replay compares all 23 client_setup cases green, and the deltas test accounts for four documented deltas of three kinds.
- `gamelib-steamsvc` whole-crate tests keep their step-0 passed count. The gamelib-shell native handler test passes.
- `pnpm check:ipc-contract`, `pnpm -s codecheck` and `pnpm planning-gates` exit 0.
- Jest, scoped to the touched suites: waiting dialog 15; clientReadyReply 7; InstallGameModal 55; consoleSteamTarget 99; oracle 3; games.test.ts filtered 10.
- prettier `--check` is green over every non-ignored path written. `cargo fmt` / `rustfmt` is green over the Rust files.
- `git log` shows the RED golden commit before the GREEN producer commit. The recorded case file is unchanged from 9a5a31b07.
- The user's uncommitted `boot_bounds.rs` and `steamLoginPollLifecycle.test.tsx` edits are still uncommitted and unchanged.
</verification>

<success_criteria>
A non-numeric appId answers `invalid-app-id` from Rust out to every reader. No reader opens a guided-install or
launch-once prompt for it. The golden change is a separately committed, documented delta. The todo is closed with
its Resolution.
</success_criteria>

<output>
Create `.planning/quick/261204-vzf-steam-client-setup-invalid-appid-answers/261204-vzf-SUMMARY.md` when done
</output>
