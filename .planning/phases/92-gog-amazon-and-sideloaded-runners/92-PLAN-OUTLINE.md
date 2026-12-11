# Phase 92: GOG runner (Rust side) - Plan Outline

**Mode:** standard, chunked (outline only; no PLAN.md written yet)
**Scope:** 92 only, per D-20: the GOG runner in Rust over the bundled gogdl and comet, proven by goldens recorded
from the TS and by three-OS CI, **with the GOG TypeScript still deployed**. Shell wiring, native channels, the TS
mirror, the DM shims and every deletion are 92.1. Amazon, sideload, `storeManagerCommon`, the `ManagerHooks` channel,
the generic sign-in probe and the one operator gate are 92.2.
**Requirement:** STO-02 (every plan). STO-02's traceability row stays `Pending` until the 92.2 gate passes.
**Plan count:** 26 (as planned 2026-12-11; wave map and rows 92-20/21/23 amended after planning, see plan files; 92-24 split at plan check into 92-24, launch, and 92-26, hooks) (D-20 estimated about 22. The extra three are auth, library and background work each split in two
to stay inside the ~17 KB / 2-3 task budget.)

## Plans

| Plan ID | Objective | Wave | Depends On | Requirements |
|---|---|---|---|---|
| 92-01 | **Gate contract.** Write `.planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md` before any 92 code (D-02, SC3). Eight items in the UAT shape (`### N.` at column 0, inline `expected:`, `result: pending`): (1) upgrade survival plus `kill -9` mid-install resume, (2) GOG install, launch and uninstall (one native macOS title, one Windows title on CrossOver, D-07), (3) update, repair, move and import, including the Racine and Bloody Hell state (D-09), (4) the cloud-save round trip and the shown save path (D-04), (5) sign-out then sign-in, (6) Amazon (D-06), (7) sideload, (8) no Discord toggle (D-08). Each item names the log line that proves the Rust path ran. The file also holds a Structural Reachability Review (91-01 shape). Fix the stale 92.1 gate references in `92-VALIDATION.md` (they become 92.2, items 1-5 and 8). Docs only. **Tracer:** item 1 fully written (heading, expected, result, proof line, reachability row). | 1 | — | STO-02 |
| 92-02 | **Re-schedule for the split.** **Tracer** (its own commit, first): `humbleShortcutsShimSchedule`, `infoShimSchedule` (its integer-only rule) and `launchPortComplete` (`INTERIM_GLUE_DELETED_BY`, `LAUNCH_GLUE_DELETED_BY`, `KNOWN_FIX_DELETED_BY`) read allowed phases from the ROADMAP `### Phase N.M:` headings (engineWine's `allowedDeletedBy`). A self-test proves 92.1 and 92.2 pass and 92.5 fails. **Then one commit** that retargets, per Notes (b): all 54 `deletedBy: 92` literals (51 live rows and 3 self-test fixtures), the 16 `storeMirrorSchedule.test.ts` cells at 92, the matching `82-STATE-OWNERSHIP.md` amendment (91.2-29 shape; gog-runtime presence note per D-08 and RESEARCH Headline 10; `sign-in-probe-state` `*` to 92.2; the umu row to 92.2), and the source prose that names 92 as a retargeted row's deleting phase. Gate: the count of `deletedBy: 92` drops from 54 to 0, and every schedule test is green. | 2 | 92-01 | STO-02 |
| 92-03 | **`gamelib-gog` + `gamelib-gog-cli` scaffold** in the `gamelib-legendary` shape: Tauri-free, no `keyring`, no environment reads, and no `shlex` crate (use the npm-faithful lexer in `gamelib-launch`). Contents: per-module op slices (`auth`, `library`, `boot`, `game`, `setup`, `saves`, `launch`, `presence`) that `lib.rs` merges, so later plans never edit `lib.rs`; every 92 op goes in `CLI_ONLY_OPS`; `dispatch`, `guarded` (registrant plus shutdown token, `CatchUnwind`), `dispatch_sync` and `TEST_OPS`; `GogCtx` with `GogPaths::derive` and `Platform`, and every port slot declared once (runner, `Http`, `LoginWindow`, `EngineUi` emitter, `Dialogs`, known-installs input, clock); the full dependency set declared once, so parallel plans never edit `Cargo.toml`; the transcript-replaying `gamelib-gog-stub` (`harness` feature); `testing.rs` golden helpers; `tests/scaffold.rs`. **Tracer:** `gog_test_echo` runs CLI → `dispatch` → `guarded` → JSON on stdout. **Last task:** the `rust-test.yml` step name and `-p` list, together with every `rustTestWorkflow.test.ts` pin, in one commit. | 2 | 92-01 | STO-02 |
| 92-04 | **Small W1 items.** **Tracer:** `src/backend/__tests__/discordPresenceAbsent.test.ts` (SC2, D-08). It fails on: a Discord dependency in `package.json` or any `Cargo.toml`; `DiscordRPC` or `discordPresence` under `src/frontend`; the key in the en catalogue or the settings schema; a `discord-rpc` or `@xhayper` import under `src/` or `src-tauri/`. The allow-list is measured at HEAD, after quick 261206-ta1 dropped the key: only recorded corpus and golden fixtures are allowed. It has planted-violation self-tests, and its header records the 2026-11-17 operator decision (REQUIREMENTS Out of Scope). **Then:** make `gamelib-launch` `powershell_literal` `pub` (one five-quote-doubling implementation; `golden_runner` unchanged). **Then:** confirm D-10 is already at HEAD (quick 261204-l6v, 261204-nne, 261205-8rk; the delta `auth-sanitizers-redact-at-any-depth-and-add-no-key`; the todo is in `completed/`). Verify only, no code. | 2 | 92-01 | STO-02 |
| 92-05 | **D-05 capture arm, read-only half.** `meta/captureGogTranscripts.ts` and `meta/gogRedact.ts` work on scratch copies of the operator's `gog_store` under `createFakeHomeProfile()`, register every capture, and redact in memory (the named real-profile arm, D-18). Add `gogFixtureRedaction.test.ts`, a `leak-hashes.json` floor, and redacted real transcripts with the gogdl version and `source` in `meta.json`: `--version`, credential refresh `auth`, `info`, `import` of a scratch folder, network-down (network off for that command only), and expired login (a copy with a corrupted token). Add Windows and Linux twins with the paths rewritten, plus redacted real HTTP exchanges for the library endpoints (GET only). **Tracer:** `gogdl --version` captured → redacted → committed → leak test green → `gamelib-gog-stub` replays it. | 3 | 92-03 | STO-02 |
| 92-06 | **GOG TS oracle harness.** `src/backend/testUtils/gogOracle/{harness,scriptedRunner,scriptedHttp}.ts`: a fresh `createFakeHomeProfile()` per case, `TZ=UTC`, a pinned clock, scripted `requestRustInvoke` runner replies, scripted HTTP and login window, and `GAMELIB_WRITE_GOG_GOLDEN=1` write mode. Family helpers live in each family's oracle file, so W4 and W5 plans never edit `harness.ts`. Add `golden/runner`: argv, env and the redacted log line per gogdl command and platform (88 D-14), with a `MANIFEST.json` floor. **Tracer:** one `gogdl info` argv case is recorded, and a re-run is byte-identical. | 3 | 92-03 | STO-02 |
| 92-07 | **D-05 / D-03 capture arm, state-changing half,** into a scratch install folder from scratch copies. On the operator's capture title: install (with a resume after an interrupt), update (older build to current), repair, uninstall. On the operator's throwaway title: save-sync download **and** upload against a scratch save folder. The upload writes that title's real cloud, which D-03 authorises. Also capture the `Launch command:` line and a comet start/quit if the title allows (otherwise labelled synthetic). Add Windows and Linux path twins and raise the leak-test floor. **Tracer:** one `download` transcript captured, redacted, leak-tested and replayed by the stub. | 4 | 92-05 | STO-02 |
| 92-08 | **TS oracle `golden/auth`.** Record from the TS over the real transcripts: sign-in (`auth --code`; the code never appears in a log, event or answer; an empty code fails without a runner call), the credentials TTL cache and single-flight (joiners get no output), the probe verdict (`healthy`/`expired`/`unknown`, the epoch), user details, and the sign-out order (auth.json, storage, the macOS cookie census, credential cleanup on every path). **Tracer:** one sign-in case recorded over the real auth transcript. | 4 | 92-05, 92-06 | STO-02 |
| 92-09 | **TS oracle `golden/library`.** Refresh: a single pass; the three D-11 cases (`race`, `mid-batch clear`, `joined refresh`) recorded as parity; the cache kept when every request fails. The installed overlay: a numeric-looking id, the `folder_name: ''` Windows titles, and a missing install folder (the D-09 premise). Also install info, updates, builds and branches, private-branch passwords, game-info reads (`isNative`, launch options, `getExecutable`, `getProductApi`), Linux installer languages, the offline-installer change check, extra info, and boot init (missing-manifest restore, redist check, mac-arch sweep). **Tracer:** one refresh over recorded HTTP → library plus overlay recorded. | 4 | 92-05, 92-06 | STO-02 |
| 92-10 | **TS oracle `golden/launch` + `golden/hooks`.** The gogdl launch argv: exe precedence altExe > `targetExe` > known-fix `exeOverride`, known-fix `--` args dropped, the Cyberpunk REDmod id swap. Also wine flags, launch facts and title, and comet: start, the three skip rules, kill at game end, and token-substring redaction. Also REDmod list, config and deploy, a setup-required launch, and the TS `answerFunnelHook` replies for gog (launch, launch_facts, game_title, sync_saves, force_uninstall, set/clear presence, update_gog_playtime). **Tracer:** one native-mac launch argv case. | 4 | 92-06 | STO-02 |
| 92-11 | **TS oracle `golden/parsers` + `golden/install` + elevation vectors.** gogdl progress over the real transcripts at four fragmentations, plus CRLF and platform rewrites (`tmpProgress` accumulator, `createGogResumeBaselines`). The install, update, repair, move, import and uninstall flows, including the keep-saves plan, guarded removal, the `folder_name: ''` error, the setup-failure withdrawal and the redist queue element. The `windowsElevation.test.ts` and `setupElevation.win32.test.ts` vectors extracted to JSON. **Tracer:** one real download transcript through the TS parser at one fragmentation. | 5 | 92-06, 92-07 | STO-02 |
| 92-12 | **TS oracle `golden/saves` + `golden/presence_playtime`.** `getDefaultGogSavePaths` per platform: native, Wine prefix, a failed win32 Documents lookup leaves the location out, an unknown variable is inserted literally with a warning. The save-sync loop and its timestamp writes (stdout trimmed and stored even on error; the refused and CONFLICT cases synthetic and labelled, D-03). Presence: set, keep-alive, DELETE, `disableGOGPresence`. Playtime: post, persisted queue, drain. Achievements: fetch and per-app clear. **Tracer:** one native save-path case. | 5 | 92-06, 92-07 | STO-02 |
| 92-13 | **Rust argv builders and parsers.** `command.rs` (typed `GogdlCommand::to_argv`, `ArgvRefusal`) and `parse/`: the progress accumulator and resume baselines, the auth, import and info JSON, the save-sync timestamp and the launch line. JS semantics; `[0-9]`, never `\d`; the source-scan guard. Replays `golden/runner` argv and `golden/parsers` over every real transcript, printing `compared N floor N`. **Tracer:** one real download transcript → Rust progress frames equal to the TS golden. | 6 | 92-03, 92-06, 92-11 | STO-02 |
| 92-14 | **Rust runner seam, binaries, `Http` and stores.** `run_gogdl` over `call_runner`: `--auth-config-path`, `GOGDL_CONFIG_PATH`, and `LogSanitizer::GogAuth` (D-10 parity). `SpawnClass::Helper` for auth, info, download, save-sync and redist; `Game` for launch. gogdl and comet through `resolve_runner_bin`; `GogRunner` and `CallRunnerSeam`. The `Http` port in the `gamelib-humble` shape (`Replay` under `testing`; no URL, token, header or body in any error). `stores.rs`: `CacheParams` with each lifespan read from the TS, and `gog_store` through `StoreHost`. Plus `shutdown_stub.rs` and `idle_bound.rs`. **Tracer:** a `gog_version` op from the CLI runs the stub gogdl through `call_runner` end to end. | 7 | 92-13 | STO-02 |
| 92-15 | **Rust credentials, probe and user details.** A TTL cache and single-flight on `tokio::sync` that holds a registrant while in flight. A parse failure of `auth` stdout logs the length only. The `gog_probe_session` resolver op answers `{credentialsPresent, verdict}`, with the sign-in epoch. Plus user-details read and refresh, and the `golden/auth` replay for these cases. **Tracer:** two concurrent `gog_credentials` calls → one stub run, both answered. | 8 | 92-14, 92-08 | STO-02 |
| 92-16 | **Rust setup, redist and Windows elevation.** `elevation.rs` over the now-`pub` `powershell_literal`: `toWindowsArgument` (conditional wrap), `toPowerShellPathLiteral`, `startProcessStatement`, `batchStatement` (30_000), `-EncodedCommand` and the retry loop, checked against the extracted vectors. `setup.rs`: Windows and Wine-hosted setup through the engine step, the failure withdrawal, and the retry question through `Dialogs`. `redist.rs`: the manifest, the redist run and a queue-element op. The `golden/install` setup and redist cases. **Tracer:** one elevation vector end to end through the batched, encoded form. | 8 | 92-14, 92-04, 92-11 | STO-02 |
| 92-17 | **Rust sign-in, sign-out and the sign-in frame.** `gog_login`. `gog_logout` in the legendary order: auth.json delete, then storage, then the macOS cookie wipe through the `LoginWindow` port (the only fatal step), credential cleanup on every path, a `gog-logout` registrant with a token check at each step, and `Cancelled`. The `gogSignInChanged` one-way frame builder (`signedIn`/`signedOut`/`verdict`). This completes the `golden/auth` replay. **Tracer:** `gog_login` code → stub `auth` → auth.json written → frame built. | 9 | 92-15 | STO-02 |
| 92-18 | **Rust library core + D-09.** Refresh is single-flight: one in flight, at most 3 passes, a clear-generation counter, the batch built in memory and written once, and the cache kept when every request fails (Pitfall 4). The installed overlay applies on every read and push, with `appName` kept a string. `mirror.rs` is the one commit point (rev, one frame per commit, queue cap, a CLI run queues nothing). `golden/library` reaches parity first. **Then** the D-09 delta lands in its own commit with a `deltas.json` entry: install state reconciled against `installed.json` and the disk, and a missing install folder marked. **Tracer:** `gog_refresh` over replayed HTTP → overlaid library → one frame. | 9 | 92-15, 92-09 | STO-02 |
| 92-19 | **Rust library reads.** Install info (the cached path and the runner `info` path), the updates list, builds and branches, private-branch passwords (through `StoreHost`), game-info reads (`isNative`, launch options, `getExecutable`, `getProductApi`), Linux installer languages, the offline-installer change check, and extra info. This completes the `golden/library` replay. **Tracer:** a `gog_install_info` cache miss → stub `info` → cached → answer. | 10 | 92-18 | STO-02 |
| 92-20 | **Rust background work under the shutdown contract.** Presence: set; a 5-minute `tokio::time::interval` that stops on the shutdown token; `disableGOGPresence`; and a quit-time DELETE as a bounded drain function that is abandoned on overrun (Pitfall 9). Playtime: post, the persisted `gog_playtime_sync_queue`, a bounded drain. Achievements: fetch and per-app clear. The bounded boot-init op in the `boot` module: missing-manifest restore (owned by 92-19, `library::manifest::create_missing_gogdl_manifest`; 92-20 only calls it), redist check, mac-arch sweep, user-details reconcile. `golden/presence_playtime` replay plus unit tests. **Tracer:** presence set → keep-alive tick under paused time → token cancel stops it → the quit drain answers within its bound. | 11 | 92-18, 92-16, 92-12, 92-19 | STO-02 |
| 92-21 | **Rust install and update.** Install: `folder_name: ''` error parity, DLC flags, language, build, branch, and the password redacted. Update. `progress_sink.rs` emits D-14 progress frames with resume baselines. The setup call after download; abort, cancel and shutdown (`shutdown_install_stub.rs`); no known-installs argument (the TS install/update never read it; 92-23 owns it with its first readers). The `golden/install` install and update cases. **Tracer:** `gog_install` of the replayed capture title → progress frames → an `installed.json` entry. | 11 | 92-19, 92-16 | STO-02 |
| 92-22 | **Rust saves.** `saves/save_path.rs` (`getDefaultGogSavePaths`): native paths through realpath; Wine-prefix paths through `setup_wine_env_vars`/`verify_wine_prefix` and `wine_path`; a failed win32 Documents lookup leaves the location out; an unknown variable is inserted literally with a warning; no path in any log. `saves/sync_saves.rs`: the observed runner, timestamps under `${id}.${name}` through `dotpath`, stdout trimmed and stored even on error (parity), and a closed `SYNC_FLAGS`. The `golden/saves` replay. **Tracer:** one native location → save-sync replay → timestamp stored. | 11 | 92-19, 92-12 | STO-02 |
| 92-23 | **Rust repair, move, import, uninstall and force-uninstall.** Repair: runner only (the TS repair passes no output handler, so no progress frames). Move: the shared `gamelib-launch` move-install, with the old-folder delete through `gamelib-safety` and the cross-store census input (`removal = {knownInstalls, protectedRoots, knownTitles}`). Import: the app-id check refusal. Uninstall: the keep-saves plan, guarded removal, DLCs (the `unins###.ini` `productID` reader landed in 92-21). Force-uninstall. This completes the `golden/install` replay. **Tracer:** `gog_uninstall` of the replayed install → guarded removal → `installed.json` entry gone → frame. | 12 | 92-21 | STO-02 |
| 92-24 | **Rust launch (launch half).** `launch::launch` and the golden-pinned gogdl launch argv builder (`Game` class). Wine flags through `get_wine_flags`; prepare through `gamelib-launch` (the GalaxyCommunication dummy parity, D-12a). Comet as a `Helper` (`gog-comet` registrant, `COMET_STOP_BOUND`), started or skipped by the TS rules, killed when the game ends, with token-substring redaction. REDmod list, config and deploy (two CLI-only ops). `golden/launch` replay and fixes (a)-(d). No `GogHooks`: `ManagerHooks` requires `game_title` and `force_uninstall`, so it moves whole to 92-26. **Tracer:** a native-mac `launch::launch` over the stub → Game spawn → exit → launched. | 13 | 92-23, 92-22, 92-20, 92-17, 92-10 | STO-02 |
| 92-25 | **Close 92.** Run the full local suite: `cargo test -p gamelib-gog -p gamelib-gog-cli -p gamelib-launch`, `cargo test --bin gamelib-shell`, `pnpm codecheck`, `npx jest src/backend src/common meta`, `pnpm planning-gates` and knip, all output filtered. Run `graphify update .`. Fill the `92-VALIDATION.md` per-task map and set `nyquist_compliant`. Then the **operator-authorised push**, with three-OS `rust-test.yml` and `test.yml` green, run URLs recorded. STO-02 stays `Pending`. **Tracer:** the local suite run and its record, before the push checkpoint. | 15 | 92-02 … 92-24, 92-26 | STO-02 |
| 92-26 | **Rust launch (hooks half).** `GogHooks` implements `ManagerHooks` for gog over 92-24's `launch::launch`: game_title, launch_facts, launch, sync_saves, force_uninstall, set/clear presence, update_gog_playtime, the wire refusals. `wine_settings_write` stays on the sidecar until 98 (the 91.1-16 precedent). `golden/hooks` replay (key `gog-hooks-wire-refusals-are-the-funnels`). Comet process proofs (pid gone on game exit and error; `run_abort` ends a held game via `kill_game_tree`) and `shutdown_comet_stub.rs` (comet gone, game alive at exit). The guard that no 92-24 or 92-26 commit touches a shared, shell, TS or MANIFEST path. **Tracer:** a native-mac launch through `GogHooks` over the stub → `launch::launch` → Game spawn → exit → `{launched}` answer. | 14 | 92-24, 92-23, 92-22, 92-20, 92-17, 92-10 | STO-02 |

### Wave map

| Wave | Plans | Why they can run together |
|---|---|---|
| 1 | 92-01 | The gate stands alone, so its commit comes before every 92 code commit (SC3, D-02) |
| 2 | 92-02, 92-03, 92-04 | Disjoint: schedule tests and the 82 doc / new crates, the workspace and CI / `call_runner.rs` and one new test |
| 3 | 92-05, 92-06 | `meta/` capture tools and the crate's `transcripts/` / `testUtils/gogOracle/` and `golden/runner` |
| 4 | 92-07, 92-08, 92-09, 92-10 | Transcript cases / separate `golden/<family>` dirs and oracle files |
| 5 | 92-11, 92-12 | Separate families |
| 6 | 92-13 | |
| 7 | 92-14 | Writes `ctx.rs`, `runner.rs`, `http.rs` and `stores.rs`; later plans only consume them |
| 8 | 92-15, 92-16 | `auth/` / `setup.rs`, `redist.rs`, `elevation.rs` |
| 9 | 92-17, 92-18 | `auth/` login and logout / `library/` and `mirror.rs` |
| 10 | 92-19 | `library/` reads (also owns `library::manifest`, which 92-20 calls) |
| 11 | 92-20, 92-21, 92-22 | `presence.rs`, `playtime.rs`, `achievements.rs`, `boot/` / `game/` install files / `saves/` |
| 12 | 92-23 | |
| 13 | 92-24 | |
| 14 | 92-26 | `launch/mod.rs` and the launch tests follow 92-24, so the hooks half runs after it |
| 15 | 92-25 | |

**Why the operator's W1 list moved to W2.** The planning pass put the gate contract first in W1, next to the
re-schedule, the scaffold, `powershell_literal`, D-10 and the Discord gate. Plans in one wave run in parallel, and
that cannot guarantee the gate's commit lands before the others. So 92-01 runs alone in wave 1 and the rest of that
list is wave 2. Nothing else changed. Same-wave Rust plans stay parallel only because 92-03 pre-declares the module op
slices, the port slots and the dependency set. A later plan that needs to edit `lib.rs`, `ctx.rs` or `Cargo.toml` is
a file conflict: bump it to its own wave rather than sharing one.

## Notes

### (a) Coverage matrix

**Locked decisions (92-CONTEXT.md)**

| Decision | Plans | Notes |
|---|---|---|
| D-01 (split) | all | Numbering superseded by D-20. GOG scope is 92 + 92.1; nile, sideload, `storeManagerCommon` and the `ManagerHooks` deletion are **92.2** (deferred by D-20) |
| D-02 (one gate, written before coding) | 92-01 | Running the gate on a signed 92.2 build is **deferred to 92.2** (D-02/D-20). 92 closes on goldens and three-OS CI (92-25), with no signed build |
| D-03 (live save-sync both ways, throwaway title) | 92-07, 92-12, 92-22 | The conflict and skew cases are synthetic and labelled (92-12) |
| D-04 (one round trip; Wine save paths by goldens) | 92-01 (item 4), 92-12, 92-22 | |
| D-05 (scratch-copy captures, redaction, leak test, version, network-down, expired token, OS twins) | 92-05, 92-07, 92-13 | The nile captures are **92.2** |
| D-06 (Amazon real title) | — | **Deferred to 92.2** (Amazon scope, D-20) |
| D-07 (gate launches; comet by goldens) | 92-01 (item 2), 92-10, 92-24 | A live comet launch is not planned (CONTEXT Deferred) |
| D-08 (Discord absent by decision) | 92-04, 92-01 (item 8) | The toggle and key were already removed (261128-tpe, 261206-ta1). 92 owes the gate test and the record. GOG presence is ported as it is (92-12, 92-20) |
| D-09 (Racine / Bloody Hell reconcile) | 92-09, 92-18 | The delta is in its own commit. The todo is annotated in 92-18 and closed by 92.1 once the Rust library serves the app. The live proof is gate item 3 (92.2) |
| D-10 (sanitizers at any depth) | 92-04 (verify), 92-14 (GogAuth used) | **Already at HEAD** (quick 261204-l6v and follow-ups; todo completed). Parity, not a delta; nothing is owed in 92.2 |
| D-11 (refresh races) | 92-09, 92-18 | Parity (closed at HEAD); no `deltas.json`. The boot ordering against the version-change clear is wired in 92.1 |
| D-12 (DM reaches Rust install/update through shims until 93) | 92-21 (ops) | The TS shims (deletedBy 93) are **92.1**: the GOG TS stays deployed in 92 |
| D-12a (runner and sideload quirks) | 92-24 (reuse) | The GOG winepath part is closed at HEAD (quick 261128-a20), so reuse the `prepare_wine` step. The nile and sideload parts are also closed at HEAD: parity checks in **92.2** |
| D-13 (goldens from the TS first; fix-as-you-go) | 92-06, 92-08…92-12 (record); 92-13…92-24, 92-26 (replay) | Each quirk is copied for parity, then fixed in its own commit with a `deltas.json` entry. A todo is filed only if the fix is large, risky or live. The TS deletion is **92.1** |
| D-14 (event names and payloads unchanged) | 92-18, 92-21, 92-24 | Pinned by the emitter-port goldens |
| D-15 (macOS live; Win/Linux by replay) | 92-05, 92-07, 92-13, 92-25 | Real Windows/Linux output and live UAC are **Phase 99** |
| D-16 (Rust trait implementations) | 92-26 | The shell's `RoutedHooks` gog arm is **92.1**; the channel deletion is **92.2**; `wine_settings_write` stays on the sidecar until 98 |
| D-17 (gamelib-proc, registrants, budget, bounded boot) | 92-03 (`guarded`), 92-14, 92-20, 92-21, 92-24, 92-26 | The shell exit drain and boot task are **92.1** |
| D-18 (two-profile rule) | 92-05, 92-06, 92-07 | The captures are the named real-profile arm, justified in the tool header |
| D-19 (gate before coding; no TS left) | 92-01 | "No TS left" applies at the end of 92.1 and 92.2 (D-20 keeps the GOG TS deployed through 92) |
| D-20 (re-split) | this outline, 92-02, 92-25 | |
| D-21 (GOG-only native channels) | 92-15, 92-17, 92-19, 92-22 (the ops behind them) | The channels are **92.1**. `getGogDiscounts` is already Rust in `gamelib-info` |
| D-22 (probe pass in 92.2; GOG sign-in Rust-owned) | 92-15 (resolver op), 92-17 (frame) | The wiring is **92.1**; the pass port is **92.2** |

**ROADMAP success criteria (Phase 92)**

| SC | Plans |
|---|---|
| SC1: goldens recorded from the TS pass on three-OS CI for argv, parsers, sign-in, library, install family, setup/elevation, saves, launch, presence and playtime | Recording: 92-06, 92-08…92-12. Replay: argv/parsers 92-13; runner 92-14; sign-in 92-15/17; library 92-18/19; install family 92-21/23; setup/elevation 92-16; saves 92-22; launch 92-24; hooks 92-26; presence/playtime 92-20. CI: 92-25 |
| SC2: Discord gate test | 92-04 |
| SC3: `92.2-HUMAN-UAT.md` before any 92 code | 92-01 (wave 1, alone; every code plan depends on it transitively) |

**92-VALIDATION.md rows:** `golden_parsers` → 92-13. `golden_runner` → 92-14. `golden_auth` → 92-15/17. `golden_library` → 92-18/19. `golden_install` → 92-16/21/23. `elevation` → 92-16. `golden_launch` → 92-24. `golden_hooks` → 92-26. `golden_saves` → 92-22. `presence playtime` → 92-20. `golden_redaction` D-10 → 92-04 (verify). `gogFixtureRedaction` → 92-05. Schedule tests → 92-02. `discordPresenceAbsent` → 92-04. `rustTestWorkflow` → 92-03. **Deferred to 92.1:** `--bin gamelib-shell hooks`, `native_router` + `check:ipc-contract`, `gogPortComplete`, `gogShimSchedule`, `gogChannelParity`.

**Research corrections the plans must carry.** RESEARCH Headline 1 and Open Questions 1 and 5 are moot: Phase 91
landed, `get_wine_flags` exists (91.1-08), `RoutedHooks` exists, and the `save_sync.ts` legendary arm was cut over
(91.2-09). D-10 is done at HEAD, contrary to CONTEXT's D-08 note. The "keep the key declared" question in Headline 7
is moot after 261206-ta1. There are 54 `deletedBy: 92` literals, not 51: three are self-test fixtures. Where they
disagree, PATTERNS.md wins over RESEARCH.

### (b) `deletedBy` retarget notes (92-02, one commit)

**Rule (operator, 2026-12-11).** A row goes to **92.1** when every remaining caller is GOG TS, which 92.1 deletes. It
goes to **92.2** when any caller is nile, sideload, `storeManagerCommon`, the TS `ManagerHooks` channel or the generic
probe pass. Callers below come from a name-level grep at HEAD; 92-02 re-runs it with comments stripped before it
commits.

**Flags.** Some rows also have a caller outside the GOG/nile/sideload family that may outlive 92.2:
- **F-L:** `legendary/router/legendaryRouterGame.ts`, whose own rows are 93/98/99
- **F-S:** a Steam or bridge file
- **F-D:** a login-seam user outside GOG/nile (`oauthLogin*`, `devEpicCookieSweepRegistration`)
- **F-U:** `utils.ts`

92-02 keeps the operator's target for these rows. It writes each surviving caller, and that caller's own scheduled
phase, into the row comment and lists the flagged rows in its SUMMARY. A hit that turns out to be a namesake (a
different function with the same name) is dropped from the flag. The 92.2 planner owes a decision on every row still
flagged (see (c)).

**engineWineShimSchedule.test.ts (21):**

| Row | File | Target | Basis |
|---|---|---|---|
| `selectEngineForLaunch` | `enginewine/launch.ts` | 92.2 | Only `launchEngineStep.ts` calls it, and that is called by gog/nile/sideload/`storeManagerCommon` |
| `endEngineLaunch` | `enginewine/launch.ts` | 92.2 | `gog/setup.ts`, `nile/setup.ts` |
| `getLaunchSettings` | `enginewine/launch.ts` | 92.2 F-L | Reached through `launchSettingsFor`, which the legendary router imports |
| `engineKeyFor` | `enginewine/twin.ts` | 92.2 F-L F-S | gog/nile/sideload/`storeManagerCommon`, plus the legendary router, `steam/engine/engineSync.ts` and `engineWineResolvers.ts` (98 per the row comment) |
| `readKnownFixLaunchOverrides` | `launchrust/knownFixes.ts` | 92.2 | `gog/games.ts`, `nile/games.ts` |
| `setupWrapperEnvVars`, `setupWrappers` | `launchrust/builders.ts` | 92.2 | Launcher members used by gog, nile, `storeManagerCommon` |
| `setupEnvVars`, `getKnownFixesEnvVariables` | `launchrust/builders.ts` | 92.2 F-S | Plus a `steam/bridgeKnownFixes.ts` hit (caller or namesake) |
| `setupWineEnvVars`, `verifyWinePrefix` | `launchrust/builders.ts` | 92.2 F-S | `save_sync.ts` gog arm (92.1), gog/nile setup, plus `steam/bottle.ts` and `bridgeKnownFixes.ts` hits |
| `prepareLaunch` | `launchrust/prepare.ts` | 92.2 F-S | `launchAdapters.ts` (gog/nile/`storeManagerCommon`), plus a `steamFlowRegistration.ts` hit |
| `prepareWineLaunchBegin`, `prepareWineLaunchFinish` | `launchrust/prepare.ts` | 92.2 | `launchAdapters.prepareWineLaunch`, used by gog/nile setup |
| `runnerCall`, `winePathGet` | `launchrust/runner.ts` | 92.2 F-L | `runnerAdapter.ts` (`services.runner`), used by gog/nile/sideload |
| `trackedKill` | `launchrust/runner.ts` | 92.2 F-L | sideload, nile, `storeManagerCommon/bestEffortKill.ts`, and the legendary router |
| `askForceUninstall` | `launchrust/runner.ts` | **92.1** F-S | Only `gog/games.ts` calls the shim. The `protocol.ts`, `steamFlowRegistration.ts` and `utils/gameTitle.ts` hits are to be checked as namesakes |
| `answerFunnelHook`, `hookRefusal` | `launchrust/funnelHooks.ts` | 92.2 | The TS end of the `ManagerHooks` channel, which 92.2 deletes (D-16) |
| `withKnownFixEnv` | `launchrust/knownFixTwins.ts` | 92.2 | `storeManagerCommon/games.ts` |

**humbleShortcutsShimSchedule.test.ts (19 live + 2 fixtures):**

| Row | File | Target | Basis |
|---|---|---|---|
| `createRustLoginWindowSeam`, `registerLoginWindowSeam` | `sidecar/loginSeamRegistration.ts` | 92.2 F-D | Seam users are `gog/user.ts` (92.1) and `nile/user.ts` (92.2), plus `oauthLogin*` and `devEpicCookieSweepRegistration` |
| `createLoginWindowSeamSlot`, `classifyCookieRead` | `login/loginWindowSeam.ts` | 92.2 F-D | Same. The two `deletedBy: 92` prose lines in this file move with them |
| `standardBrowserUserAgent` | `login/userAgent.ts` | 92.2 | Follows `loginSeamRegistration.ts` |
| `resolveShortcutsExists`, `resolveAddShortcut`, `resolveRemoveShortcut`, `resolveAddToSteam`, `resolveRemoveFromSteam`, `resolveIsAddedToSteam` | `humbleshortcuts/shortcuts.ts` | 92.2 | The resolvers serve every runner. Their GOG inputs (`getProductApi`, `getExecutable`) leave in 92.1; the nile and sideload inputs in 92.2 |
| `addShortcuts`, `removeShortcuts`, `removeNonSteamGame` | `humbleshortcuts/shortcuts.ts` | 92.2 F-L F-S | Also `legendaryRouterGame.ts` and `steam/router/steamRouter.ts` |
| `humbleSignInView`, `seedHumbleSignInView`, `probeHumbleSignIn` | `humbleshortcuts/humbleSignIn.ts` | 92.2 | Read by `signInProbe/pass.ts`, which ports in 92.2 (D-22) |
| `recomputeHumbleOwnership` | `humbleshortcuts/humbleOwnership.ts` | 92.2 F-S | Its caller is `steamFlowRegistration.ts` (`handleRefreshLibrary`, 98) |
| `registerShortcutsResolvers` | `sidecar/shortcutsResolvers.ts` | 92.2 | Follows the resolver rows |
| `getUserAgent` (@990), `createSeam` (@1162) | self-test fixtures | 92.1 | Planted rows. Any allowed phase works; 92.1 keeps the count at 0 |

**infoShimSchedule.test.ts (4):**

| Row | Target | Basis |
|---|---|---|
| `removeRecentGame` | 92.2 F-S | `sideload/games.ts`, plus `steam/bridge/bridgeLaunchRoute.ts` (the bridge, likely 97) |
| `getGogDiscounts` | **92.1** | A GOG-only channel that goes native in 92.1 (D-21); its Rust is already in `gamelib-info` |
| `getCrossoverIndex` | 92.2 | The resolver gathers every manager's games; it goes native once Rust holds the last library (row comment) |
| `getUmuId` | 92.2 F-U | `storeManagerCommon/umuGameId.ts`, plus a `utils.ts` hit |

**launchPortComplete.test.ts (7 live + 1 fixture):**

| Row | Target | Basis |
|---|---|---|
| `INTERIM_GLUE` `writeLaunchLog`, `prepareLaunch`, `prepareWineLaunch` (`launchAdapters.ts`, 3 rows) | 92.2 | gog/nile setup and launch, `storeManagerCommon` |
| `LAUNCH_GLUE` `funnelHooks.ts` `[answerFunnelHook]` | 92.2 | D-16 channel deletion |
| `LAUNCH_GLUE` `launchAdapters.ts` `[writeLaunchLog, prepareLaunch, prepareWineLaunch]` | 92.2 | Same callers as the interim rows |
| `LAUNCH_GLUE` `launchBuilderReply.ts` `[settleEnvMap, settleWordList, settleKnownFixEnv, settleVerifyPrefixReply]` | 92.2 F-S | The managers that spread builder replies, plus a `bridgeKnownFixes.ts` check |
| `LAUNCH_GLUE` `launchEngineStep.ts` `[runLaunchEngineStep, launchSettingsFor]` | 92.2 F-L | The legendary router imports `launchSettingsFor` |
| Planted glue (@1462) | 92.1 | Self-test fixture |

**storeMirrorSchedule.test.ts cells (16) and the matching `82-STATE-OWNERSHIP.md` rows:**

| Cell | Target | Basis |
|---|---|---|
| `gogConfigStore` | 92.2 | `verdict.ts`/`pass.ts` read `expired` and `isLoggedIn` synchronously; the probe pass ports in 92.2 (D-22) |
| `gogInstalledGamesStore`, `gog_library` | 92.1 | Replaced by a Rust-fed, read-only TS `GogLibraryMirror` (the 91.2 `legendary_library` shape); their `storeTable.json` rows stay in `EXTRA_ROWS` |
| `gogSyncStore`, `gogPrivateBranches`, `gog_api_info`, `gog_achievements`, `gog_install_info`, `gog_playtime_sync_queue` | 92.1 | No TS reader is left after the GOG TS deletion. The `gog_achievements` read in `clearCache` becomes a Rust op in 92.1 (the 91.2-10 shape) |
| `nileConfigStore`, `sideloadedStore`, `nile_library`, `nile_install_info` | 92.2 | Amazon and sideload |
| `legendaryConfigStore`, `humbleConfigStore` | 92.2 | The probe pass reads them (D-22; 91.2-29 D-26; the 94 D-24 amendment) |
| `macArchStore` | 92.1 (flag) | GOG is the last reader if `legendary/mirror/oneWayFrames.ts` uses only `offerWindowsReinstall` and never reads the store. Otherwise 92.2 |

The in-memory rows in `82-STATE-OWNERSHIP.md`:
- `gog-runtime`: its 92 column stays an integer and its note is amended. The presence keep-alive is ported as it is (D-08 beats the "dropped" note, RESEARCH Headline 10).
- `sign-in-probe-state`: `*` moves to 92.2.
- The umu row ("91/92 deletes"): moves to 92.2.

### (c) Carry-forward obligations

Each obligation is written into the receiving PLAN.md as a task or checklist item, never as orchestrator context.
Obligations to 92.1 and 92.2 are written into the 92-25 SUMMARY's `## Handoff to 92.1 / 92.2` section, and the
92.1 and 92.2 planners must read it.

| Plan | Receives | Owes forward |
|---|---|---|
| 92-01 | — | **92.1:** every log line the gate names (the native-path line per GOG channel, the mirror full-frame line, the `[Gog]` runner lines) exists with that exact text and is pinned by a reachability test. **92.2:** runs the gate on a signed build installed over the previous signed build |
| 92-02 | — | **92.1:** deletes the rows and cells set to 92.1 together with their files. **92.2:** deletes the 92.2 rows and resolves every F-L, F-S, F-D and F-U flag (remove the surviving caller in 92.2, or move the row to that caller's phase at 92.2 plan time) |
| 92-03 | — | **Every Rust plan:** adds its ops only to its own module slice and to `CLI_ONLY_OPS`, never edits `lib.rs`, `ctx.rs` or `Cargo.toml` (or else bumps its wave), and keeps `tests/scaffold.rs` green. **92.1:** moves each op that gains a channel from `CLI_ONLY_OPS` to `OPS` |
| 92-04 | — | **92-16:** reuses the `pub` `powershell_literal` and adds no second escaper |
| 92-05 / 92-07 | 92-03 (crate fixtures dir) | **92-13 … 92-24:** replay every real transcript. **92-25:** keeps the leak-test floor. **92.2:** reuses `meta/gogRedact.ts` for nile, or forks it |
| 92-06 | 92-03 | **92.1:** records the `facade` golden from the TS **before** deleting it, then deletes `gogOracle/` with the TS and keeps every golden |
| 92-08 … 92-12 | 92-06, transcripts | **92-13 … 92-24, 92-26:** each Rust plan replays its family with `compared N floor N` and leaves `MANIFEST.json` floors alone |
| 92-14 | 92-13 | **92.1:** the shell builds `GogCtx` on the shared `Arc<LaunchCtx>`, and ops before install answer `<op>:not-ready` |
| 92-15 / 92-17 | 92-14, 92-08 | **92.1:** wires `gog_probe_session` into the TS probe pass's GOG arm and the `gogSignInChanged` frame listener, and makes `authGOG` and `logoutGOG` native (D-21). **92.2:** ports the pass (D-22) |
| 92-18 / 92-19 | 92-15, 92-09 | **92.1:** the shell emits mirror frames; adds the TS `GogLibraryMirror` for the synchronous readers (DM, `knownInstalls`); makes `getGOGLinuxInstallersLangs`, `get/setPrivateBranchPassword` and `getGogdlVersion` native; closes the D-09 todo once the Rust library serves the app |
| 92-20 | 92-18, 92-16, 92-12 | **92.1:** adds the presence quit drain to `handle_exit` inside `ExitBudget::DEFAULT`; starts keep-alive from the boot task; runs the boot-init op under the shared `LIBRARY_INIT_TIMEOUT`, ordered after the version-change clear (D-11); wires the playtime queue drain at boot; makes `clearCache` (`gog_achievements`) a Rust op |
| 92-21 / 92-23 | 92-19, 92-16 | **92.1:** adds the D-12 typed DM shims for install and update (`deletedBy: 93`), and has the facade pass `collectKnownInstalls` in until 92.2's Rust census |
| 92-22 | 92-19, 92-12 | **92.1:** makes `syncGOGSaves` native and deletes `save_sync.ts`. **92.2:** makes `getDefaultSavePath` native once the nile and sideload `''` arms are gone |
| 92-24 | 92-23, 92-22, 92-20, 92-17, 92-10 | **92.1:** makes `getAvailableCyberpunkMods` and `setCyberpunkModConfig` native over the two CLI-only ops. **92.2:** a synthetic 92-07 launch or comet transcript stays owed live to gate item 2; comet stays goldens-only (D-07) |
| 92-26 | 92-24, 92-23, 92-22, 92-20, 92-17, 92-10 | **92.1:** adds the `RoutedHooks` gog arm and updates its static side-table test in the same commit; `wine_settings_write` stays on the sidecar until 98. **92.2:** deletes `SidecarManagerHooks` and the TS channel |
| 92-25 | all | Writes the handoff section above and records the CI run URLs |

**Every plan:**
- `npx prettier --check` over the exact paths it wrote, checked first with `--file-info`. `.planning/` and `public/locales/` are ignored: say so and omit the check.
- Test, build and lint output filtered to failures plus the summary line.
- Spawns from `src/` or `meta/` go through `createFakeHomeProfile()`.
- Every Rust spawn goes through `gamelib-proc`, holding a registrant while in flight.
- A filed todo carries `severity:`, `platform:` and `ready:`.
- Commits are scoped with `--files`.
- Threat IDs continue the phase's `T-92-NN` numbering; `T-92-SC` is reserved. No new packages are added, so there is no legitimacy checkpoint.
- After a code change, run `graphify update .`.

### (d) Operator-needed inputs (ask these before dispatching the waves)

| Plan | Input | Blocking? |
|---|---|---|
| 92-05 | **Network-off window** for the one network-down capture: off → that command → on → report (the offline-UAT memory). Claude says when; the operator toggles | Blocks only task 2's network-down case; everything else in the plan proceeds |
| 92-07 | **D-05 capture title.** A small GOG title for install, resume, update, repair and uninstall into a scratch folder. An older build available for the update case is ideal; say if it is native macOS | Blocks the whole plan |
| 92-07 | **D-03 throwaway title.** A GOG title with cloud saves the operator does not care about. Upload writes that title's real GOG cloud (authorised by D-03) | Blocks the save-sync half |
| 92-07 | Optional: permission to launch the capture title briefly for the `Launch command:` line and a comet start/quit. If refused, those cases are labelled synthetic | No |
| 92-25 | **Push authorisation** for the branch, so the three-OS `rust-test.yml` and `test.yml` run | Blocks the plan's last task |

No other plan needs the operator. 92-01 writes the gate but does not run it, and the D-07 gate titles are picked
when 92.2 runs it.

## OUTLINE COMPLETE
