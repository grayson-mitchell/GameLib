/**
 * Phase 49 (49-04, R2 concurrency edge, RESEARCH Pattern 6 / Pitfall 5): the
 * per-store session-epoch fence.
 *
 * A probe captures its store's epoch at start; `applySignInVerdict` compares it
 * before any latch and refuses to write if it moved. The epoch is bumped on
 * every sign-in success and every sign-out (the 49-05 / 49-06 call sites, via
 * `noteSignInSucceeded` / `noteSignedOut`), so a probe that began before a
 * sign-in finished can never re-set `expired` on the fresh session
 * (T-49-10). Same shape as `cacheEpoch` in keyringTokenStore.ts
 * (T-34.5-G6-14).
 *
 * 92.1-12: GOG's session counter is Rust's (`gamelib-gog` `auth::credentials::epoch`, moved by a login and a sign-out). The TS
 * counter above still moves with every sign-in and sign-out frame Rust sends (the same events), which fences a probe that
 * is in flight; `observeExternal` adds the epoch the probe itself answered, so a verdict from an older Rust session is
 * refused too and the two counters cannot disagree about which session a verdict belongs to.
 *
 * Holds counters only -- never a value, never a secret. A leaf module on
 * purpose: its one import is a type, so anything may import it without a cycle.
 *
 * Sidecar exit contract: plain memory, no timer, watcher, socket or child.
 */
import type { SignInStore } from 'common/signInState'

export interface SignInEpochs {
  capture(store: SignInStore): number
  isCurrent(store: SignInStore, epoch: number): boolean
  bump(store: SignInStore): void
  /**
   * A store whose session counter lives in Rust (GOG, 92.1-12): records the epoch a probe answered and says whether it is
   * current, that is not older than the newest one already seen for the store. A `false` verdict began under a session
   * a later answer has already replaced and must write nothing. Nothing is recorded for an older epoch.
   */
  observeExternal(store: SignInStore, epoch: number): boolean
}

/**
 * One instance per boot (D-05, D-66.3-13), shared by every store's user module, the probe pass and
 * the verdict, so a capture taken by one is fenced by a bump from another. Two instances never
 * share counters.
 */
export function createSignInEpochs(): SignInEpochs {
  const epochs: Record<SignInStore, number> = {
    legendary: 0,
    gog: 0,
    nile: 0,
    humble: 0,
    steam: 0
  }
  // The newest Rust-owned epoch each store's probe has answered (GOG only, 92.1-12); absent until one has.
  const external: Partial<Record<SignInStore, number>> = {}
  return {
    capture: (store) => epochs[store],
    isCurrent: (store, epoch) => epochs[store] === epoch,
    bump: (store) => {
      epochs[store] += 1
    },
    observeExternal: (store, epoch) => {
      const newest = external[store]
      if (newest !== undefined && epoch < newest) return false
      external[store] = epoch
      return true
    }
  }
}
