---
phase: 95
slug: steam-bridge-install
source: plan-phase gray-area questions (no discuss-phase run), 2026-12-08
---

# Phase 95: Steam bridge install — Context

The user chose to plan without `/gsd-discuss-phase`. The researcher found gray areas G1–G7
(`95-RESEARCH.md` § Gray Areas and Recommended Defaults). The user answered four questions during
plan-phase, and those answers are locked below. The rest are left to the planner's discretion, with
the research defaults as the starting point.

## Locked decisions

- **D-01 (G1, scope):** All four bridge flows (install, update, verify and uninstall) move to Rust in
  Phase 95. All 29 `deletedBy: 95` schedule rows stay scheduled to 95. None are rescheduled to 96.
- **D-02 (G2, bottles):** Per-game bridge bottle removal moves to Rust in 95, modelled on
  `gamelib-engine/src/bottles/remove_per_game.rs`: guard check before any spawn, then the wineserver
  stop, then a capped `cxbottle --delete --force`, then a guarded `remove_tree`. Bottle provisioning
  (create/reuse) stays in TypeScript, relocated unchanged and marked `deletedBy: 96`. Phase 96 reuses
  the Rust removal op for stop and the sweep.
- **D-03 (G3, DRM tail):** Use a two-step op. Rust runs through the redist and the `mode` verdict and
  answers `{ result, drmPrefetch }` without the terminal `done`. The TS `prefetchDrmDownloads` tail
  (`deletedBy: 97`) then runs, and `steambridge_install_finish` sends the one `done` and toast. A
  shutdown registrant keeps the finish owed until it is sent. Rust never calls TS.
- **D-04 (G6, live gate):** There is one operator live gate at the end of the phase, on this Mac.
  Run `pnpm bridge-census` first. Then reinstall one or two titles that the census still reports as
  verified, from the Phase 53 list (candidates: Avernum 6 206060, Planet Crafter 1284190, Hell Clock
  1782460, Mining Mechs 1603180). Each must re-verify under the strict bridge-verified criterion:
  HELLO plus a clean game Steam-init log. In-Game never counts.
- **D-05 (split, operator-approved 2026-12-08):** The first planner pass measured about 39 plans: 8,178
  TS lines across 22 bridge files, a 17,670-line `games.test.ts` oracle and 12 golden families. Phase 95
  was therefore split into four sub-phases. They run in strict sequence and all share this CONTEXT.md.
  - **95:** the `gamelib-steambridge` crate and `-cli`, gates, TS recorder harness, and goldens for
    place, originals, coverage, walk, verdict and launch_exe. This sub-phase ports the scan, placement
    and launch-exe resolution, re-points the census, and deletes the shim, placement and import TS.
  - **95.1:** the shared-redist runner (FIFO lock, ledger, `gamelib-wine` steps and the gamelib-proc
    installer spawn, with `tests/shutdown.rs`), plus D-02 bottle removal. It deletes the shared-redist TS.
  - **95.2:** the install op and `install_finish` (D-03). It relocates provisioning (`deletedBy: 96`)
    and deletes `gameInstallBridge.ts`.
  - **95.3:** update, verify and uninstall, the final deletion and the port-complete lists, and the
    D-04 live gate.

  The live gate sits only at the end of 95.3. Retired rows carry the sub-phase that deletes them as
  their `deletedBy` value, which is legal once the ROADMAP heading exists (91.1 precedent). Re-run the
  importer pass and the row census before planning each sub-phase. 90.4 is still moving on main, and
  this research expires 2026-12-22.
- **D-06 (rows whose callers outlive 95):** D-01 is amended. Six rows are moved to the phase of their
  last live caller instead of being retired in the 95 family:
  - `steaminstallInstall` and `parseInstallReply` go to 96 (`installFlight.ts`).
  - `nativeInstallsInFlight` and `steamlibSessionNative` go to their last caller's phase, 96 or 98 per
    the importer pass.
  - `invokeSteamPoll` goes to 101 (`runningPoll.ts`).
  - `parseBooleanReply` goes to whichever of 93 or the 95 family lands later.

  The other 23 rows are retired within 95 to 95.3. The 95 family never pulls in caller code from
  96, 98 or 101.
- **D-01 as amended:** Install, update, verify and uninstall still all move to Rust inside the 95
  family. The rows are retired as D-06 describes.

## Standing user constraints (memory)

- Fix quirks during the port. Do not copy a quirk and file a todo for it. Fold in the open todos that
  land on this code (research G5).
- There are no users yet, so do not add back-compat or migration code for retired keys or shapes.
- Bottled Steam is a narrow fallback. Do not reroute known-bad titles to it.

## Planner discretion (research defaults)

- G4: crate shape. The default is a new `gamelib-steambridge` crate plus `gamelib-steambridge-cli`.
- G5: which todos to fold in, as listed in the research.
- G7: meta tooling. Re-point `meta/bridgeCensus.ts` at the new CLI, and shrink or delete the TS tables
  as the research describes.
- Shared files still used by 96/97 callers become thin `rustInvoke` shims with `deletedBy` 96 or 97
  (the 90.1/90.2 pattern). Run the raw importer pass before each deletion plan.
