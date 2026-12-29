---
phase: quick-261229-vij
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs
  - src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/installed.rs
  - src-tauri/crates/gamelib-steamlaunch/src/elf.rs
  - src-tauri/crates/gamelib-steamlaunch/src/proton.rs
  - src-tauri/crates/gamelib-steamlaunch/src/macho.rs
  - src-tauri/crates/gamelib-steamlaunch/src/lib.rs
  - src-tauri/crates/gamelib-steamlaunch/src/ctx.rs
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs
  - src-tauri/crates/gamelib-steamlaunch/src/scripts.rs
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--host-unsupported-linux.json
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json
  - src-tauri/crates/gamelib-app/src/steam_actions.rs
  - src-tauri/src/steamlaunch_dispatch.rs
  - src/common/types/steam.ts
  - src/common/types.ts
  - src/frontend/screens/Settings/sections/GamesSettings/index.tsx
  - src/frontend/screens/Settings/sections/GamesSettings/__tests__/runAdvancedTabs.test.ts
  - src/frontend/screens/Settings/sections/GamesSettings/__tests__/enginePlacement.test.ts
  - src/frontend/screens/Settings/components/__tests__/LaunchWithoutSteam.test.tsx
  - .planning/todos/pending/2026-12-27-launch-without-steam-is-macos-only.md
  - .planning/todos/completed/2026-12-27-launch-without-steam-is-macos-only.md
  - .planning/todos/pending/2026-12-29-live-checks-of-launch-without-steam-on-windows-and-linux.md
autonomous: true
requirements: [QUICK-261229-vij]
source_todo: .planning/todos/pending/2026-12-27-launch-without-steam-is-macos-only.md

estimate:
  tokens: 170000
  raw_tokens: 170000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "On Windows, Play with Launch without Steam on starts the installed game's own exe, and Stop and the game's own exit both end the run in GameLib"
    - "On Linux a native game starts from its own binary, and a Windows game starts in the prefix Steam made for it, with the Proton that made it (D-01, D-03, D-07)"
    - "On Linux a Windows game that has never run through Steam, or whose Proton or runtime is gone, still plays through Steam, and its settings show no toggle (D-02)"
    - "A game with Steam DRM shows the toggle disabled on every system; a game that uses the Steam API, or could not be read, gets the warning (D-05)"
    - "A Windows game that must run as administrator is handed to the normal Steam launch instead of failing"
    - "The Steam card with the toggle is in the game's Run settings on every system, and never shows as an empty card (D-08)"
    - "The before and after scripts run around each of the new launches (D-09)"
    - "A game that closes within 15 seconds gets the offer to play with Steam on Windows and Linux too, and a game Steam took over is reported as such (D-06)"
    - "macOS behaves as before (D-11)"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamlaunch/src/installed.rs"
      provides: "The Windows and Linux arms: launch entry, exe resolution, PE probes over an install folder, verdict and launch"
      contains: "impl BridgeProbes for InstalledProbes"
    - path: "src-tauri/crates/gamelib-steamlaunch/src/elf.rs"
      provides: "Bounded read of an ELF binary's needed libraries and the Steam API answer"
      contains: "pub fn links_steam_api"
    - path: "src-tauri/crates/gamelib-steamlaunch/src/proton.rs"
      provides: "Prefix, Proton and runtime found from Steam's own records, and the command and environment built from them"
      contains: "pub struct ProtonRun"
    - path: "src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs"
      provides: "Verdict, launch, exit and fallback on win32 and linux over real PE bytes and a stand-in Proton"
    - path: ".planning/todos/pending/2026-12-29-live-checks-of-launch-without-steam-on-windows-and-linux.md"
      provides: "The operator's live checks"
      contains: "ready: live-gate"
  key_links:
    - from: "src-tauri/crates/gamelib-steamlaunch/src/direct.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/installed.rs"
      via: "verdict_and_input and launch_without_steam route win32 and linux to the installed arms"
      pattern: "installed::"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/installed.rs"
      to: "src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs"
      via: "the scans-taking DRM functions over DirectHost.pe_scans"
      pattern: "drm_stamp::"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/installed.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/proton.rs"
      via: "proton::plan at every verdict and again at the launch"
      pattern: "proton::plan"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/proton.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/stop.rs"
      via: "resolve_install_folder finds the required runtime by appid in every library"
      pattern: "resolve_install_folder"
    - from: "src-tauri/crates/gamelib-app/src/steam_actions.rs"
      to: "src/common/types/steam.ts"
      via: "the verdict's kind words, checked strictly on the way to the renderer"
      pattern: "linux-native"
    - from: "src/frontend/screens/Settings/sections/GamesSettings/index.tsx"
      to: "src/frontend/screens/Settings/components/LaunchWithoutSteam.tsx"
      via: "the Steam card, gated by store and no longer by system"
      pattern: "isSteamTitle && \\("
---

<objective>
Make "Launch without Steam" work on Windows and Linux: the Windows game's exe on Windows, the native binary on Linux, and a Windows
game on Linux through the prefix and the Proton Steam already uses for it.

Purpose: operator decision of 2026-12-27, the feature is not Mac only.
Output: three new launch kinds (`windows`, `linux-native`, `proton`) behind the verdict, cache, launch, scripts, Stop and follow that the
Mac-native launch already has, the Settings card on every system, and a todo with the live checks.

All of D-01 to D-11 in `261229-vij-CONTEXT.md` are locked. Nothing in it proved unworkable.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/quick/261229-vij-launch-without-steam-on-windows-and-linu/261229-vij-CONTEXT.md
@.planning/todos/pending/2026-12-27-launch-without-steam-is-macos-only.md

Load `Skill("gamelib-conventions")` for the todo frontmatter, the Rust shutdown contract and the verify rules before the matching work.
Read no other SUMMARY files.

## What the code says (settled while planning; build on it, do not re-derive)

**How a Proton run ends, and how Stop ends it.** The tracked leader is the outermost command (the runtime's entry point, or `proton`
when it requires no runtime). `gamelib-proc` makes a game leader its own session and group. Two cases:
- In the runtime container, the game may sit in another session, but pressure-vessel's adverb is a subreaper that does not exit until
  every descendant has exited, and the container shares the host's pids. So the leader lives as long as the game, and
  `kill_tree::end_game_tree` reaches the rest as "escapers" (descendants by parent chain outside the group, recorded before the signal).
- With no container, Wine's double fork breaks the parent chain, but its processes stay in the leader's group, which the group signal
  reaches. `wineserver` puts itself in its own session and ends by itself when its clients are gone.
So the existing tracked kill works for both, and the run must wait with `GameEnd::Close` (leader and group gone), not `GameEnd::Exit`:
with `Exit` and no container the game could outlive its leader unseen. No new kill code (shutdown contract).
Known limit, to record and not to work around: a game run with no container whose child opened a session of its own outlives both.

**The follow under Proton.** `procscan` matches a command line or `/proc/<pid>/exe` under the install folder. A Wine process has a
`Z:\...` command line and Wine's loader as its exe, so the scan never reports a Proton game wrongly, and it cannot see one that is left.
That is why the run itself waits for the group. The RunningAppID poller still reports Steam taking over (D-06). Add no scan of process
environments: `wineserver` and Wine's services linger after the game and would read as a second process.
A folder scan also cannot stop a Proton game after GameLib was killed and restarted. That limit goes in the SUMMARY.

**Launch entry not read (offline, nothing cached).** On Linux the install type is then unknown and the toggle shows with the warning, also
for a Windows game with no prefix. Play goes to Steam, so nothing breaks. Record it in the SUMMARY as a known limit.

**Windows, an exe that needs administrator rights.** `CreateProcess` answers os error 740 and nothing starts. GameLib does not ask for
elevation; the launch goes to Steam, which does.

**Which library holds the prefix.** The install path is always `<library>/steamapps/common/<dir>` (`reconcile.rs` and the polls build it
so), and Steam keeps `compatdata` in the library that holds the game. So the prefix is derived from the install path, which is right for a
second library. The runtime is a Steam app of its own and may be in another library, so it is found by appid through the appmanifests.

**PE probes off macOS.** The scans (`gamelib_steambridge::prod::InProcessScans`) run in process on every system. Only
`ProdBridgeProbes` needs the bridge head and a bottle. The DRM functions take `&BridgeCtx` but use only `ctx.scans`.

**Proton's own records** (read in Valve's Proton scripts 5.0 to 10.0 and the steam-runtime-tools docs):
- `config_info` in the compatdata folder holds, one per line, the prefix version, folders inside the Proton folder (fonts, lib, lib64),
  the Steam client folder, file times, the default prefix folder and flags. Proton compares the whole text on each start and refreshes the
  prefix when it differs. So run Proton by the path text recorded there, and hand it the recorded client folder.
- Proton 5.0 and older write no `config_info`: D-02 applies to those prefixes.
- `toolmanifest.vdf` has `manifest/version` "2", `commandline` such as `/proton %verb%`, and `require_tool_appid` (sniper 1628350 for 8 to
  10, soldier 1391110 for 5.13 to 7). The runtime's own is `/_v2-entry-point --verb=%verb% --`. The outer tool's command comes first. The
  first word is relative to the tool's folder.
- `STEAM_COMPAT_TOOL_PATHS` lists the tool folders, innermost first; `STEAM_COMPAT_LIBRARY_PATHS` lists the `<library>/steamapps` folders in
  use. Both are colon lists. A container cannot see a second library without them, so they join the three variables of D-03.
- Without `SteamGameId`, Proton's `steam.exe` helper starts the game and waits, and does no Steam setup. Proton's per-game workarounds key on
  `SteamAppId`/`SteamGameId`, so they do not apply under D-04.

## Interfaces the tasks change

- `gamelib-steamlaunch/src/direct.rs`: `DirectLaunchKind`, `DirectHost`, `DirectRun`, `verdict_and_input`, `read_cached`, `log_and_store`,
  `cached_binary_is_gone`, `compute_bridge`, `launch_mac_native_without_steam`, `launch_without_steam`, `run_before_script`,
  `report_early_exit`, `FunnelDirectGames::start`.
- `DirectHost` is built in five places: `gamelib-steamlaunch/src/ctx.rs`, the tests in `watch.rs`, `tests/golden_direct_launch.rs` (two),
  `tests/launch_handoff.rs`, and the tests in `src-tauri/src/steamlaunch_dispatch.rs`.
- `Files` port: `stat`, `read(max_len)`, `read_range`, `list_dir(max_entries)`.

## Working rules for this plan

- No new dependency: `Cargo.lock` must not change. Cargo commands use `--locked`.
- Do not touch `src-tauri/crates/gamelib-shortcuts` or the untracked `GameLib_*.dmg`. Stage only the files listed above, by name.
- One commit per task, `feat(261229-vij): ...`.
- `CARGO_TARGET_DIR` is private (see the commands). Remove it at the end.
- Give cargo commands a 600000 ms timeout: the first build of a target directory takes a few minutes.
- Baseline at `4628ccb6e8`: the three crates pass 2466 tests; clippy (`+1.99.1`, `-D warnings`) and `cargo fmt --check` are clean; both
  cross-checks finish here.
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Windows end to end, from the settings toggle to the game's exit</name>
  <reversibility rating="reversible">New arms behind the existing verdict port; the cache record keeps its shape.</reversibility>
  <files>src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs, src-tauri/crates/gamelib-steambridge/src/launch_exe.rs, src-tauri/crates/gamelib-steamlaunch/src/direct.rs, src-tauri/crates/gamelib-steamlaunch/src/installed.rs, src-tauri/crates/gamelib-steamlaunch/src/lib.rs, src-tauri/crates/gamelib-steamlaunch/src/ctx.rs, src-tauri/crates/gamelib-steamlaunch/src/play.rs, src-tauri/crates/gamelib-steamlaunch/src/watch.rs, src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs, src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs, src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs, src-tauri/crates/gamelib-app/src/steam_actions.rs, src-tauri/src/steamlaunch_dispatch.rs, src/common/types/steam.ts, src/common/types.ts, src/frontend/screens/Settings/sections/GamesSettings/index.tsx, src/frontend/screens/Settings/sections/GamesSettings/__tests__/runAdvancedTabs.test.ts, src/frontend/screens/Settings/sections/GamesSettings/__tests__/enginePlacement.test.ts, src/frontend/screens/Settings/components/__tests__/LaunchWithoutSteam.test.tsx</files>
  <read_first>
    `src-tauri/crates/gamelib-steamlaunch/src/direct.rs` (whole file, once), `src-tauri/crates/gamelib-steamlaunch/src/prod.rs` lines 935-1084
    (`ProdBridgeProbes`), `src-tauri/crates/gamelib-steambridge/src/drm_stamp.rs` lines 60-200,
    `src-tauri/crates/gamelib-steambridge/src/launch_exe.rs` lines 55-165 and `executable_segments`,
    `src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs` (how recorded PE bytes are read and written out).
  </read_first>
  <behavior>
    Write `tests/direct_hosts.rs` first, with platform `win32`, a fake HOME, the real `InProcessScans`, and PE bytes taken from the recorded
    `gamelib-steambridge/tests/fixtures/golden/direct_bridge_verdict` cases (clean, Steam API import, SteamStub, CEG):
    - Clean exe: applies, kind `windows`, warning `none`; the launch starts that exe with the entry's split arguments in the install folder;
      statuses are `playing` then `done`; before and after scripts each run once; the verdict is cached and a second question reads no PICS.
    - Steam API import, and a `steam_api64.dll` two folders below the exe: warning `steam-api`. SteamStub and CEG: `steam-drm`. An exe that is
      no PE: `unknown`, not cached.
    - Known-fix CEG: `steam-drm` with no PICS read.
    - Launch entry: a `betakey` entry listed first is not taken; a `default` entry beats a `config` one; a 64-bit entry beats a 32-bit one of
      the same type; `bin\Game.exe` resolves; `..\x.exe`, `C:\x.exe` and an address with a colon do not (no binary, `unknown`, Play uses Steam).
    - A workingdir that exists inside the install folder is used; a blank, missing or escaping one gives the install folder.
    - The start answers the elevation error: outcome `ViaSteam`, the after script runs, no `direct-launch-failed` notice, one warn line. Any
      other start error: `NotStarted` and that notice, as now.
    - The leader ends by itself after 5 s with no successor: the offer to play. With the RunningAppID poller reporting the app: the
      took-over notice. Ended by Stop: neither.
    - A pure test of the child environment: inherited `SteamAppId`, `SteamGameId`, `SteamOverlayGameId` and `STEAM_COMPAT_*` are dropped for the
      new kinds, and the environment is passed through unchanged for `mac-native`.
    - `without_steam_needs_adoption` is false for `windows`, `linux-native` and `proton` with a pending record and a `steam-api` warning.
    - `steam_actions`: each new kind word passes through; an unknown word still fails.
    - A platform that is none of the three answers `host-unsupported`.
  </behavior>
  <action>
**Bridge crate (D-05).** In `drm_stamp.rs` give `contained_under`, `detect_drm_wrapper`, `detect_launch_drm_wrapper` and `detect_exe_steam_drm`
forms that take `&dyn PeScans` in place of `&BridgeCtx`; the existing functions become one-line callers with `ctx.scans`, so no other caller
changes. In `launch_exe.rs` make `executable_segments`, `launch_entries`, `applies_to_branch`, `type_rank` and `DEFAULT_LAUNCH_BRANCH` public
for reuse. Change no behaviour there.

**Kinds and host fields.** Add `Windows` ("windows"), `LinuxNative` ("linux-native") and `Proton` ("proton") to `DirectLaunchKind`. Add to
`DirectHost`: `pe_scans` (`Arc<dyn PeScans>`, production `InProcessScans`) and `libraries` (`Arc<dyn SteamLibraries>`, the same instance
`StopHost` gets; Task 3 reads it). Fill both in all five places that build a `DirectHost`. The record keeps its members, so `CACHE_VERSION`
stays 4 (D-10).

**New module `installed.rs`: the arms for a game installed by Steam on Windows and Linux.** Its header says what the module covers and that it
only reads (D-04).
- Launch entries: split the one bounded PICS read out of `read_launch_entry` so a caller gets the appinfo and can ask it for more than one
  system. A picker for these hosts keeps the entries that apply to the public branch, sorts them stably by `type_rank` and then puts
  `osarch` "32" after the rest, and takes the first tagged for the system (the `oslist` split on commas), else the first untagged one that fits
  (any for `windows`). `pick_launch_entry` stays as it is for macOS and the bridge (D-11).
- Exe and workingdir: resolve through `executable_segments` under the install folder, segment by segment with `Files::stat`; the exe must be a
  file, the workingdir a folder. Blank or unusable workingdir means the install folder, which is what Steam does. Put the resolved absolute
  folder in `LaunchPlan.working_dir`.
- `InstalledProbes` implements `BridgeProbes` over the install folder, `DirectHost.pe_scans`, the known-fix port and the entry already read.
  `pe_drm` and `pe_imports` follow `ProdBridgeProbes`, with the scans-taking DRM functions and the install folder as the container.
  `pe_steam_api_dlls` walks the install folder with `find_runtime_loaded_steam_api_dlls`, plus the Unreal Steamworks folder.
- Split the exe part of `compute_bridge` (DRM, imports, shipped dlls) into a function both use, so the rules exist once (D-05); the bridge's own
  answer and log lines stay byte for byte. Keep the bridge arm's panic catch around the new computation too: a probe that panics answers
  `unknown`.

**Verdict.** In `verdict_and_input` keep the `darwin` path as it is, send `win32` to the new arm, and answer every other platform
`host-unsupported` (Task 2 adds `linux`). The new arm: the owner entry must be installed with a path (else `route-unsupported`, as on macOS),
the buildid comes from `acf_buildid` with source "native", then `read_cached` with the binary-is-gone check, then the computation and
`log_and_store`. Correct the doc comment that says the input is not needed off macOS.

**Launch.** Move the body of `launch_mac_native_without_steam` after its argv and folder are known into one shared function that takes the kind
and the `DirectRun`; the Mac function stays public with the same signature and the same log text. The kind goes into the "started" and
early-exit lines. `DirectRun` gains `env` (`None`: the shell's environment unchanged, which is what macOS sends; `Some(set)`: inherited
`SteamAppId`, `SteamGameId`, `SteamOverlayGameId` and every `STEAM_COMPAT_*` are dropped, then `set` is added) and `end` (a `GameEnd`; `Exit` for
macOS, Windows and native Linux). GameLib may itself be started from Steam, so an inherited id would name the wrong app; none is ever added
(D-04). The new arm checks that the exe is still inside the install folder and still a file before it starts it, and runs in the plan's
folder when that is the install folder or below it, else in the install folder. The scripts, statuses, follow and notices are the shared ones
(D-06, D-09).

**Elevation.** `FunnelDirectGames` maps a spawn error whose raw OS code is 740 to one fixed constant through a small pure function, and passes
every other error as now. `launch_without_steam` turns that constant into the after script plus the existing `ViaSteam` answer with a fixed
reason and a warn line. It never asks for elevation itself.

**Renderer (D-08).** Accept the three new kind words in `steam_actions.rs` and add them to `SteamDirectLaunchView` in `src/common/types/steam.ts`.
In `GamesSettings/index.tsx` add `isSteamTitle` (a per-game page whose `gameInfo` runner is steam, read with `isStore`) and gate the Steam card
with it. `isMacSteamTitle` and its other uses stay. Both controls in the card already return nothing when they do not apply, and
`index.scss` hides a card that holds only its title, so no empty card shows; say so in the comment above the card. Leave
`SteamOverlayOverride.tsx` alone. Update the comment on `launchWithoutSteam` in `src/common/types.ts`, which says macOS. In
`runAdvancedTabs.test.ts` and `enginePlacement.test.ts` expect the new gate, assert that the hide rule is present in `index.scss`, and add the new
kinds to `LaunchWithoutSteam.test.tsx`.
  </action>
  <verify>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --test direct_hosts 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app 2>&1 | grep -E "^test result: FAILED|FAILED|panicked|^error" | tail -30; test "${PIPESTATUS[0]}" = 0'</automated>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-shell --bin gamelib-shell -- steamlaunch_dispatch 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo check --locked --manifest-path src-tauri/Cargo.toml --tests -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app --target x86_64-pc-windows-gnu 2>&1 | grep -E "^(warning|error)|Finished" | tail -15'</automated>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check | head -20 && cargo +1.99.1 clippy --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app --all-targets --no-deps -- -D warnings 2>&1 | tail -15'</automated>
    <automated>bash -o pipefail -c 'npx jest --selectProjects Frontend --silent --runTestsByPath src/frontend/screens/Settings/sections/GamesSettings/__tests__/runAdvancedTabs.test.ts src/frontend/screens/Settings/sections/GamesSettings/__tests__/enginePlacement.test.ts src/frontend/screens/Settings/sections/GamesSettings/__tests__/ScriptsCard.test.tsx src/frontend/screens/Settings/components/__tests__/LaunchWithoutSteam.test.tsx 2>&1 | grep -E "^(Tests|Test Suites|FAIL)|●" | tail -20 && pnpm codecheck 2>&1 | tail -10'</automated>
    <automated>npx prettier --check src/common/types/steam.ts src/common/types.ts src/frontend/screens/Settings/sections/GamesSettings/index.tsx src/frontend/screens/Settings/sections/GamesSettings/__tests__/runAdvancedTabs.test.ts src/frontend/screens/Settings/sections/GamesSettings/__tests__/enginePlacement.test.ts src/frontend/screens/Settings/components/__tests__/LaunchWithoutSteam.test.tsx</automated>
  </verify>
  <done>
    With platform `win32`, a clean game's verdict, launch, scripts, exit and cache are covered by a passing test over real PE bytes, and the
    DRM, Steam API, unreadable, elevation, early-exit and took-over cases answer as listed. The Steam card is gated by store. No recorded macOS
    case changed. The Windows cross-check finishes with no warning. Covers D-04, D-05, D-06, D-08, D-09, D-10, D-11.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Native Linux games, chosen by what is installed</name>
  <reversibility rating="reversible">A new reader and one more arm of the same verdict.</reversibility>
  <files>src-tauri/crates/gamelib-steamlaunch/src/elf.rs, src-tauri/crates/gamelib-steamlaunch/src/macho.rs, src-tauri/crates/gamelib-steamlaunch/src/installed.rs, src-tauri/crates/gamelib-steamlaunch/src/direct.rs, src-tauri/crates/gamelib-steamlaunch/src/lib.rs, src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs, src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--host-unsupported-linux.json, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json</files>
  <read_first>
    `src-tauri/crates/gamelib-steamlaunch/src/macho.rs` lines 1-325 (bounds, `Links`, the `Walk`), and the `deltas.json` entry and the fixture
    named above, with the macOS no-entry case beside it for the shape of the recorded reads.
  </read_first>
  <behavior>
    `elf.rs`, over an in-memory `Files` and hand-built bytes:
    - 64-bit and 32-bit little-endian binaries that need `libsteam_api.so`: `Links`. One that needs only `libc.so.6`, and a static binary with
      no dynamic segment: `Clean`.
    - A script, an empty file, a big-endian file, a truncated header, a program header table past the end, more program headers than the
      bound, a string table offset that overflows, and a dynamic segment over the bound: `Unreadable`, and never a panic. Record the reads and
      assert that none is longer than the module's bounds.
    `direct_hosts.rs`, platform `linux` (`#[cfg(unix)]`):
    - A game with a Linux entry whose file exists: kind `linux-native`; it starts that file with the entry's arguments in the install folder,
      `playing` then `done`, both scripts once. A shipped `libsteam_api.so` anywhere in the walk: `steam-api`. A shell script entry with none
      shipped: `unknown`, and it still starts.
    - Both a Linux and a Windows build on disk: native. A Linux entry whose file is absent and a Windows entry whose exe is there (Steam Play
      forced): not native (D-07).
    - An untagged entry fits Linux unless its name ends in a Windows type; `game.x86_64` and `start.sh` fit, `Game.EXE` and `run.bat` do not.
    - A Windows entry `Bin\game.exe` finds `bin/Game.exe` on a case-sensitive `Files` (use the in-memory one: this Mac's disk folds case).
    - A cached native verdict whose binary is gone is computed again.
  </behavior>
  <action>
**`elf.rs` (D-05).** In the style of `macho.rs`: every read through `Files::read_range` with a length this module chose, checked arithmetic, and
a header comment that says what is trusted (nothing). Read the identification, class and byte order (little-endian only), the program headers
(at most 128, of the exact entry size for the class), the dynamic segment (at most 1 MiB), map the string table's address to a file offset
through the loadable segments, and read each needed name with a short bounded read (256 bytes). `needed_libraries` answers `None` when anything
does not parse; `links_steam_api` answers the existing `Links` type, matching a needed name whose last path part starts with
`libsteam_api.so`.

**Shipped files.** Give the private walk in `macho.rs` a name predicate, keep `find_mac_steam_api_files` as its Mac caller with the same result,
and add a caller for `libsteam_api.so`. Depth and entry bounds stay.

**Linux arm in `installed.rs` (D-07).** Send `linux` there from `verdict_and_input`. One PICS read answers both the Linux and the Windows entry.
The untagged rule for Linux is the one in the behaviour list (Windows types: exe, bat, cmd, com, msi, and app for a Mac bundle, compared without
case). The install type is what is on disk: the Linux entry's file exists, native; else the Windows entry's exe exists, a Windows game; else
unknown with no binary under kind `linux-native`, and Play goes through Steam as it does on macOS for a game with no binary. When both exist,
native wins, because that never opens the prefix. On Linux the exe and workingdir lookups of a Windows entry fall back per segment to a
case-insensitive match in one bounded `list_dir`; native entries match exactly.
Known-fix CEG comes first, as in every arm. Then native: shipped `libsteam_api.so` or a link to it is `steam-api`, unreadable is `unknown`,
else `none`. A Windows game answers `route-unsupported` in this commit; Task 3 gives it its own arm. `read_cached` is asked for both Linux
kinds. On Linux a `steam-drm` answer is not stored: the record names no file, and Steam keeps the buildid when a game is switched
between its Linux and Windows build, so a stored one could outlive the build it was about.
Launch a native game through the shared launch of Task 1 with `GameEnd::Exit` and no added variables (D-04, D-09). It runs with the system's own
libraries, not in Steam's runtime; a game that misses one ends at once and gets the offer to play with Steam. Say that in the module header.

**Recorded case.** `dl--host-unsupported-linux` was recorded when Linux was refused. Amend its result and reads to the new answer, and extend its
entry in `deltas.json` with this task's id and the reason, as 90.4-04 did. If another recorded case changes, explain it the same way; do not
re-record.
  </action>
  <verify>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --lib elf 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -10 && cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --test direct_hosts --test golden_direct_launch --test golden_loader 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch 2>&1 | grep -E "^test result: FAILED|FAILED|panicked|^error" | tail -30; test "${PIPESTATUS[0]}" = 0'</automated>
    <automated>grep -c "261229-vij" src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json # [HEAD=0 EXPECT>=1 @4628ccb6e8]</automated>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; CRATE_CC_NO_DEFAULTS=1 CC_x86_64_unknown_linux_gnu="zig cc -target x86_64-linux-gnu" AR_x86_64_unknown_linux_gnu="zig ar" cargo check --locked --manifest-path src-tauri/Cargo.toml --tests -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app --target x86_64-unknown-linux-gnu 2>&1 | grep -E "^(warning|error)|Finished" | tail -15'</automated>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check | head -20 && cargo +1.99.1 clippy --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --all-targets --no-deps -- -D warnings 2>&1 | tail -15'</automated>
  </verify>
  <done>
    With platform `linux`, a native game's verdict, launch, scripts and exit are covered by passing tests, the install type follows the files on
    disk, and hostile ELF bytes answer `unknown` within the bounds. The amended case is explained in `deltas.json`. The Linux cross-check
    finishes with no warning. No prettier check: every non-Rust file this task writes is prettier-ignored (`--file-info` says so for the
    fixtures). Covers D-05, D-07, D-09, D-11.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Windows games on Linux through Steam's own prefix and Proton, and the close-out</name>
  <reversibility rating="costly">The run writes to the prefix Steam also uses, so the wrong Proton or client folder would change it. D-01 to D-03 settle this; no checkpoint.</reversibility>
  <files>src-tauri/crates/gamelib-steamlaunch/src/proton.rs, src-tauri/crates/gamelib-steamlaunch/src/installed.rs, src-tauri/crates/gamelib-steamlaunch/src/direct.rs, src-tauri/crates/gamelib-steamlaunch/src/watch.rs, src-tauri/crates/gamelib-steamlaunch/src/stop.rs, src-tauri/crates/gamelib-steamlaunch/src/play.rs, src-tauri/crates/gamelib-steamlaunch/src/scripts.rs, src-tauri/crates/gamelib-steamlaunch/src/lib.rs, src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs, .planning/todos/pending/2026-12-27-launch-without-steam-is-macos-only.md, .planning/todos/completed/2026-12-27-launch-without-steam-is-macos-only.md, .planning/todos/pending/2026-12-29-live-checks-of-launch-without-steam-on-windows-and-linux.md</files>
  <read_first>
    `src-tauri/crates/gamelib-steamlaunch/src/stop.rs` lines 180-220 (`resolve_install_folder`),
    `src-tauri/crates/gamelib-steamfiles/src/kv_text.rs` (`Limits`, `parse`, `merged`),
    `src-tauri/crates/gamelib-launch/src/game/end.rs` (`GameEnd`),
    `src-tauri/crates/gamelib-steambridge/src/session/ports.rs` lines 80-97 (`GameScripts`).
  </read_first>
  <behavior>
    `proton.rs`, over an in-memory `Files`:
    - A Proton 9 prefix in a second library with sniper in the first: the exact command is the sniper entry point, `--verb=waitforexitandrun`,
      `--`, the Proton script, `waitforexitandrun`, then the exe and its arguments; the exact five variables, with both libraries' `steamapps`
      folders listed once each and the tools listed innermost first; none of them is an app id.
    - A Proton with no required tool: the Proton script is the first word.
    - The recorded client folder is passed when it exists, else the `defaultSteamPath` setting.
    - No answer for each of: no compatdata folder, no `pfx`, no `config_info`, a `config_info` that is too long or not text, recorded folders that
      are gone, recorded folders under two different Protons, no `toolmanifest.vdf`, a manifest version other than 2, a required runtime that is
      not installed, a runtime that requires itself, a chain longer than four, a command with a quote or a dollar sign or whose first word is not
      rooted, a first word that leaves the tool's folder or is no file, an install path that is not `<library>/steamapps/common/<dir>`, an appid
      that is not digits, and a path holding a colon.
    `direct_hosts.rs`, platform `linux` (`#[cfg(unix)]`), Windows build on disk with real PE bytes:
    - Clean: kind `proton`, warning `none`; the run ends with `GameEnd::Close`; the before script is given `<compatdata>/<appid>/pfx`.
    - SteamStub: `steam-drm`, also with no prefix, so the toggle shows disabled. Clean with no prefix: `route-unsupported`; the prefix then
      appears and the next question applies, with no second PICS read. The Proton folder removed after that: `route-unsupported` again, and
      Play answers `ViaSteam`.
    - The built command really runs: a stand-in runtime and Proton written as shell scripts in the temp folder note their arguments and
      environment and run the next word; the test starts the command as built, with a path that holds spaces, and reads back the order, the
      variables and the exe path.
  </behavior>
  <action>
**`proton.rs` (D-01, D-02, D-03).** One public entry, `plan`, from the `Files` port, a runtime lookup by appid, the install path, the appid and
the client folder setting, to an `Option<ProtonRun>` (`command`: the words before the exe; `env`; `prefix`). `None` means D-02, with one info
line naming the step that failed and no path. It reads only and creates nothing.
- Prefix: from the install path, whose parents must be `common` and `steamapps`, take `compatdata/<appid>` beside `common`. It needs a `pfx` folder
  and a `config_info` of at most 64 KiB of text. The `version` file is a label and is not read.
- Proton: for each absolute line, walk up to the first folder that holds a file `proton` and a file `toolmanifest.vdf`. All that find one must
  agree. Keep the path as the record spells it. The client folder is the first absolute line outside that folder that is an existing
  folder.
- Tools: read `toolmanifest.vdf` with `gamelib_steamfiles::kv_text` under small limits. Follow `require_tool_appid` outwards, at most four tools
  and never one twice. Split the command on blanks, put `waitforexitandrun` for `%verb%`, and refuse anything the behaviour list refuses rather
  than guess at shell rules. The first word must be a file inside its tool's folder.
- Variables: `STEAM_COMPAT_DATA_PATH`, `STEAM_COMPAT_CLIENT_INSTALL_PATH`, `STEAM_COMPAT_INSTALL_PATH`, and the two lists
  `STEAM_COMPAT_TOOL_PATHS` and `STEAM_COMPAT_LIBRARY_PATHS`, which the container needs to see a second library. Nothing else is set, and no app
  id in any form (D-04). GameLib's per-game Wine settings are not read (D-01).
- Runtime lookup: change `resolve_install_folder` in `stop.rs` to take `&dyn SteamLibraries` in place of `&StopHost`, update its callers, and
  pass `DirectHost.libraries` from the new arm.

**Proton arm in `installed.rs`.** Replace Task 2's answer for a Windows build on Linux: compute the PE verdict with `InstalledProbes` under kind
`proton` and store it by the shared rule. When it applies, call `proton::plan`: no plan gives `route-unsupported`, which is never stored, so the
toggle appears after the game's first run through Steam. Ask `plan` on every question, a cached one included, and again at the launch. A
`steam-drm` answer needs no plan.

**Launch.** The argv is the plan's command, the exe's host path and the entry's arguments; the environment is the plan's variables through
Task 1's rule; the end is `GameEnd::Close`, for the reason given in the context above. No plan at the launch means `ViaSteam`. Give
`run_before_script` a prefix argument: the plan's prefix here, none elsewhere (D-09). Stop needs no change: its tracked kill comes first and
reaches the whole run.

**Words that say macOS.** Update the module header of `direct.rs` (it says Mac-native throughout), the `scripts` and `kind` docs there, the
`steam-direct` comments in `stop.rs`, the header of `scripts.rs` and the one-shot's doc in `play.rs`, so each names the launches that now
exist. Keep them short. No test, gate or user-facing document says macOS only (README, CHANGELOG and the locale files were searched).

**Todos.** Move the source todo to `completed/` with `git mv` and add a `## Resolution` section: the task id, what each system does now, and that
it has not run on Windows or Linux. Create `2026-12-29-live-checks-of-launch-without-steam-on-windows-and-linux.md` in `pending/` with
`created`, `title`, `area: steam-launch`, then `severity: medium`, `platform: any`, `ready: live-gate` in that order, `files` (the three new modules
and `direct.rs`), a short `## Problem` (tested with stand-ins only) and `## Checks`, numbered, each with what to expect:
1. Windows, a game without Steam DRM, Steam fully closed: turn the toggle on in the game's settings (Run), press Play. The game starts, Steam
   stays closed, GameLib shows it as playing.
2. Windows: Stop ends it. Start it again and quit it in the game: GameLib sees it end.
3. Windows, a game that must run as administrator: Play goes through Steam, with no "Could not launch" notice.
4. Linux, a native game: the same as 1 and 2. If it closes at once, note the library it misses.
5. Linux, a Windows game that has run through Steam, Steam fully closed: the same as 1 and 2, and the saves made through Steam are there.
   After Stop no process of the game is left (`ps`). The end shows within a few seconds of quitting.
6. The same with the game in a second Steam library, and with Proton in the first.
7. After 5, play that game through Steam once: it starts as before, with no first-time setup that keeps coming back.
8. Linux, a Windows game never run through Steam: no Steam card. Run it once through Steam: the toggle is there.
9. On each system, a game with Steam DRM: the toggle is disabled, with its reason behind the (i).
10. On each system, a game that uses the Steam API and closes without Steam: the offer to play with Steam comes up. Write down the
    milliseconds in the log line "the launch process exited"; on Linux Proton's own start and end count towards the 15 seconds, so note any
    game that closed at once and got no offer.
11. On each system, a game that restarts itself through Steam: GameLib says that Steam started it and turns the setting off.
12. On each system, a before and an after script: each runs once.
13. The settings page of a game on each system never shows an empty Steam card.
14. macOS: a Mac game and a bridge game still start without Steam, as before.
Match the wrap and tone of the todos beside it; prettier ignores `.planning`.

**Last.** Run `graphify update .` (its output is not committed) and delete the private target directory.
  </action>
  <verify>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --lib proton 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -10 && cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --test direct_hosts --test golden_stop 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app 2>&1 | grep -E "^test result: FAILED|FAILED|panicked|^error" | tail -30; test "${PIPESTATUS[0]}" = 0'</automated>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; CRATE_CC_NO_DEFAULTS=1 CC_x86_64_unknown_linux_gnu="zig cc -target x86_64-linux-gnu" AR_x86_64_unknown_linux_gnu="zig ar" cargo check --locked --manifest-path src-tauri/Cargo.toml --tests -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app --target x86_64-unknown-linux-gnu 2>&1 | grep -E "^(warning|error)|Finished" | tail -15 && cargo check --locked --manifest-path src-tauri/Cargo.toml --tests -p gamelib-steamlaunch --target x86_64-pc-windows-gnu 2>&1 | grep -E "^(warning|error)|Finished" | tail -15'</automated>
    <automated>bash -o pipefail -c 'export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-vij-target"; cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check | head -20 && cargo +1.99.1 clippy --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app --all-targets --no-deps -- -D warnings 2>&1 | tail -15'</automated>
    <automated>bash -c 'cd src-tauri/crates/gamelib-steamlaunch/src && ls installed.rs elf.rs proton.rs >/dev/null && ! awk "FNR==1{t=0} /#\[cfg\(test\)\]/{t=1} !t && !/^[[:space:]]*\/\//" installed.rs elf.rs proton.rs | grep -nE "fs::(write|create|remove|rename|copy)|File::create|OpenOptions|Command::new" && echo "the three modules only read"' # [HEAD=error:1 EXPECT==0 @4628ccb6e8]</automated>
    <automated>test "$(grep -c "impossible off macOS" src-tauri/crates/gamelib-steamlaunch/src/direct.rs)" = 0 # [HEAD=1 EXPECT==0 @4628ccb6e8]</automated>
    <automated>bash -o pipefail -c 'test ! -e .planning/todos/pending/2026-12-27-launch-without-steam-is-macos-only.md && test -e .planning/todos/completed/2026-12-27-launch-without-steam-is-macos-only.md && test -e .planning/todos/pending/2026-12-29-live-checks-of-launch-without-steam-on-windows-and-linux.md && pnpm planning-gates 2>&1 | tail -3 && git diff --quiet 4628ccb6e8 -- src-tauri/Cargo.lock src-tauri/Cargo.toml src-tauri/crates/gamelib-steamlaunch/Cargo.toml && echo "no dependency change"'</automated>
  </verify>
  <done>
    A Windows game with a Steam prefix has its command and variables built from Steam's own records and proved by running them over
    stand-ins; every broken or missing record answers `route-unsupported` and Play uses Steam. DRM titles show the disabled toggle with or without
    a prefix. The new modules write nothing. The source todo is closed, the live checks are filed, and the planning gates pass. No prettier
    check: this task's non-Rust files are all under `.planning`, which prettier ignores. Covers D-01, D-02, D-03, D-04, D-06, D-09, D-10.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam's store data to GameLib | The launch entry's executable, arguments and workingdir are written by third parties |
| Game files to GameLib | PE and ELF bytes are third-party and may be hostile |
| Steam's local records to GameLib | `config_info`, `toolmanifest.vdf` and appmanifests name the programs GameLib will run |
| GameLib to the game | Environment and command line handed to a process that outlives GameLib |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261229vij-01 | Elevation of Privilege | `installed.rs` exe resolution | high | mitigate | `executable_segments` refuses `..`, drives and colons; the exe is checked to be a file inside the install folder at the verdict and again at the launch |
| T-261229vij-02 | Elevation of Privilege | `proton.rs` command | high | mitigate | The first word must be a file inside its tool's folder; quotes and dollar signs are refused; the words go to the process as a list, never through a shell |
| T-261229vij-03 | Tampering | Steam's prefix | high | mitigate | Only an existing prefix, only the Proton its own record names, with the recorded path text; anything unclear answers D-02 |
| T-261229vij-04 | Denial of Service | `elf.rs`, `config_info`, `toolmanifest.vdf`, walks | medium | mitigate | Lengths chosen by the reader, checked arithmetic, header, segment, chain, depth and entry bounds, and a panic answers `unknown` |
| T-261229vij-05 | Spoofing | Inherited Steam variables | medium | mitigate | `SteamAppId`, `SteamGameId`, `SteamOverlayGameId` and `STEAM_COMPAT_*` are dropped from the child environment of the new kinds, so another app's id is never passed on |
| T-261229vij-06 | Repudiation | DRM boundary (D-04) | high | mitigate | No `steam_api` or app id file is written and no app id is set; a source gate shows the three modules only read, and an environment test covers the ids |
| T-261229vij-07 | Information Disclosure | Log lines | low | mitigate | Lines name the appid, the kind and a fixed word; no prefix or client folder path |
| T-261229vij-08 | Elevation of Privilege | Windows exe needing administrator rights | medium | mitigate | GameLib never asks for elevation; the launch goes to Steam |
| T-261229vij-09 | Denial of Service | A child in its own session outside a container | low | accept | Only a Proton with no required runtime; recorded in the SUMMARY |
| T-261229vij-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package is added; the last verify proves that `Cargo.lock` and the manifests are unchanged |
</threat_model>

<verification>
- The three crates' tests pass, with the recorded macOS cases unchanged (D-11).
- Both cross-checks finish with no warning. If `zig` or a target is missing on the machine, say so in the SUMMARY and leave that leg to CI.
- The shell's `steamlaunch_dispatch` tests, the four frontend test files, `pnpm codecheck`, fmt, clippy, prettier and the planning gates pass.
- Nothing here can run a game on Windows or Linux. The SUMMARY says so and points to the live-check todo.
</verification>

<success_criteria>
- D-01 to D-11 each have code and a test, or a stated reason in the module header.
- The SUMMARY records: Proton's per-game workarounds do not apply without an app id (D-04), and for a game that has one Proton may refresh the
  prefix when launches alternate between Steam and GameLib; prefixes of Proton 5.0 and older go through Steam; a Proton game cannot be stopped
  from a GameLib that was killed and started again; native games run without Steam's runtime.
</success_criteria>

<output>
Create `.planning/quick/261229-vij-launch-without-steam-on-windows-and-linu/261229-vij-SUMMARY.md` when done
</output>
