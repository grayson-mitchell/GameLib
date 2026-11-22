---
status: diagnosed
trigger: "Phase 100 UAT gaps G-100-1 (test 1: 'pass, but i want tile to be at the top (rather than 3rd row)') and G-100-11b (test 11: 'clicked on switch and it throbed but did not move, then after 2-3 secs moved and toast appeared. you seem to think that is the best UX option?')"
created: 2026-11-22
updated: 2026-11-22
---

## Current Focus

hypothesis: CONFIRMED for both. These are design changes, not defects. Each gap's "root cause" is the code plus the decision that produces today's behaviour.
  G-100-1: GamePage/index.tsx renders art band, then .gameMeta, then .titleRow (h1 + heart), then LibraryRow. That order is the 008 A' / 010 / 012 sketch order, bound by D-01. No D-ID mentions title position.
  G-100-11b: each switch row's `checked` is backend-confirmed state only (hasShortcuts, addedToSteam, runsForMe store slice). The row's busy flag only pulses the track; nothing changes `aria-checked` until the invoke answers. The rule lives in D-01 (sketch 4), not in D-12.
test: read the render tree, CSS, drivers, tests and decision text (done, diagnose-only).
expecting: n/a
next_action: none (diagnose-only). Hand the change points back to the caller.

reasoning_checkpoint (diagnose-only, not a fix gate):
  candidate_causes:
    - "code: GamePage/index.tsx JSX order (art band, .gameMeta, .titleRow, LibraryRow) (CONFIRMED for G-100-1)"
    - "decision: D-01 binds the page to sketch 012's head order meta -> titleblock; 010/012 never considered title-first (CONFIRMED, this is the 'why')"
    - "code: three independent drivers each expose confirmed-only state to SwitchRow (CONFIRMED for G-100-11b)"
    - "decision: D-01/sketch 4 + 100-RESEARCH Pattern 3 + 100-01 must-have say 'state flips only on the backend's answer' (CONFIRMED; the operator's citation of D-12 is slightly off, D-12 is only the failure shape)"
    - "data/environment: macOS shortcut add/remove takes ~2-3 s (icon/.app generation, Desktop TCC prompt on remove, then a toast) (CONTRIBUTING, not a cause: it only makes the wait visible)"
  and_gate: "G-100-11b: yes, three separate state owners must each change (shortcuts local state, useSteamShortcut local state, RunsForMeToggle store slice); there is no single shared place. G-100-1: no, one JSX reorder plus the gates that pin it."

## Symptoms

expected: (G-100-1) title row first in the left card. (G-100-11b) optimistic switch with revert on failure.
actual: (G-100-1) "pass, but i want tile to be at the top (rather than 3rd row)" ("tile" = title). (G-100-11b) "clicked on switch and it throbed but did not move, then after 2-3 secs moved and toast appeared." Operator approved optimistic-with-revert on 2026-11-22.
errors: None
reproduction: 100-HUMAN-UAT.md tests 1 and 11.
started: Discovered during UAT, 2026-11-22.

## Eliminated

- hypothesis: The switch not moving is a bug (a missed state update or a stuck busy flag).
  evidence: It is the designed behaviour. SwitchRow shows `aria-checked={checked}` and the drivers deliberately pass confirmed state only. The busy pulse starts at once (`setBusy(true)`, shortcutsToggle.ts:54), which is exactly "throbbed but did not move".
  timestamp: 2026-11-22

- hypothesis: D-12 itself contains the wait-for-the-backend rule.
  evidence: D-12 (100-CONTEXT.md:79-81) only says failures show inline (red text plus Retry). The wait-then-flip rule is in D-01 (100-CONTEXT.md:35-40, "state flips only on the backend's answer"), sketch skill game-page.md section 4 (lines 107-108), 100-RESEARCH.md Pattern 3 (line 180), 100-01-PLAN.md must-have (line 40), and 100-HUMAN-UAT.md item 11 `expected:` ("flip only after the backend answers"). D-18 only limits which failures the renderer can observe.
  timestamp: 2026-11-22

## Evidence

- timestamp: 2026-11-22
  checked: src/frontend/screens/Game/GamePage/index.tsx lines 537-592 (left card render)
  found: |
    Inside .mainInfoScroll (flex column, the only scroller in the card), top to bottom:
      1. .gameArtBand (line 540): GamePicture (cover art, plus the art_logo overlay), Back link, MacArchBadge, EditDetailsButton. These last three are position:absolute overlays.
      2. .mainInfoBody (line 556): margin-top -18px so it overlaps the art band's faded bottom edge.
         a. .gameMeta (line 557): StoreBadgeLink, Developer, ReleaseDate, Genres chips, EngineBadge. A flex-wrap row, so it can itself wrap to 2 lines.
         b. .titleRow (line 577): h1 (style opacity 0 when art_logo is set, so it keeps layout and the accessibility tree) + FavouriteHeart (always visible).
         c. LibraryRow (line 583): category chips, + Category, Hide.
         d. .gameNotices (line 584): HiddenNotice, EngineNotices, wikiLink (display:none when empty).
         e. Description (line 590).
    The title is the third visual row: art band, meta, title. If the operator counts the wrapped meta lines instead of the band, "3rd" is also true (meta line 1, meta line 2, title).
  implication: "Third row" is consistent with the operator counting the art band, so the literal target is "above the art band" (option A below). It is also consistent with counting wrapped meta lines, where "first in the text body" (option B) satisfies it. The planner must confirm which.

- timestamp: 2026-11-22
  checked: where the order was decided
  found: |
    - 261114-1fi (008 A') shipped "art band, .gameMeta, title, .gameNotices, Description" (261114-1fi-SUMMARY.md:67) and game-page.md section 1 line 13-14 records it ("art band -> meta -> title -> notices -> About").
    - Phase 100 plan 02 (commit fd80593c1) only wrapped the existing h1 in .titleRow and added the heart; it did not reorder (diff shows the h1 stayed after .gameMeta).
    - game-page.md section 3 (010 A): "Heart right after the h1", "Category chips under the title", Hide at row end; HTML structure (lines 187-194) is `.meta` then `.titlerow` then `.libgroup`. Sketch 012 index.html line 456: `artBand() + <div class="head">meta() + titleBlock()</div>`, titleBlock = titlerow + libgroup.
    - D-01 (100-CONTEXT.md:35-40) binds the page to that reference. No D-ID or UAT item mentions title position; UAT item 1 only checked heart colour, title-row alignment with and without an art logo, chips, and link readability.
  implication: The order is inherited design (008/010/012 via D-01), not a Phase 100 choice. The change is a new operator decision that supersedes sketch order; the sketch reference (game-page.md lines 13-14 and 186-194) will disagree with the code afterwards and should be amended.

- timestamp: 2026-11-22
  checked: CSS governing the rows (GamePage/index.css, LeftCard/index.css, GamePicture/index.css)
  found: |
    - .mainInfoScroll (index.css:483): flex column, overflow-y:auto, border-radius 9px 9px 0 0.
    - .gameArtBand (index.css:493): position:relative; height clamp(140px, 28vh, 260px); .gamePicture is absolute inset:0 with a bottom gradient to --body-background; .gameLogo is capped at max-height 80%, max-width 50%, absolutely centred at top:45% (GamePicture/index.css).
    - .mainInfoBody (index.css:528): position:relative; z-index:1; margin-top:-18px; padding: 0 min(4vw, 70px) var(--space-md). The horizontal padding lives here, not on the rows.
    - .gameMeta (index.css:537): flex-wrap row, gap xs/sm.
    - h1 style (index.css:233) is nested under `.mainInfoWrapper .mainInfo`, so it applies anywhere inside .mainInfo, including above the art band. font-size 34px, line-height 39px, padding xs 0, margin-bottom 0.
    - .titleRow (LeftCard/index.css:4-11): flex, align-items center, gap xs, margin-bottom 0.8rem (moved off the h1 in plan 100-02 so the heart centres on the text).
    - --leftcard-warning-text is declared on .mainInfoBody (LeftCard/index.css) for the Hide toggle; themeTokens.test.ts:3390-3397 pins that single declaration. LibraryRow must therefore stay inside .mainInfoBody.
  implication: |
    Option A (title above the art band, as the first child of .mainInfoScroll) needs its own horizontal padding (min(4vw,70px)) because the padding is on .mainInfoBody, and with an art_logo it leaves an invisible h1 plus a lone heart above the art (the logo already acts as the visual title inside the band).
    Option B (title first inside .mainInfoBody, then meta, then LibraryRow) is a pure JSX reorder: the -18px overlap and padding are unchanged, the title sits on the faded bottom of the art, and the art_logo case behaves as today minus the row above it.

- timestamp: 2026-11-22
  checked: tests that pin the left-card order
  found: |
    - GamePage/__tests__/gamePageActionDock.test.ts:144-156 "L6: the body reads meta, title, library row, notices, description" asserts source order mainInfoBody < gameMeta < <h1 < <FavouriteHeart < <LibraryRow < <EngineNotices < {wikiLink} < <Description < actionDock. This one MUST change.
    - gamePageActionDock.test.ts:135-142 "Back sits on the art band above the body" asserts gameArtBand < backButton < mainInfoBody. It breaks only if the title row is inserted between them; option A puts titleRow before gameArtBand so these needles stay ordered, but any new needle ('className="titleRow"') must be added.
    - leftCardSource.test.ts has no order assertions (only the .gameArtBand:hover .editDetailsButton CSS string at line 200).
    - themeTokens.test.ts:3395 needs `.mainInfoBody {` declared exactly once (unaffected unless LibraryRow leaves the body).
  implication: One test (L6 body order) needs rewriting for either option. Nothing else pins title position.

- timestamp: 2026-11-22
  checked: src/frontend/screens/Game/GamePage/components/InstallTab/SwitchRow.tsx
  found: |
    SwitchRow is a dumb, hook-free component. `checked` is rendered straight to `aria-checked` (line 104); CSS `.switchRow[aria-checked='true']` moves the knob/track (InstallTab/index.css:71-78, knob has transition: transform 0.2s). `busy` adds class is-busy (line 102) and aria-busy; the track pulses via `.switchRow.is-busy .switchRow__track { animation: installTabPulse 1.2s infinite }` (index.css:80-92, off under prefers-reduced-motion at 94-98). The "Adding…/Removing…" aside renders only when `busy && busyLabel` (lines 117-119). While `busy || disabled` the row ignores clicks and Space/Enter (lines 86-91). A `failure` prop renders RowFailure (red --install-danger-text text plus a Retry button, lines 35-61 and 127).
  implication: The pending style (pulse + aside), the failure text (red + Retry) and the click guard already exist in SwitchRow and CSS. The component needs almost no change; the missing piece is that no driver ever passes a `checked` that is ahead of the backend.

- timestamp: 2026-11-22
  checked: the three drivers that feed SwitchRow.checked (IntegrationRows.tsx, useSteamShortcut.ts, RunsForMeToggle.tsx)
  found: |
    1. Applications / Desktop shortcuts (IntegrationRows.tsx:38-40, 66-74, 165-190):
       `checked={hasShortcuts}` (line 173). hasShortcuts is useState, seeded by a mount probe `window.api.shortcutsExists` (lines 48-62). `handleShortcuts` calls `toggleShortcuts({hasShortcuts, ..., setHasShortcuts, setBusy: setShortcutsBusy, setFailed: setShortcutsFailed})`.
       toggleShortcuts (actions/shortcutsToggle.ts:49-100): setBusy(true) at line 54, then `await window.api.removeShortcut | addShortcut`, then `setHasShortcuts(result === true)` at line 63, then `setFailed?.(hasShortcuts ? result === true : result !== true)` at line 66; catch -> logs + setFailed(true), state untouched; `finally { setBusy(false) }` (lines 97-98). So `checked` changes only after the ~2-3 s invoke answers.
       Busy label (IntegrationRows.tsx:103-105): `hasShortcuts ? 'Removing…' : 'Adding…'`, derived from the CURRENT (pre-toggle) value. Failure shown when `shortcutsFailed && !shortcutsBusy` (line 177).
    2. Show in Steam (actions/useSteamShortcut.ts):
       `addedToSteam` useState (line 22), seeded by `isAddedToSteam` probe (lines 26-40). handleAddToSteam (lines 44-77): setSteamFailed(false); setSteamRefresh(true); `await removeFromSteam(...).then(() => setAddedToSteam(false))` or `await addToSteam(...).then(added => { setAddedToSteam(added); if (!added) {report; setSteamFailed(true)} })`; catch -> report + setSteamFailed(true); `finally { setSteamRefresh(false) }`. IntegrationRows passes `checked={addedToSteam}`, `busy={steamRefresh}`, `busyLabel` derived from `addedToSteam ? 'Removing…' : 'Adding…'` (lines 107-121).
    3. Runs for me (components/RunsForMeToggle.tsx):
       `checked = isRunsForMeOn(runsForMe[runsForMeKey(appName, runner)])` read from the libraryState store slice (lines 29-41), not local state. Toggle uses `useRowAction('setRunsForMe', appName)` (line 28): `row.run(async () => { const map = await window.api.setRunsForMe({appName, runner, on: !checked}); useLibraryState.getState().setRunsForMe(map) })` (lines 43-50). `busy={row.phase === 'busy'}` and failure when `row.phase === 'failed'`. NOTE: no `busyLabel` is passed, so Runs for me shows the pulse but NO "Adding…/Removing…" aside today, although UAT item 11 and the gap truth expect one. The `runsForMeChanged` push can also write the slice while the invoke is in flight.
  implication: "checked is backend-confirmed state" is true in all three, owned in three different places (two local useState, one global store slice). Each needs its own optimistic overlay; there is no shared primitive. useRowAction/rowAction.ts (phases idle/busy/failed, reducer lines 20-44, runRowAction lines 128-163) holds only phase, not a target value.

- timestamp: 2026-11-22
  checked: backend answers (src/backend/sidecar/shortcutsFlowRegistration.ts) and the decision's origin
  found: |
    - addShortcut / removeShortcut (invoke-kind since quick 261012-ca6) never reject on a write failure: they catch, fire an error notify(), and return `shortcutsExistOnDisk` (disk truth). On success they fire the success toast (the OS toast the operator saw) and return the disk state. A rejection reaches the renderer only for a broken transport or the shell's 60 s invoke bound. So a real failure arrives as an answer that CONTRADICTS the request (add -> false, remove -> true), which toggleShortcuts already maps to setFailed(true).
    - addToSteam returns boolean `added`; removeFromSteam returns void and rejects on failure (e.g. unset GAMELIB_SHELL_EXE, corrupt shortcuts.vdf).
    - The wait-then-flip rule's origin is todo 2026-10-12-gamesubmenu-shows-remove-shortcuts-before-the-write-is-known: the old menu flipped the label on a SEND-kind call with no reply and nothing ever corrected it, so a failed add left "Remove shortcuts" showing and a second click ran remove on shortcuts that were never written. The defect was "flip with no way back", not "flip early". Sketch 011 mimicked this: toggle() flipped S[k] only inside the setTimeout (index.html:388-399), except runsForMe which flipped instantly (line 390).
  implication: Optimistic-with-revert is safe here because both channels now return disk truth. The design must keep (a) the confirmed value set from the answer (`result === true`), (b) the revert on rejection or contradiction, (c) the click guard while busy (SwitchRow already has it), and (d) the `finally` that always clears busy (pinned by longRunningCallSiteGuard.test.ts:46).

- timestamp: 2026-11-22
  checked: tests and docs that pin the current wait-then-flip behaviour
  found: |
    Tests that will need to change or be extended:
    - GamePage/actions/__tests__/shortcutsToggle.test.ts: header (lines 1-9) states "sets the state from the sidecar's answer"; 'a rejecting %s leaves the state unchanged ... expect(setHasShortcuts).not.toHaveBeenCalled()' (lines ~110-125); 'busy: setBusy(true) precedes the api call and setBusy(false) is last' (lines ~127-141); the setFailed describe (lines ~143-215); and the source gate (lines ~217-240) which pins `busy={shortcutsBusy}` in IntegrationRows and that handleShortcuts never calls setHasShortcuts. If the optimistic overlay is a new callback/option (e.g. setPending), these still hold for setHasShortcuts but need new cases: overlay set at start (before the invoke), cleared in finally, and reverted on rejection and on a contradicting answer.
    - GamePage/actions/__tests__/longRunningCallSiteGuard.test.ts:46 pins `finally` containing `setSteamRefresh(false)` in handleAddToSteam. Keep a finally that clears the pending state.
    - InstallTab/__tests__/installTabSource.test.ts:255-281: 'Show in Steam ...' and 'Runs for me is a SwitchRow that sets state only from the backend map' (title and assertions: `window.api.setRunsForMe(`, `.setRunsForMe(` x2, `getState().setRunsForMe(map)`). The assertions stay true if the confirmed value still comes from the map, but the test title text and any new overlay need a matching gate.
    - InstallTab/__tests__/SwitchRow.test.tsx: all cases stay valid (SwitchRow itself does not change), including 'busy: ignores click and Space'. Add a case only if SwitchRow gains a prop.
    - actions/__tests__/rowAction.test.ts: reducer cases stay valid unless rowAction gains a target value.
    Docs and comments that state the old rule and must be rewritten: IntegrationRows.tsx:24 ("flips from the backend's answer alone"), useSteamShortcut.ts:9, RunsForMeToggle.tsx:20, shortcutsToggle.ts:43, SwitchRow.tsx header, game-page.md section 4 lines 107-108 ("The state flips only on the backend's answer (same rule as shortcutsToggle.ts)") and the 011 sketch behaviour, 100-RESEARCH.md Pattern 3, 100-01-PLAN.md truth line 40 (historical, leave), and 100-HUMAN-UAT.md item 11 `expected:` ("flip only after the backend answers"; edit it per the UAT-item shape rule in CLAUDE.md: `### 11.` at column 0, `expected:` inline, `result:` opens with a status word).
  implication: The behavioural pins are all in shortcutsToggle.test.ts and installTabSource.test.ts; no component-render test exists (the Frontend jest project has no jsdom), so the new optimistic behaviour will be proven by pure-function cases on toggleShortcuts plus source gates, as today.

- timestamp: 2026-11-22
  checked: contrast and style specs that a "pending style" could touch
  found: themeTokens.test.ts:3253-3256 resolves TRACK, KNOB, TRACK_ON, KNOB_ON from `.switchRow__track` rules and 3296/3372-3375 pins `.rowFailure { color: var(--install-danger-text) }` at >= 4.5:1 in all 10 themes. The existing pending look is opacity 1 <-> 0.45 on the track (no new colour), so it needs no new spec. A pending look that adds a new colour declaration (hollow or dashed track) would need a spec added there.
  implication: Reuse the existing pulse as the pending style to avoid a new theme-contrast spec; the red failure text already has its spec.

- timestamp: 2026-11-22
  checked: interplay with other open gaps
  found: |
    - G-100-11 (macOS Desktop-folder TCC prompt on shortcut remove) sits on the same removeShortcut call. While the user answers that prompt the invoke is pending (up to the 60 s bound), so under the optimistic design the row shows "Removing…" with the knob already off for as long as the dialog is open. That is a better look than today's non-moving throb, but a denied prompt arrives as a contradicting answer (remove -> shortcut still exists) and snaps back with the red text.
    - G-100-9 (sideload layout, .planning/debug/sideload-game-page-layout-broken.md) is in the same .gameMeta row (StoreBadgeLink / .store-icon img sizing). A title reorder touches the JSX just above/below that row; do both edits in one plan or sequence them to avoid conflicting hunks in GamePage/index.tsx and GamePage/index.css.
    - Auto-sync saves (IntegrationRows.tsx:145-163) is already instant: useSetting writes local settings state synchronously and sends fire-and-forget (useSettingsContext.ts:183-190). It is the existing precedent for "moves at once" and is out of the gap's three rows.
  implication: Note for sequencing only.

## Resolution

root_cause: |
  G-100-1 (design change). Today's order is: .gameArtBand, then inside .mainInfoBody: .gameMeta, .titleRow (h1 + FavouriteHeart), LibraryRow, .gameNotices, Description (src/frontend/screens/Game/GamePage/index.tsx:540-591). It comes from the 008 A' layout (261114-1fi) and sketches 010/012, which D-01 makes the binding design contract (sketch head = meta then titleblock). Plan 100-02 added the heart inside the existing title position and never reordered. No Phase 100 decision, plan or UAT item specifies title position, so there is nothing to "undo": this is a new operator decision that supersedes the sketch order. It is pinned by exactly one test (gamePageActionDock.test.ts:144-156) and described in the sketch reference.

  G-100-11b (design change, amends D-01 section 4, not D-12). Every switch row's `checked` is backend-confirmed state: hasShortcuts (IntegrationRows.tsx useState, set at actions/shortcutsToggle.ts:63 from the invoke answer), addedToSteam (actions/useSteamShortcut.ts:22, set at lines 51/54 after the invoke) and the runsForMe libraryState slice (RunsForMeToggle.tsx:41, written after the invoke at line 49). Busy only drives the pulse (`.is-busy .switchRow__track`) and the aside; the knob cannot move until the 2-3 s invoke answers, which is what the operator saw. The rule is written in D-01 (100-CONTEXT.md:35-40) via sketch 4 (game-page.md:107-108), 100-RESEARCH.md Pattern 3 and 100-01-PLAN.md line 40; it descends from the 2026-10-12 todo about a menu that flipped with no way back. D-12 only governs the failure shape (red text + Retry), which already exists and is what the new design reuses for the snap-back.

fix: (not applied, diagnose-only)

verification: (not applicable)

files_changed: []

## Change points for the planner

### G-100-1

Open question to settle first (one question to the operator): "top" means (A) above the art band, the first element of the card, or (B) the first row of the text area, directly under the art band (art band, title, meta, library row). "Third row" fits A if the band counts as row 1; it fits B if the operator counted wrapped meta lines. Recommendation: ask; if no answer is possible, B is the safe, low-risk reading and keeps Back/pencil/logo composition intact; A is the literal reading.

Also settle: does LibraryRow (chips, + Category, Hide) travel with the title (sketch 012 treats titlerow + libgroup as one titleBlock) or stay after the meta row? Operator only named the title row. Recommendation: title row stays glued to LibraryRow (the heart and chips are one library cluster), meta follows.

Files and edits:
1. src/frontend/screens/Game/GamePage/index.tsx lines 540-591: move the `<div className="titleRow">...</div>` block (h1 + FavouriteHeart). B: first child of `.mainInfoBody`, before `.gameMeta` (and move `<LibraryRow>` with it, if chosen). A: first child of `.mainInfoScroll`, before `.gameArtBand`.
2. CSS:
   - B: nothing structural. `.mainInfoBody` keeps margin-top -18px and the padding. `.titleRow` margin-bottom 0.8rem now separates title from meta; check the gap meta -> LibraryRow (`.libraryRow` has margin-top var(--space-2xs) assuming it directly follows the title row).
   - A: the title row needs its own horizontal padding equal to `min(4vw, 70px)` (it is outside `.mainInfoBody`), and `.mainInfoBody`'s -18px overlap still applies to the art band. h1 rule stays valid (nested under `.mainInfoWrapper .mainInfo`).
3. art_logo case (the thing UAT item 1 checked): the h1 is `opacity: 0` (kept for layout and the accessibility tree) while the heart is always visible; the logo is drawn centred in the art band (GamePicture/index.css, top 45%). Today that yields an empty-looking title line with a heart floating to the right of invisible text. Under A this becomes an empty strip with a lone heart above the art, which will look worse; the plan must define the logo case explicitly (for example, visually-hidden h1 and heart left-aligned, or the heart overlaid on the art band). Under B the logo case is unchanged apart from losing the meta row above it.
4. Tests: rewrite gamePageActionDock.test.ts "L6: the body reads meta, title, library row, ..." (lines 144-156) to the new order (and add 'className="titleRow"' to the needles for A, before 'className="gameArtBand"'). Leave "L6: Back sits on the art band above the body" (135-142) as is. `.mainInfoBody` must still declare `--leftcard-warning-text` once (themeTokens.test.ts:3395) and LibraryRow must stay inside it.
5. Docs: amend sketch skill game-page.md section 1 lines 13-14 ("art band -> meta -> title -> notices -> About") and the HTML structure lines 186-194; add a gap-closure decision note (new D-ID in the gap plan) recording that the operator's order supersedes 008/010/012 order under D-01. 100-HUMAN-UAT.md item 1 `expected:` can add "title row first" (keep the UAT-item shape: `### 1.` at column 0, inline `expected:`, `result:` opens with a bare status word).
6. Focus order: the heart button moves earlier in DOM/Tab/gamepad order (Back, pencil, then heart under B; heart before Back under A). Confirm the gamepad focus collector does not depend on a fixed first-focus target for this page.

### G-100-11b

Goal: switch moves at click time, pulses with Adding…/Removing…, settles on the backend answer, snaps back with red text and Retry on failure. SwitchRow and CSS already supply the pulse, aside, click guard and failure text. The work is in the three drivers, which each need an optimistic overlay whose source of truth stays the backend answer.

1. Shortcuts: add an overlay (for example `shortcutsPending: boolean | null` useState in IntegrationRows.tsx, or a `setPending?: (target: boolean | null) => void` option on toggleShortcuts parallel to `setFailed`). Set it to `!hasShortcuts` before the await (right after `setBusy(true)`, actions/shortcutsToggle.ts:54), clear it in the existing `finally` (lines 97-98). Render `checked={shortcutsPending ?? hasShortcuts}` (IntegrationRows.tsx:173). Because the confirmed `setHasShortcuts(result === true)` (line 63) runs before the finally, a success lands on the confirmed value with no flicker, and a rejection or contradicting answer reverts automatically to the unchanged `hasShortcuts` while `setFailed(true)` shows the red text with Retry. Keep `busyLabel` derived from the confirmed value (`hasShortcuts`, line 103), NOT from the overlay, or the label inverts ("Adding…" while turning off).
2. Show in Steam: same overlay in useSteamShortcut.ts (target set at line 45-46, cleared in the existing finally at line 76); return a derived `checked` (or the overlay) and have IntegrationRows pass it at line 119; keep `steamBusyLabel` (lines 107-109) derived from the confirmed `addedToSteam`. Keep the `finally` clearing the pending state (longRunningCallSiteGuard.test.ts:46 pins `setSteamRefresh(false)` inside it). Failure paths already exist: `added === false` and rejection both setSteamFailed(true).
3. Runs for me: `checked` comes from the global slice, so the overlay must be local to RunsForMeToggle: `checked = row.phase === 'busy' ? target : confirmed`, where target is captured at click (`!confirmed`) in a ref or useState. Do not derive the target from the slice during the invoke because the `runsForMeChanged` push can write it mid-flight. Also pass a `busyLabel` (none today, so no Adding…/Removing… aside shows; the existing keys are gamepage.installTab.switch.adding and .removing in public/locales/en/gamelib.json:333-334; "Adding…/Removing…" reads oddly for a flag, so a "Turning on…/Turning off…" pair may be preferred, which needs new gamelib keys and `pnpm i18n`).
4. SwitchRow.tsx: no functional change needed. Optional: update the header comment (lines 63-72) to say `checked` may be an optimistic target while `busy`. `aria-checked` should follow the optimistic target; `aria-busy` already marks pending.
5. Shared primitive option: all three need the same "target while busy, confirmed otherwise" rule. A tiny pure helper (for example `optimisticChecked(confirmed, busy, target)`) testable without React keeps this honest in a jsdom-less jest project; otherwise leave inline.
6. Tests to update/add: see the Evidence entry above (shortcutsToggle.test.ts rejection/busy/source-gate cases, installTabSource.test.ts 255-281 titles and gates, longRunningCallSiteGuard keep). Add pure cases: pending target is set before the invoke, cleared in finally, confirmed value still equals `result === true`, rejection and contradicting answers revert and set failed, and no double-submit while busy.
7. Docs/UAT: rewrite the comments listed in the Evidence entry; amend sketch game-page.md section 4 lines 107-108; record the amendment as "amends D-01 section 4 / Pattern 3 (state flips on the backend's answer) to optimistic-with-revert; D-12 failure shape unchanged", correcting the gap text that cites D-12. Rewrite 100-HUMAN-UAT.md item 11 `expected:` ("flip only after the backend answers" becomes "move at once, pulse with Adding…/Removing… while pending, settle on the answer, snap back with red text and Retry on failure"; keep the item shape: `### 11.` heading at column 0, inline `expected:`, `result:` opens with a status word; clear stale result text only when the operator re-runs it).
8. Risks to cover in the plan: (a) rapid re-click is already blocked while busy (SwitchRow inert); (b) a 60 s invoke timeout is a rejection, so the knob stays optimistic for up to 60 s, then snaps back even though the sidecar may still complete (shortcutsToggle's header notes the sidecar still toasts and the remount probe corrects drift); consider treating isInvokeTimeout like the CR-02 "still running" case or accept the revert; (c) G-100-11's macOS Desktop prompt will keep the row pending for as long as the dialog is open.
