/**
 * Narrows Rust's answer to a Play (Phase 88.3, 88.3-10): `createLauncher` runs the reply of the Rust launch funnel through
 * `settleLaunchStatus` before it is handed on as a `StatusPromise`. The builder settles (`settleEnvMap`, `settleWordList`,
 * `settleKnownFixEnv`, `settleVerifyPrefixReply`) went in 92.3-20 with the launcher members and the `launchrust/builders.ts` shims
 * they narrowed: their last callers were the TS Amazon, sideload and common store managers (92.3-16, 92.3-18).
 */
import type { StatusPromise } from 'common/types'

/** The three words a launch can end with, as the `StatusPromise` of `common/types` names them. */
const LAUNCH_STATUSES = ['done', 'error', 'abort'] as const

/**
 * The reply of one Play through the Rust launch funnel (88.3-10): the `{ status }` a `StatusPromise` resolves to. Anything
 * else (not an object, no `status`, a word outside the three) throws by name, so a drifted reply fails the Play loudly instead
 * of passing as a launch that ended.
 */
export function settleLaunchStatus(reply: unknown): Awaited<StatusPromise> {
  if (typeof reply === 'object' && reply !== null && 'status' in reply) {
    const { status } = reply
    const word = LAUNCH_STATUSES.find((s) => s === status)
    if (word) return { status: word }
  }
  throw new Error('launchRun: the reply was not a launch status')
}
