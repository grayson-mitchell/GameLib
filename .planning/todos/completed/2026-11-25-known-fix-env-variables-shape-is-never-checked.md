---
created: 2026-11-25T12:00:00.000Z
title: "A tier-1 known fix whose envVariables is a string, list or non-string map reaches the game's env unchecked"
area: launch
files:
  - src/backend/launcher.ts:1262-1270 (getKnownFixesEnvVariables returns knownFixes?.envVariables || {} as it came)
  - src/backend/launchrust/knownFixTwins.ts (filterTier1KnownFixes keeps the key without checking its value's shape)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/expected/known-fix-env-env-variables-is-a-string/result.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/expected/known-fix-env-object-value/result.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.1-01 builders golden (`known-fix-env-*`, D-20: kept as recorded, not fixed there).
`getKnownFixesEnvVariables` returns the fix's `envVariables` exactly as the JSON held it. A fix file whose
`envVariables` is the string `"A=1"` is returned as that string (the managers spread it, which makes
`{0: 'A', 1: '=', 2: '1'}`), a list is returned as a list, and a map with a number, boolean, null, list or
object value keeps those values. The remote layer is a download, so a malformed file is a reachable input.

## Solution

Not part of the port. After the Rust builders replay the golden, decide the shape rule (string-valued map
only, drop the rest with a warning) in the Rust reader and the golden together, in one deliberate change
recorded in `deltas.json`.

## Resolution (quick 261129-cn8, 2026-11-29)

Fixed in quick 261129-cn8, in three commits: `ffe53b7bf` (Rust), `b947373b7` (the TS settle and the contract docs) and
`844b62220` (the Steam bridge).

**Cause.** `getKnownFixesEnvVariables` (the `launcher.ts` lines this todo names) was deleted by the Rust port, and its
replacement `known_fix_env` in `gamelib-launch` kept `knownFixes?.envVariables || {}` raw on purpose (D-20, 88.1-01).
Two Rust paths consumed it: the `launch_known_fix_env` op, which the managers' shim spreads into a game's env, and
`prepare_wine_finish`, whose `tier1_entries` made index keys from a list and `String()`ed null, list and object values
into `null`, `1,two` and `[object Object]`. The Steam bridge had the same defect in TypeScript: it `Object.entries`'d the
twin reader's unchecked value.

**Decision.** The rule lives in `known_fix_env.rs`, not in `gamelib-knownfix`'s `filter_tier1_known_fixes`, which is
twin-pinned to the TS reader by `golden/reader` (D-20). The answer is always a `BTreeMap<String, String>`. A non-object
`envVariables` gives `{}` with one warning; a string value is kept; a null, list or object value is dropped with one
warning for its key. The todo proposed "string-valued map only"; one refinement is adopted: a number or boolean value is
kept as its JavaScript `String()` text. 88.1-13 normalises the tier-1 env that way on purpose (WR-06), the prepare_wine
golden pins it with the named case `named-tier1-env-variables` (`ORACLE_COUNT: 3` reaches the overlay request as
`ORACLE_COUNT=3`, and 27 recorded cases carry it), and that replay is `#[cfg(unix)]`, so dropping numbers would have
turned it red on the CI Linux and macOS legs with no local signal. Every consumer already made the same text. No warning
carries a value: each names the app, the layer, the key (escaped, cut at 64 characters) and the JSON kind.

**Change.** Task 1: `known_fix_env.rs` (typed return, shape rule, docs), the `launch_known_fix_env` arm in `lib.rs`,
`prepare_wine_finish` (collects the typed map; `tier1_entries` is gone), and 10 `replace` deltas in
`golden/builders/deltas.json` for the 6 changed `known-fix-env-*` rows (6 `result.json`, 4 `events.json`). Task 2:
`settleKnownFixEnv` narrows through `settleEnvMap` (no reply is `{}`, a string map is handed on, anything else throws at
the call), and the shim, transport and rpc docs no longer say "as the file holds them". Task 3: `bridgeKnownFixes.ts`
applies the same rule to its tier-1 entries.

**Verification (Windows).** `golden_builders` replays with the 10 deltas used and every other row exact; `cargo test -p
gamelib-launch -p gamelib-launch-cli` green; `cargo test --bin gamelib-shell` 1025 passed; `cargo fmt --check` and clippy
(1.99.1, `-D warnings`) clean for gamelib-launch; the lib tests pin the ORACLE seed and the dropped shapes; jest for
`launchBuilderReply` and the bridge shape cases pass with no new failing suite against the pre-edit baseline;
`pnpm codecheck`, eslint, prettier and `check:ipc-contract` green.

**Owed to CI.** The `#[cfg(unix)]` `golden/prepare_wine` replay on the Linux and macOS legs (expected unchanged; the ORACLE
seed lib test is the local proof), the ubuntu jest run, and the clippy ratchet on the Windows and macOS legs.
