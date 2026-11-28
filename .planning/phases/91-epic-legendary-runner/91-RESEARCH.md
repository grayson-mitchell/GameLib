# Phase 91: Epic (legendary) runner - Research

**Researched:** 2026-11-29
**Domain:** Porting a CLI-wrapping store runner (the bundled PyInstaller `legendary` 0.21.0 binary) from the Node sidecar into a Tauri-free Rust crate, transcripts-first, with the sign-out wipe, the EOS overlay, typed shims for the TS download manager, and deletion of the legendary TypeScript.
**Confidence:** MEDIUM-HIGH. Output formats and OS differences are verified against legendary 0.21.0 source and live offline runs of the bundled binary. The two LOW areas are (a) the per-runner routing of runner-generic channels and TS consumers (Open Question 1), and (b) real signed-in transcripts, which only the D-01/D-02 capture can supply.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions
### Real transcript capture (SC3)
- **D-01:** **Claude captures the read-only transcripts by running the bundled legendary against
  a scratch copy of the operator's signed-in `legendaryConfig`.** Read-only means `list`, `info`,
  `status`, `launch --dry-run`, `install --info`/size queries and `eos-overlay info`. The operator's
  real `~/Library/Application Support/gamelib/legendaryConfig` is never written: the copy lives in
  the scratchpad and is passed through legendary's config-path env, so token refreshes land in the
  copy.
- **D-02:** **Claude also captures the commands that change state, into a scratch install
  folder.** That is install and uninstall of a small title (with its download progress lines),
  repair/verify, update, move and import. The operator picks the title. Update is captured live
  only if a title has a pending update at capture time; otherwise it is synthesized from the
  install progress format and labelled synthetic. The operator's real config and `installed.json`
  are never written.
- **D-03:** **Real transcripts are committed, redacted** (94 D-05 precedent). The account ID,
  display name, tokens, emails and home paths are scrubbed before commit, and a test fails if any
  known identifier from the capture machine shows up in a committed fixture. Each fixture records
  the legendary version it came from.
- **D-04:** **Failure transcripts are real where that is safe, and otherwise synthetic and
  labelled.** Network-down is captured live: the network is off only for the command (off, run,
  on, then report back). An expired or invalid login uses a scratch config copy with the token
  corrupted. Anything else (for example the launch login-failure marker that `launchFailure.ts`
  classifies) is built from the TS tests and markers and marked `synthetic` in the fixture
  metadata.
- **D-05:** **Windows and Linux transcripts are the Mac captures with the paths rewritten.**
  legendary logs through Python's logging on every OS, so the parsers replay the Mac captures with
  Windows and Linux paths substituted. Real Windows and Linux legendary output is checked in Phase
  99. Research confirms which lines, if any, differ by OS (for example the Windows-only overlay
  registry lines).

### EOS overlay (SC2)
- **D-06:** **SC2 is proven by the Mac lifecycle plus goldens, and the in-game overlay check moves
  to Phase 99.** Live on macOS: install, update check and remove of the overlay from Store
  Settings. Goldens: per-game enable and disable on Windows (registry) and Linux (Wine prefix), and
  the launch argv and env with the overlay on. **Amend ROADMAP SC2** to say so (done in this
  discussion's commit, the same shape as 88 D-16).
- **D-07:** **The in-game EOS overlay on macOS stays out of scope.** The Linux-only prefix lookup
  (`getWinePrefixFolder` returns null outside Linux) and the Windows-only per-game toggle are
  ported as they are. A pending todo records the macOS in-game overlay as a possible future
  capability (`2026-11-27-eos-overlay-in-game-on-macos-wine-prefixes.md`).

### Live gate
- **D-08:** **91 has its own operator gate: a signed 91 build installed over the signed 88.3
  build.** It is written as `91-HUMAN-UAT.md` before 91's coding, in the UAT item shape
  (gamelib-conventions), and any offline step follows the offline-UAT memory. Items:
  1. **Upgrade survival.** The 88.3 → 91 upgrade keeps the Epic sign-in (no Keychain prompt), the
     library, installed games and per-game settings. A `kill -9` of GameLib mid-install followed
     by reopening shows the game incomplete and resumable.
  2. **Install → launch → uninstall.** Install a small Epic title through the download queue,
     launch it (playtime recorded, game output in the per-game log through the 88 D-29 capture),
     then uninstall it: the files are gone and the entry returns to not installed. Two launches
     are covered: one native macOS Epic title and one Windows Epic title on CrossOver, both chosen
     by the operator.
  3. **Update, repair, move, import.** An update clears its badge and the badge stays cleared
     after a restart, repair finishes, a moved game still launches from its new folder, and import
     adopts an existing install folder.
  4. **Sign-out/in and the EOS lifecycle.** Sign out, then open the Epic login: it asks for
     credentials again (it does not sign in by itself), and the logged cookie census shows no Epic
     session cookies left. Sign in again and the library loads. Install the EOS overlay, run its
     update check and remove it from Store Settings (D-06).
- **D-09:** **One phase. The planner may propose a split.** Plan 91 as one phase. If the plan
  count goes over the planning context budget, the planner proposes a split at plan time for the
  user's approval (88 D-30 shape). A split shares this CONTEXT, and the gate stays at the end of the
  last sub-phase.

### Sign-in and sign-out
- **D-10:** **The sign-out wipe is ported as the exact sequence and pinned by a golden.** Rust
  runs `legendary auth --delete` and then the same wipe steps in the same order as `user.ts`
  `logout()`. That is `clearEpicStorage` first (a load of the real Epic login origin), then
  `clearEpicCookies` with its per-host cookie census and verdicts (on macOS through the no-window
  label, elsewhere through a hidden window), then the credential cleanup (`userInfo` delete and
  `clearCache('legendary')`), which a failed wipe step never skips. Per-step logging stays the same. A golden records the call sequence and the log lines. The
  `epicCookieCensus`, `epicLogoutDomains`, `expiryProbe` and `user` tests port as Rust tests.
  `.planning/debug/resolved/epic-cookie-clear-read-divergence.md` explains why the order matters:
  nothing opens a window at the Epic login URL after the sweep. Any simplification is filed as a
  todo, never mixed into the port (D-15).
- **D-11:** **Sign-in keeps its behaviour.** `legendary auth --code` with the same
  `ERROR: Logging in` stderr check, the `expired` flag cleared on success, and
  `noteSignInSucceeded('legendary')`. User info is read from legendary's own `user.json` as today.
  The live proof is gate item 4 (D-08).

### Download manager seam
- **D-12:** **The TS download manager reaches the Rust legendary install and update through typed
  shims until 93** (90 D-06 shape). Each shim is a schedule-test row with deleting phase 93. Every
  other legendary channel becomes a native Rust handler, with no sidecar fallback, the zod entry
  deleted and the IPC snapshot regenerated (83 D-04/D-06/D-07).

### Carried forward (already decided, not re-asked)
- **D-13:** Goldens are recorded from the TS before porting, in the 88 D-11 shape with the Phase 82
  D-05 vacuous-pass guards. Runner-command goldens record argv, env, the redacted log line and the
  streamed line sequence (88 D-14). The TS is deleted once its goldens pass. There is no flag, and a
  failure is fixed in Rust, never by bringing the TS back (87 D-06, 88 D-18).
- **D-14:** Event names and payloads stay the same, so the renderer is untouched (86 D-08, 88
  D-23).
- **D-15:** Quirks are copied for parity and each one is filed as a todo with the three triage
  keys. A golden diff never mixes a port with a fix (86 D-03, 88 D-20). The two folded status-check
  todos are the only deliberate changes in 91, and each is recorded in `deltas.json` (see Folded
  Todos).
- **D-16:** The launch funnel is already Rust (88.3). In 91, legendary's `launch()`, `syncSaves`,
  `forceUninstall`, `getSettings` and the settings write-back stop going through the TS
  `ManagerHooks` channel and become Rust implementations of the trait. The channel itself stays for
  gog, nile and sideload until 92 (88 D-26).
- **D-17:** Every spawn goes through `gamelib-proc`. Games are `SpawnClass::Game`. Legendary runner
  commands (auth, list, install, repair, move, import, uninstall, eos-overlay) are
  `SpawnClass::Helper` through the 88.2 runner, which already owns abort, redaction and the
  Windows Game Job kill. In-flight work (installs, the `installed.json` watcher) holds a Shutdown
  Registrant, exit work fits `ExitBudget::DEFAULT`, and boot work is bounded. Load
  `Skill("gamelib-conventions")` before planning.
- **D-18:** Two-profile rule: the TS golden harness is isolated with `createFakeHomeProfile()`. The
  D-01/D-02 captures are a named real-profile arm (a scratch copy of the operator's
  `legendaryConfig`), justified by SC3.
- **D-19:** macOS is the live platform. Windows and Linux are proven by golden replay on the
  three-OS CI matrix, and real-title checks (including the in-game EOS overlay, D-06) move to Phase
  99 (88 D-16).
- **D-20:** v0.11 rules: the gate is written before coding, and the phase's last plan leaves no TS
  or registration for the modules it ported, except the D-12 shims and the `ManagerHooks` channel
  that 92 deletes.

### Claude's Discretion
- The crate layout: a `gamelib-legendary` (+cli) crate as the `82-STATE-OWNERSHIP.md`
  "legendary crate" rows name it, depending on `gamelib-launch`, `gamelib-proc` and
  `gamelib-store` and never the reverse.
- The parser design (line-oriented state machine or regex table), the fixture format and the
  redaction tooling.
- How the Rust sign-out reaches the login-window cookie and storage ops: in-process calls in place
  of the TS `loginWindowSeam`, which stays for its gog, nile and Humble users until their phases.
- Whether library and `installed.json` reads parse legendary's on-disk JSON directly or go through
  `legendary list --json`, as long as the goldens match.
- The plan and wave breakdown, and the order of sub-slices (research suggests parsers first).

### Folded Todos (inside CONTEXT `<decisions>`)
- **`2026-11-25-epic-status-check-only-treats-the-literal-major-as-offline`** (severity medium). The
  Rust status check (`gamelib-launch` `prepare/epic.rs`, ported in 88.1) counts only the literal
  `"major"` as offline, but Statuspage reports `major_outage`. In 91, decide and implement the
  rule (`major_outage`, and whether `partial_outage` counts) against a recorded live
  `components.json` response, and update the `epic_status` golden with a `deltas.json` entry.
  Close the todo when it lands.
- **`2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing`** (severity
  minor). An absent component triggers an "offline" notice, but the launch then goes ahead online.
  In 91, decide whether an absent component warns, and with what wording, in one deliberate change
  recorded in `deltas.json`. Close the todo when it lands.

> **Research correction to the folded todos (read before planning).** The second folded todo,
> `2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing`, has already landed:
> quick `261128-twz` (`c5179c813`, "an unlisted Epic service logs one fixed warning and answers online, with no offline notice") changed `prepare/epic.rs`
> and wrote the delta `epic-status-unlisted-service-is-unknown` into `golden/epic_status/deltas.json`; the todo file sits in
> `.planning/todos/completed/`. Only the `major_outage` todo is still pending in `.planning/todos/pending/`.
> [VERIFIED: `src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json` key `epic-status-unlisted-service-is-unknown`; `git log -- src-tauri/crates/gamelib-launch/src/prepare/epic.rs`]

### Deferred Ideas (OUT OF SCOPE)

- The in-game EOS overlay on macOS (CrossOver/Wine prefixes): a new capability. Todo
  `2026-11-27-eos-overlay-in-game-on-macos-wine-prefixes.md` (D-07).
- The in-game EOS overlay check and real Windows/Linux legendary output → Phase 99 (D-05, D-06).
- Simplifying the sign-out wipe → a todo if research sees a simplification (D-10).
- Install and update shims → deleted in 93 (D-12). `ManagerHooks` channel → deleted in 92.

### Reviewed Todos (not folded)
`todo.match-phase 91` matched 68 pending todos, nearly all on generic keywords. Reviewed and left:
`2026-11-27-call-runner-trims-each-chunk-…`, `2026-11-27-error-handler-legendary-modal-html-escapes-…`
and `2026-11-27-redaction-only-redacts-the-first-occurrence-…` (88.2 runner quirks recorded by its
goldens and owned there), `2026-11-25-is-mac-sonoma-or-higher-…` (launch engine default, not Epic),
`2026-11-24-library-install-state-disagrees-with-disk-racine-bloody-hell` (GOG, Phase 92),
`2026-11-27-auth-log-sanitizers-leave-nested-tokens-…` (gog and nile, Phase 92),
`2026-11-25-gog-dummy-install-…` (92), and the CrossOver trial, bottled one-second exit, 87 owed
live checks, bridge abort controller, unsigned Windows releases and blank packaged render todos (not
Epic).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| STO-01 | Epic (legendary): sign-in, library, install/update/repair/move/uninstall, launch and the EOS overlay work as before | Sections "Parser surface" (what each op depends on), "Architecture Patterns" 1-9 (crate, ops, sign-in/out, library, watcher, EOS, install shim, launch, save sync), "Deletion inventory" (SC4), "Validation Architecture" (SC1-SC4 to commands) |
</phase_requirements>

## Summary

Phase 91 replaces about 3.5k lines of `src/backend/storeManagers/legendary/` (games 1253, library 1047, user 757, eos_overlay 331, setup 128, thirdParty 105, launchFailure 84, stores 60, legendaryRuntime 38, constants 27, `commands/` 15 type files) and six sidecar registrations with a `gamelib-legendary` crate that drives the bundled legendary 0.21.0 through the existing 88.2 runner (`gamelib_launch::runner::call_runner`). The Windows tree kill and quoting questions in the research flag are already answered by 88.2: helper children get a kill-on-close Job on Windows and a process group on unix, `powershell_command` builds the `Start-Process` wrapper, and `windows_quoting.rs` proves the argv on `windows-latest`. What 91 still has to do is add legendary rows to that proof.

The load-bearing finding for parsers: **legendary logs everything through Python `logging` to stderr** (`logging.basicConfig(format='[%(name)s] %(levelname)s: %(message)s')`, `cli.py:54-55`), stdout carries only `--json` payloads and a few `print()` tables, and **many failures exit 0** (live: `import` of a missing path, `uninstall` of an unknown game and `move` of an unknown game each print `[cli] ERROR: ...` and exit 0). So parsers must read both streams, must never trust the exit code alone, and the existing synthetic golden `runner-transcript-legendary-install-progress` mislabels progress lines as `stdout`. There are about thirteen distinct output dependencies (table below), only three of them regexes over progress text.

The biggest planning risk is not parsing. It is the **seam**: `libraryManagers.legendary` is called from about 25 TS sites that are runner-generic (download queue, `gamedetails/dispatch.ts`, uninstaller, `checkGameUpdates`, `protocol.ts`, shortcuts, `signInProbe`, `save_sync.ts`, `appShellFlowRegistration` tray resolver, `knownInstalls`, `macArch/recovery`), plus three sync readers of legendary stores (`signInProbe/verdict.ts`, `utils.clearCache`, `appshell/language.ts`). CONTEXT D-12 says "every other legendary channel becomes a native Rust handler", but `install`, `uninstall`, `repair`, `moveInstall`, `getGameInfo`, `launch` and a dozen more are shared with GOG, Amazon and sideload until 92.1. Open Question 1 gives the recommended resolution (native channels for the Epic-only set, one scheduled TS facade over typed shims for the shared set) and must be confirmed in plan-check.

**Primary recommendation:** Build parsers and the transcript-capture/redaction harness first (plans 1-4, no behaviour change), write `91-HUMAN-UAT.md` before any porting code, port op-by-op into `gamelib-legendary` over `call_runner` with `ManagerHooks` implemented per runner, keep the shared TS dispatchers behind one scheduled facade of typed shims, and delete the TS behind a `legendaryPortComplete.test.ts` gate in the last plan.

## Corrections and gaps in CONTEXT (planner must absorb)

| # | Finding | Evidence | Consequence |
|---|---------|----------|-------------|
| C1 | One folded todo already landed (above). | `golden/epic_status/deltas.json`, `.planning/todos/completed/` | 91 owes only the `major_outage` rule and one `deltas.json` entry. |
| C2 | D-10's sign-out sequence omits three steps `logout()` runs after the wipe loop. | `user.ts` (read this session): after the loop `deps.stores.kvs.configStore.delete('userInfo')`, `clearCache(deps, 'legendary')`, `startLegendaryCleanup(deps)`, `deps.stores.legendary.legendaryConfigStore.delete('expired')`, `deps.signIn.outcomes.noteSignedOut('legendary')`, then rethrow of the captured fatal wipe failure unless `res.abort`. | The golden must pin all of them, in that order. `startLegendaryCleanup` is a fire-and-forget `legendary cleanup` with abort id `'legandary-cleanup'` (sic, kept verbatim: "abort ids are matched by string", `utils.ts`). |
| C3 | `oauthLoginFlowRegistration.ts` is runner-agnostic (`KNOWN_RUNNERS = ['legendary', 'gog', 'nile']`); the legendary-specific parts are table entries in `oauthLoginCapture.ts` (`legendary:` UA and parser). | `oauthLoginFlowRegistration.ts`, `oauthLoginCapture.ts:81,131` | Do not delete either file in 91. They serve GOG and Amazon until 92.1. 91 deletes nothing there. |
| C4 | `appShellFlowRegistration` and `enrichmentFlowRegistration` have no legendary arm to delete. They hold runner lists (`searchOrder`, `RUNS_FOR_ME_RUNNERS`) and call `deps.managers.library[runner]`. | `appShellFlowRegistration.ts:778-794`, `enrichmentFlowRegistration.ts:165` | They are consumers of the facade (Open Question 1), not registrations to delete. |
| C5 | `legendary-installed-json` is "ext" in 82-STATE-OWNERSHIP, but GameLib writes it: `getDefaultLegendarySavePath` sets `installedJsonData[appName].save_path = null` and rewrites the file. | `save_sync.ts` (read this session) | Port as a quirk (D-15) with a todo, and amend the ownership note. The watcher must tolerate GameLib's own write. |
| C6 | Shared helpers the legendary TS calls live in `utils.ts` and are reused by GOG and Amazon: `moveOnUnix` (rsync, `rm -rf` of the source), `moveOnWindows` (robocopy `/MOVE`), `downloadFile`, `shutdownWine`, `getWineFlags`/`isUmuSupported`, `addShortcuts`/`removeShortcuts`/`removeNonSteamGame`, `checkInstalledMacArch`. | `games.ts` imports; `utils.ts:826-1030` | They need shared Rust homes (in `gamelib-launch`, not `gamelib-legendary`) because 92/92.1 reuse them. Move deletes must go through `gamelib-safety`. |
| C7 | The signed-in `signInProbe` runs `legendary status --json` through `libraryManagers.legendary.runRunnerCommand` and classifies markers. | `signInProbe/runnerProbes.ts`, `classify.ts:49-50` | Needs a typed shim over a Rust `status` op; the probe pass itself ports in 92. |
| C9 | D-01 lists "`install --info`/size queries", but legendary 0.21.0 has no `install --info` flag (the `install` parser's size-related flags are `--download-only`/`--no-install`; `grep` of `cli.py` shows `--json` only on `launch`, `list`, `status`, `info`, `list-installed`, `list-files`, `get-token`, `achievements`). Download sizes come from `info <app> --json` (`manifest.download_size`) or from the `Download size:` line of an `install` run that is aborted before the prompt. | `cli.py:2844,2901-3108` fetched this session | The capture list in D-01 must use `info --json` and an `install` run with `-y` omitted and the process aborted (or null stdin), not `--info`. |
| C8 | `legendary launch` is fire-and-forget: `subprocess.Popen(full_params, cwd=..., env=..., shell=os.name == 'nt')` with no wait (`cli.py:741`). | legendary 0.21.0 `cli.py` | The end of a game is the 88.2 group/Job drain (`GameEnd::Close`), never legendary's exit code. `launchFailure` classification only sees pre-launch output. |

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Epic account auth (`auth --code`, `--delete`), session flag | Rust `gamelib-legendary` | legendary binary (writes `user.json`) | Rust runs the binary and owns the `expired` flag in `legendary_store/config`. |
| Sign-out cookie and storage wipe | Rust shell (Tauri webview ops) | `gamelib-legendary` (sequence, golden) | The crate is Tauri-free, so it holds the sequence behind a seam trait the shell implements over `rpc_humble_login_*`. |
| Library (metadata, installed, updates, overrides) | Rust `gamelib-legendary` | legendary binary (on-disk JSON) | Crate owns the in-memory state (`legendary-runtime`) and the store rows. |
| Install, update, repair, move, import, uninstall | Rust `gamelib-legendary` over `call_runner` | TS download manager (queue until 93) | The queue calls typed shims; the work and progress parsing are Rust. |
| Launch | Rust `gamelib-launch` funnel + legendary `ManagerHooks` impl | legendary binary (spawns the game) | 88.3 owns the funnel; 91 supplies legendary's side of the trait. |
| EOS overlay | Rust `gamelib-legendary` | legendary binary, Wine prefix, Windows registry (via legendary) | The binary does the registry work; Rust parses and gates. |
| `installed.json` change detection | Rust (poll with debounce) | OS filesystem | Replaces the sidecar `fs.watch`. |
| Download-queue facade, progress events, stall watchdog | TS sidecar (until 93) | Rust (emits) | The watchdog listens to in-sidecar `progressUpdate-<app>` events; Rust must feed them (Pitfall 4). |
| Artwork, store metadata (graphql, store-content API) | Rust (`reqwest` via the `Http` seam) | Epic web APIs | Public data, no auth. |

## Standard Stack

### Core
| Library / component | Version | Purpose | Why standard here |
|---------------------|---------|---------|-------------------|
| `legendary` (bundled binary) | 0.21.0 "Lowlife" | Epic protocol client | Pinned: `legendary: '0.21.0'` in `meta/releaseTags.ts`; repo `legendary-gl/legendary` (`meta/buildRunnersOnedir.ts`: `repo: 'legendary-gl/legendary'`). Ran it live: `legendary version "0.21.0", codename "Lowlife"`. [VERIFIED: file reads and live run this session] |
| `gamelib-legendary` (new crate, Tauri-free) | 0.1.0 | Parsers, ops, library state, sign-in/out sequence, EOS overlay, hooks | CONTEXT discretion names it; follows `crates/README.md` sections 1-4. |
| `gamelib-launch` | in repo | `call_runner`, `ManagerHooks`, builders, `prepare::epic`, game registry | The closest analog: 88.1-88.3 are the in-tree precedent for "TS manager becomes Rust". |
| `gamelib-proc` | in repo | `SpawnClass::Helper`/`Game`, Windows Job, `kill_game_tree`, reaper | Mandatory (CLAUDE.md Conventions row 4). |
| `gamelib-store` | in repo | `StoreHost` for `legendary_store/config`, `store_cache/legendary_*` | Sole disk writer (Phase 85). |
| `gamelib-info` | in repo | `CacheView` (TTL caches), `Http` seam with request-pinning replay, `umu` lookup | Reuse for `legendary_gameinfo`, `legendary_games_override` (7-day TTL) and the Epic web calls. |
| `gamelib-safety` | in repo | Destructive-path guard (`safety_remove_tree`) | Move/uninstall deletes (Pitfall 8). |
| `gamelib-i18n` | in repo | Fixed-text notification catalogue | Launch-failure dialogs and notifications. |

### Supporting
| Library | Version | Purpose | When to use |
|---------|---------|---------|-------------|
| `regex` | 1 (`default-features = false`, `std`, `perf`) | The six progress/marker regexes | Already a direct dependency of `gamelib-info`, `gamelib-humble`, `gamelib-shortcuts`, so no new lockfile name. [VERIFIED: `src-tauri/crates/*/Cargo.toml`] |
| `serde`, `serde_json`, `tokio`, `tokio-util` | as in `gamelib-launch` | Types, async, cancellation | Copy `gamelib-launch/Cargo.toml` feature sets. |
| `tempfile`, `gamelib-testutil` (`FakeHome`) | dev | Test fixtures | Tests build inside `FakeHome` (README 2b). |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| mtime/size poll with 500 ms debounce for `installed.json` | `notify` crate | `notify` is legitimate (OK) but a new lockfile name and a new native watcher per OS; the TS only needed "refresh 500 ms after the last write". Poll keeps the `gamelib-steampoll` precedent and needs no new dependency. Recommend the poll. |
| Parse `metadata/*.json` and `installed.json` directly | `legendary list --json` | Direct parse is what the TS does and what the goldens record (Claude's discretion, goldens decide). Keep direct. |

**Installation:** no new external crate. Add `src-tauri/crates/gamelib-legendary` (+ optional `-cli`), add it to the shell `Cargo.toml`, add names to `EXPECTED_LOCKFILE_CRATE_NAMES` in `src/backend/__tests__/cargoFeatures.test.ts` in the same commit, and add `-p gamelib-legendary` to the explicit list in `.github/workflows/rust-test.yml` (README section 8: workspace crates are not default members, so a plain `cargo test` silently skips them).

**Version verification:** no registry version applies (workspace crate). `regex` verdict below.

## Package Legitimacy Audit

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| regex | crates.io | since 2014-12 | ~27.9M/wk | github.com/rust-lang/regex | OK | Approved (already in the tree) |
| notify | crates.io | since 2014-12 | ~5.0M/wk | github.com/notify-rs/notify | OK | Not recommended (poll instead); legitimate if the planner chooses it |

[VERIFIED: `gsd-tools query package-legitimacy check --ecosystem crates regex notify`, this session]

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Parser surface (what the Rust code must read, and from which stream)

Verified against legendary 0.21.0 source (`legendary-gl/legendary` tag 0.21.0, files fetched this session) and the TS regexes in this repo. "Stream" is where legendary writes the text. The format line is the logging format `[%(name)s] %(levelname)s: %(message)s` [VERIFIED: `cli.py:54-55`].

| # | Dependency | TS source (verbatim pattern) | legendary source line (verbatim) | Stream | OS differences |
|---|-----------|------------------------------|----------------------------------|--------|----------------|
| P1 | Install/update/repair progress, four values accumulated across chunks | `games.ts`: `/ETA: (\d\d:\d\d:\d\d)/m`, `/Downloaded: (\S+.) MiB/m`, `/Download\t- (\S+.) MiB/m`, `/Disk\t- (\S+.) MiB/m` | `manager.py:762-770`: `f'= Progress: {perc:.02f}% ({processed_chunks}/{num_chunk_tasks}), '`, `f'Running for ...'`, `f'ETA: {hours:02d}:{minutes:02d}:{seconds:02d}'`; `f' - Downloaded: {total_dl / 1024 / 1024:.02f} MiB, '`; `f' + Download\t- {dl_speed / 1024 / 1024:.02f} MiB/s (raw) '`; `f' + Disk\t- {w_speed / 1024 / 1024:.02f} MiB/s (write) / '` | stderr (logger `[DLManager] INFO:`) | None (Python logging). The line also appears for repair. |
| P2 | Download size | `/Download size: ([\d.]+) MiB/` | `cli.py:1041`: `f'Download size: {analysis.dl_size / 1024 / 1024:.02f} MiB '` (install/update), `cli.py:2384` and `2556`: `f'Download size: {ares.dl_size / 1024 / 1024:.2f} MiB'` (EOS overlay, crossover) | stderr | None |
| P3 | Install info JSON | `JSON.parse(res.stdout)` then requires `info.manifest` (retry x3) | `legendary info <app> --json`; live offline: `{"game": null, "install": null, "manifest": null}` and stderr `[cli] INFO: Game not installed and offline mode enabled, cannot load manifest.` | stdout | None |
| P4 | Sign-in probe | `classifyLegendaryStatus`: markers `Stored credentials are no longer valid` and `HTTP request for login failed`; regex `/"account"\s*:\s*"(?!<not logged in>)[^"]+"/` | `core.py:269`: `'Stored credentials are no longer valid! Please login again.'`; `core.py:273`: `f'HTTP request for login failed: {e!r}, please try again later.'`; live `status --offline --json`: `{"account": "<not logged in>", "games_available": 0, "games_installed": 0, "egl_sync_enabled": false, "config_directory": "..."}` | stdout JSON, stderr markers | None |
| P5 | Version | `/"([\d.]*)".*"(.*)"$/m` | live: `legendary version "0.21.0", codename "Lowlife"` | stdout | None |
| P6 | Login failure on `auth` | `res.stderr.includes('ERROR: Logging in ')` | `core.py:166,178,208`: `f'Logging in failed with {e!r}, please try again.'` (logged as `[Core] ERROR: Logging in failed with ...`) | stderr | None |
| P7 | Launch login failure | `LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER = 'Login failed, cannot continue'`; also `EPIC_AUTH_FAILURE_MARKER = 'Stored credentials are no longer valid'`, `EPIC_NETWORK_FAILURE_MARKER = 'HTTP request for login failed'` | `cli.py:636`, `758`, `213`: `logger.error('Login failed, cannot continue!')` | stderr (first 16 000 chars: `LEGENDARY_LAUNCH_OUTPUT_CAP = 16_000`) | None |
| P8 | EOS overlay enabled | `data.includes('Overlay enabled')` then `data.includes('Yes')`, abort on first match | `cli.py:2293`: `logger.info(f'Overlay enabled: {"Yes" if overlay_enabled else "No"}')`, only reached when `os.name == 'nt'` or a prefix is given (`cli.py:2279`) | stderr | **Yes.** Windows queries the registry directly. Linux needs `--prefix` (`Using prefix "..."` line first). macOS with no prefix prints only `Installed version:`/`Installed path:` (or `No Legendary-managed installation found.`) and returns, so `isEnabled` is always false there and never aborts early. |
| P9 | Import errors | `res.stderr.match(/^.*ERROR:.*$/gm)?.join('')` appended to `error` | live: `[cli] ERROR: Specified path "/tmp/nope" does not exist!`, exit 0 | stderr | None |
| P10 | Memory retry | `res.stderr.includes('MemoryError:')` then re-run with `--max-shared-memory 5000` | Python traceback tail | stderr | None |
| P11 | Move progress (not legendary) | rsync `^\s+(\d+)`, `(\d+:\d{2}:\d{2})`, `(\d+)%`; robocopy `(\d+)(?:\.\d+)?%` | rsync / robocopy output | stdout/stderr of those tools | Windows robocopy vs unix rsync (GNU vs openrsync flag sets, `utils.ts:887-1030`) |
| P12 | On-disk JSON read by GameLib | `installed.json`, `assets.json` (`build_version` per platform), `metadata/<app>.json`, `user.json` (`account_id`, `displayName`), `overlay_install.json` (`version`, `install_path`), `overlay_version.json` (`data.buildVersion`), GameLib's own `third-party-installed.json` | `lgndry.py:120-123,223,457-475` (file names) | disk | Paths only |
| P13 | `list` stdout | ignored; the result is the on-disk side effect | n/a | n/a | n/a |

**Facts that govern parser design (all verified live or in source):**
- Everything printed through `logger.*` is on **stderr**, including the `Download size`, `Install size`, `= Progress:` and `Overlay enabled` lines. A parser that listens only to stdout sees nothing. [VERIFIED: live runs of the bundled binary showed all `[cli]`/`[Core]` lines on stderr and an empty stdout]
- **Exit code 0 with `[cli] ERROR:`** is normal: live `import`, `uninstall` and `move` against an unknown game/path all exited 0 with an ERROR line. `list`, `install` and `sync-saves` without credentials exited 1 with a Python traceback ending `ValueError: No saved credentials` and `[PYI-<pid>:ERROR] Failed to execute script 'cli' due to unhandled exception!`. [VERIFIED: live]
- A locale warning `[Core] WARNING: Getting locale failed: ValueError('not enough values to unpack (expected 2, got 1)'), falling back to using en-US.` is printed first on every run when `LANG` is unset (a Finder-launched macOS app is such a case). Parsers must ignore it and a capture must say which `LANG` it ran under. [VERIFIED: live]
- With no credentials, legendary does not print "not logged in" on `list`/`install`; it crashes. `status` and `info --offline` do not need credentials.
- legendary resolves its config directory from `LEGENDARY_CONFIG_PATH` (then `XDG_CONFIG_HOME/legendary`, then `~/.config/legendary`): `lgndry.py:26`: `if config_path := os.environ.get('LEGENDARY_CONFIG_PATH'):` and the TS sets `options.env.LEGENDARY_CONFIG_PATH = this.legendaryPaths.legendaryConfigPath` only `if (!process.env.SNAP)`. The path is `join(paths.appFolder, 'legendaryConfig', 'legendary')` (`constants.ts`; under Snap `join(env.XDG_CONFIG_HOME!, 'legendary')`). [VERIFIED: `library.ts` `runRunnerCommand`, `constants.ts`, `lgndry.py:26-31`]
- Progress cadence: the TS handler accumulates ETA, bytes, down speed and disk speed across chunks, takes the first match per chunk, emits only once all four are set, then resets. The percentage is `(downloaded + (total - currentDownloadSize)) / total` with `total` from `info.manifest.download_size` in MiB at two decimals. Keep the accumulation and first-match semantics exactly; the golden records the emitted sequence, not the regexes.

### OS differences that need a "synthetic, labelled" or CI row (D-05)

| Area | Windows | Linux | macOS |
|------|---------|-------|-------|
| `eos-overlay info` | registry query lines (`Overlay enabled:`, `Enabled Overlay path:`, `Found available Overlay installations in:`, `Enabled Vulkan layers:` / `No enabled Vulkan layers.`) | needs `--prefix`; `Using prefix "<path>"` then the same registry lines through wine | stops after `Installed version:`/`Installed path:` unless `--bottle`/prefix is given (GameLib never passes one) |
| `eos-overlay install` tail | `Finished downloading, setting up overlay...` then `Done.` or `Registry entries already exist. Done.` | `Overlay has been downloaded. Run "legendary eos-overlay enable -h" ...` | same as Linux |
| `uninstall` | runs the game's own uninstaller first (`os.name == 'nt' and igame.uninstaller and not args.skip_uninstaller`, `cli.py:1201`; line `Running uninstaller...`); GameLib passes `-y` and not `--skip-uninstaller` | none | none |
| `install` prerequisites | `_handle_postinstall(..., skip_prereqs=args.yes)` (`cli.py:1100`), so `-y` skips the prompt | `Automatic installation not available on Linux.` | same |
| `launch` | `subprocess.Popen(..., shell=os.name == 'nt')` (cmd.exe in the tree) | no shell | no shell; CrossOver flags only with `--crossover`, which GameLib does not pass |

Per D-05 the Windows and Linux fixtures are the Mac captures with paths rewritten. The lines above are the ones that cannot be derived that way and must be built from the source text and labelled `synthetic` in the fixture metadata (they are checked against real output in Phase 99).

## Architecture Patterns

### System Architecture Diagram

```
Renderer (unchanged events and payloads, D-14)
   |  invoke                                 ^ push: gameStatusUpdate, progressUpdate,
   v                                         | refreshLibrary, pushGameToLibrary
Shell native router (src-tauri/src/native_router.rs)         [Epic-only channels: owned natively]
   |                                                         [shared channels: TS dispatcher, see Open Q1]
   +--> legendary_dispatch.rs  (rpc_<op>, serde arg structs)
           |
           v
   gamelib-legendary (Tauri-free)
     ops: auth login/logout | library refresh/read | info | install/update/repair/move/import/uninstall
          | sync-saves | eos-overlay x8 | status | cleanup | egl-sync | launch-hook | version
     parsers (pure): progress, download-size, info-json, status-json, markers, eos-info, import-errors
     state: legendary-runtime (library, installed, allGames)  + StoreHost rows + installed.json poller
     seams: LoginWindowSeam (cookies, storage; shell implements)   Http (gamelib-info)   Emitter
           |                         |
           v                         v
   gamelib-launch                gamelib-store / gamelib-info / gamelib-safety / gamelib-i18n
     call_runner(ctx, RunnerCallArgs{ runner: legendary, env LEGENDARY_CONFIG_PATH, abort_id, spawn_class })
       -> gamelib-proc spawn (Helper: group / Job; Game: own session / Game Job)
            -> legendary binary (stderr: logging; stdout: --json)   -> game process (Popen, not waited)
   funnel (88.3) --- hooks.launch / sync_saves / force_uninstall --> impl ManagerHooks for Legendary (Rust)
                              others (gog, nile, sideload) --> SidecarManagerHooks (TS, until 92.1)

TS download manager (until 93) --typed shim--> legendary_install / legendary_update (progress -> in-sidecar
   progressUpdate-<app> events + renderer frames; abort id = app name)
```

### Recommended Project Structure
```
src-tauri/crates/gamelib-legendary/
├── src/
│   ├── lib.rs            # dispatch(op,args), OPS (sorted), CLI_ONLY_OPS, catch_unwind (README 2)
│   ├── ctx.rs            # LegendaryCtx: paths, StoreHost, Http, emitter, launch ctx, login seam
│   ├── command.rs        # LegendaryCommand + argv builder (port of commandToArgsArray, incl. `--` marker)
│   ├── parse/            # progress.rs, download_size.rs, info.rs, status.rs, markers.rs, eos_info.rs, errors.rs
│   ├── library/          # metadata.rs (loadFile), installed.rs, updates.rs, state.rs, third_party.rs
│   ├── auth.rs           # login, logout sequence (golden), user_info
│   ├── games.rs          # install, update, repair, move, import, uninstall, force_uninstall
│   ├── eos.rs            # overlay ops and per-game enable/disable
│   ├── launch.rs         # impl ManagerHooks for Legendary: launch_facts, launch, sync_saves, force_uninstall
│   ├── save_path.rs      # getDefaultLegendarySavePath
│   ├── watcher.rs        # installed.json poll + debounce, holds a Registrant
│   └── stores.rs         # the five store rows via StoreHost
└── tests/{fixtures/transcripts/, golden_*.rs}
src-tauri/src/legendary_dispatch.rs  # rpc_* handlers; LoginWindowSeam impl over rpc_humble_login_* (in-process)
```
Shared helpers that 92/92.1 will also call go in `gamelib-launch` (not here): wine-flags builder (`getWineFlags`/`isUmuSupported`), move-install (rsync/robocopy with `gamelib-safety` for the source delete), `download_file`.

### Pattern 1: Parsers first, over real captured chunks
**What:** Each parser is a pure function over `{stream, text}` chunks (the shape `golden/runner/cases.json` already uses: `{"stream": "stderr", "text": "..."}`), tested against committed, redacted real transcripts. Fixtures record the legendary version (`0.21.0`), the OS the capture ran on, the `LANG` it ran under, and whether the case is `real` or `synthetic`.
**When to use:** plans 1-4, before any op is ported.
**Example (the TS accumulate-then-emit rule, kept):**
```rust
// Port of onInstallOrUpdateOutput: first match per chunk, accumulate across chunks, emit when all four are set.
// Source for the semantics: src/backend/storeManagers/legendary/games.ts (read this session)
struct Tmp { eta: String, bytes: String, down: Option<f64>, disk: Option<f64> }
fn on_chunk(tmp: &mut Tmp, text: &str, total_mib: f64, current_dl_mib: Option<f64>) -> Option<Progress> { /* ... */ }
```

### Pattern 2: Ops as `call_runner` calls
`RunnerCallArgs` (read this session) already carries `command_parts`, `runner: {name: Legendary, bin, dir, log_prefix: "Legendary"}`, `env` (pairs, order kept), `abort_id`, `track_key`, `observe`, `skip_error_handler`, `spawn_class` (`Helper` default, `Game` for launch) and `log_targets`. Call it in process (`call_runner(ctx, args, host, sink)`), with an `OutputSink` that runs the parser. `app_name_index` already knows legendary's verbs (`launch`, `install`, `repair`, `update`). `observe: true` calls neither join nor dedupe, which is what the TS did for any call with `onOutput`.
- Output-triggered abort (EOS size probe, EOS `info`): the TS calls `deps.aborts.call(eosOverlayAppName)` from inside the output handler. In Rust the sink holds the abort token (or calls `run_abort(ctx, abort_id)`) on the first match. Parse by **line** across chunk boundaries, unlike the TS's per-chunk regex, but record a golden for the single-chunk case so parity is proven first.
- Binary resolution: `getLegendaryBin` honours `settings.altLegendaryBin`, else the arch-specific bundled binary (onedir: `public/bin/arm64/darwin/legendary/legendary`). Port as a function of `{settings, publicDir}`; do not hard-code the layout.

### Pattern 3: `ManagerHooks` per runner (D-16)
`SidecarManagerHooks` (`src-tauri/src/launch_dispatch.rs`) answers every runner through one channel. In 91 wrap it: `RunnerName::Legendary` goes to the Rust implementation in `gamelib-legendary::launch`, other runners keep the sidecar path. The legendary arm implements `launch_facts` (game info, settings, `is_native`, `verboseLogs`, global settings), `launch`, `sync_saves`, `force_uninstall`, `game_title`, and answers `set_presence`/`clear_presence` as `unavailable` (legendary defines none; `launchHooks.legendary` has `prepareLaunch`, `storeExpired`, `isOverlayEnabled` only). The TS `launchHooks.legendary.prepareLaunch` (= `legendarySetup`) runs after the prefix is created (`if (prefixUpdated) await hooks.prepareLaunch?.()` in `launchAdapters.ts`); in Rust that is a step between `prepare_wine_begin` and `prepare_wine_finish`, so `gamelib-launch::prepare` needs a store-setup callback slot for it.
`legendarySetup` contents to port (read this session): `reg add HKEY_CLASSES_ROOT\com.epicgames.launcher /f` through `runWineCommand`; Windows prerequisite exe from `info.manifest.prerequisites` (`join(install_path, prereq.path)` + `shlex.split(prereq.args)`); EA App installer args `EAX_LAUNCH_CLIENT=0 IGNORE_INSTALLED=1`; Ubisoft installer `/S`; on Linux only, enable the EOS overlay for the prefix when installed and not enabled.

### Pattern 4: Launch argv and env (goldens decide)
Port `LegendaryGame.launch` as a function over the existing Rust builders (`setup_env_vars`, `setup_wrapper_env_vars`, `known_fix_env`, `setup_wrappers`, `prepare_launch`, `prepare_wine_begin/finish`). Net argv facts (read this session): subcommand `launch`, app name (DLC app name when `launchArguments.type === 'dlc'`), `extraArguments` = `[launchArgumentArgs, launcherArgs].filter(Boolean).join(' ')` split with shlex, wine flags, `--skip-version-check`, `--language`, `--override-exe` (precedence: altExe launch option, then `gameSettings.targetExe`, then known-fix `exeOverride`), `--offline`, `--origin`/`--ubisoft`, and passthrough args last behind `--` (`gameArguments = [...knownFixLaunchArgs, ...args]`), emitted only when non-empty. `LEGENDARY_WRAPPER_EXE` is set when `USE_FAKE_EPIC_EXE` is truthy and the fake exe exists (`isWindows` uses the path, else copies into the prefix at `C:\windows\command\EpicGamesLauncher.exe`). `GAMEID` from `resolveLaunchUmuId` on Linux umu. `spawnClass: 'game'`. `getWineFlags` per wine type (`wine`/`toolkit`/`crossover` -> `--wine <bin>`, plus `--wrapper`; `proton` -> `--no-wine` and a `--wrapper` of `<wrap> "<bin>" waitforexitandrun` or the `umu-run` path). Launch-failure classification (`classifyLegendaryLaunchFailure`) is pure and ports with its `launchFailure.test.ts`.

### Pattern 5: Sign-in and sign-out
- **Sign-in** (D-11): `auth --code <code>` with abort id `'legendary-login'`, log prefix `'Logging in'`; failure if `stderr` contains `ERROR: Logging in `, or `error`/`abort`; success clears `expired` in `legendary_store/config`, calls `noteSignInSucceeded('legendary')`, then reads `user.json` for `{account_id, displayName, user: <os username>}`. `auth --code` is a credential: it must stay in `runner::redact`'s credential list. [VERIFIED: `user.ts` read this session; `redact.rs` exists]
- **Sign-out** (D-10 plus C2). Order, verbatim from `user.ts`: (1) `auth --delete` (abort id `'legendary-logout'`, prefix `'Logging out'`), errors logged not thrown; (2) `clearEpicStorage`: `seam.clearStorage(EPIC_LOGIN_ORIGIN, standardBrowserUserAgent)` where `EPIC_LOGIN_ORIGIN = 'https://www.epicgames.com/id/login?responseType=code'`, logs counts only; (3) `clearEpicCookies`: on macOS uses label `'epic-cookie-clear-no-window'` and opens no window, elsewhere opens a hidden window on `COOKIE_HANDLE_ORIGIN = 'https://gamelib.invalid/'` and closes it in `finally`; hosts `['epicgames.com', 'fortnite.com', 'unrealengine.com', 'twinmotion.com', 'metahuman.com']` each with before-census, clear, after-census; broken-host and all-empty fatality rules; then a post-clear verification sweep that fails closed on `UNSUPPORTED_OR_ERROR`/`UNDECIDABLE`; (4) credential cleanup always runs: `configStore.delete('userInfo')`, `clearCache('legendary')` (clears `installStore`, `libraryStore`, `gameInfoStore`, not `gamesOverrideStore`), `startLegendaryCleanup`, `legendaryConfigStore.delete('expired')`, `noteSignedOut('legendary')`; (5) rethrow the captured `clearEpicCookies` failure unless the CLI call aborted. The fatal step is `FATAL_WIPE_STEP = 'clearEpicCookies'`. Pin the call sequence and log text in a golden. The existing TS tests `epicCookieCensus.test.ts` (946 lines), `epicLogoutDomains.test.ts` (663), `user.test.ts` (559) and `expiryProbe.test.ts` (245) port as Rust tests; `classifyCookieRead` (in `login/loginWindowSeam.ts`, shared with Humble) needs a Rust twin or a shared home.
- **Seam in Rust:** `gamelib-legendary` defines `trait LoginWindowSeam { clear_storage, clear_cookies, cookies_for_domain, open, close }`. The shell implements it by calling the existing `rpc_humble_login_clear_storage`, `rpc_humble_login_clear_cookies`, `rpc_humble_login_cookies_for_domain` with an `AppHandle`, in process (they are `pub(crate)` in `src-tauri/src/login_window/`). The macOS arms require `existing_window.is_none() && epic_cookie_domain_matches(domain)`; `EPIC_COOKIE_DOMAINS` in `macos_cookies.rs` and the host list in the crate must stay in lockstep (the TS comment names this pairing: a domain in one and not the other is a silent half-fix). Put one constant in the shell and have the seam implementation pass it, or add a test that equates them.
- `devEpicCookieSweepRegistration` (`devSweepEpicCookieDomain`, dev-only, self-gated) mirrors `EPIC_COOKIE_CLEAR_NO_WINDOW_LABEL`. It is not reachable once the TS `user.ts` is gone only if it imports it; it copies the constant ("Verbatim copy"), so it keeps working. Flag, do not delete, unless 98's cutover decides (research open question 9).

### Pattern 6: Library state and stores
- Rust owns `legendary-runtime` (`allGames: Set`, `installedGames: Map`, `library: Map`) and the five store rows. Rows (verbatim from `storeTable.json`): `legendary_store/config` (kind `user-state`, family `account`, tsNames `["legendaryConfigStore"]`), `store_cache/legendary_library` (kind `user-state`, family `user-state`, chain `"store_cache/legendary_library"`, chainVersions value 3), `store_cache/legendary_install_info`, `store_cache/legendary_games_override`, `store_cache/legendary_gameinfo` (kind `cache`). TTLs: `gamesOverrideStore` is `60 * 24 * 7` (minutes, 7 days). Use `CacheView` in `gamelib-info` for TTL semantics.
- `loadFile` is the library mapping function (metadata -> `LegendaryGameInfo`). Port it field for field, including: skip `ue` namespace and categories `assets`/`asset-format`/`plugins`/`projects`, skip `mods`, skip Android/iOS-only, art selection (`DieselGameBox`/`OfferImageWide`, `DieselGameBoxTall`/`OfferImageTall`, `DieselStoreFrontTall`, `DieselGameBoxLogo`), `description ?? ''`, `thirdPartyManagedApp` from `ThirdPartyManagedApp` then `ThirdPartyManagedProvider`, `isEAManaged` for `['origin', 'the ea app']`, `isUbisoftManaged` for `'ubisoftconnect'`, `cloud_save_folder` from `CloudSaveFolder_MAC` on Mac installs, `formatEpicStoreUrl(title)`, `mac_arch` from the recorded mac arch.
- `refresh()` order: not logged in -> default result; `isEpicServiceOffline` -> `{stderr: 'Epic offline, unable to update game list', stdout: ''}`; `list --third-party` (abort id `'legendary-refresh'`); `refreshInstalled`; `loadAll`; write the library store; log `Game list updated, got <n> games & DLCs`.
- TS readers that stay until later phases need either a read-only mirror pushed by Rust (89 D-01 shape, sync readers stay sync) or an async shim. Open Question 1.

### Pattern 7: The `installed.json` watcher
Port the debounce as a bounded poll task: stat the path every ~1 s, on a changed `(mtime, len)` start or restart a 500 ms timer (`INSTALLED_JSON_REFRESH_DEBOUNCE_MS = 500`), then `refresh_installed()` and emit `refreshLibrary` with `'legendary'` only if the refresh did not fail. Not started when the file does not exist yet. Idempotent `start`, `stop` clears the pending timer. Holds a `gamelib_core::shutdown::global()` Registrant while a refresh is in flight and ends on the shutdown token; no unbounded work at boot. GameLib's own `save_path = null` write (C5) will trip it; that is the same as the TS.

### Pattern 8: Install and update through the D-12 shims
Typed shims `legendary_install` and `legendary_update` (each a schedule-test row deleted by 93) return `{status: 'done'|'error'|'abort', error?}`. They must preserve:
1. **In-sidecar `progressUpdate-<appName>` events.** `installStallWatchdog.ts` re-arms on `backendEvents` `progressUpdate-${appName}` payloads (it listens on `appRuntime.events`, not the renderer). Rust emitting only to the renderer would let the watchdog fire on a healthy install. The shim must re-emit each Rust progress frame into `appRuntime.events` (via `sendProgressUpdate`'s second line).
2. **Abort id = app name** (`abortId: this.appName`); the DM's `abort`/stop reaches `launch_runner_abort`.
3. **`MemoryError:` retry** with `--max-shared-memory 5000` (re-run, same log writer).
4. **Status frames** `gameStatusUpdate` `installing`/`updating` then `done`, and `refreshLibrary` after uninstall.
5. **Argv** exactly as in `games.ts`: install: `install <app> --platform <p> --base-path <path> --skip-dlcs -y` plus `--max-workers`, `--no-https`, and either `--install-tag=` + `--install-tag <tag>` per SDL tag or `--skip-sdl`; update: `update <app> -y --skip-sdl`; repair: `repair <app> -y --skip-sdl` (+ the two optional flags).
6. Third-party installs (`isEAManaged`, `isUbisoftManaged`): download the installer with `downloadFile`, run it on Windows only, record in `third-party-installed.json` (format `[[appName, platform], ...]`), no legendary call.
7. After a Mac install of a Mac build: `refreshInstalled`, then `checkInstalledMacArch` (fire-and-forget; applies `mac_arch` to both the map and the persisted library entry in place and pushes `pushGameToLibrary`).
Download size for the percentage comes from `legendary info --json` (`info.manifest.download_size`), cached 'as is' in `legendary_install_info` when `manifest` is present, retried up to three times.

### Pattern 9: EOS overlay
Eight channels: `getEosOverlayStatus`, `getLatestEosOverlayVersion`, `updateEosOverlayInfo`, `installEosOverlay`, `removeEosOverlay`, `enableEosOverlay`, `disableEosOverlay`, `isEosOverlayEnabled` (all invoke, all Epic-only, so native). App name `eosOverlayAppName = '98bc04bc842e4906993fd6d6644ffb8d'` (verbatim, `eos_overlay.ts`). Default install path `join(toolsPath, 'eos_overlay')`. Files read: `overlay_install.json` (`version`, `install_path`), `overlay_version.json` (`data.buildVersion`). `install`: status `installing`/`updating`; a first run **without `-y`** to read `Download size:` then abort; a second run with `-y` feeding the progress parser with the size in bytes; `done`. `remove(confirmed)` refuses unless `confirmed === true` literally (T-35-122). `enable`/`disable`/`isEnabled` pass `--prefix` only on Linux and only when the game's prefix (`pfx` appended for proton) contains `user.reg`; `getWinePrefixFolder` returns `null` off Linux, `false` when the prefix is invalid. Goldens: per-game enable/disable argv per OS, and the launch env with the overlay on; macOS install/update/remove are live (D-06). The macOS in-game overlay stays out (D-07).

**argv order is part of the golden.** The TS builds each command as an object and `commandToArgsArray` emits the per-subcommand positionals first, then every `-` key in **property insertion order**. For install that order is `--platform`, `--base-path`, `--skip-dlcs`, `-y`, then `--max-workers`, `--no-https`, then `--skip-sdl` (only when there is no SDL list). A Rust builder that sorts or re-orders flags will diverge from the recorded goldens. Record every command's argv from the TS before porting (D-13).

### Suggested slicing (order matters; the planner owns the final breakdown and any D-09 split)
1. **Gate and capture first.** `91-HUMAN-UAT.md` (D-08); capture + redaction harness; operator checkpoints (config copy, title pick, network-off steps) batched up front.
2. **Parsers** (P1-P10) over real and synthetic transcripts, plus legendary rows in the runner goldens. No behaviour change.
3. **TS goldens recorded** for argv/env/log/stream of every command, sign-in/out sequence, library mapping, EOS, launch (oracle isolated with `createFakeHomeProfile()`).
4. **Crate skeleton + CI wiring**, then `command.rs`, library state and stores, watcher.
5. **Read side**: library refresh, `getGameInfo`, install info, updates, overrides, SDL, version, status; native channels for the Epic-only set; the facade and mirror (OQ1) with their schedule rows.
6. **Write side**: install/update/repair/import/uninstall/move + shared move/download helpers in `gamelib-launch`; typed shims for the DM (Pattern 8).
7. **Sign-in/out** with the seam trait and its shell implementation.
8. **EOS overlay** (eight channels, per-game enable/disable goldens).
9. **Launch**: wine flags, `legendarySetup` slot, `ManagerHooks` arm, `launch`, `sync_saves`, `force_uninstall`, save-path; the `major_outage` delta.
10. **Deletion**: remove the TS, regenerate the IPC snapshot, amend schedule tests and 82-STATE-OWNERSHIP in the same commits, add `legendaryPortComplete.test.ts`, three-OS CI, then the signed-build UAT.

### Anti-Patterns to Avoid
- **Reading only stdout** for progress, size or markers. Everything is on stderr.
- **Exit code as success.** Check for `ERROR:` lines on commands that exit 0.
- **`rm -rf` or `remove_dir_all` for move/uninstall cleanup.** Use `gamelib-safety`; refuse on Unknown.
- **A hand-rolled kill or `PR_SET_PDEATHSIG`.** Only `gamelib-proc` (README 2c).
- **A new fs-watcher dependency for one 500 ms debounce.**
- **Mixing a fix into a port diff.** Quirks are copied and filed (D-15); see Pitfall 9.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Spawn, abort, tree kill, log redaction, `errorHandler` | a new `Command` wrapper | `gamelib_launch::runner::call_runner` | Owns Helper/Game spawn, Windows Job, redaction of `--code`, the 4 MiB result window, abort tables, PowerShell wrapper. |
| shlex split/join | `shlex` crate | `gamelib_launch::builders::wrappers::{split, join}` | The Rust `shlex` crate disagrees with npm shlex 2.1.2 on recorded vectors (`gamelib-launch/Cargo.toml` Pitfall 12 comment). |
| Env and wrapper builders, known-fix env | copying TS logic | `builders::{env, wrappers, known_fix_env}`, `prepare::{launch, wine_begin, wine_finish}` | Already goldened in 88.1; 91 calls them in process. |
| Epic service status | a second status check | `prepare::epic::epic_service_offline` | Already Rust; only the `major_outage` rule changes. |
| TTL caches, Epic web calls, umu id | direct file I/O / raw reqwest | `gamelib-info` `CacheView`, `Http` seam (with request-pinning `Replay`), `umu` | Same semantics as the TS `CacheStore`; replay-testable. |
| Deleting an install tree | `remove_dir_all` | `gamelib-safety` `safety_remove_tree` | Tri-state guard; symlinks unlinked; refuses on Unknown (README 2b). |
| Shortcuts on install/uninstall | re-implementing | `gamelib-shortcuts` (Phase 94 crate, via its shim until then) | Already Rust. |
| Redaction scan of fixtures | a new scanner | `backend/testUtils/humbleOracle/literalScan` + the `humbleFixtureRedaction.test.ts` shape | Same threat, same pattern (94 D-05). |
| Store file I/O | `std::fs` | `StoreHost` | Sole writer; byte-for-byte preserves unknown keys. |

**Key insight:** every hard part (spawn, kill, quoting, redaction, builders, status, stores, safety) exists. 91 is mostly orchestration plus parsers plus the seam, so risk sits in parity and routing, not in new mechanisms.

## State ownership flipped in 91 (not a rename phase; no Runtime State Inventory required)

| Row (82-STATE-OWNERSHIP) | Today | After 91 | Notes |
|--------------------------|-------|----------|-------|
| `legendaryConfigStore` (`legendary_store/config`) | SC mirror, RH disk | TS mirror deleted | `expired` is read by `signInProbe/verdict.ts` (`flagOver(stores.legendary.legendaryConfigStore, 'expired')`) and `launchHooks.legendary.storeExpired`. Both need a read path. |
| `legendary_library`, `legendary_install_info`, `legendary_games_override`, `legendary_gameinfo` | SC mirror, RH disk | TS mirrors deleted | `utils.clearCache` and `appshell/language.ts` call `.clear()` on three of them. |
| `legendary-runtime` (in-memory) | `createLegendaryRuntime()` in `bootstrap.ts` | Rust owner | Many TS readers (Open Q1). |
| `installed-json-watcher` | `installedJsonWatcher.ts` | Rust task | Boot step deleted from `bootstrap.ts`. |
| `legendary-installed-json` | ext | ext (see C5) | GameLib writes `save_path`. |
| `umu` shim row | scheduled "91 and 92" | legendary caller removed in 91 | Last callers (gog, nile) keep it until 92/92.1. |

The schedule tests that must change together with these rows: `src/backend/__tests__/storeMirrorSchedule.test.ts` (rows `legendaryConfigStore: 91`, `legendary_library: 91`, `legendary_install_info: 91`, `legendary_games_override: 91`, `legendary_gameinfo: 91`, and `CURRENT_PHASE`/deleted sets) and `engineWineShimSchedule.test.ts` (every caller list that names `storeManagers/legendary/games.ts` or `library.ts`: `COMPATIBILITY_LAYERS_IMPORTERS`, `ENGINE_TWIN_IMPORTERS`, `LAUNCH_UTILS_SHIM_IMPORTERS`, `KNOWN_FIX_SHIM_IMPORTERS`, `RUNNER_SHIM_IMPORTERS`, plus the builder-shim callers; the rows themselves stay until 92). A removed caller file makes the "callers" assertion fail, so amend the lists in the same commit as each deletion.

## Deletion inventory (SC4, D-20)

| Delete | Notes |
|--------|-------|
| `src/backend/storeManagers/legendary/**` (all 12 modules + `commands/` + `eos_overlay/`) and its 7 test files | Port behavioural tests to Rust; drop source-text gates (87 D-08). |
| `src/backend/sidecar/eosOverlayFlowRegistration.ts` (8 channels), `installedJsonWatcher.ts`, and the legendary lines of `bootstrap.ts` (`createLegendaryRuntime`, `'legendary-runtime'`, `'installed-json-watcher'` boot steps), `handlers.ts` registration | Plus their tests (`eosOverlayFlows.test.ts`, `installedJsonWatcher` tests). |
| Epic arms of `runnerAuthFlowRegistration.ts` (`getEpicGamesStatus`, `getUserInfo`, `isLoggedIn`, `login`, `logoutLegendary`) and `runnerMiscFlowRegistration.ts` (`getLegendaryVersion`, `egsSync`) | `syncSaves` and `getDefaultSavePath` stay (shared) and route legendary to the shim. |
| `gamedetails/dispatch.ts` Epic-only handlers: `getGameOverride`, `getGameSdl`, Epic arms of `getUserInfo`-style helpers | Shared ones stay behind the facade. |
| `legendary/stores.ts` row registrations and `registeredStores.json` entries | Move rows in `storeTable.json` if the table needs it; regenerate with `pnpm gen:ipc-contract`. |
| zod entries for every native channel in `common/types/ipc/channelSchemas.ts` and `common/types/ipc/eosOverlay.ts`, `legendary.ts` (keep the `legendaryFrontendMessagesArgs` push schema) | Regenerate `ipcSchemaSnapshot.json`; `pnpm check:ipc-contract`. |
| `launchAdapters.ts` interim glue for legendary only if no other runner uses it | Most of it serves gog/nile until 92. Do not delete. |
| `launchrust/*` shim callers in legendary files | The shim rows stay until 92. |
| **Keep:** `oauthLoginFlowRegistration.ts`, `oauthLoginCapture.ts`, `login/loginWindowSeam.ts` (Humble/GOG/Nile users), `launchFailure.ts` consumers none (delete), `thirdParty.ts` (port), `runnerLaunchArgv.ts` (nile still uses `nileLaunchCommandParts`; remove only `legendaryLaunchArgumentFields`). |

A `src/backend/__tests__/legendaryPortComplete.test.ts` modelled on `scannerPortComplete.test.ts` asserts the paths stay deleted, forbidden symbols are absent (comments stripped), the intended exemptions still exist, the shim rows exist with `deletedBy: 93`, and the walk saw a floor of files (README section 7).

## Common Pitfalls

### Pitfall 1: Parsers listen to stdout
**What goes wrong:** progress never parses, size probe never aborts, import errors vanish.
**Why:** legendary logs to stderr. **Avoid:** observe both streams; fixtures record the stream per chunk. **Warning sign:** a transcript fixture whose progress lines say `"stream": "stdout"` (the current synthetic case does).

### Pitfall 2: Trusting exit code 0
**What goes wrong:** `import`/`move`/`uninstall` report success while legendary printed `ERROR:`.
**Avoid:** keep the TS rule (`res.error = (res.error ?? '') + stderr.match(/^.*ERROR:.*$/gm).join('')` for import); decide per op whether an ERROR line without a non-zero exit is a failure and record it as a golden, not a guess. `uninstall` TS only checks `res.error`, so an unknown-game uninstall "succeeds" and flips install state: copy it, file a todo.

### Pitfall 3: A per-chunk regex splits across a pipe read
**What goes wrong:** the size line straddles two 64 KiB reads; the EOS probe never aborts and then prompts forever (stdin).
**Avoid:** line-buffer in the sink, but keep a golden for the TS single-chunk behaviour. With no `-y` legendary reaches `get_boolean_choice(prompt)` = `input(f'{prompt} [{yn}]: ')` (`legendary/utils/cli.py`), which blocks on stdin. Node's `spawn` left stdin open, so the TS probe waited for its abort. A Rust `ProcSpec` with `stdin: None` has **null stdin** (`gamelib-core/src/process.rs:55-67`: "`None`: stdin is null"), so `input()` raises `EOFError` and legendary exits 1 with a traceback right after printing `Download size:`. The probe's result is ignored (only the parsed size matters), so the outcome is the same, but the golden for this call will show `error` set and no `abort`. Do not "fix" it: record it.

### Pitfall 4: The stall watchdog starves
Covered in Pattern 8 item 1. The DM's `installStallWatchdog` reads in-sidecar events, so Rust-only progress frames make a healthy install look wedged. Test it with a shim test that feeds Rust frames and asserts the event fires.

### Pitfall 5: Sign-out regresses the cookie jar
Reordering `clearEpicStorage` after `clearEpicCookies`, or opening any window at the Epic login URL after the sweep, re-seeds Epic cookies (measured live in `epic-cookie-clear-read-divergence`). Keep the order, the sentinel label and the `finally` close on non-macOS. A zero from an unconfirmed read is never "clean".

### Pitfall 6: Windows path and quoting corners for legendary arguments
`powershell_command` doubles backslashes and wraps each part as `` "`"part`"" ``; `--wrapper` values contain quotes and spaces, `--base-path "C:\Games\Epic Games"` has a space, a trailing-backslash path doubles into `\\`. Add legendary rows (spaces, quotes in `--wrapper`, `--` marker followed by a `-`-leading game arg, a path ending in `\`) to `windows_quoting.rs` and the `runner` golden `cases.json`; they only run on `windows-latest`, so they must be in the CI-observed set before 91 closes (88.1 gap-closure 88.1-24 shows the shape: new cases observed on windows-latest). `legendary uninstall` on Windows can run the game's uninstaller (interactive GUI): record, do not suppress.

### Pitfall 7: Windows process tree
legendary install spawns multiprocessing workers; launch on Windows goes through `cmd.exe` (`shell=True`). A Helper's kill-on-close Job (README 2c) and the Game Job cover both. Do not special-case. The remaining known limit is "a descendant created before Job assignment is not in the Job" (`job.rs` doc), which the install and launch cases do not hit because legendary creates children after spawn.

### Pitfall 8: Destructive moves
`moveOnUnix` ends with `rm -rf <install_path>` after an rsync that reports `code === 0`; a hand-rolled port can delete a user's folder on a null or partial result. Use `gamelib-safety` with the install path as the only target, require exit 0 from rsync/robocopy, and keep the openrsync/GNU flag sets byte-identical (`--archive --compress --no-human-readable --remove-source-files --info=name,progress` GNU; `--archive --compress --remove-source-files --progress` openrsync; probe with `rsync --version` because `which rsync` is wrong on macOS 15+). The TS `moveOnWindows` has an inverted log condition and returns `status: 'done'` even on a non-zero robocopy exit; copy it (D-15) and file a todo. After a move, `changeGameInstallPath` runs `legendary move <app> <dirname(newPath)> --skip-move` (and mutates the in-memory game/installed entries first).

### Pitfall 9: Quirks to copy, each as a todo with `severity:`, `platform:`, `ready:`
`getDefaultLegendarySavePath` rewrites `installed.json` (C5); `uninstall` "succeeds" without checking an ERROR line; `moveOnWindows` log and result; `getGameInfo` returns an all-empty object with a logged error for an unknown game; the `GameOverride` fetch uses `https://heroic.legendary.gl/v1/version.json` and SDL `https://heroic.legendary.gl/v1/sdl/<app>.json` (third-party hosts, kept); the `installed.json` watcher's "does not exist yet" case; `removeInstalledGame` in `thirdParty.ts` splices index `-1` (removes the last entry) when the app is absent. Each gets a todo; todos need all three triage keys (CLAUDE.md Conventions row 1).

### Pitfall 10: Real-profile capture contaminates fixtures or the operator's config
Capture only against a scratch copy (0700 directory), pass it as `LEGENDARY_CONFIG_PATH`, set `HOME` to a fake profile except where a real-profile arm is named (D-18), set `LANG`, record `LEGENDARY_CONFIG_PATH`-relative paths only. `list` rewrites `assets.json` and `metadata/*.json`, and any command can refresh tokens into `user.json`; that is why the copy is scratch. Scrub before commit, and run the fixture redaction test with the operator's account name and email supplied through the environment at capture time only (Humble precedent).

### Pitfall 11: Boot and exit contract
No unbounded work at boot (the first library refresh must not block boot), the poll task and any in-flight install hold a Registrant, nothing lives past `ExitBudget::DEFAULT` (5 s total, 1.5 s for children). Spawns outside `gamelib-proc` and a hand-rolled kill are the two defects the conventions table names.

### Pitfall 12: Generic channels lose their legendary arm silently
`trayResolveRunner`, `getRunsForMeMap`, `checkGameUpdates`, `knownInstalls`, `recentGames` iterate `deps.managers.library` by runner. If `library.legendary` is removed rather than replaced, these skip Epic with no error (an own-property `hasOwnProperty` guard in `trayResolveRunner` makes it silent). Add a census test over every `libraryManagers[...]` site that fails when a runner key resolves to nothing.

## Code Examples

### What a real transcript looks like (live, bundled 0.21.0, scratch config, no account)
```
$ LEGENDARY_CONFIG_PATH=<scratch> legendary status --offline --json     # stdout:
{"account": "<not logged in>", "games_available": 0, "games_installed": 0, "egl_sync_enabled": false, "config_directory": "<scratch>"}
                                                                          # stderr:
[Core] WARNING: Getting locale failed: ValueError('not enough values to unpack (expected 2, got 1)'), falling back to using en-US.

$ legendary uninstall Foo -y        # exit 0, stderr:
[cli] ERROR: Game Foo not installed, cannot uninstall!

$ legendary list --third-party      # exit 1, stderr (no credentials):
[cli] INFO: Logging in...
Traceback (most recent call last):  ...  ValueError: No saved credentials
[PYI-46692:ERROR] Failed to execute script 'cli' due to unhandled exception!
```
These are real but contain scratch paths; the committed fixtures must rewrite paths and be labelled with version, OS, `LANG` and `real`.

### argv construction (port target; behaviour read from `commandToArgsArray`)
```typescript
// Source: src/backend/storeManagers/legendary/library.ts (commandToArgsArray), read this session
// subcommand first; per-subcommand positionals (install: app [--install-tag= then --install-tag <t> ...];
// launch: app + shlex.split(extraArguments); update/info/sync-saves/uninstall/repair: app;
// move: app newBasePath; eos-overlay: action; import: app dir); then every key starting with '-' whose value is
// truthy (true => bare flag, else flag + String(value)); then, for launch only, `--` + gameArguments.
```

### Typed result and shim shape (D-12)
```typescript
// 90 D-06 / 86 D-05 shape: one typed call per shim, a schedule row with deletedBy: 93.
interface LegendaryInstallResult { status: 'done' | 'error' | 'abort'; error?: string }
```

## State of the Art

| Old approach | Current approach | When changed | Impact |
|--------------|------------------|--------------|--------|
| TS `callRunner` + TS managers | Rust `call_runner` (88.2) + Rust managers | 88.2 / 91 | Managers call Rust in process; no `rustInvoke` hop for runner calls. |
| `fs.watch` + `setTimeout` on installed.json | Rust poll task with debounce | 91 | No native-watcher dependency. |
| Electron `dialog` for EOS confirm | Renderer confirm, `confirmed === true` gate | 35-26 | Keep the literal-`true` check. |
| legendary Heroic fork `0.20.x` | `legendary-gl/legendary` 0.21.0 | 2026-08-22 (`0034ad265`) | Output verified against 0.21.0 only. |

**Deprecated/outdated:** the `launchAdapters.ts` legendary glue (interim, "deleted with the managers' move out of TypeScript (91 and 92)") and the `ManagerHooks` sidecar arm for `legendary`.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | `user.json` holds access/refresh tokens, expiry stamps and a device identifier beyond `account_id` and `displayName`, so redaction must cover more than the two named keys. | Pitfall 10 | A token or device id could be committed in a fixture. Mitigate with the literal-scan test run against the operator's real values. |
| A2 | The Windows and Linux lines in the OS-difference table match real output on those platforms (derived from source, not run there). | OS differences | A parser keyed to a line that Windows words differently. Covered by D-05 labelling and Phase 99. |
| A3 | `call_runner` passes `ProcSpec.stdin = None` (null stdin) to runner children. The default is documented in `gamelib-core/src/process.rs`; I did not trace `call_runner`'s own `ProcSpec` construction line by line. | Pitfall 3 | If it pipes stdin instead, the un-`-y` EOS probe blocks until aborted (as in the TS); the abort-on-first-match still ends it. |
| A4 | A poll interval of about 1 s is fast enough for the "refresh 500 ms after the last write" behaviour the UI relies on (live-gate criterion 14). | Pattern 7 | A visible lag after an external install; adjust the interval. |
| A5 | The recommended resolution of Open Question 1 (native channels for Epic-only, one scheduled facade for shared channels) is acceptable to the user. | Summary, OQ1 | Re-plan if the user wants a different seam. |
| A6 | Phase 88.3 will have landed `launch` as a native channel before 91 starts (STATE shows 88.3 executing, plan 21 done). | Pattern 3 | 91's launch slice cannot start until 88.3's funnel is merged. |
| A7 | `legendary` handles SIGTERM to the group well enough that a Helper abort leaves a resumable install (the TS comment: "Could be removed if legendary handles SIGKILL and SIGTERM for us"). | Pattern 8 | Gate item 1's `kill -9` mid-install resumability is the live proof; tests cannot show it. |

## Open Questions

1. **How do runner-generic channels and TS consumers reach Rust-owned Epic?** (the planning risk)
   - Known: Epic-only channels are clear: `login`, `logoutLegendary`, `isLoggedIn`, `getUserInfo`, `getEpicGamesStatus`, `getLegendaryVersion`, `egsSync`, `getGameOverride`, `getGameSdl`, the eight EOS channels, and dev-only `devSweepEpicCookieDomain`. Shared channels with `runner` args, all still `owner: sidecar` in `ipcSchemaSnapshot.json`: `install`, `updateGame`, `uninstall`, `repair`, `moveInstall`, `importGame`, `changeInstallPath`, `getGameInfo`, `getExtraInfo`, `getInstallInfo`, `getLaunchOptions`, `getGameSettings`, `kill`, `launch`, `syncSaves`, `checkGameUpdates`, `refreshLibrary`. Sync/async TS consumers of `libraryManagers.legendary`: download queue (`downloadqueue.ts`, `downloadmanager/utils.ts`), `gamedetails/dispatch.ts` (about 15 sites), `utils/uninstaller.ts`, `utils/checkGameUpdates.ts`, `protocol.ts` (`loadGamesInAccount`, `refreshInstalled`), `save_sync.ts`, `humbleshortcuts/shortcuts.ts`, `macArch/recovery.ts`, `safety/knownInstalls.ts`, `appShellFlowRegistration` tray, `signInProbe/{runnerProbes,pass,verdict}.ts`, `gamedetails/dispatch.ts` `getUserInfo`, `appshell/language.ts`, `utils.clearCache`/`startLegendaryCleanup`.
   - Unclear: D-12 ("every other legendary channel becomes a native Rust handler, no sidecar fallback") cannot literally hold for a channel GOG still serves, and SC4 says the legendary TS is deleted.
   - Recommendation (A5): (a) Epic-only channels become native channels (zod entries deleted, snapshot regenerated). (b) Shared channels keep their TS dispatcher, which routes `runner === 'legendary'` through one small facade module outside `storeManagers/legendary/` (for example `src/backend/legendaryRust/`) implementing `LibraryManager`/`Game` over typed shims plus a Rust-pushed read-only mirror for sync readers (89 D-01 shape, 86 D-05 shims). Every facade member and the mirror are schedule-test rows with `deletedBy` set to the phase that ports its last caller (93 for the DM, 92.1 when the generic dispatchers go, 98 for the rest). (c) `legendaryPortComplete.test.ts` asserts the facade is the only TS that mentions the runner binary. Ask the user to confirm before the plan locks, because it changes the shape of every wave.

2. **How does the hook `launch` find `is_native`, settings and `verboseLogs` in Rust?** `launch_facts` today is answered from `game.getGameInfo()`/`getSettings()`/per-game config, which are in TS. Whether the Rust legendary arm reads the settings stores directly (`settings/game` through `StoreHost`, as `launch_facts` consumers already see them) or asks the existing hook for facts. Recommendation: read through `StoreHost` and `library state` in Rust; keep the `launch_facts` TS answer for the other runners.

3. **Where does `classifyCookieRead` live?** It is shared with Humble (`login/loginWindowSeam.ts`). Recommendation: a small Rust module in `gamelib-legendary` first, extracted to `gamelib-core` only when Humble/GOG need it; a Rust test pins the verdict table against the TS vectors.

4. **Should 91 split (D-09)?** About 30+ plans is likely. If the planner splits, the natural seam is after the EOS overlay and library read side (91) and before launch hooks, save sync and deletion (91.1), with the gate at the end of the last sub-phase. The planner decides and the user approves.

5. **Windows `uninstall` and the game's own uninstaller.** Real behaviour (interactive GUI) cannot be captured on macOS. Mark synthetic, check in Phase 99.

6. **`devEpicCookieSweepRegistration`.** Keep (it carries its own copy of the label); revisit in 98.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Bundled legendary (macOS arm64) | transcripts, golden harness | yes | 0.21.0 "Lowlife" (runs offline in a scratch config) | none needed |
| Bundled legendary (win32 x64, linux x64) | OS lines | present as files, not runnable here | same tag | labelled synthetic (D-05), Phase 99 |
| Operator's signed-in `legendaryConfig` | D-01/D-02 captures | operator-held | n/a | none; blocking-human checkpoint |
| Operator-picked small free Epic title | install/update/repair/move/import transcripts | operator-held | n/a | none; checkpoint |
| Node / pnpm | jest, gen scripts | yes | 22.23.4 / 10.28.0 | n/a |
| Rust toolchain | crate build/tests | yes | cargo/rustc 1.99.1 | n/a |
| Network off for one command | network-down capture | operator action | n/a | synthetic, labelled (D-04) |
| `windows-latest` CI | quoting, `kill_game_tree`, goldens | CI only | n/a | none for Windows proof |
| CrossOver | gate launch of a Windows title (D-08) | operator machine | n/a | n/a |

**Missing dependencies with no fallback:** the operator's config and title choices for the live captures and the gate (blocking-human checkpoints; the overnight-run memory says to pre-ask them up front).
**Missing with fallback:** real Windows/Linux transcripts (synthetic, labelled, Phase 99).

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Jest (TS, `pnpm test` = `jest`) and `cargo test` per crate |
| Config file | `jest.config.*` (existing); `src-tauri/crates/<crate>/Cargo.toml` |
| Quick run command | `cargo test -p gamelib-legendary` and `npx jest <path>` (paths scoped) |
| Full suite command | the explicit `-p` list in `rust-test.yml` plus `pnpm test:ci`, `pnpm check:ipc-contract`, `pnpm find-deadcode`, `pnpm planning-gates` |

### Phase Requirements -> Test Map
| Req / SC | Behavior | Test Type | Automated Command | File Exists? |
|----------|----------|-----------|-------------------|-------------|
| SC3 / P1-P2 | progress and size parsers over real transcripts, accumulate-then-emit sequence | unit + golden | `cargo test -p gamelib-legendary --test golden_progress` | Wave 0 |
| SC3 / P3-P7 | info/status JSON, markers, version, auth failure, launch-failure classification | unit + golden | `cargo test -p gamelib-legendary parse::` | Wave 0 |
| SC3 / P8-P10 | EOS info, import errors, MemoryError | unit | `cargo test -p gamelib-legendary parse::eos` | Wave 0 |
| SC3 / D-03 | no identifier from the capture machine in any committed fixture; floor on file count | jest | `npx jest src/backend/__tests__/legendaryFixtureRedaction.test.ts` | Wave 0 (model: `humbleFixtureRedaction.test.ts`) |
| SC1 | install/update/repair/move/import/uninstall argv, env, log line, streamed sequence | golden (recorded from TS first, D-13) | `cargo test -p gamelib-legendary --test golden_games` | Wave 0 |
| SC1 | sign-in argv and failure paths; library mapping (`loadFile`) from metadata; refresh order | golden | `cargo test -p gamelib-legendary --test golden_library` | Wave 0 |
| SC1 / D-10 | sign-out call sequence and log lines | golden + ported tests | `cargo test -p gamelib-legendary --test golden_logout` | Wave 0 |
| SC2 / D-06 | EOS argv per OS (enable/disable per prefix, `confirmed === true`), launch argv and env with overlay | golden | `cargo test -p gamelib-legendary --test golden_eos` | Wave 0 |
| SC2 | legendary launch argv/env/log/stream (Mac native and wine/crossover/proton, umu, fake epic exe) | golden | `cargo test -p gamelib-legendary --test golden_launch` | Wave 0 |
| folded todo | `major_outage` rule and delta | golden delta | `cargo test -p gamelib-launch --test golden_runner epic_status` (existing target) | exists; add delta |
| D-12 | shims exist, deletedBy 93, stall-watchdog events fire | jest | `npx jest src/backend/__tests__/legendaryShimSchedule.test.ts` | Wave 0 |
| SC4 | TS and registrations deleted, exemptions kept | jest | `npx jest src/backend/__tests__/legendaryPortComplete.test.ts` | Wave 0 |
| Convention 4 | spawn via `gamelib-proc`, Registrant held, exit within budget | cargo | `cargo test -p gamelib-proc` (mechanism) + review | exists |
| Windows | legendary rows in the quoting table; orphan harness | cargo (windows-only) | `cargo test -p gamelib-launch --features harness --test windows_quoting` (CI) | add rows |
| Gate | live upgrade/install/launch/uninstall/update/sign-out/EOS | manual UAT | `91-HUMAN-UAT.md` (written before coding, D-08) | Wave 0 |

### Sampling Rate
- **Per task commit:** the crate's quick command plus any scoped jest file the task touched.
- **Per wave merge:** all `-p gamelib-legendary -p gamelib-launch` tests, `pnpm check:ipc-contract`, the schedule tests.
- **Phase gate:** the full CI matrix green on three OSes, then the signed-build UAT, before `/gsd-verify-work`.

### Wave 0 Gaps
- [ ] `91-HUMAN-UAT.md` written before coding (UAT item shape: `### N.` at column 0, `expected:` inline, `result:` opening with a status word)
- [ ] `gamelib-legendary` crate skeleton, `Cargo.lock` names in `cargoFeatures.test.ts`, `-p` entry in `rust-test.yml`
- [ ] TS oracle harness for legendary goldens (model: `launchOracle/`, `runnerTrace`), isolated with `createFakeHomeProfile()` (D-18 two-profile rule), with the Phase 82 D-05 vacuous-pass guards (census floor)
- [ ] Capture tooling: scratch-config copier (0700), `LEGENDARY_CONFIG_PATH`, `LANG`, redaction script, `legendaryFixtureRedaction.test.ts`
- [ ] Legendary rows in `golden/runner/cases.json` and `windows_quoting.rs`

## Security Domain

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | yes | `auth --code` stays credential-redacted in every log (`runner::redact`); `login` rejects a non-string or empty payload before spawning (T-34.5-21/22). |
| V3 Session Management | yes | Sign-out wipe order, fail-closed post-clear verification, credential cleanup that never skips (T-34.5-19, T-35-39); expiry flag cleared on both sign-in and sign-out. |
| V4 Access Control | partial | `removeEosOverlay` needs literal `confirmed === true` (T-35-122); destructive deletes through `gamelib-safety`. |
| V5 Input Validation | yes | `#[serde(deny_unknown_fields, rename_all = "camelCase")]` arg structs (83 D-07); app name and path validation (the TS used `LegendaryAppName`, `Path`, `ValidWinePrefix`, `NonEmptyString`, `PositiveInteger` zod brands); passthrough game args only behind `--`; known-fix `launchArgs` and `exeOverride` are remote-reachable data and keep their channel. |
| V6 Cryptography | no | No new crypto; no new Keychain prompt (85 D-06). |
| V8 Data Protection | yes | Scratch copies are 0700; fixtures scrubbed and scanned; general log lines fixed text (no tokens, titles, paths). |
| V12 Files | yes | Move/uninstall source deletion only on exit 0 and through the guard; symlinks unlinked, never followed. |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Argument injection through a `gamelib://launch?arg=` deep link or a known-fix `launchArgs` | Elevation of Privilege | `--` marker before passthrough args; keep the `legendaryLaunchArgumentFields` tests as Rust vectors. |
| Token or account id in a committed fixture or log | Information Disclosure | Redaction at capture, the literal-scan test, `redact.rs`, fixed-text log lines. |
| Re-seeded Epic cookies after sign-out | Information Disclosure | Order and census as in Pattern 5. |
| Partial transfer then source delete | Tampering | `=== 0` (exit code) gate and `gamelib-safety`. |
| Unbounded legendary output in memory | Denial of Service | `call_runner` keeps the last 4 MiB; launch classification keeps 16 000 chars. |
| Spawned legendary survives GameLib | Denial of Service / EoP | `SpawnClass::Helper` plus Registrant; reaper handles SIGKILL. |

## Sources

### Primary (HIGH confidence)
- Repo files read this session: all of `src/backend/storeManagers/legendary/{games,library,user,setup,thirdParty,stores,constants,legendaryRuntime,launchFailure}.ts`, `commands/*`, `eos_overlay/eos_overlay.ts`; `sidecar/{eosOverlayFlowRegistration,installedJsonWatcher,oauthLoginFlowRegistration}.ts`, parts of `installFlowRegistration`, `runnerAuthFlowRegistration`, `runnerMiscFlowRegistration`, `appShellFlowRegistration`; `save_sync.ts`; `utils.ts` (clearCache, startLegendaryCleanup, moveOn*, getLegendaryBin); `launchAdapters.ts`; `launchrust/funnelHooks.ts`; `signInProbe/{runnerProbes,classify}.ts`; `common/types/legendary.ts`, `ipc/storeTable.json`, `ipc/ipcSchemaSnapshot.json`.
- Rust: `gamelib-launch/src/{lib,ctx,hooks}.rs`, `runner/{mod,call_runner}.rs`, `prepare/epic.rs`, `game/end.rs`, `src-tauri/src/{launch_dispatch,native_router,native_handlers}.rs`, `login_window/*`, `crates/README.md`.
- Planning: 91-CONTEXT, 82-STATE-OWNERSHIP, 89/90/92 CONTEXT (shim and mirror shapes), `engineWineShimSchedule.test.ts`, `storeMirrorSchedule.test.ts`, `humbleFixtureRedaction.test.ts`.
- legendary 0.21.0 source (`github.com/legendary-gl/legendary` tag 0.21.0): `legendary/cli.py`, `legendary/core.py`, `legendary/downloader/mp/manager.py`, `legendary/lfs/lgndry.py`, fetched with curl this session.
- Live runs of the bundled `public/bin/arm64/darwin/legendary/legendary` 0.21.0 in a scratch config (no account).

### Secondary (MEDIUM confidence)
- `gsd-tools query package-legitimacy check` for `regex` and `notify`.

### Tertiary (LOW confidence)
- None used as authority. Windows and Linux output lines are derived from source only (A2).

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH. All components exist in-tree; no new external crate.
- Architecture: MEDIUM. The crate and op design follows 88.x precedent; the shared-channel seam (OQ1) is unresolved.
- Parsers and formats: HIGH for the macOS/stderr/exit-code facts (verified live), MEDIUM for Windows/Linux lines (source only).
- Pitfalls: HIGH; most come from reading the TS and legendary source.

**Research date:** 2026-11-29
**Valid until:** 2026-12-29 (stable pins; revalidate if `meta/releaseTags.ts` moves legendary past 0.21.0, or 88.3 lands changes to `ManagerHooks`).
