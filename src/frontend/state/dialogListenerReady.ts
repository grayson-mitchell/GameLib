/**
 * Whether the renderer's `showDialog` listener is registered. The shell holds
 * dialogs until `frontendReady` and then flushes them, so the boot waits here
 * before sending it: a dialog flushed to a page with no listener is lost.
 */

/** How long the boot waits for the dialog listener before sending frontendReady anyway. */
export const DIALOG_LISTENER_WAIT_MS = 10000

let resolveRegistration: () => void
let registration = newRegistration()

function newRegistration(): Promise<void> {
  return new Promise((resolve) => {
    resolveRegistration = resolve
  })
}

/** Called once the listener is registered; later calls change nothing. */
export function markDialogListenerRegistered(): void {
  resolveRegistration()
}

/** Resolves when the listener is registered, or with `'timeout'` after `boundMs`. */
export function whenDialogListenerRegistered(
  boundMs: number
): Promise<'registered' | 'timeout'> {
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve('timeout'), boundMs)
    void registration.then(() => {
      clearTimeout(timer)
      resolve('registered')
    })
  })
}

/** @public Test-only: makes the next wait pend again. */
export function __resetDialogListenerReadyForTests(): void {
  registration = newRegistration()
}
