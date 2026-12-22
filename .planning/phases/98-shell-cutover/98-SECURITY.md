---
phase: "98"
slug: "shell-cutover"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-12-23"
---

# Phase 98 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.
> Scope: phase 98 (shell cutover: app shell, dialogs, store embed, files, connectivity and game channels moved from the sidecar into the Rust shell: `gamelib-app`, `app_shell_native.rs`, `files_native.rs`, `connectivity_native.rs`, `game_native.rs`, `store_embed_native.rs`). Register authored at plan time in the `<threat_model>` blocks of 98-01..98-13 (40 numbered `T-98-NN` ids plus the `T-98-SC` row on all 13 plans); verified at ASVS L1 by `/gsd-secure-phase 98` on 2026-12-23. Block threshold: `block_on: high`.
> Evidence is code reading and git history; no tests were run. Paths are under `src-tauri/` (`src/` is `src-tauri/src/`) unless stated. Superseded rows were checked at close commit `ff4b346af8` plus the Rust successor at HEAD.

---

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer -> native channel | every channel is a closed enum or allow-listed op with strict, bounded args |
| renderer -> external URL / folder open | only validated schemes and contained local paths open |
| store embed -> web content | navigation policy gates every navigation inside the embed |
| renderer -> game and install ops | runner words, paths and app names are validated at the shell before crates act |
| network -> connectivity probe | four fixed public URLs, HEAD only, redirects off |
| logs | refusals and errors name path and code, not values |

---

## Threat Register

All 41 unique ids CLOSED. Severity is as authored in the plans.

| Threat ID | Category | Severity | Disposition | Evidence | Status |
|-----------|----------|----------|-------------|----------|--------|
| T-98-01 | Elevation | medium | mitigate | `native_router.rs:418` closed AppOp enum; `relay_commands.rs:26,58` allow-list gate; no capabilities or tauri.conf.json change | closed |
| T-98-02 | Tampering | low | mitigate | `app_shell_native.rs:97,866-927` fixed probe name, CrossOver bin dir only, no args | closed |
| T-98-03 | Info disclosure | low | mitigate | `app_shell_native.rs:~186,890-905` fixed lines, error-code word only | closed |
| T-98-04 | Repudiation | medium | mitigate | `phase98RowCensus.test.ts` anti-vacuity at close | closed (superseded) |
| T-98-05 | Tampering | low | mitigate | todo carries severity/platform/ready in order; `pnpm planning-gates` not re-run | closed |
| T-98-06 | DoS | medium | mitigate | steamlaunchStop, driveBridgeVerify, kill() rows `deletedBy: 98.3`; sidecar deleted by 98.5 | closed (superseded) |
| T-98-07 | Repudiation | low | mitigate | `steamLibShimSchedule.test.ts:514-531` allowedDeletedBy derived from ROADMAP | closed (superseded) |
| T-98-08 | Tampering | low | mitigate | `connectivity_native.rs:601-612` online/offline/check-online only | closed |
| T-98-09 | Info disclosure | low | mitigate | goldens use fixed hosts and fake home; no username or tokens | closed |
| T-98-10 | Elevation | high | mitigate | `native_router.rs:1063-1068`; `native_handlers.rs:64-77`; `relay_commands.rs:119`; file:// refused `:3079-3090` | closed |
| T-98-11 | Info disclosure | low | mitigate | `app_shell_native.rs:375,401` no title or body logged | closed |
| T-98-12 | DoS | low | mitigate | `app_shell_native.rs:467-480` lock only when none held | closed |
| T-98-13 | Tampering | medium | mitigate | `app_lifecycle.rs:6-41,105`; `app_shell_native.rs:609` RelaunchLatch | closed |
| T-98-14 | Tampering | low | mitigate | `app_shell_native.rs:1070-1103` key allowlist, bounds, no value in refusals | closed |
| T-98-15 | Spoofing | low | mitigate | `app_shell_native.rs:1180-1220` engine:/head: prefix routing, id not logged | closed |
| T-98-16 | DoS | low | mitigate | `in_app_dialog.rs:133-148` raise only if hidden; all emitters via `show` | closed |
| T-98-17 | Elevation | high | mitigate | `store_embed/` unchanged; `open.rs:146-154`, `policy.rs:49` navigation policy; `controls.rs:159` | closed |
| T-98-18 | Info disclosure | low | mitigate | `controls.rs:162,308`; `store_embed_native.rs:12-18,136` fixed prefix | closed |
| T-98-19 | Tampering | low | mitigate | `store_embed_native.rs:63-80,246` four numbers, no extra keys | closed |
| T-98-20 | Elevation | high | mitigate | `files.rs:285-322` classify_folder_target refuses URL/UNC/relative/..; `files_native.rs:119-132` | closed |
| T-98-21 | Tampering | medium | mitigate | `files.rs:87-115` contained_path; traversal goldens | closed |
| T-98-22 | Info disclosure | low | mitigate | `files_native.rs:~91,127` `refused ({kind})` only | closed |
| T-98-23 | DoS | low | mitigate | `files_native.rs:177,198-215` helper runner, 30 s timeout, zero figures on failure | closed |
| T-98-24 | Tampering | low | mitigate | `connectivity_native.rs:601-622`; manifest invalid vectors | closed |
| T-98-25 | DoS | medium | mitigate | `connectivity_native.rs:38,131,430` 10 s probe; `connectivity.rs:156,193-206,311-368` one round, registrant, token | closed |
| T-98-26 | Info disclosure | low | accept | see Accepted Risks Log | closed (accepted) |
| T-98-27 | Spoofing | low | mitigate | TS epoch/seq mirror at close; Rust owner is sole state holder | closed (superseded) |
| T-98-28 | Tampering | low | mitigate | `game_native.rs:120-128`; `game.rs:18` closed RUNNERS list | closed |
| T-98-29 | Tampering | medium | mitigate | `game_native.rs:940-972`; `overrides.rs:93`; `info_dispatch.rs:285` | closed |
| T-98-30 | DoS | low | mitigate | `game.rs:255-264`; `game_native.rs:774-796` registrant and token | closed |
| T-98-31 | Info disclosure | low | mitigate | `game_native.rs:628,1010-1020` path+code only (note 1) | closed |
| T-98-32 | Tampering | medium | mitigate | `game_native.rs:241-263`; `game.rs:415` closed words, bounded strings | closed |
| T-98-33 | DoS | low | mitigate | `game_native.rs:~633-650`; `game.rs:466-500` failure shapes to null | closed |
| T-98-34 | Info disclosure | low | mitigate | same as T-31; logs under runner prefix (note 1) | closed |
| T-98-35 | Tampering | medium | mitigate | `game_native.rs:445-475`; `gamelib-legendary/src/lib.rs:535-539` (note 2) | closed |
| T-98-36 | Info disclosure | low | mitigate | `game.rs:~782` finished line names runner only | closed |
| T-98-37 | Tampering | low | mitigate | `game_native.rs:1064-1078` closed runner, boolean status | closed |
| T-98-38 | Elevation | medium | mitigate | no `info_umu_get`/`info_recent_add` arm at close; sidecar gone at HEAD | closed (superseded) |
| T-98-39 | DoS | medium | mitigate | orphan census at close; sidecar gone at HEAD | closed (superseded) |
| T-98-40 | Repudiation | low | mitigate | `sidecar_served_ledger.rs` at close; `sidecar_absent_proof.rs:574,596` successor | closed (superseded) |
| T-98-SC | Tampering | low | accept | see Accepted Risks Log | closed (accepted) |

*Status: open · closed. Severity: critical > high > medium > low.*

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-98-01 | T-98-26 | The connectivity probe's information exposure is accepted: four fixed public URLs, HEAD with only a `Cache-Control` header, redirects off (`98-09-PLAN.md:318`; `connectivity_native.rs:424-428`) | plan 98-09 | 2026-12-23 |
| AR-98-02 | T-98-SC | No dependency is added; rows in every plan (`98-01-PLAN.md:306` ... `98-13-PLAN.md:317`). Lockfile diff `1427e04cb8~1..a7b4cf8a92`: `package.json` and `pnpm-lock.yaml` unchanged; `Cargo.lock` gains only the in-repo path crate `gamelib-app` | plans 98-01..13 | 2026-12-23 |

---

## Notes (non-blocking)

1. **T-98-31 / T-98-34:** returned errors carry only path and code, as declared. Parity log lines still interpolate the app id or name (`game.rs:120,125,149,847`, the Sideload `getExtraInfo` line). They match the TS and are golden-pinned. If a stricter "no app name in logs" reading is wanted, these are the sites.
2. **T-98-35:** Legendary re-validates the install path (`is_run_safe_app_name`, `is_bounded_path`, `is_rooted`); Nile's `change_install_path` (`gamelib-nile/src/library/install_info.rs:274`) checks only that the entry exists, so the shell validator (`game_native.rs:445`) is Nile's sole path-shape gate. This matches the TS. If Nile should re-validate, that is the gap.
3. **T-98-23:** the disk probe uses the bounded `gamelib-proc` helper runner rather than the planned `Command::output()` under `spawn_blocking`; the intent (no hang, zero figures on failure) is met.

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-23 | 41 | 41 | 0 | /gsd-secure-phase 98 (gsd-security-auditor) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-23
