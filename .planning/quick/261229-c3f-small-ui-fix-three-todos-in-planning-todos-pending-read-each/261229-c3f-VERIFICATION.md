---
phase: quick-261229-c3f
verified: 2026-12-29T00:00:00Z
status: human_needed
score: 13/13 must-haves verified (the one gap was fixed after this check, see "Gap closed" at the end)
covered_files:
  - ".claude/skills/sketch-findings-gamelib/references/game-page.md"
  - ".planning/quick/261229-c3f-small-ui-fix-three-todos-in-planning-todos-pending-read-each/261229-c3f-PLAN.md"
  - ".planning/quick/261229-c3f-small-ui-fix-three-todos-in-planning-todos-pending-read-each/261229-c3f-SUMMARY.md"
  - "meta/__tests__/genI18nGateScope.test.ts"
  - "meta/i18nCatalogPresenceBaseline.json"
  - "meta/i18nForkTouchedFiles.json"
  - "meta/i18nGateScope.json"
  - "public/locales/en/gamelib.json"
  - "src/frontend/components/UI/HumbleRefreshFailedNotice/__tests__/HumbleRefreshFailedNotice.test.tsx"
  - "src/frontend/components/UI/HumbleRefreshFailedNotice/index.tsx"
  - "src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx"
  - "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/versionChoice.test.tsx"
  - "src/frontend/screens/Game/ModifyInstallModal/GOG/GameVersionModal.tsx"
  - "src/frontend/screens/Game/ModifyInstallModal/GOG/index.tsx"
  - "src/frontend/screens/Game/ModifyInstallModal/GOG/useGogInstallInfo.ts"
  - "src/frontend/screens/Game/ModifyInstallModal/GOG/versionChoice.ts"
  - "src/frontend/screens/Game/ModifyInstallModal/__tests__/modifyInstallInfoFailed.test.tsx"
  - "src/frontend/screens/Humble/Keys/__tests__/index.test.tsx"
  - "src/frontend/screens/Humble/Keys/index.tsx"
  - "src/frontend/screens/Settings/components/WinePrefix.tsx"
  - "src/frontend/screens/Settings/components/__tests__/WinePrefix.test.tsx"
covered_digest: "v4:sha256:a6c90f5e65840cbbb7a8d22012ddc13b6d21d52807ad65665e05e0ccec22f275"
behavior_unverified: 0
overrides_applied: 0
gaps:
  - truth: "A pinned game can always be unpinned (binding addition 2)"
    status: closed
    closed_by: d7cbe2a1f5
    reason: "A pinned GOG Linux build has no Change version… button, its Update is greyed with a tooltip pointing to that button, and Modify… no longer sends the pin, so nothing can unpin it"
    artifacts:
      - path: "src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx"
        issue: "Line 213 disables Update on any pinned game and lines 218-220 hide the button when canChange is false"
      - path: "src/frontend/screens/Game/ModifyInstallModal/GOG/versionChoice.ts"
        issue: "Line 49 canChange is false for Linux while line 50 pinned can be true"
      - path: "src/frontend/screens/Library/components/InstallModal/DownloadDialog/index.tsx"
        issue: "Line 376 sends selectedBuild whatever the platform, and the value survives a switch from Windows to Linux; gamelib-gog install.rs then writes pinnedVersion true"
    missing:
      - "Offer the unpin for a pinned Linux build (or do not grey Update and name the button when canChange is false)"
      - "Do not send a build for a Linux install"
      - "A test for a Linux build with pinnedVersion true"
human_verification:
  - test: "macOS or Windows, GOG game with more than one version: Change version…, switch on, older version, Apply"
    expected: "Update runs, row reads pinned to an older version, Update greyed; still so after library refresh and restart, with no update badge"
    why_human: "Needs GOG, gogdl and the native pin push"
  - test: "Size > Modify…, change language on the pinned game; then Change version…, switch off, Apply"
    expected: "Language change keeps the version; switching off updates to newest and reads up to date; installed DLC stays"
    why_human: "Real update run"
  - test: "Open Change version… on an unpinned game that is behind and decide whether Apply with nothing changed, which downloads the newest, is clear enough"
    expected: "Operator accepts, or asks for wording"
    why_human: "UX judgment"
  - test: "Four row buttons at the narrowest window width"
    expected: "Wrap cleanly"
    why_human: "Visual"
  - test: "Wine prefix help, click and Enter on WinePrefix FAQ (macOS with Wine, or Linux)"
    expected: "Page opens once in the browser; app does not navigate"
    why_human: "Real webview"
---

# Quick 261229-c3f Verification Report

**Goal:** Fix three UI todos (Humble "from ago", WinePrefix FAQ link, GOG version choice on the Version row), with regression tests.
**Status:** gaps_found
**Re-verification:** No

## Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Version row of a GOG Windows/macOS build has Change version… | VERIFIED | VersionRow.tsx:218; versionChoice tests |
| 2 | Older version + Apply queues and pins; switch off + Apply updates to newest and unpins | VERIFIED | GameVersionModal.tsx:87-118; tests |
| 3 | Version and channel gone from Modify…; language, DLC, REDmod stay | VERIFIED | GOG/index.tsx |
| 4 | Language/DLC change keeps a pinned version and pin | VERIFIED | GOG/index.tsx:93-103, no pin call |
| 5 | Pinned row says so, says when older, never up to date/available | VERIFIED | VersionRow.tsx pinnedText; tests |
| 6 | Update greyed on a pinned game, tooltip points to Change version… | VERIFIED | VersionRow.tsx:213 (see gap for Linux) |
| 7 | No button for Epic, Amazon, Steam, sideload, GOG Linux | VERIFIED | versionChoice.ts; tests |
| 8 | Humble never-succeeded refresh says so, no "older data" | VERIFIED | Keys/index.tsx:683; HumbleRefreshFailedNotice/index.tsx:27,76 |
| 9 | FAQ line is an underlined, keyboard-reachable link that opens the browser | VERIFIED | WinePrefix.tsx; tests |
| A1 | Unpinned stays unpinned unless switched on | VERIFIED | GameVersionModal.tsx:67-77; test |
| A2 | A pinned game can always be unpinned | FAILED (partial) | See gap |
| A3 | Switching on keeps the installed version | VERIFIED | GameVersionModal.tsx:80-85; test |
| A4 | A failing eslint fails its verify | VERIFIED | Both eslint commands re-run alone: exit 0, 31/35 and 2/2 warnings |

## Checks asked for

**Values the old dialog sent.** Nothing lost in the ordinary case. The new update omits `installDlcs` and `installLanguage`; `pick` (downloads_runners.rs:276) drops absent keys and `update.rs` keeps the installed ones, so no DLC is uninstalled. Branch and build are sent as before. The private channel password is read from the store by `password_of`. One narrow difference: the old dialog replaced the language if the chosen channel did not list it; the version dialog does not.

**Apply on an unpinned game with nothing changed.** Queues an update to the newest, as the old dialog did (`gameBuild = selectedBuild || builds[0]`, differs from installed). The dialog shows only the switch and Apply, so clarity is a human item.

**Game that cannot be unpinned.** The gap below. Also, if the dialog's first read of the install details fails (offline with nothing cached), it shows Retry and no off switch. The old dialog also needed that read, and the plan asks for the Retry line, so this is not counted.

**Pinned game updated elsewhere.** The backend update check skips pinned games (updates.rs:160), and pinning drops the game from `gameUpdates` and localStorage, which covers the library card, Console mode and the pre-play prompt. No separate "update all" was found in the frontend.

**FAQ link.** `preventDefault` stops navigation, the opener plugin has `open_js_links_on_click(false)`, and no global anchor handler was found, so it opens once.

**Already present, not from this item.** Choosing "Disabled" to leave a beta channel keeps the stored channel. The plan lists it as needing its own todo; no such todo was found in `pending/` by name.

## Gap

A pinned GOG Linux build is stuck. Reach: in the install dialog, pick a Windows build with "Keep the game at specific version", switch the platform to Linux, install. Before this item, Apply in Modify… unpinned such a game (its build id is empty, so it sent pin false). Found by reading the code, not reproduced by running it.

## Tests and commands

- Jest, InstallTab, ModifyInstallModal, Humble Keys, HumbleRefreshFailedNotice, Settings components: 33 suites, 498 tests passed.
- `pnpm codecheck`: exit 0. The two eslint commands: exit 0.
- Full suite and meta gates not re-run.

## Anti-patterns

None blocking found in the item's code.

_Verifier: Claude (gsd-verifier)_

## Gap closed (added by the orchestrator, 2026-12-29)

`d7cbe2a1f5` fixes the gap: a pinned GOG Linux build now has the Change version… button (`canChange` is `platform !== 'linux' || pinned`), its dialog
shows only the switch that turns the pin off, and that Apply sends no build. Two tests were added and seen failing first. The text above is the
verifier's own, written before the fix. The verifier did not run again; the two touched suites, the full jest run and the type check passed after it.
