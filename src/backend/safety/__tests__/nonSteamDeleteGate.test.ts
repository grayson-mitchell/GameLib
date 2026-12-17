/**
 * Phase 82 plan 07 (FND-02, D-05): the non-Steam uninstall and reset files must hold no raw
 * recursive delete. Every GameLib-side recursive delete there (the prefix, resetHeroic; sideload's delete-files folder is Rust's `gamelib-safety` since 92.3-16) goes through `guardedRemoveTree`; one
 * exception stays, named and justified below. A source scan, so a new `rmSync(x, { recursive })`
 * in these files fails here instead of shipping an unguarded delete.
 */
import { join, sep } from 'path'
import {
  findRawRecursiveDeletes,
  scanGuardedFiles,
  type RawRecursiveDelete
} from 'backend/testUtils/rawRecursiveDeletes'

const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/** Repo-relative, so the gate reads the same on every checkout. */
const GUARDED_FILES = [
  'src/backend/utils/uninstaller.ts',
  'src/backend/utils.ts'
]

/**
 * Two files are scanned; fewer means the list was emptied or a file moved. 4 -> 3 at 92.1-18: `gog/games.ts` was deleted in
 * 92.1-16 (GOG's install and support folders are removed in Rust now, behind gamelib-gog's own containment); 3 -> 2 at 92.3-16:
 * `sideload/games.ts` was deleted (its delete-files folder is removed in Rust, behind `gamelib-safety`).
 */
const FLOOR = 2

function scan(): RawRecursiveDelete[] {
  return scanGuardedFiles(
    GUARDED_FILES.map((f) => join(REPO_ROOT, f)),
    FLOOR
  ).map((d) => ({
    ...d,
    // Forward slashes on every OS, so a failure names the same path everywhere.
    file: d.file
      .slice(REPO_ROOT.length + 1)
      .split(sep)
      .join('/')
  }))
}

describe('non-Steam uninstall/reset files hold no raw recursive delete (82-07)', () => {
  it('finds none', () => {
    expect(scan()).toEqual([])
  })

  it('scans every guarded file (the floor is met, an empty list throws)', () => {
    expect(GUARDED_FILES).toHaveLength(FLOOR)
    expect(() => scanGuardedFiles([], FLOOR)).toThrow(/below the floor/)
  })

  it('a raw recursive delete added to a guarded file would be an offender', () => {
    // Anti-vacuity: the gate is only worth anything if the scan can fail.
    const injected = findRawRecursiveDeletes(
      "import { rmSync } from 'fs'\nrmSync(prefix, { recursive: true })\n",
      'src/backend/utils/uninstaller.ts'
    )
    expect(injected).toHaveLength(1)
    // The DI-converted shape (WR-07): a member call on an injected deps object.
    const di = findRawRecursiveDeletes(
      'deps.fs.rmSync(prefix, { recursive: true })\n',
      'src/backend/utils/uninstaller.ts'
    )
    expect(di).toHaveLength(1)
    // Options held in a variable are suspect too.
    const opaque = findRawRecursiveDeletes(
      'rmSync(prefix, OPTS)\n',
      'src/backend/utils/uninstaller.ts'
    )
    expect(opaque).toHaveLength(1)
  })
})
