# Phase 99: update rehearsal (99-25)

The update path of 99-06, run once with a real package from the real feed before a build that carries it is published.

Commit: 7b41e0fe09f6144311ba11ac9946463c7e7a670d
Result: open

## The feed, checked 2026-12-23

| What                                                                    | Value                                                              |
| ----------------------------------------------------------------------- | ------------------------------------------------------------------ |
| Version the feed offers                                                 | 0.8.0 (published 2026-10-01)                                       |
| SHA-256 of `latest.json`                                                | `8bf7909b4964fc753342e35884f93929697f07b819e9f232c0d7b02a204bf6bd` |
| macOS package `GameLib_0.8.0_aarch64.app.tar.gz`                        | 98,069,245 bytes                                                   |
| SHA-256 of that package, downloaded again today without an account      | `e3f0fc478e1c9345c936a59c1169059fe2f81d0c81bc6f437adafd10cdda2ef7` |
| `plugins.updater` (address and public key) at `v0.8.0` and at this commit | the same                                                           |

## The builds

Both are debug `.app` bundles built from the commit above with a clean tree, signed ad hoc, with
`{"bundle":{"createUpdaterArtifacts":false}}` on the command line. The second also has `"version":"0.7.9"` on the command
line. No tracked file holds that number.

## The check with the unchanged build (version 0.11.0)

Started with its own home folder under `~/GameLib-rehearsal/home` (`HOME`, `CFFIXED_USER_HOME` and the XDG variables, in
an otherwise empty environment). The one `updater:` line of that log:

```
(21:54:57) [INFO]:    [Shell]:           updater: up to date
```

- One request: the log holds one `updater:` line, and a process releases its held check once.
- No box: the on-screen window list showed one window of the process (the 1280x800 main window) and no system password
  window.
- The real data, log, WebKit, cache, preference and cookie folders were unchanged by the run (no differing line in the
  listing of modification times, sizes and paths).
- The process was ended by its process id and left no process behind.

## The copy that must be offered an update

| Copy                                 | `CFBundleShortVersionString` | `codesign --verify --deep` | `spctl -a -t exec`                  |
| ------------------------------------ | ---------------------------- | -------------------------- | ----------------------------------- |
| `~/GameLib-rehearsal/app/GameLib.app`   | 0.7.9                        | accepted (also `--strict`) | rejected (ad hoc, not notarized) |
| `~/GameLib-rehearsal/spare/GameLib.app` | 0.7.9                        | accepted (also `--strict`) | rejected (ad hoc, not notarized) |

The version built into the program is 0.7.9 too, which is what the update check compares. Neither copy has been started.
The folder of the copy is writable.

## The operator's folders before the update steps

Newest modification time per folder, noted 2026-12-23 22:19 NZDT before the 0.7.9 copy was first started. The full
listings are in `~/GameLib-rehearsal/notes/`, which is deleted with the test folder.

| Folder (under `Library`)                  | Files | Newest              |
| ----------------------------------------- | ----- | ------------------- |
| `Application Support/gamelib`             | 43618 | 2026-12-23 19:35:05 |
| `Application Support/com.gamelib.shell`   | 321   | 2026-12-23 19:17:21 |
| `Logs/GameLib`                            | 200   | 2026-12-23 19:45:53 |
| `WebKit/com.gamelib.shell`                | 108   | 2026-12-23 18:08:18 |
| `WebKit/gamelib-shell`                    | 237   | 2026-12-23 19:45:32 |
| `Caches/com.gamelib.shell`                | 1926  | 2026-12-23 18:08:22 |
| `Caches/gamelib-shell`                    | 1960  | 2026-12-23 19:41:16 |
| `Preferences/com.gamelib.shell.plist`     | 1     | 2026-12-18 21:12:38 |
| `Preferences/gamelib-shell.plist`         | 1     | 2026-11-25 18:40:58 |
| `HTTPStorages/com.gamelib.shell` cookies  | 1     | 2026-12-23 18:08:25 |
| `HTTPStorages/gamelib-shell` cookies      | 1     | 2026-12-23 19:45:53 |

## The update steps

Not run yet (99-25 Task 2, with the operator at the buttons).
