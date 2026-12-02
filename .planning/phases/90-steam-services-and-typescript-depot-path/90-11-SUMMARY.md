---
phase: 90-steam-services-and-typescript-depot-path
plan: 11
subsystem: steam
tags: [rust, steam, sign-in, qr, credentials, steamguard, sign-out, golden-replay, steamsvc]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-05 golden/signin_qr (21) and golden/signin_credentials (26); 90-04 golden/signout (6); 90-07 CachedToken and AuthTriggerState; 90-08 SessionPolicy (acquire_with_token, sign_out_fence, note_signed_in)
provides:
  - SignIn in gamelib-steamsvc (start_qr, poll_qr, start_credentials, poll_credentials, submit_guard, sign_out, view)
  - QrReply, CredentialReply, GuardReply (the renderer payloads, unchanged), CredentialArgs and GuardArgs (redacted Debug), SessionState, SignInView
  - the copied constants RUST_WAIT_INTERVAL_MS, RUST_WAIT_MAX_ITERATIONS, STATUS_READ_FAILURE_LIMIT, WRONG_GUARD_CODE_ERESULTS, SIGN_IN_PERSONA_TIMEOUT_MS
affects: [90-14, 90-15, 90-16, 90.2]

status: complete
commits: 3
plan_head_before: 837d4cf028c152cbb8f720c6283ecc5f0ed26f6d
plan_head_after: d95446354660f16d6703085254ac2b2b65dba0be
actuals:
  tokens: 28000
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "A fire-and-forget call is polled once in the caller's turn, so its first CM channel is issued when the TypeScript issued it, and only what is left runs on the runtime holding a shutdown registrant and stopping on the shutdown token (spawn_detached)"
    - "The memoised finalise is a futures Shared stored on the slot at once; the background owner and a settle wait both drive the same future, so overlapping polls finalise once"
    - "Slot identity is the Arc (the TS compares the slot object), so a poll that held a slot across an await can ask whether it is still the live one"
    - "A replay harness that keeps ONE merged call order (Rust channels, keyring calls, config writes, outcome calls) so the recorded result.order is compared, not assumed; every CM answer is delivered one scheduler turn late so overlapping polls interleave as they do against a real CM"

key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_qr.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_credentials.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signout.rs
    - src-tauri/crates/gamelib-steamsvc/tests/signin_harness/mod.rs
    - .planning/todos/pending/2026-12-02-steam-sign-in-poll-of-a-superseded-flow-marks-the-newer-attempt-done.md
    - .planning/todos/pending/2026-12-02-steam-sign-in-rejected-start-leaves-the-session-state-waiting.md
    - .planning/todos/pending/2026-12-02-steam-sign-in-token-write-failure-still-signs-in.md
    - .planning/todos/pending/2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds.md
    - .planning/todos/pending/2026-12-02-steam-credential-poll-after-sign-out-answers-error-for-a-flow-nobody-started.md
    - .planning/todos/pending/2026-12-02-steam-credential-start-with-an-unknown-status-leaves-the-flow-uncancelled.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/signin.rs
    - src-tauri/crates/gamelib-steamsvc/src/lib.rs

key-decisions:
  - "A `done` flow status with no refresh token is an error (`malformedDone`), not a finalise of an undefined token as the TS would have attempted; the CM always sends one, so it is a latent trap, not a recorded behaviour"
  - "The finalise and the fire-and-forget cancels are spawned (registrant held while in flight, stopped on the shutdown token); the anonymous close in sign_out is issued, not awaited, so the trigger reset stays ahead of every await as the TS comment requires"
  - "SignIn::seed_state is a #[doc(hidden)] pub test seam: the signout goldens start from a state dirtied field by field, and no public flow reaches it"
  - "A done reply or a held call the oracle opened by hand: the recording keeps a held call's reply as null, so the replay puts the answer the oracle's own source opened it with (answer_held_call) on the first null-reply call"
  - "The config comparison treats a file holding only the `__internal__` marker as an absent one: the TS config store writes the file on a delete of a key that was never there, the Rust store writes nothing, and the two read identically"

patterns-established:
  - "The scripted ports are wrapped, not edited: HarnessCm, OrderedToken, OrderedConfig and OwnerSink live in tests/signin_harness and the shared tests/common is untouched"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "QR sign-in (start, poll, rotation reported once, three read failures cancel, supersede, sign-out during finalise, overlapping polls finalising once, persona fallbacks) runs in Rust and replays all 21 golden/signin_qr cases: reply, merged call order, state, config, changes and time"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_signin_qr.rs"
        status: pass
    human_judgment: false
  - id: D2
    description: "Credential and SteamGuard sign-in (guard_required email/device/approve-only, the 200-read 1 s settle wait ending at 200 000 ms, wrongCode 65 and 88, failed, expired, code trim and upper-case, a poll during a submit's finalise) replays all 26 golden/signin_credentials cases"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_signin_credentials.rs"
        status: pass
    human_judgment: false
  - id: D3
    description: "sign_out runs the recorded order (fence, anonymous close, slot reset, trigger reset, CM logout, token clear, three config deletes, SignedOut last) and replays all 6 golden/signout cases; the fence and the synchronous prefix are asserted by effect"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_signout.rs"
        status: pass
    human_judgment: false
  - id: D4
    description: "The password, a guard code and the refresh token are redacted in Debug and absent from every captured log line"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/src/signin.rs#tests::credential_and_guard_args_never_print_their_secrets"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_signin_credentials.rs#the_credential_sign_in_replays_what_the_typescript_did"
        status: pass
    human_judgment: false

duration: 21min
completed: 2026-12-02
---

# Phase 90 Plan 11: Sign-in and sign-out in Rust Summary

**QR, credential and SteamGuard sign-in plus sign-out run in the services crate as `SignIn`, answer the renderer's payloads unchanged, and replay 53 recorded golden cases (21 QR, 26 credentials, 6 sign-out) under paused tokio time, including the Pitfall 4 fences.**

## Performance

- **Duration:** about 21 min (2026-12-02T05:52:10Z to about 06:13Z, plus SUMMARY)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 12 (1 source file rewritten from a stub, 1 doc edit, 4 test files, 6 todos)

## Accomplishments

- **The finalise (Pitfall 4).** The refresh token is written before the persona logon (the tracer replay asserts the keyring `set` precedes the `steamcm_session_acquire` that carries it); the finalise is memoised on the slot as a `Shared` future so overlapping polls finalise once; it captures the sign-out count and the slot identity, so a superseded or signed-out finalise clears the token it stored, a sign-out before the commit leaves `isLoggedIn` unset, and `userData` is written only while the count is unchanged. The commit is `isLoggedIn` true, `credentialsMissing` deleted, `note_signed_in` (the epoch bump, P-10), one `SignInChange::SignedIn`. The persona read is bounded at 5000 ms and falls back to `accountName || 'Steam User'`.
- **A poll that reads `done` answers at once with no username** and finalises in the background, as the TS did; a later poll reads the username from the session state. Three consecutive status-read failures cancel the flow; one good read resets the count; a challenge rotation is reported once.
- **Credentials:** `guard_required` for email, device, approve-only and an unknown guard type; the settle wait is 200 real `tokio::time::sleep` iterations of 1 s (a step ends at 200 000 ms under paused time); `submit_guard` trims and upper-cases the code and answers `wrongCode` for 65 and 88, `failed`, `expired`.
- **Sign-out:** the session fence first (before any await), the anonymous close issued not awaited, the slot reset with the live flow cancelled, the trigger reset still ahead of every await, the CM logout (a failure is a warning), the token clear (cache invalidated first), the three config deletes, `SignedOut` last. A test holds the CM logout in flight and asserts the trigger is already relocked and the sign-out count already moved while `isLoggedIn` is still set and nothing was sent; another has a logon in flight when the sign-out lands and asserts it keeps no lease and sends no verdict.
- **D-19:** the background finalise, the fire-and-forget cancels and the anonymous close run through `spawn_detached` (polled once in the caller's turn, then spawned, a registrant held only while in flight, stopped on the shutdown token); the settle wait holds one for its loop and stops on the token. `lib.rs` now says where the crate spawns.

## Task Commits

1. **Task 1 (tracer): `SignIn` and the first QR sign-in replayed** - `8a9e26e04`
2. **Task 2: every QR fence, the credential and SteamGuard flow, and the six D-18 todos** - `9617232a8`
3. **Task 3: `sign_out` in the recorded order, golden/signout** - `d95446354`

The tracer feedback gate ran as an automated re-run of Task 1's `<verify>` (default `end-of-phase` mode, automated-only verify): it passed before expansion.

## Verification

- `cargo test -p gamelib-steamsvc`: all suites pass. `golden signin_qr: compared 21 floor 21`, `golden signin_credentials: compared 26 floor 26`, `golden signout: compared 6 floor 6`. The other families are unchanged (session 28, token 27, trigger 40, probe 9, client_setup 23).
- `cargo clippy -p gamelib-steamsvc --all-targets -- -D warnings` and `cargo fmt -p gamelib-steamsvc --check` clean.
- `! grep -nE 'thread::sleep|block_on' src/signin.rs` holds; `PENDING` is empty in the three replays.
- A deliberate mutation (the read-failure limit 3 to 4) turned the credentials replay red, so the comparison is not vacuous.
- `pnpm planning-gates`: 12/12 passed with the six new todos. The Rust files are not seen by prettier; no prettier check applies.

## Decisions Made

See `key-decisions` above.

## D-18 candidates

Copied as recorded (the `signin_*` and `signout--*` goldens replay them), one todo each (three triage keys, `platform: any`, `ready: code`):

| Todo | Case | Severity |
| ---- | ---- | -------- |
| `steam-sign-in-poll-of-a-superseded-flow-marks-the-newer-attempt-done` | `signin_qr--superseded-poll-answers-done-for-newer` | major |
| `steam-sign-in-rejected-start-leaves-the-session-state-waiting` | `signin_credentials--start-error`, `signin_qr--start-rejects` | medium |
| `steam-sign-in-token-write-failure-still-signs-in` | `signin_qr--token-write-fails-still-signs-in` | medium |
| `steam-sign-in-poll-answers-done-before-the-finalise-succeeds` | `signin_credentials--guard-submit-overlapping-poll`, the `*-done-without-username-first` cases | medium |
| `steam-credential-poll-after-sign-out-answers-error-for-a-flow-nobody-started` | `signin_credentials--poll-without-start`, every `signout--*` (90-04's reset note) | minor |
| `steam-credential-start-with-an-unknown-status-leaves-the-flow-uncancelled` | `signin_credentials--start-error` | minor |

90-04's `signout--clear-token-fails` candidate is already filed by 90-07 as `2026-12-02-steam-token-failed-clear-and-write-are-silent.md` (its text names the sign-out path), so no new todo.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A shared test harness the plan did not list**
- **Found during:** Task 1
- **Issue:** the three replays need one merged call order, held calls, a verdict-applying sink and a step comparison; `tests/common` is the 90-02 file every other family uses and the plan lists no shared file.
- **Fix:** `tests/signin_harness/mod.rs` wraps the scripted ports (it is a module directory, so cargo does not treat it as a test target); `tests/common` is untouched.
- **Files modified:** `src-tauri/crates/gamelib-steamsvc/tests/signin_harness/mod.rs`
- **Commit:** `8a9e26e04`, extended in `9617232a8`

**2. [Rule 3 - Blocking] The recording keeps a held call's reply as `null`**
- **Found during:** Task 2
- **Issue:** the oracle held the persona read and one status read by hand with a promise it opened later; the golden records `null` for them, so a scripted CM would answer `null` and the finalise would fall back to the account name where the recording shows the persona name.
- **Fix:** `answer_held_call` puts the answer the oracle's own source opened the call with on the first null-reply call; nothing else in a recording is edited.
- **Commit:** `9617232a8`

### Other notes

- `signin.rs` was written whole in Task 1 (the credentials, guard and sign-out methods included, since they share the slot, the finalise and the state); Task 2 and Task 3 added their replays and the tests that exercise the rest. The tracer commit therefore holds more production code than its replay covers; the replays arrive task by task as the plan has them.
- `lib.rs`'s module doc said the crate spawns nothing; it now names the sign-in's detached work.
- The two oracle harness gaps are answered in the replay, not edited in the goldens: the sign-in oracles' `SteamUser` had no anonymous client (so `steamcm_anon_close` is not in their lists) and the sign-out oracle's sign-in state had no cancel hook (so `steamcm_signin_cancel` is not in its list). `HarnessCm` swallows the channel the recording lacks and the sign-out replay asserts one cancel exactly when a flow was live.
- The TS config store materialises its file (holding only `__internal__`) on a delete of a key that was never there; the Rust store writes nothing. The replay compares the two as equal. If 90-14's `ConfigPort` over the `StoreHost` ever needs the file to exist, that is its concern, not a sign-in behaviour.
- The oracle's markers `resetSignInState`, `resetSteamAuthTrigger`, `generationBump` and `leasesDropped` have no Rust port behind them and are dropped from the recorded order; the fence and the trigger reset are asserted by effect, and the lease table stays the shim's (90-16).

## Issues Encountered

None beyond the two deviations above; the first full QR run failed on exactly those, and 21 of 21 passed after them.

## Known Stubs

None. `SignIn::seed_state` is a deliberate test seam (`#[doc(hidden)]`), not a stub.

## Threat Flags

None. The new background tasks open no socket and spawn no process; each holds a shutdown registrant. Threat register: T-90-31 (redacted Debug on `CredentialArgs`, `GuardArgs` and `DoneInfo` with a unit test, and a log capture across every replay asserting no log line holds the password, a guard code, the token or the account name) is mitigated; T-90-32 (slot identity and sign-out-count fences, `token.clear()` on a fence, the `superseded-by-newer`, `signout-during-finalise` and `signout-before-token-write-lands` goldens) is mitigated; T-90-33 (one memoised `SignedIn`, one `SignedOut`, asserted in `overlapping-polls-finalise-once` and the signed-in-with-lease test) is mitigated; T-90-34 (the 200-iteration bound ends at 200 000 ms in `settle-timeout`, a registrant only while in flight, stop on the shutdown token) is mitigated; T-90-SC: no package was installed.

## Next Phase Readiness

90-14 can hold `Arc<SignIn>` in the services assembly and 90-15 can wrap `start_qr`, `poll_qr`, `start_credentials`, `poll_credentials`, `submit_guard` and `sign_out` as native channels; the replies serialise to the TS payloads. The shell's `ConfigPort` must apply `userData` with `username` before `steamId` (the order the TS wrote).

## Self-Check: PASSED

- Created files exist: `signin.rs`, `golden_signin_qr.rs`, `golden_signin_credentials.rs`, `golden_signout.rs`, `signin_harness/mod.rs`, the six todos.
- Commits exist on HEAD: `8a9e26e04`, `9617232a8`, `d95446354`.
