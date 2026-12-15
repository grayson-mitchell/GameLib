/**
 * Phase 82 plan 09 (FND-02, D-05, D-16): the Steam uninstall, cancel-cleanup, bridge-bottle and
 * copy-removal files must hold no raw recursive delete. Every GameLib-side recursive delete there
 * goes through `guardedRemoveTree`, or is pre-checked by `checkRemoval` where a Node delete must
 * stay synchronous. A source scan, so a new `rmSync(x, { recursive })` in these files fails here instead of shipping an
 * unguarded delete.
 *
 * 90.1-26 (2026-12-04): `cancelDelete.ts` is deleted (the cancel-delete is gamelib-steaminstall's `cancel_delete.rs`), and
 * with it the one allowlisted exception, its Phase 75 critical-section delete. The allowlist is empty now.
 */
import { readFileSync } from 'fs'
import { join, sep } from 'path'
import {
  findRawRecursiveDeletes,
  scanGuardedFiles,
  type RawRecursiveDelete
} from 'backend/testUtils/rawRecursiveDeletes'

const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/** Repo-relative, so the gate reads the same on every checkout. */
const GUARDED_FILES = [
  // 90.1-24: gameUninstall.ts was split into the route shell, the bridge half and the bottle half. 90.2-25 deleted the
  // route shell; the router's uninstall member (Rust's steamlaunch_uninstall, then the bridge or bottle half) replaced it.
  'src/backend/storeManagers/steam/router/steamRouter.ts',
  // 95.3-15: uninstallBridge.ts is deleted; the bridge uninstall's driver holds the same scope (no raw recursive delete: the
  // removal is Rust's `steambridge_uninstall`).
  'src/backend/storeManagers/steam/bridgeMaintenanceDriver.ts',
  // 96.3-17: uninstallBottle.ts is deleted (the bottled uninstall is Rust's `uninstall_bottle_directly`, which the Rust
  // replays hold), and `failUninstall`, the one notice the bridge uninstall still sends, sits in the driver above.
  'src/backend/storeManagers/steam/bridgeBottleLifecycle.ts',
  'src/backend/storeManagers/steam/library/acfState.ts'
]

/** Four files are scanned (six until 90.1-26 deleted cancelDelete.ts, five until 96.3-17 deleted uninstallBottle.ts); fewer means the list was emptied or a file moved. */
const FLOOR = 4

interface Allowed {
  file: string
  /** The enclosing function, matched by name rather than by line so edits above do not stale it. */
  fn: string
  reason: string
}

/** A named, justified exception (a delete that must stay synchronous and is pre-checked). None since 90.1-26. */
const ALLOWED: Allowed[] = []

/** The name of the nearest `function name(` at or above a 1-based line. */
function enclosingFunction(file: string, line: number): string | undefined {
  const lines = readFileSync(join(REPO_ROOT, file), 'utf8').split('\n')
  for (let i = Math.min(line, lines.length) - 1; i >= 0; i--) {
    const m = /^\s*(?:export\s+)?(?:async\s+)?function\s+(\w+)/.exec(
      lines[i] ?? ''
    )
    if (m) return m[1]
  }
  return undefined
}

function scan(): RawRecursiveDelete[] {
  return scanGuardedFiles(
    GUARDED_FILES.map((f) => join(REPO_ROOT, f)),
    FLOOR
  ).map((d) => ({
    ...d,
    // Forward slashes on every OS, so the comparison with ALLOWED holds on Windows too.
    file: d.file
      .slice(REPO_ROOT.length + 1)
      .split(sep)
      .join('/')
  }))
}

const isAllowed = (d: RawRecursiveDelete): boolean =>
  ALLOWED.some(
    (a) => a.file === d.file && a.fn === enclosingFunction(d.file, d.line)
  )

describe('Steam uninstall/cancel/copy files hold no raw recursive delete (82-09)', () => {
  it('finds no raw recursive delete outside the allowlist', () => {
    const offenders = scan().filter((d) => !isAllowed(d))
    expect(offenders).toEqual([])
  })

  it('the allowlist is not stale: every allowlisted delete is still found, and nothing else is', () => {
    const found = scan()
    const allowedFound = found.filter(isAllowed)
    expect(ALLOWED).toHaveLength(0)
    expect(allowedFound).toHaveLength(ALLOWED.length)
    expect(found).toHaveLength(ALLOWED.length)
    for (const a of ALLOWED) expect(a.reason.length).toBeGreaterThan(40)
  })

  it('scans every guarded file (the floor is met, an empty list throws)', () => {
    expect(GUARDED_FILES).toHaveLength(FLOOR)
    expect(() => scanGuardedFiles([], FLOOR)).toThrow(/below the floor/)
  })

  it('a raw recursive delete added to a guarded file would be an offender', () => {
    // Anti-vacuity: the gate is only worth anything if the scan can fail.
    for (const file of GUARDED_FILES) {
      const injected = findRawRecursiveDeletes(
        "import { rmSync } from 'node:fs'\nrmSync(installRoot, { recursive: true, force: true })\n",
        file
      )
      expect(injected).toHaveLength(1)
      // Nothing is allowlisted, so the injected delete is an offender.
      expect(injected.filter((d) => !isAllowed(d))).toHaveLength(1)
      // The DI-converted shape (WR-07): a member call on an injected deps object.
      const di = findRawRecursiveDeletes(
        'deps.fs.rmSync(prefix, { recursive: true })\n',
        file
      )
      expect(di).toHaveLength(1)
      expect(di.filter((d) => !isAllowed(d))).toHaveLength(1)
      // Options held in a variable are suspect too.
      const opaque = findRawRecursiveDeletes('rmSync(prefix, OPTS)\n', file)
      expect(opaque).toHaveLength(1)
      expect(opaque.filter((d) => !isAllowed(d))).toHaveLength(1)
    }
  })
})
