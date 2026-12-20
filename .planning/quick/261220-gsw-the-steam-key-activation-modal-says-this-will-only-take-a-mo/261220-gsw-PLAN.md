---
phase: quick-261220-gsw
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
  - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.css
  - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx
autonomous: true

must_haves:
  truths:
    - "While a Steam key's one-click activation runs (the Humble reveal in flight, then the Steam redeem in flight), the wizard's 'activating' panel shows a spinning icon beside its body text"
    - "The spinner is gone once the wizard reaches a terminal step (Activated, the key hand-off, or ambiguous)"
    - "While a non-Steam key's reveal is in flight, the 'Reveal key' button is disabled and shows the same spinning icon"
    - "No copy changes: the activating title and body strings and every file under public/locales are unchanged"
    - "The wizard suite passes with the 24 tests it has at HEAD plus the new ones, 0 failed"
  artifacts:
    - path: "src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx"
      provides: "spinning faSyncAlt icon in the 'activating' panel and in the busy non-Steam Reveal button"
      contains: "humbleClaimWizardSpinner"
    - path: "src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.css"
      provides: "layout for the spinner row and the in-button spinner"
      contains: ".humbleClaimWizardProgress"
    - path: "src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx"
      provides: "in-flight tests pinning the spinner during reveal, during redeem, and after"
      contains: "261220-gsw"
  key_links:
    - from: "src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx"
      to: "src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx"
      via: "findByClassNamePart(tree, 'humbleClaimWizardSpinner') and the element's className carrying 'fa-spin'"
      pattern: "humbleClaimWizardSpinner"
    - from: "src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx"
      to: "src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.css"
      via: "class names humbleClaimWizardProgress and humbleClaimWizardSpinner"
      pattern: "humbleClaimWizard(Progress|Spinner)"
---

<objective>
Give the Humble claim wizard a visible progress indicator while its slow, irreversible network work runs.
Today the Steam one-click path sets step 'activating' and renders only a title and the line "Revealing your key
and redeeming it on Steam — this only takes a moment." (`index.tsx` lines 391-408 at HEAD, verified at planning
time: no icon, no progress element). The 94-32 live gate measured the reveal alone at 11 s, then the Steam redeem
runs, so the static panel reads as hung. The non-Steam "Reveal key" confirm button has the same 11 s wait with
nothing but `disabled={busy}`.

Purpose: the todo (`.planning/todos/pending/2026-12-07-humble-activate-modal-needs-a-spinner.md`) asks for "a spinner
in the modal while the reveal and the redeem run, matching how the Keys screen's Refresh button shows a spinner".
The Refresh button (`src/frontend/screens/Humble/Keys/index.tsx` ~line 619) is a `FontAwesomeIcon` with
`icon={faSyncAlt}` and the FontAwesome `fa-spin` class, so this plan uses exactly that icon and class.
Output: a spinner in the 'activating' panel and in the busy non-Steam Reveal button, pinned by new tests.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-12-07-humble-activate-modal-needs-a-spinner.md
@src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
@src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.css

Interfaces the executor needs (from the code, no exploration required):
- `index.tsx` already imports `FontAwesomeIcon` from `@fortawesome/react-fontawesome` and `faCopy, faExternalLinkAlt`
  from `@fortawesome/free-solid-svg-icons`. Add `faSyncAlt` to that same import. `classnames` is not imported here and
  is not needed: the spinner is only rendered while work is in flight, so its className is a static string.
- `runActivate()` calls `setBusy(true)` and `setStep('activating')` synchronously BEFORE its first `await`, and
  clears `busy` in `finally`. `handleReveal()` (non-Steam) calls `setBusy(true)` before its `await` and clears it in
  `finally`. So `step === 'activating'` covers the whole Steam reveal + redeem + mark-redeemed run, and `busy` on the
  non-Steam 'warning' step covers the whole non-Steam reveal.
- FontAwesome svg-core 6.7.2 injects its own CSS, including the `fa-spin` keyframes and a `prefers-reduced-motion`
  override, so no keyframes and no reduced-motion rule are needed here. Do NOT use the Keys screen's
  `humbleKeysSyncSpinner` class or the `refreshing` keyframes: those keyframes live in
  `src/frontend/components/UI/UpdateComponent/index.css` and only exist when that module happens to be loaded.
- `FontAwesomeIcon` renders with `aria-hidden="true"` by default, so the icon is decorative.
- Test harness (`__tests__/index.test.tsx`): the component is called as a plain function under a slot-based `react`
  mock; `mount()`, `rerender()`, `flushPromises()`, `findByClassNamePart(tree, part)` (matches one whitespace-separated
  class token), `textContent(tree)`, `makeHumbleKey(overrides)` and `mockApi` already exist. `resetMocks: true` is set
  in `src/frontend/jest.config.js`, so every test sets its own mock behaviour. A `FontAwesomeIcon` element is not
  rendered by the harness: assert on its element props (`className`, `icon`).

Phase 98 worktree check: `.claude/worktrees/phase-98` has byte-identical copies of all three files at planning time,
so there is no merge risk from Phase 98.

Sibling note: batch item 261220-gsx (the Steam Activate label) may also edit `index.tsx` (the Steam 'warning' step)
and `public/locales/en/gamelib.json`. This plan touches neither the Steam 'warning' step nor any locale file, and the
coordinator partitions same-file items into separate waves, so no `depends_on` is declared.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Spinner in the Steam 'activating' panel for the whole reveal + redeem run</name>
  <files>src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx, src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx, src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.css</files>
  <behavior>
    - Test (Steam claim, both halves): mock `humbleRevealKey` with a deferred promise; mount a Steam key in 'claim'
      mode, click the `humbleClaimWizardActivateButton` confirm, `rerender` WITHOUT flushing. The tree contains an
      element whose class tokens include both `humbleClaimWizardSpinner` and `fa-spin`, and `textContent` still contains
      "Activating on Steam…" and "Revealing your key and redeeming it on Steam". Then mock `redeemSteamKey` with a
      second deferred promise, resolve the reveal with `{ status: 'revealed', key: 'SPIN-0001' }`, `flushPromises`,
      `rerender`: the spinner is STILL present (the redeem is in flight). Then resolve the redeem with
      `{ store: 'steam', outcome: 'success' }` (and `humbleMarkRedeemed` resolving `{ status: 'ok' }`),
      `flushPromises`, `rerender`: the tree contains "Activated" and NO `humbleClaimWizardSpinner` element.
    - Test (Steam, Steam declines): same start, reveal resolves, redeem resolves `{ store: 'steam', outcome: 'invalid' }`;
      after flush + rerender the wizard is on the key hand-off (the key value `SPIN-0001` is in the text) and NO
      `humbleClaimWizardSpinner` element remains.
    - Deferred helper: add one small local helper in the test file returning `{ promise, resolve }`; resolve every
      deferred before the test ends so `runActivate`'s `finally` runs.
  </behavior>
  <action>
    RED first: add the two tests above inside a new `describe('progress indicator (261220-gsw)', ...)` block in the
    wizard test file, reusing the existing harness helpers. Run the suite and confirm the two new tests fail on the
    missing spinner element (and only those two fail).

    GREEN: in `index.tsx`, add `faSyncAlt` to the existing `@fortawesome/free-solid-svg-icons` import. In the
    `step === 'activating'` branch, keep the `<h3 className="humbleClaimWizardTitle">` exactly as is, and wrap the
    existing body paragraph in a new `div` with `className="humbleClaimWizardProgress"` and `role="status"`, whose
    first child is a `FontAwesomeIcon` with `icon={faSyncAlt}` and `className="fa-spin humbleClaimWizardSpinner"`,
    followed by the unchanged `<p className="humbleClaimWizardBody">`. Keep both `tGamelib` calls (keys
    `gamelib:humbleKeys.activatingTitle` and `gamelib:humbleKeys.activatingBody`) and their English defaults
    byte-identical: this item adds an indicator only, it does not reword (see Decision for user). Update the comment
    above the branch ("Deliberately actionless") to also say the spinner covers the reveal and the redeem, citing
    261220-gsw. The panel stays actionless: add no button.

    In `index.css`, add `.humbleClaimWizardProgress` (flex row, `align-items: center`, `gap: var(--space-sm)`) and
    `.humbleClaimWizardProgress .humbleClaimWizardSpinner` (`color: var(--text-secondary)`, `flex-shrink: 0`), placed
    after `.humbleClaimWizardBody`, with a one-line comment naming 261220-gsw. Add no keyframes and no
    reduced-motion rule (FontAwesome supplies both for `fa-spin`).

    Commit only these three paths with explicit `git add <path>`; never `git add -A` (unrelated dirty files sit in
    the main checkout).
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx 2>&1 | grep -E "^(PASS|FAIL)|Tests:|Test Suites:|✕" | tail -20   # [HEAD=24 passed EXPECT>=26 passed, 0 failed]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && grep -v '^\s*//' src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx | grep -c "humbleClaimWizardSpinner"   # [HEAD=0 EXPECT>=1]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx prettier --check src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.css src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx</automated>
  </verify>
  <done>A Steam activation shows a spinning faSyncAlt icon beside the activating text for the whole reveal and redeem
  run; it disappears on Activated and on the key hand-off; the two new tests pass with the original 24; the copy is
  unchanged; the three files are prettier-clean and committed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Same spinner in the non-Steam "Reveal key" button while its reveal runs</name>
  <files>src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx, src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx, src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.css</files>
  <behavior>
    - Test (non-Steam reveal in flight): mount a `platform: 'gog'` key in 'claim' mode; the initial tree has NO
      `humbleClaimWizardSpinner` element. Mock `humbleRevealKey` with a deferred promise, click the
      `humbleClaimWizardRevealButton`, `rerender` without flushing: the Reveal button's `disabled` prop is true and
      the button's own subtree contains an element whose class tokens include `humbleClaimWizardSpinner` and
      `fa-spin`; the button text still contains "Reveal key". Resolve with `{ status: 'revealed', key: 'GOG-SPIN-1' }`,
      `flushPromises`, `rerender`: the wizard is on the key step (text contains `GOG-SPIN-1`) and NO spinner element
      remains anywhere in the tree.
  </behavior>
  <action>
    RED: add the test above to the same `describe('progress indicator (261220-gsw)', ...)` block; confirm it fails on
    the missing spinner (search the Reveal button element's children with `findByClassNamePart(button, ...)`).

    GREEN: in the non-Steam branch of the `step === 'warning'` render (the `humbleClaimWizardRevealButton`, NOT the
    Steam `humbleClaimWizardActivateButton` branch, which batch item 261220-gsx may edit), render
    `{busy && <FontAwesomeIcon icon={faSyncAlt} className="fa-spin humbleClaimWizardSpinner" />}` before the existing
    `revealConfirmAction` label, and add `aria-busy={busy}` to that button. Leave `disabled={busy}`, the
    `onClick`, the class list and the label call unchanged. Add a short comment citing 261220-gsw: the reveal alone
    was measured at 11 s in the 94-32 live gate, and a disabled button with no motion reads as hung.

    In `index.css`, add `.humbleClaimWizardRevealButton .humbleClaimWizardSpinner { margin-inline-end:
    var(--space-xs); }` next to the Task 1 rules. Do not set a color there: the icon inherits the danger button's
    text color.

    Do not touch the 'failed' step's "Try again" button or the 'keyShown' Mark-as-redeemed button: both are quick
    local actions, outside this todo. Commit only these three paths with explicit `git add <path>`.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx 2>&1 | grep -E "^(PASS|FAIL)|Tests:|Test Suites:|✕" | tail -20   # [HEAD=24 passed EXPECT>=27 passed, 0 failed]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && pnpm exec eslint src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx 2>&1 | tail -20   # expect no output</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && pnpm codecheck 2>&1 | tail -20   # expect exit 0, no errors</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && npx prettier --check src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.css src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx</automated>
  </verify>
  <done>A non-Steam reveal shows the same spinning icon inside the disabled "Reveal key" button until the key step
  appears; the full wizard suite passes (24 original + 3 new); eslint and codecheck are clean; no locale file
  changed; the three files are prettier-clean and committed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| none new | Presentation-only change inside an existing modal; no new IPC, input, storage or network call |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-gsw-01 | Tampering | HumbleClaimWizard runActivate / handleReveal | low | mitigate | The spinner is driven only by existing `step` / `busy` state; the plan forbids touching the `activateInFlight` ref guard, `disabled={busy}` or any handler, and the existing double-click test ("fires humbleRevealKey once") must stay green, so no second irreversible reveal can be introduced |
| T-gsw-02 | Information disclosure | 'activating' panel | low | accept | The panel shows no key value; the spinner adds no data. The key is still shown only on the existing hand-off step |
</threat_model>

<verification>
- Full wizard suite: 24 original tests plus 3 new, 0 failed (filtered output only).
- The existing tests pinning the confirm gate, the double-click guard and the decline fallback still pass unchanged.
- Copy invariance (a guard, not a change measure, so it is checked by reading the diff rather than by a gate): the
  committed diff of this item touches only the three files in `files_modified`; the `activatingTitle` and
  `activatingBody` `tGamelib` calls and their English defaults are byte-identical to HEAD; nothing under
  `public/locales` or `meta/i18nTranslatorNotes.json` changed.
- eslint, `pnpm codecheck` and scoped `npx prettier --check` over the three files are clean.
</verification>

<success_criteria>
The Steam-key activation modal visibly works (a spinning icon) for the whole reveal + redeem run instead of sitting
static for 11+ s, the non-Steam reveal button shows the same while it waits, and nothing about the irreversible-action
guards or the copy changed.
</success_criteria>

## Decision for user

1. **Copy kept as is.** The body still says "this only takes a moment", although the run takes 11 s or more. The todo
   asked only for a spinner, and rewording `humbleKeys.activatingBody` means updating the English string and the
   translations in every `public/locales/*/gamelib.json` (plus their `.mt.json` stale lists), so this plan does not
   reword it. If you want different text (for example "Revealing your key and redeeming it on Steam. This can take
   up to a minute."), file it as a separate copy todo.
2. **Scope widened slightly (same modal, same cause).** The non-Steam "Reveal key" button gets the same spinner
   (Task 2), because its reveal has the same 11 s wait with only a disabled button. Drop Task 2 if you want the fix
   held to the Steam path the todo names.
3. **Icon.** `faSyncAlt` with `fa-spin`, the same icon and class as the Keys screen's Refresh button, as the todo asks.

<output>
Create `.planning/quick/261220-gsw-the-steam-key-activation-modal-says-this-will-only-take-a-mo/261220-gsw-SUMMARY.md` when done
</output>
