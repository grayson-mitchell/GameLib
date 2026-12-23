# Deferred items (quick task 261223-n5s)

Found while verifying, outside this task's changes, not fixed.

1. `src-tauri/src/downloads_host.rs`, test `a_steam_cancel_delete_answers_what_the_delete_function_answered` fails.
   Commit `cbe2d9d43d` (90.3 WR-03) mapped the refusal reason "install restarted" to `CancelDelete::NothingToDelete`
   and updated one test but not this one, which still expects `Refused` (the row near line 1555).
2. `src-tauri/crates/gamelib-steambridge/tests/two_sessions.rs`, test
   `an_appid_that_is_a_prefix_of_another_never_crosses_with_it` failed once (`Starting` where `Running` was expected)
   and passed 3 of 3 on rerun. Timing flake.
