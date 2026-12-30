---
quick_id: 261231-dze
description: 'A7 on Windows: a game run through PowerShell Start-Process -Wait stays open until a handed-off child ends'
date: 2026-12-31
todo: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-windows.md
---

# Quick 261231-dze

The existing grandchild test (`launch_tails_output_and_waits_for_the_grandchild`) hands the runner an empty PATH, so on
Windows it takes the direct spawn and never the `Start-Process -Wait` form that A7 is about.

## Task 1: test the real PowerShell form

- files: `src-tauri/crates/gamelib-launch/tests/stub_game.rs`
- action: a Windows-only test: real powershell.exe on the host PATH, game class, the stub's first program exits while its
  child lives. While only the child is left, PowerShell and the run are both still open; the run ends after the child.
- verify: `cargo test -p gamelib-launch --test stub_game` (output filtered); `cargo fmt --check -p gamelib-launch`; the
  test repeated 10 times. Prettier does not apply: only Rust and ignored `.planning` files are written.
- done: green, and seen red against a form without `-Wait`.

## Task 2: record it in the todo

- A stub is not a real title: say what is proven and what a live check still adds.
