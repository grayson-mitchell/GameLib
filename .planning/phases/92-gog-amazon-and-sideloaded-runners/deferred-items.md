# Deferred items (phase 92)

## Found during 92-27 (out of scope, not fixed)

`cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings` is red at the 92-27 head on rustc 1.99.1, in files 92-27 does not touch:

- `src-tauri/crates/gamelib-gog/src/game/import.rs:47` `enum Failure`: `clippy::enum_variant_names` (every variant starts with `No`; added in 92.1-05).
- `src-tauri/crates/gamelib-gog/tests/http_requests.rs:164` `Site.prefix`: `dead_code` (field never read).

Any later plan that runs the full `--all-targets` clippy gate on gamelib-gog meets these first. A one-line rename or a read of the field clears each.
