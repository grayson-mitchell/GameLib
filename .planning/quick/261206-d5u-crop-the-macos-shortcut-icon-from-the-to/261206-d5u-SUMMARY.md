---
phase: quick-261206-d5u
plan: 01
subsystem: shortcuts
tags: [rust, macos, icns, golden, sips, icon-geometry]
status: complete
plan_head_before: f8fc904b14eda6a879a72771d022dee69f9cc742
plan_head_after: 7687029939f21806e19bf9bf2443a319dd0bc9e7
requirements: ["quick:261206-d5u"]
key-files:
  created:
    - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/icon_geometry/ (4 cases + MANIFEST.json)
  modified:
    - src-tauri/crates/gamelib-shortcuts/src/icns.rs
    - src-tauri/crates/gamelib-shortcuts/tests/icns.rs
    - src/backend/__tests__/shortcutsFixtureRedaction.test.ts
    - src/backend/__tests__/humbleShortcutsShimSchedule.test.ts
    - src/backend/__tests__/shortcutsPortComplete.test.ts
    - src/backend/sidecar/nativeImageShim.ts
  deleted:
    - src/backend/testUtils/shortcutsIconGeometry/ (oracle, 2 files)
decisions:
  - "Wide icon framing (Task 2, user answer 2026-12-06): transparent. An icon shorter than 512 after the resize is centred on a 512x512 canvas with fully transparent rows."
  - "Pad is a parity copy first (opaque black, as sips -c), then transparent in its own commit."
actuals:
  tokens: 100000
  tasks: 3
  commits: 4
---

# Quick 261206-d5u: Crop the macOS shortcut icon from the top

The macOS shortcut icon now crops tall art from the top, a wide icon is centred on a transparent 512x512 canvas, and the four `icon_geometry` goldens were recorded from the shipped sips chain first, so each behaviour change shows up as a visible golden diff.

## Commits

| Commit | Hash | What |
| --- | --- | --- |
| 1 | `61f824b8b` | Record the sips goldens exactly as written; Rust replay un-ignored; black pad copied for parity; oracle retired (schedule row, port-complete `deleted` entries, FILE_FLOOR 620 to 625, 94-07 ticked, 94-07/94-14 no longer partial) |
| 1 follow-up | `768702993` | The goldens todo's `resolved:` date and Resolution section (edited after the `git mv`, missed commit 1) |
| 2 | `e2029e486` | Crop from the top; Rust golden write path (`GAMELIB_WRITE_SHORTCUTS_GOLDEN=1`); writer round-trip test; crop todo resolved; D-25 note in 94-CONTEXT |
| 3 | `f2f240afc` | Task 2 answer applied: pad rows transparent instead of opaque black |

## Measured results

- sips recording matched the planning probe at every sample (tall: red/green/blue; wide: 512x512 with opaque black pad rows; square and small as listed). The oracle passed 18/18 and the compare run 26/26.
- Replay RED was exactly `wide-900x400-three-vertical-bands: size 512x228, golden (512, 512)`; the pad made it GREEN.
- Commit 2 golden diff (same sample points, colours only): tall `(256,450)` and `(256,496)` blue to green; the six y = 256 samples green to the single blend `[34,197,30,255]`; small all ten samples green to red `[220,30,30,255]`; wide and square only the provenance `chain` line; MANIFEST untouched. This matched the plan's prediction.
- Commit 3 golden diff: only the wide file's four pad samples, alpha 255 to 0.
- `cargo test -p gamelib-shortcuts --test icns`: 15 passed, 0 ignored. `cargo fmt -p gamelib-shortcuts -- --check` clean. Jest (redaction, schedule, port-complete, nativeImageShim): 109 passed. `pnpm planning-gates`: 12/12.

## Deviations from Plan

**1. [Rule 3 - process] The oracle deletion landed in another session's commit.** The two `git rm` deletions of `src/backend/testUtils/shortcutsIconGeometry/` were staged in the shared index, and a concurrent session's commit `d2cad2569` ("fix(90.2-31): run the steaminstall native reads on a plain thread too") swept them in before commit 1. Commit 1 therefore holds 16 of the planned 18 paths; the plan's "exactly these 18 paths" verify gate would not pass as written. The end state is identical (oracle gone, verified at HEAD). History was not rewritten (shared `main`, other session's commit on top).

**2. [Rule 1 - slip] The goldens todo's resolution edit missed commit 1.** `resolved: 2026-12-06` and the Resolution section were edited after `git mv` but not re-staged. Committed separately as `768702993`.

**3. [Rule 2 - plan refinement] `expected_size` drops the crop-offset element.** With the top crop the offset is always 0, so the synthetic helper returns `(width, height, pad_top)` rather than a constant-zero `top`. `check_bands` and the JPEG test were adjusted to match.

Other test-file changes the plan specified: tall test renamed `..._cropped_from_the_top` and asserts exactly 4 checked samples; small and JPEG tests adapted; wide test renamed `a_wide_icon_keeps_its_aspect_and_is_padded_to_the_square_with_transparency` and asserts all 10 samples checked; the absent-directory branch of `icon_geometry_goldens_are_replayed_once_recorded` now fails.

## Known Stubs

None.

## Threat Flags

None. The pad canvas is a fixed 512x512 RGBA allocation (T-261206-d5u-04, accepted); the write mode runs only when `GAMELIB_WRITE_SHORTCUTS_GOLDEN` is exactly `1`, which CI never sets.

## Follow-ups and human check

- **Non-blocking human check (on a Mac):** create a shortcut for one game with tall cover art and one with wide art (for example a Steam header). Look at `~/Applications/<Game>.app` in Finder and in the Dock: the tall icon should show the top of the art, and the wide icon should be centred with clear (transparent) margins above and below, not black bars.
  - **Result (2026-12-06):** pass. The operator rebuilt the Avernum 4 (Steam 206020, tall art) shortcut with the Install-tab Applications shortcut switch and reported "pass". The wide case has no natural source in the library (every store's `art_square` is portrait or square); it is covered by the `wide-900x400` golden, and checking it live needs a sideloaded app with a wide image.
- The tall golden's y = 256 line now pins a Lanczos3 blend (`[34,197,30,255]`) at the red/green edge, because the oracle's centre line falls on the band edge once the crop starts at the top. It is deterministic for the pinned `image` 0.25; a one-unit drift there on one CI OS leg would point at libm `sinf`, not at geometry.
- 94-CONTEXT.md was clean, so the D-25 note was added (one line, nothing else changed; the cz5-pinned sentence still appears once).
- `graphify update .` ran (graphify-out is gitignored).
- `.planning/STATE.md` and `.planning/todos/...` for other tasks were not touched by this plan; STATE.md and this SUMMARY are left for the orchestrator's docs commit.

## Self-Check: PASSED

- Commits `61f824b8b`, `768702993`, `e2029e486`, `f2f240afc` exist on `main` (checked with git log).
- Golden directory holds 5 files; oracle directory absent; both todos in `.planning/todos/completed/` with `resolved: 2026-12-06`; no `status: partial` in 94-07/94-14 SUMMARY.
