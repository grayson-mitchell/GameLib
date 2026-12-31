# Quick 261230-vn4: Steam Cloud for bridged games

Todo: `2026-12-30-bridged-games-have-no-steam-cloud.md`. Evidence: `.planning/spikes/099-steam-cloud-launch-download/README.md`.

## Locked decisions

- D-01 (user): no cloud read or write unless this play session's download finished first.
- D-02 (user): on a failed download or a conflict the game still starts, cloud is reported off, and GameLib shows a notice.
- D-03: GameLib never resolves a conflict and never calls an upload. Steam's own exit sync uploads.
- D-04: the gate fails closed. The helper serves cloud calls only when spawned with `--cloud ready`; anything else is off.
- D-05: the sync runs where the other-session guard runs: before a real-AppID helper spawn that does not reuse a live
  entry. A reused entry is the same Steam play session and keeps the gate it was spawned with.
- D-06: `SynchronizeApp` is called with type 1 (Down) and flags 0 only. Never flag 2, never type 2.
- D-07: Auto-Cloud is out of scope.

## Contract between the two plans

`steam-bridge-helper --steam-cloud-sync <appId> --wait <seconds 1..60>` prints exactly one JSON line on stdout:

| Line | Exit |
|---|---|
| `{"result":"ok","ready":1,"reason":"synced","hasCloud":0\|1,"state":N,"waitMs":N}` | 0 |
| `{"result":"ok","ready":0,"reason":R,"hasCloud":0\|1,"state":N,"waitMs":N}` | 0 |
| `{"result":"unavailable","reason":"..."}` | 2 |
| `{"result":"usage","error":"..."}` | 64 |

`R` is one of `cloud-disabled` (the user's own Steam switch, for the account or the app), `conflict`, `not-synced`,
`refused` (SynchronizeApp returned false), `timeout`.

`ready` is 1 only when, after the sync stopped running: `HaveLatestFilesLocally` is 1, `GetConflictingFileTimestamps` is
0, and `GetRemoteStorageSyncState` is 2, or 5 (only local changes waiting to upload, so nothing newer is in the cloud).

The long-lived helper takes `--cloud ready`. Absent or any other value means off.
