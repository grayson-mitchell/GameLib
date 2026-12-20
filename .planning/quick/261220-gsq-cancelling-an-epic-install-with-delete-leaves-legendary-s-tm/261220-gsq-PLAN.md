---
phase: quick-261220-gsq
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-legendary/src/disk/resume.rs
  - src-tauri/crates/gamelib-legendary/src/disk/mod.rs
  - src-tauri/src/downloads_host.rs
autonomous: true

must_haves:
  truths:
    - "After 'cancel and delete files' of a running Epic (legendary) install whose folder the guarded delete removed, <legendary config dir>/tmp/<appName>.resume no longer exists, in the same step as the folder delete"
    - "Another title's tmp/<other>.resume is never touched"
    - "A cancel-delete that deletes nothing (refused by the guard, no folder name, an update, or a non-legendary runner) leaves the resume file in place, because the files it describes are still on disk"
    - "An app name with '/', '\\' or NUL, or an empty one, names no file and removes nothing"
    - "A resume file that cannot be removed is logged as a warning naming the app and an error kind, never a path"
  artifacts:
    - path: src-tauri/crates/gamelib-legendary/src/disk/resume.rs
      provides: "resume_file(paths, app_name) -> Option<PathBuf> and remove_resume_file(paths, app_name) -> Result<bool, String>, with unit tests"
    - path: src-tauri/src/downloads_host.rs
      provides: "HostStores::legendary_paths, ShellHost::remove_legendary_resume, called from delete_cancelled on Outcome::Removed for runner legendary"
  key_links:
    - from: src-tauri/src/downloads_host.rs
      to: src-tauri/crates/gamelib-legendary/src/disk/resume.rs
      via: "ShellHost::delete_cancelled -> Outcome::Removed arm -> remove_legendary_resume -> gamelib_legendary::disk::resume::remove_resume_file"
---

<objective>
When a running Epic install is cancelled with "Delete Files", delete legendary's `tmp/<appName>.resume` in the same step
as the install folder, so a later install of the same title never starts from a resume file whose files are gone.

Purpose: closes todo `.planning/todos/pending/2026-12-11-legendary-cancel-with-delete-leaves-the-resume-file.md`. In the
91.2-26 live gate (v0.15.5), The Outer Worlds' (`cb3bf7ba89574a66ae3b795e039d4dbc`) folder was deleted at 20:48:40 but
`legendaryConfig/legendary/tmp/cb3bf7ba89574a66ae3b795e039d4dbc.resume` stayed until a later `legendary cleanup`.

**The problem still exists (checked at HEAD `fae27421a3`):** nothing in `src-tauri/` or `src/backend/` names a legendary `.resume`
file. The cancel-delete path is `gamelib-downloads` `actor.rs` `cancel()` -> `delete_cancelled()` -> `Host::cancel_delete`,
implemented by `ShellHost::delete_cancelled` in `src-tauri/src/downloads_host.rs`. For a non-Steam install it removes only
`<path>/<folder_name>` through `gamelib_safety::remove::remove_tree` and returns `CancelDelete::Done` on `Outcome::Removed`
(around line 568). It never touches legendary's config dir. The legendary install op (`game/install.rs`) only sees an
aborted run and is never told that a delete followed, so the fix belongs in the cancel-delete, not in the install op.

Where the file is: legendary writes `<LEGENDARY_CONFIG_PATH>/tmp/<app>.resume`. `runner.rs` sets `LEGENDARY_CONFIG_PATH`
to `ctx.paths.config_dir` (under snap, legendary's default is the same `ctx.paths.config_dir`), so the file is
`LegendaryPaths::config_dir/tmp/<app>.resume`. GameLib installs with `--skip-dlcs` (`install.rs` `install_command`), so one
cancelled install leaves one resume file, the base app's.

Output: a new `gamelib-legendary` module that names and removes the resume file, wired into the shell's cancel-delete,
with unit tests at both levels.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-11-legendary-cancel-with-delete-leaves-the-resume-file.md

Source, read only the ranges named:
- `src-tauri/src/downloads_host.rs`: lines 1-60 (module doc and imports), 89-114 (`HostStores` trait), 116-240
  (`InstalledStores`; the `legendary` arm of `game_info` at ~126 shows `legendary_dispatch::legendary_ctx()`, which
  returns `Option<&'static Arc<LegendaryCtx>>`), 502-590 (`delete_cancelled`), 626-655 (`remove_gog_manifest`, the
  log-line shape to copy: app name plus `error.kind()`, no path), 900-1000 (test `FakeStores`, `rig`, `block`, `element`),
  1074-1216 (the cancel-delete tests and `delete_rig`).
- `src-tauri/crates/gamelib-legendary/src/ctx.rs` lines 33-91 (`LegendaryPaths`, `derive`, `config_dir`; it derives `Clone`).
- `src-tauri/crates/gamelib-legendary/src/disk/mod.rs` lines 1-16 and 58-63 (`is_safe_app_name`).

Decisions made here (Claude's discretion; the todo leaves them open):
- **New module `disk/resume.rs`, not `game/install.rs`.** The todo names `install.rs` as a pointer, but the install op
  never learns that a delete followed its abort. `disk/` holds the crate's functions over `LegendaryPaths`. It also keeps
  this item off `install.rs`, which sibling item 261220-gst (EA/Ubisoft installer check) may edit.
- **Removed only when the folder delete answered `Outcome::Removed`.** A refused or failed delete leaves the files on disk,
  and the resume file still describes them, so it stays. `Outcome::Removed` also covers a folder that was never created
  (`remove_tree` skips absent targets), and that is the right moment to drop a stale resume file too.
- **After the folder, not before.** The folder delete already retries for a runner that is still letting go after the abort
  (`DELETE_RETRIES`). The legendary run is a `gamelib-proc` Helper whose abort kills its process group, so nothing writes
  the resume file after that. Residual risk is accepted: a writer still alive after five 200 ms retries could recreate it,
  and the next `legendary cleanup` removes it.

Phase 98 merge risk (its worktree `.claude/worktrees/phase-98` has changed `downloads_host.rs`; do not touch that worktree):
98 edits the `use crate::...` imports (~35-45), deletes `steam_protected_roots` and `protected_roots` (~364-418), changes
the `protectedRoots` / `protected_roots:` lines in `delete_cancelled_steam` and `delete_cancelled` (~485 and ~553), rewrites
`Host::dialog` (~786), changes the test module's `use crate::legendary_dispatch::tests::...` line (~855), inserts a test after
`a_cancel_delete_of_a_folder_that_holds_another_games_install_is_refused` (~1152), and changes one hunk near line 1438.
To stay clear of those hunks: add **no `use` lines** in this file (write `gamelib_legendary::ctx::LegendaryPaths` and
`gamelib_legendary::disk::resume::...` fully qualified, in code and tests). Touch only the `Outcome::Removed` arm of
`delete_cancelled`, not the `protected_roots:` line above it. Put the new tests after
`a_cancel_delete_of_a_steam_update_is_never_sent` (~1216), not next to 98's insert. Phase 98 does not touch the
`gamelib-legendary` files this plan edits.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: End-to-end "a legendary cancel-delete removes its resume file", one happy path</name>
  <files>src-tauri/crates/gamelib-legendary/src/disk/resume.rs, src-tauri/crates/gamelib-legendary/src/disk/mod.rs, src-tauri/src/downloads_host.rs</files>
  <behavior>
    - Crate: `resume_file(&LegendaryPaths::derive(root, tools, None), "app")` is `Some(root/legendaryConfig/legendary/tmp/app.resume)`.
    - Crate: with `tmp/app.resume` and `tmp/other.resume` on disk, `remove_resume_file(&paths, "app")` answers `Ok(true)`. `app.resume` is gone and `other.resume` remains.
    - Crate: a second call (file now absent) answers `Ok(false)`, which is not an error.
    - Shell: a `legendary` install element whose folder the guard removes, with `FakeStores.legendary_paths` set, answers `CancelDelete::Done`. The game folder is gone, `<config>/tmp/app.resume` is gone, `<config>/tmp/other.resume` remains.
  </behavior>
  <action>
RED first. Write the tests below, run them, and see them fail (or fail to compile) before writing the implementation.

1. Create `src-tauri/crates/gamelib-legendary/src/disk/resume.rs`. Start it with a `//!` doc: legendary records the files of
an interrupted download in `<config_dir>/tmp/<appName>.resume`. A cancel that deletes the install folder must delete it
too, or a later install of the title starts from a resume file whose files are gone (todo
2026-12-11-legendary-cancel-with-delete-leaves-the-resume-file, quick 261220-gsq). Add two `pub fn`s:
   - `resume_file(paths: &LegendaryPaths, app_name: &str) -> Option<PathBuf>`. It answers
     `paths.config_dir.join("tmp").join(format!("{app_name}.resume"))`, or `None` when `app_name` is empty or
     `!super::is_safe_app_name(app_name)` (a `/`, `\` or NUL would leave `tmp`, T-91-27). Doc it as legendary's own
     `get_tmp_path()` + `<app>.resume` layout.
   - `remove_resume_file(paths: &LegendaryPaths, app_name: &str) -> Result<bool, String>`. `None` from `resume_file` is
     `Err("unsafe-app-name".to_owned())`. Otherwise call `std::fs::remove_file` (never `remove_dir_all`; on a symlink it
     removes the link, not its target). `Ok(())` is `Ok(true)`, `ErrorKind::NotFound` is `Ok(false)`, and any other error
     is `Err(error.kind().to_string())`. That is a fixed category, never the OS message or a path (Prohibition 1). Doc
     that the caller logs.
   Add a `#[cfg(test)] mod tests` covering the three crate behaviors above. Use `tempfile::tempdir()` (a dev-dependency
   already) as the root and `LegendaryPaths::derive(root, &root.join("tools"), None)`. Name the tests in this crate's
   sentence style, e.g. `the_resume_file_is_the_apps_name_under_tmp`,
   `removing_takes_the_apps_resume_file_and_no_other`, `an_absent_resume_file_is_not_an_error`.

2. In `src-tauri/crates/gamelib-legendary/src/disk/mod.rs`, add `pub mod resume;` to the module list, in alphabetical
order between `metadata` and `third_party`. In the module doc's first sentence ("the one file this crate writes (the
third-party list, [`third_party`])"), add that the crate also deletes one file, a cancelled install's resume file
([`resume`]).

3. In `src-tauri/src/downloads_host.rs` (add no `use` lines, see the Phase 98 note in context):
   - `HostStores` trait: after `steam_install_op`, add `fn legendary_paths(&self) -> Option<gamelib_legendary::ctx::LegendaryPaths>;`.
     Doc it: legendary's on-disk layout, `None` before the legendary context exists.
   - `InstalledStores`: implement it as `legendary_dispatch::legendary_ctx().map(|ctx| ctx.paths.clone())`.
   - `ShellHost`: add a private `fn remove_legendary_resume(&self, app: &str)` right after `delete_cancelled`. With `None`
     paths it logs `Level::Warning` "Not removing legendary's resume file for {app}: the legendary context is not ready".
     `Ok(true)` logs `Level::Info` "Removed legendary's resume file for {app}". `Ok(false)` logs nothing. `Err(category)`
     logs `Level::Warning` "Could not remove legendary's resume file for {app} ({category})". No line carries a path.
   - `delete_cancelled`: change only the `Outcome::Removed => return CancelDelete::Done,` arm into a block. When
     `runner == "legendary"` it calls `self.remove_legendary_resume(app)`, then returns `CancelDelete::Done`. Leave the
     `protected_roots:` line and everything above it unchanged.
   - Extend the module `//!` doc's "**The cancel-delete**" paragraph by one sentence: for a legendary install whose
     folder was removed, it also deletes legendary's `tmp/<app>.resume`.
   - Test module: add a `legendary_paths: Option<gamelib_legendary::ctx::LegendaryPaths>` field to `FakeStores` (its
     `Default` derive gives `None`, so existing tests are unchanged) and implement the trait method as
     `self.legendary_paths.clone()`. After `a_cancel_delete_of_a_steam_update_is_never_sent`, add the test
     `a_legendary_cancel_delete_also_removes_its_resume_file`. Use `delete_rig("Game", Some(Vec::new()))` for the home and
     games folder, then build a host with
     `ShellHost { stores: Arc::new(FakeStores { game_info: Some(json!({ "folder_name": "Game" })), known: Some(Vec::new()), legendary_paths: Some(LegendaryPaths::derive(rig.home.root(), &rig.home.root().join("tools"), None)), ..FakeStores::default() }), ..rig.host.clone() }`
     (the struct-update pattern the existing test at ~1141 uses). Write `<config_dir>/tmp/app.resume` and
     `<config_dir>/tmp/other.resume`, then run `block(host.cancel_delete(element("legendary", &games.to_string_lossy(), "Windows")))`.
     Assert `Done`, the `Game` folder gone, `app.resume` gone, `other.resume` present.

Commit with exact paths only: `git add` the three files by name. Never `git add -A`. The main checkout has unrelated
dirty files (`92.3-HUMAN-UAT.md`, `.planning/debug/*`, a `.dmg`) that must stay unstaged.
  </action>
  <verify>
    <automated>CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-legendary --lib disk::resume 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20 && CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-shell downloads_host::tests:: 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20 && test "$(grep -v '^\s*//' src-tauri/src/downloads_host.rs | grep -c 'disk::resume::remove_resume_file')" -ge 1 && test "$(grep -c '^pub mod resume;' src-tauri/crates/gamelib-legendary/src/disk/mod.rs)" = 1   # [HEAD=0 EXPECT>=1 @fae27421a3] and [HEAD=0 EXPECT==1 @fae27421a3]</automated>
    Gate baselines: `disk::resume::remove_resume_file` in downloads_host.rs [HEAD=0 EXPECT>=1]; `^pub mod resume;` in disk/mod.rs [HEAD=0 EXPECT==1]; `#[test]` count in downloads_host.rs [HEAD=33 EXPECT==34]; disk/resume.rs [HEAD=absent EXPECT=present with 3 tests]. Every `test result:` line reads `ok` with 0 failed.
    Formatter: no prettier check. `npx prettier --file-info` on each `.rs` path gives `"inferredParser": null` (prettier cannot format Rust), and the SUMMARY under `.planning/` is prettier-ignored. Rust formatting is checked by `cargo fmt` in Task 2.
  </verify>
  <done>A legendary cancel-delete that removed the folder also removes `tmp/<app>.resume` and no other title's resume file, proven by one crate test set and one shell test; the three files are committed by name.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Expansion: every cancel-delete that deletes nothing keeps the resume file; unsafe names and failures; fmt and clippy</name>
  <files>src-tauri/crates/gamelib-legendary/src/disk/resume.rs, src-tauri/src/downloads_host.rs</files>
  <behavior>
    - Crate: for each of `""`, `"../x"`, `"a/b"`, `"a\\b"`, `"a\0b"`, `resume_file` is `None` and `remove_resume_file` is `Err("unsafe-app-name")`. A sentinel file at `<config_dir>/x.resume` (where `tmp/../x.resume` would land) still exists afterwards.
    - Crate: when `tmp/app.resume` is a directory, `remove_resume_file` answers `Err(kind)`, a non-empty text that does not contain the temp root's path, and the directory still exists.
    - Shell: a legendary cancel-delete refused by the guard (`known: None`, census unreadable) answers `Refused` and `tmp/app.resume` remains.
    - Shell: `tmp/app.resume` remains after each cancel-delete that deletes nothing: a `gog` install element, a `legendary` element with `type` `update`, and a `legendary` install whose library entry has `folder_name` `""`.
    - Shell: when `tmp/app.resume` is a directory, the cancel-delete still answers `Done`. `rig.seen.lines()` holds one `Warning Could not remove legendary's resume file for app (` line, and no line contains `rig.home.root()`'s text.
  </behavior>
  <action>
RED first, as in Task 1. These cases must already pass if Task 1 placed the call on the `Outcome::Removed` arm only. If one
fails, fix the wiring, not the test.

1. `src-tauri/crates/gamelib-legendary/src/disk/resume.rs` tests: add `an_unsafe_app_name_names_no_file_and_removes_nothing`
and `a_removal_that_fails_answers_a_fixed_category_without_a_path` per the crate behaviors above.

2. `src-tauri/src/downloads_host.rs` tests, appended after Task 1's test (same `ShellHost { stores: ..., ..rig.host.clone() }`
pattern, fully qualified `gamelib_legendary::ctx::LegendaryPaths`, no new `use` lines). Factor a small test helper in the
test module that writes `<config_dir>/tmp/app.resume` and answers its path, so the tests do not repeat it:
   - `a_refused_legendary_cancel_delete_keeps_the_resume_file`
   - `a_cancel_delete_that_deletes_nothing_keeps_legendarys_resume_file` (loop over the three cases above; assert per case
     with a message naming it)
   - `a_resume_file_that_cannot_be_removed_is_logged_without_a_path`

3. Format: `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-legendary` (that crate is fmt-clean at HEAD), and
for the shell run `rustfmt --edition 2021` on the shell file alone. Never run `cargo fmt -p gamelib-shell` without
`--check`: that crate has formatting diffs at HEAD in files outside this plan, and it would rewrite them. Afterwards,
`git diff --stat` must show only the files this plan lists.

4. Run the clippy ratchet (CI runs it on both macOS and Windows legs). It is an equality ceiling per lint, so a new warning
in either file fails it. If it fails on a lint in a file this plan did not touch, record that in the SUMMARY as
pre-existing and do not change the ceiling.

5. Run `graphify update .` (CLAUDE.md; `graphify-out/` is gitignored, so nothing to stage). Commit the two files by name,
never `git add -A`.
  </action>
  <verify>
    <automated>CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-legendary --lib disk::resume 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20 && CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-shell downloads_host::tests:: 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20 && cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-legendary -- --check >/dev/null && rustfmt --check --edition 2021 src-tauri/src/downloads_host.rs >/dev/null && CARGO_TARGET_DIR=../GameLib-gate-target cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --message-format=json > "${TMPDIR:-/tmp}/gsq-clippy.json" && node meta/clippyRatchet.cjs "${TMPDIR:-/tmp}/gsq-clippy.json" 2>&1 | tail -20   # fmt guards [HEAD=0 EXPECT==0 @fae27421a3 GUARD MUTATION: one unformatted line in resume.rs or the shell file turns the exit status red]</automated>
    Gate baselines: the two fmt checks are exit-status guards, clean at HEAD (`cargo fmt -p gamelib-legendary -- --check` exit 0; `rustfmt --check --edition 2021` on the shell file exit 0). The whole-crate `cargo fmt -p gamelib-shell -- --check` already fails at HEAD on files outside this plan, so it is not used; `#[test]` count in downloads_host.rs [HEAD=33 EXPECT==37]; `#[test]` count in disk/resume.rs [EXPECT==5]. Every `test result:` reads `ok`. Clippy ratchet: CLIPPY_TOOLCHAIN `1.99.1` (meta/clippyRatchet.cjs:42, installed); its HEAD state was not measured at plan time, so a failure on a lint in an untouched file is pre-existing (see action step 4).
    Formatter: no prettier check, for the reason given in Task 1 (Rust files have no prettier parser; `.planning/` is prettier-ignored).
  </verify>
  <done>Every cancel-delete that leaves files on disk also leaves the resume file. Unsafe app names delete nothing. A failed removal is a path-free warning. Both crates are fmt-clean and the clippy ratchet is green, or a failure is recorded as pre-existing. Committed by name.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| persisted queue element -> filesystem delete | The app name comes from a persisted download-queue element and becomes a file name under legendary's `tmp` folder |
| shell -> gamelib.log | Log lines must not carry paths or OS error text (Prohibition 1) |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-gsq-01 | Tampering | `disk::resume::resume_file` | medium | mitigate | An empty name or one with `/`, `\` or NUL is refused via `is_safe_app_name` before any join. The name is always suffixed `.resume` under `config_dir/tmp`. Tested with `../x` and a sentinel outside `tmp` |
| T-gsq-02 | Elevation of Privilege | `remove_resume_file` | low | mitigate | `std::fs::remove_file` only, never `remove_dir_all`: a directory at the path fails (tested) and a symlink is unlinked, not followed |
| T-gsq-03 | Information Disclosure | `ShellHost::remove_legendary_resume` log lines | low | mitigate | Lines carry the app name and an `ErrorKind` text only. A test asserts no line contains the home root |
| T-gsq-04 | Denial of Service | resume file kept on a refused delete | low | accept | Keeping the file when the folder survived is the intended behaviour: it still describes the files on disk |
| T-gsq-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package is added: `tempfile` and `gamelib-legendary` are already dependencies of the crates that use them |
</threat_model>

<verification>
- `cargo test -p gamelib-legendary --lib disk::resume`: 5 tests, all pass.
- `cargo test -p gamelib-shell downloads_host::tests::`: every test passes, 4 of them new.
- `cargo fmt --check` is clean for both crates' touched files, and the clippy ratchet passes.
- `git show --stat` of each commit lists only the three planned files. Nothing under `.claude/worktrees/` changed.
</verification>

<success_criteria>
- A cancelled-with-delete Epic install leaves no `tmp/<appName>.resume` behind once its folder was removed.
- Nothing else changes: resume files of other titles, refused deletes, keep-files cancels and update cancels are untouched.
</success_criteria>

## Decision for user

None needed. Recorded choice (conservative): the resume file is deleted only when the install folder delete succeeded
(`Outcome::Removed`). When the guard refuses the delete, the downloaded files and their resume file are both kept, so a
later install can still resume against files that are really there.

<output>
Create `.planning/quick/261220-gsq-cancelling-an-epic-install-with-delete-leaves-legendary-s-tm/261220-gsq-SUMMARY.md` when done
</output>
