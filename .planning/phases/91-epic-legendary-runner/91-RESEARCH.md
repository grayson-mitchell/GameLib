# Phase 91: Epic (legendary) runner - Research

**Researched:** 2026-11-28
**Domain:** Porting the legendary store manager (about 4.1k TS lines plus its sidecar registrations) to Rust over the bundled `legendary` 0.21.0 binary; parsers pinned by real captured transcripts; EOS overlay; sign-in/sign-out; in-process launch.
**Confidence:** MEDIUM overall. HIGH on the TS surface to port and on the Rust seams that already exist; MEDIUM on legendary's output formats (one real offline capture was taken here, the rest is cited from upstream source for a fork whose strings are unverified); LOW on three structural questions that CONTEXT does not settle (see "Open Questions": mixed-runner channels, sync readers of the in-memory library, and per-game settings ownership).

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

- **D-01:** **Claude captures the read-only transcripts by running the bundled legendary against a scratch copy of the operator's signed-in `legendaryConfig`.** Read-only means `list`, `info`, `status`, `launch --dry-run`, `install --info`/size queries and `eos-overlay info`. The operator's real `~/Library/Application Support/gamelib/legendaryConfig` is never written: the copy lives in the scratchpad and is passed through legendary's config-path env, so token refreshes land in the copy.
- **D-02:** **Claude also captures the commands that change state, into a scratch install folder.** That is install and uninstall of a small title (with its download progress lines), repair/verify, update, move and import. The operator picks the title. Update is captured live only if a title has a pending update at capture time; otherwise it is synthesized from the install progress format and labelled synthetic. The operator's real config and `installed.json` are never written.
- **D-03:** **Real transcripts are committed, redacted** (94 D-05 precedent). The account ID, display name, tokens, emails and home paths are scrubbed before commit, and a test fails if any known identifier from the capture machine shows up in a committed fixture. Each fixture records the legendary version it came from.
- **D-04:** **Failure transcripts are real where that is safe, and otherwise synthetic and labelled.** Network-down is captured live: the network is off only for the command (off, run, on, then report back). An expired or invalid login uses a scratch config copy with the token corrupted. Anything else (for example the launch login-failure marker that `launchFailure.ts` classifies) is built from the TS tests and markers and marked `synthetic` in the fixture metadata.
- **D-05:** **Windows and Linux transcripts are the Mac captures with the paths rewritten.** legendary logs through Python's logging on every OS, so the parsers replay the Mac captures with Windows and Linux paths substituted. Real Windows and Linux legendary output is checked in Phase 99. Research confirms which lines, if any, differ by OS (for example the Windows-only overlay registry lines).
- **D-06:** **SC2 is proven by the Mac lifecycle plus goldens, and the in-game overlay check moves to Phase 99.** Live on macOS: install, update check and remove of the overlay from Store Settings. Goldens: per-game enable and disable on Windows (registry) and Linux (Wine prefix), and the launch argv and env with the overlay on. **Amend ROADMAP SC2** to say so (done in this discussion's commit, the same shape as 88 D-16).
- **D-07:** **The in-game EOS overlay on macOS stays out of scope.** The Linux-only prefix lookup (`getWinePrefixFolder` returns null outside Linux) and the Windows-only per-game toggle are ported as they are. A pending todo records the macOS in-game overlay as a possible future capability (`2026-11-27-eos-overlay-in-game-on-macos-wine-prefixes.md`).
- **D-08:** **91 has its own operator gate: a signed 91 build installed over the signed 88.3 build.** It is written as `91-HUMAN-UAT.md` before 91's coding, in the UAT item shape (gamelib-conventions), and any offline step follows the offline-UAT memory. Items: (1) Upgrade survival: the 88.3 -> 91 upgrade keeps the Epic sign-in (no Keychain prompt), the library, installed games and per-game settings; a `kill -9` of GameLib mid-install followed by reopening shows the game incomplete and resumable. (2) Install -> launch -> uninstall: install a small Epic title through the download queue, launch it (playtime recorded, game output in the per-game log through the 88 D-29 capture), then uninstall: files gone, entry returns to not installed; two launches: one native macOS Epic title and one Windows Epic title on CrossOver, both chosen by the operator. (3) Update, repair, move, import: an update clears its badge and the badge stays cleared after a restart, repair finishes, a moved game still launches from its new folder, import adopts an existing install folder. (4) Sign-out/in and the EOS lifecycle: sign out, then open the Epic login: it asks for credentials again, and the logged cookie census shows no Epic session cookies left; sign in again and the library loads; install the EOS overlay, run its update check and remove it from Store Settings (D-06).
- **D-09:** **One phase. The planner may propose a split.** Plan 91 as one phase. If the plan count goes over the planning context budget, the planner proposes a split at plan time for the user's approval (88 D-30 shape). A split shares this CONTEXT, and the gate stays at the end of the last sub-phase.
- **D-10:** **The sign-out wipe is ported as the exact sequence and pinned by a golden.** Rust runs `legendary auth --delete` and then the same wipe steps in the same order as `user.ts` `logout()`. That is `clearEpicStorage` first (a load of the real Epic login origin), then `clearEpicCookies` with its per-host cookie census and verdicts (on macOS through the no-window label, elsewhere through a hidden window), then the credential cleanup (`userInfo` delete and `clearCache('legendary')`), which a failed wipe step never skips. Per-step logging stays the same. A golden records the call sequence and the log lines. The `epicCookieCensus`, `epicLogoutDomains`, `expiryProbe` and `user` tests port as Rust tests. `.planning/debug/resolved/epic-cookie-clear-read-divergence.md` explains why the order matters: nothing opens a window at the Epic login URL after the sweep. Any simplification is filed as a todo, never mixed into the port (D-15).
- **D-11:** **Sign-in keeps its behaviour.** `legendary auth --code` with the same `ERROR: Logging in` stderr check, the `expired` flag cleared on success, and `noteSignInSucceeded('legendary')`. User info is read from legendary's own `user.json` as today. The live proof is gate item 4 (D-08).
- **D-12:** **The TS download manager reaches the Rust legendary install and update through typed shims until 93** (90 D-06 shape). Each shim is a schedule-test row with deleting phase 93. Every other legendary channel becomes a native Rust handler, with no sidecar fallback, the zod entry deleted and the IPC snapshot regenerated (83 D-04/D-06/D-07).
- **D-13:** Goldens are recorded from the TS before porting, in the 88 D-11 shape with the Phase 82 D-05 vacuous-pass guards. Runner-command goldens record argv, env, the redacted log line and the streamed line sequence (88 D-14). The TS is deleted once its goldens pass. There is no flag, and a failure is fixed in Rust, never by bringing the TS back (87 D-06, 88 D-18).
- **D-14:** Event names and payloads stay the same, so the renderer is untouched (86 D-08, 88 D-23).
- **D-15:** Quirks are copied for parity and each one is filed as a todo with the three triage keys. A golden diff never mixes a port with a fix (86 D-03, 88 D-20). The two folded status-check todos are the only deliberate changes in 91, and each is recorded in `deltas.json` (see Folded Todos).
- **D-16:** The launch funnel is already Rust (88.3). In 91, legendary's `launch()`, `syncSaves`, `forceUninstall`, `getSettings` and the settings write-back stop going through the TS `ManagerHooks` channel and become Rust implementations of the trait. The channel itself stays for gog, nile and sideload until 92 (88 D-26).
- **D-17:** Every spawn goes through `gamelib-proc`. Games are `SpawnClass::Game`. Legendary runner commands (auth, list, install, repair, move, import, uninstall, eos-overlay) are `SpawnClass::Helper` through the 88.2 runner, which already owns abort, redaction and the Windows Game Job kill. In-flight work (installs, the `installed.json` watcher) holds a Shutdown Registrant, exit work fits `ExitBudget::DEFAULT`, and boot work is bounded. Load `Skill("gamelib-conventions")` before planning.
- **D-18:** Two-profile rule: the TS golden harness is isolated with `createFakeHomeProfile()`. The D-01/D-02 captures are a named real-profile arm (a scratch copy of the operator's `legendaryConfig`), justified by SC3.
- **D-19:** macOS is the live platform. Windows and Linux are proven by golden replay on the three-OS CI matrix, and real-title checks (including the in-game EOS overlay, D-06) move to Phase 99 (88 D-16).
- **D-20:** v0.11 rules: the gate is written before coding, and the phase's last plan leaves no TS or registration for the modules it ported, except the D-12 shims and the `ManagerHooks` channel that 92 deletes.

### Claude's Discretion

- The crate layout: a `gamelib-legendary` (+cli) crate as the `82-STATE-OWNERSHIP.md` "legendary crate" rows name it, depending on `gamelib-launch`, `gamelib-proc` and `gamelib-store` and never the reverse.
- The parser design (line-oriented state machine or regex table), the fixture format and the redaction tooling.
- How the Rust sign-out reaches the login-window cookie and storage ops: in-process calls in place of the TS `loginWindowSeam`, which stays for its gog, nile and Humble users until their phases.
- Whether library and `installed.json` reads parse legendary's on-disk JSON directly or go through `legendary list --json`, as long as the goldens match.
- The plan and wave breakdown, and the order of sub-slices (research suggests parsers first).

### Deferred Ideas (OUT OF SCOPE)

- The in-game EOS overlay on macOS (CrossOver/Wine prefixes): a new capability. Todo `2026-11-27-eos-overlay-in-game-on-macos-wine-prefixes.md` (D-07).
- The in-game EOS overlay check and real Windows/Linux legendary output -> Phase 99 (D-05, D-06).
- Simplifying the sign-out wipe -> a todo if research sees a simplification (D-10).
- Install and update shims -> deleted in 93 (D-12). `ManagerHooks` channel -> deleted in 92.

### Folded Todos (from CONTEXT, with a research correction)

- `2026-11-25-epic-status-check-only-treats-the-literal-major-as-offline` (medium): still pending; in scope.
- `2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing` (minor): **already landed** by quick `261128-twz` (todo is in `.planning/todos/completed/`, delta `epic-status-unlisted-service-is-unknown` is in `golden/epic_status/deltas.json`). Nothing to implement in 91; do not plan it twice. [VERIFIED: ls .planning/todos/completed; src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json]
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| STO-01 | Epic (legendary): sign-in, library, install/update/repair/move/uninstall, launch and the EOS overlay work as before (`.planning/REQUIREMENTS-v0.11.md:41`) | Whole document. Parsers and fixtures: "Parsers to port" and Validation Architecture. Sign-in/out: Pattern 3. Library/install/update/repair/move/import/uninstall: Pattern 2 and the TS inventory. Launch: Pattern 4. EOS: Pattern 5. Deletion: "Deletion inventory". |
</phase_requirements>

## Project Constraints (from CLAUDE.md)

- **Rust shutdown contract** (CLAUDE.md Conventions, full text in `Skill("gamelib-conventions")`): spawn through `gamelib-proc` (`SpawnClass::Helper`; `Game` only for what must outlive GameLib); hold a `gamelib_core::shutdown::global()` Registrant for in-flight work; exit work fits the one 5 s `ExitBudget::DEFAULT`; bound boot work; never `PR_SET_PDEATHSIG`, never a hand-rolled kill. Discipline at call sites, nothing checks it.
- **Fake-HOME isolation:** spawns from `src/` or `meta/` use `createFakeHomeProfile()`; the D-01/D-02 captures are the one named real-profile arm. `fakeHomeIsolation.test.ts` covers in-repo spawn sites only; scratchpad commands are discipline.
- **Todos:** any file in `.planning/todos/pending/` carries `severity:`, `platform:`, `ready:` bare, lowercase, exact, in that order (`pnpm planning-gates`).
- **UAT item shape:** `### N.` heading at column 0, `expected:` inline, `result:` opens with a bare or bracketed status word (nothing in CI).
- **`<verify>` blocks:** `npx prettier --check` over the exact paths written, scoped, after `--file-info` (fixtures dirs, `.planning/`, `public/locales/` are prettier-ignored: say so and omit the check).
- **Tech stack:** React + TypeScript on a Rust/Tauri shell; GameLib is independent, upstream mergeability is not a concern. Do not raise deviation from upstream Heroic.
- **GSD workflow:** repo edits go through a GSD command. Do not edit STATE.md in this worktree. Use `/gsd-` hyphen form in any text printed.
- **Memory-recorded rules that bind this phase:** offline UAT steps keep the network off only for the action; never ask the operator to type "quit"; `gsd-tools ... commit "msg" path` sweeps all dirty `.planning` (use `--files`); a fresh worktree needs `build:sidecar-sea` + vite build before `tauri:dev:run`, dev launch is `pnpm tauri:dev`.

## Summary

Phase 91 replaces `src/backend/storeManagers/legendary/` (7,226 lines: 4,134 source and 3,092 test) and its sidecar wiring with a Rust crate over the unchanged bundled binary. The work splits into five kinds, and only the first two are new ground. (1) **Parsers over real transcripts**: legendary's own output is parsed in only a few places (install/update progress, `info --json`, EOS `info`/`install` size lines, the `status --json` classifier, the `import` and `auth` stderr checks, launch login-failure markers, the runner traceback rule that 88.2 already ported). Most of the "library" is parsed from legendary's on-disk JSON (`metadata/*.json`, `installed.json`, `assets.json`, `user.json`), not stdout. (2) **Stateful flows** over the 88.2 runner (`call_runner`), which a new `gamelib-legendary` crate calls in process: library refresh, install, update, repair, move, import, uninstall, EGL sync, cleanup, save-path discovery, EOS overlay. (3) **Sign-in/out** with the order-sensitive cookie/storage wipe. (4) **Launch**: legendary's `launch()` becomes a Rust `ManagerHooks` implementation composed from builders that already exist in `gamelib-launch`. (5) **Cut-over and deletion** across about 60 TS consumer files.

Almost everything the research flag worried about is already built. Windows quoting against a real executable is pinned by `gamelib-launch/tests/windows_quoting.rs`, the Windows tree kill is `gamelib_proc::kill_tree::kill_game_tree`, abort/redaction/errorHandler/streaming are `gamelib-launch::runner::call_runner`, and the funnel, flights, log hand-off and re-adoption are in `gamelib-launch::funnel`. What is genuinely missing in Rust and must be written in 91: the legendary library/installed/update-detection readers, the command argv builder, the progress parser, the sign-in/out orchestration, EOS overlay, extra-info HTTP, move-install (`rsync`/`robocopy`), `getWineFlags`/umu id for legendary, and a **Rust `GameConfig.getSettings()`** (per-game settings are still TS-assembled facts, `82-STATE-OWNERSHIP.md` row `games-config`).

Three things CONTEXT does not settle will decide the plan shape and need an answer before or at plan time: (A) generic runner-keyed channels (about 19 channels such as `install`, `getGameInfo`, `launch`, `refreshLibrary`) cannot flip to native per runner under the one-owner rule (83 D-04), so D-12's "every other legendary channel becomes native" can only literally hold for the 17 Epic-only channels; (B) about 15 TS files read `getGameInfo()`/`isNative()` synchronously through `managers.library[runner]`, so deleting the TS `LegendaryLibraryManager` needs a read-only mirror fed by Rust (the 89 D-01 shape) or an async ripple, which `82-STATE-OWNERSHIP.md` says in-memory state does not get; (C) D-16 requires Rust to answer `getSettings`, which requires porting the per-game settings merge that the ownership table says stays TS until 98. Each has a recommended resolution below.

**Primary recommendation:** Build `gamelib-legendary` (+ `-cli`) parsers-first against committed, redacted, chunk-faithful transcripts; call the existing `gamelib-launch` runner/builders in process; keep generic runner-keyed channels on the sidecar behind one thin scheduled TS legendary stub that calls typed `rustInvoke` shims and reads a Rust-fed read-only mirror (89 D-01 precedent); make the 17 Epic-only channels native; plan a **91 / 91.1 split** (D-09) because the work is roughly 30 plans.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Epic sign-in code exchange (`legendary auth --code`) | Rust crate (`gamelib-legendary`) | Bundled binary | Runner command over `call_runner` (Helper). The OAuth capture window and `login` channel args stay renderer + shell. |
| Sign-out wipe sequence (auth --delete, storage, cookies, credential cleanup) | Rust crate (orchestration) | Rust shell (`login_window/*` Tauri ops via a trait) | Orchestration and verdict logic are domain code; webview/cookie ops need `AppHandle`, so they stay in the shell behind a Tauri-free trait. |
| Library, installed set, update detection | Rust crate | StoreHost (`legendary_library` etc.) + legendary's on-disk JSON (ext) | Rust reads `metadata/*.json`, `installed.json`, `assets.json`; writes only its own stores through StoreHost. |
| Install / update / repair / uninstall / move / import | Rust crate | Bundled binary; `rsync`/`robocopy` for move | Runner commands plus progress parser; destructive move cleanup goes through `gamelib-safety`. |
| Launch (`legendary launch`) | Rust crate (ManagerHooks impl) | `gamelib-launch` builders, funnel, runner | Composes existing prepare/env/wrapper builders; spawn as `SpawnClass::Game`. |
| EOS overlay lifecycle and per-game toggle | Rust crate | Bundled binary (`eos-overlay`) | Eight Epic-only channels become native handlers. |
| Extra store info (slug, requirements) and overrides/SDL | Rust crate | `gamelib-engine::fetch::Fetch` (reqwest) | Public HTTP GET/POST, replayable. |
| Renderer library/installed display | Renderer | StoreHost native store reads | Renderer already reads the persisted stores natively (85-16/17). |
| Generic runner-keyed channels (`install`, `getGameInfo`, `launch`, ...) | Sidecar TS (thin router) until 92/98 | Rust via typed shims | One-owner rule: a channel shared with gog/nile/sideload/steam cannot flip per runner. |
| Download queue reaching install/update | Sidecar TS (deleted in 93) | Rust shims | D-12. |
| Sign-in outcome fence and `expired` flag consumers (`signInProbe`) | Sidecar TS (ports in 92) | Rust writes through StoreHost | Shared across five stores; humble precedent moved its mirror to 92. |

## Standard Stack

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| `gamelib-launch` (in repo) | 0.1.0 | `call_runner`, funnel, `prepare_launch`, `prepare_wine_begin/finish`, wrappers/env builders, `ManagerHooks`, Epic status | Already the one owner of runner spawns, abort, redaction and the funnel [VERIFIED: src-tauri/crates/gamelib-launch/src/lib.rs, `OPS` list] |
| `gamelib-proc` (in repo) | 0.x | `spawn_helper_tokio`, `spawn_game_tracked`, `kill_game_tree`, reaper, Windows Job | The only spawn path under the Rust shutdown contract [VERIFIED: gamelib-proc/src/spawn.rs, kill_tree.rs] |
| `gamelib-store` (in repo) | 0.x | StoreHost: `legendary_*` stores, `config.json`, `GamesConfig/*` | Sole disk writer since 85; byte-compatible JSON [VERIFIED: 82-STATE-OWNERSHIP.md rows] |
| `gamelib-engine` (in repo) | 0.x | `fetch::Fetch` (GET/POST/download, Replay), `config::{global_settings, read_stored_game_config}` | The network seam used by `epic.rs`; replay pins requests [VERIFIED: gamelib-engine/src/fetch.rs] |
| `gamelib-info` (in repo) | 0.x | `sysinfo::versions::resolve_runner_bin` (`altLegendaryBin`, onedir nesting), umu id (wiki) | Reuse, do not rewrite `getLegendaryBin`/`archSpecificBinary` [VERIFIED: gamelib-info/src/sysinfo/versions.rs] |
| `gamelib-log`, `gamelib-core`, `gamelib-i18n`, `gamelib-safety` (in repo) | - | log writer, `FrontendEmitter`/`Shutdown`, notices/dialog text, destructive-path guards | Existing contracts |
| `serde`/`serde_json` (locked) | already in Cargo.lock | serde structs with `deny_unknown_fields` for channel args; ordered JSON via StoreHost | Repo convention |
| `regex` 1.13.1, `shlex` 2.0.1 (locked) | Cargo.lock | progress/marker scanning (only if a hand-written scanner is worse); **do not use the `shlex` crate for argv**, use `gamelib_launch::builders::wrappers::{split, join}` | Pitfall 12 in `gamelib-launch/Cargo.toml`: the crate disagrees with npm shlex 2.1.2 [VERIFIED: Cargo.lock:4449-4450, 5068-5069; gamelib-launch/Cargo.toml dev-dependencies comment] |

### Supporting
| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| `tokio`, `tokio-util` (locked) | existing features | tasks, cancel tokens | Crate async |
| `sha2` (locked) | 0.10 | fixture leak test hashes, launch-file stems | Redaction test (hash of account id) |
| `tempfile`, `gamelib-testutil` (dev) | existing | `FakeHome`, scratch dirs | Rust tests |
| Stub legendary binary (new, `harness` feature) | n/a | Replays a recorded transcript chunk by chunk with exit code/signal | Three-OS CI proof of spawn/stream/abort without the real binary (copy the `gamelib-launch-stub-game` approach, `Cargo.toml` `[[bin]] required-features = ["harness"]`) |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| mtime/size poll for the `installed.json` watcher | `notify` 9.0.0 (`cargo search`; package-legitimacy OK, 5.0M weekly downloads) | `notify` adds a new lock entry and an MSRV question against `rust-version = "1.77.2"` that was not measured here; a bounded poll (as `gamelib-steampoll` does for its own loops) needs no new crate. Recommend the poll; `notify` is the fallback if the poll's latency is judged too slow. [ASSUMED: MSRV of notify 9.0.0] |
| Parse `metadata/*.json` directly | `legendary list --json` stdout | The TS never parses `list` stdout (it reads the files `list` writes). Direct parse preserves the goldens' inputs. Recommend direct parse (CONTEXT discretion). |

**Installation:** no new third-party crates are required. New workspace crates `gamelib-legendary` and `gamelib-legendary-cli` change `Cargo.lock`: add both to `EXPECTED_LOCKFILE_CRATE_NAMES` in `src/backend/__tests__/cargoFeatures.test.ts` in the same commit (README section 3, item 9), and add `-p gamelib-legendary -p gamelib-legendary-cli` to the `cargo test` line in `.github/workflows/rust-test.yml` (workspace crates are not default members).

**Version verification:** bundled `legendary` is 0.21.0, codename "Lowlife" [VERIFIED: `public/bin/.release_tags` `{"legendary":"0.21.0",...}` and `legendary --version` run in this session: `legendary version "0.21.0", codename "Lowlife"`]. Rust toolchain on this machine is cargo/rustc 1.99.1; workspace crates declare `rust-version = "1.77.2"` [VERIFIED: `cargo --version`; src-tauri/Cargo.toml:6].

## Package Legitimacy Audit

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| regex | crates.io | in lockfile | 27.8M/wk | github.com/rust-lang/regex | OK | Approved (already locked) |
| shlex | crates.io | in lockfile | 31.1M/wk | github.com/comex/rust-shlex | OK | Approved, but not for argv (Pitfall 12) |
| serde_json | crates.io | in lockfile | 36.8M/wk | github.com/serde-rs/json | OK | Approved (already locked) |
| notify | crates.io | since 2014 | 5.0M/wk | github.com/notify-rs/notify | OK | **Not recommended** (poll instead); if chosen, MSRV must be measured first |

`gsd-tools query package-legitimacy check --ecosystem crates regex shlex serde_json notify` returned `OK` for all four [VERIFIED: gsd-tools run in this session].
**Packages removed due to [SLOP] verdict:** none.
**Packages flagged as suspicious [SUS]:** none. No `checkpoint:human-verify` install task is needed because the phase adds no external package.

## Architecture Patterns

### System Architecture Diagram

```
Renderer (React)                                   Operator's Mac / CI
  |  Epic-only channels (login, logoutLegendary, getUserInfo, isLoggedIn,
  |  getEpicGamesStatus, egsSync, getGameOverride, getGameSdl, readConfig,
  |  8 EOS channels)                       generic runner-keyed channels
  v                                        (install, updateGame, repair, uninstall, moveInstall,
Tauri shell: native_router.rs                importGame, getGameInfo, getInstallInfo, refreshLibrary,
  | native, no fallback (83 D-04)            launch, kill, syncSaves, ...)  -> still SIDECAR-owned
  v                                                     |
legendary_dispatch.rs (new) -----------------+          v
  | validates *Args::from_args              Sidecar TS: thin legendary stub (scheduled, deleted 92/98)
  v                                           | typed rustInvoke shims  + read-only library mirror fed by Rust
gamelib-legendary (new crate, Tauri-free)  <---+
  |-- parsers  (progress, info json, eos, status, markers)   <- fixtures: real redacted transcripts
  |-- disk readers (metadata, installed, assets, user, third-party, overlay_*.json)
  |-- commands (argv builder, 17 subcommands)
  |-- flows (refresh, install, update, repair, move, import, uninstall, egl-sync, cleanup, save path)
  |-- sign-in/out (auth --code / --delete, wipe sequence over trait LoginWindowOps)
  |-- eos overlay (status, install, update info, remove, enable/disable/is_enabled)
  |-- extra info (Fetch GET/POST) ; launch hooks (impl ManagerHooks for Legendary)
  |        |                         |
  |        v                         v
  |   gamelib-launch::runner::call_runner  (SpawnClass::Helper; abort ids; redaction; log targets)
  |   gamelib-launch::{prepare, builders, funnel}  (SpawnClass::Game for `legendary launch`)
  |        v
  |   gamelib-proc (spawn, kill_game_tree, reaper, Windows Job)  --> legendary binary (PyInstaller)
  |                                                                      |
  +--> StoreHost writes: legendary_library, legendary_install_info,       v
       legendary_games_override, legendary_gameinfo, legendaryConfigStore  <legendaryConfig>/legendary/{user,installed,assets}.json, metadata/
  +--> FrontendEmitter: gameStatusUpdate, progressUpdate, refreshLibrary, pushGameToLibrary
  +--> Shutdown Registrant per in-flight install/update/watcher task
shell: LoginWindowOps impl over login_window/* (clear_storage, clear_cookies, cookies_for_domain, open, close)
```

### Recommended Project Structure
```
src-tauri/crates/gamelib-legendary/
  src/lib.rs            # dispatch(op,args), OPS, CLI_ONLY_OPS (README section 2 contract)
  src/ctx.rs            # LegendaryCtx (paths, StoreHost, emitter, LaunchCtx handle, LoginWindowOps, Fetch)
  src/command.rs        # LegendaryCommand -> argv (port of commandToArgsArray)
  src/parse/            # progress.rs, info.rs, status.rs, eos.rs, markers.rs, import_err.rs
  src/disk/             # metadata.rs (loadFile), installed.rs, assets.rs, third_party.rs, user.rs
  src/library.rs        # refresh, refresh_installed, list_updateable, change_install_path, launch options
  src/game/             # install.rs update.rs repair.rs uninstall.rs move_install.rs import.rs sync_saves.rs
  src/auth.rs           # login, logout, wipe sequence (trait LoginWindowOps), get_user_info
  src/eos.rs            # the eight EOS operations
  src/extra.rs          # slug, store-content API, GraphQL, overrides, SDL
  src/hooks.rs          # impl ManagerHooks (launch, launch_facts, sync_saves, force_uninstall, game_title)
  src/watcher.rs        # installed.json poll (Registrant)
  src/bin/legendary_stub.rs   # harness feature: transcript-replaying stub
  tests/fixtures/transcripts/ # redacted real captures + synthetic, each with meta.json
  tests/fixtures/golden/      # recorded from TS: argv, library, flows, user, eos, launch, extra
src-tauri/crates/gamelib-legendary-cli/   # ndjson `<op> <json>` headless path (README section 4)
src-tauri/src/legendary_dispatch.rs       # rpc_<op> handlers, LoginWindowOps impl, hook routing
```

### Pattern 1: Parsers first, over chunk-faithful transcripts
**What:** Every legendary stdout/stderr string the TS reacts to becomes a pure function in `parse/`, tested by replaying committed transcripts **at their recorded chunk boundaries**.
**When to use:** the first plans after the captures.
**Why chunk-faithful:** `onInstallOrUpdateOutput` applies its regexes to each pipe chunk and keeps partial values across chunks in `tmpProgress`, resetting only after all five fields (`eta`, `bytes`, `downSpeed`, `diskSpeed`, `percent`) are non-empty. A line-oriented state machine would change which chunks emit. The parity rule (D-15) says copy that behaviour.
**Verbatim regexes in the TS today** [VERIFIED: src/backend/storeManagers/legendary/games.ts:399-440, read this session]:
```ts
data.match(/Download size: ([\d.]+) MiB/)
data.match(/ETA: (\d\d:\d\d:\d\d)/m)
data.match(/Downloaded: (\S+.) MiB/m)
data.match(/Download\t- (\S+.) MiB/m)
data.match(/Disk\t- (\S+.) MiB/m)
```
Upstream source that prints the matching lines (derrod/legendary, the fork Heroic bundles may differ) [CITED: raw.githubusercontent.com/derrod/legendary/master/legendary/downloader/mp/manager.py]:
```python
self.log.info(f'= Progress: {perc:.02f}% ({processed_chunks}/{num_chunk_tasks}), '
              f'Running for {rt_hours:02d}:{rt_minutes:02d}:{rt_seconds:02d}, '
              f'ETA: {hours:02d}:{minutes:02d}:{seconds:02d}')
self.log.info(f' - Downloaded: {total_dl / 1024 / 1024:.02f} MiB, '
              f'Written: {total_write / 1024 / 1024:.02f} MiB')
self.log.info(f' + Download\t- {dl_speed / 1024 / 1024:.02f} MiB/s (raw) '
              f'/ {dl_unc_speed / 1024 / 1024:.02f} MiB/s (decompressed)')
self.log.info(f' + Disk\t- {w_speed / 1024 / 1024:.02f} MiB/s (write) / '
              f'{r_speed / 1024 / 1024:.02f} MiB/s (read)')
```
Parsers to port (the complete list of places the TS interprets legendary output):

| Parser | Input | TS source | Notes |
|---|---|---|---|
| install/update progress | stdout/stderr chunks | `games.ts:399-478` | chunk-stateful, see above; also `Download size:` stores `currentDownloadSize` |
| EOS size probe | chunks of `eos-overlay install` (no `-y`) | `eos_overlay.ts` `install()` | on first `Download size:` match, set size and **abort the run from inside the observer** (`aborts.call`) |
| EOS enabled | chunks of `eos-overlay info` | `eos_overlay.ts` `isEnabled()` | a chunk containing `Overlay enabled` -> `enabled = chunk.includes('Yes')`, then abort |
| install info | `info <app> --json` stdout | `library.ts` `getInstallInfo` | `JSON.parse(stdout)`, needs `info.manifest` else retry up to 3 |
| session probe | `status --json` full capture | `signInProbe/classify.ts` `classifyLegendaryStatus` | markers below; `"account"` regex for healthy |
| markers | captured output | `classify.ts:49-50`, `launchFailure.ts:20-24` | below |
| auth | `res.stderr.includes('ERROR: Logging in ')` | `user.ts:161` | trailing space is part of the match |
| import | stderr `/^.*ERROR:.*$/gm` joined | `games.ts` `importGame` | joined with no separator |
| egl-sync | stderr contains `ERROR`/`error` | `library.ts` `toggleGamesSync` | |
| memory retry | stderr contains `MemoryError:` | `games.ts:648` | retry once with `--max-shared-memory 5000` |
| traceback rule | `legendary.*\.py` | already Rust in `gamelib-launch/runner/error_handler.rs` | do not re-port |
| status components | Statuspage JSON | already Rust in `prepare/epic.rs` | only the `major_outage` rule changes (below) |

Markers, verbatim [VERIFIED: src/backend/signInProbe/classify.ts:49-50; src/backend/storeManagers/legendary/launchFailure.ts:20-24]:
```ts
export const EPIC_AUTH_FAILURE_MARKER = 'Stored credentials are no longer valid'
export const EPIC_NETWORK_FAILURE_MARKER = 'HTTP request for login failed'
export const LEGENDARY_LAUNCH_OUTPUT_CAP = 16_000
export const LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER =
  'Login failed, cannot continue'
```
**Source-of-truth risk:** upstream derrod `cli.py` logs `Stored credentials were found but were no longer valid. Continuing with login...` [CITED: raw.githubusercontent.com/derrod/legendary/master/legendary/cli.py], which does not contain the TS marker. The TS marker therefore comes from the Heroic-maintained 0.21.0 fork, not from upstream master. Until a real "expired token" capture (D-04's corrupted-token copy) shows the fork's text, treat the marker strings as `[ASSUMED]` to match 0.21.0.

### Pattern 2: Disk readers + StoreHost writers, no Node mirror
**What:** Rust ports `loadFile`, `refreshInstalled`, `loadGamesInAccount`, `listUpdateableGames`, `changeGameInstallPath`, `installState` as pure readers over the legendary config dir, producing the exact `LegendaryGameInfo` JSON the goldens record. Persisted results go through StoreHost: `legendary_library` (key `library`), `legendary_install_info` (key = appName), `legendary_games_override` (key `gamesOverride`, 7-day TTL = `60 * 24 * 7` minutes), `legendary_gameinfo` (key = namespace). These stores' disk writer has been Rust since 85 [VERIFIED: 82-STATE-OWNERSHIP.md rows `legendary_library`, `legendary_install_info`, `legendary_games_override`, `legendary_gameinfo`; src/backend/storeManagers/legendary/stores.ts].
**Config dir derivation** (verbatim) [VERIFIED: src/backend/storeManagers/legendary/constants.ts:13-26]:
```ts
const legendaryConfigPath = isSnap
  ? join(env.XDG_CONFIG_HOME!, 'legendary')
  : join(paths.appFolder, 'legendaryConfig', 'legendary')
...
    epicRedistPath: join(paths.toolsPath, 'redist', 'legendary')
```
Files: `user.json`, `installed.json`, `third-party-installed.json`, `metadata/`, plus `assets.json`, and overlay `overlay_version.json`, `overlay_install.json` [VERIFIED: constants.ts; eos_overlay.ts:32,37]. `LEGENDARY_CONFIG_PATH` is set to `legendaryConfigPath` for every runner command when not on Snap (`library.ts` `runRunnerCommand`); I observed that `LEGENDARY_CONFIG_PATH=<dir>` makes the binary report `config_directory` as that dir [VERIFIED: ran `legendary status --offline --json` in this session].
**Quirks to copy and file as todos (D-15):** (a) `installed.json` parse failure logs `Corrupted installed.json file, cannot load installed games` and continues with an empty map; (b) `refreshInstalled` appends third-party entries (EA/Ubisoft installs) after the file's, last wins in the `Map`; (c) `removeInstalledGame` in `thirdParty.ts` does `findIndex` then `splice(index, 1)`: when the app is absent `index` is -1 and **`splice(-1, 1)` removes the last entry**, a data bug to copy-and-file, not fix; (d) the TS watcher is never started when `installed.json` does not exist at boot (`start()` returns `false`), so a first install after a fresh sign-in is only noticed after restart or an explicit `refreshInstalled()` [VERIFIED: sidecar/installedJsonWatcher.ts `if (!exists(target)) return false`]; (e) `save_sync.ts` writes `installed.json` itself (`installedJsonData[appName].save_path = null`), contradicting the ownership table's "never by GameLib" for the `legendary-installed-json` row (see Pitfall 7).

### Pattern 3: Sign-in/out as an orchestration over a Tauri-free trait
**What:** Port `LegendaryUser.login/logout/getUserInfo/isLoggedIn` into `gamelib-legendary::auth`. The webview/cookie ops live in the shell as `rpc_humble_login_*` functions that take `(args, &AppHandle)`; define `trait LoginWindowOps { open, cookies_for_domain, clear_cookies, clear_storage, close }` in the crate (or in `gamelib-core` if Phase 94 wants it, see collisions) and implement it in `src-tauri/src/legendary_dispatch.rs` by calling those functions. Tests use a fake that records the call sequence.
**Sequence to preserve** [VERIFIED: src/backend/storeManagers/legendary/user.ts, read in full this session]:
1. `legendary auth --delete` (abort id `legendary-logout`, log prefix `Logging out`); an `error`/`abort` result is logged `Failed to logout:` and does **not** stop the wipe.
2. `clearEpicStorage`: `seam.clearStorage(EPIC_LOGIN_ORIGIN, standardBrowserUserAgent)`, logs only counts (`localStorage`, `sessionStorage`, `indexedDB`, `caches`, `serviceWorkers`). First, because it loads the real Epic login page which re-seeds cookies.
3. `clearEpicCookies` (the only **fatal** step, `FATAL_WIPE_STEP`): macOS passes the no-window label; elsewhere opens a hidden window at `COOKIE_HANDLE_ORIGIN` and closes it in `finally`. For each host in the list: census `before`, `clearCookies`, census `after`; log; then throw if any host with a `SUPPORTED_NONEMPTY` census deleted 0, or total 0 without every host proven empty; then a verification sweep that throws on any `unconfirmed` host or on `residualTotal > 0`.
4. Unconditionally: `configStore.delete('userInfo')`, `clearCache('legendary')`, `startLegendaryCleanup` (`legendary cleanup`, abort id `legandary-cleanup`, spelling kept), `legendaryConfigStore.delete('expired')`, `noteSignedOut('legendary')`.
5. Rethrow the fatal wipe failure unless the `auth --delete` result was an abort.

Verbatim constants [VERIFIED: user.ts:43, :61, :76, :100-106, :111]:
```ts
const EPIC_LOGIN_ORIGIN = 'https://www.epicgames.com/id/login?responseType=code'
const EPIC_COOKIE_CLEAR_NO_WINDOW_LABEL = 'epic-cookie-clear-no-window'
const COOKIE_HANDLE_ORIGIN = 'https://gamelib.invalid/'
const EPIC_COOKIE_HOSTS = [
  'epicgames.com',
  'fortnite.com',
  'unrealengine.com',
  'twinmotion.com',
  'metahuman.com'
] as const
const FATAL_WIPE_STEP = 'clearEpicCookies'
```
`EPIC_COOKIE_HOSTS` is a **paired list** with `EPIC_COOKIE_DOMAINS` in `src-tauri/src/main.rs`'s macOS fallback (the TS comment says to keep them in lockstep, entry for entry). In 91 the TS side goes away, so make the Rust crate list the single source or import the shell's constant; do not create a third copy.
**Reverse dependency to settle:** `login`/`logout` call `deps.signIn.outcomes.noteSignInSucceeded/noteSignedOut('legendary')` and read/write the TS-owned sign-in fence. Those live in `signInProbe/outcomes.ts` (shared by five stores, ported in 92). A native Rust `login` therefore needs either (i) one narrow Rust->sidecar hook (new `ManagerHooks`-style op, deleted with 92), or (ii) the renderer-facing `login`/`logoutLegendary` channels staying thin TS handlers that call a Rust `legendary_auth_*` shim and then call `noteSignInSucceeded` themselves. Option (ii) keeps "TS calls Rust, Rust never calls TS" (ARCHITECTURE anti-pattern 2) but contradicts D-12's "native Rust handler" for those two channels. See Open Question 4.

### Pattern 4: Launch as `impl ManagerHooks` composed from existing builders
**What:** The funnel (`gamelib-launch::funnel::run::run_launch`) calls `hooks.launch_facts(runner, app)` once, then `hooks.launch(...)`, `sync_saves`, `set_presence`, etc. Today `shell_hooks()` returns a `SidecarManagerHooks` that asks the sidecar for every op over `LAUNCH_MANAGER_CALL` [VERIFIED: src-tauri/src/launch_dispatch.rs:183-320, 469-471]. In 91 add a `LegendaryHooks` implementing the trait in Rust and make `shell_hooks()` return a router that sends `RunnerName::Legendary` to it and every other runner to `SidecarManagerHooks` (the trait defaults answer `unavailable`, so an unrouted op must fall through to the sidecar, not default). Put the router in a **new file**, because `launch_dispatch.rs` is 3,942 lines and Phase 90.2 edits it too.
**The TS `LegendaryGame.launch()` body to port** (games.ts:963-1180), in order: `launchSettingsFor` -> `prepareLaunch` (Rust `prepare::launch::prepare_launch`) -> language -> env = process env + `setupWrapperEnvVars` + `setupEnvVars` + known-fix env -> `USE_FAKE_EPIC_EXE` branch (Windows sets `LEGENDARY_WRAPPER_EXE`; elsewhere copies `fakeEpicExePath` into the prefix at `C:\windows\command\EpicGamesLauncher.exe` via `getWinePath`) -> `setupWrappers` -> `--wrapper` -> if not native: `prepareWineLaunch` (begin/finish), umu `GAMEID`, `getWineFlags` -> launch option / DLC app / alt exe -> known-fix `launchArgs` and `exeOverride` -> argv via `legendaryLaunchArgumentFields` (extraArguments `shlex.split` into argv; `gameArguments` after `--`) -> `--skip-version-check`, `--language`, `--override-exe`, `--offline`, `--origin`, `--ubisoft` -> `playing` status -> run with `spawnClass: 'game'` and a 16,000-char bounded output capture -> classify login failure -> localized dialog.
**What is missing in Rust today** [VERIFIED by grep of `src-tauri/crates` for `waitforexitandrun`, `fn .*wine_flags`, `fn is_umu_supported`]: `getWineFlags` (wine/toolkit/proton/crossover branches, `umu-run` path search, `--no-wine`, the quoted-bin `--wrapper` for proton) and `isUmuSupported` exist only in TS (`utils/compatibility_layers.ts:67-149`), the legendary launch-failure dialog text, the fake-EPIC-exe copy, and the EA/Ubisoft redist steps of `setup.ts`. `umu` id lookup exists in `gamelib-info` (wiki). Write `get_wine_flags` once in `gamelib-launch` (not in the legendary crate) so 92 reuses it; the schedule rows already say "legendary's launch leaves in 91, gog's and nile's in 92" for `setupWrapperEnvVars`, `setupEnvVars`, `setupWrappers`, `getKnownFixesEnvVariables`, `prepareLaunch`, `prepareWineLaunchBegin/Finish` [VERIFIED: engineWineShimSchedule.test.ts:1071-1156].
**Per-game settings (the hidden dependency):** `launch_facts` today is answered by TS: `getGameInfo()`, `getSettings()` (a merge of the global config defaults with `GamesConfig/<app>.json`, `game_config.ts:137-260`), `isNative`, per-game `verboseLogs` [VERIFIED: launchrust/funnelHooks.ts:78-100]. `82-STATE-OWNERSHIP.md` says per-game settings stay TS-assembled "until 98" and the TS mirror of `games-config` is deleted in 98 [VERIFIED: row `games-config`, amendment 2026-11-25]. Rust has only `config::read_stored_game_config` and `config::global_settings` (raw documents, no factory defaults and no merge). D-16 ("`getSettings` ... become Rust implementations") therefore needs a Rust `game_settings(ctx, app)` that reproduces `GameConfig.getSettings()` byte-for-byte against a TS golden, **including the global factory defaults** (`getFactoryDefaults`), or a narrowly scheduled `game_settings` hook back to TS. Recommend building the Rust merge in `gamelib-engine::config` (92 needs it too) as an early, golden-pinned plan. See Open Question 3.

### Pattern 5: EOS overlay
Eight operations ported byte-equivalently from `eos_overlay.ts`; channels `getEosOverlayStatus`, `getLatestEosOverlayVersion`, `updateEosOverlayInfo`, `installEosOverlay`, `removeEosOverlay`, `enableEosOverlay`, `disableEosOverlay`, `isEosOverlayEnabled` become native (all invoke-kind, Epic-only) [VERIFIED: src/common/types/ipc/eosOverlay.ts, ipcSchemaSnapshot.json owner sidecar]. Constants [VERIFIED: eos_overlay.ts:41,40]: `eosOverlayAppName = '98bc04bc842e4906993fd6d6644ffb8d'`, default install path `join(toolsPath, 'eos_overlay')`. Behaviours that need Rust equivalents: `install` runs `eos-overlay install --path <p>` once to read `Download size:` then aborts it from the observer, sets the game's `currentDownloadSize`, runs it again with `-y` and feeds the same progress parser; `remove` refuses unless `confirmed === true` (literal); `enable`/`disable`/`isEnabled` pass `--prefix` only on Linux and only for a valid Wine prefix (`user.reg` exists; `proton` adds `pfx`), `false` means decline. D-07 stands: macOS and Windows run prefix-less.
**Linux pre-launch** (`setup.ts`): `if (isLinux)` and overlay not enabled and installed -> `EOS Overlay: Enabling` + `enable`; installed? no -> `EOS Overlay: Not Installed`. This is the "overlay on" launch path D-06 wants goldens for.
**"The overlay launch env":** the TS sets **no** overlay-specific environment variable; the overlay is a registry/prefix side effect applied by legendary (`eos-overlay enable`). The goldens for "launch argv and env with the overlay on" are therefore the Linux Wine launch plus the `isEnabled`/`enable` runner-command sequence, not a new env var. Confirm this reading with the operator when writing 91-HUMAN-UAT/goldens (Open Question 7). [VERIFIED: grep of `isOverlayEnabled`/`overlay` in gamelib-launch and launchAdapters.ts found only the log slot `EOS Overlay: Enabled|Not enabled`]

### Pattern 6: Native vs sidecar channels (the one-owner rule)
Ownership is exclusive per channel name and never falls back [VERIFIED: src-tauri/src/native_router.rs header; 83-CONTEXT D-04]. **Epic-only channels (17), native in 91:** `login`, `logoutLegendary`, `getUserInfo`, `isLoggedIn`, `getEpicGamesStatus`, `egsSync`, `getGameOverride`, `getGameSdl`, `readConfig` (its `library` arm is Epic's; check the `user` arm's other readers first), and the eight EOS channels. **Runner-keyed channels shared with other stores (about 19), stay sidecar-owned:** `install`, `updateGame`, `repair`, `uninstall`, `moveInstall`, `importGame`, `changeInstallPath`, `getGameInfo`, `getExtraInfo`, `getInstallInfo`, `getLaunchOptions`, `isGameAvailable`, `isNative`, `refreshLibrary`, `launch`, `kill`, `syncSaves`, `getDefaultSavePath`, `changeGameVersionPinnedStatus`. Precedent: phase 88 left `launch` sidecar-owned and made it a `rustInvoke` into the Rust funnel; 90 D-04 plans the same "thin TS router" for Steam. [VERIFIED: ipcSchemaSnapshot.json owners; 90-CONTEXT D-04/D-06]

### Anti-Patterns to Avoid
- **A line-oriented progress parser.** Changes which pipe chunk emits (Pattern 1).
- **Capturing transcripts with a shell redirect.** It loses chunk boundaries; record through the runner's observer or a Node `data`-event harness.
- **Re-spawning through `Command::spawn`.** All runner spawns go through `call_runner`/`gamelib-proc`.
- **Using the `shlex` crate.** Use `builders::wrappers::{split, join}` (npm-faithful port).
- **Running real `eos-overlay enable/disable/remove` in CI.** On Windows it edits the real registry; on Linux it edits a real prefix. CI uses the stub binary.
- **Passing `owner` per-runner flips for generic channels.** Violates 83 D-04.
- **Mixing a fix into a golden diff** (D-15), including the robocopy exit-code inversion and the `splice(-1)` bug (below).

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Spawning, abort, redaction, log fan-out, errorHandler, single-flight join | A new runner | `gamelib_launch::runner::call_runner` with `RunnerCallArgs { observe, abort_id, spawn_class, log_targets, ... }` | 88.2 pinned 93 goldens for it; `observe: true` is required for any caller that watches the stream (it neither joins nor registers) |
| Windows command-line quoting, `.bat` refusal, PowerShell branch | Quote logic | `call_runner` + `tests/windows_quoting.rs` | Pinned against a real exe on Windows CI |
| Windows tree kill / unix group kill | `taskkill`, `libc::kill` | `gamelib_proc::kill_tree::{kill_game_tree, terminate_group}`, `trackedKill` via the registry | The one implementation; refuses pgid <= 1 |
| Runner binary path (`altLegendaryBin`, arch, onedir) | `getLegendaryBin` port | `gamelib_info::sysinfo::versions::resolve_runner_bin` | Already ported with onedir nesting |
| Shell-word splitting of `extraArguments`, wrapper join | `shlex` crate | `gamelib_launch::builders::wrappers::{split, join}` | npm shlex semantics (unterminated quote, `#`) |
| Persisted store writes | `std::fs::write` | StoreHost ops (`Origin`, ordered `Json`) | Byte-compatible JS number text and key order |
| HTTP (store content API, GraphQL, overrides, SDL, EA/Ubisoft installer download) | A new reqwest client | `gamelib_engine::fetch::Fetch` (`FetchRequest { method, body, headers }`, `download`) with `Replay` in tests | Pins the GameLib User-Agent and request shape; no URL in errors |
| Deleting the old install after a move | `rm -rf` / `fs::remove_dir_all` | `gamelib-safety` (`safety_check_removal`, `safety_remove_tree`) | README 2b: only `Yes` deletes, symlinks unlinked, other stores' installs refuse |
| Epic status check | A second implementation | `gamelib_launch::prepare::epic` | Already replayed against `golden/epic_status` |
| Window/cookie/storage clearing | New webview code | `login_window/*` `rpc_humble_login_*` through the trait | Order and census semantics are incident-driven (debug `epic-cookie-clear-read-divergence`) |
| Native game-log writing | A second writer | `gamelib-log` targets via the runner's `LogHandOff` | One writer of per-game logs |

**Key insight:** this phase is mostly composition. The risk is not missing libraries, it is silently changing observable behaviour (chunk boundaries, destructive cleanup, ordering) while composing them.

## Runtime State Inventory

> Included because 91 moves state owners (not a rename), and "after every file is ported, what still holds the old owner" is the question.

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | `<userData>/legendary_store/config.json` (`legendaryConfigStore`: `expired`), `store_cache/legendary_library.json`, `legendary_install_info.json`, `legendary_games_override.json`, `legendary_gameinfo.json` (Rust StoreHost is already the disk writer since 85); legendary's own `<appFolder>/legendaryConfig/legendary/{user,installed,assets}.json`, `metadata/`, `manifests/`, `overlay_*.json`, `third-party-installed.json` (ext, owned by the binary except GameLib's `third-party-installed.json` writer in `thirdParty.ts`) | Code edit only; file names, locations and JSON shapes must not change (rollback to a released build must still read them, 87 D-07 shape). `third-party-installed.json` becomes Rust-written (new writer = data-integrity golden). |
| Live service config | None. Epic is reached with the user's token inside legendary; GameLib registers nothing with Epic. | None |
| OS-registered state | `eos-overlay enable` writes the Windows registry / a Linux Wine prefix (legendary does it); `HKEY_CLASSES_ROOT\com.epicgames.launcher` is added by `legendarySetup` via `runWineCommand reg add`. No launchd/Task Scheduler entries. | Goldens only for these (never live in CI); Linux/Windows live check is Phase 99 |
| Secrets/env vars | Epic tokens live in `legendaryConfig/legendary/user.json` written by the binary (no Keychain item for Epic); `LEGENDARY_CONFIG_PATH` env set per runner call; the sign-in `expired` flag. Sidecar-visible `LEGENDARY_WRAPPER_EXE`, `USE_FAKE_EPIC_EXE`. | None to rename. The upgrade must not trigger a Keychain prompt (gate 1); nothing in 91 touches the keyring. |
| Build artifacts | `public/bin/<arch>/<os>/legendary` (macOS onedir `.../legendary/legendary` + `_internal`); `.release_tags` pins 0.21.0 | None. A new crate needs `cargoFeatures.test.ts` lockfile names and the CI `-p` list. |

## Common Pitfalls

### Pitfall 1: Chunk boundaries decide what the progress parser emits
**What goes wrong:** the Rust parser emits a progress update at a different moment (or not at all) than the TS because its input was line-buffered or captured by redirect.
**Why it happens:** `tmpProgress` accumulates across chunks and resets only when all five fields are set; Node pipes hand over up to 64 KiB per read, and `RUNNER_READ_CHUNK` is 64 KiB in Rust (`call_runner.rs`).
**How to avoid:** fixtures store chunks (stream, text, optional delay), not a flat file; the golden replays at least three fragmentations of the same transcript (one line per chunk, whole-block chunk, split mid-line).
**Warning signs:** a golden that passes only for one fragmentation.

### Pitfall 2: Redaction that leaks, or that destroys what the parser needs
**What goes wrong:** a committed transcript carries the account display name, account id, `eg1~` token, email, or `/Users/<name>`; or redaction rewrites a line the parser matches.
**Why it happens:** Epic app names and namespaces are also 32-hex strings, so an account id cannot be told apart from an app id by pattern. `legendary launch --dry-run` prints the game launch parameters, which upstream builds with an exchange-code auth parameter [ASSUMED: `-AUTH_PASSWORD=<exchange code>` from legendary's `get_launch_parameters`; confirm on the first real dry-run capture and scrub `-AUTH_PASSWORD`, `-epicusername`, `-epicuserid`].
**How to avoid:** the leak test hashes every 32-hex token in each fixture and compares against a committed SHA-256 of the account id (the id itself is never committed); at capture time (operator machine) it also scans for the literal display name/email/home dir read from the real `user.json` without printing them; in CI it falls back to pattern scans (`eg1~`, JWT shape, emails, `/Users/`, `/home/`, `C:\Users\`). Redaction replaces values with fixed-width stand-ins so parser-relevant text is preserved. `status`/`auth` output carries the display name, so those fixtures are the highest risk.
**Warning signs:** a "known identifier" list kept in the repo in plain text.

### Pitfall 3: A real `legendary list` with no credentials is a Python traceback, not an error line
**Observed in this session** (empty scratch config, fake HOME) [VERIFIED: ran the bundled binary]:
```
[Core] WARNING: Getting locale failed: ValueError('not enough values to unpack (expected 2, got 1)'), falling back to using en-US.
[cli] INFO: Logging in...
Traceback (most recent call last):
  File "cli.py", line 3259, in <module>
  ...
ValueError: No saved credentials
[PYI-49105:ERROR] Failed to execute script 'cli' due to unhandled exception!
```
exit 1. The TS never reaches it because `refresh()` returns early when `user.json` is absent. Keep that guard and its order; the `legendary.*\.py` runner rule would otherwise show the generic Epic error dialog. Also: the `[Core] WARNING: Getting locale failed` line appears under an unset locale (my fake-HOME run); goldens must pin `LANG` so the line is either always or never present. `status --offline --json` for a logged-out profile printed `{"account": "<not logged in>", "games_available": 0, "games_installed": 0, "egl_sync_enabled": false, "config_directory": "<dir>"}` and `eos-overlay info` printed `[cli] INFO: No Legendary-managed installation found.`; `launch Foo --dry-run` printed `[cli] ERROR: Game Foo is not currently installed!` exit 1; `info Foo --json` printed `{"game": null, "install": null, "manifest": null}` exit 0 [VERIFIED: ran the bundled binary].

### Pitfall 4: The sign-out wipe order and fatal-step semantics
Storage first, cookies last; the cookie sweep's closing verification only means something if it is the last thing that touches the jar. The credential cleanup runs even if every wipe step throws; an `auth --delete` abort suppresses the rethrow. A "simplification" (one op) is a deviation to file as a todo, not a port (D-10, D-15).

### Pitfall 5: Move-install is destructive and its TS has inverted logging
`moveOnWindows` runs `robocopy <old> <new> /MOVE /MIR /NJH /NJS /NDL`; `/MIR` also purges destination extras. It logs `Finished Moving` when the exit code is **non-zero** and `Error:` when it is zero (robocopy success codes are 0-7), and returns `done` regardless. `moveOnUnix` rsyncs (`gnu` or `openrsync`, probed with `rsync --version`, `--remove-source-files`) then `rm -rf` the old folder on code 0 [VERIFIED: src/backend/utils.ts:840-885, 887-1030, read this session; `/usr/bin/rsync` here is openrsync protocol 29]. Copy the behaviour for parity and file todos; but **the delete must not be a bare recursive remove**: route it through `gamelib-safety` (README 2b), record the added guard as a deliberate delta in `deltas.json`, and note 92 (gog, nile) will reuse this port (inventory row `moveOnUnix`/`moveOnWindows`, "92 reuses the 91 port").

### Pitfall 6: Abort ids are strings, and `appName` is reused for several operations
`getInstallInfo`, install, update, repair, uninstall, import, sync-saves, move and `forceUninstall` all pass `abortId: appName` (library.ts:307, games.ts:535/640/814/861/902/948/1207). Abort-by-id therefore cancels whichever is running for that game. Other ids [VERIFIED: grep this session]: `legendary-login`, `legendary-logout`, `legendary-refresh`, `legendary-check-updates`, `legandary-cleanup` (sic), `toggle-sync`, `<appName>-savePath`, the EOS app name, `signin-probe-legendary`. Keep every spelling; the kill/abort channels and tests match by string.

### Pitfall 7: `legendary-installed-json` is not read-only for GameLib
The ownership table marks it `ext` and says "written by the bundled legendary binary, never by GameLib" [VERIFIED: 82-STATE-OWNERSHIP.md `legendary-installed-json` row]. `save_sync.ts` `getDefaultLegendarySavePath` rewrites it (`installedJsonData[appName].save_path = null`, `writeFileSync`) and then expects `sync-saves --accept-path` to write the path back, and the 500 ms watcher loses the race to the explicit `refreshInstalled()` [VERIFIED: src/backend/save_sync.ts:56-112]. 92 owns `save_sync.ts`; 91 must provide the Rust op for the Epic arm and a shim, because deleting `LegendaryLibraryManager` removes the methods it calls. Amend the ownership row's note in the same commit.

### Pitfall 8: Mixed-runner call sites on `managers.library[runner]`
About 15 non-store files read `getGameInfo()`/`isNative()` synchronously through the runner map: `save_sync.ts` (7), `runnerMiscFlowRegistration.ts` (3), `engineWineResolvers.ts` (3), `gameCommandFacts.ts` (3), `protocol.ts` (3), `funnelHooks.ts` (3), `downloadqueue.ts` (3), `gameTitle.ts` (2), `winetricksTarget.ts` (2), `macArch/recovery.ts` (2), `launchAdapters.ts` (2), `humbleshortcuts/shortcuts.ts` (2), `gamedetails/dispatch.ts` (2), `settingsFlowRegistration.ts` (1), `appShellFlowRegistration.ts` (1) [VERIFIED: grep count this session]. They all expect a sync `GameInfo`. Deleting the TS class without a sync-capable replacement breaks them (see Open Question 2).

### Pitfall 9: ManagerHooks routing regressions
The trait's default bodies answer `unavailable`; a router that forwards only the overridden ops would silently turn gog/nile/sideload/steam funnel calls into `unavailable`. Forward every op for non-legendary runners. Also `game_title` and `force_uninstall` are used by `error_handler.rs` (88.2) for Epic (`ask_force_uninstall`), so they must be answered for legendary in Rust.

### Pitfall 10: Epic status rule
`prepare/epic.rs:202` compares `status == "major"`; the live Statuspage returns names like `operational`. At research time all 92 components were `operational` and the three services the TS asks about (`Epic Games Store`, `Fortnite`, `Rocket League`) are all listed [VERIFIED: curl of https://status.epicgames.com/api/v2/components.json this session], so **a recorded live response can only prove `operational` today**; it cannot show `major_outage` or `partial_outage`. The rule must therefore rest on the documented enum. Statuspage's own API reference was not retrievable here, and a third-party Statuspage-style API lists `operational, degraded, partial_outage, major_outage, maintenance`, so the exact Atlassian spelling stays `[ASSUMED]` (the todo itself names `degraded_performance`, `partial_outage`, `major_outage`, `under_maintenance`). Recommend `major_outage` counts as offline, `partial_outage` does not (keeps the launch online on a partial outage), recorded as a delta with a synthetic-labelled fixture. Needs user confirmation (Open Question 6).

### Pitfall 11: Boot work and exit contract
The `installed.json` watcher, the Epic half of `store-user-reconcile` (`!isLoggedIn -> configStore.delete('userInfo')` after going online), the library load at boot and the update check must be bounded, hold a `Registrant` while in flight, and `unref`-equivalents do not exist in Rust: use the `Shutdown` token. Install/update/repair runs are in-flight work that must be cancelled or awaited within the 3.5 s drain budget (the kill is a `legendary` process group, ended by the Helper-class kill-on-close).

### Pitfall 12: The gate-authoring standing rule
The plan that authors `91-HUMAN-UAT.md` must run the seven-test Structural Reachability Review (`Skill("spike-findings-gamelib")` reference `live-gate-contract-authoring.md`, Section 2) and **may not also run the gate**. Item 4's "logged cookie census shows no Epic session cookies" must name the log line that proves the Rust path ran (README section 7), and item 2's "Windows Epic title on CrossOver" must be checked for a known-fix that pre-empts the path under test (README section 9, the scanner-gate lesson).

### Pitfall 13: Windows and Linux differences are narrower than they look
Per D-05, replay Mac captures with paths rewritten. Research finds the differences the parsers can see: (1) **line endings**: Python text-mode stderr/stdout on Windows writes `\r\n` for `\n` [ASSUMED: Python `io` newline translation, not verified on a Windows legendary.exe]; every progress/marker regex is un-anchored or `m`-flagged, so CRLF should not change a match, but the replay must include a CRLF variant to prove it; (2) **paths** in `Install directory:`/`Installed path:` lines; (3) EOS `info` on Windows prints registry-derived lines (`Enabled Overlay path:`) and on Linux Vulkan-layer lines [CITED: derrod cli.py `manage_eos_overlay` info branch]; the parser only reads `Overlay enabled` and `Yes`, so those extra lines matter only for chunk splitting; (4) the PyInstaller **traceback** wording (`File "cli.py", line N`) is identical across OS. Everything else in D-05 holds. Real Windows/Linux output stays Phase 99.

### Pitfall 14: `callRunner` joins identical in-flight calls
Two identical joinable calls share one spawn (88.2 SC2). `refreshLegendary` and `listUpdateableGames` both run `list --third-party` with different abort ids; a caller that passes an `onOutput` (all progress callers and the EOS probes) must set `observe: true`, or its observer sees nothing and the job may be joined to someone else's run (49-REVIEW WR-01, recorded in `call_runner.rs` module doc).

## Code Examples

### One runner command from the crate (in process, no rustInvoke)
```rust
// Source: signatures read in src-tauri/crates/gamelib-launch/src/runner/call_runner.rs:749-755 and stream.rs:136-141
pub async fn call_runner(
    ctx: &LaunchCtx,
    args: RunnerCallArgs,       // command_parts, runner{name,bin,dir,log_prefix}, env, abort_id, observe, spawn_class, ...
    host: &RunnerHost,          // the inherited env and PATH the shell hands in; the crate reads no env
    sink: Arc<dyn OutputSink>,  // chunk(Pipe, &str) per raw pipe read: the parser and a transcript recorder both implement this
) -> ExecResult;                // { stdout, stderr, full_command, error?, abort? }
```
Use `RunnerName::Legendary`, `log_prefix: "Legendary"`, `SpawnClassArg::Helper` for everything except `launch` (`Game`). An observer that must stop the run (EOS probes) calls `run_abort(ctx, abort_id)` from `chunk()`.

### Transcript fixture shape (recommended; CONTEXT leaves the format to discretion)
```jsonc
// tests/fixtures/transcripts/install-small-title/meta.json
{
  "legendaryVersion": "0.21.0",
  "capturedOn": "macos-arm64",
  "synthetic": false,           // true => built from TS tests and markers, labelled (D-04)
  "argv": ["install", "<app>", "--platform", "Mac", "--base-path", "<scratch>", "--skip-dlcs", "-y", "--skip-sdl"],
  "env": { "LANG": "en_US.UTF-8" },        // pinned so the locale warning is deterministic
  "chunks": [ { "pipe": "stderr", "text": "...", "delayMs": 0 } ],   // chunk boundaries as the runner saw them
  "exit": { "code": 0, "signal": null },
  "redaction": { "version": 1, "replaced": { "home": 4, "accountId": 0 } }
}
```
Record with a `RecordingSink` over the real `call_runner` (the chunk boundaries come from the same 64 KiB reads production sees), not a shell pipe. The stub binary replays `chunks` with `delayMs` and the exit.

### Router skeleton for `ManagerHooks` (new file, not `launch_dispatch.rs`)
```rust
// Pattern from src-tauri/src/launch_dispatch.rs:183-320 (SidecarManagerHooks) and hooks.rs trait (default bodies answer `unavailable`)
struct RoutedHooks { legendary: Arc<LegendaryHooks>, rest: Arc<dyn ManagerHooks> }
impl ManagerHooks for RoutedHooks {
    fn launch(&self, runner: RunnerName, app: &str, args: LaunchHookArgs) -> BoxFuture<Result<LaunchHookReply, HookError>> {
        match runner { RunnerName::Legendary => self.legendary.launch(runner, app, args), _ => self.rest.launch(runner, app, args) }
    }
    // every other op (game_title, force_uninstall, launch_facts, sync_saves, set_presence, clear_presence,
    // persist_bottle_wine_version, update_gog_playtime, wine_settings_write) forwards the same way
}
```
A static parity test (README section 3 item 5 style) should assert that every method of the trait is overridden by the router.

## Deletion inventory (SC4) and survivors

| Delete in 91 | Notes |
|---|---|
| `src/backend/storeManagers/legendary/**` (9 top-level modules, 15 `commands/` files, `eos_overlay/`, 7 test files) | 4,134 source lines + 3,092 test lines [VERIFIED: `wc -l` this session] |
| `src/backend/__tests__/getDefaultLegendarySavePathRefresh.test.ts` | ports as a Rust test or is dropped if source-text (87 D-08) |
| `sidecar/eosOverlayFlowRegistration.ts`, `sidecar/installedJsonWatcher.ts` | whole files |
| Legendary arms of `runnerAuthFlowRegistration.ts` (`getUserInfo`, `isLoggedIn`, `login`, `logoutLegendary`, `getEpicGamesStatus` wiring), `runnerMiscFlowRegistration.ts` (`egsSync`), `gameDetailsFlowRegistration.ts`/`gamedetails/dispatch.ts` (`getGameOverride`, `getGameSdl`, `readConfig`), `installFlowRegistration.ts` (the Epic-offline import notice at line 694), `handlers.ts`, `bootstrap.ts` (`legendary-runtime`, `installed-json-watcher`, the Epic half of `reconcileStoreUsersWhenOnline`) | `reconcileStoreUsersWhenOnline` is shared with GOG: split, do not delete the function |
| `services/types.ts` / `managerDeps.ts` / `stores/createStores.ts` / `common/types/typed_store.ts` / `testUtils/testServices.ts` / `testEpicAmazonRuntimes.ts` entries for `legendaryRuntime`, `stores.legendary`, `LegendaryLibraryManager` | the mirror deletion rows (see Open Question 5 for `legendaryConfigStore`) |
| `utils.ts`: `getLegendaryBin`, `startLegendaryCleanup`, `formatEpicStoreUrl`, `archSpecificBinary`/`MACOS_ONEDIR_RUNNERS` only if no other runner still calls them (gogdl/nile/comet do: they stay until 92) | inventory says 91 owns `getLegendaryBin`, `formatEpicStoreUrl`, `startLegendaryCleanup`, `moveOnUnix`, `moveOnWindows`; `moveOn*` have gog/nile callers until 92 [VERIFIED: 82-UTILS-BOOTSTRAP-INVENTORY.md lines 36,40-42,66,72-73] |
| `signInProbe/runnerProbes.ts` `probeLegendarySession` | becomes a Rust op + shim; `classifyLegendaryStatus` ports with it |
| `protocol.ts` legendary arm of `loadInstalledStateFromDisk`; `save_sync.ts` Epic arm; `storeManagers/index.ts` legendary launch hook; schedule rows in `engineWineShimSchedule.test.ts`, `humbleShortcutsShimSchedule.test.ts`, `storeMirrorSchedule.test.ts`, `runnerCallSites.test.ts` | callers lists name `legendary/games.ts` |

Survivors on purpose (D-20): the D-12 install/update shims (deleted in 93); the thin legendary TS stub and mirror (Open Question 1/2; deleted in 92 or 98 per its schedule row); the `ManagerHooks` channel and `SidecarManagerHooks` for gog/nile/sideload/steam (92); the shared `oauthLoginCapture.ts` and `loginWindowSeam` (92, per 94 D-03); `devEpicCookieSweepRegistration.ts` (research open question 9 -> 98; still reachable because it only needs the seam); `getLegendaryVersion` channel (helper-binaries module, not on CONTEXT's list). A new `legendaryPortComplete.test.ts` (modelled on `scannerPortComplete.test.ts`/`depotPortComplete.test.ts`) asserts the deleted paths stay deleted, forbidden symbols are absent (comments stripped), the intended survivors still exist, the goldens still exist, and the walk saw a floor of files.

## Parallel-lane collisions (Lane A Steam 89+, Lane C Phase 94)

Both other lanes are active: this repo has a `phase-94` worktree and 94's plans on main (the 94 gate is not closed). 89/90 have only CONTEXT. These files are touched by 91 and at least one other lane; sequence the edits or keep them additive and small:

| File / artifact | 91 change | Also touched by |
|---|---|---|
| `src-tauri/src/ipc_contract.rs` (generated), `src/common/types/sidecarTransport.ts`, `src/common/types/ipc/rustInvoke.ts` | new `RUST_LEGENDARY_*` channels + zod tuples; `pnpm gen:ipc-contract` | 90 (steam), 94, 92 (every slice that adds a channel). Regenerate last in the plan, never hand-merge the generated file. |
| `src/common/types/ipc/channelSchemas.ts`, `ipcSchemaSnapshot.json`, `nativeChannels.json`, `src-tauri/src/native_router.rs`, `native_handlers.rs`, `rust_dispatch.rs` | 17 native Epic channels, 17 zod entries deleted, snapshot regenerated | 89, 90, 94 |
| `src-tauri/src/main.rs` (mod list), `src-tauri/Cargo.lock`, `src/backend/__tests__/cargoFeatures.test.ts` `EXPECTED_LOCKFILE_CRATE_NAMES`, `.github/workflows/rust-test.yml` `-p` line, `src-tauri/crates/README.md` | new crates | 90 (steam crates), 94 |
| `src-tauri/src/launch_dispatch.rs`, `crates/gamelib-launch/src/hooks.rs` | hook routing (use a new file, one-line change in `shell_hooks()`) | 90.2 (Steam launch dispatch joins the flights table) |
| `src/backend/__tests__/engineWineShimSchedule.test.ts`, `humbleShortcutsShimSchedule.test.ts` (`SHORTCUT_RESOLVER_CALLERS` lists `legendary/games.ts`), `storeMirrorSchedule.test.ts`, `82-STATE-OWNERSHIP.md` | delete legendary callers, flip rows | 94 (owns the shortcut rows), 90, 92 |
| `src/backend/sidecar/handlers.ts`, `bootstrap.ts`, `services/types.ts`, `managerDeps.ts`, `storeManagers/index.ts`, `testUtils/testServices.ts` | remove legendary wiring | every lane |
| `src-tauri/src/login_window/*` and a login-window trait | in-process wipe ops | 94 (Humble disconnect uses `humble_login_clear_storage`): agree on one trait. If 94 lands first, reuse its; if not, put `LoginWindowOps` in `gamelib-core` so both lanes share it. |
| `src/backend/utils.ts`, `utils/compatibility_layers.ts` | remove legendary-only helpers; add Rust `get_wine_flags` (in `gamelib-launch`) | 92 (gog/nile still call the TS `getWineFlags`) |
| Download manager (`downloadmanager/*`) | none beyond the D-12 shims | 93 owns it; 91 only supplies Rust install/update entry points |

## Plan shape (recommendation for the planner)

Roughly 30 plans, so use D-09's split. Proposed (the user approves at plan time): **91** = gate authoring, captures, TS oracles, crate, parsers, library, command flows, EOS, extra info, download-manager shims; **91.1** = sign-in/out, `game_settings` merge, launch hooks, native channels, mirror and stub cut-over, deletions, ownership/schedule amendments, signed build and gate. The gate stays at the end of 91.1. Order inside:
1. `91-HUMAN-UAT.md` + Structural Reachability Review (authored here, run by a different plan, standing rule).
2. Capture harness (a `RecordingSink` over the runner) + redaction + leak test; read-only captures; operator checkpoints for the title pick and the network-off capture (offline-UAT memory: off, run, on, report). Mutating captures into a scratch install folder; update only if pending.
3. TS oracles recorded before any Rust (D-13): argv builder, library readers, progress parser, flows with a scripted runner, user/logout sequence, EOS, launch matrix, extra-info HTTP replay, `setup.ts` Linux overlay path, watcher debounce (timing, fake clock).
4. `gamelib-legendary` scaffold + parsers + disk readers (pure, golden-replayed on three OS); then command flows; then EOS/extra info; then the CLI.
5. `game_settings` merge (91.1), launch, hooks router, sign-in/out, native channels, mirror feed, shims, deletions, `legendaryPortComplete.test.ts`, doc amendments, three-OS CI green, signed build, operator run.
Each plan under 100k tokens and 15 files (88.x norm). Fixtures dirs are prettier-ignored; say so in `<verify>` blocks.

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| `commandRunner.ts` + TS streaming shim for legendary output | `call_runner` in Rust with `OutputSink` chunk observer | 88.2 | The crate observes chunks in process, no `runnerOutput` frames |
| Manager `launch()` in TS behind `launch_manager_call` | Rust funnel + Rust `ManagerHooks` impl | 88.3 -> 91 | Legendary hook ops leave the sidecar |
| TS store classes as write-through mirrors | StoreHost sole writer; mirrors deleted per slice | 85, scheduled | `legendary_*` mirrors are due 91 (with the `legendaryConfigStore` caveat) |
| Electron IPC | Tauri native router, one-owner channels, no fallback | 83 | Generic channels need the thin-router approach |

**Deprecated/outdated:** the `ARCHITECTURE.md` in `.planning/research/` is Electron-era (CLAUDE.md says so); use the v0.11 research folder instead.

## Assumptions Log

> Claims tagged `[ASSUMED]` in this research. The planner and discuss-phase confirm these with the user before they become locked decisions.

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | The bundled 0.21.0 fork's strings for `Stored credentials are no longer valid`, `HTTP request for login failed`, `Login failed, cannot continue`, the `Overlay enabled: Yes/No` line and the progress lines match the TS regexes (upstream master differs for the first marker) | Pattern 1 | Parsers match nothing on real output; sign-in expiry and launch-failure dialogs go silent. Settled by the first real captures (D-01/D-04), so make capture the first plan |
| A2 | `legendary launch --dry-run` prints an exchange-code auth parameter (`-AUTH_PASSWORD=...`) and user name/id parameters | Pitfall 2 | A committed fixture leaks a short-lived token or account id; scrub list incomplete |
| A3 | Windows legendary.exe writes `\r\n` on piped output; Linux identical to macOS | Pitfall 13 | Replay variant unnecessary or insufficient; settled in Phase 99 |
| A4 | `major_outage` should count as offline and `partial_outage` should not; the Statuspage enum spellings are `operational, degraded_performance, partial_outage, major_outage, under_maintenance` | Pitfall 10 | A user launches into a real outage, or is held offline during a partial one. Needs the user's call (D-15 allows exactly this one change) |
| A5 | A bounded mtime poll is an acceptable replacement for `fs.watch` on `installed.json`; `notify` 9.0.0's MSRV fits `1.77.2` | Standard Stack | Latency up to the poll period; a missing MSRV check if `notify` is chosen |
| A6 | Generic runner-keyed channels stay sidecar-owned behind a thin TS stub (D-12 read as "Epic-only channels go native") | Pattern 6, Open Q1 | If the user wants all ~36 channels native, a runner-split router in Rust must relay non-Epic runners to the sidecar, which D-04 forbids as a fallback |
| A7 | A read-only Rust-fed mirror of the Epic library is acceptable for the ~15 sync readers, despite the ownership table saying in-memory state flips whole | Pattern 6, Open Q2 | Ownership doc and `storeMirrorSchedule.test.ts` must be amended; otherwise an async ripple across ~15 files |
| A8 | `legendaryConfigStore`'s mirror moves 91 -> 92 like `humbleConfigStore` (the sign-in verdict/pass in TS reads `expired` synchronously until 92) | Open Q5 | `verdict.ts` breaks at 91 if the mirror is deleted |
| A9 | D-16's `getSettings` implies porting the per-game settings merge to Rust in 91 | Pattern 4, Open Q3 | If instead a narrow TS hook stays, the plan is smaller but D-16's wording is not met |
| A10 | The `eos-overlay enable` registry/prefix behaviour on macOS with no prefix is whatever legendary does (D-07 ports it as is); the TS sets no overlay env var | Pattern 5, Open Q7 | The "overlay launch env" golden has nothing to pin |
| A11 | Roughly 30 plans (a split is warranted) | Plan shape | Over- or under-split; planner re-estimates |

## Open Questions

1. **Mixed-runner (generic) channels.** What we know: 83 D-04 forbids per-channel fallback; 88 kept `launch` sidecar-owned; 90 D-04 plans a thin TS router. What is unclear: whether D-12's "every other legendary channel becomes native" was meant to cover the ~19 runner-keyed channels. Recommendation: Epic-only channels (17) native, generic ones stay sidecar behind one thin scheduled legendary stub that calls typed shims; record the schedule rows (deleted 92/98). Needs a yes from the user.
2. **Sync readers and the in-memory library.** What we know: ~15 files call `getGameInfo()`/`isNative()` synchronously on `managers.library[runner]`; `LibraryManager.getGameInfo`/`getListOfGames` are sync in `common/types/game_manager.ts`; 82 says in-memory owners flip whole with no mirror, while 89 D-01 makes exactly this exception for Steam (read-only mirror pushed by Rust). Recommendation: copy 89 D-01 (a read-only mirror fed over `pushGameToLibrary`/`refreshLibrary`, plus read-your-writes shims, D-02) and amend the `legendary-runtime` row. 89 is not built yet, so 91 must not depend on its push plumbing; feed the mirror from the existing library events.
3. **Per-game settings in Rust.** See Pattern 4. Decide: port `GameConfig.getSettings()` (and `getFactoryDefaults`) into `gamelib-engine::config` as the first 91.1 plan, or keep one narrow scheduled TS `game_settings` hook (deleted 98). The first meets D-16.
4. **Sign-in outcome fence.** `noteSignInSucceeded`/`noteSignedOut` live in TS. Decide between a narrow Rust->TS hook and thin TS handlers for `login`/`logoutLegendary` calling a Rust shim (see Pattern 3).
5. **`legendaryConfigStore` mirror date.** Move 91 -> 92 (the humble precedent), or port `signInProbe` verdict/pass to Rust inside 91. Recommend the move; Rust becomes the sole writer in 91 either way.
6. **Epic status rule.** Confirm `major_outage` counts and `partial_outage` does not (Pitfall 10). The live endpoint can only be recorded as `operational`.
7. **"Overlay launch env" goldens.** The TS has no overlay env var (Pattern 5). Confirm the intended golden is the Linux enable/is-enabled command sequence plus the Wine launch argv/env, not a new variable.
8. **Phase dependency text.** `90-CONTEXT.md` D-02 says "Phases 91 and 95 now depend on 90.2", but ROADMAP says 91 depends on 88.3 only and the task brief says nothing from Steam. The research assumes the ROADMAP; confirm so the planner does not wait on Lane A.
9. **Move-install guard.** Adding a `gamelib-safety` check to the delete is a behaviour change against the TS `rm -rf`; confirm it is accepted as the second deliberate delta (D-15 names only two).
10. **`getLegendaryVersion` and `egsSync` ownership.** `getLegendaryVersion` lives in `utils/helperBinaries` (not in CONTEXT's list); `egsSync` is Epic-only and in scope. Confirm `getLegendaryVersion` stays out.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Bundled `legendary` (macOS arm64 onedir) | captures, live gate | yes | 0.21.0 "Lowlife" | none needed |
| Operator's signed-in `legendaryConfig` (Mac) | D-01 captures via a scratch copy | present on this Mac (directory listing only; credentials were not read) | n/a | synthetic transcripts, labelled |
| cargo / rustc | all Rust work | yes | 1.99.1 | none |
| Node / pnpm / jest | oracles, schedule tests | yes | node 22.23.4, pnpm 10.28.0, `node_modules/.bin/jest` present | none |
| `rsync` (openrsync) | move-install on macOS | yes | openrsync protocol 29 | `gnu` flavour probed at runtime |
| Network to `status.epicgames.com` | `epic_status` recording | yes (HTTP GET succeeded) | n/a | recorded replays |
| Windows / Linux hosts | real legendary output, overlay registry/prefix | not available here | n/a | goldens + three-OS CI; live in Phase 99 |
| Fresh worktree build prep | live gate builds | `node_modules` present; `src-tauri/target` and the sidecar SEA build not present | n/a | run `build:sidecar-sea` + vite build before `tauri:dev:run` (memory); dev launch is `pnpm tauri:dev` |

**Missing dependencies with no fallback:** none for the desk work. The signed build for the gate needs the operator's signing and install steps (authorisation to push/build, as in 88.3-21).
**Missing dependencies with fallback:** Windows/Linux live legendary output (replayed fixtures).

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust: `cargo test` per crate (tokio test-util for time); TS: Jest 29.7 (`pnpm exec jest`) with oracle tests under `src/backend/__tests__/oracle/` |
| Config file | `jest.config.js`; crate `Cargo.toml` (`testing`/`harness` features) |
| Quick run command | `cd src-tauri && cargo test -p gamelib-legendary --lib` and `pnpm exec jest --runTestsByPath <test>` |
| Full suite command | `cd src-tauri && cargo test -p gamelib-safety -p gamelib-testutil && cargo test -p gamelib-proc && cargo test -p gamelib-legendary -p gamelib-legendary-cli -p gamelib-launch -p gamelib-engine --no-fail-fast && cargo test --bin gamelib-shell`; then `pnpm codecheck`, `pnpm check:ipc-contract`, `pnpm planning-gates`, and the schedule/gate Jest tests |

### Phase Requirements -> Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| STO-01 / SC3 | every parser passes against real redacted transcripts at three fragmentations (+ CRLF variant) | unit + golden | `cargo test -p gamelib-legendary --test transcripts` | Wave 0 |
| STO-01 / SC3 | committed fixtures carry no known identifier; hashes of the account id, patterns for tokens/emails/home paths | unit | `cargo test -p gamelib-legendary --test fixture_leak` | Wave 0 |
| STO-01 | argv builder equals TS `commandToArgsArray` for every subcommand | golden (recorded from TS) | `cargo test -p gamelib-legendary --test golden_argv` | Wave 0 |
| STO-01 | library readers (`loadFile`, installed, third-party, updateable, launch options, install path) equal TS output | golden | `cargo test -p gamelib-legendary --test golden_library` | Wave 0 |
| STO-01 | install/update/repair/uninstall/move/import/sync-saves/force-uninstall flows: argv, env (`LEGENDARY_CONFIG_PATH`), events, store writes, MemoryError retry, abort | golden over a scripted runner + stub binary | `cargo test -p gamelib-legendary --test golden_flows` | Wave 0 |
| STO-01 / D-10 | sign-out sequence and log lines, fatal-step semantics, credential cleanup never skipped | golden + ported `epicCookieCensus`, `epicLogoutDomains`, `expiryProbe`, `user` tests | `cargo test -p gamelib-legendary --test golden_logout` | Wave 0 |
| STO-01 / SC2 / D-06 | eight EOS ops incl. observer-abort, `confirmed === true` gate, Linux prefix lookup, Windows/Linux enable/disable command goldens | golden | `cargo test -p gamelib-legendary --test golden_eos` | Wave 0 |
| STO-01 / SC2 | launch argv/env matrix (native mac, CrossOver, Linux wine/proton/umu, Windows, EA/Ubisoft, fake epic exe, offline, known-fix override) | golden at the runner boundary | `cargo test -p gamelib-launch -p gamelib-legendary --test golden_launch` | Wave 0 |
| STO-01 | `game_settings` merge equals `GameConfig.getSettings()` | golden | `cargo test -p gamelib-engine --test golden_game_settings` | Wave 0 (91.1) |
| STO-01 | hook router overrides every `ManagerHooks` op; gog/nile/sideload/steam still reach the sidecar | static parity + unit | `cargo test --bin gamelib-shell legendary_hooks` | Wave 0 |
| STO-01 | extra info / overrides / SDL requests replay | golden over `Replay` fetch | `cargo test -p gamelib-legendary --test golden_extra` | Wave 0 |
| STO-01 | Epic status `major_outage` delta | golden + `deltas.json` | `cargo test -p gamelib-launch --test golden_epic_status` (name per existing test file) | exists (update) |
| STO-01 / SC4 | TS and registrations deleted; survivors exist; floors | Jest gate | `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryPortComplete.test.ts` | Wave 0 |
| STO-01 / D-12 | shim, mirror and native-channel schedule rows | Jest | `pnpm exec jest --runTestsByPath src/backend/__tests__/engineWineShimSchedule.test.ts src/backend/__tests__/storeMirrorSchedule.test.ts src/backend/__tests__/humbleShortcutsShimSchedule.test.ts` | exists (amend) |
| STO-01 | IPC contract and snapshot | gate | `pnpm check:ipc-contract` and the schema snapshot test | exists |
| STO-01 / D-17 | watcher/in-flight work holds a Registrant and stops inside the exit budget | unit + proc harness | `cargo test -p gamelib-legendary shutdown` and `cargo test -p gamelib-proc` | Wave 0 |
| STO-01 / D-08 | gate items 1-4 on a signed build | manual (operator), named log lines | `91-HUMAN-UAT.md` | Wave 0 (authored before coding) |

### Sampling Rate
- **Per task commit:** `cargo test -p gamelib-legendary --lib` plus the single golden/Jest file the task touched.
- **Per wave merge:** the full-suite command above (all three OS legs via CI for Rust).
- **Phase gate:** full suite green on all three OS legs, `pnpm codecheck`, `pnpm lint`, `pnpm planning-gates`, `pnpm find-deadcode` ratchet, then the signed-build operator run.

### Wave 0 Gaps
- [ ] `src-tauri/crates/gamelib-legendary/` and `gamelib-legendary-cli/` (scaffold, dispatch, OPS, stub binary under `harness`)
- [ ] Transcript fixtures with `meta.json`, the redaction tool, and `fixture_leak` test
- [ ] TS oracle harness for legendary (argv, library, flows, user, eos, launch, extra-info) with `MANIFEST.json` floors and the 82 D-05 vacuous-pass guards, recorded under `createFakeHomeProfile()` (named real-profile arm for the captures only)
- [ ] `91-HUMAN-UAT.md` with the reachability review
- [ ] `legendaryPortComplete.test.ts`
- [ ] Rust `game_settings` golden (91.1)

## Security Domain

> `security_enforcement` is absent from `.planning/config.json`, so it is enabled.

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | yes | `legendary auth --code` only; the authorization code is an OAuth credential: bounded non-empty string (`nonEmptyString(4096)` today), never logged, redacted in runner logs (`getRunnerCallWithoutCredentials`) |
| V3 Session Management | yes | sign-out wipes legendary session, Epic storage and cookies for the five Epic apex hosts only; never a blanket jar wipe (the jar holds Humble/GOG/Amazon sessions); the credential cleanup is unconditional |
| V4 Access Control | no | single-user desktop app |
| V5 Input Validation | yes | serde structs with `deny_unknown_fields`/`camelCase` for every native channel (83 D-07); fixed `<op>:bad-args`; argv built as a vector, never a shell string |
| V6 Cryptography | no | none implemented; tokens stay in legendary's own files. No new Keychain use. |
| V12 Files / V8 Data | yes | move/uninstall deletes go through `gamelib-safety` (only `Yes` deletes, symlinks unlinked); `third-party-installed.json` write is atomic; no path derived from the data being validated |

### Known Threat Patterns for this stack

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Credential in a log or an uploaded `gamelib.log` | Information disclosure | Runner redaction list, general-log form (names only), fixed-text Rust diagnostics (`shellLogCategoryOnly` gate); auth log sanitizers; transcripts in tests redacted and leak-tested |
| Argument injection through a game name, launch option or `extraArguments` | Tampering | argv vector through `call_runner`; `extraArguments` split with the npm-faithful lexer; game args behind `--` so legendary never parses them as options |
| Destructive path on move/uninstall (symlink, nested install, wrong root) | Tampering / Denial of service | `gamelib-safety` (`safety_check_removal`, `safety_remove_tree`); refuse on Unknown |
| Stale-snapshot write-back (mirror overwrites Rust's writes) | Tampering | Rust sole writer; TS mirror read-only; write shims resolve only after Rust applied (89 D-02 shape) |
| Cookie-clear that reports success but leaves session cookies | Repudiation | per-host before/after census and closing verification sweep, logged verdicts, fatal step |
| Orphaned runner process after Force Quit | Denial of service | `SpawnClass::Helper` (group + kill-on-close Job + reaper); games `SpawnClass::Game` survive by design |
| Fixture leaks account data into git | Information disclosure | hash-based leak test, patterns, review of `status`/`auth`/`--dry-run` fixtures |

## Sources

### Primary (HIGH confidence)
- Repository files read in this session: `src/backend/storeManagers/legendary/**` (all of `commands/`, `constants.ts`, `legendaryRuntime.ts`, `launchFailure.ts`, `thirdParty.ts`, `stores.ts`, `user.ts`, `library.ts`, `games.ts`, `setup.ts`, `eos_overlay/eos_overlay.ts`), `signInProbe/{classify,runnerProbes,verdict}.ts`, `sidecar/{eosOverlayFlowRegistration,runnerAuthFlowRegistration,installedJsonWatcher,loginSeamRegistration}.ts`, `save_sync.ts`, `utils.ts` (move, cleanup, bins), `utils/compatibility_layers.ts`, `game_config.ts`, `launchrust/funnelHooks.ts`, `common/types/game_manager.ts`, `common/types/ipc/{legendary,eosOverlay,runnerAuth,ipcSchemaSnapshot.json}`
- Rust: `gamelib-launch/{lib,hooks,ctx,runner/call_runner,runner/stream,runner/mod,prepare/epic,funnel/mod}.rs`, `gamelib-info/src/sysinfo/versions.rs`, `gamelib-engine/src/fetch.rs`, `src-tauri/src/{launch_dispatch,native_router}.rs`, `src-tauri/crates/README.md`
- Planning: 91-CONTEXT, 91-DISCUSSION-LOG, REQUIREMENTS-v0.11, ROADMAP Phase 91, 82-STATE-OWNERSHIP, 82-UTILS-BOOTSTRAP-INVENTORY, 88/89/90/94 CONTEXT, 88.3-01-PLAN, schedule tests
- The bundled binary, run in this session against an empty scratch config and fake HOME (`status --offline [--json]`, `list --json`, `info Foo --json`, `eos-overlay info`, `launch Foo --dry-run`, `--version`)
- Context7/docs: not applicable (no new library); `gsd-tools query package-legitimacy check` for the four crates

### Secondary (MEDIUM confidence)
- derrod/legendary source, fetched from raw.githubusercontent.com: `legendary/downloader/mp/manager.py` (progress lines) and `legendary/cli.py` (install size lines, `manage_eos_overlay` info/enable/disable/remove/install strings, auth failure text). Heroic bundles its own fork (0.21.0), so strings can differ.
- https://status.epicgames.com/api/v2/components.json (live, all `operational` at fetch time)

### Tertiary (LOW confidence)
- Statuspage component status enum: the Atlassian reference was not retrievable (developer.statuspage.io returned no schema; a search returned only third-party and Datadog Statuspage-style enums). Spelling of `degraded_performance`/`under_maintenance` is `[ASSUMED]`.
- Python newline translation on Windows pipes, and the exchange-code parameter in `--dry-run` output: training knowledge, `[ASSUMED]`.

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH. Everything needed exists in the workspace; no new third-party crate.
- Architecture: MEDIUM. The crate/hook/native-channel shape follows 83/88/90 precedent, but three structural questions (generic channels, sync readers, per-game settings) are open.
- Pitfalls: MEDIUM. Code-derived pitfalls are HIGH; legendary 0.21.0 output strings, Windows newline behaviour and dry-run redaction are unverified until the first captures.

**Research date:** 2026-11-28
**Valid until:** 2026-12-28 for the repo-derived findings (phases 89/90/94 are moving, re-check the collision table at plan time); 7 days for anything about the live Epic status endpoint.
