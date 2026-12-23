---
quick_id: 261223-o1e
status: complete
date: 2026-12-23
commits: [457a317023, cd5ad7d89f, 5cab306775]
---

# Quick 261223-o1e: Phase 91.1 review findings

- **WR-01:** `EngineCtx.settings_facts` is filled once by the shell; the Epic, GOG, Amazon and sideload settings reads use it.
  One test per store shows GameMode on by default in a Flatpak. Each failed before the fix.
- **IN-01:** `legendary info` gets no `--platform` when none is recorded. The test failed before the fix.
- **IN-02:** `launch_dispatch::decoded_host` logs one fixed line, without the value, before the empty fallback. It replaces
  every copy of the silent fallback in the shell.
- **IN-03:** five watcher tests run on tokio's paused clock, and each write must change the file's length. 25 runs of 25 passed.
- **WR-03:** already fixed by 91.2-01 (`dee0e4fa60`).

**Checks (macOS):** the engine and four store crates pass in full (1,483 tests). Clippy is clean on them. No Flatpak was run.

**Shell crate: 2,136 pass, 3 fail, none from this task:**

- `launch_dispatch::...the_installed_context_carries_the_funnel_shell...` looks for `wake_lock::wake_lock_start(kind)`,
  which `cf284bd121` replaced. The same commit left `wake_lock_start` unused (one warning).
- `tests::shell_source_files_names_every_shell_module_file`: `deep_link_diag.rs`, `deep_link_intake.rs` and
  `game_in_flight.rs` are not in `SHELL_SOURCE_FILES`.
- `downloads_host::tests::a_steam_cancel_delete_answers_what_the_delete_function_answered`: `NothingToDelete`, not `Refused`.

Clippy also stops on the shell's test target at `single_instance/macos_launch_url.rs:200` (an operation that is always zero).

**Deviation:** planned and executed inline, without the planner and executor subagents.
