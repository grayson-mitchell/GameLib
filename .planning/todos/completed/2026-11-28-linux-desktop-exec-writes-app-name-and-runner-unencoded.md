---
created: 2026-11-28T00:00:00.000Z
title: 'Linux .desktop Exec= writes appName and runner unencoded, so a space, & or % in either breaks the launch'
area: shortcuts
severity: medium
platform: any
ready: code
found_by: 'Phase 94 plan 94-05, recording the shortcut text goldens from the TypeScript (golden linux-subshell-legendary); split out of the macOS apostrophe todo by quick 261128-9fj, which fixed only the macOS run.sh.'
files:
  - src-tauri/crates/gamelib-shortcuts/src/linux.rs
  - src-tauri/crates/gamelib-shortcuts/src/launch_url.rs
  - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/text/linux-subshell-legendary.json
---

## Problem

The Linux `.desktop` arm writes `app_name` and `runner` into `Exec=` raw, with no encoding at all (golden
`linux-subshell-legendary`):

```
Exec=xdg-open gamelib://launch?appName=$(touch pwned)&runner=legendary
```

A desktop entry's `Exec` is not run through a shell, but the `%`-codes and quoting rules of the Desktop Entry spec apply.
A name holding a space or `&` therefore breaks the launch, and `linux.rs` records a second consequence: a `Name=` line
holding a newline starts a new key.

The macOS arm had the same family of defect for `'` and was fixed by quick 261128-9fj (`run_sh_url` in `mac.rs`); the
Windows `.lnk` arm already percent-encodes. The Linux arm is the one still raw, and its goldens pin the raw bytes.

## Direction

- Percent-encode the two values the way the `.lnk` arm does (`launch_url(.., true)`).
- The Desktop Entry spec gives `%` in `Exec=` to field codes, so every `%` of an encoded value must be written `%%`.
- The spec's reserved characters include `?`, `&`, `~`, `*`, `'`, `(` and `)`, which the URL keeps after encoding, so the
  URL argument needs the spec's double-quote form (measure against the spec text before relying on this).
- Record the divergence in `golden/text/deltas.json` beside the run.sh entries, extending `with_text_delta` in
  `golden_text.rs` and `golden_add.rs` to `.desktop` entries, rather than re-recording any golden.

## Resolution

Fixed 2026-11-28 by quick 261128-r51 (RED `7ccf85861`, GREEN `31b8f9a03`, Name= `2ea261655`). `exec_launch_arg` in
`src-tauri/crates/gamelib-shortcuts/src/linux.rs` writes `launch_url(app_name, runner, true)` (the `.lnk` arm's
encoding) with every `%` as `%%`, inside double quotes, so `desktop_entry` writes `Exec=xdg-open "gamelib://launch?..."`.
`encode_uri_component` and `launch_url` are unchanged, so the Windows `.lnk` and macOS `run.sh` bytes did not move.

The spec text relied on (`exec-variables`, fetched at plan time): "If an argument contains a reserved character the
argument must be quoted"; "Quoting must be done by enclosing the argument between double quotes and escaping the double
quote character, backtick character, dollar sign and backslash character"; "Implementations must undo quoting before
expanding field codes"; "Literal percentage characters must be escaped as %%". The encoder never emits a double quote,
backtick, dollar sign or backslash, so nothing inside the quotes needs a backslash. `tests/desktop_exec_quoting.rs` parses
the written `Exec=` line by those rules over every distinct (appName, runner) pair of the linux goldens plus two typed
extras (46 pairs): exactly two arguments, `xdg-open` and one URL, with no control character, that decodes to the inputs.

`proof.rs` proves both forms GameLib's: `DESKTOP_EXEC_PREFIX` is now the quoted `Exec=xdg-open "gamelib://launch?` and
`LEGACY_DESKTOP_EXEC_PREFIX` keeps the unquoted one, because entries the TypeScript and the earlier Rust wrote are on
users' disks (the 7 `golden/remove/linux-*` before-trees hold it). A foreign quoted URL and an indented or commented
Exec line are still not proven.

No golden was re-recorded or edited, including `linux-subshell-legendary.json` (named in `files:`). The 65 linux cases whose
tree holds a `.desktop` file are listed in `golden/text/deltas.json` (73 keys with the 8 darwin ones), 4 of them with a
`Name=` clause. Both text replays (`golden_text.rs`, `golden_add.rs`) derive the expected `.desktop` bytes from the TS
bytes through `with_text_delta`, and `the_text_deltas_are_exactly_the_cases_the_rust_rewrites` holds the delta set to the
cases' own inputs.

Decision D-2, taken here and not split into a new todo: the todo's Problem names a `Name=` line holding a newline starting
a new key, so `name_value` writes the title's backslash, newline, tab and carriage return with the spec's string escapes
(`linux-newline-legendary`, `linux-separators-legendary` and `-icon`, `linux-tab-legendary`). It is its own commit and can
be reverted alone. `Icon=` is written as before: it is a path GameLib builds, and the `-icon` replays on a Windows host
fill it with backslashes.

The receiver decodes the URL: `src/backend/protocol.ts:172-173` reads `url.searchParams.get('appName')` and
`get('runner')`, and the shell's `protocol_url_arg` (`src-tauri/src/single_instance.rs:53`) refuses a URL holding an
ASCII control character, so names holding a newline or tab were dropped before and now pass encoded.
