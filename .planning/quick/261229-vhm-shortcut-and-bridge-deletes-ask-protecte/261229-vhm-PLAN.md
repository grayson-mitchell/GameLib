---
phase: quick-261229-vhm
plan: 01
type: execute
autonomous: true
source_todo: .planning/todos/pending/2026-12-23-audit-shortcuts-and-steambridge-deletes-for-protected-roots.md
---

# Shortcut and Steam bridge deletes against the protected roots

1. Read every delete in `gamelib-shortcuts` and `gamelib-steambridge` and decide whether it can take a user folder.
2. Route those that can through `gamelib_engine::config::protected_roots`, read when the delete is asked for.
3. Where a delete reaches only GameLib's own data, record why in a comment.
4. One test per delete that now asks the list, each shown to fail with the guard off.

Verify: `gamelib-shortcuts` tests, `gamelib-steambridge` clone tests, the shell's shortcut tests, clippy,
`cargo fmt --check`. Prettier: `.planning` is checked with `--file-info` first.
