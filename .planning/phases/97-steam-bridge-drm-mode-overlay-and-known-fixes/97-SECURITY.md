---
phase: "97"
slug: "steam-bridge-drm-mode-overlay-and-known-fixes"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-12-13"
---

# Phase 97 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.
> Register taken from the `<threat_model>` blocks of 97-01 to 97-11 (all eleven had one). Verified at
> ASVS L1 (grep depth): each mitigation's code anchor or test exists, and the named tests ran green in
> 97-11's cargo battery and the post-merge `pnpm test` gate. The port is dark (D-13): nothing live
> calls `head::run` until the 97.3 cutover.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| Recorder rig → host | The TS golden recorders run bridge code with scripted channels under a fake HOME | wine commands, rustInvokes (scripted; unscripted rejects) |
| Game install → PE probes | The DRM and verdict probes read the game's executables | untrusted PE bytes (read-only, size-bounded) |
| Known-fix layers → applier | Bundled, local and remote fix layers feed env, verbs and runInPrefix | fix profile data (remote tier-2 ignored) |
| Op input → wine log / settings | Launch op input names a wine-log path, bottle and prefix | paths (confined, O_NOFOLLOW) |
| Head → logs | Head lines go to the launch log | fixed words and appIds only |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-97-01 | Elevation of privilege | headRig.ts spawns and rustInvokes | high | mitigate | all channels scripted, unscripted rejects by name; createFakeHomeProfile; `fakeHomeIsolation.test.ts` | closed |
| T-97-02 | Information disclosure | launch_head golden JSON | medium | mitigate | `<HOME>` replacement; synthetic paths | closed |
| T-97-03 | Elevation of privilege | known_fixes / notices / verdict recorders | high | mitigate | scripted through 97-01's rig; `fakeHomeIsolation.test.ts` | closed |
| T-97-04 | Information disclosure | known_fixes, notices, direct_bridge_verdict goldens | medium | mitigate | `<HOME>` replacement; only committed `public/fixes` read; synthetic PE | closed |
| T-97-05 | Tampering | verdict.rs new writers | medium | mitigate | `write_bridge_record` only; replay asserts non-bridge equality | closed |
| T-97-06 | Tampering | appId input to the writers | low | mitigate | numeric appId refusal first | closed |
| T-97-07 | Elevation of privilege | route.rs Route::Bottle sites | medium | mitigate | `bottled_no_widening.rs` pins three sites | closed |
| T-97-08 | Repudiation | knownBadReason on a forced bridge | low | mitigate | D-16; launch log keeps "the user forced the bridge" | closed |
| T-97-09 | Tampering | BoundedWineLog open | medium | mitigate | `O_NOFOLLOW` + fstat regular file; planted-symlink test | closed |
| T-97-10 | Tampering | wine-log path from op input | medium | mitigate | `is_confined_wine_log` refuses as bad-args | closed |
| T-97-11 | Elevation of privilege | settings bottle and prefix | low | mitigate | `within_paths` / within_bounds | closed |
| T-97-12 | Tampering | steam_direct_launch_verdict v4 records | low | mitigate | kind + path + buildid match; unknown/empty-buildid never stored | closed |
| T-97-13 | Elevation of privilege | PE probes (DRM boundary) | medium | mitigate | read-only drm_stamp / walk twins with size bounds | closed |
| T-97-14 | Elevation of privilege | runInPrefix | medium | mitigate | realpath containment in install root; replayed case | closed |
| T-97-15 | Tampering | tier-1 env | medium | mitigate | bottle from settings, not fix env; replayed case | closed |
| T-97-16 | Tampering | tier-2 from the remote layer | medium | mitigate | bundled + local only; replayed case | closed |
| T-97-17 | Denial of service | verbs and wine commands at quit | low | mitigate | gamelib-wine `SpawnClass::Helper` | closed |
| T-97-18 | Information disclosure | notice copy and log lines | low | mitigate | recorded copy byte for byte; tokenised causes | closed |
| T-97-19 | Denial of service | DNS probe at quit | low | mitigate | 1500 ms cap, global() registrant, ends on token | closed |
| T-97-20 | Denial of service | engine download / bottle prepare at quit | low | mitigate | gamelib-engine registrants; head adds no spawn | closed |
| T-97-21 | Elevation of privilege | engine switch in shared/busy bottle | medium | mitigate | prepare refusals kept; replayed cases | closed |
| T-97-22 | Elevation of privilege | live caller of head::run before seams exist | medium | mitigate | gates pin no caller; play.rs unchanged (D-13) | closed |
| T-97-23 | Tampering | LaunchInput the head builds | low | mitigate | replay runs decode_launch_input, within_bounds, within_paths | closed |
| T-97-24 | Elevation of privilege | DRM boundary on head arms | medium | mitigate | read-only drm_stamp; CEG refused unless forced | closed |
| T-97-25 | Denial of service | head::run at quit | medium | mitigate | `steambridge-head` registrant; `shutdown_head.rs` | closed |
| T-97-26 | Information disclosure | head log lines | low | mitigate | `head_log_hygiene.rs` over 46 cases | closed |
| T-97-SC | Tampering | npm/pip/cargo installs | low | accept | no dependency added (libc already locked) | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

**Summary threat flag (97-08):** `read_interfaces` in `head/prod.rs` calls `getifaddrs` through `unsafe`
libc. It is read-only and freed by a drop guard, inside T-97-19's connectivity surface. No new threat.

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-97-01 | T-97-SC | No package added in any plan; libc 0.2 was already locked and used | plan-time threat model | 2026-12-13 |

*Accepted risks do not resurface in future audit runs.*

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-13 | 27 | 27 | 0 | execute-phase orchestrator (L1 short-circuit) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-13
