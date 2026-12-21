# Phase 98.4 deferred items

## Failing tests before the phase (98.4-01 baseline)

Measured in the 98.4-01 worktree with the tree at this plan's own commit (the two recorders and their goldens are the only
change since the phase's planning HEAD `2f5c32bb8d`; no product code moved), after the fresh-worktree build prep
(`pnpm install`, `pnpm build:sidecar-sea`, `pnpm exec vite build`, `pnpm download-helper-binaries`, and the Windows helper
binaries copied into the git-ignored `build/bin/` from the main checkout, because the download script left only the Linux
set there and `gamelib-shell`'s build script needs `build/bin/x64/win32/EpicGamesLauncher.exe`).

| Run | Result |
| --- | --- |
| `cargo test --bin gamelib-shell` (`CARGO_TARGET_DIR=../GameLib-gate-target`) | 2124 passed, 0 failed, 2 ignored |
| `cargo test -p gamelib-app` | every test binary ok, none failed |
| `npx jest src/backend src/common src/preload src/frontend` | 858 suites passed, 1 skipped; 17459 tests passed, 0 failed, 2 skipped |
| `cargo clippy -p gamelib-app --tests -- -D warnings` | clean |
| `cargo fmt --all --check` | differs only in `src/ipc_contract.rs` and `src/main.rs` (the two files named in the plan) |

Failing before the phase: **none**.

Environment reds that a fresh worktree shows until the build prep above is done (not product failures, listed so a later
plan does not mistake them for regressions): `appRootResolution.test.ts` and `bootstrap.test.ts` (missing helper binaries),
`gamelib-shell` exit 101 (missing `build/bin/x64/win32/*`, missing `build/sidecar` or `dist`). Known flaky, passed this run:
`store_frame_queue_high_water_is_logged_once_per_crossing_and_never_drops_a_frame`. Known pre-existing lint: clippy
`too_many_arguments` at `engine_dispatch.rs build_ctx` (belongs to `gamelib-shell`'s own clippy run, not run here).

## Found during 98.4-02 (out of scope, not fixed)

- `pnpm find-deadcode` reports two knip findings in 98.4-01's recorders: `DialogAnswer` exported from
  `src/backend/testUtils/linksOracle/harness.ts` and from `src/backend/testUtils/quitOracle/harness.ts` (unused exports; the
  fix is to drop the `export` keyword or tag it `@public`). 98.4-02's own recorders add none. Both recorders are deleted with
  their TypeScript (98.4-08), so the cheapest fix is the keyword.
- Fresh-worktree reds seen again in `npx jest src/backend/sidecar src/backend/__tests__`: `bootstrap.test.ts` (asset-root
  healthy arm) and `appRootResolution.test.ts` (the git-ignored `build/bin/` runner binaries are absent in a fresh worktree).
  Same two as the 98.4-01 baseline above; every other suite there passed (231).
