---
phase: 90-steam-services-and-typescript-depot-path
reviewed: 2026-12-02T18:30:00Z
depth: standard
files_reviewed: 117
files_reviewed_list:
  - src-tauri/crates/gamelib-steamsvc/src/token.rs
  - src-tauri/crates/gamelib-steamsvc/src/session.rs
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs
  - src-tauri/crates/gamelib-steamsvc/src/redeem.rs
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
  - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs
  - src-tauri/crates/gamelib-steamsvc/src/configure.rs
  - src-tauri/crates/gamelib-steamsvc/src/cm.rs
  - src-tauri/crates/gamelib-steamsvc/src/ports.rs
  - src-tauri/crates/gamelib-steamsvc/src/probe.rs
  - src-tauri/crates/gamelib-steamsvc/src/services.rs
  - src-tauri/crates/gamelib-steamsvc/src/trigger.rs
  - src-tauri/crates/gamelib-steamsvc/Cargo.toml
  - src-tauri/crates/gamelib-steamcm/src/asyncapi.rs
  - src-tauri/crates/gamelib-store/src/host.rs
  - src-tauri/src/steam_secrets.rs
  - src-tauri/src/steamsvc_dispatch.rs
  - src-tauri/src/steamcm_dispatch.rs
  - src-tauri/src/native_router.rs
  - src-tauri/src/rust_dispatch.rs
  - src-tauri/src/sidecar.rs
  - src/backend/sidecar/keyringTokenStore.ts
  - src/backend/sidecar/devSecretVault.ts
  - src/backend/sidecar/steamAuthFlowRegistration.ts
  - src/backend/sidecar/sidecarRpc.ts
  - src/backend/sidecar/bootstrap.ts
  - src/backend/storeManagers/steam/session/leaseClient.ts
  - src/backend/storeManagers/steam/session/sessionShim.ts
  - src/backend/storeManagers/steam/session/refreshShim.ts
  - src/backend/storeManagers/steam/session/steamsvcShims.ts
  - src/backend/storeManagers/steam/session/authTriggerShim.ts
  - src/backend/storeManagers/steam/session/signInFrames.ts
  - src/backend/storeManagers/steam/session/anonPics.ts
  - src/backend/storeManagers/steam/clientReadyReply.ts
  - src/common/types/ipc/rustInvoke.ts
  - src/frontend/state/SteamSignOut.ts
  - "(remaining 80 files of the 117-file scope: test, golden, oracle and harness files, generated IPC contract and the other listed shells, skimmed by diff or not read in full - see Summary)"
findings:
  critical: 1
  warning: 6
  info: 7
  total: 14
status: issues_found
---

# Phase 90: Code Review Report

**Reviewed:** 2026-12-02T18:30:00Z
**Depth:** standard
**Files Reviewed:** 117 in scope; about 37 read in full or in the relevant region (list above), the rest skimmed by diff or not opened
**Status:** issues_found

## Summary

I read the production Rust ports in full (`token.rs`, `session.rs`, `signin.rs`, `redeem.rs`, `refresh.rs`,
`client_setup.rs`, `configure.rs`, `cm.rs`, `services.rs`, `trigger.rs`, `probe.rs`, `ports.rs`, most of
`refresh_inputs.rs`), the shell wiring (`steam_secrets.rs`, the non-test half of `steamsvc_dispatch.rs`), the TS shims, and
the two secret stores. The secret handling is good. I found no token, password, guard code or product key reaching a log
line, an error string or a `Debug` rendering; every `Debug` impl on a secret-bearing type is redacted, and the dispatch
errors carry only zod paths and codes. The shutdown contract is also followed (registrants held for the real duration of
each await, no stray `spawn`).

The defects are in behaviour, not in secret leakage. The most serious is that sign-in reports success when the refresh
token was never persisted (CR-01). Next are a sign-out fence that is armed too late in the acquire path (WR-01), an
unverified and race-prone elevated installer (WR-02), and a dev-vault file shared by two processes with no coordination
(WR-03).

Not covered: the `golden_*`, `tests/`, oracle, harness and `__tests__` files, the generated `ipc_contract.rs`, `main.rs`,
`bootstrap.ts` (read as a diff against the pre-phase commit only), `tauriShellSource.test.ts` and the other large test
files were not read line by line. The Necessity category (#4100) was not assessed and no `necessity:` count is emitted
(`necessity-review.md` was not loaded; no finding below claims a necessity category). Fallow structural findings were not
supplied. The pre-existing items in `deferred-items.md` and the concurrent uncommitted edits were ignored as instructed.

## Critical Issues

### CR-01: Sign-in reports success when the refresh token was never persisted

**File:** `src-tauri/crates/gamelib-steamsvc/src/signin.rs:730-740` (with `src-tauri/crates/gamelib-steamsvc/src/token.rs:218-223`)
**Issue:** `run_finalize` calls `self.token.write(&done.refresh_token).await` and ignores the outcome. `CachedToken::write`
returns `()` and swallows a source failure, so a Keychain denial, timeout, or locked or unavailable store is invisible
to the caller. The finalise then commits anyway: `isLoggedIn = true`, `credentialsMissing` deleted, `note_signed_in`,
`SignInChange::SignedIn`, and the persona logon with the in-memory token succeeds. The renderer sees `done` with a
username, but nothing was stored. The next boot or Refresh reads `Absent`, which `SessionPolicy::acquire_inner` answers
with `token-absent` and `credentialsMissing = true`, so the user is told to sign in again. The doc comment calls this
fence "the refresh token is written BEFORE the persona logon so a failed logon never loses it", but a failed write is
exactly the case it does not cover. A macOS user who denies or lets the Keychain write prompt time out hits this on the
first sign-in. The TS store this was ported from was also total on write, so this is inherited, but the Rust port is the
place to fix it.
**Fix:** Make the write observable and abort the sign-in when it did not land:
```rust
// token.rs
pub async fn write(&self, token: &str) -> bool {
    self.invalidate();
    if self.source.write(token.to_string()).await.is_ok() {
        locked(&self.state).cached = Some(token.to_string());
        true
    } else {
        false
    }
}

// signin.rs, run_finalize
if !self.token.write(&done.refresh_token).await {
    log::error!("Steam sign-in: the refresh token could not be stored");
    return Err(FinalizeError::TokenNotStored); // new variant; the poll answers `error`
}
```
Keep `clear()` total, since a sign-out must always proceed. Add a golden case with a failing `TokenSource::write`.

## Warnings

### WR-01: The sign-out generation and epoch are captured after the token read, so a sign-out during the Keychain prompt is not fenced

**File:** `src-tauri/crates/gamelib-steamsvc/src/session.rs:283-308`
**Issue:** `acquire_inner` awaits `self.token.read(...)` first (up to the 45 s Keychain bound, by design a person answering
a prompt) and only then captures `(epoch_at_start, generation)`. If the user signs out during that await,
`sign_out_fence()` bumps the generation and epoch, and `CachedToken::invalidate` cannot stop a read already in flight from
answering its callers (`token.rs` says so). The acquire then wakes with the pre-sign-out token, captures the
already-bumped generation, passes the later `generation != ...` check, and logs on a signed-out account. It then calls
`report_verdict(Healthy)`, which passes the epoch fence for the same reason, so the probe state flips to `healthy` after
the `signedOut` frame. T-90-21 claims "a logon already in flight keeps no lease"; for the token-read window that is
false. The pre-phase TS `RustCmSession` captured at the same point, so this is inherited. Moving the capture before the
read is a one-line fix.
**Fix:** Capture before any await:
```rust
let (epoch_at_start, generation) = { let st = locked(&self.state); (st.epoch, st.generation) };
let token = match token_override { ... self.token.read(...).await ... };
{ locked(&self.state).logon_failure = None; }
// after the gate and after the token read, re-check `generation` as the post-logon check already does
if generation != locked(&self.state).generation { return AcquireReply::Refused(AcquireRefusal::NotSignedIn); }
```

### WR-02: The guided Steam installer is launched with elevation from a path that is never verified, and two concurrent starts corrupt it

**File:** `src-tauri/crates/gamelib-steamsvc/src/client_setup.rs:333-338`, `src-tauri/src/steamsvc_dispatch.rs:376-398`
**Issue:** Two related defects.
1. "A payload already on disk from an earlier attempt is launched as it is": if `<support_dir>/redist/SteamSetup.exe`
   (or `steam.dmg`) exists, it is run through `Start-Process -Verb RunAs` (or opened) with no size, hash or signature
   check. `support_dir` is under the user profile, so anything that can write there gets a UAC-elevated launch. A single
   truncated or corrupt file left behind is also launched on every later attempt, forever.
2. `download_to` always writes to `<dest>.part`. Two overlapping `steamClientSetupStart` invocations (nothing in Rust
   serialises them; a double click or a retry is enough) both `remove_file(part)` and `File::create(part)`. On Unix the
   first one's inode is unlinked, so when it finishes `finish_download` renames the second's still-growing `.part` to
   `dest`. The result is a truncated file at the final name, which defect 1 then trusts. The "a truncated installer must
   never be launched" guarantee in `finish_download` only holds for a single caller.
**Fix:** Serialise `start_guided_client_install` with an async mutex or an in-flight flag on `ClientSetup`. Write to a
unique temp name (`.part.<pid>-<n>`) created with `create_new(true)`. Verify the finished file (at minimum
`Content-Length` match, preferably the Valve-published hash or a code-signature check) both after download and before
launching an existing payload. Drop the "launch as it is" shortcut or gate it on the same verification.

### WR-03: The TS dev vault shares one file with the Rust vault but writes it non-atomically, follows symlinks, and rebuilds it from a failed read

**File:** `src/backend/sidecar/devSecretVault.ts:118-146` (and `readVaultFile` at 125-138)
**Issue:** `gamelib-dev-secret-vault.json` is now written by two processes. The sidecar writes the Humble slots here, and
the shell writes `steam-refresh-token` (`steam_secrets.rs` via `info_secrets.rs`). The Rust side was hardened for exactly
this (O_NOFOLLOW read, exclusive-create plus rename, refusing to write over a file that does not parse). The TS side
kept the old behaviour:
- `writeFileSync(path, ..., {mode})` truncates in place. A concurrent Rust read can see an empty or partial file, which
  `DevVaultSteamTokenSource` reads as "empty", so `acquire_inner` answers `token-absent` and sets
  `credentialsMissing = true` for a signed-in dev user.
- `readVaultFile` returns `{}` on a parse failure and `writeSlot` then writes that back, so a TS Humble write during a
  Rust write, or over a transiently unreadable file, erases the Steam token slot.
- `existsSync` followed by `writeFileSync` follows a symlink pre-planted at the predictable `os.tmpdir()` path (shared
  `/tmp` on Linux), which the Rust side explicitly defends against.
- There is no cross-process lock, so TS and Rust read-modify-write cycles lose updates.
Dev-only (the env gate and `isPackagedSidecar` still apply), but it silently signs the developer out and is a real
integrity gap.
**Fix:** Port the Rust discipline to TS: write to a temp file created `wx` with mode 0600 in the same directory then
`renameSync`; refuse to write when the existing file exists but does not parse; open with `O_NOFOLLOW` (or `lstatSync` and
refuse symlinks). Prefer removing the Humble half from the shared file, or giving each process its own file, so no
cross-process read-modify-write exists.

### WR-04: A length bound is counted in UTF-16 units by zod but in bytes by the Rust decode

**File:** `src-tauri/src/steamsvc_dispatch.rs:771-783` (`decode_reason`), `:818` and `:865`; `src/common/types/ipc/rustInvoke.ts:313-314`
**Issue:** `steamsvcText(max)` is `z.string().refine(v => v.length <= max)`, which is UTF-16 code units. The Rust decode
checks `name.len() <= APP_NAME_MAX` and `text.len() <= SHORT_TEXT_MAX`, which is UTF-8 bytes. An `appName` of 100 CJK
characters is 100 units (valid in TS) but 300 bytes (rejected in Rust as `steamsvc_session_acquire:bad-args`).
`sessionShim.acquireAuthenticated` turns that rejection into `client-not-ready`, so an install or Refresh of a game with
a long non-Latin title fails with a misleading refusal. The same file already does this correctly for the renderer
channels (`bound_code` counts `encode_utf16`), so the two halves of the contract are inconsistent.
**Fix:** Use `bound_code`/`encode_utf16().count()` for `appName`, `runner`, `origin` and the `appId` text, matching
`steamsvcText`. Add a boundary test with a multi-byte string at the limit.

### WR-05: A shutdown that cuts `sign_out` short leaves the user signed in

**File:** `src-tauri/crates/gamelib-steamsvc/src/signin.rs:1182-1234`
**Issue:** `sign_out_until_shutdown` races `sign_out()` against the shutdown token and drops the future at the first await
it is parked on. The durable parts of a sign-out (`token.clear()`, then `isLoggedIn`/`userData`/`credentialsMissing`
deletes) all come after `cm.session_logout().await`. If the user clicks Sign out and quits within the CM logoff time, the
cut lands before any of them: the Keychain token and `isLoggedIn` survive, and the next launch is signed in again. The
UI already treated "signed out" as confirmed only once `userData` disappeared (`SteamSignOut.ts`), but the quit
happens before that poll can complete, so the user never learns the sign-out was lost. `logoutSteam: cut short by
shutdown` is logged and nothing else happens.
**Fix:** Make the local state change first and the network logoff best-effort: delete `isLoggedIn`/`userData`, clear the
token, then `session_logout`, or on cancellation run the remaining synchronous deletes and the (bounded) token clear
before returning `false`.

### WR-06: A token read racing a write can cache the pre-write value

**File:** `src-tauri/crates/gamelib-steamsvc/src/token.rs:181-206` and `:218-223`
**Issue:** `write()` calls `invalidate()` (epoch 0 to 1) and awaits the Keychain write. A reader that starts in that
window begins a source read at epoch 1 and may observe the old value (the read can land before the write). When the
write finishes it sets `cached = Some(new)`, but the in-flight read then completes with `st.epoch == epoch` (1) and
overwrites `cached` with the stale value, so every later read answers the old token or `Absent`. `write` sets `cached`
without checking that nothing else started a read, and the read's epoch guard cannot see a write because a write bumps
the epoch only once, at its start. The same shape exists in `clear()`.
**Fix:** Bump the epoch again when the write or clear lands (`st.epoch += 1; st.pending = None; st.cached = ...`), so a
read that began during the write is superseded and cannot overwrite the confirmed value.

## Info

### IN-01: Unused dependencies, and a manifest comment that describes them as used

**File:** `src-tauri/crates/gamelib-steamsvc/Cargo.toml:30-38`
**Issue:** `reqwest` (with `stream`), `gamelib-proc`, and the tokio `process` and `io-util` features are not referenced
anywhere under `src/` (I grepped `reqwest`, `gamelib_proc`, `tokio::process`, `tokio::io`). The comment says reqwest is
"for the client-setup download", but the download lives in the shell (`steamsvc_dispatch.rs::fetch_into`), and the same
manifest says "this crate opens no socket of its own". They enlarge the build and the supply-chain surface of a crate
that is supposed to be leaf and Tauri-free.
**Fix:** Remove `reqwest`, `gamelib-proc` and the two tokio features (`cargo machete` or `cargo udeps` will confirm).

### IN-02: `guarded_helper_path` checks the bundled helper against itself

**File:** `src-tauri/src/steamsvc_dispatch.rs:501-527`
**Issue:** `helper_path_ok(path, Some(&bundled))` is called with `path` derived from the same `bundled` value, so the
"resolves to the same file as `bundled`" check is trivially true. The T-79-104 premise (a sidecar-supplied helper path
must be forced to the bundle) no longer exists, because no channel carries a helper path any more (the comment above says
so). What remains is a sanity check that the path is absolute, named `steam-bridge-helper` and canonicalisable.
**Fix:** Either keep it and say that it is only an existence and name sanity check, or drop the canonicalise comparison.
Do not leave a security-sounding guard that cannot fail.

### IN-03: `SessionPolicy.held` is never drained on the shim path, and `held_count` has no caller

**File:** `src-tauri/crates/gamelib-steamsvc/src/session.rs:183-184, 259-262, 342, 519-527`
**Issue:** Leases granted through `steamsvc_session_acquire` are inserted into `held`, but the TS shim releases them over
`steamcm_session_release` (`sessionShim.ts:127-136`), a channel that goes straight to the CM core and never calls
`SessionPolicy::release`. So the set grows by one entry per acquire for the life of the process, and the documented
"a double release is one CM call" guarantee does not hold on this path (the TS `makeRelease` is what actually
provides it). `held_count()` has no caller outside tests.
**Fix:** Either add a `steamsvc_session_release` channel that goes through `SessionPolicy::release`, or stop recording
leases that Rust will not release itself. Delete `held_count` if it stays unused.

### IN-04: `RedeemPayload::from_untrusted` and `redeem_untrusted` are unreachable

**File:** `src-tauri/crates/gamelib-steamsvc/src/redeem.rs:172-185, 374-385`
**Issue:** The production path is `decode_redeem` (`RedeemPayload::validate`) then `redeem`. `from_untrusted` and
`redeem_untrusted` have no caller in `src-tauri/src`, `gamelib-steamsvc/src` or `gamelib-steamsvc/tests`. Two entry
points with different strictness (the second has no length cap and accepts extra keys) is a drift hazard.
**Fix:** Delete both, or point the goldens at them and mark them test-only.

### IN-05: `steam_logout` does not serialise sign-outs, contrary to the router comment

**File:** `src-tauri/src/steamsvc_dispatch.rs:1197-1212`, `src-tauri/src/native_router.rs:388-392`
**Issue:** The router documents the `steamsvc` slice as having "a FIFO worker too (a sign-out waits for the earlier
one)", but `steam_logout()` only spawns the task and returns, so the slice worker is released immediately and two
`logoutSteam` sends run `sign_out()` concurrently. It is idempotent enough that this is probably harmless, but the comment
promises an ordering that is not provided.
**Fix:** Either correct the comment or hold a per-`SignIn` async mutex across `sign_out`.

### IN-06: The registration header in `steamAuthFlowRegistration.ts` documents channels that no longer exist here

**File:** `src/backend/sidecar/steamAuthFlowRegistration.ts:1-137`
**Issue:** About 130 lines of header describe the QR, credential, guard, identity, redeem and client-setup handlers, with
`main.ts` line numbers, for channels this file no longer registers (a paragraph admits "history only"). The remaining
registrations are five bottle and bridge handlers and `getSteamInstallSize`. The stale text will mislead the next reader
about which process owns what.
**Fix:** Cut the header to what the file registers and move the history to the phase notes.

### IN-07: `build_refresh_inputs` accepts `in_flight` and discards it

**File:** `src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs:166-173`
**Issue:** `let _ = in_flight;` with a comment that the TS also ignored it. The parameter exists only so the caller "hands
over exactly what the shim sent"; the `InputsFn` type, `Run::build_inputs` and `RefreshDeps` all thread it through for no
effect (the reconcile uses `self.call.in_flight` directly).
**Fix:** Drop the parameter from `build_refresh_inputs` and `InputsFn`.

---

_Reviewed: 2026-12-02T18:30:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
