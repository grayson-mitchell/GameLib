---
phase: quick-261220-gsx
plan: 01
type: execute
wave: 1
depends_on: ["261220-gsw"]
files_modified:
  - src/frontend/screens/Humble/Keys/components/HumbleKeyRow/index.tsx
  - src/frontend/screens/Humble/Keys/components/HumbleKeyRow/__tests__/index.test.tsx
  - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
  - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx
  - meta/i18nCatalogPresenceBaseline.json
  - public/locales/ar/gamelib.json
  - public/locales/ar/gamelib.mt.json
  - public/locales/az/gamelib.json
  - public/locales/az/gamelib.mt.json
  - public/locales/be/gamelib.json
  - public/locales/be/gamelib.mt.json
  - public/locales/bg/gamelib.json
  - public/locales/bg/gamelib.mt.json
  - public/locales/br/gamelib.json
  - public/locales/br/gamelib.mt.json
  - public/locales/bs/gamelib.json
  - public/locales/bs/gamelib.mt.json
  - public/locales/ca/gamelib.json
  - public/locales/ca/gamelib.mt.json
  - public/locales/cs/gamelib.json
  - public/locales/cs/gamelib.mt.json
  - public/locales/da/gamelib.json
  - public/locales/da/gamelib.mt.json
  - public/locales/de/gamelib.json
  - public/locales/de/gamelib.mt.json
  - public/locales/el/gamelib.json
  - public/locales/el/gamelib.mt.json
  - public/locales/en/gamelib.json
  - public/locales/es/gamelib.json
  - public/locales/es/gamelib.mt.json
  - public/locales/et/gamelib.json
  - public/locales/et/gamelib.mt.json
  - public/locales/eu/gamelib.json
  - public/locales/eu/gamelib.mt.json
  - public/locales/fa/gamelib.json
  - public/locales/fa/gamelib.mt.json
  - public/locales/fi/gamelib.json
  - public/locales/fi/gamelib.mt.json
  - public/locales/fr/gamelib.json
  - public/locales/fr/gamelib.mt.json
  - public/locales/ga/gamelib.json
  - public/locales/ga/gamelib.mt.json
  - public/locales/gl/gamelib.json
  - public/locales/gl/gamelib.mt.json
  - public/locales/he/gamelib.json
  - public/locales/he/gamelib.mt.json
  - public/locales/hr/gamelib.json
  - public/locales/hr/gamelib.mt.json
  - public/locales/hu/gamelib.json
  - public/locales/hu/gamelib.mt.json
  - public/locales/id/gamelib.json
  - public/locales/id/gamelib.mt.json
  - public/locales/it/gamelib.json
  - public/locales/it/gamelib.mt.json
  - public/locales/ja/gamelib.json
  - public/locales/ja/gamelib.mt.json
  - public/locales/ka/gamelib.json
  - public/locales/ka/gamelib.mt.json
  - public/locales/ko/gamelib.json
  - public/locales/ko/gamelib.mt.json
  - public/locales/lt/gamelib.json
  - public/locales/lt/gamelib.mt.json
  - public/locales/ml/gamelib.json
  - public/locales/ml/gamelib.mt.json
  - public/locales/nb_NO/gamelib.json
  - public/locales/nb_NO/gamelib.mt.json
  - public/locales/nl/gamelib.json
  - public/locales/nl/gamelib.mt.json
  - public/locales/pl/gamelib.json
  - public/locales/pl/gamelib.mt.json
  - public/locales/pt/gamelib.json
  - public/locales/pt/gamelib.mt.json
  - public/locales/pt_BR/gamelib.json
  - public/locales/pt_BR/gamelib.mt.json
  - public/locales/ro/gamelib.json
  - public/locales/ro/gamelib.mt.json
  - public/locales/ru/gamelib.json
  - public/locales/ru/gamelib.mt.json
  - public/locales/sk/gamelib.json
  - public/locales/sk/gamelib.mt.json
  - public/locales/sl/gamelib.json
  - public/locales/sl/gamelib.mt.json
  - public/locales/sr/gamelib.json
  - public/locales/sr/gamelib.mt.json
  - public/locales/sv/gamelib.json
  - public/locales/sv/gamelib.mt.json
  - public/locales/ta/gamelib.json
  - public/locales/ta/gamelib.mt.json
  - public/locales/th/gamelib.json
  - public/locales/th/gamelib.mt.json
  - public/locales/tr/gamelib.json
  - public/locales/tr/gamelib.mt.json
  - public/locales/uk/gamelib.json
  - public/locales/uk/gamelib.mt.json
  - public/locales/uz/gamelib.json
  - public/locales/uz/gamelib.mt.json
  - public/locales/vi/gamelib.json
  - public/locales/vi/gamelib.mt.json
  - public/locales/zh_Hans/gamelib.json
  - public/locales/zh_Hans/gamelib.mt.json
  - public/locales/zh_Hant/gamelib.json
  - public/locales/zh_Hant/gamelib.mt.json
autonomous: true

must_haves:
  truths:
    - "A Steam key's row button reads 'Activate on Steam' (fresh and already-revealed keys alike), naming where the click goes, like the non-Steam 'Claim on {{store}}' buttons"
    - "The Steam confirm dialog (fresh key) says, before anything runs, that it reveals the key on Humble AND adds the game to the Steam account GameLib is signed in to in one step, that the key is shown only if Steam doesn't accept it, and that there is no undo"
    - "The Steam confirm dialog for an already-revealed key says only the Steam half (no reveal promised), with the same shown-only-if-refused and no-undo lines"
    - "Non-Steam rows and dialogs are unchanged: 'Claim on GOG', 'Claim on Other', 'Finish activation', 'Reveal this key?'"
    - "The two superseded confirm-body keys are gone from every gamelib catalogue and machine-translation sidecar; the three new keys are in the English catalogue and recorded as known-missing in the presence baseline"
  artifacts:
    - path: src/frontend/screens/Humble/Keys/components/HumbleKeyRow/index.tsx
      provides: "Steam claim and finish buttons on gamelib:humbleKeys.activateOnSteam"
    - path: src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
      provides: "Steam confirm step bodies on gamelib:humbleKeys.activateConfirmClaimBody and gamelib:humbleKeys.activateConfirmFinishBody"
    - path: public/locales/en/gamelib.json
      provides: "the three new English strings; activateConfirmBody and activateConfirmBodyRevealed retired"
    - path: meta/i18nCatalogPresenceBaseline.json
      provides: "48 known-missing locales recorded for each of the three new keys"
  key_links:
    - from: src/frontend/screens/Humble/Keys/components/HumbleKeyRow/index.tsx
      to: src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
      via: "row button onClick -> claimAction.onClaim / onFinish -> Keys/index.tsx openWizard -> HumbleClaimWizard 'warning' step (Steam branch)"
    - from: src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
      to: public/locales/en/gamelib.json
      via: "tGamelib keys written into the catalogue by pnpm i18n (i18next-parser keeps existing values, so a changed default on an old key would never reach the catalogue)"
---

<objective>
Make a Humble Steam key's Activate say what it does: it reveals the key on Humble and adds the game to the Steam
account GameLib is signed in to, in one step, and neither half can be undone (todo
`.planning/todos/pending/2026-12-07-humble-steam-key-activate-label-unclear.md`, found at the 94-32 live gate, item 2).

The problem still exists at HEAD (checked 2026-12-20), partly:
- The row button is a bare "Activate" on both Steam arms of `HumbleKeyRow/index.tsx`: the already-revealed arm
  (lines 553-554, `onFinish`) and the fresh arm (lines 580-581, `onClaim`), both `gamelib:humbleKeys.activate`. Every
  non-Steam claim button names its destination ("Claim on {{store}}", D-43's honesty standard); Steam alone does not.
- A confirm dialog already sits in front of the action (260823-ptz, `HumbleClaimWizard/index.tsx` 'warning' step, lines
  444-498): title "Activate this key on Steam?", body `activateConfirmBody` "This reveals the key — removing it from
  Giftable spares for good — and redeems it on your Steam account. There's no undo." It names both halves, but not that
  the reveal is on Humble, not which Steam account, and not that the key is never shown on success. The operator went
  through this dialog and still expected a key view first (94-HUMAN-UAT.md item 2 result).

Fix both surfaces. The row label names the destination; the confirm body says the whole thing plainly. The dialog's
title and its "Activate" confirm button stay as they are.

Copy is pinned here verbatim (see `## Decision for user`):
- Row button, both Steam arms: "Activate on Steam"
- Confirm body, fresh key (entryMode 'claim'): "This reveals the key on Humble and adds the game to the Steam account
  GameLib is signed in to, in one step. A revealed key can no longer be gifted. The key is shown only if Steam doesn't
  accept it, and it's copied to your clipboard either way. There's no undo."
- Confirm body, already-revealed key (entryMode 'finish'): "This adds the game to the Steam account GameLib is signed
  in to, using the key you already revealed. The key is shown only if Steam doesn't accept it, and it's copied to your
  clipboard either way. There's no undo."

Each is true of the code: `runActivate` writes the key to the clipboard in both modes before the redeem (Steam skips
the mount-time value fetch, so `revealedKey` is null and the fetched value is copied), lands on 'activated' (no key)
for success or already-owned, and on 'keyShown' for every other Steam answer. The redeem runs on GameLib's own Steam
sign-in (`redeemSteamKey`; the 261203-nwy banners cover the signed-out case). No account name appears anywhere: the
Steam tile hides it on purpose, and this copy follows that.

New keys, not edited defaults: i18next-parser keeps an existing catalogue value, so a changed default on
`activateConfirmBody` would never reach `en/gamelib.json`, and 48 translations would go on saying the old thing (the
same reason `HumbleKeyRow`'s comment at lines 576-579 gives for not repurposing `humbleKeys.claim`). The two body keys
this supersedes are retired from every catalogue, as quick 261205-ugd did for the known-bad strings.
`gamelib:humbleKeys.activate` stays: the wizard's confirm button still uses it.

Purpose: an irreversible one-step action says it is one step and irreversible before the click that commits it.
Output: relabelled row buttons, rewritten Steam confirm copy, three new catalogue keys, two retired, a regenerated
presence baseline.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-07-humble-steam-key-activate-label-unclear.md

Ordering and overlap:
- Runs after sibling 261220-gsw (the activation modal's spinner), which also edits `HumbleClaimWizard/index.tsx` and
  its test, and may add catalogue keys and regenerate the presence baseline. This plan does not touch the 'activating'
  step (lines 388-408 at HEAD) or its strings: that is 261220-gsw's. Re-read the wizard before editing; line numbers
  below are HEAD's and may have moved.
- Phase 98 (`.claude/worktrees/phase-98`, read-only for this plan) has changed `public/locales/en/gamelib.json` (5 lines
  near line 577, `importSettingsSaveFailedMessage` and two `settingsSaveFailed*` keys, far from `humbleKeys`) and
  `meta/i18nCatalogPresenceBaseline.json` (+154 lines). It touches no Humble source and no other locale. Merge risk is
  the baseline only: if it conflicts when 98 merges, regenerate it (`LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm
  lint-translations:gamelib`) instead of hand-resolving.
- The main checkout has unrelated uncommitted files (`92.3-HUMAN-UAT.md`, `.planning/debug/*`, a `.dmg`,
  `.planning/quick-batches/*`). Never stage them, never `git add -A`; stage exactly the paths in `files_modified`.

Measured at HEAD (2026-12-20):
- The five suites in Task 1 and Task 2's verify pass: 5 suites, 415 tests.
- `pnpm -s lint-translations:gamelib` ends `24192 findings, 0 hard failures` (baseline in sync).
- All 97 catalogue files round-trip byte-exact: every `gamelib.json` through JSON.parse then JSON.stringify with
  4-space indent plus a trailing newline, every `gamelib.mt.json` with 2-space indent plus a trailing newline.
- `"activateConfirmBody"` and `"activateConfirmBodyRevealed"` are in all 49 `gamelib.json` files; both flattened keys
  are listed in all 48 `gamelib.mt.json` files; neither appears in the presence baseline.
- prettier: the four `.tsx` files and `meta/i18nCatalogPresenceBaseline.json` are seen (`"ignored": false`); everything
  under `public/locales/` is ignored (`.prettierignore` line 5), so no formatter check is written for it.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Name Steam on the row button and say the whole action in the confirm dialog</name>
  <files>src/frontend/screens/Humble/Keys/components/HumbleKeyRow/index.tsx, src/frontend/screens/Humble/Keys/components/HumbleKeyRow/__tests__/index.test.tsx, src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx, src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx</files>
  <read_first>
    - src/frontend/screens/Humble/Keys/components/HumbleKeyRow/index.tsx lines 488-597 (both Steam arms and their comments)
    - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx lines 438-498 (the Steam 'warning' step) and 204-312 (runActivate, for the clipboard and terminal-step facts the new copy states)
    - HumbleKeyRow test lines 750-812, 876-886, 985-996, 1608-1616; HumbleClaimWizard test lines 283-334 and 620-641
  </read_first>
  <behavior>
    - A Steam claim-and-gift row with a resolved keyindex renders one button whose text is exactly "Activate on Steam".
    - A REVEALED Steam row renders one button whose text is exactly "Activate on Steam".
    - The connected Steam row in the login-and-claim test (around line 761) and the Steam/generic pair (around line 994) read "Activate on Steam"; the GOG and Other rows still read "Claim on GOG" and "Claim on Other".
    - The gift-only row still contains neither "Activate" nor "Claim on" (line 1615, unchanged, already covers the new label).
    - Steam wizard, entryMode 'claim', before any click: text contains "Activate this key on Steam?", "reveals the key on Humble", "the Steam account GameLib is signed in to", "shown only if Steam doesn't accept it" and "There's no undo"; humbleRevealKey has not been called; the confirm button (class humbleClaimWizardActivateButton) reads "Activate".
    - Steam wizard, entryMode 'finish', before any click: text contains "using the key you already revealed", "the Steam account GameLib is signed in to" and "There's no undo", and does NOT contain "reveals the key" (promising a reveal there would be false).
    - Steam wizard, entryMode 'finish', after the confirm click: the fetched key value is written to the clipboard (pins the copy's "copied to your clipboard either way" for that mode).
  </behavior>
  <action>
Write the test changes first and watch them fail, then change the source.

Tests. In the HumbleKeyRow test, change the four exact-text assertions that expect the bare Steam label (around lines
761, 810, 884, 994) to expect "Activate on Steam", and retitle the two it() descriptions that quote the old label
(around lines 793 and 876) to quote "Activate on Steam". Leave the GOG/Other assertions and line 1615's negative
assertion as they are. In the HumbleClaimWizard test, extend the claim-mode test at lines 283-334 with the new
fragments from the behavior list (keep its existing "reveals the key" and "There's no undo" assertions, both still
true), and add one finish-mode Steam test beside the test at line 620 covering the finish confirm text and the
clipboard write after the confirm click (mock humbleGetRevealedKeyValue to return a value and redeemSteamKey to answer
success, as the neighbouring tests do). If the existing line-620 test already uses a Steam key and clicks through, add
the clipboard assertion there instead of duplicating its setup.

Row. In both Steam arms of `HumbleKeyRow/index.tsx` (the REVEALED arm's `onFinish` button, the fresh arm's `onClaim`
button), replace the Steam label call with tGamelib on the new key `gamelib:humbleKeys.activateOnSteam`, default
"Activate on Steam". Non-Steam branches stay byte-identical. Rewrite the two neighbouring comments so they describe what
the code now does: Steam names its destination, like "Claim on {{store}}" (the D-43 honesty standard); the REVEALED
Steam key keeps the same label as a fresh one (260823-op3); the bare activate key now lives only on the wizard's
confirm button. Do not leave the old "keeps its one-click verb verbatim" claim behind, it is no longer true.

Wizard. In the Steam branch of the 'warning' step only, replace the claim-mode body with tGamelib on the new key
`gamelib:humbleKeys.activateConfirmClaimBody` and the finish-mode body with `gamelib:humbleKeys.activateConfirmFinishBody`,
each with the exact default text pinned in this plan's objective. Use straight apostrophes, matching the existing
strings, and no em dashes. Keep the title key, the prior-refusal note, the Cancel button and the confirm button
(`gamelib:humbleKeys.activate`, class humbleClaimWizardActivateButton) as they are. Update the two inline comments over
the bodies: the claim body names both irreversible halves, where the reveal happens and which account, and that the key
is shown only on a Steam refusal; the finish body names only the Steam half. Do not touch the non-Steam 'warning'
branch, the 'activating' step or any other step.

In every comment you write or rewrite, name a key without surrounding quote marks, so the grep gates below count
calls only.

No catalogue edits in this task: Task 2 does them. Tests pass now because tGamelib falls back to the default text.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && set -o pipefail && pnpm exec jest --runTestsByPath src/frontend/screens/Humble/Keys/components/HumbleKeyRow/__tests__/index.test.tsx src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx src/frontend/screens/Humble/Keys/__tests__/index.test.tsx 2>&1 | grep -E "^(Tests|Test Suites|FAIL)|●" | head -40 && pnpm codecheck 2>&1 | tail -20 && npx prettier --check src/frontend/screens/Humble/Keys/components/HumbleKeyRow/index.tsx src/frontend/screens/Humble/Keys/components/HumbleKeyRow/__tests__/index.test.tsx src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx</automated>
    Grep gates (R = src/frontend/screens/Humble/Keys/components):
    - grep -c "humbleKeys\.activate'" R/HumbleKeyRow/index.tsx [HEAD=2 EXPECT=0]
    - grep -c "humbleKeys\.activateOnSteam'" R/HumbleKeyRow/index.tsx [HEAD=0 EXPECT=2]
    - grep -c "humbleKeys\.activate'" R/HumbleClaimWizard/index.tsx [HEAD=1 EXPECT=1] (the confirm button keeps it)
    - grep -c "activateConfirmBody'" R/HumbleClaimWizard/index.tsx [HEAD=1 EXPECT=0]
    - grep -c "activateConfirmBodyRevealed'" R/HumbleClaimWizard/index.tsx [HEAD=1 EXPECT=0]
    - grep -c "activateConfirmClaimBody'" R/HumbleClaimWizard/index.tsx [HEAD=0 EXPECT=1]
    - grep -c "activateConfirmFinishBody'" R/HumbleClaimWizard/index.tsx [HEAD=0 EXPECT=1]
  </verify>
  <done>Three suites green with the new and updated assertions (the claim-mode, finish-mode and row-label tests failed before the source change); codecheck clean; prettier clean on the four files; every grep gate at its EXPECT value.</done>
</task>

<task type="auto">
  <name>Task 2: Catalogue the three new strings, retire the two superseded ones, regenerate the presence baseline</name>
  <files>public/locales/*/gamelib.json (49 files, en included), public/locales/*/gamelib.mt.json (48 files), meta/i18nCatalogPresenceBaseline.json</files>
  <read_first>
    - meta/lintTranslations.ts lines 343-417 (what "missing" means and how the baseline is written)
    - meta/__tests__/gamelibCatalogParity.test.ts lines 207-231 (a sidecar may list only keys its catalogue still has)
  </read_first>
  <action>
1. Before touching any catalogue, run `pnpm -s lint-translations:gamelib 2>&1 | tail -1` and record the findings count
   as N_before (24192 at HEAD; it differs if 261220-gsw or another sibling already added keys). It must report 0 hard
   failures; if not, stop and report, the tree was not in sync before this task.

2. Run `pnpm i18n` then `pnpm i18n-churn-guard`. `git diff --numstat -- public/locales` must show exactly one file,
   `public/locales/en/gamelib.json`, with 3 added and 0 deleted lines (activateOnSteam, activateConfirmClaimBody,
   activateConfirmFinishBody). Anything else means a t() call outside Task 1's three keys moved: stop and report.

3. Retire `humbleKeys.activateConfirmBody` and `humbleKeys.activateConfirmBodyRevealed` with a throwaway Node script
   kept outside the repo (a temp dir, never committed). For each `public/locales/<locale>/gamelib.json` (49): read it,
   assert it round-trips byte-exact (JSON.parse then JSON.stringify with 4-space indent plus a trailing newline equals
   the bytes read; abort the whole run on the first file that does not), delete the two leaves from the `humbleKeys`
   object, write it back in the same form. For each `gamelib.mt.json` (48): same round-trip assertion at 2-space
   indent, remove the two flattened key strings from its `keys` array, change nothing else (not `filledAt`, not
   `model`), write it back. Delete nothing else from any file.

4. Run `pnpm i18n` again. It must change nothing further (the old keys are no longer in source, and keepRemoved only
   keeps keys that still exist in the catalogue).

5. Run `LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib`, then plain `pnpm -s
   lint-translations:gamelib 2>&1 | tail -1`. Expect N_before + 144 findings (3 new keys x 48 locales) and 0 hard
   failures. In the baseline diff, the only additions are the three new keys, each with all 48 locales, and
   `totalPairs` grows by exactly 144. The retired keys were never in the baseline, so nothing is removed from it.

Stage exactly the 97 catalogue paths and the baseline, never `git add -A` or a directory.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && set -o pipefail && NUMSTAT=$(git diff HEAD --numstat -- public/locales) && printf '%s\n' "$NUMSTAT" | awk 'NF{n++} $1>3||$2>3{bad++} END{print n+0" files, "bad+0" over the 3-line bound"}' && { grep -l '"activateConfirmBody"\|"activateConfirmBodyRevealed"' public/locales/*/gamelib.json || true; } | wc -l && { grep -l '"humbleKeys.activateConfirmBody"\|"humbleKeys.activateConfirmBodyRevealed"' public/locales/*/gamelib.mt.json || true; } | wc -l && grep -c '"activateOnSteam"\|"activateConfirmClaimBody"\|"activateConfirmFinishBody"' public/locales/en/gamelib.json && pnpm -s lint-translations:gamelib 2>&1 | tail -1 && pnpm i18n-churn-guard 2>&1 | tail -3 && pnpm exec jest --runTestsByPath meta/__tests__/gamelibCatalogParity.test.ts meta/__tests__/lintTranslations.test.ts meta/__tests__/i18nCatalogChurnGuard.test.ts src/frontend/screens/Humble/Keys/components/HumbleKeyRow/__tests__/index.test.tsx src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx 2>&1 | grep -E "^(Tests|Test Suites|FAIL)|●" | head -40 && npx prettier --check meta/i18nCatalogPresenceBaseline.json</automated>
    Expected values, each against HEAD:
    - numstat: "97 files, 0 over the 3-line bound" [HEAD=0 files EXPECT=97 files, 0 over] (en is +3 -2; a locale catalogue is -2, or +1 -3 where a retired key closed its object)
    - catalogues still holding a retired key [HEAD=49 EXPECT=0]; sidecars still listing one [HEAD=48 EXPECT=0]
    - new keys in en/gamelib.json [HEAD=0 EXPECT=3]
    - lint tail: "N_before+144 findings, 0 hard failures" [HEAD=24192 findings EXPECT=N_before+144]
    - public/locales/ is prettier-ignored, so no formatter check is written for the 97 catalogue files; the baseline is checked.
  </verify>
  <done>English catalogue carries the three new strings and not the two retired ones; no locale catalogue or sidecar mentions the retired keys; the parity, lint and churn-guard suites and both Humble suites are green; the baseline is regenerated with exactly 144 new pairs and lint reports 0 hard failures.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| user -> irreversible action | one confirm click spends a Humble reveal and a Steam redemption; the copy is the user's only informed-consent surface |
| repo tooling -> shipped catalogues | a script rewrites 97 shipped locale files |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261220-gsx-01 | Repudiation | HumbleClaimWizard Steam 'warning' step | medium | mitigate | the confirm body names both irreversible halves, where each happens, that the key is not shown on success, and "There's no undo"; the claim and finish tests pin each fragment before any API call |
| T-261220-gsx-02 | Information disclosure | confirm copy | low | mitigate | copy says "the Steam account GameLib is signed in to" and never interpolates an account name (the Steam tile hides it deliberately) |
| T-261220-gsx-03 | Tampering | 97 locale catalogues rewritten by the retirement script | medium | mitigate | the script aborts unless every file round-trips byte-exact first; numstat bound of 3 lines per file; gamelibCatalogParity (sidecar keys exist) and lintTranslations (baseline drift) suites |
| T-261220-gsx-04 | Tampering | i18n parser writing an upstream catalogue | low | mitigate | `pnpm i18n-churn-guard` after each `pnpm i18n` run; all new t() calls carry the `gamelib:` prefix |
</threat_model>

<verification>
- Task 1 and Task 2 automated blocks both pass.
- `git status --short` shows only this plan's 102 paths staged, plus the unrelated files that were already dirty, unstaged.
</verification>

<success_criteria>
- A Steam row says "Activate on Steam"; its confirm dialog says, in plain words, reveal on Humble plus add to the
  signed-in Steam account, one step, key shown only on refusal, no undo.
- Catalogues and baseline consistent: lint 0 hard failures, parity green, churn guard green.
</success_criteria>

## Decision for user

Picked the conservative copy: the row button becomes "Activate on Steam" (Steam's own term, and the same shape as
"Claim on {{store}}"), and the full explanation lives in the existing confirm dialog, which every Steam activation
already passes through. Not chosen: "Reveal and add to Steam" on the button (longer in a column the Gift button
shares; and "Add to Steam" is already the non-Steam-shortcut feature's name), and a caption line under the button
(the KEY column's geometry contract). The dialog's confirm button stays "Activate". The two superseded body strings
are deleted from all catalogues, not kept. Their 48 translations go with them, so non-English users read the new
English copy until the next machine-translation fill.

<output>
Create `.planning/quick/261220-gsx-a-steam-key-s-one-click-activate-reveals-the-key-and-redeems/261220-gsx-SUMMARY.md` when done.
</output>
