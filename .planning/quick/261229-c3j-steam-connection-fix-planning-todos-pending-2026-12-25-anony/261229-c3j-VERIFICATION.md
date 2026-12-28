---
phase: quick-261229-c3j
verified: 2026-12-28T21:06:53Z
status: human_needed
score: 10/10 must-haves verified
covered_files:
  - .planning/quick/261229-c3j-steam-connection-fix-planning-todos-pending-2026-12-25-anony/261229-c3j-PLAN.md
  - .planning/quick/261229-c3j-steam-connection-fix-planning-todos-pending-2026-12-25-anony/261229-c3j-SUMMARY.md
  - src-tauri/crates/gamelib-steamcm/Cargo.toml
  - src-tauri/crates/gamelib-steamcm/src/anon.rs
  - src-tauri/crates/gamelib-steamcm/src/connect.rs
  - src-tauri/crates/gamelib-steamcm/src/lib.rs
  - src-tauri/crates/gamelib-steamcm/src/vent.rs
  - src-tauri/crates/gamelib-steamcm/src/vent_connect_tests.rs
covered_digest: "v4:sha256:0df0e8f262325a8d289ffdf36ab35cbb3547e98cdf1fab58ddf3d972ac544a46"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "Windows, Steam games installed: one normal start"
    expected: "gamelib.log has `CM logon mode=anonymous reason=product-info`, then `Steam: update check ... pics=ok`; no `CM connect step=... failed` line"
    why_human: "Needs the real Steam servers and the Windows certificate checker"
  - test: "macOS: one normal start, then sign in to Steam and press Refresh"
    expected: "Update check succeeds, the library loads, one `CM logon mode=authenticated` line for the Refresh"
    why_human: "Live Steam session; the real dial's success path is not exercised by the offline tests"
  - test: "Linux: one normal start"
    expected: "Same start check"
    why_human: "Live Steam servers"
  - test: "Any OS, slow link"
    expected: "No `causes=timeout` on a slow but working network"
    why_human: "The 5 s and 12 s bounds are shorter than the old single try"
  - test: "Optional, any OS: network off, start, wait 15 s, network on"
    expected: "Window stays usable; a `CM logon` line from that time is followed within 12 s by `CM connect step=server-list failed`"
    why_human: "Needs the running app"
---

# Quick 261229-c3j: Steam connect retry, Verification Report

**Goal:** A Steam connect survives one bad server, bounded, without weakening certificate checks; regression tests.
**Status:** human_needed (only live checks are open)
**Re-verification:** No, initial verification

## Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Bad certificate on the server list: asks again, up to 3 tries, then logs on | VERIFIED | `vent.rs:241`, `vent.rs:177-187`; `an_anonymous_connect_gets_past_a_bad_list_answer_and_an_expired_server` passes |
| 2 | Refusing, stalling or bad-certificate server: next server, different host first, up to 3 | VERIFIED | `vent.rs:242-247`; `connect.rs:105-120`; steam-vent `raw.rs` calls `pick_ws()` once per connect, so each try steps on; signed-in and anonymous tests pass |
| 3 | Both steps within 12 s, under unchanged 15 / 35 / 30 s | VERIFIED | `connect.rs:22-28`, `vent.rs:55-62` compile-time assertions; shared deadline `vent.rs:239`; caller constants unchanged |
| 4 | A sent logon is never sent again by the connect | VERIFIED | `vent.rs:251-257`, `vent.rs:277-282` outside `first_ok`; refused (5, 84, 48) and unanswered tests count 1 logon |
| 5 | Expired certificate refused on list request and socket, nothing sent | VERIFIED | `the_list_request_refuses_an_expired_certificate`, `the_real_dial_refuses_an_expired_certificate` pass, no finished handshake |
| 6 | One log line per failing step, fixed words only | VERIFIED | `connect.rs:75-97`; log assertions pass; `shellLogCategoryOnly` passes |
| A1 | Cause stated as most likely, not proven | VERIFIED | SUMMARY "Cause", commit `ad16882320`; no "proves" in the source |
| A2 | Cancel flag checked, or limit stated | VERIFIED | Limit stated in SUMMARY "Limits"; the late connection is closed at `session.rs:1228-1237` |
| A3 | Guard covers `add_root_certificate`, `tls_certs_merge` | VERIFIED | Grep run here: no hits |
| A4 | Slow-link trade-off noted under D-01 and live checks | VERIFIED | SUMMARY "Limits" and "Live checks still open" |

**Score:** 10/10

## Targeted checks

| Concern | Result |
|---------|--------|
| Certificate check weakened | None. Both checkers as before; no loosening setting in the crate |
| `resolve_to_addrs` host name | `vent.rs:208` overrides addresses for `api.steampowered.com` only; the URL inside steam-vent is that host, so SNI and name check are unchanged |
| Logon sent twice | Not by the connect |
| Total above a caller's timeout | No; 12 s for network steps |
| Log line with address, account, raw error | None added |
| Test-only code shipped | None; `vent.rs:612-614` and `connect.rs` tests are `cfg(test)`; `futures-util` sink is a dev-dependency |
| List with no web-socket servers | steam-vent returns `NoWsServers`; logged `bad-list`, retried, ends as `CmError::Discovery` |
| `open` steps to a different server | Yes, one shared `ServerList` (`vent.rs:245-247`) |

## Required Artifacts and Key Links

| Item | Status |
|------|--------|
| `connect.rs` (loop, order, words, `CONNECT_BUDGET`, no `steam_vent` import) | VERIFIED, wired |
| `vent.rs` (`connect_unauth`, logon outside the loop) | VERIFIED, wired |
| `vent_connect_tests.rs` (expired TLS server, in-memory Steam) | VERIFIED, 6 tests run |
| `connect_unauth` calls `first_ok` twice with one deadline | WIRED (`vent.rs:238-248`) |
| `first_ok` to `error::diag` | WIRED |
| `anon.rs` reports an inner `Timeout` as connect-timeout | WIRED (`anon.rs:244`), test passes |

## Behavioral Checks (run here)

| Command | Result |
|---------|--------|
| `cargo test --locked -p gamelib-steamcm` | 333 passed, 0 failed, 4 ignored |
| filtered run of the 16 new tests | 16 passed |
| clippy, host and `x86_64-pc-windows-gnu`, `-D warnings` | clean |
| `cargo fmt -- --check` | clean |
| Meta `shellLogCategoryOnly`, `rustSourceRules` | 147 passed |
| steam-vent pin, `Cargo.lock` | unchanged |

The SUMMARY's red-first and temporary-mutation claims were not reproduced (no source changes allowed). No debt markers checked beyond clippy's `todo` deny. No `REQUIREMENTS.md` IDs apply.

## Notes (not gaps)

- `vent.rs:181-185`: the retry's real DNS lookup branch has no test (it needs the network); `starting_at` and `list_client` are tested separately. Behind a system proxy the address override has no effect.
- `vent.rs:232`: the `bad-list` arm has no test. An HTTP error or non-JSON answer is logged `network`.
- The certificate library's own error line can now appear up to 3 times per connect.
- The todo is still in `pending/`; closing it is the orchestrator's step.

## Gaps Summary

None.

---

_Verifier: Claude (gsd-verifier)_
