/**
 * The jest.mock ratchet (Phase 66 66-02, narrowed by 99-02). Pure count and
 * evaluate cases, plus the CLI end to end (a pure-only suite can pass while the
 * shipped command is broken).
 */
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'

import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from '../../src/backend/testUtils/fakeHomeProfile'

/* eslint-disable @typescript-eslint/no-require-imports */
const {
  census,
  countJestMock,
  evaluate,
  loadShards,
  parseArgs,
  SCAN_ROOTS
} = require('../jestMockCeiling.cjs')
/* eslint-enable @typescript-eslint/no-require-imports */

const REPO_ROOT = join(__dirname, '..', '..')
const SCRIPT = join(REPO_ROOT, 'meta', 'jestMockCeiling.cjs')

describe('countJestMock', () => {
  it('counts each call', () => {
    expect(
      countJestMock("jest.mock('x')\njest.mock('y', () => ({}))", 'x.ts')
    ).toBe(2)
  })
  it('ignores comments', () => {
    expect(countJestMock("// jest.mock('y')", 'x.ts')).toBe(0)
  })
  it('counts doMock', () => {
    expect(countJestMock("jest.doMock('z')", 'x.ts')).toBe(1)
  })
  it('counts setMock', () => {
    expect(countJestMock("jest.setMock('z', {})", 'x.ts')).toBe(1)
  })
  it('counts unstable_mockModule', () => {
    expect(
      countJestMock("jest.unstable_mockModule('z', () => ({}))", 'x.ts')
    ).toBe(1)
  })
  it('counts destructured mock calls, including renames', () => {
    expect(
      countJestMock(
        "const { mock, doMock: dm } = jest\nmock('a')\ndm('b')",
        'x.ts'
      )
    ).toBe(2)
  })
  it('does not count requireMock or createMockFromModule', () => {
    expect(
      countJestMock(
        "jest.requireMock('a')\njest.createMockFromModule('b')",
        'x.ts'
      )
    ).toBe(0)
  })
})

describe('evaluate', () => {
  it('passes on exact match', () => {
    expect(evaluate({ c: 3 }, { c: 3 })).toEqual([])
  })
  it('flags growth', () => {
    expect(evaluate({ a: 1 }, { a: 2 })).toEqual([
      expect.stringContaining('grew: a 2 > baseline 1')
    ])
  })
  it('flags a shrink without a lowered entry', () => {
    expect(evaluate({ a: 3 }, { a: 2 })).toEqual([
      expect.stringContaining('shrank: lower a to 2 in this commit')
    ])
  })
  it('flags a stale entry', () => {
    expect(evaluate({ a: 1 }, {})).toEqual([
      expect.stringContaining('stale baseline entry: a')
    ])
  })
  it('flags a zero entry', () => {
    expect(evaluate({ a: 0 }, {})).toEqual([
      expect.stringContaining('zero entry: remove a')
    ])
  })
  it('flags an unbaselined nonzero file', () => {
    expect(evaluate({}, { a: 1 })).toEqual([
      expect.stringContaining('new violation: a')
    ])
  })
})

describe('loadShards', () => {
  let dir: string
  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), 'jmc-shards-'))
  })
  afterEach(() => rmSync(dir, { recursive: true, force: true }))

  const shard = (name: string, data: unknown) =>
    writeFileSync(join(dir, name), JSON.stringify(data))

  it('loads an empty directory without failures (no file is required by name)', () => {
    expect(loadShards(dir)).toEqual({ baseline: {}, failures: [] })
  })
  it('merges disjoint shards', () => {
    shard('a.json', { jestMock: { x: 1 } })
    shard('b.json', { jestMock: { y: 2 } })
    expect(loadShards(dir)).toEqual({
      baseline: { x: 1, y: 2 },
      failures: []
    })
  })
  it('fails when a path is in two shards', () => {
    shard('a.json', { jestMock: { x: 1 } })
    shard('b.json', { jestMock: { x: 2 } })
    expect(loadShards(dir).failures).toEqual([
      expect.stringContaining('duplicate: x')
    ])
  })
  it.each(['moduleState', 'childProcess', 'sanctioned'])(
    'rejects the retired %s section',
    (key) => {
      shard('a.json', { [key]: {} })
      expect(loadShards(dir).failures).toEqual([
        `shard a.json: unknown key "${key}"`
      ])
    }
  )
  it('fails on zero values, a non-object section and bad JSON', () => {
    shard('a.json', { jestMock: { x: 0 } })
    shard('b.json', { jestMock: [] })
    writeFileSync(join(dir, 'c.json'), '{nope')
    expect(loadShards(dir).failures).toHaveLength(3)
  })
})

describe('parseArgs', () => {
  it('parses all flags', () => {
    expect(
      parseArgs([
        '--root',
        'r',
        '--baseline-dir',
        'd',
        '--shard',
        's',
        '--min-files',
        '3'
      ])
    ).toEqual({ root: 'r', baselineDir: 'd', shard: 's', minFiles: 3 })
  })
  it('throws on a missing value, an unknown flag and a bad floor', () => {
    expect(() => parseArgs(['--root'])).toThrow('needs a value')
    expect(() => parseArgs(['--shard', '--root'])).toThrow('needs a value')
    expect(() => parseArgs(['--update'])).toThrow('unknown argument')
    expect(() => parseArgs(['--min-files', 'x'])).toThrow('invalid')
  })
})

describe('jestMockCeiling CLI', () => {
  let tmp: string
  let profile: FakeHomeProfile

  const write = (rel: string, text: string) => {
    const full = join(tmp, rel)
    mkdirSync(dirname(full), { recursive: true })
    writeFileSync(full, text)
  }
  const run = (extra: string[] = []) =>
    spawnSync(
      process.execPath,
      [
        SCRIPT,
        '--root',
        tmp,
        '--baseline-dir',
        join(tmp, 'baselines'),
        '--min-files',
        '1',
        ...extra
      ],
      { env: profile.childEnv(), encoding: 'utf-8' }
    )

  const A = 'src/frontend/__tests__/a.test.tsx'
  const C = 'src/preload/__tests__/c.test.ts'

  beforeEach(() => {
    profile = createFakeHomeProfile()
    tmp = mkdtempSync(join(tmpdir(), 'jmc-cli-'))
    write(A, "jest.mock('x')\n")
    write('src/common/b.ts', 'export const b = 1\n')
    write('baselines/one.json', JSON.stringify({ jestMock: { [A]: 1 } }))
  })
  afterEach(() => {
    rmSync(tmp, { recursive: true, force: true })
    profile.dispose()
  })

  it('exits 0 when the shards match, and says how many calls in how many files', () => {
    const r = run()
    expect(r.stderr).toBe('')
    expect(r.status).toBe(0)
    expect(r.stdout).toContain('jest-mock-ceiling: PASS 1 calls in 1 files')
  })
  it('reads the three roots that stay, and nothing else', () => {
    expect(SCAN_ROOTS).toEqual(['src/frontend', 'src/preload', 'src/common'])
    write('src/common/__tests__/d.test.ts', "jest.mock('d')\n")
    write(C, "jest.mock('c')\n")
    write('src/backend/__tests__/e.test.ts', "jest.mock('e')\n")
    write('meta/__tests__/f.test.ts', "jest.mock('f')\n")
    write('src/frontend/node_modules/g.ts', "jest.mock('g')\n")
    expect(census(tmp)).toEqual({
      jestMock: {
        'src/common/__tests__/d.test.ts': 1,
        [A]: 1,
        [C]: 1
      },
      files: 4
    })
  })
  it('exits 1 with grew after a call is added', () => {
    write(A, "jest.mock('x')\njest.mock('y')\n")
    const r = run()
    expect(r.status).toBe(1)
    expect(r.stderr).toContain('grew')
  })
  it('exits 1 with new violation for an unbaselined file', () => {
    write(C, "jest.mock('z')\n")
    const r = run()
    expect(r.status).toBe(1)
    expect(r.stderr).toContain('new violation')
  })
  it('exits 1 when the floor exceeds files scanned', () => {
    const r = run(['--min-files', '50'])
    expect(r.status).toBe(1)
    expect(r.stderr).toContain('below the floor')
  })
  it('exits 1 on a zero-file root: an empty scan cannot pass (D-05)', () => {
    rmSync(join(tmp, 'src'), { recursive: true, force: true })
    const r = run()
    expect(r.status).toBe(1)
    expect(r.stderr).toContain('scanned only 0 files')
    expect(r.stderr).toContain('below the floor')
  })
  it('--shard restricts evaluation to the paths that shard lists', () => {
    write('baselines/two.json', JSON.stringify({ jestMock: { [C]: 1 } }))
    write(C, "jest.mock('z')\njest.mock('w')\n")
    expect(run(['--shard', 'one']).status).toBe(0)
    const r = run(['--shard', 'two'])
    expect(r.status).toBe(1)
    expect(r.stderr).toContain('grew')
  })
  it('--shard with an unknown name fails', () => {
    const r = run(['--shard', 'nope'])
    expect(r.status).toBe(1)
    expect(r.stderr).toContain('unknown shard')
  })
  it('a malformed --shard file is reported as a failure, not thrown', () => {
    write('baselines/bad.json', '{ nope')
    const r = run(['--shard', 'bad'])
    expect(r.status).toBe(1)
    expect(r.stderr).toContain('cannot read shard bad.json')
    expect(r.stderr).not.toContain('SyntaxError: ')
  })
  it('--update is rejected (no update flag exists)', () => {
    const r = run(['--update'])
    expect(r.status).toBe(1)
    expect(r.stderr).toContain('unknown argument')
  })
})
