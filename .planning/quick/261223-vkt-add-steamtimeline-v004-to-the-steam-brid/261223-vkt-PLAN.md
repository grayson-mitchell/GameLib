---
phase: quick-261223-vkt
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - meta/extractProtonInventory.ts
  - meta/gen_vtables.ts
  - meta/sdk/acceptance-interface-versions.json
  - meta/sdk/ordinals.json
  - meta/sdk/isteamtimeline004.manifest.json
  - meta/__tests__/gen_vtables.test.ts
  - meta/__tests__/extractProtonInventory.test.ts
  - meta/__tests__/callbackRegistryHost.test.ts
  - meta/__tests__/fixtures/callback_registry_harness.c
  - meta/__tests__/fixtures/steambridgeCliRecordings.json
  - native/steam-bridge/generated/steam_api_shim.c
  - native/steam-bridge/generated/steam_api64.def
  - src-tauri/crates/gamelib-steambridge/src/shim_tables.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_coverage.rs
  - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/coverage/coverage--shim-tables.json
  - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/coverage/coverage--export-set-version.json
  - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_flow/*.json
  - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_head/*.json
  - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/place/*.json
autonomous: true
requirements:
  - TODO-2026-12-22-bridge-shim-lacks-steamtimeline-v004

estimate:
  tokens: 60000
  raw_tokens: 60000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "The built x64 shim (steam_api64.dll) exports SteamAPI_SteamTimeline_v004 and all 18 SteamAPI_ISteamTimeline_<Method> names Facepunch.Steamworks binds for v004, so All Will Fall's SteamClient.Init resolves its last missing client interface accessor"
    - "SteamAPI_SteamTimeline_v004 returns the STEAMTIMELINE_INTERFACE_V004 instance, whose 18 vtable slots are in the pinned Proton order"
    - "Every V001 export (SteamAPI_STEAMTIMELINE_INTERFACE_V001 and its four flat methods) is still exported, and the shared SteamAPI_ISteamTimeline_SetTimelineGameMode dispatches V001 to slot 3 and V004 to slot 2"
    - "A game that awaits DoesEventRecordingExist or DoesGamePhaseRecordingExist gets a completed, all-zero 'no recording' answer and does not wait forever on handle 0"
    - "Every Rust and jest pin of the shim export set matches the new set (1157 x64 exports, export-set version 0c30c51972b4), and re-running pnpm gen-vtables leaves no diff"
  artifacts:
    - path: "meta/sdk/isteamtimeline004.manifest.json"
      provides: "the v004 slot table, stub mode, x64, ordinal 79"
      contains: "\"flatAccessor\": \"SteamAPI_SteamTimeline_v004\""
    - path: "native/steam-bridge/generated/steam_api64.def"
      provides: "x64 export list with the accessor and the 17 new flat names"
      contains: "SteamAPI_SteamTimeline_v004"
    - path: "native/steam-bridge/generated/steam_api_shim.c"
      provides: "v004 vtable, instance, accessor and flat bodies"
      contains: "g_steamtimeline_interface_v004_instance"
    - path: "src-tauri/crates/gamelib-steambridge/src/shim_tables.rs"
      provides: "the served row and exports the route verdict reads"
      contains: "STEAMTIMELINE_INTERFACE_V004"
    - path: "meta/__tests__/gen_vtables.test.ts"
      provides: "regression test pinning the v004 slot table, accessor, shared flat name and checked-in generated files"
      contains: "SteamAPI_SteamTimeline_v004"
  key_links:
    - from: "meta/sdk/isteamtimeline004.manifest.json"
      to: "native/steam-bridge/generated/steam_api_shim.c"
      via: "pnpm gen-vtables (loadAllManifests lists meta/sdk, emitFlatAccessor and emitFlatExports emit the names)"
      pattern: "void \\*SteamAPI_SteamTimeline_v004\\(void\\) \\{ return &g_steamtimeline_interface_v004_instance; \\}"
    - from: "native/steam-bridge/generated/steam_api64.def"
      to: "public/bin/arm64/darwin/steam_api64.dll"
      via: "pnpm build-steam-bridge (zig x86_64-windows-gnu link with the .def)"
      pattern: "SteamAPI_SteamTimeline_v004"
    - from: "src-tauri/crates/gamelib-steambridge/src/shim_tables.rs"
      to: "src-tauri/crates/gamelib-steambridge/tests/fixtures/golden"
      via: "coverage.rs shim_export_set_version() hashes the export and served tables; goldens stamp the value"
      pattern: "0c30c51972b4"
---

<objective>
All Will Fall (2706020) throws `EntryPointNotFoundException: SteamAPI_SteamTimeline_v004` inside
`SteamClient.Init` under the Steam bridge, because the x64 shim serves only
`STEAMTIMELINE_INTERFACE_V001`. Of the 1024 Steam names in the game's Facepunch.Steamworks.Win64.dll it is
the only missing client interface accessor. Add `STEAMTIMELINE_INTERFACE_V004` to the shim.

**Decision: stub mode, x64 only, like V001.** Timeline is optional metadata for Steam's Game Recording; no
game logic depends on it. Void methods do nothing, and the three event-creating methods return 0, the
invalid `TimelineEventHandle_t`. Wiring it would send recording metadata through the helper process with
nothing visible to gain.

**One exception, found while planning:** a 0 return is NOT safe for the two methods that return a
`SteamAPICall_t`. Facepunch awaits the handle through `ISteamUtils::IsAPICallCompleted`, and
`gl_md_is_api_call_completed` answers "not complete" for handle 0 forever. That is the Core Keeper (1621690)
hang documented above `STUB_FAILED_CALL_RESULTS` in `meta/gen_vtables.ts`, and All Will Fall uses the same
library. Task 3 completes those two calls at once with an all-zero result, which truthfully means "no recording".

Purpose: action `.planning/todos/pending/2026-12-22-bridge-shim-lacks-steamtimeline-v004.md`.
Output: one new manifest, regenerated shim sources and Rust tables, updated pins, a rebuilt shim DLL.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-12-22-bridge-shim-lacks-steamtimeline-v004.md
@meta/sdk/isteamtimeline001.manifest.json

Load `Skill("gamelib-conventions")` (formatter rule for verify blocks) before running verify.

The planner ran the whole change once in a scratch copy of the tree: every number below was measured there, not
estimated. If one differs in your run, stop and find out why before changing a test to fit.

<worktree_prep>
A fresh worktree has no node_modules, no zig and no built shim. From the checkout root, in this order:

1. `pnpm install --frozen-lockfile`
2. `pnpm build-steam-bridge` (about 10 s after the download). Do this BEFORE any jest run: it downloads the
   pinned zig 0.16.0 to `.build-tools/zig/` once. On a cold tree `shimAbiGate` and `wireExtendedCompile`
   otherwise download it at the same time and `shimAbiGate` fails 7 tests with `spawn Unknown system error -88`.
3. Cargo needs nothing extra for `-p gamelib-steambridge` and `-p gamelib-steambridge-cli`. Leave
   `CARGO_TARGET_DIR` unset: the worktree's own `src-tauri/target` is private, and the jest CLI tests look there.

Homebrew mingw (`x86_64-w64-mingw32-objdump`) is needed only to read the DLL's export table; it is on this Mac.
</worktree_prep>

<slot_table>
STEAMTIMELINE_INTERFACE_V004, 18 slots. Source: Proton `lsteamclient/winISteamTimeline.c` at the already pinned
ref `2c620c0fd7c2c424f6bd91898602bdc4d4260468`; stackBytes = thiscall wrapper size minus 4. Flat names match every
`DllImport` EntryPoint in Facepunch.Steamworks (MIT) `a9ab9a18208bd2532933e46a35860296d7dda688`
`Generated/Interfaces/ISteamTimeline.cs`. No Valve header text is copied (D-09).

| slot | name | returns / returnKind | stackBytes | params (name: type) |
| ---- | ---- | -------------------- | ---------- | ------------------- |
| 0 | SetTimelineTooltip | void / void | 8 | pchDescription: const char*, flTimeDelta: float |
| 1 | ClearTimelineTooltip | void / void | 4 | flTimeDelta: float |
| 2 | SetTimelineGameMode | void / void | 4 | eMode: uint32 |
| 3 | AddInstantaneousTimelineEvent | uint64 / int64 | 24 | pchTitle: const char*, pchDescription: const char*, pchIcon: const char*, unIconPriority: uint32, flStartOffsetSeconds: float, ePossibleClip: uint32 |
| 4 | AddRangeTimelineEvent | uint64 / int64 | 28 | pchTitle: const char*, pchDescription: const char*, pchIcon: const char*, unIconPriority: uint32, flStartOffsetSeconds: float, flDuration: float, ePossibleClip: uint32 |
| 5 | StartRangeTimelineEvent | uint64 / int64 | 24 | pchTitle: const char*, pchDescription: const char*, pchIcon: const char*, unPriority: uint32, flStartOffsetSeconds: float, ePossibleClip: uint32 |
| 6 | UpdateRangeTimelineEvent | void / void | 28 | ulEvent: uint64, pchTitle: const char*, pchDescription: const char*, pchIcon: const char*, unPriority: uint32, ePossibleClip: uint32 |
| 7 | EndRangeTimelineEvent | void / void | 12 | ulEvent: uint64, flEndOffsetSeconds: float |
| 8 | RemoveTimelineEvent | void / void | 8 | ulEvent: uint64 |
| 9 | DoesEventRecordingExist | uint64 / int64 | 8 | ulEvent: uint64 |
| 10 | StartGamePhase | void / void | 0 | (none) |
| 11 | EndGamePhase | void / void | 0 | (none) |
| 12 | SetGamePhaseID | void / void | 4 | pchPhaseID: const char* |
| 13 | DoesGamePhaseRecordingExist | uint64 / int64 | 4 | pchPhaseID: const char* |
| 14 | AddGamePhaseTag | void / void | 16 | pchTagName: const char*, pchTagIcon: const char*, pchTagGroup: const char*, unPriority: uint32 |
| 15 | SetGamePhaseAttribute | void / void | 12 | pchAttributeGroup: const char*, pchAttributeValue: const char*, unPriority: uint32 |
| 16 | OpenOverlayToGamePhase | void / void | 4 | pchPhaseID: const char* |
| 17 | OpenOverlayToTimelineEvent | void / void | 8 | ulEvent: uint64 (Proton spells it `const uint64_t`) |

A uint64 return is spelled `"returns": "uint64", "returnKind": "int64"` in every existing manifest; a stubbed one
emits `static uint64_t ... { ... return 0LL; }`, and its flat export is a `uint64_t` function.
</slot_table>

<generator_facts>
- `pnpm extract-proton-inventory --versions <V>` writes the manifest from the pinned Proton ref: it needs an entry in
  `meta/sdk/acceptance-interface-versions.json`, appends the next ordinal to `meta/sdk/ordinals.json` (append-only;
  the last is 78, so this gets 79), takes `flatAccessor` from the acceptance entry, and runs prettier.
- The extractor has a defect this interface is the first to hit: `mapProtonCType('const uint64_t')` returns the text
  unchanged, so `computeRetN` counts 4 bytes for slot 17 where the ABI has 8. No existing manifest has such a type.
- Shared flat name: `emitFlatExports` groups by family and flat name, so `SteamAPI_ISteamTimeline_SetTimelineGameMode`
  stays ONE export that compares `self` with each version's instance. The three V001-only names keep their own exports.
  `FLAT_NAME_OVERRIDES` and `FLAT_UNREPRESENTABLE_CASES` need no entry: both signatures are `(uint32) -> void`.
- The x86 shim also gains a per-version null object for V004 (`emitX86NullObjects` covers every manifest without x86).
  `steam_api.def`, the x86 served list and `bridge_dispatch.h` do not change.
- Expected `pnpm gen-vtables` line: `79 interfaces, 2765 vtable slots, 89 flat exports, 1157 steam_api64 exports`
  (before: 78, 2747, 88, 1139).
</generator_facts>

<pins>
Every place that pins the interface list, export count or shim tables.

Must change:

| Where | Old | New |
| ----- | --- | --- |
| `src-tauri/crates/gamelib-steambridge/tests/golden_coverage.rs` `X64_EXPORT_COUNT` | 1139 | 1157 |
| `.../golden/coverage/coverage--shim-tables.json`, step `shim64ServedInterfaceVersions` | no V004 row | row `STEAMTIMELINE_INTERFACE_V004`, `SteamTimeline`, `stub` directly after the V001 row |
| same file, step `SHIM86_NULL_OBJECT_VERSIONS` | no V004 | `STEAMTIMELINE_INTERFACE_V004` directly after V001 |
| same file, step `SHIM64_EXPORTED_SYMBOLS` | count 1139, sha256 `5e9b97377530c219ad2910843038e263bcdd6acb84e9fbfed05d3492ed49fe82` | count 1157, sha256 `e84a21abae79c6b71af5ca071e2281028bd2c12dec0e3cdef944dd8c79f2793a` |
| export-set version, 105 golden files, 143 places (coverage 1 file, launch_flow 3, launch_head 32, place 69) | `53858936e3f3` | `0c30c51972b4` |
| `meta/__tests__/fixtures/steambridgeCliRecordings.json`, entry `shim_exports {"arch":"x64"}` | count 1139 | count 1157 |

The variant hashes in `.../golden/coverage/coverage--export-set-version.json`:

| Step input name | Old | New |
| --------------- | --- | --- |
| one symbol added to a copy of the x86 exports | `6f6035cfc4af` | `bbfca7f1bf9c` |
| one symbol added to a copy of the x64 exports | `b5bf16f2f52e` | `3f544c8b010f` |
| one served version added on x86 | `7cfec0661f0f` | `3273c8be235f` |
| a served version changing mode | `50afaf218afd` | `e339858ebb24` |
| the x64 null-object flag off | `6906f7ab022d` | `25d86c7d505a` |
| no x86 null-object versions (the optional field absent) | `09249b2f4a34` | `6ea833932dbd` |
| an empty x86 null-object set equals the absent field | `09249b2f4a34` | `6ea833932dbd` |

Must stay green with no edit: `gen_vtables` (its drift check holds `shim_tables.rs` equal to the generator),
`shimAbiGate` (the PE export table carries every .def name), `buildSteamBridgeShims`, `wireExtendedCompile`,
`networkingLocalHost`, `stringReturnRoundTrip`, `x86ModernLookupWineHarness`, `x86CallbackWineHarness`,
`x64NonGoalSurvivor`, `bridgeCensus`, `gamelibSteambridgeCli` (all in `meta/__tests__`), and
`src-tauri/crates/gamelib-steambridge-cli/tests/cli.rs`. `gamelib-scan` pins none of this.

Must NOT change: `src-tauri/crates/gamelib-store/tests/fixtures/corpus/operator/store_cache/steam_metadata.json`. It
holds the old export-set version 5 times because it is a harvested copy of a real old store, not a pin.
</pins>

<oracle_script>
The recorded values came from a TypeScript oracle that was deleted in 95-14, so recompute them independently: never
paste what the Rust test printed. Write this to a scratch directory outside the repo as `export_set.py`. It reads the
`.def` files and the manifests only, never `shim_tables.rs`. At planning time it reproduced all of the old values
above from the unchanged tree, which is what makes its new values trustworthy.

```python
import glob, hashlib, json, os, sys
root = sys.argv[1]
def names(f):
    lines = [l.strip() for l in open(os.path.join(root, 'native/steam-bridge/generated', f))]
    return [l for l in lines if l][2:]
ms = [json.load(open(f)) for f in glob.glob(os.path.join(root, 'meta/sdk/*.manifest.json'))]
cfg = {'SteamMatchmaking': 'SteamMatchMaking', 'SteamMatchmakingServers': 'SteamMatchMakingServers'}
def mode(m): return 'wire' if any((x.get('mode') or m['mode']) == 'wire' for x in m['methods']) else 'stub'
def served(a): return [(m['interface'], cfg.get(m['family'], m['family']), mode(m)) for m in ms if a in m['arches']]
null = [m['interface'] for m in ms if 'x86' not in m['arches']]
x86, x64, s86, s64 = names('steam_api.def'), names('steam_api64.def'), served('x86'), served('x64')
def ver(x86, x64, s86, s64, flag, null):
    parts = [','.join(sorted(x86)), ','.join(sorted(x64)), ','.join(sorted(':'.join(r) for r in s86 + s64)), flag]
    if null: parts.append(','.join(sorted(null)))
    return hashlib.sha256('|'.join(parts).encode()).hexdigest()[:12]
add = ['SteamAPI_AddedForTest']
flip = [(v, f, 'wire' if v == 'SteamNetworking005' else m) for v, f, m in s64]
print('counts', len(x86), len(x64), len(s86), len(s64), len(null))
print('real', ver(x86, x64, s86, s64, 'true', null))
print('x86 symbol added', ver(x86 + add, x64, s86, s64, 'true', null))
print('x64 symbol added', ver(x86, x64 + add, s86, s64, 'true', null))
print('x86 served added', ver(x86, x64, s86 + [('SteamUser099', 'SteamUser', 'wire')], s64, 'true', null))
print('mode changed', ver(x86, x64, s86, flip, 'true', null))
print('flag off', ver(x86, x64, s86, s64, 'false', null))
print('no null objects', ver(x86, x64, s86, s64, 'true', []))
print('x64 names sha256', hashlib.sha256('\n'.join(sorted(x64)).encode()).hexdigest())
```

Expected counts: before `69 1139 25 64 53`, after `69 1157 25 65 54`.
</oracle_script>

<call_result_facts>
From Proton `steamclient_structs_generated.h` at the pinned ref (pack 8) and its `C_ASSERT`s in
`unixlib_generated.cpp`, with the callback ids from Facepunch `Generated/CustomEnums.cs`:

- 6002 `SteamTimelineEventRecordingExists_t`: m_ulEventID u64 @0, m_bRecordingExists bool @8, size 16.
- 6001 `SteamTimelineGamePhaseRecordingExists_t`: m_rgchPhaseID[64] @0, m_ulRecordingMS u64 @64,
  m_ulLongestClipMS u64 @72, m_unClipCount u32 @80, m_unScreenshotCount u32 @84, size 88.

Neither struct has an `m_eResult`, so `gl_stub_fail_call_result(id, cub, eresult_off)` must be told not to write one.
An all-zero body reads as "no recording": exists false, 0 ms, 0 clips. The zero event id equals the handle the stub gave out.
</call_result_facts>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: SteamAPI_SteamTimeline_v004 end to end, from Proton's pinned source to the built DLL's export table</name>
  <files>meta/__tests__/gen_vtables.test.ts, meta/__tests__/extractProtonInventory.test.ts, meta/extractProtonInventory.ts, meta/sdk/acceptance-interface-versions.json, meta/sdk/ordinals.json, meta/sdk/isteamtimeline004.manifest.json, native/steam-bridge/generated/steam_api_shim.c, native/steam-bridge/generated/steam_api64.def, src-tauri/crates/gamelib-steambridge/src/shim_tables.rs</files>
  <read_first>
    - meta/__tests__/gen_vtables.test.ts: the describe named "261113-spw SDK-spelling flat accessor aliases" (about l.4585), the pattern to copy, including its latin1 read of the generated .c file; and `real` (l.91), the loaded manifests
    - meta/extractProtonInventory.ts l.185-235 (mapProtonCType and its token tables)
    - meta/sdk/acceptance-interface-versions.json, the STEAMTIMELINE_INTERFACE_V001 entry (l.301)
  </read_first>
  <behavior>
    - Extractor: mapProtonCType maps 'const uint64_t' to 'uint64' and 'const float' to 'float'; 'const char *' still maps to 'const char*'.
    - A, identity: the real STEAMTIMELINE_INTERFACE_V004 manifest has family SteamTimeline, ordinal 79 (equal to ordinals.json, where V001 is still 47), arches ['x64'], mode stub, complete true, flatAccessor 'SteamAPI_SteamTimeline_v004', no wired method, and validateManifest returns no errors.
    - B, layout: its methods equal the 18-row slot table (slot, name, returns, returnKind, stackBytes, param types), written out as literals in the test, and computeRetN(method) equals stackBytes for every method.
    - C, accessor and exports: generateShimC returns &g_steamtimeline_interface_v004_instance from SteamAPI_SteamTimeline_v004; the x64 .def lists that accessor, all 18 v004 flat names, and still SteamAPI_STEAMTIMELINE_INTERFACE_V001 with its four flat names; the x86 .def lists no SteamTimeline name.
    - D, shared name: SteamAPI_ISteamTimeline_SetTimelineGameMode is exported once and its body calls vt[3] for the v001 instance and vt[2] for the v004 instance.
    - E, uint64: the flat exports of slots 3, 4, 5, 9 and 13 are uint64_t functions.
    - F, checked-in files: the committed steam_api64.def and steam_api_shim.c carry the accessor.
  </behavior>
  <action>
Do the worktree prep from the context first.

RED: add the extractor cases to the existing mapProtonCType describe, and a new describe in gen_vtables.test.ts named "261223-vkt SteamTimeline v004 (All Will Fall EntryPointNotFound SteamAPI_SteamTimeline_v004)" directly after the 261113-spw one, covering A to F. Take the layout literals from the slot table in this plan, not from the manifest the tool writes, so the test checks the tool. Run both suites, confirm the new cases fail and only those, and commit as test(quick-261223-vkt).

GREEN, in this order:
(1) In mapProtonCType, drop a leading top-level const when the raw type has no asterisk, before the token lookups. Pointer types keep their const. Add one comment line saying a top-level const on a by-value parameter is not part of its ABI type.
(2) Add a STEAMTIMELINE_INTERFACE_V004 entry directly after the V001 entry in acceptance-interface-versions.json: family SteamTimeline, arches ["x64"], titles ["2706020"], flatAccessor SteamAPI_SteamTimeline_v004. The SDK spelling is the primary name because no other spelling has ever shipped for v004; do not add an alias.
(3) Run pnpm extract-proton-inventory --versions STEAMTIMELINE_INTERFACE_V004. It fetches one file from GitHub at the pinned ref. If the fetch is blocked, write the manifest by hand from the slot table in the exact shape of isteamtimeline001.manifest.json (same source ref and file) and append ordinal 79; the layout test holds it either way. Do not run the tool without --versions: that rewrites every manifest.
(4) Run pnpm gen-vtables and compare its summary line with the expected one. Never hand-edit a generated file. Expect additions only, apart from the one header comment line in steam_api_shim.c that lists the interfaces; any other removed line, or a change to steam_api.def or bridge_dispatch.h, means stop and report.
(5) Run pnpm build-steam-bridge and read the DLL's export table.

Commit as feat(quick-261223-vkt), staging explicit paths only. After this commit the Rust golden tests in gamelib-steambridge are red on purpose, because the export set moved; Task 2 settles them. Do not merge between the two.
  </action>
  <verify>
    <automated>set -o pipefail; pnpm exec jest --selectProjects Meta --testPathPattern 'meta/__tests__/(gen_vtables|extractProtonInventory)' 2>&1 | grep -vE '^[[:space:]]+✓' | tail -40</automated>
    <automated>pnpm gen-vtables >/dev/null && git diff --exit-code --stat -- native/steam-bridge/generated src-tauri/crates/gamelib-steambridge/src/shim_tables.rs</automated>
    <automated>git diff --exit-code --stat "$(git merge-base HEAD main)" -- native/steam-bridge/generated/steam_api.def native/steam-bridge/generated/bridge_dispatch.h</automated>
    <automated>pnpm build-steam-bridge >/dev/null 2>&1 && test "$(x86_64-w64-mingw32-objdump -p public/bin/arm64/darwin/steam_api64.dll | grep -oE 'SteamAPI_(SteamTimeline_v004|ISteamTimeline_[A-Za-z]+)[[:space:]]*$' | wc -l | tr -d ' ')" = 22 # [HEAD=4 EXPECT==22 @f50629fa46]</automated>
    <automated>npx prettier --check meta/extractProtonInventory.ts meta/sdk/acceptance-interface-versions.json meta/sdk/ordinals.json meta/sdk/isteamtimeline004.manifest.json meta/__tests__/gen_vtables.test.ts meta/__tests__/extractProtonInventory.test.ts</automated>
  </verify>
  <acceptance_criteria>
    - `grep -cx 'SteamAPI_SteamTimeline_v004' native/steam-bridge/generated/steam_api64.def` >= 1 [HEAD=0 EXPECT>=1 @f50629fa46]
    - `grep -c '^SteamAPI_ISteamTimeline_' native/steam-bridge/generated/steam_api64.def` >= 21 [HEAD=4 EXPECT>=21 @f50629fa46]
    - `grep -c 'STEAMTIMELINE_INTERFACE_V004' src-tauri/crates/gamelib-steambridge/src/shim_tables.rs` >= 2 [HEAD=0 EXPECT>=2 @f50629fa46]
    - `grep -c '"STEAMTIMELINE_INTERFACE_V004": 79' meta/sdk/ordinals.json` >= 1 [HEAD=0 EXPECT>=1 @f50629fa46]
  </acceptance_criteria>
  <done>
The new cases failed before the manifest existed and pass now. The built steam_api64.dll exports the accessor, the 17 new flat names and the 4 V001 flat names (22 in all). Regenerating leaves no diff. The .c, .def and .rs outputs have no prettier parser, so they are left out of the prettier check and held by the no-diff gate.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Move every Rust and CLI pin to the new export set, with values recomputed independently</name>
  <files>src-tauri/crates/gamelib-steambridge/tests/golden_coverage.rs, src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/coverage/coverage--shim-tables.json, src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/coverage/coverage--export-set-version.json, src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_flow/*.json, src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_head/*.json, src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/place/*.json, meta/__tests__/fixtures/steambridgeCliRecordings.json</files>
  <read_first>
    - src-tauri/crates/gamelib-steambridge/src/coverage.rs, export_set_version and served_entries (about l.560-625): the formula the oracle script repeats
    - meta/__tests__/fixtures/steambridgeCliReplay.ts l.1-20: how to re-record one CLI answer
  </read_first>
  <behavior>
    - RED is already there after Task 1: golden_coverage fails on the export count, the shim-tables case and the export-set-version case.
    - The x64 export set is 1157 names, and the served and null-object tables list STEAMTIMELINE_INTERFACE_V004.
    - The place, launch_head and launch_flow goldens replay with the new export-set version, both where a seed says "current" and where a result stamps it.
    - Recorded CLI answer: shim_exports for x64 counts 1157.
  </behavior>
  <action>
Run cargo test for golden_coverage once and note the failures as the RED evidence.

Prove the oracle first: extract meta/sdk and native/steam-bridge/generated from the merge base with main into a scratch directory (git archive piped to tar), run the script from the context on it with python3 -I, and confirm it prints every value in the Old column. Then run it on the worktree and confirm the New column. If either differs, stop: either the base moved (someone else changed the shim, so recompute and use the script's output) or the manifest is wrong.

Apply the pins table: the count constant in golden_coverage.rs; the three steps in coverage--shim-tables.json (match the indentation of the neighbouring rows); the seven variant hashes in coverage--export-set-version.json; and the export-set version, old value to new value, in every file under the crate's tests/fixtures/golden that holds it. That last one is a plain text replacement of one 12-character value, right in all 143 places because each means "the current export set". No other line in those files may change. Leave the gamelib-store corpus file alone.

Re-record the CLI answer the way steambridgeCliReplay.ts says: pnpm steambridge-cli:build, delete only the shim_exports x64 entry from steambridgeCliRecordings.json, run the bridgeCensus suite with GAMELIB_RECORD_CLI=1, then prettier --write that one file. The final diff there is one line.

Commit as test(quick-261223-vkt), staging explicit paths. The golden JSON files are prettier-ignored and golden_coverage.rs has no prettier parser, so only the recordings file is in the prettier check.
  </action>
  <verify>
    <automated>set -o pipefail; cargo test -q --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge -p gamelib-steambridge-cli --no-fail-fast 2>&1 | tail -40</automated>
    <automated>set -o pipefail; pnpm exec jest --selectProjects Meta --testPathPattern 'meta/__tests__/(bridgeCensus|gamelibSteambridgeCli)' 2>&1 | grep -vE '^[[:space:]]+✓' | tail -30</automated>
    <automated>test "$(grep -rl 53858936e3f3 src-tauri/crates/gamelib-steambridge/tests | wc -l | tr -d ' ')" = 0 # [HEAD=105 EXPECT==0 @f50629fa46]</automated>
    <automated>test "$(grep -rl 0c30c51972b4 src-tauri/crates/gamelib-steambridge/tests | wc -l | tr -d ' ')" = 105 # [HEAD=0 EXPECT==105 @f50629fa46]</automated>
    <automated>git diff --exit-code --stat "$(git merge-base HEAD main)" -- src-tauri/crates/gamelib-store</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge -- --check && npx prettier --check meta/__tests__/fixtures/steambridgeCliRecordings.json</automated>
  </verify>
  <done>
The oracle script reproduced every old value from the base and gave the new ones from the worktree. All gamelib-steambridge and gamelib-steambridge-cli tests pass (about 80 s with a cold target). The commit touches 107 files under gamelib-steambridge/tests (105 with the version, plus coverage--shim-tables.json and golden_coverage.rs) and one recordings file.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: The two SteamAPICall_t methods complete with "no recording" and never leave the game waiting</name>
  <files>meta/__tests__/fixtures/callback_registry_harness.c, meta/__tests__/callbackRegistryHost.test.ts, meta/__tests__/gen_vtables.test.ts, meta/gen_vtables.ts, native/steam-bridge/generated/steam_api_shim.c</files>
  <read_first>
    - meta/gen_vtables.ts: STUB_FAILED_CALL_RESULTS and its comment (l.3066-3111), gl_stub_fail_call_result (l.4355-4376), and its use in emitStubBody (l.5166-5185)
    - meta/__tests__/fixtures/callback_registry_harness.c: case_stub_cr_handle_mint (l.2044) and the call list in main
    - meta/__tests__/gen_vtables.test.ts: the describe "stub methods that return a SteamAPICall_t complete as a failure" (about l.6167)
  </read_first>
  <behavior>
    - Host harness case stub_cr_no_eresult: gl_stub_fail_call_result(6002, 16, GL_STUB_CR_NO_ERESULT) returns a handle whose high word is 0x474C; IsAPICallCompleted on it is 1 with failed 0; GetAPICallResult with the wrong size 12 is refused, with 16 it succeeds and all 16 bytes are 0; IsAPICallCompleted(0) is 0, which is the hang this avoids; a struct too small for its m_eResult still returns 0.
    - Generated v004 stubs: DoesEventRecordingExist returns gl_stub_fail_call_result(6002, 16u, GL_STUB_CR_NO_ERESULT), DoesGamePhaseRecordingExist returns the same with 6001 and 88u, and neither contains return 0LL.
    - The three event-creating methods still return 0LL: they return a handle, not an API call.
    - SendQueryUGCRequest is unchanged: 3401, 280u, 8u, and it still writes k_EResultFail.
  </behavior>
  <action>
RED: add the harness case (and its line in main, and its name in the CASES list of callbackRegistryHost.test.ts), and add the v004 cases to the existing describe in gen_vtables.test.ts. Confirm they fail (the harness does not compile yet because the macro is missing) and commit as test(quick-261223-vkt).

GREEN in meta/gen_vtables.ts: let StubFailedCallResult.eResultOffset be a number or null, where null means the struct has no m_eResult. Emit a macro GL_STUB_CR_NO_ERESULT with the value 0xFFFFFFFFu beside gl_stub_cr_seq, and make emitStubBody pass it when the offset is null. In gl_stub_fail_call_result skip the write for that value, and otherwise keep the bounds check but write it so it cannot overflow: compare the offset with cub minus 4, after checking cub is at least 4. Add the two STEAMTIMELINE_INTERFACE_V004 rows with the ids and sizes from the call-result facts, and extend the comment above the table with both layouts, their Proton source, and why an all-zero body is the truthful answer. Keep the table's name. Do not touch the x86 null objects: like the UGC rows, the key matches only the served interface.

Run pnpm gen-vtables, then pnpm build-steam-bridge. Only steam_api_shim.c may change; the export set does not, so nothing from Task 2 moves.

Commit as fix(quick-261223-vkt). Then run the whole verification section below, with its lanes at the same time.
  </action>
  <verify>
    <automated>set -o pipefail; pnpm exec jest --selectProjects Meta --testPathPattern 'meta/__tests__/(callbackRegistryHost|gen_vtables)' 2>&1 | grep -vE '^[[:space:]]+✓' | tail -40</automated>
    <automated>pnpm gen-vtables >/dev/null && git diff --exit-code --stat -- native/steam-bridge/generated src-tauri/crates/gamelib-steambridge/src/shim_tables.rs</automated>
    <automated>test "$(LC_ALL=C grep -aoE 'return gl_stub_fail_call_result\((6002, 16u|6001, 88u), GL_STUB_CR_NO_ERESULT\);' native/steam-bridge/generated/steam_api_shim.c | wc -l | tr -d ' ')" = 2 # [HEAD=0 EXPECT==2 @f50629fa46]</automated>
    <automated>npx prettier --check meta/gen_vtables.ts meta/__tests__/gen_vtables.test.ts meta/__tests__/callbackRegistryHost.test.ts</automated>
  </verify>
  <done>
The harness case runs the real generated C and passes, the two v004 methods return a completed call, the UGC rows are unchanged, and regenerating leaves no diff. The harness .c file has no prettier parser, so it is not in the prettier check.
  </done>
</task>

</tasks>

<human_followup>
Not an executor task. Copy it into the SUMMARY as "human needed". **The todo stays open until this passes.**

Orchestrator, after merging to main:
1. In the checkout that will run the app, run `pnpm build-steam-bridge`. The DLL is gitignored, so the one built in
   the worktree does not travel with the merge. Then run `graphify update .` there.
2. In the todo, change `ready: code` to `ready: live-gate` and add a line saying the code landed. Do not move it to
   `completed/`.

Operator, live check of All Will Fall (2706020):
1. Restart `pnpm tauri:dev`, then launch the game from GameLib so the older shim in its folder is replaced.
2. Let it reach the menu, play for a minute, quit the game from its own menu, then reply "done".

Passes when all of these hold (In-Game status alone does not count):
- `gamelib.log` shows the bridge HELLO for 2706020;
- `Player.log` has no `EntryPointNotFoundException` and no exception from `SteamClient.Init`;
- the game keeps running past the point where it stopped on 2026-12-22.

The todo's own confidence was high that the export is missing and low that this is the whole reason the game stopped. A
new missing entry point, or a different stop, is a separate finding: record it, do not widen this plan.
</human_followup>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Windows game process to shim exports | an untrusted game resolves exports by name and calls vtable slots by position |
| GitHub (pinned Proton ref) to the manifest | authoring-time fetch of one source file that decides the slot order |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-vkt-01 | Tampering | isteamtimeline004 slot order and arity | high | mitigate | layout pinned as test literals from this plan's table; computeRetN equals stackBytes for all 18 methods; the fetch is limited to an allow-listed 40-hex ref |
| T-vkt-02 | Denial of service | DoesEventRecordingExist, DoesGamePhaseRecordingExist | medium | mitigate | Task 3 returns a completed call handle, proven by a host-run harness case, so an awaiting game never polls handle 0 |
| T-vkt-03 | Tampering | gl_stub_fail_call_result writing outside the result body | medium | mitigate | the bounds check is written so it cannot overflow with the no-m_eResult value; sizes come from Proton's C_ASSERTs; GetAPICallResult copies only on an exact id and size match |
| T-vkt-04 | Repudiation | golden values pasted from the code under test | medium | mitigate | every new pin value is recomputed by a script that reads the .def files and manifests and first reproduces the old recorded values |
| T-vkt-05 | Information disclosure | event titles and phase ids passed by the game | low | accept | the stubs ignore their arguments; only the interface, method name and slot are reported |
| T-vkt-06 | Repudiation | provenance of names and layout | low | mitigate | Proton ref in the manifest source, Facepunch commit in the commit body; no Valve header text (D-09) |
| T-vkt-SC | Tampering | npm/pip/cargo installs | high | mitigate | no new package; pnpm install runs with the frozen lockfile and zig is the already pinned download |
</threat_model>

<verification>
Run after the last commit. The three lanes are independent, so start them at the same time (background commands). The only
ordering rule is that `pnpm build-steam-bridge` has run once in this worktree before lane A.

- Lane A (about 45 s): `set -o pipefail; pnpm exec jest --selectProjects Meta --testPathPattern 'meta/__tests__/(gen_vtables|extractProtonInventory|callbackRegistryHost|shimAbiGate|buildSteamBridgeShims|wireExtendedCompile|networkingLocalHost|stringReturnRoundTrip|x64NonGoalSurvivor|x86ModernLookupWineHarness|x86CallbackWineHarness|bridgeCensus|gamelibSteambridgeCli)' 2>&1 | grep -vE '^[[:space:]]+✓' | tail -40`
  `x86CallbackWineHarness` prints `FAIL crash code=0xc0000005` in its log: that is its deliberate mutant run, not a failure.
- Lane B (about 80 s cold): `set -o pipefail; cargo test -q --manifest-path src-tauri/Cargo.toml -p gamelib-steambridge -p gamelib-steambridge-cli -p gamelib-steamlaunch --no-fail-fast 2>&1 | tail -40`
- Lane C: `pnpm exec tsc -p tsconfig.meta.json --noEmit && npx eslint meta/gen_vtables.ts meta/extractProtonInventory.ts meta/__tests__/gen_vtables.test.ts meta/__tests__/extractProtonInventory.test.ts meta/__tests__/callbackRegistryHost.test.ts` (0 errors; extractProtonInventory.ts has 2 warnings already)

Then, once: `git diff --stat "$(git merge-base HEAD main)"` lists only files named in this plan's frontmatter. Nothing under
`src/backend`, `.github` or another `meta/__tests__` file (Phase 99 is working there).

Do not launch the game.
</verification>

<success_criteria>
- `steam_api64.dll` exports `SteamAPI_SteamTimeline_v004` and all 18 v004 flat names, with every V001 name kept.
- The interface is a stub on x64 with ordinal 79, and its layout is pinned by a test.
- Both `SteamAPICall_t` methods complete at once with a zero result.
- Every pin in the pins table is updated and every suite in the verification section passes.
- The SUMMARY records: the stub decision and its reason; that 0 was unsafe for two methods and why; the extractor const fix;
  the human follow-up; and the deferred names below.

Deferred, measured missing from the shim for this game's Facepunch.Steamworks.Win64.dll but outside this task:
`SteamGameServer*` accessors, `SteamNetworkingConfigValue_t_*`, `SteamIPAddress_t_IsSet`, `servernetadr_t_*`,
`gameserveritem_t_*`, `SteamDatagramHostedAddress_*`, FakeUDPPort, and the `Matchmaking*Response` helpers. None is a client
interface accessor. Also deferred: serving V004 on x86, where the null object still answers 0 for the two call results.
</success_criteria>

<output>
Create `.planning/quick/261223-vkt-add-steamtimeline-v004-to-the-steam-brid/261223-vkt-SUMMARY.md` when done
</output>
