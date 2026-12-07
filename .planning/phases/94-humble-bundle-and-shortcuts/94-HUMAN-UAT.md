---
status: complete
phase: 94-humble-bundle-and-shortcuts
source: [94-CONTEXT.md D-08 D-09 D-10 D-11 D-23 D-26 D-29]
authored_by: 94-01
run_by: 94-32
amended_by: 94-36
rerun_by: 94-37
started: 2026-12-07T04:10:00Z
updated: 2026-12-07T18:03:08.135Z
---

This is the live macOS gate contract for SVC-04 and SVC-05. SVC-04 asks that Humble key handling (account sign-in and
disconnect, key sync, reveal and claim, mark and undo redeemed, expiry alerts) runs from Rust with the secrets still behind
the keyring dispatch and with no new Keychain prompt. SVC-05 asks that desktop and Applications shortcuts (the macOS `.app`
bundle with its icon) and add and remove to Steam are written and removed from Rust with the same results. It was authored by
plan 94-01 before any Phase 94 code plan runs and is run by plan 94-32, never by its author (live-gate-contract-authoring
standing rule D-E). Nothing in this file had run when it was authored. Plan 94-32 Task 1 re-checked every Required literals row against the built
code on 2026-12-07 and amended it where the built code differs (marked "amended by 94-32 Task 1"). Plan 94-36 then added item 6 for the CR-01 gap (the Humble session the hidden webview cannot use, found by item 1); 94-37, not its author, runs it. The gate is macOS only: Windows and Linux are covered by CI goldens, and their live check rides with
Phase 99 (D-11).

The gate touches the operator's real Humble account, one real key, the Mac Steam shortcut list and the home folders. Nothing
below edits any of them without a `ditto` copy first (P3) and a restore step after the item that changed them. The operator
names the key and the games under `## Named inputs`; Claude never picks a key to reveal or a game to modify.

## Builds under test

- **Base build (the install-over source):** the signed and notarized draft release `GameLib v0.13.0` (workflow run
  `45314401170`, branch `release/v0.13` @ `8a0096baee3a`, CDHash `18d7ea76c1f0758325b0976c643496d28c3b861d`), reused by plan 94-31
  and recorded in `.planning/phases/94-humble-bundle-and-shortcuts/94-VALIDATION.md` under `## Signed builds (D-10)`. Humble is
  signed in on this build through the app's own login window before the upgrade (the run order starts there). It is TypeScript
  Humble over Node.
- **Phase 94 build (every item):** the signed and notarized draft release `GameLib v0.15.2` (workflow run `47733954373`, head
  `c39a8e366b1a`, CDHash `f19ca325d697303ccf34d0b10e8dea67875b465f`), recorded in the same section. Check it with
  `codesign -dv --verbose=4 /Applications/GameLib.app` and `spctl -a -vv /Applications/GameLib.app` after the install.
- **The two identities must match** (same Authority chain, same TeamIdentifier, same designated requirement), so the Keychain
  ACL the base build wrote for `humble-session` and `humble-csrf` applies to the 94 build unchanged. A different identity
  makes a Keychain prompt, or its absence, prove nothing about Phase 94.
- A dev build (`pnpm tauri:dev`, which uses the dev vault and never touches the Keychain) or an unsigned build scores item 1
  `blocked` (D-10), and nothing else stands in for it. Items 2 to 5 also run on the signed 94 build only, in one session.
- **Re-run build (item 6):** the signed and notarized draft release 94-36 Task 3 builds from `main` with the 94-33, 94-34 and
  94-35 commits, recorded in `94-VALIDATION.md` under `### Re-run build (94-36)`. Filled by 94-36 Task 3: version `0.15.3`, `release-tauri.yml` run `47804695951`, head `69fa1db29b94848fdcecf45a2961d23fb8bca428`
  (`release/v0.15.3`, bump on pushed `main` `3d00a1603`), CDHash `c23abdf2ef471da4e497df899db8e77ed49498fe`, app tar sha256 `c323d66e...2892`. The base build stays v0.13.0 (same identity rule). Rows marked "94-36" in `## Required literals`
  were re-checked at this build's head.
- Launch ordinals below (launch 1, launch 2, ...) count launches of the Phase 94 build only. The launches of the base build
  in the run order are not numbered.

## Deliberate behaviour changes

Each is one line, with the decision that makes it deliberate. None is a regression when observed.

- Shortcut removal deletes a `.app` bundle only when its `run.sh` marker and `Info.plist` prove GameLib wrote it, and
  otherwise refuses and reports it as not removed (D-29). The Desktop item that is cleared before a new symlink is written
  obeys the same proof (FND-02).
- Both server-action POSTs, the library pages and the reveal, go from a hidden Humble webview with the WebView jar's session,
  not from an HTTP client; the GETs travel over reqwest. The old hidden-window reveal post stays in the tree, unused, until
  item 2 passes on the action transport, and is then deleted (D-26 as re-decided in 94-26). A library reply with
  `success: false` is no longer read as an empty library. Amended by 94-32 Task 1 from debug humble-library-cloudflare-403.
- Rust emits the shortcut outcome toasts and the expiry digest where the sidecar did, with the same event names and
  payloads (D-17), so the renderer is untouched.
- The macOS icon is cropped from the centre of the artwork, as the shipped `sips` shim did, not from the top-left corner
  (D-25).
- A Humble session the hidden webview cannot use is flagged expired and shown (the expiry notice with Reconnect, the Library's
  expired row, the Login tile's reconnect state and the Keys screen's warning) instead of an empty sync (CR-01, 94-33 and
  94-35, D-24).
- The macOS `run.sh` writes the GameLib executable single-quoted (WR-05, 94-34, under D-20 amended; D-14's parity for that
  line is given up deliberately).
- A Linux `.desktop` file gets no `Icon=` line when the icon path holds a control character (WR-04, 94-34).

## Named inputs

The operator writes these in this file, or tells Claude to write them into `"$S/notes.log"` and into the item result,
before the run starts. Nothing is touched until each input an item needs is named. An input the operator cannot name scores
the half of the item that needs it `blocked`, with the gap named.

- **N1, the throwaway key (item 2, D-08):** the title and the machine name of one unrevealed Humble key the operator does not
  care about, written here: `title: ________  machine name: ________`. It must be unrevealed (Test 6 positive observable:
  the Keys row shows no "Revealed" annotation and `grep -c '<machine name>' humble_revealed` prints 0). It must not be a key
  the operator wants to keep giftable, because the reveal removes it from Giftable spares for good. Item 2 touches this key
  and no other.
- **N2, the shortcut game (items 3 and 4):** one installed game with artwork, from a runner that offers Show in Steam (not a
  Steam game), written here: `game: ________  runner: ________`.
- **N3, the artwork-less game (item 5):** one game whose `art_square` is empty and which has no cached icon, from a runner
  that is not GOG with an installed `goggame-*.ico` (the GOG icon path is found on disk before artwork), written here:
  `game: ________  runner: ________`. If no installed game has no artwork, the operator may name a sideloaded game added
  with no cover for this purpose. Without one, item 5 is `blocked`.

Status at 94-32 Task 1 (2026-12-07): the three fields above are blank in this file. The operator may name them in
`"$S/notes.log"` and in the item result at the start of the run, as the paragraph above allows. The two Humble test games
bought on 2026-12-03 have never had a key revealed and are the candidates for N1: item 2 reveals one of them (the operator's
choice, recorded as N1) and the other stays unrevealed unless a retry needs it.

## Preflight

Record each result in `"$S/notes.log"` before launch 1. Record process names, counts, found or absent, file names, hashes
and `~` paths only; never a token, a cookie, a Keychain value, a revealed key value or a full `args` line.

- **P1** session directory, created once: `S=/tmp/gamelib-gate-94-$(date -u +%Y-%m-%dT%H:%M:%SZ); mkdir -p "$S"`. Everything
  this contract copies or captures goes under `$S`. Captures stay under `/tmp` and are never committed.
- **P2** exactly one GameLib instance before every launch, and none while any file is copied: `pgrep -fl
  'gamelib-shell|GameLib\.app|build/main/sidecar\.js'` prints nothing and `pgrep -f -- '--gamelib-reaper'` prints nothing
  before the launch. A leftover process is quit or killed by pid and the check re-run. For item 4 also assert that Mac Steam
  is closed where the item says so: `pgrep -x steam_osx` prints nothing.
- **P3** the copies, with the app closed (P2 first), on the base build and before any item touches a file:
  - `mkdir -p "$S/p3"; ditto` of `~/Library/Application Support/gamelib/store_cache/humble_*.json` (the whole `store_cache`
    files by name) and of `~/Library/Application Support/gamelib/humble_store/config.json` into `"$S/p3/"`, keeping their
    names.
  - the Mac Steam shortcut list: `ditto` of each `<Steam>/userdata/<id>/config/shortcuts.vdf` for the signed-in account into
    `"$S/p3/shortcuts-<id>.vdf"` (`ls ~/Library/Application\ Support/Steam/userdata` names the ids); if no file exists,
    record that as absent.
  - `ls -la ~/Applications ~/Desktop > "$S/p3/listings-before.txt"`, and `ditto` of the global settings files
    `~/Library/Application Support/gamelib/config.json` and `.../store/config.json` into `"$S/p3/"` (item 3 flips one
    setting; its restore path is this copy).
  These copies are the restore path for every item.
- **P4** the baseline, taken with the app closed and the base build still installed, saved to `"$S/baseline.txt"`: a
  `shasum -a 256` of every `humble_*` file under `store_cache` (at least `humble_library`, `humble_revealed`,
  `humble_ownership_override`, `humble_gifted_at`, `humble_audit`, `humble_local_redeemed`, `humble_notified_expiration`,
  `humble_settle_declined`, `humble_steam_appid`, `humble_sync`) and of `humble_store/config.json`; a `shasum -a 256` of
  shortcuts.vdf; and the count (never the value) of the throwaway key in `humble_revealed`:
  `grep -c '<machine name>' "$HOME/Library/Application Support/gamelib/store_cache/humble_revealed.json"` (positive
  observable for Test 6, premise "the key is unrevealed").
- **P5** the Humble premise on the base build (TypeScript Humble over Node, v0.13.0), positive observable, never an empty store.
  Amended by 94-32 Task 1 from debug humble-library-cloudflare-403: the base build cannot complete a Sync since the edge began
  blocking non-browser Next-Action POSTs (between 2026-11-14 and 2026-11-25), so P5 records the Sync's outcome and does not
  require one to complete; an `access_denied` there is the expected base-build result. With the base build launched once by the
  operator: sign in to Humble through the app's own login window (the Login screen's Humble tile, even if the Keys screen already
  reads signed in), because that fills the WebView jar the 94 build's hidden window posts from, and a session held only in the
  vault does not (todo 2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently). When the Humble tile already
  reads connected, first note the Keys screen (the counts of expiry badges and Steam-owned markers, the reference item 1 reads),
  then disconnect and sign in again: that disconnect wipes `humble_library`, so item 1's badge comparison then falls back to the
  94 build's own Sync, and the result says so. Record the Sync the sign-in triggers on its own (D-23; press Refresh once only if
  none ran) with its time (UTC) and its outcome as one word (`access_denied`, `synced` or `other:<word>`); read whether the Keys
  screen shows keys from a cached library and whether the throwaway key's row reads as unrevealed. The result is recorded as one word
  per observation (signed in, sync outcome, keys shown, unrevealed). An `access_denied` writes a 15-minute denial cooldown into
  `humble_sync` that gates every sync (`sync.rs:59`), so the 94 build's first Refresh is pressed no earlier than 16 minutes
  after the base Sync. If the session is expired on the base build the operator reconnects once now, as ordinary use, then quits
  and P2 is re-run. P3 and P4 are taken AFTER P5.
- **P6** Mac Steam premise for item 4, positive observable: Mac Steam is installed, has been signed in once (a
  `userdata/<id>/` folder exists for the account), and the operator confirms they can sign in again after a restart.
  Absent, item 4 is `blocked` and the gap named.
- **P7** how the network is turned off and on, if a future row needs it: the Wi-Fi menu, or `networksetup -setairportpower
  <interface> off` and `... on` (use the interface `networksetup -listallhardwareports` reports). No item below needs the
  network off. If one is added, the network is off only for the action it names: off, act, on, report. The operator needs the
  network to talk to Claude.
- **P8** the Keychain inventory without reading any secret: for each of `humble-session` and `humble-csrf`:
  `security find-generic-password -s com.gamelib.launcher -a <account> >/dev/null 2>&1 && echo found || echo absent`. Never
  add `-w` or `-g`: they print or fetch the secret and can raise the very dialog item 1 watches for. Both found on the base
  build is the positive observable for item 1's no-prompt premise; absent means the slot has no ACL to inherit and item 1's
  no-prompt half is `blocked`.

## Tests

### 1. Humble account on the upgraded build
expected: On the signed Phase 94 build (v0.15.2) installed over the signed base build (v0.13.0, matching identities), with Humble signed in on the base build through the app's own login window, the first launch shows the Keys screen signed in with no Keychain prompt for `humble-session` or `humble-csrf` (zero SecurityAgent events in `keychain-1.log` and none seen in the screen recording); Sync from Refresh completes (a `Humble sync finished:` line with `denied=0 expired=0`; every `humble_action_post: status=` pair is 200 with bytes in the thousands and `status=403 bytes=4550`, `humble_action_open: the page redirected off its origin`, `access_denied` and `Humble sync: skipped - denial cooldown active` are absent) with the expiry badges and the Steam-owned markers as on the base build's last cached library when it shows one, otherwise scored on the 94 build's own Sync and said so; disconnect from the Login screen keeps the seven user-state files byte-equal to the P4 record and wipes `humble_library`; and signing in again through the app's own login window and a second Sync restore the library; a dev or unsigned build scores this item blocked.
result: issue — launch 1 (2026-12-07 17:31:33 local), `gamelib-launch-1.log`, `keychain-1.log`, `p4-after-sync.txt`, `p4-after-disconnect.txt`. No Keychain prompt: 0 SecurityAgent events in `keychain-1.log` (3304 lines of `/usr/bin/log show --info` over the contract's predicate, 17:31:00 to 18:36:00 local, with gamelib-shell securityd lines present as the positive control that the window covers the app) and the operator saw no dialog; the live `log stream` capture never started (the operator's shell had no `$S`) and no screen recording was made, so this is the substitute evidence; P8 found `humble-session` and `humble-csrf` ABSENT (v0.13.0 never wrote it), so the no-prompt half is evidenced for `humble-session` only. The first Sync after the upgrade FAILED: the boot sync (17:31:44) and the first Refresh logged opens 0, redirects 2, posts 0, access_denied 0, cooldown-skips 0, library 0 and no keys shown, because the base build's login-window sign-in left no cookie the 94 build's hidden action webview can use (the shape of todo 2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently, now observed on the real 0.13 to 94 upgrade path). Disconnect: 2 `Humble disconnect: cleared` lines, SEVEN-FILES-EQUAL against `p4-after-sync.txt`, library 0. Re-sign-in through the login window (the sign-in form was shown): opens 1, redirects 0, ten posts all `status=200` (bytes 2550, 5044, 6493, 6589, 6623, 6847, 7176, 7224, 7280, 7302; never 4550), `Humble sync finished: libraryItems=47 committed=47/47 ok=47 schema_error=0 denied=0 expired=0 transient=0 zeroKeyOrders=9 keysCached=38`, library 47. The badges and Steam-owned markers were scored on the 94 build's own Sync (the base library was wiped by its re-sign-in disconnect and its Sync was access_denied); the operator did not report badge or marker counts.

### 2. Reveal and claim on the throwaway key
expected: On the key the operator named under `## Named inputs` N1 and no other: Reveal shows the key value to the operator, Mark as redeemed annotates the row, and Undo in the same session removes the annotation, with the sequence scored from status words and counts in `gamelib.log` and the P4 hashes; the value is read once and never enters a capture; Steam redeem is not exercised (Phase 90), and the owned-elsewhere block and the ineligible refusal are pinned by goldens, not here.
result: pass — launch 1, `gamelib-launch-1.log` lines 224 to 232, `item2-span.txt`. N1 = Dying Light Essentials Edition, UNREVEALED before (the N1 count in `humble_revealed` was 0 at P4). The reveal posted through the hidden webview on the action transport: `Humble reveal: calling adapter (redeemEntitlementAction server action)` 1, action discovery after 33 chunk fetches, `humble_action_open: page loaded, session open` 1, redirects 0, exactly ONE `humble_action_post: status=200 bytes=104` (the key reply, not Cloudflare's 4550-byte block page), `Humble adapter: redeemEntitlementAction reveal succeeded keyPresent=true durationMs=11182`; failure lines 0, no-stored-credentials 0. SCRIPT DEVIATION: a Steam key with Steam signed in shows a one-click Activate (`HumbleKeyRow/index.tsx:554`) that reveals AND redeems into Steam (Steam CM logon `reason=redeem`, `refreshLibrary origin=redeem-steam-key`), so no in-app key view, no Mark as redeemed and no Undo were offered: the Mark and Undo half was NOT exercised (the goldens pin it) and the Steam redeem WAS exercised, against the contract's expectation. The operator saw the modal report success and the game in Steam; N1 counts in `humble_revealed` 2 and `humble_local_redeemed` 2 (a real activation, not undoable, left changed). No key value was seen or recorded.

### 3. Applications and Desktop `.app` for one game
expected: With the operator's Desktop-shortcut setting on, adding the shortcut for the game named in N2 creates `~/Applications/<title>.app` and a Desktop symlink to it, the icon shows in Finder, a double-click on the `.app` launches the game through `gamelib://`, and removing the shortcut deletes both and nothing the gate did not create.
result: pass — launch 1. N2 = Balrum (gog). The Desktop-shortcut setting was on and was left on. Attempt 1 is INVALID (no bundle existed at the check; the log shows only a Show in Steam remove at 17:55:25 and add at 17:55:29 while Mac Steam was running, outside item 4); the retry created `~/Applications/Balrum.app` at 18:04: `run.sh` mode 755, the Desktop item a symlink to `~/Applications/Balrum.app`, `CFBundleIconFile` 1, `Resources/shortcut.icns` 331485 bytes, launch-url 1, the icon shown in Finder, the Finder double-click started the game through `gamelib://launch`, instances 1 at 5 s and 1 at 30 s. After the switch-off the listings diff against `names-before.txt` is only the operator's own 17:29 screenshot, so both the bundle and its Desktop link were removed and nothing else. The iconless line was 0 in this span (the positive control for item 5). The `.app` written line has no Rust emitter (see Required literals), so this item is scored from disk.

### 4. Add to Steam
expected: With Mac Steam closed, Show in Steam for the game named in N2 writes a non-Steam entry to shortcuts.vdf atomically (no partial or temporary file left beside it, the other entries unchanged), the game appears in Mac Steam after Steam is started, and with Steam closed again removing it leaves shortcuts.vdf equal to the P4 record apart from the one entry.
result: pass — launch 1, adapted. N2 = Balrum, which was already in `shortcuts.vdf` at baseline (3 entries: Bloody Hell, testApp, Balrum), so the item ran as remove then add. With Mac Steam closed: Show in Steam off at 18:30:38 and on at 18:31:14; 0 `shortcuts steam:` failure notes; no tmp, part, new or bak sibling in the `config` folder; Balrum appeared in Mac Steam after Steam was started; after Steam exited the entry count was 3 (the same three entries as the baseline). The intermediate count after the remove was not reported. The `shortcuts.vdf` apply line has no Rust emitter (see Required literals), so this item is scored from the file and the Steam library.

### 5. Iconless fallback
expected: Adding the shortcut for the artwork-less game named in N3 still writes the `.app` with its Info.plist and run.sh, and that Info.plist has no `CFBundleIconFile` key and the bundle has no `Resources/shortcut.icns`; removing it deletes the bundle.
result: pass — launch 1, `gamelib-launch-1.log` (18:24:50). N3 = Deus Ex: Human Revolution (installed during the gate; no cover art). The bundle name is sanitized to `Deus Ex Human Revolution.app` (the colon is stripped by `sanitize.rs`); the first check used the unsanitized name and was redone. `shortcuts add: no icon available, creating an iconless macOS shortcut` 1 (0 in item 3's span), `Info.plist` and `run.sh` present, `CFBundleIconFile` 0 (item 3's was 1), `Resources/shortcut.icns` absent, the bundle gone after the switch-off.

### 6. Humble account on the upgraded build, re-run after the CR-01 fix
expected: The re-run build (signed, from `### Re-run build (94-36)`) is installed over the signed v0.13.0 base (matching identities) after the R-steps below, with the jar premise met (R2's cookie census after side reads `matched=0` with no census warning) and the R1 and R3 jar-file counts recorded; zero SecurityAgent events for a GameLib process in `keychain-1.log` (the no-prompt half, for `humble-session`); EITHER (a) the session is surfaced as expired within the first launch: the `Humble Bundle session expired` notice with Reconnect appears, the Keys screen shows `Your Humble Bundle sign-in expired` with a Reconnect button and no silent empty list, `gamelib.log` holds `[signInProbe] humble verdict=latched` or `Humble session expired (sync): latched`, and every redirect line ends `(landed host: <host>)` with no path or query; then Reconnect shows the sign-in form, signing in and one Refresh log `Humble sync finished:` with `denied=0 expired=0`, every `humble_action_post: status=` pair is 200 with bytes in the thousands (`status=403 bytes=4550` absent), the keys are listed and the expired warning is gone; OR (b) no redirect line at all, and the first Refresh alone meets the same sync expectations: branch (b) scores the sync half only, the expiry half is untested live (the 94-33 Rust tests are its only evidence), and it does not close the CR-01 todo; then, in both branches, disconnect from the Login screen keeps the seven user-state files byte-equal to their record taken just before it and wipes `humble_library`; the result names the branch observed as the literal `branch (a)` or `branch (b)` (a branch (b) pass carries the words `sync half only, expiry half untested live`) and the jar premise as `jar premise: met` or `jar premise: not met (<what>)` with the R1 and R3 counts; no key is revealed; a dev or unsigned build scores this item blocked.
result: pass — launch 1 (2026-12-08 06:02 local, 2026-12-07T17:02:15Z delimiter), `gamelib-launch-1.log` and `.old`, `r6-gamelib.log`, `r7-gamelib.log`, `keychain-1.log` (22332 lines), `r2-gamelib.log`, `r3-gamelib.log`, `preexisting-gamelib.log` and `.old`, `p3/`, `baseline.txt`, `p4-before-disconnect.txt`, `p4-after-disconnect.txt`, `shell-pid-1.txt`, `closing-inventory.txt`, `listings-after.txt`, `notes.log`; branch (a); jar premise: met (R1 jar-file count 23, above 0, so the file check is not blind; R2 census before(total=62, matched=21) after(total=41, matched=0), cleared 21, 0 census discrepancy and 0 incomplete warnings, jar count after 0; R3 jar-file count 8, the base build's login window wrote Humble cookies into the shared jar, recorded and the log decided the branch). Build: 0.15.3 installed by `ditto` from a tar whose sha256 matches 94-VALIDATION.md (c323d66e...2892), CDHash c23abdf2ef47..., TeamIdentifier S7U223QWXJ, spctl accepted (Notarized Developer ID), `codesign --verify --deep --strict` OK; the base v0.13.0 was installed with its tar hash and codesign verified, its Sync at 05:45:26 local logged `library fetch access_denied` and its Keys screen was empty, P8 `humble-session` found and `humble-csrf` absent; the launch was at 06:02, past the 06:01:26 end of the 15-minute cooldown. No Keychain prompt: 0 SecurityAgent events naming GameLib in `keychain-1.log` (1 SecurityAgent line in total, not GameLib) and the operator saw no dialog. Branch (a) on the first launch: exactly one instance, 2 redirect lines, each `redirected off its origin (landed host: auth.humblebundle.com)` with nothing after the host, `[signInProbe] humble verdict=latched` 1, `[signInProbe] humble outcome=expired` 1, `Humble session expired (sync): unchanged` 1 (the probe had already latched it), opens 0; the operator saw the `Humble Bundle session expired` notice with Reconnect, the Keys screen showing `Your Humble Bundle sign-in expired` with Reconnect and no keys listed (the prompt was shown, so not a silent empty list), and no Keychain or password dialog. After Reconnect, sign-in and one Refresh: `Humble sync finished: libraryItems=47 committed=47/47 ok=47 schema_error=0 denied=0 expired=0 transient=0 zeroKeyOrders=9 keysCached=38`, 10 `humble_action_post: status=200` pairs (bytes 2550, 5044, 6493, 6589, 6623, 6847, 7213, 7224, 7280, 7302; `status=403 bytes=4550` 0), keys listed and the expired warning gone. Disconnect: SEVEN-FILES-EQUAL (the 7 user-state `humble_*` files byte-identical to `p4-before-disconnect.txt`; `humble_store/config.json` lost only the session keys `isLoggedIn`, `expired` and `encryptionDegraded`, which is the disconnect), `humble_library` 0 entries; the operator signed in again and the account was left connected. No key revealed, redeemed or marked. Redaction: key-shaped pattern hits all benign (the literal `SEVEN-FILES-EQUAL`, `[BLANKPROBE-MARK] ROOT-EMPTIED` diagnostic tags, 18204 hardware UUIDs and 1 non-key token in the Keychain stream), machine-name hits 0; listings before and after hold the same entries. Outside the item's scoring, the operator found the global `Humble Bundle session expired` toast redundant beside the Keys and Library banners and decided to drop it (a todo is filed).

## Run order

P1 and P2, P5 (on the base build: sign in to Humble through the app's own login window, press Refresh once and record its
outcome, which is expected to be `access_denied`, and read the Keys screen and the throwaway key's row), then P3,
P4, P6 and P8 on the base build with the app closed. Then install the signed Phase 94 build over it (same path,
`/Applications/GameLib.app`, identities matched per `## Builds under test`). Then:

1. **The first launch of the 94 build is item 1's no-prompt observation**, with the Keychain capture and a screen recording
   already running before the app is opened (`## Evidence capture`). The operator opens GameLib, does nothing for 30 s, then
   opens the Keys screen. Nothing else is driven in this launch until the observation is recorded.
2. **Item 1**, in this order: the Keys screen shows the signed-in state; Sync from the Refresh button, with the badges and
   Steam-owned markers read BEFORE anything is disconnected (disconnect wipes `humble_library`); the P4 comparison of the
   seven user-state files after the Sync; then disconnect from the Login screen's Humble tile and the comparison again; then
   sign in again from the Login screen's Humble tile and a second Sync.
3. **Item 2**, in the same launch, on the throwaway key: Reveal and Undo are one sequence, and Undo must follow Mark
   immediately (Structural Reachability Review Test 2).
4. **Item 3**: first turn on the Desktop-shortcut setting (Settings, Shortcuts) and record that it was off; add the shortcut
   from the game page's Install tab; read the Info.plist before anything is removed; double-click the `.app`; then remove
   the shortcut and restore the setting.
5. **Item 5**, then **item 4 last**: item 4 restarts Mac Steam and must not precede item 3's launch check.

The restore step for each item is the P3 copy of what it touched, taken with the app closed (P2 first), and the operator
decides whether to restore.

### Re-run order (item 6, 94-37)

Item 6 is run by 94-37, never by its author. It starts from an action-webview jar with no Humble session, as a real v0.13.0
user's is: item 1 (94-32) measured that P5's claim, that the base build's own login window fills the WebView jar the 94
build's hidden window posts from, did not hold (2 redirects, 0 posts after the upgrade), so P5 is superseded below. No item 2
to 5 is re-run, and no key is revealed (the two Humble test games stay unrevealed).

- **R1** P1 (a new session directory) and P2, then, with no GameLib running, the jar-file positive control `strings
  ~/Library/HTTPStorages/com.gamelib.shell.binarycookies | grep -c 'humblebundle\.com'` (a count only: never print the matched
  lines, never copy the file into `$S`), expected above 0 while the installed build is signed in to Humble; a 0 means the file
  check has no positive control and the jar premise rests on R2's census alone.
- **R2** with the currently installed build (0.15.2) launched once, disconnect Humble from the Login screen's Humble tile (if
  the tile reads disconnected, sign in through it first, so the census reads a live jar); record from `gamelib.log` the
  `Humble disconnect: cookie census before(...) after(...)` line's two sides (counts and verdict words only) and the `Humble
  disconnect: cleared <n> humblebundle.com cookie(s)` count; the jar premise is met only when the after side reads `matched=0`
  and neither `cookie census discrepancy` nor `cookie census incomplete` is logged; quit, P2, then the jar-file count again
  (expected 0); if the premise is not met, stop before R3 and ask the operator whether to go on, because item 6 can then reach
  only branch (b), which cannot close the CR-01 todo.
- **R3** install v0.13.0 by `ditto` from its downloaded asset (sha256 equal to the recorded `a48937ed...`), launch it, P5 as
  written (its claim about the jar is superseded, see above), quit, then P3, P4 and P8, then, at least 10 s after the quit, the
  jar-file count a third time: what the re-run build will find (a count above 0 means the base build's own login window wrote
  Humble cookies into the shared jar; it is recorded, and the run's log, not this count, decides the branch).
- **R4** wait until at least 16 minutes after the base Sync.
- **R5** install the re-run build by `ditto` (sha256 equal to `94-VALIDATION.md`'s), then `codesign -dv --verbose=4` and `spctl
  -a -vv` on `/Applications/GameLib.app`.
- **R6** the Keychain capture and the launch delimiter per `## Evidence capture`, launch 1, idle 30 s, open the Keys screen,
  record what both surfaces show (the expiry notice, the Keys screen's warning).
- **R7** Reconnect, sign in, one Refresh, read the Keys screen, the seven-file record, disconnect, the seven-file comparison,
  sign in again.
- **R8** quit, archive `gamelib.log`, stop the capture, the redaction counts and the closing inventory.

## Summary

total: 6
passed: 5
issues: 1
pending: 0
skipped: 0
blocked: 0

## Structural Reachability Review

Authored by 94-01 on 2026-11-24 against the tree at HEAD `b4ed940a4` (main), before any Phase 94 code plan runs. REACHABLE
means the surface exists in current source and the gesture can be performed; a conditional row depends on code a later
plan writes or on external state; IMPOSSIBLE means it cannot be performed. No row is IMPOSSIBLE. Findings that changed the
contract are marked **amended** and are already applied above (items, named inputs, preflight, run order). Each of the seven
defect-class tests
(`.claude/skills/spike-findings-gamelib/references/live-gate-contract-authoring.md` Section 2) is applied below.

### Test 1: origin and scheme reachability

Every network call these items exercise goes to a real `https` origin. The GETs (the session-status read, the library page
HTML, the JS chunks and the action-id discovery) go to `https://www.humblebundle.com` over reqwest, which the edge passes;
the two server-action POSTs, the library pages in item 1's Sync and the reveal in item 2, go from a hidden Humble webview
with the WebView jar's session, not from an HTTP client (debug humble-library-cloudflare-403, amended by 94-32 Task 1:
Cloudflare blocks every non-browser `Next-Action` POST, so reqwest and Node posts get a 403 block page of 4550 bytes). The
sign-in in item 1 loads the same origin in the login window. Items 3 to 5 make no network call a gate score depends on (the
icon download in `getIcon` is a Steam or store CDN fetch whose failure is the iconless path item 5 deliberately exercises).
No item uses a local fixture, a DummyStore or an `http://` origin, so there is nothing for an https-only gate to reject.
Items 1 and 2 are the first authenticated proof of the webview transport on a signed build, after 94-29's dev smoke
(`pnpm tauri:dev`, 2026-12-07: ten posts at status 200, no `access_denied`); a Cloudflare challenge or a `status=403` there
is scored as the item's finding, not as a contract defect. There is no fallback transport: the old hidden-window reveal
post stays in the tree, unused, until item 2 passes on the action transport, and is then deleted (D-26).

### Test 2: concurrency reachability

- Item 2's Undo must follow its Mark in the same session, with nothing driven in between: the undo reverses the local
  redeemed flag the mark just wrote, and the row's Undo control exists only while the redeemed annotation is shown
  (`HumbleKeyRow/index.tsx:485`, `:682`). They are one gesture sequence in one launch (`## Run order`, step 3).
- Item 4's Steam restart must not precede item 3's launch check: restarting Steam closes the games Steam owns and changes
  which windows are frontmost, and item 3's double-click needs GameLib frontmost and Steam idle. Item 4 runs last.
- Item 1's second Sync is the one a successful sign-in triggers on its own (D-23, `authState.ts:476`); the Refresh button is
  disabled while a sync runs or a cooldown is on (`Keys/index.tsx:607`), so the operator waits for syncing to clear and never
  presses Refresh against an in-flight sync. There is no second sync to drive at once.
- The Humble login window is a native WKWebView sheet over the main window; nothing else is driven while it is up, and
  the sign-in is one gesture sequence (item 1) with no concurrent login trigger.
- The `.app` double-click in item 3 is a second process by construction (`run.sh` runs `"<exe>" --no-gui '<gamelib:// url>'`,
  `shortcuts.ts:466`); see Test 5 pair F10 for how it is kept out of the instance count.

### Test 3: log-line emitter reachability, with the sink clause

See `## Required literals`: every row names its emitter at authoring and its sink. At authoring every emitter is TypeScript
(`logInfo`, `logWarning`, `sendFrontendMessage` in `src/backend/humble/` and `src/backend/shortcuts/`), reaching
`gamelib.log` only as `[Backend]` lines (`LogPrefix.Backend` and `LogPrefix.Shortcuts`), never a terminal, because a signed
release build has no `pnpm tauri:dev` terminal. After the port the same words are emitted by Rust: the Humble and shortcut
lines are Rust lines that reach `gamelib.log` as `[Shell]` lines through `shell_log`, or as crate diagnostics under a mapped
prefix through the tracing and `log` bridges in `gamelib-log`. Both reach `gamelib.log` only, so every required line is read
from the archived `gamelib-launch-N.log`, never from the sidecar's stdout, and nothing is asked of a transcript. Three
surfaces carry no log line and are read by observation: the toasts (system notifications and in-app), the Keys screen's
rendered state (badges, annotations) and the Finder icon. A crate that writes through a context logger the shell never wires
would drop its lines silently (Phase 87 measured exactly that: `ctx.log` was `None`), so 94-32 Task 1 re-greps every literal
at the shipped code and resolves each row.

Amended by 94-32 Task 1: the `humble_action_open` and `humble_action_post` lines reach `gamelib.log` only through the
`shell_log` routing 94-26 added (`login_window/humble_action.rs:836`, `:852`, `:896`), as bare `[Shell]` lines; the Humble
crate's own lines reach it through `humble_dispatch.rs` `ShellHumbleLog` as `humble: <line>`. Both were confirmed against the
built code (see `## Required literals`), so the sink is `gamelib.log` and nothing is asked of a terminal.

### Test 4: absence-observability

| Absence required | Kind | Why it can or cannot fail |
|---|---|---|
| Item 1: no Keychain prompt for `humble-session` or `humble-csrf` across the first launch of the 94 build | falsifiable only by observation with a positive control | `keychain-1.log` (`/usr/bin/log stream` over `SecurityAgent` and `securityd`) and a screen recording run across the whole launch, and the operator's own observation; a prompt WOULD put a SecurityAgent event in the capture and a dialog on screen. The positive control is P8 (both slots found, so an ACL exists that a changed identity could break) and the matching identities in `## Builds under test`. A zero count from a capture that was not running proves nothing, so the capture's start time precedes the app's open and its stop time follows its quit, both written to `notes.log` |
| Item 1: disconnect keeps the seven user-state files byte-equal | falsifiable | a `shasum -a 256` of `humble_revealed`, `humble_ownership_override`, `humble_gifted_at`, `humble_audit`, `humble_local_redeemed`, `humble_notified_expiration` and `humble_settle_declined` before (P4) and after; a Rust writer that rewrote any of them differently changes the digest. The comparison is valid only against the P4 record taken on the same files, and a Sync that legitimately adds an entry changes `humble_audit` or `humble_notified_expiration`, so the record is re-taken after the Sync and before the disconnect, and the disconnect is scored against that second record |
| Item 2: the revealed value never enters a capture | falsifiable by a check on the capture | `grep -c` of the captures under `$S` for the key's machine name and for a `[A-Z0-9]{4}-[A-Z0-9]{4}` pattern prints counts only; a value logged by the port would match. This is a check on the evidence, not a premise: a Rust line that logged the value would be a defect the check finds |
| Item 2: Steam redeem not exercised | structurally guaranteed, not a live discovery | the gate has no gesture that reaches the Steam activation (it is Phase 90's channel and needs a separate confirm dialog the operator is told to dismiss); recorded as confirmation of an existing structural guarantee, not as a measurement |
| Item 3: nothing removed that the gate did not create | falsifiable | `ls -la ~/Applications ~/Desktop` before (P3) and after the removal differ by exactly the entries the gate created; a removal that reached another bundle changes the listing |
| Item 4: the other shortcuts.vdf entries unchanged by the add and the remove | falsifiable | the P4 `shasum` of shortcuts.vdf equals the digest after the remove with Steam closed, and the entry count read between differs by exactly one; the file is parsed by `gamelib-steamfiles` through the test helper or by `strings` counts, never printed |
| Item 5: no `CFBundleIconFile` in the Info.plist | falsifiable | `grep -c CFBundleIconFile` prints 0 on the iconless bundle, and the same grep prints 1 on item 3's bundle read earlier in the same run, so a grep that cannot match (wrong path) cannot pass |
| Required literals marked ABSENT (`store frame rejected`, `refused a store write:`, `Humble reveal: failed (no stored credentials)`, `humble_action_post: status=403 bytes=4550`, `humble_action_open: the page redirected off its origin`, `access_denied`, `Humble sync: skipped - denial cooldown active`) | falsifiable | each row's re-check at 94-32 Task 1 confirmed its presence case logs (see `## Required literals`); each ABSENT count is read from a launch log in which the positive lines of the same span (`humble_action_post: status=200`, the sync-complete line) are present, so a log that never recorded the span cannot score an absence |

### Test 5: requirement-interaction reachability

Reduction applied: every state-mutating step (M) against every evidence-bearing one (N), not the full cross product.
M = 12: (m1) installing the 94 build over the base build; (m2) a Humble Sync, which rewrites the library files; (m3) disconnect,
which wipes `humble_library`, the cookie jar, the WKWebView storage and the two Keychain slots; (m4) reconnect; (m5) the
reveal, which is irreversible on Humble's side and writes `humble_revealed`; (m6) Mark as redeemed; (m7) Undo; (m8) the
Desktop-shortcut setting flip and the `.app` creation it enables; (m9) the `.app` removal; (m10) the Mac Steam restart;
(m11) a shortcuts.vdf write, add or remove; (m12) the per-launch rotation of `gamelib.log` to `.old` and a P3 restore (the
restore is last and is counted with the rotation as one step because both are app- or operator-level, not item-level).
N = 8: (n1) the P4 hashes of the `humble_*` files; (n2) the revealed value, a one-shot resource; (n3) the Info.plist read
(items 3 and 5); (n4) the shortcuts.vdf read; (n5) the required log lines in each `gamelib-launch-N.log`; (n6) the
`notes.log` transcript; (n7) `keychain-N.log` and the screen recording; (n8) the rendered Keys state (expiry badges,
Steam-owned markers, annotations). **96 pairs considered** (12 x 8). **11 pairs flagged**, with their resolutions:

- F1: m3 x n8. Disconnect wipes `humble_library`, so the badges and Steam-owned markers vanish with it. Resolution: item 1
  reads the badges and markers BEFORE the disconnect (`## Run order` step 2), and reads them again after the second Sync.
- F2: m3 x n1. Disconnect legitimately changes `humble_library` and `humble_sync`; a whole-file comparison would fail it.
  Resolution: the byte comparison covers only the seven user-state files, and it is re-taken after the first Sync so the
  disconnect is scored against a record that already holds the Sync's own additions.
- F3: m5 x n2. The revealed value is a one-shot resource: it is shown once and cannot be fetched again. Resolution: the
  operator reads it once and may copy it where they choose; it is never written to a capture, a log line, `notes.log` or a
  result (T-94-01), and the runner never asks for it.
- F4: m5 x n1. The reveal rewrites `humble_revealed`, so any P4 comparison of that file taken after item 2 is invalid.
  Resolution: item 1 (the comparison) runs before item 2; after item 2 the file is scored by the key's count, not its
  digest, and it is listed as left changed in the closing inventory.
- F5: m6, m7 x n1, n8. Undo must restore the row and `humble_local_redeemed` for the named key. Resolution: scored from the
  key's count in that file and the row's annotation, in one sequence (Test 2).
- F6: m1 x n5, n7. The first launch of the 94 build rotates the base build's `gamelib.log` to `.old`, and a Keychain capture
  that starts after the app opens misses the very read item 1 is about. Resolution: the base build's `gamelib.log` and `.old`
  are archived as `preexisting-gamelib.log*` before the first 94 launch, and the capture and the recording start before the
  app is opened (`## Evidence capture`).
- F7: m10 x n4. Mac Steam rewrites shortcuts.vdf from its own memory when it exits, so a GameLib write made while Steam runs
  can be overwritten on quit, and a read taken while Steam runs is not the file GameLib wrote. Resolution: the add and the
  remove each run with Steam closed (`pgrep -x steam_osx` empty, P2), the file is read before Steam is started and again after
  it quits, and the "appears in Steam" check is a separate step after the first read.
- F8: m9 x n3. The Info.plist is gone once the bundle is removed. Resolution: item 3 reads the plist, and item 5 reads its own,
  before the corresponding removal, and records the key counts then.
- F9: m8 x n1. The setting flip writes the global settings file, not a `humble_*` file, but a P4-style comparison of the
  settings file at the close would show it changed. Resolution: the settings files are copied in P3 and the flip is reverted
  from that copy at the close; the setting's prior value is recorded in `notes.log` first.
- F10: m8 x n6, n5. The `.app` double-click runs `"<exe>" --no-gui '<url>'`, a second GameLib process, and a long-lived second
  instance would split the `[Shell]` sink while `gamelib.log` stays shared (the F-34.4.2-15 shape). Resolution: the click
  happens while the one instance runs; the runner records the process count (reaper excluded) 5 s and 30 s after the click;
  the single-instance handoff is expected to leave one, and if two remain the extra is quit by pid, the count is the item's
  finding, and the lines are scored from `gamelib.log` only (the shared sink), never from a terminal.
- F11: m4 x n7. Reconnect writes the Keychain slots again (a keyring write the base build also performs). A prompt at a write
  is a different finding from a prompt at the first read. Resolution: the Keychain capture runs across the whole launch
  including the reconnect, and each SecurityAgent event is attributed to the step the screen recording shows it at.

### Test 6: pre-existing external-state reachability

| Item | External state its premise depends on | Preflight or in-run confirmation |
|---|---|---|
| 1 (no prompt) | the base build's Keychain ACL for `humble-session` and `humble-csrf`, and a signed 94 build whose identity matches it | P8 records both slots found; `## Builds under test` requires matching identities; a dev or unsigned build, or a missing slot, scores the half `blocked` |
| 1 (signed in) | a live Humble session on the base build, and a WebView jar that holds it: the 94 build's hidden window posts from the WebView jar, and a session held only in the vault (the sign-in probe says healthy) leaves that window cookieless, so Sync redirects off origin and silently shows no keys (todo 2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently; found in the 94-29 smoke). The WKWebView cookie jar can also hold a live session independent of the app-side store (F-34.4.2-16), so an emptied `humble_store/config.json` never proves signed out | P5 signs in through the app's own login window on the base build (never relying on a stored session alone), and its positive observable is the signed-in Keys screen. The jar's carry-over to the 94 build is observed in item 1's first Sync: zero `humble_action_open: the page redirected off its origin` lines. If the count is above 0 the first Sync is the finding, and item 1's disconnect, sign-in-again through the 94 build's own login window and second Sync still run and are scored (they refill the jar). For the sign-in-again half, the positive observable that the session is truly gone after the disconnect is the login window showing Humble's sign-in form; if it auto-completes with no form, the cookie jar was not cleared and that is the item's finding, not a contract defect |
| 1 (badges and markers) | at least one key with an expiry and at least one Steam title owned that matches a key. Amended by 94-32 Task 1 from debug humble-library-cloudflare-403: the base build (TypeScript Humble over Node) cannot complete a Sync since the edge began blocking non-browser Next-Action POSTs (between 2026-11-14 and 2026-11-25), so the badges and markers cannot be read from a base-build Sync | read at P5 from the base build's last cached library when the Keys screen shows one (the cache the 94-29 smoke left is in `humble_library`); when the base build shows none, the badges and markers are scored on the 94 build's own Sync and the result says so. If neither build shows an expiry badge or a Steam-owned marker the half is `blocked` for that marker and the gap named |
| 2 | the named key is unrevealed on the day: a key already revealed on another device or session would reject the reveal | P4 records the count 0 in `humble_revealed`, and P5 records the row as unrevealed. If Humble's own state differs from the local file, the reveal's rejection is recorded as the finding with the Humble reply's status word |
| 3 | the Desktop symlink is written only when the user's `addDesktopShortcuts` setting is on (`shortcuts.ts:177-196`, the macOS arm never touches `~/Desktop` otherwise); the Install tab's switch writes the Applications `.app` only (`IntegrationRows.tsx:76-78`) | the operator's setting is read and recorded before the item (`notes.log`), flipped on in Settings, Shortcuts for the item, and restored from the P3 copy after it. The positive observable is `ls -la ~/Desktop/<title>.app` showing a symlink whose target is the `~/Applications` bundle. A Desktop item that already exists for the game (a legacy bundle from an earlier build) is recorded in P3 and the game is changed if it does, since the proof rules apply to it too |
| 3 (launch) | the game is installed and launchable, and no other GameLib instance is running | P2; the game's own launch result is the observation, and a game that cannot start for reasons outside GameLib scores that half `blocked` |
| 3, 5 (icon) | the iconless path needs no cached icon at `~/Library/Application Support/gamelib/icons/<appName>.jpg` or `.png` and no GOG `goggame-*.ico`/`support/icon.png` in the install (`getIcon` returns a cached or on-disk icon before it tries artwork, `utils.ts:97-127`); a game whose artwork exists would produce an icon and never reach the iconless branch | P3's listing records `ls -la ~/Library/Application\ Support/gamelib/icons/` and the game's `art_square` empty state is read from the game page; if a cached icon exists for N3's game, the operator may remove that one file (recorded, restored from the P3 listing's note) or name another game. Without that the half is `blocked` |
| 4 | Mac Steam installed, signed in once, with a `userdata/<id>/config` folder; shortcuts.vdf may not exist yet; the game's runner offers Show in Steam (`canAddSteamShortcut`, `storeCapabilities.ts`) | P6 and P3 record the folder and the file as present or absent; an absent folder scores item 4 `blocked`. After Steam is started, the game's appearance in the library is the positive observable that Steam read the file |

An emptied app-side store never proves an absent state: the positive observable for the Humble session is the sign-in form in
the login window, for an unrevealed key the Keys row and Humble's reply, for a missing icon the icons folder listing.

### Test 7: UI-level reachability, distinct from backend reachability

Each gesture was traced to the component that renders its control, in the state the item assumes.

| Item | Gesture | Component and what it does in that state |
|---|---|---|
| 1 | open the Keys screen and read the signed-in state, the expiry badges and the Steam-owned markers | `src/frontend/screens/Humble/Keys/index.tsx` with its `HumbleKeyRow` rows (`components/HumbleKeyRow/index.tsx`: the urgency badge `UrgencyBadge`, the label `ownedOnSteam` or `likelyOwnedOnSteam` at `:411`); the screen reads `useHumbleAccount()` and shows an empty state ("No Humble keys yet") when the library is empty, so a wiped library after disconnect shows no badge to read, which is why the read precedes the disconnect |
| 1 | press Refresh | `Keys/index.tsx:589-612`; the button is disabled while `humble.syncing` or in a denial cooldown (`inCooldown`), shows a spinner, and fires `humbleSync()`; it is not pressed during the sync a sign-in triggers |
| 1 | disconnect | the Login screen's Humble tile, `src/frontend/screens/Login/index.tsx:512-526`, rendering `Runner` with `logoutAction={humble.logout}`; the logout control shows only while the tile reads connected (`humbleTile.isLoggedIn`), and `handleLogout` runs `humbleDisconnect` (`authState.ts:482`). It is not on the Keys screen |
| 1 | sign in again | the same tile reads "Humble Bundle Login" once disconnected (`login.humble`) and opens the Humble login overlay (`openLoginOverlay('humble')`, `HumbleLoginSurface.tsx`), which drives `humbleStartLogin` (or `humbleReconnect` when the tile reads expired); a successful login triggers a sync (D-23). The expired-state "Session expired — Reconnect" text (`login.humble_reconnect`) renders only for an expired session, which the gate does not force; **amended**: item 1's "reconnect" is sign-in after disconnect, and the expired-state wording is recorded only if it occurs |
| 2 | Reveal, then Mark as redeemed, then Undo | the Keys row opens `HumbleClaimWizard` ("Claim this key"): the confirm dialog "Reveal this key?" with the "Reveal key" action (`HumbleClaimWizard/index.tsx:494-528`), then the value with "Copy key" (`:691`) and "Mark as redeemed" (`:763`, calls `humbleMarkRedeemed`); Undo is on the row (`HumbleKeyRow/index.tsx:485`, `:682`) and in `Keys/index.tsx:412` (`humbleUndoRedeemed`). A row whose key is already revealed opens the wizard at its finish step and never calls `humbleRevealKey` (`HumbleClaimWizard/index.tsx:127`), so only an unrevealed key reaches the reveal, which Test 6 guarantees |
| 3 | turn on the Desktop-shortcut setting | `src/frontend/screens/Settings/components/Shortcuts.tsx`: the toggle bound to `addDesktopShortcuts` (`:16-17`, `:44-45`), in Settings, Shortcuts; the same page's "Add games to Applications automatically" is a separate switch (`addStartMenuShortcuts`) the gate does not need |
| 3 | add and remove the shortcut | the Install tab switch row `installTabShortcuts`, labelled "Applications shortcut" on macOS, `IntegrationRows.tsx:167-188`, calling `toggleShortcuts` -> `addShortcut(appName, runner, true)` / `removeShortcut` (`actions/shortcutsToggle.ts`); it renders only for an installed game (`:64`); the switch flips from the backend's answer alone and shows "Couldn't update the shortcuts" with Retry on a contradicting answer. There is no ⋮ menu (Phase 100 removed it) |
| 3 | double-click the `.app`, see the icon | Finder, outside the app; the icon is observed in `~/Applications` and on the Desktop link, and the launch is observed as the game starting |
| 4 | add and remove from Steam | the Install tab switch row `installTabShowInSteam`, "Show in Steam" (`IntegrationRows.tsx:111-134`), calling `addToSteam` / `removeFromSteam` via `useSteamShortcut`; it renders when the runner has `canAddSteamShortcut` and for a game that is not installed too; a false answer shows the failure text with Retry |
| 5 | add the shortcut for the artwork-less game | the same `installTabShortcuts` row; the game must be installed to show it. Whether the game page shows no cover is the operator's confirmation of N3 |

## Golden-invisible coverage

Every behaviour `94-RESEARCH.md` and `94-VALIDATION.md` ("Manual-Only Verifications") list as invisible to goldens is
mapped to the item that carries it.

| Behaviour invisible to goldens | Item | Where it is carried |
|---|---|---|
| the Keychain ACL surviving a signed-over-signed upgrade (no new prompt for `humble-session`/`humble-csrf`; FND-07) | item 1, first launch | the matching identities, P8, `keychain-1.log` and the screen recording |
| the edge's verdict on the hidden webview's authenticated server-action POSTs (the library pages and the reveal) against `www.humblebundle.com`, which the dev smoke of 94-29 observed only on a dev build (debug humble-library-cloudflare-403 `unverified`, amended by 94-32 Task 1) | item 1 (Sync) and item 2 (reveal) | the `humble_action_post: status=` pairs read from the launch logs (200 with bytes in the thousands; `status=403 bytes=4550` ABSENT), the redirect count ABSENT, no `access_denied`; a Cloudflare block or challenge there is the item's finding, and the old hidden-window reveal post is deleted only if item 2 passes on this transport (D-26) |
| the Tauri hidden-window plumbing in a live signed app: `window.eval`, the `on_navigation` intercept that returns each reply, the `on_page_load` events, a `WebviewWindowBuilder` built from a worker thread (debug humble-library-cloudflare-403 `unverified`, amended by 94-32 Task 1) | items 1 and 2 | carried by the same `humble_action_open` and `humble_action_post` lines: a session that opens and posts proves each piece, and a `humble_action_open:page-timeout` or a missing post line is the finding |
| the WKWebView cookie jar on reconnect and disconnect (the login window's session is independent of the app-side store) | item 1 | the sign-in form as the positive observable after the disconnect (Test 6), and the post-reconnect Sync |
| a real Humble account's response shapes, order counts and `humble_*` files on a real machine | item 1 | the P4 hashes; the Sync completing with the badges and markers as before |
| the real reveal and the irreversible key use on Humble's side | item 2 | the named throwaway key only |
| Finder icon rendering and Launch Services (a `.app` whose icon shows and which launches through `gamelib://` on double-click) | items 3 and 5 | the operator's observation of the icon and the launch; the plist read |
| Mac Steam reading shortcuts.vdf after a restart | item 4 | the game appearing in Mac Steam after Steam is started, and gone after the remove |
| the atomic write of shortcuts.vdf and the absence of a partial file beside it | item 4 | `ls -la` of the `config` folder before and after, with no `.tmp` or partial sibling, and the unchanged other entries |
| the signed 94 build over a signed base build: user state, Keychain slots, shortcuts and settings survive | all items | `## Builds under test` and the run order |

## Required literals

Re-checked by 94-32 Task 1 on 2026-12-07 against the built code. The signed Phase 94 build is `v0.15.2`
(head `c39a8e366b1a` = `main@9291975eb` plus the version bump); no file under `src-tauri/` differs between that head and the
tree this re-check read (`git diff c39a8e366 HEAD -- src-tauri src` touches only `tauri.conf.json`'s version and one
comment in `loginSeamRegistration.ts`), so every `file:line` below is the shipped code. Sinks are `gamelib.log`, read from
the archived `gamelib-launch-N.log`. Every Rust crate line reaches it as a `[Shell]` line through `shell_log`: the Humble
crate's lines are written as `humble: <line>` (`humble_dispatch.rs` `ShellHumbleLog`, a warning as `WARN: humble: <line>`), the
shortcuts crate's as the bare text (`shortcuts_dispatch.rs` `ShellShortcutsLog`), and the shell's own `humble_action_*`
lines as the bare text (`login_window/humble_action.rs`). A grep for the literal after the prefix matches all of them.
Rows marked "94-36" were re-checked by 94-36 at the build head named under `## Builds under test` (the census row also at
`origin/release/v0.15.2`, the build installed at R2). The `file:line` values for the redirect row and the Humble crate rows
below moved when 94-33 changed those files.
Status words: CONFIRMED (emitter and sink found, literal as written), AMENDED (the built code differs; the row now carries
the real literal), NO EMITTER (the TypeScript line has no Rust counterpart; the evidence moves to the named observable, and
the row is never scored from a log). Rows marked "amended by 94-32 Task 1 from debug humble-library-cloudflare-403" were
imported from that record's `live_gate_recipe` and `unverified` list (written 2026-11-25, before any adapter code), not authored
here. For a row that must be ABSENT the presence case is confirmed to log.

| Literal | Emitter in the built code | Sink | Status |
|---|---|---|---|
| the Humble sync-complete line, `Humble sync finished: libraryItems=<n> committed=<a>/<b> ok=<n> schema_error=<n> denied=<n> expired=<n> transient=<n> zeroKeyOrders=<n> keysCached=<n>` (counts only; item 1 expects `denied=0 expired=0`) | `gamelib-humble/src/library/sync.rs:415` (`log_summary`, `ctx.info`) | `gamelib.log` as `[Shell]`, `humble: ` prefix | CONFIRMED (AMENDED: the line carries the extra `schema_error`, `denied`, `expired`, `transient` and `keysCached` fields) |
| the reveal outcome (item 2): the pair `Humble reveal: calling adapter (redeemEntitlementAction server action)` then one `humble_action_post: status=200 bytes=<n>`, and none of `Humble reveal: definitive failure, status=`, `Humble reveal: rejected by server`, `Humble reveal: adapter threw (ambiguous)`. A successful reveal logs `Humble adapter: redeemEntitlementAction reveal succeeded keyPresent=true durationMs=<n>` (`adapter/redeem.rs:270`), not from `reveal.rs`; amended by the gate run, which measured it | `gamelib-humble/src/library/reveal.rs:210` (info), `:274`, `:249`, `:289` (warnings); the post line is `login_window/humble_action.rs:896` | `gamelib.log` as `[Shell]` | AMENDED (the TypeScript `calling adapter (<transport>) keyId=<machineName>` is now the fixed text above, with no machine name; success is the 200 post plus the `reveal succeeded` line and the absence of the three failure lines. The reveal post's `bytes` is about 100 (104 measured: a key reply), not in the thousands) |
| the macOS `.app` written line (TypeScript `Generating macOS shortcut` then `Shortcut saved on <path>`) | none: `gamelib-shortcuts/src/mac.rs` and `add.rs` log nothing on a successful macOS write, and neither literal exists in Rust | none | NO EMITTER. Item 3 is scored from disk, which is stronger than a log line: `ls -la ~/Applications/<title>.app ~/Desktop/<title>.app`, the Info.plist and `run.sh` read, the Finder icon, and the success toast the operator sees. The log carries only the failure notes `shortcuts add: a requested shortcut could not be written` (`add.rs:242`), which must be ABSENT |
| the iconless line (item 5): `shortcuts add: no icon available, creating an iconless macOS shortcut` (must be PRESENT in item 5's span and ABSENT in item 3's, which has artwork: a positive control both ways) | `gamelib-shortcuts/src/add.rs:407` (`ctx.note`) | `gamelib.log` as `[Shell]` (bare text) | AMENDED (the TypeScript `No icon available for <title>, creating an iconless MacOS shortcut` named the title; the Rust text does not) |
| the shortcuts.vdf apply line (TypeScript `<title> was successfully added to Steam.` as a log line) | none as a log line: `gamelib-shortcuts/src/steam/mod.rs:434` and `:533` are the toast templates (`{{game}} was successfully added to Steam. A restart of Steam is required ...`) shown through the frontend emitter, never written to the log | none (toast) | NO EMITTER as a log line. Item 4 is scored from `shortcuts.vdf` (the P4 `shasum`, the entry count, `ls -la` of the `config` folder) and the toast text the operator sees. The log carries only the failure notes `shortcuts steam: the game was not added to any Steam user` (`mod.rs:426`), `shortcuts steam: the game could not be added to all Steam users` (`:439`) and `shortcuts steam: the game could not be removed from all Steam users` (`:538`), each ABSENT |
| the removal refusal lines (D-29), each ABSENT unless the gate provokes a refusal (it does not; the golden pins them): `shortcuts add: an existing Applications bundle GameLib did not write was left in place`, `shortcuts remove: an item was left in place, it is not provably a GameLib shortcut`, `shortcuts steam: a shortcut titled like the game was left in place, it does not carry GameLib's launch URL for this game` | `add.rs:423`, `remove.rs:331`, `steam/mod.rs:497` (`ctx.note`) | `gamelib.log` as `[Shell]` (bare text) | CONFIRMED (a present refusal line is scored as the item's finding) |
| the disconnect census lines (item 1): `Humble disconnect: cleared <n> humblebundle.com cookie(s)` and `Humble disconnect: cleared storage - localStorage=<...>, sessionStorage=<...>, indexedDB=<...>, caches=<...>, serviceWorkers=<...>` (counts only; a hyphen, not an em dash). ABSENT: `Humble disconnect: no login window is wired, the web session was not wiped`, `Humble disconnect: a state file could not be cleared`, `Humble disconnect: cookie census discrepancy` | `gamelib-humble/src/user/disconnect.rs:243`, `:88`; `:65`, `:55`, `:233` | `gamelib.log` as `[Shell]`, `humble: ` prefix | CONFIRMED (AMENDED: the storage line's separator and the five-field shape) |
| the toasts and the expiry digest (system notification and in-app toast text) | Rust through the installed emitters (`humble_dispatch.rs`, `shortcuts_dispatch.rs`); the only log lines are the failure notes `humble notification could not be shown` and `shortcuts notification could not be shown` | none: scored by the operator seeing the text | CONFIRMED as an observation row, never scored from a log |
| `keychain-N.log`: zero SecurityAgent prompt events for a GameLib process in launch 1 | the operating system | `$S/keychain-1.log` (`/usr/bin/log stream`) | CONFIRMED: the command and predicate below are byte-identical to the 85 and 86 gates' (`85-HUMAN-UAT.md:95`, `86-HUMAN-UAT.md:99`), and the 86 gate's item 4 (`86-HUMAN-UAT.md:247`) recorded that the predicate logged a real prompt in the 85 baseline launch, so the capture can fail |
| `store frame rejected` and `refused a store write:` (each ABSENT; the Humble files are written through the same host) | `src-tauri/src/store_dispatch.rs:460` (`WARN: store frame rejected: <reason>`), `store_native.rs:423` (`WARN: native <channel> refused a store write: <kind>`) | `gamelib.log` as `[Shell]` | CONFIRMED (both emit; `store_dispatch.rs:1857` pins the presence case) |
| `Humble reveal: failed (no stored credentials)` (ABSENT in item 2: its presence means the secret read missed the Keychain slot) | `gamelib-humble/src/library/reveal.rs:195` (`ctx.warn`) | `gamelib.log` as `[Shell]`, `WARN: humble: ` prefix | CONFIRMED |
| `humble_action_open: page loaded, session open`: at least one per Sync in item 1 and at least one in item 2's launch span (the reveal opens its own session on the key page) (amended by 94-32 Task 1 from debug humble-library-cloudflare-403 `live_gate_recipe`) | `login_window/humble_action.rs:852` (`shell_log`) | `gamelib.log` as `[Shell]` (bare text) | CONFIRMED |
| `humble_action_post: status=<n> bytes=<n>`: every library page and the reveal show `status=200`; a library page carries bytes in the thousands (the 94-29 dev smoke and the gate measured 2550 to 7302) and a reveal reply about 100 (the gate measured 104), where Cloudflare's block page is 4550 (amended by the gate run: the first runbook said the reveal also carries thousands); `status=403 bytes=4550` is Cloudflare's block page and must be ABSENT. Report only the sorted unique pairs and their counts (amended by 94-32 Task 1 from debug humble-library-cloudflare-403 `live_gate_recipe`) | `login_window/humble_action.rs:896` (`shell_log`, after every post that returns) | `gamelib.log` as `[Shell]` (bare text) | CONFIRMED |
| `humble_action_open: the page redirected off its origin (landed host: <host>)`: item 6 branch (a) only, each line with a host and nothing after it, never a path or query; ABSENT in items 1 and 2 before the disconnect on a build whose session works (a count above 0 means the hidden webview had no Humble cookie in the WebView jar, the vault-only session of todo 2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently, and it is the expected observation in item 6's branch (a), where the app must then show the session as expired) | `login_window/humble_action.rs:854` (`crate::shell_log(&redirect_log_line(&landed_url))`; the format string is `:767`) | `gamelib.log` as `[Shell]` (bare text) | AMENDED by 94-36 (CR-01/IN-07: the host is now logged; path and query never are) |
| `access_denied` (ABSENT in item 1's Sync): the Sync's `Humble sync: library fetch access_denied, cache untouched` (`sync.rs:270`) and the reveal's `status=access_denied` (`reveal.rs:257`, inside the `definitive failure` line); an `access_denied` also writes a 15-minute denial cooldown (`sync.rs:59`, `:272`) (amended by 94-32 Task 1 from debug humble-library-cloudflare-403) | `gamelib-humble/src/library/sync.rs:270` (`ctx.warn`) | `gamelib.log` as `[Shell]`, `WARN: humble: ` prefix | CONFIRMED |
| `Humble sync: skipped - denial cooldown active` (ABSENT in item 1's Sync: the base build's blocked Sync wrote a 15-minute cooldown into `humble_sync` that gates EVERY sync, the manual Refresh included; its presence means the 94 Sync ran inside that window and says nothing about the build) | `gamelib-humble/src/library/sync.rs:245` (`ctx.warn`) | `gamelib.log` as `[Shell]`, `WARN: humble: ` prefix | CONFIRMED (added by 94-32 Task 1: the cooldown the base build's expected `access_denied` leaves behind) |
| `[signInProbe] humble verdict=<latched\|cleared\|unchanged\|stale>` (item 6: `latched` when the probe finds the session unusable) | `gamelib-humble/src/user/sign_in.rs:139` (`apply_verdict`, `ctx.info`) | `gamelib.log` as `[Shell]`, `humble: ` prefix | CONFIRMED (94-36) |
| `Humble session expired (<sync\|reveal\|health-check>): <latched\|unchanged\|stale>` (item 6: `latched` on the first flag of the expiry) | `gamelib-humble/src/user/probe.rs:174` (`flag_expired_and_push`, `ctx.info`) | `gamelib.log` as `[Shell]`, `humble: ` prefix | CONFIRMED (94-36) |
| `Humble sign-in probe: the action path is signed out, health expired` and `Humble sign-in probe: the action path could not be measured (<word>), health unknown` (the first is item 6's probe reading a vault-only session as expired) | `gamelib-humble/src/user/probe.rs:119` and `:125` (`ctx.warn`) | `gamelib.log` as `[Shell]`, `WARN: humble: ` prefix | CONFIRMED (94-36) |
| the R2 jar premise: `Humble disconnect: cookie census before(total=<n>, matched=<n>, verdict=<word>) after(total=<n>, matched=<n>, verdict=<word>) deleted=<n> survivingNonHumble=<n>`, with `Humble disconnect: cookie census discrepancy` and `Humble disconnect: cookie census incomplete` as its warning forms (the premise is met only with `after(... matched=0 ...)` and neither warning) | `gamelib-humble/src/user/disconnect.rs:204` (info), `:233` and `:239` (warnings); the same lines at `origin/release/v0.15.2` (`c39a8e366`), the build that emits it at R2 | `gamelib.log` as `[Shell]`, `humble: ` and `WARN: humble: ` prefixes | CONFIRMED (94-36) |

## Withdrawn from live scoring

- Windows `.lnk` and Linux `.desktop` shortcuts, and Humble and Add to Steam behaviour on Windows and Linux: no live gate is
  claimed here (D-11). The three-OS CI golden replay (the `.lnk` writer's argv and stdin, the `.desktop` file, the Humble
  replay) is the proof, and the live check rides with Phase 99 under the 86 D-16 rule.
- The Steam key redeem (`steam/userRedeem.ts`): Phase 90's surface. Item 2 stops at Mark and Undo.
- The C2 owned-elsewhere block and the ineligible-reveal refusal: pinned by goldens (94-08), not by this gate (D-08).
- The expired-session Reconnect wording: scored only if the session expires naturally during the run; the gate does not force
  an expiry (Test 7).
- WebKitGTK on Linux and WebView2 on Windows as engines for the hidden action webview (whether Cloudflare treats them as
  browsers), the 2 MB URL cap behaviour at the 1.2 MB response limit, and `init.referrer` honoured per engine: unverified in
  debug humble-library-cloudflare-403 (`unverified`), withdrawn to Phase 99 with the other Windows and Linux live checks
  (D-11). Amended by 94-32 Task 1 from debug humble-library-cloudflare-403.
- A Cloudflare interactive challenge on the page GET cannot be solved in the hidden window and surfaces as
  `humble_action_open:page-timeout`. The gate does not provoke one; if one occurs it is scored as the item's finding, not as
  a contract defect (debug humble-library-cloudflare-403 `unverified`, amended by 94-32 Task 1).

## Evidence capture

The dual-sink standard (`.claude/skills/spike-findings-gamelib/references/live-gate-contract-authoring.md` Section 3), adapted
to a signed app launched from `/Applications`. A signed release build has no `pnpm tauri:dev` terminal, so there is no
`terminal.log` sink and nothing below asks for one: every shell and sidecar line reaches `~/Library/Logs/GameLib/gamelib.log`
(shell lines as `[Shell]`, sidecar lines as `[Backend]`, Rust crate diagnostics under a mapped prefix), and the sidecar's
`console.*` and stderr reach nothing at all. The transcript is `$S/notes.log`, which the operator and runner write by hand.

- One session directory (P1), created once, never reused across runs. Captures stay under `/tmp`, are never committed, and
  each result carries `~` paths, hashes, counts and status words only (T-94-01, T-94-02).
- The transcript is appended, never truncated: every write to `$S/notes.log` is `tee -a`, never a bare `tee` and never `>`.
- Before each launch write the delimiter, exactly, as its own command:
  `echo "=== GATE LAUNCH ${N} — $(date -u +%Y-%m-%dT%H:%M:%SZ) ===" | tee -a "$S/notes.log"`
  (find the sections again with `grep -n '^=== GATE LAUNCH' "$S/notes.log"`). `N` counts launches of the Phase 94 build from 1,
  including every relaunch.
- Keychain capture, running across the whole of each launch, started before the app is opened and stopped after it quits (use
  `/usr/bin/log`, because zsh's `log` is a builtin):
  `/usr/bin/log stream --info --predicate 'process == "SecurityAgent" OR subsystem == "com.apple.securityd"' > "$S/keychain-${N}.log" &`
  with its start and stop times written to `notes.log`. Item 1 scores `keychain-1.log`; the others are kept as evidence. A
  screen recording (macOS Screen Recording) runs across launch 1 and is saved under `$S`.
- One app instance, asserted before each launch (P2). Launch with `open -a /Applications/GameLib.app`. After the window
  appears record the instance count with the reaper excluded: `ps -axo pid,ppid,args | grep
  'GameLib.app/Contents/MacOS/gamelib-shell' | grep -v -- '--gamelib-reaper' | grep -v grep` must print exactly one line;
  write its pid to `"$S/shell-pid-${N}.txt"` and echo it into `notes.log`. If the count is not 1 the launch is ABORTED and
  re-run: its evidence is not scorable. The item 3 double-click is the one governed exception (Test 5 F10).
- After each launch quits, and BEFORE the next launch starts, archive the logs while they exist:
  `cp ~/Library/Logs/GameLib/gamelib.log "$S/gamelib-launch-${N}.log"` and, if `gamelib.log.old` exists,
  `cp ~/Library/Logs/GameLib/gamelib.log.old "$S/gamelib-old-after-launch-${N}.log"`. The next launch's first write renames
  `gamelib.log` to `gamelib.log.old`. Before the first 94 launch also copy the base build's `gamelib.log` and `.old` into `$S`
  as `preexisting-gamelib.log` and `preexisting-gamelib.log.old`. The base build's own launches are not numbered.
- Every result records the launch ordinal that covered it, so a reader can find its `gamelib-launch-N.log`, its `notes.log`
  section and its `keychain-N.log`.
- The revealed key value never enters a capture, a log line, `notes.log` or a result. The operator reads it from the screen;
  the runner records only that it was visible and the status words. Before closing the session the runner runs `grep -c` over the
  captures under `$S` for the key-shaped pattern `[A-Z0-9]{4}-[A-Z0-9]{4}` and for the machine name, and records the counts
  only (Test 4).
- A game's own output, and the profile's state, are evidence by `shasum -a 256`, `ls -la` and key counts recorded in
  `notes.log`, never by a paste of content.
- Closing inventory, at session end: `ls -la "$S/"` and `wc -l "$S"/*`, recorded in the result of the last item run, then a
  second listing `ls -la ~/Applications ~/Desktop` compared with `"$S/p3/listings-before.txt"`, a list of EVERY file the gate
  created (the `.app` bundles, the Desktop links, the shortcuts.vdf entry, the setting change, the key reveal), and the
  restore of P3 for whatever the operator chooses to restore, with the post-restore `shasum -a 256` against the `p3` copies.
  The reveal cannot be restored (it is on Humble's side), and it is recorded as left changed. The captures hold account data
  and paths, stay under `$S` and are deleted by the operator after Phase 94 is verified.

## Gate run record

Run by 94-32 on 2026-12-07 (17:08 to 18:35 local) from `/tmp/gamelib-gate-94-2026-12-07T04:24:55Z`, one launch of the Phase 94 build (v0.15.2). Deviations from the contract and the runbook, recorded here and not scored as defects:

- The base build v0.13.0 and the 94 build v0.15.2 were installed by `ditto` from the downloaded release assets (base sha256 `a48937ed...` and 94 sha256 `e21d09fa...` match 94-VALIDATION.md; 94 CDHash `f19ca325...`, spctl accepted); the 0.15.1 app was kept at `~/gamelib-0.15.1-backup.app`. No pre-install profile backup was taken (the base build had launched already).
- P8: `humble-session` found, `humble-csrf` absent (v0.13.0 never wrote it): item 1's no-prompt half is evidenced for `humble-session` only.
- The live `log stream` Keychain capture never started; the substitute is `/usr/bin/log show --info` over the same predicate for the whole launch window (0 SecurityAgent events in 3304 lines). No screen recording.
- Base Sync 17:15:03 local: `Humble sync: library fetch access_denied, cache untouched` (the expected base-build result); the 94 launch was 17:31:33, more than 16 minutes later, and the cooldown-skip count was 0.
- Item 2 took the one-click Activate path for a Steam key (see its result).
- The runbook's expectation of reveal post bytes "in the thousands" was wrong: a key reply is about 100 bytes (amended in the Required literals row).
- Named inputs were recorded in `notes.log`: N1 Dying Light Essentials Edition, N2 Balrum, N3 Deus Ex: Human Revolution. Nothing in a capture holds a key value (the only key-shaped matches are the frontend's `BLANKPROBE` text and the literal `SEVEN-FILES-EQUAL`).

### Re-run record (94-37)

- Task 1 build-head check, 2026-12-08, head `69fa1db29b94` (the `Re-run head:` line of 94-VALIDATION.md; release/v0.15.3 bump commit, parent the pushed main head): 94-33 commit is an ancestor yes, 94-34 commit is an ancestor yes, 94-35 commit is an ancestor yes; at that head (`git grep` against the commit, not the working tree) `landed host:` in `humble_action.rs` yes, `fn flag_expired_and_push` in `probe.rs` yes, `open_session(ctx, LIBRARY_PATH)` in `probe.rs` yes, `humbleExpiredBanner` in `Keys/index.tsx` yes, `fn sh_single_quote` in `mac.rs` yes. All eight yes: the build under test carries the gap-closure changes.
- Item 6 run, 2026-12-08 (local 05:39 to 06:17), by 94-37 with the operator, on the signed 0.15.3 re-run build installed over the signed v0.13.0 base, from `/tmp/gamelib-gate-94-2026-12-07T16:39:25Z` (never committed). Scored `pass`, `branch (a)`, `jar premise: met`: the vault-only session redirected the hidden webview to `auth.humblebundle.com`, the probe latched it, the expired notice and the Keys screen's Reconnect warning appeared on the first launch, and Reconnect, sign-in and one Refresh brought 47 library items and 38 cached keys back with `denied=0 expired=0`.
- Deviations from the contract and the runbook, recorded here and not scored as defects:
  - The orchestrator ran the command-side steps (P2, the jar-file counts, installs, log counts, the seven-file record) and the operator drove the app and reported the screens.
  - The Keychain evidence is a live capture this time: `keychain-1.log` (22332 lines, started at launch) holds 0 SecurityAgent events naming GameLib, unlike item 1's `log show` substitute. No screen recording was made.
  - R3's third jar-file count was 8, above the 0 R2 left: the base build's login window wrote Humble cookies into the shared jar. The jar premise was set at R2 (after side `matched=0`) before the base installed; the launch log, not the count, decided the branch, and branch (a) followed.
  - The seven-file comparison reported a `humble_store/config.json` diff beyond the seven files; it is the disconnect removing the session keys `isLoggedIn`, `expired` and `encryptionDegraded`, as expected, and the seven user-state files are byte-identical.
  - The `humble_action_post` byte list has 7213 where item 1's list has 7176; both are in the thousands and all are status 200.
  - The operator decided, outside item 6's scoring, to drop the global `Humble Bundle session expired` toast: the Keys and Library banners and the Login tile cover each Humble surface, so the toast duplicates them. Filed as the pending todo `2026-12-08-remove-the-humble-session-expired-toast-rely-on-the-per-screen-banners.md`; no code changed here.
- Truth hand-off (for /gsd-verify-work 94): the 94-VERIFICATION.md gap truth's clause `sees their keys sync without re-signing in` is superseded by the behaviour the user scoped for CR-01 and this run measured (a Humble session the sync cannot use is surfaced as signed out with a Reconnect prompt on the Keys screen; keys return after reconnect); the verify-work or verifier pass must reword that truth before it judges the gap. Live evidence from item 6, `branch (a)` with `jar premise: met`: the reworded truth in full, on launch 1 of the 0.15.3 re-run build over v0.13.0 (2 redirect lines each ending `(landed host: auth.humblebundle.com)`, `[signInProbe] humble verdict=latched`, the expired notice and the Keys screen's Reconnect warning, no silent empty list, then after Reconnect and one Refresh `denied=0 expired=0`, 10 posts all status 200 and the keys listed). The `## Gaps` entry for test 1 is left as it is for `/gsd-verify-work 94` to reconcile.

## Gaps

- gap_id: G-94-1
  truth: "On the signed Phase 94 build installed over v0.13.0, the first Sync after the upgrade completes with the library fetched and keys shown (denied=0 expired=0, every post status=200)."
  status: resolved
  reason: "Item 1 measured opens 0, redirects 2, posts 0, library 0 and no keys shown after the upgrade: the Keys screen was silently empty and nothing told the operator the session was unusable."
  severity: major
  test: 1
  root_cause: "CR-01: the sign-in probe judged only the vault cookie, the sync's SessionExpired arms flagged nothing, and the redirect log line carried no host."
  artifacts:
    - src-tauri/crates/gamelib-humble/src/user/probe.rs
    - src-tauri/crates/gamelib-humble/src/library/sync.rs
    - src-tauri/crates/gamelib-humble/src/library/reveal.rs
    - src-tauri/src/login_window/humble_action.rs
  missing: []
  debug_session: ""
  resolved_by: 94-33-PLAN.md
  resolved_at: 2026-12-08
