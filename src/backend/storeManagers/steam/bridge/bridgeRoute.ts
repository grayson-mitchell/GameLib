/**
 * The bridge route's notice reasons. The route resolver (`resolveBridgeRoute`, the single routing brain of
 * Phase 51 Plan 07) moved to Rust in 90.2-15 and its TypeScript was deleted in 95-14 with the TS shim
 * coverage tables it read; the route is `gamelib-steambridge`'s now, held by its route golden.
 *
 * D-17 pin carried forward: the route composes ONLY the platform-derived eligibility -- it never reads the
 * D-17 persisted "forced Windows via bottle" verdict, which belongs to a DIFFERENT bottle root (the Phase 17
 * `GameLibSteam` bottle, not the Phase 24 `GameLibSteamBridge` bottle). This module still carries no
 * forced-bottle token and no store import; its test pins that.
 */

import type { SteamBridgeRouteReason } from 'common/types/steam'

/** D-51-08/11/13: the subset of `SteamBridgeRouteReason` values whose
 * landing requires a one-time notice before the user proceeds (D-51-08's
 * `noticeAcknowledgedFor` clears it). 'known-bad' lands on bottle for a
 * 'drm-wrapped' (CEG) title; no bridge row owes a known-bad notice (quick
 * 261205-ugd). 'scan-miss' is an
 * informational bridge-route notice since quick 261023-oq7, except for a
 * DRM-mode (steamclient-layer) title, which owes none (quick 261029-avh). Exported for 51-16's dialog/notice
 * wiring and for this module's own tests. */
export const NOTICE_REASONS: readonly SteamBridgeRouteReason[] = Object.freeze([
  'known-bad',
  'scan-miss',
  'win64-no-shim'
])
