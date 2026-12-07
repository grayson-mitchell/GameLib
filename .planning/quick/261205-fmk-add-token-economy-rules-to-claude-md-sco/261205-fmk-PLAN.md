---
phase: quick-261205-fmk
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - CLAUDE.md
autonomous: true
requirements: [quick-261205-fmk]

estimate:
  tokens: 25000
  raw_tokens: 25000
  tasks: 1
  confidence: low

must_haves:
  truths:
    - "CLAUDE.md has a `## Token economy (subagent dispatch)` section placed after `<!-- GSD:conventions-end -->` and before `<!-- GSD:architecture-start ... -->`, so it sits between `## Conventions` and `## Architecture` and inside no GSD-marked region"
    - "The executor-dispatch rule says: never point an executor at all prior summaries; name only the SUMMARY.md files the plan depends on and read frontmatter or the relevant section only. It cites stock gsd-core (no prior-wave summaries to executors when context_window < 500000, execute-phase.md required_reading), this project's 200000, and universal-anti-patterns.md #6 (frontmatter-only below 500k)"
    - "The carry-forward rule says: obligations between plans go into the receiving PLAN.md as a task or checklist item (at plan time or by the orchestrator before dispatch), never into an improvised `<context_from_orchestrator>` block; the improvisation counts (27 prompts for all-prior-summaries, 16 for the block) are stated"
    - "The output rule says: test, build and lint commands run filtered to failures plus the summary line (e.g. `2>&1 | tail -40`, `grep -E` on failures, a failures-only reporter), never the full log; unfiltered re-runs only on the specific failing test or file when the filtered view is not enough"
    - "The section carries a one-to-two-line evidence statement (2026-12-05: calls per gsd-executor 26 → 101, median peak context 70k → 344k, ~36k test/build output and ~7k summaries/carry-forward per executor) and states enforcement as discipline only"
    - "Everything else in CLAUDE.md is byte-identical to commit 608b0531c: the Conventions intro still says `Six conventions`, its table still has six data rows, and there are still 7 `<!-- GSD:*-start` markers"
    - "The new section is compact: 14 to 28 lines including blank lines"
  artifacts:
    - path: "CLAUDE.md"
      provides: "Token-economy rules for subagent dispatch, loaded by every session and subagent"
      contains: "## Token economy (subagent dispatch)"
  key_links:
    - from: "CLAUDE.md"
      to: "CLAUDE.md"
      via: "pure insertion on the blank line between `<!-- GSD:conventions-end -->` and `<!-- GSD:architecture-start source:.planning/research/ARCHITECTURE.md -->`; outside every marked region, so the Conventions index and the region count stay true"
---

<objective>
Add a compact `## Token economy (subagent dispatch)` section to CLAUDE.md with two discipline-only
rules the user approved: (1) executor dispatch context is scoped to the specific SUMMARY files a
plan depends on, and carry-forward obligations live in the receiving PLAN.md, not in an improvised
orchestrator block; (2) test, build and lint output is filtered to failures plus the summary line.

Purpose: CLAUDE.md is loaded on every call of every session and subagent, and every agent call
re-sends its whole context. Measured 2026-12-05, calls per gsd-executor rose 26 → 101 and median
peak context 70k → 344k between early November and early December; per executor, test/build output
averaged ~36k tokens and prior summaries plus carry-forward ~7k. These two rules target both.

Output: CLAUDE.md with one new section of 14-28 lines; nothing else in the file changed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md

Facts already verified at plan time (do not re-derive them; re-reading these files is the token
cost this task exists to cut):
- `~/.claude/gsd-core/workflows/execute-phase.md`: the executor prompt's `<required_reading>` block
  lists `*-CONTEXT.md`, `*-RESEARCH.md` and `${prior_wave_summaries}` only inside a
  `CONTEXT_WINDOW >= 500000` conditional; below that, executors receive no prior-wave summaries.
- `gsd_run query config-get context_window --raw` prints `200000` for this project
  (`.planning/config.json` sets no `context_window` key; 200000 is the resolved value).
- `~/.claude/gsd-core/references/universal-anti-patterns.md` item 6: SUMMARY.md reads are
  frontmatter-only at `context_window` < 500000.
- CLAUDE.md is prettier-visible: `npx prettier --file-info CLAUDE.md` reports
  `{ "ignored": false, "inferredParser": "markdown" }`, and `npx prettier --check CLAUDE.md`
  passes at HEAD 608b0531c. So the gamelib-conventions formatter rule applies and the check below
  is real, not vacuous. No need to load `Skill("gamelib-conventions")` for this task.
- CLAUDE.md layout at HEAD: line 80 is `<!-- GSD:conventions-end -->`, line 81 is blank, line 82
  is `<!-- GSD:architecture-start source:.planning/research/ARCHITECTURE.md -->`. There are 7
  `<!-- GSD:*-start` markers (project, stack, conventions, architecture, skills, workflow,
  profile). The Conventions intro says "Six conventions govern work in this repo" and its table
  has 8 `|` lines (header, separator, six rows). The graphify and gsd-graph sections at the end
  are already unmarked sections, so an unmarked section is established precedent.
- The working tree has many unrelated dirty and untracked files. Do not touch, stage or commit any
  of them.
</context>

<tasks>

<task type="auto">
  <name>Task 1: Insert the Token economy section into CLAUDE.md between Conventions and Architecture</name>
  <files>CLAUDE.md</files>
  <action>
Use the Edit tool on CLAUDE.md (never Write, and never `gsd-tools generate-claude-md`: CLAUDE.md is
hand-maintained). Anchor on the unique two-marker string `<!-- GSD:conventions-end -->`, blank line,
`<!-- GSD:architecture-start source:.planning/research/ARCHITECTURE.md -->`, and insert the new
section on that blank line so the result reads: the conventions-end marker, a blank line, the new
heading, the section body, a blank line, then the architecture-start marker. This is a pure
insertion: no existing line changes. Do NOT add rows to the Conventions table and do NOT touch the
"Six conventions" intro: that table indexes the six rules in the gamelib-conventions skill, and a
seventh row would make it false. Do NOT wrap the new section in a `<!-- GSD:...-start -->` marker:
the preamble at the top of the file counts the marked regions, and an unmarked section survives any
accidental regeneration.

Heading, exactly: `## Token economy (subagent dispatch)`.

Body, in this order, hand-wrapped at about 100 columns to match the surrounding prose, using a short
lead paragraph and a three-item `-` bullet list (no table: prettier re-aligns tables and they cost
more bytes):

1. Lead paragraph (the why, the evidence, the enforcement). One sentence of mechanism: every agent
   call re-sends its whole context, so whatever an orchestrator hands an executor, and whatever a
   test run prints, is paid for again on every later call. Then the evidence in one or two lines:
   measured 2026-12-05 from session transcripts, between early November and early December calls
   per gsd-executor rose 26 → 101 and median peak context 70k → 344k; per executor, test/build
   output averaged ~36k tokens and prior summaries plus carry-forward ~7k. Close with the
   enforcement phrase, in the Conventions table's own register: `**Enforced by:** nothing —
   discipline only.` (the literal `discipline only` must appear).

2. Bullet "**Executor dispatch context.**" Applies whenever orchestrating (execute-phase or any
   executor dispatch). Never point an executor at "all prior summaries" or every `*-SUMMARY.md` in
   the phase. Name only the specific SUMMARY.md files the plan genuinely depends on, and tell the
   executor to read their frontmatter or the one relevant section only. Cite the facts: stock
   gsd-core sends executors no prior-wave summaries when `context_window` < 500000
   (`~/.claude/gsd-core/workflows/execute-phase.md`, its `<required_reading>` block); this project
   resolves to 200000; and GSD's own rule (`references/universal-anti-patterns.md` #6) is
   frontmatter-only below 500k.

3. Bullet "**Carry-forward obligations**" between plans (give the example "plan 25 must delete X
   once Y has no caller") go into the receiving PLAN.md as a task or checklist item, written at plan
   time or by the orchestrator before dispatch, never into an improvised
   `<context_from_orchestrator>` block. State the provenance in one clause: the "all prior
   summaries" line and the `<context_from_orchestrator>` block were orchestrator improvisation,
   found in 27 and 16 executor prompts respectively (keep that mapping: 27 is the summaries line,
   16 is the block).

4. Bullet "**Test, build and lint output.**" Executors and other agents run test, build and lint
   commands with output filtered to failures plus the summary line (for example
   `2>&1 | tail -40`, `grep -E` on failure markers, or a failures-only reporter), never the full
   log. Re-run unfiltered only on the specific failing test or file, and only when the filtered
   view is not enough.

Required literals inside the section (the verify gate checks each, case-exact): `500000`, `200000`,
`execute-phase.md`, `universal-anti-patterns.md`, `<context_from_orchestrator>`, `SUMMARY.md`,
`PLAN.md`, `tail -40`, `344k`, `36k`, `discipline only`. Size: 14 to 28 lines counted from the
heading through the blank line before the architecture-start marker (a draft of the content above
measured 23). Keep it compact: CLAUDE.md is loaded on every call, so the section's own size is part
of the cost it argues against. Evidence stays aggregate numbers only: no transcript excerpts,
session IDs, prompt text or user-home paths beyond the generic `~/.claude/gsd-core/` prefix.

If `npx prettier --check CLAUDE.md` fails after the edit, run `npx prettier --write CLAUDE.md`
(scoped to this one path, never `.`; HEAD passes the check, so only the new section can move), then
re-run the verify chain.

Run the verify chain BEFORE committing. Then commit CLAUDE.md alone: `git add CLAUDE.md` and
`git commit` with subject `docs(quick-261205-fmk): token-economy rules for subagent dispatch in
CLAUDE.md`. Never `git add -A` or `git add .`, and never `gsd-tools commit` without `--files`
(it sweeps every dirty `.planning` file into the commit). Do not run `graphify update .`: no code
changed.
  </action>
  <verify>
    <automated>npx prettier --file-info CLAUDE.md | grep -Eq '"ignored":[[:space:]]*false' && npx prettier --check CLAUDE.md && grep -q '^## Token economy (subagent dispatch)$' CLAUDE.md && awk '/^## Conventions$/{c=NR} /^<!-- GSD:conventions-end -->$/{ce=NR} /^## Token economy \(subagent dispatch\)$/{t=NR} /^<!-- GSD:architecture-start/{as=NR} /^## Architecture$/{a=NR} END{exit !(c<ce && ce<t && t<as && as<a)}' CLAUDE.md && diff <(git show 608b0531c:CLAUDE.md) <(awk '/^## Token economy \(subagent dispatch\)$/{f=1} /^<!-- GSD:architecture-start/{f=0} !f' CLAUDE.md) && grep -q 'Six conventions govern' CLAUDE.md && awk '/GSD:conventions-start/,/GSD:conventions-end/{if(/^\|/)n++} END{exit n!=8}' CLAUDE.md && awk '/^<!-- GSD:[a-z]*-start/{n++} END{exit n!=7}' CLAUDE.md && awk '/^## Token economy \(subagent dispatch\)$/{f=1} /^<!-- GSD:architecture-start/{f=0} f{n++} END{exit !(n>=14 && n<=28)}' CLAUDE.md && S=$(awk '/^## Token economy \(subagent dispatch\)$/{f=1} /^<!-- GSD:architecture-start/{f=0} f' CLAUDE.md) && m=0 && for lit in '500000' '200000' 'execute-phase.md' 'universal-anti-patterns.md' '<context_from_orchestrator>' 'SUMMARY.md' 'PLAN.md' 'tail -40' '344k' '36k' 'discipline only'; do printf '%s' "$S" | grep -qF -- "$lit" || { echo "missing: $lit"; m=1; }; done && [ "$m" = 0 ] && echo ALL-GATES-PASS</automated>
    Gate baselines, measured at HEAD 608b0531c. The whole chain fails there; it was dry-run to ALL-GATES-PASS on a scratch copy holding a 23-line draft of this section, and the row-count guard was dry-run red against a copy with a seventh Conventions row added. Values are what each gate prints or exits with, in gate order:
    - prettier --file-info reports not-ignored [HEAD=present EXPECT==present @608b0531c GUARD MUTATION: adding CLAUDE.md to .prettierignore turns it red]
    - prettier --check CLAUDE.md exit status [HEAD=0 EXPECT==0 @608b0531c GUARD MUTATION: a misaligned table or unformatted list in the new section turns it red]
    - heading `^## Token economy (subagent dispatch)$` [HEAD=absent EXPECT==present @608b0531c]
    - order awk (Conventions, conventions-end, Token economy, architecture-start, Architecture) [HEAD=error:1 EXPECT==0 @608b0531c]
    - diff of 608b0531c against the file minus the new section, exit status [HEAD=0 EXPECT==0 @608b0531c GUARD MUTATION: changing any existing CLAUDE.md line, such as a seventh Conventions row, turns it red]; commit-robust, and it subsumes "Conventions region unchanged"
    - `Six conventions govern` [HEAD=present EXPECT==present @608b0531c GUARD MUTATION: rewording the intro to "Seven conventions" turns it red]
    - `|` lines inside the conventions region (header, separator, six rows) [HEAD=8 EXPECT==8 @608b0531c GUARD MUTATION: adding a seventh table row turns it red]
    - `^<!-- GSD:[a-z]*-start` markers [HEAD=7 EXPECT==7 @608b0531c GUARD MUTATION: wrapping the new section in its own GSD start marker turns it red]
    - section line count, lower bound [HEAD=0 EXPECT>=14 @608b0531c]
    - section line count, upper bound [HEAD=0 EXPECT<=28 @608b0531c GUARD MUTATION: a section longer than 28 lines turns it red]
    - required literals present in the section [HEAD=0 EXPECT==11 @608b0531c]
  </verify>
  <done>
CLAUDE.md has the `## Token economy (subagent dispatch)` section between `<!-- GSD:conventions-end -->`
and `<!-- GSD:architecture-start ... -->`, 14-28 lines, carrying the executor-dispatch rule with its
cited facts, the carry-forward rule with the 27/16 provenance, the filtered-output rule, the
one-to-two-line evidence statement and "discipline only". Every other byte of the file matches
608b0531c. The verify chain prints ALL-GATES-PASS, and a commit containing CLAUDE.md alone exists.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| CLAUDE.md to every agent | The file is injected into every session and subagent as instructions that override defaults; a wrong or oversized edit propagates to all later work |
| repo to public | GameLib is a public fork, so anything written into CLAUDE.md is published |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-fmk-01 | Information disclosure | evidence line in CLAUDE.md | low | mitigate | Aggregate counts and token sizes only; the action forbids transcript excerpts, session IDs, prompt text and user-home paths beyond the generic `~/.claude/gsd-core/` prefix |
| T-fmk-02 | Tampering | existing CLAUDE.md content (Conventions index, region markers) | low | mitigate | Pure insertion via Edit; the verify chain diffs the file minus the new section against 608b0531c, checks "Six conventions" (1), the conventions table `|` lines (8) and the marker count (7) |
| T-fmk-03 | Denial of service | per-call context cost of CLAUDE.md | low | mitigate | Section capped at 14-28 lines by the verify gate; no table, bullets only |
| T-fmk-SC | Tampering | npm/pip/cargo installs | low | accept | No package installs in this plan; `npx prettier` resolves the repo's already-installed prettier |
</threat_model>

<verification>
Run the `<automated>` chain from the checkout root before committing; it must print
ALL-GATES-PASS. After committing, `git show --stat HEAD` lists CLAUDE.md as the only file.
</verification>

<success_criteria>
- One new section in CLAUDE.md, placed between Conventions and Architecture, outside every marked region
- Both approved rules present with the cited facts, the evidence statement and "discipline only"
- The Conventions table and its "Six conventions" intro unchanged; rest of the file byte-identical to 608b0531c
- prettier --check CLAUDE.md passes; the commit touches CLAUDE.md only
</success_criteria>

<output>
Create `.planning/quick/261205-fmk-add-token-economy-rules-to-claude-md-sco/261205-fmk-SUMMARY.md` when done
</output>
