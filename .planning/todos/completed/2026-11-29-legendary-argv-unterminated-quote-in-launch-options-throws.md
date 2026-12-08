---
created: 2026-11-29T21:00:00.000Z
title: "An unterminated quote in a game's launch options throws out of the argv builder after the user confirmed the launch"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:937-941 (shlex.split(command.extraArguments) throws)
  - src-tauri/crates/gamelib-legendary/src/command.rs (to_argv returns the lexer's ShlexError, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/argv/argv--launch-extra-unterminated-double-quote.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/argv/argv--launch-extra-unterminated-single-quote.json
severity: medium
platform: any
ready: code
---

## Problem

Recorded by the 91-06 argv golden (D-20, copied by 91-11). Launch options with an open quote (`-a "b c`) make
`shlex.split` throw `Error: Got EOF while in a quoted string` out of `commandToArgsArray`, and a trailing backslash
throws `Got EOF while in an escape sequence`. The error arrives after the user pressed Play, as a generic launch
failure, with nothing pointing at the launch options as the cause.

## Solution

Not part of the port: `to_argv` answers the lexer's error and the launch flow decides what to show. Validate the
launch options where they are edited (the game settings dialog) and show the launch dialog's own message for this error.

## Resolution

Fixed in Rust by 91.1-13, commit 8053ce3bf. The argv builder answers a fixed refusal (`ArgvRefusal`: `The launch options have an unterminated quote` / `end in a lone backslash`) which `call_args` logs and answers as `RunError::Argv` before any run, echoing nothing the user typed. Delta `legendary-argv-unterminated-quote-in-launch-options-throws` in `golden/argv/deltas.json`. Validating the options where they are edited stays open for the settings dialog (not this plan). The TS is not fixed (it is deleted in 91.2), so the fix is live when 91.2 cuts the channel over.
