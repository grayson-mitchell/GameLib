---
status: diagnosed
phase: 100-game-page-without-the-menu
source: [100-CONTEXT.md D-01 D-02 D-03 D-04 D-07 D-08 D-09 D-10 D-11 D-12 D-13 D-14 D-15 D-16 D-17 D-18 D-19 D-20 D-21 D-23 D-24]
authored_by: 100-10
started: 2026-11-22
updated: 2026-12-29T04:13:21Z
---

This is the live contract for Phase 100: the game page with the ⋮ menu deleted, every action now sitting next to the
fact it changes. Plans 100-01 to 100-09 are proven by unit tests and source gates, but theme legibility (D-15) and how
real installed games behave across stores (D-16) can only be checked in the running app. It was authored by plan 100-10
and is run by the operator through /gsd-verify-work, never marked pass by its author. Every item names the decision it
checks in parentheses at the end of its `expected:` line, so a failed item maps straight back to a D-ID.

Items 1 to 3 and 21 are the D-15 theme walk (midnight, dracula, gruvbox, nord light). Items 4 to 11 and 14 are the
D-16 store walk (Steam, Epic or GOG, sideloaded, not installed). Items 12, 13 and 15 to 18 cover the left card, categories, the Logs tab and
the settings additions. Human-judgment checks recorded in the 100-01 to 100-09 SUMMARYs (Enter in the category popover, title
row alignment, footer play time lines, pencil reveal, busy pulses, inline Retry failures, fact-row layout, Sync now
anchoring, Wine versus native row sets, Locate link placement, the library card's Logs entry) are folded into the items
below.

Items 19 and 20 were added by gap-closure plan 100-14 for the two gaps in 100-VERIFICATION.md (CR-01 and CR-02). Item 21
was added by gap-closure plan 100-16 for G-100-12 (the gap was reported in nord light, and the original walk had no light
theme); it covers GameLib Light too, the other light theme. Items 22 to 24 were added by gap-closure plan 100-26 for the
gaps in the second 100-VERIFICATION.md and for WR-13 to WR-15.

## Launch recipe

1. Launch only with `pnpm tauri:dev`, never `tauri:dev:run` (it skips the dev-vault flag, so Keychain prompts every
   launch).
2. Gap-closure plans 100-11 (`src-tauri/src/main.rs`) and 100-17 (`src-tauri/src/dialogs.rs`) changed the Rust shell, so
   quit any running `pnpm tauri:dev` and start it fresh after pulling (the shell rebuilds on start). Plans 100-23 (the
   Steam shortcut removal) and 100-24 (the saves-folder lookup) changed the shell too, so the same restart is needed.
3. Switch themes in the app's theme settings (midnight is midnightMirage, dracula, gruvbox is gruvbox_dark,
   nord light is nord-light, GameLib Light is gamelib-light). Items 1 to 3 and 21 are run once per theme they name; the
   other items can run in any one theme.
4. The network stays on, except for one click in item 23, which says when to turn it off and back on.
5. On macOS the shortcut switch (item 11) manages a Desktop link only while Settings → "Add desktop shortcuts
   automatically" is on. With it on, macOS may ask once for Desktop folder access the first time GameLib adds or removes
   that link; that is expected, not a failure. In a packaged build the prompt gives GameLib's reason. Under
   `pnpm tauri:dev`, macOS attributes the prompt to the terminal or IDE and shows no GameLib text, and if that host
   already has Desktop access no prompt appears. With the setting off, any Desktop prompt from the switch is a failure,
   with one exception: if you keep your own real app at `~/Desktop/<title>.app`, GameLib reads it to check it is not its
   own, and a prompt can appear for that read. The read happens when the Install tab loads, not only when the switch is
   used. The label follows the setting, so with the setting off a Desktop link GameLib made earlier is still removed
   under the label "Applications shortcut". Neither of these two is a failure of item 11.

## Games to have ready

1. An installed Steam game.
2. An installed Epic or GOG game, with cloud saves and a changelog if possible.
3. A sideloaded game.
4. A not-installed Epic or GOG game.
5. A game you have played before, for play time (one Steam and one non-Steam if you can).
6. Linux is optional, for the EOS overlay item (18). On macOS mark item 18 `skipped`.
7. An installed Steam game with no version (a bridge install on macOS, or a Steam build id of 0).
8. An Epic or GOG game large enough that copying it takes over a minute, plus a destination folder with room for it.
9. A Steam game GameLib installed through CrossOver that has optional content (macOS), for item 22.
10. An Epic, GOG or Amazon game with Show in Steam, for item 24.
11. Optional, for the last sentence of item 22: a Steam game with optional content that Steam itself installed. Without
    one, leave that sentence out and still judge the rest of the item.

## Current Test

[testing complete]

## Tests

### 1. Midnight theme: left card and links
expected: In midnight, the title row (h1 and heart) sits directly under the art band with the category chips under it and the store, developer and genre row after them; the heart is an outline when off and a filled --fav colour when on; the title row sits aligned with and without an art logo; the category chips are outlined; and Hide, Edit details and the store link are readable (D-15, D-23)
result: issue
reported: "pass, but i want tile to be at the top (rather than 3rd row)"
severity: cosmetic

### 2. Dracula theme: switches, heart and danger zone
expected: In dracula, the switch track on and off and its knob are distinguishable, the heart colour is visible, and the danger zone text and border are legible — the known risk theme (D-15)
result: pass

### 3. Gruvbox theme: the same set
expected: In gruvbox, the same set reads clearly — heart, outlined chips, Hide, Edit details, store link, switch track and knob, danger zone — and the native-port hint and Humble key origin notes keep their contrast where a game shows them (D-15, D-06)
result: pass

### 4. No ⋮ menu; the footer is only status, primary button, launch option and ⚙
expected: There is no ⋮ anywhere on the game page; the footer holds only the status line, the primary button (Install, Play, Update, Pause or Stop), the launch option and ⚙ (D-01)
result: pass

### 5. Steam game Install tab
expected: On an installed Steam game the Location row (path ellipsised, rows aligned) shows Open but no Move… or Wrong folder?, Version offers Verify but no Update, the danger zone shows Uninstall… and Remove all copies…, both ask for confirmation and both read disabled with a reason tooltip while the game is playing (D-16, D-13)
result: pass — on macOS Move… shows for Steam (quick 261122-9sl, merged after this item was written)

### 6. Epic or GOG Move…
expected: Move… asks for confirmation then opens the folder picker; during the move the button reads "Moving…" with the in-row pulse while the footer shows the percent; Verify, Modify…, Wrong folder? and Uninstall… are disabled with "Wait for the move to finish" tooltips and Open stays live (D-10, D-11)
result: pass

### 7. Epic or GOG Version, Size and Engine
expected: Verify starts with no yes/no dialog and reads "Verifying…"; Update appears only where the store supports updates; What's new opens the changelog; Modify… opens the modify dialog; a forced Verify or Move failure (if one can be provoked) shows red text with Retry in the row; the Engine row shows Open prefix on non-Windows and the Wine and native games show different row sets (D-13, D-19, D-12)
result: pass — Verify run on a GOG and an Epic game

### 8. Epic or GOG Cloud saves
expected: Cloud saves reads Auto-sync on or Manual; Sync now ▾ opens its menu anchored under the button with four commands; force commands ask before running; a provoked sync failure shows red text with Retry and a forced Retry asks again; Open saves folder works; Auto-sync saves is a switch under Library & integration; ⚙ → Cloud Saves Sync no longer has the quick-sync-menu toggle; Open saves folder reads "Finding saves folder…" while it looks and opens one window however often it is clicked (a GOG game with several save folders opens one window for each, once); after a failed sync, opening the folder leaves Retry working; while the game runs that Retry is greyed with "Quit the game first" (D-03, D-11, D-12, D-21)
result: issue
reported: "fail: Balrum sync now and open save folder visible, but greyed out"
severity: major

### 9. Sideloaded game
expected: A sideloaded game has no Verify and no Move; its Edit details opens the install modal; Uninstall… asks for confirmation (D-16)
result: issue
reported: "fail: left info panel has giant gamelib graphic (requiring scroll).  Right Panel is empty (and very small)"
severity: major

### 10. Not-installed game
expected: A not-installed game shows Download size, Install size and Platforms facts; the "Already installed elsewhere?" link sits under the facts and opens Locate; the footer Install ▾ offers Locate existing installation… (non-Steam) or Install with options… (Steam); only the Show in Steam switch shows (D-16, D-20)
result: pass — checked on a not-installed Steam game (Install size + Platforms, no Download size and no Locate link by design for Steam, only Show in Steam); the Epic/GOG half (Download size, Locate link) not exercised

### 11. Switch rows
expected: Shortcuts, Show in Steam and (macOS, non-native game) Runs for me move to the new position the moment they are clicked and pulse in-row with "Adding…" or "Removing…" (Runs for me: "Turning on…" or "Turning off…") while the backend works, then stay there when it answers; a failure (if one can be provoked) snaps the switch back with red text and Retry; the shortcut label matches the OS, and on macOS reads "Applications & Desktop shortcut" when Desktop shortcuts are on; with Desktop shortcuts off, turning the macOS shortcut on and off never asks for Desktop folder access, and with them on macOS may ask once (Launch recipe step 5 gives the one exception, and why a Desktop link made earlier is still removed with the setting off) (D-24, D-12, D-01)
result: issue
reported: "1. pass 2. was on, flipped off, got a macOS message about needing access to desktop, said yes, then got OS toast saying application shortcut removed. 3. clicked on switch and it throbed but did not move, then after 2-3 secs moved and toast appeared. you seem to think that is the best UX option?"
severity: minor

### 12. Categories
expected: In the + Category popover, New category… with Enter creates and assigns it and the popover stays open; retyping an existing name shows "That category already exists" and wipes nothing; × on a chip removes it; the library card's right-click still opens the Categories modal (D-08, D-09)
result: issue
reported: "pass, note nord light that dialog is dark grey with black test, so faily unreadable"
severity: cosmetic

### 13. Left card: Hide, Edit details pencil and store badge
expected: Hide hides the game and a notice with Unhide appears and Unhide restores it; the Edit details pencil over the art reveals on hover and on keyboard focus and a click opens the edit dialog; the store badge on an Epic or GOG or Steam game opens that store's page in-app while a sideloaded game's badge stays plain (D-01)
result: pass — Hide + notice + Unhide, pencil on hover opens edit, store link opens; keyboard-focus reveal and the sideloaded plain badge not separately confirmed

### 14. Play time in the footer
expected: An idle, played game's status line reads "Played … · last played …" for a Steam and a non-Steam game with dates in the tooltip; the line is hidden while a long action runs and a never-played game shows none (D-17)
result: pass

### 15. ⚙ Logs tab
expected: A Logs tab follows Advanced with a session picker, Copy log and Show log file in folder; Advanced → Diagnostics "Open the Logs tab" switches to it; right-clicking a library card and choosing Logs opens ⚙ on the Logs tab (D-02, D-07)
result: pass

### 16. ⚙ Wine tab prefix button
expected: On a Windows game run through Wine (Linux, or a macOS game on a plain Wine prefix) the Wine prefix field's folder button opens the prefix in the file manager (D-02)
result: skipped
reason: "Not reachable on the operator macOS setup: CrossOver-bottle games have no Wine prefix field by design (GamesSettings/index.tsx:250 renders WinePrefix only for prefixKind plain or legacy); the Wine tab showed Wine engine, Engine, winecfg and Run exe on prefix. Needs Linux or a Wine-Staging-fallback game."

### 17. Right panel tabs
expected: The right panel tabs read Install, Achievements, Ratings, Requirements without clipping at the default window size (scrolling sideways if narrower); the Apple compatibility block is on Ratings on macOS and the Install tab holds only the new rows (D-04)
result: pass

### 18. Linux only: EOS overlay switch
expected: On Linux an installed Epic game's ⚙ → Run → Launch has an EOS overlay switch that installs on first enable after a confirmation; on macOS mark this item skipped (D-02)
result: skipped
reason: "Linux-only item; UAT run on macOS (the item says to mark it skipped on macOS)"

### 19. Steam game with no version: Verify still shows
expected: On an installed Steam game that has no version (a bridge install, or a Steam build id of 0), the Install tab shows a Version row reading Unknown with no "up to date" claim, Verify sits on it, and Verify starts with no yes/no dialog and reads "Verifying…" (D-14, D-13)
result: skipped
reason: "No installed Steam game without a version: all 61 installed Steam games in steam_library.json carry a build id. Covered by 100-12 unit tests (installTabRows.test.tsx)."

### 20. A Move longer than 60 seconds
expected: On an Epic or GOG game whose copy takes over 60 seconds, Move… keeps reading "Moving…" past the one-minute mark while the footer shows the percent; no "Move failed" text and no Retry appear while it runs; Move… and Wrong folder? stay disabled with "Wait for the move to finish"; and when the copy ends, the Location row shows the new path with no failure text (D-10, D-11, D-12)
result: issue
reported: "fail: clicking on move, get the confirmation dialog, but then no file explorer opens."
severity: major

### 21. Nord light theme: the + Category popover and the left card
expected: In nord light, and again in GameLib Light, the + Category popover shows a light surface with dark labels, a readable "New category…" input outline and a readable hint, the duplicate-name message is readable, and the left card heart, outlined chips, Hide, Edit details and the store link stay readable (D-15)
result: pending

### 22. Optional content waits for other work
expected: On the CrossOver game, a row under Optional content can be switched while the game is idle: it pulses with "Adding…" or "Removing…" and settles when the update ends. While Verify runs every row is greyed with "Wait for the verify to finish" on hover, and while the game runs with "Quit the game first"; clicking then does nothing, and the rows are live again afterwards. If you also have a game with optional content that Steam itself installed: its rows are greyed and the hover text points at the game's Properties → DLC in Steam (D-10, D-11)
result: pending

### 23. A saves-folder lookup that fails
expected: On a GOG game, empty the folder field in ⚙ → Cloud Saves Sync (the backspace button beside it, on each field if there are several) and close the dialog; turn the network off, click Open saves folder once, wait for the red text, then turn the network back on. The button reads "Finding saves folder…" while it looks (this can be very brief). The row then says "Looking for this game's saves folder failed. Details are in the log." with Retry, and Sync now, Open saves folder and Auto-sync saves are not greyed. With the network back, Retry opens the folder in one window (one for each save folder, if the game has several) and the text goes away (D-03, D-12, D-18)
result: pending

### 24. Show in Steam off, when Steam keeps an entry
expected: For a game whose Show in Steam is off, add any app to Steam as a non-Steam game, rename it to exactly the game's title, and quit Steam. Reopen the game page: Show in Steam reads on. Turn it off: the switch goes back on, the row says "Couldn't update the Steam shortcut. Details are in the log." with Retry, a notification says the game could not be removed (under `pnpm tauri:dev` it is posted as the terminal's, so look in Notification Center), and the entry is still in Steam. Staying on the game page, rename or remove the entry in Steam, quit Steam and press Retry: the switch goes off and the text is gone (D-12, D-18, D-24)
result: pending

## Summary

total: 24
passed: 11
issues: 6
pending: 4
skipped: 3
blocked: 0

## Gaps

- gap_id: G-100-1
  truth: "The left card's title row sits at the top of the card, above the other rows (it is currently the third row)"
  status: failed
  reason: "User reported: pass, but i want tile to be at the top (rather than 3rd row)"
  severity: cosmetic
  test: 1
  root_cause: "Design change, not a defect. GamePage/index.tsx:540-591 renders art band -> .gameMeta -> .titleRow (h1 + heart) -> LibraryRow, from the 008 A' layout / sketch 012 order. Operator decided 2026-11-22: title row moves directly under the art band (option B) — art band -> title row + heart -> LibraryRow -> meta -> notices -> About; pure JSX reorder inside .mainInfoBody (keeps -18px overlap, padding, art_logo opacity:0 h1 behaviour)."
  artifacts:
    - path: "src/frontend/screens/Game/GamePage/index.tsx"
      issue: "title row block lines 577-583 sits after .gameMeta"
    - path: "src/frontend/screens/Game/GamePage/__tests__/gamePageActionDock.test.ts"
      issue: "L6 order test (144-156) pins meta-before-title"
  missing:
    - "Reorder .mainInfoBody children to title row, LibraryRow, then .gameMeta"
    - "Rewrite the L6 order test"
    - "Update sketch-findings game-page reference for the new order"
  debug_session: .planning/debug/leftcard-title-top-and-optimistic-switches.md
- gap_id: G-100-8
  truth: "On an installed GOG game with cloud saves (Balrum, macOS native), Sync now ▾ and Open saves folder are enabled and work"
  status: failed
  reason: "User reported: fail: Balrum sync now and open save folder visible, but greyed out"
  severity: major
  test: 8
  root_cause: "cloudSavesPathMissing() (cloudSync.ts:51-64) treats an unpopulated gogSaves / savesPath as missing and disables Sync now, Open saves folder and the Auto-sync switch, but the per-game save path is only ever computed and persisted when the operator opens ⚙ → Cloud Saves Sync (SyncSaves/gog.tsx:50-72, legendary.tsx:49-67). executeCloudSync already resolves the default path on demand, but the UI gate makes that branch unreachable. Pre-existing predicate, exposed by Phase 100 removing the off-by-default quick-sync toggle (D-03)."
  artifacts:
    - path: "src/frontend/screens/Game/GamePage/actions/cloudSync.ts"
      issue: "cloudSavesPathMissing treats never-resolved as missing"
    - path: "src/frontend/screens/Game/GamePage/components/CloudSavesSync.tsx"
      issue: "applies pathMissing to Sync now, menu items and Open saves folder (90-94, 197, 216, 246)"
    - path: "src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx"
      issue: "same predicate disables Auto-sync saves (95-99)"
  missing:
    - "Resolve the default save path on demand (getDefaultSavePath) for Sync now and Open saves folder; disable only when resolution returns nothing"
    - "Same for Legendary savesPath and the auto-sync gate"
    - "Tests for gogSaves [] and savesPath '' with the on-demand resolve"
  debug_session: .planning/debug/gog-cloud-saves-buttons-disabled.md
- gap_id: G-100-9
  truth: "A sideloaded game's page lays out like any other: the left card art is sized normally (no scroll), and the right panel shows the Install tab rows (no Verify, no Move, Edit details, Uninstall…)"
  status: failed
  reason: "User reported: fail: left info panel has giant gamelib graphic (requiring scroll).  Right Panel is empty (and very small)"
  severity: major
  test: 9
  root_cause: "StoreLogos has no sideload entry and falls back to an unsized 1024x1024 gamelib-icon.png <img>; the game page's badge sizing rules (GamePage/index.css:543, :738) only match `.store-icon > svg`, so the img renders at natural size in .gameMeta. It overflows the left card (scroll) and, because .gameConfigContainer is grid 3fr 2fr without minmax(0,…), sets the left track's min-content to ~1024px, starving the right panel to 0-106px. Pre-existing since a2b83da71 (2026-06-28); Install tab rows do render."
  artifacts:
    - path: "src/frontend/components/UI/StoreLogos/index.tsx"
      issue: "sideload branch emits unsized 1024px img"
    - path: "src/frontend/screens/Game/GamePage/index.css"
      issue: "badge size rules only cover > svg (543, 738); grid 3fr 2fr lacks minmax(0, …)"
    - path: "src/frontend/screens/Game/GamePage/components/LeftCard/StoreBadgeLink.tsx"
      issue: "plain .store-icon badge for sideload with no size"
  missing:
    - "Size the badge img on the game page (28px, object-fit contain) like the svg rule"
    - "Harden the grid with minmax(0, 3fr) minmax(0, 2fr) or min-width: 0 on .mainInfoWrapper"
    - "CSS spec asserting the badge img has a size rule"
    - "Re-run UAT test 9's behavioural half after the fix"
  debug_session: .planning/debug/sideload-game-page-layout-broken.md
- gap_id: G-100-11
  truth: "Turning off the macOS Applications shortcut switch removes the shortcut without a macOS prompt for Desktop folder access"
  status: failed
  reason: "User reported: was on, flipped off, got a macOS message about needing access to desktop, said yes, then got OS toast saying application shortcut removed"
  severity: minor
  test: 11
  root_cause: "On macOS the Applications shortcut switch uses the same addShortcut/removeShortcut path as the global addDesktopShortcuts setting (on in the operator's config): removeShortcuts (shortcuts.ts:250) rm()s ~/Desktop/<title>.app first with no setting guard, and the first Desktop write from com.gamelib.shell raised the TCC Desktop-folder prompt (no NSDesktopFolderUsageDescription). Pre-existing since 435e5c52c / 17c29b80f / e922e5286; Phase 100 only added a label ('Applications shortcut') that hides the Desktop link."
  artifacts:
    - path: "src/backend/shortcuts/shortcuts/shortcuts.ts"
      issue: "darwin remove rm()s the Desktop link unconditionally (250); add links Desktop when addDesktopShortcuts (188, 345); macDesktopShortcutPresent (375)"
    - path: "src/backend/sidecar/shortcutsFlowRegistration.ts"
      issue: "hadDesktopItem snapshot (308) and shortcutsExistOnDisk (187) look at Desktop"
    - path: "src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx"
      issue: "label 'Applications shortcut' omits the Desktop link (79)"
    - path: "src-tauri/tauri.macos.conf.json"
      issue: "no NSDesktopFolderUsageDescription"
  missing:
    - "Touch ~/Desktop on macOS only when GameLib recorded making a link or addDesktopShortcuts is on"
    - "Make the switch label honest when the Desktop link is included"
    - "Add NSDesktopFolderUsageDescription"
    - "Report a denied Desktop removal so Retry works; log 'Desktop shortcut removed' only when something existed"
  debug_session: .planning/debug/mac-app-shortcut-remove-desktop-prompt.md
- gap_id: G-100-11b
  truth: "Switch rows (shortcut, Show in Steam, Runs for me) move to the new position immediately in a pending style with Adding…/Removing…, settle when the backend answers, and snap back with red text and Retry on failure — amends D-12's wait-for-the-backend-before-moving behaviour, which left the switch still for 2-3 s"
  status: failed
  reason: "User reported: clicked on switch and it throbed but did not move, then after 2-3 secs moved and toast appeared. you seem to think that is the best UX option? — operator approved the optimistic-with-revert design on 2026-11-22"
  severity: minor
  test: 11
  root_cause: "Design change. Switch `checked` is backend-confirmed state in three drivers (hasShortcuts in shortcutsToggle.ts:63 / IntegrationRows.tsx:173; addedToSteam in useSteamShortcut.ts:51-54; runsForMe slice in RunsForMeToggle.tsx:41-49); busy only drives the pulse and the Adding…/Removing… aside, so the knob cannot move until the 2-3 s invoke answers. The wait-then-flip rule is D-01 via sketch §4 and 100-RESEARCH Pattern 3 (the gap's D-12 citation is wrong: D-12 is the failure shape only). Operator approved optimistic-with-revert 2026-11-22."
  artifacts:
    - path: "src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts"
      issue: "checked set only from the invoke answer"
    - path: "src/frontend/screens/Game/GamePage/actions/useSteamShortcut.ts"
      issue: "addedToSteam set only after the invoke"
    - path: "src/frontend/screens/Game/GamePage/components/RunsForMeToggle.tsx"
      issue: "slice written after the invoke; no busyLabel"
    - path: "src/frontend/screens/Game/GamePage/actions/__tests__/shortcutsToggle.test.ts"
      issue: "pins wait-then-flip and never-calls-setHasShortcuts"
  missing:
    - "Pending target overlay per driver: checked = pending ?? confirmed, cleared in the existing finally; contradiction/rejection reverts with setFailed"
    - "Keep busyLabel derived from the confirmed value; give Runs for me a busy label"
    - "Pure optimisticChecked helper with tests; rework the pinning tests"
    - "Treat invoke timeout like CR-02 still-running rather than snapping back"
    - "Record the amendment against D-01 §4 / Pattern 3 and update UAT item 11 expected"
  debug_session: .planning/debug/leftcard-title-top-and-optimistic-switches.md
- gap_id: G-100-12
  truth: "In the nord light theme the game page's + Category popover (confirmed by the operator) has readable text: not black text on a dark grey surface"
  status: failed
  reason: "User reported: pass, note nord light that dialog is dark grey with black test, so faily unreadable"
  severity: cosmetic
  test: 12
  root_cause: ".categoryPopover (LeftCard/index.css:111-121) paints background var(--navbar-background) with color var(--text-default) — two surface families. In nord-light (the only light theme) the navbar stays dark (#4c566a) while body text is near-black (#20242c): 2.11:1 text, 1.52:1 hint, 1.87:1 input border. The Phase 100 theme-token spec never measured the popover and the D-15 walk used only dark themes."
  artifacts:
    - path: "src/frontend/screens/Game/GamePage/components/LeftCard/index.css"
      issue: "popover uses --navbar-background with --text-default (111-145)"
    - path: "src/frontend/components/UI/NavShell/__tests__/themeTokens.test.ts"
      issue: "Phase 100 block has no .categoryPopover case"
  missing:
    - "Change .categoryPopover background to var(--modal-background)"
    - "Add a every-theme contrast case for popover text, hint and input border"
    - "Add nord-light to the D-15 theme walk in UAT"
  debug_session: .planning/debug/nord-light-category-popover-unreadable.md
- gap_id: G-100-20
  truth: "On an installed Epic game (SOMA, 21 GB, macOS), Move… → confirm opens the folder picker and the move then runs (test 6's Move worked on GOG Balrum, now under ~/Games/testmove)"
  status: failed
  reason: "User reported: fail: clicking on move, get the confirmation dialog, but then no file explorer opens."
  severity: major
  test: 20
  root_cause: "Not Epic- or Phase-100-specific: rpc_dialog_open (src-tauri/src/dialogs.rs:161) calls tauri-plugin-dialog blocking_pick_folder() without set_parent, so rfd attaches the NSOpenPanel sheet to NSApp.mainWindow / windows.firstObject; after the Epic login left a hidden webview window and the main window lost key/main status, the sheet was attached to a non-visible window, never shown, never completed. blocking_pick_folder has no timeout and dialog_open/openDialog are unbounded, so `await openDialog` in onMoveInstallYesClick hangs silently (busy look is driven by is.moving, so nothing shows). Observed in unified log + CGWindowList."
  artifacts:
    - path: "src-tauri/src/dialogs.rs"
      issue: "rpc_dialog_open passes no parent window"
    - path: "src/backend/host/dialogs.ts"
      issue: "showOpenDialog does not raiseMainWindowIfHiddenByGameLib and logs nothing"
    - path: "src/frontend/screens/Game/GamePage/actions/useInstallLocationActions.ts"
      issue: "await openDialog unbounded; Move busy look only from is.moving"
    - path: "src/frontend/screens/Game/GamePage/components/InstallTab/LocationRow.tsx"
      issue: "busy state ignores moveRow.phase"
  missing:
    - "Pass the main window as explicit parent (or use rfd's parentless runModal path) in rpc_dialog_open; raise/show the main window first"
    - "Destroy or never parent to the hidden login webview window"
    - "Log dialog_open present/return in the shell"
    - "Drive the Location row busy look from the row phase too, so a stuck picker is visible"
  debug_session: .planning/debug/epic-move-no-folder-picker.md
