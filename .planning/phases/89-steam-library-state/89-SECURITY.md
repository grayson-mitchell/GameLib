---
phase: "89"
slug: "steam-library-state"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-11-29"
---

# Phase 89 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.

Register built from the `<threat_model>` blocks of all 21 plans (authored at plan time) plus each SUMMARY's `## Threat Flags` (all "None"). Verified at ASVS L1, `block_on: high`, by gsd-security-auditor on 2026-11-29. Paths: `steamlib/` = `src-tauri/crates/gamelib-steamlib/`, `steampoll/` = `src-tauri/crates/gamelib-steampoll/`.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| Oracle harness → fake HOME | recorders touch only a disposable profile (89-01, 04, 05, 06) | synthetic library state |
| Recorded fixtures → repository | goldens carry placeholders and synthetic data only | `<HOME>`-rewritten paths, no account data |
| On-disk ACF / manifests → install state, destructive removal | any local process can write them (89-02, 07, 09) | untrusted file content |
| Owner → StoreHost → disk | the one disk writer, atomic writes; last write fits the exit budget (89-07, 13) | `steam_library.json`, `steam_metadata` |
| Refresh / enrichment results → library entries | network-derived (89-08, 17) | store metadata |
| Sidecar `rustInvoke` args → shell native channels | 17 `steamlib_*` ops (89-12, 16, 18, 19) | appIds, entries, tokens |
| Shell → sidecar one-way frames + boot snapshot pull | `steamLibraryChanged`, `steamAdoptionState`, `steamMacArchVerdict` (89-12, 14, 15) | library entries |
| Poll loop → owner | in process via `StateSink` (89-14) | state events |
| Owner → known-fix report | may leave the machine, gated on `shareDetectedFixes` (89-11, 13) | appId, key, op, detector |
| Persisted files → rollback builds | older builds must still read the library (89-20) | `steam_library`, `steam_sync` |
| Package installs | every plan (T-89-SC) | dependencies |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-89-01 | Information Disclosure | golden/poll_events fixtures | medium | mitigate | fresh `createFakeHomeProfile`, root rewritten to `<HOME>` (`harness.ts:273`, `:484-507`); 260 fixture files scanned clean | closed |
| T-89-02 | Tampering | golden edited by hand or recorded from Rust | medium | mitigate | write mode only with `GAMELIB_WRITE_STEAMLIB_GOLDEN=1`, compare by default (`harness.ts:96-99`, `:548-559`; `harness.test.ts:177-196`); no Rust write mode | closed |
| T-89-03 | Tampering | `acf_copies.rs` shared-folder removal (A-WR-01) | high | mitigate | `find_other_manifests_with_installdir` / `top_level_segment` guards (`steampoll/src/acf_copies.rs:88-148`); 24 tests in `acf_copies_security.rs` | closed |
| T-89-04 | Repudiation | codemod weakening a test | low | mitigate | per-file pass-count table (89-03 SUMMARY); no `expect(`/`it(`/`test(`/`describe(` line added or removed | closed |
| T-89-05 | Information Disclosure | refresh/enrichment fixtures | medium | mitigate | as T-89-01 | closed |
| T-89-06 | Information Disclosure | persist fixtures (full file text) | medium | mitigate | `recordFiles` rewrites the profile root before hashing (`harness.ts:456-482`) | closed |
| T-89-07 | Information Disclosure | real known-fix report from a recorder | medium | mitigate | unscripted Rust channel rejects by name; dialogs declined (`harness.ts:288-319`; `harness.test.ts:29-41`) | closed |
| T-89-08 | Tampering / DoS | oversized or corrupt ACF strings | medium | mitigate | `clamp_code_points` / `clamp_entry` truncate, never reject, one log line per (appId, field) (`steamlib/src/entry.rs:13-60`, `owner.rs:623-640`); non-numeric size → 0 B | closed |
| T-89-09 | Denial of Service | exit held open by a pending write | medium | mitigate | `steamlib-persist` Registrant held only while dirty; `flush(bound)` uses `recv_timeout` (`persist.rs:169-261`, `owner.rs:530-545`; `persist_window.rs:194`, `:271`) | closed |
| T-89-10 | Information Disclosure | owner logs | low | mitigate | logs carry appId, field, error kind or counts only (`persist_window.rs:242`, `:420-436`) | closed |
| T-89-11 | Tampering | stale-snapshot write-back of install state | high | mitigate | Refresh/enrichment merge only `OWNER_META_KEYS` (`refresh.rs:65-215`, `groups.rs:133-160`; `field_groups.rs:346`) | closed |
| T-89-12 | Denial of Service | crash after MarkStarted loses the breadcrumb | medium | mitigate | `MarkStarted` is `PersistClass::Immediate` (`groups.rs:268`; `golden_resume.rs:157-186`) | closed |
| T-89-13 | Denial of Service | boot reconcile on a stalled or huge root | high | mitigate | `RECONCILE_BOUND_MS = 10_000`, bounded select on deadline + shutdown token (`reconcile.rs:69`, `:261-277`, `:422-424`; `boot_bounds.rs:180`, `:256`) | closed |
| T-89-14 | Tampering | crafted ACF marking a game installed | low | accept | see Accepted Risks Log | closed |
| T-89-15 | Tampering | stale in-flight push leaves app "installing" | medium | mitigate | max-only registers (`session.rs:60-120`; `golden_session.rs:428` replays every delivery order) | closed |
| T-89-16 | Tampering | late status overwrites a newer one | medium | mitigate | run ledger drops non-current tokens and lower ranks (`runs.rs:101-117`, `sink.rs:136-160`; `run_ledger.rs:67`) | closed |
| T-89-17 | Information Disclosure | known-fix report | medium | mitigate | report holds app_id, key, op, detector only; posts only when `shareDetectedFixes === true` (`owner.rs:77-82`, `steamlib_dispatch.rs:157-195`) | closed |
| T-89-18 | Tampering | metadata clobber between Rust verdict and TS read-modify-write | medium | mitigate | dot-path sub-key writes only (`metadata.rs:1-60`); both RMW goldens replayed (`golden_mac_arch.rs:249`) | closed |
| T-89-19 | Tampering | malformed or oversized op arguments | medium | mitigate | 17 `deny_unknown_fields` arg structs, `numeric_app_id`, `bounded`, `MAX_ENTRIES = 20_000`, validated before owner lookup (`steamlib/src/dispatch.rs`; `tests/dispatch.rs:145-334`); strict zod on the TS side | closed |
| T-89-20 | Elevation of Privilege | renderer reaching an owner op | medium | mitigate | only the sidecar frame handler dispatches (`sidecar.rs:578`); no `steamlib_` in frontend/preload; preload, IPC registry, capabilities unchanged; `tauriShellSource.test.ts:898-918` | closed |
| T-89-21 | Denial of Service | stuck stdin write blocks the owner | high | mitigate | `MIRROR_QUEUE_CAP = 64`, overflow collapses to one full frame, writer thread off the owner lock (`mirror.rs:43`, `:222-296`; `tests/mirror.rs:285`, `:313`) | closed |
| T-89-22 | Denial of Service | poison event retried forever | medium | mitigate | `StateSink::apply` is in process with no ack, outbox or retry; source gates forbid their return (`steampoll/src/host.rs:66-75`; `tauriShellSource.test.ts:5627-5655`; `steamLibPortComplete.test.ts:50-57`) | closed |
| T-89-23 | Denial of Service | exit held by the steamlib flush | medium | mitigate | `steamlib` drain takes the handed bound, holds only on overrun (`main.rs:996-1004`, `steamlib_dispatch.rs:283-288`); zero-bound shell test | closed |
| T-89-24 | Tampering | stale state while two owners coexist (89-13 to 89-20) | low | accept | see Accepted Risks Log | closed |
| T-89-25 | Spoofing | frame from a non-shell caller | medium | mitigate | all three frames map to caller `'shell'`; listeners re-parse strictly and drop (`sidecarInternal.ts:474-476`, `SteamLibraryMirror.ts:284-288`, `oneWayFrames.ts:35-74`) | closed |
| T-89-26 | Tampering | stale frame or reply regressing an entry | medium | mitigate | per-appId rev, tombstones, floor (`SteamLibraryMirror.ts:60-110`; tests `:81`, `:131`) | closed |
| T-89-27 | Denial of Service | boot pull holds the sidecar open | medium | mitigate | 5 s bound, `unref`'d timer cleared in `finally`, empty start on failure (`SteamLibraryMirror.ts:292-330`) | closed |
| T-89-28 | Denial of Service | oversized frame | low | mitigate | `.max(20000)` on every frame array; upserts strict `steamGameInfoSchema` (`sidecarInternal.ts:220-232`) | closed |
| T-89-29 | Tampering | second concurrent install during the shim round trip (D-UAT-05) | high | mitigate | single-flight check and `nativeInstallsInFlight.set` with no await between them; shim awaited inside the run (`gameInstallDepot.ts:101-129`, `:536`) | closed |
| T-89-30 | Denial of Service | crash between breadcrumb call and download | medium | mitigate | `await markSteamNativeInstallStarted` before `downloadSteamDepots` (`gameInstallDepot.ts:536`); Rust side Immediate | closed |
| T-89-31 | Tampering | stale Refresh write-back (79 WR-01/WR-04) | high | mitigate | TS sends entries + `syncedAtMs` only; owner merge (`rustRefresh.ts:159-161`, `refresh.rs:65-195`); overlay helpers forbidden by `steamLibPortComplete` | closed |
| T-89-32 | Denial of Service | boot reconcile that never answers | medium | mitigate | `RECONCILE_BOOT_BOUND_MS = 12_000`, `unref`'d and cleared; refusal logged and boot continues (`libraryShims.ts:331-454`, `library/index.ts:44-55`) | closed |
| T-89-33 | Tampering | out-of-order in-flight pushes | medium | mitigate | per-entry token via `steamlibSessionNative` (`gameSessionState.ts:94-153`); max registers owner-side | closed |
| T-89-34 | Repudiation | double i386 prompt | low | mitigate | `promptI386Recovery` called only from the verdict frame listener (`oneWayFrames.ts:67`) | closed |
| T-89-35 | Tampering | TS writer reintroduced after cutover | medium | mitigate | mirror has no `set`/`delete`/`clear` (`@ts-expect-error` pins); `steamLibPortComplete` forbids the store names and bans every non-test writer repo-wide | closed |
| T-89-36 | Denial of Service | rollback build cannot read the library | medium | mitigate | `storeTable.json` keeps `steam_library` / `steam_sync` rows unchanged; byte compatibility pinned by `golden_persist.rs` | closed |
| T-89-37 | Repudiation | deletion claim without a check | low | mitigate | FORBIDDEN lists and the D-25 census in `steamLibPortComplete.test.ts`; golden MANIFEST floors never lowered | closed |
| T-89-38 | Tampering | corrupt `steam_library` overwritten by the owner | medium | mitigate | any open error falls back to `Owner::open_read_only` (inert persist) (`steamlib_dispatch.rs:200-232`, `owner.rs:286`, `persist.rs:120`; `read_only.rs:55`) | closed |
| T-89-39 | Tampering | polls with no applier, or silent fallback to the TS handler | medium | mitigate | `install_polls_over` with no owner logs once and installs nothing (`steampoll_dispatch.rs:303-322`; `no_owner_means_no_poll_facade`) | closed |
| T-89-SC | Tampering | npm / cargo installs (all plans) | high | mitigate | no `package.json` / `pnpm-lock.yaml` change; `Cargo.lock` gains only the workspace crate `gamelib-steamlib` with edges to already-locked crates | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

Auditor notes (no verdict change): T-89-08's helper is `clamp_code_points` at 4096 code points, not the plan's `clamp_utf16` (zod 4 counts code points; 89-05). T-89-19's unknown-field refusal is enforced in `gamelib-steamlib/src/dispatch.rs` and the sidecar zod schemas, not in the generated `ipc_contract.rs` structs. T-89-03 residual from Phase 80: a readable manifest with no `appid` is not counted as a conflict (real Steam manifests always carry one).

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-89-01 | T-89-14 | A crafted ACF can mark a game installed. Reconcile uses the same readers and path guards as the Phase 80 polls (`acf_state`, `acf_copies`); the state only drives badges, not destructive work. | 89-09 plan threat model | 2026-11-29 |
| AR-89-02 | T-89-24 | Lost or stale Steam library state while the Rust owner and TS writers coexisted (89-13 to 89-20). Covered by the no-live-run window (A11): no live run and no shipped build until 89-20; recorded in STATE.md and the 89-13 SUMMARY, and closed at 89-20. | 89-13 plan threat model | 2026-11-29 |

*Accepted risks do not resurface in future audit runs.*

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-11-29 | 40 | 40 | 0 | gsd-security-auditor (ASVS L1, block_on high) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-11-29

## Security Audit 2026-11-29

| Metric | Count |
|---|---|
| Threats found | 40 |
| Closed | 40 |
| Open | 0 |
