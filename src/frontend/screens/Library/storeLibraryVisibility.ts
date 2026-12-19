/**
 * debug/signed-out-installed-games-hidden -- the executable form of the Games
 * grid's visibility decision for Epic (legendary), GOG and Amazon (nile): the
 * same split `steamLibraryVisibility.ts` already makes for Steam, minus the
 * Steam-only sync-status term.
 *
 * WHY this is a standalone, zero-runtime-import module rather than logic
 * inlined in `Library/index.tsx`: that file's first line is
 * `import './index.css'`, and this repo's Frontend jest project has no jsdom
 * and no CSS transform, so a test cannot import anything from `index.tsx`.
 * `steamLibraryVisibility.ts` and `librarySyncIndicator.ts` are extracted for
 * the same reason.
 *
 * The defect this module exists to kill (`Library/index.tsx`, before the fix):
 *
 *   const showEpic = !!epic.username
 *   const epicLibrary = showEpic ? epic.library : []
 *
 * and, in the Store facet panel, `if (epic.username) stores.push('legendary')`.
 * Both read the account identity and nothing else, so signing out hid every
 * game of the store -- installed ones too -- and removed its Store row.
 * Installed titles need no account to be real: the install is on local disk and
 * the game launches without a session. Only the owned-but-not-installed half
 * (the "online collection", whose Install button needs the account) depends on
 * being signed in.
 *
 * The split this module enforces, identical to Steam's:
 *
 *  - SIGNED IN: the whole cached library, and the store row, even over an
 *    empty library (a connected account whose library has not loaded yet still
 *    shows a 0 row, as every connected store did before this change; a refresh
 *    can still fill it).
 *  - SIGNED OUT: installed titles only, and the store row exactly when there is
 *    at least one of them to show -- threat T-34.11-12 (no Store row over a
 *    grid with zero games of that store) holds, because the row and the games
 *    both come from this one resolver call.
 *
 * THE DATA SIDE is not in this file: the library array can only be filtered if
 * the installed entries are still in it after a sign-out. The three backends
 * therefore keep the installed entries of their persisted library cache when
 * they sign out (the `keepInstalled` cache clear of the Rust `gamelib-gog` and
 * `gamelib-nile` sign-outs, `credential_cleanup` in the Rust `gamelib-legendary`
 * crate for Epic), and the frontend sign-out actions keep them in the in-memory array
 * (`keepInstalledRunnerLibrary`).
 */

/**
 * The only field of a library entry this decision reads. Deliberately
 * structural rather than `GameInfo`, so a test can state its fixtures as the
 * one bit that matters; the generic below keeps the real call site's
 * `GameInfo[]` in and `GameInfo[]` out.
 */
export interface StoreVisibilityGame {
  is_installed: boolean
}

export interface StoreLibraryVisibilityInput<
  TGame extends StoreVisibilityGame
> {
  /** The store's cached library, exactly as held in global state. */
  library: TGame[]
  /**
   * Whether the store has an account identity: `!!epic.username`,
   * `!!gog.username` or `!!amazon.user_id` at the call site. (Amazon is keyed
   * on `user_id`, not `username`; operator decision 2026-08-25, review WR-03.)
   */
  signedIn: boolean
}

/** The pair `resolveStoreVisibility` hands back to each call site. */
interface StoreVisibility<TGame extends StoreVisibilityGame> {
  /** The Games grid slice for this store. */
  games: TGame[]
  /** Whether the Store facet panel should render a row for this store at all. */
  storeConnected: boolean
}

/**
 * Returns the store's entries the Games grid should render and whether the
 * Store facet panel should list the store.
 *
 * `storeConnected` is the single value both `connectedStores` and `makeLibrary`
 * read, so the panel and the grid cannot drift apart (T-34.11-12); the source
 * parity gate `connectedStoresParity.test.ts` pins that both read it by name.
 */
export function resolveStoreVisibility<TGame extends StoreVisibilityGame>(
  input: StoreLibraryVisibilityInput<TGame>
): StoreVisibility<TGame> {
  if (input.signedIn) {
    return { games: input.library, storeConnected: true }
  }
  const games = input.library.filter((game) => game.is_installed)
  return { games, storeConnected: games.length > 0 }
}
