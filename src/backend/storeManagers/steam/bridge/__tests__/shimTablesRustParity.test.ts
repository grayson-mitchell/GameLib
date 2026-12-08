/**
 * 90.2-08 (ruling 3, D-05): the TS-vs-Rust parity of the bridge shim tables.
 *
 * `meta/gen_vtables.ts` writes a Rust twin of the tables `isScanVerdictNowCovered`
 * reads -- src-tauri/crates/gamelib-steambridge/src/shim_tables.rs (moved there from
 * gamelib-steamlaunch at 95-07, beside the coverage module that reads it) -- so the
 * Rust route verdict (90.2-15) computes the scan-miss row itself. This suite reads
 * that file as text, parses its five consts and holds each equal, in both
 * directions, to the TS table it twins:
 *
 *   SHIM86_EXPORTS  <-> SHIM_EXPORTED_SYMBOLS
 *   SHIM64_EXPORTS  <-> SHIM64_EXPORTED_SYMBOLS
 *   SHIM86_SERVED   <-> shimServedInterfaceVersions()   (version -> {family, mode})
 *   SHIM64_SERVED   <-> shim64ServedInterfaceVersions() (version -> {family, mode})
 *   SHIM86_NULL_OBJECT_VERSIONS <-> the generated SHIM86_NULL_OBJECT_VERSIONS list
 *
 * Adding a symbol or a served version to either side alone fails it. Like
 * shimCoverage.test.ts it imports nothing from meta/ (tsconfig `include` is
 * `["src"]`); it anchors the committed generated file directly.
 */

import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import {
  SHIM_EXPORTED_SYMBOLS,
  SHIM64_EXPORTED_SYMBOLS,
  shimServedInterfaceVersions,
  shim64ServedInterfaceVersions
} from '../shimCoverage'
import { SHIM86_NULL_OBJECT_VERSIONS } from '../shimExports.generated'

const REPO_ROOT = join(__dirname, '..', '..', '..', '..', '..', '..')
const SHIM_TABLES_RS_PATH = join(
  REPO_ROOT,
  'src-tauri',
  'crates',
  'gamelib-steambridge',
  'src',
  'shim_tables.rs'
)

const rustSource = readFileSync(SHIM_TABLES_RS_PATH, 'utf-8')

/** The body between `pub const NAME: <type> = &[` and its closing `];`. Throws
 * when the const is absent, so a renamed const cannot read as an empty table. */
function constBody(source: string, name: string, type: string): string {
  const head = `pub const ${name}: ${type} = &[`
  const start = source.indexOf(head)
  if (start < 0) {
    throw new Error(`shim_tables.rs: const ${name} (${type}) not found`)
  }
  const end = source.indexOf('];', start)
  if (end < 0) {
    throw new Error(`shim_tables.rs: const ${name} is not closed`)
  }
  return source.slice(start + head.length, end)
}

/** Parses a `&[&str]` const. An empty parse throws its own message rather than
 * letting an empty set compare equal to nothing. */
function parseStrList(source: string, name: string): Set<string> {
  const body = constBody(source, name, '&[&str]')
  const names = [...body.matchAll(/"([^"\\]+)"/g)].map((m) => m[1] ?? '')
  if (names.length === 0) {
    throw new Error(`shim_tables.rs: ${name} parsed empty`)
  }
  return new Set(names)
}

/** Parses a `&[(&str, &str, ServedMode)]` const into `version -> "family/mode"`
 * (rustfmt lays a long tuple out one item per line, so whitespace is free). */
function parseServed(source: string, name: string): Map<string, string> {
  const body = constBody(source, name, '&[(&str, &str, ServedMode)]')
  const rows = [
    ...body.matchAll(
      /\(\s*"([^"\\]+)",\s*"([^"\\]+)",\s*ServedMode::(Wire|Stub),?\s*\)/g
    )
  ]
  if (rows.length === 0) {
    throw new Error(`shim_tables.rs: ${name} parsed empty`)
  }
  const tupleCount = (body.match(/\(/g) ?? []).length
  if (tupleCount !== rows.length) {
    throw new Error(
      `shim_tables.rs: ${name} has ${tupleCount} tuples but ${rows.length} parsed`
    )
  }
  const served = new Map<string, string>()
  for (const [, version = '', family = '', mode = ''] of rows) {
    if (served.has(version)) {
      throw new Error(`shim_tables.rs: ${name} lists ${version} twice`)
    }
    served.set(version, `${family}/${mode.toLowerCase()}`)
  }
  return served
}

/** Both directions of a set comparison: names only Rust has, names only TS has. */
function setDrift(
  rust: ReadonlySet<string>,
  ts: ReadonlySet<string>
): { onlyInRust: string[]; onlyInTs: string[] } {
  return {
    onlyInRust: [...rust].filter((n) => !ts.has(n)).sort(),
    onlyInTs: [...ts].filter((n) => !rust.has(n)).sort()
  }
}

/** Served-map drift: versions on one side only, and versions whose family or
 * mode differ (`version: rust != ts`). */
function servedDrift(
  rust: ReadonlyMap<string, string>,
  ts: ReadonlyMap<string, { family: string; mode: 'wire' | 'stub' }>
): { onlyInRust: string[]; onlyInTs: string[]; differ: string[] } {
  const tsFlat = new Map(
    [...ts].map(([version, v]) => [version, `${v.family}/${v.mode}`] as const)
  )
  const { onlyInRust, onlyInTs } = setDrift(
    new Set(rust.keys()),
    new Set(tsFlat.keys())
  )
  const differ = [...rust]
    .filter(([version, v]) => tsFlat.has(version) && tsFlat.get(version) !== v)
    .map(([version, v]) => `${version}: ${v} != ${tsFlat.get(version)}`)
    .sort()
  return { onlyInRust, onlyInTs, differ }
}

const NO_DRIFT = { onlyInRust: [], onlyInTs: [] }
const NO_SERVED_DRIFT = { onlyInRust: [], onlyInTs: [], differ: [] }

describe('shim_tables.rs parity with the TS shim tables (90.2-08, ruling 3)', () => {
  test('the file is the generated twin (do-not-edit header naming the generator)', () => {
    expect(
      rustSource.startsWith('// GENERATED FILE -- DO NOT EDIT BY HAND.')
    ).toBe(true)
    expect(rustSource).toContain('meta/gen_vtables.ts')
  })

  test('SHIM86_EXPORTS equals SHIM_EXPORTED_SYMBOLS in both directions', () => {
    const rust = parseStrList(rustSource, 'SHIM86_EXPORTS')
    expect(setDrift(rust, new Set(Object.keys(SHIM_EXPORTED_SYMBOLS)))).toEqual(
      NO_DRIFT
    )
  })

  test('SHIM64_EXPORTS equals SHIM64_EXPORTED_SYMBOLS in both directions', () => {
    const rust = parseStrList(rustSource, 'SHIM64_EXPORTS')
    expect(
      setDrift(rust, new Set(Object.keys(SHIM64_EXPORTED_SYMBOLS)))
    ).toEqual(NO_DRIFT)
  })

  test('SHIM86_SERVED equals shimServedInterfaceVersions() as version -> {family, mode}', () => {
    const rust = parseServed(rustSource, 'SHIM86_SERVED')
    expect(servedDrift(rust, shimServedInterfaceVersions())).toEqual(
      NO_SERVED_DRIFT
    )
  })

  test('SHIM64_SERVED equals shim64ServedInterfaceVersions() as version -> {family, mode}', () => {
    const rust = parseServed(rustSource, 'SHIM64_SERVED')
    expect(servedDrift(rust, shim64ServedInterfaceVersions())).toEqual(
      NO_SERVED_DRIFT
    )
  })

  test('SHIM86_NULL_OBJECT_VERSIONS equals the generated TS list in both directions', () => {
    const rust = parseStrList(rustSource, 'SHIM86_NULL_OBJECT_VERSIONS')
    expect(setDrift(rust, new Set(SHIM86_NULL_OBJECT_VERSIONS))).toEqual(
      NO_DRIFT
    )
  })

  describe('negative self-tests (the parity cannot pass vacuously)', () => {
    test('a version missing from the Rust null-object list is reported', () => {
      const rust = new Set(
        parseStrList(rustSource, 'SHIM86_NULL_OBJECT_VERSIONS')
      )
      const first = [...rust][0] ?? ''
      rust.delete(first)
      expect(setDrift(rust, new Set(SHIM86_NULL_OBJECT_VERSIONS))).toEqual({
        onlyInRust: [],
        onlyInTs: [first]
      })
    })

    test('an extra name on the Rust side of the x64 set is reported', () => {
      const rust = new Set(parseStrList(rustSource, 'SHIM64_EXPORTS'))
      rust.add('SteamAPI_NotARealShimExport')
      expect(
        setDrift(rust, new Set(Object.keys(SHIM64_EXPORTED_SYMBOLS)))
      ).toEqual({ onlyInRust: ['SteamAPI_NotARealShimExport'], onlyInTs: [] })
    })

    test('a name missing from the Rust side of the x64 set is reported', () => {
      const rust = new Set(parseStrList(rustSource, 'SHIM64_EXPORTS'))
      rust.delete('SteamAPI_Init')
      expect(
        setDrift(rust, new Set(Object.keys(SHIM64_EXPORTED_SYMBOLS)))
      ).toEqual({ onlyInRust: [], onlyInTs: ['SteamAPI_Init'] })
    })

    test('a served mode flip is reported as a difference', () => {
      const rust = new Map(parseServed(rustSource, 'SHIM64_SERVED'))
      expect(rust.get('SteamMatchMaking009')).toBe('SteamMatchMaking/wire')
      rust.set('SteamMatchMaking009', 'SteamMatchMaking/stub')
      expect(servedDrift(rust, shim64ServedInterfaceVersions())).toEqual({
        onlyInRust: [],
        onlyInTs: [],
        differ: [
          'SteamMatchMaking009: SteamMatchMaking/stub != SteamMatchMaking/wire'
        ]
      })
    })

    test('an empty or absent const fails with its own message', () => {
      expect(() =>
        parseStrList(
          'pub const SHIM64_EXPORTS: &[&str] = &[\n];\n',
          'SHIM64_EXPORTS'
        )
      ).toThrow('shim_tables.rs: SHIM64_EXPORTS parsed empty')
      expect(() =>
        parseServed(
          'pub const SHIM86_SERVED: &[(&str, &str, ServedMode)] = &[\n];\n',
          'SHIM86_SERVED'
        )
      ).toThrow('shim_tables.rs: SHIM86_SERVED parsed empty')
      expect(() => parseStrList('', 'SHIM86_EXPORTS')).toThrow(
        'shim_tables.rs: const SHIM86_EXPORTS (&[&str]) not found'
      )
    })
  })
})
