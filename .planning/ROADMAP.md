
# Roadmap: GameLib

## Overview

GameLib forks Heroic Games Launcher and adds Steam as a first-class platform alongside Epic, GOG, and Amazon. The roadmap follows the natural dependency chain: Steam authentication is the prerequisite for everything else, library sync requires an authenticated account, game operations require the library to exist, and branding is applied once the core feature set is complete and ready to ship.

## Milestones

- ✅ **v0.1 Steam Platform** — Phases 1–4 (shipped 2026-06-29) — archive: `milestones/v0.1-ROADMAP.md`
- ✅ **v0.2 Polish & Enhancements** — Phases 5–8.1 (Phase 9 Quality Gate never started; superseded 2026-11-11) — phase dirs archived 2026-10-16 to `milestones/v0.2-phases/`
- ✅ **v0.3 Humble Bundle Integration** — Phases 10–15 (shipped 2026-07-10) — `milestones/v0.3-phases/`
- ✅ **v0.4 Compatibility Data** — Phase 16 (shipped 2026-07-10) — `milestones/v0.4-phases/`
- ✅ **v0.5 Steam macOS Compatibility Runtime** — Phases 17–19 (shipped 2026-07-14) — `milestones/v0.5-phases/`
- ✅ **v0.6 Aggregated Store Search** — Phase 20 (shipped 2026-07-15) — `milestones/v0.6-phases/`
- ✅ **v0.7 Steam Native Install** — Phases 21, 23–26 (closed 2026-10-16 with live-only UAT PARKED, not verified — see MILESTONES.md; Phase 23's gaps G-23-01/G-23-02 were closed 2026-08-19) — `milestones/v0.7-phases/`
- ✅ **v0.8 Tauri Shell** — Phases 27–50 plus parked Phase 22 (shipped 2026-10-16, **override closeout** — see MILESTONES.md) — archive: `milestones/v0.8-ROADMAP.md` (full phase details, 6008 lines), `milestones/v0.8-phases/`
- ✅ **v0.9 Steam Bridge & Engine** — Phases 51–60 (shipped 2026-11-06; audit `tech_debt`, no blockers) — archive: `milestones/v0.9-ROADMAP.md`, `milestones/v0.9-MILESTONE-AUDIT.md`, `milestones/v0.9-phases/`. Phases 61–75 were run unassigned and adopted by v0.10.
- ✅ **v0.10 Foundations** — Phases 47, 61–81 incl. 66.1–66.4 (shipped 2026-11-20; audit `tech_debt`, no blockers; **override closeout** — see MILESTONES.md) — archive: `milestones/v0.10-ROADMAP.md`, `milestones/v0.10-REQUIREMENTS.md`, `milestones/v0.10-MILESTONE-AUDIT.md`, `milestones/v0.10-phases/`, `milestones/v0.10-quick/`
- 🚧 **v0.11 Node Sidecar Retirement** — Phases 82–99 (planned 2026-11-17; current since the v0.10 close 2026-11-20) — requirements: `REQUIREMENTS-v0.11.md`

v0.2–v0.7 were never archived through `/gsd-complete-milestone`; their phase directories (5–26) remain under `.planning/phases/` and their full roadmap entries are preserved verbatim in `milestones/v0.8-ROADMAP.md` lines 238–1051.

## Phases

**Phase Numbering:**

- Integer phases (1, 2, 3): Planned milestone work
- Decimal phases (2.1, 2.2): Urgent insertions (marked with INSERTED)

Decimal phases appear between their surrounding integers in numeric order.

**v0.1 — Steam Platform (Shipped 2026-06-29)**

- [x] **Phase 1: Steam Authentication** - Users can add, manage, and remove Steam accounts in GameLib (completed 2026-06-27)
- [x] **Phase 2: Steam Library** - Steam games appear in the unified library with metadata and install state (completed 2026-06-28)
- [x] **Phase 3: Game Operations** - Users can launch, install, and uninstall Steam games from GameLib (completed 2026-06-28)
- [x] **Phase 4: Branding** - App is identified and distributed as GameLib, not Heroic (completed 2026-06-28)

**v0.2 — Polish & Enhancements**

- [x] **Phase 5: Branding & About Polish** - GameLib presents complete, accurate identity across tray, backend logs, docs, and the release notes link (completed 2026-07-02)
- [x] **Phase 6: Library & Game Status UX** - Library grid surfaces real playtime and install size; a "Playing" badge tracks active Steam sessions (completed 2026-07-03)
- [x] **Phase 7: Game Details Enrichment** - Game details page shows supported platforms and, on macOS, an AppleGamingWiki compatibility rating (completed 2026-07-03, manual UAT pending)
- [x] **Phase 8: New Steam Surfaces** - Steam storefront is browsable in the Stores sidebar tab; Steam games appear in Console mode (completed 2026-07-03)
- [ ] **Phase 9: Quality Gate** — 0/0 plans; ⛔ SUPERSEDED 2026-11-11 by the post-cutover verification record (never started; see `## Parked / Superseded Phases`)

**v0.3 — Humble Bundle Integration**

- [x] **Phase 10: Humble Auth + Adapter Scaffold** - Users can connect a Humble Bundle account from Manage Accounts with encrypted session persistence and a validated C5 API boundary (completed 2026-07-05)
- [x] **Phase 11: Library Sync + 5-State Key Model** - Full Humble key inventory synced, classified into the 5-state model, and reliably cached with fail-soft behavior (completed 2026-07-06)
- [x] **Phase 12: Ownership Dedup** - Every Humble key cross-referenced against the Steam library; redeemed Steam keys collapse onto their existing Steam library entries (completed 2026-07-06)
- [x] **Phase 13: Keys-Waiting + Giftable-Spares Views** - Users can see claimable keys sorted by expiration urgency and surface gift links for owned-elsewhere spares (5/5 plans executed 2026-07-08; recorded "Gaps found" in the prior progress table — verify gap-closure status against 13-*/13-VALIDATION.md before treating as clean)
- [x] **Phase 14: Guided Claim Flow** - Users safely reveal and activate Humble Steam keys with structural protection against key waste, accidental re-reveal, and rate-limit lockout (completed 2026-07-09)
- [x] **Phase 15: Store Overlay + Expiration Alerts** - Store surfaces show Humble ownership badges; newly-expiring keys trigger OS notifications (completed 2026-07-10; re-verified 10/10 after gap closure — 15-05 CR-01 badge reachability, 15-06 WR-01/WR-02 composite dedup + i18n, follow-up WR-01 divergence fix baac4527; see 15-VERIFICATION.md)

**v0.4 — Compatibility Data**

- [x] **Phase 16: CrossOver Compatibility Rating (CodeWeavers)** - The extra-info Crossover rating comes from live CodeWeavers compatibility data instead of the stale AppleGamingWiki source (completed 2026-07-10)

**v0.5 — Steam macOS Compatibility Runtime**

- [x] **Phase 17: Steam on macOS via CrossOver/Wine** - Windows-only Steam games (no native Mac build) install and launch on macOS through the Windows Steam client running inside a GameLib-managed CrossOver/Wine bottle, instead of native steam:// delegation (all 17 plans executed + UAT approved; completion PAUSED on code-review CR-01 data-loss BLOCKER, closed by gap plan 17-17) (completed 2026-07-13)
- [x] **Phase 18: macOS 32-bit detection, badge & CrossOver routing** - Detects a Steam game's macOS build architecture and routes 32-bit-only mac games to CrossOver/Wine instead of a native install, with an OS/arch badge beside the game logo (completed 2026-07-13, UAT 5/5)
- [x] **Phase 19: CrossOver Compatibility Index (macOS)** - Every game in the library carries a CrossOver medal badge and can be filtered by it, served offline from a CI-built index of CodeWeavers' daily dump instead of a per-game live scrape (completed 2026-07-14)

**v0.6 — Aggregated Store Search**

- [x] **Phase 20: Aggregated Store Search (CheapShark)** - Search a title once and see what it costs across every store, with "you already own this" badges no price-comparison site can show (completed 2026-07-15)

**v0.7 — Steam Native Install**

- [x] **Phase 21: Steam Native Install (depot download)** - Steam games install through an in-process depot download GameLib owns — real progress, real errors, recovery — instead of the opaque steam://rungameid handoff; Steam adopts the install and keeps owning updates (17/17 plans, code-review clean, secure-phase 41/41 threats_open:0; hardware UAT items deferred) (completed 2026-07-20)
- [x] **Phase 23: Steam full-ownership install (StateFlags=4)** — ✅ COMPLETE (2026-08-19) - GameLib authors a StateFlags=4 (FullyInstalled) manifest so Steam does zero verify/download work on first install (COMPLETE — 10/10 plans executed [23-01..23-10]; REQ-23-07 SATISFIED: all three D-07 hardware gates PASS on real macOS 2026-08-19 (Gate 3 interrupt-resume executed for the first time: reconciledSkipped=15643/jobCount=3306, StateFlags 4 not a fail-closed 1026, 21 +x via healReconciledFileModes with zero manual chmod measured BEFORE Steam started, Steam adopted with "Verifying file sizes only"/"Verification complete" in the same second and no re-download, reached main menu, no CrossOver auto-open). G-23-01 stays OPEN BY DECISION, not oversight — its diagnostic is ANSWERED (the official Windows Steam client installed KCD2 in full WITHOUT depot 1771304 and never requested its key), making it a confirmed over-selection + hard-fail defect at severity major whose fix is explicitly out of 23-10's scope and routes to its own gap cycle; its scope now also covers a second divergence, depot 1771306 (13.65GB) which the official client installs and GameLib's plan-build never mentioned. One new defect filed by Gate 3: a resumed install's progress can never reach 100% (measured 76% on a fully successful install). HISTORY: 23-04's SUMMARY written retroactively 2026-08-14, its Task 2 closed via the "failures documented for gap closure" branch. 2026-08-16: G-23-02's root cause CONFIRMED on real macOS as **H2** (23-TRACE.md) — HUMANKIND's manifest carries NO executable flags at all (`distinctFlagValues=[64]`, directories only, both depots), so the writer was applying exactly what it was given and is EXONERATED; the real finding is that `EDepotFileFlag` is not a sufficient source of executability on macOS and a flagless manifest is the NORMAL case (2 of 3 titles censused carry none, while Steam's own install of one of them carries 18,002 of 18,809 `+x`). 23-08 fixed it: fail-closed `allModesApplied` gate (it was vacuously true when zero modes were attempted) plus a load-bearing secondary Mach-O magic-byte fallback that discriminates subtype (MH_EXECUTE/MH_DYLIB yes, MH_BUNDLE no). 23-09 shipped G-23-01's observability half only (dedicated EResult 40 `depotBlocked` branch + failure-site log); selection policy untouched, skip-and-warn gated on 23-10's KCD2 diagnostic. Gate 1's LAUNCH half was downgraded to MASKED (Cyberpunk's manifest is also `executableFlagged=0`, so its recorded launch cannot have run on GameLib-applied bits); its adoption half still stands. REMAINING: 23-10 only — blocking-human, 4 hardware runs (Gate 2 clean re-run, Gate 3 first execution, Gate 1 launch re-confirmation, KCD2 diagnostic). G-23-01/G-23-02 both still `open` in 23-UAT.md, REQ-23-07 stays open, phase NOT verified. BLOCKER IN PATH: a DownloadManager failure does not cancel its own depot download — see `.planning/todos/pending/2026-08-16-orphaned-depot-download-outlives-failure.md`; both HUMANKIND install attempts on 2026-08-16 died on `install did not settle`, so fix that before attempting Gate 2.)
- [x] **Phase 24: macOS native Steam bridge (out-of-process steam_api proxy)** - Out-of-process steam_api shim so bottled Windows-only Steam games run against ONE native macOS Steam client instead of a bottled Windows Steam client per bottle (16/17 plans — 24-10, the human-HW packaged-build acceptance checkpoint, has no SUMMARY.md; Gates 0/1/2/3 PASS on real hardware per 24-UAT.md and gap cycles 24-11..24-17 closed the shim-overwrite/install-poll/launch/sync clusters; Gate 4 (Hoard) explicitly out of scope — bridge proxies only ISteamUser + ISteamFriends; superseded/parked the multi-bottle-families phase, see `## Parked / Superseded Phases`)
- [x] **Phase 25: Steam depot download multi-host fan-out (throughput)** - Raises native-depot download throughput toward Steam-client parity by fanning chunk attempts across multiple healthy CDN hosts instead of one (completed + hardware-verified 2026-07-19: hosts=3, ~10 MiB/s vs 1.5–2.9 MiB/s baseline)
- [x] **Phase 26: Steam Key Redemption** - Users can redeem a loose Steam product key into their own Steam library from inside GameLib via steam-user's redeemKey(), without ever opening the Steam client (completed 2026-07-20)

<details>
<summary>✅ v0.8 Tauri Shell (Phases 27–50, + parked 22) — SHIPPED 2026-10-16 (override closeout: 26 of 45 phases not both complete and verified at close; 429 open artifacts acknowledged, 140 evidence-table rows left open)</summary>

**v0.8 — Tauri Shell** — Rust/Tauri v2 shell + Node sidecar rearchitecture, the incremental IPC port, Windows/Linux/macOS packaging, the Electron cutover, and the post-cutover UI/runner work that followed it.

- [ ] **Phase 22: Steam Game Families (multiple bottle configurations)** — 0/8 plans; ⛔ SUPERSEDED 2026-07-21 by Phase 24 (filed under v0.7 originally; archived with v0.8 by the tool — see `## Parked / Superseded Phases`)
- [x] **Phase 27: Tauri Shell Walking Skeleton** - Rust/Tauri v2 shell + stdio JSON-RPC sidecar + renderer bridge proven end-to-end against the real Steam store-manager code (read flow + launch flow), with a SEAM.md ported-vs-stubbed boundary for the incremental port (completed 2026-07-21, 5/5 plans)
- [x] **Phase 28: Tauri keyring (real safeStorage)** - Swap the plaintext-passthrough stub for spike 011's `keyring` crate path so the sidecar stores its token in the real OS Keychain (keyring-native, not OSCrypt-compatible — see D-01; does NOT unblock Phase 27 UAT 2/3 — see D-03). **Must land before any token-writing channel is wired** (shared store — the stub would silently sign the user out of the real app) (completed 2026-07-22)
- [x] **Phase 29: Tauri store layer** - Grow the sidecar store past the two skeleton stores to cover the ~18 files routing through `electron_store.ts`, so later slices have config to read (completed 2026-07-22)
- [x] **Phase 30: IPC re-plumb slice 1 (install/uninstall/update-check)** - First user-facing domain slice of the ~217 unported endpoints, following SEAM.md's incremental-port checklist (completed 2026-07-22)
- [x] **Phase 31: IPC re-plumb slice 2 (settings/config)** - Settings/config cluster plus the Tauri `dialog` plugin surface those flows need (3 plans executed 2026-07-23; verification gaps_found — gap plan 31-04 added to close CR-01 dialog auto-confirm blocker + WR-01 path-traversal, de-wiring showMessageBox to a safe resolved sentinel ({response:-1}, never rejects) with real multi-button behavior deferred to Phase 33) (completed 2026-07-23)
- [x] **Phase 32: IPC re-plumb slice 3 (downloads/queue)** - Download-manager/queue cluster; exercises the push-notification path at real volume (completed 2026-07-23)
- [x] **Phase 33: Tauri lifecycle cluster** - Real behavior for the 44-file `app`/`dialog`/window/`Notification`/tray/protocol/updater cluster; scope the `session`/`powerSaveBlocker` parity gaps explicitly (completed 2026-07-23)
- [x] **Phase 34: Tauri packaging (Windows/Linux)** — COMPLETE 2026-07-25. Cross-platform builds, signing, notarization, and an auto-update feed pointed at the GameLib fork — 17/17 plans executed (gap cycle 3 all closed: 34-16 closed GAP-A, the macOS codesign-on-empty-secret blocker from live run 30084918812; 34-17 closed GAP-B's code half, pnpm verify:updater-key; 34-18 closed GAP-B's human half via Branch B — regenerated + re-enrolled matched updater keypair, new key id 9A02F7E0C9FC04C7). **Live tag-push gate PASSED (REQ-34-09): run [30123449346](https://github.com/grayson-mitchell/GameLib/actions/runs/30123449346) on commit 006a900a — all 4 legs green, draft+prerelease release with all artifacts + latest.json, macOS+Windows signing gracefully skipped, arm64 SEA sidecar ran Node-free.** Secure-phase DONE (34-SECURITY.md, 42/42 threats closed, threats_open: 0). One build-blocking merge slip fixed en route (paths.ts missing `resolve` import, commit 006a900a).
- [x] **Phase 35: Electron cutover** - Remove the Electron build; the one phase that intentionally breaks the additive/reversible invariant, so it runs last — **✅ GOAL ACHIEVED, 17/17 (2026-09-01).** 29 plans executed incl. gap-closure cycle 1 (35-20..35-29, all 10 complete). Six adjudication passes: 11/17 → 16/17 → 17/17 **rejected** → 16/17 → 16/17 → **17/17**, the sixth being the first verified against a **GENUINE RELEASE ARTIFACT** rather than a debug-packaged one (`F-5-01`: `tauri build --debug` structurally never executes the SEA sidecar, so the earlier identity check had verified an inert artifact; the chain was closed at the RUNNING PROCESS instead — PID 9781 `gamelib-shell` → PID 9787 **bundled** `gamelib-sidecar`, both sha256-identical to that build's outputs). Blocking live gate 21/21 PASS. **`35-VERIFICATION.md` stays `status: human_needed` BY DESIGN, not as a default** — 7 human items remain, and `gaps_found` would make the phase vanish from `audit-uat` entirely, taking criterion 14's genuinely-open UI-repaint item with it. **Three records blockers CLOSED 2026-09-01 by quick `260901-vuy`** (no code, no gesture): the `35-LIVE-GATE.md` writeback, the Phase 38 inheritance now ledgered as `38-W06`, and REQ-35-07 deconditioned from `D-35-19-15`. **STILL OPEN, do NOT read as closed:** `D-35-19-15` (unreproducible by construction — `b5b3464bd` removed the window that seeded the sibling apexes; the domain-*suffix* half IS exercised, the four sibling apexes are not), criterion 14's unobserved repaint, criterion 10's AppleEvent path. **Routed out:** `pnpm lint` → Phase 39; Windows/Linux and off-macOS Epic logout → Phase 38.
- [x] **Phase 34.1: Tauri IPC re-plumb slice 4 — app shell and window chrome** — 15/15 plans; verified
- [x] **Phase 34.2: Tauri IPC re-plumb slice 5 — game details, settings and overrides** — 30/30 plans; verified
- [x] **Phase 34.3: Tauri IPC re-plumb slice 6 — shell, files, logs and diagnostics** — 9/9 plans; verified
- [x] **Phase 34.4: Tauri IPC re-plumb slice 7 — Steam completion and Humble** — 10/10 plans; verified
- [x] **Phase 34.4.1: Tauri embedded-browser login seam** — 35/35 plans; executed; verification record unparseable at close
- [x] **Phase 34.4.2: macOS login-window UX — modal child-window attachment + in-field autofill affordance** — 25/25 plans; live gate PASS 5/5 2026-08-19; verification stale at close
- [x] **Phase 34.5: Tauri IPC re-plumb slice 8 — non-Steam runners, Wine and shortcuts** — 61/61 plans; completed 2026-08-20; no VERIFICATION.md
- [x] **Phase 34.6: Tauri IPC re-plumb slice 9 — EOS overlay, SteamGridDB artwork, winetricks** — 21/21 plans; executed; verification stale at close
- [ ] **Phase 34.7: Epic device-auth single sign-in path** — 0/0 plans; ⛔ SUPERSEDED 2026-11-11 by quick `260822-r3g` (embedded login primary again; never planned — see `## Parked / Superseded Phases`)
- [x] **Phase 34.8: Frontend i18n compliance for fork-added code** — 14/14 plans; executed; no VERIFICATION.md
- [x] **Phase 34.9: macOS runner onedir repackaging — eliminate the PyInstaller cold-start spawn tax** — 33/33 plans; verified
- [x] **Phase 34.10: Navigation shell — horizontal card tabs replace the sidebar** — 27/27 plans; verified
- [x] **Phase 34.11: Library filtering — search, views, collections and cross-store facets** — 9/9 plans; verified
- [x] **Phase 34.12: Onboarding tour rework — re-anchor the disabled SidebarTour against the two-tier NavShell** — 7/7 plans; executed; no VERIFICATION.md
- [x] **Phase 34.13: Steam install-time wine/bottle form (GOG parity)** — 14/14 plans; completed 2026-08-28; human_needed
- [x] **Phase 34.14: Steam platform-row depot signal — 'no Windows build' vs 'metadata not captured'** — 5/5 plans; verified
- [x] **Phase 34.15: Steam platform-signal and sync integrity** — 9/9 plans; completed 2026-08-16, verified
- [x] **Phase 34.16: macOS runner onedir x64 CI leg** — 11/11 plans; executed; no VERIFICATION.md
- [x] **Phase 34.17: `PathSelectionBox` input commit — Enter-to-commit and the unconfirmed paste failure** — 3/3 plans; verified
- [x] **Phase 34.18: Retire the macOS x64 (Intel) CI leg — arm64-only macOS runners and app builds** — 7/7 plans; completed 2026-08-27, verified
- [x] **Phase 36: Login-to-Steam crossfade and explicit login-in-flight mitigation** — 3/3 plans; completed 2026-08-21; no VERIFICATION.md
- [x] **Phase 37: Steam defect cluster — depot decode failure, false-delisted games, install-error reporting** — 7/7 plans; completed 2026-08-22, verified
- [x] **Phase 38: Deferred hardware and environment UAT gates — Windows/Linux machine and game controller** — 0/0 plans; completed 2026-10-01, verified (gate-only phase, no plans)
- [x] **Phase 39: Post-cutover CI honesty — lint debt, the two red planning gates, dead `getLoginWindowSeam` branches** — 9/9 plans; completed 2026-09-02, verified
- [x] **Phase 40: In-app store and wiki browsing under Tauri — embedded child webview** — 11/11 plans; completed 2026-09-05; verification status unknown at close
- [x] **Phase 41: i18n gate honesty — make the translation and hardcoded-string gates report what they cannot see** — 7/7 plans; verified
- [x] **Phase 42: Humble key platform identity — evidenced key_type table, per-platform redeem deep links** — 7/7 plans; executed; verification stale at close
- [x] **Phase 43: Humble Keys screen — unified list replacing the three tabs, with search, sort and filters** — 10/10 plans; verified
- [ ] **Phase 44: In-app Winetricks browse UI replacing the search-only panel** — 7/8 plans; ⛔ SUPERSEDED BY PHASE 45 (2026-09-18)
- [x] **Phase 45: Native in-app Winetricks UI redesigned from scratch** — 12/12 plans; executed; no VERIFICATION.md; winetricks live gate FAILED 2026-10-10 (dialog overflow, verb-1 Queued race) — re-run owed
- [x] **Phase 46: Windows single-instance guard and gamelib:// deep-link registration** — 7/7 plans; verified
- → **Phase 47: Migrate aggregated store search from CheapShark to IsThereAnyDeal** — moved to v0.10 Foundations (2026-11-12)
- [x] **Phase 48: Focus row — move the library top section into the panel and widen it** — 18/18 plans; completed 2026-10-09; verification stale at close
- [x] **Phase 49: Cross-store signed-out / offline mode** — 12/12 plans; completed 2026-10-09; verification stale at close
- [x] **Phase 50: Epic store in-app on macOS — a Rust-managed raw WKWebView subview for /store/epic** — 6/6 plans; verified retrospectively 10/16 truths; gaps_found at close (G-50-16 timeout banner owed a macOS re-run)

</details>

<details>
<summary>✅ v0.9 Steam Bridge & Engine (Phases 51–60) — SHIPPED 2026-11-06 (audit `tech_debt`, 10/10 phases verified passed; 782 open artifacts acknowledged as deferred — see MILESTONES.md)</summary>

**v0.9 — Steam Bridge & Engine** — widening the macOS native Steam bridge (interface coverage, SteamStub/DRM mode, callbacks, multiplayer, overlay), no authenticated CM logon at launch, opt-in known-fix sharing, and the CrossOver-unavailable engine fallback. Audit: `milestones/v0.9-MILESTONE-AUDIT.md` (2026-11-05, `tech_debt`, 17/17 requirements, no blockers).

- [x] **Phase 51: Widen the native Steam bridge — more interface proxies, scan-derived eligibility** — 30/30 plans; verified 7/7 (done-when met via Phase 53)
- [x] **Phase 52: Bridge-backed steamclient.dll for SteamStub titles** — 37/37 plans; verified 7/7 against the amended done-when (Grim Dawn menu delivered by Phase 56)
- [x] **Phase 53: Steam bridge coverage: modern-SDK exports, flat API** — 20/20 plans; verified (10 of 18 census titles, majority)
- [x] **Phase 54: No authenticated Steam logon at launch, browse or Play** — 14/14 plans; verified 6/6
- [x] **Phase 55: Steam bridge callback delivery for the web-API auth ticket** — 7/7 plans; verified 10/10
- [x] **Phase 56: Bridge steamclient-layer DRM mode for SteamStub titles** — 34/34 plans; verified 2/2
- [x] **Phase 57: Opt-in known-fix sharing via relay** — 12/12 plans; verified 6/6
- [x] **Phase 58: Steam bridge multiplayer** — 37/37 plans; verified 7/7 (M-01..M-07, caveats recorded)
- [x] **Phase 59: Steam engine fallback when CrossOver is unavailable** — 53/53 plans; verified 13/13 (1 override)
- [x] **Phase 60: Steam overlay in bridged games on macOS** — 20/20 plans; verified 6/6

</details>

<details>
<summary>✅ v0.10 Foundations (Phases 47, 61–81) — SHIPPED 2026-11-20 (audit `tech_debt`, 17/17 requirements, 26/26 phases verified, 72/74/81 closed human_needed; override closeout: 210 open artifacts acknowledged, 140 v0.8 evidence-table rows left open)</summary>

**v0.10 — Foundations** — backend DI and module state to zero, IPC schemas and versioned stores, GlobalStateV2 and the GameInfo split, the Steam stack in Rust (scanners, depot, file formats, CM client, polls), Steam game updates, the theme editor, IsThereAnyDeal search, restart-on-Play and the v0.9 audit debt. Audit: `milestones/v0.10-MILESTONE-AUDIT.md`.

- [x] **Phase 61: Unified macOS engine for all stores** — 27/27 plans (20 + 7 gap closure); re-verified 22/22, operator approved 2026-11-07 (completed 2026-11-07)
- [x] **Phase 62: Module boundaries and decomposition** — 23 plans (21 + 2 gap closure); complete (completed 2026-11-07)
- [x] **Phase 63: Rust migration pattern and executable scanners** — 14 plans; planned (completed 2026-11-07)
- [x] **Phase 64: UI to edit themes** — 11 plans (10 + 1 gap closure); re-verified 8/8 after CR-01 closure (completed 2026-11-20)
- [x] **Phase 65: Steam store manager decomposition, continued** — 20/20 plans complete; Phase 61 closed 2026-11-07 — unblocked, D-11 (completed 2026-11-08)
- [x] **Phase 66: Backend dependency injection replacing module-level singletons** — 9 plans; planned; split 2026-11-10 into 66 (foundation) + 66.1–66.3 (completed 2026-11-09)
- [x] **Phase 66.1: Backend DI — stores, store managers, flow registrations and launcher** — 37 plans; complete (7/8 live UAT, item 5 blocked pre-existing) (completed 2026-11-10)
- [x] **Phase 66.2: Every backend spawn through the process runner, then the `child_process` ban** — 12 plans; planned (completed 2026-11-10)
- [x] **Phase 66.3: Backend module state to zero, then the live macOS smoke** — 18 plans; planned; split 2026-11-11 into 66.3 (shim, config, D-05 owners, static holders) + 66.4 (D-66.3-04) (completed 2026-11-11)
- [x] **Phase 66.4: Backend module state long tail, the census-to-test flip, then the live smokes** — 25 plans (2 gap closure for G-66.4-W2); planned (completed 2026-11-14)
- [x] **Phase 67: Schema validation at the sidecar IPC boundary** — 20 plans in 14 waves; planned 2026-11-07 (completed 2026-11-07)
- [x] **Phase 68: Versioned persisted stores and migrations** — 11 plans; planned (completed 2026-11-08)
- [x] **Phase 69: Consolidate frontend state onto GlobalStateV2** — 26/26 plans; complete (completed 2026-11-14, human UAT 3/3, security 63/63 closed)
- [x] **Phase 70: Split GameInfo into shared and per-store shapes** — 22 plans executed (16 + gap closure 70-17..70-22); re-verification passed 2026-11-14, G1–G3 closed; review follow-ups WR-01/02/03 open in 70-REVIEW.md (completed 2026-11-14)
- [x] **Phase 71: Rust shell module decomposition** — 20 plans; complete (completed 2026-11-09, gaps closed by 71-19/71-20)
- [x] **Phase 72: Renderer trust boundary and process hardening** — 0 plans; not started (completed 2026-11-08)
- [x] **Phase 73: Steam depot download pipeline in Rust** — 21 plans; complete (completed 2026-11-10)
- [x] **Phase 74: Steam game updates** — 36 plans (4 gap-closure rounds); live gate passed 2026-11-14 (UAT 29-30), review WR-01/WR-02 deferred to todos (completed 2026-11-14)
- [x] **Phase 75: Steam local file formats in Rust** — 35 plans in 20 waves; planned 2026-11-14 (completed 2026-11-14)
- [x] **Phase 76: Engine-correct bottle for DRM-mode launches (v0.9 audit S9)** — 5 plans in 3 waves; gap closure 76-03..05 verified live (UAT 6-8) (completed 2026-11-17)
- [x] **Phase 77: Runtime hardening from the v0.9 review debt** — 3 plans in 2 waves; planned (completed 2026-11-16)
- [x] **Phase 78: Verification records and test health after v0.9** — 5 plans in 2 waves; planned (completed 2026-11-17)
- [x] **Phase 79: Rust CM client replacing steam-user and steam-session** — 44 plans in 21 waves; planned (spike 085 gate satisfied) (completed 2026-11-15)
- [x] **Phase 80: Steam install, uninstall and update polling state machines in Rust** — 33 plans; planned (completed 2026-11-16)
- [x] **Phase 81: Unify the Steam restart hold into restart-on-Play** — 20/20 plans; human_needed 14/15, UAT item 12 deferred by operator (completed 2026-11-20, override closeout)
- [x] **Phase 47: Migrate aggregated store search from CheapShark to IsThereAnyDeal** — 22 plans (13 + 5 gap closure from UAT 2026-11-18 + 4 from UAT 2026-11-19); ITAD gates closed 2026-11-12; planned 2026-11-14 (moved from v0.8) (completed 2026-11-19)

</details>

**🚧 v0.11 Node Sidecar Retirement** (planned 2026-11-17; current since 2026-11-20; requirements `REQUIREMENTS-v0.11.md`)

- [x] **Phase 82: Guardrails, hygiene and shared safety primitives** — 20/20 plans (16 + 4 gap closure); completed 2026-11-21
- [x] **Phase 83: Native seam, gamelib-core and process/shutdown contract** — 11/11 plans; completed 2026-11-21
- [x] **Phase 84: Logger** — 18/18 plans (11 + 7 gap closure); completed 2026-11-22
- [x] **Phase 85: Store host, config and versioned migrations** — 25/25 plans in 20 waves (the D-03 deletion split into four plans for context budget); completed 2026-11-22
- [x] **Phase 86: Pure leaf services** — 27/27 plans in 21 waves (26 + 1 gap closure); completed 2026-11-23
- [x] **Phase 87: Engine, Wine and tools** — 59 plans in 38 waves; planned 2026-11-23 (executes after Phase 86 closes)
- [x] **Phase 88: Launch scaffolding and known fixes** — 17/17 plans in 14 waves; completed 2026-11-25 (SVC-03 part 1 of 4; split 2026-11-25, 88-CONTEXT D-30)
- [x] **Phase 88.1: Launch builders and prepare steps** — 24/24 plans (20 in 15 waves + 4 gap closure for CR-01); completed 2026-11-28, re-verified passed 8/8 after gap closure (SVC-03 part 2 of 4; D-30)
- [x] **Phase 88.2: Command runner and game processes** — 31/31 plans (25 in 18 waves + 6 gap closure for G-88.2-1, G-88.2-2); completed 2026-11-28, UAT complete and re-verified passed 13/13 after gap closure (SVC-03 part 3 of 4; D-30)
- [x] **Phase 88.3: Launch funnel, re-adoption and the live gate** — 22/22 plans in 16 waves; completed 2026-11-30, UAT 15/16 passed (test 12 deferred), re-verified passed 4/4 after two code-review fix rounds (SVC-03 part 4 of 4; real Windows and Linux titles carried to Phase 99)
- [x] **Phase 89: Steam library state** — 21/21 plans in 17 waves; completed 2026-11-29, verified passed 4/4 (STM-01); live checks carried to the Phase 90.2 gate (D-14)
- [x] **Phase 90: Steam services and TypeScript depot path** — complete 2026-12-03, live gate items deferred to 90.2 (D-03) (session, sign-in and redeem; split 2026-11-24, 90-CONTEXT D-01)
- [x] **Phase 90.1: Steam install, update, uninstall and the depot path** — 29/29 plans (28 in 12 waves + gap closure 90.1-29 for G-90.1-2); completed 2026-12-08, re-verified passed 12/12 (STM-02 part 2)
- [x] **Phase 90.2: Steam launch, Mac Steam adoption and the router** — 41/41 plans in 13 waves plus 4 gap waves; completed 2026-12-08, verified passed 4/4 (STM-02 part 3); Gate (90.2): passed 6/6 (first run 3/6 on v0.15.0, gaps re-run 5/5 on v0.15.1 and v0.15.2)
- [x] **Phase 90.3: Steam install, uninstall and launch defect fixes** — 11/11 plans; UAT, Nyquist validation and security verified (completed 2026-12-07)
- [x] **Phase 90.4: Steam redundant-work and consistency tidy-up** — 14/14 plans; UAT gaps G-90.4-1, -2 and -5 closed by 90.4-09 to 90.4-14; verified 2026-12-10
- [x] **Phase 90.5: Steam quirk fixes** (completed 2026-12-21)
- [x] **Phase 91: Epic (legendary) runner** — 24/24 plans executed; UAT gap G-91-1 closed on three-OS CI 2026-12-08; UAT 5/5 (live gate on signed v0.15.5, Windows host check); secure 82/82; re-verified 8/8 2026-12-12 (split 2026-11-28, `91-CONTEXT.md` D-09/D-21; 91.1 shares the CONTEXT)
- [x] **Phase 91.1: Epic sign-in, launch hooks and native channels** — 26/26 plans executed; UAT gaps G-91.1-3 and G-91.1-4 closed by 91.1-25 and 91.1-26; verified 2026-12-09 (split 2026-12-08 at the Rust/TS boundary; 91.2 runs the 91 live gate)
- [x] **Phase 91.2: Epic stub cut-over, TS deletion and the live gate** — 37/37 plans executed; live gate passed 6/6 on signed v0.15.5; gap round 33-37 closed CR-30; verified 2026-12-12 (runs the 91 live gate)
- [x] **Phase 92: GOG runner (Rust side)** — completed 2026-12-15, 36/36 plans (split 2026-11-27, `92-CONTEXT.md` D-01; re-split 2026-12-11, D-20; 92.1 and 92.2 share the CONTEXT)
- [x] **Phase 92.1: GOG cut-over and TS deletion** — completed 2026-12-15, 18/18 plans (D-20; two pre-92 CI reds carved out, STO-02 stays Pending until the 92.2 gate)
- [x] **Phase 92.2: Amazon, sideload and sign-in probe, Rust side** — completed 2026-12-20, 37/37 plans (was 92.1 before D-20)
- [x] **Phase 92.3: Amazon and sideload cut-over, ManagerHooks deletion and the gate** — completed 2026-12-20; planned 2026-12-16: 21 plans in 11 waves (unattended run; live checks left pending for the operator)
- [x] **Phase 93: Download manager** — completed 2026-12-27, 22/22 plans; UAT 10/10 (upgrade, bridge and CI checks closed from 98.5 and 99; the cancelled-update dialog check kept as a todo)
- [x] **Phase 94: Humble Bundle and shortcuts** — 37/37 plans (32 in 18 waves + 5 gap closure 94-33..37 for CR-01, WR-04/05); completed 2026-12-08, re-verified passed 6/6, UAT item 6 passed live on signed v0.15.3 (SVC-04, SVC-05; D-01, D-02)
- [x] **Phase 95: Steam bridge install** — complete 2026-12-09: 22 plans (15 in 8 waves, plus 7 UAT gap-closure plans); no live gate (D-05)
- [x] **Phase 95.1: Shared-redistributable runner and per-game bridge bottle removal in Rust** — complete 2026-12-17: 22 plans (21 in 13 waves, plus gap-closure plan 95.1-22 for G-95.1-1 / WR-01); re-verified passed 8/8, security threats_open 0
- [x] **Phase 95.2: Bridge install runs in Rust** — complete 2026-12-09: 18 plans (16 in 8 waves, plus 2 UAT gap-closure plans); UAT 6/6, security threats_open 0
- [x] **Phase 95.3: Bridge update, verify and uninstall in Rust, final deletion and live gate** — complete 2026-12-10: 24 plans (21 in 15 waves, plus 3 live-gate gap-closure plans); live gate passed (Avernum 6 + The Planet Crafter), STM-03 complete, security threats_open 0
- [x] **Phase 96: Steam bridge launch and bottle lifecycle** — completed 2026-12-10 (split 2026-12-10 into 96 / 96.1 / 96.2 / 96.3 / 96.4, `96-CONTEXT.md` D-01; the sub-phases share the CONTEXT, and 96.4 runs the live gate)
- [x] **Phase 96.1: Bridge bottle lifecycle in Rust** — completed 2026-12-11
- [x] **Phase 96.2: Bridge launch session in Rust** — completed 2026-12-11
- [x] **Phase 96.3: Bottled Steam fallback in Rust** — completed 2026-12-12
- [x] **Phase 96.4: Bridge launch cutover, TS deletion and live gate** — completed 2026-12-13
- [x] **Phase 97: Steam bridge DRM mode, overlay and known fixes** — split 2026-12-13 into 97 / 97.1 / 97.2 / 97.3 (`97-CONTEXT.md` D-01; the sub-phases share the CONTEXT, and 97.3 runs the live gate)
- [x] **Phase 97.1: Steam bridge clone core and DRM mode in Rust**
- [x] **Phase 97.2: Steam bridge overlay and session reactions in Rust**
- [x] **Phase 97.3: Steam bridge cutover, TS deletion and live gate** (completed 2026-12-18)
- [x] **Phase 98: Shell cutover** — complete 2026-12-23 (13 plans; verification passed, live gate run at 98.5; wake-lock gap fixed in cf284bd121). Split 2026-12-17 into 98 / 98.1 / 98.2 / 98.3 / 98.4 / 98.5 (operator-approved; the sub-phases share `98-CONTEXT.md`, the sidecar keeps running until 98.5, and 98.5 runs the live gate)
- [ ] **Phase 98.1: Shell cutover — settings, engine facts and shortcuts** — planned (17 plans)
- [x] **Phase 98.2: Shell cutover — Play, refresh and game management** — complete 2026-12-23 (25 plans; verification passed, Play/Stop gap G-98.2-1 accepted open as todos, Windows checks moved to Phase 99)
- [x] **Phase 98.3: Shell cutover — bridge install and maintenance orchestrator** — complete 2026-12-21 (16 plans; live checks wait for the 98.5 gate)
- [x] **Phase 98.4: Shell cutover — sign-in capture, links, quit and boot** — complete 2026-12-21 (13 plans; live checks wait for the 98.5 gate)
- [x] **Phase 98.5: Shell cutover — sidecar off, TS deletion and live gate** — complete 2026-12-23 (40 plans; verification passed, 12 live-gate gaps accepted open as todos)
- [x] **Phase 99: Sidecar deletion** — complete 2026-12-27 (27 plans; verification passed, 0.16.0 and 0.16.1 published; four live checks of the unreleased update fixes wait for the next release, 99-UAT 96 to 99)
- [ ] **Phase 100: Game page without the ⋮ menu**
- [ ] **Phase 101: Steam Verify & Move install**

## Phase Details

Phase details for every phase through 50 live in the archived roadmap, `milestones/v0.8-ROADMAP.md`
(`## Phase Details` for phases 1–9, `## v0.2 Phase Details` … `## v0.8 Phase Details`); phases
51–60 are in `milestones/v0.9-ROADMAP.md` (`## v0.9 Phase Details`); phases 47 and 61–81 are in
`milestones/v0.10-ROADMAP.md` (`## v0.10 Phase Details`). New phases
for the next milestone are added below this line by `/gsd-phase`.

## Parked / Superseded Phases

### Phase 22: Steam Game Families (multiple bottle configurations)

**Status:** ⛔ SUPERSEDED 2026-07-21 by Phase 24 (permanent — will not be unparked). See `.planning/milestones/v0.8-phases/22-multiple-steam-bottles/PARKED.md` (moved there by the v0.8 archive on 2026-10-16) and commit `b40aa6d8`.
**Plans:** 8 written, 0 executed — all artifacts retained, nothing deleted.

**Why:** Phase 22 existed to let a user group macOS Steam games into "families," each backed by its own dedicated CrossOver bottle with its own Steam client/login/Wine version, working around the fact that the Phase 17 single-bottle foundation shared one bottle for every macOS Steam game. Phase 24 shipped a native `steam_api` proxy instead: a drop-in shim in a single shared bridge bottle talks out-of-process to the real native macOS Steam client. For a bridge-routed game there is no bottled Windows Steam client to configure per family, so the per-family bottle matrix Phase 22 was designed to manage has nothing to manage on that path. **That path is narrow, though (corrected 2026-10-16):** `isBridgeEligible()` (`steam/games.ts`) requires membership of `bridge/bridge-allowlist.json`, which holds two games (Avernum 5 and 6). Every other bottle-eligible macOS Steam game still falls through to the Phase 17 path — the Windows Steam client inside the one shared `GameLibSteam` bottle — so the single-bottle limitation Phase 22 addressed is still live for nearly the whole bottled library. The bridge itself also uses one shared bottle (`DEFAULT_BRIDGE_BOTTLE_NAME`); that was a planning choice in `24-04-PLAN.md` that stretched D-03 (one shared helper *process*) to the bottle, not an operator decision. The supersession stands because the intended fix is to widen the bridge and give bridge games their own bottles, not to multiply Steam-client bottles; see todos `2026-10-16-widen-the-native-steam-bridge-beyond-two-games` and `2026-10-16-bridge-games-should-each-get-their-own-bottle`. This was anticipated: the bridge was already recorded in STATE.md as "Phase 22's preferred successor" before Phase 24 was executed.

**Goal (as originally scoped, never executed):** Let a user group macOS Steam games into "families" — each family backed by its own dedicated CrossOver bottle with its own Steam client, login, and Wine/CrossOver version — so games that need a different configuration can get one, instead of every macOS Steam game sharing the single Phase 17 bottle.
**Depends on (as scoped):** Phase 17 (dedicated Steam bottle foundation) and Phase 18 (bottle-eligibility routing). Independent of the Phase 20/21 lines.
**Requirements**: TBD (never minted — SPEC.md never locked)

**Plans (unexecuted):**

- [ ] 22-01-PLAN.md — Reshape SteamBottleConfig → families/assignments + thread explicit bottleName through bottle.ts primitives
- [ ] 22-02-PLAN.md — families.ts service: zero-loss migration, CRUD, resolveFamilyForApp, naming rules
- [ ] 22-03-PLAN.md — Cross-family ACF reconciliation + poller: scan all families, tag bottleName
- [ ] 22-04-PLAN.md — Resolver-first routing in games.ts across all four bottle-eligible methods
- [ ] 22-05-PLAN.md — Fold single-bottle IPC into the family group + wire startup migration
- [ ] 22-06-PLAN.md — Parameterize the guided-setup store/component by bottleName
- [ ] 22-07-PLAN.md — Install-time family picker + gate both install chokepoints
- [ ] 22-08-PLAN.md — "Steam Families" Settings section: create/rename/set-wine/guarded delete

**Not revivable — salvage means a NEW phase:** this phase is permanently superseded and will not be executed. The parts that could still have value are the ones *not* about bottle multiplicity — chiefly any per-game launch-configuration UI and the Steam game-families data model itself. If either is wanted, scope it as a new phase derived against the bridge architecture; do not resume these plans. Bridge scope limits that might reopen adjacent work are tracked in Phase 24's own artifacts (`24-UAT.md`, `24-SECURITY.md`) and the `spike-findings-gamelib` skill — notably that the bridge currently proxies only ISteamUser + ISteamFriends, so games needing more interfaces (Utils/Apps/UserStats/RemoteStorage/Matchmaking/Networking) are out of scope until those proxies are built.

### Phase 9: Quality Gate

**Status:** ⛔ SUPERSEDED 2026-11-11 (permanent — will not be executed). Never started: no phase directory, no plans. Requirement QA-01 is closed as superseded, not satisfied.
**Why:** The phase was a formal Nyquist validation pass over the v0.1 (AUTH-01..05, LIB-01..04, GAME-01..04, BRAND-01) and v0.2 phases. Those phases shipped on Electron; the Rust/Tauri rearchitecture and the Electron cutover (Phases 34–35), and the decomposition and Rust-migration phases since, rewrote most of the code it would have validated, so a pass over the original phases would check code that no longer exists.
**Superseded by:** Phase 35's blocking live gate (21/21 PASS, verified 17/17 against a genuine release artifact); Phase 38's Windows/Linux hardware and controller UAT gates; and the per-phase `*-VERIFICATION.md` / `*-UAT.md` record of every phase since. The v0.2 milestone audit's QA-01 gap (`v0.2-MILESTONE-AUDIT.md`) is closed by this decision.
**Not revivable — salvage means a NEW phase:** if a regression sweep of the original requirement IDs against the current app is wanted, scope it as a new phase against the Tauri app.

### Phase 34.7: Epic device-auth single sign-in path

**Status:** ⛔ SUPERSEDED 2026-11-11 (was ⏸ ON HOLD since 2026-08-22). Never planned: 0 plans; the archived directory `milestones/v0.8-phases/34.7-epic-device-auth-single-sign-in-path/` is empty. Full history is in `milestones/v0.8-ROADMAP.md` under this phase.
**Why:** The phase would have made Epic device-auth (SIDLogin) the only sign-in path and deleted the embedded login, on the 2026-08-05 finding that Epic's Talon anti-bot 403 made the embedded WebKit login permanently unusable under Tauri. The pristine (zero-injection) WKWebView login window later defeated that 403, and quick `260822-r3g` (commit `1431b4c03`) restored the embedded login as the primary tile with SIDLogin as the alternative. The premise no longer holds.
**Nothing owed:** both residuals were re-homed to Phase 34.6 on 2026-08-22 — the Epic / `egsSync` / legendary save-sync live checks (34.5 UAT tests 11–13) and the Epic leg of Phase 35's dependency; the device-auth consolidation leg was withdrawn.
**Revival trigger:** if Epic's 403 returns on the embedded login, scope a NEW phase for a device-auth single path against the then-current app; do not resume this entry.

## Backlog

Phase 999.1 (cross-store signed-out / offline mode) was promoted to Phase 49 on
2026-10-08; its full text now lives under that entry.

### Phase 999.2: x86 shim coverage — flat C API and current interface versions (BACKLOG)

32-bit titles that need the flat API get the shim withheld by design (D-53-09 deferred x86):
`classifyUnservableInterfaceVersions` reports their versions as blocking, so
`placeShimForGame` leaves the game's own `steam_api.dll` in place and the launch runs with no
helper.

**Already landed (quick 261120-rdo, 2026-11-20):** x86 `CreateInterface`, the modern
`SteamInternal_*` family plus `SteamAPI_GetHSteamUser`/`GetHSteamPipe`, manifest-backed x86
null objects, and x86 service of the versions Amnesia (57300) and Low Magic Age (576770)
request. Amnesia is bridge-verified.

**Remaining scope (the flat tier)** is all-or-nothing, because Steamworks.NET's
`CSteamAPIContext.Init` fails on the first NULL lookup:
1. Generator: `meta/gen_vtables.ts` emits about 900 x86 flat `SteamAPI_ISteam*` exports
   through `__thiscall` slot casts, keeping the D-53-07 NULL flat-lookup contract.
2. Widen about 14 interface versions to x86 (SteamClient020, SteamMatchGameSearch001,
   SteamNetworking006, …), and extract or check 2–5 more (STEAMREMOTESTORAGE014, STEAMUGC014,
   NetworkingSockets/Utils, GameServer013). Each needs i386 `stackBytes` manifests.
3. Port the x86 `SteamAPI_ManualDispatch_*` family and add the bare `SteamClient` export
   (both found missing in quick 261121-ley).
4. Generate the x86 export list in place of the hand-pinned `SHIM_EXPORTED_SYMBOLS`, update
   `shimCoverage.ts` and the census, then run the live gate.

**Research step first:** how the old instance-pointer-first flat convention and
`ManualDispatch` behave on x86 under Wine. Source todo:
`.planning/todos/pending/2026-10-25-x86-shim-modern-sdk-and-flat-api-parity-deferred.md`
(items a–e, the 2026-11-20 measurement and the 261121-ley diagnosis).

**Promotion trigger:** a second x86 title that needs the flat API appears in `pnpm bridge-census`,
or this is picked from the backlog.

**Acceptance title:** Cat Quest (593280, 32-bit Mono Unity, Steamworks.NET), at the strict
verified bar: shim HELLO plus a clean game Steam-init line in its `error.log` /
`output_log.txt`. Diagnoses: `.planning/debug/resolved/cat-quest-shim-withheld.md` and quick
`261121-ley` (the 2026-11-20 no-HELLO baseline was a withheld shim).

**Second acceptance title:** Undertale (391540, GameMaker 1.4 x86 runner, runtime-loaded
`steam_api.dll`). The runner resolves `SteamAPI_InitSafe`, `SteamAPI_GetHSteamPipe` and
`SteamAPI_GetHSteamUser` by name. Since quick 261120-rdo the x86 shim exports the last two,
but not `SteamAPI_InitSafe`, so init still never reaches the shim and HELLO is never sent.
Adding `SteamAPI_InitSafe` is a small item and may be worth splitting out ahead of the flat tier. The shim is now withheld for this shape (original restored from
`.gamelib-orig`, direct launch, no helper), not bridged, so it is **not verified**. Same strict
bar as Cat Quest: shim HELLO plus a game-originated bridge call. Diagnosis:
`.planning/debug/resolved/undertale-shim-placed-no-hello.md`.

**Adjacent, deliberately NOT folded in:** confirming that `APPLE_CERTIFICATE`,
`APPLE_CERTIFICATE_PASSWORD` and `APPLE_SIGNING_IDENTITY` are enrolled as repo secrets — without
them `.github/workflows/release-tauri.yml` ships unsigned, giving each release a fresh code
identity so the macOS Keychain ACL never matches and users get re-prompted on every update. That
is the actual lever on prompt *quantity*, it is independent of this phase, and it should not wait
on it.

## v0.11 Phase Details

Milestone v0.11 Node Sidecar Retirement. Planned 2026-11-17 alongside v0.10; starts when v0.10 closes. Requirements: `REQUIREMENTS-v0.11.md`. Research: `research/v0.11/SUMMARY.md`. Rules that apply to every port phase: the phase's last plan deletes the TypeScript it replaced and its sidecar channel registrations; any `GAMELIB_<SLICE>=rust|ts` fallback flag is removed in the same phase unless a named fallback window is recorded in the phase's plan; live gates are authored before coding; golden traces are recorded from TS before porting.

**Lanes** (set 2026-11-24 from the research's own dependency rules and a check of the TS imports; each lane runs in its own worktree):

- **Lane A — Steam (sets the pace):** 87 → 88 → 88.1 → 88.2 → 88.3 → 89 → 90 → 90.1 → 90.2 → 95 → 96 → 97
- **Lane B — runners:** after 88.3: 91 → 91.1 → 91.2 → 92 → 92.1 → 92.2 → 92.3 → 93 (93 also waits for 90.1, because the download queue calls Steam install code: `cancelDelete`, `queueHeadRevalidation`, `gameRequirements`)
- **Lane C — Humble and shortcuts:** 94, startable now (Humble imports only Steam *types*; shortcuts use `process/context` and the Rust steamfiles)
- **Join:** 98 after 93, 94 and 97; then 99.

Rules for lanes running side by side: give each lane its own worktree and STATE position (`/gsd-workstreams`, or snapshot and restore STATE.md and state.json around phase.complete and plan-phase); commit planning files with `--files`; rebase onto main before each phase's deletion plan, because every port phase edits the channel manifest, `relay_commands.rs`, `Cargo.lock` and `EXPECTED_LOCKFILE_CRATE_NAMES`.

### Phase 82: Guardrails, hygiene and shared safety primitives

**Goal**: The backend test suite is trustworthy and the shared safety rules exist before any code is ported, so no later slice can fail open, delete a sibling game, or pass a drift gate vacuously.
**Requirements**: FND-01, FND-02
**Depends on**: Nothing (first v0.11 phase; starts when v0.10 closes)
**Research flag**: Standard
**Success Criteria** (what must be TRUE):
  1. `pnpm test` runs every backend suite green, or each previously red suite is retired with a recorded reason in a ledger; no suite is left on a known-red list
  2. The IPC census and flow-registration census gates fail when their input set is empty or truncated (a deliberate empty-input test proves they cannot pass vacuously)
  3. Uninstalling a game, removing a bottle or resetting a store refuses with a visible error when the guarding check returns "unknown" (one injected-rejection test per guard)
  4. Uninstalling a game never deletes a sibling game co-installed beside it, proven by an adversarial path table (nested installdir, `.\x`, `C:\x`, UNC, symlink, case, NFC/NFD) on macOS, Windows and Linux
  5. The `utils.ts` and `bootstrap.ts` responsibility inventory and the milestone-wide state-ownership table are committed, and the zero-risk deletions (type-only files, dead exports, `legendary/commands/*`, `CI=e2e` mocks; `fileStore.ts` only after the live-or-dead check) are gone

**Plans:** 20/20 plans complete (16 + 4 gap closure)

Plans:
**Wave 1**
- [x] 82-01-PLAN.md — Re-measure the red set from a clean worktree, fix the jest reds and the D-20 Rust CI reds, open 82-TEST-LEDGER.md
- [x] 82-02-PLAN.md — Floor + empty-input guards on every census-style gate (D-05)
- [x] 82-03-PLAN.md — gamelib-safety + gamelib-testutil crates, adversarial path table, TS wire mirror, first CI step, README rules

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 82-04-PLAN.md — Delete fileStore.ts after the live-or-dead check; D-05 guard on diPhaseGates
- [x] 82-05-PLAN.md — Shell arms + IPC contract + fail-closed rustSafety adapter, known installs, protected roots, test tooling
- [x] 82-06-PLAN.md — Refusal notice vertical slice (FrontendMessage, store, toast, i18n)
- [x] 82-13-PLAN.md — Delete proxy-types.ts and the dead src/backend exports/types, lowering the knip baseline
- [x] 82-14-PLAN.md — utils.ts/bootstrap.ts responsibility inventory and the milestone-wide state-ownership table

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 82-07-PLAN.md — Guard uninstall pre-flight, prefix, GOG, sideload (D-22) and resetHeroic
- [x] 82-08-PLAN.md — Guard Steam bridge uninstall and per-game bridge bottle removal

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 82-09-PLAN.md — Guard Steam bottle-direct uninstall, copy removal and cancel-delete; Steam delete gate
- [x] 82-10-PLAN.md — Delete the gogdl CI=e2e stub end to end (tracer for the e2e surface)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 82-15-PLAN.md — Delete the legendary and nile CI=e2e stubs and the TestSync kind

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 82-16-PLAN.md — Remove the remaining CI === 'e2e' branches; e2eSurfaceGone zero-hit gate

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 82-11-PLAN.md — Final clean-worktree proof (explicit provenance), push checkpoint, three-OS CI proof

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 82-12-PLAN.md — Per-suite retirement decisions (D-03) and ledger close

**Gap closure** *(82-VERIFICATION.md gaps 1-4; review CR-01, WR-01, WR-03, WR-04, WR-07, WR-08; planned 2026-11-20; run with `/gsd-execute-phase 82 --gaps-only`)*
- [x] 82-17-PLAN.md — gamelib-safety: an absent trust root is judged at its nearest existing ancestor (CR-01/WR-01), an empty trustRoot is unknown (WR-04), lexical rows cannot pass vacuously (WR-08), shared trust-root contract fixture (gap closure, wave 1)
- [x] 82-18-PLAN.md — Raw-delete detector sees member calls on any receiver and opaque options, gates portable to Windows (WR-07); safety_remove_tree unbounded (WR-03) (gap closure, wave 1)
- [x] 82-19-PLAN.md — Fake safety transport models trust roots and is pinned to the crate by the shared contract; GOG and cancel absent-folder tests; review dispositions and deferred-findings todo (gap closure, wave 2)

**Gap closure, UAT re-test** *(82-UAT.md G-82-2-r2: sharedRedistInstall installer-timeout flake in Test run 44850161668; planned 2026-11-21; run with `/gsd-execute-phase 82 --gaps-only`)*
- [x] 82-20-PLAN.md — Installer-timeout waits bounded by real time (clock captured before fake timers), not by setImmediate turn count; slowed-path RED/GREEN + mutant proof, contention soak, ledger record (gap closure, wave 1)

### Phase 83: Native seam, gamelib-core and process/shutdown contract

**Goal**: Rust can serve a renderer channel natively with the sidecar as fallback, and quitting or killing GameLib leaves no orphaned helpers, so every later slice is a leaf over a stable Rust substrate.
**Requirements**: FND-03, FND-04
**Depends on**: Phase 82
**Research flag**: Needs research-phase and spike (send-kind channel ordering through `SidecarSendQueue`, invoke/send interleave, `[GAMELIB_IPC_INVALID_CHANNEL]` behaviour)
**Success Criteria** (what must be TRUE):
  1. One real shell-only channel is served by the native router with the sidecar still present as fallback, and a test fails if any channel has zero or two owners
  2. A renderer call with malformed or unknown arguments to a native channel is rejected in Rust with a negative test per migrated channel (the Phase 72 trust boundary holds), and the IPC schema diff gate fails on an unreviewed channel change
  3. Quitting GameLib, and SIGKILL of the parent, leaves no orphaned helper process on macOS, Windows and Linux (launched games excepted), proven on all three OS legs
  4. `gamelib-core` (paths, emitter, clock, `ProcessRunner`, `Shutdown` token) and `gamelib-proc` kill-tree exist, and the TS shim the first migrated channel used is deleted in this phase

**Plans:** 11/11 plans complete

Plans:
**Wave 1**
- [x] 83-01-PLAN.md — Live macOS Force Quit gate contract and Structural Reachability Review, authored before code (run by 83-11)
- [x] 83-02-PLAN.md — gamelib-core: Clock/ProcessRunner hoist, Paths, FrontendEmitter, Shutdown with the 5 s / 1.5 s exit budget
- [x] 83-03-PLAN.md — Native invoke seam: getHeroicVersion served in Rust from the channel manifest; its TS deleted

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 83-04-PLAN.md — gamelib-proc: spawn classes, kill-tree, ChildSet, per-helper Windows Job, ProcRunner, stand-in harness (graceful leg)
- [x] 83-05-PLAN.md — Seam gates: IPC schema snapshot diff gate, one-owner census, *PortComplete template, version parity

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 83-06-PLAN.md — Native send seam: openExternalUrl FIFO slice queue and Rust URL check; its TS deleted; open_external command deleted (D-17)
- [x] 83-07-PLAN.md — Unix reaper, SIGKILL legs, negative control and Node stand-in leg

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 83-08-PLAN.md — Shell SIGKILL wiring: reaper mode and start, sidecar group registered, Windows Job and Rust helpers via gamelib-proc, D-15 recorded

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 83-09-PLAN.md — One exit deadline: handle_exit on run_exit, shutdown_child via gamelib-proc, gates rewritten, D-14 convention

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 83-10-PLAN.md — Phase proof: clean-worktree gates, push checkpoint, three-OS CI proof
- [x] 83-11-PLAN.md — Run the live macOS gate (Force Quit, graceful quit, reaper visibility, native channels)

### Phase 84: Logger

**Goal**: Logging is owned by Rust with the same format, files, rotation and redaction, so every later slice logs through one native writer.
**Requirements**: FND-05
**Depends on**: Phase 83
**Research flag**: Standard
**Success Criteria** (what must be TRUE):
  1. A before/after golden comparison shows `gamelib.log` and the per-prefix files keep their line format, location, rotation and 0600 mode, and renderer log messages are still redacted
  2. Log upload, delete-uploaded and "show in folder" work from the UI against the native logger
  3. Diagnostics from steam-vent and reqwest appear in the log, and a repeating error is rate-limited rather than flooding the file
  4. The TS logger is reduced to a fire-and-forget forwarder, and the shell's second log path (`shell_diag`) and the TS log registrations are deleted

**Plans:** 18/18 plans complete (7 gap-closure plans 84-12..84-18 added 2026-11-22 from UAT); original 11 in 9 waves; planned 2026-11-21, consolidated from 14 the same day, then the consolidated 84-06 and 84-07 each split in two to stay inside the per-plan context budget; executes only after Phase 83 closes (83-11 live gate passed, D-02)

Plans:
**Wave 1**
- [x] 84-01-PLAN.md — Before any code: golden from the real TS writer, shared `log` frame vectors, and the live macOS gate contract (84-HUMAN-UAT.md, run by 84-11)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 84-02-PLAN.md — `gamelib-log` crate (format, writer, every target, 0600 per D-18, frame contract, renderer sanitiser), log paths and minimal StoreHost (D-09) in gamelib-core, CI wiring

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 84-03-PLAN.md — Tracer: sidecar `logInfo` → `kind:"log"` frame → native writer → gamelib.log; bounded TS forwarder with calibrated batching; EOF flush

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 84-04-PLAN.md — Runner, per-game and gog-redist logs through the native writer (facade, with the import codemod in the same typechecking commit); gamelib.log rate limiter
- [x] 84-05-PLAN.md — Native router widened; logError/logInfo/showLogFileInFolder/getLogContent and upload (reqwest on StoreHost) in Rust

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 84-06-PLAN.md — Uploaded list and delete-uploaded in Rust; TS uploader, logger flow registration and uploadedLogs slice deleted (uploadedLogs has one owner); COVERAGE.md

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 84-07-PLAN.md — TS logger internals and the oracle deleted behind the red-first `loggerPortComplete` gate; paths.ts and the containment kit's logger/paths element retired

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 84-08-PLAN.md — `shell_diag` → `shell_log` into gamelib.log; tracing Layer + `log` bridge, `GAMELIB_LOG_LEVEL`; steamcm forwarder deleted; `loggerPortComplete` Rust half

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 84-09-PLAN.md — run_exit `FinishContext` and the final flush inside the 5 s budget (D-13 as amended, D-21); docs that describe the old sinks corrected

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 84-10-PLAN.md — Clean-worktree proof, push checkpoint, three-OS CI proof
- [x] 84-11-PLAN.md — Run the live macOS gate

**Gap closure** *(from 84-UAT.md: G-84-1, G-84-3, G-84-4; planned 2026-11-22)*

**Wave 1**
- [x] 84-12-PLAN.md — WR-03 store persist never truncates the live file; WR-07 store the parsed paste URL (isolated for Phase 85 plan 85-09)
- [x] 84-13-PLAN.md — Amend live-contract items 4, 7 and 8 and re-score from existing captures (G-84-3)
- [x] 84-14-PLAN.md — Golden `tokenise` Windows path fix (G-84-1); WR-04, IN-01, IN-02, WR-05 Rust half
- [x] 84-15-PLAN.md — WR-01 sanitise at the producer, WR-05 TS half, WR-06 bounded flush

**Wave 2** *(after 84-14)*
- [x] 84-16-PLAN.md — WR-02 escape CR/LF at every native entry point; IN-03; IN-04 finish deadline

**Wave 3** *(after 84-16)*
- [x] 84-17-PLAN.md — WR-02 privacy half: external error text and paths kept out of `gamelib.log`, plus a gate

**Wave 4** *(after 84-12..84-17)*
- [x] 84-18-PLAN.md — Clean-worktree proof, all 11 dispositions fixed, operator push checkpoint, windows-leg CI re-proof

### Phase 85: Store host, config and versioned migrations

**Goal**: Rust is the only disk writer for settings, caches and per-game config, and an upgrade loads existing data unchanged without new Keychain prompts.
**Requirements**: FND-06, FND-07
**Depends on**: Phase 84
**Research flag**: Needs deeper research and spike (sync TS reads over async Rust ownership, read-your-writes, `storeChanged` vs snapshot ordering, byte-compatible JSON both ways, Windows atomic rename with an open file, real-file corpus harvest)
**Success Criteria** (what must be TRUE):
  1. Existing settings, caches and per-game config from the operator profile and older-release corpus load unchanged after upgrade, with unknown keys preserved and a roundtrip diff test green
  2. Before a migration runs the previous state is backed up; a corrupt store file is kept and reported, never reset; a file written by a newer version is read-only
  3. After upgrading a signed release over a previous one, stored credentials still work and no new Keychain prompt appears
  4. The legendary store migration is ported only if a supported upgrade path still reaches it (reachability recorded), otherwise it is deleted
  5. The TS write-through mirror's deletion point is named and executed for every family flipped in this phase, and `storeVersioning`, `storeMigrations` and `migration/*` TypeScript are deleted

**Plans:** 25/25 plans complete in 20 waves; planned 2026-11-21

Plans:
**Wave 1**
- [x] 85-01-PLAN.md — Before any store code: the TS store oracle golden (conf writes, engine outcomes, migrations, settings documents) and dot-path, number and key-order vectors
- [x] 85-03-PLAN.md — Shared renderer policy and `kind:"store"` frame vectors; the live macOS gate contract 85-HUMAN-UAT.md (run by 85-20)
- [x] 85-04-PLAN.md — Spikes: S1 mirror protocol model, S3-S5 frame/boot/sync_all measurements and the constants they set
- [x] 85-05-PLAN.md — D-16 checkpoint: the signed v0.10 baseline and its recorded signing identity

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 85-02-PLAN.md — Redacted real-file corpus (operator profile, its `*.bak.json`, v0.8/v0.9/v0.10 in fake HOMEs, edge cases) pinned by MANIFEST.json (D-09)
- [x] 85-06-PLAN.md — `gamelib-store` (+cli) crate: ordered JSON with JS number text and key order, dot-prop paths, atomic write; CI wiring

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 85-07-PLAN.md — Envelope, ops, version engine, backups, D-18 corrupt handling, generated store table, corpus roundtrip

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 85-08-PLAN.md — zod-derived schema descriptor and the settings/library migration chains in Rust; corpus migrate parity; CLI `open`

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 85-09-PLAN.md — StoreHost widened into gamelib-store; uploadedLogs v0.10 format fix; bounded boot open, GAMELIB_STORE, GAMELIB_STORE_BOOT, `store` exit drain

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 85-10-PLAN.md — Tracer: TS mirror -> `kind:"store"` frames -> Rust owner -> disk with acks, on one store

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 85-11-PLAN.md — Mirror hardening: S1 protocol, shared cells, dot paths, quit flush, D-02 fallback proof, jest disk sink

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 85-12-PLAN.md — Flip caches (D-01 first family), runtime caches, corrupt caches start empty after their copy
- [x] 85-18-PLAN.md — D-17 bottle version gate in Rust for the engine marker and shared-redist ledger

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 85-13-PLAN.md — Flip user-state; older libraries migrated at boot before the sidecar

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 85-14-PLAN.md — Flip token-bearing and account configs (shared steam_store cell); keyring names pinned on every CI OS (D-10, D-14)

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 85-15-PLAN.md — Flip settings last: store/config.json, config.json, GamesConfig/* through readSettingsDoc; D-22 first boot; eviction on reset/uninstall

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 85-16-PLAN.md — Renderer reads native: one policy file for TS and Rust, snapshot and fetch from StoreHost, read-only notice from Rust

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 85-17-PLAN.md — Renderer writes native: set/set-checked/delete/new and storeChanged from Rust with rev; preload stale-push guard

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 85-19-PLAN.md — Clean-worktree proof, push and signed Phase 85 build checkpoint, three-OS CI, identity recorded beside the baseline

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 85-20-PLAN.md — Run the live macOS gate (signed v0.10 -> signed Phase 85 upgrade, SC1-SC3)

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 85-21-PLAN.md — D-03 deletion after the gate, part 1: migration system (SC4 recorded) and migrationsStore, mirror schedule pinned (D-19); flag, TS owner path and `conf`

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 85-22-PLAN.md — D-03 deletion, part 2: the engine, tools, launcher, flow and bridge-runtime side stops carrying the TS versioning engine

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 85-23-PLAN.md — D-03 deletion, part 3: configs, store managers and StoreRoot stop carrying it; test helper forbidden and deleted

**Wave 19** *(blocked on Wave 18 completion)*
- [x] 85-24-PLAN.md — D-03 deletion, part 4: TS read-only notice path ended; schemaStrip and store types relocated; storeVersioning and storeMigrations deleted (SC5)

**Wave 20** *(blocked on Wave 19 completion)*
- [x] 85-25-PLAN.md — Post-deletion clean-worktree and three-OS CI proof

### Phase 86: Pure leaf services

**Goal**: The self-contained information and cache services run in Rust and behave as before.
**Requirements**: SVC-01
**Depends on**: Phase 85
**Research flag**: Standard
**Success Criteria** (what must be TRUE):
  1. Wiki game info, the CrossOver compatibility index, store search and discounts, and anti-cheat info return the same results for the recorded fixtures as the TypeScript did
  2. Recent games, per-game overrides and the artwork and image caches read and write the existing files with no data change after upgrade
  3. Recorded fixtures exist for each previously untested directory before it is ported
  4. Each ported slice's TypeScript and sidecar registrations are deleted in this phase (the delete gate per slice passes)

**Plans:** 27/27 plans complete in 21 waves; planned 2026-11-22 (executes after Phase 85's StoreHost ships, 85-19/20; D-29)

Plans:
**Wave 1**
- [x] 86-01-PLAN.md — D-29 checkpoint: re-read the shipped gamelib-store host API; amend 82-STATE-OWNERSHIP (umu 86, macArch 89, runsForMe 96)
- [x] 86-02-PLAN.md — The live macOS gate contract 86-HUMAN-UAT.md (four D-14 items, D-15 signed upgrade), authored before coding

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 86-03-PLAN.md — `gamelib-info` (+cli) crate: CacheView over StoreHost, Http trait with pinned Replay, op wrapper with shutdown registrant; CI wiring
- [x] 86-04-PLAN.md — TS oracle recorder and harness; goldens for the zero-test slices (recent games, overrides, anticheat) before any Rust; redaction scan
- [x] 86-05-PLAN.md — Delete-gate machinery (infoPortComplete, shim/resolver schedule) proven by deleting images_cache (D-22)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 86-06-PLAN.md — Record discounts, CrossOver index and wiki + umu live; TS goldens with D-23 TS-only/Rust-only exchanges
- [x] 86-07-PLAN.md — ITAD and SteamGridDB oracles; operator records the keyed cases in their own terminal
- [x] 86-08-PLAN.md — Tracer: recent games in Rust with the shell info wiring, `removeRecent` native, Rust emit and tray (D-08)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 86-09-PLAN.md — Recent games shims; TS slice and the sidecar tray sniff deleted

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 86-10-PLAN.md — Per-game overrides in Rust; two native read channels; image cleanup confined to its dir

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 86-11-PLAN.md — Override shims (async ripple in gamedetails); TS slice deleted, store row kept in EXTRA_ROWS

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 86-12-PLAN.md — Anticheat in Rust (native lookup, status/download ops, md-5); the D-12 drift command

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 86-13-PLAN.md — Anticheat shims; TS online hook calls status then download (D-07, D-28); TS slice deleted

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 86-14-PLAN.md — Keys: shell SecretSource over the keyring, dev vault port, SteamGridDB plaintext migration, baked ITAD key (D-19, D-25, D-26)

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 86-15-PLAN.md — SteamGridDB in Rust (five native channels); migration to Rust boot; TS slice and secret store deleted

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 86-16-PLAN.md — ITAD store search, deals, Steam gids and key status native in Rust

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 86-17-PLAN.md — ITAD TS deleted; shared coverage file; cache rows kept; sidecar key bake removed

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 86-18-PLAN.md — GOG discounts in Rust behind the token resolver (D-24); TS fetcher deleted

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 86-19-PLAN.md — CrossOver index in Rust; rating map behind the game-list resolver; shared runner table

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 86-20-PLAN.md — umu and wiki sources part 1 (PCGamingWiki, AppleGamingWiki, ProtonDB, Steam Deck) with JS regex parity

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 86-21-PLAN.md — HowLongToBeat, GamesDB and the two D-23 GOG GETs in Rust

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 86-22-PLAN.md — Wiki aggregator in Rust; `getWikiGameInfo` native; one live drift run (Pitfall 11)

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 86-23-PLAN.md — umu shims, nonesteamgame wiki resolver, clear-cache shim; HLTB type moved to common

**Wave 19** *(blocked on Wave 18 completion)*
- [x] 86-24-PLAN.md — Wiki and CrossOver TS deleted together; three cache rows kept; oracle harness retired

**Wave 20** *(blocked on Wave 19 completion)*
- [x] 86-25-PLAN.md — Clean-worktree proof, SC4 sweep, drift run, push and signed Phase 86 build checkpoint, three-OS CI

**Wave 21** *(blocked on Wave 20 completion)*
- [x] 86-26-PLAN.md — Run the live macOS gate (signed Phase 85 -> signed Phase 86, D-14/D-15)

**Gap closure**
- [x] 86-27-PLAN.md — Failure-path hardening: CR-41, WR-41, WR-42 and the sign-out wiki-cache clear (truth G)

**Cross-cutting constraints:** <!-- gsd:generated -->
- Memory-note shape: any offline step turns the network off only for the action (off, act, on, report)

### Phase 87: Engine, Wine and tools

**Goal**: Engine selection, bottles and Wine tooling run in Rust with the same behaviour on real engines.
**Requirements**: SVC-02
**Depends on**: Phase 86
**Research flag**: Needs deeper research (empirical CrossOver/Staging behaviour)
**Success Criteria** (what must be TRUE):
  1. A game uses CrossOver first and falls back to the pinned Wine-Staging with DXVK exactly as before, verified live on real engines
  2. Per-game bottles are created, reused and removed as before; removing a bottle never touches a sibling game
  3. Wine, CrossOver and Staging downloads, Winetricks and DXVK/DXMT/vkd3d tools install and report progress as before
  4. `wine/`, `tools/` and engine TypeScript and their sidecar registrations are deleted in this phase, except scheduled resolvers listed in the schedule test (D-23)

**Plans:** 82/82 plans complete in 41 waves; planned 2026-11-23, revised the same day so every plan fits the 100k smart-zone budget (executes after Phase 86 closes); 87-56a/b/c added 2026-11-24 for the 87-56 remainder; 87-60..87-70 added 2026-11-24 as gap closure for the 87-59 live gate (F1-F5 and the engine-log gap) in 8 gap waves; 87-71..87-79 added 2026-11-25 as gap closure cycle 2 for the 87-69 re-run findings (RF1-RF6) in 6 gap waves

Plans:
**Wave 1**
- [x] 87-01-PLAN.md — Live macOS gate contract 87-HUMAN-UAT.md (four D-11 items, D-12 signed upgrade), the 82 ownership amendment (D-05) and the SC4 wording (D-23)
- [x] 87-02-PLAN.md — gamelib-engine and gamelib-wine (+cli) crates, CI wiring, the shared enginePins.json (tracer: engine_pins through the CLI)
- [x] 87-03-PLAN.md — Delete-gate machinery: engineWinePortComplete (no rollback flag) and the shim/resolver/twin/view schedule with exact discovery rules

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 87-04-PLAN.md — SpecRunner spawn seam in gamelib-core/gamelib-proc with the spec-tree orphan arm (D-17)
- [x] 87-05-PLAN.md — TS oracle harness (HTTP, spawn-trace, tree recorders), the runtimes goldens and the fixture redaction scan

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 87-06-PLAN.md — Fetch with pinned Replay, the full EngineCtx/WineCtx, the DxvkInstaller trait and the UI sinks
- [x] 87-07-PLAN.md — Goldens: wine manager (seven feeds, checksum, install, abort, remove)
- [x] 87-08-PLAN.md — Goldens: wine command core and discovery (D-22)
- [x] 87-09-PLAN.md — Goldens: DXVK/vkd3d/nvapi and DXMT
- [x] 87-10-PLAN.md — Goldens: Winetricks (install lifecycle, pure vectors, queue)
- [x] 87-11-PLAN.md — Goldens: bottles, markers, the D-07 fixture set and the twin/view vectors
- [x] 87-12-PLAN.md — Goldens: engine configuration and the engine twin vectors
- [x] 87-13-PLAN.md — Goldens: the decision matrix and demo status
- [x] 87-14-PLAN.md — Goldens: fallback engine, engine state and notices
- [x] 87-15-PLAN.md — Goldens: launch step, deadline and process watch

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 87-16-PLAN.md — Goldens: engine switch, including the WR-02 interleave
- [x] 87-17-PLAN.md — Tracer: Wine runtimes end to end (shell contexts, `wine` slice, `isRuntimeInstalled` native, crate download)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 87-18-PLAN.md — `downloadRuntime` native, ShellEngineUi, launcher shims; runtimes TS deleted
- [x] 87-19-PLAN.md — Wine manager in the crate (refresh, store, install, remove); no caller switched

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 87-20-PLAN.md — Every wine-manager caller flipped in one plan (three native channels, four shims); opens the DXMT wine-install gap 87-31 closes
- [x] 87-21-PLAN.md — Wine command core in the crate (D-22)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 87-22-PLAN.md — Wine-manager TS deleted; single-stream quirk todo
- [x] 87-23-PLAN.md — Wine discovery and the PATH default in the crate

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 87-24-PLAN.md — `wine.isValidVersion` native, validWine shim, sync env builders as pinned twins
- [x] 87-25-PLAN.md — Engine configuration in the crate

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 87-26-PLAN.md — `getAlternativeWine` native, discovery shims and twin; discovery TS deleted
- [x] 87-27-PLAN.md — DXVK/vkd3d/nvapi in the crate with the incident tests

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 87-28-PLAN.md — Three engine channels native, the default-wine hook, the non-bridge pure twin

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 87-29-PLAN.md — WineDxvkInstaller behind the engine trait, ShellDxvk

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 87-30-PLAN.md — DXMT in the crate (gate, bounded boot update, hooks, online flag); nothing wired

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 87-31-PLAN.md — Online-state shim and the one-commit DXMT ownership switch; closes the DXMT gap
- [x] 87-32-PLAN.md — Winetricks in the crate (install, parsers, guard, catalog)

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 87-33-PLAN.md — Rust ops behind the resolvers: Winetricks queue, runWineCommandForGame, callTool
- [x] 87-34-PLAN.md — DXVK family flipped: three D-23 resolvers and the DXVK shim

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 87-35-PLAN.md — Winetricks family flipped: queue channels native, three resolvers, launcher shims

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 87-36-PLAN.md — Wine-command family flipped: three resolvers; wineToolsFlowRegistration deleted

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 87-37-PLAN.md — Tools TS and the wine-downloader-info TS mirror deleted

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 87-38-PLAN.md — Bottle state primitives in the crate (markers with the version gate, conf, pins, ledger, registry)

**Wave 19** *(blocked on Wave 18 completion)*
- [x] 87-39-PLAN.md — Bottle lifecycle (create, kill, sibling-safe removal) and the bridge's pure twin

**Wave 20** *(blocked on Wave 19 completion)*
- [x] 87-40-PLAN.md — Engine switch tracer, fallback bottles and per-game bottles in the crate

**Wave 21** *(blocked on Wave 20 completion)*
- [x] 87-41-PLAN.md — Engine switch: per-bottle serialisation, every branch, the incident tests

**Wave 22** *(blocked on Wave 21 completion)*
- [x] 87-42-PLAN.md — Bridge bottle shims and the engineSelectionView (D-24): every bottle caller in one plan

**Wave 23** *(blocked on Wave 22 completion)*
- [x] 87-43-PLAN.md — Direct twin imports; bottles, ledger and switch TS deleted; copied quirks recorded

**Wave 24** *(blocked on Wave 23 completion)*
- [x] 87-44-PLAN.md — CrossOver location, demo-status (real-profile arm), run_tool (isolated arm) in Rust

**Wave 25** *(blocked on Wave 24 completion)*
- [x] 87-45-PLAN.md — Engine decision structure, creation decision and override options in Rust

**Wave 26** *(blocked on Wave 25 completion)*
- [x] 87-46-PLAN.md — The full CrossOver-first decision matrix in Rust
- [x] 87-47-PLAN.md — The pinned fallback engine in Rust (download, verify, extract, prune)

**Wave 27** *(blocked on Wave 26 completion)*
- [x] 87-48-PLAN.md — Bounded Rust boot sweep, moved from the sidecar in one commit

**Wave 28** *(blocked on Wave 27 completion)*
- [x] 87-49-PLAN.md — Engine state and notices in Rust; `dismissEngineNotice` native

**Wave 29** *(blocked on Wave 28 completion)*
- [x] 87-50-PLAN.md — Launch-step selection, dialogs and toasts in Rust (D-01, D-02)

**Wave 30** *(blocked on Wave 29 completion)*
- [x] 87-51-PLAN.md — Launch deadline, process watch and the bridge deadline event in Rust

**Wave 31** *(blocked on Wave 30 completion)*
- [x] 87-52-PLAN.md — Non-Steam callers switched: launch shims, getLaunchSettings, the getEngineState resolver

**Wave 32** *(blocked on Wave 31 completion)*
- [x] 87-53-PLAN.md — Engine dialog acks forwarded; engineFlowRegistration deleted

**Wave 33** *(blocked on Wave 32 completion)*
- [x] 87-54-PLAN.md — Bridge callers switched: decision, deadline, state publishes

**Wave 34** *(blocked on Wave 33 completion)*
- [x] 87-55-PLAN.md — Bridge callers switched: run_tool, CrossOver bin dir, engine types to common

**Wave 35** *(blocked on Wave 34 completion)*
- [x] 87-56-PLAN.md — Engine TS, boot steps and the notices store registration deleted (PARTIAL, closed 2026-11-23: launch step, deadline, process watch, dialogs and pin download deleted; remainder in 87-56a/b/c by user decision)

**Wave 36** *(blocked on Wave 35 completion)*
- [x] 87-56a-PLAN.md — Tool settings and the pinned-engine download reach Rust; the 87-52 Winetricks/Run EXE live-selection regression closed; engineOutsideImporters map

**Wave 37** *(blocked on Wave 36 completion)*
- [x] 87-56b-PLAN.md — Steam caller halves relocated to steam/engine, runtime member reads gone, crossoverBinDirSync and parseEngineOverride twins

**Wave 38** *(blocked on Wave 37 completion)*
- [x] 87-56c-PLAN.md — Engine runtime and state out of boot and deps, notices store registration and services builder deleted, src/backend/engine deleted; enginePortComplete green

**Wave 39** *(blocked on Wave 38 completion)*
- [x] 87-57-PLAN.md — Survivor sweep item by item against D-22/D-23/D-24, census and ratchets (SC4)

**Wave 40** *(blocked on Wave 39 completion)*
- [x] 87-58-PLAN.md — Clean-worktree proof with the DXMT gap re-check, push checkpoint, three-OS CI, signed Phase 87 build identity

**Wave 41** *(blocked on Wave 40 completion)*
- [x] 87-59-PLAN.md — Run the live macOS gate (signed Phase 86 -> signed Phase 87, D-11/D-12)

**Cross-cutting constraints:** <!-- gsd:generated -->
- Memory-note shape: any offline step turns the network off only for the action (off, act, on, report)
- Two-profile rule: every golden runs on an isolated createFakeHomeProfile(); no case reads the real HOME
- D-25 (c): `callTool` (winecfg, runExe) and `runWineCommandForGame` spawn in Rust as `SpawnClass::Helper`; the GOG offline-installer check, `pushGameToLibrary` and the final `gameStatusUpdate done` stay in the TS registration glue after the resolver returns, in the TS order

**Gap closure (87-59 gate findings; user decisions 2026-11-24)**

**Gap wave 1**
- [x] 87-60-PLAN.md — Author the re-run gate contract 87-RERUN-1-HUMAN-UAT.md (7 items, before any fix, D-21/D-E) and file the non-gate observations as todos

**Gap wave 2** *(blocked on gap wave 1)*
- [x] 87-61-PLAN.md — Wire the shell's EngineLog with redaction (home as ~, no account names, tokens or args lines) into gamelib.log
- [x] 87-62-PLAN.md — Wine manager: never-installed entries install (parse defaults, F2) and the list follows install and remove (F4)
- [x] 87-64-PLAN.md — Winetricks, Run EXE and wine commands act on the game's own CrossOver bottle; a Winetricks failure shows (F3, 56a-1)
- [x] 87-65-PLAN.md — Stop ends a non-Steam game on CrossOver through the guarded bottle wineserver kill (F3)

**Gap wave 3** *(blocked on 87-61, 87-64)*
- [x] 87-63-PLAN.md — Locate and fix the offline refusal that did not fire (F1), crate, shell and TS regression tests

**Gap wave 4** *(blocked on 87-63)*
- [x] 87-66-PLAN.md — Rust op that removes a non-Steam game's own bottle through gamelib-safety, with the refusal arms and the sibling table (F5, D-19)

**Gap wave 5** *(blocked on 87-61, 87-63, 87-65, 87-66)*
- [x] 87-70-PLAN.md — The removal op's rustInvoke channel, the removeGameBottle shim with its schedule rows, and the uninstaller route with the default-prefix refusal (F5)

**Gap wave 6** *(blocked on 87-66, 87-70)*
- [x] 87-67-PLAN.md — Uninstall dialog offers the game's bottle with a risk warning; legible disabled toggle in the three themes (F5)

**Gap wave 7** *(blocked on 87-61..87-67, 87-70)*
- [x] 87-68-PLAN.md — Clean-worktree proof, push checkpoint, three-OS CI and the signed 0.13.1 gap build (D-12, D-13)

**Gap wave 8** *(blocked on 87-60, 87-68)*
- [x] 87-69-PLAN.md — Run the live macOS re-run gate on the signed gap build (not its author, D-E)

**Cross-cutting constraints:** <!-- gsd:generated -->
- Memory-note shape: any offline step turns the network off only for the action (off, act, on, report)
- Two-profile rule: every golden runs on an isolated createFakeHomeProfile(); no case reads the real HOME
- D-25 (c): `callTool` (winecfg, runExe) and `runWineCommandForGame` spawn in Rust as `SpawnClass::Helper`; the GOG offline-installer check, `pushGameToLibrary` and the final `gameStatusUpdate done` stay in the TS registration glue after the resolver returns, in the TS order

**Gap closure cycle 2 (87-69 re-run findings; user decisions 2026-11-25)**

**Gap wave 1**
- [x] 87-71-PLAN.md — Author the re-run 2 contract 87-RERUN-2-HUMAN-UAT.md (7 items, before any fix, D-21/D-E) and file O1 and O2 as todos; link the RF1 todo

**Gap wave 2** *(blocked on 87-71)*
- [x] 87-72-PLAN.md — RF1 diagnosis only: reproduce the 1-2 s CrossOver exit (desk side-by-side, then a live operator capture) and name the cause with evidence; no fix
- [x] 87-73-PLAN.md — RF2: a refused, failed or rejected launch ends its status and display sleep blocker; the Play-click latch cannot outlive the launch
- [x] 87-74-PLAN.md — RF3: trace Cancel in the uninstall dialog to the Steam shortcut removal, cut the hop, test every close path
- [x] 87-75-PLAN.md — RF4: bottle-backed games on the shared default prefix reach the bottle removal (default prefix never a target); RF6: in-use and unsafe-name notice wording

**Gap wave 3** *(blocked on 87-71, 87-73)*
- [x] 87-76-PLAN.md — RF5: the engine state carries the offline-gate verdict at read time, and launch() skips the generic offline warning when the engine will refuse

**Gap wave 4** *(blocked on 87-72, 87-73, 87-76)*
- [x] 87-77-PLAN.md — RF1 fix at the layer 87-72 named, red-first regression in Rust and TS; any pre-fix 88.1 launch golden handed to 88.1 as a todo

**Gap wave 5** *(blocked on 87-71..87-77)*
- [x] 87-78-PLAN.md — Clean-worktree proof, push checkpoint, three-OS CI and the signed 0.13.2 gap build 2 (D-12, D-13)

**Gap wave 6** *(blocked on 87-71, 87-78)*
- [x] 87-79-PLAN.md — Run the live macOS re-run 2 gate on the signed gap build 2 (not its author, D-E); close RF1's todo if item 3 passes

**Cross-cutting constraints:**
- Memory-note shape: any offline step turns the network off only for the action (off, act, on, report); dev launch is `pnpm tauri:dev`, never `tauri:dev:run`
- Phase 88.1 executes in parallel on main: STATE.md is not mutated by these plans, commits use `--files`, and cited `launcher.ts` lines are re-read at HEAD before editing
- RF1 is fixed only after 87-72 names its cause (`status: root-cause-named` in `.planning/debug/rf1-crossover-launches-exit-within-two-seconds.md`)

### Phase 88: Launch scaffolding and known fixes

**Goal**: Known-fixes run from Rust, and the shared launch scaffolding (crates, reference-trace harness, ownership amendment, live-gate contract) is in place for 88.1–88.3.
**Requirements**: SVC-03 (part 1 of 4; split 2026-11-25, `88-CONTEXT.md` D-30, which also governs 88.1–88.3 and shares 88-RESEARCH / PATTERNS / VALIDATION)
**Depends on**: Phase 87 (its coding plans run after the 87 gap-closure code plans land; the authoring plan may run earlier)
**Research flag**: Done (`88-RESEARCH.md`, shared by 88–88.3)
**Success Criteria** (what must be TRUE):
  1. Known-fix overlay, reader, registry, archive and fetch behaviour match golden traces recorded from the TypeScript
  2. `88-HUMAN-UAT.md` (the four D-17 items) and the `82-STATE-OWNERSHIP.md` amendment (D-24, D-28, deferrals) are authored before any coding plan
  3. The `launchOracle` harness, pairwise generator, and the `gamelib-launch` / `gamelib-knownfix` crates exist and run in three-OS CI
  4. The known-fixes TypeScript and its registrations are deleted, leaving only scheduled shims; closes on goldens and three-OS CI, no signed build

**Plans:** 17/17 plans complete in 14 waves; planned 2026-11-25, completed 2026-11-25 (88-02 waits for 88-01 so the live gate is committed before any code, D-25)

Plans:
**Wave 1**
- [x] 88-01-PLAN.md — Live gate contract 88-HUMAN-UAT.md (four D-17 items), the 82 ownership and utils amendments with a target sub-phase per row (D-24, D-28, D-30), the validation map's sub-phase column

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 88-02-PLAN.md — 87 prerequisite check, the 13 schedule rows re-targeted (roadmap-derived decimal deletedBy), launchrust discovery, launchPortComplete with the no-rollback scan

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 88-03-PLAN.md — gamelib-knownfix and gamelib-launch (+cli) crates, CI wiring, the shared overlay catalogue JSON (tracer: knownfix_overlay_catalogue through the CLI)
- [x] 88-04-PLAN.md — The shared launchOracle harness: pinned base env, injected platform and probes, pairwise generator, spawn-class column, incident-title census

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 88-05-PLAN.md — Goldens: known-fix reader layering (pairwise) and launch overrides, every incident test as a named case
- [x] 88-06-PLAN.md — Goldens: registry and dllOverrides fixes (spawn class helper), overlay archive, overlay install and env
- [x] 88-07-PLAN.md — Goldens: remote-fixes fetcher and the known-fix report, with offline-replayable exchanges

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 88-08-PLAN.md — Rust reader, layering and status probe; getKnownFixes and getGamelibFixStatus native in the knownfix slice

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 88-09-PLAN.md — Rust launch overrides and registry fixes (reg add as gamelib-proc Helpers through the wine command core)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 88-10-PLAN.md — Rust overlay archive, verified install with single flight, and overlay env

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 88-11-PLAN.md — Rust remote-fixes fetcher and report client, additive POST on gamelib-engine's Fetch

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 88-12-PLAN.md — rustInvoke known-fix channels; managers' launch overrides and the download manager's fetch on shims

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 88-13-PLAN.md — Launcher registry fixes and overlay env on unbounded shims; synchronous twins with golden vectors

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 88-14-PLAN.md — Steam bridge known-fixes on shims and twins; the TS overlay single flight leaves appRuntime

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 88-15-PLAN.md — Known-fix report on a shim; the Steam library's synchronous readers on the twins

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 88-16-PLAN.md — Delete the known-fix TypeScript behind knownFixPortComplete (RED first) and the survivor check

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 88-17-PLAN.md — Clean-worktree proof, push checkpoint and three-OS CI (D-30: no signed build)

### Phase 88.1: Launch builders and prepare steps (INSERTED)

**Goal**: The launch env, wrapper and gamescope builders and the prepare steps run from Rust.
**Requirements**: SVC-03 (part 2 of 4; D-30)
**Depends on**: Phase 88
**Research flag**: Done (shared `88-RESEARCH.md`)
**Success Criteria** (what must be TRUE):
  1. Env, wrapper, gamescope and known-fix-env builders and `prepare_launch` / `prepare_wine_launch` match golden traces across the pairwise matrix
  2. Anti-cheat at launch, `check_wine_before_launch`, `download_default_wine` (D-28), `isMacSonomaOrHigher`, `isEpicServiceOffline`, `removeQuoteIfNecessary` and system info behave as before
  3. The builder TS, `gamescopeCommand.ts`, `utils/systeminfo` and the replaced `utils.ts` rows are deleted; closes on goldens, three-OS CI and a Linux stub-gamescope smoke

**Plans:** 24/24 plans complete (20 in 15 waves + 4 gap closure); planned 2026-11-25 (goldens are recorded from the TS before each Rust slice, D-25); gap closure planned 2026-11-26 from 88.1-VERIFICATION (CR-01, WR-01, the truth-2 decision)

Plans:
**Wave 1**
- [x] 88.1-01-PLAN.md — launchOracle fake launcher deps and probes; goldens: builders (wrappers with shlex parity, wrapper env, known-fix env, removeQuoteIfNecessary, isMacSonomaOrHigher) and gamescope

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 88.1-02-PLAN.md — Goldens: prepare_launch traces (pairwise per OS and runner) and isEpicServiceOffline
- [x] 88.1-03-PLAN.md — Goldens: prepare_wine traces split at the store-setup point
- [x] 88.1-04-PLAN.md — Goldens: checkWineBeforeLaunch and downloadDefaultWine (D-28)
- [x] 88.1-05-PLAN.md — Goldens: system information and the pci.ids caches (gamelib-info)
- [x] 88.1-06-PLAN.md — Rust builders and gamescope in gamelib-launch, golden_builders, the Linux stub-gamescope smoke

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 88.1-07-PLAN.md — launch_dispatch.rs, builder channels and shims; the managers' async ripple
- [x] 88.1-09-PLAN.md — Rust system-information probes and pci caches in gamelib-info (operator decides the pci.ids TXT lookup)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 88.1-08-PLAN.md — Wine env and prefix-check shims; the command runner's wine binding, save_sync and setup awaited

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 88.1-10-PLAN.md — Runner versions, format and single-flight cache; native getSystemInfo and copySystemInfoToClipboard

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 88.1-11-PLAN.md — Rust isEpicServiceOffline and prepare_launch (anti-cheat and system info in-process)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 88.1-12-PLAN.md — Rust prepare_wine_begin (validity, bottle check, prefix, installed_games)

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 88.1-13-PLAN.md — Rust prepare_wine_finish (installFixes, known-fix registry and overlays, GOG dummy, DXVK, runtimes, env, deadline arm)

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 88.1-14-PLAN.md — Rust check_wine_before_launch and download_default_wine with the answered-dialog seam

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 88.1-15-PLAN.md — prepareLaunch and prepareWineLaunch on Rust through shims and interim adapters; the old prepare shims retired

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 88.1-16-PLAN.md — checkWineBeforeLaunch and isEpicServiceOffline callers on Rust

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 88.1-17-PLAN.md — Sync with main; delete the builder TypeScript, gamescopeCommand.ts and the replaced utils rows behind the RED-first buildersPortComplete gate

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 88.1-18-PLAN.md — Delete utils/systeminfo and the TS pci mirrors behind the RED-first systemInfoPortComplete gate (D-24)

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 88.1-19-PLAN.md — Retire the dead rustInvoke channels; the survivor check; the Discord package and the dead-code ratchet

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 88.1-20-PLAN.md — Clean-worktree proof, push checkpoint and three-OS CI with the Linux stub-gamescope smoke (D-30: no signed build)

**Cross-cutting constraints:** <!-- gsd:generated -->
- Flagged assumption (spec-less edge probe): SVC-03's edge-coverage row is `unclassified` and unresolved; the D-14 matrix stands in for edge coverage and is not claimed as a verified edge
- D-20: a recorded behaviour that looks wrong is kept and filed as a todo with the three triage keys

**Gap closure** *(from 88.1-VERIFICATION, 2026-11-26; gap waves 1-4, run with `/gsd-execute-phase 88.1 --gaps-only`; split 2026-11-26 at the plan check so the CR-01 tracer ends its own plan)*
- [x] 88.1-21-PLAN.md — CR-01: setupEnvVars reads a wine-free SetupEnvView; the Windows `{}` builders golden recorded from the pre-port TS; shell arm and CLI reproduction tests
- [x] 88.1-22-PLAN.md — WR-01: WineInstallation ignores a legacy key; ten more builders goldens recorded from the pre-port TS (legacy-key wine env first, setupEnvVars per platform, the Windows wine env); the full regression set
- [x] 88.1-23-PLAN.md — The operator-accepted pairwise narrowing as a truth-2 override; SVC-03's edge-coverage row classified; the review ledger closed (WR-02..04 and IN-02 to triaged todos)
- [x] 88.1-24-PLAN.md — Gap-closure proof at a candidate head, push checkpoint, three-OS CI with the new cases observed on windows-latest

**Cross-cutting constraints:** <!-- gsd:generated -->
- Flagged assumption (spec-less edge probe): SVC-03's edge-coverage row is `unclassified` and unresolved; the D-14 matrix stands in for edge coverage and is not claimed as a verified edge
- D-20: a recorded behaviour that looks wrong is kept and filed as a todo with the three triage keys

### Phase 88.2: Command runner and game processes (INSERTED)

**Goal**: Runner commands and game processes spawn from Rust, games outlive a GameLib crash, and a graceful quit asks before ending a running game.
**Requirements**: SVC-03 (part 3 of 4; D-30)
**Depends on**: Phase 88.1
**Research flag**: Done (shared `88-RESEARCH.md`)
**Success Criteria** (what must be TRUE):
  1. Runner commands, redaction and streamed output match golden traces; Windows quoting matches Node against a real exe
  2. Games spawn as `SpawnClass::Game` writing a private capture file Rust tails (D-29); `gamelib-proc` gains Windows start time, a non-kill-on-close Game job and a stamp-checked tree kill, with orphan-harness arms on three OS
  3. The quit dialog gains a "game running" condition (D-27, a recorded behaviour change) read from the Rust running-game registry
  4. `commandRunner.ts` is deleted; closes on goldens, three-OS CI and a stub-game smoke (launch, quit-kill, survival of parent SIGKILL)

**Plans:** 31/31 plans complete (25 in 18 waves + 6 gap closure); completed 2026-11-28, re-verified passed 13/13; planned 2026-11-26, re-sliced the same day so every plan fits the 100k smart-zone budget and stays below 15 files (goldens are recorded from the TS before each Rust slice, D-25; the quit prompt lands before games become Game-class). Gap closure 88.2-26..31 planned 2026-11-27 from 88.2-UAT.md (G-88.2-1, G-88.2-2), six plans in six sequential waves (each sets its findings to fixed in the one 88.2-REVIEW-DISPOSITION.md)

Plans:
**Wave 1**
- [x] 88.2-01-PLAN.md — runnerTrace harness; goldens: callRunner (pairwise, dedup, abort, transcripts, every title); classes.json runner call sites
- [x] 88.2-02-PLAN.md — gamelib-proc unix: GameHandle, stamp-checked kill_game_tree, group_alive, terminate_one, orphan arms

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 88.2-03-PLAN.md — Goldens: the credential redaction vectors and the gog and nile auth log sanitizers
- [x] 88.2-04-PLAN.md — Goldens: the wine launch variant (header, chunks, track, resolveOn), launch scripts and winepath; the commandRunner.test.ts census closed
- [x] 88.2-05-PLAN.md — Goldens: spawnAsync and errorHandler/askForceUninstall
- [x] 88.2-06-PLAN.md — gamelib-proc Windows: GetProcessTimes stamp, named non-kill-on-close Game Job, kill over the Job, Windows orphan arms
- [x] 88.2-07-PLAN.md — Rust call_runner helper path: redacted command line, log hand-off, dedup, abort, 50-chunk window; golden_runner and runner_real

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 88.2-08-PLAN.md — Rust redaction vectors and the named auth log sanitizers; golden_redaction and golden_runner's sanitizer cases

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 88.2-09-PLAN.md — Rust errorHandler and askForceUninstall over the ManagerHooks seam (game_title, force_uninstall)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 88.2-10-PLAN.md — Game class: a private capture file Rust tails, the tracked registry's entries, the stub-game launch and parent-SIGKILL arms

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 88.2-11-PLAN.md — The registry's kill and query ops, the stub-game quit-kill arm, and golden_runner's game-class cases

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 88.2-12-PLAN.md — The wine launch variant closing 87's three wine_command deltas

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 88.2-13-PLAN.md — Launch script and winepath ops with their replays

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 88.2-14-PLAN.md — spawnAsync as a Rust op; the Windows command-line cross-check against Node, with .bat and .cmd

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 88.2-15-PLAN.md — Runner transport: the runner call, kill and abort channels, output and spawned frames, the listener and the stream table

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 88.2-16-PLAN.md — The commandRunner-shaped adapter, the log-writer hand-off and the abort forwarding

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 88.2-17-PLAN.md — Wine command, winepath, script, spawnAsync, tracked-kill and games-running channels and shims

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 88.2-18-PLAN.md — ManagerHooks transport, shell half: `SidecarManagerHooks`, `launchManagerCall` long-running, fail-safe at sidecar EOF
- [x] 88.2-19-PLAN.md — The quit dialog gains the game-running condition from the Rust registry; Yes kills through gamelib-proc (D-27 behaviour change)

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 88.2-20-PLAN.md — ManagerHooks transport, TS half: the `launchManagerCall` handler and the askForceUninstall channel

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 88.2-21-PLAN.md — Boot wiring of the runner and spawnAsync adapters; the five game launches spawn as Game class

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 88.2-22-PLAN.md — Sanitizers by name, the managers' Stop through the Rust registry, the folder-missing prompt through the shim
- [x] 88.2-23-PLAN.md — Sync with main; retire the runner oracle drivers and port the RF1 CrossOver invariants behind the RED-first runnerOraclePortComplete gate

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 88.2-24-PLAN.md — Delete commandRunner.ts and its tests behind the RED-first commandRunnerPortComplete gate; survivors

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 88.2-25-PLAN.md — Clean-worktree proof, push checkpoint and three-OS CI with the orphan arms, the stub-game smoke and Windows quoting (D-30: no signed build)

**Gap closure** *(88.2-UAT.md G-88.2-1 and G-88.2-2; gap waves 1-6, sequential)*
- [x] 88.2-26-PLAN.md — WR-07: Windows liveness by zero-timeout wait (the shared helper CR-01 reuses); WR-02: wait_end polls the handle lock with try_lock
- [x] 88.2-27-PLAN.md — CR-01, WR-04, IN-05: the Windows stamped kill holds the verified leader for the whole walk, rechecks child parentage, falls back from a Job that did not end the leader
- [x] 88.2-28-PLAN.md — WR-01: terminate_all waits for each helper's group and SIGKILLs members that ignore SIGTERM (owned and tokio helpers)
- [x] 88.2-29-PLAN.md — WR-03 (option A): a clean SpecProcRunner exit releases the helper's kill-on-close Job; timeout, cancel, shutdown and SIGKILL still kill
- [x] 88.2-30-PLAN.md — WR-05, WR-08, WR-09: best-effort tracked kill in stop(), the quit handler logs a failed kill, the spawnAsync abort retried until the call settles
- [x] 88.2-31-PLAN.md — Gap-closure proof at a clean-worktree candidate head, push checkpoint, three-OS CI with every new arm observed on its leg (D-30)

**Cross-cutting constraints:** <!-- gsd:generated -->
- Flagged assumption (spec-less edge probe): SVC-03's edge-coverage row is `unclassified` and unresolved; the D-14 matrix stands in for edge coverage and is not claimed as a verified edge
- D-20: a recorded behaviour that looks wrong is kept and filed as a todo with the three triage keys
- Reversibility: costly (D-26) — the hook channel is the contract the managers implement until 91/92

- No 88.2 commit lands before 88.1-20's push: its push check needs nothing outside .planning/ between its candidate head and the push (wave-1 preconditions)

### Phase 88.3: Launch funnel, re-adoption and the live gate (INSERTED)

**Goal**: Launching any game builds the same command line and environment from Rust end to end, through one Rust launch funnel, and a game that survived a crash is re-adopted.
**Requirements**: SVC-03 (part 4 of 4; D-30)
**Depends on**: Phase 88.2
**Research flag**: Done (shared `88-RESEARCH.md`)
**Success Criteria** (what must be TRUE):
  1. The Rust funnel over `ManagerHooks` (D-26) matches the TS funnel transcript, with a single in-flight launch per game
  2. A game that survived a GameLib crash is re-adopted on next boot (D-08..D-10); a quit-killed game's playtime is recorded at the kill and its after-script runs at next boot (D-31)
  3. A game launched from the UI starts and runs on macOS (live, signed 88.3 build over the signed 87 gap build) and on Windows and Linux (CI plus Phase 99)
  4. `launcher.ts` and every remaining ported TS and registration are deleted, leaving only scheduled shims

**Plans:** 22/22 plans complete in 16 waves; planned 2026-11-27 (goldens are recorded from the TS before each Rust slice, D-25; every plan fits the 100k budget and stays below 15 files; no 88.3 commit outside .planning/ lands before the 88.1-24 and 88.2-25 pushes)

Plans:
**Wave 1**
- [x] 88.3-01-PLAN.md — Goldens: golden/funnel recorded through the real TS launchEventCallback (pairwise, every launcher.engineStep title, named incidents)
- [x] 88.3-02-PLAN.md — Goldens: golden/single_flight (every flight title, the Steam joins), golden/runs_for_me (kept as the live TS pin), golden/window_raise
- [x] 88.3-03-PLAN.md — gamelib-proc: the adopted-game proof (leader stamp, member stamp and pgid, the Windows Game Job) and kill_adopted_tree, with orphan arms
- [x] 88.3-15-PLAN.md — The stale `backend/launcher` stubs leave nine Steam and GOG tests, ceilings lowered

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 88.3-04-PLAN.md — Rust funnel tracer over ManagerHooks, FunnelShell and FunnelSteps; the one LaunchFlights table; golden/single_flight replayed

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 88.3-05-PLAN.md — Every funnel branch, the playtime step and runs-for-me; golden/funnel at its floor; two Plays through the funnel spawn one stub game

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 88.3-06-PLAN.md — launch_run end to end, the funnel hooks over launchManagerCall, ShellFunnel
- [x] 88.3-07-PLAN.md — The per-launch record and launch sessions; D-31 quit-kill (playtime at the kill, after-script owed); the sidecar-loss exit watch
- [x] 88.3-14-PLAN.md — Retire the funnel and single-flight TS drivers behind the RED-first funnelOraclePortComplete gate

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 88.3-08-PLAN.md — The TS answers to the funnel hooks and the per-game log facade built from the hand-off (one rotation per launch)
- [x] 88.3-09-PLAN.md — Boot re-adoption: bounded scan, proven match, adopted entries, re-adopted line, exit watch; Force Quit survival stub arms

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 88.3-10-PLAN.md — The launchRun shim: every non-Steam Play runs through the Rust funnel

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 88.3-11-PLAN.md — Sidecar-led flights in the Rust table (begin, wait, end), released at sidecar EOF

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 88.3-12-PLAN.md — Re-adoption at boot in the shell and the Playing announcement on every frontendReady

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 88.3-13-PLAN.md — The Wine window raiser in Rust, golden/window_raise replayed, its channel and shim

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 88.3-16-PLAN.md — The Launcher moves to launchrust/launcher.ts as scheduled shims; launcher.ts is test-only

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 88.3-17-PLAN.md — Sync with main; delete launcher.ts behind the RED-first funnelPortComplete gate

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 88.3-18-PLAN.md — The Steam dispatch joins the Rust table; delete launchSingleFlight.ts behind singleFlightPortComplete

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 88.3-19-PLAN.md — Retire the scriptRun shim and the launch_script_run channel; nothing left due in 88.3

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 88.3-20-PLAN.md — Delete the TS window raiser; launchSurvivors, the census of every shim and glue piece left and why

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 88.3-21-PLAN.md — Clean-worktree proof, push checkpoint, three-OS CI, Phase 99 handoff, the signed Phase 88 build

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 88.3-22-PLAN.md — The live gate: 88-HUMAN-UAT.md re-checked, run by the operator on the signed build, scored

**Cross-cutting constraints:** <!-- gsd:generated -->
- Flagged assumption (spec-less edge probe): SVC-03's edge-coverage row is `unclassified` and unresolved; the D-14 matrix stands in for edge coverage and is not claimed as a verified edge
- Flagged assumption (spec-less edge probe): SVC-03's edge-coverage row is `unclassified` and unresolved

- D-20: a recorded behaviour that looks wrong is kept; the recording plans list it and the porting plan files its todo with the three triage keys
- Re-adoption is outside the golden oracle (D-10): Rust tests, three-OS stub-game arms and live-gate item 3 prove it

### Phase 89: Steam library state

**Goal**: Steam library state, game sessions and update detection live in one Rust owner, and the TypeScript poll event machinery is gone.
**Requirements**: STM-01
**Depends on**: Phase 88.3
**Research flag**: Done (`89-RESEARCH.md`; Phase 80 warnings A-WR-01 and A-WR-02 closed in 89-02, the poison-event cap retires with the outbox, D-08)
**Success Criteria** (what must be TRUE):
  1. The Steam library, installed state and game sessions update live in the UI with no TypeScript state owner, and update-available badges are pulled on demand from the Rust-owned update cache (`getSteamUpdateInfo`), with no badge push (D-31)
  2. The Phase 80 state-event handler, the outbox/ack/seq code and the `polls=ts` fallback are deleted from the repo
  3. Installing, updating and launching a Steam game still moves its state correctly with no stale write-back
  4. `steamPollEventRegistration.ts` and the event-path TS poll remnants and their sidecar registrations are deleted in this phase; `installPolling.ts`, `uninstallPolling.ts` (start/stop), `runningPoll.ts` and `pollRust/rustSteamPoll.ts` stay as schedule-test rows deleted in Phase 90, because their callers are Phase 90 TS (D-30)

**Plans:** 21/21 plans complete in 17 waves; planned 2026-11-28, revised 2026-11-29 so every plan fits the 100k smart-zone budget (89-13 and 89-17 each split in two)

Plans:
**Wave 1**
- [x] 89-01-PLAN.md — golden harness and golden/poll_events, recorded from the TS handler
- [x] 89-02-PLAN.md — close Phase 80 A-WR-01/A-WR-02 with the missing tests; file the D-09 and IN-04 todos
- [x] 89-03-PLAN.md — one test seam for every Steam test write to the library

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 89-04-PLAN.md — goldens: Refresh apply, enrichment and the direct write sites
- [x] 89-05-PLAN.md — goldens: persist bytes, resume breadcrumbs and reconcile
- [x] 89-06-PLAN.md — goldens: Mac arch, update cache and session flags

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 89-07-PLAN.md — gamelib-steamlib owner, install field group and coalesced byte-compatible persistence

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 89-08-PLAN.md — resume and owner_meta field groups: breadcrumbs, Refresh merge, enrichment

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 89-09-PLAN.md — boot hydration, the bounded reconcile and the uninstall observation

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 89-10-PLAN.md — session flags (token registers), the run ledger and the update-state cache

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 89-11-PLAN.md — Mac arch group, one-way frames and the StateSink apply of every poll event

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 89-12-PLAN.md — mirror protocol, op table and the sixteen steamlib native channels

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 89-13-PLAN.md — shell installs the owner: boot open, frames, READY resend, exit flush; opens the no-live-run window (A11)

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 89-14-PLAN.md — polls feed the owner in-process; outbox/ack/seq deleted in the crate and the shell

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 89-15-PLAN.md — sidecar read-only mirror, boot pull, one-way listeners; the Phase 80 handler deleted

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 89-16-PLAN.md — install and resume writers to shims

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 89-17-PLAN.md — Refresh, enrichment, reconcile and restore-local writers to shims

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 89-18-PLAN.md — session flags to shims; the native in-flight push deleted

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 89-19-PLAN.md — update-cache and Mac arch writers to shims (badges stay pulled, D-31); the repo-wide write ban

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 89-20-PLAN.md — steam_library/steam_sync TS mirrors deleted; read-only mirror; the 82-STATE-OWNERSHIP amendment; closes the A11 window

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 89-21-PLAN.md — D-25 census (D-30 survivors), design records, ROADMAP SC1/SC4 wording, D-20 sweep and the full gate

### Phase 90: Steam services and TypeScript depot path

**Goal**: The Steam CM session, sign-in, redeem and Refresh are served in-process by Rust, with no TypeScript session or sign-in services left.
**Requirements**: STM-02 (part 1 of 3; split 2026-11-24, `90-CONTEXT.md` D-01/D-02, which also governs 90.1 and 90.2)
**Depends on**: Phase 89
**Research flag**: Standard
**Success Criteria** (what must be TRUE):
  1. Sign-in (QR, credentials, SteamGuard), sign-out and redeem run on native Rust channels, and Refresh runs in Rust behind the scheduled manager shim (P-02), all matching goldens recorded from the TypeScript (live proof in 90.2's gate)
  2. The CM session, anonymous client, token store and configure gate are in-process Rust state; the token stays in the keyring with no new Keychain prompt
  3. The `user*`, `authTrigger`, `tokenStore`, `rustSession`, `logonVerdict`, `anonymousClient`, `clientSetup` and `cm/` TypeScript and their sidecar registrations are deleted in this phase (by name, D-08; the TS that 90.1, 90.2, 94 and 95-97 still call reaches Rust through the scheduled `steam/session/` shims)
  4. Phase 90 closes on goldens and three-OS CI; no signed build checkpoint or live gate (D-03)

**Plans:** 20/20 plans executed in 11 waves; planned 2026-12-02 (decisions P-01 and P-02, how SC3 and SC1 read, user-approved 2026-12-02 as 90-CONTEXT D-23/D-24)

Plans:
**Wave 1**
- [x] 90-01-PLAN.md — steamServicesOracle harness; golden/token, golden/trigger, golden/probe from the TS
- [x] 90-02-PLAN.md — gamelib-steamsvc crate skeleton, steamcm async facade, ports, test loader, CI wiring
- [x] 90-03-PLAN.md — D-07 re-schedule: 89 survivor rows, store mirrors (steamConfigStore 96), 82 table, empty steamsvc schedule

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 90-04-PLAN.md — goldens: session policy, sign-out order, redeem
- [x] 90-05-PLAN.md — goldens: QR and credential/SteamGuard sign-in
- [x] 90-06-PLAN.md — goldens: Refresh orchestration and guided client setup
- [x] 90-07-PLAN.md — Rust token cache (no new Keychain prompt), Keychain source, auth trigger, boot probe

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 90-08-PLAN.md — Rust session policy and in-process configure gate
- [x] 90-09-PLAN.md — Rust guided Steam-client setup
- [x] 90-10-PLAN.md — StoreHost compare-and-set and Rust-built Refresh inputs

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 90-11-PLAN.md — Rust sign-in (QR, credentials, SteamGuard) and sign-out
- [x] 90-12-PLAN.md — Rust redeem
- [x] 90-13-PLAN.md — Rust Refresh orchestration

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 90-14-PLAN.md — shell installs the services: boot jobs in-process, steamsvc rustInvoke channels, sign-in frame, exit

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 90-15-PLAN.md — twelve Steam channels native; sidecar registrations and zod entries deleted; sign-in frame listener

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 90-16-PLAN.md — scheduled TS shim layer under steam/session/

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 90-17-PLAN.md — sidecar rewired onto the shims; session, sign-in, redeem, anon client and client setup TS deleted

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 90-18-PLAN.md — Refresh and auth trigger cut over to Rust; Refresh TS and authTrigger deleted; window closed

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 90-19-PLAN.md — cm/, userTypes, tokenStore relocated and deleted; token-carrying channels retired; port-complete gate

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 90-20-PLAN.md — full gate, README worked example, gate-item map, ROADMAP SC wording

### Phase 90.1: Steam install, update, uninstall and the depot path (INSERTED)

**Goal**: Steam install, update, uninstall and every depot call run in-process in Rust, with no `ShellJobHost` round trip.
**Requirements**: STM-02 (part 2 of 3; decisions in `90-CONTEXT.md`)
**Depends on**: Phase 90
**Research flag**: Standard
**Success Criteria** (what must be TRUE):
  1. Native depot install, update (with the update badge and prompt), uninstall and verify match goldens recorded from the TypeScript
  2. The depot job registry, progress and CDN-token asks are in-process Rust calls; `ShellJobHost` is deleted
  3. The Steamworks Common Redistributables (228980) download is a Rust depot job that the bridge reaches through a shim deleted in 95; `sharedRedistLocks.ts` moves to `bridge/` (D-09)
  4. `depot/`, `depotRust/`, `ShellJobHost` and the install, update and uninstall TypeScript are deleted by name with their sidecar registrations; routing and the Mac Steam adoption tail live in the scheduled interim route shells (`installRouteShell.ts`, `uninstallRouteShell.ts`, deleted in 90.2; user ruling 1), the bridge and bottle halves in scheduled files (95, 96), and the stragglers whose last caller is later (`installFormIpc` 90.2, `setupDownloads` and `safeSteamRemove` 96, `autoUpdateAttempts` 98, the shrunk `steamInstallRuntime`) are schedule rows; it closes on goldens and three-OS CI (D-03)

**Plans:** 29/29 plans complete: 28/28 executed in 12 waves; planned 2026-12-03 (user rulings 1 and 2, the interim route shells and the update-prompt split, recorded in `90-CONTEXT.md`'s 90.1 execution amendments); 1 gap closure (90.1-29, G-90.1-2) planned 2026-12-08

Plans:
**Wave 1**
- [x] 90.1-01-PLAN.md — Steam install oracle harness; golden/plan_select and golden/install_location from the TS
- [x] 90.1-02-PLAN.md — gamelib-steaminstall crate, its ports, call_blocking and the shared golden loader
- [x] 90.1-03-PLAN.md — 90.1 survivor census, two type relocations and the D-07 re-schedule

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 90.1-04-PLAN.md — goldens: plan_build, install_job, bridge_job
- [x] 90.1-05-PLAN.md — goldens: install_flow, resume_cancel
- [x] 90.1-06-PLAN.md — goldens: progress, errors, helper
- [x] 90.1-07-PLAN.md — goldens: update_detect, update_native, update_estimate (the prompt split along ruling 2)
- [x] 90.1-08-PLAN.md — goldens: uninstall, validate, redist
- [x] 90.1-09-PLAN.md — Rust depot selection, retirement, beta branch, install location and bridge-bottle facts
- [x] 90.1-10-PLAN.md — the in-process depot JobHost

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 90.1-11-PLAN.md — Rust progress mapper and install-error classifier
- [x] 90.1-12-PLAN.md — Rust depot plan and depot job
- [x] 90.1-13-PLAN.md — Rust helper requests, native uninstall and delete, validate
- [x] 90.1-14-PLAN.md — Rust update detection I/O and the update prompt (ruling 2)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 90.1-15-PLAN.md — Rust native install terminal and the steam://install route
- [x] 90.1-16-PLAN.md — Rust resume, cancel-delete and queue-head revalidation
- [x] 90.1-17-PLAN.md — Rust native update hand-off, update estimate, opt-in DLC and update info
- [x] 90.1-18-PLAN.md — Rust shared redistributables (D-09) and the bridge depot entry points

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 90.1-19-PLAN.md — the steaminstall context in the shell and its 23 rustInvoke channels

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 90.1-20-PLAN.md — the steamInstallProgress frame and the two native Steam install reads

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 90.1-21-PLAN.md — the steaminstall shim layer and its reply narrowers

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 90.1-22-PLAN.md — the install route shell (ruling 1), the in-flight join and the install cut
- [x] 90.1-23-PLAN.md — the bridge on the steaminstall shims; the D-09 lock and the installdir twin

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 90.1-24-PLAN.md — the uninstall route shell (ruling 1) and the uninstall cut
- [x] 90.1-25-PLAN.md — the non-bridge survivors on the Rust shims; launchUpdateGate.ts (ruling 2)

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 90.1-26-PLAN.md — the TS 90.1 ported, deleted: depot/, depotRust/ and the named files

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 90.1-27-PLAN.md — the depot job channels and ShellJobHost retired; steamInstallPortComplete and the gate-tag floors

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 90.1-28-PLAN.md — full gate, README worked example, gate-item map, ROADMAP SC4 wording and the CONTEXT amendment

**Gap closure** *(G-90.1-2, from 90.1-UAT.md test 2)*
- [x] 90.1-29-PLAN.md — steamInstallProgress wire contract: a Rust-built golden line through the real sidecar transport into the 8-minute stall watchdog (test-only)

### Phase 90.2: Steam launch, Mac Steam adoption and the router (INSERTED)

**Goal**: Every non-bridge Steam operation is served by Rust and `games.ts` is gone, with a thin TS router left only for bridge branches.
**Requirements**: STM-02 (part 3 of 3; decisions in `90-CONTEXT.md`)
**Depends on**: Phase 90.1
**Research flag**: Standard
**Success Criteria** (what must be TRUE):
  1. A user can sign in to Steam (QR, credentials, SteamGuard), get the right redeem errors, and install, update, uninstall and launch a Steam game end to end on a signed 90.2 build installed over a signed 88 build (the six-item gate in `90-CONTEXT.md` D-12, which also carries Phase 89's live items, D-13)
  2. Mac Steam adoption of a GameLib install, including the pending-adoption record and restart-on-Play, works as before
  3. The route verdict is Rust; the thin TS router branches only between bridge TS and Rust shims, and each bridge branch is a schedule row deleted in 95/96/97 (D-04/D-05)
  4. `games.ts`, `gameLaunch`, `steamLaunchWatch`, `directLaunch/`, `macSteam*`, the 90.1 interim route shells (`installRouteShell.ts`, `uninstallRouteShell.ts`) and the remaining non-bridge Steam TS shims and their sidecar registrations are deleted in this phase; no mirror row or shim with only non-bridge callers remains (D-07/D-08)

**Plans:** 41/41 plans complete in 13 waves; planned 2026-12-04 (`f52e28a2f`; user rulings 3 to 8 in `90-CONTEXT.md`'s 90.2 plan-time rulings, the executed reschedules and deviations in its 90.2 execution amendments); 90.2-28 cut the signed v0.15.0 draft; 90.2-29 ran the live gate on it: Gate (90.2): failed (3/6 passed, 3 issue), D-12 not passed, six gaps filed for a gap-closure plan (`90.2-HUMAN-UAT.md` `## Gaps`); gap closure: 12 more plans (90.2-30 to 90.2-41) in 4 gap waves, 12/12 executed, plus quick task 261206-shw; gap re-run (90.2-39) passed 5/5 on v0.15.1 and v0.15.2: Gate (90.2): passed (6/6); code review CR-01 and WR-01 to WR-04 fixed (`90.2-REVIEW-FIX.md`), IN-01 to IN-05 open; verified passed 4/4 on 2026-12-08

Plans:
**Wave 1**
- [x] 90.2-01-PLAN.md — W1: 90.1 disposition precondition, the launch oracle harness, the D-12 live gate file, the route golden family

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 90.2-02-PLAN.md — W2: launch and launch_watch goldens (incl. the native no-prompt parity case)
- [x] 90.2-03-PLAN.md — W2: stop and direct_launch (Mac-native arm) goldens
- [x] 90.2-04-PLAN.md — W2: adoption (mac-steam-managed) and enrich goldens
- [x] 90.2-05-PLAN.md — W2: `gamelib-steamlaunch` crate scaffold, ports, prod, loader, CI wiring
- [x] 90.2-06-PLAN.md — W2: `gamelib-proc` stamped kill (`terminate_stamped_pids`) and `LaunchFlights::adopt_guard`
- [x] 90.2-07-PLAN.md — W2: steamlib `bridge_running` set and its TS write sites (ruling 5)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 90.2-08-PLAN.md — W3: generated `shim_tables.rs` with a parity test (ruling 3)
- [x] 90.2-09-PLAN.md — W3: Rust metadata enrichment
- [x] 90.2-11-PLAN.md — W3: process scan, stamped stop and the native stop cascade
- [x] 90.2-12-PLAN.md — W3: Mach-O probe and the Mac-native direct launch
- [x] 90.2-13-PLAN.md — W3: Mac Steam adoption in Rust and the gate-tag floors
- [x] 90.2-14-PLAN.md — W3: shim census and the D-07 plan-time reschedules

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 90.2-10-PLAN.md — W4: the launch watch
- [x] 90.2-15-PLAN.md — W4: the Rust route verdict and the single isNative copy
- [x] 90.2-16-PLAN.md — W4: bridge launch, stop, DRM, overlay, update-gate and direct-launch lifts

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 90.2-17-PLAN.md — W5: the Rust Play op on the one launch flight
- [x] 90.2-18-PLAN.md — W5: Rust install, uninstall and update routes
- [x] 90.2-19-PLAN.md — W5: uninstall facts and the bottle-or-bridge install lift

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 90.2-20-PLAN.md — W6: shell wiring of nine steamlaunch ops, boot, EOF and exit
- [x] 90.2-21-PLAN.md — W6: `SteamGameHandle` for every bridge and bottle module

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 90.2-22-PLAN.md — W7: eight non-bridge renderer channels go native (D-06)
- [x] 90.2-23-PLAN.md — W7: steamlaunch TS shims, sync mirror reads with parity, last bridge lifts

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 90.2-24-PLAN.md — W8: the thin TS router and its D-04 gate

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 90.2-25-PLAN.md — W9: SC4 deletions, the adoption-state cutover, the port-complete gate

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 90.2-26-PLAN.md — W10: the 90.1 deferred sweep

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 90.2-27-PLAN.md — W11: README section 16, 90-CONTEXT execution amendments, quirk todos, candidate head

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 90.2-28-PLAN.md — W12: clean-worktree proof, three-OS CI, the signed build above v0.14.0 and its identity check

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 90.2-29-PLAN.md — W13: the operator's six-item live gate on the signed build (D-12)

Gap closure (12 plans in 4 waves, planned 2026-12-06 from `90.2-VERIFICATION.md` `gaps:`; 90.2-40 and 90.2-41 split from 90.2-34 and 90.2-31 at plan check):

**Gap wave 1** *(blocked on Wave 13 completion)*
- [x] 90.2-30-PLAN.md — GW1: the five-item gap re-run file, authored before the fixes, and the VALIDATION gap map
- [x] 90.2-31-PLAN.md — GW1: native reads off the blocking pool (`on_plain_thread`) and the audit of every Steam native read (G-90.2-1-HELPER restart half, shell side)
- [x] 90.2-34-PLAN.md — GW1: the direct-launch hand-off follow, launch and watch lines (G-90.2-4-WATCH)
- [x] 90.2-35-PLAN.md — GW1: Refresh traced end to end and the Steam library following its snapshot (G-90.2-X-REFRESH)
- [x] 90.2-40-PLAN.md — GW1: steamlaunch/steaminstall INFO reaches gamelib.log on a release build, and the INFO census (G-90.2-4-WATCH)
- [x] 90.2-41-PLAN.md — GW1: a loud runtime-safe ProcSpawner and Restart Steam now's probe failure bounded (G-90.2-1-HELPER restart half, crate side)

**Gap wave 2** *(blocked on Gap wave 1 completion)*
- [x] 90.2-32-PLAN.md — GW2: the process-table bound and `HelperFailure` causes for the uninstall running check (G-90.2-1-HELPER uninstall half)
- [x] 90.2-33-PLAN.md — GW2: the dropped pending-adoption record traced, every clear logged with its cause, "kept" true by construction (G-90.2-4-ADOPT)
- [x] 90.2-36-PLAN.md — GW2: an update hand-off says "handed to Steam" and the update poll always ends "updating" (G-90.2-2-HANDOFF)
- [x] 90.2-37-PLAN.md — GW2: update-available follows the ACF and Refresh (G-90.2-2-STALE)

**Gap wave 3** *(blocked on Gap wave 2 completion)*
- [x] 90.2-38-PLAN.md — GW3: clean-worktree gap proof, three-OS CI, the signed gap build above v0.15.0 and its identity check

**Gap wave 4** *(blocked on Gap wave 3 completion)*
- [x] 90.2-39-PLAN.md — GW4: the operator's five-item gap re-run on the signed gap build (D-12 items 1, 2, 4 and Refresh)

### Phase 90.3: Steam install, uninstall and launch defect fixes (INSERTED)

**Goal:** Fix the real defects found in the Steam install, uninstall, cancel and launch paths during the 90/90.1/90.2 ports and live gates, as triaged on 2026-12-06 (the "section A" fixes): wrong install target, uninstalls and cancels that fail silently or report the wrong outcome, installdir sanitiser errors, misleading refusal and error copy, and a few launch and library-state bugs.
**Requirements**: TBD
**Depends on:** Phase 90.2 (re-check `watch-posix-already-running` after 90.2-34 lands; the adopted-record uninstall fix waits for 90.2-33)
**Plans:** 11/11 plans complete

Source todos (`.planning/todos/pending/`):
- Install and uninstall data safety: `2026-12-03-steam-install-target-is-usr-share-steam-when-libraryfolders-vdf-is-missing` (major), `2026-12-03-steam-uninstall-part-way-remove-failure-reads-as-a-quiet-refusal` (major), `2026-12-03-steam-uninstall-remove-copy-refusal-sends-no-notice`, `2026-12-03-steam-uninstall-root-null-and-invalid-appid-refusals-send-no-done`, `2026-12-03-steam-uninstall-observe-failure-leaves-the-mirror-installed`, `2026-12-05-steam-uninstall-adopted-leaves-the-record-to-the-reply` (after 90.2-33)
- ACF, cancel and helper: `2026-12-03-steam-acf-installed-depots-reads-a-malformed-acf-as-an-install-with-no-depots`, `2026-12-04-steam-cancel-delete-failed-conflict-scan-leaves-untracked-residue`, `2026-12-04-steam-cancel-delete-shared-installdir-reports-deleted`, `2026-12-03-steam-helper-requests-trust-a-result-line-from-a-killed-helper`, `2026-12-03-steam-validate-crashed-helper-reports-asked-steam-to-verify`
- Installdir and depots: `2026-12-03-steam-sanitize-installdir-rejects-a-contained-name-with-two-dots`, `2026-12-03-steam-sanitize-installdir-accepts-reserved-windows-device-names`, `2026-12-03-steam-depot-selection-skips-a-depot-whose-sharedinstall-is-the-string-0`
- Copy and refusals: `2026-12-04-steam-install-lease-refusal-always-says-sign-in`, `2026-12-04-steam-update-prompt-offers-update-now-for-an-update-already-queued`, `2026-12-03-steam-depot-unavailable-copy-appends-object-object-for-a-plain-object`, `2026-12-04-steam-update-size-error-is-untranslated-english-with-the-raw-refusal-word`, `2026-12-03-steam-unsafe-installdir-message-says-pics-for-an-acf-candidate`, `2026-12-03-steam-stall-copy-without-a-duration-reads-no-progress-for-minutes`
- Launch and library state: `2026-12-06-missing-launch-script-blocks-launch-with-a-vague-error`, `2026-12-05-steam-watch-posix-already-running-at-play-is-never-tracked`, `2026-12-05-amazon-install-shows-not-installed-until-the-game-page-is-reopened`

Plans (5 waves; planned 2026-12-06 with user decisions D-01..D-07; 90.3-11 added 2026-12-07 as the gap closure for todo 23):

**Wave 1**
- [x] 90.3-01-PLAN.md — install target and installdir: D-01 library list, unparsed ACF reads as unknown, `a..b` accepted, reserved device names rejected, ACF wording (todos 1 location half, 7, 12, 13, 19 message half)
- [x] 90.3-02-PLAN.md — queued update behind a paused queue gets a notice, keyed update-size errors, `sharedinstall` read as a flag (todos 14, 16, 18)
- [x] 90.3-03-PLAN.md — a missing before-launch script blocks Play with a dialog naming the path (todo 21, D-02)
- [x] 90.3-04-PLAN.md — uninstall refusal notices, one bounded observe retry, part-way golden made current, three renderer notice kinds; todos 4 and 6 closed per D-03 (todos 2-6)
- [x] 90.3-05-PLAN.md — cancel-delete: failed conflict scan refuses, shared folder reported, D-04 toasts (todos 8, 9)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 90.3-06-PLAN.md — lease refusal word picks copy and affordance, no-library copy, no `[object Object]`, one-minute stall floor (todos 1 install half, 15, 17, 19 log half, 20; depends on 90.3-01)
- [x] 90.3-07-PLAN.md — killed helper is helper-failed, Verify fallback says so (todos 10, 11; depends on 90.3-04)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 90.3-08-PLAN.md — the 12 new keys in the English catalogue, presence baseline, phase gate

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 90.3-09-PLAN.md — posix watch tracks a game already running at Play (todo 22; D-05 precondition: the 90.2 gap round for G-90.2-4-WATCH has landed)
- [x] 90.3-10-PLAN.md — Amazon stale installed state: diagnostics, then the operator's Windows live run (todo 23; D-06, not autonomous)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 90.3-11-PLAN.md — Amazon stale installed state, the fix: nile `installState` keeps the library entry and the stored entry in step (install call moves after the setup check), the missing 90.3-10 SUMMARY, then the operator's second Windows run (todo 23 gap closure; D-06, not autonomous)

### Phase 90.4: Steam redundant-work and consistency tidy-up (INSERTED)

**Goal:** Remove redundant work and inconsistencies that the 90.2 and 90.1 ports kept on purpose (decision D-18: match the old TS exactly). Each item is "skip the redundant call, frame or read, or make the code consistent, then re-record the golden case". No user-visible bug is expected; the point is code quality and pinning shut a latent hazard. Source: the 2026-12-06 todo triage ("tidy-up worth doing" group).
**Requirements**: TBD
**Depends on:** Phase 90.2 (start after it closes, so the gap plans do not change the same code). Once 90.2 closes, re-check the remaining 12-05 quirk todos: any still real join this phase.
**Plans:** 14/14 plans complete (90.4-09 closes UAT gap G-90.4-1; 90.4-10 to 90.4-13 close UAT gap G-90.4-2; 90.4-14 closes UAT gap G-90.4-5)

Source todos (`.planning/todos/pending/`):
- Redundant calls and reads: `2026-12-05-steam-adopted-frame-unwatches-a-watch-already-dropped`, `2026-12-05-steam-install-tail-unwatches-and-pushes-with-no-record`, `2026-12-04-steam-update-prompt-reads-the-bridge-acf-twice-per-play`, `2026-12-04-steam-update-info-size-click-resolves-the-bridge-context-twice`, `2026-12-05-steam-enrich-sequential-fetch-calls-the-store-again`, `2026-12-03-steam-depot-job-cancel-is-sent-to-a-job-that-already-finished`, `2026-12-05-steam-direct-launch-acf-read-before-host-check`, `2026-12-05-steam-play-gate-probes-steam-pid-when-the-reading-decides`
- Redundant frames and indicators: `2026-12-05-steam-enrich-syncing-indicator-flips-when-the-store-answers-nothing`, `2026-12-05-steam-watch-posix-relaunch-while-playing-sends-second-playing`
- Stop path: `2026-12-05-steam-stop-kill-tracked-consulted-on-every-stop`, `2026-12-05-steam-stop-sigterm-attempted-on-a-gone-pid`
- Consistency and latent hazards: `2026-12-04-steam-bridge-resume-verify-takes-a-user-install-lease`, `2026-12-05-steam-launch-joiner-takes-a-non-restart-flight-value`, `2026-12-03-steam-plan-retry-lease-is-released-before-the-next-attempt-uses-it`
- Joined at planning (12-05 re-check): `2026-12-05-steam-restart-now-with-record-fires-exit-at-a-stopped-steam` (fixed in 90.4-02), `2026-12-05-steam-launch-non-numeric-app-id-notes-auth-and-seeds-known-fix` (closed as unreachable in 90.4-04); `...-adoption-gate-consulted-on-linux-launch` and `...-install-tail-no-manifest-still-starts-the-native-handoff-poll` stay pending (not redundant work; behaviour decisions)

Plans (one per wave; Rust plans are chained because the tree is shared and steamlaunch depends on steaminstall):
- [x] 90.4-01-PLAN.md — Wave 1: full-suite baseline; adoption redundant unwatch, install-tail push and Play-gate probe (items 1, 2, 8)
- [x] 90.4-02-PLAN.md — Wave 2: Restart Steam now with a record probes first (12-05 candidate); pin the restart flight value (item 13)
- [x] 90.4-03-PLAN.md — Wave 3: update prompt reuses its bridge ACF read; size click resolves the bridge context once (items 3, 4)
- [x] 90.4-04-PLAN.md — Wave 4: enrich skips complete entries; direct-launch host check first; close items 10, 11, 12 and the unreachable candidate (items 5, 7, 10, 11, 12)
- [x] 90.4-05-PLAN.md — Wave 5 (decision): depot job abort report (item 6)
- [x] 90.4-06-PLAN.md — Wave 6 (decision): metadata syncing indicator (item 9)
- [x] 90.4-07-PLAN.md — Wave 7 (decision): resume lease reason and policy, Rust and TS (item 14a)
- [x] 90.4-08-PLAN.md — Wave 8 (decision): plan-build retry lease (item 14b); VALIDATION sign-off
- [x] 90.4-09-PLAN.md — Gap closure G-90.4-1 (WR-01): the macOS capture path fetches a delisted entry again so a relisted game can clear `is_delisted`; delisted stays terminal for the refresh stage, the TS gate and the enrich op
- [x] 90.4-10-PLAN.md — Gap closure G-90.4-2, wave 1: on macOS a quit Steam no longer reads as adoption (the pid rule needs a different live Steam); no helper spawn while Steam is stopped; a signed-in true->false flip is held one tick (no Open Steam flash)
- [x] 90.4-11-PLAN.md — Gap closure G-90.4-2, wave 2: the watch event, frame and page status carry `steamRunning`
- [x] 90.4-12-PLAN.md — Gap closure G-90.4-2, wave 3: the install end records a pid-less record with Steam stopped; Play and Restart Steam now clear by starting Steam (the "Steam stopped -> no record" model removed)
- [x] 90.4-13-PLAN.md — Gap closure G-90.4-2, wave 4: the stopped-Steam note (Restart Steam now starts Steam), the push validator, and the macOS live check
- [x] 90.4-14-PLAN.md — Gap closure G-90.4-5 (WR-02): a Steam quit inside the D-09 InstallApp delay drops the window, and the fallback fires only for a live Steam (once after a restart sign-in)

### Phase 90.5: Steam quirk fixes (INSERTED)

**Goal:** Fix the Steam behaviour quirks that the Rust ports carried over from the old TypeScript, and settle the two that need a behaviour decision. Fix each in the Rust code with its golden case re-recorded; first check it is still real, and close the ones that are not.
**Requirements**: TBD
**Depends on:** Phase 90
**Plans:** 20/20 plans complete (90.5-20 addresses UAT gap G-90.5-5, live re-test passed 2026-12-21; 90.5-17 to 90.5-19 closed G-90.5-3 and G-90.5-4 under D-12)

Source todos (`.planning/todos/pending/`):

- Code-ready (28): `2026-12-03-steam-dlc-app-ids-turns-a-non-numeric-listofdlc-token-into-nan`, `2026-12-03-steam-plan-build-retries-an-unreadable-licence-list-to-the-bound`, `2026-12-03-steam-progress-stage-event-reads-updating-on-a-repair-or-install`, `2026-12-03-steam-validate-reads-the-running-game-before-checking-the-appid`, `2026-12-04-steam-install-cancel-during-target-resolve-waits-out-the-pics-bound`, `2026-12-04-steam-install-non-numeric-appid-pushes-in-flight-and-has-two-spellings`, `2026-12-04-steam-registered-update-reads-the-running-game-before-checking-the-app-id`, `2026-12-04-steam-registered-update-with-no-acf-hands-off-to-steam`, `2026-12-04-steam-resume-unsafe-installdir-finalizes-a-manifest-for-a-missing-folder`, `2026-12-04-steam-update-estimate-abandons-an-overrunning-summary-instead-of-cancelling-it`, `2026-12-05-steam-direct-launch-relative-pics-workingdir-dropped-at-launch`, `2026-12-05-steam-direct-launch-trusts-a-cached-verdict-until-launch`, `2026-12-05-steam-enrich-malformed-apply-reply-leaves-metadata-written`, `2026-12-05-steam-launch-macos-background-open-is-fire-and-forget`, `2026-12-05-steam-launch-not-in-library-writes-an-empty-recent-entry`, `2026-12-05-steam-launch-rejected-leader-and-joiner-fail-with-different-messages`, `2026-12-05-steam-pending-adoption-malformed-record-is-never-cleared`, `2026-12-05-steam-pending-adoption-read-drops-stateflags-and-buildid`, `2026-12-05-steam-play-signed-out-sends-done-without-steam-starting`, `2026-12-05-steam-restart-failed-probe-counts-as-running-for-30-s`, `2026-12-05-steam-route-bottle-eligible-forced-windows-nests-not-eligible-bridge`, `2026-12-05-steam-route-scan-miss-notice-lists-covered-symbols`, `2026-12-05-steam-route-user-forced-bridge-over-ceg-keeps-drm-wrapped`, `2026-12-05-steam-uninstall-missing-install-path-uses-outside-known-roots-text`, `2026-12-05-steam-update-opt-in-dlc-ids-parsed-to-u32-unrecorded`, `2026-12-05-steam-watch-claim-after-decide-wait-still-sends-launching`, `2026-12-05-steam-watch-unexpected-error-path-via-non-string-library-entry`, `2026-12-06-steam-direct-launch-early-exit-should-offer-to-start-steam-and-turn-off-the-setting`
- Needs a decision (2): `2026-12-05-steam-adoption-gate-consulted-on-linux-launch`, `2026-12-05-steam-install-tail-no-manifest-still-starts-the-native-handoff-poll`

Plans:
**Wave 1**
- [x] 90.5-01-PLAN.md — Plan-time quirks: DLC ids as u32, an unreadable licence list not retried, the stage event branches on the job kind, validate checks the app id first
- [x] 90.5-02-PLAN.md — Install: a non-numeric app id refused before any op with one spelling; a cancel during the target read ends it at once
- [x] 90.5-03-PLAN.md — Update and resume: the app id checked first, no ACF refuses with its own copy, an unsafe installdir skips the finalize
- [x] 90.5-04-PLAN.md — Update estimate: an overrunning or aborted summary is cancelled through the depot job registry
- [x] 90.5-05-PLAN.md — Adoption: a malformed record cleared, stateFlags and buildid kept, steam-starting on signed-out Play, failed probes counted; D-01 and D-02 closed
- [x] 90.5-06-PLAN.md — Play: no empty recent entry, a joiner fails with its leader's message, a failed macOS background open answers false
- [x] 90.5-07-PLAN.md — Watch and direct launch: no late launching, a relative PICS workingdir used, a stale cached verdict recomputed; the stale library-entry todo closed
- [x] 90.5-08-PLAN.md — Enrich: the metadata write rolled back by compare-and-set when the library apply does not land

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 90.5-09-PLAN.md — Route: the scan-miss answer names only uncovered symbols, a missing install_path gets its own refusal, the opt-in DLC edges pinned; two stale route todos closed (D-03)
- [x] 90.5-10-PLAN.md — D-07 Rust, part 1: the early-exit follow pushes offer-play at the grace, or at the window end for a declared launcher (D-10), for Mac-native games only (D-08)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 90.5-11-PLAN.md — D-07 frontend: the early-exit dialog store, routing and dialog (D-09) with its copy (after 90.5-10 and 90.5-09)
- [x] 90.5-12-PLAN.md — D-07 Rust, part 2: a Steam claim offers turning the setting off, a takeover retracts a shown offer (after 90.5-10)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 90.5-13-PLAN.md — D-07 close-out: the dev preview, the toast-exclusion test, the phase gate and the D-07 todo closed (after 90.5-11 and 90.5-12)
- [x] 90.5-14-PLAN.md — Gap closure G-90.5-1, wave 1: Launch without Steam runs the pending-adoption gate before spawning a steam-api game
- [x] 90.5-15-PLAN.md — Gap closure G-90.5-2, wave 1: macOS Steam-claim signal from Steam's gameprocess_log (feasibility verdict D-11, probe, follow wiring)
- [x] 90.5-16-PLAN.md — Gap closure G-90.5-1 and G-90.5-2, wave 2: claim scenarios through the real probe, UAT items 3 and 4, VALIDATION rows, phase gate

**Wave 5** *(gap closure G-90.5-3 and G-90.5-4, D-12; the two plans share no file)*
- [x] 90.5-17-PLAN.md — D-12 Rust: the offer to play brings GameLib to the front (shell raise); a Steam claim with the setting on sends the took-over notice instead of the turn-off dialog kind
- [x] 90.5-18-PLAN.md — D-12 frontend: the took-over notice closes the game's dialog, turns Launch without Steam off for that game by itself, and shows a notice with Undo

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 90.5-19-PLAN.md — D-12 close-out: the turn-off dialog kind retired (D-09), the dialog on the shared setting helper, the dev preview's took-over route, UAT items 3 and 4 rewritten, VALIDATION rows, phase gate

**Wave 7** *(gap closure G-90.5-5, D-12 case (b); blocked on Wave 6 completion)*
- [x] 90.5-20-PLAN.md — G-90.5-5: Steam attaching to the launched pid (a no-command tracked-process line) drops the offer to play, so a user quit gets no dialog; the spawn pid and exit code logged; UAT item 5, VALIDATION rows, phase gate

### Phase 91: Epic (legendary) runner

**Goal**: Epic sign-in, library and game management run from Rust over the bundled legendary binary.
**Requirements**: STO-01
**Depends on**: Phase 88.3 (Lane B; needs `enginewine` from 87, and the in-process funnel, `ManagerHooks` and `knownFixLaunch` from 88–88.3, nothing from Steam)
**Research flag**: Needs deeper research (external binary output formats, Windows process-tree kill and quoting; parsers first with real captured transcripts)
**Success Criteria** (what must be TRUE):
  1. A user can sign in to Epic and see their library, and install, update, repair, move and uninstall a game
  2. An Epic game launches; the EOS overlay installs, updates and is removed live on macOS, per-game enable and the overlay launch env match goldens on Windows and Linux, and the in-game overlay is checked in Phase 99 (91-CONTEXT D-06)
  3. Output parsers pass against real captured legendary transcripts
  4. The legendary TypeScript and its sidecar registrations are deleted in this phase

**Plans:** 24/24 plans complete (91's half of the D-21 split; SC1's sign-in half, SC2's launch half and SC4 are proven in 91.1; 91-21 and 91-22 close the 91-VERIFICATION gaps; 91-23 and 91-24 close UAT gap G-91-1)

Plans:
**Wave 1**
- [x] 91-01-PLAN.md — the live gate contract 91-HUMAN-UAT.md (run at the end of 91.1) with its Structural Reachability Review
- [x] 91-02-PLAN.md — gamelib-legendary and -cli scaffold, dispatch contract, the transcript-replaying stub binary
- [x] 91-03-PLAN.md — capture tool, redaction, leak test, real read-only and failure transcripts, default capture title
- [x] 91-05-PLAN.md — Epic status counts `major_outage` as offline (D-27), folded todo closed

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 91-04-PLAN.md — real install/update/repair/move/import/uninstall transcripts of one small title; EOS size probe
- [x] 91-06-PLAN.md — legendary TS oracle harness and scripted runner; golden/argv and golden/classify

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 91-07-PLAN.md — golden/progress over real transcripts at four fragmentations, CRLF and platform rewrites
- [x] 91-08-PLAN.md — golden/library and golden/library_runner from the TS
- [x] 91-09-PLAN.md — golden/flows and golden/move from the TS
- [x] 91-10-PLAN.md — golden/eos and golden/extra (recorded exchanges) from the TS

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 91-11-PLAN.md — Rust argv builder and parsers; SC3 over every real transcript

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 91-12-PLAN.md — Rust disk readers and in-memory library

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 91-13-PLAN.md — the runner seam over call_runner; refresh, install info, update check

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 91-14-PLAN.md — Rust install and update with progress, retries, third-party installers, cancel and shutdown

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 91-15-PLAN.md — Rust repair, uninstall, import, sync-saves, force-uninstall, EGL sync, install-path change
- [x] 91-19-PLAN.md — shell legendary context and the install/update rustInvoke channels (D-12 shell half)

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 91-16-PLAN.md — shared move-install in gamelib-launch, old-folder delete through gamelib-safety (D-30)
- [x] 91-20-PLAN.md — D-12 typed shims cut the download manager over to Rust; schedule test; full local suite

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 91-17-PLAN.md — the eight EOS overlay ops on macOS, Windows and Linux

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 91-18-PLAN.md — extra info, game overrides and SDL over the engine Fetch; full local suite

**Gap closure, wave 1** *(91-VERIFICATION.md gaps_found)*
- [x] 91-21-PLAN.md — knip ratchet green (capture tool as a knip entry, unused exports dropped, baseline unchanged); debt-marker comments reworded; robocopy bytes/ETA todo

**Gap closure, wave 2** *(blocked on 91-21)*
- [x] 91-22-PLAN.md — launch-options item and STO-01 traceability handed to 91.1 (todo + ROADMAP line); 91-VALIDATION.md brought to the executed state

**Gap closure (UAT G-91-1, three-OS CI red), wave 2** *(after 91-21)*
- [x] 91-23-PLAN.md — move destination and parent joined for the target platform (win32 for robocopy, UNC kept) with the windows golden_move cases replayed under a documented delta; progress-pattern guard made independent of cargo feature unification; G4 PowerShell flake filed as a todo

**Gap closure (UAT G-91-1), wave 3** *(blocked on 91-23)*
- [x] 91-24-PLAN.md — Windows spawns resolve a relative folder-naming program against the spec cwd (gamelib-proc); operator-authorised push and rust-test.yml dispatch, green on all three legs

### Phase 91.1: Epic sign-in, launch hooks and native channels (INSERTED)

**Goal:** Epic sign-in and sign-out, the per-game settings merge, legendary's launch hooks, the Rust-fed Epic library mirror and the Epic-only channels exist in Rust, golden-pinned against the TS, and the app ends green on three-OS CI with the legendary TypeScript still deployed.
**Requirements**: STO-01 (split 2026-11-28, `91-CONTEXT.md` D-09/D-21, which also governs 91.1 and 91.2)
**Depends on:** Phase 91
**Split 2026-12-08** (D-09, operator-approved at plan time; `91.1-RESEARCH.md` § Scope and Split): research found 91 wired 2 of the crate's 30 ops into the app, about 30 plans in all. 91.1 takes the Rust side (oracles, foundations, sign-in/out, launch, library state, channels); 91.2 takes the stub cut-over, the deletions, the signed build and the live gate.
**Success Criteria**: 91's SC1 sign-in half and SC2 launch half are proven by goldens here; SC4 (deletions) and the live gate (`91-HUMAN-UAT.md`) are proven in 91.2 (D-09).
**Carried from 91** (91-VERIFICATION.md, 91-22): the `getLaunchOptions` cut-over must first wire the uncached-title runner path (`legendary_launch_options` answers `install-info-not-cached` where the TS runs `legendary info`; todo `2026-12-03-legendary-launch-options-uncached-title-answers-install-info-not-cached`); the `(91.1)` rows of `91-VALIDATION.md` belong to 91.1; STO-01's traceability row stays `Phase 91 | Pending` until 91.2's live gate passes, so completing Phase 91 or 91.1 does not complete STO-01.
**Plans:** 26/26 plans complete (91.1-25 and 91.1-26 close UAT gaps G-91.1-3 and G-91.1-4)

Plans:
**Wave 1**
- [x] 91.1-01-PLAN.md — CI re-baseline: host-independent oracle profile (runner bin placeholder), CI baseline record, COVERAGE.md
- [x] 91.1-02-PLAN.md — LoginWindow seam hoisted to gamelib-core; Humble re-exports it

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 91.1-03-PLAN.md — TS oracle: per-game settings merge (golden/game_settings in gamelib-engine)
- [x] 91.1-04-PLAN.md — TS oracle: Epic sign-in, user info, probe and the sign-out wipe (golden/user, golden/logout)
- [x] 91.1-05-PLAN.md — TS oracle: legendary launch, launch facts, title and legendarySetup (golden/launch)
- [x] 91.1-06-PLAN.md — TS oracle: getWineFlags and umu (golden/wine_flags) plus the uncached getLaunchOptions case

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 91.1-07-PLAN.md — Rust game_settings merge in gamelib-engine::config; legendary GameSettingsSource filled
- [x] 91.1-08-PLAN.md — Rust get_wine_flags in gamelib-launch, reusing gamelib-wine's umu helpers
- [x] 91.1-09-PLAN.md — Rust Epic sign-out (auth::logout, wipe) golden-equal, cancellable; one Epic cookie host list

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 91.1-10-PLAN.md — Rust Epic sign-in, user info and session probe (auth::login, user_info, probe)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 91.1-11-PLAN.md — Rust legendary launch composition, failure classification and legendary_setup

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 91.1-12-PLAN.md — Sign-in, sign-out, probe and boot reconcile wired to Rust (channels, shims, thin TS handlers, real login window)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 91.1-13-PLAN.md — launch_options asks the runner on a cache miss; four argv quirk fixes

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 91.1-14-PLAN.md — Rust library mirror frames and snapshot; apply_mac_arch and the Mac arch sweep

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 91.1-15-PLAN.md — Rust installed.json watcher (bounded poll) and boot library init; absent-at-boot fix

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 91.1-16-PLAN.md — LegendaryHooks and the RoutedHooks router; force-uninstall and sync-saves hooks and fixes; wine_settings_write stays on the sidecar (D-16 amended, operator 2026-12-08)

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 91.1-17-PLAN.md — TS LegendaryLibraryMirror (read-only), frame listener and bounded boot snapshot pull

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 91.1-18-PLAN.md — Uninstall write path: third-party list fixes and the never-loaded uninstall (four todos)
- [x] 91.1-19-PLAN.md — Library-reader fixes (four todos)
- [x] 91.1-20-PLAN.md — Native legendary slice: isLoggedIn, getUserInfo, getEpicGamesStatus

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 91.1-21-PLAN.md — Native getGameOverride, getGameSdl, egsSync; egl-sync and SDL fixes (readConfig held for 91.2)

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 91.1-22-PLAN.md — Native EOS overlay channels (eight); four EOS code fixes

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 91.1-23-PLAN.md — Remaining generic ops wired as rustInvoke channels for 91.2's stub; parity and route-reach tests; GraphQL fix

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 91.1-24-PLAN.md — Full local suite, operator-authorised push, three-OS CI proof recorded; STO-01 stays Pending

**Gap closure (UAT G-91.1-3), wave 1**
- [x] 91.1-25-PLAN.md — Gap closure G-91.1-3 (WR-02): each store's boot reconcile leg has its own try/catch, so a rejected Epic signed-in check no longer skips the GOG `getUserDetails` refresh

**Gap closure (UAT G-91.1-4), wave 2** *(after 91.1-25: shared VALIDATION and disposition files)*
- [x] 91.1-26-PLAN.md — Gap closure G-91.1-4 (WR-04): `legendary_library_init` bounded by the shell boot's shared `LIBRARY_INIT_TIMEOUT` (45 s, under the sidecar cap); the five long legendary read ops (get_install_info, launch_options, refresh, list_updateable, extra_info) unbounded with a numbered reason; local only, no push

### Phase 91.2: Epic stub cut-over, TS deletion and the live gate (INSERTED)

**Goal:** The legendary TS stub cuts over to the Rust ops built in 91.1, the legendary TypeScript is deleted, the ownership and schedule amendments land, and the Phase 91 live gate (`91-HUMAN-UAT.md`) is run on a signed build.
**Requirements**: STO-01 (split 2026-11-28, `91-CONTEXT.md` D-09/D-21, which also governs 91.2; split from 91.1 on 2026-12-08)
**Depends on:** Phase 91.1
**Success Criteria**: 91's SC4 (deletions) is proven here, and the live gate stays at the end of this phase (D-09). STO-01's traceability row moves off `Pending` only when the gate passes.
**Plans:** 37/37 plans complete (33-37: gap closure for verification gap CR-30 and review warnings WR-01, WR-02, WR-30, WR-31, WR-60)

Plans:
**Wave 1**
- [x] 91.2-01-PLAN.md — (W1) Windows clippy ratchet runs always, win32 ceilings re-measured, CI baseline recorded (D-49, D-50)
- [x] 91.2-02-PLAN.md — (W1) idle bound on the long legendary reads and extra_info timeouts (D-51, IN-04)
- [x] 91.2-03-PLAN.md — (W1) Windows no-PowerShell branch spawns the absolute legendary.exe (D-47)
- [x] 91.2-04-PLAN.md — (W1) EOS fixes before the gate: not-signed-in version, line probe, declined prefix, remove line (D-52, D-54)
- [x] 91.2-05-PLAN.md — (W1) mirror fresh before a library-changing op replies; full-frame log line (D-53)
- [x] 91.2-06-PLAN.md — (W1) native readConfig and the once-per-boot native-path lines (D-53)
- [x] 91.2-07-PLAN.md — (W1) default_save_path as a golden-first Rust op

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 91.2-08-PLAN.md — (W2) the bits32 Windows-reinstall offer as a Rust frame, before the deletion (D-48)
- [x] 91.2-09-PLAN.md — (W2) default-save-path channel and save_sync cut over; IN-05

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 91.2-10-PLAN.md — (W3) clear_cache and cleanup channels; their readers cut over

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 91.2-11-PLAN.md — (W4) thin router pair, library shims, construction switch (D-42 wave G)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 91.2-12-PLAN.md — (W5) sign-in pass and protocol loader cut over (D-42 wave G)

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 91.2-28-PLAN.md — (W6) launch path traced and TS launch hooks trimmed; TS watcher boot step off (D-42 wave G)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 91.2-13-PLAN.md — (W7) cut-over CI proof and the operator's dev-build check (D-41, checkpoint)

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 91.2-14-PLAN.md — (W8) Epic TypeScript deleted by name behind legendaryPortComplete (D-42 wave H)

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 91.2-29-PLAN.md — (W9) schedules, 82-STATE-OWNERSHIP, router guard, DI ceilings and knip follow the deletion

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 91.2-15-PLAN.md — (W10) remaining source-text and flow gates follow the deletion; wave H CI

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 91.2-16-PLAN.md — (W11) D-46 todo sweep and the crates README
- [x] 91.2-17-PLAN.md — (W11) progress parser fixes (D-48 A)
- [x] 91.2-18-PLAN.md — (W11) extra-info slug encoding and User-Agent (D-52, D-54)
- [x] 91.2-19-PLAN.md — (W11) MemoryError retry and the install/repair finished lines (D-48 B)
- [x] 91.2-20-PLAN.md — (W11) robocopy exit code, no purge, progress bytes (D-48 D)
- [x] 91.2-21-PLAN.md — (W11) library and disk reader fixes (D-48 C)

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 91.2-30-PLAN.md — (W12) one install or update per app in flight; third-party installer exit code (D-48 B)

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 91.2-22-PLAN.md — (W13) update and import fixes, update finished line (D-48 B)

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 91.2-23-PLAN.md — (W14) legendary move: prefix, undo on record failure, every store's installs (D-48 D)

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 91.2-24-PLAN.md — (W15) Mac install post-steps moved to Rust (D-48 B)

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 91.2-25-PLAN.md — (W16) three-OS CI proof, then the signed build on the operator's OK, pre-approved 2026-12-09 (D-38, checkpoint)

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 91.2-31-PLAN.md — (W17) the gate contract's deferred rows re-checked at the build head (D-40, D-53)

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 91.2-26-PLAN.md — (W18) the live gate with the operator; STO-01 only on a pass (D-40, checkpoint)
- [x] 91.2-32-PLAN.md — (W18, gap closure for 26's item 1, D-39) on signed v0.15.4: a null manifest_path no longer refuses the Epic snapshot, the shell's packaged public dir is build/ so Rust legendary ops find the binary, the boot Epic status check asks the page inside the monitor's first round

**Wave 19** *(blocked on Wave 18 completion)*
- [x] 91.2-27-PLAN.md — (W19) EOS panel hidden on macOS after the gate (D-45)

**Wave 20** *(gap closure; blocked on Wave 19 completion)*
- [x] 91.2-33-PLAN.md — (W20, gap) CR-30: the router forwards an aborted Epic update as abort; WR-31: a cache clear and a language change wait for their Rust clears before the refresh or refetch
- [x] 91.2-34-PLAN.md — (W20, gap) WR-01: a run that does not hold an app's claim never displaces its abort entry, and a read's idle watch ends only its own run

**Wave 21** *(blocked on Wave 20 completion; shared Rust build)*
- [x] 91.2-35-PLAN.md — (W21, gap) WR-60: the fake robocopy fails closed; WR-02: the Windows move copies, then deletes the old folder through gamelib-safety

**Wave 22** *(blocked on Wave 21 completion; shared Rust build)*
- [x] 91.2-36-PLAN.md — (W22, gap) WR-30: a 32-bit Mac verdict found at boot is held and sent to the sidecar at READY

**Wave 23** *(blocked on Wave 22 completion)*
- [x] 91.2-37-PLAN.md — (W23, gap) the review ledger marks the six fixed; the operator pushes main; CI read against the D-49 carve-out (checkpoint)

### Phase 92: GOG runner (Rust side)

**Goal**: The GOG runner exists in Rust over the bundled gogdl and comet binaries, proven by goldens and three-OS CI, while the GOG TypeScript stays deployed.
**Requirements**: STO-02 (split 2026-11-27, `92-CONTEXT.md` D-01; re-split 2026-12-11, D-20, which governs 92, 92.1 and 92.2)
**Depends on**: Phase 91.2
**Research flag**: Needs deeper research (gogdl/comet binary formats, save-sync output, Windows kill and quoting)
**Success Criteria** (what must be TRUE):
  1. Rust GOG argv builders, parsers, sign-in, library, install-family, setup/elevation, saves, launch, presence and playtime pass goldens recorded from the TS, on the three-OS CI matrix
  2. Discord rich presence is absent by the recorded operator decision, not by accident: a gate test fails if a Discord client or toggle returns (D-08)
  3. `92.2-HUMAN-UAT.md` (the one operator gate, D-02) is written before any 92 code

**Plans:** 36/36 plans complete (planned 2026-12-11, 14 waves into 15 after the 92-24/92-26 split; chunked, `92-PLAN-OUTLINE.md`; handoff to 92.1/92.2 is written by 92-25)

Plans:
- [x] 92-01-PLAN.md (the 92.2 gate contract, written before any 92 code)
- [x] 92-02-PLAN.md (every 92 survivor, mirror cell and ownership cell retargeted to 92.1 or 92.2)
- [x] 92-03-PLAN.md (the gamelib-gog and gamelib-gog-cli scaffold: op slices, ports, stub harness, three-OS CI entry)
- [x] 92-04-PLAN.md (the SC2 Discord-absent gate, `powershell_literal` made pub, D-10 confirmed at HEAD)
- [x] 92-05-PLAN.md (the D-05 read-only gogdl capture arm: 10 real transcripts with OS twins, the library GETs and the leak gate)
- [x] 92-06-PLAN.md (the GOG TS oracle harness and `golden/runner`: 33 cases over the gogdl subcommands and three host platforms)
- [x] 92-07-PLAN.md (the D-05/D-03 gogdl lifecycle capture arm: real install, update, repair, interrupted and resumed installs, launch and comet, the uninstall layout, and synthetic save-sync, 60 transcripts with twins)
- [x] 92-08-PLAN.md (`golden/auth`: 49 cases of the TS sign-in, credentials, session probe, user details and sign-out over the real auth transcripts)
- [x] 92-09-PLAN.md (`golden/library`: 93 cases of the TS library refresh, D-11 clear races, installed overlay with the D-09 BEFORE-case, boot init, install info, updates and reads)
- [x] 92-10-PLAN.md (`golden/launch` and `golden/hooks`: 56 cases of the TS `GOGGame.launch` argv, wine flags, comet, REDmod and setup-required, and 29 cases of each GOG op on the `launchManagerCall` wire)
- [x] 92-11-PLAN.md (`golden/parsers`, `golden/elevation` and `golden/install`: 105 progress, carry-over, boundary and resume cases over every transcript, 349 elevation vectors in 11 files, and 72 cases of the TS install family with its rig)
- [x] 92-12-PLAN.md (`golden/saves` and `golden/presence_playtime`: 61 cases of the TS save paths and save-sync loop on three platforms, 65 cases of presence, playtime and achievements, and the T-92-55 token-in-log fix)
- [x] 92-13-PLAN.md (Rust `command.rs` and `parse/`: typed gogdl argv builders and one-shot parsers, replayed against 33 runner cases, 216 other-family argv calls, 105 `golden/parsers` cases and every real transcript; four progress quirks fixed in their own commits)
- [x] 92-14-PLAN.md (Rust `run_gogdl` over `call_runner` with the `gog_version` tracer, `golden/runner` and 16 real transcripts replayed through it, the idle bound, the 14 GOG request builders proved against 237 recorded requests, and the nine store accessors)
- [x] 92-15-PLAN.md (Rust `gogdl auth` credentials: TTL cache and one spawned, shutdown-registered fetch shared by concurrent callers, the `gog_probe_session` verdict, the `users.gog.com` account read, `golden/auth` replayed at 27 cases; the two owed quirks fixed as named deltas)
- [x] 92-16-PLAN.md (Rust GOG Windows elevation, setup and redistributables: one shared PowerShell escaper, UTF-16-bounded `-EncodedCommand` batches, the notice lead and retry question ending on shutdown, `golden/elevation` at 349 vectors and every `setup--`/`redist--` case replayed; ops `gog_setup` and `gog_redist_queue_element`)
- [x] 92-17-PLAN.md (Rust GOG sign-in and sign-out: `gog_login` over stub `gogdl auth --code` with the `gogSignInChanged` frame, `gog_logout` in the TS order under a shutdown registrant with the macOS cookie wipe, `golden/auth` replayed whole at 49 cases; five named deltas)
- [x] 92-18-PLAN.md (Rust GOG library core: the single-flight refresh (one flight, at most three passes, a clear generation read through a host barrier, one batch write), the installed overlay computed at every read, frame and push, and `mirror.rs` as the one commit point for the 92.1 mirror; `golden/library` replayed at 32 cases; four named deltas, D-09 last)
- [x] 92-19-PLAN.md (Rust GOG library reads: `gog_install_info` runs `gogdl info` once and caches it under a key that no longer holds the branch password, builds and the private branch password as a `Secret`, update checks, the pinned flag, the offline-installer check at the head of `load_local` and the gogdl manifest restore 92-20's boot reuses; `golden/library` replayed at 47 more cases; four named deltas)
- [x] 92-20-PLAN.md (Rust GOG presence, playtime, achievements and the bounded boot init under the shutdown contract: a 300 s keep-alive stopped by the token that holds a registrant only while its POST runs, a quit-time DELETE answering inside its bound, a queue drain whose lock a dropped future releases, `boot::init` bounded by the token, `gog-boot` and 45 s with the Mac arch sweep behind a probe parameter; `golden/presence_playtime` replayed at 65 and the `init--` cases at 14; six named deltas)
- [x] 92-21-PLAN.md (Rust GOG install and update: `gog_install` and `gog_update` run gogdl under a per-app abort claim with progress sent as `progressUpdate` and `gogProgress` frames over a resume baseline that survives an abort, the install record written and the installed map refreshed, Windows setup with the withdrawal of a failed one, DLC uninstallers and the `gog-redist` entry; `golden/install` `install--` and `update--` replayed at 25 of 25; nine named deltas, an install in flight shut down inside the exit budget)
- [x] 92-22-PLAN.md (Rust GOG cloud saves: `gog_default_save_paths` resolves remote-config save templates without a shell (a native path through `$VAR`, `${VAR}`, `%VAR%`, `~` and the real path, a Wine title through `winepath`, a Windows Documents the caller could not read left out) and `gog_sync_saves` runs one gogdl `save-sync` per location and stores the timestamp it printed; `golden/saves` replayed at 61 of 61; six named deltas, the owed quirks fixed after parity: a closed set of four sync directions, no path in a log line, no locations for a native Linux build)
- [x] 92-23-PLAN.md (Rust GOG repair, import, move, uninstall and force-uninstall: `gog_uninstall` removes the install and support folders through `gamelib-safety` (a refusal, an unknown verdict or a census that could not be read changes nothing) around the save folders it keeps, `gog_repair`, `gog_import` (another product's folder refused before any write) and `gog_move_install` (the shared mover, the old folder removed through the guard); `golden/install` `repair--`, `import--`, `move--` and `uninstall--` replayed at 32 of 32; seven named deltas, a repair in flight shut down inside the exit budget)
- [x] 92-24-PLAN.md (Rust GOG launch: `launch::launch` runs a game through gogdl as a Game in the TS order, comet beside it as a Helper holding a `gog-comet` registrant and stopped however the run ends, the Cyberpunk REDmod deploy and the two CLI-only REDmod ops; `golden/launch` replayed at 56 of 56 with seven named deltas, the four D-13 fixes one commit and key each)
- [x] 92-26-PLAN.md (Rust GOG launch hooks: `GogHooks` answers the eight gog `ManagerHooks` over `launch::launch` and the presence, playtime, saves and force-uninstall functions, a `-`-leading app name failed before any launch step; `golden/hooks` replayed at 29 of 29 with three named deltas; comet proven by process to die with the game and at the exit budget while the game survives)
- [x] 92-27-PLAN.md (gap closure: one host-path helper set in `gamelib_gog::testing` (`host_form`, `host_form_value`, `plain_root`) with both-arm vectors, golden/runner replayed through it at 33 of 33, the host-path unit tests in the host's form, WR-04 gogdl and comet resolution fail closed with no public directory, WR-06 activity table keyed by an argv hash)
- [x] 92-28-PLAN.md (gap closure, superseded: the library oracle's zlib-dependent gen-2 case was deleted with the GOG TS oracles in 92.1-16; the golden is unchanged, no code edit)
- [x] 92-29-PLAN.md (gap closure: the auth, library (three binaries over one rig) and presence/playtime goldens compare both sides through the 92-27 host-form helper, so darwin recordings replay on windows-latest; floors held at 49, 32, 14, 47 and 65, no fixture edited)
- [x] 92-30-PLAN.md (gap closure: the launch and hooks rig's `same_on_host` and golden_saves' `same` compare both sides through the 92-27 host-form helper, and saves_stub expects the plain form of the canonicalised save folder; floors held at 56, 29 and 61, no fixture edited)
- [x] 92-31-PLAN.md (gap closure: the install rig roots in `plain_root` and its lifecycle mover maps a Windows-form profile destination back into the profile and refuses any other, so the strays under the crate directory are gone and not re-made; golden_install and golden_setup compare both sides through the 92-27 host-form helper, and install_stub and lifecycle_stub expect `join_path(windows_paths, ..)`; floors held at 25, 32 and 18, no fixture edited)
- [x] 92-32-PLAN.md (gap closure: launch_stub and shutdown_comet_stub run the host's own context and end their stubs through the 92-27 helpers; the `answered` red was the test's race, not production: the launch ends on the shutdown token itself, so the race now names its cause by the token's state when the launch finishes, with every assertion kept)
- [x] 92-33-PLAN.md (gap closure: `gog_setup` refuses a non-plain app name with `gog_setup:bad-args` before any manifest or support path is built (WR-05), and an aborted `gogdl redist` run answers `abort` instead of `done`, recorded as delta `gog-redist-update-abort-answers-abort` (WR-01); floors held at 18, 25 and 32)
- [x] 92-34-PLAN.md (gap closure: WR-02, the playtime drain keeps a session queued while it posts (the queue's read-modify-writes are serialised and the final write keeps every entry it did not read) and two drains in one process post each session once (an in-process single flight in front of the persisted lock); recorded as deltas `gog-playtime-drain-keeps-late-sessions` and `gog-playtime-drain-single-flight`; presence_playtime held at 65)
- [x] 92-35-PLAN.md (gap closure: the local proof of the gap closure and per-task map in 92-VALIDATION.md, every floor held, zero strays; the twelve 92-REVIEW findings each have a disposition and an owner in 92-HANDOFF.md, three todos for IN-03, IN-04, IN-05, and the IN-02 carry-forward in 92.1-18-PLAN.md; two clippy-ratchet warnings and two shell-crate tests red, none 92's)
- [x] 92-36-PLAN.md (gap closure: the gap head pushed fast-forward to phase-92-gog-rust, scan hits 0 on every range; four fix rounds and one operator-authorised fifth round; both workflows ran on `66ef8127dc`: every gamelib-gog and gamelib-gog-cli test binary passes on ubuntu, macOS and Windows and test.yml is green, the last Windows red (`golden_saves` `path--darwin--symlink`) being a verbatim-root artifact of the test rig, cleared in the rig; rust-test.yml keeps a hung leg's log; the carve-out and clippy-ratchet reds are todo-tracked or 92.1-owned)
- [x] 92-02..92-26 (see `92-PLAN-OUTLINE.md`; 92-24 launch and 92-26 hooks are the split of the original 92-24; 92-25 closes the phase)

### Phase 92.1: GOG cut-over and TS deletion (INSERTED)

**Goal**: GOG runs from Rust in the app, and the GOG TypeScript is deleted.
**Requirements**: STO-02 (`92-CONTEXT.md` D-20)
**Depends on**: Phase 92
**Handoff from 92**: read .planning/phases/92-gog-amazon-and-sideloaded-runners/92-HANDOFF.md before planning
**Research flag**: Standard (the 91.1/91.2 cut-over shape)
**Success Criteria** (what must be TRUE):
  1. The shell GOG ctx, boot task, GOG-only native channels (D-21), mirror frames and the GOG arm of `RoutedHooks` are live; cross-runner channels stay on a thin scheduled GOG router until 92.2
  2. The gog TypeScript, `save_sync` and their sidecar registrations are deleted by name behind a port-complete gate test
  3. Schedules, ownership and knip follow the deletion; three-OS CI is green

**Plans:** 18/18 plans complete (planned 2026-12-13; 13 waves; shares `92-CONTEXT.md`; every `## 92.1` line of `92-HANDOFF.md` is landed in a plan and closed by 92.1-18)

Plans:
**Wave 1**
- [x] 92.1-01-PLAN.md — (W1) shell GogCtx on the shared LaunchCtx, generic rustInvoke arm, twelve library channels, READY full frame, gogChannelParity

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 92.1-02-PLAN.md — (W2) game, saves, setup, probe, presence and playtime channels; the new `gog_clear_cache` op

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 92.1-03-PLAN.md — (W3) the 28 gogrust TS shims and gogShimSchedule
- [x] 92.1-04-PLAN.md — (W3) the `gog` native slice: getGogdlVersion, getGOGLinuxInstallersLangs, get/setPrivateBranchPassword, getGogDiscounts (D-21)
- [x] 92.1-05-PLAN.md — (W3) the two 92-23 quirks fixed as deltas (import with no install info, elevated log line paths)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 92.1-06-PLAN.md — (W4) TS GogLibraryMirror and the library, progress, awaiting-user and sign-in frame listeners

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 92.1-07-PLAN.md — (W5) thin GogRouterGame/GogRouterLibrary built (not constructed) and the `facade` golden recorded from the TS

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 92.1-08-PLAN.md — (W6) the shell's bounded GOG boot task and the gog arm of RoutedHooks

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 92.1-09-PLAN.md — (W7) native syncGOGSaves and the two Cyberpunk REDmod channels

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 92.1-10-PLAN.md — (W8) the construction switch to the router; TS GOG boot legs off with their Rust twins on; presence and playtime hooks to Rust

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 92.1-11-PLAN.md — (W9) the `gog-presence` exit drain, redist and 32-bit hand-offs held to READY, runner-log rotation
- [x] 92.1-12-PLAN.md — (W9) probe pass GOG arm over gog_probe_session with the Rust epoch; TS launch hooks' GOG arm removed
- [x] 92.1-13-PLAN.md — (W9) native authGOG and logoutGOG (send), the GOG cookie list from the crate
- [x] 92.1-14-PLAN.md — (W9) getDefaultSavePath dispatch, clearCache over Rust, the download manager's GOG imports replaced

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 92.1-15-PLAN.md — (W10) gate-literal reachability, the cut-over proof and the operator's dev-app check (checkpoint)

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 92.1-16-PLAN.md — (W11) the GOG TypeScript, save_sync and gogOracle deleted by name behind gogPortComplete

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 92.1-17-PLAN.md — (W12) schedules, 82-STATE-OWNERSHIP, DI ceilings and knip follow the deletion

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 92.1-18-PLAN.md — (W13) remaining gates, the push (checkpoint) and three-OS CI, the 92.1 handoff ledger

### Phase 92.2: Amazon, sideload and sign-in probe, Rust side (INSERTED)

**Goal**: Amazon (nile), sideload with `storeManagerCommon`'s `launchGame`, and the generic sign-in probe pass exist in Rust, proven by goldens recorded from the TypeScript and three-OS CI. The TypeScript stays deployed; the cut-over is 92.3 (split at plan time, 2026-12-15: ~45 plans over the 25-plan threshold of 2026-12-12).
**Requirements**: STO-03 (`92-CONTEXT.md` D-01, D-20; completes in 92.3)
**Depends on**: Phase 92.1
**Handoff from 92**: read .planning/phases/92-gog-amazon-and-sideloaded-runners/92-HANDOFF.md before planning
**Research flag**: Needs deeper research (nile binary format); shares `92-CONTEXT.md`
**Success Criteria** (what must be TRUE):
  1. nile argv builders, parsers, sign-in, library, install family, setup and Windows post-install, launch and `NileHooks` pass goldens recorded from the TS over real nile v1.2.0 transcripts (D-05, D-06), on three-OS CI
  2. sideload (own `gamelib-sideload` crate) add/remove, uninstall through `gamelib-safety`, launch and `SideloadHooks` pass goldens recorded from the TS
  3. The probe pass is a Rust leaf crate (`gamelib-signin`) with every TS vector ported, and the Rust cross-store census exists
  4. Every flagged schedule row (F-L, F-S, F-D, F-U) and every GOG router row is retargeted to its surviving caller's phase (cross-runner channels to 98), each with its reason

**Plans:** 37/37 plans complete

Plans:
**Wave 1**
- [x] 92.2-01-PLAN.md — Retarget every deletedBy 92.2 row to 92.3 or its surviving caller's phase (GOG routers and cross-runner channels to 98, H2)
- [x] 92.2-02-PLAN.md — gamelib-nile and gamelib-nile-cli scaffold, slices, stub, three-OS CI pin
**Wave 2**
- [x] 92.2-03-PLAN.md — capture:nile read-only transcripts, nileRedact fork, leak scans, network-down (operator)
- [x] 92.2-04-PLAN.md — TS nile oracle harness; golden/runner and golden/auth
- [x] 92.2-05-PLAN.md — Sign-in probe vectors (verdict, epochs, outcomes, pass) and nile classify goldens
**Wave 3**
- [x] 92.2-06-PLAN.md — Lifecycle capture on the operator's Amazon title (install, interrupted, verify, update, import, uninstall, launch if permitted)
- [x] 92.2-07-PLAN.md — golden/library and golden/parsers
- [x] 92.2-08-PLAN.md — gamelib-signin crate: epochs, verdict, outcomes replay; CI pin
- [x] 92.2-10-PLAN.md — Launch rig; golden/launch and golden/hooks for nile
**Wave 4**
- [x] 92.2-09-PLAN.md — golden/install and golden/setup
- [x] 92.2-11-PLAN.md — The Rust sign-in pass (bound, fence, sources, shutdown)
- [x] 92.2-12-PLAN.md — Sideload and storeManagerCommon goldens (library, uninstall, launch, hooks)
**Wave 5**
- [x] 92.2-13-PLAN.md — nile NileCommand argv, line/progress/JSON parsers, probe classifiers
**Wave 6**
- [x] 92.2-14-PLAN.md — gamelib-sideload crate (no binary, no CLI): library, uninstall via gamelib-safety, launch, SideloadHooks
- [x] 92.2-15-PLAN.md — run_nile over call_runner, nile_version, golden/runner replay, shutdown and idle bounds
**Wave 7**
- [x] 92.2-16-PLAN.md — nile auth: login data, register, logout, user data, probe with epoch, nileSignInChanged
- [x] 92.2-17-PLAN.md — nile library: single-flight refresh, install info, JSON5 fuel, mirror
**Wave 8**
- [x] 92.2-18-PLAN.md — nile install, update, repair with progress; setup and Windows post-install
- [x] 92.2-19-PLAN.md — nile launch and NileHooks
- [x] 92.2-21-PLAN.md — Rust cross-store census with a reader per store; GOG empty-wine-path save fix (delta)
**Wave 9**
- [x] 92.2-20-PLAN.md — golden/lifecycle; nile uninstall, import, move (gamelib-safety), force-uninstall
**Wave 10**
- [x] 92.2-22-PLAN.md — Pre-push scan, push to phase branch, three-OS CI proof, 92.2-HANDOFF ## 92.3 checklist, Closed in 92.2

Gap closure (92.2-HUMAN-UAT, 2026-12-18):
**Wave 1**
- [x] 92.2-23-PLAN.md — Sign-out census counts the store's own cookies, Amazon and GOG (G-92.2-6)
- [x] 92.2-24-PLAN.md — GOG setup inside a launch runs on the launch's engine; failed setup undoes the bottle mark; empty winepath fails setup (G-92.2-2)
- [x] 92.2-25-PLAN.md — Sideload game page badge and grid floor, 100-15 Task 1 carried out here (G-92.2-7, G-100-9)
- [x] 92.2-26-PLAN.md — Library-after-sign-in instrumentation only; gaps stay open (G-92.2-5, G-92.2-6b)
**Wave 2**
- [x] 92.2-27-PLAN.md — nile setup inside a launch on the launch's engine, with the undo (G-92.2-2)
- [x] 92.2-28-PLAN.md — Run records its error-handler verdict; GOG "didn't start" launch dialog; key in 49 locales (G-92.2-2)
**Wave 3**
- [x] 92.2-29-PLAN.md — Amazon "didn't start" launch dialog; combined launch-path test run (G-92.2-2)

Gap closure (92.2-VERIFICATION, 2026-12-19):
**Wave 1**
- [x] 92.2-30-PLAN.md — GOG setup in a launch: only a curable failure takes the bottle mark back, once per session; a quit takes it back (CR-02, WR-27)
- [x] 92.2-32-PLAN.md — GOG move and update answer done when only the trailing setup failed, with a warning (WR-28)
- [x] 92.2-33-PLAN.md — nile app name ends at the `--` separator, so the capture file and error handler get the app id (WR-29)
- [x] 92.2-34-PLAN.md — Engine context reads a catalog that follows the UI language; launch dialogs translated (G-92.2-2, 49 locales)
**Wave 2**
- [x] 92.2-31-PLAN.md — nile setup off Windows judges each PostInstall exit; launch undo bounded like GOG's (WR-27, CR-02)
**Wave 3**
- [x] 92.2-35-PLAN.md — Reproduce library-after-sign-in with the trace on a dev build; record one outcome: fix-ready for 92.2-36, or out of scope / not reproduced with a triaged todo (G-92.2-5, G-92.2-6b; operator)
**Wave 4**
- [x] 92.2-36-PLAN.md — On a fix-ready reproduction: regression test and fix at the recorded layer, remove the 92.2-26 trace, resolve the debug note; otherwise a recorded no-op (G-92.2-5, G-92.2-6b)

Gap closure (92.2-UAT, 2026-12-20):
**Wave 1**
- [x] 92.2-37-PLAN.md — Test-only: gog launch rig roots at the plain path (Windows); nile install_stub checks only what pipe merges keep, plus a drain check, on every OS (Linux); three-OS CI proof is a human-gated push (G-92.2-CI-2)

### Phase 92.3: Amazon and sideload cut-over, ManagerHooks deletion and the gate (INSERTED)

**Goal**: Amazon and sideloaded apps run from Rust in the app, the nile and sideload TypeScript and the non-Steam `ManagerHooks` arms are gone, and the one operator gate passes.
**Requirements**: STO-03 (`92-CONTEXT.md` D-02, D-20)
**Depends on**: Phase 92.2
**Success Criteria** (what must be TRUE):
  1. A user can sign in to Amazon, see the library, and install, launch and uninstall an Amazon game; a sideloaded app can be added, launched and removed as before
  2. The nile and sideload TypeScript, `storeManagerCommon`, the generic sign-in probe (D-22) and their sidecar registrations are deleted behind port-complete gates; every per-store `ManagerHooks` arm except Steam is deleted (the Steam arm and `wine_settings_write` are owed to 90.x/98); cross-runner channels stay on thin routers scheduled for 98
  3. Schedules, `82-STATE-OWNERSHIP` and knip follow the deletion, and three-OS CI is green
  4. The operator gate for GOG, Amazon and sideload together (`92.2-HUMAN-UAT.md`, kept at that path; only `run_by:` and the CONDITIONAL literals change) passes on a signed build installed over the previous signed build (D-02)

**Plans:** 21/21 plans complete

Plans:
**Wave 1**
- [x] 92.3-01-PLAN.md — Reconcile the inherited 92.3 checklist against these plans, install the one shell `NileCtx`, and give every nile op the
- [x] 92.3-02-PLAN.md — Make the nile crate the owner of the Amazon account copy the app reads after a restart, and retire the probe's duplicate
- [x] 92.3-03-PLAN.md — Fix, in the crate and before the shell routes to it, the sideload quirks 92.2-14 copied from the TypeScript as "a later
- [x] 92.3-04-PLAN.md — Record what the TypeScript nile and sideload managers answer for the reads the thin routers will serve themselves, and
- [x] 92.3-05-PLAN.md — Pin the 92.2-owned gate literals to the Rust code that will emit them once the TypeScript is gone, and write down every

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 92.3-06-PLAN.md — Install the shell's sideload context with real ports and give the two sideload ops the router needs a channel each, with
- [x] 92.3-07-PLAN.md — Give the sidecar its read-only nile mirror, the typed shims for every nile channel, and the progress and awaiting-user

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 92.3-08-PLAN.md — Build the shell's sign-in owner, complete but switched off
- [x] 92.3-09-PLAN.md — Build the thin nile and sideload routers that will replace the TypeScript managers, held to what those managers
- [x] 92.3-10-PLAN.md — Give `RoutedHooks` its nile and sideload arms over the 92.2 crates' hooks, switch sideload launches to Rust now, and have
- [x] 92.3-11-PLAN.md — Make the two remaining cross-runner TypeScript dispatchers with no Steam leg native, and delete what they leave behind

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 92.3-12-PLAN.md — Switch Amazon and sideloaded games from the TypeScript managers to the thin routers over Rust, with the Rust nile
- [x] 92.3-13-PLAN.md — Move the removal census from the TypeScript routers into the shell, for every GOG, Epic, Amazon and sideload removal and

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 92.3-14-PLAN.md — Switch sign-in ownership from the TypeScript probe pass to the shell's Rust owner, make the outcome read native, and remove

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 92.3-15-PLAN.md — Make the Amazon sign-in channels and `getNileVersion` native over the nile crate, make Epic's last two sidecar auth

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 92.3-16-PLAN.md — Delete the TypeScript sideload manager behind a delete gate, after proving that every uninstall-safety case its tests
- [x] 92.3-17-PLAN.md — Decide and carry out 92.2-HANDOFF `## 92.3` item 18a

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 92.3-18-PLAN.md — Delete the TypeScript nile manager, its oracle harness and its launch helpers behind a delete gate, and remove the

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 92.3-19-PLAN.md — Delete the TypeScript sign-in probe, the boot step that seeded it, its DI fields, and the shims only it called, behind a

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 92.3-20-PLAN.md — Make every schedule, ownership cell, ceiling and baseline agree with the tree 92.3-16 to 92.3-19 left, and prove the whole

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 92.3-21-PLAN.md — Close 92.3

### Phase 93: Download manager

**Goal**: The download queue runs in Rust and keeps every behaviour users rely on.
**Requirements**: STO-04
**Depends on**: Phases 90.1, 92.3 (the queue calls Steam install code that 90.1 ports)
**Research flag**: Needs deeper research (regression scenarios from `steam-dm-queue-wedge` and `gog-download-resume-from-zero`)
**Success Criteria** (what must be TRUE):
  1. Downloads can be paused and resumed, and a download interrupted by quitting resumes after relaunch without restarting from zero
  2. A stalled download is detected and recovered without wedging the queue, covering the Steam and GOG regression scenarios
  3. The finished list and persisted queue state survive restart
  4. The TypeScript download manager, `easydl` and their sidecar registrations are deleted in this phase

**Plans:** 22/22 plans executed

Plans:
**Wave 1**
- [x] 93-01-PLAN.md — TS oracle harness over the real queue and watchdog; watchdog and store goldens
- [x] 93-02-PLAN.md — gamelib-downloads crate skeleton: store row, element, finished list, ports, handle with a synchronous quitting flag
- [x] 93-03-PLAN.md — i18n CLDR plurals and `t_count`, proven against i18next; steaminstall switched over
- [x] 93-04-PLAN.md — install observer and runner taps for progress and awaiting-user
- [x] 93-05-PLAN.md — TS `DownloadQueueClient` seam; callers re-pointed; quit marks quitting before teardown

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 93-06-PLAN.md — queue and run goldens from the TS oracle, including the two relaunch cases
- [x] 93-07-PLAN.md — Rust stall watchdog with `Runner::abortable`, replayed against the watchdog golden
- [x] 93-08-PLAN.md — shell dispatch and the `gamelib-downloads` dependency: frontendReady latch, online edges, mark-quitting, four ops, zod-equal validators

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 93-09-PLAN.md — run step and notifications, replayed against the run golden; `DownloadsCtx` with the shutdown

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 93-10-PLAN.md — shell runners and host: typed runner calls, cancel until settled, cancel-folder removal
- [x] 93-11-PLAN.md — queue actor with a shutdown registrant per run; queue, store and run goldens in full order

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 93-12-PLAN.md — Steam install/update routes, host members and abort arms behind the bridge hand-off port
- [x] 93-13-PLAN.md — quirk fixes as recorded deltas (generation token, a stall moves the queue on, startup and empty-queue pause)

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 93-14-PLAN.md — D-17 bridge hand-off frames (router, install, update, settle), run-settled op, cancel and stall trip, EOF settling
- [x] 93-15-PLAN.md — post-install steps in Rust: shortcuts for gog/legendary/nile, GOG mac-arch check
- [x] 93-16-PLAN.md — D-01 user pause persists; D-02 quit through the synchronous flag and relaunch-offline deltas

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 93-17-PLAN.md — cutover: Rust owns the queue and its seven channels

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 93-18-PLAN.md — GOG redist enqueues in-process; the redist frame and listener deleted
- [x] 93-19-PLAN.md — bridge launch update gate moved to Rust; TS gate, shims and parsers deleted
- [x] 93-20-PLAN.md — D-09 live-check todo for Phase 98, ownership rows, crates README, validation map

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 93-21-PLAN.md — delete the TS download manager behind a port-complete gate, with its queue-only shims and the non-Steam router install/update members

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 93-22-PLAN.md — delete the watchdog-only frames and the last deletedBy-93 rows, `downloadFile` and `easydl`; dead-code baselines

### Phase 94: Humble Bundle and shortcuts

**Goal**: Humble key handling and desktop shortcuts run from Rust.
**Requirements**: SVC-04, SVC-05
**Depends on**: Phase 86 (Lane C; Humble imports only Steam types, shortcuts use process/context and Rust steamfiles)
**Research flag**: Standard
**Success Criteria** (what must be TRUE):
  1. Humble keys sync, can be claimed and redeemed as before, with secrets still read through the keyring dispatch and no new Keychain prompt
  2. Shortcuts are created and removed as before on macOS, Windows and Linux
  3. The Humble and shortcut test oracles are ported as Rust tests or recorded fixtures
  4. The Humble and shortcuts TypeScript and their sidecar registrations are deleted in this phase, except scheduled survivors listed in the schedule test (D-03, D-04, D-24, D-27)

**Plans:** 37/37 plans complete (32 in 18 waves + 5 gap closure in 3 gap waves); planned 2026-11-24 (runs in `.claude/worktrees/phase-94`, rebased onto main before each wave, D-02); gap closure 94-33..37 planned 2026-12-07 from 94-VERIFICATION (CR-01, SVC-04 upgrade path) and 94-REVIEW (WR-04, WR-05)

Plans:
**Wave 1**
- [x] 94-01-PLAN.md — Live macOS gate contract 94-HUMAN-UAT.md (five D-09 items, D-10 signed upgrade), the 82 amendment (humbleConfigStore 94 -> 92, timestampStore 94 -> 88, D-24) and the SC4 wording
- [x] 94-02-PLAN.md — gamelib-humble and gamelib-shortcuts crates with their full dependency set, CI wiring, and `ProcSpec::hide_window`
- [x] 94-03-PLAN.md — Delete-gate machinery: humblePortComplete, shortcutsPortComplete (no flag, D-15) and the survivor schedule with the `relocated` shape

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 94-04-PLAN.md — Login-window seam and user agent relocated to src/backend/login/ unchanged, with the slot install moved out (D-03)
- [x] 94-05-PLAN.md — Shortcuts TS oracle; byte-exact text goldens with hostile names, sanitize vectors, paths and exists (D-14)
- [x] 94-06-PLAN.md — Humble TS oracle: the wire-level recorder, redaction scan, classify/dedup vectors and the shared title-match vectors

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 94-07-PLAN.md — Shortcut goldens: Windows `.lnk` spawn, registry and icon chain, Add to Steam, removal with the D-29 deltas, the sips icon geometry, getIcon
- [x] 94-08-PLAN.md — Humble goldens: adapter request pinning on the wire, every library and reveal flow, the D-07 byte set
- [x] 94-09-PLAN.md — Humble goldens: login watch, disconnect, probe and verdict, secrets and migration, digest, resolver, user agent; i18n cases and `t_unescaped`
- [x] 94-10-PLAN.md — One redacted real Humble capture from the operator's account and the pinned real request shape (D-05)
- [x] 94-12-PLAN.md — Classifier in Rust with JS regex and date parity, classify.test.ts as named Rust tests

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 94-11-PLAN.md — Tracer: `shortcutsExists` end to end (sanitize, paths, hidden reg.exe, shell dispatch, one TS resolver)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 94-13-PLAN.md — Tracer: native `humble` slice with two StoreHost reads; the Humble context seams
- [x] 94-14-PLAN.md — macOS `.app` (run.sh, Info.plist, centred-crop icns, proof-guarded Desktop link) and Linux `.desktop` writers, byte-identical

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 94-15-PLAN.md — Humble HTTP seam (no redirects, multipart, request pinning); app-id resolver, title match and dedup
- [x] 94-16-PLAN.md — Windows `.lnk` through PowerShell via gamelib-proc, the icon chain and getIcon

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 94-17-PLAN.md — Expiry digest with i18next-identical text and the backfill; the user-agent twin
- [x] 94-18-PLAN.md — Removal with the creation proof on every OS (D-29) and the add op with renderer notifications

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 94-19-PLAN.md — The eleven Humble files round-trip byte for byte through the StoreHost (D-07); corrupt copy-aside; disconnect clear set
- [x] 94-20-PLAN.md — Add to Steam, Remove from Steam and isAddedToSteam behind the steamfiles and wiki seams

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 94-21-PLAN.md — Humble secrets owner over the unchanged keyring slots and dev vault; the boot migration moved to Rust in one commit (D-18)
- [x] 94-22-PLAN.md — Every shortcut caller switched to Rust through resolvers; `processShortcut` relocated (D-27); shortcutsFlowRegistration deleted

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 94-23-PLAN.md — Humble server-action adapter in Rust, pinned on the wire to the TS and the real capture
- [x] 94-24-PLAN.md — Shortcuts TS deleted behind its delete gate; wiki resolver retired; dependencies pruned; quirk todos

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 94-25-PLAN.md — Library sync, ownership recompute and key reads in Rust; the sync-level D-07 round trip

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 94-26-PLAN.md — Reveal (C2, C4, bounded, D-26 hidden-window fallback), mark/undo, overrides and gift link in Rust

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 94-27-PLAN.md — Login watch over the Rust login window, reconnect, disconnect, probe, and Rust-owned sign-in state (D-24)

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 94-28-PLAN.md — Native handlers for every remaining Humble channel (unregistered) and the sign-in frame schema

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 94-29-PLAN.md — The one-commit Humble switch: seventeen native channels, both registrations deleted, the sign-in resolver and view, the recompute shim

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 94-30-PLAN.md — Humble TS deleted behind its delete gate; common suites and the config mirror kept (D-28, D-24)

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 94-31-PLAN.md — Clean-worktree proof, SC4 and survivor sweep, push checkpoint, three-OS CI, signed base and Phase 94 builds (D-10, D-11)

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 94-32-PLAN.md — Run the live macOS gate (signed base -> signed Phase 94); delete the reveal fallback only if the Rust reveal passed (D-26)

**Cross-cutting constraints:** <!-- gsd:generated -->
- 82 D-05: every golden slice carries `MANIFEST.json` `{count, floor}` and every case runs on a fresh createFakeHomeProfile()

**Gap wave 1** *(gap closure from 94-VERIFICATION CR-01 and 94-REVIEW WR-04/WR-05, planned 2026-12-07)*
- [x] 94-33-PLAN.md — One epoch-fenced flag-expired-and-push helper from both sync SessionExpired arms, the reveal and the health check; the probe measures the action path; the redirect line names its host (CR-01, IN-07)
- [x] 94-34-PLAN.md — run.sh single-quotes the executable path (WR-05, recorded golden delta); no control character in an icon name or `.desktop` `Icon=` line (WR-04)
- [x] 94-35-PLAN.md — The Keys screen shows an expired-session warning with Reconnect while Humble's `expired` flag is set

**Gap wave 2** *(blocked on Gap wave 1 completion)*
- [x] 94-36-PLAN.md — 94-HUMAN-UAT.md item 6 (re-run of item 1), push checkpoint, signed re-run build and its identity beside v0.13.0 (D-10)

**Gap wave 3** *(blocked on Gap wave 2 completion)*
- [x] 94-37-PLAN.md — Run item 6 with the operator on the signed upgrade path; record it; close the vault-only-session todo only on a pass

**Cross-cutting constraints:** <!-- gsd:generated -->
- 82 D-05: every golden slice carries `MANIFEST.json` `{count, floor}` and every case runs on a fresh createFakeHomeProfile()

- Memory-note shape: any offline step turns the network off only for the action (off, act, on, report)
- Two-profile rule: every golden runs on an isolated createFakeHomeProfile(); no case reads the real HOME
- D-02: rebase the worktree onto main before each wave and re-run `pnpm gen:ipc-contract`; 94's STATE stays worktree-local until the merge

### Phase 95: Steam bridge install

**Goal**: The bridge crate exists and shim placement and launch-exe resolution run in Rust (first of four sub-phases; installing a game through the Steam bridge runs in Rust by the end of 95.3).
**Requirements**: STM-03
**Depends on**: Phase 90.2
**Research flag**: Needs deeper research (run the bridge spike early; runs in Lane A alongside Lane B's 91-93). The 95 and 95.1 tracers are the early de-risk.
**Split (D-05)**: Split at plan time into 95 / 95.1 / 95.2 / 95.3, which run in strict sequence and share `95-CONTEXT.md`; the live gate sits at the end of 95.3. Rows whose callers outlive 95 are rescheduled to their last caller's phase (D-06).
**Success Criteria** (what must be TRUE):
  1. `gamelib-steambridge` and `gamelib-steambridge-cli` exist, are in the workspace and in three-OS CI, and one op runs end to end from a TS shim through the shell dispatch
  2. The import scan and shim placement run in Rust and produce the same placed layout as the TS goldens (place, originals, coverage, walk, verdict, launch_exe)
  3. `pnpm bridge-census` runs on the new CLI
  4. The TS shim-generation, placement and import-scan modules are deleted; files that 96/97 still import shrink to those exports behind thin `rustInvoke` shims with `deletedBy` 96 or 97

**Plans:** 22/22 plans complete: 15/15 executed in 8 waves, plus 7 UAT gap-closure plans (95-16 to 95-22, G-95-1..3) in 3 waves

Plans:
- [x] 95-01-PLAN.md — Tracer: `gamelib-steambridge` and `-cli`, the `.bridge` verdict schema moved out of steamlaunch (A1), `steambridge_resolve_launch_exe` end to end from a TS shim, three-OS CI
- [x] 95-02-PLAN.md — The TS golden recorder on a fake HOME, bridge fixture trees, the tree manifest and the redaction gate
- [x] 95-03-PLAN.md — `gamelib-scan` gains the interface-version and managed (Mono) readers, replayed from TS vectors
- [x] 95-04-PLAN.md — The Phase 95 port-complete gate and crate source rules; the 29 `deletedBy: 95` rows rescheduled (D-05, D-06)
- [x] 95-05-PLAN.md — Goldens recorded from TS: walk, originals, coverage
- [x] 95-06-PLAN.md — Goldens recorded from TS: place, verdict (dual-writer included), launch_exe
- [x] 95-07-PLAN.md — Coverage in Rust, the shim tables moved into the bridge crate, loader and gate tags, scan and PICS ports; win64 route todo folded in
- [x] 95-08-PLAN.md — The import walks and original-file rules in Rust
- [x] 95-09-PLAN.md — Launch-exe resolution (all arms), the `.bridge` sub-record write and the backfill in Rust
- [x] 95-10-PLAN.md — Shim placement and the DRM stamp in Rust; `steambridge_place_shim` with its TS shim
- [x] 95-11-PLAN.md — The launch-target backfill runs inside the Rust Refresh (todo folded in); the TS shim drops it
- [x] 95-12-PLAN.md — `pnpm bridge-census` on the new CLI, no objdump
- [x] 95-13-PLAN.md — Callers re-pointed at the two shims; `shimGenerate.ts`, `shimPlacement.ts` deleted; launchTarget and shimDrmWrapper shrunk
- [x] 95-14-PLAN.md — bridgeScan, shimOriginals and importScan shrunk; the TS coverage tables retired
- [x] 95-15-PLAN.md — `importParse.ts`, `interfaceVersions.ts`, `managedImports.ts` deleted; final port-complete lists; full suite
- [x] 95-16-PLAN.md — Gap G-95-1 (CR-01, CR-02, WR-05): atomic shim, backup and restore writes; the backup is never clobbered by a smaller or broken target; real-parent containment before every write; a per-bottle placement lock; withhold probes every target first
- [x] 95-17-PLAN.md — Gap G-95-3 (Rust): `find_bridge_install_bottle` per-game only; the pinning test inverted; install_location goldens re-expected (floor 43 kept)
- [x] 95-18-PLAN.md — Gap G-95-2 (WR-01, WR-03): a `steambridge` shutdown Registrant per op, no write or new PICS read after shutdown; both steambridge channels on the long rustInvoke ceiling
- [x] 95-19-PLAN.md — Gap G-95-3 (TS resolvers): TS `findBridgeInstallBottle` and `listReadyBridgeBottleNames` per-game only; `resolveBridgeBottleName` deleted with the tests that depend on it; `crossoverBottlesRoot`
- [x] 95-20-PLAN.md — Gap G-95-3 (TS consumers): the shared-bottle uninstall branch and its dead helpers deleted; copy removal and the lifecycle guard stop naming the shared bottle
- [x] 95-21-PLAN.md — Gap G-95-3 (final): the uncalled `steamlib_bridge_uninstalled` channel retired (crate op kept); the cross-language shared-bottle gate
- [x] 95-22-PLAN.md — Gap G-95-3 (sweep): the census and the stop refusal stop treating a bare shared bottle as an install; the docs, the wine-tools test and four inert mock keys stop naming the retired layout or the deleted resolver

### Phase 95.1: Shared-redistributable runner and per-game bridge bottle removal in Rust (INSERTED)

**Goal**: The shared-redistributable runner and per-game bridge bottle removal run in Rust.
**Requirements**: STM-03
**Depends on**: Phase 95
**Success Criteria** (what must be TRUE):
  1. A shared redistributable install produces the same ledger, cache index and wine steps as the TS goldens, with the per-key FIFO lock (depot before index) replayed on two threads
  2. A cancelled redist install leaves no child process (gamelib-proc helper plus registrant), checked by `tests/shutdown.rs`
  3. Per-game bridge bottle removal runs in Rust behind the removal guard (D-02) and never touches a sibling bottle or follows a link
  4. The TS shared-redist modules and their schedule rows are deleted

**Plans:** 22/22 plans complete (21 in 13 waves + 1 gap closure)

Plans:
**Wave 1**
- [x] 95.1-01-PLAN.md — TS recorders: the redist rig with the first redist_run case, and the redist_pure goldens from the real runner; FAMILIES and KEPT
- [x] 95.1-03-PLAN.md — Rust seams and the shutdown tracer: `WineHost.bound` (OD-2), the production wine runner, RedistCtx and its ports, one-test `tests/shutdown.rs`
- [x] 95.1-04-PLAN.md — gamelib-steaminstall: the depot-then-index FIFO lock (two-thread replay), `track_op`, transient-skip and abort todos as deltas
- [x] 95.1-10-PLAN.md — Shared removal core in gamelib-engine (OD-1): the RemovalGuard seam, WR-09 and the survivor reap; the non-Steam removal moved onto it

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 95.1-02-PLAN.md — TS recorder: the rest of redist_run (one case per runner behaviour, the Q6 join cases) and `REDIST_RUN_FLOOR`
- [x] 95.1-05-PLAN.md — TS recorder: bottle_remove goldens with Bottles-root manifests (WR-09, link-only, siblings)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 95.1-06-PLAN.md — The pure redist helpers and the per-bottle ledger in Rust (gate, backup, contained atomic write)
- [x] 95.1-11-PLAN.md — Bridge bottle removal on the shared core: bridge rule, real-tree arms with byte-identical siblings, golden replay

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 95.1-07-PLAN.md — `steambridge_redist_install` on the wire: channel, shell arms and pins, op entry (args, platform gate, per-game rule, `track_op`), settled fast path

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 95.1-08-PLAN.md — The redist_run replay rig; single-flight with the allowLogon fix (Q6); display-marker repair and session end
- [x] 95.1-09-PLAN.md — TS shim `steambridgeRedistInstall` and narrower `parseRedistInstallReply`, scheduled for 96
- [x] 95.1-14-PLAN.md — `engine_bottle_remove_bridge` on the wire: engine op, channel, shell arms and pins, prefix parity

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 95.1-12-PLAN.md — The redist run body, happy path: download, entries, installers, marks, display window, restore, settle; Mono repair and engine hint (H1/H2)
- [x] 95.1-15-PLAN.md — `removeBridgeBottle` shim; `removePerGameBridgeBottle` becomes a thin adapter; TS tests reduced; bottle_remove recorder retired

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 95.1-13-PLAN.md — The redist run body, the rest: skip, reject, backoff, mark failure, timeout, the null display window's no-switch arms, the settle rule

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 95.1-16-PLAN.md — Cancel and shutdown: op-level `tests/shutdown.rs`, user cancel, the Q6 delta, the component label

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 95.1-17-PLAN.md — TS cutover: Play, install and update run the shared redists through one adapter and the Rust op

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 95.1-18-PLAN.md — Delete the TS shared-redist runner, its recorders, the shim and narrower with their rows, and its importer-list entries (SC4)

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 95.1-19-PLAN.md — Delete the pure helpers, the TS lock and `bottleVersionGate.ts`; re-measure the floors (SC4, Q3)

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 95.1-20-PLAN.md — Retire `steaminstall_shared_redist`, pinned in RETIRED_CHANNELS

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 95.1-21-PLAN.md — Retire `store_version_gate` and `store_backup_file`; phase gate

**Gap closure** *(G-95.1-1 from `95.1-UAT.md`, review WR-01)*
- [x] 95.1-22-PLAN.md — Register-then-check cancel forward in `ProcWineRunner` (in-window unit proof), a real-child user-cancel arm in its own binary (`tests/redist_user_cancel.rs` on a shared `redist_rig`), WR-01 recorded fixed

### Phase 95.2: Bridge install runs in Rust (INSERTED)

**Goal**: Installing a game through the Steam bridge runs in Rust.
**Requirements**: STM-03
**Depends on**: Phase 95.1
**Success Criteria** (what must be TRUE):
  1. A bridge install performs the import scan, shim placement and shared redistributable install and produces the same installed layout as before (tree manifest against the TS goldens)
  2. Install answers `{ result, drmPrefetch }` and `steambridge_install_finish` sends exactly one `done` and one toast around the TS DRM tail (D-03)
  3. `gameInstallBridge.ts` and its install schedule rows are deleted; bottle provisioning stays TS with `deletedBy: 96` (per D-95.2-A the three sign-in lease rows move with provisioning to `deletedBy: 96` rather than being deleted)

**Plans:** 18/18 plans executed: 16/16 executed in 8 waves, plus 2 UAT gap-closure plans (95.2-17, 95.2-18; G-95.2-3, G-95.2-5) in 2 waves (planning decisions 2026-12-09: D-95.2-A keeps the sign-in lease in the TS driver, so its three lease rows re-date to 96; D-95.2-D runs the depot download inside the Rust op)

Plans:
**Wave 1**
- [x] 95.2-01-PLAN.md — Tracer: the install_flow recorder over the real TS install, the optional `notifies` case member in both halves of the contract, the first two cases, FAMILIES and KEPT
- [x] 95.2-02-PLAN.md — The five install-path `.bridge` writers in Rust off the deferred list (scan, prescreen, userRoute, drm, mode)
- [x] 95.2-03-PLAN.md — The pure twins `resolve_bridge_game_install_root` and `resolve_bridge_mode`, vectors recorded from the live TS

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 95.2-04-PLAN.md — TS recorder: every remaining branch of the install (depot exits, dead ends, CEG, redist, mode, prefetch) and `INSTALL_FLOW_FLOOR`
- [x] 95.2-05-PLAN.md — The install ports, `InstallCtx` and its slot, the shell's production fills and boot install, the harness's scripted fills

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 95.2-06-PLAN.md — `steambridge_install` and `steambridge_install_finish` on the wire: strict args, per-game rule, platform gate, `track_op`, single flight, the depot leg, the owed-finish table, pins
- [x] 95.2-12-PLAN.md — `ensureBuiltInEngineForInstall` moved to `engine/pinnedEngine.ts`; `bridgeRemovalFacts` extracted (behaviour-neutral)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 95.2-07-PLAN.md — The install_flow replay rig; the flow through launch exe, install root, placement, its dead ends and the scan verdict
- [x] 95.2-11-PLAN.md — TS shims `steambridgeInstall` / `steambridgeInstallFinish` and fail-closed narrowers, scheduled for 96

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 95.2-08-PLAN.md — The flow after placement (CEG, reconcile, flips, redist, mode, `drmPrefetch`, owed finish), the terminal guard; every case replays
- [x] 95.2-13-PLAN.md — `runJoinedInstallFlight` (the one join and abort scaffold) and `runBridgeDrmPrefetch` (the DRM tail on its own)

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 95.2-09-PLAN.md — `install_layout.rs`: the real op over place fixture trees leaves the TS-recorded layout (SC1); `install_log_hygiene.rs`
- [x] 95.2-10-PLAN.md — The owed finish at exit and sidecar EOF, the supersede rule, `tests/shutdown_install.rs`
- [x] 95.2-14-PLAN.md — `gameInstallBridge.ts` deleted by `git mv` to `bridgeInstallDriver.ts` (`deletedBy: 96`), behaviour unchanged (the recorder proves it); every path gate follows; lease rows to 96 (D-95.2-A)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 95.2-15-PLAN.md — Cutover: the driver calls the Rust op, the DRM tail and the finish (TS keeps lease, provisioning, settings, facts, join); the recorder retires; Rule I moves; rows follow

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 95.2-16-PLAN.md — Retire `markBridgeGameInstalled`, its shim and the `steamlib_bridge_installed` channel; final port-complete lists and the single-logon crate rule; phase gate

**Wave 9** *(gap closure)*
- [x] 95.2-17-PLAN.md — Gap G-95.2-3 (WR-01): the bridge's in-process depot port runs on `op_ctx` (the profile-language catalog), shared with the `steaminstall_install` channel; a `de` regression test over the production `depot_port`

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 95.2-18-PLAN.md — Gap G-95.2-5: `ShellFrontend::bus` frames only a progress advance; a Rust corpus test writes the framed and dropped frames and the TS test parses each against the strict `steamInstallProgress` schema

### Phase 95.3: Bridge update, verify and uninstall in Rust, final deletion and live gate (INSERTED)

**Goal**: Bridge update, verify and uninstall run in Rust, the remaining bridge install TypeScript is deleted, and a verified title passes live.
**Requirements**: STM-03
**Depends on**: Phase 95.2
**Success Criteria** (what must be TRUE):
  1. Bridge update, verify (reporting clean vs repaired) and uninstall run in Rust and match the TS goldens
  2. An already bridge-verified title installs and still verifies under the strict bridge-verified criterion (live gate, D-04)
  3. The bridge install TypeScript and its sidecar registrations are deleted, and the port-complete gate's DELETED and FORBIDDEN lists are final

**Plans:** 24/24 plans complete in 15 waves, plus 3 gap-closure plans in 2 waves (planning decisions 2026-12-09: owner decisions 1-4 locked at plan time; record -> port -> delete; the cancel-before-register window stays open; the update deletion split three ways to keep each plan within 15 files and green. Gap closure 2026-12-10 for the 95.3-21 live gate: G-95.3-21-A, -B, -D; G-95.3-21-C resolved by the owner with no plan)

Plans:
**Wave 1**
- [x] 95.3-01-PLAN.md — Tracer: the maintenance recorder rig and the first `update_flow` cases from the real `updateBridgeGame`
- [x] 95.3-02-PLAN.md — `gamelib-steaminstall`: verify carries `repaired`, the native running refusal names the title, `disk_free_bytes` public

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 95.3-03-PLAN.md — Every remaining `update_flow` branch recorded (abort races, committed-delta rule, follow-ups, DRM) and its floor
- [x] 95.3-04-PLAN.md — The `verify_flow` (clean and repaired) and `uninstall_flow` families recorded
- [x] 95.3-05-PLAN.md — The maintenance context, its four ports, the shell's per-call production fills and the harness's scripted fills

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 95.3-06-PLAN.md — One kind-aware flight table, the owed finish with a kind, the shared follow-ups over the install's own steps

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 95.3-07-PLAN.md — Tracer: `steambridge_uninstall` on the wire end to end and `golden_uninstall`

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 95.3-08-PLAN.md — The Rust bridge update and `golden_update`

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 95.3-09-PLAN.md — The Rust bridge verify (clean vs repaired, localised copy) and `golden_verify`

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 95.3-10-PLAN.md — `steambridge_update` and `steambridge_verify` on the wire, the profile-language proof, pins
- [x] 95.3-11-PLAN.md — `shutdown_update` and the maintenance log hygiene test
- [x] 95.3-12-PLAN.md — Update and verify keep the install's on-disk layout; the gate-tag floor
- [x] 95.3-13-PLAN.md — The verify copy in 48 locales; the maintenance copies in the rendered i18n golden

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 95.3-14-PLAN.md — TS shims, narrowers and the three thin drivers (`deletedBy: 96`)

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 95.3-15-PLAN.md — Uninstall cutover; `uninstallBridge.ts` deleted; `gatherRemovalFacts` to 98 (OD-E)

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 95.3-16-PLAN.md — Verify cutover with the clean/repaired toast; `verifyBridge.ts` and its recorder deleted; the verify todo closed

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 95.3-17-PLAN.md — Update cutover; `updateBridge.ts`, its route, test and recorder deleted; transitional rows for what it orphans

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 95.3-18-PLAN.md — The update- and verify-path shims and narrowers deleted with their rows

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 95.3-19-PLAN.md — Follow-ups, DRM detect half, shim filename constants and the maintenance rig deleted; Rule I restated

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 95.3-20-PLAN.md — Six sidecar registrations retired; the port-complete lists final; phase gate

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 95.3-21-PLAN.md — D-04 live gate: Avernum 6 and one Unity title reinstall and re-verify with evidence newer than the reinstall (checkpoint)

**Gap closure, wave 1** *(2026-12-10)*
- [x] 95.3-22-PLAN.md — Gap G-95.3-21-A: a shim-placed bridge game verifies clean; the verify puts the parked genuine `steam_api` DLL back from `.gamelib-orig` before the depot job (root cause proven: the 58432 bytes are the genuine `steam_api.dll`'s one chunk)
- [x] 95.3-23-PLAN.md — Gap G-95.3-21-D: a repair starts its readout from zero, not the previous op's stale 100%

**Gap closure, wave 2** *(blocked on gap wave 1)*
- [x] 95.3-24-PLAN.md — Gap G-95.3-21-B (and A, D live): one combined live session (Planet Crafter uninstall, reinstall, verify, play; Avernum 6 clean and damaged Verify); STM-03 on a pass (checkpoint)

### Phase 96: Steam bridge launch and bottle lifecycle

**Goal**: The bridge's native helper runs in Rust, and the launch and bottle flows have goldens recorded from the real TS (first of five sub-phases; launching a bridged game and managing its bottle run in Rust by the end of 96.4).
**Requirements**: STM-04
**Depends on**: Phase 95.3
**Research flag**: Needs deeper research
**Split (D-01, approved 2026-12-10)**: Split at plan time into 96 / 96.1 / 96.2 / 96.3 / 96.4, which run in strict sequence and share `96-CONTEXT.md`; the one live gate sits at the end of 96.4. Rows whose callers outlive a sub-phase carry the sub-phase that deletes them as `deletedBy`.
**Success Criteria** (what must be TRUE):
  1. The per-appId native bridge helper (spawn, LISTEN/READY readiness, the other-session-playing guard and Play-here, the one-helper-per-appId registry) runs in Rust as a `gamelib-proc` Helper spawn holding a shutdown Registrant, with LISTEN/READY byte-exact with `bridge_helper.c`
  2. Each helper line is relayed as `bridge helper [<appId>]: <line>`, so `pnpm bridge-census` still attributes and verifies titles
  3. The quit dialog's `isBridgeHosting` answer comes from Rust
  4. The helper TypeScript is deleted or reduced to thin `rustInvoke` shims tagged with a later sub-phase

**Plans:** 26/26 plans complete in 12 waves (planning decisions 2026-12-10: record -> port -> delete; two lanes, the TS recorders and the Rust helper, joined at the ops; the launch and session recorders run after the helper cutover so their goldens hold the Rust helper calls; bottled-Steam recording is 96.3's; every row still `deletedBy: 96` is re-dated to 96.4 as an upper bound)

Plans:
**Wave 1**
- [x] 96-01-PLAN.md — Tracer: the 96 recording lane, the `helper_protocol` family from the real `protocol.ts`, the eight 96 live-gate tags
- [x] 96-02-PLAN.md — `gamelib-steambridge` `helper` module: wire codec, LISTEN/READY/INIT grammar, line relay, per-spawn secret, ports and slot

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 96-03-PLAN.md — The `helper_spawn` family: spawn, line rules, relay text and registry recorded from the real TS
- [x] 96-04-PLAN.md — The Rust registry, spawn and relay over `gamelib-proc` with a Registrant; `golden_helper_protocol`

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 96-05-PLAN.md — `ensureLaunchHelperReady` extracted; the `helper_ready` core arms recorded
- [x] 96-06-PLAN.md — `golden_helper_spawn`, the census relay contract, the bridge crate's `[Steam]` prefix and INFO lines
- [x] 96-07-PLAN.md — The Rust loopback probe, readiness machine, Steam wait and wait notice

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 96-08-PLAN.md — The rest of `helper_ready` recorded (Steam wait, offline, guard, reuse, pin, two at once)
- [x] 96-09-PLAN.md — The `other_session` family: the guard and the Play-here kick recorded

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 96-10-PLAN.md — The Rust other-session guard and kick; `golden_other_session`
- [x] 96-11-PLAN.md — The `bottle_lifecycle` family, first half (provision, reuse, stop, kills; sibling untouched)

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 96-12-PLAN.md — `golden_helper_ready`: every readiness case through the Rust machine and the real guard
- [x] 96-13-PLAN.md — Tracer: `steambridge_helper_hosting` and `_stop` on the wire, the helper context at boot, the sidecar-EOF stop
- [x] 96-14-PLAN.md — The `bottle_lifecycle` family, second half (end-session, discard, reap, settle, redist adapter)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 96-15-PLAN.md — `steambridge_helper_ensure`, `steambridge_other_session` and `steambridge_play_here` on the wire
- [x] 96-16-PLAN.md — `shutdown_helper` (quit drains inside the budget) and `helper_real` (the real compiled helper, macOS)

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 96-17-PLAN.md — TS cutover: five shims (96.4/97/98), the launch, stops, DRM check, Play here and the quit dialog on Rust
- [x] 96-18-PLAN.md — The C helper's integration suite on a test-only codec and its own spawn

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 96-19-PLAN.md — The TS helper registry out of boot and the service types
- [x] 96-20-PLAN.md — The `launch_flow` family, first half (the launch body, D-06 inputs recorded as data)

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 96-21-PLAN.md — `helperProcess`, `helperSpawn`, `helperRegistry` and `protocol` TS deleted
- [x] 96-22-PLAN.md — The `launch_flow` family, second half (the wine launch, monitor callbacks, 87 56b-1)
- [x] 96-23-PLAN.md — The `session_monitor` family, first half (the bridge monitor and the headless watch)

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 96-24-PLAN.md — The guard, kick, pin, offline, wait-notice and Play-here TS deleted; the orphaned channels as a todo for 96.4
- [x] 96-25-PLAN.md — The `session_monitor` family, second half (the deadline and its effects, Stop)

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 96-26-PLAN.md — The 96 tag floors, every remaining 96 row re-dated to 96.4 with a census, the phase battery

### Phase 96.1: Bridge bottle lifecycle in Rust (INSERTED)

**Goal**: Provisioning, reuse, stop, end-of-session kill, discard, settle and reap of per-game bridge bottles run in Rust.
**Requirements**: STM-04
**Depends on**: Phase 96
**Success Criteria** (what must be TRUE):
  1. A per-game `GameLibSteamBridge-<appid>` bottle is created, reused, stopped and removed in Rust without touching a sibling bottle, matching the TS goldens
  2. Stop and the sweep reuse the shared removal core in `gamelib-engine` (95 D-02, 95.1 OD-1)
  3. The `enginewine/` bottle, decision and state shims that exist only for the bridge are deleted or reduced to shims tagged with a later sub-phase

**Plans:** 10/10 plans complete in 8 waves (planning decisions 2026-12-10: OD-1 SC2 = same primitives, one shared `bottle::session_end` that redist also calls, no new engine stop op; OD-2 SC3 = the existing 96.4 tag on decision/state is enough, delete the five bridge-only `enginewine/bottles.ts` helpers and `fallbackBottleCall.ts`, retag `requestBottleReap` 96.3 and `killBottleWineServerWith` 98; OD-3 RESEARCH open questions 3-6 as recommended; open question 2 deviates by code evidence: the registered engine is input data, since the TS mirror holds selections Rust's registry never receives)

Plans:
**Wave 1**
- [x] 96.1-01-PLAN.md — Re-record `bottle_lifecycle` with the facts that drive behaviour (registered engine, DRM runner dir, protected names, hint bins) and four missing arms; floors 60 -> 64
- [x] 96.1-02-PLAN.md — Rust `bottle` module core: the per-game guard, one shared session end that redist delegates to, the bottle source rule

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 96.1-03-PLAN.md — Stop, the deadline kill and both session-end kills in Rust; `golden_bottle_lifecycle` replay with step accounting

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 96.1-04-PLAN.md — Provision (CrossOver and built-in engine, cancel) and discard-only-what-was-created in Rust; the engine's CrossOver create takes a cancel id

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 96.1-05-PLAN.md — Typed reap, the 6 s exit settle and the redist step in Rust; the whole family replayed; bottle log hygiene

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 96.1-06-PLAN.md — `steambridge_bottle_stop` and `_settle` on the wire, the bottle context at boot, `shutdown_bottle`

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 96.1-07-PLAN.md — `steambridge_bottle_provision`, `_provision_cancel` and `_discard` on the wire
- [x] 96.1-08-PLAN.md — TS cutover: stop, kill, session-end and settle adapters; the TS stop logic and the recorder retired

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 96.1-09-PLAN.md — TS cutover: provision and discard adapters; the bridge-only engine shims and five TS channels retired; retags

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 96.1-10-PLAN.md — The 96.1 row census, the full battery, the validation map

### Phase 96.2: Bridge launch session in Rust (INSERTED)

**Goal**: The bridged launch, its session monitor, the 180 s deadline and its effects, Stop and the quit drain run in Rust.
**Requirements**: STM-04
**Depends on**: Phase 96.1
**Success Criteria** (what must be TRUE):
  1. A bridged game launches in its bottle, runs and stops cleanly through a Rust launch op that takes the 97-prepared inputs as data (D-06)
  2. The fired bridge deadline's effects (stop the bottle, the helper and the monitor, then the dialog) are Rust's; the TS `bridgeDeadlines` callback map and the `engineDeadlineFired` bridge path are gone
  3. Two bridged games run at once with no lock (D-51-01, D-51-03), and quitting GameLib stops a running bridged game, its helper and its wineserver inside `ExitBudget::DEFAULT` (D-07)

**Plans:** 23/23 plans complete in 21 waves (planning decisions 2026-12-11: Q1 one non-blocking `steambridge_launch` op, the TS head passes its outputs as data and the known fixes leave the 180 s deadline, recorded as a delta; Q5 sidecar EOF stops helpers only; Q2/Q3 verdict persistence and `selectLaunchEngine` stay in the TS head; Q4 hosting = helpers OR live sessions; Q6 the registered wineserver is op input kept on the session record; Q7 a dedicated session runtime; Q8 the quit observation added to 96.4's gate item; the quit drain signals stamped pids and spawns nothing. Revised 2026-12-11 at plan check: the wire, cutover, Stop/monitor and SC2-deletion plans were each split in two for the per-plan context budget, 19 -> 23 plans)

Plans:
**Wave 1**
- [x] 96.2-01-PLAN.md — The `session` core: context slot, per-appId registry with generations and a Registrant per session, the session runtime, hosting = helpers OR sessions (Q4)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 96.2-02-PLAN.md — The `gamelib_bridge.cfg` writer in Rust (byte-equal lines, contained atomic write, the secret as a `Secret`)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 96.2-03-PLAN.md — The bridge process monitor in Rust; `golden_session_monitor` replays its 24 monitor cases

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 96.2-04-PLAN.md — The headless-wineserver watch over the 96.1 reap, the stamped server pid; seven more cases

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 96.2-05-PLAN.md — `DeadlineKind::Effect` and the fired deadline's ordered effects in Rust (SC2); the nine deadline cases

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 96.2-06-PLAN.md — Stop in Rust; the full `session_monitor` replay (45 cases, 200 steps) and its deltas

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 96.2-07-PLAN.md — The launch op's input and first steps (settle cancel, helper ensure, cfg write, refusals); `golden_launch_flow` harness

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 96.2-08-PLAN.md — The launch op to the spawn (deadline arm, redist step, ledger, record, monitor, spawn); the Q1 deltas

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 96.2-09-PLAN.md — After the spawn: exit reactions, launch failures, supersede, the session event frame; the full `launch_flow` replay

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 96.2-10-PLAN.md — The shell's session ports (Helper-class wine launch, engine `Effect` deadline, dialogs, owner session set) and the boot install

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 96.2-11-PLAN.md — `steambridge_launch`, `steambridge_session_stop` and `steambridge_session_phase` on the wire (crate ops, shell, contract, schemas, pins)

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 96.2-12-PLAN.md — The three TS shims and their fail-closed narrowers, scheduled with their real phases
- [x] 96.2-13-PLAN.md — Two games at once and the no-spawn quit drain (`steambridge` drain, `shutdown_session.rs`); sidecar EOF stops helpers only (Q5)
- [x] 96.2-14-PLAN.md — The 97 residue's session reactions over the `steamBridgeSessionEvent` frame

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 96.2-15-PLAN.md — The pure op-input builder, every arm parsed by the `steambridge_launch` strict tuple

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 96.2-16-PLAN.md — TS cutover: the 97 head passes its outputs to the Rust op; the launch recorder retires

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 96.2-17-PLAN.md — The secret leaves the ensure reply; the TS ensure path, cfg writer and redist adapter deleted

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 96.2-18-PLAN.md — TS Stop and every live-phase reader on Rust; the session recorder retired

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 96.2-19-PLAN.md — The TS monitor bottled-only; the TS server watch deleted

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 96.2-20-PLAN.md — SC2 deletions, TS half: the deadline map, arm, listener and fired callback

**Wave 19** *(blocked on Wave 18 completion)*
- [x] 96.2-21-PLAN.md — SC2 deletions, Rust half: the two engine deadline channels, `DeadlineKind::Bridge` and the `engineDeadlineFired` frame

**Wave 20** *(blocked on Wave 19 completion)*
- [x] 96.2-22-PLAN.md — The TS session tables and settle scheduling deleted (the kept cancel stateless and forward-only); every 96.2 row settled; the orphaned channels to 96.4

**Wave 21** *(blocked on Wave 20 completion)*
- [x] 96.2-23-PLAN.md — The 96.2 row census, the phase battery, the validation map

### Phase 96.3: Bottled Steam fallback in Rust (INSERTED)

**Goal**: The bottled-Steam fallback (the shared `GameLibSteam` bottle) runs in Rust as the narrow CEG-only fallback (D-04).
**Requirements**: STM-04
**Depends on**: Phase 96.2
**Success Criteria** (what must be TRUE):
  1. The bottled-Steam setup, install route, launch and uninstall run in Rust and match the TS goldens, with no widening of the route
  2. The bottled-Steam TypeScript scheduled for 96 is deleted or reduced to shims tagged with its last caller's phase

**Plans:** 29/29 plans executed, plus 2 gap-closure plans (2026-12-12: 96.3-20 for UAT gaps G-96.3-1 and G-96.3-2, executed; 96.3-21 for UAT gap G-96.3-4, executed; UAT test 3's route narrowing is a deferred todo, not a gap; 2026-12-23: 96.3-22..29 close the open code-review findings, 8 plans in 4 waves, not yet executed)

Plans:
**Wave 1**
- [x] 96.3-01-PLAN.md — The bottled rig and the `bottled_launch` recorder, led by one Play recorded end to end; the three bottled gate tags

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 96.3-02-PLAN.md — Rust tracer: the registry `Kind`, the `bottled` module, one bottled Play replayed; bridge-only hosting and quit; `shutdown_bottled.rs`

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 96.3-03-PLAN.md — Play runs the bottled and CrossOver-required routes in Rust; the boot-installed context; Game-class bottled wine (PD-02, provisional on 96.4's quit observation); the widening gate and the bottled launch's caller gate

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 96.3-04-PLAN.md — The raise loop and every launch arm; the full `bottled_launch` replay; the TS Play branch bridge-only

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 96.3-05-PLAN.md — The `bottled_monitor` (waiting state, TS Stop) and `bottled_facts` recorders

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 96.3-06-PLAN.md — The waiting-for-Steam state in Rust; Stop per OD-B; the facts replay; one `GameLibSteam` constant

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 96.3-07-PLAN.md — The `bottled_provision` recorder

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 96.3-08-PLAN.md — The bottled setup in Rust over the parameterized payload fetch; the full replay (PD-03, PD-10)

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 96.3-09-PLAN.md — `steamBottleProvision`, `steamBottleStatus`, `persistBottleWineVersion` native; `isSteamBottleProvisioned` retired; the dead funnel hook gone

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 96.3-10-PLAN.md — The `uninstall_bottle` and `remove_all_copies` recorders

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 96.3-11-PLAN.md — The bottled uninstall in Rust (`steaminstall_uninstall_native` mode `bottle`); the router's bottle arms gone

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 96.3-12-PLAN.md — The remove-all-copies sweep in Rust behind a thin facts-gathering handler (PD-06)

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 96.3-13-PLAN.md — The bottle install terminal and the notices in Rust; the orphan removed first; the TS install half bridge-only

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 96.3-14-PLAN.md — Stop and the live phase ask Rust alone; no TS reader of a bottled game's state is left

**Wave 15** *(blocked on Wave 14 completion)*
- [x] 96.3-15-PLAN.md — The bottled setup TypeScript deleted; its three types moved to their last user; `engine_bottle_reap_survivors` handed to 96.4

**Wave 16** *(blocked on Wave 15 completion)*
- [x] 96.3-16-PLAN.md — The bottled launch and monitor TypeScript deleted; 97's two log helpers and the facts rig kept

**Wave 17** *(blocked on Wave 16 completion)*
- [x] 96.3-17-PLAN.md — The bottled uninstall and install TypeScript deleted; the widening gate pins the bottled install and uninstall entry points; no TS channel can name either

**Wave 18** *(blocked on Wave 17 completion)*
- [x] 96.3-18-PLAN.md — `bottle.ts` a pure-read twin with no facts delta; rows dated by last caller

**Wave 19** *(blocked on Wave 18 completion)*
- [x] 96.3-19-PLAN.md — The 96.3 row census, the bottled tag floors, the narrowing todo, the battery and the validation map

**Gap closure, wave 1** *(2026-12-12)*
- [x] 96.3-20-PLAN.md — Gaps G-96.3-1 (WR-03) and G-96.3-2 (WR-01): `steamBottleStatus` derives `provisioned` from readiness and heals the row; the CR-01 shared-bottle refusal ignores case

**Gap closure 2, wave 1** *(2026-12-12)*
- [x] 96.3-21-PLAN.md — Gap G-96.3-4 (WR-07): `steamBottleStatus` answers `provisioned` from readiness on disk alone; the stored flag is only the heal marker
- [x] 96.3-22-PLAN.md — Review gap WR-02 (launch half), IN-01: the raise loop is cancelled when a bottled launch fails or is superseded; dead `dispatch` deleted
- [x] 96.3-23-PLAN.md — Review gap WR-05, IN-05 (route comments): the demoted-copy removal waits for the Route answer and the finished install
- [x] 96.3-24-PLAN.md — Review gap IN-06: the bottled uninstall logs no paths; IN-04 and IN-07 filed as deferred todos
- [x] 96.3-25-PLAN.md — Review gaps WR-04, WR-06, IN-08, IN-05: setup re-entrancy guard, filesystem-based shared-bottle check, exact-answer tests
- [x] 96.3-26-PLAN.md — Review gaps IN-02, IN-09: the `steamBottleProvision` errorCode union and the `steamBottleStatus` comment
- [x] 96.3-27-PLAN.md — Review gaps IN-03, WR-02 (setup half): detected engine records, the installer's raise loop cancelled on a refused spawn
- [x] 96.3-28-PLAN.md — Review gaps IN-10, IN-08: the write-only `provisioned` flag removed; two goldens become documented deltas
- [x] 96.3-29-PLAN.md — Disposition ledger close-out: 12 rows fixed, IN-04 and IN-07 deferred, open: 0

### Phase 96.4: Bridge launch cutover, TS deletion and live gate (INSERTED)

**Goal**: The remaining bridge launch and bottle TypeScript and its sidecar registrations are deleted, and the verified titles pass live.
**Requirements**: STM-04
**Depends on**: Phase 96.3
**Success Criteria** (what must be TRUE):
  1. Every title the census reports as bridge-verified at gate time (HELLO plus clean game Steam-init log) is relaunched live and is still verified, plus a Stop, a quit during a run and two concurrent games (live gate, D-08); the quit during a run observes that no `wineserver`, `winedevice`, game process or helper of the bridged session survives GameLib's exit (the quit drain runs `wineserver -k` in each bridged session's own per-game bottle through `gamelib-proc`, inside the exit budget, then signals the stamped pids: D-964-07, superseding 96.2 plan-time decision Q8 for per-game bridge bottles, never applied to the shared `GameLibSteam` bottle), and after the quit Mac Steam no longer shows the game as running
  2. The bridge launch and bottle TypeScript with no caller left is deleted with its eleven orphaned rustInvoke channels, every remaining row is dated 97 or 98 by its last caller (D-964-01/02; no row stays dated 96.4), and the port-complete gates' DELETED and FORBIDDEN lists are final; what remains is the 97 launch head and the 98 router layer, each export a schedule row tagged with the phase that deletes it
  3. The live gate also covers bottled Steam (96.3 OD-C, operator decision 2026-12-11). XCOM (200510, CEG) relaunches through bottled Steam to `playing` and `done`. The Setup short-circuit on the already-provisioned `GameLibSteam` bottle (no reinstall) is evidenced by the 96.4-02 lib test `a_setup_on_a_ready_bottle_logs_already_provisioned_once_and_starts_nothing` in `provision.rs`, not by a live step, because no UI path opens Setup on a provisioned bottle (D-964-08). Stop terminates the bottled game's own pids while `steam.exe` and the wineserver keep running (OD-B). A GameLib quit with a bottled game running is observed and recorded (OD-D) on the gate build (D-964-11 dropped the TS-build observation: that build shares the bottled launch failure 96.4-10-G1); it decides 96.3's provisional PD-02 (bottled wine spawned as `SpawnClass::Game`, so the game and the bottle's `steam.exe` outlive GameLib): if the gate build's quit ended the bottled game or `steam.exe`, or the operator prefers that a quit end them, the bottled spawn flips to `SpawnClass::Helper` (one value in `bottled/launch.rs`) and the quit is re-observed. Uninstalling a real install, or a fresh provision, is an owed item that needs the operator's consent.

**Plans:** 18/18 plans complete (planning decisions 2026-12-12, D-964-01..06: OD-D first on a `dbd87be4ff` worktree, then the PD-02 decision, then the deletions and the re-dating census, one atomic IPC plan for the eleven orphaned channels, the gates final with the battery green, and the live gate on that final tree; the install and maintenance drivers are re-dated to 98, not ported. Gap closure planned 2026-12-12, D-964-07..11: 96.4-12 to 96.4-18 in 6 waves for gaps 96.4-09-G1 and 96.4-10-G1, the five review findings, and the re-gate)

Plans:
**Wave 1**
- [x] 96.4-01-PLAN.md — Bottled Steam restored in GameLibSteam (D-964-05); the OD-D quit observed on the TS build `dbd87be4ff`; the gate probe and the 17-item `96.4-UAT.md`

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 96.4-02-PLAN.md — PD-02 decided on the OD-D record and applied (`bottled/launch.rs` and its test); the installer stays Game; the Setup short-circuit logs "already provisioned"

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 96.4-03-PLAN.md — The dead TS deleted after the importer pass: the engine-ledger chain, the raise twin, `steaminstallInstall` and two dead helpers; ten names FORBIDDEN

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 96.4-04-PLAN.md — Launch, library and glue rows re-dated 97/98/92; 96.4 out of the union, the notice default and the glue allow-lists
- [x] 96.4-05-PLAN.md — Services and enginewine rows re-dated by per-symbol last caller (97/98)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 96.4-06-PLAN.md — Eleven orphaned rustInvoke channels retired end to end (286 -> 275), crate ops kept; the pin resolver in process; the clippy ratchet green

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 96.4-07-PLAN.md — Gates final: the four RETIRED oracle shells deleted, the `PHASE_964_ROW` census with inline forms, SC2 amended, the full battery green (`battery_head`)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 96.4-08-PLAN.md — Live gate, bridge: census baseline and Planet Crafter re-baseline, Avernum 6 and Planet Crafter relaunched verified, a Stop, two games at once

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 96.4-09-PLAN.md — Live gate, quit: one and two games, Stop and quit during the Steam wait, the SIGKILL observation

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 96.4-10-PLAN.md — Live gate, 87 56b-1 under `no-crossover.sb` and bottled Steam: Setup short-circuit, XCOM to playing and done, Stop (OD-B), the OD-D re-observation

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 96.4-11-PLAN.md — Close-out: the UAT record, STM-04, the folded todos and STATE

**Gap closure (planned 2026-12-12)**

**Wave 1**
- [x] 96.4-12-PLAN.md — Bottled launch observability: a bounded per-app wine log and the launcher's exit consumed (review WR-01, WR-02); IN-01..03 fixed, all five review rows dispositioned
- [x] 96.4-13-PLAN.md — D-964-07..11 recorded, SC1 and SC3 amended, UAT items 1, 2, 8, 9, 10, 13, 16 re-shaped for the re-gate, the probe sees the overlay and Mac Steam's tracking, the Planet Crafter freeze filed as a todo

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 96.4-14-PLAN.md — `gamelib_proc::spawn::run_exit_helpers`: the one sanctioned exit-drain spawn (Helper class, registered, bounded)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 96.4-15-PLAN.md — The quit's per-bottle `wineserver -k` in the crate (D-964-07): the record's quit kill from the Stop's own chooser, the -k pass before the stamped pass

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 96.4-16-PLAN.md — The shell's production quit port over `run_exit_helpers`; the drain docs and the source gate

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 96.4-17-PLAN.md — Bottled launch (96.4-10-G1): live repro, by-hand bisection, the proven cause fixed in the bottled route only, live confirmation

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 96.4-18-PLAN.md — Re-gate of items 2, 8, 9, 10, 13, 14, 15, 16 on the final tree; PD-02 decided on the observation; STM-04 by the rule

### Phase 97: Steam bridge DRM mode, overlay and known fixes

**Goal**: The bridge launch head, the route verdict and per-game known fixes run in Rust, built dark behind goldens (first of four sub-phases; DRM mode, the overlay and per-game fixes for bridged games run in Rust by the end of 97.3).
**Requirements**: STM-05
**Depends on**: Phase 96.4
**Research flag**: Needs deeper research (DRM boundary rules apply)
**Split (D-01, approved 2026-12-13)**: Split at plan time into 97 / 97.1 / 97.2 / 97.3, which run in strict sequence and share `97-CONTEXT.md`. Everything before 97.3 is built dark and proven by goldens and Rust integration tests; Play flips to the Rust bridge head once, in 97.3, which also runs the one live gate. Rows whose callers outlive a sub-phase carry the sub-phase that deletes them as `deletedBy`.
**Success Criteria** (what must be TRUE):
  1. The four verdict writers with no Rust twin and the D-10/D-12 route and direct-launch changes run in Rust; each changed case is a documented delta (the TS recorders were deleted in 90.2-25), and a user-forced bridge no longer carries a stale `knownBadReason` (D-10(b))
  2. Bridge known fixes (shim cfg lines, DLL overrides, GameMaker probe, launch args and exe override, per-game env and settings) apply per game in Rust, matching their goldens, proven on a title that ships a bundled fix
  3. A Rust launch head assembles the launch op's inputs for the TCP, no-steam-api, withheld and without-Steam arms, with the wine log confined (D-11); the pre-launch update gate stays a TS pre-step in the 98 router and its rows are re-dated to 93 (D-14)

**Plans:** 12/12 plans complete

Plans:
**Wave 1**
- [x] 97-01-PLAN.md — Record the TS launch head (`launch_head` family) over a rebuilt rig, led by one TCP Play
- [x] 97-03-PLAN.md — The four missing verdict writers in Rust; the verdict family replays with nothing deferred
- [x] 97-04-PLAN.md — D-12, D-16 and D-10(c) in `route.rs` as documented deltas, with `bottled_no_widening.rs` narrowed
- [x] 97-05-PLAN.md — D-11: Rust-built, confined, O_NOFOLLOW wine logs and the own-bottle check; the `head` module

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 97-02-PLAN.md — Record the known fixes (bundled-fix proof), the head notices and the direct-launch bridge arm

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 97-06-PLAN.md — The direct-launch bridge arm in Rust (dark) and the D-10(a) game-folder `installPath`
- [x] 97-07-PLAN.md — The per-game known-fix applier in Rust, held to `known_fixes`

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 97-08-PLAN.md — The head notices and the G25 fresh connectivity check in Rust

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 97-09-PLAN.md — TCP engine selection, the bridge bottle settings and the per-app RunnerRegistry in Rust

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 97-10-PLAN.md — The dark `head::run` for the TCP-plain, no-steam-api, withheld and without-Steam arms

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 97-11-PLAN.md — Shutdown and log-hygiene tests, D-14 re-dating to 93, the row census, the validation map

**Gap closure** *(CR-01 from `97-VERIFICATION.md`)*
- [x] 97-12-PLAN.md — D-11 prefix check scoped to wines that read the prefix (the CrossOver global-prefix Play starts again), WR-01 in the Rust head, a live macOS Play, WR-02/WR-03 carried to 97.3

### Phase 97.1: Steam bridge clone core and DRM mode in Rust (INSERTED)

**Goal**: The shared runner clone core and DRM mode run in Rust, dark behind goldens.
**Requirements**: STM-05
**Depends on**: Phase 97
**Success Criteria** (what must be TRUE):
  1. One clone core with a DRM and an overlay policy (ntdll patch, entitlements, signing) replaces the TS clone builders
  2. DRM setup (Valve client fetch within the DRM boundary, `lsteamclient` component, stage, restore, registry, DRM env, anchor and trace) runs in Rust and writes the same `[bridge-drm]` and `bridge drm [<appid>]:` lines, and the census reads them through a Rust `drm_evidence` op
  3. A dedicated `steambridge_drm_prefetch` op replaces `runBridgeDrmPrefetch` for the 98 install and maintenance drivers (D-15)

**Plans:** 13/13 plans complete

Plans:
- [x] 97.1-13-PLAN.md

*(strict sequence: each plan adds a golden family to `gate_tags.rs` `FAMILIES` or edits the shared `drm/`/`clone/` module roots and `drmRig.ts`, so no two plans share a wave)*
- [x] 97.1-01-PLAN.md — Tracer: the ntdll patch recorded from the TS, replayed byte for byte, proven on this Mac's CrossOver; `GAMELIB_REQUIRE_REAL_CROSSOVER`
- [x] 97.1-02-PLAN.md — The DRM trace grammar, writer and relog in Rust; the `drm_evidence` CLI op over paths; the census re-pointed
- [x] 97.1-03-PLAN.md — Pure DRM vectors (env, anchor, registry argvs, layout, `C:\` path) and the component catalogue as one JSON
- [x] 97.1-04-PLAN.md — Clone core read side: detect, verify (the operator's real clones), entitlements, the policy table (D-07, D-08)
- [x] 97.1-05-PLAN.md — Clone core write side: one `ensure_runner` for both policies, fallback, prune, single-flight, quit mid-clone
- [x] 97.1-06-PLAN.md — The Valve client within the DRM boundary: three hosts, bounded streamer, in-process zip listing (D-09)
- [x] 97.1-07-PLAN.md — The `lsteamclient` component: catalogue-pinned, strict tar, re-hash every use, fail closed (D-09)
- [x] 97.1-08-PLAN.md — Bottle stage, restore (backup or depot), registry, stage wine log
- [x] 97.1-09-PLAN.md — The DRM setup orchestrator, `ensure_downloads`, the Mac Steam Helper probe, the setup's Registrant
- [x] 97.1-10-PLAN.md — Two-phase `DrmSeam`, the DRM preflight and launch arms, the fire step's DRM branch, `ProdDrmSeam` (dark)
- [x] 97.1-11-PLAN.md — The `steambridge_drm_prefetch` op through its wiring points; DRM log hygiene; the warm-cache run on this Mac
- [x] 97.1-12-PLAN.md — The two 98 drivers on the op, `liveLaunchPhase` callers on the Rust shim, `runBridgeDrmPrefetch` deleted, the A5 todo for 97.3

### Phase 97.2: Steam bridge overlay and session reactions in Rust (INSERTED)

**Goal**: The Shift+Tab Steam overlay preparation and the bridge session reactions run in Rust, dark behind goldens.
**Requirements**: STM-05
**Depends on**: Phase 97.1
**Success Criteria** (what must be TRUE):
  1. Overlay policy, paths, tokens, notice, attach watch and wine log sink run in Rust, for the TCP clone and the DRM clone
  2. Session reactions move into the Rust session effects, matching their goldens

**Plans:** 10/10 plans complete

*(strict sequence: each plan adds a golden family to `gate_tags.rs` `FAMILIES`, a gate tag, or edits the shared `overlay/`, `head/ports.rs`, `head/run.rs` or `session/` roots, so no two plans share a wave)*

Plans:
- [x] 97.2-01-PLAN.md — Tracer: the overlay's pure vectors (policy, paths, notice, CX_ENV tokens, env merge, the ported probe) recorded from the TS and replayed; one CX_ENV merge for the DRM env too
- [x] 97.2-02-PLAN.md — The overlay's file effects: input checks (stat/lstat split), the wine-log root, retention and path; the real Steam-install arm
- [x] 97.2-03-PLAN.md — The attach watch: hand-parsed attach line, bounded registered poll, quit test, the real console-log arm, Open Question 3 verified
- [x] 97.2-04-PLAN.md — The TCP preparation over ports: clone route through 97.1's core, stops in order, registration, env route, input fix and probe, notices; gate tag `overlay-launch`
- [x] 97.2-05-PLAN.md — `ProdOverlaySeam`, its production steps, the widened `TcpOverlayRequest`, overlay-on `launch_head` cases, Open Question 5 verified, the real clone arm
- [x] 97.2-06-PLAN.md — The DRM clone's overlay: `DrmReady.overlay_tokens`, the `drm_fire` overlay-arm fix, overlay-on `drm_launch` cases
- [x] 97.2-07-PLAN.md — The session reactions state machine, its registered grace timer and its production effects; gate tag `overlay-exit-notice`
- [x] 97.2-08-PLAN.md — The reactions hooked into the session effects for an in-process plan (`#[serde(skip)]`), the late-settle fix, the in-process `launch_flow` mode
- [x] 97.2-09-PLAN.md — Log hygiene over every overlay and reaction line, and the two remaining quit tests
- [x] 97.2-10-PLAN.md — Close-out: the phase gate and real set, the bound VALIDATION map, the 97.3 carry-forwards in ROADMAP

### Phase 97.3: Steam bridge cutover, TS deletion and live gate (INSERTED)

**Goal**: Play launches bridged games through the Rust head, the remaining bridge TypeScript and its registrations are deleted, and the DRM titles pass live.
**Requirements**: STM-05
**Depends on**: Phase 97.2
**Success Criteria** (what must be TRUE):
  1. Grim Dawn, Raft and Ranch Simulator launch and stay bridge-verified (live gate)
  2. The Shift+Tab Steam overlay opens in a bridged game
  3. A DRM-mode launch works with the same lsteamclient game-process trace as before
  4. Play calls the bridge in process (`PlayTerminals::bridge_launch`); `Handoff`, the flight id, `launch_flight_end`, the `steamBridgeSessionEvent` frame and their registrations are retired; all remaining bridge TypeScript dated 97 is deleted, except the update-gate rows re-dated to 93 and the router-layer rows dated 98 (D-14, D-03)

**Carried forward from 97** (97-11, 2026-12-13; none of it is built, and the head is dark until this sub-phase):
- Schedule rows: 97-11 re-dated 17 rows to 97.3 and left 15 at 97 (11 whose gates refuse 97.3, 4 awaiting 97.1 or 97.2 or a verified deleter); the list and the three gates are in `.planning/todos/pending/2026-12-13-eleven-known-fix-and-glue-rows-await-a-97-3-date-three-gates-refuse-it.md` and `97-11-SUMMARY.md`
- `engine_set_online` feeds one boolean, so `ProdConnectivity` answers only Online or Unknown and the monitor short-circuit of the fresh check is lost (G25): a three-state wire change (`2026-12-13-prod-connectivity-answers-only-online-or-unknown-the-monitor-short-circuit-is-lost.md`)
- `ProdSettingsSource::global_settings` reads `config.json` `defaultSettings`, not the TS merged `getSettings()`: the live gate compares a real profile's composed settings against the TS (`2026-12-13-prod-settings-source-reads-default-settings-not-the-merged-get-settings.md`)
- `HeadNoticeHost` owns no 15 s display-ack timer (the shell starts it and calls `expire`), and `bottle_facts_of`'s `protectedNames` is empty (`2026-12-13-head-notice-host-owns-no-ack-timer-and-bottle-facts-protected-names-is-empty.md`)
- The head's engine log lines still format port error text (`2026-12-13-head-engine-log-lines-format-port-error-text-which-may-carry-a-path.md`)
- `97-REVIEW.md` WR-02: `head/prod.rs` `read_interfaces` ignores `IFF_UP`/`IFF_RUNNING`, so a down interface that keeps an address counts as routable and the G25 `no-interface` refusal is skipped; check both flags before the family match, with a pure-helper test, before the head goes live (carried by 97-12)
- `97-REVIEW.md` WR-03: `head/prod.rs` `on_fresh_offline` writes the engine's shared online flag from a point-in-time probe with no re-probe, so one false finding makes winetricks, save sync and Epic prepare act offline for the session; make it log-only or trigger the monitor's own re-probe, with a test that a fresh finding leaves `is_online()` unchanged (carried by 97-12)

**Carried forward from 97.2** (97.2-10, 2026-12-14; built dark, nothing wired live, STM-05 stays Pending for this sub-phase's live gate):
- (a) Inline `parseOverlayOverride` and `readStoredOverlayOverride` into the 98 file `bridge/bottleGameSettings.ts` before `overlayPolicy.ts` is deleted (97-RESEARCH Pitfall 11); the Rust `parse_overlay_override` is already ported (97.2-01 SUMMARY, 97.2-05 SUMMARY `q5`)
- (b) Delete `bridgeSessionReactions.ts`, `registerBridgeSessionEvents` and its registration, the `bridgeSessionReactions` table in `gameSessionState.ts`, `sidecarInternalSendArgs.steamBridgeSessionEvent` and its zod schema, `SESSION_EVENT_CHANNEL`, the wire branch of each of the five reaction hooks in `session/effects.rs` (the `else` arm that calls `send_event`, then `send_event` and the sidecar frame sink), the `Option` on `LaunchInput::plan` (plan becomes required) with the `reactions.is_none() &&` guard on the launcher-settled frame in `on_wine_exit`, and the wire mode of `golden_launch_flow.rs` (`Mode::Wire`, `strip_residue`, `residue_notices`, `take_events`/`hold_events`, `EVENT_MEMBERS`, and the launch_flow `deltas.json` translation) (97.2-08 SUMMARY `deletes_in_97_3`)
- (c) The shell builds `ProdOverlaySeam` from `ProdOverlaySeamParts` (`OverlayDylibs::under` the built `public/bin/<arch>/darwin` directory it already resolves for `built_shim86`/`built_shim64`, `OverlayEnv::from_process()`, the head's `RunnerRegistry` and `ProdNoticePorts`, a `ProdOverlaySteps` over `OverlayStepsParts`, a `ProdOverlayStatePort`), hands the same `Arc` to `HeadCtx.overlay` and `ProdDrmSeamParts.overlay`, builds `ProdReactionEffects` over the head's own `ProdNoticePorts`, `ProdOverlayStatePort` and `ProdAttachWatchPorts` with `ShellLocalZone` (so the DRM latch and the notice counter are shared with the head), sets `SessionCtx::with_reaction_effects`, and the in-process hand-off fills `LaunchInput.plan` from `LaunchParts::reaction_plan(launch_started_ms)` with wall time taken just before the session launch (97.2-RESEARCH A6) (97.2-05 SUMMARY `how_97_3_builds_it`, 97.2-06 SUMMARY `ProdDrmSeamParts_overlay`, 97.2-07 SUMMARY `ProdReactionEffects`, 97.2-08 SUMMARY)
- (d) The 97.3 census dates the five `launchOverlay.ts` relocated schedule rows, the three `bridgeSessionReactions.ts` residue rows, the two `bottleLaunchSignals` rows and the overlay file rows; the TypeScript overlay files (`overlay/*.ts` except `overlayRunnerClone.ts`, already ported in 97.1) and `bottleLaunchSignals.ts` are deleted by 97.3 after a fresh importer pass (97.2 deleted no TypeScript file and dated no schedule row; 97.2-10 only named `testUtils/steamBridgeOracle/overlayRig.ts` as a user in `steamLaunchShimSchedule.test.ts` (`overlayInputArg`, `prepareTcpOverlay`, `SteamGameHandle`) and a caller in `engineWineShimSchedule.test.ts` (`engineSelectionView`), so 97.3 deletes `overlayRig.ts` with the TypeScript it records and drops those three entries)
- (e) Open Question 3, a live check at the gate: compare the game process pid the session monitor matched (`ps`, the `PidKind::Game` pid) with the `game pid=` of the `overlay attach: attached` line; equal means the reactions pass the session's game pid as `game_pid` to `AttachWatchRequest` (a one-argument change, `find_overlay_attach` already takes it); different means keep `None` and the first-line-wins rule and record which pid Steam names (97.2-03 SUMMARY `q3`; 34 of 291 historical attach lines have another game's attach within 60 s before them)
- (f) The D-05 overlay gate items map to the `overlay-launch` and `overlay-exit-notice` gate tags; record `vmmap <pid>`, the `overlay attach: attached` line and the shim's stderr trace, plus the operator's own sight (pixel captures are unreliable, spike 062); the proof is Shift+Tab on a TCP-mode and a DRM-mode game, and until it passes nothing claims STM-05
- (g) The three named golden deltas 97.2-09 added for the clone failure cause stay until the TypeScript oracle is retired: two in the `clone` family (`golden_clone.rs` DELTAS plus `clone/deltas.json`: `clone--build-drm-both-copies-fail`, `clone--build-overlay-both-copies-fail`) and one in `overlay_prepare` (the `cp-stderr` kind in `golden_overlay_prepare.rs` plus its `deltas.json`: `overlay_prepare--step-clone-both-copies-fail`); a re-record of those goldens would silently drop the protection (97.2-09 SUMMARY)
- (h) Other 97.2 hand-offs: the Rust reactions table (the one behind the `overlay-exit-notice` tag's cases) keeps an earlier launch's entry until `settled()` or a quit drops it (a later launch of the same app does not drop it as the TypeScript did; 97.2-07 SUMMARY `structural_differences`); the Rust watch logs `overlay attach: attached` without the raw console line (RESEARCH delta 1, T-28-04), so a gate UAT item reads only `attached` and `not attached within` (97.2-03 SUMMARY `deltas`); `OverlayEnv::from_process()` reads the three overlay environment variables once per process where the TypeScript read them per launch (97.2-05 SUMMARY)
- (i) Fix the four open 97.2 review warnings before 97.3 turns the code on (`97.2-REVIEW.md`; dispositions open in `97.2-REVIEW-DISPOSITION.md`): WR-01 `ReactionsTable::insert` never prunes, so a Stop, deadline or superseded session's entry leaks (prune older generations in `insert`, remove the entry in `stop_session` and `on_deadline`); WR-02 `on_launcher_settled` can run before `on_spawned`, skipping the unmonitored DRM relog (relog in `on_spawned` when `wrapper_settled && !monitored`); WR-03 `crossover_bin_dir` and `detect_crossover` run before `PREPARE_REGISTRANT` is taken and without the cancel token (`overlay/prepare.rs`); WR-04 `ProdOverlaySteps::end_session_with` runs `wineserver -k` on a bare `spawn_blocking` with no Registrant, a 15 s bound against the 5 s exit budget (`overlay/steps.rs`). IN-01 to IN-06 are advisory.

**Plans:** 22/22 plans complete

*(strict sequence except Wave 1: plans that compile the same crate or edit the schedule tests never share a wave; 97.3-02 is TS-only and runs beside 97.3-01)*

Plans:
**Wave 1**
- [x] 97.3-01-PLAN.md — 97.2 review fixes before the head runs: reactions table pruning, relog order, overlay Registrants, FIFO-safe console read; dispositions closed (carry-forward (i))
- [x] 97.3-02-PLAN.md — The update gate as a TS pre-step before steamlaunch_play (`prepareBridgeLaunch`, dated 93; D-14, Open Question 1)

**Waves 2 to 6** *(the head made live-ready, still dark)*
- [x] 97.3-03-PLAN.md — Merged settings, protected bottle names, path-free engine log lines, the settings parity report
- [x] 97.3-04-PLAN.md — Three-state connectivity end to end; 97 WR-02 (`iface_usable`) and WR-03 (log-only fresh offline)
- [x] 97.3-05-PLAN.md — The head dialog ack: `head:` ids, the registered 15 s timer, the `steambridge_dialog_displayed` route
- [x] 97.3-06-PLAN.md — `head::install`/`bridge_play` on the session runtime, the start line, the reaction plan, lazy reaction effects, the production smoke
- [x] 97.3-07-PLAN.md — The shell builds and installs the head's port graph at boot (carry-forward (c)), pure at install

**Wave 7** *(the flip)*
- [x] 97.3-08-PLAN.md — Play, Launch without Steam and the direct verdict run the Rust head in process (`PlayTerminals::bridge_launch`), no wire change

**Waves 8 to 17** *(retirement and deletion, each plan ending green)*
- [x] 97.3-09-PLAN.md — The router stops reaching the TS head; the head and direct-launch closure deleted
- [x] 97.3-10-PLAN.md — Handoff, the flight id and `launch_flight_end` retired end to end; retired-names gates
- [x] 97.3-11-PLAN.md — The 98 drivers' DRM runner and engine facts come from Rust (todo drm-wineserver-bin-dir)
- [x] 97.3-12-PLAN.md — One Rust op for the live bridge bottle settings; wine tools and engine deps on it
- [x] 97.3-13-PLAN.md — The reactions wire retired: plan required, `steamBridgeSessionEvent` and its registrations gone (carry-forward (b))
- [x] 97.3-14-PLAN.md — Overlay override re-homed (a); the TS DRM, overlay and runtime closure deleted (d)
- [x] 97.3-15-PLAN.md — Archive helpers moved to `meta/`; the eleven-plus-four known-fix rows resolved, no gate widened
- [x] 97.3-16-PLAN.md — Remaining dead exports deleted, rows re-dated by last caller; the runner adapter decided
- [x] 97.3-17-PLAN.md — Orphaned rustInvoke channels retired, `steambridge_launch` first (Open Question 2)
- [x] 97.3-18-PLAN.md — The TS bridge oracle retired, gate tags in Rust, the PHASE_97 census, final floors and ceilings

**Waves 18 to 21** *(evidence)*
- [x] 97.3-19-PLAN.md — Full battery recorded as `battery_head`; `97.3-UAT.md` and the gate-97.3 probe
- [x] 97.3-20-PLAN.md — Live gate part 1: TCP and DRM relaunches, Shift+Tab on both paths, the attach pid check (SC1 to SC3)
- [x] 97.3-21-PLAN.md — Live gate part 2: Stop and quits, Launch without Steam, the update gate, settings parity, offline refusal
- [x] 97.3-22-PLAN.md — Close-out: STM-05 by the gate record, todo sweep, validation statuses

### Phase 98: Shell cutover

**Goal**: The pass-through channels, store embed, files, connectivity, dialogs service, and game info and game-ops channels are served by Rust, with the sidecar still running for the rest.
**Requirements**: RET-01
**Depends on**: Phases 93, 94, 97
**Research flag**: Standard (family research: `phases/98-shell-cutover/98-RESEARCH.md`)
**Split (2026-12-17, operator-approved):** research sized the work at about 72 plans, so it runs as six sub-phases in strict sequence (98, 98.1, 98.2, 98.3, 98.4, 98.5) sharing `98-CONTEXT.md`. The sidecar keeps running until 98.5. The family's original success criteria are owned as follows: links and single-instance (SC1) and quit (SC2) are built in 98.4 and proved with no sidecar in 98.5; the dev vault (SC3) and the final deletions (SC4) are 98.5.
**Success Criteria** (what must be TRUE):
  1. Every renderer channel in these families is answered by Rust in the running app, with parity against goldens recorded from the real TS where behaviour is ported
  2. The dead channels and handlers in these families are deleted on both sides, and `pnpm check:ipc-contract` is green
  3. Schedule rows dated `deletedBy: 98` carry the sub-phase that actually deletes them, and the schedule tests are green
  4. The app still builds and runs with the sidecar spawned for the families not yet cut over

**Plans:** 13/13 plans complete

Plans:
**Wave 1**
- [x] 98-02-PLAN.md — schedule rows dated 98 re-dated by last caller (info, engineWine, humbleShortcuts, launchPortComplete, storeMirror); D-12 check 4 re-homed to Phase 99
- [x] 98-03-PLAN.md — schedule rows dated 98 re-dated by last caller (sideload, GOG, Legendary, Nile, Steam schedules)
- [x] 98-04-PLAN.md — new gamelib-app crate: the connectivity state machine, golden-pinned against the TS monitor, in CI

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 98-01-PLAN.md — tracer: the NativeHost::app_call seam; clipboard, getMaxCpus and App Management channels native

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 98-05-PLAN.md — open-page, notify, lock/unlock and relaunchApp native; the five dead channels deleted on both sides (D-10)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 98-06-PLAN.md — dialogs service: openDialog and dialogDisplayed native, one Rust in-app dialog emitter

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 98-07-PLAN.md — the ten store-embed channels native; TS registration and seam deleted

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 98-08-PLAN.md — files family native (openFolder, config/item reveal, checkDiskSpace, pathExists)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 98-09-PLAN.md — connectivity cutover: Rust owner and three channels; sidecar monitor reduced to a mirror

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 98-10-PLAN.md — getGameInfo and setGameMetadataOverride native; every game channel recorded from the TS

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 98-11-PLAN.md — getExtraInfo, getInstallInfo and getLaunchOptions native

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 98-12-PLAN.md — isNative, isGameAvailable, changeInstallPath and changeGameVersionPinnedStatus native; orphaned TS deleted

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 98-13-PLAN.md — close: sidecar-served ledger, rustInvoke orphan retirement and census, no row dated 98, decision record

### Phase 98.1: Shell cutover — settings, engine facts and shortcuts (INSERTED)

**Goal**: Settings read and write, engine/Wine fact assembly and shortcuts run in Rust with no TS assembly step.
**Requirements**: RET-01
**Depends on**: Phase 98
**Research flag**: Standard (family research: `phases/98-shell-cutover/98-RESEARCH.md`)
**Success Criteria** (what must be TRUE):
  1. Global and per-game settings are read and written by Rust, with write shapes matching goldens recorded from the real TS
  2. Engine/Wine facts that TS assembles before calling Rust today are assembled in Rust
  3. Shortcut channels are served by Rust and their TS handlers are deleted

**Plans:** 17/17 plans executed

Plans:
**Wave 1** (parallel)
- [x] 98.1-01-PLAN.md — settings write oracle and the Rust writer (set_setting, write_game_config, D-981-01 set-keys shape, guards)
- [x] 98.1-02-PLAN.md — engine/Wine facts oracle: TS goldens for the ten fact channels
- [x] 98.1-03-PLAN.md — shortcuts oracle: TS goldens for the six shortcut channels and every GOG arm

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 98.1-04-PLAN.md — Rust boot writes the fresh profile and resyncs the settings mirror; TS boot writes deleted

**Wave 3**
- [x] 98.1-05-PLAN.md — every TS settings write goes through Rust; install dialogs await their write; recorder trimmed

**Wave 4**
- [x] 98.1-06-PLAN.md — TS settings caches and write methods deleted (reads always fresh); write recorder and alternatives-discovery wire retired

**Wave 5**
- [x] 98.1-07-PLAN.md — setSetting and the three settings reads native on a durable, ordered settings slice; Steam bottle-title routing ported

**Wave 6**
- [x] 98.1-17-PLAN.md — writeConfig (replies after the write), showUpdateSetting and hasExecutable native; TS settings registration deleted (split from 98.1-07)

**Wave 7**
- [x] 98.1-08-PLAN.md — D-981-01 end to end: install dialogs send set keys only, launch-hook Wine write in Rust, reader census

**Wave 8**
- [x] 98.1-09-PLAN.md — changeTrayColor and changeLanguage native; the 500 ms tray timer and settings_set retired

**Wave 9**
- [x] 98.1-10-PLAN.md — compatibility marks (runs-for-me, CrossOver index) native; TS modules deleted

**Wave 10**
- [x] 98.1-11-PLAN.md — runner misc (playtime, achievements, syncSaves, legendary version) native

**Wave 11**
- [x] 98.1-12-PLAN.md — Wine toggles and Winetricks channels native over a Rust fact-read seam

**Wave 12**
- [x] 98.1-13-PLAN.md — getEngineState and runWineCommand(ForGame) native over Rust-built facts; their wires retired

**Wave 13**
- [x] 98.1-14-PLAN.md — callTool native; TS engine/Wine fact assembly deleted (bridge install driver facts left for 98.3)

**Wave 14**
- [x] 98.1-15-PLAN.md — six shortcut channels native; sidecar-served ledger reaches 0

**Wave 15**
- [x] 98.1-16-PLAN.md — close: 98.1 row census, last orphan wires retired, 98.2 and 98.3 carry-forward, full suite

### Phase 98.2: Shell cutover — Play, refresh and game management (INSERTED)

**Goal**: Play, library refresh, uninstall, move, import, update-check and Reset GameLib run in Rust.
**Requirements**: RET-01
**Depends on**: Phase 98.1
**Research flag**: Standard (family research: `phases/98-shell-cutover/98-RESEARCH.md`)
**Success Criteria** (what must be TRUE):
  1. Play from the library and from the tray is started by Rust with no sidecar round-trip, including the retirement of the dead presence hooks
  2. Refresh, uninstall, move, import and update-check are served by Rust
  3. Reset GameLib works as it does today (D-08)

**Plans:** 25/25 plans executed

Plans:
**Wave 1**
- [x] 98.2-01-PLAN.md — The funnel asks no sidecar hook; launchManagerCall, SidecarManagerHooks and the presence hooks retired
**Wave 2**
- [x] 98.2-02-PLAN.md — Eighteen orphaned sidecar-to-Rust wires and the runner-call transport retired
**Wave 3**
- [x] 98.2-03-PLAN.md — Protected roots goldened from the TS and built once by the shell for every Rust removal
**Wave 4**
- [x] 98.2-04-PLAN.md — steamDirectLaunchVerdict, steamLaunchWithoutSteamOnce, steamPlayHere, abort and clearAchievementCache native
**Wave 5**
- [x] 98.2-05-PLAN.md — Launch body: goldens and one shared Rust launch with the settings barrier inside; the tray uses it
**Wave 6**
- [x] 98.2-06-PLAN.md — Native `launch`; the TS launch handler, its census rows and recorder deleted in the same commit
**Wave 7**
- [x] 98.2-07-PLAN.md — Tray launches without the sidecar; runner-less recents dropped (D-982-02); trayResolveRunner deleted
**Wave 8**
- [x] 98.2-08-PLAN.md — Uninstall goldens for every runner (census and self key pinned); non-Steam uninstall orchestration in gamelib-app
**Wave 9**
- [x] 98.2-09-PLAN.md — Steam and bridge uninstall arms with their notices
**Wave 10**
- [x] 98.2-10-PLAN.md — Uninstall body on production ports over temp dirs; census on every guard request; recovery wire
**Wave 11**
- [x] 98.2-11-PLAN.md — Native `uninstall`; the TS uninstall deleted in the same commit; its wires retired
**Wave 12**
- [x] 98.2-12-PLAN.md — Import body: goldens, gamelib-app import, settings through write_game_config (D-981-01)
**Wave 13**
- [x] 98.2-13-PLAN.md — Native `importGame`; the TS import deleted in the same commit; import wires and the generic write wire retired
**Wave 14**
- [x] 98.2-14-PLAN.md — Steam refresh roots and in-flight ids built in Rust
**Wave 15**
- [x] 98.2-15-PLAN.md — Refresh body for every runner; GOG call preparation in process; boot refresh settled
**Wave 16**
- [x] 98.2-16-PLAN.md — Native `refreshLibrary`; the TS refresh deleted in the same commit; refresh wires retired
**Wave 17**
- [x] 98.2-17-PLAN.md — Focus reconcile run by Rust; the focus frame deleted
**Wave 18**
- [x] 98.2-18-PLAN.md — Move goldens for every runner (Steam included); non-Steam move orchestration in gamelib-app
**Wave 19**
- [x] 98.2-19-PLAN.md — Steam Move as the MoveApp flow (D-982-01); the move body on production ports over temp dirs
**Wave 20**
- [x] 98.2-20-PLAN.md — Native `moveInstall`; the TS move and installReconcile.ts deleted in the same commit; move wires retired
**Wave 21**
- [x] 98.2-21-PLAN.md — Update-check body with auto-update and a Rust attempt map
**Wave 22**
- [x] 98.2-22-PLAN.md — Native `checkGameUpdates`; the TS check and attempt map deleted; list wires retired
**Wave 23**
- [x] 98.2-23-PLAN.md — Native Clear Cache with a bounded wait for connectivity; the Amazon stores' TS mirror deleted
**Wave 24**
- [x] 98.2-24-PLAN.md — Native Reset GameLib (D-08) over temp-dir-tested paths; the TS reset and the shell-files module deleted
**Wave 25**
- [x] 98.2-25-PLAN.md — Close-out census (recorders included), resolved todos closed, whole suite once

### Phase 98.3: Shell cutover — bridge install and maintenance orchestrator (INSERTED)

**Goal**: Bridge install and maintenance are orchestrated in Rust and the download hand-off is gone.
**Requirements**: RET-01
**Depends on**: Phase 98.2
**Research flag**: Standard (family research: `phases/98-shell-cutover/98-RESEARCH.md`)
**Success Criteria** (what must be TRUE):
  1. The bridge install and maintenance drivers are replaced by a Rust orchestrator and their TS is deleted (96.4 D-964-01, 97 D-03)
  2. `downloads_handoff.rs`, `downloadHandOff.ts`, both hand-off frames, the `downloads_run_settled` op and the `BridgeHandOff` port are deleted
  3. Steam Verify and Stop behave as they do today (the bridge-DLL-only Verify is ported unchanged, D-13; Phase 101 replaces it). Steam Move is ported in 98.2 (D-982-01)
  4. The 32-bit reinstall offers, including `gogMacArchVerdict`, are served from Rust

**Plans:** 16/16 plans complete

Plans:
**Wave 1**
- [x] 98.3-01-PLAN.md — Bridge driver goldens recorded from the real TS (install, maintenance, queue hand-off, native orphan)

**Wave 2** *(parallel: disjoint files)*
- [x] 98.3-02-PLAN.md — Orchestrator core in gamelib-steambridge: ports, cancel registry (token before first op), run_install
- [x] 98.3-03-PLAN.md — Small channels native (install size, user route, remove all copies) and their TS deleted

**Wave 3**
- [x] 98.3-04-PLAN.md — Bottle provisioning in the orchestrator (fallback, DXVK retry, discard only what the run created)

**Wave 4**
- [x] 98.3-05-PLAN.md — Maintenance in the orchestrator: run_verify (D-13 unchanged) and run_update

**Wave 5**
- [x] 98.3-06-PLAN.md — Shell production fills for every orchestrator port, the three-step Steam Stop, Refresh sees orchestrator runs

**Wave 6**
- [x] 98.3-07-PLAN.md — Queue bridge runs in process; the download hand-off deleted on both sides

**Wave 7**
- [x] 98.3-08-PLAN.md — Native `repair` for every runner; TS repair and the maintenance driver deleted

**Wave 8**
- [x] 98.3-09-PLAN.md — Kill goldens and Rust body; one shared wine shutdown in gamelib-launch

**Wave 9**
- [x] 98.3-10-PLAN.md — Native `kill` for every runner; TS Stop surface deleted; no 98.3 ledger row left

**Wave 10**
- [x] 98.3-11-PLAN.md — 32-bit reinstall offers in Rust (GOG, Legendary, Steam), held until the frontend is ready

**Wave 11**
- [x] 98.3-12-PLAN.md — TS 32-bit recovery and the recovery uninstall wire deleted

**Wave 12**
- [x] 98.3-13-PLAN.md — TS bridge install route and the sidecar-EOF settle hook deleted

**Wave 13**
- [x] 98.3-14-PLAN.md — Steam credentials flag written by Rust; the Steam sign-in frame listeners deleted

**Wave 14**
- [x] 98.3-15-PLAN.md — Every rustInvoke wire owned by 98.3 retired on both sides

**Wave 15**
- [x] 98.3-16-PLAN.md — Close-out: 98.3 row census, todos, live checks for the 98.5 gate, full suite once

### Phase 98.4: Shell cutover — sign-in capture, links, quit and boot (INSERTED)

**Goal**: OAuth login capture, the remaining app-shell features, `gamelib://` links, the quit path and the boot sequence are implemented in Rust.
**Requirements**: RET-01
**Depends on**: Phase 98.3
**Research flag**: Standard (family research: `phases/98-shell-cutover/98-RESEARCH.md`)
**Success Criteria** (what must be TRUE):
  1. A `gamelib://` link launches or offers to install the right game, warm and cold, handled in Rust (D-04 to D-07)
  2. Menu, window close and tray Quit go through one Rust quit path (D-01 to D-03)
  3. Everything boot and the sidecar READY line trigger today runs from the Rust boot sequence
  4. OAuth capture and the remaining app-shell features, including the D-08 release check and changelog, login background and Snap warning, are served by Rust
  5. No renderer channel is served by the sidecar

**Plans:** 13/13 plans executed

Plans:

**Wave 1**
- [x] 98.4-01-PLAN.md — links and quit goldens recorded from the real protocol.ts and quitHandler.ts; pre-phase baseline

**Wave 2**
- [x] 98.4-02-PLAN.md — OAuth capture, app-shell (frontendReady boot work) and boot-job goldens recorded
- [x] 98.4-03-PLAN.md — gamelib-app links and quit ports replaying their goldens (D-05 delta, named quit answers)

**Wave 3**
- [x] 98.4-04-PLAN.md — gamelib-app oauth_capture, app_shell and boot_jobs ports replaying their goldens
- [x] 98.4-05-PLAN.md — one Rust quit path for tray, window close, Cmd+Q and Dock; D-01 text; the sidecar quit hand-off deleted

**Wave 4**
- [x] 98.4-06-PLAN.md — the renderer's quit is a native channel, shortcuts served in the renderer; quitHandler.ts deleted

**Wave 5**
- [x] 98.4-07-PLAN.md — every gamelib:// link source handled in Rust (links_native, held pushes, D-05 message)

**Wave 6**
- [x] 98.4-08-PLAN.md — protocol.ts, handleProtocolUrl and the routers only links used deleted; engine-facts todo closed

**Wave 7**
- [x] 98.4-09-PLAN.md — frontendReady, login background, changelog and releases native; appShellFlowRegistration.ts deleted

**Wave 8**
- [x] 98.4-10-PLAN.md — oauthCaptureLogin native, the ledger empty, the TS capture and login seam deleted

**Wave 9**
- [x] 98.4-11-PLAN.md — Rust boot jobs and the sign-in activation in run_setup; TS boot steps deleted

**Wave 10**
- [x] 98.4-12-PLAN.md — 98.4 orphan wires retired on both sides; the 98.4 row census with every row resolved

**Wave 11**
- [x] 98.4-13-PLAN.md — the sidecar-absent proof module, todos, live checks for the 98.5 gate, full suite once

### Phase 98.5: Shell cutover — sidecar off, TS deletion and live gate (INSERTED)

**Goal**: GameLib runs with no Node sidecar, the cutover's TS and wire are deleted, the dev vault is compiled out of release builds, and the family's live gate passes.
**Requirements**: RET-01, RET-04
**Depends on**: Phase 98.4
**Research flag**: Standard (family research: `phases/98-shell-cutover/98-RESEARCH.md`)
**Success Criteria** (what must be TRUE):
  1. A `gamelib://` link opens the right screen in a running app and in a cold start, and a second launch focuses the existing window
  2. Quitting the app (menu, window close, tray) exits cleanly with no sidecar involved
  3. A dev build launched with the dev-vault flag does not prompt for the Keychain on every launch, and release builds contain no dev vault code
  4. `protocol.ts`, `quitHandler`, the TS boot sequence, `processGuards` and all remaining `sidecar/` registrations are replaced or deleted, with unreachable leftovers (`legacyZoomDataCleanup`, `devEpicCookieSweep`, `nativeImageShim`) deleted
  5. The single operator live gate (D-11, D-12) passes on the final tree

**Plans:** 40/40 plans complete

Expected jest reds between plans (the post-wave `pnpm test` gate fails on these suites only; execution continues): 98.5-01 to
98.5-04 (Backend source gates reading the deleted shell files; 98.5-04 ends it) and 98.5-09 to 98.5-11 (Backend and Meta gates and
the five ratchets reading the deleted TS; 98.5-11 ends it).

Plans:
- [x] 98.5-35-PLAN.md
- [x] 98.5-36-PLAN.md
- [x] 98.5-37-PLAN.md
- [x] 98.5-38-PLAN.md
- [x] 98.5-39-PLAN.md
- [x] 98.5-40-PLAN.md
- [x] 98.5-17-PLAN.md
- [x] 98.5-18-PLAN.md
- [x] 98.5-19-PLAN.md
- [x] 98.5-20-PLAN.md
- [x] 98.5-21-PLAN.md
- [x] 98.5-22-PLAN.md
- [x] 98.5-23-PLAN.md
- [x] 98.5-24-PLAN.md
- [x] 98.5-25-PLAN.md
- [x] 98.5-26-PLAN.md
- [x] 98.5-27-PLAN.md
- [x] 98.5-28-PLAN.md
- [x] 98.5-29-PLAN.md
- [x] 98.5-30-PLAN.md
- [x] 98.5-31-PLAN.md
- [x] 98.5-32-PLAN.md
- [x] 98.5-33-PLAN.md
- [x] 98.5-34-PLAN.md
- Wave 1
  - [x] 98.5-01-PLAN.md — Sidecar spawn off: relay fails closed, exit stage cut, no-spawn pin, shell plugin removed (EXPECTED RED until 98.5-04)
  - [x] 98.5-03-PLAN.md — frontendReady waits (bounded) for the dialog listener (98.4 warning 2)
- Wave 2
  - [x] 98.5-02-PLAN.md — Dead Rust cascade: the TS-to-Rust dispatcher and everything only it reached (EXPECTED RED until 98.5-04)
- Wave 3
  - [x] 98.5-04-PLAN.md — TS source gates and the dev script follow the spawn-free shell (ends the 98.5-01 red)
  - [x] 98.5-05-PLAN.md — Dev vault compiled out of release builds, proved by a release-binary needle check (RET-04)
  - [x] 98.5-06-PLAN.md — Crate items whose only caller was the deleted wire deleted (bridge-running family)
- Wave 4
  - [x] 98.5-07-PLAN.md — Shell frames nobody reads deleted; the shell seam renamed
- Wave 5
  - [x] 98.5-08-PLAN.md — Crate mirrors and emitters deleted; the trait seam renamed
- Wave 6
  - [x] 98.5-09-PLAN.md — Stub entry, census with KEEP list, and the TS backend deleted down to it (EXPECTED RED until 98.5-11)
- Wave 7
  - [x] 98.5-10-PLAN.md — rustInvoke contract retired on both sides (EXPECTED RED until 98.5-11)
- Wave 8
  - [x] 98.5-11-PLAN.md — Absence test; every jest gate and ratchet reconciled to the smaller tree (ends the 98.5-09 red)
- Wave 9
  - [x] 98.5-12-PLAN.md — Close-out: packaged build parked in the gate directory and needle-checked, full suite and ratchets once, leftovers todo closed
  - [x] 98.5-13-PLAN.md — Live gate contract authored (consolidated checklist, capture helper with child probe, seven-test review, Phase 99 todos)
- Wave 10
  - [x] 98.5-14-PLAN.md — Live gate run 1 (blocking human)
- Wave 11
  - [x] 98.5-15-PLAN.md — Live gate run 2, packaged app with OS-delivered links, desk review (blocking human)
- Wave 12
  - [x] 98.5-16-PLAN.md — Gate results written back into the 98-family UAT and verification files

### Phase 99: Sidecar deletion

**Goal**: GameLib ships and updates with no Node runtime, and a gate keeps it that way.
**Requirements**: RET-02, RET-03
**Depends on**: Phase 98.5
**Research flag**: Needs deeper research (packaged macOS build with sidecar absent, updater-from-previous-release test)
**Success Criteria** (what must be TRUE):
  1. The macOS, Windows and Linux packages contain no Node runtime or sidecar binary, and the signed and notarized macOS build passes `codesign --verify --deep`
  2. Credentials and settings carry over when 0.16.0 is installed over v0.15.6, and auto-update from 0.16.0 to 0.16.1 succeeds (99-CONTEXT D-01/D-02/D-09: no build before 0.16.0 checks for updates)
  3. `src/backend`, the SEA build, the backend jest project, `smoke:sidecar` and the sidecar CI steps are deleted, and `nodeRetired.test.ts` fails if any of them returns
  4. `cargo test --workspace` is green on all three OS legs, and the package size delta is recorded
  5. The CLAUDE.md sidecar convention is replaced by the Rust shutdown contract

**Plans:** 27/27 plans complete

Plans:
**Wave 1**
- [x] 99-01-PLAN.md — Local push gates, operator decisions (push, machines, accounts), first CI round
- [x] 99-02-PLAN.md — Test baseline; retire the ratchets that count files under `src/backend`
- [x] 99-03-PLAN.md — Update check: the tested ask → teardown → install sequence in `gamelib-app`
- [x] 99-04-PLAN.md — One live checklist for macOS, Windows and Linux (`99-UAT.md`)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 99-05-PLAN.md — Shared test helpers to `meta/testUtils` and `src/common/testUtils`
- [x] 99-06-PLAN.md — Update check wired into the shell and the exit path
- [x] 99-24-PLAN.md — Windows reds of `gamelib-steambridge`

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 99-08-PLAN.md — Test batch A: 25 source and config gates to `meta/`
- [x] 99-09-PLAN.md — Test batch B: 18 parity, absence and redaction gates to `meta/`
- [x] 99-10-PLAN.md — Test batch C: 22 IPC contract and shared-code tests
- [x] 99-11-PLAN.md — Test batch D: 8 native Steam helper tests
- [x] 99-12-PLAN.md — Live Rust source rules kept; port-complete and dead tests deleted
- [x] 99-25-PLAN.md — Update rehearsal on macOS: a local build updates itself from the live feed, nothing published

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 99-07-PLAN.md — Types, allowlist and fixtures out of `src/backend`

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 99-13-PLAN.md — `src/backend` deleted, configuration cleaned, test ledger closed
- [x] 99-14-PLAN.md — Remaining Rust CI reds and flaky session tests

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 99-26-PLAN.md — Second push and CI round before the workflows change

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 99-15-PLAN.md — Sidecar removed from source, package and workflows; `nodeRetired.test.ts`

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 99-16-PLAN.md — Release jobs inspect the built package and verify the macOS signature
- [x] 99-17-PLAN.md — CLAUDE.md, conventions skill and public documents
- [x] 99-27-PLAN.md — `cargo test --workspace` in CI; last sidecar wording in code and configuration

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 99-18-PLAN.md — One commit green on three systems, release dry run

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 99-19-PLAN.md — 0.16.0 draft and package sizes

**Wave 11** *(blocked on Wave 10 completion)*
- [x] 99-20-PLAN.md — Live sittings: 0.16.0 over v0.15.6 on three systems

**Wave 12** *(blocked on Wave 11 completion)*
- [x] 99-21-PLAN.md — Triage, 0.16.0 published, updater feed moved

**Wave 13** *(blocked on Wave 12 completion)*
- [x] 99-22-PLAN.md — 0.16.1 published, live auto-update on three systems

**Wave 14** *(blocked on Wave 13 completion)*
- [x] 99-23-PLAN.md — Evidence table and todos

### Phase 100: Game page without the ⋮ menu

**Goal:** The game page has no ⋮ menu: every action sits next to what it changes. The left card is the game (store link, Edit details, Favourite heart by the title, category chips, Hide); the Install tab is the hub for your copy (Location → Open/Move, Size → Modify, Version → Verify/Check for updates, integration switch rows, red Uninstall last behind a confirmation); the ⚙ dialog owns how the game runs; the footer holds only tier-one actions. Requirements and the left-card play-time block are removed as duplicates; pending and error states live inside each row. Design source: sketch 012 (folds in 010, 011) — `.claude/skills/sketch-findings-gamelib/references/game-page.md`.
**Requirements**: TBD
**Depends on:** Nothing (frontend-only; independent of the v0.11 port phases)
**Plans:** 24/26 plans executed

Plans:
**Wave 1**
- [x] 100-01-PLAN.md — Install tab skeleton: shortcuts switch row end to end, installActionGates + rowAction, --fav and switch-track tokens

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 100-02-PLAN.md — Left card library row: Favourite heart, category chips + create-and-assign popover, Hide + hidden notice

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 100-03-PLAN.md — Play time into the footer status line (TimeContainer deleted), Edit details pencil, store badge link

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 100-04-PLAN.md — Location / Size / Version rows: Move, Set install folder, Modify, Verify, Update, What's new with busy, gating and inline failure

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 100-05-PLAN.md — Cloud saves row + Auto-sync switch, Engine and static facts, not-installed facts + Locate link, notes; InstalledInfo retired

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 100-06-PLAN.md — Show in Steam and Runs for me switch rows, danger zone (Uninstall / Remove all copies)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 100-07-PLAN.md — ⚙ dialog: Logs tab (log modal type merged), EOS overlay switch, Wine prefix folder button

**Wave 8** *(blocked on Wave 7 completion)*
- [x] 100-08-PLAN.md — Footer Install ▾ Locate for non-Steam, tab relabel, Apple compatibility + ProtonDB on Ratings

**Wave 9** *(blocked on Wave 8 completion)*
- [x] 100-09-PLAN.md — Delete ⋮ with every gate retargeted, D-07 GameCard menu guard, dead CSS removed

**Wave 10** *(blocked on Wave 9 completion)*
- [x] 100-10-PLAN.md — 100-HUMAN-UAT.md (D-15 themes, D-16 store walk) and the full phase-gate run

**Wave 11** *(gap closure, blocked on Wave 10 completion)*
- [x] 100-11-PLAN.md — Shell: moveInstall, changeInstallPath, steamRemoveAllCopies on LONG_RUNNING_CHANNELS with Rust pins and the TS mirror (CR-02)
- [x] 100-12-PLAN.md — Version row renders with no install.version ("Unknown", Verify reachable) plus a hook-harness render test; RowFailure Retry obeys its gate (CR-01)

**Wave 12** *(gap closure, blocked on 100-12)*
- [x] 100-13-PLAN.md — Location row truthful past 60 s (timeout hand-off, failure hidden while moving), gate-aware Retry, non-sticky failures, Open for third-party games (CR-02, WR-04, WR-02)

**Wave 13** *(gap closure, blocked on 100-11 and 100-13)*
- [x] 100-14-PLAN.md — Danger-zone failure path for Uninstall and Remove all copies (WR-05), UAT items 19-20, review dispositions, full phase-gate run

**Wave 14** *(UAT gap closure; wave 1 of the 100-15 to 100-21 round)*
- [x] 100-15-PLAN.md — Title row, heart and category row lead the left card; sideload badge size (G-100-1, G-100-9)
- [x] 100-17-PLAN.md — Folder and file pickers attach to the main window; Move… reads busy while its picker is open (G-100-20)
- [x] 100-19-PLAN.md — macOS shortcut label names the Desktop, Desktop prompt reason, honest failed-delete log (G-100-11)

**Wave 15** *(UAT gap closure, blocked on Wave 14 completion)*
- [x] 100-16-PLAN.md — Category popover on the modal surface, measured in every theme; nord light joins the UAT walk (G-100-12)
- [x] 100-18-PLAN.md — Cloud saves work out the saves folder on demand, with an inline failure and Retry (G-100-8)

**Wave 16** *(UAT gap closure, blocked on Wave 15 completion)*
- [x] 100-20-PLAN.md — Switch rows move at once and snap back on failure (G-100-11b, D-24)

**Wave 17** *(UAT gap closure, blocked on Wave 16 completion)*
- [x] 100-21-PLAN.md — D-24 in the design record and UAT, full gate run

**Wave 18** *(verification gap closure, blocked on Wave 17 completion; wave 1 of the 100-22 to 100-26 round)*
- [x] 100-22-PLAN.md — Cloud saves and Auto-sync: gated sync Retry that always repeats the sync, a lookup error told apart from "no folder", one open per click (CR-03, WR-12, WR-13, WR-14)
- [x] 100-23-PLAN.md — removeFromSteam answers whether the game is gone from Steam, and the switch follows it (WR-15)
- [x] 100-24-PLAN.md — A saves-folder lookup that fails is an error from GOG and legendary, and ⚙ → Cloud Saves Sync survives it (WR-14, backend half)

**Wave 19** *(verification gap closure, blocked on 100-22)*
- [ ] 100-25-PLAN.md — Optional content rows follow a gate, and a change that cannot be checked stays in its row (WR-09, WR-10, WR-11, IN-13)

**Wave 20** *(verification gap closure, blocked on Wave 19 completion)*
- [ ] 100-26-PLAN.md — UAT items 22 to 24, two rules in the design record, full gate run

### Phase 101: Steam Verify & Move install

**Goal:** Verify and Move work for Steam games. For games installed by native Mac Steam, Verify calls
`StartValidatingApp` and Move calls `CanMoveApp` then `MoveApp` through the bridge helper (spikes 090
and 091), with completion tracked by install state and the cached install path refreshed after a
move. For bridge (CrossOver-bottled) games, the meaning of Verify and Move is settled in discussion
(GameLib's own Rust depot verifier is the likely Verify). Move for native Mac Steam games is not a
stub: it is a working `MoveApp` flow that Phase 98.2 ports to Rust as it is (D-982-01), so what is
left here is Verify, the bridge-DLL-only `repair`, and Move for bridge games (refused today).
**Source todo:** `.planning/todos/pending/2026-11-07-implement-steam-verify-and-move-install.md`
**Requirements**: TBD
**Depends on:** Nothing (spikes 090, 091 validated the Steam-registered half)
**Plans:** 0 plans

Plans:
- [ ] TBD (run /gsd-plan-phase 101 to break down)
