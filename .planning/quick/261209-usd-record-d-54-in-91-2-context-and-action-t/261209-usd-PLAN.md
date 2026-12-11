---
phase: quick-261209-usd
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - .planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-CONTEXT.md
  - .planning/todos/pending/2026-12-08-legendary-app-context-never-loads-the-library.md
  - .planning/todos/completed/2026-12-08-legendary-app-context-never-loads-the-library.md
  - .planning/todos/pending/2026-12-02-legendary-eos-enabled-probe-is-a-per-chunk-substring-test.md
  - .planning/todos/pending/2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws.md
  - .planning/todos/pending/2026-12-02-legendary-store-content-request-carries-no-user-agent.md
  - .planning/todos/pending/2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md
autonomous: true
requirements: ["quick:261209-usd"]

estimate:
  tokens: 25000
  raw_tokens: 25000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "91.2-CONTEXT.md carries a `- **D-54:**` bullet placed after D-53's last line and before `### Claude's Discretion`, in the bold-lead style of D-46..D-53, recording all five operator decisions (one close, three folds, one Phase 99 schedule) and that the D-46 sweep still handles any other leftover"
    - "D-48's `Not folded` bullet keeps its original words verbatim and gains an `Amended by D-54` pointer, so it no longer contradicts D-54"
    - "`### Folded Todos`, the canonical_refs `### Folded todos` list and `<deferred>` each name the D-54 outcome: the three folded todo files, the closed app-context todo and the Phase 99 installer check"
    - "`2026-12-08-legendary-app-context-never-loads-the-library.md` is in `.planning/todos/completed/` (moved with git mv, gone from pending/), with a `status: \"RESOLVED 2026-12-09...` line, `resolves_phase: \"91.1\"`, and a `## Resolution` section naming b7cf37cf4 and 184e8b723 and saying plainly that the suggested shell test was not checked for"
    - "The four other todos stay in pending/ with `ready: code`, their severity and platform values unchanged, the key order severity, platform, ready intact, and a `## Decision` section dated 2026-12-09 (operator, D-54); the installer one records options (a) Authenticode check with an Electronic Arts / Ubisoft signer and (b) the stale-installer delete, scheduled for Phase 99"
    - "`pnpm planning-gates` passes, and the two commits contain only the seven paths above, never STATE.md, state.json, this PLAN, the SUMMARY or any other dirty file"
  artifacts:
    - path: .planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-CONTEXT.md
      provides: "D-54 and the consistent Folded Todos, canonical_refs and deferred entries"
    - path: .planning/todos/completed/2026-12-08-legendary-app-context-never-loads-the-library.md
      provides: "The closed app-context todo with its resolution evidence"
    - path: .planning/todos/pending/2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md
      provides: "The operator's (a)+(b) decision, scheduled for Phase 99"
  key_links:
    - from: .planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-CONTEXT.md
      to: .planning/todos/pending/2026-12-02-legendary-eos-enabled-probe-is-a-per-chunk-substring-test.md
      via: "D-54 and the Folded Todos entry name the file; the 91.2 planner reads them to put the fix in the EOS plan before the gate"
    - from: .planning/todos/pending/2026-12-02-legendary-store-content-request-carries-no-user-agent.md
      to: .planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-CONTEXT.md
      via: "the todo's `## Decision` cites D-54 and batch C (D-48)"
---

<objective>
Record operator decision D-54 in the 91.2 phase context and action the five legendary todos 91.2 does not yet claim,
exactly as the operator decided (locked; do not reinterpret):

1. `2026-12-08-legendary-app-context-never-loads-the-library.md`: close as already fixed by 91.1 (move to completed,
   add the resolution).
2. `2026-12-02-legendary-eos-enabled-probe-is-a-per-chunk-substring-test.md`: fold into 91.2, landing before the gate
   with D-52's EOS fix; `ready: live-gate` becomes `ready: code`.
3. `2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws.md`: fold into the
   same EOS plan; `ready: code`.
4. `2026-12-02-legendary-store-content-request-carries-no-user-agent.md`: fold into batch C / the extra-info plan with
   D-52's slug fix; `ready: code`.
5. `2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md`: operator decision (a)+(b),
   scheduled for Phase 99, not 91.2; `ready: human` becomes `ready: code`; add a `## Decision` section.

Purpose: 91.2 has no plans yet. Its planner reads 91.2-CONTEXT.md, so D-54 must be there, and must not be contradicted
by D-48's older "Not folded" bullet, before 91.2 is planned.
Output: one edited CONTEXT file, one todo moved to completed, four todos edited in place. Docs only: no code, no tests.
Tracer-first does not apply: there is one layer (planning markdown) and no runnable path.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-CONTEXT.md

Facts the planner already checked (do not re-derive):
- In 91.2-CONTEXT.md, D-48's `Not folded` bullet ends on the line ending `(UI, not Epic).`; D-53's last line ends
  `and D-39 applies.` (D-53 has a blank line inside it, so D-54 goes after THAT line, not after the bullet list);
  `### Claude's Discretion` follows. The decisions section's list is `### Folded Todos` (capital T); the canonical_refs
  list is `### Folded todos` (lower-case t), ending before `### Patterns and conventions`.
- Completed todos in this repo carry `status: "RESOLVED <date> ..."` and `resolves_phase:` frontmatter after `ready:`
  (for example `.planning/todos/completed/2026-12-02-legendary-eos-overlay-has-no-game-info-so-every-progress-line-logs-an-error.md`).
  The todo triage gate (`.planning/todos/todo-frontmatter-gate.py`) scans `pending/` only.
- Evidence for item 1: the todo's `created:` is 2026-12-08T04:20:47Z (17:20 +1300). `b7cf37cf4` (2026-12-08 22:12
  +1300, 91.1-15) added `boot()` at `src-tauri/src/legendary_dispatch.rs` lines 211-229, which calls
  `legendary_library::init_and_sweep_bounded`; `184e8b723` (91.1-26) runs the `legendary_library_init` op under the
  same `LIBRARY_INIT_TIMEOUT`. Whether a shell test for "a seeded profile's title is found after install()" exists was
  NOT checked, by operator instruction: say so, and do not go looking.
- Evidence for item 2: `.planning/phases/91-epic-legendary-runner/91-UAT.md` test 5 result says "the first
  eos_is_enabled answered true with no overlay enabled".
- Every edited path is under `.planning/`, which `.prettierignore` ignores (line 29). `npx prettier --file-info` on the
  CONTEXT file and on a pending and a completed todo path returned `"ignored": true` at plan time, so no
  `prettier --check` is run (it would carry a green that proves nothing); the verify blocks assert the ignore instead.
- The working tree has unrelated dirty and untracked files (`.planning/state.json`, `89-VERIFICATION.md`,
  `90.4-RESEARCH.md`, spike logs, `persist_window.rs`, a `.dxvk-cache`, and others). Never stage them. Never use
  `git add -A`, `git add .`, `git commit -a`, or a gsd-tools/gsd-sdk `commit` without `--files` (it sweeps every dirty
  `.planning` file).
</context>

<drafts>
The exact text to insert. Copy it as written; wrapping to about 120 columns with two-space (bullet) or four-space
(sub-bullet) continuation indents matches the file's style.

**Draft A: the Gathered line in 91.2-CONTEXT.md (replace the whole line 3)**

```
**Gathered:** 2026-12-08 (updated 2026-12-09 after 91.1 completed: D-49..D-53; D-54 the same day)
```

**Draft B: the D-48 amendment (insert directly after the line ending `(UI, not Epic).`, before the blank line)**

```
    *Amended by D-54 (2026-12-09):* two of these are no longer unclaimed. The user-agent todo is folded into batch C,
    and the third-party installer todo has an operator decision and is scheduled for Phase 99. The other three stand.
```

**Draft C: D-54 (insert after D-53's last line, the one ending `and D-39 applies.`, before the blank line and
`### Claude's Discretion`)**

```
- **D-54:** **The five legendary todos 91.2 did not yet claim are actioned** (operator, 2026-12-09). This amends
  D-48's "Not folded" bullet for two of them. A todo that lands in 91.2 is fixed in its own commit and closed when it
  lands, with a D-15 delta where the quirk was ported, as in D-48 and D-52. The D-46 sweep still handles any other
  legendary leftover.
  - `2026-12-08-legendary-app-context-never-loads-the-library.md`: **closed as already fixed by 91.1**, with no 91.2
    work. The todo was filed 2026-12-08 at 17:21 (+1300). `b7cf37cf4` (91.1-15, 22:12 the same day) added `boot()` in
    `src-tauri/src/legendary_dispatch.rs`, which runs `legendary_library::init_and_sweep_bounded` at startup, and
    `184e8b723` (91.1-26) bounds the `legendary_library_init` op. The todo's suggested shell test (a seeded profile's
    title is found after `install()`) was not checked for.
  - `2026-12-02-legendary-eos-enabled-probe-is-a-per-chunk-substring-test.md`: **folded, landing before the gate** in
    the same plan as D-52's EOS latest-version fix, because gate item 4 uses the EOS panel. The fix reads the
    `Overlay enabled: (Yes|No)` line itself, buffered across chunks. The quirk has been seen live: `91-UAT.md` test 5
    observed "the first eos_is_enabled answered true with no overlay enabled". `ready: live-gate` becomes
    `ready: code`. Capturing the real Windows and Linux `eos-overlay info` output stays with Phase 99.
  - `2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws.md`: **folded into
    the same EOS plan**, before the gate; `ready: code`. The live Linux check stays with Phase 99.
  - `2026-12-02-legendary-store-content-request-carries-no-user-agent.md`: **folded into batch C (D-48), in the
    extra-info plan with D-52's slug fix.** Set an explicit User-Agent on the reqwest client; `ready: code`.
  - `2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md`: **operator decision (a)+(b),
    scheduled for Phase 99 (Windows host), not 91.2.** (a) An Authenticode signature check of the downloaded EA or
    Ubisoft installer before it runs, requiring the signer to be Electronic Arts / Ubisoft. (b) Any stale installer in
    `<toolsPath>/redist/legendary` is deleted before the download. It is a deliberate delta, recorded in `deltas.json`
    when it is implemented. `ready: human` becomes `ready: code`, and the todo records the decision in a `## Decision`
    section.
```

**Draft D: `### Folded Todos` (insert the three entries after the D-52 latest-version entry, whose second line is
`  gate.`; then replace the existing two-line `- Batches A to D ...` bullet with the four-line one below)**

```
- `2026-12-02-legendary-eos-enabled-probe-is-a-per-chunk-substring-test.md` (minor, windows): D-54, with D-52's EOS
  fix, before the gate.
- `2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws.md` (minor, linux):
  D-54, the same EOS plan.
- `2026-12-02-legendary-store-content-request-carries-no-user-agent.md` (minor): D-54, batch C with D-52's slug fix.
- Batches A to D of unclaimed legendary todos (27 todos): folded by D-48. D-54 also closes
  `2026-12-08-legendary-app-context-never-loads-the-library.md` as fixed by 91.1 and sends
  `2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md` to Phase 99. The rest of the
  legendary quirk todos 91.1 has not closed are handled by the D-46 sweep rule.
```

**Draft E: canonical_refs `### Folded todos` (append after the D-48 batches bullet, whose last line ends
`` `2026-11-29-legendary-progress-*.md`) ``)**

```
- D-54 (in `.planning/todos/pending/`): `2026-12-02-legendary-eos-enabled-probe-is-a-per-chunk-substring-test.md`,
  `2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws.md`,
  `2026-12-02-legendary-store-content-request-carries-no-user-agent.md`;
  `.planning/phases/91-epic-legendary-runner/91-UAT.md` test 5 (the live wrong `eos_is_enabled` answer)
```

**Draft F: the Deferred Ideas section (append the two bullets after the D-46 bullet; replace the `### Reviewed Todos (not folded)`
paragraph with the one below)**

```
- The third-party installer's Authenticode check and stale-installer delete → Phase 99, on a Windows host (D-54).
- The real Windows and Linux `eos-overlay info` capture and the live Linux declined-prefix check → Phase 99 (D-54).
```

```
`todo.match-phase 91.2` matched 127 pending todos. About 40 are legendary or EOS quirks: 27 are folded by D-48 and 3
by D-54, D-54 closes one as fixed by 91.1 and sends one to Phase 99, and the rest are handled by the D-46 sweep rule.
The rest matched on generic words ("phase", "live", "gate") and are not Epic work: for example the blank packaged
render, the CrossOver trial and the Steam items.
```

**Draft G: completed app-context todo, two frontmatter lines (insert after `ready: code`, before the closing `---`)**

```
status: "RESOLVED 2026-12-09, fixed by 91.1 and closed under 91.2 D-54: b7cf37cf4 (91.1-15) added boot() in src-tauri/src/legendary_dispatch.rs, which runs legendary_library::init_and_sweep_bounded at startup, and 184e8b723 (91.1-26) bounds the legendary_library_init op. The suggested shell test was not checked for; see ## Resolution."
resolves_phase: "91.1"
```

**Draft H: completed app-context todo, appended at the end of the file (one blank line before it)**

```
## Resolution

Closed 2026-12-09 as already fixed by 91.1 (91.2 D-54, operator). This todo was filed 2026-12-08 at 17:21 (+1300).
Commit `b7cf37cf4` (91.1-15, 22:12 the same day) added `boot()` in `src-tauri/src/legendary_dispatch.rs` (about lines
211-229): `install()` starts one bounded `legendary-boot-init` task, which arms the `installed.json` watcher and then
runs `legendary_library::init_and_sweep_bounded`, so the app's own `LegendaryCtx` loads the library at startup.
Commit `184e8b723` (91.1-26) runs the `legendary_library_init` op under the same bound (`LIBRARY_INIT_TIMEOUT`).

Not checked: the suggested fix's shell test (a seeded profile's title is found after `install()`) was not checked for,
so whether 91.1 added one is unknown.
```

**Draft I: eos-enabled-probe todo, appended at the end**

```
## Decision

2026-12-09, operator (91.2 D-54): folded into 91.2, in the same plan as the D-52 EOS latest-version fix, landing
before the live gate (gate item 4 uses the EOS panel). It has been seen live: `91-UAT.md` test 5 observed "the first
eos_is_enabled answered true with no overlay enabled". So the fix comes first, ahead of the capture the Solution
orders: read the `Overlay enabled: (Yes|No)` line itself, buffered across chunks. Capturing the real Windows and
Linux `eos-overlay info` output stays with Phase 99.
```

**Draft J: eos-declined-prefix todo, appended at the end**

```
## Decision

2026-12-09, operator (91.2 D-54): folded into 91.2, in the same EOS plan as the enabled-probe fix and the D-52 EOS
latest-version fix, landing before the live gate. The live Linux check stays with Phase 99.
```

**Draft K: store-content user-agent todo, appended at the end**

```
## Decision

2026-12-09, operator (91.2 D-54): folded into 91.2 batch C (D-48), in the extra-info plan with the D-52 slug fix. Set
an explicit User-Agent on the reqwest client now, rather than waiting for a live refusal on the Phase 99 checks. The
replay pins the recorded absence, so the change is named in `golden/extra/deltas.json` as the Solution describes.
```

**Draft L: third-party installer todo, appended at the end**

```
## Decision

2026-12-09, operator (91.2 D-54): both (a) and (b).

- (a) Before the downloaded EA or Ubisoft installer runs, check its Authenticode signature, requiring the signer to
  be Electronic Arts / Ubisoft.
- (b) Delete any stale installer in `<toolsPath>/redist/legendary` before downloading.

This is a deliberate delta from the TS, recorded in `deltas.json` when it is implemented. It is scheduled for Phase 99
(Windows host), not 91.2.
```
</drafts>

<tasks>

<task type="auto">
  <name>Task 1: Record D-54 in 91.2-CONTEXT.md and make D-48, Folded Todos, canonical_refs and deferred agree with it</name>
  <files>.planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-CONTEXT.md</files>
  <read_first>.planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-CONTEXT.md lines 1-5, 111-207, 247-254 and 304-316 only (the planner already located every anchor; see the context block)</read_first>
  <action>
  Implements D-54 (operator, 2026-12-09). Use the Edit tool for every change (scoped replacements); never Write the
  whole file. Make six edits, each from the drafts block:
  (1) replace the `**Gathered:**` line with Draft A;
  (2) insert Draft B directly after the line ending `(UI, not Epic).` inside D-48's Not-folded bullet. Do NOT change
  any existing word of D-48: the amendment is a pointer, not a rewrite of history;
  (3) insert Draft C after D-53's last line (the one ending `and D-39 applies.`), keeping one blank line between it
  and `### Claude's Discretion`;
  (4) in `### Folded Todos`, insert Draft D's three new entries after the D-52 latest-version entry, and replace the
  existing `- Batches A to D ...` bullet (two lines) with Draft D's four-line version;
  (5) in canonical_refs `### Folded todos`, append Draft E after the D-48 batches bullet;
  (6) in the Deferred Ideas section, append Draft F's two bullets after the D-46 bullet and replace the
  `### Reviewed Todos (not folded)` paragraph with Draft F's paragraph.
  Do not touch any other decision (D-01..D-53 text stays byte-for-byte, apart from the D-48 insertion).
  Then commit only this file: `git add` the CONTEXT path explicitly, confirm `git diff --cached --name-only` prints
  exactly that one path, and commit with message `docs(91.2): record D-54, the five unclaimed legendary todos`,
  ending with the attribution trailers from your session's system reminder.
  </action>
  <verify>
    <automated>C=.planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-CONTEXT.md; S='eos-enabled-probe-is-a-per-chunk-substring-test|eos-declined-prefix-is-silent|store-content-request-carries-no-user-agent'; fail=0; grep -q '^- \*\*D-54:\*\*' $C || { echo "no D-54 bullet"; fail=1; }; awk '/^- \*\*D-53:\*\*/{a=NR} /^- \*\*D-54:\*\*/{b=NR} /^### Claude.s Discretion/{c=NR} END{exit !(a && b && c && a<b && b<c)}' $C || { echo "D-54 out of place"; fail=1; }; sed -n '/^- \*\*D-48:\*\*/,/^- \*\*D-49:\*\*/p' $C | grep -q 'Amended by D-54' || { echo "D-48 not amended"; fail=1; }; grep -q 'Not folded:\*\* `legendary-third-party-installer-is-downloaded-and-run-unchecked`' $C || { echo "D-48 history lost"; fail=1; }; test "$(sed -n '/^### Folded Todos/,/^## Canonical References/p' $C | grep -oE "$S" | sort -u | wc -l | tr -d ' ')" -eq 3 || { echo "Folded Todos"; fail=1; }; test "$(sed -n '/^### Folded todos/,/^### Patterns and conventions/p' $C | grep -oE "$S" | sort -u | wc -l | tr -d ' ')" -eq 3 || { echo "canonical_refs"; fail=1; }; sed -n '/^## Deferred Ideas/,$p' $C | grep -q 'D-54' || { echo "deferred"; fail=1; }; test "$(sed -n '/^- \*\*D-54:\*\*/,/^### Claude.s Discretion/p' $C | grep -oE 'b7cf37cf4|184e8b723' | sort -u | wc -l | tr -d ' ')" -eq 2 || { echo "hashes"; fail=1; }; sed -n '/^- \*\*D-54:\*\*/,/^### Claude.s Discretion/p' $C | grep -q 'was not checked for' || { echo "honest note"; fail=1; }; grep -q '^\*\*Gathered:\*\*.*D-54' $C || { echo "Gathered"; fail=1; }; npx prettier --file-info $C | grep -q '"ignored": true' || { echo "not prettier-ignored"; fail=1; }; test $fail -eq 0 && echo TASK1-OK</automated>
    Baselines, measured on the current tree at plan time (counts are matching lines or distinct matches; 0 = absent):
    - D-54 bullet present [HEAD=0 EXPECT>=1 @831241c58]
    - order D-53, D-54, Claude's Discretion holds (awk exit 0 = 1) [HEAD=0 EXPECT==1 @831241c58]
    - `Amended by D-54` inside the D-48 region [HEAD=0 EXPECT>=1 @831241c58]
    - D-48's original `Not folded:` literal, proving history kept [HEAD=1 EXPECT>=1 @831241c58 GUARD MUTATION: rewording D-48's Not-folded bullet instead of appending Draft B]
    - distinct folded slugs in `### Folded Todos` [HEAD=0 EXPECT==3 @831241c58]
    - distinct folded slugs in canonical_refs `### Folded todos` [HEAD=0 EXPECT==3 @831241c58]
    - D-54 in the Deferred Ideas section [HEAD=0 EXPECT>=1 @831241c58]
    - distinct commit hashes in the D-54 region [HEAD=0 EXPECT==2 @831241c58]
    - the honest-note phrase in the D-54 region [HEAD=0 EXPECT>=1 @831241c58]
    - Gathered line names D-54 [HEAD=0 EXPECT>=1 @831241c58]
    - path is prettier-ignored [HEAD=present EXPECT==present @831241c58 GUARD MUTATION: deleting the `.planning` line from .prettierignore]
    Prettier: the path is under `.planning`, which `.prettierignore` ignores (line 29); `--file-info` confirmed it at
    plan time, so `npx prettier --check` is omitted (it would be a green that proves nothing) and the verify asserts
    the ignore instead.
  </verify>
  <done>91.2-CONTEXT.md carries D-54 between D-53 and Claude's Discretion; D-48 keeps its words plus an "Amended by
  D-54" pointer; Folded Todos, canonical_refs and deferred name the D-54 outcomes; TASK1-OK printed; one commit holding
  only the CONTEXT path.</done>
</task>

<task type="auto">
  <name>Task 2: Close the app-context todo as fixed and record the operator's decision on the four others</name>
  <files>.planning/todos/pending/2026-12-08-legendary-app-context-never-loads-the-library.md, .planning/todos/completed/2026-12-08-legendary-app-context-never-loads-the-library.md, .planning/todos/pending/2026-12-02-legendary-eos-enabled-probe-is-a-per-chunk-substring-test.md, .planning/todos/pending/2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws.md, .planning/todos/pending/2026-12-02-legendary-store-content-request-carries-no-user-agent.md, .planning/todos/pending/2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md</files>
  <read_first>The five todo files (each 19-36 lines; read each once)</read_first>
  <action>
  Implements D-54 (operator, 2026-12-09) on the todo files.
  (1) App-context todo, closed as fixed by 91.1: run `git mv` from `.planning/todos/pending/` to
  `.planning/todos/completed/` (same file name). In the moved file insert Draft G's two lines after `ready: code`
  (before the closing `---`) and append Draft H at the end. Leave `created`, `title`, `area`, `files`, `severity`,
  `platform`, `ready` and the existing body as they are. Do not search the shell tests for the suggested test: the
  operator asked for an honest note that nobody looked for it, which Draft H already carries.
  (2) eos-enabled-probe todo: change only the value on its `ready:` line from `live-gate` to `code`; append Draft I.
  (3) eos-declined-prefix todo: change only the `ready:` value from `live-gate` to `code`; append Draft J.
  (4) store-content user-agent todo: change only the `ready:` value from `live-gate` to `code`; append Draft K.
  (5) third-party installer todo: change only the `ready:` value from `human` to `code`; append Draft L.
  In all four pending files keep `severity:` and `platform:` values untouched and the three keys in the order
  severity, platform, ready (the CI gate requires bare, lowercase, exact values in that order; never add a new value).
  Leave the existing Problem and Solution text as it is: each Decision section records what changed.
  Then stage exactly these paths: the rename is staged by `git mv`; `git add` the completed path (for its edits) and
  the four pending paths explicitly. Confirm `git diff --cached --no-renames --name-only | sort` prints exactly six
  lines: the four pending files, the app-context file under completed/, and the app-context file under pending/ (as
  the deletion side of the move). If anything else is staged, unstage it before committing. Commit with message
  `docs(91.2): action the five unclaimed legendary todos (D-54)`, ending with the attribution trailers from your
  session's system reminder.
  </action>
  <verify>
    <automated>P=.planning/todos/pending; K=.planning/todos/completed; N=2026-12-08-legendary-app-context-never-loads-the-library.md; E=$P/2026-12-02-legendary-eos-enabled-probe-is-a-per-chunk-substring-test.md; D=$P/2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws.md; U=$P/2026-12-02-legendary-store-content-request-carries-no-user-agent.md; I=$P/2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md; fail=0; test -f $K/$N || { echo "not in completed"; fail=1; }; test ! -e $P/$N || { echo "still in pending"; fail=1; }; grep -qx '## Resolution' $K/$N || { echo "resolution"; fail=1; }; grep -q '^status: "RESOLVED 2026-12-09' $K/$N || { echo "status"; fail=1; }; grep -qx 'resolves_phase: "91.1"' $K/$N || { echo "resolves_phase"; fail=1; }; test "$(grep -oE 'b7cf37cf4|184e8b723' $K/$N | sort -u | wc -l | tr -d ' ')" -eq 2 || { echo "hashes"; fail=1; }; sed -n '/^## Resolution$/,$p' $K/$N | grep -q 'was not checked for' || { echo "honest note"; fail=1; }; npx prettier --file-info $K/$N | grep -q '"ignored": true' || { echo "prettier: completed"; fail=1; }; for f in $E $D $U $I; do grep -qx 'ready: code' $f || { echo "ready: $f"; fail=1; }; grep -qx '## Decision' $f || { echo "decision: $f"; fail=1; }; sed -n '/^## Decision$/,$p' $f | grep -q 'D-54' || { echo "d54: $f"; fail=1; }; test "$(grep -E '^(severity|platform|ready):' $f | cut -d: -f1 | tr '\n' ,)" = "severity,platform,ready," || { echo "key order: $f"; fail=1; }; npx prettier --file-info $f | grep -q '"ignored": true' || { echo "prettier: $f"; fail=1; }; done; { grep -qx 'severity: minor' $E && grep -qx 'platform: windows' $E && grep -qx 'severity: minor' $D && grep -qx 'platform: linux' $D && grep -qx 'severity: minor' $U && grep -qx 'platform: any' $U && grep -qx 'severity: medium' $I && grep -qx 'platform: any' $I; } || { echo "severity/platform changed"; fail=1; }; for w in Authenticode 'Electronic Arts' 'redist/legendary' 'Phase 99'; do sed -n '/^## Decision$/,$p' $I | grep -q "$w" || { echo "installer decision lacks $w"; fail=1; }; done; out=$(pnpm planning-gates 2>&1); rc=$?; echo "$out" | tail -20; test $rc -eq 0 || fail=1; test $fail -eq 0 && echo TASK2-OK</automated>
    Baselines, measured on the current tree at plan time (the app-context file measured while still in pending/):
    - app-context file in completed/ [HEAD=absent EXPECT==present @831241c58]
    - app-context file in pending/ [HEAD=present EXPECT==absent @831241c58]
    - `## Resolution` heading [HEAD=error:2 EXPECT>=1 @831241c58]
    - `status: "RESOLVED 2026-12-09` line [HEAD=error:2 EXPECT>=1 @831241c58]
    - `resolves_phase: "91.1"` line [HEAD=error:2 EXPECT>=1 @831241c58]
    - distinct commit hashes [HEAD=error:2 EXPECT==2 @831241c58]
    - honest-note phrase inside the Resolution section [HEAD=error:2 EXPECT>=1 @831241c58]
    - each pending todo, `ready: code` line [HEAD=0 EXPECT>=1 @831241c58]
    - each pending todo, `## Decision` heading [HEAD=0 EXPECT>=1 @831241c58]
    - each pending todo, D-54 inside its Decision section [HEAD=0 EXPECT>=1 @831241c58]
    - each pending todo, key order severity, platform, ready (1 = holds) [HEAD=1 EXPECT==1 @831241c58 GUARD MUTATION: moving `ready:` above `platform:` in any of the four]
    - severity/platform values minor/windows, minor/linux, minor/any, medium/any (1 = unchanged) [HEAD=1 EXPECT==1 @831241c58 GUARD MUTATION: changing `severity: minor` to `severity: medium` in the user-agent todo]
    - installer Decision names each of Authenticode, Electronic Arts, redist/legendary, Phase 99 [HEAD=0 EXPECT==4 @831241c58]
    - `pnpm planning-gates` exit status [HEAD=0 EXPECT==0 @831241c58 GUARD MUTATION: writing `ready: Code` (capitalised) in any pending todo]
    - every path prettier-ignored [HEAD=present EXPECT==present @831241c58 GUARD MUTATION: deleting the `.planning` line from .prettierignore]
    Prettier: every path is under `.planning`, which `.prettierignore` ignores (line 29); `--file-info` confirmed it at
    plan time, so `npx prettier --check` is omitted and the verify asserts the ignore instead.
  </verify>
  <done>The app-context todo is in completed/ with RESOLVED status, `resolves_phase: "91.1"` and an honest Resolution;
  the four others are `ready: code` with unchanged severity/platform and a dated operator Decision citing D-54;
  planning gates pass; TASK2-OK printed; one commit holding exactly the six todo paths.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| working tree → git history | The tree holds unrelated dirty and untracked files that must not ride into these commits |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261209-usd-01 | Tampering | git staging in Tasks 1 and 2 | medium | mitigate | Stage by explicit path only (`git add <path>`, `git mv`); check `git diff --cached --no-renames --name-only` before each commit; never `git add -A`/`.`/`commit -a` or an unscoped gsd-tools commit; the plan-level verification checks both commits' file lists |
| T-261209-usd-02 | Repudiation | D-48 history in 91.2-CONTEXT.md | low | mitigate | D-48's original `Not folded` words are kept verbatim and amended with a pointer; Task 1's verify asserts the original literal still occurs once |
| T-261209-usd-SC | Tampering | npm/pip/cargo installs | low | accept | No package installs in this plan; `npx prettier` and `pnpm` use the repo's existing lockfile tools only |
</threat_model>

<verification>
After both commits:
- `git show --no-renames --name-only --format= HEAD~1` prints exactly the 91.2-CONTEXT.md path.
- `git show --no-renames --name-only --format= HEAD | sort` prints exactly the six todo paths (the app-context file
  under pending/ and under completed/, plus the four pending todos).
- `git status --short .planning/state.json .planning/STATE.md` still shows them as they were before execution (not
  committed by this plan).
- `out=$(pnpm planning-gates 2>&1); rc=$?; echo "$out" | tail -20; test $rc -eq 0`
</verification>

<success_criteria>
- D-54 is recorded in 91.2-CONTEXT.md and nothing in the file contradicts it (D-48 amended by pointer, Folded Todos,
  canonical_refs and deferred updated).
- All five todos are actioned exactly per the operator's locked decisions: one closed with honest evidence, three
  folded with `ready: code`, one decided (a)+(b) and scheduled for Phase 99 with `ready: code`.
- `pnpm planning-gates` passes; no unrelated file is committed.
</success_criteria>

<output>
Create `.planning/quick/261209-usd-record-d-54-in-91-2-context-and-action-t/261209-usd-SUMMARY.md` when done. Do NOT
commit STATE.md, state.json, this PLAN or the SUMMARY: the orchestrator handles them.
</output>
