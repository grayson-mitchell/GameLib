---
phase: quick-261203-a4l
plan: 01
subsystem: steam
tags: [steamsvc, token-store, sign-in, sign-out, keychain, dialog, i18n]
requires:
  - 261203-a4k
provides:
  - "CachedToken::write and CachedToken::clear answer the store's own Result, and every caller acts on it"
  - "SignInSink::token_notice (required) and TokenNotice { NotSaved, NotRemoved }"
  - "a sign-in whose token write the store refused commits nothing; a sign-out whose delete the store refused still signs out and tells the user"
affects: [gamelib-steamsvc, gamelib-shell]
tech-stack:
  added: []
  patterns: ["notice port on the existing sink, rendered by the shell through the existing showDialog frame", "documented golden delta derived from recordings"]
key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/signin_token_store_failure.rs
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/token.rs
    - src-tauri/crates/gamelib-steamsvc/src/ports.rs
    - src-tauri/crates/gamelib-steamsvc/src/signin.rs
    - src-tauri/src/steamsvc_dispatch.rs
    - src-tauri/src/shortcuts_dispatch.rs
    - src-tauri/crates/gamelib-steamsvc/tests/signin_harness/mod.rs
    - src-tauri/crates/gamelib-steamsvc/tests/common/mod.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_qr.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_credentials.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signout.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_token.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs
    - src-tauri/crates/gamelib-steamsvc/tests/token_source.rs
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_qr/deltas.json
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
decisions:
  - "A failed delete does not undo the sign-out; the user is told once."
  - "A failed write undoes the sign-in before anything is committed, and deletes nothing."
  - "One notice path (SignInSink::token_notice) for both, because the background finalise has no return value that can reach the shell."
metrics:
  duration: "about 15 minutes of edits plus cargo builds (wall clock not measured)"
  completed: 2026-12-03
status: complete
commits: 5
plan_head_before: ade9a76b1f53f5a7fc5796cce50bfbb1963afac2
plan_head_after: 4898de8068dd79d1b7eff7e2d1486036039dc1e4
actuals:
  tokens: 0
  tasks: 3
  commits: 5
---

# Phase quick-261203-a4l Plan 01: the two token-store todos Summary

`CachedToken::write` and `clear` now answer the token store's own result, and the three callers in `signin.rs` act on it:
a sign-out whose delete is refused still signs out and shows one dialog, and a sign-in whose write is refused commits
nothing, settles on `error` and shows one dialog.

## Commits

| Task | Commit | Message |
| --- | --- | --- |
| 1 RED | `b68cbb7f6` | test(quick-261203-a4l): pin what a failed Steam token delete leaves and says |
| 1 GREEN | `97b68280c` | fix(quick-261203-a4l): a Steam sign-out that cannot delete the stored token tells the user |
| 2 RED | `f6bd1c4e5` | test(quick-261203-a4l): pin a Steam sign-in whose token could not be stored |
| 2 GREEN | `b991a41f0` | fix(quick-261203-a4l): a Steam sign-in whose token was not stored is not completed |
| 3 | `4898de806` | docs(quick-261203-a4l): close the two Steam token store todos |

`commits: 5` is measured (`git rev-list --count ade9a76b1..HEAD`), not narrated. Nothing is pushed.

## What changed

- `token.rs`: `write` and `clear` return `Result<(), TokenFailure>`, the source's own answer, in the old order
  (invalidate, source, cache only when confirmed). The module header says a refused call is never silent.
- `ports.rs`: `TokenNotice { NotSaved, NotRemoved }` with fixed words `not-saved` and `not-removed`, and
  `SignInSink::token_notice`, required with no default body (a sink that stays silent has to say so).
- `signin.rs`:
  - `sign_out` keeps the answer of `clear`, goes on exactly as before, and after `SignedOut` logs one warning and
    sends `NotRemoved` when the delete was refused.
  - `run_finalize` deletes in the superseded branch only after a write that landed. A refused delete there sends
    `NotRemoved` only when the sign-out count moved (after a newer start the newer attempt's write replaces the slot).
  - `run_finalize` on a live slot with an unconfirmed write logs one error line, sends `NotSaved` and answers the new
    `FinalizeError::TokenNotSaved` (log name `TokenNotSavedError`). `isLoggedIn`, `credentialsMissing`, `note_signed_in`,
    `SignedIn`, the CM logon and `userData` are all after that return. The existing readers of the memo (`finalize_in_background`,
    `wait_settle_loop`, `submit_guard`) already turn an `Err` into `error` / `expired`, so none of them changed.
  - Module header: the finalise bullets are updated and the new fence is marked as a documented delta.
- `steamsvc_dispatch.rs`: `ShellSignInSink` is a struct (emitter and a boxed catalogue loader). `token_notice` logs the
  fixed word, loads the catalogue, and pushes one `showDialog` frame (title, body, `ERROR`, null) built with
  `shortcuts_dispatch::dialog_frame` (now `pub(crate)`). One constant table (`notice_text`) holds the keys and English
  defaults. The production loader reads the locales folder and the language when a notice is shown, through
  `humble_dispatch::load_catalog`, so boot reads nothing more than before and a language change applies. No test calls
  that loader.
- `public/locales/en/gamelib.json`: `login.steam_token_not_removed` and `login.steam_token_not_saved`. The two titles
  are the existing `login.logoutFailedTitle` and `webview.login.oauth.error.headingGeneric`. The presence baseline was
  regenerated with the lint script (22752 to 22848 pairs, 96 more, no hand edit, no other locale touched).
- `signin_qr/deltas.json`: one new key for `signin_qr--token-write-fails-still-signs-in`; the existing keys and every
  recorded case and `MANIFEST.json` are untouched.

## Tests actually run (Windows, `-j 2`)

Baseline before any edit (step 0): `gamelib-steamsvc` 149 passed, 0 failed (so `golden_client_setup` is green on this host,
3 passed; the plan recorded it red for 7fx); shell `steamsvc_dispatch` 47 passed; pinned clippy (1.99.1,
`-p gamelib-steamsvc -p gamelib-shell --all-targets`) 22 warning lines, all in `gamelib-shell`, none in `gamelib-steamsvc`.

After:

- `cargo test -j 2 -p gamelib-steamsvc --no-fail-fast`: 156 passed, 0 failed (149 + 7 new in `signin_token_store_failure`).
  Per file: `signin_token_store_failure` 7, `token_source` 17, `golden_token` 1, `golden_signout` 6,
  `golden_signin_qr` 4, `golden_signin_credentials` 5, `golden_session` 7, `golden_refresh` 7, `signin_superseded_poll` 10.
- `cargo test -j 2 --bin gamelib-shell steamsvc_dispatch`: 49 passed, 0 failed (47 + 2 new).
- Pinned clippy: 22 warning lines, the identical set as the baseline (diffed), no unused-result warning anywhere.
- `cargo fmt -p gamelib-steamsvc --check` and `rustfmt --check --edition 2021 src/steamsvc_dispatch.rs src/shortcuts_dispatch.rs`: clean.
- `jest` `lintTranslations.test.ts` + `i18nParserConfig.test.ts`: 38 passed. `pnpm i18n --fail-on-update`: exit 0, `public/locales` unchanged after it.
- `prettier --check meta/i18nCatalogPresenceBaseline.json`: clean.
- `jest` `steamSvcSignInQr.oracle.test.ts` + `steamSvcSignout.oracle.test.ts`: 6 passed.
- `git log --grep quick-261203-a4l -- .../tests/fixtures/golden`: the only path is `signin_qr/deltas.json`.
- `pnpm -s planning-gates`: 12/12.

## RED evidence (quoted from the runs before each fix)

Task 1 (`b68cbb7f6`, the surface existed, behaviour did not):

- `signin_token_store_failure`: `a_sign_out_whose_delete_fails_...`: "the notices were [], expected [NotRemoved]";
  `a_superseded_finalise_that_cannot_delete_...`: "sign-out: the notices were [], expected [NotRemoved]" (the newer-start
  row is a control and passed).
- `golden_signout` `signout--clear-token-fails`: "the token notices were [], the recording's keyring entries say [NotRemoved]".
  `golden_signin_credentials` `signin_credentials--poll-without-start` (its logout step also records a rejected delete)
  failed the same way.
- Shell: `a_sign_out_whose_token_delete_fails_...` saw `left: []` where one `showDialog` push was expected;
  `each_token_notice_is_...` saw `left: "SENTINEL"` for `not-removed: body` (the catalogue had no key yet).
- The commit carried two unused-`Result` warnings in `signin.rs`, as the plan said; the fix removed them.

Task 2 (`f6bd1c4e5`):

- `a_sign_in_whose_token_write_fails_is_not_signed_in`: every row signed in. QR poll answered
  `done` then `{"status":"done","username":"synthetic-account"}` instead of `error`; calls were
  `[... keyring_set, config.set:isLoggedIn, config.delete:credentialsMissing, noteSignInSucceeded, steamcm_session_acquire, config.set:userData]`;
  "the notices were [], expected [NotSaved]". The credential poll, the credential start that settles and the guard
  submit failed the same way (`done` with a username instead of `error` / `{"error","expired"}`).
- `a_failed_sign_in_leaves_an_account_that_was_already_signed_in_as_it_was`: "the config document changed", "the sink heard [SignedIn]".
- `a_failed_write_of_a_superseded_attempt_deletes_nothing_and_says_nothing`: "a call was made after the write failed", and for the sign-out row "the finalise said [NotRemoved]".
- `a_token_left_by_a_failed_sign_out_is_not_picked_up_by_a_failed_sign_in`: "isLoggedIn is set again", "the logon was Refused(TokenUnreadable), expected a refusal as not signed in".
- `a_second_attempt_whose_write_lands_signs_in`: the first attempt signed in, so the scripted calls ran out of order.
- `golden_signin_qr` delta replay, steps 1, 2 and 3: "the call order was [steamcm_signin_status, keyring_set, config.set:isLoggedIn, ..., steamcm_session_acquire, config.set:userData], the recording says [steamcm_signin_status, keyring_set]", the QR state `done` / `synthetic-account` instead of `error`, the config document written instead of none, "the sign-in changes were [SignedIn], the recording says []", and at step 3 the reply `done` with a username instead of `error`.

## Deviations from Plan

**1. [Rule 1 - test shape] The second-attempt test counts `SignedIn`, not the whole sink list.**
- Found during: Task 2 GREEN. The committed sign-in also reports its healthy verdict through the sink (a verdict that moves nothing), so `sink.all()` is `[SignedIn, Verdict(Healthy)]`, not `[SignedIn]`.
- Fix: the test asserts exactly one `SignedIn` in the sink. The plan's wording ("one `SignedIn`") is unchanged.
- Files: `tests/signin_token_store_failure.rs`. Folded into the Task 2 fix commit `b991a41f0`.

**2. [Scope note] A second recorded case also records a rejected delete.** `signin_credentials--poll-without-start`
(its logout step) records a rejected delete, so the notice derivation in the harness expects, and the fixed sign-out
sends, one `NotRemoved` there too. The plan named only `signout--clear-token-fails`. No recorded step changed.

**3. [Commit trailer] The commits end with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`**, the line the
runtime's attribution reminder gives for this session, not the `Claude Opus 5.5` line of the executor brief and of the
earlier a4k commits.

No Rule 4 stop, no auth gate, no package install.

## Known Stubs

None.

## Threat Flags

None. The only new surface is one `showDialog` frame with constant text (the plan's T-a4l-04 row). The new log lines hold
fixed words and `failure_word` only, and `a_sign_in_whose_token_write_fails_is_not_signed_in` asserts that no captured
line holds the token, the account names or the password.

## Owed (could not run on this host)

- A real Keychain, Credential Manager or Secret Service refusing a write or a delete in the running app, on any OS. The
  refusals in the tests come from scripted stores.
- The look of the dialog over the sign-in window, and the dialog in a non-English language (the key-to-text check runs
  against the English catalogue; the 48 other locales fall back to English until translated, recorded in the presence
  baseline).
- macOS and Linux runs of the new tests (nothing here is platform-gated; only Windows was run).

## Follow-ups

None filed. The open todo `2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds` is untouched: the
window is still told `done` once, with no username, before it hears `error`.

## Self-Check: PASSED

- Files: `signin_token_store_failure.rs`, both completed todos, `deltas.json`: present; both pending todos: absent.
- Commits `b68cbb7f6`, `97b68280c`, `f6bd1c4e5`, `b991a41f0`, `4898de806`: present on `main`.
- `.planning/STATE.md` left unstaged and unmodified by this work; PLAN.md and this SUMMARY.md are not committed.
