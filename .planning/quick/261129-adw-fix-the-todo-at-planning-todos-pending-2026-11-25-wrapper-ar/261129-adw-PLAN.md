---
phase: quick-261129-adw
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/builders/wrappers.rs
  - src-tauri/crates/gamelib-launch/src/builders/gamescope.rs
  - src-tauri/crates/gamelib-launch/src/prepare/launch.rs
  - src-tauri/crates/gamelib-launch/src/lib.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/deltas.json
  - src/backend/storeManagers/storeManagerCommon/games.ts
  - .planning/todos/pending/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md
  - .planning/todos/completed/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md
files_deleted:
  - .planning/todos/pending/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md
autonomous: true

must_haves:
  truths:
    - "A launch whose wrapper command N has an unbalanced quote (or a lone trailing backslash) in its Arguments is refused by prepareLaunch with a failureReason that names wrapper command N, on Linux, macOS and Windows, so the legendary, gog, nile and sideload managers show it in their Launch aborted dialog"
    - "A Linux launch with gamescope enabled whose Additional Options has an unbalanced quote is refused by prepareLaunch (success false, a failureReason naming the Gamescope additional options) instead of rejecting with shlex's raw 'Got EOF while in a quoted string'"
    - "launch_setup_wrappers on the same input rejects with 'launch_setup_wrappers:' plus the named message, never shlex's raw text"
    - "No new message carries the text the user typed (the arguments, the additional options) or the wrapper exe path; only a 1-based row number is interpolated"
    - "No launch that worked before fails now: prepareLaunch refuses only input setupWrappers or buildGameScopeCommand would already have rejected"
    - "golden/builders and golden/gamescope still replay, with exactly the 9 changed rows recorded as replace deltas; the shlex-split-* rows (npm shlex's own messages) are unchanged"
    - "The sideload launchGame reads the prepareLaunch refusal before it calls prepareWineLaunch or setupWrappers"
  artifacts:
    - path: "src-tauri/crates/gamelib-launch/src/builders/wrappers.rs"
      provides: "UnreadableSetting (WrapperArgs { index, cause } / GamescopeOptions { cause }) with message(); ShlexError::problem(); check_wrapper_options; setup_wrappers returning UnreadableSetting"
      contains: "pub enum UnreadableSetting"
    - path: "src-tauri/crates/gamelib-launch/src/prepare/launch.rs"
      provides: "the wrapper-options refusal before the non-Linux return, and the gamescope build error answered as a refusal reply"
      contains: "check_wrapper_options"
    - path: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json"
      provides: "replace deltas for wrappers-pairwise-010, -012, -018 result.json"
      contains: "wrappers-pairwise-010"
    - path: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/deltas.json"
      provides: "replace deltas for cmd-pairwise-004, -006, -009, -016, -019, -022 result.json"
      contains: "cmd-pairwise-004"
    - path: ".planning/todos/completed/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md"
      provides: "the closed todo with its Resolution section"
      contains: "## Resolution (quick 261129-adw"
  key_links:
    - from: "src-tauri/crates/gamelib-launch/src/prepare/launch.rs (prepare_launch)"
      to: "wrappers::check_wrapper_options"
      via: "called on the decoded settings.wrapperOptions before the `platform != Platform::Linux` early return"
      pattern: "check_wrapper_options"
    - from: "wrappers::setup_wrappers"
      to: "wrappers::check_wrapper_options"
      via: "one shared per-entry split helper, so the row numbering of the dispatch error and the prepare refusal cannot diverge"
      pattern: "WrapperArgs"
    - from: "PrepareLaunchReply.failure_reason"
      to: "showDialogBoxModalAuto in legendary/gog/nile/storeManagerCommon games.ts"
      via: "the existing launchAdapters.prepareLaunch failureReason pass-through (unchanged)"
      pattern: "launchPrepFailReason"
---

<objective>
Close the todo `2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md` (severity minor): an unbalanced
quote in a wrapper option's Arguments, or in gamescope's Additional Options, makes the launch fail with npm shlex's own
`Got EOF while in a quoted string` and no hint of which setting caused it.

**The decision the todo asks for (made here, recorded in both goldens' `deltas.json`): fail the launch, with a message
naming the setting. Do not skip the entry with a warning.** Why: a user who configured a wrapper (an `env`, `prime-run`,
`taskset`, a capture hook) or gamescope flags expects them applied; running the game without them silently changes what
runs, and a warning would land only in a log. Failing is also what the code does today, so the only change to what
launches is none: the message gets a name, and it arrives through the existing `failureReason` channel that every
manager already shows as a "Launch aborted" dialog (the same channel the GameMode-missing refusal uses).

Where the code is now (checked while planning): the todo's `files:` paths `src/backend/launcher.ts` and
`src/backend/gamescopeCommand.ts` no longer exist (deleted in 88.3-17, `6a42fbb6e`). The builders are Rust:
`setup_wrappers` and `split` in `src-tauri/crates/gamelib-launch/src/builders/wrappers.rs` (reached by the managers
through the `launch_setup_wrappers` op and the `src/backend/launchrust/builders.ts` shim) and `build_gamescope_command`
in `builders/gamescope.rs` (called only from `prepare/launch.rs`). There is no second Rust twin: the funnel calls the TS
managers' `launch()` hook, which calls the shims. The managers call `prepareLaunch` first and `setupWrappers` after it,
so a wrapper check in `prepare_launch` gives legendary, gog and nile the dialog. The sideload `launchGame` calls
`setupWrappers` *before* it reads the refusal, so it needs its check moved up (Task 3).

Purpose: the user learns which setting to fix instead of seeing a shlex parser message (or, on the wrapper path, a
`launched: false` with the throw only in the game log).
Output: named refusals in Rust, 9 documented golden deltas, the sideload ordering fix, the todo closed with a Resolution.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md
@src-tauri/crates/gamelib-launch/src/builders/wrappers.rs
@src-tauri/crates/gamelib-launch/src/builders/gamescope.rs

Read with offset/limit only (large files):
- `src-tauri/crates/gamelib-launch/src/prepare/launch.rs` lines 185-400: `prepare_launch`, the non-Linux early return
  (comment `// If we are not on Linux, we can return here.`), the `failed` closure, the MangoHud/GameMode refusals, and
  the gamescope block that does `build_gamescope_command(...).map_err(|e| e.message().to_string())?`.
- `src-tauri/crates/gamelib-launch/src/lib.rs` lines 510-540 (the `launch_setup_wrappers` arm), 636-660
  (`WrapperSettings`), 1063-1100 (`the_wrappers_op_answers_the_list_and_the_recorded_quote_error`) and 1256-1325
  (`prepare_args` and `the_prepare_op_answers_the_reply_with_its_log_over_a_context_with_no_tools`, the pattern for the
  new dispatch test).
- `src-tauri/crates/gamelib-launch/src/prepare/install_fixes.rs` lines 125-200: the in-crate `ctx_over` + 
  `ScriptedPrepareDeps` test pattern (`super::super::deps::testing::ScriptedPrepareDeps`).
- `src-tauri/crates/gamelib-launch/tests/golden_builders.rs` lines 245-330 (the `Deltas` loader: kinds `replace` and
  `parser-message` only, `reason` over 20 characters, every delta must be used) and 505-530 (`build_one`, which
  serialises `e.message()`).
- `src/backend/storeManagers/storeManagerCommon/games.ts` lines 95-130.

The shell-side test `the_wrappers_arm_joins_the_words_in_order_and_tells_an_empty_gamescope_from_none`
(`src-tauri/src/launch_dispatch.rs`) asserts only the `launch_setup_wrappers:` prefix and that the option text is absent;
it stays green unchanged. Do not edit it.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: End-to-end, one path: an unsplittable wrapper argument refuses the launch with a reason naming its row</name>
  <files>src-tauri/crates/gamelib-launch/src/builders/wrappers.rs, src-tauri/crates/gamelib-launch/src/lib.rs, src-tauri/crates/gamelib-launch/src/prepare/launch.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json</files>
  <behavior>
    - setup_wrappers with entry 1 `{exe: "nice", args: "-n 5"}` and entry 2 `{exe: "/home/someone/bin/wrap", args: "--opt \"secret-arg"}` answers Err(UnreadableSetting::WrapperArgs { index: 2, cause: ShlexError::QuotedEof })
    - its message() is exactly: The arguments of wrapper command 2 have an unterminated quote. Fix them in the game's settings, under Wrapper command, and launch again.
    - a trailing-backslash argument (`a b\`) at row 1 gives: The arguments of wrapper command 1 end in a lone backslash. Fix them in the game's settings, under Wrapper command, and launch again.
    - neither message contains `secret-arg`, `--opt` or `/home/someone`
    - check_wrapper_options answers Ok(()) for an empty list, for balanced args and for an entry with no args, and the same Err as setup_wrappers for the bad list
    - dispatch `launch_setup_wrappers` with `[{"wrapperOptions": [{"exe": "env", "args": "A=\"b"}]}, null, null, null]` rejects with `launch_setup_wrappers:` followed by the row-1 unterminated-quote message
    - dispatch `launch_prepare` (Linux lib.rs ctx, host `{}`) with the two-entry list above in `settings` answers success false, failureReason the row-2 message, a non-empty log, no `secret-arg` or `/home/someone` anywhere in the reply; the same settings with entry 2's args balanced answer success true
    - split, join and ShlexError::message stay byte-identical (the shlex-split-* golden rows still replay as recorded)
  </behavior>
  <action>
In `builders/wrappers.rs`: leave `split`, `join`, `quote`, `ShlexError` and `ShlexError::message` exactly as they are (the
`shlex-split-*` rows of golden/builders replay them and must not change). Add `ShlexError::problem(self) -> &'static str`:
`QuotedEof` gives `have an unterminated quote`, `EscapeEof` gives `end in a lone backslash`.

Add `pub enum UnreadableSetting` (derive Debug, Clone, Copy, PartialEq, Eq) with two variants: `WrapperArgs { index: usize,
cause: ShlexError }` and `GamescopeOptions { cause: ShlexError }`. `index` is the 1-based position in `wrapperOptions`,
counting every entry including one with an empty `exe` (that is the row the settings screen's "Wrapper command" table
shows). Add `pub fn message(&self) -> String` producing exactly these two templates, where `{problem}` is
`cause.problem()`. Interpolate nothing else (T-adw-01):
- WrapperArgs: `The arguments of wrapper command {index} {problem}. Fix them in the game's settings, under Wrapper command, and launch again.`
- GamescopeOptions: `The Gamescope additional options {problem}. Fix them in the game's settings, under Gamescope, and launch again.`
Implement Display (writes message()) and std::error::Error for it. Doc-comment it as quick 261129-adw: it names the
setting, never its text, and the deltas in golden/builders and golden/gamescope record where it departs from the TS.

Add one private per-entry helper that splits `entry.args` (absent = empty string) and maps a ShlexError at zero-based
position `i` to `WrapperArgs { index: i + 1, cause }`. Use it in both `setup_wrappers` and a new
`pub fn check_wrapper_options(options: &[WrapperVariable]) -> Result<(), UnreadableSetting>`, so the dispatch error and
the prepare refusal can never number rows differently. Change `setup_wrappers` to return
`Result<Vec<String>, UnreadableSetting>`. Its word order and empty-entry filtering stay exactly as they are. Rewrite its
doc comment: drop "as the TS throws shlex's own (recorded D-20 quirk, a todo of 88.1-01)" and say that an entry whose
arguments do not split is an error naming its row.

In `lib.rs`: the `launch_setup_wrappers` arm's `.map_err(|e| format!("{op}:{}", e.message()))` keeps the `{op}:`
prefix. The golden replay's `answer_of` and the shell test rely on it, so only the type behind `e` changes. Rename
`the_wrappers_op_answers_the_list_and_the_recorded_quote_error` to
`the_wrappers_op_answers_the_list_and_a_quote_error_naming_the_row`, and make its error assertion the exact
`launch_setup_wrappers:` plus row-1 message. Add a `#[tokio::test]` named
`the_prepare_op_refuses_a_wrapper_argument_it_cannot_split_naming_the_row` (the `the_prepare_op` prefix is what the
verify filter selects) next to `the_prepare_op_answers_the_reply_with_its_log_over_a_context_with_no_tools`, using
`prepare_args` with
`"settings": {"offlineMode": false, "wrapperOptions": [...]}` and host `json!({})`, asserting the behaviour bullets above.

In `prepare/launch.rs` (`prepare_launch`): hoist the `failed` closure above the `// If we are not on Linux, we can return
here.` early return; it captures nothing. Directly before that return, decode `settings.get("wrapperOptions")` as
`Vec<WrapperVariable>` with `serde_json::from_value` on a clone. Absent, `null` or a shape that does not decode means no
check: a bad shape keeps answering `bad-args` from `launch_setup_wrappers` as today, so this adds no new failure class.
On `Err(e)` from `check_wrapper_options`, `return Ok(failed(e.message(), log))`. It sits before the platform return
because the managers call setupWrappers on every platform. Import `check_wrapper_options` and `WrapperVariable` from
`crate::builders::wrappers`.

Add three entries to `tests/fixtures/golden/builders/deltas.json` and keep the existing three byte-identical. The new
ids are `wrappers-pairwise-010`, `wrappers-pairwise-012` and `wrappers-pairwise-018`. Each has `"file": "result.json"`
and `"kind": "replace"`. Each has `"rust": {"error": "<the row-1 unterminated-quote message>"}`, because each of those
cases has one entry, `{"exe": "env", "args": "FOO=\"a b"}`. Their events.json is `[]` and stays as recorded, so add no
events delta. Every one of the three carries this reason:
`quick 261129-adw: the TS let shlex's own 'Got EOF while in a quoted string' escape setupWrappers, so the launch failed with no hint of which setting caused it. The Rust names the setting: the 1-based row of the wrapper command and what is wrong with its arguments, in fixed text that never carries the arguments or the wrapper path. prepareLaunch refuses the same launch first with that text as its failureReason, which the managers show in the Launch aborted dialog. The shlex-split-* rows keep npm shlex's own messages: split itself is unchanged.`
Use 2-space JSON indentation like the existing entries.

Write the wrappers.rs unit test first (RED), then the code. Commit as `fix(quick-261129-adw): an unsplittable wrapper argument refuses the launch with a reason naming its row`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib -- builders::wrappers tests::the_wrappers_op tests::the_prepare_op</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_builders</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch -- --check</automated>
    Prettier: every path this task writes is either Rust (no prettier parser) or `tests/fixtures/golden/builders/deltas.json`, which `npx prettier --file-info` reports `"ignored": true` (checked while planning). So no prettier check applies, and none is claimed.
  </verify>
  <done>The wrappers unit tests, the renamed dispatch test and the new launch_prepare refusal test pass. `every_builders_golden_replays` passes with the 3 new deltas used and every other row exact, and `every_gamescope_golden_replays` is still green (gamescope untouched). `cargo fmt --check` is clean. One commit.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Gamescope additional options that do not split refuse the launch with a named reason</name>
  <files>src-tauri/crates/gamelib-launch/src/builders/gamescope.rs, src-tauri/crates/gamelib-launch/src/prepare/launch.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/deltas.json</files>
  <behavior>
    - build_gamescope_command with additionalOptions `--foo "bar` answers Err(UnreadableSetting::GamescopeOptions { cause: ShlexError::QuotedEof }), message exactly: The Gamescope additional options have an unterminated quote. Fix them in the game's settings, under Gamescope, and launch again.
    - additionalOptions `--foo bar\` answers GamescopeOptions { cause: EscapeEof }, message: The Gamescope additional options end in a lone backslash. Fix them in the game's settings, under Gamescope, and launch again.
    - neither message contains `--foo` or `bar`
    - prepare_launch on Platform::Linux, gamescope found at /usr/bin/gamescope, settings gamescope {enableLimiter: true, fpsLimiter: "60", additionalOptions: "--foo \"bar"} answers Ok(reply) with success false, failure_reason the unterminated-quote gamescope message, game_scope_command None
    - the same with additionalOptions `--foo "bar baz"` answers success true and game_scope_command ["/usr/bin/gamescope", "-r", "60", "--foo", "bar baz", "--"]
    - prepare_launch on Platform::Mac with wrapperOptions [{exe: "env", args: "FOO=\"a b"}] answers success false with the row-1 wrapper message (the check runs before the non-Linux return)
  </behavior>
  <action>
In `builders/gamescope.rs`: change `build_gamescope_command` to return `Result<Vec<String>, UnreadableSetting>`, mapping the
`split` error of the additional options to `UnreadableSetting::GamescopeOptions { cause }`. Every flag and its order stay
exactly as they are. Change the import to `use super::wrappers::{split, UnreadableSetting};` (plus `ShlexError` where the
tests need it). Rewrite the function's doc sentence "An unterminated quote in the additional options is an error, as the
TS throws shlex's own (D-20)" to say the error names the setting (quick 261129-adw). Update the unit test
`an_unterminated_quote_in_the_additional_options_is_an_error` to assert the new variant and the exact message, and add
the trailing-backslash case. `tests/stub_gamescope.rs` and `tests/golden_builders.rs` (`build_one` serialises
`e.message()`, now a String) keep compiling unchanged. Do not edit them.

In `prepare/launch.rs`: replace `.map_err(|e| e.message().to_string())?` on the `build_gamescope_command` call with a
`match`. `Ok(cmd)` sets `game_scope_command`. `Err(e)` does `return Ok(failed(e.message(), log))`, a refusal reply
like the GameMode one and not an `Err`. Then rewrite the `prepare_launch` doc comment's second sentence. It currently
says `Err` is only an unterminated quote in the gamescope additional options. It should say that `Err` is only gamescope
settings of an unexpected shape (the `?` that remains), and that a setting that does not split is a refusal naming it.

Add `#[cfg(test)]` tests to `prepare/launch.rs`'s existing `mod tests` for the three prepare bullets. Build the context
the way `prepare/install_fixes.rs` `ctx_over` does, parameterised by `Platform`, with the engine's
`.with_proc(Arc::new(ScriptedSpecRunner::new(Vec::new()).on("/usr/bin/gamescope", &["--help"], SpecOutput { code:
Some(0), stderr: "usage ... -F, --filter ...".into(), ..SpecOutput::default() })))` so no real spawn happens. Use
`ScriptedPrepareDeps::new(&ctx, &host)` with `deps.executables.insert("gamescope".into(), Some("/usr/bin/gamescope".into()))`.
`PrepareLaunchArgs` comes from `serde_json::from_value` of the same JSON shape as lib.rs `prepare_args` (runner `gog`,
`canRunOffline` true, `isNative` true). `PrepareHost` comes from `json!({})`. Each test makes its own
`gamelib_testutil::FakeHome` (fake-HOME isolation). This adds no spawn, task or timer to production code, so the
Rust shutdown contract is untouched.

Replace the `[]` in `tests/fixtures/golden/gamescope/deltas.json` with six entries. Their ids are `cmd-pairwise-004`,
`cmd-pairwise-006`, `cmd-pairwise-009`, `cmd-pairwise-016`, `cmd-pairwise-019` and `cmd-pairwise-022`. Each has
`"file": "result.json"`, `"kind": "replace"` and `"rust": [{"error": "<the unterminated-quote gamescope message>"}]`.
Each of those rows has one build with additionalOptions `--foo "bar`. Their spawns.json is `[]` and stays as recorded.
Every one of the six carries this reason:
`quick 261129-adw: the TS let shlex's own 'Got EOF while in a quoted string' escape buildGameScopeCommand, so prepareLaunch threw and the launch failed with no hint of which setting caused it. The Rust names the setting in fixed text that never carries the options, and prepareLaunch answers it as a refusal (success false, the text as failureReason), which the managers show in the Launch aborted dialog.`

The prepare_launch golden (582 cases, `golden_launch.rs`) needs no delta. While planning, no case carried `wrapperOptions`
or an unterminated `additionalOptions`, so on Linux CI it replays unchanged. On Windows its replay prints "skipped on
this platform" (POSIX recordings).

Write the tests first (RED), then the code. Commit as `fix(quick-261129-adw): gamescope additional options that do not split refuse the launch with a named reason`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib -- builders:: prepare::launch tests::the_prepare_op tests::the_wrappers_op</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_builders --test stub_gamescope --test golden_launch</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch -- --check</automated>
    <automated>cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings</automated>
    Prettier: Rust has no prettier parser, and `tests/fixtures/golden/gamescope/deltas.json` reports `"ignored": true` from `npx prettier --file-info`. So no prettier check applies, and none is claimed.
  </verify>
  <done>The gamescope unit tests and the three new prepare_launch tests pass. `every_gamescope_golden_replays` passes with all 6 deltas used and the other 59 rows exact. `every_builders_golden_replays` is still green, stub_gamescope compiles and passes (or skips where it is gated), and golden_launch is green on Linux or skipped on Windows. fmt and clippy are clean. One commit.</done>
</task>

<task type="auto">
  <name>Task 3: The sideload launch reads the refusal before it builds wrappers; close the todo with its Resolution</name>
  <files>src/backend/storeManagers/storeManagerCommon/games.ts, .planning/todos/pending/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md, .planning/todos/completed/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md</files>
  <action>
In `src/backend/storeManagers/storeManagerCommon/games.ts` `launchGame`, move the whole `if (!launchPrepSuccess) { ... return
false }` block up so it runs right after the `prepareLaunch` destructure. That block is `logWriter.logError(['Launch
aborted:', launchPrepFailReason])`, the `showDialogBoxModalAuto` "Launch aborted" dialog, then `return false`. It must
come before the "The sideload path does not merge tier-1 envVariables" comment, the `prepareWineLaunch` call and the
`setupWrappers` call. Why: after Task 1 a bad wrapper argument makes prepareLaunch refuse, but sideload called
setupWrappers first. That call rejects with the named message, the throw reached `funnelHooks.ts`'s catch, and the user
saw no dialog. Legendary, gog and nile already return before setupWrappers. Side effect, to note in the Resolution:
a refused sideload launch, such as a missing GameMode binary, no longer runs prepareWineLaunch before it aborts. Change
nothing else in the function. The `shlex.split(launcherArgs ?? '')` at its head stays exactly as it is, because it is
out of scope.

Move the todo with `git mv .planning/todos/pending/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md .planning/todos/completed/`.
Keep its frontmatter byte-identical (severity, platform and ready stay). Append a
`## Resolution (quick 261129-adw, 2026-11-29)` section in the shape of
`.planning/todos/completed/2026-11-27-redaction-only-redacts-the-first-occurrence-of-a-repeated-sensitive-flag.md`,
with these bold-led paragraphs:
- **Cause:** setupWrappers and buildGameScopeCommand let npm shlex's error escape. The Rust port kept it on purpose
  (D-20), and the 88.1-01 goldens recorded it.
- **Decision:** fail with the setting named, not skip-and-warn, with the reason from this plan's objective.
- **Change:** UnreadableSetting and its two message templates, the prepareLaunch refusals (wrappers on every platform,
  gamescope on Linux), and the dispatch error that names the row.
- **Golden:** the 3 builders and 6 gamescope replace deltas, with the shlex-split-* rows unchanged.
- **TS side:** the `files:` paths launcher.ts and gamescopeCommand.ts were deleted in 88.3-17 (`6a42fbb6e`). The one TS
  change is the sideload ordering, with its side effect.
- **Not changed:** the same raw-shlex throw still applies to a game's launcher arguments (`launcherArgs`), split in TS
  by `runnerLaunchArgv.ts`, `storeManagerCommon/games.ts` and `gog/games.ts`. That is a different setting, so it is
  left for its own todo.
- **Verified:** the commands and counts actually run, with the commit hashes.

Commit as `fix(quick-261129-adw): the sideload launch reads the prepare refusal before it builds wrappers` for the TS
change. Then commit `docs(quick-261129-adw): close the wrapper-args unbalanced-quote todo` for the move. Do not use
`git checkout -- <file>` to undo a stray edit here: the husky post-checkout hook runs `pnpm i`. Restore with
`git show HEAD:<path> > <path>` instead.
  </action>
  <verify>
    <automated>npx prettier --check src/backend/storeManagers/storeManagerCommon/games.ts</automated>
    <automated>npx eslint src/backend/storeManagers/storeManagerCommon/games.ts</automated>
    <automated>pnpm exec jest --runTestsByPath src/backend/__tests__/managerOverlayCensus.test.ts src/backend/__tests__/runnerLaunchClass.test.ts src/backend/__tests__/engineWineShimSchedule.test.ts</automated>
    <automated>pnpm codecheck</automated>
    <automated>test -f .planning/todos/completed/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md && test ! -e .planning/todos/pending/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md && grep -q '^## Resolution (quick 261129-adw, 2026-11-29)' .planning/todos/completed/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md && grep -q '^severity: minor$' .planning/todos/completed/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md</automated>
    The todo files under `.planning/` are prettier-ignored (`--file-info` gives `"ignored": true`), so the prettier check covers only `games.ts`. If one of the three jest suites fails, re-run it on the pre-edit file (`git stash`), because many suites fail locally on Windows. Report it as pre-existing only if it also fails there.
  </verify>
  <done>In `launchGame`, the refusal check comes directly after `prepareLaunch` and before `prepareWineLaunch` and `setupWrappers`. Prettier, eslint, the three source-census suites and codecheck are green. The todo is in completed/ with its original frontmatter and a Resolution section, and it is gone from pending/. Two commits.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| game settings → launch messages | User-typed wrapper arguments, wrapper exe paths and gamescope options become text in a dialog, in `gamelib.log` (`Launch aborted:` line) and in a rejected op's error string |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-adw-01 | Information disclosure | `UnreadableSetting::message`, the prepareLaunch failureReason, the `launch_setup_wrappers:` error | medium | mitigate | Fixed templates. Only the 1-based row number and a fixed `problem()` phrase are interpolated, never the args, the options or the exe, which can hold a home path or a token. Task 1 and Task 2 tests assert the message lacks the typed text and the exe path. The existing shell test `the_wrappers_arm_joins_the_words_in_order_and_tells_an_empty_gamescope_from_none` keeps asserting the option text is absent |
| T-adw-02 | Denial of service | prepareLaunch wrapper check | low | mitigate | It refuses only input setupWrappers would already reject, through the same split helper. A balanced-args test proves a valid list still launches, and a wrapperOptions shape that does not decode is skipped, not refused |
| T-adw-SC | Tampering | npm/pip/cargo installs | low | accept | This plan installs no package. No dependency is added, so there is nothing for the legitimacy gate to check |
</threat_model>

<verification>
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_builders` is green, with the 9 deltas
  all used (the replay fails on an unused delta).
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib -- builders:: prepare::launch tests::the_prepare_op tests::the_wrappers_op` is green.
- fmt and clippy are clean for gamelib-launch.
- The sideload ordering is in place, and prettier, eslint, the census suites and codecheck are green.
- The todo is closed, with a Resolution that names the decision.
</verification>

<success_criteria>
- A bad wrapper argument or bad gamescope additional options stop the launch with a "Launch aborted" dialog naming the
  setting, in legendary, gog, nile and sideload, instead of `Got EOF while in a quoted string`.
- The message never carries what the user typed.
- No previously working launch changes.
- golden/builders and golden/gamescope document the 9 changed rows, and every other row replays exactly.
- The todo is in `.planning/todos/completed/` with its Resolution.
</success_criteria>

<output>
Create `.planning/quick/261129-adw-fix-the-todo-at-planning-todos-pending-2026-11-25-wrapper-ar/261129-adw-SUMMARY.md` when done.
</output>
