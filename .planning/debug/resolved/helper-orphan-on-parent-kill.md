---
status: resolved
trigger: "helperIntegration can orphan `steam-bridge-helper-signin`"
created: 2026-12-06
updated: 2026-12-06
related_todo: .planning/todos/pending/2026-11-25-helper-integration-test-can-orphan-the-signin-helper.md
---

# Debug: steam bridge helper orphaned when its parent is killed

## Trigger (verbatim, data only)

DATA_START
helperIntegration can orphan `steam-bridge-helper-signin`
DATA_END

## Symptoms

- **Expected:** every `steam-bridge-helper*` process exits when the process that spawned it dies, however that process dies.
- **Actual:** if the Jest node process is killed by a bare SIGTERM (or SIGKILL) while `src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts` has a helper running, the helper is reparented to launchd (ppid 1) and runs indefinitely, listening on its loopback port.
- **Errors:** none; silent leak.
- **Timeline:** found 2026-12-06. Six back-to-back clean runs (65/65 pass) leave no orphan; only a killed run does. The todo that reported it (2026-11-25) found one such helper about 11 hours old with ppid 1.
- **Reproduction:** start `npx jest src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts -t "WHOAMI sign-in state"`, wait until `ps` shows `steam-bridge-helper-signin --appid ...`, then `kill -TERM <that helper's ppid>`. Reproduced on trial 1 before the fix.

## Evidence

- timestamp: 2026-12-06
  checked: native/steam-bridge/helper/bridge_helper.c signal setup
  found: only `signal(SIGPIPE, SIG_IGN)`; no SIGTERM handler, no parent-death watch, never reads stdin.
  implication: the helper had no way to notice its parent died.
- timestamp: 2026-12-06
  checked: all teardown paths
  found: test `finally { child.kill() }` (whoamiFor), registry `shutdownAll()` in test finally blocks, and the registry's process 'exit' listener (helperRegistry.ts:110) all run inside the node process. A node process with no handler dies on SIGTERM/SIGKILL without firing 'exit'.
  implication: an externally killed parent skips every teardown.
- timestamp: 2026-12-06
  checked: src/backend/process/runner.ts spawnLongLived
  found: not detached; stdio 'pipe' by default; child unref'd.
  implication: Ctrl-C (SIGINT to the whole foreground group) does kill helpers; only a signal to the node pid alone leaks them. Production is covered by the Rust shell's process-group reap.
- timestamp: 2026-12-06
  checked: the existing 58-35 source pin in helperIntegration.test.ts (`expect(src).not.toMatch(/pthread_create|\bfork\(/)`)
  found: the helper is deliberately single-threaded so Steam keeps its thread affinity. A first implementation with a dedicated kevent thread failed that pin.
  implication: the watch had to fold into the existing poll() loop instead of running on a thread.

## Resolution

root_cause: A parent killed by a bare SIGTERM or SIGKILL runs none of the teardown that lives inside it (child.kill, registry shutdownAll, the registry's process 'exit' listener), and the helper had no parent-death watch of its own and no stdin to EOF on (it never reads stdin, and tests spawn it with stdin 'ignore'). It was reparented to launchd and kept serving forever.
fix: bridge_helper.c arms a kqueue EVFILT_PROC / NOTE_EXIT watch on its parent pid early in main() (`gl_start_parent_watch`), before the socket, the dylib load and SteamAPI_Init. The kqueue fd is one more entry in `gl_serve_forever()`'s poll() set (`gl_parent_watch_service`), so the helper stays single-threaded. A helper born with ppid 1, or whose parent exits between getppid() and the registration (ESRCH, or ppid changed), exits at once. The exit runs `gl_ovl_publish_closed_at_exit` (the 60-REVIEW WR-01 closed-publish) and then `_exit(0)`, not `exit()`, because after init the helper has never left through exit() and a hang in the Steam dylib's own destructors would leave the same orphan. One-shot subcommands (--steam-installapp and the rest) are not armed: they return before the server path.
verification:
  target_test: { result: pass, detail: "helperIntegration.test.ts 'parent death ends the helper': SIGKILL of an intermediate sh ends a serving helper (asserts the helper's ppid is that sh first); a helper exec'd after its parent exited (ppid 1) exits before LISTEN/READY" }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: "with gl_start_parent_watch() commented out both new tests fail (helper still alive 5 s after the kill) and the tests' own finally blocks reap it; restored byte-identical (cmp) and both pass", fixed_on_reapply: true }
  adjacent_tests: { result: pass, suites_run: ["helperIntegration.test.ts full suite 67/67, including the 58-35 connection-cap test (17th connection, the poll array grew by one) and the 58-35 source pin", "fakeHomeIsolation.test.ts 7/7", "tsc --noEmit clean", "eslint on the test file: 0 errors (one existing warning at line 281)", "prettier --check clean", "pnpm build-steam-bridge builds the helper (public/bin is gitignored)"] }
  original_repro: pass — jest worker SIGTERMed while its helper-signin child was serving; the helper exited within 4 s and `pgrep steam-bridge-helper` was empty. Before the fix the same sequence left it at ppid 1.
  guardrail_verdict: accepted
files_changed:
  - native/steam-bridge/helper/bridge_helper.c
  - src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts
code_commit: f1af3126b
