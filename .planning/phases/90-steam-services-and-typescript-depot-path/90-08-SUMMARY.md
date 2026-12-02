---
phase: 90-steam-services-and-typescript-depot-path
plan: 08
subsystem: steam
tags: [rust, steam, session-policy, configure-gate, golden-replay, shutdown-contract]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-04 golden/session (28 cases) recorded from SteamUser over RustCmSession; 90-02 the gamelib-steamsvc crate, ports and scripted loader; 90-07 CachedToken and AuthTriggerState
provides:
  - SessionPolicy (acquire, acquire_with_token, acquire_open, ensure_connected, release, logon_failure, persisted_steam_id64, sign_out_fence, note_signed_in, mark_shutting_down) replayed against all 28 golden/session cases
  - AcquireReply / AcquireRefusal / LogonFailure / LeaseGrant, with the wire shape the 90-16 shim receives (licences carried, null when unreadable)
  - is_credential_refusal (EResults 5, 15, 26, 27, 63 or the names)
  - ConfigureGate (ensure, admit), CONFIGURE_BOUND (10 s) and needs_configure, with SessionPolicy::with_configure_gate
affects: [90-09, 90-11, 90-12, 90-13, 90-14, 90-16]

status: complete
commits: 3
plan_head_before: adfb51efbab42432083f4d584b216651f9f5be6d
plan_head_after: 7e25f7ddabe9c8cd089f31f601ac61009ba3c9b9
actuals:
  tokens: 17600
  tasks: 3
  commits: 3

tech-stack:
  added: ["log 0.4 (already in the lockfile; the crate's diagnostics facade)"]
  patterns:
    - "A replay stands in for the sign-in probe owner: an OwnerSink applies each Verdict to the config document (expired latches credentialsMissing, healthy clears it) and records the result label, so the policy only SENDS the verdict and the document after a step is still comparable to the recorded one"
    - "A logon held in flight is a one-shot ScriptedCm::hold(channel): the call is recorded when issued, its answer is withheld until a Notify fires, so sign-out and shutdown fences are driven by tokio::join! in one task with no spawn"
    - "The configure attempt is a futures Shared future in the gate's state, driven by whichever caller polls it, bounded by tokio::time::timeout; no task outlives a caller"

key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs
    - src-tauri/crates/gamelib-steamsvc/tests/configure.rs
    - src-tauri/crates/gamelib-steamsvc/tests/session_shutdown.rs
    - .planning/todos/pending/2026-12-02-steam-absent-token-latches-credentials-missing-without-a-verdict.md
    - .planning/todos/pending/2026-12-02-steam-ensure-connected-clears-credentials-missing-without-a-verdict.md
    - .planning/todos/pending/2026-12-02-steam-logon-rejected-without-detail-records-no-failure.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/session.rs
    - src-tauri/crates/gamelib-steamsvc/src/configure.rs
    - src-tauri/crates/gamelib-steamsvc/tests/common/mod.rs
    - src-tauri/crates/gamelib-steamsvc/Cargo.toml
    - src-tauri/Cargo.lock

key-decisions:
  - "The configure gate guards the calls that open or check a session (acquire, acquire_open, ensure_connected); lease-bound calls (licences, release) are not gated because only a configured session hands out a lease"
  - "A failed configure answers client-not-ready (acquire), None (acquire_open) or false (ensure_connected) without sending the CM call, where the TS sent it and let Rust refuse: same word, one fewer round trip"
  - "SessionPolicy keeps a set of lease ids it handed out, so release is idempotent per lease and an unknown lease makes no CM call; sign_out_fence does not clear it, because the TS logout dropped its lease table, not the Rust session's leases"
  - "The replay compares step results, config document, sign-in changes and the owner's latched/cleared/unchanged labels but not the recorded epoch number: the Rust epoch is its own counter, and the fence is asserted by dedicated tests"
  - "The three D-18 candidates 90-04 listed for session are copied as recorded and filed as todos; the signout and redeem candidates belong to 90-11 and 90-12"

patterns-established:
  - "The policy sends verdicts as one-way SignInChange values under an epoch captured at logon start; it never writes credentialsMissing for a verdict, only for the two direct writes the TS made (absent token, open session)"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "SessionPolicy reproduces every acquire refusal (shutting-down, not-signed-in, token-unreadable, token-absent with credentialsMissing, client-not-ready, logon-rejected), the generation and shutdown fences during a logon, the healthy and expired verdicts as SignInChange values, acquire_open, ensure_connected and the licence list on the reply (null when unreadable)"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs (golden session: compared 28 floor 28, PENDING empty)"
        status: pass
    human_judgment: false
  - id: D2
    description: "P-10: a verdict is sent only under the epoch captured at logon start, so a sign-in or sign-out completing during a logon drops it (expired and healthy), and a credential refusal under an unmoved epoch sends exactly one Verdict(Expired)"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs#a_credential_verdict_is_sent_once_and_only_under_the_epoch_it_started_in"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs#a_healthy_verdict_is_fenced_by_the_same_epoch"
        status: pass
    human_judgment: false
  - id: D3
    description: "ConfigureGate shares one bounded configure attempt between concurrent callers, remembers success, forgets a failure or a 10 s timeout so the next session operation retries, and never gates sign-in, store or anonymous channels; a failed boot configure does not strand the next acquire"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/configure.rs (6 tests under paused time)"
        status: pass
    human_judgment: false
  - id: D4
    description: "D-19: a logon in flight holds a gamelib_core shutdown registrant across its await only, an acquire refuses shutting-down once the process-wide token is cancelled, and the policy spawns no task and calls no block_on"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/session_shutdown.rs"
        status: pass
    human_judgment: false
  - id: D5
    description: "Whether the registrant is held across a real logon and released at its end is asserted by reading the code, not by a test: Shutdown exposes no query for its held names, and draining a shared global would cancel it for the whole test process"
    requirement: "STM-02"
    verification: []
    human_judgment: true
    rationale: "No observable seam on the Shutdown registry; the live gate for exit behaviour belongs to the plan that wires the services into the app (90-14)"

duration: 19min
completed: 2026-12-02
---

# Phase 90 Plan 08: Session policy and configure gate Summary

**The CM session policy and the configure gate are in-process Rust state in gamelib-steamsvc: SessionPolicy replays all 28 golden/session cases (every refusal, both fences, the healthy and expired verdicts as SignInChange values, acquire_open, ensure_connected, licences carried on the reply), and ConfigureGate shares one 10 s-bounded configure attempt and retries a failed one on the next session operation.**

## Performance

- **Duration:** 19 min (2026-12-02T04:55:25Z to about 05:15Z)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 11 changed in the three task commits (5 Rust sources and tests created or modified under the crate, 3 test files created, 3 todos, Cargo.lock)

## Accomplishments

- **Tracer (Task 1):** `SessionPolicy::acquire` on the success path, in the TS order: signed-in check, token read through the shared `CachedToken` with the trigger's current label, epoch and generation capture, failure cleared, `cm.session_acquire` under a shutdown registrant, generation fence, licence read (null on a `{ok:false}` reply, lease dropped on a rejected call), `Verdict(Healthy)` under the epoch fence. `AcquireReply` serialises to `{ok, leaseId, steamId, licenses}` or `{ok:false, refusal}` and carries no token. The replay drives ops over `ScriptedCm`, `ScriptedTokenSource` and a real `steam_store/config` row and prints `golden session: compared N floor N`.
- **Every refusal, fence and verdict (Task 2):** the rejected-logon branch (records the failure; `Verdict(Expired)` only when `is_credential_refusal`, a numeric EResult deciding alone and the name only without one), `acquire_with_token` (skips the signed-in check and the token read), `acquire_open` (carries licences, logs the `CM session reused` line), `ensure_connected` (status, then ensure-connected which deletes `credentialsMissing`, else acquire `user-refresh` and release), idempotent `release`, `sign_out_fence`, `note_signed_in`, `persisted_steam_id64` (digits only), `mark_shutting_down` and the shutdown token. Result: `golden session: compared 28 floor 28`, `PENDING` empty.
- **ConfigureGate (Task 3):** `ensure()` shares one attempt as a `Shared` future, remembers success, forgets failure or a `CONFIGURE_BOUND` timeout; `admit(op)` passes ungated channels (`needs_configure`) straight through; `SessionPolicy::with_configure_gate` puts it in front of acquire, acquire_open and ensure_connected. Six paused-time tests, including the one that matters: a failed boot configure, then an acquire that retries it and succeeds.

## Task Commits

1. **Task 1 (tracer): SessionPolicy::acquire on the success path** - `252e9883f`
2. **Task 2: every refusal, fence and verdict, golden/session complete** - `9edb6e0a7`
3. **Task 3: ConfigureGate** - `7e25f7dda`

The tracer feedback gate ran as an automated re-run of Task 1's `<verify>` (default `end-of-phase` mode, automated-only verify): it passed before expansion.

## Verification

- `cargo test -p gamelib-steamsvc`: lib 19, configure 6, golden_loader 10, golden_probe 2, golden_session 7 (the compared line is `golden session: compared 28 floor 28`), golden_token 1, golden_trigger 1, nested_runtime 1, session_shutdown 1, token_source 17, all passing, three consecutive full runs green.
- `cargo clippy -p gamelib-steamsvc --all-targets -- -D warnings` clean; `cargo fmt -p gamelib-steamsvc --check` clean.
- Acceptance: `PENDING` empty (`! grep` on the non-empty form matches nothing); no `block_on` and no `tokio::spawn` in `session.rs`; `grep -c CONFIGURE_BOUND configure.rs` is 3; `tests/configure.rs` holds the five named cases plus a sixth (a failed configure answers `client-not-ready` and is not cached); `session--logon-rejected-not-credential` produces no `SignInChange` and `session--logon-rejected-credential` exactly one `Verdict(Expired)` (compared per step against the recording).
- The Rust-only `.rs` files are not seen by prettier; no prettier check applies. `pnpm planning-gates`: 12/12 passed with the three new todos.

## Decisions Made

See `key-decisions` above.

## D-18 candidates

Copied as recorded, one todo each (three triage keys, all `platform: any`, `ready: code`):

| Case | What looks wrong | Severity | Todo |
| ---- | ---------------- | -------- | ---- |
| `session--token-absent-sets-credentials-missing` | an absent token writes `credentialsMissing` directly with no verdict, so the sign-in row is not told | medium | `2026-12-02-steam-absent-token-latches-credentials-missing-without-a-verdict.md` |
| `session--ensure-connected-open` | an open session deletes `credentialsMissing` directly, again with no verdict | minor | `2026-12-02-steam-ensure-connected-clears-credentials-missing-without-a-verdict.md` |
| `session--logon-rejected-without-detail` | a refusal with no `logonFailure` records no failure and no verdict | minor | `2026-12-02-steam-logon-rejected-without-detail-records-no-failure.md` |

The signout and redeem candidates in 90-04's table belong to 90-11 and 90-12.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Scripted CM could not hold a logon in flight**
- **Found during:** Task 2 (`session--signout-during-logon`, `session--shutdown-during-logon`)
- **Issue:** the fence cases need the logon's answer withheld while a sign-out or shutdown runs; `ScriptedCm` answered every call at once, and it is the shared scripted port (`tests/common/mod.rs`, not in the plan's file list).
- **Fix:** an additive, one-shot `ScriptedCm::hold(channel) -> Arc<Notify>`: the call is checked and recorded when issued, and its answer waits for the notify. No existing caller changed.
- **Files modified:** `src-tauri/crates/gamelib-steamsvc/tests/common/mod.rs`
- **Commit:** `252e9883f`

**2. [Rule 3 - Blocking] The crate had no way to log**
- **Found during:** Task 1 (the plan calls for warning lines and the `CM session reused` info line, and 90-07 recorded that the crate has no log port)
- **Issue:** a warning for an unreadable token, a failed release, an unreadable licence list and a failed configure has nowhere to go.
- **Fix:** `log = "0.4"` added to the crate's `Cargo.toml` (already in `Cargo.lock`; the lockfile gains one dependency line). Lines go through the `log` facade, which `gamelib-log`'s bridge already feeds; each names a reason or a refusal only, never a token or a CM error string. Under the bridge's default level only warnings reach `gamelib.log` (the target `gamelib_steamsvc` maps to the Backend prefix, not Steam); the info line appears at debug level. Mapping the target to the Steam prefix is the shell plan's call (90-14).
- **Files modified:** `src-tauri/crates/gamelib-steamsvc/Cargo.toml`, `src-tauri/Cargo.lock`
- **Commit:** `252e9883f`

**3. [Rule 2 - Missing critical] Shutdown-token refusal needed a test in its own process**
- **Found during:** Task 2
- **Issue:** D-19 says an acquire refuses once the global token is cancelled; a token cannot be un-cancelled, so asserting it in `golden_session.rs` would poison every other test in that binary.
- **Fix:** `tests/session_shutdown.rs`, a binary of its own, drains the global with a zero budget and asserts every acquire path refuses with no CM call and no keyring read.
- **Commit:** `9edb6e0a7`

**4. [Plan reading] `ConfigureGate::admit` and `LeaseGrant` added to the surface**
- `admit(op)` is the "ungated ops pass straight through" rule as a method, so 90-11 and the shim use the same table; `LeaseGrant` is the shared shape of an acquire's and an acquire_open's success. Both are additions to the plan's artifact list, not changes to it.

**Total deviations:** 3 auto-fixed (2 Rule 3, 1 Rule 2) plus 1 surface addition. **Impact:** none on behaviour recorded by the goldens.

## Issues Encountered

- The first replay run of the rejected-logon cases failed on the config document: the TS verdict latches `credentialsMissing` inside `applySignInVerdict`, the sign-in owner's work, which the policy only triggers. The replay gained an `OwnerSink` that applies each `Verdict` to the config and compares its `latched/cleared/unchanged` label with the recorded one; the policy itself writes `credentialsMissing` only where the TS did directly.
- One full `cargo test -p gamelib-steamsvc` run (piped through grep, while a clippy build was also running) left the `session_shutdown` binary idle for about three minutes and had to be killed. It did not recur: that binary ran 66 times alone with no failure, `configure` 60 times, and three further full runs were green. Cause not identified.

## Known Stubs

None.

## Threat Flags

None. `log` is a new dependency edge but no new network, auth path, file access or trust-boundary surface. Threat register: T-90-21 (generation fence after the logon await: `session--signout-during-logon` and `session--shutdown-during-logon`), T-90-22 (epoch captured at logon start fences every verdict: the two P-10 tests), T-90-23 (`AcquireReply` carries no token, a Debug test in `session.rs`, the replay asserts every reply's Debug output lacks the synthetic token, log lines name a reason or a refusal only) and T-90-24 (bounded attempt, failure forgotten, retry on demand: `tests/configure.rs`) are mitigated by the tests above; T-90-SC: no package was installed (`log` was already in the lockfile).

## Next Phase Readiness

90-11 (sign-in and sign-out) calls `sign_out_fence()` first and `note_signed_in()` on success, and uses `acquire_with_token` for the persona logon. 90-14 assembles the policy: it must call `with_configure_gate` (the goldens build it without one), supply the real `SignInSink` that latches and publishes, and map the `gamelib_steamsvc` log target. 90-16's shim receives `acquire(...).to_wire()` and keeps the lease table, whose `getClient`, live-client and release-closure halves this plan did not replay (it checked `getClient`'s `held` flag against `held_count()` and against the leases the scenario was granted).

## Self-Check: PASSED

- Created files exist: `golden_session.rs`, `configure.rs`, `session_shutdown.rs` under the crate's `tests/`, and the three todos.
- Commits exist on HEAD: `252e9883f`, `9edb6e0a7`, `7e25f7dda`.
- Measured: `git rev-list --count adfb51efb..HEAD` is 3, matching `commits: 3`.
