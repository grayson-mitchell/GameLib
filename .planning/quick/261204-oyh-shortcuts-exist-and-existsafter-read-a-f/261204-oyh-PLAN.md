---
phase: quick-261204-oyh
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-shortcuts/src/exists.rs
  - src-tauri/crates/gamelib-shortcuts/src/add.rs
  - src-tauri/crates/gamelib-shortcuts/src/remove.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs
  - src-tauri/crates/gamelib-shortcuts/tests/remove.rs
  - src-tauri/src/shortcuts_dispatch.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_paths.rs
  - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/exists/proof-deltas.json
  - src/backend/sidecar/shortcutsResolvers.ts
  - src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts
  - src/frontend/screens/Game/GamePage/actions/__tests__/shortcutsToggle.test.ts
  - .planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md
  - .planning/todos/completed/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md
files_deleted:
  - .planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md
autonomous: true
requirements: ["quick:261204-oyh"]

estimate:
  # T1 tracer 50k (move the removal verdict into exists.rs, the proven-presence op, wire add/remove/exists, RED
  # unit + op tests, then the fallout: golden_add LnkRunner bytes and three refused-add assertions, three
  # tests/remove.rs flips, two shell tests, one gamelib-shell compile) + T2 30k (the proof delta file of 45 entries,
  # the replay through the production function, the positive arm, the gate) + T3 15k (two doc comments, one jest
  # case, todo move + Resolution, planning-gates). estimate-calibration: factor 1, 0 samples, confidence low.
  tokens: 95000
  raw_tokens: 95000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "`shortcuts_exist` answers false when the only item at a game's shortcut paths is one GameLib did not write (a foreign or Heroic `.desktop`, a foreign or Heroic `.lnk`, a bundle without GameLib's run.sh and plist, a regular file or folder at a shortcut path, a macOS Desktop link to anywhere but the bundle path), on Linux, Windows and macOS"
    - "`shortcuts_exist` still answers true for every item GameLib wrote, including a dangling macOS Desktop link whose target is exactly the Applications bundle path (261026-ctm: Remove deletes it)"
    - "Presence and removal agree by construction: an item reads present exactly when `remove_shortcut_files` would delete it, because both call the one moved `judge`"
    - "After a refused macOS add (quick 261128-t0m) the op answers `existsAfter: false` and raises `ADD_FAILED`, so `toggleShortcuts` sets the switch off and shows the inline failure, matching the Rust notice"
    - "After a Remove that leaves only a same-named item GameLib did not write, `existsAfter` is false, the notice is the success one, `refused` still lists the item, and the switch turns off; the macOS Desktop wording counts only a GameLib Desktop item"
    - "The `golden/exists` replay still replays all 58 TS answers through `shortcuts_exist_at` with the bare-presence test (path selection and title gating unchanged), and `golden/exists/proof-deltas.json` records exactly the 45 cases whose TS answer was true and whose seeded items GameLib did not write; each of those with a seeded menu item answers true once that item is written as GameLib writes it"
    - "The todo is in `.planning/todos/completed/` with a Resolution, and `pnpm planning-gates` passes"
  artifacts:
    - path: "src-tauri/crates/gamelib-shortcuts/src/exists.rs"
      provides: "`Verdict` and `judge` (moved from remove.rs), `shortcut_proven`, `shortcuts_proven_at`, and `shortcuts_exist` answering from them"
      contains: "pub fn shortcuts_proven_at"
    - path: "src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/exists/proof-deltas.json"
      provides: "the recorded delta: case id to reason and the answer the Rust gives on purpose, 45 entries"
      contains: "quick 261204-oyh:"
    - path: "src-tauri/crates/gamelib-shortcuts/tests/golden_paths.rs"
      provides: "the proof-delta replay through the production function, its positive arm and the gate holding the delta set to a rule over the goldens' own inputs"
      contains: "proof-deltas.json"
    - path: ".planning/todos/completed/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (quick 261204-oyh"
  key_links:
    - from: "src-tauri/crates/gamelib-shortcuts/src/exists.rs shortcuts_exist"
      to: "exists::shortcuts_proven_at"
      via: "the mount probe answers from the creation proofs"
      pattern: "shortcuts_proven_at\\("
    - from: "src-tauri/crates/gamelib-shortcuts/src/add.rs add_with_desktop and remove.rs shortcuts_remove"
      to: "exists::shortcuts_proven_at"
      via: "`exists_after`, which the TS resolver collapses to the boolean the renderer sets its state from"
      pattern: "shortcuts_proven_at\\("
    - from: "src-tauri/crates/gamelib-shortcuts/src/remove.rs remove_shortcut_files"
      to: "exists::judge"
      via: "one verdict function shared by presence and removal"
      pattern: "judge\\("
---

<objective>
Close `.planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md`.

`shortcut_path_present` answers presence, not ownership, for the mount probe (`shortcuts_exist`) and for the
`existsAfter` of both ops, on every platform. A same-named item GameLib did not write therefore shows the shortcuts
switch on; Remove refuses to delete it (D-29), so the switch never turns off. After quick 261128-t0m a refused macOS add
also answers `existsAfter: true`, so `toggleShortcuts` shows no inline failure while the Rust notice says the shortcuts
could not be created.

The fix: judge presence with the creation proofs removal already uses. Removal's `Verdict`/`judge` moves from
`remove.rs` into `exists.rs`, and presence, `existsAfter` and removal all call it. An item reads present exactly when
Remove would delete it. The `golden/exists` replay pins the TypeScript's bare-presence answers. It keeps replaying them
for path selection and title gating, and the changed answers are recorded as a delta in
`golden/exists/proof-deltas.json`, held to a rule by a gate.

Purpose: the switch and the notice agree with the disk as GameLib can act on it.
Output: the shared verdict and the proven-presence op wired into all three answers; every test in the crate and the
shell that encoded bare presence updated; the recorded golden delta; truthful TS doc comments and one named jest case;
the todo closed.

Execution host: inline on main, serial, on Windows. CI is ubuntu-only.
- Before Task 1, record a baseline on the untouched tree: `cd src-tauri && cargo test -p gamelib-shortcuts` and
  `cd src-tauri && cargo test -p gamelib-shell shortcuts_dispatch::`, plus the Task 3 jest command. A failure already
  red at baseline is not this plan's; say so in the SUMMARY with its name.
- The working tree holds unrelated uncommitted changes (`src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`,
  `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`, several untracked
  `.planning/` directories). Stage only this plan's paths, by name. Never `git add -A`, `git add .` or `git commit -a`.
- To revert a file, use `git show HEAD:<path> > <path>`. Do not use `git checkout -- <path>`: the husky post-checkout
  hook runs `pnpm install`.
- Symlink cases skip on a host that cannot link (`gamelib_testutil::require_link`; a panic on CI). This account could
  link at quick 261204-nng. Report any skip counts the tests print.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md
@src-tauri/crates/gamelib-shortcuts/src/exists.rs
@src-tauri/crates/gamelib-shortcuts/src/remove.rs

Facts measured at planning time (HEAD 2f65fb0c4), so the executor does not re-derive them:

- `exists.rs`: `shortcut_path_present` L21 (exists or is a symlink); `shortcuts_exist_at(platform, paths, title,
  app_name, windows_desktop, present: &dyn Fn(&Path) -> bool)` L31 (None or empty title is false, then
  `shortcut_files`, then the predicate over the Desktop and menu paths); `windows_desktop_for` L50; `shortcuts_exist`
  L75 (the op body, calls `shortcuts_exist_at` with `shortcut_path_present`). Unit tests: `seed_start_menu_link` L195
  writes an EMPTY Start Menu `.lnk`, and `windows_reads_the_desktop_through_one_hidden_bounded_reg_query` L203,
  `windows_without_a_runner_or_with_a_failed_query_has_no_desktop_path` L220 and the `#[cfg(windows)]`
  `a_native_source_finds_the_desktop_link_without_spawning` L266 (which also writes an empty Desktop `.lnk`) expect
  those empty files to read present.
- `remove.rs`: `enum Verdict { Absent, Ours, Unproven }` L155. `judge(platform, path, bundle)` L166: a NotFound
  `symlink_metadata` is Absent and any other error is Unproven. On macOS a symlink is Ours only when
  `is_gamelib_desktop_link(path, bundle)` holds and a non-link is `is_gamelib_bundle`. Linux uses
  `is_gamelib_desktop_file`, Windows `is_gamelib_lnk`. `remove_shortcut_files` L217 judges the Desktop item with the menu
  path as `bundle` and the menu item with `None`. `judge_legacy` L247 also returns `Verdict`. In `shortcuts_remove`
  L311, `had_desktop_item` L325-330 is a bare-presence snapshot of the Desktop item, and `exists_after` L366-373 calls
  `shortcuts_exist_at` with `shortcut_path_present`. The `RemoveOutcome` doc is at L52-61.
- `add.rs`: `exists_after` L232-239 calls `shortcuts_exist_at` with `shortcut_path_present`; `AddOutcome` doc L75-77;
  import L44. `notice::add_notice` gives `ADD_FAILED` when `failed || !exists_after`; `notice::remove_notice` gives
  `REMOVE_FAILED` when `exists_after`, else the Mac Desktop/Mac/plain success text (`notice.rs` L59, L78).
- `proof.rs` (unchanged by this plan): `is_gamelib_bundle` L80, `is_gamelib_desktop_link` L98 (target equals the
  bundle path exactly; the target need not exist), `is_gamelib_desktop_file` L108, `is_gamelib_lnk` L130 (UTF-16LE
  `gamelib://launch?appName=` or the Electron `gamelib://launch/?appName=`; a `heroic://` link stays unproven). Every
  proof only reads, follows no link, and refuses anything over `MAX_PROOF_BYTES` (64 KiB).
- `tests/golden_add.rs`:
  - `LnkRunner` L634-685 stands in for PowerShell. On exit 0 it writes the one byte `L` at the spawn's
    `GAMELIB_LNK_PATH` (L678), which `is_gamelib_lnk` does not prove, so under the new rule every scripted Windows add
    would read as nothing on disk. `lnk_bytes(text)` L2054 is the 4-byte `L` header followed by the UTF-16LE text. The
    spawn env also carries `GAMELIB_LNK_ARGS`, the launch-URL argument (`windows/lnk.rs` L72-83).
  - `replay_windows` expects `ADDED` for a written, titled, unrejected case (L884-900).
  - `win32_an_existing_lnk_an_older_gamelib_wrote_is_rewritten` L2166 compares each rewritten file to `b"L"`
    (L2200-2206).
  - Three refused-add tests carry a comment explaining why `out.exists_after` is left unasserted and naming the pending
    todo path:
    - `darwin_an_existing_applications_bundle_gamelib_cannot_prove_it_wrote_is_refused_and_left_untouched` L1727,
      comment L1798. Nothing GameLib's is written: seeds `foreign run.sh`, `no run.sh`, `a regular file`; notice
      `ADD_FAILED`.
    - `linux_an_existing_desktop_file_gamelib_cannot_prove_it_wrote_is_refused_and_left_untouched` L1845, comment
      L1915. The Desktop entry is foreign; GameLib writes the applications entry.
    - `win32_an_existing_lnk_gamelib_cannot_prove_it_wrote_is_refused_and_powershell_is_not_started_for_it` L2065,
      comment L2141. The Start Menu `.lnk` (or folder) is foreign, including a `heroic://` one; the scripted PowerShell
      writes the Desktop `.lnk`.
- `tests/remove.rs`, three op tests assert bare-presence answers:
  - `a_users_own_same_named_app_survives_and_is_refused` L627: `existsAfter: true` L647, `REMOVE_FAILED` L653.
  - `linux_removes_its_two_files_keeps_a_foreign_one_and_says_which` L798, second half: L835 true, L837
    `REMOVE_FAILED`.
  - `#[cfg(windows)] windows_reads_the_registry_desktop_and_removes_only_proven_lnk_files` L842: L894 true, L896
    `REMOVE_FAILED`.

  The golden `replay` L416-422 checks raw disk presence after the pure `remove_shortcut_files`, under a comment
  calling it the renderer's re-check.
- `src-tauri/src/shortcuts_dispatch.rs` (crate `gamelib-shell`; the tests are in its `mod tests` L472):
  - `exist_answers_false_then_true_once_the_shortcut_is_there` L681 seeds a bare `Plain Game.app/Contents`.
  - `a_dangling_desktop_link_counts_as_present` L704 links `Desktop/Plain Game.app` to `Applications/gone.app`.

  Both expect true and both flip under the new rule. `add_then_exist_then_remove_round_trips_on_a_fake_home` L659 adds
  a real bundle through `dispatch_sync` and stays green. `test_ctx` L480 is Mac with `shell_exe` set; `args` L499 is
  `{appName: "App", runner: "legendary", title}`.
- `tests/golden_paths.rs`:
  - The loader's skip list is L135-139 (`MANIFEST.json`, `deltas.json`, `stem-deltas.json`); a new JSON file in the
    slice directory must be added there, or it loads as a case and the manifest count (58) fails.
  - `Profile` L197 (with `paths.shell_exe` set), `seed` L431, `exists_replays_every_shortcuts_exist_golden` L474
    (arm 1: bare presence, the registry Desktop `.lnk` answered by a spy), the stem gate L587, `reg_runner` L652.
- The 58 `golden/exists` cases, tabulated at planning time:
  - 47 record `exists: true`, 11 `false` (empty title, no title, nothing seeded, and the Windows no-registry decoy).
  - Every seeded item is bare: an empty file, a bundle that is only `Contents/MacOS` (`Contents` for `legacy-bundle`),
    or a symlink to the menu path.
  - Under the proofs, the 2 `darwin-plain-desktop-symlink-*` cases keep `true` (the link targets the bundle path
    exactly). The other 45 true cases become false.
  - 25 of the 45 seed a menu item: darwin 8, linux 8, win32-noreg 2, win32-reg 7.
- Writers usable from integration tests (all pub): `gamelib_shortcuts::linux::write_desktop_file(path, title,
  app_name, runner, icon, mode)`; `gamelib_shortcuts::mac::write_mac_app(paths, title, app_name, runner, shell_exe,
  icon_png)` (writes at the `shortcut_files` menu path) and `link_desktop`. The Windows `.lnk` writer needs PowerShell,
  so tests write UTF-16LE marker bytes as `tests/remove.rs` `seeded_bytes` does.
- TS: `shortcutsResolvers.ts` `existsAfter` L37 (doc L36 says "whether any shortcut is on disk"). `toggleShortcuts`
  in `shortcutsToggle.ts` sets the state from the answer and `setFailed(hasShortcuts ? result === true : result !==
  true)`; its doc (L15-45) says the answer is "do shortcuts exist now". No TS logic needs to change. The test file has
  a `setFailed (Phase 100 D-12/D-18)` describe with `runWithFailed`. `pnpm exec jest --runTestsByPath` is the repo's
  scoped form. Windows-local jest has known red suites, which is why there is a baseline.
- Formatter probes (`npx prettier --file-info`, 2026-12-04):
  - The three TS paths report `{ "ignored": false, "inferredParser": "typescript" }`, so they get `npx prettier
    --check`.
  - `.rs` paths report `{ "ignored": false, "inferredParser": null }`. `--check` errors on them ("No parser could be
    inferred"), so rustfmt is their formatter check.
  - The golden JSON and `.planning/` paths report `{ "ignored": true, "inferredParser": null }`. `--check` would be
    vacuous, so it is omitted and the files are hand-matched to their neighbours.
- `src/backend/__tests__/shortcutsFixtureRedaction.test.ts` walks every golden fixture file under a floor (620), so
  the new delta file is scanned for home paths and secrets.
- Out of scope, not changed: a partial add (one file GameLib wrote, one refused) still answers `existsAfter: true`
  while the notice is `ADD_FAILED`. That is the 261012-ca6 / D-18 rule ("do shortcuts exist now"; a removable shortcut
  exists), not this todo. Record it in the Resolution only.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: presence is the removal verdict, end to end through shortcuts_exist and both ops' existsAfter</name>
  <files>src-tauri/crates/gamelib-shortcuts/src/exists.rs, src-tauri/crates/gamelib-shortcuts/src/add.rs, src-tauri/crates/gamelib-shortcuts/src/remove.rs, src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs, src-tauri/crates/gamelib-shortcuts/tests/remove.rs, src-tauri/src/shortcuts_dispatch.rs</files>
  <behavior>
    - Linux: an applications `.desktop` holding `[Desktop Entry]` and a foreign `Exec=` (and, separately, a Heroic `Exec=xdg-open heroic://...`) makes `shortcuts_exist` false; the same path written by `linux::write_desktop_file` makes it true; a Desktop symlink to that GameLib file adds nothing (a link is never a Linux shortcut).
    - Windows (fake home, Start Menu under the fake AppData): UTF-16LE `C:\Program Files\Foreign\foreign.exe` or a `heroic://launch/?appName=...` `.lnk` reads false; UTF-16LE `"gamelib://launch?appName=app&runner=legendary"` reads true.
    - macOS: a `Plain Game.app` that is only `Contents/MacOS`, or a regular file at that path, reads false; a bundle from `mac::write_mac_app` reads true; a Desktop link whose target is exactly the absent bundle path reads true (dangling, 261026-ctm), and one to `Applications/gone.app` reads false.
    - The macOS refused add (261128-t0m, all three seeds): `out.exists_after` is false and the notice is `ADD_FAILED`.
    - A Remove that refuses only a foreign item: `existsAfter` false, `refused` lists it, the success notice (`REMOVED_MAC` on macOS, `REMOVED` elsewhere). A foreign Desktop file beside a GameLib bundle on macOS gives `REMOVED_MAC`, not the Desktop wording.
  </behavior>
  <action>
RED first. Add the behaviours above as unit tests in `exists.rs` `mod tests`, driven through the new pub
`shortcuts_proven_at` on a `FakeHome`. The symlink arms go through `gamelib_testutil::require_link`. Add op-level arms:
in `tests/golden_add.rs`, the darwin refused test (L1727) asserts `!out.exists_after` in place of its comment; in
`tests/remove.rs`, a new macOS test seeds a foreign Desktop file plus a GameLib bundle (`write_mac_app`) and expects the
`REMOVED_MAC` notice. Run `cd src-tauri && cargo test -p gamelib-shortcuts` and record the failures: the new tests fail
or do not compile. Only then implement.

1. `exists.rs`. Move `Verdict` and `judge` here from `remove.rs`, unchanged in logic, as `pub(crate)`, with their doc
   comments. Add:
   - `pub fn shortcut_proven(platform, path, bundle) -> bool`, true exactly when `judge` says Ours.
   - `pub fn shortcuts_proven_at(platform, paths, title: Option<&str>, app_name, windows_desktop) -> bool`. It is built
     on `shortcuts_exist_at`, so the title gating and path selection the `golden/exists` replay pins stay one code
     path. It computes the pair once with `shortcut_files` and injects a predicate that judges the Desktop path with
     the menu path as `bundle` and the menu path with no bundle, the pairing `remove_shortcut_files` uses.
   - `shortcuts_exist` answers from `shortcuts_proven_at`.

   Keep `shortcut_path_present` and `shortcuts_exist_at` pub. The golden replay's first arm and the removal replay's
   raw disk check use them. Say so in `shortcut_path_present`'s doc: it is the TypeScript's bare presence test, kept as
   the replay's stand-in, and no op answers from it any more. Rewrite the module doc. A shortcut is present when the
   creation proof removal uses attributes the item to GameLib (quick 261204-oyh), so a same-named item GameLib did not
   write, or one that cannot be read, is not a shortcut. A dangling Desktop link still counts when it targets the
   bundle path, because Remove deletes it. Path selection and title gating are pinned by `golden/exists`, and the
   changed answers are recorded in `golden/exists/proof-deltas.json`. Fix the existing unit tests' seeds to write
   GameLib bytes, not empty files: `seed_start_menu_link` and the `#[cfg(windows)]` native-source test write the
   UTF-16LE launch URL. Assertions stay as they are.
2. `remove.rs`. Import `Verdict` and `judge` from `crate::exists`; `remove_shortcut_files` and `judge_legacy` are
   otherwise untouched. In `shortcuts_remove`, `exists_after` comes from `shortcuts_proven_at`. `had_desktop_item` is
   `shortcut_proven` on the Desktop path, with the planned menu path as the bundle, still taken before removal.
   Discretion: the Desktop wording should name a Desktop item only when GameLib's own was there, because a foreign one
   is left in place. Update the `RemoveOutcome` doc: `exists_after` means a shortcut GameLib provably wrote is still on
   disk. Remove the now-unused import so clippy stays clean.
3. `add.rs`. `exists_after` comes from `shortcuts_proven_at`, and the `AddOutcome` doc gets the same wording. A refused
   macOS add now answers false, which agrees with `ADD_FAILED`. Remove the unused import.
4. `tests/golden_add.rs`.
   - `LnkRunner` writes a GameLib-shaped scripted `.lnk` instead of the one byte `L`: `lnk_bytes` of a fixed marker
     (`SCRIPTED-LNK `) followed by the spawn's `GAMELIB_LNK_ARGS`, so the scripted write is both proven by
     `is_gamelib_lnk` and distinguishable from any seeded older form. `win32_an_existing_lnk_an_older_gamelib_wrote_is_rewritten`
     compares each rewritten path with exactly those bytes for that path's spawn.
   - Replace the three comments that explain the unasserted `out.exists_after` (L1798, L1915, L2141) with assertions.
     darwin: `!out.exists_after` for every seed. linux and win32: `out.exists_after` is true because of the other
     requested file GameLib wrote; then delete that GameLib file and assert `shortcuts_proven_at` for the same title
     (on win32, with the rig's Desktop folder) answers false while the foreign item, Heroic's included, is still in
     place.
5. `tests/remove.rs`. Flip the three bare-presence op assertions (L647/L653, L835/L837, L894/L896) to `existsAfter`
   false with the success notice (`REMOVED_MAC`, `REMOVED`, `REMOVED`), keeping their `refused` assertions. Reword the
   comment above L416 as a raw disk check. Add the assertion that after the removal no planned item is
   `shortcut_proven`.
6. `src-tauri/src/shortcuts_dispatch.rs`.
   - `exist_answers_false_then_true_once_the_shortcut_is_there`: assert that the bare `Contents` bundle reads false,
     then add through `dispatch_sync("shortcuts_add", ...)` the way the round-trip test does, and assert true.
   - Rename `a_dangling_desktop_link_counts_as_present` to say what it pins. A dangling link to
     `Applications/Plain Game.app` (the bundle path) reads true; replacing it with a link to `Applications/gone.app`
     reads false.

Commit as `fix(quick-261204-oyh): shortcut presence is judged by the creation proofs removal uses`, staging exactly the
six files.
  </action>
  <verify>
    <automated>test "$(grep -c 'is deliberately not asserted' src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs)" = 0 && test "$(grep -c 'pub fn shortcuts_proven_at' src-tauri/crates/gamelib-shortcuts/src/exists.rs)" = 1 && test "$(grep -c 'enum Verdict' src-tauri/crates/gamelib-shortcuts/src/remove.rs)" = 0 && cd src-tauri && cargo test -p gamelib-shortcuts && cargo clippy -p gamelib-shortcuts --all-targets -- -D warnings && cargo fmt -p gamelib-shortcuts --check && rustfmt --edition 2021 --check src/shortcuts_dispatch.rs && cargo test -p gamelib-shell shortcuts_dispatch::</automated>
    Formatter: every path this task writes is a `.rs` file. prettier does not parse those (`{ "ignored": false, "inferredParser": null }`, and `--check` errors), so no `npx prettier --check` is run; `cargo fmt` and `rustfmt` are the formatter checks.
  </verify>
  <done>The RED run was recorded before the implementation. `shortcuts_exist` and both ops' `existsAfter` answer from `shortcuts_proven_at`, with one `judge` shared with removal. Every behaviour above is pinned by a test on Linux, Windows and macOS. The macOS refused add answers `existsAfter: false` alongside `ADD_FAILED`. The whole `gamelib-shortcuts` crate, clippy `-D warnings`, rustfmt and the `gamelib-shell` `shortcuts_dispatch::` tests are green, with test totals recorded against the baseline and symlink skips reported. One commit holds exactly the six files.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: record the golden/exists proof delta</name>
  <files>src-tauri/crates/gamelib-shortcuts/tests/golden_paths.rs, src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/exists/proof-deltas.json</files>
  <behavior>
    - Arm 1 (`exists_replays_every_shortcuts_exist_golden`) is unchanged and still replays all 58 TS answers through `shortcuts_exist_at` with the bare-presence test.
    - Arm 2: each case, seeded exactly as arm 1 seeds it, through the production `shortcuts_proven_at` with no spy, answers the delta's `exists` (false) for a delta case and the TS's answer otherwise. A spy cannot stand in for a GameLib item, and the synthetic registry Desktop has nothing on disk.
    - Arm 3: each delta case with `menu: present`, re-seeded on a fresh profile with its Desktop item as recorded and its menu item written as GameLib writes it, answers true.
    - Gate: the delta keys are exactly the cases whose recorded `exists` is true, except platform `darwin` with Desktop `symlink`. The rule reads the goldens' own inputs, never the code under test. Every entry's reason starts `quick 261204-oyh:` and its `exists` is false.
  </behavior>
  <action>
1. Create `golden/exists/proof-deltas.json` in the shape of the neighbouring `deltas.json`: an object of case id to
   `{ "reason": ..., "exists": false }`, two-space indent, keys sorted. Generate it from the case files with a one-off
   node script kept in the session scratchpad, never committed, applying the gate's rule. Confirm 45 entries. Keep the
   reason one sentence, the same for every entry. It should say that quick 261204-oyh judges presence with the creation
   proofs removal uses; the oracle seeded bare items GameLib did not write, which read absent; and only a macOS Desktop
   link whose target is the bundle path is proven by its target. Do not edit any recorded case file, `MANIFEST.json` or
   `deltas.json`. The oracle was deleted in 94-24, so the TS answers stay as recorded.
2. `golden_paths.rs`.
   - Add `proof-deltas.json` to the loader's skip list (L135-139).
   - Extend the module doc with a paragraph on `golden/exists/proof-deltas.json` (quick 261204-oyh): what arm 1 still
     pins, what the delta records, and what arm 3 proves (that the delta is about ownership, not path selection).
   - Add a separate `#[tokio::test]` replaying arms 2 and 3, reusing `load`, `Profile`, `seed`, `reg_runner`,
     `platform_of` and the stem deltas' `appName` exactly as arm 1 does.
   - For arm 3, seed the case with its menu treated as `none`, so `seed` makes only the Desktop item, then write the
     menu item the way GameLib does:
     - Linux: `linux::write_desktop_file` at the menu path, runner `legendary`, no icon, no mode.
     - macOS: `mac::write_mac_app` with the profile's `shell_exe`.
     - Windows: `lnk_bytes`-shaped UTF-16LE bytes of `"gamelib://launch?appName=<app>&runner=legendary"` at the menu
       path. PowerShell cannot run in a test.
   - Anti-vacuity: arm 2 must cover at least 80% of the cases, as arm 1 does, and arm 3 must cover every
     `menu: present` delta case the host could seed (25, fewer only by a reported symlink skip). Print both counts on
     stderr.
   - Add the gate as its own `#[test]`, next to `the_exists_deltas_are_exactly_the_cases_whose_title_sanitizes_to_nothing`.

Run the new tests once against a deliberately wrong delta (drop one key) to see the gate fail, restore it, and
record that in the SUMMARY. Commit as
`test(quick-261204-oyh): record the golden/exists proof delta against the TypeScript's presence answers`, staging
exactly the two files.
  </action>
  <verify>
    <automated>node -e "const d=require('./src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/exists/proof-deltas.json');const k=Object.keys(d);if(k.length!==45||k.some(i=>d[i].exists!==false||!String(d[i].reason).startsWith('quick 261204-oyh:')))process.exit(1)" && GOLDEN_STATUS="$(git status --porcelain -- src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/exists)" && test -z "$(printf '%s\n' "$GOLDEN_STATUS" | grep -v 'proof-deltas.json')" && cd src-tauri && cargo test -p gamelib-shortcuts --test golden_paths && cargo clippy -p gamelib-shortcuts --all-targets -- -D warnings && cargo fmt -p gamelib-shortcuts --check && cd .. && pnpm exec jest --runTestsByPath src/backend/__tests__/shortcutsFixtureRedaction.test.ts</automated>
    Formatter: `golden_paths.rs` is a `.rs` file (no prettier parser), so `cargo fmt` is its check. `proof-deltas.json` sits under the golden fixtures, which prettier ignores (`{ "ignored": true, "inferredParser": null }`), so a `--check` would be vacuous and is omitted; it is hand-matched to `deltas.json`.
  </verify>
  <done>`proof-deltas.json` holds the 45 rule-derived entries; no recorded case, manifest or `deltas.json` changed. Arm 1 is unchanged and green. Arm 2 replays the delta through the production function. Arm 3 shows every seeded GameLib menu item still reads present across all titles and platforms. The gate holds the key set to the rule and was seen to fail on a broken delta. The redaction scan passes. One commit holds exactly the two files.</done>
</task>

<task type="auto">
  <name>Task 3: the renderer docs say what existsAfter now means, and the todo is closed</name>
  <files>src/backend/sidecar/shortcutsResolvers.ts, src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts, src/frontend/screens/Game/GamePage/actions/__tests__/shortcutsToggle.test.ts, .planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md, .planning/todos/completed/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md</files>
  <action>
1. TS, comments and one test only; no logic changes.
   - `shortcutsResolvers.ts`: the `existsAfter` doc (L36) and the module doc's `existsAfter` sentence say the answer
     is whether a shortcut GameLib wrote is on disk once the op settles, and that a same-named item GameLib did not
     write is not one (quick 261204-oyh).
   - `shortcutsToggle.ts`: the doc block says the same of "do shortcuts exist now". The partial-write sentence stays
     true and stays.
   - `shortcutsToggle.test.ts`: inside the `setFailed` describe, add one case for the quick 261128-t0m refused macOS
     add. `addShortcut` resolves false, because Rust no longer counts the foreign bundle. The test asserts the switch
     state is set to false and `setFailed` ends true: the inline failure agrees with Rust's `ADD_FAILED`.

   Before editing, run the verify's jest command on the untouched tree as the baseline. Afterwards, no suite green at
   baseline may be red, and the toggle suite gains exactly one passing case. Commit as
   `test(quick-261204-oyh): the shortcuts switch reads only GameLib's own shortcuts`, staging the three TS paths.
2. Run `git mv` on the todo from `.planning/todos/pending/` to `.planning/todos/completed/`, keeping its frontmatter
   and body. Append `## Resolution (quick 261204-oyh, 2026-12-04)` in the style of the completed
   `2026-11-29-stem-less-...` todo. Cover:
   - What changed: removal's verdict moved into `exists.rs` and is shared; `shortcuts_proven_at` answers
     `shortcuts_exist`, add's and remove's `existsAfter`, and remove's macOS Desktop wording.
   - That presence now equals what Remove can delete. A dangling Desktop link to the bundle path still counts; a link
     elsewhere, a Heroic item and an unreadable item do not.
   - The refused macOS add now gives `existsAfter: false`, agreeing with `ADD_FAILED`. A Remove that leaves only a
     foreign item now turns the switch off with the success notice.
   - The golden record: arm 1 unchanged; `proof-deltas.json` with 45 entries; the positive arm count.
   - Where the todo was not exact: the TS files needed only doc comments and one named test, because the renderer
     already sets its state from the answer alone. Also the `LnkRunner` and shell-test fallout.
   - Residuals, honestly: an unreadable GameLib item reads absent, and Add then reports a failure rather than a
     refusal. A partial add still answers true with `ADD_FAILED` by the 261012-ca6 / D-18 rule. A file crafted to
     carry GameLib's marker reads present, the D-22 residual. The ubuntu CI leg owes the real-Unix-symlink run of the
     darwin arms.
   - Measured test totals before and after, the local symlink skips, and the three commit shas.
3. Run `pnpm planning-gates`. Then start `graphify update .` from the repo root in the background. It is AST-only and
   has run past 3 minutes before; the graph is not committed. Commit the move and the Resolution as
   `docs(quick-261204-oyh): close the shortcut presence todo`, staging only the two todo paths.
  </action>
  <verify>
    <automated>npx prettier --check src/backend/sidecar/shortcutsResolvers.ts src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts src/frontend/screens/Game/GamePage/actions/__tests__/shortcutsToggle.test.ts && pnpm exec eslint src/backend/sidecar/shortcutsResolvers.ts src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts src/frontend/screens/Game/GamePage/actions/__tests__/shortcutsToggle.test.ts && pnpm exec jest --runTestsByPath src/frontend/screens/Game/GamePage/actions/__tests__/shortcutsToggle.test.ts src/backend/sidecar/__tests__/shortcutsResolvers.test.ts src/backend/sidecar/__tests__/flowRegistrationCensus.test.ts src/backend/sidecar/__tests__/ipcDomainCensus.test.ts src/backend/__tests__/humbleShortcutsShimSchedule.test.ts && test -f .planning/todos/completed/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md && ! test -e .planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md && grep -q "^## Resolution (quick 261204-oyh" .planning/todos/completed/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md && pnpm planning-gates</automated>
    Formatter: the three TS paths are seen by prettier (`{ "ignored": false, "inferredParser": "typescript" }`), so they are checked above. The two todo paths are under `.planning/`, which prettier ignores (`{ "ignored": true, "inferredParser": null }`), so a `--check` would be vacuous and is omitted; the Resolution is hand-matched to the surrounding completed todos.
  </verify>
  <done>The TS docs say `existsAfter` and `shortcutsExists` mean a GameLib shortcut; the toggle suite has the named refused-add case; prettier, eslint and the scoped jest suites are green against baseline. The todo is in `completed/` with a Resolution naming the change, the golden record, the residuals, the counts and the shas. `pnpm planning-gates` passes. The two commits hold only their own paths.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| user-writable Desktop, Applications, Start Menu folders -> presence verdict | Anyone can place a file, folder or link at a shortcut path; its content is untrusted and now decides the answer |
| Rust op answer -> TS resolver -> renderer switch | `existsAfter` / `shortcutsExists` is the only thing the renderer sets the switch and the inline failure from |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261204oyh-01 | Spoofing | `exists.rs` `shortcuts_exist` reading a foreign same-named item as GameLib's shortcut (the todo's defect: the switch on, Remove refusing, the switch stuck) | medium | mitigate | Presence is `judge` == Ours, the same function `remove_shortcut_files` deletes by, so an item reads present only when Remove can delete it. Unit tests per platform (foreign and Heroic `.desktop`/`.lnk`, a bare bundle, a file at the bundle path, a link elsewhere) and the 45-entry golden delta prove foreign items read absent. |
| T-261204oyh-02 | Repudiation | the refused macOS add answering `existsAfter: true` while the notice says it failed | low | mitigate | `existsAfter` is computed by the proofs. The darwin refused-add test asserts `!out.exists_after` with `ADD_FAILED` for all three seeds, and the jest case pins that the renderer then shows the inline failure. |
| T-261204oyh-03 | Tampering | a link at a shortcut path steering the verdict to another file | medium | mitigate | `judge` uses `symlink_metadata` and `read_link` and follows no link. A Linux or Windows link is never a shortcut. A macOS Desktop link counts only when its target is exactly the bundle path from `shortcut_files`. Tests cover a link elsewhere and a dangling link to the bundle path. |
| T-261204oyh-04 | Spoofing | a file crafted to carry GameLib's marker and launch URL | low | accept | The attacker already needs write access to the user's own Desktop, Applications or Start Menu folder; this is the same residual D-22 accepts for removal and the writers. |
| T-261204oyh-05 | Denial of service | the mount probe now reads file content | low | accept | At most two items per probe, each read bounded by `MAX_PROOF_BYTES` (64 KiB), only regular files; a bundle proof reads two small files. No new process, timer or task (the Rust shutdown contract is untouched). |
| T-261204oyh-06 | Information disclosure | logging a path or title while judging | low | mitigate | The verdict adds no `ctx.note` line; existing lines stay fixed-phrase (T-28-04). |
| T-261204oyh-07 | Repudiation | an unreadable GameLib item reads absent | low | accept | Refuse on unknown, as removal already does: the switch shows off and Add then reports a failure (`WriteRefused::Failed`), so nothing is overwritten silently. Recorded in the Resolution. |
| T-261204oyh-SC | Tampering | npm/pip/cargo installs | low | accept | No package is installed or added; every crate and module used is already a dependency. |
</threat_model>

<verification>
- `cd src-tauri && cargo test -p gamelib-shortcuts` (all targets) and `cargo test -p gamelib-shell shortcuts_dispatch::`
  are green, with totals recorded against the baseline and symlink skips reported.
- `cargo clippy -p gamelib-shortcuts --all-targets -- -D warnings`, `cargo fmt -p gamelib-shortcuts --check` and
  `rustfmt --edition 2021 --check src/shortcuts_dispatch.rs` are clean.
- `proof-deltas.json` has 45 entries, and no other file under `golden/exists` changed.
- Scoped prettier, eslint and jest over the TS paths are green against baseline; the fixture redaction scan passes.
- `pnpm planning-gates` passes.
- `git log -4 --stat` shows four commits, each holding only its own paths. Neither of the pre-existing dirty files
  (`boot_bounds.rs`, `steamLoginPollLifecycle.test.tsx`) appears in any of them.
</verification>

<success_criteria>
- A user with their own same-named launcher, bundle or `.lnk` sees the shortcuts switch off for that game, on every
  platform, and Add tells them it could not create shortcuts, inline and in the notice alike.
- A GameLib shortcut, including a dangling macOS Desktop link to its bundle, still reads present, and Remove still
  turns the switch off once GameLib's items are gone, whatever foreign item remains.
- The TypeScript's presence answers stay pinned for path selection, and the changed answers are a recorded,
  rule-gated delta.
- The todo is closed with a Resolution.
</success_criteria>

<output>
Create `.planning/quick/261204-oyh-shortcuts-exist-and-existsafter-read-a-f/261204-oyh-SUMMARY.md` when done
</output>
