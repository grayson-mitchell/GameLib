#!/usr/bin/env node
/**
 * recheck-score.cjs -- scores the Phase 98.5 re-checks (round 1: plan 98.5-26; round 2: plan 98.5-34; round 3: plan 98.5-38;
 * round 4: plan 98.5-40).
 *
 * Round 1 is the default and scores 98.5-RECHECK-UAT.md. `--round 2` scores 98.5-RECHECK2-UAT.md, the six items that still failed
 * after round 1. Round 1's `--final` described the moment before round 2 (its twelve gaps all matching its twelve items) and is
 * not run any more: once round 2 resolves a gap, round 1's item for it still reads `issue`, so round 1 `--final` would object.
 *
 * `--round 3` scores 98.5-RECHECK3-UAT.md, the two items (G-98.5-18, G-98.5-23) that still failed after round 2, plus the closing
 * inventory, with the other ten gaps required to still be `resolved`. Round 2's `--final` described the moment before round 3
 * (its six gaps matching its six items) and is not run any more, for the same reason as round 1's.
 *
 * `--round 4` scores 98.5-RECHECK4-UAT.md, the one item (G-98.5-18, a Humble refresh) that still failed after round 3, with the
 * other eleven gaps required to still be `resolved`. Round 3's `--final` described the moment before round 4 (its two gaps matching
 * its two items) and is not run any more, for the same reason as the earlier rounds'.
 *
 *   node recheck-score.cjs [--round 2|3|4]     progress report: item shape only, pending items allowed
 *   node recheck-score.cjs --items-only        the re-check file's items only: none pending, each result opens with a status
 *                                              word and holds a quoted log or `ps` line
 *   node recheck-score.cjs --final             everything: the items, the gap entries in 98.5-UAT.md (twelve in round 1; in round 2
 *                                              the six re-checked ones, with the other six required to still be `resolved`), and a
 *                                              clean git diff on ROADMAP.md and STATE.md (--final --items-only scores the items only)
 *   node recheck-score.cjs self-test           the same checks on small in-memory fixtures; exits non-zero on any wrong verdict
 *
 * Needs only node and the repo's js-yaml. It reads the round's re-check file, the `## Gaps` of 98.5-UAT.md and the plan and summary
 * files beside it; it writes nothing. Output is rule names and counts, never the contents of a result line.
 *
 * Rules:
 *   - every item of the round exists (round 1: items 1 to 13, twelve re-checks plus the closing inventory; round 2: items 1 to 7,
 *     six re-checks plus the closing inventory; round 3: items 1 to 3, two re-checks plus the closing inventory; round 4: item 1,
 *     one re-check and no inventory); each re-check item names `98.5-UAT #` and its gap id in `source:`
 *   - a result opens with pass, issue or skipped (pending allowed only without --final or --items-only); a pass or issue holds
 *     a backtick-quoted log or `ps` line, a skipped one holds a reason
 *   - each of the twelve gap ids appears exactly once as `gap_id` in the Gaps list, and no other id of the G-98.5- series
 *     carries one
 *   - a gap is `resolved` exactly when its re-check item passed (id to item table below), and `failed` otherwise; in round 2 a
 *     gap that round 2 does not re-check must still be `resolved` (round 1 settled it)
 *   - a resolved gap has `resolved_at`, a bare `*-PLAN.md` `resolved_by` that exists beside this file with a matching
 *     `*-SUMMARY.md`, and that plan's own frontmatter `gap_ids` lists the gap (gsd-core's reconcile_gaps criterion)
 *   - ROADMAP.md and STATE.md have no uncommitted change (`git diff --quiet`)
 */
'use strict';

const fs = require('fs');
const path = require('path');
const cp = require('child_process');
const yaml = require('js-yaml');

const DIR = __dirname;
const UAT_FILE = '98.5-UAT.md';

/** Round 1: every gap id of the twelve -> the re-check item that settles it. */
const GAP_TO_ITEM_R1 = {
  'G-98.5-01': 1,
  'G-98.5-06': 5,
  'G-98.5-12': 4,
  'G-98.5-13': 3,
  'G-98.5-14': 2,
  'G-98.5-17': 6,
  'G-98.5-18': 7,
  'G-98.5-20': 9,
  'G-98.5-21': 8,
  'G-98.5-22': 10,
  'G-98.5-23': 11,
  'G-98.5-24': 12,
};
/** Round 2: the six that still failed after round 1. */
const GAP_TO_ITEM_R2 = {
  'G-98.5-01': 1,
  'G-98.5-13': 2,
  'G-98.5-17': 3,
  'G-98.5-18': 4,
  'G-98.5-20': 5,
  'G-98.5-23': 6,
};

/** Round 3: the two that still failed after round 2. */
const GAP_TO_ITEM_R3 = {
  'G-98.5-18': 1,
  'G-98.5-23': 2,
};

/** Round 4: the one that still failed after round 3 (plan 98.5-40, after the retry of 98.5-39). */
const GAP_TO_ITEM_R4 = {
  'G-98.5-18': 1,
};

/** One object per round, taken by every function below. */
function makeRound(number, recheckFile, gapToItem, itemCount, settledBefore) {
  return {
    number,
    recheckFile,
    gapToItem,
    itemToGap: Object.fromEntries(Object.entries(gapToItem).map(([gap, item]) => [item, gap])),
    itemCount,
    /** the carried gap ids this round does not re-check: they must still read `resolved` */
    settledBefore,
    /** every gap id that may carry `gap_id` in the Gaps list */
    knownGaps: Object.keys(GAP_TO_ITEM_R1),
  };
}
const ROUND_1 = makeRound(1, '98.5-RECHECK-UAT.md', GAP_TO_ITEM_R1, 13, []);
const ROUND_2 = makeRound(
  2,
  '98.5-RECHECK2-UAT.md',
  GAP_TO_ITEM_R2,
  7,
  Object.keys(GAP_TO_ITEM_R1).filter((g) => !Object.hasOwn(GAP_TO_ITEM_R2, g)),
);
const ROUND_3 = makeRound(
  3,
  '98.5-RECHECK3-UAT.md',
  GAP_TO_ITEM_R3,
  3,
  Object.keys(GAP_TO_ITEM_R1).filter((g) => !Object.hasOwn(GAP_TO_ITEM_R3, g)),
);
const ROUND_4 = makeRound(
  4,
  '98.5-RECHECK4-UAT.md',
  GAP_TO_ITEM_R4,
  1,
  Object.keys(GAP_TO_ITEM_R1).filter((g) => !Object.hasOwn(GAP_TO_ITEM_R4, g)),
);
const ROUNDS = { 1: ROUND_1, 2: ROUND_2, 3: ROUND_3, 4: ROUND_4 };
const STATUS_WORDS = ['pending', 'pass', 'issue', 'skipped'];

const KEY_LINE = /^(source|sitting|steps|expected|result):\s?(.*)$/;

/** The re-check items: `### N.` at column 0, with source and the first result. */
function parseItems(text) {
  const items = new Map();
  const lines = text.split('\n');
  let current = null;
  let inResult = false;
  for (const line of lines) {
    const heading = /^### (\d+)\.\s*(.*)$/.exec(line);
    if (heading) {
      current = { n: Number(heading[1]), title: heading[2], source: '', result: null };
      items.set(current.n, current);
      inResult = false;
      continue;
    }
    if (/^##\s/.test(line)) {
      current = null;
      inResult = false;
      continue;
    }
    if (!current) continue;
    const key = KEY_LINE.exec(line);
    if (key) {
      inResult = false;
      if (key[1] === 'source' && !current.source) current.source = key[2];
      if (key[1] === 'result' && current.result === null) {
        current.result = key[2];
        inResult = true;
      }
      continue;
    }
    if (inResult && line.trim() !== '' && !/^\s*\d+\.\s/.test(line)) current.result += '\n' + line;
    else if (inResult) inResult = false;
  }
  return items;
}

function statusWord(result) {
  const m = /^\[?(pending|pass|issue|skipped|blocked)\b/.exec((result || '').trim());
  return m ? m[1] : null;
}

function checkItems(round, items, { requireDone }) {
  const errors = [];
  for (let n = 1; n <= round.itemCount; n++) {
    const item = items.get(n);
    if (!item) {
      errors.push(`item ${n}: missing`);
      continue;
    }
    if (Object.hasOwn(round.itemToGap, n)) {
      if (!item.source.includes('98.5-UAT #')) errors.push(`item ${n}: source does not name a 98.5-UAT item`);
      if (!item.source.includes(round.itemToGap[n])) errors.push(`item ${n}: source does not name ${round.itemToGap[n]}`);
    }
    if (item.result === null) {
      errors.push(`item ${n}: no result line`);
      continue;
    }
    const word = statusWord(item.result);
    if (!word || !STATUS_WORDS.includes(word)) {
      errors.push(`item ${n}: result does not open with pass, issue or skipped`);
      continue;
    }
    if (word === 'pending') {
      if (requireDone) errors.push(`item ${n}: still pending`);
      continue;
    }
    const rest = item.result.trim().slice(word.length);
    if (word === 'skipped') {
      if (rest.replace(/[\s\-:.,—]/g, '').length < 10) errors.push(`item ${n}: skipped without a reason`);
    } else if (!/`[^`\n]{4,}`/.test(item.result)) {
      errors.push(`item ${n}: ${word} without a quoted log or ps line`);
    }
  }
  return errors;
}

/** The `## Gaps` list of the UAT file as an array of entries. */
function parseGaps(uatText) {
  const start = uatText.search(/^## Gaps\s*$/m);
  if (start < 0) throw new Error('no ## Gaps section');
  const after = uatText.slice(start).split('\n').slice(1).join('\n');
  const next = after.search(/^## /m);
  const body = next < 0 ? after : after.slice(0, next);
  const parsed = yaml.load(body);
  if (!Array.isArray(parsed)) throw new Error('## Gaps does not parse as a list');
  return parsed;
}

function frontmatter(text) {
  const m = /^---\n([\s\S]*?)\n---/.exec(text);
  if (!m) return null;
  try {
    return yaml.load(m[1]);
  } catch {
    return null;
  }
}

function checkGaps(round, gaps, items, world) {
  const errors = [];
  const carried = gaps.filter((g) => g && g.gap_id !== undefined);
  for (const g of carried) {
    if (!round.knownGaps.includes(g.gap_id)) errors.push(`gap ${g.gap_id}: not one of the twelve re-checked gaps`);
  }
  for (const [gapId, itemN] of Object.entries(round.gapToItem)) {
    const found = carried.filter((g) => g.gap_id === gapId);
    if (found.length !== 1) {
      errors.push(`gap ${gapId}: appears ${found.length} times as gap_id (want 1)`);
      continue;
    }
    const gap = found[0];
    const item = items.get(itemN);
    const passed = !!item && item.result !== null && statusWord(item.result) === 'pass';
    if (passed && gap.status !== 'resolved') errors.push(`gap ${gapId}: item ${itemN} passed but status is ${gap.status}`);
    if (!passed && gap.status === 'resolved') errors.push(`gap ${gapId}: resolved but item ${itemN} did not pass`);
    if (!passed && gap.status !== 'failed' && gap.status !== 'resolved') errors.push(`gap ${gapId}: status ${gap.status} (want failed)`);
    if (gap.status !== 'resolved') continue;
    errors.push(...checkResolvedGap(gapId, gap, world));
  }
  // Gaps an earlier round settled stay settled: still `resolved`, still backed by a plan, a summary and its gap_ids.
  for (const gapId of round.settledBefore) {
    const found = carried.filter((g) => g.gap_id === gapId);
    if (found.length !== 1) {
      errors.push(`gap ${gapId}: appears ${found.length} times as gap_id (want 1)`);
      continue;
    }
    if (found[0].status !== 'resolved') {
      errors.push(`gap ${gapId}: settled by an earlier round but status is ${found[0].status}`);
      continue;
    }
    errors.push(...checkResolvedGap(gapId, found[0], world));
  }
  return errors;
}

/** gsd-core's reconcile_gaps criterion for one resolved gap. */
function checkResolvedGap(gapId, gap, world) {
  const errors = [];
  const by = gap.resolved_by;
  if (typeof by !== 'string' || !/^[A-Za-z0-9.\-]+-PLAN\.md$/.test(by)) {
    errors.push(`gap ${gapId}: resolved_by is not a bare *-PLAN.md name`);
    return errors;
  }
  if (!gap.resolved_at) errors.push(`gap ${gapId}: no resolved_at`);
  const planText = world.read(by);
  if (planText === null) {
    errors.push(`gap ${gapId}: ${by} does not exist`);
    return errors;
  }
  if (world.read(by.replace(/-PLAN\.md$/, '-SUMMARY.md')) === null) errors.push(`gap ${gapId}: ${by} has no summary`);
  const fm = frontmatter(planText);
  if (!fm || !Array.isArray(fm.gap_ids) || !fm.gap_ids.includes(gapId)) errors.push(`gap ${gapId}: ${by} gap_ids does not list it`);
  return errors;
}

function checkGit(world) {
  return world.gitClean() ? [] : ['ROADMAP.md or STATE.md has an uncommitted change'];
}

function score({ round, recheckText, uatText, world, final, itemsOnly }) {
  const items = parseItems(recheckText);
  const errors = checkItems(round, items, { requireDone: final || itemsOnly });
  if (final && !itemsOnly) {
    try {
      errors.push(...checkGaps(round, parseGaps(uatText), items, world));
    } catch (e) {
      errors.push(`gaps: ${e.message}`);
    }
    errors.push(...checkGit(world));
  }
  return errors;
}

// ---- self-test -------------------------------------------------------------------------------------------------------

function fixtureRecheck(round, results) {
  let text = '---\nstatus: testing\n---\n\n## Tests\n\n';
  for (let n = 1; n <= round.itemCount; n++) {
    const source = Object.hasOwn(round.itemToGap, n) ? `98.5-UAT #${n}; ${round.itemToGap[n]}` : '98.5 closing';
    text += `### ${n}. Item ${n}\n\nsource: ${source}\nsitting: A\nsteps:\n\n1. Do it.\n\nexpected: it works.\nresult: ${results[n] || 'pass `ps line 123`'}\n\n`;
  }
  return text + `## Summary\n\ntotal: ${round.itemCount}\n`;
}

/** The Gaps list: every one of the twelve gap ids (the rest of the file is not read), `overrides` per gap id. */
function fixtureUat(round, overrides) {
  let text = '---\nstatus: complete\n---\n\n## Summary\n\ntotal: 1\n\n## Gaps\n\n';
  for (const gapId of round.knownGaps) {
    const o = overrides[gapId] || {};
    const status = o.status || 'resolved';
    const itemN = round.gapToItem[gapId] || 1;
    text += `- truth: "gap ${gapId}"\n  status: ${status}\n  test: ${itemN}\n  gap_id: ${gapId}\n`;
    if (status === 'resolved') text += `  resolved_by: ${o.resolved_by || 'plan-A-PLAN.md'}\n  resolved_at: 2026-12-22\n`;
  }
  text += '- truth: "a todo entry"\n  status: failed\n  test: 9\n';
  return text;
}

function selfTestRound(round, cases) {
  const allIds = round.knownGaps;
  const plans = {
    'plan-A-PLAN.md': `---\ngap_ids: [${allIds.join(', ')}]\n---\n`,
    'plan-A-SUMMARY.md': '---\n---\n',
    'plan-B-PLAN.md': '---\ngap_ids: [G-98.5-99]\n---\n',
    'plan-B-SUMMARY.md': '---\n---\n',
  };
  const world = (clean = true) => ({ read: (name) => (Object.hasOwn(plans, name) ? plans[name] : null), gitClean: () => clean });
  let failures = 0;
  for (const c of cases) {
    const errors = score({
      round,
      recheckText: c.recheck,
      uatText: c.uat,
      world: world(c.clean !== false),
      final: true,
      itemsOnly: false,
    });
    const ok = c.want === 0 ? errors.length === 0 : errors.some((e) => e.includes(c.want));
    console.log(`${ok ? 'pass' : 'FAIL'}: round ${round.number}: ${c.name}${ok ? '' : ` (wanted ${JSON.stringify(c.want)}, got ${JSON.stringify(errors)})`}`);
    if (!ok) failures++;
  }
  // The items-only mode must ignore the gap list.
  const itemsOnly = score({
    round,
    recheckText: fixtureRecheck(round, {}),
    uatText: '',
    world: world(),
    final: true,
    itemsOnly: true,
  });
  const itemsOnlyOk = itemsOnly.length === 0;
  console.log(`${itemsOnlyOk ? 'pass' : 'FAIL'}: round ${round.number}: --items-only scores the items alone`);
  if (!itemsOnlyOk) failures++;
  return { failures, count: cases.length + 1 };
}

function selfTest() {
  const r1 = ROUND_1;
  const r2 = ROUND_2;
  const round1Cases = [
    { name: 'all passing', recheck: fixtureRecheck(r1, {}), uat: fixtureUat(r1, {}), want: 0 },
    { name: 'a pending item', recheck: fixtureRecheck(r1, { 4: 'pending' }), uat: fixtureUat(r1, {}), want: 'still pending' },
    {
      name: 'resolved gap with a failing item',
      recheck: fixtureRecheck(r1, { 3: 'issue `ps line 9`' }),
      uat: fixtureUat(r1, {}),
      want: 'did not pass',
    },
    {
      name: 'resolved gap naming a plan that lacks the id',
      recheck: fixtureRecheck(r1, {}),
      uat: fixtureUat(r1, { 'G-98.5-01': { resolved_by: 'plan-B-PLAN.md' } }),
      want: 'does not list it',
    },
    {
      name: 'a passing item whose gap stayed failed',
      recheck: fixtureRecheck(r1, {}),
      uat: fixtureUat(r1, { 'G-98.5-17': { status: 'failed' } }),
      want: 'item 6 passed but status is failed',
    },
    {
      name: 'a failed item with a failed gap',
      recheck: fixtureRecheck(r1, { 6: 'issue `Humble sync: library fetch threw`' }),
      uat: fixtureUat(r1, { 'G-98.5-17': { status: 'failed' } }),
      want: 0,
    },
    {
      name: 'a pass without a quoted line',
      recheck: fixtureRecheck(r1, { 2: 'pass it worked' }),
      uat: fixtureUat(r1, {}),
      want: 'without a quoted log or ps line',
    },
    {
      name: 'a result that opens with prose',
      recheck: fixtureRecheck(r1, { 2: 'it passed `x line`' }),
      uat: fixtureUat(r1, {}),
      want: 'does not open with',
    },
    {
      name: 'a missing resolved_by plan',
      recheck: fixtureRecheck(r1, {}),
      uat: fixtureUat(r1, { 'G-98.5-20': { resolved_by: 'nope-PLAN.md' } }),
      want: 'does not exist',
    },
    { name: 'ROADMAP or STATE changed', recheck: fixtureRecheck(r1, {}), uat: fixtureUat(r1, {}), want: 'uncommitted change', clean: false },
  ];
  const round2Cases = [
    { name: 'all passing', recheck: fixtureRecheck(r2, {}), uat: fixtureUat(r2, {}), want: 0 },
    {
      name: 'a failed item with its gap still failed',
      recheck: fixtureRecheck(r2, { 3: 'issue `Humble library action 500`' }),
      uat: fixtureUat(r2, { 'G-98.5-17': { status: 'failed' } }),
      want: 0,
    },
    {
      name: 'a gap resolved while its item failed',
      recheck: fixtureRecheck(r2, { 5: 'issue `Could not get game info`' }),
      uat: fixtureUat(r2, {}),
      want: 'gap G-98.5-20: resolved but item 5 did not pass',
    },
    {
      name: 'a passing item whose gap stayed failed',
      recheck: fixtureRecheck(r2, {}),
      uat: fixtureUat(r2, { 'G-98.5-23': { status: 'failed' } }),
      want: 'item 6 passed but status is failed',
    },
    {
      name: 'one of the six older gaps no longer resolved',
      recheck: fixtureRecheck(r2, {}),
      uat: fixtureUat(r2, { 'G-98.5-12': { status: 'failed' } }),
      want: 'gap G-98.5-12: settled by an earlier round but status is failed',
    },
    {
      name: 'one of the six older gaps resolved by a plan that lacks it',
      recheck: fixtureRecheck(r2, {}),
      uat: fixtureUat(r2, { 'G-98.5-24': { resolved_by: 'plan-B-PLAN.md' } }),
      want: 'gap G-98.5-24: plan-B-PLAN.md gap_ids does not list it',
    },
    { name: 'the closing item still pending', recheck: fixtureRecheck(r2, { 7: 'pending' }), uat: fixtureUat(r2, {}), want: 'item 7: still pending' },
    { name: 'ROADMAP or STATE changed', recheck: fixtureRecheck(r2, {}), uat: fixtureUat(r2, {}), want: 'uncommitted change', clean: false },
  ];
  const r3 = ROUND_3;
  const round3Cases = [
    { name: 'all passing', recheck: fixtureRecheck(r3, {}), uat: fixtureUat(r3, {}), want: 0 },
    {
      name: 'an item that failed with its gap still failed',
      recheck: fixtureRecheck(r3, { 1: 'issue `link handler is the parked build`' }),
      uat: fixtureUat(r3, { 'G-98.5-18': { status: 'failed' } }),
      want: 0,
    },
    {
      name: 'a gap resolved while its item failed',
      recheck: fixtureRecheck(r3, { 2: 'issue `launch 3 lost`' }),
      uat: fixtureUat(r3, {}),
      want: 'gap G-98.5-23: resolved but item 2 did not pass',
    },
    {
      name: 'a gap left failed while its item passed',
      recheck: fixtureRecheck(r3, {}),
      uat: fixtureUat(r3, { 'G-98.5-18': { status: 'failed' } }),
      want: 'item 1 passed but status is failed',
    },
    {
      name: 'one of the ten settled gaps no longer resolved',
      recheck: fixtureRecheck(r3, {}),
      uat: fixtureUat(r3, { 'G-98.5-20': { status: 'failed' } }),
      want: 'gap G-98.5-20: settled by an earlier round but status is failed',
    },
    { name: 'the closing item still pending', recheck: fixtureRecheck(r3, { 3: 'pending' }), uat: fixtureUat(r3, {}), want: 'item 3: still pending' },
  ];
  const r4 = ROUND_4;
  const round4Cases = [
    { name: 'all passing', recheck: fixtureRecheck(r4, {}), uat: fixtureUat(r4, {}), want: 0 },
    {
      name: 'the item failed with its gap still failed',
      recheck: fixtureRecheck(r4, { 1: 'issue `humble: Humble library: page 8 failed: action failed: timeout`' }),
      uat: fixtureUat(r4, { 'G-98.5-18': { status: 'failed' } }),
      want: 0,
    },
    {
      name: 'the gap resolved while its item failed',
      recheck: fixtureRecheck(r4, { 1: 'issue `Couldn\'t refresh`' }),
      uat: fixtureUat(r4, {}),
      want: 'gap G-98.5-18: resolved but item 1 did not pass',
    },
    {
      name: 'the gap left failed while its item passed',
      recheck: fixtureRecheck(r4, {}),
      uat: fixtureUat(r4, { 'G-98.5-18': { status: 'failed' } }),
      want: 'item 1 passed but status is failed',
    },
    {
      name: 'one of the eleven settled gaps no longer resolved',
      recheck: fixtureRecheck(r4, {}),
      uat: fixtureUat(r4, { 'G-98.5-23': { status: 'failed' } }),
      want: 'gap G-98.5-23: settled by an earlier round but status is failed',
    },
    {
      name: 'the gap resolved by a plan that lacks it',
      recheck: fixtureRecheck(r4, {}),
      uat: fixtureUat(r4, { 'G-98.5-18': { resolved_by: 'plan-B-PLAN.md' } }),
      want: 'gap G-98.5-18: plan-B-PLAN.md gap_ids does not list it',
    },
    { name: 'the item still pending', recheck: fixtureRecheck(r4, { 1: 'pending' }), uat: fixtureUat(r4, {}), want: 'item 1: still pending' },
    { name: 'ROADMAP or STATE changed', recheck: fixtureRecheck(r4, {}), uat: fixtureUat(r4, {}), want: 'uncommitted change', clean: false },
  ];
  const a = selfTestRound(r1, round1Cases);
  const b = selfTestRound(r2, round2Cases);
  const c = selfTestRound(r3, round3Cases);
  const d = selfTestRound(r4, round4Cases);
  const failures = a.failures + b.failures + c.failures + d.failures;
  console.log(
    failures === 0 ? `self-test: ${a.count + b.count + c.count + d.count} cases ok` : `self-test: ${failures} wrong verdict(s)`,
  );
  return failures === 0 ? 0 : 1;
}

// ---- main ------------------------------------------------------------------------------------------------------------

function realWorld() {
  const root = cp.execFileSync('git', ['rev-parse', '--show-toplevel'], { cwd: DIR, encoding: 'utf8' }).trim();
  return {
    read: (name) => {
      if (name.includes('/') || name.includes('..')) return null;
      const file = path.join(DIR, name);
      return fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : null;
    },
    gitClean: () => {
      const r = cp.spawnSync('git', ['diff', '--quiet', '--', '.planning/ROADMAP.md', '.planning/STATE.md'], { cwd: root });
      return r.status === 0;
    },
  };
}

function roundFromArgs(argv) {
  const at = argv.indexOf('--round');
  if (at < 0) return ROUND_1;
  const round = ROUNDS[argv[at + 1]];
  if (!round) throw new Error(`--round wants 1, 2, 3 or 4, got ${JSON.stringify(argv[at + 1])}`);
  return round;
}

function main(argv) {
  if (argv.includes('self-test')) return selfTest();
  const round = roundFromArgs(argv);
  const final = argv.includes('--final');
  const itemsOnly = argv.includes('--items-only');
  const recheckText = fs.readFileSync(path.join(DIR, round.recheckFile), 'utf8');
  const uatText = fs.readFileSync(path.join(DIR, UAT_FILE), 'utf8');
  const errors = score({ round, recheckText, uatText, world: realWorld(), final, itemsOnly });
  const items = parseItems(recheckText);
  const counts = {};
  for (const item of items.values()) {
    const word = statusWord(item.result) || 'none';
    counts[word] = (counts[word] || 0) + 1;
  }
  console.log(`recheck items: ${JSON.stringify(counts)}`);
  if (errors.length === 0) {
    console.log('recheck-score: ok');
    return 0;
  }
  for (const e of errors) console.log(`recheck-score: ${e}`);
  console.log(`recheck-score: ${errors.length} problem(s)`);
  return 1;
}

process.exit(main(process.argv.slice(2)));
