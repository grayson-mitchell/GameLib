---
phase: quick-261227-hqg
plan: 01
type: execute
wave: 1
depends_on: []
autonomous: true
files_modified:
  - src-tauri/crates/gamelib-steamfiles/src/readers.rs
  - src-tauri/crates/gamelib-steamfiles/tests/readers.rs
  - src-tauri/crates/gamelib-steamlaunch/src/launch_miss.rs
  - src-tauri/crates/gamelib-steamlaunch/src/lib.rs
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/ctx.rs
  - src-tauri/crates/gamelib-steamlaunch/src/prod.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_launch_watch.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
  - src/common/types/steam.ts
  - src/frontend/state/SteamRequestNotice.ts
  - src/frontend/state/__tests__/SteamRequestNotice.test.ts
  - src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx
  - src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx
  - public/locales/en/gamelib.json
  - meta/i18nCatalogPresenceBaseline.json
  - src/frontend/screens/Game/GamePage/playTimeSummary.ts
  - src/frontend/screens/Game/GamePage/usePlayTime.ts
  - src/frontend/screens/Game/GamePage/__tests__/playTimeSummary.test.ts
must_haves:
  truths:
    - "A Steam launch whose start window ends while Steam is updating the game shows a notice that says so and tells the user to press Play when the update finishes"
    - "A Steam launch whose start window ends with no game, while the Steam client is signed in to another account than GameLib, shows a notice that says the accounts differ"
    - "Any other Steam launch that showed Launching and whose start window ends with no game shows a plain notice that the game did not seem to start, also when either account cannot be read"
    - "A launch that is stopped, handed back to the poller, followed as playing, or not watchable shows none of these notices"
    - "No launch notice shows while the last RunningAppID read names this game, on any OS"
    - "No Steam account name and no SteamID reaches the log, the notice payload or the UI"
    - "A Steam last-played time in the future shows as now in the footer line and as today in the tooltip"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamlaunch/src/launch_miss.rs"
      provides: "Why a watched launch ended with no game, and the notice for it"
      contains: "launch-steam-updating"
    - path: "src-tauri/crates/gamelib-steamfiles/src/readers.rs"
      provides: "The SteamID64 of the Steam client's current user, from loginusers.vdf, never a name"
      contains: "read_loginusers_current_id64"
    - path: "src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx"
      provides: "The three launch notice texts in the existing bottom-right stack"
      contains: "launch-steam-other-account"
    - path: "src/frontend/screens/Game/GamePage/playTimeSummary.ts"
      provides: "The cap on a future Steam last-played time"
      contains: "nowMs"
  key_links:
    - from: "src-tauri/crates/gamelib-steamlaunch/src/watch.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/launch_miss.rs"
      via: "Watch::finish reports a miss after the fallback done, only when the start window ended the search"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/launch_miss.rs"
      to: "src/frontend/state/SteamRequestNotice.ts"
      via: "the existing steamRequestNotice channel with a closed kind and the shared notice seq"
    - from: "src/frontend/state/SteamRequestNotice.ts"
      to: "src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx"
      via: "useSteamRequestNotice store, read by the request slot"
    - from: "src/frontend/screens/Game/GamePage/usePlayTime.ts"
      to: "src/frontend/screens/Game/GamePage/playTimeSummary.ts"
      via: "playTimeFacts takes nowMs; line and tooltip both read facts.lastPlayedMs"
---

<objective>
Fix three Steam launch todos: a launch that Steam holds for an update, a launch under the wrong Steam account, and a last-played time in the future.

Purpose: a Steam launch that ends without a game now goes back to Play with no word to the user, and the game page can say "last played in 12 hours".
Output: one new Rust module that names why a watched launch ended with no game, three notice kinds in the existing toast stack, one new `loginusers.vdf` read, and a cap on future last-played times.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
Todos (read in full; do not edit them):
@.planning/todos/pending/2026-12-25-steam-launch-times-out-while-steam-updates-the-game.md
@.planning/todos/pending/2026-12-25-steam-launch-under-the-wrong-account-fails-silently.md
@.planning/todos/pending/2026-12-25-steam-last-played-shown-in-the-future.md

Load `Skill("gamelib-conventions")` for the verify and Rust shutdown rules. This plan spawns no process and adds no timer or exit work.
</context>

<causes>
None of the three is fixed yet. Read from the code on 2026-12-27.

**1. Steam updating at launch.** The watch gives up after `start_window` (90 s, `src-tauri/crates/gamelib-steamlaunch/src/watch.rs:468`). `run_posix` (`watch.rs:1150`) and `run_win32` (`watch.rs:1205`) only log `no process within start window` and return. `Watch::finish` (`watch.rs:1517-1540`) then logs `not detected running; ending Launching` and sends `done`. Nothing reads the app manifest, and no notice is pushed.

**2. Wrong Steam account.** The same exit. Nothing in `gamelib-steamlaunch` compares accounts. Both ids are readable today: GameLib's through `SessionPolicy::persisted_steam_id64` (`src-tauri/crates/gamelib-steamsvc/src/session.rs:545`), and the client's as the key of the user that `loginusers_offline_mode` already picks out of `loginusers.vdf` (`src-tauri/crates/gamelib-steamfiles/src/readers.rs:297-324`).

**3. Last played in the future.** `playTimeFacts` passes Steam's seconds through unchanged (`src/frontend/screens/Game/GamePage/playTimeSummary.ts:41`), `relativeTimeParts` answers a positive number for a future time (`playTimeSummary.ts:74-76`), and the tooltip formats the same value (`usePlayTime.ts:131`). The todo's measured value less the 13 h NZDT offset is 19:03:11 on 25 Dec, one second after GameLib logged the game's end at 19:03:10. So Steam wrote local time as if it were UTC.
</causes>

<evidence_rules>
What the repo already reads as update state. Reuse these functions; do not write a second copy of the flags.

| Evidence in the ACF | Where it is interpreted | Used here as |
| --- | --- | --- |
| `StateFlags` 0x100 (UpdateRunning) or 0x400 (UpdateStarted) | `is_update_running`, `src-tauri/crates/gamelib-steampoll/src/update.rs:39` | Steam is updating |
| `StateFlags` 0x2 (UpdateRequired), a different `TargetBuildID`, or a scheduled update with bytes left | `is_acf_update_pending`, `src-tauri/crates/gamelib-steampoll/src/acf_state.rs:239` | pending; counts as updating only with `BytesToDownload` above `BytesDownloaded` |
| `StateFlags` 0x4 (FullyInstalled) with old byte counters | doc of `is_acf_update_pending`: Steam leaves the last download's counters behind | not an update |

`src-tauri/crates/gamelib-steampoll/src/win_live.rs:1-30` records that Windows Steam writes `StateFlags` 2, then 1026 (0x402) with the byte totals at setup, and rewrites the bytes only at the end. That was measured for installs. **What the ACF shows during an update that a launch started was never measured, and it cannot be measured in this run.** It is owed as a live check, below.
</evidence_rules>

<decisions>
- **Decide at the end of the start window, not earlier.** A short update that finishes inside the 90 s still ends in a game the watch follows, as today. This is the operator's decision of 2026-12-27: end the launch with a notice, no progress display.
- **Order of reasons:** an update running now; then different accounts; then an update pending with bytes left; then the plain notice. The account comes before the pending case because an account that does not own the game also leaves an update pending for ever.
- **One notice mechanism:** the existing `steamRequestNotice` channel, its shared `NoticeSeq`, and the request slot of `SteamEngineLaunchNotice` (sketch 006: one bottom-right stack; the 8 s countdown waits until GameLib is in front). No dialog, no OS notification, no window raise.
- **Only the start window ending gives a notice.** "No install folder", the win32 bail while Steam reports the game running, a Stop, the poller hand-back, shutdown and a panic give none: there GameLib does not know that the game failed to start.
- **A game that Steam reports running gives no notice, even at the window's end.** Two gaps would otherwise allow one. On win32 the window can end on a look that did read this appId, when that look's scan failed or was empty. On Linux the watch asks only the poller, whose value can be 5 s old. So the win32 loop does not count such a look as a miss, and on every OS `missed` first reads the RunningAppID afresh and stops when it names this game. The existing op also covers macOS, where it scans for a process under Steam's libraries, because Mac Steam writes no RunningAppID.
- **The updating todo's Downloads view question is deferred to the owed live check.** The todo also asks to check that the Downloads view shows Steam's own update. That needs a real update, so it is part of Windows check 1 below. The operator's decision has no progress display, so nothing in that view changes here.
- **Soft wording for the plain notice** ("doesn't seem to have started"). On macOS Steam reports no RunningAppID, so a game that runs outside its install folder also ends the window. A flat "did not start" would be false for it.
- **One account source on every OS:** `loginusers.vdf`, through the existing reader. The comparison uses SteamID64 numbers only.
- **Last played:** cap at now. No separate skew threshold is needed, because a value a few seconds ahead also becomes now.
</decisions>

<tasks>

<task type="tracer">
  <name>Task 1: A launch that ends with no game tells the user, and says when Steam is updating (end to end)</name>
  <files>src-tauri/crates/gamelib-steamlaunch/src/launch_miss.rs, src-tauri/crates/gamelib-steamlaunch/src/lib.rs, src-tauri/crates/gamelib-steamlaunch/src/watch.rs, src-tauri/crates/gamelib-steamlaunch/src/direct.rs, src-tauri/crates/gamelib-steamlaunch/src/ctx.rs, src-tauri/crates/gamelib-steamlaunch/tests/golden_launch_watch.rs, src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs, src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs, src/common/types/steam.ts, src/frontend/state/SteamRequestNotice.ts, src/frontend/state/__tests__/SteamRequestNotice.test.ts, src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx, src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json</files>
  <read_first>
    - `src-tauri/crates/gamelib-steamlaunch/src/watch.rs` lines 90-115, 510-530, 1064-1215, 1510-1567, and the test module from line 1746 (`Fake`, `ctx`, `host`)
    - `src-tauri/crates/gamelib-steamlaunch/src/direct.rs` lines 95-125, 395-440 (`NoticeSeq`), 515-546 (how `steampoll_acf_read_update` is called), 1242-1256 (`push_notice`)
    - `src-tauri/crates/gamelib-steamlaunch/src/ctx.rs` lines 85-140
    - `src-tauri/crates/gamelib-steamlaunch/tests/golden_launch_watch.rs` lines 74-100, 191-290, 380-470
    - `src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx` lines 59-110, 760-885, 924-945
  </read_first>
  <behavior>
    Rust, pure (in `launch_miss.rs`), over the ACF update fields:
    - flags 1026, 1030 and 1282: updating, whatever the byte counters say
    - flags 6 with BytesToDownload above BytesDownloaded: updating
    - flags 6 with both counters 0: not started
    - flags 4 with equal, non-zero counters left over from an old download: not started
    - no fields at all (no manifest, or a failed read): not started
    Rust, whole watch (in the `watch.rs` test module), on `darwin` and on `win32`, with a short poll and start window:
    - the window ends and the ACF reads 1026: frames `launching`, `done`, then exactly one `steamRequestNotice` of kind `launch-steam-updating`, sent after the `done`; its payload has the keys appId, title, kind and seq and no other
    - the window ends and there are no fields: one notice of kind `launch-not-started`
    - Stop during the window: no notice
    - the poller reports the game as the window ends: no notice
    - on `win32`, every RunningAppID read names the game, every scan fails and the poller still answers 0: frames `launching`, `done`, and no notice
    - on `linux`, the poller answers 0 to the end but the fresh RunningAppID read names the game: frames `launching`, `done`, and no notice
    Rust, goldens (in `golden_launch_watch.rs`): a miss is reported in exactly three recorded cases, `watch--posix-never-detected-start-window`, `watch--posix-scan-failures-before-playing-wait-out-the-window` and `watch--win32-never-detected-start-window`, once each, and in no other case, including the in-memory already-running variant.
    Frontend: the store accepts both kinds; the toast shows the exact sentences below; an unknown kind is still dropped.
  </behavior>
  <action>
    Create `launch_miss.rs` and declare it in `lib.rs` with a one-line comment like its neighbours. It holds: the notice kind constants `launch-steam-updating` and `launch-not-started`; a pure classifier over an optional `gamelib_steampoll::acf_state::AcfUpdateFields` that calls `is_update_running` and `is_acf_update_pending` and compares the byte counters, per the evidence and decision sections above; a narrow trait `LaunchMisses` with one method, `missed`, taking the `LaunchCtx` and the appId; and its production implementation `MissNotice`, which holds the shared `NoticeSeq`.

    `MissNotice::missed` never fails and never panics. It returns at once when the ctx is shutting down. It then does one fresh RunningAppID read through `ctx.poll` (`steampoll_read_running_app_id`, `strict` false, with the constant that `watch.rs` already has, made visible to the crate) and returns without a notice when the answer is this appId; a failed read counts as not naming it. This read belongs in `missed` and not in `finish`, because the goldens compare every poll op a watch makes. Next it reads the update fields through `ctx.poll` with the existing `steampoll_acf_read_update` op, source `native`, with the Steam root from the `defaultSteamPath` global setting read the way `acf_buildid` in `direct.rs` reads it, and null bottle and bridge roots, since only a launch through native Steam is watched here. A missing setting, a refused op or a reply that does not decode counts as no fields. It then pushes the notice and logs one INFO line with the appId and the kind only.

    In `direct.rs`, split the emit out of `push_notice` into a public helper that takes the ctx, the `NoticeSeq`, the appId and the kind (title from the library entry, next seq, the `steamRequestNotice` frame). `push_notice` calls it and keeps its own log line; `MissNotice` calls it too. Do not add another channel or sequence.

    In `watch.rs`, add a `misses` field to `WatchHost`, holding an `Arc<dyn LaunchMisses>`. `WatchHost::new` takes the notice seq as a second argument and builds `MissNotice`; pass the direct host's seq at `ctx.rs:94`, and update the host table in the `ctx.rs` module doc. Add a flag to `RunState` that `run_posix` and `run_win32` set at the two places that log `no process within start window`; `run_posix` does not set it when it is following a game that was already running at Play, and `run_win32` does not set it when the look that ended the window read this appId. In `finish`, when the fallback `done` was sent and that flag is set, call `missed` after the claim release and before the run is marked settled, so the notice follows the `done` and the watch's registrant is still held. Update the module doc's wire paragraph to say that the start window now also gives a notice. Every other end stays silent.

    Test hosts: give the `WatchHost` literals in `golden_direct_launch.rs` and `launch_handoff.rs` a reporter that does nothing. In `golden_launch_watch.rs`, record misses in `World` and check them inside `replay_at_oracle_home` against the three case names. The recorded JSON files do not change: the golden host records the call and pushes nothing. In the `watch.rs` test `Fake`, collect `steamRequestNotice` payloads apart from the status frames, answer the ACF update op and `steampoll_read_running_app_id` from fields a test sets (the second is 0 by default, as now), let a test make every scan fail, and answer the notice seq op with a number.

    Frontend: add both kinds to the union in `src/common/types/steam.ts`, to the closed set in `SteamRequestNotice.ts`, and to the type, the list and the `requestBody` switch in `SteamEngineLaunchNotice/index.tsx`. Texts, both with the game param: key `steam.launch.updating`, "Steam is updating {{game}}. Press Play when the update finishes."; key `steam.launch.notStarted`, "{{game}} doesn't seem to have started. Check Steam for a message, then press Play again." Icons: the hourglass for the updating kind, the warning triangle for the plain one. Both keep the normal 8 s auto-hide and have no action button.

    Add the two strings under a new `steam.launch` block in `public/locales/en/gamelib.json`, in key order, or let `pnpm i18n` add them. Then regenerate the presence baseline with `LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib`; never edit that file by hand. No other locale changes.
  </action>
  <verify>
    <automated>bash -o pipefail -c 'cd src-tauri && cargo test -p gamelib-steamlaunch 2>&1 | grep -E "FAILED|panicked|^error|^test result" | tail -40'</automated>
    <automated>bash -o pipefail -c 'npx jest --runTestsByPath src/frontend/state/__tests__/SteamRequestNotice.test.ts src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx src/frontend/dev/__tests__/noticePreview.test.ts 2>&1 | tail -20'</automated>
    <automated>bash -o pipefail -c 'pnpm codecheck 2>&1 | tail -20 && pnpm lint-translations:gamelib 2>&1 | tail -2 && pnpm i18n-churn-guard 2>&1 | tail -3'</automated>
    <automated>bash -c 'cd src-tauri && cargo fmt -p gamelib-steamlaunch -- --check'</automated>
    <automated>npx prettier --check src/common/types/steam.ts src/frontend/state/SteamRequestNotice.ts src/frontend/state/__tests__/SteamRequestNotice.test.ts src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx meta/i18nCatalogPresenceBaseline.json</automated>
    `public/locales/en/gamelib.json` is prettier-ignored (checked with `--file-info`), so it is left out: a check there proves nothing. Match the indentation and key order by hand.
  </verify>
  <done>A Steam launch whose start window ends with no game sends `done` and then one notice, "updating" when the manifest says so and the plain one otherwise. All 23 launch_watch goldens pass with their recordings unchanged, and the toast shows both sentences.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Say so when the Steam client is signed in to another account than GameLib</name>
  <files>src-tauri/crates/gamelib-steamfiles/src/readers.rs, src-tauri/crates/gamelib-steamfiles/tests/readers.rs, src-tauri/crates/gamelib-steamlaunch/src/launch_miss.rs, src-tauri/crates/gamelib-steamlaunch/src/watch.rs, src-tauri/crates/gamelib-steamlaunch/src/prod.rs, src/common/types/steam.ts, src/frontend/state/SteamRequestNotice.ts, src/frontend/state/__tests__/SteamRequestNotice.test.ts, src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx, src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json</files>
  <read_first>
    - `src-tauri/crates/gamelib-steamfiles/src/readers.rs` lines 276-324 and 442-471
    - `src-tauri/crates/gamelib-steamfiles/tests/readers.rs` lines 438-510 (the `loginusers` fixtures)
    - `src-tauri/crates/gamelib-steamlaunch/src/prod.rs` lines 269-287 (`services::current()`)
    - `src-tauri/crates/gamelib-steaminstall/tests/log_hygiene.rs` lines 25-55 (the capturing logger)
  </read_first>
  <behavior>
    Reader:
    - two users: the id of the one marked MostRecent, whatever the file order; key case does not matter
    - one unmarked user: that user's id; several unmarked users: nothing
    - a key that is not a number, or is not above the SteamID64 base: nothing
    - a missing, truncated or empty file: nothing
    - `read_loginusers_offline_mode` gives the same answers as before
    Classifier, with the two ids:
    - an update running and different ids: updating
    - different ids, no update running (also with one pending and bytes left): other account
    - equal ids, or either id unknown: the Task 1 answers
    Whole watch, over a temporary Steam root with a real `config/loginusers.vdf` of two users whose AccountName and PersonaName are marker strings, GameLib's id being the user that is not most recent:
    - exactly one notice, kind `launch-steam-other-account`
    - neither the payload nor any captured log record, at any level, contains a marker string or either SteamID64
    - the same root with GameLib's id unknown, and with the file missing: kind `launch-not-started`
  </behavior>
  <action>
    In `readers.rs`, move the "which user" choice (MostRecent, else the only user) out of `loginusers_offline_mode` into one private helper that also gives the user's key. Keep the size and depth limits. Add public `read_loginusers_current_id64`, which takes the path and answers an optional u64: the picked user's key, only when it is an individual SteamID64 above `STEAM_ID64_BASE`. It returns nothing else, so a name cannot leave the reader. Say that in its doc comment. No new op in `lib.rs` is needed, because the caller is Rust.

    In `prod.rs`, add a function that answers GameLib's SteamID64 as a u64, from `gamelib_steamsvc::services::current()` and its policy's `persisted_steam_id64`; no services, no id or an id that does not parse is `None`.

    In `launch_miss.rs`, give `MissNotice` a second part: a shared closure that answers GameLib's SteamID64, filled with the `prod.rs` function in `WatchHost::new`, so tests can set it. Add the kind `launch-steam-other-account` and extend the classifier with the two optional ids, in the order the decisions section gives. Ask for GameLib's id first, and read `config/loginusers.vdf` under the Steam root only when there is one. Two known, different ids mean another account; anything unknown never does.

    Never put an id, a name or the file's path in a log line, an error or the payload. The log line stays the appId and the kind.

    In the `watch.rs` tests, let `Fake` answer `global_settings` with a `defaultSteamPath` a test sets. Install a capturing `log::Log` once per test binary; no other test in this crate sets a logger.

    Frontend, in the same places as Task 1: the kind `launch-steam-other-account`, key `steam.launch.otherAccount`, text "{{game}} doesn't seem to have started: Steam is signed in to a different account than GameLib. Switch accounts in Steam, then press Play again.", with the sign-in arrow icon that request notices already use by default. Add the English string and regenerate the presence baseline as in Task 1.
  </action>
  <verify>
    <automated>bash -o pipefail -c 'cd src-tauri && cargo test -p gamelib-steamfiles -p gamelib-steamlaunch 2>&1 | grep -E "FAILED|panicked|^error|^test result" | tail -50'</automated>
    <automated>bash -o pipefail -c 'npx jest --runTestsByPath src/frontend/state/__tests__/SteamRequestNotice.test.ts src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx 2>&1 | tail -20'</automated>
    <automated>bash -o pipefail -c 'pnpm codecheck 2>&1 | tail -20 && pnpm lint-translations:gamelib 2>&1 | tail -2 && pnpm i18n-churn-guard 2>&1 | tail -3'</automated>
    <automated>bash -c 'cd src-tauri && cargo fmt -p gamelib-steamfiles -p gamelib-steamlaunch -- --check'</automated>
    <automated>npx prettier --check src/common/types/steam.ts src/frontend/state/SteamRequestNotice.ts src/frontend/state/__tests__/SteamRequestNotice.test.ts src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx meta/i18nCatalogPresenceBaseline.json</automated>
    `public/locales/en/gamelib.json` is prettier-ignored, as in Task 1.
  </verify>
  <done>Two known, different accounts give the other-account notice; an unreadable account gives the plain one. A test proves that no account name and no SteamID64 reaches the log or the payload.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Never show a Steam last-played time in the future</name>
  <files>src/frontend/screens/Game/GamePage/playTimeSummary.ts, src/frontend/screens/Game/GamePage/usePlayTime.ts, src/frontend/screens/Game/GamePage/__tests__/playTimeSummary.test.ts</files>
  <behavior>
    With `nowMs` = the todo's now (1798178955 s) and Steam's value 1798225391 s (12.9 h ahead):
    - `playTimeFacts` answers `lastPlayedMs` equal to `nowMs`
    - `relativeTimeParts` of that is 0 minutes, which `Intl.RelativeTimeFormat` for `en` with `numeric: 'auto'` prints as "this minute", as for a game that has just ended
    - the tooltip date, formatted from the same value, is the day of `nowMs`
    - a value a full 13 h ahead gives the same result
    A past Steam value is unchanged. A value of 0 or none is still null. GameLib's own timestamps (`local`) are unchanged.
  </behavior>
  <action>
    Add a required `nowMs` parameter to `playTimeFacts`, so the type check finds every caller, and cap the Steam `lastPlayedMs` at it. In a short comment, say that Steam on Windows was seen to write local time as if it were UTC, so east of UTC the value is ahead by the offset. Do not cap the `local` branch and do not change `relativeTimeParts`.

    In `usePlayTime.ts`, read the clock once per render and use that value for both `playTimeFacts` calls and for `relativeTimeParts`. The line and the tooltip both read `facts.lastPlayedMs`, so both follow. No new text and no locale change.

    Leave `librarySort.ts` alone: it orders by Steam's raw value and shows no text. Update the existing `playTimeFacts` tests for the new parameter.
  </action>
  <verify>
    <automated>bash -o pipefail -c 'npx jest --runTestsByPath src/frontend/screens/Game/GamePage/__tests__/playTimeSummary.test.ts src/frontend/screens/Library/__tests__/librarySort.test.ts 2>&1 | tail -20'</automated>
    <automated>bash -o pipefail -c 'pnpm codecheck 2>&1 | tail -20'</automated>
    <automated>npx prettier --check src/frontend/screens/Game/GamePage/playTimeSummary.ts src/frontend/screens/Game/GamePage/usePlayTime.ts src/frontend/screens/Game/GamePage/__tests__/playTimeSummary.test.ts</automated>
  </verify>
  <done>With the todo's own numbers the footer reads "last played this minute" and the tooltip shows today's date.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam's files to GameLib | `loginusers.vdf` and the ACF are written by another program and hold account names |
| Rust to renderer | the notice payload crosses into the UI |

## STRIDE Threat Register (ASVS level 1, block on high)

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-hqg-01 | Information disclosure | `readers.rs`, `launch_miss.rs` | high | mitigate | The reader returns an optional u64 only, the payload is appId, title, kind and seq, and the log line is the appId and the kind. Task 2's test plants marker names and checks the payload and every captured log record |
| T-hqg-02 | Denial of service | oversized or malformed `loginusers.vdf` or ACF | low | mitigate | The existing readers' limits (1 MiB and depth 16; 4 MiB) stay, and every failure falls back to the plain notice |
| T-hqg-03 | Tampering | notice kind and title in the renderer | low | mitigate | The closed kind set and the payload checks in `SteamRequestNotice.ts` stay, and the title is rendered as React text |
| T-hqg-04 | Spoofing | a stale `loginusers.vdf` names the wrong current user | low | accept | The notice only advises; nothing is launched, changed or signed in because of it |
| T-hqg-SC | Tampering | npm and cargo installs | low | accept | No package is added |
</threat_model>

<verification>
- All `<automated>` commands pass. Paths are relative to the checkout root.
- In a fresh worktree, use a private `CARGO_TARGET_DIR`. A target shared across worktrees can run stale test binaries.
- `git diff --stat` shows only the files in `files_modified`: no golden JSON, no todo file, no `STATE.md` or `ROADMAP.md`.
- If a sibling item merged first and changed `meta/i18nCatalogPresenceBaseline.json`, regenerate it with the command in Task 1 instead of merging it by hand.
</verification>

<success_criteria>
- A Steam launch that showed Launching and whose start window ends with no game always says so in one toast: updating, other account, or the plain notice.
- No notice appears for a launch that worked, was stopped, or could not be watched.
- No account name and no SteamID appears in the log or the UI.
- The game page never shows a last-played time in the future.
</success_criteria>

## Owed live checks (operator; none run here)

**Windows**
1. Play a game that Steam must update first, with an update longer than 90 s. Expect "Steam is updating ..." when Launching ends. While it runs, note `StateFlags`, `BytesToDownload` and `BytesDownloaded` in `steamapps\appmanifest_<appId>.acf`. This is the measurement the todo asks for. If `StateFlags` has neither 0x100 nor 0x400 during the update and no bytes are left, the plain notice shows instead and the rule needs that new fact. During the same update, look at GameLib's Downloads view and note whether it shows Steam's own update, with or without progress. The todo asks for this too; if the view does not show it, file a todo for it.
2. The same with the update paused in Steam. The same notice is expected.
3. Sign Steam in to an account that does not own the game and press Play. Expect the different-account notice after 90 s, and no account name in `gamelib.log`.
4. Play a game for a few minutes and quit. Expect "last played this minute" in the footer and today's date in the tooltip.

**macOS**
1. Checks 1 and 3, with Mac Steam.
2. Play a game that runs from outside its install folder (a separate launcher). After 90 s the plain notice can appear although the game runs. That is why its wording is soft; report how often it happens.
3. After playing, compare `LastPlayed` in `localconfig.vdf` with the clock: does Mac Steam also write local time?

**Linux**
1. Checks 1 and 3, with Linux Steam.
2. The same `LastPlayed` comparison.

## Known limit

East of UTC, a skewed last-played value stays ahead of the clock for as long as the offset (13 h in NZDT). For that time the line keeps saying "this minute", and afterwards it counts from too late a time. West of UTC the same skew would put the value in the past, where it cannot be told from a true one. An exact time would need GameLib's own end-of-session record for Steam games, the todo's other option, which is not planned here.

<output>
Create `.planning/quick/261227-hqg-steam-launch-fix-three-todos-in-planning-todos-pending-read/261227-hqg-SUMMARY.md` when done, with the owed live checks copied into it.
</output>
