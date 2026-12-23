/**
 * Phase 92.3 gate-literal reachability gate for the 92.2-owned rows (92.3-05, 92.2-HANDOFF `## 92.3` item 11, H8).
 *
 * The 92.2 live gate (`92.2-HUMAN-UAT.md`, `## Required literals`) names every log line it will look for in
 * `gamelib.log`, each with an Owner. `gogGateLiterals.test.ts` pins the rows owned by a `92-NN` plan or by 92.1. This
 * sibling pins the rows owned by `92.2` itself: the Amazon (nile) sign-in, library and runner lines, the sideload
 * remove line and the launch funnel line. The table's "Emitter at authoring" column names TypeScript files that
 * 92.3-16, 92.3-18 and 92.3-19 delete, so once they are gone only Rust can write these lines; this file proves each
 * fixed text is in the production half of a named Rust emitter, comments stripped and the `#[cfg(test)]` tail cut
 * off, so a literal that exists only in a comment or in a unit test does not pass. It reads its own copy of the contract
 * table (`test_data/gateLiterals92.2.md`: the phase is complete and its table is frozen, so archiving the planning folder
 * cannot break CI) and imports no nile or sideload TypeScript module, so it outlives their deletion.
 *
 * A literal is keyed by the whole backticked span, because the first-`<` cut alone is ambiguous: `Launching <title>:`
 * (the nile runner line) and `Launching <title> (<appName>)` (the funnel line) both cut to `Launching `.
 *
 * The Keychain row is an operating-system emitter, not GameLib code: it is listed in `NOT_CODE_PINNABLE` with its
 * reason, so rows owned = pinned + not pinnable still balances. `92.2-HUMAN-UAT.md` is the source of the copy and is never edited.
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

/** Rows whose Owner is exactly `92.2`; every other owner is gogGateLiterals's or 92.1's. */
const OWNER = /^92\.2$/

/** Measured 2026-12-17: 6 owned rows, 8 backticked spans (7 pinned to Rust, 1 not pinnable), 98 Rust files. */
const OWNED_ROWS_FLOOR = 6
const LITERALS_FLOOR = 8
const RUST_FILES_FLOOR = 95

interface Emitter {
  /** Repo-relative Rust file that writes the line. */
  file: string
  /** Every fixed text the production half of that file must hold. */
  needles: readonly string[]
}

const NILE = 'src-tauri/crates/gamelib-nile/src'
const SIDELOAD = 'src-tauri/crates/gamelib-sideload/src'
const LAUNCH = 'src-tauri/crates/gamelib-launch/src'

/**
 * The Rust emitter of each span of an owned row, keyed by the span as the table writes it. A span with no key here
 * and none in `NOT_CODE_PINNABLE` fails the gate by name, so a row added to the contract is never silently skipped.
 * The nile runner verbs are written `("Installing", app)` and joined by `format!("{verb} {app}")`; the launch line
 * is a `format!` of its title.
 */
const RUST_EMITTERS: Readonly<Record<string, Emitter>> = {
  'Authentication successful': {
    file: `${NILE}/auth/login.rs`,
    needles: ['"Authentication successful"']
  },
  'Refreshing Amazon Games...': {
    file: `${NILE}/library/refresh.rs`,
    needles: ['"Refreshing Amazon Games..."']
  },
  'Installing <appName>:': {
    file: `${NILE}/command.rs`,
    needles: ['("Installing", app)', 'format!("{verb} {app}")']
  },
  'Launching <title>:': {
    file: `${NILE}/command.rs`,
    needles: ['format!("Launching {title}")']
  },
  'Uninstalling <appName>:': {
    file: `${NILE}/command.rs`,
    needles: ['("Uninstalling", app)', 'format!("{verb} {app}")']
  },
  'finished uninstalling': {
    file: `${SIDELOAD}/uninstall.rs`,
    needles: ['"finished uninstalling"']
  },
  'Launching <title> (<appName>)': {
    file: `${LAUNCH}/funnel/run.rs`,
    needles: ['format!("Launching {title} ({app_name})")']
  }
}

/** Spans of an owned row that no Rust source can pin, each with the reason it is not code-pinnable. */
const NOT_CODE_PINNABLE: Readonly<Record<string, string>> = {
  'keychain-N.log':
    'an operating-system emitter: the SecurityAgent prompt events of `/usr/bin/log stream`, written by macOS and not by GameLib, scored as the absence of a prompt in a live run'
}

interface LiteralRow {
  owner: string
  /** Every backticked span of the Literal column, as written. */
  spans: string[]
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

/** Every problem found auditing the 92.2-owned `rows` against the production text per repo-relative path. */
function audit(
  rows: readonly LiteralRow[],
  sources: ReadonlyMap<string, string>
): string[] {
  const problems: string[] = []
  for (const row of rows) {
    if (!OWNER.test(row.owner)) continue
    for (const span of row.spans) {
      if (fixedText(span) === '') continue
      if (NOT_CODE_PINNABLE[span] !== undefined) continue
      const emitter = RUST_EMITTERS[span]
      if (emitter === undefined) {
        problems.push(`no Rust emitter named for the literal "${span}"`)
        continue
      }
      const text = sources.get(emitter.file)
      if (text === undefined) {
        problems.push(`the emitter file ${emitter.file} was not read`)
        continue
      }
      for (const needle of emitter.needles) {
        if (!text.includes(needle)) {
          problems.push(
            `"${needle}" (for "${span}") is not in non-comment production code of ${emitter.file}`
          )
        }
      }
    }
  }
  return problems
}

const walk = walkStripped([NILE, SIDELOAD, LAUNCH], { ext: /\.rs$/ })
const productionByPath = new Map<string, string>(
  walk.files.map((f: StrippedFile) => [f.path, production(f.code)])
)

const contract = readFileSync(join(REPO_ROOT, UAT_PATH), 'utf8')
const rows = parseRows(contract)
const owned = rows.filter((r) => OWNER.test(r.owner))
const spans = owned.flatMap((r) => r.spans).filter((s) => fixedText(s) !== '')

describe('nile, sideload and funnel gate literals (92.3-05, 92.2-HANDOFF item 11)', () => {
  describe('the 92.2 contract copy is parsed', () => {
    it('parses the Required-literals table at or above its floors', () => {
      expect(() =>
        assertAtOrAboveFloor(
          'rows owned by 92.2',
          owned.length,
          OWNED_ROWS_FLOOR
        )
      ).not.toThrow()
      expect(() =>
        assertAtOrAboveFloor('literal spans', spans.length, LITERALS_FLOOR)
      ).not.toThrow()
      expect(() =>
        assertAtOrAboveFloor('rust files walked', walk.count, RUST_FILES_FLOOR)
      ).not.toThrow()
    })

    it('leaves rows owned by another plan to gogGateLiterals', () => {
      expect(owned.length).toBeLessThan(rows.length)
      for (const row of owned) expect(row.owner).toBe('92.2')
    })

    it('rows owned = spans pinned to Rust + spans not code-pinnable', () => {
      const pinned = spans.filter((s) => RUST_EMITTERS[s] !== undefined)
      const notPinnable = spans.filter(
        (s) => NOT_CODE_PINNABLE[s] !== undefined
      )
      expect(pinned.length + notPinnable.length).toBe(spans.length)
      expect(notPinnable).toEqual(Object.keys(NOT_CODE_PINNABLE))
    })
  })

  describe('every 92.2-owned literal exists with its exact text in a Rust emitter', () => {
    it('has no problems across the owned rows', () => {
      expect(audit(rows, productionByPath)).toEqual([])
    })

    it.each(Object.keys(RUST_EMITTERS))(
      '%s is a span the contract names',
      (span) => {
        // An emitter row nobody asks for would rot: each key must still be named by an owned row.
        expect(spans).toContain(span)
      }
    )

    it.each(Object.keys(NOT_CODE_PINNABLE))(
      '%s is listed as not code-pinnable with a reason',
      (span) => {
        expect(spans).toContain(span)
        expect(NOT_CODE_PINNABLE[span]?.length).toBeGreaterThan(20)
      }
    )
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
        `| ${literal} | 6 | none | ${owner} | \`gamelib.log\` | CONDITIONAL |`,
        '',
        '## Next section',
        ''
      ].join('\n')

    it('a planted 92.2 row whose literal names no Rust emitter is reported', () => {
      const planted = parseRows(
        ONE_ROW('92.2', '`a line no source ever holds <n>`')
      )
      expect(audit(planted, productionByPath)).toEqual([
        'no Rust emitter named for the literal "a line no source ever holds <n>"'
      ])
    })

    it('a named literal missing from its emitter is reported', () => {
      const planted = parseRows(ONE_ROW('92.2', '`Authentication successful`'))
      const sources = new Map([[`${NILE}/auth/login.rs`, 'fn nothing() {}']])
      expect(audit(planted, sources)).toEqual([
        `""Authentication successful"" (for "Authentication successful") is not in non-comment production code of ${NILE}/auth/login.rs`
      ])
    })

    it('a literal held only in a comment or a unit test does not count', () => {
      const raw = [
        'fn emit() {}',
        '// "Authentication successful"',
        '#[cfg(test)]',
        'mod tests { const A: &str = "Authentication successful"; }'
      ].join('\n')
      const planted = parseRows(ONE_ROW('92.2', '`Authentication successful`'))
      const sources = new Map([
        [`${NILE}/auth/login.rs`, production(stripRust(raw))]
      ])
      expect(audit(planted, sources)).toHaveLength(1)
    })

    it('the same text in production code passes', () => {
      const planted = parseRows(ONE_ROW('92.2', '`Authentication successful`'))
      const sources = new Map([
        [
          `${NILE}/auth/login.rs`,
          production(
            stripRust('fn emit(c: &C) { log(c, "Authentication successful"); }')
          )
        ]
      ])
      expect(audit(planted, sources)).toEqual([])
    })

    it('a row owned by 92-17 or 92.1 is left to gogGateLiterals', () => {
      for (const owner of ['92-17', '92.1']) {
        const planted = parseRows(ONE_ROW(owner, '`a gog line nobody holds`'))
        expect(audit(planted, new Map())).toEqual([])
      }
    })

    it('the Keychain row is skipped by the audit and balances the count', () => {
      const planted = parseRows(
        ONE_ROW('92.2', '`keychain-N.log`: zero prompt events')
      )
      expect(audit(planted, new Map())).toEqual([])
    })

    it('a Required-literals table that parses too few rows fails the floor', () => {
      const few = parseRows(ONE_ROW('92.2', '`Authentication successful`'))
      expect(() =>
        assertAtOrAboveFloor(
          'rows owned',
          few.filter((r) => OWNER.test(r.owner)).length,
          OWNED_ROWS_FLOOR
        )
      ).toThrow(/below the floor/)
    })

    it('a row that is not six cells throws, and a missing section throws', () => {
      expect(() =>
        parseRows('\n## Required literals\n\n| a | b |\n|---|---|\n| c | d |\n')
      ).toThrow(/six cells/)
      expect(() => parseRows('# nothing here')).toThrow(/no `## Required/)
    })
  })
})
