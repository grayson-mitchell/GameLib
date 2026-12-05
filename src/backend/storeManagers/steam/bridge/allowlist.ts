/**
 * Phase 24 Plan 03 (R4) -- the bridge-eligibility allowlist (D-01/D-02): a
 * bundled JSON file, curated by hand, keyed by AppID, deciding which
 * Windows-only Steam titles route through the out-of-process steam_api
 * bridge instead of the Phase 17/22 bottled-Steam fallback.
 *
 * Phase 51 Plan 03 (ROADMAP sub-decision 3 / D-51-08) bumped the schema to
 * `version: 2`: the static list stops being the sole routing input (it is
 * demoted to `seed`, one input of 51-07's composed `SteamBridgeRouteVerdict`).
 * `version: 1` is no longer accepted at all -- there is no
 * discriminated-union fallback; a stale-schema bundled asset throws at load
 * exactly like any other malformed one.
 *
 * Quick 261205-ugd retired the bundled known-bad list (user decision
 * 2026-12-05: each Windows title is play-verified into seed, given a known
 * fix, or filed as a debug todo). drm-wrapped now comes only from the scan's
 * CEG verdict or a known fix's `drm: "ceg"`, resolved in route.rs.
 *
 * Follows the EXACT `crossoverIndexSchema` precedent
 * (`src/backend/crossover_index/schema.ts`): a `version: z.literal(2)` guard
 * + a bounded array schema, parsed once at module load. Unlike the
 * 1000+-entry CrossOver index, `seed` is small and developer-curated
 * (`.min(1)`, not `.min(1000)`). A malformed entry (missing `appId`, wrong
 * `version`, etc.) throws AT LOAD, fail-loud, rather than silently dropping
 * (T-24-05 mitigation). This is a deliberate posture: the allowlist is a
 * trust boundary that drives a routing decision, and a curated/reviewed list
 * should never partially degrade -- either the whole bundled asset is
 * well-formed, or GameLib fails to start with a clear error. The schema is a
 * non-strict object, so an unknown top-level key is stripped, the same
 * tolerance serde gives the Rust readers.
 *
 * `has(appId)` is the seed-membership lookup (used by 24-08's
 * `isBridgeEligible()` until 51-09 replaces its sole caller with the
 * composed verdict). It numeric-guards `appId` with the SAME `NUMERIC_APP_ID`
 * regex used project-wide (`bottle.ts:826`, `clientSetup.ts:40`) BEFORE
 * lookup (T-24-07 mitigation) -- a non-numeric appId returns false, never
 * throws. Only the bundled JSON itself is a fail-loud boundary; a bad
 * caller-supplied appId at the IPC-adjacent lookup boundary must never crash
 * the routing decision.
 */

import { z } from 'zod'
// Static JSON import (tsconfig `resolveJsonModule: true`) so the curated
// allowlist is INLINED into the main-process bundle by rollup. The prior
// `readFileSync(join(__dirname, 'bridge-allowlist.json'))` broke at runtime:
// electron-vite emits the main process as build/main/chunks/index-*.js and
// does NOT copy the sibling .json next to the compiled chunk, so __dirname
// resolution threw ENOENT and crashed startup. A static import guarantees the
// data is present in the bundle while preserving the fail-loud `.parse()`
// posture below (a malformed asset still throws at module load).
import bridgeAllowlistJson from './bridge-allowlist.json'
import { NUMERIC_APP_ID } from '../gameConstants'

// Pattern repeated verbatim across bottle.ts:826, clientSetup.ts:40 -- reuse
// the SAME regex value/name, do not redefine a divergent one.

const allowlistEntrySchema = z.object({
  appId: z.string().regex(NUMERIC_APP_ID),
  title: z.string().min(1),
  note: z.string().optional()
})

// playVerified: a live gate observed the title reach a playable state through
// the bridge. Seed membership alone only means "routes to the bridge without a
// notice" -- it is NOT a claim that the title runs. Seed entries only.
const playVerifiedSchema = z.object({
  evidence: z.string().min(1),
  date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/)
})

const seedEntrySchema = allowlistEntrySchema.extend({
  playVerified: playVerifiedSchema.optional()
})

export const bridgeAllowlistSchema = z.object({
  version: z.literal(2),
  seed: z.array(seedEntrySchema).min(1)
})

// Not exported: verified to have no importer anywhere -- not in any tracked .ts/.tsx
// file (`pnpm find-deadcode` / ts-prune flagged the previously-exported form as an
// over-broad `export` keyword).
type BridgeAllowlist = z.infer<typeof bridgeAllowlistSchema>

function loadBridgeAllowlist(): BridgeAllowlist {
  // `.parse()` -- deliberately NOT the non-throwing parse variant -- a
  // malformed bundled allowlist must throw at module load (fail-loud, D-02's
  // curated/reviewed posture), not be silently swallowed into an
  // empty/partial list.
  return bridgeAllowlistSchema.parse(bridgeAllowlistJson)
}

const bridgeAllowlistData = loadBridgeAllowlist()

// Built once from the bundled table at module load and never mutated: frozen constants (D-66.3-09).
const seedAppIds: readonly string[] = Object.freeze(
  bridgeAllowlistData.seed.map((game) => game.appId)
)

export const bridgeAllowlist = {
  /** Every seed app id, for handing the allowlist to the Rust Refresh as data (Phase 79). */
  seedIds(): string[] {
    return [...seedAppIds]
  },

  /**
   * Returns true iff `appId` is present in the bundled, zod-validated
   * `seed` list (D-51-08: seed membership only -- NOT the composed
   * bridge-vs-bottle verdict; 51-07 composes that from this plus the
   * persisted scan verdict). Numeric-guarded
   * (T-24-07) -- a non-numeric appId returns false, never throws, so a
   * malformed IPC-adjacent appId can never crash the routing decision.
   */
  has(appId: string): boolean {
    if (!NUMERIC_APP_ID.test(appId)) {
      return false
    }
    return seedAppIds.includes(appId)
  }
}
