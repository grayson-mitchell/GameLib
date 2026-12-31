---
phase: quick-261230-tzd
plan: 01
status: complete
completed: 2026-12-30
commits: [b697d26666]
---

# Quick 261230-tzd: bridged games can open steam:// links

**Cause, measured in throwaway bottles on CrossOver and Wine-Staging 11.20:** `start steam://openurl/...` fails while the
bottle has no `steam` protocol key. With the key naming `winebrowser.exe`, Mac Steam logs the same `ExecuteSteamURL`
line as for the same link opened with `/usr/bin/open`.

**Change:** `head/steam_links.rs`, called from `fire` on every bridge launch, so new and existing bottles are covered. It
reads `system.reg` and does nothing when any `steam` open command is there. Otherwise it runs two `reg add`s, each bounded
at 15 s. A failure logs one warning and the launch goes on.

**Decision:** the handler passes every `steam://` action, as the Windows one does. A protocol key cannot limit them.
A game that opens `steam://run/...` itself now reaches Mac Steam too, where it did nothing before.

**Checks:** `cargo test -p gamelib-steambridge` 1899 passed, 0 failed; clippy with `-D warnings` and `cargo fmt --check` clean.

**Live check, passed 2026-12-30:** All Will Fall (2706020) registered the handler at launch (22:34:33), and its Workshop
button opened `steam://openurl/https://steamcommunity.com/app/2706020/workshop/` in Mac Steam (22:35:59).
