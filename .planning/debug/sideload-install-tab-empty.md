---
status: diagnosed
trigger: "Investigate issue: sideload-install-tab-empty. An installed sideloaded app should be removable from its game page. The Install tab is empty, with no Uninstall. (UAT gap G-92.2-7)"
created: 2026-12-18
updated: 2026-12-18
duplicate_of: sideload-game-page-layout-broken (G-100-9, diagnosed 2026-11-22, never fixed)
---

## Current Focus

hypothesis: CONFIRMED. The Install tab renders in full (Danger zone included) but its grid column is squeezed to 0-118px by the unsized 1024x1024 sideload store badge in the left card.
test: real GamePage component and real stylesheets, built with the repo's Vite into a scratchpad harness with a faked window.api, laid out by headless Chrome.
expecting: DangerZone present in the DOM, right panel near zero width; sizing the badge img alone restores it.
next_action: none (diagnose-only). Hand the root cause back to the caller.
bug_class: Bohrbug (deterministic for a given window width)

reasoning_checkpoint (diagnose-only, not a fix gate):
  hypothesis: "StoreLogos returns a bare 1024px <img> for sideload, no game-page rule sizes it, and the 3fr 2fr grid's auto track minimum lets it starve the right column"
  confirming_evidence:
    - "Harness at 1280x800: img 1024x1024, right wrapper 84px, .installTab content width 0, .dangerZone in DOM but clipped"
    - "Same build plus only `.gameMeta .store-icon > img {width:28px;height:28px}`: right wrapper 489px, Danger zone and Uninstall visible"
  falsification_test: "DangerZone absent from the DOM, or the panel still empty once the img is sized. Neither happened."
  fix_rationale: "(not applied)"
  blind_spots: "Harness is headless Chrome, not the signed build's WKWebView; the operator's window width on 2026-12-18 was not recorded."
  candidate_causes:
    - "code: unsized sideload badge img plus auto-minimum grid tracks (CONFIRMED)"
    - "code: a render gate drops the sections for runner 'sideload' (ELIMINATED)"
    - "data: stored entry not is_installed (ELIMINATED, UAT reads true)"
    - "environment: window width decides how much of the panel survives (CONTRIBUTING CONDITION)"
    - "config/process: the planned fix, 100-15-PLAN.md, was never executed (why it is still present)"
  and_gate: "yes, for the visible symptom: the code defect AND a window narrower than about 1900px (default is 1280x800). Only the code defect needs fixing."

## Symptoms
<!-- IMMUTABLE -->

expected: The game page's Install tab of an installed sideloaded app offers Uninstall (Danger zone).
actual: "the install panel is empty for sideloaded game, so no unistall button". Library card right-click Uninstall worked.
errors: None reported. The stored entry has is_installed true.
reproduction: Test 7, gap G-92.2-7, .planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md. Mac-platform sideloaded app, macOS.
started: UAT on signed build 0.15.6 (commit 6482115cf2).

## Eliminated

- hypothesis: InstallTab, DangerZone or installActionGates excludes runner 'sideload'.
  evidence: InstallTab/index.tsx has no sideload early return; gates.uninstall = conflicting(isInstalled) with no runner test. In the harness an installed Mac sideload entry renders Location, Platforms, Library & integration, Danger zone and "Uninstall…".
  timestamp: 2026-12-18

- hypothesis: The defect was fixed after 2026-11-22 and this is a different one.
  evidence: at 6482115cf2 and HEAD, GamePage/index.css still sizes only `.store-icon > svg`, the grid is still `3fr 2fr`, StoreLogos still returns the bare img. `git log --all -S'& > img'` on that CSS finds nothing. 100-15-PLAN.md has no SUMMARY and no commit.
  timestamp: 2026-12-18

## Evidence

- timestamp: 2026-12-18
  checked: InstallTab/index.tsx, DangerZone.tsx, installActionGates.ts, GamePage/index.tsx
  found: every gate admits an installed sideload title; DangerZone returns null only when !gates.uninstall.show.
  implication: the DOM is right; if the panel looks empty the fault is in layout.

- timestamp: 2026-12-18
  checked: .planning/debug/sideload-game-page-layout-broken.md and 100-HUMAN-UAT.md G-100-9
  found: same symptom already diagnosed ("Right Panel is empty (and very small)"), fix planned in 100-15-PLAN.md.
  implication: strong prior; re-tested against current code rather than assumed.

- timestamp: 2026-12-18
  checked: git diff 6482115cf2..HEAD -- src/frontend
  found: only DownloadManager, downloadsState and helpers/library changed. No GamePage or StoreLogos change.
  implication: HEAD and the UAT build behave the same here.

- timestamp: 2026-12-18
  checked: scratchpad harness (scratchpad/sideload-harness), headless Chrome, several window sizes (viewport is shorter than the window)
  found: |
    window 900x687:  img 1024x1024; right wrapper 0px; installTab 0px
    window 1280x800: img 1024x1024; right wrapper 84px; installTab 0px; dangerZone 26px wide at y=786, outside the 72..662 panel box, not scrollable to
    window 1440x900: right wrapper 231px; installTab 118px
    window 1920x1080: right wrapper 696px; installTab 560px (panel normal, giant icon remains on the left)
    window 2560x1440: right wrapper 850px; panel normal
    window 1280x800 with only the img sized to 28px: right wrapper 489px; installTab 397px; Danger zone and Uninstall visible
  implication: reproduces the report at the default window size; the badge img alone is sufficient to cause and to cure it. Screenshots broken-1280x800.png and sized-1280x800.png show the empty sliver and the restored panel.

- timestamp: 2026-12-18
  checked: gate log gamelib-launch-4-before-gog-signout.log, 21:12-21:16
  found: DuckDuckGo.app added 21:12:40 (app_name fwiHtXeqBuprep3Fw2ndF9), game page opened and app launched 21:13, uninstalled 21:15:37. No frontend error around the page.
  implication: consistent with a silent layout defect; no error path involved.

## Resolution

root_cause: StoreLogos (src/frontend/components/UI/StoreLogos/index.tsx) returns a bare `<img src={gamelib-icon.png} className="store-icon">` (1024x1024) for the sideload runner, and GamePage/index.css sizes only `.store-icon > svg`. The image renders at natural size in the left card, and because `.gameConfigContainer` is `grid-template-columns: 3fr 2fr` with the default auto track minimum, the left column grows to about 1138px and starves the right column. The Install tab and its Uninstall button are in the DOM but clipped. Same defect as G-100-9; its fix (100-15-PLAN.md) was never executed.
fix: (not applied, diagnose-only). Direction: execute or re-check 100-15-PLAN.md Task for G-100-9 (28px img rule under .gameMeta .store-icon, plus min-width 0 on both grid items).
verification: (not applicable) cause verified by A/B render of the real component and CSS.
files_changed: []

smallest_live_check: on a sideloaded game's page, look for an oversized GameLib icon filling the left card; or widen the window to 1920px or more and the Danger zone appears.
