/**
 * Source-text gates for three dependency/staleness defects in
 * `Library/index.tsx` (quick 260827-t9c, closing residual review findings
 * WR-01, WR-05 and WR-09).
 *
 * Same reason as `connectedStoresParity.test.ts` and `libraryPipeline.test.ts`:
 * the `Frontend` jest project runs `testEnvironment: 'node'` with no jsdom, so
 * `Library` cannot be mounted and every assertion here reads the raw source
 * text instead -- following `connectedStoresParity.test.ts`'s idiom exactly,
 * including a NON-VACUITY assertion before every parity assertion.
 */
import { readFileSync } from 'graceful-fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

const LIBRARY_INDEX = join(__dirname, '..', 'index.tsx')

/**
 * Brace-counted region extraction, the same idiom as
 * `libraryPipeline.test.ts`'s `functionRegion` -- but this one also returns
 * where the closing brace landed, so the caller can go on to read the
 * `useCallback` dependency array that follows it.
 */
function functionRegion(
  source: string,
  startNeedle: string
): { body: string; endIdx: number } {
  const startIdx = source.indexOf(startNeedle)
  if (startIdx === -1) {
    throw new Error(`${startNeedle} not found`)
  }
  const braceStart = source.indexOf('{', startIdx)
  let depth = 0
  for (let i = braceStart; i < source.length; i++) {
    if (source[i] === '{') depth++
    if (source[i] === '}') {
      depth--
      if (depth === 0) {
        return { body: source.slice(braceStart + 1, i), endIdx: i }
      }
    }
  }
  throw new Error(`unterminated block for ${startNeedle}`)
}

/** Reads the `[...]` dependency array that follows a `useCallback` body. */
function extractDepsArray(source: string, afterIdx: number): string[] {
  const bracketStart = source.indexOf('[', afterIdx)
  const bracketEnd = source.indexOf(']', bracketStart)
  return source
    .slice(bracketStart + 1, bracketEnd)
    .split(',')
    .map((entry) => entry.trim())
    .filter((entry) => entry.length > 0)
}

/** `?.` carries no meaning for identity comparison here; neither does whitespace. */
function normalise(expression: string): string {
  return expression.replace(/\?\./g, '.').replace(/\s+/g, '')
}

/**
 * The nine identifiers the grid's read surface takes from component
 * props/state -- the four login gates (`epic.username`, `gog.username`,
 * `amazon.user_id`, `steam?.username`) plus
 * the five library sources each gate switches on (`epic.library`,
 * `gog.library`, `amazon.library`, `steam?.library`,
 * `sideloadedLibrary`).
 * Listed explicitly by name (not derived by parsing the body generically) so
 * that a future accidental deletion of one of these reads is caught by Test H
 * rather than silently shrinking the set the checker looks for.
 *
 * quick/260924-g7r, then debug/signed-out-installed-games-hidden -- that
 * surface is no longer ONE function. Only `sideloadedLibrary` is still read
 * directly inside `makeLibrary`; each store's gate and library moved up into
 * its own `<store>Visibility` memo (`epicVisibility`, `gogVisibility`,
 * `amazonVisibility`, `steamVisibility`), which `makeLibrary` then consumes as
 * a single value. The staleness invariant is unchanged in substance but now
 * spans a hop, so it is checked across ALL the regions plus the link between
 * them (Test K) rather than lowering this count -- a count that shrinks
 * whenever a read moves is a gate that gets weaker exactly when the code gets
 * more indirect.
 */
const KNOWN_READS = [
  'epic.username',
  'epic.library',
  'gog.username',
  'gog.library',
  'amazon.user_id',
  'amazon.library',
  'steam?.username',
  'steam?.library',
  'sideloadedLibrary'
]

/** The four per-store visibility memos `makeLibrary` consumes, in grid order. */
const VISIBILITY_MEMOS = [
  'epicVisibility',
  'gogVisibility',
  'amazonVisibility',
  'steamVisibility'
] as const

/** Which of `KNOWN_READS` actually appear in the given function body text. */
function readsPresentIn(body: string): string[] {
  const normalisedBody = normalise(body)
  return KNOWN_READS.filter((read) => normalisedBody.includes(normalise(read)))
}

describe("makeLibrary's dependency array is complete (WR-01)", () => {
  const source = stripSourceComments(readFileSync(LIBRARY_INDEX, 'utf-8'))
  const { body, endIdx } = functionRegion(
    source,
    'const makeLibrary = useCallback(() => {'
  )
  // The other half of the read surface. Extracted with the same brace-counting
  // helper, so a memo rewritten to an expression body
  // (`useMemo(() => resolveStoreVisibility({...}), [...])`) throws here rather
  // than silently capturing the object literal and reporting zero reads.
  const memos = VISIBILITY_MEMOS.map((name) => {
    const region = functionRegion(source, `const ${name} = useMemo(() => {`)
    return {
      name,
      body: region.body,
      deps: extractDepsArray(source, region.endIdx).map(normalise)
    }
  })
  const memoByName = (name: (typeof VISIBILITY_MEMOS)[number]) => {
    const found = memos.find((memo) => memo.name === name)
    if (found === undefined) throw new Error(`${name} memo not found`)
    return found
  }
  const allBodies = body + memos.map((memo) => memo.body).join('\n')
  const actualReads = readsPresentIn(allBodies).map(normalise)
  const declaredDeps = extractDepsArray(source, endIdx).map(normalise)

  /**
   * The WR-01 predicate, region by region: a read must be declared by the
   * hook that PERFORMS it. Taking the union of all the dep arrays instead
   * would pass a `makeLibrary` that reads `sideloadedLibrary` while only a
   * memo declares it -- which is precisely the staleness this file exists to
   * stop.
   */
  const missingFor = (
    libDeps: string[],
    memoDeps: Record<string, string[]>
  ): string[] => [
    ...readsPresentIn(body)
      .map(normalise)
      .filter((read) => !libDeps.includes(read)),
    ...memos.flatMap((memo) =>
      readsPresentIn(memo.body)
        .map(normalise)
        .filter((read) => !(memoDeps[memo.name] ?? []).includes(read))
    )
  ]
  const declaredMemoDeps = Object.fromEntries(
    memos.map((memo) => [memo.name, memo.deps])
  )

  it('Test H (non-vacuity): the extracted read set has exactly 9 members and contains epic.username', () => {
    // Without this, a body that had lost every one of these reads (e.g. a
    // future refactor that inlined the gates elsewhere) would make Test G
    // vacuously green -- `[].every(...)` is `true` -- the exact fail-open
    // shape this project has hit before.
    expect(actualReads).toHaveLength(9)
    expect(actualReads).toContain(normalise('epic.username'))
  })

  it('Test H2 (non-vacuity of the split): each store gate and library lives in its own memo, not in makeLibrary', () => {
    // Pins WHERE each half sits. Without it, Test H's 9 could be satisfied
    // by the reads drifting back into `makeLibrary` while the memos
    // contributed nothing -- leaving the memo half of Test G vacuous.
    expect(readsPresentIn(memoByName('epicVisibility').body).sort()).toEqual(
      ['epic.library', 'epic.username'].sort()
    )
    expect(readsPresentIn(memoByName('gogVisibility').body).sort()).toEqual(
      ['gog.library', 'gog.username'].sort()
    )
    expect(readsPresentIn(memoByName('amazonVisibility').body).sort()).toEqual(
      ['amazon.library', 'amazon.user_id'].sort()
    )
    expect(readsPresentIn(memoByName('steamVisibility').body).sort()).toEqual(
      ['steam?.library', 'steam?.username'].sort()
    )
    expect(readsPresentIn(body)).toEqual(['sideloadedLibrary'])
  })

  it('Test G: every identifier the grid reads is declared by the hook that reads it', () => {
    // Failing assertion against pre-fix code: before this task there was no
    // useCallback at all, and the libraryUnion memo listed only some of the
    // nine -- this test reported the missing login-gate identifiers by
    // name. It is green now because each hook declares everything it reads.
    expect(missingFor(declaredDeps, declaredMemoDeps)).toEqual([])
  })

  it('Test K: makeLibrary consumes every visibility memo AND declares each as a dependency', () => {
    // The hop itself. Both halves can declare their own reads correctly and
    // the grid still goes stale if `makeLibrary` closes over a memo without
    // listing it -- the memo would recompute on a sign-out or a sync-status
    // change while the grid kept the previous slice, which looks exactly like
    // the bug debug/steam-library-shows-logged-out fixed.
    for (const name of VISIBILITY_MEMOS) {
      expect(normalise(body)).toContain(`${name}.`)
      expect(declaredDeps).toContain(name)
    }
  })

  it.each([
    ['epicVisibility', 'epic.username'],
    ['gogVisibility', 'gog.username'],
    ['amazonVisibility', 'amazon.user_id'],
    ['steamVisibility', 'steam?.username'],
    ['epicVisibility', 'epic.library'],
    ['gogVisibility', 'gog.library'],
    ['amazonVisibility', 'amazon.library'],
    ['steamVisibility', 'steam?.library']
  ] as const)(
    'Test I (known-bad): a %s dependency list missing %s is caught, proving the predicate can fail independently of the current file',
    (memoName, read) => {
      // Each memo needs its own red-proof, or a bug that made `missingFor`
      // return [] for one region would leave Test G green over an undefended
      // memo.
      const knownBad = {
        ...declaredMemoDeps,
        [memoName]: memoByName(memoName).deps.filter(
          (dep) => dep !== normalise(read)
        )
      }
      expect(missingFor(declaredDeps, knownBad)).toEqual([normalise(read)])
    }
  )

  it('Test I3 (known-bad, makeLibrary half): a makeLibrary dependency list missing sideloadedLibrary is caught', () => {
    const knownBadDeps = declaredDeps.filter(
      (dep) => dep !== normalise('sideloadedLibrary')
    )
    expect(missingFor(knownBadDeps, declaredMemoDeps)).toEqual([
      normalise('sideloadedLibrary')
    ])
  })
})

describe('recentAppNames refreshes on handleRecentGamesChanged, not just at mount (WR-05)', () => {
  const source = readFileSync(LIBRARY_INDEX, 'utf-8')

  it('Test J: subscribes to handleRecentGamesChanged and holds recentAppNames as refreshable state', () => {
    expect(source).toMatch(/handleRecentGamesChanged/)
    expect(source).toMatch(/setRecentAppNames/)
  })

  it('Test J (non-vacuity): a known-bad copy with both identifiers stripped fails the same assertion', () => {
    const knownBad = source
      .replace(/handleRecentGamesChanged/g, '')
      .replace(/setRecentAppNames/g, '')
    expect(knownBad).not.toMatch(/handleRecentGamesChanged/)
    expect(knownBad).not.toMatch(/setRecentAppNames/)
  })
})

describe('a stale currentCollection is detected and cleared (WR-09 wiring)', () => {
  const source = readFileSync(LIBRARY_INDEX, 'utf-8')

  it('Test L: calls collectionIsStale( and clears the persisted selection with setCurrentCollectionPersisted(null)', () => {
    // A behavioural unit test of collectionIsStale itself (engineWiring.test.ts
    // Test K) passes trivially and proves nothing about an effect actually
    // being mounted in Library/index.tsx -- this pairs with it.
    expect(source).toMatch(/collectionIsStale\(/)
    expect(source).toMatch(/setCurrentCollectionPersisted\(null\)/)
  })

  it('Test L (non-vacuity): a known-bad copy with both call sites stripped fails the same assertion', () => {
    const knownBad = source
      .replace(/collectionIsStale\(/g, '')
      .replace(/setCurrentCollectionPersisted\(null\)/g, '')
    expect(knownBad).not.toMatch(/collectionIsStale\(/)
    expect(knownBad).not.toMatch(/setCurrentCollectionPersisted\(null\)/)
  })
})
