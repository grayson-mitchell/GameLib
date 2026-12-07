---
status: complete
phase: 89-steam-library-state
source: [89-01-SUMMARY.md, 89-02-SUMMARY.md, 89-03-SUMMARY.md, 89-04-SUMMARY.md, 89-05-SUMMARY.md, 89-06-SUMMARY.md, 89-07-SUMMARY.md, 89-08-SUMMARY.md, 89-09-SUMMARY.md, 89-10-SUMMARY.md, 89-11-SUMMARY.md, 89-12-SUMMARY.md, 89-13-SUMMARY.md, 89-14-SUMMARY.md, 89-15-SUMMARY.md, 89-16-SUMMARY.md, 89-17-SUMMARY.md, 89-18-SUMMARY.md, 89-19-SUMMARY.md, 89-20-SUMMARY.md, 89-21-SUMMARY.md]
started: 2026-11-30T06:54:22Z
updated: 2026-11-30T07:02:08.669Z
---

## Current Test

[testing complete]

## Tests

### 1. 89-01:D1 Steam library oracle harness: fake-HOME profile, pinned clock and TZ,…
expected: Steam library oracle harness: fake-HOME profile, pinned clock and TZ, scripted Rust that rejects an unscripted channel by name, write/compare goldens, manifest floor, empty-case guard, retired cases
result: pass
source: automated
coverage_id: 89-01:D1

### 2. 89-01:D2 golden/poll_events: all eight event kinds, the 12 corpus state events,…
expected: golden/poll_events: all eight event kinds, the 12 corpus state events, the 13 edge events and 37 named variants recorded from the real TS handler; compare mode is the default and a hand edit fails it
result: pass
source: automated
coverage_id: 89-01:D2

### 3. 89-01:D3 gamelib-steamlib fixtures are prettier-ignored
expected: gamelib-steamlib fixtures are prettier-ignored
result: pass
source: automated
coverage_id: 89-01:D3

### 4. 89-02:D1 Every A-WR-01 spelling the review listed has a named test: dot segment…
expected: Every A-WR-01 spelling the review listed has a named test: dot segment, case-differing (macOS/Windows conflict, Linux distinct), trailing dot/space distinct on unix, NUL and ADS as conflicts
result: pass
source: automated
coverage_id: 89-02:D1

### 5. 89-02:D2 A-WR-02 is pinned by the existing start_racing_stop_on_other_threads_n…
expected: A-WR-02 is pinned by the existing start_racing_stop_on_other_threads_never_orphans_a_poller (28 passed in tests/running.rs); CONTEXT D-07's test reference corrected
result: pass
source: automated
coverage_id: 89-02:D2

### 6. 89-02:D3 Six surviving Phase 80 findings filed as todos with severity, platform…
expected: Six surviving Phase 80 findings filed as todos with severity, platform, ready in order; closure recorded in 80-REVIEW.md and the ROADMAP research flag
result: pass
source: automated
coverage_id: 89-02:D3

### 7. 89-03:D1 steamLibraryTestHandle and createTestSteamLibraryState delegate to tod…
expected: steamLibraryTestHandle and createTestSteamLibraryState delegate to today's Map and are pinned by their own test
result: pass
source: automated
coverage_id: 89-03:D1

### 8. 89-03:D2 Every Steam and sidecar suite seeds the library through the helper, wi…
expected: Every Steam and sidecar suite seeds the library through the helper, with the same pass count per file as at HEAD
result: pass
source: automated
coverage_id: 89-03:D2

### 9. 89-04:D1 golden/refresh_apply: the Refresh apply recorded from the TS (install…
expected: golden/refresh_apply: the Refresh apply recorded from the TS (install moved, uninstalled, incomplete, unchanged, new, removed, breadcrumb, mac_arch verdict, delisted, twice, 409 entries), each tagged for the D-12 gate
result: pass
source: automated
coverage_id: 89-04:D1

### 10. 89-04:D2 golden/enrichment: fetchMetadataIfNeeded recorded from the TS, includi…
expected: golden/enrichment: fetchMetadataIfNeeded recorded from the TS, including install state moving during the fetch and the TS writing no steam_library bytes
result: pass
source: automated
coverage_id: 89-04:D2

### 11. 89-04:D3 golden/write_sites: sites 3, 4, 5, 6, 7 and 14 recorded from the TS, e…
expected: golden/write_sites: sites 3, 4, 5, 6, 7 and 14 recorded from the TS, each with an existing and an absent entry (never fabricated)
result: pass
source: automated
coverage_id: 89-04:D3

### 12. 89-05:D1 golden/persist: the bytes of steam_library.json and steam_sync.json re…
expected: golden/persist: the bytes of steam_library.json and steam_sync.json recorded from the TS (breadcrumb key order, envelope and timestamp text, the Refresh strip, the string bound, syncedAt, the install-event path that does not strip)
result: pass
source: automated
coverage_id: 89-05:D1

### 13. 89-05:D2 golden/resume: markSteamNativeInstallStarted (persist inside the call)…
expected: golden/resume: markSteamNativeInstallStarted (persist inside the call), clearSteamResumeBreadcrumb, markSteamInstallIncomplete, the resume clear that pushes without persisting, and the init() surface with the breadcrumb self-heal
result: pass
source: automated
coverage_id: 89-05:D2

### 14. 89-05:D3 golden/reconcile: refreshInstallState (flips, stale version and path,…
expected: golden/reconcile: refreshInstallState (flips, stale version and path, bridge-authoritative, bottle and bridge sources, crash cases, idempotency), restoreLocalSteamLibrary, migrateStaleArtUrls and the init() sequence beside the first focus
result: pass
source: automated
coverage_id: 89-05:D3

### 15. 89-06:D1 golden/updates: every detectSteamUpdates branch (registered and bridge…
expected: golden/updates: every detectSteamUpdates branch (registered and bridge, ACF-pending, Steam running or unknown, branch and build resolution, batching, candidate filters), the PICS TTL boundary, force, timeout and failure with and without a prior, the estimate carry-over and eviction including the real updateDone handler
result: pass
source: automated
coverage_id: 89-06:D1

### 16. 89-06:D2 golden/session: the native in-flight push chain (a fast set then delet…
expected: golden/session: the native in-flight push chain (a fast set then delete, two apps interleaved, clear, a repeated set, a rejected push, no Rust seam), the aborted flip through SteamGame.stop and the bridge-failed set semantics
result: pass
source: automated
coverage_id: 89-06:D2

### 17. 89-06:D3 golden/mac_arch: the six-row check truth table, the verdict with and w…
expected: golden/mac_arch: the six-row check truth table, the verdict with and without metadata (fabricated base, key order), the add and remove known-fix reports, the i386 prompt, verifyMacArchGroundTruth, the known-fix seed and retraction, and the verdict-versus-TS read-modify-write ordering
result: pass
source: automated
coverage_id: 89-06:D3

### 18. 89-07:D1 gamelib-steamlib crate registered in the workspace, rust-test.yml and…
expected: gamelib-steamlib crate registered in the workspace, rust-test.yml and the lockfile crate-name pin; the owner holds ordered Json entries and reproduces one installed poll event's entry, push and file bytes
result: pass
source: automated
coverage_id: 89-07:D1

### 19. 89-07:D2 D-12 persistence: coalescing window (one write for a burst, a write by…
expected: D-12 persistence: coalescing window (one write for a burst, a write by the 2 s cap), Immediate before return, Skip never dirties, registrant while pending, 0 ms flush does not block, read-only store never written, failures log once per kind and retry
result: pass
source: automated
coverage_id: 89-07:D2

### 20. 89-07:D3 golden/persist replays byte for byte for 9 of 9 cases; the three over-…
expected: golden/persist replays byte for byte for 9 of 9 cases; the three over-bound cases are the named string-over-bound-truncated delta
result: pass
source: automated
coverage_id: 89-07:D3

### 21. 89-07:D4 The install field group (set, survivor, clear, bridge mark) and the 31…
expected: The install field group (set, survivor, clear, bridge mark) and the 31 install-kind poll goldens replay entry, emits and bytes; each op touches no key outside is_installed/install
result: pass
source: automated
coverage_id: 89-07:D4

### 22. 89-08:D1 apply_refresh merges only owner_meta into an existing entry, so an ins…
expected: apply_refresh merges only owner_meta into an existing entry, so an install that landed during a Refresh is kept (WR-01); a new entry is inserted whole and reported for reconcile, an absent one is removed, one Refresh is one steam_library write and one steam_sync write
result: pass
source: automated
coverage_id: 89-08:D1

### 23. 89-08:D2 apply_enrichment merges owner_meta keys, never fabricates, never rever…
expected: apply_enrichment merges owner_meta keys, never fabricates, never reverts install state, persists nothing (copied quirk)
result: pass
source: automated
coverage_id: 89-08:D2

### 24. 89-08:D3 The resume group's four writers are Owner::resume ops; MarkStarted is…
expected: The resume group's four writers are Owner::resume ops; MarkStarted is on disk before it returns and survives a drop with no flush
result: pass
source: automated
coverage_id: 89-08:D3

### 25. 89-08:D4 The bridge install mark and the force uninstall are install-group ops;…
expected: The bridge install mark and the force uninstall are install-group ops; the six write_sites cases replay
result: pass
source: automated
coverage_id: 89-08:D4

### 26. 89-08:D5 D-10 per group: an install, resume, or refresh/enrichment op changes n…
expected: D-10 per group: an install, resume, or refresh/enrichment op changes no key of another group (the one named exception: install: {} drops the resume keys)
result: pass
source: automated
coverage_id: 89-08:D5

### 27. 89-09:D1 Owner::open serves the persisted store at once and applies the idempot…
expected: Owner::open serves the persisted store at once and applies the idempotent art-URL rewrite to the library and steam_metadata, persisting without a push
result: pass
source: automated
coverage_id: 89-09:D1

### 28. 89-09:D2 The reconcile is bounded: a stalled root returns at RECONCILE_BOUND_MS…
expected: The reconcile is bounded: a stalled root returns at RECONCILE_BOUND_MS with the roots it read applied, a cancelled token stops it, the registrant is held only while it runs, a failed read skips the pass
result: pass
source: automated
coverage_id: 89-09:D2

### 29. 89-09:D3 Boot runs the resume surface then the diff; Focus and AfterRefresh run…
expected: Boot runs the resume surface then the diff; Focus and AfterRefresh run the diff only; RestoreLocal pushes every entry then runs it; a pass that changes nothing writes and pushes nothing
result: pass
source: automated
coverage_id: 89-09:D3

### 30. 89-09:D4 uninstall_observe reproduces pollUninstallOnce: survivor or not, done…
expected: uninstall_observe reproduces pollUninstallOnce: survivor or not, done status, the two notifications, the size throw, and clearing forcedWindowsViaBottle through a sub-key write that keeps the entry's key order
result: pass
source: automated
coverage_id: 89-09:D4

### 31. 89-10:D1 The native in-flight flag is order-insensitive: all 19 golden/session…
expected: The native in-flight flag is order-insensitive: all 19 golden/session cases replay in recorded order (flags equal rustView after every step), reversed through the owner, and in every permutation of their native deliveries (798 orders), with bridge-failed and aborted flags matching
result: pass
source: automated
coverage_id: 89-10:D1

### 32. 89-10:D2 The run ledger drops a status from a non-current token and a backward…
expected: The run ledger drops a status from a non-current token and a backward rank within a run; a repeat at the same rank passes; a new run after done is accepted; the late launching after playing is dropped
result: pass
source: automated
coverage_id: 89-10:D2

### 33. 89-10:D3 The update-state cache and decide reproduce every recorded TS decision…
expected: The update-state cache and decide reproduce every recorded TS decision: all 45 golden/updates cases (64 decisions) match the decided state, the cache and the PICS time after each step, and the owner's needs-PICS answer equals the apps the TS asked about
result: pass
source: automated
coverage_id: 89-10:D3

### 34. 89-11:D1 StateSink is in steampoll without touching PollHost, and the owner imp…
expected: StateSink is in steampoll without touching PollHost, and the owner implements it: apply returns the entry title and, for installed, the Mach-O check answer, after the push; emit_status is ordered by the run ledger; native_in_flight reads the session flags
result: pass
source: automated
coverage_id: 89-11:D1

### 35. 89-11:D2 The Mac arch group: mac_arch_check_needed reproduces the six-row truth…
expected: The Mac arch group: mac_arch_check_needed reproduces the six-row truth table; apply_mac_arch_verdict writes steam_metadata sub-keys in TS order (fabricated base when absent), pushes the entry, reports the known fix and sends the frame; seed_known_fix seeds and retracts; mac_arch is written only by these ops
result: pass
source: automated
coverage_id: 89-11:D2

### 36. 89-11:D3 All of golden/poll_events replays through StateSink::apply: reply, ent…
expected: All of golden/poll_events replays through StateSink::apply: reply, entry, emits, frames, known-fix reports and the bytes of steam_library, steam_sync and steam_metadata equal the TS handler's for every case, all eight kinds, with the two named truncation deltas checked against an independent reference
result: pass
source: automated
coverage_id: 89-11:D3

### 37. 89-11:D4 The bridge-bottle rows (forcedWindows on bridge, bridgeUninstalled) ar…
expected: The bridge-bottle rows (forcedWindows on bridge, bridgeUninstalled) are pinned by these goldens only; their live proof waits for 95-97 (D-15)
result: skipped
reason: "Deferred to the live bridge-bottle proof in Phases 95-97 (D-15); operator chose defer at UAT 2026-11-30"
coverage_id: 89-11:D4

### 38. 89-12:D1 Every op that moves rev appends one frame under the owner lock; frames…
expected: Every op that moves rev appends one frame under the owner lock; frames reach the host in rev order, a Refresh is one frame, and a Refresh, a replace, a session flag, the bridge-failed set and an update state each put their change in the frame
result: pass
source: automated
coverage_id: 89-12:D1

### 39. 89-12:D2 The writer never blocks an op and the queue is bounded: a host whose s…
expected: The writer never blocks an op and the queue is bounded: a host whose send_frame is parked does not stop an op on another thread; 100 ops against it leave one full frame and at most MIRROR_QUEUE_CAP queued; a cancelled token drops the queue and releases the registrant
result: pass
source: automated
coverage_id: 89-12:D2

### 40. 89-12:D3 Eight threads x 200 ops: every rev appears exactly once, no op is lost…
expected: Eight threads x 200 ops: every rev appears exactly once, no op is lost, and after any full frame no gap in the frame revs (STM-01 'parallel' probe)
result: pass
source: automated
coverage_id: 89-12:D3

### 41. 89-12:D4 All seventeen ops are typed native channels with no sidecar fallback:…
expected: All seventeen ops are typed native channels with no sidecar fallback: OPS equals RUST_STEAMLIB_CHANNELS, every op has one shell arm and rpc fn into gamelib_steamlib::dispatch, the generated contract is current
result: pass — automated re-run 2026-11-30: jest steamLibChannelParity pass, pnpm check:ipc-contract up to date, cargo shell steamlib tests pass
source: automated-rerun
coverage_id: 89-12:D4
note: SUMMARY verification kind is outside the gsd-core vocabulary (command/manual), so classify-coverage reported validation_failed

### 42. 89-12:D5 V5 validation: an unknown field, a missing or non-numeric appId, an ov…
expected: V5 validation: an unknown field, a missing or non-numeric appId, an over-long string or list and a zero token answer {op}:bad-args before the owner is looked up and before any state moves; with no owner every op answers {op}:no-owner
result: pass
source: automated
coverage_id: 89-12:D5

### 43. 89-12:D6 Every write op's reply carries { rev, entry } (or its group's reply) e…
expected: Every write op's reply carries { rev, entry } (or its group's reply) equal to the rev of the frame it queued, so the TS shim can apply it before it resolves
result: pass
source: automated
coverage_id: 89-12:D6

### 44. 89-14:D1 The polls apply every state event in process through StateSink::apply;…
expected: The polls apply every state event in process through StateSink::apply; Continuation::resolve reads the ApplyOutcome; the D-05 order (state applied and entry pushed before the poll's own status and notification) holds
result: pass
source: automated
coverage_id: 89-14:D1

### 45. 89-14:D2 Every poll gameStatusUpdate goes through StateSink::emit_status keyed…
expected: Every poll gameStatusUpdate goes through StateSink::emit_status keyed by the poll's own run (install, update, uninstall); the running poll stays on the host
result: pass
source: automated
coverage_id: 89-14:D2

### 46. 89-14:D3 outbox.rs, AckReply, StateEvent::seq, ACK_TIMEOUT_MS, RETRY_FLUSH_INTE…
expected: outbox.rs, AckReply, StateEvent::seq, ACK_TIMEOUT_MS, RETRY_FLUSH_INTERVAL_MS, next_event_seq, PollHost::state_event and the shell's ack plumbing are gone and stay gone
result: pass
source: automated
coverage_id: 89-14:D3

### 47. 89-14:D4 With no owner installed the steampoll facade is not installed and the…
expected: With no owner installed the steampoll facade is not installed and the steampoll channels answer not-configured
result: pass
source: automated
coverage_id: 89-14:D4

### 48. 89-14:D5 Live behaviour of the polls over the owner (a real install, update, un…
expected: Live behaviour of the polls over the owner (a real install, update, uninstall) is not exercised: the no-live-run window (A11) is still open and D-14 has no live gate in phase 89
result: skipped
reason: "Deferred to the Phase 90.2 live gate (D-14); operator chose defer at UAT 2026-11-30"
coverage_id: 89-14:D5

### 49. 89-15:D1 libraryState.library is a read-only SteamLibraryMirror with the Map's…
expected: libraryState.library is a read-only SteamLibraryMirror with the Map's read surface; a shell steamLibraryChanged frame lands in it through the one listener and SteamGame.getGameInfo() reads it synchronously
result: pass — automated re-run 2026-11-30: jest SteamLibraryMirror.test pass, pnpm check:ipc-contract up to date
source: automated-rerun
coverage_id: 89-15:D1
note: SUMMARY verification kind is outside the gsd-core vocabulary (command/manual), so classify-coverage reported validation_failed

### 50. 89-15:D2 A frame, a snapshot and a shim reply never regress an entry: an older…
expected: A frame, a snapshot and a shim reply never regress an entry: an older one is dropped, a tombstone blocks a stale upsert, a full frame replaces what is older, and a reply and a frame crossing end on the newer in both orders
result: pass
source: automated
coverage_id: 89-15:D2

### 51. 89-15:D3 The boot pull is bounded: against a host that never answers it settles…
expected: The boot pull is bounded: against a host that never answers it settles at the 5 s bound with an empty mirror and one logged line, its timer cleared; an error or a malformed answer also starts empty
result: pass
source: automated
coverage_id: 89-15:D3

### 52. 89-15:D4 steamAdoptionState and steamMacArchVerdict are strict ack-less shell f…
expected: steamAdoptionState and steamMacArchVerdict are strict ack-less shell frames whose listeners do what the handler's arms did and ignore a malformed frame
result: pass
source: automated
coverage_id: 89-15:D4

### 53. 89-15:D5 The Phase 80 handler, its registration, schema, caller, suites, poll-e…
expected: The Phase 80 handler, its registration, schema, caller, suites, poll-events oracle and fixture are deleted and cannot return; the survivors are scheduled with the phase that deletes each
result: pass — automated re-run 2026-11-30: jest steamLibPortComplete + steamLibShimSchedule pass
source: automated-rerun
coverage_id: 89-15:D5
note: SUMMARY verification kind is outside the gsd-core vocabulary (command/manual), so classify-coverage reported validation_failed

### 54. 89-15:D6 The oracle cases that drove the deleted handler are retired with their…
expected: The oracle cases that drove the deleted handler are retired with their goldens kept, and the Rust replay still compares them
result: pass
source: automated
coverage_id: 89-15:D6

### 55. 89-16:D1 markSteamNativeInstallStarted is the owner's markStarted resume op, aw…
expected: markSteamNativeInstallStarted is the owner's markStarted resume op, awaited before downloadSteamDepots starts and after nativeInstallsInFlight is registered; the breadcrumb is on disk (Immediate in Rust) before the download
result: pass
source: automated
coverage_id: 89-16:D1

### 56. 89-16:D2 Every shim resolves only after its reply is in the mirror: an older re…
expected: Every shim resolves only after its reply is in the mirror: an older rev does not regress a newer entry, an owner with no entry removes nothing newer, a Rust rejection propagates and a malformed reply is logged and not applied
result: pass
source: automated
coverage_id: 89-16:D2

### 57. 89-16:D3 The install and resume writers (forceUninstall, markBridgeGameInstalle…
expected: The install and resume writers (forceUninstall, markBridgeGameInstalled/Uninstalled, pollUninstallOnce, the three breadcrumb writers, resumeInterruptedSteamInstall's clear) all call the owner; none of twelve converted modules writes steamLibraryStore or the mirror's set/delete/clear
result: pass — automated re-run 2026-11-30: jest steamLibPortComplete pass; write-ban git grep returns no line
source: automated-rerun
coverage_id: 89-16:D3
note: SUMMARY verification kind is outside the gsd-core vocabulary (command/manual), so classify-coverage reported validation_failed

### 58. 89-16:D4 Each shim is a steamLibShimSchedule row (deletedBy 90) with its channe…
expected: Each shim is a steamLibShimSchedule row (deletedBy 90) with its channel and exact callers; the resume oracle is deleted, the write_sites and persist cases the shims replaced are retired with their goldens kept for the Rust replays
result: pass — automated re-run 2026-11-30: jest steamLibShimSchedule pass; the two oracles it cites were later deleted by 89-19 (4f161bc43), goldens kept
source: automated-rerun
coverage_id: 89-16:D4
note: SUMMARY verification kind is outside the gsd-core vocabulary (command/manual), so classify-coverage reported validation_failed

### 59. 89-17:D1 A Refresh result reaches the library only through the owner: the entri…
expected: A Refresh result reaches the library only through the owner: the entries and the time go to steamlib_apply_refresh in one call, the reply is the mirror's frame, the TS re-reads no install state and overlays nothing, and it writes neither the library nor the sync store
result: pass
source: automated
coverage_id: 89-17:D1

### 60. 89-17:D2 The reconcile shim sends the roots, the bridge allowlist and the in-fl…
expected: The reconcile shim sends the roots, the bridge allowlist and the in-flight installs, makes one call per bridge root scoped to its titles, merges the outcomes, and bounds a boot pass at 12 s with no timer left behind
result: pass
source: automated
coverage_id: 89-17:D2

### 61. 89-17:D3 init() is one boot reconcile through the owner and writes neither stor…
expected: init() is one boot reconcile through the owner and writes neither store; focus and restore-local are the same call; the arch check runs for a native install the owner flipped with no live poll and not for one with a poll
result: pass
source: automated
coverage_id: 89-17:D3

### 62. 89-17:D4 No non-test Steam module writes the library or its stores except the t…
expected: No non-test Steam module writes the library or its stores except the two Mac arch modules 89-19 converts; the overlay helpers, the local-library module, the art migration and three oracles are deleted with their goldens kept
result: pass — automated re-run 2026-11-30: jest steamLibPortComplete pass; write-ban git grep outside macArch/macArchKnownFix/stores returns no line (rc 1)
source: automated-rerun
coverage_id: 89-17:D4
note: SUMMARY verification kind is outside the gsd-core vocabulary (command/manual), so classify-coverage reported validation_failed

### 63. 89-17:D5 What a reconcile does per root, source and precedence stays pinned by…
expected: What a reconcile does per root, source and precedence stays pinned by the owner's goldens; a live run of boot, focus and a per-game bridge bottle on a Mac is not done (the no-live-run window, D-14)
result: skipped
reason: "Deferred to the Phase 90.2 live gate (D-14); operator chose defer at UAT 2026-11-30"
coverage_id: 89-17:D5

### 64. 89-18:D1 A native install registered in TS sends a Begin token and its End or A…
expected: A native install registered in TS sends a Begin token and its End or Aborted with the same token, fire and forget after the synchronous register; the install poll reads the flag from the owner through the sink on every tick; the push channel is gone
result: pass
source: automated
coverage_id: 89-18:D1

### 65. 89-18:D2 bridgeFailedThisSession is the owner's: mark and clear are awaited, th…
expected: bridgeFailedThisSession is the owner's: mark and clear are awaited, the app's flag is in the mirror when they resolve, the two readers read mirror.bridgeFailedHas, the Set is gone, and a whole-set frame crossing a reply cannot undo it
result: pass — automated re-run 2026-11-30: jest sessionShims, SteamLibraryMirror, gameSessionState, games pass; bridgeFailedThisSession grep returns no line (rc 1)
source: automated-rerun
coverage_id: 89-18:D2
note: SUMMARY verification kind is outside the gsd-core vocabulary (command/manual), so classify-coverage reported validation_failed

### 66. 89-18:D3 Both session shims are schedule rows deletedBy 90 (a push-shim and an…
expected: Both session shims are schedule rows deletedBy 90 (a push-shim and an apply-shim over callAndApplyFlag, with planted fixtures); steamLibPortComplete lists the session oracle as deleted and forbids MirroredInFlightMap, RUST_STEAMPOLL_NATIVE_IN_FLIGHT and steampoll_native_in_flight
result: pass
source: automated
coverage_id: 89-18:D3

### 67. 89-18:D4 What the owner does with a token (any delivery order, a stale token, a…
expected: What the owner does with a token (any delivery order, a stale token, an End before its Begin) is the Rust goldens' (golden/session, 89-10); a live Mac run of a native install, a stop and a bridge failure is not done (the no-live-run window, D-14)
result: skipped
reason: "Deferred to the Phase 90.2 live gate (D-14); operator chose defer at UAT 2026-11-30"
coverage_id: 89-18:D4

### 68. 89-19:D1 A detection pass sends one steamlibUpdateObserve per app and getLastKn…
expected: A detection pass sends one steamlibUpdateObserve per app and getLastKnownSteamUpdateState returns the reply's state as soon as the pass resolves; the owner names which apps the one batched PICS call carries; a PICS answer, timeout, failure and missing client reach the owner as answer, timeout, failed and failed
result: pass
source: automated
coverage_id: 89-19:D1

### 69. 89-19:D2 Invalidation and the size estimate are shims whose reply is applied to…
expected: Invalidation and the size estimate are shims whose reply is applied to the mirror before they resolve; a rejection is swallowed by the two wrappers and applies nothing
result: pass
source: automated
coverage_id: 89-19:D2

### 70. 89-19:D3 verifyMacArchGroundTruth is check, probe, verdict, never prompts and n…
expected: verifyMacArchGroundTruth is check, probe, verdict, never prompts and never writes the stores; the seed sends saysMac32 and the verified-disagreement warning stays TS and sends nothing; the routing reads what the owner stored
result: pass
source: automated
coverage_id: 89-19:D3

### 71. 89-19:D4 Each update shim and steamlibMacArch is a steamLibShimSchedule row del…
expected: Each update shim and steamlibMacArch is a steamLibShimSchedule row deletedBy 90 in its shape; no non-test file under src/ writes the Steam library or its stores; the three oracles stay deleted and their golden slices stay
result: pass
source: automated
coverage_id: 89-19:D4

### 72. 89-19:D5 The update badge, the Mac arch routing and the single i386 prompt in a…
expected: The update badge, the Mac arch routing and the single i386 prompt in a live app
result: skipped
reason: "Deferred to the Phase 90.2 live gate (D-14); operator chose defer at UAT 2026-11-30"
coverage_id: 89-19:D5

### 73. 89-20:D1 No non-test backend code names steamLibraryStore or steamSyncStore; ge…
expected: No non-test backend code names steamLibraryStore or steamSyncStore; getListOfGames, getGameInfo, findGameInfo, getSteamSyncedAt and Humble's gate read the library mirror; the two rows stay in storeTable.json
result: pass
source: automated
coverage_id: 89-20:D1

### 74. 89-20:D2 SteamLibraryMirror has no writer besides applyFrame, applySnapshot and…
expected: SteamLibraryMirror has no writer besides applyFrame, applySnapshot and applyReply, proven by the compiler; steamLibPortComplete forbids the two store names in src/backend
result: pass
source: automated
coverage_id: 89-20:D2

### 75. 89-20:D3 A write the Rust owner makes to steam_metadata is what the TS seedMacA…
expected: A write the Rust owner makes to steam_metadata is what the TS seedMacArchFromKnownFix reads next (the 89-19 hazard)
result: pass
source: automated
coverage_id: 89-20:D3

### 76. 89-20:D4 82-STATE-OWNERSHIP.md and storeMirrorSchedule.test.ts agree on every P…
expected: 82-STATE-OWNERSHIP.md and storeMirrorSchedule.test.ts agree on every Phase 89 change, and the A11 line is out of STATE.md
result: pass
source: automated
coverage_id: 89-20:D4

### 77. 89-20:D5 The sidecar behaves correctly in a live app with the stores gone (firs…
expected: The sidecar behaves correctly in a live app with the stores gone (first library paint, Steam sync stamp, Humble ownership gate)
result: skipped
reason: "Deferred to the Phase 90.2 live gate (D-14); operator chose defer at UAT 2026-11-30"
coverage_id: 89-20:D5

### 78. 89-21:D1 No TS state owner of a ported module can come back: every listed modul…
expected: No TS state owner of a ported module can come back: every listed module is deleted, a scheduled survivor, or a non-state Phase 90 helper, and the census fails on an unlisted file, a missing schedule row or a D-30 row whose deletedBy leaves 90
result: pass — automated re-run 2026-11-30: jest D-25 census in steamLibPortComplete pass; the one-time mutation probe was not repeated
source: automated-rerun
coverage_id: 89-21:D1
note: SUMMARY verification kind is outside the gsd-core vocabulary (command/manual), so classify-coverage reported validation_failed

### 79. 89-21:D2 The design records say what Rust owns and what Phase 90 plugs into, th…
expected: The design records say what Rust owns and what Phase 90 plugs into, the README names gamelib-steamlib, and ROADMAP SC1 and SC4 name D-31 and D-30
result: pass
source: automated
coverage_id: 89-21:D2

### 80. 89-21:D3 Every D-20 candidate of 89-01, 89-04, 89-05 and 89-06 maps to a todo o…
expected: Every D-20 candidate of 89-01, 89-04, 89-05 and 89-06 maps to a todo or a golden delta
result: pass
source: automated
coverage_id: 89-21:D3

### 81. 89-21:D4 Phase 89 closes on goldens and three-OS CI: no 89-HUMAN-UAT.md, gameli…
expected: Phase 89 closes on goldens and three-OS CI: no 89-HUMAN-UAT.md, gamelib-steamlib in the rust-test.yml crate list, clippy clean for the host, x86_64-pc-windows-gnu and x86_64-unknown-linux-gnu
result: pass
source: automated
coverage_id: 89-21:D4

### 82. 89-21:D5 The converted Steam stack behaves correctly in a live app
expected: The converted Steam stack behaves correctly in a live app
result: skipped
reason: "Deferred to the Phase 90.2 live gate (D-14); operator chose defer at UAT 2026-11-30"
coverage_id: 89-21:D5

## Summary

total: 82
passed: 75
issues: 0
pending: 0
skipped: 7
blocked: 0

## Gaps

[none]
