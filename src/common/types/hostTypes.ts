/**
 * Host-shape types shared by the preload bridge and the renderer.
 *
 * These replace the type surface of the retired `backend/platform` Electron facade (deleted in
 * 66.3). They are first-party declarations of the few Electron-shaped values this tree still
 * names: the renderer's IPC event placeholder (an opaque brand), the dialog option bags and
 * the window geometry types.
 * Nothing here has a runtime value.
 */

export interface IpcRendererEvent {
  /** Opaque brand. Not a real electron field; see SECTION 1. */
  readonly __gamelibIpcRendererEvent: never
}

export interface FileFilter {
  extensions: string[]
  name: string
}

export interface OpenDialogOptions {
  title?: string
  defaultPath?: string
  buttonLabel?: string
  filters?: FileFilter[]
  properties?: Array<
    | 'openFile'
    | 'openDirectory'
    | 'multiSelections'
    | 'showHiddenFiles'
    | 'createDirectory'
    | 'promptToCreate'
    | 'noResolveAliases'
    | 'treatPackageAsDirectory'
    | 'dontAddToRecent'
  >
  message?: string
  securityScopedBookmarks?: boolean
}

export interface TitleBarOverlay {
  color?: string
  symbolColor?: string
  height?: number
}

export interface Rectangle {
  x: number
  y: number
  width: number
  height: number
}
