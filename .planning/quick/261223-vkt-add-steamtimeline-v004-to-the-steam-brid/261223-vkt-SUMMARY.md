---
phase: quick-261223-vkt
plan: 01
subsystem: steam-bridge shim (x64)
tags: [steam-bridge, shim, steamtimeline, gen-vtables, all-will-fall]
status: complete
requirements: [TODO-2026-12-22-bridge-shim-lacks-steamtimeline-v004]
commits: 6
plan_head_before: 28515487bb8f36ee570af341e6651529de5c5aa7
plan_head_after: 167e42ab92190398a7e6b3ac4f5838552f95f3fe
actuals:
  tokens: 60000
  tasks: 3
  commits: 6
key-files:
  created:
    - meta/sdk/isteamtimeline004.manifest.json
  modified:
    - meta/extractProtonInventory.ts
    - meta/gen_vtables.ts
    - meta/sdk/acceptance-interface-versions.json
    - meta/sdk/ordinals.json
    - native/steam-bridge/generated/steam_api_shim.c
    - native/steam-bridge/generated/steam_api64.def
    - src-tauri/crates/gamelib-steambridge/src/shim_tables.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_coverage.rs
    - meta/__tests__/gen_vtables.test.ts
    - meta/__tests__/extractProtonInventory.test.ts
    - meta/__tests__/callbackRegistryHost.test.ts
    - meta/__tests__/fixtures/callback_registry_harness.c
    - meta/__tests__/fixtures/steambridgeCliRecordings.json
    - 105 golden fixtures under src-tauri/crates/gamelib-steambridge/tests/fixtures/golden
---

# Quick 261223-vkt: SteamTimeline v004 in the x64 Steam bridge shim

The x64 shim now serves `STEAMTIMELINE_INTERFACE_V004` (stub mode, ordinal 79) and exports
`SteamAPI_SteamTimeline_v004` plus the 17 new `SteamAPI_ISteamTimeline_<Method>` flat names, so All Will Fall's
`SteamClient.Init` no longer hits `EntryPointNotFoundException`. The built `steam_api64.dll` exports 22 timeline
names (accessor, 17 new flat names, the 4 V001 flat names kept, plus the V001 accessor counted among them as the
verify pattern expects).

## The stub decision

Stub mode, x64 only, like V001. Timeline is optional metadata for Steam Game Recording; no game logic depends on
it. Void methods do nothing and the three event-creating methods return 0 (the invalid `TimelineEventHandle_t`).
Wiring it would send recording metadata through the helper for nothing visible.

## Why 0 was unsafe for two methods

`DoesEventRecordingExist` and `DoesGamePhaseRecordingExist` return a `SteamAPICall_t`. Facepunch awaits the handle
through `ISteamUtils::IsAPICallCompleted`, and the shim answers "not complete" for handle 0 forever (the Core Keeper
hang). Task 3 returns a shim-minted handle completed at once with an all-zero body (ids 6002 / 6001, sizes 16 / 88),
which truthfully reads as "no recording". Neither struct has an `m_eResult`, so `StubFailedCallResult.eResultOffset`
is now `number | null`; `null` emits `GL_STUB_CR_NO_ERESULT` (0xFFFFFFFFu) and the shim skips the write. The
`m_eResult` bounds check was rewritten (`cub >= 4 && off <= cub - 4`) so it cannot overflow. The UGC rows are
unchanged.

## Extractor const fix

`mapProtonCType('const uint64_t')` returned the text unchanged, so `computeRetN` counted 4 bytes for slot 17
(`OpenOverlayToTimelineEvent`) instead of 8. A top-level `const` on a non-pointer type is now dropped; pointer types
keep theirs. First interface to hit it.

## Commits

| Hash | Message |
| ---- | ------- |
| a084e0dcd5 | test: pin v004 layout, accessor and shared flat name (RED) |
| 69d6165b36 | feat: serve STEAMTIMELINE_INTERFACE_V004 from the x64 shim |
| 8d42c6d95a | test: move every export-set pin (1157 x64 exports, 0c30c51972b4) |
| 3f3d63656b | test: v004 recording-exists calls must complete with a zero result (RED) |
| dbc8fb1b35 | fix: complete the two recording-exists calls with a zero result |
| 167e42ab92 | fix: keep mapProtonCType lookup keys narrowed under tsc |

## Verification results

- `pnpm gen-vtables`: `79 interfaces, 2765 vtable slots, 89 flat exports, 1157 steam_api64 exports` (as expected); re-run after the last commit leaves no diff. The only removed line in `steam_api_shim.c` was the header comment listing interfaces. `steam_api.def` and `bridge_dispatch.h` unchanged.
- Oracle script (scratch, reads .def and manifests only): reproduced every Old value from the merge base, gave every New value from the worktree; counts `69 1139 25 64 53` -> `69 1157 25 65 54`.
- Lane A (jest Meta, 13 suites): 13 passed, 805 tests passed. `x86CallbackWineHarness` printed its deliberate `FAIL crash code=0xc0000005` mutant line.
- Lane B (cargo, gamelib-steambridge + -cli + gamelib-steamlaunch): 112 test binaries, 2159 passed, 0 failed.
- Lane C: `tsc -p tsconfig.meta.json --noEmit` exit 0 (after the third fix commit); eslint 0 errors, 2 warnings (the known ones in extractProtonInventory.ts).
- prettier --check over the written ts/json paths: clean. `cargo fmt --check -p gamelib-steambridge`: clean.
- `grep -rl 53858936e3f3` under the crate tests: 0 files; `0c30c51972b4`: 105 files, 143 places. `gamelib-store` untouched.
- Diff vs the base lists only files named in the plan frontmatter; nothing under `src/backend` or `.github`.

## Deviations from Plan

**1. [Rule 1 - Bug] tsc narrowing error in mapProtonCType** - my first edit made `trimmed` a `let`, which lost the
index-access narrowing on `POINTER_TYPE_TOKENS[trimmed]` (2 TS2322 errors found by lane C). Changed to a `const`
derived from the raw string. Commit 167e42ab92. Tests were green before and after.

No path moved: every test file named in the plan was found under `meta/__tests__` where the plan said.

## Human needed (the todo stays open until this passes)

Orchestrator, after merging to main:
1. In the checkout that will run the app, run `pnpm build-steam-bridge` (the DLL is gitignored, the worktree's build does not travel), then `graphify update .`.
2. In `.planning/todos/pending/2026-12-22-bridge-shim-lacks-steamtimeline-v004.md` change `ready: code` to `ready: live-gate` and add a line saying the code landed. Do not move it to `completed/`.

Operator, live check of All Will Fall (2706020): restart `pnpm tauri:dev`, launch the game from GameLib so the older
shim in its folder is replaced, let it reach the menu, play for a minute, quit from the game's own menu, then reply
"done". Passes when: `gamelib.log` shows the bridge HELLO for 2706020; `Player.log` has no
`EntryPointNotFoundException` and no exception from `SteamClient.Init`; and the game runs past where it stopped on
2026-12-22. A new missing entry point or a different stop is a separate finding. Not verified here: nothing was
launched.

## Deferred (measured missing for this game's Facepunch.Steamworks.Win64.dll, none a client interface accessor)

`SteamGameServer*` accessors, `SteamNetworkingConfigValue_t_*`, `SteamIPAddress_t_IsSet`, `servernetadr_t_*`,
`gameserveritem_t_*`, `SteamDatagramHostedAddress_*`, FakeUDPPort, and the `Matchmaking*Response` helpers. Also
deferred: serving V004 on x86, where the null object still answers 0 for the two call results.

## Known Stubs

The whole v004 interface is an intentional stub (decision above); the two call-result methods return completed
"no recording" answers. Nothing else.

## Self-Check: PASSED

All six commits are ancestors of HEAD; `meta/sdk/isteamtimeline004.manifest.json` exists; the built
`public/bin/arm64/darwin/steam_api64.dll` exports `SteamAPI_SteamTimeline_v004`.
