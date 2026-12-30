---
created: 2026-12-12T00:00:00.000Z
title: "Bottled Steam Setup does not hand off after SteamSetup.exe: weak ready signal, stuck button, manual installer"
area: steam-launch
files:
  - src/frontend/screens/Game/GamePage/components/SteamBottleSetup.tsx
  - src/frontend/state/SteamBottleSetup.ts
  - src/frontend/screens/Game/GamePage/components/MainButton.tsx
  - src-tauri/crates/gamelib-steambridge/src/bottled/provision.rs
  - src-tauri/crates/gamelib-steamlaunch/src/install_route.rs
severity: medium
platform: macos
ready: live-gate
---

## Problem

Found in 96.3 UAT (tests 8 and 9, deferred by the operator 2026-12-12) while running a
first-time bottled Steam Setup from XCOM: Enemy Unknown (200510). Readiness detection itself
works (96.3-20/21, UAT tests 6 and 7 pass); everything around it is weak.

1. **Weak ready signal.** When `steamBottleStatus` reports provisioned, the banner only swaps
   its top line to "Steam is installed in the bottle." while the body still shows the install
   instructions (untick "Run Steam", log in to Steam in the window that opens). The title states
   something the rest of the banner contradicts. Operator: "statement is false and not describing
   what the text is for."
2. **Banner does not stack** with the other bottom-right toasts (sketch-findings toast/notice
   stack).
3. **Stuck game page.** The page button shows a spinner and "Setting up Steam…"
   (`isSteamBottleSetupActiveFor` = the banner's `isOpen`) until the operator clicks **Done**.
   After the install the page and button should update by themselves.
4. **No hand-off.** Nothing starts bottled Steam after the installer (the banner tells the user to
   untick "Run Steam" and promises GameLib will start it, but nothing does), so Steam's first-run
   client update (hundreds of MB) and login never begin and show no progress. The install that
   triggered Setup was dropped ("Installation of 200510 deferred to setup — nothing was installed")
   and does not resume. The operator read the idle wait as a slow download and asked for a
   download bar.
5. **Manual installer.** Ideally Setup installs Steam without the operator clicking through
   SteamSetup.exe at all. Operator: "might need to spike something here".

## Solution

Not decided. Minimum: on provisioned, close or replace the banner with an accurate "Steam is
ready" state, update the game page without Done, and resume the deferred install/launch. Then
start bottled Steam for its first-run update + login with visible progress. Spike first whether
SteamSetup.exe (NSIS) can run silently (`/S`) in the CrossOver bottle and whether the first-run
self-update's progress can be read (e.g. bootstrap log under the bottle's `Steam/logs`).

## Progress

Quick 261223-ujg closed items 1 to 3 and the deferred-install half of item 4:

- Item 1 (weak ready signal): the setup notice now reads "Steam is ready" with a body that agrees,
  and no installer instructions under it.
- Item 2 (no stacking): the notice is a slot in the shared bottom-right `NoticeStack`; the
  self-positioned banner is gone.
- Item 3 (stuck game page): the page button leaves "Setting up Steam…" on its own once the bottle
  is ready or setup errors, with no Done click.
- Item 4, deferred install: the install that triggered Setup resumes once, with its
  Windows-via-bottle override and opt-in DLC list, when the bottle becomes ready.

Quick 261230-bsh closed the rest in code:

- Item 5: `SteamSetup.exe /S` installs with no window (measured in a throwaway bottle: exit 0 in about 2 s).
- Item 4, hand-off: GameLib starts Steam after the installer, brings its sign-in window forward, and closes Steam after
  the sign-in so the first Play reads the new manifest. The deferred install resumes then.
- Progress: the notice shows Steam's own update as a percent with a bar, read from `Steam/logs/bootstrap_log.txt`.

## Resolution: live run passed 2026-12-30

Asguaard (332380) on the forced bottled route, no `GameLibSteam` bottle at the start, `pnpm tauri:dev` from the task's
worktree. From `gamelib.log` and the bottle's Steam logs:

- 14:20:23 silent installer ended with code 0 and Steam was started; it updated itself twice (done 14:21:21).
- 14:21:27 sign-in asked for, 14:21:29 its window raised, 14:21:40 signed in, 14:21:48 Steam closed, ended `Done`.
- 14:21:51 the deferred install resumed by itself, finished 14:22:04 (manifest StateFlags 4).
- 14:22:15 Play: Steam logged on with the stored sign-in and started the game (seen running 14:22:30).

The operator reported the run done. How the notice looked at each step was not reported in detail.
