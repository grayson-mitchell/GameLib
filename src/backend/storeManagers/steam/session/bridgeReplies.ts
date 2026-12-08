import { logWarning, LogPrefix } from 'backend/logger'

/**
 * The narrowers for what the `steambridge_*` shims answer (`bridgeShims.ts`, Phase 95). Each reads the `unknown` a shim
 * resolves to and returns a typed value, and fails closed: a reply that does not have the documented shape becomes the
 * op's plain "nothing" answer, never a half-built value and never a thrown error (the `installReplies.ts` precedent). A
 * rejection narrows the same way, so a caller that wants a rejection read as the op's failure passes it to the same
 * narrower (`shim(...).then(parseX, parseX)`).
 *
 * Each narrower is a survivor row in `steamServicesShimSchedule.test.ts`, carrying `wiredIn` until the plan that wires
 * its caller lands. Pure functions: no timer, no handle and nothing at load (the sidecar exit contract).
 */

/**
 * Narrows `steambridge_resolve_launch_exe`: `{ exe: string }` is the executable's absolute path; `{ exe: null }` (Rust
 * could not resolve one: no stored target, a non-numeric appId, an unsafe installdir) and every other shape, a rejection
 * included, is `undefined` (no exe), with one warning. A caller treats `undefined` as `resolveBridgeLaunchExe` does: it
 * cannot launch, and says so.
 */
export function parseResolveLaunchExeReply(raw: unknown): string | undefined {
  if (typeof raw === 'object' && raw !== null && !Array.isArray(raw)) {
    const exe = (raw as { exe?: unknown }).exe
    if (typeof exe === 'string' && exe.length > 0) {
      return exe
    }
  }
  logWarning(
    'steambridge_resolve_launch_exe: no launch executable in the reply',
    LogPrefix.Steam
  )
  return undefined
}
