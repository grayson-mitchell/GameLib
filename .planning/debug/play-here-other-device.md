---
status: investigating
trigger: "The \"Playing on another device\" dialog has no \"Play here\" option, so taking over from the PC means walking over to it"
created: 2026-11-28
updated: 2026-11-28
source_todo: .planning/todos/pending/2026-11-22-play-here-on-the-other-device-prompt.md
predecessor: .planning/debug/resolved/bridged-launch-kicks-other-session.md
---

## Symptoms

- expected: With another device (the PC) of the same Steam account playing, pressing Play on a bridged game shows
  "Playing on another device" with a primary "Play here" next to Cancel. "Play here" stops the other device's game
  (Steam's own IClientUser::BKickOtherPlayingSession, as Mac Steam's prompt does), waits until
  `--steam-playing-session` reads clear (bounded), then launches on the Mac. Both devices stay signed in: no
  "Logged In Elsewhere" in connection_log on either, and the Mac game launches with Friends.
- actual: The dialog offers Cancel only. The user must walk to the other device and quit its game, or set
  `GAMELIB_STEAM_OTHER_SESSION_CHECK=off`, which brings back the unmediated kick.
- errors: none (by design).
- timeline: By design since fb7f9b243 (debug session bridged-launch-kicks-other-session, resolved 2026-11-22). The
  operator shipped tell-and-cancel (Option B) and filed this as Option A.
- reproduction: Play any game on the PC on the same Steam account, then press Play on a bridged game in GameLib on
  the Mac (`pnpm tauri:dev`).

## Constraints (from the todo and predecessor session)

- New helper subcommand calls BKickOtherPlayingSession the same way `--steam-playing-session` calls
  BIsOtherSessionPlaying (native/steam-bridge/helper/gamelib_playingsession.h): RTTI-checked IClientUser,
  function-ID-matched slot, never a hard-coded slot.
- Keep the cwd/env hardening (chdir "/", unset SteamAppId/SteamGameId/SteamOverlayGameId). An attach Steam tracks as
  a game is itself a kick. NEVER run the helper from the repo root (gitignored steam_appid.txt = 480 caused the
  05:53:47 kick in the predecessor session).
- BKickOtherPlayingSession's signature and side effects are inferred from client strings, not measured. Measure on a
  throwaway run first, with the operator at the PC (checkpoint).
- Rust/sidecar conventions: any spawn goes through the existing helper runner (bounded timeout); fake-HOME rule for
  new spawn tests (Skill gamelib-conventions). Live tests: `pnpm tauri:dev`, never `tauri:dev:run`; restart dev
  after sidecar changes.
- Files: native/steam-bridge/helper/gamelib_playingsession.h, native/steam-bridge/helper/bridge_helper.c,
  src/backend/storeManagers/steam/bridge/otherSessionPlaying.ts, src/backend/storeManagers/steam/bridge/helperProcess.ts,
  src/backend/storeManagers/steam/gameBridgeLaunch.ts,
  src/frontend/screens/Game/GamePage/components/SteamBridgeSetup.tsx, gamelib.json locale.
- OPERATOR DECISION 2026-11-30 (decision checkpoint, verbatim answers): "Measure once more (Recommended)" (both
  devices signed in and idle, one diagnostic-only unguarded kick from a scratchpad build, never shipped), and "If
  'Play here' ends up signing the other device out and closing its game without a save prompt, is that acceptable for
  the product? Yes, with clear wording". This RELAXES the Symptoms requirement "both devices stay signed in": a
  whole-session kick of the other device is now an acceptable outcome, shipped with clear sign-out copy (option 1), and
  no longer leads to closing the todo. What is still required: the Mac stays signed in with Friends, the Mac game
  launches, nothing is kicked on the Mac side, and the dialog states plainly that the other device's game closes without
  a save prompt and that device is signed out.

## Current Focus

hypothesis: Calling IClientUser::BKickOtherPlayingSession from a read-only, non-game-tracked helper process stops the
  other device's game without logging either session off, after which BIsOtherSessionPlaying reads 0 and a bridged
  launch proceeds without a kick.
test: operator-attended live measurement with the PC playing a throwaway game on the same account:
  `GL_KICK_OK=1 sh <scratchpad>/pk/measure-kick.sh` (baseline read, dry run, `--steam-kick-other-session --wait 20`,
  three reads after, Steam log deltas). Helper commit 28988b249 (`--steam-kick-other-session`); binary under test is
  `<scratchpad>/pk/helper-new`, built from that source.
expecting: kicked 1; returned 1; stillPlaying 0 (cleared 1) within a few seconds; the PC's game closes and the PC stays
  signed in; connection_log shows no `Logged In Elsewhere` / `RecvMsgClientLoggedOff` on the Mac; no new gameprocess_log
  tracking line for the helper. Any of: PC signed out, Mac signed out, stillPlaying never reaching 0, returned 0 with the
  game still running = hypothesis refuted, Option A needs another route.
next_action: CHECKPOINT REACHED (human-action), 2026-11-30 18:28: ARMED for the playing case, waiting for the operator's "ready".
  Operator decision (verbatim): "Try the playing case once (Recommended): sign the Mac in, then start a throwaway game on the PC,
  reply "ready" if both stay signed in; guarded script kicks once." The Mac was already signed back in at 18:27:18. Nothing was
  kicked. The guarded script `<scratchpad>/pk/measure-kick.sh` (helper `<scratchpad>/pk/helper-new`, repo source of commit
  28988b249, unchanged since) was checked: with the PC idle it aborts exit 3 ("baseline does not say another session is playing");
  it aborts exit 4 without GL_KICK_OK=1; helper-new has no unguarded flag (unknown-argument, rc 64). On "ready": run
  `GL_KICK_OK=1 sh <scratchpad>/pk/measure-kick.sh` ONCE from "/", then ask: did the PC game close, did PC Steam stay signed in,
  did the Mac stay signed in with Friends, any dialog on either. Also record whether the PC showed a launch prompt when the game
  started (a prompt with the Mac idle points to a stale claim; if so the operator should CANCEL it and tell us). Do NOT run
  measure-idle-kick.sh again. No app wiring until the playing case is read.
bug_class: Bohrbug (feature gap, deterministic; no SBFL: no failing test)

## Evidence

- timestamp: 2026-11-28 (session 1)
  checked: slot scan of the current Mac Steam build (steamclient.dylib dated Nov 13 15:05, 260 IClientUser slots) with the 084 probe `scan` mode, copied to the scratchpad, run from cwd "/" with SteamAppId/SteamGameId/SteamOverlayGameId unset (attach only, no method called)
  found: BLoggedOn slot 4 fid 0x65850106; BIsOtherSessionPlaying slot 221 fid 0x77870812; BKickOtherPlayingSession slot 222 fid 0x6a30922a. Each high half (0x6585 / 0x7787 / 0x6a30) matches exactly one slot in the scan.
  implication: the kick method resolves uniquely by function-ID high half 0x6a30, the same way the read does. The predecessor's slot map (084 slotmap.txt) put the pair at 220/221 on the older 259-slot build; the slot index moved by one, which is why the helper must never hard-code it.

- timestamp: 2026-11-28 (session 1)
  checked: otool -arch arm64 -tV disassembly of the BKickOtherPlayingSession proxy at 0x8e62c8 against the BIsOtherSessionPlaying proxy at 0x8e6134 (both in steamclient.dylib, same build)
  found: the 0x6a30 proxy serialises ONLY the user handle (`ldr w8,[x19,#8]`) and the two IPC ids (0x6a30922a, interface id 0x6ae5f48a); no further argument is written. It then reads the response, checks the return tag byte == 0xb, reads ONE byte into [sp+7] and returns it (`and w0,w19,#1`). Contrast the 0x7787 proxy, which also serialises `x1` as a 4-byte out pointer. Signature: `bool BKickOtherPlayingSession(void)` (this = IClientUser*, no other args, bool result).
  implication: the helper calls it as `(((int (*)(void *))uvt[slot])(cu) & 0xff) != 0` with no out pointer. A wrong guess here (extra argument) would be harmless to the proxy but the no-argument shape is what the proxy actually serialises, so no argument is passed. What the bool means (kick sent vs kick accepted), what the CM does on receipt (stop only the other game vs log the other session off), and whether it blocks until the other session has stopped are NOT readable from the proxy: they are the live measurement.

- timestamp: 2026-11-28 (session 1, implementation of the measurable half)
  checked: wrote `--steam-kick-other-session [--dry-run] [--wait 0..30]` in native/steam-bridge/helper/gamelib_playingsession.h (+ dispatch in bridge_helper.c), committed as 28988b249. Compiled to the scratchpad with the repo's flags (`clang -O2 -Wall -Werror=uninitialized -arch arm64`, no warnings from the new header). Ran against the live Mac Steam from cwd "/", with the kick NEVER invoked (only `--dry-run` and argument-rejection arms while the PC was not playing): `--steam-playing-session` -> `{"result":"ok","loggedOn":1,"otherSessionPlaying":0,"otherAppId":0}`; `--steam-kick-other-session --dry-run` (and with `--wait 5`) -> `{"result":"ok","loggedOn":1,"otherSessionPlaying":0,"kicked":0,"reason":"nobody-playing"}`; `--wait` / `--wait 31` / `--wait x` / `--wait 123` / `--bogus` -> usage lines, exit 64.
  found: all three slots resolved uniquely (a miss would have answered `method-unverified:*` before any read), the kick slot passed the BIsOtherSessionPlaying + 1 adjacency guard, and the helper added no new gameprocess_log tracking line (last line still the 17:39:31 AppID 1297900 exit, i.e. the cwd/env hardening holds for the new subcommand).
  implication: the resolution half is proven on the current build; the call itself, and everything it does to the CM, is not measured. The guard (kick only when BLoggedOn 1 AND BIsOtherSessionPlaying 1) means the kick cannot fire on an idle account, so the measurement needs the PC playing. `pnpm jest steamPlayingSessionHelper.test.ts`: 16/16 (13 new: steamclient-missing x5 incl. --dry-run/--wait, unknown-argument x3, bad-wait x5, under a fake HOME).

- timestamp: 2026-11-28 (session 1)
  checked: scratchpad/pk/measure-kick.sh abort path, run without GL_KICK_OK
  found: baseline read 0 -> the script printed `ABORT: baseline does not say another session is playing; nothing was kicked` and exited 3; a baseline of 1 without GL_KICK_OK=1 aborts with exit 4.
  implication: running the script can only kick when the operator has confirmed (GL_KICK_OK=1) AND the helper itself reads the PC playing.

- timestamp: 2026-11-30 18:10-18:13 NZDT (session 2, session manager; operator at the PC)
  checked: operator reply to the human-action checkpoint ("PC is playing a game now, mac steam signed out as soon as confirmed on pc. go ahead"), then read-only `--steam-playing-session` from cwd "/" (AppID env unset) and ~/Library/Application Support/Steam/logs/connection_log.txt. The kick was NOT invoked (measure-kick.sh not run).
  found: Mac connection_log line 10538 `2026-11-30 18:10:50 [Logged On, 4, 1507] RecvMsgClientLoggedOff('Logged In Elsewhere')` followed by `ConnectionDisconnected() not auto reconnecting due to Logged In Elsewhere` (Mac session 1507 had been logged on since 17:44:58). The Mac was NOT playing anything: its last game (AppID 22000 World of Goo) exited 17:57:00, and gameprocess_log has no tracking line after that, so the helper, GameLib and any bridged game were not involved. Since 18:10:50 Mac Steam cycles Connecting -> Connected -> `RecvMsgClientLogOnResponse() 'Try another CM' / 'Failure', ignored since we're not waiting for a logon response` every ~70 s (18:11:59, 18:13:10) and never logs on by itself. The helper reads `{"result":"ok","loggedOn":0,"otherSessionPlaying":null,"otherAppId":null}` at 18:12:01, 18:12:38, 18:13:26.
  implication: (1) the baseline is loggedOn 0, so the measurement cannot run: BLoggedOn must be 1 for the kick to arm, and measure-kick.sh would abort. (2) The PC taking the play slot (or signing in, the operator did not say which) logged the whole Mac session off with no kick from the Mac side. That is the same "whole session, not just the game" resolution the predecessor saw (Mac 19:16 and 19:57, PC 19:50), here caused by the PC's own action. It bears on the hypothesis: BKickOtherPlayingSession may stop only the other game (what Mac Steam's own prompt is designed for), but the CM's handling of a play claim by a second session can drop a session. (3) Open for the operator: did the PC show a prompt before the Mac dropped, and was the PC freshly signed in at that moment or already signed in and idle before the game started? A fresh PC sign-in kicking the Mac is a different mechanism from the PC starting a game. (4) The Mac stays signed out until the operator signs in again in the Steam UI (state is WaitingForCredentials, no auto-retry of the logon).

- timestamp: 2026-11-30 18:10-18:18 NZDT (session 2, session manager; operator at the PC and Mac). The kick was never invoked.
  checked: operator answers to the second checkpoint (verbatim): "1. was a prompt before the game started. 2. steam was signed in, both pc and mac showed friends logged in. 3. the prompt. 4. singed back in on mac, steam logged out on pc". Mac connection_log, gameprocess_log, console_log, streaming_log, cloud_log, remote_connections and ~/Library/Logs/GameLib/gamelib.log from 17:57 to 18:18; read-only `--steam-playing-session` from cwd "/"; `strings -a` over steamclient.dylib (Nov 13 build).
  found: (1) Both PC and Mac Steam were signed in and showing Friends before the PC game. Valve's own PC client then showed a prompt before launching, and confirming it dropped the whole Mac session at 18:10:50 (`RecvMsgClientLoggedOff('Logged In Elsewhere')`, no auto-reconnect). (2) The Mac was idle: AppID 22000 exited cleanly at 17:57:00 (console_log `Game process removed`, cloud AutoCloud complete, streaming_log `game stopped`), gameprocess_log has no tracking line between 17:57:00 and 18:17:44, gamelib.log shows no Steam helper spawn or signed-in Steam logon in that window (only Legendary/GOG/connectivity lines and one anonymous-session WS reset at 18:00:48), and the only Mac Steam activity near 18:10 is a cloud sync-down for AppID 2371090 at 18:09:10 and `steam://open/friends` at 18:09:12. No stale Mac claim is visible. (3) The operator signed Mac Steam back in at 18:17:44 (`LogOn() called; already connected, sending credentials`, JWT issued 18:17:43, `RecvMsgClientLogOnResponse() 'OK'`, gameprocess_log `SSGL: logged on while running`) while the PC game was running, and that logged the PC session out. The helper now reads `{"result":"ok","loggedOn":1,"otherSessionPlaying":0,"otherAppId":0}` (18:18): Mac signed in, PC signed out, nobody playing. (4) steamclient.dylib carries the protobuf field name `only_stop_game` alongside CMsgClientKickPlayingSession / k_EMsgClientKickPlayingSession, and Mac Steam's own resume path logs `ResumeSuspendedGames - Kicking remote session playing app %d`, `Failed to kick remote session ..., proceeding` and `Timed out kicking remote session ..., proceeding`: Steam's own kick is asynchronous and followed by a bounded wait, then proceeds.
  implication: (a) Both orderings of the "Mac signed in + PC playing" state dropped one whole session today: PC plays last -> the Mac session is logged off ('Logged In Elsewhere'), Mac signs in last -> the PC session is logged off. The state the helper needs (loggedOn 1 + otherSessionPlaying 1) was reached on 2026-11-22 (predecessor Step 1) but not today, so it is order- or condition-dependent and cannot be assumed reachable. (b) The first observation is the closest thing to a measurement of Valve's own Play here, taken from the PC side: Steam's own prompt-and-confirm signed the other device's session out, even with that session idle. If the PC prompt calls the same kick, "both devices stay signed in" is not what Steam's own kick does. That is not proven: the prompt text, and whether it was BKickOtherPlayingSession, are unknown. (c) `only_stop_game` is a possible switch between stopping a game and logging a session off, but whether BKickOtherPlayingSession sets it, and to what, is unread. (d) The prompt fired with the Mac idle and no visible stale claim, so no second bug is indicated on the Mac side; the PC's prompt trigger is unexplained.

- timestamp: 2026-11-30 18:25:00 NZDT (session 2, session manager). THE IDLE UNGUARDED KICK, run once from cwd "/" with the AppID env unset, via `GL_IDLE_KICK_OK=1 sh <scratchpad>/pk2/measure-idle-kick.sh` (helper-diag from a scratchpad copy; nothing in the repo). Output: `<scratchpad>/pk2/idle-kick-20261130-182500.txt`.
  checked: operator "ready" after signing the PC back in next to the Mac, both idle (the operator saw no sign-out message when the PC signed in). Mac Steam session 1535 had been logged on since 18:17:44 and stayed up through the PC's return (connection_log 18:17:45-18:24:59 has only routine lines; remote_connections shows the PC, BigRazer, broadcasting again at 18:23:47). Pre-read `{"loggedOn":1,"otherSessionPlaying":0,"otherAppId":0}`; the kick; reads at +0/+3/+8 s; log deltas.
  found: the kick returned `{"loggedOn":1,"otherSessionPlaying":0,"otherAppId":0,"kicked":1,"returned":1,"callMs":0,"stillPlaying":0,"unguarded":1}` (rc 0, returned 1, no measurable latency). Read at +0 s: loggedOn 1. Reads at +3 s and +8 s: loggedOn 0. Mac connection_log, the same second as the kick: `18:25:00 [Logged On, 4, 1535] RecvMsgClientLoggedOff('Logged In Elsewhere')`, `not auto reconnecting due to Logged In Elsewhere`, then the usual reconnect-without-logon cycle. So the MAC session, the caller's own, was logged off by the CM within about a second of the call. gameprocess_log: no new line; console_log: nothing matched playing|kick|elsewhere|logoff|logged. The PC's side is NOT visible from the Mac logs; the operator's answers are pending.
  implication: (a) The kick call itself works end to end (returned 1) and the CM acts on it fast. (b) With nobody playing, the logoff landed on the CALLER (the Mac), not on the idle PC as far as the Mac logs can show. That fits the helper's original guard (kick only when BIsOtherSessionPlaying reads 1) being load-bearing: an unguarded kick is itself a way to get the Mac logged off. (c) It does NOT yet say what a kick does when the PC IS playing, which is the case Play here needs. (d) Taken with the earlier drops (PC confirm dropped the Mac at 18:10:50; the Mac's sign-in dropped the PC at 18:17:44), the CM looks like it keeps one session as the winner and sends 'Logged In Elsewhere' to the other, and which one loses is not simply "the caller" or "the older logon". The PC's answers (stayed signed in? any prompt? did it also drop?) decide how to read (b). The Mac is signed out again as of 18:25:23 (helper loggedOn 0).
  operator report (verbatim, relayed, no timestamp of its own): "mac signed out". Timing read against the Mac connection_log, not the report: Mac session 1535 was logged on at 18:17:44 and still held its connection at 18:24:10 (`ScheduledAttemptReconnect() not reconnecting due to already having an hConnection`), which is after the PC's Steam was back on the LAN at 18:23:47 (remote_connections; that shows the PC client running, not when it signed in). The logoff is stamped 18:25:00, the same second as the kick, and the +0 s read straight after the call still said loggedOn 1. So the Mac was NOT dropped by the PC signing in (that would have shown as a logoff before 18:25:00, and there is none); it was dropped by or at the kick. The one caveat: a PC action at exactly 18:25:00 is not excluded by the Mac logs, only made unlikely by the operator being told to leave the PC idle. Still unasked: what the PC showed (stayed signed in with Friends? any prompt or message? did it also drop?).
  operator follow-up (verbatim, relayed): asked whether the Mac dropped before or after our call, the operator answered "after". Corroborated by the log order and the helper's own reads: the script's connection_log snapshot (wc -l = 10739) was taken at 18:25:00 immediately before the kick, and line 10739 is the routine 18:24:10 line; the `RecvMsgClientLoggedOff('Logged In Elsewhere')` is line 10740, the very first line written after the snapshot. The pre-read and the +0 s read (after the call returned, callMs 0) both said loggedOn 1; the logoff then landed within the same wall-clock second (the log and the script clock have 1 s resolution, so sub-second order is not recoverable) and the +3 s read said loggedOn 0. So: our BKickOtherPlayingSession call with nobody playing was followed within about a second by 'Logged In Elsewhere' on the CALLING (Mac) session. Nothing in the Mac logs shows the PC session at all; the PC's state and prompt are still unknown.

- timestamp: 2026-11-30 18:30-18:35 NZDT (session 2, session manager). Nothing was run; this entry is the operator's PC-side answer and the reassessment.
  checked: operator answer (verbatim, relayed) to "did PC Steam stay signed in with Friends online, any prompt or message, did the PC do anything at 18:25": "still signed in, nothing appeared". Taken with the earlier "after" answer and the connection_log order. Not answered, low priority: what the PC game at 18:10 was, and the PC prompt's exact wording.
  found: after our unguarded idle kick the PC stayed signed in and showed nothing; only the calling Mac session was logged off ('Logged In Elsewhere', 18:25:00, after the call).
  implication: (1) The idle-target reading of the hypothesis ("the kick logs the other device's session off") is eliminated for an idle other device. (2) For the playing case there are two readings the data cannot tell apart, and they predict opposite results. Reading M (victim = the session holding the play claim, requester or not): the Mac itself may have held a stale claim, which would also explain the PC prompt at 18:10:50 with the Mac idle (the CM saw an "other session playing") and the PC confirm dropping the Mac; then a kick with the PC genuinely playing should drop the PC and keep the Mac, which is exactly Play here with sign-out. Reading C (the CM logs off the requester whenever the kick is not the one the playing session's own client issues): then this call can never be Play here, and the guard would only prevent a self-sign-out. M is a hypothesis, not a finding: nothing observed yet shows a stale Mac claim (World of Goo exited cleanly at 17:57:00; the current Mac session 1535 has played nothing). (3) The helper's guard (kick only when BIsOtherSessionPlaying reads 1) held up as designed: the unguarded run is how the Mac got logged off, so the shipped path must keep the guard. (4) The discriminating measurement is the playing case itself, on a fresh Mac session that has played nothing: if the PC then shows no prompt, M's stale-claim premise gains support; if the guarded kick then drops the PC and keeps the Mac, Play here is viable with sign-out copy; if it drops the Mac, reading C holds and the call is not usable. The earlier ordering problem (PC plays last dropped the Mac, Mac signs in last dropped the PC) may be an artifact of the stale claim or of the in-session game, and is retested by the same ordering.

## Eliminated

- hypothesis: "an unguarded BKickOtherPlayingSession from the Mac, with the other device signed in and idle, logs the OTHER device's session off." Eliminated 2026-11-30 18:25: the PC stayed signed in and showed nothing (operator, "still signed in, nothing appeared"); the Mac's own session was the one logged off. Scope: this removes the idle-target reading only; it says nothing about a kick when the other device is playing.

## Resolution
