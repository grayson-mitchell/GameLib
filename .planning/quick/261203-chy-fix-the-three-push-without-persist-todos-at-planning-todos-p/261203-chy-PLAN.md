---
phase: quick-261203-chy
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlib/src/groups.rs
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steamlib/src/refresh.rs
  - src-tauri/crates/gamelib-steamlib/src/owner.rs
  - src-tauri/crates/gamelib-steamlib/src/persist.rs
  - src-tauri/crates/gamelib-steamlib/src/lib.rs
  - src-tauri/crates/gamelib-steamlib/tests/resume_marker.rs
  - src-tauri/crates/gamelib-steamlib/tests/common/mod.rs
  - src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs
  - src-tauri/crates/gamelib-steamlib/tests/field_groups.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_resume.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_refresh_apply.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs
  - src-tauri/crates/gamelib-steamlib/tests/persist_window.rs
  - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/resume/deltas.json
  - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json
  - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/enrichment/deltas.json
  - .planning/todos/pending/2026-11-28-steam-resume-clear-pending-push-without-persist.md
  - .planning/todos/pending/2026-11-28-steam-init-resume-surface-push-without-persist.md
  - .planning/todos/pending/2026-11-28-steam-enrichment-push-without-library-persist.md
  - .planning/todos/completed/2026-11-28-steam-resume-clear-pending-push-without-persist.md
  - .planning/todos/completed/2026-11-28-steam-init-resume-surface-push-without-persist.md
  - .planning/todos/completed/2026-11-28-steam-enrichment-push-without-library-persist.md
files_deleted:
  - .planning/todos/pending/2026-11-28-steam-resume-clear-pending-push-without-persist.md
  - .planning/todos/pending/2026-11-28-steam-init-resume-surface-push-without-persist.md
  - .planning/todos/pending/2026-11-28-steam-enrichment-push-without-library-persist.md
autonomous: true

must_haves:
  truths:
    - "A resume marker the renderer was pushed (set by the boot surface, cleared by the resume click) is in `steam_library.json` after the coalescing window, so a window reload or a restart reads what the renderer was told"
    - "A persisted marker cannot go stale. At boot, when the manifest scan answered, a marker with no incomplete manifest, no breadcrumb key and no live install behind it is cleared in memory and on disk. An install that finished outside GameLib replaces the whole `install` object, as today"
    - "A scan that could not be answered clears nothing, and a breadcrumb or a live install is never cleared by this rule"
    - "An enriched entry is in `steam_library.json` after the window. A full enrichment pass of duration T makes at most T / 2 s + 1 library writes while games land less than 300 ms apart, and never more than one per enriched game (409 games 100 ms apart: 21 writes)"
    - "Enrichment on disk still never creates an entry for an app the library does not hold and never changes an install, resume or mac_arch key"
    - "At exit a pending change is written by the `steamlib` drain inside the one 5 s budget. A change that arrives after the shutdown token is cancelled is written before its op returns, so it neither loses its bytes nor holds the exit to the drain deadline"
    - "No recorded golden case file changes. Every case whose bytes now differ is named in a `deltas.json`, its expected bytes are built from the recording, and an unnamed difference still fails"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamlib/src/groups.rs"
      provides: "ClearPending and Surface on the coalescing schedule, and the ClearUnbacked resume op"
      contains: "ClearUnbacked"
    - path: "src-tauri/crates/gamelib-steamlib/src/reconcile.rs"
      provides: "a downloading scan that can say it was not answered, and the boot pass that clears unbacked markers"
      contains: "clear_unbacked_markers"
    - path: "src-tauri/crates/gamelib-steamlib/src/owner.rs"
      provides: "a coalesced change after shutdown writes itself"
      contains: "is_cancelled"
    - path: "src-tauri/crates/gamelib-steamlib/tests/resume_marker.rs"
      provides: "the marker's life on disk: surfaced, reloaded, resumed, finished outside, removed outside, scan not answered"
      contains: "ReconcileMode::Boot"
    - path: "src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/resume/deltas.json"
      provides: "the two resume cases the owner deliberately writes"
      contains: "resume--interrupted-clear-pushes-without-persist"
    - path: "src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json"
      provides: "the three boot cases the surface now writes, and the unbacked-marker rule"
      contains: "surface-persists-the-marker"
    - path: "src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/enrichment/deltas.json"
      provides: "the four enriched cases the owner now writes"
      contains: "enrichment--existing-entry"
  key_links:
    - from: "src/backend/storeManagers/steam/library/resume.ts (steamlibResume clearPending), library/index.ts (steamlibReconcile boot), gameMetadata.ts (steamlibApplyEnrichment)"
      to: "Owner::resume, Owner::resume_surface, Owner::apply_enrichment"
      via: "channels and reply shapes unchanged, so no TypeScript change"
      pattern: "steamlib_resume|steamlib_reconcile|steamlib_apply_enrichment"
    - from: "Owner::edit_existing_when"
      to: "persist.rs run_coalescer"
      via: "mark_library_changed with PersistClass::Coalesced"
      pattern: "mark_library_changed"
    - from: "src-tauri/src/main.rs `steamlib` exit drain"
      to: "Owner::flush"
      via: "steamlib_exit_flush, unchanged"
      pattern: "steamlib_exit_flush"
---

<objective>
Close the three push-without-persist todos. Each is an op of the Rust library owner that pushes an entry to the renderer
and never marks `steam_library` dirty:

1. `steam-resume-clear-pending-push-without-persist` (medium): the resume click.
2. `steam-init-resume-surface-push-without-persist` (minor): the boot resume surface.
3. `steam-enrichment-push-without-library-persist` (minor): the store metadata enrichment.

**Which path is live (read at `4c9fe3388`).** All three writers are already the Rust owner's, since Phase 89. The
TypeScript only calls it: `resume.ts` through `steamlibResume`, `library/index.ts` through `steamlibReconcile({ mode: 'boot' })`
and `gameMetadata.ts` `enrichOnce` through `steamlibApplyEnrichment` (89-17, `155ca8d11`). Phase 90 did not port `enrichOnce`
or `resumeInterruptedSteamInstall` themselves, and does not need to for this. So this item is Rust only.

**What the todos say that is wrong or missing:**

- The surface todo says the bytes of `resume--init-surface-scan-unavailable` change. They do not: its seed already holds
  the marker, so the surface changes no value.
- It misses three recorded cases that do change: `reconcile--crash-mid-install-incomplete`,
  `reconcile--crash-mid-update-incomplete` and `reconcile--init-sequence`. Their replay is `#[cfg(unix)]`, so a Windows run of
  the one-word fix is green and the Linux and macOS CI legs go red. Task 2 makes those replays run on Windows too.
- It says nothing is lost because the marker is derived again at every boot. Boot only ever SETS it. Measured at HEAD: a
  stored marker with no manifest and no breadcrumb behind it survives every boot, on a not-installed entry and on an installed
  one whose path and version did not change. A Refresh does not repair it either, because since 89-08 a Refresh never writes
  a resume key onto an entry it holds. Today such a marker is on disk only when another write happened to carry it. Persisting
  the surface would make that the normal case: a partial install the user removed in Steam would say "Resume Install" for
  ever. So Task 1 adds the missing half before Task 2 persists anything.
- The clear todo says a restart offers the resume again that the user just acted on. For a real interrupted install that is
  still so after the fix, and is right: the manifest or the breadcrumb is evidence, and boot surfaces it again. What the fix
  changes is the file, and the reload inside one session.
- The enrichment todo understates the effect. An entry that came back from the file without `art_cover` is fetched from the
  store again at the next boot (`games.ts` `artNeverFetched`). Persisting it ends that. And "every enriched case" is four of the
  five that push: `enrichment--absent-entry` stays as it is, because the owner never creates an entry.

**The two blocked enrichment todos are not made worse, so the enrichment part stays in.** Both describe
`enrichOnce` calling `library.set`. It no longer does. `Owner::apply_enrichment` edits only an entry it holds, so an absent app
changes nothing and writes nothing, and it merges only `OWNER_META_KEYS`, so an install that landed during the fetch is kept.
Task 3 asserts both on the bytes on disk. Both look closable since 89-17. Leave the files alone and say so in the SUMMARY.

**How many writes an enrichment pass makes.** The window closes after 300 ms of quiet and at the latest 2 s after its first
change. Five fetches run at once (`MAX_CONCURRENT_METADATA_FETCHES`). Measured in a scratch copy with paused time: 409 games 100 ms
apart (five 500 ms fetches) is 21 library writes in 41 s; 60 ms apart is 13. Games more than 300 ms apart are one write each,
the ceiling. One write of 409 entries (514 KB) took 9.7 ms median in a release build and 31 ms in debug on this machine. The
pass already writes `steam_metadata` once per game from the TypeScript, so this never more than doubles the writes. No longer
window is needed. A Refresh's own enrichment stage is inside its one write and is not affected.

**Exit.** A pending window is flushed by the `steamlib` drain (3.5 s of the 5 s budget). One hole is new: the coalescer ends when
the shutdown token is cancelled, while the sidecar lives until the children stage. An enrichment that lands in between would mark
the store dirty, take the `steamlib-persist` registrant and have no one to write it, so the exit would wait for the whole drain
budget and still lose the bytes. With up to five fetches in flight that is a likely quit, not a rare one. Task 3 closes it.

**Limits, left as they are.** A partial install removed outside GameLib while GameLib runs keeps its marker until the next
boot, as today. A library drive that is not mounted at boot reads as "no manifest", so its marker is cleared and is set again at
the first boot with the drive. `is_installed` after an interrupted update is untouched. Finding WR-07 of `89-REVIEW.md` stays open.

Purpose: the library file says what the renderer was told, and says nothing that is no longer true.

Output: three ops on the coalescing schedule, the boot rule that clears an unbacked marker, the late-change write, the golden
deltas, and the three todos closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-11-28-steam-resume-clear-pending-push-without-persist.md
@.planning/todos/pending/2026-11-28-steam-init-resume-surface-push-without-persist.md
@.planning/todos/pending/2026-11-28-steam-enrichment-push-without-library-persist.md
@src-tauri/crates/gamelib-steamlib/src/groups.rs
@src-tauri/crates/gamelib-steamlib/src/persist.rs
@src-tauri/crates/gamelib-steamlib/src/refresh.rs

Measured while planning (2026-12-03, this machine, a scratch copy of the crate at `4c9fe3388`; the repo was not edited):

- `cargo test -p gamelib-steamlib` is green at HEAD and takes under a minute once built. `golden_reconcile` has 3 tests on
  Windows; 4 more are `#[cfg(unix)]`.
- With the gates removed and the separator handling of Task 2, all 7 pass on Windows at HEAD (21 recorded cases).
- The whole change of this plan was prototyped. All golden replays pass, and `cargo +1.99.1 clippy -p gamelib-steamlib
  --all-targets -- -D warnings` (the pinned toolchain, installed here) is clean. Only these cases moved:

| Recorded case | Why its bytes move |
| --- | --- |
| `resume--interrupted-clear-pushes-without-persist` | the clear is written |
| `resume--init-surface-acf-scan-only` | the marker is written |
| `reconcile--crash-mid-install-incomplete` (steps 0 and 1) | the marker is written; step 1 finds nothing to change |
| `reconcile--crash-mid-update-incomplete` (step 0) | the marker is written; step 1's bytes are the recorded ones |
| `reconcile--init-sequence` (step 0) | the same |
| `enrichment--existing-entry`, `--delisted`, `--metadata-written-during-fetch` | the entry is written |
| `enrichment--install-moved-during-fetch` | already a delta on the entry; now its bytes too |

- In every recorded step, `files.steam_library` rendered with `gamelib_store::json::to_store_bytes` has exactly the recorded
  `fileSha256.steam_library`. So the expected file of a delta is that recorded file with its `games` replaced, and the check that
  the recorded file renders to its recorded digest ties the expectation to the recording.
- Nothing outside `gamelib-steamlib` implements `ReconcileFs` or matches on `ResumeOp`.
- `src/backend/testUtils/steamLibOracle/__tests__/harness.test.ts` is already red on Windows (2 tests), so it is in no verify
  below. `steamLibPortComplete.test.ts` is green; it scans Rust files for names it forbids (`restoreLocalSteamLibrary`,
  `macArchCheckNeeded` and others), so do not use those in the new test file.
- Formatter: `npx prettier --file-info` answers `"inferredParser": null` for the `.rs` files and `"ignored": true` for every
  `deltas.json` and everything under `.planning/`. Prettier formats no path this plan writes, so no `<verify>` carries a prettier
  check. `cargo fmt --check` is the formatter.

Sibling 261203-chz edits this crate's `session.rs`, `golden_session.rs` and `golden/session/`. No file overlaps and no behaviour is
shared. Use these commit prefixes: `test(quick-261203-chy): ...`, `fix(quick-261203-chy): ...`, `docs(quick-261203-chy): ...`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Boot clears a resume marker that nothing on disk backs</name>
  <files>src-tauri/crates/gamelib-steamlib/src/groups.rs, src-tauri/crates/gamelib-steamlib/src/reconcile.rs, src-tauri/crates/gamelib-steamlib/tests/resume_marker.rs, src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs, src-tauri/crates/gamelib-steamlib/tests/field_groups.rs, src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs, src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs, src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json</files>
  <read_first>
    - `src/groups.rs` 222-380: `RESUME_GROUP_KEYS`, `ResumeOp`, `persist_class`, `truthy`, `install_obj_mut`, `Owner::resume`, `breadcrumb_app_ids`.
    - `src/reconcile.rs`: the module doc, the `ReconcileFs` trait (~150), `impl ReconcileFs for SteampollFs` (~190), `reconcile_with`, `resume_surface` (~590-685).
    - `gamelib-steampoll/src/acf_copies.rs` `scan_downloading_app_ids` and `acf_state.rs` `steam_libraries` (read only: sibling 261203-ci0 edits `acf_copies.rs`).
    - `tests/boot_bounds.rs` (its `ScriptedRoots` is the model for the new file's reader) and `tests/golden_reconcile.rs` from `struct ScriptedFs` to the end.
    - `src/backend/storeManagers/steam/gameInstallDepot.ts` ~530-616: why a same-session cancel always has breadcrumb keys.
  </read_first>
  <behavior>
    New file `tests/resume_marker.rs`. A scripted `ReconcileFs` holds the scan answer (`Option`), one installed map per source and the breadcrumb answer. Every test seeds `steam_library`, opens an owner, runs one `ReconcileMode::Boot`, flushes, and reads the marker from the FILE as well as from the owner.

    RED at HEAD (both measured):
    - A stored not-installed entry with `install: { steamResumePending: true }`, scan answers "nothing": the marker is `false` in memory and on disk, the entry is pushed once, it is not in `reply.surfaced` and no notification goes out. A second boot over the same disk moves no `rev` and pushes nothing.
    - A stored installed entry with the marker, whose bottle copy is on disk with the same path and version: the marker is `false`, and `is_installed` and every other install key are unchanged.

    Controls, green before and after:
    - The scan still lists the app: it is surfaced and stays `true`.
    - The entry carries the breadcrumb keys and its manifest is not installed: it is surfaced and keeps all four keys. Also the half-written shape with only one of the two directory keys: left as it is.
    - The app is in `in_flight`: left as it is.
    - The scan was not answered (`None`): left as it is.
    - The app finished installing outside GameLib (the installed map has it): `install` is the manifest's facts with no resume key.

    The real reader, `SteampollFs` over a `FakeHome`: a `libraryfolders.vdf` that cannot be read (a directory in its place, as `world::write_world` does) answers `None`; a missing one answers `Some` of an empty list; an incomplete manifest is listed.

    `resume_ops_touch_only_resume_keys` in `tests/field_groups.rs` also draws the new op.
  </behavior>
  <action>
RED commit. Change `ReconcileFs::downloading` to answer an `Option` of the list. `None` means the scan was not answered: it
says nothing about the disk. Update the doc line ("A failed scan is empty") to that. `SteampollFs` answers `None` when
`steam_libraries` in its strict form is an error, else the list `scan_downloading_app_ids` gives; `gamelib-steampoll` is not touched.
In `resume_surface` keep the answer in one `Option` and treat `None` as an empty list for now, so nothing behaves differently yet.
Adapt the three scripted readers: `boot_bounds.rs` answers an empty list, `golden_write_sites.rs` keeps its panic, and
`golden_reconcile.rs` answers `None` for the call the oracle left unscripted (that recorded call rejected) and the list
otherwise. Add `tests/resume_marker.rs`. Run it, keep the two failing lines for the SUMMARY, and commit it as
`test(quick-261203-chy): pin a resume marker that nothing on disk backs (RED)`.

GREEN commit:

- `groups.rs`: a new variant `ResumeOp::ClearUnbacked`, `PersistClass::Coalesced`. Its edit runs under the owner's lock and
  changes the entry only when the marker is set and neither `steamResumeTargetSteamappsDir` nor `steamResumeInstalldir` is. Then it
  sets `steamResumePending` to `false`, as `Clear` and `ClearPending` do; otherwise it is a no-op. Put the predicate in one
  `pub(crate)` function, because the boot pass selects with it too. The check must be in the edit itself, not only in the
  selection: an install the user starts right after boot writes its breadcrumb between the two. Do not add it to the wire ops in
  `dispatch.rs`: only the boot pass may call it.
- `reconcile.rs`: at the end of `resume_surface`, when every step ran and the scan was answered, call a new private
  `clear_unbacked_markers`. It collects, under one hold of the lock, the entries the predicate selects that are neither in the
  scan's list nor in `in_flight`, releases the lock, then runs `ClearUnbacked` on each and logs one line per app (the app id and
  fixed text, no path and no title). It announces nothing and adds nothing to `surfaced`. All of it is one coalesced write.
- Doc comments: the `Boot` bullet of the `reconcile.rs` module doc, and the doc of `resume_surface`. Say why a marker needs the
  second half (a persisted marker outlives its manifest; a Refresh writes no resume key), why an unanswered scan clears nothing, and
  that a marker cleared while a library drive is away is set again from its manifest.
- `golden/reconcile/deltas.json`: add `boot-clears-an-unbacked-resume-marker` with the reason, the sentence that no recorded case
  has such a marker, and the name of the test file. Add the id to the list in
  `the_recorded_deltas_are_the_ones_the_replays_account_for`. Tabs, as the file has.

Commit as `fix(quick-261203-chy): clear a resume marker at boot when nothing on disk backs it`. No task, timer or spawn is added, so the
shutdown contract has nothing new to register: the pass already runs inside the reconcile's own bound and registrant.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -p gamelib-steamlib --test resume_marker --test boot_bounds --test field_groups --test golden_reconcile --test golden_resume --test golden_write_sites && cargo fmt -p gamelib-steamlib --check</automated>
  </verify>
  <done>The two rows that were red pass, every control passes, no recorded golden changed, and the RED and GREEN commits exist.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The resume click and the boot surface reach steam_library.json</name>
  <files>src-tauri/crates/gamelib-steamlib/src/groups.rs, src-tauri/crates/gamelib-steamlib/tests/common/mod.rs, src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs, src-tauri/crates/gamelib-steamlib/tests/golden_resume.rs, src-tauri/crates/gamelib-steamlib/tests/resume_marker.rs, src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/resume/deltas.json, src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json</files>
  <read_first>
    - `tests/golden_reconcile.rs` in full, above all `norm_value`, `Expect::library`, `Expect::files`, `mod world`, `seeded`, `replay`, `boot_once` and the `init` replay of golden/resume.
    - `tests/golden_resume.rs`: the byte compare at the end of the replay, and the header.
    - `tests/common/mod.rs`: `delta_ids`, `map_strings`, `sha_normalised`, `golden_events`.
    - `tests/fixtures/golden/resume/resume--interrupted-clear-pushes-without-persist.json` and `resume--init-surface-acf-scan-only.json` (the shape of `files`, `fileSha256`, `libraryAfter`, `entryAfter`).
  </read_first>
  <behavior>
    - Step 1, green at HEAD: the four `#[cfg(unix)]` replays of `golden_reconcile.rs` run and pass on Windows (7 tests in the file, `golden reconcile: compared 21 floor 21` printed).
    - Golden replays, RED before the fix: for the five cases of the table in the context, the file after each step holds what the recorded library held (`libraryAfter`, or the seed with `entryAfter`), the first step makes one library write, and the digest differs from the recorded one in at least one step. Every other case must still have the recorded digest, and a case whose recorded file and library disagree but which no `deltas.json` names fails the replay.
    - `resume--init-surface-scan-unavailable` is not a delta and stays byte-identical.
    - In `resume_marker.rs`, RED before the fix:
      - a surfaced marker is in the file once the window closed, an owner reopened over the same profile serves it, and a boot of that owner whose scan answers "nothing" clears it on disk (the whole life of a marker whose install was removed outside);
      - a `ClearPending` is in the file once the window closed (paused time, `COALESCE_TRAILING_MS`), and a reopened owner serves `false`;
      - a boot that surfaces three apps makes one library write.
  </behavior>
  <action>
Commit 1, test only: make the reconcile replays run on every OS. Remove the `#[cfg(unix)]` attributes and the file's
`cfg_attr(not(unix), allow(...))`. The recordings are POSIX, so add two small functions and use them at every place that now
replaces the profile root: one turns a string the owner holds into the recorded spelling (the profile root becomes `<HOME>` and, on
Windows, the backslashes of a string that starts with `<HOME>` become slashes), the other is its inverse for the seeds. The digest of
a file on Windows is taken from the parsed file mapped through the first function and rendered with `to_store_bytes`, because the
escaped backslashes are in the text; on unix keep `sha_normalised` over the raw text, which is the stronger check. The library path
written into `libraryfolders.vdf` needs its backslashes doubled. Correct the sentence of the file header that says the replays run on
unix. This commit must be green before any other change of this task: it proves the harness, not the fix. Commit as
`test(quick-261203-chy): run the reconcile golden replays on Windows too`.

Commit 2, RED. In `tests/common/mod.rs` add a helper that takes a step and a list of games and returns the `steam_library` text the
step leaves when the owner writes those games: the recorded `files.steam_library` with `games` replaced, rendered with
`to_store_bytes`. It first asserts that the recorded file itself renders to the recorded digest. Use it as the expectation for the
library bytes:

- `golden_reconcile.rs`: for every case the expected digest is the helper's over `libraryAfter`. For a case that is not a named
  delta, assert that this equals the recorded digest, so a difference cannot pass unnamed. For a delta, the write count is one for
  a step whose bytes moved, and at least one step must differ from the recording. The `init` cases of golden/resume take the same
  rule with golden/resume's own deltas.
- `golden_resume.rs`: read `delta_ids("resume")`, assert it is exactly the two ids, and for the clear case expect the helper's text
  over the seed with `entryAfter` in place.
- `golden/resume/deltas.json` is new: keys `resume--init-surface-acf-scan-only` and
  `resume--interrupted-clear-pushes-without-persist`. Each reason says what the TypeScript did, what the owner does, that this
  quick id decided it, and the todo it closes. `slice_cases` and the oracle harness both skip that file name.
- `golden/reconcile/deltas.json`: add `surface-persists-the-marker`. Its reason names the three case ids, and the test asserts
  that it names exactly the ones the replay treats as deltas. Add it to the recorded list too.

No recorded case file and no `MANIFEST.json` is edited, and nothing is recorded again. Add the three `resume_marker.rs` tests. Commit
as `test(quick-261203-chy): expect the resume clear and the boot surface on disk (RED)`.

Commit 3, GREEN. In `ResumeOp::persist_class` put `ClearPending` and `Surface` on `PersistClass::Coalesced`. Rewrite the doc of both
variants: the pushed value is on disk after the window, and the marker's end is `ClearUnbacked`, an install op or `Clear`. Correct the
header of `golden_resume.rs`, which says the clear is not persisted. Commit as
`fix(quick-261203-chy): write the resume clear and the boot surface to steam_library`.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -p gamelib-steamlib --test golden_reconcile --test golden_resume --test resume_marker --test boot_bounds && cargo fmt -p gamelib-steamlib --check && CHANGED=$(git diff --name-only 4c9fe3388 -- crates/gamelib-steamlib/tests/fixtures) && test -z "$(echo "$CHANGED" | grep -v '/deltas\.json$')"</automated>
  </verify>
  <done>`golden_reconcile` runs 7 tests on Windows with 21 cases compared, the five named cases expect the written bytes, the marker's life on disk is pinned from surface to removal, and only `deltas.json` files changed under `fixtures`.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Enrichment reaches steam_library.json, a change after shutdown writes itself, and the todos close</name>
  <files>src-tauri/crates/gamelib-steamlib/src/refresh.rs, src-tauri/crates/gamelib-steamlib/src/owner.rs, src-tauri/crates/gamelib-steamlib/src/persist.rs, src-tauri/crates/gamelib-steamlib/src/lib.rs, src-tauri/crates/gamelib-steamlib/tests/golden_refresh_apply.rs, src-tauri/crates/gamelib-steamlib/tests/persist_window.rs, src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/enrichment/deltas.json, .planning/todos/pending/2026-11-28-steam-resume-clear-pending-push-without-persist.md, .planning/todos/pending/2026-11-28-steam-init-resume-surface-push-without-persist.md, .planning/todos/pending/2026-11-28-steam-enrichment-push-without-library-persist.md, .planning/todos/completed/2026-11-28-steam-resume-clear-pending-push-without-persist.md, .planning/todos/completed/2026-11-28-steam-init-resume-surface-push-without-persist.md, .planning/todos/completed/2026-11-28-steam-enrichment-push-without-library-persist.md</files>
  <read_first>
    - `src/refresh.rs`: the last section of the module doc and `apply_enrichment`.
    - `src/owner.rs`: `flush`, `edit_existing_when`, `after_op`. `src/persist.rs`: the module doc, `mark_library_changed`, `hold_pending`, `write_now`, `run_coalescer` (what happens on a cancelled token).
    - `gamelib-core/src/shutdown.rs`: `ExitBudget`, `Shutdown::drain`, `run_exit`. `src-tauri/src/main.rs` ~1000-1012: the `steamlib` drain.
    - `tests/persist_window.rs`: `settle`, `open_one`, `a_pending_write_holds_a_registrant_until_it_lands`. `tests/golden_refresh_apply.rs` from `replay_enrichment` to the end.
  </read_first>
  <behavior>
    In `tests/persist_window.rs`:
    - RED at HEAD: after the shutdown token is cancelled and the coalescer has ended, an `install_set` with `PersistClass::Coalesced` is on disk when the op returns, the owner is not dirty, and (once the mirror writer is idle) `drain(ZERO)` names nothing. The same for an enrichment once it is coalesced.
    - RED at HEAD: 409 distinct entries enriched 100 ms apart (paused time advanced in 10 ms steps with `settle`, so the coalescer's timers fire in order) make at least 1 and at most 41 s / 2 s + 1 = 21 library writes. Nothing is dirty 3 s after the last one, and the file holds all 409 titles. Measured: 21.
    - RED at HEAD: 10 enrichments 1 s apart make exactly 10 writes, the ceiling of one per game.
    - RED at HEAD: an enrichment followed at once by `flush(ExitBudget::DEFAULT.drain_budget())` answers true in less than that budget, and an owner reopened over the same profile serves the enriched title.

    In `golden_enrichment_replays_every_recorded_case`, RED before the fix: the four cases of the table are dirty after the op and not yet written, one flush is one write, and the file is the helper's text over the seed library with the case's expected entry. For `install-moved-during-fetch` that entry holds the LIVE install group, so the bytes prove that an install which landed during the fetch is kept on disk. `absent-entry`, `fetch-failed`, `no-data` and `stale-twice` are not dirty, write nothing and keep the recorded digest.
  </behavior>
  <action>
Change after shutdown, RED then GREEN. Add the first test for `install_set` and commit it as
`test(quick-261203-chy): pin a library change that arrives after the shutdown token (RED)`. In `Owner::after_op`, write before the
op returns also when the class is `Coalesced` and the shutdown token is cancelled: from then on there is no coalescer. The order is
safe with no new lock, because the change is marked before the check, and a token cancelled after the check still has the
coalescer's last write ahead of it. The write goes through `write_logged`, so a store that cannot be written releases the registrant
as today. Say in the `after_op` doc and in the schedule section of `persist.rs` why this exists: the sidecar outlives the drains, and a
late change would hold `steamlib-persist` to the drain deadline and then be lost. Commit as
`fix(quick-261203-chy): write a library change that arrives after the coalescer ended`.

Enrichment, RED then GREEN. Put the other window tests and the enrichment half of the first one in. In `golden_refresh_apply.rs`
split the meaning of "delta" into two named lists: the cases whose ENTRY differs from the TypeScript (the two there are today) and the
cases the owner now WRITES (the four of the table). Assert that together they are exactly the keys of `golden/enrichment/deltas.json`.
In that file add keys for `enrichment--delisted`, `enrichment--existing-entry` and `enrichment--metadata-written-during-fetch`,
and extend the reason of `enrichment--install-moved-during-fetch`: the TypeScript pushed the entry and left `steam_library` alone, so a
quit lost it and the next boot fetched the game again; the owner writes it on the coalescing schedule; this quick id and the todo.
Keep the keys sorted and the tabs. Commit as `test(quick-261203-chy): expect an enriched entry on disk, within a write bound (RED)`.
Then put `apply_enrichment` on `PersistClass::Coalesced`. Rewrite its doc and the enrichment section of the `refresh.rs` module doc:
what it writes, what it can never write (an absent entry, an install, resume or mac_arch key), and the write bound of a full pass
with the measured number. In `persist.rs` and in both places of `lib.rs` that describe the classes, say that no op of the owner pushes
without persisting any more and that `Skip` is what the tests load a library with. Keep the variant: the tests use it. Commit as
`fix(quick-261203-chy): write an enriched entry to steam_library on the coalescing schedule`.

Then run the full suite of the crate, the pinned clippy, and a check of `gamelib-steamsvc`, which depends on it.

Close the todos, as one commit. `git mv` the three files to `.planning/todos/completed/` and append `## Resolution (2026-12-03)` to
each, in the shape of the other completed todos: the quick id, the commits, what changed, and what was wrong in the todo itself (the
list in the objective). In the surface todo name the three reconcile cases it missed, the case it named wrongly, and the rule that
clears an unbacked marker. In the enrichment todo give the write bound and the change after shutdown. Do not touch the two blocked
enrichment todos. Run `graphify update .` from the repository root (its output is gitignored, so stage nothing from it) and
`pnpm -s planning-gates`. Commit exactly the three moves as `docs(quick-261203-chy): close the three push-without-persist todos`.
Never touch STATE.md, ROADMAP.md or BATCH.json, and do not push.

In the SUMMARY say: the RED lines of each task; that both blocked enrichment todos look closed since 89-17 and that the goldens now
prove it on disk, so a person can move them; and that nothing here was run in the live app.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -p gamelib-steamlib --no-fail-fast && cargo check -p gamelib-steamsvc && cargo +1.99.1 clippy -p gamelib-steamlib --all-targets -- -D warnings && cargo fmt -p gamelib-steamlib --check && cd .. && CHANGED=$(git diff --name-only 4c9fe3388 -- src-tauri/crates/gamelib-steamlib/tests/fixtures) && test -z "$(echo "$CHANGED" | grep -v '/deltas\.json$')" && pnpm exec jest src/backend/__tests__/steamLibPortComplete.test.ts && pnpm -s planning-gates && test "$(ls .planning/todos/completed/2026-11-28-steam-*push-without-*persist.md | wc -l)" -eq 3 && ! ls .planning/todos/pending/2026-11-28-steam-*push-without-*persist.md 2>/dev/null</automated>
  </verify>
  <done>The four enriched cases are written once per window, 409 enrichments make at most 21 writes, a change after the shutdown token is on disk when its op returns, the whole crate suite and clippy are clean, and the three todos are in `completed/` with a Resolution.</done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high. No threat here is high.

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam's manifests on disk -> library owner | `appmanifest_*.acf` and `libraryfolders.vdf` are written by another program, can be missing, half-written or on a drive that is away, and decide which marker is kept |
| Sidecar -> `steamlib_apply_enrichment` | store metadata from the network, merged into entries that are now written to disk |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-chy-01 | Tampering | a persisted `steamResumePending` whose install is gone | medium | mitigate | `clear_unbacked_markers` at boot; `resume_marker.rs` pins surface, reload, removal outside and completion outside, read from the file |
| T-chy-02 | Tampering | a scan that failed is taken for "nothing is downloading" | medium | mitigate | `ReconcileFs::downloading` answers `None` for an unreadable library list, and `None` clears nothing. Breadcrumb keys are checked again inside the edit, under the lock. A drive that is away clears a marker that its manifest sets again (accepted) |
| T-chy-03 | Tampering | enrichment writing an install revert or an absent app to disk | medium | mitigate | `apply_enrichment` merges `OWNER_META_KEYS` into a held entry only; the replays of `install-moved-during-fetch` and `absent-entry` compare the bytes on disk |
| T-chy-04 | Denial of service | write amplification of a library-wide enrichment pass | low | mitigate | the 300 ms and 2 s window; the 409-entry test fails above 21 writes for 41 s |
| T-chy-05 | Denial of service | a late enrichment holds `steamlib-persist` until the 3.5 s drain deadline on quit | medium | mitigate | a coalesced change after the token is cancelled is written before its op returns; the test drains the registry at zero |
| T-chy-06 | Tampering | `apply_enrichment` accepts an `app_name` other than its appId (`89-REVIEW.md` WR-07, open) | low | accept | the only caller, `enrichOnce`, sends its own appId with a game built from that entry, and any later write already put the entry on disk. Not changed here |
| T-chy-07 | Information disclosure | the new log line | low | mitigate | app id and fixed text only, no path and no title |

No package is installed and no dependency changes, so there is no supply-chain row.
</threat_model>

<verification>
- `cd src-tauri && cargo test -p gamelib-steamlib --no-fail-fast` is green, with `golden_reconcile` running 7 tests on Windows.
- `cargo fmt -p gamelib-steamlib --check` and `cargo +1.99.1 clippy -p gamelib-steamlib --all-targets -- -D warnings` are clean.
- Under `tests/fixtures` only `deltas.json` files differ from `4c9fe3388` (261203-chz may add `golden/session/deltas.json`).
- `pnpm -s planning-gates`: 12/12.
- If parallel rustc processes run out of memory on this machine, add `-j 2` to the cargo commands.
- Not covered: the live app. The exit drain itself is unchanged and has its own tests in `src-tauri/src/steamlib_dispatch.rs`.
</verification>

<success_criteria>
- The three ops that pushed without persisting are on the coalescing schedule, and no op of the owner pushes without persisting.
- A resume marker on disk always has a manifest, a breadcrumb or a live install behind it after a boot whose scan was answered.
- The number of library writes of an enrichment pass is bounded and pinned, and a quit during one neither loses the last change nor waits for the drain deadline.
- Every deliberate difference from the recordings is named with its reason in `deltas.json`, and no recording changed.
- The three todos are closed with what they had wrong, and the two blocked enrichment todos are untouched.
</success_criteria>

<output>
Create `.planning/quick/261203-chy-fix-the-three-push-without-persist-todos-at-planning-todos-p/261203-chy-SUMMARY.md` when done.
</output>
