import { readFileSync } from 'graceful-fs'
import { join } from 'path'
import { defined } from '../../__tests__/fixtures/indexed'

/**
 * Threat T-34.11-12 (Spoofing) / review WR-03.
 *
 * `connectedStores` decides which rows the Store facet renders; `makeLibrary`
 * decides which store's games reach the grid. The registered mitigation for
 * T-34.11-12 is that the two use *the same* login gates -- so the panel cannot
 * advertise a store whose games are absent. That parity IS the control, and it
 * was false for exactly one store: `connectedStores` read `amazon.username`
 * while `makeLibrary` read `amazon.user_id`, so a username-without-user_id
 * account got an Amazon row over a grid with no Amazon games -- the
 * permanently-0 row that T-34.11-12 and T-34.11-19 both exist to prevent.
 *
 * This is a SOURCE gate because it has to be: every jest project here is
 * `testEnvironment: 'node'` -- no jsdom, no `@testing-library/react` -- so the
 * memo cannot be rendered and the invariant can only be read out of the text.
 *
 * A comment claiming parity is what shipped the defect. This asserts it.
 *
 * quick/260924-g7r -- a SECOND failure mode this file has now seen, distinct
 * from the Amazon one above: a matching PAIR of gate expressions can still be
 * wrong when one site applies an extra filter the text comparison cannot see.
 * That was the state after debug/steam-library-shows-logged-out:
 * `showSteam = !!steam?.username` matched the panel's `steam?.username`
 * exactly, while the grid's real decision was
 * `showSteam && selectVisibleSteamLibrary(...)` -- and the second term is
 * invisible to a string compare, so this gate stayed green while the
 * invariant it names had got weaker. That is why the Steam gate is now
 * pinned to the resolver-derived value BY NAME below, not just compared for
 * equality with its sibling. The OUTCOME half of the invariant -- that a
 * `'failed'` session with the row shown always has non-empty games -- lives
 * in `steamLibraryVisibility.test.ts`, because this file reads text and
 * cannot evaluate anything (no jsdom in any jest project here).
 */

const LIBRARY_INDEX = join(__dirname, '..', 'index.tsx')

/**
 * `sideload` is pushed unconditionally and has no `makeLibrary` login gate --
 * local games need no account. Excluded BY NAME so that a future store which
 * loses its gate cannot silently inherit the exemption.
 */
const UNGATED_STORES = new Set(['sideload'])

/** `makeLibrary`'s `show<Name>` locals, mapped to the facet value they gate. */
const SHOW_LOCAL_TO_STORE: Record<string, string> = {
  Epic: 'legendary',
  Gog: 'gog',
  Amazon: 'nile',
  Steam: 'steam'
}

/**
 * Strip the differences that carry no meaning: `!!` coercion (present in
 * `makeLibrary`, absent in an `if (...)` test) and all whitespace. What
 * survives is the accessor chain, which is the thing that must match.
 */
function normalise(expression: string): string {
  return expression.replace(/!!/g, '').replace(/\s+/g, '')
}

/** store -> gate expression, read from `connectedStores`'s `if` statements. */
function readConnectedStoreGates(source: string): Record<string, string> {
  const gates: Record<string, string> = {}
  const pattern = /if\s*\((.+?)\)\s*stores\.push\('([a-z]+)'\)/g
  let match = pattern.exec(source)
  while (match !== null) {
    gates[defined(match[2], 'store capture group')] = normalise(
      defined(match[1], 'gate capture group')
    )
    match = pattern.exec(source)
  }
  return gates
}

/** store -> gate expression, read from `makeLibrary`'s `show*` declarations. */
function readMakeLibraryGates(source: string): Record<string, string> {
  const gates: Record<string, string> = {}
  const pattern = /const\s+show([A-Z][a-zA-Z]*)\s*=\s*(.+)/g
  let match = pattern.exec(source)
  while (match !== null) {
    const store =
      SHOW_LOCAL_TO_STORE[defined(match[1], 'show-name capture group')]
    if (store !== undefined) {
      gates[store] = normalise(defined(match[2], 'gate capture group'))
    }
    match = pattern.exec(source)
  }
  return gates
}

/** The mismatching stores, as `store: panelGate !== libraryGate` strings. */
function parityMismatches(source: string): string[] {
  const panel = readConnectedStoreGates(source)
  const library = readMakeLibraryGates(source)
  return Object.keys(panel)
    .filter((store) => !UNGATED_STORES.has(store))
    .filter((store) => panel[store] !== library[store])
    .map((store) => `${store}: ${panel[store]} !== ${library[store]}`)
}

describe('connectedStores and makeLibrary gate every store identically (T-34.11-12 / WR-03)', () => {
  const source = readFileSync(LIBRARY_INDEX, 'utf-8')

  it('finds four gated stores in each region -- the comparison is not empty-vs-empty', () => {
    const panel = readConnectedStoreGates(source)
    const library = readMakeLibraryGates(source)

    // Without this, deleting `connectedStores` outright would turn the parity
    // assertion below green: `[].filter(...)` is `[]`. Non-vacuity first.
    expect(
      Object.keys(panel)
        .filter((store) => !UNGATED_STORES.has(store))
        .sort()
    ).toEqual(['gog', 'legendary', 'nile', 'steam'])
    expect(Object.keys(library).sort()).toEqual([
      'gog',
      'legendary',
      'nile',
      'steam'
    ])
  })

  it('agrees on every gated store', () => {
    expect(parityMismatches(source)).toEqual([])
  })

  it.each([
    ['legendary', 'epicVisibility.storeConnected'],
    ['gog', 'gogVisibility.storeConnected'],
    ['nile', 'amazonVisibility.storeConnected']
  ])(
    'reads %s as %s at BOTH sites, not a bare account identity',
    (store, expected) => {
      // debug/signed-out-installed-games-hidden. Stated separately from the
      // generic parity assertion because "they match" would also be satisfied
      // by a regression of BOTH sites back to a bare `epic.username` /
      // `gog.username` / `amazon.user_id` read -- the two would still agree
      // textually while a signed-out store hid its installed games and lost
      // its Store row. Pinning the resolver-derived value by name forecloses
      // that direction, as it does for Steam below.
      expect(readConnectedStoreGates(source)[store]).toBe(expected)
      expect(readMakeLibraryGates(source)[store]).toBe(expected)
    }
  )

  it.each([
    ['epicVisibility', 'epic.library', 'epic.username'],
    ['gogVisibility', 'gog.library', 'gog.username'],
    // Operator decision 2026-08-25 (review WR-03): Amazon's identity is
    // `user_id`, never `username` -- the Amazon half of the old parity pin,
    // kept now that the identity lives in the resolver call.
    ['amazonVisibility', 'amazon.library', 'amazon.user_id']
  ])('%s resolves over %s with signedIn = !!%s', (name, library, identity) => {
    const call = new RegExp(
      `const\\s+${name}\\s*=\\s*useMemo\\(([\\s\\S]*?)\\[[^\\]]*\\]\\s*\\)`
    ).exec(source)
    expect(call).not.toBeNull()
    expect(normalise(defined(call?.[1], 'memo body'))).toContain(
      normalise(
        `resolveStoreVisibility({library:${library},signedIn:!!${identity}})`
      )
    )
  })

  it('reads Steam as steamVisibility.storeConnected at BOTH sites, not username alone', () => {
    // quick/260924-g7r. Stated separately from the generic parity assertion
    // for the same reason as the Amazon test above: "they match" would also
    // be satisfied by a regression of BOTH sites back to a bare
    // `steam?.username` read -- the two would still agree textually, and the
    // permanently-0-row defect (T-34.11-12) would reopen with this gate still
    // green. Pinning the value by name is what forecloses that direction.
    expect(readConnectedStoreGates(source)['steam']).toBe(
      'steamVisibility.storeConnected'
    )
    expect(readMakeLibraryGates(source)['steam']).toBe(
      'steamVisibility.storeConnected'
    )
  })

  /**
   * RED-PROOF. An assertion that has never been observed failing is worth
   * nothing -- T-34.11-26 registers exactly this, and F-34.10-08 recorded a
   * pattern that could never match returning 0 for a file that DID carry the
   * defect. The specimen below is the real source with the pre-fix expression
   * put back, so it exercises the same parser against known-bad input.
   */
  describe('the checker convicts the pre-fix source (red-proof)', () => {
    const preFixSpecimen = source.replace(
      "if (amazonVisibility.storeConnected) stores.push('nile')",
      "if (amazon.username) stores.push('nile')"
    )

    it('the specimen actually differs from the fixed source', () => {
      // Guards against the replace() silently no-op'ing after a refactor,
      // which would make every assertion below vacuous.
      expect(preFixSpecimen).not.toBe(source)
    })

    it('reports nile as a mismatch, naming both sides', () => {
      expect(parityMismatches(preFixSpecimen)).toEqual([
        'nile: amazon.username !== amazonVisibility.storeConnected'
      ])
    })

    it('still reports the other stores as agreeing', () => {
      // Proves the checker is discriminating, not just always-failing.
      expect(parityMismatches(preFixSpecimen)).toHaveLength(1)
    })

    it('a regression of BOTH sites to a bare identity read agrees textually but is no longer the pinned value', () => {
      // The direction the parity comparison alone cannot see: both sites back
      // on `epic.username`. They match each other, and only the by-name pin
      // above convicts them.
      const bothBare = source
        .replace(
          "if (epicVisibility.storeConnected) stores.push('legendary')",
          "if (epic.username) stores.push('legendary')"
        )
        .replace(
          'const showEpic = epicVisibility.storeConnected',
          'const showEpic = !!epic.username'
        )
      expect(bothBare).not.toBe(source)
      expect(parityMismatches(bothBare)).toEqual([])
      expect(readConnectedStoreGates(bothBare)['legendary']).toBe(
        'epic.username'
      )
      expect(readConnectedStoreGates(bothBare)['legendary']).not.toBe(
        'epicVisibility.storeConnected'
      )
    })
  })
})
