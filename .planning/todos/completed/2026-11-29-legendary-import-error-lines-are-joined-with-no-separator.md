---
created: 2026-11-29T21:00:00.000Z
title: "The legendary import error text joins its ERROR lines with no separator"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:912-914 (res.stderr.match(/^.*ERROR:.*$/gm)?.join(''))
  - src-tauri/crates/gamelib-legendary/src/parse/output.rs (import_error_text, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/import-missing-folder/chunks.json
severity: minor
platform: any
ready: code
---

## Problem

Found by 91-11 while porting the one-shot checks (not in the 91-06 or 91-07 lists). `import` collects every stderr
line containing `ERROR:` and joins the lines with an empty string, then appends the result to `res.error`. With more
than one error line the lines run together (`...ERROR: a...ERROR: b`) in the log and in the error shown to the user.
The real `import-missing-folder` capture has one such line, so the effect has not been seen live.

## Solution

Not part of the port: `import_error_lines` returns the lines and `import_error_text` joins them as the TS does. Join
with a newline where the text is shown.

## Resolution 2026-12-11

Fixed in a347f17e32 (91.2-22, D-48 B): `import_error_text` joins the `ERROR:` lines with a newline and the import answer puts a newline between the run's own error and each line, so two errors read as two lines in the log and in the error shown to the user. Delta key legendary-import-error-lines-are-newline-joined; the replay maps the golden's error and its `Failed to import` line, and the goldens are not edited.
