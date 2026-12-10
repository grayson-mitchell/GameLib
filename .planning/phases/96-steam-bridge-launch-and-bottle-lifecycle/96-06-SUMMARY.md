---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 06
subsystem: testing
tags: [rust, golden-replay, bridge-census, gamelib-log, native-helper, steam-bridge]

requires:
  - phase: 96-03
    provides: the helper_spawn golden family (35 recorded cases) and its MANIFEST floor
  - phase: 96-04
    provides: helper::spawn::ensure_spawned, helper::registry, helper::lines and the helper_ports recording fakes
provides:
  - tests/golden_helper_spawn.rs, the helper_spawn replay (35 of 35 cases, floor 35) with reasoned, tag-checked deltas
  - tests/helper_log_contract.rs, the census relay contract read from meta/bridgeCensus.ts, plus the helper log hygiene arm
  - gamelib-log maps gamelib_steambridge to [Steam] and admits its INFO lines under the default level
  - Registry::stop_all stops helpers in start order (insertion-ordered map)
affects: [96-07, 96-08, bridge-census, gamelib-log, helper readiness]

actuals:
  tokens: 26000
  tasks: 3
  commits: 3

plan_head_before: 4ef324413366d9c8634b66a228d9cd0125edd677
plan_head_after: cd9e789bbf3a50c69ded2ffa2fc0d76b8d9f3487
commits: 3

tech-stack:
  added: []
  patterns:
    - "Delta tags: deltas.json reasons carry a [tag] per difference the replay applied, and the replay checks both directions (a needed tag must be named, a named tag must have been needed)"
    - "Census contract by source: the test reads the census's own regex literals from meta/bridgeCensus.ts and fails naming any literal it cannot find"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/tests/golden_helper_spawn.rs
    - src-tauri/crates/gamelib-steambridge/tests/helper_log_contract.rs
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/helper_spawn/deltas.json
  modified:
    - src-tauri/crates/gamelib-steambridge/src/helper/registry.rs
    - src-tauri/crates/gamelib-steambridge/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/gamelib-log/src/bridge.rs

key-decisions:
  - "The Rust spawn line drops the helper path and the pinned dylib path (T-28-04): a named, planned delta, applied by one transform in the replay and listed per case with a [spawn-line] tag; not fixed by logging the paths (carry-forward from 96-04)"
  - "Registry keeps insertion order (Vec, not HashMap) so stop_all stops helpers in start order, as the recorded shutdownAll does; the HashMap drain order was a real divergence, fixed rather than listed"
  - "No bridge module is excluded from INFO: the census of 46 log::info! sites in 13 files found nothing per-tick or secret-bearing, and the helper writes nothing to stdout"

patterns-established:
  - "A replay that needs a delta proves it: with deltas off, the spawn-line case fails (without_the_delta_the_spawn_line_differs)"

requirements-completed: [STM-04]

coverage:
  - id: D1
    description: "Every helper_spawn case replays through ensure_spawned and the registry and equals the recording except the listed, reasoned deltas"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steambridge --test golden_helper_spawn (golden helper_spawn: compared 35 floor 35)"
        status: pass
  - id: D2
    description: "Each relayed helper line is attributed by the census's HELPER_PREFIX and LOGGER_HEADER, and a relayed HELLO still verifies for its own appid only"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steambridge --test helper_log_contract"
        status: pass
  - id: D3
    description: "gamelib_steambridge lines read [Steam] and their INFO lines reach gamelib.log under the default level"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-log (bridge_crate_lines_read_as_steam_and_their_info_is_admitted)"
        status: pass
---

# Phase 96 Plan 06: helper_spawn replay, census relay contract and bridge log parity Summary

**The Rust helper spawn replays all 35 recorded helper_spawn cases, a contract test proves `pnpm bridge-census` still attributes and verifies each relayed helper line, and the bridge crate's lines now read `[Steam]` with their INFO lines back in gamelib.log.**

## Accomplishments

- **helper_spawn replay (Task 1, tracer).** `golden_helper_spawn.rs` drives `ensure_spawned` and the `Registry` over the 96-04 `ScriptedSpawner`, delivering each case's timeline through the callbacks the spawner stored. Per step it compares the spawn argv, cwd and env keys, the state dir and its `0700` mode, the entry state (port, init outcome and error, `inMap`, the `portReady` and `initReady` settle states), every relay line with its level, the registry's answers (`hasLive`, `getConnection`, stop and shutdown handles) and `classifyInitFlatError`. An unknown op or a non-empty `rust`/`emits`/`bus`/`opens` member fails rather than being skipped. Report line: `golden helper_spawn: compared 35 floor 35`.
- **Census relay contract (Task 2).** `helper_log_contract.rs` reads `HELPER_PREFIX`, `LOGGER_HEADER` and the HELLO template from `meta/bridgeCensus.ts` (an absent literal fails by name), translates them in one documented function, and runs relayed lines through `gamelib_log::format::format_line` under `[Steam]`. It re-implements `attributeHelperLines` over the same regexes: a three-line chunk gives exactly three attributed payloads in order, interleaved with another appId's line and a plain line. HELLO verifies for 206060 and not 206061, and `appid=2060601` does not verify for 206060 (the lookahead the `regex` crate lacks is replaced by an explicit next-character check). Planted failures (dropped prefix, re-prefixed noun, lowercased HELLO) fail. The hygiene arm spawns two helpers with a planted pin path, exits one, stops one and runs `stop_all`, then proves no captured record holds any secret, `/fixed/bin/steam-bridge-helper` or the pin path, with a non-empty-capture guard.
- **Bridge log parity (Task 3).** `gamelib_steambridge` joins `STEAM_TARGETS` (now 4) and `DOMAIN_INFO_TARGETS` (now 3), so its lines carry `[Steam]` and its INFO lines are admitted at the default level, as the TS `logInfo(.., LogPrefix.Steam)` lines were. The INFO census covered all 46 `log::info!` sites (the plan's 42 plus 4 new helper lines) in 13 files: all are one-shot or per-op lines with no secret, so `DOMAIN_INFO_EXCLUDED_MODULES` stays empty and nothing is demoted. The result is recorded in its doc comment. The contract test also pins `target_prefix("gamelib_steambridge::helper::spawn") == Prefix::Steam`, so a regression in the map cannot leave the rest of that file green.

## Named deltas (helper_spawn/deltas.json, 34 of 35 cases)

Each entry carries a `[tag]` per difference; the replay checks the tags both ways (a needed one must be named, a named one must have been needed), and the case set found equals the case set listed.

- `[spawn-line]` (the carry-forward from 96-04): the Rust spawn line drops ` from <HELPER>` and, for a pinned spawn, the dylib path (T-28-04); the TS logged both. Applied by one transform to the recorded text. Not fixed by logging the paths.
- `[unregister]`: the recording counts a process-table unregister per stopped handle. The Rust helper is spawned through `gamelib-proc`, which owns registration, so the scripted spawner makes none. Index, id and the one kill are still compared.
- `[close]`: Node reports a pipe's `close` apart from the child's `exit` and the TS flushed partial lines on `close`. The Rust spawner drains both pipes before reporting exit and the exit handler flushes (unit-tested in `spawn.rs`), so there is no Rust close event; the replay completes each pipe's partial line with a newline, which relays the same line text.

Two modelling notes, not deltas (nothing differs on the Rust side): `portReady` is a TS promise that settles on the first LISTEN while `port` follows the latest, which the replay models from the first port seen; and the recorded `envKeys` are the harness's fake ambient env (`PATH`) plus the additions, while Rust passes additions over the real inherited env.

## Task Commits

1. **Task 1 (tracer): helper_spawn replay** - `490b3445c` (test)
2. **Task 2: census relay contract** - `a58abbeab` (test)
3. **Task 3: bridge crate [Steam] prefix and INFO admission** - `cd9e789bb` (fix)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Registry::stop_all order was nondeterministic**
- **Found during:** Task 1 (the `shutdown-all-stops-every-helper` replay)
- **Issue:** `Registry` held a `HashMap`, so `stop_all` drained in arbitrary order; the recording stops helpers in start order (206060 then 1245620), in both the handle list and the log lines.
- **Fix:** the map is now an insertion-ordered `Vec<(String, Arc<Entry>)>` (a handful of entries, so linear lookup is immaterial). Fixed rather than listed as a delta (the standing fix-as-you-go rule).
- **Files modified:** src-tauri/crates/gamelib-steambridge/src/helper/registry.rs
- **Commit:** 490b3445c

**2. [Rule 3 - Blocking] The regex crate has no `\s` or `\d`**
- **Found during:** Task 2
- **Issue:** the workspace builds `regex` without its Unicode-perl tables, so the census's `\s` and `\d` do not compile. Adding the feature would change the lock.
- **Fix:** the one translation function spells `\d` as `[0-9]` and `\s` as the JS whitespace set explicitly. No dependency or feature change.
- **Files modified:** src-tauri/crates/gamelib-steambridge/tests/helper_log_contract.rs
- **Commit:** a58abbeab

**3. [Plan shape] Tasks 2 and 3 are not order-coupled**
- The contract test uses `Prefix::Steam` directly through `format_line`, as the plan says, so Task 2 passes before the target map changes. Task 3 then adds `the_log_bridge_maps_this_crate_to_the_steam_prefix` to the contract test so the map is pinned end to end.

None of the above changes behaviour the plan listed; no architectural change.

## Auth gates

None.

## Known Stubs

None.

## Threat Flags

None. The only new surface is a dev-dependency on the in-repo `gamelib-log` path crate; `Cargo.lock` gains one dependency edge and no `[[package]]` block (T-96-SC).

## Verification

- `cargo test -p gamelib-steambridge --test golden_helper_spawn`: 7 passed, `compared 35 floor 35`
- `cargo test -p gamelib-steambridge --test helper_log_contract`: 7 passed
- `cargo test -p gamelib-steambridge --lib helper::`: 57 passed
- `cargo test -p gamelib-log`: 90 passed
- `pnpm exec jest --runTestsByPath meta/__tests__/bridgeCensus.test.ts`: 148 passed
- `cargo clippy -p gamelib-log -p gamelib-steambridge --all-targets -- -D warnings` clean; `cargo fmt --check` clean
- prettier: all touched files are `.rs`, Cargo files or `deltas.json` (prettier-ignored per `--file-info`), so no prettier check applies

## Self-Check: PASSED

Created files exist (golden_helper_spawn.rs, helper_log_contract.rs, deltas.json) and commits 490b3445c, a58abbeab and cd9e789bb are ancestors of HEAD.
