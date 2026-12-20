---
phase: quick-261220-gsn
plan: 01
subsystem: gog
tags: [gog, i18n, locale]
key-files:
  created:
    - src-tauri/crates/gamelib-gog/tests/product_locale.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/library/reads.rs
    - src-tauri/crates/gamelib-gog/src/library/install_info.rs
    - src-tauri/crates/gamelib-gog/Cargo.toml
    - src-tauri/Cargo.lock
decisions:
  - 'The locale conversion sits at the GOG call (reads::gog_locale), not in the i18n catalog, which other readers use as the directory name'
actuals:
  tasks: 2
  commits: 2
  files: 5
status: complete
completed: 2026-12-20
---

# Quick 261220-gsn: GOG product API locale spelling Summary

The GOG product API is now sent `pt-BR`, `zh-Hans`, `zh-Hant` and `nb-NO` instead of the underscore catalog names; English still sends `en`.

## Commits

| Hash | Message |
|------|---------|
| e8fb8a6032 | test(quick-261220-gsn): pin the GOG product API locale in a non-English UI |
| 3f78a03bce | fix(quick-261220-gsn): send the GOG product API the locale as GOG spells it |

## What changed

- `reads::gog_locale` (new, `pub(crate)`) converts the UI language to GOG's spelling; `product_api` and `install_info::ui_languages` both use it.
- `tests/product_locale.rs` pins the request URL for pt_BR, zh_Hans, zh_Hant, nb_NO and English, and `ui_languages` for pt_BR and English.
- `gamelib-i18n` added as a dev-dependency only.

## Test results

- RED: before the fix the pt_BR row failed with `?locale=pt_BR&expand=changelog`; the English test passed.
- GREEN: `cargo test -p gamelib-gog` 532 passed, 0 failed. No golden or fixture changed.
- `cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings` and `cargo fmt --check -p gamelib-gog` clean.
- `CARGO_TARGET_DIR` was `/Users/graysonmitchell/Projects/GameLib-batch-target` (the batch brief overrides the plan's gate target).

## Deviations from Plan

None. No live check against api.gog.com was run; the URL is pinned over a capturing transport.

## Left for the orchestrator

The todo `.planning/todos/pending/2026-12-20-gog-product-api-locale-uses-underscore.md` was not moved.

## Self-Check: PASSED

`tests/product_locale.rs` exists and both commits are in `HEAD`.
