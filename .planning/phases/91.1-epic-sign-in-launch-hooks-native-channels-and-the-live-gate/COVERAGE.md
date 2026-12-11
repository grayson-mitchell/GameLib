# API Coverage — Epic Games via the bundled legendary 0.21.0 binary (91.1 rows)

> Full coverage by default. Opt-outs are explicit, reasoned decisions.

Scope: STO-01 is a parity port ("work as before"). 91.1 owns the rows of Phase 91's matrix
(`.planning/phases/91-epic-legendary-runner/COVERAGE.md`) whose reason column named 91.1: sign-in and sign-out, the
launch hooks, the native channels for Epic's state reads, and the EOS overlay and game-override channels. 91.2 owns
the TS cut-over of the generic runner-keyed channels, the TS deletion and the live gate (D-09 split of D-21). Each row
below is re-decided from full coverage rather than copied from 91. An INTEGRATE row names the 91.1 plan that lands
it; an OPT-OUT carries a one-line reason. Rows 91 already landed (library refresh, install, update, repair, import,
move, the 91-17 EOS overlay ops) are not repeated: only the channel or hook half that moved to 91.1 is.

| capability | decision | reason |
|---|---|---|
| auth --code | INTEGRATE | 91.1-10 (Rust sign-in against the 91.1-04 goldens, D-11); wired from the app in 91.1-12; the live transcript stays owed to the 91.2 live gate (D-08) |
| auth --delete | INTEGRATE | 91.1-09 (sign-out wipe, D-10, driving the hoisted login window of 91.1-02); wired in 91.1-12 |
| cleanup | INTEGRATE | 91.1-09 (the sign-out sequence runs it after `auth --delete`, D-10) |
| cleanup --keep-manifests | OPT-OUT | not used by the TypeScript being ported; the sign-out sequence runs plain cleanup |
| status --json (session probe) | INTEGRATE | 91.1-10 (`auth::probe`, classified exactly as `classifyLegendaryStatus` did); the boot probe is wired in 91.1-12 |
| launch (game run, the flags listed in 91's matrix) | INTEGRATE | 91.1-11 (composition and setup hook against the 91.1-05 goldens, D-16); routed from the launch funnel in 91.1-16 |
| uninstall -y --keep-files (force uninstall hook) | INTEGRATE | 91.1-16 (the `force_uninstall` hook of the routed `ManagerHooks`, with its error-reporting quirk fix) |
| sync-saves (the flags listed in 91's matrix) | INTEGRATE | 91.1-16 (the `sync_saves` hook, `syncSaves.arg` narrowed to a closed enum), 91.1-23 (its rustInvoke channel); the staleness of the default save path is 91.1-19 |
| egl-sync (the flags listed in 91's matrix) | INTEGRATE | 91.1-21 (the native `egsSync` channel on the `legendary` slice, D-22) |
| GET heroic.legendary.gl/v1/version.json (game overrides) | INTEGRATE | 91.1-21 (the native `getGameOverride` channel, D-22); the fetch itself landed in 91-18 |
| GET heroic.legendary.gl/v1/sdl/<app>.json | INTEGRATE | 91.1-21 (the native `getGameSdl` channel, D-22); the fetch itself landed in 91-18 |
| GET store-content products API and POST launcher graphql (extra info) | INTEGRATE | 91.1-23 (the extra-info channel, with its namespace-interpolation quirk fix); the fetches landed in 91-18 |
| eos-overlay install, remove, enable, disable, info (the eight overlay channels) | INTEGRATE | 91.1-22 (the native `legendary` slice, D-22, with the four EOS code quirk fixes); the ops landed in 91-17, never run for real in CI (D-28) |
| eos-overlay update | OPT-OUT | not used: the TypeScript updates by re-running install, which 91-17 copied |

The generic runner-keyed channels' TS callers move in 91.2 (D-22); 91.1-23 only gives each op the rustInvoke channel
the 91.2 thin stub will call.

## Decisions owned outside 91.1

| decision | owner | evidence |
|---|---|---|
| D-01, D-02, D-03 (real captures, state-changing ones into a scratch install, committed redacted) | Phase 91, plans 91-03 and 91-04 (done) | `src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/`, `.planning/phases/91-epic-legendary-runner/91-03-SUMMARY.md`, `91-04-SUMMARY.md` |
| D-29 (91 depends on 88.3 only) | Phase 91 (done) | `.planning/phases/91-epic-legendary-runner/91-CONTEXT.md` (D-29) |
| D-30 (move-install's final delete goes through gamelib-safety, a recorded delta) | Phase 91, plan 91-16 (done) | `src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json`, `.planning/phases/91-epic-legendary-runner/91-16-SUMMARY.md` |
| D-08 (the live operator gate on the signed build) | 91.2, run at the end of the phase | `.planning/phases/91-epic-legendary-runner/91-HUMAN-UAT.md` (item 4 owed), the 91.2 UAT file when it exists |
| D-20 (the last plan leaves no TS or registration for the modules it ported, bar the D-12 shims and the `ManagerHooks` channel 92 deletes) | 91.2, the phase that finishes the port | the 91.2 last plan's SUMMARY and its grep over `src/backend/storeManagers/legendary` |

## Decision amendments

- D-16 (write-back half): legendary's `wine_settings_write` stays sidecar-answered until Phase 98.
  Operator decision 2026-12-08, plan-time (option a; RESEARCH Open Question 4). Reason: the TS config objects
  keep in-memory copies, so a Rust write would be overwritten by the next TS settings write. Implemented and
  pinned by 91.1-16's router route test; carried to Phase 98.
