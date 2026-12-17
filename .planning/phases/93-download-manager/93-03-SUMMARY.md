---
phase: 93-download-manager
plan: 03
subsystem: i18n
tags: [rust, i18next, cldr, plurals, golden]

requires:
  - phase: 80-steam-polls
    provides: gamelib-i18n Catalog and the i18next golden generator
provides:
  - "gamelib_i18n::plural::plural_category(language, count) for all 49 locale directories"
  - "Catalog::t_count(key, default, count, params), i18next v4 plural lookup"
  - "plural.json golden from real i18next, with a freshness test"
  - "gamelib-steaminstall stall copy in the catalog language's plural form"
affects: [93-download-manager]

actuals:
  tokens: 102000
  tasks: 3
  commits: 3

plan_head_before: 4060a94edbaf9a885a83553dc5deef04557aa956
plan_head_after: 2599493078f9e6ad162abe27485895b2605cc097
commits: 3

tech-stack:
  added: []
  patterns:
    - "Plural rules are ported as integer-only Rust and pinned against Intl.PluralRules by a generated golden"

key-files:
  created:
    - src-tauri/crates/gamelib-i18n/src/plural.rs
    - src-tauri/crates/gamelib-i18n/tests/plural.rs
    - src-tauri/crates/gamelib-i18n/tests/fixtures/plural.json
  modified:
    - src-tauri/crates/gamelib-i18n/src/lib.rs
    - meta/genI18nGolden.ts
    - src/backend/__tests__/i18nGolden.test.ts
    - src-tauri/crates/gamelib-steaminstall/src/errors.rs

key-decisions:
  - "t_count tries <key>_zero first at count 0 in every language, because i18next 22.5.1 does"
  - "Category rows cover all 49 locale directories; rendered rows cover the 43 offered languages, since the other 6 resolve to en"

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: "plural_category equals Intl.PluralRules for all 49 locale directories over 0-30, 100-111, 1000, 1001, 1000000"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-i18n/tests/plural.rs#every_category_matches_intl_plural_rules"
        status: pass
    human_judgment: false
  - id: D2
    description: "Catalog::t_count renders the stall key like real i18next in every offered language, including the _zero and defaultValue_<category> paths"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-i18n/tests/plural.rs#every_rendered_row_matches_i18next"
        status: pass
    human_judgment: false
  - id: D3
    description: "The plural golden fails jest when stale"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/i18nGolden.test.ts#plural.json is fresh"
        status: pass
    human_judgment: false
  - id: D4
    description: "gamelib-steaminstall renders the stall copy with the catalog language's plural form"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steaminstall/src/errors.rs#the_stall_plural_is_the_catalog_language_s"
        status: pass
    human_judgment: false

duration: 6min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 03: i18next-equal plurals in Rust Summary

**Integer CLDR plural rules and `Catalog::t_count` in `gamelib-i18n`, proven against a golden from real i18next 22.5.1, with the Steam stall copy moved off its English-only suffix**

## Performance

- **Duration:** about 6 min
- **Completed:** 2026-12-17
- **Tasks:** 3
- **Files modified:** 7

## Accomplishments

- `plural_category` answers the same category as `Intl.PluralRules` for all 49 locale directories over the 46-count set.
- `t_count` renders like i18next for the stall key at counts 0, 1, 2, 5, 8 and 21 in all 43 offered languages, and for a key in no catalogue (the `defaultValue_<category>` path).
- The Steam stall reason in Polish at 8 minutes rendered the `_other` text ("8 minuty"); it now renders `_many` ("8 minut"). The test was seen failing before the fix.

## Task Commits

1. **Task 1: Tracer, en and pl end to end** - `b290799c79` (feat)
2. **Task 2: every shipped language** - `7ec9be59ed` (feat)
3. **Task 3: gamelib-steaminstall drops its English-only suffix** - `2599493078` (fix)

## Decisions Made

- i18next 22.5.1 tries `<key>_zero` before `<key>_<category>` at count 0 in any language, and reads `defaultValue_<category>` with the resolved language's category. `t_count` does both.
- `t_count` escapes interpolated values like `t`. No unescaped counting variant was added; nothing needs one yet.

## Deviations from Plan

None in the code. The `<verify>` commands were run against the worktree's own cargo target dir instead of `../GameLib-gate-target`, as the dispatch brief directs for parallel worktrees.

## Issues Encountered

None. `plural.json` pins the ICU data of the Node that generated it (v22.23.4). A CI Node with newer CLDR data could turn the freshness test red without a code change.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- A later plan that renders the download manager's stall reason in Rust calls `Catalog::t_count("gamelib:box.error.install.stalled", default, count, params)` with `defaultValue_one` in `params`.

## Self-Check: PASSED

- All created files exist; commits `b290799c79`, `7ec9be59ed`, `2599493078` are ancestors of HEAD.
- `cargo test -p gamelib-i18n` and `-p gamelib-steaminstall` pass, `cargo fmt --check` clean, `i18nGolden.test.ts` 3/3, scoped prettier clean.
