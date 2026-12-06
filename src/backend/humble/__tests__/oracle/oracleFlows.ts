/**
 * The Humble channel handlers the TypeScript oracle tests (94-08) call through an IPC registry, kept as a
 * test-only helper (Phase 94, 94-29).
 *
 * 94-29 moved every Humble renderer channel to Rust and deleted `sidecar/humbleFlowRegistration.ts`, but the
 * oracle tests still drive the TypeScript `HumbleUser` and `HumbleLibrary` through those handlers, with the
 * server-side re-validation of the override and gift-link channels part of what they record. This is that
 * registration, verbatim minus the dev-only `humbleRunValidation` arm, living beside its only callers
 * (`flowHarness.ts`). It is registered on no sidecar: 94-30 deletes it with the oracle tests and the TypeScript
 * services they exercise.
 */
import type { IpcRegistry } from '../../../sidecar/ipcRegistry'
import type { HumbleServices } from '../../index'
import type { ExpirationAlertDeps } from '../../expirationAlerts'

/** Registers the oracle's Humble channel handlers onto `deps.ipc`. */
export function registerOracleHumbleFlows(
  deps: ExpirationAlertDeps & {
    ipc: Pick<IpcRegistry, 'handle' | 'on'>
    /** The boot's Humble services (D-66.3-17): the one user and library, by slice. */
    humble: Pick<HumbleServices, 'user' | 'library' | 'actionIds'>
  }
): void {
  // ── Library/sync group (REQ-34.4-07) ─────────────────────────────────────
  deps.ipc.handle('humbleGetUserInfo', async () => {
    return deps.humble.user.getUserDetails()
  })

  deps.ipc.handle('humbleCheckHealth', async () => {
    // Phase 49 (49-06): the method returns the probe outcome; the channel's
    // contract is still Promise<void>, so the outcome is dropped here.
    await deps.humble.user.checkHealthAndFlagExpiry()
  })

  deps.ipc.handle('humbleSync', async () => {
    return deps.humble.library.sync({
      config: deps.config,
      notifications: deps.notifications
    })
  })

  deps.ipc.handle('humbleGetKeys', async () => {
    return deps.humble.library.getKeys()
  })

  deps.ipc.handle('humbleGetSyncState', async () => {
    return deps.humble.library.getSyncState()
  })

  // ── Key-state group (REQ-34.4-07) ────────────────────────────────────────
  deps.ipc.handle(
    'humbleMarkRedeemed',
    async (_event: unknown, ...args: unknown[]) => {
      const { gamekey, machineName } = args[0] as {
        gamekey: string
        machineName: string
      }
      return deps.humble.library.markRedeemed(gamekey, machineName)
    }
  )

  deps.ipc.handle(
    'humbleUndoRedeemed',
    async (_event: unknown, ...args: unknown[]) => {
      const { gamekey, machineName } = args[0] as {
        gamekey: string
        machineName: string
      }
      return deps.humble.library.undoRedeemed(gamekey, machineName)
    }
  )

  // C4 narrow-exposure channel (ipc_handler.ts:96-101) — never log anything
  // here, never register this on a generic frontend storeGet bridge.
  deps.ipc.handle(
    'humbleGetRevealedKeyValue',
    async (_event: unknown, ...args: unknown[]) => {
      const { gamekey, machineName } = args[0] as {
        gamekey: string
        machineName: string
      }
      return deps.humble.library.getRevealedKeyValue(gamekey, machineName)
    }
  )

  deps.ipc.handle('humbleGetClaimAnnotations', async () => {
    return deps.humble.library.getClaimAnnotations()
  })

  // ── Ownership-override group (REQ-34.4-07, Plan 05) ──────────────────────
  // D-42/T-12-03: the ONE authoritative server-side check that an override
  // target is actually a fuzzy match — the renderer must never be trusted to
  // have gated its own button. A compromised/buggy renderer calling this on
  // an exact-match machineName is rejected + logged, never persisted (an
  // exact AppID match is ground truth per D-44 and is never overridable).
  // Ported verbatim from humble/ipc_handler.ts:39-54 — do not collapse this
  // guard into a shared helper with humbleRecordGiftLinkOpened's below; the
  // two check different predicates and each carries its own rationale.
  deps.ipc.handle(
    'humbleSetOwnershipOverride',
    async (_event: unknown, ...args: unknown[]) => {
      const machineName = args[0] as string
      const targetKey = deps.humble.library
        .getKeys()
        .find((key) => key.machineName === machineName)
      if (!targetKey || targetKey.matchConfidence !== 'fuzzy') {
        console.warn(
          '[humbleFlowRegistration] rejected humbleSetOwnershipOverride for non-fuzzy machineName:',
          machineName
        )
        return
      }
      deps.humble.library.setOwnershipOverride(machineName)
    }
  )

  deps.ipc.handle(
    'humbleClearOwnershipOverride',
    async (_event: unknown, ...args: unknown[]) => {
      return deps.humble.library.clearOwnershipOverride(args[0] as string)
    }
  )

  // ── Gift links (REQ-34.4-07, Plan 05) ─────────────────────────────────────
  // CORRECTED CLASSIFICATION (see module docstring): this is ipcMain.handle,
  // NOT ipcMain.on. Confirmed by three independent sources —
  // humble/ipc_handler.ts:72 (addHandler), common/types/ipc.ts:350
  // (Promise<void>, AsyncIPCFunctions shape), preload/api/humble.ts:31
  // (makeHandlerInvoker, not a listener-caller) — CONTEXT.md's Discretion
  // section is WRONG to name this a `send`; do not "fix" this back.
  // D-59/D-57: mirrors humbleSetOwnershipOverride's non-fuzzy rejection
  // shape above — the renderer must never be trusted to have only shown the
  // gift button on an eligible row. Ported verbatim from
  // humble/ipc_handler.ts:72-91.
  deps.ipc.handle(
    'humbleRecordGiftLinkOpened',
    async (_event: unknown, ...args: unknown[]) => {
      const machineName = args[0] as string
      const targetKey = deps.humble.library
        .getKeys()
        .find((key) => key.machineName === machineName)
      if (
        !targetKey ||
        !targetKey.ownedElsewhere ||
        targetKey.state !== 'UNREVEALED'
      ) {
        console.warn(
          '[humbleFlowRegistration] rejected humbleRecordGiftLinkOpened for ineligible machineName:',
          machineName
        )
        return
      }
      deps.humble.library.recordGiftLinkOpened(machineName)
    }
  )

  // ── Health / session teardown (REQ-34.4-09, Plan 05) ─────────────────────
  // D-05 declared partial (see module docstring in full):
  //   (a) HumbleUser.disconnect() clears the encrypted-cookie store
  //       SYNCHRONOUSLY and FIRST (configStore.clear(), humbleLibraryStore
  //       .clear(), humbleSyncStore.clear()) -- that IS the real sign-out
  //       and the actual security boundary, and it is fully functional
  //       under Tauri.
  //   (b) only the subsequent best-effort session.fromPartition(...) wipe
  //       loop no-ops, against platformApi.session's accepted Phase 29 D-09
  //       stub -- and under Tauri that partition never held anything, so
  //       surfacing a "your browser session may survive" warning here would
  //       be actively FALSE (34.3 D-01's rider).
  //   (c) once Phase 34.4.1 creates a real browser context, humbleDisconnect
  //       MUST be revisited to clear it too, or 34.4.1 silently inherits a
  //       half-finished sign-out.
  // This is the ONE genuine `send` in the Humble half (addListener at
  // humble/ipc_handler.ts:121). WR-02: never discard the disconnect promise
  // silently -- a rejection here (e.g. session.fromPartition throwing) must
  // not become an unhandled rejection in the main process. Never rethrows
  // (sidecar-dialog-reject-crashes).
  deps.ipc.on('humbleDisconnect', () => {
    deps.humble.user
      .disconnect()
      .catch((error) =>
        console.warn('[humbleFlowRegistration] humbleDisconnect failed:', error)
      )
  })
}
