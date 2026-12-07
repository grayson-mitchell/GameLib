---
status: diagnosed
trigger: "Phase 100 UAT test 9 (Sideloaded game): 'fail: left info panel has giant gamelib graphic (requiring scroll). Right Panel is empty (and very small)'"
created: 2026-11-22
updated: 2026-11-22
---

## Current Focus

hypothesis: CONFIRMED. StoreLogos renders the sideload store badge as a bare 1024x1024 <img class="store-icon">; the game page sizes `.store-icon` only for `> svg`, so the img renders at natural size inside `.gameMeta`, makes the left card scroll, and (via grid automatic minimum size) blows the `3fr 2fr` left column out so the right column collapses to ~0-106px.
test: headless Chrome harness using the REAL GamePage/GamePicture/LeftCard/InstallTab CSS files, with the sideload badge markup vs an svg badge vs an img constrained to 28px.
expecting: only the unconstrained img variant collapses the right column.
next_action: none (diagnose-only). Hand the root cause back to the caller.

reasoning_checkpoint (diagnose-only, not a fix gate):
  candidate_causes:
    - "code: StoreLogos default branch emits an <img> that no GamePage sizing rule matches (CONFIRMED)"
    - "code: sideload fallback art (gamelib_card.svg) in the art band is unconstrained (ELIMINATED: .gameArtBand is a fixed clamp() height and .gamePicture is position:absolute; the control run keeps a 1024px art image and lays out fine)"
    - "code: InstallTab returns null / empty for runner 'sideload' (ELIMINATED: SizeRow/VersionRow return null by design, but Location, Platforms, Integration rows and DangerZone still render; the panel is empty only because it is 0-106px wide)"
    - "data: persisted dev-server art URL in library.json (NOT causal: the art band falls back correctly; see Evidence 7)"
  and_gate: "no. One cause produces both symptoms: the badge sizes the left column, the left column starves the right."

## Symptoms

expected: A sideloaded game has no Verify and no Move; its Edit details opens the install modal; Uninstall… asks for confirmation. The page uses the normal 3fr/2fr card layout: left card with art, title, chips; right panel with tabs (Install, …) and Install tab rows.
actual: "fail: left info panel has giant gamelib graphic (requiring scroll).  Right Panel is empty (and very small)"
errors: None reported
reproduction: Open any sideloaded game's page in the installed /Applications/GameLib.app (built ~16:20 on 2026-11-22 from main, containing Phase 100).
started: Discovered during UAT, 2026-11-22 (100-HUMAN-UAT.md test 9). The defect itself predates Phase 100 (see Evidence 6).

## Eliminated

- hypothesis: The "giant gamelib graphic" is the fallback cover art (gamelib_card.svg) in the left art band.
  evidence: .gameArtBand is `height: clamp(140px, 28vh, 260px)` and its `.gamePicture` is `position:absolute; inset:0; overflow:hidden`, so cover art of any intrinsic size is cropped to the band. The harness control (svg badge, art band still using a 1024x1024 image) lays out normally: columns 619px / 413px, left scrollHeight == clientHeight.
  timestamp: 2026-11-22

- hypothesis: The right panel renders nothing / returns null for runner 'sideload'.
  evidence: InstallTab/index.tsx has no sideload early return. For an installed sideload: LocationRow (gameInfo.folder_name is set), PlatformSupport, IntegrationRows and DangerZone (gates.uninstall) all render; only SizeRow and VersionRow return null, by design (D-16). The panel looks empty because its grid column is 0-106px wide and `.extraInfo` is `overflow:hidden` with `padding: 3vh 3.5vw` (about 90px of horizontal padding alone).
  timestamp: 2026-11-22

## Evidence

- timestamp: 2026-11-22
  checked: ~/Library/Application Support/gamelib/sideload_apps/library.json
  found: Three sideloaded games, all `runner: "sideload"`, `is_installed: true`, `install.platform: "Mac"`. (1) "Test" (1MuSrZGJXRTFDF3j7n7TX7), Calculator.app, art_cover/art_square = a steamgriddb.com PNG. (2) "testApp" (1Yk3fumGALbbDFMJgsGvDe), Calendar.app, art_cover/art_square = "/src/frontend/assets/gamelib_card.svg". (3) "Test70" (8yjAnBGqGdbgwDZXjMcQtu), /Applications/Alchemy.app, same "/src/frontend/assets/gamelib_card.svg". None has art_logo or art_background.
  implication: Every sideloaded game goes through the same code path for the store badge (the badge is keyed on runner, not art), so all three are affected regardless of art. The art does not matter to the defect.

- timestamp: 2026-11-22
  checked: src/frontend/screens/Game/GamePage/components/LeftCard/StoreBadgeLink.tsx and src/frontend/components/UI/StoreLogos/index.tsx
  found: For a sideloaded game `!hasCapability(runner,'hasStoreCatalog')` is true, so StoreBadgeLink returns `<div className="store-icon"><StoreLogos runner="sideload" /></div>`. STORE_LOGOS has no `sideload` key, so StoreLogos returns `<img src={GameLibIcon} className="store-icon" alt="GameLib" />`. gamelib-icon.png is 1024 x 1024 (`file` output).
  implication: The left card contains a bare 1024x1024 <img> in the `.gameMeta` flex row, directly under the art band.

- timestamp: 2026-11-22
  checked: every CSS rule matching `.store-icon` under src/frontend
  found: GamePage/index.css:543 (`.gameMeta .store-icon { padding:0; & > svg { width:28px; height:28px } }`) and :738 (`.store-icon { & > svg { 46px } }`) size ONLY `svg` children. LeftCard/index.css `.storeBadgeLink svg` is also svg-only (and that branch is not used for sideload). GameCard/index.css:430 sizes `.gameCard .store-icon` itself to 35x35, which is why the Library tile for a sideloaded game looks fine. There is no `img` rule and no global `img { max-width }` (only `img.loading`/`img.loaded` opacity in App.css).
  implication: Nothing constrains the sideload badge on the game page. It renders at 1024 x 1024.

- timestamp: 2026-11-22
  checked: headless Chrome harness at scratchpad/harness/{store,sideload,sideload28}.html, loading the real GamePicture/index.css, GamePage/index.css, LeftCard/index.css, InstallTab/index.css (only design tokens and the .App/.content wrapper approximated), `--window-size` 1280x800 and 1500x900.
  found: |
    svg badge (control), 1280x800: grid 619px / 413px; main 619w, extra 413w at x=851; left scrollHeight 553 == clientHeight 553.
    sideload img badge, 1280x800: img measured 1024x1024; grid 1128px / 0px (container only 1080px wide); extra panel 0w at x=1360 (off-screen, viewport is 1280); extraInfo 92w (its own 3.5vw*2 padding is ~90px, so content width is ~2px); left scrollHeight 1438 vs clientHeight 553.
    sideload img badge, 1500x900: grid 1146px / 106px; extra panel 106w; left scrollHeight 1466 vs clientHeight 653.
    sideload img constrained to 28px (same markup, only width/height added): grid 619px / 413px, left scrollHeight == clientHeight. Identical to the control.
  implication: The 1024px badge alone reproduces both UAT symptoms, and constraining only that element restores the layout. It is the root cause, not the art.

- timestamp: 2026-11-22
  checked: mechanism for the right-panel collapse
  found: `.gameConfigContainer` is `grid-template-columns: 3fr 2fr`. An `fr` track's minimum is `auto`, i.e. the min-content contribution of its items. `.mainInfoWrapper` has `overflow: visible` (so `min-width: auto` is NOT zeroed), and the 1024px <img> inside it is a flex item with no max-width, so the left column's min-content is ~1024px+. When a flexible track's base size exceeds its fr share, the grid treats it as inflexible and gives the other track whatever is left (0-106px). `.extraInfoWrapper`/`.extraInfo` then clip it (`overflow:hidden`).
  implication: One oversized left-card element is enough to squeeze the right panel; this is a structural fragility of `3fr 2fr` (no `minmax(0, ...)`), triggered here by the img.

- timestamp: 2026-11-22
  checked: git history (a2b83da71, cd3210969^, 3cf2727d2) and the pre-Phase-100 GamePage markup
  found: a2b83da71 (2026-06-28, "use GameLib icon on login screen and remove heroic-icon.svg") changed StoreLogos' default branch from `<SideLoad className={className}/>` (an `?react` SVG component, which the `& > svg` rules DID size) to `<img src={GameLibIcon} className={className}/>` (a PNG the rules cannot match). The pre-Phase-100 GamePage (cd3210969^) had the same `<div className="store-icon"><StoreLogos runner={runner}/></div>` inside `.gameMeta` with the same svg-only CSS. Phase 100-03 (6d06f7b30) moved the markup into StoreBadgeLink and kept the plain badge for sideloaded games without adding an img rule.
  implication: The defect predates Phase 100; Phase 100 did not introduce or worsen it. UAT test 9 appears to be the first time a sideloaded game page was looked at since the 2026-06-28 swap. It is a latent bug the phase's own sideload acceptance check (D-16) exposed.

- timestamp: 2026-11-22
  checked: the persisted art URL "/src/frontend/assets/gamelib_card.svg" for testApp and Test70
  found: SideloadDialog/index.tsx:218-220 writes `art_cover: heroUrl || imageUrl || fallbackImage` where fallbackImage is `import ... from 'frontend/assets/gamelib_card.svg?url'`. Under the Vite dev server that is the dev path `/src/frontend/assets/gamelib_card.svg`; the Nov 14 library.json was written from a dev run. A production build serves hashed assets, so that path will not resolve. GamePicture handles it (CachedImage fallback chain reaches the hashed `fallbackImage`), so the art band is fine. GamePage's blurred `.backgroundImage` CachedImage has no `fallback` prop, so it just fails to load.
  implication: A separate, minor, non-layout issue (dev URL persisted as data). It is NOT part of UAT test 9's two symptoms and is not needed to fix them. Worth a todo, not part of this fix.

- timestamp: 2026-11-22
  checked: whether Test 9's behavioural expectations (no Verify/Move, Edit details opens the install modal, Uninstall… confirms) could be judged
  found: Gates hide Verify/Move for sideload by design (installActionGates isSideloaded; SizeRow/VersionRow null). But the operator could not exercise any of it because the right panel (Install tab and its DangerZone) was clipped to 0-106px.
  implication: Test 9's behavioural half is UNVERIFIED, not passed. It needs a re-run once the layout is fixed.

## Resolution

root_cause: StoreLogos (src/frontend/components/UI/StoreLogos/index.tsx) returns a bare `<img src={gamelib-icon.png} className="store-icon">` (1024x1024) for the sideload runner, and the game page's only badge sizing rules (GamePage/index.css:543 and :738) match `.store-icon > svg`, never an `<img>`. The icon renders at natural size in the left card's `.gameMeta` row. That (a) is the "giant gamelib graphic" and makes `.mainInfoScroll` scroll (scrollHeight 1438 vs 553), and (b) because the grid is `3fr 2fr` with the default `auto` track minimum and `.mainInfoWrapper` is `overflow: visible`, the 1024px content sets the left column's minimum to ~1024-1128px, starving the right column to 0-106px, where `.extraInfo` (overflow hidden, ~90px of horizontal padding) shows nothing. One cause, both symptoms. It predates Phase 100 (introduced by a2b83da71 on 2026-06-28).
fix: (not applied, diagnose-only)
verification: (not applicable) Root cause verified by A/B harness: svg badge OK; img badge reproduces both symptoms; the same img constrained to 28px restores the layout.
files_changed: []
