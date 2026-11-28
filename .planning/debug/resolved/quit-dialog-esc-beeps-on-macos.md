---
status: resolved
trigger: "quit dialog Esc beeps on macOS and does not cancel"
created: 2026-11-29
updated: 2026-11-29
---

# Debug: quit dialog Esc beeps on macOS and does not cancel

## Symptoms

- expected: On macOS, quitting GameLib (Cmd+Q) with a game running shows the pending-operations dialog; pressing Esc acts as No (cancelId 0): the dialog closes, GameLib and the game keep running.
- actual: Pressing Esc makes the system beep and nothing happens; the dialog stays open and does not act as No. Clicking No works; clicking Yes works (kills the game tree, exit finishes in 51 ms).
- error: none logged; the system alert beep is the only signal (macOS beeps when a key event is not handled by any responder).
- timeline: found in 88-HUMAN-UAT item 2 on the signed v0.14.0 build (launch 3, Cmd+Q 2 at 2026-11-28 18:29:22Z), filed as R88F1. Unknown whether Esc ever worked on the Tauri shell; under Electron, dialog.showMessageBox honoured cancelId for Esc.
- repro: signed build from /Applications, launch any game (SOMA via legendary used), press Cmd+Q, at the "There are pending operations, are you sure?" dialog press Esc.
- related: R88F3 (dialog text is generic) is a separate finding, out of scope here.
- source: .planning/phases/88-launch-pipeline/88-HUMAN-UAT.md item 2 result.

## Current Focus

status_note: RESOLVED. Root cause confirmed by source + prior incident; the operator's live Esc check on the fixed build passed (Esc closes the dialog, Yes kills and exits). Empirical Esc injection by the agent was blocked (osascript key code 53 -> error 1002, no Accessibility permission, not granted by the agent), so the human check was the falsification test.
bug_class: Bohrbug (deterministic on every Esc press on the two-button macOS path)
reasoning_checkpoint:
  hypothesis: "Esc beeps on the quit dialog because rpc_dialog_message sends a two-button box on macOS to rfd 0.16.0's parentless path, an out-of-process CFUserNotificationDisplayAlert whose Esc binding exists only for a Cancel-titled button, not for the custom labels No/Yes; only the three-button box was moved to an in-process NSAlert with a scoped Esc monitor (74-26)."
  confirming_evidence:
    - "quitHandler.ts sends exactly buttons [No, Yes], cancelId 0 -> a two-button box (src/backend/quitHandler.ts:54-71)."
    - "dialogs.rs:274-292: the macOS NSAlert branch is gated on `if let Some(l2) = &label2` (three labels only); two labels fall through to rfd AsyncMessageDialog OkCancelCustom with no parent."
    - "rfd-0.16.0 macos/message_dialog.rs: show_async with parent None -> utils::async_pop_dialog -> thread::spawn + CFUserNotificationDisplayAlert (macos/utils/user_alert.rs); default/alternate titles are the custom labels, so no button is titled Cancel."
    - "Identical symptom (Esc beeps, box stays open) observed live on the three-button box in 74-UAT item 16 step 3; the NSAlert + local Esc monitor fix was live-verified in item 20 (Esc closes with no beep, Return still works) on this operator's machine/keyboard."
  falsification_test: "After the fix, Esc on the live quit dialog must close it with no beep and GameLib + the game must keep running (response = cancelId 0). If Esc still beeps with the in-process NSAlert, the hypothesis (and the fix) is wrong."
  fix_rationale: "Show every macOS custom-label confirm (two OR three buttons) through the existing in-process NSAlert + scoped Esc monitor so a bare Esc is a dismissal (null), which the TS host already maps to the caller's cancelId (quit: 0 = No). This changes the path that lacks the key handling instead of masking the symptom (e.g. relabelling the safe button Cancel, which would fix only this one dialog and leave every other two-button box beeping)."
  blind_spots: "Cannot press Esc here (Accessibility permission). NSAlert runModal from an app that is not active (Dock/tray Quit while another app is frontmost) was not exercised; rfd's own parented NSAlert path does not activate the app either, and the existing three-button path ships the same way. Windows/Linux rfd path is left byte-identical and cannot be compiled here."
  candidate_causes:
    - "code: two-button macOS path never reaches the NSAlert + Esc monitor (CONFIRMED)"
    - "environment: Esc keystrokes are swallowed on the operator's machine (IME / global shortcut / keyboard) -> ELIMINATED, the same operator's Esc closed the NSAlert-based launch prompt in 74-UAT item 20"
    - "code (TS): host maps a dismissal wrongly so Esc 'does nothing' -> ELIMINATED, Esc never reaches a dismissal (the box stays open, i.e. no result at all); host/dialogs.ts + dialogs.test.ts map null to cancelId"
    - "config/data: the labels (No/Yes) are what make CFUserNotification skip Esc -> CONTRIBUTING DETAIL of the same path, not independent"
  and_gate: "no -- one root cause (the path choice). Parentless + non-Cancel labels are properties of that one path, and leaving the path removes both; no second co-occurring cause is needed to produce the beep."
next_action: none -- resolved 2026-11-29 (operator confirmed the live Esc check on `pnpm tauri:dev`; fix commit 650b13dfd).

## Evidence

- timestamp: 2026-11-29
  checked: src/backend/quitHandler.ts handleExit
  found: showMessageBox({ buttons: [t('box.no'), t('box.yes')], cancelId: 0, ... }) -- exactly two buttons; index 0 = No (safe), index 1 = Yes (destructive).
  implication: the quit dialog is a 2-button box, not 3.
- timestamp: 2026-11-29
  checked: src/backend/host/dialogs.ts showMessageBox
  found: forwards { message, title, kind, buttons } to Rust RUST_DIALOG_MESSAGE; cancelId is NOT sent. A Rust result of null (dismissal) -> response = cancelId ?? last index; a number -> that index.
  implication: if Rust returns null on Esc, the TS side already yields cancelId 0 = No. The fix belongs entirely in Rust; no TS change needed.
- timestamp: 2026-11-29
  checked: src-tauri/src/dialogs.rs rpc_dialog_message lines 249-329
  found: for buttons.len() 2 or 3 it runs; the #[cfg(target_os = "macos")] NSAlert branch is gated by `if let Some(l2) = &label2` (three buttons only). A two-button box goes to rfd::AsyncMessageDialog::new()...set_buttons(OkCancelCustom(label0, label1)).show() on the main thread (no .set_parent).
  implication: the 2-button macOS path never gets the Esc monitor that 97c3ba4db (74-26) added for the 3-button path.
- timestamp: 2026-11-29
  checked: rfd-0.16.0 src/backend/macos/message_dialog.rs + utils/user_alert.rs
  found: AsyncMessageDialogImpl::show_async: parent.is_none() -> utils::async_pop_dialog -> thread::spawn + CFUserNotificationDisplayAlert (out of process); only the parented branch uses NSAlert. Custom labels are passed as default/alternate button titles; the Cancel response is returned only for the system cancel path.
  implication: the quit dialog is an out-of-process CFUserNotification; no in-process key monitor can see its key events and a "No"/"Yes" pair has no Esc-bound button -> beep.
- timestamp: 2026-11-29
  checked: .planning/milestones/v0.10-phases/74-steam-game-updates/74-UAT.md items 16 and 20; completed todo 2026-11-13-launch-prompt-esc-does-not-dismiss.md
  found: identical symptom (Esc beeps, box stays) on the three-button YesNoCancelCustom launch prompt, then fixed by 74-26 (NSAlert + scoped local Esc monitor) and live-verified in item 20 (Esc closed it, no beep, Return still works).
  implication: strong prior incident; the exact same root cause and the proven fix mechanism, only the two-button branch was missed.

- timestamp: 2026-11-29
  checked: empirical Esc injection against a CFUserNotificationDisplayAlert(No, Yes) built in the scratchpad (Swift, mirrors rfd's parentless call)
  found: the alert could be raised, but key injection (`osascript ... key code 53`) failed with "osascript is not allowed to send keystrokes (1002)" -- no Accessibility permission for the agent; not worked around.
  implication: the Esc behaviour of the CFUserNotification alert could not be observed directly in this session. The root cause rests on the rfd source plus the identical, live-observed 74-UAT item 16 incident; the live Esc check on the fixed build is the human step.
- timestamp: 2026-11-29
  checked: every two-button showMessageBox caller (quitHandler cancelId 0; protocol.ts install confirm cancelId 1 = No; protocol.ts launch confirm cancelId 0 = Don't launch; macArch.ts promptMac32WindowsReinstall cancelId 1 = Cancel; dialog.ts fallback with no cancelId = last index; Rust launch_dispatch ShellDialogs.ask = dismissal None) 
  found: each declares its own safe cancelId or treats a dismissal as None; Windows/Linux already return a dismissal for Esc through the same host mapping.
  implication: Esc now dismissing the box on macOS is the established contract for all of them; no caller needs a change.
- timestamp: 2026-11-29
  checked: tauriShellSource.test.ts Test 7 pins `addLocalMonitorForEventsMatchingMask_handler` in dialogs.rs at exactly 1
  found: the fix reuses the one existing monitor (the helper is generalised, not duplicated), so the pin stays green.
  implication: do not add a second monitor for the two-button case.

## Eliminated

- hypothesis: Esc keystrokes are swallowed on the operator's machine (IME / global shortcut / keyboard)
  evidence: the same operator, same machine, got Esc to close the in-process NSAlert launch prompt in 74-UAT item 20 (and item 21 on Hell Clock); only the out-of-process CFUserNotification box beeps.
  timestamp: 2026-11-29
- hypothesis: the TS host mishandles a dismissal so Esc "does nothing"
  evidence: Esc never produces a result on the beeping box (the box stays open); host/dialogs.ts maps null to cancelId and dialogs.test.ts:82 + quitHandler.test.ts:126 pin that, so the break is upstream of the mapping.
  timestamp: 2026-11-29

## Resolution

root_cause: rpc_dialog_message (src-tauri/src/dialogs.rs) gave the in-process NSAlert + scoped Esc monitor only to a THREE-button box on macOS (`if let Some(l2) = &label2`). The quit confirm is a TWO-button box (No, Yes; cancelId 0), so it fell through to rfd 0.16.0's parentless macOS path, an out-of-process CFUserNotificationDisplayAlert that binds Esc only to a button titled "Cancel". With custom labels No/Yes nothing handles Esc: the system beeps and the box stays open. Same mechanism as 74-UAT item 16 (three-button launch prompt), whose 74-26 fix missed the two-button branch.
fix: every macOS custom-label confirm (two or three buttons) is shown through show_button_alert_macos (the former show_three_button_alert_macos, generalised from `&[String; 3]` to `&[String]`), so a bare Esc stops the modal with NSModalResponseCancel, which alert_response_choice maps to None (a dismissal); the TS host maps that to the caller's cancelId (quit: 0 = No). The macOS and rfd paths are now cfg-split `let choice` blocks; the rfd block is the previous code moved verbatim (re-indented) and compiled only off macOS, so two_button_choice/three_button_choice carry `cfg_attr(target_os = "macos", allow(dead_code))`. Structural regression guard added in tauriShellSource.test.ts.
verification:
  oracle_type: specified (88-HUMAN-UAT item 2: Esc at the quit dialog acts as No, cancelId 0). The shipped regression guard is a structural source pin (implicit/derived-from-source), because the behaviour is an AppKit key event that no headless test can drive; the specified oracle is exercised only by the live check below.
  target_test: { result: pass, test: "src/backend/__tests__/tauriShellSource.test.ts: 'dialog_message: a custom-label box on macOS is an in-process NSAlert, never rfd (88-HUMAN-UAT item 2, R88F1)' (3 tests)", red_on_prefix: true, note: "run against `git show HEAD:src-tauri/src/dialogs.rs` swapped in: the shipped-source test FAILED; with the fix restored it passes" }
  mutation_check: { result: skipped, reason_if_skipped: "no Stryker configured in this repo (no stryker config, not in package.json), and the fix site is Rust. Substituted a hand mutation: the pre-fix source (NSAlert gated on `if let Some(l2)`, rfd reachable for two labels) is reported by the guard, and two synthetic mutants (macOS branch without the NSAlert; an rfd constructor before the non-macOS gate) are reported by the guard's own tests", mutant_killed: n/a }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, note: "net change re-routes two-label boxes on macOS to the existing NSAlert + Esc monitor; the only code no longer compiled on macOS is the rfd two-button block, which is the defect on that platform. The rfd block is otherwise moved verbatim (re-indented) and still compiled on Windows/Linux" }
  adjacent_tests: { result: pass, suites_run: ["cargo test -p gamelib-shell --bin gamelib-shell: 1065 passed, 0 failed, 2 ignored (includes alert_response_choice, is_bare_escape, two_button_choice, three_button_choice and the source-scanning tests that include_str! dialogs.rs)", "jest tauriShellSource.test.ts + host/__tests__/dialogs.test.ts + quitHandler.test.ts: 324 passed", "cargo check -p gamelib-shell (macOS) clean apart from the pre-existing store_embed dead_code warning", "cargo +1.99.1 clippy --workspace --all-targets + meta/clippyRatchet.cjs: PASS (darwin, toolchain 1.99.1), no ceiling moved", "rustfmt --check dialogs.rs, prettier --check, eslint and `tsc --noEmit` on the test file: clean", "non-macOS rfd block: compiled on macOS by temporarily forcing its cfg on (clean, only expected dead-code warnings for the NSAlert helpers); file restored byte-identical afterwards"] }
  revert_and_reconfirm: { result: partial, bug_returned_on_revert: "structural half only: reverting dialogs.rs to HEAD makes the guard fail", fixed_on_reapply: "structural half only: guard passes", note: "the behavioural half (Esc beeps before, closes after) needs a human key press: the agent has no Accessibility permission (osascript key code 53 -> error 1002) and did not work around it. The BEFORE state was observed live by the operator on signed v0.14.0 (R88F1)." }
  guardrail_verdict: accepted
  human_verification:
    result: confirmed fixed (operator, live on macOS under `pnpm tauri:dev`, 2026-11-29)
    step_4_esc: "pass -- Esc closes the dialog (falsification test: the NSAlert path would have beeped and stayed open if the hypothesis were wrong)"
    step_6_yes: "pass -- Yes kills the game tree and GameLib exits"
    step_3_dialog_look: "folder icon instead of the GameLib icon, text unchanged ('pending operations') -- expected: an unbundled `tauri dev` binary gets the generic app icon from NSAlert (the signed bundle shows the GameLib icon); the unchanged text is R88F3, out of scope"
    not_live_checked: "step 5 (Return = No: by code only, the first label is the NSAlert default) and step 7 (Dock Quit from an inactive app: the blind spot named in reasoning_checkpoint) were not reported by the operator and are NOT claimed"
    signed_build: "not re-run; 88-HUMAN-UAT item 2 is intentionally not scored here"
files_changed:
  - src-tauri/src/dialogs.rs
  - src/backend/__tests__/tauriShellSource.test.ts
fix_commit: 650b13dfd
