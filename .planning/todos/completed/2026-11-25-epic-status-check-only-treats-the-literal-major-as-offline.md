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

## Resolution (quick 261129-21o, 2026-11-29)

**Cause.** `decide` counted a component as offline only when its status was the literal `major`, the page-level
`status.indicator` word of `/api/v2/status.json`. The components endpoint never sends it, so a real outage
(`major_outage`) answered online and the "Epic Games Store offline" notification never showed. A capture of
`https://status.epicgames.com/api/v2/components.json` on 2026-11-29 returned 92 components, all `operational`, with
`Epic Games Store`, `Fortnite` and `Rocket League` each a top-level group (`group: true`, `group_id: null`). The
endpoint's API page lists the component statuses as operational, degraded_performance, partial_outage or major_outage.

**Change.** `OFFLINE_STATUSES` holds `major_outage` and the recorded `major`, and `decide` tests membership.
`partial_outage`, `degraded_performance` and `under_maintenance` stay online: every consumer of a true answer refuses an
install, update or import with the "major outage" dialog, skips the Epic library refresh, or forces `--offline`, and
none of that is what a partial outage is. `major` is kept because the recorded goldens drive the offline branch with it
(19 cases, 13 of them in the cfg(unix) prepare_launch replay).

**Golden.** `golden/epic_status/deltas.json` records `epic-status-major-outage-is-offline`. The 3 cases
`epic-epic-games-store-status-major_outage`, `epic-fortnite-status-major_outage` and
`epic-rocket-league-status-major_outage` stay byte-identical, and the replay compares `true` plus one notification in
place of their recorded `false`. Unmeasured: whether a group's `status` follows its worst child (every component was
operational at capture); the match is unchanged.

**TS side.** The `files:` path `src/backend/utils/epicServiceStatus.ts` was deleted with its oracle in 88.1-17
(`e250a0ec5`), so nothing on the TS side changes.

**Verified.** On the Windows host (commit `acda15d1d`, then `c5457cf56`): lib `prepare::epic` 8 passed, lib 160 passed,
`utils_pieces` 7 passed, `golden_launch` 4 passed, clippy `-D warnings` and `cargo fmt --check` clean, recorded fixtures
byte-identical to `34ea0ec81`. The cfg(unix) prepare_launch replay was not run here: its Epic inputs (64 non-null, none
taking a delta) are pinned unchanged by `the_epic_status_deltas_name_exactly_the_cases_they_change`, and its run is owed
to CI's `ubuntu-latest` and `macos-latest` legs of `rust-test.yml`.
