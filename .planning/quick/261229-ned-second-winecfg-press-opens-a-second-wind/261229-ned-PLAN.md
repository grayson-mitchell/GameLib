---
phase: quick-261229-ned
plan: 01
type: execute
---

# A second Winecfg press opens no second window

Source: `.planning/todos/completed/2026-12-18-winecfg-opens-a-second-window-on-a-second-press.md`. Planned and executed inline, without subagents.

1. `gamelib-wine` `call_tool`: one winecfg per game (`runner:appName`), held until the program ends; another call starts nothing and logs one line.
2. Tools button: ignore a press while its own call runs, so an early answer cannot clear the running state.
3. A test for each, seen failing first.
