---
phase: 94-humble-bundle-and-shortcuts
reviewed: 2026-12-07T00:00:00Z
depth: standard
files_reviewed: 167
files_reviewed_list:
  - .gitattributes
  - .github/workflows/rust-test.yml
  - .prettierignore
  - meta/__tests__/loginWindowSeamPredicateRemoved.test.ts
  - meta/__tests__/rustTestWorkflow.test.ts
  - meta/backendDiCeilings/frontend-screens-game.json
  - meta/backendDiCeilings/humbleshortcuts.json
  - meta/captureShellScrollback.ts
  - meta/gameInfoNarrowingBaseline.json
  - meta/genI18nGolden.ts
  - meta/genStoreTable.ts
  - meta/knip-baseline.txt
  - package.json
  - pnpm-lock.yaml
  - src-tauri/Cargo.lock
  - src-tauri/Cargo.toml
  - src-tauri/crates/README.md
  - src-tauri/crates/gamelib-core/src/process.rs
  - src-tauri/crates/gamelib-humble/Cargo.toml
  - src-tauri/crates/gamelib-humble/src/action.rs
  - src-tauri/crates/gamelib-humble/src/action/replay.rs
  - src-tauri/crates/gamelib-humble/src/adapter/action_ids.rs
  - src-tauri/crates/gamelib-humble/src/adapter/flight.rs
  - src-tauri/crates/gamelib-humble/src/adapter/library_action.rs
  - src-tauri/crates/gamelib-humble/src/adapter/mod.rs
  - src-tauri/crates/gamelib-humble/src/adapter/redeem.rs
  - src-tauri/crates/gamelib-humble/src/adapter/session.rs
  - src-tauri/crates/gamelib-humble/src/app_id_resolver.rs
  - src-tauri/crates/gamelib-humble/src/classify.rs
  - src-tauri/crates/gamelib-humble/src/ctx.rs
  - src-tauri/crates/gamelib-humble/src/dedup.rs
  - src-tauri/crates/gamelib-humble/src/expiration_alerts.rs
  - src-tauri/crates/gamelib-humble/src/http.rs
  - src-tauri/crates/gamelib-humble/src/http/replay.rs
  - src-tauri/crates/gamelib-humble/src/js_date.rs
  - src-tauri/crates/gamelib-humble/src/js_value.rs
  - src-tauri/crates/gamelib-humble/src/lib.rs
  - src-tauri/crates/gamelib-humble/src/library/annotations.rs
  - src-tauri/crates/gamelib-humble/src/library/gift.rs
  - src-tauri/crates/gamelib-humble/src/library/keys.rs
  - src-tauri/crates/gamelib-humble/src/library/mod.rs
  - src-tauri/crates/gamelib-humble/src/library/overrides.rs
  - src-tauri/crates/gamelib-humble/src/library/ownership.rs
  - src-tauri/crates/gamelib-humble/src/library/redeemed.rs
  - src-tauri/crates/gamelib-humble/src/library/reveal.rs
  - src-tauri/crates/gamelib-humble/src/library/sync.rs
  - src-tauri/crates/gamelib-humble/src/secrets.rs
  - src-tauri/crates/gamelib-humble/src/stores.rs
  - src-tauri/crates/gamelib-humble/src/sync_fence.rs
  - src-tauri/crates/gamelib-humble/src/title_match.rs
  - src-tauri/crates/gamelib-humble/src/user/disconnect.rs
  - src-tauri/crates/gamelib-humble/src/user/login.rs
  - src-tauri/crates/gamelib-humble/src/user/mod.rs
  - src-tauri/crates/gamelib-humble/src/user/probe.rs
  - src-tauri/crates/gamelib-humble/src/user/sign_in.rs
  - src-tauri/crates/gamelib-humble/src/user_agent.rs
  - src-tauri/crates/gamelib-humble/tests/fixtures/golden/adapter/deltas.json
  - src-tauri/crates/gamelib-humble/tests/golden_alerts.rs
  - src-tauri/crates/gamelib-humble/tests/golden_app_id_resolver.rs
  - src-tauri/crates/gamelib-humble/tests/golden_library.rs
  - src-tauri/crates/gamelib-humble/tests/golden_reads.rs
  - src-tauri/crates/gamelib-humble/tests/golden_secrets.rs
  - src-tauri/crates/gamelib-humble/tests/golden_user.rs
  - src-tauri/crates/gamelib-humble/tests/http_replay.rs
  - src-tauri/crates/gamelib-humble/tests/state_roundtrip.rs
  - src-tauri/crates/gamelib-humble/tests/vectors_classify.rs
  - src-tauri/crates/gamelib-humble/tests/vectors_dedup.rs
  - src-tauri/crates/gamelib-i18n/src/lib.rs
  - src-tauri/crates/gamelib-i18n/tests/fixtures/rendered.json
  - src-tauri/crates/gamelib-i18n/tests/render.rs
  - src-tauri/crates/gamelib-proc/src/spec.rs
  - src-tauri/crates/gamelib-shortcuts/Cargo.toml
  - src-tauri/crates/gamelib-shortcuts/src/add.rs
  - src-tauri/crates/gamelib-shortcuts/src/ctx.rs
  - src-tauri/crates/gamelib-shortcuts/src/exists.rs
  - src-tauri/crates/gamelib-shortcuts/src/game.rs
  - src-tauri/crates/gamelib-shortcuts/src/http.rs
  - src-tauri/crates/gamelib-shortcuts/src/icns.rs
  - src-tauri/crates/gamelib-shortcuts/src/icons.rs
  - src-tauri/crates/gamelib-shortcuts/src/launch_url.rs
  - src-tauri/crates/gamelib-shortcuts/src/lib.rs
  - src-tauri/crates/gamelib-shortcuts/src/linux.rs
  - src-tauri/crates/gamelib-shortcuts/src/mac.rs
  - src-tauri/crates/gamelib-shortcuts/src/notice.rs
  - src-tauri/crates/gamelib-shortcuts/src/proof.rs
  - src-tauri/crates/gamelib-shortcuts/src/remove.rs
  - src-tauri/crates/gamelib-shortcuts/src/steam/art.rs
  - src-tauri/crates/gamelib-shortcuts/src/steam/entry.rs
  - src-tauri/crates/gamelib-shortcuts/src/steam/ids.rs
  - src-tauri/crates/gamelib-shortcuts/src/steam/mod.rs
  - src-tauri/crates/gamelib-shortcuts/src/testing.rs
  - src-tauri/crates/gamelib-shortcuts/src/windows/icon.rs
  - src-tauri/crates/gamelib-shortcuts/src/windows/lnk.rs
  - src-tauri/crates/gamelib-shortcuts/src/windows/mod.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_get_icon.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_paths.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_steam.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_text.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_windows.rs
  - src-tauri/crates/gamelib-shortcuts/tests/icns.rs
  - src-tauri/crates/gamelib-shortcuts/tests/remove.rs
  - src-tauri/src/humble_action_transport.rs
  - src-tauri/src/humble_dispatch.rs
  - src-tauri/src/humble_login.rs
  - src-tauri/src/humble_secrets.rs
  - src-tauri/src/info_dispatch.rs
  - src-tauri/src/info_secrets.rs
  - src-tauri/src/login_window/humble_action.rs
  - src-tauri/src/main.rs
  - src-tauri/src/native_router.rs
  - src-tauri/src/rust_dispatch.rs
  - src-tauri/src/shortcuts_dispatch.rs
  - src/backend/__tests__/cargoFeatures.test.ts
  - src/backend/__tests__/diPhaseGates.test.ts
  - src/backend/__tests__/humbleFixtureRedaction.test.ts
  - src/backend/__tests__/humblePortComplete.test.ts
  - src/backend/__tests__/humbleShortcutsShimSchedule.test.ts
  - src/backend/__tests__/infoPortComplete.test.ts
  - src/backend/__tests__/infoShimSchedule.test.ts
  - src/backend/__tests__/longRunningChannels.test.ts
  - src/backend/__tests__/shortcutsChannelParity.test.ts
  - src/backend/__tests__/shortcutsFixtureRedaction.test.ts
  - src/backend/__tests__/shortcutsPortComplete.test.ts
  - src/backend/__tests__/storeMirrorSchedule.test.ts
  - src/backend/humbleshortcuts/__tests__/humbleSignIn.test.ts
  - src/backend/humbleshortcuts/humbleOwnership.ts
  - src/backend/humbleshortcuts/humbleSignIn.ts
  - src/backend/humbleshortcuts/shortcuts.ts
  - src/backend/info/__tests__/wiki.test.ts
  - src/backend/info/wiki.ts
  - src/backend/login/__tests__/userAgent.test.ts
  - src/backend/login/loginWindowSeam.ts
  - src/backend/login/userAgent.ts
  - src/backend/services/managerDeps.ts
  - src/backend/services/types.ts
  - src/backend/sidecar/__tests__/devSecretVault.test.ts
  - src/backend/sidecar/__tests__/electronReachLedger.test.ts
  - src/backend/sidecar/__tests__/ipcSchemas/humble.test.ts
  - src/backend/sidecar/__tests__/shortcutsResolvers.test.ts
  - src/backend/sidecar/appShellFlowRegistration.ts
  - src/backend/sidecar/bootstrap.ts
  - src/backend/sidecar/devSecretVault.ts
  - src/backend/sidecar/handlers.ts
  - src/backend/sidecar/isPackagedSidecar.ts
  - src/backend/sidecar/loginSeamRegistration.ts
  - src/backend/sidecar/nativeImageShim.ts
  - src/backend/sidecar/shortcutsResolvers.ts
  - src/backend/sidecar/steamFlowRegistration.ts
  - src/backend/signInProbe/pass.ts
  - src/backend/signInProbe/verdict.ts
  - src/backend/storeManagers/sideload/library.ts
  - src/backend/storeManagers/steam/localFiles/__tests__/shortcutsFixtures.test.ts
  - src/backend/storeManagers/steam/localFiles/steamFilesTypes.ts
  - src/backend/stores/__tests__/fixtures/registeredStores.json
  - src/backend/stores/createStores.ts
  - src/backend/stores/humbleConfigStore.ts
  - src/backend/testUtils/humbleFixtureScan/literalScan.ts
  - src/backend/testUtils/testServices.ts
  - src/common/matching/__tests__/fixtures/titleMatchVectors.json
  - src/common/matching/__tests__/titleMatchVectors.test.ts
  - src/common/types/humble.ts
  - src/common/types/ipc/ipcSchemaSnapshot.json
  - src/common/types/ipc/native.ts
  - src/common/types/ipc/nativeChannels.json
  - src/common/types/ipc/rustInvoke.ts
  - src/common/types/sidecarTransport.ts
findings:
  critical: 1
  warning: 6
  info: 7
  total: 14
  necessity: 0
status: issues_found
---

# Phase 94: Code Review Report

**Reviewed:** 2026-12-07T00:00:00Z
**Depth:** standard
**Files Reviewed:** 167
**Status:** issues_found

## Summary

Phase 94 ports the Humble Bundle service and the desktop and Steam shortcut services from the TS sidecar to the Rust crates `gamelib-humble` and `gamelib-shortcuts`, with shell glue in `src-tauri/src`. I read the production source in full or near full: the `gamelib-humble` crate (library sync, reveal, redeem, adapter, user sign-in, probe, login, secrets, http, fence, app-id resolver), `login_window/humble_action.rs`, `humble_action_transport.rs`, `humble_login.rs`, `humble_dispatch.rs`, `humble_secrets.rs`, the `gamelib-shortcuts` crate (mac, linux, windows lnk, icons, add, remove, steam), `shortcuts_dispatch.rs`, the `native_router.rs` and `main.rs` diffs, the `gamelib-proc` spec changes, and the TS sidecar and sign-in probe files. Test files, fixtures, lockfiles and generated JSON were skimmed or skipped. No Humble key, cookie or token value was read or copied.

The overall design is careful: write-ahead reveal stamps, an epoch-fenced secrets owner, provable-ownership writes and removes in the shortcuts crate, symlink refusal, env-only PowerShell values, a constant `.lnk` script, `O_NOFOLLOW` plus temp-and-rename vault writes in Rust, and shutdown-token racing in `guarded`. The `gamelib-proc` changes (`hide_window`, `PostExit`, `signal`, `ended_on_its_own`) are consistent and tested. No findings against the Rust spawn and shutdown contract in the files reviewed.

One real defect stands out. The known todo (`.planning/todos/pending/2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently.md`) has a root cause in code: a session the action webview cannot use is never turned into a signed-out state, because the health probe never consults the same credential path as the sync. That is CR-01. The remaining findings are narrower correctness and robustness defects.

## Critical Issues

### CR-01: A redirect or session-expired result from the action webview never flips signed-in state, so sync fails silently while the probe reports healthy

**File:** `src-tauri/crates/gamelib-humble/src/library/sync.rs:267-268` (also `:318-323`), `src-tauri/crates/gamelib-humble/src/library/reveal.rs:253-259`, `src-tauri/crates/gamelib-humble/src/user/probe.rs:68-90`, `src-tauri/src/login_window/humble_action.rs:834-838`, `src/backend/signInProbe/pass.ts:376-381`

**Issue:** This is the root cause of the known todo (a vault-only Humble session redirects sync off origin silently). Humble's Next.js server actions (`filterUserLibrary`, `redeemEntitlementAction`) are posted through a hidden Tauri webview that sends the cookie from the shared WebView jar. That jar is filled only by the app's own Humble login window. A user whose session exists only in the vault (for example after a dev-vault or migrated-secret start, or a login window that was cleared) has a valid vault cookie but an empty jar. The mismatch plays out in four places.

1. `probe_session` (`probe.rs:68-90`) reads only the vault cookie and calls `session_status_of` over reqwest. It never consults the jar or the action path, so it answers "healthy" for a session the action webview cannot use.
2. The action webview, with no jar cookie, is redirected off origin to the Humble login page. `humble_action.rs:742-752` (`check_landed_origin`) detects this and the adapter (`library_action.rs`, `is_signed_out`, `get_library_orders`) maps `Redirected` to `SessionExpired`.
3. `sync.rs:267-268` handles `Fetched::SessionExpired => return failed`, and `:318-323` does the same for a per-order `SessionExpired`. Neither sets `ConfigFlag::Expired`, neither calls `push_auth_state`, and neither records a `syncError`. `reveal.rs:253-259` does the same for the reveal path.
4. `humble_action.rs:834-838` logs the redirect without the landed host, so the log line cannot distinguish "redirected to login" from "redirected to an unexpected origin", and `pass.ts:376-381` has no outcome to record because nothing upstream produced one.

Net effect: the renderer keeps showing the account as signed in and healthy, Refresh quietly returns `failed`, and the only trace is one ambiguous log line. The user has no prompt to sign in again.

**Fix:** Make an action-path session loss a first-class signed-out signal, and make the probe measure the path that sync uses.

```rust
// sync.rs, both SessionExpired arms
Fetched::SessionExpired => {
    // Same effect a failed health check has: flag the session, push the state.
    crate::user::probe::flag_expired_and_push(ctx, epoch).await;
    return SyncStatus::Failed;
}
```

- Factor the "flag `ConfigFlag::Expired`, then `push_auth_state`" tail of `check_health_and_flag_expiry` into one helper, fenced by the epoch captured at the start of the operation, and call it from the sync (both arms) and reveal (`reveal.rs:253-259`) session-expired arms.
- Have `probe_session` also exercise the action path, or check the jar through the existing `LoginWindow::cookies` seam, so that a vault-only session reports expired instead of healthy.
- In `humble_action.rs:834-838`, log the landed host (host only, never the path or query) so a redirect is attributable.

## Warnings

### WR-01: A reveal that fails before the POST is treated as ambiguous and keeps the write-ahead REVEALED stamp

**File:** `src-tauri/crates/gamelib-humble/src/adapter/redeem.rs:198-221`, `src-tauri/crates/gamelib-humble/src/library/reveal.rs:203-208, 286-303`
**Issue:** `reveal_key` writes the REVEALED stamp before calling the redeem (the write-ahead rule that protects a key Humble may already have spent). `redeem_entitlement` returns `Err(AdapterError)` for pre-post failures (no session, transport could not open the action window, origin check failed). The `Err(_)` arm at `reveal.rs:286-303` treats every error as ambiguous and keeps the stamp. A failure that provably happened before any request left the machine is definitive: nothing was redeemed. The user is left with a key stamped REVEALED that was never revealed, which hides the Reveal button and forces a manual undo.
**Fix:** Have the adapter distinguish `NotPosted` from `PostedUnknown` in its error, and clear the stamp in the `NotPosted` arm:

```rust
Err(AdapterError::NotPosted(_)) => { clear_stamp(ctx, &key); Outcome::Failed }
Err(_) => { /* ambiguous: keep the stamp */ }
```

### WR-02: The health check has no epoch fence

**File:** `src-tauri/crates/gamelib-humble/src/user/probe.rs:97-109`
**Issue:** `check_health_and_flag_expiry` captures no `HumbleSignIn` epoch before its network probe and applies its verdict (flag expired, push auth state) whenever the probe returns. A sign-in or disconnect that completes while the probe is in flight bumps the epoch, yet the stale verdict still lands. Sequence: probe starts with the old (expired) cookie, the user signs in, the probe returns "expired", and the freshly signed-in user is flagged expired and pushed as signed out. The rest of the crate uses `apply_verdict` and epoch fencing for exactly this reason.
**Fix:** Read the epoch before the probe and discard the verdict if it changed:

```rust
let epoch = ctx.sign_in.epoch();
let verdict = probe_session(ctx).await;
if ctx.sign_in.epoch() != epoch { return; }
```

### WR-03: Sign-in commit ignores a secret-store write failure

**File:** `src-tauri/crates/gamelib-humble/src/secrets.rs:432-444`, `src-tauri/crates/gamelib-humble/src/user/login.rs:410-454`
**Issue:** `commit` in the login watch writes the session cookie and CSRF token and does not check the result of a failed Keychain or vault write before marking the user signed in and pushing `humbleSignInChanged`. A Keychain denial or a vault write error therefore ends in "signed in" with no persisted credential. The next start is signed out with no explanation, and until then the in-memory cache masks the failure. `secrets.rs::set` also caches the value after the write regardless of the epoch.
**Fix:** Make `commit` return the `set` result, treat a failed cookie write as a failed sign-in (close the window, report failure, do not flip signed-in), and have `set` skip the post-write cache fill when the epoch moved.

### WR-04: `Icon=` line injection through control characters in an icon name (Linux .desktop)

**File:** `src-tauri/crates/gamelib-shortcuts/src/icons.rs:49-51`, `src-tauri/crates/gamelib-shortcuts/src/linux.rs:88-96`
**Issue:** `is_plain_file_name` accepts control characters, including newline. The resulting icon path is written unescaped into the `Icon=` line of the `.desktop` file. A game whose icon URL or title yields a file name containing a newline can append arbitrary keys (for example `Exec=`) to the entry. The `Exec=` line is quoted per the desktop-entry spec, but `Icon=` is not.
**Fix:** Reject any name with a control character in `is_plain_file_name`, and escape the `Icon=` value the same way as the other fields:

```rust
fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(char::is_control) && /* existing checks */
}
```

### WR-05: macOS `run.sh` embeds the executable path in a double-quoted shell string

**File:** `src-tauri/crates/gamelib-shortcuts/src/mac.rs:139-143`
**Issue:** The generated `run.sh` wraps `shell_exe` in double quotes. Inside double quotes the shell still expands `$`, backtick and `\`, so an install path containing any of them (a user name or folder is enough) is expanded at launch instead of being taken literally. The result is a broken shortcut at best and command substitution at worst.
**Fix:** Single-quote the path and escape embedded single quotes (`'` becomes `'\''`), or pass it as an argument rather than interpolating it into script text.

### WR-06: Dev vault creation is a check-then-create with no symlink protection

**File:** `src/backend/sidecar/devSecretVault.ts:79-99`
**Issue:** `ensureVaultFileCreated` does `existsSync` then `writeFileSync` with `mode: 0o600`, then `chmodSync` plus `statSync`. The file lives in `os.tmpdir()`, a shared directory. Between the check and the write, another local user can plant a symlink at the predictable path; `writeFileSync` follows it, and `chmodSync` then changes the mode of the link target. The Rust side opens the same vault with `O_NOFOLLOW` and temp-and-rename (WR-21), so the sidecar's creation path is the weaker half. It is dev-only and refused in a packaged build, so exposure is limited to a developer machine.
**Fix:** Create with exclusive semantics and refuse links:

```ts
import { openSync, closeSync, constants, lstatSync } from 'graceful-fs'
const fd = openSync(path, constants.O_CREAT | constants.O_EXCL | constants.O_WRONLY | constants.O_NOFOLLOW, 0o600)
closeSync(fd)
// on EEXIST: lstatSync(path).isSymbolicLink() => refuse; else chmod as today
```

## Info

### IN-01: macOS bundle rewrite is clear-then-write, not atomic

**File:** `src-tauri/crates/gamelib-shortcuts/src/mac.rs:165-200, 250-281`
**Issue:** An update clears the existing bundle and then writes the new one. A crash or a full disk in between leaves no shortcut and no record of one. The proof functions refuse to touch what they cannot prove is GameLib's, so a half-written bundle may later be refused by `remove`.
**Fix:** Build the bundle in a sibling temp directory and rename it over the target.

### IN-02: Icon download uses a fixed `.part` file name

**File:** `src-tauri/crates/gamelib-shortcuts/src/icons.rs:141-177`
**Issue:** Two concurrent icon fetches for the same name write the same `<name>.part` and can interleave or rename each other's partial bytes into place.
**Fix:** Add a per-call unique suffix (pid plus counter) to the temporary name.

### IN-03: A dropped open leaves an orphan action window

**File:** `src-tauri/src/humble_action_transport.rs:205-235`, `src-tauri/src/login_window/humble_action.rs:663-691`
**Issue:** The transport opens and posts on `spawn_blocking`. If the awaiting future is dropped (a shutdown cancel in `guarded`), the blocking task still completes and the window it opened has no owner until the idle watcher closes it. The window is bounded by the idle watcher, so this is a tidiness issue, not a leak.
**Fix:** Close the window in a drop guard owned by the open result, or have the open observe the shutdown token.

### IN-04: The reveal registrant comment is misleading

**File:** `src-tauri/crates/gamelib-humble/src/library/reveal.rs:139-170`
**Issue:** The comment on the single-flight and registrant says the registrant is held "for the duration of the redeem", while the code holds it across the reconciliation sync as well. A reader tuning the exit budget would read the wrong bound.
**Fix:** Update the comment to name both stages.

### IN-05: `shortcutsResolvers.ts` casts renderer arguments without validation

**File:** `src/backend/sidecar/shortcutsResolvers.ts`
**Issue:** Values received over the resolver channel are cast to their expected types with `as` and no runtime check. The Rust side validates with `deny_unknown_fields`, so a malformed value fails there, but the TS resolvers assume a shape they never confirm.
**Fix:** Add a small runtime guard (`typeof x === 'string'`) at the boundary, or a shared type predicate.

### IN-06: The settle logic relies on the post-time origin guard alone

**File:** `src-tauri/src/login_window/humble_action.rs:713-752`
**Issue:** `settle_landed_url` waits for navigation to settle and `check_landed_origin` then validates the landed origin. The only protection against posting to a changed origin is the post-time guard in `post_action`; the settle step itself accepts any URL. It is correct today, but the two checks are in separate functions and a change to one can silently weaken the other.
**Fix:** Add a short comment and a test that pins the post-time guard as the authoritative one.

### IN-07: Redirect log line gives no landed host

**File:** `src-tauri/src/login_window/humble_action.rs:834-838`
**Issue:** The redirect log line (noted under CR-01) is useful for support only if it names the landed host. A host is not secret; a path, query and cookie are.
**Fix:** Log `landed_host` only.

---

_Reviewed: 2026-12-07T00:00:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
