---
phase: quick-270102-hoe
plan: 01
type: execute
wave: 1
depends_on: []
autonomous: true
requirements: [QUICK-270102-hoe]
files_modified:
  - src-tauri/crates/gamelib-gog/src/auth/credentials.rs
  - src-tauri/crates/gamelib-gog/tests/credentials_stub.rs
---

# Quick 270102-hoe: no GOG request goes out on a token in its last seconds

Todo: `2027-01-01-gog-presence-gets-a-401-every-65-minutes`.

## Design

`gogdl auth` renews only a token that has ended. When it answers one that ends within 5 s (or ended while it ran), the one
credential fetch waits until the end and runs `gogdl auth` once more. Chosen over a second presence report after a 401: it
covers every caller of `credentials::get`, and no refused request or error line is made at all.

- A cached token counts as stale in its last 5 s, so a caller then joins that fetch.
- One extra run at most, whatever it answers.
- The shutdown token ends the wait, and the first answer stands. The quit-time delete never waits.
- After a sign-in or sign-out during the wait the first answer stands and nothing more is run.

## Task 1

- **files:** the two in `files_modified`
- **action:** failing tests in `credentials_stub.rs`, then the wait in `credentials.rs`; correct the module doc's stated limit.
- **verify:** from `src-tauri`: `cargo test --locked -p gamelib-gog --features harness`, `cargo fmt --all -- --check`.
  `npx prettier --check` does not apply to Rust files.
- **done:** the new tests fail before the change and pass after it; the rest of the crate's tests pass.
