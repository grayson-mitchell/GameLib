# Deferred items, phase 96.3

## 96.3-02

- `session::launch::tail_tests::the_real_deadline_callback_ends_the_launch_and_its_effects_end_the_record` (a unit
  test in `gamelib-steambridge/src/session/launch.rs`, 96.2-08) fails at HEAD `48f761448a` before any 96.3-02 change
  (verified on a clean detached worktree of HEAD on 2026-12-11): `dialog didnt-start is made once` with the calls
  `[settle-cancel, ensure, arm, redist, kill, helper-stop, clear-selection, engine engine_ledger_mark_stopped]`. The
  test is timing-dependent: it failed on every isolated run (5 of 5, with and without 96.3-02) and passed in one full
  `cargo test -p gamelib-steambridge` run. Its settle loop leaves as soon as the registry is empty, but the fired deadline's last effect (the dialog) comes after
  the ledger stop mark, which runs on a plain OS thread (quick 261211-9uv port), so on this machine the test reads the
  calls before the dialog. Out of scope for 96.3-02 (nothing it changed touches the deadline effects); not fixed.
