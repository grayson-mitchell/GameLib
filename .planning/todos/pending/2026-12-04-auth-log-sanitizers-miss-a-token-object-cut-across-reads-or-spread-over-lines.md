---
created: 2026-12-04T05:00:00.000Z
title: "The gog and nile auth sanitizers write a token object cut across two reads, or spread over lines in a chunk that does not parse, as it came"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs (apply answers each line of an unparsed chunk alone)
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (chunk_callback sanitizes per read chunk, up to RUNNER_READ_CHUNK)
severity: minor
platform: any
ready: code
---

## Problem

Recorded by quick 261204-nne, which answers a chunk that is not one JSON value line by line. Two shapes still reach
the log as they came, tokens included, because no single line of them parses: a token object cut across two reads,
and an object spread over several lines in a chunk that does not parse whole, such as a pretty-printed reply after a
preamble line. It is not live: gogdl and nile print one flat object to stdout, a pipe separate from stderr.

## Solution

Not decided. Options: buffer a sanitized call's chunks to end of stream in `chunk_callback`, so the whole reply is
parsed once; or redact token-keyed string values textually in a line that does not parse. Record the choice as a
`golden/redaction` delta.
