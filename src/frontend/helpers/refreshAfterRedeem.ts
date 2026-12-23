import useLibraryState from '../state/libraryState'

/**
 * A Steam-key redeem succeeds against Steam's servers, but the Mac read of the
 * owned set comes from the running Steam client, which can pick the new
 * licence up a few seconds after the redeem answers. One refresh straight
 * after the redeem can therefore return the old set, leaving the new game
 * missing until a manual Refresh. Refresh, and while the Steam library has not
 * grown, wait and refresh again — bounded and in the background, so a redeem that adds no game row
 * (DLC, an already-owned package) costs a few extra reads and no more.
 */
export const REDEEM_REFRESH_DELAYS_MS = [3000, 6000, 10000]

export async function refreshLibraryAfterRedeem(
  delaysMs: number[] = REDEEM_REFRESH_DELAYS_MS
): Promise<void> {
  const steamCount = () => useLibraryState.getState().steamLibrary.length
  const before = steamCount()
  const refresh = () =>
    useLibraryState
      .getState()
      .refreshLibrary({ library: 'steam', origin: 'redeem-steam-key' })

  // The first refresh is awaited (callers show the result); the retries run on
  // their own so a redeem that adds no game row never holds a spinner.
  await refresh()
  void (async () => {
    for (const delay of delaysMs) {
      if (steamCount() > before) return
      await new Promise((resolve) => setTimeout(resolve, delay))
      await refresh()
    }
  })()
}
