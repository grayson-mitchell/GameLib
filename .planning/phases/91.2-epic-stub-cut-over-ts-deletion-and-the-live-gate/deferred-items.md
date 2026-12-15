# 91.2 deferred items (out of scope for the plan that found them)

## Found during 91.2-32 (2026-12-11)

- `pnpm backend-di-ceilings` fails on main, not from 91.2-32: `FAIL: new violation:
  src/backend/storeManagers/steam/bridge/__tests__/bridgeSessionEnd.test.ts has 3 (jestMock) and no baseline entry`.
  The file came in with quick task 261211-9uv (`2d4b4290af`, `937291a3d3`), committed by another session. 91.2-32 touches
  no file the check counts. Owner: that quick task (baseline the entry or drop the `jest.mock` calls).
- `cargo test -p gamelib-legendary --test golden_classify` fails on main, not from 91.2-32:
  `classify--launch-list-network-down: list-network-down: source is "real", golden says synthetic`. Commit `81c7cd1281`
  (91.2-26, item 5) re-recorded `tests/fixtures/transcripts/list-network-down/{chunks,meta}.json` as `source: real`, but
  the goldens that replay it still say synthetic: `golden/classify/classify--launch-list-network-down.json`,
  `classify--status-list-network-down.json` and
  `golden/library_runner/library_runner--refresh--list-network-down-synthetic-logs-and-still-reloads.json`. CI on the
  rebuild will go red on this until the goldens follow the transcript. Owner: 91.2-26.
