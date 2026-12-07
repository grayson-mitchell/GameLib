---
created: 2026-11-26T13:00:00.000Z
title: "The use-another-wine dialog holds the launch registrant through shutdown instead of cancelling"
area: launch
files:
  - src-tauri/src/launch_dispatch.rs:46-63 (ShellDialogs::ask blocks in rpc_dialog_message)
  - src-tauri/crates/gamelib-launch/src/prepare/dialogs.rs:23-29 (the synchronous LaunchDialogs::ask)
  - src-tauri/crates/gamelib-launch/src/lib.rs:316-332 (guarded, the select! against the shutdown token)
severity: medium
platform: any
ready: code
---

## Problem

`LaunchDialogs::ask` is a synchronous trait method called from inside `async fn check_wine_before_launch`.
`ShellDialogs::ask` blocks in `rpc_dialog_message` (`rx.recv()`) until the user answers. While the thread is parked, the
`tokio::select!` in `guarded` that races `token.cancelled()` is never polled, so the `launch` registrant stays held
until the user clicks, and a quit with the dialog open waits out the 3.5 s drain instead of cancelling the op. This is
the shape the Rust shutdown contract (D-21, the Rust shutdown contract in CLAUDE.md) forbids: a registrant held on
in-flight work that does not watch the token.

Found by 88.1-REVIEW.md WR-04, confirmed by 88.1-VERIFICATION.md (by reading the code; the source comment at
`launch_dispatch.rs:40-45` says as much; a warning).

## Solution

Make `ask` return a future, or run it through `tokio::task::spawn_blocking` and `select!` the join handle against the
shutdown token, treating cancellation as a dismissal (`None`). A dismissal already means "No", so a shutdown mid-dialog
degrades correctly.

## Resolution (quick 261129-21t, 2026-11-29)

**Cause.** `LaunchDialogs::ask` was a synchronous trait method called from async code, and `ShellDialogs::ask` waited
inside `rpc_dialog_message` (`rx.recv()`) on the op's own thread. Two `select!`s that race the shutdown token went
unpolled while it waited: `guarded`'s (registrant `launch`) and, for a Play, the funnel's spawned launch task's
(registrant `launch-funnel`, which also held one of the crate runtime's two workers). So a quit with the question open
waited out the 3.5 s drain budget.

**Change.** `LaunchDialogs::ask` returns `gamelib_core::process::BoxFuture<Option<usize>>`. The crate's `dialogs::ask`
is `async`: it returns `None` once shutdown has begun (no question, no raised window), and otherwise races the dialog's
future against the shutdown token (`biased`, token first), answering `None` on cancellation. `check_wine.rs`
(`continue_with_found_wine`, both call sites) and `error_handler.rs` (`ask_force_uninstall`) await it. `ShellDialogs`
shows the native box on a `launch-dialog` thread of its own through `ask_on_own_thread` and answers through the
existing `hook_slot`, so no thread of the op is parked. A thread that would not start, or ended without answering, is
`None`.

**Decision.** A future, not `tokio::task::spawn_blocking`: dropping a tokio runtime waits without limit for its
blocking tasks, so a question nobody answers would hang a `#[tokio::test]` runtime and any runtime that is ever dropped,
and the shell's precedent is a named `std::thread` (`HOOK_THREAD_NAME`, `SidecarManagerHooks::ask_with`), not the shared
blocking pool. The todo's second half is kept: a shutdown while the question is open is a dismissal, which
`checkWineBeforeLaunch` already reads as "No", so it ends in "User canceled the launch". The `launch-dialog` thread
holds no registrant and is not exit work; one still waiting at exit ends with the process.

**Verification.** Four new tests in `tests/utils_pieces.rs` plus the shell's two. Crate:
`a_shutdown_while_the_wine_change_question_is_open_ends_the_op_and_releases_the_launch_registrant` (inside `guarded`:
`launch_check_wine_before_launch:shutdown`, an empty `drain(50 ms)`, one question),
`a_shutdown_while_the_wine_change_question_is_open_is_a_no_and_the_launch_is_not_continued`, and
`once_shutdown_has_begun_no_question_is_shown_and_no_window_is_raised`. Shell:
`a_launch_dialog_is_shown_on_a_thread_of_its_own_and_never_blocks_the_caller` and
`a_launch_dialog_thread_that_ends_without_answering_is_a_dismissal`. `cargo test -p gamelib-launch --no-fail-fast` on
Windows: 323 to 326 passed, 0 failed before and after in every binary (`utils_pieces` 7 to 10); the shell's
`launch_dispatch::tests` 64 to 66 passed, 0 failed. Two mutations, each reverted: removing the already-cancelled early
return turned `once_shutdown_has_begun_...` red; replacing the `select!` with a plain await turned the `..._is_a_no_...`
test red on its 10 s timeout, while the guarded test stayed green (its own `select!` catches the shutdown, which is why
both tests exist). rustfmt clean on all five files; the clippy count citing them is 0 before and after. Commits
`5c7768aa1` and `62b5381e5`. No live run was made (quit GameLib with the use-another-wine question open and watch it
exit without the ~3.5 s wait); the code is proved by the tests, and that check is the operator's to repeat if wanted.
