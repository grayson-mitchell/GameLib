---
phase: 90-steam-services-and-typescript-depot-path
plan: 12
subsystem: steam
tags: [rust, steam, redeem, golden-replay, steamsvc, never-resend, key-redaction]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-04 golden/redeem (23 cases) recorded from the TypeScript redeemKey and the redeemSteamKey handler; 90-08 SessionPolicy (acquire carries the licence list on the reply, release is idempotent)
provides:
  - redeem in gamelib-steamsvc (redeem, redeem_untrusted, verify_ambiguous, classify_purchase_result)
  - RedeemPayload (key redacted in Debug; validate = the inbound schema, from_untrusted = the handler's own check), PayloadRejection (paths and codes, no value), RedeemReply, RedeemOutcome, RedeemStore, EPurchaseResult constants
  - golden_redeem replaying all 23 golden/redeem cases with a captured-log assertion that no line holds the key
affects: [90-15, 90-16, 90.2]

status: complete
commits: 2
plan_head_before: 0c54336e0125c7dcfa58840d6e7fcf44f4a32807
plan_head_after: de751fd1d43fc0e1640c6007231bc2826d2399ea
actuals:
  tokens: 8400
  tasks: 2
  commits: 2

tech-stack:
  added: []
  patterns:
    - "A redeem attempt is an enum (Done | Ambiguous(Option<snapshot>)): the lease is released before the ambiguous branch runs, and the only way to a second CM call is verify_ambiguous, which has no redeem_key in it, so never-resend holds by construction and the golden pins it"
    - "A port error's text is never printed: the module logs a kind word from a lowercase allow-list or the fixed word `transport`, so an error that echoes the key cannot reach a log line"
    - "The test binary installs a capturing log::Log once and searches the whole capture for the key and the token mark after every case, with a canary (the outcome line of a replayed redeem must be in the capture) so an empty capture cannot pass for a clean one"

key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs
    - .planning/todos/pending/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md
    - .planning/todos/pending/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/redeem.rs

key-decisions:
  - "RedeemPayload has no serde Deserialize: serde's own errors quote the offending value (`invalid type: integer 12345`), which for a key is a leak. The boundary is two hand-written checks that name a path and a code only: validate (the zod schema) and from_untrusted (the handler's)"
  - "redeem takes the payload by value and moves the key into the CM call, so no second copy of the key outlives the call"
  - "A CM refusal with ok:true and a non-OK eresult is classified from its numeric purchaseResultDetails (the rejection RustCmClient made of it); a refusal with no numeric verdict, an ok:false reply of any other kind and a port error are all redeem-failed, never an invalid key (WR-01)"
  - "redeem--rejection-with-purchase-result is a TypeScript Error carrying purchaseResultDetails as a property, stored in the golden only as its message; the replay translates it to the non-OK reply the CM sends (details 53, which the recorded answer rate-limited confirms), because the Rust has no exceptions"
  - "The two D-18 candidates 90-04 listed for redeem are copied as recorded and filed as todos"

patterns-established:
  - "The 90-04 oracle's validateInbound steps are replayed against the Rust schema: the Rust refusal is formatted into the sidecar's IPC_INVALID_ARGS text in the test and compared to the recorded string"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "SC1 / D-11: redeem classifies every EPurchaseResult bucket as the TypeScript did (0 success, 9 already-owned, 53 rate-limited, every other code invalid), answers not-connected without a lease and redeem-failed for a rejection or failure without a numeric detail; golden/redeem replays"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs (golden redeem: compared 23 floor 23, PENDING empty)"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs#every_purchase_result_has_the_bucket_the_typescript_gave_it"
        status: pass
    human_judgment: false
  - id: D2
    description: "Pitfall 5 / T-90-35: an ambiguous result is verified by a licence diff on a second lease and never resent; a null pre-list answers redeem-failed; a new package id answers success with { '<id>': '' }. Every ambiguous replay holds exactly one steamcm_redeem_key"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs (the five redeem--ambiguous-* cases; a mutation that resends or skips the verify fails them)"
        status: pass
    human_judgment: false
  - id: D3
    description: "T-90-37: the trust boundary answers what the recorded sidecar path answered for a malformed store, an empty key, a non-string key, a null payload, an extra property and an over-long key, before any acquire"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs (redeem--malformed-store, redeem--empty-key, redeem--non-string-key, redeem--null-payload, redeem--zod-only-rejections)"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs#the_schema_names_paths_and_codes_and_no_value"
        status: pass
    human_judgment: false
  - id: D4
    description: "Pitfall 7 / T-90-36 / T-28-04: no log line, error or Debug output carries the key; a capturing logger over every replayed case is searched for it, and a port error that echoes the key and a marker is not printed"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs (log_problems after every case, with a canary) and #a_transport_error_text_is_never_logged"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/src/redeem.rs#the_payload_debug_output_does_not_hold_the_key"
        status: pass
    human_judgment: false

duration: 13min
completed: 2026-12-02
---

# Phase 90 Plan 12: Redeem Summary

**Redeem is Rust in gamelib-steamsvc: a key goes out on a `redeem` lease, every EPurchaseResult bucket is classified as the TypeScript did, an ambiguous result is verified by a licence diff on a second lease and never resent, and the key appears in no log line, error or Debug output across all 23 golden/redeem cases.**

## Performance

- **Duration:** 13 min (2026-12-02T06:15:31Z to about 06:28Z)
- **Tasks:** 2 of 2 (Task 1 was the tracer)
- **Files:** 4 changed in the two task commits (redeem.rs, golden_redeem.rs, two todos)

## Accomplishments

- **Tracer (Task 1):** `RedeemPayload` (Debug redacts the key), `RedeemReply` in the TS field order, `classify_purchase_result` and `redeem` over a `redeem` lease: acquire (the licence list rides on the reply), `steamcm_redeem_key`, release. `redeem--ok` replays; the scripted CM asserts the recorded order acquire, licences, redeem_key, release and no other call.
- **Every bucket and the failure shapes (Task 2):** 0 success, 9 already-owned, 53 rate-limited, 13/14/15/24/-1/any other invalid; a refused acquire is `not-connected`; a port error, an `ok:false` reply of any kind and a non-OK refusal with no numeric verdict are `redeem-failed`.
- **Never resend (Task 2):** `redeem_once` releases the first lease and returns `Ambiguous(Option<snapshot>)`; `verify_ambiguous` acquires a second `redeem` lease, diffs its licence list against the snapshot and answers `success` with `{ "<id>": "" }` for a new id, `redeem-failed` for none, for an unknown snapshot, a refused lease or an unknown licence list. There is no `redeem_key` call in that function. The five `redeem--ambiguous-*` replays hold exactly one `steamcm_redeem_key` each, asserted on the recording and enforced against the Rust by the scripted CM (an extra call fails the case). A mutation that skipped the verify failed three of them.
- **Boundary (Task 2):** `RedeemPayload::validate` is the inbound schema (a strict object, `store` is `steam`, `key` 1 to 64 UTF-16 units) answering paths and zod codes only; `redeem_untrusted` is the handler's own check answering `invalid-request` before any acquire. The five boundary cases replay, including the recorded `IPC_INVALID_ARGS` text rebuilt in the test from the Rust refusal.
- **No key in any log (Task 2):** a capturing `log::Log` is installed in the test binary; after every case the whole capture is searched for `AAAAA-BBBBB-CCCCC` and `fake-refresh-token`, with a canary line so an empty capture cannot pass. A separate test scripts a port error that echoes the key and a marker and asserts neither reaches a log line.

## Task Commits

1. **Task 1 (tracer): redeem success path replays redeem--ok** - `cb1b046a8`
2. **Task 2: every bucket, the never-resend verify, the boundary and the no-key-in-logs check** - `de751fd1d`

The tracer feedback gate ran as an automated re-run of Task 1's verify (default `end-of-phase` mode, automated-only verify): it passed before expansion.

## Verification

- `cargo test -p gamelib-steamsvc`: all suites green, including `golden redeem: compared 23 floor 23` and the unchanged `golden session: compared 28 floor 28`.
- `cargo clippy -p gamelib-steamsvc --all-targets -- -D warnings` clean; `cargo fmt -p gamelib-steamsvc --check` clean; `PENDING` is empty.
- The Rust-only `.rs` files are not seen by prettier; no prettier check applies. `pnpm planning-gates`: 12/12 passed with the two new todos.

## Decisions Made

See `key-decisions` above.

## D-18 candidates

Copied as recorded, one todo each (three triage keys, `platform: any`, `ready: code`):

| Case | What looks wrong | Severity | Todo |
| ---- | ---------------- | -------- | ---- |
| `redeem--malformed-store`, `redeem--empty-key`, `redeem--non-string-key`, `redeem--null-payload` | the schema refuses these before the handler, so the handler's own `invalid-request` check is reachable only by a direct call | minor | `2026-12-02-steam-redeem-handler-repeats-the-schema-check.md` |
| `redeem--not-connected` | every acquire refusal answers the same `not-connected`, so a credential refusal reads like a transient one | minor | `2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md` |

## Deviations from Plan

### Auto-fixed Issues

None - plan executed as written. Two choices inside the plan's scope, both recorded under key-decisions:

- `RedeemPayload` is not `serde::Deserialize` (the plan said "serde from the renderer's `{store, key}`"): serde's error text quotes the offending value, so a bad key type would be echoed. `validate` and `from_untrusted` read the value by hand and name a path and a code only. 90-15's Args struct can still wrap `validate`.
- `redeem--rejection-with-purchase-result` is translated in the replay to the non-OK CM reply it stands for (see key-decisions); the golden itself is untouched.

## Issues Encountered

None. The full crate test run exceeded three minutes once (the slower sign-in and sign-out suites, unrelated to this plan) and was left to finish in the background.

## Known Stubs

None.

## Threat Flags

None. No new network, auth or file surface: the module calls the CM only through `CmPort` and the session only through `SessionPolicy`. Threat register: T-90-35 (resend) mitigated by the verify-only branch and the one-`steamcm_redeem_key` assertion on every ambiguous case; T-90-36 (key in logs) by the redacted Debug, the kind-word-only logging and the captured-log assertion; T-90-37 (malformed payload) by `validate` and `from_untrusted`, both before any acquire (90-15's Args struct adds `deny_unknown_fields` on top); T-90-SC: no package was installed.

## Next Phase Readiness

90-15 can wire `redeem` to its native channel: parse the Args struct through `RedeemPayload::validate`, call `redeem(policy, cm, payload)` and return `RedeemReply::to_wire()`. Redeem's success path is never exercised live (D-11), so `golden/redeem--ok` and `--ambiguous-verified-new-package` are its only proof.

## Self-Check: PASSED

- Created and modified files exist: redeem.rs, golden_redeem.rs, the two todos.
- Commits exist on HEAD: `cb1b046a8`, `de751fd1d`.
