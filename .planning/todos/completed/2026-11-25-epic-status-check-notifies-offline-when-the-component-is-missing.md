---
created: 2026-11-25T14:00:00.000Z
title: "The Epic status check shows an \"offline\" notification when the service component is merely missing, then reports online"
area: launch
files:
  - src/backend/utils/epicServiceStatus.ts:69 (the loop ends, deps.notify() runs, false is returned)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/expected/epic-fortnite-component-absent/events.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/expected/epic-epic-games-store-components-empty/events.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.1-02 `epic_status` golden (D-20: kept as recorded, not fixed there).
When the components list has no entry named for the asked type (an empty list, a renamed component, a
list of other services), `checkEpicServiceOffline` calls `notify()` and returns false. The notification
reads "<type> offline" and the launch goes ahead online, so the user is told a service is down while the
launcher behaves as if it is up. The unit test pins the notify-and-false pair on purpose ("notifies and
returns false when the component is absent"), so it may be intended as "status unknown, warn".

## Solution

Not part of the port. After the Rust check replays the golden, decide whether an absent component should
warn at all, and with what wording, in one deliberate change recorded in `deltas.json`.

## Resolution (first machine, quick 261128)

Fixed 2026-11-28 by quick 261128-twz (RED `8f07d1f98`, GREEN `c5179c813`).
An absent component is now an unknown status, not an outage. `check_epic_service_offline` in
`src-tauri/crates/gamelib-launch/src/prepare/epic.rs` answers `Check { offline: false, callback: Some(Callback::Unlisted) }`
for a components list with no entry named for the asked service, an empty list, and a `components` string.
`epic_service_offline` routes the new `Callback::Unlisted` to one fixed-text warn line and shows no notification:
`Epic status page does not list <service>, treating it as online for this launch/install check` (`<service>` is the
constant `EpicService::name()`, never a URL or response text). The answer stays online. A listed `major` still notifies
and goes offline, and the sibling literal-`major` todo stays pending.

The TS file this todo's `files:` names, `src/backend/utils/epicServiceStatus.ts`, was ported to
`src-tauri/crates/gamelib-launch/src/prepare/epic.rs` and deleted in 88.1-17.

The change is the delta `epic-status-unlisted-service-is-unknown` in `golden/epic_status/deltas.json`. The replay in
`tests/utils_pieces.rs` applies it to exactly five cases (printed as `unlisted 5`): the four `isOffline` cases
`epic-epic-games-store-component-absent`, `epic-epic-games-store-components-empty`, `epic-fortnite-component-absent` and
`epic-rocket-league-component-absent`, and the `check` case
`epicServiceStatus--checkepicserviceoffline-notifies-and-returns-false-when-the-component-is-absent`. It applies only where
the golden's notify-and-online signature and the recorded components list (the service is not listed) agree, and a case
where only one holds fails. No recorded golden was re-recorded or edited.

`epic-epic-games-store-component-entry-without-name` was not an absent case: its nameless entry is skipped, then
`Epic Games Store` is found with status `major`, so it still notifies and answers offline. No prepare_launch case reaches
the unlisted path (its only `epicStatusExchange` values are `network-enotfound`, `status-major` and `status-operational`),
so `tests/golden_launch.rs` and `golden/prepare_launch/deltas.json` are unchanged.

Tests: the renamed unit test `a_service_the_page_does_not_list_is_unknown_and_answers_online` (other services only, an
empty list, a components string, and another service listed as `major` asked for Fortnite) and
`every_golden_epic_status_case_replays` with both deltas documented and used.

No follow-ups filed.

## Resolution (second machine, quick 261129)

**Cause.** When the components list named no component for the asked service, `check_epic_service_offline` showed the
`<service> offline` notification and then answered online, so the user was told a service was down while the launcher
behaved as if it was up.

**Change.** The absent case answers online with the new `Callback::Absent`: no notification, and one fixed app-log
warning, `The Epic status page does not list <service>, treating it as online` (`<service>` is one of the three fixed
names; no URL, nothing from the response). A warning and not a notification because an absent component most likely
means the page was reorganised and the check can no longer see the service.

**Golden.** `golden/epic_status/deltas.json` records `epic-status-absent-component-warns`. The 5 cases (4 `isOffline`:
`epic-epic-games-store-component-absent`, `epic-fortnite-component-absent`, `epic-rocket-league-component-absent` and
`epic-epic-games-store-components-empty`; 1 `check`: `...notifies-and-returns-false-when-the-component-is-absent`) stay
byte-identical, and the replay compares no notification plus the warning (callback `absent` in place of `notify`).

**TS side.** The `files:` path `src/backend/utils/epicServiceStatus.ts` was deleted with its oracle in 88.1-17
(`e250a0ec5`), so nothing on the TS side changes.

**Verified.** On the Windows host (commit `c5457cf56`): lib `prepare::epic` 8 passed, lib 160 passed, `utils_pieces` 7
passed, `golden_launch` 4 passed, clippy `-D warnings` and `cargo fmt --check` clean, recorded fixtures byte-identical
to `34ea0ec81`. The cfg(unix) prepare_launch replay was not run here: its Epic inputs are pinned unchanged by
`the_epic_status_deltas_name_exactly_the_cases_they_change`, and its run is owed to CI's `ubuntu-latest` and
`macos-latest` legs of `rust-test.yml`.

## Merge of the two fixes (2026-11-30)

Both machines closed this separately. The code is quick 261129-21o's (`Callback::Absent`, delta `epic-status-absent-component-warns`). The 261128-twz delta and its `unlisted` replay were dropped.
