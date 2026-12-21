/**
 * The app's keyboard shortcuts, served in the renderer (98.4-06).
 *
 * Before this the keys went to the sidecar as `processShortcut`, which either quit or pushed `openScreen` straight back. Both
 * answers are the renderer's own now: a navigation key calls the navigator `NavShell` registered, and Quit sends the same native
 * `quit` the Quit button sends, so it runs the one Rust quit path.
 *
 * Ctrl+R (reload) and Ctrl+Shift+I (devtools) are declared degraded under Tauri (T-34.5-27) and do nothing, as before.
 */

/** Opens a route: the router's `navigate`, which `NavShell` registers. */
export type ShortcutNavigator = (
  route: string,
  options: { state: { fromGameCard: false } }
) => void

/** The route each Ctrl or Cmd navigation key opens. */
const NAVIGATION_ROUTES: ReadonlyMap<string, string> = new Map([
  // Ctrl+K or Cmd+K, settings
  ['k', '/settings/general'],
  // Ctrl+J or Cmd+J, download manager
  ['j', '/download-manager'],
  // Ctrl+L or Cmd+L, library
  ['l', '/library']
])

let navigator: ShortcutNavigator | undefined

/**
 * Registers the navigator the navigation keys call, replacing any earlier one. Returns the unregister, which only clears the
 * registration it made, so a later registration is not undone by an earlier effect's cleanup.
 */
export const registerShortcutNavigator = (
  fn: ShortcutNavigator
): (() => void) => {
  navigator = fn
  return () => {
    if (navigator === fn) navigator = undefined
  }
}

/** The part of a `KeyboardEvent` the shortcuts read. */
export interface ShortcutKeyEvent {
  ctrlKey: boolean
  metaKey: boolean
  key: string
}

/** Handles one keydown: Ctrl or Cmd with F, K, J, L or Q. Everything else, including Ctrl+R and Ctrl+Shift+I, is left alone. */
export const handleShortcutKey = (e: ShortcutKeyEvent): void => {
  if (!e.ctrlKey && !e.metaKey) return

  // Ctrl+F or Cmd+F, focus search bar
  if (e.key.toLocaleLowerCase() === 'f') {
    document.getElementById('search')?.focus()
  }

  // Ctrl+Q or Cmd+Q, quit GameLib
  if (e.key === 'q') {
    window.api.quit()
    return
  }

  const route = NAVIGATION_ROUTES.get(e.key)
  // The same state the tray's `openScreen` navigates with.
  if (route !== undefined)
    navigator?.(route, { state: { fromGameCard: false } })
}

export const initShortcuts = () => {
  document.addEventListener('keydown', handleShortcutKey)
}
