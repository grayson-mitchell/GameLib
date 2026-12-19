/**
 * Phase 82 plan 07 (FND-02, D-05): the non-Steam backend file must hold no raw
 * recursive delete. It deletes no tree at all now: the reset's removal is Rust's since 98.2-24 (`reset_native`), and the
 * uninstall's (the prefix, a sideload's delete-files folder) are Rust's `gamelib-safety` since 92.3-16 and 98.2-11. A source
 * scan, so a new `rmSync(x, { recursive })` in the file fails here instead of shipping an unguarded delete.
 */
import { join, sep } from 'path'
import {
  findRawRecursiveDeletes,
  scanGuardedFiles,
  type RawRecursiveDelete
} from 'backend/testUtils/rawRecursiveDeletes'

const REPO_ROOT = join(__dirname, '..', '..', '..', '..')

/** Repo-relative, so the gate reads the same on every checkout. */
const GUARDED_FILES = ['src/backend/utils.ts']

/**
 * One file is scanned; fewer means the list was emptied or a file moved. 4 -> 3 at 92.1-18: `gog/games.ts` was deleted in
 * 92.1-16 (GOG's install and support folders are removed in Rust now, behind gamelib-gog's own containment); 3 -> 2 at 92.3-16:
 * `sideload/games.ts` was deleted (its delete-files folder is removed in Rust, behind `gamelib-safety`); 2 -> 1 at 98.2-11:
 * `utils/uninstaller.ts` was deleted (the uninstall is Rust's).
 */
const FLOOR = 1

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

describe('the non-Steam backend file holds no raw recursive delete (82-07)', () => {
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
      'src/backend/utils.ts'
    )
    expect(injected).toHaveLength(1)
    // The DI-converted shape (WR-07): a member call on an injected deps object.
    const di = findRawRecursiveDeletes(
      'deps.fs.rmSync(prefix, { recursive: true })\n',
      'src/backend/utils.ts'
    )
    expect(di).toHaveLength(1)
    // Options held in a variable are suspect too.
    const opaque = findRawRecursiveDeletes(
      'rmSync(prefix, OPTS)\n',
      'src/backend/utils.ts'
    )
    expect(opaque).toHaveLength(1)
  })
})
