---
phase: 90-steam-services-and-typescript-depot-path
verified: 2026-12-03T00:00:00Z
status: human_needed
score: 3/4 must-haves verified
covered_files:
  - .github/workflows/rust-test.yml
  - meta/__tests__/rustTestWorkflow.test.ts
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs
  - src-tauri/crates/gamelib-steamsvc/src/configure.rs
  - src-tauri/crates/gamelib-steamsvc/src/probe.rs
  - src-tauri/crates/gamelib-steamsvc/src/redeem.rs
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
  - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs
  - src-tauri/crates/gamelib-steamsvc/src/services.rs
  - src-tauri/crates/gamelib-steamsvc/src/session.rs
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs
  - src-tauri/crates/gamelib-steamsvc/src/token.rs
  - src-tauri/crates/gamelib-steamsvc/src/trigger.rs
  - src-tauri/src/native_router.rs
  - src-tauri/src/steam_secrets.rs
  - src-tauri/src/steamsvc_dispatch.rs
  - src/backend/__tests__/steamServicesPortComplete.test.ts
  - src/backend/__tests__/steamServicesShimSchedule.test.ts
  - src/backend/sidecar/steamAuthFlowRegistration.ts
  - src/backend/storeManagers/steam/session/authTriggerShim.ts
  - src/backend/storeManagers/steam/session/refreshShim.ts
  - src/backend/storeManagers/steam/session/sessionShim.ts
  - src/backend/storeManagers/steam/session/signInFrames.ts
  - src/backend/storeManagers/steam/session/steamsvcShims.ts
covered_digest: "v4:sha256:1fad1d2e39ad1b09dd6996ac08bc033eee8fbe46c1c421dba7ef95974a155bb6"
behavior_unverified: 1
overrides_applied: 0
human_verification:
  - test: "No new Keychain prompt on a signed build (SC2 clause)"
    expected: "A signed 90.x build over a signed Phase 88 build, signed in: boot, Refresh, sign-out and sign-in raise no Keychain approval prompt beyond what the TS sidecar raised (same service, same account steam-refresh-token)"
    why_human: "A macOS Keychain ACL prompt is only observable on a signed binary with a populated login keychain. By construction the shell reads the same item through the same keyring_*_account helpers, so no new prompt is expected, but nothing in this phase measured it. D-03 and the ROADMAP place the live proof at 90.2's gate."
  - test: "First live Refresh, sign-in (QR, credentials, SteamGuard), sign-out, redeem error paths and guided client install through the shims"
    expected: "Each behaves as the TypeScript did; the goldens are the oracle"
    why_human: "Live Steam CM, Steam Web API and OS installer behaviour. ROADMAP SC1 and SC4 say the live proof is in 90.2's gate and Phase 90 has no live gate (D-03), so this is carried, not a Phase 90 gap."
behavior_unverified_items:
  - truth: "SC2: the token stays in the keyring with no new Keychain prompt"
    test: "Run the signed-build prompt count described above"
    expected: "Zero additional prompts"
    why_human: "Code shows the same slot and service; presence and wiring cannot see an ACL prompt"
deferred:
  - truth: "Live sign-in, sign-out, redeem, guided install, first Refresh and no-new-Keychain-prompt measurement"
    addressed_in: "Phase 90.2"
    evidence: "ROADMAP Phase 90 SC1 '(live proof in 90.2's gate)'; SC4 'no signed build checkpoint or live gate (D-03)'; 90-CONTEXT D-03, D-12"
---

# Phase 90: Steam services and TypeScript depot path Verification Report

**Phase Goal:** The Steam CM session, sign-in, redeem and Refresh are served in-process by Rust, with no TypeScript session or sign-in services left.
**Verified:** 2026-12-03
**Status:** human_needed (goal achieved; the Keychain-prompt clause and the live checks are carried to 90.2's gate by D-03)
**Re-verification:** Yes, after c7c323087 closed the SC4 gap (initial run: gaps_found)
**Requirement:** STM-02 (part 1 of 3). Coverage reported only; not marked complete.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| SC1 | Sign-in (QR, credentials, SteamGuard), sign-out and redeem run on native Rust channels; Refresh runs in Rust behind the scheduled manager shim (P-02); all matching goldens recorded from the TS | VERIFIED | `native_router.rs:593-621,430,677` registers 12 steamsvc invoke channels plus the `logoutSteam` send; test `native_manifest_steamsvc_channels_are_registered_in_the_steamsvc_slice` asserts 12. The names appear in `steamAuthFlowRegistration.ts` only in comments. `library/index.ts:71-72` `refresh()` calls `refreshThroughRust` (`session/refreshShim.ts`), which makes one `steamsvc_refresh` call. Golden fixtures present: client_setup 23, probe 9, redeem 23, refresh 42, session 28, signin_credentials 26, signin_qr 21, signout 6, token 27, trigger 40 (245 cases). `cargo test -p gamelib-steamsvc` run here: 15 suites, 108 tests, 0 failed. Live proof is 90.2's (deferred). |
| SC2a | The CM session, anonymous client, token store and configure gate are in-process Rust state | VERIFIED | `gamelib-steamsvc/src/{session,token,configure,cm,services}.rs` (5,808 lines in the crate); `steamsvc_dispatch.rs install_steamsvc` is called at boot (`main.rs:1981`); `steamServicesPortComplete.test.ts` passes and fails if the retired `RUST_STEAMCM_*` session/token channels (21, P-11) are registered again. |
| SC2b | The token stays in the keyring with no new Keychain prompt | PRESENT_BEHAVIOR_UNVERIFIED | Same slot `steam-refresh-token`, same `KEYRING_SERVICE`, account resolved through `keyring_account`'s allowlist, calls through the existing `keyring_*_account` helpers (`steam_secrets.rs`). Dev vault arm gated on env `=1` AND `tauri::is_dev()`. No token in logs or errors (review confirms). The prompt count was not measured; moved to 90.2's gate by D-03. Human item 1. |
| SC3 | `user*`, `authTrigger`, `tokenStore`, `rustSession`, `logonVerdict`, `anonymousClient`, `clientSetup` and `cm/` TS and their sidecar registrations are deleted by name; surviving callers reach Rust through the scheduled `steam/session/` shims | VERIFIED | `git ls-files` shows none of the 11 names or any `steam/cm/` file; git history shows each deleted. `grep` finds no import of any of them. `steamServicesPortComplete.test.ts` (DELETED list of 24 paths, FORBIDDEN symbols, KEPT) passes; `steamLibPortComplete` passes; `steamServicesShimSchedule.test.ts` and the 7 `steam/session/__tests__` suites pass (121 tests). The `SidecarKeyringTokenStore` Steam member and the dev vault's Steam `tokenStore` were removed (90-19); `keyringTokenStore.ts` now holds only the slot store used by Humble and SteamGrid/ITAD keys. `games.ts`, `depot/`, `depotRust/`, `bridgeRouteVerdict.ts`, `launchDispatch.ts` remain: 90.1/90.2 scope, not a gap. |
| SC4 | Phase 90 closes on goldens and three-OS CI; no signed build or live gate | VERIFIED | Goldens and the 90-20 gate map are in place; no `90-HUMAN-UAT.md`. The one Phase-90-caused jest failure (`rustTestWorkflow` anti-vacuity anchor, drift from 90-02) was fixed in `c7c323087`; re-run here: 35/35 pass. Remaining red items are classified below as pre-existing, environmental or load-sensitive. Linux-gnu clippy is CI-only and was not run locally. |

**Score:** 3/4 truths verified (SC1, SC3, SC4); SC2 is present and wired, with its no-new-Keychain-prompt clause behavior-unverified (carried to 90.2).

### Gaps

None open. The initial run found one: `meta/__tests__/rustTestWorkflow.test.ts` "rejects a workflow whose step is conditional" was red because 90-02 (`85a122496`) renamed the `rust-test.yml` multi-crate step and the test's literal anchor no longer matched (same drift as 89-07, `6cd6b53c5`); it had been misfiled as pre-existing. Fixed by `c7c323087` (35/35 pass, re-verified here), which also corrects `deferred-items.md`.

### Required Artifacts / Key Links

| Link | Status | Details |
|------|--------|---------|
| Renderer invoke -> `native_router` -> `steamsvc_dispatch` -> `gamelib-steamsvc` services | WIRED | 12 channels registered, install at boot (`main.rs:1981`, boot jobs at 1988) |
| `SteamLibraryManager.refresh()` -> `refreshThroughRust` -> `steamsvc_refresh` | WIRED | `library/index.ts:13,72`; shim scheduled for deletion in 98 |
| `steamFlowRegistration` dispatch -> `authTrigger.noteRefreshTrigger` (shim) | WIRED | `steamFlowRegistration.ts:171`, awaited before the fan-out (P-02) |
| Keyring slot `steam-refresh-token` -> `KeyringSteamTokenSource` -> `CachedToken` | WIRED | `steam_secrets.rs`; same slot as the TS store used |
| Sign-in frame (`steamSignInChanged`) shell -> sidecar listener | WIRED | `signInFrames.ts` shim, tests pass; `ipcSchemaCoverage` resolved by 90-15 |

### Data-Flow (Level 4)

Refresh builds inputs in Rust (`refresh_inputs.rs`) from roots and in-flight installs passed by the shim; reconcile and library apply go through the 89 owner's field-group API (D-17). No static or hollow data sources found in the production path.

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| SC3 deletion gate | `npx jest steamServicesPortComplete steamLibPortComplete` | 120 passed | PASS |
| Shim schedule and shims | `npx jest steamServicesShimSchedule steam/session` | 121 passed (8 suites) | PASS |
| Crate goldens and ports | `cargo test -p gamelib-steamsvc` | 15 suites, 108 passed, 0 failed | PASS |
| CI workflow anti-vacuity | `npx jest meta/__tests__/rustTestWorkflow.test.ts` | 35 passed after c7c323087 | PASS |
| valveClient symlink | `npx jest ... valveClient` | 1 failed, file untouched since Phase 75 | pre-existing, confirmed |

### Classification of the failures 90-20 reports

| Failure | 90-20 class | Verifier ruling |
|---------|-------------|-----------------|
| rustTestWorkflow "step is conditional" | pre-existing | **Wrong: caused by 90-02.** Fixed in c7c323087, 35/35. |
| valveClient "rejects a symlink entry" | pre-existing | Credible. File and `valveClient.ts` last changed in Phase 75; reproduced red here; not in any Phase 90 file. |
| iconGeometry.oracle (darwin sips) | pre-existing | Credible (environmental, unrelated to Steam services); not re-run. |
| humbleFixtureRedaction, realCapture.oracle, gamelib-humble `golden_app_id_resolver` | pre-existing | Credible: they read the untracked `gamelib-humble/tests/fixtures/recorded/real/` capture (visible untracked in git status), Phase 94's lane. |
| updaterSigningKey (2 tests), gamelib-depot fetch timing (2 cases) | load-sensitive | Credible per the reported pass-alone reruns (8/8 and 21/21); not re-run here. |
| linux-gnu clippy | environmental | Credible (cross-toolchain missing on this Mac); CI leg owns it. |
| `cargo clippy --bin gamelib-shell` 12 errors, `ipc_contract.rs` fmt | pre-existing, not in verify | Not re-run; logged in deferred-items.md since 90-14. |

### Requirements Coverage

| Requirement | Source Plans | Description | Status | Evidence |
|-------------|--------------|-------------|--------|----------|
| STM-02 | 90-01..90-20 (all 20 declare `requirements: [STM-02]`) | Install, uninstall, update, launch, sign-in, redeem and Mac Steam adoption with no TS Steam services | PART 1 OF 3 COVERED | Phase 90's slice (sign-in, sign-out, redeem, session, token, anonymous client, configure gate, Refresh, client setup) is delivered. Install, uninstall, update (90.1) and launch and Mac Steam adoption (90.2) remain; `games.ts`, `depot/`, `depotRust/`, `bridgeRouteVerdict.ts`, `launchDispatch.ts` still exist by plan. REQUIREMENTS-v0.11.md leaves STM-02 `[ ]` and maps it to Phase 90; correct to leave it pending. No orphaned IDs: STM-02 is the only ID mapped to Phase 90. |

### Anti-Patterns

No `TBD`/`FIXME`/`XXX` in any of the 220 `.ts`/`.tsx`/`.rs` files changed since the phase's first plan head. The stale test anchor found initially is fixed.

### Code review weighting (90-REVIEW.md, all `open`)

**CR-01 (sign-in succeeds when the refresh token write failed): not goal-blocking; an inherited-behaviour finding, already filed.** Evidence:
- The pre-phase TS did the same. `SidecarKeyringSlotStore.setToken` (git `fda6d16c8^:src/backend/sidecar/keyringTokenStore.ts:480-501`) catches the write failure, logs a warning and returns void, and the sign-in carried on. `CachedToken::write` is a deliberate copy, pinned by the `token--failed-write-leaves-invalidated` golden.
- CONTEXT D-18 says quirks are copied for parity, each filed as a todo, and "a golden diff never mixes a port with a fix". Fixing it in Phase 90 would break its own goldens' premise.
- The todos exist: `.planning/todos/pending/2026-12-02-steam-sign-in-token-write-failure-still-signs-in.md` (severity medium, platform any, ready code) and `2026-12-02-steam-token-failed-clear-and-write-are-silent.md`.
- The phase goal is "served in-process by Rust, no TS session or sign-in services left"; CR-01 does not bear on that.
- Caveat for the human: it is a real user-facing defect on macOS (a denied or timed-out Keychain write signs the user in with nothing stored). It should be fixed soon after 90, ideally before 90.2's live gate so the operator does not hit it during sign-in checks. Action needed on the ledger: mark CR-01 `deferred` in `90-REVIEW-DISPOSITION.md` pointing at that todo (the file still says `open`).

**WR-01, WR-05, WR-06 (race and fence findings)**: WR-01 is inherited from the TS (review says so). WR-05 and WR-06 are Rust-side concurrency edge cases in the token cache and sign-out; none defeats a Phase 90 success criterion, and the goldens pin the current ordering. File as todos.
**WR-02 (guided installer launched elevated from an unverified path; concurrent starts share one `.part`)**: not goal-blocking, but the most security-relevant warning. It deserves a todo with elevated severity, because `Start-Process -Verb RunAs` runs on an unverified file under the user profile. It was a TS behaviour too ("a payload already on disk is launched as it is", golden `guided-*-already-downloaded`). I have not confirmed whether the TS did the same on every platform; check before filing.
**WR-03 (TS dev vault shares a file with the Rust vault, non-atomic)**, **WR-04 (UTF-16 vs byte length bound)**: dev-only and edge-case respectively; follow-up todos. WR-04 is worth fixing before 90.2 because a long non-Latin game title surfaces as a misleading `client-not-ready`.
All 14 findings remain `open` in the ledger; none blocks the goal. The 7 info items (unused `reqwest`/`gamelib-proc` deps, unreachable `from_untrusted`, and the rest) are cleanup.

### Human Verification Required

1. **No new Keychain prompt** (SC2 clause): signed build, observe prompt count across boot, Refresh, sign-in, sign-out. Carried to 90.2's gate (D-03).
2. **First live Refresh, sign-in, sign-out, redeem error paths, guided install through the shims**: carried to 90.2's gate (D-03, ROADMAP SC1 and SC4). These are listed as deferred, not as Phase 90 gaps.

### Gaps Summary

The goal is achieved in code: the Steam session, sign-in, sign-out, redeem, Refresh, token cache, anonymous client, configure gate and client setup run in `gamelib-steamsvc` behind 12 native channels, the named TS is gone with no importers, surviving callers go through a scheduled shim layer, and 245 goldens plus 108 crate tests pass. No failed truth remains. The status is `human_needed` only for the Keychain-prompt clause of SC2 and the live checks, both scheduled to 90.2's gate (D-03).

---

_Verified: 2026-12-03 (re-verified after c7c323087)_
_Verifier: Claude (gsd-verifier)_
