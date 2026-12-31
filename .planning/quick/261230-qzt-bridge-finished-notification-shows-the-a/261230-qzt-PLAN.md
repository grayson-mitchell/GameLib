---
quick_id: 261230-qzt
title: The finished notification of a Steam bridge game shows its name
type: quick
todo: 2026-12-30-bridge-finished-notifications-show-the-app-id.md
---

## Objective

A finished bridge install, update or optional content download is headed by the game's name. With no name known it is
headed "A game" (`gamelib:notify.unknownGame`), never by the app id.

## Tasks

1. `prod.rs`: one `known_title` (library record, then metadata record, an empty title counts as none), used by
   `OwnerInstallLibrary` and `OwnerSessionLibrary`. The two readers in `steambridge_dispatch.rs` get it through
   `OwnerInstallLibrary`.
2. `finish.rs`, `install/ports.rs`, `steambridge_dispatch.rs`: `Notifier::notify` takes `Option<&str>`; the shell shows
   the catalogue's "A game" for `None`.
3. Tests: an owner whose metadata record has no title, a finish with no title, and the shell's text for both cases.

## Verify

- `cargo test -p gamelib-steambridge`, and the shell's `steamlib_dispatch` and `steambridge_dispatch` tests
- `cargo fmt --check`, `cargo clippy` on both crates
- `npx prettier --check` over the planning files written (when not ignored)
