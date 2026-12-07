---
created: 2026-12-07T00:00:00.000Z
title: "Amazon game page stays on the Install view after an install finishes (page ignores the Amazon library)"
area: ui
files:
  - src/frontend/screens/Game/GamePage/index.tsx (lines ~119-121 account hooks; ~285 and ~341 effect deps)
  - src/frontend/state/accountHooks.ts (useAmazonAccount exists at ~134)
severity: medium
platform: windows
ready: code
status: CLOSED
closed: 2026-12-07
closed_by: 'quick 261207-hqh'
---

## Problem

Found in the 90.3 checkpoint on Windows 11, installing Kiborg (Amazon, runner `nile`). While the
game page was open, the install finished (download queue and log all reported done) but the page
kept showing the not-installed view. Navigating to the library showed it installed, and re-entering
the game page showed it installed too. Only the already-open page was stale.

Log order at the end of the install:

```
[Library] nile <id> status done: renderer says installed=false
[Nile] install end for <id>: library says installed=false
[DownloadManager] Finished Installation ... removed from download manager
[Nile] Refreshing library... / Game list updated, got 3 games
```

So the library store only learns the game is installed from the refresh that runs after install end.

## Cause

`GamePage` subscribes to `useEpicAccount()`, `useGogAccount()` and `useSteamAccount()` only
(`index.tsx:119-121`). Its `updateGameInfo` effect refetches `getGameInfo()` on
`[status, gog.library, epic.library, steam.library, isMoving]` (`:285`), and a second effect
depends on `epic.library` and `gog.library` (`:341`). There is no `useAmazonAccount()` and no
`amazon.library` dependency, so when the Amazon library refresh lands, the open page's local
`gameInfo` is never refetched. The Steam case was fixed the same way under GAP-17
(`:277-284`).

## Suggested fix

- Add `const amazon = useAmazonAccount()` and put `amazon.library` in both dependency lists, next
  to `gog.library` and `epic.library`.
- Add a test beside the existing GamePage ones: a library update for the `nile` runner triggers a
  `getGameInfo` refetch.
- Optional follow-up: `install end ... library says installed=false` means the install-end log
  line runs before the refresh; a refresh before the `done` status would make the state correct
  without relying on the page watching the library.
- Verify live on Windows: install an Amazon game with its page open and watch the page flip to
  Play on completion.

## Resolution 2026-12-07: fixed in quick 261207-hqh

`GamePageContent` now subscribes with `useAmazonAccount()` and lists `amazon.library` in the dependency arrays of
both the `updateGameInfo` and `updateConfig` effects, next to `gog.library` and `epic.library`. The GAP-17 comment
now covers Amazon too. An open Amazon game page therefore refetches `getGameInfo` when the post-install
`[Nile] Refreshing library...` lands in the store, and flips from Install to Play.

The new test `src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx` mounts the real page
and asserts a library change for each of epic, gog, amazon and steam triggers a `getGameInfo` refetch. The amazon
row was red before the fix (1 failed, 4 passed) and is green after it.

- **Owed live check** (not gated here): on Windows, install an Amazon game with its page open and watch the page
  flip from Install to Play when the install completes.
- **Still open**: the todo's optional follow-up of refreshing the library before the `done` status is sent, so the
  state is correct without the page watching the library, was not done here.
