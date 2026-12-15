import {
  resolveStoreVisibility,
  StoreVisibilityGame
} from '../storeLibraryVisibility'

/**
 * debug/signed-out-installed-games-hidden -- regression gate.
 *
 * The shipped defect: the Games grid gated Epic, GOG and Amazon on the account
 * identity alone, so signing out of one hid every game of that store --
 * installed ones, which need no session, included -- and removed its row from
 * the Store filter. Steam already kept its installed games
 * (`steamLibraryVisibility.ts`); this resolver is that decision generalised.
 *
 * See `storeLibraryVisibility.ts`'s header for why the decision lives in its
 * own module (no jsdom, no CSS transform in the Frontend jest project).
 */

interface Fixture extends StoreVisibilityGame {
  app_name: string
}

const INSTALLED_A: Fixture = { app_name: 'installed-a', is_installed: true }
const INSTALLED_B: Fixture = { app_name: 'installed-b', is_installed: true }
const OWNED_A: Fixture = { app_name: 'owned-a', is_installed: false }
const OWNED_B: Fixture = { app_name: 'owned-b', is_installed: false }

/**
 * Interleaved on purpose: installed and not-installed alternate, so a filter
 * that accidentally slices a contiguous range rather than testing each entry
 * cannot pass.
 */
const LIBRARY: Fixture[] = [OWNED_A, INSTALLED_A, OWNED_B, INSTALLED_B]

const names = (games: Fixture[]) => games.map((game) => game.app_name)

describe('resolveStoreVisibility -- signed in', () => {
  it('shows the whole library, installed and not installed, and the store row', () => {
    const result = resolveStoreVisibility({ library: LIBRARY, signedIn: true })
    expect(names(result.games)).toEqual([
      'owned-a',
      'installed-a',
      'owned-b',
      'installed-b'
    ])
    expect(result.storeConnected).toBe(true)
  })

  it('keeps the store row over an empty library: a connected account that has not loaded yet is not a permanent 0 (a refresh can fill it)', () => {
    const result = resolveStoreVisibility({ library: [], signedIn: true })
    expect(result.games).toEqual([])
    expect(result.storeConnected).toBe(true)
  })

  it('hands back the very array it was given (no copy per render)', () => {
    const result = resolveStoreVisibility({ library: LIBRARY, signedIn: true })
    expect(result.games).toBe(LIBRARY)
  })
})

describe('resolveStoreVisibility -- signed out', () => {
  it('keeps the installed games and drops the owned-but-not-installed ones', () => {
    const result = resolveStoreVisibility({ library: LIBRARY, signedIn: false })
    expect(names(result.games)).toEqual(['installed-a', 'installed-b'])
  })

  it('lists the store while at least one installed game remains', () => {
    expect(
      resolveStoreVisibility({ library: LIBRARY, signedIn: false })
        .storeConnected
    ).toBe(true)
    expect(
      resolveStoreVisibility({ library: [INSTALLED_A], signedIn: false })
        .storeConnected
    ).toBe(true)
  })

  it('does NOT list the store when no installed game remains (T-34.11-12: no Store row over zero games)', () => {
    for (const library of [[], [OWNED_A, OWNED_B]]) {
      const result = resolveStoreVisibility({ library, signedIn: false })
      expect(result.games).toEqual([])
      expect(result.storeConnected).toBe(false)
    }
  })
})

describe('resolveStoreVisibility -- the invariant the Store panel relies on', () => {
  it('storeConnected is true exactly when the store contributes a row it can fill or games it shows, for every input', () => {
    const libraries: Fixture[][] = [
      [],
      [OWNED_A],
      [INSTALLED_A],
      LIBRARY,
      [OWNED_A, OWNED_B],
      [INSTALLED_A, INSTALLED_B]
    ]
    for (const library of libraries) {
      for (const signedIn of [true, false]) {
        const result = resolveStoreVisibility({ library, signedIn })
        // No Store row over a grid with zero games of that store, except a
        // connected account whose library simply has not arrived.
        if (result.storeConnected && result.games.length === 0) {
          expect(signedIn).toBe(true)
        }
        // And never games without their row.
        if (result.games.length > 0) {
          expect(result.storeConnected).toBe(true)
        }
      }
    }
  })

  it('never leaks a not-installed game while signed out, whatever the library order', () => {
    const reversed = [...LIBRARY].reverse()
    const result = resolveStoreVisibility({
      library: reversed,
      signedIn: false
    })
    expect(result.games.every((game) => game.is_installed)).toBe(true)
  })
})
