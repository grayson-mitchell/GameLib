# Deferred items (phase 92)

## Found during 92-27 (out of scope, not fixed)

`cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings` is red at the 92-27 head on rustc 1.99.1, in files 92-27 does not touch:

- `src-tauri/crates/gamelib-gog/src/game/import.rs:47` `enum Failure`: `clippy::enum_variant_names` (every variant starts with `No`; added in 92.1-05).
- `src-tauri/crates/gamelib-gog/tests/http_requests.rs:164` `Site.prefix`: `dead_code` (field never read).

Any later plan that runs the full `--all-targets` clippy gate on gamelib-gog meets these first. A one-line rename or a read of the field clears each.

## Found during 92-32 (out of scope, not fixed)

CI run 49218031543 (phase-92-gog-rust at d3cd1fecfb), jobs `cargo-test (ubuntu-latest)` and `cargo-test (macos-latest)`, crate gamelib-shell (the `gamelib` bin): `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` panics at `src-tauri/src/steamlaunch_dispatch.rs:2320:9` with `assertion left == right failed`, left `{"delegated": false, "gamelibDelete": false}`, right `{"delegated": false, "gamelibDelete": true}`: the delete route answered `gamelibDelete: false` where the test expects `true`. Its neighbour `steamlaunch_dispatch_delete_route_answers_as_the_ts_handler_did` passes. Not part of the gamelib-gog crate and not caused by 92-32 (this plan changes only gamelib-gog test files). On the ubuntu leg this abort stopped the shell crate's tests before gamelib-gog ran. Needs its own diagnosis (the root, the setting and the record the test seeds, against what the route reads on a CI host).
