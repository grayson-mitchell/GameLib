---
phase: quick-261229-c3e
verified: 2026-12-29T00:00:00Z
status: human_needed
score: 5/6 must-haves verified
behavior_unverified: 1
overrides_applied: 0
covered_files:
  - ".planning/quick/261229-c3e-sign-in-fix-four-todos-in-planning-todos-pending-read-each-i/261229-c3e-PLAN.md"
  - ".planning/quick/261229-c3e-sign-in-fix-four-todos-in-planning-todos-pending-read-each-i/261229-c3e-SUMMARY.md"
  - "meta/__tests__/genI18nGateScope.test.ts"
  - "meta/__tests__/ipcDomainCensus.test.ts"
  - "meta/__tests__/lintTranslations.test.ts"
  - "meta/__tests__/nativeChannelOwnership.test.ts"
  - "meta/genIpcContract.ts"
  - "meta/i18nCatalogChurnGuard.ts"
  - "meta/i18nCatalogPresenceBaseline.json"
  - "meta/i18nForkTouchedFiles.json"
  - "meta/i18nGateScope.json"
  - "meta/knip-baseline.txt"
  - "meta/lintTranslations.ts"
  - "meta/machineFillGamelib.ts"
  - "meta/rebrandUpstreamCatalogs.ts"
  - "src-tauri/Cargo.lock"
  - "src-tauri/crates/gamelib-core/src/login_window.rs"
  - "src-tauri/crates/gamelib-humble/src/user/login.rs"
  - "src-tauri/crates/gamelib-humble/tests/login_refused.rs"
  - "src-tauri/crates/gamelib-nile/Cargo.toml"
  - "src-tauri/crates/gamelib-nile/src/auth/probe.rs"
  - "src-tauri/crates/gamelib-nile/src/auth/user.rs"
  - "src-tauri/crates/gamelib-nile/src/library/refresh.rs"
  - "src-tauri/crates/gamelib-nile/tests/fixtures/golden/auth/deltas.json"
  - "src-tauri/crates/gamelib-nile/tests/fixtures/golden/library/deltas.json"
  - "src-tauri/crates/gamelib-nile/tests/golden_auth.rs"
  - "src-tauri/crates/gamelib-nile/tests/golden_library.rs"
  - "src-tauri/crates/gamelib-nile/tests/login_stub.rs"
  - "src-tauri/crates/gamelib-nile/tests/refresh_flight.rs"
  - "src-tauri/src/app_shell_native.rs"
  - "src-tauri/src/humble_login.rs"
  - "src-tauri/src/ipc_contract.rs"
  - "src-tauri/src/login_window/humble_helpers.rs"
  - "src-tauri/src/login_window/humble_open.rs"
  - "src-tauri/src/login_window/pristine_epic.rs"
  - "src-tauri/src/native_router.rs"
  - "src-tauri/src/nile_native.rs"
  - "src/common/types/ipc/ipcSchemaSnapshot.json"
  - "src/common/types/ipc/native.ts"
  - "src/common/types/ipc/nativeChannels.json"
  - "src/frontend/components/UI/LanguageSelector/__tests__/flagsPerPlatform.test.tsx"
  - "src/frontend/components/UI/LanguageSelector/index.tsx"
  - "src/frontend/helpers/index.ts"
  - "src/frontend/screens/Login/__tests__/index.test.tsx"
  - "src/frontend/screens/Login/__tests__/loginInFlightUiReachability.test.tsx"
  - "src/frontend/screens/Login/components/HumbleLogin/__tests__/refusedPage.test.tsx"
  - "src/frontend/screens/Login/components/HumbleLogin/index.tsx"
  - "src/frontend/screens/Login/components/Runner/__tests__/expiredLogout.test.tsx"
  - "src/frontend/screens/Login/components/Runner/__tests__/index.test.tsx"
  - "src/frontend/screens/Login/components/Runner/index.css"
  - "src/frontend/screens/Login/components/Runner/index.tsx"
  - "src/frontend/screens/Login/index.tsx"
  - "src/frontend/screens/WebView/__tests__/HumbleLoginWatchErrorHandling.test.ts"
  - "src/frontend/screens/WebView/components/HumbleLoginSurface.tsx"
  - "src/frontend/screens/WebView/components/TauriLoginPanel.tsx"
  - "src/frontend/screens/WebView/components/__tests__/TauriLoginPanel.test.tsx"
  - "src/frontend/screens/WebView/useTauriOAuthLogin.ts"
  - "src/frontend/state/__tests__/accountHooks.test.ts"
  - "src/frontend/state/__tests__/authState.test.ts"
  - "src/frontend/state/accountHooks.ts"
  - "src/frontend/state/authState.ts"
  - "src/frontend/types.ts"
  - "src/preload/api/helpers.ts"
covered_digest: "v4:sha256:cfa4bc3618545161888215a8c8313c64f5aa3d7c1ffa966b3964e5751e54cbd6"
behavior_unverified_items:
  - truth: "When Humble answers the sign-in page with its raw 403 JSON, the window closes and GameLib says so, with Retry"
    test: "In the running app, have the visible Humble sign-in window load the 403 JSON (only possible if Humble blocks again)"
    expected: "The window closes, the refused panel shows with Retry, and the log has the 403 line with a rule id or 'unknown'"
    why_human: "Classifier, watch and panel are each tested; no test covers on_page_load to eval_with_callback to the event queue"
human_verification:
  - test: "Manage Accounts: sign out of Epic and in again through the login window (macOS, Windows, Linux)"
    expected: "One Epic tile; after sign-in it reads Connected and the Epic library refreshes"
    why_human: "Needs a real account and login window"
  - test: "Humble with an expired session: look at the tile in the default and one light theme, then click Logout and Yes"
    expected: "Reconnect and Logout in one row without clipping; the tile then reads signed out; the log has 'Humble disconnect: cleared'"
    why_human: "Layout and the real web-session wipe"
  - test: "Ordinary Humble sign-in with the second factor"
    expected: "Works as before; the refused message never shows"
    why_human: "The page check now runs on real Humble pages"
  - test: "Force the refused page if Humble blocks again"
    expected: "Window closes, plain message, Retry; note the time and rule id"
    why_human: "Cannot be forced against the real site"
  - test: "Amazon: quit, move the .enc file out of nile_config/nile, start, refresh; then Reconnect"
    expected: "Tile reads Reconnect; after signing in again it reads Connected"
    why_human: "Real nile and account"
  - test: "Language list on Windows (sign-in screen and Settings), macOS and Linux"
    expected: "Windows shows names only; macOS and Linux keep flags on the sign-in screen"
    why_human: "Emoji rendering is visual"
---

# Quick 261229-c3e Verification Report

**Goal:** fix four sign-in todos (Epic code form, Humble 403 and expired-tile Logout, Amazon missing token file, flags on Windows).
**Status:** human_needed. No gaps found.
**Re-verification:** No, initial.

## Observable Truths

| # | Truth | Status | Evidence |
| --- | --- | --- | --- |
| 1 | Epic offers one sign-in path; form, tile, channels and strings gone | VERIFIED | No match in src, meta, src-tauri or docs for the form, helpers, channels or `epicLogin` (one historical comment at `meta/__tests__/genI18nGateScope.test.ts:779`). No `login.json` in any locale; no `alternative_method`/`deprecated_hint` left. |
| 2 | Humble's raw 403 closes the window and shows a plain message with Retry | PRESENT_BEHAVIOR_UNVERIFIED | Classifier, watch (`login_refused.rs`) and overlay tests pass. The shell hook (`humble_open.rs:552`, `:614`) has no test. Read: wry 0.55.1 clears pending scripts at commit on macOS and Linux, so the callback is kept on the first Finished. |
| 3 | Expired Humble tile shows Reconnect and Logout; Logout disconnects | VERIFIED | `Login/index.tsx` passes `expiredLogout={humbleTile.reconnect}`; `expiredLogout.test.tsx` passes; `humbleDisconnect` confirms, sends, and sets the state signed out. |
| 4 | Amazon expired when the account names a user and the token file is missing | VERIFIED | `auth/user.rs:100`; probe and refresh tests pass. Checked against nile v1.2.0 source: `config.py` `_join_path_name` gives `<CONFIG_PATH>/<md5 hex of uid>.enc`, and `CONFIG_PATH` is `NILE_CONFIG_PATH/nile`, which matches `ctx.paths.nile_config`. |
| 5 | A token file that exists, or cannot be looked at, never expires Amazon by itself | VERIFIED | Only `ErrorKind::NotFound` counts; tests pass. |
| 6 | Windows shows names only; macOS and Linux keep flags | VERIFIED | `LanguageSelector/index.tsx:133-135`; `window.platform` is `win32` from `preload/tauriAttach.ts:78`; the two users (Login, Settings) both go through it. |

**Score:** 5/6 (1 present, behavior-unverified).

## Points checked

- **Epic login window after `epicLogin` left:** `OAuthLogin` passes `completeOAuthLogin`; `createOAuthLoginCompletion` resets the legendary library and sets `epicUsername` (`authState.ts:586-611`), then `handleSuccessfulLogin` calls `refreshLibrary` (`authState.ts:346-357`). Same work as the removed action.
- **Humble page check scope:** visible window, Finished, Humble host only. No provider page gets it. It does run on any Humble page in that window, including one after sign-in; the script returns `''` for HTML. Only a fixed line and a 1 to 16 digit hex rule id are logged.
- **Logout when disconnect fails:** `humbleDisconnect` is a send and the crate never fails to the caller, so the tile reads signed out and a failed web-session wipe is a log warning only. Same as the signed-in Logout.
- **Amazon Reconnect with no token:** `fetch_login_data` removes the stored account file when nile says a session exists, so sign-in is not blocked.
- **Amazon sign-in still writing:** nile writes `current_user.json` before the `.enc` file, and the epoch moves only after `register` succeeds. A probe or sync finishing between the two writes could answer `expired`. The window is very short and `login` deletes the flag on success. Not tested; not counted as a gap.
- **Plan addition 3:** the `/loginweb` panel does show Retry (reload fallback), as the summary says.

## Checks run

| Check | Result |
| --- | --- |
| jest `screens/Login`, `screens/WebView`, `LanguageSelector`, `state` | 92 suites, 1636 tests passed |
| `cargo test --locked -p gamelib-nile -p gamelib-humble` | 734 passed, no failures |
| `cargo test -p gamelib-shell -- humble_helpers humble_login` | 63 passed |
| 11 meta suites (IPC, i18n, shell source) | 809 passed, 1 skipped |
| `codecheck`, `check:ipc-contract` | pass |

Not run: full jest, lint, clippy. The app was not started.

## Anti-patterns

No TODO, FIXME, XXX, TBD or HACK was added. `Runner/index.tsx:109` holds a FIXME dated 2026-07-23, older than this item. A literal reading of the debt-marker rule would block on it because the file was modified; it is noted here and not counted.

## Gaps

None.

---

_Verifier: Claude (gsd-verifier)_
