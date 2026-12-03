---
phase: 91-epic-legendary-runner
reviewed: 2026-12-03T03:35:39Z
depth: standard
files_reviewed: 7
files_reviewed_list:
  - knip.jsonc
  - meta/legendaryRedact.ts
  - src-tauri/crates/gamelib-launch/src/move_install.rs
  - src-tauri/crates/gamelib-legendary/src/eos.rs
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--enable--linux-invalid-prefix-answers-not-enabled.json
  - src/backend/storeManagers/legendary/__tests__/oracle/eos.oracle.test.ts
  - src/common/types/ipc/sidecarInternal.ts
findings:
  critical: 0
  warning: 0
  info: 1
  total: 1
  necessity: 0
status: issues_found
---

# Phase 91: Code Review Report

**Reviewed:** 2026-12-03T03:35:39Z
**Depth:** standard
**Files Reviewed:** 7
**Status:** issues_found

## Summary

**Scope (user decision):** this review covers only the gap-closure changes from plans 91-21 and 91-22, that is
`git diff 710a12b9e HEAD -- <the seven files>`: 11 insertions and 10 deletions. It looks at the changed hunks and how
they interact with the code right around them. It does not review the rest of Phase 91.

The changes:

- `knip.jsonc`: `meta/captureLegendaryTranscripts.ts` is now a knip entry. This is correct. `package.json:69`
  (`capture:legendary`) runs it through `meta/runTs.cjs`, and knip's script parser cannot see a script started that way.
  The file's own comment block says files like this must be listed by hand.
- `meta/legendaryRedact.ts`: `PlaceholderName` is no longer exported. It is used only inside the module (lines 33, 56,
  153, 169). Nothing in `meta/` or `src/` imports it. The exported `ReplaceCounts = Record<PlaceholderName, number>`
  still type-checks: `tsc -p tsconfig.meta.json --noEmit` exits 0. Its one consumer
  (`meta/captureLegendaryTranscripts.ts:66,472`) is unaffected.
- `src/common/types/ipc/sidecarInternal.ts`: the unused `LegendaryProgressFrame` alias is removed. The zod schema (line
  261), the send-args tuple (line 449) and the `'shell'` owner row (line 468) are still there. The one consumer,
  `src/backend/legendaryrust/progressFrames.ts:21`, uses `safeParse` inference and never used the alias.
  `pnpm check:ipc-contract` reports both artifacts are up to date.
- `eos.rs`, `move_install.rs`, the eos oracle note and the invalid-prefix golden: only comment and note text changed. The
  two todo stems the comments name both exist in `.planning/todos/pending/`. `D-15` is the right decision to cite
  (91-CONTEXT.md:125, parity quirks filed as todos). The TS originals the comments describe are still there
  (`src/backend/utils.ts:870`, `eos_overlay.ts:68,229`).

Commands run and their results:

- `pnpm find-deadcode`: `PASS (308 baselined knip findings ...)`.
- The debt-marker scan, `git grep -E 'T[B]D|F[I]XME|X[X]X|H[A]CK'` over the eight phase paths: no matches (exit 1).
- eos oracle jest: 56/56 pass.
- `cargo test -p gamelib-legendary --features harness --test golden_eos`: 8/8 pass.
- `cargo fmt --check` on both crates: clean.

No behaviour changed, and no bug or security issue was found in the changed hunks. There is one Info item, about how the
new todo references are written.

One out-of-scope observation, not counted as a finding. Right after the reworded comment in `move_install.rs`, at
lines 566-578, the success and error branches are swapped: `ran.code != Some(0)` logs "Finished Moving". This is the
existing parity quirk already filed as `2026-12-02-move-install-robocopy-exit-code-read-inverted`. The 91-21 change did
not touch it.

## Narrative Findings (AI reviewer)

## Info

### IN-01: The two new todo references are worded differently, and one uses a `Todo:` marker token

**File:** `src-tauri/crates/gamelib-launch/src/move_install.rs:558`, `src-tauri/crates/gamelib-legendary/src/eos.rs:384`
**Issue:** The two reworded comments point at their todos in different ways:

- `move_install.rs` writes `Todo: 2026-12-03-move-install-robocopy-progress-has-no-bytes-or-eta.`
- `eos.rs` writes `todo 2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws records it.`

The `Todo:` form is a colon-terminated marker token. The verifier's case-sensitive `TBD|FIXME|XXX` regex does not match
it, but a case-insensitive debt-marker scan would (for example `rg -i 'todo:'`, or an IDE TODO pane). That would bring
back exactly the kind of marker match gap 2 just removed. A single citation form would also make these references easy
to find with one grep later, for example when a todo moves from `pending/` to `done/`.
**Fix:** Use the `eos.rs` prose form in both places, with no colon marker:

```rust
// Carried from the TS for parity (D-15): robocopy does not report bytes moved or an ETA, so those stay
// blank. Recorded in todo 2026-12-03-move-install-robocopy-progress-has-no-bytes-or-eta.
```

---

_Reviewed: 2026-12-03T03:35:39Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
