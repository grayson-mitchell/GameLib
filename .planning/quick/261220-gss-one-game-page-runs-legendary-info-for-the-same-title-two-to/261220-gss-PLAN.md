---
phase: quick-261220-gss
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-legendary/src/ctx.rs
  - src-tauri/crates/gamelib-legendary/src/library.rs
  - src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs
  - src-tauri/crates/gamelib-legendary/tests/idle_bound.rs
  - src/frontend/screens/Game/GamePage/index.tsx
  - src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx
autonomous: true
requirements: [todo-2026-12-11-legendary-info-runs-duplicated-per-game-page]

must_haves:
  truths:
    - "Three concurrent get_install_info calls for the same app name and platform make one runner call and one Epic status check, log `Getting more details with 'legendary info'` once, and all three answer the same install info"
    - "Concurrent calls for the same app name on two different platforms still make two runner calls (the single flight is keyed by app name AND platform)"
    - "If the first caller's future is dropped while it runs, a caller waiting on it does not hang: it makes its own run and answers"
    - "A lone call behaves exactly as before: every golden_library_runner, flows_stub, runner_stub and idle_bound test passes"
    - "Below the new single flight, two identical concurrent runs that nothing above the runner coalesces still share one spawn and one idle watch (idle_bound covers it with a list_updateable pair)"
    - "Opening a legendary game page while online asks getInstallInfo once, even when the page refetches its game info and the Epic library is pushed again; a changed install platform, or going from offline to online, asks again"
    - "The touched Rust is rustfmt-clean with no new clippy finding; the touched TSX passes prettier, and `pnpm codecheck` passes"
  artifacts:
    - path: "src-tauri/crates/gamelib-legendary/src/library.rs"
      provides: "single flight around get_install_info_bounded keyed by (app_name, install_platform); the leader runs the existing retry loop inline; a drop guard removes the leader's own entry"
      contains: "install_info_flights"
    - path: "src-tauri/crates/gamelib-legendary/src/ctx.rs"
      provides: "the in-flight table, an Arc shared by every clone of LegendaryCtx, built in LegendaryCtx::new, with a pub(crate) accessor"
      contains: "install_info_flights"
    - path: "src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs"
      provides: "three single-flight tests over a gated wrapper around ScriptedRunner"
      contains: "GatedRunner"
    - path: "src-tauri/crates/gamelib-legendary/tests/idle_bound.rs"
      provides: "runner-level join coverage moved to a list_updateable pair; the get_install_info pair's doc comment says it is now the single flight"
      contains: "list_updateable_bounded"
    - path: "src/frontend/screens/Game/GamePage/index.tsx"
      provides: "getInstallInfo moved to its own effect keyed on primitives (appName, runner, platform, status present, eligibility, isOffline), with a superseded guard"
      contains: "installInfoPlatform"
    - path: "src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx"
      provides: "renderer tests: one ask per page open across refetches; re-ask on platform change and on offline to online"
      contains: "getInstallInfo"
  key_links:
    - from: "src/frontend/screens/Game/GamePage/index.tsx"
      to: "src-tauri/crates/gamelib-legendary/src/library.rs"
      via: "window.api.getInstallInfo -> sidecar gamedetails/dispatch -> legendaryRouterLibrary.getInstallInfo -> rustInvoke legendary_get_install_info -> lib.rs dispatch arm -> library::get_install_info -> get_install_info_bounded (single flight)"
      pattern: "legendary_get_install_info"
    - from: "src-tauri/crates/gamelib-legendary/src/library.rs"
      to: "src-tauri/crates/gamelib-legendary/src/ctx.rs"
      via: "get_install_info_bounded locks ctx.install_info_flights() to join or lead; launch_options, install, update and launch setup reach the same function"
      pattern: "install_info_flights"
---

<objective>
Fix todo `.planning/todos/pending/2026-12-11-legendary-info-runs-duplicated-per-game-page.md`: one game page asked for
`legendary info` about the same title two to four times within a second (seen in the 91.2-26 live gate on v0.15.5).

Checked at HEAD 2026-12-20: still present, but not quite as the todo says.

- **Who asks more than once (renderer):** only the GamePage effect at `src/frontend/screens/Game/GamePage/index.tsx`
  lines 299-359. Its dependencies are `[status, epic.library, gog.library, amazon.library, gameInfo,
  settingsModalProps.isOpen, isOffline]`. `gameInfo` is an object that `updateGameInfo` (lines 263-278) replaces on every
  status change and library push, so a page open runs the effect two to four times: once at mount, once when the
  `getGameInfo` refetch lands, and again for each library push. It also re-asks when the settings modal opens or
  closes. The DownloadDialog, the DLC list and ModifyInstallModal ask only when they are opened, or about a
  different app name.
- **What repeats in Rust:** `get_install_info_bounded` (`library.rs` 1171-1204) has no coalescing. Each caller does its own
  cache check, its own Epic status check, logs `Getting more details with 'legendary info'` (line 1222), and
  calls `run_legendary`. The Epic status check is `epic_service_offline`, which fetches the status page on every call
  and, when Epic is down, shows an offline notification on every call. The runner's in-flight table
  (`gamelib-launch/src/runner/call_runner.rs` ~1192-1324) already joins identical runs that overlap into one spawn
  (`idle_bound.rs` `joined_callers_share_one_idle_watch` proves it). But the `Running command:` line is logged per
  caller before that join (call_runner.rs ~1156), so 2-4 log lines need not have been 2-4 processes. A real second
  process does happen when one caller's status check ends after the first run has finished but its cache check ran
  before the cache write.

The fix has two halves, both from the todo. (1) Rust: a single flight in `get_install_info_bounded` keyed by
(app_name, install_platform). Every caller goes through it: the page, the download dialog, install, update,
launch setup and launch options. (2) Renderer: a GamePage open asks once per (appName, runner, platform) instead
of once per object-identity change.

Purpose: one status-page fetch, one `legendary info` run and one log pair per title per page open. When Epic is down,
one offline notification instead of up to four.
Output: the single flight and its tests; the runner-level join test kept honest; the GamePage effect split and its test.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-11-legendary-info-runs-duplicated-per-game-page.md

Facts the executor needs (gathered at plan time, do not re-derive):

- `get_install_info` (library.rs ~1160) delegates to `get_install_info_bounded` (~1171). That holds the retry loop
  (`INFO_RETRIES` = 3) over `install_info_pass` (~1207), which does the cache check (`stores::get_install_info`,
  keyed by app name only), the `ctx.epic().offline().await` check, the run, the parse and the cache write. Callers:
  lib.rs dispatch arm `legendary_get_install_info` (~340), `launch_options` (library.rs ~1042, passes its own bounds),
  `launch/setup.rs:124`, `game/update.rs:72`, `game/install.rs:182`.
- `LegendaryCtx` (ctx.rs ~281) is `#[derive(Clone)]`; shared state is an `Arc<Mutex<..>>` field built in
  `LegendaryCtx::new` (~347), and `held_sidecar_frames` (~464) is the `pub(crate)` accessor pattern to copy. The shell
  builds one ctx per boot (`src-tauri/src/legendary_dispatch.rs` `LEGENDARY_CTX` OnceLock); `dispatch_sync` block_ons
  each RPC on the crate's shared runtime, so concurrent RPCs are concurrent futures on that runtime.
- `call_runner`'s join (`Flight { serial, result: watch::Receiver }`, entry removed before the result is sent, so a later
  call is a new run) is the model to copy. The crate already depends on tokio with the `sync` feature.
- Test rig: `tests/golden_library_runner.rs` has `Recorder` (a `LaunchLogSink` whose `lines` hold
  `(Level, Prefix, String)`), `rig(&Plan)`, `plan("account", script, Some(false))`, `info(app, platform, transcript)`,
  `CAPTURE_APP` / `CAPTURE_INFO` (the real `info --json` transcript with a manifest, case `real-info-windows`), and
  `host()` (a `Value`; turn it into a `RunnerHost` with `serde_json::from_value`, as `idle_bound.rs` `runner_host`
  does). `ScriptedEpicStatus::asks()` counts status checks. `ScriptedRunner` answers immediately and does not join, so
  concurrency tests need a gate in front of it. `LegendaryRunner` (runner.rs ~46) is a public trait;
  `LegendaryCtx::with_runner` is public.
- `idle_bound.rs` tests are `#![cfg(feature = "harness")]` over the real stub binary through `call_runner`.
  `list_updateable_ends_a_silent_child_with_an_idle_timeout` (~223) shows the signed-in, silent-case shape for
  `list_updateable_bounded`, which answers `Err(UpdateCheckError::Run(RunError::IdleTimeout("legendary_list:idle-timeout")))`.
- Renderer test harness to copy: `src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx`. It has a
  `window.api` Proxy, plain variables rather than `jest.fn()` (the frontend config sets `resetMocks`), a MemoryRouter mount
  and `useLibraryState.setState` pushes. `useUiState`'s default `connectivity` is `{ status: 'offline', retryIn: 0 }`
  (`src/frontend/state/uiState.ts:71`), so the page never asks for install info unless the test sets it `online`.
  `handleRunnersPlatforms` passes a legendary platform through unchanged (`src/frontend/helpers/index.ts:106`).
- The page's `hasError` (index.tsx ~163) is never cleared, and it replaces the page with `ErrorComponent` (~451). So
  re-asking after a failed ask never recovered anything. The Rust install-info cache (6 h) is cleared only by
  clear-cache `all` (library.rs ~649) and logout. So a re-ask with an unchanged key returns the answer the page
  already holds.
- Phase 98's worktree (`.claude/worktrees/phase-98`) has no changes to any file in `files_modified` (checked
  2026-12-20), so there is no merge risk from it. Do not touch that worktree.
- Main checkout has unrelated dirty files (`92.3-HUMAN-UAT.md`, `.planning/debug/*`, a `.dmg`, other quick-batch
  dirs): stage only this plan's paths by name, never `git add -A`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Single flight for get_install_info per (app name, platform)</name>
  <files>src-tauri/crates/gamelib-legendary/src/ctx.rs, src-tauri/crates/gamelib-legendary/src/library.rs, src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs</files>
  <read_first>src-tauri/crates/gamelib-legendary/src/library.rs lines 1141-1264; src-tauri/crates/gamelib-legendary/src/ctx.rs lines 276-470; src-tauri/crates/gamelib-launch/src/runner/call_runner.rs lines 1192-1360; src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs lines 100-260 and 453-470; src-tauri/crates/gamelib-legendary/src/testing.rs lines 593-740</read_first>
  <behavior>
    - Test A (same key, RED at HEAD): three concurrent `library::get_install_info(ctx, host, CAPTURE_APP, "Windows")` calls behind a gate make exactly 1 runner call. At HEAD they make 3. `epic.asks()` is 1, and the recorder holds exactly one line equal to `Getting more details with 'legendary info'`. All three answers are `Ok`, equal, with a truthy `manifest`.
    - Test B (different platform): concurrent Windows and Mac calls for CAPTURE_APP make 2 runner calls, and both answer `Ok`.
    - Test C (leader dropped): the first caller's future is dropped while its run waits at the gate, after a second caller has joined it. The second caller then makes its own run (2 runner calls) and answers `Ok`. The whole test sits inside a 10 s `tokio::time::timeout`, so a hang fails instead of blocking.
  </behavior>
  <action>
Tests first (RED). Add the tests to `tests/golden_library_runner.rs` under a section header that names quick
261220-gss and says these are not golden cases:

- **The gate.** Define a test-local `GatedRunner` that implements `LegendaryRunner`. It wraps the rig's
  `Arc<ScriptedRunner>`, counts calls in an `AtomicUsize` (expose `calls()`) and holds a
  `tokio::sync::watch::Sender<bool>` gate. `run` counts the call, waits on a subscribed receiver until the gate is
  `true`, then delegates to the inner runner's `run`. `abort_run` delegates to the inner runner.
- **The rig.** Build each rig with `plan("account", vec![info(CAPTURE_APP, "Windows", CAPTURE_INFO).repeating()], Some(false))`.
  Test B also gets a `"Mac"` step on the same transcript. Destructure the `Rig` so its `FakeHome` stays alive, then
  rebuild the ctx with `ctx.with_runner(gated.clone())`.
- **Driving it.** Use `#[tokio::test]` (current-thread) and `tokio::join!` the callers with an opener future. The
  opener waits until `gated.calls()` reaches the count that test expects, yields about ten times with
  `tokio::task::yield_now` so every other caller is parked, then sends `true`.
- **Test C** drops the first caller with a `tokio::select!` between its future and a waiter. The waiter waits for
  `calls() >= 1` and yields a few times. The opener waits for `calls() >= 2`.
- **Check RED.** Run the new tests before touching `src/`. A and C must fail: A counts 3 calls; C either counts
  wrong or times out. Record both outcomes in the SUMMARY.

Then make them pass (GREEN):

- **ctx.rs.** Add a field shared by every clone, like `library`: an `Arc<Mutex<..>>` holding a next-serial counter
  and a `HashMap` from `(String, String)` (app name, install platform) to an entry of `{ serial: u64, result:
  tokio::sync::watch::Receiver<Option<Result<Json, String>>> }`. Initialise it in `LegendaryCtx::new`. Add a
  `pub(crate) fn install_info_flights(&self)` accessor that returns the guard, like `held_sidecar_frames`. The entry
  struct may live in ctx.rs or library.rs (same crate). Leave the `new` signature and the builders unchanged, so the
  shell and the CLI compile untouched.
- **library.rs, in `get_install_info_bounded`'s async block, before any await.**
  - Lock the table. If an entry exists for (app_name, install_platform), clone its receiver, drop the lock and wait
    with `wait_for(Option::is_some)`.
    - If a value arrives, return its clone.
    - If the channel closes without one (the leader was dropped), go back to the top and try again; that caller
      may now become the leader.
    - Log one Debug line on joining: `Waiting for the 'legendary info' run already in flight for {app_name}`.
  - With no entry: take a serial, insert your receiver, drop the lock, and hold a drop guard.
  - The guard's `Drop` locks the table and removes the key only when the entry's serial is its own. This stops a
    later leader's entry from being removed.
  - Then run the existing retry loop exactly as it is today. Leave its log lines, the cache check, the status
    check, the retries and the error wording unchanged, so the golden replays stay byte-identical.
  - When the loop has its answer: drop the guard (which removes the entry) BEFORE sending `Some(answer.clone())`, then
    return the answer. A call that arrives after that is a new flight and hits the cache.
- **Things to keep.** Bounds are not part of the key; followers take the leader's bounds. Say so in the doc comment;
  production passes `ReadBounds::DEFAULT` everywhere except `launch_options`. The leader runs inline in its caller's
  future. Start no new task, thread or timer, so the Rust shutdown contract needs no new registrant; the run itself
  is still `call_runner`'s registered task. Hold no lock across an await.
- **Doc comments** on `get_install_info_bounded` and on the field: name the single flight, the key and the
  dropped-leader rule, and cite quick 261220-gss.

Run GREEN, then the existing replays: `golden_library_runner` in full (lone calls must be unchanged), and the
`flows_stub` and `runner_stub` targets.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-legendary --features harness --test golden_library_runner --test flows_stub --test runner_stub 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20   # every `test result: ok`, no FAILED/panicked/error [HEAD: the three new tests absent; RED run: A and C fail]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-legendary --features harness --test golden_library_runner -- 261220 single_flight --list 2>&1 | grep -c ': test$'   # the three new tests are listed [HEAD=0 EXPECT>=3]; name them so one of the filter words matches</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -v '^\s*//' src-tauri/crates/gamelib-legendary/src/library.rs | grep -c 'tokio::spawn\|std::thread::spawn\|thread::Builder'   # [HEAD=1 EXPECT==1 GUARD MUTATION: running the leader's loop inside a spawned task makes the count 2] the single flight starts no task or thread</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-legendary -- --check >/dev/null 2>&1; echo "rustfmt exit $?"   # [HEAD: exit 0 EXPECT: exit 0]. No prettier check: `npx prettier --file-info` reports `"inferredParser": null` for .rs files, so prettier formats none of this task's paths and a --check over them would be vacuous</automated>
  </verify>
  <done>Tests A, B and C pass and were seen failing first (A, C). Every golden_library_runner, flows_stub and runner_stub test passes. library.rs's spawn count is unchanged at 1. rustfmt is clean.</done>
</task>

<task type="auto">
  <name>Task 2: Keep the runner-level join covered below the new single flight</name>
  <files>src-tauri/crates/gamelib-legendary/tests/idle_bound.rs</files>
  <read_first>src-tauri/crates/gamelib-legendary/tests/idle_bound.rs lines 1-20 and 119-245</read_first>
  <action>
After Task 1, `joined_callers_share_one_idle_watch` (idle_bound.rs ~146) still passes, but for a different reason. Its
second `get_install_info_bounded` caller now joins at the single flight and never reaches `call_runner`. The
runner-level edge in its doc comment ("two identical unobserved runs joined into one spawn share one watch") is
therefore no longer exercised. A green test that proves nothing is the outcome to avoid. Two changes:

- **Rewrite the existing test's doc comment** to say what it proves now. Two concurrent get_install_info callers share
  one single flight (quick 261220-gss), so a silent child is spawned once and both callers get the same
  `legendary_info:idle-timeout`. Keep its assertions unchanged.
- **Add `joined_runs_below_the_single_flight_share_one_idle_watch`.** Use the same rig shape as
  `list_updateable_ends_a_silent_child_with_an_idle_timeout`: `Rig::new()`, `warm_up_the_stub`, `rig.sign_in()`, the
  silent case and `bounds(500)`. `tokio::join!` two `library::list_updateable_bounded` calls inside `within`.
  - Both answers equal
    `Err(UpdateCheckError::Run(RunError::IdleTimeout("legendary_list:idle-timeout".to_string())))`.
  - `rig.spawn_count()` is 1.
  - `wait_gone` on the one spawned pid.
  - Its doc comment carries the old runner-level wording.
  - Before relying on it, confirm by reading `list_updateable_bounded` that nothing above `run_legendary` coalesces
    it. If something does, drive two concurrent `runner::run_legendary` calls with identical unobserved
    `LegendaryCommand::plain("list").flag("--third-party")` runs instead (`run_legendary` is `pub`, runner.rs ~386).
- Update the file's module doc (lines 3-6) to match.

Then run the whole crate once, and clippy on the pinned toolchain the CI ratchet uses.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-legendary --features harness 2>&1 | grep -E '^test .*FAILED|panicked|^error|test result: FAILED' | tail -40   # [EXPECT: empty output] the whole crate passes, including idle_bound's new test</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-legendary --features harness --test idle_bound -- --list 2>&1 | grep -c 'joined_runs_below_the_single_flight_share_one_idle_watch: test'   # [HEAD=0 EXPECT==1]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-legendary --all-targets --features harness 2>&1 | grep -A3 -E '^(warning|error)' | grep -cE 'src/library.rs|src/ctx.rs|golden_library_runner.rs|idle_bound.rs'   # [EXPECT==0] no clippy finding in the touched files</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-legendary -- --check >/dev/null 2>&1; echo "rustfmt exit $?"   # [EXPECT: exit 0]. No prettier check: .rs has no prettier parser (`"inferredParser": null`)</automated>
  </verify>
  <done>The runner-level join is proved again by a test whose callers really reach `call_runner`. The old test's comment matches what it proves. The whole gamelib-legendary crate passes, with no clippy finding in the touched files and rustfmt clean.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: GamePage asks for install info once per title and platform</name>
  <files>src/frontend/screens/Game/GamePage/index.tsx, src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx</files>
  <read_first>src/frontend/screens/Game/GamePage/index.tsx lines 125-215 and 255-360; src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx (whole file, 142 lines); src/frontend/state/uiState.ts lines 20-80</read_first>
  <behavior>
    - Test 1 (RED at HEAD): connectivity `online`, and the legendary page mounts at `/gamepage/legendary/kib`. `getGameInfo` answers a new, equal object. Then an `epicLibrary` push of a new, equal object. Result: `window.api.getInstallInfo` was called exactly once, with `('kib', 'legendary', 'Windows', ...)`. At HEAD it is called at least twice: at mount, then again when the refetched `gameInfo` object replaces the old one.
    - Test 2 (control): after the mount, `getGameInfo` answers the game installed with `install.platform: 'Mac'`, and a library push delivers it. A second call follows, with platform `'Mac'`.
    - Test 3 (control): mount while connectivity is `offline`, giving zero calls. Set it `online`, giving exactly one call.
  </behavior>
  <action>
Test first. Create `__tests__/gamePageInstallInfoOnce.test.tsx` by copying the harness in
`gamePageLibraryRefetch.test.tsx`: the jsdom docblock, `jsdomNoticeEnv`, the i18next init, the Proxy `window.api`,
plain variables rather than `jest.fn()`, and `cleanup` plus `resetAllStores` in `afterEach`. Then:

- Mount at `/gamepage/legendary/kib` with a legendary `GameInfo` (`runner: 'legendary'`, `install: {}`).
- Record every `getInstallInfo` call's arguments. Answer with a minimal truthy install info whose `manifest` has
  non-zero `disk_size` and `download_size`. A null answer throws and swaps in the error page, and a zero-size one sets
  `notInstallable`.
- Set `useUiState.setState({ connectivity: { status: 'online', retryIn: 0 } })` in `beforeEach`. Test 3 overrides it.
- Run it at HEAD and record Test 1's call count in the SUMMARY (expected: at least 2).

Then fix the page (`index.tsx`):

- **The platform value.** At component level, beside the other derived values (~188-211), compute
  `installInfoPlatform` with the exact expression the effect uses today: the game's `install.platform`, else `'Mac'`
  when `is_mac_native && isMac`, else `'Windows'`. Use optional chaining on `install`. Keep TypeScript happy the way
  the current destructuring does.
- **The new effect** owns the `getInstallInfo` call. It returns early unless `status` is set and the current
  eligibility condition holds unchanged: `hasCapability(runner, 'hasStoreCatalog')`,
  `!hasCapability(runner, 'installManagedExternally')`, `!notSupportedGame`, `!notInstallable`,
  `!thirdPartyManagedApp` and `!isOffline`. Keep its `.then` and `.catch` bodies byte-for-byte: the `Cannot get game
  info` throw, the zero-size check calling `setNotInstallable(true)`, `setGameInstallInfo`, `console.error`,
  `window.api.logError` and `setHasError`.
- **The superseded guard.** Add a local flag that the effect's cleanup sets. The `.then` and `.catch` return early when
  it is set, so an answer for a platform the page has moved off is never applied.
- **Dependencies:** primitives only: `appName`, `runner`, `installInfoPlatform`, `Boolean(status)` (bind it to a
  const), `thirdPartyManagedApp`, `notSupportedGame`, `notInstallable` and `isOffline`. Leave out the library arrays,
  the `gameInfo` object and `settingsModalProps.isOpen`. Because `hasError` is sticky and the Rust cache answers an
  unchanged key with the same info, dropping those triggers loses nothing.
- **The old effect** (299-359) keeps only the `requestGameSettings` part, with its current guard and dependency list
  unchanged. Remove the destructuring that served only the install-info call.
- Add a one-line comment on the new effect citing quick 261220-gss: one ask per title and platform per page open.

Run the new test (GREEN), the two neighbouring GamePage suites, `pnpm codecheck`, and the scoped prettier check.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx src/frontend/screens/Game/GamePage/__tests__/gamePageGate.test.tsx 2>&1 | grep -E '^(Tests|Test Suites):|●' | head -20   # [HEAD: new suite absent; gamePageLibraryRefetch 5/5 pass. EXPECT: 3 suites passed, 0 failed]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && pnpm codecheck 2>&1 | grep -E 'error TS' | head -20   # [EXPECT: empty output]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx prettier --check src/frontend/screens/Game/GamePage/index.tsx src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx 2>&1 | tail -2   # both paths report `"ignored": false, "inferredParser": "typescript"` under --file-info (checked 2026-12-20) [HEAD: index.tsx passes. EXPECT: All matched files use Prettier code style!]</automated>
  </verify>
  <done>A legendary page open while online asks for install info once across a game-info refetch and a library push. A platform change and an offline-to-online change each ask again. Settings still load as before. The new suite and both neighbouring GamePage suites pass, codecheck is clean, and prettier passes on both files.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer -> sidecar -> Rust `legendary_get_install_info` | app name and platform cross here. The lib.rs arm already refuses an unsafe app name and any platform outside Win32/Windows/Mac; the flight key uses only the validated values |
| Rust process exit | the shutdown drain waits on registrants. The single flight starts no task, so it adds none |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261220-gss-01 | Denial of service | follower waiting on a dropped leader (library.rs single flight) | medium | mitigate | a closed channel with no value sends the follower back to the table to lead its own run; Task 1 Test C under a 10 s timeout |
| T-261220-gss-02 | Tampering (integrity) | one platform's answer handed to a caller of another | low | mitigate | the key is (app_name, install_platform); Task 1 Test B makes two runs for two platforms |
| T-261220-gss-03 | Denial of service | flight table growth | low | mitigate | the drop guard removes the entry on completion and on cancellation, only when the serial is its own; the key space is the validated app names times three platforms |
| T-261220-gss-04 | Denial of service | exit contract (Rust shutdown) | low | mitigate | the leader runs inline in its caller's future; no new task, thread or timer. Task 1's spawn-count gate stays at 1 |
| T-261220-gss-05 | Tampering (integrity) | GamePage applying a superseded install-info answer | low | mitigate | the effect's cleanup flag drops a `.then`/`.catch` result after the key changed |
| T-261220-gss-SC | Tampering | npm/pip/cargo installs | low | accept | no package is added or upgraded by this plan |
</threat_model>

<verification>
- `cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-legendary --features harness 2>&1 | grep -E '^test .*FAILED|panicked|^error|test result: FAILED' | tail -40` prints nothing [EXPECT: empty output].
- `cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo check --manifest-path src-tauri/Cargo.toml -p gamelib-shell 2>&1 | grep -E '^error' | head` prints nothing. The shell still builds a `LegendaryCtx` through the unchanged `new`.
- The three GamePage suites pass, `pnpm codecheck` is clean, and prettier passes on the two TSX paths.
- `git status --short` shows none of the unrelated dirty files (`92.3-HUMAN-UAT.md`, `.planning/debug/*`, the `.dmg`, other `.planning/quick-batches/` dirs) staged or committed. Commit only the paths in `files_modified` plus this plan's SUMMARY, by name.
</verification>

<success_criteria>
- Concurrent asks for one title and platform share one status check, one `legendary info` run and one `Getting more details` line, whoever asks (page, download dialog, install, update, launch).
- A caller is never stranded by a cancelled first caller.
- A GamePage open asks once per title and platform instead of once per gameInfo/library object change.
- No lone-call behaviour changes: every existing gamelib-legendary test and both existing GamePage suites pass.
</success_criteria>

## Decision for user

None needed. One finding to note: the todo says each of the 2-4 lines was a separate legendary process. That is
probably not so. The runner already joined overlapping identical runs into one spawn and logged `Running command:` once
per caller. The real repeats were the Epic status-page fetch (and, when Epic is down, its offline notification), the log
lines and the IPC, plus an occasional real second run in a narrow race. This plan removes all of them. Live confirmation
(one `Getting more details` line per page open in `gamelib.log`) can ride the next live gate; it is not needed to close
the todo.

<output>
Create `.planning/quick/261220-gss-one-game-page-runs-legendary-info-for-the-same-title-two-to/261220-gss-SUMMARY.md` when done
</output>
