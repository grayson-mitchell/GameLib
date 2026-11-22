---
status: diagnosed
trigger: "mac-app-shortcut-remove-desktop-prompt: Turning off the macOS Applications shortcut switch removes the shortcut without a macOS prompt for Desktop folder access (expected). Actual: macOS TCC prompt for Desktop access, approved, then OS toast 'application shortcut removed'."
created: 2026-11-22
updated: 2026-11-22
goal: find_root_cause_only
---

## Current Focus

hypothesis: CONFIRMED (with one inferred link, see Evidence 9). The macOS shortcut switch is the same add/remove channel as the global "Add desktop shortcuts automatically" setting. On macOS that setting (the operator has it ON) makes add write, and remove delete, a ~/Desktop/<title>.app symlink next to the ~/Applications bundle. The installed /Applications/GameLib.app (com.gamelib.shell) had never been granted Desktop access, so the first Desktop-modifying operation in removeShortcuts raised the kTCCServiceSystemPolicyDesktopFolder prompt.
test: unified-log TCC attribution + code trace + config + git history
expecting: n/a (diagnose only)
next_action: return ROOT CAUSE FOUND to caller; no source edits, no commits (diagnose-only)

reasoning_checkpoint:
  hypothesis: "removeShortcuts (and the removeShortcut handler's snapshot) reach into ~/Desktop on every macOS remove, and the operator's addDesktopShortcuts=true means a GameLib-made Desktop link is in play; the sidecar's unlink of that link is the first TCC-consulting operation for a never-granted app identity."
  confirming_evidence:
    - "tccd 18:41:47: kTCCServiceSystemPolicyDesktopFolder request, accessing=gamelib-sidecar pid 13384, responsible=com.gamelib.shell (/Applications/GameLib.app), AUTHREQ_PROMPTING, approved 18:41:52 (type=Create); sidecar logged 'Desktop shortcut removed' then 'Applications shortcut removed' at 18:41:52"
    - "config.json defaultSettings.addDesktopShortcuts = true (also true in every backup back to 2026-11-08); shortcuts.ts addShortcuts darwin writes the Desktop symlink whenever that is true, including for the switch's addShortcut(appName, runner, true)"
    - "Only one DesktopFolder request from com.gamelib.shell in the whole log, at 18:41:47, although the same ~/Desktop/<title>.app lstat/access ran earlier at page mount via shortcutsExistOnDisk (the switch showed 'on'), so lstat/access of that path does not consult TCC; the removal's unlink does"
  falsification_test: "TCC-reset com.gamelib.shell (tccutil reset SystemPolicyDesktopFolder com.gamelib.shell), set addDesktopShortcuts=false, make sure ~/Desktop/<title>.app does not exist, add then remove the shortcut from the switch: if a Desktop prompt STILL appears, the cause is the unconditional Desktop path access in remove (lookup of a nonexistent entry consults TCC) rather than an existing Desktop link"
  fix_rationale: "Keep every ~/Desktop touch behind knowledge that GameLib made a Desktop link (a recorded flag or the setting), make the switch's label and the prompt text say Desktop is involved, so the user is neither surprised nor asked for a folder the feature does not use"
  blind_spots: "Whether ~/Desktop/Balrum.app existed at 18:41:47 cannot be read back (removal erased it, toast body not captured); the Desktop-link-existed link is inferred from the TCC/lstat evidence, not observed. Did not run any probe against the real ~/Desktop (would raise a TCC prompt for the VS Code host)."
  candidate_causes:
    - "code: removeShortcuts / removeShortcut handler touch ~/Desktop unconditionally on macOS (261026-clh, 261027-c4g)"
    - "config: operator's addDesktopShortcuts=true makes the 'Applications shortcut' switch also create/delete a Desktop symlink"
    - "environment: installed GameLib.app is a fresh TCC subject (earlier Desktop links were created under dev runs attributed to the VS Code host); Info.plist has no NSDesktopFolderUsageDescription so the prompt is generic"
    - "UI copy (Phase 100): label 'Applications shortcut' omits the Desktop link (plan 100-01 assumption A4 was checked only against the non-opt-in branch)"
  and_gate: "yes: requires (a) addDesktopShortcuts on / a Desktop item present, AND (b) an app identity without a Desktop grant. With the setting off and no Desktop item, an add+remove cycle should not reach a TCC-consulting Desktop operation (to be confirmed by the falsification test)."

## Symptoms

expected: On macOS, game page Install tab -> Library & integration -> "Applications shortcut" switch. Turning it off removes the game's shortcut from Applications, with no OS permission prompt for folders the feature does not use.
actual: "was on, flipped off, got a macOS message about needing access to desktop, said yes, then got OS toast saying application shortcut removed"
errors: macOS TCC prompt asking for Desktop folder access (approved by the operator)
reproduction: Test 11 in UAT, on Balrum (GOG, native macOS, install path /Users/graysonmitchell/Games/testmove/Balrum.app).
started: Discovered during UAT 2026-11-22, installed /Applications/GameLib.app (built ~16:20 today from main, containing Phase 100).

## Eliminated

- hypothesis: The "added?" state probe (shortcutsExists) is what raised the prompt
  evidence: The probe (shortcutsExistOnDisk -> shortcutPathPresent(~/Desktop/<title>.app) first) must have run at Install-tab mount (the switch rendered "on"), yet tccd logged no DesktopFolder request from com.gamelib.shell until 18:41:47 (the flip). lstat/existsSync of that path does not consult TCC.
  timestamp: 2026-11-22

- hypothesis: The prompt comes from the Phase 100 UI change
  evidence: The removeShortcut channel, removeShortcuts Desktop rm and macDesktopShortcutPresent snapshot all predate Phase 100 (435e5c52c 2026-10-26, 17c29b80f 2026-10-26, e922e5286 2026-10-27). Phase 100 only moved shortcutsToggle.ts / added IntegrationRows (a2cb57668, 100-01) and chose the label.
  timestamp: 2026-11-22

- hypothesis: The installed build differs from the worktree code
  evidence: /Applications/GameLib.app/Contents/MacOS/gamelib-sidecar contains macDesktopShortcutPresent, linkDesktopToApplications and messageRemoveMacDesktop strings (same code as the worktree).
  timestamp: 2026-11-22

## Evidence

- timestamp: 2026-11-22
  checked: src/backend/sidecar/shortcutsFlowRegistration.ts removeShortcut handler
  found: Before removal it calls macDesktopShortcutPresent(deps, title) unconditionally (existsSync + lstatSync of ~/Desktop/<title>.app); after removal shortcutsExistOnDisk() runs shortcutPathPresent(desktopFile) || shortcutPathPresent(menuFile).
  implication: Desktop path is touched on every macOS remove regardless of addDesktopShortcuts.

- timestamp: 2026-11-22
  checked: src/backend/shortcuts/shortcuts/shortcuts.ts removeShortcuts (isMac branch, lines ~233-247) and shortcutFiles (darwin: desktopFile = join(userHome,'Desktop',`${title}.app`))
  found: Loops [desktopFile, menuFile] and calls rm(file,{recursive:true,force:true}) on ~/Desktop/<title>.app FIRST, with no addDesktopShortcuts guard and no existence check. removeFile() logs "Desktop shortcut removed" whenever rm resolves, including when force swallowed ENOENT.
  implication: Remove always reaches into ~/Desktop on macOS; the "Desktop shortcut removed" log line is not proof a Desktop item existed.

- timestamp: 2026-11-22
  checked: src/backend/shortcuts/shortcuts/shortcuts.ts addShortcuts darwin branch (lines ~176-196) + linkDesktopToApplications
  found: addShortcuts(deps, game, fromMenu=true) writes ~/Applications/<title>.app whenever (addStartMenuShortcuts || fromMenu || addDesktopShortcuts), and when addDesktopShortcuts is on ALSO runs linkDesktopToApplications (mkdir ~/Desktop recursive, rm, symlink ~/Desktop/<title>.app -> ~/Applications bundle). The switch calls addShortcut(appName, runner, true).
  implication: With the Settings toggle "Add desktop shortcuts automatically" on, the "Applications shortcut" switch also creates (add) and deletes (remove) a Desktop item. The add path writes into ~/Desktop, so it prompts too on an app identity that has no grant.

- timestamp: 2026-11-22
  checked: ~/Library/Application Support/GameLib/config.json and the three config*.json backups
  found: defaultSettings.addDesktopShortcuts = true in all four (oldest backup 2026-11-08); addStartMenuShortcuts=false, addSteamShortcuts=false. Code default is false (config.ts:300), so the operator turned it on.
  implication: The operator is in the opt-in configuration where the switch also manages a Desktop link.

- timestamp: 2026-11-22
  checked: /usr/bin/log show --info (subsystem com.apple.TCC), 18:41:40-18:41:55
  found: 18:41:47.0599 AUTHREQ_CTX service=kTCCServiceSystemPolicyDesktopFolder preflight=no; attribution responsible=com.gamelib.shell pid 13378 (/Applications/GameLib.app/Contents/MacOS/gamelib-shell), accessing=gamelib-sidecar pid 13384, requesting=com.apple.sandboxd; 18:41:47.083 AUTHREQ_PROMPTING, "usage description: (null)"; 18:41:52.2918 AUTHREQ_RESULT authValue=2 authReason=2 (user allowed) and TCCDEvent type=Create for com.gamelib.shell. Preceding AllFiles preflight: "Failed to match existing code requirement for subject com.gamelib.shell" (no record).
  implication: The prompt was raised by the Node sidecar process (not the Rust shell, not the WebView), through the sandbox kernel check on a filesystem op under ~/Desktop. It was the FIRST Desktop access ever for this app identity. The prompt has no usage string because Info.plist defines no NSDesktopFolderUsageDescription.

- timestamp: 2026-11-22
  checked: ~/Library/Logs/GameLib/gamelib.log.old lines 1377-1379
  found: (18:41:52) "Desktop shortcut removed", "Applications shortcut removed", then notify(): "Shortcuts" accepted by UserNotifications. No "Shortcut saved on" / add line anywhere in the retained session (18:00:55 onward).
  implication: The Desktop rm completed in the same second the grant was recorded (it blocked ~5 s on the prompt). The shortcut that was "on" was created earlier, outside this app launch (the retained log starts at 18:00:55).

- timestamp: 2026-11-22
  checked: whole unified-log history (3 days) for kTCCServiceSystemPolicyDesktopFolder
  found: No request attributed to com.gamelib.shell before 18:41:47. Other entries are Steam/iconmaker (2026-11-21) and XProtect, unrelated.
  implication: Earlier lstat/existsSync of ~/Desktop/<title>.app by the mount-time probe (identical syscalls to the snapshot in the remove handler) raised nothing, so those calls are TCC-silent.

- timestamp: 2026-11-22
  checked: Node 22 fs.promises.rm source (internal/fs/utils validateRmOptions, internal/fs/rimraf)
  found: rm(path,{recursive,force}) does lstat; on ENOENT with force it returns without any unlink. For an existing symlink it calls unlink on the link itself (does not follow it).
  implication: The only TCC-consulting operation the remove path can perform is the unlink of an EXISTING ~/Desktop/<title>.app. Together with the two rows above this makes it the likely trigger, i.e. a Desktop link existed (see Evidence 9).

- timestamp: 2026-11-22
  checked: git history (git log --follow shortcuts.ts; 435e5c52c, 17c29b80f, e922e5286) and .planning/todos/completed/2026-10-26-macos-shortcut-toast-says-applications-only-when-desktop-link-is-also-made.md
  found: Unconditional Desktop rm in remove introduced by 435e5c52c (quick-261026-clh, 2026-10-26, "opt-in macOS Desktop .app"); changed to a symlink by 17c29b80f (261026-ctm); the pre-removal Desktop stat for the toast added by e922e5286 (261027-c4g). Comment in 435e5c52c: "the Desktop copy exists only if the user opted in" but the remove loop is not guarded by that opt-in.
  implication: Pre-existing behaviour, unchanged by Phase 100.

- timestamp: 2026-11-22
  checked: .planning/phases/100-game-page-without-the-menu/100-01-PLAN.md (assumption A4, label rule) and IntegrationRows.tsx shortcutsLabel
  found: macOS label is fixed "Applications shortcut", justified as "with fromMenu=true macOS writes one .app in ~/Applications"; that is true only when addDesktopShortcuts is off.
  implication: Phase 100's copy hides the Desktop half of what the switch does for an opted-in user; the OS prompt is the first time the operator learns of it.

- timestamp: 2026-11-22
  checked: Evidence 9 caveat
  found: Whether ~/Desktop/Balrum.app existed at the moment of the flip is not observable now (the removal erased it; toast body not logged; ~/Desktop not probed to avoid raising a TCC prompt for the VS Code host that runs this agent). Inferred from: probe silent + a prompt at remove + rm's only TCC-consulting op being unlink of an existing entry + addDesktopShortcuts=true + earlier dev runs (responsible process = VS Code) being able to create the link without a prompt. The operator's paraphrase "application shortcut removed" is weakly the other way (the Applications-only toast reads "Shortcuts were removed from the Applications folder"; the Desktop variant adds "and the Desktop").
  implication: Confidence high on mechanism and location, medium-high on "a Desktop link existed". Falsification test is in reasoning_checkpoint.

## Resolution

root_cause: |
  On macOS the "Applications shortcut" switch is not Applications-only. It calls the same addShortcut/removeShortcut channels as the global "Add desktop shortcuts automatically" setting, and on macOS that setting (the operator has addDesktopShortcuts=true) writes, and removeShortcuts deletes, a ~/Desktop/<title>.app symlink next to the ~/Applications bundle. removeShortcuts (shortcuts.ts, isMac branch) does rm() on ~/Desktop/<title>.app FIRST, unconditionally, and the removeShortcut handler also pre-stats it (macDesktopShortcutPresent) and post-stats it (shortcutsExistOnDisk). The installed /Applications/GameLib.app (com.gamelib.shell, sidecar process gamelib-sidecar) was a fresh TCC subject with no Desktop record, so its first Desktop-modifying operation (the unlink of the existing Desktop link) raised the kTCCServiceSystemPolicyDesktopFolder prompt at 18:41:47, approved at 18:41:52. The prompt text is generic because the shell Info.plist has no NSDesktopFolderUsageDescription. Phase 100 contributed only the copy: the label "Applications shortcut" (plan 100-01, assumption A4) hides the Desktop half of what the switch does for an opted-in user. The behaviour predates Phase 100 (435e5c52c, 17c29b80f, e922e5286).
fix: (diagnose only, none applied)
verification: (n/a)
files_changed: []
