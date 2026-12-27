# Quick Task 261228-8i2: Failed installs and updates never recorded as finished - Research

**Researched:** 2026-12-28
**Domain:** legendary 0.21.0, gogdl v1.3.0, nile v1.2.0 failure reporting; GameLib install/update/verify flow
**Confidence:** HIGH for what the source says (read at the pinned tags). Nothing was run live. Items marked [INFERRED] or [ASSUMED] were not seen in source.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### An exit 0 with no known success line and no known failure line
- Record the game as installed or updated, with a warning: Downloads and the notification say GameLib couldn't confirm it and suggest
  Verify. It is never a plain "finished", and never a failure.

#### Files left by a run that really failed
- Keep them for Retry. A failed new install shows as not installed, and Retry carries on from the files where the store's tool can.
- After a failed update the game stays installed and the update is still offered.
- Nothing is deleted, and nobody is asked.

#### Amazon check after an install or update
- Every file in the manifest exists and has the right size. No hashing here.
- Amazon Verify always does the full check (contents against the manifest's checksums).

#### From the todo
- A known failure line at exit 0 is a failure. The message names a full disk when that is the cause.
- A Steam bridge Verify that skipped a depot says it was only partly checked, not "Finished Repairing".

### Claude's Discretion
- Where the shared table lives, the exact wording (plain words, `gamelib:` keys), and how the outcome travels to the Downloads row.

### Deferred Ideas (OUT OF SCOPE)
- The "(Failed)" label and Retry button on Downloads rows (`2026-12-27-failed-gog-epic-and-amazon-downloads-say-canceled.md`). Do not make that todo harder to do.
</user_constraints>

**Project constraints (CLAUDE.md):** plain-words UI copy under `gamelib:` keys; filtered test output; `npx prettier --check` in `<verify>` over exact paths; no new spawns are needed (if one is added, use `gamelib-proc`); no upstream-parity concern; no back-compat for old shapes.

## 1. What changes the plan most (read first)

1. **legendary and nile record the game themselves even when the run failed.** "Not installed" and "update still offered" need a GameLib rollback (section 3).
2. **gogdl prints no success line for an install or update.** Proof is that it wrote its manifest.
3. **Results keep only the last 512 KiB of each stream** (`gamelib-launch/src/runner/stream.rs:162`). Early failure lines fall out on long downloads (legendary logs about 6 lines a second). Scan the stream live, as `MemoryErrorWatch` does (`gamelib-legendary/src/game/install.rs:88-129`). [INFERRED for the rate]
4. **nile swallows every worker exception** (disk full, network, permissions) and records the game. No line exists to name a full disk.
5. **`nile verify` overwrites the stored manifest with the latest version's** (existing bug, section 4).

## 2. Helpers at their pinned versions

Pins: `meta/releaseTags.ts:41-47` `legendary: '0.21.0'`, `gogdl: 'v1.3.0'`, `nile: 'v1.2.0'`. Repos: `legendary-gl/legendary`, `Heroic-Games-Launcher/heroic-gogdl`, `imLinguin/nile` (`meta/downloadHelperBinaries.ts` downloadLegendary/Gogdl/Nile; macOS onedir built from the same, `meta/buildRunnersOnedir.ts:93-103`). [VERIFIED: source read]

Log lines: legendary `[name] LEVEL: msg` on stderr (`cli.py:54-56`, `67-74`); gogdl `[NAME] LEVEL: msg` on stderr (`cli.py` main); nile `LEVEL [NAME]:\t msg` on stderr (`cli.py` main, `logging.basicConfig`). `print()` goes to stdout. GameLib passes no log-level flag; only `-d`/`--debug` (or legendary config `log_level=debug`) changes the level, upward, so none of these lines is hidden. `disableLogs` affects log files, not the captured result [INFERRED].

### 2a. legendary (`install <app> --platform .. --skip-dlcs -y`, `update <app> -y --skip-sdl`)

| Case | Line (marker, stream) | Exit | Recorded by legendary | Source |
|---|---|---|---|---|
| Lock held | `[cli] CRITICAL: Failed to acquire installed data lock, only one instance of Legendary may install/import/move applications at a time.` | 0 | no | `cli.py:842-845`, `lgndry.py:322-341` |
| Third-party store | `[cli] ERROR: The selected title has to be installed via a third-party store: X` | 0 | no | `cli.py:884` |
| Repair switch, missing manifest | `[cli] ERROR: To repair a game with a missing manifest you must run ...` | 0 | no | `cli.py:932` |
| Record has `needs_verification` | `[cli] INFO: Game needs to be verified before updating, switching to repair mode...` then the run repairs the OLD version and does not update (`no_install = True`) | 0 | version unchanged | `cli.py:851-861` |
| Downloader could not start | `[cli] INFO: Installation failed after N seconds.` | 0 | no | `cli.py:1084-1091` |
| A write failed (incl. disk full mid-run) | `[DLManager] CRITICAL: Writing for <file> failed!` then `All done!` and `Finished installation process` | 0 | **yes, installed / new version** | `manager.py:586`, `cli.py:1098` |
| DLManager process crashed (e.g. shared memory cannot be created) | `Process DLManager:` + traceback (stderr, no logger marker); `dlm.join()` does not raise | 0 | **yes** [INFERRED from multiprocessing semantics] | `manager.py:35,654`, `cli.py:1080-1098` |
| Disk full detected before start | stdout ` ! Failure: Not enough available disk space! a GiB < b GiB`; `[cli] CRITICAL: Installation cannot proceed, exiting.` | 1 | no | `core.py:1742`, `cli.py:1065` |
| Disk full detail during run | `[FileWorker] WARNING: Something in writing a file failed: OSError(28, ...)` or `[FileWorker] WARNING: Job <f> failed with: OSError(28, ...), fetching next one...` | (0) | see writes | `workers.py:298,303` |
| Network loss mid-download | chunk retries for ever; no exit (hang, not a false success) | - | - | `manager.py:548`, `workers.py:118` |
| Network/login/manifest failure at start | error or traceback | non-zero | no | `cli.py` install_game |
| `installed.json` cannot be written (config volume full) | `Exception ignored in: ...` and a truncated file | 0 | broken [INFERRED] | `lgndry.py:364` |

**Success proof:** `[DLManager] INFO: All done! Download manager quitting...` (`manager.py:819`) with no failure line above, or `[cli] INFO: Download size is 0, the game is either already up to date or has not changed. Exiting...` (`cli.py:1012`). `[cli] INFO: Finished installation process in` is printed after failures too, so it proves nothing. `update` has no `--skip-dlcs`, so `-y` also runs DLC installs in the same process (`cli.py:1100-1122`): several proofs, any failure fails the run.

ENOSPC text: macOS/Linux `OSError(28, 'No space left on device')`; Windows file write the same, `makedirs` likely `OSError(28, '<localised>')`. Match `OSError(28,` [ASSUMED for Windows].

### 2b. gogdl (`download` / `update` / `redist`)

| Case | Line (stream) | Exit | Manifest written | Source |
|---|---|---|---|---|
| Writer failed (already handled) | `[TASK_EXEC] CRITICAL: Task writer failed` (stderr) | 0 | no | `managers/task_executor.py:793`, `v2.py:265-268` |
| Disk full detail for that | stdout `Writer exception [Errno 28] No space left on device...` | - | - | `workers/task_executor.py:473` |
| Disk full before start | stdout `Unable to proceed, Not enough disk space` | 2 | no | `v2.py:258`, `v1.py:273` |
| Disk full in `open`/`close`/`makedirs` | writer process dies with a traceback; gogdl waits for ever | hang | no | `workers/task_executor.py:282,302,309` [INFERRED hang] |
| Linux build, GOG answers an HTTP error for game data (already handled) | `[LINUX] ERROR: Could not fetch game data. Check your connection or auth.` | 0 | yes, with `files: []` | `linux.py:97,315` |
| Nothing to do (success) | `[V2] INFO: Nothing to do` / `[V1] INFO: Nothing to do` | 0 | not rewritten | `v2.py:159`, `v1.py:208` |
| Success | **no line** (last output is progress) | 0 | yes | `v2.py:272`, `v1.py:288`, `linux.py:315` |

**Success proof:** the manifest was written during this run: `<appFolder>/gogdlConfig/heroic_gogdl/manifests/<app>` (V1/V2), `<install>/.gogdl-linux-manifest` (Linux). GameLib already removes the former before an install (`gamelib-downloads/src/run.rs:111`, `src-tauri/src/downloads_host.rs:650-667`), so for installs "exists" is enough; for updates compare mtime/bytes with a pre-run snapshot. `Nothing to do` is proof for updates. Progress `100.00` is not proof. gogdl has no lock.

**Destructive side effect (report, mostly outside GameLib's control):** in the Linux "Could not fetch game data" case on an **update**, the file list is empty, so every file in the old manifest is `deleted` and removed (`linux.py:216,296`). The failure line is detected, but the game files are already gone, against "nothing is deleted". [VERIFIED by reading; not run]

### 2c. nile (`install --base-path .. <app>`, `update <app>`, `verify --path .. <app>`)

`Download complete` (`INFO [CLI]:\t Download complete`, `cli.py:175`) prints after **every** return of `download()`.

| Case | Line (stream) | Exit | `installed.json` + manifest written | Source |
|---|---|---|---|---|
| Game not in library | `ERROR [CLI]:\t Couldn't find what you are looking for` | 0 | no | `cli.py:161` |
| Disk full detected before start | `ERROR [DOWNLOAD]:\t Not enough space available` | 0 | no | `manager.py:121-126` |
| No stored manifest (verify) | `ERROR [DOWNLOAD]:\t Unable to load manifest` | 0 | no | `manager.py:108-110` |
| Downloaded file has wrong hash (includes an HTTP error body: no status check) | stdout `Checksum error for <path>` | 0 | **yes** | `worker.py:23-25,34-53` |
| Worker exception: disk full, lost network, write/permission error | **nothing**; leaves `<file>.patch`, old or missing file | 0 | **yes** | `manager.py:146-156`, `worker.py:34-53` |
| `makedirs` fails in the main loop | traceback; progress thread never stops | hang [INFERRED] | no | `manager.py:138-140` |
| Manifest request fails at start | traceback | non-zero | no | `manager.py:44-59` |
| Config volume full while recording | `Exception ignored in: ...`, truncated file | 0 | broken [INFERRED] | `utils/config.py:114-116` |
| Nothing to do (success) | `INFO [DOWNLOAD]:\t Game is up to date` | 0 | yes | `manager.py:117-120` |

**Success proof:** `Download complete`, no line above, **and** the size check passes. nile has no lock. There is no command that lists a manifest's files (`arguments.py`: auth, register, library list/sync, install/update/verify, list-updates, launch, uninstall, import).

## 3. What each helper records, and what Retry does

| Store / run | After a failed exit-0 run | GameLib must | Retry then |
|---|---|---|---|
| legendary new | record added | forget it: `uninstall <app> -y --keep-files` **plus `--skip-uninstaller`** (`force_uninstall`, `gamelib-legendary/src/game/uninstall.rs:114-117`, lacks it; on Windows `-y` would run the game's uninstaller, `cli.py` uninstall_game) | **downloads everything again**: the resume file is removed at the end of a completed run (`manager.py:810`). Only a killed run resumes (`manager.py:123-152`). Space check wants the full size (`core.py:1705-1750`) |
| legendary update | version bumped | restore the pre-run `installed.json` entry (snapshot first; no command does this, and GameLib writes that file nowhere today [INFERRED from grep]) | diff old to new again; see pitfall P1 |
| gogdl new | GameLib records only on no error (`gamelib-gog/src/game/install.rs:253`) | nothing | full after a write failure (resume file removed, `task_executor.py:585-586`); resumes after a kill or hang |
| gogdl update | version kept | nothing | update still offered; pitfall P1 |
| nile new | record + `manifests/<id>.raw` | remove the record (`remove_from_installed_config`, `library/load.rs:334`) **and delete the `.raw`**. Without that, the next install compares the manifest with itself, prints `Game is up to date` and records it with nothing downloaded (`manager.py:70,102,113-119`) | truly resumes: files with a good hash are skipped (`worker.py:20-22`). But the space check wants the whole game free (`manager.py:121-126`) |
| nile update | new version + new manifest | restore both (snapshot the entry and `.raw` bytes before the run); otherwise Retry says up to date | re-downloads changed files, skipping good ones |

## 4. nile manifest, size check and Verify

- **Where:** `<appFolder>/nile_config/nile/manifests/<product id>.raw` (`manager.py:191`, `gamelib-nile/src/ctx.rs:38-43`).
- **Format** (`models/manifest.py:66-97`, `proto/sds_proto2_pb2.py`): big-endian u32 header length; `ManifestHeader{compression=1{algorithm=1: none=0, lzma=1}, hash=2, signature=3}`; body is `Manifest{packages=1[]}`, `Package{name=1, files=2[], dirs=3[]}`, `File{path=1, mode=2, size=3 int64, created=4, hash=5{algorithm=1: sha256=0, shake128=1; value=2 bytes}, hidden=6, system=7}`.
- **Decoder:** none in the repo for Amazon. Use `prost = "0.14"` derive structs and `xz2 = { version = "0.1", features = ["static"] }` (both already locked, `gamelib-depot/Cargo.toml:20-22`); `sha2 = "0.10"` for Verify. Python `lzma.decompress` accepts xz and legacy lzma, so use xz2's auto decoder. `gamelib-nile` declares `rust-version = "1.77.2"` (`Cargo.toml:5`), depot's note says these need 1.85; legendary is already 1.89, so bump nile and record the exception. No new external package enters the tree, so no legitimacy audit.
- **Only `packages[0].files`** are ever downloaded (`manifest.py:111-127`); check only those. No language or DLC filtering exists in nile's download path.
- **Paths:** separators can be mixed; replace `\` with `/` (`manager.py:135-137`, `uninstall.py:30-34`). Reject absolute paths and `..` before reading (manifest signature is RSA-checked by nile, not by us). Case: files are written with the manifest's case; two entries differing only in case would false-positive on macOS [INFERRED].
- **Legitimately different:** files the game or the Windows post-install rewrites. Run the check **before** `setup()` (`gamelib-nile/src/game/install.rs:148-162`). After an **update**, unchanged files are not re-downloaded, so a user-edited or game-rewritten file fails the locked rule although the update worked (open question 1).
- **Cheap extra that closes a hole in "sizes only":** fail if any `<manifest path>.patch` exists. A failed worker leaves the old file in place, which passes a size check when the sizes are equal; `.patch` is opened before the request (`worker.py:30-35`).
- **`nile verify` checks:** existence and hash of every file of the installed manifest, re-downloads bad ones. A worker exception prints nothing and leaves `.patch`. It needs free space for the **whole game** (`manager.py:121-126`).
- **Existing bug:** `download()` calls `info()` again, which fetches the **latest** manifest (`manager.py:122`, `169-171`), and `finish(verifying=True)` writes it over the stored one while keeping the old version (`manager.py:187-205`). A later update then says `Game is up to date` and bumps the version with old files. So GameLib's full check must **read the `.raw` before running verify, hash against that copy, and put the copy back after**.

## 5. GameLib flow and where "not confirmed" travels

| Step | Where |
|---|---|
| Queue run | `gamelib-downloads/src/run.rs` `Run::install` (`145`), `finish_install` (`199`), `Run::update` (`272`) |
| Store op adapter | `src-tauri/src/downloads_runners.rs` `ShellRunner::install/update`; `outcome_of` (`381`): `status == "done"` is success; `post_run::after_done` (`482`, shortcuts, mac arch) |
| Epic | `gamelib-legendary/src/game/install.rs:255-270` (logs `Finished installing`), `update.rs:110-122`; no record write |
| Amazon | `gamelib-nile/src/game/install.rs` `install_claimed` (`107`): `install_state(.., true)` (`166`); `update_claimed` (`194`) |
| GOG | `gamelib-gog/src/game/install.rs:149-160,253` record write; `update.rs` record write after `res.error` check; `runner.rs:501-530` `GOGDL_FAILURE_LINES` / `mark_reported_failure` |
| GOG redist | `gamelib-gog/src/redist.rs:354` `error.is_none()` is `Done` (same failure lines apply) |
| Result types | `Status { status, error }` (`gamelib-legendary/src/game/mod.rs:32-45`; nile and gog equivalents), `RunOutcome` (`gamelib-downloads/src/ports.rs:63`) |
| Notification | `gamelib-downloads/src/notify.rs:109` `Done` arm, "Installation Finished" + log `Finished ...` |
| History | `actor.rs` `settled` (`1026`), `add_to_finished` (`728,1084`), `finished::upsert_finished` |
| Renderer row | `DownloadManagerItem/status.ts` `classifyDMItemStatus`; `index.tsx` colour/title on `status === 'done'`; `DMStatus` in `common/types.ts:778` |

Import uses other ops (`game/import.rs` per store) and move uses rsync/robocopy, not helper exit codes. EOS overlay install shares legendary's downloader (`gamelib-legendary/src/eos.rs:394-403`) and is outside this task's wording.

**Recommended route:** keep `status: "done"` and add an orthogonal flag.
1. Store `Status` gains `unconfirmed: bool`, serialised only when true (keeps existing goldens).
2. `outcome_of` copies it to `RunOutcome.unconfirmed`; `post_run` still runs.
3. `notify.rs` uses its own key and log line.
4. `actor.rs` sets `unconfirmed: true` on the history element (elements are untyped JSON; strip it on entry, like `strip_user_paused`, so a Retry cannot inherit it).
5. `DMQueueElement.unconfirmed`, row text "Couldn't confirm, run Verify" with a warning colour. `DMStatus` is unchanged, so the Failed/Retry todo is not made harder.

**Shared table:** put pure line rules in `gamelib-core` (all three store crates reach it) with a live `OutputSink` wrapper in each runner; `gamelib-app/repair.rs` can add a `gamelib-core` path dependency (its Cargo.toml says it is a small leaf, so update that comment), or keep Verify's `read_*` and share only the marker constants.

## 6. Steam bridge Verify

- A skipped depot: `outcome.skipped_depots` (from `skippedDepots`, `maintenance/update.rs:494-506`). `maintenance/verify.rs:403-411` answers `repaired: null` when a depot was skipped and nothing was repaired.
- `orchestrate/maintenance.rs:143-177` `settle_verify` logs "partly checked" and then **omits** `repaired`.
- `repair.rs` `ended()` Steam arm: `None => Ended::Finished` (same shape as Mac Steam's validate), so the word is lost there.
- Fix: add `partial: true` in `settle_verify`; a new `Ended`/`VerifyOutcome` (e.g. `PartlyChecked`) with its own `Text`; add it to `VerifyResult` (`common/types.ts:233`) and `verifyBody` (`ActionOutcomeNotice/index.tsx:50-96`). A run that repaired something AND skipped a depot still says "Repaired damaged files".

## 7. Pitfalls

- **P1. Retrying a failed update can build corrupt files** [INFERRED]. legendary and gogdl patch by reading ranges of the old file; after a partial run some files are already new, and writes are not hash-checked. legendary has `--disable-patching` (`cli.py:2842`, `core.py:1496`: full re-download). Consider it for a retry, or tell the user to Verify.
- **P2.** legendary's resume file lists a file as done when its close succeeded, even if a chunk write failed (`manager.py:~575-582`). Matters only for a killed or stalled run.
- **P3.** A nonzero exit replaces `stderr` with the exit text, so "disk full" for gogdl exit 2 / legendary exit 1 also needs the live scan.
- **P4.** `install_state`, `clear_baseline`, `post_run`, the `Finished ...` log lines and the shortcuts must not run for a failed verdict.
- **P5.** Verify's existing `read_*` also read the windowed result; a dropped line gives `unconfirmed` (safe), not success.
- **P6.** Do not treat a missing success line as failure, and do not match `Download complete` or `Finished installation process` alone as success.

## 8. Tests

| Store | Stub and fixtures | Needed |
|---|---|---|
| all | `gamelib-{legendary,gog,nile}/src/bin/*_stub.rs` (feature `harness`); `tests/fixtures/transcripts/*/chunks.json` | new cases per table row |
| gog | stub replays `chunks.json` + `meta.json` (`authFile` is the precedent for a side effect) | a `meta.json` key that writes the manifest; recorded install/update cases have no success line, so without it they read unconfirmed |
| nile | stub can already write `installed.json` (`nile_stub.rs:124-131`) | also write `manifests/<id>.raw` (a small hand-built manifest) and game files / `.patch`; rollback tests |
| legendary | stub replays only; recorded transcripts hold `All done!` / `Download size is 0` | stub writes `installed.json` for rollback tests; add `--skip-uninstaller` to golden argv |
| goldens | `tests/fixtures/golden/{install,flows}` script many runs with empty output; `golden/repair/` | those done answers become unconfirmed: add proof lines or record `deltas.json` entries |
| history, UI | `gamelib-downloads/tests/fixtures/golden/{queue,run}`, `status.ts` jest tests | unconfirmed flag and notification key |

Commands: `cargo test -p gamelib-<crate> --features harness 2>&1 | tail -40`; frontend `pnpm test <path> 2>&1 | tail -40`; then i18n gates for the new `gamelib:` keys. Security: paths from the manifest are the one new untrusted input (section 4); log no paths or helper text (the existing rule in `repair.rs`).

Live check (todo): install from each store onto a small volume that fills. Expect legendary/nile to fail before start unless the volume fills **during** the run (both check space first).

## Open questions

1. Amazon size check after an update: the locked rule covers every manifest file, but a user- or game-modified unchanged file then fails every update (nile will not re-fetch it). Options: apply "every file" to installs, and on updates only to files that changed between the two manifests; or fail and send the user to Verify. Needs an operator answer.
2. nile prints nothing for disk full mid-run. To "name a full disk", GameLib can only infer it (free space near zero when the check fails). Acceptable?
3. legendary Retry cannot carry on after a completed-with-errors run (allowed by "where the store's tool can"). Is a full re-download fine, including its full-size space check?
4. For GOG the "known success line" is really "manifest written". Confirm that reading of decision 1.
5. Is the Linux-GOG update deletion worth a pre-run guard (or a todo)?
6. Not checked: whether any path outside the download queue calls the store `update` ops and treats `done` as success; Windows ENOSPC text; which compression Amazon manifests really use.

## Sources

- Primary: helper source at the pinned tags (GitHub codeload, extracted to a temp folder, never executed; one isolated `python -I` script decoded the protobuf descriptor); GameLib source at `main` 5f3517b597.
- No web search or secondary sources were used.

**Valid until:** the helper pins in `meta/releaseTags.ts` change.
