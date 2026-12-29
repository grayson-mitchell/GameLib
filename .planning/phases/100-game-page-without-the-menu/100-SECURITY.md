---
phase: "100"
slug: "game-page-without-the-menu"
status: draft
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 1
asvs_level: 1
created: "2026-11-22"
---

# Phase 100 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.
> Register authored at plan time (`<threat_model>` in all 26 plans); verified at ASVS L1 (grep depth) by `/gsd-secure-phase` during the 2026-11-22 re-verification.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| renderer → sidecar IPC | Install-tab, danger-zone, cloud-sync and shortcut actions invoke existing sidecar channels (shapes unchanged) | appName, runner, picker-chosen paths, sync type |
| renderer → OS / browser | Open folder, store link, ProtonDB link and Show in Steam leave the app | install path (user's own), fixed-origin URLs |
| shell invoke timeout | `LONG_RUNNING_CHANNELS` in `src-tauri/src/main.rs` exempts moveInstall / changeInstallPath / steamRemoveAllCopies from the 60 s cap | none (timing only) |
| errors → UI vs log | raw rejections go only to console / `window.api.logError`; rows show fixed translated text | error text (may carry paths) |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-100-01 | I | RowFailure / reportRowActionFailure | medium | mitigate | inline failure text is a fixed translated string; the raw error goes to console.error (as an argument, never interpolated into UI) and window.api.logError only (keeps T-34.2-52) — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-02 | T | toggleShortcuts answer handling | low | mitigate | state set from `result === true` only; a malformed reply cannot flip the switch; contradicting answers mark the row failed — *evidence:* `shortcutsToggle.ts:63` `setHasShortcuts(result === true)` | closed |
| T-100-03 | D | switch busy state | low | mitigate | setBusy(false) stays in finally; useRowAction never rethrows, so a rejection cannot leave a row stuck pending — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-04 | T | CategoryPopover handleNewCategory | medium | mitigate | validateNewCategoryName trims and rejects blank and existing names before addCategory, so setCustomCategory can never replace an existing category's game list (ASVS V5) — *evidence:* `CategoryPopover.tsx:42` `validateNewCategoryName`; `categoryName.test.ts` green | closed |
| T-100-05 | I | category chip / option rendering | low | mitigate | names render as React text children only; no dangerouslySetInnerHTML anywhere in LeftCard — *evidence:* source gate `leftCardSource.test.ts` (no `dangerouslySetInnerHTML`) green | closed |
| T-100-06 | T | category keying | low | mitigate | categoryKeyFor builds the `${appName}_${runner}` key CategorySettings uses, so the page and the modal edit the same list — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-07 | T | usePlayTime server value | low | accept | display-only; the existing TimeContainer logic (raise-only, numeric) moves unchanged, rendered as React text — *evidence:* accepted (see log) | closed |
| T-100-08 | T | StoreBadgeLink | low | mitigate | keeps ⋮'s in-app NavLink to /store-page?store-url= (the store page's existing handling applies); no window.open or external launch is added — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-09 | I | Edit details dialog | low | accept | reuses EditGameDialog unchanged; no new data surface — *evidence:* accepted (see log) | closed |
| T-100-10 | T | useInstallLocationActions paths | medium | mitigate | paths come only from useOpenDialog's directory picker (census-enforced); the backend's assertPlausibleAbsolutePath guard on moveInstall is unchanged — *evidence:* `useInstallLocationActions.ts:45` `useOpenDialog` | closed |
| T-100-11 | I | Location/Version inline failures | medium | mitigate | fixed translated failure strings; raw errors go through reportRowActionFailure to console and logError only — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-12 | I | WhatsNewLink changelog | medium | mitigate | changelog renders only through GameChangeLog (sanitize-html); no inline HTML in the Version row — *evidence:* `WhatsNewLink.tsx` renders via `GameChangeLog` only | closed |
| T-100-13 | D | repeated Move/Verify clicks | low | mitigate | FactAction ignores clicks while busy or aria-disabled; installActionGates disables conflicting actions while is.moving / is.reparing / is.updating — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-14 | T | Sync now ▾ force commands | medium | mitigate | force-download / force-upload keep the existing overwrite confirmation (needsForceConfirm gate, pinned by installTabSource.test.ts) before executeCloudSync runs — *evidence:* `CloudSavesSync.tsx:117` `needsForceConfirm` | closed |
| T-100-15 | I | Cloud saves inline failure | medium | mitigate | fixed translated failure text; raw errors and GOG stderr go to logError only (stderr logging unchanged) — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-16 | D | sync busy state | low | mitigate | useRowAction clears busy on rejection (the property cloudSavesSyncFailure.test.tsx proved, now covered by rowAction.test.ts) — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-17 | T | useUninstallActions Uninstall | high | mitigate | steamUninstallNeedsConfirm with CLOSED_STEAM_DELETE_ROUTE on rejection fails closed (confirm shown); non-Steam always shows UninstallModal; the button is disabled while playing or during any long action — *evidence:* `useUninstallActions.ts:57` `.catch(() => CLOSED_STEAM_DELETE_ROUTE)`; `steamUninstallConfirm.test.ts` green | closed |
| T-100-18 | T | Remove all copies | high | mitigate | the existing "Remove all copies?" confirm is copied verbatim and is the only path to steamRemoveAllCopies — *evidence:* `DangerZone.tsx:94` `startRemoveAllCopies` re-shows the confirm; `installTabRows.test.tsx` green | closed |
| T-100-19 | I | Show in Steam / Runs for me failures | medium | mitigate | fixed translated failure strings; raw errors via reportRowActionFailure to console/logError only — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-20 | I | LogSettings Copy log | low | accept | user-initiated copy of a log the user can already open, upload and reveal in Finder; log lines are redacted at write time by the Rust sanitiser (Phase 84) — *evidence:* accepted (see log) | closed |
| T-100-21 | D | Logs tab polling | low | mitigate | the existing 1000 ms getLogContent interval runs only while the Logs TabPanel is mounted (TabPanel renders the active tab only) and clears on unmount — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-22 | T | EosOverlaySetting install flow | medium | mitigate | handleEosOverlay copied verbatim: every EOS channel goes through callOrDeclare (never throws on decline), the "install now?" confirmation stays, and the new call-site guard pins 5 sites and 6 releases — *evidence:* `EosOverlaySetting.callSiteGuard.test.ts` green | closed |
| T-100-23 | T | transient initialTab | low | mitigate | initialTab is read only by the lazy initialiser and never persisted through rememberTab, so a right-click Logs open cannot change the remembered tab — *evidence:* `uiState.test.ts` / `tabs.test.ts` green | closed |
| T-100-24 | T | ProtonDbLink URL | low | mitigate | fixed https://www.protondb.com origin; the title is encodeURIComponent-encoded in the search fallback; ids come from app_name (Steam app id) or wiki data; opened through the existing createNewWindow helper — *evidence:* `ProtonDbLink.tsx:14-38` fixed origin + `encodeURIComponent` | closed |
| T-100-25 | E | Install ▾ Locate | low | accept | opens the existing install modal in import mode, the same door ⋮ offered; no new capability — *evidence:* accepted (see log) | closed |
| T-100-26 | R | retargeted source gates | medium | mitigate | every gate keyed to ⋮ is retargeted to the code that now holds the behaviour (EOS guard → EosOverlaySetting, long-running → useSteamShortcut, shortcuts → IntegrationRows, dialog census → useInstallLocationActions);… — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-27 | T | Uninstall confirm after the move | high | mitigate | steamUninstallConfirm.ts moves with its fail-closed tests unchanged; UninstallModal and useUninstallActions import the moved module; the full Frontend project proves it — *evidence:* `steamUninstallConfirm.ts` exports `CLOSED_STEAM_DELETE_ROUTE`; fail-closed tests green | closed |
| T-100-28 | R | 100-HUMAN-UAT.md | medium | mitigate | every item is written `result: pending` and is run by the operator through /gsd-verify-work, never marked pass by its author; each item names its decision ID so a failure traces to a requirement — *evidence:* `100-HUMAN-UAT.md`: 20/20 `result: pending` | closed |
| T-100-29 | D | LONG_RUNNING_CHANNELS (three new members) | low | accept | A wedged handler on these channels becomes a never-settling promise instead of a 60 s rejection: the trade the list already accepts for install, repair and uninstall. A crashed sidecar still drains every pending… — *evidence:* accepted; `main.rs:317-331` list + `timeout_for` tests 8/8 | closed |
| T-100-30 | T | moveInstall / changeInstallPath path argument | medium | mitigate | Unchanged: the sidecar's `assertPlausibleAbsolutePath` guard on moveInstall and the picker-only renderer flow (dialogOptionForwarding census) are untouched; this plan changes only how long the shell waits — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-31 | I | VersionRow inline failure | low | mitigate | Fixed translated message only; the raw rejection reaches console.error and window.api.logError through reportRowActionFailure, never the row text (unchanged T-100-01 path) — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-32 | E | RowFailure Retry | medium | mitigate | Retry carries retryDisabled from the action's own gate (gates.verify.disabled) and returns early when inert, so it cannot start a repair the Verify button would refuse (D-11) — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-33 | T | Location-row Retry (duplicate move against one install) | medium | mitigate | The move failure is not rendered while is.moving; RowFailure's Retry carries gates.move.disabled / gates.setFolder.disabled and returns early when inert; FactAction already ignores clicks while busy — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-34 | R | stillRunning hand-off hiding a real failure | medium | mitigate | Hand-off only when isInvokeTimeout(error) AND libraryStatus still reads 'moving' for this appName at rejection time; every other rejection still reports through reportRowActionFailure; the hand-off itself writes a… — *evidence:* `useInstallLocationActions.ts` `isInvokeTimeout` hand-off; `rowAction.test.ts` green | closed |
| T-100-35 | I | Open for third-party-managed games | low | accept | The path is the user's own install path from GameInfo, opened in the OS file manager; no new input crosses; it restores what the deleted ⋮ Browse Files already did — *evidence:* accepted (see log) | closed |
| T-100-36 | R | danger-zone invokes (unlogged failures) | medium | mitigate | Both actions run through useRowAction, so every rejection or contradicting answer goes through reportRowActionFailure to console and window.api.logError; UninstallModal's default path catches and logs; no unhandled… — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-37 | E | danger-zone Retry bypassing confirmation | high | mitigate | Retry for Remove all copies is startRemoveAllCopies (re-shows "Remove all copies?"); Retry for Uninstall is startUninstall (re-asks getSteamDeleteRoute, so UninstallModal opens unless Steam's own dialog confirms);… — *evidence:* `DangerZone.tsx:116,128` `retryDisabled` from the gates; Retry = `startUninstall` / `startRemoveAllCopies` | closed |
| T-100-38 | T | double-fire of a destructive action | medium | mitigate | Each danger button ignores clicks while its row is busy (aria-busy, aria-disabled, early return) and while the gate is disabled — *evidence:* `DangerZone.tsx:67,87` `aria-busy` + early return | closed |
| T-100-39 | I | danger-zone failure text | low | mitigate | Fixed translated messages; raw errors only in the log (T-100-01 path) — *evidence:* covered by the plan's tests (all 23 phase suites green 2026-11-22) | closed |
| T-100-40 | R | UAT items authored as passed | low | mitigate | Items 19-20 are `result: pending`; the operator runs them through /gsd-verify-work; each `expected:` ends with its D-IDs — *evidence:* `100-HUMAN-UAT.md`: 20/20 `result: pending` | closed |
| T-100-41 | D | left card grid (an oversized element hides the right panel) | medium | mitigate | `.gameMeta .store-icon > img` is fixed at 28px with object-fit contain, and both grid items carry `min-width: 0`, so no left-card content can starve the Install tab; two CSS specs pin both — *evidence:* `GamePage/index.css` `.store-icon > img` 28px and `min-width: 0` on the grid items; pinned by `gamePageActionDock.test.ts` | closed |
| T-100-42 | R | UAT item 1 authored as passed | low | mitigate | Only item 1's `expected:` line changes; its `result:` stays `issue` for the operator's /gsd-verify-work re-run — *evidence:* item 1's `result:` is unchanged in `100-HUMAN-UAT.md` | closed |
| T-100-43 | D | rpc_dialog_open / rpc_dialog_save (sheet on an off-screen window hangs the caller forever) | high | mitigate | Explicit `set_parent` to the main window, which is unminimised and shown first; the source gate pins parent-before-pick for both handlers with a pre-fix self-test — *evidence:* `dialogs.rs` `parent_to_main_window` (unminimise, show, `set_parent`) before either pick; `dialogOptionForwarding.test.ts`. There is no separate save-dialog handler any more | closed |
| T-100-44 | S | native picker attached to a third-party login webview window | medium | mitigate | The parent is always the main window by label, never AppKit's main/first window guess, so a sheet can no longer be attached to the Epic/GOG login webview — *evidence:* parent looked up by `MAIN_WINDOW_LABEL` only | closed |
| T-100-45 | I | shell picker log lines | low | mitigate | Lines record only presented / returned a path / cancelled; the picked path is never logged — *evidence:* `dialogs.rs` log lines are fixed text; the path is never interpolated | closed |
| T-100-46 | R | silent picker hang | medium | mitigate | present/return shell_log lines plus the Move row's busy look from moveRow.phase make a never-shown picker visible in gamelib.log and in the row — *evidence:* presented / returned / cancelled `shell_log` lines; `installTabRows.test.tsx` busy Move row | closed |
| T-100-47 | T | darwin removeShortcuts deleting a user's own ~/Desktop/<title>.app | high | mitigate | macDesktopItemIsOurs: a non-link Desktop item is removed or counted only while Desktop shortcuts are on; with them off only GameLib's symlink is unlinked (unlinking a link never follows it); tests pin a real Desktop directory surviving with the setting off — *evidence:* met by the Rust proof instead of `macDesktopItemIsOurs`: `remove.rs` deletes only what `proof.rs` attributes; `tests/remove.rs#a_users_own_desktop_bundle_is_kept_uncounted_and_logged_as_unproven` | closed |
| T-100-48 | T | Desktop slot rm -rf while Desktop shortcuts are on (add and remove) | critical | mitigate | Pre-existing and outside this gap's root cause; recorded by plan 100-21 as todo 2026-11-22-macos-desktop-shortcut-slot-can-delete-a-real-app-bundle (severity critical, ready code) for its own design — *evidence:* closed in code, so no todo was filed: `mac.rs` `link_desktop` and `remove.rs` refuse an item they cannot prove; `golden_add.rs#darwin_a_real_desktop_bundle_gamelib_cannot_prove_it_wrote_is_refused_not_replaced`, `remove.rs#a_users_own_same_named_app_survives_and_is_refused` | closed |
| T-100-49 | R | removal logs | low | mitigate | "removed" lines only for items that existed and were removed; a refused removal logs its file and the Privacy & Security hint — *evidence:* `remove.rs` `failed_delete` has its own log line with the hint; `tests/remove.rs#a_proven_desktop_link_that_cannot_be_deleted_is_logged_as_a_failed_delete` | closed |
| T-100-50 | I | TCC prompt with no reason | low | mitigate | NSDesktopFolderUsageDescription in src-tauri/Info.plist; packagingConfig pins it and plutil lints it — *evidence:* `src-tauri/Info.plist` (`plutil -lint` OK); `packagingConfig.test.ts` | closed |
| T-100-51 | D | + Category popover legibility in a light theme (an unreadable control is an unusable one) | low | mitigate | Surface swapped to --modal-background; 30 per-theme contrast cases pin text and hint at 4.5:1 and the outline at 3:1 — *evidence:* `LeftCard/index.css` `.categoryPopover` uses `--modal-background`; `themeTokens.test.ts` contrast cases for every built-in theme | closed |
| T-100-52 | R | UAT item 21 authored as passed | low | mitigate | Item 21 is `result: pending` with its D-ID; the parser check pins it — *evidence:* item 21 is `result: pending` | closed |
| T-100-53 | D | saves-folder lookup on page mount (a CLI run and prefix setup the user did not ask for) | medium | mitigate | The lookup runs only inside ensure(), which is called only from click handlers (Open, a sync command, turning Auto-sync on, Retry); no effect calls it — *evidence:* `paths.ensure()` is called only from click handlers (`CloudSavesSync.tsx`, `IntegrationRows.tsx`); `cloudSync.ts` has no effect | closed |
| T-100-54 | T | persisting a resolved saves folder | low | mitigate | Only backend-resolved, non-empty locations are persisted, through the same per-game settings setters ⚙ → Cloud Saves Sync uses; the empty-location placeholder ⚙ writes is never persisted from the page — *evidence:* `cloudSync.test.ts` `resolveCloudSavePaths` | closed |
| T-100-55 | T | force download / force upload | high | mitigate | The overwrite confirmation is unchanged (T-100-14) and runs before the resolve-and-sync; a render case pins showDialogModal before any sync — *evidence:* `CloudSavesSync.tsx` `handleSync` shows the dialog before `runSync`; `installTabRows.test.tsx` pins the order | closed |
| T-100-56 | R | a failed lookup or sync | low | mitigate | ensure() reports rejections through reportRowActionFailure; a sync that finds no folder throws a named error the row logs; the row shows fixed text, raw errors only in the log (T-100-01) — *evidence:* `runSync` throws a named error when no folder is found; `installTabRows.test.tsx` | closed |
| T-100-57 | T | optimistic switch claiming a state the backend never wrote (the 2026-10-12 "flip with no way back" defect) | medium | mitigate | The confirmed value is set only from the answer; the pending overlay is cleared in every driver's finally, so a contradiction or rejection reverts; render and unit tests pin the snap-back — *evidence:* `shortcutsToggle.ts`, `useSteamShortcut.ts` and `RunsForMeToggle.tsx` clear pending in `finally`; `shortcutsToggle.test.ts`, `installTabRows.test.tsx` | closed |
| T-100-58 | T | double submit while pending | low | mitigate | SwitchRow already ignores click / Space / Enter while busy; busy covers the whole call in all three drivers — *evidence:* `SwitchRow.tsx` `inert = busy || disabled` | closed |
| T-100-59 | R | a timeout reported as a failure, or swallowed | low | mitigate | A timeout logs at info level and re-reads the backend state (probe or slice) instead of showing red text; probe failures are logged — *evidence:* all three drivers branch on `isInvokeTimeout`. No renderer invoke has a timeout today, so the branch is dormant (todo 2026-12-27-nothing-times-out-a-renderer-invoke-any-more) | closed |
| T-100-60 | R | UAT item 11 authored as passed | low | mitigate | Only its `expected:` line changes; `result:` stays `issue` for the operator's re-run; the parser check pins it — *evidence:* item 11's `result:` still opens with `issue` | closed |
| T-100-61 | R | UAT truth that cannot be met (a "no Desktop prompt" expectation while Desktop shortcuts are on) | low | mitigate | Item 11 states the prompt rule per setting, and recipe step 5 explains dev-run attribution, so a legitimate one-time prompt is not judged a failure and an unexpected one still is — *evidence:* item 11 and recipe step 5 state the prompt rule per setting | closed |
| T-100-62 | T | The sync-failure Retry syncing against save files in use, or an install being moved (CR-03) | high | mitigate | Task 2 passes gates.syncNow to that Retry; the test presses the real button with is.playing and is.moving and counts syncGOGSaves calls — *evidence:* `CloudSavesSync.tsx:231` disables that Retry through `gates.syncNow`; `installTabRows.test.tsx` counts `syncGOGSaves` calls. The wider hazard is T-100-81 | closed |
| T-100-63 | T | A Retry that changes a stored setting instead of repeating the action (WR-14) | medium | mitigate | Task 3 gives Retry its own enable function and restores the value from before the attempt; tests assert no setSetting('autoSyncSaves', false) — *evidence:* `IntegrationRows.tsx` `enableAutoSync`; `installTabRows.test.tsx:2076` | closed |
| T-100-64 | D | Repeated clicks starting n lookups or opening n windows (WR-13) | low | mitigate | The open action is inert while busy; the in-flight map still joins lookups; the three-press test counts openFolder — *evidence:* `CloudSavesSync.tsx:283` busy button, `cloudSync.ts` `inFlight`; `openFolder` counted once (`installTabRows.test.tsx:1736`) | closed |
| T-100-65 | I | The raw lookup error in the row's text | low | mitigate | Fixed translated text only; the error goes to reportRowActionFailure, that is, the log — *evidence:* `cloudSync.ts:163` logs the error; the row shows `lookupFailed` | closed |
| T-100-66 | R | The row claims the shortcut is gone while Steam keeps it (WR-15) | medium | mitigate | The boolean goes from the crate to the row; tests tie it to the notification and to isAddedToSteam over a real file — *evidence:* `steam_remove` returns bool (`steam/mod.rs:463`); `shortcuts_native.rs` tests tie it to `isAddedToSteam` | closed |
| T-100-67 | T | A removal that starts deleting the user's own same-titled entry to be able to answer true | high | mitigate | proven_entry still picks the only entry touched; the refused and two-entry tests assert the other entry survives — *evidence:* `steam/mod.rs:505` still targets `proven_entry` only; the kept and two-entry tests compare the file | closed |
| T-100-68 | D | An uninstall that stops halfway because the removal answered false | medium | mitigate | Both uninstall callers map any Ok to (); Task 2 pins the sideload one, and the gamelib-app and gamelib-sideload suites stay green — *evidence:* `uninstall_native.rs:763` maps any Ok to `()`; the app and sideload suites pass | closed |
| T-100-69 | I | Paths from shortcuts.vdf errors reaching the row | low | mitigate | The answer is a bare boolean; the row shows its fixed text; details stay in the log — *evidence:* the reply is a bare boolean (`shortcuts_native.rs`) | closed |
| T-100-70 | T | A failed lookup in settings overwriting a folder the user already set with a blank | high | mitigate | gog.tsx no longer clears the list before a Retry and writes nothing on a rejection while any location is set; legendary.tsx leaves savesPath alone. Tests for opening the section and for Retry assert the setters are not called — *evidence:* `failedLookup.test.tsx` asserts the setters are not called | closed |
| T-100-71 | D | A rejection leaving ⚙ → Cloud Saves Sync searching for ever | medium | mitigate | Both sections end the loading state on every path; the tests assert the searching text is gone — *evidence:* `failedLookup.test.tsx` asserts the searching text ends | closed |
| T-100-72 | I | A path or server text in the new errors or log lines | low | mitigate | Each op answers its fixed word; the new log line names the title only; no_save_log_line_carries_a_path stays green — *evidence:* `golden_saves.rs:1638` `no_save_log_line_carries_a_path` passes | closed |
| T-100-73 | T | A GOG library refresh dropping cloud_save_enabled differently because the shared helper changed | medium | mitigate | refresh.rs and install_info.rs map the new Err to "no locations"; golden_library and golden_install stay green with no edit — *evidence:* `golden_library` and `golden_install` pass in the gamelib-gog run | closed |
| T-100-74 | T | DLC files deleted or written while the game runs, or is being verified, moved or uninstalled (WR-09) | high | mitigate | Task 1's gate covers switch, Retry and `change` itself; one test per status asserts that no update is dispatched — *evidence:* `OptInDlcRows.tsx` checks `gate.disabled` in the switch, the Retry, `change` and `recheck` | closed |
| T-100-75 | T | A DLC deleted because its install could not be checked and the kept list still says "not installed" | high | mitigate | Task 2 builds the set from the wanted state of every unconfirmed entry, and an entry stays until a read answers, also after a rejected dispatch; the tests assert the id is in the dispatched list — *evidence:* `OptInDlcRows.tsx` `change` uses the wanted state of every unconfirmed entry. A list gone stale after a remount is T-100-82 | closed |
| T-100-76 | D | Every row held busy by a throwing log call or a status that never comes (WR-11) | medium | mitigate | reportRowActionFailure cannot throw; a 10-second fallback leads to a re-read; tests cover both — *evidence:* `reportRowActionFailure` in place of `logError`; `UNSEEN_CHANGE_MS` | closed |
| T-100-77 | T | The shell accepting a DLC update for a game being moved | low | accept | Not reachable while bridge copies cannot be moved. Task 3 records the guard for Phase 101 — *evidence:* accepted (see log); todo `2026-12-28-refuse-an-optional-content-update-while-a-bridge-game-moves.md` | closed |
| T-100-78 | I | A raw error in the row's text | low | mitigate | Fixed translated text; the error goes to the log — *evidence:* fixed text `optInDlc.unconfirmed` / `failed`; the error is logged | closed |
| T-100-79 | R | A UAT item authored or edited as passed | low | mitigate | New items are pending; the check fails if an existing result, reported or severity line changed — *evidence:* 100-HUMAN-UAT.md items 22 to 24 are pending; no earlier result line changed | closed |
| T-100-80 | R | A check the operator cannot carry out, or a network left off while they need it to report | low | mitigate | Item 23 turns the network off for one click and back on before reporting; items 23 and 24 say how to provoke the failure — *evidence:* item 23 turns the network off for one click and on again before reporting | closed |
| T-100-81 | T | A sync chosen while allowed that starts after the game starts or a move begins: during the folder lookup, or from an open menu or forced-sync dialog (CR-04) | high | mitigate | Check the current gate right before the sync starts, and in the menu — *evidence:* none yet; `CloudSavesSync.tsx` `runSync` reads no gate, and neither does the backend | open |
| T-100-82 | T | Optional content list read before a change finishes and never re-read after a remount, so the next switch deletes the DLC just added (WR-18) | medium | mitigate | Re-read before each dispatch and when the game goes idle — *evidence:* none yet; `OptInDlcRows.tsx` reads on `[appName, applies]` only | open |
| T-100-SC | T | npm/pip/cargo installs (all plans) | low | accept | this plan installs no package; no legitimacy checkpoint needed — *evidence:* accepted (see log) | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

Out of scope, noted for the record: `components/CompatibilityInfo.tsx` (older code that nothing imports) still builds an unencoded `protondb.com/search?q=${title}`. Phase 100's live link is `ProtonDbLink.tsx`, which encodes the title (T-100-24).

**Architecture note (2026-12-28).** Phases 98–99 deleted the Node sidecar after rows 01–40 were verified. Where those rows name the sidecar, the Rust backend now does the work: the `moveInstall` path guard of T-100-10 and T-100-30 is `gamelib-app`'s `is_plausible_absolute_path` (`move_game.rs`). The 60 s invoke cap of T-100-29 and T-100-34 no longer exists.

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-01 | T-100-07 | display-only; the existing TimeContainer logic (raise-only, numeric) moves unchanged, rendered as React text | plan author (plan-time register) | 2026-11-21 |
| AR-02 | T-100-09 | reuses EditGameDialog unchanged; no new data surface | plan author (plan-time register) | 2026-11-21 |
| AR-03 | T-100-20 | user-initiated copy of a log the user can already open, upload and reveal in Finder; log lines are redacted at write time by the Rust sanitiser (Phase 84) | plan author (plan-time register) | 2026-11-21 |
| AR-04 | T-100-25 | opens the existing install modal in import mode, the same door ⋮ offered; no new capability | plan author (plan-time register) | 2026-11-21 |
| AR-05 | T-100-29 | A wedged handler on these channels becomes a never-settling promise instead of a 60 s rejection: the trade the list already accepts for install, repair and uninstall. A crashed sidecar still drains ev | plan author (plan-time register) | 2026-11-21 |
| AR-06 | T-100-35 | The path is the user's own install path from GameInfo, opened in the OS file manager; no new input crosses; it restores what the deleted ⋮ Browse Files already did | plan author (plan-time register) | 2026-11-21 |
| AR-07 | T-100-SC | this plan installs no package; no legitimacy checkpoint needed | plan author (plan-time register) | 2026-11-21 |
| AR-08 | T-100-77 | Not reachable while bridge copies cannot be moved; the guard is a todo for Phase 101 | plan author (plan-time register) | 2026-12-28 |

*Accepted risks do not resurface in future audit runs.*

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-11-22 | 41 | 41 | 0 | /gsd-secure-phase (orchestrator, L1 short-circuit) |
| 2026-12-28 | 62 | 62 | 0 | /gsd-execute-phase verify:post (orchestrator, L1 short-circuit; gap plans 15–21) |
| 2026-12-29 | 83 | 81 | 2 (1 high) | /gsd-execute-phase verify:post (orchestrator, L1; gap plans 22–26, and two threats from code review round 5) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [ ] `threats_open: 0` confirmed (T-100-81 is open)
- [ ] `status: verified` set in frontmatter

**Approval:** verified 2026-11-22; plans 15–21 verified 2026-12-28; plans 22–26: every planned threat closed 2026-12-29, sign-off withheld for T-100-81
