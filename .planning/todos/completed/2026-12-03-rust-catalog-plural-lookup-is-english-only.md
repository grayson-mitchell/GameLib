---
created: 2026-12-03T09:57:00.000Z
title: "Rust plural lookup for the stall copy is English-only: pl, ru, cs and ar never get their _few, _many, _two or _zero forms"
area: i18n
files:
  - src-tauri/crates/gamelib-steaminstall/src/errors.rs (render, plural_suffix)
  - src-tauri/crates/gamelib-i18n/src/lib.rs (Catalog::t has no plural support)
  - public/locales/pl/gamelib.json (box.error.install.stalled_few, stalled_many)
severity: minor
platform: any
ready: code
resolved: 2026-12-29
resolution: "Already fixed by plan 93-03 (b290799c79, 7ec9be59ed, 2599493078): gamelib-i18n has Catalog::t_count with integer CLDR categories for every shipped locale, and errors.rs calls it. Checked 2026-12-29: categories match Intl.PluralRules for counts 0 to 30 in pl, ru, cs and ar, and the fixture is fresh."
---

## Problem

The stall copy (`gamelib:box.error.install.stalled`) is a plural lookup. The TS `i18next.t` picks the plural
category with `Intl.PluralRules` for the active language, so Polish "2 minuty" reads `stalled_few`. `gamelib_i18n`
has no plural support, so `errors.rs` (90.1-11) picks the suffix with the English rule: `_one` for exactly 1 and
`_other` for every other count. In pl, ru, cs and ar (which carry `_few`, `_many`, `_two` or `_zero`), a stall of 2
to 4 minutes, or any count in their `_many` class, reads the `_other` sentence. That is still the right copy in the
right language, but the noun form is wrong for those counts.

This is a gap in the Rust port, not a recorded TS quirk: the TS rendering was correct.

## Fix

Add CLDR cardinal plural categories to `gamelib-i18n` (a `Catalog::t_count` or a plural-aware `t` keyed on the
resolved language), then have `errors.rs` call it. A small table covering the shipped locales is enough; check it
against `Intl.PluralRules` output for counts 0 to 30.
