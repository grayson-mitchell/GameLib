import { RUST_INFO_WIKI_CACHE_CLEAR } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * Wiki game info lives in Rust (Phase 86, `gamelib-info` `wiki`): the PCGamingWiki, Apple Gaming Wiki,
 * ProtonDB, Steam Deck, CodeWeavers, GamesDB, HowLongToBeat and umu sources, the 30 day cache and its
 * staleness rules. This module is the only TS path to it; the schedule in `infoShimSchedule.test.ts`
 * pins each function to one typed call and the phase that deletes it. Each resolves `unknown`, because
 * the transport is untyped; the caller states the shape it reads.
 *
 * The umu id lookup lives in Rust (Phase 86, `gamelib-info` `wiki::umu`). Its TS shim (`getUmuId`) went in 92.3-20: its one caller,
 * `storeManagerCommon/umuGameId.ts`, was deleted with the Amazon TypeScript (92.3-18).
 */

/**
 * Empties the wiki game info cache (`clearCache`'s wiki family; the umu id cache is another store and
 * is left alone, as in the TS). Resolves `unknown`: `null`; rejects with the text of what failed.
 */
export async function clearWikiGameInfoCache(
  deps: RustInvokeDeps
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_INFO_WIKI_CACHE_CLEAR, [{}])
}
