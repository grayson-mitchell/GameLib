---
phase: "91"
slug: "epic-legendary-runner"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-12-12"
---

# Phase 91 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.
> Register authored at plan time (all 24 PLAN `<threat_model>` blocks, 82 rows including one T-91-SC row per plan).
> Verified by gsd-security-auditor at ASVS L1, `block_on: high`, against HEAD on 2026-12-12 — after Phases 91.1 and
> 91.2 had changed or deleted part of the surface (91.2 deleted the legendary TypeScript). Evidence paths: crates under
> `src-tauri/crates/`, shell under `src-tauri/src/`, TS under `src/`, capture tooling under `meta/`.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
| --- | --- | --- |
| Operator's real legendary config → capture tool | One `cpSync` into an owned fake profile; every run points `LEGENDARY_CONFIG_PATH` at the copy (03, 04) | Epic tokens (high) |
| Capture tool → committed fixtures | Redaction before write, literal scan of every written byte, permanent leak test (03, 06, 10) | transcripts, goldens |
| Renderer → sidecar → `rustInvoke` legendary ops | Sidecar-only channels, generated decode, fixed `<op>:bad-args`, app-name charset (12, 19) | IPC args |
| Rust → legendary binary | argv vector, game args after `--`, Helper-class spawn with abort and shutdown (09, 11, 13, 14) | process spawn |
| Shell → sidecar progress frame | Shell-originated only, strict schema (14, 19, 20) | progress text |
| Rust → install folders on disk | Uninstall delegated to legendary; move deletes only through gamelib-safety (15, 16, 23) | user files |
| Rust → EOS overlay / Wine prefix | Raw `confirmed === true` gate; tests use stub and scripted runner only (10, 17) | system changes |
| Rust → Epic endpoints and third-party installers | Fixed-text logs, public endpoints only; installer download unchecked (accepted, T-91-32) (05, 14, 18) | network, executables |
| Local repo → origin / GitHub Actions | Blocking-human checkpoint before push (24) | public history |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Evidence | Status |
|-----------|----------|-----------|----------|-------------|----------|--------|
| T-91-01 | Information Disclosure | gate evidence captures | medium | mitigate | 91-HUMAN-UAT.md `## Evidence capture` (:468); no token, account id or cookie value in any capture | closed |
| T-91-02 | Repudiation | a gate scored on the wrong build | medium | mitigate | 91-HUMAN-UAT.md `## Builds under test` (:31); a dev or unsigned build scores item 1 blocked (:59-60) | closed |
| T-91-SC (91-01) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-03 | Information Disclosure | crate reading the real profile | medium | mitigate | crate has no env/home read; CLI derives dirs from `--user-data`, drops profile vars (gamelib-legendary-cli/src/main.rs:70-95) | closed |
| T-91-04 | Denial of Service | a panicking op | medium | mitigate | gamelib-legendary/src/lib.rs `guarded` + `CatchUnwind` (:855-883); tests/scaffold.rs `a_panicking_op_answers_panic` | closed |
| T-91-05 | Elevation of Privilege | the stub binary shipping in a release | low | mitigate | gamelib-legendary/Cargo.toml stub bin `required-features = ["harness"]`; shell enables no features | closed |
| T-91-SC (91-02) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-06 | Information Disclosure | committed transcripts | high | mitigate | meta/captureLegendaryTranscripts.ts `redactChunks` (:461), `leftoverLiterals` (:496); legendaryFixtureRedaction.test.ts | closed |
| T-91-07 | Tampering | the operator's real legendaryConfig | high | mitigate | captureLegendaryTranscripts.ts one `cpSync` into the owned profile (:536); `LEGENDARY_CONFIG_PATH` is the copy | closed |
| T-91-08 | Information Disclosure | raw captures left on disk | medium | mitigate | raw chunks in memory only; `profile.dispose()` in `finally` (:583, :1125) | closed |
| T-91-09 | Tampering | redaction changing what a parser sees | medium | mitigate | captureLegendaryTranscripts.ts `matchCountDifferences` refuses the write (:465-468) | closed |
| T-91-SC (91-03) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-10 | Tampering | the operator's real installed.json and install folders | high | mitigate | `--base-path` and installs inside the fake profile (:815, :908); dispose in `finally` | closed |
| T-91-11 | Denial of Service | disk exhaustion from a large download | medium | mitigate | 1 GiB title cap (:90, :625); `statfsSync` 3x free-space check (:911-919) | closed |
| T-91-12 | Information Disclosure | dry-run launch parameters (exchange code, user id) | high | mitigate | meta/legendaryRedact.ts launch-parameter and exchange-code rules (:135-156); leak test rule | closed |
| T-91-13 | Tampering | a real EOS overlay change on the operator's system | high | mitigate | size probe `killWhen: /Download size:/` (:1112); overlay actions synthetic only | closed |
| T-91-SC (91-04) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-14 | Denial of Service | a launch held offline during a partial outage, or sent online into a major one | low | mitigate | gamelib-launch/src/prepare/epic.rs `OFFLINE_STATUSES` (:40); tests/utils_pieces.rs per-status test | closed |
| T-91-15 | Information Disclosure | a log line carrying the status URL or response text | low | mitigate | `epic-status-log-fixed-text` delta; test asserts no line and no body text | closed |
| T-91-SC (91-05) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-16 | Tampering | a golden recorded from Rust or edited by hand | medium | mitigate | legendaryOracle/harness.ts write mode only under `GAMELIB_WRITE_LEGENDARY_GOLDEN=1`; harness.test.ts hand-edit test | closed |
| T-91-17 | Information Disclosure | oracle output carrying a real path | medium | mitigate | harness.ts `normalisePaths` (:296); leak scan walks `golden/` | closed |
| T-91-SC (91-06) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-18 | Tampering | a false parity proof from one fragmentation | medium | mitigate | gamelib-legendary/tests/transcripts.rs four fragmentations x LF/CRLF | closed |
| T-91-SC (91-07) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-19 | Denial of Service | a corrupted installed.json | low | mitigate | disk/installed.rs logs and reads as empty, no panic | closed |
| T-91-20 | Tampering | the third-party `splice(-1, 1)` removal | medium | accept | accepted; todo completed (fixed by 91.1-18) | closed |
| T-91-SC (91-08) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-21 | Tampering | argument injection through a path, an sdl tag or the syncSaves `arg` key | medium | mitigate | command.rs argv is `Vec<String>`; `arg` quirk todo completed | closed |
| T-91-22 | Information Disclosure | recorded env leaking the host environment | low | mitigate | scriptedRunner.ts records only `callOptions.env`, normalised | closed |
| T-91-SC (91-09) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-23 | Information Disclosure | recorded HTTP exchanges | low | mitigate | fixtures/recorded holds only public `extra`; no credential headers; leak scan walks it | closed |
| T-91-24 | Elevation of Privilege | EOS remove without a real confirmation | medium | mitigate | gamelib-legendary/src/eos.rs `confirmed != Some(&Value::Bool(true))` refuses; golden/eos refusal cases | closed |
| T-91-SC (91-10) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-25 | Tampering | argument injection through `extraArguments` or game arguments | medium | mitigate | command.rs game args after `--`; shlex lexer for `extraArguments`; tests/golden_argv.rs | closed |
| T-91-26 | Denial of Service | a pathological chunk against a regex | low | mitigate | parse/classify.rs 16,000-char cap; `regex` 1.13.1 (linear time) | closed |
| T-91-SC (91-11) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-27 | Tampering | an app name with path separators reaching the metadata path | medium | mitigate | disk/mod.rs `is_safe_app_name`; every app-name arm answers `<op>:bad-args` | closed |
| T-91-28 | Denial of Service | malformed metadata or installed.json | low | mitigate | parse failures are results; `catch_unwind` backstop | closed |
| T-91-SC (91-12) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-29 | Denial of Service | an orphaned legendary after a Force Quit | medium | mitigate | runner.rs `SpawnClass::Helper` via `call_runner`; tests/shutdown_stub.rs no-orphan test | closed |
| T-91-30 | Tampering | a stale TS mirror writing over Rust's store write | medium | mitigate | stores.rs / library.rs per-key writes with `Origin::Rust`; TS mirror read-only | closed |
| T-91-SC (91-13) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-31 | Denial of Service | a cancelled or quit-interrupted install leaving legendary running | medium | mitigate | game/install.rs `claim_abort_id`, abort id = app name; flows_stub.rs and shutdown_install_stub.rs | closed |
| T-91-32 | Tampering | the EA or Ubisoft installer download | medium | accept | accepted; pending todo 2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked | closed |
| T-91-33 | Spoofing | a forged `legendaryProgress` frame | low | mitigate | sidecarInternal.ts `legendaryProgress: 'shell'` with strict schema | closed |
| T-91-SC (91-14) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-34 | Tampering | uninstall deleting the wrong folder | medium | mitigate | game/uninstall.rs passes only `uninstall <app> -y`; no delete call anywhere in gamelib-legendary/src | closed |
| T-91-35 | Tampering | the sync-saves `arg` key becoming any legendary flag | low | accept | accepted; todo completed (closed enum, 91.1-16) | closed |
| T-91-SC (91-15) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-36 | Tampering | deleting the wrong tree after a move (symlink, nested install, wrong root) | high | mitigate | gamelib-launch/src/move_install.rs `check_removal` then `remove_tree` only on `Yes`; move_install_real.rs tests | closed |
| T-91-37 | Tampering | robocopy `/MIR` purging extras in the destination | medium | accept | accepted; todo completed; robocopy argv now `/E`, no `/MIR` (move_install.rs:654) | closed |
| T-91-SC (91-16) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-38 | Tampering | a real registry or Wine prefix edited by a test | high | mitigate | tests/eos_stub.rs stub binary and scripted runner only (D-28) | closed |
| T-91-39 | Elevation of Privilege | overlay removal without the user's confirmation | medium | mitigate | eos.rs:368; eos_stub.rs refusals for "true", 1, null, false | closed |
| T-91-SC (91-17) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-40 | Information Disclosure | a URL or response body in a log line | low | mitigate | extra.rs fixed-category logs; golden_extra.rs fails a log line with a path, URL or `graphql` | closed |
| T-91-41 | Tampering | the namespace interpolated into the GraphQL query text | low | accept | accepted; todo completed (GraphQL variable, 91.1-23); slug follow-up todo pending | closed |
| T-91-SC (91-18) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-42 | Elevation of Privilege | the renderer invoking legendary_install directly | medium | mitigate | src-tauri/src/ipc_contract.rs `RENDERER_CHANNELS` has no `legendary_*`; rendererAllowList.test.ts pins it | closed |
| T-91-43 | Information Disclosure | bad arguments echoed into an error or a log | low | mitigate | lib.rs `decode` fixed `<op>:bad-args`; legendary_dispatch.rs never-echo tests | closed |
| T-91-44 | Spoofing | a renderer-forged `legendaryProgress` | low | mitigate | sidecarInternal.ts strict object, caller `'shell'`; rendererAllowList.test.ts | closed |
| T-91-SC (91-19) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-45 | Tampering | a silent TS fallback when the Rust install fails | medium | mitigate | surface removed: TS legendary store code deleted in 91.2; legendaryrust/flows.ts shims have no fallback; flows.shims.test.ts | closed |
| T-91-46 | Denial of Service | the stall watchdog blind to Rust progress, aborting a healthy install after 8 minutes | medium | mitigate | legendaryrust/progressFrames.ts re-emits `progressUpdate-<app>`; flows.shims.test.ts | closed |
| T-91-SC (91-20) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-47 | Tampering | `meta/knip-baseline.txt` | low | mitigate | meta/knip-baseline.txt untouched by 91-21 | closed |
| T-91-48 | Tampering | `golden/eos/*` re-record | low | mitigate | 91-21-SUMMARY records exactly one invalid-prefix golden; compare mode re-run | closed |
| T-91-49 | Information Disclosure | `meta/captureLegendaryTranscripts.ts` as a knip entry | low | accept | accepted; captureLegendaryTranscripts.ts `require.main === module` guard (:1210) | closed |
| T-91-SC (91-21) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-50 | Repudiation | 91-VALIDATION.md sign-off | medium | mitigate | 91-VALIDATION.md flip scoped to Phase 91 rows; Step 1 result lines in 91-22-SUMMARY | closed |
| T-91-51 | Denial of Service (of scope) | the launch-options item | low | mitigate | ROADMAP.md "Carried from 91" line plus the launch-options todo | closed |
| T-91-52 | Information Disclosure | todo and ROADMAP text | low | accept | accepted; ROADMAP line and todo carry no account, path or token data | closed |
| T-91-SC (91-22) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-53 | Tampering | `move_on_windows` destination (`join_path(true, ..)`) | high | mitigate | gamelib-launch/src/runner/call_runner.rs `join_path` keeps a UNC root (test `join_path_keeps_a_unc_root`); roots refused before spawn | closed |
| T-91-54 | Repudiation | golden_move windows rewrite | medium | mitigate | tests/golden_move.rs `win32_rewrite`, `check_not_vacuous`, planted-mismatch test | closed |
| T-91-55 | Tampering | regex patterns in progress.rs | low | mitigate | parse/progress.rs `class_shorthands_in` source scan with self-test | closed |
| T-91-SC (91-23) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |
| T-91-56 | Elevation of Privilege | `spawn_program` (Windows) | medium | mitigate | gamelib-proc/src/spec.rs `spawn_program` resolves only folder-relative programs against cwd; unit tests | closed |
| T-91-57 | Information Disclosure | spawn-failure text | low | mitigate | spec.rs error text uses `spec.program` as given | closed |
| T-91-58 | Repudiation | push and rust-test.yml dispatch | medium | mitigate | 91-24-PLAN blocking-human checkpoint, no auto_select; 91-24-SUMMARY records operator choices | closed |
| T-91-SC (91-24) | Tampering | npm/pip/cargo installs | high | mitigate | 8 Phase 91 commits touch lockfiles/manifests: only in-repo crates and already-locked deps; package.json adds one script | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

Surface changes since planning (informational): 91.1 fixed four of the seven risks accepted here (T-91-20, T-91-35,
T-91-37, T-91-41). T-91-32 is still live: on Windows the EA and Ubisoft installer is downloaded and run with no hash or
signature check, so it stays an accepted risk with a pending todo. T-91-45's TS fallback surface was deleted in 91.2.

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-91-01 | T-91-20 | recorded as the TS does it (D-15: a port never mixes a fix); 91-12 copies it and files the todo with the three triage keys — todo completed (fixed by 91.1-18) | operator (plan approval, 91-08) | 2026-11-29..2026-12-03 |
| AR-91-02 | T-91-32 | parity with the TS: the same fixed HTTPS URLs, downloaded through the engine `Fetch` (which writes `.part` and renames only when complete); no signature check existed in the TS, and adding one is a behaviour change (D-15), noted as a todo — pending todo 2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked | operator (plan approval, 91-14) | 2026-11-29..2026-12-03 |
| AR-91-03 | T-91-35 | parity (D-15): the renderer channel already bounds it to 64 characters, argv is a vector, and only sync-saves options are reachable; filed as a todo — todo completed (closed enum, 91.1-16) | operator (plan approval, 91-15) | 2026-11-29..2026-12-03 |
| AR-91-04 | T-91-37 | parity (D-15); the TS did it; filed as a todo, Windows live check in Phase 99 — todo completed; robocopy argv now `/E`, no `/MIR` (move_install.rs:654) | operator (plan approval, 91-16) | 2026-11-29..2026-12-03 |
| AR-91-05 | T-91-41 | parity (D-15): the namespace comes from legendary's own metadata, not user input; filed as a todo — todo completed (GraphQL variable, 91.1-23); slug follow-up todo pending | operator (plan approval, 91-18) | 2026-11-29..2026-12-03 |
| AR-91-06 | T-91-49 | knip parses the file and never runs it (the tool's `require.main` guard); no capture runs and no account data is read — captureLegendaryTranscripts.ts `require.main === module` guard (:1210) | operator (plan approval, 91-21) | 2026-11-29..2026-12-03 |
| AR-91-07 | T-91-52 | names an op, files and plan numbers only; no account, path or token data — ROADMAP line and todo carry no account, path or token data | operator (plan approval, 91-22) | 2026-11-29..2026-12-03 |

*Accepted risks do not resurface in future audit runs.*

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-12 | 82 | 82 | 0 | gsd-security-auditor (ASVS L1, retro after 91.1/91.2) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-12
