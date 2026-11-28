---
created: 2026-11-26T13:00:00.000Z
title: "A non-string gamescope setting fails the whole launch prepare instead of that one flag"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/prepare/launch.rs:370-373 (the decode that returns Err)
  - src-tauri/crates/gamelib-launch/src/builders/gamescope.rs:19-46 (GamescopeSettings, String fields with serde default)
severity: minor
platform: any
ready: code
---

## Problem

`GamescopeSettings` declares `game_width`, `fps_limiter` and the other fields as `String` with `#[serde(default)]`, and
`default` only covers an absent key. A value that is a number or `null` (a hand-edited `GamesConfig/<app>.json`, for
example `"gameWidth": 1920`) makes `serde_json::from_value` fail, and the step returns `Err("the gamescope settings
have an unexpected shape")`, so `launch_prepare` rejects and the adapter throws. The pre-port TypeScript pushed the
value into the argv as it was, and the error aborts the launch for an unrelated reason: the user only asked for a
frame limiter.

Found by 88.1-REVIEW.md WR-02, confirmed by 88.1-VERIFICATION.md (by reading the code; only a hand-edited
`GamesConfig/<app>.json` triggers it, so the verifier weighed it a warning).

## Solution

Decode leniently per field: a `#[serde(deserialize_with = ...)]` that accepts a string, a number or null and yields a
`String` (empty for null), or read the group as `Value` and take
`as_str().map(str::to_string).or_else(|| number.to_string())`.

The parity target is the TypeScript behaviour (the value went into the argv as it was). Its golden vector, a numeric
`gameWidth`, must be recorded from the pre-port TS the way 88.1-21 and 88.1-22 recorded their cases (a scratch
worktree at 51329e5d648b308756ec03220b970dbe1edb3361; `88.1-22-oracle-recording.patch` in the phase directory shows the
whole edit), never typed by hand.

## Resolution (2026-11-28, quick 261128-thg)

Fixed. A number, `null`, a boolean, a list or an object in a gamescope field now costs at most that flag, as it did in
the pre-port TS, and only a non-text `additionalOptions` still fails the prepare.

What changed:
- `GamescopeSettings` (`builders/gamescope.rs`) has one lenient serde decoder per field. The three switches follow JS
  truthiness (`0`, `null`, `""` off; `1`, `"yes"`, `[]` on). The six value fields (`gameWidth`, `gameHeight`,
  `upscaleWidth`, `upscaleHeight`, `fpsLimiter`, `fpsLimiterNoFocus`) are `Option<String>`: `None` when JS-falsy (no
  flag), otherwise the value's JS `String()` text, so a truthy value whose text is empty (`[]`) still pushes its flag.
  A number's text comes from `js_number` (`runner/sanitize.rs`, now `pub(crate)`, the ECMAScript `Number::toString`
  that already existed), a list is its elements joined by `,`, an object is `[object Object]`. `windowType` and
  `upscaleMethod` keep only an actual string (the TS compared with `===`).
- `additionalOptions` stays strict, because the TS threw there too: the repo's `shlex` `split(1920)` threw
  `this.string.charAt is not a function` (measured at planning time). `prepare/launch.rs` now reports that one decode
  error as `the gamescope additional options are not text`, and the `prepare_launch` doc comment names both causes of
  `Err` (an unterminated quote and non-text additional options).

Evidence, recorded from the pre-port TS and never typed (the 88.1-21 / 88.1-22 method): three new `golden/gamescope`
cases, `cmd-numeric-game-width`, `cmd-non-string-text-fields` (four builds) and `cmd-non-boolean-switches` (four
builds), each carrying `recordedAt` 51329e5d648b308756ec03220b970dbe1edb3361. The scratch worktree at that commit
reproduced all earlier cases byte for byte before anything was copied (deep-equal `cases.json`, `diff -rq` of
`expected/` showing only the new ids), and the whole oracle edit is saved as
`.planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch`. `golden/gamescope`
now replays 68 cases at floor 68; `deltas.json` still holds no entry.

The oracle records each argv element as its `String()` text, the text Node's spawn hands the child. Measured on Node 22:
`spawnSync('printf', ['[%s]', 1920, 1.5, [1920,1080], {}, [], true])` printed
`[1920][1.5][1920,1080][[object Object]][][true]`. The Rust argv is `Vec<String>`, so this is the one form both sides
share. The oracle also asserts that the TS itself pushed the number 1920 into the argv.

Red before green: the numeric `gameWidth` replay panicked in `build_one` (`invalid type: integer 1920, expected a
string`), the prepare replay failed 65 of 65 with `the gamescope settings have an unexpected shape`, and five unit
tests failed.

The prepare replay (`a_non_string_gamescope_setting_answers_the_recorded_text_case`, `golden_launch.rs`) re-runs the 135
recorded Linux `prepare_launch` cases that build a gamescope command (upscaling 65, limiter 70) with their size and
limit text turned into numbers, their empty fields into `null` and their switches into `1`/`0`, and each answers its
recorded TS result. One more arm sets `additionalOptions` to the number 1 and requires the step to fail naming the
additional options.

Not covered: a gamescope group that is itself a truthy non-object (for example `"gamescope": 1`) still fails the same
decode, now with the additional-options message. The TS read undefined fields off it. Nothing recorded exercises it, so
it was left alone.
