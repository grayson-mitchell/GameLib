# Phase 97.3 deferred items

## Found in 97.3-18 (2026-12-17): lint and clippy failures inherited from main

**RESOLVED in 97.3-19 (2026-12-17), before the battery:** lint errors in `4dd609d2fb`, clippy warnings in the commit after it. Both
gates pass, with no ceiling raised and no baseline widened. The text below is the record as found.

Both gates are red on files that are byte-identical to main at `0ad126d879` (the branch's merge base), so they are not caused
by this plan or this phase. Neither was fixed here (scope boundary), and no ceiling was raised.

**`pnpm lint`: 3 errors in the production scope, 7 in the tests scope.** Files with errors:

- `src/backend/storeManagers/index.ts` (unused `deps`)
- `src/backend/storeManagers/steam/session/sessionShim.ts` (unused `SignInProbeOutcome`)
- `src/backend/storeManagers/steam/session/steamsvcShims.ts` (unused `AuthSessionReason`)
- `src/backend/__tests__/gogShimSchedule.test.ts` (unused `RUNNER_MISC_FILE`; this plan changes only its file floor)
- `src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts` (unused imports)
- `src/backend/sidecar/__tests__/signInProbeBootWire.test.ts` (`require()` style import)

**darwin clippy ratchet (`cargo +1.99.1 clippy --workspace --all-targets`): 11 warnings against an empty ceiling map**, all
introduced by Phase 92.3 commits:

- `dead_code` x3: `gamelib-nile/tests/login_stub.rs:609` (`ACCOUNT`), `src-tauri/src/safety_dispatch.rs:86` (`census_for`), `:91` (`titles_for`)
- `clippy::type_complexity` x4: `gamelib-nile/src/parse/progress.rs:241`, `src-tauri/src/signin_dispatch.rs:996`, `:997`, `:1023`
- `clippy::redundant_closure` x2: `src-tauri/src/sideload_dispatch.rs:488`, `src-tauri/src/signin_dispatch.rs:714`
- `clippy::cloned_ref_to_slice_refs` x1: `src-tauri/src/nile_dispatch.rs:620`
- `clippy::bool_comparison` x1: `src-tauri/src/signin_dispatch.rs:1912`
