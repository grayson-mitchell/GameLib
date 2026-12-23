/**
 * Phase 92.1 gate-literal reachability gate for GOG (92.1-15, HANDOFF 92-01 and 92-18's first owed line).
 *
 * The 92.2 live gate (`92.2-HUMAN-UAT.md`, `## Required literals`) names every log line it will look for in
 * `gamelib.log`, each with an Owner: a `92-NN` plan, `92.1`, or `92.2`. 92.1 owes that every line owned by a
 * `92-NN` plan or by 92.1 exists, with that exact text, in non-comment Rust source of the emitter the gate names,
 * and is pinned by a test, so the live run can never discover a missing line. This file reads its own copy of the contract
 * table (`test_data/gateLiterals92.2.md`: the phase is complete and its table is frozen, so archiving the planning
 * folder cannot break CI), cuts each literal at its first `<` (a placeholder such as `<appName>`), and looks
 * the fixed text up in the production half of its named emitter, comments stripped and the `#[cfg(test)]` tail cut
 * off, so a literal that exists only in a comment or in a unit test does not pass.
 *
 * It imports no gog module, so it outlives the deletion of the GOG TypeScript (92.1-16). Not in this file:
 * 92.2's own rows (nile, sideload, the funnel line, the Keychain row); `92.2-HUMAN-UAT.md` is the source of the copy and is never edited.
 *
 * Shared text (`[Gog]` runner lines the TypeScript also wrote) proves the Rust path only paired with the
 * port-complete gate; the D-09 line and the native-path notes are Rust-only text and prove it alone. The D-09 line
 * test lives in `gamelib-gog/tests/snapshot.rs`.
 *
 * Never lower a floor or widen the emitter table to turn a red run green.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { REPO_ROOT, walkStripped } from 'backend/testUtils/infoPortGate'
import type { StrippedFile } from 'backend/testUtils/infoPortGate'
import {
  stripSourceComments,
  stripTrailingLineComment
} from 'backend/testUtils/stripSourceComments'
import { readFileSync } from 'fs'
import { join } from 'path'

/** The test-owned copy of the 92.2 `## Required literals` table (see its first paragraph for the source and commit). */
const UAT_PATH = 'src/backend/__tests__/test_data/gateLiterals92.2.md'

/** Rows owned by a `92-NN` plan or by 92.1; 92.2's own rows are its to pin. */
const OWNED_BY = /92-\d+|92\.1(?!\d)/

/** Measured 2026-12-14: 17 owned rows, 22 backticked spans, 20 with fixed text. */
const OWNED_ROWS_FLOOR = 17
const LITERALS_FLOOR = 18
const RUST_FILES_FLOOR = 100

const NATIVE_PATH_SUFFIX = ' answered on the native path'
const NOTE_COUNT = 11

interface Emitter {
  /** Repo-relative Rust file the gate names as the emitter. */
  file: string
  /** A second fixed text the same emitter must hold (the literal `<path>` of the two path-free lines). */
  also?: string
}

const GOG = 'src-tauri/crates/gamelib-gog/src'
const SHELL = 'src-tauri/src'

/**
 * The emitter of each fixed text, keyed by the text the table cuts at its first `<`. A fixed text with no key here
 * fails the gate by name, so a row added to the contract is never silently skipped.
 */
const EMITTERS: Readonly<Record<string, Emitter>> = {
  'Installing ': { file: `${GOG}/game/install.rs` },
  'Progress for ': { file: `${GOG}/parse/progress.rs` },
  'Updating ': { file: `${GOG}/game/update.rs` },
  'Repairing ': { file: `${GOG}/game/repair.rs` },
  'Importing ': { file: `${GOG}/game/import.rs` },
  'Moving ': { file: `${GOG}/game/move_install.rs`, also: '<path>' },
  'Launching ': { file: `${GOG}/launch/mod.rs` },
  'Syncing saves for ': { file: `${GOG}/saves/sync_saves.rs` },
  'Removing ': { file: `${GOG}/game/uninstall.rs`, also: '<path>' },
  'gog library: install folder missing for ': {
    file: `${GOG}/library/overlay.rs`
  },
  'GOG logout: cleared ': { file: `${GOG}/auth/logout.rs` },
  'GOG logout: removed 0 cookies for ': { file: `${GOG}/auth/logout.rs` },
  'Login Successful': { file: `${GOG}/auth/login.rs` },
  [`logoutGOG${NATIVE_PATH_SUFFIX}`]: { file: `${SHELL}/gog_native.rs` },
  [`authGOG${NATIVE_PATH_SUFFIX}`]: { file: `${SHELL}/gog_native.rs` },
  'Posted session to gameplay.gog.com': { file: `${GOG}/playtime.rs` },
  'refused a store write:': { file: `${SHELL}/store_native.rs` }
}

interface LiteralRow {
  owner: string
  /** Every backticked span of the Literal column, as written. */
  spans: string[]
}

/**
 * Fixed texts the contract still names whose only emitter a later phase deleted with its subject. A retired text is
 * skipped by the audit, and the self-check below fails if any walked Rust source emits it again without a new pin.
 */
const RETIRED_LITERALS: Readonly<Record<string, string>> = {
  'store frame rejected':
    '98.5-02 deleted `store_dispatch.rs`, the sidecar store-frame path, its only emitter',
  'gog library mirror: full frame sent':
    '98.5-08 deleted the GOG library mirror writer (`mirror.rs`), its only emitter',
  'rev=':
    '98.5-08 deleted the GOG library mirror writer (`mirror.rs`), its only emitter'
}

/** The rows of `## Required literals`, every row read strictly: a row that is not six cells throws. */
function parseRows(markdown: string): LiteralRow[] {
  const start = markdown.indexOf('\n## Required literals')
  if (start === -1) throw new Error('no `## Required literals` section')
  const rest = markdown.slice(start + 1)
  const next = rest.indexOf('\n## ', 1)
  const section = next === -1 ? rest : rest.slice(0, next)
  const lines = section.split('\n').filter((l) => l.startsWith('|'))
  // The first two table lines are the header and the separator.
  return lines.slice(2).map((line) => {
    const cells = line
      .split('|')
      .slice(1, -1)
      .map((c) => c.trim())
    if (cells.length !== 6) {
      throw new Error(`a Required-literals row is not six cells: ${line}`)
    }
    const [literalCell = '', , , owner = ''] = cells
    const spans = [...literalCell.matchAll(/`([^`]+)`/g)].map((m) => m[1] ?? '')
    return { owner, spans }
  })
}

/** The text of a span before its first placeholder. */
const fixedText = (span: string): string => span.split('<')[0] ?? ''

/** The part of a Rust file the app ships: everything before the column-0 `#[cfg(test)]` module. */
function production(code: string): string {
  const cut = code.search(/^#\[cfg\(test\)\]/m)
  return cut === -1 ? code : code.slice(0, cut)
}

/** Comment-stripped Rust text, the same two strippers `walkStripped` applies. */
function stripRust(raw: string): string {
  return stripSourceComments(raw)
    .split('\n')
    .map(stripTrailingLineComment)
    .join('\n')
}

/** Every problem found auditing `rows` against the production text per repo-relative path. */
function audit(
  rows: readonly LiteralRow[],
  sources: ReadonlyMap<string, string>
): string[] {
  const problems: string[] = []
  for (const row of rows) {
    if (!OWNED_BY.test(row.owner)) continue
    for (const span of row.spans) {
      const fixed = fixedText(span)
      if (fixed === '' || Object.keys(RETIRED_LITERALS).includes(fixed))
        continue
      const emitter = EMITTERS[fixed]
      if (emitter === undefined) {
        problems.push(`no emitter named for the literal "${fixed}"`)
        continue
      }
      const text = sources.get(emitter.file)
      if (text === undefined) {
        problems.push(`the emitter file ${emitter.file} was not read`)
        continue
      }
      if (!text.includes(fixed)) {
        problems.push(
          `"${fixed}" is not in non-comment production code of ${emitter.file}`
        )
      }
      if (emitter.also !== undefined && !text.includes(emitter.also)) {
        problems.push(
          `"${emitter.also}" is not in non-comment production code of ${emitter.file}`
        )
      }
    }
  }
  return problems
}

/** The `const X_NOTE: &str = "..."` constants of a Rust source: constant name to text. */
function noteConstants(code: string): Map<string, string> {
  const out = new Map<string, string>()
  for (const m of code.matchAll(
    /const\s+([A-Z0-9_]+_NOTE)\s*:\s*&str\s*=\s*"([^"]+)"/g
  )) {
    out.set(m[1] ?? '', m[2] ?? '')
  }
  return out
}

const walk = walkStripped(
  [`${GOG}`, 'src-tauri/crates/gamelib-launch/src', SHELL],
  { ext: /\.rs$/ }
)
const productionByPath = new Map<string, string>(
  walk.files.map((f: StrippedFile) => [f.path, production(f.code)])
)
const rawByPath = new Map<string, string>(
  walk.files.map((f: StrippedFile) => [f.path, f.raw])
)

const contract = readFileSync(join(REPO_ROOT, UAT_PATH), 'utf8')
const rows = parseRows(contract)
const owned = rows.filter((r) => OWNED_BY.test(r.owner))
const literals = owned
  .flatMap((r) => r.spans)
  .filter((s) => fixedText(s) !== '')

const manifest = JSON.parse(
  readFileSync(
    join(REPO_ROOT, 'src', 'common', 'types', 'ipc', 'nativeChannels.json'),
    'utf8'
  )
) as { channels: Record<string, { slice: string }> }
const gogChannels = Object.entries(manifest.channels)
  .filter(([, spec]) => spec.slice === 'gog')
  .map(([name]) => name)

describe('gog gate literals (92.1-15, HANDOFF 92-01 and 92-18)', () => {
  describe('the 92.2 contract copy is parsed', () => {
    it('parses the Required-literals table at or above its floors', () => {
      expect(() =>
        assertAtOrAboveFloor(
          'rows owned by 92-NN or 92.1',
          owned.length,
          OWNED_ROWS_FLOOR
        )
      ).not.toThrow()
      expect(() =>
        assertAtOrAboveFloor(
          'fixed-text literals',
          literals.length,
          LITERALS_FLOOR
        )
      ).not.toThrow()
      expect(() =>
        assertAtOrAboveFloor('rust files walked', walk.count, RUST_FILES_FLOOR)
      ).not.toThrow()
    })

    it('leaves 92.2-owned rows to 92.2', () => {
      expect(owned.length).toBeLessThan(rows.length)
      for (const row of rows) {
        if (/^92\.2$/.test(row.owner))
          expect(OWNED_BY.test(row.owner)).toBe(false)
      }
    })
  })

  describe('every GOG literal exists with its exact text in its emitter', () => {
    it('has no problems across the owned rows', () => {
      expect(audit(rows, productionByPath)).toEqual([])
    })

    it.each(Object.keys(EMITTERS))(
      '%s is a literal the contract names',
      (fixed) => {
        // An emitter row nobody asks for would rot: each key must still be named by an owned row.
        expect(literals.map(fixedText)).toContain(fixed)
      }
    )
  })

  describe('a retired literal is really retired', () => {
    it.each(Object.keys(RETIRED_LITERALS))(
      '%s is still named by the contract and has no emitter left',
      (fixed) => {
        expect(literals.map(fixedText)).toContain(fixed)
        expect(Object.keys(EMITTERS)).not.toContain(fixed)
        const holders = [...productionByPath]
          .filter(([, text]) => text.includes(fixed))
          .map(([path]) => path)
        expect(holders).toEqual([])
      }
    )
  })

  describe('the native-path note of each gog channel', () => {
    const gogNative = productionByPath.get(`${SHELL}/gog_native.rs`) ?? ''
    const notes = noteConstants(gogNative)

    it('gog_native.rs holds exactly eleven NOTE constants', () => {
      expect(notes.size).toBe(NOTE_COUNT)
      expect(gogChannels).toHaveLength(NOTE_COUNT)
    })

    it('has one note per channel of the gog slice, with the channel name and nothing else', () => {
      const texts = [...notes.values()].sort()
      const wanted = gogChannels.map((c) => `${c}${NATIVE_PATH_SUFFIX}`).sort()
      expect(texts).toEqual(wanted)
    })

    it('has a once-per-boot test that reads each note', () => {
      const raw = rawByPath.get(`${SHELL}/gog_native.rs`) ?? ''
      const tail = raw.slice(raw.search(/^#\[cfg\(test\)\]/m))
      expect(tail.length).toBeGreaterThan(0)
      for (const name of notes.keys()) {
        expect(tail).toContain(name)
      }
    })

    it('covers every native-path literal the contract names', () => {
      const named = literals.filter((s) => s.includes(NATIVE_PATH_SUFFIX))
      expect(named.length).toBeGreaterThanOrEqual(2)
      const texts = new Set(notes.values())
      for (const text of named) expect(texts.has(text)).toBe(true)
    })
  })

  describe('self-tests: the scans fail on what they exist to catch', () => {
    const ONE_ROW = (owner: string, literal: string): string =>
      [
        '# x',
        '',
        '## Required literals',
        '',
        '| Literal | Item | Emitter at authoring | Owner | Sink | Status |',
        '|---|---|---|---|---|---|',
        `| ${literal} | 1 | none | ${owner} | \`gamelib.log\` | CONDITIONAL |`,
        '',
        '## Next section',
        ''
      ].join('\n')

    it('a planted row whose literal no source holds is reported', () => {
      const planted = parseRows(
        ONE_ROW('92-18', '`a line no source ever holds <n>`')
      )
      expect(audit(planted, productionByPath)).toEqual([
        'no emitter named for the literal "a line no source ever holds "'
      ])
    })

    it('a named literal missing from its emitter is reported', () => {
      const planted = parseRows(ONE_ROW('92.1', '`Login Successful`'))
      const sources = new Map([[`${GOG}/auth/login.rs`, 'fn nothing() {}']])
      expect(audit(planted, sources)).toEqual([
        `"Login Successful" is not in non-comment production code of ${GOG}/auth/login.rs`
      ])
    })

    it('a literal held only in a comment or a unit test does not count', () => {
      const raw = [
        'fn emit() {}',
        '// Login Successful',
        '#[cfg(test)]',
        'mod tests { const A: &str = "Login Successful"; }'
      ].join('\n')
      const planted = parseRows(ONE_ROW('92-17', '`Login Successful`'))
      const sources = new Map([
        [`${GOG}/auth/login.rs`, production(stripRust(raw))]
      ])
      expect(audit(planted, sources)).toHaveLength(1)
    })

    it('a row owned by 92.2 is left to 92.2', () => {
      const planted = parseRows(ONE_ROW('92.2', '`a nile line nobody holds`'))
      expect(audit(planted, new Map())).toEqual([])
    })

    it('a Required-literals table that parses too few rows fails the floor', () => {
      const few = parseRows(ONE_ROW('92-18', '`Login Successful`'))
      expect(() =>
        assertAtOrAboveFloor('rows owned', few.length, OWNED_ROWS_FLOOR)
      ).toThrow(/below the floor/)
    })

    it('a row that is not six cells throws, and a missing section throws', () => {
      expect(() =>
        parseRows('\n## Required literals\n\n| a | b |\n|---|---|\n| c | d |\n')
      ).toThrow(/six cells/)
      expect(() => parseRows('# nothing here')).toThrow(/no `## Required/)
    })

    it('the note scan finds nine of ten when one constant is gone', () => {
      expect(noteConstants(gogNativeSource()).size).toBe(NOTE_COUNT - 1)
    })
  })
})

function gogNativeSource(): string {
  // The production text with its first note constant removed, as a regression of the count check.
  const code = productionByPath.get(`${SHELL}/gog_native.rs`) ?? ''
  return code.replace(
    /const\s+GET_GOGDL_VERSION_NOTE\s*:\s*&str\s*=\s*"[^"]+"/,
    ''
  )
}
