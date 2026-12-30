---
created: 2026-12-22T00:00:00Z
title: Apple Passwords autofill in the login window loses its keyboard the second time it is used
area: auth
severity: minor
platform: macos
ready: live-gate
files:
  - src-tauri/src/login_window/sheet.rs
---

## Problem

Phase 98.5 live gate, item 49, launch 25 (operator): in the login window, the second and later times Apple Passwords autofill is
used, the keyboard is disabled in its list (a beep), so the search cannot be typed in, though scrolling works. The first use
works. Long-standing, not from this phase.

## Fix direction

Reproduce on the operator's Mac first and note whether the login window is a sheet or a free window each time, and which window
holds key status when the Passwords panel opens. The spike findings on macOS login-window UX (modal attachment, Keychain autofill
channels) in `Skill("spike-findings-gamelib")` are the starting point; a key-window handback after the first panel closes is the
likeliest class, but that is a guess until the reproduction shows it.

Source: the `test: 49` gap entry in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).

## Closed (2026-12-30): macOS bug, not GameLib

Reproduced on macOS 27.2.1 in the GameLib dev build (Amazon login sheet) and in Apple's TextEdit. No GameLib code changed.

- The Passwords list is a separate Apple process, `AutoFillPanelService`. Its search box takes the keyboard by itself only when
  the list has just shown its Touch ID prompt. Later uses skip that prompt, so nothing in the list has the keyboard.
- Clicking the search box before typing worked on every such open. Typing first beeped, and a click afterwards rarely helped.
- The key-window handback guessed above is not the cause: the list became the frontmost app on every open, good or bad.

**Workaround:** click the search box before typing. If it already beeps, click back on the login window and open the list again.

Also seen: in the dev build the list goes back to the search instead of the account just used. The same test app did this only
when run without a bundle ID, which is how `tauri:dev` runs. A packaged GameLib should remember the account; not checked.

Details: `.claude/skills/spike-findings-gamelib/references/login-window-ux-macos.md`, section 3.
