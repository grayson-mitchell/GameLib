# Orchestrator notes — batch 261128-r4z (run 2)
Same deviations as 261128-dt6 (see its ORCHESTRATOR-NOTES.md): task file copied into .planning/, shared briefs, isolation=none so executors run sequentially on main and the merge step is skipped. Planners and checkers ran in parallel (capacity 20, non-mutating).

Decisions needing the user's review:
- r52: nile 1.2.0 has no exe option, so Amazon games get NO exe override (todo's option 3); the Alternative executable setting is hidden for Amazon. Left out, for follow-up todos: an Amazon deep-link confirm dialog still names the exe; Steam's Alternative executable setting does nothing at launch.
- r57: an existing 0755 launches folder is tightened to 0700 (own commit). Its #[cfg(unix)] tests only run in CI (macOS/ubuntu legs).
- r50: fixes signed-in GOG only; signed-out GOG, Legendary and Nile installs stay invisible to the removal guard (recorded in the Resolution).
- r54: the TS vectors test skips on Windows; only ubuntu CI checks vectors.json against the real TS.
- r56: stale todo (c2ffb3085 deleted wineWindowRaise.ts); verify + close only.
- r57: a symlinked launches folder is now refused for the capture file, so such a launch fails (deliberate; matches write_atomic).
- r53: checker WARNINGs (scope) — revised to the wording-only fix; game naming deferred to a new todo.
- r51: verifier WARNING — 7ccf85861 commits only the RED test (46 failing name pairs); 31b8f9a03 right after is green. Bisect hazard; later executors told to commit RED with its fix.
- r53: verifier note — the old `box.quit.message` key in translation.json is now unused.

## Paused at the user's request (2026-11-28)
- complete + verified: r50 (f95e00a44), r51 (940a6bccb), r52 (f51e7043a), r53 (257d51acb).
- r54, r55, r56, r57: planned + checked (all passed), NOT executed.
- Resume: `/gsd-quick-batch --resume 261128-r4z` (isolation none, so it runs sequentially; executor brief in this folder).
