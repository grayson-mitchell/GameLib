/**
 * Phase 54 source gate (ROADMAP SC3 / SC6): the Steam authenticated-session
 * policy, enforced structurally.
 *
 * What it proves: no steam-user logon (authenticated or anonymous) or construction exists any
 * more (79-39), no file calls a lease entry point, `.relog(` is gone, and `allowLogon: true` appears in no TS file
 * (the one redist grant is Rust's).
 *
 * What it does NOT prove: that the Friends list stays signed in -- only the Mac UAT can.
 *
 * Every match runs on COMMENT-STRIPPED source. Known limitation: a trailing
 * `//` comment on a code line is not stripped (see stripSourceComments).
 *
 * Scans `src/` only, excluding `__tests__` directories and `*.test.*` files
 * (tests legitimately mock `logOn`/`relog`). Modelled on
 * fakeHomeIsolation.test.ts.
 */
import { readFileSync, readdirSync } from 'node:fs'
import { join, relative, sep } from 'node:path'

import { stripSourceComments } from '../../src/common/testUtils/stripSourceComments'

const REPO_ROOT = join(__dirname, '..', '..')
const SCAN_ROOTS = ['src']
const PRUNED_DIRS = new Set([
  'node_modules',
  'build',
  'dist',
  '.git',
  'coverage',
  '__tests__'
])
const SCANNED_EXT = /\.(ts|tsx|cjs|js)$/
const TEST_FILE = /\.test\.(ts|tsx|js)$/

/**
 * Anti-vacuity floor. Measured 2026-10-27: 839 files under `src/` with the
 * prunes above. Set near half so a rename, bad prune or broken walk turns the
 * gate RED instead of passing by scanning nothing.
 */
const MIN_FILES_SCANNED = 420

// 98.5-11 (2026-12-22): the sidecar backend is deleted, so the per-module rules (the game*.ts discovery walk, the
// launch-path rule G and the acquireAuthenticated allow-list) went with their files. The rules below say "nowhere in src".
// Two live files, one per side of the tree, prove the walk reached it.
const MUST_SCAN = ['src/common/types.ts', 'src/frontend/helpers/index.ts']

function toRepoRel(abs: string): string {
  return relative(REPO_ROOT, abs).split(sep).join('/')
}

function walk(dir: string, out: string[]): void {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (PRUNED_DIRS.has(entry.name)) continue
    const full = join(dir, entry.name)
    if (entry.isDirectory()) {
      walk(full, out)
    } else if (SCANNED_EXT.test(entry.name) && !TEST_FILE.test(entry.name)) {
      out.push(full)
    }
  }
}

const found: string[] = []
for (const root of SCAN_ROOTS) walk(join(REPO_ROOT, root), found)
const scannedRelPaths = found.map(toRepoRel)

const stripped = new Map<string, string>()
for (const abs of found) {
  stripped.set(toRepoRel(abs), stripSourceComments(readFileSync(abs, 'utf8')))
}

function countIn(rel: string, re: RegExp): number {
  const src = stripped.get(rel) ?? ''
  const flags = re.flags.includes('g') ? re.flags : re.flags + 'g'
  return (src.match(new RegExp(re.source, flags)) ?? []).length
}

/** Files (other than none) where `re` matches, with counts. */
function filesMatching(re: RegExp): Map<string, number> {
  const out = new Map<string, number>()
  for (const rel of scannedRelPaths) {
    const n = countIn(rel, re)
    if (n > 0) out.set(rel, n)
  }
  return out
}

describe('Steam authenticated-session policy (Phase 54 ROADMAP SC3)', () => {
  it('floor: scans at least MIN_FILES_SCANNED files', () => {
    expect(scannedRelPaths.length).toBeGreaterThanOrEqual(MIN_FILES_SCANNED)
  })

  it('must-scan: the walk reached the backend and the frontend', () => {
    const missing = MUST_SCAN.filter((f) => !scannedRelPaths.includes(f))
    expect(missing).toEqual([])
  })

  it('Rule A: no authenticated steam-user logOn({ refreshToken }) exists (the Rust CM session is the only path, 79-39)', () => {
    const re = /logOn\(\s*\{[^}]*refreshToken/
    expect([...filesMatching(re).keys()]).toEqual([])
  })

  it('Rule B: no anonymous steam-user logOn exists (the Rust anon actor is the only path, 79-39)', () => {
    const re = /logOn\(\s*\{\s*anonymous\s*:\s*true/
    expect([...filesMatching(re).keys()]).toEqual([])
  })

  it('Rule C: .relog( appears nowhere', () => {
    expect([...filesMatching(/\.relog\(/).keys()]).toEqual([])
  })

  it('Rule D: ensureConnected( appears nowhere (the shim has no connect: Rust opens the session inside an acquire, 90-17)', () => {
    expect([...filesMatching(/\bensureConnected\(/).keys()]).toEqual([])
  })

  it('Rule E: acquireAuthenticated( appears nowhere (its allow-list emptied at 98.3-14)', () => {
    expect([...filesMatching(/\bacquireAuthenticated\(/).keys()]).toEqual([])
  })

  it('Rule F: acquireOpenAuthenticated( appears nowhere (the member is deleted, 97.3-16)', () => {
    expect([...filesMatching(/\bacquireOpenAuthenticated\(/).keys()]).toEqual(
      []
    )
  })

  it('Rule L: acquireAuthenticatedWithToken( appears nowhere (a token never crosses into TS: sign-in is Rust, 90-15)', () => {
    expect([
      ...filesMatching(/\bacquireAuthenticatedWithToken\(/).keys()
    ]).toEqual([])
  })

  it('Rule H: no steam-user library client is constructed anywhere (79-39)', () => {
    // The SteamUser class (createSteamUser's `new SteamUser(deps)`) is not a CM client; only the
    // steam-user LIBRARY constructor is matched.
    expect([...filesMatching(/new\s+SteamUserLib\s*\(/).keys()]).toEqual([])
  })

  it("Rule I: allowLogon: true occurs nowhere in TS (95.3-19; the one redist logon grant is Rust's, in install/flow.rs, T-95.2-30)", () => {
    const hits = filesMatching(/allowLogon\s*:\s*true/)
    expect([...hits.entries()]).toEqual([])
  })

  // Rule J (the router's getExtraInfo and the steamExtraInfo read it made call nothing on SteamUser) is retired with them at Phase 98 plan 98-12
  // (2026-12-18): `getExtraInfo` is a native `app-shell` channel and no TS reads a Steam game's extra info.

  // Rule M (the Rust lease client in session/leaseClient.ts never acquires a session itself) is retired with the client at 98.3-14:
  // `leaseClient.ts` is deleted with the lease side of the session shim, and Rule E now says no file calls `acquireAuthenticated(`.

  it('Rule K: the steam-user CM logon log oracle lines are gone (79-39)', () => {
    expect([
      ...filesMatching(/CM logon mode=authenticated reason=/).keys()
    ]).toEqual([])
    expect([
      ...filesMatching(/CM logon mode=anonymous reason=/).keys()
    ]).toEqual([])
  })
})
