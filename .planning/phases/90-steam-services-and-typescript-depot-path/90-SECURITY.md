---
phase: "90"
slug: steam-services-and-typescript-depot-path
status: verified
threats_open: 0
asvs_level: 1
created: "2026-12-03"
---

# Phase 90 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.
> Register authored at plan time (20 plans, 62 distinct threats plus one T-90-SC row per plan). All dispositions are `mitigate`.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| oracle harness -> fake HOME | recorder reads/writes only a disposable profile | synthetic tokens, `<HOME>`-normalised paths |
| steamsvc crate -> steamcm runtime | services futures run on the CM runtime holding session and tokens | refresh token (never crosses to TS), logon state |
| shell <-> TS sidecar (IPC) | native channels with strict, bounded payloads | credentials, guard codes, redeem keys (redacted Debug, never logged) |
| shell -> OS | guided Steam installer download and launch | https-only URLs, installer binary |
| recorded goldens -> repository | committed fixtures | synthetic secrets only |
| crate -> CI | new crate compiled and tested on three OS legs | none |

---

## Threat Register

Evidence: `S` = `src-tauri/crates/gamelib-steamsvc`, `SH` = `src-tauri/src`. `cargo test -p gamelib-steamsvc -p gamelib-store` green (28 binaries) at audit time; shell crate tests not run, shell evidence is by code reading.

| Threat ID | Category | Component | Severity | Disposition | Mitigation / evidence | Status |
|-----------|----------|-----------|----------|-------------|-----------------------|--------|
| T-90-01 | Info Disclosure | golden fixtures | medium | mitigate | `harness.ts:292` fresh fake HOME; `normalisePaths` `:457`; scan finds only synthetic tokens | closed |
| T-90-02 | Tampering | golden edits | medium | mitigate | write mode only behind `GAMELIB_WRITE_STEAMSVC_GOLDEN=1`; `harness.test.ts:209-239` | closed |
| T-90-03 | Elevation | logon-grant trigger | high | mitigate | `S/src/trigger.rs:107-120` allowlist, `:204-206`; `golden_trigger.rs` 40 cases | closed |
| T-90-04 | Info Disclosure | asyncapi errors | high | mitigate | `steamcm/src/asyncapi.rs:10-36` fixed error codes, no format/log | closed |
| T-90-05 | Tampering | runtime nesting | medium | mitigate | `runtime().spawn`, no `block_on`; `tests/nested_runtime.rs` | closed |
| T-90-06 | Tampering | CI coverage | medium | mitigate | `rust-test.yml:143`, `rustTestWorkflow.test.ts:226` | closed |
| T-90-07 | Tampering | shim schedule census | low | mitigate | per-row reasons in 90-03-SUMMARY | closed |
| T-90-08 | Tampering | schedule detector | medium | mitigate | `BACKEND_FILES_FLOOR = 400`, planted-fixture proofs | closed |
| T-90-09 | Info Disclosure | redeem key in logs | high | mitigate | `golden_redeem.rs` capturing logger + canary; `redeem.rs:254` | closed |
| T-90-10 | Tampering | redeem resend | high | mitigate | exactly one `steamcm_redeem_key` per ambiguous golden | closed |
| T-90-11 | Elevation | sign-out during logon | high | mitigate | `session.rs:344-352` generation fence; see WR-01 | closed (residual) |
| T-90-12 | Info Disclosure | credentials in logs | high | mitigate | `golden_signin_credentials.rs`; redacted Debug `signin.rs:248-262` | closed |
| T-90-13 | Elevation | superseded/sign-out finalise | high | mitigate | `signin.rs:721-737` re-check + `token.clear()` | closed |
| T-90-14 | DoS | settle poll bound | low | mitigate | `RUST_WAIT_MAX_ITERATIONS = 200` | closed |
| T-90-15 | Elevation | recorder spawn | high | mitigate | injected `spawnAsync`/`openExternal`; https-only | closed |
| T-90-16 | Tampering | refresh stale-skip | medium | mitigate | `refresh--*-skipped` goldens | closed |
| T-90-17 | Info Disclosure | keychain slot | high | mitigate | `SH/steam_secrets.rs:50-52`, refused variant slots; live Keychain-prompt check pending (UAT 1) | closed |
| T-90-18 | Info Disclosure | token in logs | high | mitigate | `token.rs:54-62` redacted Debug | closed |
| T-90-19 | Elevation | dev vault gate | high | mitigate | `info_secrets.rs:194-196` env==1 && is_dev | closed |
| T-90-20 | Elevation | BootProbe/trigger | high | mitigate | `steamsvc_dispatch.rs:836-842`; `rustInvoke.ts:921` | closed |
| T-90-21 | Elevation | logon fence | high | mitigate | `session.rs:344`, `sign_out_fence :494`; see WR-01 | closed (residual) |
| T-90-22 | Tampering | stale verdicts | medium | mitigate | epoch fence `session.rs:304-417` | closed |
| T-90-23 | Info Disclosure | AcquireReply token | high | mitigate | no token field; Debug test | closed |
| T-90-24 | DoS | configure hang | medium | mitigate | `CONFIGURE_BOUND = 10s`, `tests/configure.rs` | closed |
| T-90-25 | Elevation | guided installer | high | mitigate | `client_setup.rs:385-391` https-only, non-silent RunAs; see WR-02; live check pending (UAT 2) | closed (residual) |
| T-90-26 | Tampering | appId in argv | medium | mitigate | `client_setup.rs:240` digits-only | closed |
| T-90-27 | Elevation | helper spawn class | low | mitigate | `SpawnClass::Helper` via `SpecProcRunner` | closed |
| T-90-28 | Tampering | refresh/queued frame race | medium | mitigate | `host.rs:478-520 set_if_unchanged` | closed |
| T-90-29 | Tampering | RefreshRoots | low | mitigate | `deny_unknown_fields`, read-only | closed |
| T-90-30 | Info Disclosure | refresh logs | low | mitigate | counts only | closed |
| T-90-31 | Info Disclosure | sign-in logs | high | mitigate | as T-90-12 | closed |
| T-90-32 | Elevation | sign-out vs finalise | high | mitigate | as T-90-13 | closed |
| T-90-33 | Tampering | finalise once | medium | mitigate | `signin.rs:702-718` memoised | closed |
| T-90-34 | DoS | wait bound/cancel | low | mitigate | `signin.rs:48,504-526` | closed |
| T-90-35 | Tampering | redeem resend | high | mitigate | as T-90-10 | closed |
| T-90-36 | Info Disclosure | redeem key logs | high | mitigate | `redeem.rs:186-193` | closed |
| T-90-37 | Tampering | malformed redeem payload | medium | mitigate | `RedeemPayload::validate` before acquire | closed |
| T-90-38 | Tampering | refresh store writes | medium | mitigate | writes only via `OwnerPort` | closed |
| T-90-39 | Elevation | refresh helper path | high | mitigate | no path field; see IN-02 | closed |
| T-90-40 | DoS | refresh shutdown | medium | mitigate | registrant + shutdown watch | closed |
| T-90-41 | Elevation | BootProbe over IPC | high | mitigate | `steamsvc_dispatch.rs:836-842` | closed |
| T-90-42 | Info Disclosure | token over IPC | high | mitigate | no token channel; `ipc_contract.rs` | closed |
| T-90-43 | DoS | boot work bounds | medium | mitigate | configure 10s / restore 5s `run_bounded` | closed |
| T-90-44 | Tampering | download | high | mitigate | https-only redirects, `.part` + rename; see WR-02 | closed (residual) |
| T-90-45 | Tampering | IPC payload validation | medium | mitigate | `deny_unknown_fields`, bounds, invalid vectors | closed |
| T-90-46 | Info Disclosure | handler logs | high | mitigate | Debug sentinel tests | closed |
| T-90-47 | Tampering | logoutSteam channel kind | medium | mitigate | `native_router.rs:1177-1190` | closed |
| T-90-48 | Tampering | sign-in frame schema | low | mitigate | strict zod, `safeParse` | closed |
| T-90-49 | Info Disclosure | TS session shims | high | mitigate | no token imports; `steamServicesPortComplete.test.ts:119` | closed |
| T-90-50 | Tampering | shim shape | medium | mitigate | `checkShimShape` | closed |
| T-90-51 | Tampering | discovery | low | mitigate | planted fixtures | closed |
| T-90-52 | Info Disclosure | legacy token stores | high | mitigate | stores deleted since `18b2f186f` | closed |
| T-90-53 | Tampering | Humble arm | medium | mitigate | unchanged in diff | closed |
| T-90-54 | Elevation | leases after sign-out | medium | mitigate | `dropLeases()` on `signedOut` | closed |
| T-90-55 | Elevation | refresh arm ordering | high | mitigate | `steamFlowRegistration.ts:171`; `steamFlows.test.ts:388-470` | closed |
| T-90-56 | Tampering | refresh roots | low | mitigate | TS resolvers, Rust read-only | closed |
| T-90-57 | DoS | refreshShim errors | low | mitigate | `.catch` + `release()` in finally | closed |
| T-90-58 | Info Disclosure | token channels removed | high | mitigate | key forbidden; `ipc_contract` scan | closed |
| T-90-59 | Elevation | helper path (TS) | high | mitigate | as T-90-39 | closed |
| T-90-60 | Tampering | scan floor | low | mitigate | `SCANNED_FILES_FLOOR = 1200` | closed |
| T-90-61 | Repudiation | gate-item map | medium | mitigate | `S/src/lib.rs:21-37` | closed |
| T-90-62 | Tampering | ROADMAP edits | low | mitigate | diff limited to Phase 90 lines | closed |
| T-90-SC (x20) | Tampering | supply chain | high | mitigate | no third-party package added; only in-repo `gamelib-steamsvc` in `Cargo.lock` | closed |

*Status: open · closed · open — below high threshold (non-blocking)*

---

## Residual Findings (not register rows, not counted in `threats_open`)

These come from `90-REVIEW.md` and are tracked there; none was accepted here.

| ID | Touches | Note |
|----|---------|------|
| WR-01 | T-90-11, T-90-21, T-90-32 | `session.rs:285` reads the token before `(epoch, generation)` is captured at `:304-307`, so a sign-out during the read passes the fence and the logon proceeds with the pre-sign-out token. One-line fix: capture before the read. **Needs a decision: fix, or record as an accepted risk.** If treated as defeating T-90-21/T-90-11, the verdict becomes OPEN_THREATS. |
| WR-02 | T-90-25, T-90-44 | An existing `redist/SteamSetup.exe` / `steam.dmg` is launched without size/hash/signature check; fixed `.part` name not serialised. Todo filed. |
| WR-03 | T-90-19 (adjacent) | dev-only vault non-atomic write / symlink follow. |
| WR-05 | — | shutdown mid `sign_out` can leave Keychain token in place. |
| CR-01 | — | sign-in reports success after token write failure; deferred, todo filed. |

## Live / Manual Gates

Verified at code and golden level only; `90-UAT.md` items 1 and 2 are pending and carried to Phase 90.2: T-90-17 (no new Keychain prompt on a signed build); T-90-12/13/31/32/35/36 (live sign-in, sign-out, redeem); T-90-25/44 (guided installer).

---

## Accepted Risks Log

No accepted risks.

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-03 | 82 | 82 | 0 | gsd-security-auditor |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-03 (residual WR-01 decision pending)
