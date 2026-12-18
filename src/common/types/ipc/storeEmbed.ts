import type { StoreEmbedNavEvent } from 'backend/store/storeEmbedSeam'

// Phase 98 (98-07): the ten store-embed channels are native (`nativeChannels.json`, answered by the Rust `app-shell` slice), so the
// sidecar's zod tables that lived here are gone. What stays is the shape of the replies, shared by the renderer's types.

/** The reply of `storeEmbedOpen`, `storeEmbedHide`, `storeEmbedShow` and `storeEmbedClose`. */
export type StoreEmbedStatusReply = { status: 'ok' | 'error'; error?: string }

/**
 * The reply of `storeEmbedBack`, `storeEmbedForward`, `storeEmbedReload` and `storeEmbedNavigate` (D-22: nav state is pushed, never a
 * synchronous canGoBack() query): the resulting pushed navigation state on success, or `{ status: 'error', error }` on failure, never
 * a silent default or plausible state.
 */
export type StoreEmbedNavReply =
  | { status: 'ok'; navState: StoreEmbedNavEvent }
  | { status: 'error'; error: string }
