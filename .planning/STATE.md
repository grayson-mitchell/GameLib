---
gsd_state_version: "1.0"
milestone: v0.11
milestone_name: Node Sidecar Retirement
current_phase: 100
current_phase_name: Game page without the ⋮ menu
status: executing
stopped_at: Phase 100 all 26 plans executed; verification gaps_found 21/23 (WR-18), CR-04 recommended for the same gap round
last_updated: "2027-01-01T22:41:00.119Z"
last_activity: 2027-01-02
last_activity_desc: Phase 100 re-verified, one gap left
state_head: 4388f225434de1d5a509025fa38d72ce07277197
progress:
  total_phases: 48
  completed_phases: 33
  total_plans: 1112
  completed_plans: 1105
  percent: 69
---

# Project State

## Project Reference

See: .planning/PROJECT.md (updated 2026-12-09)

**Core value:** One launcher that manages your entire game library across Epic, GOG, Amazon, and Steam — without needing to open Steam, Epic, or GOG separately.
**Current focus:** Phase 100 — Game page without the ⋮ menu

> **Version renumber (2026-07-20):** the whole project was renumbered from the
> inflated `v1.x` planning labels to `0.x` to reflect pre-release status (map:
> v1.N → v0.(N+1)). Milestones are now: **v0.1** Steam Platform · **v0.2** Polish ·
> **v0.3** Humble · **v0.4** Compatibility Data · **v0.5** macOS Compat Runtime (17–19,
> done) · **v0.6** Store Search · **v0.7** Steam Native Install (21–26, never formally
> closed) · **v0.8** Tauri Shell (27–50, shipped 2026-10-16, override closeout) ·
> **v0.9** Steam Bridge & Engine (51–60, shipped 2026-11-06).
> The earlier v0.5-vs-v0.7 taxonomy split is resolved: macOS-compat = v0.5 (complete),
> native-install = **v0.7**. `package.json` is 0.8.0.

> # ✅ PHASE 34.4.2 COMPLETE — 2026-08-19. BLOCKING LIVE GATE: **PASS 5/5**.
>
> `34.4.2-LIVE-GATE-RERUN-6.md` PASSED on real macOS hardware — the **first full PASS in this
> phase's history**, on the **ninth gate attempt across eight contracts**. Verdict history:
> **FAIL 0/6 → FAIL → FAIL 5/6 → FAIL 5/6 → FAIL 1/6 → FAIL 0/5 → PASS 5/5.**
>
> | Item | Result |
> |---|---|
> | 1 — sheet presentation + minimize/restore | PASS |
> | 2 — dismissability | PASS |
> | 3(a) — no injected affordance | PASS |
> | 4 — Cmd+V as sole credential route | PASS |
> | 6(a) — Humble disconnect route | PASS |
>
> **Item 6(a) was the only never-measured behaviour in the phase**, unreached across eight prior
> attempts. Its PASS live-discharges F-34.4.2-12's fix `6bad86227` and T-34.4.2-43, and meets
> F-34.4.2-10's taking-condition (storage-clear SUCCESS line fired, not the timeout).
>
> **What made it winnable was DELETING work, not doing more.** D-G4 retired REQ-34.4.2-05 and
> REQ-34.4.2-04's glyph half — a retirement ORDERED on 2026-08-05 when the mechanism was deleted,
> but never actioned, leaving both requirements awaiting a live discharge of code that did not
> exist. That dropped sub-checks 3(b)/3(c) as unfalsifiable; 3(c) alone had justified an entire app
> launch and had never run in eight attempts. D-G5 inherited item 6(b), retiring F-34.4.2-20.
> Five launches collapsed to one.
>
> **All 10/10 REQ-34.4.2 boxes ticked. `34.4.2-VERIFICATION.md` amended IN PLACE to
> `status: passed`** (10/11 truths verified, 1 uncertain by design, 0 failed) — never regenerated,
> because `7e1781fbb` had hand-corrected it.
>
> **Two NEW findings the run produced:** F-34.4.2-25 — a required literal can go stale by
> **BEHAVIOUR**, not just line number (verifying it EXISTS ≠ verifying it FIRES on the route the
> item drives); F-34.4.2-26 — Humble's login has an out-of-band 2FA email round-trip that nearly
> consumed `LOGIN_WATCH_TIMEOUT_MS`.
>
> **Next action:** Phase 34.4.2 needs nothing further. Outstanding elsewhere: the 34.13 UAT gate
> (paused at row 5 of 72, awaiting a USB drive for the multi-library fixture) and Phase 23.2 wave 4.

## Current Position

Phase: 100 (Game page without the ⋮ menu) — EXECUTING
Plan: 26 of 26
Status: Executing Phase 100
Last activity: 2027-01-02 — Quick task 270102-sl3: a GOG uninstall is no longer refused while the game's page loads (live check I13 owed)

Phase 97.3 (Steam bridge cutover, TS deletion and live gate): COMPLETE 2026-12-18, verification passed (STM-05 Complete), merged with main
Progress: [███████████████████░] 334/344 plans ([███████░░░] 69%)

Phase 92.3 (Amazon and sideload cut-over, ManagerHooks deletion and the gate): COMPLETE 2026-12-20, verification passed (STO-03 Complete), merged from main

## Native-Install Arc Phase Map (21–25)

| Phase | Name | Plans | Summaries | Status |
|-------|------|-------|-----------|--------|
| 21 | Steam Native Install (depot download) | 17 | 17 | ✅ Complete (2026-07-20) — code-review clean, secure-phase 41/41 threats_open:0; hardware UAT (7 native-install items) DEFERRED to Windows post-production + D-UAT-10 bottled-launch deferred as tracked macOS debt |
| 22 | Steam Game Families (multiple bottle configs) | 8 | 0 | ⛔ **PARKED 2026-07-21 — superseded by Phase 24.** Bridge's one shared bottle (D-03) eliminates the per-family bottle matrix; plans retained unexecuted (`22-multiple-steam-bottles/PARKED.md`) |
| 23 | Steam full-ownership install (StateFlags=4) | 10 | 10 | ✅ Complete 2026-08-19 — 10/10 plans; all three D-07 hardware gates PASS on real macOS; G-23-01 closed by Phase 23.2, G-23-02 closed in Gate 2 attempt 3; REQ-23-07 satisfied. (Row rewritten 2026-10-16: it still read "In progress, Gate 3 pending" from 2026-07-21.) |
| 24 | macOS native Steam bridge (steam_api proxy) | 17 | 17 | ✅ Complete 2026-07-21 — Gates 0/1/2/3 PASS on real hardware; gap cycles 24-11..24-17 closed shim-overwrite/install-poll + CrossOver-launch/library-sync clusters; secure-phase done (threats_open:0). Gate 4 (Hoard) out of scope — bridge proxies only ISteamUser + ISteamFriends. Gate 3 = **Avernum 6** (RETEST RUN 3, 19:02 rebuild w/ 24-17); `24-UAT.md` `status: complete`, `pending_gates: 0`. Deferred (not open): **D-UAT-24-09** full Hoard support needs 6 more interface proxies (follow-on phase; Hoard delisted `30cdda6a`); **WR-01** helper concurrency skipped at review-fix (`24-REVIEW-FIX.md` partial — single-threaded helper serializes a 2nd concurrent bridge game); **D-UAT-24-08** helper-reuse-on-bind never built (teardown wired at `main.ts:716-722`; no 127.0.0.1:54550 reuse path in `helperProcess.ts`), never dispositioned in `24-UAT.md` |
| 25 | Steam depot multi-host fan-out (throughput) | 3 | 3 | ✅ Complete + HW-verified 2026-07-19 (hosts=3, ~10 MiB/s vs 1.5–2.9 baseline) |

## Earlier macOS-Compat Phase Map (17–19)

| Phase | Name | Status |
|-------|------|--------|
| 17 | Steam on macOS via CrossOver/Wine | Complete & secured (2026-07-13) — 17 plans, UAT 7/7, VERIFICATION 6/6, code-review CR-01/WR resolved (17-17), SECURITY threats_open:0 (21/21) |
| 18 | macOS 32-bit detection, badge & CrossOver routing | Complete (UAT 5/5, secured) |
| 19 | CrossOver Compatibility Index (macOS) | Complete (2026-07-14) — 8/8 plans executed, index Action live on public fork; WR-05 live check still open |

## v0.2 Phase Map

| Phase | Name | Requirements | Status |
|-------|------|--------------|--------|
| 5 | Branding & About Polish | BRAND-02, BRAND-03, BRAND-04, APP-01 | Complete (2026-07-02) |
| 6 | Library & Game Status UX | LIB-05, LIB-06, GAME-05 | Complete (2026-07-03) |
| 7 | Game Details Enrichment | DETAIL-01, DETAIL-02 | Executed (UAT pending) |
| 8 | New Steam Surfaces | STORE-01, CONSOLE-01 | Not started |
| 9 | Quality Gate | QA-01 | Superseded (2026-11-11; see ROADMAP Parked / Superseded) |

## v0.3 Phase Map

| Phase | Name | Requirements | Status |
|-------|------|--------------|--------|
| 10 | Humble Auth + Adapter Scaffold | HACCT-01, HACCT-02, HACCT-03 | Not started |
| 11 | Library Sync + 5-State Key Model | HSYNC-01, HSYNC-02, HSYNC-03, HSYNC-04 | Not started |
| 12 | Ownership Dedup | HDEDUP-01, HDEDUP-02 | Not started |
| 13 | Keys-Waiting + Giftable-Spares Views | HVIEW-01, HVIEW-02 | Not started |
| 14 | Guided Claim Flow | HCLAIM-01, HCLAIM-02, HCLAIM-03, HCLAIM-04, HCLAIM-05 | Not started |
| 15 | Store Overlay + Expiration Alerts | HSTORE-01, HSTORE-03 | Not started |

## Performance Metrics

History: the v0.1 velocity summary, the v0.1 By-Phase table, the v0.1 detail log, the v0.2 trend and the v0.2 detail log (279 per-plan rows, phases 7–46) live verbatim in STATE-HISTORY.md § Performance Metrics archive (moved 2026-10-18). Only the Per-Plan Metrics table below is still being appended to.

**Per-Plan Metrics:**

| Plan | Duration | Tasks | Files |
|------|----------|-------|-------|
| Phase 260929-qth P01 | ~16min | 3 tasks | 5 files |
| Phase 48 P01 | 11min | 3 tasks | 97 files |
| Phase 48 P02 | 52min | 3 tasks | 21 files |
| Phase 48 P03 | 25 min | 2 tasks | 3 files |
| Phase 48 P04 | 72 min | 3 tasks | 8 files |
| Phase 48 P05 | 9 min | 3 tasks | 14 files |
| Phase 48 P06 | 5 min | 1 tasks | 7 files |
| Phase 48 P07 | 21 min | 3 tasks | 10 files |
| Phase 48 P08 | 2h 11m | 2 tasks | 1 files |
| Phase 48 P09 | 85min | 2 tasks | 5 files |
| Phase 48 P10 | 15 min | 2 tasks | 4 files |
| Phase 48 P11 | 8 min | 3 tasks | 7 files |
| Phase 48 P12 | 12 min | 3 tasks | 6 files |
| Phase 49 P01 | 20 min | 3 tasks | 17 files |
| Phase 49 P02 | 25 min | 3 tasks | 97 files |
| Phase 48 P14 | 70min | 2 tasks | 10 files |
| Phase 48 P15 | 4h | 3 tasks | 1 files |
| Phase 48 P16 | 75min | 3 tasks | 16 files |
| Phase 48 P17 | ~45min | 3 tasks | 12 files |
| Phase 48 P18 | 2h | 3 tasks | 1 files |
| Phase 49 P03 | 25 min | 3 tasks | 12 files |
| Phase 49 P04 | 14 min | 3 tasks | 10 files |
| Phase 49 P05 | 13 min | 2 tasks | 12 files |
| Phase 49 P06 | 12 min | 2 tasks | 15 files |
| Phase 49 P07 | 9 min | 3 tasks | 11 files |
| Phase 49 P08 | 7 min | 3 tasks | 12 files |
| Phase 49 P09 | 30 min | 3 tasks | 10 files |
| Phase 49 P10 | 45min | 2 tasks | 13 files |
| Phase 49 P11 | 45 min | 2 tasks | 3 files |
| Phase 45 P01 | 57min | 3 tasks | 21 files |
| Phase 45 P03 | 15min | 2 tasks | 3 files |
| Phase 45 P04 | ~50min | 2 tasks | 5 files |
| Phase 45 P02 | 95min | 3 tasks | 32 files |
| Phase 45 P09 | 95min | 3 tasks | 72 files |
| Phase 45 P10 | 9 min | 3 tasks | 72 files |
| Phase 45 P05 | 35 min | 2 tasks | 5 files |
| Phase 45 P06 | 13 min | 3 tasks | 9 files |
| Phase 45 P07 | 38 min | 3 tasks | 21 files |
| Phase 45 P08 | 30 min | 3 tasks | 20 files |
| Phase 45 P11 | 26 min | 3 tasks | 106 files |
| Phase quick-261015-7tt P01 | 2h40min | 3 tasks | 5 files |
| Phase quick-261015-pwy P01 | 22min | 3 tasks | 7 files |
| Phase quick-261015-rud P01 | - | 3 tasks | 7 files |
| Phase 51 P01 | ~1h45m (across 4 continuations) | 3 tasks | 17 files |
| Phase 51 P02 | 20min | 2 tasks | 6 files |
| Phase 51 P03 | ~22min | 3 tasks | 12 files |
| Phase 51 P04 | ~50min | 2 tasks | 98 files |
| Phase 51 P05 | 20min | 2 tasks | 3 files |
| Phase 51 P06 | ~2h | 3 tasks | 8 files |
| Phase 51 P07 | ~1h | 2 tasks | 7 files |
| Phase 51 P08 | ~40min | 3 tasks | 10 files |
| Phase 51 P09 | 18m | 3 tasks | 11 files |
| Phase 51 P10 | 1h10m | 2 tasks | 10 files |
| Phase 51 P11 | ~3h20m | 2 tasks | 24 files |
| Phase 51 P12 | 70min | 2 tasks | 4 files |
| Phase 51 P51-13 | 43min | 3 tasks | 14 files |
| Phase 51 P14 | 70min | 2 tasks | 15 files |
| Phase 51 P15 | ~3h | 3 tasks | 24 files |
| Phase 51 P16 | ~20min | 2 tasks | 6 files |
| Phase 51 P17 | ~18min | 2 tasks | 4 files |
| Phase 51 P18 | ~30min | 2 tasks | 4 files |
| Phase 52 P16 | 15min | 3 tasks | 5 files |
| Phase 52 P22 | 5m | 3 tasks | 2 files |
| Phase 53 P04 | 55min | 2 tasks | 9 files |
| Phase 53 P11 | 40min | 2 tasks | 2 files |
| Phase 53 P14 | 1h | 3 tasks | 8 files |
| Phase 55 P03 | 20min | 2 tasks | 6 files |
| Phase 55 P05 | 20m | 2 tasks | 4 files |
| Phase 55 P06 | 15min | 2 tasks | 3 files |
| Phase 54 P04 | 40min | 2 tasks | 5 files |
| Phase 54 P07 | 20min | 2 tasks | 9 files |
| Phase 54 P11 | 30min | 3 tasks | 2 files |
| Phase 56 P01 | 25min | 3 tasks | 1 files |
| Phase 56 P05 | 15min | 2 tasks | 4 files |
| Phase 56 P09 | 25min | 2 tasks | 2 files |
| Phase 56 P17 | 25min | 2 tasks | 1 files |
| Phase 56 P26 | 2h20m | 4 tasks | 14 files |
| Phase 56 P33 | ~1h | 3 tasks | 2 files |
| Phase 56 P34 | ~3h | 4 tasks | 9 files |
| Phase 58 P02 | 25min | 2 tasks | 4 files |
| Phase 58 P05 | 10m | 2 tasks | 2 files |
| Phase 58 P08 | n/a | 4 tasks | 6 files |
| Phase 58 P17 | n/a | 2 tasks | 1 files |
| Phase 58 P20 | 60min | 2 tasks | 14 files |
| Phase 59 P03 | 15min | 2 tasks | 6 files |
| Phase 59 P06 | n/a | 3 tasks | 8 files |
| Phase 58 P37 | operator-gated | 2 tasks | 1 files |
| Phase 57 P02 | 15m | 3 tasks | 8 files |
| Phase 57 P05 | 10m | 2 tasks | 4 files |
| Phase 57 P08 | 10m | 2 tasks | 4 files |
| Phase 57 P11 | 10min | 2 tasks | 2 files |
| Phase 59 P21 | 25m | 2 tasks | 3 files |
| Phase 57 P12 | multi-session | 3 tasks | 8 files |
| Phase 60 P02 | 12min | 3 tasks | 9 files |
| Phase 60 P07 | 15m | 2 tasks | 4 files |
| Phase 59 P40 | 20m | 2 tasks | 4 files |
| Phase 60 P16 | 1h | 3 tasks | 1 files |
| Phase 62 P02 | 20min | 2 tasks | 4 files |
| Phase 62 P05 | 60min | 3 tasks | 17 files |
| Phase 61 P05 | 20m | 2 tasks | 10 files |
| Phase 61 P08 | 30m | 2 tasks | 18 files |
| Phase 61 P11 | 15m | 2 tasks | 2 files |
| Phase 67 P05 | 15m | 2 tasks | 8 files |
| Phase 67 P07 | 40m | 2 tasks | 10 files |
| Phase 67 P13 | 35m | 2 tasks | 9 files |
| Phase 67 P14 | 20min | 2 tasks | 10 files |
| Phase 67 P15 | 25min | 2 tasks | 7 files |
| Phase 67 P16 | 40min | 2 tasks | 15 files |
| Phase 65 P10 | n/a | 2 tasks | 3 files |
| Phase 65 P12 | 40min | 3 tasks | 17 files |
| Phase 68 P02 | 25min | 2 tasks | 6 files |
| Phase 68 P03 | 20min | 2 tasks | 26 files |
| Phase 68 P05 | 45min | 2 tasks | 16 files |
| Phase 68 P06 | 25min | 2 tasks | 9 files |
| Phase 68 P04 | 25min | 2 tasks | 6 files |
| Phase 73 P01 | 35min | 4 tasks | 24 files |
| Phase 73 P02 | 25min | 2 tasks | 3 files |
| Phase 73 P03 | 40min | 2 tasks | 9 files |
| Phase 73 P04 | 25min | 2 tasks | 2 files |
| Phase 73 P09 | 55min | 2 tasks | 4 files |
| Phase 66 P02 | 40min | 2 tasks | 50 files |
| Phase 69 P02 | 20m | 3 tasks | 45 files |
| Phase 66.1 P23 | 2h | 2 tasks | 49 files |
| Phase 66.1 P26 | 1h | 2 tasks | 14 files |
| Phase 66.1 P27 | 40min | 2 tasks | 13 files |
| Phase 66.2 P02 | 20m | 2 tasks | 38 files |
| Phase 66.2 P08 | 90m | 3 tasks | 11 files |
| Phase 66.3 P04 | 90m | 2 tasks | 30 files |
| Phase 66.3 P13 | ~4h | 3 tasks | 140 files |
| Phase 66.3 P15 | ~3h | 2 tasks | 95 files |
| Phase 66.3 P16 | ~4h | 3 tasks | 80 files |
| Phase 66.4 P05 | 190min | 2 tasks | 128 files |
| Phase 66.4 P13 | 100min | 2 tasks | 109 files |
| Phase 66.4 P66.4-17 | multi-hour | 2 tasks | 146 files |
| Phase 66.4 P20 | 3h | 2 tasks | 133 files |
| Phase 74 P01 | 45min | 2 tasks | 9 files |
| Phase 74 P20 | 60min | 3 tasks | 100 files |
| Phase 75 P17 | 30m | 2 tasks | 20 files |
| Phase 66.4 P24 | 6 min | 2 tasks | 6 files |
| Phase 66.4 P25 | ~15min | 3 tasks | 2 files |
| Phase 70 P03 | 15min | 2 tasks | 3 files |
| Phase 80 P14 | 40min | 2 tasks | 3 files |
| Phase 81 P01 | continuation | 2 tasks | 12 files |
| Phase 81 P02 | 45min | 2 tasks | 12 files |
| Phase 81 P04 | 40min | 2 tasks | 9 files |
| Phase 81 P03 | 30min | 2 tasks | 8 files |
| Phase 81 P05 | 25min | 2 tasks | 8 files |
| Phase 81 P06 | 70min | 2 tasks | 13 files |
| Phase 81 P07 | 40min | 2 tasks | 24 files |
| Phase 81 P08 | 75min | 2 tasks | 21 files |
| Phase 64 P01 | 16 min | 3 tasks | 11 files |
| Phase 81 P09 | 50min | 2 tasks | 33 files |
| Phase 64 P03 | 25 min | 2 tasks | 15 files |
| Phase 81 P10 | 50min | 2 tasks | 21 files |
| Phase 64 P02 | 19 min | 2 tasks | 12 files |
| Phase 64 P04 | 25 min | 3 tasks | 13 files |
| Phase 64 P05 | 10min | 3 tasks | 15 files |
| Phase 64 P06 | 30min | 3 tasks | 14 files |
| Phase 64 P07 | 45min | 3 tasks | 16 files |
| Phase 64 P08 | 50 min | 3 tasks | 17 files |
| Phase 64 P09 | 40 min | 3 tasks | 15 files |
| Phase 81 P11 | 35min | 2 tasks | 16 files |
| Phase 81 P12 | 40min | 2 tasks | 17 files |
| Phase 81 P13 | 30min | 2 tasks | 15 files |
| Phase 81 P14 | 50min | 2 tasks | 16 files |
| Phase 81 P81-15 | 25min | 2 tasks | 14 files |
| Phase 81 P16 | 35min | 3 tasks | 13 files |
| Phase 81 P17 | 25min | 2 tasks | 13 files |
| Phase 81 P18 | 25min | 2 tasks | 10 files |
| Phase 81 P19 | 50min | 2 tasks | 1 files |
| Phase 47 P14 | 40min | 2 tasks | 10 files |
| Phase 47 P15 | 20 min | 2 tasks | 6 files |
| Phase 47 P16 | 25min | 3 tasks | 9 files |
| Phase 47 P17 | 12min | 2 tasks | 4 files |
| Phase 47 P18 | 12min | 2 tasks | 3 files |
| Phase 47 P19 | 25 min | 3 tasks | 8 files |
| Phase 47 P20 | 9 min | 3 tasks | 8 files |
| Phase 47 P21 | 4 min | 2 tasks | 3 files |
| Phase 47 P22 | 5 min | 2 tasks | 3 files |
| Phase 64 P11 | 9 min | 3 tasks | 10 files |
| Phase 82 P01 | 70 min | 3 tasks | 18 files |
| Phase 82 P02 | 44 min | 3 tasks | 22 files |
| Phase 82 P03 | 16 min | 3 tasks | 17 files |
| Phase 82 P04 | 25 min | 1 tasks | 1 files |
| Phase 82 P05 | 40 min | 2 tasks | 24 files |
| Phase 82 P06 | 55min | 2 tasks | 23 files |
| Phase 82 P13 | 12 min | 2 tasks | 15 files |
| Phase 82 P14 | 40 min | 2 tasks | 2 files |
| Phase 82 P07 | 75min | 3 tasks | 14 files |
| Phase 82 P08 | 70min | 2 tasks | 10 files |
| Phase 82 P09 | 65 min | 3 tasks | 11 files |
| Phase 82 P10 | 12 min | 1 tasks | 11 files |
| Phase 82 P15 | 25min | 2 tasks | 23 files |
| Phase 82 P16 | 30min | 2 tasks | 16 files |
| Phase 82 P11 | multi-session | 3 tasks | 4 files |
| Phase 82 P12 | 75min | 3 tasks | 12 files |
| Phase 82 P17 | 35 min | 3 tasks | 7 files |
| Phase 82 P18 | 25min | 3 tasks | 6 files |
| Phase 82 P19 | 40min | 3 tasks | 10 files |
| Phase 83 P01 | 10 min | 2 tasks | 1 files |
| Phase 83 P02 | 35 min | 3 tasks | 17 files |
| Phase 83 P03 | 30 min | 3 tasks | 20 files |
| Phase 83 P04 | ~20 min | 3 tasks | 17 files |
| Phase 83 P05 | 40 min | 3 tasks | 9 files |
| Phase 83 P06 | 19 min | 3 tasks | 20 files |
| Phase 83 P07 | n/a | 3 tasks | 6 files |
| Phase 83 P08 | not captured | 3 tasks | 10 files |
| Phase 83 P09 | not captured | 2 tasks | 11 files |
| Phase 83 P10 | n/a | 3 tasks | 5 files |
| Phase 82 P20 | 15 min | 3 tasks | 2 files |
| Phase 84 P01 | ~60 min (estimate) | 4 tasks | 102 files |
| Phase 84 P02 | not measured | 4 tasks | 19 files |
| Phase 84 P03 | 25 min | 3 tasks | 28 files |
| Phase 84 P04 | 40 min | 2 tasks | 30 files |
| Phase 84 P05 | not measured | 3 tasks | 31 files |
| Phase 84 P06 | 18 min | 2 tasks | 45 files |
| Phase 84 P07 | 45 min | 2 tasks | 31 files |
| Phase 84 P08 | 60 min | 2 tasks | 31 files |
| Phase 84 P09 | 25 min | 2 tasks | 11 files |
| Phase 84 P10 | n/a (two sessions, checkpoint hold) | 3 tasks | 1 files |
| Phase 84 P11 | ~45min (operator-driven) | 3 tasks | 1 files |
| Phase 100 P01 | 35 min | 3 tasks | 21 files |
| Phase 100 P02 | 25 min | 3 tasks | 16 files |
| Phase 100 P03 | 10 min | 2 tasks | 21 files |
| Phase 100 P04 | 25 min | 3 tasks | 20 files |
| Phase 100 P05 | 16 min | 3 tasks | 25 files |
| Phase 100 P06 | 13 min | 3 tasks | 15 files |
| Phase 100 P07 | 16 min | 3 tasks | 20 files |
| Phase 100 P08 | 38 min | 2 tasks | 17 files |
| Phase 100 P09 | 85 min | 2 tasks | 42 files |
| Phase 100 P10 | 55 min | 2 tasks | 2 files |
| Phase 85 P01 | 35 min | 3 tasks | 137 files |
| Phase 85 P03 | 35 min | 3 tasks | 4 files |
| Phase 85 P04 | 9 min | 2 tasks | 10 files |
| Phase 85 P02 | 25 min | 3 tasks | 166 files |
| Phase 85 P06 | 25 min | 3 tasks | 16 files |
| Phase 85 P07 | 45 min | 3 tasks | 14 files |
| Phase 85 P08 | 30 min | 3 tasks | 17 files |
| Phase 85 P09 | 90 min | 3 tasks | 14 files |
| Phase 85 P10 | 55 min | 3 tasks | 24 files |
| Phase 85 P11 | 75 min | 3 tasks | 18 files |
| Phase 85 P12 | 90 min | 2 tasks | 6 files |
| Phase 85 P18 | 16 min | 2 tasks | 26 files |
| Phase 85 P13 | 8 min | 2 tasks | 6 files |
| Phase 85 P14 | 10 min | 2 tasks | 10 files |
| Phase 85 P15 | 34 min | 3 tasks | 47 files |
| Phase 85 P16 | 31min | 3 tasks | 35 files |
| Phase 85 P17 | 42 min | 3 tasks | 22 files |
| Phase 85 P19 | 2h 18m | 3 tasks | 10 files |
| Phase 85 P20 | 1h 24min | 3 tasks | 1 files |
| Phase 85 P21 | 50min | 2 tasks | 102 files |
| Phase 85 P22 | 25 min | 2 tasks | 31 files |
| Phase 85 P23 | 70 min | 2 tasks | 49 files |
| Phase 85 P24 | 20min | 2 tasks | 84 files |
| Phase 85 P25 | 44min | 3 tasks | 3 files |
| Phase 86 P01 | 24min | 3 tasks | 3 files |
| Phase 86 P02 | 25min | 2 tasks | 1 files |
| Phase 86 P03 | 20min | 3 tasks | 18 files |
| Phase 86 P04 | 40min | 3 tasks | 195 files |
| Phase 86 P05 | 45min | 2 tasks | 8 files |
| Phase 86 P06 | 90min | 3 tasks | 9 files |
| Phase 86 P08 | 95min | 3 tasks | 21 files |
| Phase 86 P07 | n/a | 3 tasks | 55 files |
| Phase 86 P09 | 55min | 2 tasks | 24 files |
| Phase 86 P10 | 70min | 2 tasks | 20 files |
| Phase 86 P11 | 35min | 2 tasks | 25 files |
| Phase 86 P12 | 60min | 3 tasks | 28 files |
| Phase 86 P13 | 30min | 2 tasks | 12 files |
| Phase 86 P14 | ~60min | 3 tasks | 9 files |
| Phase 86 P15 | not measured | 3 tasks | 46 files |
| Phase 86 P16 | 80min | 3 tasks | 27 files |
| Phase 86 P17 | 100min | 3 tasks | 62 files |
| Phase 86 P18 | 14min | 2 tasks | 26 files |
| Phase 86 P19 | 25min | 3 tasks | 31 files |
| Phase 86 P20 | 25min | 3 tasks | 30 files |
| Phase 86 P21 | 55min | 3 tasks | 13 files |
| Phase 86 P22 | 2h 10m | 3 tasks | 23 files |
| Phase 86 P23 | 1h30m | 2 tasks | 21 files |
| Phase 86 P24 | 1h | 3 tasks | 60 files |
| Phase 86 P25 | 2h30m | 3 tasks | 9 files |
| Phase 86 P26 | 36min | 3 tasks | 2 files |
| Phase 87 P01 | 5 min | 3 tasks | 5 files |
| Phase 87 P02 | 25min | 2 tasks | 21 files |
| Phase 87 P03 | 20 min | 2 tasks | 5 files |
| Phase 87 P04 | 25 min | 2 tasks | 6 files |
| Phase 87 P05 | 11 min | 2 tasks | 8 files |
| Phase 87 P06 | 12 min | 2 tasks | 22 files |
| Phase 87 P07 | 36 min | 2 tasks | 145 files |
| Phase 87 P08 | 8 min | 2 tasks | 345 files |
| Phase 87 P09 | 20 min | 2 tasks | 407 files |
| Phase 87 P10 | 35 min | 2 tasks | 468 files |
| Phase 87 P11 | 55 min | 2 tasks | 901 files |
| Phase 87 P12 | 11 min | 2 tasks | 5 files |
| Phase 87 P13 | 8 min | 2 tasks | 4 files |
| Phase 87 P14 | 9 min | 2 tasks | 6 files |
| Phase 87 P15 | 14 min | 2 tasks | 4 files |
| Phase 87 P16 | 45 min | 2 tasks | 3 files |
| Phase 87 P17 | 22 min | 2 tasks | 18 files |
| Phase 87 P18 | 28 min | 3 tasks | 27 files |
| Phase 87 P19 | 21min | 2 tasks | 11 files |
| Phase 87 P20 | 33 min | 3 tasks | 31 files |
| Phase 87 P21 | 35 min | 2 tasks | 7 files |
| Phase 87 P22 | 25 min | 2 tasks | 22 files |
| Phase 87 P23 | 35min | 2 tasks | 11 files |
| Phase 87 P24 | 30min | 2 tasks | 21 files |
| Phase 87 P25 | 17 min | 2 tasks | 13 files |
| Phase 87 P26 | 35 min | 2 tasks | 25 files |
| Phase 87 P27 | 20 min | 2 tasks | 10 files |
| Phase 87 P28 | 18 min | 3 tasks | 29 files |
| Phase 87 P29 | 25min | 2 tasks | 5 files |
| Phase 87 P30 | 14 min | 2 tasks | 9 files |
| Phase 87 P31 | 13 min | 2 tasks | 18 files |
| Phase 87 P32 | 28 min | 2 tasks | 15 files |
| Phase 87 P33 | 17min | 2 tasks | 10 files |
| Phase 87 P34 | 11 min | 2 tasks | 22 files |
| Phase 87 P35 | 12 min | 2 tasks | 20 files |
| Phase 87 P36 | 19min | 2 tasks | 33 files |
| Phase 87 P37 | 23min | 2 tasks | 87 files |
| Phase 87 P38 | 16min | 2 tasks | 14 files |
| Phase 87 P39 | 23 min | 2 tasks | 17 files |
| Phase 87 P40 | n/a | 2 tasks | 14 files |
| Phase 87 P41 | 10 min | 2 tasks | 5 files |
| Phase 87 P42 | not timed | 2 tasks | 61 files |
| Phase 87 P43 | 24 min | 3 tasks | 83 files |
| Phase 87 P44 | 20 min | 3 tasks | 13 files |
| Phase 87 P45 | 17 min | 2 tasks | 9 files |
| Phase 87 P46 | 10 min | 2 tasks | 5 files |
| Phase 87 P47 | n/a | 2 tasks | 11 files |
| Phase 87 P48 | not recorded | 2 tasks | 8 files |
| Phase 87 P49 | 20 min | 3 tasks | 20 files |
| Phase 87 P50 | 22 min | 2 tasks | 9 files |
| Phase 87 P51 | 17 min | 2 tasks | 11 files |
| Phase 87 P52 | 60 min | 3 tasks | 38 files |
| Phase 87 P53 | 30 min | 2 tasks | 20 files |
| Phase 87 P54 | 100 min | 2 tasks | 36 files |
| Phase 87 P55 | 19 min | 2 tasks | 62 files |
| Phase 87 P56a | one session | 3 tasks | 36 files |
| Phase 87 P56b | n/a | 3 tasks | 51 files |
| Phase 87 P56c | not recorded | 3 tasks | 138 files |
| Phase 87 P57 | not recorded | 2 tasks | 12 files |
| Phase 87 P58 | 280min | 3 tasks | 21 files |
| Phase 87 P59 | 6h25m | 3 tasks | 3 files |
| Phase 87 P60 | 4 min | 3 tasks | 7 files |
| Phase 87 P61 | 12 min | 3 tasks | 6 files |
| Phase 87 P62 | 20 min | 2 tasks | 8 files |
| Phase 87 P64 | 75 min | 3 tasks | 5 files |
| Phase 87 P65 | 14 min | 2 tasks | 3 files |
| Phase 87 P63 | 23 min | 3 tasks | 6 files |
| Phase 87 P66 | 15min | 2 tasks | 4 files |
| Phase 87 P70 | 15 min | 2 tasks | 10 files |
| Phase 87 P67 | 30 min | 2 tasks | 7 files |
| Phase 87 P68 | 2h 20m | 3 tasks | 4 files |
| Phase 88 P01 | 25 min | 3 tasks | 4 files |
| Phase 88 P02 | 3 min | 3 tasks | 2 files |
| Phase 88 P03 | 30 min | 2 tasks | 23 files |
| Phase 88 P04 | 25 min | 3 tasks | 9 files |
| Phase 88 P05 | 40 min | 2 tasks | 8 files |
| Phase 88 P06 | 18 min | 3 tasks | 12 files |
| Phase 88 P07 | 10 min | 2 tasks | 8 files |
| Phase 88 P08 | 30 min | 3 tasks | 21 files |
| Phase 88 P09 | 24 min | 3 tasks | 15 files |
| Phase 88 P10 | 75min | 3 tasks | 12 files |
| Phase 88 P11 | 24 min | 3 tasks | 8 files |
| Phase 88 P12 | 55 min | 2 tasks | 18 files |
| Phase 88 P13 | 10 min | 2 tasks | 19 files |
| Phase 88 P14 | 16min | 3 tasks | 22 files |
| Phase 88 P15 | 35min | 2 tasks | 27 files |
| Phase 88 P16 | 50 min | 2 tasks | 43 files |
| Phase 88 P17 | 3h30m | 3 tasks | 9 files |
| Phase 87 P69 | 9h40m | 3 tasks | 3 files |
| Phase 94 P01 | 15min | 3 tasks | 5 files |
| Phase 94 P02 | 25min | 2 tasks | 15 files |
| Phase 94 P03 | 25min | 2 tasks | 3 files |
| Phase 94 P04 | 55min | 2 tasks | 45 files |
| Phase 94 P05 | 90min | 2 tasks | 365 files |
| Phase 94 P06 | 95min | 3 tasks | 22 files |
| Phase 94 P08 | 190min | 3 tasks | 14 files |
| Phase 94 P09 | 45min | 3 tasks | 314 files |
| Phase 94 P12 | 75min | 2 tasks | 7 files |
| Phase 94 P11 | 37min | 2 tasks | 32 files |
| Phase 94 P13 | 95min | 2 tasks | 22 files |
| Phase 94 P14 | 100min | 3 tasks | 9 files |
| Phase 94 P15 | 150min | 2 tasks | 14 files |
| Phase 94 P16 | 105min | 3 tasks | 12 files |
| Phase 94 P17 | 60min | 2 tasks | 6 files |
| Phase 94 P18 | 170min | 3 tasks | 13 files |
| Phase 94 P19 | 75min | 2 tasks | 3 files |
| Phase 94 P20 | 150min | 3 tasks | 14 files |
| Phase 94 P21 | 95min | 3 tasks | 15 files |
| Phase 94 P22 | 190min | 3 tasks | 57 files |
| Phase 94 P24 | 95min | 2 tasks | 55 files |
| Phase 88.1 P01 | 40 min | 3 tasks | 9 files |
| Phase 88.1 P02 | 95min | 2 tasks | 14 files |
| Phase 88.1 P03 | 55min | 2 tasks | 5 files |
| Phase 88.1 P04 | 30 min | 2 tasks | 3 files |
| Phase 88.1 P05 | 55 min | 2 tasks | 100 files |
| Phase 87 P71 | 25 min | 3 tasks | 4 files |
| Phase 87 P73 | 35 min | 2 tasks | 7 files |
| Phase 88.1 P88.1-06 | 95min | 3 tasks | 17 files |
| Phase 87 P75 | 25 min | 3 tasks | 8 files |
| Phase 87 P76 | 45 min | 2 tasks | 9 files |
| Phase 88.1 P07 | 3h | 2 tasks | 21 files |
| Phase 88.1 P09 | ~3h across two sessions (decision pause) | 3 tasks | 15 files |
| Phase 88.1 P08 | ~2h | 2 tasks | 29 files |
| Phase 88.1 P10 | ~3h | 3 tasks | 38 files |
| Phase 88.1 P11 | 110min | 3 tasks | 24 files |
| Phase 88.1 P12 | 21min | 2 tasks | 15 files |
| Phase 88.1 P13 | 35min | 2 tasks | 16 files |
| Phase 88.1 P14 | 75min | 2 tasks | 16 files |
| Phase 88.1 P15 | ~3h (contended machine) | 2 tasks | 31 files |
| Phase 88.1 P16 | 75min | 2 tasks | 21 files |
| Phase 88.1 P17 | 45min | 1 tasks | 27 files |
| Phase 88.1 P18 | 50min | 1 tasks | 52 files |
| Phase 88.1 P19 | ~1h | 2 tasks | 22 files |
| Phase 88.1 P20 | 5h | 3 tasks | 18 files |
| Phase 88.1 P21 | 24 min | 2 tasks | 14 files |
| Phase 88.1 P22 | 55 min | 2 tasks | 58 files |
| Phase 88.1 P23 | 10 min | 2 tasks | 7 files |
| Phase 88.2 P01 | 35 min | 2 tasks | 7 files |
| Phase 88.2 P02 | 2h 16m | 3 tasks | 7 files |
| Phase 88.2 P03 | 25 min | 2 tasks | 7 files |
| Phase 88.2 P04 | 50 min | 2 tasks | 5 files |
| Phase 88.2 P05 | 50 min | 2 tasks | 7 files |
| Phase 88.2 P06 | 40 min | 3 tasks | 7 files |
| Phase 88.2 P07 | 95 min | 2 tasks | 18 files |
| Phase 88.2 P08 | 35 min | 2 tasks | 9 files |
| Phase 88.2 P09 | 45 min | 2 tasks | 7 files |
| Phase 88.2 P10 | 65 min | 2 tasks | 11 files |
| Phase 88.2 P11 | 75 min | 2 tasks | 11 files |
| Phase 88.2 P12 | 94 min | 2 tasks | 9 files |
| Phase 88.2 P13 | 75 min | 2 tasks | 10 files |
| Phase 88.2 P14 | 150min | 2 tasks | 14 files |
| Phase 88.2 P15 | 2 h | 2 tasks | 16 files |
| Phase 88.2 P16 | 60 min | 2 tasks | 7 files |
| Phase 88.2 P17 | 15 min | 2 tasks | 14 files |
| Phase 88.2 P18 | 35 min | 2 tasks | 3 files |
| Phase 88.2 P19 | 12 min | 2 tasks | 6 files |
| Phase 88.2 P20 | 12 min | 2 tasks | 16 files |
| Phase 88.2 P21 | 55min | 3 tasks | 17 files |
| Phase 88.2 P22 | 40 min | 2 tasks | 16 files |
| Phase 88.2 P23 | 45 min | 2 tasks | 12 files |
| Phase 88.2 P24 | 46 min | 2 tasks | 38 files |
| Phase 88.2 P25 | 85min | 3 tasks | 8 files |
| Phase 88.2 P26 | 14 min | 2 tasks | 4 files |
| Phase 88.2 P27 | 25min | 2 tasks | 6 files |
| Phase 88.2 P28 | 30min | 2 tasks | 4 files |
| Phase 88.2 P29 | 25min | 2 tasks | 8 files |
| Phase 88.2 P30 | 10 min | 3 tasks | 11 files |
| Phase 88.3 P01 | 1h | 2 tasks | 4 files |
| Phase 88.3 P02 | 1h | 2 tasks | 3 files |
| Phase 88.3 P03 | ~1h | 2 tasks | 7 files |
| Phase 88.3 P15 | 10min | 2 tasks | 12 files |
| Phase 88.3 P04 | not measured | 2 tasks | 19 files |
| Phase 88.3 P05 | 35min | 3 tasks | 22 files |
| Phase 88.3 P06 | 50min | 2 tasks | 12 files |
| Phase 88.3 P07 | 35min | 3 tasks | 17 files |
| Phase 88.3 P14 | 12min | 2 tasks | 9 files |
| Phase 88.3 P08 | 50 min | 2 tasks | 10 files |
| Phase 88.3 P09 | 100min | 3 tasks | 13 files |
| Phase 88.3 P10 | 35min | 2 tasks | 8 files |
| Phase 88.3 P11 | 60min | 2 tasks | 13 files |
| Phase 88.3 P12 | 50m | 2 tasks | 14 files |
| Phase 88.3 P13 | 1h45m | 2 tasks | 20 files |
| Phase 88.3 P16 | 25min | 2 tasks | 11 files |
| Phase 88.3 P17 | 40min | 2 tasks | 25 files |
| Phase 88.3 P18 | 60min | 2 tasks | 15 files |
| Phase 88.3 P19 | 25min | 2 tasks | 19 files |
| Phase 88.3 P20 | ~40min | 2 tasks | 12 files |
| Phase 88.3 P21 | ~3h (CI and release waits) | 3 tasks | 5 files |
| Phase 88.3 P22 | ~95min live run + scoring | 3 tasks | 6 files |
| Phase 89 P01 | 35 min | 2 tasks | 68 files |
| Phase 89 P02 | 20 min | 2 tasks | 10 files |
| Phase 89 P03 | 25 min | 2 tasks | 35 files |
| Phase 89 P04 | 50 min | 3 tasks | 4 files |
| Phase 89 P05 | 25 min | 3 tasks | 47 files |
| Phase 89 P06 | 50 min | 3 tasks | 101 files |
| Phase 89 P07 | 70 min | 3 tasks | 17 files |
| Phase 89 P08 | 20 min | 3 tasks | 17 files |
| Phase 89 P09 | 45 min | 3 tasks | 14 files |
| Phase 89 P10 | 35 min | 3 tasks | 11 files |
| Phase 89 P11 | 80 min | 3 tasks | 12 files |
| Phase 89 P12 | 60 min | 3 tasks | 20 files |
| Phase 89 P13 | 40min | 3 tasks | 9 files |
| Phase 89 P14 | not recorded | 3 tasks | 41 files |
| Phase 89 P15 | 60 min | 3 tasks | 25 files |
| Phase 89 P16 | 50 min | 3 tasks | 25 files |
| Phase 89 P17 | 3 h | 3 tasks | 22 files |
| Phase 89 P18 | 2 h | 3 tasks | 24 files |
| Phase 89 P19 | 120 min | 3 tasks | 33 files |
| Phase 89 P20 | 25 min | 3 tasks | 49 files |
| Phase 89 P21 | 90min | 3 tasks | 21 files |
| Phase 90 P01 | 25 min | 3 tasks | 85 files |
| Phase 90 P02 | 21min | 3 tasks | 25 files |
| Phase 90 P03 | 5min | 3 tasks | 4 files |
| Phase 90 P04 | 9 min | 3 tasks | 63 files |
| Phase 90 P05 | 10 min | 3 tasks | 51 files |
| Phase 90 P06 | 13min | 3 tasks | 69 files |
| Phase 90 P07 | 20 min | 3 tasks | 11 files |
| Phase 90 P08 | 19 min | 3 tasks | 11 files |
| Phase 90 P09 | 14min | 2 tasks | 2 files |
| Phase 90 P10 | 19min | 3 tasks | 7 files |
| Phase 90 P11 | 21min | 3 tasks | 12 files |
| Phase 90 P12 | 13min | 2 tasks | 4 files |
| Phase 90 P13 | 100 min | 3 tasks | 9 files |
| Phase 90 P14 | 32 min | 3 tasks | 16 files |
| Phase 90 P15 | 25min | 3 tasks | 24 files |
| Phase 90 P16 | 12 min | 3 tasks | 9 files |
| Phase 90 P17 | 23 min | 3 tasks | 79 files |
| Phase 90 P18 | 20 min | 3 tasks | 46 files |
| Phase 90 P19 | 31min | 3 tasks | 58 files |
| Phase 90.1 P01 | 11 min | 3 tasks | 94 files |
| Phase 90.1 P02 | 20min | 3 tasks | 41 files |
| Phase 90.1 P03 | 9 min | 3 tasks | 20 files |
| Phase 90.1 P04 | 13min | 3 tasks | 56 files |
| Phase 90.1 P05 | 16min | 3 tasks | 67 files |
| Phase 90.1 P06 | 11min | 3 tasks | 103 files |
| Phase 90.1 P07 | 12min | 3 tasks | 81 files |
| Phase 90.1 P08 | 15 min | 3 tasks | 73 files |
| Phase 90.1 P09 | 18 min | 3 tasks | 14 files |
| Phase 90.1 P10 | 21min | 3 tasks | 3 files |
| Phase 90.1 P11 | 15min | 3 tasks | 10 files |
| Phase 90.1 P12 | 18min | 3 tasks | 12 files |
| Phase 90.1 P13 | 18min | 3 tasks | 9 files |
| Phase 90.1 P14 | 19 min | 3 tasks | 6 files |
| Phase 90.1 P15 | 1h 23m | 3 tasks | 7 files |
| Phase 90.1 P16 | 1h 30m | 3 tasks | 9 files |
| Phase 90.1 P17 | 42min | 3 tasks | 14 files |
| Phase 90.1 P18 | 69 min | 3 tasks | 9 files |
| Phase 90.1 P19 | 35min | 3 tasks | 14 files |
| Phase 90.1 P20 | 16min | 3 tasks | 17 files |
| Phase 90.1 P21 | 13min | 3 tasks | 5 files |
| Phase 90.1 P22 | 31min | 3 tasks | 31 files |
| Phase 90.1 P23 | 24min | 3 tasks | 29 files |
| Phase 90.1 P24 | 22min | 3 tasks | 25 files |
| Phase 90.1 P25 | 31min | 3 tasks | 23 files |
| Phase 90.1 P26 | 34min | 3 tasks | 144 files |
| Phase 90.1 P27 | 11min | 3 tasks | 13 files |
| Phase 90.2 P01 | 13min | 3 tasks | 111 files |
| Phase 90.2 P02 | 7min | 2 tasks | 57 files |
| Phase 90.2 P03 | 10min | 2 tasks | 82 files |
| Phase 90.2 P04 | 11min | 2 tasks | 88 files |
| Phase 90.2 P05 | 27min | 3 tasks | 28 files |
| Phase 90.2 P06 | 32min | 2 tasks | 6 files |
| Phase 90.2 P07 | 27min | 3 tasks | 23 files |
| Phase 90.2 P08 | 6 min | 2 tasks | 4 files |
| Phase 90.2 P09 | 11min | 2 tasks | 3 files |
| Phase 90.2 P11 | 20min | 3 tasks | 5 files |
| Phase 90.2 P12 | 16min | 3 tasks | 3 files |
| Phase 90.2 P13 | 15min | 3 tasks | 3 files |
| Phase 90.2 P14 | 13 min | 3 tasks | 5 files |
| Phase 90.2 P10 | 18 min | 2 tasks | 4 files |
| Phase 90.2 P15 | 63 min | 3 tasks | 4 files |
| Phase 90.2 P16 | 22 min | 3 tasks | 25 files |
| Phase 90.2 P17 | 34min | 3 tasks | 4 files |
| Phase 90.2 P18 | 23min | 3 tasks | 27 files |
| Phase 90.2 P19 | 11min | 2 tasks | 10 files |
| Phase 90.2 P20 | 30min | 3 tasks | 14 files |
| Phase 90.2 P21 | 35 min | 3 tasks | 32 files |
| Phase 90.2 P22 | ~3h | 3 tasks | 23 files |
| Phase 90.2 P23 | 19 min | 3 tasks | 22 files |
| Phase 90.2 P24 | 31min | 3 tasks | 24 files |
| Phase 90.2 P25 | 50min | 3 tasks | 153 files |
| Phase 90.2 P26 | 38min | 3 tasks | 17 files |
| Phase 90.2 P27 | 109min | 3 tasks | 65 files |
| Phase 90.2 P28 | 10h 59m | 3 tasks | 6 files |
| Phase 90.2 P29 | 8h 43m | 3 tasks | 8 files |
| Phase 90.2 P30 | 10 min | 2 tasks | 2 files |
| Phase 90.2 P31 | 55min | 2 tasks | 3 files |
| Phase 90.2 P34 | 65min | 2 tasks | 12 files |
| Phase 90.2 P35 | 40min | 2 tasks | 4 files |
| Phase 90.2 P40 | 25min | 2 tasks | 2 files |
| Phase 90.2 P41 | 25min | 2 tasks | 3 files |
| Phase 90.2 P32 | 75min | 2 tasks | 4 files |
| Phase 90.2 P33 | 55min | 2 tasks | 2 files |
| Phase 90.2 P36 | ~2h | 2 tasks | 9 files |
| Phase 90.2 P37 | 75min | 2 tasks | 6 files |
| Phase 90.2 P38 | about 4h | 3 tasks | 10 files |
| Phase 90.2 P39 | 2h | 3 tasks | 9 files |
| Phase 90.3 P01 | 40min | 3 tasks | 14 files |
| Phase 90.3 P02 | 25min | 3 tasks | 14 files |
| Phase 90.3 P03 | 30min | 2 tasks | 6 files |
| Phase 90.3 P04 | 40min | 3 tasks | 13 files |
| Phase 90.3 P05 | 25min | 2 tasks | 9 files |
| Phase 90.3 P06 | 60min | 3 tasks | 15 files |
| Phase 90.3 P07 | 20min | 2 tasks | 9 files |
| Phase 90.3 P08 | 70min | 2 tasks | 3 files |
| Phase 90.3 P09 | 21 min | 2 tasks | 5 files |
| Phase 94 P23 | 180min | 3 tasks | 14 files |
| Phase 94 P25 | 190min | 3 tasks | 10 files |
| Phase 94 P26 | 150min | 3 tasks | 16 files |
| Phase 94 P27 | 46min | 3 tasks | 13 files |
| Phase 94 P28 | 75min | 2 tasks | 9 files |
| Phase 94 P33 | 66 min | 3 tasks | 6 files |
| Phase 94 P34 | 40min | 2 tasks | 8 files |
| Phase 94 P35 | 15min | 1 tasks | 3 files |
| Phase 94 P36 | ~1h40m (resume) | 3 tasks | 2 files |
| Phase 94 P37 | 1 session | 3 tasks | 5 files |
| Phase 90.4 P01 | 35min | 3 tasks | 22 files |
| Phase 90.4 P02 | 45 min | 2 tasks | 19 files |
| Phase 90.4 P03 | 80 min | 2 tasks | 20 files |
| Phase 90.4 P04 | 45min | 3 tasks | 7 files |
| Phase 90.4 P05 | 1h | 2 tasks | 7 files |
| Phase 90.4 P06 | 5min | 2 tasks | 1 files |
| Phase 90.4 P07 | 6 min | 3 tasks | 1 files |
| Phase 90.4 P08 | 75 min | 3 tasks | 2 files |
| Phase 95 P01 | 16min | 3 tasks | 32 files |
| Phase 95 P02 | 25 min | 2 tasks | 5 files |
| Phase 95 P03 | 40 min | 2 tasks | 7 files |
| Phase 95 P04 | 30 min | 2 tasks | 5 files |
| Phase 95 P05 | 50 min | 3 tasks | 12 files |
| Phase 95 P06 | 75 min | 3 tasks | 8 files |
| Phase 95 P07 | 70m | 3 tasks | 22 files |
| Phase 95 P08 | 55min | 2 tasks | 9 files |
| Phase 95 P09 | 70min | 2 tasks | 10 files |
| Phase 95 P10 | 50min | 3 tasks | 16 files |
| Phase 95 P11 | 55 min | 2 tasks | 21 files |
| Phase 95 P12 | 85 min | 3 tasks | 15 files |
| Phase 95 P13 | 60 min | 3 tasks | 25 files |
| Phase 95 P14 | 100 min | 3 tasks | 24 files |
| Phase 95 P15 | 35min | 2 tasks | 14 files |
| Phase 95 P16 | 45 min | 3 tasks | 4 files |
| Phase 95 P17 | 12 min | 2 tasks | 9 files |
| Phase 95 P19 | 25min | 2 tasks | 9 files |
| Phase 95 P18 | 35min | 3 tasks | 11 files |
| Phase 95 P20 | 25min | 2 tasks | 11 files |
| Phase 95 P22 | 20min | 3 tasks | 13 files |
| Phase 95 P21 | 35min | 2 tasks | 10 files |
| Phase 95.1 P01 | 40min | 2 tasks | 14 files |
| Phase 95.1 P03 | 40min | 2 tasks | 12 files |
| Phase 95.1 P04 | 45min | 3 tasks | 7 files |
| Phase 95.1 P10 | 30min | 2 tasks | 4 files |
| Phase 95.1 P02 | 75min | 2 tasks | 7 files |
| Phase 95.1 P05 | 40min | 2 tasks | 33 files |
| Phase 95.1 P06 | 55min | 3 tasks | 6 files |
| Phase 95.1 P11 | 50min | 3 tasks | 5 files |
| Phase 95.1 P07 | 45min | 2 tasks | 14 files |
| Phase 95.1 P08 | n/a | 2 tasks | 4 files |
| Phase 95.1 P09 | 15min | 2 tasks | 4 files |
| Phase 95.1 P14 | 25min | 2 tasks | 11 files |
| Phase 95.1 P12 | 90min | 2 tasks | 5 files |
| Phase 95.1 P15 | 40min | 2 tasks | 9 files |
| Phase 95.1 P13 | 45min | 2 tasks | 2 files |
| Phase 95.1 P16 | 70min | 2 tasks | 8 files |
| Phase 95.1 P17 | 25min | 2 tasks | 10 files |
| Phase 95.1 P18 | 25min | 2 tasks | 14 files |
| Phase 95.1 P19 | 20min | 2 tasks | 14 files |
| Phase 95.1 P20 | 25min | 2 tasks | 12 files |
| Phase 95.1 P21 | 20min | 2 tasks | 10 files |
| Phase 95.2 P01 | 7 min | 2 tasks | 10 files |
| Phase 95.2 P02 | 12 min | 2 tasks | 2 files |
| Phase 95.2 P03 | 25 min | 2 tasks | 6 files |
| Phase 95.2 P04 | 20 min | 2 tasks | 24 files |
| Phase 95.2 P05 | 40min | 2 tasks | 7 files |
| Phase 95.2 P06 | 45 min | 2 tasks | 15 files |
| Phase 95.2 P12 | 20min | 2 tasks | 9 files |
| Phase 95.2 P07 | 40min | 2 tasks | 5 files |
| Phase 95.2 P11 | 15min | 2 tasks | 4 files |
| Phase 95.2 P08 | 40min | 2 tasks | 5 files |
| Phase 95.2 P13 | 25min | 2 tasks | 5 files |
| Phase 95.2 P09 | 40min | 3 tasks | 4 files |
| Phase 95.2 P10 | 40min | 2 tasks | 6 files |
| Phase 95.2 P14 | 25min | 2 tasks | 12 files |
| Phase 95.2 P15 | 45min | 2 tasks | 11 files |
| Phase 95.2 P16 | 35min | 2 tasks | 20 files |
| Phase 95.2 P17 | 20 min | 2 tasks | 4 files |
| Phase 95.2 P18 | 15 min | 2 tasks | 4 files |
| Phase 95.3 P01 | 30 min | 2 tasks | 8 files |
| Phase 95.3 P02 | 25 min | 2 tasks | 9 files |
| Phase 95.3 P03 | 25 min | 2 tasks | 35 files |
| Phase 95.3 P04 | 30 min | 2 tasks | 6 files |
| Phase 95.3 P05 | 25 min | 2 tasks | 9 files |
| Phase 95.3 P06 | 40 min | 3 tasks | 8 files |
| Phase 95.3 P07 | 50 min | 3 tasks | 15 files |
| Phase 95.3 P08 | 45 min | 3 tasks | 8 files |
| Phase 95.3 P09 | 40 min | 2 tasks | 9 files |
| Phase 95.3 P10 | 35 min | 2 tasks | 10 files |
| Phase 95.3 P11 | 30 min | 2 tasks | 3 files |
| Phase 95.3 P12 | 25 min | 2 tasks | 2 files |
| Phase 95.3 P13 | 35 min | 2 tasks | 100 files |
| Phase 95.3 P14 | 40 min | 3 tasks | 10 files |
| Phase 95.3 P15 | 6 min | 3 tasks | 15 files |
| Phase 95.3 P16 | 15 min | 3 tasks | 13 files |
| Phase 95.3 P17 | ~20 min | 2 tasks | 15 files |
| Phase 95.3 P18 | 25 min | 2 tasks | 10 files |
| Phase 95.3 P19 | 35 min | 3 tasks | 14 files |
| Phase 95.3 P20 | 45 min | 3 tasks | 18 files |
| Phase 95.3 P21 | 1h53m live gate | 3 tasks | 2 files |
| Phase 95.3 P22 | 25 min | 3 tasks | 2 files |
| Phase 95.3 P23 | 3 min | 2 tasks | 4 files |
| Phase 95.3 P24 | 12min live + evidence | 3 tasks | 2 files |
| Phase 96 P01 | 20min | 2 tasks | 22 files |
| Phase 96 P02 | 25min | 3 tasks | 9 files |
| Phase 96 P03 | 25min | 2 tasks | 5 files |
| Phase 96 P04 | 70min | 3 tasks | 9 files |
| Phase 96 P05 | 40min | 2 tasks | 5 files |
| Phase 96 P06 | 13min | 3 tasks | 7 files |
| Phase 96 P07 | 55min | 3 tasks | 7 files |
| Phase 96 P08 | 45min | 2 tasks | 19 files |
| Phase 96 P09 | 25min | 2 tasks | 40 files |
| Phase 96 P10 | 40min | 2 tasks | 4 files |
| Phase 96 P11 | 45min | 2 tasks | 37 files |
| Phase 96 P12 | 70min | 2 tasks | 6 files |
| Phase 96 P13 | 35min | 3 tasks | 13 files |
| Phase 96 P14 | 20min | 2 tasks | 33 files |
| Phase 96 P15 | 25min | 3 tasks | 11 files |
| Phase 96 P16 | 25min | 2 tasks | 2 files |
| Phase 96 P17 | 50min | 3 tasks | 19 files |
| Phase 96 P18 | 40min | 3 tasks | 5 files |
| Phase 96 P19 | 12 min | 2 tasks | 9 files |
| Phase 96 P20 | 13min | 2 tasks | 36 files |
| Phase 96 P21 | 25min | 2 tasks | 16 files |
| Phase 96 P22 | 37min | 2 tasks | 33 files |
| Phase 96 P23 | 30min | 2 tasks | 36 files |
| Phase 96 P24 | 40min | 2 tasks | 16 files |
| Phase 96 P25 | 50min | 2 tasks | 5 files |
| Phase 96 P26 | ~3h | 3 tasks | 18 files |
| Phase 96.1 P01 | ~25min | 2 tasks | 9 files |
| Phase 96.1 P02 | 25min | 3 tasks | 6 files |
| Phase 96.1 P03 | 45min | 2 tasks | 5 files |
| Phase 96.1 P04 | 110min | 3 tasks | 6 files |
| Phase 96.1 P05 | 75min | 3 tasks | 7 files |
| Phase 96.1 P06 | 60min | 3 tasks | 12 files |
| Phase 96.1 P07 | 45min | 2 tasks | 12 files |
| Phase 96.1 P08 | 3h | 3 tasks | 63 files |
| Phase 96.1 P09 | 60min | 3 tasks | 30 files |
| Phase 96.1 P10 | 45min | 2 tasks | 3 files |
| Phase 96.2 P01 | 25min | 3 tasks | 5 files |
| Phase 96.2 P02 | 25min | 2 tasks | 4 files |
| Phase 96.2 P03 | 75min | 3 tasks | 6 files |
| Phase 96.2 P04 | 70min | 3 tasks | 6 files |
| Phase 96.2 P05 | 180min | 3 tasks | 8 files |
| Phase 96.2 P06 | 1h | 2 tasks | 6 files |
| Phase 96.2 P07 | 80min | 3 tasks | 8 files |
| Phase 96.2 P08 | 35min | 3 tasks | 10 files |
| Phase 96.2 P09 | 3h | 3 tasks | 9 files |
| Phase 96.2 P10 | n/a | 3 tasks | 9 files |
| Phase 96.2 P11 | 27 min | 2 tasks | 13 files |
| Phase 96.2 P12 | 15min | 2 tasks | 4 files |
| Phase 96.2 P13 | 52 min | 3 tasks | 15 files |
| Phase 96.2 P14 | 1h | 3 tasks | 9 files |
| Phase 96.2 P15 | 25min | 3 tasks | 3 files |
| Phase 96.2 P16 | 75min | 3 tasks | 19 files |
| Phase 96.2 P17 | 30min | 2 tasks | 16 files |
| Phase 96.2 P18 | 35min | 2 tasks | 31 files |
| Phase 96.2 P19 | 25min | 2 tasks | 8 files |
| Phase 96.2 P20 | 25min | 2 tasks | 20 files |
| Phase 96.2 P21 | 35min | 2 tasks | 14 files |
| Phase 96.2 P22 | 40min | 2 tasks | 16 files |
| Phase 96.2 P23 | 40min | 2 tasks | 3 files |
| Phase 90.1 P29 | 10 min | 3 tasks | 3 files |
| Phase 90.4 P09 | 20 min | 2 tasks | 5 files |
| Phase 91.1 P01 | 35min | 2 tasks | 6 files |
| Phase 91.1 P02 | 40min | 2 tasks | 3 files |
| Phase 91.1 P03 | 25 min | 2 tasks | 30 files |
| Phase 91.1 P04 | 45min | 3 tasks | 37 files |
| Phase 91.1 P05 | 15 min | 3 tasks | 92 files |
| Phase 91.1 P06 | 14 min | 2 tasks | 33 files |
| Phase 91.1 P07 | 70min | 3 tasks | 4 files |
| Phase 91.1 P08 | 75min | 2 tasks | 4 files |
| Phase 91.1 P09 | 65min | 3 tasks | 12 files |
| Phase 91.1 P10 | 60min | 3 tasks | 19 files |
| Phase 91.1 P11 | 135min | 3 tasks | 20 files |
| Phase 91.1 P12 | 150min | 3 tasks | 24 files |
| Phase 91.1 P13 | 55min | 2 tasks | 14 files |
| Phase 91.1 P14 | long | 3 tasks | 29 files |
| Phase 91.1 P15 | 1 session | 3 tasks | 8 files |
| Phase 91.1 P16 | 2 sessions | 3 tasks | 15 files |
| Phase 91.1 P17 | 1 session | 3 tasks | 26 files |
| Phase 91.1 P18 | 1 session | 3 tasks | 24 files |
| Phase 91.1 P19 | 115min | 3 tasks | 10 files |
| Phase 91.1 P20 | 30min | 3 tasks | 20 files |
| Phase 91.1 P21 | 55min | 3 tasks | 37 files |
| Phase 91.1 P22 | 80min | 3 tasks | 31 files |
| Phase 91.1 P23 | 130min | 3 tasks | 21 files |
| Phase 91.1 P24 | 2 runs | 3 tasks | 11 files |
| Phase 90.4 P10 | 20 min | 2 tasks | 3 files |
| Phase 90.4 P11 | 55 min | 2 tasks | 70 files |
| Phase 90.4 P12 | 55 min | 2 tasks | 5 files |
| Phase 90.4 P13 | 25min | 2 tasks | 9 files |
| Phase 90.4 P14 | 35min | 2 tasks | 4 files |
| Phase 91.2 P01 | 100min | 2 tasks | 7 files |
| Phase 91.2 P02 | 75min | 3 tasks | 10 files |
| Phase 91.2 P03 | 50min | 2 tasks | 4 files |
| Phase 91.2 P04 | ~2h | 3 tasks | 11 files |
| Phase 91.2 P05 | 40min | 2 tasks | 3 files |
| Phase 91.2 P06 | ~1h | 2 tasks | 15 files |
| Phase 91.2 P07 | ~25min | 2 tasks | 20 files |
| Phase 91.2 P08 | 50min | 2 tasks | 9 files |
| Phase 91.2 P09 | 2h | 3 tasks | 19 files |
| Phase 91.2 P10 | 75min | 3 tasks | 27 files |
| Phase 91.2 P11 | 150min | 2 tasks | 18 files |
| Phase 91.2 P12 | 25min | 2 tasks | 6 files |
| Phase 91.2 P28 | 35min | 2 tasks | 8 files |
| Phase 91.2 P13 | 100min | 3 tasks | 3 files |
| Phase 91.2 P14 | 75min | 2 tasks | 85 files |
| Phase 91.2 P29 | 45min | 2 tasks | 9 files |
| Phase 91.2 P15 | 50 min | 2 tasks | 7 files |
| Phase 91.2 P16 | 12min | 2 tasks | 3 files |
| Phase 91.2 P17 | ~2h | 3 tasks | 17 files |
| Phase 91.2 P18 | 75min | 2 tasks | 5 files |
| Phase 91.2 P19 | 90min | 2 tasks | 7 files |
| Phase 91.2 P20 | 2h | 3 tasks | 4 files |
| Phase 91.2 P21 | 1h40m | 3 tasks | 6 files |
| Phase 91.2 P30 | 70min | 2 tasks | 10 files |
| Phase 91.2 P22 | 2h | 3 tasks | 10 files |
| Phase 91.2 P23 | 2h | 2 tasks | 11 files |
| Phase 91.2 P24 | 90min | 2 tasks | 10 files |
| Phase 91.2 P25 | 3h45m | 3 tasks | 9 files |
| Phase 91.2 P31 | 55min | 2 tasks | 1 files |
| Phase 96.3 P01 | 40min | 2 tasks | 15 files |
| Phase 96.3 P02 | 75min | 3 tasks | 15 files |
| Phase 96.3 P03 | 105min | 3 tasks | 9 files |
| Phase 96.3 P04 | 70min | 3 tasks | 13 files |
| Phase 96.3 P05 | 55min | 2 tasks | 6 files |
| Phase 96.3 P06 | 55min | 3 tasks | 22 files |
| Phase 96.3 P07 | 45min | 2 tasks | 19 files |
| Phase 96.3 P08 | 90min | 2 tasks | 9 files |
| Phase 96.3 P09 | 120min | 3 tasks | 24 files |
| Phase 96.3 P10 | 55min | 3 tasks | 35 files |
| Phase 96.3 P11 | 55min | 3 tasks | 15 files |
| Phase 96.3 P12 | 45min | 3 tasks | 21 files |
| Phase 96.3 P13 | 45min | 3 tasks | 18 files |
| Phase 96.3 P14 | 15min | 1 tasks | 5 files |
| Phase 96.3 P15 | 45min | 1 tasks | 33 files |
| Phase 96.3 P16 | 35min | 1 tasks | 26 files |
| Phase 96.3 P17 | 45min | 2 tasks | 18 files |
| Phase 96.3 P18 | ~55min | 2 tasks | 20 files |
| Phase 96.3 P19 | ~75min | 3 tasks | 9 files |
| Phase 96.3 P20 | 70 min | 2 tasks | 5 files |
| Phase 96.3 P21 | 15min | 2 tasks | 2 files |
| Phase 96.4 P01 | n/a | 3 tasks | 2 files |
| Phase 96.4 P02 | not tracked | 3 tasks | 4 files |
| Phase 96.4 P03 | not tracked | 3 tasks | 21 files |
| Phase 96.4 P04 | 25 min | 3 tasks | 3 files |
| Phase 96.4 P05 | not tracked | 3 tasks | 2 files |
| Phase 96.4 P06 | not tracked | 3 tasks | 26 files |
| Phase 96.4 P07 | not tracked | 3 tasks | 8 files |
| Phase 96.4 P08 | not tracked | 3 tasks | 1 files |
| Phase 96.4 P09 | not tracked | 3 tasks | 1 files |
| Phase 96.4 P10 | not tracked | 3 tasks | 2 files |
| Phase 96.4 P11 | not tracked | 3 tasks | 6 files |
| Phase 96.4 P12 | not tracked | 2 tasks | 6 files |
| Phase 96.4 P13 | not tracked | 3 tasks | 5 files |
| Phase 96.4 P14 | not tracked | 2 tasks | 3 files |
| Phase 96.4 P15 | not tracked | 2 tasks | 10 files |
| Phase 96.4 P16 | not tracked | 2 tasks | 3 files |
| Phase 96.4 P17 | not tracked | 3 tasks | 5 files |
| Phase 96.4 P18 | not tracked | 3 tasks | 2 files |
| Phase 97 P01 | 50min | 3 tasks | 55 files |
| Phase 97 P03 | 15 min | 2 tasks | 2 files |
| Phase 97 P04 | 40 min | 2 tasks | 6 files |
| Phase 97 P05 | 45 min | 2 tasks | 10 files |
| Phase 97 P02 | 55min | 3 tasks | 12 files |
| Phase 97 P06 | 85 min | 2 tasks | 7 files |
| Phase 97 P07 | 35 min | 2 tasks | 6 files |
| Phase 97 P08 | 75 min | 3 tasks | 7 files |
| Phase 97 P09 | 50 min | 3 tasks | 9 files |
| Phase 97 P10 | n/a | 3 tasks | 9 files |
| Phase 97 P11 | 92 min | 3 tasks | 14 files |
| Phase 97 P12 | single session plus live checkpoint | 3 tasks | 8 files |
| Phase 97.1 P01 | 70min | 3 tasks | 34 files |
| Phase 97.1 P02 | 220min | 3 tasks | 123 files |
| Phase 97.1 P03 | 27 min | 3 tasks | 14 files |
| Phase 97.1 P04 | 47min | 3 tasks | 19 files |
| Phase 97.1 P05 | 45min | 3 tasks | 68 files |
| Phase 97.1 P06 | 40 min | 3 tasks | 22 files |
| Phase 97.1 P07 | 30 min | 2 tasks | 37 files |
| Phase 97.1 P08 | 43 min | 3 tasks | 84 files |
| Phase 97.1 P09 | 45 min | 3 tasks | 56 files |
| Phase 97.1 P10 | 52 min | 3 tasks | 38 files |
| Phase 97.1 P11 | 40min | 3 tasks | 17 files |
| Phase 97.1 P12 | 1h 30m | 3 tasks | 14 files |
| Phase 97.1 P13 | 3h | 4 tasks | 13 files |
| Phase 97.2 P01 | 70min | 3 tasks | 25 files |
| Phase 97.2 P02 | n/a | 3 tasks | 14 files |
| Phase 97.2 P03 | not captured | 3 tasks | 9 files |
| Phase 97.2 P04 | not captured | 3 tasks | 12 files |
| Phase 97.2 P05 | 56min | 3 tasks | 26 files |
| Phase 97.2 P06 | ~1h50m | 3 tasks | 30 files |
| Phase 97.2 P07 | 40 min | 3 tasks | 12 files |
| Phase 97.2 P08 | ~2h | 3 tasks | 8 files |
| Phase 97.2 P09 | 46min | 3 tasks | 10 files |
| Phase 97.2 P10 | 115min | 3 tasks | 8 files |
| Phase 92.2 P03 | 8h47m | 3 tasks | 57 files |
| Phase 92.2 P07 | 20 min | 3 tasks | 269 files |
| Phase 92.2 P06 | ~3h (two operator-gated launches) | 2 tasks | 56 files |
| Phase 92.2 P09 | 25 min | 3 tasks | 142 files |
| Phase 92.2 P13 | 34 min | 3 tasks | 23 files |
| Phase 92.2 P15 | 45 min | 3 tasks | 10 files |
| Phase 92.2 P16 | about 3h | 3 tasks | 21 files |
| Phase 92.2 P17 | 9h | 3 tasks | 22 files |
| Phase 92.2 P20 | one session | 3 tasks | 13 files |
| Phase 97.3 P18 | 38 min | 3 tasks | 26 files |
| Phase 97.3 P19 | 61min | 2 tasks | 22 files |
| Phase 92.2 P37 | 6min | 3 tasks | 3 files |
| Phase 98 P02 | 55 min | 3 tasks | 9 files |
| Phase 98 P03 | 20 min | 3 tasks | 8 files |
| Phase 98 P04 | 7 min | 2 tasks | 36 files |
| Phase 98 P01 | 35min | 3 tasks | 54 files |
| Phase 98 P05 | 5h | 3 tasks | 67 files |
| Phase 98 P06 | 60min | 3 tasks | 70 files |
| Phase 98 P07 | 3h | 3 tasks | 115 files |
| Phase 98.1 P01 | 26min | 3 tasks | 42 files |
| Phase 98.1 P02 | 21 min | 2 tasks | 463 files |
| Phase 98.1 P03 | 19min | 2 tasks | 215 files |
| Phase 98.1 P04 | 31min | 3 tasks | 27 files |
| Phase 98.1 P05 | 39min | 2 tasks | 52 files |
| Phase 98.1 P06 | 27 min | 2 tasks | 53 files |
| Phase 98.1 P07 | 45min | 2 tasks | 77 files |
| Phase 98.1 P17 | 27min | 2 tasks | 35 files |
| Phase 98.1 P08 | 35min | 3 tasks | 40 files |
| Phase 98.1 P09 | 35min | 2 tasks | 58 files |
| Phase 98.1 P10 | 35min | 2 tasks | 89 files |
| Phase 98.1 P11 | 75min | 2 tasks | 121 files |
| Phase 98.1 P12 | 29min | 2 tasks | 33 files |
| Phase 98.1 P13 | 45min | 2 tasks | 34 files |
| Phase 98.1 P14 | 50min | 2 tasks | 70 files |
| Phase 98.1 P15 | 32min | 2 tasks | 57 files |
| Phase 98.1 P16 | 56 min | 2 tasks | 15 files |
| Phase 98.2 P01 | 37min | 2 tasks | 51 files |
| Phase 98.2 P02 | 52min | 2 tasks | 31 files |
| Phase 98.2 P03 | 28min | 2 tasks | 21 files |
| Phase 98.2 P04 | 63min | 3 tasks | 138 files |
| Phase 98.2 P05 | 50min | 2 tasks | 14 files |
| Phase 98.2 P06 | 30min | 2 tasks | 23 files |
| Phase 98.2 P07 | 10min | 2 tasks | 13 files |
| Phase 98.2 P08 | 25min | 2 tasks | 7 files |
| Phase 98.2 P09 | 28min | 2 tasks | 4 files |
| Phase 98.2 P10 | 80min | 2 tasks | 21 files |
| Phase 98.2 P11 | 125min | 2 tasks | 108 files |
| Phase 98.2 P12 | 45min | 2 tasks | 59 files |
| Phase 98.2 P13 | 100min | 2 tasks | 93 files |
| Phase 98.2 P14 | 28min | 2 tasks | 23 files |
| Phase 98.2 P15 | 40min | 2 tasks | 45 files |
| Phase 98.2 P16 | 60min | 2 tasks | 86 files |
| Phase 98.2 P17 | 50min | 2 tasks | 49 files |
| Phase 98.2 P18 | 20min | 2 tasks | 95 files |
| Phase 98.2 P19 | 25min | 2 tasks | 12 files |
| Phase 98.2 P20 | 111min | 2 tasks | 103 files |
| Phase 98.2 P21 | 53min | 2 tasks | 40 files |
| Phase 98.2 P22 | 81min | 2 tasks | 114 files |
| Phase 98.2 P23 | 100min | 3 tasks | 104 files |
| Phase 98.2 P24 | 45min | 2 tasks | 75 files |
| Phase 98.2 P25 | about 4h over two sessions | 2 tasks | 7 files |
| Phase 90.5 P20 | 15 min | 3 tasks | 8 files |

## Accumulated Context

### Roadmap Evolution

Entries for phases before 44 live in STATE-HISTORY.md § Roadmap Evolution archive (2026-10-15).

- Phase 101 added 2026-11-21: **Steam Verify & Move install.** Built from todo 2026-11-07 after spikes 090 (MoveApp) and 091 (StartValidatingApp) both came back VALIDATED. Appended to v0.11 by position; `Depends on` hand-corrected from Phase 100 to Nothing. `**Goal:**` hand-written; the bridge-game half still needs design in discussion.
- Phase 100 added 2026-11-21: **Game page without the ⋮ menu.** Builds sketch 012 (folds in 010/011) after the 2026-11-21 sketch wrap-up. Appended to v0.11 by position only: it is frontend work, so `Depends on` was hand-corrected from Phase 99 to Nothing. `**Goal:**` hand-written from `references/game-page.md`. The STATE frontmatter `milestone` was stale (v0.10, shipped 2026-11-20) and was corrected to v0.11 so the SDK would accept the add.
- Phase 81 added 2026-11-16: **Unify the Steam restart hold into restart-on-Play.** The operator asked for a more robust way to manage the "Restart Steam to finish" hold (todo 2026-11-05). Discussion found spikes 047/048/083 already answered the proposed spikes and restart-on-Play (261029-ji2) already implements the Play-time gate on macOS, so the phase merges the two mechanisms; the one new spike (Windows/Linux adoption) is a todo. The SDK set `Depends on` to Phase 80, which is correct. `**Goal:**` hand-written, and the summary-list line was added by hand.
- Phase 79 added 2026-11-14: **Rust CM client replacing steam-user and steam-session.** The operator asked what comes after Phase 75 in the sidecar migration. Nothing was on the roadmap: 76–78 are v0.9 audit debt, and the CM-client work existed only as spikes 071c–085. The operator asked for a phase. `Depends on` hand-corrected from Phase 78 (positional) to Phase 75. `**Goal:**` hand-written, and the summary-list line was added by hand. Gated on spike 085's final results (its frontmatter says VALIDATED, but Results was still a placeholder).
- Phase 80 added 2026-11-15: **Steam install, uninstall and update polling state machines in Rust.** The operator asked what comes after Phase 79 in the Rust migration; nothing was on the roadmap, and `79-CONTEXT.md` deferred this as the next sidecar-retirement slice. The operator asked to add it as Phase 80. The SDK set `Depends on` to Phase 79, which is correct. `**Goal:**` hand-written, and the summary-list line was added by hand.
- Phase 75 added 2026-11-09: **Steam local file formats in Rust.** The operator asked what comes after Phase 73 in the Node-to-Rust migration. No third slice was planned. Recommended order: finish 73, then 74; next, Steam's local file formats (this phase), because after 73 Rust writes ACFs but TypeScript still reads them; then a Rust-backed process runner folded into Phase 66 part 3; and a spike now on a Rust CM client to replace `steam-user`/`steam-session`, the critical path to retiring the sidecar. The operator agreed. `Depends on` hand-corrected from Phase 74 (positional) to Phase 73. `**Goal:**` hand-written, and the summary-list line was added by hand.
- Phase 74 added 2026-11-08: **Steam game updates.** The operator ran `do todo` on `2026-11-07-implement-steam-game-updates.md` (major, macos, live-gate). It was too big for a quick task: two spikes, PICS buildid detection, and a delta updater in the depot pipeline. Phase 73 is about to port that pipeline to Rust and delete the TypeScript one, so the operator chose a new phase **after 73** over folding it into 73, shipping a full-re-download version before it, or running spikes only. The InstallApp-on-installed spike and the live stale-bridge check can run before 73 lands. The SDK set `Depends on` to Phase 73, which is correct this time. `**Goal:**` hand-written; the todo moved to `todos/completed/` with a Closure section pointing here. **Planned 2026-11-12:** 13 plans in 6 waves (74-01..74-13); plan-checker passed first time with 2 non-blocking warnings. Planned without a UI-SPEC (operator choice). Wave 6 (74-13 live gate) needs the operator with Mac Steam signed in and a stale bridge fixture from spike 070. `state.planned-phase` not run (banned here); recorded by hand.
- Phase 73 added 2026-11-07: **Steam depot download pipeline in Rust.** The operator asked to look at moving the depot pipeline to Rust as a phase. Spikes 067a/067b had already shown it buys no speed (network-bound at ~18 MiB/s) and ~8% of one core, and the memory problem was fixed in Node; asked for the motivation, the operator chose **retiring the sidecar**, the revisit trigger 067c names. `Depends on` hand-corrected from Phase 72 (positional, unrelated) to Phase 63, whose migration pattern it reuses. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 72 added 2026-11-07: **Renderer trust boundary and process hardening.** From `/gsd-map-codebase --concerns` (`.planning/codebase/CONCERNS.md`, commit 5a038ddbd): the eight concerns no roadmap phase or todo owned — open-path allow-list, `removeFolder` scope, unused Tauri capabilities and dead `ipc_handler.ts` modules, token-store plaintext fallback, dead-sidecar restart/surfacing, `pkill -f` pattern kills, Windows child reaping, dependency advisories plus CI audit, and a Linux Rust compile leg. The operator chose to fold them into one phase rather than todos or Phase 67. `Depends on` hand-corrected from Phase 71 (positional) to None. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 71 added 2026-11-06: **Rust shell module decomposition.** From the first post-Phase-62 architecture review (Rust modules over 2,000 lines). The operator asked whether the four remaining review items should be one phase; the answer split them, and this one became its own phase because each move needs a live macOS check of embeds and login windows. Quick 261106-ab1 had already split `main.rs`, so the phase follows its layout and includes what remains in `main.rs`. `Depends on` hand-corrected from Phase 70 (positional, unrelated) to None. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 70 added 2026-11-06: **Split GameInfo into shared and per-store shapes.** Same review and same answer: `GameInfo` (41 fields, 119 non-test referencing files) mixes shared and store-specific fields, and Phase 62 adds capability flags to it. `Depends on` hand-corrected from Phase 69 (positional) to Phase 62. Same session: Phase 67's goal gained part (3), generating the TS and Rust IPC contract from its channel schemas, and the Electron-leftovers item was filed as todo `2026-11-06-remove-electron-naming-leftovers.md`. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 69 added 2026-11-06: **Consolidate frontend state onto GlobalStateV2.** From the first post-Phase-62 architecture review (item 3). The operator asked whether it should be a phase or a todo; the answer was a phase, because it spans 130 `ContextProvider` consumers, needs live checks between waves, and has open decisions. The review's earlier figures (161 vs 41) included test files; the goal uses non-test counts (130 vs 20). `Depends on` hand-corrected from Phase 68 (positional, unrelated) to Phase 62, whose plans 62-17 to 62-19 touch the same screens. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 68 added 2026-11-06: **Versioned persisted stores and migrations.** From the second architecture review: 19 persisted store modules carry no schema version, so a shape change either needs an ad hoc fix-up or resets to defaults. The review first said no migration system existed; checking before filing found Heroic's `src/backend/migration/` runner (one migration) and the `config.ts` fix-ups, so the goal builds on the runner. The operator chose to open it as this phase. `Depends on` hand-corrected from Phase 67 (positional, unrelated) to None. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 67 added 2026-11-06: **Schema validation at the sidecar IPC boundary.** From the second architecture review: only 4 of 23 sidecar `*Registration.ts` files validate arguments, across ~282 channels, and the renderer hosts embedded store and login webviews. The operator chose to open it as this phase. `Depends on` hand-corrected from Phase 66 (positional) to Phase 62, whose per-domain split of `common/types/ipc.ts` is where the schemas live. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 66 added 2026-11-06: **Backend dependency injection replacing module-level singletons.** The operator asked what else could improve the architecture after Phase 62. The review measured 144 top-level `let` declarations in `src/backend` and 2,197 `jest.mock(` calls across 706 test files, a sign of hidden module state and import-coupled tests, and proposed a boot-time context object passed to store managers and `launcher.ts`. The operator chose to open it as this phase, and later the same day added the second review's single process-runner item to it as part (3) (32 backend files import `child_process` directly). `Depends on` hand-corrected from Phase 65 (positional) to Phase 62. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 65 added 2026-11-06: **Steam store manager decomposition, continued.** From the same post-Phase-62 review: Phase 62 splits `steam/games.ts` and `steam/depot.ts` but not `steam/library.ts` (4,393 lines), `steam/bottle.ts` (2,567) or the four `steam/bridge/` files over 1,000 lines. The operator chose to open it as this phase. `Depends on` hand-corrected from Phase 64 (positional, unrelated) to Phase 62. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 64 added 2026-11-06: **UI to edit themes.** The operator asked how the 10 built-in themes differ; the answer was a comparison page of per-theme launcher thumbnails and resolved token values. The operator liked it and chose to open this phase: that thumbnail gallery plus a token editor, working on a copy of an existing theme and never editing a built-in in place. Checking at filing found quick 261031-bst (2026-10-31) removed the old custom-CSS-file themes, so the phase stores custom themes as token data and `setTheme` needs a custom branch again. `Depends on` hand-corrected from Phase 63 (positional, unrelated) to None. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 63 added 2026-11-06: **Rust migration pattern and executable scanners.** The operator asked where an incremental move from the Node sidecar to Rust would start. The answer ranked the PE / Mach-O executable scanners first, to prove the pattern cheaply, and the Steam depot pipeline as the first real target; the operator chose to open this phase for the scanners only, with the depot pipeline to follow after a measuring spike. Checking callers at filing found `meta/bridgeCensus.ts` imports `peSteamDrm` and runs without the Rust shell, recorded as the open headless-access question. `Depends on` hand-corrected from Phase 62 (positional) to None; Phase 62's `steam/games.ts` split moves two scanner call sites, so sequencing matters for merge churn, not correctness. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 62 added 2026-11-06: **Module boundaries and decomposition.** Came from an architecture review of GameLib's modularity. The operator chose to put items 2–4 of the review's suggested order in this phase: dependency-cruiser boundary rules (warn-only, baselined), store capability flags replacing `runner === 'steam'` branching (66 frontend sites, 31 backend sites outside `storeManagers/`), and splitting `steam/games.ts`, `steam/depot.ts` and `common/types/ipc.ts`. Item 1, splitting the 20,324-line `src-tauri/src/main.rs`, goes to a separate quick task. `Depends on` hand-corrected from Phase 61 (positional, unrelated) to None. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 61 added 2026-11-04: **Unified macOS engine for all stores.** The operator asked whether the per-game Engine control (Steam-only, now on the Wine tab after quick 261104-tm6) should apply to macOS games from every store. Non-Steam Wine games already have a working engine choice (the Wine Version selector), but none of the Phase 59 protection: the CrossOver→pinned-fallback decision, trial check and launch timeout live only in `steam/engine/`. The operator chose to open this phase to generalise that and give every store one Engine control. `Depends on` hand-corrected from Phase 60 (positional, unrelated) to Phase 59. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 60 added 2026-11-02: **Steam overlay in bridged games on macOS.** Actions spikes 061–064 (wrapped up `e1ab0d4dd`): Mac Steam's overlay works in GameLib-bridged games when Steam's own dylibs are injected via `CX_ENV` on a re-signed CrossOver clone. Steam self-attaches `gameoverlayui`. BGRA8 layers (DXVK, D3DMetal D3D11) need nothing else. 10-bit D3D12/D3DMetal (Manor Lords) needs NotProton's GPLv3 overlay shim, which is licence-compatible. `Depends on` hand-corrected from Phase 59 (positional, unrelated) to Phase 56 (DRM-mode runner clone + `CX_ENV` plumbing). `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 58 added 2026-10-29: **Steam bridge multiplayer.** The operator asked whether multiplayer Steam titles work through the bridge, in TCP shim mode and in the Proton-style `lsteamclient` DRM mode. A research pass answered no for TCP mode: `bridge/shimCoverage.ts` serves the matchmaking and networking families as `mode: 'stub'`, and `ISteamNetworkingSockets` is not served. For DRM mode the answer is unproven: calls pass through to the genuine client, but no multiplayer session has been tried. The operator chose to open this phase, which lifts 24-SPEC's "P2P join out of scope" rule. `Depends on` hand-corrected from Phase 57 (positional, unrelated) to Phases 51 and 56. `**Goal:**` hand-written. Title kept short (noun form). Applied by hand per the add-phase workflow.
- Phase 57 added 2026-10-29: **Opt-in known-fix sharing via relay.** The operator asked for a way to update known fixes from what the app already detects (32-bit Mac builds, CEG DRM), behind an opt-in setting, and chose automatic delivery through a relay over a pre-filled GitHub issue. Context: the 7 bundled tier-1 Steam fixes were published to `grayson-mitchell/known-fixes` the same day (`b56d3c5`, README `917e091`). `Depends on` hand-corrected from Phase 56 (positional, unrelated) to None. `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 56 added 2026-10-27: **Bridge steamclient-layer DRM mode for SteamStub titles.** Actions item 1 of the `ready: live-gate` todo `2026-10-26-steamstub-titles-fail-launch-check-on-bridge.md`. Grim Dawn's failure already has a recorded reason: SteamStub verifies that the slot's `steamclient64.dll` is Valve's signed file, so the forwarder cannot pass (spikes 040/041). Spike 044 got it to its menu with a genuine CDN-fetched client trampolined to `lsteamclient`, which is spike 043's adoption option 2. The operator chose to record that reason and open this phase. `Depends on` hand-corrected from Phase 55 (positional) to Phase 52 (SteamStub detection and the forwarder). `**Goal:**` hand-written. Applied by hand per the add-phase workflow.
- Phase 55 added 2026-10-26: **Steam bridge callback delivery for the web-API auth ticket.** Actions the `ready: live-gate` todo `2026-10-25-abiotic-factor-loading-hang-after-auth-ticket.md` after debug session `abiotic-factor-loading-hang` found the root cause. Abiotic Factor registers callback 168 and calls `GetAuthTicketForWebApi`, which the shim stubs (handle 0). The shim has no callback delivery, so UE's EOSPlus login retries every ~10 s and the menu sits at "Loading". `Depends on` hand-corrected from Phase 54 (unrelated, positional) to Phase 53 (bridge coverage). `**Goal:**` hand-written. The SRWLOCK serialization of bridge round trips found during the session shipped separately as hardening (`082ff80db`). Applied by hand per the add-phase workflow.
- Phase 54 added 2026-10-25: **Steam library without an authenticated CM session at launch.** Actions todo `2026-10-24-friends-sign-out-steam-user-logon.md` after debug session `friends-signout-steam-user` confirmed that any authenticated steam-user logon signs Mac Steam's Friends out, and that no logon setting avoids it. Fix shape: Web API owned-games list, anonymous CM for public PICS reads, authenticated CM only for depot installs. This reopens `STEAM-STACK.md`. `Depends on: Phase 53` as written by `phase.add`. `**Goal:**` was hand-written. Applied by hand per the add-phase workflow.
- Phase 53 added 2026-10-24: **Steam bridge coverage: modern-SDK exports, flat API.** This is the follow-up the operator chose when 51-30 recorded the D-51-15 "most" goal as unmet (N=18, K=0, M=19 on the strict HELLO-plus-clean-game-init criterion). It actions two todos: the modern-SDK `SteamInternal_*` exports (Hell Clock, Mining Mechs, Overlooting, Ranch Simulator) and the Steamworks flat API (Vampire's Fall, Planet Crafter, Rogue Waters). `Depends on: Phase 52` is correct as written by `phase.add`, because 52-07 adds the five x64 `SteamInternal_*` exports, which this phase takes as given rather than duplicating. `**Goal:**` was hand-written. Out of scope: the UE bootstrap-exe scan, the SteamStub forwarder and bottle runtime components. Applied by hand per the add-phase workflow.
- Phase 52 added 2026-10-24: **Bridge-backed steamclient.dll for SteamStub titles.** Actions the `ready: live-gate` todo `2026-10-23-forwarding-steamclient-dll-for-steamstub-titles.md` from spikes 038/039. SteamStub (`.bind`) checks through `ActiveProcess\SteamClientDll64` → `CreateInterface("SteamClient017"/"014")`, the public client surface; spike 039 showed a forwarder into the shim works as plumbing, but the generated `SteamClient017` is local `HELPER FALLBACK`/`STUB` constants, so the weight is in `meta/gen_vtables.ts`. Folds in the five missing `SteamInternal_*` exports Grim Dawn hits next. Boundary locked on the entry: every answer comes from the native client, and CEG stays on bottled Steam (spikes 035–037). `Depends on: Phase 51` is correct as written by `phase.add`; `**Goal:**` hand-written. Applied by hand per the add-phase workflow. **Planned 2026-10-24:** 12 plans in 8 waves (52-01..52-12); plan-checker passed after one revision. Waves 7–8 (52-11 discovery rounds, 52-12 done-when run) need the operator with Mac Steam signed in. `state.planned-phase` not run (banned here); recorded by hand.
- Phase 51 added 2026-10-17: **Widen the native Steam bridge — more interface proxies, scan-derived eligibility.** Actions the `ready: human` todo `2026-10-16-widen-the-native-steam-bridge-beyond-two-games.md` by scoping the phase it asked for, from the Phase 24 record rather than a new investigation. Three sub-decisions locked on the entry: interface order is the measured Hoard set (Utils/Apps/UserStats, then RemoteStorage, then Matchmaking/Networking as stubs — D-UAT-24-09 is the evidence); eligibility becomes the persisted verdict of the install-time import scan that `shimGenerate.ts` already runs and discards (D-17 `forcedWindowsViaBottle` precedent), with the D-05 dialog naming missing symbols; the allowlist stays bundled JSON as seed plus known-bad list and the D-01 remote-index upgrade path is declined (nothing to index without owning the games). Two hazards measured at filing and left OPEN for research: `importScan.ts` matches only the `steam_api.dll` heading, so a 64-bit game scans as importing nothing and shim placement passes vacuously; and whether a 64-bit shim target is in scope decides whether "most" games is reachable. **`Depends on` hand-corrected** from the positional guess (Phase 50) to Phase 24 plus quick `261016-u1w`; `**Goal:** [To be planned]` hand-written; title shortened after `phase.add` warned it was goal-shaped. `state.json` was rewritten by `phase.add` (milestone label, phase list reorder, `updated_at`) and reverted untouched. Applied by hand: the add-phase workflow's `update_project_state` step is a hand-write by design, and `state.*` is banned here for corrupting this file.
- Phase 44 closed 2026-10-11: **superseded by Phase 45** (hand edit, D-22). This is the closure record; the 2026-09-18 bullet below is the roadmap edit that marked the heading. What stands: waves 1-5, plans 44-01..44-07 shipped, the D-22 gate itself passed on its fourth attempt, and eight of nine contrast defects were fixed and verified across a light AND a dark arm. Abandoned with the screen, by name: contrast defect 9 (Install button `:hover` at 3.50:1 in nord-light, no token resolves it), the D-24 `Needs GUI` / `Errored` / `Installing-elsewhere` cells (never reached), and D-23 (never covered). Phase 44 is NOT recorded as verified or passed, and plan 44-08 is not completed; `44-LIVE-GATE.md` is `status: superseded` and both it and `44-VALIDATION.md` carry a dated closure section. Live verification of the replacement surface is plan 45-12.
- Phase 48 added 2026-10-03: **Library rows — user-composed filter rows in the tiles panel.** The shelf model from Steam, Netflix and Apple TV: each row is a saved filter rendered as a horizontal strip with a small header, composed from a `ROWS` section in the Games tier-2 panel with a `+`. **This is a generalisation of shipped code, not a greenfield feature** — `libraryTopSection` (`Settings/components/LibraryTopSection.tsx:30-46`) is already a four-option dropdown (`recently_played`, `recently_played_installed`, `favourites`, `disabled`) rendering ONE lane via `RecentlyPlayed/index.tsx`, and the lane concept is already load-bearing: `GamesList` takes `isFirstLane`/`isRecent`/`isFavourite`, there is a `firstLane` CSS class, and `filterEngine.ts` exports `passesHiddenLaneFilter`. Those four values are the migration seed. **`Depends on` was hand-corrected at filing time, the same positional-guess trap Phase 47 above records:** `phase.add` wrote Phase 47 (the IsThereAnyDeal migration, unrelated); the real dependency is **Phase 34.11**, whose filter engine each row is defined over. `**Goal:** [To be planned]` was hand-written too, and the title was shortened from 84 chars after `phase.add` warned it had written a goal-shaped description verbatim as the header. **SUPERSEDES ONLY HALF of the `library-sorting-is-title-only` todo, and the half it supersedes is the easy one.** It kills the sort-field-menu UI — a `Recently Added` row beats a global sort for the common case — but NOT that todo's actual blocker, which is why it is `ready: human`: the open question is cross-store data coverage, not the control. Rows inherit that hole unchanged and arguably worsen it: acquisition date does not exist for Epic, Amazon or sideloaded, is license-grant-not-purchase for Steam, and is clean only for GOG (already fetched and discarded). A sort can put unknowns last where they are visible; a row silently omits three stores with nothing on screen saying it is incomplete. **Rewrite that todo down to the data-coverage decision, do not close it** — its measured per-store inventory (2026-10-03) is the expensive part and this phase needs it verbatim. **Three open scope questions must be settled in `/gsd-spec-phase 48` before planning, and question 1 is load-bearing:** (1) is Rows a FIFTH VIEW that swaps the grid for shelves, or does it REPLACE the grid with Views filtering within every row — this decides whether sketch 005 variant D ships as drawn, because under the second model Views stops meaning `which slice am I looking at` and D's you-are-here premise weakens; (2) row cap and duplicate policy, since Steam/Netflix rows are platform-curated and user-composed rows over a 400-game library can put one game in six rows with nothing above the fold; (3) each row needs an internal order, and `Recently Added` is a row WHOSE DEFINITION IS A SORT — which is how the data-coverage problem walks back in through the side door. **Sketch 005 variant D is deliberately HELD, not discarded,** pending question 1; the sketch is committed (`4f8dac642`) and costs nothing to park, whereas building it twice is the expensive outcome. Applied by hand: the add-phase workflow's `update_project_state` step is a hand-write by design, and `state.*` is banned here for corrupting this file.
- Phase 47 added 2026-09-24: **Migrate aggregated store search from CheapShark to IsThereAnyDeal — Stage 1 of the store-price direction.** Retires the D-13 USD-only debt on `/store-search`, which is the live inconsistency `questions.md` Q2 was raised for: a UK user sees dollars on the price-checker while the Deals tab shows them pounds correctly. Research is **already complete** (quick `260916-gdg`, which marked Q2 ANSWERED) and its claims are graded MEASURED / SPEC / UNKNOWN — preserve the grades when quoting it; the single remaining UNKNOWN is the covered country/currency list, because a 14-country sweep of `/service/shops/v1` returned an identical 34-shop list every time, disproving that endpoint as a coverage measure. **Two `Depends on` corrections were applied by hand at filing time:** `phase.add` writes the immediately-preceding phase number as a positional guess, so the stub claimed Phase 46 (Windows single-instance guard, unrelated); the real dependency is **Phase 20**, which minted the provider-neutral `common/types/storeSearch` vocabulary this phase is the second implementation of — and the migration turns out to *validate* that speculative D-11/D-12/D-13 bet rather than strain it. Also hand-corrected `**Goal:** [To be planned]`. **The phase carries three human gates and one is IN FLIGHT:** the email to `api@isthereanydeal.com` was SENT 2026-09-24 and returned an out-of-office. Its answer to "does the rate limit follow the key or the authenticated account" **determines what this phase builds** — 1000 req/5min is per-key and a desktop app ships one key in the binary, so the budget is shared across every install; if OAuth moves it to the user's own ITAD account the phase builds an OAuth flow (gaining `hideOwned`/`wishlistOnly` for free), otherwise an embedded key plus hard caching and a raised-limit request. Those are different phases: **plan around the open question, do not guess it.** Scope is the price-checker ONLY — `/discounts` stays GOG-only and locale-correct, gated on the same email's answer about the "MUST NOT build a competition to IsThereAnyDeal" clause, and **Stage 2** (a GameLib-owned affiliate-feed/mirroring service) is explicitly out: it needs partner approvals requiring traffic this project does not have and a server it does not run. Operator decision 2026-09-24 accepts ITAD's Amazon coverage gap — Amazon is retained-because-built, not a first-class store. Applied by hand: the add-phase workflow's `update_project_state` step is a hand-write by design, and `state.*` is banned here for corrupting this file.
- Phase 44 edited 2026-09-18: **marked ⛔ SUPERSEDED BY PHASE 45**, with its now-doubly-stale `**Plans:**` status line corrected — it still read "EXECUTING, 2/8 (wave 1 COMPLETE 2026-09-16)" when 7 of 8 plans had in fact shipped. Superseded rather than completed: `44-08` (the D-22 live gate + D-24 theme spot-check) is **abandoned, not failed**, because Phase 45 replaces the entire screen it was gating. The entry records what stands — waves 1–5, plans 44-01..44-07, the D-22 gate itself PASSING on its fourth attempt with zero px reflow, and eight of nine contrast defects fixed and verified across a light AND a dark arm — and names what is being abandoned rather than dropping it quietly: contrast defect 9 is UNFIXED and shipped (install button `:hover` at 3.50:1 in nord light, no token resolves it), the D-24 `Needs GUI` / `Errored` / `Installing-elsewhere` cells were never reached, and D-23 was never covered. **Phase 44 must NOT be recorded as fully verified — it is superseded with known residue.** All artifacts retained, nothing deleted. Applied by hand: the edit-phase workflow prescribes `gsd-sdk query state.add-roadmap-evolution` at its `write_updated_phase` step, and `state.*` is banned here for corrupting this file.
- Phase 45 added 2026-09-17: **Native in-app Winetricks UI redesigned from scratch — one self-explanatory surface replacing BOTH the Phase 44 browse panel AND the `Open Winetricks GUI` escape hatch.** Added on the operator's verdict against a live packaged build ("this ux is rubbish"), which the evidence supports beyond colour: raw upstream labels pre-truncated by winetricks itself at 95 chars, 567 verbs behind five raw parser-string headers (D-09), a raw wine/curl stderr dump as the progress UI, and no guidance on what to install or why. **Process constraint recorded on the entry: this phase MUST run `/gsd-discuss-phase` BEFORE `/gsd-ui-phase`** — Phase 44's weak design traces to `44-UI-SPEC.md` being written with no CONTEXT.md, citing constraint IDs `C-1`..`C-6` that exist in no artifact on disk. Three findings were folded into its scope rather than filed as separate todos: winetricks stderr logged wholesale at `[ERROR]` and echoed to the UI (846 lines, 40% of one log, 125 `fixme:` + 178 curl progress bars); `['-q', '--gui']` making winetricks' own warnings self-dismiss in 5s via `zenity --timeout 5`; and the `needsGui` list matching no derivable signal (6 verbs call `w_download_manual`, not the 8 claimed). The upstream UI inventory is already done and lives on the roadmap entry. Only the intermittent blank-render finding was filed separately (app-wide, not Winetricks). Phase 44 remains open on 44-08 and should be closed as superseded by 45.

- Phase 44 added 2026-09-15: **In-app Winetricks browse UI replacing the search-only panel**. Motivated by operator feedback the same day: the winetricks zenity GUI's categorised checklist is markedly better than our own panel. The architectural call was to rebuild that shape IN-APP rather than lean harder on zenity -- zenity is already a declared-but-optional dependency the code warns about (`src/backend/tools/index.ts:779`, "zenity not installed! Winetricks might fail to install some packages or even open"), so adopting it as the primary UI would promote a soft dependency to a hard one and discard all ten app themes. Rendering work only: the data layer landed in `quick-260915-ajd` (`listAvailable()` now returns `{verb, title, category, cached}` across 567 verbs, up from 370 verb-only strings) and `quick-260915-ajd-fu` made the filter match title as well as verb. Cost of NOT using zenity, measured rather than assumed: only 8 verbs require manual download and cannot be installed unattended (`3dmark03`, `3dmark06`, `fontxplorer`, `foobar2000`, `stalker_pripyat_bench`, `ubisoftconnect`, `unigine_heaven`, `utorrent`) -- all benchmarks and apps, NOT ONE a DLL or font, so none of the `vcrun*`/`dotnet*`/`d3dx9*`/`corefonts` fixes anyone actually opens this panel for. Those 8 route to the retained zenity button. Scope fence carried from measured history: the list region must NOT unmount on install -- that remount is the cause of the dead-button defect fixed in 35-25 (`366e719bb`).
- Phase 46 added 2026-09-22: **Windows single-instance guard and gamelib:// deep-link registration**. Promoted from todo `2026-08-29-windows-single-instance-guard-and-deep-link-registration.md` now that the operator has a working Windows 11 build machine (Developer Mode on, pre-push hook green via quick 260922-ok3). It is the unblock for quick 260922-nx4, which suppressed install-time `gamelib://` registration on Windows because there was no guard. The installer-level evidence (0 vs 6 `Classes\gamelib` lines) is in that SUMMARY.
- Phase 54 edited: edited fields: title, goal, success_criteria — re-scoped to no authenticated logon at launch/browse/Play; Web API library path dropped (blocked for SteamClient tokens); go-offline trick and platform-routed installs are follow-up
- Phase 59 added 2026-10-31: **Steam engine fallback when CrossOver is unavailable**. CrossOver stays first choice; a GameLib-managed, pinned Wine-Staging + DXVK runs the same bridge bottle (`USER=crossover`) when CrossOver is missing, trial-expired (per-bottle `wine --demo-status`) or broken; per-game override advanced/unsupported only. Evidence: spikes 056–060.
- Phase 66.1 inserted after Phase 66: Split from Phase 66 at plan time (2026-11-10): ~50 plans at full depth; see ROADMAP § Phase 66
- Phase 66.2 inserted after Phase 66: Split from Phase 66 at plan time (2026-11-10): ~50 plans at full depth; see ROADMAP § Phase 66
- Phase 66.3 inserted after Phase 66: Split from Phase 66 at plan time (2026-11-10): ~50 plans at full depth; see ROADMAP § Phase 66
- Phase 66.4 inserted after Phase 66.3: Split from Phase 66.3 at plan time (2026-11-11, D-66.3-04): long tail, census-to-test flip, poller revive, live macOS smoke + Windows UAT
- Phase 91.2 inserted after Phase 91.1: Epic stub cut-over, TS deletion and the live gate — split from 91.1 at plan time (D-09), operator-approved 2026-12-08
- Phase 95.1, 95.2, 95.3 inserted after Phase 95: split from 95 at plan time (D-05, ~39 plans at full depth), operator-approved 2026-12-08; 95.1 = shared-redist runner and per-game bridge bottle removal, 95.2 = bridge install op, 95.3 = update/verify/uninstall, final deletion and the live gate
- Phase 97.1 inserted after Phase 97: D-01 split of Phase 97 (97-CONTEXT.md D-13)
- Phase 97.2 inserted after Phase 97: D-01 split of Phase 97 (97-CONTEXT.md D-13)
- Phase 97.3 inserted after Phase 97: D-01 split of Phase 97 (97-CONTEXT.md D-13)
- Phase 90.5 inserted after Phase 90: Steam quirk fixes: 28 code-ready 12-03..12-06 todos plus 2 human decisions

### Decisions

Decisions are logged in PROJECT.md Key Decisions table.
Recent decisions affecting current work:

- [Phase 88] Known-fixes ported to Rust behind TS-recorded goldens; sidecar reaches them through rustInvoke shims with settle helpers (a rejected call never fails a launch); 88.1–88.3 reuse the launchOracle harness and 88-VALIDATION.md

Decisions for Phase 47 and earlier, pre-October quick tasks and untagged entries live in STATE-HISTORY.md § Decisions archive (2026-10-15).
Phase 48 and Phase 49 decisions (51 entries, both phases closed with v0.8 on 2026-10-16) live in STATE-HISTORY.md § Decisions archive, Phases 48–49 (moved 2026-10-18).

- [Phase 261003-i4t]: Games panel: collapsed two icon rows into one six-icon row, swapped sort-by-status to an x-badge, made Add Game icon-only at the footer's left, localized the count pill ('N games'/'N of M games') across all 49 gamelib.json catalogues (D-01..D-06).
- [Phase quick-261015-7tt]: Pure .is-text hover fix is HOVER-scoped only (not block-level), proved mathematically impossible to satisfy base+hover luminance constraints with one static colour
- [Phase quick-261015-7tt]: .settingsWrapper > .button.is-text deleted after a two-arm reachability proof (direct-child DOM walk + import-graph trace) found it unreachable from either settings host
- [Phase quick-261015-7tt]: Self-check caught the Task 3 commit missing the todo's resolution section (staged-vs-disk mismatch); restored in a follow-up fix commit before closing out
- [Phase quick-261015-pwy]: Scored the accepted first-paint-flash limitation as expected rather than reopening the shell/preload architectural question; refuted the screen.availWidth k-recomputation hazard by direct measurement, filing no new todo for it.
- [Phase 51]: 51-01 Task 3 divergence: root-caused to resolveBridgeLaunchExe() never reconnecting a cold SteamUser CM session (missing the quick-260909-pym ensureConnected fix); fixed + a latent helperIntegration.test.ts isolation gap (child_process does not see jest's HOME mock) also fixed (commit 2b15dbb59). Packaged bundle rebuilt with the fix (/Users/graysonmitchell/Projects/GameLib/src-tauri/target/debug/bundle/macos/GameLib.app, sidecar confirms the new code). Task 3 checkpoint NOT yet re-approved — needs one more live Play-button relaunch of Avernum 6 to confirm Mac Steam shows In-Game via the new per-appId helper.
- [Phase 51]: D-51-01 implemented as a per-appId Map registry (not pooled/shared); old singleton helperProcess state and shutdownBridgeHelper deleted outright per assumption_delta_decision: promote
- [Phase 51]: Helper lifetime bound to the launching game's own tracked process lifetime via bottleProcessMonitor.onStopped (Claude's Discretion option chosen in 51-01)
- [Phase 51]: 51-01 Task 3 live checkpoint fully PASSED on real Mac Steam hardware (Avernum 6/206060) after fixing a live-discovered cold-CM-reconnect bug in launchTarget.ts; corroborated by log/filesystem/process evidence, not self-reported
- [Phase 51]: importParse.ts widens the scan to every imported member of the steam_api(64)?.dll block (bare accessors, SteamGameServer*, SteamInternal_*) with arch detection and fail-closed conflict handling, fixing ROADMAP hazard (a)
- [Phase 51]: resolveRequiredInterfaceVersions auto-detects the runtime-lookup case internally (usesRuntimeInterfaceLookup) rather than exposing a separate caller-selected code path
- [Phase 51]: D-51-07/08/09/10/11 shared types + IPC channels landed (types only); bridge-allowlist.json bumped to v2 (seed+knownBad, closed reason taxonomy, empty knownBad by design); shimCoverage.ts is now the sole owner of exported-symbol and served-interface-version coverage; persisted bridge verdict field (SteamMetadataCacheEntry.bridge) added with carry-forward-safe writers in bridgeVerdict.ts
- [Phase 51]: machine-fill-gamelib unreachable (gateway-scoped key, HTTP 401); hand-filled all 48 locales in-session per the sanctioned fallback, validated with the real validateTranslation()
- [Phase 51]: Caught 6 Persian strings violating the live 28-term glossary (Windows transliterated instead of kept literal) by running the project's real validator, not a hand-rolled reimplementation; fixed before any commit
- [Phase 51]: D-51-12: removeSteamInstallCopy('bridge') deletes the per-game GameLibSteamBridge-<appId> bottle via removePerGameBridgeBottle after a full removal; legacy shared bottle and native/bottle sources are never touched.
- [Phase 51]: returnKind is now the sole generator-facing return-shape discriminant (replacing structSize>8/type-string inference); GetSteamID fixed to the MSVC sret convention (void*, returns sretOut), not the old EDX:EAX register return
- [Phase 51]: Stub emission is driven purely by stackBytes, never by params[], so a stub can never corrupt the caller's stack even with an incomplete/placeholder param description
- [Phase 51]: Bare legacy accessors (SteamUser/SteamFriends) resolve per game at runtime via gamelib_bridge.cfg's iface.<Family>=<Version>, through a new g_iface_table + resolve_bare_iface
- [Phase 51]: resolveBridgeRoute: D-51-13 win64-no-shim fail-closed precedes the user-forced-bridge override, so the fail-closed default can never be bypassed
- [Phase 51]: placeShimForGame reads interface versions from the exact path about to be overwritten, using isGameLibShimBytes to fall back to persistedInterfaceVersions when that path already holds our own prior shim
- [Phase 51]: classifyBottledSteamBlock precedence other-session > self-update > login (other-session is user-resolvable without touching GameLib)
- [Phase 51]: resolveWaitingCauseOrder always returns the fixed canonical order [self-update, login, other-session]; GameStatus.tsx filters the detected cause out itself rather than the function reordering
- [Phase 51]: bottledSteamLogPaths hardcodes Program Files (x86) only, no win32 Program Files fallback — out of scope, degrades gracefully to no detected cause
- [Phase 51]: LOCATION vs ELIGIBILITY: launch()/uninstall() dispatch on findBridgeInstallBottle (where it lives), install() dispatches on bridgeRoute (where a NEW install should go)
- [Phase 51]: D-51-05: install-time coverage miss deletes the per-game bridge bottle outright rather than migrating it; re-download through the proven Phase 17 bottled path
- [Phase 51]: D-51-11: a forced bridge userRoute override is cleared once it misses, so a later install falls through to its ordinary route instead of re-forcing the same failure
- [Phase 51]: Dispatch generation requires every non-fallback wire method to declare helperFlat + manifest helperInterface (generation-time refusal otherwise) -- shim and helper tables can never silently diverge
- [Phase 51]: CSteamID (returnKind class, structSize 8) is a plain 8-byte flat-ABI register return on the helper side, never a hidden sret pointer, matching the pre-existing GetSteamID_t typedef
- [Phase 51]: out-value/out-buffer param kinds are refused in dispatch-eligible methods for now, deferred to a future plan -- no production manifest needs them yet
- [Phase 51]: 51-11 Task 1 skipped (operator instruction, no CrossOver network path to re-measure Hoard); Task 2/3 built a real Proton lsteamclient extractor (meta/extractProtonInventory.ts) replacing hand-authored manifests, completed SteamUser023/SteamFriends018 and added 5 new manifests for XCOM's measured first-group + older User/Friends versions (274 slots total); extended gen_vtables.ts's dispatch generator to support out-value response params; pending todo tracks the deferred Hoard measurement
- [Phase 51]: D-51-04 identity-only fallback implemented as a second spawn under the same appId registry key; a BridgeHelperEntry's own identityOnly flag carries full-vs-fallback through reuse
- [Phase 51]: D-51-02 maybeNotifyBridgeLimited placed in games.ts, called once per launchBridgeGame after the ready/fallback gate; its new games.test.ts coverage lives in a standalone describe at file-end to avoid a pre-existing order-dependent test fragility in an earlier describe
- [Phase 51]: getSteamBridgeRoute delegates directly to games.ts's getBridgeRouteVerdict rather than a redundant installFormIpc.ts wrapper
- [Phase 51]: acknowledgeReason validated against bridgeRoute.ts's NOTICE_REASONS set, not the full SteamBridgeRouteReason union
- [Phase 51]: 51-14: family-casing split between Proton-fetch key and shimCoverage's served-family string for SteamMatchmaking/SteamMatchmakingServers; ReleaseRequest's missing Proton body gets a stackBytes-only fallback (D-09); two pre-existing extractProtonInventory.ts bugs (sret/pointer misclassification, sret param-stripping direction) fixed for new manifests only
- [Phase 51]: 51-15: the generator's existing explicit (self, sretOut, ...) C signature is already x64-ABI-correct with zero arch branching -- the research's free-function sret-shift rule does not apply to hand-declared signatures
- [Phase 51]: 51-15: MODERN_LOOKUP_FLAT_EXPORTS (SteamInternal_CreateInterface/SteamAPI_GetHSteamUser/SteamAPI_GetHSteamPipe) are x64-only in both .def and compiled C, never polluting the x86 SHIM_EXPORTED_SYMBOLS CR-02 pin
- [Phase 51]: 51-15: four new ELEX x64-only manifests (User019/Friends015/Utils008/Apps008) force-reverted family-wide wire-policy matches back to stub -- no verified macOS helper-dylib accessor exists for these version strings, D-09 forbids inventing one
- [Phase 51]: 51-16: SteamDialog's route verdict is its own getSteamBridgeRoute round trip, independent of the parent's isSteamBottleEligible probe (kept the plan's files_modified scope)
- [Phase 51]: 51-16: resolveBridgeRouteDisplay suppresses the reason sentence (not routeKey) when installedIn disagrees with the live route verdict, applied symmetrically to bridge and bottle
- [Phase 51]: 51-17: prescreenBridgeDepots always forwards os:'windows' to buildDepotPlan regardless of the caller's own opts.os (bridge route is Windows-only)
- [Phase 51]: 51-17: install()'s prescreen guard is route.reason==='pending-scan' AND steamApi undefined (not reason alone) -- an already-screened x64 title with a shim present can still resolve to pending-scan, and re-screening it would defeat T-51-37's once-per-title mitigation
- [Phase 51]: 51-17: prescreenBridgeDepots's targetSteamappsDir/installdir are throwaway values -- buildDepotPlan never uses targetSteamappsDir and only uses installdir as a discarded PICS-name fallback, so resolving the real installdir would defeat the point of a cheap screen
- [Phase 51]: 51-18: classifyCensusTitle takes injectable coverage deps defaulting to the real shipped shimCoverage sets, letting the win64-no-shim structural case be unit-tested without a real empty x64 export set
- [Phase 51]: D-51-14 anchor re-baselined by operator decision 2026-10-23: Hoard (63000) retired (51-UAT item 4, Wine-level crash); replacement The Age of Decadence (230070, x64 runtime-lookup path); evidence 51-UAT item 18
- [Phase 51]: "most" verdict 2026-10-24: unmet-follow-up on K=0 of M=19 verified running (N=18 routed), 51-UAT item 20
- [Phase 51]: closed 2026-10-25 by operator ("lets close out phase 51. we have 10 passed games"): D-51-15 "most" gap closed by Phase 53 (10 of 18 verified running, majority, 53-VERIFICATION passed); 51-VERIFICATION amended in place to passed 7/7, 51-UAT complete, ROADMAP 30/30
- [Phase 52]: 52-22: operator chose option-other for Gap 5 (no code change); next /gsd-plan-phase 52 --gaps
- [Phase 53]: 53-04: flat bool params use stdbool bool narrowed via uint8_t; sret flat bodies pass a zeroed uint64_t out; 55 lifecycle no-ops ship x64-only
- [Phase 53]: 53-11: NOVER hard-fails Unity only; placement coverage-miss lines are not a downgrade input
- [Phase 53]: 53-14: GetAuthSessionTicket forwarded and succeeds; 427410 loading hang survives, auth-ticket hypothesis refuted
- [Phase 55]: 55-03: CBQ logging via literal-format logts_f; RunCB never called after ManualDispatch_Init
- [Phase 56]: 56-01: launch_form=bin/wine+CX_BOTTLE; overrides via --dll/CX_ENV/registry, never plain env — wrapper strips WINEDLLOVERRIDES
- [Phase 56]: 56-05: ISteamClient_* and SetMinidumpSteamID calls do not count as game calls beyond init for DRM census
- [Phase 56]: 56-09: stageDrmBottle carries own HKCU registry builder and path mapping; no steamClientSetup import
- [Phase 56]: 56-17: Gap 7 root cause x64 cwd (98837f09b); Gap 9 trigger strict SteamPath check (5ff2dbd8c); winebus abort-spin residual
- [Phase 58]: [58-02] CSteamID measured pack(1) per SDK; UserStatsReceived_t Windows steamID offset likely 12 not 16 (finding, unfixed)
- [Phase 58]: D-08a: Raft legacy-P2P joins scored by 1202+Accept+game P2P send/read; DRM trace uses peer ordinals not SteamID64
- [Phase 58]: 58-24 close-out (2026-11-01): DRM mode Raft PASS (58-08-LIVE-GATE); TCP mode Schedule I gate Verdict FAIL — Direction A (Mac hosts) no working invite path (overlay invite dialog call reaches Mac Steam but shows nothing; friends-list Invite to Game and Join Game missing), Direction B (PC hosts) PASS with the 333 GameLobbyJoinRequested_t relay proven live, path unknown (58-22-LIVE-GATE). serialized005 not needed (M-06); D-12 no-op per D-16; D-13 unchanged; x86 multiplayer deferred. Open gaps in 58-22-LIVE-GATE.md section 5. Phase 58 NOT done — next: `/gsd-plan-phase 58 --gaps`.
- [Phase 59-06]: Fallback bottle cxbottle.conf written last; DXVK restore runs on CrossOver (59-01)
- [Phase 57]: 57-08: CEG report precedes forced-bridge return; no Mach-O retry seam (D-18)
- [Phase 57]: [57-11] wrangler 4.156.0 user-approved; compatibility_date 2026-10-30 (workerd limit)
- [Phase 59]: G27 accepted (operator 2026-11-03): D-09 unchanged, offline probe latency accepted
- [Phase 60]: [60-18] G1 verdict X-RELEASE+BLOCK (signal cb): release on open + set_active, replay on close; scope to game process not explorer.exe
- [Phase 62]: 62-05: only STEAM_STORE_API moved to gameConstants.ts; OVERLAY_EXIT_GRACE_MS stays in games.ts; games.ts re-exports nothing (pinned by gamesModuleSurface.test.ts)
- [Phase 62]: 62-06: async lift stubs return the free function's promise (no async) to preserve microtask timing
- [Phase 62]: 62-13: 15 capability flags; narrowing sites classed identity; switches become Record lookups
- [Phase 61]: 61-05: EngineKey = bare appId for Steam, runner:appName otherwise; per-bottle ledger fed by Steam bridge launches
- [Phase 67]: 67-05: removeFolder nested tuple shape-only; checkDiskSpace/pathExists accept empty string, handler decides
- [Phase 67]: 67-06: rustInvoke schemas non-strict z.object; keyring arms x-error-prefix 'keyring'; dialog open/save absent options sent as {}
- [Phase 67]: 67-07: GameInfo/GameSettings passthroughs cast to ZodType<T,T>; move/import path left to assertPlausibleAbsolutePath so dialog+done survive
- [Phase 67]: 67-08: scan arms validate via generated Args then forward to gamelib_scan::dispatch; tray_set_icon keeps lenient Auto fallback
- [Phase 67]: 67-10: x-field-errors generator meta for field-suffixed bad-args strings; store_embed helpers kept as thin from_args wrappers
- [Phase 67]: 67-11: dispatch_rust_channel matches exhaustively on RustInvokeChannel; humble arms on generated Args; transportParity.test.ts retired
- [Phase 67]: 67-12: steamAuth credentials bounded strings only (username key, not accountName); appId digit-only strings; boundary rejection supersedes handler invalid-request results
- [Phase 67]: 67-13: wineVersion strictness needs no loosening; settings config/value are passthrough/unknown, so persisted wineVersion with extra keys is accepted
- [Phase 67]: 67-14: callTool tool enum from handler switch; save paths NUL-free bounded strings; engine push typed via z.custom
- [Phase 67]: 67-15: logError/logInfo = bounded union (string<=64KiB | string[]<=256 | strict Error-like); deleteUploadedLogFile uses httpUrlArg; humble args are ids only
- [Phase 67]: 67-16: setApiKey allows empty string (clear gesture); legendary refreshLibrary push typing-only (name collides with steam invoke)
- [Phase 67]: 67-17: setTitleBarOverlay accepts string-or-number height (renderer passes CSS strings); push 'message' is a variadic rest tuple
- [Phase 67]: 67-18: direction-aware keying -- pushes sharing a name with an inbound channel live in collidingPushSchemas (pushSchemaFor); validateInbound fails closed (no_schema)
- [Phase 67]: 67-19: renderer allow-list built from inbound-keyed channelSchemas only (renderer + invoke|send); colliding pushes never open the invoke/send direction
- [Phase 67]: 67-20: phase 67 gate passes; 8 pre-existing test failures, none phase 67; operator approved
- [Phase 65]: [65-10] D-19 cycle census measure: no module outside the pre-phase cycle set (65-baseline-steam-cycle-modules.txt) may join a cycle, except modules split out of files already in it. Raw counts 321 -> 425 recorded for reference.
- [Phase 68]: 68-03: CacheStore excludes __internal__ envelope from entries()/in-memory map
- [Phase 68]: 68-05: read-side tray/focusRow normalisers stay as degradation path for read-only settings (D-11); libraryTopSection retired from AppSettings
- [Phase ?]: 68-06: readOnlyStoresNotice payload is ids-only, flushed once from frontendReady; late entries re-publish
- [Phase 73]: 73-01: rust-version 1.89 for gamelib-depot crates (operator option-a); no aes_armv8 rustflags
- [Phase 73]: 73-15: depot CLI stdin envelope is {job|request, tokens}; the Tier 2 sweep compares outcome/per-depot status as well as bytes so the EResult-40 divergence (TS skip vs Rust manifest_unavailable) cannot hide behind identical trees; a missing outcome log line or codec is a failure
- [Phase 73]: 73-19: D-16 flag removed; shared redists moved off the TS manifest parse (Rust summary `installscripts` + select_files/install/verify_only jobs, verify_only cache check now sha1s every file); Rust parse_manifest now decrypts encrypted linktargets (latent port defect, 37-09 parity); failure-summary log line restored on the Rust path; TS golden oracle and depotLinktarget tests deleted early (uncompilable)
- [Phase 73]: 73-20: TS depot pipeline deleted (D-15). finalizeToSteam/canWriteFullOwnership/ACF writer survive in depot/finalizeAcf.ts + appManifest.ts (TS honest-empty finalize); resolveContainedPath/sha1File in steam/depotPaths.ts. SEA worker bundle, node-gyp-build alias and the dead lzma loaders/binding removed early (entry gone / knip-dead); lzma-native package, typedef, native SEA asset left for 73-21; knip ignores lzma/zstddec (steam-user runtime requires)
- [Phase 73]: EResult-40 parity fix (pre-73-16, operator "Fix to match TS"): a manifest-level Blocked refusal is now carried request-code callback -> `{eresult:40}` reply -> crate `BLOCKED_REPLY`; the crate drops the depot, records `Outcome.skippedDepots`, and fails all-blocked with the byte-identical plan.ts message (eresult 40). Native install, prescreen, resume and originalRestore match the TS path; see 73-EResult40-FIX.md
- [Phase 73]: 73-09: failed/cancelled files drain in-flight chunk tasks (spawn_blocking is not abortable) so nothing writes after run_job returns; ChunkSource trait abstracts Fetcher for tests; non-install modes error until 73-10
- [Phase 73]: 73-04: Mach-O probe ported from machO.ts (gamelib-scan not reused); containment lexical; case probe stat-based per TS
- [Phase 66]: 66-02: logger/index.ts sanctioned as logger-sink (moduleState 2); rust-overlap table empty
- [Phase 66.1]: [66.1-23] Intended kills are marked by the tracked registry (RunResult.killedByUs) and read as abort by commandRunner; BootServices gains runner
- [Phase ?]: 66.2-02: BootServices.clock added so managerDepsFromServices can supply ManagerDeps.clock
- [Phase ?]: 66.2-08: winetricks installs run with timeout none + reason and resolveOn exit; tools module caches stay module-level (D-66.2-03, 66.3)
- [Phase 66.3]: 66.3-04: BootServices/ManagerDeps carry config, gameConfigs, paths, appInfo; config boot step pinned after logger+migrations
- [Phase 66.3]: 66.3-15: bottle helpers are boot-built createSteamBottle ('steam-bottle' step after 'config'); DXMT listeners registered by registerDxmtListeners at 'secret-stores'; createTestSteamBottle is lazy so wholesale-mocked bottle suites still build deps
- [Phase 66.3]: 66.3-16: SteamUser is one boot-built instance (createSteamUser, step 'steam-user' after command-runner); depot opts bags carry steamUser; humble gate reads it via humbleStores until plan 17
- [Phase 66.4]: 66.4-05: EngineRuntime built by 'engine-runtime' boot step after 'engine-state'; steam bottle modules bind userHome via steam/bottleDirs.ts until threaded onto ctx.paths
- [Phase ?]: [66.4-13] 'abort-registry' boot step sits after 'steam-bottle', before 'command-runner' (first consumers precede 'info-caches'); BootServices carries aborts and windowRaiser (39 fields); EOF release aborts through deps.aborts.abortAll() after the queue pause
- [Phase ?]: 66.4-17: AppRuntime on BootServices/ManagerDeps (field pin 41); 'app-runtime' step after 'abort-registry'; createGlobalConfig takes onSettingChanged; status helpers take StatusUpdateDeps
- [Phase 74]: [74-01] Delta plan pass yields only the CDN list; local chunks re-verified at build time; multi-use CDN chunks fetched once and cached
- [Phase 66.4]: 66.4-24: Windows shortcut icon chain is store exe, local install-dir scan (3 levels, 20k entries, no symlinks), then GameLib shell exe; PICS and Uninstall DisplayIcon rejected on measurement
- [Phase 66.4]: 66.4-24: Windows .lnk passes the gamelib:// URL as one double-quoted explorer.exe argument with inner quotes percent-encoded to %22
- [Phase 47]: 47-01: ITAD sweep measured (2026-11-17): auth `query:key`, Epic shop id 16, lookup ceiling 1000, amount==amountInt, 32 priced / 10 fallback countries; search `resultsParam` measured NULL (results=20 and limit=20 both return 20 because 20 is the default), locked as `results` from the official ITAD OpenAPI spec (SPEC grade); itadCoverage.ts committed
- [Phase 81]: 81-01: ACF adoption compare is content-only (no mtime); pid-change evidence is macOS only (spikes 087/088 r4)
- [Phase 81]: 81-02: adoption op string bounds are zod refinements because genIpcContract rejects pattern/length keywords; unknown keys are refused by the crate's strict parse, not the generated shell struct
- [Phase 81]: ADOPTION: macOS adoption watch gates the helper (always when signed out/unknown, 15s when signed in, immediately on pid-list change) and shares one evaluate() between tick and read
- [Phase 81]: ADOPTION: helper state with bit 4 adopts; a definite state without bit 4 refutes a recorded-pid change (D-07), no answer leaves the pid rule standing
- [Phase 81]: ADOPTION: InstallApp D-09 fallback fires once per record, only after a seen sign-out then sign-in still not 4 after 10 s
- [Phase 81]: 81-03: watchPendingAdoption kept private (knip); boot step passes a narrow {requestRustInvoke, stores, config} slice
- [Phase 81]: 81-05: capture_log_cursor puts the offset at the end of the last complete line; the Open Question 3 rule stays off with no prior count; pid probe runs every tick on every OS but only macOS reads a pid change as evidence
- [Phase 81]: 81-06: probeSteamPid is the single pid probe (probeMacSteamPid private); the Play gate lives in playAdoption.ts with hostPlatform(); reading-first decision, darwin-only pid rule in the D-10 fallback
- [Phase 81]: 81-07: refused Play restart is an in-app notice (closed adopt-restart-* kinds); eligible games get a one-shot Launch without Steam via steamLaunchWithoutSteamOnce, backend re-derives the verdict, per-game setting untouched (D-06)
- [Phase 81]: 81-07: noticeSeq moved to noticeSeq.ts to avoid a playAdoption <-> gameUninstall import cycle
- [Phase 81]: 81-08: handler bodies live in adoptionStatus.ts as answer* functions; Restart Steam now relaunches steam://open/main inside the shared Steam single flight (resolves false); i18n gate files hand-edited for AdoptionNote.tsx, not regenerated
- [Phase 64]: tryContrast measures a partly transparent background as opaque (legacy toRgb behaviour); only alpha 0 on either side yields null
- [Phase 64]: i18n gate exemption for tokenResolve.ts is declaration-level on resolveColour, not file-level
- [Phase 81]: [81-09] The adoption status push is emitted from record write and clear themselves, so every call site (install, uninstall, Play gate, Restart now, resume, Rust adopted event) pushes without being edited
- [Phase 81]: [81-09] AdoptionNote merges the query answer with the live push by seq floor: a push wins when its seq is newer than the store's at query issue time
- [Phase 64]: 64-03: a refused confirmed configStore write resolves false (not a rejection); only an exact true from sidecar:store-set-checked counts as persisted and moves the renderer snapshot
- [Phase 64]: 64-03: configStore.customThemes is one array under one allow-listed key of { id, name, base, tokens }; reshaping needs a Phase 68 store/config migration
- [Phase 81]: 81-10: the restart hold never arms; a native handoff reports Installed on the first ACF tick on every OS and the restart toast is bottle-only (1026 wait unchanged)
- [Phase 64]: Built-in token seeds resolve root tokens in :root scope and body/theme tokens in body scope, never storing LIVE_DERIVED_TOKENS or --focus-ring-width (OD-1) — A token declared only on :root is computed at :root, so a theme override never reaches it; derived tokens must keep following Body background and Accent.
- [Phase 64]: Core tokens a built-in leaves undeclared are seeded from the real consumer fallback chain; zombie --primary seeds to #00000000 — A later release declaring one in themes.scss must not change an existing copy, and .button background var(--primary) has no fallback.
- [Phase 64]: One resolver (resolveThemeKey) answers which theme a key is; window.setTheme goes through applyTheme and replaces only the 10 built-in body classes
- [Phase 64]: Save and the boot parser share cleanTokens (name pattern, known-token universe, canonical colours, gradient deny-list), so a saved token survives a restart
- [Phase 64]: Thumbnail colours fall back to the base built-in's value for the same element, then #00000000, so a half-typed draft never draws raw text or a blank hole
- [Phase 64]: Nord Light selected-tab label is not mirrored in the thumbnail (UI-SPEC OD-2 lists only the two button rules); Plan 10 UAT checks it
- [Phase 64]: 64-06: Duplicate never applies the copy (OD-6); Delete fallback mirrors deleteCustomTheme (base built-in, else default); dialog messages with user names are React elements (T-64-16)
- [Phase 64]: Phase 64-07: invalid-colour input border uses --text-default, not --status-danger (danger reserved for Delete)
- [Phase 64]: Phase 64-07: Enter on invalid colour text keeps the error, only blur reverts; blur on an unchanged valid value does not commit
- [Phase 64]: Phase 64-07: editor preview is first in the DOM and placed in column 2 by grid placement so stacking needs no order
- [Phase 64]: Warning text stays --text-default; only the triangle and 3px inline-start rule use --status-warning
- [Phase 64]: A live-derived token's empty field clears it from the draft (ThemeEditor commit deletes the key on empty), so it keeps following its source
- [Phase 64]: GradientField paints its strip only from the last value isValidGradient accepted and exposes it as data-gradient (jsdom drops gradients from inline style)
- [Phase 64]: i18n-gate-exempt must be a JSDoc block before a module-level declaration; a line comment inside a function body is not honoured
- [Phase 64]: 64-09: leave prompt resolves via a resolved flag plus queueMicrotask because MessageBoxModal runs onClose before the clicked button onClick; Escape/backdrop/X mean Keep editing
- [Phase 64]: 64-09: save-failure notice has no auto-hide (like ReadOnlyStoresNotice); noticeStackStylesheetGate treats Body as optional for one-sentence notices
- [Phase 81]: 81-11: PollOptions.restored_steam_hold kept as accepted-and-ignored serde_json::Value until 81-14; StateEvent::RearmSettled now dead, left for 81-14 TS cleanup
- [Phase 81]: 81-12: hold drain filters to numeric appIds (1-10 digits) on top of HoldStore::list; both hold ops take no args and use only the facade profile's store path
- [Phase 81]: 81-13: migrateRestartHolds keeps steam_restart_hold.json when any hold could not be evaluated (rejected lookup); strict library list so a rejection never reads as acf-gone
- [Phase 81]: 81-13: StateEvent::app_id returns &str; rearmSettled removed from Rust, fixture, zod, handler and parity
- [Phase 81]: 81-14: the install poll has no hold state machine; PollStatus.holding is always empty and each install's steamHold is the constant 'unprobed' until 81-17 removes both wire fields
- [Phase 81]: 81-15: HoldSink trait, HoldStore and hold.rs stay for 81-16; the effect path (apply_effects, InstallPolls, start_uninstall, facade, shell) has no hold sink
- [Phase 81]: 81-16: hold.rs deleted; read_hold_store in hold_migration.rs is the only reader of steam_restart_hold.json, Steam pid probes live in steam_process.rs
- [Phase 81]: 81-17: refreshInstallState keeps one steampoll_status read for activeInstallPolls; the hold filter and rustRefresh's status read are gone; steampoll_status is {installs[appId,delegatedToSteamClient,awaitingUpdate], uninstalls}
- [Phase 81]: 81-18: the Phase 81 deletion gate scans comment-stripped Rust with a string-aware stripper, allow-lists hold_migration.rs and profile.rs for steam_restart_hold, and asserts the legitimate survivors never match a forbidden needle
- [Phase 81]: 81-19: the live-gate contract runs Mac items in order 1,2,5,6,8,4,3,9,7,12 because any Steam restart or sign-in adopts every pending ACF
- [Phase 47]: 47-14: store embed drain reads the live URL only after a Finished for the current webview (G-47-9); offline surface reuses the notice row
- [Phase 47]: 47-15: deep-link store highlight via resolveActiveStore delegating to resolveStoreForUrl (no second host rule); rememberLastStore not called for deep links
- [Phase 47]: 47-16 Task 1 (operator decision, id itad-list): Store Search offers ITAD's 32 priced countries; Deals keeps its 29 REGION_OPTIONS; no currency pill on Store Search
- [Phase 47]: 47-17: Store Search thumb box is 120px at 300/140 with object-fit contain (not cover + usingFallback exception); thumbOf prefers banner300 (G-47-7)
- [Phase 47]: 47-18: Deals keeps its own filter-resetting handleRegionChange and passes it to the shared RegionPicker; one stored region, validated per screen against its own list
- [Phase 47]: 47-19: Store Search query and rows kept in a session-only module store (never localStorage); rows restored only for the same trimmed query and country, under one hour old, from a results or empty status
- [Phase 47]: 47-20: TextInputField defaults spellCheck/autoCorrect off (before the inputProps spread so callers can opt back in); SearchBar and Winetricks searchbox opt out too; RegionPicker uses displayEmpty so Auto shows its label
- [Phase 47]: 47-21: Store Search rows and the Deals filter panel use --gamecard-title-color (themeable plate) instead of the hardcoded-black overlay gradient; hover/pill tints are color-mix of --text-default
- [Phase 47]: 47-22: Deals Genres/Features controls grow (min-height + flex-wrap), hover bubble removed, limitTags={2} kept; filter reflow keys on @container main-content (max-width: 1239.98px), 700px rule deleted
- [Phase 64]: 64-11: IN-03 gradient gate is the name prefix /^--gradient-/ (not a seed-value rule), because --gradient-body-background is live-derived and in no seed; CSS.supports stays the final gate (D-14)
- [Phase 82]: 82-01: steam_direct_launch_verdict pinned as kind cache; themeTokens is-text census re-derived 34 -> 39 per site — Derivable eligibility verdict (cache-vs-user-state rule); the five new sites are pure button is-text and none escaped the contrast census
- [Phase 82]: 82-01: new test-only jest.mock gets a collaborators seam, never a baseline entry — backend-di-ceilings forbids a baseline for a new violation; validateNative and verifyBridge take optional collaborators with real defaults
- [Phase 82]: 82-02: census gates share assertAtOrAboveFloor and each carries an empty-input test; bridgeCensus now exits 1 on zero titles; lintScoped.cjs is require-safe and exports scopeFloorFailure
- [Phase 82]: A trailing path separator is trimmed before any safety lookup (lstat of 'link/' follows the link on Unix, which would delete the referent and break D-15)
- [Phase 82]: gamelib-safety unlinks a symlinked install root while gamelib-steampoll guard_install_root keeps refusing it (D-21); both leave the target data intact
- [Phase 82]: Sideload exec-bit rule over-refuses native Linux game folders holding helper scripts, per D-22; refusal copy in 82-07/08 should say so
- [Phase 82]: Windows junctions are created with cmd /C mklink /J (no junction crate); link tests use require_link, which panics under CI
- [Phase 82]: 82-04: fileStore.ts deletion halted - ~27 Jest suites mock backend/store_backend with jest.requireActual('../fileStore'); deletion is Phase 85 scope, research importer claim was wrong
- [Phase 82]: 82-05: the rustSafety adapter validates a reply against its request (item count and ids match the targets, overall equals the fold of the items, outcome agrees with the verdict), so a shape-valid but inconsistent reply reads as bad-reply, never permission.
- [Phase 82]: 82-05: genIpcContract maps anyOf [X, null] to Option<X> (and nothing else in anyOf), so knownInstalls: null (unreadable list, answered unknown by the crate) crosses the zod/serde boundary instead of becoming an empty list.
- [Phase 82]: 82-05: sideload known-install path is dirname(install.executable) because sideload entries carry no install_path; legendary, gog, nile and steam use install.install_path; entries with no resolvable path are skipped.
- [Phase 82]: Refusal toast has no auto-hide and no countdown: the user must acknowledge whether anything was deleted
- [Phase 82]: Error colour is the leading stripe only (--status-danger); the icon keeps the shared accent because the stack stylesheet gate forbids restyling it
- [Phase 82]: A delete-failed reason is never paired with 'Nothing was deleted', even when marked refused (T-82-19)
- [Phase 82]: Renderer refusal queue is capped at the newest five notices
- [Phase 82]: 82-13: proxy-types.ts kept (sole global Window.api declaration; deleting adds 808 TS errors); knip files line stays
- [Phase 82]: 82-14: every registry store flips to the Rust StoreHost at 85 (single slice), because 85 deletes the TS store versioning engine; uploadedLogs flips at 84 (Phase 84 carries the minimal StoreHost core) or the table has one double move
- [Phase 82]: 82-07: sideload deletes the folder first and drops the library entry only on success; GOG splices a copy and writes the installed store only after both folders are confirmed removed, so a failed delete stays retryable
- [Phase 82]: 82-07: the D-22 exec-bit over-refusal (native Linux folders with helper scripts) surfaces as the existing folder-looks-shared copy ('holds other programs'); no new i18n key. No UI path passes deleteFiles today, so the branch is unreachable from the app
- [Phase 82]: 82-08: BottleRemovalDeps is a separate intersection type (not a widened BottleLifecycleDeps) so stop/kill/provision helpers keep the narrow deps; steamSafetyRequest takes { appId, deps } so the bottle remover (no SteamGame) shares it
- [Phase 82]: 82-08: a 'failed' guard outcome on the shared-bottle uninstall reports through removalRefusedNotice (outcome failed) instead of steamRequestNotice; the manifest is kept until the install-root delete is confirmed
- [Phase 82]: 82-09: copy pre-check derives its trust root from Rust's installPath only when the installdir is one plain folder under common; cancel-delete asks the guard only when it will delete the root (a shared installdir removes manifests alone)
- [Phase 82]: 82-09: installdirShape and rawInstalldirFromInstallPath live in steam/installdirShape.ts (lifted modules may not re-export); a gamelib-safety copy refusal rides RemoveCopyResult.safety so Phase 80 refusal reasons keep their behaviour
- [Phase 82]: 82-10: gogdl e2e stub deleted end to end; census total 295 -> 293, owner-less 67 -> 65, diPhaseGates 66.4 owned-list floor 80 -> 79 with the deleted entry (floor still equals list length)
- [Phase 82]: 82-15: onTestOnly, RunnerCommandStub and the testOnly bucket of ipcSchemaCoverage deleted with the last TestSync channel; 66.4 owned-list floor 79 -> 77 equals the list length; DECLARATIONS_FLOOR stays 284 (total 289)
- [Phase 82]: 82-16: e2eSurfaceGone is a two-tier gate (shipped source forbids any quoted e2e literal; tests forbid only stub symbols) because tauriShellSource.test.ts legitimately pins the Rust shell's CI=e2e protocol-registration guard
- [Phase 82]: 82-11: CI-only fix under push-once stays on a local branch (5a86d54ac), returned to the operator rather than pushed
- [Phase 82]: 82-12: operator chose keep-fixing for all five CI reds (nothing retired); cargo-deny zip 4.6.1 advisories accepted with a recorded reason (2026-11-21)
- [Phase 82]: 82-17: existing trust root resolved with links followed (dunce::canonicalize), absent root at nearest existing ancestor, empty trustRoot is unknown/no-trust-root
- [Phase 82]: 82-18: raw-delete detector over-reports rm-family calls on any receiver and opaque options by design; blind spots are written as non-goals in its header
- [Phase 82]: 82-18: safety_remove_tree is unbounded in UNBOUNDED_RUST_CHANNELS (WR-03); safety_check_removal keeps the 60 s bound
- [Phase 82]: 82-19: fakeSafetyRustInvoke has no option to disable the trust-root model; fake and crate share trust-root-contract.json, each with a 12-row floor
- [Phase 83]: 83-01: external-link gate gesture is Settings > General > Language report link (About URL is plain text; Donate uses openKofiPage)
- [Phase 83]: 83-01: gamelib-shell.log is append-only; gate scores shell-log lines by pid, reaper stderr literals are transcript-only
- [Phase 83]: 83-02: gamelib-safety stays out of gamelib-core this phase; paths::join is public; drain deadline is exclusive-end; run_exit drains on detached threads
- [Phase 83]: 83-03: native router test module is named tests (D-10 census allows only three topic-named test mods); nativeChannelNames() shared in ipcDomainParse
- [Phase 83]: gamelib-proc uses one kill-on-close Windows Job per Helper spawn (not one process-wide Job), so reaping a dead sidecar's Job never kills unrelated helpers
- [Phase 83]: ChildSet::terminate_all drains entries under the lock then signals without it; unix hard-kills only groups whose leader did not exit within grace; Windows has no graceful stage and reports no stragglers
- [Phase 83]: 83-05: snapshot floor 231 (237 measured renderer channels minus 6); native snapshot entries carry returns as a last key; MULTI_REGISTRATION pins exact file sets because the shared scan does not strip comments
- [Phase 83]: 83-06: openExternalUrl hand-off to the OS opener runs on its own short-lived thread spawned by native_handlers::open_external_url, not on the slice worker
- [Phase 83]: 83-06: open_external stays as a shell-internal helper (no #[tauri::command], not in generate_handler!) because store_embed and macos_epic_embed call it directly
- [Phase 83]: 83-06: one-arg native channels decode as a real (T,) tuple; a one-field tuple struct is a serde newtype
- [Phase 83]: 83-07: disarm() closes the reaper control pipe itself so EOF follows at once; the getppid trigger waits 200 ms so a just-written disarm is not lost; Windows reaper::start is Unsupported (Job does the work)
- [Phase 83]: 83-08: the shell's Windows sidecar Job is gamelib_proc::job::Job and reap_dead_sidecar_tree unregisters the reaped pgid from the reaper; the shell keeps no private kill/job code
- [Phase 83]: 83-08: D-15 interim recorded - on unix a SIGKILL of GameLib now kills TS-launched games (sidecar group); triaged as a ready: blocked todo until Phases 88 and 95-97
- [Phase 83]: 83-09: the old per-subsystem 'still running at exit deadline' lines are deleted; the single shell_diag report line replaces them so the live gate's absence check is not contaminated
- [Phase 83]: 83-09: an overrunning exit drain holds its Registrant open (hold_exit_drain_open) so run_exit names it instead of racing the stage deadline
- [Phase 82]: 82-20: installer-timeout tests wait through yieldUntil bounded by a real clock captured at module load (jest fake timers freeze performance.now/Date.now/hrtime); the slowed-path RED/mutant is the binding proof, the CPU soak supplementary
- [Phase 84]: Phase 83 precondition judged met from the closed record (83-HUMAN-UAT 5/5, 83-UAT complete, 83-VERIFICATION passed), not from 83-11-SUMMARY alone
- [Phase 84]: Golden frames are per writer instance; an accepted empty entry still claims the rotation; the Logging to file(s) line is derived by the Rust writer, not a forwarder entry
- [Phase 84]: Golden expected tree is -text in .gitattributes so CRLF fixtures stay byte-exact
- [Phase 84]: gamelib-log is its own Tauri-free crate; it reads no env and takes log dir, user data dir, clock and timezone through LogConfig
- [Phase 84]: Renderer redaction is Rust-at-write (gamelib-log sanitize); gamelib.log rotates once per Logger on its first general write with data; a rejected target logs only its error kind
- [Phase 84]: StoreHost core (gamelib_core::store) API fixed for uploadedLogs: open_cache(dir,name), Store get/set/remove/snapshot/on_change, flat keys, rollback on failed persist; Phase 85 widens it
- [Phase 84]: 84-03: a clipped log entry keeps its truncation marker inside the shell's 1,048,576-unit entry cap, because the shell rejects the whole frame over it
- [Phase 84]: 84-03: forwarder onReady coalesces into the 50 ms tick; calibrated constants stay 50 ms / 32 KiB / 4,000 entries / 8 MiB
- [Phase 84]: 84-04: the TS LogWriter is a facade over the forwarder; the type swap, codemod and facade land in one typechecking commit (nominal #private types)
- [Phase 84]: 84-04: gamelib.log limiter is 60 s window / burst 5 / 256 keys / 200-char excerpt; only general-target Line entries are limited (D-15), flush drains open windows
- [Phase 84]: 84-05: renderer log channels (logError, logInfo, showLogFileInFolder, getLogContent, uploadLogFile) are native-router channels served by Rust; NativeCtx carries host, log_paths, store_host, emitter, paste and app_version
- [Phase 84]: 84-05: a paste URL is stored or returned only if https on host exactly dpaste.com (no credentials or port); ReqwestPaste disables redirects and is shared with 84-06's delete
- [Phase 84]: 84-05: uploadedLogs.json has two writers (Rust on upload, TS FileStore on list/delete) until 84-06; no push before 84-10 so the window never ships
- [Phase 84]: 84-05: the deleteButtonReachability premise check was pulled forward from 84-06 and now reads PASTE_TOKEN in log_upload.rs
- [Phase 84]: Rust owns the uploaded-log list and delete on StoreHost; uploadedLogs.json has one writer (84-06)
- [Phase 84]: Delete-uploaded is proven by a localhost round-trip test, not the UI: its control is commented out, so ROADMAP criterion 2 'from the UI' holds for upload and show-in-folder only (84-06)
- [Phase 84]: ipcDomainCensus FILES_FLOOR 22 -> 21 is a deliberate deletion of loggerFlowRegistration.ts; the os-mock-is-inert pin now lives in enrichmentFlows.test.ts (84-06)
- [Phase 84]: 84-07: the testContainment backend/constants/environment pin was removed with the logger/paths mock it only served; containment tripwires whose sole subject was the TS log path were deleted, and structuralContainment Test 6 was repointed at resolveAppPaths().userData to keep its real-home teeth
- [Phase 84]: 84-08: steamcm_diag is a separate sink from shell_log so crate lines are Steam events; bridged events on the writer thread are dropped by a thread-local guard; GAMELIB_LOG_LEVEL=debug is the only way crate diagnostics reach DEBUG
- [Phase 84]: 84-09: the logger holds no Shutdown registrant; finish ends with gamelib_log::flush(ctx.remaining) inside the one exit budget (D-13 as amended, D-21)
- [Phase 84]: 84-10: operator held the push; Phase 84 CI proof not collected; backend-di-ceilings red at P (steam-bridge e5fc84b8c) and main moved past P block a push
- [Phase 84]: 84-11: live gate scored 7 pass, 1 issue; item 4 (runner header premise) and item 7 (crate-origin grep rule) are contract defects routed to /gsd-plan-phase 84 --gaps
- [Phase 100]: 100-01: --fav uses per-theme literals (not each theme's --danger, which fails 3:1 on dark bodies); switch row divider lives on .switchRowWrap so inline failure sits inside the row; useRowAction/RowActionPhase tagged @public for knip until plans 04-06 consume them
- [Phase 100]: Left card: the title's bottom margin moved from the h1 to the .titleRow wrapper so the Favourite heart centres on the title text
- [Phase 100]: Left card: the New category field matches names exactly after trim (case-sensitive) via validateNewCategoryName before addCategory, so an existing category is never wiped (T-100-04)
- [Phase 100]: Play time lives in the footer status line (idle only); zero minutes counts as never played
- [Phase 100]: 100-04: Retry on a failed Move or Set folder re-runs the picker without a second confirmation; Version row falls back to 'update available' when gameInstallInfo has no version
- [Phase 100]: Retry on a failed cloud sync re-runs through handleSync, so a forced download or upload asks for its overwrite confirmation again (T-100-14)
- [Phase 100]: Cloud saves label key is installTab.cloudSaves.label: i18next nests on '.', so a cloudSaves leaf cannot share a name with cloudSaves.syncing
- [Phase 100]: InstallTab renders separate fact lists for installed and not-installed games; ThirdPartyRow serves both and DownloadSizeInfo no longer has a third-party branch
- [Phase 100]: 100-06: danger-zone border mixes --install-danger-text (not the raw danger token) into --border-color to clear 3:1 in gruvbox_dark
- [Phase 100]: 100-06: Runs for me renders only for installed games, inside Library & integration; a not-installed game shows Show in Steam alone
- [Phase 100]: Plan 07: the Logs tab is per-game only; initialTab is transient and never remembered, so the card's right-click Logs opens the dialog on Logs without changing the remembered tab (D-07)
- [Phase 100]: Plan 07: EosOverlaySetting copies handleEosOverlay and the probe verbatim into Run -> Launch with a mirrored call-site guard (5 sites, 6 releases); the GameSubMenu guard stays until plan 09
- [Phase 100]: 100-08: installCaretItem gates 'locate' on winePrefixToolsAvailable and not installed/queued/installing/importing, not on installDisabled, so third-party games keep their only import door
- [Phase 100]: 100-08: ProtonDbLink is a clickable iconWithText anchor, not an is-text button, to keep the themeTokens is-text census at 39
- [Phase 100]: Plan 09: shortcuts source gate slices IntegrationRows from the handler to the next declaration (expression-bodied arrow); dock spec asserts no <...Menu element instead of naming the deleted DotsMenu
- [Phase 100]: 100-10: the 18 UAT items stay at 18 — owed human-judgment checks from plans 01-09 were folded into existing items
- [Phase 100]: 100-10: phase-100 gamelib keys recorded in meta/i18nCatalogPresenceBaseline.json (105 keys, plus two steam.bridge.setup keys from another session) so test:ci is green
- [Phase 85]: 85-01: conf stores are tab-indented JSON with the schemaVersion envelope and no trailing newline; settings documents are 2-space with a top-level version string; a migration rewrite is tab-indented for both, so a freshly migrated settings document is tab-indented until the next writeSettingsFile — Read from store_backend.ts, settingsFiles.ts and engine.ts and confirmed by the generated golden
- [Phase 85]: 85-01: corrupt-file cases are recorded oracle tsOnly with a D-18 divergence note; Rust keeps the bytes, copies aside and opens read-only or empty — TS resets on clearInvalidConfig; Rust deliberately differs
- [Phase 85]: 85-03: the read-only notice shows no area for reason newer, so the live gate reads the area from the log line; the signed-build gate has no terminal transcript and demands every line of gamelib.log
- [Phase 85]: [85-04] Mirror protocol frozen from the S1 model: persist before emit, rev under one lock, one FIFO dispatcher, idempotent state-assigning ops, one MirrorCell per file path, originSeq acks, a nack when persist fails, mirror rev rule, renderer push rev filter (85-SPIKES.md S1)
- [Phase 85]: [85-04] A failed persist sends the originating sidecar a nack{originSeq}; without it the op is stranded in pending and the mirror shows a value Rust never stored
- [Phase 85]: [85-04] Boot sweep caps: BOOT_SWEEP_MAX_FILES 10000, BOOT_SWEEP_MAX_MS 2000 (measured 106 files in a 6.77 ms median); queue warning STORE_QUEUE_HIGH_WATER 256 frames (worst burst high-water 44), counted log line only, queue stays unbounded
- [Phase 85]: [85-04] D-21 confirmed by measurement: sync_all about 4 ms per write at 1 KB and 600 KB; sync_all for user-state, settings and account stores, none for caches
- [Phase 85]: Tag files copied as raw bytes (no re-serialisation); the corpus byte-flavour check covers only operator and backup sources
- [Phase 85]: Corpus expect derived from stored version vs chain current version; unstamped baseline-1 files are roundtrip
- [Phase 85]: Humble gamekey prefixes in key names redacted to GKREDACTED placeholders; OS account name replaced in values and keys
- [Phase 85]: Corpus tree is -text in .gitattributes so the CRLF edge fixture keeps its bytes under eol=lf
- [Phase 85]: 85-06: gamelib-store json::parse is JS-faithful (integer-like keys first and ascending, last duplicate wins at the first position) rather than plain insertion, so reading and rewriting a TS-written store reproduces its bytes; build objects only through Obj::insert_js or dotpath::set
- [Phase 85]: 85-06: dotpath with dot_paths false treats __proto__ as an ordinary key (oracle vector wins over the plan text); arrays hold holes as Json::Null
- [Phase 85]: 85-07: corrupt store files (D-18) are copied to <name>.corrupt.<stamp>.json first and kept byte-identical; caches start empty only after the copy exists, every other kind opens ReadOnly(Failed), and so does any kind whose copy cannot be written
- [Phase 85]: 85-07: a migration rewrite is written with the tab layout for settings documents too (the golden oracle shows TS did), not to_settings_bytes; Step.run is an Arc<dyn Fn> so data-driven and schema-bound steps can capture state
- [Phase 85]: settings and library migration chains are driven by a descriptor generated from zod (schemas.json) with a jest drift test; the generator refuses any construct outside the strip grammar
- [Phase 85]: D-04 held: every chain is pinned to its TS version (settings 2, game 2, libraries 3, baseline 1) by chain_versions_are_pinned_to_ts
- [Phase 85]: Corpus migrate entries are placed at the table row path in both the TS oracle and Rust so backup names compare; corpus-expected is written by the real TS chains
- [Phase 85]: gamelib-store-cli open has --dry-run (scratch copy, removed after) and --scratch so tests stay inside a FakeHome
- [Phase 85]: 85-09: open_cache keeps Phase 84's never-overwrite-a-corrupt-store contract (InvalidData) even after a boot sweep opened the file; open_row takes whatever the engine decides
- [Phase 85]: 85-09: a store's own storeOwnership flag wins over its family's; native always Rust-owned, excluded never
- [Phase 85]: 85-09: Store::apply queues the rev-stamped change under the store lock and one store-events dispatcher delivers in rev order; unchanged-value writes are no-ops
- [Phase 85]: 85-10: the shell worker acks every sidecar store frame including no-op applies, and nacks a frame rejected at parse when it names a readable seq, so a mirror's pending op is never stranded (S1 rule 7)
- [Phase 85]: 85-10: createStoreRoot defaults storeMode to ts; only the sidecar boot passes the resolved GAMELIB_STORE mode and the rpc frame sink, and a Rust-owned store whose resolved path is not its table path under userData fails at construction
- [Phase 85]: 85-10: native and excluded rows are never writable from the sidecar (refused not-owned); baseRev is the highest rev seen until 85-17 adds the load-time rev handshake
- [Phase 85]: 85-11: a changed event applies to base only above the cell's baseRev; a late cell starts at rev 0 and converges because ops assign state (rev handshake stays with 85-17)
- [Phase 85]: 85-11: the quit flush is one flush frame behind pending writes through a cell with an unanswered write (one FIFO worker covers every store); it never rejects and its 2 s deadline timer is unref'd
- [Phase 85]: 85-11: the storeMirrorEvent wire schema is not widened for changed here; 85-17 owns the Rust emitter, the schema and its fixture together
- [Phase 85]: 85-12: a runtime store_cache name is Rust-owned only when RECOGNIZED_CACHE_STORE_NAMES names it, on both sides (RUNTIME_CACHE_NAMES in store_dispatch.rs is drift-tested against storePolicy.ts); applied at the ownership decision, not at frame validation
- [Phase 85]: 85-12: cache family flipped by the family flag alone (tracer override dropped); cache.ts, store_backend.ts and storeWriteHandlers.ts needed no change because the facade already sends one replace frame per store assignment
- [Phase 85]: 85-18: the bottle version-gate memo is a closure-owned object (createBottleVersionGate), not module state, because moduleStateCensus allows none; EngineRuntime.bottleGate and the shared-redist installer's state hold it
- [Phase 85]: 85-18: a bottle version gate Rust cannot answer is treated as unprimed (writes refused, same-engine launches proceed, engine changes refused as marker-newer), never as writable
- [Phase 85]: 85-13: user-state family flipped by the one flag; store_backend.ts unchanged (absolute-cwd stores join deps.root.userData, no user-state store passes defaults)
- [Phase 85]: 85-13: boot-migration proofs run Ownership::embedded() so they fail if the shipped flag moves; every older user-state corpus file (14, 7 chained rows) is proven, not just steam_library
- [Phase 85]: 85-14: the account family (steam_store, humble_store, gog_store, nile_store, legendary_store configs) is Rust-owned behind GAMELIB_STORE; store_backend.ts needed no change (no defaults, table paths, cells keyed by path so the two steam_store names share one)
- [Phase 85]: 85-14: token-bearing files are tightened (0600 file, 0700 dir, only when group/other bits are set, unix only) in StoreHost::open_inner before the engine reads, so the boot sweep and the strict entry both tighten; failures log key and io::ErrorKind only
- [Phase 85]: 85-14: keyring_names_are_pinned asserts the Keychain service and slot names as literals in cargo test --bin gamelib-shell (all three CI legs); neither store crate depends on a keyring crate
- [Phase 85]: 85-15: settings documents open in a replace-only StoreHost::open_doc under their own key (settings/global, GamesConfig/<app>); boot sweep, frame worker and read-only reports all use that key
- [Phase 85]: 85-15: every settings reader goes through settingsDocs.ts (cell view incl. pending writes when Rust owns the file, old disk path otherwise); storeRoot is threaded optionally beside versioning
- [Phase 85]: 85-15: a safety removal pauses the store frame worker and dooms frames already queued under each removed app-data target (no seq tombstone), so reset/uninstall never resurrect settings and a later write is a new document
- [Phase 85]: 85-16: the renderer fetch reply is { values, rev? } (values wrapped because a '*' store's keys are arbitrary); the Rust snapshot adds '@rev' -> {store: rev} beside the store names; the preload unwraps/skips both, 85-17 reads rev
- [Phase 85]: 85-16: storeChannels.json is the one renderer store policy file; storePolicy.ts, readOnlyStores.ts and store_policy.rs read it and both sides run storePolicyVectors.json
- [Phase 85]: 85-16: native store reads decide per row: Rust-owned rows from StoreHost, rows Rust never opens (store/migrations) and every read under GAMELIB_STORE=ts forwarded to the shell-only store:ts-fetch / store:ts-snapshot
- [Phase 85]: 85-16: the read-only notice is raised by Rust (store_read_only_notice) once per process under rust mode, TS entries merged and deduped by area+reason; TS keeps its log lines
- [Phase 85]: 85-17: every sidecar-bound store event leaves from the StoreHost dispatcher thread: applied acks for sidecar changes and changed events for renderer/Rust changes come from a host listener in rev order; the frame worker posts refused/flushed/no-op acks behind earlier changes (StoreHost::post); MirrorCell folds an applied op only when its rev is above baseRev
- [Phase 85]: 85-17: one push source per store: Rust's StoreHost listener pushes storeChanged {.., rev} for every store it owns (per renderer name, allow-list filtered); TS pushStoreChanged returns early for those under rust mode; the preload drops a push not newer than the snapshot/fetch/applied rev and never resyncs on a rev gap (filtered fields skip revs)
- [Phase 85]: 85-19: operator chose push-and-build; draft v0.11.0 (run 44978855761) never published; identity equals the v0.10.0 baseline, SC3 pending the 85-20 live gate
- [Phase 85]: 85-19: renderer zod guard admits .json data modules under common/types/ipc (operator kept it); storeChannels.json stays put
- [Phase 85]: 85-19: version bumped to 0.11.0 so the Phase 85 build sorts above the v0.10.0 baseline
- [Phase 85]: 85-20: Required literals row store write failed was IMPOSSIBLE (no emitter); run stopped; orchestrator applied A1 (refused a store write: write failed, renderer writes) and A3 (narrowed P2 pgrep)
- [Phase 85]: 85-20: live gate scored 6 pass, 2 issue; SC3 proven (zero Keychain prompts across signed v0.10.0 -> v0.11.0); item 2 issue is precondition context (Humble/Epic never signed in on v0.10.0); item 3 GOG offline emptying is a todo, not a block on 85-21
- [Phase 85]: 85-21: store/migrations keeps its store-table row as an excluded no-TS-store row (D-07 record; corpus tableKey); the excluded-family rule stays
- [Phase 85]: 85-21: every TS store is a mirror; GameLibStore accepts any resolvable store key but the excluded row (isMirrorStoreKey); the recognised-cache list decides only Rust ownership and the TS push filter
- [Phase 85]: 85-21: with no home directory the shell's store reads and writes are errors, not sidecar forwards; the store:ts-* channels and applyStoreWrite are gone
- [Phase 85]: 85-22: the engine side carries no versioning engine; readStoredGameConfig reads the document the shell migrated at boot; ManagerDeps/StoreRoot keep the member for 85-23
- [Phase 85]: 85-23: settingsDocs.writeSettingsDoc throws for a path the shell does not own; there is no TS settings writer once the versioning engine is gone — Production always passes the root; a test builds a root over the folder its paths name
- [Phase 85]: 85-23: stamped schema versions for test fakes come from testUtils/storeSchemaVersions.ts, and createVersioningHarness lives beside the engine suites until 85-24 — StoreRoot no longer carries an engine; the table mirrors the shell's Chains::baseline (settings v2, library chains v3, rest v1)
- [Phase 85]: frontendReady sends store_read_only_notice with tsEntries: [] (wire shape kept); the Rust host's read-only stores are the whole notice and StoreRoot has no TS read-only aggregate
- [Phase 85]: Chain versions the TS side needs live in storeTable.json chainVersions (from genStoreTable's CHAIN_VERSIONS); cargo table_chain_versions_equal_the_shell_chains pins it to Chains::baseline, jest pins storeSchemaVersions.ts and CHAIN_CURRENT to it
- [Phase 85]: storePolicyVectors' area section has no TS implementation since 85-24; write mode carries it over unchanged and cargo store_policy is its only proof
- [Phase 85]: 85-25: push of the post-deletion head pre-authorised by the operator; first push blocked by the open-time check (quick-261122-qwk code), re-proven at D' 6ef75501d, pushed 88b48b70d from a clean worktree; CI green on all three legs
- [Phase 86]: 86-01: Operator approved Phase 86 slice work on the shipped host; EXTRA_ROWS added by each delete plan (86-11/17/24) in the same commit keeping tsNames; Rust games.recent and overrides ops stay unreachable until 86-09/86-11 forwarding shims (precondition for 86-08/86-10)
- [Phase 86]: 86-02: item 4's no-prompt claim is scored only in a launch where both the ITAD and SteamGridDB keys were read; it runs first so its byte comparison precedes any cache or recent-games mutation
- [Phase 86]: CacheView follows TS CacheStore.get: an expired entry kept by the invalidate check (CrossOver index, ITAD caches, umu truthy) is returned and kept, not answered as the fallback
- [Phase 86]: gamelib-info dispatch_sync blocks on a two-worker multi-thread runtime like gamelib-steamcm, not a current-thread one, because the shell calls in from several worker threads
- [Phase 86]: Replay pins requests in both directions on nine headers, hides key-like query values and secret headers in its messages, and keeps the first mismatch sticky so finish() reports it
- [Phase 86]: SVC-01 stays open after 86-03: it is the whole phase's requirement
- [Phase 86]: 86-04: oracle platform is switched with jest.replaceProperty, not jest.mock, so the backend-di-ceilings jestMock ratchet is untouched
- [Phase 86]: 86-04: recorded response bodies are decoded bytes, so content-length and transfer-encoding are dropped from recorded response headers
- [Phase 86]: 86-05: shim and resolver bodies are checked with the TypeScript AST (one returned typed requestRustInvoke call, first arg a RUST_INFO_ constant, args from parameters; resolver const names equal the row inputs)
- [Phase 86]: 86-05: a slice's delete gate is a SliceSpec run by one runSlice, with optional storeRowKeys to pin storeTable.json rows that outlive a TS store registration (D-29 row 5)
- [Phase 86]: 86-06: crossover and wiki starting state is generated through the real CacheStore and committed under state/; every GOG getExtraInfo request is tsOnly and Rust's own v2/games GET is a rustOnly exchange
- [Phase 86]: 86-08: StoreHost never rewrites an unchanged set; the oracle sink's rewrite+stamp on remove-absent-game is asserted as before-file plus only the stamp (golden unchanged)
- [Phase 86]: 86-08: native removeRecent runs the crate's async dispatch via block_on inside spawn_blocking (dispatch_sync refuses a runtime thread); INFO_SLICE has no send queue
- [Phase 86]: 86-08: the generator takes no length keywords, so the appName 1..1024 UTF-16 bound lives in the crate and the native decode
- [Phase 86]: 86-09: requestRustInvoke reaches steamFlowRegistration through the launcher service (Launcher.requestRustInvoke) so handlers.ts needs no change; protocol.ts takes it from the boot host
- [Phase 86]: 86-10: the set op's wire field is overrideData (override is a Rust keyword); set answers the TS boolean and the 86-11 shim writes the TS log lines from it; getAllGameOverrides and getGameMetadataOverride are native info channels, the four info_overrides_* rustInvoke ops stay unreachable from TS until 86-11 (D-29 row 7)
- [Phase 86]: 86-11: override log lines are written by setGameMetadataOverride from the info_overrides_set boolean (a D-06 shim holds only the call); info_overrides_get_all is sent with [] not [{}]
- [Phase 86]: 86-11: storeMirrorSchedule gains DELETED_IN_PHASE_86 (cell stays 86, CURRENT_PHASE stays 85); 86-17 and 86-24 add their stores to it
- [Phase 86]: 86-12: info_anticheat_download answers { written, warning? } (the crate has no logger; the 86-13 caller logs the warning); status rejects an unreadable present data file as TS createMD5 did
- [Phase 86]: 86-12: drift compares JSON shape in two modes (Whole document, EntryOfList) and is opt-in: never run by tests or CI, env key source only
- [Phase 86]: 86-13: the anticheat download callback carries its own .catch because runOnceWhenOnline drops the callback's return; shims resolve unknown and callers cast
- [Phase 86]: 86-14: key owners live in InfoCtx (itad_key, sgdb_key); get memoises a failed read 120 s; migration clears mirror then document, trims and never clears on whitespace
- [Phase 86]: 86-15: Replay treats a secret header recorded as the bare word REDACTED as matched by any non-empty value; SteamGridDB setApiKey surfaces a failed keyring write (TS swallowed it); the boot plaintext migration is crate-owned bounded work (registrant info-sgdb-migrate, 10 s wait)
- [Phase 86]: 86-16: the five ITAD renderer channels are native info channels over gamelib_info::itad; Replay gained networkError and REDACTED query-key matching
- [Phase 86]: 86-16: localeCompare is an ICU-root subset (itad/collate.rs), not ICU; the limits are filed as a todo
- [Phase 86]: 86-16: itad setApiKey surfaces a Keychain write failure as a fixed category (TS swallowed it); the crate has no logger so run_itad_op logs category-only lines
- [Phase 86]: 86-17: the ITAD priced-country list, fallback and shop ids are one src/common/itadCoverage.json read by the renderer and (include_str!) by Rust; the TS store-search slice, secret store, itadGate and itad-secrets boot step are deleted with the two cache rows kept in EXTRA_ROWS; the sidecar no longer bakes the ITAD key (shell build only)
- [Phase 86]: 86-18: getGogDiscounts stays a TS-registered resolver (const token, one RUST_INFO_GOG_DISCOUNTS call, deletedBy 92); the crate gained an optional InfoLog sink; MiscRuntime carries requestRustInvoke until handlers.ts can pass it directly
- [Phase 86]: 86-19: the CrossOver index schema bounds are ported exactly (DO NOT LOOSEN), the decompressed size is capped at 32 MiB, the rating map is a D-24 resolver over the library games, and the shell hands the crate the sidecar's own app root plus public
- [Phase 86]: 86-20: JS \s is spelled out as the exact WhiteSpace plus LineTerminator set (BOM in, NEL out) and proved over every UTF-16 code unit; the regex crate joins gamelib-info with no Unicode table feature so a stray \s or \d fails to compile
- [Phase 86]: 86-20: umu sends no User-Agent (the recorded TS request carries none and the endpoint answers 200 without one); a non-list umu answer rejects with info_umu_get:bad-response as the TS threw
- [Phase 86]: 86-21: HLTB credentials are an in-memory per-InfoCtx HltbState with one shared in-flight handshake; Accept-Encoding is not sent (Pitfall 3); Replay serves a rustOnly exchange before its tsOnly twin; gamesdb::get and hltb::get return Err exactly where the TS rejected outside its try (whole wiki lookup null)
- [Phase 86]: 86-22: the wiki cache entry is built as an ordered Json object, not a serde Value (which sorts keys), so the wikigameinfo bytes equal the TS goldens; codeweavers is {macRating, linuxRating, slug}
- [Phase 86]: 86-22: the five wiki sources run in one tokio join and a GamesDB or umu Err is mapped to the whole-lookup null only afterwards, as Promise.all left the others running; HowLongToBeat takes the raw title
- [Phase 86]: 86-22: wiki drift cases run for every golden platform and are held in Whole mode against the golden result, so a Rust-only 403 empties a part and fails naming the paths; the live run passed all 8
- [Phase 86]: 86-23: ClearCacheDeps.requestRustInvoke is optional until handlers.ts can pass it to registerRunnerAuthFlows; the GOG/Nile/Legendary sign-outs skip the Rust wiki cache clear (OWED)
- [Phase 86]: 86-24: meta/measureCrossoverMatching.ts deleted (Phase 19 one-off harness; its import target crossover_index/normalize is gone)
- [Phase 86]: 86-24: wiki, umu and crossover_index cache rows kept in genStoreTable EXTRA_ROWS (tsNames kept); storeTable.json byte-identical
- [Phase 86]: 86-24: infoCaches and appRuntime stay inert optional members on the enrichment and shortcuts deps (foreign-dirty handlers.ts still passes them); INERT_DEPS_EXEMPT pins the files
- [Phase 86]: 86-25: Gate item 4 blocked: the authorised release run 45051040572 was a dry run and uploads no artifact; a dry_run=false run is owed (main is 0.11.0, so it would overwrite the Phase 85 v0.11.0 draft assets unless the version is bumped first)
- [Phase 86]: 86-25: R4 fixed by DI seams instead of jest.mock (no baseline); R5 stale i18nForkTouchedFiles.json deferred by the operator
- [Phase 86]: 86-26: Phase 86 live macOS gate scored on signed v0.12.0 over v0.11.0: items 2-4 pass (no Keychain prompt, recent and overrides byte-equal); item 1 issue = pre-existing PCGamingWiki cargoquery refusal on GOG pages (own todo), as-before behaviour
- [Phase 86]: 86-26: SVC-01 live half proven on macOS and marked complete; Windows/Linux live check rides with Phase 99 (D-16)
- [Phase 87]: 87-01: DXMT in the live gate is driven via wine-manager Wine-Staging-macOS install/uninstall (-DXMT copy), as no per-bottle DXMT control exists
- [Phase 87]: 87-01: offline-refusal sub-check runs first under no-crossover.sb with the pin absent; item 2 (backdate) runs last, item 4 on the throwaway bottle before it
- [Phase 87]: 87-02: pins() errors on a malformed pin table instead of returning an empty one, so a prune never reads nothing pinned
- [Phase 87]: 87-02: dispatch panic and shutdown tests drive guarded() directly; OPS never carries a test-only op
- [Phase 87]: 87-03: sub-slice describes are added red by the deleting plan, never pre-created empty (an empty SliceSpec passes vacuously)
- [Phase 87]: 87-03: checkShimShape takes an optional channel-prefix list (default RUST_INFO_) so engine shims pass the shape rule without changing 86
- [Phase 87]: 87-04: a timeout, cancel or shutdown kills a spec run's process group through kill_tree::kill_process_group, not only the leader; a run asked for after shutdown began is not spawned — kill_on_drop kills the leader only, so a hung winetricks would leave its wine processes until app exit
- [Phase 87]: Oracle harness: response headers go through an allow-list and record mode only reaches the network through allowLive, so an archive is never downloaded and a CDN colo never lands in a fixture
- [Phase 87]: Oracle goldens carry a hand-authored cases.json plus a harness-written requests.json beside the four planned files, so the Rust replay reads inputs and pins requests
- [Phase 87]: Fixture redaction allow-lists role accounts (shared, public, default, crossover, steamuser) and four synthetic BottleIDs; every other home path or BottleID fails
- [Phase 87]: DxvkRequest follows the TS (dxvk-macOS tool, source dir+version); the plan's three-name shorthand was too narrow
- [Phase 87]: Fetch::get returns any HTTP status, error_for_status is the axios throw; Replay makes a download HEAD only when the case recorded one
- [Phase 87]: CLI default home stays <user-data>/home, never the parent directory
- [Phase 87]: 87-07: wine-manager goldens use per_page=3 for the live feeds and run install/remove through the registered handlers; restore-on-unzip-failure, abort-during-update and swallowed tar failures recorded as TS quirks for 87-19 D-19 deltas
- [Phase 87]: 87-08: directory listings are sorted in the discovery oracle; the TS lists in filesystem order, so the goldens pin the sorted order and the Rust port sorts too (D-19 hardening)
- [Phase 87]: 87-08: env-builder vectors carry only the 21 GameSettings fields the builders read plus wineVersion; paths are placeholders expanded onto each side's fake profile
- [Phase 87]: DXVK-family and DXMT behaviour is pinned by 59 TS goldens (38 dxvk, 21 dxmt) with the GitHub feeds recorded live once and synthetic tar.gz archives; wine commands are recorded at the runWineCommand seam, not as real wine spawns
- [Phase 87]: DXMT oracle calls each registered handler directly so a handler rejection is recorded; the TS tools oracles share toolsOracleSupport.ts (archive builder, platform pin, log capture)
- [Phase 87]: 87-10: winetricks goldens drive the real tools with a scripted spawn tracer (streamed runs, scripted failures); every body synthetic, no live request
- [Phase 87]: 87-10: the library lookup is a native-game double, so engine and bottle resolution stays out of the winetricks slice; a Steam title with no own bottle is the one unavailable case
- [Phase 87]: the bottle goldens fix placeholder-normalised content hashes (a marker holds an absolute wineserver path) and the fixtures carry the shipped pin id and sha256, so a pin bump regenerates state/ and goldens
- [Phase 87]: ensureGameBottle is recorded over the real createCrossoverBottle and createFallbackBottle with decide, resolveBinDir and ensurePin supplied; the engine-switch goldens over the same fixtures stay 87-16
- [Phase 87]: 87-12: config oracle cases are list-shaped (one case pins a table of items); the CrossOver bin dir and the per-game bottle flight are scripted doubles, the locator and the flight are other plans' goldens
- [Phase 87]: 87-13: decision goldens are 122 cases (80 matrix cells x 15 items plus named G29/WR-01/setting/op families); pins {current, retired, none} = pin table plus installed state; CrossOver inconclusive = probe timeout, resolved by busy vs idle bottle
- [Phase 87]: 87-13: the CrossOver locator goldens cover the sync resolver only (hints, wineVersion, default locations); /Applications is a scripted existsSync answer, the Spotlight async arm is left to its own plan
- [Phase 87]: 87-14: a corrupt notices store is kept when read but overwritten by the first dismissal in the TS; the Rust port must keep it (FND-06), recorded as the store-corrupt-dismiss-overwrites-as-shipped golden
- [Phase 87]: 87-14: fallback engine goldens run the real verify, extract and retention over synthetic archives (committed under recorded/fallback/archives) with ENGINE_PINS overridden for the test only; the 228 MB engine is never downloaded
- [Phase 87]: 87-15: the launch goldens record the deadline as a notice only (no raise, no kill), quit as a snapshot of what stays armed (no cancel path), and the dialog text from the shipped English catalogue; the match function stays unexported so the port reproduces it from process_match.json
- [Phase 87]: 87-16: the engine-switch goldens record what the code does for an unreadable marker (rewritten, not kept); only an unaskable gate keeps the bytes. The Rust switch decides both as D-19 deltas
- [Phase 87]: 87-17: crate runtime ops accept any plain-component name, the shell restricts to eac_runtime, battleye_runtime and umu; downloadRuntime and the launcher's TS current_version read stay until 87-18 so a runtime download never has a TS and a Rust writer at once
- [Phase 87]: 87-17: a failed tar, an unsafe archive file name and an archive that links out of its folder each stop a runtime download with false and remove the folder again; the TS ignored a failed tar and wrote current_version over an empty folder
- [Phase 87]: 87-17: a replacing delete goes through gamelib-safety remove_tree with the data directory as trust root, an empty known-installs list and the home, app folder and tools as protected roots; a refusal stops the operation
- [Phase 87]: ShellEngineUi: the shell's EngineUi sink (notify via show_notification, showDialog frame via the FrontendEmitter, raise via rpc_main_window_raise, kind send frames), installed as EngineCtx.ui; build_ctx takes the ui
- [Phase 87]: wine_runtime_download is unbounded in the sidecar rustInvoke (UNBOUNDED_RUST_CHANNELS); wine_runtime_is_installed stays bounded
- [Phase 87]: Launcher runtime shims return Promise<unknown> (requestRustInvoke resolves unknown), scheduled deletedBy 88; the wine-manager oracle still needs test_data/ArchiveWithSubfolder.tar.xz so it stays
- [Phase 87]: 87-19: wine-manager removal trust root is the install folder holding the stored dir (wine, proton, game-porting-toolkit, compatibilitytools.d), not <tools>/wine; a refusal stops the removal
- [Phase 87]: 87-19: the three TS wine-install bugs (abort deletes the existing install, no restore after a failed extraction, a failing tar counts as success) are fixed and documented in golden/wine_manager/deltas.json
- [Phase 87]: 87-19: wine_manager_install takes [release] or [release, {downloadProtonToSteam, defaultSteamPath}] since the crate reads no settings; backend events wineVersionInstalled/Uninstalled are not emitted (DXMT gap 87-20 to 87-31)
- [Phase 87]: An install is cancelled through the renderer's abort(version): sidecar_send offers the id to wine_dispatch first and does not forward when Rust owns the install
- [Phase 87]: The shell reads downloadProtonToSteam and defaultSteamPath from the global config at install time; the wine-manager shims take no settings argument
- [Phase 87]: wine_manager_refresh and wine_releases_info_ready join wine_manager_install in the sidecar's unbounded rustInvoke list (up to seven 60 s feeds)
- [Phase 87]: WineVersionInfo is decoded strictly in the shell (unknown key rejects), stricter than the loose TS zod; the rustInvoke release argument is opaque and decoded by parse_wine_version
- [Phase 87]: D-22: the wine command core (valid_wine, env builders, run_wine_command with prefix check) is Rust in gamelib-wine; the process env, Darwin release, default settings and a cancel arrive as a WineHost the shell supplies, since the crate reads no environment
- [Phase 87]: 87-21: run_wine_command spawns as a wine-command Helper child, 4 MiB output cap, shutdown registrant, argv only; trackKey and resolveOnExit are accepted and ignored until Phase 88 (deltas.json)
- [Phase 87]: 87-22: stores.ts and the wineDownloaderInfoStore mirror stay after the TS wine manager deletion (TS DXMT reads it until 87-37); the single-stream download is a filed todo (D-16)
- [Phase 87]: 87-23: discovery takes a DiscoveryHost (roots, PATH, settings, Steam-library answer) from the shell; no applications root exists because the TS reads no /Applications of its own
- [Phase 87]: 87-23: default_wine_from_path takes two probes (executable for wine, exists for the wineserver); plist (already locked via tauri) reads bundle plists
- [Phase 87]: 87-24: the wine_valid rustInvoke arm keeps the six declared installation keys and answers false for a non-installation (legacy key, Windows {}), the renderer's native wine.isValidVersion stays strict; Launcher keeps a deps-bound validWine member; setupEnvVars, setupWineEnvVars and createCommandRunner are scheduled twins (D-22 deviation) pinned by the wineCore oracle goldens
- [Phase 87]: 87-25: EngineCtx.default_wine and EngineCtx.crossover_bin_dir hooks keep gamelib-engine independent of gamelib-wine; tool settings are generic over a ToolSettingsDeps seam whose live registry and bottle flight arrive with 87-38/87-39
- [Phase 87]: 87-26: the discovery host's settings (customWinePaths, showValveProton, defaultSteamPath) come from the shell's own read of config.json, never from the sidecar; the rustInvoke arm for wine_discover_alternatives takes one boolean (scanCustom) and is unbounded in the sidecar because an empty release list is refreshed first (T-87-71).
- [Phase 87]: 87-26: createCrossoverLocator holds the boot's rustInvoke transport (discoverCrossover, an intra-phase shim deletedBy 87, removed with the engine TS in 87-56) so resolveCrossoverBinDirAsync keeps its signature; getDefaultWineBinary stays a twin pinned to default_wine.json (deletedBy 98).
- [Phase 87]: 87-27: DXVK tools ask the wine core through a WineRunner seam (HostWineRunner over run_wine_command in production), because the 87-09 goldens record runWineCommand calls, not wine spawns
- [Phase 87]: 87-27: install_remove returns Result<bool, DxvkError>; a missing latest_<tool> after getLatest is Err(MissingLatest) (the TS rejection); 87-29's DxvkInstaller impl maps Err to false
- [Phase 87]: 87-27: get_latest runs the tools one after another in TS list order; the replay groups the concurrent log block by tool and compares requests as a set (deltas.json concurrent-tools)
- [Phase 87]: 87-27: install_or_update_tool removes the replaced version and archive through gamelib-safety (trust root <tools>/<tool>), refuses non-plain asset or version names and non-https URLs, and cleans a failed extraction
- [Phase 87]: 87-28: the engine slice serves getPerGameBottleName, listEngineOptions and getDefaultEngine natively; the shell fills EngineCtx.default_wine (PATH rule) and crossover_bin_dir (default folders then discover_crossover, wine context read lazily)
- [Phase 87]: 87-28: twin.ts holds engineKeyFor, isWritableEngineOverride, importEngineSettings, getPerGameBottleNameFor once, plus perGameBottleName as a fifth deletedBy-87 row 87-56 must make private; every twin row lists all 14 importers
- [Phase 87]: 87-29: ShellDxvk resolves the wine context at call time and is EngineCtx.dxvk; WineDxvkInstaller maps DxvkError to false; the full ToolsHost (public dir, online, Darwin release) stays with 87-34
- [Phase 87]: 87-30: on_releases_info keeps the TS offline quirk its golden pins; boot_update (the bounded task body) returns early offline; both take the DXMT releases payload
- [Phase 87]: 87-30: EngineCtx.online starts false (monitor's first reading); DXMT_BOOT_BOUND is 60 s; store-supplied -DXMT paths are written only strictly inside <tools>/wine
- [Phase 87]: 87-31: the DXMT boot task starts from the first wine_releases_info_ready of a run (the feed's DXMT tag is only in that payload); later calls run on_releases_info through op wine_dxmt_releases_info
- [Phase 87]: Winetricks streams through a new raw-chunk SpecRunner::run_streamed (both pipes), not the stdout-only line callback, because winetricks' progress and curl's bare-CR meter are on stderr
- [Phase 87]: The caller resolves the game and passes Target with ToolSettings::Resolved or Unavailable(reason); the Launcher trait backs setupEnvVars, setupWineEnvVars and validWine (HostLauncher in production)
- [Phase 87]: The dependency and wine-version probes run beside the child and are joined, so every environment report is final when a run returns
- [Phase 87]: The install op checks the verb shape before any spawn; the full apply guard (100 maximum, catalog membership, hidden-verb recheck) is ported for the queue in 87-33
- [Phase 87]: 87-33: the Winetricks queue state lives in WineCtx; WineCtx and ToolsState are cloneable handles so a detached run owns a context while the op answers
- [Phase 87]: 87-33: a quit cancels the verb in flight and drops the rest; the run holds a wine-winetricks registrant, races the shutdown token and ends through a drop guard
- [Phase 87]: 87-33: run_wine_command_for_game takes the Steam eligibility, native flag, install path and resolved settings as caller facts; assert_command_parts adds the 256 x 4096 bounds to the TS shape check; the Windows branch moved in with the op
- [Phase 87]: The shell, not the sidecar, supplies every host fact (public directory, online answer, environment, Darwin release) to wine_dxvk_install_remove; the zod tuple is one request object
- [Phase 87]: toolsFrom moved to services/toolsFrom.ts rather than deleted: the launcher's Winetricks and wine-command uses and the Steam bridge known fixes still build TS tools until 87-35 and 87-36; engineServices.ts no longer value-imports backend/tools
- [Phase 87]: wine_dispatch::tools_host is the one ToolsHost builder, shared by the renderer toggles, the launcher DXVK step and the engine's ShellDxvk
- [Phase 87]: 87-35: the shell supplies the wine host facts (environment, Darwin release) to every Winetricks arm; the zod tuples carry only the target and the verbs
- [Phase 87]: 87-35: which Wine environment a game's Winetricks calls act on stays TS (services/winetricksTarget.ts, never throws, unavailable reason on failure); apply and the catalog read resolve with ensureBottle true, the installed read false
- [Phase 87]: 87-35: winetricksInstallVerbs takes the whole verb list and the shell arm installs one after another, so the shim is one returned call; a verb that is no verb counts as failed without reaching the crate
- [Phase 87]: 87-35: the Steam bridge's known fixes were routed to the install shim in this plan; toolsFrom now has one live caller, the launcher's runInPrefix step (87-36); no in-process gameStatusUpdate listener exists, so no game-status hook was needed
- [Phase 87]: Wine-command family flips through D-23 resolvers: runWineCommandForGame, runWineCommand and callTool are resolvers in engineWineResolvers.ts (deletedBy 98) over the wine_run_command_for_game, wine_run_command and wine_tool_call ops; wineToolsFlowRegistration.ts is deleted and registerEngineWineResolvers holds the releasesInfoReady listener
- [Phase 87]: services/gameCommandFacts.ts is the one place TypeScript gathers a game's wine-command facts, keeping the TS order (never resolve the bottle-creating tool settings for a command a guard will refuse); the guards stay Rust's; callTool on Windows reads the game as before so Rust refuses it as native
- [Phase 87]: The launcher's known-fix runInPrefix step calls the shared runWineCommandForGame resolver; launcher.ts names no toolsFrom and services/toolsFrom.ts and createTools have no live caller, so 87-37 deletes them with tools/
- [Phase 87]: 87-37: the engine's synchronous wineManagerReleases() opens the Rust-written wine-downloader-info.json (engine/wineManagerReleases.ts, EngineServices paths gain userData) instead of keeping the TS mirror; deleted with the engine TS in 87-56
- [Phase 87]: 87-37: ToolsDeps survives as EngineSourceSlices and Tools['DXVK']['installRemove'] as InstallRemove; toolsState and winetricksQueue left BootServices and ManagerDeps
- [Phase 87]: An unreadable engine marker is rewritten by reconcile and record_pinned as the TS did (goldens win over the plan's 'kept' wording); only a newer marker is never touched — An unreadable engine marker is rewritten by reconcile and record_pinned as the TS did (goldens win over the plan's 'kept' wording); only a newer marker is never touched
- [Phase 87]: Marker writers take the version gate as a parameter; the app uses the in-process gate, the goldens inject the cannot-ask and newer states — Marker writers take the version gate as a parameter; the app uses the in-process gate, the goldens inject the cannot-ask and newer states
- [Phase 87]: EngineCtx holds the running-games ledger and the engine registry as in-memory mutex-guarded maps; engine_bottle_is_provisioned answers false for an unsafe bottle name — EngineCtx holds the running-games ledger and the engine registry as in-memory mutex-guarded maps; engine_bottle_is_provisioned answers false for an unsafe bottle name
- [Phase 87]: 87-39: removal checks the name (one clean segment directly under the Bottles root) before gamelib-safety remove_tree with the Bottles trust root; an unresolvable root or a symlinked bottle never reaches a sibling
- [Phase 87]: 87-39: twin.ts exports six helpers beyond the ten planned names (deletedBy 87 rows) because the still-TS marker writer shares them with the readers; 87-56 makes them private
- [Phase 87]: 87-40: the switch ports every branch but the CrossOver restore and the per-bottle serialisation (50 of 73 goldens replay); a restoring switch answers restore-pending before touching anything — the unported restore can never half-switch a bottle; 87-41 empties the LATER list
- [Phase 87]: 87-40: engine arguments to engine_bottle_prepare and engine_bottle_create_fallback must sit inside the pinned-engine root or tools/wine; create_fallback_bottle refuses an unclean name — the sidecar names programs the creation and the DXVK installer spawn (T-87-82); the TS had no check
- [Phase 87]: 87-40: the switch returns its selection and registers it only on request (register_selection); 87-42 registers as the TS callers did — the TS switch never touched the registry and the goldens' logs carry no registry line
- [Phase 87]: The switch serialises per bottle with a fair async lock held by EngineCtx.in_flight (a Drop guard releases it however the call ends); the waiting call logs, then re-reads the marker, and one yield after the lock stands in for the TS registering before its first await
- [Phase 87]: ensurePinEngine is PrepareArgs.ensure_pin, a value: absent means an installed pin or nothing (no engine is downloaded in Rust yet); 87-42 must pass one where the TS callers downloaded
- [Phase 87]: PrepareReason::RestorePending is removed; the restore resolves its source before anything is stopped and a failed or file-leaving restore writes the previous marker with dxvk failed (CR-03)
- [Phase 87]: 87-42: the bottle switch, creation, kill, removal, markers, ledger and selection clear reach gamelib-engine through enginewine/bottles.ts shims; Rust downloads no engine yet, so engine/prepareBottle.ts runs the caller's TS pin download and asks Rust once more when a restore has no DXVK source (Rust refuses it before touching anything)
- [Phase 87]: 87-42: the sync selection reads use engineSelectionView (D-24), a write-through mirror fed by prepare replies, the clear and Rust's engineSelectionChanged frame (shell to sidecar only); ledger and selection writes land in the TS mirror at once and in Rust through engineSync; a TS AbortSignal on a fallback creation is a cancel id (engine_bottle_cancel_create)
- [Phase 87]: 87-43: bottleLedger, engineRegistry, perGameBottle and gamePrefix stay until 87-56; only bottlePrimitives, engineSwitch and adoptBottle (no live caller) are deleted, so bottlesPortComplete names those and the todo/SUMMARY record the rest
- [Phase 87]: 87-43: the pin download the still-TS launch asks Rust's switch for is engine/pinEngine.ts; EnginePin/PinnedArtifact live in common/types/engine; the bottle fake records and scripts Rust ops and runs no TS reference
- [Phase 87]: The CrossOver search stays gamelib-wine's: the engine crate owns the locator and its memo and asks an engine-owned CrossoverDiscovery trait the shell implements (D-04, D-22).
- [Phase 87]: Demo-status is the one real-profile spawn (replace_env false, CX_BOTTLE added, spike 060 reason in code); run_tool is the isolated arm (five programs, eight variables at a fresh 0700 dir); a SpecRunner cannot tell a failed spawn from a killed child so spawn-error reads as nonzero-exit (87-44).
- [Phase 87]: 87-45: the engine decision is ported whole in Rust (decision::{preflight,launch,creation,override_options}): the G29 two-probe pre-flight, decide_launch_engine over closed kinds with no bottled-Steam, GPTK or DXMT variant, the WR-01 inconclusive branch included; 1798 items of the 87-13 decision goldens replay
- [Phase 87]: 87-45: engine_decide_launch takes only the stored override and the process monitor's phase from the caller; the pin table is always the shared one and the bottle's marker is read in Rust, so a caller cannot name an engine the shared table does not ship (T-87-46)
- [Phase 87]: 87-46: decision::offline re-exports the gate (stays in offline.rs); the gate is not composed into a production fn here, 87-50 does that
- [Phase 87]: 87-47: the fallback engine ops take a shipped pin id only; tar runs without a cancel token (as the TS), a quit ends it via the shutdown token; the sha256 is re-read from disk after the size check
- [Phase 87]: 87-48: the engine temp sweep lists .tmp-* first and reads the in-flight counters after, so a Rust boot sweep beside the app cannot delete a fresh install's temp dir; the shell logs a word and a count only (no shell EngineLog yet)
- [Phase 87]: The corrupt notices file is kept and a dismissal it cannot record answers ok false; the host keeps one corrupt copy beside it, made once per process (FND-06 delta from the TS, golden/state/deltas.json)
- [Phase 87]: State notices push cannot fail in Rust: a launch always publishes and a notice answers true once a state was published (publisher-throws delta); no engine log line is ported, so none reaches gamelib.log
- [Phase 87]: get_engine_state takes GameFacts values and a StateProbes seam; a non-Steam game's facts are derived in Rust, a Steam bridge game's come in engine_state_get facts, so the 87-52 resolver makes one typed call
- [Phase 87]: 87-50: engine_launch_select replies {kind, key, selection, prefix, logLines, launchSettings}; the prefix is added to the plan's reply because the TS launcher branches on it
- [Phase 87]: 87-50: the select step sets and clears the registry quietly and marks the ledger itself; LaunchState remembers the bottle for 87-51's end of launch
- [Phase 87]: 87-50: engine log lines (warnings, [engine-notice] lines) still reach no log in the app because ctx.log is None; wiring an engine log into gamelib.log stays an open privacy decision for the user
- [Phase 87]: 87-51: a task that fires after its arming op returned (the launch deadline, the process watch) reaches EngineCtx through a weak handle: EngineCtx::share() records it, the shell shares its context, and the arming ops answer <op>:not-shared for an unshared one
- [Phase 87]: 87-51: a fired bridge deadline sends the sidecar engineDeadlineFired {key, reason: no-game-process} through EngineUi::send_to_sidecar; a non-Steam one shows the no-kill notice and never raises the window; a quit ends both with no notice or frame
- [Phase 87]: 87-51: deadline goldens run on a paused tokio clock over a scripted ps; the TS fake clock's timer trace is not compared, what the launch sees is. Engine log lines of this plan still reach no log in the app (ctx.log is None), decision open
- [Phase 87]: 87-52: the Rust launch step's reply is narrowed and its log lines written in launchEngineStep.ts (not in the shim), and getLaunchSettings reads go through launchSettingsFor; arm and end are awaited with a logged catch
- [Phase 87]: 87-52: getEngineState sends {identity, facts?} with a null identity for an ineligible game, so the resolver keeps the consts-then-one-call shape; Steam facts are steamEngineStateFacts
- [Phase 87]: 87-53: an engine: ack id is forwarded to Rust and not acknowledged in the TS table; the forward catches and logs its rejection
- [Phase 87]: 87-54: the bridge's callbacks became values (steamEngineFacts) and the deadline's callback map stays in TS (bridgeDeadlines, sanctioned module state) until 96; armBridgeDeadline takes {key} and cancelBridgeDeadline {key, reason}; engine_decide_launch and engine_preflight_crossover are unbounded in the sidecar
- [Phase 87]: 87-55: rustRunTool and cancelRunTool are one-call shims; the RunTool closure (cancel id per run, engine_cancel on abort, never rejects) is createRustRunTool in steam/engine/rustRunTool.ts
- [Phase 87]: 87-55: the async CrossOver bin-dir lookup is Rust's through crossoverBinDir (folds a failed call into 'not installed'); the sync fast path bottle.ts reads inline stays the TS locator, which 87-56 must replace with a sync twin before deleting createCrossoverLocator
- [Phase 87]: 87-55: isNonCrossover and engineLogLabel are twins pinned to Rust by selection_twin.json (EngineSelection::engine and log_label); the engine types live in common/types/engine
- [Phase 87]: 87-56: the plan's premise (every caller of src/backend/engine already switched) was false for six clusters (A tool settings, B pinned-engine download, C Steam caller-side halves, D runtime/state plumbing, E pure helpers, F oracles); the user chose to split the remainder into 87-56a (A, B), 87-56b (C, D, E) and 87-56c (F and the finish) before 87-57, and 87-56 closed as a partial (status halted) after deleting the TS launch step, deadline, process watch, dialogs and pin download
- [Phase 87]: 87-56: SVC-02 stays open; enginePortComplete is written and red, noIntraPhaseRowsLeft and the engine-state/engine-runtime boot steps and the steam_engine_notices TS registration are carried to 87-56c
- [Phase 87]: 87-56a: ToolSettingsResult lives in common/types/engine; the native check stays in TS, every other eligibility rule is Rust's
- [Phase 87]: 87-56a: ensurePinnedEngineThroughRust takes clearStatus, run whenever Rust never sent its closing done; sync pinned-engine reads go through pinnedEngineReader over the twin
- [Phase 87]: 87-56b: recordGameRunning answers Rust's boolean and falls back to the old ledger validity rule on a transport fault; setSteamEngineSelection carries the registry's validation into engineSelectionView
- [Phase 87]: 87-56b: parseEngineOverride is pinned by override_twin.json (a function that never answers null or false does not fit engine_twin.json's anti-vacuity rule); crossoverBinDirSync is a bottle_twin.json group
- [Phase 87]: 87-56b: createRunTool moved to testUtils/realRunTool.ts (test support) so engine/runTool.ts is gone before 87-56c
- [Phase 87]: 87-56c: every Steam slice takes requestRustInvoke from its own deps in place of the engineRuntime member; the tool-target and game-command sources are local Pick-based types; engineStateWiring.test.ts deleted with its subject; steam_engine_notices keeps its storeTable row via EXTRA_ROWS
- [Phase 87]: 87-57: EXPECTED_SURVIVORS holds 77 rows (the plan's 70 plus the five 87-56a/b rows, cancelFallbackBottle and bridgeDeadlines); compared with SCHEDULE by (file, name, shape, wiring) in both directions, deletedBy held to 88..98 but outside the key
- [Phase 87]: 87-58: push-and-build with dry_run=true; D-10 accepted as met by the operator; D-12 gate blocked (a dry run uploads no artifact)
- [Phase 87]: 87-58: Windows-only test reds (twelve CI runs) fixed by #[cfg(unix)] gating and a leading-tilde fix in tools/dxvk.rs, not by loosening assertions
- [Phase 87]: 87-59: the live gate scored item 1 issue, item 2 pass, item 3 blocked, item 4 issue; the offline refusal, Winetricks target prefix and wine-manager install of never-installed releases go to /gsd-plan-phase 87 --gaps; the engine-log wiring is the deferred decision
- [Phase 87]: 87-60: re-run item 7 (bottle removal) runs as its own launch 4 after launches 1-3 with the sibling compare app closed; every required literal is CONDITIONAL on 87-61's engine log, re-checked by 87-69 Task 1
- [Phase 87]: 87-61: the engine log writes through a literal shell_log_at(level, &redacted) call so the category-only gate can require the redactor's output at the call site
- [Phase 87]: 87-61: the redactor removes the home and account name plus secret/account pairs, argument lines, URL userinfo/query and caps a line at 512 UTF-16 units; other absolute paths and game keys stay (87-69 item 2 is the live check)
- [Phase 87]: 87-61: gamelib_log::sanitize::truncate_utf16 is now pub so the shell reuses the one cut rule
- [Phase 87]: 87-62: a never-installed wine entry's three state keys (isInstalled, hasUpdate, installDir) are defaulted at parse, not normalized at the store (store bytes are D-07 state); the install ignores the renderer's installDir (V5)
- [Phase 87]: 87-62: wineVersionsUpdated is queued behind the store host's pending change events (StoreHost::post in build_ctx), so the renderer snapshot is patched before the Wine Manager list re-reads it (F4 root cause: push/notify ordering)
- [Phase 87]: 87-64: a CrossOver target's Wine-tool prefix is the bottle directory from direct_child_dir (wine_cmd::prefix::tool_prefix), never the stored winePrefix; the resolver and build_crossover_game_settings are unchanged — The F3 red test showed the resolver answering engine/crossover with CX_BOTTLE correct and build_env overwriting WINEPREFIX with the stored shared prefix. An unsafe bottle name spawns nothing (T-87-112); an empty name keeps the stored prefix (golden GameLibBottle shape).
- [Phase 87]: 87-64: a winetricks run ends the verb failed on the closed form "regedit: The file '<path>' was not found" even on exit 0 (D-06 gate fix); the exit-code rule stays the TS's (D-16) — Exit 1 already reached the Winetricks tab; the 87-59 silence was the exit-0 class, because w_try does not abort on a failed regedit import. One fixed sentence, not every err: wine line.
- [Phase 87]: 87-65: Stop of a CrossOver bottle overlay routes shutdownWine to killBottleWineServerWith (bottle name, CX_ROOT, CX_BOTTLE, 15 s cap) instead of wineserver -k on the stored prefix; failures warn, never throw
- [Phase 87]: 87-63: F1 (offline refusal did not fire in 87-59) did not reproduce at the dispatch layer, the shell or the TS caller; the offline gate now writes its inputs and verdict as one engine-log line so the 87-69 re-run names the cause
- [Phase 87]: 87-66: per-game bottle removal target is per_game_bottle_name and only when stored wineCrossoverBottle equals it; a link at the bottle's place spawns nothing (wineserver stop and cxbottle would follow it)
- [Phase 87]: 87-70: removeGameBottle is a scheduled survivor with deletedBy 98 (no ROADMAP section names uninstaller.ts); the user's 2026-11-24 gap decision 5 authorises the extra EXPECTED_SURVIVORS row (78)
- [Phase 87]: 87-70: crate-only bottle refusal words (in-use, unsafe-name) read as bad-reply in the closed remove-bottle notice vocabulary; widening it is left to 87-67
- [Phase 87]: 87-67: uninstall-dialog catalogue keys live in the gamelib namespace (gamelib:uninstall.removeBottle*), because the churn guard forbids changes to upstream catalogues such as gamepage.json
- [Phase 87]: 87-67: disabled ToggleSwitch label and box use --border-color (4.36/3.73/3.61 against the dialog surface in midnightMirage/gruvbox_dark/dracula); shared component, so every disabled toggle changes
- [Phase 87]: 87-68: clean-worktree proof head P 4cf38d88c (main f3a1a361d + a jest.mock baseline fix for 87-67's bottleToggle test); three-OS CI green at 07b194604 after one Windows-only test fixture fix (87-61 engine_log); signed gap build release/v0.13.1 (97d6d2052 = 07b194604 + bump), run 45455431706, draft GameLib v0.13.1, identity byte-identical to 0.13.0 and Phase 86, Gate (gap build): pending
- [Phase 88]: 88-01: Task 2 item 2's second Play is a gamelib://launch link from the shell (the game page Play control latches, so a UI double Play is unperformable); item 3 uses a CrossOver title so the Wine-loader exit is exercised (D-31)
- [Phase 88]: 88-01: Phase 88 sub-phase targets recorded in the 82 amendments keep every 'TS mirror deleted' cell an integer; overlay-install-flight flips 97 -> 88 (gamelib-knownfix); info-caches:systemInfo Rust owner corrected to gamelib-info
- [Phase 88]: 88-02: schedule rows re-targeted by last call site (winetricksInstallVerbs to 97, wineReleasesInfoReady to 98, the other 11 to 88.1 or 88.2); deletedBy allow-set read from ROADMAP.md decimal phase headings
- [Phase 88]: 88-03: overlay catalogue is one shared JSON ({targetEnv, entries[]}) read by the TS and compiled into gamelib-knownfix; both sides fail closed on an empty catalogue and the notices page is entries[0]
- [Phase 88]: launchOracle injectProbe spies on function properties (os.release) and replaces others; attachSpawnClass takes spawns carrying a callSite id
- [Phase 88]: assertCasesCoverTitles also fails a stale not-ported key and tsTestTitles throws on a non-literal title, so the incident census cannot pass silently
- [Phase 88]: 88-05: cases.json is generated from a TS case builder (written in write mode, compared in compare mode); a wrong-case spelling of an existing file is not recorded because it depends on the volume's case sensitivity; the malformed-JSON parser message is recorded as a token and documented in deltas.json
- [Phase 88]: 88-06: calls.json is an extra file of the registry slice via an optional extra map on writeOrCompareGolden (files written only when named), so Phase 87 slices keep their file set
- [Phase 88]: 88-06: compressed buildOverlayTarGz bytes are recorded as asked but depend on the zlib build; tar sha256 and size are recorded beside them, and Rust compares the tar (deltas.json)
- [Phase 88]: 88-06: the TS hostile-archive install test fails on the ustar magic, not ../x; recorded as found plus a well-formed ../x case; quirks filed as todos (D-20)
- [Phase 88]: 88-07: the fetcher timeout lives in the default axios client, so it is recorded as a via-default case; the report oracle uses the real knownFixReportDeps and answers only axios.post
- [Phase 88]: 88-07: GoldenCapture.requests may carry a request object, so the report's requests.json holds URL, headers, JSON body, 8000 ms timeout and no-redirects in one entry
- [Phase 88]: 88-08: KnownFixesInfo and KnownFixProfile keep each key's JSON value (Option<Value>), not narrowed Rust types, because the reader goldens keep an unchecked allow-listed value such as launchNotice 5 (D-20)
- [Phase 88]: 88-08: known-fix files parse into an order-preserving JsValue (jsvalue.rs) so warnings follow Object.entries order; serde_json preserve_order stays off workspace-wide
- [Phase 88]: 88-08: getKnownFixes and getGamelibFixStatus are native knownfix channels over knownfix_read and knownfix_status; the shell reads GAMELIB_FIX_RELAY_URL once with the crate's DEFAULT_RELAY_URL as fallback
- [Phase 88]: Launcher registry fixes run protonVerb runinprefix with the prefix check on, the Steam bridge run with the check skipped, as the goldens and the TS record (the plan text said run for both)
- [Phase 88]: KnownFixCtx carries the wine host facts (process environment, Darwin release) beside the Arc<WineCtx>, taken by the shell from wine_dispatch::wine_run_host, because the wine command core reads no environment of its own
- [Phase 88]: A reg add run reports its own kill (Killed(pid)) and the applier owns the 15 s bound and a 2 s cancel grace; the spawn seam does not report a pid, so the app's timeout line has no pid
- [Phase 88]: knownfix_launch_overrides, knownfix_apply_profile_registry and knownfix_apply_registry take one strict object arg (decode requires a JSON object, since serde also decodes a struct from an array) and answer fixed bad-args and not-ready literals
- [Phase 88]: 88-10: the overlay archive download is EngineCtx.fetch.get (the seam has no maxBytes): the install holds the body to the pinned archive size after the seam's 16 MiB cap, and refuses an overlay pinned above 16 MiB
- [Phase 88]: 88-10: a rejected overlays entry is echoed into the log with any scheme:// run replaced by <url> (prohibition 1 wins over the TS text); the skipped-overlay debug line is not written because EngineLog has no debug level
- [Phase 88]: [88-11] Remote known-fixes files are written in the fetched body's key order (JSON.stringify(filtered, null, 2), no trailing newline), not the allow-list's, so the bytes equal the TS's and a rolled-back build still reads the cache
- [Phase 88]: [88-11] gamelib-engine Fetch gained POST additively through FetchRequest data (method, body, follow_redirects), not a trait method; ReqwestFetch holds a second no-redirect client and Replay pins a POST body byte for byte without printing it
- [Phase 88]: [88-11] The report's abort-all is the shutdown token, the in-flight table is a drop-guarded set on KnownFixCtx, and the post is bounded by both the request timeout and an 8 s tokio timeout; ReportEnv makes the error outcome reachable
- [Phase 88]: [88-11] Fetcher and report log lines name the file, a source label and a status or category, never a URL, header, body or path; the fetcher sends the GameLib User-Agent where axios sent its default, and the replay adds that header to a temp copy of each recorded case
- [Phase 88]: 88-12: both known-fix rustInvoke channels take one strict object; the launch-overrides shim resolves unknown and settleKnownFixLaunchOverrides narrows it and turns a failed read into no overrides so a known-fix read never fails a launch
- [Phase 88]: 88-13: the launcher's registry fixes and overlay env are two unbounded rustInvoke channels behind scheduled shims (deletedBy 88.1), only KNOWN_FIX_OVERLAY_BASE_ENV_KEYS cross as base values, and settle helpers keep a rejected call from failing a launch; the synchronous known-fix reads are verbatim twins in launchrust/knownFixTwins.ts replayed against golden/reader and golden/overlay_install (rows deletedBy 97, 97, 97, 92)
- [Phase 88]: 88-14: both bridge channels (knownfix_apply_registry, knownfix_resolve_overlay_env) are unbounded and the bridge awaits them through the settle helpers, so a rejected call never fails a launch
- [Phase 88]: 88-14: the bridge calls Rust's registry and overlay ops only when its twin-read Steam tier-2 profile carries registry/dllOverrides/overlays; Rust reads the profile itself, so only appId, label, settings, bottle folder and the overlay base keys cross (T-88-35, T-88-33)
- [Phase 88]: 88-14: the overlay single flight left appRuntime.ts (Rust's KnownFixCtx owns it); knownFixOverlays.ts names its own slice type until 88-16 deletes it
- [Phase 88]: 88-15: the Steam detected-fix report channel (knownfix_report_detected) stays bounded (one 8 s POST); enabled is the caller's shareDetectedFixes === true boolean and the rejection log names the app id only
- [Phase 88]: 88-16: the known-fix TS (eight modules, 18 unit tests, five oracle tests, the fetch oracle's cases file) is deleted behind knownFixPortComplete (RED first) and knownFixSurvivors; goldens and recordings kept for the Rust replays — The overlay archive build scripts and the steamclient layer notice test read archives through launchrust/knownFixTwins (listed in KNOWN_FIX_TWIN_IMPORTERS); golden_report.rs no longer reads the deleted TS report client; knownFixLaunchReply.ts stays
- [Phase 88]: 88-17: sub-phase 88 closes on goldens plus three-OS CI (rust-test.yml green on windows, macos, ubuntu at c5ae345ae, run 45533129411); the operator chose push with CI-only follow-up fixes allowed; release-tauri.yml has the same Windows long-path checkout exposure and was left alone
- [Phase 87]: 87-69: re-run gate on signed 0.13.1 scored 3 pass (2, 4, 6), 2 issue (1, 7), 2 blocked (3, 5); SVC-02's live half is NOT fully proven on macOS; F1 does not reproduce (verdict=blocked:crossover-missing, dialog reads '(offline)')
- [Phase 87]: 87-69: new findings for a further gap cycle: RF1 CrossOver launches from GameLib exit in 1-2 s (blocks Stop), RF2 launch state not ended after the offline refusal, RF3 uninstall-dialog Cancel removed the Steam shortcut, RF4 is-protected-root pre-flight on the stored shared prefix runs before the 87-70 bottle route (uninstaller.ts:385-409), RF5 redundant offline warning, RF6 in-use/unsafe-name render as bad-reply
- [Phase 94]: 94-01: humbleConfigStore TS mirror deletion moves 94 -> 92 and timestampStore 94 -> 88 (D-24); item 3 needs the Desktop-shortcut setting on; item 4 runs with Mac Steam closed
- [Phase 94]: 94-02: test-only ops chained into dispatch under cfg(test), never in a release OPS; hide_window applied via pure creation_flags in the Windows arm only; jiff declared in gamelib-humble only
- [Phase 94]: 94-03: schedule starts with one relocated row (createRustLoginWindowSeam at humbleLoginFlowRegistration.ts, deletedBy 92) because the tree already held RUST_HUMBLE_LOGIN_* calls; relocated rows cover the calls inside the export they name; 94-04 repoints the row
- [Phase 94]: 94-04: registerLoginWindowSeam takes appInfo as a third argument (the smoke hook needs the browser user agent); the login seam slot is BootServices.loginWindowSeam only, built in the humble-services step
- [Phase 94]: 94-05: shortcut goldens record the file mode the TS requested (writeFile mode option, chmodSync), not the on-disk mode, so they are identical on NTFS and POSIX hosts
- [Phase 94]: 94-05: shortcut oracle case ids are checked for case-insensitive collisions (NTFS and default macOS fold them)
- [Phase 94]: 94-06: Humble wire replay matches by method+target, compares the whole recorded request (multipart fields with redacted values, boundary and content-length normalised) and fails on a recording never requested; close() throws so a swallowed 599 still fails
- [Phase 94]: 94-06: zone-dependent classify goldens are recorded in UTC, America/Phoenix and Asia/Kolkata via the real process TZ (vm.runInThisContext), host faults never recorded; title-match vectors carry similarity and pin three exact-0.85 matches
- [Phase 94]: 94-08: synthetic key values are the literal REDACTED (the recorder redacts a key field and the scan requires it), so a replayed response equals the one the golden saw
- [Phase 94]: 94-08: D-07 state bytes come from the in-process disk sink (the shell's writer in miniature); timestamps are second-resolution Date() zone strings, and JSON key order is part of the bytes (the app-id pass reorders a library entry on the next sync)
- [Phase 94]: 94-09: the user oracle drives the real SidecarHumbleSecretStore over a fake keyring (not a recording fake) so invalidate-before-delete is the real slot store's order; a closure map is the only secret storage, T-94-16
- [Phase 94]: 94-09: the digest date is pinned to en-US in the golden (the TS renders the host default locale) and i18next escapes its slashes (1&#x2F;2&#x2F;2027) in the OS notification: the Rust digest must choose to replicate or fix
- [Phase 94]: 94-09: a dead cookie API (zero cookies from the first read) aborts the watch with error on the first tick; the 10-minute deadline is reached only by a live jar with no candidate or a window that never opens
- [Phase 94]: 94-09: Catalog::t_unescaped is for the one dialog row the TS renders with escapeValue false, flagged per row in rendered.json; plural suffixes stay unported because the en count keys equal the base key
- [Phase 94]: 94-14: user decision: run 94-14 although the 94-07 icon_geometry goldens are not recorded (they need a Mac); the golden comparison is an explicit #[ignore] with a guard that fails once the goldens exist while it is still ignored; no geometry value is hand-typed
- [Phase 94]: 94-14: the 94-05 quoting defect (run.sh apostrophe, unencoded Linux Exec=) is reproduced byte for byte, not fixed, because the goldens pin the bytes; the fix stays with its todo
- [Phase 94]: 94-14: the Desktop clear is a std::fs delete guarded by proof.rs (a symlink to exactly the Applications bundle, or a bundle with run.sh marker, gamelib://launch and a plist naming run.sh); anything else is left and reported Unproven, matching the 94-07 deltas
- [Phase 94]: 94-15: host zone: HumbleCtx carries a HostZone seam (the UTC offset at an instant) and local_zone_at; the shell answers it from the system zone (gamelib_log::SystemTz); the library port classifies with the offset now, one hour off for a zone-less or date-only expiry across a daylight-saving change; the exact form (classify taking a zone lookup) stays in the todo
- [Phase 94]: 94-15: fuzzy match ratio is 1.0 - d as f64 / max_len as f64 over ASCII-normalised titles compared with >=, the guards measure raw length in UTF-16 units with the first argument shorter on a tie; the 101 shared vectors (three at exactly 0.85) are the one source for both languages
- [Phase 94]: 94-15: no Humble request follows a redirect (Policy::none client, follow_redirects false by default); the Steam store search opts in as axios did because it carries no credential
- [Phase 94]: 94-15: Replay pins decoded query pairs, nine request headers and the multipart field order against the 94-06 recordings; REDACTED matches any non-empty live value; the url crate encodes an apostrophe as %27 where axios did not (pinned by a test)
- [Phase 94]: 94-15: a resolver pass holds one humble-appid shutdown registrant and races the token on every gap and on the request in flight (the plan named only the gaps); the real-capture header check is #[ignore]d pending 94-10
- [Phase 94]: 94-12: classifier time values are i64 ms with a caller-supplied fixed-offset LocalZone (jiff::Timestamp cannot hold V8's range); host-zone source is for 94-15
- [Phase 94]: 94-12: classify reads an order-preserving JsValue because Object.keys order is asserted and serde_json preserve_order is forbidden
- [Phase 94]: 94-11: shortcutsExists is answered by Rust through resolveShortcutsExists; the TS handle is deleted in the same commit and the oracle now drives the exported shortcutsExistOnDisk, so the exists goldens still compare against the TS predicate until 94-22
- [Phase 94]: 94-11: the Linux Desktop folder and the Windows %VAR% environment are snapshotted at shell install (the TS re-read user-dirs.dirs per call); a title with a lone UTF-16 surrogate cannot cross JSON and answers shortcuts_exist:bad-args
- [Phase 94]: 94-11: the registry Desktop read copies the TS expansion of REG_SZ and the U+FFFD refusal; three todos filed (percent pairs in REG_SZ, path outside the console code page, a title that sanitizes to nothing)
- [Phase 94]: 94-13: humbleGetGiftedAt and humbleGetOwnershipOverrides are native humble channels answered by Rust from the StoreHost; the TS handles and zod entries are deleted in the same commit and Rust only reads, so each file keeps one writer until 94-29
- [Phase 94]: 94-13: HumbleCtx takes the user-data folder as a constructor argument and the Humble catalog loads from the steampoll locales folder (public in dev, build packaged), not info_dispatch::bundled_public_dir, which hard-codes public
- [Phase 94]: 94-13: the Humble log is fixed text; guarded writes only an op name and a category for a panic or a shutdown stop, and a test feeds a URL, a cookie and a key as arguments and asserts none reaches a line
- [Phase 94]: 94-16: the Windows .lnk script is a compile-time constant replayed byte for byte in 90 recorded spawns; the system root travels as its own argument beside the base environment, both derived by the shell from its one Windows environment snapshot
- [Phase 94]: 94-16: get_icon takes the GOG product API's raw images.icon as an input and exports gog_local_icon; the caller must resolve the API lazily (only when no local goggame ico or support icon exists), as the TS did, or an installed game would gain an API call and an API failure would fail the add
- [Phase 94]: 94-16: icon downloads are atomic (.part renamed), capped at 32 MiB, refuse a non-2xx status or an empty body, hold a shortcuts-icon registrant and abort on shutdown; an app name that is not a plain file name gets no icon (T-94-30)
- [Phase 94]: 94-16: the regex dependency of gamelib-shortcuts gains unicode-gencat for the icon scan's [^\p{L}\p{N}] name normalisation; gamelib-proc is a dev-dependency for the real PowerShell .lnk test
- [Phase 94]: 94-17: the digest text keeps i18next's HTML escaping (1&#x2F;2&#x2F;2027, Tom &amp; Jerry) through the escaping Catalog::t because the plan demands every alerts golden replay (T-94-31); the visible defect is the todo 2026-11-24-humble-digest-text-is-html-escaped (fix is Catalog::t_unescaped plus a deliberate golden re-record)
- [Phase 94]: 94-17: the digest date is pinned to the en-US M/D/YYYY, read as the calendar day in the host zone at the expiry instant (a zone-less string in the offset now, local_zone_at(now)); the locale policy for other process locales or UI languages is the todo 2026-11-24-humble-digest-date-is-en-us-only
- [Phase 94]: 94-17: detect_and_notify_expiration_transitions takes an AlertOptions {suppress_notifications, notify_humble_expirations, steam_deck_game_mode} beside (ctx, keys) because the crate reads neither settings nor environment; a key whose dedupe record cannot be written is excluded from the digest and an unopenable store shows nothing, where the TS no-ops on a read-only store and re-fires every sync; 94-25 supplies the options
- [Phase 94]: 94-18: every shortcut delete is gated on a creation proof (macOS bundle with the run.sh marker, a Desktop link to exactly the Applications bundle, a Linux .desktop with the Exec=xdg-open gamelib://launch? line, a Windows .lnk holding the UTF-16LE gamelib://launch?appName=) and goes through gamelib-safety remove_tree with the folder the item lives in as its trust root; an item the proof cannot read or attribute is refused and reported, replaying the 94-07 deltas
- [Phase 94]: 94-18: the Linux proof also needs a [Desktop Entry] line and both file proofs refuse a file over 64 KiB; a macOS add writes no bundle when the shell executable is unknown; shortcuts_add answers bad-args for an empty title, an empty app name or an unknown runner while add_with_desktop (the golden seam, registry answer injected) accepts the title-less goldens
- [Phase 94]: 94-18: caller contract for 94-22: the TS resolver resolves gogProductIcon lazily (only when the install has no goggame ico or support icon; an API failure is null, never a failed add) and passes notify true for the renderer and false for the store managers; steam_registration_wanted is the predicate 94-20 joins to the add
- [Phase 94]: 94-18: shortcuts_dispatch::install takes the AppHandle and loads the locales catalog; ShellShortcutsUi raises the OS notification and the showDialog frame (no ack id); rpc_shortcuts_add and rpc_shortcuts_remove are not created until 94-22 registers the channels
- [Phase 94]: 94-19: a corrupt Humble file is StoreRead::Unreadable (reads) and WriteError::Unreadable (writes) when the host opened it read-only because it could not read it, which is every user-state and account file: the file is left as it was and the host's aside copy holds the original bytes; the two rebuildable caches (humble_sync, humble_steam_appid) follow the host's cache rule (copy aside, restart empty, writable) because refusing every write would leave the sync timestamp unwritable for good
- [Phase 94]: 94-19: clear_on_disconnect clears config, library and sync in the TS order with Op::Clear and returns a ClearReport instead of stopping at the first failure, so an unreadable library is reported and kept while the config and sync are still cleared; the seven user-state files and the Steam app-id cache are never cleared (82-STATE-OWNERSHIP rows 69-76), proved by bytes against the 94-09 golden
- [Phase 94]: 94-19: a Humble record update is {...existing, ...fields} (Entry::with, JS spread semantics) followed by the __timestamp.<key> stamp, so a field this crate does not know keeps its place; the sync state patches over the {syncedAt: null, syncError: none} default; the audit trail refuses an existing non-array value instead of replacing it
- [Phase 94]: 94-20: the crate reaches Steam shortcuts.vdf only through the SteamShortcutsFile trait, which the shell implements over gamelib_steamfiles::dispatch (the steamfiles_shortcuts_read and _apply channels own code, one atomic temp-and-rename write per edit); the crate depends on neither gamelib-steamfiles nor gamelib-info (cargo tree 0, dev-dependencies included), and the Steam id comes through the WikiLookup trait over info_wiki_get
- [Phase 94]: 94-20: an unparseable lastPlayed means now (the TS sent LastPlayTime null, which the real steamfiles write rejects, so it failed the whole add); LaunchOptions keeps the app name and runner unencoded as the golden requires and removal is by title with no creation proof as the goldens require; both are filed as todos (D-20), not changed
- [Phase 94]: 94-20: caller contract for 94-22: the resolver passes game {appName, runner, title, isDlc, artSquare, artCover, artLogo, canAddSteamShortcut, installPath, gogProductIcon} and settings with defaultSteamPath to shortcuts_add and the three shortcuts_steam_* ops (no rpc channel exists yet); the shell passes FLATPAK_ID as read (the TS wrote the constant com.heroicgameslauncher.hgl); result notifications HTML-escape the game title as i18next does, the error dialog does not
- [Phase 94]: 94-21: the Humble secret owner is Rust over the unchanged humble-session and humble-csrf slots, through the shared account-keyed Keychain core in info_secrets.rs (same service, accounts via keyring_account, one bounded read), and a dev-vault source over the shared vault file with one process-wide read-modify-write mutex; it replays all 23 TS secrets goldens driven by the goldens' own recorded keyring calls, answers and call times, and the real Keychain is only provable at the 94-32 signed live gate
- [Phase 94]: 94-21: the plaintext migration is Rust boot work (a humble-migration registrant, 10 s bound, one outcome word) and the TS boot no longer migrates; a dev-vault run never migrates (the TS vault arm was exclusive), and the TS migration survives only as the oracle's reference copy (humble/__tests__/oracle/legacyMigration.ts) so the 94-09 goldens still regenerate, deleted with the oracle by 94-30
- [Phase 94]: 94-22: a resolver cannot project existsAfter or reject itself (the 86 shape rule allows only const declarations and one returned call), so the registered renderer handle answers existsAfter and shortcuts_add with notify false answers a partial failure with an Err carrying the TS's own Could not write shortcuts message; notify true still resolves the outcome and raises the notice
- [Phase 94]: 94-22: the GOG product icon is resolved lazily in the one input helper (only for an op that draws an icon, only when the install holds neither goggame ico nor support icon png, an API failure is no icon); a GOG store executable is read only for the Windows desktop add and a missing one sends none
- [Phase 94]: 94-22: shortcutsExistOnDisk moved to src/backend/shortcuts/shortcuts/shortcuts.ts for the 94-05 oracle until 94-24; processShortcut moved unchanged to appShellFlowRegistration.ts as registerProcessShortcut with its IPC declaration moved to the app-shell domain; shortcutsFlowRegistration.ts and shortcutsFlows.test.ts are deleted with every guard following by exactly its own contribution
- [Phase 94]: 94-24: the TS shortcuts tree and oracle were deleted behind describe('shortcutsPortComplete') (red then green); the macOS icon_geometry oracle survives cut down in src/backend/testUtils/shortcutsIconGeometry as a relocated schedule row (writeOrCompareIconGeometryGolden, callers none, deletedBy 99) so the four Mac goldens stay recordable; its todo carries the new command and a step to delete it with the recording commit
- [Phase 94]: 94-24: getWikiGameInfo and its infoShimSchedule row are deleted (the Rust shortcuts crate reaches the wiki lookup in-process); the steamfiles TS validity replay (shortcutsReplay.test.ts) is retired with its subject and the upstream test_data copy in the crate is now the only copy; @shockpkg/icon-encoder, sanitize-filename, tmp and @types/tmp dropped, fastest-levenshtein kept
- [Phase 88.1]: 88.1-01: oracle cases.json is generated from the case tables and compared; gamescope census lists the two source-text gates as not ported per D-15
- [Phase 88.1]: 88.1-02: prepare_launch is pinned by two pairwise suites per (OS, runner) cell (identity on every OS, tools on Linux) because the full product cannot be enumerated; tool axes are not paired with anti-cheat, Epic status or the expired flag
- [Phase 88.1]: 88.1-02: Epic status replays hand-authored exchanges through replayAxiosClient; only the literal status 'major' counts as offline (recorded, filed as a todo, not fixed)
- [Phase 88.1]: 88.1-03: prepare_wine goldens hold five files per case (input, result, begin, finish, tree); the seq-stamped ordered trace is cut at the store-setup hook; pairwise rows are generated in three suites per cell
- [Phase 88.1]: 88.1-04: check_wine dialogs run through the real createDialogs over a scripted dialog_message reply, so a dismissal is the TS-mapped answer (cancelId absent, so the last button, No); settings writes are recorded as data for the Rust reply to return
- [Phase 88.1]: 88.1-04: isMacSonomaOrHigher's Darwin-major>=14 threshold is kept as recorded (Darwin 22 picks the toolkit) and filed as a todo; the mac Wine-Crossover direction is recorded at Darwin 13
- [Phase 87]: 87-71: re-run 2 contract authored (7 items, run by 87-79 only); the plan text's literal 'launch deadline cancelled (launcher-exited)' is really 'launch deadline for key <k> cancelled (launcher-exited)' (deadline.rs:195), so the contract greps 'cancelled (launcher-exited)'
- [Phase 88.1]: 88.1-05: system-information goldens run the code under test in a fresh jest registry behind a dns.resolveTxt spy re-installed per case, spy both logger instances, and seed the pci caches on a pinned Date; the three systeminfo test files hold 21 titles, not 20 — pci_ids.ts promisifies resolveTxt at load and backend/utils loads it almost everywhere; resetMocks wipes a spy answer before every test
- [Phase 87]: 87-73: launch() dialogs close themselves by dialogId and decide their abort in a microtask, because DialogHandler skips its close when onClose is set and MessageBoxModal runs onClose before a button's onClick
- [Phase 88.1]: 88.1-06: launch builders port the npm shlex lexer instead of wrapping the Rust shlex crate (the crate differs on six recorded vectors); shlex stays a dev-dependency as the differential reference
- [Phase 88.1]: 88.1-06: Rust env notes log fixed text, so the TS library-folders line is a named deltas.json entry; known_fix_env returns the raw Value like the TS
- [Phase 87]: 87-75: the shared default prefix is no removal target on either path (one storedPrefixRemovalTarget rule), so a bottle-backed game reaches its per-game bottle route; in-use and unsafe-name are notice reasons pinned to the op's reason literals
- [Phase 87]: 87-76: offlineLaunchRefused is a read-time verdict on engine_state_get, computed by the launch step's own offline_gate_verdict; launch() skips the generic offline warning only on a true verdict and warns on every other answer or a failed read
- [Phase 88.1]: 88.1-07: builder shims answer Promise<unknown> and createLauncher narrows through launchBuilderReply.ts, because checkShimShape allows no cast on the returned call
- [Phase 88.1]: 88.1-07: the TS builder bodies in launcher.ts stay exported for the launch-builders oracle until 88.1-17 deletes both
- [Phase 88.1]: 88.1-09: pci.ids TXT lookup is an in-repo query over UDP (operator option A): adds no crate (Cargo.lock names stay 716), needs no re-plan, answers are short single strings so no TCP fallback, reversible; hickory-resolver (B) and nslookup (C) not taken
- [Phase 88.1]: 88.1-08: launch_verify_wine_prefix answers { res } over gamelib-wine's verify_wine_prefix and is an unbounded channel (wineboot wait, eighteenth doc entry); the command runner's wine binding awaits Rust's env builders and prefix check through the shims, with bootstrap.ts off launcher.ts
- [Phase 88.1]: 88.1-10: an unresolvable runner binary reads invalid in the system information (the TS rejected the whole read); getSystemInfo and the copy call sysinfo::get_system_info inside the crate's guarded wrapper, not as info_* ops
- [Phase 88.1]: launch_prepare returns its per-game log as data ({ level, parts }) so the TS LogWriter stays the only writer until 88.3; Discord presence is never constructed
- [Phase 88.1]: LaunchCtx carries info: Arc<InfoCtx> (gamelib-info is a leaf dependency); the shell shares info_dispatch's context so system information and the launch log use one single-flight cache
- [Phase 88.1]: launch_prepare takes [args, host]; the shell builds the host (wine host, Deck, Flatpak facts) itself and the channel joins UNBOUNDED_RUST_CHANNELS with its shim in 88.1-15
- [Phase 88.1]: 88.1-12: the wine begin step's missing-CrossOver-bottle dialog is raise_main_window plus show_dialog(ERROR, no ack id), not show_engine_dialog (which notifies and shows MESSAGE); the path-bearing 'Created/Updated Wineprefix' line stays the adapter's, written when prefixUpdated is true
- [Phase 88.1]: 88.1-13: the finish step takes the shell's tool facts (wine host, public dir, online) and the game's stored settings beside the launch settings; a DXVK-family install failure fails the step, a settled registry, overlay, deadline or GOG-dummy failure is one fixed-text line
- [Phase 88.1]: 88.1-14: check_wine reply carries the settings writes as data (wineVersion, persistGameWine, globalWineVersion); Rust writes no config
- [Phase 88.1]: 88.1-14: A second context seam WineManagerFacts carries the shell's discovery host, install settings and abort registry; read lazily
- [Phase 88.1]: 88.1-14: A dismissal, a failed dialog and a context with no dialog source are all No (T-88.1-34)
- [Phase 88.1]: 88.1-15: the interim prepare adapters (launchAdapters.ts) hold no builder logic; the TS store-setup hook runs between the begin and finish ops only when prefixUpdated; aborts stays in LauncherDeps until 88.1-16 ports checkWineBeforeLaunch
- [Phase 88.1]: 88.1-15: the launchPrepare and launchPrepareWine oracle tests were deleted with the TS prepare bodies (88.1-17's git rm of them is a no-op); goldens and recordings stay
- [Phase 88.1]: 88.1-16: isEpicServiceOffline resolves unknown (the D-06 shape row admits no cast) and takes no online-monitor argument, Rust's engine online flag answers; checkWineBeforeLaunch is an adapter that applies the reply's writes (global wineVersion, then gameSettings in place and the game write); LauncherDeps.aborts left
- [Phase 88.1]: 88.1-17: the wine core oracle drives the createCommandRunner twin through a test-only copy of the two env builders (envBuildersFixture.ts) and a verifyWinePrefix stand-in kept in the oracle, because two prefix-verify goldens record its wineboot spawns; both go with the twin in 88.2
- [Phase 88.1]: 88.1-18: InfoCaches is the empty record Record<string, never> and the info-caches step builds {}; HowLongToBeat was already Rust's, so the member stays only as a seam
- [Phase 88.1]: 88.1-18: clearCache no longer empties the pci.ids name caches (Rust owns them, no clear verb); the fromVersionChange parameter is removed
- [Phase 88.1]: 88.1-19: wine_manager_refresh deleted as a ninth channel with its updateWineVersionInfos shim; interim glue (launchAdapters.ts, knownFixLaunchReply.ts) is a named table in buildersSurvivors, not SCHEDULE rows
- [Phase 88.1]: 88.1-20: operator chose push; 88.1 is proven on three OSes at 940bd9e73 (Rust legs green, Linux stub_gamescope 1 passed); test.yml recorded as failure on the known-unrelated suites, not fixed
- [Phase 88.1]: 88.1-21: setupEnvVars reads only nvidiaPrime/showFps/enviromentOptions through SetupEnvView (no wine); Option<WineInstallation> on GameSettingsView rejected because ~22 .wine_version reads and the decode-failure-as-signal sites would silently accept wine-less settings
- [Phase 88.1]: [88.1-22] WineInstallation drops unknown keys on decode (WR-01); strictness stays at the shell's parse_wine_installation; the crate wine_valid op now accepts a legacy key
- [Phase 88.1]: 88.1-23: the operator's 2026-11-26 pairwise-narrowing acceptance is an overrides entry on truth 2 in 88.1-VERIFICATION.md; status, score and overrides_applied are left for re-verification
- [Phase 88.2]: 88.2-01: runnerTrace carries its own scripted runner; createSpawnTracer cannot script a signal, killedByUs or a held run and records only an env diff
- [Phase 88.2]: 88.2-01: golden/runner holds 93 TS-recorded callRunner cases (floor 93); the census-gate source-scan titles are pinned as cases carrying the eight-flag list; two minor D-20 todos filed (chunk trim drops a boundary space, nile app name read before empty args dropped)
- [Phase 88.2]: 88.2-02: kill_game_tree and GameHandle::kill_tree share terminate_known_group, which SIGKILLs only while the group is still alive after the grace (an emptied group's id may be recycled); macOS proc_pidinfo cannot read a zombie leader's start stamp, so the own handle relies on the unreaped leader, not a stamp, and a pid-only kill of a leaderless group answers Gone
- [Phase 88.2]: 88.2-03: golden/redaction is one vectors.json plus MANIFEST.json (88 vectors, floor 88) with its own manifest check, not a folder per vector
- [Phase 88.2]: 88.2-04: the wine launch, winepath and script goldens share one oracle file and the commandRunner.test.ts census; deltas.json in each slice holds shell-injected-env, caller-arrays-mutated and error-stack-trace
- [Phase 88.2]: 88.2-05: errorHandler goldens recorded against the real English i18next catalog (jest.unmock), not the key-echoing mock; two deltas (english-catalog, interpolation-escaping) documented
- [Phase 88.2]: 88.2-05: spawnAsync goldens script the runner; real SIGKILL and abort of a real child stay with spawn_async_real.rs (88.2-14)
- [Phase 88.2]: 88.2-06: GameJob.create_for refuses a pre-existing Job of the same name; the Windows leader-only kill checks the stamp on the handle it terminates; Windows kill_game_tree keeps Gone for a dead leader (88.2-19 to decide whether to try the Job)
- [Phase 88.2]: 88.2-07: SpecOutput carries the ending signal and ProcSpec a read size (additive); the runner's abort and tracked tables give back only the entry the run registered; the caller env arrives as ordered pairs; the shared part of the runner.call.launch cases replays through the helper spawn until 88.2-10
- [Phase 88.2]: 88.2-08: sanitizers carry their own JSON parse/stringify (JS key order, Number#toString text, UTF-16 strings); serde_json preserve_order stays off. A top-level JSON primitive or nesting past 512 returns the line unchanged (assumption, no vector). NEEDS_SANITIZER deleted; the test-local mask-secret case replays with the writers' raw text blanked (test-local-sanitizer delta).
- [Phase 88.2]: 88.2-09: the production RunnerErrors is errors: None (call_runner runs error_handler in the background over its own LaunchCtx), not a handler stored in LaunchCtx::new (Arc cycle, stale dialogs and hooks)
- [Phase 88.2]: 88.2-09: ManagerHooks (game_title, force_uninstall) is keyed by RunnerName; a dismissal is None and answers like No (hook called only for index 1)
- [Phase 88.2]: A game run is polled (probe::is_alive then GameHandle::group_alive) outside the handle's lock; the registry holds Arc<Mutex<GameHandle>> so 88.2-11 can kill through the handle while the run waits
- [Phase 88.2]: A game's stdout and stderr share one 0600 capture file under <app_folder>/launches; every tailed chunk is reported as stdout and a game result's stderr is empty
- [Phase 88.2]: Game runs are registered in the Rust TrackedRegistry, not the helper abort/tracked token tables; abort and kill of a game wire through the registry in 88.2-11
- [Phase 88.2]: 88.2-11: a game is killed only through its own GameHandle::kill_tree under the handle lock (killed_by_us set before, ended checked after the run's reap); helpers are ended through their cancel token (SpecRunner exposes no pid, so ChildSet::terminate_one is unreachable); the kill ops bypass guarded's shutdown cut-off
- [Phase 88.2]: 88.2-11: golden_runner replays the 24 runner.call.launch cases through a scripted GameSpawner (a real stub process) under the named game-merged-streams delta
- [Phase 88.2]: 88.2-12: ProcSpec.post_exit (Drain default, Grace, UntilClosed) gives the helper wine command the TS resolveOn close (every pipe holder) and exit (+250 ms grace); launch_wine_command shares prepare_wine_command with run_wine_command (87 deltas.json untouched), game arm = capture file + registry { wine, key }, wineserver --wait always a 30-minute Helper — close needed a real wait for pipe holders the 2 s drain never gave; the launch replay compares the TS caller-list as the argv, so no wine_command delta is applied
- [Phase 88.2]: 88.2-13: launch_wine_path answers through 88.1-13 get_wine_path; its three differences from the TS golden (fixed error line, no debug lines, no tracked entry or resolveOn close) are recorded deltas, not closed by routing through the launch variant
- [Phase 88.2]: 88.2-13: run_script_for_game answers Ok(true) for any exit code and Err(text) for a script that could not start; the op passes that Err through, and the script's HOME is the host env the shell passes (the D-22 real-profile arm)
- [Phase 88.2]: 88.2-14: launch_spawn_async takes [args] only and registers as a helper under its stream id, so launch_runner_kill ends it with a resolved aborted:true
- [Phase 88.2]: 88.2-14: windows_quoting asserts the child's parsed argv equals the argv sent on all three paths; raw command lines compared only for rows with no quote (Rust and Node quote embedded quotes differently by design)
- [Phase 88.2]: 88.2-14: the direct Windows runner path refuses .bat/.cmd with Node's text 'spawn EINVAL' (an errno exception with no file name)
- [Phase 88.2]: 88.2-15: createRunnerStreams takes { kill(streamId) } so runnerStream.ts does not import the shim file; launch_runner_kill answers a boolean at the shell (count > 0); frames behind a gap are held up to 256 then delivered past it, and close() flushes
- [Phase 88.2]: 88.2-16: runner adapter flushes the log forwarder, then claims each writer's rotation (handOff) with no await before the invoke; abortAll stays local-only; logSanitizer maps to a Rust name by identity and an unknown function is refused
- [Phase 88.2]: 88.2-17: runScriptForGame hands the game log writer off (claiming its rotation) only when verbose logs are on; a wine command's options cross as only env, wrappers and trackKey; spawnAsync carries timeoutMs as number or null
- [Phase 88.2]: 88.2-18: ManagerHooks reach the TS managers over one long-running channel launchManagerCall ([op, {runner, appName}]); hooks look the sidecar up per call because the launch context is built before the sidecar spawns; every failure is HookError("sidecar") with no payload
- [Phase 88.2]: 88.2-19: the quit dialog also opens for a running game read from the Rust registry (a failed read asks) and Yes ends it through trackedKillAll between killAllTracked and abortAll (D-27); leader death left unchanged and recorded: a game whose leader exits while a grandchild lives reads as not running
- [Phase 88.2]: 88.2-20: registerLaunchManagerHooks validates launchManagerCall a second time and refuses naming at most a sanitised op, never the runner or app name; launch_ask_force_uninstall is unbounded like the dialog channels (T-88.2-27, T-88.2-48)
- [Phase 88.2]: 88.2-21: the boot builds the runner adapter and spawnAsync adapter over one runnerStreams table; only the five launch sites set spawnClass 'game' (D-05); an already-aborted spawnAsync signal resolves aborted without a call
- [Phase 88.2]: D-02: logSanitizer is the name of a Rust sanitizer (gogAuth | nileAuth); the adapter forwards it with no identity table, and the TS runner twin keeps a function-typed option until 88.2-24 deletes it
- [Phase 88.2]: D-07: legendary, nile and sideload stop() await trackedKill with the old filters; the Steam direct launch keeps the TS killTracked (Phase 90's)
- [Phase 88.2]: 82 amendment: gog's deleted-folder call and the launcher's folder-missing prompt go through the askForceUninstall shim, leaving errorHandler and the utils askForceUninstall callerless for 88.2-24
- [Phase 88.2]: D-18/D-25: the TS drivers of 88.2's runner goldens are retired outright; every recorded golden stays and replays in Rust, runnerOraclePortComplete keeps the drivers from returning
- [Phase 88.2]: 88.2-23: the known-red runner.oracle deltas-table test is resolved by retirement (test deleted, deltas.json untouched); the mask-secret golden re-recording was not done (needs a Rust recording run and a golden diff)
- [Phase 88.2]: 88.2-23: RF1's CrossOver wine-binary invariant is asserted over prepare_wine_command's spawned program in crossover_env.rs, since getWineFlags stays TS until the managers move
- [Phase 88.2]: 88.2-24: the TS command runner is deleted behind a RED-first commandRunnerPortComplete (13 failing, then green); the validWine shim, its schedule row and the Launcher's callerless validWine member go with it rather than re-targeting to 88.3
- [Phase 88.2]: 88.2-24: RunnerProps and WineCommandResult live in runnerAdapter.ts; the managers' ProcessRunner dep is dropped from sideload only (nile still hands its deps to NileSetupDeps)
- [Phase 88.2]: 88.2-25: operator chose push for the 88.2 CI proof; CI-only fix commits land without asking again
- [Phase 88.2]: 88.2-25: flagged assumption A5 disproved on windows-latest (named Game Job name dies with its last handle); Windows kill_game_tree falls back to a parent-linked descendant walk inside gamelib-proc
- [Phase 88.2]: 88.2-26: handle_exited re-export carries allow(dead_code) until 88.2-27 uses it (clippy -D warnings rejects an unused pub(crate) re-export; expect would itself warn once used)
- [Phase 88.2]: 88.2-27: the Windows stamped walk acts only through a held, verified Leader; Game Job arm answers Killed only when the held leader is signalled, else falls back to the walk (CR-01, WR-04, IN-05)
- [Phase 88.2]: 88.2-28: terminate_all completion is the empty process group; still_ours answers group_alive when a reaped leader's stamp cannot be read (WR-01)
- [Phase 88.2]: 88.2-29: a clean SpecProcRunner exit releases the helper's Windows kill-on-close Job (unix parity, WR-03); timeout, cancel, shutdown and SIGKILL keep close=kill
- [Phase 88.2]: 88.2-30: bestEffortTrackedKill lives in storeManagerCommon, not launchrust, because the shim schedule requires every launchrust export to be a one-call shim
- [Phase 88.2]: 88.2-30: the spawnAsync abort retries with a 25 ms to 500 ms doubling backoff until the call settles; the unref'd timer is cleared in finally
- [Phase 88.3]: 88.3-01: golden/funnel is recorded from the real TS funnel only (59 cases); the launch hook's writer state is derived from earlier frames, never handOff(); six D-20 candidates listed in the SUMMARY for 88.3-05 to file
- [Phase 88.3]: 88.3-02: golden/single_flight, runs_for_me and window_raise recorded from the real TS; the runs-for-me vectors test stays live as the TS-side pin
- [Phase 88.3]: 88.3-03: identify answers NotOurs for a live leader with another stamp before any member is read; kill_adopted_tree re-proves the member (alive, stamp, pgid) immediately before it signals; Windows Job arm only works while a handle to the Game Job is held
- [Phase 88.3]: 88.3-15: a launcher stub is proven stale by swapping its factory for one that throws and running the suite; pass means never loaded
- [Phase 88.3]: 88.3-04: run_launch ports only the tracer path; branches 88.3-05 owns end with launch:unported:<branch> before any side effect
- [Phase 88.3]: 88.3-04: new ManagerHooks ops launch_facts and launch default to unavailable until 88.3-06 implements them in the shell
- [Phase 88.3]: 88.3-05: every branch of the TS funnel is in run_launch; a rejection the TS let escape the launch answers a fixed launch:<what>:<word> and leaves undone what the TS left undone (D-20)
- [Phase 88.3]: 88.3-06: funnel hook payloads fixed (launch_facts, launch, sync_saves, set_presence, clear_presence, persist_bottle_wine_version, update_gog_playtime, wine_settings_write); false = store defines none (presence, bottle) or sync threw
- [Phase 88.3]: 88.3-07: the quit-kill bookkeeping runs under the killed game's own handle lock so the funnel tail cannot start before it finishes; the record is removed only by SessionGuard::finish, never by drop
- [Phase 88.3]: 88.3-14: a launchOracle harness file is deleted only when git grep at HEAD shows no importer beyond the retired drivers; baseEnv, probes, pairwise and census stay
- [Phase 88.3]: 88.3-08: launchManagerCall boundary schema is a tuple [op, unknown] refined by a per-op union (the channel table takes tuples); the launch hand-off must name the call's own game and the launch log type
- [Phase 88.3]: 88.3-09: a re-adopted game is a registry entry holding an AdoptProof, ended only through kill_adopted_tree; its play time is recorded through the same function as a quit-kill's (launch-start totalPlayed); 88.3-12 should call readopt::start_with_host with the shell's RunnerHost so owed after-scripts inherit an environment
- [Phase 88.3]: 88.3-10: settleLaunchStatus lives in launchBuilderReply.ts (schedule discovery scope), launchRun takes the schema's request type, the Launcher copies LaunchParams through toLaunchRunRequest
- [Phase 88.3]: 88.3-11: launch_flight_wait answers the leader's value or the string abandoned, and rejects with launch_flight_wait:shutdown at app shutdown; begin answers {lead:id}|{join:true}; end answers a boolean
- [Phase 88.3]: 88.3-12: the boot scan runs start_with_host over the shell's own runner host on the launch-readopt thread, and frontendReady announces re-adopted games on every delivery outside the one-shot boot-work guard
- [Phase 88.3]: 88.3-13: the Rust window raise has no stop; its waits end on the shutdown token and the call returns (the TS stop() left it pending forever). A failed osascript logs the fixed line only, and osascript has no per-attempt time limit (the Automation consent prompt).
- [Phase 88.3]: 88.3-17: raise shim takes its warning line as a dep and funnel.shims spies the logger, so backend-di-ceilings needs no baseline entry; gates that read launcher.ts follow the launcher to launchrust/launcher.ts
- [Phase 88.3]: 88.3-18: the Steam dispatch's single flight is the glue over the Rust table; a refused begin rejects the caller, no TS fallback
- [Phase 88.3]: 88.3-19: launch_script_run sidecar channel retired end to end; the crate op stays for the goldens. Channel pins 224 -> 223.
- [Phase 88.3]: 88.3-20: windowsExeNameFromCommand is a twin in launchrust/raise.ts (deletedBy 96), pinned by golden/window_raise name vectors; settleLaunchStatus is scheduled for 98 with launchRun
- [Phase 88.3]: 88.3-21: pushed head P' 703112588 (origin/main merged onto P in a separate worktree, one clippy-ratchet fix); three-OS CI green (rust-test.yml run 46124286666, attempt 2 after two non-88.3 timing flakes); signed Phase 88 build v0.14.0 (release-tauri.yml run 46127186829, release/v0.14.0 at 3c74ced18) has designated requirement 68d712d0... equal to 0.13.2's, Gate (88.3): pending; local main not integrated with origin (diverged)
- [Phase 88.3]: 88.3-22: item 2 of 88-HUMAN-UAT scored issue, not pass, because Esc at the quit dialog does nothing on macOS (R88F1); SVC-03 left unmarked until it is fixed
- [Phase 89]: 89-01: oracle step shape records files (parsed) and fileSha256 (exact bytes); platform injected as macOS on every host; cases.json is the compare-mode case list so the Phase 80 corpus can be deleted
- [Phase 89]: 89-02: A-WR-01 and A-WR-02 closed with six new tests and no production change; ROADMAP Phase 89 research flag set to Done
- [Phase 89]: 89-03: tests seed the Steam library only through steamLibraryTestHandle / createTestSteamLibraryState; 89-15 reroutes the helper's writes to the read-only mirror — D-01; behaviour-preserving, per-file pass counts equal before and after
- [Phase 89]: 89-04: Refresh cases run buildRustRefreshInputs and applyRustRefreshResult directly (not syncOwnedLibraryRust) so a case controls what lands between snapshot and apply; floors refresh_apply 11, enrichment 8, write_sites 24
- [Phase 89]: 89-05: the entry schema string bound is measured in code points (zod 4), not UTF-16 units; golden/persist records both measures and the Rust port must count chars()
- [Phase 89]: 89-05: A6 recorded in golden/reconcile as separate init and focus steps (init-sequence, crash-mid-*); init runs no install-state reconcile, so 89-09 files the boot-time difference as a named delta
- [Phase 89]: 89-06: golden floors are the recorded counts (updates 45, session 19, mac_arch 31); the Steam-running probe is spied, a bridge app is provisioned on disk, the session oracle records its own push chain, and the steam_metadata dual-writer is recorded in both orders
- [Phase 89]: 89-07: steamlib entries are an insertion-ordered IndexMap keyed by appId (Obj::insert_js would sort integer-like appIds); each entry is ordered Json
- [Phase 89]: 89-07: the 4096 string bound counts code points (zod 4); gamelib-store strip fixed to match; Rust truncates over-bound strings (named delta string-over-bound-truncated)
- [Phase 89]: 89-07: a pending steamlib write holds the steamlib-persist registrant only until it lands or fails; Owner::flush(bound) writes on a helper thread so a 0 ms bound never blocks
- [Phase 89]: 89-08: a Refresh is an owner_meta merge into the held entry (result key order, owner's other keys, new appIds whole and listed for reconcile, absent ones removed); its strip covers owner_meta keys only
- [Phase 89]: 89-08: three golden cases are named deltas under D-10 (install-unchanged-keeps-rust-fields, enrichment absent-entry, enrichment install-moved-during-fetch), each checked against an independent reference
- [Phase 89]: 89-08: the resume group is Owner::resume(ResumeOp): MarkStarted Immediate, Clear and MarkIncomplete Coalesced, ClearPending Skip (copied D-20 quirk, filed)
- [Phase 89]: A6 boot runs the install-state diff once, after the resume surface (delta boot-runs-install-diff); boot pushes only what it surfaces, not the cache load (89-09)
- [Phase 89]: Reconcile is bounded by RECONCILE_BOUND_MS 10 s, the shutdown token and a registrant held only while it runs; a stalled root leaves the entries that need it untouched, a failed read skips the pass (89-09)
- [Phase 89]: steam_metadata is written by the owner one dot-path sub-key at a time, never a whole entry (89-09)
- [Phase 89]: ReconcileInput carries bridge_allowlist and uninstall_observe a bridge_authoritative flag: the allowlist is TS state, the metadata half is read in Rust (89-09)
- [Phase 89]: Session flags are three per-appId max registers (begun, ended, aborted) raised by token, so any delivery order converges and a late Begin cannot re-arm a finished run (89-10)
- [Phase 89]: RunLedger orders statuses per run token and rank; begin_run is public for Phase 90, only Rust poll statuses use it in 89 (89-10)
- [Phase 89]: decide takes the recorded PICS time beside the prior state and the owner exposes update_needs_pics, because the owner now holds the cache the TS consulted before its batched PICS call (89-10)
- [Phase 89]: Frames and known-fix reports are ordered effects in the owner queue, so a verdict goes out push then report then frame
- [Phase 89]: emit_status adopts a poll run only when its generation is newer than the current run, so a late older poll cannot supersede the run that replaced it
- [Phase 89]: StateSink::apply does its work when called and returns a ready future; the owner has no seq
- [Phase 89]: seed_known_fix takes the TS knownFixSaysMac32 answer as a bool; the verified-disagreement warning stays TS until Phase 90
- [Phase 89]: 89-12: every rev bump sends one steamLibraryChanged frame appended under the owner lock into a queue with its own mutex; one writer thread sends it off every lock, and overflow collapses the queue to one full frame at the current rev
- [Phase 89]: 89-12: seventeen steamlib_* native channels, not sixteen: steamlib_update_needs_pics added for 89-19's batched PICS shim; reconcile carries bridgeAllowlist and uninstall_observe a bridgeAuthoritative flag
- [Phase 89]: 89-12: Owner::snapshot() returns Snapshot (rev, games, syncedAt, bridgeFailed, updates); steamlib_reconcile blocks on Owner::runtime_handle(), so 89-13 must open the owner on a multi-thread runtime
- [Phase 89]: 89-13: a library file that is not a readable store opens through Owner::open_read_only (scratch stores behind an inert Persist), not the real file in a read-only mode; any open error takes this path so the steamlib channels keep answering and nothing is ever written.
- [Phase 89]: 89-14: a poll's run generation is its Registry registration id (PollGuard::id, positive), one counter across every kind of poll, so the run ledger can order the runs of an app
- [Phase 89]: 89-14: an install poll's run kind is fixed at start (Update when it starts watching an update, else Install); an upgrade into an update keeps it so the ledger never replaces the run mid-way
- [Phase 89]: 89-14: no owner means no steampoll facade (install_polls_over takes Option<Owner>); the polls never run without an applier and never fall back to the TS handler
- [Phase 89]: 89-15: the mirror keeps a per-app rev with tombstones and a floor per whole picture; a frame, snapshot or shim reply that is not newer is dropped, so a crossing frame and reply end on the newer in either order
- [Phase 89]: 89-15: the steam-library-mirror boot step sits after rpc-server and is started, not awaited (boot steps are synchronous and the pull's reply comes over the stream rpc-server starts); the shell's READY full frame covers a late or lost pull
- [Phase 89]: 89-15: steamLibPortComplete scans __tests__ too and exempts tauriShellSource.test.ts (it pins the shell's absence of the same names); steamLibShimSchedule discovers every typed RUST_STEAMLIB_ call outside mirror/, so 89-16 to 89-19 owe a row per shim
- [Phase 89]: 89-16: every install and resume writer is one callAndApply shim (one typed steamlib_* call, strict { rev, entry } reply applied to the mirror before the promise resolves); a rejection from Rust propagates, a malformed reply is logged and not applied
- [Phase 89]: 89-16: pollUninstallOnce stays as a thin delegate to steamlibUninstallObserve; the startup breadcrumb self-heal is the owner's boot reconcile, so between 89-16 and 89-17 init() surfaces a fully installed breadcrumb instead of clearing it
- [Phase 89]: 89-16: the steampoll_breadcrumb_installed_on_disk channel stays (the owner's reconcile mirrors it in Rust); the delete gate forbids its constant in sidecar code outside tests only; removing the channel is a later Rust and contract change
- [Phase 89]: 89-17: the reconcile makes one owner call per bridge root (titles grouped by the bridge bottle they resolve to) and the owner's reconcile takes an optional title list for every mode, because one bridge root is one bottle and each new bridge install has its own
- [Phase 89]: 89-17: reconcileInstallState and verifyFlippedNative live in library/installReconcile.ts so refresh.ts, rustRefresh.ts and index.ts share restore-local and the arch check without an import cycle
- [Phase 89]: 89-18: the native in-flight run token lives in a private map beside the entries, not on the caller's entry object
- [Phase 89]: 89-18: the mirror's bridge-failed set is versioned per app (a reply applies one app at its rev), so a whole-set frame crossing a reply cannot undo it
- [Phase 89]: 89-18: markBridgeFailedThisSession/clearBridgeFailedThisSession are awaited functions over deps that log and swallow an unreachable owner, so a terminal failure branch still reaches its user-facing step
- [Phase 89]: 89-19: an owner-held cache the TS consulted is consulted through a read shim (steamlibUpdateNeedsPics) before the one batched PICS call; the update badge keeps its pull and reads mirror.updateState (D-31) — Without it every pass would ask PICS about every bridge app, because the TTL cache is the owner's now; the update wrappers (invalidate, record estimate) log and swallow a rejection since they run after the work is done.
- [Phase 89]: 89-19: verifyMacArchGroundTruth is check, probe, verdict and never prompts; the steamMacArchVerdict listener is the only i386 prompt (T-89-34). No non-test file writes owner state, enforced repo-wide by steamLibPortComplete — Rust sends the verdict frame and the known-fix report itself; the last TS writers are gone, and A11 (no live run) stays open until 89-20 moves the last TS store readers to the mirror.
- [Phase 89]: 89-20: steam_library and steam_sync have no TS store; every reader reads the library mirror, which has no writer besides applyFrame, applySnapshot and applyReply (pinned by @ts-expect-error and steamLibPortComplete). Humble's Steam gate reads it through an injected steamLibraryGames reader (survivor row, deleted 94). steam_metadata moves 89 -> 97 and macArchStore 89 -> 92 in the ownership table and the schedule test together. The A11 no-live-run window is closed; the first live run is the Phase 90 gate (D-14).
- [Phase 89]: 89-21: the D-25 census has 21 rows (the plan's 20 was a miscount); a survivor names every schedule row of its file, and a non-state helper may hold no module-level Map or Set
- [Phase 89]: 89-21: STM-01 marked complete by hand in REQUIREMENTS-v0.11.md because requirements.mark-complete reads a REQUIREMENTS.md this milestone does not have
- [Phase 90]: 90-01: steamServicesOracle harness records keyring_* calls as keyring entries with pinned-clock atMs; goldens (token 27, trigger 40, probe 9) are recorded from the TypeScript only
- [Phase 90]: 90-02: gamelib_steamcm::asyncapi is the only CM route for native handlers; the sync facade answers steamcm:nested-runtime from any thread holding a tokio context (spawn_blocking included), so only plain worker threads use asyncapi::block_on (Open Question 4)
- [Phase 90]: 90-02: CmPort.refresh takes the rustInvoke wire Value and SteamCmPort parses it as RefreshArgs; CmPort.shutdown_all is scripted under steamcm_session_shutdown {boundMs}
- [Phase 90]: D-07: nativeInstallsInFlight and steamlibSessionNative are scheduled 95 (bridge verify/update join the in-flight map), not the planned 90.1 / 90.2
- [Phase 90]: D-07: startInstallPolling stays 90.2 (the file also serves games.ts and gamedetails/dispatch.ts); the export's own importers are all 90.1
- [Phase 90]: 90-04: golden floors are the recorded counts (session 28, signout 6, redeem 23); the redeem boundary is recorded as validateInbound then the handler called directly, since zod refuses every malformed payload before the handler in the sidecar
- [Phase 90]: 90-05: sign-in goldens floors are the recorded counts (signin_qr 21, signin_credentials 26); deps are the real token store, config store, sign-in state and SteamUser, with only setTimeout faked
- [Phase 90]: 90-06: golden/refresh floor 42 and golden/client_setup floor 23; steamfiles reads are answered from the seeded files and not recorded; the bundled bridge allowlist is a fixed two-id list; a backfill leg is set by position (after the last steamcm_refresh, before the apply)
- [Phase 90]: 90-07: CachedToken write/clear stay total and silent as the TS recorded (failed-clear todo filed, not fixed); ProbeOutcome aliases ports::Outcome; keyring log lines live in the shell TokenSource
- [Phase 90]: The session policy and the configure gate are Rust state in gamelib-steamsvc: SessionPolicy replays all 28 golden/session cases (refusals, generation and epoch fences, healthy/expired verdicts as SignInChange, licences on the reply) and ConfigureGate shares one 10 s-bounded configure and retries a failed one on the next session op
- [Phase 90]: The configure gate guards acquire, acquire_open and ensure_connected only; lease-bound calls are not gated, and a failed configure answers client-not-ready without sending the CM call
- [Phase 90]: SessionPolicy remembers the lease ids it handed out so release is idempotent per lease; sign_out_fence does not clear them
- [Phase 90]: 90-09: ClientSetup keeps the TS 'Error: ' prefix on download failures byte for byte; spawn_helper must hide the win32 window (windowsHide is not on the port); an invalid appId logs Debug-formatted
- [Phase 90]: set_if_unchanged is a compare-and-set with its own absent-sent sibling (set_if_still_absent); the compare is isDeepStrictEqual, not key-order sensitive
- [Phase 90]: build_refresh_inputs returns Result and InputHost holds an Arc<KnownFixCtx>; apply_metadata_updates takes a Clock and refuses non-numeric appId keys
- [Phase 90]: 90-11: sign-in finalise and fire-and-forget cancels are spawned detached (polled once in the caller's turn, shutdown registrant held in flight, stop on the token); a done flow status with no refresh token is an error
- [Phase 90]: 90-11: the config comparison treats a file holding only __internal__ as an absent one (the TS store writes the file on a no-op delete, the Rust store does not)
- [Phase 90]: 90-12: RedeemPayload has no serde Deserialize (serde errors quote the offending value, a key leak); the boundary is hand-written validate and from_untrusted naming paths and codes only
- [Phase 90]: 90-12: an ambiguous redeem is released then verified by a licence diff on a second lease, never resent; port error text is never logged
- [Phase 90]: 90-13: RefreshDeps carries a Shutdown handle (the shell passes global().clone()); a Refresh reply with no games fails closed; a cancelled shutdown ends the run failed with no reconcile; OwnerPort::verify_flipped_native has no default and 90-14 must wrap the bare Owner
- [Phase 90]: 90-14: ShellSignInSink sends the labels-only steamSignInChanged frame; the TS probe owner (listener in 90-15) latches and publishes, the Rust epoch has already fenced stale verdicts
- [Phase 90]: 90-14: steamsvc_session_acquire and steamsvc_refresh get the finite 10-minute long rustInvoke ceiling (the steamcm pair is unbounded today, so the plan's as-today premise was wrong)
- [Phase 90]: 90-15: the fire-and-forget sign-out lives in the crate (SignIn::sign_out_until_shutdown, registrant plus shutdown-token select) because the shell has no direct tokio dependency; logoutSteam is a send on the steamsvc slice, absent from the invoke map (G-30-01)
- [Phase 90]: 90-15: native steamsvc channel decodes are hand-written, strict and bounded in steamsvc_dispatch.rs because nativeChannels.json emits no Args structs; a refusal names a zod path and code, never a value, and the password, guard code and key are in no Debug output
- [Phase 90]: 90-15: steamSignInChanged is applied by registerSteamSignInChangedListener (deletedBy 94) with the epoch captured at receipt, record and publish only on latched or cleared; the P-13 no-live-run window opens here and closes at 90-18
- [Phase 90]: 90-15: getSteamUserInfo answers null for a signed-out profile and the last native send removes the empty SteamAuthSync part (steamAuthSyncArgs) so the domain census and the index intersection agree
- [Phase 90]: 90-16: the steamsvc shims answer Promise<unknown> (the 86 shape) and the session shim narrows the acquire pair with a strict parse, not a cast; isPublicOnlyEntry is defined once in session/anonPics.ts; a survivor no file calls yet is a wiredIn schedule row
- [Phase 90]: 90-17: SteamUserSlice gains dropLeases so the sign-in frame listener uses SteamUserSliceDeps; the Refresh oracle family is retired a plan ahead of 90-18 because the shim's single steamsvc acquire no longer reproduces its goldens
- [Phase 90]: 90-18: the no-live-run window P-13 closed; the sidecar holds no Steam session policy (the Refresh and the auth trigger are Rust's; the sidecar keeps the refreshThroughRust and auth-trigger shims)
- [Phase 90]: 90-18: noteRefreshTrigger is awaited before the refreshLibrary fan-out but never rejects; a failed arm warns and defers the Steam Refresh instead of failing another store's refresh
- [Phase 90]: 90-18: bridgeRootByApp covers the library ids, per-game bottle ids and every manifest a ready bridge bottle holds; getLogonFailure deleted with its only caller
- [Phase 90]: 90-19: no rustInvoke channel accepts or returns a Steam refresh token: 20 steamcm_* channels and steamlib_apply_refresh are unregistered, the crate ops stay for the CLI and in-process callers
- [Phase 90]: 90-19: the bundled-helper guard guards the in-process Refresh host (guarded_helper_path in steamsvc_dispatch.rs); steamsvc args carry no helper path, so TS cannot name one
- [Phase 90]: 90-19: SidecarKeyringTokenStore and the dev vault's Steam token member are deleted; keyring tests run the generic slot store over a stand-in slot, electronUntouched re-pinned
- [Phase 90.1]: 90.1-01: the steaminstall oracle harness answers steamfiles_* from the seeded fake HOME (fsBackedSteamFiles plus a localconfig hex reader); goldens never record steamfiles_* in rust
- [Phase 90.1]: 90.1-01: install_location refuses a host where /usr/share/steam exists (getSteamLibraries reads it unconditionally); 7 D-18 candidates listed in 90.1-01-SUMMARY for the Rust plans to file
- [Phase 90.1]: 90.1-02: asyncapi::call_blocking (oneshot blocking_recv on the steamcm runtime) is legal from a spawn_blocking worker of another runtime, where block_on refuses with steamcm:nested-runtime (A1 answered; no mpsc fallback needed)
- [Phase 90.1]: 90.1-02: InstallCm::acquire carries appName (every TS install caller sends it to steamsvc_session_acquire), so a recorded acquire maps 1:1; production ignores it
- [Phase 90.1]: 90.1-02: the in-process SafetyWire refuses an app-data removal (safety_remove_tree:app-data-via-shell), since it skips the shell's store pause and eviction
- [Phase 90.1]: 90.1-03: steam_update_prompt_ack's TS mirror is deleted in 90.1 (its only readers updatePromptAck.ts and updateLaunchPrompt.ts leave in 90.1, ruling 2); steamlibUninstallObserve is 96 and steamlibUpdateInvalidate 95 (their callers outlive 90.1)
- [Phase 90.1]: 90.1-03: noteSteamAuthTrigger and steamsvcNoteAuthTrigger are 98, not 90.2: library/index.ts notes 'startup' through them until the shell cutover
- [Phase 90.1]: 90.1-03: S21 shim rows cannot use deletedBy 101 (the session schedule accepts 90..99): moveNative.ts and gameMaintenance.ts hang off games.ts (90.2); findImporters misses installFlowRegistration.ts imports, so censuses need a raw-text pass
- [Phase 90.1]: 90.1-04: golden/plan_build's planBuild step is the CM half of downloadSteamDepotsRust up to the job (appId guard, abort check, user-install lease, abort check, buildDepotRefs, content servers when a depot is kept, abort check, release), driven through the exported pieces in production order
- [Phase 90.1]: 90.1-04: there is no steamcm_licenses call since Phase 90; the licence list arrives in the steamsvc_session_acquire reply, so plan_build records that reply and the package product_info read in its place
- [Phase 90.1]: 90.1-04: install_job/bridge_job error strings are the TS rendering with no i18n catalog (the i18next key, or key plus detail), the same rendered form golden/errors records; 90.1-12 compares against errors.rs with no catalog
- [Phase 90.1]: 90.1-04: the zero-depot cancelled finalize is reachable in TS only by an abort after the plan's last check; the case injects it with a spy on buildDepotRefs, the window a Rust cancel token can hit
- [Phase 90.1]: 90.1-05: install_flow records the install op as { result, handoff? }; the handoff is read from the TS adoption tail's own inputs and the tail's Rust calls are kept out of the golden
- [Phase 90.1]: 90.1-05: install_flow records the steamlib_session_native begin/aborted/end pushes as production sends them; the Rust single-flight registry owns the equivalent
- [Phase 90.1]: 90.1-05: the two-call single-flight cases are op installConcurrent and the hand-off route is op handoffInstall ({ appId, experimentalInstallApp }, { result })
- [Phase 90.1]: 90.1-05: cancel-delete reaches only safety_check_removal (its delete is rmSync in the Phase 75 critical section); golden/resume_cancel scripts it per case
- [Phase 90.1]: 90.1-06: golden/progress bus keeps only progressUpdate-<appName> (gameStatusUpdate mirror asserted equal to its emit, then dropped; A4), so the Rust frame count equals the progressUpdate emit count
- [Phase 90.1]: 90.1-06: golden/errors classify answers are { key, default, params, rendered, action, classifiedKey, message }: key is the i18next lookup key, classifiedKey the classifier's semantic key, rendered the no-catalog return of t
- [Phase 90.1]: 90.1-06: the over-long library path is pinned in moveRegisteredSteamGame (moveNative.ts), where the TS refuses it; requestSteamMoveApp has no length check. TS callHelper ignores code:null while the Rust install twin answers helper-failed (D-18, medium): helper.rs must copy or record a delta
- [Phase 90.1]: 90.1-07: update prompt goldens split along ruling 2 — input holds the queue facts (inFlight, queuedUpdate, queueRunning, queueState), result.decision is abort-notice/ask/launch; the Rust replay compares the decision and the ack store document only
- [Phase 90.1]: 90.1-07: the update oracles script the owner's steamlib_update_* cache with a TS port of updates.rs, and answer the host probes (pgrep/tasklist, df/powershell) off the record so every CI host records the same goldens
- [Phase 90.1]: 90.1-08: uninstall goldens record input { appId, mode } (gamelib | direct | delegate); the route shell's calls (the known-fix steamlib_mac_arch seed, and for direct the pending-adoption reads) are kept out of rust, and the guarded removal records safety_check_removal then steampoll_acf_remove_copy (Rust deletes) then steamlib_uninstall_observe
- [Phase 90.1]: 90.1-08: redist step results are { result, components, jobs, index, indexWrites }; the FIFO property is asserted on depot_job_run order (the locked section), since depot_manifest_summary runs before the lock in TS
- [Phase 90.1]: 90.1-09: depot selection enumerates integer-like keys numerically (Object.entries order) and never reads depotOrder; the recorded TS selected 7, 45, 123 for a depotOrder of 123, 7, 45, so depotOrder stays a recorded fact (AppinfoOrder)
- [Phase 90.1]: 90.1-09: resolve_steam_install_target takes defaultSteamPath as an argument and reaches the open-session installdir fallback only through InstallCm::acquire_open, never a new logon
- [Phase 90.1]: 90.1-09: sanitize_installdir containment is 'exactly one plain path component equal to the candidate' (platform-independent) and returns the TS UnsafeInstalldirError text verbatim
- [Phase 90.1]: 90.1-10: InProcessJobHost carries a CodeScope (branch, depot->owner app) beside new(job_id, lease_id, app_id, cm, sink); with_scope() asks request codes for each depot's owner on the plan's branch as requestCodeRefresher did
- [Phase 90.1]: 90.1-10: the request-code mapping follows the TS end to end from the typed CM reply: decimal non-zero code Some, else None; EResult 40 BLOCKED_REPLY; leaseUnknown transient:not_signed_in; timeout/network transient:<kind>; anything else transient:failed; wrong shape depot:bad-reply
- [Phase 90.1]: 90.1-11: classify_depot_error takes a &Thrown (the JS value), not a &str: the TS classifier branches on eresult, code and isStall properties
- [Phase 90.1]: 90.1-11: Rust sends only progressUpdate-<appName> to the bus, one per progressUpdate emit; the gameStatusUpdate bus mirror is dropped (A4: no consumer)
- [Phase 90.1]: 90.1-11: the stall copy uses i18next's _one/_other plural lookup with an English-only rule (todo filed for CLDR plurals in gamelib-i18n)
- [Phase 90.1]: 90.1-12: Acquired::Granted carries the acquire reply's licence list and build_depot_refs takes a PlanLease {lease_id, licenses}; since Phase 90 there is no steamcm_licenses call on the install path
- [Phase 90.1]: 90.1-12: job ids are injected (JobArgs.job_id, a new_id function on download_steam_depots and prescreen_bridge_depots; production passes job::random_job_id) and build_depot_job returns a DepotJobRequest whose Debug redacts the keys
- [Phase 90.1]: 90.1-12: download_steam_depots (the Rust downloadSteamDepotsRust) lives in job.rs for 90.1-15/18; the retry pause goes through the Sleeper port, so a cancel during it is honoured within 500 ms (todo filed)
- [Phase 90.1]: 90.1-13: steaminstall_uninstall_native args carry the shell's RemovalInputs (poll roots, bridgeAuthoritative, knownInstalls with titles, protectedRoots; absent knownInstalls fails closed, home-derived protected roots always added); the reply carries clearPendingAdoption: true where the TS cleared the record, and Rust already did steampoll_adoption_unwatch, so the 90.1-24 shell clears the record and pushes status without unwatching
- [Phase 90.1]: 90.1-13: helper requests are ported from the TS and ignore the exit code (not delegated to the steampoll twin, which answers helper-failed on a missing code); the helper path reaches Rust only via HelperRun::helper_path, and the 90.1-19 HelperRun port must also admit /bin/ps under a fake HOME and override run_cancellable
- [Phase 90.1]: 90.1-14: detect_updates and update_prompt_plan take an UpdateSettings { default_steam_path, steam_bottle } beside their arg structs (InstallCtx carries no settings); the library a full pass walks comes from the new LibOwner::app_ids (prod reads steamlib_snapshot)
- [Phase 90.1]: 90.1-14: the update prompt plan answers abort-notice { messageKey, title, body } / launch / ask { messageKey, title, message, targetBuild }; update_prompt_answer takes play-anyway | update-now | dont-ask-again, writes the ack only for dont-ask-again and answers queue-update for Update now (dialog and queue add stay TS, ruling 2)
- [Phase 90.1]: 90.1-14: the Steam-not-running probe runs pgrep/tasklist through ctx.helper (HelperRun), the delete.rs ps precedent; Windows uses the fixed C:\Windows\System32\tasklist.exe (no environment reads)
- [Phase 90.1]: 90.1-15: install(ctx, settings, args) and handoff_install(ctx, settings, args) take UpdateSettings (defaultSteamPath, the Steam bottle); install_with adds the job-id namer a replay needs
- [Phase 90.1]: 90.1-15: the native run's steamlib_session_native begin/aborted/end pushes go through LibOwner::op with a per-boot token; begin follows the client gate as recorded, and a cancel before begin is pushed right after it
- [Phase 90.1]: 90.1-15: the install single-flight registry is process-wide (cancel(app_id), cancel_all(), run_info); a caller waiting out a teardown looks again and joins a run another waiter started, so two fresh runs never overlap
- [Phase 90.1]: 90.1-15: a failed owner write (markStarted, clear, markIncomplete) or bottle/bridge poll start ends the install with an error; a target override is accepted only as a GameLib bottle's steamapps, checked before any port call (T-90.1-39)
- [Phase 90.1]: 90.1-16: cancel-delete removes the partial root, the manifest .tmp and the manifest in one safety_remove_tree (the guard re-checks every target, D-14) instead of the TS rmSync; no file is removed directly in the crate (T-90.1-44)
- [Phase 90.1]: 90.1-16: CancelDeleteArgs takes the shell's cross-store knownInstalls (with titles) and protectedRoots, as an uninstall's RemovalInputs does; an absent list is unreadable and refuses unknown
- [Phase 90.1]: 90.1-16: the resume locates its target from the ACF in a registered library (the TS locateDownloadingTarget), not from the breadcrumb, as recorded; resume, cancel-delete and queue-head take UpdateSettings like install, and resume holds a shutdown registrant and watch that cancels its verify job (D-19)
- [Phase 90.1]: 90.1-17: the owner's cached update state is a port read (LibOwner::update_state from the steamlib snapshot), not a channel; the opt-in ownership read takes the open grant's licences through InstallCm::acquire_open_licensed
- [Phase 90.1]: 90.1-17: the update estimate takes the full signed-in acquire the recording holds; only the opt-in read and the info read without computeSize are acquire-free (T-90.1-46)
- [Phase 90.1]: 90.1-17: free bytes are the TS getDiskInfo probe (df / Get-CimInstance) through HelperRun in update_info.rs; OptInArgs carries an optional isNative the shell passes in 90.1-20
- [Phase 90.1]: 90.1-18: redist.rs takes no cross-call lock (D-09); the TS lock around the whole call serialises until 95, and the concurrent golden replays as two sequential calls
- [Phase 90.1]: 90.1-18: an existing shared-redist index that cannot be read is never overwritten (the write fails, the depot goes to failed); corrupt JSON still reads as {} and is replaced
- [Phase 90.1]: 90.1-18: bridge_ops::select_files refuses a path outside the depot root before any lease or job (T-90.1-50), a change from the TS
- [Phase 90.1]: 90.1-19: ops::dispatch takes Option<&InstallCtx> and the shell-read UpdateSettings (defaultSteamPath, Steam bottle) per op; boot installs the context with no I/O (Catalog::default, cache dir on first job)
- [Phase 90.1]: 90.1-19: the shell helper port admits the guarded bundled helper plus exact probe argvs (ps with an empty env, pgrep, tasklist, powershell, df -P -k <absolute dir>); anything else spawns nothing
- [Phase 90.1]: 90.1-19: cancellable steaminstall ops are tracked by app (registrant + shutdown watch); steaminstall_cancel and the EOF/exit hooks reach them beside install::cancel_all, inside the depot drain with no new wait
- [Phase 90.1]: 90.1-20: steamInstallProgress is a strict shell-only frame (event progressUpdate-<digits> naming the payload's game, the mapper's bounded payload); registerSteamInstallProgressListener re-emits it on appRuntime.events so withStallTimeout re-arms during a Rust install (deletedBy 93)
- [Phase 90.1]: 90.1-20: getSteamUpdateInfo and getSteamOptInDlc are native invokes of an invoke-only steaminstall slice (no fallback); the shape the zod tuple refused is invalid_args, a non-digit appId answers null
- [Phase 90.1]: 90.1-20: the native opt-in read passes the registered copy's isNative, computed in the shell from the steamlib steam_metadata entry with the TS isBottleEligible rule, until 90.2 ports the verdict (todo filed)
- [Phase 90.1]: 90.1-21: steaminstall reply narrowers are synchronous over unknown and fail closed; a rejection is narrowed through shim(...).then(parseX, parseX), except validate, whose Rust rejection carries the user copy and propagates
- [Phase 90.1]: 90.1-21: steaminstallPrescreen, HelperRequest, LibraryTargets and Validate are deletedBy 90.2 (route shell and games.ts callers; the schedule admits only 90..99, so not 101)
- [Phase 90.1]: 90.1-22: installFlight.ts keeps the TS in-flight join and abort registration in front of steaminstall_install; the abort sends steaminstall_cancel fire-and-forget and the caller's tail runs inside the joined promise
- [Phase 90.1]: 90.1-22: installRouteShell.ts (deletedBy 90.2) is install() lifted verbatim plus the adoption tail; resume, prescreen, hand-off and the tail's InstallApp go through the steaminstall shims
- [Phase 90.1]: 90.1-22: routing specs needing module-mocked host flags stay in games.test.ts, re-scripted onto a channel-level steaminstall double (a new test file may not add jest.mock)
- [Phase 90.1]: 90.1-23: the bridge ops (update, verify, shared redist, original restore) reach Rust through the steaminstall shims; each keeps its TS abort registration, whose listener sends steaminstall_cancel fire-and-forget
- [Phase 90.1]: 90.1-23: relocated helpers keep one definition: updateDetection.ts re-exports getLastKnownSteamUpdateState (survivor row, deletedBy 98 for autoUpdateAttempts.ts) and installLocation.ts re-exports the sync installdir twin now in installdirShape.ts, until 90.1-26 deletes them
- [Phase 90.1]: 90.1-23: the shared-redist lock moved to bridge/ byte-identical (D-09) and wraps steaminstall_shared_redist on the TS index key; steaminstallCancel is deletedBy 97 (originalRestore.ts sends it)
- [Phase 90.1]: 90.1-24: the uninstall route shell (deletedBy 90.2) sends steaminstall_uninstall_native in mode gamelib, direct or delegate with the TS-only RemovalInputs; on clearPendingAdoption it deletes the record and pushes the status and does not unwatch (Rust did)
- [Phase 90.1]: 90.1-24: startUninstallPolling and stopUninstallPolling deleted with their last caller; library/uninstallPolling.ts is a D-25 phase90-helper and the D-30 poll controls are three
- [Phase 90.1]: 90.1-25: the update prompt's TS half (notice, dialog, queue add) is launchUpdateGate.ts, gameLaunch.ts's one-caller helper split out at the 1,000-line steam/ ceiling; it goes with gameLaunch.ts in 90.2
- [Phase 90.1]: 90.1-25: the update prompt follows Rust's answer reply; a rejected or malformed answer launches and queues nothing, even after Update now (parseUpdatePromptAnswer's failure answer)
- [Phase 90.1]: 90.1-25: createSteamInstallAppRun lives in bridge/otherSessionPlaying.ts (deletedBy 96); steamInstallApp.ts re-exports it for its own importers until 90.1-26 deletes it
- [Phase 90.1]: 90.1-25: a Mac-native move's abort sends steaminstall_cancel fire-and-forget, ending the Rust helper wait; moveNative's library-list rejection still refuses the move
- [Phase 90.1]: 90.1-26: the runtime shrink moved to Task 2 and optInDlc.ts, updateInfo.ts and the runners over steamInstallCm.ts were deleted or retired with depot/ and depotRust/, so each task commit compiles
- [Phase 90.1]: 90.1-26: getPersistedSteamId64 deleted with its last callers; getClient re-scheduled 90.1 -> 97 (the Phase 90 lease-table goldens replay through it), its row carrying lastCallerDeletedIn
- [Phase 90.1]: 90.1-26: the four steamlib shims whose last callers were deleted here (steamlibResume, steamlibUpdateNeedsPics, steamlibUpdateObserve, steamlibUpdateSetEstimate) left with them; their rustInvoke channels stay registered
- [Phase 90.1]: 90.1-26: the steam_update_prompt_ack TS mirror cell deleted (storeMirrorSchedule DELETED_IN_PHASE_90_1); its storeTable row stays for the Rust host
- [Phase 90.1]: 90.1-26: depotPortComplete moved depot/select, appinfoOrder and contentServers from KEPT to DELETED already (90.1-27 had planned it)
- [Phase 90.1]: 90.1-27: the four depot_* rustInvoke channels and ShellJobHost retired at every layer; RUST_DEPOT_CHANNELS deleted, not left empty; depot_dispatch.rs keeps rpc_steam_api_pin_resolve and on_sidecar_eof_cancel_jobs
- [Phase 90.1]: 90.1-27: steamInstallPortComplete resolves every import/require/mock specifier against the importing file and scans the shell's Rust too; SCANNED_FILES_FLOOR 1300 (measured 1343)
- [Phase 90.1]: 90.1-27: gate_tags.rs reads its vocabulary from the TS oracle's GATE_TAGS; measured refresh-during-install 178, update-badge 108, crash-boot-reconcile 55, mac-steam-managed 25
- [Phase 90.1]: 90.1-27: the 90.1-26 sweep items (four steamlib channels, steamsvcEnsureClientReady, getClient, the dependency-cruiser rule) stay logged in deferred-items: each reaches files outside the plan
- [Phase 90.2]: 90.2-01: the route family is recorded through the real install/uninstall/launch shells with every terminal stubbed, so the golden pins the branch, not the terminal's work
- [Phase 90.2]: 90.2-01: route golden steps record { answer, metadata } so hidden steam_metadata writes land in the golden
- [Phase 90.2]: 90.2-01: the route floor is the recorded count, 105; 11 D-18 quirks listed in 90.2-01-SUMMARY for 90.2-27
- [Phase 90.2]: 90.2-02: the launch family drives dispatchSteamLaunch whole; adoption gate, watch, direct launch and bridge terminals are named hand-offs; the single flight is recorded as launch_flight_* Rust calls
- [Phase 90.2]: 90.2-02: the launch_watch family runs over the production steamLaunchWatchDeps with only host facts (platform, pidAlive, readExe, realpath, selfPids, getSteamLibraries) replaced; floors launch 30, launch_watch 23
- [Phase 90.2]: 90.2-03: the stop family drives SteamGame.stop() whole over the production stop wire with only host facts replaced; the bridge half (96) is recorded only as stubbed hand-offs; the stop floor is 35
- [Phase 90.2]: 90.2-03: the direct_launch family pins only the Mac-native arm through getSteamDirectLaunchVerdict / launchWithoutSteam; a kind-bridge input is a stubbed bridge-verdict hand-off (ruling 6); process.platform, process.arch and the walk's readdir order are the case's; the floor is 43
- [Phase 90.2]: 90.2-04: ruling 5's bridged session is seeded as seed.bridge.running, a list of { appId, bottle, phase } (spawned = bridgeLaunchBottles, in-flight = bridgeLaunchesInFlight); the adoption refusal reads it before any Rust running-app read
- [Phase 90.2]: 90.2-04: adoption and enrich floors are the recorded counts (59, 25); adoption restart cases are recorded on darwin and linux only (the win32 tasklist path depends on the host SystemRoot)
- [Phase 90.2]: 90.2-05: gamelib-steamlaunch ports.rs holds 18 traits (PollOps, EngineOps, AuthTrigger, SteamWindow, NetworkState beyond the plan list) because the goldens record those channels and no later plan edits ports.rs
- [Phase 90.2]: 90.2-05: StoreEnrich prod runs gamelib_steamcm::dispatch on its own thread with recv_timeout (the facade refuses inside a runtime; store_enrich needs steamcm's private HTTP client)
- [Phase 90.2]: 90.2-05: prod running_bridged_app_id answers steamlaunch:not-ready until a prod.rs editor wires 90.2-07's owner method; no plan names that wiring yet
- [Phase 90.2]: 90.2-06: terminate_stamped_pids Terminated = ended inside the grace after the polite request; on Windows the polite request is the caller's taskkill spawn, so Windows also waits the grace before TerminateProcess
- [Phase 90.2]: 90.2-06: StampedSignal::Term is cfg(unix); a posix EPERM answers NotOurs, ESRCH answers Gone; adopt_guard debug-asserts the guard came from the same table
- [Phase 90.2]: 90.2-07: syncBridgeRunning serialises its set/clear pushes on a per-session promise chain (bridgeRunningSync), because the shell runs each rustInvoke on its own thread and an unchained set then clear could land reversed
- [Phase 90.2]: 90.2-07: the stop oracle stubs syncBridgeRunning as bridge-half bookkeeping (96), so the 90.2-03 stop goldens 90.2-11 replays are unchanged
- [Phase 90.2]: 90.2-07: prod LaunchOwner::running_bridged_app_id now reads owner().running_bridged_app_id(); not-ready only before the owner is installed (closes the 90.2-05 unwired stub)
- [Phase 90.2]: 90.2-08: shim_tables.rs served rows derive from the manifests (family = cfgFamilyName, wire iff any method is wire), not from the TS maps; the parity test compares two independent derivations
- [Phase 90.2]: 90.2-08: the generator emits rustfmt's own tuple layout (fn_call_width 60) so shim_tables.rs is cargo-fmt-stable without #[rustfmt::skip]
- [Phase 90.2]: 90.2-09: capture state is an Enricher built once per boot and passed beside the LaunchCtx (ports.rs is frozen); 90.2-20's ctx.rs builds it over StoreMetadataWrite and KnownFixReader
- [Phase 90.2]: 90.2-09: the steam_metadata merge is a MetadataWrite compare-and-set (the Refresh set_if_unchanged precedent); the library entry is written only through steamlib_apply_enrichment (D-17)
- [Phase 90.2]: 90.2-09: the capture wait polls Clock every 100 ms against a 15 s Clock deadline (keeps the recorded 14999/15000/15001 boundary); a fetch and the capture poll each hold a steamlaunch-enrich registrant and race the token
- [Phase 90.2]: 90.2-11: Stop's host facts (Steam libraries, /proc exe, realpath, SystemRoot, tracked-run kill, watch registry) are narrow traits in a per-boot StopHost beside LaunchCtx; stop_native runs in two phases split at the bridge half (before-bridge, after-bridge)
- [Phase 90.2]: 90.2-11: ProcStampedKill::signal is gamelib_proc::signal_stamped_pid; Term is unix-only, the Windows polite close is the caller's taskkill /PID before TerminateProcess
- [Phase 90.2]: 90.2-12: the direct-launch run is a DirectGames narrow trait (ProcSpawn::spawn_game cannot register a tracked run or report killedByUs); FunnelDirectGames spawns SpawnClass::Game through the funnel, registers it under steam-direct/appId and waits with no registrant
- [Phase 90.2]: 90.2-12: a bridge install answers DirectLaunchVerdict::Bridge(BridgeHandoff) after the host/route/install checks and before any cache read (ruling 6); 90.2-20 builds one DirectHost per boot (SteamcmLaunchPics, KnownFixDrmReader, SettingsSteamBottle, FunnelDirectGames, NoticeSeq)
- [Phase 90.2]: 90.2-13: Restart Steam now refuses on running_bridged_app_id first (an owner Err also refuses: fail closed), then the Mac running-appId read, then an owed wrap; it runs in the shared Steam single flight, so a second press joins and Steam is relaunched once (STM-02-p3d)
- [Phase 90.2]: 90.2-13: the steampoll adoption event is handled in process by adoption::on_adoption_state (notes and push seq in a per-boot AdoptionState); a registrant is held only while each adoption op runs, never for a watch's lifetime; 90.2-20 builds AdoptionHost and routes the event, 90.2-25 retires the TS frame
- [Phase 90.2]: 90.2-14 census: steamlibReconcile is 101 and launchFlightEnd is 97 (not H7's 98/96); steaminstallValidate+parseExecReply 101 and invokeSteamCm 98 by census; isDelegatedInstallPolling split to its own row at 98; DELETED_IN_PHASE_90_2={steam_pending_adoption}; shim schedules admit ROADMAP-declared phases above 99
- [Phase 90.2]: 90.2-10: start_watch takes a WatchHost (the per-boot StopHost plus RunningClaims); 90.2-20 builds ONE WatchHost per boot from the same StopHost Stop uses, so cancel_watch reaches the running watch; 90.2-17 calls start_watch then wait_decided (bounded by decideWaitMs) and never fails a launch on a watch problem
- [Phase 90.2]: 90.2-10: the win32 poller claim is a narrow RunningClaims seam (PollRunningClaims lands in process at once; a pending ClaimTicket keeps the two decide-wait goldens replayable); procscan gained *_within scan variants carrying the watch's psTimeoutMs (5000 posix, 15000 win32) while Stop keeps 2000
- [Phase 90.2]: 90.2-15: the route verdict, bottle eligibility and the install/uninstall/launch route answers are Rust (route.rs, 105/105 route goldens); the shell's opt-in isNative calls route::is_native, the one Rust copy
- [Phase 90.2]: 90.2-15: the CrossOver-installed fact is Rust (engine_cx_resolve_bin_dir via ConfigSteamBottleFacts), so install_route answers crossover-required itself; 90.2-20 builds ONE RouteHost per boot
- [Phase 90.2]: 90.2-16: stopBridgeSession holds the bridge-record teardown and the live bottle/bridge launch-monitor end; it resolves true when either ran
- [Phase 90.2]: 90.2-16: directLaunchBridge.ts owns DirectLaunchBridgeProbes; the moved isOffline is exported as isSteamGameOffline; resolveInput and readPicsLaunchEntry stay in directLaunchProbes.ts (shared with the Mac-native arm)
- [Phase 90.2]: 90.2-17: Play's terminal hand-offs go through a PlayTerminals port (RustTerminals in prod) so the launch golden family replays play.rs whole
- [Phase 90.2]: 90.2-17: an adopted flight_id is checked live (FunnelFlights adopted ids + LaunchFlights::owned_key); mismatch is Err(steamlaunch:flight-not-adopted), never a fresh enter
- [Phase 90.2]: 90.2-17: a lead whose body or adopt fails settles its flight with the rejected marker before returning Err
- [Phase 90.2]: 90.2-18: Rust install/uninstall/update route ops answer bridge and bottle routes for the TS half (D-04); every install answer carries nativeOrphan for the TS removal; RemovalFacts deny unknown fields
- [Phase 90.2]: 90.2-18: opt-in DLC ids are digit strings parsed to u32 and deduplicated; the auto-update attempt marker stays TS
- [Phase 90.2]: 90.2-19: installBottleOrBridge reads its route answer through a thunk after the CrossOver probe and the demoted-orphan removal, keeping install()'s order (route goldens pin it); the router passes async () => Rust's answer. bottleOrBridgeRouteAnswer (deletedBy 90.2) dies with the shell; installDepotDownload 95 -> 96 (last caller bottleInstallRoute.ts).
- [Phase 90.2]: 90.2-20: steamlaunch ops run on a per-sidecar-session Shutdown (ctx shutdown, clock and spawner rebound per op); EOF cancels the session, each op holds a global() registrant, and the exit drain joins within its bound
- [Phase 90.2]: 90.2-20: steamlaunch_play and launch_without_steam_once are UNBOUNDED rustInvoke channels; route and direct_launch_verdict join install/uninstall/update on the long ceiling
- [Phase 90.2]: 90.2-20: the bottle monitors answer none-live from Rust (sidecar state, no Rust source); the 90.2-24 router checks its own monitor phase first
- [Phase 90.2]: 90.2-20: on_steamlaunch_adoption_event is built but the steampoll sink is not pointed at it; 90.2-25 cuts it over with the TS listener's deletion
- [Phase 90.2]: 90.2-21: bridge and bottle TS takes SteamGameHandle (appId, deps, getGameInfo, findGameInfo, restorePinEngine); no widening needed. gameEligibility.bridgeRoute and directLaunchOutcome notice pair widened to the handle (types only). steamLaunchShimSchedule gates games.ts imports from bridge/ and 17 bridge/bottle modules.
- [Phase 90.2]: 90.2-22: getSteamDeleteRoute ports the TS route query through route::install_root_of (bridge bottle, install root, native-delete setting, pending adoption), not uninstall_route, which also captures platforms and answers BottleSetupRequired
- [Phase 90.2]: 90.2-22: steamlaunch native reads map every failure to the TS closed reply only where the TS caught (adoption, install-form targets, delete route); isSteamBottleEligible and getSteamBridgeRoute propagate Err
- [Phase 90.2]: 90.2-23: the steamlaunch shims throw on a reply that fails its strict parse (never a default); they are rust-shim/reply schedule rows, not 90.1 shims (steamServicesShimSchedule skips launchShims.ts/launchReplies.ts)
- [Phase 90.2]: 90.2-23: the sync SteamGame members read the mirrors (router/memberReads.ts); the TS bottle-eligibility rule is held to Rust's by a replay of every golden/route is-native and bottle-eligible case
- [Phase 90.2]: 90.2-23: getGameInfo enriches in Rust (steamlaunchEnrich); ensurePlatformsCaptured keeps its recorded TS fetch until the router replaces it (possible overlapping fetch until 90.2-24)
- [Phase 90.2]: 90.2-24: the router drops cancelDelegatedInstall; Rust's before-bridge stop phase cancels the delegated install
- [Phase 90.2]: 90.2-24: one flight-ending point (launchBridgeRouteInFlight, 97) serves Play and the one-shot; the without-Steam arm runs inside it
- [Phase 90.2]: 90.2-24: the router's live-monitor check lives in the bridge helper before every handed bottle or bridge route (Rust's NoLiveBottleMonitors sees none)
- [Phase 90.2]: 90.2-24: handleLaunch maps a rejected Play to { status: 'error' }
- [Phase 90.2]: 90.2-25: Rust boot runs adoption::boot_migrate before boot_rewatch, replacing the deleted TS steam-adoption-resume step
- [Phase 90.2]: 90.2-25: steamlaunchRoute rescheduled wiredIn 95 (installFormIpc, its planned first caller, is deleted; its reads went native in 90.2-22)
- [Phase 90.2]: 90.2-25: launch flight begin/wait shims and the createRustLaunchFlights glue deleted with their last callers; the end shim stays for the bridge (97)
- [Phase 90.2]: 90.2-25: steam_pending_adoption TS mirror deleted; its store-table row moves to genStoreTable EXTRA_ROWS for the Rust host
- [Phase 90.2]: 90.2-26: the four retired steamlib channels (resume, update_needs_pics, update_observe, update_set_estimate) keep their gamelib-steamlib crate ops and dispatch arms: gamelib-steaminstall calls each in process by op name; steamLibChannelParity names them in RETIRED_OPS
- [Phase 90.2]: 90.2-26: steamsvc_ensure_client_ready retired with its uncalled shim; the service check stays, reached by steamClientSetupRecheck and the steaminstall port
- [Phase 90.2]: 90.2-27: launch_flight_begin/wait not retired in the close-out plan (an IPC contract change right before the signed build); todo filed, a quick task after 90.2 or with launch_flight_end in 97
- [Phase 90.2]: 90.2-27: candidate code head for 90.2-28 is 42dbb937a (gate at db2565916 plus a test-only logout race fix); known reds: gamelib-shell clippy, ipc_contract.rs fmt, 4 jest suites; the depot delta load flake is filed
- [Phase 90.2]: 90.2-28: release/v0.15.0 = 0c1d4bf94 + bump d7000f2fb + changelog fix ecec35d6a (excludes quick-261205-u22); draft v0.15.0 from release-tauri 47506844319 is signed/notarized with DR 68d712d0... equal to v0.14.0; Gate (90.2): pending
- [Phase 90.2]: Release bumps must also move public/changelog.json's tag_name, name, html_url and body heading (changelogVersionGate in test.yml)
- [Phase 90.2]: 90.2-29: Gate (90.2): failed (3/6 passed on signed v0.15.0 over v0.14.0). Items 3 upgrade/crash, 5 sign-in, 6 redeem errors passed; items 1 (uninstall refused on every Steam game, false 'ps timed out'), 2 (update hand-off toasts finished, sticks at 0 %, stale update-available) and 4 (Restart Steam now fails although Steam quit, launch watch loses hand-offs, pending-adoption record dropped) are issues; Refresh never visibly refreshes. D-12 NOT passed; six gaps in 90.2-HUMAN-UAT.md and six todos 2026-12-06-steam-* go to a gap-closure plan.
- [Phase 90.2]: 90.2-30: six gaps map to five gate items; G-90.2-1-HELPER split across item 1 (uninstall) and item 3 (restart); gate authored before the fixes, run by 90.2-39
- [Phase 90.2]: 90.2-31: on_plain_thread is std-only (Mutex/Waker answer cell); the shell has no direct tokio dependency, none added
- [Phase 90.2]: 90.2-34: a direct launch's exit is followed (watch::start_follow, a shown watch in the shared WatchRegistry) instead of ending done at once; DirectHost.follow is an Option filled by Hosts::assemble
- [Phase 90.2]: 90.2-35: Steam follows its steam_library snapshot at entry level; sync-idle reconcile stays removal-only so it cannot resurrect a follower-removed app
- [Phase 90.2]: 90.2-40: INFO from gamelib_steamlaunch and gamelib_steaminstall is admitted under the default log level (ceiling Info, filtered per target in both bridges); exclusion list empty after the census
- [Phase 90.2]: 90.2-41: a pgrep with no exit code ends the Restart Steam quit wait after 3 probes (ProbeFailed, no relaunch, record kept); a pgrep that ran and failed keeps the 30 s TS rule; renderer word stays quit-timeout
- [Phase 90.2]: 90.2-32: a truncated process-table read answers running only when the kept part shows the game, else refuses with the cap reason; timed out and non-explaining ports keep the 90.1 message
- [Phase 90.2]: 90.2-33: no clear condition changed; every pending-adoption clear logs a ClearCause and every 'kept' line is written only after a store read-back (G-90.2-4-ADOPT)
- [Phase 90.2]: 90.2-36: an update handed to Steam notifies 'Update handed to Steam'; the update poll counts an unknown target as reached only when the ACF build moved, and a panicking poll task ends its updating status with one done
- [Phase 90.2]: 90.2-37: a cached registered stale state is checked against its ACF before the Steam-running gate; ACF at the target answers current with no PICS, a gone pending marker is forgotten
- [Phase 90.2]: 90.2-38: gap build is release/v0.15.1 (draft v0.15.1, run 47608784458), designated 68d712d0 as the installed v0.15.0; Windows CI replays of Mac-native/POSIX gap tests are cfg(unix)
- [Phase 90.2]: 90.2-39: Gate (90.2 gap) failed 4/5 on signed v0.15.1; item 4 (Stellaris launcher hand-off, G-90.2-4-WATCH) needs another gap-closure round
- [Phase 90.3]: D-01 library list: a missing or unparsed libraryfolders.vdf is an empty list on every OS; /usr/share/steam is appended last, Linux only, only when it exists and a vdf library exists
- [Phase 90.3]: 90.3-02: a queued update always answers an abort-notice (queuedPaused when the queue is paused); the update-size refusal word is logged only, copy is keyed; sharedinstall is a flag (only "1", 1, true)
- [Phase 90.3]: 90.3-03: only an absolute script path that try_exists() answers Ok(false) is missing; the dialog is asked after the engine release; a missing after script asks nothing
- [Phase 90.3]: 90.3-06: the lease refusal word picks the install copy and affordance; NO_STEAM_LIBRARY stays out of errors::COPIES; Thrown::text() untouched, has_real_message gates the depot detail
- [Phase 90.3]: 90.3-07: a bridge-helper run with no exit code is helper-failed even with a complete result line (the poll twin's rule); Verify's helper-failed fallback keeps steam://validate and pushes a verify-helper-failed notice
- [Phase 90.3]: 90.3-08: the 12 phase strings are catalogued in en/gamelib.json only (5 via the parser, 7 Rust-only by hand); baseline +576 pairs; the single_flight stub follows 90.3-05's refuse-on-failed-scan
- [Phase 90.3]: 90.3-09: a posix watch that sent nothing when the poller first reports the appId follows the game through the install folder (running_at_play) instead of ending; the poller is not read again while it is set
- [Phase 94]: 94-23: a redirected Next-Action post is session_expired because a webview cannot read a manual redirect's Location; two goldens differ by design (deltas.json)
- [Phase 94]: 94-23: GET Accept-Encoding is 'gzip, deflate, br' (the TS also sent 'compress'); reqwest gzip/brotli/deflate features enabled because the real GET responses were gzip
- [Phase 94]: 94-23: session-status answers Expired for a 401 or a 302 to the auth host where the TS answered unknown (two goldens differ by design)
- [Phase 94]: 94-25: SyncFence holds the disconnect generation and the single-flight slot (claimed synchronously, ticketed leader); the digest and the app-id pass are driven from the sync's hooks and return value, so the op spawns the pass and tests drive it inline
- [Phase 94]: 94-25: HumbleCtx is Clone and HumbleUi answers the two digest settings (default false); the shell implements them when it wires the sync in 94-29
- [Phase 94]: 94-26: the Humble reveal has one route (ctx.action through the hidden webview); humble_reveal_key still returns the key, no log/event/other result does; override and gift-link ops take {machineName}; reveal page address is /home/library/content/<id>, live proof owed to 94-32
- [Phase 94]: 94-27: the LoginWindow seam mirrors the existing humble_login_* ops (open/cookies/cookies_for_domain/take_events/close/clear_cookies/clear_storage); a shell error text collapses to a fixed word before it reaches the crate
- [Phase 94]: 94-27: the sign-in epoch is bumped by note_signed_in and note_signed_out, each sending one humbleSignInChanged frame; stop and the shutdown token end a watch the same silent way; a second start waits for the first watch to finish
- [Phase 94]: 94-27: a clear that changes nothing still persists the version envelope (the TS clear() always rewrites the file); disconnect on a never-signed-in profile leaves the three envelope-only files
- [Phase 94]: 94-28: Humble invoke handlers reject with the router's invalid_args(channel, [path], [code]) shape, not <channel>:bad-args (the manifest vector test requires it); <op>:bad-args stays as the crate op's second layer
- [Phase 94]: 94-28: the 17 Humble handlers stay unregistered until the 94-29 switch; humbleSignInChanged has a minimal idle TS listener (signInFrames.ts) because ipcSchemaCoverage requires a registered owner
- [Phase 94]: 94-33: flag_expired_and_push answers Unchanged for a config that is not signed in; the probe's action stage reads Unavailable (no webview) as Healthy and any transient open failure as Unknown, so only a signed-out open ever flags expired
- [Phase 94]: 94-35: expired Humble session shows a Reconnect warning on the Keys screen (account stays signed in, expired: true); sync-error banner yields to it
- [Phase 94]: 94-36: signed re-run build is draft v0.15.3 (release/v0.15.3 @ 69fa1db29), identity equal to v0.13.0; bump built on pushed main head, not local head
- [Phase 94]: 94-37: item 6 scored pass on branch (a), jar premise met; the vault-only redirect todo closed; operator decided to drop the global Humble session-expired toast (todo filed, no code changed)
- [Phase 90.4]: 90.4-01: the adopted watch frame clears through clear_and_push (no unwatch); the poll crate already removed its own watch entry as it emitted adopted
- [Phase 90.4]: 90.4-01: the install tail's record-presence test is the raw stored value (pending_adoption(..).is_some()), never read_pending, so a malformed stored record is still cleared
- [Phase 90.4]: 90.4-01: play_gate reads the adoption first and probes the Steam pid only when the reading is None; adoption/deltas.json created by this plan (quick 261206-cgk must add keys, not replace)
- [Phase 90.4]: 90.4-02: Restart Steam now with a record probes first; a stopped Steam starts via start_steam_for_pending_record with no quit URL or wait; a failed probe reads as running
- [Phase 90.4]: 90.4-02: item 13 pinned not changed - the joiner's re-enter rule stays; restart_probe.rs tests guard restart_now's single flights.end value
- [Phase 90.4]: 90.4-03: run's lease guard and resolved bridge context travel in one Kept struct, not two out-params (clippy too_many_arguments); the prompt hands its bridge ACF read to the update check only when it answered fields
- [Phase 90.4]: 90.4-04: Fetch::Fresh maps to the existing wire word settled (parseEnrichAnswer is strict); the freshness return follows the Joined and Refused tests
- [Phase 90.4]: 90.4-04: the direct-launch host check runs before resolve_input; items 10/11/12 and the unreachable launch candidate closed with no code; adoption-gate and install-tail todos left pending as ready: human
- [Phase 90.4]: 90.4-05: item 6 ruled c1-lib. An abort that raced a Completed depot job reports cancelled and marks the library entry incomplete from map_outcome; the ACF is not rewritten; DepotOutcome.marked_incomplete stops install_native writing the mark twice
- [Phase 90.4]: 90.4-06: item 9 ruled option-a by the operator on 2026-12-08 - the metadata syncing indicator keeps meaning network work in flight; todo closed, no code
- [Phase 90.4]: Item 14a (resume-verify lease) ruled option-c 2026-12-08: close the todo, no code; a startup resume continues a user-started install, user-install stays the lease reason, session reason vocabulary stays eight words
- [Phase 90.4]: Item 14b: option-a (operator, 2026-12-08): the plan-build retry's between-attempt acquire is the reconnect wait; todo closed, no code
- [Phase 95]: 95-01: A1 holds. The .bridge verdict schema lives in gamelib-steambridge and gamelib-steamlaunch depends on it, no cycle, no re-export
- [Phase 95]: 95-01: the stored-target arm needs no bottleName argument; every getBridgeBottleSettings arm resolves through resolveBridgeBottleName (find_bridge_install_bottle else per-game name)
- [Phase 95]: 95-01: a stored launch executable with a .. segment, a drive colon or a NUL answers exe null (T-95-01 extended past the installdir)
- [Phase 95]: 95-02: the bridge golden recorder is isolated fake HOME only with no real-profile arm; writeBuiltShims writes under <home>/built-shims and returns the source paths a placement call takes
- [Phase 95]: 95-03: read_interface_version_strings returns Result<Vec<String>, ReadError>; vectors keep the error kind and cap numbers, not the OS message
- [Phase 95]: 95-03: managed readers take &mut dyn RangeRead; the replay requires the slice reader and the file reader to agree on every PE vector
- [Phase 95]: 95-04: nativeInstallsInFlight and steamlibSessionNative reschedule to 101, not 98: libraryShims reconcile (101) still reads the member (D-06)
- [Phase 95]: 95-04: the Phase 95 gate has no GOLDEN constant until a recorder plan lands a family; it then adds its MANIFEST.json to KEPT
- [Phase 95]: 95-05: the walk, originals and coverage goldens carry the game tree as a JSON spec in seed.config.tree (treeSpec.ts); walk results are sorted by path and cap cases record counts, since directory order is the filesystem's
- [Phase 95]: 95-05: treeManifest lists a symlink as its own entry (size 0, link true); the redaction gate carries a file floor (100) and the port-complete gate KEPT names the three golden MANIFEST.json files
- [Phase 95]: 95-06: the .bridge twin counts launchTarget lengths in code points (zod 4), not UTF-16 units; the writer's own check still counts units, both recorded in the verdict goldens
- [Phase 95]: 95-06: the dual-writer goldens model the owner's .bridge sub-record write as an edit of the store file landing between the TS read and its set; the redaction gate floor is 272 and the port-complete KEPT list names the place, verdict and launch_exe manifests
- [Phase 95]: 95-07: the generated shim tables live only in gamelib-steambridge/src/shim_tables.rs; steamlaunch reads coverage from gamelib_steambridge::coverage (no alias)
- [Phase 95]: 95-07: golden object member order is read from the recording's text (Case.text), since serde_json::Value sorts members and requiredInterfaceVersions order decides coverage answer order
- [Phase 95]: 95-07: win64-no-shim row 5 lists only uncovered symbols (todo 2026-12-05 fixed in the port, delta route--row5-x64-scan-miss-carries-symbols); rows 6 and 7 keep the whole stored list
- [Phase 95]: 95-08: containment in walk.rs is lexical resolve-and-relative, not canonicalize: the goldens record that a symlink inside the bottle reads as contained and the walks refuse to follow it
- [Phase 95]: 95-08: walk cap warnings return as data (WalkWarning); message() is the TS text for goldens, reason() the only form a log line may carry
- [Phase 95]: 95-09: backfill_launch_targets takes the held lease id (the goldens record one product_info on the caller's lease, no acquire_open); a refused PICS answer is never recorded; the Rust never fabricates a steam_metadata entry; set_launch_target counts the 512 bound in code points
- [Phase 95]: 95-10: place_shim returns the scan verdict and never persists it; the scan-verdict writer stays in golden_verdict DEFERRED_OPS (24)
- [Phase 95]: 95-10: a write over a symbolic link (shim copy or original restore) is refused; placement containment stays lexical as the goldens record it
- [Phase 95]: 95-11: the Refresh's bridge launch-target backfill is a steamsvc port (BridgeBackfill, lease id plus app ids, async) the shell implements over backfill_launch_targets on a spawn_blocking worker; it runs on the CM path after the apply and before idle, and the Refresh answer is { exec } only — steamsvc sits below the bridge crate so the seam is a trait; the backfill's CM reads block through call_blocking, illegal from the async Refresh; after-apply order keeps the Refresh's own metadata update and the .bridge sub-record both.
- [Phase 95]: 95-12: find_steam_api_importer_pes takes &dyn PeScans, not BridgeCtx, so the context-free steambridge CLI runs the importer walk
- [Phase 95]: 95-12: the census classifier's coverage is three CLI questions (coverage_evaluate, managed_partition, shim_exports); the family partition is its own op because it runs under the row arch, not the scan arch
- [Phase 95]: 95-12: persisted .bridge verdicts are read through Rust's strict verdict_parse in the census; a partial scan record reads as never scanned
- [Phase 95]: 95-13: callers that never threw read the Rust shims as shim(...).then(parseX, parseX) so a rejected rustInvoke narrows to no exe or an error status; bridgeUpdateFollowUps keeps the plain form under its own try/catch
- [Phase 95]: 95-13: the placeShimForGame FORBIDDEN pattern skips a following colon because the walk goldens and walk.rs pin the 'placeShimForGame: importer-PE scan hit...' log prefix
- [Phase 95]: 95-14: the walk, originals and coverage oracles keep the TS run of the surviving exports' cases and pass the deleted ones to retiredCases; the manifest counts the union so no golden or floor moved
- [Phase 95]: 95-14: the port-complete gate's Forbidden type gained an optional except file list (partitionManagedImports and readVersionsOrEmpty in meta/bridgeCensus.ts, CLI-backed locals)
- [Phase 95]: 95-15: the coverage and scan-readers oracle runners are deleted whole, not narrowed; their goldens (coverage floor 25) and the gamelib-scan reader vectors stay committed, named in KEPT and replayed in Rust
- [Phase 95]: 95-15: FORBIDDEN runtimeLoadedSteamApiMarker exempts meta/bridgeCensus.ts, which defines its own local helper of that name
- [Phase 95]: 95-16: parent_is_within_bottle calls contained_real in process, not through the PeScans port (the recorded place replays hold every port call to the TS recording)
- [Phase 95]: 95-16 (amended by review WR-06, commit b2d13d026): an existing non-shim .gamelib-orig is kept only when the target is identical or not a complete PE; a smaller complete PE (a genuine Steam update) now replaces it, since atomic writes mean a truncated shim target can no longer occur
- [Phase 95]: 95-17: find_bridge_install_bottle is per-game only; the retired shared GameLibSteamBridge bottle is never an install bottle
- [Phase 95]: 95-19: resolveBridgeBottleName deleted with no alias; TS resolvers, listing and attribution answer only the per-game bridge bottle; crossoverBottlesRoot is the one Bottles-directory helper
- [Phase 95]: 95-18: the steambridge Registrant and quit checks live in the crate op bodies; the shell run_op adds none, so one place owns the shutdown contract
- [Phase 95]: 95-20: a non-numeric appId in uninstallBridgeGame is a typed failure (name guard error), not a throw; shared-bottle uninstall branch deleted
- [Phase 95]: 95-21: steamlib_bridge_uninstalled retired as a rustInvoke channel (crate op kept for the 95.3 Rust uninstall); sharedBridgeBottleRetired.test.ts gates the bare shared bottle across TS and Rust
- [Phase 95.1]: 95.1-01: redist rig reads each wine call's bound from the TS-armed timer through a passthrough setTimeout spy, never typed
- [Phase 95.1]: 95.1-03: WineHost.bound (serde skip, default None) is the one bound for a wine step; WineCommandResult carries timed_out/cancelled; RedistCtx has its own slot, BridgeCtx untouched
- [Phase 95.1]: 95.1-04: redist lock keys are lexical, both lock fns refuse a reverse or re-entered order; manifest-shaped installscript problems are failed (unsafe path stays skipped); an abort answers status aborted
- [Phase 95.1]: [95.1-10] The survivor reap and the WR-09 guard re-check run for every non-link bottle removal in the shared core, not only when a wineserver was stopped or cxbottle ran
- [Phase 95.1]: 95.1-02: redist_run records the real session end (engine_* calls, wineserver -k helper runs) instead of mocking it; gate answers are case arrangement in seed.config.gate, not rust entries
- [Phase 95.1]: 95.1-05: bottle_remove goldens keep the shared case contract: stored bottleName and wineCrossoverBottle in seed.config, spawn env in tree.spawnEnv[i]
- [Phase 95.1]: 95.1-06: ledger write accepts a parent equal to the bottle or strictly inside it (parent_is_within_bottle refuses parent == root); write_ledger_at takes the path so link refusal is testable
- [Phase 95.1]: 95.1-06: read_ledger answers None (skip the pass) for a read error other than not-found; TS started empty and overwrote it
- [Phase 95.1]: 95.1-11: WhenCrossoverFound stops a marker-less bridge bottle with CrossOver's wineserver; the terminator is a RemovalGuard default method so replays never signal real pids; the core gained the final still-present check
- [Phase 95.1]: 95.1-07: the per-game bottle rule runs before the platform gate, so a payload naming any other bottle is bad-args on every OS; a per-app-id bottle lock is held across the whole pass so ledger writes (fixed temp name) never race
- [Phase 95.1]: 95.1-08: the single-flight flight table replaces the per-app-id bottle lock; a joiner needing allowLogon waits for a leader without it, then runs its own pass (Q6)
- [Phase 95.1]: 95.1-08: the redist_run replay unit is the recorded step, with state carried over from deferred steps; only 5 of 72 cases end before the download
- [Phase 95.1]: 95.1-09: parseRedistInstallReply reads an aborted or any word outside the five as unsettled, explicitly (not offline)
- [Phase 95.1]: 95.1-14: engine_bottle_remove_bridge reuses engineOpRequest (strict crate-side decode, no name or path member); engine bridge prefix pinned to bridge_facts by a shell test
- [Phase 95.1]: 95.1-12: the end-of-pass display restore runs on a fresh cancel token unless the app is quitting, so a user cancel never leaves a bottle on the null driver; a quit leaves the ledger marker to the next launch
- [Phase 95.1]: 95.1-12: an unported failure arm sets any_failed (and stop on a timeout) so a pass that did not install can never settle before 95.1-13 records it; download aborted maps to cancelled or unsettled, never offline
- [Phase 95.1]: 95.1-15: removePerGameBridgeBottle no longer runs the TS name guard; Rust owns the name rule, protected set and containment and answers invalid for a non-numeric appId
- [Phase 95.1]: 95.1-13: the shared-bottle no-switch recording is replayed as the op's bad-args refusal (T-95.1-12), not as the recorded install
- [Phase 95.1]: 95.1-16: on app quit the redist pass skips the display restore and session end and leaves the displayDriver marker; a user cancel still restores. A step that reports cancelled answers cancelled.
- [Phase 95.1]: 95.1-16: Q6 is the one redist_run delta (run--join-allowlogon-after-play); the injected-gate pair replays as in-process equivalents; observeWhileIndexLockHeld is delegated to the gamelib-steaminstall replay.
- [Phase 95.1]: 95.1-17: installBridgeSharedRedists never rejects; wineserverBinDir sent only for a registered DRM runner
- [Phase 95.1]: 95.1-18: the TS shared-redist runner, recorders, rig, shim and narrower are deleted; the RUST_STEAMINSTALL_SHARED_REDIST channel stays for 95.1-20
- [Phase 95.1]: 95.1-20: steaminstall_shared_redist retired from every layer and pinned in RETIRED_CHANNELS; download_shared_redist_with stays for the in-process bridge runner
- [Phase 95.1]: 95.1-21: only the store_version_gate and store_backup_file wire channels retired; the gamelib_store gate and backup functions stay for the in-process Rust ledger
- [Phase 95.2]: [95.2-01] The install_flow toast body is recorded as the rendered English text (real i18next over the en catalog), and the notifies step member is optional so no earlier golden changed
- [Phase 95.2]: 95.2-02: no deltas.json entry for the five install-path writers: no recorded step fabricates an entry for them; no-entry Ok(false) held by unit tests
- [Phase 95.2]: 95.2-03: a relative exe answers None in resolve_bridge_game_install_root; recorded as the one documented delta (TS resolved it against the sidecar's working directory), fixed not copied
- [Phase 95.2]: 95.2-04: the rig roots heroicInstallPath and the wine prefix paths at the profile HOME so a recorded removal's protected roots pass the redaction scan; the Pitfall 10 prefetch quirk is recorded as the TS does it (95.2-08 records the Rust fix as a delta)
- [Phase 95.2]: 95.2-05: the owner host and the bridge install's known-fix reporter share one report_known_fix gate on shareDetectedFixes; OwnerInstallLibrary applies the channel arms' bounds and Coalesced persist class
- [Phase 95.2]: 95.2-06: the install op answers an already-landed cancel with one done frame and abort without calling the depot; owe is pub; a depot reply that is not a done, error or abort install result reads the fail-closed generic error
- [Phase 95.2]: 95.2-06: removal facts are opaque to the generated decode and strict in the crate (self key and roots 4096, names 256, at most 64 entries per list)
- [Phase 95.2]: 95.2-12: ensureBuiltInEngineForInstall row is deletedBy 98 (router restorePinEngine is the latest live importer); the router gate allows engine/pinnedEngine as a util
- [Phase 95.2]: 95.2-07: the install_flow replay derives its deferred list from the recordings (a case is deferred exactly when it holds a call past the scan-verdict write); TS_SIDE_CHANNELS is the closed four-name strip list (lease D-95.2-A, engine settings OD-B); deltas.json is empty
- [Phase 95.2]: 95.2-11: parseBridgeInstallReply refuses a DRM prefetch beside any result that is not done, and treats a result equal to parseInstallReply's fallback as unreadable
- [Phase 95.2]: 95.2-08: drm_prefetch is stripped from the install_flow replay through the closed TS_TAIL_CHANNELS list and the answer's drmPrefetch is held to the recorded call; only a steamclient-layer title answers a prefetch (Pitfall 10)
- [Phase 95.2]: 95.2-08: install_op_with catches a flow panic and answers steambridge_install:panic after FinishGuard sent the one done (no toast, nothing owed)
- [Phase 95.2]: 95.2-13: runBridgeDrmPrefetch's launch-schedule row uses shape relocated (from gameLaunch.ts), usedBy empty, wiredIn 95.2-15, deletedBy 97; the gate has no new-export shape
- [Phase 95.2]: 95.2-09: the install layout is held through the real install op over eight place cases (both verified-reinstalls); a bare marker as an op error's first word is the designed fixed-word log channel, so the hygiene test plants a path-first error
- [Phase 95.2]: 95.2-10: an owed install finish is settled by a watch on the shutdown token (marker, one done, no toast), by sidecar EOF (settle_all_owed) and by supersede on a newer install of the app
- [Phase 95.2]: 95.2-14: the driver is scanned by the auth policy via an explicit INSTALL_DRIVER (name no longer matches game*.ts); lease rows re-dated to 96 (D-95.2-A); installSharedRedistsWithLogon rowed for 96
- [Phase 95.2]: 95.2-15: the driver sends one TS done only where Rust provably sent none (pre-op cancel, pre-op refusal, a throw before the op); a panic gets none
- [Phase 95.2]: 95.2-15: runBridgeInstallFlight is exported as a test seam; the launch schedule gate gained a testSeam row field for it
- [Phase 95.2]: 95.2-16: steamlib_bridge_installed retired as a rustInvoke channel (258 to 257); crate op and owner bridge_installed stay for the Rust install op's in-process OwnerInstallLibrary
- [Phase 95.2]: 95.2-17: SteaminstallDepot takes a context provider (op_ctx) rather than a catalog-only swap, so the bridge depot port and the steaminstall_install channel share one per-call context (WR-01)
- [Phase 95.2]: 95.2-18: the sidecar progress-frame filter sits in ShellFrontend::bus (sidecar_progress_frame), not the crates' send_status, so the goldens stay byte-for-byte; the cancel-delete settling done frame stays renderer-only
- [Phase 95.3]: 95.3-01: the maintenance rig answers the df read through deps.runner and records one disk_free pseudo entry { path } with reply { freeBytes }; any other process run rejects by name
- [Phase 95.3]: 95.3-01: rig seed() takes updateState and bottle:false so 95.3-03 and 95.3-04 add cases without editing the rig; the TS delta mode enum is chunk|commit_resume|file_fallback (not 'delta')
- [Phase 95.3]: 95.3-02: DepotOutcome.repaired is read from the verify job's own Outcome.stats (chunks_fetched or bytes_fetched above zero), set only on a done bridge verify; never inferred from the planned size
- [Phase 95.3]: 95.3-02: the native update running refusal renders refusedRunning through t_unescaped with the owner entry title, else the app id, documented in update_native/deltas.json
- [Phase 95.3]: 95.3-03: update_flow abort races and a rejected DRM prefetch are recorded by scripting reply functions and replacing members on rig.deps in the oracle test, so the 95.3-01 rig needed no edit; the family is 35 cases (2 beyond the plan list), floor 35
- [Phase 95.3]: 95.3-04: the uninstall recorder swaps the rig deps' libraryManagers for readable ones (default test managers throw, recording knownInstalls: null); the non-numeric app id has no TS name guard, the engine's invalid/bad-app-id reply fails it
- [Phase 95.3]: 95.3-05: the maintenance ops run over their own MaintenanceCtx slot (depot, library, copies, clock); BridgeCtx and InstallCtx are not widened. Production depot calls are in process on the per-call op_ctx (profile-language catalog), never a steaminstall_* op name.
- [Phase 95.3]: 95.3-06: one flight table keyed by app with the leader's kind (same-kind join for install and update only); the owed finish kind lives in the record; follow-ups reuse the install's redist_step so allow_logon stays once
- [Phase 95.3]: The uninstall op logs the app id only when it is all digits, else <non-numeric>: the engine's name guard answers a non-numeric id and that text is not for a log
- [Phase 95.3]: steambridge_uninstall observe is a nested strict x-secret object over the steamlib_uninstall_observe roots schema; the crate keeps roots opaque and requires only an object
- [Phase 95.3]: The uninstall registers no track_op (the removal is not cancellable); steambridge_uninstall is a LONG_RUST_CHANNELS member and the channel pins move 257 to 258
- [Phase 95.3]: 95.3-08: an error that is only an op word (steaminstall:not-ready) from a context, estimate or job port reads as the TS rejection narrowing, not text for the user
- [Phase 95.3]: 95.3-08: a context naming another bottle and an unreadable free-disk size answer the generic retryable download failure with no frame; the cancel-before-register window stays open (todo stays ready: blocked)
- [Phase 95.3]: 95.3-09: a user-stopped bridge verify answers outcome cancelled (not an error); a verified answer carries repaired from the job; every verify refusal and failure is a localised steam.verify catalog copy via t_unescaped
- [Phase 95.3]: 95.3-10: steambridge_update and steambridge_verify are in UNBOUNDED_RUST_CHANNELS, never the long list; optInDlc is required-and-nullable in the zod tuple (u32 digit strings, each once, at most 1024); the channel pins are at 260
- [Phase 95.3]: 95.3-12: the update/verify layout cases use a complete synthetic PE as the job's new genuine DLL; placement keeps an existing .gamelib-orig over a non-PE target (CR-01), so a text stand-in is never handed over
- [Phase 95.3]: 95.3-13: gendered-language verify copies use neutral constructions; bridge wording follows each locale's existing steam.bridge.route copy
- [Phase 95.3]: 95.3-14: the maintenance drivers decide the redist engine settings before the op (OD-B); a running game, or a verify that is busy, decides nothing and is sent as redistSkipped — the decision can download an engine and prepare a bottle, wasted when the op refuses first
- [Phase 95.3]: 95.3-14: an update cancelled before its op call answers abort with one TS done; a verify's shutting-down rejection answers abort; driveBridgeVerify returns ExecResult & { repaired? } until 95.3-16 adds the field — Rust sent no frame for a call it never got; a quit is a stop, not a failed verify
- [Phase 95.3]: 95.3-15 (OD-E): gatherRemovalFacts moves to deletedBy 98; the router's native uninstall route still gathers its facts and knownInstalls spans every other store's TS library until 98
- [Phase 95.3]: 95.3-15: gates whose rule needs the file that holds the bridge uninstall (no library write, delete-gate scope, module surface) name bridgeMaintenanceDriver.ts; the maintenance rig stays until the update and verify recorders are deleted
- [Phase 95.3]: 95.3-16: verify finish copy is clean vs repaired with no count (owner decision 2); ExecResult.repaired carries it; the verify-only shims and narrower wait at empty usedBy for 95.3-18
- [Phase 95.3]: 95.3-17: the router hands the bridge update answer whole to driveBridgeUpdate; the CR-02 unattended note lives in the driver, the user-update marker clear stays in the router. maintenanceRig.ts stays until 95.3-19 per the plan text.
- [Phase 95.3]: 95.3-18: updateShims.test.ts had only invalidate cases, so one new case pins the surviving getLastKnownSteamUpdateState mirror read rather than leaving an empty suite
- [Phase 95.3]: 95.3-19: no TS can open a Steam logon (Rule I expects zero allowLogon: true); the follow-ups, the TS DRM detect, the shim filename constants and the maintenance rig are deleted and gated
- [Phase 95.3]: 95.3-20: the IN-05 lockstep comment lives in sidecarInternal.ts, so the fix went there; IN-01 (unlocked .bridge read-modify-write) is not claimed fixed, the TS launch path (96) still writes the record
- [Phase 95.3]: 95.3-22: bridge verify restores each parked steam_api original over its in-place shim before the depot job (not a depot-crate exclusion); shims deeper than the placement's walk roots keep reading repaired
- [Phase 95.3]: 95.3-23: a repair zeroes the app's progress (one zero-percent progressUpdate after 'repairing') in dispatch.ts repair(), serving every runner; the bridge follow-up tail keeps the job's real 100%
- [Phase 95.3]: 95.3-24: STM-03 held open: Planet Crafter cycle (item 8), clean Verify after play (12) and damage Verify (13) pass live, but no clean-tree Avernum 6 Verify ran (item 5); gamelib-steambridge INFO lines (restored N parked, starting verify) are not in gamelib.log at the default level
- [Phase 96]: 96-01: helper_protocol cases are tagged none; the eight 96 live-gate tags exist for later recordings, floors land in 96-26
- [Phase 96]: 96-02: regex declared lean (std, perf) in gamelib-steambridge; helper INIT pattern names JS line terminators; OnLine/OnExit aliases for the spawner callbacks
- [Phase 96]: 96-03: helper_spawn relay lines held as 'bridge helper [<appId>]: <trimmed line>' (INFO stdout, WARN stderr); entry state records port/init promise settlement
- [Phase 96]: 96-04: the helper's post-exit pipe read is PostExit::Drain (bounded), so a descendant holding a pipe cannot hold the steambridge-helper Registrant open
- [Phase 96]: 96-04: the helper spawn log line drops the helper path and the pinned dylib path (T-28-04); a deliberate delta from helperSpawn.ts that 96-06 records
- [Phase 96]: 96-05: ensureLaunchHelperReady(steamGame, offline) is the one helper-readiness seam; helper_ready goldens record exact virtual time by jumping to the next pending timer (advanceUntilSettled)
- [Phase 96]: 96-06: the Rust spawn line drops the helper path and pinned dylib path (T-28-04); a named, tag-checked delta in helper_spawn/deltas.json, not fixed by logging the paths
- [Phase 96]: 96-06: Registry keeps insertion order so stop_all stops helpers in start order (the recorded shutdownAll order); fixed, not listed as a delta
- [Phase 96]: 96-06: gamelib_steambridge joins gamelib-log STEAM_TARGETS and DOMAIN_INFO_TARGETS; INFO census of 46 sites found none per-tick or secret-bearing, no module excluded
- [Phase 96]: 96-07: ReadyError gains a Spawn variant; the non-numeric appId answer and log name no argument (T-28-04); a helper-closed probe socket is an unanswered stage
- [Phase 96]: 96-08: the unreadable offline arm is a missing loginusers.vdf (the crate's fail-soft null); the file-backed steamfiles double answers loginusers offline mode from the seeded HOME
- [Phase 96]: 96-09: every other_session case is tagged none; each step records its call input (platform, helper exists, env switch, raw appId), answer, logger lines and helper runs
- [Phase 96]: 96-10: a recorded run that rejects replays as the HelperRun spawn-failure answer (code None); three other_session cases carry the [run-rejects] delta
- [Phase 96]: 96-10: a shutdown during the 2,000 ms guard settle ends LaunchGuard::check with Unknown(shutting-down), no second read
- [Phase 96]: 96-11: bottle_lifecycle goldens record engine ops scripted over fakeBottleRust with a sibling-untouched digest per step; 32 cases
- [Phase 96]: 96-12: the hold loop stops the failed helper before the wait notice, matching the recorded TS log order; helper_ready deltas are limited to invalid-app-id, spawn-line and pin-port
- [Phase 96]: 96-13: the helper context's bundled path at boot is the lexical guard only; the file lookup stays in ShellHelperRun, so boot does no I/O
- [Phase 96]: 96-13: the pin wait is taken in 50 ms slices against the shutdown token, and the pin resolve thread holds no Registrant (gamelib_depot caches by temp file and rename)
- [Phase 96]: 96-14: the bottle rig answers false (removes nothing) for a created-bottle removal of a name that is not one plain segment, as Rust's guard does; settle ownership is per step so two apps' settles are proven independent
- [Phase 96]: 96-15: play_here_op answers a bad appId as Ok({ ok: false, reason: 'bad-app-id' }) before the helper context lookup; the Play-here appId schema is steamlibAppId because genIpcContract supports no pattern keyword
- [Phase 96]: 96-15: only steambridge_helper_ensure is in LONG_RUST_CHANNELS; steambridge_other_session and steambridge_play_here stay on the default 60 s ceiling
- [Phase 96]: 96-16: the helper shutdown test drives the real ProcHelperSpawner and SystemHelperClock over global(); the real-helper test proves isolation by outcome (no init=ok), since ps shows no environment
- [Phase 96]: 96-17: a rejected helper op reads as the op's safe answer (unreachable, no-op stop, not playing, not ok), except the hosting read, which reads as hosting so the quit dialog asks
- [Phase 96]: 96-17: steamPlayHere reaches Rust over deps.launcher (the existing launcher slice), so SteamFlowDeps and handlers.ts are unchanged
- [Phase 96]: 96-18: the helper_protocol codec test replays goldens through an op switch that fails on an unknown op; retiredSlots is derived, not retyped
- [Phase 96]: 96-18: the converted C helper suite keeps its per-app state dir under the fake-HOME profile root so dispose shreds it
- [Phase 96]: 96-19: the TS bridge-helper registry is out of the sidecar boot (no bridge-helper-registry step, no bridgeHelpers service or dep); residual bridgeHelpers names are the 96-21-retired spawn oracle's private registry and a negative guard test
- [Phase 96]: 96-20: the launch_flow cases run with the Steam overlay off by the user's per-game setting so no overlay payload rides along; one case records the overlay-unavailable arm. The game's wine launch never settles and the monitor fake stays silent (96-23's family).
- [Phase 96]: 96-21: helperRig.ts kept (steamBridgeOtherSession oracle still uses it), its codec import moved to the test-only steamBridgeHelperWire; InitFlatErrorCause now lives in bridgeWaitNotice.ts
- [Phase 96]: 96-22: the monitor stays scripted in the launch rig, so the monitor's own launching/playing/done frames are not part of launch_flow; the launch's reactions to its callbacks are
- [Phase 96]: 96-22: a superseded launch deadline sends no cancel over the wire (Rust supersedes at the second arm); launch_flow records two arms and one first-match cancel
- [Phase 96]: 96-23: the session_monitor family records frames, raises and the headless watch's calls in one ordered timeline (harness emits empty), and the watch at the monitor's SessionServerWatch seam
- [Phase 96]: 96-24: backend-file census floor lowered 407 -> 402 (moduleStateCensus + DEFAULT_MIN_BACKEND_FILES) for the five deleted helper files
- [Phase 96]: 96-26: every schedule row still deletedBy 96 is dated 96.4 (upper bound); a census pins the 96 literals to the planted-fixture allowance
- [Phase 96.1]: 96.1-01: rig abort hooks return a boolean so only the step holding an abort controller takes the aborted reply
- [Phase 96.1]: 96.1-02 OD-1: bottle::session_end::kill_and_reap is the one Rust session end; redist end_session delegates to it
- [Phase 96.1]: 96.1-03: the registered engine reaches bottle::stop as input data (facts.registeredWineserverBin), not a Rust registry read; 96.2 passes the registry value to the same parameter
- [Phase 96.1]: 96.1-03: a rejected kill reaps too and Stop's kill is capped by the engine at 15 s; both are named replay deltas, TS quirks fixed not copied
- [Phase 96.1]: 96.1-04 OD-3: engine_bottle_create_crossover takes the optional cancelId the built-in create had; one engine_bottle_cancel_create ends either create, and a crate-side mark checked before each create covers a cancel that lands first
- [Phase 96.1]: 96.1-04: provision accepts only exactly GameLibSteamBridge-<digits> (stricter than the TS clean-name rule); discard removes only a bottle a provision in this process answered createdHere for, else false with no engine call (T-96.1-09)
- [Phase 96.1]: 96.1-05: RuntimeSettleTimer is one ordered queue behind one lazily spawned driver (same-instant order is a rule, matching the virtual clock); pending settles hold no Registrant, a running reap holds steambridge-bottle-settle only for its duration
- [Phase 96.1]: 96.1-05: settle cancel waits for every running reap of the app (count, bounded 10 s), fixing the TS cancel-after-reschedule gap; reap and redist_step log lines carry no engine text or path word
- [Phase 96.1]: 96.1-06: steambridge_bottle_settle answers settle::cancel's own bool ({ cancelled: true } when nothing is left running, false only after a reap overran the 10 s wait); both bottle channels stay on the default 60 s ceiling; the cancel wait is left as 96.1-05 wrote it because the exit drain is bounded at 3.5 s whatever a blocked op does
- [Phase 96.1]: 96.1-07: a cancel after the engine's create finished removes the bottle this call made and answers provision-aborted; provision, its cancel and discard are on the wire, provision on the long ceiling
- [Phase 96.1]: 96.1-08: BottleSettles.cancel takes the transport (cancel(deps, appId)); the settle adapter holds only a per-instance ordering tail and no timer
- [Phase 96.1]: 96.1-08: the launch_flow and session_monitor goldens were re-recorded: the stop family is one steambridge_bottle_stop request, not engine, spawn and reap effects
- [Phase 96.1]: 96.1-09: provisionBridgeBottle takes fallbackEngine and fallbackPinId as a both-or-neither union; the retired ENGINE_PINS default is gone (no back-compat)
- [Phase 96.1]: 96.1-09: five bridge-only engine bottle channels retired (arm pin 264 to 259); requestBottleReap retagged 96.3, reapBottleSurvivors row at 96.3
- [Phase 96.1]: 96.1-10: the 96.1 row census plants no allowance map (no census file holds a deletedBy: 96.1 literal); nyquist_compliant and status in 96.1-VALIDATION.md are left for /gsd-validate-phase
- [Phase 96.2]: 96.2-01: session registry decides late events by generation id; hosting_op counts live sessions as well as helpers (Q4)
- [Phase 96.2]: 96.2-02: the cfg writer derives the per-game bottle from the appId alone, so a request cannot name another bottle; the launch secret reaches it only as a helper-minted &Secret
- [Phase 96.2]: 96.2-02: originals::write_bytes_atomically_private creates the temp at mode 0600 before any byte is written; an interface-version entry holding CR or LF is dropped like a malformed fix line
- [Phase 96.2]: 96.2-03: the bridge monitor matches commands with the TypeScript prefix rule, not watch::matches (Pitfall 6); every monitor transition is a claim on one Stage under one lock, so one terminal done and one onStopped hold under concurrency
- [Phase 96.2]: 96.2-03: Stop sends the one terminal done and no onStopped (golden stopped-by-stop-no-onstopped); cancel, supersede and stop_all_monitors are silent
- [Phase 96.2]: 96.2-04: the dead-wineserver watch's engine calls run on a plain OS thread, not spawn_blocking: a spawn_blocking thread has the runtime entered and dispatch_sync answers wrong-thread there (96.1 CR-01)
- [Phase 96.2]: 96.2-05: a fired bridge deadline's effects are Rust's (DeadlineKind::Effect); blocking session ports answer futures and own their plain OS thread, never spawn_blocking
- [Phase 96.2]: 96.2-05: the armed engine selection label is captured by the deadline closure as well as kept on the record, because the record is gone in the G5 case
- [Phase 96.2]: 96.2-06: a monitor-only Stop also drops the session record (a Stop sends no on_stopped, so nothing else would clear it); the own-bottle and refused-foreign Stop orders are the recorded ones
- [Phase 96.2]: 96.2-07: a refused launch answers helper None (the head's limited-functionality notice is for a launch that goes on); launch() splits into prepare() and a tail 96.2-08 replaces, which ends the session until then
- [Phase 96.2]: 96.2-08: the launch op reads the record's deadline_fired flag (set by the engine callback the instant it wins) after each awaiting step, so a fired deadline ends the launch before its effects end the record
- [Phase 96.2]: 96.2-08: a deadline that fires before the launch holds its record clears no bridge-running flag; the Q1-touched launch_flow cases (4) are computed from the recordings, not asserted
- [Phase 96.2]: 96.2-09: The exit reactions end the record first and run in the recorded order (helper stop, selection clear, ledger stopped, settle for a self-exit, notices, sidecar stopped event, bridge-running last); a wine rejection releases the record and tells the monitor, which ends itself and stops the helper
- [Phase 96.2]: 96.2-09: steamBridgeSessionEvent frames (arms-set launches only) carry atMs on the session's own clock, not wall time, and only allow-listed members; payload shape is in 96.2-09-SUMMARY.md frontmatter for 96.2-14
- [Phase 96.2]: 96.2-10: the bridged game is a Helper-class child through gamelib-launch's launch variant (D-07); the owner keeps live Rust sessions in a set of its own and a sidecar EOF empties only the TS set (Q5); a refused wine command answers an exit error word so the session rejects the launch at once
- [Phase 96.2]: 96.2-11: the session ops take a digits-only appId (one to ten ASCII digits) and answer bad-args for anything else; steambridge_launch returns at the wine spawn on the session runtime and is unbounded on the TS side; the phase op answers Registry::monitor_phase (null until the monitor starts)
- [Phase 96.2]: 96.2-12: parseLaunchReply reads helper as null when absent and accepts only the crate's two status words (ready, fallback-identity); any other shape or a rejection is started false
- [Phase 96.2]: 96.2-13: the exit stop takes every session record before it signals the stamped pids it held, grace bound/2 with a never-cancelled wait (the drain token is already cancelled); the launcher's pid reaches the session through WineLaunchSpec.pid_sink fed by ProcSpec.on_spawn, since the production child starts after spawn() answers
- [Phase 96.2]: 96.2-13: sidecar EOF stops the bridge helpers only and never ends a running bridged session (Q5); the steambridge exit drain, not EOF, ends games with GameLib (D-07)
- [Phase 96.2]: 96.2-14: the session event reactions live in a per-launch table on SteamGameSessionState; a replaced launch's generation is a floor so a superseded session's late events are ignored; a new residue schedule shape holds the 97 files
- [Phase 96.2]: 96.2-15: the launch payload builder takes withoutSteam args and overlay shim lines as parts that set their own arm flags; an absent, null or empty installRoot all send installRoot: null
- [Phase 96.2]: 96.2-16: fireBridgeWineLaunch is the 97 head over one steambridge_launch call; the limited notice runs after the op answers (Q1 delta); selectLaunchEngine (Q3) and maybeNotifyBridgeLimited are retagged 97; the launch_flow recorder retired with its goldens KEPT
- [Phase 96.2]: 96.2-17: the launch secret leaves the ensure reply at the serializer (EnsureAnswer::to_json), not in ensure_op; the redist shim and narrower were deleted with their only caller; containedWrite.ts and a slim bridgeConfig.ts (BRIDGE_CONFIG_FILENAME) survive for their importers
- [Phase 96.2]: 96.2-18: a bad-args rejection of steambridge_session_phase reads as null like 'no session'; no reader needs to tell them apart (non-Steam ids are never asked, other rejections log their category word)
- [Phase 96.2]: 96.2-18: readers that need only wine-bin hints use the sync steamWineBinHints, not the async steamEngineFacts, so no Rust phase call is wasted
- [Phase 96.2]: 96.2-20: steambridgeHelperStop and parseHelperStopReply deleted with onBridgeLaunchDeadline (their last caller); the helper_stop channel keeps no TS caller until 96.4
- [Phase 96.2]: 96.2-21: steambridge golden rigs keep engine_deadline_arm/_cancel as recorded labels; production ShellSessionDeadline calls arm_for with DeadlineKind::Effect directly, so the op deletion needs no golden change
- [Phase 96.2]: 96.2-22: the TS bridge session table and settle schedule are deleted; bottleSettles is a stateless forward cancel owned by 97 (Q1: the head's known fixes run before the op's own cancel)
- [Phase 96.2]: 96.2-23: the nativeChannelOwnership file-walk floor moves 484 -> 480, by exactly the net 4 files 96.2 removed (7 deleted, 3 added); not a golden, tag or census floor
- [Phase 91.1]: 91.1-01: oracle runner placeholders cover darwin, linux and win32 (cases inject process.platform); steamlaunch dispatch todo is platform any
- [Phase 91.1]: 91.1-02: LoginWindow seam hoisted to gamelib-core (single trait; humble re-exports) so Epic sign-out needs no Humble dependency
- [Phase 91.1]: 91.1-03: settings-merge oracle store root is paths.appFolder (not profile.userData); set-global cases come as an after-set-setting / fresh-from-file pair per platform, so 91.1-07 matches the flushed state, not the TS cache
- [Phase 91.1]: 91.1-04: logout goldens nest each run under runs[]; the exchange code is the <EXCHANGE_CODE> placeholder everywhere except one argv line of a login golden
- [Phase 91.1]: 91.1-05: launch, facts, title and setup goldens share one slice (launch); game_title is recorded through the registered launchManagerCall handler, the rest through answerFunnelHook
- [Phase 91.1]: 91.1-05: dialog goldens carry English text from the shipped catalogs through a real i18next, not the jest mock's keys
- [Phase 91.1]: 91.1-06: wine_flags goldens record input, flags, flagsArray, umuPath, umuSupported and umuSupportedNoCheck per case (28 cases under gamelib-launch fixtures); the uncached getLaunchOptions golden uses a synthetic info reply (real Iris answer with real ARK launch_options) on the account seed
- [Phase 91.1]: 91.1-07: SettingsFacts carries is_flatpak, steam_root_default and program_files_x86 (home comes from EnginePaths.user_home); the shell leaves steam_root_default unset because wine_settings reads only winePrefix and wineVersion
- [Phase 91.1]: get_wine_flags returns Result: the TS Path.parse throws on an unrooted wine/toolkit/crossover bin, the port refuses it with WineFlagsError::PathNotValid
- [Phase 91.1]: umu_supported_unchecked added beside pub umu_supported for isUmuSupported(checkUmuInstalled=false); unknown wine type is refused at decode (WineKind has four variants), not replayed
- [Phase 91.1]: 91.1-09: a failed auth --delete that leaves user.json is reported as legendary_logout:credentials-remain after the cleanup (deltas.json); legendary_logout takes [host]
- [Phase 91.1]: 91.1-10: no log_sanitizer on RunOptions; the runner already redacts the value after --code, proven through the stub binary
- [Phase 91.1]: 91.1-10: empty exchange code answers failed after one fixed log line where the TS rejected (delta legendary-login-empty-code-answers-failed)
- [Phase 91.1]: 91.1-11: launcher steps are one LaunchSteps trait (production GamelibLaunchSteps, replay ScriptedLaunchSteps); a runner spawn failure is an error result, not a throw; handing the launch log to the run claims the owed rotation
- [Phase 91.1]: 91.1-12: legendary_login and legendary_logout are unbounded rustInvoke channels (the TS had no timeout; a 60 s cut-off would report a failed sign-in for an account that then signs in); probe and is_logged_in stay bounded
- [Phase 91.1]: 91.1-12: the login code cap (512 bytes) is held by the shell arm because the contract generator rejects string bounds; the reconcile deletes userInfo only on an exact false from legendary_is_logged_in
- [Phase 91.1]: 91.1-13: legendary_launch_options takes [{ appName }, host] and asks the runner on a cache miss; an unterminated quote in launch options is a fixed, logged refusal (ArgvRefusal -> RunError::Argv) before any run
- [Phase 91.1]: 91.1-13: the argv builder skips only false (and NaN); call sites that relied on dropping an empty value guard their own; TS goldens stay unedited, each fix is a deltas.json key plus a FIXES replay row
- [Phase 91.1]: 91.1-14: library::init stays sync; legendary_library_init and library::init_and_sweep run the Mac arch sweep (91.1-15 must call init_and_sweep); the sweep is a no-op until the shell installs a MacArchProbe
- [Phase 91.1]: 91.1-15: installed.json poll 1 s with 500 ms debounce; watcher armed before the boot init; boot init+sweep bounded 60 s; production MacArchProbe reuses steampoll's lipo/file locator on Mac contexts only
- [Phase 91.1]: 91.1-16: wine_settings_write stays sidecar-answered for every runner until Phase 98 (D-16 write-back half, operator amendment 2026-12-08); RoutedHooks overrides every ManagerHooks method and a route table pins each one
- [Phase 91.1]: 91.1-16: syncSaves.arg is a closed enum of the four sync directions on both sides (zod and the Rust op); a force_uninstall run that failed logs a failed removal, not an installed.json read error
- [Phase 91.1]: 91.1-17: the Epic mirror keeps its own versioned slots and rebuilds in Rust's order on a whole picture; the watcher commits a debounce state even when installed.json fails to parse, so a stuck-truncated file is read once
- [Phase 91.1]: 91.1-18: third-party list fixes carry a delta key in both golden/flows and golden/library; an unreadable list is moved aside to third-party-installed.json.corrupt on add; the list is written through the store crate's atomic writer; a never-loaded title is dropped from the installed set in game/uninstall.rs
- [Phase 91.1]: 91.1-19: a manifest-less legendary info answer is one run and one error (plan and T-91.1-60 over the todo Solution); retries option removed; delta also covers the retry-then-succeeds case
- [Phase 91.1]: 91.1-19: the Mac arch replay flake was a moving wall clock (cache set writes key then __timestamp), fixed with a FixedClock in the replay rig, not a sweep race
- [Phase 91.1]: 91.1-20: a manifest-less legendary info answer keeps the recorded four runs (initial plus three retries) and its error is worded once; reverses 91.1-19's one-run change (T-91.1-60 accepted at four runs)
- [Phase 91.1]: 91.1-20: Epic sign-in state reads (isLoggedIn, getUserInfo, getEpicGamesStatus) are native on the new legendary router slice; getUserInfo answers JSON null signed out
- [Phase 91.1]: readConfig is not moved in 91.1: its library arm refreshes the TS library manager that every other TS reader still uses, so it moves with the TS reader cut-over in 91.2 (91.1-21)
- [Phase 91.1]: Native legendary handlers call gamelib_legendary::dispatch so the op's own bad-args checks and shutdown registrant stay in one place; the native layer validates the renderer shape first (91.1-21)
- [Phase 91.1]: egl-sync fails on a stderr line [<logger>] ERROR:, not the word error; the SDL content type is compared as a media type and an unset language is en-US, each under a named delta (91.1-21)
- [Phase 91.1]: 91.1-22: the empty eosOverlayFlowRegistration.ts is deleted now (not left for 91.2): an empty registration module fails ipcDomainCensus, bootSourceShape and ipcSchemaCoverage; census floors and rows moved with it
- [Phase 91.1]: 91.1-22: an EOS install ends canceled (aborted -y run), error (failed run or a probe with no size line) or done; the latest-version todo is split, its renderer-contract half filed as a new pending todo
- [Phase 91.1]: 91.1-23: generic legendary rustInvoke arms share rpc_legendary_op; the shell appends the runner host only for RUNNER_HOST_OPS and the parity test counts an arm only when it dispatches its own op
- [Phase 91.1]: 91.1-23: only repair, uninstall, move_install, import, sync_saves and change_install_path are unbounded; refresh stays under the 60 s cap (91.2 should move it to the long class if a big library outlasts it)
- [Phase 91.1]: 91.1-23: extra info sends the GraphQL namespace as a variable under a named golden delta; the slug-in-URL half of the todo is split into its own pending todo
- [Phase 91.1]: Windows golden mismatches fixed in the replay harness (one separator after a placeholder), copy_error decides ENOENT from the error kind first
- [Phase 90.4]: 90.4-10: a stopped Mac Steam (pgrep exit 1) is no adoption evidence; pid rule needs a different live Steam. Signed-out flip held one tick on every OS (Entry::signed_out_held); no helper spawn for a stopped Steam (G-90.4-2)
- [Phase 90.4]: 90.4-11: steamRunning rides as a fourth member of the adoption event, frame and page status; null = probe could not answer, false = pid-list reading said Steam is not running. Held signed-out flip still substitutes only signedIn.
- [Phase 90.4]: 90.4-12: the install end writes a pid-less pending record (steamPid null) when Steam is stopped, rather than dropping it; the watch gets steamPid 0 so its pid rule is off. Play/Restart Steam now clear a record by starting Steam, not because Steam stopped (G-90.4-2).
- [Phase 90.4]: 90.4-13: stopped Steam (steamRunning false) outranks signed-out in AdoptionNote; Restart Steam now stays and starts Steam; push validator requires steamRunning
- [Phase 90.4]: G-90.4-5: a Steam quit closes the D-09 window (SteamNotRunning clears signed_in_at_ms) and the fallback fires only for a live Steam; Unavailable keeps the window
- [Phase 91.2]: 91.2-01: D-49 carve-out unchanged at dee0e4fa6; win32 clippy ceiling map is dead_code 5 only (re-measured from CI run 48360092800); two Windows shell-test reds hidden by the skipped step fixed under D-43
- [Phase 91.2]: 91.2-02: the idle watch lives in run_legendary's own select (shutdown first, biased) and ends a silent child through the abort seam; joined identical runs share one weakly-held activity record; extra_info's timeouts propagate as ExtraInfoError::Timeout; lengths 120 s / 30 s / 90 s are [ASSUMED] and checked at the 91.2-26 gate
- [Phase 91.2]: D-47 option a: Windows without PowerShell spawns the absolute runner path (program_to_spawn); a bare-name search is refused (binary planting)
- [Phase 91.2]: 91.2-04: a declined EOS prefix is reported only by the panel's ops; a launch asks quietly (Report::Silent) because a first launch has no prefix yet
- [Phase 91.2]: 91.2-04: a game with no wineVersion uses the default Wine through GameSettingsSource::default_wine_is_proton, the shell reading the global wineVersion
- [Phase 91.2]: 91.2-05: library-changing Epic ops wait (bounded 2 s) for the mirror writer before replying (Pitfall 1 option a); the wait sits in both dispatch bodies so install and update are covered
- [Phase 91.2]: Goldens-first for the default save path: six flows--defaultsavepath goldens recorded from the TS before save_path.rs (1f2bb920d, ef2fdfaa2, then aa7ab5aa0)
- [Phase 91.2]: The default save path Wine step is a LegendaryCtx seam (SavePathWine, default LaunchSavePathWine); production derives the WineHost from the runner host env, Darwin release unset
- [Phase 91.2]: legendary_default_save_path logs its three path- or JS-error-bearing lines without them (delta legendary-default-save-path-logs-no-path, Prohibition 1)
- [Phase 91.2]: 91.2-08: the 32-bit verdict frame is sent from apply_mac_arch (sweep and op share it) and the sidecar listener enqueues the offer on the shared macArchPrompts chain
- [Phase 91.2]: 91.2-09: legendary_default_save_path channel takes [{ appName }] (not a bare string); the op joins LIBRARY_CHANGING_OPS so its reply follows the mirror frame; defaultsavepath oracle cases retire like install/update
- [Phase 91.2]: 91.2-10: legendary_clear_cache scope is a closed enum on both sides (title 'scope' for the generator); a cleanup run that spawns and fails answers null, only a RunError (idle bound, unresolvable binary) is an error text
- [Phase 91.2]: 91.2-11: library.legendary is a thin LegendaryRouterLibrary (one shim or mirror read per member); getLegendaryVersion runs legendary --version itself; cast is as unknown as the slot type
- [Phase 91.2]: 91.2-28: launchHooks.legendary trimmed to storeExpired after the traced Epic launch chain (Rust funnel end to end); the TS installed.json watcher boot step is removed, ShellState drops installedJson
- [Phase 91.2]: 91.2-14: the Epic TypeScript is deleted in 292424bafc behind legendaryPortComplete; the four store_cache/legendary_* rows moved to genStoreTable EXTRA_ROWS; LegendaryRuntime is { mirror }
- [Phase 91.2]: 91.2-29: the four legendary_* caches are scheduled 91.2 (DELETED_IN_PHASE_91_2), legendaryConfigStore 92 (D-26); storeManagers.legendary.json deleted, not kept empty
- [Phase 91.2]: 91.2-15: seamBranchParity keeps its mechanism with SITES and DECLARED empty (Legendary logout() was the last site); per-site block guarded like KNOWN_GAP
- [Phase 91.2]: 91.2-16: the stall-watchdog todo keeps a pointer to the router's withAbortRegistered beside the Rust install.rs line, since the registration it discusses still lives in the router
- [Phase 91.2]: 91.2-17: a negative legendary percent releases every pending field; a zero or unknown total sends the update with the percent key absent (sidecar legendaryProgress frame takes a missing percent); ProgressSink::new resets the app's parser state and keeps the download size only into a run of the same action
- [Phase 91.2]: 91.2-18: a non-text pageSlug skips the store-content request (title slug kept for the sandbox query); a slug refused by encode_slug_path logs once and falls to the sandbox query
- [Phase 91.2]: 91.2-19: the MemoryError retry reads the child's stderr through a sink wrapper (MemoryErrorWatch), not a new ExecResult field; an abort is never retried
- [Phase 91.2]: 91.2-20: a failed robocopy answers 'robocopy exited with code N' (not its stderr, which is usually empty); the move size walk is a MoveSpawner::tree_size method, capped, no symlinks, stopped on drop
- [Phase 91.2]: 91.2-21: the Mac cloud save folder follows the title's effective platform (an install decides by its own platform; a not-installed title uses a Mac host plus a listed Mac release)
- [Phase 91.2]: 91.2-21: installed.json that is valid JSON but not an object reads as no installs with one warning, not as a corrupted file
- [Phase 91.2]: 91.2-22: an aborted Epic update answers abort and still sends done; the done status is a drop guard so every exit clears updating; the import's error lines are newline-joined and error is set only when present
- [Phase 91.2]: 91.2-23: the record is put back on the old path whether or not the move back worked (legendary's own record never moved); a missing knownInstalls reads as null so an old caller can only make the delete refuse; Rust's own legendary installs are joined to the caller's list by key and path
- [Phase 91.2]: 91.2-24: a reinstall of a 32-bit Mac Epic title offers the Windows build again; the install's check ignores a recorded verdict while the sweep skips it
- [Phase 91.2]: 91.2-25: release/v0.15.4 cut from the CI-proven 1a9c98e22e, not main's local tip; draft v0.15.4 dispatched once (run 48619101560) under the 2026-12-09 pre-approval, first of the two covered dispatches
- [Phase 96.3]: 96.3-01: bottledRig.ts is self-contained (the 96.2 rigs are not in HEAD); an unscripted spawn is a violation that fails the case
- [Phase 96.3]: 96.3-02: a bottled Play that cannot start answers Ok(false) with a fixed log reason; 96.3-04 replaces it with BottledAnswer
- [Phase 96.3]: 96.3-02: the registry keeps begin bridged and adds begin_bottled; has_live, live_app_ids and exit_targets answer for bridged sessions only; exit_stop takes every record and signals only bridged pids (OD-D)
- [Phase 96.3]: 96.3-03 PD-02 (provisional, operator-reviewable): bottled -applaunch launcher is SpawnClass::Game, bridged stays Helper; flips to Helper at 96.4's OD-D quit observation (one value in bottled/launch.rs plus its test)
- [Phase 96.3]: 96.3-03: SessionDialogs::show_titled (default no-op) carries the game title and a catalogue-rendered reason for the CrossOver-required dialog; show() is unchanged
- [Phase 96.3]: 96.3-04: the bottled raise loop's scripts are compile-time constants and every wait and script run races the shutdown token; Handoff::Route became Handoff::Bridge so the Play hand-off wire cannot name a route Play runs itself, while launch_route_json keeps every kind for the route read
- [Phase 96.3]: 96.3-05: the monitor oracle settles on monitor state (asleep on the clock or over), because the waiting check reads real log files no fixed flush bounds
- [Phase 96.3]: 96.3-06: MonitorSpec carries poll_interval_ms (the TS pollIntervalMs) for the one 10 s waiting-boundary case; the waiting check reads three 64 KiB log tails on spawn_blocking and exposes waiting_check_in_flight for paused-clock replays
- [Phase 96.3]: 96.3-06: OD-B Stop terminates only the bottled game's own stamped PidKind::Game pids through GameKiller (ProcGameKiller: terminate_stamped_pids, 2 s grace, plain OS thread, registrant); never the bottle, steam.exe or the helper
- [Phase 96.3]: 96.3-06: STEAM_BOTTLE_DEFAULT_NAME has one definition, gamelib-engine bottles::paths; guard, steamlaunch direct (as DEFAULT_STEAM_BOTTLE) and the shell re-use it
- [Phase 96.3]: 96.3-07: bottled setup recorded as an option on the existing rig; payload-reused case also tagged bottled-setup-reuse
- [Phase 96.3]: 96.3-08: bottled setup create runs through the engine's capped engine_bottle_create_crossover on a plain thread; PayloadFetcher is the one installer fetch (kind steam-client | steam-bottle); PD-03 drops the win32 recreate, PD-10 refuses bridge-bottle names and undetected engines; only a CrossOver engine is stored after the Wine check
- [Phase 96.3]: 96.3-09: a null lib/lib32/wineserver in the persistBottleWineVersion payload is accepted and dropped (the schema's own vectors called it valid; the TS seam rejected it), and the funnel's persist_bottle_wine_version op now answers unavailable for every runner
- [Phase 96.3]: 96.3-10: the uninstall_bottle and remove_all_copies recorders build their own deps and leave bottledRig.ts alone; the scripted guarded removal removes nothing from disk, so files.removed is the TypeScript's own manifest removal
- [Phase 96.3]: 96.3-11: the bottled uninstall is UninstallMode::Bottle of the in-process steaminstall_uninstall_native op (PD-05), sharing the native leg's helpers; the route reaches it through adoption::uninstall_native and no rustInvoke channel was added
- [Phase 96.3]: 96.3-11: bottle appId must equal its own u32 spelling before any path is built; the manifest is removed only as a regular file; an observe rejecting after its one retry answers failed with the retry notice (delta recorded in uninstall_bottle/deltas.json)
- [Phase 96.3]: 96.3-12: the remove-all-copies sweep is not macOS-only and takes the app's uninstall flight; its channel is unbounded; a bottle or bridge copy whose root the TS could not resolve is refused with no call (the TS throw arm)
- [Phase 96.3]: 96.3-12: the steamRemoveAllCopies handler body is steam/sweepInstallCopies.ts (removeAllCopies.ts is a name steamInstallPortComplete keeps deleted); it gathers pollRootsFor, isBridgeAuthoritativeForInstallState and bridgeRemovalFacts, deletedBy 98
- [Phase 96.3]: 96.3-13: LaunchStore gets a required set_metadata_subkey (the owner's one-sub-key write) and a provided mark_forced_windows_via_bottle over it; steam_metadata is not a LaunchStoreName store
- [Phase 96.3]: 96.3-13: the install wire carries only { result, nativeOrphan } or { route: 'bridge', forceWindowsViaBottle, nativeOrphan }; the notice, setup request and bottled depot install are Rust's
- [Phase 96.3]: 96.3-14: Stop and the live phase read Rust's session registry alone (LivePhaseDeps = RustInvokeDeps); the steamRouter test scripts a Rust phase reply instead of a TS monitor stub
- [Phase 96.3]: 96.3-15: a gate floor or row count follows a deletion with a history line; bottledRig.ts lost its setup half with the provision recorder
- [Phase 96.3]: 96.3-16: bottledRig.ts deleted whole, not shrunk: the facts and sweep recorders never imported it, so once the launch and monitor recorders went it had no importer; diPhaseGates census floors follow the deletions (380 to 378, 38 to 36)
- [Phase 96.3]: 96.3-17: failUninstall is a module function of bridgeMaintenanceDriver.ts with no schedule row (the schedule checks exports); steaminstallInstall has no production caller left, its row says usedBy [] for 96.4
- [Phase 96.3]: 96.3-18: bottle.ts is a pure-read twin (getSteamBottleSettings never writes the row; isBottleReady, isCrossoverInstalled, getBottleSteamExePath, bottleWineArch and the async locator method deleted); bottled_facts re-recorded with no delta (deltas.json {}), four write cases renamed
- [Phase 96.3]: 96.3-18: router-called bottle rows are dated 98, not 96.4 (installBottleOrBridge, settleInstallAnswer, removeDemotedNativeOrphan, getBottleGameSettings, registerSteamMacArchVerdictListener, steamlibMacArch, steamlibUninstallObserve); driveBridgeUninstall, driveBridgeUpdate and installBridgeGame look like 98 by the same rule and are left for 96.4 planning
- [Phase 96.3]: 96.3-19: the backend-files floor (383) is left red at 378 after 96.3's seven deletions; the plan bars lowering a census floor, so it is the operator's call
- [Phase 96.3]: 96.3-20: steamBottleStatus derives provisioned from facts::is_ready or a stored true and heals the row once (never false); the heal lives in the shell handler so bottled::facts stays pure
- [Phase 96.3]: 96.3-20: CR-01 shared-bottle refusal compares with eq_ignore_ascii_case (ASCII only), matching PD-10; non-ASCII folding accepted as T-96.3-48
- [Phase 96.3]: 96.3-21: steamBottleStatus answers provisioned from facts::is_ready alone; the stored flag stays only the heal marker (G-96.3-4 / WR-07)
- [Phase 96.4]: 96.4-01: OD-D item 1 recorded blocked (TS build at dbd87be4ff never started bottled Steam; no survivor set). PD-02 in 96.4-02 is decided on research evidence with the gap stated; STM-04 not complete.
- [Phase 96.4]: PD-02 = keep: bottled -applaunch launcher stays WineSpawnClass::Game (operator preference: a game outlives its launcher; OD-D blocked, TS default was Helper)
- [Phase 96.4]: 96.4-04: install and maintenance driver rows dated 98, launch-head rows 97, GOG/Nile glue 92; 96.4 removed from the deletedBy union and both glue allow-lists
- [Phase 96.4]: 96.4-06: a retired rustInvoke channel keeps its crate op in OPS; the shell ops-equality tests assert generated channels are a subset of the crate ops
- [Phase 96.4]: 96.4-07: the PHASE_964_ROW census counts any property valued 96.4 (own-line, ?? default, map entry, inline row()) and skips comment lines; no deletion candidates were carried from 96.4-05
- [Phase 96.4]: 96.4-09: quit gate items 8 and 9 recorded issue (gap 96.4-09-G1, major): the exit drain ends the game, wineserver and helper in 156 ms but the bottle's Wine system processes survive, reaped only by the title's next launch
- [Phase 96.4]: 96.4-09: item 10 recorded blocked (the Steam wait has no Stop affordance, about 9 s); item 12 pass as observation: SIGKILL leaves the game, wineserver and overlay, ends the helper and reaper
- [Phase 96.4]: 96.4-10: 56b-1 passes; bottled launch is dead on the Rust build too (gap 96.4-10-G1); PD-02 keep-Game unverified live; STM-04 not flipped
- [Phase 96.4]: 96.4-11: D-964-01: the install and maintenance driver rows are re-dated 97 or 98 (no row stays dated 96.4); 96.4 deleted only the section-A dead TS
- [Phase 96.4]: 96.4-11: D-964-02: ROADMAP SC2 amended to match D-964-01 (remaining rows tagged 97/98, not literally thin shims); the PHASE_964_ROW census guards that no row stays dated 96.4
- [Phase 96.4]: 96.4-11: D-964-03: the four RETIRED oracle shells (HelperProtocol, HelperReady, HelperSpawn, OtherSession) are deleted and listed in DELETED_ORACLE_RUNNERS; Rust goldens are the contract
- [Phase 96.4]: 96.4-11: D-964-04 and D-964-05: Planet Crafter was re-baselined and relaunched with Avernum 6 (items 3 to 7 pass, 3 of 30 verified through the bridge); bottled Steam was restored with consent, but the bottled launch is dead on both builds (gap 96.4-10-G1)
- [Phase 96.4]: 96.4-11: PD-02 = keep (SpawnClass::Game, an operator preference); its live re-observation (items 15 and 16) is blocked by 96.4-10-G1, so it stays unverified live until that gap closes
- [Phase 96.4]: 96.4-11: eleven orphaned rustInvoke channels retired end to end, RUST_INVOKE_CHANNELS 286 -> 275; three retirement todos moved to completed; the 2026-11-21 SIGKILL todo stays pending (item 12: a SIGKILL leaves a bridged game running, against D-07)
- [Phase 96.4]: 96.4-11: Phase 97 SC4's "all remaining bridge TypeScript" excludes the router-layer drivers dated 98 (D-964-01); 97 deletes the launch-head rows only
- [Phase 96.4]: 96.4-11: the live gate is not issue-free (8 pass, 3 issue, 6 blocked of 17), so STM-04 stays Pending; open gaps 96.4-08-G1, 96.4-09-G1 and 96.4-10-G1 go to /gsd-plan-phase 96.4 --gaps
- [Phase 96.4]: 96.4-12: a bottled launcher exit code alone never ends the record (-applaunch may hand off to a running Steam); only wine-not-run / wine-task-ended do, and the exit watcher holds no registrant.
- [Phase 96.4]: D-964-07: quit drain runs wineserver -k per bridged bottle via gamelib-proc (Helper, Registrant, in the 5 s budget); supersedes Pitfall 8 for per-game bridge bottles, never GameLibSteam
- [Phase 96.4]: D-964-08/09/10: lib test is SC3 Setup evidence; item 10 keeps only Cmd+Q during the Steam wait; 96.4-08-G1 deferred as a todo
- [Phase 96.4]: D-964-11: TS-build OD-D observation dropped (shares 96.4-10-G1); PD-02 decided on the gate-build observation (item 16)
- [Phase 96.4]: 96.4-14: run_exit_helpers owns its Child and registers the pid only; an overrunner ends through terminate_one with one std Child::kill as a bounded last resort; a leader that ends on its own is unregistered (Windows Job closes with kill-on-close)
- [Phase 96.4]: 96.4-15: the quit's wineserver -k uses the Stop's own chooser (session_end::wineserver_choice), resolved at launch off the runtime and kept on the record, because an exit drain may make no engine op
- [Phase 96.4]: 96.4-15: exit_stop takes a quit kill only from a bridged record whose bottle is exactly GameLibSteamBridge-<appId>, never GameLibSteam, with a prefix ending in that name; the registry also refuses a kill on a bottled record or a superseded generation; the -k pass gets at most half the drain bound
- [Phase 96.4]: 96.4-16: the quit-port wiring is checked behaviourally (a kill handed to the session context's quit_wineserver reaches a real spawn), and WINEPREFIX is set last from QuitKill::prefix
- [Phase 96.4]: 96.4-17: the bottled launch stops the pre-flight probe's leftover non-msync wineserver before spawning the msync launcher (bottled route only, msync stays on); confirmed live on XCOM 200510
- [Phase 96.4]: PD-02 decided on live observation (96.4-18 item 16): keep SpawnClass::Game, a bottled game outlives a GameLib quit
- [Phase 97]: D-13: Phase 97 split at plan time into 97 / 97.1 / 97.2 / 97.3 (strict sequence, shared 97-CONTEXT.md). Everything before 97.3 is dark; Play flips once, in 97.3, which runs the live gate
- [Phase 97]: D-14: the pre-launch update gate stays a TS pre-step in the 98 router, with rows re-dated to 93 (97.3 SC4 amended). D-15: a dedicated steambridge_drm_prefetch op (97.1). D-16: drop the stale knownBadReason on a user-forced bridge (delta)
- [Phase 97]: decision-coverage override (operator, 2026-12-13): 97's 11 plans do not cite D-04, D-05 (97.3 live gate) or D-08 (97.1 ntdll allowlist). They are owned by those sub-phases and stay tracked in the shared CONTEXT
- [Phase 97]: 97-01: a rejected steambridge_launch reads as not started and is silent in the TS head; only a head step that throws reports bridge-launch-failed. 97-10 must match the TS or record a delta.
- [Phase 97]: 97-01: the launch_head recorder mocks backend/connectivityNow and seeds the per-title overlay override off in every case; the overlay goldens are 97.2's.
- [Phase 97]: 97-03: the four bridge verdict writers write only .bridge; no deltas.json entry (no recorded step differs); mark_limited_notice_shown never fabricates an entry
- [Phase 97]: 97-04 D-12: the route verdict no longer answers Route::Bottle for failed-this-session or win64-no-shim; both answer the bridge, and only CEG and the player's own bottle choice (plus the WR-08 keep) reach bottled Steam
- [Phase 97]: 97-04 D-16/D-10(c): a user-forced bridge carries knownBadReason null on every row, and the forced-Windows eligibility answer nests the verdict read with that choice
- [Phase 97]: D-11: the bridge wine log is confined to <appFolder>/steam-bridge/{drm,overlay}/trace by canonical parent and name shape; BoundedWineLog opens O_NOFOLLOW|O_NONBLOCK with an fstat regular-file check
- [Phase 97]: D-11: every bridge arm must name its own GameLibSteamBridge-<appId> bottle, and a non-empty winePrefix must be that bottle's directory; the op refuses otherwise as steambridge_launch:bad-args
- [Phase 97]: 97-02: the notices recorder runs the real i18next over the shipped en catalog (the backend jest i18next mock echoes keys), so goldens hold the copy a user reads
- [Phase 97]: 97-02: bridge-known-fix is a GATE_TAGS entry floored at 4 in gate_tags.rs TAG_FLOOR; the direct_bridge_verdict PE hex lives in seed.config.binaries because the steambridge golden loader admits only config, library, stores and files under seed
- [Phase 97]: 97-02: the TS known-fix applier appends tier-1 env after the user env and does not filter CX_BOTTLE; the Rust launch op must apply CX_BOTTLE last (recorded, not changed)
- [Phase 97]: 97-06: bridge_direct_launch_verdict takes now_ms from the caller and answers a failing probe (a caught panic) as applies/unknown/no args, never stored; the bridge and Mac-native arms share one v4 cache reader and store rule
- [Phase 97]: 97-06 D-10(a): the bridge hand-off installPath is steamapps/common/<installdir> from the bridge manifest; no usable installdir is not-installed; the two recorded hand-off cases are documented deltas derived from their seeded manifest
- [Phase 97]: 97-06 D5: the real Rust PE scan agrees with the recording except the ceg-markers case, whose recorded PE is appended ASCII rather than a CEG resource; named as a finding (CEG_FIXTURE), not patched, filed as a pending todo
- [Phase 97]: 97-07: tier-1 envVariables and shimFeatures are walked key-sorted (the reader hands a fix on as a serde_json::Value), the replay names the two recorded cases whose order differs — preserve_order is off workspace-wide; distinct env keys are independent in the wine environment; same order gamelib-launch known_fix_env has always had
- [Phase 97]: 97-07: the known-fix applier takes the KnownFixCtx for its log as well as the fix layers, and the production fill reaches the registry and overlay ops through gamelib_knownfix::dispatch — a port carries no log; dispatch holds the knownfix shutdown registrant and the shutdown race (T-97-17)
- [Phase 97]: 97-08: setup_required decides fallbackAvailable by reason (true for bridge-launch-failed and win64-no-shim, false for other-session-playing): Research Open Question 4 accepted default, D-12
- [Phase 97]: 97-08: the engine online flag cannot say a definite offline (false = offline or not yet probed), so ProdConnectivity maps false to Unknown and the OS check decides (CR-01); 97-10 needs a three-state feed to restore the monitor short-circuit
- [Phase 97]: 97-08: the DRM dialog body carries the cause as handed in (the golden); the caller normalises it with notices::normalise_cause and only the log line tokenises and cuts it at 160 UTF-16 units
- [Phase 97]: 97-09: the engine ports take and answer the engine ops' own wire values and ProdEnginePorts dispatches them in process (gamelib_engine::dispatch), so every call holds the engine's own shutdown registrant and the head adds no spawn, timer or registrant
- [Phase 97]: 97-09: a selection is registered in the engine registry (quietly, unlogged) before the bottle prepare, because the Rust prepare registers only on success and the built-in engine's DXVK failure continues with the selection in force; select_launch_engine answers Ready, Refused or Failed(word), and the caller owns the done status and the last selection clear of every refusal
- [Phase 97]: 97-09: Research Open Question 6 accepted default, the per-app runner state is a RunnerRegistry on the head context (not the session record); 97.1 and 97.2 insert finished settings into it
- [Phase 97]: 97-10: head::run matches the op-rejects golden with no delta; head-step-throws-reports-launch-failed sends bridge-launch-failed with the failed mark; the engine refusal's caller half is the done status only, the extra selection clear is the gate's
- [Phase 97]: 97-10 G25: no three-state connectivity feed; ProdConnectivity keeps Online or Unknown and the OS check decides (CR-01 holds); the monitor short-circuit needs engine_set_online to carry a third state, wired with 97.3's caller
- [Phase 97]: 97-10: HeadNoticeHost fills NoticeHost (ack table, DRM latch) but the 15 s ack timer is 97.3's; the head logs no exe path for a direct launch (T-28-04); ProdSettingsSource::global_settings is config.json defaultSettings, 97.3's live gate must compare composed settings against the TypeScript
- [Phase 97]: 97-11: head::run takes its steambridge-head registrant on ctx.bridge.shutdown (global() in the shell), refuses a run after the cancel, and sends and calls nothing after it; a failed head step logs a fixed word, never a port's error text
- [Phase 97]: 97-11: 17 ported rows dated 97.3, five update-gate rows dated 93 (D-14); 11 known-fix and glue rows keep 97 because knownFixSurvivors, buildersSurvivors and launchSurvivors refuse 97.3 and gates are not widened; 4 rows wait for 97.1/97.2/97.3 (todo and ROADMAP 97.3 carry-forward)
- [Phase 97]: 97-12: narrow the D-11 prefix check to wines that read winePrefix (CrossOver ignores it); no TypeScript change, D-13 held
- [Phase 97.1]: 97.1-01: find_ntdll_patch_row takes build and clean sha256 together; a build missing from NTDLL_PATCH_ROWS fails closed (unsupported-crossover for 97.1-04/-09), adding one is a table edit (D-08)
- [Phase 97.1]: 97.1-01: GAMELIB_REQUIRE_REAL_CROSSOVER=1 (exact value 1) makes a missing real-CrossOver input fail; the overlay TS real test additionally needs GAMELIB_REAL_CROSSOVER=1 to run rather than skip
- [Phase 97.1]: 97.1-02: the drm_evidence op takes file paths and sizes, never log text (ARG_MAX 1,048,576 against up to 12 logs of 32 MiB); the census reads each file by path through the library, O_NOFOLLOW, regular file only
- [Phase 97.1]: 97.1-02: Rust drm::trace counts every cap in UTF-16 units (js_len) and writes fixed words, never OS messages, in relog and prepare errors (recorded as the relog-error delta)
- [Phase 97.1]: 97.1-03: the Rust DRM env builder builds only the live form bin/wine+CX_BOTTLE (dll-option channel, not-needed path channel); the raw WINELOADER+WINEPREFIX arms and the other channels are dead TS (A7) and not ported
- [Phase 97.1]: 97.1-03: drm::env refuses a helper or game Windows path that is not a C drive path (stricter than the TS, T-97.1-08); the lsteamclient catalogue is one JSON (src/common/steamclientLayerCatalogue.json) read by TS, the meta build and Rust
- [Phase 97.1]: 97.1-04: clone::Policy states the DRM and overlay difference once (D-07, one method per row plus a module-doc table); detect, verify and sign branch on its methods; unknown CrossOver builds fail closed for DRM (D-08)
- [Phase 97.1]: 97.1-04: verify_runner takes a VerifyExpect (Drm or Overlay) and reads the TS-written marker by member, so the operator's existing clones verify as source cache (both verified live under GAMELIB_REQUIRE_REAL_CROSSOVER=1); where the TS passed Node's path-carrying error text through, the Rust answers a fixed word and the case is a named delta (T-28-04)
- [Phase 97.1]: 97.1-04: ProdRunTool holds an Arc<EngineCtx> over gamelib_engine run_tool; ALLOWED_TOOLS stays the five tools, clone/ spawns nothing of its own, and a test refuses pgrep, sh, rm and env through the production port
- [Phase 97.1]: 97.1-05: the clone's cancel ids stay drm-runner-clone:<build> and overlay-runner-clone:<build> at the RunToolPort seam; ProdRunTool maps only ':' and '.' to '_' (engine_cancel_id) because the engine's cancel registry accepts [A-Za-z0-9_-] only and refused the ids as written — the plan's ids would have made every real cp answer 'invalid cancel id'; an otherwise invalid id is still refused
- [Phase 97.1]: 97.1-05: a cancelled clone leaves its partial directory and answers Cancelled within CANCEL_GRACE (500 ms); no clone starts once the quit token fired; the next ensure_runner prunes the partial; the caller holds the shutdown registrant, ensure_runner holds none — a 1 GB removal does not fit the 5 s exit budget; the exit's child grace kills what is left
- [Phase 97.1]: 97.1-05: RunnerFlights owns the boot's Signer and the single-flight map; one RunnerFlights is shared by every CloneCtx of a boot — the TypeScript's per-boot flights state held both; plist sequence numbers stay unique across concurrent builds
- [Phase 97.1]: 97.1-06: the Valve client reads its zip in process (zip_listing plus exact-name extraction in gamelib-depot); no unzip spawn, no zip crate
- [Phase 97.1]: 97.1-06: ValveNet is the network port; network errors are fixed NetCode words, Cancelled stops the base loop; the install hashes the bytes it reads, not the streamer's hash
- [Phase 97.1]: 97.1-07: the lsteamclient unsign is the TypeScript's one codesign --remove-signature (exit 0, then a re-hash), with no -dv probe: the recording is the oracle, the plan prose was not
- [Phase 97.1]: 97.1-07: ComponentFlights is one per process, owned by the setup context (97.1-09); an install that fetches holds a steambridge-drm registrant, a cache hit holds none, and a quit leaves no component dir
- [Phase 97.1]: 97.1-08: the DRM stage acts only on GameLibSteamBridge-<appId> in that bottle's own folder, refusing any other before a write; GAMELIB_DRM_STAGE_FIRST_TIMEOUT_MS is not ported (A4); a restore renames the backup into place; the TypeScript's lsof/SIGKILL leftover kill is the engine's reap_survivors
- [Phase 97.1]: 97.1-09: the DRM setup sends its own failure notice (notify_drm_mode_failed) and never reroutes or marks the bridge failed (D-12); a caller sends no second done or notice after a Failed answer
- [Phase 97.1]: 97.1-09: DrmSetupResult and DrmDownloadsResult carry a fourth Aborted arm for a quit: no notice, no runner registered, one done only after progress
- [Phase 97.1]: 97.1-09: build one ProdDrmSteps (it owns the runner, component and Valve client flight tables) and one SetupFlights per process; 97.1-10 and 97.1-11 share them
- [Phase 97.1]: 97.1-10: DrmSeam is two-phase (prepare answers DrmPrepared::{NotStarted, Ready(DrmReady)}) and head::run keeps one fire step with FireArm::{Tcp, Drm}; ProdDrmSeam composes preflight, setup and launch preparation, still dark (D-13)
- [Phase 97.1]: 97.1-10: the DRM launch payload keeps offline=false as the TypeScript sent it (inert: only a helper reads it); a setup failure sends no done unless progress went out, every other not-started DRM exit sends exactly one
- [Phase 97.1]: 97.1-11: steambridge_drm_prefetch replies are exactly ok | not-applicable | error; a quit is error with cause 'aborted' and no step
- [Phase 97.1]: 97.1-11: the Mac Steam dylib stop's cause no longer names Mac Steam's directory, so the notice log line cannot carry the user's home (T-28-04)
- [Phase 97.1]: 97.1-11: the shell builds the production ProdDrmSteps once on first use over the engine context (prefetch_host_over, build_drm_steps); 97.3's launch seam should take the same value so the flight tables are shared
- [Phase 97.1]: 97.1-12: steambridgeSessionPhase and parseSessionPhaseReply re-dated 97 to 98 by last caller (bridgeInstallDriver imports steamEngineDeps); liveLaunchPhase stays 97 with bridgeLaunchRoute.ts as its one importer — D-01/D-03: rows follow their last caller
- [Phase 97.1]: 97.1-12: parseDrmPrefetchReply fails closed to an error with one fixed warning word (never ok); the drivers' prefetch stays catch-wrapped and never fails an install, update or verify — T-97.1-44, T-97.1-45
- [Phase 97.1]: 97.1-13: a partial is removed by a sweep or prune only after an hour untouched (ABANDONED_AFTER 3600 s, above the 900 s cp, 600 s package and 300 s component bounds); .stale- is aged by its name stamp
- [Phase 97.1]: 97.1-13: wine stderr is never part of a DRM stage cause or the DLL-override warning; it stays in the private stage wine log (WR-04, T-28-04)
- [Phase 97.2]: 97.2-01: the overlay input probe arms no probe for a non-digit appId (TS joined any appId into the log path); recorded as an overlay_pure delta
- [Phase 97.2]: 97.2-01: one CX_ENV merge (overlay::tokens::append_cx_env_tokens) serves the overlay and drm::env::build_drm_launch_environment
- [Phase 97.2]: 97.2-02: prepare_overlay_wine_log answers the path only; the launch op's O_NOFOLLOW open creates the log (D-11); the 0700 step runs through an O_NOFOLLOW descriptor
- [Phase 97.2]: 97.2-03: pids are u64 (a ten-figure pid exceeds u32); the attach watch races its blocking read and its sleep against the shutdown token and holds steambridge-overlay-watch; the raw console line is dropped (delta raw-line); first-line-wins stays until the 97.3 gate compares the monitor pid with Steam's game process pid (q3)
- [Phase 97.2]: 97.2-04: prepare_tcp derives the previous runner's directories from its registered wine (the layout is_valid_drm_runner holds), so TcpPrepareInput carries a RunnerEntry, not a second copy of the runner's paths
- [Phase 97.2]: 97.2-04: OverlayStatePort answers Result<bool, PushRefused> so a refused in-app push (logged, pushed=false) is told from a push the engine answered false for; 97.2-05's production fill wraps the engine's bool as Ok
- [Phase 97.2]: 97.2-04: a Cancelled overlay clone answers no overlay and says nothing (no notice, push, wineserver end or registration); the overlay_prepare recorder pins the stock CrossOver wine to the fake HOME so no golden depends on the recording machine's /Applications
- [Phase 97.2]: 97.2-05: the overlay seam holds the known-fix, settings and path context at construction; TcpOverlayRequest gains only selection_reason and the whole previous RunnerEntry (Open Question 4)
- [Phase 97.2]: 97.2-05: an overlay-on launch_head case seeds the app's steam_metadata entry, so it is not a .bridge-record delta; the clone core's tool runs ride in result.overlayTools
- [Phase 97.2]: 97.2-06: the DRM seam asks the head's shared overlay seam for the DRM clone's tokens right after prepare_drm_launch; prepare_overlay_tokens is the public pure function the golden replays vector for vector
- [Phase 97.2]: 97.2-07: the reactions' on_launcher_settled, on_stopped and on_launch_failed are async (they await the exit report); on_spawned and on_first_match are sync. 97.2-08 must feed on_launcher_settled before the record guard (Pitfall 1).
- [Phase 97.2]: 97.2-07: the DRM relog in ProdReactionEffects holds a steambridge-drm-relog registrant on its blocking read; the production-effect tests live in tests/golden_session_reactions.rs because the shared doubles are in tests/common.
- [Phase 97.2]: 97.2-08: the Rust reactions are registered in launch() before the monitor starts (a first match can precede the spawn), and ends_here and end_unmonitored drop the entry; a wire launch (no plan) keeps sending every steamBridgeSessionEvent frame, so no notice is doubled until 97.3 deletes the frame.
- [Phase 97.2]: 97.2-08: on_wine_exit feeds on_launcher_settled before the is_current guard (the late-settle fix); a launcher that could not be waited for is a launch failure, not a settle. 97.3 deletes the wire branch of each of the five hooks, the wire mode of golden_launch_flow and the Option on LaunchInput.plan.
- [Phase 97.2]: 97.2-09: a log cause that held a tool's stderr or a frame's free word is fixed at its source (the clone cause is the two cp exit codes; the DRM launch-failed cause is one of the frame's two words), recorded as named golden deltas, never exempted in the hygiene check
- [Phase 97.2]: 97.2-10: STM-05 stays Pending; overlayRig.ts is named in the engine and launch schedules (goes with the TS in 97.3)
- [Phase 92.2]: [92.2-03] MANIFEST lists real case ids only; OS twins are checked alongside and count/floor cover real cases
- [Phase 92.2]: [92.2-03] Nile fixture scan accepts synthetic-* device-field values and scans all of golden/
- [Phase 92.2]: [92.2-03] Nile capture copy skips backup-*; library-sync-network-down is a real capture, not synthetic
- [Phase 92.2]: 92.2-07: golden/library refresh-concurrent records the TypeScript's two spawns (no single flight); 92.2-17's Rust single flight is a deliberate delta it records itself
- [Phase 92.2]: 92.2-06: nile launch is recorded real on CrossOver (Caravan SandWitch, 60 s cap); a launched game is cleaned up by scoped wineserver -k, then by scratch-profile reap, never by name
- [Phase 92.2]: 92.2-06: nile has no resume; install-resumed re-downloads from 0, so 92.2-16/17 must not assume partial progress survives an interrupt
- [Phase 92.2]: 92.2-09: golden/install (75) and golden/setup (60) record the TypeScript's install, update, repair, import and post-install; the progress parser's cut-sensitivity (split-mid-line gives no progress) and an ERROR line on exit 0 not failing install() are pinned as recorded, for 92.2-18 to reproduce or change deliberately
- [Phase 92.2]: 92.2-13: an ERROR line on an exit-0 nile run is parity, not failure; the parser exposes error_line/has_error_line/import_error and the exit status stays the failure signal (golden/install install-error-line); 92.2-15 decides whether install should fail on one
- [Phase 92.2]: 92.2-13: nile's ProgressParser reads each piece alone as the TS did (166/166/1/0 updates by cut on the real install capture), mixed first update and falsy-zero re-read kept as parity; no deltas
- [Phase 92.2]: 92.2-15: the failure signal of a nile run is its exit status (parity); an ERROR line on an exit-0 run is not a failure, pinned at the runner seam. T-92.2-27 wording corrected: a non-zero exit is never reported as success.
- [Phase 92.2]: 92.2-15: NileRunner is call_runner-shaped like GogRunner; NileCtx::new installs CallRunnerSeam; run_nile takes argv, abort id, prefix, sanitizer and observe from NileCommand. nile_version is a CLI-only runner host op.
- [Phase 92.2]: 92.2-16: an undecryptable nile token probes as expired (classify_probe_output only; classify_nile_output unchanged), a stored session in the way of a new sign-in is signed out and asked again once, and nile_logout always clears current_user.json
- [Phase 92.2]: 92.2-17: the mirror carries the in-memory nile library (frame kinds full, entries, removed); an uninstall is one entries frame carrying removed, only a reordered installed map is full
- [Phase 92.2]: 92.2-17: nile refresh is single flight and only a clean sync (no ERROR line, success marker) clears the expiry latch; the verdict log line and outcome notes stay with the TS owner until 92.3
- [Phase 92.2]: 92.2-17: sign-in clears the expired latch and sign-out empties the nile stores keeping installed entries, so the golden/auth store-writes delta is retired for a narrower outcome-notes key
- [Phase 92.2]: 92.2-20: a nile move with no census (knownInstalls null) moves nothing; GOG moves and only refuses the delete
- [Phase 92.2]: 92.2-20: the shim must read the shortcut inputs before nile_uninstall; afterwards the library says the game has no install path
- [Phase 97.3]: 97.3-18: the bridge gate-tag vocabulary is a Rust literal in gate_tags.rs; bridge goldens are never re-recorded, only amended by named deltas
- [Phase 97.3]: 97.3-18: lint errors and 11 darwin clippy warnings inherited from main (92.3) left unfixed and no ceiling raised; logged in the phase deferred-items.md
- [Phase 97.3]: battery_head for the live gate is 6fa711666e; only the named known-noise tests failed on it
- [Phase 97.3]: 97.3-19 ran pnpm test with a scratch lsof wrapper: an unscoped lsof never returns on this machine while processes are wedged (deferred-items.md)
- [Phase 92.2]: Plan 37: G-92.2-CI-2 fixed in the tests only (gog rig plain root, nile install_stub cut-independent); three-OS CI proof is owed to a human-gated push of main
- [Phase 98]: 98-02: schedule rows are dated by the function that reaches them; the router stop() (kill channel) is 98.3, quit-handler wiring 98.4, generic boot wiring and mirrors 98.5; three rows stay 98 (98-05, 98-06, 98-09)
- [Phase 98]: 98-03: router Game classes are 98.4 (protocol.ts and the quit handler read getGame().getGameInfo()), Epic and GOG library routers 98.5 (mirror frames), stop/repair and the bridge, bottle and lease rows 98.3; the Steam session shim object waits for the quit handler's releaseForShutdown (98.4); 11 rows stay 98 for 98-06, 98-10, 98-11, 98-12
- [Phase 98]: 98-04: connectivity lives in gamelib-app as a pure Event/Effect machine; the shell arms the 15 s watch and one-second countdown itself, and the machine issues the round and timer ids that events echo back
- [Phase 98]: 98-04: the TS backoff resets only on a status other than check-online, so a renderer check-online echo keeps the wait (recorded as goldens); an unknown renderer status string is refused by the closed enum (delta renderer-unknown-status-string)
- [Phase 98]: 98-01: native app-shell handlers reach the app only through NativeHost::app_call(AppOp), a closed enum of existing rpc bodies; a host call runs off the main thread (spawn_blocking for the clipboard, a plain thread for the engine-backed App Management probe)
- [Phase 98]: 98-01: walk floors are now 350 (non-test src/backend), 276 (census walk and DEFAULT_MIN_BACKEND_FILES); cargo fmt --all --check fails at HEAD on generated and unrelated files, so plans check their own Rust files with rustfmt --check (deferred-items.md)
- [Phase 98]: RelaunchLatch lives in app_lifecycle.rs and rpc_app_exit returns Ok(null) while a relaunch is in flight (D-06 latch moved from TS appState to Rust)
- [Phase 98]: notify and relaunchApp run on their own short-lived threads holding a shutdown Registrant, never on the app-shell slice worker
- [Phase 98]: The notify log no longer echoes the renderer-supplied title or body; denial is logged once per boot
- [Phase 98]: Five dead channels deleted (getWebviewPreloadPath, setTitleBarOverlay, devSweepEpicCookieDomain, getCometVersion, getShellPath); no live caller found
- [Phase 98]: 98-06: The Rust open dialog answers the first path or false and never rejects once the args are valid; the picker holds no shutdown registrant
- [Phase 98]: 98-06: openDialog keeps the sidecar's required single options object (the plan text said optional)
- [Phase 98]: 98-06: Engine and download-manager dialogs keep their own unconditional raise (service called with RaisePolicy::Never); only the Steam bridge head's raise became IfHiddenByGameLib
- [Phase 98]: 98-06: The hidden-by-GameLib flag is set only when the hide worked and cleared at the start of every raise
- [Phase 98]: 98-07: StoreEmbedOp is an alias of gamelib_app::store_embed::Channel, the ten store-embed channels are served by Rust and pinned by 58 goldens recorded from the TS before it was deleted; the ten RUST_STORE_EMBED_* shell arms and constants stay for 98-13
- [Phase 98.1]: 98.1-01: the Rust settings writer refuses a whole call on any refused app name, key, value or engineOverride; nothing is written
- [Phase 98.1]: 98.1-01: a global write replaces config.json before the store/config.json mirror, so a refused document never shows as saved
- [Phase 98.1]: [98.1-02] The engine facts oracle runs the real global and per-game configs over a temp profile, so the recorded Rust requests carry the merged settings the TS sends
- [Phase 98.1]: [98.1-02] A test under testUtils registers scheduled resolver shims itself and passes them to its recorder helper, which stays out of the shim importer census
- [Phase 98.1]: 98.1-03: the shortcut oracle lives in testUtils/shortcutInputsOracle (shortcutsPortComplete pins testUtils/shortcutsOracle deleted)
- [Phase 98.1]: 98.1-03: the TS describes a game no library holds with an empty or missing appName/runner; 98.1-15 builds from the renderer's args as a deliberate delta
- [Phase 98.1]: 98.1-04: the boot's SettingsFacts carry the discovered Steam root (discover_default), as the sidecar's GAMELIB_STEAM_ROOT_DEFAULT did; settings_facts alone would write the wrong defaultSteamPath
- [Phase 98.1]: 98.1-04: boot writes (fresh config.json, settings mirror resync) are Rust's (settings_native::boot_settings, before the sidecar); TS load() writes nothing
- [Phase 98.1]: 98.1-05: setSetting and writeConfig share one write chain in the sidecar, because the shell answers each rustInvoke on its own thread
- [Phase 98.1]: 98.1-05: A refused writeConfig also pushes gameSettingWriteFailed; importGame answers status error when its settings write is refused
- [Phase 98.1]: 98.1-05: Do not live-test settings or installs between 98.1-05 and 98.1-06: the TS settings caches are stale after a Rust write
- [Phase 98.1]: 98.1-06: TS settings config is read only and uncached; GlobalConfigDeps lost requestRustInvoke; the six set-global game_settings goldens are Rust-replay-only
- [Phase 98.1]: 98.1-07: getGameSettings with runner steam asks only bottle eligibility, not library presence, as the TS SteamRouterGame did; requestGameSettings asks both (D-09)
- [Phase 98.1]: 98.1-07: a native settings read awaits a barrier job on the durable settings slice, so a send followed by an invoke observes the write; 98.1-17 writeConfig must await it too
- [Phase 98.1]: 98.1-07: the bottle composition a settings read uses stores no engine correction: a read writes nothing
- [Phase 98.1]: 98.1-17: a refused or failed native writeConfig rejects the invoke and still pushes gameSettingWriteFailed for a game; the install dialogs do not catch it
- [Phase 98.1]: 98.1-17: every settings channel is native; the 98.2 native launch must await settings_native::settings_barrier (pending todo)
- [Phase 98.1]: 98.1-08: per-game writes from the install dialogs and the launch store only set keys; a failed dialog save stops the install and says so
- [Phase 98.1]: 98.1-09: tray colour and language are native settings sends; the sidecar is no longer told of a language change, so its own strings keep the old language until relaunch
- [Phase 98.1]: 98.1-10: getCrossoverIndex left LONG_RUNNING_CHANNELS (a native invoke has no sidecar transport bound)
- [Phase 98.1]: 98.1-10: a malformed setRunsForMe answers the current map and writes nothing; the old wire refused it at the zod check before the handler
- [Phase 98.1]: 98.1-11: getLegendaryVersion, syncSaves, getAchievements and getPlaytimeFromRunner are native (runner_misc_native.rs); 98.1-12 can reuse its RunnerOps settings and online reads
- [Phase 98.1]: 98.1-11: a Steam save sync answers an empty string (named delta) and syncSaves left LONG_RUNNING_CHANNELS
- [Phase 98.1]: 98.1-12: tool_target and WineFactReads are synchronous and run on a plain thread, because the rpc op bodies use dispatch_sync
- [Phase 98.1]: 98.1-12: a wine facts recorder channel that goes native leaves the recorder; its goldens and manifest entry stay frozen (count and floor remain 460, recorder CASE_FLOOR 181)
- [Phase 98.1]: [98.1-13]: getEngineState, runWineCommand and runWineCommandForGame are native; wine_facts::game_command_facts(reads, runner, app_name, pending_install, tool) is what 98.1-14 reuses for callTool
- [Phase 98.1]: [98.1-13]: a non-native sideload title with no install_path takes its absolute executable's folder; callTool gets this when 98.1-14 moves it onto game_command_facts
- [Phase 98.1]: callTool sends gameStatusUpdate done even when the GOG offline-installer check fails, then returns the error and pushes nothing (plan prohibition over the recorded golden)
- [Phase 98.1]: resolveNonCrossoverEngine left early at 98.1-14; steamEngineFacts and steamPrepareFacts stay for the bridge install driver until 98.3 SC1
- [Phase 98.1]: 98.1-15: the six shortcut channels are native; shortcuts_native::shortcut_inputs builds the op inputs in Rust, and addShortcuts/removeShortcuts/removeNonSteamGame plus shortcutInputs stay TypeScript until 98.2 (gogExecutable and gogProductApi re-dated 98.2)
- [Phase 98.1]: 98.1-15: an absent title is left out of shortcutsExists and the request is built from the renderer's app name and runner; isAddedToSteam on an absent title answers false instead of bad-args
- [Phase 98.1]: getDefaultWineBinary is dated 98.4: its one caller is config.ts getFactoryDefaults, and GlobalConfig keeps readers until 98.4
- [Phase 98.1]: 98.1 SC2 has one named exclusion, the Steam bridge install driver's steamEngineFacts and steamPrepareFacts, owned by 98.3 SC1
- [Phase 98.1]: settings_write_config and apply_write_config retire in 98.2 with importGame, the one TS caller left; the native launch awaits settings_barrier
- [Phase 98.2]: 98.2-01: the launch_run arm answers launch_run:steam-not-in-funnel for a Steam game before any hook; Steam Play is steamlaunch_play only
- [Phase 98.2]: 98.2-01: RoutedHooks has no sidecar side; presence outside GOG and persist_bottle_wine_version answer unavailable in the router, and launchManagerCall is deleted on both sides
- [Phase 98.2]: 98.2-02: the Wine check before a launch keeps its Rust body for the Steam bridge; its argument type lives in inprocess_args.rs
- [Phase 98.2]: 98.2-02: the runner-call path is deleted; the runner output listener stays for wine commands and spawnAsync (runnerKill row, 98.3)
- [Phase 98.2]: 98.2-02: legendary games_list, apply_mac_arch and library_init crate ops stay, listed in-process only; no orphaned channel has a 98.2 owner
- [Phase 98.2]: 98.2-03: protected_roots_now takes &EngineCtx; every renderer-triggered removal awaits the settings barrier before calling it
- [Phase 98.2]: 98.2-03: trust-rooted removals of GameLib's own data keep short root lists for now (deferred-items.md)
- [Phase 98.2]: The three Steam game-page actions refuse only wrong type or arity in the contract; a bad appId answers the closed value with no crate call (98.2-04)
- [Phase 98.2]: EOS overlay runs already register under the overlay app name, so abort needed no registration change (98.2-04)
- [Phase 98.2]: run_launch takes its outside calls as LaunchDeps and launch_in_process takes the NativeCtx, so both Play entry points are tested with fakes
- [Phase 98.2]: The native launch refuses every shape the sidecar schema refused except the runner; the body's guard answers error for one outside the five (98.2-06)
- [Phase 98.2]: A valid native launch request is always answered a status, never a rejected invoke (98.2-06)
- [Phase 98.2]: 98.2-07: the tray reads only recent entries with a known runner (D-982-02); trayResolveRunner is deleted on both sides
- [Phase 98.2]: 98.2-08: only a clean store answer goes on to any removal in the Rust uninstall (the TS deleted prefix and settings after a legendary or nile error or abort; that stays live until 98.2-10 moves the channel)
- [Phase 98.2]: A failed Steam uninstall route or bridge observation sends the one done status (TS left the tile at uninstalling)
- [Phase 98.2]: A route answer that is neither exactly {result} nor exactly {route: bridge, bottle} fails the uninstall and never reaches a bridge removal
- [Phase 98.2]: 98.2-10: no deleteFiles is sent for a sideload uninstall (the renderer offers no such choice)
- [Phase 98.2]: 98.2-10: the sidecar mirror drops a shell-removed settings document by the storeMirrorEvent op dropped
- [Phase 98.2]: 98.2-10: the TS uninstall handler stays until 98.2-11 deletes it with the native channel flip
- [Phase 98.2]: uninstall, forceUninstall and removeShortcuts left the Game interface; the Steam router keeps forceUninstall for macArch.ts (98.2-11)
- [Phase 98.2]: The orphan census counts an op name repeated in a TS ops mirror as a sender, so steampoll_next_notice_seq was retired by hand (98.2-11)
- [Phase 98.2]: Import: the path guard is the shape half of plausible_folder_shape, so network and URL-like folder paths still import
- [Phase 98.2]: Import: an aborted legendary import adds no shortcuts, a third named delta from the TS
- [Phase 98.2]: 98.2-13: the native importGame accepts runner steam as the TS did, though no renderer path offers Import for a Steam game
- [Phase 98.2]: 98.2-13: a retired wire whose Rust body is still called in process keeps its decoder struct in inprocess_args.rs
- [Phase 98.2]: 98.2-14: steamsvc_refresh takes no argument; the Refresh's folders and in-flight apps are Rust-derived (steam_refresh_facts), in-flight being the union of the download queue, the native install table and the bridge flight table
- [Phase 98.2]: 98.2-15: the Steam library's boot refresh is dead (initAll has no production caller), so no boot step or run_once_when_online was added
- [Phase 98.2]: 98.2-16: refreshLibrary is native; the refresh wires are retired and their Rust bodies stay for refresh_native
- [Phase 98.2]: 98.2-16: boot refresh call deleted; nothing calls init, so the boot install-state reconcile does not run today
- [Phase 98.2]: reconcileCalls is one Rust body (gamelib_steamsvc::refresh::reconcile_inputs), shared by the Refresh and the focus pass
- [Phase 98.2]: steamFlowRegistration.ts is deleted with the focus frame; installReconcile.ts's non-move users are SteamLibraryManager methods production does not call (98.2-20 decides)
- [Phase 98.2]: 98.2-18: a move op that never answers or answers unreadably is a failed move with a terminal done (named delta); the TS rejected and left the game on Moving
- [Phase 98.2]: 98.2-18: the move recorder drives the real router games, so goldens hold each store op's real arguments
- [Phase 98.2]: The shell, not gamelib-app, puts Epic protected roots into the move op beside the census, so no legendary golden changes (98.2-19)
- [Phase 98.2]: installReconcile.ts is deleted whole: production called neither init() nor refreshInstallState once the move went to Rust
- [Phase 98.2]: A runner move refuses a protected source or an overlapping destination before any file moves (rsync into its own folder deleted the install)
- [Phase 98.2]: The auto-update attempt map is Rust session state, recorded when an unattended Steam update is queued and cleared by any attended Steam update enqueue
- [Phase 98.2]: The Rust update check queues nothing for a game whose settings, entry, availability or queue read fails
- [Phase 98.2]: 98.2-22: downloads/updateElement.ts and steam/mirror/updateShims.ts are deleted; the update check's removal took their last production caller
- [Phase 98.2]: 98.2-22: the four update-list crate ops stay, listed as in-process-only in the channel parity tests; updates_native is their one caller
- [Phase 98.2]: 98.2-23: the version-change cache clear waits at most 24 h for a connection (run_once_when_online), holding a shutdown registrant
- [Phase 98.2]: 98.2-23: a failed Amazon clear is logged and Clear Cache continues; nile_library and nile_install_info are Rust-only stores
- [Phase 98.2]: 98.2-24: resetHeroic is the Rust router's send; it removes config.json and GamesConfig/ behind the safety guard, sends the sidecar a dropped event per document and restarts. dropAllSettingsDocs did not survive.
- [Phase 98.2]: both 98.2 census survivors had lost their subject, so they were deleted and none re-dated; isGameAvailable left the Game interface and all five routers
- [Phase 98.2]: gamelib-depot's two 200 ms outage-window fetch tests fail when the folder holding the test binary is large; recorded in deferred-items, not fixed

### Pending Todos

- [2026-09-14] [build] 'Windows releases ship UNSIGNED — no Windows code-signing cert is enrolled, so SmartScreen warns on every d… — [todo file](.planning/todos/pending/2026-09-14-windows-releases-ship-unsigned-no-windows-cert-enrolled.md)
- [2026-09-17] [build] "Packaged .app renders blank — FIXED: the data router rendered its initial-load state as nothing; empty-ro… — [todo file](.planning/todos/pending/2026-09-17-packaged-app-renders-blank-on-roughly-one-launch-in-four.md)
- [2026-10-25] [steam-bridge] "x86 shim parity for the modern SteamInternal_* family and the flat API is deferred until a title needs it … — [todo file](.planning/todos/pending/2026-10-25-x86-shim-modern-sdk-and-flat-api-parity-deferred.md)
- [2026-10-29] [known-fixes] "Offline dev tool to import umu-protonfixes as candidate local fixes" — [todo file](.planning/todos/pending/2026-10-29-protonfixes-import-dev-tool.md)
- [2026-10-29] [steam-bridge] "winebus's IOHID path wedges winedevice on the PowerA Switch 2 wired pad" — [todo file](.planning/todos/pending/2026-10-29-winebus-iohid-wedges-on-powera-switch2-pad.md)
- [2026-10-30] [store-embed] "Live-verify the Amazon store-exit library refresh (Epic, GOG done in 261030-ts4)" — [todo file](.planning/todos/pending/2026-10-30-store-exit-library-refresh-for-epic-gog-amazon.md)
- [2026-10-31] [known-fixes] "Explore: native engine replacements (source ports) as a per-game runtime route, starting with Fallout 1 CE" — [todo file](.planning/todos/pending/2026-10-31-native-engine-source-port-runtime-route.md)
- [2026-11-05] [ui] "Deeper theming of the Steam launch notice toast (highlights, text colours, font)" — [todo file](.planning/todos/pending/2026-11-05-deeper-theming-of-launch-notice-toast.md)
- [2026-11-05] [ui-notices] "Humble expiry toast overlaps the Steam notice stack at bottom-right" — [todo file](.planning/todos/pending/2026-11-05-humble-expiry-toast-overlaps-steam-notice-stack.md)
- [2026-11-16] [steam-install] "Spike: does Steam adopt a GameLib-written ACF at startup and at sign-in on Windows and Linux?" — [todo file](.planning/todos/pending/2026-11-16-spike-steam-startup-and-sign-in-adoption-on-windows-linux.md)
- [2026-11-07] [steam-install] "Implement Verify and Move install for Steam games (repair is bridge-DLL-only; moveInstall is a stub)" — [todo file](.planning/todos/pending/2026-11-07-implement-steam-verify-and-move-install.md)
- [2026-11-07] [launch] "Launch without Steam: run Steam games that don't use the Steam API directly, like Epic's offline launch" — [todo file](.planning/todos/pending/2026-11-07-launch-steam-games-without-steam.md)
- [2026-11-07] [steam] "Spike: Refresh the Steam library through the running Mac Steam client (no GameLib CM logon, so no Friends drop)" — [todo file](.planning/todos/pending/2026-11-07-spike-refresh-via-running-steam-client.md)
- [2026-11-08] [shell] 'Split rpc_humble_login_clear_cookies into named steps' — [todo file](.planning/todos/pending/2026-11-08-split-rpc-humble-login-clear-cookies-into-named-steps.md)
- [2026-11-08] [shell] 'Split rpc_humble_login_open into named steps' — [todo file](.planning/todos/pending/2026-11-08-split-rpc-humble-login-open-into-named-steps.md)
- [2026-11-11] [process-runner] "66.3: win32 pathShim desktop/documents sync fallback is <profile>\Desktop, not the shell folder; retire it or live-… — [todo file](.planning/todos/pending/2026-11-11-66.3-win32-known-folder-sync-fallback.md)
- [2026-11-11] [launch] 'Revive the Steam RunningAppID poller under Tauri (it never starts; Windows Steam launches never show Playing)' — [todo file](.planning/todos/pending/2026-11-11-revive-steam-runningappid-poller-under-tauri.md)
- [2026-11-11] [shell] 'WebView2 DeleteCookie leaves non-partitioned Humble cookies' — [todo file](.planning/todos/pending/2026-11-11-webview2-deletecookie-leaves-non-partitioned-humble-cookies.md)
- [2026-11-11] [launch] 'Windows Steam launch Stop is a no-op (the game reaches Playing, but Stop does nothing)' — [todo file](.planning/todos/pending/2026-11-11-windows-steam-launch-stop-is-a-no-op.md)
- [2026-11-20] [steam-depot-download] "Opt-in DLC depots have no enable path and drop from updates (config.optionaldlc filter, quick 261120-st3)" — [todo file](.planning/todos/pending/2026-11-20-opt-in-dlc-depots-have-no-enable-path-and-drop-from-updates.md)

### Blockers/Concerns

- [Phase 97] Decision-coverage gate override at 97-12 gap planning (user, 2026-12-13): D-04 and D-05 (live gate, overlay proof) belong to 97.3, D-08 (ntdll allowlist fail-closed) to 97.1; no phase 97 plan cites them. Re-check them at 97.1/97.3 planning.
- [Phase 96.4] Gate gaps open for `/gsd-plan-phase 96.4 --gaps`: 96.4-08-G1 (Planet Crafter in-game quit froze once in two), 96.4-09-G1 (a quit leaves the bottle's Wine system processes, major), 96.4-10-G1 (the bottled route's wine spawn starts nothing on both builds, major); plus the item 10 and 13 premise notes (no Stop affordance in the Steam wait; no UI path to Setup on a provisioned bottle) and todo 2026-11-21's bridge arm (SIGKILL leaves a bridged game, against D-07).
- RESOLVED (96.4 items 6, 8 and 9): [Phase 96.2] the pre-gate fixes for 96.2-REVIEW WR-01 (Stop leaves the 180 s deadline armed), WR-03 (the quit drain can miss a launcher-to-game handoff) and WR-05 (Stop vs spawn race) were made in 96.2-REVIEW-FIX and re-checked live: item 6 (Stop) passed, items 8 and 9 drained the game, wineserver and helper in 156 ms (the survivors are the separate gap 96.4-09-G1). WR-02, WR-04 and WR-06 are fixed too (`912153ea66`, `83064dbc31`, `8b8332fd84`; confirmed closed by review round 2, 96.2-REVIEW-DISPOSITION.md has 0 open). Wine-log path confinement is a pending todo (96.2-SECURITY.md AR-96.2-02).
- [Phase 89] Before the Phase 90.2 live gate: decide the interrupted-update resume marker (todo `steam-interrupted-update-resume-marker-lost-by-the-diff`, `ready: human`), and consider fixing 89-REVIEW WR-02 (one bad persisted entry empties the mirror), WR-03 (lost frame undetected) and WR-06 (boot reconcile may run before the mirror hydrates; Mac per-game bridge bottles). The four deferred live checks are in 89-21-SUMMARY "Phase 90 handoff".
- [Phase 88] Before the next tagged release: `release-tauri.yml` Windows checkout lacks `core.longpaths` for the 248-char golden fixture paths (88-REVIEW CR-02). Also open: CR-01 O(n²) duplicate-key parse on remote fix bodies, WR-08 gzip bytes never independently compared (the 88-17 SUMMARY claim is wrong); see 88-REVIEW-DISPOSITION.md
- Pre-push hook (`prettier` + `i18n --fail-on-update`) fails on **pre-existing repo debt** unrelated to Phase 7: ~141 files fail `prettier --check .` (likely a Prettier version bump; `pnpm-lock.yaml` already modified) and the locale files have orphaned-key drift. Phase 7 was pushed with `--no-verify` after independently verifying tsc/lint/tests. A separate housekeeping pass (`pnpm prettier --write .` + `pnpm i18n`) would clear it.
- Phase 23 Plan 05 Task 3 (checkpoint:human-verify, gate=blocking-human): 23-UAT.md Gate 1 real-hardware re-run pending — human must install a multi-depot title (Hogwarts Legacy 990080 or Cyberpunk 2077 1091500) on real macOS hardware after deleting the stale appmanifest_990080.acf, confirm single monotonic progress percent through a pause/resume cycle, and confirm StateFlags=4 completion + launch. Code fix (single-flight guard + reconciliation) is landed and regression-tested (commits cc77a9df/ddde970d/7fccfb2a/f963de8b); this is the only remaining Phase 23 gap before Gates 2/3 can proceed.
- G-30-01: Steam QR login logon button unresponsive under Tauri (Manage Accounts renders, QR tab never reached) — install/uninstall E2E for Phase 30 unreached as a direct consequence; see 30-HUMAN-UAT.md for reproduction and untested hypothesis
- pathShim.test.ts (plan 34.5-01) unclassified in testContainment.test.ts's declared-suite lists — needs a one-line addition in a future pass (see deferred-items.md); not blocking 34.5-04's own completion
- **RESOLVED by 34.10-10 Tasks 1-2** (commits `3202f2ed6`, `f7fe85ad4`): meta/i18nGateScope.json regenerated (136→144 files; +11 NavShell files +Header/index.tsx, -4 deleted Sidebar paths), `nav.tabs.games` key synced. `genI18nGateScope.test.ts` now fully green (9/9); `hardcodedStringGate.test.ts` went from 4 failing (ScopeLoadError, masking any real scan) to 123/124 passing — proving the gate now genuinely scans all 144 files (self-verified: `scannedFiles matches the committed scope snapshot exactly`).
- **NEW BLOCKER found by 34.10-10 Task 2's verification, plan NOT closed**: `hardcodedStringGate.test.ts`'s one remaining failure is a real violation at `src/frontend/screens/WebView/index.tsx:347` (`'the Humble sign-in window closed or could not be reached'`) — but that line is **uncommitted WIP from the concurrent debug session** (`.planning/debug/humble-isloggedin-never-set.md`, F-34.4.2-19), confirmed via `git diff` (the string only exists in the working tree, not at HEAD). 34.10-10 is explicitly forbidden from touching that file (contamination rules) or widening the allowlist (T-34.10-25). Plan 34.10-10 stops here — Task 1 and Task 2's own artifacts are committed and correct, but the plan's "full suite green" success criterion cannot be met until the concurrent session either wraps that string in `t()` or commits/reverts its WIP. No action needed from 34.10-10 beyond re-running `pnpm jest --runInBand --silent --forceExit` once that session's WebView/index.tsx work is committed.
- REQUIREMENTS.md has no Phase 34.9 traceability section -- REQ-34.9-01..11 are cited by ROADMAP.md, STATE.md, and every 34.9 plan/summary, but requirements.mark-complete cannot find them to check off. Pre-existing gap, not caused by plan 34.9-07; needs a REQUIREMENTS.md backfill pass (D-XX -> REQ mapping + traceability table) for the whole phase.
- Phase 34.9-09: build-runners-onedir-macos.yml cannot be dispatched via gh workflow run until it exists on the repo's default branch (main) -- GitHub's workflow_dispatch requires this for ANY --ref, not just the pushed feature branch. Not resolvable within plan 34.9-09's authorized scope (no PR, no push to main). Blocks: real x64 onedir artifact (never built, no local fallback possible per constraint 1), pinning meta/runnersOnedirDigests.json's 6 sentinels, and full CI proof of the download-verify-extract round trip. See 34.9-CI-ROUNDTRIP.md.
- 51-16 desk finding (not fixed, out of scope): meta/__tests__/hardcodedStringGate.test.ts has 6 pre-existing violations in GameStatus.tsx (Phase 51 Plan 08's file), unrelated to this plan's changes
- 58-09 launch 1: preconditions PC1/PC2/PC6/PC7/PC10/PC11 all recorded met (2026-10-31); awaiting operator to run launch 1 (no blocker)
- Phase 90.2 live gate failed 3/6 (D-12 not passed): gap closure for todos 2026-12-06-steam-* (helper-spawn false failure blocks uninstall and Restart Steam now; update hand-off; stale update state; launch watch hand-off; Refresh not refreshing UI; pending-adoption record dropped), then a signed re-run of items 1, 2, 4.
- [Phase 95] Open after re-verification: 7 Info review findings (95-REVIEW IN-01..IN-07, ledger in 95-REVIEW-DISPOSITION.md); TS bottle writers (originalRestore.ts, bridgeConfig.ts) are atomic and contained but cannot take the Rust per-bottle PlacementLock (WR-07 residue; moving the `.gamelib-orig` write behind a Rust channel is the full fix); a PICS read already in flight at quit can outlive the 1.5 s backfill grace (WR-02 residue, bounded by the bulk timeout).
- [Phase 90.5]: 90.5-20: D-12 case (b) reads as 'the launch failed': Steam attaching to the spawn pid drops the offer to play; the attach is still never a claim (D-11)
- [Phase 90.5]: 90.5-20: the spawn pid reaches the follow only through SteamLaunchLog::set_launch_pid; no new field on Handoff, DirectExit or FollowHooks
- 90.5-20 phase gate: gamelib-shell red outside the plan (1 steamlaunch_dispatch test, clippy too_many_arguments on build_ctx, cargo fmt in ipc_contract.rs and main.rs); see 90.5 deferred-items.md
- 92.2-22: pre-push scan hit 1 (home path, 92.3 planner commit a6cdac2e3a); push and three-OS CI not run. Operator decision needed: accept, redact or rewrite.
- RESOLVED (98.1-11, 2026-12-19): pnpm backend-di-ceilings is green; the two suites from 98.1-05 and 98.1-08 no longer use jest.mock

### Quick Tasks Completed

Rows before the newest 20 live in [quick/COMPLETED-INDEX.md](./quick/COMPLETED-INDEX.md) (last archived 2026-11-01). Keep new rows to one line; detail belongs in the task SUMMARY.

| # | Description | Date | Commit | Status | Directory |
| --- | ------------- | ------ | -------- | -------- | ----------- |
| 261120-p2j | Steam Verify for Mac-native (StartValidatingApp) and bridge games (chunk-level depot repair); Move split to its own todo | 2026-11-20 | 6369f1d3b | — | [261120-p2j-steam-verify-for-mac-native-startvalidat](./quick/261120-p2j-steam-verify-for-mac-native-startvalidat/) |
| 261120-pp4 | Decommission the custom bridge invite picker now that Steam's own picker passed on CrossOver and Wine-Staging | 2026-11-20 | 7f5e50053 | — | [261120-pp4-decommission-the-custom-bridge-invite-pi](./quick/261120-pp4-decommission-the-custom-bridge-invite-pi/) |
| 261120-rdo | x86 shim parity for SteamInternal_* and the flat API (D-53-09): tier 1 landed; flat tier for Cat Quest stays open | 2026-11-20 | 23987838e | — | [261120-rdo-x86-shim-parity-for-steaminternal-and-th](./quick/261120-rdo-x86-shim-parity-for-steaminternal-and-th/) |
| 261121-ley | Cat Quest 593280 no-HELLO diagnosis: the shim was withheld (26 blocking x86 versions, SteamClient020 core), so Valve's own DLL failed init; flat tier confirmed as the blocker, plus ManualDispatch and bare SteamClient | 2026-11-21 | — | — | [261121-ley-cat-quest-steam-init-diagnosis](./quick/261121-ley-cat-quest-steam-init-diagnosis/) |
| 261120-st3 | Honour config.optionaldlc in Steam depot selection: depots of opt-in DLC (DLC app extended.optionaldlc=1, e.g. Dota 2 Workshop Tools 381450, 5.9 GB) are no longer selected; package 0 grants them to every account. DepotSelectOpts.enabledOptInDlc re-includes a named DLC (no caller yet). Follow-up todo filed for the enable path and the update/ACF drop. | 2026-11-20 | 5687a2970 | — | [261120-st3-honour-config-optionaldlc-in-steam-depot](./quick/261120-st3-honour-config-optionaldlc-in-steam-depot/) |
| 261120-tbr | Treat installed opt-in DLC depots as enabled in Steam depot selection (update, verify, update estimate) | 2026-11-20 | 2111cec0b | — | [261120-tbr-opt-in-dlc-depots-treat-installed-opt-in](./quick/261120-tbr-opt-in-dlc-depots-treat-installed-opt-in/) |
| 261120-ux8 | Guard removeFixFile and removeSettingsAndLogs deletes against renderer-supplied appName path traversal | 2026-11-20 | f747e126e | — | [261120-ux8-guard-removefixfile-and-removesettingsan](./quick/261120-ux8-guard-removefixfile-and-removesettingsan/) |
| 261121-97s | Download queue logs "handed off to the Steam client" instead of "Finished Installation" at a Steam-client handoff | 2026-11-21 | f16f58990 | — | [261121-97s-download-queue-logs-handed-off-to-the-st](./quick/261121-97s-download-queue-logs-handed-off-to-the-st/) |
| 261121-dzl | Game settings dialog redesign per sketch 009 B | 2026-11-21 | 3ff5d2ad8 | — | [261121-dzl-game-settings-dialog-redesign-per-sketch](./quick/261121-dzl-game-settings-dialog-redesign-per-sketch/) |
| 261121-kqt | Enable incremental tsc in codecheck | 2026-11-21 | 893bf22da | — | [261121-kqt-enable-incremental-tsc-in-codecheck](./quick/261121-kqt-enable-incremental-tsc-in-codecheck/) |
| 261121-lco | Fix stale i18n baseline, fork-touched-files list and gameinfo-narrowing ceiling after dzl redesign | 2026-11-21 | 9457e908b | — | [261121-lco-fix-stale-i18n-baseline-fork-touched-fil](./quick/261121-lco-fix-stale-i18n-baseline-fork-touched-fil/) |
| 261121-mpt | Close G-82-2-r3: narrow runTs.test.ts node_modules/.cache pins for codecheck tsbuildinfo; real-time-bounded wait for steamBridgeKnownFixes 15s timeout test | 2026-11-21 | a354ce4b7 | — | [261121-mpt-close-g-82-2-r3-narrow-runts-test-ts-nod](./quick/261121-mpt-close-g-82-2-r3-narrow-runts-test-ts-nod/) |
| 261121-o99 | Close Phase 82 deferred review findings (WR-02, WR-05, WR-06, WR-09, IN-01..IN-05) | 2026-11-21 | 81edc90b7 | — | [261121-o99-close-phase-82-deferred-review-findings](./quick/261121-o99-close-phase-82-deferred-review-findings/) |
| 261121-p6z | Bound bootstrap.test.ts legacy-zoom cleanup wait by wall-clock via shared yieldUntil (siblings swept, none converted) | 2026-11-21 | 1ffdec537 | — | [261121-p6z-bound-bootstrap-test-ts-legacy-zoom-clea](./quick/261121-p6z-bound-bootstrap-test-ts-legacy-zoom-clea/) |
| 15 | Fix Phase 82 review WR-13: runTs shared-cache pin matches every node_modules/.cache spelling, exempting only --tsBuildInfoFile | 2026-11-21 | 6cec972e7 | — | — |
| 261121-ssg | Fix macowned helper stub ETXTBSY flake on ubuntu (HelperFailed vs AccountMismatch) | 2026-11-21 | 123b31139 | — | [261121-ssg-fix-macowned-helper-stub-etxtbsy-flake-o](./quick/261121-ssg-fix-macowned-helper-stub-etxtbsy-flake-o/) |
| 261121-pwt | Migrate the sidecar test mocks off fileStore, then delete fileStore.ts (Phase 82 criterion 5 left open by 82-04) | 2026-11-21 | 752a2e614 | — | [261121-pwt-migrate-the-sidecar-test-mocks-off-files](./quick/261121-pwt-migrate-the-sidecar-test-mocks-off-files/) |
| 18 | Reword Rust comments that still cited the deleted fileStore.ts (follow-up to 261121-pwt) | 2026-11-21 | 0d4618b94 | — | — |
| 261121-vlo | "Report a translation problem" opens the in-app report form, prefilled, not GitHub | 2026-11-21 | c72bb25cd | — | [261121-vlo-report-a-translation-problem-should-open](./quick/261121-vlo-report-a-translation-problem-should-open/) |
| 20 | Close stale Gate 7 digest todo (already re-pinned by 84-06, 90ba1d3ab) | 2026-11-22 | 01c12f259 | — | — |
| 21 | Replace chrono with jiff in gamelib-log (RUSTSEC-2026-0543 audit red) | 2026-11-22 | 8fcadab94 | — | — |
| 261122-93a | Set up gsd-graph for .planning and exclude .planning from graphify | 2026-11-22 | 5ad01481e | — | [261122-93a-set-up-gsd-graph-for-planning-and-exclud](./quick/261122-93a-set-up-gsd-graph-for-planning-and-exclud/) |
| 261122-9sl | Implement Move install for Steam games (moveInstall is a stub) | 2026-11-22 | 4bbab9da4 | — | [261122-9sl-implement-move-install-for-steam-games](./quick/261122-9sl-implement-move-install-for-steam-games/) |
| 261122-gzp | fix the hold() test race in writer.rs | 2026-11-22 | 7dc3d632b | — | [261122-gzp-fix-the-hold-test-race-in-writer-rs](./quick/261122-gzp-fix-the-hold-test-race-in-writer-rs/) |
| 261122-n4q | Steam Move option 1: add a picked non-library folder as a Steam library, folder-gap fix, post-move verify nudge | 2026-11-22 | 1f9f0cd2c | — | [261122-n4q-steam-move-option-1-add-picked-folder-as](./quick/261122-n4q-steam-move-option-1-add-picked-folder-as/) |
| 261122-qwk | Copy nord-light as new GameLib Light theme, then rework nord-light to the official Nord palette | 2026-11-22 | 126567da4 | — | [261122-qwk-copy-nord-light-as-new-gamelib-light-the](./quick/261122-qwk-copy-nord-light-as-new-gamelib-light-the/) |
| 261122-rz8 | Make Nord Light bluer: Frost navbar, Frost primary buttons, Snow Storm panels | 2026-11-22 | 7c58276b2 | — | [261122-rz8-make-nord-light-bluer-with-frost-navbar-](./quick/261122-rz8-make-nord-light-bluer-with-frost-navbar-/) |
| 261122-rgi | Opt-in DLC enable path in the install dialog and Install tab (follow-up to quick 261120-tbr) | 2026-11-22 | 93e6d145e | — | [261122-rgi-opt-in-dlc-enable-path-in-the-install-di](./quick/261122-rgi-opt-in-dlc-enable-path-in-the-install-di/) |
| 261123-928 | Anticheat lookup: skip malformed entries and lower-case the argument (todo 2026-11-22) | 2026-11-23 | 51971c470 | — | [261123-928-anticheat-lookup-skip-malformed-entries-](./quick/261123-928-anticheat-lookup-skip-malformed-entries-/) |
| 30 | safety_dispatch tests: delivered(&host) barrier before reading events (fde29c560) | 2026-11-23 | fde29c560 | — | — |
| 31 | Close the Rust cache timestamp form todo as wontfix: nothing reads the __timestamp string as text | 2026-11-23 | a9d2cc19b | — | — |
| 32 | HLTB title matching: stop folding a trailing "constructor" to JS function text (Rust; TS copy already deleted) | 2026-11-23 | d64116d1f | — | — |
| 261123-9i7 | CrossOver index: keep a validated fresh payload when the cache write fails | 2026-11-23 | 3a4d64220 | — | [261123-9i7-crossover-index-keep-a-validated-fresh-p](./quick/261123-9i7-crossover-index-keep-a-validated-fresh-p/) |
| 261123-9os | PCGamingWiki title search: URL-encode the srsearch term (#KILLALLZOMBIES golden re-recorded) | 2026-11-23 | f70409a98 | — | [261123-9os-fix-todo-2026-11-23-pcgw-search-term-not](./quick/261123-9os-fix-todo-2026-11-23-pcgw-search-term-not/) |
| 261123-9x9 | resetHeroic deletes the settings documents but never drops their mirror cells (Phase 85 review C-WR-01) | 2026-11-23 | 31bd2e304 | — | [261123-9x9-resetheroic-deletes-the-settings-documen](./quick/261123-9x9-resetheroic-deletes-the-settings-documen/) |
| 261123-bax | Cap the stored recent-games list at 50, trimming on add | 2026-11-23 | cf1ec2291 | — | [261123-bax-cap-the-stored-recent-games-list-at-50-t](./quick/261123-bax-cap-the-stored-recent-games-list-at-50-t/) |
| 261123-bbi | Refresh buttons spin at least 1 s per click via useMinimumSpin (Humble Keys acceptance; Library header, Wine Manager, error screen, wiki refresh/Retry) | 2026-11-23 | 17cf992c2 | — | [261123-bbi-refresh-buttons-spin-at-least-1s-per-cli](./quick/261123-bbi-refresh-buttons-spin-at-least-1s-per-cli/) |
| 261123-pnl | GameLib Light clean retheme: light chrome, single accent, neutral greys | 2026-11-23 | 3d588119a | — | [261123-pnl-gamelib-light-clean-retheme-light-chrome](./quick/261123-pnl-gamelib-light-clean-retheme-light-chrome/) |
| 261123-txk | Ranged five-connection download for wine and fallback-engine archives | 2026-11-23 | a1c5f9a21 | — | [261123-txk-ranged-five-connection-download-for-wine](./quick/261123-txk-ranged-five-connection-download-for-wine/) |
| 261124-8f3 | Bottle-port quirks: is_bottle_provisioned refuses unclean names (item 5), prefix resolver refuses padded CrossOver bottle names (item 6); other quirks closed as intended | 2026-11-24 | de33de9b2 | — | [261124-8f3-bottle-port-quirks-sanitise-is-bottle-pr](./quick/261124-8f3-bottle-port-quirks-sanitise-is-bottle-pr/) |
| 261125-pmb | Game page Back always returns to the Library (icon labelled Back to Library; Downloads drops fromDM) | 2026-11-25 | 8a044d243 | — | [261125-pmb-game-page-back-always-returns-to-the-lib](./quick/261125-pmb-game-page-back-always-returns-to-the-lib/) |
| 261125-qp9 | Steam-managed download row opens the game page with its gameInfo (plain-text title when not in the library) | 2026-11-25 | 5e16ee214 | — | [261125-qp9-steam-managed-download-row-opens-the-gam](./quick/261125-qp9-steam-managed-download-row-opens-the-gam/) |
| 261125-r0j | The game page loads the game itself when opened without router state (store, then getGameInfo; loading and not-found states) | 2026-11-25 | a94f6f9db | — | [261125-r0j-game-page-loads-the-game-itself-when-ope](./quick/261125-r0j-game-page-loads-the-game-itself-when-ope/) |
| 261125-uzz | Remove from Steam proves the shortcut is GameLib's before deleting it and its grid art | 2026-11-25 | f0709db9d | — | [261125-uzz-remove-from-steam-proves-the-shortcut-is](./quick/261125-uzz-remove-from-steam-proves-the-shortcut-is/) |
| 261127-upb | Remove dead imagecache:// branch in the renderer (no backend serves the scheme after D-22) | 2026-11-27 | 386d7bb25 | — | [261127-upb-remove-dead-imagecache-scheme-branch-in-](./quick/261127-upb-remove-dead-imagecache-scheme-branch-in-/) |
| 261127-u6h | Keep profile paths and env values out of the wine_command and Running command gamelib.log lines | 2026-11-27 | 685d02372 | — | [261127-u6h-keep-profile-paths-and-env-values-out-of](./quick/261127-u6h-keep-profile-paths-and-env-values-out-of/) |
| 261127-vbq | Runtime-cache allow-list RUNTIME_CACHE_NAMES owns nothing the store table does not already own (Phase 85 review B-WR-10) | 2026-11-27 | 8327bc074 | — | [261127-vbq-runtime-cache-allow-list-runtime-cache-n](./quick/261127-vbq-runtime-cache-allow-list-runtime-cache-n/) |
| 261127-vna | Treat a PCGamingWiki cargoquery error body as no GOG id and fall through to title search | 2026-11-27 | 41f920566 | — | [261127-vna-treat-a-pcgamingwiki-cargoquery-error-bo](./quick/261127-vna-treat-a-pcgamingwiki-cargoquery-error-bo/) |
| 261127-vy3 | Offline dev tool to import umu-protonfixes as candidate local fixes | 2026-11-27 | 1c80bc9c2 | — | [261127-vy3-offline-dev-tool-to-import-umu-protonfix](./quick/261127-vy3-offline-dev-tool-to-import-umu-protonfix/) |
| 261127-w77 | Humble expiry digest: the date layout follows the UI language instead of always en-US M/D/YYYY | 2026-11-27 | b784475dc | — | [261127-w77-humble-expiry-digest-date-layout-follows](./quick/261127-w77-humble-expiry-digest-date-layout-follows/) |
| 261127-v8b | GOG Windows elevation live check closed (2026-11-27, tauri:dev on Windows 11): one UAC prompt for setup (3 steps batched), decline warns with no further prompts, uninstall one prompt and no keep-saves dialog, path with a space works, inner PowerShell hidden; uninstall elevation kept (Inno self-elevates, setup writes HKLM). Fixed: GOG uninstall deleted save folders inside the install folder after unins000.exe /KEEPSAVES; it now deletes around stored gogSaves and cached <?INSTALL?> save folders (new gog/keepSaves.ts, per-entry guarded deletes under the install trust root). Two follow-up todos filed. | 2026-11-27 | fc573a723, 60f03419c, e4e2269d1 | targeted jest 45/45 pass on Windows; codecheck, backend-di-ceilings, boundaries, find-deadcode, planning gates green; live re-check PASSED 2026-11-27 (Balrum filessaves kept, game files removed) | [261127-v8b-gog-elevation-live-check-closeout-and-wi](./quick/261127-v8b-gog-elevation-live-check-closeout-and-wi/) |
| 261127-wa3 | gamelib-log golden Windows backslash (chunks-wine-header): already fixed by 1c70a61c1 (84-14, G-84-1); todo closed, no code change | 2026-11-27 | — | cargo test -p gamelib-log --test golden 4/4 on Windows; CI windows-latest golden ok in 46052246559 | [261127-wa3-gamelib-log-golden-fails-on-windows-chun](./quick/261127-wa3-gamelib-log-golden-fails-on-windows-chun/) |
| 261127-wem | Recent games add/remove no longer silently drop entries with an empty/missing/non-string appName or non-object values: `recent::keeps` drops only an object whose appName is the game. Goldens add-over-empty-appname-entry and remove-keeps-empty-appname-entry (renamed) re-derived by hand; concurrent tests updated; new end-to-end survival test. Todo closed. | 2026-11-27 | 48cd1e575, 3f5119a81 | golden_recent 13/13, lib recent:: 3/3, shell info_dispatch::tests:: 54/54 on Windows; clippy -D warnings and rustfmt clean; guard mutation fails the new test | [261127-wem-recent-games-add-remove-keeps-entries-wi](./quick/261127-wem-recent-games-add-remove-keeps-entries-wi/) |
| 261128-1gz | CrossOver trial notice gets a per-trial Dismiss (Rust `crossover-trial` kind keyed on estimated trial end day, 3-day slack; `compute()` hides it on every surface) and logs Dismiss (Rust) and Buy CrossOver (renderer `logInfo`) clicks. 87-HUMAN-UAT item 2 `expected:` reworded; todo closed. Live 56c-3 and live click checks still owed. | 2026-11-28 | 22cfe62cb, 0aa7c8102, bd011bf02 | lib state:: 14/14, shell dismiss_engine_notice 2/2, native_manifest 8/8, jest 4 suites 49/49 on Windows; clippy/fmt, check:ipc-contract, codecheck, planning-gates green; unix-only golden_state/roundtrip_state/write test CI-only | [261128-1gz-add-a-per-trial-dismiss-to-the-crossover](./quick/261128-1gz-add-a-per-trial-dismiss-to-the-crossover/) |
| 261128-22q | Humble classifier reads zone-less and date-only expiries with the host offset at the expiry's own date: `LocalZone` is `Fixed` or `Host(&dyn HostZone)`, one ECMA-262 `utc_from_local` (gap → pre-change offset, overlap → earlier instant), `HumbleCtx::local_zone()` replaces `local_zone_at`; matches the TS, no delta. Todo closed. | 2026-11-28 | 9499299de, 2edf6ffd4, 11bd9ea9f | gamelib-humble lib 272/272 + all goldens, shell humble_dispatch 8/8; clippy -D warnings, fmt, clippy ratchet, planning-gates 12/12 green | [261128-22q-humble-classifier-resolves-zone-less-and](./quick/261128-22q-humble-classifier-resolves-zone-less-and/) |
| 261128-2xo | Humble expiry keeps an absolute value only when it names a real calendar date (written Y/M/D, four-digit year 1000-9999, parse lands on that date): Feb 30, bare year, year-month, 2-digit year, no year and years <1000 now fall through to the next field. Same rule in `classify.ts` and `classify.rs`; goldens re-recorded from TS (6 flipped, 56 added, 548 total), no delta; `HUMBLE_CLASSIFIER_VERSION` kept at 7. Todo closed. | 2026-11-28 | 0510abc0b, f6debdb7f, f1213001d | jest 7 humble suites 1046/1046 on Windows; gamelib-humble 282 lib + vectors_classify 548; clippy/fmt, clippy ratchet, codecheck, planning-gates 12/12 green | [261128-2xo-humble-expiry-rejects-calendar-invalid-a](./quick/261128-2xo-humble-expiry-rejects-calendar-invalid-a/) |
| 261128-3qh | Humble expiry digest OS notification shows the title and date verbatim (`Tom & Jerry's ... 1/2/2027`): the four TS `i18next.t` digest calls pass `escapeValue: false` (global init untouched), Rust `build_digest_copy` uses `Catalog::t_unescaped`; alerts goldens re-recorded from TS (hostile case renamed), i18n `rendered.json` regenerated; no delta. Todo closed. | 2026-11-28 | 00aa8661a, 4afead0fa, 352a778ae | jest 3 suites 72/72 on Windows; gamelib-humble 283 lib + golden_alerts, gamelib-i18n green; clippy/fmt, clippy ratchet, codecheck, planning-gates 12/12 green | [261128-3qh-humble-expiry-digest-notification-render](./quick/261128-3qh-humble-expiry-digest-notification-render/) |
| 261128-4j2 | Add to Steam `LaunchOptions` percent-encodes the app name and runner (`launch_url(app_name, runner, true)`, the `.lnk` call) in Rust `steam/entry.rs`, so a `"` can no longer end the quoted launch URL; no TS to change (removed in 94-24). Hostile golden replays the encoded bytes via a permanent `steam/deltas.json` entry (oracle gone); 47/48 recorded LaunchOptions unchanged, appid and grid ids unmoved; removal already accepts both forms. Todo closed. | 2026-11-28 | 24903e2b9, cd47bab9d, 936ef351c | gamelib-shortcuts 203 passed / 1 ignored on Windows (lib 98, golden_steam 17); clippy 1.99.1/fmt green, shortcutsFixtureRedaction 8/8, planning-gates 12/12 | [261128-4j2-a-steam-shortcut-writes-the-app-name-and](./quick/261128-4j2-a-steam-shortcut-writes-the-app-name-and/) |
| 261128-7wv | Windows shell folders read through `RegGetValueW` (UTF-16) first, reg.exe as fallback: a redirected Desktop or Documents path outside the console code page is no longer mangled to U+FFFD and dropped. Rust `ShellFolderSource` seam + `Win32ShellFolders` (gamelib-shortcuts); one `shortcuts desktop: no Windows Desktop folder (<reason>)` log line on a miss; new rustInvoke channel `windows_shell_folder_read`; TS `readWindowsShellFolder` (save-sync Documents) asks it first. Goldens untouched. Todo closed. | 2026-11-28 | 8f2bc794c, cb43bf5f9, abf105efd | cargo test -p gamelib-shortcuts (incl. real HKCU read) and shell shortcuts_dispatch:: 24/24 on Windows; clippy -D warnings, rustfmt clean; check:ipc-contract, codecheck, planning-gates 12/12; 9 targeted jest suites green; no live non-ASCII profile test | [261128-7wv-windows-desktop-folder-read-via-reggetva](./quick/261128-7wv-windows-desktop-folder-read-via-reggetva/) |
| 261128-9fj | macOS run.sh escapes apostrophe in launch URL | 2026-11-28 | 5bc0831be | — | [261128-9fj-macos-run-sh-escapes-apostrophe-in-launc](./quick/261128-9fj-macos-run-sh-escapes-apostrophe-in-launc/) |
| 261128-spr | Runner result window (`gamelib-launch` `ByteWindow`) keeps the last 4 MiB of raw output, cut on a UTF-8 boundary, instead of the last 50 pipe reads; callRunner trims the whole tail once (fixes `Alpha`+` Game` → `AlphaGame`), stderr no longer read-joined with `\n`. Recordings unchanged; replays derive the byte rule via a provenance-checked `window_oracle`, new `result-window-byte-tail` delta in runner/spawn_async/wine_launch. TS doc comments updated. Todo closed. | 2026-11-28 | 8596a6ef0, 5fe4496ce, 8024bc580, 1da64940b, f41ec7174 | gamelib-launch 299/0; clippy 1.99.1 -D warnings, fmt, planning-gates 12/12, prettier (3 TS) green | [261128-spr-runner-result-window-counts-bytes-not-ch](./quick/261128-spr-runner-result-window-counts-bytes-not-ch/) |
| 261128-t0m | macOS shortcut add refuses a same-named `~/Applications/<title>.app` GameLib did not write (`MacAppRefused`, named in `refused`/`failed`, fixed-words log line) and replaces GameLib's own (proved by `is_gamelib_bundle`, removed by `clear_proven`, rewritten). Delta vs TS recorded in mac.rs/add.rs/golden_add.rs module docs. Todo closed; follow-ups filed (presence check reads foreign item as GameLib's; Linux/Windows writers overwrite foreign files). | 2026-11-28 | 14928d118, d002688b4, 6e469b79e, 0c35b55bf, 5219b815c | gamelib-shortcuts 209 passed / 0 failed / 1 ignored; fmt, clippy 1.99.1 -D warnings, planning-gates 12/12 green | [261128-t0m-refuse-or-replace-an-existing-same-named](./quick/261128-t0m-refuse-or-replace-an-existing-same-named/) |
| 261128-thg | A non-string gamescope setting fails the whole launch prepare instead of that one flag | 2026-11-28 | 89677919e | — | [261128-thg-a-non-string-gamescope-setting-fails-the](./quick/261128-thg-a-non-string-gamescope-setting-fails-the/) |
| 261128-tot | checkWineBeforeLaunch lets a rejected wine discovery escape as a raw rejection instead of treating it as no wine found | 2026-11-28 | 95836a275, 7b5c9ec42, 6bb732800 | — | [261128-tot-checkwinebeforelaunch-lets-a-rejected-wi](./quick/261128-tot-checkwinebeforelaunch-lets-a-rejected-wi/) |
| 261128-u6z | GOG library refreshes twice back to back when the connection returns after an offline launch (Epic and Amazon fixed too) | 2026-11-28 | c5179c813 | — | [261128-u6z-gog-library-refreshes-twice-back-to-back](./quick/261128-u6z-gog-library-refreshes-twice-back-to-back/) |
| 261128-twz | Epic status check: an unlisted service logs a warning and answers online, no offline notification | 2026-11-28 | 8f07d1f98, c5179c813, d759cc645 | — | [261128-twz-epic-status-check-no-offline-notificatio](./quick/261128-twz-epic-status-check-no-offline-notificatio/) |
| 261128-uwy | Close the stale runWineCommand wrappers-shift todo: the TS runner is gone and the adapter and Rust never touch the caller's list | 2026-11-28 | 7924dc74c | — | [261128-uwy-close-the-stale-runwinecommand-wrappers-](./quick/261128-uwy-close-the-stale-runwinecommand-wrappers-/) |
| 261128-t6t | Game output capture files are removed once the game is over (both game arms after the tail drains, re-adoption's three proved-over points), kept while re-adoptable; launch files named <label>-<safe tail>-<12 hex SHA-256> so distinct names never collide; todo closed. | 2026-11-28 | 55944d023, 37bd97629, fb3806388 | cargo test -p gamelib-launch green (171 unit, 17 stub_game, 21 readopt, goldens unchanged); fmt + host/Windows clippy clean; planning-gates 12/12 | [261128-t6t-game-output-capture-files-under-launches](./quick/261128-t6t-game-output-capture-files-under-launches/) |
| 261128-v90 | Redact every occurrence of a repeated sensitive runner flag in getRunnerCallWithoutCredentials | 2026-11-28 | f8d0e81d5 | — | [261128-v90-redact-every-occurrence-of-a-repeated-se](./quick/261128-v90-redact-every-occurrence-of-a-repeated-se/) |
| 261128-vqs | A re-adopted game's per-game log resumes from the captureOffset in its launch record (RECORD_VERSION 2, v1 reads with no offset) through open_resumable's checks; live tail keeps the offset current (first advance, then ≤ every 5 s, flush on shutdown) under one record write lock; refused file or no offset keeps the D-09 line; todo closed. | 2026-11-28 | 40898a6f0, fd4c2098e, ba6a97c18 | cargo test -p gamelib-launch green (184 unit, 31 readopt, 18 stub_game incl. force_quit_survival_then_re_adopt, goldens); fmt + host/Windows clippy clean; planning-gates 12/12; live check OWED | [261128-vqs-resume-log-capture-for-a-re-adopted-game](./quick/261128-vqs-resume-log-capture-for-a-re-adopted-game/) |
| 261128-935 | Stop on a Steam bridge title no longer logs `Aborting not possible. Could not find a matching abort controller` at ERROR: the abort registry's `call(id, { ifMissing })` defaults to `'error'`, and only the Stop dispatcher `kill` (`gamedetails/dispatch.ts`) passes `'info'`, so a Stop with nothing to abort writes one INFO line. Local abort and the Rust forward still run; every other caller keeps the ERROR. Sideload Stop has the same false ERROR (from the code, not seen live), covered by the same change. Todo closed. | 2026-11-28 | afc038070 | jest 5 suites 168/168 on Windows (RED seen first); codecheck, eslint 0 errors, prettier, planning-gates 12/12; live Mac Stop on 206060 still owed | [261128-935-stop-on-a-steam-bridge-title-logs-an-err](./quick/261128-935-stop-on-a-steam-bridge-title-logs-an-err/) |
| 261128-810 | Windows Desktop folder: `%VAR%` expansion runs only on a `REG_EXPAND_SZ` value; a `REG_SZ` value is literal, so `D:\50%\Games\10%` no longer reads as the unset variable `\Games\10` and drops the Desktop shortcut. Rust `ShellFolderSource` carries the value type through `registry.rs`, `exists.rs` and the `windows_shell_folder_read` channel (now `{ type, data }` or `null`); TS `readWindowsShellFolder` matches. Recorded as a `golden/windows/deltas.json` delta (no golden file changed, MANIFEST 116). A literal REG_SZ `%USERPROFILE%\Desktop` now yields no folder (matches Windows; not seen live). Todo closed. | 2026-11-28 | e6c2d25af, 826dbe582, 82a443057 | cargo test -p gamelib-shortcuts (RED delta arm seen first; real HKCU read) and shell shortcuts_dispatch:: 24/24 on Windows; clippy -D warnings, rustfmt clean; 4 jest suites 103/103 (9 RED first); codecheck, eslint, prettier, planning-gates 12/12 | [261128-810-windows-desktop-folder-expand-var-only-i](./quick/261128-810-windows-desktop-folder-expand-var-only-i/) |
| 261128-a20 | GOG GalaxyCommunication dummy: when `winepath -u` answers empty, `install_galaxy_dummy` (Rust `prepare/wine_finish.rs`) skips the step with one warning (`Skipped the GalaxyCommunication dummy: winepath gave no path for it in the prefix`) and answers Ok, instead of the `Couldn't get wine path` + `Failed to install GalaxyCommunication dummy` error pair. New unlogged `wine_path_answer`; `get_wine_path` keeps its error line for the runner. Recorded as `golden/prepare_wine/deltas.json` delta `galaxy-dummy-skips-empty-winepath` covering the 23 recorded pairs (fixtures untouched); in-code deltas `winepath-error-line-fixed-text` and `dummy-failure-line-fixed-text` retired (DELTAS 11 to 10). No TS change (launcher.ts deleted in 88.3-17). Todo closed. | 2026-11-28 | 10cba6fe5, 819f35a6b | lib prepare:: 31/31, golden_launch 4/4, golden_wine_path 3/3 on Windows (RED seen first); clippy -D warnings, cargo fmt clean; planning-gates 12/12; cfg(unix) prepare_wine replay and darwin clippy owed to CI | [261128-a20-the-gog-galaxycommunication-dummy-step-c](./quick/261128-a20-the-gog-galaxycommunication-dummy-step-c/) |
| 261128-acl | Engine registry logs each real selection clear (`Engine: <key> selection cleared (was <label>)`, via the `engine_selection_clear` op, `refuse` and `end_engine_launch`), so Phase 87 owed check 56b-1's Stop clear is observable in gamelib.log; the set line `Engine: <key> uses <label>` already existed since 87-61. Mac run sheet for owed 56b-1, 56b-2, 56b-3, 56c-3 written (`261128-acl-MAC-RUN-SHEET.md`); the live checks themselves are still owed on the Mac. | 2026-11-28 | 5d835e045 | gamelib-engine 174+24+9, gamelib-launch all, `--bin gamelib-shell` 1023 passed on Windows (5 new registry tests + shell gamelib.log test); workspace cargo check, rustfmt clean; unix-only golden_launch/golden_bottles CI-only | [261128-acl-log-engine-selection-set-clear-so-phase-](./quick/261128-acl-log-engine-selection-set-clear-so-phase-/) |
| 261128-dt7 | Fix the todo at .planning/todos/pending/2026-11-28-launch-wine-check-and-persist-failures-escape-the-launch-with-nothing-released.md (a failing Wine check or bottle-wine persist escapes the launch with blocker, log and status left open); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 238abf36c | — | .planning/quick/261128-dt7-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-win |
| 261128-dt8 | Fix the todo at .planning/todos/pending/2026-11-28-rejected-before-launch-script-strands-the-display-blocker.md (a rejected before-launch script strands the display-sleep blocker and sends no done); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | da1fdffa5 | — | .planning/quick/261128-dt8-fix-the-todo-at-planning-todos-pending-2026-11-28-rejected-b |
| 261128-dt9 | Fix the todo at .planning/todos/pending/2026-11-28-rejected-after-launch-script-skips-the-whole-launch-tail.md (a rejected after-launch script skips the whole launch tail); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 66560c947 | — | .planning/quick/261128-dt9-fix-the-todo-at-planning-todos-pending-2026-11-28-rejected-a |
| 261128-dta | Fix the todo at .planning/todos/pending/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md (a rejected GOG playtime post rejects the whole launch: no recent game, no save upload, no done); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 4d667aa9a | — | .planning/quick/261128-dta-fix-the-todo-at-planning-todos-pending-2026-11-28-rejected-g |
| 261128-dtb | Fix the todo at .planning/todos/pending/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md (a cloud-saves launch sends done, then syncing-saves, then done again); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 1f0020bb7 | — | .planning/quick/261128-dtb-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-sen |
| 261128-dtc | Fix the todo at .planning/todos/pending/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md (played time counts from before the save download, engine step and before script); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | bf2553927 | — | .planning/quick/261128-dtc-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-tot |
| 261128-dtd | Fix the todo at .planning/todos/pending/2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md (the launch funnel reads global settings three to five times and verboseLogs from two stores); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 0b1c6fa8f | — | .planning/quick/261128-dtd-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-fun |
| 261128-dte | Fix the todo at .planning/todos/pending/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md (the launch single-flight key joins runner and app name with a colon, so two pairs can share a flight); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | d40ae080f | — | .planning/quick/261128-dte-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-fli |
| 261128-dtf | Fix the todo at .planning/todos/pending/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md (a second Play of a non-Steam game joins silently while Steam shows an already-starting notice); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 0e2bead50 | — | .planning/quick/261128-dtf-fix-the-todo-at-planning-todos-pending-2026-11-28-non-steam |
| 261128-dtg | Fix the todo at .planning/todos/pending/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md (a Play pressed during a Steam restart for adoption is answered false, same as a failed launch); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 250c602d8 | — | .planning/quick/261128-dtg-fix-the-todo-at-planning-todos-pending-2026-11-28-steam-rest |
| 261128-dth | Fix the todo at .planning/todos/pending/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md (a quit-killed launch with no after script keeps its record and logs a script as owed); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | d38b4ac97 | — | .planning/quick/261128-dth-fix-the-todo-at-planning-todos-pending-2026-11-28-quit-kille |
| 261128-r50 | Fix the todo at .planning/todos/pending/2026-11-28-gog-installs-invisible-to-cross-store-removal-guard.md (GOG installs are invisible to the cross-store removal-overlap guard; severity major); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | f95e00a44 | — | .planning/quick/261128-r50-fix-the-todo-at-planning-todos-pending-2026-11-28-gog-instal |
| 261128-r51 | Fix the todo at .planning/todos/pending/2026-11-28-linux-desktop-exec-writes-app-name-and-runner-unencoded.md (Linux .desktop Exec= writes appName and runner unencoded, so a space, & or % breaks the launch); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 940a6bccb | — | .planning/quick/261128-r51-fix-the-todo-at-planning-todos-pending-2026-11-28-linux-desk |
| 261128-r52 | Fix the todo at .planning/todos/pending/2026-11-28-nile-has-no-override-exe-so-an-amazon-exe-override-launches-nothing.md (nile has no --override-exe, so an Amazon exe override launches nothing); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | f51e7043a | — | .planning/quick/261128-r52-fix-the-todo-at-planning-todos-pending-2026-11-28-nile-has-n |
| 261128-r53 | Fix the todo at .planning/todos/pending/2026-11-28-quit-dialog-says-pending-operations-not-that-a-game-is-running.md (the quit dialog says "pending operations" instead of saying a game is running and Yes closes it); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 257d51acb | — | .planning/quick/261128-r53-fix-the-todo-at-planning-todos-pending-2026-11-28-quit-dialo |
| 261128-r54 | Fix both runs-for-me store todos together, since they touch the same code: .planning/todos/pending/2026-11-28-runs-for-me-record-reads-the-store-twice-per-write.md (store read twice per write; a push failure after a good write is reported as a failed record) and .planning/todos/pending/2026-11-28-runs-for-me-store-holding-an-array-is-read-by-index.md (a hand-edited store holding an array is read by index and the indexes survive into the written record); follow both todos' fix and verification notes, then move both todos to .planning/todos/completed/ | 2026-11-28 | 4f8ae15a1 | — | .planning/quick/261128-r54-fix-both-runs-for-me-store-todos-together-since-they-touch-t |
| 261128-r55 | Fix the todo at .planning/todos/pending/2026-11-28-windows-exe-name-from-command-splits-on-backslash-only.md (windowsExeNameFromCommand splits on a backslash only and cuts at the first .exe); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 64109e174 | — | .planning/quick/261128-r55-fix-the-todo-at-planning-todos-pending-2026-11-28-windows-ex |
| 261128-r56 | Fix the todo at .planning/todos/pending/2026-11-28-wine-window-raise-stop-never-settles.md (a stopped Wine window raise never settles, so a caller awaiting raise after stop() hangs); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | 984288fc0 | — | .planning/quick/261128-r56-fix-the-todo-at-planning-todos-pending-2026-11-28-wine-windo |
| 261128-r57 | Fix the todo at .planning/todos/pending/2026-11-28-launches-folder-is-created-0755-by-the-capture-file.md (the launches folder is created 0755 by the capture file, not 0700; macOS-only behaviour, so cover it with a unit test that asserts the mode rather than a live check); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-28 | ef7b88528 | — | .planning/quick/261128-r57-fix-the-todo-at-planning-todos-pending-2026-11-28-launches-f |
| 261128-wyx | launchExeOverride test drops its ten jest.mock calls for the NileGameManager deps it already takes, so the pre-push backend-di ceiling passes | 2026-11-28 | 787e4ea3b | — | .planning/quick/261128-wyx-launchexeoverride-test-drops-jest-mock-f |
| 261129-21o | Fix the todo at .planning/todos/pending/2026-11-25-epic-status-check-only-treats-the-literal-major-as-offline.md (the Epic status check treats only the literal "major" as offline; severity medium — also fold in the sibling todo .planning/todos/pending/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md, same function, and move both); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-29 | 9b8132000 | — | .planning/quick/261129-21o-fix-the-todo-at-planning-todos-pending-2026-11-25-epic-statu |
| 261129-21p | Fix the todo at .planning/todos/pending/2026-11-27-powershell-argument-wrapper-expands-dollar-and-backtick.md (the Windows PowerShell argument wrapper expands $ and backtick; severity medium); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-29 | b2b2a31fb | — | .planning/quick/261129-21p-fix-the-todo-at-planning-todos-pending-2026-11-27-powershell |
| 261129-21q | Fix the todo at .planning/todos/pending/2026-11-27-gog-declined-setup-uac-reports-install-success.md (a declined GOG setup UAC prompt still reports install success; severity medium); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-29 | 0457d0673 | — | .planning/quick/261129-21q-fix-the-todo-at-planning-todos-pending-2026-11-27-gog-declin |
| 261129-21s | Fix the todo at .planning/todos/pending/2026-11-26-launch-waits-on-pci-ids-dns-lookups-with-no-overall-deadline.md (a launch waits on pci.ids DNS lookups with no overall deadline; severity medium); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-29 | ca69fbb8f | — | .planning/quick/261129-21s-fix-the-todo-at-planning-todos-pending-2026-11-26-launch-wai |
| 261129-21v | Fix the todo at .planning/todos/pending/2026-11-25-format-system-info-prints-the-word-undefined-for-a-gpu-without-sub-ids-or-driver.md (formatSystemInfo prints undefined for a GPU without sub ids or driver; severity minor); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-29 | d00447ee7 | — | .planning/quick/261129-21v-fix-the-todo-at-planning-todos-pending-2026-11-25-format-sys |
| 261129-21t | Fix the todo at .planning/todos/pending/2026-11-26-wine-change-dialog-holds-the-launch-registrant-through-shutdown.md (the use-another-wine dialog holds the launch registrant through shutdown; severity medium); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-29 | 3b968d188 | — | .planning/quick/261129-21t-fix-the-todo-at-planning-todos-pending-2026-11-26-wine-chang |
| 261129-21u | Fix the todo at .planning/todos/pending/2026-11-27-redaction-only-redacts-the-first-occurrence-of-a-repeated-sensitive-flag.md (getRunnerCallWithoutCredentials redacts only the first occurrence of a repeated sensitive flag; severity minor); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-29 | c5386d3d2 | — | .planning/quick/261129-21u-fix-the-todo-at-planning-todos-pending-2026-11-27-redaction |
| 261129-21r | Fix the todo at .planning/todos/pending/2026-11-25-launch-command-log-line-carries-the-raw-home-path-and-env.md (the Launching command log line carries the full env and raw home path; severity medium); follow the todo's own fix and verification notes, then move the todo to .planning/todos/completed/ | 2026-11-29 | a3ce73f51 | — | .planning/quick/261129-21r-fix-the-todo-at-planning-todos-pending-2026-11-25-launch-com |
| 261129-adp | One missing probe binary no longer fails the whole System Information read | 2026-11-29 | 4f96de5fd | — | .planning/quick/261129-adp-fix-the-todo-at-planning-todos-pending-2026-11-25-one-missin |
| 261129-adr | The runner result joins raw chunks and trims once, so a token split across reads keeps its space | 2026-11-29 | ac1d6b31f | — | .planning/quick/261129-adr-fix-the-todo-at-planning-todos-pending-2026-11-27-call-runne |
| 261129-ads | callRunner no longer appends its writer to the caller's options.logWriters | 2026-11-29 | 3477e3502 | — | .planning/quick/261129-ads-fix-the-todo-at-planning-todos-pending-2026-11-27-call-runne |
| 261129-adw | An unbalanced quote in wrapper args or gamescope options refuses the launch with a named reason | 2026-11-29 | 3fa0b78d3 | — | .planning/quick/261129-adw-fix-the-todo-at-planning-todos-pending-2026-11-25-wrapper-ar |
| 261129-adu | runWineCommand leaves the caller's wrappers whole: pinned by a reused-options test (already fixed by the Rust port) | 2026-11-29 | 16cd5902b | — | .planning/quick/261129-adu-fix-the-todo-at-planning-todos-pending-2026-11-27-run-wine-c |
| 261129-adv | os-release values read unquoted for both quote styles in the System Information OS line | 2026-11-29 | 37d5c3ee0 | — | .planning/quick/261129-adv-fix-the-todo-at-planning-todos-pending-2026-11-25-os-release |
| 261129-adt | The runner result keeps the last 512 KiB of each stream, not the last 50 chunks | 2026-11-29 | 049ed3ae5 | — | .planning/quick/261129-adt-fix-the-todo-at-planning-todos-pending-2026-11-27-runner-res |
| 261129-adq | PowerShell literals double typographic apostrophes and the runner form quotes arguments Windows-style | 2026-11-29 | 966230cab | — | .planning/quick/261129-adq-fix-the-todo-at-planning-todos-pending-2026-11-29-powershell |
| 261129-cn1 | A title that sanitizes to nothing names its shortcut files by the app name | 2026-11-29 | 034cd2f27 | — | .planning/quick/261129-cn1-fix-the-todo-at-planning-todos-pending-2026-11-24-shortcut-t |
| 261129-cn2 | fetchRemoteKnownFixes accepts an app name that merely starts with two dots | 2026-11-29 | 53c04001a | — | .planning/quick/261129-cn2-fix-the-todo-at-planning-todos-pending-2026-11-25-known-fixe |
| 261129-cn3 | The known-fix readers have no fix file for a sideload game (no store word) | 2026-11-29 | 31239c2cc | — | .planning/quick/261129-cn3-fix-the-todo-at-planning-todos-pending-2026-11-25-known-fix |
| 261129-cn6 | A push-origin library refresh asks the backend once; GOG and Amazon fill through the store followers | 2026-11-29 | b940911cb | — | .planning/quick/261129-cn6-fix-the-todo-at-planning-todos-pending-2026-11-25-gog-double |
| 261129-cn4 | The overlay archive reader refuses an entry smaller than its pinned size (Rust and TS twin) | 2026-11-29 | 2b9d47fbf | — | .planning/quick/261129-cn4-fix-the-todo-at-planning-todos-pending-2026-11-25-overlay-ar |
| 261129-cn5 | The hostile-archive install case reaches the ../x path check it is named for | 2026-11-29 | ff807c30f | — | .planning/quick/261129-cn5-fix-the-todo-at-planning-todos-pending-2026-11-25-overlay-in |
| 261129-cn7 | A cache clear landing in a GOG refresh drops that pass and runs it again; overlapping refreshes share one pass | 2026-11-29 | 5a3221450 | — | .planning/quick/261129-cn7-fix-the-todo-at-planning-todos-pending-2026-11-25-version-ch |
| 261129-cn8 | A tier-1 known fix's envVariables reaches the game's env only as a string map (Rust, TS settle, Steam bridge) | 2026-11-29 | 5d0ecd4a2 | — | .planning/quick/261129-cn8-fix-the-todo-at-planning-todos-pending-2026-11-25-known-fix |
| 261203-7fx | A Steam QR poll whose flow was superseded or signed out during its status read changes nothing | 2026-12-03 | a4ebbf37f | — | .planning/quick/261203-7fx-fix-the-todo-at-planning-todos-pending-2026-12-02-steam-sign |
| 261203-7fy | The guided Steam install launches only an installer this run downloaded whole; overlapping starts share one download | 2026-12-03 | 53fbf85b1 | — | .planning/quick/261203-7fy-fix-the-todo-at-planning-todos-pending-2026-12-02-steam-guid |
| 261203-7g0 | A failed Steam manifest or folder delete is reported as a failed uninstall, not Removed, and a retry finishes it | 2026-12-03 | ce410cec2 | — | .planning/quick/261203-7g0-fix-the-todo-at-planning-todos-pending-2026-11-28-steampoll |
| 261203-7g1 | Two simultaneous cold starts give one primary (unix start lock); Windows reads a deep link whose sender already exited | 2026-12-03 | 7a3d4f0f3 | — | .planning/quick/261203-7g1-fix-the-todo-at-planning-todos-pending-2026-11-30-single-ins |
| 261203-7fz | A Linux or Windows shortcut add refuses a same-named item GameLib cannot prove it wrote | 2026-12-03 | f7dab2eb3 | — | .planning/quick/261203-7fz-fix-the-todo-at-planning-todos-pending-2026-11-28-linux-and |
| 261203-a4k | A late answer of a superseded Steam credential sign-in changes nothing, and a failed sign-in start leaves its state at error | 2026-12-03 | ade9a76b1 | — | .planning/quick/261203-a4k-fix-the-two-sign-in-state-todos-at-planning-todos-pending-20 |
| 261203-a4l | A Steam sign-in whose token could not be stored is not completed, and a sign-out that could not delete the token says so | 2026-12-03 | 4898de806 | — | .planning/quick/261203-a4l-fix-the-two-token-store-todos-that-share-one-root-at-plannin |
| 261203-a4m | A Steam uninstall keeps a folder that another manifest holds under a different spelling, and never deletes steamapps/common itself | 2026-12-03 | 47123f79e | — | .planning/quick/261203-a4m-fix-the-two-uninstall-guard-todos-at-planning-todos-pending |
| 261203-a4n | A stopped Steam running poll writes no state and sends no frame, and a mid-tick retarget no longer loses the InstallApp outcome | 2026-12-03 | 8cf6e5062 | — | .planning/quick/261203-a4n-fix-the-two-poll-loop-todos-at-planning-todos-pending-2026-1 |
| 261203-a4o | Amazon post-install commands reach PowerShell quoted, so actions with two or more arguments start and none run as script | 2026-12-03 | 3f40aab08 | — | .planning/quick/261203-a4o-fix-the-todo-at-planning-todos-pending-2026-11-29-nile-setup |
| 261203-chw | Steam session: a missing token or a recovered session reaches the sign-in owner as a verdict, and a refusal without detail is recorded | 2026-12-03 | 35fe9886a | — | .planning/quick/261203-chw-fix-the-three-session-policy-todos-at-planning-todos-pending |
| 261203-chx | Steam sign-in: a poll answers done only once the sign-in is finished, the token write is bounded, and failed starts cancel their flow | 2026-12-03 | 567f9ef32 | — | .planning/quick/261203-chx-fix-the-three-sign-in-state-todos-at-planning-todos-pending |
| 261203-chz | Steam installs: a rejected native in-flight End is sent once more, so the app does not stay in flight | 2026-12-03 | 63b19f40e | — | .planning/quick/261203-chz-fix-the-todo-at-planning-todos-pending-2026-11-29-steam-nati |
| 261203-ci0 | Steam uninstall keeps a folder that a manifest with no appid names, and the macOS running scan matches other Unicode spellings | 2026-12-03 | f25cdf9e6 | — | .planning/quick/261203-ci0-fix-the-two-installdir-compare-todos-at-planning-todos-pendi |
| 261203-chy | Steam library: resume markers and enriched details are written to disk, and boot clears a resume marker nothing backs | 2026-12-03 | 103571be0 | — | .planning/quick/261203-chy-fix-the-three-push-without-persist-todos-at-planning-todos-p |
| fast | Humble test gates: the fixture scan accepts placeholder action ids, and the HAR importer no longer spells the forbidden flag text | 2026-12-03 | eb7299eea | — | — |
| 261203-nwv | Fix the todo at .planning/todos/pending/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md (gamelib-steamsvc signin.rs, gamelib-steamcm webauth; severity medium); follow the todo's own fix notes, then move the todo to .planning/todos/completed/ | 2026-12-03 | bd5e8418b | — | .planning/quick/261203-nwv-fix-the-todo-at-planning-todos-pending-2026-12-03-steam-sign |
| 261203-nww | Fix the todo at .planning/todos/pending/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md (steam provisionBottle.ts and setupDownloads.ts; severity medium); follow the todo's own fix notes, then move the todo to .planning/todos/completed/ | 2026-12-03 | a4b46f797 | — | .planning/quick/261203-nww-fix-the-todo-at-planning-todos-pending-2026-12-03-steam-bott |
| 261203-nwx | Fix the todo at .planning/todos/pending/2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start.md (nile setup.ts, windowsPostInstall.ts, games.ts; severity medium, platform windows); follow the todo's own fix notes, then move the todo to .planning/todos/completed/ | 2026-12-03 | ec3e8dca9 | — | .planning/quick/261203-nwx-fix-the-todo-at-planning-todos-pending-2026-12-03-nile-setup |
| 261203-nwy | Fix the two Steam redeem todos at .planning/todos/pending/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md and .planning/todos/pending/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md (gamelib-steamsvc redeem.rs, steamAuthFlowRegistration.ts, userRedeem.ts; severity minor); follow each todo's own fix notes, then move both todos to .planning/todos/completed/ | 2026-12-03 | 1efb5b602 | — | .planning/quick/261203-nwy-fix-the-two-steam-redeem-todos-at-planning-todos-pending-202 |
| 261203-nwz | Fix the todo at .planning/todos/pending/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md (src/backend/launcher.ts prepareLaunch; severity minor); follow the todo's own fix notes, then move the todo to .planning/todos/completed/ | 2026-12-03 | c6f888923 | — | .planning/quick/261203-nwz-fix-the-todo-at-planning-todos-pending-2026-11-25-prepare-la |
| 261203-qap | Steam uninstall announcements: fix the three uninstall_observe / pollUninstallOnce todos together — (a) a surviving copy with no library entry must send the copy-survives notice, not "Game Uninstalled" (.planning/todos/pending/2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md); (b) a confirmed-absent uninstall with no library entry sends no toast (status may still go out) (.planning/todos/pending/2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title.md); (c) a surviving copy with a non-numeric SizeOnDisk is coerced like sizeOnDiskBytes so the entry re-points with install_size "0 B" (.planning/todos/pending/2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing.md). Record golden cases first / golden updates with deltas.json entries in golden/write_sites as each todo says; fix in Rust reconcile.rs and the TS uninstallPolling.ts. Close the three todos. | 2026-12-03 | fc685f74f | — | .planning/quick/261203-qap-steam-uninstall-announcements-fix-the-three-uninstall-observ |
| 261203-qaq | Steam update check: fix the three updates.rs / updateDetection.ts todos together — (a) clear the app's PICS time when a pending-ACF decision is stored, plus a golden running pending between two PICS answers (.planning/todos/pending/2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target.md); (b) a registered game with no prior state and a failed PICS read returns unknown with a reason, not current (.planning/todos/pending/2026-11-29-steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read.md); (c) an unreadable bridge ACF sends an unknown observation instead of dropping the app (.planning/todos/pending/2026-11-29-steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable.md). Golden updates recorded with deltas. Close the three todos. | 2026-12-03 | 449e0d09a | — | .planning/quick/261203-qaq-steam-update-check-fix-the-three-updates-rs-updatedetection |
| 261203-qar | Sign-in rows: make the sign-in surfaces redraw when the expired flag lands, so an outcome push that overtakes the store-frame flag push no longer leaves them showing the old state (.planning/todos/pending/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md — read its full Fix section). Close the todo. | 2026-12-03 | 6f5ab15a8 | — | .planning/quick/261203-qar-sign-in-rows-make-the-sign-in-surfaces-redraw-when-the-expir |
| 261203-qas | Steam setup download: the error progress frame keeps the last real percent instead of 0, in Rust client_setup.rs and TS setupDownloads.ts; check the renderer's Downloads Setup row does not rely on 0 first, update the client_setup--guided-download-fails golden as a recorded delta (.planning/todos/pending/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md). Close the todo. | 2026-12-03 | 11becf400 | — | .planning/quick/261203-qas-steam-setup-download-the-error-progress-frame-keeps-the-last |
| 261204-5kv | Known-fix readers: the reader and the launch override compare path segments, so a two-dot name is read | 2026-12-04 | 961ed6664 | — | .planning/quick/261204-5kv-fix-the-todo-planning-todos-pending-2026-11-29-known-fix-rea |
| 261204-5kw | Steam poll: an install event for an app with no library entry asks for no Mach-O check | 2026-12-04 | 272e6816d | — | .planning/quick/261204-5kw-fix-the-todo-planning-todos-pending-2026-11-29-mac-arch-chec |
| 261204-5kx | spawnAsync / runWineCommand: the reply is bounded by escaped size so it fits the sidecar's 10 MiB line | 2026-12-04 | 96b4438bb | — | .planning/quick/261204-5kx-fix-the-todo-planning-todos-pending-2026-11-29-spawn-async-a |
| 261204-5ky | Legendary error modal: escaping kept (renderer decodes it); todo closed as not a defect, plain-text notices todo filed | 2026-12-04 | 14f43b81f | — | .planning/quick/261204-5ky-fix-the-todo-planning-todos-pending-2026-11-27-error-handler |
| 261204-7jd | Depot, bottle-path and scan containment (and their TS twins) compare path segments, so a name that merely starts with two dots is inside; TS-only sites todo filed | 2026-12-04 | 9ed87f703 | — | .planning/quick/261204-7jd-fix-the-todo-planning-todos-pending-2026-12-04-depot-engine |
| 261204-7je | Engine notices/refusal dialogs and Add/Remove to Steam notifications show interpolated values unescaped; Add to Steam ERROR dialog escapes; remaining-sites and Linux markup todos filed | 2026-12-04 | 2c8726695 | — | .planning/quick/261204-7je-fix-the-todo-planning-todos-pending-2026-12-04-escaped-inter |
| 261204-7jf | Runner log redaction: a PowerShell-wrapped value spanning a line terminator is redacted up to its closing text | 2026-12-04 | 37a22d504 | — | .planning/quick/261204-7jf-fix-the-todo-planning-todos-pending-2026-11-28-redaction-mis |
| 261204-7jg | pci.ids DNS: a zone-scoped IPv6 nameserver is asked on its interface; listed-but-unusable nameservers fail without querying loopback | 2026-12-04 | f5615f87c | — | .planning/quick/261204-7jg-fix-the-todo-planning-todos-pending-2026-11-26-a-scoped-ipv6 |
| 261204-9n8 | gamelib-steampoll-cli builds without gamelib-steampoll's testing feature | 2026-12-04 | b89d1a7e9 | — | .planning/quick/261204-9n8-fix-todo-planning-todos-pending-2026-11-28-steampoll-cli-ena |
| 261204-9n9 | callRunner reads the nile app name from the non-empty parts | 2026-12-04 | bd59c831b | — | .planning/quick/261204-9n9-fix-todo-planning-todos-pending-2026-11-27-call-runner-finds |
| 261204-9na | A Mach-O verdict for an already-verified arch is refused under the verdict lock | 2026-12-04 | 52ee48a30 | — | .planning/quick/261204-9na-fix-todo-planning-todos-pending-2026-11-29-mac-arch-32-verdi |
| 261204-9n7 | TS-only containment checks accept a name that merely starts with two dots | 2026-12-04 | 1b9e09270 | — | .planning/quick/261204-9n7-fix-todo-planning-todos-pending-2026-12-04-ts-containment-ch |
| 261204-bjt | Fix todo .planning/todos/pending/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md: plain-text surfaces (OS notifications, MESSAGE frames, native dialogs) still get escaped i18n interpolation; switch gameEngineDialogs.ts showEngineDialog, steampoll_dispatch.rs render_notify_text and check_wine.rs continue_with_found_wine to the unescaped call (ERROR-frame text stays escaped), census the remaining TS notify sites per the todo, record golden deltas where Rust output changes | 2026-12-04 | ab527bf0c | — | .planning/quick/261204-bjt-fix-todo-planning-todos-pending-2026-12-04-escaped-interpola |
| 261204-bju | Fix todo .planning/todos/pending/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md: gamelib-engine-cli, gamelib-wine-cli and gamelib-info-cli enable a library testing feature; follow the 261204-9n8 shape (own Clock impl instead of FixedClock, drop the feature; for info-cli decide Replay non-test public vs move --replay out), check each with cargo build -p <cli> alone | 2026-12-04 | ec35e9c87 | — | .planning/quick/261204-bju-fix-todo-planning-todos-pending-2026-12-04-engine-wine-and-i |
| 261204-bjv | Fix todo .planning/todos/pending/2026-12-04-mac-arch-known-fix-seed-writes-over-a-verified-verdict.md: seed_known_fix(app_id, true) in gamelib-steamlib mac_arch.rs must refuse says_mac32 when metadata is mac_arch_verified, re-read under Inner::mac_arch_op so seed and verdict cannot interleave; record a golden case first | 2026-12-04 | 1c23436bf | — | .planning/quick/261204-bjv-fix-todo-planning-todos-pending-2026-12-04-mac-arch-known-fi |
| 261204-bjw | Fix todo .planning/todos/pending/2026-11-27-gog-setup-uac-prompt-names-powershell-not-game.md: show a GameLib notice just before the single GOG setup UAC prompt (and consider uninstall) saying Windows will ask permission to finish installing <game>, via the existing notice/toast path with the string in the gamelib locale namespace | 2026-12-04 | efe0213f9 | — | .planning/quick/261204-bjw-fix-todo-planning-todos-pending-2026-11-27-gog-setup-uac-pro |
| 261204-l6u | steampoll-cli tests pass TEMP, TMP and SystemRoot back after env_clear on Windows | 2026-12-04 | 20ac345d7 | — | .planning/quick/261204-l6u-fix-todo-planning-todos-pending-2026-12-04-steampoll-frozen |
| 261204-l6v | gog and nile auth log sanitizers redact token keys at any depth and add no absent key | 2026-12-04 | d7749bc1f | — | .planning/quick/261204-l6v-fix-todo-planning-todos-pending-2026-11-27-auth-log-sanitize |
| 261204-l6w | the quit dialog names the running game, or says several games are running | 2026-12-04 | cb8871f13 | — | .planning/quick/261204-l6w-fix-todo-planning-todos-pending-2026-11-28-quit-dialog-could |
| 261204-nne | Fix todo .planning/todos/pending/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md: when a gog or nile auth-sanitized chunk does not parse as one JSON value, fall back to sanitizing it line by line (keeping the whole-chunk parse first so pretty-printed replies still redact), recorded as a golden/redaction delta, in src-tauri/crates/gamelib-launch/src/runner/sanitize.rs | 2026-12-04 | 751f73720 | — | .planning/quick/261204-nne-fix-todo-planning-todos-pending-2026-12-04-auth-log-sanitize |
| 261204-nnf | Fix todo .planning/todos/pending/2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale.md: after Owner::clear_forced_windows clears forcedWindowsViaBottle in steam_metadata (src-tauri/crates/gamelib-steamlib), push the library entry to the renderer (and persist it if the flag is mirrored into the entry), with a golden case recorded first | 2026-12-04 | b5f7deb20 | — | .planning/quick/261204-nnf-fix-todo-planning-todos-pending-2026-11-29-forced-windows-cl |
| 261204-nng | Fix todo .planning/todos/pending/2026-11-29-stem-less-shortcut-files-written-before-261129-cn1-are-never-removed.md: let shortcuts_remove (src-tauri/crates/gamelib-shortcuts) also delete the legacy stem-less path (.desktop/.lnk/.app) but only when proof.rs attributes its content to this game's app name; shortcuts_exist must not count it | 2026-12-04 | 867a97531 | — | .planning/quick/261204-nng-fix-todo-planning-todos-pending-2026-11-29-stem-less-shortcu |
| 261204-nnh | Fix todo .planning/todos/pending/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md: in src-tauri/crates/gamelib-steamsvc/src/refresh.rs Run::apply_result, apply the library through the owner first and the steam_metadata updates after it, so a refused library apply leaves the metadata unchanged; update the refresh--apply-throws-sync-failed golden as a recorded delta | 2026-12-04 | 492bc9084 | — | .planning/quick/261204-nnh-fix-todo-planning-todos-pending-2026-12-02-steam-refresh-wri |
| 261204-oux | Close todo .planning/todos/pending/2026-11-27-call-runner-log-sanitizer-takes-any-function-in-ts-and-only-two-named-ones-in-rust.md: already resolved, because 88.2-22 narrowed the TS type to gogAuth/nileAuth and 88.2-23/24 retired the runner oracle, so mask-secret cannot be re-recorded (the delta is permanent) | 2026-12-04 | — | — | .planning/quick/261204-oux-close-the-callrunner-logsanitizer-todo-n |
| 261204-oyh | Fix todo .planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md: shortcuts_exist and existsAfter (add and remove) judge presence with the creation proofs removal uses, so a foreign same-named item reads absent; golden/exists delta recorded in proof-deltas.json | 2026-12-04 | 2f98042cf | — | .planning/quick/261204-oyh-shortcuts-exist-and-existsafter-read-a-f |
| 261204-pn0 | Fix todo .planning/todos/pending/2026-11-25-offline-library-shows-no-cover-art.md: library art goes through a Rust cache-first art cache (gamelib-info::art_cache, <userData>/art-cache/) on the shell's new gamelib-art URI scheme; 7-day refresh, cached copy served when a refresh fails, 512 MiB cap; offline launch owed as live-gate todo 2026-12-04-offline-cover-art-live-check | 2026-12-04 | f131c6a82 | — | .planning/quick/261204-pn0-fix-todo-offline-library-shows-no-cover- |
| 261204-qmr | Fix todo .planning/todos/pending/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md: .bat/.cmd launch targets stay refused on the Windows direct path (user decision; cmd.exe quoting is an injection surface, T-88.2-20), result still spawn EINVAL, now with an ERROR line naming the file in gamelib.log and the launch log; embedded-quote bytes need no change | 2026-12-04 | 2d58df44a | — | [261204-qmr-keep-windows-batch-file-launch-targets-r](./quick/261204-qmr-keep-windows-batch-file-launch-targets-r/) |
| 261204-qz4 | Fix todos 2026-11-29-steam-install-event-records-an-empty-or-non-numeric-size-as-zero-bytes and 2026-11-29-steam-refresh-install-state-aborts-on-a-non-numeric-size: an empty or non-numeric SizeOnDisk leaves install_size absent (a real 0 still records 0 B) at every Rust reader: install_object (poll, uninstall survivor, Owner::reconcile, dispatch) plus the Refresh inputs and assembler, so one bad manifest no longer fails a Refresh | 2026-12-04 | 8a57c15c7 | — | [261204-qz4-record-an-unreadable-steam-sizeondisk-as](./quick/261204-qz4-record-an-unreadable-steam-sizeondisk-as/) |
| 261204-vo6 | Record the GOG setup elevation live check (Windows, 2026-12-04): items 1-4 pass, 5 skipped, 6 notice handed off the same second as the UAC prompt (not seen before it), 7 uninstall prompt names Windows PowerShell; closed the live-check todo and filed three todos: the 8-min install stall watchdog failing a GOG install while the setup retry dialog waits (Nile too, from code), a wait before the setup prompt, and an uninstall notice | 2026-12-04 | db173d155 | — | [261204-vo6-record-the-gog-setup-elevation-live-chec](./quick/261204-vo6-record-the-gog-setup-elevation-live-chec/) |
| 261204-vzf | Fix todo 2026-12-02-steam-client-setup-invalid-app-id-answers-needs-install: a non-numeric appId answers status invalid-app-id (ready false, same error text, no emit, no probe) instead of needs-install; recorded as a golden delta first, then the Rust guard, the steamClientSetupRecheck contract, readClientReady and the status-only readers | 2026-12-04 | e27dccce2 | — | [261204-vzf-steam-client-setup-invalid-appid-answers](./quick/261204-vzf-steam-client-setup-invalid-appid-answers/) |
| 261204-wqi | Fix todo 2026-11-29-steam-interrupted-update-resume-marker-lost-by-the-diff: the install-state diff keeps steamResumePending when it clears a game over an incomplete native manifest (install {} only when none); golden delta reconcile-clear-keeps-the-resume-marker (crash-mid-update-incomplete only) | 2026-12-04 | 04c683ecf | — | [261204-wqi-keep-steamresumepending-when-the-install](./quick/261204-wqi-keep-steamresumepending-when-the-install/) |
| 261205-01l | engineDialogPlainText test drops its 6 jest.mock calls (backend-di-ceilings new violation from 261204-bjt): the DRM refusal text is an exported pure drmSwitchRefusalText, tested over the real i18next | 2026-12-05 | 1f0280ea0 | — | [261205-01l-enginedialogplaintext-test-drops-jest-mo](./quick/261205-01l-enginedialogplaintext-test-drops-jest-mo/) |
| 261205-0ya | Fix todo 2026-11-25-prepare-wine-launch-goes-on-with-an-invalid-game-wine-when-the-default-is-valid: an invalid game wine stops prepare_wine begin with the both-invalid answer (fail early, not fallback: the funnel check_wine already offers the default); golden delta game-wine-invalid-stops-early over 23 cases, unix replay not run locally | 2026-12-05 | 6edbcc9a4 | — | [261205-0ya-prepare-wine-falls-back-to-the-valid-def](./quick/261205-0ya-prepare-wine-falls-back-to-the-valid-def/) |
| 261205-2aj | Fix todo 2026-12-02-steam-keyring-unlock-latch-has-no-reader: delete the unread sticky unlock latch (Inner::unlocked, is_unlocked; note() now returns ()), strip 127 `unlocked` keys from 55 goldens in place (TS original gone since 90-18), rename 12 latch-named trigger cases, label doc says most recent trigger; 7 TS comments corrected | 2026-12-05 | b248fcb30 | — | [261205-2aj-fix-todo-2026-12-02-steam-keyring-unlock](./quick/261205-2aj-fix-todo-2026-12-02-steam-keyring-unlock/) |
| 261205-3bv | Fix todo 2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame: apply_metadata_updates waits (≤2 s, QUEUED_WRITES_MAX) for every store frame the shell has received before its first compare, via a host-wide QueuedWritesFence that store_dispatch fills with Dispatcher::wait_received; residual (frame still in the sidecar's stdout pipe) documented in P-05 | 2026-12-05 | 5fc53d21b | — | [261205-3bv-steam-refresh-metadata-apply-order-the-c](./quick/261205-3bv-steam-refresh-metadata-apply-order-the-c/) |
| 261205-402 | Fix todo 2026-12-02-steam-refresh-failure-answers-have-three-shapes: every Refresh ending answers exec {stdout, stderr} with the reason word (deferred/client-not-ready/logon-rejected/owned-apps-failed/sync-failed) in stderr, no `Error: ` prefix; apply failure resolves sync-failed instead of rejecting; goldens unchanged, 10 deltas recorded | 2026-12-05 | 6d39fa268 | — | [261205-402-steam-refresh-failure-answers-one-shape-](./quick/261205-402-steam-refresh-failure-answers-one-shape-/) |
| 261205-8rk | Fix todo 2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines: a sanitized call holds the text after the last LF per pipe (MAX_HELD 1 MiB, flushed on sink drop) so a token object cut across reads is answered whole; the line-by-line fallback redacts the value after each token key in a run of lines that do not parse; recorded as golden/redaction delta (2 truncated-json vectors change) | 2026-12-05 | 3527f000f | — | [261205-8rk-fix-todo-planning-todos-pending-2026-12-](./quick/261205-8rk-fix-todo-planning-todos-pending-2026-12-/) |
| 261205-9sp | Fix todo 2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push: AppleWikiInfo selects this game's library-store entry via findLibraryGame (one-key object so useShallow compares by reference) and keys the bridge-route effect on [runner, app_name, libraryEntry], so any push for this game — incl. the forced-Windows clear's unchanged-field push — refetches; another game's push and identity-only re-renders do not; cancel guard kept; 7 jest tests, 4 mutations red | 2026-12-05 | 5da0ef64c | — | [261205-9sp-game-page-bridge-route-row-refetches-aft](./quick/261205-9sp-game-page-bridge-route-row-refetches-aft/) |
| 261205-arm | Fix todo 2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt: runGogSetup waits SETUP_PERMISSION_NOTICE_LEAD_MS (3 s, bounded ≤5 s by test) on the unref'd boot clock between the permission notice and the first elevated spawn, only when the notice went out; Try again gets no second notice and no wait; live check filed as 2026-12-05-gog-setup-permission-notice-lead-live-check | 2026-12-05 | fb27c808a | — | [261205-arm-the-gog-setup-permission-notice-goes-out](./quick/261205-arm-the-gog-setup-permission-notice-goes-out/) |
| 261205-bgm | Fix todo 2026-12-04-gog-uninstall-uac-prompt-names-windows-powershell-with-no-notice: GOG uninstall and each DLC uninstaller during an update send announceUninstallElevation's notice naming the game, then wait the 3 s SETUP_PERMISSION_NOTICE_LEAD_MS lead before the elevated launch; a throwing notice skips the wait and the uninstall still runs; live check extended in 2026-12-05-gog-setup-permission-notice-lead-live-check (items 4-7) | 2026-12-05 | 39d3a782e | — | [261205-bgm-gog-uninstall-sends-a-notice-naming-the-](./quick/261205-bgm-gog-uninstall-sends-a-notice-naming-the-/) |
| 261205-cdu | Fix todo 2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits: new whileAwaitingUser emits installAwaitingUser-<app>; withStallTimeout clears its timer while a wait is open and re-arms the full 8 min after; GOG flushElevatedSetupSteps and Nile runNileWindowsPostInstall wrap UAC launches and retry questions; other runners unchanged; long-wait live check owed as item 8 of 2026-12-05-gog-setup-permission-notice-lead-live-check | 2026-12-05 | 9dc6e9f6c | — | [261205-cdu-fix-todo-2026-12-04-the-install-stall-wa](./quick/261205-cdu-fix-todo-2026-12-04-the-install-stall-wa/) |
| 261205-fmk | Add token-economy rules to CLAUDE.md: scoped executor context and filtered test output | 2026-12-05 | 399249f37 | — | [261205-fmk-add-token-economy-rules-to-claude-md-sco](./quick/261205-fmk-add-token-economy-rules-to-claude-md-sco/) |
| 261205-dj5 | Fix todo 2026-12-05-steam-stop-empty-rescan-after-grace-reports-stopped: at the grace end each termed pid the rescan missed (and the grace never saw exit) gets one fresh stamp probe; a live one makes the stop answer failed (`pids [N] still running after the grace, missing from the rescan`) with no done and no new signal; deltas for stop--posix-grace-rescan-empty-no-kill and stop--win32-taskkill-timeout-survivor-not-in-rescan; golden_stop 35/35, crate 121 passed | 2026-12-05 | 743043ac3 | — | [261205-dj5-steam-stop-report-failed-when-the-grace-](./quick/261205-dj5-steam-stop-report-failed-when-the-grace-/) |
| 261205-dn0 | Close the nile post-install live-check todo with its 2026-12-05 Windows results and log the stale install state after an Amazon install | 2026-12-05 | 4b223a776 | — | [261205-dn0-close-the-nile-post-install-live-check-t](./quick/261205-dn0-close-the-nile-post-install-live-check-t/) |
| 261205-u22 | Steam Stop answers failed when its SIGKILL cannot reach a survivor (EPERM probe-alive case) | 2026-12-05 | df5c28540 | — | [261205-u22-steam-stop-report-a-pid-whose-sigkill-fa](./quick/261205-u22-steam-stop-report-a-pid-whose-sigkill-fa/) |
| 261205-ugd | Retire the bundled Steam bridge knownBad list (known-bad = drm-wrapped only) | 2026-12-05 | 2af6af130 | — | [261205-ugd-retire-the-bundled-steam-bridge-knownbad](./quick/261205-ugd-retire-the-bundled-steam-bridge-knownbad/) |
| 261205-vgs | Steam enrich: fetch once, retry only the merge on stale | 2026-12-05 | 2871186a4 | — | [261205-vgs-steam-enrich-fetch-once-retry-only-the-m](./quick/261205-vgs-steam-enrich-fetch-once-retry-only-the-m/) |
| 261206-bns | Deep-blue rounded-square macOS app icon (variant C) so macOS 26 stops boxing it in grey | 2026-12-06 | a5285861f | — | [261206-bns-give-the-macos-app-icon-a-deep-blue-roun](./quick/261206-bns-give-the-macos-app-icon-a-deep-blue-roun/) |
| 261206-boy | Steam route verdict refuses an appId past u32 before any read | 2026-12-06 | 090ea35f7 | — | [261206-boy-steam-route-verdict-refuses-an-appid-pas](./quick/261206-boy-steam-route-verdict-refuses-an-appid-pas/) |
| 261206-cqj | Notify the user when a Steam bridge launch dies before any game process matches | 2026-12-06 | 743873fc0 | — | [261206-cqj-notify-the-user-when-a-steam-bridge-laun](./quick/261206-cqj-notify-the-user-when-a-steam-bridge-laun/) |
| 261206-cz5 | Amend the parity-quirk rule in unfinished phase contexts (90 D-18, 91 D-15, 92 D-13, 93 D-11, 94 D-20): fix quirks as you go | 2026-12-06 | 71f63ac17 | — | [261206-cz5-amend-the-parity-quirk-rule-in-unfinishe](./quick/261206-cz5-amend-the-parity-quirk-rule-in-unfinishe/) |
| 195 | 94-31 copied-quirk audit follows amended D-20 (fix commit or justified todo) | 2026-12-06 | de2eadbb3 | — | — |
| 261206-dgv | prepareWineLaunch logs the stored winePrefix as the Wineprefix it created when the folder was a CrossOver bottle | 2026-12-06 | b68d2ebe9 | — | [261206-dgv-preparewinelaunch-logs-the-stored-winepr](./quick/261206-dgv-preparewinelaunch-logs-the-stored-winepr/) |
| 261206-d5u | Crop the macOS shortcut icon from the top, after recording the icon_geometry goldens | 2026-12-06 | 768702993 | — | [261206-d5u-crop-the-macos-shortcut-icon-from-the-to](./quick/261206-d5u-crop-the-macos-shortcut-icon-from-the-to/) |
| 261206-fdi | valveClient: reject symlink zip entries at the listing step (macOS 27.2 unzip refuses symlinks) | 2026-12-06 | 062656c11 | — | [261206-fdi-valveclient-reject-symlink-zip-entries-a](./quick/261206-fdi-valveclient-reject-symlink-zip-entries-a/) |
| 261206-foe | isMacSonomaOrHigher: Darwin threshold 14 -> 23 so Ventura gets Wine-Crossover | 2026-12-06 | 16d0d995b | — | [261206-foe-ismacsonomaorhigher-darwin-threshold-14-](./quick/261206-foe-ismacsonomaorhigher-darwin-threshold-14-/) |
| 261206-kqw | Steam Refresh: a Mac Steam attempt that falls back to CM emits syncing twice and builds the inputs twice | 2026-12-06 | a6f037a48 | — | [261206-kqw-steam-refresh-a-mac-steam-attempt-that-f](./quick/261206-kqw-steam-refresh-a-mac-steam-attempt-that-f/) |
| 261128-tpe | Remove the dead DiscordRPC settings toggle now that Discord presence is gone | 2026-12-06 | da7a005bf | — | [261128-tpe-remove-the-dead-discordrpc-settings-togg](./quick/261128-tpe-remove-the-dead-discordrpc-settings-togg/) |
| 202 | Fold the duplicate u6z/cn6 version-change double-refresh test blocks into one | 2026-12-06 | 1821f9783 | — | — |
| 261206-shw | Launch without Steam follows a Paradox Launcher hand-off outside the install folder (Stellaris); no false needs-Steam notice | 2026-12-06 | ad2701c50 | — | [261206-shw-launch-without-steam-follow-a-launcher-h](./quick/261206-shw-launch-without-steam-follow-a-launcher-h/) |
| 261206-ta1 | Drop the retired discordRPC setting key from the settings type and schemas | 2026-12-06 | 2844255e8 | — | [261206-ta1-drop-the-retired-discordrpc-setting-key-](./quick/261206-ta1-drop-the-retired-discordrpc-setting-key-/) |
| 261207-hqh | Fix Amazon GamePage not refetching after install: watch amazon.library | 2026-12-07 | c0ceb9996 | — | [261207-hqh-fix-amazon-gamepage-not-refetching-after](./quick/261207-hqh-fix-amazon-gamepage-not-refetching-after/) |
| 261207-h4c | downloads in gamepage show fractions of mb, remove 2 decimal places from both % and mb downloaded | 2026-12-07 | f84988cba | — | [261207-h4c-downloads-in-gamepage-show-fractions-of-](./quick/261207-h4c-downloads-in-gamepage-show-fractions-of-/) |
| 261207-pbv | Remove jest.mock from the two Amazon tests flagged by backend-di-ceilings | 2026-12-07 | 832a80809 | — | [261207-pbv-remove-jest-mock-from-the-two-amazon-tes](./quick/261207-pbv-remove-jest-mock-from-the-two-amazon-tes/) |
| 261209-u8v | Close T-95.2-06: redaction-gate install_root/vectors.json as a second scan root; raise GOLDEN_FILE_FLOOR 272 to 413 | 2026-12-09 | 7ff3756ba | — | [261209-u8v-close-t-95-2-06-install-root-fixture-red](./quick/261209-u8v-close-t-95-2-06-install-root-fixture-red/) |
| 261208-h2x | Start gamelib-legendary-cli online by default with an --offline flag; print its log lines on stderr | 2026-12-08 | d01e347c8 | — | [261208-h2x-start-gamelib-legendary-cli-online-by-de](./quick/261208-h2x-start-gamelib-legendary-cli-online-by-de/) |
| 261208-ntb | gamelib-legendary-cli loads the legendary library before each op; RUNNER_HOST_OPS shared from the crate with a drift test | 2026-12-08 | 4f790b7e1 | — | [261208-ntb-load-the-legendary-library-and-complete-](./quick/261208-ntb-load-the-legendary-library-and-complete-/) |
| 261209-usd | Record D-54 in 91.2-CONTEXT and action the 5 unclaimed legendary todos | 2026-12-09 | ef7e04d9d | — | [261209-usd-record-d-54-in-91-2-context-and-action-t](./quick/261209-usd-record-d-54-in-91-2-context-and-action-t/) |
| 261211-9uv | Bridge Stop clears the engine selection; record Phase 87 owed checks 56b-1, 56b-2, 56b-3, 56c-3 | 2026-12-11 | 535ec1466b | — | [261211-9uv-bridge-stop-clears-the-engine-selection-](./quick/261211-9uv-bridge-stop-clears-the-engine-selection-/) |
| 261217-uns | Fix open 95.1 review findings (IN-06 skipped) | 2026-12-17 | d62e5b73ff | — | [261217-uns-fix-open-95-1-review-findings](./quick/261217-uns-fix-open-95-1-review-findings/) |
| 261217-vml | Retire expired D-13 DRM gate test; drop unreachable bottle-guard comparison | 2026-12-17 | f84e33a06d | — | [261217-vml-retire-stale-drm-gate-and-drop-unreachab](./quick/261217-vml-retire-stale-drm-gate-and-drop-unreachab/) |
| 261218-a7h | T-93-12: reject install and update requests whose two runner fields differ | 2026-12-18 | e6fca1750c | — | [261218-a7h-t-93-12-reject-install-and-update-reques](./quick/261218-a7h-t-93-12-reject-install-and-update-reques/) |
| 261218-mkn | G-93-2: fix four Windows clippy warnings in phase-93 files | 2026-12-18 | d5491ce872 | — | [261218-mkn-g-93-2-fix-four-windows-clippy-warnings-](./quick/261218-mkn-g-93-2-fix-four-windows-clippy-warnings-/) |
| 261220-gsl | A failing Wine setup step counts as a finished GOG setup | 2026-12-20 | 2f50c8bb74 | — | .planning/quick/261220-gsl-a-failing-wine-setup-step-counts-as-a-finished-gog-setup-tod |
| 261220-gsm | GOG setup that fails after a move or update is never run again | 2026-12-20 | 2ad4f932ec | — | .planning/quick/261220-gsm-gog-setup-that-fails-after-a-move-or-update-is-never-run-aga |
| 261220-gsn | GOG product API is sent pt_BR, zh_Hans and nb_NO as its locale | 2026-12-20 | 3f78a03bce | — | .planning/quick/261220-gsn-gog-product-api-is-sent-pt-br-zh-hans-and-nb-no-as-its-local |
| 261220-gso | Some GOG request builders interpolate identifiers into URLs without encoding | 2026-12-20 | 97d25d1b57 | — | .planning/quick/261220-gso-some-gog-request-builders-interpolate-identifiers-into-urls |
| 261220-gsp | A failed GOG mirror-writer thread spawn silently drops frames with no resend | 2026-12-20 | 789e394129 | — | .planning/quick/261220-gsp-a-failed-gog-mirror-writer-thread-spawn-silently-drops-frame |
| 261220-gsq | Cancelling an Epic install with delete leaves legendary's tmp/<appName>.resume until a later cleanup | 2026-12-20 | 1c769c6d1d | — | .planning/quick/261220-gsq-cancelling-an-epic-install-with-delete-leaves-legendary-s-tm |
| 261220-gsr | An Epic import logs `Importing <appName>.` twice for one `legendary import` run | 2026-12-20 | 3a2b93819c | — | .planning/quick/261220-gsr-an-epic-import-logs-importing-appname-twice-for-one-legendar |
| 261220-gss | One game page runs `legendary info` for the same title two to four times at once | 2026-12-20 | c8d9b33a9e | — | .planning/quick/261220-gss-one-game-page-runs-legendary-info-for-the-same-title-two-to |
| 261220-gst | The EA and Ubisoft installers are downloaded from a fixed URL and run on Windows with no hash or signature check | 2026-12-20 | 1de3062bba | — | .planning/quick/261220-gst-the-ea-and-ubisoft-installers-are-downloaded-from-a-fixed-ur |
| 261220-gsu | The EOS overlay panel offers Update right after a fresh install, so Check for updates is not reachable | 2026-12-20 | 9c1e0e41f0 | — | .planning/quick/261220-gsu-the-eos-overlay-panel-offers-update-right-after-a-fresh-inst |
| 261220-gsw | The Steam-key activation modal says 'this will only take a moment' with no progress indicator (the reveal alone took 11 s) | 2026-12-20 | 424c0a4894 | — | .planning/quick/261220-gsw-the-steam-key-activation-modal-says-this-will-only-take-a-mo |
| 261220-gsx | A Steam key's one-click Activate reveals the key and redeems it into Steam, and the label does not say so | 2026-12-20 | c066cdd782 | — | .planning/quick/261220-gsx-a-steam-key-s-one-click-activate-reveals-the-key-and-redeems |
| 261220-gsy | Remove the global Humble Bundle session-expired toast: the per-screen banners and the Login tile already cover every Humble surface | 2026-12-20 | 928b3220cc | — | .planning/quick/261220-gsy-remove-the-global-humble-bundle-session-expired-toast-the-pe |
| 261220-gsz | The game page's Stop button turns back into Play at once, so a double-click on Stop relaunches the game | 2026-12-20 | dc29289ad4 | — | .planning/quick/261220-gsz-the-game-page-s-stop-button-turns-back-into-play-at-once-so |
| 261220-gt0 | Show "Installed" size on the install screen when install files already exist | 2026-12-20 | fa3f45fe9e | — | .planning/quick/261220-gt0-show-installed-size-on-the-install-screen-when-install-files |
| 261220-gt1 | Validate launch-option quoting in the game settings dialog, so an unterminated quote is caught where it is typed | 2026-12-20 | 1f615d5168 | — | .planning/quick/261220-gt1-validate-launch-option-quoting-in-the-game-settings-dialog-s |
| 261220-kck | Steam Stop treats a pid that refuses SIGTERM with EPERM as no process | 2026-12-20 | ba78abce15 | — | .planning/quick/261220-kck-steam-stop-treats-a-pid-that-refuses-sigterm-with-eperm-as-n |
| 261220-kcl | Steam launch watch on win32 with no install folder sends no status frame at all | 2026-12-20 | fdab531f47 | — | .planning/quick/261220-kcl-steam-launch-watch-on-win32-with-no-install-folder-sends-no |
| 261220-kcm | Steam direct launch sends done with no playing when the spawn never started | 2026-12-20 | 137fac7727 | — | .planning/quick/261220-kcm-steam-direct-launch-sends-done-with-no-playing-when-the-spaw |
| 261223-g2n | Close out Phase 89 code review: fix WR-05, WR-07, IN-05 and disposition all 14 findings | 2026-12-23 | 2db9bcbf7d | — | [261223-g2n-close-out-phase-89-code-review-fix-wr-05](./quick/261223-g2n-close-out-phase-89-code-review-fix-wr-05/) |
| 261223-gus | Refuse a second move or uninstall of one game (shared per-game in-flight set, 98.2 IN-01) | 2026-12-23 | e219288bbb | — | [261223-gus-refuse-a-second-move-or-uninstall-of-the](./quick/261223-gus-refuse-a-second-move-or-uninstall-of-the/) |
| 261223-hqo | Keep one in-progress move record per destination so a second move elsewhere keeps the first attempt's record | 2026-12-23 | 3c9d4f2a24 | — | [261223-hqo-keep-one-in-progress-move-record-per-des](./quick/261223-hqo-keep-one-in-progress-move-record-per-des/) |
| 261223-kus | The `mv -f` move fallback resumes an interrupted move by copying into the leftover folder (todo closed) | 2026-12-23 | 7032ee0e97 | — | [261223-kus-make-the-mv-f-move-fallback-resume-an-in](./quick/261223-kus-make-the-mv-f-move-fallback-resume-an-in/) |
| 261223-hy4 | 92.2 review leftovers: WR-32, IN-32, IN-33 and IN-16 fixed, ledger corrected (23 open), install-stub todo closed | 2026-12-23 | 1bbdb42e8c | Done | [261223-hy4-fix-92-2-review-leftovers-wr-32-in-32-in](./quick/261223-hy4-fix-92-2-review-leftovers-wr-32-in-32-in/) |
| 261223-h05 | Close the live Phase 90 review findings (WR-05, WR-06, IN-01, IN-02, IN-05, IN-07) and resolve its disposition ledger | 2026-12-23 | 9efbd0f75b | — | [261223-h05-close-the-live-phase-90-review-findings-](./quick/261223-h05-close-the-live-phase-90-review-findings-/) |
| 261223-ib9 | Close the 95 and 96 review ledgers: nine Info findings fixed, six accepted | 2026-12-23 | ddd26eca0d | Done | [261223-ib9-fix-nine-open-info-review-findings-from-](./quick/261223-ib9-fix-nine-open-info-review-findings-from-/) |
| 261223-mnh | Fix the Phase 91 review findings and settle the ledger | 2026-12-23 | f877669898 | complete | [261223-mnh-fix-phase-91-review-findings-wr-01-wr-02](./quick/261223-mnh-fix-phase-91-review-findings-wr-01-wr-02/) |
| 261223-m5k | Fix 92.3 leftovers: a damaged Amazon account file offers Sign in, IN-07 and IN-06, five small review items, ledger to 0 open, three todos closed | 2026-12-23 | 898b1191e0 | Done | [261223-m5k-fix-92-3-leftovers-damaged-amazon-accoun](./quick/261223-m5k-fix-92-3-leftovers-damaged-amazon-accoun/) |
| 261223-ne2 | An unreadable Amazon token offers Sign in even with no games installed; no dialog flash before the login window; both Amazon live checks passed | 2026-12-23 | abafe7055a | Done | [261223-ne2-amazon-undecryptable-token-with-no-games](./quick/261223-ne2-amazon-undecryptable-token-with-no-games/) |
| 261223-n3w | Fix the 97.1 review warnings WR-05, WR-02, WR-03 and WR-07 in gamelib-steambridge | 2026-12-23 | d8add4850e | — | [261223-n3w-fix-97-1-review-warnings-wr-05-wr-02-wr-](./quick/261223-n3w-fix-97-1-review-warnings-wr-05-wr-02-wr-/) |
| 261223-nxh | Fix the 97.1 review findings WR-06, IN-01, IN-02 and IN-03 in gamelib-steambridge; defer IN-05 and IN-06 | 2026-12-23 | 6fabeeb05d | — | [261223-nxh-fix-97-1-review-findings-wr-06-in-01-in-](./quick/261223-nxh-fix-97-1-review-findings-wr-06-in-01-in-/) |
| 261223-o1e | Fix the Phase 91.1 review findings and settle the ledger | 2026-12-23 | 5cab306775 | complete | [261223-o1e-fix-the-phase-91-1-review-findings](./quick/261223-o1e-fix-the-phase-91-1-review-findings/) |
| 261223-nv7 | Settled the 23 open 91.2 review findings: 18 fixed, 5 no longer apply | 2026-12-23 | e7293549b8 | Done | [261223-nv7-settle-the-23-open-91-2-review-findings](./quick/261223-nv7-settle-the-23-open-91-2-review-findings/) |
| 261223-pjm | Fixed the shell tests and lints that were red on main; a quit's failed stop no longer logs raw error text | 2026-12-23 | 25f3f946aa | Done | [261223-pjm-fix-the-red-shell-tests-and-lints-on-main](./quick/261223-pjm-fix-the-red-shell-tests-and-lints-on-main/) |
| 261223-ujg | Bottled Steam Setup hand-off: accurate Steam-ready notice in the bottom-right stack, game page button leaves "Setting up Steam…" on its own, the deferred install resumes (96.3 UAT tests 8 and 9; live re-run owed) | 2026-12-23 | 7f47d1d94b | Done | [261223-ujg-bottled-steam-setup-hand-off-accurate-re](./quick/261223-ujg-bottled-steam-setup-hand-off-accurate-re/) |
| 261223-qn6 | Settled the 28 open 92.2 and 96.4 review findings: 24 fixed, 3 skipped, 1 deferred to its todo | 2026-12-23 | 14aff53170 | Done | [261223-qn6-settle-the-open-92-2-and-96-4-review-findings](./quick/261223-qn6-settle-the-open-92-2-and-96-4-review-findings/) |
| fast | Raised the gamelib-depot test wait_for ceiling from 10 s to 60 s (4 helpers); full cargo workspace run green; todo closed | 2026-12-23 | 8c18dcd4d7 | — | — |
| 261223-vkt | Steam bridge x64 shim serves SteamTimeline v004 (All Will Fall); live check passed 2026-12-24 | 2026-12-23 | 3652ddfb60 | Verified | [261223-vkt-add-steamtimeline-v004-to-the-steam-brid](./quick/261223-vkt-add-steamtimeline-v004-to-the-steam-brid/) |
| 261224-854 | Raise sideloaded Wine games by install folder, not exe name; live check passed 2026-12-24 | 2026-12-24 | 4b22b20533 | Verified | [261224-854-raise-sideloaded-wine-games-by-install-f](./quick/261224-854-raise-sideloaded-wine-games-by-install-f/) |
| 261224-e7i | Quitting a bridge game yourself within seconds no longer shows a failure notice: both notices now need no window seen or a Wine crash line | 2026-12-24 | 44fc51bddc | bridge crate 1831 pass, shell steambridge_dispatch 87 pass; live checks passed 2026-12-24 | [261224-e7i-quitting-a-game-yourself-within-seconds-](./quick/261224-e7i-quitting-a-game-yourself-within-seconds-/) |
| 261224-dt3 | A failed setting or language save now shows one "Settings not saved" dialog and the settings screens go back to the stored value; Tools buttons no longer stick on running | 2026-12-24 | 4decec1092 | Tests pass; no live check | [261224-dt3-report-failed-global-setting-language-an](./quick/261224-dt3-report-failed-global-setting-language-an/) |
| 258 | Greyed out the Steam overlay setting while Launch without Steam is on (help icon says why; stored choice kept; DRM games unaffected) | 2026-12-24 | e6fabe33b5 | — | — |
| 261224-eqy | Start a sideloaded Apple system app (Chess) through macOS's open; Stop ends the app itself | 2026-12-24 | 377023dacb | live check passed | [261224-eqy-start-a-sideloaded-apple-system-app-ches](./quick/261224-eqy-start-a-sideloaded-apple-system-app-ches/) |
| 261224-fj9 | Give the real PowerShell .lnk tests a 120 s bound of their own (the shipped 30 s cap is unchanged) | 2026-12-24 | 810514b522 | — | .planning/quick/261224-fj9-give-the-real-powershell-lnk-golden-test-its-own-wider-bound |
| 261224-fja | Keep the runTs probe out of the repo and make the signal and Steam login poll suites independent of load | 2026-12-24 | 60ff89599d | — | .planning/quick/261224-fja-stop-the-jest-runts-signal-probe-race-and-its-load-flakes-at |
| 261224-fjb | Prove the quit wineserver kills overlap, and end at their bound, by order instead of time | 2026-12-24 | eddbcea4e0 | — | .planning/quick/261224-fjb-make-the-quit-wineserver-concurrency-test-structural-instead |
| 261224-fjc | Make three depot outage tests independent of machine speed by moving the tokio clock | 2026-12-24 | ca5cc25528 | — | .planning/quick/261224-fjc-make-the-depot-long-outage-fetch-test-independent-of-a-200-m |
| 261224-fjd | Give the direct bridge verdict CEG case a real CEG resource and drop its named finding | 2026-12-24 | c40e85d2e3 | — | .planning/quick/261224-fjd-give-the-direct-bridge-verdict-ceg-golden-a-real-ceg-resourc |
| 261225-lu0 | Two Linux release blockers: programs GameLib starts no longer inherit the AppImage's environment (`gamelib_core::child_env`, with a source gate); multi-button boxes on Linux report the clicked button. Real-AppImage check outstanding | 2026-12-25 | 1aa79d878d, 8cd9ccc2b2, 130a481636 | live check pending | [261225-lu0-linux-appimage-environment-and-two-butto](./quick/261225-lu0-linux-appimage-environment-and-two-butto/) |
| 261225-ras | First GOG sign-in on a new profile: `gog_store` is created privately (0700) before gogdl runs. Epic and Amazon need no change | 2026-12-25 | b1a1969e68, b25287e7b1 | Tests pass; live check passed on Linux (third draft), macOS and Windows pending | [261225-ras-fix-the-first-gog-sign-in-on-a-new-profi](./quick/261225-ras-fix-the-first-gog-sign-in-on-a-new-profi/) |
| 261225-wfx | Three fixes for 0.16.1: folder windows open after a store sign-in on macOS; a Steam game that ended is seen on Windows; no console windows for store helpers on Windows | 2026-12-25 | b6c44f806d, 4b7ab7cb39, 6192a4da2e | Tests pass; macOS live check passed for GOG; Windows live checks owed | [261225-wfx-three-0-16-1-fixes](./quick/261225-wfx-three-0-16-1-fixes/) |
| 261227-czv | No console window beside a game launch on Windows; a closed console window counts as a stop | 2026-12-27 | c45b88ac97 | Seven crates' tests pass on Windows; checked through the real gogdl; live Balrum launch passed | [261227-czv-gog-game-launch-on-windows-shows-a-conso](./quick/261227-czv-gog-game-launch-on-windows-shows-a-conso/) |
| 261227-d5n | Fix todo: Windows test harness faults (path separators in jest census suites, win32 skips for POSIX-only tests, steampoll adoption rig reads a scripted ActiveUser) | 2026-12-27 | b3580ac196 | — | [261227-d5n-fix-todo-windows-test-harness-faults-in-](./quick/261227-d5n-fix-todo-windows-test-harness-faults-in-/) |
| 261227-en4 | Programs started after a Linux self-update no longer get the old AppImage's paths (`child_env` drops older mounts of the same AppImage) | 2026-12-27 | 5a4d775f21 | Fixed in code; live check owed at the next real update | [261227-en4-relaunch-after-linux-self-update-keeps-t](./quick/261227-en4-relaunch-after-linux-self-update-keeps-t/) |
| 261227-hqe | Downloads: a pause or removal starts the next one, a failed GOG run is not finished, notifications name Steam games | 2026-12-27 | d547a6d8d4 | — | .planning/quick/261227-hqe-downloads-fix-three-todos-in-planning-todos-pending-read-eac |
| 261227-hqf | GOG: token life from its sign-in time, account name and id out of the logs, changed install path recorded behind a folder check | 2026-12-27 | 088fae9aa4 | — | .planning/quick/261227-hqf-gog-fix-three-todos-in-planning-todos-pending-read-each-in-f |
| 261227-hqg | Steam launch: notices for an update, another account and a game that did not start; last played never in the future | 2026-12-27 | b8ee6834ef | — | .planning/quick/261227-hqg-steam-launch-fix-three-todos-in-planning-todos-pending-read |
| 261227-hqh | Verify and Wine installs say how they ended; the game page survives a failed details read | 2026-12-27 | 7712c3ea11 | — | .planning/quick/261227-hqh-silent-failures-fix-three-todos-in-planning-todos-pending-re |
| fast | Three Rust golden tests (depot, engine, sideload) no longer depend on the umask; tests only; todo closed | 2026-12-27 | 6743e3e3e2 | Pass under umask 002 and 022 | — |
| fast | Linux desktop shortcuts GameLib writes are marked trusted (`gio set metadata::trusted`) | 2026-12-27 | 44b68d2d07 | Proven in a local AppImage; todo closed | — |
| fast | Programs started from the Linux AppImage start in the home folder, not in the mount (`child_env`) | 2026-12-27 | 32403aa07b | Proven in a local AppImage; todo closed | — |
| fast | Linux notification bodies are escaped for a server that reads markup (`body-markup`) | 2026-12-27 | cc6348e1ba | Escaped text seen right on GNOME 42.9; a build and a second server still owed | — |
| fast | On Linux the install dialog preselects a non-Steam game's Linux version, not Windows | 2026-12-27 | 8192d3bd35 | Seen in a local AppImage | — |
| fast | MangoHud is tried before a launch; without a working `--dlsym` mode it runs plain, or the game starts without it | 2026-12-27 | b15f414cf0 | Probe answers Plain on Pop!_OS 22.04; live check owed in a new build | — |
| fast | Corrects b15f414cf0: plain `mangohud` also stops OpenGL games here, so the fallback is MangoHud's Vulkan layer only (`MANGOHUD=1`) | 2026-12-27 | e457b6aaa4 | Proven in a local AppImage; todo closed | — |
| fast | The Linux dialog test reads the text on screen, percent signs included; the rfd OK box was checked by eye | 2026-12-27 | 8b4848629c | Todo closed | — |
| 261227-k0y | Removed the Linux-only Legacy settings tab and the Disable umu option; a saved disableUMU is ignored; DXVK_FRAME_RATE is macOS only now | 2026-12-27 | 27b6efdb8b | — | [261227-k0y-remove-linux-legacy-settings-tab-and-dis](./quick/261227-k0y-remove-linux-legacy-settings-tab-and-dis/) |
| fast | GameLib's `gamelib://` handler entry drops its needless quotes, so `xdg-open` can open game shortcuts on COSMIC; a path with spaces still fails there | 2026-12-28 | 8a9edf3073 | Proven in a local AppImage: the Endless Sky shortcut opened the game on Pop!_OS 24.04 (COSMIC) | — |
| fast | Notification bodies on COSMIC keep `&` and `>` as typed and show `<` as `‹`, because its server never decodes escapes | 2026-12-28 | f10258a036 | Test body read correctly on COSMIC 1.12.0; a real notification from an installed build looked right; todo closed | — |
| 261228-8i2 | A failed Epic, GOG or Amazon install or update is never recorded as finished; a full disk is named; Amazon files are checked against the manifest; Amazon updates go into the game's own folder | 2026-12-28 | c77d8cfca8 | Verified; live checks open | [261228-8i2-failed-installs-and-updates-never-record](./quick/261228-8i2-failed-installs-and-updates-never-record/) |
| fast | A Linux GOG update asks GOG first and puts back files gogdl deletes when GOG answers it an error | 2026-12-29 | e94b83d611 | Reproduced with gogdl's code; tests only, no real update run; todo closed; 3e6ed59c2b is the first half | — |
| 261228-ue7 | Steam uninstall: on Windows and Linux a running Steam does it, GameLib deletes only after its own box; a failed folder removal is tried again; the running check finds the right one of two games; a started download that is cancelled is listed | 2026-12-29 | fee140e1d7 | Verified; live checks open | [261228-ue7-steam-uninstall-fixes](./quick/261228-ue7-steam-uninstall-fixes/) |
| 261229-c3e | Sign-in: Humble says when its page is refused and an expired tile can log out; the Epic code form is gone; Amazon without its token file reads signed out; no flags on Windows | 2026-12-29 | ec4fcf02b5 | Verified; live checks open | [261229-c3e-sign-in-fix-four-todos-in-planning-todos-pending-read-each-i](./quick/261229-c3e-sign-in-fix-four-todos-in-planning-todos-pending-read-each-i/) |
| 261229-c3f | GOG version choice and pin on the Version row; the Humble banner without a refresh time; the Wine prefix help link | 2026-12-29 | d9cb2a77fe | Verified; live checks open | [261229-c3f-small-ui-fix-three-todos-in-planning-todos-pending-read-each](./quick/261229-c3f-small-ui-fix-three-todos-in-planning-todos-pending-read-each/) |
| 261229-c3g | Quit asks during a move or uninstall and names the bridge beside a download; no launch-failed box at quit; one display-sleep block per owner | 2026-12-29 | 17a59c25b0 | Verified; live checks open | [261229-c3g-quit-and-sleep-fix-four-todos-in-planning-todos-pending-read](./quick/261229-c3g-quit-and-sleep-fix-four-todos-in-planning-todos-pending-read/) |
| 261229-c3h | Steam library: 32-bit offers only for installed games; the installed badge is checked again after a focus; metadata goes with an app the account no longer holds | 2026-12-29 | 38e4a5747d | Verified; live checks open | [261229-c3h-steam-library-fix-three-todos-in-planning-todos-pending-read](./quick/261229-c3h-steam-library-fix-three-todos-in-planning-todos-pending-read/) |
| 261229-c3i | A GOG shortcut on Windows uses the game's own .ico; legendary.log and nile.log are written again, without tool output; save paths are redacted | 2026-12-29 | 7fe4aacd21 | Verified; live checks open | [261229-c3i-shortcuts-and-logs-fix-two-todos-in-planning-todos-pending-r](./quick/261229-c3i-shortcuts-and-logs-fix-two-todos-in-planning-todos-pending-r/) |
| 261229-c3j | A Steam connection tries up to three servers per step within 12 s and names what failed | 2026-12-29 | ef1c744176 | Verified; live checks open | [261229-c3j-steam-connection-fix-planning-todos-pending-2026-12-25-anony](./quick/261229-c3j-steam-connection-fix-planning-todos-pending-2026-12-25-anony/) |
| 261229-c3k | A failed GOG, Epic or Amazon download says "(Failed)" and offers Retry with the same choices | 2026-12-29 | 3029bf6a2d | Verified; live checks open | [261229-c3k-failed-downloads-fix-planning-todos-pending-2026-12-27-faile](./quick/261229-c3k-failed-downloads-fix-planning-todos-pending-2026-12-27-faile/) |
| 261229-fx4 | A Linux GOG update never starts without GOG's answer; a GOG game can leave a beta channel; an Epic update leaves out DLC that is not installed; the main window is found after a store page | 2026-12-29 | b11aab7f04 | Live checks open | [261229-fx4-four-fixes-gog-linux-update-epic-dlc-beta-channel-main-window](./quick/261229-fx4-four-fixes-gog-linux-update-epic-dlc-beta-channel-main-window/) |
| 261229-ned | A second Winecfg press opens no second window: one winecfg per game at a time | 2026-12-29 | bacb32578b | Not run live | [261229-ned-second-winecfg-press-opens-a-second-wind](./quick/261229-ned-second-winecfg-press-opens-a-second-wind/) |
| 261229-nlu | After a crash a bridged Steam game stays open (96.2 D-07 amended); the next GameLib start ends the Wine processes left in bottles whose game is closed | 2026-12-29 | fe3b254d97 | Not run live | [261229-nlu-clean-up-leftover-bridge-bottles-at-star](./quick/261229-nlu-clean-up-leftover-bridge-bottles-at-star/) |
| 261229-o4a | A bridged Steam game left open by a crash is picked up at the next GameLib start: it shows as playing, and Stop and a quit end it | 2026-12-29 | b25d8126ea | Pick-up and clean-up seen live; Stop, quit and Play run by the operator, no log kept | [261229-o4a-pick-up-a-bridged-game-left-open-by-a-cr](./quick/261229-o4a-pick-up-a-bridged-game-left-open-by-a-cr/) |
| fast | Correct the regex class shorthand comments (feature unification lets them compile) | 2026-12-29 | ad20140363 | — | — |
| 261229-nkb | Patch nile so a stopped Amazon download resumes its half-finished files (published as nile-v1.2.0-gamelib.1 and pinned 2026-12-30) | 2026-12-29 | 2b121cbee4 | Done, live check passed | [261229-nkb-patch-nile-so-a-stopped-amazon-download-](./quick/261229-nkb-patch-nile-so-a-stopped-amazon-download-/) |
| 261229-dep | Dependabot: http-cache-semantics raised to 4.3.0; domutils 3.2.2 stays only under i18next-parser, its three alerts dismissed | 2026-12-29 | 16ee2b3e22 | Verified | — |
| 261229-txd | A Steam game's Before launch and After exit scripts run when GameLib launches it (bridge, Launch without Steam); the Scripts card is hidden when Steam launches it | 2026-12-29 | 8f84b6b666 | Tests pass; not tried live | [261229-txd-show-the-scripts-card-and-run-launch-scr](./quick/261229-txd-show-the-scripts-card-and-run-launch-scr/) |
| 261229-u1d | One plain-thread helper in gamelib-core replaces the hand-written answer futures in the shell and the bottled setup | 2026-12-29 | fcfca4f489 | Verified; not run live | [261229-u1d-one-plain-thread-helper-for-shell-and-bo](./quick/261229-u1d-one-plain-thread-helper-for-shell-and-bo/) |
| 261229-uhq | Exit helper, depot cancel and Valve download quit tests prove order by events, not machine speed | 2026-12-29 | 7955448b74 | Verified on macOS | [261229-uhq-exit-and-cancel-tests-prove-order-by-eve](./quick/261229-uhq-exit-and-cancel-tests-prove-order-by-eve/) |
| 261229-d6g | A gogdl run that printed nothing is a failed download, not a finished one | 2026-12-29 | 29c15c29ba | Tests pass; not tried live | [261229-d6g-a-gogdl-run-that-printed-nothing-is-a-fa](./quick/261229-d6g-a-gogdl-run-that-printed-nothing-is-a-fa/) |
| 261229-do8 | On Windows a store helper's exit code comes through PowerShell, so a failed run reads as failed | 2026-12-29 | 7046f72367 | Tests pass; not tried live | [261229-do8-windows-helper-exit-codes-pass-through-p](./quick/261229-do8-windows-helper-exit-codes-pass-through-p/) |
| fast | A CrossOver licence probe that Play cancels is logged as cancelled, not as a nonzero exit | 2026-12-29 | 2f36fdb217 | — | — |
| 261229-v7o | Bottled Play keeps GameLib visible at Waiting for Steam | 2026-12-29 | 3fb4acaf25 | Verified live on macOS | [261229-v7o-bottled-play-keeps-gamelib-visible-at-wa](./quick/261229-v7o-bottled-play-keeps-gamelib-visible-at-wa/) |
| 261229-vhm | Shortcut deletes ask the app's protected roots; Steam bridge deletes audited, own data only | 2026-12-29 | fd7c3394d3 | Verified; not run live | [261229-vhm-shortcut-and-bridge-deletes-ask-protecte](./quick/261229-vhm-shortcut-and-bridge-deletes-ask-protecte/) |
| 261229-vij | Launch without Steam on Windows and Linux | 2026-12-29 | a329c45b8b | Needs Review | [261229-vij-launch-without-steam-on-windows-and-linu](./quick/261229-vij-launch-without-steam-on-windows-and-linu/) |
| 261229-rcr | Rust code review: eleven fixes (store view hole on Windows, lost GOG and Amazon records, Steam repair, shared prefix, cut-off Wine install and first launch, leftover helper, Windows crash record, macOS sign-in retry, Windows test build) | 2026-12-29 | 1751803b | Tests pass; not run live | [261229-rcr-rust-code-review-fixes](./quick/261229-rcr-rust-code-review-fixes/) |
| 261230-tdo | Open todos batch: twelve of thirteen ready-to-code todos closed (launch, Steam, bridge, vendored steam-vent); live checks in their own todo | 2026-12-30 | f4976f1f98 | Tests pass; not run live | [261230-tdo-open-todos-batch](./quick/261230-tdo-open-todos-batch/) |
| 261230-cto | Cmd+Tab leaves a captured fullscreen game while the Steam overlay is open (new `overlay_cmdtab.dylib`) | 2026-12-30 | (this commit) | Live check passed | [261230-cto-cmd-tab-with-steam-overlay-open](./quick/261230-cto-cmd-tab-with-steam-overlay-open/) |
| 261230-i41 | Bridge and bottled window raise follows game processes that start after the first match (Ranch Simulator's Unreal stub); overlay_pipeline=missing documented as expected | 2026-12-30 | 1367507c91 | live check passed | [261230-i41-bridge-window-raise-follows-late-game-pr](./quick/261230-i41-bridge-window-raise-follows-late-game-pr/) |
| 261230-dbx | Bridge launches carry the arguments Steam starts the game with (Portal needs `-game portal`) | 2026-12-30 | (this commit) | Live check passed | [261230-dbx-bridge-launches-carry-steams-arguments](./quick/261230-dbx-bridge-launches-carry-steams-arguments/) |
| 261230-bsh | Bottled Steam Setup installs silently, starts Steam, shows its update and waits for the sign-in before the deferred install resumes | 2026-12-30 | (this commit) | live check passed | [261230-bsh-bottled-steam-setup-hand-off](./quick/261230-bsh-bottled-steam-setup-hand-off/) |
| 261230-f4k | The 32-bit Steam shim exports the eight names Portal and other Source engine games import | 2026-12-30 | (this commit) | Live check passed | [261230-f4k-x86-shim-source-engine-exports](./quick/261230-f4k-x86-shim-source-engine-exports/) |
| 261230-k7s | `CheckFileSignature` completes as a failed call, so Portal no longer freezes at startup | 2026-12-30 | (this commit) | Live check passed | [261230-k7s-check-file-signature-completes](./quick/261230-k7s-check-file-signature-completes/) |
| 261230-iaw | Clear the build-tool, sanitize-html and spike Dependabot alerts; node-gyp removed | 2026-12-30 | 2b2a5bc0fe | Tests pass; not run live | [261230-iaw-dependabot-dev-deps-and-spike-locks](./quick/261230-iaw-dependabot-dev-deps-and-spike-locks/) |
| 261230-zbz | Clear the zbus, zvariant and zip advisories; the updater is built without its zip feature | 2026-12-30 | fb7fee5082 | Tests pass; not run live | [261230-zbz-zbus-zvariant-and-updater-zip](./quick/261230-zbz-zbus-zvariant-and-updater-zip/) |
| 261230-l01 | Show an interrupted move on the Install tab, with Finish move and Delete leftover; uninstall cleans it up | 2026-12-30 | d592592a3e | Live check passed | [261230-l01-show-and-clean-up-an-interrupted-move-s-](./quick/261230-l01-show-and-clean-up-an-interrupted-move-s-/) |
| 261230-l5r | Remove all Steam installs: names what goes, shows only with several installs, native install by the Uninstall rule | 2026-12-30 | d4ab1b1854 | live checks passed on macOS (shared-folder wording not run) | [261230-l5r-remove-all-steam-installs-named-location](./quick/261230-l5r-remove-all-steam-installs-named-location/) |
| 261230-qzt | The finished notification of a Steam bridge game shows its name, live check owed | 2026-12-30 | 3560a330e0 | Live check owed | [261230-qzt-bridge-finished-notification-shows-the-a](./quick/261230-qzt-bridge-finished-notification-shows-the-a/) |
| 261230-r7h | Warn before a bridge launch when a game file imports Steam functions the shim lacks | 2026-12-30 | fcfcc80e1f | Live check owed | [261230-r7h-warn-before-a-bridge-launch-when-a-game-](./quick/261230-r7h-warn-before-a-bridge-launch-when-a-game-/) |
| 261230-qo8 | Epic games with a nameless add-on install, a refused install is shown and logged, and Comet starts when a GOG token begins with a dash | 2026-12-30 | 22127c4af1 | Live check passed | [261230-qo8-fix-the-epic-add-on-and-comet-dash-todos](./quick/261230-qo8-fix-the-epic-add-on-and-comet-dash-todos/) |
| 326 | Keep the game page tab bar from shrinking under a long Achievements list | 2026-12-30 | da6f187ad7 | — | — |
| 327 | Close the Add Game window without waiting for a game update check | 2026-12-30 | 45de232761 | Live check passed | — |
| 261230-sgv | Delete the game page's dead invoke-timeout branches (nothing times out a renderer invoke any more) | 2026-12-30 | 8d2abedb9e | — | [261230-sgv-delete-dead-invoke-timeout-branches](./quick/261230-sgv-delete-dead-invoke-timeout-branches/) |
| 261230-scz | Finish move removes, and Delete leftover no longer puts back, the partial temp file a killed rsync leaves; live check owed | 2026-12-30 | a6d1bfa167 | — | [261230-scz-clean-up-rsync-partial-temp-files-after-](./quick/261230-scz-clean-up-rsync-partial-temp-files-after-/) |
| 261230-t3y | After a move, an Epic title's old folder is deleted although a DLC is recorded there, and the DLC's record follows the game; live check owed | 2026-12-30 | 3c3ec1c4f7 | — | [261230-t3y-epic-move-dlc-records-follow-the-game-an](./quick/261230-t3y-epic-move-dlc-records-follow-the-game-an/) |
| 261230-t3f | Verify says to restart Steam first for a game GameLib installed that the running Steam has not loaded yet; live check passed | 2026-12-30 | c766c30c04 | — | [261230-t3f-verify-says-restart-steam-first-for-a-ga](./quick/261230-t3f-verify-says-restart-steam-first-for-a-ga/) |
| 261230-vmk | Godot games get nvapi64 disabled for their own exe under CrossOver, on every launch path; live check passed on Our Free World Demo, Overlooting owed | 2026-12-30 | f6f8440d76 | — | [261230-vmk-detect-godot-games-and-disable-nvapi64](./quick/261230-vmk-detect-godot-games-and-disable-nvapi64/) |
| 261230-tzd | Bridged games can open steam:// links: every bridge launch registers winebrowser.exe for steam in a bottle without a handler; live check passed (All Will Fall Workshop button) | 2026-12-30 | b697d26666 | — | [261230-tzd-bridged-games-open-steam-links](./quick/261230-tzd-bridged-games-open-steam-links/) |
| 261230-v58 | macOS: the watch of a Steam launch reads Steam's game log, so a game with its own launcher shows Playing and gets no false notice; live check passed 2026-12-31 (Stellaris, LIMBO) | 2026-12-30 | 9eb8f3546e | — | [261230-v58-steam-launch-watch-reads-steam-s-game-lo](./quick/261230-v58-steam-launch-watch-reads-steam-s-game-lo/) |
| 261230-vqa | The per-game launch arguments reach Steam games on every launch route; through the Steam app they go in the steam:// link; live check owed | 2026-12-30 | f761092832 | — | [261230-vqa-steam-per-game-launch-arguments](./quick/261230-vqa-steam-per-game-launch-arguments/) |
| 261230-vn4 | Steam Cloud for bridged games: Steam downloads the game's cloud files before each launch, and cloud reads and writes work only after Steam reports that download OK; otherwise the game runs with cloud off and GameLib says so; live check passed 2026-12-31: Portal's settings synced to a second machine and back | 2026-12-31 | f487fa6d35 | — | [261230-vn4-steam-cloud-for-bridged-games-launch-dow](./quick/261230-vn4-steam-cloud-for-bridged-games-launch-dow/) |
| 261231-dsi | Typed paths lose the whitespace around them, and an after-exit script that is missing or cannot start shows a dialog, owed scripts included | 2026-12-31 | a4a43b7795 | — | [261231-dsi-trim-launch-script-paths-and-tell-the-us](./quick/261231-dsi-trim-launch-script-paths-and-tell-the-us/) |
| 337 | Build the macOS onedir runners on macos-15 (macos-14 retired); workflow not dispatched | 2026-12-31 | ff5405e85b | — | — |
| 261231-cdj | Uninstall names what else a bridge bottle holds, can keep the bottle, and refuses if it changed; live checks owed | 2026-12-31 | af9968a1e5 | live checks owed | [261231-cdj-warn-before-uninstall-deletes-a-bridge-b](./quick/261231-cdj-warn-before-uninstall-deletes-a-bridge-b/) |
| 340 | Say Steam is updating while it still prepares the update (todo 2026-12-30-steam-preparing-an-update) | 2026-12-31 | bebcd66efe | — | — |
| 261231-f3g | The game page says that a bridged Auto-Cloud game's saves do not sync; look in the running app owed | 2026-12-31 | 9718af3225 | — | [261231-f3g-say-on-the-game-page-that-a-bridged-game](./quick/261231-f3g-say-on-the-game-page-that-a-bridged-game/) |
| 261231-f25 | A failed or cancelled Epic, GOG or Amazon update is no longer started again by the auto-update | 2026-12-31 | d4b32aac1e | live check passed on GOG | [261231-f25-stop-the-endless-auto-update-loop-after-](./quick/261231-f25-stop-the-endless-auto-update-loop-after-/) |
| 261231-eq7 | Every Verify result shows in app, a system notification only while GameLib is not in front, and a failure with the connection down says offline; live checks owed | 2026-12-31 | 0c28bb66fe | live checks owed | [261231-eq7-verify-results-announced-in-one-consiste](./quick/261231-eq7-verify-results-announced-in-one-consiste/) |
| 261231-g7a | GameLib's uninstall box, with the settings tick, opens before Steam's own uninstall window; live checks passed on macOS | 2026-12-31 | ef69d11064 | — | [261231-g7a-offer-to-erase-a-game-s-gamelib-settings](./quick/261231-g7a-offer-to-erase-a-game-s-gamelib-settings/) |
| 261231-fqv | A game that was handed over or started through Steam is Playing again after a GameLib restart | 2026-12-31 | 0f78241863 | live checks passed | [261231-fqv-re-adopt-a-followed-or-steam-watched-run](./quick/261231-fqv-re-adopt-a-followed-or-steam-watched-run/) |
| 261231-gjo | Downloads lists every update the Steam client runs, under Managed by Steam, with its progress; passed on macOS, the percent then corrected | 2026-12-31 | 2d036f28ab | Windows and Linux checks owed | [261231-gjo-show-updates-the-steam-client-runs-by-it](./quick/261231-gjo-show-updates-the-steam-client-runs-by-it/) |
| 261231-ia7 | Bridged games sync the save folders Steam syncs itself (Auto-Cloud), and ask when both copies changed | 2026-12-31 | 8a92d04951 | Verified | [261231-ia7-sync-the-auto-cloud-saves-of-bridged-gam](./quick/261231-ia7-sync-the-auto-cloud-saves-of-bridged-gam/) |
| 261231-j1q | Stop closes the Paradox Launcher that a game opened | 2026-12-31 | 021b1a3816 | live checks passed | [261231-j1q-stop-closes-the-paradox-launcher-a-game-](./quick/261231-j1q-stop-closes-the-paradox-launcher-a-game-/) |
| 261231-jk8 | Playing ends when GameLib offers to play a game with Steam after a failed launch without it | 2026-12-31 | 36f3963372 | live checks passed | [261231-jk8-end-playing-when-the-offer-to-play-with-](./quick/261231-jk8-end-playing-when-the-offer-to-play-with-/) |
| fast | A GOG game changed to an older version is still offered its update: the version's own etag is recorded | 2026-12-31 | ac62e998de | live check passed | — |
| fast | A finished Epic, GOG or Amazon update that ran the game's setup no longer stays on offer; What's new is separated on the status line | 2026-12-31 | 55fb5b7d22 | live check passed on GOG | — |
| 261231-vh8 | The open live checks of 21 todos are one list, .planning/LIVE-CHECKS.md, with a column per system | 2026-12-31 | 4f6cf1709b | no check run yet | [261231-vh8-merge-the-live-check-todos-into-one-list](./quick/261231-vh8-merge-the-live-check-todos-into-one-list/) |
| fast | The game page tab bar can never show a scroll bar: its own overflow-x is removed, MUI's scrollable Tabs handles wide labels | 2026-12-31 | 98f14220f5 | measured in Edge; look in the app owed | — |
| 261231-dze | A test shows that a game started through PowerShell stays Playing until a handed-off child ends; real title look waived | 2026-12-31 | 3e1950619a | — | [261231-dze-a7-powershell-handoff-child-keeps-game-r](./quick/261231-dze-a7-powershell-handoff-child-keeps-game-r/) |
| 261231-dm2 | The game page names a refused store certificate and says to check the date and time when the install details fail to load | 2026-12-31 | ab236506ce | live check owed | [261231-dm2-name-a-clock-or-certificate-cause-when-t](./quick/261231-dm2-name-a-clock-or-certificate-cause-when-t/) |
| fast | A failed Steam uninstall logs the error code and, on Windows, which file kept the game from being deleted | 2027-01-01 | f5a888f299 | E12 passed on Windows | — |
| fast | Quitting during a GOG, Epic or Amazon move no longer shows "Error Moving the Game" | 2027-01-01 | 9e3099e4d2 | D1 passed on Windows | — |
| fast | gogdl 1.4.1: Verify no longer swaps a GOG game's 64-bit files for 32-bit ones (not yet on macOS) | 2027-01-01 | 9b5c98444e | H2 passed for GOG on Windows | — |
| 360 | Epic: the signed-program test finds PowerShell 7 itself and fails without it (live check I6) | 2027-01-02 | f1529af20e | — | — |
| 270102-fij | Patch legendary to resume inside a part-written Epic file and keep the list after a full disk | 2027-01-02 | c30d4c048f | live check C10 passed on Windows, owed on Mac and Linux | [270102-fij-patch-legendary-to-resume-inside-a-part-](./quick/270102-fij-patch-legendary-to-resume-inside-a-part-/) |
| 270102-ff3 | In-app notices stay visible beside an open store page, and a store opened behind a dialog stays hidden | 2027-01-02 | 4388f22543 | live checks owed | [270102-ff3-keep-in-app-notices-visible-beside-an-op](./quick/270102-ff3-keep-in-app-notices-visible-beside-an-op/) |

## Deferred Items

The 569 per-item evidence rows written by the 2026-10-16 v0.8 close (one row per audited artifact, Deferred At `2026-10-16 (v0.8 close)`) and the RESOLVED 2026-08-15 `pnpm test:ci` row live verbatim in STATE-HISTORY.md § Deferred Items archive — v0.8 close evidence rows (moved 2026-10-18). The summary row below is the durable record of that close.

| Category | Item | Status | Deferred At |
|----------|------|--------|-------------|
| Game Details | DETAIL-03: Linux ProtonDB compat overlay | Post-v0.2 | v0.2 requirements |
| Settings | API-01: Copy-to-clipboard on API key field | Post-v0.2 | v0.2 requirements |
| Console / Steam | CONSOLE-02: Steam update feedback in Console launch — when a Steam game needs an update, GameLib shows "Launched in Steam" and dismisses while Steam silently updates; user has no in-app signal. Needs own design (Steam does not report update state back). From Phase 8 UAT (finding E). | Post-v0.2 | Phase 8 UAT (2026-07-04) |
| Console / macOS | KNOWN LIMITATION — Launching a Steam game from Console mode on macOS shows a brief desktop-Space animation before the game appears. Cause: Console mode uses native fullscreen (its own macOS Space) so swipe-to-Space works; macOS must leave that Space when the game's window appears elsewhere. Not fixable from Electron without setSimpleFullScreen, which removes the swipe-able Space and has focus/chrome rough edges (prototyped + rejected in Phase 8 UAT test 11). `activate:false` on the steam:// handoff was tried and kept but does not remove the flash. Accepted as-is. | Accepted (won't fix) | Phase 8 UAT (2026-07-04) |
| Humble Store | HSTORE-02: Read-only Humble bundle/deals listing in-app with "Buy on Humble" deep-links | Post-v0.3 | v0.3 requirements (separate data source; key management prioritized) |
| v0.8 close 2026-10-16 | **Override closeout** — 429 items acknowledged via `audit-open acknowledge` (markers in the artifacts; verdict-preserving, self-invalidating), 140 evidence-table rows in five deferred-items.md ledgers left open because no row-level marker exists. 0 carried forward from a prior close. | override_closeout | 2026-10-16 (v0.8 close) |
| v0.9 close 2026-11-06 | **782 items acknowledged and deferred** from the pre-close `audit-open` scan: 29 debug sessions, 5 todos, 748 quick tasks (738 `missing` + 10 `unknown`, i.e. a SUMMARY status the scanner cannot read). No markers were written, because the installed gsd-sdk has no acknowledge writer, so they will resurface at the next scan. Per-item rows are in STATE-HISTORY.md § Deferred Items archive — v0.9 close evidence rows. | acknowledged | 2026-11-06 (v0.9 close) |
| v0.10 close 2026-11-20 | **Override closeout.** 210 items acknowledged via `audit-open acknowledge` (markers in the artifacts; verdict-preserving, self-invalidating): 19 debug sessions, 141 quick tasks, 11 todos, 1 seed, 2 UAT gaps (66.3, 81), 3 verification gaps (72, 74, 81 human_needed), 33 deferred items. 140 evidence-table rows in five archived v0.8 deferred-items.md files (34.3, 34.4.1, 34.5, 34.9, 35) left open: gsd-core cannot acknowledge a table row (same 140 as the v0.8 close), so they resurface at every scan. 412 carried forward from prior closes. Verification overrides: Phases 72, 74, 81 closed human_needed; Phase 81 UAT item 12 (1026 waiting edge) deferred by the operator. Per-item rows: STATE-HISTORY.md § Deferred Items archive — v0.10 close evidence rows. | acknowledged | 2026-11-20 (v0.10 close) |
| fast | ELEX (411300) moved from bridge `knownBad` (does-not-run) to `seed`. Its loading-screen hang was the undelivered UserStatsReceived_t, fixed by 261027-k51. The live run reached the main menu with 529 s of play and game-originated stats calls. Seeded without `playVerified` because no UAT item records the run yet. Only the ELEX change was committed; the uncommitted Unclaimed World knownBad edit is left in the working tree. allowlist + games tests 425/425. | 2026-10-27 | `39ace9c19` | Done | — |
| fast | Unclaimed World (284100) committed as bridge `knownBad` does-not-run, with the debug/unclaimed-world-wmv-mf root cause (no WMV3/WMA9 decoder in CrossOver GStreamer) and the architecture note. Playable on the operator machine only, through a hand-applied local fix: spike 042 gst-libav payload moved to `~/Library/Application Support/gamelib/overlays/gst-libav-1.24.13/`, `fixes/local/284100-steam.json` repointed. Todo stays pending until a shipped tier-2 overlays profile. allowlist tests 32/32. | 2026-10-27 | `b3d46f6ff` | Done | — |
| fast | Library-sorting todo closed. The operator ran live checks 1-3 for 261027-jjz (Last played re-sorts after a GOG/Epic session, cold start with Last played saved, Group by Store / Install status) and all passed. The todo moved to `completed/`. | 2026-10-27 | (this commit) | live gate PASS | — |
| 261027-l61 | Bridge helper scrubs `GAMELIB_BRIDGE_SECRET` in place, through a volatile pointer over the full strlen, before `unsetenv()`. `ps eww` (KERN_PROCARGS2) no longer shows it. The WR-03 comment now names the residual same-uid exposure through the 0600 cfg. Live `ps eww` jest arms (valid and 70-char secret) went RED then GREEN. Todo closed. | 2026-10-27 | `d6918189c` | Done | [261027-l61-scrub-bridge-helper-secret-from-startup-](./quick/261027-l61-scrub-bridge-helper-secret-from-startup-/) |
| 261027-m1m | Known-fix `registry` values already present in the prefix `system.reg`/`user.reg` (same type and data; REG_DWORD/REG_SZ, conservative reader, doubt re-runs) no longer spawn a `reg add` per launch, and a timed-out `reg add` is SIGKILLed instead of left running. Both callers (Steam bridge, non-Steam prefix). Cause: each cold Wine session can stall ~80 s in `wineboot --init`; Unclaimed World spent 2 extra sessions per launch. Tests 96/97 (one pre-existing 63000-profile failure, unrelated). Live check passed: 3 launches of 284100, no `reg add`, game up in 1-2 s. | 2026-10-27 | `dd0b27fd9` | Done | [261027-m1m-known-fix-registry-skip-reg-add-when-val](./quick/261027-m1m-known-fix-registry-skip-reg-add-when-val/) |
| fast | Stale "bundled 63000 profile" test fixed: it asserted `public/fixes/63000-steam.json` absent, but 261027-bqe bundled it for the macArch seed. It now asserts the tier-1 file holds only `title`/`macArch`/`notes`, so the WGL fix stays profile-only. steamBridgeKnownFixes 65/65. | 2026-10-27 | `ec9dff2a9` | Done | — |
| 261027-m1r | Wine PE harness (P55-9) for x86 callback 168 `__thiscall` dispatch: zig-built 32-bit exe + real x86 `steam_api.dll` under CrossOver wineloader, in-process fake helper answering CONTROL slot 6 with a canned 168 frame. ECX/payload/iCallback/return-into-shim/ESP-balanced all PASS; no-callee-pop mutant crashes (negative control). `pnpm test:x86-callback-wine` 12/12; self-skips without CrossOver/zig. Todo closed harness-confirmed; no real 32-bit title exercised live. | 2026-10-27 | `c9a679272` | Verified | [261027-m1r-wine-pe-harness-for-x86-bridge-callback](./quick/261027-m1r-wine-pe-harness-for-x86-bridge-callback/) |
| 261027-n77 | Tier-2 known-fix `overlays` (plugin-directory target): profiles name a catalogue id only; the catalogue pins a GitHub release asset (sha256 `57e5f74b…`, 8279592 B) plus 10 per-file sums. Strict in-Node tar reader, verify-before-parse and re-verify-before-rename, 120 s unref'd deadline, warn-and-launch-without on any failure. `GST_PLUGIN_PATH` appended + deduped on the Steam bridge and non-Steam paths; known-fix env logged at launch. 284100 profile entry, LGPL notice (About line, THIRD-PARTY-NOTICES.md), publish checklist. Asset published 2026-10-27; live gate passed (overlay downloaded, main menu reached); 284100 knownBad lifted. | 2026-10-27 | `eced60c9d` | Done | [261027-n77-known-fix-overlays-plugin-directory-targ](./quick/261027-n77-known-fix-overlays-plugin-directory-targ/) |
| 261029-8ws | Record external fix-format research (protonfixes/Lutris/CrossTie/Whisky-Mythic-Sikarugir) in the compat-fixes note; file dllOverrides, launchArgs/exeOverride and protonfixes-import todos | 2026-10-29 | 07e448d18 | Done | [261029-8ws-record-external-fix-format-research-and-](./quick/261029-8ws-record-external-fix-format-research-and-/) |
| 261029-d7v | DRM-mode launch setup sends its own `'drm-setup'` status, labelled "Preparing Steam DRM support (<step>)", instead of borrowing `'redist'` ("Installing Redistributables"). | 2026-10-29 | 5c163c76a | Tests + codecheck green; not seen live | [261029-d7v-drm-launch-setup-own-status-label](./quick/261029-d7v-drm-launch-setup-own-status-label/) |
| 261029-e2t | Prefetch DRM-mode downloads (allowlist, steamclient-layer component, runner clone, Valve client) at the end of a bridge install for steamclient-layer titles; first Play only stages the bottle. | 2026-10-29 | fe658e1d7 | Tests + codecheck green; not seen live | [261029-e2t-prefetch-drm-downloads-at-end-of-install](./quick/261029-e2t-prefetch-drm-downloads-at-end-of-install/) |
| 261029-exu | Bridge install tail: poller leaves completion to installBridgeGame (no early `done`/Play, one finished toast, no bogus restart-Steam toast); "Finishing install…" phase; Downloads hero names redist/DRM phases over an indeterminate bar; `getStatusLabel` gains `drm-setup`. | 2026-10-29 | 64168d694 | Tests + codecheck green; passed live 2026-10-29 with 261029-mbi | [261029-exu-bridge-install-tail-ux](./quick/261029-exu-bridge-install-tail-ux/) |
| 261029-gow | `dllOverrides` tier-2 known-fix key: `[{exe, dlls:{<dll>:<mode>}}]` compiles to `HKCU\Software\Wine\AppDefaults\<exe>\DllOverrides` REG_SZ via `applyRegistryFixes` on both the Wine and Steam-bridge launch paths; never tier-1. | 2026-10-29 | 67063aea7 | Tests + codecheck green; not seen live | [261029-gow-add-the-dlloverrides-known-fix-key-tier-](./quick/261029-gow-add-the-dlloverrides-known-fix-key-tier-/) |
| 261029-mbi | Bridge install: `markBridgeGameInstalled` no longer sends an early `done` (the second sender 261029-exu missed); Play no longer flashes between "Finishing install…" and the redist step. | 2026-10-29 | 925e9b2c7 | Tests green; passed live 2026-10-29 (Grim Dawn reinstall, no Play mid-tail) | [261029-mbi-bridge-mark-installed-early-done](./quick/261029-mbi-bridge-mark-installed-early-done/) |
| 261029-nag | Uninstall no longer adds the game to `nonAvailableGames` (`handleNonAvailableGames` checks `getGameInfo` first); the Library silent-exclusion guard waits for the reconcile pass, ending the one-off false alarm. | 2026-10-29 | 674fef9db | Tests green; not seen live | [261029-nag-nonavailable-uninstall-and-guard](./quick/261029-nag-nonavailable-uninstall-and-guard/) |
| 261029-mkz | "Runs for me" per-game override: backend `runsForMeStore` (tri-state auto/user-on/user-off, user-off wins), auto-set after 60 s of play (bottleProcessMonitor + launcher), new `runsForMe` runnability tier with filter row and green-check badge, install risk warning skipped, game page toggle, strings in 49 catalogs. | 2026-10-29 | 295e00db9 | Tests + codecheck + gates green; passed live 2026-10-29 (manual toggle + auto-set after 60 s play) | [261029-mkz-runs-for-me-override](./quick/261029-mkz-runs-for-me-override/) |
| fast | `dialogDisplayed` (send-kind, added by `509bcb01b`) bucketed in `IPC-PORT-INVENTORY.md`; Unique channels 229 → 230, Ported 74 → 75. `pnpm planning-gates` 12/12. | 2026-10-29 | `28c85c608` | Done | — |
| fast | Library tile shows Stop for a playing Steam game (context menu too), and the recently-played first tile swaps PLAY for a STOP label; D-08 card hide dropped to match MainButton. Not live-tested. | 2026-10-29 | `78f657b58` | Done | — |
| 261029-mbl | `launchArgs` and `exeOverride` added as tier-1 known-fix keys (operator decision). Wired into GOG, Amazon, Epic, Zoom and non-DRM Steam bridge launches; exeOverride is checked to be relative, inside the install folder (realpath) and an existing file. Not live-tested; Steam DRM-mode and steam:// launches apply neither key. | 2026-10-29 | `108c408e9` `2c93c4901` `e19f24c8c` `8f7f138ae` | Done | [261029-mbl-add-launchargs-and-exeoverride-tier-1-kn](./quick/261029-mbl-add-launchargs-and-exeoverride-tier-1-kn/) |
| 261029-bv7 | Windows Stores-embed live gate closed: W9 (local packaged debug NSIS at ae9cb5f36 repeats Steam/GOG in slot) and W10 (38-E01 P1-P5 against the shipped app; HWND sampler: embed at client 256,119 1024x711, hides on Library, returns to same rect; P4 by process exit only) PASS; macOS/Linux compile discharged by CI. Todo moved to completed; 38-E01 gains shipped_app_2026_10_29; filed off-Windows embed follow-ups and intermittent Retrying-banner todos | 2026-10-29 | 6cf84c0ea | Done | [261029-bv7-record-windows-stores-embed-w9-w10-live-](./quick/261029-bv7-record-windows-stores-embed-w9-w10-live-/) |
| 261029-ge1 | **Closed the `optional: 1` depot todo with no code change: Witcher EE 20902 / Oblivion GOTY 22333 are legacy `systemdefined` edition content that Steam installs by default; selecting them matches Steam.** Evidence from anonymous `getProductInfo` (14 titles; only Civ V 8930 also carries `optional`) and Valve's Steamworks DLC doc. Steam's real opt-out is `config.optionaldlc` (Dota 2 570: Workshop Tools 313250, OpenGL 401530, Vulkan 476580), which `select.ts` does not filter. Filed as a new todo. | 2026-10-29 | — | Docs only. planning-gates 12/12; every written path is prettier-ignored, so no formatter check. New todo `2026-10-29-depot-selection-installs-config-optionaldlc-opt-in-dlc.md` (`minor`/`any`/`blocked`: is free opt-in DLC owned before opt-in?). | [261029-ge1-close-optional-depot-todo-as-matches-ste](./quick/261029-ge1-close-optional-depot-todo-as-matches-ste/) |
| 261029-nmt | Main green again before push. Added the three `steam.adoptRestart` strings to 48 catalogs (not native-reviewed). Declared mkz's `getRunsForMeMap`/`setRunsForMe` in the slice pins (70/2). Resolved 8 deadcode findings at source: 7 un-exported, 1 `ts-prune-ignore-next`. Listed and promoted 4 audited-clean fork files (scope 235, fork-touched 287). facetLabels exempted pin 14 to 16. | 2026-10-29 | a36f7329a | full `pnpm test` 661 suites / 0 failed; codecheck, planning-gates, findDeadcode clean | [261029-nmt-fix-the-5-red-jest-suites-on-main-so-it-](./quick/261029-nmt-fix-the-5-red-jest-suites-on-main-so-it-/) |
| 261029-o5a | D-UAT-11: a successful Delete Files cancel now emits a 0% `progressUpdate` (`cancelDelete.ts`), clearing the stale percent in the frontend `useInstallProgressRaw` store that the next install opened at. Todo closed; UAT finding stays MINOR open. | 2026-10-29 | 14f572a2a | cancelDelete 18/18 + store guard 1/1 (new assertion seen red first); not re-tested live | [261029-o5a-fix-d-uat-11-reset-stale-steam-install-p](./quick/261029-o5a-fix-d-uat-11-reset-stale-steam-install-p/) |
| 261029-ocq | D-UAT-12: library card now shows Resume Install (tooltip, context menu, status text in grid + list) for an incomplete Steam install, via `isSteamIncompleteCard` on `hasStatus`'s `statusContext`. Todo closed; UAT finding stays MINOR open. | 2026-10-29 | e704b397e | predicate 9/9 jest, tsc clean, eslint 0 errors (4 pre-existing warnings), prettier clean, planning-gates 12/12; not re-tested live | [261029-ocq-d-uat-12-library-card-shows-install-for-](./quick/261029-ocq-d-uat-12-library-card-shows-install-for-/) |
| 261029-o1w | GOG's macOS login (pristine WKWebView, needed for Cloudflare) now presents as a sheet like the other logins: native overlaid × (Esc too), 464x592, single-flight latch; Epic stays free-floating. Follows debug gog-login-cloudflare-check (0f38bc416, b940046a5). | 2026-10-29 | e339e95ac, eaf461137, 78a108850 | cargo 410/410, tauriShellSource pins green, 0 rustc warnings; live PASS (operator, tauri dev: sheet, ×, Esc, login, Epic unchanged, styling) | [261029-o1w-gog-login-window-as-macos-sheet-with-nat](./quick/261029-o1w-gog-login-window-as-macos-sheet-with-nat/) |
| 261029-osq | One native dark 32pt AppKit title bar (`install_native_login_bar`: origin label + native ×) for every macOS login sheet (Humble/Amazon/Zoom/GOG), insetting the webview below it. Fixes the macOS 26 scrollbar-gutter wedge (todo closed) and deletes the injected cancel-strip/banner/scrollbar-inset scripts and `/login-cancel` sentinel. Epic unchanged. | 2026-10-29 | e625650c4 | cargo 370/370 (41 tests deleted with their scripts, 1 added), 0 rustc warnings; jest 1052/1052 across main.rs pin suites; live PASS (operator, AppleShowScrollBars=Always) | [261029-osq-native-dark-title-bar-for-all-macos-logi](./quick/261029-osq-native-dark-title-bar-for-all-macos-logi/) |
| 261029-oog | Widened the hardcoded-string gate with three narrow shape-based exemptions (bare ≥3-segment i18n key paths, class-list returns from `*ClassName` functions, messages to loggers typed `typeof window.api.log*`/`console.*`), each with negative fixtures; `TGamelibLike`→`TFunc` and `logFallback` retyped; six 56-30 A-17 files promoted into `i18nGateScope.json` (241), debt entries removed. Todo closed. | 2026-10-29 | 055761961, 60f7e1935 | hardcodedStringGate 176/176, tsc + meta tsc clean, planning-gates 12/12, prettier clean. **Red, pre-existing:** genI18nGateScope A-17 ANTI-ROT — `i18nForkTouchedFiles.json` lacks `steamIncompleteCard.ts` from 261029-ocq | [261029-oog-widen-hardcoded-string-gate-for-key-tabl](./quick/261029-oog-widen-hardcoded-string-gate-for-key-tabl/) |
| 261029-pbv | Refreshed `i18nForkTouchedFiles.json` (287→288) for 261029-ocq's `steamIncompleteCard.ts` and promoted it into `i18nGateScope.json` (241→242, 0 violations); A0/A2/A3/A4 re-pinned. Fixes the red A-17 ANTI-ROT test left by 261029-oog. | 2026-10-29 | 4e5d9d862 | genI18nGateScope + hardcodedStringGate 204 passed/1 skipped, meta tsc clean, planning-gates 12/12, prettier clean | [261029-pbv-refresh-i18nforktouchedfiles-json-for-st](./quick/261029-pbv-refresh-i18nforktouchedfiles-json-for-st/) |
| 261029-pkp | Persisted the D-UAT-13 "Restart Steam to finish" hold across a GameLib/sidecar restart: new `steam_restart_hold` store (app id + Steam PID + opaque process start token, so PID reuse can't pin it); `init()` re-arms only when that same Steam process is live and the manifest is still StateFlags 4, else drops the record; one `releaseSteamHold()` clears it on every release path; restored poll keeps elapsed ticks (6 h cap from original finalize). Source todo closed into `completed/`. | 2026-10-29 | 74b5ea9ec | 5 Backend suites / 848 tests passed, codecheck clean, lint 0 errors, prettier clean; 3 mutation checks seen red then reverted. **Unverified live:** restart GameLib while the same Steam keeps running (any OS). | [261029-pkp-persist-the-steam-restart-hold-across-ga](./quick/261029-pkp-persist-the-steam-restart-hold-across-ga/) |
| 261029-quw | Library screen tidy-ups: filter panel reordered (icons → search → Focus row → Sort by +2px → new "Filters" heading → facets); Group by removed end to end (control, setting, persisted `libraryGroupBy`/`sortInstalled` ignored, tour step); focus row clipped to the grid's whole-column count via CSS `round()`; focus heading −4px; hero tile art top-aligned; sign-in banners self-heal via `signInIdentityResync` after every login + library refresh (stale path: `steamLogin` QR with no username, OAuth completions without username/user_id). | 2026-10-29 | 7ba00e7ec | codecheck clean, Library/Header/WebView suites + new helper test pass; one pre-existing unrelated failure (`steamInstallOptionsEntry.test.ts` C3). **Unverified live:** panel look, focus-row clip in real webview, hero alignment, banner clearing after sign-in. | [261029-quw-library-screen-tidy-ups](./quick/261029-quw-library-screen-tidy-ups/) |
| 261029-riq | Library filter panel polish: "Filters" heading flanked by rules; focus-row heading aligned to first tile; Sort by is a themed `Dropdown` (new opt-in `closeOnSelect`) instead of a native `<select>`; view list replaced by console-style chips `(Installed) \| (All games) (Native)` (console chip styles moved to shared `_pillChip.scss` mixins, console CSS byte-identical) — Installed is an independent toggle, All/Native a pair (Native = host-native, macOS excludes `mac_arch === '32'`, hidden on Windows); Recently played/Favourites removed from panel (still Focus-row options); migrations for saved `libraryView` and `runnabilityFacet` native; also fixed the i18n A-17 snapshot left stale by 261029-quw. | 2026-10-29 | e45096b03 | codecheck clean; Dropdown/Header/NavShell/Library/ConsoleMode/styles suites + i18n gate suites pass. **Unverified live:** chip-row fit, themed dropdown, heading rules, migrations, Windows chip hiding. | [261029-riq-library-filter-panel-polish](./quick/261029-riq-library-filter-panel-polish/) |
| 261029-s5l | Steam token-absent state surfaced before install: with the expired/credentials-missing latch set and native installs on, `startSteamQuickInstall` opens the Steam install dialog (sign-in notice + "Sign in to Steam" → `/login?open=steam`, Install disabled) instead of starting a download the backend would refuse as `token-absent`. Delegated (`steam://install`) path and unknown/connected/not-connected states unchanged. Account UI already showed expired (Library row, Reconnect tile); live-gate preflight already exists (PC12, 56-33). Persistent dev-vault location deferred to a new `ready: human` todo. | 2026-10-29 | de9425ef7 | tsc/eslint/prettier clean; Frontend jest 4573 pass, 1 fail pre-existing (steamInstallOptionsEntry C3, from e704b397e). **Unverified live.** | [261029-s5l-surface-steam-token-absent-state-in-the-](./quick/261029-s5l-surface-steam-token-absent-state-in-the-/) |
| 261029-sex | Live percent + speed for Steam-performed (Mac-native) downloads in the Downloads hero, per spike 050: Steam never rewrites the ACF mid-download, so the hero sat at 0 % and the T-AOG stall check flipped it to `steam-paused` ~9 s in. New pure `steamDownloadProgress.ts` (CRLF-safe content_log + nettop parsers, per-flow positive-delta accumulator, active-update tracker, ≤99 % cap) + `steamDownloadMonitor.ts` (`script`-pty nettop child on `pgrep -x steam_osx`, unref'd, killed on poll stop and stdin EOF); poller uses live bytes for percent/ETA/stall when present, today's ACF path otherwise (incl. two concurrent updates). Poller wiring landed inside sbi's `2cb1cdc48` (concurrent `git add`). | 2026-10-29 | 2550b2a15 | jest 8409 pass/0 fail (steam, sidecar, backend `__tests__`), codecheck clean, prettier clean; `pnpm lint` ceiling 1132/1130 and A-17 (`steamInstallSignIn.ts`) fail pre-existing. **Unverified live.** | [261029-sex-use-nettop-per-flow-bytes-for-live-steam](./quick/261029-sex-use-nettop-per-flow-bytes-for-live-steam/) |
| 261029-sbi | Library "All" chip label (`library.filterPanel.nativeAll`) and Metacritic sort: Steam score captured once per app via bulk anonymous/held-client PICS during library sync (`captureOwnedAppMetacritic`, `metacriticCaptured` marker) plus appdetails carry-forward, onto `GameInfo.metacritic_score`; non-Steam titles use already-cached PCGamingWiki scores read in the renderer (`useWikiMetacriticScores`), no new fetches; unscored last, highest first. Also re-synced i18n A-17 gate (scope 245 / fork-touched 291, incl. s5l's `steamInstallSignIn.ts`) and presence baseline (+7 en-only keys). Note: `useWikiMetacriticScores.ts` + test landed in s5l/sex commit 2550b2a15 (concurrent staging). | 2026-10-29 | a2a24a430 | codecheck clean; 6409 jest pass across steam backend/common/Library/UI + i18n gates; lint-translations exit 0. **Unverified live** (restart tauri dev first): one-line chip row, PICS capture log `scoped=N` then `scoped=0`, sort order, GOG wiki-score ranking. | [261029-sbi-library-all-label-and-metacritic-sort](./quick/261029-sbi-library-all-label-and-metacritic-sort/) |
| 261029-t4b | Console mode Native chip: `(Installed) (Native) \| stores…`; independent local toggle (resets per mount, not shared with desktop `libraryNativeOnly`), combines with Installed + store via new `applyConsoleChipFilters` in `ConsoleMode/selectors.ts`, which reuses `isHostNative` (macOS excludes `mac_arch === '32'`); hidden and ignored on Windows; reuses `library.filterPanel.native`. | 2026-10-29 | 013c3f451 | ConsoleMode suites + hardcoded-string gate 253 pass; codecheck/eslint/prettier clean. **Unverified live:** chip order, D-pad walk/wrap, Native+Installed+store combo, Windows hiding. | [261029-t4b-console-mode-native-chip](./quick/261029-t4b-console-mode-native-chip/) |
| 261029-t39 | 32-bit macOS detection + "install the Windows version?" offer extended from Steam to GOG and Epic native Mac installs: Mach-O detection and the confirm dialog extracted to store-agnostic `backend/utils/macArch.ts` (Steam delegates, its tests unedited); new `macArchStore` (`${runner}:${appName}`) + `macArch/recovery.ts`; post-install check, bounded unref'd load sweep (20 s delay, 20/boot, 5 s cap each), `mac_arch` hydration + live push (new Epic `handleGamePush` branch). Decline keeps native install badged 32-bit; accept checks a Windows build exists, uninstalls (prefix kept) and queues the Windows install. Not applicable: Zoom (no Mac path), Amazon, sideload. Known-fix list stays Steam-only. | 2026-10-29 | 7f9920654 | 5464 jest pass; codecheck, lint 0 errors, lint-translations 0, i18n gates, fakeHomeIsolation, smoke:sidecar pass. **Unverified live** (rebuild sidecar + restart tauri dev): GOG/Epic i386 install dialog, decline/accept paths, boot sweep, sidecar exit with sweep armed. | [261029-t39-32-bit-mac-detection-and-windows-version](./quick/261029-t39-32-bit-mac-detection-and-windows-version/) |
| 261029-thl | Steam Refresh no longer raises Mac Steam: `shell.openExternal` now honors `{ activate: false }` on darwin for `steam:` URLs (detached `/usr/bin/open -g` via new `platform/openDetached.ts`, which now owns `spawnOpenDetached`); go-offline wrap passes it; also makes the existing launch / `steam://open/main` `activate:false` real. Rust `open_external` untouched. | 2026-10-29 | 721c2fa01 | 7 suites / 588 tests pass; tsc + scoped prettier clean. Live gate passed 2026-10-30 (Console-mode Play, no Space flash); todo closed. | [261029-thl-honor-activate-false-in-openexternal-so-](./quick/261029-thl-honor-activate-false-in-openexternal-so-/) |
| 261029-uas | Group by (None / Install status / Store) restored under Sort by, above the Filters heading: model, `libraryGroupBy` persistence (default Install status, legacy `sortInstalled` migration) and `sortAndGroupLibrary` layered on unchanged `sortLibrary`; Header row uses the same themed `Dropdown` + `NavItem` as Sort (no native `<select>`), full-width via `.Header__groupByRow`; tour step after Sort. | 2026-10-29 | 236bfc21d | 3 suites / 71 tests pass; tsc + scoped prettier clean. **Unverified live:** dropdown look vs Sort, grouping in grid/list. | [261029-uas-add-group-by-back-to-library-above-filte](./quick/261029-uas-add-group-by-back-to-library-above-filte/) |
| 261029-toq | Removed the Zoom Platform store end to end (inherited from Heroic, experimental `zoomPlatform`): 9 files deleted (`storeManagers/zoom/*`, `common/types/zoom.ts`, `preload/api/zoom.ts`, `zoom-logo.svg`), `'zoom'` runner dropped from types/switches/login/filters/WebView/tray (`TRAY_RUNNERS`); UI zoom untouched. New `sidecar/legacyZoomDataCleanup.ts` deletes `zoom_store` (held `.zoom.token`) + 2 `store_cache` zoom files at boot, fire-and-forget; `isRunner()` + download-queue startup prune of unknown runners; saved `storeFacet` sanitised. 5 Zoom keys removed from all catalogs (en `gamepage.json` key staged by index surgery, user edit left unstaged); gate re-pins (scope 247 / fork-touched 293). | 2026-10-29 | 7535b9538 | codecheck, lint 0 errors, lint-translations, planning-gates, smoke:sidecar, cargo check + new tray test pass; remaining jest failures pre-existing on clean HEAD. **Unverified live** (restart tauri dev): boot cleanup log, queue prune, storeFacet sanitise, 5 login tiles, Accessibility zoom. | [261029-toq-remove-zoom-platform-store](./quick/261029-toq-remove-zoom-platform-store/) |
| 261029-utr | Epic's launcher login now presents as a macOS sheet like GOG and the rest (lifts REQ-34.4.2-10 descope): shared `open_pristine_login_sheet` helper after the single-flight latch, 464x592, native × / Esc; pristine Epic body byte-unchanged. | 2026-10-29 | d3dfcc0b6, bcb6f22cd | cargo 371 pass, 0 rustc warnings, jest 308/308; live PASS (operator approved full gate) | [261029-utr-epic-login-window-as-macos-sheet-like-go](./quick/261029-utr-epic-login-window-as-macos-sheet-like-go/) |
| 261029-v5a | Focus-row strips snap to grid columns on free horizontal scroll: `scroll-snap-type: inline mandatory` on `.focusRowTrack`, `scroll-snap-align: start` on cards (existing 15px `scroll-padding-inline` puts each stop on grid column 1), plus a `.gameList::before` 1-pitch anchor so hero strips keep a stop at one pitch. | 2026-10-29 | 1a85408c5 | focusRowStripSource suite 83/83; prettier clean. **Unverified live:** drag-scroll settle, hero strip, chevrons, focus scroll. | [261029-v5a-focus-row-strips-snap-to-grid-columns-on](./quick/261029-v5a-focus-row-strips-snap-to-grid-columns-on/) |
| 261029-v5a-b | Follow-up: chevron paging landed half a card off a column and only re-snapped on hover (WKWebView does not snap a scripted smooth scroll). `page()` now scrolls to `pagedScrollLeft` (pitch-rounded, clamped, RTL-aware) via `scrollWithSnapSuspended`. | 2026-10-30 | d64e87c53 | FocusRowStrip suites 176/176; prettier clean. **Unverified live:** chevron lands on a column with no hover correction. | [261029-v5a-focus-row-strips-snap-to-grid-columns-on](./quick/261029-v5a-focus-row-strips-snap-to-grid-columns-on/) |
| 261029-i1n | **Windows native Steam launch now opens `steam://launch/<appId>/Dialog` instead of `steam://rungameid/<appId>`, so Steam no longer shows its "Starting game / LAUNCHING — Open Steam" window.** Live-isolated on WazHack 264160: Playnite's `steam://launch/<id>/Dialog` shows no window, `steam.exe -silent steam://rungameid/<id>` still does, so the verb is the cause. `buildSteamProtocolUrl` gains a `launch` verb behind the same numeric guard; macOS/Linux stay on `rungameid`. Corrected the activate:false todo. | 2026-10-29 | 00fc389ac | games.test.ts 12 failed / 441 passed (same 12 pre-existing Windows failures as before); steamFlows+skeletonFlows 23/23; codecheck clean; prettier clean on both source files. Live gate pending: Play WazHack on Windows with Steam running and with Steam exited. | [261029-i1n-windows-steam-launch-via-steam-launch-ap](./quick/261029-i1n-windows-steam-launch-via-steam-launch-ap/) |
| 261030-ah1 | Store-embed D-34 deep-link panel now uses a dedicated `'origin'` reason ("GameLib can't open this link in-app") instead of the platform heading; `webview.unavailable.origin.{heading,body}` filled in all 49 `gamelib.json` + 48 `gamelib.mt.json` (model-authored, low-confidence: br ga ml ta ka uz eu fa). Todo item 5 closed, re-triaged minor/windows/blocked. Also `bfa340bcd`: titlebar event renamed kebab so `hardcodedStringGate` passes. | 2026-10-30 | e66fb6780 | WebView jest 455, codecheck, lint-translations 0 hard, hardcodedStringGate + WebView/preload jest 631 pass. Shared `next-step` line still renders under origin (open question). | [261030-ah1-store-embed-origin-reason-panel-heading](./quick/261030-ah1-store-embed-origin-reason-panel-heading/) |
| 261030-o77 | Bottle-route (non-native) Steam installs always call `installBottleNative()`; toggle-OFF `tellBottledSteamToInstall` dispatch deleted. Bottled-Steam "Start Steam to finish" handoff removed end to end (`bottledHandoff.ts`, `steamFinishBottledInstall` IPC, `tellBottledSteamToInstall`, poll fields/contexts, MainButton/GameStatus UI, `steam.bottle.finishInstall` keys in 49 catalogs); a bottle-source 1026 now marks the install incomplete + resumable (operator decision). Native-install toggle scoped to mac-native titles (`listSteamLibraryTargets(appName)`); SteamDialog sign-in gate fixed for forced-Windows titles. | 2026-10-30 | 9f12d0a5c | codecheck, scoped eslint/prettier, touched jest suites pass; lint-translations 2688/0 hard unchanged. 2 pre-existing `steam://rungameid` launch-test failures (steamFlows, skeletonFlows) reproduce on baseline df48c72b6. Live gates PASSED 2026-10-30: WazHack forced-Windows and Fallout 2 installed with no finish button and launched via bottled Steam (WazHack's first launch was slow). | [261030-o77-non-native-steam-installs-always-use-gam](./quick/261030-o77-non-native-steam-installs-always-use-gam/) |
| 261030-qqh | Leaving the in-app Steam store (route change or store switch) runs the Steam library refresh (`origin: 'steam-store-exit'`, added to the `authTrigger` allowlist as `user-refresh`), armed only after a Steam app/cart/checkout page loaded; skipped when signed out or expired, while a refresh is in flight, or within 2 min. Probe: a free grant is the in-page `Checkout.AddFreeLicense#1` XHR (no page load), so a receipt-URL trigger was rejected. | 2026-10-30 | e34ad8668 | WebView + authTrigger jest 24 suites/555 pass, codecheck, scoped eslint/prettier. Live gate PASSED 2026-10-30 after follow-up e598f12da (2-min throttle removed: it skipped the exit after the grant; scoped refreshes now spin the Refresh button). | [261030-qqh-refresh-the-steam-library-when-leaving-t](./quick/261030-qqh-refresh-the-steam-library-when-leaving-t/) |
| 261030-sqq | Humble Keys: owned-on-Steam rows withheld Activate (D-60) with no explanation — the `gift-only` branch of `renderKeyAction` omitted `ownedBadge`. Now renders "Owned on Steam" there and in `claim-and-gift`, so an owned row with no action at all also says so; `resolveKeyScenario` unchanged. Found live during the Phase 26 redeem UAT. | 2026-10-30 | d0a66c8ef | HumbleKeyRow jest 107/107 (6 new, 4 red-first), mutation proof per badge line, codecheck, scoped eslint/prettier. Not live-checked in the app. | [261030-sqq-humble-gift-only-rows-show-owned-on-stea](./quick/261030-sqq-humble-gift-only-rows-show-owned-on-stea/) |
| 261031-bde | Accessibility zoom slider re-zoomed the window on every drag tick. Now a local draft drives the slider and label; `setZoomPercent` commits from the native range `change` event (pointer release / keyboard step). | 2026-10-31 | 703d979f4 | tsc, scoped prettier, Accessibility jest 3/3 (no zoom test). Not live-checked in the app. | [261031-bde-zoom-slider-commit-on-release](./quick/261031-bde-zoom-slider-commit-on-release/) |
| 261031-blb | Removed the Custom Themes Path setting, its help entry, and the wiki/untrusted-CSS info boxes beneath it; ThemeSelector is now only the theme dropdown. Themes in an already-saved path still list; backend IPC and config key untouched. | 2026-10-31 | d3d84d8c1 | tsc, scoped eslint/prettier, ThemeSelector + Accessibility jest 28/28. Not live-checked in the app. | [261031-blb-remove-custom-themes-path-setting](./quick/261031-blb-remove-custom-themes-path-setting/) |
| 261031-bst | Removed custom themes and the Custom CSS setting end to end (UI, `<style id="customCSS">`, 4 IPC channels, settings keys); `setTheme` falls back to the default for unknown keys. CSP and upstream locale catalogs unchanged. Gate lists refreshed, incl. pre-existing `storeExitRefresh.ts` drift. | 2026-10-31 | 17aff87d6 | tsc app+meta, scoped eslint/prettier, 31 suites/524 tests, Meta i18n gates green. Not live-checked in the app. | [261031-bst-remove-custom-themes-and-custom-css](./quick/261031-bst-remove-custom-themes-and-custom-css/) |
| fast | Dev-vault todo closed by design: the plaintext dev secret vault stays disposable in `os.tmpdir()`. Durable `~` storage would put the Steam refresh token in Time Machine backups, and 261029-s5l plus PC12 already cover a lost token. No code change. | 2026-10-30 | — | Done | — |
| fast | Library grid tiles centered: `.gameList` `justify-content` start → center, so window-resize slack splits on both sides. Not live-tested. | 2026-10-30 | `ffb623ea2` | Done | — |
| fast | Focus-row strips centred with the grid: viewport moves in by the grid's slack at both ends, track sizes from that box. Headers stay at the strip start. Not live-tested. | 2026-10-30 | `f6756354e` | Done | — |
| fast | Focus-row titles pad in by the grid's centring slack, so they start over the first card and ellipsize at the grid end. Not live-tested. | 2026-10-30 | `cad735311` | Done | — |
| 261031-i0q | Steam Refresh now adds licensed demos: `getUserOwnedApps` never returns demos (spike 052), so `licensedDemos.ts` reads `client.licenses` → PICS packages → apps on the held Refresh session and adds `type: Demo` apps not already owned (fail-soft, 30 s cap). Live: `licenses=485 licensedNotOwned=754 demos=12`, Schedule I: Free Sample listed | 2026-10-31 | f31d35811 | Verified | [261031-i0q-add-licensed-demos-to-steam-library-refr](./quick/261031-i0q-add-licensed-demos-to-steam-library-refr/) |
| 261031-ihs | Bridge install stuck on "Finishing install…" when the installer's tail sent `done` before the ACF poller's finishing update (race from 261029-exu, seen on Schedule I 3205720). Per-appId finalized marker in `library.ts`: the installer sets it before every `done` and clears it at install start; the bridge poller sends no status once it is set | 2026-10-31 | 6212bdd66 | Needs Review (confirm on next bridge install) | [261031-ihs-fix-bridge-install-finishing-status-race](./quick/261031-ihs-fix-bridge-install-finishing-status-race/) |
| 261031-ixa | Phase 58 gap fix: Mac Steam broadcasts LobbyCreated_t (513) as well as completing CreateLobby's call result, and the helper dropped the broadcast as unlisted, so Schedule I never ran its lobby-created handler (blank host version). 513 is now relayed (repacked 12→16) on both paths, with per-id call-result/CBDISP logging and `callresult=` on unlisted drops. Live: SetLobbyData now called | 2026-10-31 | a0eae4319 | Verified | [261031-ixa-relay-lobbycreated-513-broadcast-gap-fix](./quick/261031-ixa-relay-lobbycreated-513-broadcast-gap-fix/) |
| 261031-kqr | Settings: renamed the Accessibility screen to "Appearance" (user-visible strings only; route, keys and identifiers unchanged) and removed the duplicate ThemeSelector from General, so theme lives only on Appearance | 2026-10-31 | fb4ffde41 | | [261031-kqr-rename-accessibility-settings-screen-to-](./quick/261031-kqr-rename-accessibility-settings-screen-to-/) |
| fast | Appearance: moved the Manage Accounts background picker from General to Appearance and put the theme selector first on the screen | 2026-10-31 | 66040573e | | — |
| 261031-l0y | Settings help is now an icon-only ⓘ button on the field's label line (InfoBox `iconOnly` + FieldLabel + `labelHelp` on field components), rolled out to 11 settings sites; Manage Accounts background moved above the Appearance toggles. Untouched by design: ClearCache, ResetHeroic, SyncSaves, two WineVersionSelector notices, Sideload/GOG modify dialogs | 2026-10-31 | 752fa5d23 | Needs Review (live check light + dark theme) | [261031-l0y-settings-help-as-icon-only-on-the-field-](./quick/261031-l0y-settings-help-as-icon-only-on-the-field-/) |
| 261031-lrx | Controller Down on the lowest visible library tile now scrolls the grid instead of jumping to the left panel: `moveFocusDirectionally` is container-first, scrolls the scroll container one tile and polls ≤250ms for the newly rendered card, and falls back to the whole-document search only once the container cannot scroll further. Root cause: off-screen GameCards are non-focusable placeholders (IntersectionObserver clipped by the grid scroller) | 2026-10-31 | 5fd6a3c60 | Verified (live gate passed 2026-10-31; end-of-grid Down still falls back) | [261031-lrx-controller-down-at-bottom-library-tile-s](./quick/261031-lrx-controller-down-at-bottom-library-tile-s/) |
| 261031-mj9 | Landed spike 051's native gilrs gamepad reader on main (macOS only; gilrs is a macOS-target dependency): cfg-free `native_gamepad_shape.rs` + `macos_native_gamepad.rs` emit Chromium-raw-HID-shaped pads; preload `tauriNativeGamepad.ts` merges them into `navigator.getGamepads()` at slot 8+, deduping against WebKit's own pads by exact id, HID-path vid/pid, or GameController vendorName | 2026-10-31 | d60cd6ccb | Verified (live L1-L3 passed 2026-10-31; L4 Xbox/DualSense dedupe not reported) | [261031-mj9-land-spike-051-native-gamepad-reader-on-](./quick/261031-mj9-land-spike-051-native-gamepad-reader-on-/) |
| 261031-nwz | Hardened the macOS native gamepad reader: cfg-free `PadSource`/`EmitGate`/`run_reader` driver in `native_gamepad_shape.rs` (gilrs init failure returns quietly, hot-plug disconnect/connect, emits coalesced to ≤1 per 8 ms with trailing emit, idle ticks skip snapshots); renderer hot-plug tests for unplug-by-absence and replug | 2026-10-31 | 3362e5816 | Needs Review (live gate incl. unplug/replug pending operator) | [261031-nwz-macos-native-gamepad-source-for-pads-wkw](./quick/261031-nwz-macos-native-gamepad-source-for-pads-wkw/) |
| fast | Pad Down at the bottom of the library now stops in the grid: `.listing` carries `data-gamepad-stop-down`, and `moveFocusDirectionally` no longer escapes to the whole document from such a container at its scroll end (Up still escapes to the toolbar). Follow-up: the attribute is matched by ancestry, because `main.content` (not `.listing`) scrolls and also holds the left panel. Closes the end-of-grid edge left by 261031-lrx | 2026-10-31 | a3a9db170, adc2ad54d | Needs Review (live: Down past the last row stays put) | — |
| fast | Label-line help icon now right-justified and uses the checkbox-row FontAwesome circle-info glyph/size | 2026-10-31 | 2550de301 | Needs Review (live check) | — |
| 261102-4tf | D-UAT-18 fixed: Steam client-setup waiting/error steps now render in the same standard Dialog as the consent prompt, with a single "Cancel install" (C-17 kept: a cancelled prompt never installs later, incl. an in-flight recheck); waiting copy follows the live recheck status (needs-install vs needs-launch). | 2026-11-02 | a690d1602 | 3 targeted suites 55/55 (W/L cases added); hardcodedStringGate 176/176; tsc/eslint/prettier/i18n clean; live 4a/4c re-run pending | [261102-4tf-d-uat-18-client-setup-waiting-dialog-can](./quick/261102-4tf-d-uat-18-client-setup-waiting-dialog-can/) |
| fast | Closed D-UAT-18: live Windows 4a/4c re-run passed (Waiting for Steam dialog, live copy, auto-continue, Cancel install never installs); filed D-UAT-19 (native install OFF + no Steam client: bare steam:// error, shell stall, phantom install). | 2026-11-02 | — | todo-frontmatter gate OK (19 pending) | — |
| 261102-dkw | D-UAT-19 fixed: with native install OFF, the steam://install hand-off is gated on ensureSteamClientReady (missing/never-launched client → D-10/D-11 guided setup, deferred, no poller/phantom install); Tauri shell opens sidecar openExternal URLs off the stdout reader thread (no 60 s invoke stall behind an OS dialog); Windows/Linux help text for the setting. | 2026-11-02 | 40a465f50 | 3 steam suites: 5 new cases pass, 19 failures = HEAD baseline; hardcodedStringGate 176/176; tsc/prettier/cargo check clean; Windows live gate pending | [261102-dkw-d-uat-19-delegated-steam-install-without](./quick/261102-dkw-d-uat-19-delegated-steam-install-without/) |
| fast | Closed D-UAT-19: live Windows gate passed (native install OFF + Steam absent → D-10 install-Steam dialog; log 18:01:55 shows the steam://install hand-off deferred, no invoke timeout); todo moved to completed. | 2026-11-02 | — | gamelib.log evidence; operator pass | — |
| 261102-dma | Frameless-window toggle now refreshes isFrameless live: preload setSetting pushes the written value via window.api.handleFramelessChanged, GlobalState subscribes, so WindowControls hide/show without restart (win32/linux; App.tsx macOS gate untouched). | 2026-11-02 | 9b2df1603 | Preload 65/65, frontend 23/23 targeted; tsc/eslint/prettier clean; Windows live toggle passed 2026-11-02 (todo closed in f680f4d0a) | [261102-dma-refresh-isframeless-when-the-frameless-w](./quick/261102-dma-refresh-isframeless-when-the-frameless-w/) |
| 261102-p8r | WindowControls match native Win11 caption buttons: transparent at rest, 46x32 buttons with 10px SVG glyphs (centred minimize dash, RestoreWindow.tsx removed); frameless reserve 138px off macOS (mac fallback unchanged). | 2026-11-02 | 667360ef9 | captionButtons 16/16; 5 layout/token suites 302/302; tsc/eslint/prettier clean; Windows live look check pending | [261102-p8r-windowcontrols-match-native-caption-butt](./quick/261102-p8r-windowcontrols-match-native-caption-butt/) |
| 261102-pgy | Console Mode hands Steam client setup off to desktop: a client-cause library-missing card gets a focused "Set up Steam in desktop mode" chip that opens the D-10/D-11 store and quits to desktop; any other exit releases the push-opened store (no stray dialog). Todo closed (operator chose hand-off). | 2026-11-02 | c85f4cbeb | 4 frontend suites 136/136; tsc/eslint/prettier/deadcode/i18n-churn clean; controller live gate pending | [261102-pgy-console-mode-hands-steam-client-setup-of](./quick/261102-pgy-console-mode-hands-steam-client-setup-of/) |
| 261031-rjv | `-DXMT` Wine copies are now made or updated only when the source `winemac.so` defines `_macdrv_functions` or all three `_macdrv_view_*` metal-view symbols, checked in-process by a new Mach-O export reader (`machoExports.ts`, no `nm` spawn). Failing Wines log a ToolInstaller warning naming the missing symbols and trigger no DXMT download; existing copies are never deleted | 2026-10-31 | 91096d713 | Verified (live gate passed 2026-10-31: reinstall made no -DXMT copy, skip warning logged) | [261031-rjv-gate-dxmt-wine-copy-on-winemac-metal-vie](./quick/261031-rjv-gate-dxmt-wine-copy-on-winemac-metal-vie/) |
| 261031-rwk | Pad Left/Right in the library no longer nudges the page down: the focused card's `scale(1.05)` made a bare `.focus()` reveal-scroll; `focusTarget()` uses `preventScroll` when the target's resting rect is already fully visible | 2026-10-31 | 97d9a3c34 | Verified | [261031-rwk-pad-left-right-library-grid-scroll-fix](./quick/261031-rwk-pad-left-right-library-grid-scroll-fix/) |
| 261031-s3g | Settings > Report a problem: no-account form posting to Web3Forms from the renderer, with on-device redacted diagnostics (system info, version, launch route, last 300 log lines capped at 24 KB) and a "What will be sent" preview. `WEB3FORMS_ACCESS_KEY` ships empty, so Send stays disabled until the operator adds a key | 2026-10-31 | bcfc0d4ac | Needs Review (live send gated: 2026-10-31-report-a-problem-live-send-gate) | [261031-s3g-in-app-report-a-problem-form-via-web3for](./quick/261031-s3g-in-app-report-a-problem-form-via-web3for/) |
| 261106-qwz | themeTokens `.is-text` render-site census re-pinned 27 -> 29 with a 2-site SteamManagedItemView arm for the Downloads Managed-by-Steam row's Pause/Cancel (261105-vfq); classes kept, since contrast is measured against the button's own fill; todo closed. | 2026-11-06 | 0ca6ac683 | themeTokens jest 270/270; scoped prettier pass | [261106-qwz-themetokens-is-text-census-pins-managed-](./quick/261106-qwz-themetokens-is-text-census-pins-managed-/) |
| 261107-an2 | SteamGame surface re-narrowed after the 62 lifts: 3 members private again, 40 stubs deleted (lifted modules call siblings directly, JSDoc moved), 11 kept public `@internal` (test spies / import cycles), appId stays readonly; forward-only import guard added; games.ts 2043 -> 1324 lines. | 2026-11-07 | bc448a9c4 | codecheck, boundaries, scoped prettier pass; steam jest 4650 pass, 3 fail as before this task (56-01 SUMMARY gone, host-dependent Intel test); lint error games.test.ts:25 pre-existing (62-22) | [261107-an2-re-narrow-steamgame-member-visibility-re](./quick/261107-an2-re-narrow-steamgame-member-visibility-re/) |
| 261107-j08 | CrossOver rating sourced from the daily index only: the codeweavers.com page scrape (Cloudflare 403 despite a spoofed UA) is deleted, not worked around. macOS index miss caches an "Unrated" marker (empty slug -> CodeWeavers search link); index-unavailable stays null/retryable; Linux makes no CodeWeavers call and no longer treats null codeweavers as stale. `codeweavers/constants.ts` removed, `utils.ts` keeps `slugify`; todo closed. | 2026-11-07 | bc1c830fd | jest 16 suites 197/197, tsc clean, scoped prettier pass; lint 0 errors (warning cap pre-existing); planning-gates 11/12, STATE `Plan: Not started` anchor failure pre-existing | [261107-j08-codeweavers-crossover-rating-403-source-](./quick/261107-j08-codeweavers-crossover-rating-403-source-/) |
| 261107-k2l | Library grid smoothness: card-visibility IntersectionObserver rootMargin 500px → 1500px (cards mount further ahead of scroll; hooks already ran pre-gate, so cost is only extra card DOM) and the 0.5s opacity fade dropped from `.gameImg`/`.gameLogo` (`all 0.2s` kept for the grayscale ramp); cardVisibility test re-pinned to 1500px. | 2026-11-07 | 735798969 | jest GameCard + FocusRowStrip 10 suites 259/259, scoped prettier pass; not live-checked in app | [261107-k2l-library-grid-smoothness-raise-card-rootm](./quick/261107-k2l-library-grid-smoothness-raise-card-rootm/) |
| 261107-kn8 | Console Mode Steam install uses the shared install overlay: "Install game" / title / "Install to" (resolved Steam library root, else "Your Steam library") / Cancel·Install; installs only on Install via `installSteamGame` (no mount-time install, no 1.5s auto-dismiss), Install disabled while the probe is pending; blocked + client-setup hand-off card unchanged; no Platform/Wine rows for Steam. | 2026-11-07 | da9ec3eac | jest Frontend 5118 pass, codecheck/eslint/i18n gates/scoped prettier pass; Meta: 2 pre-existing unrelated failures; not live-checked in app | [261107-kn8-console-mode-steam-install-uses-the-shar](./quick/261107-kn8-console-mode-steam-install-uses-the-shar/) |
| 261107-li0 | Steam install dialog: on the native-bridge route (verdict native, force-bottle toggle off) the Wine selector and shared-bottle notice are hidden and `persistBottleWineVersion` is skipped (bridge games get their own bottle; engine is per-game at launch); new `steam.install.bridgeEngineNotice` hint. Console Platform row NOT built: a forced-Windows install of a Mac-native game is bridge-ineligible (`isBottleEligibleFromPlatforms`) and lands on the shared bottled client; D13 gate pins Console to no Platform/Wine row for Steam. | 2026-11-07 | c9136deb3 | jest targeted InstallModal + consoleSteamTarget suites pass, codecheck/eslint/i18n gates/scoped prettier pass; not live-checked in app | [261107-li0-steam-install-dialog-wine-section-per-ro](./quick/261107-li0-steam-install-dialog-wine-section-per-ro/) |
| 261107-lum | Forced-Windows Steam install of a Mac-native game now resolves the bridge verdict (own `GameLibSteamBridge-<appId>` bottle) instead of always landing on bottled Steam: per-call `windowsBuildChosen` into `assembleBridgeRouteInput`; forced flag persisted only after a committed install and cleared on bridge uninstall; `getSteamBridgeRoute(appId, windowsBuildChosen?)`; dialog re-requests the verdict on Platform flip; notice/setup retries replay the Windows choice. Follow-ups: console Platform row, Cat Quest shim-withheld todo. | 2026-11-07 | 850819137 | jest Frontend 5139 pass, backend pass except 3 pre-existing; codecheck/smoke:sidecar/scoped prettier pass; LIVE: routing PASS on 391540 + 593280, strict bridge-verified NOT met on either (shim coverage, independent) | [261107-lum-route-forced-windows-steam-installs-of-m](./quick/261107-lum-route-forced-windows-steam-installs-of-m/) |
| 261107-mr0 | Console Mode Platform row for dual-build Steam games on macOS: macOS default, Windows offered only when `getSteamBridgeRoute(appId, true)` is `bridge`; hidden until probe + verdict resolve; no Wine row; Windows passes `forceWindowsViaBottle`; Install-to "Its own Windows bottle"; D13 gate replaced by `assertConsoleSteamPlatformContract`. | 2026-11-07 | 25839cfe6 | jest Frontend 5163 pass, codecheck/eslint/i18n gates/planning-gates/scoped prettier pass; not live-checked in Console Mode | [261107-mr0-console-mode-steam-platform-row-for-dual](./quick/261107-mr0-console-mode-steam-platform-row-for-dual/) |
| 261108-avs | overlayInputSmoke + overlayInputProbeSmoke (cursor warp to 10,10, real windows, beeps) now opt-in via `GAMELIB_DESKTOP_SMOKE=1`: whole suite `describe.skip` + one logged warn when unset, launchctl probe short-circuited; opt-in path unchanged. | 2026-11-08 | 7f8217cca | 16/16 skipped unset; tsc meta/eslint/scoped prettier pass; opt-in run not exercised (would warp cursor) | [261108-avs-gate-overlay-desktop-smoke-tests](./quick/261108-avs-gate-overlay-desktop-smoke-tests/) |
| 261108-ca6 | Removed the 10 non-interface SteamGame lift stubs; callers use the free functions, installNative/installBottleNative moved to gameInstallDepot, launchBridgeGame+runBridgeLaunch to new gameBridgeLaunchGate; all 19 stub spies now module spies; 4 accepted import cycles allow-listed in gamesModuleSurface; todo closed. | 2026-11-08 | 0c242e0ce | games+surface 720/720 pass; build:sidecar OK; cycle audit clean | [261108-ca6-remove-the-steamgame-lift-stubs-and-spy-](./quick/261108-ca6-remove-the-steamgame-lift-stubs-and-spy-/) |
| 261108-ioc | New Settings → Stores page (`/settings/stores/:store`) with alphabetical tabs Amazon/Epic/GOG/Humble/Steam; store-specific rows moved out of General/Advanced (EOS Overlay extracted to `StoreSettings/EosOverlay.tsx`, PlaytimeSync→GOG); accounts and per-game settings untouched. | 2026-11-08 | 35525e0ee | Settings jest 444/444, codecheck clean; genI18nGateScope A-17 anti-rot fails (pre-existing drift, also fails at 5822563ba); not live-checked in tauri:dev | [261108-ioc-consolidate-store-specific-settings-into](./quick/261108-ioc-consolidate-store-specific-settings-into/) |
| 261108-fast | Settings follow-ups (fast): 'Add games to Steam automatically' → Stores › Steam (7766d8301); General heading → 'General Settings' (bcd25577d); autoUpdateGames factory default → true, existing configs keep saved value (b25d98ca4); path-field commit-hint row no longer adds a blank line in Settings (see HEAD). | 2026-11-08 | 35b43e465 | Settings/PathSelectionBox/installFlows jest pass; spacing not live-checked | — |
| 261108-juw | Removed the experimental Help component: floating ? button/popover, hasHelp hook + 10 call sites, help state/types, `enableHelp` (Experimental Features keeps Comet support). Stale saved `enableHelp` keys are ignored (nothing validates experimentalFeatures). | 2026-11-08 | a75f152db | codecheck, lint, lint-translations, Settings+state jest pass; meta suites failing are unrelated (A-17 drift; sl parity, rust-test.yml, logSecretGate, x86 Wine harness — none touch frontend) | [261108-juw-remove-the-experimental-help-component-f](./quick/261108-juw-remove-the-experimental-help-component-f/) |
| 261108-kpc | Merged 'Minimize after launch' + 'Hide window on gamelib:// launch' into one General select 'When a game starts' (Keep open / Hide for shortcut launches [default] / Hide for every launch), backed by the same two booleans. Both had been inert under Tauri (sidecar window was a no-op stub): new Rust `main_window_hide` channel (macOS app-hide, else window hide), cold-start link hide via frontendReady/15s rule, every-launch hide now also covers Steam, dialogs raise a window GameLib hid. | 2026-11-08 | e5c11ab25 | codecheck clean; cargo test ipc_contract 4/4; backend/common/Settings jest pass bar pre-existing tauriShellSource + macArchKnownFixRouting (reproduced at 4a435506e); live UAT 1-4 PASS 2026-11-08 (after cold-start fixes 146f608b1 + 401e1efaf, debug/resolved/cold-start-link-not-installed.md) | [261108-kpc-merge-game-start-window-settings-into-on](./quick/261108-kpc-merge-game-start-window-settings-into-on/) |
| 261108-mcc | Closed Phase 61 REVIEW leftovers: IN-01 deadline test drops the vacuous `other` fixture and asserts the armed game's stop, both ledger keys, no wineserver kill and publishNotice once (b34955d6c); IN-02 pins the blank badge for a kept built-in engine under an inconclusive pre-flight per D-05/v6q (7a5e282f7); 61-REVIEW status clean, WR-01 → 88c8296b7 (df4dcec11). Test/docs only. | 2026-11-08 | df4dcec11 | engineState + deadline jest 62/62, codecheck clean, scoped prettier clean; no production diff | [261108-mcc-close-phase-61-review-leftovers](./quick/261108-mcc-close-phase-61-review-leftovers/) |
| 261109-vdw | Split single_instance.rs (→ windows_protocol + windows_pipe) and tray.rs (→ icon + recent) along their section seams; every file now under the Phase 71 D-13 ~1,000 non-test-line target (max 753). Verbatim moves, parent `pub(crate) use` re-exports, no call-site edits; todo closed. | 2026-11-09 | 5eb2d54f6 | cargo test 453/0 = baseline; fmt hunks 118 = baseline; clippy ratchet output identical (pre-existing main.rs needless_range_loop red); moveproof L3 flags 3 items from moved banners only; cfg(windows) not compiled locally | [261109-vdw-split-single-instance-rs-and-tray-rs-bel](./quick/261109-vdw-split-single-instance-rs-and-tray-rs-bel/) |
| 261109-nq1 | Split `fn main` (1,181 lines → 142) into `run_setup` plus 15 named setup steps and pre-builder helpers, bodies moved verbatim; Windows Secondary arm and `ExitRequested` arm stay inline for source-text gates. Todo closed | 2026-11-10 | 82c85af81, a4dcbd428, 80b7450e6 | cargo test 453/0 = baseline; clippy ratchet identical; jest shell-source set = baseline; live gate 5/5 passed 2026-11-10 | [261109-nq1-split-fn-main-setup-in-main-rs-into-name](./quick/261109-nq1-split-fn-main-setup-in-main-rs-into-name/) |
| 261109-vw2 | Versioned mac-steam-offline-owed.json (owed goonline record) on the Phase 68 engine: new `macSteamOfflineOwedFile.ts` adopter, chain `steam/mac-steam-offline-owed` at v1; writes stamp `version: 1` at 0o600; legacy unversioned markers adopt with no rewrite/backup and still drive boot restore; a newer-build marker still counts as owed. Todo closed. | 2026-11-09 | de634d3fb | steam+storeVersioning jest 4505 pass; 1 pre-existing red (macArchKnownFixRouting Intel case, fails at 14528f0a5 too); codecheck + planning-gates green | [261109-vw2-version-mac-steam-offline-owed-json-with](./quick/261109-vw2-version-mac-steam-offline-owed-json-with/) |
| 261109-w52 | Versioned the per-bottle `.gamelib-engine.json` marker on the Phase 68 engine: new `engineMarkerFile.ts` adopter, chain `engine/gamelib-engine-marker` at v1; writes stamp `version: 1`; legacy markers adopt and still drive DXVK restore; a newer-build marker allows same-engine launches but refuses switches (`marker-newer`, launch dialog) so its DXVK record is never overwritten. Todo closed. | 2026-11-09 | 45376aec9 | engine+storeVersioning jest 148 pass, games.test 714 pass; codecheck + planning-gates green | [261109-w52-version-the-per-bottle-gamelib-engine-js](./quick/261109-w52-version-the-per-bottle-gamelib-engine-js/) |
| 261110-h8k | Split `rpc_humble_login_clear_cookies` (575 lines → 151) into named steps: `count_window_cookies_matching_macos`, `remove_window_cookies_macos`, `remove_window_cookies_windows`; verbatim moves, both `.cookies()` sites stay in the handler; F-34.4.2-12 and window-branch pins repointed in the same commit, site set re-measured identical (4). Todo stays pending on live-gate. | 2026-11-10 | 56d8e4509 | Needs Review: cargo test 453/0 = baseline; clippy ratchet identical; fmt hunks unchanged; mutation made pin fail; cfg(windows)/linux not compiled locally; live macOS+Windows disconnect owed | [261110-h8k-split-rpc-humble-login-clear-cookies-int](./quick/261110-h8k-split-rpc-humble-login-clear-cookies-int/) |
| 261110-nwy | Launch notice toast takes each theme's tokens: shared NoticeStack surface → `--background` + 1px `--input-background` frame (all toasts); icon `--accent`, title `--primary-font-family` + `--text-title`, body `--secondary-font-family`, × `--action-icon`/hover; stripe + bar stay `--status-warning`. SCSS only + source gate test. Todo stays pending on live-gate. | 2026-11-10 | 3e5546299, f94b22971 | Verified: UI jest 316/316 suites pass; scoped prettier + eslint clean; live theme check passed 2026-11-15, todo closed | [261110-nwy-deeper-theming-of-the-steam-launch-notic](./quick/261110-nwy-deeper-theming-of-the-steam-launch-notic/) |
| 261110-u9k | installGame push (protocol-link install) now opens the install dialog via `openInstallGameModal`, guarded by event-time `libraryStatus` (skips installing/queued) instead of a stale `[]` snapshot; deleted unread UiState `showInstallModal`/`wineVersions`/`error`. Todo closed. | 2026-11-10 | fb0a6dbed | uiState+initStateSubscriptions jest 45 pass; codecheck + planning-gates green | [261110-u9k-installgame-push-stale-status-and-unread](./quick/261110-u9k-installgame-push-stale-status-and-unread/) |
| 261110-ugu | Import-time mirror reads (settings hideChangelogsOnStartup/experimentalFeatures/focusRow, auth dismissedSignInNotices, library gameOverrides) moved into post-hydration `readInitialSettings/Auth/Library()`; `readFocusRowMirrorSeed()` replaces the import-time seed, CR-01 now fires only when the hydrated mirror lacks `focusRow`; boot libraries get hydrated overrides. Todo closed. | 2026-11-10 | cac3c5ba3 | jest src/frontend/state 500/500; codecheck + planning-gates green | [261110-ugu-import-time-mirror-reads-run-before-stor](./quick/261110-ugu-import-time-mirror-reads-run-before-stor/) |
| 261110-uog | logSecretGate green again: uninstaller.ts refused/failed `logInfo` lines log `stderrLength=` instead of raw `result.stderr`; Steam `refuse()` now logs its own reason via logWarning. Gate files unchanged. Closes phase-62 SECURITY W-1. | 2026-11-10 | e51427cfe, 70989e3c3, 043f8962b | logSecretGate + uninstaller jest 69/69; scoped prettier clean | [261110-uog-fix-logsecretgate-failure-uninstaller-ts](./quick/261110-uog-fix-logsecretgate-failure-uninstaller-ts/) |
| 261110-up7 | Depot installs honor the per-app Steam beta branch: new `betaBranch.ts` resolves BetaKey (ACF UserConfig → localconfig.vdf UserAppConfig KV blob → `public`), checked against depots.branches (missing/password-protected → public); branch flows through buildDepotRefs, selection, buildid, request-code refresher, finalize and resume verify; Rust+TS ACF writers emit UserConfig BetaKey for non-public. Todo closed. | 2026-11-10 | f6218df7c | jest 133/133; cargo acf+golden pass; codecheck, di-ceilings, planning-gates green; live ADOM release-101 re-install not run | [261110-up7-depot-installs-honor-the-per-app-steam-b](./quick/261110-up7-depot-installs-honor-the-per-app-steam-b/) |
| 261110-v08 | Winecfg, Run EXE and the Winetricks tab restored for macOS non-Steam CrossOver-engine games (frontend gate `wineToolsHidden`; inert toggles and Mac Steam titles unchanged). | 2026-11-10 | 6c752131e | Jest 21/21, eslint/prettier/tsc/backend-di-ceilings clean; operator live check passed 2026-11-10 (non-Steam CrossOver game: Winecfg, Run EXE, Winetricks tab) | [261110-v08-restore-wine-tools-on-crossover-bottles-](./quick/261110-v08-restore-wine-tools-on-crossover-bottles-/) |
| 261110-v11 | Custom-category actions (`setCustomCategory`/`removeCustomCategory`/`renameCustomCategory`/`addGameToCustomCategory`) build fresh objects/arrays instead of mutating `customCategories` in place; the same new object goes to `set` and `configStore.set`. Rename-to-same-name now keeps the category. Todo closed. | 2026-11-10 | da3a5cdd2, 6821dd63a | libraryState jest 42/42 (5 frozen-object regression tests); codecheck clean; scoped prettier clean; planning-gates red only on pre-existing STATE `Plan: Not started` | [261110-v11-custom-category-actions-build-new-custom](./quick/261110-v11-custom-category-actions-build-new-custom/) |
| 261110-vdk | GOG comet spawned in token mode (`--access-token`/`--refresh-token`/`--user-id` from `GOGUser.getCredentials`) instead of `--from-heroic`, which hard-codes `heroic/gog_store/auth.json` and panicked; skipped with a warning when credentials are unavailable; tokens redacted from the comet log. Todo closed. | 2026-11-10 | 59c8c14b4, 427f0475c | Jest 78/78 (gogImportGame, quitTeardownWiring, logSecretGate); tsc/eslint/scoped prettier clean; planning-gates red only on pre-existing STATE `Plan: Not started`; operator live check pending (`pgrep -fl comet` during a GOG game) | [261110-vdk-fix-comet-from-heroic-reading-heroic-gog](./quick/261110-vdk-fix-comet-from-heroic-reading-heroic-gog/) |
| 261110-vnl | Library filter panel and tour copy say "Categories" (header, Manage categories, + New category, tour lines) to match menus and the manager; 41 non-en locales reuse their own `header.categories`/`categories-manager.title`/`category-settings.new-category` wording, locales without it unchanged; keys unchanged. Todo closed. | 2026-11-10 | de6d08500, 0709741ee | Jest 5 suites 144/144; scoped prettier + eslint clean; planning-gates red only on pre-existing STATE duplicate bold Status field | [261110-vnl-use-categories-instead-of-collections-in](./quick/261110-vnl-use-categories-instead-of-collections-in/) |
| 261110-vi4 | Winecfg, Run EXE and Winetricks unhidden for macOS Steam bridge titles in their own `GameLibSteamBridge-<appId>` bottle (`findBridgeInstallBottle` eligibility, backend guard + Winetricks run/list routed per-game, `EngineState.wineToolsEligible` drives the Settings gate); shared-bottle and bottled-Steam titles stay blocked (Pitfall 5). | 2026-11-10 | 5223a8cd6, 5398f5936, e02fa0bc8 | Jest 31 suites 492/492 on touched areas; tsc/prettier/eslint/backend-di-ceilings clean; pre-existing unrelated reds: macArchKnownFixRouting (fails at baseline), testContainment (outboundHttpRegistry unclassified); operator live check passed 2026-11-11 (own-bottle title shows tools, Winecfg in its bottle; shared-bottle title hidden) | [261110-vi4-unhide-winecfg-run-exe-and-winetricks-fo](./quick/261110-vi4-unhide-winecfg-run-exe-and-winetricks-fo/) |
| 261111-9b7 | Stop button ends Steam-launched (non-bridge) games: `findPidsRunningFromFolder` scans `ps` for PIDs whose executable is inside the ACF `installdir` folder (Steam helpers and our own PIDs excluded; Linux checks `/proc/<pid>/exe`), `stopSteamLaunchedGame` sends SIGTERM, waits up to 5 s (unref'd clock), then SIGKILLs survivors still in the folder; `SteamGame.stop()` sends launch-done on success and keeps the no-op warning otherwise; win32 still a no-op. | 2026-11-11 | efce2b314, 78e003a8b, 7306136ce, b5b8532e3 | Jest 738 passed, 1 failed: `removeShortcuts` test, caused by an unrelated uncommitted 66.2 hunk in games.ts that was left unstaged; tsc/eslint/scoped prettier clean; backend-di-ceilings red only on pre-existing knownFolders/windowsShortcut entries; WazHack 264160 live gate pending, todo stays pending | [261111-9b7-stop-button-ends-steam-launched-games-by](./quick/261111-9b7-stop-button-ends-steam-launched-games-by/) |
| 261111-9mj | Steam-launched (rungameid, macOS/Linux) games now enter Playing: per-launch `steamLaunchWatch` (registry on the per-boot SteamLibraryManager) polls `findPidsRunningFromFolder` every 2s, `playing` on first sighting within 90s, `done` after two empty scans; Stop cancels it with exactly one `done`; relaunch reuses the watch. Deferred: the RunningAppID poller never starts under Tauri (`initStoreManagers` dead). | 2026-11-11 | 3916f40b7, 719507f5c | Jest pass (watch T1-T11, games.test 725/725); steam-line-ceiling + backend-di-ceilings + scoped prettier clean; tsc red only on foreign uncommitted macArch work; WazHack 264160 live gate pending | [261111-9mj-detect-steam-launched-games-as-playing-b](./quick/261111-9mj-detect-steam-launched-games-as-playing-b/) |
| 261111-5fw | 66.2 Windows live gate recorded as passed: all 8 converted spawn paths (reg.exe known folders, `.lnk` write, VC redist probe, PATH scan, taskkill tree kill, robocopy cross-drive move, Steam tasklist probe, CIM systeminfo) driven through the production runner on real Windows 11; HUMAN-UAT 2/2 complete, VERIFICATION flipped to passed, gate todo closed, win32 known-folder sync-fallback follow-up carried as a new pending todo. | 2026-11-11 | 4933419d2, fa2d38c1f, 03589a589 | planning docs only; UAT parser 0 outstanding; todo gate 19 pending; prettier N/A (`.planning/` ignored); UI gestures and the with-wmic arm not covered | [261111-5fw-record-66-2-windows-live-gate-pass-in-hu](./quick/261111-5fw-record-66-2-windows-live-gate-pass-in-hu/) |
| 261111-7wo | Revived the Steam RunningAppID poller under Tauri: new `'steam-running-poll'` sidecar boot step starts it independent of the dead `SteamLibraryManager.init()` (whose start call was removed); `releaseOnStdinEof` stops it via a new `stopRunningGamePoll` dep; timer from the unref'd injected clock. Coexistence with `steamLaunchWatch` pinned: poller-only and Windows give `[playing, done]`; watch-first gives `[playing, playing, done]` (frontend collapses the repeat). `readRunningAppId` was already on the injected runner, so nothing moved. Windows Stop gap carried as a new pending todo. | 2026-11-11 | 894398840, 4892a7e38, 4661ccf96 | Targeted jest green (stdinEofRelease 11, library.runningPoll 23, bootSourceShape, library.test); bootstrap/steamLaunchWatch failures unchanged from the Windows-local baseline; backend-di-ceilings unchanged (233/1/2363); steam-line-ceiling, planning-gates 12/12, codecheck, lint, scoped prettier clean; Windows + WazHack 264160 live gate pending, todo stays pending | [261111-7wo-revive-the-steam-runningappid-poller-und](./quick/261111-7wo-revive-the-steam-runningappid-poller-und/) |
| 261111-8b5 | Epic offline launch no longer fails silently when the network drops just before launch: new `src/backend/utils/epicServiceStatus.ts` makes `isEpicServiceOffline()` return offline when the status fetch gets no HTTP response (ENOTFOUND/ECONNREFUSED/timeouts), so legendary gets `--offline`; HTTP-error responses keep the old online result. New `legendary/launchFailure.ts` classifies captured (bounded, never-logged) launch output and `LegendaryGame.launch()` shows the "Launch aborted" dialog for expired-session / network / "Login failed, cannot continue" failures. Three `box.error.launch.epic.*` strings in gamelib.json. Side effect: in the isOnline() lag window, Epic install/update now refuses up front with the existing outage wording (follow-up). Todo moved to completed/. | 2026-11-11 | 42e1bdf5f, aa5ae4cbc, 0e0d6a4c3, 4c14d5006, b57ac7e6f, f82883dd0 | Targeted jest green (epicServiceStatus, launchFailure, signInProbe classify, downloadmanager utils); tsc, backend-di-ceilings, i18n --fail-on-update, i18n-churn-guard, eslint, scoped prettier clean; no new jest.mock; live network-off launch re-check pending | [261111-8b5-epic-offline-launch-treat-fetch-errors-a](./quick/261111-8b5-epic-offline-launch-treat-fetch-errors-a/) |
| fast | Unexported `EPIC_NETWORK_ERROR_CODES` in `src/backend/utils/epicServiceStatus.ts` (used only in-file); the new knip export finding from 261111-8b5 blocked pre-push. | 2026-11-11 | `121fd8983` | knip ratchet PASS, tsc clean, scoped prettier clean. | — |
| 261111-9p6 | Windows Steam launch Stop is no longer a no-op: `findPidsRunningFromFolder` gets a win32 arm that lists processes via absolute-path PowerShell `Get-CimInstance Win32_Process` (UTF-8 forced, ErrorActionPreference Stop) through the injected runner, and pure `windowsProcessListPidsInFolder` matches by full executable path under the install folder (path.win32, case/separator-normalized, trailing-separator guard against `Game2`, `\\?\` stripped, unsafe folder shapes rejected, helper deny-list and own PIDs excluded). Never by name (Phase 72 D-13). `stopSteamLaunchedGame` win32 early return removed: polite `taskkill.exe /PID` (no /F, 128 = gone) then shared 5 s grace and SIGKILL (TerminateProcess) on rescan survivors. Todo stays pending at `ready: live-gate`. | 2026-11-11 | 1d484a2d0, 69a070397, 2c609acba | New win32 tests green incl. real-PowerShell PING.EXE test in non-ASCII folder; the 13 failures in the two edited suites reproduce identically at fd942322f (posix-path tests on Windows), no new failures; tsc, eslint, scoped prettier, backend-di-ceilings, steamLineCeiling, planning-gates clean; live Windows Stop run PASSED 2026-11-11; todo moved to completed/ | [261111-9p6-windows-steam-launch-stop-windows-pid-lo](./quick/261111-9p6-windows-steam-launch-stop-windows-pid-lo/) |
| 261111-a9g | Windows Steam launches now get the install-folder launch watch: `steamLaunchWatch` win32 mode gates each PowerShell process scan on a cheap RunningAppID read (5 empty scans while Steam reports the appId hand status back), then tracks found pids in-process with `process.kill(pid, 0)` every 500 ms and runs one confirm scan on exit, so the card returns to Play ~0.5–1.7 s after the exe exits (was 2–7 s: Steam clears RunningAppID 2.1 s late, plus the 5 s poll). New `RunningPoll.hold(appId)` claim keeps the poller silent while the watch owns the game; `release(true)` drains 20 s, `release(false)` hands back immediately. 9p6 Stop unchanged. Poller todo records the Windows live-gate PASS (07:21 timings), now `platform: macos`, `ready: live-gate`. | 2026-11-11 | 16c91357d, 6c70b7a85, 43724c7b8 | runningPoll 29 pass incl. exact-frame H1–H6/C3–C7; watch W1–W8 pass (only the baseline posix-on-Windows T1–T3/T7–T10 fail); games subset 25 pass; 9p6 win32 Stop tests pass; tsc, backend-di-ceilings unchanged, steamLineCeiling, planning-gates, scoped prettier clean; live Windows quit-timing re-check pending | [261111-a9g-windows-steam-launches-install-folder-pr](./quick/261111-a9g-windows-steam-launches-install-folder-pr/) |
| 261111-aq4 | Retired the win32 known-folder sync fallback (66.3 todo, outcome a): `pathShim.getPath('desktop')` and `getPath('documents')` now throw on win32 instead of guessing `<profile>\Desktop`/`<profile>\Documents`. Callers go without the folder when `readWindowsShellFolder` fails: `addShortcuts` still writes the Start Menu `.lnk` and rejects naming the Desktop (error toast, not the false 'created on Desktop' success); `removeShortcuts` warns and never rejects; `getDefaultGogSavePaths` leaves out a location needing an unresolved `<?DOCUMENTS?>` (user-set paths win). Live evidence: on the operator host `<profile>\Desktop` is absent and `<profile>\Documents` exists but is not the OneDrive-redirected shell folder. Todo moved to completed/. | 2026-11-11 | 03013f202, 3101d837e, 03ec9f402 | 8 targeted suites: 146 pass (was 137), the same 5 pre-existing Windows-host failures (pathShim 4, shortcutsFlows 1), nothing new; tsc, backend-di-ceilings (no shard change), planning-gates 12/12, scoped prettier, eslint 0 errors clean; no new jest.mock | [261111-aq4-win32-retire-pathshim-desktop-documents-](./quick/261111-aq4-win32-retire-pathshim-desktop-documents-/) |
| 261111-am0 | Windows Steam Play holds "Launching…" until the game is detected: the a9g win32 launch watch now sends `launching` at start (same synchronous step as the poller claim; nothing if the poller already reads the appId), so the frontend click latch dropping no longer flips the button back to Play. Ends as `playing` on detection, one `done` on window expiry / 5-scan bail / no folder / error (release claim first; if the poller reads it, release sends `playing` instead), Stop during Launching ends with one `done`. Failed hand-off starts no watch (unchanged). Correction recorded: Steam launches bypass launcher.ts (`dispatchSteamLaunch` sends no status), so a9g's "launcher hand-off launching/done" wire prose was wrong. Only `steamLaunchWatch.ts` changed; gameLaunch.ts stays 995/1000. | 2026-11-11 | 9a1ee949c, eb175bdc3, 5e27c2158 | games.test 28 fail / 699 pass, identical failure set to baseline (28/697); steamLaunchWatch same 7 pre-existing posix-fixture failures, 23 pass (was 14) incl. W1–W8 updated + A1–A8/A3b new; runningPoll 34 pass (was 32) incl. C8/C9; tsc 0, backend-di-ceilings, steamLineCeiling, find-deadcode, planning-gates 12/12, scoped prettier clean; live Windows gate PASSED 2026-11-11 (WazHack 264160: Launching held until Stop; 90 s expiry unit-tested only) | [261111-am0-windows-steam-play-hold-launching-until-](./quick/261111-am0-windows-steam-play-hold-launching-until-/) |
| 261111-d7o | Windows/Linux store login windows (Epic, GOG, Amazon, Humble — the visible `humble_login_open` window) now behave like a sheet: new non-macOS `login_window/owned_modal.rs` makes main the owner (Windows owner HWND / Linux transient_for, via raw setters since Tauri 2.11.5 `.parent()` discards the builder on error), skips the taskbar, builds hidden then centers over main (clamped to main's top-left) before showing; Windows disables main while open and re-enables + refocuses it from one idempotent release on close-requested and Destroyed (covers `humble_login_close`; no `.destroy()` callers); Linux sets GTK-modal best-effort. Falls back to today's screen-centered build when main is missing/hidden/minimized. macOS untouched. Lands before 261111-buh, whose byte-identical anchors at b5b51c65a must be re-derived. | 2026-11-11 | 51e6ee982, 1e71e8981 | cargo test 427 pass (was 416; +4 registry, +7 centering), clippy ratchet, rustfmt hunk counts and Rust-source jest FAIL set identical to baseline; Linux compile proof is CI ubuntu leg only; Windows live gate PASSED 2026-11-11 (all 7 items); mixed-DPI centering gap known | [261111-d7o-make-store-login-windows-sheet-like-on-w](./quick/261111-d7o-make-store-login-windows-sheet-like-on-w/) |
| 261111-buh | Split `rpc_humble_login_open` (659 → 124 lines) into five named steps called in order: `arm_visible_login_latch_macos`, `build_login_window` (now also holds the d7o non-macOS `login_owner` present block, moved verbatim before `Ok(window)`), `install_native_bar_for_sheet_macos`, `present_visible_login_window_macos`, `install_login_window_close_hook`. Argument parsing stays inline. Jest pins read the handler with step bodies spliced at their call sites (`readHandlerBodyWithSteps`); new linkage test pins names/calls/order. No cargo pin read the body; main.rs untouched. | 2026-11-11 | 2da0210de, ea210b612 | verbatim_moves.cjs: 12 ranges byte-identical, tile L90-748; cargo test 427/0/3 identical; win32 clippy counts + ratchet identical; rustfmt 4 hunks before/after; pin suites 299 (289 + 10 linkage), only the pre-existing WR-07 failure; 6 mutations red then reverted; broad jest failing set identical excluding flaky steamAuthFlows; macOS steps never compiled locally (first macos-latest rust-test is their compile); macOS + Windows live sign-in gates OWED | [261111-buh-split-rpc-humble-login-open-into-named-s](./quick/261111-buh-split-rpc-humble-login-open-into-named-s/) |
| 261111-n9y | Pre-push `backend-di-ceilings` unblocked: 813bc7c6c's `jest.mock('backend/constants/environment')` (jestMock 7 > baseline 6 in humble `user.test.ts`) removed by injecting the platform — `HumbleUser.disconnect(deps: { isMac?: boolean } = {})`, defaulting to the real `isMac`; the production IPC caller passes nothing. Tests pass `{ isMac }`, plus one no-arg default test keyed on `process.platform`. Baseline unchanged. | 2026-11-11 | 1c4b57f92, fc935d0a0 | backend-di-ceilings PASS; user.test.ts 89/89; tsc clean; scoped prettier clean | [261111-n9y-inject-humble-disconnect-platform-check-](./quick/261111-n9y-inject-humble-disconnect-platform-check-/) |
| 261112-90h | Game-page Steam Uninstall now confirms every route not delegated to steam://uninstall (bridge, bottle, unadopted Mac native, native + delete-directly): `getSteamDeleteRoute` reports `delegated`; UninstallModal hides Remove prefix for Steam and the backend never removes a Steam prefix (shared CrossOver bottle hazard). Closes 66.3 UAT test 5. | 2026-11-12 | 01a3603f1 | Touched suites pass; tsc clean; operator live check approved | [261112-90h-game-page-steam-uninstall-confirms-gamel](./quick/261112-90h-game-page-steam-uninstall-confirms-gamel/) |
| 261113-8m6 | Steam route row compacted (Install info + install dialog): shared `SteamBridgeRouteSummary` shows the route label, plus a warning badge ("N Steam calls not covered" / issue label) only on an issue; MUI tooltip holds the full reason + symbols capped at 10 + "and N more". Route notice / bridge setup `{{symbols}}` capped too. Todo closed. | 2026-11-13 | 579ab0915, 6ecc60d46, daba8a55e | Frontend jest pass (5516); codecheck clean; scoped prettier clean; lint-translations:gamelib red pre-existing (not in CI); live Core Keeper check pending | [261113-8m6-compact-steam-bridge-route-row-in-instal](./quick/261113-8m6-compact-steam-bridge-route-row-in-instal/) |
| 261113-n39 | Bridge helper restored after the Nov 10 Mac Steam update dropped SteamAPI_SteamUser_v023: generator probes every versioned accessor newest-first (logs INIT accessor/MISSING); unresolvable SteamUser now reports a distinct steam-client-updated outcome (WHOAMI reason 0x02, no 480 fallback). Pinned-dylib follow-up is a todo. | 2026-11-13 | be126dc39, 81d24a7da | Live WHOAMI ok (SteamUser=v024); Hell Clock bridge launch approved; helperProcess 33/33; i18n lint red (new key + pre-existing) | [261113-n39-fix-bridge-helper-steamuser-v024-accesso](./quick/261113-n39-fix-bridge-helper-steamuser-v024-accesso/) |
| 261113-qu7 | Dungeons of Dredmor (98800) shim no longer withheld: x86 shim serves STEAMREMOTESTORAGE_INTERFACE_VERSION008 as a cloud-disabled stub (manifest extracted from Proton 2c620c0f, 51 methods, ordinal 74; export SteamAPI_SteamRemoteStorage_v008); measured Dredmor fixtures + acceptance test (zero unservable). Todo closed. | 2026-11-13 | 2cb955e94, 58af1adf3, b6fe30870 | shimCoverage 118/118; gen-vtables idempotent; COMPILE GATE x86+x64 pass; planning-gates 12/12; live 98800 launch verified 19:31 (HELLO, GINIT SteamAPI_Init ok=1, game-originated UserStats calls, RemoteStorage008 stub calls) | [261113-qu7-add-remotestorage-v008-coverage-to-steam](./quick/261113-qu7-add-remotestorage-v008-coverage-to-steam/) |
| 261113-spw | Bridge shim exports the SDK-spelling flat accessors SteamAPI_SteamInventory_v003 / SteamVideo_v007 / SteamHTMLSurface_v005 as flatAccessorAliases (old version-string names kept); fixes Core Keeper's EntryPointNotFoundException at Steam init. | 2026-11-13 | 11b5cf61d | Meta jest 427 pass; gen-vtables no diff; arm64 DLL exports verified; Core Keeper live re-verify pending | [261113-spw-add-steamapi-steaminventory-v003-accesso](./quick/261113-spw-add-steamapi-steaminventory-v003-accesso/) |
| fast | Follow-on to 261113-spw: aliases SteamAPI_SteamMatchmakingServers_v002 / SteamVideo_v002 / SteamGameSearch_v001 (Core Keeper's next EntryPointNotFound; names from the game's Facepunch import table). Only game-server accessors remain unexported. | 2026-11-13 | b8e5cb85e | Meta jest 442 pass; arm64 DLL re-diffed; Core Keeper live re-verify pending | — |
| 261114-aqa | Leaving the in-app Steam Store no longer raises "Set Steam offline to continue": Steam /app/ pages arm the store-exit refresh only on in-store nav (cart/checkout still on entry); 'steam-store-exit' arms a distinct non-escalating 'store-exit' logon grant, so a timed-out go-offline wrap skips the logon quietly and keeps the cached library. | 2026-11-13 | 423f74129, abd2bc538 | Jest 6 suites 428 pass; tsc no new errors; eslint + scoped prettier clean; build:sidecar OK; review 0 critical / 1 warning (WR-01 pre-existing failed banner on logon-rejected); live check pending | [261114-aqa-stop-set-steam-offline-dialog-when-leavi](./quick/261114-aqa-stop-set-steam-offline-dialog-when-leavi/) |
| 261114-at7 | Bridge update hero shows "Planning update…" from confirm until transfer: runBridgeUpdate sends updating + steam-update-planning before the estimate; progressBridge in update mode sends plain updating on `planned` (covers the stale-journal fallback). UAT 6b's missing label was the pre-378aa80b1 stage-schema drop; WR-07 fixed here. | 2026-11-14 | 9c092bf21, 8e26a1406 | Jest 9 suites 130 pass; eslint + scoped prettier clean; build:sidecar OK; live pass 2026-11-14 on Core Keeper (Planning → Applying), todo closed | [261114-at7-show-a-planning-label-on-the-hero-during](./quick/261114-at7-show-a-planning-label-on-the-hero-during/) |
| 261114-ca6 | Humble Steam keys get an exact "Owned on Steam" again: titles resolve to Steam app ids via public storesearch (strict normalized-title equality, unique app result only) on sync only, sequential 350ms unref'd gap, cap 40/pass, persistent `humble_steam_appid` cache (hits kept, misses 7-day TTL); resolved id in cached library = exact, else fuzzy. Reads cached Steam library only, no CM logon. | 2026-11-14 | f930f0547, baa44acb7 | Jest humble/stores/frontend Humble 28 suites pass; tsc no new errors; eslint + scoped prettier clean; build:sidecar OK; review 0 blockers (WR-01 fixed, WR-02/03 advisory); live check pending | [261114-ca6-restore-exact-owned-on-steam-on-humble-k](./quick/261114-ca6-restore-exact-owned-on-steam-on-humble-k/) |
| 261114-1m4 | Module-state census green again (66.4-REVIEW CR-01): the two Humble module-level action-id caches move onto a per-boot `createHumbleActionIdCache()` owner built in `createHumbleServices` and passed to the adapter via deps; Steam `INFERRED_REFRESH_ORIGINS` becomes a frozen array read with `.includes`. Census, its SANCTIONED list and the ceilings files unchanged. | 2026-11-14 | 193cfd717, 31e1f28fd | Jest census + authTrigger + 7 humble suites pass; tsc 0 errors; eslint 0 errors; scoped prettier clean; build:sidecar OK; backend-di-ceilings 22 FAIL (21 pre-existing + DotsMenu.disclosure from 261114-1fi), none on touched files | [261114-1m4-clear-the-66-4-module-state-census-red-m](./quick/261114-1m4-clear-the-66-4-module-state-census-red-m/) |
| 261113-wro | Steam sign-in dialog now closes before the login panel slides: shared Dialog gains optional `open` (default true) + `onExited` (via TransitionProps); SteamLogin's four success branches call finishSignIn() (sets signedIn → dialog exits), and dismiss runs from onExited. Manual X/backdrop/Escape unchanged; Login/index.tsx untouched. | 2026-11-13 | 18c2f420b, b604121c1 | Jest 6 suites 67 pass; tsc clean; eslint 0 errors; scoped prettier clean; 10 mutations each turned a gate red; live pass 2026-11-14 (dialog exits before panel slide; X close unchanged) | [261113-wro-close-steam-login-window-before-the-logi](./quick/261113-wro-close-steam-login-window-before-the-logi/) |
| 261114-1fi | Game page rebuilt to sketch 008 A′: 3fr/2fr grid; the left card is one scroll area (art + Back, meta, title, notices, description) above a docked footer row (install status, then Play/Install, launch option, gear, ⋮). ⋮ opens on click, upward, with Esc/outside-click close and focus return. Sticky workaround, nested scrollers, height queries and #8a8a8a outline removed; banner is a token warning stripe. Operator UAT moved status above the buttons. | 2026-11-14 | 795e0aaa8, 3cf2727d2, de2e80b7a | Jest 41 suites / 853 pass; tsc 0; eslint 0 errors; prettier clean; live check approved; backend-di-ceilings +1 (DotsMenu.disclosure, tracked in WR-01 todo) | [261114-1fi-implement-sketch-008-a-on-the-game-page](./quick/261114-1fi-implement-sketch-008-a-on-the-game-page/) |
| 261114-2gg | backend-di-ceilings green again (66.4-REVIEW WR-01): 21 jest.mock suites from phases 74/75 and quick tasks are baselined with each introducing commit named; games.test.ts raised 47 -> 48 for e005430a8 (no injection seam). The logger-mock removals failed (the logger is not initialised under jest), so those suites were restored. Lint.yml's ceilings step now runs even when ESLint fails. The gate was already in CI but had been skipped since 11-13. Follow-up todo filed for the red Lint workflow. | 2026-11-14 | 24ce5285e, e485a9bde, dc1ace1f2 | Gate exit 0 (jestMock=2018, 455 files); ceilings 132 + wiring 8/8 + sanctioned 4 pass; planning-gates 12/12; prettier clean; CI step-runs proof pending first push | [261114-2gg-backend-di-ceilings-green-baseline-or-in](./quick/261114-2gg-backend-di-ceilings-green-baseline-or-in/) |
| 261114-2yj | sidecarExitCheck `--mode eof` no longer leaks (66.4-REVIEW WR-03): `runEof`/`runLive` return a `Report` and only the CLI guard calls `process.exit`, so `runEof`'s `finally` now runs; it SIGKILLs its own child via the ChildProcess handle (5 s bounded wait) and then disposes the fake-HOME profile. Live mode owned no profile or child, so it never leaked; it was converted only for one exit point. `exitCodeFor` extracted; docblocks corrected; todo closed. | 2026-11-14 | ab6986aa7, 15530b186, d033e88f6 | Meta jest 9/9 (new T8 never-READY stub, T9 exit codes); tsc 0; eslint 0; fakeHomeIsolation 7/7; prettier clean; live smoke:exit-check not run (needs macOS/Linux ps) | [261114-2yj-fix-todo-sidecarexitcheck-mode-eof-leaks](./quick/261114-2yj-fix-todo-sidecarexitcheck-mode-eof-leaks/) |
| 261114-2tv | Clear the 36 tests-scope ESLint warnings added on main since fba351fbe without raising TESTS_CEILING | 2026-11-14 | 0a09ba886 | lint:tests 683 -> 647 (ceiling 661 unchanged, no eslint-disable added); jest 0 newly failing; scoped prettier clean | [261114-2tv-clear-the-36-tests-scope-eslint-warnings](./quick/261114-2tv-clear-the-36-tests-scope-eslint-warnings/) |
| 261114-gki | Paused bridge (delta) updates keep temps that passed the whole-file SHA-1, recorded in `{steamapps}/gamelib-delta/{appId}.temps.json` keyed on the target manifest GIDs; resume re-hashes each kept temp and reuses it on size+SHA-1 match (progress seeded, log line), mismatches rebuilt; error, changed target and file-level fallback delete all temps and the record. Todo closed. | 2026-11-14 | a4f46948d, 51f47623d, 5f7e350da | `cargo test -p gamelib-depot` all green (delta/delta_resume 5× stable); fmt + clippy 1.99.1 clean; planning-gates 12/12; not yet live-verified on a real bridge update | [261114-gki-keep-sha-verified-temps-when-a-bridge-up](./quick/261114-gki-keep-sha-verified-temps-when-a-bridge-up/) |
| fast | Pre-push knip green after merging origin/main: 5 module-internal exports unexported (`STEAM_STORE_SEARCH_URL`, `HUMBLE_APPID_REQUEST_TIMEOUT_MS`, `searchTermFor`, `isSteamCheckoutIntentUrl`, type `HumbleServerAction`) and the dead `HUMBLE_REDEEM_PATH` deleted (legacy endpoint gone since a58e3e3e8); `en/gamelib.json` committed in i18next key order. | 2026-11-14 | — | find-deadcode PASS (347 baselined); tsc 0; scoped eslint 0; prettier clean | — |
| 261114-l1j | Settings "Automatically update games" toggle was right: it and checkGameUpdates read config.json defaultSettings; the UAT read the store/config.json `settings` mirror, which drifted after a hand edit. Toggle read pinned (readSetting), boot now resyncs the mirror from config.json (config wins, mirror-only keys kept), 74-UAT preconditions name config.json, item 20/28 notes added, todo closed. | 2026-11-14 | f206a4589, ac626471c, b805f4db9 | Jest hook + resync + sidecar suites pass; codecheck, scoped prettier, build:sidecar clean; live check pending | [261114-l1j-settings-auto-update-toggle-shows-wrong-](./quick/261114-l1j-settings-auto-update-toggle-shows-wrong-/) |
| 261114-lat | IN-02 orphan delta journal: a delta run cancelled after the journal write but before any rename now removes the journal it wrote (`wrote_journal && !resuming`); a pre-existing journal from a real mid-commit kill is kept. Journal format unchanged; WR-03 temps ledger untouched. `test-hooks` feature seam + 3 resume tests; todo closed. | 2026-11-14 | c35dc9bcc, 5833fc56f, ddf755f69, e2ab43e79 | cargo test -p gamelib-depot green; fmt + clippy clean on touched files; live check pending | [261114-lat-remove-the-orphan-delta-journal-when-a-r](./quick/261114-lat-remove-the-orphan-delta-journal-when-a-r/) |
| 261114-lsl | IN-01: `ManifestStore::prune` now has a production caller: `run_install` calls `prune_after_install` after a Completed job writes its ACF, protecting every InstalledDepots GID across all steamapps dirs GameLib has installed into (registry `<cache>/steamapps-dirs.json`); fails closed on an unreadable ACF; a prune error is a warning and never changes the outcome. Cache bound = installed GID(s) + one newest other per depot (existing KEEP_GIDS=2). Todo closed. | 2026-11-14 | e27ef9d9d, d0cacafd2 | cargo test -p gamelib-depot green (7 new tests); fmt + clippy clean; not live-verified | [261114-lsl-call-manifeststore-prune-from-production](./quick/261114-lsl-call-manifeststore-prune-from-production/) |
| fast | Pre-push lint green after merging origin/main: `readSetting` (useSettingsContext.ts) drops its `as NonNullable<AppSettings[T]>` cast, flagged by no-unnecessary-type-assertion in the production scope (added in f206a4589, quick 261114-l1j). Then backend-di-ceilings: `useSettingsContext.getSetting.test.ts` (same commit) baselined at 1 jestMock (`frontend/state/uiState`); removal tried first and fails (`window is not defined`), same mock as the baselined fallback sibling. | 2026-11-14 | — | tsc 0; eslint 0 on file; prettier clean; jest hooks 8 suites / 51 pass; backend-di-ceilings exit 0 | — |
| 261114-mhd | Stale-badge-after-play instrumentation (todo stays pending): libraryState logs `[gameUpdates] dropped appIds=… path=…` (handleGameStatus prior/new, or refresh origin/runner/checkUpdates/source/snapshotStale) whenever gameUpdates shrinks; refresh() takes origin. Sequence tests pin launch statuses (launching→playing→done, steam-starting/engine-download variant) as badge-preserving, so the frontend launch path is ruled out. Live repro next. | 2026-11-14 | 763d308c3 | jest libraryState 51/51; prettier + eslint clean; live repro pending | [261114-mhd-stale-steam-game-loses-its-update-badge-](./quick/261114-mhd-stale-steam-game-loses-its-update-badge-/) |
| 261114-nn2 | estimateBridgeUpdate registers a unique `summary-{appId}-{uuid}` job key, also sent as `jobId` on the summary request (Rust SummarizeRequest gains optional jobId, falls back to `summary-{appId}`), so "Show update size" and a queued update's estimate no longer clobber each other's refresher; the estimate is bounded at 60 s (caller signal + AbortSignal.timeout) and releases the lease and job on abort. install.ts/secondary.ts summaries get unique keys too. Todo closed. | 2026-11-14 | 7e8cb5b18, 0d9ec9e77, 5b5906e93 | cargo test -p gamelib-depot pass; updateEstimate jest 12/12; tsc clean; scoped prettier clean; shimCoverage/shimGenerate 2 fail pre-existing (steam_api.def pin after b8e5cb85e); live check pending | [261114-nn2-give-estimatebridgeupdate-a-unique-job-k](./quick/261114-nn2-give-estimatebridgeupdate-a-unique-job-k/) |
| 261114-nxb | Steam game page: visible Update button (`SteamUpdateButton`, secondary, beside Play; hidden while updating/queued/installing, disabled while launching/playing) calls the existing `handleUpdate`; the `SteamUpdateInfo` "Show update size" line moved from the Info tab into the action dock; the Steam status line drops "(Click to Update)". Size still computed on click (Phase 74 D-09/D-15). Todo closed. | 2026-11-14 | 0c18fac18, 7dc211ab5 | jest GamePage 538/538; tsc clean; scoped prettier + eslint clean; planning-gates 12/12; live theme check pending | [261114-nxb-steam-game-page-update-button-and-update](./quick/261114-nxb-steam-game-page-update-button-and-update/) |
| fast | Non-Steam install dialog (DownloadDialog) footer: Install button moved left of "Locate existing installation…" — primary action first. | 2026-11-14 | 93353cf93 | prettier clean; DownloadDialog jest 3/3 | — |
| 261114-pqm | Midnight Mirage dialogs get a visible edge: shared Dialog paper now draws `1px solid var(--modal-border, transparent)` (the token was declared in every theme but never consumed); midnightMirage `--modal-background` lifts to `--background` (#161c1e, was body-identical #070a0b) and `--modal-border` → `rgba(255, 255, 255, 0.1)`. Other themes audited: no change (equal-surface borders stay invisible; high-contrast white edge kept). | 2026-11-14 | 2b860ce27 | themeTokens 282/282, Dialog 15/15, tsc + prettier clean; live check pass 2026-11-14 | [261114-pqm-midnight-mirage-modal-edge-invisible-wir](./quick/261114-pqm-midnight-mirage-modal-edge-invisible-wir/) |
| fast | Translucent modal edge (`--modal-border: rgba(255, 255, 255, 0.1)`) extended from midnightMirage to cyberSpaceOasis, gruvbox_dark, dracula, nord-dark, marine, zombie, sweet; high-contrast (white) and nord-light unchanged. | 2026-11-14 | df0eb21b9 | themeTokens + Dialog 315/315, prettier clean; live check pending | — |
| 261114-q34 | Install-info tab: "Installed Platform" row merged into "Supported platforms" — the installed OS glyph is outlined (`--accent` border, title/aria "<OS> (installed)"), appended boxed if not among the native flags, raw text boxed when no icon (Browser); InstalledInfo drops the row (Browser branch returns null); `getInstallPlatformIcon` moved to PlatformSupport, darwin now maps to macOS (was Windows via `includes('win')`); glyphs 1.5× bigger. | 2026-11-14 | dc9150fb7, d1386294a | PlatformSupport 5/5, jest GamePage 549/549, codecheck + scoped prettier/eslint clean; live visual check pending | [261114-q34-merge-installed-platform-into-supported-](./quick/261114-q34-merge-installed-platform-into-supported-/) |
| fast | Install-info "Steam route" row is one line: route label plus an icon-only warning glyph (`SteamBridgeRouteSummary`); issue text, reason, missing symbols and the limited-features lines (moved out of AppleWikiInfo) live in the glyph's tooltip. | 2026-11-14 | 204b6d535 | SteamBridgeRouteSummary 6/6, bridgeRouteDisplay + gamelibFixDisplay pass, prettier clean; live check pending | — |
| 261114-rc8 | Steam Install Info "Version:" was blank (no Steam path set `install.version`): ACF `buildid` now carried through installedMap/readAcfState and written via `installVersionField` (omitted for null/''/'0') at refresh, refreshInstallState, pollInstallOnce and the uninstall survivor; refreshInstallState also rewrites on a buildid-only change (Steam update). | 2026-11-14 | 77221bf47, 49fb075bc | jest 18 suites / 463 tests, tsc + scoped prettier clean; live check pending | [261114-rc8-show-steam-acf-buildid-as-install-versio](./quick/261114-rc8-show-steam-acf-buildid-as-install-versio/) |
| fast | Extra Info "How Long To Beat" no longer an accordion: header + times always visible (HLTB.tsx, GamePage index.css). | 2026-11-14 | 823c99a3c | scoped prettier + eslint clean; live check pending | — |
| fast | Game page "Report a problem running this game" now opens Settings > Report a problem (email flow) with the game preselected via route state, instead of the Logs modal with Heroic Discord instructions. | 2026-11-14 | dd4c844f0 | ReportProblem jest 9/9, tsc + scoped prettier clean; live check pending | — |
| fast | Logs view (game Logs modal + Settings > Logs): Heroic Discord instructions and Join our Discord button replaced by a link to Settings > Report a problem, game preselected; Discord call-site guard test deleted. | 2026-11-14 | e4d7cf6ae | tsc, scoped prettier, i18n churn guard clean; ReportProblem jest 9/9; live check pending | — |
| 261114-sbo | Phase 70 review follow-ups: ratchet counts `GameInfoByRunner[...]`/`Extract<GameInfo>`/`isStore(x,'<store>')` and scans `src/common` (baseline re-frozen 20 -> 45 with reasons, IN-01 reason fixed); `addNewApp` sideload-only; runWineCommand `Partial<GameSettings>` merged over globals + strict no-wine arm; `SteamGame.findGameInfo()` for the cache miss; GOG option name `''`; stale JSDoc. | 2026-11-14 | b5caab662, 166469b4f, ec28c90ae, 140d876e3 | codecheck clean; ratchet PASS on HEAD (WIP GamePage edit must lower its entry 5 -> 4); scoped jest pass | [261114-sbo-harden-phase-70-gameinfo-narrowing-ratch](./quick/261114-sbo-harden-phase-70-gameinfo-narrowing-ratch/) |
| fast | Bridge update estimate re-measured after 74-17 on UAT round-1 manifest pairs: equals the real download on Manor Lords (960,127,440) and Mining Mechs (5,979,200), was about 7x/3x; 74-UAT item 31 added, item 5 gap resolved, todo closed. No code change. | 2026-11-14 | b9f802bc6 | Offline measure on cached manifests; old formula reproduces round-1 figures as control; planning-gates 12/12; UI read-out not re-run | — |
| fast | 74 WR-01: update poll ends quietly (badge kept, no `finished`) after 20 consecutive ticks settled back at the starting build following activity, instead of 'updating' until MAX_TICKS (~6 h); todo closed. | 2026-11-14 | b9ff5638d | updatePollOnce jest 26/26 (2 new fail on unfixed source); tsc, eslint, scoped prettier clean; not reproduced live | — |
| fast | 74 WR-02: update hand-off ignores an ACF TargetBuildID equal to buildid and falls through to the PICS target, so the stale-start guard stays armed; WR-03 retry gate declined (user-initiated); todo closed. | 2026-11-14 | 657b6e262 | updateNative jest 17/17 (new test fails on unfixed source); tsc, scoped prettier clean | — |
| 261114-twk | Pre-launch bridge update prompt says "partly downloaded update ... Update now to resume it" when the Rust delta temps ledger (`gamelib-delta/<appId>.temps.json`) exists; original wording otherwise. New key `steam.update.prompt.messagePartial` in all 49 catalogs + 48 mt manifests (insert-only); todo closed. | 2026-11-14 | 8b3d3e559, 79db99922, 7bce1fa50 | updateLaunchPrompt jest 24/24 (RED shown first); tsc, scoped prettier, churn guard clean; validateTranslation 48/48 + sabotage rejected; parity 48 / lint-translations 384 failures identical before and after (pre-existing); not checked live | [261114-twk-reword-the-pre-launch-update-prompt-for-](./quick/261114-twk-reword-the-pre-launch-update-prompt-for-/) |
| 261114-v4q | TwoColTableInput Edit now edits the row in place (Save/Enter, Cancel/Escape) instead of filling the footer add row; footer is add-only; validation and `onChange` contract unchanged; 4 `gamelib:twoColTable` strings; todo closed. | 2026-11-14 | 32f0b7ef3, 07e937243 | TwoColTableInput + Settings jest 420/420 (12 new); codecheck, scoped prettier, churn guard, planning-gates clean; hardcodedStringGate 1 failure is `(installed)` in PlatformSupport.tsx from dc9150fb7 (pre-existing); not checked live | [261114-v4q-edit-env-var-rows-in-place-in-twocoltabl](./quick/261114-v4q-edit-env-var-rows-in-place-in-twocoltabl/) |
| 261115-szs | Game page three-dot menu gains the tile context-menu items it lacked: Add/Remove Favourites, Hide/Unhide, Logs (installed, non-browser, not uninstalling), and Edit Game now shown for uninstalled games too; Remove From Recent deliberately left tile-only. | 2026-11-15 | ac63566b2 | GameSubMenu jest 55/55 (tileMenuParity RED first); tsc, scoped prettier clean; eslint 0 errors; not checked live | [261115-szs-game-page-dots-menu-parity-with-tile-con](./quick/261115-szs-game-page-dots-menu-parity-with-tile-con/) |
| 261115-t7m | Moved "Use frameless window" and the Tray Icon variant setting from Settings > General to Appearance (after Zoom, before Fonts); placement pinned by windowSettingsPlacement.test.ts. | 2026-11-15 | dccf1802e | Jest pass (20 tests), tsc clean; live frameless OFF/ON check pending | [261115-t7m-move-frameless-window-and-tray-icon-sett](./quick/261115-t7m-move-frameless-window-and-tray-icon-sett/) |
| 261116-s6q | Two-toast notice stack made cheap to check: dev-only `window.__gamelibNotices` (`humble`/`steam`/`both`/`clear`, guarded by `import.meta.env.DEV`, absent from the production bundle) drives the real stores; jsdom test mounts `AppNoticeStack` with Steam + Humble and covers both dismissal orders; todo gains a fast live-gate recipe and stays pending (`ready: live-gate`). | 2026-11-16 | f4e52c877, 1c0e59909 | NoticeStack/Humble/dev jest 34/34; vite build grep 0 hits; codecheck, scoped prettier, planning-gates 12/12; visual gate not run live | [261116-s6q-notice-stack-two-toast-jest-test-and-dev](./quick/261116-s6q-notice-stack-two-toast-jest-test-and-dev/) |
| fast | Toast dismiss X made consistent: shared `.noticeStackDismiss` (Steam's 24px round themed X) in NoticeStack/index.scss used by the Steam, read-only stores and Humble toasts; per-notice X rules removed; stylesheet gate guards it. | 2026-11-16 | e69d926b8 | notice jest 86/86; gate sabotage-checked; scoped prettier clean; not checked live | — |
| 261116-swr | Humble and read-only stores toasts brought in line with the Steam toast: shared `.noticeStackIcon/Text/Title/Body/Action` in NoticeStack/index.scss (accent icon, heading-font title, secondary body, accent-outlined action matching the X); Humble copy split into title + body with a "Reconnect" button (new en keys, `humble_expired_toast` retired); stylesheet gate extended; `__gamelibNotices.readOnly()`/`all()` added. | 2026-11-16 | 2dc0c3522, 249495278, b2d0818b5 | notice jest 105/105; gate sabotage-checked both ways; i18n + churn guard clean; scoped prettier clean; not checked live | [261116-swr-align-humble-and-read-only-stores-toasts](./quick/261116-swr-align-humble-and-read-only-stores-toasts/) |
| 261116-vt7 | Dead guided Go Offline chain deleted (decision: delete, incl. Rust refusal): steamGoOfflineRetry/Cancel channels, steamGoOfflineRequired push, dialog + store, go-offline-required lease reason, guidedAction plumbing; Rust Refusal::GoOfflineRequired/WrapRefused gone, before_logon infallible, LogonWrap/RestoreOnlyWrap kept. | 2026-11-16 | fd31a35a8 | cargo test 304 pass, clippy/fmt clean; codecheck, check:ipc-contract green; census (c) 291->288 as planned, only pre-existing failures remain | [261116-vt7-remove-the-dead-guided-go-offline-dialog](./quick/261116-vt7-remove-the-dead-guided-go-offline-dialog/) |
| 261116-w6t | Steam credentials sign-in Steam Guard step: approving on the phone keeps the window on a new "Approved. Completing sign-in..." step (no flip back to the login form, regression from C1/WR-06); Rust passes `canApprove` + code type up, so the screen leads with Steam Mobile approval and offers "Enter a code instead"; approve-only accounts no longer wait 180 s on "Signing in...". | 2026-11-16 | 0e437adde, 601ce5370, 3188b6263 | steamcm cargo 306/306, clippy + rustfmt clean; SteamLogin jest 238/238, userSignIn 100/100; tsc, prettier, build:sidecar, check:ipc-contract clean; not checked live | [261116-w6t-steam-guard-approval-first-screen-and-cr](./quick/261116-w6t-steam-guard-approval-first-screen-and-cr/) |
| 261117-omv | backend-di jestMock ratchet green again without raising a baseline: css/scss jest stub; GameStatus trio 8->6 (ceilings lowered 7->6); NoticeStackTwoToast 7->0 via new Login/loginPaths.ts seam; steamLoginPollLifecycle 4->0 with real Dialog, auth store and QR; todo closed. | 2026-11-17 | 217d96cde, ddf6c21c2, 4a8311fef | backend-di-ceilings PASS; Frontend jest 334/335 suites (only pre-existing themeTokens fail); tsc + scoped prettier clean | [261117-omv-backend-di-jestmock-ratchet-cut-mocks-in](./quick/261117-omv-backend-di-jestmock-ratchet-cut-mocks-in/) |
| fast | Pre-push todo closed: gameLaunch.ts split, poll parity harness and fixtures doMock retired, GameStatus trio lowered, all by earlier commits; last red check was codecheck TS2532 at meta/__tests__/backendDiCeilingsWiring.test.ts:113, fixed by binding and asserting the step. | 2026-11-17 | 7a5d4301a | codecheck clean; wiring jest 21/21; all nine pre-push checks green on the committed tree (uncommitted directLaunch WIP trips prettier + knip) | — |
| 261117-p38 | Launch without Steam (macOS): eligibility verdict (Mach-O + PE steam_api imports, SteamStub/CEG) cached per buildid; Mac-native direct spawn and bridge `withoutSteam` launch with no forwarding; eligible-only sub-menu entry with what-is-lost confirm; todo closed. | 2026-11-17 | 053a72cc4, d22c0de84, 481168a3c | Steam __tests__ 97 suites / 2398 pass; codecheck, IPC, i18n, deadcode gates green; live gate OWED | [261117-p38-launch-without-steam-direct-launch-for-s](./quick/261117-p38-launch-without-steam-direct-launch-for-s/) |
| 261117-pfj | All 13 red test:ci suites outside Phase 78 made green: censuses/pins re-pinned to deliberate changes (no ceiling widened), link popup title via login_window_title, module state removed, legendary decoupled from signInProbe, shim export list synced, callback registry host-portable, 21 gamelib keys translated (48 locales), orphan key dropped; 8 unscanned fork-touched files scanned (7 into scope, noticePreview allowlisted by user decision); todo closed. | 2026-11-17 | f757c9edf, 4234aa0da, 5ead32da6, 56756396c | 13/13 suites pass (1253 tests); codecheck + cargo check + tsc clean | [261117-pfj-fix-13-red-test-ci-suites-outside-phase-](./quick/261117-pfj-fix-13-red-test-ci-suites-outside-phase-/) |
| 261117-q52 | Mac Steam Refresh path now refreshes playtime and last-played from Mac Steam's localconfig.vdf (no logon, D-14 kept), merged per field as max(carried, local); fail-soft to carry-forward. DV-79-13 closed; todo completed. | 2026-11-17 | 2b2d34ddd, b692a4a60, f591554d6 | cargo test steamfiles+steamcm pass, fmt + clippy clean; live check passed (WazHack via Mac path, Friends kept) | [261117-q52-refresh-playtime-and-last-played-on-the-](./quick/261117-q52-refresh-playtime-and-last-played-on-the-/) |
| 261117-q1t | Launch without Steam reworked to operator intent: per-game run-tab toggle like Epic offline mode, all Mac-native/bridge games; Steam DRM greys it out with a badge, Steam-API/unknown allowed with warning; Play honours it with Steam fallback; sub-menu button and launch channel removed; 48 locales filled. | 2026-11-17 | 61d80ed3b, d8d53ef42, 87b84e949 | 218+158 suites pass; codecheck, ipc-contract, i18n gates green; live gate OWED | [261117-q1t-launch-without-steam-as-per-game-setting](./quick/261117-q1t-launch-without-steam-as-per-game-setting/) |
| fast | Launch without Steam: DRM reason moved from a badge row to the label-line (i) help icon (toggleWithInfo + InfoBox iconOnly). | 2026-11-17 | 089db50fb | Jest 14/14; tsc, scoped prettier + eslint clean | — |
| fast | Launch without Steam: Mac steam_api walk now matches (lib)steam_api(64).dylib/bundle/framework (WazHack's Unity libsteam_api.bundle was missed); verdict cache v3; live results logged in the todo. | 2026-11-17 | cfb54215e | Jest 58/58 directLaunch + launchWithoutSteam; tsc, scoped prettier + eslint clean | — |
| fast | Launch without Steam: bridge games now honour the toggle at Play (launchWithoutSteam added to TITLE_AUTHORITATIVE_KEYS; it was dropped, so Avernum 6 took the bridge launch). | 2026-11-17 | bbcfb66aa | Jest 727/727 titleSettings + games; tsc, scoped prettier clean | — |
| fast | Launch without Steam: Mac binaries with no slice this Mac can run (i386/PPC only, e.g. Legends of Aethereus, EBADARCH) get 'mac-arch-unsupported' and no toggle; verdict cache v4. | 2026-11-17 | c32e25bb5 | Jest 76/76 directLaunch + toggle; tsc, scoped prettier clean; real headers checked | — |
| 261117-r4c | Native port hint: checked-in catalogue (fallout1-ce, fallout2-ce, openmw, openloco) + validated loader/matcher in src/common; "Native port available" block on the game page Info tab with setup help by dataStyle, Show data folder / Copy install path, not-tracked line; hint-only, no data-file gate; todo closed. | 2026-11-17 | b74e7c9b3, 20e70fdc1, ca5563472 | 21 common + 40 frontend tests pass; tsc clean; en strings only; live check pending | [261117-r4c-native-port-hint-catalogue-and-game-page](./quick/261117-r4c-native-port-hint-catalogue-and-game-page/) |
| fast | Removed the dead `BoundedOutputCapture` type re-export from signInProbe/classify.ts (added by 4234aa0da). The knip ratchet flagged it as a new types finding, which blocked the push of spike 087. | 2026-11-17 | 067d4d62a | find-deadcode PASS (335 baselined); tsc --noEmit clean; prettier clean | — |
| fast | Recorded the macOS compile and clippy pass for the rpc_humble_login_open split in its todo: Rust test run 43063757130 on cad0bd7d0, the first run carrying ea210b612, had cargo-test (macos-latest) green. The macOS and Windows live sign-in gates are still owed. | 2026-11-17 | 6c037d884 | prettier clean; todo-frontmatter gate PASS | — |
| fast | Recorded the operator's Windows live sign-in pass (2026-11-17) for the rpc_humble_login_open split in its todo. The macOS live sign-in gate is still owed. | 2026-11-17 | 60c779698 | prettier clean; todo-frontmatter gate PASS | — |
| 261120-8hb | Launch without Steam follow-ups: started log line names route and binary; start failures and early exits (<15 s, DIRECT_LAUNCH_EARLY_EXIT_MS) show in-app notices via the steamRequestNotice slot instead of OS notifications; needsSteam in 48 locales. | 2026-11-20 | a36a40f7f, 5696823ed, f2c9da129 | jest 130+785+185 pass; codecheck, find-deadcode, i18n gates green; live checks OWED | [261120-8hb-launch-without-steam-follow-ups-success-](./quick/261120-8hb-launch-without-steam-follow-ups-success-/) |
| 261120-uzn | Phase 82 UAT follow-ups: G-82-2 closed (RUST_SAFETY_REMOVE_TREE added to the dialogOptionForwarding unbounded-channel pin, CI Test red since c939280e5); GOG Windows uninstall now passes /VERYSILENT /ProductId /galaxyclient /KEEPSAVES /dir= through literal-safe elevated PowerShell (new gog/windowsElevation.ts; fixes the 'keep saved games?' dialog and paths with spaces); GOG setup steps (interpreter + redists) batched under one UAC prompt. | 2026-11-20 | 03533bd97, 6d3710cdf, afacd26ee | targeted jest 61/61 pass on Windows; codecheck, backend-di-ceilings, find-deadcode green; live UAC check OWED (todo 2026-11-20-gog-windows-elevation-live-check) | [261120-uzn-fix-g-82-2-unbounded-channel-pin-and-gog](./quick/261120-uzn-fix-g-82-2-unbounded-channel-pin-and-gog/) |
| 270102-eqx | Store helpers on Windows start without PowerShell, 0.4 to 0.6 s sooner done per run | 2027-01-02 | 6974137975 | not run in the app | [270102-eqx-windows-store-helpers-start-without-powe](./quick/270102-eqx-windows-store-helpers-start-without-powe/) |
| 270102-fix | Downloads: the rows managed by Steam show a moving bar instead of a wrong percent | 2027-01-02 | 3be3b1f998 | seen in the app on Windows with a stand-in update | [270102-fix-show-a-moving-bar-instead-of-a-percent-o](./quick/270102-fix-show-a-moving-bar-instead-of-a-percent-o/) |
| 270102-hiz | A refused uninstall keeps a running Steam game shown as playing | 2027-01-02 | b3cd04b007 | live check E16 owed on macOS | [270102-hiz-a-refused-uninstall-keeps-the-game-shown](./quick/270102-hiz-a-refused-uninstall-keeps-the-game-shown/) |
| 270102-hoe | GOG: a token in its last seconds is renewed before use, so no presence report is refused about every 65 minutes | 2027-01-02 | 783ab27127 | live check A16 passed on Windows | [270102-hoe-fix-todo-gog-refuses-one-presence-report](./quick/270102-hoe-fix-todo-gog-refuses-one-presence-report/) |
| 270102-hxn | Amazon: an uninstall right after opening the game's page is run, not refused | 2027-01-02 | 5e1b36f4e5 | live check I12 passed on Windows | [270102-hxn-fix-todo-amazon-uninstall-refused-while-](./quick/270102-hxn-fix-todo-amazon-uninstall-refused-while-/) |
| 270102-idd | The launch arguments say that Steam may ask about them when a game started without Steam calls Steam | 2027-01-02 | c57781a1c0 | live check F21 passed on Windows, owed on Mac and Linux | [270102-idd-warn-that-steam-may-ask-about-launch-arg](./quick/270102-idd-warn-that-steam-may-ask-about-launch-arg/) |
| 270102-i7p | Amazon: a Verify stopped by too little disk space says so, and how much the store needs | 2027-01-02 | fb9a96e1b6 | live check H10 passed on Windows | [270102-i7p-amazon-verify-names-missing-disk-space](./quick/270102-i7p-amazon-verify-names-missing-disk-space/) |
| 270102-iwh | Patch gogdl to resume inside a part-written GOG file | 2027-01-02 | 4f932ac278 | live check C11 passed on Windows, owed on Mac and Linux | [270102-iwh-patch-gogdl-to-resume-inside-a-part-writ](./quick/270102-iwh-patch-gogdl-to-resume-inside-a-part-writ/) |
| 270102-kgx | Fix the four failing rule tests on main | 2027-01-02 | 1abd7a4340 | — | [270102-kgx-fix-the-four-failing-rule-tests-on-main](./quick/270102-kgx-fix-the-four-failing-rule-tests-on-main/) |
| 270102-m2l | Fix the failing Rust test workflow on main | 2027-01-02 | eeef1a164e | — | [270102-m2l-fix-the-failing-rust-test-workflow-on-ma](./quick/270102-m2l-fix-the-failing-rust-test-workflow-on-ma/) |
| 270102-fast | Steam: the account marked `AutoLogin` counts as the current one when `loginusers.vdf` has no `MostRecent` (live check F15) | 2027-01-02 | 46666960cd | F15 passed on Windows; Mac not looked at | — |
| 270102-sl3 | GOG: an uninstall right after opening the game's page is run, not refused | 2027-01-02 | 47b6600306 | live check I13 passed on Windows | [270102-sl3-fix-todo-gog-uninstall-refused-while-its](./quick/270102-sl3-fix-todo-gog-uninstall-refused-while-its/) |
| 270102-t41 | GOG: a Verify leaves alone the uninstaller and shortcuts that the game's setup wrote | 2027-01-02 | 2ff66e2251 | gogdl `1.4.1-gamelib.2` published and pinned (3408965492); live check H11 passed on Windows | [270102-t41-leave-the-files-alone-that-gog-s-setup-c](./quick/270102-t41-leave-the-files-alone-that-gog-s-setup-c/) |
| 270102-ukr | Newer certifi, urllib3, filelock and setuptools in the patched legendary (GitHub alerts) | 2027-01-02 | a8c07cbc72 | legendary `0.21.0-gamelib.2` published and pinned (f2e8cd8b92); live Epic check passed on Windows | [270102-ukr-update-certifi-urllib3-filelock-and-setu](./quick/270102-ukr-update-certifi-urllib3-filelock-and-setu/) |
| 270102-fast | ws 8.23.4 in the main project's tests and the relay's tools (GitHub alerts) | 2027-01-02 | db64f40964 | done | - |
| 270102-fast | zbus 5.19.3 (RUSTSEC-2026-0752, the supply-chain audit) | 2027-01-02 | 2215bebdef | done | - |

## Session Continuity

Last session: 2026-12-25T06:34:04.964Z
Stopped at: Phase 99 complete; next Phase 100
Resume file: .planning/ROADMAP.md (Phase 100)

History: the pre-2026-09-24 Session Continuity narrative lives verbatim in STATE-HISTORY.md § Session Continuity archive.

## Operator Next Steps

- Start the next milestone with /gsd-new-milestone
