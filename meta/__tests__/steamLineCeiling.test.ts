/**
 * Phase 65 (65-01, D-01/D-02/D-13). Pure `countLines` / `collectFiles` /
 * `evaluate` cases plus the CLI end-to-end (a pure-only suite can pass while
 * the shipped command is broken).
 */
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { createFakeHomeProfile } from '../../src/backend/testUtils/fakeHomeProfile'

/* eslint-disable @typescript-eslint/no-require-imports */
const {
  countLines,
  collectFiles,
  evaluate,
  parseArgs,
  staleExemptions,
  GENERATED_EXEMPT
} = require('../steamLineCeiling.cjs')
/* eslint-enable @typescript-eslint/no-require-imports */

const REPO_ROOT = join(__dirname, '..', '..')
const SCRIPT = join(REPO_ROOT, 'meta', 'steamLineCeiling.cjs')

describe('steamLineCeiling countLines', () => {
  it('uses wc -l semantics', () => {
    expect(countLines('x\ny\n')).toBe(2)
    expect(countLines('x\ny')).toBe(2)
    expect(countLines('')).toBe(0)
  })
})

describe('steamLineCeiling evaluate', () => {
  it('flags a new file over the ceiling', () => {
    expect(evaluate({}, { a: 1001 })).toEqual([
      expect.stringContaining('over ceiling: a has 1001 lines (max 1000)')
    ])
  })
  it('flags growth', () => {
    expect(evaluate({ a: 1200 }, { a: 1300 })).toEqual([
      expect.stringContaining('grew: a 1300 > baseline 1200')
    ])
  })
  it('flags a shrink without a lowered entry', () => {
    expect(evaluate({ a: 1200 }, { a: 1100 })).toEqual([
      expect.stringContaining('lower a to 1100 in this commit')
    ])
  })
  it('flags an entry at or under the ceiling', () => {
    expect(evaluate({ a: 1200 }, { a: 900 })).toEqual([
      expect.stringContaining('remove a from the baseline in this commit')
    ])
    expect(evaluate({ a: 1200 }, { a: 1000 })).toEqual([
      expect.stringContaining('remove a from the baseline in this commit')
    ])
  })
  it('rejects an at/under-ceiling entry and still holds the file to the ceiling', () => {
    expect(evaluate({ a: 1000 }, { a: 1001 })).toEqual([
      expect.stringContaining('over ceiling: a has 1001 lines (max 1000)'),
      expect.stringContaining('remove a from the baseline in this commit')
    ])
    expect(evaluate({ a: 500 }, { a: 5000 })).toEqual([
      expect.stringContaining('over ceiling: a has 5000 lines (max 1000)'),
      expect.stringContaining('remove a from the baseline in this commit')
    ])
    expect(evaluate({ a: 1000 }, { a: 1000 })).toEqual([
      expect.stringContaining('remove a from the baseline in this commit')
    ])
  })
  it('flags an entry naming a missing file', () => {
    expect(evaluate({ a: 1200 }, {})).toEqual([
      expect.stringContaining('stale baseline entry: a')
    ])
  })
  it('passes on equality and under-ceiling files', () => {
    expect(evaluate({ a: 1200 }, { a: 1200, b: 999 })).toEqual([])
  })
})

function seed(files: Record<string, string>): string {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-linecap-'))
  for (const [rel, text] of Object.entries(files)) {
    const full = join(root, rel)
    mkdirSync(join(full, '..'), { recursive: true })
    writeFileSync(full, text)
  }
  return root
}

describe('steamLineCeiling collectFiles', () => {
  it('excludes tests, mocks, exempted files and non-code extensions', () => {
    const root = seed({
      'a.ts': 'x\n',
      'sub/b.cjs': 'x\n',
      '__tests__/c.ts': 'x\n',
      '__mocks__/d.ts': 'x\n',
      'e.test.ts': 'x\n',
      'f.spec.ts': 'x\n',
      'gen/g.generated.ts': 'x\n',
      'h.json': '{}\n'
    })
    try {
      expect(
        collectFiles(root, root, new Set(['gen/g.generated.ts'])).sort()
      ).toEqual(['a.ts', 'sub/b.cjs'])
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })
  it('does not exempt a file just because it is named *.generated.*', () => {
    const root = seed({ 'a.ts': 'x\n', 'renamed.generated.ts': 'x\n' })
    try {
      expect(collectFiles(root, root).sort()).toEqual([
        'a.ts',
        'renamed.generated.ts'
      ])
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })
})

describe('steamLineCeiling staleExemptions', () => {
  it('passes when every exempted path exists', () => {
    const root = seed({ 'gen/g.generated.ts': 'x\n' })
    try {
      expect(staleExemptions(root, new Set(['gen/g.generated.ts']))).toEqual([])
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })
  it('flags an exempted path that no longer exists', () => {
    const root = seed({ 'a.ts': 'x\n' })
    try {
      expect(staleExemptions(root, new Set(['gone.generated.ts']))).toEqual([
        expect.stringContaining('stale generated exemption: gone.generated.ts')
      ])
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })
  it('the shipped exemption list matches the real tree', () => {
    const steamRoot = join(
      REPO_ROOT,
      'src',
      'backend',
      'storeManagers',
      'steam'
    )
    expect(staleExemptions(steamRoot, GENERATED_EXEMPT)).toEqual([])
  })
})

describe('steamLineCeiling parseArgs', () => {
  it('defaults the floor and accepts valid flags', () => {
    expect(parseArgs([])).toEqual({
      root: undefined,
      baseline: undefined,
      // 98.3-14 (2026-12-21): 57 -> 53, with `DEFAULT_MIN_FILES` in `steamLineCeiling.cjs`.
      // 98.3-16 (2026-12-21): 53 -> 48, with `DEFAULT_MIN_FILES` in `steamLineCeiling.cjs`.
      // 98.4-08 (2026-12-21): 48 -> 35, with `DEFAULT_MIN_FILES` in `steamLineCeiling.cjs` (the TS Steam router and its helpers are deleted).
      // 98.5-11 (2026-12-22): 35 -> 1, with `DEFAULT_MIN_FILES` in `steamLineCeiling.cjs` (the sidecar backend is deleted).
      minFiles: 1
    })
    expect(
      parseArgs(['--root', 'r', '--baseline', 'b.json', '--min-files', '3'])
    ).toEqual({ root: 'r', baseline: 'b.json', minFiles: 3 })
  })
  it.each([['x'], ['0'], ['-1'], ['1.5'], ['NaN']])(
    'rejects --min-files %s',
    (v) => {
      expect(parseArgs(['--min-files', v])).toEqual({
        error: expect.stringContaining('invalid --min-files')
      })
    }
  )
  it.each([
    [['--root']],
    [['--baseline']],
    [['--min-files']],
    [['--root', '--baseline', 'b.json']]
  ])('rejects a flag with no value: %j', (argv) => {
    expect(parseArgs(argv)).toEqual({
      error: expect.stringContaining('needs a value')
    })
  })
})

describe('steamLineCeiling CLI', () => {
  function run(args: string[]) {
    const profile = createFakeHomeProfile({ prefix: 'gamelib-linecap-' })
    try {
      return spawnSync(process.execPath, [SCRIPT, ...args], {
        cwd: REPO_ROOT,
        env: profile.childEnv(process.env),
        encoding: 'utf8'
      })
    } finally {
      profile.dispose()
    }
  }

  it('exits 0 on the real repo', () => {
    const r = run([])
    expect(r.status).toBe(0)
    expect(r.stdout).toMatch(/PASS/)
  })

  it('exits non-zero when fewer files than the floor are scanned', () => {
    const root = seed({ 'a.ts': 'x\n' })
    const baseline = join(root, 'baseline.json')
    writeFileSync(baseline, '{}')
    try {
      const r = run([
        '--root',
        root,
        '--baseline',
        baseline,
        '--min-files',
        '2'
      ])
      expect(r.status).toBe(1)
      expect(r.stderr).toMatch(/floor/)
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })

  it('exits non-zero on an empty root: zero files scanned cannot pass (D-05)', () => {
    const root = seed({})
    const baseline = join(root, 'baseline.json')
    writeFileSync(baseline, '{}')
    try {
      const r = run(['--root', root, '--baseline', baseline])
      expect(r.status).toBe(1)
      expect(r.stderr).toMatch(/floor/)
      expect(r.stderr).toMatch(/\b0\b/)
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })

  it('exits non-zero on an over-ceiling file and zero once allowlisted', () => {
    const big = 'x\n'.repeat(1001)
    const root = seed({ 'big.ts': big })
    const baseline = join(root, 'baseline.json')
    try {
      writeFileSync(baseline, '{}')
      expect(
        run(['--root', root, '--baseline', baseline, '--min-files', '1']).status
      ).toBe(1)
      writeFileSync(baseline, JSON.stringify({ 'big.ts': 1001 }))
      expect(
        run(['--root', root, '--baseline', baseline, '--min-files', '1']).status
      ).toBe(0)
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })

  it('exits non-zero on a non-numeric --min-files', () => {
    const r = run(['--min-files', 'x'])
    expect(r.status).toBe(1)
    expect(r.stderr).toMatch(/invalid --min-files/)
  })

  it('exits non-zero when the baseline cannot be read', () => {
    const r = run(['--baseline', '/nonexistent/baseline.json'])
    expect(r.status).toBe(1)
  })
})
