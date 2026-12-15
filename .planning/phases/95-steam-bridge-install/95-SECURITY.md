---
phase: "95"
slug: "steam-bridge-install"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-12-09"
---

# Phase 95 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.

---

## Trust Boundaries

Collected from the `<threat_model>` blocks of the 22 plans (95-01..95-22), deduplicated.

| Boundary | Description |
|----------|-------------|
| CM session -> PICS bulk read | an already-open authenticated session |
| PICS answers -> path join | executable and installdir come from Steam |
| Refresh (steamsvc) -> bridge crate | through the shell-implemented port |
| Rust remove_copy reply -> TS bottle step | a reply naming a bottle drives a bottle removal |
| Steam CM (PICS) -> crate | appinfo is remote data |
| TS callers -> Rust ops | appId, exe path and persisted state cross through the shims |
| TS survivors -> 96/97/101 callers | shared exports kept alive for later phases |
| app quit -> in-flight bridge op | the exit path cancels the token and drains registrants within ExitBudget::DEFAULT |
| bottle directories on disk -> TS bottle resolution | a stale shared bottle on a dev machine must never be listed, attributed or resolved |
| bottle directories on disk -> bottle resolution | a stale shared bottle directory left on a dev machine must never be chosen as a title's install bottle |
| census -> CLI child processes | argv-form spawns with explicit paths |
| census -> operator's real bottles | read-only reads of the populated profile (declared arm) |
| census over operator bottles | a read-only scan must not treat a stale bare-name bottle as a bridge install |
| concurrent callers -> place_shim | install follow-up and launch can place for one title at once on separate rustInvoke threads |
| crate -> CM (PICS) | anonymous or already-open session reads only |
| crate -> steam_metadata | the `.bridge` sub-record write |
| deletion -> later-phase callers | a deleted module must have no 96/97/101 importer |
| future edits -> bottle resolution | a later change could re-introduce a lookup of the retired shared bottle |
| game PE and DLL bytes -> readers | third-party files under the bottle |
| game files -> placement | a game running in the bottle can create files and Wine symlinks (CreateSymbolicLink maps to a unix symlink) |
| game files -> placement | third-party PEs and DLLs inside the bottle |
| game install tree -> walks and original copies | third-party files and directory entries, possibly symlinks |
| gate tests -> CI | the gates decide what may be deleted and when |
| generator -> committed Rust tables | meta/gen_vtables.ts writes Rust source |
| goldens -> git | recorded JSON is committed |
| recorder -> fake HOME | real files and store writes inside a disposable profile only |
| recorder -> fake HOME | real files written inside a disposable profile only |
| recorder -> filesystem | the harness writes real files, inside a fresh fake HOME only |
| sidecar -> rustInvoke -> place op | appId, exe path and persisted state cross from TS |
| sidecar -> rustInvoke -> shell | appId and the offline flag cross from TS; the shell and the crate each decode strictly |
| sidecar -> shell rustInvoke surface | an uncalled channel is surface with no caller to keep it honest |
| sidecar rustInvoke timeout -> Rust op | TS can give up on a reply while Rust keeps working |
| stored `.bridge` record -> path join | launchTarget installdir and executable are stored data that came from PICS, so untrusted |
| uninstall route -> file removal | an uninstall must remove only what belongs to the title's own per-game bottle |

---

## Threat Register

Built from the plans' threat registers (56 threats, every disposition `mitigate`). gsd-security-auditor verified each one in code at ASVS L1 on 2026-12-09, with file:line evidence and passing tests: cargo `gamelib-steambridge`, `gamelib-steamsvc` golden_refresh and `gamelib-steaminstall` bridge_facts; 17 jest suites (1201 tests); and a clean `tsc --noEmit`. The per-plan supply-chain row (T-95-SC, present in all 22 plans) is also closed. The only dependency changes are the in-repo path crates `gamelib-steambridge` and `gamelib-steambridge-cli`.

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-95-01 | Tampering | launch_exe.rs path join | high | mitigate | numeric appId only; installdir through steaminstall `sanitize_installdir_from` (denylist and containment, T-37-01); an unsafe value answers `{ exe: null }`, never a path outside the bottle; crate unit test for the denylisted case| closed |
| T-95-02 | Tampering | ops.rs decode | medium | mitigate | `deny_unknown_fields`, UTF-16-bounded appId, a malformed payload answers `<op>:bad-args`; planted unknown-member test| closed |
| T-95-03 | Information Disclosure | dispatch logging | low | mitigate | log channel and outcome word only, never an appId path or record (T-28-04)| closed |
| T-95-04 | Tampering | verdict.rs move | medium | mitigate | byte-for-byte move with zod rules intact; golden_route replays unchanged, so a dropped key or rule fails CI (Pitfall 2)| closed |
| T-95-05 | Information Disclosure | golden JSON | medium | mitigate | `<HOME>` normalisation in the harness plus steamBridgeFixtureRedaction.test.ts over the whole golden root (absolute user paths, SteamID64 shapes)| closed |
| T-95-06 | Tampering | recorder writes | medium | mitigate | every case on a fresh createFakeHomeProfile (0700 mkdtemp), disposed in finally; no real-profile arm; nothing spawned| closed |
| T-95-07 | Denial of Service | interface_versions.rs | medium | mitigate | 1 MiB chunks, 96-byte overlap, 512 MiB cap (T-51-07); recorded cap and empty-file vectors| closed |
| T-95-08 | Denial of Service | managed.rs | high | mitigate | ranged reads only, every table count and offset bounds-checked against file length; truncated, oversized and cyclic vectors answer results, never panics (Pitfall 9)| closed |
| T-95-09 | Tampering | steamBridgeInstallPortComplete.test.ts | medium | mitigate | planted empty walk and planted forbidden symbols prove every check can fail (82 D-05); the floor is never lowered| closed |
| T-95-10 | Denial of Service | Rust bridge spawns (process outliving GameLib) | high | mitigate | CRATE_FORBIDDEN fails on a bare spawn, `libc::kill` or `PR_SET_PDEATHSIG` in the crate source (Rust shutdown contract)| closed |
| T-95-11 | Repudiation | schedule rows | low | mitigate | each changed row names 95-04 and D-05 or D-06; the importer-pass table is in the SUMMARY| closed |
| T-95-12 | Tampering | walk containment goldens | high | mitigate | sibling-prefix, `..` and symlink-out cases recorded so the Rust port is held to the resolve-and-relative rule (T-24-06, T-oq7-03, T-br4-03)| closed |
| T-95-13 | Information Disclosure | golden JSON | medium | mitigate | `<HOME>` normalisation; steamBridgeFixtureRedaction.test.ts runs in every verify| closed |
| T-95-14 | Tampering | place goldens (game file overwrite) | high | mitigate | cases pin that only `steam_api(64).dll` is replaced, after a `.gamelib-orig` backup, identity-guarded, and a backup carrying shim bytes is refused (DRM boundary: no exe edits)| closed |
| T-95-15 | Tampering | launch_exe goldens | high | mitigate | denylisted installdir and backslash-split cases pin the sanitiser and containment the Rust port must keep| closed |
| T-95-16 | Tampering | verdict dual-writer | medium | mitigate | both interleavings recorded with full entry bytes, so the Rust sub-record write is held to never erasing a non-`.bridge` key (Pitfall 5)| closed |
| T-95-17 | Tampering | shim_tables.rs drift | medium | mitigate | committed-equals-generated test in gen_vtables.test.ts plus the five-pin parity test; never hand-edited| closed |
| T-95-18 | Spoofing | InstallCm use | medium | mitigate | the port exposes anonymous reads and `acquire_open` only; no op in this crate starts a new logon, so Mac Steam's Friends session is never signed out| closed |
| T-95-19 | Tampering | golden loader | low | mitigate | strict serde and Scripted::finish fail on unknown members and leftover calls; planted loader cases| closed |
| T-95-20 | Elevation of Privilege | walk.rs containment | high | mitigate | canonical resolve and relative comparison, symlinks skipped by entry type plus symlink_metadata, sibling-prefix and `..` goldens replayed (T-24-06, T-oq7-03, T-br4-03)| closed |
| T-95-21 | Denial of Service | walk.rs runtime walk | medium | mitigate | depth 4, 512-file cap and MANAGED_MAX_FILES kept; cap golden replayed| closed |
| T-95-22 | Tampering | originals.rs | high | mitigate | only `steam_api(64).dll` and its `.gamelib-orig` are written; every path contained in the bottle first; a shim-bytes backup refused (DRM boundary)| closed |
| T-95-23 | Tampering | pick_windows_launch path join | high | mitigate | installdir sanitiser on every source and the backslash split; denylisted-installdir golden replayed; the answer is always under the bottle's `steamapps/common`| closed |
| T-95-24 | Spoofing | session use | medium | mitigate | anonymous read first, `acquire_open` only (never a logon), lease released on every exit via LeaseGuard| closed |
| T-95-25 | Tampering | set_launch_target | high | mitigate | `.bridge` sub-record only through replace_bridge_record; dual-writer goldens assert no other key changes (Pitfall 5)| closed |
| T-95-26 | Information Disclosure | logging | low | mitigate | app ids and counts only, never a path, installdir or token (T-28-04)| closed |
| T-95-27 | Tampering | place.rs file writes | high | mitigate | guards before any read (numeric appId, sanitised bottle, contained exe); only `steam_api(64).dll` overwritten, after backup, identity-guarded; shim-bytes backup refused; replayed goldens| closed |
| T-95-28 | Elevation of Privilege | exe path from TS | high | mitigate | `is_contained_within` on canonical paths; the built shim paths come from the shell's BridgePaths, never from args| closed |
| T-95-29 | Tampering | DRM boundary | high | mitigate | the stamp reads only (ranged scans through gamelib-scan); no exe edit, no decryption, no stand-in protocol answer| closed |
| T-95-30 | Tampering | op decode | medium | mitigate | `deny_unknown_fields`, UTF-16 bounds, `<op>:bad-args`; the narrower fails closed to an error status| closed |
| T-95-31 | Spoofing | backfill session use | medium | mitigate | `acquire_open` only (never a logon), released on every exit; the Mac Steam path runs no backfill, so Friends stays signed in| closed |
| T-95-32 | Tampering | metadata apply ordering | medium | mitigate | the backfill runs after the apply and writes only `.bridge` through the owner's sub-key write, so neither write erases the other; golden_refresh asserts both| closed |
| T-95-33 | Denial of Service | Refresh exit | low | mitigate | the backfill runs under the Refresh's registrant and stops at the shutdown token (D-19); its bulk read is bounded by the PICS bulk timeout| closed |
| T-95-34 | Information Disclosure | CLI spawns | medium | mitigate | each spawn under a fresh createFakeHomeProfile, argv-form, no env literal (fakeHomeIsolation.test.ts in the verify); rows keep the T-51-39 fields only| closed |
| T-95-35 | Tampering | census on real bottles | medium | mitigate | read-only: no CLI op writes; the census never installs or places into an operator bottle| closed |
| T-95-36 | Repudiation | verified evidence | medium | mitigate | the classifier's evidence rules are unchanged, so In-Game never counts as verified| closed |
| T-95-37 | Denial of Service | a 96/97 launch path (deleted dependency) | high | mitigate | raw importer pass before deletion, survivor rows with exact usedBy, codecheck and the caller tests in the verify (Pitfall 1)| closed |
| T-95-38 | Tampering | malformed Rust replies | medium | mitigate | the narrowers fail closed (no exe; an error status), so a bad reply never places or launches on guessed data| closed |
| T-95-39 | Denial of Service | a 97 DRM path or moveNative (deleted dependency) | high | mitigate | raw importer pass first, survivor rows with exact usedBy and the last caller's deletedBy, codecheck in the verify (Pitfall 1)| closed |
| T-95-40 | Tampering | shim table drift after the TS tables go | medium | mitigate | the generator writes only shim_tables.rs with its committed-equals-generated test; the CR-02 pin reads the Rust sources with a negative control| closed |
| T-95-41 | Denial of Service | deleted modules | high | mitigate | raw importer pass first, a stop rule for any unexpected importer, codecheck and the port-complete gate in the verify| closed |
| T-95-42 | Repudiation | recorded behaviour after runner deletion | medium | mitigate | goldens and reader vectors stay committed, named in KEPT, replayed by the Rust tests; floors never lowered| closed |
| T-95-43 | Tampering | originals.rs backup | high | mitigate | atomic temp+rename writes; an existing non-shim backup is kept when the target is smaller or not a complete PE; the shim check re-runs just before the write; test a_truncated_shim_target_never_replaces_the_backup| closed |
| T-95-44 | Elevation of Privilege | place.rs / originals.rs writes through a directory link | high | mitigate | parent_is_within_bottle (contained_real) before every write; the leaf symlink refusal moved inside backup and restore; test a_directory_symlink_exe_parent_outside_the_bottle_is_refused| closed |
| T-95-45 | Tampering | concurrent place_shim | high | mitigate | per-bottle lock across place_inner and the stamp; test two_placements_of_one_title_never_interleave| closed |
| T-95-46 | Tampering | withhold mixed state | medium | mitigate | probe every target before restoring any; test a_withhold_that_cannot_restore_every_target_restores_none| closed |
| T-95-47 | Tampering | find_bridge_install_bottle | medium | mitigate | the shared-bottle branch is deleted at the single choke point; inverse unit and golden cases pin that a shared-bottle manifest is never found; 95-20's gate keeps it from coming back| closed |
| T-95-48 | Tampering | place_shim at quit | high | mitigate | the steambridge Registrant held per op; no write batch starts once cancelled; each write is atomic (95-16); tests an_op_holds_the_steambridge_registrant_for_its_duration, a_placement_cancelled_before_its_write_writes_nothing| closed |
| T-95-49 | Denial of Service | exit budget | medium | mitigate | no new wait: a read in flight is bounded by PICS_TIMEOUT and abandoned and named by run_exit at the drain deadline; new reads are skipped once cancelled| closed |
| T-95-50 | Denial of Service | resolve_launch_exe timeout narrowed to "no exe" | medium | mitigate | both channels on LONG_RUST_CHANNELS, pinned by dialogOptionForwarding.test.ts| closed |
| T-95-51 | Tampering | bridgeBottle.ts resolution and listing | medium | mitigate | the fallback and the listing entry are deleted; the resolver alias is deleted; inverse tests pin both; 95-21's gate keeps the bare name from returning| closed |
| T-95-52 | Tampering | uninstallBridgeGame | high | mitigate | the shared-bottle install-root removal branch is deleted; the inverse test proves a shared-bottle install is never touched; the per-game removal keeps the Rust guard (Phase 82)| closed |
| T-95-53 | Tampering | removeSteamInstallCopy bottle step | medium | mitigate | the bottle step runs only when Rust names this app's own per-game bottle; test pins a mismatched name removes nothing| closed |
| T-95-54 | Tampering | regression to shared-bottle lookup | medium | mitigate | the cross-language gate with planted proofs and an anti-vacuity floor| closed |
| T-95-55 | Elevation of Privilege | uncalled rustInvoke channel | low | mitigate | steamlib_bridge_uninstalled retired from the TS allowlist, the generated contract and the shell arm (90.2-26 precedent); the crate op stays for in-process callers and is pinned in RETIRED_OPS| closed |
| T-95-56 | Repudiation | bridge census evidence | low | mitigate | the census no longer visits a bare shared bottle, so its rows describe only per-game installs; it stays read-only (T-95-35)| closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

### Superseded or narrowed mitigations

- **T-95-27 → T-95-44:** 95-16's real-parent containment (`parent_is_within_bottle` in `originals.rs`) strengthens 95-10's leaf-only symlink refusal. The check runs before every write and inside backup and restore.
- **T-95-14 / T-95-22:** probe, restore and fingerprint all refuse a shim-bytes backup. The backup writer replaces a shim-bytes backup with the fresh non-shim original, which is the recorded TS behaviour (golden `originals--backup-existing-shim-bytes-backup-overwritten`). So the shim is never promoted to "original".
- **T-95-43:** review WR-06 dropped the "target smaller than backup" keep-clause on purpose, because a genuine smaller Steam update must replace the backup. Writes are atomic, so a truncated shim target can no longer occur and the closed vector is not weakened.
- **T-95-45 residue (WR-07):** the TS DRM restore writer cannot take the Rust `PlacementLock`, so a DRM restore and a `place_shim` on one bottle can interleave two whole files. Each write is atomic, so nothing is truncated. The declared scope (concurrent `place_shim`) is closed.
- **T-95-48 residue (IN-04):** a quit between two runtime-loaded dlls leaves a mixed batch and returns an error. Each write is atomic, and the next placement heals the batch.

### Non-register notes (open round-2 review Info items)

- **IN-03 (warning-level, non-blocking):** the `place.rs` refusal text still echoes the raw exe or dll path and the bottle name, and `gameBridgeLaunch.ts` logs that text verbatim. A local home path can therefore reach gamelib.log. No register threat covers this: T-95-03 and T-95-26 cover only the Rust dispatch and crate logs, and those are clean.
- **IN-01:** the DRM stamp reads use the unresolved exe path. They are read-only and answer only a bool and an arch, so T-95-29 holds.
- IN-02, IN-05, IN-06 and IN-07 map to no register threat.

---

## Accepted Risks Log

No accepted risks.

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-09 | 56 | 56 | 0 | gsd-security-auditor (L1, block_on: high), via /gsd-secure-phase 95 |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-09
