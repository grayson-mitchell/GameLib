# Quick 261128-acl: Mac run sheet for owed live checks 56b-1, 56b-2, 56b-3 and 56c-3

Written 2026-11-28 on a Windows machine against the tree at commit `5d835e045` (the commit that adds the registry clear
line). Nothing in this sheet was run on Windows. Every log line quoted below is copied from a source format string or a
TypeScript template literal; each quote names its file and function so a mismatch can be traced.

## 1. Purpose and scope

These four checks were owed by Phase 87 (87-56b and 87-56c) and not run in the 87 gate. Each needs a precondition the gate
did not have. This sheet says how to create each precondition, what to look for, and how to undo it.

| Check | What it proves |
|---|---|
| 56b-1 | A Steam bridge launch on a built-in engine registers its selection with the Rust registry, the game runs, and Stop clears the selection. Before this commit the clear wrote no log line, so it could not be seen. |
| 56b-2 | A DRM-mode launch restores the bottle to CrossOver and the restore reaches Rust (DRM half). The install's redist step reaches Rust through the same bottle switch (install half). The halves are scored separately. |
| 56b-3 | With CrossOver only under `~/Applications`, the Steam bottle's synchronous CrossOver lookup still finds it and the launch runs on CrossOver. |
| 56c-3 | The "no CrossOver" note's dismissal, and its persistence, come from Rust alone (the `steam_engine_notices.json` store). |

Rules for this run:

- Run it on the Mac, against a signed build that contains `5d835e045` or later. Step P2 checks the binary.
- The operator pastes results back to the orchestrator. The operator does not edit the todo
  `2026-11-24-phase-87-owed-live-checks-56b-56c-not-run` or `87-HUMAN-UAT.md`.
- If the build is newer than this sheet and a line differs, record the real line and score from it, not from the sheet.
- Phase 88.x is moving launch into Rust. At the time of writing a Steam bridge built-in launch takes the TypeScript
  bridge path: `gameLaunch.ts` calls `launchBridgeGame` (`gameBridgeLaunchGate.ts`), which calls `fireBridgeWineLaunch`
  (`gameBridgeWineLaunch.ts`) in `src/backend/storeManagers/steam/`. The Rust funnel (`src-tauri/crates/gamelib-launch/src/funnel/`)
  runs non-Steam Play (`launchrust/launcher.ts`: "every non-Steam Play runs in the Rust funnel"). Re-check with
  `grep -rn "launch_run" src/backend/storeManagers/steam` before trusting this. After this commit both clear sites log:
  the TS path through the `engine_selection_clear` op, the Rust funnel through `end_engine_launch`.

## 2. Preconditions (P-steps)

Open one Terminal tab for commands. Define these in every new tab:

```sh
S="$HOME/gamelib-uat/261128-acl"
P="$HOME/Library/Application Support/GameLib"
L="$HOME/Library/Logs/GameLib/gamelib.log"
A=206060
mkdir -p "$S"
```

`$P` is the profile directory: `user_data` is `~/Library/Application Support/GameLib` (`gamelib-core/src/paths.rs`, the
macOS test expects `/Users/u/Library/Application Support/GameLib`). The 87 gate wrote it as `gamelib` in lower case; the
default macOS volume is case-insensitive, so either spelling reaches the same directory. The tools path is `$P/tools`
(`engine_dispatch.rs` `build_ctx`: `user_data.join("tools")`), and the pinned engine lives under `$P/tools/steam-engines`.

**P1, the build check.** The binary must contain the new clear line and the trial dismiss line:

```sh
LC_ALL=C grep -a -c -F 'selection cleared (was ' /Applications/GameLib.app/Contents/MacOS/gamelib-shell | tee -a "$S/notes.log"
LC_ALL=C grep -a -c -F 'CrossOver trial notice dismissed' /Applications/GameLib.app/Contents/MacOS/gamelib-shell | tee -a "$S/notes.log"
```

Each must print 1 or more. A 0 means the installed build predates this work: stop and install a newer build.

**P2, the clean-process check.** Define it once and run it before every move and every restore:

```sh
clean() { pgrep -fl 'gamelib-shell|GameLib\.app|gamelib-sidecar|--gamelib-reaper|wineserver|CrossOver' | tee -a "$S/notes.log"; }
clean
```

It must print nothing. If it prints a process, quit it from its own menu (or `kill <pid>` for a leftover) and run it again.

**P3, the sandbox profile.** Copy it unchanged. It denies reads of `/Applications/CrossOver.app` only, so CrossOver reads
as missing; nothing is moved or modified on disk:

```sh
cp .planning/milestones/v0.9-phases/59-steam-engine-fallback-when-crossover-is-unavailable/wave0/no-crossover.sb "$S/no-crossover.sb"
```

Run that from a checkout of the repo, or copy the file by hand from one.

**P4, the signed-app launch command.** A signed app launched from `/Applications` is started under the profile with
`sandbox-exec` (the 87 gate's P7):

```sh
sandbox-exec -f "$S/no-crossover.sb" /Applications/GameLib.app/Contents/MacOS/gamelib-shell
```

Run it in a second Terminal tab and leave that tab alone. A plain launch (no sandbox) is `open -a GameLib`. Quit with the
app's own Quit menu.

**P5, archive the logs that already exist:**

```sh
cp "$L" "$S/preexisting-gamelib.log" 2>&1 | tee -a "$S/notes.log"
cp "$L.old" "$S/preexisting-gamelib.log.old" 2>&1 | tee -a "$S/notes.log"
```

**P6, back up before any change.** With GameLib quit (P2 clean):

```sh
mkdir -p "$S/bottles-before"
cp -p "$P/store_cache/steam_engine_notices.json" "$S/steam_engine_notices.before.json" 2>&1 | tee -a "$S/notes.log"
shasum -a 256 "$P/store_cache/steam_engine_notices.json" 2>&1 | tee -a "$S/notes.log"
for b in "GameLibSteamBridge-$A"; do
  mkdir -p "$S/bottles-before/$b"
  cp -p "$HOME/Library/Application Support/CrossOver/Bottles/$b/.gamelib-engine.json" "$HOME/Library/Application Support/CrossOver/Bottles/$b/cxbottle.conf" "$S/bottles-before/$b/" 2>&1 | tee -a "$S/notes.log"
done
```

Repeat the `for` loop for the DRM title's bottle (`GameLibSteamBridge-<drmAppId>`) once 56b-2 names one. A whole-bottle
copy is optional: `ditto "$HOME/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-$A" "$S/bottles-before/full-$A"`.
Restoring a whole-bottle copy also reverts in-game saves, so prefer restoring only the two small files.

**P7, record `~/Applications`:**

```sh
{ test -d ~/Applications && echo "~/Applications existed" || echo "~/Applications absent"; } | tee -a "$S/notes.log"
```

**P8, name the test titles.**

- Bridge title: Avernum 6 (`206060`), a Steam bridge Windows title with its own per-game bottle, as in the 87 gate.
- DRM-mode title: see 56b-2. It may not exist on this Mac.

**P9, the pinned engine.** Under the sandbox the fallback engine is the pinned Wine-Staging. Check it is present:

```sh
ls "$P/tools/steam-engines" | tee -a "$S/notes.log"
```

If it is absent, the first fallback launch downloads it (about 228 MB, about 12 s in the 87 gate). That is fine here; note
it in `notes.log`.

## 3. The log

The log is `~/Library/Logs/GameLib/gamelib.log` (`gamelib-core/src/paths.rs` `log_dir`, macOS). The first write of each
launch renames the previous `gamelib.log` to `gamelib.log.old`, so after every quit and before the next launch copy both:

```sh
N=1   # the launch ordinal, counted from 1 across this whole sheet
cp "$L" "$S/gamelib-launch-$N.log"; cp "$L.old" "$S/gamelib-old-after-launch-$N.log" 2>/dev/null
echo "=== LAUNCH $N archived $(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee -a "$S/notes.log"
```

Write a delimiter into the transcript before each launch:
`echo "=== LAUNCH $N $(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee -a "$S/notes.log"`. Every transcript write uses `tee -a`, never
`>`.

Line shape (`gamelib-log` `format_line`): `(HH:MM:SS) [INFO]:` then the prefix, each padded to a fixed width, then the body.
Do not count spaces; match with `[[:space:]]+`:

- `[Shell]` is a Rust crate line, written through `ShellEngineLog` (redacted).
- `[Backend]` is the sidecar's TypeScript.
- `[Frontend]` is the renderer.

Recipes (`$F` is a copy or the live `$L`):

```sh
# every set and clear line for the app id, with line numbers
grep -n -E '\[(Shell|Backend)\]:[[:space:]]+Engine: '"$A"' (uses|selection cleared)' "$F"
# only the Rust registry lines
grep -n -E '\[INFO\]:[[:space:]]+\[Shell\]:[[:space:]]+Engine: '"$A"' ' "$F"
# the engine switch lines
grep -n -E '\[Shell\]:[[:space:]]+engine switch for' "$F"
# the exit line from 56c-1
grep -n -E 'exit finished in [0-9]+ ms' "$F"
```

## 4. Run order

The order keeps each precondition true and the relaunches few. Launch numbers continue the `N` counter above.

| Launch | How | What |
|---|---|---|
| L1 | under `no-crossover.sb` | 56c-3 reset and dismissal, then 56b-1 |
| L2 | under `no-crossover.sb` again | 56c-3 persistence |
| L3 | plain | the re-adopt of 56b-1's title by CrossOver, then 56b-2 DRM half, then 56b-2 install half if a cheap trigger exists |
| L4 | plain, CrossOver moved to `~/Applications` | 56b-3 |
| L5 | plain, after restore | the control launch |

Archive the logs after each launch (section 3), and run `clean` (P2) between every launch.

## 5. The checks

### 56b-1, the selection registers, the game runs, and Stop clears it

**Code path.** TS `setSteamEngineSelection` (`src/backend/storeManagers/steam/engine/engineSync.ts`) writes the
`[Backend]` set line. The bottle switch registers the same selection in Rust (`bottles/switch.rs`, `register_selection`
with `ctx.log`), which writes the `[Shell]` set line from `set_engine_selection_quiet`
(`gamelib-engine/src/bottles/registry.rs`). On Stop, the bottle monitor's `onStopped` in `gameBridgeWineLaunch.ts` calls
`clearEngineSelection`, which is `dropEngineSelection` (`engineSync.ts`): it clears the TS view (no log), then calls the
Rust op `engine_selection_clear` (`gamelib-engine/src/lib.rs`, over `clearEngineSelection` in
`src/backend/enginewine/bottles.ts`). That op now passes `ctx.log`, so `clear_engine_selection_quiet` writes the clear
line. The launch-deadline and launch-error paths (`gameLaunch.ts`, `gameBridgeLaunchGate.ts`) clear through the same
function.

**Expected lines** (`<label>` is the registry's `log_label`):

| When | Prefix | Line |
|---|---|---|
| launch | `[Backend]` | `Engine: <appId> uses <label>` (engineSync.ts `setSteamEngineSelection`) |
| launch | `[Shell]` | `Engine: <appId> uses <label>` (registry.rs `set_engine_selection_quiet`) |
| after Stop | `[Shell]` | `Engine: <appId> selection cleared (was <label>)` (registry.rs `clear_engine_selection_quiet`) |

For Avernum 6 under `no-crossover.sb`, `<label>` is
`engine=pinned name="Wine-Staging 11.20 + DXVK-macOS 1.10.3 (built-in)" version=11.20 reason=cx-missing`, so the concrete
lines are:

```
Engine: 206060 uses engine=pinned name="Wine-Staging 11.20 + DXVK-macOS 1.10.3 (built-in)" version=11.20 reason=cx-missing
Engine: 206060 selection cleared (was engine=pinned name="Wine-Staging 11.20 + DXVK-macOS 1.10.3 (built-in)" version=11.20 reason=cx-missing)
```

The same text is written twice at launch, once as `[Backend]` (the TS view) and once as `[Shell]` (the Rust registry).
That duplicate is expected.

**Preconditions.** GameLib quit, `clean` empty, backups taken (P6), P9 done. The bottle's marker should currently read
crossover (the 87 gate's launch 3 left it so), so the launch switches it to the built-in engine in place. Note the run
changes the title's bottle in place; the next CrossOver launch re-adopts it with the save intact (87 item 1(c)); L3 does
that.

**Steps** (L1, after the 56c-3 reset and dismissal below):

1. `echo "=== LAUNCH 1 $(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee -a "$S/notes.log"`, then start GameLib under the sandbox (P4).
2. Open Avernum 6's game page and press Play. Wait for the window of the game.
3. Confirm the game runs under the pinned wineserver:
   `ps -axo pid,command | grep -F "$P/tools/steam-engines" | grep -F wineserver | grep -v grep | tee -a "$S/notes.log"`
   must print at least one line.
4. Read the set lines: `grep -n -E '\[(Shell|Backend)\]:[[:space:]]+Engine: 206060 uses' "$L" | tee -a "$S/notes.log"`.
5. Record the time, then press Stop on the game page:
   `date +%T | tee -a "$S/notes.log"`; click Stop.
6. Wait until `ps -axo pid,command | grep -F "$P/tools/steam-engines" | grep -v grep` shows no game process. Then read the
   clear line, repeating every 10 s for up to 2 minutes:
   `grep -n -E '\[INFO\]:[[:space:]]+\[Shell\]:[[:space:]]+Engine: 206060 selection cleared' "$L" | tee -a "$S/notes.log"`.
7. Quit GameLib (Quit menu), run `clean`, archive the logs (section 3).

**PASS needs all of these:**

- The game process ran under the pinned wineserver (step 3 printed a line).
- A `[Shell]` set line for `206060` exists with the label above.
- Exactly one `[Shell]` clear line for `206060` exists in this launch's log, its line number is greater than the set
  line's, and its timestamp is at or after the Stop click time from step 5. No clear line for `206060` appears before
  the Stop click time.

**FAIL:** no `[Shell]` set line; no clear line after Stop (the selection leaked); a clear line before the Stop click
(something cleared it early); a label that does not match the set line.

**SKIP:** Avernum 6 does not run at all for a reason unrelated to the engine (record the reason).

The badge on the game page is independent of the live selection, so it is not evidence either way. The Stop abort-controller
message `Aborting not possible. Could not find a matching abort controller for 206060` is not a 56b-1 failure either way;
after quick 261128-935 it is written at INFO instead of ERROR, so an ERROR with that text means the build predates it.

**Restore.** Nothing to restore for the log. The bottle now carries a pinned marker; L3's CrossOver launch re-adopts it.
If you stop before L3, restore the two files from `$S/bottles-before/GameLibSteamBridge-206060/` with `cp -p`.

### 56b-2, the DRM restore and the install's redist switch reach Rust

Two halves, scored separately.

**DRM half.**

*Code path.* A bridge launch is DRM mode when `resolveBridgeMode` (`bridge/drm/steamclientLayerMode.ts`) answers
`steamclient-layer`: the launch exe, or the UE runtime exe found by `detectLaunchDrmWrapper`, carries a SteamStub `.bind`
section and has no CEG markers. In DRM mode `launchBridgeGameBody` (`gameBridgeLaunch.ts`) runs the CrossOver preflight and
then `prepareDrmBottleForCrossover` (`gameEngineDialogs.ts`), which calls `prepareBottle` (`engine/prepareBottle.ts`) with
`registerSelection: true`. Rust's bottle switch registers the selection (`bottles/switch.rs`).

*Can GameLib put a title into DRM mode? No.* The mode is recomputed from the game exe on every launch, the stored verdict
does not drive it, and editing a game exe is outside the DRM boundary (`bridge-steam-drm.md`). So if the Mac has no
title that is naturally SteamStub, score this half `skipped` with that reason and move on.

*Finding a candidate.* Three ways, cheapest first:

1. Read the persisted verdict. `writeBridgeModeVerdict` (`bridge/bridgeVerdict.ts`) stores `bridge.mode` in the
   `steamMetadataStore`, which is `store_cache/steam_metadata.json` under `$P`. A title gets a verdict only after one
   bridge launch (a direct launch does not write it). List app ids whose mode is `steamclient-layer`:

   ```sh
   osascript -l JavaScript -e 'ObjC.import("Foundation"); function run(argv) { var s = ObjC.unwrap($.NSString.stringWithContentsOfFileEncodingError(argv[0], $.NSUTF8StringEncoding, $())); var o = JSON.parse(s); return Object.keys(o).filter(function (k) { return o[k] && o[k].bridge && o[k].bridge.mode === "steamclient-layer"; }).join("\n"); }' "$P/store_cache/steam_metadata.json"
   ```

   If it prints nothing, no title has a DRM verdict yet. To see whether the file has the shape the one-liner expects,
   print the top-level keys by replacing the `filter(...)` call with `Object.keys(o).slice(0, 5).join("\n")`.
2. Check an installed title's exe for a `.bind` section header. Section headers sit in the first 4 KB, so this is a
   heuristic, not proof:

   ```sh
   head -c 4096 "<path to the game exe>" | LC_ALL=C grep -a -c -F '.bind'
   ```

   A 1 or more is a candidate; 0 means not SteamStub.
3. Titles proven SteamStub in spike 044: Grim Dawn (219990), Raft (648800), Ranch Simulator (1119730). Use one if owned.
   A SteamStub title that also carries CEG markers routes to TCP and does not count.

*Preconditions.* A DRM-mode title installed with its per-game bottle; CrossOver healthy; GameLib launched plain (L3);
the title's bottle backed up (P6 loop with its app id).

*Steps* (L3, after the Avernum 6 re-adopt):

1. Note the time: `date +%T | tee -a "$S/notes.log"`. Press Play on the DRM title (`D` is its app id; set `D=<id>`).
2. After the launch settles, read:
   `grep -n -E 'Engine: '"$D"' uses|engine switch for|drm setup: appId '"$D"'|DRM launch cannot switch' "$L" | tee -a "$S/notes.log"`.
3. Press Stop, quit, `clean`, archive.

*Expected lines:*

| Line | Source |
|---|---|
| `[Shell]` `Engine: <appId> uses engine=crossover build=<build> reason=cx-healthy` | registry.rs `set_engine_selection_quiet`; its arrival proves the restore reached Rust, because `prepareBottle` always sends `registerSelection: true` |
| `[Shell]` `engine switch for "<bottle>": <prev> -> <next>` | `bottles/switch.rs`; written only for a real change. `<prev>` and `<next>` come from `identity_of` (`bottles/marker.rs`): `crossover` for a CrossOver marker, otherwise `<kind>:<id>` such as `pinned:<id>`. A real restore from a built-in engine reads `pinned:<id> -> crossover`. A bottle already on CrossOver writes no switch line |
| `[Backend]` or `[Steam]` `drm setup: appId <appId> ready crossover=<build> client=<version> component=<source> runner=<source> valve=<source>` | `bridge/drm/drmLaunchSetup.ts` |

*FAIL signal:* the refusal line
`SteamGame: appId <appId> DRM launch cannot switch the bottle back to CrossOver (<reason>: <detail>); not launching`
(`gameEngineDialogs.ts` `prepareDrmBottleForCrossover`).

*PASS (DRM half):* the `[Shell]` registration line for the DRM title's app id with `reason=cx-healthy`, and no refusal
line. A switch line is a bonus when the bottle was not on CrossOver beforehand (it will not be, unless the title
previously ran on the built-in engine). *FAIL:* the refusal line, or no `[Shell]` registration line. *SKIP:* no
SteamStub title on this Mac.

*Restore.* Nothing, unless a switch line appeared; then restore the bottle's two files from `$S/bottles-before/` after
quitting.

**Install half.**

*Code path.* `resolveInstallEngineSettings` (`gameInstallBridge.ts`) is called at the end of a bridge install, for the
shared-redist step. `installEngine` is null only when the per-game bottle already existed before the install. In that case
it runs the same decision and `prepareBottle` as a launch (registration included). When the bottle was created by this
install, `installEngine` is `'crossover'` or the fallback engine and `prepareBottle` is not called.

*Cheap trigger.* There may be none. It needs an install (or reinstall or update) of a small Steam bridge title whose
per-game bottle already exists, run through the bridge install path. A depot download is the cost. If you have such a
title, start its Install and wait for the finishing step; the expected lines are the same `[Shell]` registration line as
above (`Engine: <appId> uses engine=crossover build=<build> reason=cx-healthy`, or the fallback label when CrossOver is
unavailable). This registration is not cleared by the install path, so no clear line is expected until a later launch of
that title ends. If no cheap trigger exists, score the install half `skipped` with that reason.

### 56b-3, CrossOver only under `~/Applications`

*Code path.* The Steam bottle's synchronous CrossOver lookup is `crossoverBinDirSync` (`src/backend/enginewine/twin.ts`),
the twin of Rust's `CrossoverLocator::resolve_bin_dir_sync` (`gamelib-engine/src/crossover/locate.rs`). Both try, in
order: the bin directory of each hinted wine binary, then `<systemApplications>/CrossOver.app/...` (default
`/Applications`), then `<userHome>/Applications/CrossOver.app/...`; the first holding `cxbottle` wins. In the sidecar the
bootstrap wires it into the Steam bottle (`bootstrap.ts`, `resolveCrossoverBinDir`), and `bottle.ts` `resolveCrossoverWine`
reads it inline. The stored hints and bottle markers name `/Applications/CrossOver.app/...`, so after the move they point
nowhere and the lookup has to reach the `~/Applications` candidate. That is what makes the check meaningful. A limit: the
asynchronous Rust lookup can also find CrossOver through Spotlight, so a pass shows the launch finds CrossOver, not that
only the synchronous path did; the processes check below proves where it ran from.

*Steps* (L4):

1. Quit CrossOver and GameLib, then `clean`. It must print nothing.
2. Record and create `~/Applications` only if absent: `mkdir -p ~/Applications` (P7 recorded whether it existed).
3. `mv /Applications/CrossOver.app ~/Applications/`. If Terminal is refused with "Operation not permitted" (macOS App
   Management), move it in Finder or grant Terminal App Management in System Settings.
4. `test ! -e /Applications/CrossOver.app && test -d ~/Applications/CrossOver.app && echo moved | tee -a "$S/notes.log"`.
5. Do a plain launch (`open -a GameLib`, not the sandbox) of the bridge title (Avernum 6), not a DRM title.
6. While it runs:
   `ps -axo pid,command | grep -F "$HOME/Applications/CrossOver.app" | grep -v grep | tee -a "$S/notes.log"`, and read
   `grep -n -E 'Engine: 206060 uses' "$L" | tee -a "$S/notes.log"`.
7. Stop, quit, `clean`, archive the logs.

*Expected:* `Engine: 206060 uses engine=crossover build=<build> reason=cx-healthy` (both `[Backend]` and `[Shell]`) with no
`reason=cx-missing`, and step 6's `ps` shows wine and wineserver processes whose paths start with
`$HOME/Applications/CrossOver.app`.

*PASS:* the line above with `reason=cx-healthy` and processes from `~/Applications/CrossOver.app`. *FAIL:* the fallback
engine (`reason=cx-missing`), a refusal dialog, or wine processes from anywhere else. *SKIP:* CrossOver cannot be moved
(the refusal in step 3 persists), recorded with the error.

*Restore* (always run it, even after a FAIL):

1. Quit GameLib, then `clean`.
2. `mv ~/Applications/CrossOver.app /Applications/`, then
   `test -d /Applications/CrossOver.app && test ! -e ~/Applications/CrossOver.app && echo restored | tee -a "$S/notes.log"`.
3. Remove `~/Applications` with `rmdir ~/Applications` only if P7 said it was absent and it is empty (`rmdir` refuses a
   non-empty directory).
4. Run the control launch (L5, plain): the wine processes come from `/Applications/CrossOver.app` again.
5. Compare the bottle marker with its backup:
   `diff "$S/bottles-before/GameLibSteamBridge-206060/.gamelib-engine.json" "$HOME/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-206060/.gamelib-engine.json"`.
   A changed `wineserverBin` path is expected (it names the location the bottle last ran from); anything else is noted.

### 56c-3, engine state and notice dismissals come from Rust alone

*Code path.* `engine_state.rs` (`gamelib-engine/src/state/`) sets `show_no_crossover_note: !crossover_installed && !note_dismissed`,
so the note shows only while CrossOver is not installed and the note is not dismissed. Under `no-crossover.sb` CrossOver
reads as missing, so the note shows. `state/notices.rs` owns the store: `<userData>/store_cache/steam_engine_notices.json`, so
on the Mac `$P/store_cache/steam_engine_notices.json`. A dismissal writes two keys through the StoreHost as two dot-path
sets: `noCrossoverNoteDismissed` (`true`) and a `__timestamp.noCrossoverNoteDismissed` text. With dot-path access on, the
file holds `noCrossoverNoteDismissed: true` and a nested `__timestamp` object holding the same key with a `Date()` text;
read the real file (below) and describe what is there. A notices file that is not a JSON object is kept, never reset
(FND-06): the host refuses to open it, every notice reads as not dismissed, every dismissal is refused, and it keeps one
`.corrupt.<stamp>.json` copy beside it. That is why the file must never be hand-edited.

*Reset* (GameLib quit, `clean` empty; P6 already copied the file to `$S/steam_engine_notices.before.json` and recorded its
hash):

```sh
mkdir -p "$S/notices-aside"
mv "$P/store_cache/steam_engine_notices.json" "$S/notices-aside/steam_engine_notices.json" 2>&1 | tee -a "$S/notes.log"
test ! -e "$P/store_cache/steam_engine_notices.json" && echo "notices file moved aside" | tee -a "$S/notes.log"
```

With no file, nothing reads as dismissed. Never hand-edit the JSON: a file that is not a JSON object is refused, so every
notice reads as not dismissed, every dismissal is refused and a `.corrupt.<stamp>.json` copy is made, and the check would
fail for the wrong reason. A fresh profile is not needed: the code reads a missing file as empty. The only other route is
moving the whole profile directory aside, which also loses sign-ins and library state, so the file reset is preferred.

*Steps* (L1, under `no-crossover.sb`; do this before 56b-1 so the first launch starts with the file absent):

1. Start GameLib under the sandbox (P4) and open the game page of a fallback-engine title (Avernum 6).
2. The note reads: "CrossOver isn't installed. GameLib runs Windows games on its built-in engine; CrossOver gives better
   compatibility and performance." (`EngineNotices.tsx`, key `steam.engine.noCrossover.body`). Click **Dismiss**.
3. The note hides at once. Quit GameLib, `clean`, then print the file:

   ```sh
   osascript -l JavaScript -e 'ObjC.import("Foundation"); function run(argv) { return ObjC.unwrap($.NSString.stringWithContentsOfFileEncodingError(argv[0], $.NSUTF8StringEncoding, $())); }' "$P/store_cache/steam_engine_notices.json" | tee -a "$S/notes.log"
   ```

4. L2: start GameLib under the sandbox again. Open the same page and another fallback-engine title's page (a second title;
   a non-Steam game on the built-in engine also works). The note stays hidden on both.

*Expected:* the note hides at once after Dismiss. The re-created file holds `noCrossoverNoteDismissed` true plus its
`__timestamp` entry. No log line is expected for this dismissal, because only the trial dismissal logs (quick 261128-1gz).
After the second sandboxed launch the note stays hidden on that page and on another title's page.

*PASS:* the note hides on click, the file exists with `noCrossoverNoteDismissed` true and a timestamp entry after the
first quit, and the note is hidden on both pages in L2. *FAIL:* the note comes back in L2, the file is missing or lacks
the key, or a `.corrupt.*.json` file appears beside it. *SKIP:* the note never shows (CrossOver reads as installed
despite the sandbox: check P2 and the sandbox command).

*Optional trial sub-check.* It applies only while a CrossOver trial with 7 or fewer days left is live. Otherwise record
"not applicable" inside the item. The trial notice has a Dismiss (quick 261128-1gz). Its lines:

| Line | Source |
|---|---|
| `[Shell]` `Engine: CrossOver trial notice dismissed daysRemaining=<n> trialEndDay=<day> ok=<bool>` | `state/notices.rs` `dismiss_trial` |
| `[Frontend]` `[engine-notice] Buy CrossOver clicked runner=<runner> appName=<appName> daysRemaining=<n>` | `EngineNotices.tsx` |

The only way to reach the trial notice on a licensed Mac is the 87 item 2 rig (`nolicence.sb` plus a backdate), described
in `87-HUMAN-UAT.md`. It is not required.

*Restore.* With GameLib quit and `clean` empty, put the original file back and confirm the hash:

```sh
cp -p "$S/steam_engine_notices.before.json" "$P/store_cache/steam_engine_notices.json"
shasum -a 256 "$P/store_cache/steam_engine_notices.json" "$S/steam_engine_notices.before.json" | tee -a "$S/notes.log"
```

The two hashes must match. If the file did not exist before P6, remove the re-created one instead and record that.

## 6. Final restore and closing inventory

Run each of these and record the output in `notes.log`:

1. `clean` prints nothing.
2. CrossOver is in `/Applications` and not in `~/Applications` (56b-3 restore).
3. The notices file hash matches its backup (56c-3 restore).
4. The bottle markers match their backups, with the 56b-3 `wineserverBin` exception:
   `diff "$S/bottles-before/GameLibSteamBridge-206060/cxbottle.conf" "$HOME/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-206060/cxbottle.conf"`
   (a `Timestamp` line added by CrossOver's own probe is expected; note anything else).
5. `ls -la "$S/"` and `wc -l "$S"/*.log` list the archived logs.

## 7. Results

Paste these four items back to the orchestrator, filled in. Per the UAT convention each `result:` opens with a bare status
word (`pass`, `issue`, `skipped`, `blocked`, or `pending`); prose may follow the word, never precede it. Cite the launch
ordinal, the log lines (as `~` paths and counts, no personal paths) and the hashes.

### 1. 56b-1 Steam bridge built-in launch registers its selection, runs, and Stop clears it
expected: Avernum 6 (206060) under no-crossover.sb writes a [Shell] Engine: 206060 uses engine=pinned name="Wine-Staging 11.20 + DXVK-macOS 1.10.3 (built-in)" version=11.20 reason=cx-missing line, runs under the pinned wineserver, and after Stop exactly one [Shell] Engine: 206060 selection cleared (was <same label>) line is written at or after the Stop click and none before it.
result: pending

### 2. 56b-2 the DRM restore and the install's redist switch reach Rust
expected: DRM half: a SteamStub DRM-mode launch writes a [Shell] Engine: <appId> uses engine=crossover build=<build> reason=cx-healthy line and no "DRM launch cannot switch the bottle back to CrossOver" refusal (skipped, with the reason, when no SteamStub title exists). Install half: an install over an existing per-game bottle writes the same [Shell] registration line at the redist step, with no clear line until a later launch ends (skipped, with the reason, when no cheap trigger exists). The result names both halves.
result: pending

### 3. 56b-3 CrossOver only under ~/Applications still launches on CrossOver
expected: With CrossOver moved to ~/Applications, a plain Avernum 6 launch writes Engine: 206060 uses engine=crossover build=<build> reason=cx-healthy with no reason=cx-missing, and its wine and wineserver processes run from $HOME/Applications/CrossOver.app; after the move back, the control launch runs from /Applications/CrossOver.app.
result: pending

### 4. 56c-3 the no-CrossOver note's dismissal comes from Rust and persists
expected: Under no-crossover.sb the no-CrossOver note shows on a fallback-engine game page, Dismiss hides it at once, steam_engine_notices.json then holds noCrossoverNoteDismissed true with its __timestamp entry, and after a second sandboxed launch the note stays hidden on that page and on another title's page; the original file is restored with a matching shasum.
result: pending
