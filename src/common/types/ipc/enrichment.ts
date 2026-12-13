import { z } from 'zod'

import type { RunsForMeState } from '../../runsForMe'
import { nonEmptyString, runnerArg, type InvokeFns } from './schemaTypes'

const noArgs = z.tuple([])

// Search terms and ids drive outbound network requests (T-67-51), so every string is bounded.
const appName = nonEmptyString(256)

// Renderer-constructed, so strict. Quick 261029-mkz: per-game "Runs for me" override.
const runsForMePayload = z.strictObject({
  appName,
  runner: runnerArg(),
  on: z.boolean()
})

export const enrichmentAsyncArgs = {
  // Phase 88 (88-08, D-19): `getKnownFixes` and `getGamelibFixStatus` are native `knownfix` channels
  // (`nativeChannels.json`), so they have no zod entry here; their bounds live in the Rust decode.
  getRunsForMeMap: noArgs,
  setRunsForMe: z.tuple([runsForMePayload]),
  // Phase 19 (Plan 06): bulk CrossOver-rating resolver (D-11/D-16).
  getCrossoverIndex: noArgs
  // Phase 92.1 (92.1-04, D-21): `getGogDiscounts` is a native `gog` channel (`nativeChannels.json`); its bounds live in the Rust
  // decode (a strict locale object and two optional booleans).
  // Phase 86 (86-15, D-17): the five `steamgriddb.*` channels are native `info` channels
  // (`nativeChannels.json`), and so is `getWikiGameInfo` (86-22); their bounds live in the Rust decode. So are the five ITAD channels (86-16): `searchStores`, `getStoreSearchDeals`, `getItadSteamGids`,
  // `itad.getKeyStatus` and `itad.setApiKey`.
}

interface EnrichmentAsyncReturns {
  getRunsForMeMap: Promise<Record<string, RunsForMeState>>
  setRunsForMe: Promise<Record<string, RunsForMeState>>
  // `number` = matched rating, `null` = eligible & consulted with no record, key-absent =
  // never looked up (ineligible under the D-02 gate).
  getCrossoverIndex: Promise<Record<string, number | null>>
}

export type EnrichmentAsync = InvokeFns<
  typeof enrichmentAsyncArgs,
  EnrichmentAsyncReturns
>
