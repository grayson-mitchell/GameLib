---
created: 2026-11-25T00:00:00.000Z
title: "fetchRemoteKnownFixes refuses any app name that starts with two dots, not only a traversing one"
area: backend
severity: minor
platform: any
ready: code
files:
  - src/backend/knownFixesFetcher.ts
  - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/fetcher/expected/rule-unsafe-app-names-write-and-ask-nothing/result.json
---

## Problem

The fetcher's containment check is `rel.startsWith('..')` on the path of the destination relative to the fixes
folder. That is meant to catch a destination outside the folder, but it also matches a file name inside it whose
first two characters are dots: an app name `..dots` gives the destination `..dots-gog.json`, which is inside the
folder and harmless, and is refused with "Refusing known-fixes fetch for unsafe app name".

## Why it is minor

No store id starts with two dots (Steam and GOG ids are numeric, Epic and Amazon ids are alphanumeric), so nothing
real is refused. It is a latent trap for a second caller, and the check reads more strictly than it needs to.

## Recorded, not fixed (D-20)

Phase 88 plan 07 records the behaviour in the golden
`fetcher/expected/rule-unsafe-app-names-write-and-ask-nothing` (five names: `../escape`, `..`, `a/b`, `/abs`,
`..dots`, each refused with no request and no file). The Rust fetcher (88-11) reproduces it as recorded. A fix
would compare path segments (`rel.split(sep)[0] === '..'`) and change the golden in the same commit as its reason.

## Resolution (2026-11-29)

Closed by quick 261129-cn2 (commit 3ce3d0776).

- The TS file the todo names was deleted in 88-16. The fix is in its Rust replacement, `remote.rs` `contained_dest`,
  which now accepts exactly one `Component::Normal` entry inside the fixes folder. That compares segments, as the todo
  proposed.
- The todo named `..dots`. The same rule also admits `..`, because its file is `..-gog.json`, which is equally inside
  the folder. The store suffix means the file name is never a bare `..` segment.
- The golden: both steps moved from `rule-unsafe-app-names-write-and-ask-nothing` (now `../escape`, `a/b`, `/abs`) to
  the new hand-authored `rule-app-name-starting-with-two-dots-is-allowed`. Both moves are explained in `deltas.json`,
  and the fetcher floor went from 38 to 39.
- The new guard `every_fetcher_golden_agrees_with_its_own_files` runs on every leg and checks each case's cases.json,
  result.json, requests.json, tree.json, events.json and recorded exchanges against each other. Mutation: deleting the
  last entry of the new case's tree.json failed it with
  `rule-app-name-starting-with-two-dots-is-allowed: tree differs from the last step's treeAfter`.
- RED at HEAD: the edited unit test `the_destination_must_be_one_plain_entry_inside_the_folder` failed on
  `..dots-gog.json` (`left: None`, `right: Some("/data/fixes/..dots-gog.json")`). It is green now.
- Run on this Windows host: the whole gamelib-knownfix and gamelib-knownfix-cli crates (12 ok lines, 0 failed),
  rustfmt and clippy on the CI-pinned 1.99.1 (0 warnings). The 39-case unix replay `every_fetcher_golden_replays`
  does not run on Windows. It is owed to the macos-latest and ubuntu-latest legs of `rust-test.yml` and was not
  observed here.
- The consequence left open. The fetcher now writes `..dots-gog.json`, but the readers still refuse to read it. No
  real store id starts with two dots, so nothing live changes. This is filed as
  `2026-11-29-known-fix-readers-refuse-a-file-name-that-merely-starts-with-two-dots.md`.
