---
phase: 90-steam-services-and-typescript-depot-path
plan: 07
subsystem: steam
tags: [rust, steam, keychain, token-cache, auth-trigger, boot-probe, golden-replay]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-01 golden/token, golden/trigger and golden/probe recorded from the TypeScript; 90-02 the gamelib-steamsvc crate, its ports and the scripted loader
provides:
  - CachedToken over any TokenSource (success cache, in-flight dedupe, 120 s failure memo on the injected clock, epoch) replayed against 27 golden cases
  - the shell's Keychain and dev-vault TokenSource over the existing steam-refresh-token slot (no new slot, no new service string)
  - SteamAuthTrigger, RefreshLogonGrant, AuthTriggerState and the origin allowlist, replayed against 40 golden cases
  - probe_credential_presence, replayed against 9 golden cases
affects: [90-08, 90-09, 90-11, 90-13, 90-14]

status: complete
commits: 3
plan_head_before: 1f9806f5d4c7bcc03e123dfa656e4e00e6f0e3be
plan_head_after: bdbebcb14e514a4a23c53968d433f669520638c1
actuals:
  tokens: 19500
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "The shared in-flight read is a futures_util Shared future held in the cache state, not a spawned task: it is driven by whichever caller polls it, so no task outlives the callers, and a read whose first caller was cancelled is resumed by the next reader of the same epoch"
    - "A golden replay drives the step `input` (the op the TS oracle ran) and compares `result` and the keyring call list: the scripted source asserts op, slot, value and atMs under paused tokio time, and a GatedSource holds a read's answer (the call is recorded when issued) so the dedupe and the epoch run against a read that is genuinely in flight"
    - "The shell source offloads each blocking Keychain call to tauri::async_runtime::spawn_blocking holding a steam-keychain shutdown registrant, and starts none once shutdown has begun"

key-files:
  created:
    - src-tauri/src/steam_secrets.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_token.rs
    - src-tauri/crates/gamelib-steamsvc/tests/token_source.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_trigger.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_probe.rs
    - .planning/todos/pending/2026-12-02-steam-token-failed-clear-and-write-are-silent.md
    - .planning/todos/pending/2026-12-02-steam-keyring-unlock-latch-has-no-reader.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/token.rs
    - src-tauri/crates/gamelib-steamsvc/src/trigger.rs
    - src-tauri/crates/gamelib-steamsvc/src/probe.rs
    - src-tauri/src/main.rs

key-decisions:
  - "CachedToken::write and clear are total and return nothing, as the TS setToken and clearToken did; the failed-clear and failed-write goldens pin the cache state, not a return value (filed as a D-18 todo, not fixed)"
  - "ProbeOutcome is a type alias of ports::Outcome so the verdict the probe returns is the value SignInChange::Verdict carries, with no second enum to convert"
  - "The crate has no log port, so the keyring log lines live in the shell source: one issuing line naming channel, account and a trigger word (anything else is `unspecified`) before the read, and the existing outcome line after it"
  - "steam_secrets is declared with #[allow(dead_code)] in main.rs until the services assembly (90-14) calls its constructors"

patterns-established:
  - "map_refresh_origin_to_trigger is an explicit match on the seven allowlisted origins, so the TS own-property guard is structural: __proto__, constructor and every prototype-chain name are Startup"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "CachedToken reproduces the TS store: one source read for N concurrent readers, a process-lifetime cached success (absent included), a 120 000 ms failure memo on the injected clock that keeps the original reason, an epoch so an in-flight read from before invalidate never repopulates, and write and clear invalidating before the source call"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_token.rs (golden token: compared 27 floor 27)"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/token_source.rs (17 call-count tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The shell's KeyringSteamTokenSource reads, writes and deletes the existing steam-refresh-token account through keyring_account's allowlist and the bounded keyring_*_account helpers; the dev vault is chosen only for GAMELIB_DEV_SECRET_VAULT exactly 1 AND tauri::is_dev(); log lines name channel, account, outcome and a trigger word only"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/src/steam_secrets.rs (cargo test --bin gamelib-shell steam_secrets, 8 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The auth trigger reproduces createSteamAuthTrigger: the seven-origin allowlist, the grant per origin (store-exit never escalates), the Steam-inclusive runner gate (a named non-Steam runner never arms or unlocks, case-sensitive), consume-once, reset and the sticky boot-probe latch"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_trigger.rs (golden trigger: compared 40 floor 40) and the trigger.rs unit tests"
        status: pass
    human_judgment: false
  - id: D4
    description: "The boot probe answers unknown for a signed-out account before noting boot-probe, else notes it and maps present, absent and unreadable to healthy, expired and unknown through the shared CachedToken, so a second probe makes no keyring call"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_probe.rs (golden probe: compared 9 floor 9)"
        status: pass
    human_judgment: false
  - id: D5
    description: "No new Keychain prompt in a live app (85 SC3): the unit and golden evidence is the keyring call list, and a live prompt count is not measured here"
    requirement: "STM-02"
    verification:
      - kind: human
        ref: "owed to the plan that wires the shell source into a running app (90-14) and its live gate"
        status: deferred
    human_judgment: true
    notes: "A call that is not issued cannot prompt, and the goldens pin every call; whether the signed binary's ACL raises zero extra dialogs is observable only in a live run."

duration: 20 min
completed: 2026-12-02
---

# Phase 90 Plan 07: Token cache, auth trigger and boot probe Summary

**The Steam refresh-token cache (cache, dedupe, 120 s memo, epoch), the auth trigger with its origin allowlist and one-shot logon grant, and the boot credential probe are Rust, each replayed against its TypeScript-recorded golden family, with a Keychain source in the shell over the unchanged `steam-refresh-token` slot.**

## Performance

- **Duration:** 20 min
- **Started:** 2026-12-02T04:33:03Z
- **Completed:** 2026-12-02T04:53:18Z
- **Tasks:** 3
- **Files modified:** 11 (7 created)

## Accomplishments

- `CachedToken` issues exactly the keyring calls the TS store issued across all 27 recorded cases, including the 119 999 / 120 000 ms memo edge and the three epoch cases. A mutation check (memo window 119 999, epoch bump removed) turned the golden red, so the replay can fail.
- The shell gains `steam_secrets.rs`: Keychain and dev-vault `TokenSource`s that make the same `Entry` calls as `keyring_dispatch` and `info_secrets.rs` through the shared `keyring_*_account` helpers. The file holds no `Entry::new` of its own.
- `trigger.rs` replays 40 cases and `probe.rs` 9. The probe reads through the same `CachedToken` the first Refresh will, so the boot probe and the first Refresh are one Keychain read (Open Question 7).

## Task Commits

1. **Task 1 (tracer): CachedToken, golden token replay, the shell's Keychain source** - `00a91a37a` (feat)
2. **Task 2: full cache semantics against call-count tests; the failed-clear todo** - `1de27b403` (test)
3. **Task 3: trigger.rs and probe.rs against their goldens; the latch todo** - `bdbebcb14` (feat)

The tracer gate: the `<verify>` of Task 1 was re-run end to end before Task 2 started (golden token 27/27, 7 shell tests, clippy, fmt) and passed, so expansion proceeded.

## Files Created/Modified

- `src-tauri/crates/gamelib-steamsvc/src/token.rs` - `TokenOutcome` (Debug redacts), `CachedToken`, `FAILURE_MEMO_MS`
- `src-tauri/crates/gamelib-steamsvc/src/trigger.rs` - `SteamAuthTrigger`, `RefreshLogonGrant`, origin maps, `AuthTriggerState`
- `src-tauri/crates/gamelib-steamsvc/src/probe.rs` - `ProbeOutcome`, `is_logged_in`, `probe_credential_presence`
- `src-tauri/src/steam_secrets.rs` - `KeyringSteamTokenSource`, `DevVaultSteamTokenSource`, `choose_steam_token_source`, `steam_token_source`
- `src-tauri/src/main.rs` - `mod steam_secrets;` (dead_code allowed until 90-14)
- `src-tauri/crates/gamelib-steamsvc/tests/{golden_token,token_source,golden_trigger,golden_probe}.rs`
- `.planning/todos/pending/2026-12-02-steam-token-failed-clear-and-write-are-silent.md`, `.planning/todos/pending/2026-12-02-steam-keyring-unlock-latch-has-no-reader.md`

## Decisions Made

See `key-decisions`. In short: write and clear stay total and silent as recorded; `ProbeOutcome` aliases `ports::Outcome`; the crate logs nothing and the shell source carries the log lines; the shell module is `allow(dead_code)` until the assembly plan.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `golden_token.rs` drives the recorded step inputs instead of one hand-written scenario per case id**
- **Found during:** Task 1
- **Issue:** the plan said the goldens carry no script, so the test mirrors the TS recorder's scenario per case. The goldens do carry each step's `input` (`op`, `afterMs`, `n`, `token`, `readAgain`), so a per-case scenario would retype what the recording already holds.
- **Fix:** one interpreter over the step inputs, plus a `GatedSource` that holds a read's answer after the call is recorded, so `readConcurrent` and `readInvalidateRelease` run against a read that is really in flight. Per-step it compares the result, the keyring call count and the case clock.
- **Files modified:** `tests/golden_token.rs`
- **Commit:** `00a91a37a`

**2. [Rule 1 - Plan inconsistency] "clear then read -> one read" in the Task 2 action contradicts `token--clear-then-read`**
- **Found during:** Task 2
- **Issue:** the golden records the read after a successful clear making NO keyring call (a confirmed delete caches the slot as empty). Taken literally the plan sentence asks for one read.
- **Fix:** the tests follow the golden: a successful clear then read makes no source read; a failed clear then read makes one. The plan's "seven call-count tests" became 17.
- **Files modified:** `tests/token_source.rs`
- **Commit:** `1de27b403`

**3. [Rule 2 - Missing] The shell source's keyring read logs an `issuing` line naming the trigger word**
- **Found during:** Task 3
- **Issue:** the TS slot store announced every real Keychain round trip with its `trigger=` label so an observed prompt count can be checked against the log (F-34.5-G6-26). The crate has no log port, so the line had to live in the shell source.
- **Fix:** `issuing_message` names channel, account and a trigger word; anything that is not one of the seven trigger words is `unspecified`, so free text never reaches a log. Unit-tested.
- **Files modified:** `src-tauri/src/steam_secrets.rs`
- **Commit:** `bdbebcb14`

**4. [Rule 3 - Mirror limit] The thrown-read probe case has no keyring calls and no Rust equivalent of a rejection**
- **Found during:** Task 3
- **Issue:** the oracle injected a store whose read REJECTS; `CachedToken::read` is total.
- **Fix:** that one case replays over `UnavailableTokenSource` (no keyring call), which lands on the recorded `unknown`; the doc comment in `golden_probe.rs` says so.

The plan's `files_modified` omitted `Cargo.toml`; none was needed (the shell already depends on `gamelib-steamsvc`, and `tauri::async_runtime` gives the blocking pool without a direct tokio dependency).

**Total deviations:** 4 (all inside the plan's scope). **Impact:** none on the goldens or the contracts.

## D-18 candidates (90-01 list for these families)

| Candidate | Disposition |
| --------- | ----------- |
| `token--failed-clear-leaves-invalidated` / `token--failed-write-leaves-invalidated`: a failed delete or write is silent to the caller | copied as recorded; todo filed (`severity: medium`) |
| `trigger--*`: `current_label()` follows the most recent note, not the unlocking one | copied as recorded; recorded inside the latch todo (minor) |
| the unlock latch has no production reader (RESEARCH Headline 9) | copied for parity; todo filed (`severity: minor`) |
| `token--rustinvoke-timeout-is-timeout`: the TS classifier matches `timeout` anywhere in a message | NOT carried. The classification happens in the source, and the shell's `keyring_*_account` helpers answer the exact category `timeout` only for the shell's own read bound. The scripted test source mirrors the TS classifier because that is what the golden records. No todo: the production Rust is the stricter of the two |

## Issues Encountered

- `cargo clippy --bin gamelib-shell -- -D warnings` reports 12 errors in files this plan did not touch (`login_window/devtools.rs`, `humble_open.rs`, `humble_helpers.rs`, `native_gamepad_shape.rs`, `store_embed/state.rs`, `shell_state.rs`: `type_complexity` and similar, from the newer toolchain's clippy). None are in `steam_secrets.rs`, so the clippy command in Task 1's `<verify>` exits non-zero for a pre-existing reason. `cargo fmt --check` at the workspace root likewise flags `src/ipc_contract.rs`. Both are out of scope (scope boundary) and were left alone; this plan's files are clean under `rustfmt --check` and `cargo clippy -p gamelib-steamsvc --all-targets -- -D warnings`.

## Known Stubs

None. `steam_secrets.rs` is unreferenced until 90-14 wires it, which is recorded in `main.rs`; it is not a stub.

## Threat Flags

None. The new surface is the shell's Keychain source over the existing slot, covered by T-90-17 to T-90-20: the account resolves only through `keyring_account` (tested, other slot names refused), `TokenOutcome` Debug redacts and errors are the fixed categories, the dev vault needs the exact `1` plus `tauri::is_dev()` (tested), and `boot-probe` is unreachable from any origin (tested, golden-replayed).

## Next Phase Readiness

90-08 can build `SessionPolicy` on `Arc<CachedToken>` and `AuthTriggerState::current_label`; 90-11 on `CachedToken::clear` and `AuthTriggerState::reset`; 90-13 on `consume_grant` as its first statement. 90-14 wires `steam_token_source()` into the services assembly and owes the live check that no extra Keychain prompt appears (coverage D5).

## Self-Check: PASSED

All created files exist and the three task commits (`00a91a37a`, `1de27b403`, `bdbebcb14`) are ancestors of HEAD. `cargo test -p gamelib-steamsvc` passes (golden token 27/27, trigger 40/40, probe 9/9, 17 call-count tests); `cargo test --bin gamelib-shell steam_secrets` passes 8 tests; `pnpm planning-gates` passes 12/12.
