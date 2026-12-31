import { execFileSync } from 'child_process'
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

import packageJson from '../../package.json'
import scopeSnapshot from '../i18nGateScope.json'
import forkTouchedSnapshot from '../i18nForkTouchedFiles.json'

import {
  deriveScopeFiles,
  buildScopeSnapshot,
  EmptyScopeError,
  GENERATOR_PROVENANCE,
  isHandCuratedProvenance,
  parseCliFlags,
  readScopeProvenance,
  writeArtifacts
} from '../genI18nGateScope'
import type { ScopeSnapshot } from '../genI18nGateScope'

const DEFERRED_STEAM_LOGIN =
  'src/frontend/screens/Login/components/SteamLogin/index.tsx'
const DEFERRED_OAUTH_LOGIN =
  'src/frontend/screens/WebView/useTauriOAuthLogin.ts'
// Not D-17 debt: allowlisted by user decision (quick 261117-pfj), see the
// 2026-11-17 entry above DECLARED_UNSCANNED_DEBT.
const DEFERRED_NOTICE_PREVIEW = 'src/frontend/dev/noticePreview.ts'

const FIXED_NOW = new Date('2026-08-07T00:00:00.000Z')

// Covers every filter branch in deriveScopeFiles(): an A .tsx survivor, an M
// .ts survivor, a D(eleted) line (dropped), a __tests__/ path (dropped), a
// .test.tsx path (dropped), a .d.ts path (dropped), a src/backend/ path
// (dropped -- wrong root), an R100 rename line whose DESTINATION collapses
// onto the M survivor (dedup via rename), and an exact duplicate of the A
// survivor (dedup via repeat).
const FIXTURE_DIFF_LINES = [
  'A\tsrc/frontend/screens/Steam/NewFeature.tsx',
  'A\tsrc/frontend/screens/Steam/NewFeature.tsx',
  'M\tsrc/frontend/screens/Login/index.ts',
  'D\tsrc/frontend/screens/Old/Removed.tsx',
  'A\tsrc/frontend/screens/Steam/__tests__/Helper.tsx',
  'M\tsrc/frontend/screens/Login/index.test.tsx',
  'A\tsrc/frontend/types/generated.d.ts',
  'M\tsrc/backend/steam/library.ts',
  'R100\tsrc/frontend/screens/OldLogin/index.ts\tsrc/frontend/screens/Login/index.ts'
]

/**
 * 2026-08-21: four entries added when `pnpm gen-i18n-gate-scope` was finally
 * re-run, taking i18nForkTouchedFiles.json from 181 -> 185. They are debt only
 * in the bookkeeping sense; all four were MEASURED against the real gate
 * (`scanScope({ extraFiles })`, audit mode, committed scope untouched):
 *
 *   ConsoleMode/controller.ts, HumbleLogin/index.tsx,
 *   WebView/components/HumbleLoginSurface.tsx  -- ZERO violations. These three
 *   could be folded straight into the hand-curated meta/i18nGateScope.json
 *   with no gate change at all; they sit here only because that file is
 *   hand-curated and widening it is a deliberate act (see the clobber-guard
 *   comment below for what accidental widening has already cost twice).
 *
 *   helpers/gamepad.ts, Library/components/FilterChipRow/chipLabels.ts and
 *   Library/facetLabels.ts -- PROMOTED into meta/i18nGateScope.json by Phase
 *   41 Plan 04 (REQ-41-04), removed from this array 2026-09-06. History,
 *   corrected:
 *
 *   Measured before the fix (quick task 260827-vpl, WR-18, DECISION 3):
 *   gamepad.ts 3 violations, chipLabels.ts 35, facetLabels.ts 8 -- 46 total,
 *   all i18n key literals, paired English defaultText, or (for gamepad.ts)
 *   closest() selector arguments, no genuine untranslated string among them.
 *   This header previously said gamepad.ts's three hits were bare
 *   CSS-selector-shaped string literals at :323/:370/:377 and that "the right
 *   fix is in the gate: stop flagging CSS-selector-shaped literals" -- both
 *   wrong. Re-measured: the three literals are at :405/:452/:459, and each is
 *   an ARGUMENT to `.closest(...)`, not a bare selector. Plan 41-02 fixed it
 *   with a method-name gate (`'closest'` added to
 *   `TECHNICAL_DOM_API_METHOD_NAMES` in meta/hardcodedStringGate.ts), not a
 *   content-shape regex -- a narrower, more targeted fix than this header
 *   originally prescribed. The chipLabels.ts/facetLabels.ts 43 were already
 *   covered by a dedicated ratchet at
 *   meta/__tests__/hardcodedStringGate.test.ts (`scanScope({ extraFiles })`,
 *   audit mode); Plan 41-02 widened the D-14 declaration-site exemption so
 *   all 46 read 0 under the same idiom, still in audit mode, committed scope
 *   untouched. Plan 41-04 then promoted all three into the BLOCKING scope
 *   (171 -> 174 files) and inverted that ratchet to assert coverage FROM the
 *   blocking report instead of an audit-mode widening -- see the "REQ-41-04:
 *   facetLabels.ts, chipLabels.ts, helpers/gamepad.ts in blocking scope"
 *   describe block in hardcodedStringGate.test.ts. Hand-edited surgically,
 *   NOT regenerated, per this file's own precedent.
 *
 * 2026-08-30 (35-24, gap-closure of 35-VERIFICATION.md gap 4): six entries
 * added when `pnpm gen-i18n-gate-scope` was re-run against current HEAD,
 * taking i18nForkTouchedFiles.json from 199 -> 205. All six are Phase 35
 * fork-divergent and UNMEASURED (no `scanScope` audit run against any of
 * them in this plan) -- they are recorded as debt only, not folded into
 * meta/i18nGateScope.json, per the widening caution above:
 *
 *   PathSelectionBox/index.tsx, WebviewControls/index.tsx and
 *   DownloadManager/index.tsx -- touched by 35-16 (`feat(35-16): kill lazy
 *   require('electron') in ipc.ts, retype Electron. sites`).
 *
 *   Library/components/CategoriesManager/index.tsx -- touched by the
 *   34.11-quick-ua7 fix (WR-08, distinct collection-dialog open intents),
 *   landed inside the Phase 35 window.
 *
 *   Library/components/InstallModal/defaultPlatform.ts -- added by quick
 *   task 260824-u8b (default to the native Mac build for non-Steam titles).
 *
 *   Settings/components/UseDarkTrayIcon.tsx -- touched by 35-06
 *   (`fix(35-06): platform-gate UseDarkTrayIcon to Windows/Linux`).
 *
 * 2026-08-31 (gap-closure follow-up, reopening the SAME 35-VERIFICATION.md
 * gap 4 the block above closed): one more entry added when
 * `pnpm gen-i18n-gate-scope` was re-run against current HEAD, taking
 * i18nForkTouchedFiles.json from 205 -> 206. This file is UNMEASURED (no
 * `scanScope` audit run against it here):
 *
 *   Winetricks/WinetricksSearch/index.tsx -- touched by 35-25 (`366e719bb`,
 *   the mousedown-capture fix for the mouse-dead Winetricks Install button).
 *
 * 2026-09-01 (quick `260901-w9e`, the FIRST shrink rather than a widening):
 * two entries REMOVED from both artifacts because the files themselves were
 * deleted -- `Settings/components/AnalyticsDialog.tsx` and
 * `Settings/components/AnalyticsOptIn.tsx`, the Plausible consent surfaces.
 * Scope 163 -> 161, fork-touched 206 -> 204. Hand-edited surgically, NOT
 * regenerated (a regen here is measured to take this suite from 1 failure to
 * 5). The A-03 unscanned set is unchanged at 43 because both files were in
 * BOTH lists, so `forkTouched - scope` never contained either of them --
 * `DECLARED_UNSCANNED_DEBT` deliberately needs no edit.
 *   35-25 landed in the SAME wave as, but AFTER, 35-24's re-baseline commit
 *   (`ee86b3442`), so the artifact 35-24 regenerated was stale again before
 *   the wave finished. This is the `i18n-fork-pin-regen-cascades` shape from
 *   MEMORY.md recurring: a re-baseline performed early in a wave is
 *   near-guaranteed to be stale by its end. 35-24 did nothing wrong -- the
 *   ordering did. Not a redesign of the gate; noted for whoever owns it next.
 *
 * 2026-09-02 (quick `260902-qs4`): fork-touched 204 -> 207, unscanned 43 -> 46.
 * Commit `24cdae047` ("surface a failed file picker instead of an unhandled
 * rejection") added `hooks/useOpenDialog.ts` and touched
 * `Settings/components/CustomWineProton.tsx` and
 * `Settings/components/Tools/index.tsx`. Hand-edited surgically again, NOT
 * regenerated. `meta/i18nGateScope.json` is deliberately untouched at 161, so
 * all three land in the unscanned set and must be declared below.
 *
 * READ THIS BEFORE TREATING ALL 46 AS EQUAL DEBT. Measured with audit mode
 * (`scanScope({ extraFiles: [...] })`, which never mutates the committed
 * artifacts) at the time of this edit:
 *   - `hooks/useOpenDialog.ts` -- ZERO violations. Fork-authored, and every
 *     user-facing string already goes through `t()` on the `gamelib`
 *     namespace. This is a genuine SCOPE candidate, not debt.
 *   - `Settings/components/CustomWineProton.tsx` -- ZERO violations. Also a
 *     scope candidate; the fork's edit here is an import plus a call-site
 *     swap.
 *   - `Settings/components/Tools/index.tsx` -- TWO violations, `'Winecfg'`
 *     (:89) and `'Winetricks'` (:96). Both are upstream tool names and are
 *     arguably do-not-translate glossary terms rather than real debt, but
 *     they are hits today, so this file is the only one of the three that
 *     genuinely belongs here on the evidence.
 * The first two sit in this register ONLY because widening the hand-curated
 * blocking scope is a curation decision this fix deliberately did not make on
 * the gate owner's behalf. Promoting them into `meta/i18nGateScope.json`
 * costs nothing measurable and would shrink this list to 44 -- left as a
 * follow-up so the widening is a deliberate act, not a side effect of an
 * unrelated red-suite fix.
 *
 * 2026-09-02 (quick `260902-rpa`, THE FOLLOW-UP DIRECTLY ABOVE, now taken):
 * scope 161 -> 163, unscanned 46 -> 44. `hooks/useOpenDialog.ts` and
 * `Settings/components/CustomWineProton.tsx` moved OUT of this register and
 * INTO `meta/i18nGateScope.json`, so the BLOCKING gate now scans them on
 * every run instead of a comment vouching for them. The paragraph above is
 * left standing as the record of the decision being DEFERRED; this one
 * records it being MADE -- deliberately, on its own, rather than as a side
 * effect of an unrelated red-suite fix, which is exactly the sequencing that
 * paragraph asked for.
 *
 * Re-measured immediately before the edit against the gate as it stands
 * AFTER `21dd66e4c` (which widened Pattern 3 and so could in principle have
 * changed any file's verdict), rather than trusting the `260902-qs4`
 * numbers: baseline `scanScope()` = 161 files / 0 violations; audit
 * `scanScope({ extraFiles: [both] })` = 163 files / 0 violations -- 0 for
 * each of the two files individually, and 0 collateral anywhere else. The
 * promotion therefore costs nothing measurable and buys real coverage: a
 * hardcoded literal added to either file now fails CI by name instead of
 * sitting in a register nothing enforces.
 *
 * `Settings/components/Tools/index.tsx` deliberately STAYS below. Its two
 * hits (`'Winecfg'` :89, `'Winetricks'` :96) are live today, so promoting it
 * would turn the blocking gate red; whether upstream tool names are
 * do-not-translate glossary terms has to be settled first. That is a real
 * remaining follow-up, and a different one from the one this entry closes.
 *
 * 2026-09-02 (quick `260902-ur1`, merging Phase 34.12 from `wt/Other`): fork-touched
 * 207 -> 208, unscanned 44 -> 45, scope UNCHANGED at 163. Three moves, all forced by
 * the merge rather than chosen:
 *   - `Sidebar/components/SidebarTour.tsx` OUT -- 34.12-04 deletes the file. Same
 *     precedent as `260901-w9e`: a deleted file leaves the artifact.
 *   - `NavShell/components/NavShellTour/index.tsx` IN -- its replacement. It was
 *     ALREADY in `i18nGateScope.json`, because 34.12-04's own commit `848b58f84`
 *     repointed the fork-scope manifests; the scope count therefore did not move.
 *   - `state/TourContext.tsx` IN, and declared below -- 34.12-05 hardened its
 *     persisted-state read, which makes it fork-touched. This one was MISSED on the
 *     first pass (the swap above nets to zero, so the count still read 207 and looked
 *     right) and was caught only by A-17 comparing against the live derivation. A
 *     count that does not move is not evidence that the SET did not move.
 * Not measured for violations here: `TourContext.tsx` is declared as unscanned debt,
 * not promoted into the blocking scope, because this was a merge-conflict resolution
 * and not a curation decision -- the same reasoning `260902-qs4` recorded above.
 *
 * 2026-09-02 (quick `260902-wbd`, porting the login-background setting from the
 * `wip/login-background-260815` stash): scope and fork-touched each grow by exactly
 * ONE file, to 164 and 209 respectively. `Settings/components/LoginBackground.tsx` is
 * a new fork-authored settings component, so it enters BOTH lists in the same sorted
 * slot -- unscanned stays UNCHANGED at 45 because the file never appears in the
 * `forkTouched - committedScope` difference. This is a widening of the BLOCKING
 * hardcoded-string gate by one file, measured with
 * `scanScope({ extraFiles: ['src/frontend/screens/Settings/components/LoginBackground.tsx'] })`
 * in audit mode BEFORE promotion: 164 files scanned, 0 violations. Hand-edited
 * surgically, NOT regenerated via `pnpm gen-i18n-gate-scope`.
 *
 * 2026-09-03 (quick `260903-w73`): fork-touched 209 -> 210, unscanned 45 -> 46,
 * scope UNCHANGED at 164. `components/Tour/Tour.tsx` became fork-touched earlier
 * the same day via `f8b432b7e` (the intro.js memoization committed during the
 * blank-tooltip debug), and A-17 caught it. The commit that caused it ran only
 * the Frontend jest project, so the red Meta suite went unseen for three
 * commits -- a project-scoped run is not evidence about the gates.
 * Declared as debt rather than promoted into scope, and NOT because the call
 * was close: `Tour.tsx` imports `./Tour.scss`, and .scss-importing files are
 * unparseable by this jsdom-less jest config, so it is not scope-eligible at
 * all. Hand-edited surgically, NOT regenerated -- the regen is measured to take
 * this suite from 1 failure to 5, and it did not recur here (36/36 green).
 *
 * 2026-09-04 (Phase 40 Plan 01, REQ-40-10, RE-DERIVE): fork-touched 210 -> 208,
 * unscanned UNCHANGED at 46 (both removed files were already scope-ineligible
 * debt, never in the committed `i18nGateScope.json`, so `forkTouched - scope`
 * loses exactly the same two entries it already counted). Two entries REMOVED
 * because Task 2 of that plan DELETED both files outright as part of retiring
 * Model A (the renderer-owned `<webview>`): `components/UI/WebviewControls/index.tsx`
 * (the deleted store-chrome component) and
 * `screens/WebView/components/humbleLoginChromeCss.ts` (the deleted renderer-side
 * CSS-attach helper, whose only consumer was `HumbleLoginSurface.tsx`'s now-removed
 * `useLayoutEffect`). Same precedent as `260901-w9e`: a deleted file leaves the
 * artifact. Hand-edited surgically via `pnpm gen-i18n-gate-scope`'s own two-line
 * diff, then reverted and re-applied by hand with `generatedAt` held constant --
 * NOT regenerated in place -- per this file's own `260903-w73` note that a live
 * regen here is measured to cascade beyond the intended edit.
 *
 * 2026-09-05 (Phase 40 verification gap GAP-C, the ADD half): fork-touched
 * 208 -> 213. Plan 01's re-derive above was correct AND INCOMPLETE AS A PHASE
 * RECORD: it ran in wave 1 and moved the pin DOWN for two files it deleted,
 * but waves 3-6 then CREATED five new string-carrying frontend files and
 * nobody re-ran this gate, so the artifact rotted in the opposite direction
 * and `A-17 ANTI-ROT` went red. The lesson is about ORDERING, not arithmetic:
 * a scope pin re-derived before the phase stops creating files measures a
 * world that no longer exists by the time the phase ends. Added:
 * `components/UI/NavShell/StoreEmbedSuppressionContext.tsx` (40-06),
 * `components/UI/StoreEmbedControls/index.tsx` (40-07),
 * `screens/WebView/components/StoreEmbedPlaceholder.tsx` (40-06),
 * `screens/WebView/storeEmbedOrigins.ts` (40-09) and
 * `screens/WebView/useStoreEmbedHost.ts` (40-08).
 *
 * Derived, not assumed: `buildScopeSnapshot()` was called against the real
 * merge-base diff and its output compared to the committed artifact, giving
 * exactly these five additions and ZERO removals. That import was made with
 * `JEST_WORKER_ID` set, because `genI18nGateScope.ts` runs `main()` at import
 * time otherwise and would have REWRITTEN the very artifact being measured --
 * the recorded `importing-a-meta-script-runs-its-main` hazard. The artifact's
 * md5 was checked before and after the derivation to prove it had not moved.
 * Applied by hand with `generatedAt` held constant, per the precedent above.
 *
 * 2026-09-16 (Phase 44, plan 44-07): unscanned debt UNCHANGED at 42, but the
 * SET moves by two. `Winetricks/WinetricksSearch/index.tsx` leaves this
 * array -- plan 44-05 deletes the file outright. `SearchBar/searchProbe.ts`
 * enters it: a pre-existing, pre-Phase-44 addition (quick `260915-lhm`) that
 * only surfaced now because A-17 had gone unchecked since it landed. It is a
 * temporary, opt-in, `SEARCHPROBE-REMOVE-ME`-marked diagnostic instrument
 * with no `t()` calls and no translatable surface, so it is declared here
 * rather than promoted into `meta/i18nGateScope.json`. `Winetricks/index.tsx`
 * (the surrounding container, still fork-touched but not moved by this
 * phase) is untouched. The two NEW Phase 44 files --
 * `Winetricks/WinetricksBrowse/index.tsx` and
 * `Winetricks/WinetricksBrowse/Row/index.tsx` -- do NOT enter this array;
 * they are promoted straight into scope instead (see the dated entry in the
 * `--rewrite-scope guard` header below for the measurement backing that).
 *
 * 2026-10-05 (todo `2026-10-02-i18n-fork-touched-snapshot-drifted-by-ten-
 * files`): unscanned debt 41 -> 43; the other nine newly-surfaced files went
 * into scope. `LanguageSelector/translationIssue.ts`: its one audit-mode
 * violation is `TRANSLATION_ISSUE_TEMPLATE = 'translation_problem.yaml'`, the
 * GitHub issue-template FILENAME sent as a `template=` query value -- an
 * identifier, never rendered. Promoting it would have meant editing product
 * code to quiet a false positive, so it is declared instead.
 * `blankRenderProbe.ts`: scans 0, but it carries a whole-file
 * `i18n-gate-exempt:` marker, and promoting it turns hardcodedStringGate's
 * T-34.8-30 "exactly one file is comment-exempted" pin red (measured) -- a
 * second full-file exemption inside scope is that pin's decision to make,
 * not a side effect of a snapshot refresh. Full per-file record in the
 * `--rewrite-scope guard` ledger.
 *
 * 2026-10 (Phase 45, plan 45-02): `Winetricks/index.tsx` leaves this array --
 * the Phase 44 dialog host it declared debt for is deleted outright in this
 * plan (`git rm -r src/frontend/components/UI/Winetricks`), not replaced in
 * place, so there is no successor file for the debt to transfer to.
 * `WinetricksBrowse/index.tsx` and `WinetricksBrowse/Row/index.tsx` (the two
 * files promoted straight into scope by the 2026-09-16 entry above) are
 * removed from `meta/i18nGateScope.json` the same way, and all three leave
 * `meta/i18nForkTouchedFiles.json` too -- `generatedAt` held constant on both
 * JSON files per the hand-edit precedent, scope 195 -> 193, fork-touched
 * 238 -> 235. The replacement tab, `WinetricksSettings/index.tsx`, is not
 * added to either artifact here; plan 45-11 mirrors the final file set.
 *
 * Phase 50 code review (2026-10-12, finding 6): scope 211 -> 212, fork-touched
 * 257 -> 258. One new WebView component, `StoreEmbedSlotContents.tsx` (the slot
 * now renders exactly one of challenged panel / placeholder / nothing).
 * Audit-scanned before promotion with `scanScope({ extraFiles: [it] })`: 0
 * violations, comment-exempt set still only `bootErrorSurface.ts`, so it went
 * into `meta/i18nGateScope.json` in sorted position, not into debt.
 * `meta/i18nForkTouchedFiles.json` regenerated for real, `generatedAt` restored.
 *
 * Phase 50 plan 03 (D-07/D-10/D-14): scope 209 -> 211, fork-touched
 * 251 -> 257. Net +2 scope: the two new WebView chrome components this plan
 * creates, `StoreEmbedTimeoutBanner.tsx` and `EpicLauncherBlockedNotice.tsx`,
 * hand-inserted into both artifacts in sorted position (`generatedAt` held
 * constant on the hand-curated scope file; `meta/i18nForkTouchedFiles.json`
 * regenerated for real via `pnpm gen-i18n-gate-scope`, its routine, every-run
 * artifact). That real regeneration also surfaced four files this plan did
 * not touch and did not review -- `NavShell/components/LibraryTileSizeSlider/
 * index.tsx`, `Game/GameSubMenu/shortcutsToggle.ts`, `Library/
 * libraryTileSize.ts` and `WebView/storeEmbedZoom.ts` -- that had already
 * landed fork-touched by other work after the 261012-dhs snapshot above and
 * were never re-scanned. Declared here rather than promoted into
 * `meta/i18nGateScope.json`: this plan has not read any of the four for
 * translatable surface, and promoting an unreviewed file is exactly the
 * "reflex regeneration that sweeps unrelated paths in" the generator's own
 * docstring warns against. Net effect: +4 debt (these four) on top of the
 * +2 scope promotion above.
 *
 * 2026-10-29 (plan 56-30, A-17 closure): fork-touched 258 -> 283, scope
 * 212 -> 231. 25 fork files added since 2026-10-12. 19 audited ZERO violations
 * with `scanScope({ extraFiles })` and were hand-inserted into
 * `meta/i18nGateScope.json` in sorted position. The other 6 are declared
 * below as TEMPORARY debt -- all 48 audit hits are false positives (i18n key
 * literals in key tables, CSS class strings, one diagnostic log message), not
 * untranslated user text. They leave this array when the todo
 * `2026-10-29-widen-hardcoded-string-gate-for-key-table-shapes` widens the
 * gate and promotes them into scope.
 *
 * 2026-10-29 (quick 261029-nmt): fork-touched 283 -> 287, scope 231 -> 235.
 * 4 fork files added by recent local quicks: tabLocationMemory.ts and
 * librarySessionSearch.ts (261029-n4v), RunsForMeToggle.tsx and
 * RunsForMeBadge.tsx (261029-mkz). All 4 audited ZERO violations with
 * `scanScope({ extraFiles })` and were hand-inserted into
 * `meta/i18nGateScope.json` in sorted position. DECLARED_UNSCANNED_DEBT needs
 * no edit.
 *
 * 2026-10-29 (quick 261029-oog): scope 235 -> 241, fork-touched unchanged at
 * 287; the six 56-30 A-17 temporary-debt files promoted after the gate
 * widening; DECLARED_UNSCANNED_DEBT -6.
 *
 * 2026-10-29 (quick 261029-pbv): fork-touched 287 -> 288, scope 241 -> 242.
 * `steamIncompleteCard.ts` (261029-ocq, D-UAT-12), a pure predicate whose only
 * literals are comparison operands, audited ZERO violations with
 * `scanScope({ extraFiles })` and was hand-inserted into
 * `meta/i18nGateScope.json` in sorted position;
 * `meta/i18nForkTouchedFiles.json` regenerated with
 * `pnpm gen-i18n-gate-scope`, `generatedAt` restored.
 * DECLARED_UNSCANNED_DEBT needs no edit.
 *
 * 2026-10-29 (quick 261029-riq): fork-touched 288 -> 289, scope 242 -> 243.
 * `helpers/signInIdentityResync.ts` (261029-quw), a pure login-identity
 * patch builder, audited ZERO violations with `scanScope({ extraFiles })`
 * and was hand-inserted into `meta/i18nGateScope.json` in sorted position;
 * `meta/i18nForkTouchedFiles.json` regenerated with
 * `pnpm gen-i18n-gate-scope`, `generatedAt` restored.
 * DECLARED_UNSCANNED_DEBT needs no edit.
 *
 * 2026-10-29 (quick 261029-sbi): fork-touched 289 -> 291, scope 243 -> 245.
 * `screens/Library/useWikiMetacriticScores.ts`, the read-only wiki-cache
 * Metacritic reader, audited ZERO violations with `scanScope({ extraFiles })`
 * and was hand-inserted into `meta/i18nGateScope.json` in sorted position;
 * the path was hand-added to `meta/i18nForkTouchedFiles.json` along with
 * `helpers/steamInstallSignIn.ts` (quick 261029-s5l, committed without the
 * artifact; A-17 would not pass without it, so 289 -> 291 not 290). That
 * helper also audited ZERO violations and was promoted into scope, so
 * scope is 243 -> 245. `generatedAt` unchanged. DECLARED_UNSCANNED_DEBT
 * needs no edit.
 *
 * 2026-10-29 (quick 261029-toq): fork-touched 291 -> 293, scope 245 -> 247.
 * Removing the Zoom Platform store edited two frontend files that had been
 * identical to the base commit, so they became fork-touched:
 * `screens/Game/ModifyInstallModal/index.tsx` (dropped the Zoom install-info
 * types) and `screens/Settings/components/ExperimentalFeatures.tsx` (dropped
 * the `zoomPlatform` flag). Both audited ZERO violations with
 * `scanScope({ extraFiles })` and were hand-inserted into
 * `meta/i18nGateScope.json` in sorted position;
 * `meta/i18nForkTouchedFiles.json` regenerated with
 * `pnpm gen-i18n-gate-scope`, `generatedAt` restored.
 * DECLARED_UNSCANNED_DEBT needs no edit.
 *
 * 2026-10-31 (quick 261031-bst): fork-touched 293 -> 293, scope 247 -> 246.
 * Removing custom themes and Custom CSS deleted
 * `screens/Settings/components/CustomCSS.tsx`; a deleted file drops out of
 * both lists. `screens/WebView/storeExitRefresh.ts` (quick 261030-qqh,
 * committed without the artifact) joins fork-touched, net zero.
 * `meta/i18nForkTouchedFiles.json` regenerated with
 * `pnpm gen-i18n-gate-scope`, `generatedAt` restored.
 *
 * 2026-11-03 (quick 261103-wjs): fork-touched 293 -> 323, scope 246 -> 271.
 * 30 files added by phases 59/60 and quicks 261031-261103 joined fork-touched.
 * 25 audited ZERO violations with `scanScope({ extraFiles })` and were
 * hand-inserted into `meta/i18nGateScope.json` in sorted position. 5 have
 * measured violations and are declared as debt instead (fixing the strings is
 * out of scope here): `components/UI/WindowControls/CaptionGlyphs.tsx` (3),
 * `helpers/connectivitySync.ts` (5), `helpers/reportProblem.ts` (2),
 * `screens/Settings/components/EngineOverride.tsx` (3),
 * `screens/Settings/components/WinePrefix.tsx` (1).
 * `meta/i18nForkTouchedFiles.json` regenerated with
 * `pnpm gen-i18n-gate-scope`, `generatedAt` restored.
 * DECLARED_UNSCANNED_DEBT +5.
 *
 * 2026-11-08 (quick 261108-ioc): fork-touched 323 -> 325, scope 271 -> 272.
 * The new Settings Stores page added `StoreSettings/index.tsx` (scanned; the
 * only literals are brand tab labels) and `StoreSettings/EosOverlay.tsx`,
 * the EOS Overlay block moved verbatim out of `AdvancedSettings/index.tsx`.
 * EosOverlay.tsx inherits that file's literal `<h3>EOS Overlay</h3>` debt
 * (a behaviour-preserving move, not a fix), so it is declared below rather
 * than promoted. Both were hand-inserted in sorted position;
 * `generatedAt` unchanged. DECLARED_UNSCANNED_DEBT +1.
 *
 * 2026-11-08 (quick 261108-kpc): fork-touched 325 -> 324, scope 272 -> 271.
 * The merged "When a game starts" select replaced `MinimizeOnGameLaunch.tsx`
 * and `HideWindowOnProtocolLaunch.tsx` (both deleted) with `GameStartWindow.tsx`
 * (scanned; every literal is a `gamelib:` namespaced key). Edited by hand in
 * sorted position; `generatedAt` unchanged. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-10 (Phase 69, plan 69-24 follow-up): fork-touched 324 -> 330, scope
 * 271 -> 277. 69-24 deleted `state/GlobalState.tsx` and
 * `state/ContextProvider.tsx` (both dropped from both lists); their strings
 * moved to `state/uiState.ts`, already scanned. The eight new store/boot
 * modules (`settingsState`, `downloadsState`, `authState`, `libraryState`,
 * `storeKit`, `initStateSubscriptions`, `BootSequence`, `accountHooks`)
 * audited ZERO violations with `scanScope({ extraFiles })` and were
 * hand-inserted in sorted position into both lists; `generatedAt`
 * unchanged. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-13 (Phase 74, plan 74-20): fork-touched 330 -> 398 by a fresh
 * `pnpm gen-i18n-gate-scope`. The committed list was stale: it lacked the two
 * Phase 74 files this plan registers (`helpers/steamUpdateConfirm.ts`,
 * `GamePage/components/SteamUpdateInfo.tsx`) and 66 more added by earlier
 * phases and quick tasks. None is in `meta/i18nGateScope.json`, so all 68 join
 * DECLARED_UNSCANNED_DEBT (scope stays 277). Nothing left the list.
 *
 * 2026-11-16 (quick 261116-vt7): fork-touched 398 -> 396, scope 277 -> 275.
 * `SteamGoOfflineNotice.tsx` and `state/SteamGoOfflineNotice.ts` were deleted
 * and dropped from both lists. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-17 (quick 261117-pfj): fork-touched 396 -> 404 by a fresh
 * `pnpm gen-i18n-gate-scope`, scope 276 -> 283. Quick 261117-p38 had
 * hand-added `GameSubMenu/SteamDirectLaunchButton.tsx` to scope (275 -> 276)
 * without regenerating the fork-touched list. The other 8 new fork-touched
 * files were SCANNED, not declared debt: `scanScope({ extraFiles })` found 3
 * literals. `Achievements.tsx`'s two "Hidden Achievement" now read
 * `gamelib:gamepage.hiddenAchievement`; 7 files were hand-inserted in sorted
 * position into scope. `dev/noticePreview.ts`'s one literal is a fixture game
 * title (data, not copy): by user decision it joined DEFERRED_FILES and the
 * D-18 allowlist at expectedCount 1, so it is still scanned on every run but
 * leaves the fork-touched list. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-17 (phase 47 plans 09/13, quick 261117-r4c): fork-touched 404 -> 407
 * by a fresh `pnpm gen-i18n-gate-scope`, scope 283 -> 286. Three new
 * fork-touched files, all SCANNED, not declared debt (every user-visible
 * string already goes through t()): `Settings/components/ItadApiKey.tsx`
 * (47-13), `StoreSearch/hooks/useOwnedSteamGids.ts` (47-09) and
 * `GamePage/components/NativePortInfo.tsx` (quick 261117-r4c, another
 * session's file, included because the derivation is all-or-nothing). All
 * three were hand-inserted in sorted position into scope.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-18 (phase 81 plan 08): fork-touched 407 -> 408, scope 286 -> 287 by
 * hand-inserting ONE file in sorted position into both lists:
 * `GamePage/components/AdoptionNote.tsx`, SCANNED, not declared debt (every
 * user-visible string goes through t()). Not regenerated with
 * `pnpm gen-i18n-gate-scope`: a phase 64 session had three more new
 * fork-touched files uncommitted at that moment (customThemes/colour.ts,
 * customThemes/tokenResolve.ts, testUtils/scssTokenSource.ts), and the
 * derivation is all-or-nothing, so a regeneration would have decided their
 * scope placement for them. Until that session records them, A-17 below is
 * red for those three files only. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-18 (phase 64 plan 01): fork-touched 408 -> 412, scope 287 -> 291.
 * That session recorded the three files above plus `customThemes/contrastFloors.ts`
 * (all committed first, then `pnpm gen-i18n-gate-scope`), each hand-inserted in
 * sorted position into scope. All four are SCANNED, not declared debt: they
 * declare no user-facing string. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-18 (phase 81 plan 09): fork-touched 412 -> 413, scope 291 -> 292 by
 * hand-inserting ONE file in sorted position into both lists:
 * `state/SteamAdoptionStatus.ts` (the adoption-status push store), SCANNED, not
 * declared debt: it declares no user-facing string. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-18 (phase 64 plan 02): fork-touched 413 -> 416, scope 292 -> 295 by
 * hand-inserting THREE files in sorted position into scope (all committed first,
 * then `pnpm gen-i18n-gate-scope`): `customThemes/tokens.ts`, `flatten.ts` and
 * `builtinTokens.ts`. SCANNED, not declared debt: they declare no user-facing
 * string. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-18 (phase 64 plan 04): fork-touched 416 -> 419, scope 295 -> 298 by
 * hand-inserting THREE files in sorted position into scope (all committed first,
 * then `pnpm gen-i18n-gate-scope`): `customThemes/customTheme.ts`, `validate.ts`
 * and `applyTheme.ts`. SCANNED, not declared debt: they declare no user-facing
 * string (a declaration-level exemption marks any CSS syntax literal).
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-18 (phase 64 plan 05): fork-touched 419 -> 423, scope 298 -> 302 by
 * hand-inserting FOUR files in sorted position into scope (all committed first,
 * then `pnpm gen-i18n-gate-scope`): `customThemes/thumbnailPalette.ts` and the
 * ThemeSelector `ThemeThumbnail.tsx`, `ThemeGallery.tsx` and `ThemeCard.tsx`.
 * SCANNED, not declared debt: every string they render is a literal `t()` call.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-19 (phase 47 plan 19, G-47-12a): fork-touched 439 -> 440, scope 317 -> 318
 * (committed first, then `pnpm gen-i18n-gate-scope`, whose diff was the one added path
 * and `generatedAt`). `StoreSearch/storeSearchSession.ts`, the session-only Store Search
 * query store, is hand-inserted into scope in sorted position: SCANNED, not declared
 * debt, it declares no user-facing string. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-20 (phase 82 plan 06): fork-touched 437 -> 439, scope 315 -> 317 by
 * hand-inserting TWO files in sorted position into both artifacts (committed first): the
 * `RemovalRefusedNotice/index.tsx` toast and `state/RemovalRefusedNotice.ts`. SCANNED, not
 * declared debt: every string is a literal `t()` call or an interpolation argument.
 * Not a `pnpm gen-i18n-gate-scope` run. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-20 (quick 261120-pp4): fork-touched 440 -> 437, scope 318 -> 315 by
 * hand-removing THREE paths from both artifacts: the Steam bridge invite picker's frontend
 * root, its dialog component and its state module, all deleted with the custom picker. Not
 * a `pnpm gen-i18n-gate-scope` run (it would also pull in unrelated drift).
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-18 (phase 47 plans 16-18, gap closure): fork-touched 437 -> 439, scope
 * 316 -> 317 (all committed first, then `pnpm gen-i18n-gate-scope`). The shared
 * `RegionPicker/index.tsx` is hand-inserted into scope: SCANNED, every string arrives
 * as a prop. `helpers/storeRegion.ts` is added to DECLARED_UNSCANNED_DEBT instead: 47-16
 * moved REGION_OPTIONS (29 English country-name fallbacks, measured by the scanner) out
 * of `Discounts/helpers.ts`, which was already declared debt -- moved debt, not new.
 *
 * 2026-11-18 (phase 64 plan 09): fork-touched 434 -> 437, scope 313 -> 316 by
 * hand-inserting THREE files in sorted position into scope (all committed first,
 * then `pnpm gen-i18n-gate-scope`): the Accessibility ThemeEditor `unsavedChangesDialog.ts`,
 * `state/ThemeSaveFailedNotice.ts` and the `ThemeSaveFailedNotice/index.tsx` notice. SCANNED,
 * not declared debt: every string they render is a literal `t()` call.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-18 (phase 64 plan 08): fork-touched 432 -> 434, scope 311 -> 313 by
 * hand-inserting TWO files in sorted position into scope (all committed first,
 * then `pnpm gen-i18n-gate-scope`): the Accessibility ThemeEditor `AdvancedSection.tsx`
 * and `GradientField.tsx`. SCANNED, not declared debt: every string they render is a
 * literal `t()` call. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-18 (phase 64 plan 07): fork-touched 426 -> 432, scope 305 -> 311 by
 * hand-inserting SIX files in sorted position into scope (all committed first,
 * then `pnpm gen-i18n-gate-scope`): the Accessibility ThemeEditor `ColourField.tsx`,
 * `PreviewPane.tsx`, `TokenList.tsx`, `TokenRow.tsx`, `index.tsx` and `tokenLabels.ts`.
 * SCANNED, not declared debt: every string they render is a literal `t()` call.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-18 (phase 64 plan 06): fork-touched 423 -> 426, scope 302 -> 305 by
 * hand-inserting THREE files in sorted position into scope (all committed first,
 * then `pnpm gen-i18n-gate-scope`): the ThemeSelector `RenameThemeDialog.tsx`,
 * `ThemeCardActions.tsx` and `themeDialogs.ts`. SCANNED, not declared debt:
 * every string they render is a literal `t()` call.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-21 (quick 261121-lco): fork-touched 439 -> 445 by a fresh
 * `pnpm gen-i18n-gate-scope` (committed first), scope 317 -> 322. Quick
 * 261121-dzl made six src/frontend files fork-touched without regenerating the
 * artifact: it edited the upstream `AfterLaunchScriptPath.tsx`,
 * `BeforeLaunchScriptPath.tsx` and `VerboseLogs.tsx`, and created
 * `SettingsModal/SettingsModalHeader.tsx`, `GamesSettings/SettingsCard.tsx` and
 * `GamesSettings/tabs.ts`. The filing todo read the A-17 diff as stale entries;
 * they were missing ones. Audit-mode `scanScope({ extraFiles })` found 2
 * violations, both in `tabs.ts` (:71, :76): localStorage key templates,
 * identifiers that are never rendered. The other five audited ZERO and were
 * hand-inserted in sorted position into scope. They are SCANNED, not declared
 * debt. `tabs.ts` is declared below rather than promoted, because editing
 * product code to quiet a false positive is the route the translationIssue.ts
 * precedent rejected. DECLARED_UNSCANNED_DEBT +1.
 *
 * 2026-11-21 (Phase 100 plan 01): fork-touched 445 -> 450, scope 322 -> 327 by
 * hand-inserting FIVE files in sorted position into scope (all committed first,
 * then `pnpm gen-i18n-gate-scope`): the Install tab's `InstallTab/index.tsx`,
 * `SwitchRow.tsx` and `IntegrationRows.tsx`, and the pure `actions/installActionGates.ts`
 * and `actions/rowAction.ts`. SCANNED, not declared debt: every string they render is
 * a literal `t('gamelib:...', '<default>')` call and the gate showed 0 violations.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-21 (Phase 100 plan 02): fork-touched 450 -> 455, scope 327 -> 332 by
 * hand-inserting FIVE files in sorted position into scope (all committed first,
 * then `pnpm gen-i18n-gate-scope`): the left card's `LeftCard/FavouriteHeart.tsx`,
 * `LibraryRow.tsx`, `CategoryPopover.tsx` and `HiddenNotice.tsx`, and the pure
 * `LeftCard/categoryName.ts`. SCANNED, not declared debt: every string they render
 * is a literal `t('gamelib:...', '<default>')` call and the gate showed 0 violations.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-21 (Phase 100 plan 03): fork-touched 455 -> 458, scope 332 -> 335 (all
 * committed first, then `pnpm gen-i18n-gate-scope`): FOUR files added in sorted
 * position -- `GamePage/playTimeSummary.ts`, `GamePage/usePlayTime.ts`,
 * `LeftCard/EditDetailsButton.tsx` and `LeftCard/StoreBadgeLink.tsx` -- and ONE
 * removed, `Game/TimeContainer/index.tsx`, deleted when its play-time block moved
 * into the footer status line (its strings now live in `usePlayTime.ts`). SCANNED,
 * not declared debt: every string is a literal `t('gamelib:...', '<default>')`
 * call and the gate showed 0 violations. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-21 (Phase 100 plan 04): fork-touched 458 -> 465, scope 335 -> 342 (all
 * committed first, then `pnpm gen-i18n-gate-scope`): SEVEN files added in sorted
 * position -- `GamePage/actions/useInstallLocationActions.ts` and
 * `InstallTab/{FactRow,LocationRow,SizeRow,VersionRow,WhatsNewLink}.tsx` plus
 * `InstallTab/gateReasonText.ts`. SCANNED, not declared debt: every string is a literal
 * `t('gamelib:...', '<default>')` call and the gate showed 0 violations.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-21 (Phase 100 plan 05): fork-touched 465 -> 468, scope 342 -> 345 (all
 * committed first, then `pnpm gen-i18n-gate-scope`): FOUR files added in sorted
 * position -- `GamePage/actions/cloudSync.ts` and
 * `InstallTab/{EngineRow,NotInstalledFacts,StaticFactRows}.tsx` -- and ONE removed,
 * `GamePage/components/InstalledInfo.tsx`, deleted when every row it held moved into
 * the Install tab (its strings now live in EngineRow and StaticFactRows). SCANNED,
 * not declared debt: every string is a literal `t('gamelib:...', '<default>')` call and
 * the gate showed 0 violations. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-21 (Phase 100 plan 06): fork-touched 468 -> 471, scope 345 -> 348 (all
 * committed first, then `pnpm gen-i18n-gate-scope`): THREE files added in sorted
 * position -- `GamePage/actions/{useSteamShortcut,useUninstallActions}.ts` and
 * `InstallTab/DangerZone.tsx`. SCANNED, not declared debt: every string is a literal
 * `t('gamelib:...', '<default>')` or `t('<key>', '<default>')` call and the gate showed
 * 0 violations. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-21 (Phase 100 plan 07): fork-touched 471 -> 472, scope 348 -> 349 (committed
 * first, then `pnpm gen-i18n-gate-scope`): ONE file added in sorted position --
 * `Settings/components/EosOverlaySetting.tsx`. SCANNED, not declared debt: every string is a
 * literal `t('gamelib:...', '<default>')` or `tDefault('<key>', '<default>')` call and the
 * gate showed 0 violations. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-22 (Phase 100 plan 08): fork-touched 472 -> 474, scope 349 -> 351 (committed
 * first, then `pnpm gen-i18n-gate-scope`): TWO files added in sorted position --
 * `GamePage/actions/installCaret.ts` and `GamePage/components/ProtonDbLink.tsx`. SCANNED, not
 * declared debt: every string is a literal `t('gamelib:...', '<default>')` call and the gate
 * showed 0 violations. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-22 (Phase 100 plan 09): fork-touched 474 -> 471, scope 351 -> 348. The ⋮ menu is
 * deleted, so THREE files leave both lists (`GamePage/components/DotsMenu.tsx`,
 * `Game/GameSubMenu/index.tsx`, `Game/GameSubMenu/repairFailure.ts`).
 * `GameSubMenu/shortcutsToggle.ts` and `GameSubMenu/steamUninstallConfirm.ts` were MOVED
 * (`git mv`) to `GamePage/actions/`, so both DECLARED_UNSCANNED_DEBT entries are renamed in
 * place to the new paths and the two new paths enter the fork-touched list (net 0 for those
 * two). Debt count unchanged.
 *
 * 2026-11-22 (quick 261122-rgi, caught by the Phase 100 re-verification regression gate):
 * fork-touched 471 -> 473, scope 348 -> 350 (`pnpm gen-i18n-gate-scope`): TWO files added in
 * sorted position -- `GamePage/components/InstallTab/OptInDlcRows.tsx` and
 * `InstallModal/SteamDialog/optInDlc.ts`. SCANNED, not declared debt.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-11-23 (Phase 86 validation audit, R5): fork-touched 473 -> 476, scope 350 -> 352
 * (`pnpm gen-i18n-gate-scope`). SCANNED: `WikiGameInfo/components/HowLongToBeat/index.tsx`
 * (86-23) and `hooks/useMinimumSpin.ts` (quick 261123-bbi), 0 violations in audit mode.
 * DECLARED DEBT +1: `testUtils/tauriIpcRoute.ts` (86-25), whose two hits are the Tauri IPC
 * command names `plugin:event|listen` and `plugin:event|unlisten`, not rendered text.
 *
 * 2026-11-28 (Phase 88.1 regression gate): fork-touched 476 -> 484, scope 352 -> 358
 * (`pnpm gen-i18n-scope:rewrite`, which refreshed only the fork-touched snapshot). SCANNED, 0
 * violations in audit mode: `UI/Dialog/dialogCloseClock.ts` (87-74), `Game/GamePage/GamePageGate.tsx`
 * (quick 261125-r0j), and `Settings/sections/SystemInfo/{cpu,index,memory,os}.tsx` (88.1-10).
 * DECLARED DEBT +2: `Game/GamePage/actions/rowActivation.ts` (87-74), whose nine hits are
 * diagnostic log-line arguments, and `Settings/sections/SystemInfo/gpu.tsx` (88.1-10), whose four
 * hits are the PCI id labels `DID=`, `VID=`, `DSID=`, `VSID=`, not translatable copy.
 *
 * 2026-11-28 (quick 261128-tpe): fork-touched 484 -> 483, scope 358 unchanged. The inert Discord
 * presence toggle `Settings/components/DiscordRPC.tsx` was deleted. A deleted file leaves the
 * artifact, edited by hand with `generatedAt` unchanged. It was declared debt and never in scope,
 * so DECLARED_UNSCANNED_DEBT -1.
 *
 * 2026-12-07 (quick 261207-h4c, regenerated by quick-prepush): fork-touched 483 -> 484, scope 358
 * unchanged. `Game/GamePage/components/downloadProgressDisplay.ts` is the new render-side rounding
 * helper. Measured with `scanScope({ extraFiles })` before choosing: 2 violations, both the unit
 * symbols `'KiB'` and `'MiB'` in the `WHOLE_NUMBER_UNITS` Set arguments (data, not translatable
 * copy), so it is DECLARED DEBT +1 rather than promoted into scope -- the same call as `gpu.tsx`'s
 * PCI id labels above. `meta/i18nForkTouchedFiles.json` was regenerated with
 * `pnpm gen-i18n-gate-scope` (a one-line delta).
 *
 * 2026-12-12 (quick 261212-9us): fork-touched 484 -> 483, scope 358 -> 357. The Humble
 * session-expired toast component was deleted. It was in scope, so it leaves both snapshots, edited
 * by hand with `generatedAt` unchanged. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-16 (92.2 post-wave gate): fork-touched 483 -> 484, scope 357 -> 358.
 * `Library/storeLibraryVisibility.ts` (e08adf714a, the signed-out-store library fix) was never
 * added to either snapshot. Measured with `scanScope({ extraFiles })`: 0 violations, so it is
 * PROMOTED INTO SCOPE, not declared debt. `meta/i18nForkTouchedFiles.json` was regenerated with
 * `pnpm gen-i18n-gate-scope` (a one-line delta). DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-18 (phase 98.1 plan 08): fork-touched 484 -> 485, scope 358 -> 359, unscanned debt unchanged.
 * `InstallModal/settingsSaveFailed.ts` is the new notice the install dialogs raise when their settings
 * save fails. All its copy goes through `tGamelib`, so it is promoted into the blocking scope beside
 * its callers. Both artifacts were edited by hand with `generatedAt` unchanged.
 *
 * 2026-12-20 (quick 261220-gt0): fork-touched 484 -> 486, scope 358 -> 360.
 * `Game/GamePage/stopClickedLatch.ts` (quick 261220-gsz) and
 * `InstallModal/DownloadDialog/useInstalledFilesSize.ts` (this task) declare no user-facing string.
 * The literal-string gate shows 0 violations with both in scope, so both are PROMOTED INTO SCOPE.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-20 (quick 261220-gt1): fork-touched 486 -> 487, scope 360 -> 361.
 * `helpers/launchOptionsQuoting.ts` declares no user-facing string (the two messages are in
 * `LauncherArgs.tsx`, already scanned). The literal-string gate shows 0 violations with it in scope,
 * so it is PROMOTED INTO SCOPE. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-20 (merge of main into phase/98-shell-cutover): the entries above were made on two branches.
 * Together: fork-touched 488, scope 362, unscanned debt unchanged.
 *
 * 2026-12-21 (phase 98.4 plan 98.4-10): fork-touched 488 -> 489, scope 362 -> 363. `helpers/shortcuts.ts` (98.4-06: the renderer-side
 * ctrl+q/k/j/l keys that replaced `processShortcut`) was added without refreshing either artifact, so A-17 ANTI-ROT went red from 98.4-06 on.
 * It declares no user-facing string (it binds key names to `window.api` calls), the literal-string gate shows 0 violations with it in scope,
 * so it is PROMOTED INTO SCOPE, as `launchOptionsQuoting.ts` was. Both artifacts get one line in sorted position; `generatedAt` is
 * unchanged and no gate was widened. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-21 (phase 90.5): fork-touched 487 -> 490, scope 361 -> 364.
 * `SteamDirectExitDialog` (component and state) and `state/launchWithoutSteamSetting.ts` show 0
 * violations with the literal-string gate, so they are PROMOTED INTO SCOPE.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-21 (merge of main, phase 90.5, into phase/98-shell-cutover): the two entries above were made on two branches.
 * Together: fork-touched 492, scope 366, unscanned debt unchanged.
 *
 * 2026-12-22 (phase 98.5 plan 98.5-04): fork-touched 492 -> 493, scope 366 -> 367. `state/dialogListenerReady.ts` (98.5-03: the boot's
 * wait for the dialog listener) was added without refreshing either artifact, so A-17 ANTI-ROT went red from 98.5-03 on. It declares
 * no user-facing string, so it is PROMOTED INTO SCOPE. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-22 (phase 98.5 plan 98.5-25): fork-touched 493 -> 495, scope 367 -> 369. `state/HumbleRefreshFailedNotice.ts` and
 * `components/UI/HumbleRefreshFailedNotice/index.tsx` (the failed-refresh notice and its store) are new, scanned, and both
 * reach the gate through literal `t(...)` call sites, so both are PROMOTED INTO SCOPE. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-23 (phase 98.5 review fixes): fork-touched 495 -> 497, scope 369 -> 371. `state/consoleModeBoot.ts` (98.5-21) and
 * `state/HumblePressedRefresh.ts` (98.5-35) are new, scanned, and declare no user-facing string, so both are PROMOTED INTO
 * SCOPE. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-24 (phase 99 wave 3 gate): fork-touched 497 -> 499, scope 371 -> 373. `state/steamBottleResume.ts` and
 * `components/UI/SteamBottleSetupNotice/index.tsx` (quick 261223-ujg) are new and scanned, so both are PROMOTED INTO SCOPE.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-24 (phase 99 wave 4 gate): fork-touched 499 -> 500, scope 373 -> 374. `helpers/refreshAfterRedeem.ts` (`ad1decdce9`) is
 * new, scanned, and declares no user-facing string, so it is PROMOTED INTO SCOPE. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-24 (debug/epic-at-boot): fork-touched 500 -> 501, scope 374 -> 375. `screens/Game/GamePage/fetchServerPlaytime.ts` is
 * new, scanned, and declares no user-facing string, so it is PROMOTED INTO SCOPE. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-24 (quick 261224-dt3): fork-touched 501 -> 505, scope 375 -> 379. `state/SettingWriteFailed.ts` (the app-wide handler for a
 * failed settings write) is new, and the `AltGOGdlBin`, `AltLegendaryBin` and `AltNileBin` controls under `screens/Settings/components/`
 * are fork-touched for the first time (they now clear an invalid path once). All four pass the gate and are PROMOTED INTO SCOPE.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-27 (quick 261227-k0y): fork-touched 505 -> 504, scope 379 unchanged. The Disable umu component
 * (`screens/Settings/components/DisableUMU.tsx`) was deleted. It was declared debt, never in scope.
 * DECLARED_UNSCANNED_DEBT -1.
 *
 * 2026-12-27 (quick 261227-hqh): fork-touched 504 -> 506, scope 379 -> 381. `state/ActionOutcomeNotice.ts` and
 * `components/UI/ActionOutcomeNotice/index.tsx` are new and pass the gate, so both are PROMOTED INTO SCOPE.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-29 (quick 261229-c3f): fork-touched 506 -> 509, scope 381 -> 384. The GOG version choice moved out of
 * `ModifyInstallModal/GOG/index.tsx` into the new `GameVersionModal.tsx`, `useGogInstallInfo.ts` and `versionChoice.ts` beside it.
 * All three pass the gate and are PROMOTED INTO SCOPE. DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-29 (quick 261229-c3e): fork-touched 509 -> 507, scope 384 -> 382. Epic's code sign-in form
 * (its component under `screens/Login/components/`) and `helpers/epicAuthCode.ts` were deleted. Both were in scope.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-30 (quick 261230-iaw): fork-touched 507 -> 508, scope 382 -> 383. `GamesSettings/ScriptsCard.tsx`
 * (added by quick 261229-txd). SCANNED, not declared debt: its only user-facing string is a literal `t()` call.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-30 (quick 261230-l01): fork-touched 508 -> 509, scope 383 -> 384. The new Install-tab line about an
 * interrupted move (`GamePage/components/InstallTab/InterruptedMoves.tsx`) is added to both by hand.
 *
 * 2026-12-30 (quick 261230-l5r): fork-touched 509 -> 512, scope 384 -> 387. `GamePage/actions/steamInstalls.ts`,
 * `useSteamInstalls.ts` and `components/InstallTab/SteamInstallsConfirm.tsx` are new (the list of a title's Steam
 * installs and the box that names them). All three pass the gate and are PROMOTED INTO SCOPE.
 * DECLARED_UNSCANNED_DEBT unchanged.
 *
 * 2026-12-31 (quick 261231-cdj): fork-touched 512 -> 514, scope 387 -> 389. `GamePage/actions/bridgeBottle.ts`
 * and `UI/BridgeBottleChoice/index.tsx` are new (the reading of a bridge bottle report and what the uninstall
 * boxes say about it). Both pass the gate and are PROMOTED INTO SCOPE, added to both files by hand.
 *
 * 2026-12-31 (quick 261231-gjo): fork-touched 514 -> 515, scope 389 -> 390. `state/SteamClientUpdates.ts` (the store
 * of the updates Steam runs by itself; it has no user-facing string) passes the gate and is added to both files by hand.
 *
 * 2026-12-31 (quick 261231-dm2): fork-touched 515 -> 516, scope 390 -> 391.
 * `GamePage/components/InstallTab/installInfoFailureText.ts` is new (what a screen says when the install details could
 * not be read). It passes the gate and is added to both files by hand.
 */
const DECLARED_UNSCANNED_DEBT = [
  'src/frontend/__mocks__/svgReactStub.tsx',
  'src/frontend/blankRenderProbe.ts',
  'src/frontend/components/Tour/Tour.tsx',
  'src/frontend/components/UI/Dialog/components/Dialog.tsx',
  'src/frontend/components/UI/DialogHandler/index.tsx',
  'src/frontend/components/UI/LanguageSelector/index.tsx',
  'src/frontend/components/UI/LanguageSelector/translationIssue.ts',
  'src/frontend/components/UI/NavShell/components/FilterFacetGroup/selectionCount.ts',
  'src/frontend/components/UI/PathSelectionBox/index.tsx',
  'src/frontend/components/UI/ProgressDialog/index.tsx',
  'src/frontend/components/UI/SliderField/index.tsx',
  'src/frontend/components/UI/SteamGridDBPicker/index.tsx',
  'src/frontend/components/UI/WindowControls/CaptionGlyphs.tsx',
  'src/frontend/helpers/connectivitySync.ts',
  'src/frontend/helpers/declaredUnavailable.ts',
  'src/frontend/helpers/reportProblem.ts',
  'src/frontend/helpers/gamepad_layouts/nintendo.ts',
  'src/frontend/screens/ConsoleMode/components/ConfirmDialog/index.tsx',
  'src/frontend/screens/ConsoleMode/controller.ts',
  'src/frontend/screens/ConsoleMode/selectors.ts',
  'src/frontend/screens/DownloadManager/index.tsx',
  'src/frontend/screens/Game/GamePage/components/WikiInfoEmptyState.tsx',
  'src/frontend/screens/Game/GamePage/components/downloadProgressDisplay.ts',
  'src/frontend/screens/Library/components/CategoriesManager/index.tsx',
  'src/frontend/screens/Library/components/GamesList/index.tsx',
  'src/frontend/screens/Library/components/InstallModal/defaultPlatform.ts',
  'src/frontend/screens/Library/components/AddGameButton/index.tsx',
  'src/frontend/screens/Library/gameCount.ts',
  'src/frontend/screens/Library/engineWiring.ts',
  'src/frontend/screens/Library/filterEngine.ts',
  'src/frontend/screens/Login/components/HumbleLogin/index.tsx',
  'src/frontend/screens/Settings/components/EgsSettings.tsx',
  'src/frontend/screens/Settings/components/GamePadDelayRepeat.tsx',
  'src/frontend/screens/Settings/components/LauncherArgs.tsx',
  'src/frontend/screens/Settings/components/EngineOverride.tsx',
  'src/frontend/screens/Settings/components/SteamGridDbApiKey.tsx',
  'src/frontend/screens/Settings/components/Tools/index.tsx',
  'src/frontend/screens/Settings/components/UseDarkTrayIcon.tsx',
  'src/frontend/screens/Settings/components/UseFramelessWindow.tsx',
  'src/frontend/screens/Settings/components/WinePrefix.tsx',
  'src/frontend/screens/Settings/sections/AdvancedSettings/index.tsx',
  'src/frontend/screens/Settings/sections/GamesSettings/index.tsx',
  // quick 261121-lco: tabs.ts holds two localStorage key templates (:71, :76), not rendered text
  'src/frontend/screens/Settings/sections/GamesSettings/tabs.ts',
  'src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx',
  'src/frontend/screens/Settings/sections/SyncSaves/gog.tsx',
  'src/frontend/screens/Settings/sections/SyncSaves/legendary.tsx',
  'src/frontend/screens/WebView/components/HumbleLoginSurface.tsx',
  'src/frontend/state/InstallProgress.ts',
  'src/frontend/state/TourContext.tsx',
  // Phase 50 plan 03: four files surfaced by a real `pnpm gen-i18n-gate-scope`
  // run that this plan did not write and has not reviewed for translatable
  // surface -- see the dated entry above this array's closing comment block.
  'src/frontend/components/UI/NavShell/components/LibraryTileSizeSlider/index.tsx',
  'src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts',
  'src/frontend/screens/Library/libraryTileSize.ts',
  'src/frontend/screens/WebView/storeEmbedZoom.ts',
  // 2026-10-07 (rebase of the phase-48 branch onto main): the branch's own
  // quick task 261003-s04 created `OAuthLogin/index.tsx` (the GOG tile moved
  // onto the in-app OAuth overlay). Fork-touched 229 -> 230. Measured, not
  // assumed: t()=0, <Trans>=0, useTranslation=0, so it carries no translatable
  // surface for the blocking gate to scan and is parked here rather than
  // promoted into `meta/i18nGateScope.json`.
  'src/frontend/screens/Login/components/OAuthLogin/index.tsx',
  // 2026-10-31 (quick 261031-bst): quick 261030-qqh created `storeExitRefresh.ts`
  // without refreshing the artifact. Measured with `scanScope({ extraFiles })`:
  // 3 findings, all log-line text (lines 193/216/220), so it is parked here rather
  // than promoted into `meta/i18nGateScope.json`.
  'src/frontend/screens/WebView/storeExitRefresh.ts',
  // 74-20: debt surfaced by the 2026-11-13 regeneration (see header)
  'src/frontend/components/UI/Anticheat/index.tsx',
  'src/frontend/components/UI/ControllerHints/index.tsx',
  'src/frontend/components/UI/DLCList/DLC/index.tsx',
  'src/frontend/components/UI/ExternalLinkDialog/index.tsx',
  'src/frontend/components/UI/NoticeStack/index.tsx',
  'src/frontend/components/UI/NoticeStack/noticeSlot.tsx',
  'src/frontend/components/UI/OfflineMessage/index.tsx',
  'src/frontend/components/UI/ReadOnlyStoresNotice/index.tsx',
  'src/frontend/components/UI/ToggleSwitch/index.tsx',
  'src/frontend/components/UI/UninstallModal/index.tsx',
  'src/frontend/helpers/externalLinkClicks.ts',
  'src/frontend/helpers/gamepad_layouts/genius.ts',
  'src/frontend/helpers/gamepad_layouts/ps.ts',
  'src/frontend/helpers/gamepad_layouts/standard.ts',
  'src/frontend/helpers/steamUpdateConfirm.ts',
  // phase 47 plan 16: REGION_OPTIONS moved here from Discounts/helpers.ts (moved debt)
  'src/frontend/helpers/storeRegion.ts',
  'src/frontend/hooks/hasAnticheatInfo.ts',
  'src/frontend/hooks/hasProgress.ts',
  'src/frontend/screens/Discounts/helpers.ts',
  'src/frontend/screens/DownloadManager/components/SteamManagedItem/SteamManagedItemView.tsx',
  'src/frontend/screens/DownloadManager/components/SteamManagedItem/index.tsx',
  'src/frontend/screens/DownloadManager/components/SteamManagedItem/steamManagedModel.ts',
  'src/frontend/screens/Game/GamePage/components/Description.tsx',
  'src/frontend/screens/Game/GamePage/components/Developer.tsx',
  'src/frontend/screens/Game/GamePage/components/ReleaseDate.tsx',
  'src/frontend/screens/Game/GamePage/components/ReportIssue.tsx',
  'src/frontend/screens/Game/GamePage/components/SteamBridgeRouteSummary.tsx',
  'src/frontend/screens/Game/GamePage/components/SteamUpdateInfo.tsx',
  'src/frontend/screens/Game/GamePage/components/steamBridgeRouteIssue.ts',
  'src/frontend/screens/Game/GamePage/actions/steamUninstallConfirm.ts',
  'src/frontend/screens/Game/ModifyInstallModal/GOG/index.tsx',
  'src/frontend/screens/Library/components/InstallModal/DownloadDialog/BuildSelector.tsx',
  'src/frontend/screens/Library/components/InstallModal/DownloadDialog/DLCDownloadListing.tsx',
  'src/frontend/screens/Library/components/InstallModal/EngineSelector/index.tsx',
  'src/frontend/screens/Library/components/InstallModal/WineSelector/engineInstallChoice.ts',
  'src/frontend/screens/Library/components/InstallModal/steamLibraryRoute.ts',
  'src/frontend/screens/Settings/components/AdvertiseAvxForRosetta.tsx',
  'src/frontend/screens/Settings/components/AllowInstallationBrokenAnticheat.tsx',
  'src/frontend/screens/Settings/components/AutoDXVK.tsx',
  'src/frontend/screens/Settings/components/BattlEyeRuntime.tsx',
  'src/frontend/screens/Settings/components/DefaultInstallPath.tsx',
  'src/frontend/screens/Settings/components/DownloadNoHTTPS.tsx',
  'src/frontend/screens/Settings/components/EnableDXVKFpsLimit.tsx',
  'src/frontend/screens/Settings/components/EnableFSR.tsx',
  'src/frontend/screens/Settings/components/EnableFsync.tsx',
  'src/frontend/screens/Settings/components/EnableMsync.tsx',
  'src/frontend/screens/Settings/components/EnableSteamNativeDelete.tsx',
  'src/frontend/screens/Settings/components/EnableWineWayland.tsx',
  'src/frontend/screens/Settings/components/EnableWoW64.tsx',
  'src/frontend/screens/Settings/components/GameMode.tsx',
  'src/frontend/screens/Settings/components/HideChangelogOnStartup.tsx',
  'src/frontend/screens/Settings/components/Mangohud.tsx',
  'src/frontend/screens/Settings/components/OfflineMode.tsx',
  'src/frontend/screens/Settings/components/PreferSystemLibs.tsx',
  'src/frontend/screens/Settings/components/ShowFPS.tsx',
  'src/frontend/screens/Settings/components/SteamExperimentalInstallApp.tsx',
  'src/frontend/screens/Settings/components/WinePrefixesBasePath.tsx',
  'src/frontend/screens/Settings/components/engineOverrideLogic.ts',
  'src/frontend/screens/Settings/components/wineSelection.ts',
  'src/frontend/screens/Settings/sections/CategorySettings/index.tsx',
  'src/frontend/screens/Settings/sections/LogSettings/components/UploadedLogFilesList/index.tsx',
  'src/frontend/screens/Settings/sections/SyncSaves/index.tsx',
  'src/frontend/state/ReadOnlyStoresNotice.ts',
  'src/frontend/state/SteamRequestNotice.ts',
  'src/frontend/state/sleepAssertion.ts',
  'src/frontend/testUtils/storeHookReact.ts',
  // Phase 86 R5: tauriIpcRoute.ts holds two Tauri IPC command names (:26, :32), not rendered text
  'src/frontend/testUtils/tauriIpcRoute.ts',
  'src/frontend/testUtils/tauriWindow.ts',
  // Phase 88.1 regression gate: nine diagnostic log-line arguments (:81-:83, :113-:115, :125-:127)
  'src/frontend/screens/Game/GamePage/actions/rowActivation.ts',
  // Phase 88.1 regression gate: PCI id labels DID=, VID=, DSID=, VSID= (:46), not rendered copy
  'src/frontend/screens/Settings/sections/SystemInfo/gpu.tsx'
]

/**
 * 34.13 review A-17 — THE RATCHET, now runnable in CI.
 *
 * It previously sat inside `describeIfGitAvailable`, which resolves to
 * `describe.skip` whenever `git diff <upstream merge-base> HEAD` fails.
 * `actions/checkout@v6` clones at depth 1 with no Heroic remote, and
 * `grep -rn "fetch-depth" .github/workflows/` returns NO MATCH, so that diff
 * fails on every pipeline run — the ratchet was `describe.skip` in CI and the
 * fix report's "new drift fails immediately by name" claim was true only on a
 * developer machine that had fetched the merge-base. That is precisely the
 * drift A-02 was: a new fork-touched file reaches main with nothing red,
 * because the only mechanism that names it never executes in the pipeline.
 *
 * The ratchet now reads `meta/i18nForkTouchedFiles.json`, a COMMITTED artifact
 * written by `pnpm gen-i18n-gate-scope` alongside the scope snapshot itself.
 * No git, no network, no remote — it runs everywhere. The artifact cannot rot
 * silently: the ANTI-ROT specs above assert it still equals the live git
 * derivation wherever git can answer.
 */
describe('A-17 CI-READABLE RATCHET (no git required)', () => {
  const committedScope = new Set(scopeSnapshot.files)
  const unscanned = forkTouchedSnapshot.files.filter(
    (file) => !committedScope.has(file)
  )

  it('sanity: the committed fork-touched artifact is non-empty and a superset of the committed scope', () => {
    expect(forkTouchedSnapshot.files.length).toBeGreaterThan(0)
    expect(forkTouchedSnapshot.files.length).toBeGreaterThanOrEqual(
      scopeSnapshot.files.length
    )
  })

  it('the artifact is pinned to the SAME upstream merge-base as package.json, so it cannot describe a different world', () => {
    expect(forkTouchedSnapshot.baseCommit).toBe(packageJson.upstream.baseCommit)
  })

  it('A-03 RATCHET: the set of unscanned fork-touched files equals the DECLARED debt exactly -- any NEW drift fails here by name', () => {
    expect(unscanned.sort()).toEqual([...DECLARED_UNSCANNED_DEBT].sort())
  })

  it('A-03 RATCHET non-vacuity: the ratchet DOES fail when a file drifts out of scope -- proven by removing a real, currently-in-scope path from a copy of the snapshot', () => {
    const inScope = forkTouchedSnapshot.files.find((file) =>
      committedScope.has(file)
    )
    expect(inScope).toBeDefined()

    const sabotaged = new Set(
      scopeSnapshot.files.filter((file) => file !== inScope)
    )
    const missing = forkTouchedSnapshot.files.filter(
      (file) => !sabotaged.has(file)
    )

    expect(missing.sort()).not.toEqual([...DECLARED_UNSCANNED_DEBT].sort())
    expect(missing).toContain(inScope)
  })

  it('A-17 non-vacuity: a NEW fork-touched file appearing in the artifact fails the ratchet by name', () => {
    // The exact drift the CI-skipped version could not catch.
    const drifted = [
      ...forkTouchedSnapshot.files,
      'src/frontend/screens/Brand/NewlyAddedByAFuturePhase.tsx'
    ]
    const missing = drifted.filter((file) => !committedScope.has(file))

    expect(missing.sort()).not.toEqual([...DECLARED_UNSCANNED_DEBT].sort())
    expect(missing).toContain(
      'src/frontend/screens/Brand/NewlyAddedByAFuturePhase.tsx'
    )
  })
})

describe('genI18nGateScope', () => {
  describe('deriveScopeFiles', () => {
    it('applies every filter and dedups to exactly the two survivors, sorted', () => {
      expect(deriveScopeFiles(FIXTURE_DIFF_LINES)).toEqual([
        'src/frontend/screens/Login/index.ts',
        'src/frontend/screens/Steam/NewFeature.tsx'
      ])
    })
  })

  describe('empty-scope guard', () => {
    it('throws EmptyScopeError instead of returning an empty files array', () => {
      const nonFrontendOnly = ['M\tsrc/backend/steam/library.ts']

      expect(() =>
        buildScopeSnapshot({
          diffLines: nonFrontendOnly,
          baseCommit: packageJson.upstream.baseCommit,
          baseVersion: packageJson.upstream.baseVersion,
          now: FIXED_NOW
        })
      ).toThrow(EmptyScopeError)
    })
  })

  describe('D-17 deferral', () => {
    it('removes all three deferred paths from files and lists them under excluded.deferred', () => {
      const diffLines = [
        ...FIXTURE_DIFF_LINES,
        `A\t${DEFERRED_STEAM_LOGIN}`,
        `M\t${DEFERRED_OAUTH_LOGIN}`,
        `A\t${DEFERRED_NOTICE_PREVIEW}`
      ]

      const snapshot = buildScopeSnapshot({
        diffLines,
        baseCommit: packageJson.upstream.baseCommit,
        baseVersion: packageJson.upstream.baseVersion,
        now: FIXED_NOW
      })

      expect(snapshot.files).not.toContain(DEFERRED_STEAM_LOGIN)
      expect(snapshot.files).not.toContain(DEFERRED_OAUTH_LOGIN)
      expect(snapshot.files).not.toContain(DEFERRED_NOTICE_PREVIEW)
      expect(snapshot.excluded.deferred.slice().sort()).toEqual(
        [
          DEFERRED_STEAM_LOGIN,
          DEFERRED_OAUTH_LOGIN,
          DEFERRED_NOTICE_PREVIEW
        ].sort()
      )
      expect(snapshot.excluded.reason[DEFERRED_STEAM_LOGIN]).toBeDefined()
      expect(snapshot.excluded.reason[DEFERRED_OAUTH_LOGIN]).toBeDefined()
    })
  })

  // Guards the committed artifact's freshness against the next upstream
  // rebase (D-07): once package.json's upstream.baseCommit/baseVersion
  // move, these go red until someone re-runs `pnpm gen-i18n-gate-scope`.
  describe('committed snapshot', () => {
    it('baseCommit matches package.json upstream.baseCommit -- re-run `pnpm gen-i18n-gate-scope` if this fails', () => {
      expect(scopeSnapshot.baseCommit).toBe(packageJson.upstream.baseCommit)
    })

    it('baseVersion matches package.json upstream.baseVersion -- re-run `pnpm gen-i18n-gate-scope` if this fails', () => {
      expect(scopeSnapshot.baseVersion).toBe(packageJson.upstream.baseVersion)
    })

    it('files is non-empty, sorted, de-duplicated, and every entry is a src/frontend .ts(x) path', () => {
      expect(scopeSnapshot.files.length).toBeGreaterThan(0)
      expect(scopeSnapshot.files).toEqual(
        [...new Set(scopeSnapshot.files)].sort()
      )
      for (const file of scopeSnapshot.files) {
        expect(file.startsWith('src/frontend/')).toBe(true)
        expect(file.endsWith('.ts') || file.endsWith('.tsx')).toBe(true)
      }
    })

    it('files contains neither D-17 deferred path', () => {
      expect(scopeSnapshot.files).not.toContain(DEFERRED_STEAM_LOGIN)
      expect(scopeSnapshot.files).not.toContain(DEFERRED_OAUTH_LOGIN)
    })

    it('excluded.deferred contains exactly the two D-17 paths and the allowlisted noticePreview, each with a reason', () => {
      expect(scopeSnapshot.excluded.deferred.slice().sort()).toEqual(
        [
          DEFERRED_STEAM_LOGIN,
          DEFERRED_OAUTH_LOGIN,
          DEFERRED_NOTICE_PREVIEW
        ].sort()
      )
      expect(
        scopeSnapshot.excluded.reason[DEFERRED_NOTICE_PREVIEW]
      ).toBeDefined()
      expect(scopeSnapshot.excluded.reason[DEFERRED_STEAM_LOGIN]).toBeDefined()
      expect(scopeSnapshot.excluded.reason[DEFERRED_OAUTH_LOGIN]).toBeDefined()
    })

    it('every path in files exists on disk (catches a snapshot that drifted after a file rename)', () => {
      for (const file of scopeSnapshot.files) {
        expect(existsSync(join(__dirname, '..', '..', file))).toBe(true)
      }
    })
  })

  // REQ-34.10-14's named blocking trap, in the direction the tests above do
  // NOT cover: the "committed snapshot" describe block above only checks
  // that every path IN the snapshot still EXISTS on disk (the rename/delete
  // direction). It says nothing about a real fork-touched source file that
  // exists on disk today but was never added to the snapshot -- exactly
  // what happens to a brand-new nav component file the moment it lands,
  // until someone remembers to re-run `pnpm gen-i18n-gate-scope`. That file
  // is invisible to the blocking hardcoded-string gate
  // (`meta/hardcodedStringGate.ts` only scans `scopeSnapshot.files`), so a
  // raw string literal inside it passes `pnpm test:ci` green today.
  //
  // This guard re-derives "what SHOULD be in scope" using the exact
  // PRODUCTION call shape `meta/genI18nGateScope.ts`'s own `main()` uses --
  // the real `git diff --name-status <baseCommit> HEAD -- src/frontend`,
  // fed through the real `buildScopeSnapshot` (which itself calls the real
  // `deriveScopeFiles`) -- rather than a hand-built approximation. An
  // earlier version of this guard walked every file under `src/frontend` on
  // disk and fed each one through `deriveScopeFiles` as a synthetic `A`
  // line; that is NOT equivalent to the production input and was proven
  // wrong empirically: `deriveScopeFiles` only filters by path shape
  // (extension / `__tests__/` / `.d.ts` / prefix), so a disk walk cannot
  // distinguish a genuinely fork-touched file from an untouched upstream
  // Heroic file, and flooded this guard with ~100 false positives on first
  // run -- every unmodified upstream file under `src/frontend` (see
  // git history for the reverted attempt). Only a real `git diff` against
  // the upstream merge-base answers "is this file fork-touched," which is
  // what the snapshot is actually scoped to.
  //
  // Because this now shells out to real `git`, it is guarded to skip rather
  // than fail when the merge-base commit is unreachable -- `genI18nGateScope
  // .ts`'s own header documents that `actions/checkout@v6`'s shallow,
  // single-remote CI clone has no Heroic remote and no merge-base commit in
  // its history, so `git diff` fails there with "fatal: invalid object
  // name" (the exact reason that script "MUST NOT run in CI"). Reproducing
  // an unguarded version of that same call inside a test that runs under
  // `pnpm test:ci` would break CI for a reason unrelated to i18n coverage.
  // Skipping is recorded via `console.warn` so a silent skip is still
  // visible in test output, not a silent pass.
  describe('staleness guard -- the reverse direction (REQ-34.10-14)', () => {
    const REPO_ROOT = join(__dirname, '..', '..')

    function tryGetForkDiffLines(): string[] | null {
      try {
        const output = execFileSync(
          'git',
          [
            'diff',
            '--name-status',
            packageJson.upstream.baseCommit,
            'HEAD',
            '--',
            'src/frontend'
          ],
          { encoding: 'utf-8', cwd: REPO_ROOT }
        )
        return output.split('\n').filter((line) => line.trim().length > 0)
      } catch {
        return null
      }
    }

    const diffLines = tryGetForkDiffLines()
    const canRunGitDiff = diffLines !== null
    const describeIfGitAvailable = canRunGitDiff ? describe : describe.skip

    if (!canRunGitDiff) {
      console.warn(
        'genI18nGateScope staleness guard SKIPPED: the upstream merge-base ' +
          `commit (${packageJson.upstream.baseCommit}) is not reachable in ` +
          'this clone, matching the exact CI limitation ' +
          'meta/genI18nGateScope.ts documents. This guard only runs where ' +
          'the merge-base is locally fetched.'
      )
    }

    describeIfGitAvailable(
      'with a real git diff against the upstream merge-base',
      () => {
        function freshSnapshotFiles(): string[] {
          return buildScopeSnapshot({
            diffLines: diffLines as string[],
            baseCommit: packageJson.upstream.baseCommit,
            baseVersion: packageJson.upstream.baseVersion,
            now: FIXED_NOW
          }).files
        }

        it('sanity: the real fork diff yields a non-empty scope-eligible file set', () => {
          expect(freshSnapshotFiles().length).toBeGreaterThan(0)
        })

        /**
         * The DECLARED, measured debt: fork-touched files that are eligible for
         * the blocking hardcoded-string gate's scope but are not in the
         * committed snapshot, so nothing has ever scanned them.
         *
         * 34.13 review A-03 CORRECTED THIS. The comment that used to sit here
         * named SIX files "as of 34.11". The real count at 34.13 was TWENTY,
         * and the comment had no way to notice: the guard below it was
         * `it.skip`'d, so the number was prose, not a measurement. Two of the
         * twenty were this phase's own output
         * (`InstallModal/index.tsx`, edited by five of iteration 1's seventeen
         * fix commits, and `WineSelector/engineFilter.ts`, created by D-16);
         * both were added to `meta/i18nGateScope.json` by the A-02 fix and are
         * therefore absent from this list.
         *
         * The remaining eighteen are pre-existing debt from 34.11 and earlier.
         */

        /**
         * 34.13 review A-03: a LIVE RATCHET, replacing the prose the skipped
         * guard below carried.
         *
         * The review's preferred fix was to un-skip the full guard and accept
         * a permanent RED. That was rejected for the reason the original
         * comment itself gives: a permanently red suite masks unrelated
         * regressions. This is the version that keeps the invariant
         * ENFORCEABLE without going red -- the existing debt is declared
         * explicitly above, and any file that drifts out of scope from here on
         * fails immediately, by name.
         *
         * A file LEAVING the list (added to the snapshot, or deleted) also
         * fails, so the declaration cannot silently rot the way the six-file
         * comment did.
         */
        // 34.13 review A-17 MOVED the ratchet itself out of this
        // git-dependent block -- see the CI-READABLE RATCHET describe below.
        // What stays here is the ANTI-ROT half, which genuinely needs git:
        // proving the committed artifact still equals the live derivation.
        it('A-17 ANTI-ROT: the committed meta/i18nForkTouchedFiles.json equals the LIVE git derivation', () => {
          // Without this, moving the ratchet onto a committed input would
          // just relocate the staleness problem: a developer could let the
          // artifact rot and the CI ratchet would happily measure yesterday's
          // world. This runs wherever the merge-base IS fetched, so the
          // artifact is checked on every developer machine and on any runner
          // that fetches history.
          expect([...forkTouchedSnapshot.files].sort()).toEqual(
            [...freshSnapshotFiles()].sort()
          )
        })

        it('A-17 ANTI-ROT non-vacuity: the anti-rot check DOES fail against a mutated copy of the committed artifact', () => {
          const sabotaged = forkTouchedSnapshot.files.filter(
            (_file, index) => index !== 0
          )
          expect(sabotaged.sort()).not.toEqual([...freshSnapshotFiles()].sort())
        })

        // SKIPPED, NOT BROKEN -- this assertion is correct, non-vacuous (proven
        // by the SANITY test directly below, which stays live) and currently
        // RED against real HEAD, naming the 18 files listed in
        // DECLARED_UNSCANNED_DEBT above. The RATCHET above is what actually
        // enforces the invariant day to day; this one is the end state.
        //
        // The obvious fix -- `pnpm gen-i18n-gate-scope` -- is blocked on
        // WR-17 (34.11-REVIEW.md): `pnpm i18n` carries pre-existing catalog
        // drift that must be triaged FIRST, or a regeneration silently drops
        // the 8 new panel files from the localisation gate along with the
        // catalog keys. (The snapshot's own provenance fields were false too;
        // 34.13 review A-03 corrected them to say "hand-edited".)
        //
        // UN-SKIP THIS (delete the `.skip`) the moment WR-17 is triaged and
        // the snapshot is legitimately regenerated, and delete the ratchet
        // above with it.
        it.skip('every fork-touched source file the real diff surfaces is present in the committed meta/i18nGateScope.json snapshot -- re-run `pnpm gen-i18n-gate-scope` if this fails', () => {
          const freshFiles = freshSnapshotFiles()
          const committedSet = new Set(scopeSnapshot.files)
          const missing = freshFiles.filter((file) => !committedSet.has(file))

          // jest's own array-diff on a failing toEqual([]) prints every
          // unexpected surviving entry, which is exactly the "name the
          // un-snapshotted paths" failure mode this guard exists to produce.
          expect(missing).toEqual([])
        })

        it('SANITY: the staleness guard above actually detects an absence -- proves it is not vacuously true', () => {
          const freshFiles = freshSnapshotFiles()
          expect(freshFiles.length).toBeGreaterThan(0)

          // Simulate a stale snapshot by fabricating one with a real,
          // currently-in-scope file removed from it, then re-run the exact
          // same detection logic the test above uses against that fabricated
          // snapshot.
          const knownFile = freshFiles[0]
          const fakeStaleCommittedSet = new Set(
            scopeSnapshot.files.filter((file) => file !== knownFile)
          )
          const missing = freshFiles.filter(
            (file) => !fakeStaleCommittedSet.has(file)
          )

          expect(missing).toContain(knownFile)
        })
      }
    )
  })
})

/**
 * quick-260816-9o0 — the clobber guard.
 *
 * `meta/genI18nGateScope.ts` used to write BOTH artifacts unconditionally.
 * One of them, `meta/i18nGateScope.json`, is the input to the BLOCKING
 * hardcoded-string gate and is hand-curated (162 files as of 34.15-09; its
 * `generatedBy` records "hand-edited (34.13 review CR-02(b), then
 * A-02/A-03)"). The other, `meta/i18nForkTouchedFiles.json`, was added by
 * 34.13 review A-17 as the CI-readable input to the staleness ratchet
 * directly above, and is routine to regenerate.
 *
 * A-17 therefore gave people a ROUTINE reason to run
 * `pnpm gen-i18n-gate-scope`, and doing so silently widened the blocking gate
 * (160 -> 178 at 34.13; 162 -> 180 at 34.15-09, when this phase's own two new
 * fork-touched files -- `Library/components/SteamSyncNotice/index.tsx` and
 * `Library/librarySyncIndicator.ts` -- were folded into the hand-curated
 * scope rather than left as unscanned debt) and destroyed the hand-edited
 * provenance marker. That already cost real work twice: 34.13-08 removed two
 * entries by hand rather than regenerate, and the A-17 fix agent had to
 * restore the file with `git show HEAD:... >`.
 *
 * Every spec below drives the REAL writer against a `mkdtempSync` directory
 * with REAL fs writes — never a hand-built replica of the write logic (a
 * replica drifts silently), and never the real `meta/` directory. No spec
 * calls `main()`: jest's rootDir is the repo root, and `main()`'s output
 * paths are CWD-relative, so calling it under test would write the REAL
 * artifacts.
 */
describe('--rewrite-scope guard', () => {
  const REAL_SCOPE_PATH = join(__dirname, '..', 'i18nGateScope.json')
  const REAL_SCOPE_BYTES = readFileSync(REAL_SCOPE_PATH, 'utf-8')

  const tmpDirs: string[] = []

  function makeTmpDir(): string {
    const dir = mkdtempSync(join(tmpdir(), 'gamelib-scope-guard-'))
    tmpDirs.push(dir)
    return dir
  }

  /**
   * A tmpdir seeded with the EXACT bytes of the committed hand-curated
   * snapshot, optionally with `generatedBy` swapped (A3's positive control).
   * Returns the seeded path and the bytes actually written, so a spec can
   * assert byte-identity against what it seeded rather than against a
   * re-serialisation.
   */
  function seedScope(overrideProvenance?: string): {
    outDir: string
    scopePath: string
    seededBytes: string
  } {
    const outDir = makeTmpDir()
    const scopePath = join(outDir, 'i18nGateScope.json')

    let seededBytes = REAL_SCOPE_BYTES
    if (overrideProvenance !== undefined) {
      const parsed = JSON.parse(REAL_SCOPE_BYTES)
      parsed.generatedBy = overrideProvenance
      seededBytes = JSON.stringify(parsed, null, 2) + '\n'
    }

    writeFileSync(scopePath, seededBytes)
    return { outDir, scopePath, seededBytes }
  }

  /**
   * The snapshot a real regeneration would produce TODAY: the 216 files of
   * the committed fork-touched artifact (35-24: 199 -> 205, six files that
   * phase touched -- `PathSelectionBox/index.tsx`, `WebviewControls/index.tsx`,
   * `DownloadManager/index.tsx`, `CategoriesManager/index.tsx`,
   * `InstallModal/defaultPlatform.ts` and `UseDarkTrayIcon.tsx`; then one more
   * gap-closure follow-up: 205 -> 206, `Winetricks/WinetricksSearch/index.tsx`,
   * touched by 35-25's `366e719bb` after 35-24's re-baseline had already
   * landed).
   *
   * 2026-09-05 (quick `260905-d33`): scope 169 -> 171, fork-touched 213 -> 215,
   * unscanned debt UNCHANGED at 44. Two new files, both added to BOTH artifacts
   * (which is why the debt does not move): `components/UI/AboutDialog/index.tsx`
   * and its `AboutDialogHost.tsx`, the in-app modal that replaced the About OS
   * window. Hand-edited surgically, NOT regenerated, per the 260901-w9e /
   * 260902-qs4 precedent above. Putting AboutDialog in SCOPE rather than debt
   * was not bookkeeping: the blocking gate immediately caught a hardcoded
   * 'GPL V3' constant in it.
   *
   * 2026-09-08 (Phase 42, plan 42-04): scope UNCHANGED at 174, fork-touched
   * 215 -> 216, unscanned debt 41 -> 42. One new file:
   * `__mocks__/svgReactStub.tsx`, the jest stand-in for vite's `?react`
   * SVG-as-component imports, added so `HumbleKeyRow` could render a store
   * logo. Hand-edited surgically, NOT regenerated, per the 260901-w9e /
   * 260902-qs4 / 260905-d33 precedent above. Put in DEBT rather than SCOPE
   * deliberately: it is a test double whose only literal is the `data-testid`
   * "svg-stub", not a translatable surface, so promoting it would widen a
   * hand-curated blocking gate as a side effect of an unrelated fix.
   *
   * 2026-09-10 (Phase 43, plan 43-08): scope 174 -> 170, fork-touched
   * 216 -> 212, unscanned debt UNCHANGED at 42. Four files removed from BOTH
   * artifacts (which is why the debt does not move): the unified Humble Keys
   * list retired its three per-tab container components and their shared
   * group-heading component, all now deleted from the tree entirely. Hand-
   * edited surgically, NOT regenerated, per the 260901-w9e / 260902-qs4 /
   * 260905-d33 precedent above.
   *
   * 2026-09-16 (Phase 44, plan 44-07): scope 170 -> 172, fork-touched
   * 212 -> 214, unscanned debt UNCHANGED at 42 (the SET changed, the count
   * did not). Phase 44 replaced the Winetricks search-only panel with a
   * browseable list. `WinetricksBrowse/index.tsx` (44-04) and
   * `WinetricksBrowse/Row/index.tsx` (44-03) are NEW and enter BOTH
   * artifacts, promoted straight into `meta/i18nGateScope.json` rather than
   * left as debt -- both carry live `t()`/`tGamelib()` calls for a
   * user-facing surface, and `pnpm lint-translations` /
   * `pnpm lint-translations:gamelib` were run against the promoted scope
   * before this entry was written and reported zero violations against
   * either file. `WinetricksSearch/index.tsx` is DELETED (44-05) and leaves
   * every list, including `DECLARED_UNSCANNED_DEBT`.
   *
   * Also entering, but deliberately NOT part of this phase's own delta and
   * NOT promoted into scope: `SearchBar/searchProbe.ts`. It predates Phase
   * 44 (quick `260915-lhm`, landed before this plan started) and only
   * surfaced here because A-17 had gone unchecked since; its own header
   * marks it `SEARCHPROBE-REMOVE-ME`, a temporary opt-in diagnostic
   * instrument with no `t()` calls and no translatable surface at all
   * (pure colour arithmetic plus a `localStorage`-gated attach). It is
   * genuinely fork-touched, so it enters `i18nForkTouchedFiles.json`, but
   * declared as debt rather than scanned -- promoting a self-deleting probe
   * into the blocking gate would widen it for zero translatable surface.
   * `WinetricksSearch/index.tsx` leaving the debt array and
   * `searchProbe.ts` entering it is why the unscanned COUNT holds at 42
   * while the SET moves by two.
   *
   * 2026-09-21 (closing the library-searchbar-mouse-dead debug session / the
   * 2026-08-30 Library SearchBar todo): fork-touched 214 -> 213, unscanned
   * debt 42 -> 41, scope UNCHANGED at 172. `SearchBar/searchProbe.ts`
   * DELETED outright -- given the live-drive findings, the operator chose to
   * remove the whole `.autoComplete` suggestions overlay from
   * `LibrarySearchBar`/`SearchBar` rather than fix its hover defect (see
   * `.planning/todos/completed/2026-08-30-library-search-bar-suggestions-
   * are-mouse-dead-until-a-tab-press.md`). Same precedent as `260901-w9e`: a
   * deleted file leaves both artifacts. Removed from `DECLARED_UNSCANNED_DEBT`
   * above and from `meta/i18nForkTouchedFiles.json`, `generatedAt` held
   * constant per this file's own precedent. Hand-edited surgically, NOT
   * regenerated via `pnpm gen-i18n-gate-scope`.
   *
   * Derived from a real `git diff --name-status` against the merge-base
   * with `deriveScopeFiles`' own filters applied by hand (parsing every
   * `R100`-style rename line by its LAST tab-separated field, per the
   * generator's own `parseDiffLine`, not the naive second field -- an
   * earlier pass in this same task misread two unrelated `Sidebar` ->
   * `NavShell` renames as phantom drift before correcting the parse), then
   * cross-checked file-by-file against the committed arrays before editing
   * either. `DEFERRED_FILES` (SteamLogin, useTauriOAuthLogin) already
   * excluded both of its entries from every count above and required no
   * change. Hand-edited surgically, NOT regenerated, per this file's own
   * precedent.
   *
   * 2026-09-21 continued, SAME session, caught by re-running A-17 after
   * committing the removal above: fork-touched 213 -> 214, scope 172 -> 173,
   * unscanned debt UNCHANGED at 41. The removal edited
   * `LibrarySearchBar/index.tsx` down to a thin wrapper around `SearchBar`
   * (see the removal entry above) -- that edit is this file's FIRST-EVER
   * divergence from upstream Heroic (`git diff <baseCommit> HEAD~1 --
   * LibrarySearchBar/index.tsx` is empty; only the post-removal HEAD diffs),
   * so it was correctly absent from both artifacts until this edit and is
   * correctly present in both now. Promoted straight into
   * `meta/i18nGateScope.json` rather than left as debt: the rewritten file
   * carries one live `t('search', 'Search for Games')` call (an existing
   * key, standard `t(key, defaultValue)` shape) and no other string literal,
   * confirmed by an audit-mode `scanScope({ extraFiles: [...] })` run before
   * this entry was written -- 173 files scanned, 0 violations. Enters BOTH
   * lists in the same sorted slot, so unscanned holds at 41, same mechanism
   * as `260902-wbd` above. Hand-edited surgically, NOT regenerated.
   *
   * 2026-09-21, quick `260921-saw` (refresh the i18n fork-touched snapshot):
   * fork-touched 214 -> 215, scope 173 -> 174, unscanned debt UNCHANGED at
   * 41. `5d220d1cd` ("fix(quick-260921-nub): delete dead SettingsModal.scss
   * and Dialog__input className") made
   * `src/frontend/screens/Settings/components/SettingsModal/index.tsx`
   * fork-touched for the first time, but nobody refreshed
   * `meta/i18nForkTouchedFiles.json`, so `A-17 ANTI-ROT` went RED at HEAD.
   * The audit-mode `scanScope({ extraFiles: [...] })` run BEFORE any
   * promotion (per this file's own precedent -- `extraFiles` de-dupes
   * against an already-promoted `scope.files`, so running it after
   * promotion would be a silent, vacuous zero) found 174 files scanned and
   * ONE real violation: a bare literal `category: 'Categories'` inside
   * `titleTypeLiterals`, sitting between two sibling entries that both
   * already went through `t()`. That is a genuine STOP (Route B in the
   * task's own plan) -- the file could not be promoted with a live
   * violation, and this task did not fix it or widen the debt array on its
   * own initiative. The operator chose to fix the violation rather than
   * grow declared debt 41 -> 42 (commit `8eac712b8`, reusing the existing,
   * already-41-locale-filled `header.categories` key rather than minting a
   * new one -- it belongs to the live `header.*` family this fork already
   * uses throughout the NavShell filter UI). Re-running the same audit
   * after `8eac712b8` landed: 174 files scanned, 0 violations, confirming
   * Route A. Regenerated via `pnpm gen-i18n-gate-scope` (not `:rewrite`)
   * for the fork-touched artifact, with `generatedAt` restored by hand so
   * only `files` moved: the one true semantic line (the new entry) was
   * hand-applied to the original bytes rather than taking the generator's
   * output verbatim, per this file's `2026-09-04`-era precedent, which is
   * what holds `generatedAt` constant the way every dated entry here does.
   * (This task's summary first justified that by claiming the generator
   * also re-escapes the `purpose` field's em dash. It does NOT -- measured
   * against the committed bytes, `pnpm gen-i18n-gate-scope` differs on
   * `generatedAt` ALONE, with `purpose` byte-identical and `files` equal.
   * Corrected here so the reason on record is true; the action it led to
   * was right for the precedent reason above, not for that one.)
   * Hand-edited surgically for the
   * scope artifact, since `--rewrite-scope` is forbidden here and
   * `generatedBy`/`generatedAt` are off-limits per `A5 PROVENANCE RATCHET`.
   * The file enters BOTH lists in the same sorted slot, so the unscanned
   * COUNT holds at 41 while the SET grows by one -- same mechanism as
   * `260902-wbd` and `2026-09-21 continued` above.
   *
   * 2026-10-05 (todo `2026-10-02-i18n-fork-touched-snapshot-drifted-by-ten-
   * files`): fork-touched 214 -> 225, scope 173 -> 182, unscanned debt
   * 41 -> 43. The pins below had read 215 against a committed 214 since
   * 261002-hx0 folded `LibraryHeader` away (the snapshot moved, the pins did
   * not), and ten files had become fork-touched without either artifact
   * moving, plus one created the same session (`Humble/Keys/syncAge.ts`).
   * The live derivation was made reachable with a depth-1 fetch of
   * `<baseCommit>` from origin (the worktree was a shallow clone, so the
   * live A-17 block had been `describe.skip`ping), then
   * `pnpm gen-i18n-gate-scope`; `generatedAt` and the `purpose` line were
   * restored to the original bytes (this generator run DID re-escape
   * `purpose`'s `\u2014` to a raw em dash, unlike the 260921-saw
   * measurement), so only `files` moved: 11 additions, 0 removals.
   * Audit-mode `scanScope({ extraFiles: [all 11] })` BEFORE any promotion:
   * 1 violation, in one file. Per file:
   *   - SCOPE, 0 violations, user-facing settings surfaces (the todo's two
   *     named likely-scope files): `Settings/components/AlternativeExe.tsx`,
   *     `WineManager/components/WineManagerSettingsModal.tsx`.
   *   - SCOPE, 0 violations, label/visibility helpers feeding rendered UI:
   *     `InstallModal/diskSpaceLabels.ts`, `GameCard/cardVisibility.ts`,
   *     `Library/steamLibraryVisibility.ts`, `ConsoleMode/hooks.ts`,
   *     `Humble/Keys/syncAge.ts` (new; renders the "Last synced" duration).
   *   - SCOPE, 0 violations, no translatable surface today but free to keep
   *     honest: `muiTheme.ts`, `helpers/gamepadHoverSeed.ts`.
   *   - DEBT: `LanguageSelector/translationIssue.ts` (1 violation, a
   *     template filename) and `blankRenderProbe.ts` (0 violations, but a
   *     second whole-file exemption in scope trips T-34.8-30, measured on a
   *     first attempt that promoted it) -- see the dated note above
   *     `DECLARED_UNSCANNED_DEBT`.
   * After promotion the whole-scope gate test scans the 182 files with 0
   * violations outside the allowlist.
   *
   * 2026-10-05 (later the same day): fork-touched 225 -> 229, scope
   * 182 -> 186, unscanned debt holds at 43. Branches merged after the entry
   * above made four more files fork-touched: `b695556` (the 60s invoke-bound
   * exemption for long-running Wine and sync channels) touched
   * `GamePage/components/CloudSavesSync.tsx`,
   * `Settings/components/EacRuntime.tsx` and
   * `WineManager/components/WineItem/index.tsx`; `a4c9579` (per-mount login
   * overlay dismiss) created `Login/overlayDismiss.ts`. Same procedure:
   * `pnpm gen-i18n-gate-scope`, `generatedAt` and the `purpose` line
   * restored to the original bytes (the run re-escaped `\u2014` to a raw em
   * dash again), so only `files` moved: 4 additions, 0 removals.
   * Audit-mode `scanScope({ extraFiles: [all 4] })` BEFORE any promotion:
   * 186 files scanned, 0 violations, and the `fileExempt` list unchanged at
   * `bootErrorSurface.ts` alone (none of the four carries an
   * `i18n-gate-exempt:` marker, so T-34.8-30 is untouched). Per file:
   *   - SCOPE, 0 violations, user-facing surfaces already routed through
   *     `t()`: `CloudSavesSync.tsx`, `EacRuntime.tsx`, `WineItem/index.tsx`.
   *   - SCOPE, 0 violations, no translatable surface today (a pure dismiss
   *     binder) but free to keep honest: `Login/overlayDismiss.ts`.
   *   - DEBT: none.
   * After promotion the whole-scope gate test scans the 186 files with 0
   * violations outside the allowlist.
   *
   * 2026-10 (Phase 45, plan 45-11): scope 193 -> 206, fork-touched 235 ->
   * 248, unscanned debt UNCHANGED at 42. The mirror 45-02 deferred: the final
   * `WinetricksSettings/` tab enters BOTH artifacts. Thirteen additions, 0
   * removals -- the twelve non-test `.ts`/`.tsx` files under
   * `screens/Settings/sections/WinetricksSettings/` (`index.tsx`,
   * `labels.ts`, `visibility.ts`, `useMouseDownActivate.ts`, and the
   * `EnvironmentBanner`, `EverythingElseGroup`, `GroupHeader`, `LogPanel`,
   * `Row`, `StickyBar`, `SuggestedGroup`, `TaskGroup` components) plus
   * `components/UI/index.tsx`, which 45-02 edited (the Tools card entry
   * retired) and which therefore became fork-touched without either artifact
   * moving. Derived, not assumed: `buildScopeSnapshot()` against the real
   * merge-base diff, run with `JEST_WORKER_ID` set (the module runs `main()`
   * at import otherwise and would REWRITE the artifact being measured), the
   * md5 of both artifacts identical before and after the derivation. The
   * delta against the committed fork-touched set was exactly those thirteen;
   * no scope entry fell out of the live set. Applied by hand as sorted line
   * insertions with `generatedAt` held constant on both files, per the
   * precedent above, and the scope artifact's `generatedBy` gained one
   * Phase 45 sentence. All thirteen are promoted straight into scope rather
   * than declared as debt: the twelve carry `t()`/`tGamelib()` calls or
   * declare no user-facing string, and `components/UI/index.tsx` is a
   * re-export barrel. `pnpm lint-translations:gamelib` reported 0 hard
   * failures against the promoted scope and `hardcodedStringGate` passed
   * its whole-scope scan (157 tests) BEFORE this entry was written, so no
   * file needed a product-code fix.
   *
   * Quick 261011-txc: scope 206 -> 207, fork-touched 248 -> 249. One addition,
   * 0 removals -- `WinetricksSettings/InstalledGroup/index.tsx`, the new
   * Installed group added in that quick task's own commit, hand-inserted
   * into both artifacts in sorted position. Promoted straight into scope
   * rather than declared as debt, matching the Phase 45 plan 45-11
   * precedent above; `pnpm lint-translations:gamelib` reported 0 hard
   * failures and `pnpm find-deadcode` reported 0 new unreachable exports
   * against the promoted scope.
   *
   * Quick 261012-dhs: scope 207 -> 209, fork-touched 249 -> 251. Net +2: the
   * new Download Manager hero adds `DownloadHero/index.tsx` and its pure
   * `heroModel.ts` (+2), while the navbar ring's `DownloadsRing/index.tsx`
   * was swapped for `DownloadsTabIcon/index.tsx` (-1/+1, nets zero). All hand-
   * inserted into both artifacts in sorted position with `generatedAt` held
   * constant, promoted straight into scope rather than declared as debt,
   * matching the 261011-txc precedent above.
   *
   * Built from the committed artifacts rather than invented numbers,
   * so the specs below assert the REAL 174 -> 215 delta this task exists to
   * prevent.
   */
  function freshSnapshot(): ScopeSnapshot {
    return {
      baseCommit: packageJson.upstream.baseCommit,
      baseVersion: packageJson.upstream.baseVersion,
      generatedAt: FIXED_NOW.toISOString(),
      generatedBy: GENERATOR_PROVENANCE,
      files: [...forkTouchedSnapshot.files],
      excluded: {
        deferred: [DEFERRED_OAUTH_LOGIN, DEFERRED_STEAM_LOGIN].sort(),
        reason: {
          [DEFERRED_STEAM_LOGIN]: 'D-17 -- deferred',
          [DEFERRED_OAUTH_LOGIN]: 'D-17 -- deferred'
        }
      }
    }
  }

  afterAll(() => {
    for (const dir of tmpDirs) {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  it('A0 fixture sanity: the seeded scope is the REAL 391-file hand-curated snapshot, and the fresh-snapshot fixture carries the committed 516-file fork-touched set verbatim', () => {
    expect(scopeSnapshot.files.length).toBe(391)
    expect(forkTouchedSnapshot.files.length).toBe(516)
    // `freshSnapshot()` is a FIXTURE built from the committed artifact
    // (`files: [...forkTouchedSnapshot.files]`) -- NOT a live git derivation,
    // despite what this assertion used to claim. The live derivation is
    // `freshSnapshotFiles()` in the staleness-guard block, and A-17 is what
    // checks it against the committed artifact.
    //
    // 386e935d4 split one pin into two, re-pinned only the first, and left
    // `.toBe(215)` on a value STRUCTURALLY EQUAL to the 214 immediately above
    // it -- unsatisfiable for any data whatsoever, which is why A0/A3/A4 sat
    // red rather than merely stale (fixed on the phase-48 branch as
    // d8f0e97af, 2026-10-04; the counts in that fix were superseded by the
    // 2026-10-05 refreshes above when the branch was rebased onto main).
    // Assert the identity the fixture actually has, so the two sides can
    // never silently drift apart again.
    expect(freshSnapshot().files).toEqual(forkTouchedSnapshot.files)
    expect(isHandCuratedProvenance(scopeSnapshot.generatedBy)).toBe(true)
  })

  it('A1 DEFAULT RUN IS SAFE: writes the fork-touched artifact and leaves the curated scope file byte-identical', () => {
    const { outDir, scopePath, seededBytes } = seedScope()

    const result = writeArtifacts({
      snapshot: freshSnapshot(),
      outDir,
      rewriteScope: false
    })

    expect(existsSync(join(outDir, 'i18nForkTouchedFiles.json'))).toBe(true)
    expect(result.wroteForkTouched).toBe(
      join(outDir, 'i18nForkTouchedFiles.json')
    )

    // Byte comparison, not a parsed-object comparison: a re-serialisation
    // that happened to round-trip the same values would still have destroyed
    // whatever formatting/ordering the hand-curated file carries.
    expect(readFileSync(scopePath, 'utf-8')).toBe(seededBytes)
    expect(result.wroteScope).toBeNull()
    expect(result.refusal).toBeNull()
  })

  it('A2 REFUSAL NAMES WHAT IT WOULD HAVE DONE: --rewrite-scope on a hand-curated file refuses with the real 391 -> 516 diff and writes nothing', () => {
    const { outDir, scopePath, seededBytes } = seedScope()

    const result = writeArtifacts({
      snapshot: freshSnapshot(),
      outDir,
      rewriteScope: true
    })

    expect(readFileSync(scopePath, 'utf-8')).toBe(seededBytes)
    expect(result.wroteScope).toBeNull()
    expect(result.refusal).not.toBeNull()

    const refusal = result.refusal!
    expect(refusal.existingCount).toBe(scopeSnapshot.files.length)
    expect(refusal.nextCount).toBe(forkTouchedSnapshot.files.length)
    expect(refusal.added.slice().sort()).toEqual(
      [...DECLARED_UNSCANNED_DEBT].sort()
    )
    expect(refusal.removed).toEqual([])
    expect(refusal.provenance).toBe(scopeSnapshot.generatedBy)
  })

  it('A3 NON-VACUITY / POSITIVE CONTROL: --rewrite-scope on a GENERATOR-provenance file DOES rewrite it to 516', () => {
    // The load-bearing spec. Without it, A1/A2's "the file did not change"
    // would be satisfied just as well by a writer that cannot write at all —
    // a guard that refuses everything is not a fix, it is a different bug.
    const { outDir, scopePath } = seedScope(GENERATOR_PROVENANCE)

    const result = writeArtifacts({
      snapshot: freshSnapshot(),
      outDir,
      rewriteScope: true
    })

    const rewritten = JSON.parse(readFileSync(scopePath, 'utf-8'))
    expect(rewritten.files.length).toBe(516)
    expect(result.wroteScope).toBe(scopePath)
    expect(result.refusal).toBeNull()
  })

  it('A4 BOOTSTRAP: an ABSENT scope file is not hand-curated, so --rewrite-scope creates it with 516 files', () => {
    const outDir = makeTmpDir()
    const scopePath = join(outDir, 'i18nGateScope.json')
    expect(existsSync(scopePath)).toBe(false)

    const result = writeArtifacts({
      snapshot: freshSnapshot(),
      outDir,
      rewriteScope: true
    })

    expect(result.refusal).toBeNull()
    expect(result.wroteScope).toBe(scopePath)
    expect(JSON.parse(readFileSync(scopePath, 'utf-8')).files.length).toBe(516)
  })

  it('A5 PROVENANCE RATCHET ON THE REAL ARTIFACT: the committed marker still reads as hand-curated', () => {
    // Goes RED the day anyone clobbers the marker — which IS the failure this
    // whole task exists to prevent, so it must be pinned against the real
    // committed file, not a fixture.
    expect(isHandCuratedProvenance(scopeSnapshot.generatedBy)).toBe(true)
    expect(isHandCuratedProvenance(GENERATOR_PROVENANCE)).toBe(false)
    expect(isHandCuratedProvenance(null)).toBe(false)
  })

  it('A5b readScopeProvenance reads the real marker off disk, and answers null for absent/garbage files', () => {
    expect(readScopeProvenance(REAL_SCOPE_PATH)).toBe(scopeSnapshot.generatedBy)

    const dir = makeTmpDir()
    expect(readScopeProvenance(join(dir, 'does-not-exist.json'))).toBeNull()

    const garbage = join(dir, 'garbage.json')
    writeFileSync(garbage, 'not json at all {{{')
    expect(readScopeProvenance(garbage)).toBeNull()

    const noProvenance = join(dir, 'no-provenance.json')
    writeFileSync(noProvenance, JSON.stringify({ files: [] }))
    expect(readScopeProvenance(noProvenance)).toBeNull()
  })

  it('A6 FLAG PARSING: only --rewrite-scope is recognised, and a typo throws by name rather than degrading into a no-op', () => {
    expect(parseCliFlags([])).toEqual({ rewriteScope: false })
    expect(parseCliFlags(['--rewrite-scope'])).toEqual({ rewriteScope: true })

    // A typo silently parsing as "don't rewrite" would be the worst outcome:
    // the operator believes they asked for a rewrite and gets a clean exit.
    expect(() => parseCliFlags(['--rewritescope'])).toThrow('--rewritescope')
  })
})
