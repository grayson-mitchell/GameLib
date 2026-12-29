---
phase: quick-261230-tdo
plan: 01
status: complete
---

# The open todos that were ready to code: summary

Run in the cloud on 2026-12-30. Twelve of the thirteen `ready: code` todos are closed; the live checks are in
`.planning/todos/pending/2026-12-30-live-checks-of-batch-261230-tdo.md`.

| Commit       | What changed                                                                               |
| ------------ | ------------------------------------------------------------------------------------------ |
| `85a13535ce` | The display stays awake until the last running game ends, also after a page reload         |
| `43fb3cf954` | A move into another game's folder is refused before anything is copied                     |
| `0f850e7412` | The After exit script of a Steam game runs at the next start when GameLib quit first       |
| `5622cc8663` | A Steam game's play time is read again after the game closes                               |
| `fbd4a1fe7e` | Settings of a Steam game go only once Steam has removed the game                           |
| `a9f06f53c0` | Steam Update, Verify and Move find their game while another one runs                       |
| `f4ba6c89cd` | The log says why a Steam shortcut was not added or removed                                 |
| `eeb70700d5` | Interrupted Steam installs outside the download queue are announced at start               |
| `7bf926468d` | Bridged games' read-only Workshop queries go to Mac Steam                                  |
| `7dad769349` | The sign-in trace is removed                                                               |

## Closed later in the batch

- `2026-12-28-builds-need-codeberg-for-steam-vent.md`: the pinned commit is vendored in `src-tauri/vendor/steam-vent`.
- `2026-12-25-game-page-replaced-by-cannot-get-game-info-while-a-game-runs.md`: the page fix was in already and the log is gone.

## Taken back

- `2026-12-29-start-process-wait-adds-a-second-to-every-windows-helper-run.md`: built, then reverted. On Windows a helper that ends at once
  lost its exit code. The todo is open again with the finding.

## Tests

The workspace tests ran on Linux with a stand-in for `steam-vent` (crates.io 0.5.0 with three stubbed logon items), which is not
committed. Its three failing `gamelib-steamcm` logon tests pass with the vendored crate (339 pass), and `golden_fallback` fails in the container; that crate was not
changed. Eleven failures were tests that need a non-root user, and they pass as one. macOS and Windows are covered by CI only.
Nothing was run in the app.
