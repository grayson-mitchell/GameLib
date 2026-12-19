# Phase 98.2 deferred items

## From 98.2-01 (2026-12-19)

Code left unreachable by the retirement of the launch hook channel. None of it was in the plan's files.

- `src-tauri/crates/gamelib-launch/src/funnel/run.rs`: the `sidecar_lost` path (a launch hook answering
  `HookError("sidecar")`, then skipping the presence clear and the GOG playtime post). No hook answers `sidecar` now.
- `src/backend/logger/targetWriter.ts`: the `rotationOwed` option, `rotationClaimed` and the "return the rotation to the
  funnel" branch have no production caller; only `targetWriter.test.ts` reaches them.
- `src-tauri/crates/gamelib-nile/src/launch/hooks.rs` and `gamelib-sideload/src/launch/hooks.rs`: `answer` and
  `hook_refusal` (the port of the TS frame handler) are called only by each crate's `golden_hooks.rs` replay.

## From 98.2-02 (2026-12-19)

Code left without a production caller by the retirement of the runner-call path and the six library and known-fix
channels. None of it was in the plan's files.

- `src/backend/logger/index.ts`: `getRunnerLogWriter` (and its `runnerLogWriters` map) had one production caller, the
  boot wiring of the adapter's `callRunner`. Only tests reach it now (`loggerWriters.test.ts`, and the Steam bottle tests
  that mock or spy it).
- `src-tauri/crates/gamelib-launch`: the `launch_runner_call` op (dispatched by name) is now reached only by the shell's
  kill, abort and tracked-kill tests (`launch_dispatch.rs`), `bin/stub_game.rs` and the crate's own tests.

## From 98.2-03 (2026-12-19)

Rust removals that still build their own short protected-root list. 98.2-03 routed the download host's two cancel
deletes through `protected_roots_now`; these were not in the plan's files. Each deletes GameLib's own data under a trust
root, so the list is a second anchor there, not the only one. The plan's must-have "every Rust removal that builds its
own protected roots uses that one function" is therefore met for the shell's download deletes, not for these.

- `gamelib-engine`: `bottles/lifecycle.rs` `remove_created_bottle_dir` and `fallback/prune.rs` `remove_guarded` pass the
  home folder only. Measured: with `defaultInstallPath` naming the target, both still delete it.
- `gamelib-wine`: `runtimes.rs` and `manager/mod.rs` `remove_guarded` pass home, app folder and tools folder.
- `gamelib-knownfix`: `overlay/install.rs` passes its own `protected` list.
- Not audited for this: the trust-rooted deletes in `gamelib-shortcuts` (`remove.rs`, `steam/art.rs`) and
  `gamelib-steambridge` `clone/fs.rs`.

## From 98.2-19 (2026-12-20)

A runner move's protected roots guard only the old folder, not its files. `gamelib-launch` `move_on_unix` moves with
`rsync --remove-source-files` (or `mv -f`), so the source's files leave before `remove_old_install` asks the safety
guard about the folder. A move takes the files to the destination rather than deleting them, and the TypeScript did the
same, but a recorded install path that names a protected folder would still have its contents moved. Checking the source
with `check_removal` before the mover runs would refuse that move. It is every runner's mover and none of this plan's files.
