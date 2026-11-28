---
created: 2026-11-27T11:00:00.000Z
title: "getRunnerCallWithoutCredentials redacts only the first occurrence of a repeated sensitive flag, so the second value reaches the log"
area: launch
files:
  - src/backend/commandRunner.ts:223 (the plain branch redacts modifiedCommand.indexOf(sensitiveArg) + 1 only)
  - src/backend/commandRunner.ts:218 (the PowerShell branch replaces with a non-global regex, first match only)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/vectors.json (redact-plain-repeated-flag, redact-ps-repeated-flag)
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.2-03 `redaction` golden (D-20: kept as recorded, not fixed there).
For each of the eight credential flags the plain branch redacts the value after the FIRST occurrence (`indexOf`), and
the PowerShell branch replaces the first `-ArgumentList` match only. `['auth', '--code', 'a', '--code', 'b']` logs
`--code <redacted> --code b`, so the second value is written to the runner log and every log writer unredacted. No
live call site passes a sensitive flag twice today (the census in the function's comment lists one use per call), so
the leak is latent.

## Solution

Not part of the port. The Rust redaction replays the golden as it is, second value included. After that, decide in one
deliberate change, recorded in a delta, whether every occurrence is redacted.

## Also (88.2 code review IN-04)

Deferred here in 88.2 UAT test 2. The Rust port has the same two neighbours of this gap, both latent today (no caller
uses them; the `--code`, `--token`, `--password` and `--client-id` call sites were checked):

- `src-tauri/crates/gamelib-launch/src/runner/redact.rs:100-117`: the `--flag=value` form is one argv element, never
  equals the flag, and is not redacted.
- `redact.rs:121-126`: the env list is logged unredacted, so anything credential-like a future caller puts in
  `options.env` reaches `gamelib.log`.

Decide all three in the same delta.

## Resolution (quick 261129-21u, 2026-11-29)

**Cause.** The TS took `indexOf` once per flag on the plain branch and used a non-global `String.replace` on the
PowerShell branch, so only the value after the first occurrence was redacted. `redact.rs` carried both over as an
exact port (D-20), and the 88.2-03 recording kept the leak on purpose.

**Change.** Three decisions, made together:

1. Every occurrence. `redact_parts` replaces every element that follows an element equal to one of the eight flags,
   in the argv as given. `redact_wrapped` replaces every non-overlapping match in the `-ArgumentList` member, left to
   right, keeping the lazy, no-line-terminator and try-the-next-opening rules.
2. The `--flag=value` form. An element that is an exact flag plus `=` becomes `<flag>=<redacted>` on both branches
   and in the general-log form. `--code-verifier=v` is redacted under its own flag and `--codex=1` is left alone.
3. The env list. A caller-added variable with an underscore-separated name segment equal (ASCII case-insensitive)
   to a word in `SENSITIVE_ENV_WORDS` prints as `NAME=<redacted>` in the writers' header and `fullCommand`.
   `gamelib.log` was already names-only (quick 261127-u6h). The limit is by name only: a credential in a variable
   whose name holds none of those words still prints.

**Golden.** `golden/redaction/deltas.json` records `repeated-flag-equals-form-and-credential-env-redacted` next to
21p's `powershell-verbatim-literals`. `vectors.json` is byte-identical. The replay compares
`redact-plain-repeated-flag` and `redact-ps-repeated-flag` with `second-synth` as `<redacted>` and the other 86
vectors as recorded. The PowerShell redaction is also proven against the real output of `powershell_command` by the
unit test `the_redaction_follows_the_shape_powershell_command_emits`, so a wrapper change cannot silently stop it
matching.

**TS side.** The `files:` path `src/backend/commandRunner.ts` was deleted in 88.2-24 (`686537757`), so nothing on the
TS side changes.

**Verified.** On the Windows host: after commit `0b1973ad2`, lib `runner::` 58 passed, `golden_redaction` 13,
`golden_runner` 16. After commit `050be6b64`, lib `runner::` 61 passed, `golden_redaction` 13, `golden_runner` 16,
the whole gamelib-launch crate 0 failed, clippy `-D warnings` and `cargo fmt --check` clean.
