---
status: resolved
trigger: "resumed-bridge-install-no-toast: A bridge install resumed after a quit during 'Finishing install' completes with exactly one 'Installation Finished' toast — but in live UAT no toast appeared."
created: 2026-12-09T20:30:00Z
updated: 2026-12-09T08:08:22.000Z
goal: find_root_cause_only
bug_class: Bohrbug (deterministic environment condition, not a race)
---

## Current Focus

hypothesis: CONFIRMED — the resume path emitted exactly one "Installation Finished" OS notification (same as the fresh install); macOS did not present it as a banner. Not a code defect in the resume path.
test: compared macOS usernoted/NotificationCenter unified-log records for the fresh-install finish (19:40:22) and the resume finish (19:54:54)
expecting: n/a — diagnosis complete
next_action: return ROOT CAUSE FOUND to the caller (no fix in this mode)

## Symptoms

expected: After a bridge install is resumed (tile "Resume install"), it completes and the user sees exactly one "Installation Finished" toast, same as a fresh bridge install.
actual: Portal (appId 400), Steam bridge install on macOS, 95.2 code. Fresh install toasted (pass). Reinstall cancelled mid-download; install again, Cmd+Q during 'Finishing install' -> no toast, exit 81 ms, "bridge install finishes settled on sidecar EOF: 0". After restart tile 'cancelled'/'Resume install'. Resume completed (shim placed, ACF StateFlags 4, library installed) but NO toast.
errors: resume log: IPC_INVALID_ARGS channel=steamInstallProgress (x2, then a third with status), steambridge_install: answered, steambridge_install_finish: answered
reproduction: Start bridge install, Cmd+Q during 'Finishing install', relaunch, click 'Resume install', let finish.
started: Live UAT 2026-12-09 on phase/95.2 code

## Eliminated

- hypothesis: (a) the resume path skips the owed finish / Rust answers without owing it / finish answers sent:false
  evidence: the resume ran the identical Rust flow as the fresh install (app log 19:54:52-54: depot completed acf=4, "steambridge_install: shim coverage miss ... placed anyway", the same three IPC_INVALID_ARGS frames, "Finished Installation of 400"). No "the owed install finish was not confirmed" warning (the driver logs it when finish answers sent:false after a done result; grep count 0). And macOS records exactly one notification from gamelib-shell (pid 66075) at 19:54:54.67, 1.7 s after the depot's 19:54:52 completion.
  timestamp: 2026-12-09T21:00:00Z
- hypothesis: (b) toast suppressed because the game is a resume / previously installed
  evidence: no such condition exists in finish.rs (`finish()` sends unconditionally when a record is owed) or in install_once.rs (a Bridge-source poll never toasts: installer_owns_completion). The one notification at 19:54:54 is the finish's.
  timestamp: 2026-12-09T21:00:00Z
- hypothesis: (c) the cancelled-state record left by the quit changes how the finish is reported
  evidence: the quit did not interrupt a finish at all. It cancelled the DEPOT (depot-rust outcome status=cancelled acf=1026, bytes=2592051392 of 2597797600, at 19:47:41), so the op never reached placement/redist/owe(); "bridge install finishes settled on sidecar EOF: 0" is the correct count. The tile's 'cancelled'/'Resume install' came from the download manager's abort path (TS notify "Installation Canceled" at 19:47:41). The resume then ran the full flow from the depot step (re-downloaded 7,777,120 bytes) and owed/sent its finish normally.
  timestamp: 2026-12-09T21:00:00Z
- hypothesis: the IPC_INVALID_ARGS frames suppress the toast
  evidence: they are the `bus()` copy of `gameStatusUpdate` frames sent to the sidecar's stall-watchdog listener; the OS notification is a separate Rust call (ShellInstallNotifier -> show_translated_notification -> show_notification) that does not pass through the sidecar. The fresh install had the identical three warnings.
  timestamp: 2026-12-09T21:00:00Z

## Evidence

- timestamp: 2026-12-09T20:30:00Z
  checked: resume session Tauri stdout log (bfgcqr0dl.output) lines ~120-167
  found: poll "install polling complete ... badge flipped to installed" printed BEFORE steambridge_install answered (fresh session printed it after finish). Poller started as source native, switched to bridge.
  implication: ordering differs but a Bridge-source poller never toasts (install_once.rs:447 installer_owns_completion = source == Bridge; effects.rs:170 Notify only when !installer_owns_completion). Not the cause.
- timestamp: 2026-12-09T20:40:00Z
  checked: emitters of "Installation Finished"
  found: (1) gamelib-steambridge install/finish.rs `finish()` -> ctx.notifier.notify(title, "notify.install.finished", "Installation Finished"), ShellInstallNotifier in src-tauri/src/steambridge_dispatch.rs:169-206, via show_translated_notification -> show_notification (notification_show.rs); (2) gamelib-steampoll effects.rs:170 (non-bridge installs only); (3) TS downloadqueue.ts:704 suppressed for Steam (installManagedExternally).
  implication: a bridge install's one toast is finish()'s. It logs nothing on success; on failure it prints "[shell] steampoll notify failed" (absent from the resume log).
- timestamp: 2026-12-09T20:50:00Z
  checked: app log ~/Library/Logs/GameLib/gamelib.log.old around the quit (19:47:39-41)
  found: depot job status=cancelled acf=1026 bytes=2592051392 (fresh total was 2597797600); "Installation of 400 aborted!"; TS notify("Portal") handed to tauri-plugin-notification; then exit. No placement/redist lines after 19:45.
  implication: the quit hit the depot at ~99.8%, not 'Finishing install'. The UI shows 100%/processing while the last chunks finish. The quit-settles-an-owed-finish path (UAT test 2 second half) was NOT exercised by this run.
- timestamp: 2026-12-09T20:55:00Z
  checked: app log gamelib.log (resume session) 19:54:38-54
  found: queued 19:54:38; depot completed 19:54:52 (acf=4, bytes=7777120); shim placed 19:54:53; three IPC_INVALID_ARGS; "Finished Installation of 400" 19:54:54. No "owed install finish was not confirmed", no TS notify() line (consistent with DM suppressing for Steam).
  implication: the Rust flow reached owe() and the driver's finish call ran with sent:true (otherwise the not-confirmed warning would be present).
- timestamp: 2026-12-09T21:00:00Z
  checked: macOS unified log, `/usr/bin/log show --info`, process usernoted / NotificationCenter, 19:54:54 and 19:40:22
  found: both finishes produced exactly one notification from `.../src-tauri/target/debug/gamelib-shell`, attributed to com.apple.Terminal (dev builds use the tauri-plugin-notification path, notification_backend.rs: is_dev -> Plugin). BOTH were handled identically: "Delivering ... effectiveStyle: none, hasSound: false, shouldPresent: false", record alertStyle:"none", UNNotificationSettings authorizationStatus: Denied (alertSetting Enabled, alertStyle Banner), NotificationCenter "addOrUpdate(record, present: false) ... Adding notification to storage". DND resolution interruptionSuppression: none (not Focus). All 13 Terminal-attributed notifications from 19:18 to 19:54 (the whole retained log) had shouldPresent: false.
  implication: the resume DID send its one notification; macOS stored it in Notification Center without a banner. The same silent handling applied to the fresh install at 19:40:22, so "toast seen" for the fresh install cannot be explained by a banner. Remaining difference: only the resume record has an extra NotificationCenter line "Ignoring <id> from com.apple.Terminal, not visible" (Notification Center panel state), nothing else.
- timestamp: 2026-12-09T21:05:00Z
  checked: secondary: IPC_INVALID_ARGS channel=steamInstallProgress
  found: flow.rs:144-151 `send_status` calls `ctx.frontend.emit(STATUS_CHANNEL, ...)` AND `ctx.frontend.bus(STATUS_CHANNEL="gameStatusUpdate", payload)`. `ShellFrontend::bus` (steaminstall_dispatch.rs:104-109) wraps it as `{event:"gameStatusUpdate", payload}` on the sidecar frame `steamInstallProgress`. The sidecar schema (sidecarInternal.ts:196-217) is strict: event must match ^progressUpdate-N$, status in [installing, repairing], progress required, no extra keys. So the two `installing`+`context:'finishing'` frames fail (event invalid_format, progress missing, `context` unrecognized_keys) and the `done` frame fails (event invalid_format, status not in enum, progress missing) — exactly the three logged warnings. installProgressFrames.ts documents "Only progressUpdate-* is framed: nothing on the bus consumes gameStatusUpdate (90.1-RESEARCH A4)".
  implication: separate defect: the 95.2 flow's bus() of gameStatusUpdate violates the 90.1-20 contract. Effect is a WARNING x3 per install and the sidecar bus never seeing Rust-sent gameStatusUpdate frames. Unrelated to the toast. A fourth variant at the cancel (19:43:13: paths=0.payload.status,0.payload.progress.downSpeed,0.payload.progress.diskSpeed) is a `progressUpdate` frame with a non-enum status and no speeds, from the depot's ProgressMapper abort path — also dropped by the schema.

## Resolution

root_cause: The resumed install DID send its one "Installation Finished" notification (finish.rs `finish()` -> ShellInstallNotifier -> show_notification; macOS usernoted logs exactly one notification from gamelib-shell at 19:54:54.67). It was not displayed because of the dev-build delivery channel: under `tauri dev` the shell is not a bundle, so notifications go through tauri-plugin-notification attributed to com.apple.Terminal, whose notification settings are authorizationStatus Denied / effective alert style none; macOS stores such a notification in Notification Center without a banner (shouldPresent: false). The fresh install's notification at 19:40:22 was handled identically (also no banner), as were all 13 Terminal-attributed notifications that evening. So there is no resume-specific code defect: hypotheses (a), (b), (c) are all refuted. Two corrections to the report: (1) the Cmd+Q did not land in 'Finishing install' — it cancelled the depot at ~99.8% (acf=1026), so the quit-settles-owed-finish path was not exercised and UAT test 2's quit half is still untested live; (2) the sighting of a toast for the fresh install is not corroborated by macOS (no banner), most likely it was read from Notification Center. Secondary, unrelated: `send_status` bus() frames for gameStatusUpdate are rejected by the strict steamInstallProgress schema (3 warnings per install).
fix: (not applied - find_root_cause_only)
verification: (not applicable)
files_changed: []
