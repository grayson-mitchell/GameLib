---
phase: quick-261204-wqi
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steamlib/src/groups.rs
  - src-tauri/crates/gamelib-steamlib/src/lib.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs
  - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json
  - .planning/todos/completed/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md
files_deleted:
  - .planning/todos/pending/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md
autonomous: true
requirements: ["quick:261204-wqi"]

estimate:
  # T1 tracer 55k (reader + diff + writer + one real-manifest test in gamelib-steamlib, a cold crate test compile)
  # + T2 40k (derived golden expectation in the reconcile replay and the boot composition, deltas.json, the whole
  # crate run) + T3 12k (todo move + Resolution, planning-gates).
  # estimate-calibration 2026-12-04: factor 1, 0 samples, confidence low.
  tokens: 107000
  raw_tokens: 107000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A focus or boot install-state diff over an installed entry whose native Steam manifest exists but is not fully installed (StateFlags 1026, no bit 4) writes is_installed false and install {steamResumePending: true}: in memory, in its one pushGameToLibrary, and in steam_library on disk after the coalescing flush (D-01)"
    - "An installed entry with no manifest at all is still cleared to install {} exactly as before (D-01)"
    - "An installed entry whose only not-fully-installed manifest sits in the bottle or bridge root is cleared to install {}: the marker's evidence is the native scan, the same evidence the boot surface sets it from and clear_unbacked_markers keeps it by (Claude's discretion, recorded in the delta)"
    - "An entry that is already not installed is left untouched by the diff (no push, no write), whatever its manifest says"
    - "reconcile--crash-mid-update-incomplete's focus step and its composed boot now leave install {steamResumePending: true}; the expectation is derived from the frozen recording, no recording file changes, and deltas.json names exactly the cases whose bytes move (D-02)"
    - "The groups.rs per-group property test covers the new clear: nothing outside the install group moves, and install is exactly {steamResumePending: true} (D-03)"
    - "The todo is in .planning/todos/completed/ with a Resolution section and is gone from pending/"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamlib/src/reconcile.rs"
      provides: "SourceRead and ReconcileFs::read_source (one manifest pass yields the fully installed map and the not-fully-installed appIds); Maps.native_incomplete; the NotInstalled branch choosing the resumable clear"
      contains: "native_incomplete"
    - path: "src-tauri/crates/gamelib-steamlib/src/groups.rs"
      provides: "write_cleared_resumable and its property-test arm"
      contains: "write_cleared_resumable"
    - path: "src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs"
      provides: "the real-manifest tracer test; CLEAR_KEEPS_MARKER_CASES; the derived expectation in replay() and in the boot composition"
      contains: "CLEAR_KEEPS_MARKER_CASES"
    - path: "src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json"
      provides: "the reconcile-clear-keeps-the-resume-marker delta"
      contains: "reconcile-clear-keeps-the-resume-marker"
    - path: ".planning/todos/completed/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (quick 261204-wqi, 2026-12-04)"
  key_links:
    - from: "src-tauri/crates/gamelib-steamlib/src/reconcile.rs (SteampollFs::read_source)"
      to: "Maps.native_incomplete"
      via: "read_maps calls fs.read_source for each root; the native root's incomplete set is kept"
      pattern: "read_source"
    - from: "src-tauri/crates/gamelib-steamlib/src/reconcile.rs (Verdict::NotInstalled)"
      to: "src-tauri/crates/gamelib-steamlib/src/groups.rs (write_cleared_resumable)"
      via: "the diff's edit closure picks write_cleared_resumable when the entry's key is in maps.native_incomplete, else write_cleared"
      pattern: "write_cleared_resumable"
    - from: "src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs (CLEAR_KEEPS_MARKER_CASES)"
      to: "src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json"
      via: "the_recorded_deltas_are_the_ones_the_replays_account_for checks the reason names exactly the constant's cases"
      pattern: "reconcile-clear-keeps-the-resume-marker"
---

<objective>
Keep `install.steamResumePending` when the Steam install-state diff clears a game whose manifest exists but is not
fully installed, so the "An interrupted install for {{game}} is ready to resume" offer the boot surface has just shown
still has its Resume Install button after the diff that the owner runs straight after it (A6).

Locked user decision (from the orchestrator; there is no CONTEXT.md, so D-01..D-03 number its parts):

- **D-01.** When the diff clears an entry whose Steam manifest EXISTS but is not fully installed (for example
  StateFlags 1026 after a kill mid-update), it writes `is_installed: false` and `install: { steamResumePending: true }`.
  It writes `install: {}` only when NO manifest exists. This intentionally diverges from the copied TS behaviour (D-20).
- **D-02.** It is a golden update: the affected goldens' expected bytes change, and a `deltas.json` entry records the
  delta in the shape of the existing entries (`boot-runs-install-diff`, `surface-persists-the-marker`).
- **D-03.** The groups.rs per-group property test's "one named exception" for `install_clear` gets its comment and
  expectation updated for the new clear.

Claude's discretion, decided here: "a manifest exists" means a not-fully-installed manifest (StateFlags present,
bit 4 clear) in the **native** libraries. That is exactly the evidence the marker already lives by: the boot surface
sets it from `downloading()` (`scan_downloading_app_ids`, native only) and `clear_unbacked_markers` keeps it only while
that scan lists the app. A marker written for a bottle- or bridge-only manifest would be cleared again by the next boot
as unbacked, and the resume path (`locateDownloadingTarget`) looks in the native libraries. The tracer test pins the
bottle case, and the delta's reason says so.

Facts established during planning, which the executor confirms rather than re-derives:

- **Only `reconcile--crash-mid-update-incomplete` moves.** A scan of all 21 recordings finds exactly one focus or
  restore step that flips an installed entry while a native not-fully-installed manifest exists for it: that case's
  step 1 (app 1000). The todo and the decision also expected `reconcile--init-sequence`'s third game to move. It does
  not. That game (3000) is already `is_installed: false` (with the marker the surface set) at both steps, so the
  diff's "only a flip changes anything" guard never reaches it, and its marker survives untouched. The entry that step
  does flip (2000) has no manifest, so it stays `install: {}`. The decision's rule is implemented in full; only the
  prediction about init-sequence's bytes was wrong. Task 2's assertions make the moved set explicit, so if the replay
  disagrees the run fails and names the case.
- **The recordings are frozen.** The reconcile oracle is gone (only `src/backend/testUtils/steamLibOracle/harness.ts`
  remains), and every existing delta keeps the recorded files and derives the expected bytes in the replay. This
  "golden update" does the same. No file under `tests/fixtures/` changes except `deltas.json`.
- **No TypeScript change is needed.** The owner holds the diff (`steamlibReconcile` in
  `src/backend/storeManagers/steam/mirror/libraryShims.ts` calls Rust). The TS readers already handle the new state
  correctly. `MainButton.tsx` shows "Resume Install" only for `!is_installed && install.steamResumePending`, which is the
  new state; the boot surface's installed-plus-marker state never showed it. `hasStatus.ts` threads `steam-incomplete`,
  and `SteamGame.install()` (`gameInstall.ts`) routes a pending entry to `resumeInterruptedSteamInstall`, which
  locates its target on disk (`locateDownloadingTarget`), not from `install_path`.

Purpose: the resume offer the user is shown at boot stays actionable instead of being wiped within milliseconds.
Output: the diff's resumable clear in gamelib-steamlib, its tests, the golden delta, and the closed todo.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.planning/todos/pending/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md
@src-tauri/crates/gamelib-steamlib/src/reconcile.rs
@src-tauri/crates/gamelib-steamlib/src/groups.rs
@src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs
@src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json

<interfaces>
Extracted during planning. Use these rather than exploring the files again.

reconcile.rs:
- `pub type InstalledMap = HashMap<String, InstalledAcf>;` keyed by the decimal appId from `parse_int_prefix`.
- `pub trait ReconcileFs: Send + Sync + 'static` has four required methods: `installed(&self, roots: &PollRoots,
  source: AcfSource) -> Result<InstalledMap, String>`, `downloading(&self, roots) -> Option<Vec<String>>`,
  `breadcrumb_installed(&self, steamapps_dir: &str, app_id: &str) -> bool` and `read_state(&self, roots, app_id,
  source) -> AcfState`.
- Implementors you must NOT have to touch: `SteampollFs` (src/reconcile.rs) and test doubles in
  tests/golden_reconcile.rs (`ScriptedFs`), tests/resume_marker.rs (`Disk`), tests/golden_write_sites.rs
  (`ScriptedStates`) and tests/boot_bounds.rs (`ScriptedRoots`). **tests/boot_bounds.rs has uncommitted changes that are
  not this task's.** So the new trait method MUST have a default body, so that none of those files changes.
- `SteampollFs::installed` (lines ~191-236): `steam_libraries(&roots.steam_root, true)?` for Native, the provisioned root
  for Bottle or Bridge (an unprovisioned one returns `Ok(InstalledMap::new())`), then
  `gamelib_steamfiles::library::scan_acfs(&dirs)`. Per record it reads `appid` via `parse_int_prefix`, skips records
  without bit 4 (`state_flags.is_some_and(|f| f & STATE_FLAG_FULLY_INSTALLED != 0)`), and inserts
  `InstalledAcf { install_path, size_on_disk, buildid }`.
- `gamelib_steampoll::acf_copies::scan_downloading_app_ids` (the surface's evidence) counts a record as downloading when
  `state_flags` is `Some(flags)` with `flags & 4 == 0`. A record with no StateFlags is neither.
- `struct Maps { native, bottle, bridge: Option<InstalledMap> }`, built by `Owner::read_maps`, which calls
  `fs.installed(..)` through `run_bounded(deadline, token, ..)` for each root in precedence order.
- `fn decide(key: Option<&str>, bridge_authoritative: bool, maps: &Maps) -> Verdict` returns `Installed(source, acf)`,
  `NotInstalled` or `Undecided`.
- In `reconcile_with`, the diff loop's `Verdict::NotInstalled` arm returns false when the entry is already
  `is_installed: false`; otherwise it calls `write_cleared(entry)` and sets `changed = true`, inside
  `self.edit_existing_when(&app_id, PersistClass::Coalesced, Vec::new(), |entry| ..)`. One edit is one push.

groups.rs:
- `pub(crate) fn write_cleared(entry: &mut Obj)` does `entry.insert_js("is_installed", Json::Bool(false))` and then
  `entry.insert_js("install", Json::Obj(Obj::new()))`. An existing key keeps its place.
- The property test near line 630 has `write_cleared(&mut cleared)`, `assert_outside_group_untouched(&before, &cleared,
  "install_clear")`, the comment "The one named exception: `install: {}` drops the resume keys inside `install`.", and
  key-position checks over `INSTALL_GROUP_KEYS`.
- The module doc (lines 1-11) and src/lib.rs (lines ~13-17) both say the resume group is written only by `Owner::resume`.

tests/golden_reconcile.rs:
- `mod world { pub struct Acf { app_id, installdir, size_on_disk, buildid: Option<String>, state_flags: u64 }, pub
  struct World { native: Vec<Acf>, bottle: Option<Vec<Acf>>, bridge: Option<Vec<Acf>>, scan_unavailable: bool,
  live_polls: Vec<String> }, pub fn write_world(home: &Path, w: &World) -> PollRoots }` writes real ACFs into the
  fake profile.
- The pattern to copy for a real-manifest test is `an_unreadable_size_is_withheld_and_does_not_stop_the_pass`:
  `Fixture::new(HostPlatform::Mac)`, `fx.seed(&[..], Some(PINNED_NOW_MS))`, `fx.open(Handle::current())` or
  `fx.open_with_host(Handle::current(), timeline.clone())` with `Timeline::new(HostPlatform::Mac)`,
  `owner.reconcile(ReconcileInput::new(roots, ReconcileMode::Focus))`, `owner.flush(Duration::from_secs(10))`,
  `fx.file_text("steam_library")`, `owner.get(id)` and `timeline.take()`.
- `common::game(id)` is NOT installed (`is_installed: false, install: {}`). For an installed seed, build the entry with
  `parse_text`, in the recorded shape: runner, app_name, title, art_cover, art_square, is_installed: true,
  install {install_path, install_size, platform, version}, canRunOffline.
- `struct Expect { id, n, step, home, delta }`. Its `library()` and `files()` read `jarr(self.step, "libraryAfter")`
  directly. `files()` builds the expected library bytes with `library_text_after(step, games: &[Json])` and allows a
  difference only when `delta` is true.
- `replay()` sets `delta: SURFACE_PERSIST_CASES.contains(&id)` and passes `golden_events(step)` as the wanted events.
- `boot_is_the_surface_then_the_diff_the_goldens_compose` expects `jarr(last, "libraryAfter")` and the init events
  (minus the cache load) followed by `golden_events(&steps[1])`.
- `the_recorded_deltas_are_the_ones_the_replays_account_for` holds the set of six delta ids and checks, by
  `reason.contains(case_id)` over every slice case id, that `surface-persists-the-marker` names exactly
  `SURFACE_PERSIST_CASES`.
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The diff's clear keeps the marker over a native manifest that is not fully installed, end to end over real manifests</name>
  <files>src-tauri/crates/gamelib-steamlib/src/reconcile.rs, src-tauri/crates/gamelib-steamlib/src/groups.rs, src-tauri/crates/gamelib-steamlib/src/lib.rs, src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs</files>
  <behavior>
    - Test (the tracer, RED first): a new `#[tokio::test]` in tests/golden_reconcile.rs,
      `a_cleared_entry_with_an_incomplete_native_manifest_keeps_its_resume_marker`, over real manifests written by
      `world::write_world`, seeded with four entries and run as one `ReconcileMode::Focus` pass with a Timeline host.
      The bottle root is provisioned.
    - Entry 1000 is installed, and the native root has an ACF for it at StateFlags 1026. Expect `is_installed: false`
      and `install` exactly `{"steamResumePending": true}` from `owner.get`; exactly one pushGameToLibrary for 1000,
      carrying that install; and, after `owner.flush`, the 1000 entry in `fx.file_text("steam_library")` (parsed) with
      the same install (D-01).
    - Entry 2000 is installed and has no manifest anywhere. Expect `is_installed: false` and `install` exactly `{}`
      (D-01).
    - Entry 3000 is installed, with no native manifest and a bottle ACF at StateFlags 1026. Expect `install` exactly
      `{}`: the marker's evidence is native only (the discretion recorded in the objective).
    - Entry 4000 is NOT installed (`common::game`) and has a native ACF at 1026. Expect it untouched: no push for 4000
      and an entry equal to its seed.
    - groups.rs property test: the new writer leaves every key outside the install group untouched, writes
      `is_installed` false and `install` exactly `{steamResumePending: true}` (the other three resume keys and the ACF
      facts all go), and keeps every `INSTALL_GROUP_KEYS` key in its place (D-03).
  </behavior>
  <action>
    Before any edit, record the baseline: run `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlib
    --no-fail-fast` once and keep the per-binary pass/fail counts for the SUMMARY. tests/boot_bounds.rs carries
    uncommitted work that is not this task's, so the baseline is how a failure there is attributed.

    RED: add the behavior's test to tests/golden_reconcile.rs, next to
    `an_unreadable_size_is_withheld_and_does_not_stop_the_pass`, and run it. It must fail on entry 1000 (today it gets
    `install: {}`). Commit only that file: `test(quick-261204-wqi): expect the diff's clear to keep the resume marker over
    an incomplete manifest (RED)`.

    GREEN, in src/reconcile.rs (per D-01):
    1. Add `pub struct SourceRead { pub installed: InstalledMap, pub incomplete: HashSet<String> }`, documented as one
       manifest pass over a source's roots. `incomplete` is the decimal appIds whose manifest has StateFlags without
       bit 4: the same test `scan_downloading_app_ids` applies, so a record with no StateFlags is in neither set.
    2. Add a trait method `fn read_source(&self, roots: &PollRoots, source: AcfSource) -> Result<SourceRead, String>`
       to `ReconcileFs`. Its default body wraps `self.installed(roots, source)` with an empty `incomplete`, so no other
       implementor changes (boot_bounds.rs must stay untouched).
    3. `SteampollFs` overrides `read_source` with the body `installed` has today, extended in the same loop to insert
       a record that is not fully installed into `incomplete` instead of skipping it. Do not add a second scan.
       `SteampollFs::installed` becomes `self.read_source(roots, source).map(|r| r.installed)`.
    4. `Maps` gains `native_incomplete: HashSet<String>`, empty unless the native root was read. `read_maps` calls
       `fs.read_source(..)` (still through `run_bounded`, still in the same order) and keeps the native read's
       `incomplete`.
    5. In the diff loop's `Verdict::NotInstalled` arm, keep the already-not-installed early return as it is. Then call
       `write_cleared_resumable(entry)` when `key` (the `parse_int_prefix` key already computed) is in
       `maps.native_incomplete`, else `write_cleared(entry)`.
    No new task, timer, spawn or read is added: the extra set comes out of the read the pass already makes inside
    `run_bounded`, under the existing registrant and `RECONCILE_BOUND_MS` (Rust shutdown contract rule 4). Add no log
    line that carries a path; the appId is enough if you add one at all.

    In src/groups.rs, add `pub(crate) fn write_cleared_resumable(entry: &mut Obj)` beside `write_cleared`. It writes
    `is_installed` false and `install` as a fresh object holding only `steamResumePending: true`, with `insert_js`, so
    existing keys keep their place. Its doc comment says it is the diff's clear of an entry whose native manifest
    exists but is not fully installed, that it keeps the marker the boot surface sets (quick 261204-wqi), and that the
    other three resume keys go. Extend the property test (per D-03): after the `write_cleared` arm, run the same
    random `before` through `write_cleared_resumable`, apply `assert_outside_group_untouched(.., "install_clear_resumable")`,
    and check `is_installed` false, `install` equal to an Obj with exactly `steamResumePending: true`, and that the
    install-group keys keep their place. Reword "The one named exception" so it names both: `install: {}` drops the
    resume keys, and the resumable clear keeps exactly `steamResumePending: true`. Amend the module doc (lines 1-11):
    the resume group is written by `Owner::resume` and by this one install-group write, which sets only
    `steamResumePending`.

    In src/lib.rs, amend the D-10 field-group bullets the same way. The install group's clear has two forms,
    `install: {}` and `install: {steamResumePending: true}`, and the resume bullet names the one install-group write.
    In the reconcile.rs module doc's Boot/Focus description, add one sentence saying the diff's clear keeps the marker
    over a native manifest that is not fully installed (the delta `reconcile-clear-keeps-the-resume-marker`).

    Run the new test (GREEN) and the groups unit tests. Then run the golden_reconcile binary and expect exactly two
    tests red: `golden_reconcile_replays_every_recorded_case` and `boot_is_the_surface_then_the_diff_the_goldens_compose`,
    each on reconcile--crash-mid-update-incomplete. They hold the TS bytes this task deliberately leaves, and Task 2
    records the delta. Note in the SUMMARY that this window is expected; any other red test is a defect. Commit only
    the four files above with `fix(quick-261204-wqi): ...`. Stage explicit paths, never `git add -A` or `git add .`.
    Never revert with `git checkout -- <file>`, because the husky post-checkout hook runs pnpm install; use
    `git show HEAD:<path> > <path>`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlib --test golden_reconcile a_cleared_entry_with_an_incomplete_native_manifest_keeps_its_resume_marker && cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlib --lib groups && rustfmt --check --edition 2021 src-tauri/crates/gamelib-steamlib/src/lib.rs src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs</automated>
    Formatter: no `npx prettier --check`. Every path this task writes is Rust, and prettier has no parser for it: probed
    2026-12-04, `npx prettier --file-info src-tauri/crates/gamelib-steamlib/src/reconcile.rs` reports
    `{ "ignored": false, "inferredParser": null }`. The scoped rustfmt above is the formatter check. rustfmt on lib.rs
    walks every `mod` under src/, which covers reconcile.rs and groups.rs.
  </verify>
  <done>The tracer test passes over real manifests: 1000 ends `{is_installed: false, install: {steamResumePending: true}}`
  in memory, in its one push and on disk; 2000 and 3000 end `install: {}`; 4000 is untouched. The groups property test
  covers the new writer. A RED commit and a fix commit exist, each staging only its own paths. The only red tests in
  the crate are the two golden replays on reconcile--crash-mid-update-incomplete, compared against the recorded
  baseline.</done>
</task>

<task type="auto">
  <name>Task 2: Golden update: derive the moved bytes from the frozen recording and record the delta</name>
  <files>src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs, src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json</files>
  <action>
    Per D-02, in tests/golden_reconcile.rs. Do not edit any recording; only deltas.json changes under fixtures/.

    1. Add `const CLEAR_KEEPS_MARKER_CASES: [&str; 1] = ["reconcile--crash-mid-update-incomplete"];` beside
       `SURFACE_PERSIST_CASES`. Its doc comment names the delta `reconcile-clear-keeps-the-resume-marker`. Reword
       `SURFACE_PERSIST_CASES`'s sentence "Any other difference from a recorded digest fails the replay" so it names
       both constants.
    2. Add a helper that derives one step's expectation from the recording alone, independent of the owner. Inputs:
       the step, and the library before it (the seed's library for step 0, else the previous step's recorded
       `libraryAfter`). For a `refreshInstallState` or `restoreLocalSteamLibrary` step, an app qualifies when:
       its `libraryAfter` entry has `is_installed: false` and `install` `{}`; its before-entry had
       `is_installed: true`; and the step's `input.world.native` holds an ACF whose `appId` is the same and whose
       `stateFlags` has bit 4 clear, with no native ACF for that appId that has bit 4 set. For each qualifying app,
       replace that entry's `install` with `{"steamResumePending": true}`, and replace the same in every
       pushGameToLibrary event whose argument is that app with `is_installed: false` and `install` `{}`. A restore
       push of a flipped app still shows it installed, so the predicate leaves it alone. Return the expected library
       (Vec<Json>), the expected events, and whether anything changed. `init` steps come back unchanged.
    3. Give `Expect` the expected library in place of reading `libraryAfter` itself. `library()` compares against it,
       and `files()` builds the digest with `library_text_after(self.step, &expected)`. `replay()` sets
       `delta: SURFACE_PERSIST_CASES.contains(&id) || CLEAR_KEEPS_MARKER_CASES.contains(&id)`, passes the derived
       events to `expect.events`, and returns, in `Replayed`, whether the derivation changed any step.
       `golden_reconcile_replays_every_recorded_case` collects the ids whose derivation changed something and asserts
       that set equals `CLEAR_KEEPS_MARKER_CASES`. That check stops the delta from being vacuous and stops an unnamed
       case from moving.
    4. In `boot_is_the_surface_then_the_diff_the_goldens_compose`, run the focus step through the same helper, with
       the init step's `libraryAfter` as its before-library. Use the derived library as the expected boot result and
       the derived focus events after the init events. Keep `corrected == 2`, which still holds because the derived
       focus library differs from the init step's.
    5. In `the_recorded_deltas_are_the_ones_the_replays_account_for`, add `reconcile-clear-keeps-the-resume-marker` to
       `want`. Repeat the existing "the reason names exactly the cases it covers" check for it, against
       `CLEAR_KEEPS_MARKER_CASES`.
    6. Extend the module doc's A6 paragraph with one sentence: the diff's clear keeps the marker over a native
       manifest that is not fully installed (the delta), and the expected bytes are derived from the recording.

    In tests/fixtures/golden/reconcile/deltas.json (tab-indented, one key per line, prettier-ignored, so match the
    file by hand):
    - Add the key `reconcile-clear-keeps-the-resume-marker` between `boot-pushes-no-cache-load` and
      `reconcile-coalesces-library-writes`. Its reason opens like its neighbours, "Quick 261204-wqi (todo
      steam-interrupted-update-resume-marker-lost-by-the-diff)." It must cover, in prose: TS refreshInstallState wrote
      `install: {}` for every clear, and the owner copied that (D-20). Running the diff at boot (A6) therefore wiped the
      marker the surface had just announced. The owner now writes `install: {steamResumePending: true}` when a native
      manifest exists but is not fully installed, the same native-only evidence the surface and the unbacked-marker
      clear read; a bottle- or bridge-only manifest still clears to `{}`. An entry that is already not installed is
      never touched. It names `reconcile--crash-mid-update-incomplete` (step 1 and its composed boot) as the one
      recorded case that moves. It says the replay derives the expectation from the frozen recording, and which test
      pins the rule (the Task 1 test). Keep it over 100 characters. Do NOT write the full id of any case it does not
      cover: the naming check is a substring match on `reconcile--<case>`. If you mention init-sequence (its flipped
      entry has no manifest; its incomplete one is already not installed), write it without the `reconcile--` prefix.
    - Amend `surface-persists-the-marker`: the parenthesis "(step 0; step 1's bytes are the recorded ones)" becomes a
      statement that step 1 moves under `reconcile-clear-keeps-the-resume-marker`. Keep all three of its case ids
      spelled in full.
    - Append to `boot-runs-install-diff` one sentence: where `reconcile-clear-keeps-the-resume-marker` derives the
      focus step, the composition uses the derived step.

    Run the whole crate. If boot_bounds fails, compare it with Task 1's baseline before treating it as a defect. Commit
    only these two paths with `test(quick-261204-wqi): ...`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlib --no-fail-fast && cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-steamlib --lib --test golden_reconcile -- -D warnings && rustfmt --check --edition 2021 src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs && python -c "import json,sys; d=json.load(open(sys.argv[1])); assert 'reconcile-clear-keeps-the-resume-marker' in d" src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json && CHANGED=$(git diff --name-only b4a046be8 -- src-tauri/crates/gamelib-steamlib/tests/fixtures) && test -z "$(echo "$CHANGED" | grep -v '/deltas\.json$')" && INFO=$(npx prettier --file-info src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json) && echo "$INFO" | grep -Eq '"ignored":[[:space:]]*true'</automated>
    Formatter: no `npx prettier --check`. deltas.json is prettier-ignored (the last command proves it), and
    golden_reconcile.rs has no prettier parser, so rustfmt is its check. A `--check` over these paths would be a green
    that proves nothing. The fixture-diff command diffs against `b4a046be8`, this plan's base (HEAD when it was
    written), and covers both commits and the working tree, so it proves no recording changed. If unrelated commits
    have changed fixtures since that base, use the commit HEAD was on when Task 1 began.
  </verify>
  <done>Every gamelib-steamlib test binary is green, or matches the Task 1 baseline for the uncommitted boot_bounds.rs.
  `golden reconcile: compared 21 floor 21` is printed. The derivation changes exactly
  reconcile--crash-mid-update-incomplete, and the run asserts that. The boot composition expects the derived
  `install: {steamResumePending: true}`. deltas.json holds the new reason, naming only the cases it covers, and the
  two amended reasons. No recording file changed. Clippy (1.99.1, scoped) and rustfmt are clean.</done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with its Resolution</name>
  <files>.planning/todos/completed/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md</files>
  <action>
    `git mv .planning/todos/pending/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md
    .planning/todos/completed/`. Leave the frontmatter as it is: completed/ is exempt from the triage gate, and the
    completed todos keep theirs, as in 2026-11-29-steam-refresh-install-state-aborts-on-a-non-numeric-size.md. Append
    `## Resolution (quick 261204-wqi, 2026-12-04)` in the house shape of
    .planning/todos/completed/2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install.md: bold-led
    paragraphs, wrapped at about 120 columns. Cover:
    - **Decision (D-01).** Keep the marker, with the native-only reading of "a manifest exists" and why.
    - **What changed.** `read_source` and `native_incomplete`, `write_cleared_resumable`, the property-test arm.
    - **Golden (D-02).** The recordings are frozen. The delta key. The one case that moved. Why `init-sequence`'s third
      game did not, contrary to this todo's own Fix paragraph.
    - **TypeScript readers.** Unchanged, and why: MainButton, hasStatus, `install()` routing to
      `resumeInterruptedSteamInstall` and `locateDownloadingTarget`.
    - **Tests.** Before and after counts per binary from Tasks 1 and 2, the RED evidence, and the
      `golden reconcile: compared ...` line.
    Use `git mv` so that staging covers only this rename. Then stage the edited file by its completed/ path, and commit
    with `docs(quick-261204-wqi): close the interrupted-update resume marker todo`.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md && ! test -e .planning/todos/pending/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md && grep -q '^## Resolution (quick 261204-wqi, 2026-12-04)' .planning/todos/completed/2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff.md && pnpm -s planning-gates</automated>
    Formatter: no `npx prettier --check`. The only path written is under `.planning/`, which is prettier-ignored, so a
    `--check` would be vacuous.
  </verify>
  <done>The todo is in completed/ with a Resolution section that states the decision, the native-only reading, the one
  moved golden and the init-sequence correction, and the untouched TS readers. pending/ no longer holds it.
  `pnpm planning-gates` exits 0.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam manifests on disk → reconcile | ACF files in the user's Steam libraries (and bottle roots) are user-writable data the diff parses |
| Owner → renderer push / steam_library.json | The entry the diff writes is pushed to the renderer and persisted |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261204-wqi-01 | Tampering | `SteampollFs::read_source` (an ACF whose StateFlags lack bit 4) | low | accept | A crafted manifest can only make the diff keep a resume marker. The boot surface already sets one from the same evidence (`scan_downloading_app_ids`), and acting on it needs the user's click into `resumeInterruptedSteamInstall`, which re-locates and verifies on disk. Writing a manifest needs the same user's file access. |
| T-261204-wqi-02 | Denial of service | `read_maps` / the diff pass | low | mitigate | No new read, task or timer: the not-fully-installed set comes out of the one `scan_acfs` pass that already runs inside `run_bounded` under the `steamlib-reconcile` registrant and `RECONCILE_BOUND_MS` (Rust shutdown contract rule 4). The trait default keeps every test double's behaviour. |
| T-261204-wqi-03 | Information disclosure | any log line added to the diff | low | mitigate | A new log line, if any, names the appId only, never a library path (the module's existing lines follow the same rule). |
| T-261204-wqi-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package is installed or added by this plan; Cargo.toml and package.json are untouched. If an executor finds it needs a dependency, it stops and asks. |
</threat_model>

<verification>
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-steamlib --no-fail-fast` green (or equal to the Task 1
  baseline for the uncommitted tests/boot_bounds.rs), with `golden reconcile: compared 21 floor 21` printed.
- The new tracer test proves the rule over real manifests in all four arms: native incomplete keeps the marker, no
  manifest clears to `{}`, bottle-only incomplete clears to `{}`, already-not-installed is untouched.
- `git diff --name-only` over the three commits touches only the six planned paths plus the pending-todo deletion.
  boot_bounds.rs, steamLoginPollLifecycle.test.tsx and the untracked .planning dirs stay out of every commit.
- No recording under tests/fixtures/golden/ changed except deltas.json.
</verification>

<success_criteria>
- An interrupted update (StateFlags 1026, installed entry) survives the boot and focus diff as
  `is_installed: false, install: {steamResumePending: true}`. The renderer's existing Resume Install path therefore
  shows and acts on it with no TS change (D-01).
- The golden update is recorded as `reconcile-clear-keeps-the-resume-marker` in deltas.json. The replay derives the
  moved bytes from the frozen recording and asserts that exactly reconcile--crash-mid-update-incomplete moves (D-02).
- The groups.rs property test covers the new clear, and its comment names both exceptions (D-03).
- The todo is closed in completed/ with a Resolution.
</success_criteria>

<output>
Create `.planning/quick/261204-wqi-keep-steamresumepending-when-the-install/261204-wqi-SUMMARY.md` when done. Record
the baseline and final per-binary counts, the RED evidence, the moved-case set, and the init-sequence correction.
</output>
