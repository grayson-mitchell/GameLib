/**
 * Renderer transport contract: what the renderer (`src/preload`, `src/frontend`) and the Rust
 * shell (`src-tauri`) share.
 *
 *   - the relay command names behind the preload factories in `src/preload/ipc.ts`
 *     (`makeHandlerInvoker`, `makeListenerCaller`) and the store snapshot command;
 *   - the event name and shape of a backend-to-frontend push (`frontendListenerSlot`);
 *   - the markers the renderer classifies a rejected invoke by;
 *   - the store channel names, the snapshot rev key and the store push payload;
 *   - the typed log target and entry shapes of the logger;
 *   - the ready sentinel the build and smoke scripts in `meta/` wait for.
 *
 * The `rustInvoke` wire between the Node sidecar and the shell is gone (Phase 98.5, 98.5-10).
 *
 * The preload value-imports this module, so it holds types, constants and the pure invalid-args
 * format/parse pair only. It must not import the electron package or zod.
 */

/**
 * A backend-to-frontend push, which the shell emits to the webview as the FRONTEND_MESSAGE_EVENT
 * Tauri event: the transport form of `ipcRenderer.on(channel, listener)` (`frontendListenerSlot`).
 * It carries no `id` because it is not a reply to any request.
 */
export interface SidecarNotification {
  /** Notification discriminant: the only kind is a frontend message push. */
  kind: 'frontendMessage'
  /** The FrontendMessages channel name the renderer listener is keyed on. */
  channel: string
  /** The push payload tuple, forwarded unchanged to the renderer listener. */
  args: unknown[]
}

/**
 * Tauri event name the Rust shell emits to the webview for every push. The renderer bridge
 * subscribes via Tauri `listen` and dispatches to the per-channel listeners registered through
 * `frontendListenerSlot`.
 */
export const FRONTEND_MESSAGE_EVENT = 'frontend_message' as const

/** Tauri command name the renderer invokes for a req/resp `invoke` call. */
export const SIDECAR_INVOKE = 'sidecar_invoke' as const

/** Tauri command name the renderer invokes for a fire-and-forget `send` call. */
export const SIDECAR_SEND = 'sidecar_send' as const

/**
 * The name of the `shell.openExternal` parity path (steam:// opens). It is not a Tauri command:
 * the Rust command of this name was removed in Phase 83 plan 06 (D-17).
 */
export const OPEN_EXTERNAL = 'open_external' as const

/**
 * Tauri command name for the renderer's synchronous store snapshot bridge.
 * Returns the minimal store snapshot the renderer's synchronous `configStore`-style reads resolve
 * from, without a round-trip per key.
 */
export const SIDECAR_STORE_SNAPSHOT = 'sidecar_store_snapshot' as const

/**
 * Sentinel line the sidecar stub prints to stdout exactly once, to signal that it is ready. The
 * build and smoke scripts in `meta/` wait for it.
 */
export const READY_SENTINEL = '__GAMELIB_SIDECAR_READY__' as const

/**
 * Marker prefixed to the `error` of an invoke response rejected because the channel has no
 * handler: an endpoint deliberately left unported (see SEAM.md § Deferred), NOT a malfunction.
 *
 * The distinction is load-bearing for the renderer. Much of the frontend invokes channels at
 * module scope with an uncaught `.then()` (e.g. `frontend/state/UploadedLogFiles.ts`), so without
 * the marker it cannot tell such a rejection from a genuine bootstrap failure, and the on-page
 * error surface hijacks the whole page for an expected seam gap.
 *
 * Rejection semantics are deliberately preserved (the promise still rejects): this only
 * classifies the reason.
 */
export const UNPORTED_CHANNEL_MARKER = '[GAMELIB_UNPORTED_CHANNEL]' as const

/** Stable code carried in the JSON tail of an `IPC_INVALID_ARGS_MARKER` error. */
export const IPC_INVALID_ARGS = 'IPC_INVALID_ARGS' as const

/**
 * Marker prefixed to the `error` of an invoke response rejected because its args failed the
 * channel's decoder (Phase 67, D-08/D-11). The error stays a plain string; the typed part is a
 * JSON tail after the marker. The tail carries the channel, sanitised issue paths and issue codes
 * ONLY, never argument values, issue messages or unrecognized key names (D-10).
 *
 * Pure and zod-free: the preload value-imports this file, and D-04 keeps zod out of the
 * renderer.
 */
export const IPC_INVALID_ARGS_MARKER = '[GAMELIB_IPC_INVALID_ARGS]' as const

/**
 * Marker prefixed to the error the Rust relay returns when the renderer names a channel that is
 * not on the generated renderer allow-list (Phase 67, D-14). Mirrored as a literal in
 * `src/frontend/bootErrorSurface.ts` (zero-import module).
 */
export const IPC_INVALID_CHANNEL_MARKER =
  '[GAMELIB_IPC_INVALID_CHANNEL]' as const

export interface IpcInvalidArgsPayload {
  code: typeof IPC_INVALID_ARGS
  channel: string
  paths: string[]
  codes: string[]
}

/** Builds the wire `error` string for a rejected invoke. */
export function formatIpcInvalidArgsError(p: IpcInvalidArgsPayload): string {
  return `${IPC_INVALID_ARGS_MARKER} ${JSON.stringify(p)}`
}

/** Parses a wire `error` string back to its payload; null on any mismatch, never throws. */
export function parseIpcInvalidArgsError(
  message: string
): IpcInvalidArgsPayload | null {
  try {
    const at = message.indexOf(IPC_INVALID_ARGS_MARKER)
    if (at === -1) return null
    const value: unknown = JSON.parse(
      message.slice(at + IPC_INVALID_ARGS_MARKER.length).trim()
    )
    if (!value || typeof value !== 'object') return null
    const v = value as Record<string, unknown>
    const isStrings = (x: unknown): x is string[] =>
      Array.isArray(x) && x.every((s) => typeof s === 'string')
    if (
      v.code !== IPC_INVALID_ARGS ||
      typeof v.channel !== 'string' ||
      !isStrings(v.paths) ||
      !isStrings(v.codes)
    ) {
      return null
    }
    return {
      code: IPC_INVALID_ARGS,
      channel: v.channel,
      paths: v.paths,
      codes: v.codes
    }
  } catch {
    return null
  }
}

/**
 * Store channel constants (Phase 29 Plan 03, D-12). These are wire-protocol literals; changing
 * any value below is a breaking change to whichever side (renderer or shell) is not updated in
 * lockstep.
 */

/**
 * `send`-kind (fire-and-forget) channel name for a single-key store write. ALREADY emitted
 * by `tauriTransport.ts`'s `snapshotSet()` (`send('storeSet', [storeName, key, value])`) —
 * this constant must match that literal exactly, or the renderer's existing writes silently
 * orphan. Since Phase 85 (85-17) it is a NATIVE channel (`nativeChannels.json`, slice `store`):
 * the Rust shell checks the policy and applies it through `StoreHost`.
 */
export const STORE_SET_CHANNEL = 'storeSet' as const

/**
 * `send`-kind (fire-and-forget) channel name for a single-key store delete. ALREADY emitted
 * by `tauriTransport.ts`'s `snapshotDelete()` (`send('storeDelete', [storeName, key])`) —
 * must match that literal exactly. A native channel since Phase 85 (85-17), like
 * `STORE_SET_CHANNEL`.
 */
export const STORE_DELETE_CHANNEL = 'storeDelete' as const

/**
 * `send`-kind (fire-and-forget) channel name for registering a new store (mirrors
 * `misc.ts`'s `storeNew` / `tauriTransport.ts`'s `registerStore()`). A native channel since
 * Phase 85 (85-17).
 */
export const STORE_NEW_CHANNEL = 'storeNew' as const

/**
 * `invoke`-kind renderer channel for D-03's lazy per-store hydrate: the renderer fetches one
 * `LAZY_STORES` store's filtered snapshot on first access instead of every store being eagerly
 * hydrated at boot. Since Phase 85 (85-16) it is a NATIVE channel (`nativeChannels.json`, slice
 * `store`): the Rust shell answers it from `StoreHost` and the result is `{ values, rev }`.
 */
export const STORE_FETCH_CHANNEL = 'sidecar:store-fetch' as const

/**
 * `invoke`-kind INTERNAL RPC channel, ridden over `SIDECAR_INVOKE`, for a CONFIRMED single-key
 * store write (Phase 64 plan 03). Unlike the fire-and-forget `STORE_SET_CHANNEL` it carries a
 * response: `true` only when the write was persisted, and `false` when any write guard refused it
 * or the write threw. Since Phase 85 (85-17) it is a NATIVE channel: the Rust shell applies it
 * through `StoreHost` behind the same policy.
 */
export const STORE_SET_CHECKED_CHANNEL = 'sidecar:store-set-checked' as const

/**
 * The key beside the store names in the Rust snapshot (`SIDECAR_STORE_SNAPSHOT`, built from the
 * `StoreHost` since 85-16) under which each store's rev rides (`{ [store]: rev }`). It can never be
 * a store name: store names are `[A-Za-z0-9_-]`.
 */
export const STORE_REV_KEY = '@rev' as const

/**
 * `frontendMessage` push channel (D-06) carrying a single `StoreChangedPayload` argument,
 * so the renderer's local snapshot cache can be kept in sync when a store value changes in the
 * shell without the renderer having written it itself.
 */
export const STORE_CHANGED_CHANNEL = 'storeChanged' as const

/**
 * D-04's distinct, greppable warning marker for a lazy-store read that missed the
 * synchronous snapshot (i.e. resolved to `undefined`/a stale default) and then
 * self-corrected once the async `STORE_FETCH_CHANNEL` round-trip completed. Modelled on
 * `UNPORTED_CHANNEL_MARKER` above. Deliberately NOT folded into generic logging — a
 * silently-wrong-then-self-correcting read is only diagnosable from a log line carrying
 * this exact marker.
 */
export const STORE_LAZY_MISS_MARKER = '[GAMELIB_STORE_LAZY_MISS]' as const

/**
 * Payload shape for a `STORE_CHANGED_CHANNEL` push. `key` is the top-level (or dot-notation)
 * field that changed; `value` is present on a set, `deleted` is `true` on a delete.
 *
 * `invalidated` marks a WHOLE-STORE change that cannot be described key-by-key — a
 * `store.clear()` or a `CacheStore.commit()` flushing an in-memory map. On such a push
 * `key` carries no meaning (it is `''`) and the renderer must re-fetch the store rather
 * than patch a field. A per-key encoding of a bulk change cannot express REMOVALS, so a
 * cleared store would otherwise keep its stale keys in the renderer's snapshot for the
 * life of the window — the same failure WR-07 fixed for `hydrateStore` by making it
 * REPLACE rather than merge.
 */
export interface StoreChangedPayload {
  store: string
  key: string
  value?: unknown
  deleted?: boolean
  invalidated?: boolean
  /**
   * The store's change count after this change. Present when Rust owns the store (Phase 85, 85-17):
   * the shell emits every push in rev order and the boot snapshot (`STORE_REV_KEY`) and the lazy
   * fetch (`{ values, rev }`) carry the rev they were read at, so the renderer drops a push that is
   * not newer than what it already holds. Absent on a push for a store no Rust-owned file backs.
   * Revs can skip: a change to a field the renderer may not read is never pushed.
   */
  rev?: number
}

/** Which game log a game target names. Moved here from `backend/logger/paths.ts`. */
export type GameLogType =
  | 'launch'
  | 'install'
  | 'import'
  | 'repair'
  | 'update'
  | 'setup'

/** A typed log target: never a path, the shell resolves the file. */
export type LogFrameTarget =
  | { kind: 'general' }
  | { kind: 'gogRedist' }
  | { kind: 'runner'; runner: string }
  | { kind: 'game'; appName: string; runner: string; type: GameLogType }

/**
 * One entry: a structured line (formatted from `ts` epoch milliseconds and `tz` minutes east of
 * UTC taken at call time) or a raw chunk of child output (written as is).
 */
export type LogFrameEntry =
  | {
      line: {
        ts: number
        tz: number
        level: 'DEBUG' | 'INFO' | 'WARNING' | 'ERROR'
        prefix: string
        msg: string
      }
    }
  | { raw: string }

/** The entries one writer sent for one target; `rotate` is true on a non-general writer's first. */
export interface LogFrameBatch {
  target: LogFrameTarget
  rotate: boolean
  entries: LogFrameEntry[]
}

/** The `kind:"log"` frame the TypeScript logger's forwarder writes. */
export interface LogFrame {
  kind: typeof LOG_FRAME_KIND
  batch: LogFrameBatch[]
}

/**
 * Frame `kind` of the TypeScript logger's log frames (Phase 84, FND-05): a batch of log entries.
 * The shared vectors are `src/common/__fixtures__/logFrameVectors.json`.
 */
export const LOG_FRAME_KIND = 'log' as const
