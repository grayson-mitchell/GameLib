---
phase: 100
review: 100-REVIEW.md
titles: json
findings:
  - id: CR-04
    severity: critical
    disposition: open
    title: "A sync chosen before the game starts or a move begins still runs, because the gate is never checked when the sync starts"
  - id: WR-16
    severity: warning
    disposition: open
    title: "Switching tabs drops every row's pending state, so an action still running can be started again"
  - id: WR-17
    severity: warning
    disposition: open
    title: "Impossible-state guard — the three switches add invoke-timeout branches that cannot run"
  - id: WR-18
    severity: warning
    disposition: open
    title: "Leaving the Install tab during an Optional content change leaves a stale list, and the next switch removes the DLC just added"
  - id: WR-19
    severity: warning
    disposition: open
    title: "A GOG saves folder picked by hand after a failed lookup is stored without a name and later replaced by the default"
  - id: WR-20
    severity: warning
    disposition: open
    title: "The settings dialog's Sync button runs while the game is running or being moved, and forced syncs there ask nothing"
  - id: IN-12
    severity: info
    disposition: open
    title: "`desired` is computed from the `info` snapshot taken at mount, and the update treats it as the complete set to keep"
  - id: IN-14
    severity: info
    disposition: open
    title: "The saves-folder lookup runs ungated from \"Open saves folder\" and the Auto-sync switch"
  - id: IN-15
    severity: info
    disposition: open
    title: "Auto-sync is saved as on before the folder lookup finishes"
  - id: IN-16
    severity: info
    disposition: open
    title: "A slow lookup can overwrite a saves folder the user chose while it ran"
  - id: IN-17
    severity: info
    disposition: open
    title: "Already-defended-elsewhere — `executeCloudSync` still looks up missing folders"
  - id: IN-18
    severity: info
    disposition: open
    title: "A rejected sync leaves the settings page's button stuck on \"Syncing\""
  - id: CR-03
    severity: critical
    disposition: fixed
    title: "Retry on a failed save sync ignores the sync gate, so a sync can run while the game is running or being moved"
  - id: WR-12
    severity: warning
    disposition: fixed
    title: "\"Open saves folder\" turns the sync failure's Retry into a button that does nothing"
  - id: WR-13
    severity: warning
    disposition: fixed
    title: "\"Open saves folder\" shows nothing while it looks the folder up, and each extra click opens the folder again"
  - id: WR-14
    severity: warning
    disposition: fixed
    title: "A lookup that errors is recorded as \"no saves folder\", which can lock Auto-sync on and make its Retry switch it off"
  - id: WR-15
    severity: warning
    disposition: fixed
    title: "Removing the Steam shortcut shows success even when the backend could not remove it"
  - id: WR-09
    severity: warning
    disposition: fixed
    title: "Opt-in DLC switches ignore `installActionGates`, so they stay live during a move, verify, uninstall, folder change, sync, launch, and while the game is running"
  - id: WR-10
    severity: warning
    disposition: fixed
    title: "A failed or unavailable re-read replaces `info` with `null`, which removes the whole group together with the failure message it just set"
  - id: WR-11
    severity: warning
    disposition: fixed
    title: "Pending/failure handling is hand-rolled instead of `useRowAction` / `reportRowActionFailure`; an unguarded `logError` in a catch can leave every row stuck busy"
  - id: IN-13
    severity: info
    disposition: fixed
    title: "Test coverage for the new rows skips the cases that carry the findings above"
  - id: WR-06
    severity: warning
    disposition: open
    title: "A real Move rejection leaves the game stuck on \"moving\", and the new `!is.moving` suppression then hides the failure"
  - id: WR-07
    severity: warning
    disposition: open
    title: "The move-timeout hand-off (`isInvokeTimeout`, `stillRunning`, `release`) cannot fire in the shipped stack"
  - id: WR-08
    severity: warning
    disposition: open
    title: "The two danger-zone buttons do not gate each other, and Remove all copies emits no status"
  - id: IN-07
    severity: info
    disposition: open
    title: "The hook's docblock is detached by the new helper's docblock"
  - id: IN-08
    severity: info
    disposition: open
    title: "Move and Set-folder Retry skip the confirmation that the danger-zone Retry keeps"
  - id: IN-09
    severity: info
    disposition: open
    title: "New list entries are admitted \"on shape\", against the list's own stated rule, and `changeInstallPath` has no recovery if it wedges"
  - id: IN-10
    severity: info
    disposition: open
    title: "`UninstallModal`'s fallback catch calls `window.api.logError` unguarded, and has no behavioural test"
  - id: IN-11
    severity: info
    disposition: open
    title: "Failure-clearing covers only the Location row"
  - id: CR-01
    severity: critical
    disposition: fixed
    title: "Verify, Update and What's new vanish for any installed game with no `install.version`"
  - id: CR-02
    severity: critical
    disposition: fixed
    title: "A Move that runs longer than 60 s is shown as \"Move failed\", and the Retry link can start a second move"
  - id: WR-01
    severity: warning
    disposition: open
    title: "The \"Edit details\" button sits on top of the 32-bit macOS badge"
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "Installed third-party-managed games lose \"Browse Files\""
  - id: WR-03
    severity: warning
    disposition: open
    title: "The long-action guard's header and the CloudSavesSync failure path point at a deleted behavioural test"
  - id: WR-04
    severity: warning
    disposition: fixed
    title: "Row failure state is sticky, and a second simultaneous failure is hidden"
  - id: WR-05
    severity: warning
    disposition: fixed
    title: "Danger-zone confirms have no failure path (unhandled rejections)"
  - id: IN-01
    severity: info
    disposition: open
    title: "`StoreBadgeLink` interpolates the store URL into the query string unencoded"
  - id: IN-02
    severity: info
    disposition: open
    title: "`ProtonDbLink` dropped the `gamesdb.steamID` fallback"
  - id: IN-03
    severity: info
    disposition: open
    title: "Stale comments and naming left over from the plan-by-plan rollout"
  - id: IN-04
    severity: info
    disposition: open
    title: "Two `useTranslation()` results with the same namespace in `EosOverlaySetting`"
  - id: IN-05
    severity: info
    disposition: open
    title: "Accessibility details"
  - id: IN-06
    severity: info
    disposition: open
    title: "The footer play-time suffix appears for states that are not idle in practice"
open: 28
total: 42
recorded: 2026-12-29T04:18:02.412Z
---

# Phase 100: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| CR-04 | critical | open | - |
| WR-16 | warning | open | - |
| WR-17 | warning | open | - |
| WR-18 | warning | open | - |
| WR-19 | warning | open | - |
| WR-20 | warning | open | - |
| IN-12 | info | open | - |
| IN-14 | info | open | - |
| IN-15 | info | open | - |
| IN-16 | info | open | - |
| IN-17 | info | open | - |
| IN-18 | info | open | - |
| CR-03 | critical | fixed | 100-22-SUMMARY.md (not in the current review) |
| WR-12 | warning | fixed | 100-22-SUMMARY.md (not in the current review) |
| WR-13 | warning | fixed | 100-22-SUMMARY.md (not in the current review) |
| WR-14 | warning | fixed | 100-22-SUMMARY.md and 100-24-SUMMARY.md (not in the current review) |
| WR-15 | warning | fixed | 100-23-SUMMARY.md (not in the current review) |
| WR-09 | warning | fixed | 100-25-SUMMARY.md (not in the current review) |
| WR-10 | warning | fixed | 100-25-SUMMARY.md (not in the current review) |
| WR-11 | warning | fixed | 100-25-SUMMARY.md (not in the current review) |
| IN-13 | info | fixed | 100-25-SUMMARY.md (not in the current review) |
| WR-06 | warning | open | - (not in the current review) |
| WR-07 | warning | open | - (not in the current review) |
| WR-08 | warning | open | - (not in the current review) |
| IN-07 | info | open | - (not in the current review) |
| IN-08 | info | open | - (not in the current review) |
| IN-09 | info | open | - (not in the current review) |
| IN-10 | info | open | - (not in the current review) |
| IN-11 | info | open | - (not in the current review) |
| CR-01 | critical | fixed | 100-12-SUMMARY.md (not in the current review) |
| CR-02 | critical | fixed | 100-11-SUMMARY.md and 100-13-SUMMARY.md (not in the current review) |
| WR-01 | warning | open | - (not in the current review) |
| WR-02 | warning | fixed | 100-13-SUMMARY.md (not in the current review) |
| WR-03 | warning | open | - (not in the current review) |
| WR-04 | warning | fixed | 100-13-SUMMARY.md (not in the current review) |
| WR-05 | warning | fixed | 100-14-SUMMARY.md (not in the current review) |
| IN-01 | info | open | - (not in the current review) |
| IN-02 | info | open | - (not in the current review) |
| IN-03 | info | open | - (not in the current review) |
| IN-04 | info | open | - (not in the current review) |
| IN-05 | info | open | - (not in the current review) |
| IN-06 | info | open | - (not in the current review) |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
