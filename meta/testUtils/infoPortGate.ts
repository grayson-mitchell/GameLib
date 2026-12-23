/**
 * The shared scan helper the Phase 86 delete gates (86-05) introduced. Those gates were removed in
 * Phase 99 (99-12); the source gates that still read through it keep the same shape.
 *
 * 82 D-05: every scan runs over comment-stripped text, the walk returns a count a gate pins to a
 * floor, and each scan has a self-test that plants a violation and watches it fail. This file lives outside `__tests__` so jest never runs it, and it
 * names no slice, channel or flag of its own: every name arrives as a parameter.
 *
 * Pure: no timers, no handles, no module-level state, nothing mocked.
 */
import { existsSync, readdirSync, readFileSync } from 'fs'
import { join, relative } from 'path'
import {
  stripSourceComments,
  stripTrailingLineComment,
  stripTrailingLineCommentTs
} from '../../src/common/testUtils/stripSourceComments'

/** The repository root (`meta/testUtils` is two levels down). */
export const REPO_ROOT = join(__dirname, '..', '..')

export interface StrippedFile {
  /** Repo-relative path with `/` separators. */
  path: string
  /** The file as read. */
  raw: string
  /** `raw` with block comments, whole-line comments and trailing line comments removed. */
  code: string
}

export interface StrippedWalk {
  files: StrippedFile[]
  /** `files.length`; a gate asserts this against a floor so a mis-rooted walk cannot pass. */
  count: number
}

export interface WalkOptions {
  /** Defaults to non-test .ts/.tsx/.rs files. */
  ext?: RegExp
  /** Defaults to the repository root; a self-test passes a temp directory. */
  base?: string
}

const SKIPPED_DIRS = new Set(['node_modules', '__tests__', 'target', '.git'])
const DEFAULT_EXT = /\.(ts|tsx|rs)$/
const TEST_FILE = /\.test\.tsx?$/

/** Comment-stripped text for a source file, picking the Rust or TypeScript trailing-comment scanner. */
function stripForScan(path: string, raw: string): string {
  const trailing = path.endsWith('.rs')
    ? stripTrailingLineComment
    : stripTrailingLineCommentTs
  return stripSourceComments(raw).split('\n').map(trailing).join('\n')
}

function walkDir(dir: string, ext: RegExp, out: string[]): void {
  if (!existsSync(dir)) return
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (SKIPPED_DIRS.has(entry.name)) continue
    const full = join(dir, entry.name)
    if (entry.isDirectory()) walkDir(full, ext, out)
    else if (ext.test(entry.name) && !TEST_FILE.test(entry.name)) out.push(full)
  }
}

/**
 * Every non-test source file under `roots` (repo-relative), each with its comment-stripped text.
 * `__tests__`, `node_modules` and `target` are skipped, so a gate file may name what it forbids.
 */
export function walkStripped(
  roots: readonly string[],
  opts: WalkOptions = {}
): StrippedWalk {
  const base = opts.base ?? REPO_ROOT
  const ext = opts.ext ?? DEFAULT_EXT
  const found: string[] = []
  for (const root of roots) walkDir(join(base, root), ext, found)
  const files = found.map((full) => {
    const raw = readFileSync(full, 'utf8')
    const path = relative(base, full).split('\\').join('/')
    return { path, raw, code: stripForScan(path, raw) }
  })
  return { files, count: files.length }
}

/** `path` for every file whose raw text names the rollback flag (D-13: no flag helper exists). */
export function findRollbackFlag(
  files: readonly StrippedFile[],
  flag: string
): string[] {
  return files.filter((f) => f.raw.includes(flag)).map((f) => f.path)
}
