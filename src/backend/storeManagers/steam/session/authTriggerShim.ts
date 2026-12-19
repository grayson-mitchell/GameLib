import { logWarning, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import {
  steamsvcNoteAuthTrigger,
  type SteamsvcAuthTrigger
} from './steamsvcShims'

/**
 * The Steam auth trigger, as the TypeScript that still notes it sees it (Phase 90, 90-18, D-10). The trigger label, the
 * origin allowlist, the runner gate and the one-shot logon grant are Rust state (`gamelib-steamsvc`, pinned by
 * `golden/trigger`); the sidecar holds none. This slot is one call over `steamsvc_note_auth_trigger`; the refresh
 * trigger is noted by the Rust refresh itself (98.2-16).
 *
 * Exit contract: no timer, no handle, nothing at load. Logging: the failure's class name only.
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
    }
  }
}

/** The auth-trigger slot `ManagerDeps.steamSession.authTrigger` and `BootServices.steamSession.authTrigger` hold. */
export type AuthTriggerShim = ReturnType<typeof createAuthTriggerShim>
