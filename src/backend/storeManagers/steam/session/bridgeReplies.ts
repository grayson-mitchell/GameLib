/**
 * The narrower for what the one `steambridge_*` shim answers (`bridgeShims.ts`, Phase 95). It reads the `unknown` the
 * shim resolves to and fails closed: a reply that does not have the documented shape is never a half-built value and
 * never a thrown error. The install, bottle and engine narrowers went with their shims (98.3-13).
 *
 * The narrower is a survivor row in `steamServicesShimSchedule.test.ts`. Pure: no timer, no handle and nothing at load
 * (the sidecar exit contract).
 */

/**
 * Narrows `steambridge_helper_hosting` (96-17, T-96-41, fail closed): `false` only for exactly `{ hosting: false }`.
 * Everything else, a rejection included, reads as hosting, so the quit dialog asks whenever Rust cannot say no helper is
 * hosting a game.
 */
export function parseHelperHostingReply(raw: unknown): boolean {
  return !(
    typeof raw === 'object' &&
    raw !== null &&
    !Array.isArray(raw) &&
    (raw as Record<string, unknown>).hosting === false
  )
}
