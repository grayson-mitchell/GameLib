---
phase: "93"
slug: "download-manager"
status: verified
threats_open: 0
asvs_level: 1
created: "2026-12-18"
---

# Phase 93 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.
> Trust boundaries and full threat models are in the `<threat_model>` block of each `93-*-PLAN.md`.
> File:line evidence for each closure came from the gsd-security-auditor run of 2026-12-18 (grep depth, no tests run).

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|---|---|---|---|---|---|---|
| T-93-01 | Information disclosure | oracle cases writing to the real profile | medium | mitigate | every case runs in its own `createFakeHomeProfile()`, disposed in `finally`; no case reads the real HOME | closed |
| T-93-02 | Tampering | hand-edited goldens hiding a port defect | medium | mitigate | compare mode is byte-exact through `writeOrCompareGolden`; `assertManifest` holds the count at or above the floor | closed |
| T-93-03 | Tampering | malformed persisted queue element | medium | mitigate | elements stay `Json`; accessors answer `None` on a wrong type and the element is skipped by the caller, never unwrapped; a non-array `queue` loads as empty | closed |
| T-93-04 | Denial of service | a dependency that pulls tauri into a domain crate | low | mitigate | the Task 1 gate refuses tauri and runner crates in the manifest | closed |
| T-93-05 | Tampering | a wrong plural form shipped silently | low | mitigate | the golden from real i18next covers all 49 languages and the freshness test fails on drift | closed |
| T-93-06 | Denial of service | an observer that blocks inside a runner's progress loop | medium | mitigate | the observer contract is non-blocking: the shell's implementation (93-08) only hands a command to a channel; documented on the trait | closed |
| T-93-07 | Information disclosure | progress payloads logged with paths | low | accept | the tap passes the payload the frame already carries and logs nothing itself | closed |
| T-93-08 | Denial of service | a hung `markQuitting` delaying quit | medium | mitigate | the Rust op (93-08) only sets a flag and returns; a rejection is caught and the teardown continues; the shell's own exit budget still bounds exit | closed |
| T-93-09 | Tampering | a cancel-delete case removing a real folder | high | mitigate | install paths in every case sit under the case's `createFakeHomeProfile()` root; the harness refuses a scenario path outside it before running | closed |
| T-93-10 | Denial of service | a stuck download never failing | medium | mitigate | only an observed advance re-arms (D-07), so a heartbeat cannot keep a dead run alive past 8 minutes | closed |
| T-93-11 | Denial of service | a non-numeric or huge `percent` in a payload | low | mitigate | `percent` is read as `f64` only when it is a finite number; anything else counts as absent and the bytes rule alone applies | closed |
| T-93-12 | Tampering | renderer-supplied install arguments persisted into the queue | high | mitigate | strict validators equal to zod (unknown keys refused, length caps, runner match), proven on a shared case file; a rejection is logged by channel name only | closed |
| T-93-13 | Denial of service | a second startup timer or an unbounded boot wait | medium | mitigate | the `AtomicBool` latch and a 5 s sleep raced against the shutdown token; the registrant is held only while waiting | closed |
| T-93-14 | Denial of service | exit waiting on the queue | medium | mitigate | `mark_quitting` is a synchronous atomic store plus a non-waiting wake-up send, placed before the drains; the source gates pin handle_exit's shape | closed |
| T-93-15 | Information disclosure | runner error text in logs and dialogs | low | accept | the same text the TS logs and shows today; nothing new is logged | closed |
| T-93-16 | Spoofing | the Steam sign-in button action | low | mitigate | the dialog's button carries only the fixed action `steamSignIn`, as the TS builds it; the shell maps that action, nothing from the runner | closed |
| T-93-17 | Tampering | cancel-delete path traversal | high | mitigate | `resolve_cancel_folder` refuses empty, `.`, `..`, absolute and escaping names and a non-absolute root; the removal goes through `gamelib-safety`'s guarded removal; tested with each refusal | closed |
| T-93-18 | Elevation of privilege | argument injection into runner CLIs | high | mitigate | args are built into the runner crates' strict typed structs and passed as argv by those crates, never through a shell string | closed |
| T-93-19 | Denial of service | a cancel loop that never ends | medium | mitigate | the re-issue loop ends when the run settles and on the shutdown token; its interval is fixed at 100 ms | closed |
| T-93-20 | Tampering | two writers of `download-manager.json` | high | mitigate | the actor is the single writer inside the crate; the cutover (93-17) removes the TS writer in the same commit that boots the actor | closed |
| T-93-21 | Denial of service | an unbounded command channel | low | mitigate | a bounded channel; senders from the native send worker use `try_send` and log a full channel by name only | closed |
| T-93-22 | Tampering | deleting shared Steam files on cancel | high | mitigate | only `steaminstall_delete_cancelled`'s function deletes, with the known-installs census and protected roots; refused and kept-shared replies are surfaced, not overridden | closed |
| T-93-23 | Repudiation | a cancelled run recorded as a failure | medium | mitigate | cancellation maps to `abort` at every stage, tested at the plan build and the download | closed |
| T-93-24 | Elevation of privilege | an app id reaching a path | medium | mitigate | the app id is passed to the steamlaunch and steaminstall functions, which validate it as they do for their ops | closed |
| T-93-25 | Tampering | a stale run result marking a game installed | high | mitigate | the generation guard drops a superseded `RunSettled`'s effects (a later run of the same app started or queued); `fast_pause_resume` and the quirk-1 delta test hold it | closed |
| T-93-26 | Denial of service | the queue wedged after a cancel or a stall | medium | mitigate | the three wedge mechanisms each have a regression test; pause, cancel and a stall trip never bump the generation, so their own settle is processed; `cancel_running_head_then_next` and `stall_records_error_and_starts_next` hold that the next element starts | closed |
| T-93-27 | Spoofing | a forged or replayed settle for another run | medium | mitigate | tokens are unique per run and removed on first settle; an unknown token is refused; the result is decoded strictly | closed |
| T-93-28 | Denial of service | a queue wedged waiting on a dead sidecar | high | mitigate | sidecar EOF settles every pending token as `error`; the run holds a shutdown registrant and selects on the token | closed |
| T-93-29 | Denial of service | unbounded frames held before READY | low | mitigate | held frames are bounded as `MAX_HELD_HAND_OFFS` bounds the GOG hand-offs | closed |
| T-93-30 | Tampering | shortcut inputs taken from the wrong source | medium | mitigate | the game input is read from the runner's stored library entry and the stored settings, never from the queue element or a frame, and goes through `shortcuts_dispatch`'s strict decode (the T-92.3-16 rule sideload already follows) | closed |
| T-93-31 | Denial of service | a post-run step blocking the queue or the exit | low | mitigate | spawned after the outcome and never awaited by the run; the registrant is bounded by the shortcut dispatchers' own bounds and the probe's 5 s per tool, inside the one exit budget | closed |
| T-93-32 | Tampering | a non-boolean `userPaused` in a hand-edited store | low | mitigate | the accessor reads only a JSON `true`; anything else is not paused | closed |
| T-93-33 | Tampering | two writers of download-manager.json | high | mitigate | one commit boots the actor and removes the TS queue; Task 1's gates show the TS construction gone and the actor booted | closed |
| T-93-34 | Tampering | unvalidated renderer install arguments | high | mitigate | 93-08's validators, equal to the deleted zod, guard the native channels; `valid`/`invalid` samples in nativeChannels.json are exercised by the router's manifest test | closed |
| T-93-35 | Denial of service | the native send worker blocked by a run | medium | mitigate | send handlers only `try_send` a command; no handler awaits a run | closed |
| T-93-36 | Denial of service | a gate that blocks a launch forever | medium | mitigate | any gate error launches; the dialog is the only wait and its dismissal means Play anyway; concurrent plays join one gate | closed |
| T-93-37 | Tampering | a queued update for the wrong app | low | mitigate | the element is built from the library entry of the app id the play arm received, and the queue dedupes by app and runner | closed |
| T-93-38 | Repudiation | owed live checks forgotten | medium | mitigate | a pending todo with `ready: live-gate`, enforced by planning-gates, and a pointer from the validation file | closed |
| T-93-39 | Tampering | a second queue owner reintroduced | high | mitigate | `downloadPortComplete` fails on any deleted path, forbidden identifier or the rollback flag | closed |
| T-93-40 | Repudiation | lost golden provenance | low | mitigate | the gate's `kept` names the golden root and every MANIFEST.json and deltas.json | closed |
| T-93-41 | Denial of service | a stalled bridge run whose TS driver keeps running after the Rust element failed | medium | mitigate | the Steam abort arm sees a live hand-off token and the trip sends `downloadsBridgeCancel` once; `trip_during_hand_off_sends_cancel` holds it | closed |
| T-93-42 | Tampering | a run killed by the exit recorded as finished or failed | high | mitigate | the settle path reads the handle's synchronous quitting flag first; `quit_settle_before_command_drain`, `quit_mark_with_full_channel` and `quit_kill_only` hold it | closed |
| T-93-43 | Denial of service | redist elements produced before the queue boots | low | mitigate | held in a bounded list and released in order once the handle is set; past the bound the oldest is logged and dropped, as the frame path did | closed |
| T-93-44 | Denial of service | a progress frame removed while something other than the TS watchdog still read it | medium | mitigate | the subscriber grep runs first; a frame with another subscriber is kept and reported; the observer call in each crate is kept and its tests run | closed |
| T-93-SC | Tampering | npm/pip/cargo installs | high | accept | this plan installs no package | closed |

### Notes

- **T-93-12 (closed 2026-12-18):** the runner match was absent at first audit. Added by quick task 261218-a7h (`6e2fdcfc82`, tests `88abaaedb4`, `e6fca1750c`): `install`, `updateGame` and `downloads_enqueue` refuse a request whose `params.runner` differs from `params.gameInfo.runner`. `cargo test --bin gamelib-shell downloads_`: 167 passed.
- **T-93-21, T-93-35:** register text says `try_send`; the implementation is an equivalent 2 s bounded `send` (`src-tauri/src/downloads_dispatch.rs:483-490`).
- Mitigations naming the TS oracle harness were judged by their replacements; 93-21 deleted the harness.

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---|---|---|---|---|
| AR-93-01 | T-93-07 | See register row | declared at plan time | 2026-12-18 (logged) |
| AR-93-02 | T-93-15 | See register row | declared at plan time | 2026-12-18 (logged) |
| AR-93-03 | T-93-SC | Phase lockfile diffs add only the workspace crate and remove `easydl` | declared at plan time | 2026-12-18 (logged) |

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|---|---|---|---|---|
| 2026-12-18 | 45 | 44 | 1 | gsd-security-auditor |
| 2026-12-18 | 45 | 45 | 0 | orchestrator, after fix 6e2fdcfc82 (T-93-12 re-checked by its tests) |

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-18
