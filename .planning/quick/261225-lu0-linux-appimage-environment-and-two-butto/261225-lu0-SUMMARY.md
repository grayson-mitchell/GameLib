---
phase: quick-261225-lu0
plan: 01
subsystem: linux-appimage-environment-and-dialogs
tags: [linux, appimage, child-env, gtk, dialogs, gate]
status: complete
requirements: [QUICK-261225-lu0]
commits: 3
plan_head_before: 2cfaf927dd62f00c44844270c5d9a20a974c0bb5
actuals:
  tokens: 19400
  tasks: 3
  commits: 3
key-files:
  created:
    - src-tauri/crates/gamelib-core/src/child_env.rs
    - src-tauri/crates/gamelib-proc/tests/child_env.rs
  modified:
    - src-tauri/crates/gamelib-proc/src/spawn.rs
    - src-tauri/crates/gamelib-proc/src/spec.rs
    - src-tauri/crates/gamelib-proc/src/bin/standin.rs
    - src-tauri/src/dialogs.rs
    - src-tauri/src/shell_open.rs
    - meta/__tests__/rustSourceRules.test.ts
    - meta/__tests__/tauriShellSource.test.ts
---

# Quick 261225-lu0: Linux AppImage environment and the two-button box

One cleaning module (`gamelib_core::child_env`) now sits behind every shipped Linux spawn, and Linux
custom-label boxes are an in-process GTK dialog that returns the clicked button's index. Code and tests
only: nothing pushed, tagged, versioned or released.

## Commits

| Task | Commit | What |
| --- | --- | --- |
| 1 | `1aa79d878d` | `child_env` module, `gamelib-proc` choke point, real-child test |
| 2 | `8cd9ccc2b2` | opener, deep-link commands, direct spawns, snapshots, source gate |
| 3 | `130a481636` | GTK dialog, `gtk_response_choice`, source gate, both todos |

## Fault 1: the AppImage environment

- `gamelib_core::child_env` (std only, every OS, inactive off Linux and outside an AppImage): `ChildEnv::from_parts`
  (pure), `current()` (per call, never cached), `apply`, `scrub`, `vars_os`, `vars`, `EnvBase::{Inherited, Cleared}`.
  Entries under `$APPDIR` are dropped by path component (so `.mount_GameLiXY` is not under `.mount_GameLiX`), empty
  entries only in a list that lost one, the hook's `/usr/share` behind the last dropped `XDG_DATA_DIRS` entry, a
  list left with nothing is removed. A value set on the command keeps its own entries; only the AppImage's entries
  that it copied from the process's own value go.
- `gamelib-proc`: `scrub` is called in `spawn_helper_with_pipes`, `spawn_helper_tokio` (through a new
  `spawn_helper_tokio_based`), `run_exit_helpers`, `spawn_game` and `spawn_game_tracked` (new `*_based` siblings,
  `prepare_game`) and the `ps` probe. `run_spec` with `replace_env` and `ProcGameSpawner` say `Cleared`.
  `reaper.rs` is left alone on purpose (GameLib's own binary).
- The opener: `shell_open::open_with_system` starts `open::commands(target)` through the new
  `gamelib_proc::spawn_first_detached` on Linux (used by `open_external`, the Steam wrap opener, the native
  `openExternalUrl` channel and `shell_open_path`); `reveal_item` stays on the plugin (confirmed in the plugin
  source: D-Bus `FileManager1` then the OpenURI portal, no child). No renderer path reaches the plugin's own open
  commands (`opener:default` is not granted, `open_js_links_on_click(false)`).
- Deep-link registration: inside an AppImage only, `update-desktop-database` and `xdg-mime default` are run again
  clean through `ProcRunner::helper("deep-link")` on the async runtime, 10 s each, holding a `Registrant`, ended by
  the shutdown token, failure only logged. It runs whether or not `register_all` returned an error, because the
  plugin's `?` after `update-desktop-database` would skip `xdg-mime`.
- Direct spawns scrubbed: `systemd-inhibit` (`wake_lock/linux.rs`), both steampoll runners. Snapshots cleaned:
  `has_executable` (settings_native), `wine_run_host`, `runner_host` (PATH read from the same snapshot) and the
  Steam launch `game_env`.
- Failed helpers' stderr is NOT logged: legendary, gogdl and nile can print authorization codes and URLs there,
  and there is no redaction (plan decision, T-lu0-03).
- Gate (`rustSourceRules.test.ts`, "child processes get no AppImage environment"): per file, bare `Command::new(`,
  `.opener()` and `env::vars(_os)(` in shipped code (test modules, `src/bin`, `*-cli`, gamelib-testutil left out).
  New, removed and stale rows fail; it has can-fail cases (planted spawn, opener, snapshot; same text in a comment or
  a test module is not counted; code after a test module still is). It cannot see a spawn inside a dependency.

### The gate's table of exempt sites

| File | Site | Reason |
| --- | --- | --- |
| `src-tauri/src/keyring_dispatch.rs` | 1 spawn | macOS only: osascript asks Finder to select a path |
| `src-tauri/src/native_handlers.rs` | 1 snapshot | Windows only: registry `%VAR%` expansion, never reaches a child |
| `src-tauri/src/shell_open.rs` | 3 opener | reveal stays on the plugin (D-Bus); the other two are the non-Linux arms |
| `src-tauri/src/shortcuts_dispatch.rs` | 1 snapshot | Windows only: registry `%VAR%` expansion |
| `src-tauri/src/steambridge_dispatch.rs` | 2 spawns | macOS only: osascript, and per-bottle `wineserver -k` through `run_exit_helpers` (scrubbed) |
| `src-tauri/src/steamcm_dispatch.rs` | 1 spawn | macOS only: `pgrep` |
| `src-tauri/src/wake_lock/linux.rs` | 1 spawn | scrubbed there: `systemd-inhibit` |
| `gamelib-core/src/child_env.rs` | 2 snapshots | the cleaning itself |
| `gamelib-depot/src/steam_api_pin.rs` | 2 spawns | macOS only: codesign |
| `gamelib-info/src/sysinfo/host.rs` | 1 spawn | macOS only: sysctl |
| `gamelib-launch/src/game/spawn.rs` | 1 spawn | `spawn_game_tracked_based` scrubs (Cleared) |
| `gamelib-proc/src/probe.rs` | 1 spawn | scrubbed there: `ps` |
| `gamelib-proc/src/reaper.rs` | 1 spawn | GameLib's own binary, needs the image's libraries |
| `gamelib-proc/src/runner.rs` | 2 spawns | through `spawn_helper_tokio`, which scrubs |
| `gamelib-proc/src/spec.rs` | 1 spawn | through `spawn_helper_tokio_based`, which scrubs |
| `gamelib-steamcm/src/macowned.rs` | 1 spawn | macOS only, through `spawn_helper_tokio` |
| `gamelib-steampoll/src/runtime.rs` | 2 spawns | scrubbed there (testing runner) |

## Fault 2: the last button of a custom-label box

- `show_button_dialog_linux` (dialogs.rs): `gtk::MessageDialog`, no parent, modal, the title as primary text and
  window title, the message as secondary text, both set as GObject properties (data, never a printf format), the
  message-area labels selectable, each label added with `ResponseType::Other(index)`, `connect_response` sends
  `gtk_response_choice(..)` and destroys the dialog (no nested `run()`). `rpc_dialog_message` now has three
  branches: macOS NSAlert (unchanged), Linux GTK (two and three buttons alike), Windows rfd (gate is
  `not(any(macos, linux))`). The single-button box is unchanged.
- `gtk_response_choice(response, count)`: index below count is the button; every negative built-in id and any index
  at or past the count is `None`.
- Comments corrected: `two_button_choice`, `three_button_choice` and the block above `rpc_dialog_message` now state
  that rfd 0.16.1's GTK3 async path returns plain Ok/Cancel/Yes/No and Cancel for the last button as well as for Esc.
- `tauriShellSource.test.ts` `customLabelBoxProblems`: rfd's custom-label constructors (and `AsyncMessageDialog`)
  must follow the Windows gate; macOS and Linux branches must each show their own dialog with no label-count
  condition; branch order is pinned. Can-fail cases added for the Linux shape, a missing branch and wrong order.

### Callers of two- and three-button boxes (behaviour now changing on Linux)

A dismissal (Esc, close) stays `null` everywhere. What changes is that the last button now arrives as its index,
where before it arrived as `null`:

| Caller | Buttons | Before on Linux | Now |
| --- | --- | --- | --- |
| `quit_native.rs` (`answer_from_box`) | No / Yes | Yes read as dismissal: the quit did nothing | Yes (1) quits and ends work; Esc, close and No stay |
| `app_update_native.rs` (`ask_install`) | Not now / Install | Install read as dismissal: never installed | Install (1) installs; dismissal is Not now |
| `downloads_launch_gate.rs` via `launch_dispatch` `ShellDialogs` | Play anyway / Update now / Don't ask again | buttons 1 and 2 (3 on rfd) lost: always Play anyway | Update now (1) queues the update, Don't ask again (2) is recorded; dismissal is Play anyway |
| `launch_dispatch.rs` `ShellDialogs` (the prepare steps: wine check and the other two-label questions) | two labels, first is the safe one | the confirming second button read as `None` | the second button is `Some(1)` and acts; `None` still never reads as Yes (also filtered `< shown`) |
| `links_native.rs` (`prompt_options`) | Don't launch / Launch | Launch read as dismissal | Launch (1) launches; dismissal does not |
| `mac32_offers.rs` (`choose`) | per prompt | macOS-only feature, no Linux caller | unchanged |
| `boot_native.rs` rosetta warning, `links_native` not-found / launch-failed | one OK button | unchanged | unchanged (single-button path not touched) |

No caller needed a change: each already treats `null` as stay/cancel and the last index as the confirming choice.

## Test results seen

- `cargo test -p gamelib-core child_env`: 15 passed.
- `cargo test -p gamelib-proc`: all suites green, including `tests/child_env.rs` 2 passed (8 repeated runs, no
  flake) and `spawn_first` 3 passed; lib 65 passed, 1 ignored. A mutation (apply made a no-op) turned both
  `child_env` tests red, then was reverted.
- `cargo test -p gamelib-launch`: green (317 passed in the lib suite). `cargo test -p gamelib-steampoll`: green.
- `cargo test -p gamelib-shell`: 2147 passed, 0 failed, 4 ignored (was 2145 before Task 3's two new tests).
- Display test `dialogs::tests::the_linux_dialog_answers_the_clicked_button_and_none_when_closed`, run once with
  `--ignored --test-threads=1` on DISPLAY=:1: 1 passed (index 1 gives Some(1), index 0 Some(0), DeleteEvent and
  Cancel give None; a box was shown briefly on the desktop; `%s`, `%d`, `%n` in the texts do not misbehave).
- jest (`meta/__tests__/rustSourceRules.test.ts`, `tauriShellSource.test.ts`, `cargoFeatures.test.ts`): 434 passed;
  `rustSourceRules` and `tauriShellSource` alone 411 passed. `pnpm planning-gates`: 12/12.
- `cargo fmt --all -- --check` clean; `cargo clippy` on core, proc, steampoll, shell: no warning in a touched
  line (the five that print in `main.rs`, `humble_helpers.rs`, `layout.rs` are older). Prettier check clean on both
  test files; the two todos and this file are under `.planning`, which prettier ignores.
- `git diff src-tauri/Cargo.lock`: one added line (`"open",` in gamelib-shell's dependency list), no new crate.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The ETXTBSY race in the new real-child test**
- **Found during:** Task 1. Two tests copying and exec'ing the stand-in in parallel failed once with a spawn error.
- **Fix:** a process-wide `Mutex` around copy-and-run in `tests/child_env.rs`; 8 reruns clean.

**2. [Rule 1 - Bug] Gate walk matched the main.rs literal**
- **Found during:** Task 2. `tauriShellSource.test.ts` forbids any other test naming `src-tauri/src/main.rs`; the
  new `mustRead` list in `rustSourceRules.test.ts` did. Replaced by `launch_dispatch.rs`.

**3. [Rule 3 - Blocking] The gate's test-module stripper had to learn more attribute shapes**
- `#[cfg(all(test, unix))]` and attributes stacked between the `cfg` and `mod` are handled; `cfg(not(test))` is not
  treated as test code.

### Smaller departures

- `shell_open_path` on Linux goes through `open_with_system` (the plan said keep `open_path` off Linux).
- `show_button_dialog_linux` returns the dialog (the plan's signature returned nothing) so the display test can
  drive it.
- The non-Linux/non-macOS arm is gated `not(any(target_os = "macos", target_os = "linux"))` instead of `windows`
  so any other target still compiles; the source gate names that exact gate.
- `native_handlers.rs` and `shortcuts_dispatch.rs` needed no change: their snapshots are Windows only and never
  reach a child, so they are rows in the gate's table.
- A standin mode `child-env` was added beyond the four paths the plan names (`game-cleared`, the `ProcGameSpawner`
  shape with `EnvBase::Cleared`).
- Task 2's jest command in the plan (`--selectProjects Meta <files>`) swallows the file names as project names and
  ran the whole Meta project (172 suites, one real failure, deviation 2); the files-first form runs only the named ones.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register. T-lu0-01 (scheme and path checks stay before `open_with_system`, pinned by the
`open_external` source test) and T-lu0-04 (only an index below the button count is a button) are covered by tests.

## Not run / for a real AppImage

macOS and Windows builds were not built; their changes are `cfg` lines and the Windows arm of `rpc_dialog_message` is
the old rfd code with a wider gate. Nothing in a real AppImage was run (no AppImage built, GameLib and Steam not
started). The live checklist for the next draft:

| 99-UAT item | What to look at |
| --- | --- |
| 58 | Epic and GOG sign-in work; the update offer's "Install" button acts |
| 68 | Yes to the quit question quits; Esc and closing the box stay |
| 71, 73 | A Windows game starts under Proton, with and without umu |
| 75 | Proton-CachyOS (.tar.xz) unpacks |
| 76 | EAC and BattlEye runtimes unpack |
| 78 | Anti-cheat information still shows |
| 82 to 86 | Epic overlay, `eos-overlay info`, real Epic and GOG output |
| 79 (extra) | With Steam closed, Play starts Steam; `/proc/<steam pid>/environ` has no `.mount_GameLi` path and no PYTHONHOME |
| extra | A link opens in the browser, a `gamelib://` link reaches GameLib, sign-in windows still render (WebKit keeps its environment), the Steam update question's third button acts, the repeated deep-link commands run clean |

## Self-Check: PASSED

Created files exist (`child_env.rs`, `tests/child_env.rs`); commits `1aa79d878d`, `8cd9ccc2b2`, `130a481636` are on
`main`; the `git rev-list --count` from the ledger base is 3; the working tree holds only the unrelated files the
task named.
