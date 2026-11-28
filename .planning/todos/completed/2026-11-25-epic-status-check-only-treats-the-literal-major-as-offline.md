---
created: 2026-11-25T14:00:00.000Z
title: "The Epic status check treats only the literal status \"major\" as offline, but the status page reports \"major_outage\""
area: launch
files:
  - src/backend/utils/epicServiceStatus.ts:61 (checkEpicServiceOffline compares indicator === 'major')
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/expected/epic-epic-games-store-status-major-outage/result.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/expected/epic-epic-games-store-status-major/result.json
severity: medium
platform: any
ready: code
---

## Problem

Recorded by the 88.1-02 `epic_status` golden (D-20: kept as recorded, not fixed there).
`checkEpicServiceOffline` returns true only when the component's `status` is exactly `"major"`. The
Statuspage components endpoint (`status.epicgames.com/api/v2/components.json`) names its states
`operational`, `degraded_performance`, `partial_outage`, `major_outage` and `under_maintenance`, so a real
major outage (`major_outage`) never counts as offline: the launch goes online and the notification
"Epic Games Store offline" is never shown. The unit tests pass `status: 'major'`, which the live endpoint
does not send, so the check only ever fires for a value no real response carries.

## Solution

Not part of the port. After the Rust status check replays the golden, decide the rule (`major_outage`, and
whether `partial_outage` counts) in the Rust check and the golden together, in one deliberate change
recorded in `deltas.json`. Check a recorded live response first: the endpoint's current wording is the
evidence, not this note.

## Resolution

Fixed 2026-11-28 by phase 91 plan 05 (D-27).
The Rust check now answers offline, with the same notification the TS showed for `major`, when the asked service's
component status is `major_outage`. `decide` in `src-tauri/crates/gamelib-launch/src/prepare/epic.rs` matches
`major_outage` and the literal `major`; the literal stays so no recorded case changes its answer. `partial_outage`,
`degraded_performance` and `under_maintenance` stay online (a partial outage or degraded service still launches online),
decided on the documented Statuspage enum, which the live response below is consistent with.

The change is the delta `epic-status-major-outage-is-offline` in `golden/epic_status/deltas.json`. The replay in
`tests/utils_pieces.rs` (the Epic status replay lives there, not in `golden_launch.rs`) applies it to exactly the three
`*-status-major_outage` cases, expects offline true and the notification the golden recorded for the sibling `*-status-major`
case, and edits no TS-recorded expected file. The unit test `only_major_and_major_outage_are_offline_and_notify` walks every
status the golden holds.

Live evidence: `src-tauri/crates/gamelib-launch/tests/fixtures/recorded/epic_status/live-components-2026-11-28/` is one live
`components.json` response fetched 2026-11-28 (its `NOTE.md` names the source). It lists `Epic Games Store`, `Fortnite` and
`Rocket League`, all `operational`, and every one of its 92 components uses a documented Statuspage word and never the literal
`major`. It holds no outage, so the `major_outage` wording rests on the documented enum, not on an observed outage; the test
`live_components_response_lists_the_three_services_and_answers_by_the_rule` pins the three services and the answer.

The TS file this todo's `files:` names, `src/backend/utils/epicServiceStatus.ts`, was ported to the Rust file above and deleted
in 88.1-17. No follow-ups filed.
