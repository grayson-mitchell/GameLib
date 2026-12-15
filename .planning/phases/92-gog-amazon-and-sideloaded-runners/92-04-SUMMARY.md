---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 04
subsystem: testing
tags: [jest, gate, discord, rust, gamelib-launch, powershell]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-01 (the 92 / 92.1 / 92.2 split and the 92.2 gate contract)"
provides:
  - "discordPresenceAbsent.test.ts: five-arm SC2 gate (D-08) naming the 2026-11-17 operator decision, with planted-violation self-tests"
  - "gamelib_launch::runner::call_runner::powershell_literal, now pub, with the out-of-crate vector test tests/powershell_literal.rs"
  - "D-10 recorded as parity at HEAD, with evidence"
affects: [92-14, 92-16, 92-25]

actuals:
  tokens: 5400   # chars/4 over the two task commits' diff (21502 chars)
  tasks: 3
  # MEASURED: git rev-list --count plan_head_before..plan_head_after. Both are this plan's task commits
  # (107afb89ee, 9e122bc1f2); Task 3 is verification only and made no commit.
  commits: 2
plan_head_before: fdca4aeba66507d66d1e64bb6c6806d10567afe1
plan_head_after: 9e122bc1f2d090348c8e3fa06218b14db2ea4ddd

tech-stack:
  added: []
  patterns:
    - "Gate with module-scope walks, a floor per walk, a stale-entry check on the allow list, and a self-test plus clean twin per arm, planted trees under mkdtemp"

key-files:
  created:
    - src/backend/__tests__/discordPresenceAbsent.test.ts
    - src-tauri/crates/gamelib-launch/tests/powershell_literal.rs
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs

key-decisions:
  - "powershell_literal becomes pub with its body byte-identical; windows_argument and POWERSHELL_SINGLE_QUOTES stay private"
  - "The gamelib-steamsvc twin is left alone (see Observations)"

requirements-completed: [STO-02]

duration: 35min
completed: 2026-12-12
---

# Phase 92 Plan 04: Discord gate, public PowerShell escaper, D-10 confirmation Summary

**A five-arm jest gate pins Discord absent by the 2026-11-17 operator decision, `powershell_literal` is now `pub` and pinned from outside gamelib-launch, and D-10 is confirmed already at HEAD.**

## Performance

- **Tasks:** 3 (1 tracer, 1 tdd auto, 1 verification-only)
- **Commits:** 2 (`107afb89ee`, `9e122bc1f2`); Task 3 made none by design

## Accomplishments

- `src/backend/__tests__/discordPresenceAbsent.test.ts`: five arms (dependency, frontend toggle, catalogue, settings key, client import), 13 tests. The header records the decision of 2026-11-17 (REQUIREMENTS-v0.11.md Out of Scope) and the history (88.1 `discord-rpc-dropped`, 261128-tpe, 261206-ta1). Six `self-test:` cases plant a violation and a clean twin per arm; planted trees use `mkdtempSync(os.tmpdir())` and the gate spawns nothing.
- `powershell_literal` is `pub` (body byte-identical, one doc sentence added). `tests/powershell_literal.rs` was written first and failed `E0603` (RED), then passed (GREEN) with seven vectors: Windows path with a space, empty string, ASCII quote, each of U+2018..U+201B doubled, U+201C untouched, `x'; calc; '`, and `$(x) ${env:A} $HOME` plus a backtick-n kept verbatim.
- D-10 verified at HEAD with no code change.

## Census at execution

| Arm | Scanned at execution | Floor | Hits |
|-----|----------------------|-------|------|
| Cargo.toml files (`src-tauri/Cargo.toml` + `crates/*/Cargo.toml`) | 39 | 37 | 0 |
| src/frontend files (comment-stripped) | 544 | 500 | 0 |
| settings-key raw walk (`src/`, `src-tauri/`) | 25,816 | 20,000 | 0 outside ALLOW |
| import-scope files (ts/tsx/js/cjs/mjs/rs) | 2,376 | 2,000 | 0 |
| catalogue (`public/locales/en/gamelib.json`) | parsed | n/a | 0 |
| package.json dependency tables and `pnpm.overrides` | parsed | n/a | 0 |

ALLOW holds exactly four entries, all matched (none stale): the `prepare_launch/` golden prefix (583 files), the `gamelib-store` `corpus/` prefix (5 files), `golden_launch.rs` and `corpus.rs`. The four settings-schema files (`src/common/types.ts`, `src/common/types/ipc/settingsSchema.ts`, `src/common/types/ipc/ipcSchemaSnapshot.json`, `gamelib-store/src/schemas.json`) are asserted present in the walk and hold no `discordRPC`.

## D-10 evidence

Confirmed at HEAD `9e122bc1f2` with no file edited and no commit:

- The three delta keys are in `src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json`: `auth-sanitizers-redact-at-any-depth-and-add-no-key` (quick 261204-l6v, `d7749bc1f9`), `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value` (quick 261204-nne, `751f73720e`), `auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses` (quick 261205-8rk, `5e3de80928`).
- `LogSanitizer::GogAuth` (`runner/sanitize.rs:71`) still names `access_token`, `session_id`, `refresh_token`, `user_id`, which 92-14 uses.
- `fn a_nested_token_is_left` is gone from `sanitize.rs`.
- The todo `2026-11-27-auth-log-sanitizers-leave-nested-tokens-and-add-absent-keys` is in `.planning/todos/completed/` and none matches in `pending/`.
- `cargo test -p gamelib-launch --test golden_redaction` printed `compared 88 floor 88` and passed (19 tests); `--lib sanitize` passed (26 tests). The `panicked` line in that output is the expected-panic `ps_oracle` self-test, not a failure.

So D-10 is parity at HEAD and 92.2 owes nothing for it.

## Task Commits

1. **Task 1 (tracer): Discord gate** - `107afb89ee` (test). Tracer verified end to end (jest 13/13, `pnpm codecheck` clean, prettier clean) before Task 2.
2. **Task 2: public powershell_literal** - `9e122bc1f2` (feat). `cargo test --test powershell_literal --test golden_runner` and `--lib call_runner` pass (7, 30 and 34 tests); `cargo fmt --check -p gamelib-launch` clean; the escaper list is still exactly `call_runner.rs` plus the `gamelib-steamsvc` twin; no fixture changed; `graphify update .` ran.
3. **Task 3: D-10 confirmation** - no commit (verification only).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Index access under `noUncheckedIndexedAccess`**
- **Found during:** Task 1 (`pnpm codecheck`)
- **Issue:** `line.split('#')[0]` and `m[1]` are `string | undefined`, TS2345 twice.
- **Fix:** `?? ''` on both.
- **Files modified:** `src/backend/__tests__/discordPresenceAbsent.test.ts`
- **Commit:** `107afb89ee` (fixed before commit)

Otherwise none; the plan executed as written. The plan quoted 37 Cargo files at planning time and the tree now has 39 (the new gamelib-gog crates); the floor stays 37 as the plan fixes it.

## Observations

- `gamelib-steamsvc` (`client_setup.rs`) keeps its documented `to_powershell_literal` twin. Joining it to the public escaper would add a dependency on `gamelib-launch` and change `Cargo.lock`, and `Cargo.lock` belongs to 92-03 in this wave. The escaper list is guarded at exactly two `fn …powershell_literal(` definitions.
- `Schedule I Free Sample.dxvk-cache` and the other dirty paths in the tree belong to the concurrent 91.2 session or earlier work; none was staged.

## Known Stubs

None.

## Threat Flags

None. `powershell_literal` going `pub` is the plan's own T-92-15, mitigated by the body being unchanged and the injection vectors pinned from outside the crate.

## Owed forward

- 92-16: reuses the `pub` `powershell_literal` and adds no second escaper.

## Self-Check: PASSED

- FOUND: src/backend/__tests__/discordPresenceAbsent.test.ts
- FOUND: src-tauri/crates/gamelib-launch/tests/powershell_literal.rs
- FOUND: commit 107afb89ee, commit 9e122bc1f2 (both ancestors of HEAD)
