import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import {
  steamsvcNoteAuthTrigger,
  steamsvcNoteRefreshTrigger,
  type SteamsvcAuthTrigger
} from './steamsvcShims'

/**
 * The Steam auth trigger, as the TypeScript that still notes it sees it (Phase 90, 90-18, D-10). The trigger label, the
 * origin allowlist, the runner gate and the one-shot logon grant are Rust state (`gamelib-steamsvc`, pinned by
 * `golden/trigger`); the sidecar holds none. This slot is two calls over the `steamsvc_note_*` channels.
 *
 * Exit contract: no timer, no handle, nothing at load. Logging: the failure's class name only, never an origin or a
 * runner (both are renderer-supplied).
 */
export function createAuthTriggerShim(rust: RustInvokeDeps) {
  const errName = (err: unknown): string =>
    err instanceof Error ? err.name : typeof err

  return {
    /**
     * Notes a deliberate Steam trigger (game page, install, play) or the automatic `'startup'`. Fire-and-forget: a
     * failed note only leaves the previous label on the next keyring read's log line, so it warns and carries on.
     */
    noteSteamAuthTrigger(trigger: SteamsvcAuthTrigger): void {
      steamsvcNoteAuthTrigger(rust, trigger).catch((err: unknown) => {
        logWarning(
          `Steam: noting the '${trigger}' auth trigger failed (${errName(err)})`,
          LogPrefix.Steam
        )
      })
    },

    /**
     * Notes the trigger a `refreshLibrary` dispatch implies and arms its one-shot logon grant. Awaited by the dispatch
     * before the fan-out, so the grant is armed before the Rust Refresh it triggers starts and is consumed by that
     * Refresh and no other (Pitfall 2). Rust arms nothing for a named non-Steam runner (T-d61-03). A failure warns and
     * resolves: no grant armed is a deferred Steam Refresh, never a failed refresh of another store.
     */
    async noteRefreshTrigger(
      runner?: string | null,
      origin?: string | null
    ): Promise<void> {
      try {
        await steamsvcNoteRefreshTrigger(rust, runner, origin)
      } catch (err) {
        logWarning(
          `Steam: noting the refresh trigger failed (${errName(err)})`,
          LogPrefix.Steam
        )
      }
    }
  }
}

/** The auth-trigger slot `ManagerDeps.steamSession.authTrigger` and `BootServices.steamSession.authTrigger` hold. */
export type AuthTriggerShim = ReturnType<typeof createAuthTriggerShim>
