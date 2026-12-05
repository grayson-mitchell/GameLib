---
phase: quick-261203-nwy
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamsvc/src/redeem.rs
  - src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/redeem/deltas.json
  - src/common/types/steam.ts
  - src/frontend/components/UI/RedeemSteamKeyDialog/copy.ts
  - src/frontend/components/UI/RedeemSteamKeyDialog/__tests__/copy.test.ts
  - src/frontend/components/UI/RedeemSteamKeyDialog/index.tsx
  - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
  - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx
  - public/locales/en/gamelib.json
  - meta/i18nCatalogPresenceBaseline.json
  - .planning/todos/pending/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md
  - .planning/todos/completed/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md
  - .planning/todos/pending/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md
  - .planning/todos/completed/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md
files_deleted:
  - .planning/todos/pending/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md
  - .planning/todos/pending/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md
autonomous: true
requirements: ["quick:261203-nwy"]

estimate:
  tokens: 90000
  raw_tokens: 90000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A redeem whose `redeem` lease is refused because the token slot is empty or the CM refused the stored credential answers `{store: steam, outcome: error, message: sign-in-expired}`, and both the redeem dialog and the Humble claim wizard show a sign-in prompt for it"
    - "A signed-out redeem still answers `{store: steam, outcome: error, message: not-connected}`, exactly as `golden/redeem--not-connected` recorded, and the renderer now shows a sign-in prompt for it instead of the connectivity copy"
    - "A refusal the user ends by retrying (token read failed, client not ready, shutting down) answers `message: session-unavailable`, and the renderer shows the existing retry copy for it, for `redeem-failed` and for any word it does not know"
    - "A malformed redeem payload is refused once, by `RedeemPayload::validate`, which the native `redeemSteamKey` channel applies and answers `IPC_INVALID_ARGS`; `gamelib-steamsvc` holds no second payload check"
    - "All 23 recorded `redeem` cases and `MANIFEST.json` stay byte for byte as recorded. The four whose handler-only step the Rust no longer reproduces are named in `redeem/deltas.json`, and the replay proves that only that step differs"
    - "No log line, answer or `Debug` output holds the key: the capture check in `golden_redeem.rs` runs over every new path, and the refused-lease log line names the refusal word only"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamsvc/src/redeem.rs"
      provides: "the refusal-to-message map used by `redeem_once`; the payload check is `validate` alone"
      contains: "sign-in-expired"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs"
      provides: "the refused-lease test derived from the session recordings, the delta table and the guard test that pins it"
      contains: "261203-nwy"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/redeem/deltas.json"
      provides: "the four documented differences from the recorded TypeScript handler"
      contains: "redeem--null-payload"
    - path: "src/frontend/components/UI/RedeemSteamKeyDialog/copy.ts"
      provides: "an `error` copy chosen by the answer's `message`"
      contains: "signInExpired"
    - path: "public/locales/en/gamelib.json"
      provides: "the two new English bodies"
      contains: "signInExpired"
  key_links:
    - from: "redeem_once (redeem.rs)"
      to: "RedeemReply::error -> to_wire -> redeem_steam_key (src-tauri/src/steamsvc_dispatch.rs)"
      via: "the refusal-to-message map over `AcquireReply::Refused(refusal)`"
      pattern: "AcquireReply::Refused\\(refusal\\)"
    - from: "window.api.redeemSteamKey result.message"
      to: "redeemOutcomeCopy (copy.ts) in RedeemSteamKeyDialog and HumbleClaimWizard"
      via: "a fourth, optional `message` argument"
      pattern: "redeemOutcomeCopy\\("
    - from: "decode_redeem (steamsvc_dispatch.rs)"
      to: "RedeemPayload::validate"
      via: "the one payload check, answered IPC_INVALID_ARGS"
      pattern: "RedeemPayload::validate"
---

<objective>
Close the two `minor` Steam redeem todos of `gamelib-steamsvc`:

1. `2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause`: every refused `redeem` lease answers `not-connected`, and the
   renderer shows the same connectivity copy for a credential Steam refused as for a Keychain read that timed out.
2. `2026-12-02-steam-redeem-handler-repeats-the-schema-check`: `RedeemPayload::from_untrusted` and `redeem_untrusted` repeat the
   inbound schema's check, reachable only by a direct call.

**Checked against `2a8385417`. Both describe the Rust as it is. Three of the files the batch item names need no edit:**

| named file | state | why no edit |
|---|---|---|
| `src/backend/storeManagers/steam/userRedeem.ts` | deleted in 90-17 (`b6ab6264e`) | the TS original is gone; its recordings stay as parity evidence |
| `src/backend/sidecar/steamAuthFlowRegistration.ts` | its `redeemSteamKey` registration deleted in 90-15 (`4d1f6da44`) | the header paragraph that describes the WR-03 check is labelled history by the module doc (lines 7-10) |
| `src-tauri/src/steamsvc_dispatch.rs` | `decode_redeem` already applies `RedeemPayload::validate` alone and answers `IPC_INVALID_ARGS` | the native channel is already what todo 2's fix note asks for; only the crate's dead second check is left. Its signed-out test (`the_redeem_boundary_and_a_refused_session_answer_the_recorded_payloads`) still answers `not-connected` under this plan and is run unchanged |

The renderer ignores `message` today: `redeemOutcomeCopy` (`copy.ts`) maps every `error` to "Couldn't reach Steam to redeem this
key. Check your connection and try again.", in both consumers (`RedeemSteamKeyDialog` and `HumbleClaimWizard`'s key hand-off
banner). So todo 1 needs the renderer change "in step" its own note asks for. This quick task is the deliberate decision the note
says the change must not be made without.

**Decisions (Claude's discretion; record them in the SUMMARY).**

- D-01, three `message` words for a refused `redeem` lease, chosen by the remedy and matching the house sign-in vocabulary
  (`signInState.ts`: `not-connected` is "not logged in", `expired` is a refused or missing credential):
  - `NotSignedIn` keeps `not-connected`. That is the recorded answer of `golden/redeem--not-connected` and the shell test, so no
    golden changes for todo 1.
  - `TokenAbsent` and `LogonRejected` answer `sign-in-expired`. Both already send the `expired` verdict in `acquire_inner`.
    `LogonRejected` means a refused credential only: `gamelib-steamcm`'s session (`session.rs` near lines 1116 and 1263) emits it
    only when `is_credential_refusal` holds and reports every other logon failure as `ClientNotReady`. So no read of
    `logon_failure()` is needed.
  - `ShuttingDown`, `TokenUnreadable` and `ClientNotReady` answer `session-unavailable`, a new word, because `not-connected` now
    means signed out.
  The map is one exhaustive `match` with no wildcard arm, so a seventh `AcquireRefusal` will not compile until someone decides it.
- D-02, the renderer: `not-connected` shows a sign-in prompt, `sign-in-expired` an expired-sign-in prompt, and every other `error`
  (`session-unavailable`, `redeem-failed`, a word it does not know, or none) keeps today's retry copy. Both new bodies say the key
  was not redeemed. It was not: a refused lease means `redeem_key` was never called, and the user needs to know the key is not spent.
- D-03: `verify_ambiguous` keeps `redeem-failed` for its refused second lease. There the request has already gone out, and the
  answer is about an uncertain redeem, not about the session. Leave it alone.
- D-04, todo 2: delete `from_untrusted` and `redeem_untrusted`. The recordings are not edited. The four cases whose
  `redeemSteamKey.handlerOnly` step recorded the TS handler's answer are replayed as documented deltas (`redeem/deltas.json`), and
  the expectation is derived from each case's own `validateInbound` step, never written by hand. This is the house pattern of quick
  261203-chw (`session/deltas.json`) and 261203-7fy (`client_setup/deltas.json`).

Purpose: a user whose Steam sign-in has lapsed is told to sign in, not to check a working connection. The redeem crate loses
dead code that looked like a security boundary.
Output: the map and its tests, the renderer copy in both consumers, two English bodies and the presence baseline, one deltas file,
and the two todos closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md
@.planning/todos/pending/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md
@src-tauri/crates/gamelib-steamsvc/src/redeem.rs
@src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs

Conventions: load `Skill("gamelib-conventions")` before writing a `<verify>`-relevant file or a todo. Prettier was measured for
every path of this plan on 2026-12-03 (prettier 3.7.4): the five `.ts`/`.tsx` paths are `"ignored": false` (typescript), and
`meta/i18nCatalogPresenceBaseline.json` is `"ignored": false` (json). `redeem.rs` and `golden_redeem.rs` have no prettier parser, so
`cargo fmt` is their formatter. `redeem/deltas.json`, `public/locales/en/gamelib.json` and everything under `.planning/` are
`"ignored": true`, so a prettier check over them would prove nothing and is left out on purpose.

Working tree: three unrelated files are already modified and must stay unstaged and untouched:
`src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`, `src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs`,
`src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`. Stage every commit by explicit path
(`git add <path> ...`), never `git add -A` or `git add .`, and check `git diff --cached --name-only` before each commit.

Windows: jest suites can be red locally at baseline (CI is ubuntu-only). Record each suite's step 0 result; if a suite is red before
any edit, say so in the SUMMARY and judge it by "no new failure", not by green.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A refused redeem lease answers its cause, and the copy turns it into a sign-in or a retry prompt</name>
  <files>src-tauri/crates/gamelib-steamsvc/src/redeem.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs, src/common/types/steam.ts, src/frontend/components/UI/RedeemSteamKeyDialog/copy.ts, src/frontend/components/UI/RedeemSteamKeyDialog/__tests__/copy.test.ts</files>
  <read_first>
    - `src-tauri/crates/gamelib-steamsvc/src/redeem.rs`: `redeem_once`, `RedeemReply::error`, `verify_ambiguous` (left alone per D-03), the `mod tests` at the end.
    - `src-tauri/crates/gamelib-steamsvc/src/session.rs`: `AcquireRefusal` and `as_str` (lines 70-105) and `acquire_inner` (lines 286-390), which shows where each refusal comes from.
    - `src-tauri/crates/gamelib-steamcm/src/session.rs` around lines 1110-1125 and 1258-1272: `logon-rejected` is emitted only for a credential refusal (D-01).
    - `src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs`: the capture logger, `PausedClock`, `replay` and how it builds a `SessionPolicy`.
    - `src-tauri/crates/gamelib-steamsvc/tests/common/mod.rs`: `ScriptedCm::new`, `ScriptedCm::with_arg_map` (rewrites every argument the Rust sends before comparing), `ScriptedTokenSource::new`, `RecordingConfig::seeded`, `RecordingSink::new`, `load_family`, `Step::rust`/`Step::rust_main`/`Step::keyring`.
    - `src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs`: which of `rust()`/`rust_main()` its replay scripts the policy's CM with (it filters `SHIM_CHANNELS`); use the same.
    - The step 0 of four session recordings under `tests/fixtures/golden/session/`: `session--token-absent-sets-credentials-missing`, `session--logon-rejected-credential`, `session--token-unreadable-timeout`, `session--acquire-rejects-client-not-ready`. Each step 0 is one `acquireAuthenticated` with input `{reason: user-install}`, refused with `result.reason` naming the refusal word.
    - `src/frontend/components/UI/RedeemSteamKeyDialog/copy.ts` and its `__tests__/copy.test.ts`; `src/common/types/steam.ts` (`RedeemKeyResult`).
  </read_first>
  <behavior>
    - Rust unit test in `redeem.rs` `mod tests`, `every_refusal_has_the_message_of_its_remedy`: for all six `AcquireRefusal` variants, the map answers `not-connected` for `NotSignedIn`; `sign-in-expired` for `TokenAbsent` and `LogonRejected`; `session-unavailable` for `ShuttingDown`, `TokenUnreadable` and `ClientNotReady`.
    - Rust integration test in `golden_redeem.rs`, `a_refused_lease_answers_the_cause_and_never_the_key` (`#[tokio::test(start_paused = true)]`, `captured()` first): for each of the four session recordings above, build the policy from that recording's step 0 alone (seed config, the keyring entries as a `ScriptedTokenSource`, the CM entries as a `ScriptedCm` whose `with_arg_map` rewrites the `reason` of a `steamcm_session_acquire` argument object from `redeem` to the recorded `user-install`), call `redeem(&policy, &*cm, RedeemPayload::new(KEY.to_string()))`, and expect the wire answer `{store: steam, outcome: error, message: M}`, where M is taken from the recorded `result.reason`: `token-absent` and `logon-rejected` give `sign-in-expired`, and `token-unreadable` and `client-not-ready` give `session-unavailable`. Then `cm.finish()` and `source.finish()` are both `Ok` (no `steamcm_redeem_key`, nothing unrecorded), a captured line names `session refused (<recorded word>)`, and no captured line holds `KEY` or the token mark.
    - Jest, `copy.test.ts`: `redeemOutcomeCopy('error', t, undefined, 'not-connected')` is the not-signed-in body; with `'sign-in-expired'` it is the expired body; with `'session-unavailable'`, `'redeem-failed'` and no message it is today's retry body. The distinctness test grows to seven messages (the five outcomes, plus `error` with each of the two new words), all distinct. A throwing `t` still yields each new English body.
  </behavior>
  <action>
**Step 0 (before any edit):** from `src-tauri`, run `cargo test -j 2 -p gamelib-steamsvc --test golden_redeem` and `cargo test -j 2 -p gamelib-steamsvc --lib redeem::`, and from the repo root the copy jest suite. Record the passed and failed counts for the SUMMARY.

**RED:** write the three tests of `<behavior>` first and run them. Expected: the integration test fails on all four recordings with an answer of `not-connected`; the unit test does not compile (the map does not exist yet); the copy tests fail because the fourth argument is ignored. Commit only the two test files: `test(quick-261203-nwy): pin the cause of a refused Steam redeem lease`.

**GREEN, Rust (`redeem.rs`), per D-01:**
- Add a private `refusal_message(refusal: AcquireRefusal) -> &'static str`: one exhaustive `match` with no wildcard arm, giving the three words of D-01. Its doc comment says the word is chosen by what ends the refusal: signing in or retrying. It also names the renderer consumer (`src/frontend/components/UI/RedeemSteamKeyDialog/copy.ts`) and the TS union in `src/common/types/steam.ts` as the two places that must change in step. Import `AcquireRefusal` from `crate::session`.
- In `redeem_once`, bind the refusal (`AcquireReply::Refused(refusal)`), answer `RedeemReply::error(refusal_message(refusal))`, and change the log line to `Steam redeemKey: session refused (<refusal.as_str()>) - skipping redeemKey call`. The word is the fixed vocabulary of `AcquireRefusal::as_str`; nothing from the payload or the token goes into the line.
- Do not touch `verify_ambiguous` (D-03) or `failed`.

**GREEN, TypeScript, per D-02:**
- `src/common/types/steam.ts`: export `RedeemErrorMessage`, the union of `'not-connected' | 'sign-in-expired' | 'session-unavailable' | 'redeem-failed'`, with a comment naming `redeem.rs` as the producer. Type `RedeemKeyResult.message` with it and update the trailing comment. `ipcSchemaSnapshot.json` records only the type name `RedeemKeyResult`, so the IPC contract is unchanged.
- `copy.ts`: add a fourth optional parameter `message?: RedeemErrorMessage` to `redeemOutcomeCopy`. Only the `case 'error': default:` block reads it. `not-connected` gives `t('gamelib:redeemKey.notSignedIn', ...)` with the English default "GameLib isn't signed in to Steam, so this key wasn't redeemed. Sign in to Steam, then redeem it." `sign-in-expired` gives `t('gamelib:redeemKey.signInExpired', ...)` with "Your Steam sign-in has expired, so this key wasn't redeemed. Sign in to Steam again, then redeem it." Anything else keeps the existing `gamelib:redeemKey.error` body unchanged. Use the file's own assign-then-`t`-then-catch fallback idiom for each, and keep `tone: 'error'`. Add one line to the header comment: an `error` names its cause in `message` (quick 261203-nwy), and a refusal the user ends by signing in gets a sign-in prompt. The English strings must match the catalogue entries Task 2 adds, character for character.

Run the four commands of step 0 again (GREEN). Commit the three source files: `fix(quick-261203-nwy): a refused Steam redeem says whether to sign in or retry`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test golden_redeem   # EXPECT 0 failed; one more passed than at step 0 (the refused-lease test), and redeem_classifies_and_answers_what_the_typescript_did still passes (golden/redeem--not-connected answers not-connected, unchanged)</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --lib redeem::   # EXPECT 0 failed; one more passed than at step 0 (every_refusal_has_the_message_of_its_remedy)</automated>
    <automated>pnpm exec jest --runTestsByPath src/frontend/components/UI/RedeemSteamKeyDialog/__tests__/copy.test.ts   # EXPECT 0 failed</automated>
    <automated>pnpm -s codecheck   # EXPECT exit 0: the new parameter is optional, so both existing callers still type-check</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check   # EXPECT exit 0. The formatter for the two Rust files: prettier has no Rust parser (measured)</automated>
    <automated>npx prettier --check src/common/types/steam.ts src/frontend/components/UI/RedeemSteamKeyDialog/copy.ts src/frontend/components/UI/RedeemSteamKeyDialog/__tests__/copy.test.ts   # EXPECT "All matched files use Prettier code style!"; all three are "ignored": false (measured)</automated>
  </verify>
  <done>A refused `redeem` lease answers the word of its remedy for all six refusals. The four session recordings drive it end to end through `SessionPolicy` with no CM redeem and no key in any log line. `redeemOutcomeCopy` turns `not-connected` and `sign-in-expired` into the two new bodies and everything else into the retry body. Two commits: the RED tests, then the fix.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The redeem dialog and the Humble claim wizard show the cause, in the en catalogue</name>
  <files>src/frontend/components/UI/RedeemSteamKeyDialog/index.tsx, src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx, src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json</files>
  <read_first>
    - `src/frontend/components/UI/RedeemSteamKeyDialog/index.tsx`: the state hooks (lines 37-43), `resetAndClose`, `onRedeem` (the malformed-key early return, the `try` that calls `window.api.redeemSteamKey`, the `catch`), and where `redeemOutcomeCopy` is called (around line 117).
    - `src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx`: the `redeemOutcome`/`redeemedPackage` state (around lines 105-120), the redeem `try`/`catch` (around lines 261-273), and the two `redeemOutcomeCopy` calls (around line 405, the terminal success panel, which needs no message, and around line 672, the key hand-off banner, which does).
    - `src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx`: the test "falls back to the manual key hand-off when Steam declines the redeem (260823-op3)" (around line 370), the shape to copy.
    - `public/locales/en/gamelib.json` lines 720-727 (`redeemKey`, sorted keys, 4-space indent).
    - `.planning/quick/261203-a4l-fix-the-two-token-store-todos-that-share-one-root-at-plannin/261203-a4l-PLAN.md` lines 160-165 and 260-285: how the presence baseline is regenerated on Windows and checked.
  </read_first>
  <behavior>
    - Wizard test "tells the user to sign in again when Steam's sign-in has expired (261203-nwy)": the reveal succeeds and `redeemSteamKey` resolves `{store: 'steam', outcome: 'error', message: 'sign-in-expired'}`. The key hand-off banner contains "Your Steam sign-in has expired", the revealed key is still on screen, and `humbleMarkRedeemed` is not called.
    - Wizard test "tells the user to sign in when GameLib is not signed in to Steam (261203-nwy)": the same, with `message: 'not-connected'`, and the banner contains "isn't signed in to Steam".
    - Wizard test: with `message: 'session-unavailable'`, the banner contains "Check your connection" (today's retry copy).
  </behavior>
  <action>
**Step 0:** run the wizard suite, the two dialog suites and the two meta i18n suites named in `<verify>`, and record their counts.

**RED:** add the three wizard tests of `<behavior>`, run the suite, and see the first two fail (the banner shows the connectivity copy).

**GREEN, per D-02:**
- `RedeemSteamKeyDialog/index.tsx`: add state `errorMessage` typed `RedeemErrorMessage | undefined`. In `onRedeem`, set it from `result.message` next to `setOutcome(result.outcome)`. Clear it (`undefined`) in the `catch`, on the malformed-key early return, and in `resetAndClose`. Pass it as the fourth argument of `redeemOutcomeCopy`. The input's `onChange` reset of `outcome` already hides the copy, so it needs no change.
- `HumbleClaimWizard/index.tsx`: add state `redeemMessage` of the same type. Set it in the `try` from `result.message`, and to `undefined` in the `catch`, set alongside `setRedeemOutcome`. Pass it as the fourth argument of the key hand-off banner's `redeemOutcomeCopy` call only; the terminal success panel's call stays as it is.
- `public/locales/en/gamelib.json`: add `notSignedIn` and `signInExpired` under `redeemKey`, with exactly the English defaults of `copy.ts` (Task 1). Keep the keys sorted (`alreadyOwned, error, invalid, notSignedIn, rateLimited, signInExpired, successNoPackage, successWithPackage`) and the 4-space indent. Edit only the `en` catalogue: the other locales fall back to it, and the presence baseline records the gap.
- Regenerate the presence baseline from the repo root in Git Bash. The pnpm script uses `export`, which cmd does not have, so run the writer directly: `LINT_TRANSLATIONS_NAMESPACES=gamelib LINT_TRANSLATIONS_WRITE_BASELINE=1 node meta/runTs.cjs --bundle --platform=node --target=node21 meta/lintTranslations.ts`. Never hand-edit it: `totalPairs` is derived. The diff should be `generatedAt`, `totalPairs`, and two new `missing` entries, `redeemKey.notSignedIn` and `redeemKey.signInExpired`, each listing the locales that lack it. If a merge with another batch item later conflicts in this file, regenerate it on the merged tree rather than merging by hand.

Run the suites again (GREEN). Commit the five files:
`fix(quick-261203-nwy): the redeem dialog and the Humble claim wizard prompt a sign-in when Steam needs one`.
  </action>
  <verify>
    <automated>pnpm exec jest --testTimeout=60000 --runTestsByPath src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx src/frontend/components/UI/RedeemSteamKeyDialog/__tests__/copy.test.ts src/frontend/components/UI/RedeemSteamKeyDialog/__tests__/redeemSteamKeyDialogStylesheet.test.ts   # EXPECT 0 failed; the wizard suite has three more passed than at step 0</automated>
    <automated>pnpm exec jest --runTestsByPath meta/__tests__/lintTranslations.test.ts meta/__tests__/i18nParserConfig.test.ts   # EXPECT 0 failed: the catalogue and the regenerated baseline agree</automated>
    <automated>pnpm i18n --fail-on-update && git diff --exit-code --stat -- public/locales   # EXPECT exit 0 after the commit: the parser neither adds, drops nor re-sorts a key, so the copy.ts defaults and the catalogue match</automated>
    <automated>pnpm -s codecheck && pnpm -s find-deadcode   # EXPECT both exit 0; RedeemErrorMessage has consumers outside its module</automated>
    <automated>pnpm exec eslint --ext .ts,.tsx src/frontend/components/UI/RedeemSteamKeyDialog src/frontend/screens/Humble/Keys/components/HumbleClaimWizard src/common/types/steam.ts   # EXPECT 0 errors, and no more warnings than at step 0</automated>
    <automated>npx prettier --check src/frontend/components/UI/RedeemSteamKeyDialog/index.tsx src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/__tests__/index.test.tsx meta/i18nCatalogPresenceBaseline.json   # EXPECT "All matched files use Prettier code style!"; all four are "ignored": false (measured). public/locales/en/gamelib.json is prettier-ignored (measured), so it is checked by the i18n parser line above instead</automated>
  </verify>
  <done>Both consumers pass the answer's `message` to the copy. A lapsed or missing Steam sign-in reads as a sign-in prompt in the redeem dialog and in the Humble key hand-off banner, and a transient refusal keeps the retry copy. The en catalogue holds both bodies, the presence baseline was regenerated by its writer, the i18n parser changes nothing, and the commit is made.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: The redeem payload is checked once, the four handler-only recordings are documented deltas, and both todos are closed</name>
  <files>src-tauri/crates/gamelib-steamsvc/src/redeem.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_redeem.rs, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/redeem/deltas.json, .planning/todos/pending/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md, .planning/todos/completed/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md, .planning/todos/pending/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md, .planning/todos/completed/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md</files>
  <read_first>
    - `src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs`: the module doc paragraph on deltas (lines 27-40), `DELTAS`/`delta_of` (lines 66-95), and `the_documented_deltas_are_exactly_those_this_replay_treats_differently` (from line 527). This is the pattern to mirror.
    - `src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/session/deltas.json`: the reason style (quick id first, what the TS did, what the Rust does, which step differs, where the expectation is derived from, "never re-recorded"), 2-space JSON, sorted keys, trailing newline (the harness writer is `JSON.stringify(value, null, 2)` plus a newline).
    - The four recordings `redeem--empty-key`, `redeem--malformed-store`, `redeem--non-string-key`, `redeem--null-payload`. Each has step 0 `validateInbound` (`result.verdict.rejection` is the IPC_INVALID_ARGS text) and step 1 `redeemSteamKey.handlerOnly` with the same input (the TS handler's answer).
    - `src/backend/testUtils/steamServicesOracle/harness.ts` line 537 (`RESERVED` holds `deltas`, so the retired TS oracle's manifest check ignores the new file).
    - `.planning/todos/completed/2026-12-02-steam-token-failed-clear-and-write-are-silent.md`: the form of a `## Resolution (2026-12-03)` section.
  </read_first>
  <behavior>
    - The replay's `redeemSteamKey.handlerOnly` arm answers by the one check: for a case in the delta table, `RedeemPayload::validate(step.input())` is refused with exactly the `rejection_text` that the same case's `validateInbound` step, with an equal input, recorded. A handler-only step in a case outside the table is a problem. The per-step config check and the end-of-case `cm.finish()`/`source.finish()` still run, so no CM or keyring call is allowed.
    - `the_documented_deltas_are_exactly_those_this_replay_treats_differently`: the keys of `redeem/deltas.json`, the delta table, and the ids of the cases holding a `redeemSteamKey.handlerOnly` step are the same four. Each reason is longer than 150 characters, names `261203-nwy`, and holds no `/Users/`. For each delta case the recorded handler-only answer is an `error` answer (so the replay differs from the recording and is not vacuous), and an earlier `validateInbound` step with an equal input recorded `ok: false`.
    - `a_transport_error_text_is_never_logged` keeps its assertions, now reaching `redeem` through `RedeemPayload::validate(...)` on the recorded payload.
  </behavior>
  <action>
**Step 0:** from `src-tauri`, run `cargo test -j 2 -p gamelib-steamsvc --no-fail-fast` and record the totals (this already includes Task 1's tests).

**Tests first (per D-04):** in `golden_redeem.rs`:
- Add `const DELTAS: &[&str]` with the four case ids and `const DELTA_QUICK: &str = "261203-nwy"`.
- Rewrite the `redeemSteamKey.handlerOnly` arm as `<behavior>` describes, deriving the expected refusal from the case's own `validateInbound` step.
- Add the guard test.
- Move `a_transport_error_text_is_never_logged` onto `RedeemPayload::validate` plus `redeem`, and drop the handler entry point from the `use gamelib_steamsvc::redeem::{...}` line.
- Extend the module doc by one paragraph in the style of `golden_session.rs`: the four cases are deltas, the recordings stay as the TypeScript wrote them, the TS handler was deleted in 90-15, so a case is never re-recorded and `deltas.json` is the record.

RED: run `cargo test -j 2 -p gamelib-steamsvc --test golden_redeem` before `deltas.json` exists. The guard test must fail on the missing file; record the line for the SUMMARY.

Then write `tests/fixtures/golden/redeem/deltas.json`: four sorted keys, one reason each, in the `session/deltas.json` style. Each reason says:
- Quick 261203-nwy.
- The recorded TypeScript handler checked the payload a second time after the inbound schema and answered the generic error with its own message. That answer was reachable only by calling the handler directly, because the schema refuses the same payload first.
- The Rust has one check, `RedeemPayload::validate`. The native `redeemSteamKey` channel applies it once (`decode_redeem`, `steamsvc_dispatch.rs`) and answers IPC_INVALID_ARGS with the failing paths and codes.
- Only step 1 differs. The replay expects the refusal that step 0 of the same case recorded, derived from the recording, never by hand.
- Step 0, the absence of any CM or keyring call and the config document are the recorded ones.
- The handler went in 90-15, so the case is never re-recorded and this delta is its record.

Do not edit any recorded case file or `MANIFEST.json`. Run the same test again: the guard test and the replay now pass while `redeem.rs` still holds the unused second check.

**Remove the second check (`redeem.rs`):**
- Delete the associated function `RedeemPayload::from_untrusted` and the free function `redeem_untrusted`, with their doc comments.
- Rewrite the module doc's first sentence so the boundary is the inbound schema alone: `RedeemPayload::validate`, applied once by the native channel's `decode_redeem`, with quick 261203-nwy named as dropping the TS handler's repeat check.
- Update `validate`'s doc: replace "90-15's Args struct sits on this" with a sentence naming `decode_redeem` in `src-tauri/src/steamsvc_dispatch.rs` as its one caller on the wire.
- Keep `RedeemPayload::new`; the tests and `validate` use it.

Run every command in `<verify>`, starting the shell's `steamsvc_dispatch` test build with `run_in_background` because it is slow. Commit `redeem.rs`, `golden_redeem.rs` and `deltas.json`:
`refactor(quick-261203-nwy): the Steam redeem checks its payload once, at the native channel`.

**Close the todos:** `git mv` both todos from `.planning/todos/pending/` to `.planning/todos/completed/` with the same file names, frontmatter and body unchanged, and append a `## Resolution (2026-12-03)` section to each, in plain sentences, saying only what was run:
- Refusal cause: quick 261203-nwy and the fix commits of Tasks 1 and 2. The three words and why (D-01, including that `logon-rejected` is only a credential refusal in `gamelib-steamcm`). The renderer change made in step in both consumers (D-02), and that `golden/redeem--not-connected` did not change. Evidence: the RED lines and the counts after. Owed, not run: a real lapsed Steam sign-in or empty token slot in the running app, on any OS.
- Schema check: quick 261203-nwy and the refactor commit. Where the todo was not exact: the native channel had already been parsing with `validate` alone since 90-15, so only the crate's dead code was left. The four recordings are kept, and their difference is in `redeem/deltas.json`. Evidence and counts.

Commit both moves: `docs(quick-261203-nwy): close the two Steam redeem todos`. Then run `graphify update .` (CLAUDE.md, after code changes) and report its result. Do not push, and do not write STATE.md, ROADMAP.md or BATCH.json.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast   # EXPECT 0 failed; one more passed than at step 0 (the guard test), redeem_classifies_and_answers_what_the_typescript_did still passes over all 23 cases</automated>
    <automated>! grep -rnE 'fn (from|redeem)_untrusted|(from|redeem)_untrusted\(' src-tauri/crates src-tauri/src --include=*.rs   # EXPECT exit 0 and no output: no second payload check and no caller of one is left</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check   # EXPECT exit 0. The formatter for this task: prettier has no Rust parser, and deltas.json and .planning/ are prettier-ignored (both measured), so this task carries no prettier check</automated>
    <automated>cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short   # EXPECT no warning line that names gamelib-steamsvc</automated>
    <automated>cd src-tauri && cargo test -j 2 --bin gamelib-shell steamsvc_dispatch   # EXPECT 0 failed, the same count as before the work: decode_redeem and the signed-out not-connected answer are unchanged. Slow to build: start with run_in_background and wait</automated>
    <automated>pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamSvcRedeem.oracle.test.ts   # EXPECT 0 failed: the retired oracle's manifest check accepts the new deltas.json</automated>
    <automated>out=$(git log --format= --name-only --grep='quick-261203-nwy' -- src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden) && test "$(printf '%s\n' "$out" | sort -u)" = src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/redeem/deltas.json   # EXPECT exit 0 after the commits: no recorded case and no MANIFEST.json changed</automated>
    <automated>for t in 2026-12-02-steam-redeem-handler-repeats-the-schema-check 2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause; do test ! -e ".planning/todos/pending/$t.md" && grep -q '^## Resolution (2026-12-03)' ".planning/todos/completed/$t.md" || { echo "not closed: $t"; exit 1; }; done   # EXPECT exit 0 and no output</automated>
    <automated>pnpm -s planning-gates   # EXPECT "12/12 planning gates passed."; run with a 300000 ms timeout</automated>
  </verify>
  <done>`gamelib-steamsvc` has one payload check, `validate`. The four handler-only recordings replay as documented deltas whose expectation comes from their own schema step, and the guard test pins exactly those four. The shell's dispatch tests and the retired oracle still pass. Both todos are in `completed/` with a Resolution that names what was run and what is owed. Two commits made, and `graphify update .` run.</done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high. No threat here is high.

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer -> native `redeemSteamKey` channel | an untrusted payload; the key is a one-shot credential |
| Steam CM / OS password store -> `SessionPolicy` -> redeem | a refusal word chosen by the session, never by the payload |
| shell -> renderer | the answer `{store, outcome, message?, packageList?}`, rendered as copy |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-nwy-01 | Tampering | removing the handler's second check (`redeem.rs`) | low | mitigate | `RedeemPayload::validate` is the only path from a wire `Value` to a payload. `decode_redeem` applies it before any session work, and the replay proves it refuses each of the four handler-only inputs with the recorded paths and codes. The deleted check admitted strictly more than `validate` does (no length bound, extra keys allowed), so nothing it refused gets through now |
| T-nwy-02 | Information disclosure | the new log line and `message` words | low | mitigate | The log line names `AcquireRefusal::as_str`, a fixed six-word vocabulary, and the message is one of four `&'static str`. The capture logger in `golden_redeem.rs` asserts no line holds the key or the token mark over every new path |
| T-nwy-03 | Information disclosure | `sign-in-expired` tells the renderer that the stored credential lapsed | low | accept | The renderer already knows this from the `credentialsMissing` flag and the `expired` sign-in state, so no new fact crosses the boundary |
| T-nwy-04 | Repudiation | a transient refusal shown as a sign-in prompt, leading to a needless sign-out and sign-in | low | mitigate | The map is exhaustive with no wildcard arm. `LogonRejected` is emitted by `gamelib-steamcm` only for a credential refusal (every other logon failure is `ClientNotReady`), and the session recordings pin both sides |
| T-nwy-SC | Tampering | package installs | low | accept | Nothing is installed: no manifest and no lockfile change |
</threat_model>

<verification>
- The whole `gamelib-steamsvc` crate passes, with its step 0 count plus three (one unit test, the refused-lease test, the guard test), and all 23 `redeem` recordings replay.
- `redeem/deltas.json` is the only path under `tests/fixtures/golden` in this plan's commits.
- The shell's `steamsvc_dispatch` tests and the retired redeem oracle pass unchanged.
- The copy, wizard and i18n suites pass. `pnpm i18n --fail-on-update` changes nothing, and the baseline was written by its writer.
- `git status --short` after the last commit still lists exactly the three pre-existing modified files, unstaged, and nothing else from this plan.
</verification>

<success_criteria>
- A user whose Steam sign-in lapsed, or who is signed out, is told to sign in (in the redeem dialog and in the Humble key hand-off), not to check their connection. A transient refusal still says to try again.
- The redeem crate has one payload check, and the documented deltas record why four recordings differ.
- Both todos are in `completed/` with their Resolutions.
</success_criteria>

<output>
Create `.planning/quick/261203-nwy-fix-the-two-steam-redeem-todos-at-planning-todos-pending-202/261203-nwy-SUMMARY.md` when done.
</output>
