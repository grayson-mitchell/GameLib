/**
 * Phase 54 source gate (ROADMAP SC3 / SC6): the Steam authenticated-session
 * policy, enforced structurally.
 *
 * What it proves: no steam-user logon (authenticated or anonymous) or construction exists any
 * more (79-39), the lease entry points are called only from an allow-list, the launch path calls
 * none of them, `.relog(` is gone, and `allowLogon: true` appears in no TS file
 * (the one redist grant is Rust's).
 *
 * What it does NOT prove: runtime behaviour (authSessionLifecycle.test.ts,
 * steamStartupKeyringDeferral.test.ts covers
 * that), nor that the Friends list stays signed in -- only the Mac UAT can.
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

import { stripSourceComments } from '../testUtils/stripSourceComments'

const REPO_ROOT = join(__dirname, '..', '..', '..')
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

const S = 'src/backend/storeManagers/steam/'
// Phase 90 (90-17): user.ts, userSignIn.ts, userSignInState.ts, userRedeem.ts and anonymousClient.ts are deleted. The
// session is Rust's; the one TS face of it is the shim below. 97.3-09 deleted session/anonPics.ts, the anonymous PICS view.
// 90.2-25: games.ts is deleted; the Steam Game is the router (90.2-24), whose getExtraInfo reads the mirror through
// router/memberReads.ts's steamExtraInfo.
const ROUTER = `${S}router/steamRouter.ts`
const MEMBER_READS = `${S}router/memberReads.ts`
// 62-06: the install cluster (acquireAuthenticated, allowLogon: true) was lifted out of games.ts. 90.1-22 deleted
// gameInstall.ts and gameInstallDepot.ts: the native install's lease is Rust's (steaminstall_install).
// 95.2-14: gameInstallBridge.ts renamed to bridgeInstallDriver.ts (no game*.ts match, so it is named in every set).
const INSTALL_DRIVER = `${S}bridgeInstallDriver.ts`
// 90.1-22: the install route shell kept the bridge prescreen's own `prescreen` lease (user ruling 1); 90.2-19 moved
// the prescreen, its lease with it, unchanged into bridge/bridgeInstallPrescreen.ts, and 90.2-25 deleted it with the
// install route shell, its last caller (Rust's route.rs prescreens).

// Every game*.ts module (the 62 split lifted games.ts into these), discovered
// from the directory so a module dropping out of the walk fails must-scan.
const GAME_MODULES = readdirSync(join(REPO_ROOT, S))
  .filter((f) => /^game.*\.ts$/.test(f))
  .map((f) => `${S}${f}`)

// Phase 90 (90-16): session/sessionShim.ts is the scheduled TS face of the Rust-owned session. It DEFINES
// acquireAuthenticated and acquireOpenAuthenticated (one steamsvc call each) and holds no policy. It is the only
// definition now that user.ts is gone (90-17).
const SESSION_SHIM = `${S}session/sessionShim.ts`

const ACQUIRE_AUTH_ALLOW = [
  SESSION_SHIM,
  // 90.1-26 (2026-12-04): depot/plan.ts, depot/sharedRedist.ts and the depotRust/ entry points (install,
  // secondary, updateEstimate, verify) left this list with depot/ and depotRust/: the depot lease is Rust's
  // (gamelib-steaminstall).
  INSTALL_DRIVER
]
const ACQUIRE_OPEN_ALLOW = [
  SESSION_SHIM
  // 90.1-26 (2026-12-04): depot/sharedRedist.ts, installLocation.ts and optInDlc.ts (quick 261122-rgi's opt-in DLC
  // listing) are deleted. 95-11: the launch-target backfill moved into Rust's Refresh (refreshShim.ts leases nothing);
  // 95-13: the launch-exe resolver left bridge/launchTarget.ts for Rust, so no file calls it but the shim's own member.
]
// 90.1-26 (2026-12-04): installLocation.ts left this list when it was deleted (the install target is Rust's).
// 97.3-09: bridge/launchTarget.ts and session/anonPics.ts are deleted.
const LAUNCH_PATH = [`${S}platformCapture.ts`, `${S}session/authTriggerShim.ts`]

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

function offendersOutside(
  re: RegExp,
  allow: readonly string[],
  rule: string
): string[] {
  return [...filesMatching(re).keys()]
    .filter((f) => !allow.includes(f))
    .map((f) => `${f} (${rule})`)
}

describe('Steam authenticated-session policy (Phase 54 ROADMAP SC3)', () => {
  it('floor: scans at least MIN_FILES_SCANNED files', () => {
    expect(scannedRelPaths.length).toBeGreaterThanOrEqual(MIN_FILES_SCANNED)
  })

  // 90.2-25: games.ts, gameLaunch.ts, gameEligibility.ts, gameMetadata.ts and gameProtocolUrl.ts are deleted, leaving 10;
  // 95.2-14 renamed gameInstallBridge.ts to bridgeInstallDriver.ts, which the game*.ts walk no longer finds, leaving 9.
  // 97.3-09 deleted gameBridgeLaunch.ts, gameBridgeLaunchGate.ts, gameBridgeWineLaunch.ts (the TS bridge launch head) and gameEngineDialogs.ts, leaving 5.
  // 97.3-14 deleted gameDrmLaunch.ts (the TS DRM mode), leaving 4.
  it('floor: every game*.ts module is discovered (anti-vacuity)', () => {
    expect(GAME_MODULES.length).toBeGreaterThanOrEqual(4)
  })

  it('floor: the install driver (outside game*.ts) is in the scanned set (95.2-14)', () => {
    expect(scannedRelPaths).toContain(INSTALL_DRIVER)
  })

  it('must-scan: every allow-listed and launch-path file is in the scanned set', () => {
    const must = new Set([
      ROUTER,
      MEMBER_READS,
      ...GAME_MODULES,
      INSTALL_DRIVER,
      ...ACQUIRE_AUTH_ALLOW,
      ...ACQUIRE_OPEN_ALLOW,
      ...LAUNCH_PATH
    ])
    const missing = [...must].filter((f) => !scannedRelPaths.includes(f))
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

  it('Rule E: acquireAuthenticated( appears only in its allow-list', () => {
    const re = /\bacquireAuthenticated\(/
    for (const f of ACQUIRE_AUTH_ALLOW) {
      expect({ f, n: countIn(f, re) > 0 }).toEqual({ f, n: true })
    }
    expect(offendersOutside(re, ACQUIRE_AUTH_ALLOW, 'E')).toEqual([])
  })

  it('Rule F: acquireOpenAuthenticated( appears only in its allow-list', () => {
    const re = /\bacquireOpenAuthenticated\(/
    for (const f of ACQUIRE_OPEN_ALLOW) {
      expect({ f, n: countIn(f, re) > 0 }).toEqual({ f, n: true })
    }
    expect(offendersOutside(re, ACQUIRE_OPEN_ALLOW, 'F')).toEqual([])
  })

  it('Rule L: acquireAuthenticatedWithToken( appears nowhere (a token never crosses into TS: sign-in is Rust, 90-15)', () => {
    expect([
      ...filesMatching(/\bacquireAuthenticatedWithToken\(/).keys()
    ]).toEqual([])
  })

  it('Rule G: launch-path files call neither acquireAuthenticated( nor ensureConnected(', () => {
    const re = /\b(?:acquireAuthenticated|ensureConnected)\(/
    const offenders = LAUNCH_PATH.filter((f) => countIn(f, re) > 0).map(
      (f) => `${f} (G)`
    )
    expect(offenders).toEqual([])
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

  it("Rule J: the router's getExtraInfo, and the steamExtraInfo read it makes, call nothing on SteamUser", () => {
    const router = stripped.get(ROUTER) ?? ''
    const start = router.indexOf('getExtraInfo(): Promise<ExtraInfo> {')
    expect(start).toBeGreaterThanOrEqual(0)
    const end = router.indexOf('\n  }\n', start)
    expect(end).toBeGreaterThan(start)
    expect(router.slice(start, end)).toMatch(/steamExtraInfo\(/)
    expect(router.slice(start, end)).not.toMatch(/SteamUser\./)
    const reads = stripped.get(MEMBER_READS) ?? ''
    const fn = reads.indexOf('export function steamExtraInfo(')
    expect(fn).toBeGreaterThanOrEqual(0)
    const fnEnd = reads.indexOf('\n}\n', fn)
    expect(fnEnd).toBeGreaterThan(fn)
    expect(reads.slice(fn, fnEnd)).not.toMatch(/SteamUser\./)
  })

  it('Rule M: the Rust lease client in session/leaseClient.ts never acquires a session itself (79-23, 90-19)', () => {
    // The adapters wrap a lease handed to them (SteamCmClient); only callers lease.
    const CLIENT = `${S}session/leaseClient.ts`
    expect(scannedRelPaths).toContain(CLIENT)
    const re =
      /\b(?:acquireAuthenticated|acquireAuthenticatedWithToken|acquireOpenAuthenticated|ensureConnected)\(/
    expect(countIn(CLIENT, re)).toBe(0)
  })

  it('Rule K: the steam-user CM logon log oracle lines are gone (79-39)', () => {
    expect([
      ...filesMatching(/CM logon mode=authenticated reason=/).keys()
    ]).toEqual([])
    expect([
      ...filesMatching(/CM logon mode=anonymous reason=/).keys()
    ]).toEqual([])
  })
})
