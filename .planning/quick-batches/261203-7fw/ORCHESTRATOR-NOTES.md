# Orchestrator notes — batch 261203-7fw

- **Selection:** five pending `ready: code` todos with little or no shared code, led by the only major one. The run was on a Windows host.
- **Isolation:** `workflow.use_worktrees=false`, so the executors ran inline on `main`, one at a time, and there was no merge step.
- **Execution order:** 7fx, 7fy, 7g0, 7g1. 7fz is planned and held for a user decision: whether a shortcut holding a `heroic://` URL is refused (planned) or overwritten.
- **Added to a plan by the coordinator (7fy):** `golden_client_setup` was already red on Windows because of the test's own path spelling. It was fixed first, in a test-only commit.
- **Follow-up todos filed by items:**
  - 7fx filed `2026-12-03-steam-credential-poll-or-settle-of-a-superseded-attempt-writes-the-newer-attempts-state`.
  - 7fy filed `2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist`.
- **Noticed and not filed:**
  - 7fx, from reading only: two `start_qr` calls in flight are last-to-land-wins, so an older start can replace the newer slot.
  - 7fy: the WR-02 row in `90-REVIEW-DISPOSITION.md` still says `open`.
  - 7g1: on unix, `handle_exit` removes the socket file even for a `PrimaryWithoutListener` that never bound it.
  - 7g1: on Windows, a third simultaneous cold start retries the busy pipe for 1 s and can still lose its link.
- **Already red on this host, unchanged by 7g0:** 7 tests in 4 gamelib-steampoll targets (`adoption`, `dispatch`, `cli`, `frozen_parity`).
- **Owed to CI or live checks, not observed here:**
  - 7g1: the 8 unix tests in `single_instance/unix_socket.rs` have not run anywhere. Locally they were only type-checked and linted for Linux and macOS.
  - 7g0: the unix arm of the undeletable-manifest tests.
  - 7fy: a live guided install, on `90-UAT.md` item 2 (Phase 90.2).
  - 7g1: the 88.3 two-link reproduction, live on a Mac or Linux machine.
