---
created: 2026-12-04T03:00:00.000Z
title: "The gog and nile auth sanitizers write a chunk that is not one JSON value as it came, tokens included"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs (apply hands back a line that does not parse)
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (chunk_callback sanitizes per read chunk, up to RUNNER_READ_CHUNK)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/vectors.json (sanitize-gog-two-objects-in-one-chunk, sanitize-nile-two-objects-in-one-chunk)
severity: minor
platform: any
ready: code
---

## Problem

Recorded by quick 261204-l6v. A chunk whose whole text is not one JSON value is written to the log as it came, so
any token in it is in the clear. That covers a token object plus a preamble line or a second value, and a token
object cut across two reads. The recorded `two-objects-in-one-chunk` vectors show it. gogdl and nile print one flat
object to stdout, separate from stderr, so it is not live.

## Solution

Not decided. Options: fall back to sanitizing line by line when the whole chunk does not parse, keeping the
whole-chunk parse first so pretty-printed replies still redact; buffer a sanitized call's chunks to line or
end-of-stream boundaries in `chunk_callback`; or redact token-keyed string values textually in a line that does not
parse. Record the choice as a `golden/redaction` delta.
