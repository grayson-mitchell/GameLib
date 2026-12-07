---
status: diagnosed
trigger: "nord-light-category-popover-unreadable: In the nord light theme the game page's + Category popover has readable text: not black text on a dark grey surface (UAT 100 test 12, gap G-100-12)"
created: 2026-11-22T00:00:00Z
updated: 2026-11-22T00:00:00Z
---

## Current Focus

hypothesis: CONFIRMED. `.categoryPopover` (LeftCard/index.css:111-121) paints `background: var(--navbar-background)` and `color: var(--text-default)`. These two tokens are from different surface families. `--navbar-background` is the nav-chrome surface (ThemeEditor label "Sidebar and tab bar") and stays DARK in nord-light (#4c566a); `--text-default` is the BODY text token and is DARK in nord-light (#20242c), because nord-light's body is light (#eceff4). Result: near-black on slate = 2.11:1. In the nine dark themes both tokens are dark/light as a matched pair so the defect is invisible.
test: Headless Chrome render of the verbatim LeftCard CSS against the real nord-light token values (scratchpad repro), plus a contrast census over all 10 built-in themes from builtinTokens.generated.json.
expecting: dark slate surface + near-black text in nord-light only; swapping the surface to --modal-background reads fine in all 10.
next_action: none (goal: find_root_cause_only). Hand back to caller for a fix plan.

reasoning (RCA branching, categories):
  - code (CSS pairing): `.categoryPopover` pairs a navbar-family surface with a body-family text token (CONFIRMED, the cause)
  - config/theme-token: nord-light is the only built-in light theme and deliberately keeps its navbar dark (#4c566a) with light navbar text (--navbar-inactive #ffffff); its body text token is dark. Every consumer of --navbar-background that also uses --text-default is exposed (same cause family, not a separate cause)
  - MUI Popover/Paper defaults overriding: ELIMINATED. The Paper is themed correctly (--background / --input-background, both light in nord-light) and is covered by the inner div; it is not the dark surface.
  - environment/data (stale build, wrong theme class, portal not inheriting body vars): ELIMINATED. Operator's colours match the computed values exactly; MUI Popover portals into document.body so `body.nord-light` custom properties inherit.
  and_gate: no. A single condition is sufficient: the inner div's own background/colour pair is itself 2.11:1 in nord-light. (A second, independent facet is that the hint text and the input border on the same surface also fail, but they are the same wrong surface, not another cause.)

## Symptoms

expected: The left card's "+ Category" popover (category checklist, "New category…" input, "That category already exists" message) is legible in every theme, including the light themes.
actual: "pass, note nord light that dialog is dark grey with black test, so faily unreadable" — operator confirmed "that dialog" means the + Category popover on the game page.
errors: None reported
reproduction: Test 12 in UAT; switch theme to nord light, open a game page, click + Category in the left card.
started: Discovered during UAT, 2026-11-22. The operator ran the installed /Applications/GameLib.app (built ~16:20 today from main, containing Phase 100). Defect has been present since commit 6de001922 (plan 100-02, 2026-11-21).

## Eliminated

- hypothesis: MUI Popover / Paper defaults override the popover surface
  evidence: muiTheme.ts:69-76 themes MuiPaper to `background-color: var(--background)` + `color: var(--text-default)`; SelectField/index.css:47 adds `.MuiPopover-root .MuiPaper-root { color: var(--text-secondary); background-color: var(--input-background) }`. In nord-light these are #eceff4 / #d8dee9, both light. The dark surface is the inner `<div className="categoryPopover">` painted on top of the Paper, not the Paper.
  timestamp: 2026-11-22

- hypothesis: nord-light's --text-default is wrong
  evidence: body.nord-light sets `--text-default: var(--text-title)` = #20242c, correct for its light body (13.49:1 on --modal-background, 11.51:1 on --input-background). The text is right; the surface chosen for it is wrong.
  timestamp: 2026-11-22

- hypothesis: more than one light theme is affected
  evidence: the 10 built-in themes (builtinTokens.generated.json) include exactly one light theme, nord-light. The other nine have `--text-default` light on a dark `--navbar-background` (9.15:1 to 15.73:1). A user-made light custom theme that keeps a dark --navbar-background would be exposed the same way, but there is no such built-in.
  timestamp: 2026-11-22

## Evidence

- timestamp: 2026-11-22
  checked: src/frontend/screens/Game/GamePage/components/LeftCard/CategoryPopover.tsx and LeftCard/index.css:111-145
  found: Component is an MUI `Popover` wrapping `<div className="categoryPopover">`. CSS: `.categoryPopover { background: var(--navbar-background); color: var(--text-default); }`, `.categoryPopover__new { border: 1px solid var(--border-color); background: transparent; color: var(--text-default); }`, `.categoryHint { color: var(--text-secondary); }`. Checklist labels (`.categoryOption > span`) inherit colour from `.categoryPopover`. No nord-light override of any `.category*` class exists in themes.scss or anywhere else (grep over src).
  implication: One surface token and two text tokens govern the whole popover; every foreground sits on `--navbar-background`.

- timestamp: 2026-11-22
  checked: src/frontend/themes.scss body.nord-light (lines 429-585) and builtinTokens.generated.json
  found: nord-light: `--navbar-background: #4c566a` (line 468), `--text-default: var(--text-title)` = #20242c, `--text-secondary: #393b41`, `--body-background`/`--modal-background` = #eceff4, `--input-background: #d8dee9`, `--navbar-inactive: #ffffff`.
  implication: nord-light is a light body with a DARK nav chrome. #20242c on #4c566a is near-black on slate.

- timestamp: 2026-11-22
  checked: contrast census of all 10 built-in themes (WCAG 2.x relative luminance) over the current pairs
  found: on --navbar-background, --text-default / --text-secondary / --border-color(gray): midnightMirage 14.56/13.23/4.36; cyberSpaceOasis 13.26/7.56/4.11; high-contrast 15.32/8.74/4.74; dracula 9.15/4.27/2.32; marine 9.51/5.43/2.95; zombie 10.48/5.98/3.25; NORD-LIGHT 2.11/1.52/1.87; nord-dark 10.56/12.49/3.16; gruvbox_dark 10.74/6.12/3.32; sweet 15.73/6.64/4.80.
  implication: nord-light fails text everywhere (2.11:1 labels and typed text, 1.52:1 hint, 1.87:1 input outline vs the 4.5:1 text and 3:1 non-text floors). Secondary findings in dark themes: the hint is 4.27:1 in dracula (just under 4.5), and the input outline is under 3:1 in dracula 2.32 and marine 2.95.

- timestamp: 2026-11-22
  checked: Headless Chrome render of the verbatim LeftCard declarations with the real nord-light tokens (/private/tmp/claude-501/-Users-graysonmitchell-Projects-GameLib/641fa9ef-58ea-47c0-8f90-912cdb70855f/scratchpad/repro/repro.html, repro.png)
  found: computed style of the current rule: background rgb(76, 86, 106), label colour rgb(32, 36, 44), hint rgb(57, 59, 65), input border rgb(128, 128, 128). Screenshot shows a dark slate panel with near-black labels, matching the operator's "dark grey with black text". Same markup with only the surface swapped to `var(--modal-background)` (rgb(236, 239, 244)) is clearly legible.
  implication: Reproduces the operator's report exactly and shows the surface token alone is the fault.

- timestamp: 2026-11-22
  checked: contrast of candidate fixes across all 10 themes
  found: on --modal-background, --text-default / --text-secondary: 14.56/13.23, 14.51/8.27, 15.32/8.74, 14.26/6.65, 14.51/8.27, 13.54/7.72, nord-light 13.49/9.71, 14.42/17.07, 12.06/6.88, 16.82/7.11 -- every theme >= 6.65:1 (text-secondary, lowest dracula), so >= 4.5:1 everywhere. The existing `border-modal` contrast floor (contrastFloors.ts:32) already holds `--border-color` to >= 3:1 against --modal-background in every theme, which covers the input outline for free. The alternative (keep the navbar surface, switch text to the navbar's own chain `--navbar-inactive, --navbar-accent`) measures 4.87:1 (marine) to 18.73:1, the same pairing LibrarySignInNotice adopted.
  implication: Two sound fixes exist; surface swap to --modal-background is the smaller and also repairs hint and border.

- timestamp: 2026-11-22
  checked: precedent for this exact defect class
  found: LibrarySignInNotice/index.scss:15-32 (F-49-R1-6, Phase 49 live gate): "the body surface's text token measured 2.11:1 on this banner in nord-light, the one light theme, whose navbar stays dark. It passed in the other nine only because their navbar and body surfaces are both dark." Identical pair, identical ratio. The fix there was to paint the navbar's own text chain and gate it for all 10 themes in themeTokens.test.ts. Also store-search-rows-dark-in-light-theme (debug, 2026-11-19) is the same family (dark surface in the one light theme).
  implication: This is a recurring pattern, not a one-off: any component that paints `--navbar-background` but the body text token is wrong in nord-light.

- timestamp: 2026-11-22
  checked: why the gates did not catch it
  found: (1) themeTokens.test.ts "Phase 100 game page tokens in every theme (D-15, D-22)" (line ~3218) runs over all 10 themes (themeSelectors, nord-light included) but measures only --fav, switch track and knob, failure text, danger-zone border and the Hide toggle's --leftcard-warning-text. LEFT_CARD_CSS is read but no spec measures `.categoryPopover`, `.categoryHint` or `.categoryPopover__new`. (2) leftCardSource.test.ts asserts only create-and-assign logic for the popover, not colours. (3) The D-15 human walk (100-HUMAN-UAT items 1-3) is midnight, dracula and gruvbox, all dark themes, so the one light theme never appeared in the planned walk; the operator found it incidentally in item 12. (4) ThemeEditor/contrastFloors.ts has no `navbar-background` vs text floor (only border-body, border-modal, accent-body), so nothing enforces that text on the navbar surface is legible in a custom theme either.
  implication: A measurable gate existed for the page's other controls but the popover, a portal-rendered floating surface off the card, was missed; the human walk's theme list had no light theme.

## Resolution

root_cause: The `+ Category` popover content div (`.categoryPopover`, src/frontend/screens/Game/GamePage/components/LeftCard/index.css:111-121) paints the nav-chrome surface token `--navbar-background` and pairs it with the BODY text token `--text-default` (plus `--text-secondary` for the hint and `--border-color` for the input outline). nord-light is the only built-in light theme; it has a light body (so a dark `--text-default` #20242c) but a deliberately dark nav chrome (`--navbar-background` #4c566a). The pair is 2.11:1 (labels and typed text), 1.52:1 (hint) and 1.87:1 (input outline) in nord-light, and fine in the other nine only because their nav chrome and body text are a dark/light matched pair. Not a bug in the MUI Popover or in nord-light's token values.
fix: (diagnose-only, not applied)
verification: (diagnose-only)
files_changed: []
