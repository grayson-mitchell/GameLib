# live-components-2026-11-28

A hand-recorded replay case (README section 6: a Tier 1 case written by hand after the TS oracle's deletion), not a
TS recording.

- Source: one unauthenticated `GET https://status.epicgames.com/api/v2/components.json`, fetched with curl at
  execution time of phase 91 plan 05 on 2026-11-28 (HTTP 200, `application/json; charset=utf-8`). The body is
  `body-1.json`, byte for byte; `exchanges.json` is the existing exchange layout (the same request headers the
  other cases pin).
- Purpose: the evidence todo `2026-11-25-epic-status-check-only-treats-the-literal-major-as-offline` asked for,
  for D-27. It shows the live endpoint's wording: a component carries `status` as one of the Statuspage words
  (here every one of the 92 components reads `operational`), never the literal `major`. It does not contain an
  outage, so the `major_outage` wording rests on the documented Statuspage enum (`operational`,
  `degraded_performance`, `partial_outage`, `major_outage`, `under_maintenance`), not on an observed outage.
- Used by `live_components_response_lists_the_three_services_and_answers_by_the_rule` in `tests/utils_pieces.rs`.
