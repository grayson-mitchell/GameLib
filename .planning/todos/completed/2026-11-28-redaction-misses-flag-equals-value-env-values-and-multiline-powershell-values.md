---
created: 2026-11-28T12:00:00.000Z
title: "Runner log redaction misses a PowerShell value holding a line terminator"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs (redact_parts: matches whole elements, so a --flag=value element is never redacted)
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs (redact_wrapped: the opening needs the flag to end the element, and the lazy pattern does not cross a line terminator)
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs (get_runner_call_without_credentials: the env words, written KEY=value)
severity: minor
platform: any
ready: code
---

## Problem

Narrowed at the 2026-11-30 merge. Quick 261129-21u closed two of the three gaps: a `--flag=value` element is redacted on
both branches, and a caller env variable with a credential word in its name prints `NAME=<redacted>`. One is left:

- On the PowerShell branch a value holding a line terminator is not redacted, because the pattern cannot complete across
  it (`the_powershell_pattern_does_not_cross_a_line_terminator` pins it). The value stays in the line in the clear. No
  live caller passes one.

## Solution

Decide whether a PowerShell value may span a line terminator (a wrapped value that holds one would then be redacted up
to its closing text). Pin it with a unit test and record the delta in `golden/redaction/deltas.json`.

## Resolution (quick 261204-7jf, 2026-12-04)

**Cause.** The TS pattern matched the value with `.`, which in JavaScript does not match a line terminator (LF, CR,
U+2028, U+2029). `wrapped_value_end` carried that over as an early `None` at the first line terminator, so a wrapped
value holding one was not matched and stayed in the clear in the per-game log writers' header and the result's
`fullCommand`.

**Decision.** A value may span a line terminator and is redacted up to its closing text: the first `"'` whose `'` is
not doubled, the same closing rule as before. The match stays exact on `powershell_command`'s output, because
`windows_argument` escapes every `"` of a value as `\"` and `powershell_literal` doubles every `'`, so inside a word
`"'` is always followed by another `'`, whatever the value holds. An opening with no closing text after it still
matches nothing, so a member is never redacted to its end. On a member `powershell_command` did not build, an
unclosed value runs only to the next closing text, which errs towards hiding.

**Change.** `wrapped_value_end` no longer stops at a line terminator, and `is_line_terminator` is deleted (its only
caller was gone). The old pin `the_powershell_pattern_does_not_cross_a_line_terminator` was replaced by
`a_powershell_value_may_span_a_line_terminator_and_is_redacted_up_to_its_closing_text` (LF, CR, CRLF, U+2028 and
U+2029, both word shapes, directly and through `powershell_command` plus `get_runner_call_without_credentials`, with
no line terminator left on the logged line). The three-repeats test is renamed
`every_occurrence_of_a_repeated_flag_is_redacted_in_the_argument_list_with_one_value_spanning_a_line_terminator` and
now expects the `a\nb` slot redacted. `an_unclosed_powershell_value_is_redacted_only_up_to_the_next_closing_text`
replaced the next-opening test and pins the over-redaction bound, and the PowerShell-to-argv parity loop gained three
multi-line argv (6 cases to 9).

**Golden.** `golden/redaction/deltas.json` records `powershell-value-spans-a-line-terminator`, which amends the
no-line-terminator clauses of `repeated-flag-equals-form-and-credential-env-redacted` and leaves that reason as
recorded. `vectors.json` and `MANIFEST.json` are byte-identical, and no recorded redact vector holds a line
terminator; the new golden test `the_line_terminator_delta_is_recorded_and_no_recorded_vector_holds_one` pins that,
so all 88 vectors compare as recorded.

**TS side.** No twin. `src/backend/commandRunner.ts` was deleted in 88.2-24 (`686537757`), and
`getRunnerCallWithoutCredentials` is a forbidden identifier in `launchPortComplete.test.ts`, so nothing on the TS side
changes.

**Verified.** On the Windows host: after commit `86538b22b`, lib `runner::` 83 passed, `golden_redaction` 15,
`golden_runner` 28, the whole gamelib-launch crate 0 failed. After commit `00dd6441e`, lib `runner::` 83 passed,
`golden_redaction` 15, `golden_runner` 28, clippy `-D warnings` and `cargo fmt --check` clean. Both guard mutations
(redact to the end of an unclosed member; put the line-terminator stop back) were seen red and undone.
