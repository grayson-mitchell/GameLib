---
created: 2026-11-28T00:00:00.000Z
title: 'The launch funnel read the global settings three to five times and `verboseLogs` from two stores'
area: launch
severity: minor
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as a D-20 candidate by 88.3-01 or 88.3-02, ported as recorded by plan 88.3-05; cases: funnel--native-legendary-plain (every case of golden/funnel)).'
files:
  - src/backend/launcher.ts
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
---

## Problem

`config.getSettings()` was read for `minimizeOnLaunch`/`noTrayIcon`, again for `disableLogs`, again for `disablePlaytimeSync`, and a fourth time inside the Wine check. `verboseLogs` comes from two stores: the game's settings (`game.getSettings()`, which decides the two forced warnings and the scripts' verbose flag) and `gameConfigs.get(app).getSettings()` (which decides whether the per-game log is disabled).

The Rust funnel asks the managers once (`launch_facts`) and keeps both `verboseLogs` values as they were (`settings.verboseLogs` and `LaunchFacts.verbose_logs`), so a game whose two stores disagree behaves as it did.

## Fix

Read the global settings once per launch and decide which store owns `verboseLogs`. Both belong to Phase 98 (global settings) and the game config's move into Rust.

## Resolution (quick 261128-dtd, 2026-11-28)

**Cause.** The TS handler behind `launch_facts` read the game's settings, then the game config store for the one key
`verboseLogs`, then the global settings. The game config's `getSettings` merges the global settings, so that second store
read was a second global read as well. The Rust funnel opened the per-game log with the second store's value and wrote the
forced warnings, the scripts' flag and the Wine check's lines from the first. The TS funnel's three to five global reads
were in `launcher.ts`, deleted in 88.3-17 (`6a42fbb6e`). The Rust funnel already asked once and read the four flags
(`minimizeOnLaunch`, `noTrayIcon`, `disableLogs`, `disablePlaytimeSync`) from `facts.global`, and no file of `funnel/`
reads the global settings itself.

**Decision (made by the executor).** The game's settings own `verboseLogs`. Every other per-game setting of the launch
comes from them, and they already decided three of the four uses (the warnings, the scripts' flag, the Wine check's lines).
For a bridge-eligible Steam game they are what the Settings screen reads and writes, with the title's own `verboseLogs`
over the bottle settings (`TITLE_AUTHORITATIVE_KEYS`). For every other runner the two reads are the same game config, the
cached snapshot or a fresh read. Trade-off: where the snapshot lags a global default changed after it loaded, for a key
the game never set, the log now follows the snapshot as every other setting does. That lag is the game config's own and
moves with it into Rust (91, 92, 92.1). Rejected: making the game config store the owner. It keeps the second read and its
global read, overrides one key of `settings` with a store the launch takes nothing else from, and is not the store the
Settings screen shows for Steam.

**Change.** The TS handler no longer reads the game config store and answers no separate key. `LaunchFacts` lost the field
(it keeps `deny_unknown_fields`, so a reply carrying it is refused). `lead` binds the value once and uses it for the log,
the two warnings and the Wine check. An engine overlay copies every stored key, so it carries the same value and the
scripts needed no change. The wire and the strict decoder changed in one commit (`eaf1d8f23`).

**Tests.** No recorded case has the two stores disagree (54 on/on, 5 off/off), so `golden/funnel/deltas.json` is untouched,
and `no_recorded_case_reads_two_different_verbose_logs` keeps it so.
`the_game_settings_alone_decide_the_per_game_log_and_its_warnings` sets the old second store against the game's settings in
both directions over the tracer. The TS `launch_facts` test pins one global read and no game config read.

**Left to the global settings' move.** The Wine check's default-wine read (only after a game's wine is found invalid) and
the engine step's bottle preparation still read the global document through Rust's own reader. They read keys the facts
never carry, and their steps serve other callers. One read for the whole launch needs one owner of the global settings'
defaults (TS's `createGlobalConfig` and Rust's `global_settings` differ today), the move `88-RESEARCH.md` and this todo's Fix
assign to Phase 98.

**`files:`.** `src/backend/launcher.ts` was deleted in `6a42fbb6e`. `funnel/run.rs` carries the fix, with `hooks.rs` and the
TS handler. `funnel/playtime.rs` reads no setting, so it needed no change.

**Verified.** `--test funnel` 16 to 18 (the two new tests); `--lib funnel::` 22, `single_flight` 13, `stub_game` 15, the two
shell `launch_facts` tests 1 each and the TS `managerHooks` suite 59 unchanged; prettier, ESLint (9 warnings, as before),
codecheck, clippy and rustfmt clean. Commit `eaf1d8f23`.
