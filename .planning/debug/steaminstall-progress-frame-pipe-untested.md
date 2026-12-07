---
status: diagnosed
trigger: "UAT 90.1 test 2 (gap G-90.1-2): a Rust Steam install longer than 8 min must not be stall-aborted; the steamInstallProgress frame must cross the live shell-to-sidecar pipe and re-arm the TS stall watchdog. User: 'um, shouldn't we run a test for this?' (no automated test crosses the pipe). goal: find_root_cause_only."
created: 2026-12-08T00:30:00Z
updated: 2026-12-08T01:10:00Z
---

## Current Focus

hypothesis: CONFIRMED (test gap, not a delivery defect). The wiring is correct end to end by static reading; the root cause of the UAT issue is that no test joins the two halves, and the only link between the Rust channel literal and the TS channel literal is a human-kept equality of two hand-written strings.
test: static trace of every hop (Rust const -> serde frame -> stdin line -> sidecar decoder -> validator -> listener registry -> listener -> appRuntime.events -> withStallTimeout), then a search for any existing test that crosses the same boundary.
expecting: n/a (diagnosis complete)
next_action: none (return ROOT CAUSE FOUND to the caller; plan-phase --gaps owns the fix)

reasoning_checkpoint:
  hypothesis: "G-90.1-2 is a coverage gap: delivery of steamInstallProgress is correct as written, but the Rust producer's channel literal and the TS consumer's channel literal are pinned by nothing in common, and no test decodes a Rust-shaped frame through the real sidecar transport into the stall watchdog."
  confirming_evidence:
    - "Every name, shape and key matches by direct reading (listed in Evidence)."
    - "grep of src-tauri for steamInstallProgress finds the literal only at steaminstall_dispatch.rs:42 (const) and a doc comment at :1221; PROGRESS_FRAME is asserted equal to the string nowhere, unlike SIGN_IN_FRAME (steamsvc_dispatch.rs:1900, itself a Rust-only tautology)."
    - "The TS tests hard-code the literal ('steamInstallProgress', installProgressFrames.test.ts:22) and call the listener directly (listeners.get(CHANNEL)?.({}, ...args), :63-65); none goes through sidecarRpc dispatchSend."
    - "Only one test file in the repo feeds a kind:'send' frame through the real transport: steamFocusRefreshWire.test.ts (grep of kind: 'send' in tests)."
  falsification_test: "A real kind:'send' line carrying the Rust frame shape, written to createTestSidecarRpc().start(PassThrough, PassThrough, ipc) with registerSteamInstallProgressListener on the same ipc, fails to emit progressUpdate-70 on the bus. Not run (diagnose-only); static reading predicts it passes."
  fix_rationale: "n/a (diagnose-only). Direction: add the missing wire-contract test, not a code change."
  blind_spots: "Not executed: no test run, no live install over 8 min. appRuntime identity between handlers.ts (deps.services.appRuntime) and the download manager's deps was read as one per-boot object (bootstrap.ts:1668 assigns state.services.appRuntime once; :684 and :2565 read it) but not run. Real stdin pipe buffering / write_line behaviour under a full pipe was not examined (a blocked write would stall the install thread, not mis-deliver)."
  candidate_causes:
    - "[code] a channel-name or envelope mismatch between Rust producer and TS consumer: RULED OUT by static reading (names equal, envelope equal, appName keying equal)."
    - "[test/process] no test spans the boundary; the two literals are independent hand-written strings with no shared source (CONFIRMED root cause of the gap)."
    - "[environment] the sidecar not yet spawned when a frame is sent (sidecar_state() is None) so the frame is dropped: by design (steaminstall_dispatch.rs:79-80, engine_dispatch.rs:190-192), costs one watchdog tick, and cannot persist across an 8 min install."
  and_gate: "no. The 8-min abort needs delivery to fail for the whole install, which needs a persistent mismatch (name/shape). There is no second contributing condition in the current tree; the gap is a single missing test."

## Symptoms

expected: A native Steam install that runs past 8 minutes keeps going with no stall abort; the watchdog keeps re-arming from the steamInstallProgress frame over the live shell-to-sidecar pipe, and an automated test proves the delivery.
actual: User reported "um, shouldn't we run a test for this?" and logged it as an issue. Per 90.1-VERIFICATION.md (behavior_unverified_items[0], truth 12): each half is tested alone (golden_progress, steaminstall_dispatch tests, installProgressFrames.test.ts); no test sends the frame from engine_dispatch::send_frame_to_sidecar through to the sidecar's ipc.on listener.
errors: none reported
reproduction: UAT test 2 (90.1-UAT.md)
started: discovered during UAT 2026-12-08

## Eliminated

- hypothesis: the channel name differs between Rust and TS
  evidence: Rust `PROGRESS_FRAME = "steamInstallProgress"` (steaminstall_dispatch.rs:42); TS key `steamInstallProgress` in sidecarInternalSendArgs (sidecarInternal.ts:441), sidecarInternalCallers (:465), and ipc.on('steamInstallProgress', ...) (installProgressFrames.ts:37). Identical.
  timestamp: 2026-12-08T00:45:00Z
- hypothesis: the envelope Rust writes is not what the sidecar's decoder dispatches to ipc.on
  evidence: Rust SidecarRpcRequest {id, kind:"send", channel, args} (main.rs:565-570), built in engine_dispatch.rs:193-198, serialised by shell_state.rs:224-233 as one newline-terminated JSON line. Sidecar handleFrame (sidecarRpc.ts:680-741) passes isValidRequest (:432-443: string id, kind 'send', string channel, array args), then dispatchSend (:653-678) -> listener(undefined, ...request.args).
  timestamp: 2026-12-08T00:50:00Z
- hypothesis: the inbound validator rejects the frame
  evidence: validateInbound (ipcValidation.ts:49-80) looks the channel up in channelSchemas; channelSchemas.ts:92-94 registers sidecarInternalSendArgs as 'send' entries, so steamInstallProgress has the z.tuple([steamInstallProgress]) schema (sidecarInternal.ts:209-217, 441). The Rust payload keys (progress.rs:280-291: appName, runner, status, progress{percent, bytes, downSpeed, diskSpeed, eta}) are exactly the strict schema's keys (sidecarInternal.ts:197-208); the frame {event, payload} (steaminstall_dispatch.rs:75-77) matches the strict envelope; event `progressUpdate-<appName>` (progress.rs:49-52) satisfies the regex and the refine (sidecarInternal.ts:211, 214-217). The Rust test steaminstall_dispatch_progress_frame_carries_the_schema_shape (steaminstall_dispatch.rs:1225-1290) pins the keys.
  timestamp: 2026-12-08T00:55:00Z
- hypothesis: the listener emits on a different bus or key than the watchdog listens on
  evidence: listener emits `progressUpdate-${payload.appName}` on deps().appRuntime.events (installProgressFrames.ts:35); watchdog subscribes `progressUpdate-${appName}` on deps.appRuntime.events (installStallWatchdog.ts:84-85 eventName, :199 .on). appName is the Steam app id string on both sides (Rust ProgressMapper::new(job.app_id(), "steam", ...), job.rs:782-788). Same per-boot appRuntime (bootstrap.ts:1668).
  timestamp: 2026-12-08T01:00:00Z
- hypothesis: the listener is not registered in the real sidecar
  evidence: handlers.ts:418-420 `registerSteamInstallProgressListener(ipc, () => ({ appRuntime: deps.services.appRuntime }))`, with `ipc = deps.services.host.ipc` (handlers.ts:151), the registry dispatchSend reads. (The VERIFICATION report cites handlers.ts:442; the line is now 418.)
  timestamp: 2026-12-08T01:00:00Z

## Evidence

- timestamp: 2026-12-08T00:40:00Z
  checked: Rust producer path
  found: ProgressMapper::on_progress (progress.rs:213-295) calls frontend.bus(progressUpdate-<app>, payload) on each throttled emit. ShellFrontend::bus (steaminstall_dispatch.rs:94-99) calls engine_dispatch::send_frame_to_sidecar(PROGRESS_FRAME, vec![progress_frame_payload(event, payload)]). send_frame_to_sidecar (engine_dispatch.rs:189-200) returns silently when store_dispatch::sidecar_state() is None (:190-192), else writes the frame (:199) and ignores a dead pipe.
  implication: producer is wired and fire-and-forget; a pre-spawn frame is dropped by design.
- timestamp: 2026-12-08T00:48:00Z
  checked: sidecar transport and listener
  found: see Eliminated entries 2, 3 and 5. The listener (installProgressFrames.ts:30-37) re-validates with the same strict schema, then emits once per frame. The watchdog (installStallWatchdog.ts:158-171) re-arms on percent increase or a changed bytes string; the mapper's bytes label is format_file_size(done_bytes) (progress.rs:286), which changes on every emit.
  implication: a long install keeps re-arming as long as frames arrive; delivery as written is correct.
- timestamp: 2026-12-08T01:02:00Z
  checked: which tests cross which hops
  found: Rust: steaminstall_dispatch_progress_frame_carries_the_schema_shape (steaminstall_dispatch.rs:1225) checks the frame's keys against a hand-copied list, not against the TS schema; golden_progress checks one bus event per progressUpdate. TS: installProgressFrames.test.ts calls the registered listener directly (:63-65) and drives a real withStallTimeout with fake timers over the INSTALL_NO_PROGRESS_TIMEOUT_MS window (:141-175); sidecarInternal.test.ts (:61-83, :438) checks the schema against a TS-authored fixture. Nothing reads the Rust const, nothing runs the Rust-shaped frame through sidecarRpc, nothing links the two literals.
  implication: the gap in G-90.1-2 is real: a rename of PROGRESS_FRAME or of the TS key compiles, typechecks, lints and tests green on both sides, and every Rust install >8 min would then abort. Same silent-send-channel hazard that steamFocusRefreshWire.test.ts documents (its header).
- timestamp: 2026-12-08T01:05:00Z
  checked: existing cross-pipe patterns (what to copy)
  found: src/backend/sidecar/__tests__/steamFocusRefreshWire.test.ts is the only test feeding kind:'send' lines to the real transport. T-A pins the Rust literal against the TS constant by reading the Rust source with comments stripped (readTauriShellProductionFile + stripSourceComments); T-B pins the producer block (source-text assertions); T-C/T-D start createTestSidecarRpc() on PassThrough streams with a real createIpcRegistry(), write `{"id","kind":"send","channel","args"}\n` lines and assert the consumer ran once. storeEmbedWireContract.test.ts is the sibling pattern (sidecar-to-Rust direction). The other Rust-originated send frames (steamSignInChanged signInFrames.test.ts, humbleSignInChanged humbleSignIn.test.ts, legendaryProgress flows.shims.test.ts, steamLibraryChanged/steamMacArchVerdict oneWayFrames.test.ts, SteamLibraryMirror.test.ts) all call the listener directly: none crosses the transport, so steamInstallProgress is not an outlier; it is the first such channel whose silent failure has a user-visible 8-min abort.
  implication: copy steamFocusRefreshWire's shape for this channel; do not copy the other frame tests (they are halves).
- timestamp: 2026-12-08T01:08:00Z
  checked: Rust-spawns-real-sidecar seam and CI
  found: no Rust test spawns the sidecar (sidecar.rs:129-130 states a live spawn cannot be driven from a #[test]). meta/sidecarStartupSmoke.cjs (pnpm smoke:sidecar, test.yml:57, ubuntu) boots the real bundle but sends no install frame and deliberately inherits the real HOME. rust-test.yml (three-OS) builds the SEA sidecar for real at :117-119 and then the 'Placeholder for externalBin' step (:199-221) overwrites src-tauri/binaries/gamelib-sidecar-<triple> with a 2-line sh stub, so cargo test never runs a real sidecar; the file's own comments (:105-119 vs :167-196) disagree on which is intended (observed, not investigated).
  implication: a process-spawning cross-pipe test is the expensive seam (needs a built sidecar, fake HOME per Skill gamelib-conventions, and the rust-test.yml ambiguity resolved); the jest wire test over the real transport reaches the same decoder and listener registry at ~zero cost and runs in ubuntu jest CI (test.yml:43 `pnpm test:ci`).

## Resolution

root_cause: "No test crosses the shell-to-sidecar boundary for the steamInstallProgress frame, and nothing ties the Rust channel literal (steaminstall_dispatch.rs:42 PROGRESS_FRAME) to the TS channel key (sidecarInternal.ts:441 / installProgressFrames.ts:37). Delivery is correct by static reading, so this is a verification gap, not a defect: each half's test is written against its own hand-authored copy of the contract (Rust asserts a hand-copied key list at steaminstall_dispatch.rs:1270-1281; TS calls the listener directly at installProgressFrames.test.ts:63-65 and the schema is checked against a TS-authored fixture at sidecarInternal.test.ts:61-83). A one-sided rename or envelope change would pass every existing test and silently starve the stall watchdog, aborting every Rust install longer than INSTALL_NO_PROGRESS_TIMEOUT_MS (8 min)."
fix: ""
verification: ""
files_changed: []
