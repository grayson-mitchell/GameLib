/**
 * The declarative game-tree spec the Phase 95 bridge oracles seed (95-05).
 *
 * A walk, originals or placement case describes the files it needs as a list of `TreeEntry`, builds
 * them with `buildTree`, and records the same list in the golden's `seed.config.tree`, so a Rust
 * replay rebuilds the identical tree from the golden alone (binary PEs come from the in-repo
 * builders, never a captured byte). The spec is JSON only: no Buffer, no function.
 *
 * Entries (`base` defaults to `game`, the game folder; `home` is the fake HOME, for a file that must
 * sit OUTSIDE the bottle):
 *   { path, text }                   a text file
 *   { path, base64 }                 raw bytes
 *   { path, importPe }               a synthetic import PE (`buildImportPe`)
 *   { path, managedPe, utf16Tail? }  a synthetic managed PE (`buildManagedPe`), optionally followed
 *                                    by UTF-16LE text (a version-string constant)
 *   { path, symlink }                a symlink; the target is spelled relative to the link's own
 *                                    folder, or with a leading `<HOME>` for an absolute one
 *   { path, dir: true }              an empty folder
 *   { template, count, text }        `count` text files, `{i}` in the template replaced by the
 *                                    index zero-padded to four digits
 *
 * Every path is built under its base and refused when it escapes it.
 */
import { mkdirSync, symlinkSync, writeFileSync } from 'fs'
import { dirname, isAbsolute, join, relative, sep } from 'path'
import { writeGamePe } from './fixtureTrees'
import { buildManagedPe } from 'backend/storeManagers/steam/bridge/__tests__/fixtures/managedPe'

/** The JSON-safe subset of the managed PE builder's options. */
export interface ManagedPeSpec {
  machine?: number
  clr?: boolean
  clrFlags?: number
  moduleRefs?: string[]
  implMaps?: Array<{ name: string; module: number }>
}

interface EntryBase {
  base?: 'game' | 'home'
}

export type TreeEntry =
  | (EntryBase & { path: string; text: string })
  | (EntryBase & { path: string; base64: string })
  | (EntryBase & {
      path: string
      importPe: { plus: boolean; dlls: string[]; trailingAscii?: string }
    })
  | (EntryBase & {
      path: string
      managedPe: ManagedPeSpec
      utf16Tail?: string
    })
  | (EntryBase & { path: string; symlink: string })
  | (EntryBase & { path: string; dir: true })
  | (EntryBase & { template: string; count: number; text: string })

/** The absolute path of `rel` under `root`, refusing anything that escapes it. */
function under(root: string, rel: string): string {
  const full = join(root, ...rel.split('/'))
  const back = relative(root, full)
  if (
    rel.length === 0 ||
    back.length === 0 ||
    back.split(sep)[0] === '..' ||
    isAbsolute(back)
  ) {
    throw new Error(`tree spec path ${JSON.stringify(rel)} escapes ${root}`)
  }
  return full
}

function writeDeep(file: string, content: string | Buffer): void {
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(file, content)
}

/** Builds `entries` under `gameDir` (and `home` for the entries that say so). */
export function buildTree(
  home: string,
  gameDir: string,
  entries: readonly TreeEntry[]
): void {
  for (const entry of entries) {
    const root = entry.base === 'home' ? home : gameDir
    if ('template' in entry) {
      for (let i = 0; i < entry.count; i++) {
        const rel = entry.template.replace('{i}', String(i).padStart(4, '0'))
        writeDeep(under(root, rel), entry.text)
      }
      continue
    }
    const full = under(root, entry.path)
    if ('text' in entry) writeDeep(full, entry.text)
    else if ('base64' in entry) {
      writeDeep(full, Buffer.from(entry.base64, 'base64'))
    } else if ('importPe' in entry) {
      writeGamePe(full, { kind: 'import', ...entry.importPe })
    } else if ('managedPe' in entry) {
      if (entry.utf16Tail === undefined) {
        writeGamePe(full, { kind: 'managed', ...entry.managedPe })
      } else {
        writeDeep(
          full,
          Buffer.concat([
            buildManagedPe(entry.managedPe),
            Buffer.from(entry.utf16Tail, 'utf16le')
          ])
        )
      }
    } else if ('symlink' in entry) {
      mkdirSync(dirname(full), { recursive: true })
      symlinkSync(entry.symlink.split('<HOME>').join(home), full)
    } else {
      mkdirSync(full, { recursive: true })
    }
  }
}
