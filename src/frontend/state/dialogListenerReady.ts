/** How long the boot waits for the dialog listener before sending frontendReady anyway. */
export const DIALOG_LISTENER_WAIT_MS = 10000

export function markDialogListenerRegistered(): void {}

export function whenDialogListenerRegistered(
  _boundMs: number
): Promise<'registered' | 'timeout'> {
  return new Promise(() => undefined)
}

/** @public Test-only: makes the next wait pend again. */
export function __resetDialogListenerReadyForTests(): void {}
