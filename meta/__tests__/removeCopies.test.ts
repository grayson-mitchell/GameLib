/**
 * What is left of quick-260821-le0's tests: the "Remove all Steam installs" IPC seam census. The copy removal itself is Rust's
 * (`steambridge_remove_all_copies`); the TypeScript primitives were deleted in 98.3-16, and the Apple Silicon host
 * gate (`isAppleSiliconMac`) with the backend in 98.5-09.
 */

// Plain 'fs' (not 'node:fs', not 'graceful-fs'): read real source files off disk.
import { readFileSync as readSourceFile } from 'fs'
import { join } from 'path'

// A source-level assertion (not just a passing behavioral test) that the
// channel string is wired into all THREE surviving seam files this repo requires for
// any IPC handler (installFormIpc.ts's own persistBottleWineVersion is the
// established precedent) — comment-only occurrences (e.g. a stray mention in
// a docstring) do not count, so this cannot be satisfied by documenting the
// feature without registering it.
describe('steamRemoveAllCopies IPC seam census (Task 3)', () => {
  // Phase 35 Plan 14 deleted `src/backend/main.ts`, so the seam census is THREE files, not
  // four. The count is re-derived here rather than left stale: a census whose stated number
  // no longer matches its list is exactly how this repo has previously lost coverage in the
  // OTHER direction -- the list shrinks, the number does not, and nobody notices which seam
  // stopped being checked. The three surviving seams are the type declaration, the Rust
  // router entry and the preload invoker, which is the full path a channel now travels.
  // 98.3-03 (2026-12-21): the channel is native -- `steamAuth.ts` -> `native.ts` and the
  // sidecar registration -> `native_router.rs`.
  const SEAM_FILES = [
    'src/common/types/ipc/native.ts',
    'src-tauri/src/native_router.rs',
    'src/preload/api/steam.ts'
  ]

  it('the steamRemoveAllCopies channel string appears in non-comment code in all three surviving IPC seam files', () => {
    const repoRoot = join(__dirname, '..', '..')

    for (const relPath of SEAM_FILES) {
      const contents = readSourceFile(join(repoRoot, relPath), 'utf-8')
      const codeOnly = contents
        .split('\n')
        .filter((line) => {
          const trimmed = line.trim()
          return !trimmed.startsWith('//') && !trimmed.startsWith('*')
        })
        .join('\n')

      expect(codeOnly).toEqual(expect.stringContaining('steamRemoveAllCopies'))
    }
  })

  // quick 261230-l5r: the list the button and its confirmation read travels the same three seams.
  it('the getSteamInstallCopies channel string appears in non-comment code in all three surviving IPC seam files', () => {
    const repoRoot = join(__dirname, '..', '..')

    for (const relPath of SEAM_FILES) {
      const contents = readSourceFile(join(repoRoot, relPath), 'utf-8')
      const codeOnly = contents
        .split('\n')
        .filter((line) => {
          const trimmed = line.trim()
          return !trimmed.startsWith('//') && !trimmed.startsWith('*')
        })
        .join('\n')

      expect(codeOnly).toEqual(expect.stringContaining('getSteamInstallCopies'))
    }
  })
})
