---
created: 2026-12-12T00:00:00.000Z
title: "GOG version 1 setup passes the install language as /ProductId= to the support command (92-16 quirk, setup.ts:538)"
area: gog
files:
  - src-tauri/crates/gamelib-gog/src/setup.rs (the version 1 branch of collect_gog_setup_steps, the `/ProductId={language}` word)
  - src/backend/storeManagers/gog/setup.ts (:531-544)
  - src-tauri/crates/gamelib-gog/tests/golden_setup.rs (setup_version_1_runs_the_support_commands_of_the_install_language_and_neutral)
severity: minor
platform: windows
ready: blocked
---

## Problem

Found while porting `setup.ts` in plan 92-16 (D-13). For a version 1 gogdl manifest the TS runs each support command with
`/ProductId=${language}`, where `language` is the lower-cased install language (`english`), not a product id. The version 2
branches pass the product's id (`/ProductId=1313144493`). Galaxy's own call passes the product id, so this is very likely a
slip in Heroic's port of the old setup script.

92-16 ports it as written, because nothing recorded the version 1 branch (the oracle seeded a version 2 manifest) and what an
installer does with a wrong `/ProductId=` can only be seen by running one on Windows. The Rust test
`setup_version_1_runs_the_support_commands_of_the_install_language_and_neutral` pins the TS words, with a comment naming this
todo.

## Proposal

On the Windows machine (Phase 99's live check), install a version 1 GOG game (an older title: its gogdl manifest says
`"version": 1`) once with each form and see whether the support command's behaviour differs:

1. the TS form, `/ProductId=english`;
2. the product id of the game being set up, `/ProductId=<id>`.

If the installers behave the same, close this as a no-op and keep the port. If the second form is the one that works, change
the word in `setup.rs` and the expectation in the test, and record a `golden/install/deltas.json` key naming the version 1
cases (there is none recorded, so the key states the TS and Rust words).
