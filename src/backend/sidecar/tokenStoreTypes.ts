/**
 * Phase 90 (D-08, SC3): the secret-store contract, relocated unchanged from the deleted `storeManagers/steam/tokenStore.ts`.
 * The Steam refresh token is Rust's (`gamelib-steamsvc`) and never crosses to TypeScript (T-90-49); what survives is the
 * shape the keyring slot store (`keyringTokenStore.ts`) and the Humble secret stores (`humble/secretStore.ts`,
 * `humbleSecretStore.ts`) are typed against, until Phase 94 ports them.
 *
 * This module is types and one pure helper: no `configStore`, no storage key, no work at import.
 */

// ── The TokenStore contract ──────────────────────────────────────────────────

/** Why a read could not be completed. Mirrors `classifyKeyringFailure()`'s
 *  existing two-way split in `keyringTokenStore.ts` — do not invent a third. */
export type TokenUnreadableReason = 'timeout' | 'unavailable'

/**
 * The three distinct outcomes of a token read (quick-260814-r2d). `getToken()`
 * on `TokenStore` cannot express this — `''` does double duty for both "no
 * token stored" and "could not read the store right now" and a caller cannot
 * tell them apart. `readToken()`/`readTokenOutcome()` below make the third
 * state explicit for callers that need to act on it differently (never treat
 * `unreadable` as a signed-out signal).
 */
export type TokenReadOutcome =
  | { status: 'present'; token: string }
  | { status: 'absent' }
  | { status: 'unreadable'; reason: TokenUnreadableReason }

export interface TokenStore {
  /** Whether this store's underlying encryption/secure-storage mechanism is
   * currently usable. Does NOT indicate whether a token is present.
   *
   * `context` (quick-260905-jx3) is an OPTIONAL trigger label naming what
   * deliberate action caused this probe -- never a secret. It exists because on
   * the sidecar's keyring-backed store this call is NOT free: it reaches
   * `entry.get_password()` and can raise a real Keychain prompt, so the prompt
   * needs to be attributable in the log the same way `readToken()`'s is. An
   * implementer that cannot prompt (a plaintext dev store)
   * ignores it and keeps its zero-arg body -- an optional parameter widens the
   * signature without changing any implementer's arity. */
  isAvailable(context?: string): Promise<boolean>
  /** Returns the stored refresh token, or `''` when none is stored OR the
   * store is unavailable (D-06 semantics — callers treat both the same).
   * KEPT verbatim for backward compatibility with `humbleSecretStore.ts`'s
   * `getSecret()` and every existing caller — this method's contract does not
   * change. A caller that needs to distinguish "nothing stored" from "could
   * not read right now" must use `readToken()`/`readTokenOutcome()` instead. */
  getToken(): Promise<string>
  /** Persists a refresh token. */
  setToken(token: string): Promise<void>
  /** Removes any stored refresh token. */
  clearToken(): Promise<void>
  /** OPTIONAL, additive (quick-260814-r2d). Implemented only by stores whose
   *  read can FAIL as distinct from returning nothing — e.g. the Tauri
   *  sidecar's keyring-backed store, where a Keychain timeout or a Deny is a
   *  real failure, not an empty slot. Absent on
   *  a store that cannot fail this way, which keeps the `''`-only semantics
   *  untouched (REQ-28-07).
   *
   *  `context` (quick-260817-d61) is an OPTIONAL trigger label — what
   *  deliberate Steam action, if any, caused this read — forwarded verbatim
   *  to the implementation for log annotation only. Never a secret, never
   *  interpreted by this module. An implementation that ignores it is exactly
   *  as correct as one that logs it; the parameter exists so the keyring
   *  implementation CAN log it without a second, divergent read path. */
  readToken?(context?: string): Promise<TokenReadOutcome>
}

/**
 * The single entry point every caller that cares about the third state uses.
 * Delegates to `store.readToken()` when the store implements it (the keyring
 * path), so the outcome — including a genuine `unreadable` — is returned
 * verbatim and `store.getToken()` is not called at all in that case.
 *
 * For a store WITHOUT `readToken()`,
 * this falls back to `store.getToken()` and maps a non-empty string to
 * `present` and an empty string to `absent`. That fallback is deliberately
 * byte-equivalent to today's conflating behaviour — those stores cannot fail
 * this way, so there is nothing lost by collapsing their `''` to `absent`.
 *
 * The Tauri/keyring path is the one with the observed 9:1 failure rate and is
 * what this seam fixes.
 */
export async function readTokenOutcome(
  store: TokenStore,
  context?: string
): Promise<TokenReadOutcome> {
  if (store.readToken) return store.readToken(context)
  const token = await store.getToken()
  return token ? { status: 'present', token } : { status: 'absent' }
}
