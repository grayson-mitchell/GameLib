#!/usr/bin/env node
/**
 * recheck-score.cjs -- scores the Phase 98.5 re-check (plan 98.5-26).
 *
 *   node recheck-score.cjs                     progress report: item shape only, pending items allowed
 *   node recheck-score.cjs --items-only        the re-check file's items only: none pending, each result opens with a status
 *                                              word and holds a quoted log or `ps` line
 *   node recheck-score.cjs --final             everything: the items, the twelve gap entries in 98.5-UAT.md, and a clean git
 *                                              diff on ROADMAP.md and STATE.md (--final --items-only scores the items only)
 *   node recheck-score.cjs self-test           the same checks on small in-memory fixtures; exits non-zero on any wrong verdict
 *
 * Needs only node and the repo's js-yaml. It reads 98.5-RECHECK-UAT.md, the `## Gaps` of 98.5-UAT.md and the plan and summary
 * files beside it; it writes nothing. Output is rule names and counts, never the contents of a result line.
 *
 * Rules:
 *   - items 1 to 13 exist (twelve re-checks plus the closing inventory); items 1 to 12 name `98.5-UAT #` and their gap id in
 *     `source:`
 *   - a result opens with pass, issue or skipped (pending allowed only without --final or --items-only); a pass or issue holds
 *     a backtick-quoted log or `ps` line, a skipped one holds a reason
 *   - each of the twelve gap ids appears exactly once as `gap_id` in the Gaps list, and no other id of the G-98.5- series
 *     carries one
 *   - a gap is `resolved` exactly when its re-check item passed (id to item table below), and `failed` otherwise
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
const RECHECK_FILE = '98.5-RECHECK-UAT.md';
const UAT_FILE = '98.5-UAT.md';

/** gap id -> the re-check item that settles it */
const GAP_TO_ITEM = {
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
const ITEM_TO_GAP = Object.fromEntries(Object.entries(GAP_TO_ITEM).map(([gap, item]) => [item, gap]));
const ITEM_COUNT = 13;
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

function checkItems(items, { requireDone }) {
  const errors = [];
  for (let n = 1; n <= ITEM_COUNT; n++) {
    const item = items.get(n);
    if (!item) {
      errors.push(`item ${n}: missing`);
      continue;
    }
    if (n <= 12) {
      if (!item.source.includes('98.5-UAT #')) errors.push(`item ${n}: source does not name a 98.5-UAT item`);
      if (!item.source.includes(ITEM_TO_GAP[n])) errors.push(`item ${n}: source does not name ${ITEM_TO_GAP[n]}`);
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

function checkGaps(gaps, items, world) {
  const errors = [];
  const carried = gaps.filter((g) => g && g.gap_id !== undefined);
  for (const g of carried) {
    if (!Object.hasOwn(GAP_TO_ITEM, g.gap_id)) errors.push(`gap ${g.gap_id}: not one of the twelve re-checked gaps`);
  }
  for (const [gapId, itemN] of Object.entries(GAP_TO_ITEM)) {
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
    const by = gap.resolved_by;
    if (typeof by !== 'string' || !/^[A-Za-z0-9.\-]+-PLAN\.md$/.test(by)) {
      errors.push(`gap ${gapId}: resolved_by is not a bare *-PLAN.md name`);
      continue;
    }
    if (!gap.resolved_at) errors.push(`gap ${gapId}: no resolved_at`);
    const planText = world.read(by);
    if (planText === null) {
      errors.push(`gap ${gapId}: ${by} does not exist`);
      continue;
    }
    if (world.read(by.replace(/-PLAN\.md$/, '-SUMMARY.md')) === null) errors.push(`gap ${gapId}: ${by} has no summary`);
    const fm = frontmatter(planText);
    if (!fm || !Array.isArray(fm.gap_ids) || !fm.gap_ids.includes(gapId)) errors.push(`gap ${gapId}: ${by} gap_ids does not list it`);
  }
  return errors;
}

function checkGit(world) {
  return world.gitClean() ? [] : ['ROADMAP.md or STATE.md has an uncommitted change'];
}

function score({ recheckText, uatText, world, final, itemsOnly }) {
  const items = parseItems(recheckText);
  const errors = checkItems(items, { requireDone: final || itemsOnly });
  if (final && !itemsOnly) {
    try {
      errors.push(...checkGaps(parseGaps(uatText), items, world));
    } catch (e) {
      errors.push(`gaps: ${e.message}`);
    }
    errors.push(...checkGit(world));
  }
  return errors;
}

// ---- self-test -------------------------------------------------------------------------------------------------------

function fixtureRecheck(results) {
  let text = '---\nstatus: testing\n---\n\n## Tests\n\n';
  for (let n = 1; n <= ITEM_COUNT; n++) {
    const source = n <= 12 ? `98.5-UAT #${n}; ${ITEM_TO_GAP[n]}` : '98.5 closing';
    text += `### ${n}. Item ${n}\n\nsource: ${source}\nsitting: A\nsteps:\n\n1. Do it.\n\nexpected: it works.\nresult: ${results[n] || 'pass `ps line 123`'}\n\n`;
  }
  return text + '## Summary\n\ntotal: 13\n';
}

function fixtureUat(overrides) {
  let text = '---\nstatus: complete\n---\n\n## Summary\n\ntotal: 1\n\n## Gaps\n\n';
  for (const [gapId, itemN] of Object.entries(GAP_TO_ITEM)) {
    const o = overrides[gapId] || {};
    const status = o.status || 'resolved';
    text += `- truth: "gap ${gapId}"\n  status: ${status}\n  test: ${itemN}\n  gap_id: ${gapId}\n`;
    if (status === 'resolved') text += `  resolved_by: ${o.resolved_by || 'plan-A-PLAN.md'}\n  resolved_at: 2026-12-22\n`;
  }
  text += '- truth: "a todo entry"\n  status: failed\n  test: 9\n';
  return text;
}

function selfTest() {
  const allIds = Object.keys(GAP_TO_ITEM);
  const plans = {
    'plan-A-PLAN.md': `---\ngap_ids: [${allIds.join(', ')}]\n---\n`,
    'plan-A-SUMMARY.md': '---\n---\n',
    'plan-B-PLAN.md': '---\ngap_ids: [G-98.5-99]\n---\n',
    'plan-B-SUMMARY.md': '---\n---\n',
  };
  const world = (clean = true) => ({ read: (name) => (Object.hasOwn(plans, name) ? plans[name] : null), gitClean: () => clean });
  const cases = [
    { name: 'all passing', recheck: fixtureRecheck({}), uat: fixtureUat({}), want: 0 },
    { name: 'a pending item', recheck: fixtureRecheck({ 4: 'pending' }), uat: fixtureUat({}), want: 'still pending' },
    {
      name: 'resolved gap with a failing item',
      recheck: fixtureRecheck({ 3: 'issue `ps line 9`' }),
      uat: fixtureUat({}),
      want: 'did not pass',
    },
    {
      name: 'resolved gap naming a plan that lacks the id',
      recheck: fixtureRecheck({}),
      uat: fixtureUat({ 'G-98.5-01': { resolved_by: 'plan-B-PLAN.md' } }),
      want: 'does not list it',
    },
    {
      name: 'a passing item whose gap stayed failed',
      recheck: fixtureRecheck({}),
      uat: fixtureUat({ 'G-98.5-17': { status: 'failed' } }),
      want: 'item 6 passed but status is failed',
    },
    {
      name: 'a failed item with a failed gap',
      recheck: fixtureRecheck({ 6: 'issue `Humble sync: library fetch threw`' }),
      uat: fixtureUat({ 'G-98.5-17': { status: 'failed' } }),
      want: 0,
    },
    {
      name: 'a pass without a quoted line',
      recheck: fixtureRecheck({ 2: 'pass it worked' }),
      uat: fixtureUat({}),
      want: 'without a quoted log or ps line',
    },
    {
      name: 'a result that opens with prose',
      recheck: fixtureRecheck({ 2: 'it passed `x line`' }),
      uat: fixtureUat({}),
      want: 'does not open with',
    },
    {
      name: 'a missing resolved_by plan',
      recheck: fixtureRecheck({}),
      uat: fixtureUat({ 'G-98.5-20': { resolved_by: 'nope-PLAN.md' } }),
      want: 'does not exist',
    },
    { name: 'ROADMAP or STATE changed', recheck: fixtureRecheck({}), uat: fixtureUat({}), want: 'uncommitted change', clean: false },
  ];
  let failures = 0;
  for (const c of cases) {
    const errors = score({ recheckText: c.recheck, uatText: c.uat, world: world(c.clean !== false), final: true, itemsOnly: false });
    const ok = c.want === 0 ? errors.length === 0 : errors.some((e) => e.includes(c.want));
    console.log(`${ok ? 'pass' : 'FAIL'}: ${c.name}${ok ? '' : ` (wanted ${JSON.stringify(c.want)}, got ${JSON.stringify(errors)})`}`);
    if (!ok) failures++;
  }
  // The items-only mode must ignore the gap list.
  const itemsOnly = score({ recheckText: fixtureRecheck({}), uatText: '', world: world(), final: true, itemsOnly: true });
  const itemsOnlyOk = itemsOnly.length === 0;
  console.log(`${itemsOnlyOk ? 'pass' : 'FAIL'}: --items-only scores the items alone`);
  if (!itemsOnlyOk) failures++;
  console.log(failures === 0 ? `self-test: ${cases.length + 1} cases ok` : `self-test: ${failures} wrong verdict(s)`);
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

function main(argv) {
  if (argv.includes('self-test')) return selfTest();
  const final = argv.includes('--final');
  const itemsOnly = argv.includes('--items-only');
  const recheckText = fs.readFileSync(path.join(DIR, RECHECK_FILE), 'utf8');
  const uatText = fs.readFileSync(path.join(DIR, UAT_FILE), 'utf8');
  const errors = score({ recheckText, uatText, world: realWorld(), final, itemsOnly });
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
