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
status: CLOSED
resolution: 'Fixed by quick 261128-v90 (b3dcef3df argv branch, 3ac449bfa PowerShell branch) on 2026-11-28: every occurrence of a credential flag is redacted on both branches'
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

## Resolution (first machine, quick 261128)

Fixed on both branches, in two commits: b3dcef3df (the argv branch, `redact_parts`) and 3ac449bfa (the PowerShell
branch, `redact_wrapped`).

What changed. Every occurrence of a credential flag is redacted, where the TS redacted only the first. Value slots are
decided from the argv (or the `-ArgumentList` string) as passed in, before anything is rewritten, so a credential flag
standing in another flag's value slot redacts its own value too: `--code --token x` keeps `--code` and redacts the next
two elements. The reason is that legendary, gogdl and nile parse with argparse, which reads a `--` token as an option
and not as a value, so `x` is the credential the runner would take. Redacting both never leaks, and the only cost is
one flag name hidden in a log line. The result no longer depends on the order of `SENSITIVE_FLAGS`, and the PowerShell
branch agrees with the argv branch element for element. A trailing flag still grows the argv line by one `<redacted>`.

The goldens. The `output` of `redact-plain-repeated-flag` and `redact-ps-repeated-flag` was re-recorded to the redacting
form (neither holds a `synth` value now). Their inputs and the other 86 vectors are untouched, and the count stays 88.

The record of the change. The Solution above asked for it "in a delta". The redaction replay has no deltas.json (it
compares byte for byte), so the record is the module doc of `tests/golden_redaction.rs` and this section.

Tests. Seven `every_occurrence_` unit tests (argv repeats, three repeats with a trailing flag, a flag in a value slot,
both gamelib.log general forms, PowerShell repeats, PowerShell three repeats past an opening that cannot complete, and
the PowerShell-to-argv parity loop), `golden_redaction` over all 88 vectors, and the whole `gamelib-launch` crate.

The rest of the "Also" section. The `--flag=value` form and the caller env values were not decided here, because this
change was scoped to the repeated flag. They moved, with a third gap found during this work (a PowerShell value holding
a line terminator), to
`.planning/todos/pending/2026-11-28-redaction-misses-flag-equals-value-env-values-and-multiline-powershell-values.md`.

## Resolution (second machine, quick 261129)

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

## Merge of the two fixes (2026-11-30)

Both machines closed this separately. The code is quick 261129-21u's (delta oracle, `--flag=value`, credential-named env values; recorded vectors unedited). The PowerShell branch keeps quick 261128-v90's rule that all ranges are found on the list as passed in, so `--code --token x` redacts both values.
