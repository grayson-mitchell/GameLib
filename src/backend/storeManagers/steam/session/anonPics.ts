import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import {
  createRustAnonClient,
  type RustAnonPicsClient
} from '../cm/RustAnonClient'

/**
 * The anonymous PICS view (Phase 90, 90-16, P-01): one shared view for public PICS reads (`getProductInfo`) over the
 * Rust anon actor (`steamcm_anon_product_info`). The actor owns the session, connects on the first read, bounds it and
 * closes it when idle, and the sign-out and shutdown closes are Rust's too (the shell logout and its exit hook), so
 * this holds no close and no teardown. An anonymous session carries no account, so it can never sign Mac Steam's
 * Friends session out. Public app info (platform flags, install dir, launch targets) is readable anonymously; entries
 * that need a token come back `missingToken` or `public_only` (see {@link isPublicOnlyEntry}).
 *
 * It imports neither the session shim nor the token store: it never reads the keyring and never sees a credential. It
 * holds no timer, socket or child handle (exit contract), and nothing runs at load.
 */

export interface AnonymousPicsSource {
  /** The shared anonymous PICS view, built on first use; `reason` is the caller's, kept for the old call shape. */
  get(reason: string): Promise<RustAnonPicsClient | null>
}

/** What a consumer that only reads public app data needs from the deps. */
export interface AnonymousClientSlice {
  anonymousClient: Pick<AnonymousPicsSource, 'get'>
}

/** One anonymous PICS source per boot. */
export function createAnonymousPicsSource(deps: {
  requestRustInvoke: RustInvokeDeps['requestRustInvoke']
}): AnonymousPicsSource {
  let view: RustAnonPicsClient | null = null
  return {
    get() {
      view ??= createRustAnonClient({
        requestRustInvoke: deps.requestRustInvoke
      })
      return Promise.resolve(view)
    }
  }
}

/**
 * True when a PICS entry carries only public data: the token-gated half was
 * withheld (`missingToken`) or the entry is flagged `public_only`.
 */
export function isPublicOnlyEntry(entry: unknown): boolean {
  if (!entry || typeof entry !== 'object') return false
  const e = entry as { missingToken?: unknown; appinfo?: unknown }
  if (e.missingToken === true) return true
  if (e.appinfo && typeof e.appinfo === 'object') {
    const flag = (e.appinfo as { public_only?: unknown }).public_only
    return flag === true || flag === 1 || flag === '1'
  }
  return false
}
