---
phase: 90-steam-services-and-typescript-depot-path
plan: 16
subsystem: steam
tags: [typescript, steam, session-shim, rustinvoke, lease-table, schedule, anonymous-pics]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-14 the steamsvc_* channels and their reply shapes; 90-03 the steamServicesShimSchedule gate; 90-15 the sign-in and redeem native channels
provides:
  - session/steamsvcShims.ts, seven one-call typed requestRustInvoke(RUST_STEAMSVC_*) shims (acquire, acquire-open, probe-credential, ensure-client-ready, note-auth-trigger, note-refresh-trigger, refresh)
  - session/sessionShim.ts, SteamSessionShim and createSteamSessionShim, nine members over one steamsvc call or a config-mirror read, with the lease table as the only TS state
  - session/anonPics.ts, createAnonymousPicsSource over steamcm_anon_product_info, and isPublicOnlyEntry moved beside it
  - 25 schedule rows (shims, survivors, members) each with the deletedBy of its last caller; the schedule gains a wiredIn field and a member naming check
affects: [90-17, 90-18, 90-19]

status: complete
commits: 4
plan_head_before: d2c14cf27d658b62280560baacfe4831c599ef2b
plan_head_after: 3cc6d30ea88027eaa8cfe5891c7f50824df32f0a
actuals:
  tokens: 23000
  tasks: 3
  commits: 4

tech-stack:
  added: []
  patterns:
    - "A shim returns the transport's Promise<unknown>; the caller narrows it with a small parse that turns anything malformed into a plain refusal, so a Rust bug cannot become a half-built lease or a thrown error"
    - "A schedule survivor no file calls yet carries wiredIn instead of usedBy, and the test fails the moment an export is named, forcing the wiring plan to drop it"
    - "A member survivor (an interface member, whose word is shared with every other class) is checked for naming, not for exact usedBy equality"

key-files:
  created:
    - src/backend/storeManagers/steam/session/steamsvcShims.ts
    - src/backend/storeManagers/steam/session/sessionShim.ts
    - src/backend/storeManagers/steam/session/anonPics.ts
    - src/backend/storeManagers/steam/session/__tests__/steamsvcShims.test.ts
    - src/backend/storeManagers/steam/session/__tests__/sessionShim.test.ts
    - src/backend/storeManagers/steam/session/__tests__/anonPics.test.ts
  modified:
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/steamAuthSessionPolicy.test.ts
    - src/backend/storeManagers/steam/anonymousClient.ts

key-decisions:
  - "The shims answer Promise<unknown>, the repo's 86 shape, not Promise<SteamsvcAcquireReply>: checkShimShape does not see through an `as` cast on the returned call, so sessionShim.ts narrows the acquire pair with parseAcquireReply instead of a blind cast"
  - "steamsvcNoteRefreshTrigger turns an undefined renderer value into null with parameter defaults (`runner: string | null = null`), because the shape rule forbids `?? null` in a shim body and a JSON frame drops an undefined property"
  - "isPublicOnlyEntry is defined once, in session/anonPics.ts, and anonymousClient.ts re-exports it until 90-17 deletes that file and repoints the four callers"
  - "A getLogonFailure that stays null today is by design: the Rust acquire reply carries { ok:false, refusal } and no logonFailure (session.rs to_wire), so the member only holds one if Rust ever sends it; its sole caller, library/refresh.ts, goes in 90-18"

patterns-established:
  - "The shim layer holds no session policy: no token read, no verdict, no shutdown or sign-out fence, no idle close. The lease table is the only state"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "P-01: seven one-call steamsvc shims, each one returned typed requestRustInvoke(RUST_STEAMSVC_*), none taking or returning a token"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/session/__tests__/steamsvcShims.test.ts; steamServicesShimSchedule.test.ts 'every shim row has the shape it claims and sends its row channel'"
        status: pass
    human_judgment: false
  - id: D2
    description: "P-01: SteamSessionShim.acquireAuthenticated and acquireOpenAuthenticated make one steamsvc call and build a lease-bound client; getClient reads the lease table (latest held lease wins, none held fails leaseUnknown), replayed from the two recorded goldens"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/session/__tests__/sessionShim.test.ts (20 cases, incl. session--two-leases-latest-wins and session--no-lease-unknown replays)"
        status: pass
    human_judgment: false
  - id: D3
    description: "P-09: isLoggedIn and getPersistedSteamId64 read the steamConfigStore mirror synchronously; probeCredentialPresence is the steamsvc_probe_credential shim"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "sessionShim.test.ts 'config mirror reads and probe'"
        status: pass
    human_judgment: false
  - id: D4
    description: "D-07: every export and member of the session directory is a schedule row with the deletedBy of its last caller, discovered in both directions; sessionShim.ts imports nothing from tokenStore (T-90-49)"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamServicesShimSchedule.test.ts (29 tests, 25 named rows)"
        status: pass
      - kind: command
        ref: "! grep -n tokenStore src/backend/storeManagers/steam/session/sessionShim.ts"
        status: pass
    human_judgment: false
---

# Phase 90 Plan 16: The session shim layer Summary

**The TypeScript the surviving Steam code will call in place of SteamUser: seven one-call steamsvc shims, a SteamSessionShim whose only state is the lease table, and the anonymous PICS view, every piece a schedule row with an end date.**

## Performance

- **Duration:** 12 min
- **Started:** 2026-12-02T09:16:36Z
- **Completed:** 2026-12-02T09:29:33Z
- **Tasks:** 3
- **Files:** 9 (6 created, 3 modified)

## Accomplishments

- `steamsvcShims.ts`: `steamsvcSessionAcquire`, `steamsvcSessionAcquireOpen`, `steamsvcProbeCredential`, `steamsvcEnsureClientReady`, `steamsvcNoteAuthTrigger`, `steamsvcNoteRefreshTrigger`, `steamsvcRefresh`. Each is exactly one returned `requestRustInvoke(RUST_STEAMSVC_*)`, proved by the schedule's `checkShimShape`.
- `sessionShim.ts`: `createSteamSessionShim` with `acquireAuthenticated`, `acquireOpenAuthenticated`, `getClient`, `getLogonFailure`, `getPersistedSteamId64`, `isLoggedIn`, `probeCredentialPresence`, `dropLeases`, `releaseForShutdown`. The lease table is closure state, not module state. The two lease-table goldens (`two-leases-latest-wins`, `no-lease-unknown`) are replayed against it, with each recorded `steamcm_session_acquire` + `steamcm_licenses` pair fed back as the one `steamsvc_session_acquire` reply that now carries both.
- `anonPics.ts`: `createAnonymousPicsSource({ requestRustInvoke })` with one lazily built view over `steamcm_anon_product_info`; `isPublicOnlyEntry` lives here and `anonymousClient.ts` re-exports it.
- The schedule: 25 named rows, each `deletedBy` the phase of its last caller (acquire 95, acquireOpen 97, getClient 90.1, getPersistedSteamId64 90.1, getLogonFailure 90, isLoggedIn 94, probeCredentialPresence 94, ensureClientReady 90.1, noteAuthTrigger 90.2, noteRefreshTrigger 98, refresh 98, anon source 97, the shim object, its lease drops and `releaseForShutdown` 97).

## Task Commits

1. **Task 1 (tracer): `steamsvcSessionAcquire` and `acquireAuthenticated` over a scripted rustInvoke, with their rows** - `bb22577bb`
2. **Task 2: the other six shims, every member, the lease goldens, the anonymous PICS view** - `07142c34d`
3. **Deviation fix: module-state census, lease allow-lists, knip ratchet** - `f3ad20a1d`
4. **Task 3: schedule rows for everything else, both directions green** - `3cc6d30ea`

The tracer gate ran with `human_verify_mode` at its default and an automated-only `<verify>`: the verify (two jest suites, `pnpm codecheck`, prettier) was re-run end to end and passed before expansion.

## Files Created/Modified

See `key-files` above. The three modified files are the schedule test (Task 1 infrastructure and rows), `steamAuthSessionPolicy.test.ts` (allow-list) and `anonymousClient.ts` (one-line re-export).

## Decisions Made

See `key-decisions`. The one that later plans must act on: `isPublicOnlyEntry`'s `usedBy` includes `anonymousClient.ts`, which 90-17 deletes, so 90-17 removes that entry when it repoints `bridge/launchTarget.ts`, `directLaunch/directLaunchProbes.ts`, `installLocation.ts` and `optInDlc.ts` to import it from `session/anonPics`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The schedule could not hold the plan's rows as written**
- **Found during:** Task 1
- **Issue:** `scheduledKeys` counted a `member: true` row inside the session directory as a discoverable key, so every `SteamSessionShim` member row (and the interface row, which `findExportedValues` does not see because it only lists values) read as an orphan. `survivorProblems` also demanded a non-empty `usedBy` that equals the set of files naming the word, which no row for `createSteamSessionShim` can meet before 90-17 wires it, and which is meaningless for words as common as `getClient` (named in 11 files) and `isLoggedIn` (25).
- **Fix:** `scheduledKeys` skips member rows (`existenceProblems` still checks them). A member's `usedBy` is checked for naming, not equality. A new `wiredIn` field marks a survivor no file calls yet: its `usedBy` stays empty and an export may not be named until the wiring plan drops `wiredIn`. Planted-fixture cases cover each rule.
- **Files modified:** `src/backend/__tests__/steamServicesShimSchedule.test.ts`
- **Commit:** `bb22577bb`, `3cc6d30ea`

**2. [Rule 3 - Blocking] The shim could not return a typed `Promise<SteamsvcAcquireReply>`**
- **Found during:** Task 1
- **Issue:** `checkShimShape` unwraps parentheses and `await` only, so `return requestRustInvoke(...) as Promise<X>` is reported as not the returned call. The transport answers `Promise<unknown>`.
- **Fix:** The shims return `Promise<unknown>` like every 86 shim; `SteamsvcAcquireReply` is still the exported reply type (now a non-exported union plus the reply alias) and `sessionShim.ts` narrows with `parseAcquireReply`, which is stricter than a cast.
- **Files modified:** `steamsvcShims.ts`, `sessionShim.ts`
- **Commit:** `bb22577bb`

**3. [Rule 3 - Blocking] Three existing gates failed on the new files**
- **Found during:** the wider run after Task 2 (`jest src/backend/__tests__`, `pnpm find-deadcode`)
- **Issue:** `moduleStateCensus` flagged two module-level `new Set` (refusal words, probe outcomes); `steamAuthSessionPolicy` Rules E and F rejected `sessionShim.ts` defining `acquireAuthenticated(` and `acquireOpenAuthenticated(`; the knip ratchet flagged three exported types used only inside their own files.
- **Fix:** the checks moved into function scope (`isRefusal` switch, inline `===`); `sessionShim.ts` joined both allow-lists with a comment; the three types are no longer exported.
- **Files modified:** `sessionShim.ts`, `steamsvcShims.ts`, `steamAuthSessionPolicy.test.ts`
- **Commit:** `f3ad20a1d`

**4. [Rule 1 - Plan divergence] Task boundaries drifted slightly**
- Task 1's `SteamSessionShim` holds `acquireAuthenticated`, `getClient` and `getLogonFailure` rather than `acquireAuthenticated` alone: the lease table is what `acquireAuthenticated` writes and `getClient` reads, and `getLogonFailure` is what a refusal writes, so splitting them left a written-but-never-read local that `noUnusedLocals` rejects. Their rows are in the Task 1 commit. The plan's Task 2 to Task 3 order left the schedule suite red between `07142c34d` and `3cc6d30ea` (six shims and two anon exports unscheduled), as the plan's task split implies.

**Total deviations:** 4 (3 blocking fixes, 1 plan-boundary note). **Impact:** none on scope; the schedule is stricter than planned (a `wiredIn` row fails the moment its export is named).

## Issues Encountered

- `getLogonFailure()` never returns a value against the current Rust: `AcquireReply::to_wire` answers `{ ok: false, refusal }` and omits `logonFailure`, which the plan's reply shape listed as optional. The shim records one if Rust sends it. Its only caller, `library/refresh.ts`, is deleted in 90-18 and Rust's own Refresh already reads the failure from its policy, so nothing is lost.
- The shim does not clear `logonFailure` on sign-out (the old `RustCmSession.reset()` did). Rust owns sign-out now and 90-18 deletes the only reader, so this was left as is.

## Known Stubs

None. `createSteamSessionShim`, `createAnonymousPicsSource`, `SteamSessionShim` and `dropLeases` have no non-test caller until 90-17 wires them; that is the plan's stated scope and each is a `wiredIn: '90-17'` schedule row, so it cannot outlive its wiring unnoticed. `steamsvcEnsureClientReady`, `steamsvcNoteAuthTrigger`, `steamsvcNoteRefreshTrigger` and `steamsvcRefresh` likewise await 90-17 and 90-18.

## Deferred Issues (pre-existing, not touched)

Unchanged from `deferred-items.md`: `steamLibPortComplete` D-30, `humbleFixtureRedaction` (untracked Humble capture), `valveClient` symlink, and the three knip findings (`GOLDEN_ROOT`, `RustScript`, `RustSteamSvcChannel`). `pnpm find-deadcode` reports exactly those three and nothing from this plan.

## Threat Flags

None. No new endpoint, auth path or file access; the shims send reasons, triggers and an appId and no token (T-90-49), the lease table is the only state (T-90-50), and both-direction discovery with planted fixtures covers T-90-51.

## Next Phase Readiness

Ready for 90-17: build `createSteamSessionShim({ rustInvoke, stores })` in the `steam-user` boot step, retype `ManagerDeps.steamUser` and `anonymousClient`, then drop each `wiredIn` row for `usedBy`. When `anonymousClient.ts` is deleted, remove it from `isPublicOnlyEntry`'s `usedBy`.

## Self-Check: PASSED

- Created files exist: `steamsvcShims.ts`, `sessionShim.ts`, `anonPics.ts` and the three `__tests__` files (FOUND).
- Commits `bb22577bb`, `07142c34d`, `f3ad20a1d`, `3cc6d30ea` are ancestors of HEAD (FOUND).
- Plan verification: the three session suites and the schedule suite pass (82 tests across the session directory and schedule); `pnpm codecheck` passes; `grep -cE '^export async function steamsvc'` is 7; the schedule has 25 named rows; prettier and eslint are clean on every file written.
